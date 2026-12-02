//! The effects around the amp: a compressor before it (as a pedal would be)
//! and the Suitcase's tremolo after it.
//!
//! - **Tremolo types**: Rhodes' Suitcase preamps differed. The early Peterson
//!   (1970–73) panned with an optical cell — a lamp and a photoresistor, whose
//!   resistance follows the light as a power law, so the two sides' gains
//!   aren't exact complements and dip together where they cross (its
//!   "cat's eye" on a scope). The late Janus (1977–79) swings harder, and
//!   players note its level drops when the tremolo is on. Mono is a plain
//!   tremolo, both sides at once.
//! - **Compressor**: stereo-linked, feed-forward, a soft knee; Amount lowers
//!   the threshold and raises the ratio together; make-up gain gives back
//!   half what a mezzo-forte note loses (more and the strikes a slow attack
//!   lets through would overshoot by as much), so loud notes come down and
//!   soft ones up. A slow attack lets the strike through.

use std::f32::consts::TAU;

pub const TREMOLO_TYPES: [&str; 3] = ["Peterson", "Janus", "Mono"];

/// The tremolo's gains (left, right) for `kind` (an index into
/// [`TREMOLO_TYPES`]) at `depth` (0..=1) and `phase` (0..1).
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
        _ => {
            let gain = 1.0 - depth * (1.0 + lfo) / 2.0;
            [gain, gain]
        }
    }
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
