//! Plays one fixed MIDI test set — single notes across the keyboard at three
//! velocities, then chords in each register — on several instruments, offline,
//! and compares them: the keyboard's balance (each note's level against the
//! instrument's own middle C), velocity response, harmonics, brightness, decay,
//! octave bands of the chords, and spectrograms side by side.
//!
//! cargo run -p live-keys-instrument-compare --release -- [--out <dir>] [instrument…]
//!
//! An instrument is `builtin:<id>[@<preset>]`, an LV2 URI, or
//! `sf2:<file>[#<program>]` (a General MIDI soundfont, bank 0; program 4 —
//! "Electric Piano 1" — by default), `sfz:<file>` (through `live-keys-sfz`), each optionally followed by
//! `,symbol=value…` to set parameters. Without any: our electric piano, MDA
//! ePiano and FluidR3's Electric Piano 1.

mod analysis;
mod spectrogram;

use anyhow::{Context, Result, anyhow, bail};
use live_keys_builtin::BuiltinHost;
use live_keys_core::{HostedPlugin, MidiEvent};
use live_keys_lv2_host::Lv2Host;
use rustysynth::{SoundFont, Synthesizer, SynthesizerSettings};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const RATE: f32 = 48000.0;
const BLOCK: usize = 256;

const DEFAULT_INSTRUMENTS: [&str; 3] = [
    "builtin:epiano",
    "http://drobilla.net/plugins/mda/EPiano",
    "sf2:/usr/share/sounds/sf2/FluidR3_GM.sf2#4",
];

/// The single notes: a 73-key tine piano's range, E1 to E7, about every third.
pub const KEYS: [u8; 22] = [28, 31, 33, 36, 40, 43, 45, 48, 52, 55, 57, 60, 64, 67, 72, 76, 79, 84, 88, 91, 96, 100];
pub const VELOCITIES: [u8; 3] = [40, 80, 120];
/// The key and velocity every level is measured against.
pub const REFERENCE: (u8, u8) = (60, 80);
const NOTE_HOLD: f32 = 2.5;
const NOTE_TAIL: f32 = 0.7;
const CHORD_HOLD: f32 = 3.0;
const CHORD_TAIL: f32 = 1.0;

pub const CHORDS: [(&str, &[u8]); 6] = [
    ("bass octave+fifth E1 E2 B2", &[28, 40, 47]),
    ("low C2 G2 C3 E3", &[36, 43, 48, 52]),
    ("low-mid Cmaj7 C3 G3 B3 E4", &[48, 55, 59, 64]),
    ("mid Cmaj7 C4 E4 G4 B4", &[60, 64, 67, 71]),
    ("high Cmaj7 C5 E5 G5 B5", &[72, 76, 79, 83]),
    ("top C6 E6 G6 C7", &[84, 88, 91, 96]),
];
/// Re-strikes: (loud velocity, soft velocity, seconds to the soft one) and
/// the keys tried.
pub const RESTRIKE: (u8, u8, f32) = (110, 40, 1.0);
pub const RESTRIKE_KEYS: [u8; 3] = [36, 60, 84];
pub const CHORD_VELOCITY: u8 = 90;

pub struct Take {
    pub signal: Vec<f32>,
    pub hold: f32,
}

enum Source {
    Plugin(Box<dyn HostedPlugin>),
    Sf2(Box<Synthesizer>),
    Sfz(Box<live_keys_sfz::Synth>),
}

struct Instrument {
    label: String,
    source: Source,
}

impl Instrument {
    fn open(spec: &str, builtin: &BuiltinHost, lv2: &mut Option<Lv2Host>) -> Result<Self> {
        let (spec, settings) = match spec.split_once(',') {
            Some((s, rest)) => (s, rest.split(',').collect::<Vec<_>>()),
            None => (spec, Vec::new()),
        };
        let mut label = spec.to_string();
        let source = if let Some(rest) = spec.strip_prefix("sf2:") {
            let (file, program) = match rest.rsplit_once('#') {
                Some((f, p)) => (f, p.parse::<i32>().context("sf2 program: a number")?),
                None => (rest, 4),
            };
            let mut reader = std::fs::File::open(file).with_context(|| format!("opening {file}"))?;
            let font = Arc::new(SoundFont::new(&mut reader).map_err(|e| anyhow!("{file}: {e:?}"))?);
            let mut settings = SynthesizerSettings::new(RATE as i32);
            settings.enable_reverb_and_chorus = false;
            let mut synth = Synthesizer::new(&font, &settings).map_err(|e| anyhow!("{e:?}"))?;
            synth.process_midi_message(0, 0xc0, program, 0);
            let stem = Path::new(file).file_stem().map_or(file.into(), |s| s.to_string_lossy());
            label = format!("{stem} #{program}");
            Source::Sf2(Box::new(synth))
        } else if let Some(file) = spec.strip_prefix("sfz:") {
            let path = Path::new(file);
            let base = path.parent().unwrap_or(Path::new("."));
            let instrument = live_keys_sfz::Instrument::load_with(path, base, live_keys_sfz::Preload::Whole)?;
            label = path.file_stem().map_or(file.into(), |s| s.to_string_lossy().into_owned());
            Source::Sfz(Box::new(live_keys_sfz::Synth::new(Arc::new(instrument), RATE, 64)))
        } else if spec.starts_with("builtin:") {
            let (id, preset) = match spec.split_once('@') {
                Some((id, p)) => (id, Some(p)),
                None => (spec, None),
            };
            let mut plugin = builtin.instantiate(id, RATE as f64, BLOCK)?;
            if let Some(name) = preset {
                let info = builtin
                    .presets(id)
                    .into_iter()
                    .find(|p| p.name.eq_ignore_ascii_case(name))
                    .with_context(|| format!("{id} has no preset {name:?}"))?;
                for (param, value) in builtin.preset_values(id, &info.id)? {
                    plugin.set_param(param, value);
                }
            }
            let params = builtin.params(id)?;
            for setting in &settings {
                let (id, value) = parse_setting(setting, &params)?;
                plugin.set_param(id, value);
            }
            Source::Plugin(Box::new(plugin))
        } else if spec.contains("://") {
            let host = lv2.get_or_insert_with(|| Lv2Host::new(BLOCK));
            let mut plugin = host.instantiate(spec, RATE as f64)?;
            label = plugin.name().to_string();
            let params = plugin.params().to_vec();
            for setting in &settings {
                let (id, value) = parse_setting(setting, &params)?;
                plugin.set_param(id, value);
            }
            Source::Plugin(Box::new(plugin))
        } else {
            bail!("{spec}: not builtin:…, sf2:…, sfz:… or an LV2 URI");
        };
        if !settings.is_empty() {
            label = format!("{label} ({})", settings.join(", "));
        }
        Ok(Self { label, source })
    }

    /// Renders `seconds` of audio for `events` (seconds, MIDI bytes), mono
    /// (the channels' mean).
    fn render(&mut self, events: &[(f32, [u8; 3])], seconds: f32) -> Vec<f32> {
        let frames = (seconds * RATE) as usize;
        let mut out = vec![0.0f32; frames];
        let mut next = 0;
        let (mut left, mut right) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);
        let mut midi = Vec::new();
        for start in (0..frames).step_by(BLOCK) {
            let len = BLOCK.min(frames - start);
            midi.clear();
            while next < events.len() && ((events[next].0 * RATE) as usize) < start + len {
                let offset = ((events[next].0 * RATE) as usize).saturating_sub(start);
                midi.push((offset as u32, events[next].1));
                next += 1;
            }
            match &mut self.source {
                Source::Plugin(plugin) => {
                    let events: Vec<MidiEvent> =
                        midi.iter().filter_map(|(offset, bytes)| MidiEvent::from_raw(*offset, bytes)).collect();
                    plugin.process(&events, len);
                    let channels = plugin.audio_output_count().max(1);
                    for (i, sample) in out[start..start + len].iter_mut().enumerate() {
                        let sum: f32 = (0..channels).map(|c| plugin.audio_output(c)[i]).sum();
                        *sample = sum / channels as f32;
                    }
                }
                Source::Sfz(synth) => {
                    let mut at = 0;
                    for (offset, bytes) in &midi {
                        let offset = *offset as usize;
                        if offset > at {
                            synth.render(&mut left[at..offset], &mut right[at..offset]);
                            at = offset;
                        }
                        synth.midi(bytes);
                    }
                    if len > at {
                        synth.render(&mut left[at..len], &mut right[at..len]);
                    }
                    for (i, sample) in out[start..start + len].iter_mut().enumerate() {
                        *sample = (left[i] + right[i]) / 2.0;
                    }
                }
                Source::Sf2(synth) => {
                    // Rendered in pieces between events, so each lands on its frame.
                    let mut at = 0;
                    for (offset, bytes) in &midi {
                        let offset = *offset as usize;
                        if offset > at {
                            synth.render(&mut left[at..offset], &mut right[at..offset]);
                            at = offset;
                        }
                        let channel = (bytes[0] & 0x0f) as i32;
                        synth.process_midi_message(channel, (bytes[0] & 0xf0) as i32, bytes[1] as i32, bytes[2] as i32);
                    }
                    if len > at {
                        synth.render(&mut left[at..len], &mut right[at..len]);
                    }
                    for (i, sample) in out[start..start + len].iter_mut().enumerate() {
                        *sample = (left[i] + right[i]) / 2.0;
                    }
                }
            }
        }
        out
    }

    /// Plays `notes` together for `hold` seconds, then lets `tail` seconds ring
    /// out; then silences everything, so the next take starts clean.
    /// A loud note held by the pedal, then the same key struck again softly
    /// (see [`RESTRIKE`]); with `again` false, the loud note alone.
    fn restrike(&mut self, key: u8, again: bool) -> Take {
        let (loud, soft, at) = RESTRIKE;
        let mut events = vec![(0.0, [0xb0, 64, 127]), (0.0, [0x90, key, loud]), (0.3, [0x80, key, 64])];
        if again {
            events.extend([(at, [0x90, key, soft]), (at + 0.3, [0x80, key, 64])]);
        }
        events.push((2.5, [0xb0, 64, 0]));
        let signal = self.render(&events, 3.0);
        self.render(&[(0.0, [0xb0, 123, 0]), (0.0, [0xb0, 120, 0])], 1.5);
        Take { signal, hold: 2.5 }
    }

    fn take(&mut self, notes: &[u8], velocity: u8, hold: f32, tail: f32) -> Take {
        let mut events: Vec<(f32, [u8; 3])> = notes.iter().map(|&k| (0.0, [0x90, k, velocity])).collect();
        events.extend(notes.iter().map(|&k| (hold, [0x80, k, 64])));
        let signal = self.render(&events, hold + tail);
        self.render(&[(0.0, [0xb0, 123, 0]), (0.0, [0xb0, 120, 0])], 1.5);
        Take { signal, hold }
    }
}

fn parse_setting(setting: &str, params: &[live_keys_core::ParamInfo]) -> Result<(u32, f32)> {
    let (symbol, value) = setting.split_once('=').with_context(|| format!("{setting}: not symbol=value"))?;
    let param = params
        .iter()
        .find(|p| p.symbol == symbol || p.name.eq_ignore_ascii_case(symbol))
        .with_context(|| {
            format!("no parameter {symbol:?}; there are {:?}", params.iter().map(|p| p.symbol.as_str()).collect::<Vec<_>>())
        })?;
    Ok((param.id, value.parse().with_context(|| format!("{setting}: not a number"))?))
}

/// One instrument's takes, in the order of `KEYS` × `VELOCITIES` (velocity
/// outer) and `CHORDS`.
pub struct Results {
    pub label: String,
    pub notes: Vec<Vec<Take>>,
    pub chords: Vec<Take>,
    /// Per [`RESTRIKE_KEYS`]: (the loud note alone, then re-struck softly).
    pub restrikes: Vec<(Take, Take)>,
    /// Multiplies every take so the reference note's first half-second has
    /// an RMS of 1 (levels are compared against it).
    pub gain: f32,
}

impl Results {
    pub fn note(&self, key: u8, velocity: u8) -> &Take {
        let v = VELOCITIES.iter().position(|&x| x == velocity).expect("a tested velocity");
        let k = KEYS.iter().position(|&x| x == key).expect("a tested key");
        &self.notes[v][k]
    }
}

fn main() -> Result<()> {
    let mut out = PathBuf::from("target/instrument-compare");
    let mut specs = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--out" {
            out = args.next().context("--out needs a directory")?.into();
        } else if arg.starts_with("--") {
            bail!("unknown option {arg}");
        } else {
            specs.push(arg);
        }
    }
    if specs.is_empty() {
        specs = DEFAULT_INSTRUMENTS.iter().map(|s| s.to_string()).collect();
    }
    std::fs::create_dir_all(&out)?;

    let builtin = BuiltinHost::offline();
    let mut lv2 = None;
    let mut results = Vec::new();
    for spec in &specs {
        let mut instrument = Instrument::open(spec, &builtin, &mut lv2)?;
        eprintln!("rendering {}", instrument.label);
        let notes: Vec<Vec<Take>> = VELOCITIES
            .iter()
            .map(|&v| KEYS.iter().map(|&k| instrument.take(&[k], v, NOTE_HOLD, NOTE_TAIL)).collect())
            .collect();
        let chords = CHORDS.iter().map(|(_, keys)| instrument.take(keys, CHORD_VELOCITY, CHORD_HOLD, CHORD_TAIL)).collect();
        let restrikes = RESTRIKE_KEYS.iter().map(|&k| (instrument.restrike(k, false), instrument.restrike(k, true))).collect();
        let mut result = Results { label: instrument.label, notes, chords, restrikes, gain: 1.0 };
        let reference = result.note(REFERENCE.0, REFERENCE.1);
        let rms = analysis::rms(&reference.signal, 0.0, 0.5);
        if rms <= 0.0 {
            bail!("{}: silent on the reference note", result.label);
        }
        result.gain = 1.0 / rms;
        results.push(result);
    }

    for (i, result) in results.iter().enumerate() {
        write_wav(&out.join(format!("{}-{}.wav", i + 1, slug(&result.label))), result)?;
    }
    let images = spectrogram::write_all(&out, &results)?;
    let mut report = String::new();
    writeln!(report, "# Instrument comparison\n")?;
    writeln!(report, "Instruments, top to bottom in every spectrogram:\n")?;
    for (i, r) in results.iter().enumerate() {
        writeln!(report, "{}. {} (reference note C4 v80 at {:.1} dBFS RMS)", i + 1, r.label, -20.0 * r.gain.log10())?;
    }
    writeln!(report)?;
    for (title, file) in &images {
        writeln!(report, "## {title}\n\n![{title}]({file})\n")?;
    }
    analysis::report(&mut report, &results)?;
    let path = out.join("report.md");
    std::fs::write(&path, report)?;
    eprintln!("wrote {}", path.display());
    Ok(())
}

fn slug(label: &str) -> String {
    let s: String = label.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
    s.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-")
}

/// Every take back to back, normalised by the instrument's gain, half a second
/// of silence between them: for listening.
fn write_wav(path: &Path, result: &Results) -> Result<()> {
    let spec = hound::WavSpec { channels: 1, sample_rate: RATE as u32, bits_per_sample: 32, sample_format: hound::SampleFormat::Float };
    let mut writer = hound::WavWriter::create(path, spec)?;
    // Normalised to the reference note at −20 dBFS RMS.
    let gain = result.gain * 0.1;
    for take in result.notes.iter().flatten().chain(&result.chords) {
        for x in &take.signal {
            writer.write_sample(x * gain)?;
        }
        for _ in 0..(RATE as usize / 2) {
            writer.write_sample(0.0)?;
        }
    }
    writer.finalize()?;
    Ok(())
}
