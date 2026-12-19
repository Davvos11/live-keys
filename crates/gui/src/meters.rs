//! The level meters' display state: what the engine measured (`Engine::take_slot_levels`,
//! `Engine::take_master_levels`), polled every [`POLL_INTERVAL`] and turned into what a
//! meter shows — dB, peaks that fall back at [`FALL_DB_PER_SECOND`], a peak hold, and a
//! clip light that stays on for a while after the clipping stops (or until it's clicked). Every meter style draws from these.

use std::time::Duration;

use live_keys_engine::{Levels, MasterLevels};

use crate::MeterView;

pub const POLL_INTERVAL: Duration = Duration::from_millis(33);
/// The bottom of every meter, dB; quieter reads as this.
pub const FLOOR_DB: f32 = -60.0;
/// How fast a shown peak falls back after the sound stops.
const FALL_DB_PER_SECOND: f32 = 20.0;
/// How long the peak hold line stays before falling.
const HOLD: Duration = Duration::from_millis(1500);
/// A slot is "clipped" when it alone goes over full scale after its volume:
/// the mix can't take it without the limiter working hard (or, with the
/// limiter off, clipping). The master is clipped when its output reaches full
/// scale, which only happens with the limiter off.
const CLIP: f32 = 1.0;
/// The gain reduction shown falls back like the peaks.
const REDUCTION_FALL_DB_PER_SECOND: f32 = 20.0;

/// dB for a linear level, at least [`FLOOR_DB`].
pub fn db(level: f32) -> f32 {
    if level > 0.0 { (20.0 * level.log10()).max(FLOOR_DB) } else { FLOOR_DB }
}

/// One meter's state between polls.
#[derive(Debug, Clone, Copy)]
pub struct Meter {
    peak_db: [f32; 2],
    hold_db: [f32; 2],
    /// Time since each side's hold was set.
    held_for: [Duration; 2],
    rms_db: [f32; 2],
    /// The highest peak since the clip light was last reset, dB.
    max_db: f32,
    clipped: bool,
    /// Time since it last clipped, while the clip light is on.
    since_clip: Duration,
}

impl Default for Meter {
    fn default() -> Self {
        Self {
            peak_db: [FLOOR_DB; 2],
            hold_db: [FLOOR_DB; 2],
            held_for: [Duration::ZERO; 2],
            rms_db: [FLOOR_DB; 2],
            max_db: FLOOR_DB,
            clipped: false,
            since_clip: Duration::ZERO,
        }
    }
}

impl Meter {
    /// Takes in a poll's levels, `elapsed` after the last one. The clip light
    /// goes off `clip_hold` after the last clip (`None`: only when clicked).
    pub fn update(&mut self, levels: &Levels, elapsed: Duration, clip_hold: Option<Duration>) {
        let fall = FALL_DB_PER_SECOND * elapsed.as_secs_f32();
        for side in 0..2 {
            let peak = db(levels.peak[side]);
            self.peak_db[side] = peak.max(self.peak_db[side] - fall).max(FLOOR_DB);
            self.held_for[side] += elapsed;
            if peak >= self.hold_db[side] {
                self.hold_db[side] = peak;
                self.held_for[side] = Duration::ZERO;
            } else if self.held_for[side] > HOLD {
                self.hold_db[side] = (self.hold_db[side] - fall).max(self.peak_db[side]);
            }
            self.rms_db[side] = db(levels.rms[side]);
        }
        self.max_db = self.max_db.max(db(levels.max_peak()));
        if levels.max_peak() >= CLIP {
            self.clipped = true;
            self.since_clip = Duration::ZERO;
        } else if self.clipped {
            self.since_clip += elapsed;
            if clip_hold.is_some_and(|hold| self.since_clip >= hold) {
                self.reset_clip();
                self.max_db = self.peak_db[0].max(self.peak_db[1]);
            }
        }
    }

    /// Turns the clip light off and starts the highest peak over.
    pub fn reset_clip(&mut self) {
        self.clipped = false;
        self.max_db = FLOOR_DB;
    }

    pub fn view(&self) -> MeterView {
        MeterView {
            peak_l: self.peak_db[0],
            peak_r: self.peak_db[1],
            hold_l: self.hold_db[0],
            hold_r: self.hold_db[1],
            rms_l: self.rms_db[0],
            rms_r: self.rms_db[1],
            max: self.max_db,
            clipped: self.clipped,
        }
    }

    /// Whether it shows nothing (so a silent rack needn't redraw).
    pub fn is_idle(&self) -> bool {
        !self.clipped
            && self.max_db <= FLOOR_DB
            && self.peak_db.iter().chain(&self.hold_db).chain(&self.rms_db).all(|&level| level <= FLOOR_DB)
    }
}

/// The master's meter plus its loudness and the limiter's gain reduction.
#[derive(Debug, Clone, Copy)]
pub struct MasterMeter {
    pub output: Meter,
    /// Momentary loudness, LUFS, at least [`FLOOR_DB`].
    pub loudness: f32,
    /// Gain reduction shown, dB (positive), falling back like the peaks.
    pub reduction_db: f32,
}

impl Default for MasterMeter {
    fn default() -> Self {
        Self { output: Meter::default(), loudness: FLOOR_DB, reduction_db: 0.0 }
    }
}

impl MasterMeter {
    pub fn update(&mut self, levels: &MasterLevels, elapsed: Duration, clip_hold: Option<Duration>) {
        self.output.update(&levels.output, elapsed, clip_hold);
        self.loudness = levels.loudness.max(FLOOR_DB);
        let fall = REDUCTION_FALL_DB_PER_SECOND * elapsed.as_secs_f32();
        self.reduction_db = levels.gain_reduction_db.max(self.reduction_db - fall).max(0.0);
    }

    pub fn is_idle(&self) -> bool {
        self.output.is_idle() && self.loudness <= FLOOR_DB && self.reduction_db <= 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn levels(peak: f32) -> Levels {
        Levels { peak: [peak; 2], rms: [peak / 2.0; 2] }
    }

    /// A peak shows at once, falls back at its pace once the sound stops, and
    /// the hold line stays put for `HOLD` before following.
    #[test]
    fn peaks_fall_back_and_hold() {
        let mut meter = Meter::default();
        let tick = Duration::from_millis(100);
        meter.update(&levels(0.5), tick, None);
        let loud = db(0.5);
        assert_eq!(meter.view().peak_l, loud);
        meter.update(&levels(0.0), tick, None);
        assert!((meter.view().peak_l - (loud - 2.0)).abs() < 1e-4);
        assert_eq!(meter.view().hold_l, loud);
        for _ in 0..15 {
            meter.update(&levels(0.0), tick, None);
        }
        let view = meter.view();
        assert!(view.hold_l < loud && view.hold_l >= view.peak_l);
        assert!(!view.clipped);
    }

    #[test]
    fn clip_stays_until_reset() {
        let mut meter = Meter::default();
        meter.update(&levels(1.2), Duration::from_millis(33), None);
        for _ in 0..200 {
            meter.update(&levels(0.0), Duration::from_millis(33), None);
        }
        assert!(meter.view().clipped && !meter.is_idle());
        meter.reset_clip();
        assert!(meter.is_idle());
    }

    /// With a hold, the light goes off that long after the last clip: a new
    /// one starts the wait over.
    #[test]
    fn clip_goes_off_after_the_hold() {
        let mut meter = Meter::default();
        let hold = Some(Duration::from_secs(1));
        let tick = Duration::from_millis(100);
        meter.update(&levels(1.2), tick, hold);
        for _ in 0..8 {
            meter.update(&levels(0.1), tick, hold);
        }
        meter.update(&levels(1.2), tick, hold);
        for _ in 0..9 {
            meter.update(&levels(0.1), tick, hold);
        }
        assert!(meter.view().clipped);
        meter.update(&levels(0.1), tick, hold);
        let view = meter.view();
        assert!(!view.clipped && view.max < 0.0);
    }
}
