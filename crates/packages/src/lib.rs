//! Installing live-keys' recommended third-party plugins (`docs/design/plugins.md`,
//! Part D): where each comes from ([`Sources`], per plugin id in [`sources`];
//! plugins installed together share a [`Package`]), and
//! installing it ([`install`]): through PackageKit, or from the vendor's archive.
//! UI-independent: the instrument picker's cards and the "Sounds and plugins"
//! view use it.
//!
//! The rule, per plugin: with PackageKit, the distribution's package if the
//! system's repositories have it, else the vendor's package for this
//! distribution family and architecture (downloaded, checked against its pinned
//! SHA-256, installed as a file); else (no PackageKit, or nothing for it there)
//! the vendor's archive for this system, checked the same way and unpacked into
//! the per-user plugin folders ([`archive`]); else its website, for the caller
//! to open. "Installed" is decided by the plugin scan, not by packages: after
//! [`Outcome::Installed`] the caller rescans.
mod about;
pub mod archive;
mod download;
mod packagekit;
mod recommended;

use std::sync::Mutex;

use anyhow::{Context, Result};

pub use archive::{ArchiveKind, Extract, Folder, Os, PluginArchive};
pub use about::{About, about};
pub use recommended::{package, sources};

/// A family of distributions sharing package names and formats.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Family {
    /// Debian, Ubuntu and their derivatives (`.deb`).
    Debian,
    /// Fedora (`.rpm`).
    Fedora,
    Arch,
}

/// A package published by the plugin's vendor, pinned.
#[derive(Debug, PartialEq)]
pub struct VendorPackage {
    pub family: Family,
    /// The architecture as PackageKit's `DistroId` names it (`x86_64`).
    pub arch: &'static str,
    pub url: &'static str,
    pub sha256: &'static str,
}

/// Where a recommended plugin comes from.
pub struct Sources {
    /// The distribution packages providing it, per family (all of them needed).
    pub packages: &'static [(Family, &'static [&'static str])],
    pub vendor: &'static [VendorPackage],
    /// The vendor's archives, per system: unpacked into the per-user plugin
    /// folders where PackageKit can't install it.
    pub archives: &'static [PluginArchive],
    /// Its website, for when there's nothing to install from (Vital needs an
    /// account to download).
    pub website: Option<&'static str>,
}

impl Sources {
    /// Whether the only way to get it is its website: a card offers "Get it"
    /// rather than "Install".
    pub fn website_only(&self) -> bool {
        self.packages.is_empty() && self.vendor.is_empty() && self.archives.is_empty() && self.website.is_some()
    }

    /// The archive for `os` and `arch` (`std::env::consts::ARCH`'s names).
    pub fn archive(&self, os: Os, arch: &str) -> Option<&PluginArchive> {
        self.archives.iter().find(|archive| archive.os == os && archive.arch == arch)
    }
}

/// What installs together: plugins sharing their sources (a distribution
/// package, a vendor's archive). Installing one of them installs them all;
/// removing one (installed from its archive) removes them all.
pub struct Package {
    /// Names it in the manifest of what was installed from archives.
    pub name: &'static str,
    /// Its plugins' `PluginInfo::id`s; one ending in `*` stands for every id
    /// starting with what's before it (LSP's 200 plugins).
    pub plugins: &'static [&'static str],
    pub sources: Sources,
}

impl Package {
    /// Whether the plugin with `PluginInfo::id` `plugin_id` is one of its own.
    pub fn has(&self, plugin_id: &str) -> bool {
        self.plugins.iter().any(|id| match id.strip_suffix('*') {
            Some(prefix) => plugin_id.starts_with(prefix),
            None => *id == plugin_id,
        })
    }
}

/// The system PackageKit installs for, from its `DistroId` (`ubuntu;26.04;x86_64`).
#[derive(Debug, PartialEq)]
pub struct System {
    pub family: Option<Family>,
    pub arch: String,
}

impl System {
    /// `id_like` is `/etc/os-release`'s `ID_LIKE` (space-separated), for
    /// derivatives PackageKit names by their own id.
    pub fn parse(distro_id: &str, id_like: &str) -> Self {
        let mut fields = distro_id.split(';');
        let id = fields.next().unwrap_or_default();
        let arch = fields.nth(1).unwrap_or_default().to_string();
        let family = std::iter::once(id).chain(id_like.split_whitespace()).find_map(|id| match id {
            "debian" | "ubuntu" | "linuxmint" | "pop" | "elementary" | "zorin" | "neon" | "raspbian" | "devuan" => {
                Some(Family::Debian)
            }
            "fedora" => Some(Family::Fedora),
            "arch" | "manjaro" | "endeavouros" => Some(Family::Arch),
            _ => None,
        });
        Self { family, arch }
    }

    /// Whether a package of architecture `arch` (a package id's third field)
    /// installs here: the native one, under its name in either packaging
    /// convention, or architecture-independent.
    fn runs(&self, arch: &str) -> bool {
        let deb_name = match self.arch.as_str() {
            "x86_64" => "amd64",
            "aarch64" => "arm64",
            other => other,
        };
        arch == self.arch || arch == deb_name || matches!(arch, "all" | "noarch" | "any")
    }
}

fn os_release_id_like() -> String {
    let text = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    text.lines()
        .find_map(|line| line.strip_prefix("ID_LIKE="))
        .map(|value| value.trim_matches('"').to_string())
        .unwrap_or_default()
}

/// What an install does on this system.
#[derive(Debug, PartialEq)]
pub enum Plan<'a> {
    /// Install these package ids from the repositories.
    Packages(Vec<String>),
    /// Every package is installed already.
    AlreadyInstalled,
    Vendor(&'a VendorPackage),
    /// Unpack the vendor's archive (no password needed).
    Archive(&'a PluginArchive),
    Website(&'static str),
}

/// PackageKit's `Package` info values.
const INFO_INSTALLED: u32 = 1;
const INFO_AVAILABLE: u32 = 2;

/// Decides, with PackageKit (`Some`: the system it installs for and what
/// `Resolve` said about the family's package names, `(info, package id)`): the
/// repositories' packages if they have every one (or every one is installed);
/// else the vendor's package for this system. Without PackageKit, or with
/// nothing from it: the vendor's archive for `os` and `arch`; else the website.
/// `None` when there's nothing at all.
fn plan<'a>(
    sources: &'a Sources,
    packagekit: Option<(&System, &[(u32, String)])>,
    os: Os,
    arch: &str,
) -> Option<Plan<'a>> {
    if let Some((system, resolved)) = packagekit {
        let names = system
            .family
            .and_then(|family| sources.packages.iter().find(|(f, _)| *f == family))
            .map_or(&[][..], |(_, names)| *names);
        if !names.is_empty() {
            let found = |name: &str, info: u32| {
                resolved.iter().find(|(i, id)| {
                    let mut fields = id.split(';');
                    *i == info && fields.next() == Some(name) && fields.nth(1).is_some_and(|arch| system.runs(arch))
                })
            };
            let mut ids = Vec::new();
            let mut complete = true;
            for name in names {
                if found(name, INFO_INSTALLED).is_some() {
                    continue;
                }
                match found(name, INFO_AVAILABLE) {
                    Some((_, id)) => ids.push(id.clone()),
                    None => complete = false,
                }
            }
            if complete {
                return Some(if ids.is_empty() { Plan::AlreadyInstalled } else { Plan::Packages(ids) });
            }
        }
        if let Some(vendor) =
            sources.vendor.iter().find(|vendor| Some(vendor.family) == system.family && vendor.arch == system.arch)
        {
            return Some(Plan::Vendor(vendor));
        }
    }
    match (sources.archive(os, arch), sources.website) {
        (Some(archive), _) => Some(Plan::Archive(archive)),
        (None, Some(website)) => Some(Plan::Website(website)),
        (None, None) => None,
    }
}

/// How an install is going, for the UI to poll.
#[derive(Default)]
pub struct Progress(Mutex<Status>);

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Status {
    /// What's happening ("Downloading…", "Waiting for your password…").
    pub text: String,
    /// How far along, 0 to 1, if known.
    pub fraction: Option<f32>,
}

impl Progress {
    pub fn get(&self) -> Status {
        self.0.lock().map(|status| status.clone()).unwrap_or_default()
    }

    fn set(&self, text: &str, fraction: Option<f32>) {
        if let Ok(mut status) = self.0.lock() {
            *status = Status { text: text.to_string(), fraction };
        }
    }
}

/// How an install ended.
#[derive(Debug, PartialEq)]
pub enum Outcome {
    /// Packages were installed: rescan.
    Installed,
    /// Its packages were installed already (rescan: maybe they weren't scanned).
    AlreadyInstalled,
    /// There's nothing to install on this system: open this page.
    Website(&'static str),
}

/// PackageKit, unless it isn't there (or `LIVE_KEYS_NO_PACKAGEKIT` is set, to
/// try the archive path on a system that has it).
fn packagekit() -> Option<packagekit::PackageKit> {
    if std::env::var_os("LIVE_KEYS_NO_PACKAGEKIT").is_some_and(|value| !value.is_empty()) {
        log::info!("LIVE_KEYS_NO_PACKAGEKIT is set: not using PackageKit");
        return None;
    }
    packagekit::PackageKit::connect()
}

/// What installing `sources`' plugin would do here, PackageKit's answer
/// included (no password needed, under a second). Blocking.
pub fn plan_install(sources: &'static Sources, progress: &Progress) -> Result<Plan<'static>> {
    if sources.website_only() {
        return Ok(Plan::Website(sources.website.expect("website_only")));
    }
    progress.set("Checking…", None);
    plan_with(packagekit().as_ref(), sources)
}

/// What installing each recommended plugin of `plugin_ids` would do here, as
/// [`plan_install`] (asking PackageKit, connected once); `None` where there's
/// nothing to install it from, or the answer failed (logged). For the UI to
/// say how each will be installed. Blocking (under a second).
pub fn plan_all(plugin_ids: &[&str]) -> Vec<Option<Plan<'static>>> {
    let packagekit = packagekit();
    plugin_ids
        .iter()
        .map(|id| {
            let sources = sources(id)?;
            if sources.website_only() {
                return Some(Plan::Website(sources.website.expect("website_only")));
            }
            plan_with(packagekit.as_ref(), sources).inspect_err(|err| log::warn!("planning {id}: {err:#}")).ok()
        })
        .collect()
}

fn plan_with(packagekit: Option<&packagekit::PackageKit>, sources: &'static Sources) -> Result<Plan<'static>> {
    let (os, arch) = (Os::current(), std::env::consts::ARCH);
    let planned = match packagekit {
        Some(packagekit) => {
            let system = System::parse(&packagekit.distro_id()?, &os_release_id_like());
            let names = system
                .family
                .and_then(|family| sources.packages.iter().find(|(f, _)| *f == family))
                .map_or(&[][..], |(_, names)| *names);
            let resolved = if names.is_empty() { Vec::new() } else { packagekit.resolve(names)? };
            log::info!("{system:?} resolved {resolved:?}");
            plan(sources, Some((&system, &resolved)), os, arch)
        }
        None => plan(sources, None, os, arch),
    };
    planned.context("Nothing to install it from on this system")
}

/// Installs the recommended plugin `plugin_id`, with the rest of its
/// [`Package`]: blocking (minutes, with
/// PackageKit's password dialog), so run it on a thread of its own. Its errors
/// read well as they are.
pub fn install(plugin_id: &str, progress: &Progress) -> Result<Outcome> {
    let package = package(plugin_id).with_context(|| format!("{plugin_id} isn't a recommended plugin"))?;
    let sources = &package.sources;
    if sources.website_only() {
        return Ok(Outcome::Website(sources.website.expect("website_only")));
    }
    progress.set("Checking…", None);
    let packagekit = packagekit();
    match plan_with(packagekit.as_ref(), sources)? {
        Plan::Packages(ids) => {
            packagekit.expect("planned with PackageKit").install_packages(&ids, progress)?;
            Ok(Outcome::Installed)
        }
        Plan::AlreadyInstalled => Ok(Outcome::AlreadyInstalled),
        Plan::Vendor(vendor) => {
            let file = download::fetch(vendor.url, vendor.sha256, progress)?;
            packagekit.expect("planned with PackageKit").install_file(&file, progress)?;
            Ok(Outcome::Installed)
        }
        Plan::Archive(archive) => {
            archive::install(package.name, archive, progress)?;
            Ok(Outcome::Installed)
        }
        Plan::Website(website) => Ok(Outcome::Website(website)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ARCHIVE: PluginArchive = PluginArchive {
        os: Os::Linux,
        arch: "x86_64",
        url: "https://x/synth.tar.gz",
        sha256: "",
        kind: ArchiveKind::TarGz,
        extract: &[],
    };

    const SOURCES: Sources = Sources {
        packages: &[(Family::Debian, &["synth", "synth-data"])],
        vendor: &[VendorPackage { family: Family::Debian, arch: "x86_64", url: "https://x/synth.deb", sha256: "" }],
        archives: &[ARCHIVE],
        website: Some("https://synth.example"),
    };

    fn ubuntu() -> System {
        System::parse("ubuntu;26.04;x86_64", "debian")
    }

    fn plan_here<'a>(sources: &'a Sources, system: Option<&System>, resolved: &[(u32, String)]) -> Option<Plan<'a>> {
        plan(sources, system.map(|system| (system, resolved)), Os::Linux, "x86_64")
    }

    #[test]
    fn system_from_distro_id() {
        assert_eq!(ubuntu(), System { family: Some(Family::Debian), arch: "x86_64".into() });
        // A derivative PackageKit names by its own id.
        assert_eq!(System::parse("tuxedo;24.04;x86_64", "ubuntu debian").family, Some(Family::Debian));
        assert_eq!(System::parse("gentoo;2.17;x86_64", "").family, None);
    }

    #[test]
    fn repositories_first_native_arch_only() {
        let resolved = [
            (INFO_AVAILABLE, "synth;1.0;i386;ubuntu".to_string()),
            (INFO_AVAILABLE, "synth;1.0;amd64;ubuntu".to_string()),
            (INFO_INSTALLED, "synth-data;1.0;all;installed".to_string()),
        ];
        assert_eq!(plan_here(&SOURCES, Some(&ubuntu()), &resolved), Some(Plan::Packages(vec!["synth;1.0;amd64;ubuntu".into()])));
        let installed = [
            (INFO_INSTALLED, "synth;1.0;amd64;installed".to_string()),
            (INFO_AVAILABLE, "synth;1.1;amd64;ubuntu".to_string()),
            (INFO_INSTALLED, "synth-data;1.0;all;installed".to_string()),
        ];
        assert_eq!(plan_here(&SOURCES, Some(&ubuntu()), &installed), Some(Plan::AlreadyInstalled));
    }

    #[test]
    fn vendor_then_archive_then_website() {
        // Only the foreign architecture, and one of two packages: the vendor's.
        let resolved = [
            (INFO_AVAILABLE, "synth;1.0;i386;ubuntu".to_string()),
            (INFO_AVAILABLE, "synth-data;1.0;all;ubuntu".to_string()),
        ];
        assert!(matches!(plan_here(&SOURCES, Some(&ubuntu()), &resolved), Some(Plan::Vendor(_))));
        // No package for Fedora: the archive, as without PackageKit.
        let fedora = System::parse("fedora;43;x86_64", "");
        assert_eq!(plan_here(&SOURCES, Some(&fedora), &[]), Some(Plan::Archive(&ARCHIVE)));
        assert_eq!(plan_here(&SOURCES, None, &[]), Some(Plan::Archive(&ARCHIVE)));
        // No archive for this system either.
        let arm = System::parse("ubuntu;26.04;aarch64", "");
        assert_eq!(plan(&SOURCES, Some((&arm, &[])), Os::Linux, "aarch64"), Some(Plan::Website("https://synth.example")));
        assert_eq!(plan(&SOURCES, None, Os::Windows, "x86_64"), Some(Plan::Website("https://synth.example")));
        let nothing = Sources { packages: &[], vendor: &[], archives: &[], website: None };
        assert_eq!(plan_here(&nothing, None, &[]), None);
    }
}
