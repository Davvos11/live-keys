//! live-keys' modelled electric piano: a Rhodes-style tine piano (a Wurlitzer
//! model to follow), physically modelled, nothing sampled. See
//! `docs/design/own-plugins.md` §2 and `docs/architecture/instruments.md`.
//!
//! No host code: a front-end (live-keys' built-in one, a standalone plugin
//! later) makes an [`EPiano`] and drives it as an [`Engine`], with the
//! [`CONTROLS`] and shipped [`PRESETS`].
//!
//! The signal path: per key a [`voice`] (hammer → tine modes → pickup), all at
//! twice the sample rate, summed (panned by key across the stereo width) into
//! the preamp's soft saturation; then down to the sample rate
//! ([`oversample`]), treble and bass shelves, and the Suitcase's tremolo or
//! auto-pan.

pub mod amp;
pub mod display;
mod oversample;
mod voice;

use live_keys_dsp::convert::{cents_to_ratio, db_to_gain, note_to_hz};
use live_keys_dsp::{Filter, FilterMode};
use live_keys_instrument::{Control, Engine, Monitor};
use oversample::Decimator;
use std::f32::consts::{FRAC_PI_4, TAU};
use std::sync::Arc;
use voice::{Live, Strike, Voice};

/// Stable name of this instrument (front-ends derive their ids from it).
pub const ID: &str = "epiano";
pub const NAME: &str = "Electric Piano";

/// Frames rendered at a time inside [`Engine::render`].
const BLOCK: usize = 64;
const OVERSAMPLE: usize = 2;

/// What the piano shows on its [`Monitor`], by index.
pub mod live {
    /// Notes struck so far (a new one when it changes).
    pub const STRIKES: usize = 0;
    /// The last struck key and its velocity (0..=1).
    pub const KEY: usize = 1;
    pub const VELOCITY: usize = 2;
    /// That key's tine: how far it swings now, and its rest position against
    /// the pickup's axis, both in pickup widths.
    pub const SWING: usize = 3;
    pub const OFFSET: usize = 4;
    /// 1 while that key sounds undamped (held, or by the pedal), else 0.
    pub const HELD: usize = 5;
    /// The preamp's input peak over the last block (the drive curve's input
    /// before Drive's gain).
    pub const LEVEL: usize = 6;
    /// The tremolo's phase, 0..1.
    pub const TREMOLO: usize = 7;
    /// The pickup's offset from the tines now (Voicing, modulated), pickup widths.
    pub const VOICING: usize = 8;
    /// The tremolo's depth now (the knob plus the mod wheel), 0..=1.
    pub const TREMOLO_DEPTH: usize = 9;
}

const HAMMER: &str = "Hammer";
const TINE: &str = "Tine";
const PICKUP: &str = "Pickup";
const AMP: &str = "Amp";
const TREMOLO: &str = "Tremolo";
const SWEEP: &str = "Sweep";

/// Indices into [`CONTROLS`].
pub const DYNAMICS: usize = 0;
pub const BELL: usize = 1;
pub const HARDNESS: usize = 2;
pub const DECAY: usize = 3;
pub const SUSTAIN: usize = 4;
pub const RELEASE: usize = 5;
pub const AGE: usize = 6;
pub const BARK: usize = 7;
pub const VOICING: usize = 8;
pub const REGISTER: usize = 9;
pub const AMP_TYPE: usize = 10;
pub const CABINET: usize = 11;
pub const DRIVE: usize = 12;
pub const WIDTH: usize = 13;
pub const BRIGHT: usize = 14;
pub const BASS: usize = 15;
pub const MID: usize = 16;
pub const TREBLE: usize = 17;
pub const TREM_DEPTH: usize = 18;
pub const TREM_RATE: usize = 19;
pub const TREM_MODE: usize = 20;
pub const SWEEP_DEPTH: usize = 21;
pub const SWEEP_RATE: usize = 22;

pub const CONTROLS: [Control; 23] = [
    Control::new("dynamics", "Dynamics", (0.0, 100.0, 50.0), "%").in_group(HAMMER),
    Control::new("bell", "Bell", (0.0, 200.0, 100.0), "%").in_group(HAMMER),
    Control::new("hardness", "Hammer hardness", (50.0, 200.0, 100.0), "%").in_group(HAMMER),
    Control::new("decay", "Decay", (25.0, 400.0, 100.0), "%").in_group(TINE),
    Control::new("sustain", "Sustain", (0.0, 100.0, 50.0), "%").in_group(TINE),
    Control::new("release", "Release", (0.02, 1.0, 0.12), "s").in_group(TINE),
    Control::new("age", "Age", (0.0, 100.0, 25.0), "%").in_group(TINE),
    Control::new("bark", "Bark", (0.0, 200.0, 100.0), "%").in_group(PICKUP),
    Control::new("voicing", "Voicing", (0.0, 100.0, 40.0), "%").in_group(PICKUP),
    Control::new("register", "Register", (-100.0, 100.0, 0.0), "%").in_group(PICKUP),
    Control::choice("amp", "Amp", &amp::AMP_TYPES, 0).in_group(AMP),
    Control::choice("cabinet", "Cabinet", &amp::CABINETS, 0).in_group(AMP),
    Control::new("drive", "Drive", (0.0, 100.0, 15.0), "%").in_group(AMP),
    Control::new("width", "Stereo width", (0.0, 100.0, 20.0), "%").in_group(AMP),
    Control::choice("bright", "Bright", &["Off", "On"], 0).in_group(AMP),
    Control::new("bass", "Bass", (-12.0, 12.0, 0.0), "dB").in_group(AMP),
    Control::new("mid", "Mid", (-12.0, 12.0, 0.0), "dB").in_group(AMP),
    Control::new("treble", "Treble", (-12.0, 12.0, 0.0), "dB").in_group(AMP),
    Control::new("trem_depth", "Tremolo depth", (0.0, 100.0, 0.0), "%").in_group(TREMOLO),
    Control::new("trem_rate", "Tremolo rate", (1.0, 10.0, 4.5), "Hz").in_group(TREMOLO),
    Control::choice("trem_mode", "Tremolo mode", &["Auto-pan", "Tremolo"], 0).in_group(TREMOLO),
    Control::new("sweep_depth", "Sweep depth", (0.0, 100.0, 0.0), "%").in_group(SWEEP),
    Control::new("sweep_rate", "Sweep rate", (0.1, 8.0, 0.6), "Hz").in_group(SWEEP),
];

/// The sweep's (the voicing LFO's) swing at full depth, pickup widths either
/// side.
const SWEEP_RANGE: f32 = 0.4;

/// Shipped presets: a name and the controls that differ from their defaults.
pub const PRESETS: &[(&str, &[(&str, f32)])] = &[
    ("Classic", &[]),
    ("Stage Bright", &[("bell", 140.0), ("hardness", 130.0), ("treble", 4.0), ("voicing", 30.0), ("amp", 1.0), ("bright", 1.0)]),
    ("Ballad", &[("bell", 50.0), ("hardness", 75.0), ("bark", 60.0), ("treble", -4.0), ("dynamics", 65.0), ("decay", 130.0), ("amp", 3.0)]),
    ("Barky", &[("bark", 180.0), ("voicing", 55.0), ("drive", 45.0), ("dynamics", 60.0), ("amp", 1.0), ("mid", 3.0)]),
    ("Suitcase", &[("trem_depth", 60.0), ("trem_rate", 5.0), ("bass", 3.0), ("drive", 25.0)]),
];

/// Settings derived from the controls.
#[derive(Clone, Copy)]
struct Settings {
    /// Dynamic range between velocity 1 and 127, dB.
    range_db: f32,
    bell: f32,
    hardness: f32,
    /// The tonebar's share of the fundamental (its long second stage).
    sustain: f32,
    decay: f32,
    release: f32,
    /// Register's voicing across the keyboard, −1..=1 ([`key_swing`], [`key_bell`]).
    register: f32,
    age: f32,
    /// Full-velocity swing, pickup widths.
    swing: f32,
    voicing: f32,
    /// The voicing LFO's depth (pickup widths either side) and rate.
    voicing_mod: f32,
    voicing_rate: f32,
    amp: amp::Settings,
    width: f32,
    trem_depth: f32,
    trem_rate: f32,
    autopan: bool,
}

impl Settings {
    fn new(values: &[f32; CONTROLS.len()]) -> Self {
        let v = |i: usize| values[i];
        Self {
            range_db: 12.0 + 0.36 * v(DYNAMICS),
            bell: v(BELL) / 100.0,
            hardness: v(HARDNESS) / 100.0,
            sustain: 0.5 * v(SUSTAIN) / 100.0,
            decay: v(DECAY) / 100.0,
            release: v(RELEASE),
            register: v(REGISTER) / 100.0,
            age: v(AGE) / 100.0,
            swing: 0.05 + 1.0 * v(BARK) / 100.0,
            voicing: 1.2 * v(VOICING) / 100.0,
            voicing_mod: SWEEP_RANGE * v(SWEEP_DEPTH) / 100.0,
            voicing_rate: v(SWEEP_RATE),
            amp: amp::Settings {
                kind: CONTROLS[AMP_TYPE].choice_index(v(AMP_TYPE)),
                cabinet: CONTROLS[CABINET].choice_index(v(CABINET)),
                drive: v(DRIVE) / 100.0,
                bright: CONTROLS[BRIGHT].choice_index(v(BRIGHT)) == 1,
                bass: v(BASS),
                mid: v(MID),
                treble: v(TREBLE),
            },
            width: v(WIDTH) / 100.0,
            trem_depth: v(TREM_DEPTH) / 100.0,
            trem_rate: v(TREM_RATE),
            autopan: CONTROLS[TREM_MODE].choice_index(v(TREM_MODE)) == 0,
        }
    }
}

/// The fundamental's decay time (T60) at `key` before the Decay control:
/// long in the bass, short at the top (14 s at E1 to 2 s at E7).
fn decay_time(key: f32) -> f32 {
    (14.0 * (2.0f32 / 14.0).powf((key - 28.0) / 72.0)).clamp(0.8, 20.0)
}

/// How far `f0`'s tine swings at full velocity against the instrument's
/// swing (1 at middle C), in pickup widths. Rhodes' pickup patent (US
/// 4,040,321) gives about 1/8″ an octave below middle C and 1/64″ two above —
/// as 1/f0 — while the service manual sets the pickups further off in the bass
/// (3/16–3/8″) than the treble (1/32–3/32″); measured in pickup widths that
/// leaves about f0^−0.4: the bass reaches the pickup's bend and growls, the
/// treble stays clean. `register` (Register, −1..=1) scales the exponent: at
/// −1 every key swings like middle C, at +1 the contrast doubles (the limits
/// widen with it, so 0 is unchanged).
fn key_swing(f0: f32, register: f32) -> f32 {
    let up = register.max(0.0);
    (262.0 / f0).powf(0.4 * (1.0 + register)).clamp(0.4 - 0.15 * up, 2.2 + 0.8 * up)
}

/// The bell's weight at `f0` against middle C's: the tonebar's inharmonic
/// transient is most prominent in the upper register (Pfeifle & Münster, DAGA
/// 2017); in the bass it would land in the midrange as a xylophone's knock.
/// `register` scales the exponent like [`key_swing`]'s going up, but only
/// halves it going down: middle C's bell on the bass keys is that knock.
fn key_bell(f0: f32, register: f32) -> f32 {
    let up = register.max(0.0);
    let tilt = if register < 0.0 { 0.5 * register } else { register };
    (f0 / 262.0).powf(1.0 + tilt).clamp(0.15 - 0.05 * up, 1.25 + 0.35 * up)
}

/// The first bell mode's T60 at `f0`, seconds: a short ping, shortest in the
/// bass (rung longer, its inharmonic partials sound metallic and out of tune).
fn bell_time(f0: f32) -> f32 {
    0.34 * (f0 / 262.0).powf(0.15).clamp(0.6, 1.4)
}

/// A key's own character, fixed per key: four values in −1..=1 (detune,
/// decay, voicing, how its hammer meets the tine), from a hash of the key.
fn key_character(key: u8) -> [f32; 4] {
    let mut h = (key as u32).wrapping_mul(0x9e37_79b9) ^ 0x5bd1_e995;
    let mut next = || {
        h ^= h >> 15;
        h = h.wrapping_mul(0x2c1b_3c6d);
        h ^= h >> 12;
        h = h.wrapping_mul(0x297a_2d39);
        h ^= h >> 15;
        (h as f32 / u32::MAX as f32) * 2.0 - 1.0
    };
    [next(), next(), next(), next()]
}

/// A key's place in the stereo image at `width` (0..=1): −1 left to 1 right.
fn pan(key: u8, width: f32) -> f32 {
    ((key as f32 - 64.0) / 40.0 * width).clamp(-1.0, 1.0)
}

/// The electric piano: an [`Engine`] whose control `i` is [`CONTROLS`]`[i]`.
pub struct EPiano {
    rate: f32,
    values: [f32; CONTROLS.len()],
    settings: Settings,
    voices: Vec<Voice>,
    sustain: bool,
    /// Pitch bend, semitones.
    bend: f32,
    /// Oversampled mix, per channel.
    mix: [Vec<f32>; 2],
    decimators: [Decimator; 2],
    /// Per channel, at the oversampled rate.
    preamps: [amp::Preamp; 2],
    /// The amp's AC coupling (the preamp's asymmetry leaves DC).
    dc: Filter,
    tone: amp::ToneAndCabinet,
    /// The tremolo's phase, 0..1.
    trem_phase: f32,
    /// The mod wheel (adds to the tremolo's depth), 0..=1.
    wheel: f32,
    /// The voicing LFO's phase (0..1), and the voicing it gives now.
    voicing_phase: f32,
    voicing: f32,
    monitor: Arc<Monitor>,
    /// The last struck key, and how many strikes so far.
    last_key: u8,
    strikes: u32,
    /// The preamp's input peak since the monitor was last written.
    level: f32,
}

impl EPiano {
    /// At `sample_rate`, every control at its default.
    pub fn new(sample_rate: f32) -> Self {
        let values = CONTROLS.map(|c| c.default);
        let mut piano = Self {
            rate: sample_rate,
            values,
            settings: Settings::new(&values),
            voices: vec![Voice::default(); 128],
            sustain: false,
            bend: 0.0,
            mix: [vec![0.0; BLOCK * OVERSAMPLE], vec![0.0; BLOCK * OVERSAMPLE]],
            decimators: [Decimator::new(BLOCK), Decimator::new(BLOCK)],
            preamps: [amp::Preamp::new(sample_rate * OVERSAMPLE as f32); 2],
            dc: Filter::new(FilterMode::HighPass1),
            tone: amp::ToneAndCabinet::default(),
            trem_phase: 0.0,
            wheel: 0.0,
            voicing_phase: 0.0,
            voicing: 0.0,
            monitor: Arc::new(Monitor::default()),
            last_key: 0,
            strikes: 0,
            level: 0.0,
        };
        piano.dc.set(20.0, 0.0, 0.0, sample_rate);
        piano.update_amp();
        piano.voicing = piano.settings.voicing;
        piano
    }

    /// The tremolo's depth now: the knob's plus the mod wheel's.
    fn trem_depth(&self) -> f32 {
        (self.settings.trem_depth + self.wheel).clamp(0.0, 1.0)
    }

    /// The voices sounding (for tests and examples).
    pub fn active_voices(&self) -> usize {
        self.voices.iter().filter(|v| v.active).count()
    }

    fn update_amp(&mut self) {
        let amp = self.settings.amp;
        for preamp in &mut self.preamps {
            preamp.set(&amp);
        }
        self.tone.set(&amp, self.rate);
    }

    fn live(&self) -> Live {
        Live {
            rate: self.rate * OVERSAMPLE as f32,
            pitch: cents_to_ratio(100.0 * self.bend),
            release: self.settings.release,
            voicing: self.voicing,
        }
    }

    fn note_on(&mut self, key: u8, velocity: u8) {
        let s = &self.settings;
        let velocity = velocity as f32 / 127.0;
        let [detune, decay, voicing, aim] = key_character(key);
        let f0 = note_to_hz(key as f32) * cents_to_ratio(detune * 6.0 * s.age);
        let angle = (pan(key, s.width) + 1.0) * FRAC_PI_4;
        let strike = Strike {
            f0,
            swing: s.swing * key_swing(f0, s.register),
            velocity_gain: db_to_gain(-s.range_db * (1.0 - velocity)),
            contact: voice::contact_time(f0, velocity, s.hardness),
            impact: voice::impact_time(f0, velocity, s.hardness),
            bell: s.bell * key_bell(f0, s.register),
            bell_decay: bell_time(f0),
            sustain: s.sustain,
            decay: decay_time(key as f32) * s.decay * (1.0 + 0.3 * s.age * decay),
            voicing_offset: 0.25 * s.age * voicing,
            beat: cents_to_ratio(0.4 + 0.4 * (1.0 + decay)),
            // A hammer never strikes quite square, nor is a tine quite round:
            // some sideways swing, a cent or so apart, more on a worn piano.
            sideways: 0.12 + 0.2 * s.age * (1.0 + aim),
            sideways_detune: cents_to_ratio((0.4 + 1.2 * s.age) * (1.5 + aim)),
            left: angle.cos() * std::f32::consts::SQRT_2,
            right: angle.sin() * std::f32::consts::SQRT_2,
        };
        let live = self.live();
        self.voices[key as usize].strike(&strike, &live);
        self.last_key = key;
        self.strikes = self.strikes.wrapping_add(1);
        self.monitor.set(live::STRIKES, (self.strikes % (1 << 24)) as f32);
        self.monitor.set(live::KEY, key as f32);
        self.monitor.set(live::VELOCITY, velocity);
    }

    /// Writes what changes as it plays to the monitor.
    fn update_monitor(&mut self) {
        let voice = &self.voices[self.last_key as usize];
        self.monitor.set(live::SWING, voice.swing());
        self.monitor.set(live::OFFSET, voice.offset());
        self.monitor.set(live::HELD, if voice.active && !voice.is_damped() { 1.0 } else { 0.0 });
        self.monitor.set(live::LEVEL, self.level);
        self.monitor.set(live::TREMOLO, self.trem_phase);
        self.monitor.set(live::VOICING, self.voicing);
        self.monitor.set(live::TREMOLO_DEPTH, self.trem_depth());
        self.level = 0.0;
    }

    fn note_off(&mut self, key: u8) {
        let voice = &mut self.voices[key as usize];
        if !voice.active || !voice.held {
            return;
        }
        if self.sustain {
            voice.held = false;
            voice.sustained = true;
        } else {
            voice.damp();
        }
    }

    fn control_change(&mut self, cc: u8, value: u8) {
        match cc {
            64 => {
                self.sustain = value >= 64;
                if !self.sustain {
                    for voice in self.voices.iter_mut().filter(|v| v.sustained) {
                        voice.damp();
                    }
                }
            }
            // All sound off: silence now.
            120 => self.voices.iter_mut().for_each(Voice::silence),
            // The mod wheel: more tremolo.
            1 => self.wheel = value as f32 / 127.0,
            // Reset controllers.
            121 => {
                self.bend = 0.0;
                self.wheel = 0.0;
                self.control_change(64, 0);
            }
            // All notes off: as if every key went up.
            123 => {
                for key in 0..128 {
                    self.note_off(key);
                }
            }
            _ => {}
        }
    }

    fn render_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let frames = left.len();
        // The voicing LFO, once a block (the voices ramp to it).
        let s = &self.settings;
        self.voicing = s.voicing + s.voicing_mod * (TAU * self.voicing_phase).sin();
        self.voicing_phase = (self.voicing_phase + s.voicing_rate * frames as f32 / self.rate).fract();
        let os = frames * OVERSAMPLE;
        let live = self.live();
        let [mix_l, mix_r] = &mut self.mix;
        let (mix_l, mix_r) = (&mut mix_l[..os], &mut mix_r[..os]);
        mix_l.fill(0.0);
        mix_r.fill(0.0);
        for voice in self.voices.iter_mut().filter(|v| v.active) {
            voice.render(mix_l, mix_r, &live);
        }
        let mut level = self.level;
        for (mix, preamp) in [&mut *mix_l, &mut *mix_r].into_iter().zip(&mut self.preamps) {
            for x in mix.iter_mut() {
                let input = *x * 0.3;
                level = level.max(input.abs());
                *x = preamp.process(input);
            }
        }
        self.level = level;
        self.decimators[0].process(mix_l, left);
        self.decimators[1].process(mix_r, right);
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            *l = self.dc.process(0, *l);
            *r = self.dc.process(1, *r);
        }
        self.tone.process(left, right);

        let s = &self.settings;
        let step = s.trem_rate / self.rate;
        let depth = self.trem_depth();
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            if depth > 0.0 {
                let lfo = (TAU * self.trem_phase).sin();
                let (gl, gr) = if s.autopan {
                    (1.0 - depth * (1.0 + lfo) / 2.0, 1.0 - depth * (1.0 - lfo) / 2.0)
                } else {
                    let g = 1.0 - depth * (1.0 + lfo) / 2.0;
                    (g, g)
                };
                *l *= gl;
                *r *= gr;
            }
            self.trem_phase = (self.trem_phase + step).fract();
        }
    }
}

impl Engine for EPiano {
    fn midi(&mut self, message: &[u8]) {
        let (Some(&status), data1, data2) = (message.first(), message.get(1).copied().unwrap_or(0), message.get(2).copied().unwrap_or(0)) else {
            return;
        };
        match status & 0xf0 {
            0x90 if data2 > 0 => self.note_on(data1 & 0x7f, data2),
            0x80 | 0x90 => self.note_off(data1 & 0x7f),
            0xb0 => self.control_change(data1, data2),
            // ±2 semitones.
            0xe0 => self.bend = (((data2 as i32) << 7 | data1 as i32) - 8192) as f32 / 8192.0 * 2.0,
            _ => {}
        }
    }

    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.chunks_mut(BLOCK).zip(right.chunks_mut(BLOCK)) {
            self.render_block(l, r);
        }
        self.update_monitor();
    }

    fn set_control(&mut self, index: usize, value: f32) {
        let Some(control) = CONTROLS.get(index) else {
            return;
        };
        self.values[index] = value.clamp(control.min, control.max);
        self.settings = Settings::new(&self.values);
        if (AMP_TYPE..=TREBLE).contains(&index) && index != WIDTH {
            self.update_amp();
        }
    }

    fn monitor(&self) -> Option<Arc<Monitor>> {
        Some(self.monitor.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_name_real_controls_within_range() {
        for (name, values) in PRESETS {
            for (symbol, value) in *values {
                let control = CONTROLS.iter().find(|c| c.symbol == *symbol).unwrap_or_else(|| panic!("{name}: {symbol}"));
                assert!((control.min..=control.max).contains(value), "{name}: {symbol} = {value}");
            }
        }
        // The index constants name the controls they mean.
        assert_eq!(CONTROLS[TREM_MODE].symbol, "trem_mode");
        assert_eq!(CONTROLS[VOICING].symbol, "voicing");
        assert_eq!(CONTROLS[SUSTAIN].symbol, "sustain");
        assert_eq!(CONTROLS[REGISTER].symbol, "register");
        assert_eq!(CONTROLS[SWEEP_RATE].symbol, "sweep_rate");
    }

    #[test]
    fn plays_holds_with_the_pedal_and_falls_silent() {
        let mut piano = EPiano::new(48000.0);
        let (mut l, mut r) = (vec![0.0; 4800], vec![0.0; 4800]);
        piano.midi(&[0xb0, 64, 127]);
        piano.midi(&[0x90, 60, 100]);
        piano.render(&mut l, &mut r);
        let peak = l.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(peak > 0.05 && peak < 1.0, "{peak}");
        piano.midi(&[0x80, 60, 0]);
        piano.render(&mut l, &mut r);
        assert_eq!(piano.active_voices(), 1, "the pedal holds it");
        piano.midi(&[0xb0, 64, 0]);
        for _ in 0..20 {
            piano.render(&mut l, &mut r);
        }
        assert_eq!(piano.active_voices(), 0);
        assert!(l.iter().all(|x| x.abs() < 1e-3));
    }
}
