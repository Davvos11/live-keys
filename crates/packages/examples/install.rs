//! Installs recommended plugins as the app would (`LIVE_KEYS_NO_PACKAGEKIT=1`
//! for the archive path), or removes ones installed from their archives:
//! `cargo run -p live-keys-packages --example install -- [--remove] <plugin id>...`
//! Try it with a scratch `HOME` (and `XDG_*_HOME`) to keep your own folders.

fn main() -> anyhow::Result<()> {
    env_logger::init();
    let mut remove = false;
    for arg in std::env::args().skip(1) {
        if arg == "--remove" {
            remove = true;
            continue;
        }
        let progress = live_keys_packages::Progress::default();
        let result = if remove {
            live_keys_packages::archive::remove(&arg).map(|()| "removed".to_string())
        } else {
            live_keys_packages::install(&arg, &progress).map(|outcome| format!("{outcome:?}"))
        };
        match result {
            Ok(outcome) => println!("{arg}: {outcome}"),
            Err(err) => println!("{arg}: {err:#}"),
        }
    }
    Ok(())
}
