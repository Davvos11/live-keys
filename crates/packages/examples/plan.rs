//! Shows what installing each recommended plugin would do on this system,
//! without installing anything (PackageKit's Resolve needs no password):
//! `cargo run -p live-keys-packages --example plan -- <plugin id>...`

fn main() -> anyhow::Result<()> {
    env_logger::init();
    for id in std::env::args().skip(1) {
        let Some(sources) = live_keys_packages::sources(&id) else {
            println!("{id}: not a recommended plugin");
            continue;
        };
        match live_keys_packages::plan_install(sources, &Default::default()) {
            Ok(plan) => println!("{id}: {plan:?}"),
            Err(err) => println!("{id}: {err:#}"),
        }
    }
    Ok(())
}
