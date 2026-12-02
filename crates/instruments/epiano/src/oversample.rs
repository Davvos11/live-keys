//! 2× oversampling's way back down: a halfband FIR lowpass (Kaiser-windowed
//! sinc, linear phase) that takes two samples in and gives one out. Every
//! other tap of a halfband filter is zero, so only the others are computed.

use std::f64::consts::PI;

/// Taps of the filter: odd, and (TAPS − 1) / 2 odd too, so the outermost taps
/// aren't zeros. 63 with β = 8 (33 of them nonzero): 80 dB of stopband from
/// 0.29·rate — what would fold back below 20 kHz at 96 kHz in, 48 out — and flat
/// (±0.01 dB) to 0.21·rate (20 kHz).
const TAPS: usize = 63;
const BETA: f64 = 8.0;
const CENTRE: usize = TAPS / 2;

/// One channel's decimator.
pub struct Decimator {
    /// The nonzero taps other than the centre one: (offset from the start, coefficient).
    taps: Vec<(usize, f32)>,
    centre: f32,
    /// The last `TAPS − 1` input samples, then room for one block's input.
    history: Vec<f32>,
}

impl Decimator {
    /// For blocks of up to `max_output` output samples (2 × as many in).
    pub fn new(max_output: usize) -> Self {
        let mut h = [0.0f64; TAPS];
        for (n, h) in h.iter_mut().enumerate() {
            let k = n as f64 - CENTRE as f64;
            let sinc = if k == 0.0 { 0.5 } else { (PI * k / 2.0).sin() / (PI * k) };
            let window = bessel_i0(BETA * (1.0 - (k / CENTRE as f64).powi(2)).max(0.0).sqrt()) / bessel_i0(BETA);
            *h = sinc * window;
        }
        let sum: f64 = h.iter().sum();
        let taps = h
            .iter()
            .enumerate()
            .filter(|&(n, h)| n != CENTRE && h.abs() > 1e-12)
            .map(|(n, h)| (n, (h / sum) as f32))
            .collect();
        Self { taps, centre: (h[CENTRE] / sum) as f32, history: vec![0.0; TAPS - 1 + 2 * max_output] }
    }

    /// Filters `input` (twice `output`'s length) down into `output`.
    pub fn process(&mut self, input: &[f32], output: &mut [f32]) {
        debug_assert_eq!(input.len(), 2 * output.len());
        let keep = TAPS - 1;
        self.history[keep..keep + input.len()].copy_from_slice(input);
        // Input sample m is at `history[keep + m]`; output i is the filter at
        // m = 2i + 1: Σ h[n]·x[m − n].
        for (i, out) in output.iter_mut().enumerate() {
            let newest = keep + 2 * i + 1;
            let mut acc = self.centre * self.history[newest - CENTRE];
            for &(n, c) in &self.taps {
                acc += c * self.history[newest - n];
            }
            *out = acc;
        }
        self.history.copy_within(input.len()..input.len() + keep, 0);
    }
}

/// The zeroth-order modified Bessel function of the first kind (series).
fn bessel_i0(x: f64) -> f64 {
    let mut sum = 1.0;
    let mut term = 1.0;
    let half = x / 2.0;
    for k in 1..50 {
        term *= (half / k as f64).powi(2);
        sum += term;
        if term < 1e-12 * sum {
            break;
        }
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The gain of a sine at `freq` (fraction of the input rate) through the decimator.
    fn gain(freq: f64) -> f64 {
        let mut decimator = Decimator::new(512);
        let input: Vec<f32> = (0..1024).map(|n| (2.0 * PI * freq * n as f64).sin() as f32).collect();
        let mut output = vec![0.0; 512];
        decimator.process(&input, &mut output);
        // The RMS × √2 (sampled peaks miss a sine's true peak).
        let tail = &output[100..];
        (tail.iter().map(|&x| x as f64 * x as f64).sum::<f64>() / tail.len() as f64 * 2.0).sqrt()
    }

    #[test]
    fn passes_the_audio_band_and_stops_what_would_alias() {
        for freq in [0.01, 0.1, 0.2] {
            assert!((gain(freq) - 1.0).abs() < 0.01, "{freq}: {}", gain(freq));
        }
        for freq in [0.3, 0.35, 0.45] {
            assert!(gain(freq) < 1e-4, "{freq}: {}", gain(freq));
        }
    }
}
