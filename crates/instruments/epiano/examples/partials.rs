//! Measures one note's partials over time, for tuning the model by numbers:
//! the level (dB against the fundamental's loudest) of each harmonic and of
//! the bell's inharmonic partials and their sidebands, in windows after the
//! strike.
//!
//! cargo run -p live-keys-epiano --example partials --release -- [key] [velocity] [symbol=value…]

use live_keys_epiano::{CONTROLS, EPiano};
use live_keys_instrument::Engine;
use std::f32::consts::{PI, TAU};

const RATE: f32 = 48000.0;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let key: u8 = args.first().and_then(|a| a.parse().ok()).unwrap_or(60);
    let velocity: u8 = args.get(1).and_then(|a| a.parse().ok()).unwrap_or(100);
    let mut piano = EPiano::new(RATE);
    for arg in args.iter().skip(2) {
        let (symbol, value) = arg.split_once('=').expect("symbol=value");
        let index = CONTROLS.iter().position(|c| c.symbol == symbol).expect("a control's symbol");
        piano.set_control(index, value.parse().expect("a number"));
    }
    let seconds = 3.0;
    let n = (RATE * seconds) as usize;
    let (mut left, mut right) = (vec![0.0; n], vec![0.0; n]);
    piano.midi(&[0x90, key, velocity]);
    piano.render(&mut left, &mut right);
    let signal: Vec<f32> = left.iter().zip(&right).map(|(l, r)| (l + r) / 2.0).collect();

    let f0 = 440.0 * 2f32.powf((key as f32 - 69.0) / 12.0);
    let mut partials: Vec<(String, f32)> = (1..=8).map(|h| (format!("{h}"), h as f32)).collect();
    for (name, ratio) in [("b6.27", 6.267), ("b-1", 5.267), ("b+1", 7.267), ("b17.5", 17.547), ("b-2", 4.267)] {
        partials.push((name.to_string(), ratio));
    }
    let windows = [(0.0, 0.03), (0.03, 0.08), (0.08, 0.2), (0.2, 0.5), (0.5, 1.0), (1.0, 2.0), (2.0, 3.0)];
    let level = |ratio: f32, (from, to): (f32, f32)| {
        let f = f0 * ratio;
        if f > RATE * 0.45 {
            return f32::NAN;
        }
        let (a, b) = ((from * RATE) as usize, (to * RATE) as usize);
        let len = (b - a) as f32;
        let w = TAU * f / RATE;
        let (mut s, mut c, mut norm) = (0.0f32, 0.0f32, 0.0f32);
        for (i, x) in signal[a..b].iter().enumerate() {
            let hann = 0.5 - 0.5 * (2.0 * PI * i as f32 / len).cos();
            s += x * hann * (w * i as f32).sin();
            c += x * hann * (w * i as f32).cos();
            norm += hann;
        }
        2.0 * (s * s + c * c).sqrt() / norm
    };
    let reference = windows.iter().map(|&w| level(1.0, w)).fold(1e-9f32, f32::max);
    println!("key {key} ({f0:.1} Hz), velocity {velocity}; dB against the fundamental's loudest");
    print!("{:>8}", "");
    for (from, to) in windows {
        print!("{:>11}", format!("{:.2}-{:.2}s", from, to));
    }
    println!();
    for (name, ratio) in &partials {
        print!("{name:>8}");
        for &window in &windows {
            let db = 20.0 * (level(*ratio, window) / reference).log10();
            print!("{:>11}", if db.is_finite() { format!("{db:.0}") } else { "-".into() });
        }
        println!();
    }
}
