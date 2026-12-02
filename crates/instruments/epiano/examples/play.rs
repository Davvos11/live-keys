//! Plays the electric piano live: every MIDI input (or the ones whose name
//! contains a filter) into the default audio output. Enter quits.
//!
//! cargo run -p live-keys-epiano --example play --release -- [midi port filter] [symbol=value…]
//!
//! `symbol=value` sets a control (e.g. `bark=180 trem_depth=50`). MIDI CCs
//! 70–79 (and 80–85 after them) drive the controls in order, for tuning by ear.

use anyhow::{Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use live_keys_epiano::{CONTROLS, EPiano};
use live_keys_instrument::Engine;
use std::sync::{Arc, Mutex};

const BLOCK: usize = 512;
/// The CC driving control 0; the next ones drive the following controls.
const FIRST_CC: u8 = 70;

fn main() -> Result<()> {
    let mut filter = None;
    let mut values = Vec::new();
    for arg in std::env::args().skip(1) {
        match arg.split_once('=') {
            Some((symbol, value)) => {
                let i = CONTROLS.iter().position(|c| c.symbol == symbol).with_context(|| format!("no control {symbol:?}"))?;
                values.push((i, value.parse::<f32>()?));
            }
            None => filter = Some(arg.to_lowercase()),
        }
    }

    let (midi_tx, mut midi_rx) = rtrb::RingBuffer::<[u8; 3]>::new(1024);
    let midi_tx = Arc::new(Mutex::new(midi_tx));
    let midi = midir::MidiInput::new("live-keys-epiano")?;
    let mut connections = Vec::new();
    for port in midi.ports() {
        let name = midi.port_name(&port)?;
        let wanted = match &filter {
            Some(f) => name.to_lowercase().contains(f),
            None => !name.contains("Midi Through"),
        };
        if !wanted {
            continue;
        }
        let tx = midi_tx.clone();
        let input = midir::MidiInput::new("live-keys-epiano")?;
        match input.connect(
            &port,
            "in",
            move |_, bytes, _| {
                if let Some(&status) = bytes.first()
                    && (0x80..0xf0).contains(&status)
                {
                    let byte = |i: usize| bytes.get(i).copied().unwrap_or(0);
                    let _ = tx.lock().unwrap().push([status, byte(1), byte(2)]);
                }
            },
            (),
        ) {
            Ok(connection) => {
                println!("listening to {name}");
                connections.push(connection);
            }
            Err(err) => eprintln!("{name}: {err}"),
        }
    }
    if connections.is_empty() {
        println!("no MIDI input connected");
    }
    for (i, control) in CONTROLS.iter().enumerate() {
        println!("  CC {:>3}: {}", FIRST_CC as usize + i, control.name);
    }

    let device = cpal::default_host().default_output_device().context("no audio output")?;
    let config = device.default_output_config()?;
    let channels = config.channels() as usize;
    let rate = config.sample_rate() as f32;
    println!("output at {rate} Hz, {channels} channels");
    let mut piano = EPiano::new(rate);
    for (i, value) in values {
        piano.set_control(i, value);
    }
    let (mut left, mut right) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);
    let stream = device.build_output_stream(
        config.into(),
        move |data: &mut [f32], _| {
            while let Ok(bytes) = midi_rx.pop() {
                let index = bytes[1].wrapping_sub(FIRST_CC) as usize;
                if bytes[0] & 0xf0 == 0xb0 && index < CONTROLS.len() {
                    let control = &CONTROLS[index];
                    piano.set_control(index, control.min + (control.max - control.min) * bytes[2] as f32 / 127.0);
                } else {
                    piano.midi(&bytes);
                }
            }
            for chunk in data.chunks_mut(BLOCK * channels) {
                let frames = chunk.len() / channels;
                piano.render(&mut left[..frames], &mut right[..frames]);
                for (i, frame) in chunk.chunks_mut(channels).enumerate() {
                    frame[0] = left[i];
                    if channels > 1 {
                        frame[1] = right[i];
                    }
                    frame.iter_mut().skip(2).for_each(|s| *s = 0.0);
                }
            }
        },
        |err| eprintln!("audio: {err}"),
        None,
    )?;
    stream.play()?;
    println!("playing; press Enter to quit");
    std::io::stdin().read_line(&mut String::new())?;
    Ok(())
}
