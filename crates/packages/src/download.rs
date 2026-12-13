//! Downloading a vendor's package into the cache folder, checked against its
//! pinned SHA-256.

use std::io::{Read, Write};
use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};

use crate::{Progress, VendorPackage};

/// Downloads `vendor`'s package into `<cache dir>/live-keys/packages/` (or finds
/// it there from before) and returns its path.
pub fn fetch(vendor: &VendorPackage, progress: &Progress) -> Result<PathBuf> {
    let name = vendor.url.rsplit('/').next().filter(|name| !name.is_empty()).context("a package URL without a file name")?;
    let dir = dirs::cache_dir().context("no cache folder")?.join("live-keys/packages");
    let target = dir.join(name);
    if std::fs::read(&target).is_ok_and(|bytes| hex(&Sha256::digest(&bytes)) == vendor.sha256) {
        return Ok(target);
    }
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let part = dir.join(format!("{name}.part"));
    let result = download(vendor, &part, progress).and_then(|()| {
        std::fs::rename(&part, &target).with_context(|| format!("writing {}", target.display()))
    });
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result.map(|()| target)
}

fn download(vendor: &VendorPackage, part: &std::path::Path, progress: &Progress) -> Result<()> {
    progress.set("Downloading…", None);
    let tls = ureq::tls::TlsConfig::builder()
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .unversioned_rustls_crypto_provider(std::sync::Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
        .build();
    let agent: ureq::Agent = ureq::Agent::config_builder().tls_config(tls).build().into();
    let response = agent.get(vendor.url).call().context("Couldn't download the package")?;
    let length = response.body().content_length();
    let mut body = response.into_body().into_reader();
    let mut file = std::io::BufWriter::new(std::fs::File::create(part).with_context(|| format!("writing {}", part.display()))?);
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    let mut done = 0u64;
    loop {
        let read = body.read(&mut buffer).context("Couldn't download the package")?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        file.write_all(&buffer[..read]).with_context(|| format!("writing {}", part.display()))?;
        done += read as u64;
        progress.set("Downloading…", length.map(|length| done as f32 / length.max(1) as f32));
    }
    file.flush()?;
    if hex(&hasher.finalize()) != vendor.sha256 {
        bail!("The downloaded package doesn't match its checksum");
    }
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
