//! One key's tine: struck by its hammer, ringing in a few modes, seen by its
//! pickup. Everything here runs at the oversampled rate.
//!
//! - **Modes**: complex one-pole resonators `z ← p·z + g·force`, the tine's
//!   displacement their imaginary parts' sum. `p = r·e^{jω}`: changing `r`
//!   (the damper falling) changes the decay without a click.
//! - **Hammer**: a Gaussian force pulse lasting the contact time T (σ = T/5).
//!   Its spectrum, `exp(−2(πfσ)²)`, falls off above ~1/T without nulls, so a
//!   short, hard contact excites the bell modes, a soft one barely does, and
//!   brightness rises smoothly with velocity (a half-sine's nulls would make a
//!   mode vanish at some velocity).
//! - **Pickup**: the magnetic flux through the coil as a function of the tine
//!   tip's offset `y` from the pickup's axis, `Φ(y) = 1 / (1 + y²)` (offset in
//!   units of the pickup's width), and the voltage its change, `dΦ/dt`. Centred
//!   (`y0` = 0), Φ is even and the fundamental cancels into its octave; voiced
//!   off-centre the fundamental appears, and a large swing reaches the curve's
//!   bend: the bark.

use std::f32::consts::TAU;

/// The tine's modes, as (frequency ratio, displacement weight, decay-time
/// factor). The fundamental is a pair: the tine and the tonebar coupled to it,
/// a fraction of a cent apart (their slow beat, and a decay in two stages);
/// above it a clamped bar's inharmonic modes, the bell.
/// The bell is a short ping (T60 about a third of a second at middle C), soft
/// unless the key is hit hard: rung long or loud, its inharmonic partials —
/// and their sidebands from the pickup — sound metallic and out of tune.
pub(crate) const MODES: [(f32, f32, f32); 4] = [(1.0, 0.85, 0.9), (1.0, 0.15, 2.0), (6.267, 0.4, 0.3), (17.547, 0.15, 0.25)];
/// Index of the tonebar's mode in [`MODES`], whose ratio gets the beat.
const TONEBAR: usize = 1;
/// The first bell mode in [`MODES`].
pub(crate) const BELL: usize = 2;
/// The pulse's σ as a fraction of its length; it spans ±2.5σ.
const PULSE_SIGMA: f32 = 0.2;
/// The pulse's samples sum to its length × this: σ·√(2π)·erf(2.5/√2).
const PULSE_AREA: f32 = PULSE_SIGMA * 2.506_628 * 0.987_581;
/// Φ'(y) at its steepest (y = 1/√3): normalises the pickup's output.
const MAX_SLOPE: f32 = 0.649_519;
/// A voice stops when its modes' summed amplitude falls this far below the
/// strike's (−90 dB).
const SILENCE: f32 = 3.2e-5;

/// What a voice needs from the instrument's settings at a strike.
pub struct Strike {
    pub f0: f32,
    /// Peak tine displacement at full velocity, in pickup widths.
    pub swing: f32,
    /// Displacement gain of this velocity (≤ 1).
    pub velocity_gain: f32,
    /// Contact time, seconds.
    pub contact: f32,
    /// Bell modes' weight (1 = as the tine has them).
    pub bell: f32,
    /// Bell modes' decay time factor (1 = as the tine has them).
    pub bell_decay: f32,
    /// Decay time (T60) of the fundamental, seconds.
    pub decay: f32,
    /// The pickup's offset for this key, pickup widths.
    pub voicing_offset: f32,
    /// The tonebar's detune against the tine, as a ratio.
    pub beat: f32,
    /// Pan gains.
    pub left: f32,
    pub right: f32,
}

/// What a voice reads from the instrument each block.
pub struct Live {
    pub rate: f32,
    /// Pitch bend and tune as a frequency ratio.
    pub pitch: f32,
    /// Decay time with the damper on, seconds.
    pub release: f32,
    /// The pickup's offset from the tine, pickup widths (before the key's own).
    pub voicing: f32,
}

#[derive(Clone, Copy, Default)]
struct Mode {
    ratio: f32,
    /// T60 ringing freely, seconds.
    decay: f32,
    /// Force to displacement.
    gain: f32,
    re: f32,
    im: f32,
}

#[derive(Clone, Copy, Default)]
pub struct Voice {
    pub active: bool,
    /// The key is down.
    pub held: bool,
    /// The key is up but the sustain pedal holds it.
    pub sustained: bool,
    damped: bool,
    f0: f32,
    modes: [Mode; MODES.len()],
    /// The hammer's pulse: samples done, its length (0 = none).
    pulse_at: u32,
    pulse_len: u32,
    /// The pickup: Φ at the last sample, the offset now (ramped), this key's own.
    last_flux: f32,
    offset: f32,
    key_offset: f32,
    /// Output scale (normalises pitch and swing away) and the strike's amplitude.
    scale: f32,
    reference: f32,
    left: f32,
    right: f32,
}

#[inline]
pub(crate) fn flux(y: f32) -> f32 {
    1.0 / (1.0 + y * y)
}

impl Voice {
    /// The hammer hits the tine (moving or not) at `rate` (oversampled).
    pub fn strike(&mut self, s: &Strike, live: &Live) {
        if !self.active {
            self.modes = [Mode::default(); MODES.len()];
            self.offset = live.voicing + s.voicing_offset;
            self.last_flux = flux(self.offset);
        }
        self.active = true;
        self.held = true;
        self.sustained = false;
        self.damped = false;
        self.f0 = s.f0;
        self.key_offset = s.voicing_offset;
        let pulse_len = (s.contact * live.rate).round().max(2.0);
        let amplitude = s.swing * s.velocity_gain;
        // That much force × gain = the mode's displacement at low frequencies.
        let pulse_area = pulse_len * PULSE_AREA;
        let nyquist = 0.45 * live.rate;
        for (i, (mode, &(ratio, weight, decay))) in self.modes.iter_mut().zip(&MODES).enumerate() {
            mode.ratio = if i == TONEBAR { ratio * s.beat } else { ratio };
            let weight = if i >= BELL { weight * s.bell } else { weight };
            // A struck mode's displacement goes as 1/ω: the higher ones move
            // less (and the pickup's d/dt gives it back).
            let audible = s.f0 * mode.ratio * live.pitch < nyquist;
            mode.gain = if audible { amplitude * weight / mode.ratio / pulse_area } else { 0.0 };
            // Higher modes ring shorter.
            let decay = if i >= BELL { decay * s.bell_decay } else { decay };
            mode.decay = s.decay * decay / mode.ratio.powf(0.9);
        }
        self.pulse_at = 0;
        self.pulse_len = pulse_len as u32;
        // dΦ/dt of a swing a at f0 peaks at a·2π·f0·MAX_SLOPE.
        self.scale = live.rate / (TAU * s.f0 * s.swing.max(1e-3) * MAX_SLOPE);
        self.reference = amplitude.max(1e-6);
        self.left = s.left;
        self.right = s.right;
    }

    /// The key went up (with the pedal up): the damper falls.
    pub fn damp(&mut self) {
        self.held = false;
        self.sustained = false;
        self.damped = true;
    }

    /// Stops it at once.
    pub fn silence(&mut self) {
        self.active = false;
    }

    /// How far the tine swings now, pickup widths (its modes' amplitudes summed).
    pub fn swing(&self) -> f32 {
        if !self.active {
            return 0.0;
        }
        self.modes.iter().map(|m| m.re.hypot(m.im)).sum()
    }

    /// The tine's rest position against the pickup's axis, pickup widths.
    pub fn offset(&self) -> f32 {
        self.offset
    }

    /// The damper has fallen (the key is up, the pedal too).
    pub fn is_damped(&self) -> bool {
        self.damped
    }

    /// Adds `left.len()` samples of the voice to `left` and `right`.
    pub fn render(&mut self, left: &mut [f32], right: &mut [f32], live: &Live) {
        // Each mode's pole for this block.
        let mut poles = [(0.0f32, 0.0f32); MODES.len()];
        for (pole, mode) in poles.iter_mut().zip(&self.modes) {
            let decay = if self.damped { mode.decay.min(live.release * mode.ratio.powf(-0.3)) } else { mode.decay };
            let r = (-6.907_755 / (decay.max(1e-3) * live.rate)).exp();
            let w = TAU * self.f0 * mode.ratio * live.pitch / live.rate;
            *pole = (r * w.cos(), r * w.sin());
        }
        let target = live.voicing + self.key_offset;
        let step = (target - self.offset) / left.len() as f32;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let force = if self.pulse_at < self.pulse_len {
                let len = self.pulse_len as f32;
                let t = (self.pulse_at as f32 + 0.5 - 0.5 * len) / (PULSE_SIGMA * len);
                self.pulse_at += 1;
                (-0.5 * t * t).exp()
            } else {
                0.0
            };
            let mut displacement = 0.0;
            for (mode, &(pr, pi)) in self.modes.iter_mut().zip(&poles) {
                let re = pr * mode.re - pi * mode.im + mode.gain * force;
                let im = pr * mode.im + pi * mode.re;
                mode.re = re;
                mode.im = im;
                displacement += im;
            }
            self.offset += step;
            let phi = flux(self.offset + displacement);
            let out = (phi - self.last_flux) * self.scale;
            self.last_flux = phi;
            *l += out * self.left;
            *r += out * self.right;
        }
        if self.pulse_at >= self.pulse_len {
            let amplitude: f32 = self.modes.iter().map(|m| m.re.abs() + m.im.abs()).sum();
            if amplitude < SILENCE * self.reference {
                self.active = false;
            }
        }
    }
}

/// The hammer's contact time (seconds) for `f0`, `velocity` (0..=1) and a
/// hardness factor (1 = as built): softer and longer in the bass, and shorter
/// the harder the key is hit.
pub fn contact_time(f0: f32, velocity: f32, hardness: f32) -> f32 {
    let base = 0.0007 * (262.0 / f0).sqrt();
    let velocity = (2.0f32).powf((0.5 - velocity) * 2.4);
    (base * velocity / hardness).clamp(0.000_1, 0.005)
}

/// How much of a mode at `f` a contact of `contact` seconds excites (1 at
/// DC): the pulse's spectrum.
pub(crate) fn hammer_response(f: f32, contact: f32) -> f32 {
    let sigma = PULSE_SIGMA * contact;
    (-2.0 * (std::f32::consts::PI * f * sigma).powi(2)).exp()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strike(key: u8, velocity: f32, voicing: f32) -> (Voice, Live) {
        let live = Live { rate: 96000.0, pitch: 1.0, release: 0.1, voicing };
        let f0 = live_keys_dsp::convert::note_to_hz(key as f32);
        let s = Strike {
            f0,
            swing: 0.3,
            velocity_gain: velocity,
            contact: contact_time(f0, velocity, 1.0),
            bell: 0.0,
            bell_decay: 1.0,
            decay: 4.0,
            voicing_offset: 0.0,
            beat: 1.0,
            left: 1.0,
            right: 1.0,
        };
        let mut voice = Voice::default();
        voice.strike(&s, &live);
        (voice, live)
    }

    /// The amplitude of `harmonic`·f0 in `signal` (a sine/cosine projection).
    fn harmonic(signal: &[f32], f0: f32, rate: f32, harmonic: f32) -> f32 {
        let w = TAU * f0 * harmonic / rate;
        let (s, c) = signal.iter().enumerate().fold((0.0, 0.0), |(s, c), (n, x)| (s + x * (w * n as f32).sin(), c + x * (w * n as f32).cos()));
        2.0 * (s * s + c * c).sqrt() / signal.len() as f32
    }

    fn render(voice: &mut Voice, live: &Live, samples: usize) -> Vec<f32> {
        let (mut l, mut r) = (vec![0.0; samples], vec![0.0; samples]);
        for (l, r) in l.chunks_mut(128).zip(r.chunks_mut(128)) {
            voice.render(l, r, live);
        }
        l
    }

    #[test]
    fn centred_pickup_gives_the_octave_and_voicing_brings_the_fundamental() {
        // A4 = 440 Hz: 0.1 s is a whole number of periods (and of half periods).
        let (mut voice, live) = strike(69, 0.5, 0.0);
        let centred = render(&mut voice, &live, 9600 * 2);
        let tail = &centred[9600..];
        assert!(harmonic(tail, 440.0, live.rate, 2.0) > 20.0 * harmonic(tail, 440.0, live.rate, 1.0));

        let (mut voice, live) = strike(69, 0.5, 0.5);
        let voiced = render(&mut voice, &live, 9600 * 2);
        let tail = &voiced[9600..];
        assert!(harmonic(tail, 440.0, live.rate, 1.0) > 4.0 * harmonic(tail, 440.0, live.rate, 2.0));
        // Normalised: the fundamental is near the strike's level (0.5 × its decay so far).
        let level = harmonic(tail, 440.0, live.rate, 1.0);
        assert!((0.2..0.6).contains(&level), "{level}");
    }

    #[test]
    fn harder_strikes_excite_the_bell() {
        let f0 = 262.0;
        let bell = f0 * MODES[BELL].0;
        let soft = hammer_response(bell, contact_time(f0, 0.2, 1.0));
        let hard = hammer_response(bell, contact_time(f0, 1.0, 1.0));
        assert!(hard > 0.3 && soft < hard / 5.0, "soft {soft}, hard {hard}");
        // The fundamental is barely touched either way.
        assert!(hammer_response(f0, contact_time(f0, 0.2, 1.0)) > 0.9);
    }

    #[test]
    fn a_damped_voice_falls_silent_and_stops() {
        let (mut voice, live) = strike(60, 1.0, 0.5);
        render(&mut voice, &live, 9600);
        voice.damp();
        // 0.1 s release: −90 dB well within a second.
        render(&mut voice, &live, 96000);
        assert!(!voice.active);
    }
}
