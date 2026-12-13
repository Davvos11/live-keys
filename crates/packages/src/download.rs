//! Downloading a vendor's package or archive into the cache folder, checked
//! against its pinned SHA-256.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};

use crate::Progress;

/// Downloads `url` into `<cache dir>/live-keys/packages/` (or finds it there
/// from before, intact) and returns its path; refused unless its SHA-256 is
/// `sha256`.
pub fn fetch(url: &str, sha256: &str, progress: &Progress) -> Result<PathBuf> {
    let name = url.rsplit('/').next().filter(|name| !name.is_empty()).context("a download URL without a file name")?;
    let dir = dirs::cache_dir().context("no cache folder")?.join("live-keys/packages");
    let target = dir.join(name);
    if hash_file(&target).is_ok_and(|hash| hash == sha256) {
        return Ok(target);
    }
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let part = dir.join(format!("{name}.part"));
    let result = download(url, sha256, &part, progress)
        .and_then(|()| std::fs::rename(&part, &target).with_context(|| format!("writing {}", target.display())));
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result.map(|()| target)
}

fn hash_file(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 256 * 1024];
    loop {
        match file.read(&mut buffer)? {
            0 => return Ok(hex(&hasher.finalize())),
            read => hasher.update(&buffer[..read]),
        }
    }
}

fn download(url: &str, sha256: &str, part: &Path, progress: &Progress) -> Result<()> {
    progress.set("Downloading…", None);
    let tls = ureq::tls::TlsConfig::builder()
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .unversioned_rustls_crypto_provider(std::sync::Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
        .build();
    let agent: ureq::Agent = ureq::Agent::config_builder().tls_config(tls).build().into();
    let response = agent.get(url).call().context("Couldn't download it")?;
    let length = response.body().content_length();
    let mut body = response.into_body().into_reader();
    let mut file = std::io::BufWriter::new(std::fs::File::create(part).with_context(|| format!("writing {}", part.display()))?);
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    let (mut done, mut shown) = (0u64, u64::MAX);
    loop {
        let read = body.read(&mut buffer).context("Couldn't download it")?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        file.write_all(&buffer[..read]).with_context(|| format!("writing {}", part.display()))?;
        done += read as u64;
        if done / 1_000_000 != shown {
            shown = done / 1_000_000;
            let (text, fraction) = match length {
                Some(length) => (
                    format!("Downloading… {} of {} MB", shown, length.div_ceil(1_000_000)),
                    Some(done as f32 / length.max(1) as f32),
                ),
                None => (format!("Downloading… {shown} MB"), None),
            };
            progress.set(&text, fraction);
        }
    }
    file.flush()?;
    if hex(&hasher.finalize()) != sha256 {
        bail!("The download doesn't match its checksum");
    }
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
