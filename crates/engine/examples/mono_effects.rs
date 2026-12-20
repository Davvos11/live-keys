//! Manual check that mono effects (one input, one output) act on both channels
//! of a stereo chain: slot 0 plays an LV2 piano through x42's Stereo Balance
//! (turned left, so the channels differ) and then each mono effect given, and
//! prints each channel's peak with the effect and without it, with the
//! effect's "gain"-like parameter turned down (every instance must follow), and
//! after a state file saved before that was loaded back. Before replication
//! the right channel came out as a copy of the left. The master is muted: the
//! output device plays silence; the slot's meters are read.
//! `cargo run -p live-keys-engine --example mono_effects --release -- [--dir <plugin folder>] [effect id]...`

use std::time::Duration;

use live_keys_engine::{Engine, MidiEvent, PluginScan, Section};

const PIANO: &str = "http://drobilla.net/plugins/mda/EPiano";
const BALANCE: &str = "http://gareus.org/oss/lv2/balance";

fn main() -> anyhow::Result<()> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut dirs = Vec::new();
    if let Some(at) = args.iter().position(|arg| arg == "--dir") {
        dirs.push(args.remove(at + 1).into());
        args.remove(at);
    }
    let mut engine = Engine::unscanned(1024);
    let mut scan = PluginScan::start(&dirs);
    while !scan.step() {}
    engine.install_plugins(scan);
    if args.is_empty() {
        for plugin in engine.list_plugins().iter().filter(|p| p.name.starts_with("Zam")) {
            println!("{}\t{}\t{}", plugin.id, plugin.format.label(), plugin.name);
        }
        return Ok(());
    }
    engine.start(None)?;
    engine.set_master_muted(true);
    engine.load_instrument(0, PIANO)?;
    let balance = engine.add_effect(0, Section::Audio, BALANCE)?;
    let param = |engine: &Engine, key, symbol: &str| {
        engine.plugin(key).unwrap().params.iter().find(|p| p.symbol == symbol).map(|p| p.id)
    };
    // Left louder than the right.
    let balance_id = param(&engine, balance, "balance").expect("Stereo Balance's balance");
    engine.set_param(balance, balance_id, -0.6);
    let (left, right) = measure(&mut engine);
    println!("piano through Stereo Balance: L {left:.4}, R {right:.4} (R/L {:.3})", right / left);

    for id in args {
        let key = engine.add_effect(0, Section::Audio, &id)?;
        let meta = engine.plugin(key).unwrap();
        println!("{} ({id}): {} instance(s)", meta.name, meta.instances());
        let gain = meta
            .params
            .iter()
            .find(|p| {
                let name = p.name.to_lowercase();
                name.contains("output") || name.contains("gain") || name.contains("level")
            })
            .cloned();
        let (left, right) = measure(&mut engine);
        println!("  plain: L {left:.4}, R {right:.4} (R/L {:.3})", right / left);
        let dir = std::env::temp_dir().join("live-keys-mono-effects");
        std::fs::create_dir_all(&dir)?;
        let state = engine.save_state_file(key, &dir, "effect")?;
        if let Some(gain) = gain {
            let low = gain.min_value + (gain.max_value - gain.min_value) * 0.1;
            engine.set_param(key, gain.id, low);
            let (left, right) = measure(&mut engine);
            println!("  {} at {low:.3}: L {left:.4}, R {right:.4} (R/L {:.3})", gain.name, right / left);
            engine.load_state_file(key, &state)?;
            let (left, right) = measure(&mut engine);
            println!("  state loaded back: L {left:.4}, R {right:.4} (R/L {:.3})", right / left);
        }
        std::fs::remove_dir_all(&dir)?;
        engine.remove_effect(0, Section::Audio, 1);
        engine.collect_retired();
    }
    Ok(())
}

/// Plays a chord and returns the slot's peak per channel while it sounds.
fn measure(engine: &mut Engine) -> (f32, f32) {
    let _ = engine.idle_plugins(|_, _, _| {});
    std::thread::sleep(Duration::from_millis(300));
    engine.take_slot_levels(0);
    for note in [48, 55, 60, 64] {
        engine.send_midi(MidiEvent::from_raw(0, &[0x90, note, 100]).unwrap()).unwrap();
    }
    std::thread::sleep(Duration::from_millis(400));
    let levels = engine.take_slot_levels(0);
    for note in [48, 55, 60, 64] {
        engine.send_midi(MidiEvent::from_raw(0, &[0x80, note, 0]).unwrap()).unwrap();
    }
    std::thread::sleep(Duration::from_millis(500));
    (levels.peak[0], levels.peak[1])
}
