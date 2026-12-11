//! The effects around the amp: a compressor before it (as a pedal would be)
//! and the Suitcase's tremolo after it.
//!
//! - **Tremolo types**: Rhodes' Suitcase preamps differed. The early Peterson
//!   (1970–73) panned with an optical cell — a lamp and a photoresistor, whose
//!   resistance follows the light as a power law, so the two sides' gains
//!   aren't exact complements and dip together where they cross (its
//!   "cat's eye" on a scope). The late Janus (1977–79) swings harder, and
//!   players note its level drops when the tremolo is on. Mono is a plain
//!   tremolo, both sides at once. The Wurlitzer 200A's "vibrato" is a mono
//!   tremolo too: a twin-T oscillator lights an LED half of each cycle, and a
//!   light-dependent resistor across the preamp's feedback follows it, fast
//!   to brighten (~3 ms), slow to fade (~50 ms) — a choppy swing of ~8 dB at
//!   full depth ([`Ldr`]).
//! - **Compressor**: stereo-linked, feed-forward, a soft knee; Amount lowers
//!   the threshold and raises the ratio together; make-up gain gives back
//!   half what a mezzo-forte note loses (more and the strikes a slow attack
//!   lets through would overshoot by as much), so loud notes come down and
//!   soft ones up. A slow attack lets the strike through.

use std::f32::consts::TAU;

pub const TREMOLO_TYPES: [&str; 4] = ["Peterson", "Janus", "Mono", "200A"];
/// The index of the 200A's light-cell tremolo in [`TREMOLO_TYPES`].
pub const LDR_TREMOLO: usize = 3;

/// The tremolo's gains (left, right) for `kind` (an index into
/// [`TREMOLO_TYPES`]) at `depth` (0..=1) and `phase` (0..1). The 200A's
/// depends on its light cell's past: [`Ldr`] (here, its LED's drive alone).
pub fn tremolo_gains(kind: usize, depth: f32, phase: f32) -> [f32; 2] {
    let lfo = (TAU * phase).sin();
    match kind {
        0 => {
            // The lamp's brightness on either side, through the cell's curve.
            let cell = |x: f32| ((1.0 + x) / 2.0).powf(1.6);
            [1.0 - depth * cell(lfo), 1.0 - depth * cell(-lfo)]
        }
        1 => {
            let hard = (2.2 * lfo).tanh() / 2.2f32.tanh();
            // About 1.5 dB quieter at full depth.
            let level = 1.0 - 0.16 * depth;
            [level * (1.0 - depth * (1.0 + hard) / 2.0), level * (1.0 - depth * (1.0 - hard) / 2.0)]
        }
        LDR_TREMOLO => {
            let gain = ldr_gain(depth, lfo.max(0.0));
            [gain, gain]
        }
        _ => {
            let gain = 1.0 - depth * (1.0 + lfo) / 2.0;
            [gain, gain]
        }
    }
}

/// The 200A tremolo's swing at full depth, dB.
const LDR_DB: f32 = 8.0;
const LDR_ATTACK: f32 = 0.003;
const LDR_RELEASE: f32 = 0.05;

/// The gain with the light cell at `light` (0 dark .. 1 lit): lit, it
/// shunts the feedback and the preamp gives its most.
fn ldr_gain(depth: f32, light: f32) -> f32 {
    10f32.powf(-LDR_DB * depth * (1.0 - light) / 20.0)
}

/// The 200A's light cell: how lit it is, following the LED.
#[derive(Clone, Copy, Default)]
pub struct Ldr {
    light: f32,
}

impl Ldr {
    /// The gain for the next sample at `phase` (0..1), `depth`, `rate`.
    pub fn gain(&mut self, depth: f32, phase: f32, rate: f32) -> f32 {
        let led = (TAU * phase).sin().max(0.0);
        let time = if led > self.light { LDR_ATTACK } else { LDR_RELEASE };
        self.light += (led - self.light) * (1.0 - (-1.0 / (time * rate)).exp());
        ldr_gain(depth, self.light)
    }
}

/// One cycle of the 200A tremolo's gain at `rate` Hz, settled, at `points`
/// phases (for a display).
pub fn ldr_cycle(depth: f32, rate: f32, points: usize) -> Vec<f32> {
    let mut ldr = Ldr::default();
    let steps = points.max(1);
    let sample_rate = rate * steps as f32;
    // Three cycles to settle, then the one shown.
    for i in 0..3 * steps {
        ldr.gain(depth, i as f32 / steps as f32 % 1.0, sample_rate);
    }
    (0..steps).map(|i| ldr.gain(depth, i as f32 / steps as f32, sample_rate)).collect()
}

/// A compressor on the mix (a single note at velocity 100 reaches about
/// 0.55 there, at 127 about 1.2).
#[derive(Clone, Copy, Default)]
pub struct Compressor {
    /// Off at Amount 0.
    active: bool,
    threshold_db: f32,
    /// 1 − 1/ratio.
    slope: f32,
    makeup_db: f32,
    attack: f32,
    release: f32,
    /// The level detector's envelope (linear), and the gain reduction it
    /// gave last (dB, ≥ 0).
    envelope: f32,
    reduction_db: f32,
}

/// The knee's width, dB.
const KNEE_DB: f32 = 6.0;
/// The make-up gain: [`MAKEUP`] × the reduction at this level, dB.
const MEZZO_FORTE_DB: f32 = -6.0;
const MAKEUP: f32 = 0.5;
/// The release, seconds.
const RELEASE: f32 = 0.15;

impl Compressor {
    /// `amount` 0..=1, `attack` seconds, at `rate`.
    pub fn set(&mut self, amount: f32, attack: f32, rate: f32) {
        self.active = amount > 0.0;
        (self.threshold_db, self.slope, self.makeup_db) = curve(amount);
        self.attack = 1.0 - (-1.0 / (attack.max(1e-4) * rate)).exp();
        self.release = 1.0 - (-1.0 / (RELEASE * rate)).exp();
        if !self.active {
            self.reduction_db = 0.0;
        }
    }

    /// Compresses a block of both channels in place.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        if !self.active {
            return;
        }
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let level = l.abs().max(r.abs());
            let coefficient = if level > self.envelope { self.attack } else { self.release };
            self.envelope += (level - self.envelope) * coefficient;
            let level_db = 20.0 * self.envelope.max(1e-6).log10();
            self.reduction_db = gain_reduction(level_db, self.threshold_db, self.slope);
            let gain = 10f32.powf((self.makeup_db - self.reduction_db) / 20.0);
            *l *= gain;
            *r *= gain;
        }
    }

    /// The gain reduction now, dB (≥ 0).
    pub fn reduction_db(&self) -> f32 {
        self.reduction_db
    }

    /// The level its detector hears now, dB.
    pub fn input_db(&self) -> f32 {
        20.0 * self.envelope.max(1e-6).log10()
    }
}

/// The threshold (dB), the slope (1 − 1/ratio) and the make-up gain (dB) at
/// `amount` (0..=1).
fn curve(amount: f32) -> (f32, f32, f32) {
    let threshold_db = -24.0 * amount;
    let slope = 1.0 - 1.0 / (1.0 + 5.0 * amount);
    // Half what a mezzo-forte note loses, given back: more would let the
    // strikes (which pass before a slow attack bites) overshoot by as much.
    (threshold_db, slope, MAKEUP * gain_reduction(MEZZO_FORTE_DB, threshold_db, slope))
}

/// The compressor's gain (dB) on a steady `level_db` at `amount` (0..=1):
/// its static curve, for a display.
pub fn compressor_gain_db(amount: f32, level_db: f32) -> f32 {
    if amount <= 0.0 {
        return 0.0;
    }
    let (threshold_db, slope, makeup_db) = curve(amount);
    makeup_db - gain_reduction(level_db, threshold_db, slope)
}

/// The gain reduction (dB) at `level_db`, with a soft knee.
fn gain_reduction(level_db: f32, threshold_db: f32, slope: f32) -> f32 {
    let over = level_db - threshold_db;
    if over <= -KNEE_DB / 2.0 {
        0.0
    } else if over < KNEE_DB / 2.0 {
        slope * (over + KNEE_DB / 2.0).powi(2) / (2.0 * KNEE_DB)
    } else {
        slope * over
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_knee_joins_both_sides_smoothly() {
        let slope = 0.75;
        let at = |over: f32| gain_reduction(over, 0.0, slope);
        assert_eq!(at(-KNEE_DB / 2.0), 0.0);
        assert!((at(KNEE_DB / 2.0) - slope * KNEE_DB / 2.0).abs() < 1e-5);
        assert!(at(0.0) > 0.0 && at(0.0) < at(1.0));
    }

    #[test]
    fn the_light_cell_brightens_fast_and_fades_slowly() {
        // At 6 Hz: from its quietest to its loudest in well under half a
        // cycle, back down over most of the rest.
        let cycle = ldr_cycle(1.0, 6.0, 600);
        let (low, high) = (cycle.iter().copied().fold(f32::MAX, f32::min), cycle.iter().copied().fold(0.0, f32::max));
        let at = |v: f32| cycle.iter().position(|&g| g == v).unwrap();
        let rise = (at(high) + 600 - at(low)) % 600;
        assert!(rise < 200, "rise {rise} of 600");
        assert!(20.0 * (high / low).log10() > 5.0, "{low}..{high}");
    }

    #[test]
    fn loud_notes_come_down_and_quiet_ones_up() {
        let mut comp = Compressor::default();
        comp.set(1.0, 0.001, 48000.0);
        let mut level = |amplitude: f32| {
            let (mut l, mut r) = (vec![amplitude; 48000], vec![amplitude; 48000]);
            comp.process(&mut l, &mut r);
            l[47999] / amplitude
        };
        let loud = level(1.2);
        let quiet = level(0.05);
        assert!(loud < 0.5 && quiet > 1.5, "loud {loud}, quiet {quiet}");
    }
}
