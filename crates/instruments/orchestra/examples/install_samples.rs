//! Downloads and installs a family's samples, as the app does, printing
//! progress. Into the default folder unless one is given.
//!
//! cargo run -p live-keys-orchestra --example install_samples --release -- <family id> [folder]

use live_keys_instrument::DownloadProgress;
use anyhow::Context;
use live_keys_orchestra::{FAMILIES, samples};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;

fn main() -> anyhow::Result<()> {
    let id = std::env::args().nth(1).context("usage: install_samples <family id> [folder]")?;
    let family = *FAMILIES.iter().find(|f| f.id == id).with_context(|| format!("no family {id}"))?;
    let dir = match std::env::args().nth(2) {
        Some(dir) => dir.into(),
        None => samples::default_sample_dir().expect("no data folder"),
    };
    println!("installing into {}", dir.display());
    let progress = Arc::new(DownloadProgress::default());
    let watched = progress.clone();
    let started = std::time::Instant::now();
    let worker = std::thread::spawn(move || family.install(&dir, &watched));
    while !worker.is_finished() {
        std::thread::sleep(std::time::Duration::from_secs(5));
        println!("{}/{} files, {} MB", progress.files.load(Relaxed), family.file_count(), progress.bytes.load(Relaxed) / 1_000_000);
    }
    worker.join().expect("install thread panicked")?;
    println!("done in {:.0} s", started.elapsed().as_secs_f64());
    Ok(())
}
