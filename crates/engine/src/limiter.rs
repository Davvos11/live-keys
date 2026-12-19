//! The master output's brickwall limiter: the last stage before the device, so
//! nothing the rack plays can go over [`CEILING_DB`] and clip at the converter.
//!
//! A look-ahead design that can't overshoot: each frame's needed gain (the
//! ceiling over its loudest channel, 1 below it) goes through a sliding minimum
//! over the look-ahead window, an exponential release, and a moving average over
//! the same window; the audio is delayed by the window less one frame. Every
//! gain the average takes in is at most the needed gain of the frame it's
//! applied to, so the average is too: the gain ramps down linearly over the
//! window ahead of a peak and recovers at the release's pace. Channels share
//! one gain, so the stereo image stays put.
//!
//! Switching it off releases the gain to 1 at the same pace but keeps the delay,
//! so switching never jumps and the latency doesn't change.
//!
//! The look-ahead can be set from [`MIN_LOOKAHEAD_SECONDS`] to
//! [`MAX_LOOKAHEAD_SECONDS`]: longer turns down more gently ahead of a hard hit
//! (less distortion), at the cost of latency. Its buffers are sized for the
//! longest, so changing it doesn't allocate; the change starts over from
//! silence (a gap as long as the delay).

/// Where the output's peaks stop, dBFS: a little room for the inter-sample
/// peaks a resampler (PipeWire's, to the device's rate) or a converter adds.
pub const CEILING_DB: f32 = -1.0;
/// The look-ahead, and so the limiter's latency: the default and the range.
pub const DEFAULT_LOOKAHEAD_SECONDS: f64 = 0.001;
pub const MIN_LOOKAHEAD_SECONDS: f64 = 0.001;
pub const MAX_LOOKAHEAD_SECONDS: f64 = 0.005;
/// Time for the gain to recover most of the way (1/e of the gap left) after a
/// peak.
pub const RELEASE_SECONDS: f64 = 0.08;

pub(crate) struct Limiter {
    enabled: bool,
    ceiling: f32,
    channels: usize,
    sample_rate: f64,
    /// The look-ahead window, frames (at least 1), and the longest it can be:
    /// what the rings below are sized for.
    window: usize,
    capacity: usize,
    /// The audio, delayed `window - 1` frames: a ring of interleaved frames.
    delay: Vec<f32>,
    delay_pos: usize,
    /// The sliding minimum's candidates, as (frame number, needed gain) in a
    /// ring: frame numbers rise and gains rise front to back.
    minima: Vec<(u64, f32)>,
    minima_front: usize,
    minima_len: usize,
    frame: u64,
    /// Release smoothing's state and its per-frame factor.
    released: f32,
    release: f32,
    /// The moving average's ring and running sum (f64: a long-running f32 sum
    /// drifts).
    average: Vec<f32>,
    average_pos: usize,
    average_sum: f64,
    /// The smallest gain applied since [`Limiter::take_min_gain`] last ran.
    min_gain: f32,
}

impl Limiter {
    /// One with a `lookahead` (seconds, clamped to the range).
    pub fn new(sample_rate: f64, channels: usize, enabled: bool, lookahead: f64) -> Self {
        let mut limiter = Self::with_window(sample_rate, channels, 1, enabled);
        limiter.set_lookahead(lookahead);
        limiter
    }

    /// One with a `window`-frame look-ahead (1: none, no latency).
    pub fn with_window(sample_rate: f64, channels: usize, window: usize, enabled: bool) -> Self {
        let window = window.max(1);
        let capacity = window.max(window_frames(MAX_LOOKAHEAD_SECONDS, sample_rate));
        Self {
            enabled,
            ceiling: 10f32.powf(CEILING_DB / 20.0),
            channels,
            sample_rate,
            window,
            capacity,
            delay: vec![0.0; (capacity - 1) * channels],
            delay_pos: 0,
            minima: vec![(0, 1.0); capacity],
            minima_front: 0,
            minima_len: 0,
            frame: 0,
            released: 1.0,
            release: (-1.0 / (RELEASE_SECONDS * sample_rate)).exp() as f32,
            average: vec![1.0; capacity],
            average_pos: 0,
            average_sum: window as f64,
            min_gain: 1.0,
        }
    }

    /// The latency it adds, frames.
    #[cfg(test)]
    fn latency(&self) -> usize {
        self.window - 1
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    /// Sets the look-ahead (seconds, clamped to the range). Doesn't allocate:
    /// fine on the audio thread. A change starts over from silence.
    pub fn set_lookahead(&mut self, seconds: f64) {
        let seconds = seconds.clamp(MIN_LOOKAHEAD_SECONDS, MAX_LOOKAHEAD_SECONDS);
        let window = window_frames(seconds, self.sample_rate).min(self.capacity);
        if window == self.window {
            return;
        }
        self.window = window;
        self.delay.fill(0.0);
        self.delay_pos = 0;
        self.minima_front = 0;
        self.minima_len = 0;
        self.average[..window].fill(self.released);
        self.average_pos = 0;
        self.average_sum = f64::from(self.released) * window as f64;
    }

    /// For a rack moved to a device with another channel count: allocates, so
    /// only off the audio thread. Starts over from silence.
    pub fn set_channels(&mut self, channels: usize) {
        if channels != self.channels {
            self.channels = channels;
            self.delay = vec![0.0; (self.capacity - 1) * channels];
            self.delay_pos = 0;
        }
    }

    /// The smallest gain it applied since the last call (1: none), for a
    /// gain-reduction meter.
    pub fn take_min_gain(&mut self) -> f32 {
        std::mem::replace(&mut self.min_gain, 1.0)
    }

    /// Limits interleaved `data` (`channels` wide, as set) in place.
    pub fn process(&mut self, data: &mut [f32]) {
        let channels = self.channels;
        for frame in data.chunks_exact_mut(channels) {
            // A plugin's NaN or infinity would poison the gain for good.
            let mut peak = 0.0f32;
            for sample in frame.iter_mut() {
                if !sample.is_finite() {
                    *sample = 0.0;
                }
                peak = peak.max(sample.abs());
            }
            let needed = if self.enabled && peak > self.ceiling { self.ceiling / peak } else { 1.0 };

            let minimum = self.push_minimum(needed);
            self.released = if minimum < self.released {
                minimum
            } else {
                minimum + (self.released - minimum) * self.release
            };
            self.average_sum += f64::from(self.released) - f64::from(self.average[self.average_pos]);
            self.average[self.average_pos] = self.released;
            self.average_pos = (self.average_pos + 1) % self.window;
            let gain = (self.average_sum / self.window as f64) as f32;
            self.min_gain = self.min_gain.min(gain);

            if self.window > 1 {
                let delayed = &mut self.delay[self.delay_pos * channels..][..channels];
                for (sample, delayed) in frame.iter_mut().zip(delayed) {
                    std::mem::swap(sample, delayed);
                }
                self.delay_pos = (self.delay_pos + 1) % (self.window - 1);
            }
            for sample in frame.iter_mut() {
                *sample *= gain;
                // Rounding in the average can leave a hair over.
                if self.enabled {
                    *sample = sample.clamp(-self.ceiling, self.ceiling);
                }
            }
        }
    }

    /// Adds this frame's needed gain to the sliding minimum and returns the
    /// minimum over the last `window` frames.
    fn push_minimum(&mut self, needed: f32) -> f32 {
        let window = self.window;
        let frame = self.frame;
        self.frame += 1;
        while self.minima_len > 0 {
            let back = (self.minima_front + self.minima_len - 1) % window;
            if self.minima[back].1 < needed {
                break;
            }
            self.minima_len -= 1;
        }
        if self.minima_len > 0 && self.minima[self.minima_front].0 + window as u64 <= frame {
            self.minima_front = (self.minima_front + 1) % window;
            self.minima_len -= 1;
        }
        let back = (self.minima_front + self.minima_len) % window;
        self.minima[back] = (frame, needed);
        self.minima_len += 1;
        self.minima[self.minima_front].1
    }
}

/// A look-ahead of `seconds` in frames: at least 1 (none).
pub fn window_frames(seconds: f64, sample_rate: f64) -> usize {
    (seconds * sample_rate).round().max(1.0) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    /// A burst of loud noise-ish material between quiet parts, stereo.
    fn material() -> Vec<f32> {
        let mut seed = 1u32;
        let mut noise = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0
        };
        (0..48_000)
            .flat_map(|frame| {
                let level = if (12_000..24_000).contains(&frame) { 3.0 } else { 0.3 };
                let left = noise() * level;
                [left, noise() * level * 0.5]
            })
            .collect()
    }

    #[test]
    fn never_exceeds_the_ceiling() {
        let mut limiter = Limiter::new(RATE, 2, true, DEFAULT_LOOKAHEAD_SECONDS);
        let ceiling = 10f32.powf(CEILING_DB / 20.0);
        let mut data = material();
        // Odd block sizes, so state carries across calls.
        for block in data.chunks_mut(2 * 37) {
            limiter.process(block);
        }
        let peak = data.iter().fold(0.0f32, |peak, s| peak.max(s.abs()));
        assert!(peak <= ceiling, "peak {peak} over the ceiling {ceiling}");
        assert!(limiter.take_min_gain() < 0.4);
    }

    #[test]
    fn delays_quiet_audio_without_changing_it() {
        let mut limiter = Limiter::new(RATE, 2, true, DEFAULT_LOOKAHEAD_SECONDS);
        let latency = limiter.latency();
        assert_eq!(latency, 47);
        let input: Vec<f32> = (0..2000).map(|i| ((i as f32) * 0.01).sin() * 0.5).collect();
        let mut data = input.clone();
        limiter.process(&mut data);
        assert!(data[..2 * latency].iter().all(|&s| s == 0.0));
        assert_eq!(&data[2 * latency..], &input[..input.len() - 2 * latency]);
        assert_eq!(limiter.take_min_gain(), 1.0);
    }

    /// The gain is down to the ceiling by the time the peak comes out, not
    /// after it: no overshoot, so nothing for the clamp to catch.
    #[test]
    fn ramps_down_ahead_of_a_peak() {
        let mut limiter = Limiter::new(RATE, 1, true, DEFAULT_LOOKAHEAD_SECONDS);
        let latency = limiter.latency();
        let mut data = vec![0.1f32; 400];
        data[200] = 2.0;
        limiter.process(&mut data);
        let ceiling = 10f32.powf(CEILING_DB / 20.0);
        let out = 200 + latency;
        assert!((data[out] - ceiling).abs() < 1e-4, "peak came out at {}", data[out]);
        // The ramp starts a window ahead of it, and is under way halfway.
        assert!((data[out - latency - 1] - 0.1).abs() < 1e-6);
        assert!(data[out - latency / 2] < 0.1);
        // And recovers after it.
        assert!(data[out + 1] < 0.1 && data[399] > data[out + 1]);
    }

    /// A longer look-ahead after a change: more delay, and still no overs.
    #[test]
    fn changes_lookahead_without_overs() {
        let mut limiter = Limiter::new(RATE, 2, true, DEFAULT_LOOKAHEAD_SECONDS);
        let mut data = material();
        let (first, second) = data.split_at_mut(2 * 20_000);
        limiter.process(first);
        limiter.set_lookahead(MAX_LOOKAHEAD_SECONDS);
        assert_eq!(limiter.latency(), 239);
        limiter.process(second);
        let ceiling = 10f32.powf(CEILING_DB / 20.0);
        assert!(data.iter().all(|s| s.abs() <= ceiling));
    }

    #[test]
    fn switched_off_passes_overs_through() {
        let mut limiter = Limiter::with_window(RATE, 1, 1, false);
        let mut data = vec![2.0f32; 8];
        limiter.process(&mut data);
        assert!(data.iter().all(|&s| s == 2.0));
    }
}
