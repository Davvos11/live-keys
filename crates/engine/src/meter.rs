//! Level meters: what the audio thread measures on each slot's output and the
//! master output, and the atomics the control thread reads it from.
//!
//! Peaks are the loudest sample since the reader last took them (`fetch_max`
//! on the bits: non-negative floats order like their bits), so no peak is ever
//! missed between reads. RMS and loudness are running averages the audio
//! thread keeps and publishes after each block: an exponential average of the
//! square, over [`RMS_SECONDS`] (about a VU meter's pace) and, for loudness, of
//! the K-weighted square over [`LOUDNESS_SECONDS`] (EBU R128's momentary
//! loudness, with an exponential window standing in for its rectangular one).

use std::sync::atomic::{AtomicU32, Ordering};

use crate::engine::SLOT_COUNT;

/// The RMS average's time constant.
pub const RMS_SECONDS: f64 = 0.3;
/// The loudness average's time constant.
pub const LOUDNESS_SECONDS: f64 = 0.4;

/// One meter's readings, linear (1.0 = full scale), left and right (a mono
/// output reads the same on both).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Levels {
    /// The loudest sample since the last read.
    pub peak: [f32; 2],
    /// The running RMS level now.
    pub rms: [f32; 2],
}

impl Levels {
    /// Left or right, whichever is louder.
    pub fn max_peak(&self) -> f32 {
        self.peak[0].max(self.peak[1])
    }
}

/// The master output's readings: what goes to the device, after the limiter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MasterLevels {
    pub output: Levels,
    /// Momentary loudness, LUFS (`f32::NEG_INFINITY` in silence).
    pub loudness: f32,
    /// The limiter's deepest gain reduction since the last read, dB (0: none).
    pub gain_reduction_db: f32,
}

impl Default for MasterLevels {
    fn default() -> Self {
        Self { output: Levels::default(), loudness: f32::NEG_INFINITY, gain_reduction_db: 0.0 }
    }
}

/// A meter's atomics.
#[derive(Default)]
struct Cell {
    peak: [AtomicU32; 2],
    /// The running mean square, as `f32` bits.
    mean_square: [AtomicU32; 2],
}

impl Cell {
    fn take(&self) -> Levels {
        let peak = |side: usize| f32::from_bits(self.peak[side].swap(0, Ordering::Relaxed));
        let rms = |side: usize| f32::from_bits(self.mean_square[side].load(Ordering::Relaxed)).sqrt();
        Levels { peak: [peak(0), peak(1)], rms: [rms(0), rms(1)] }
    }
}

/// Every meter, shared by the audio thread (writes) and the control thread
/// (reads).
#[derive(Default)]
pub(crate) struct Meters {
    slots: [Cell; SLOT_COUNT],
    master: Cell,
    /// The K-weighted mean square summed over left and right, as `f32` bits.
    loudness: AtomicU32,
    /// The limiter's deepest reduction since the last read, dB, as `f32` bits.
    reduction: AtomicU32,
    /// The last audio callback's frames, and how long until what it wrote
    /// plays (as the device reports it), microseconds.
    callback_frames: AtomicU32,
    output_delay_us: AtomicU32,
}

impl Meters {
    /// Notes an audio callback's size and output delay.
    pub fn set_timing(&self, frames: usize, output_delay: std::time::Duration) {
        self.callback_frames.store(u32::try_from(frames).unwrap_or(u32::MAX), Ordering::Relaxed);
        self.output_delay_us.store(u32::try_from(output_delay.as_micros()).unwrap_or(u32::MAX), Ordering::Relaxed);
    }

    /// The last callback's frames and output delay (0 and zero before the first).
    pub fn timing(&self) -> (u32, std::time::Duration) {
        (
            self.callback_frames.load(Ordering::Relaxed),
            std::time::Duration::from_micros(self.output_delay_us.load(Ordering::Relaxed).into()),
        )
    }

    pub fn take_slot(&self, slot: usize) -> Levels {
        self.slots[slot].take()
    }

    pub fn take_master(&self) -> MasterLevels {
        let mean_square = f32::from_bits(self.loudness.load(Ordering::Relaxed));
        MasterLevels {
            output: self.master.take(),
            loudness: loudness(mean_square),
            gain_reduction_db: f32::from_bits(self.reduction.swap(0, Ordering::Relaxed)),
        }
    }
}

/// LUFS for a K-weighted mean square summed over the channels (ITU-R BS.1770).
fn loudness(mean_square: f32) -> f32 {
    if mean_square > 0.0 { -0.691 + 10.0 * mean_square.log10() } else { f32::NEG_INFINITY }
}

/// The audio thread's side of one meter: the running averages between blocks.
pub(crate) struct Meter {
    /// Exponential averages of the square, per side.
    mean_square: [f32; 2],
    /// The averages' per-frame decay.
    decay: f64,
}

impl Meter {
    pub fn new(sample_rate: f64) -> Self {
        Self { mean_square: [0.0; 2], decay: (-1.0 / (RMS_SECONDS * sample_rate)).exp() }
    }

    /// Measures one block of `frames`: `side(0)` and `side(1)` give left's
    /// and right's samples.
    fn measure<I: Iterator<Item = f32>>(&mut self, cell: &Cell, frames: usize, side: impl Fn(usize) -> I) {
        if frames == 0 {
            return;
        }
        let keep = self.decay.powi(frames as i32) as f32;
        for (index, mean_square) in self.mean_square.iter_mut().enumerate() {
            let mut peak = 0.0f32;
            let mut sum = 0.0f32;
            for sample in side(index) {
                peak = peak.max(sample.abs());
                sum += sample * sample;
            }
            // `max` drops NaN: a NaN-producing plugin reads as silent.
            cell.peak[index].fetch_max(peak.to_bits(), Ordering::Relaxed);
            let block = sum / frames as f32;
            if block.is_finite() {
                *mean_square = *mean_square * keep + block * (1.0 - keep);
            }
            cell.mean_square[index].store(mean_square.to_bits(), Ordering::Relaxed);
        }
    }

    /// Measures a slot's block of `frames`: `side(0)` and `side(1)` give
    /// left's and right's samples as they go into the mix.
    pub fn measure_slot<I: Iterator<Item = f32>>(
        &mut self,
        meters: &Meters,
        slot: usize,
        frames: usize,
        side: impl Fn(usize) -> I,
    ) {
        self.measure(&meters.slots[slot], frames, side);
    }
}

/// The master output's meter: levels like a slot's, plus K-weighted loudness
/// and the limiter's gain reduction.
pub(crate) struct MasterMeter {
    levels: Meter,
    /// Per side: the K-weighting's two biquads.
    weighting: [[Biquad; 2]; 2],
    weighted_square: [f32; 2],
    loudness_decay: f64,
}

impl MasterMeter {
    pub fn new(sample_rate: f64) -> Self {
        let [shelf, high_pass] = k_weighting(sample_rate);
        Self {
            levels: Meter::new(sample_rate),
            weighting: [[shelf, high_pass]; 2],
            weighted_square: [0.0; 2],
            loudness_decay: (-1.0 / (LOUDNESS_SECONDS * sample_rate)).exp(),
        }
    }

    /// Measures a block of interleaved output `data` (`channels` wide), and the
    /// limiter's smallest gain over it.
    pub fn measure(&mut self, meters: &Meters, data: &[f32], channels: usize, min_gain: f32) {
        let frames = data.len() / channels;
        if frames == 0 {
            return;
        }
        let right = 1 % channels;
        self.levels.measure(&meters.master, frames, |side| {
            data.iter().skip(if side == 0 { 0 } else { right }).step_by(channels).copied()
        });
        // Mono counts once, not twice.
        let sides = if channels == 1 { 1 } else { 2 };
        let keep = self.loudness_decay.powi(frames as i32) as f32;
        let mut total = 0.0;
        for side in 0..sides {
            let offset = if side == 0 { 0 } else { right };
            let [shelf, high_pass] = &mut self.weighting[side];
            let mut sum = 0.0f32;
            for &sample in data.iter().skip(offset).step_by(channels) {
                let weighted = high_pass.process(shelf.process(sample));
                sum += weighted * weighted;
            }
            let block = sum / frames as f32;
            if block.is_finite() {
                self.weighted_square[side] = self.weighted_square[side] * keep + block * (1.0 - keep);
            } else {
                // Let the filters recover from a NaN.
                *shelf = shelf.cleared();
                *high_pass = high_pass.cleared();
            }
            total += self.weighted_square[side];
        }
        meters.loudness.store(total.to_bits(), Ordering::Relaxed);
        if min_gain < 1.0 {
            let reduction = -20.0 * min_gain.max(1e-6).log10();
            meters.reduction.fetch_max(reduction.to_bits(), Ordering::Relaxed);
        }
    }
}

/// A biquad (direct form I), `a0` normalised to 1.
#[derive(Debug, Clone, Copy)]
struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    x: [f32; 2],
    y: [f32; 2],
}

impl Biquad {
    fn new(b: [f64; 3], a: [f64; 2]) -> Self {
        Self { b: b.map(|c| c as f32), a: a.map(|c| c as f32), x: [0.0; 2], y: [0.0; 2] }
    }

    fn process(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.b[1] * self.x[0] + self.b[2] * self.x[1] - self.a[0] * self.y[0] - self.a[1] * self.y[1];
        self.x = [x, self.x[0]];
        self.y = [y, self.y[0]];
        y
    }

    fn cleared(&self) -> Self {
        Self { x: [0.0; 2], y: [0.0; 2], ..*self }
    }
}

/// BS.1770's K-weighting at `sample_rate`: its high shelf (+4 dB above about
/// 1.7 kHz, the head's effect) and its high-pass (below about 38 Hz), with
/// the filters' analogue parameters (as libebur128 derives them) so any
/// sample rate gets them, not only 48 kHz's tabled coefficients.
fn k_weighting(sample_rate: f64) -> [Biquad; 2] {
    use std::f64::consts::PI;
    let shelf = {
        let (f0, gain_db, q) = (1681.974450955533, 3.999843853973347, 0.7071752369554196);
        let k = (PI * f0 / sample_rate).tan();
        let vh = 10f64.powf(gain_db / 20.0);
        let vb = vh.powf(0.4996667741545416);
        let a0 = 1.0 + k / q + k * k;
        Biquad::new(
            [(vh + vb * k / q + k * k) / a0, 2.0 * (k * k - vh) / a0, (vh - vb * k / q + k * k) / a0],
            [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
        )
    };
    let high_pass = {
        let (f0, q) = (38.13547087602444, 0.5003270373238773);
        let k = (PI * f0 / sample_rate).tan();
        let a0 = 1.0 + k / q + k * k;
        Biquad::new([1.0, -2.0, 1.0], [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0])
    };
    [shelf, high_pass]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// At 48 kHz they match BS.1770's tabled coefficients.
    #[test]
    fn k_weighting_matches_the_standard_at_48k() {
        let [shelf, high_pass] = k_weighting(48_000.0);
        let close = |a: f32, b: f32| (a - b).abs() < 1e-5;
        assert!(close(shelf.b[0], 1.535_124_9) && close(shelf.b[1], -2.691_696_2) && close(shelf.b[2], 1.198_392_8));
        assert!(close(shelf.a[0], -1.690_659_3) && close(shelf.a[1], 0.732_480_8));
        // The high-pass's numerator is BS.1770's 1, -2, 1.
        assert!(close(high_pass.a[0], -1.990_047_5) && close(high_pass.a[1], 0.990_072_25));
    }

    /// BS.1770's check: a full-scale 997 Hz sine in one channel of two reads
    /// -3.01 LUFS.
    #[test]
    fn full_scale_sine_in_one_channel_reads_minus_3_lufs() {
        let rate = 48_000.0;
        let meters = Meters::default();
        let mut meter = MasterMeter::new(rate);
        let mut phase = 0.0f64;
        let mut block = vec![0.0f32; 2 * 256];
        for _ in 0..(10.0 * rate / 256.0) as usize {
            for frame in block.chunks_mut(2) {
                frame[0] = phase.sin() as f32;
                phase += 2.0 * std::f64::consts::PI * 997.0 / rate;
            }
            meter.measure(&meters, &block, 2, 1.0);
        }
        let levels = meters.take_master();
        assert!((levels.loudness + 3.01).abs() < 0.05, "read {} LUFS", levels.loudness);
        assert!((levels.output.rms[0] - std::f32::consts::FRAC_1_SQRT_2).abs() < 0.01);
        assert_eq!(levels.output.rms[1], 0.0);
        assert!((levels.output.peak[0] - 1.0).abs() < 1e-3);
        assert_eq!(levels.gain_reduction_db, 0.0);
    }
}
