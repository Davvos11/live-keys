//! The amp after the pickups: a preamp (its saturation curve and, for the
//! valve combo, power-supply sag), a tone stack (Bass, Mid, Treble, Bright)
//! and a speaker cabinet. Each amp type voices all three; the cabinet can
//! follow it or be picked.
//!
//! - **Suitcase**: the Rhodes Suitcase's Peterson preamp — soft, barely breaking
//!   up — into four 12″ speakers.
//! - **Valve amp**: a valve stage amp — a mid-scooped tone stack, a brighter
//!   top, valve-like asymmetric breakup that sags under hard playing — into two
//!   12″ speakers.
//! - **Clean amp**: a solid-state clean amp — flat, stiff, clipping only
//!   when pushed hard — into two 12″ speakers.
//! - **DI**: straight into the desk — the gentlest preamp, no speaker.
//! - **Dyno**: Dyno-My-Piano's replacement preamp (Chuck Monte, from 1974):
//!   clean and solid-state, its Overtone control lifting the upper
//!   harmonics (a presence lift here), its Bass Boost a low shelf (Bass);
//!   no speaker — the 80s sound went to the desk. The rest of the Dyno sound
//!   is the setup: pickups close, tines voiced for overtones (the Dyno preset).
//! - **200A**: the Wurlitzer 200A's own amp — a two-transistor preamp
//!   (~15 dB with feedback, clean but for a soft, even clipping played hard)
//!   and a 20 W class AB power amp into two 4×8″ ovals in the open-backed
//!   lid (little below ~90 Hz, breaking up above ~7 kHz).
//!
//! The preamp runs at the oversampled rate (it bends the signal); the tone
//! stack and the cabinet run after the decimator.

use live_keys_dsp::{Filter, FilterMode};

pub const AMP_TYPES: [&str; 6] = ["Suitcase", "Valve amp", "Clean amp", "DI", "Dyno", "200A"];
pub const CABINETS: [&str; 6] = ["Auto", "4×12", "2×12", "1×12", "None", "Ovals"];

/// What an amp type does.
struct Voicing {
    /// The saturation's shape: soft (`tanh`) or stiff (flat, then a knee).
    stiff: bool,
    /// Offset into the curve: its asymmetry (even harmonics), per unit of
    /// gain (see `bias_at`).
    bias: f32,
    /// How much the gain sags under a sustained loud signal (0: none).
    sag: f32,
    /// Drive's gain against the Suitcase's.
    drive: f32,
    /// The tone stack's corners (Hz) and its built-in mid scoop (dB).
    bass_hz: f32,
    mid_hz: f32,
    treble_hz: f32,
    scoop_db: f32,
    /// A built-in presence lift (Hz, dB).
    presence_hz: f32,
    presence_db: f32,
    /// The cabinet "Auto" picks (an index into [`CABINETS`]).
    cabinet: usize,
}

const VOICINGS: [Voicing; 6] = [
    Voicing { stiff: false, bias: 0.15, sag: 0.0, drive: 1.0, bass_hz: 150.0, mid_hz: 600.0, treble_hz: 2000.0, scoop_db: 0.0, presence_hz: 3500.0, presence_db: 0.0, cabinet: 1 },
    Voicing { stiff: false, bias: 0.35, sag: 1.5, drive: 1.3, bass_hz: 120.0, mid_hz: 500.0, treble_hz: 2500.0, scoop_db: -5.0, presence_hz: 3500.0, presence_db: 0.0, cabinet: 2 },
    Voicing { stiff: true, bias: 0.02, sag: 0.0, drive: 0.8, bass_hz: 100.0, mid_hz: 800.0, treble_hz: 3000.0, scoop_db: 0.0, presence_hz: 3500.0, presence_db: 0.0, cabinet: 2 },
    Voicing { stiff: false, bias: 0.0, sag: 0.0, drive: 0.5, bass_hz: 150.0, mid_hz: 600.0, treble_hz: 2000.0, scoop_db: 0.0, presence_hz: 3500.0, presence_db: 0.0, cabinet: 4 },
    Voicing { stiff: true, bias: 0.01, sag: 0.0, drive: 0.6, bass_hz: 110.0, mid_hz: 700.0, treble_hz: 4000.0, scoop_db: -1.5, presence_hz: 3200.0, presence_db: 5.0, cabinet: 4 },
    Voicing { stiff: false, bias: 0.25, sag: 0.0, drive: 0.7, bass_hz: 150.0, mid_hz: 800.0, treble_hz: 2500.0, scoop_db: 0.0, presence_hz: 3500.0, presence_db: 0.0, cabinet: 5 },
];

/// A cabinet's filters, as (mode, Hz, resonance dB, gain dB).
type Stage = (FilterMode, f32, f32, f32);
const CABINET_STAGES: [&[Stage]; 6] = [
    &[],
    // Four 12″, closed: a low resonance, a presence bump, a steep top.
    &[(FilterMode::HighPass2, 75.0, 3.0, 0.0), (FilterMode::Bell, 2200.0, 0.0, 2.0), (FilterMode::LowPass4, 4800.0, 0.0, 0.0)],
    // Two 12″, open back: less low-mid, more presence, a little more top.
    &[
        (FilterMode::HighPass2, 90.0, 1.5, 0.0),
        (FilterMode::Bell, 400.0, 0.0, -2.0),
        (FilterMode::Bell, 2500.0, 0.0, 3.0),
        (FilterMode::LowPass4, 5500.0, 0.0, 0.0),
    ],
    // One 12″: lighter bass, a forward mid.
    &[(FilterMode::HighPass2, 110.0, 2.0, 0.0), (FilterMode::Bell, 1200.0, 0.0, 3.0), (FilterMode::LowPass4, 4200.0, 0.0, 0.0)],
    &[],
    // The 200A's two 4×8″ ovals in an open lid: little bass, a forward
    // upper mid, breaking up above 7 kHz.
    &[(FilterMode::HighPass2, 90.0, 2.0, 0.0), (FilterMode::Bell, 1800.0, 0.0, 2.5), (FilterMode::LowPass4, 7500.0, 0.0, 0.0)],
];
const MAX_STAGES: usize = 4;

/// The Bright switch: a treble lift, strongest at low drive (as a bright
/// capacitor across a volume control).
const BRIGHT_HZ: f32 = 3000.0;
const BRIGHT_DB: f32 = 6.0;
/// The level a loud single note reaches at the preamp, kept whatever the drive.
const LOUD: f32 = 0.3;

/// The amp's settings, from the controls.
#[derive(Clone, Copy, PartialEq)]
pub struct Settings {
    /// Indices into [`AMP_TYPES`] and [`CABINETS`].
    pub kind: usize,
    pub cabinet: usize,
    /// Drive, 0..=1.
    pub drive: f32,
    pub bright: bool,
    /// dB.
    pub bass: f32,
    pub mid: f32,
    pub treble: f32,
}

impl Settings {
    fn voicing(&self) -> &'static Voicing {
        &VOICINGS[self.kind.min(VOICINGS.len() - 1)]
    }

    /// The cabinet it plays through (resolving "Auto").
    pub fn cabinet(&self) -> usize {
        if self.cabinet == 0 { self.voicing().cabinet } else { self.cabinet.min(CABINETS.len() - 1) }
    }

    /// The preamp's gain into its curve.
    fn gain(&self) -> f32 {
        (0.2 + 12.0 * self.drive * self.drive) * self.voicing().drive
    }

    fn bright_db(&self) -> f32 {
        if self.bright { BRIGHT_DB * (1.0 - 0.7 * self.drive) } else { 0.0 }
    }
}

#[inline]
fn shape(stiff: bool, u: f32) -> f32 {
    if stiff {
        // Flat until near 1, then a hard knee: u / (1 + u⁸)^(1/8).
        let u2 = u * u;
        let u8 = (u2 * u2) * (u2 * u2);
        u / (1.0 + u8).sqrt().sqrt().sqrt()
    } else {
        u.tanh()
    }
}

/// The bias as an offset into the curve at `gain`: it grows with the gain at
/// first (as the Suitcase's always did), then stops, or at high drive the
/// curve's whole input range would sit in its flat top.
fn bias_at(bias: f32, gain: f32) -> f32 {
    bias * gain.min(1.5)
}

/// The preamp's static curve: output for input `x`, normalised so a loud
/// note's level is the same at any drive.
pub fn curve(settings: &Settings, x: f32) -> f32 {
    let v = settings.voicing();
    let gain = settings.gain();
    let bias = bias_at(v.bias, gain);
    let offset = shape(v.stiff, bias);
    let norm = LOUD / (shape(v.stiff, gain * LOUD + bias) - offset);
    (shape(v.stiff, gain * x + bias) - offset) * norm
}

/// One channel's preamp at the oversampled rate.
#[derive(Clone, Copy)]
pub struct Preamp {
    stiff: bool,
    bias: f32,
    gain: f32,
    offset: f32,
    norm: f32,
    sag: f32,
    /// The sag's envelope of the drive into the curve, and its coefficients.
    envelope: f32,
    attack: f32,
    release: f32,
}

impl Preamp {
    pub fn new(rate: f32) -> Self {
        let mut preamp = Self { stiff: false, bias: 0.0, gain: 1.0, offset: 0.0, norm: 1.0, sag: 0.0, envelope: 0.0, attack: 0.0, release: 0.0 };
        preamp.attack = 1.0 - (-1.0 / (0.003 * rate)).exp();
        preamp.release = 1.0 - (-1.0 / (0.15 * rate)).exp();
        preamp
    }

    pub fn set(&mut self, settings: &Settings) {
        let v = settings.voicing();
        self.stiff = v.stiff;
        self.gain = settings.gain();
        self.bias = bias_at(v.bias, self.gain);
        self.offset = shape(v.stiff, self.bias);
        self.norm = LOUD / (shape(v.stiff, self.gain * LOUD + self.bias) - self.offset);
        self.sag = v.sag;
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let mut u = self.gain * x + self.bias;
        if self.sag > 0.0 {
            let level = u.abs();
            let coefficient = if level > self.envelope { self.attack } else { self.release };
            self.envelope += (level - self.envelope) * coefficient;
            // Only past the curve's linear part does the supply sag.
            u /= 1.0 + self.sag * (self.envelope - 1.0).max(0.0);
        }
        (shape(self.stiff, u) - self.offset) * self.norm
    }
}

/// The tone stack and the cabinet, stereo, at the sample rate.
pub struct ToneAndCabinet {
    bass: Filter,
    mid: Filter,
    treble: Filter,
    bright: Filter,
    presence: Filter,
    cabinet: [Filter; MAX_STAGES],
    stages: usize,
}

impl Default for ToneAndCabinet {
    fn default() -> Self {
        Self {
            bass: Filter::new(FilterMode::LowShelf),
            mid: Filter::new(FilterMode::Bell),
            treble: Filter::new(FilterMode::HighShelf),
            bright: Filter::new(FilterMode::HighShelf),
            presence: Filter::new(FilterMode::Bell),
            cabinet: [Filter::new(FilterMode::Bell); MAX_STAGES],
            stages: 0,
        }
    }
}

impl ToneAndCabinet {
    pub fn set(&mut self, settings: &Settings, rate: f32) {
        let v = settings.voicing();
        self.bass.set(v.bass_hz, 0.0, settings.bass, rate);
        self.mid.set(v.mid_hz, 0.0, settings.mid + v.scoop_db, rate);
        self.treble.set(v.treble_hz, 0.0, settings.treble, rate);
        self.bright.set(BRIGHT_HZ, 0.0, settings.bright_db(), rate);
        self.presence.set(v.presence_hz, 0.0, v.presence_db, rate);
        let stages = CABINET_STAGES[settings.cabinet()];
        for (filter, &(mode, hz, resonance, gain)) in self.cabinet.iter_mut().zip(stages) {
            if filter.mode() != mode {
                *filter = Filter::new(mode);
            }
            filter.set(hz, resonance, gain, rate);
        }
        self.stages = stages.len();
    }

    /// Filters a block of both channels in place.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for filter in [&mut self.bass, &mut self.mid, &mut self.treble, &mut self.bright, &mut self.presence] {
            if filter.is_identity() {
                continue;
            }
            for (l, r) in left.iter_mut().zip(right.iter_mut()) {
                *l = filter.process(0, *l);
                *r = filter.process(1, *r);
            }
        }
        for filter in &mut self.cabinet[..self.stages] {
            for (l, r) in left.iter_mut().zip(right.iter_mut()) {
                *l = filter.process(0, *l);
                *r = filter.process(1, *r);
            }
        }
    }
}

/// The tone stack's gain at `f` Hz (dB), Bright included.
pub fn tone_db(settings: &Settings, f: f32) -> f32 {
    let v = settings.voicing();
    shelf_db(f, v.bass_hz, settings.bass, false)
        + bell_db(f, v.mid_hz, settings.mid + v.scoop_db)
        + shelf_db(f, v.treble_hz, settings.treble, true)
        + shelf_db(f, BRIGHT_HZ, settings.bright_db(), true)
        + bell_db(f, v.presence_hz, v.presence_db)
}

/// The tone stack's middle: where the Mid band sits (Hz).
pub fn mid_hz(settings: &Settings) -> f32 {
    settings.voicing().mid_hz
}

/// The cabinet's gain at `f` Hz (dB).
pub fn cabinet_db(settings: &Settings, f: f32) -> f32 {
    CABINET_STAGES[settings.cabinet()]
        .iter()
        .map(|&(mode, hz, resonance, gain)| {
            let w = f / hz;
            let q = std::f32::consts::FRAC_1_SQRT_2 * 10f32.powf(resonance / 20.0);
            match mode {
                FilterMode::HighPass2 => 20.0 * (w * w / second_order(w, q)).log10(),
                // Two Butterworth stages, as the filter has them.
                FilterMode::LowPass4 => -20.0 * (second_order(w, 0.541_196_1) * second_order(w, 1.306_563)).log10(),
                FilterMode::Bell => bell_db(f, hz, gain),
                _ => 0.0,
            }
        })
        .sum()
}

/// |s² + s/q + 1| at s = jw.
fn second_order(w: f32, q: f32) -> f32 {
    ((1.0 - w * w).powi(2) + (w / q).powi(2)).sqrt()
}

/// A peaking filter's gain at `f` (its analog prototype, Q = 1/√2).
fn bell_db(f: f32, corner: f32, gain_db: f32) -> f32 {
    if gain_db == 0.0 {
        return 0.0;
    }
    let a = 10f32.powf(gain_db / 40.0);
    let w = f / corner;
    let q = std::f32::consts::FRAC_1_SQRT_2;
    let num = ((1.0 - w * w).powi(2) + (w * a / q).powi(2)).sqrt();
    let den = ((1.0 - w * w).powi(2) + (w / (a * q)).powi(2)).sqrt();
    20.0 * (num / den).log10()
}

/// A second-order shelf's gain at `f` (its analog prototype, Q = 1/√2).
pub fn shelf_db(f: f32, corner: f32, gain_db: f32, high: bool) -> f32 {
    if gain_db == 0.0 {
        return 0.0;
    }
    let a = 10f32.powf(gain_db / 40.0);
    let w = f / corner;
    let k = a.sqrt() * std::f32::consts::SQRT_2;
    // |s² + k·s + c| at s = jw.
    let mag = |s2: f32, c: f32| ((c - s2 * w * w).powi(2) + (k * w).powi(2)).sqrt();
    let ratio = if high { a * mag(a, 1.0) / mag(1.0, a) } else { a * mag(1.0, a) / mag(a, 1.0) };
    20.0 * ratio.log10()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(kind: usize) -> Settings {
        Settings { kind, cabinet: 0, drive: 0.15, bright: false, bass: 0.0, mid: 0.0, treble: 0.0 }
    }

    #[test]
    fn every_type_keeps_a_loud_note_level_and_passes_silence() {
        for kind in 0..AMP_TYPES.len() {
            for drive in [0.0, 0.5, 1.0] {
                let s = Settings { drive, ..settings(kind) };
                assert!((curve(&s, LOUD) - LOUD).abs() < 1e-4, "{kind} {drive}");
                assert!(curve(&s, 0.0).abs() < 1e-6);
                let mut preamp = Preamp::new(96000.0);
                preamp.set(&s);
                assert!((preamp.process(LOUD) - LOUD).abs() < 1e-3, "{kind} {drive}");
            }
        }
    }

    #[test]
    fn auto_cabinets_and_the_valve_amps_scoop() {
        assert_eq!(settings(0).cabinet(), 1);
        assert_eq!(settings(3).cabinet(), 4);
        assert_eq!(Settings { cabinet: 3, ..settings(0) }.cabinet(), 3);
        assert!(tone_db(&settings(1), 500.0) < -4.0);
        assert!(tone_db(&settings(0), 500.0).abs() < 0.1);
        // A cabinet passes its middle and cuts the very top.
        assert!(cabinet_db(&settings(0), 1000.0).abs() < 3.0);
        assert!(cabinet_db(&settings(0), 12000.0) < -20.0);
    }
}
