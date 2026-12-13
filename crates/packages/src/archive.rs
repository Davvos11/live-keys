//! The plugin download: a vendor's archive, pinned by our own SHA-256, unpacked
//! into the per-user plugin folders, for when PackageKit can't install the
//! plugin (no PackageKit, no package for this distribution, Windows, macOS).
//!
//! Archives are untrusted data: our own unpacking keeps file modes and symlinks
//! (macOS bundles need them) but refuses any entry that would land outside its
//! target (absolute paths, `..`, symlinks pointing out of the item, writes
//! through a symlink). Each item is unpacked into a hidden temporary folder in
//! its target folder (the same filesystem), then renamed into place, so a
//! failed install leaves nothing half-installed. What was put in place is
//! recorded in a manifest (`<data dir>/live-keys/plugin-downloads.json`), per
//! package ([`crate::Package::name`]: one archive can hold many plugins), so
//! Remove deletes exactly that.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read, Seek};
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::{Progress, download};

/// An operating system an archive is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Os {
    Linux,
    Windows,
    MacOs,
}

impl Os {
    /// The one live-keys runs on.
    pub const fn current() -> Self {
        if cfg!(windows) {
            Os::Windows
        } else if cfg!(target_os = "macos") {
            Os::MacOs
        } else {
            Os::Linux
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ArchiveKind {
    TarGz,
    TarXz,
    Zip,
    /// 7z (LZMA, LZMA2, BCJ and BCJ2; no encryption).
    SevenZ,
}

/// Where an item of an archive goes: a per-user plugin folder, or the user's
/// data folder (a plugin's factory data).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Folder {
    Clap,
    Vst3,
    Lv2,
    /// `$XDG_DATA_HOME` (`~/.local/share`) on Linux; Application Support on
    /// macOS, `%APPDATA%` on Windows.
    Data,
}

impl Folder {
    const ALL: [Folder; 4] = [Folder::Clap, Folder::Vst3, Folder::Lv2, Folder::Data];

    /// The folder on `os` (the per-user folders of the VST3 and CLAP specs,
    /// LV2's own); `None` without a home folder.
    pub fn path(self, os: Os) -> Option<PathBuf> {
        let named = |clap: &str, vst3: &str, lv2: &str| match self {
            Folder::Clap => clap.to_string(),
            Folder::Vst3 => vst3.to_string(),
            Folder::Lv2 => lv2.to_string(),
            Folder::Data => unreachable!("handled below"),
        };
        if self == Folder::Data {
            return dirs::data_dir();
        }
        match os {
            Os::Linux => dirs::home_dir().map(|home| home.join(named(".clap", ".vst3", ".lv2"))),
            Os::Windows if self == Folder::Lv2 => dirs::data_dir().map(|dir| dir.join("LV2")),
            Os::Windows => dirs::data_local_dir().map(|dir| dir.join("Programs").join("Common").join(named("CLAP", "VST3", ""))),
            Os::MacOs => dirs::home_dir().map(|home| home.join("Library/Audio/Plug-Ins").join(named("CLAP", "VST3", "LV2"))),
        }
    }

    /// Whether an item already there that isn't ours stops the install (a
    /// plugin), or is left as it is and used (a plugin's data, from an
    /// earlier install of the user's own).
    fn refuses_foreign(self) -> bool {
        self != Folder::Data
    }
}

/// An item to take from an archive: a file or folder at `path` inside it
/// (`/`-separated, as the archive names it, leading `./` ignored), put in
/// `folder` under its own name.
#[derive(Debug, PartialEq)]
pub struct Extract {
    pub path: &'static str,
    pub folder: Folder,
}

/// A vendor's archive of a plugin, pinned.
#[derive(Debug, PartialEq)]
pub struct PluginArchive {
    pub os: Os,
    /// As Rust names it (`std::env::consts::ARCH`: `x86_64`, `aarch64`).
    pub arch: &'static str,
    pub url: &'static str,
    pub sha256: &'static str,
    pub kind: ArchiveKind,
    pub extract: &'static [Extract],
}

/// Downloads `archive`, checks it, unpacks its items into place and records
/// them as the package `package`'s. Blocking.
pub fn install(package: &str, archive: &PluginArchive, progress: &Progress) -> Result<()> {
    let file = download::fetch(archive.url, archive.sha256, progress)?;
    let result = install_from(package, archive, &file, progress, &Paths::current()?);
    // Unpacked (or not worth keeping): the next try downloads it again.
    let _ = fs::remove_file(&file);
    result
}

/// Where things go: the folders and the manifest (scratch ones in tests).
struct Paths {
    folders: Vec<(Folder, PathBuf)>,
    manifest: PathBuf,
}

impl Paths {
    fn current() -> Result<Self> {
        let os = Os::current();
        let folders = Folder::ALL.iter().filter_map(|&folder| Some((folder, folder.path(os)?))).collect();
        let manifest = dirs::data_dir().context("no data folder")?.join("live-keys/plugin-downloads.json");
        Ok(Self { folders, manifest })
    }

    fn folder(&self, folder: Folder) -> Result<&Path> {
        self.folders
            .iter()
            .find(|(f, _)| *f == folder)
            .map(|(_, path)| path.as_path())
            .with_context(|| format!("no {folder:?} folder"))
    }

    /// Whether `path` is an item directly in one of the folders (what a
    /// manifest may name).
    fn holds(&self, path: &Path) -> bool {
        path.parent().is_some_and(|parent| self.folders.iter().any(|(_, folder)| folder == parent))
            && path.file_name().is_some_and(|name| !name.to_string_lossy().starts_with('.'))
    }
}

/// The prefix of the temporary folders items are unpacked into.
const STAGING_PREFIX: &str = ".live-keys-unpack-";

fn install_from(package: &str, archive: &PluginArchive, file: &Path, progress: &Progress, paths: &Paths) -> Result<()> {
    let mut manifest = Manifest::load(&paths.manifest);
    let ours = manifest.packages.values().flat_map(|entry| entry.paths.iter()).cloned().collect::<Vec<_>>();
    // Per item: its target, and where it's unpacked (`None`: a foreign copy of
    // its data is used as it is).
    let mut items = Vec::new();
    // Each folder cleaned once, before any item's staging folder is made in it.
    for extract in archive.extract {
        let folder = paths.folder(extract.folder)?;
        if fs::symlink_metadata(folder).is_ok() {
            remove_stale_staging(folder);
        }
    }
    for extract in archive.extract {
        let folder = paths.folder(extract.folder)?;
        let name = item_name(extract.path)?;
        let target = folder.join(name);
        fs::create_dir_all(folder).with_context(|| format!("creating {}", folder.display()))?;
        if fs::symlink_metadata(&target).is_ok() && !ours.contains(&target) {
            if extract.folder.refuses_foreign() {
                bail!("{} is there already (not installed by live-keys)", target.display());
            }
            log::info!("keeping the {} that's there already", target.display());
            items.push((extract, target, None));
            continue;
        }
        let staging = tempfile::Builder::new()
            .prefix(STAGING_PREFIX)
            .tempdir_in(folder)
            .with_context(|| format!("writing in {}", folder.display()))?;
        items.push((extract, target, Some(staging)));
    }
    let wanted: Vec<(&str, &Path)> = items
        .iter()
        .filter_map(|(extract, _, staging)| Some((extract.path, staging.as_ref()?.path())))
        .collect();
    progress.set("Unpacking…", None);
    unpack(archive.kind, file, &wanted, progress)?;
    for (extract, _, staging) in &items {
        if let Some(staging) = staging
            && fs::symlink_metadata(staging.path().join(item_name(extract.path)?)).is_err()
        {
            bail!("The download doesn't contain {}", extract.path);
        }
    }
    // Into place; undone if one of them fails.
    let mut placed: Vec<(PathBuf, PathBuf, Option<PathBuf>)> = Vec::new();
    let mut result = Ok(());
    for (extract, target, staging) in &items {
        let Some(staging) = staging else { continue };
        let unpacked = staging.path().join(item_name(extract.path)?);
        // An older copy of ours moves into the staging folder, deleted with it.
        let old = staging.path().join(".old");
        let had_old = fs::symlink_metadata(target).is_ok();
        if had_old && let Err(err) = fs::rename(target, &old) {
            result = Err(err).with_context(|| format!("replacing {}", target.display()));
            break;
        }
        if let Err(err) = fs::rename(&unpacked, target) {
            if had_old {
                let _ = fs::rename(&old, target);
            }
            result = Err(err).with_context(|| format!("writing {}", target.display()));
            break;
        }
        placed.push((unpacked, target.clone(), had_old.then_some(old)));
    }
    if let Err(err) = result {
        for (unpacked, target, old) in placed.into_iter().rev() {
            let _ = fs::rename(&target, &unpacked);
            if let Some(old) = old {
                let _ = fs::rename(&old, &target);
            }
        }
        return Err(err);
    }
    let recorded = items.iter().filter(|(_, _, staging)| staging.is_some()).map(|(_, target, _)| target.clone()).collect();
    manifest.packages.insert(package.to_string(), Entry { url: archive.url.to_string(), paths: recorded });
    manifest.save(&paths.manifest)
}

/// The name an item gets in its folder: the last part of its path.
fn item_name(path: &str) -> Result<&str> {
    path.trim_end_matches('/').rsplit('/').next().filter(|name| !name.is_empty() && *name != "." && *name != "..").context("an item without a name")
}

/// Deletes what an interrupted install left in `folder`.
fn remove_stale_staging(folder: &Path) {
    let Ok(entries) = fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        if entry.file_name().to_string_lossy().starts_with(STAGING_PREFIX) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

/// The packages installed from archives, by name, and what each put where.
#[derive(Serialize, Deserialize)]
struct Manifest {
    version: u32,
    packages: BTreeMap<String, Entry>,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    /// The archive it came from.
    url: String,
    paths: Vec<PathBuf>,
}

impl Manifest {
    const VERSION: u32 = 1;

    fn load(path: &Path) -> Self {
        fs::read(path)
            .ok()
            .and_then(|bytes| match serde_json::from_slice::<Manifest>(&bytes) {
                Ok(manifest) => Some(manifest),
                Err(err) => {
                    log::error!("{}: {err}", path.display());
                    None
                }
            })
            .unwrap_or(Manifest { version: Self::VERSION, packages: BTreeMap::new() })
    }

    fn save(&self, path: &Path) -> Result<()> {
        let dir = path.parent().context("a manifest without a folder")?;
        fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer_pretty(&mut file, self)?;
        file.persist(path).with_context(|| format!("writing {}", path.display()))?;
        Ok(())
    }
}

/// The packages installed from archives, by [`crate::Package::name`].
pub fn installed_packages() -> Vec<String> {
    let Ok(paths) = Paths::current() else { return Vec::new() };
    Manifest::load(&paths.manifest).packages.into_keys().collect()
}

/// The plugin ids installed from archives (whose Remove deletes them): the
/// exact ids of [`installed_packages`]' plugins. A package's plugins matched
/// by prefix aren't listed: check those with [`crate::Package::has`].
pub fn installed() -> Vec<String> {
    installed_packages()
        .iter()
        .filter_map(|name| crate::recommended::by_name(name))
        .flat_map(|package| package.plugins.iter().filter(|id| !id.ends_with('*')).map(|id| id.to_string()))
        .collect()
}

/// Deletes what installing `plugin_id`'s package from its archive put in
/// place: the package's other plugins go too. Blocking.
pub fn remove(plugin_id: &str) -> Result<()> {
    let package = crate::package(plugin_id).with_context(|| format!("{plugin_id} isn't a recommended plugin"))?;
    remove_with(package.name, &Paths::current()?)
}

fn remove_with(package: &str, paths: &Paths) -> Result<()> {
    let mut manifest = Manifest::load(&paths.manifest);
    let entry = manifest.packages.get(package).with_context(|| format!("{package} wasn't installed by live-keys"))?;
    for path in &entry.paths {
        // A manifest only ever names items in the folders.
        if !paths.holds(path) {
            log::error!("not removing {}: not in a plugin folder", path.display());
            continue;
        }
        let removed = match fs::symlink_metadata(path) {
            Ok(meta) if meta.is_dir() => fs::remove_dir_all(path),
            Ok(_) => fs::remove_file(path),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(err),
        };
        removed.with_context(|| format!("removing {}", path.display()))?;
    }
    manifest.packages.remove(package);
    manifest.save(&paths.manifest)
}

/// Counts what's read of the archive file, for the progress bar.
struct Counting<'a, R> {
    inner: R,
    done: u64,
    total: u64,
    progress: &'a Progress,
}

impl<R: Read> Read for Counting<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let read = self.inner.read(buf)?;
        let before = self.done * 100 / self.total.max(1);
        self.done += read as u64;
        if self.done * 100 / self.total.max(1) != before {
            self.progress.set("Unpacking…", Some(self.done as f32 / self.total.max(1) as f32));
        }
        Ok(read)
    }
}

impl<R: Seek> Seek for Counting<'_, R> {
    fn seek(&mut self, pos: io::SeekFrom) -> io::Result<u64> {
        let at = self.inner.seek(pos)?;
        self.done = at;
        Ok(at)
    }
}

/// Unpacks the items of `file` at the archive paths in `wanted` into their
/// folders (each item under its own name). Everything else is skipped.
fn unpack(kind: ArchiveKind, file: &Path, wanted: &[(&str, &Path)], progress: &Progress) -> Result<()> {
    let opened = fs::File::open(file).with_context(|| format!("reading {}", file.display()))?;
    let total = opened.metadata()?.len();
    let reader = Counting { inner: io::BufReader::new(opened), done: 0, total, progress };
    let mut unpacker = Unpacker::new(wanted)?;
    match kind {
        ArchiveKind::TarGz => unpack_tar(flate2::read::GzDecoder::new(reader), &mut unpacker)?,
        ArchiveKind::TarXz => unpack_tar(lzma_rust2::XzReader::new(reader, true), &mut unpacker)?,
        ArchiveKind::Zip => unpack_zip(reader, &mut unpacker)?,
        ArchiveKind::SevenZ => unpack_7z(reader, &mut unpacker)?,
    }
    unpacker.finish()
}

fn unpack_tar(reader: impl Read, unpacker: &mut Unpacker) -> Result<()> {
    let mut archive = tar::Archive::new(reader);
    for entry in archive.entries().context("The download isn't a valid archive")? {
        let mut entry = entry.context("The download isn't a valid archive")?;
        let path = entry.path()?.into_owned();
        let mode = entry.header().mode().unwrap_or(0o644);
        match entry.header().entry_type() {
            tar::EntryType::Directory => unpacker.dir(&path, mode)?,
            tar::EntryType::Regular | tar::EntryType::Continuous => unpacker.file(&path, mode, &mut entry)?,
            tar::EntryType::Symlink => {
                let target = entry.link_name()?.context("a symlink without a target")?.into_owned();
                unpacker.symlink(&path, &target)?;
            }
            tar::EntryType::Link => {
                let target = entry.link_name()?.context("a link without a target")?.into_owned();
                unpacker.hard_link(&path, &target)?;
            }
            // PAX and GNU long-name headers are read by `tar` itself.
            tar::EntryType::XHeader | tar::EntryType::XGlobalHeader | tar::EntryType::GNULongName | tar::EntryType::GNULongLink => {}
            other => log::warn!("skipping {} ({other:?})", path.display()),
        }
    }
    Ok(())
}

fn unpack_zip(reader: impl Read + Seek, unpacker: &mut Unpacker) -> Result<()> {
    let mut archive = zip::ZipArchive::new(reader).context("The download isn't a valid archive")?;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).context("The download isn't a valid archive")?;
        let path = PathBuf::from(entry.name().context("The download isn't a valid archive")?.as_ref());
        let mode = entry.unix_mode().unwrap_or(if entry.is_dir() { 0o755 } else { 0o644 });
        if entry.is_dir() {
            unpacker.dir(&path, mode)?;
        } else if entry.is_symlink() {
            let mut target = String::new();
            entry.read_to_string(&mut target)?;
            unpacker.symlink(&path, Path::new(&target))?;
        } else {
            unpacker.file(&path, mode, &mut entry)?;
        }
    }
    Ok(())
}

/// 7-Zip on Unix keeps an entry's `st_mode` in the high 16 bits of its
/// Windows attributes, flagged by this bit.
const SEVEN_Z_UNIX_MODE: u32 = 0x8000;
const S_IFMT: u32 = 0o170_000;
const S_IFDIR: u32 = 0o040_000;
const S_IFLNK: u32 = 0o120_000;

fn unpack_7z(reader: impl Read + Seek, unpacker: &mut Unpacker) -> Result<()> {
    let mut archive = sevenz_rust2::ArchiveReader::new(reader, sevenz_rust2::Password::empty())
        .context("The download isn't a valid archive")?;
    // The reader wants its own error type back: ours waits here.
    let mut failed = None;
    let result = archive.for_each_entries_with_decision(|entry, contents| {
        if entry.is_anti_item() {
            return Ok(sevenz_rust2::EntryDecision::Continue);
        }
        let path = PathBuf::from(entry.name());
        let attributes = entry.windows_attributes();
        let mode = (entry.has_windows_attributes && attributes & SEVEN_Z_UNIX_MODE != 0).then_some(attributes >> 16);
        let placed = match mode {
            Some(mode) if mode & S_IFMT == S_IFLNK => {
                let mut target = String::new();
                contents.take(4096).read_to_string(&mut target)?;
                unpacker.symlink(&path, Path::new(&target))
            }
            Some(mode) if mode & S_IFMT == S_IFDIR => unpacker.dir(&path, mode),
            _ if entry.is_directory() => unpacker.dir(&path, mode.unwrap_or(0o755)),
            mode => unpacker.file(&path, mode.unwrap_or(0o644), contents),
        };
        Ok(match placed {
            Ok(()) => sevenz_rust2::EntryDecision::Continue,
            Err(err) => {
                failed = Some(err);
                sevenz_rust2::EntryDecision::Stop
            }
        })
    });
    if let Some(err) = failed {
        return Err(err);
    }
    result.context("The download isn't a valid archive")
}

/// Places an archive's entries: each one under a wanted item into that item's
/// folder, refusing anything that would land outside it.
struct Unpacker {
    /// The items' paths in the archive (as plain parts) and their folders.
    wanted: Vec<(Vec<String>, PathBuf)>,
    /// Folders and their modes, set once everything is in (a read-only folder
    /// would refuse its own contents).
    dirs: Vec<(PathBuf, u32)>,
}

impl Unpacker {
    fn new(wanted: &[(&str, &Path)]) -> Result<Self> {
        let wanted = wanted
            .iter()
            .map(|(path, folder)| Ok((parts(Path::new(path))?, folder.to_path_buf())))
            .collect::<Result<_>>()?;
        Ok(Self { wanted, dirs: Vec::new() })
    }

    /// Where the entry at `path` goes: its folder, and its path below that
    /// folder as parts (the item's name first); `None` if it isn't wanted.
    fn place(&self, path: &Path) -> Result<Option<(&Path, Vec<String>)>> {
        let parts = parts(path)?;
        for (item, folder) in &self.wanted {
            if parts.len() >= item.len() && parts[..item.len()] == item[..] {
                let below = parts[item.len() - 1..].to_vec();
                return Ok(Some((folder.as_path(), below)));
            }
        }
        Ok(None)
    }

    /// The entry's destination, its parent folders created; refused if a
    /// folder on the way is a symlink (writing through it could land
    /// anywhere). Whatever non-folder is there already is removed.
    fn destination(folder: &Path, below: &[String]) -> Result<PathBuf> {
        let mut dest = folder.to_path_buf();
        for part in &below[..below.len() - 1] {
            dest.push(part);
            match fs::symlink_metadata(&dest) {
                Ok(meta) if meta.file_type().is_symlink() => bail!("The download has an entry below a symlink ({})", below.join("/")),
                Ok(meta) if meta.is_dir() => {}
                Ok(_) => bail!("The download has an entry below a file ({})", below.join("/")),
                Err(_) => fs::create_dir(&dest).with_context(|| format!("creating {}", dest.display()))?,
            }
        }
        dest.push(&below[below.len() - 1]);
        if let Ok(meta) = fs::symlink_metadata(&dest)
            && !meta.is_dir()
        {
            fs::remove_file(&dest)?;
        }
        Ok(dest)
    }

    fn dir(&mut self, path: &Path, mode: u32) -> Result<()> {
        let Some((folder, below)) = self.place(path)? else { return Ok(()) };
        let dest = Self::destination(folder, &below)?;
        if fs::symlink_metadata(&dest).is_err() {
            fs::create_dir(&dest).with_context(|| format!("creating {}", dest.display()))?;
        }
        self.dirs.push((dest, mode));
        Ok(())
    }

    fn file(&mut self, path: &Path, mode: u32, contents: &mut (impl Read + ?Sized)) -> Result<()> {
        let Some((folder, below)) = self.place(path)? else { return Ok(()) };
        let dest = Self::destination(folder, &below)?;
        let mut file = fs::File::create(&dest).with_context(|| format!("writing {}", dest.display()))?;
        io::copy(contents, &mut file).with_context(|| format!("writing {}", dest.display()))?;
        set_mode(&dest, mode & 0o777)
    }

    /// A symlink, if its target stays inside its item.
    fn symlink(&mut self, path: &Path, target: &Path) -> Result<()> {
        let Some((folder, below)) = self.place(path)? else { return Ok(()) };
        // (The item itself can't be one: it would point beside itself.)
        if below.len() < 2 || !stays_inside(&below, target) {
            bail!("The download has a symlink pointing outside it ({} → {})", below.join("/"), target.display());
        }
        let dest = Self::destination(folder, &below)?;
        make_symlink(target, &dest)
    }

    /// A hard link: a copy of the entry it names, which must be in the same
    /// item and unpacked already.
    fn hard_link(&mut self, path: &Path, target: &Path) -> Result<()> {
        let Some((folder, below)) = self.place(path)? else { return Ok(()) };
        let Some((target_folder, target_below)) = self.place(target)? else {
            bail!("The download has a link to an entry outside its item ({})", below.join("/"));
        };
        if target_folder != folder || target_below.first() != below.first() {
            bail!("The download has a link to an entry outside its item ({})", below.join("/"));
        }
        let source = target_below.iter().fold(folder.to_path_buf(), |path, part| path.join(part));
        let meta = fs::symlink_metadata(&source).with_context(|| format!("The download links to a missing entry ({})", below.join("/")))?;
        if !meta.is_file() {
            bail!("The download links to something not a file ({})", below.join("/"));
        }
        let dest = Self::destination(folder, &below)?;
        fs::copy(&source, &dest).with_context(|| format!("writing {}", dest.display()))?;
        Ok(())
    }

    /// Sets the folders' modes, innermost first (always readable, writable and
    /// listable by the user: Remove must be able to delete them).
    fn finish(self) -> Result<()> {
        let mut dirs = self.dirs;
        dirs.sort_by_key(|(path, _)| std::cmp::Reverse(path.components().count()));
        for (path, mode) in dirs {
            set_mode(&path, (mode & 0o777) | 0o700)?;
        }
        Ok(())
    }
}

/// An archive path as plain parts (`.` dropped); refused if it's absolute or
/// climbs (`..`).
fn parts(path: &Path) -> Result<Vec<String>> {
    let mut parts = Vec::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => parts.push(part.to_string_lossy().into_owned()),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                bail!("The download has an entry outside it ({})", path.display())
            }
        }
    }
    if parts.is_empty() {
        // The archive's root (`./`): never an item.
        parts.push(".".into());
    }
    Ok(parts)
}

/// Whether a symlink at `below` (its item's name first) pointing at `target`
/// stays inside the item, read as written (a relative path; `..` only as far
/// as the item's top).
fn stays_inside(below: &[String], target: &Path) -> bool {
    let mut depth = below.len() - 1;
    for component in target.components() {
        match component {
            Component::Normal(_) => depth += 1,
            Component::CurDir => {}
            Component::ParentDir if depth > 1 => depth -= 1,
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return false,
        }
    }
    depth >= 1
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).with_context(|| format!("setting {}'s mode", path.display()))
}

#[cfg(not(unix))]
fn set_mode(_path: &Path, _mode: u32) -> Result<()> {
    Ok(())
}

#[cfg(unix)]
fn make_symlink(target: &Path, dest: &Path) -> Result<()> {
    std::os::unix::fs::symlink(target, dest).with_context(|| format!("writing {}", dest.display()))
}

#[cfg(not(unix))]
fn make_symlink(_target: &Path, dest: &Path) -> Result<()> {
    bail!("The download has a symlink ({}), which this system can't unpack", dest.display())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// An archive's `entries`: (path, kind) where kind is a file's contents and
    /// mode, a folder, or a symlink's target.
    enum Item<'a> {
        File(&'a str, u32),
        Dir,
        Symlink(&'a str),
    }

    fn tar_gz(dir: &Path, entries: &[(&str, Item<'_>)]) -> PathBuf {
        let path = dir.join("test.tar.gz");
        let gz = flate2::write::GzEncoder::new(fs::File::create(&path).unwrap(), flate2::Compression::fast());
        let mut builder = tar::Builder::new(gz);
        for (name, item) in entries {
            let mut header = tar::Header::new_gnu();
            // Written raw: `set_path` itself refuses `..`.
            let bytes = name.as_bytes();
            header.as_old_mut().name[..bytes.len()].copy_from_slice(bytes);
            match item {
                Item::File(contents, mode) => {
                    header.set_entry_type(tar::EntryType::Regular);
                    header.set_size(contents.len() as u64);
                    header.set_mode(*mode);
                    header.set_cksum();
                    builder.append(&header, contents.as_bytes()).unwrap();
                }
                Item::Dir => {
                    header.set_entry_type(tar::EntryType::Directory);
                    header.set_mode(0o755);
                    header.set_size(0);
                    header.set_cksum();
                    builder.append(&header, io::empty()).unwrap();
                }
                Item::Symlink(target) => {
                    header.set_entry_type(tar::EntryType::Symlink);
                    header.set_size(0);
                    header.set_mode(0o777);
                    let bytes = target.as_bytes();
                    header.as_old_mut().linkname[..bytes.len()].copy_from_slice(bytes);
                    header.set_cksum();
                    builder.append(&header, io::empty()).unwrap();
                }
            }
        }
        builder.into_inner().unwrap().finish().unwrap();
        path
    }

    const S_IFREG: u32 = 0o100_000;

    /// A 7z of `entries`, modes and symlinks as 7-Zip on Unix stores them.
    fn seven_z(dir: &Path, entries: &[(&str, Item<'_>)]) -> PathBuf {
        let path = dir.join("test.7z");
        let mut writer = sevenz_rust2::ArchiveWriter::create(&path).unwrap();
        for (name, item) in entries {
            let (mut entry, mode, contents) = match item {
                Item::File(contents, mode) => (sevenz_rust2::ArchiveEntry::new_file(name), S_IFREG | mode, contents.as_bytes()),
                Item::Dir => (sevenz_rust2::ArchiveEntry::new_directory(name), S_IFDIR | 0o755, &[][..]),
                Item::Symlink(target) => (sevenz_rust2::ArchiveEntry::new_file(name), S_IFLNK | 0o777, target.as_bytes()),
            };
            entry.has_windows_attributes = true;
            entry.windows_attributes = SEVEN_Z_UNIX_MODE | (mode << 16);
            let reader = (!entry.is_directory).then_some(contents);
            writer.push_archive_entry(entry, reader).unwrap();
        }
        writer.finish().unwrap();
        path
    }

    /// Writes an archive of `entries` in a folder.
    type Write = fn(&Path, &[(&str, Item<'_>)]) -> PathBuf;

    /// Each kind of archive the tests write, and its writer.
    const KINDS: [(ArchiveKind, Write); 2] =
        [(ArchiveKind::TarGz, tar_gz), (ArchiveKind::SevenZ, seven_z)];

    fn unpack_into(kind: ArchiveKind, file: &Path, item: &str, out: &Path) -> Result<()> {
        unpack(kind, file, &[(item, out)], &Progress::default())
    }

    #[test]
    fn keeps_modes_and_inner_symlinks_skips_the_rest() {
        for (kind, write) in KINDS {
            let dir = tempfile::tempdir().unwrap();
            let out = dir.path().join("out");
            fs::create_dir(&out).unwrap();
            let file = write(
                dir.path(),
                &[
                    ("./", Item::Dir),
                    ("./pkg/", Item::Dir),
                    ("./pkg/README", Item::File("skip me", 0o644)),
                    ("./pkg/Synth.vst3/", Item::Dir),
                    ("./pkg/Synth.vst3/Contents/", Item::Dir),
                    ("./pkg/Synth.vst3/Contents/synth.so", Item::File("elf", 0o755)),
                    ("./pkg/Synth.vst3/Contents/data", Item::File("data", 0o600)),
                    ("./pkg/Synth.vst3/Current", Item::Symlink("Contents")),
                    ("./pkg/Synth.vst3/Contents/self", Item::Symlink("../Contents/synth.so")),
                ],
            );
            unpack_into(kind, &file, "pkg/Synth.vst3", &out).unwrap();
            let bundle = out.join("Synth.vst3");
            let mode = |path: &Path| fs::symlink_metadata(path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&bundle.join("Contents/synth.so")), 0o755, "{kind:?}");
            assert_eq!(mode(&bundle.join("Contents/data")), 0o600, "{kind:?}");
            assert_eq!(fs::read_link(bundle.join("Current")).unwrap(), Path::new("Contents"), "{kind:?}");
            assert_eq!(fs::read_to_string(bundle.join("Contents/self")).unwrap(), "elf", "{kind:?}");
            assert!(!out.join("README").exists());
            assert_eq!(fs::read_dir(&out).unwrap().count(), 1, "{kind:?}");
        }
    }

    #[test]
    fn refuses_entries_escaping_their_item() {
        let cases: &[&[(&str, Item<'_>)]] = &[
            &[("pkg/Synth.clap/../../evil", Item::File("x", 0o644))],
            &[("/pkg/Synth.clap", Item::File("x", 0o644))],
            &[("pkg/Synth.clap/link", Item::Symlink("/etc"))],
            &[("pkg/Synth.clap/link", Item::Symlink("../other"))],
            &[("pkg/Synth.clap/a/link", Item::Symlink("../../other"))],
            // Writing through a symlink, even one pointing inside.
            &[
                ("pkg/Synth.clap/", Item::Dir),
                ("pkg/Synth.clap/real/", Item::Dir),
                ("pkg/Synth.clap/link", Item::Symlink("real")),
                ("pkg/Synth.clap/link/file", Item::File("x", 0o644)),
            ],
        ];
        for (kind, write) in KINDS {
            for (index, entries) in cases.iter().enumerate() {
                let dir = tempfile::tempdir().unwrap();
                let out = dir.path().join("out");
                fs::create_dir(&out).unwrap();
                let file = write(dir.path(), entries);
                assert!(unpack_into(kind, &file, "pkg/Synth.clap", &out).is_err(), "{kind:?} case {index} unpacked");
                assert!(!dir.path().join("evil").exists() && !dir.path().join("other").exists());
            }
            // A symlink climbing within its item is fine.
            let dir = tempfile::tempdir().unwrap();
            let file = write(dir.path(), &[("pkg/Synth.clap/a/link", Item::Symlink("../b"))]);
            unpack_into(kind, &file, "pkg/Synth.clap", dir.path()).unwrap();
        }
    }

    fn paths(root: &Path) -> Paths {
        Paths {
            folders: vec![(Folder::Clap, root.join(".clap")), (Folder::Data, root.join("share"))],
            manifest: root.join("share/live-keys/plugin-downloads.json"),
        }
    }

    const ARCHIVE: PluginArchive = PluginArchive {
        os: Os::Linux,
        arch: "x86_64",
        url: "https://example/synth.tar.gz",
        sha256: "",
        kind: ArchiveKind::TarGz,
        extract: &[Extract { path: "lib/Synth.clap", folder: Folder::Clap }, Extract { path: "share/synth", folder: Folder::Data }],
    };

    #[test]
    fn installs_replaces_and_removes_only_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let paths = paths(dir.path());
        let file = tar_gz(
            dir.path(),
            &[("lib/Synth.clap", Item::File("v1", 0o755)), ("share/synth/", Item::Dir), ("share/synth/patch", Item::File("p", 0o644))],
        );
        install_from("synth", &ARCHIVE, &file, &Progress::default(), &paths).unwrap();
        let clap = dir.path().join(".clap/Synth.clap");
        assert_eq!(fs::read_to_string(&clap).unwrap(), "v1");
        assert!(dir.path().join("share/synth/patch").exists());
        // Nothing left over in the folders.
        assert_eq!(fs::read_dir(dir.path().join(".clap")).unwrap().count(), 1);

        // Again: ours are replaced.
        let file = tar_gz(dir.path(), &[("lib/Synth.clap", Item::File("v2", 0o755)), ("share/synth/", Item::Dir)]);
        install_from("synth", &ARCHIVE, &file, &Progress::default(), &paths).unwrap();
        assert_eq!(fs::read_to_string(&clap).unwrap(), "v2");
        assert!(!dir.path().join("share/synth/patch").exists());

        remove_with("synth", &paths).unwrap();
        assert!(!clap.exists() && !dir.path().join("share/synth").exists());
        assert!(Manifest::load(&paths.manifest).packages.is_empty());
    }

    #[test]
    fn installs_many_items_into_one_folder() {
        let dir = tempfile::tempdir().unwrap();
        let paths = paths(dir.path());
        const TWO: PluginArchive = PluginArchive {
            extract: &[Extract { path: "pkg/A.clap", folder: Folder::Clap }, Extract { path: "pkg/B.clap", folder: Folder::Clap }],
            ..ARCHIVE
        };
        let file = tar_gz(dir.path(), &[("pkg/A.clap", Item::File("a", 0o755)), ("pkg/B.clap", Item::File("b", 0o755))]);
        install_from("synths", &TWO, &file, &Progress::default(), &paths).unwrap();
        assert_eq!(fs::read_to_string(dir.path().join(".clap/B.clap")).unwrap(), "b");
        assert_eq!(fs::read_dir(dir.path().join(".clap")).unwrap().count(), 2);
        remove_with("synths", &paths).unwrap();
        assert_eq!(fs::read_dir(dir.path().join(".clap")).unwrap().count(), 0);
    }

    #[test]
    fn foreign_items_stop_or_stay() {
        let dir = tempfile::tempdir().unwrap();
        let paths = paths(dir.path());
        let file = tar_gz(dir.path(), &[("lib/Synth.clap", Item::File("ours", 0o755)), ("share/synth/x", Item::File("ours", 0o644))]);
        // The user's own data: kept, not recorded.
        fs::create_dir_all(dir.path().join("share/synth")).unwrap();
        fs::write(dir.path().join("share/synth/x"), "theirs").unwrap();
        install_from("synth", &ARCHIVE, &file, &Progress::default(), &paths).unwrap();
        assert_eq!(fs::read_to_string(dir.path().join("share/synth/x")).unwrap(), "theirs");
        remove_with("synth", &paths).unwrap();
        assert!(dir.path().join("share/synth/x").exists());
        // Someone else's plugin: refused, nothing changed, nothing left over.
        fs::write(dir.path().join(".clap/Synth.clap"), "theirs").unwrap();
        assert!(install_from("synth", &ARCHIVE, &file, &Progress::default(), &paths).is_err());
        assert_eq!(fs::read_to_string(dir.path().join(".clap/Synth.clap")).unwrap(), "theirs");
        assert_eq!(fs::read_dir(dir.path().join(".clap")).unwrap().count(), 1);
        // An archive missing an item installs nothing.
        fs::remove_file(dir.path().join(".clap/Synth.clap")).unwrap();
        let partial = tar_gz(dir.path(), &[("share/synth/x", Item::File("ours", 0o644))]);
        assert!(install_from("synth", &ARCHIVE, &partial, &Progress::default(), &paths).is_err());
        assert_eq!(fs::read_dir(dir.path().join(".clap")).unwrap().count(), 0);
    }
}
