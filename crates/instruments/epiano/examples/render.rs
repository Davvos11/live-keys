//! Plays a short passage on the electric piano offline and writes it to a WAV
//! file, reporting how fast it renders and how loud it gets.
//!
//! cargo run -p live-keys-epiano --example render --release -- [out.wav] [--preset <name>] [symbol=value…]
//!
//! `--preset`: start from a shipped preset; `symbol=value`: set a control
//! (e.g. `bark=180 drive=40`), after the preset. `--stress`: every key of an
//! 88-key keyboard at once, held by the pedal, instead (the worst case for CPU).

use anyhow::{Context, Result, bail};
use live_keys_epiano::{CONTROLS, EPiano, PRESETS};
use live_keys_instrument::Engine;
use std::time::Instant;

const RATE: f32 = 48000.0;
const BLOCK: usize = 256;

/// (time in seconds, MIDI bytes)
fn passage() -> Vec<(f32, [u8; 3])> {
    let mut events = Vec::new();
    let mut note = |t: f32, len: f32, key: u8, vel: u8| {
        events.push((t, [0x90, key, vel]));
        events.push((t + len, [0x80, key, 0]));
    };
    // Velocity sweep on middle C: clean to barking.
    for (i, vel) in [20, 45, 70, 95, 120].into_iter().enumerate() {
        note(i as f32 * 0.7, 0.6, 60, vel);
    }
    // A low note left to ring, then a ninth chord held by the pedal.
    note(3.6, 3.0, 36, 90);
    for key in [52, 55, 59, 62, 66] {
        note(4.0, 0.4, key, 75);
    }
    // A run across the keyboard.
    for i in 0..24 {
        note(7.0 + i as f32 * 0.09, 0.08, 33 + i * 3, 100);
    }
    // Repeated notes: the hammer hitting a moving tine.
    for i in 0..6 {
        note(9.6 + i as f32 * 0.12, 0.1, 67, 110);
    }
    events.push((3.9, [0xb0, 64, 127]));
    events.push((6.5, [0xb0, 64, 0]));
    events.sort_by(|a, b| a.0.total_cmp(&b.0));
    events
}

/// Every key from A0 to C8, struck at once and held by the pedal.
fn stress_passage() -> Vec<(f32, [u8; 3])> {
    let mut events = vec![(0.0, [0xb0, 64, 127])];
    events.extend((21..=108).map(|key| (0.0, [0x90, key, 100])));
    events.push((5.0, [0xb0, 64, 0]));
    events
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut out = "epiano.wav".to_string();
    let mut stress = false;
    let mut values: Vec<(usize, f32)> = Vec::new();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if arg == "--stress" {
            stress = true;
        } else if arg == "--preset" {
            let name = args.next().context("--preset needs a name")?;
            let (_, preset) = PRESETS
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(name))
                .with_context(|| format!("no preset {name:?}; there are {:?}", PRESETS.iter().map(|p| p.0).collect::<Vec<_>>()))?;
            for (symbol, value) in *preset {
                values.push((index(symbol)?, *value));
            }
        } else if let Some((symbol, value)) = arg.split_once('=') {
            values.push((index(symbol)?, value.parse().with_context(|| format!("{arg}: not a number"))?));
        } else if arg.starts_with('-') {
            bail!("unknown option {arg}");
        } else {
            out = arg.clone();
        }
    }

    let mut piano = EPiano::new(RATE);
    for &(i, value) in &values {
        piano.set_control(i, value);
    }
    let events = if stress { stress_passage() } else { passage() };
    let seconds = events.last().map_or(0.0, |e| e.0) + 3.0;
    let frames = (seconds * RATE) as usize;
    let (mut left, mut right) = (vec![0.0f32; frames], vec![0.0f32; frames]);
    let mut next = 0;
    let start = Instant::now();
    let mut most_voices = 0;
    for block in (0..frames).step_by(BLOCK) {
        let end = (block + BLOCK).min(frames);
        while next < events.len() && (events[next].0 * RATE) as usize <= block {
            piano.midi(&events[next].1);
            next += 1;
        }
        piano.render(&mut left[block..end], &mut right[block..end]);
        most_voices = most_voices.max(piano.active_voices());
    }
    let took = start.elapsed().as_secs_f32();
    let peak = left.iter().chain(&right).fold(0.0f32, |m, x| m.max(x.abs()));
    println!(
        "{seconds:.1} s rendered in {took:.3} s ({:.0}× real time), up to {most_voices} voices, peak {:.1} dBFS",
        seconds / took,
        20.0 * peak.log10()
    );

    let spec = hound::WavSpec { channels: 2, sample_rate: RATE as u32, bits_per_sample: 32, sample_format: hound::SampleFormat::Float };
    let mut writer = hound::WavWriter::create(&out, spec)?;
    for (l, r) in left.iter().zip(&right) {
        writer.write_sample(*l)?;
        writer.write_sample(*r)?;
    }
    writer.finalize()?;
    println!("wrote {out}");
    Ok(())
}

fn index(symbol: &str) -> Result<usize> {
    CONTROLS.iter().position(|c| c.symbol == symbol).with_context(|| {
        format!("no control {symbol:?}; there are {:?}", CONTROLS.iter().map(|c| c.symbol).collect::<Vec<_>>())
    })
}
