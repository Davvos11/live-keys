//! The orchestra's samples: downloaded file by file from their [`SOURCES`]'
//! repositories, each at a pinned commit (GitHub serves each file raw; VSCO 2's
//! repository is 3.2 GB, an instrument needs a part of it), into one folder
//! that every instrument shares, a subfolder per source (`vsco2/…`). Each
//! instrument lists the files it needs with their SHA-256 (`sha256sum` output,
//! compiled in; paths start with the source's folder); a file is written as
//! `<name>.part`, checked, then renamed, so a file under its own name is
//! complete. Installing fetches only what's missing. Blocking: run it on a
//! thread of its own, watching and cancelling it through a [`DownloadProgress`].

use anyhow::{Context, Result, bail};
use live_keys_instrument::DownloadProgress;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;

/// A sample set on GitHub.
pub struct Source {
    /// Its subfolder of the sample folder, and the first part of its files' paths.
    pub folder: &'static str,
    /// `owner/repository`, and the commit the manifests are for.
    repository: &'static str,
    commit: &'static str,
    /// Who to credit (CC0 asks for nothing; we credit anyway).
    pub credit: &'static str,
}

pub const SOURCES: &[Source] = &[
    Source {
        folder: "vsco2",
        repository: "sgossner/VSCO-2-CE",
        commit: "28092772094b2d9f1148d84cea97f4545b8c687d", // tag 1.1.0
        credit: "VSCO 2 Community Edition by Versilian Studios (CC0)",
    },
    Source {
        folder: "vcsl",
        repository: "sgossner/VCSL",
        commit: "c1ea7bcc3c7309650ab0da9d15c9cd1fbc4a4c7e",
        credit: "Versilian Community Sample Library by Versilian Studios (CC0)",
    },
    Source {
        folder: "war-tuba",
        repository: "sfzinstruments/karoryfer.war-tuba",
        commit: "5b62dd6ef6b00281bb734769e44a63f5e013018a",
        credit: "War Tuba by Karoryfer Samples (CC0)",
    },
    Source {
        folder: "weresax",
        repository: "sfzinstruments/karoryfer.weresax",
        commit: "a4d756b21d2a573aca0d840cce7e71ba5effd4c6",
        credit: "Weresax by Karoryfer Samples (CC0)",
    },
    Source {
        folder: "bear-sax",
        repository: "sfzinstruments/karoryfer.bear-sax",
        commit: "7abb3c652525a15dfac80e1b5dfbba9964ee568f",
        credit: "Bear Sax by Karoryfer Samples (CC0)",
    },
    Source {
        folder: "black-and-blue-basses",
        repository: "sfzinstruments/karoryfer.black-and-blue-basses",
        commit: "6e7d674cdb41be7a54dbccb15472401ad01099b9",
        credit: "Black And Blue Basses by Karoryfer Samples (CC0)",
    },
    Source {
        folder: "meatbass",
        repository: "sfzinstruments/karoryfer.meatbass",
        commit: "ac9e859564bda286ab5ec672d00ff1aa2fef2895",
        credit: "Meatbass by Karoryfer Samples (CC0)",
    },
];

/// Downloads at once.
const THREADS: usize = 4;

/// Where the samples go: `<data dir>/live-keys/samples/`, a folder per source.
pub fn default_sample_dir() -> Option<PathBuf> {
    Some(dirs::data_dir()?.join("live-keys").join("samples"))
}

/// A manifest's files and their hashes.
pub fn files(manifest: &'static str) -> impl Iterator<Item = (&'static str, &'static str)> {
    manifest.lines().filter_map(|line| line.split_once("  ").map(|(hash, path)| (path, hash)))
}

/// Whether every file of `manifest` is in `dir`.
pub fn is_installed(dir: &Path, manifest: &'static str) -> bool {
    files(manifest).all(|(path, _)| dir.join(path).is_file())
}

/// Downloads the files of `manifest` that `dir` lacks. `progress.files`
/// counts every file there, `progress.bytes` what was downloaded.
pub fn install(dir: &Path, manifest: &'static str, progress: &DownloadProgress) -> Result<()> {
    let mut missing = Vec::new();
    for (path, hash) in files(manifest) {
        if !Path::new(path).components().all(|c| matches!(c, Component::Normal(_))) || url(path).is_none() {
            bail!("a bad path in the manifest: {path}");
        }
        if dir.join(path).is_file() {
            progress.files.fetch_add(1, Relaxed);
        } else {
            missing.push((path, hash));
        }
    }
    let tls = ureq::tls::TlsConfig::builder()
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .unversioned_rustls_crypto_provider(std::sync::Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
        .build();
    let agent: ureq::Agent = ureq::Agent::config_builder().tls_config(tls).build().into();
    let next = AtomicUsize::new(0);
    let failed = AtomicBool::new(false);
    let error = Mutex::new(None);
    std::thread::scope(|scope| {
        for _ in 0..THREADS {
            scope.spawn(|| {
                while !failed.load(Relaxed) && !progress.cancel.load(Relaxed) {
                    let Some(&(path, hash)) = missing.get(next.fetch_add(1, Relaxed)) else { break };
                    match fetch(&agent, dir, path, hash, progress) {
                        Ok(()) => {
                            progress.files.fetch_add(1, Relaxed);
                        }
                        Err(err) => {
                            failed.store(true, Relaxed);
                            error.lock().unwrap().get_or_insert(err);
                        }
                    }
                }
            });
        }
    });
    if let Some(err) = error.into_inner().unwrap() {
        return Err(err);
    }
    if progress.cancel.load(Relaxed) {
        bail!("cancelled");
    }
    Ok(())
}

/// Deletes `manifest`'s files from `dir` (with any half-downloaded `.part`
/// beside them), then the folders that leaves empty. Nothing else is touched.
pub fn remove(dir: &Path, manifest: &'static str) -> Result<()> {
    remove_files(dir, files(manifest).map(|(path, _)| PathBuf::from(path)))
}

/// Deletes these files (paths from `dir`, each with any `.part` beside it),
/// then the folders under `dir` that leaves empty; `dir` itself stays. Files
/// already gone are fine.
pub fn remove_files(dir: &Path, paths: impl IntoIterator<Item = PathBuf>) -> Result<()> {
    let mut folders = std::collections::BTreeSet::new();
    for path in paths {
        if path.as_os_str().is_empty() || !path.components().all(|c| matches!(c, Component::Normal(_))) {
            bail!("a bad path among the files to remove: {}", path.display());
        }
        let target = dir.join(&path);
        let part = target.with_file_name(format!("{}.part", target.file_name().context("no file name")?.to_string_lossy()));
        for file in [&target, &part] {
            match std::fs::remove_file(file) {
                Ok(()) => {}
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(err) => return Err(err).with_context(|| format!("deleting {}", file.display())),
            }
        }
        let mut folder = path.parent();
        while let Some(f) = folder.filter(|f| !f.as_os_str().is_empty()) {
            folders.insert(f.to_path_buf());
            folder = f.parent();
        }
    }
    // Deepest first, so a folder's empty subfolders are gone before it;
    // `remove_dir` only removes empty ones.
    let mut folders: Vec<PathBuf> = folders.into_iter().collect();
    folders.sort_by_key(|f| std::cmp::Reverse(f.components().count()));
    for folder in folders {
        let _ = std::fs::remove_dir(dir.join(folder));
    }
    Ok(())
}

fn fetch(agent: &ureq::Agent, dir: &Path, path: &str, hash: &str, progress: &DownloadProgress) -> Result<()> {
    let target = dir.join(path);
    let parent = target.parent().context("a file without a folder")?;
    std::fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;
    let part = target.with_file_name(format!("{}.part", target.file_name().context("no file name")?.to_string_lossy()));
    let result = (|| {
        let url = url(path).context("a file of no source")?;
        let response = agent.get(&url).call().with_context(|| format!("downloading {path}"))?;
        let mut body = Counting { inner: response.into_body().into_reader(), progress };
        let file = std::fs::File::create(&part).with_context(|| format!("writing {}", part.display()))?;
        let mut writer = Hashing { inner: std::io::BufWriter::new(file), hasher: Sha256::new() };
        std::io::copy(&mut body, &mut writer).with_context(|| format!("downloading {path}"))?;
        writer.inner.flush()?;
        if hex(&writer.hasher.finalize()) != hash {
            bail!("{path} doesn't match its checksum (a damaged download?)");
        }
        std::fs::rename(&part, &target).with_context(|| format!("writing {}", target.display()))
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}

/// The file's raw URL at its source's commit, its path percent-encoded (names
/// have spaces and `#`).
fn url(path: &str) -> Option<String> {
    let (folder, path) = path.split_once('/')?;
    let source = SOURCES.iter().find(|s| s.folder == folder)?;
    let mut encoded = String::with_capacity(path.len() * 3 / 2);
    for byte in path.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => encoded.push(byte as char),
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    Some(format!("https://raw.githubusercontent.com/{}/{}/{encoded}", source.repository, source.commit))
}

/// Counts what's read, and fails once cancelled.
struct Counting<'a, R> {
    inner: R,
    progress: &'a DownloadProgress,
}

impl<R: Read> Read for Counting<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.progress.cancel.load(Relaxed) {
            return Err(std::io::Error::other("cancelled"));
        }
        let n = self.inner.read(buf)?;
        self.progress.bytes.fetch_add(n as u64, Relaxed);
        Ok(n)
    }
}

struct Hashing<W> {
    inner: W,
    hasher: Sha256,
}

impl<W: Write> Write for Hashing<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.hasher.update(&buf[..n]);
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

/// Lowercase hex of a digest (sha2 0.11's output type has no `LowerHex`).
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_encode_spaces_and_sharps() {
        assert_eq!(
            url("vsco2/Strings/Solo Contrabass/Pizz/BKCtbss_Pizz_A#0_v1_rr1.wav").unwrap(),
            "https://raw.githubusercontent.com/sgossner/VSCO-2-CE/28092772094b2d9f1148d84cea97f4545b8c687d/Strings/Solo%20Contrabass/Pizz/BKCtbss_Pizz_A%230_v1_rr1.wav"
        );
        assert_eq!(url("elsewhere/a.wav"), None);
    }

    #[test]
    fn removing_deletes_only_listed_files_and_the_folders_left_empty() {
        let dir = std::env::temp_dir().join(format!("live-keys-remove-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let write = |path: &str| {
            let path = dir.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"x").unwrap();
        };
        // Ours, a half-download of ours, and another set's file in a shared folder.
        write("vsco2/Brass/Horn/a.wav");
        write("vsco2/Brass/Horn/b.wav.part");
        write("vsco2/Brass/Tuba/c.wav");
        write("vsco2/Strings/d.wav");
        write("notes.txt");
        let manifest: &'static str = "h  vsco2/Brass/Horn/a.wav\nh  vsco2/Brass/Horn/b.wav\nh  vsco2/Brass/Tuba/c.wav\n";
        remove(&dir, manifest).unwrap();
        assert!(!dir.join("vsco2/Brass").exists());
        assert!(dir.join("vsco2/Strings/d.wav").is_file() && dir.join("notes.txt").is_file());
        // Again: nothing left to delete is fine; a path out of the folder isn't.
        remove(&dir, manifest).unwrap();
        assert!(remove_files(&dir, [PathBuf::from("../notes.txt")]).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
