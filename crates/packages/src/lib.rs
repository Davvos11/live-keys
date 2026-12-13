//! Installing live-keys' recommended third-party plugins (`docs/design/plugins.md`,
//! Part D): where each comes from ([`Sources`], per plugin id in [`sources`]), and
//! installing it through PackageKit ([`install`]). UI-independent: the instrument
//! picker's cards use it, and so will the "Sounds and plugins" view.
//!
//! The rule, per plugin: the distribution's package if the system's repositories
//! have it; else the vendor's package for this distribution family and
//! architecture (downloaded, checked against its pinned SHA-256, installed as a
//! file); else its website, for the caller to open. "Installed" is decided by the
//! plugin scan, not by packages: after [`Outcome::Installed`] the caller rescans.

mod download;
mod packagekit;
mod recommended;

use std::sync::Mutex;

use anyhow::{Context, Result};

pub use recommended::sources;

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
    /// Its website, for when there's nothing to install from (Vital needs an
    /// account to download).
    pub website: Option<&'static str>,
}

impl Sources {
    /// Whether the only way to get it is its website: a card offers "Get it"
    /// rather than "Install".
    pub fn website_only(&self) -> bool {
        self.packages.is_empty() && self.vendor.is_empty() && self.website.is_some()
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
    Website(&'static str),
}

/// PackageKit's `Package` info values.
const INFO_INSTALLED: u32 = 1;
const INFO_AVAILABLE: u32 = 2;

/// Decides from what `Resolve` said about the family's package names
/// (`(info, package id)`): the repositories' packages if they have every one
/// (or every one is installed); else the vendor's package for this system;
/// else the website. `None` when there's nothing at all.
fn plan<'a>(sources: &'a Sources, system: &System, resolved: &[(u32, String)]) -> Option<Plan<'a>> {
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
    let vendor = sources
        .vendor
        .iter()
        .find(|vendor| Some(vendor.family) == system.family && vendor.arch == system.arch);
    match (vendor, sources.website) {
        (Some(vendor), _) => Some(Plan::Vendor(vendor)),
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

/// What installing `sources`' plugin would do here: asks PackageKit (no
/// password needed, under a second). Blocking.
pub fn plan_install(sources: &'static Sources, progress: &Progress) -> Result<Plan<'static>> {
    if sources.website_only() {
        return Ok(Plan::Website(sources.website.expect("website_only")));
    }
    progress.set("Checking…", None);
    let packagekit = packagekit::PackageKit::connect()?;
    plan_with(&packagekit, sources)
}

fn plan_with(packagekit: &packagekit::PackageKit, sources: &'static Sources) -> Result<Plan<'static>> {
    let system = System::parse(&packagekit.distro_id()?, &os_release_id_like());
    let names = system
        .family
        .and_then(|family| sources.packages.iter().find(|(f, _)| *f == family))
        .map_or(&[][..], |(_, names)| *names);
    let resolved = if names.is_empty() { Vec::new() } else { packagekit.resolve(names)? };
    log::info!("{system:?} resolved {resolved:?}");
    plan(sources, &system, &resolved).context("No package of it for this system")
}

/// Installs `sources`' plugin: blocking (minutes, with the password dialog), so
/// run it on a thread of its own. Its errors read well as they are.
pub fn install(sources: &'static Sources, progress: &Progress) -> Result<Outcome> {
    if sources.website_only() {
        return Ok(Outcome::Website(sources.website.expect("website_only")));
    }
    progress.set("Checking…", None);
    let packagekit = packagekit::PackageKit::connect()?;
    match plan_with(&packagekit, sources)? {
        Plan::Packages(ids) => {
            packagekit.install_packages(&ids, progress)?;
            Ok(Outcome::Installed)
        }
        Plan::AlreadyInstalled => Ok(Outcome::AlreadyInstalled),
        Plan::Vendor(vendor) => {
            let file = download::fetch(vendor, progress)?;
            packagekit.install_file(&file, progress)?;
            Ok(Outcome::Installed)
        }
        Plan::Website(website) => Ok(Outcome::Website(website)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCES: Sources = Sources {
        packages: &[(Family::Debian, &["synth", "synth-data"])],
        vendor: &[VendorPackage { family: Family::Debian, arch: "x86_64", url: "https://x/synth.deb", sha256: "" }],
        website: Some("https://synth.example"),
    };

    fn ubuntu() -> System {
        System::parse("ubuntu;26.04;x86_64", "debian")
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
        assert_eq!(plan(&SOURCES, &ubuntu(), &resolved), Some(Plan::Packages(vec!["synth;1.0;amd64;ubuntu".into()])));
        let installed = [
            (INFO_INSTALLED, "synth;1.0;amd64;installed".to_string()),
            (INFO_AVAILABLE, "synth;1.1;amd64;ubuntu".to_string()),
            (INFO_INSTALLED, "synth-data;1.0;all;installed".to_string()),
        ];
        assert_eq!(plan(&SOURCES, &ubuntu(), &installed), Some(Plan::AlreadyInstalled));
    }

    #[test]
    fn vendor_then_website() {
        // Only the foreign architecture, and one of two packages: the vendor's.
        let resolved = [
            (INFO_AVAILABLE, "synth;1.0;i386;ubuntu".to_string()),
            (INFO_AVAILABLE, "synth-data;1.0;all;ubuntu".to_string()),
        ];
        assert!(matches!(plan(&SOURCES, &ubuntu(), &resolved), Some(Plan::Vendor(_))));
        let arm = System::parse("ubuntu;26.04;aarch64", "");
        assert_eq!(plan(&SOURCES, &arm, &[]), Some(Plan::Website("https://synth.example")));
        let fedora = System::parse("fedora;43;x86_64", "");
        assert_eq!(plan(&SOURCES, &fedora, &[]), Some(Plan::Website("https://synth.example")));
    }
}
