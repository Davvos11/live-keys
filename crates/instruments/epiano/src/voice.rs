//! One key's tine: struck by its hammer, ringing in a few modes, seen by its
//! pickup. Everything here runs at the oversampled rate.
//!
//! - **Modes**: complex one-pole resonators `z ← p·z + g·force`, the tine's
//!   displacement their imaginary parts' sum. `p = r·e^{jω}`: changing `r`
//!   (the damper falling) changes the decay without a click.
//! - **Damper**: a felt that rests on the tine (0: lifted, 1: resting). Its
//!   decay is the free one's and Release's blended geometrically by how hard it
//!   rests, so half-pedal (dampers brushing the tines) gives a tail between the
//!   two; it seats over a few milliseconds, slower when the key comes up
//!   slowly (release velocity), which also lengthens the release a little.
//! - **Hammer**: Gaussian force pulses (σ = T/5); a pulse's spectrum,
//!   `exp(−2(πfσ)²)`, falls off above ~1/T without nulls (a half-sine's nulls
//!   would make a mode vanish at some velocity). The neoprene tip stays on the
//!   tine for milliseconds (6.4 ms measured on average, Münster & Pfeifle,
//!   ISMA 2014), until the tine throws it off about half a swing later: that
//!   long push sets the tine going ([`contact_time`]), softly. The bell — the
//!   tonebar's glockenspiel transient — rings from the impact's sharp edge
//!   ([`impact_time`]): a short, hard impact excites it, a soft one barely
//!   does, so brightness rises smoothly with velocity.
//! - **Pickup**: the magnetic flux through the coil as a function of the tine
//!   tip's offset `y` from the pickup's axis, `Φ(y) = 1 / (1 + y²)` (offset in
//!   units of the pickup's width), and the voltage its change, `dΦ/dt`. Centred
//!   (`y0` = 0), Φ is even and the fundamental cancels into its octave; voiced
//!   off-centre the fundamental appears, and a large swing reaches the curve's
//!   bend: the bark. The tine swings in two directions (Pfeifle, DAFx 2017):
//!   mostly across the pickup (`y`, the hammer's direction), a little along its
//!   ridge (`x`, where the field changes far more slowly), the two slightly
//!   apart in pitch, so the tone moves gently as they drift in and out of
//!   phase. And its tip swings on an arc, drawing back from the pickup by
//!   `d²/2L` at either extreme: the gap `z` widens twice a cycle, a little
//!   more even harmonic the further it swings.
//!   `Φ(y, x, z) = 1 / (z² + y² + (x/RIDGE)²)`.
//!
//! The reed ([`Model::Reed`], a Wurlitzer 200A) uses the same modes, hammer
//! and damper with its own table and pickup:
//! - **Reed**: a clamped steel strip tuned by a solder blob at its tip; it
//!   moves nearly as a pure sine (Pfeifle, DAFx 2017: higher modes small even
//!   played hard), its first two overtones at ×6.3–7.5 and ×17.5–22 (higher
//!   in the bass, where the blob is heavier), short.
//! - **Pickup**: the reed swings through a slot in a comb charged to 147 V;
//!   the capacitance between them is greatest with the reed in the slot and
//!   falls off either side — the overlap of the reed's face with the comb's
//!   fingers, its edges smoothed by the fringe field, [`capacitance`]. The
//!   reed rests just outside the slot ([`Strike::side`]: below in the bass,
//!   above in the treble), on the curve's slope: a small swing gives the
//!   fundamental and a little 2nd harmonic; a big one passes right through
//!   the slot and out the other side, folding back — 3rd and 4th harmonics,
//!   a weaker fundamental: the bark. The signal is the comb's current,
//!   `V·dC/dt`, into the preamp's input resistance across the cable's and
//!   the reeds' capacitance: above that RC's corner the voltage follows `C`
//!   itself, below it `dC/dt` — `C` through a first-order high-pass
//!   ([`Strike::high_pass`]; the bass's fundamental attenuated).

use std::f32::consts::TAU;

/// The tine's modes, as (frequency ratio, displacement weight, decay-time
/// factor). The fundamental is a pair: the tine and the tonebar coupled to it,
/// a fraction of a cent apart (their slow beat, and a decay in two stages: the
/// tonebar lengthens the sustain, Münster & Pfeifle, ISMA 2014; its share of
/// the pair is [`Strike::sustain`], the weights here its default);
/// above it a clamped bar's inharmonic modes, the bell.
/// The bell is a short ping (T60 about a third of a second at middle C), soft
/// unless the key is hit hard: rung long or loud, its inharmonic partials —
/// and their sidebands from the pickup — sound metallic and out of tune.
pub(crate) const MODES: [(f32, f32, f32); 4] = [(1.0, 0.75, 0.75), (1.0, 0.25, 1.9), (6.267, 0.4, 0.3), (17.547, 0.15, 0.25)];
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
/// How much more slowly the field changes along the pickup's ridge than
/// across it.
const RIDGE: f32 = 2.5;
/// The arc's pull-back, `1/2L` for a tine L pickup widths long (bass tines
/// some six inches against a few tenths).
const ARC: f32 = 0.02;
/// A voice stops when its modes' summed amplitude falls this far below the
/// strike's (−90 dB).
const SILENCE: f32 = 3.2e-5;

/// Which instrument a voice is.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Model {
    #[default]
    Tine,
    Reed,
}

/// The reed's modes for `f0` (as [`MODES`]: no tonebar — its weight is
/// [`Strike::sustain`], 0 for a reed). The overtones' ratios rise with the
/// solder blob's mass, heaviest in the bass (6.27/17.5 bare, ~7.5/22 loaded).
pub(crate) fn reed_modes(f0: f32) -> [(f32, f32, f32); 4] {
    let load = ((1047.0 / f0).log2() / 4.0).clamp(0.0, 1.0);
    [(1.0, 1.0, 1.0), (1.0, 0.0, 1.0), (6.27 + 1.23 * load, 0.25, 0.3), (17.5 + 4.5 * load, 0.08, 0.25)]
}

/// The reed pickup's capacitance against the reed's offset `y` from the
/// slot's middle, in half the comb's thickness (1 at the slot's middle).
#[inline]
pub(crate) fn capacitance(y: f32) -> f32 {
    ((y + 1.0) * FRINGE).tanh() * CAPACITANCE_SCALE - ((y - 1.0) * FRINGE).tanh() * CAPACITANCE_SCALE
}

/// 1 / the fringe field's width, 0.35 half-thicknesses: the comb's edges'
/// sharpness sets how far up the bark's harmonics reach. At 0.6 the bass's
/// chords had 10–35 dB less above 2 kHz than a sampled 200A's; at 0.35 they
/// match it within a few dB.
const FRINGE: f32 = 1.0 / 0.35;
/// 1 / (2·tanh(1/0.35)): the capacitance 1 in the slot.
const CAPACITANCE_SCALE: f32 = 0.503_309;
/// [`capacitance`]'s steepest slope (at about ±1): normalises the reed's output.
const REED_MAX_SLOPE: f32 = 1.437_964;
/// The swing past which a reed's output stops growing (it passes through
/// the slot and folds back): normalised only up to it, or the bass's big
/// swings would come out quieter than the middle's.
const REED_FOLD: f32 = 1.5;

/// What a voice needs from the instrument's settings at a strike.
pub struct Strike {
    pub model: Model,
    /// The modes: (frequency ratio, displacement weight, decay-time factor),
    /// as [`MODES`] or [`reed_modes`].
    pub modes: [(f32, f32, f32); 4],
    /// Which side of the pickup the key rests on (1 or −1): the reed's, below
    /// the comb in the bass, above it in the treble.
    pub side: f32,
    /// The reed pickup's high-pass corner, Hz.
    pub high_pass: f32,
    pub f0: f32,
    /// This key's peak tine displacement at full velocity, in pickup widths.
    pub swing: f32,
    /// Displacement gain of this velocity (≤ 1).
    pub velocity_gain: f32,
    /// Output gain (Lift: ≥ 1 for soft notes; the swing, so the tone, unchanged).
    pub level: f32,
    /// The hammer's contact time, seconds: how long it pushes the tine.
    pub contact: f32,
    /// The impact's edge, seconds: what rings the bell.
    pub impact: f32,
    /// Bell modes' weight (1 = as the tine has them).
    pub bell: f32,
    /// The first bell mode's decay time (T60), seconds; the others in
    /// proportion.
    pub bell_decay: f32,
    /// The tonebar's share of the fundamental (0..=0.5): the long second stage.
    pub sustain: f32,
    /// Decay time (T60) of the fundamental, seconds.
    pub decay: f32,
    /// The pickup's offset for this key, pickup widths.
    pub voicing_offset: f32,
    /// The tonebar's detune against the tine, as a ratio.
    pub beat: f32,
    /// The sideways swing against the main one, and its detune (a ratio).
    pub sideways: f32,
    pub sideways_detune: f32,
    /// Pan gains.
    pub left: f32,
    pub right: f32,
}

/// What a voice reads from the instrument each block.
pub struct Live {
    pub rate: f32,
    /// Pitch bend as a frequency ratio.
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
    /// Force to displacement, real and imaginary (a re-strike's push turned
    /// to the motion's phase, [`Mode::align`]).
    gain: f32,
    gain_im: f32,
    re: f32,
    im: f32,
}

impl Mode {
    /// Re-strikes a mode already moving: its push, `new` from rest, turned to
    /// the motion's phase and scaled so the two swings add as power. A hammer
    /// pulse added at whatever phase could cancel a loud ringing tine (a soft
    /// re-strike on a v110 C2 took it down 15 dB); played as a sampler stacks
    /// voices — on average a power sum — a soft re-strike leaves a loud note
    /// ringing and adds a little. `w` is the mode's angle per sample, `centre`
    /// the pulse's centre (samples from now): a pulse from rest ends at phase
    /// ω·(N − centre), the motion at arg z + ω·N.
    fn align(&mut self, new: f32, w: f32, centre: f32) {
        let old = self.re.hypot(self.im);
        self.gain_im = 0.0;
        if old < 1e-9 || new <= 0.0 {
            return;
        }
        let k = ((old * old + new * new).sqrt() - old) / new;
        let (sin, cos) = (self.im.atan2(self.re) + w * centre).sin_cos();
        let gain = self.gain * k;
        self.gain = gain * cos;
        self.gain_im = gain * sin;
    }
}

#[derive(Clone, Copy, Default)]
pub struct Voice {
    pub active: bool,
    model: Model,
    side: f32,
    /// The reed pickup's high-pass: its coefficient and last output.
    high_pass: f32,
    high_passed: f32,
    /// The key is down.
    pub held: bool,
    /// The damper on the tine (0: lifted, 1: resting on it), where it is
    /// going, and how fast (per second).
    damper: f32,
    damper_target: f32,
    damper_speed: f32,
    /// Release's factor, from how fast the key came up.
    release_scale: f32,
    /// The full-velocity swing and the output gain (Lift) of the strike.
    full_swing: f32,
    level: f32,
    f0: f32,
    modes: [Mode; MODES.len()],
    /// The fundamental's swing along the pickup's ridge.
    sideways: Mode,
    /// The hammer's pulses: samples done, and the contact's and the impact's
    /// lengths (0 = none).
    pulse_at: u32,
    pulse_len: u32,
    impact_len: u32,
    /// The pickup: Φ (or the reed's capacitance) at the last sample, the
    /// offset now (ramped), this key's own.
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

/// The flux with the tip `y` across the pickup's axis and `x` along its
/// ridge, having swung `y_swing`, `x` from rest (the arc's pull-back).
#[inline]
fn flux_2d(y: f32, x: f32, y_swing: f32) -> f32 {
    let z = 1.0 + ARC * (y_swing * y_swing + x * x);
    let x = x / RIDGE;
    1.0 / (z * z + y * y + x * x)
}

impl Voice {
    /// The hammer hits the tine (moving or not) at `rate` (oversampled).
    pub fn strike(&mut self, s: &Strike, live: &Live) {
        if !self.active || self.model != s.model {
            self.modes = [Mode::default(); MODES.len()];
            self.sideways = Mode::default();
            self.model = s.model;
            self.side = s.side;
            self.offset = s.side * live.voicing + s.voicing_offset;
            self.last_flux = self.pickup(self.offset);
            self.high_passed = 0.0;
        }
        // The input's RC: a = RC / (RC + dt).
        self.high_pass = 1.0 / (1.0 + TAU * s.high_pass / live.rate);
        self.active = true;
        self.held = true;
        self.damper = 0.0;
        self.damper_target = 0.0;
        self.release_scale = 1.0;
        self.full_swing = s.swing.max(1e-3);
        // A re-strike's level (Lift, velocity's plain-level share) is blended
        // by power with the ringing one's, which it would otherwise jump.
        let old_power: f32 = self.modes[..BELL].iter().map(|m| m.re * m.re + m.im * m.im).sum();
        self.f0 = s.f0;
        self.key_offset = s.voicing_offset;
        let pulse_len = (s.contact * live.rate).round().max(2.0);
        let impact_len = (s.impact * live.rate).round().max(2.0);
        let amplitude = s.swing * s.velocity_gain;
        let new_power = amplitude * amplitude;
        self.level = ((self.level * self.level * old_power + s.level * s.level * new_power) / (old_power + new_power)).sqrt();
        let centre = 0.5 * (pulse_len - 1.0);
        let nyquist = 0.45 * live.rate;
        let bell_t60 = |i: usize| {
            let (ratio, _, factor) = s.modes[i];
            s.bell_decay * factor / s.modes[BELL].2 * (s.modes[BELL].0 / ratio).powf(0.9)
        };
        for (i, (mode, &(ratio, weight, decay))) in self.modes.iter_mut().zip(&s.modes).enumerate() {
            mode.ratio = if i == TONEBAR { ratio * s.beat } else { ratio };
            let weight = match i {
                0 => 1.0 - s.sustain,
                TONEBAR => s.sustain,
                _ => weight,
            };
            let f = s.f0 * mode.ratio * live.pitch;
            let audible = f < nyquist;
            // A pulse of force × gain samples displaces a mode by `amplitude`
            // at low frequencies; a struck mode's displacement goes as 1/ω,
            // the higher ones moving less (the pickup's d/dt gives it back).
            mode.gain = if !audible {
                0.0
            } else if i >= BELL {
                amplitude * weight * s.bell / mode.ratio / (impact_len * PULSE_AREA)
            } else {
                // The tine swings `amplitude` whatever the contact: its length
                // shapes the onset only.
                let response = hammer_response(f / live.pitch, s.contact).max(0.1);
                amplitude * weight / (pulse_len * PULSE_AREA * response)
            };
            mode.decay = if i >= BELL { bell_t60(i) } else { s.decay * decay / mode.ratio.powf(0.9) };
            mode.gain_im = 0.0;
            if i < BELL {
                mode.align(amplitude * weight, TAU * f / live.rate, centre);
            }
        }
        let main = self.modes[0];
        self.sideways.ratio = main.ratio * s.sideways_detune;
        self.sideways.decay = main.decay;
        let f = s.f0 * self.sideways.ratio * live.pitch;
        let response = hammer_response(f / live.pitch, s.contact).max(0.1);
        let new = amplitude * (1.0 - s.sustain) * s.sideways;
        self.sideways.gain = if f < nyquist { new / (pulse_len * PULSE_AREA * response) } else { 0.0 };
        self.sideways.align(new, TAU * f / live.rate, centre);
        self.pulse_at = 0;
        self.pulse_len = pulse_len as u32;
        self.impact_len = impact_len as u32;
        // dΦ/dt of a swing a at f0 peaks at a·2π·f0·MAX_SLOPE; the reed's C
        // swings by at most a·REED_MAX_SLOPE.
        self.scale = match s.model {
            Model::Tine => live.rate / (TAU * s.f0 * s.swing.max(1e-3) * MAX_SLOPE),
            Model::Reed => 1.0 / (s.swing.clamp(1e-3, REED_FOLD) * REED_MAX_SLOPE),
        };
        self.reference = (old_power + new_power).sqrt().max(1e-6);
        self.left = s.left * self.level;
        self.right = s.right * self.level;
    }

    /// The key went up `speed` fast (0..=1, 0.5 as usual), its damper going
    /// to `damper` (0 with the pedal down, 1 with it up).
    pub fn release(&mut self, damper: f32, speed: f32) {
        self.held = false;
        // A key let up fast drops its damper hard: ×0.66 the release, seated
        // in 4 ms; let up slowly, ×1.5 and 40 ms, the note fading out.
        self.release_scale = 2f32.powf((0.5 - speed) * 1.2);
        self.set_damper(damper, 0.04 * 0.1f32.powf(speed));
    }

    /// Moves the damper (a key up) to `damper` over `seconds`: the pedal.
    pub fn set_damper(&mut self, damper: f32, seconds: f32) {
        self.damper_target = damper;
        self.damper_speed = 1.0 / seconds.max(1e-4);
    }

    /// Φ, or the reed's capacitance, at offset `y` (at rest: no swing).
    fn pickup(&self, y: f32) -> f32 {
        match self.model {
            Model::Tine => flux(y),
            Model::Reed => capacitance(y),
        }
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

    /// Where the damper is going: 0 lifted (the key held, or the pedal
    /// down), 1 resting on the tine.
    pub fn damping(&self) -> f32 {
        self.damper_target
    }

    /// How hard the tine rings now, against a full-velocity strike's swing,
    /// with its output gain (for the damper's noise as it lands).
    pub fn ringing(&self) -> f32 {
        if !self.active {
            return 0.0;
        }
        (self.swing() / self.full_swing * self.level).min(2.0)
    }

    /// Adds `left.len()` samples of the voice to `left` and `right`.
    pub fn render(&mut self, left: &mut [f32], right: &mut [f32], live: &Live) {
        // The damper, once a block.
        let step = self.damper_speed * left.len() as f32 / live.rate;
        self.damper += (self.damper_target - self.damper).clamp(-step, step);
        let release = live.release * self.release_scale;
        let damper = self.damper;
        // Free, resting, or between (brushing): blended geometrically.
        let decay_of = |free: f32, damped: f32| if damper <= 0.0 { free } else { free.powf(1.0 - damper) * damped.min(free).powf(damper) };
        // Each mode's pole for this block.
        let mut poles = [(0.0f32, 0.0f32); MODES.len()];
        for (pole, mode) in poles.iter_mut().zip(&self.modes) {
            let decay = decay_of(mode.decay, release * mode.ratio.powf(-0.3));
            let r = (-6.907_755 / (decay.max(1e-3) * live.rate)).exp();
            let w = TAU * self.f0 * mode.ratio * live.pitch / live.rate;
            *pole = (r * w.cos(), r * w.sin());
        }
        let sideways_pole = {
            let mode = &self.sideways;
            let decay = decay_of(mode.decay, release);
            let r = (-6.907_755 / (decay.max(1e-3) * live.rate)).exp();
            let w = TAU * self.f0 * mode.ratio * live.pitch / live.rate;
            (r * w.cos(), r * w.sin())
        };
        let target = self.side * live.voicing + self.key_offset;
        let step = (target - self.offset) / left.len() as f32;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let pulse = |len: u32| {
                if self.pulse_at >= len {
                    return 0.0;
                }
                let len = len as f32;
                let t = (self.pulse_at as f32 + 0.5 - 0.5 * len) / (PULSE_SIGMA * len);
                (-0.5 * t * t).exp()
            };
            let (push, impact) = (pulse(self.pulse_len), pulse(self.impact_len));
            if self.pulse_at < self.pulse_len.max(self.impact_len) {
                self.pulse_at += 1;
            }
            let mut displacement = 0.0;
            for (i, (mode, &(pr, pi))) in self.modes.iter_mut().zip(&poles).enumerate() {
                let force = if i >= BELL { impact } else { push };
                let re = pr * mode.re - pi * mode.im + mode.gain * force;
                let im = pr * mode.im + pi * mode.re + mode.gain_im * force;
                mode.re = re;
                mode.im = im;
                displacement += im;
            }
            let side = &mut self.sideways;
            let (pr, pi) = sideways_pole;
            let re = pr * side.re - pi * side.im + side.gain * push;
            side.im = pr * side.im + pi * side.re + side.gain_im * push;
            side.re = re;
            self.offset += step;
            let out = match self.model {
                Model::Tine => {
                    let phi = flux_2d(self.offset + displacement, side.im, displacement);
                    let out = (phi - self.last_flux) * self.scale;
                    self.last_flux = phi;
                    out
                }
                Model::Reed => {
                    let c = capacitance(self.offset + displacement);
                    self.high_passed = self.high_pass * (self.high_passed + c - self.last_flux);
                    self.last_flux = c;
                    self.high_passed * self.scale
                }
            };
            *l += out * self.left;
            *r += out * self.right;
        }
        if self.pulse_at >= self.pulse_len.max(self.impact_len) {
            let amplitude: f32 = self.modes.iter().chain([&self.sideways]).map(|m| m.re.abs() + m.im.abs()).sum();
            if amplitude < SILENCE * self.reference {
                self.active = false;
            }
        }
    }
}

/// The hammer's contact time (seconds) for `f0`, `velocity` (0..=1) and a
/// hardness factor (1 = as built): how long its tip pushes the tine before the
/// tine throws it off, about half a swing — milliseconds in the bass, shorter
/// the harder the key is hit or the harder the tip.
pub fn contact_time(f0: f32, velocity: f32, hardness: f32) -> f32 {
    let half_swing = 0.5 / f0;
    let touch = (2.0f32).powf((0.5 - velocity) * 0.6);
    // Never shorter than the impact, but no longer than the tine allows (up
    // high a soft impact outlasts that: the bound wins; `clamp` would panic).
    (half_swing * touch / hardness.sqrt()).max(impact_time(f0, velocity, hardness)).min(0.65 / f0)
}

/// The impact's edge (seconds) for `f0`, `velocity` (0..=1) and a hardness
/// factor (1 = as built): the sharp start of the contact that rings the bell —
/// softer in the bass (where Rhodes fitted its softest tips), sharper the
/// harder the key is hit.
pub fn impact_time(f0: f32, velocity: f32, hardness: f32) -> f32 {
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
            model: Model::Tine,
            modes: MODES,
            side: 1.0,
            high_pass: 0.0,
            f0,
            swing: 0.3,
            velocity_gain: velocity,
            level: 1.0,
            contact: contact_time(f0, velocity, 1.0),
            impact: impact_time(f0, velocity, 1.0),
            bell: 0.0,
            bell_decay: 0.3,
            sustain: 0.25,
            decay: 4.0,
            voicing_offset: 0.0,
            beat: 1.0,
            sideways: 0.0,
            sideways_detune: 1.0,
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
    fn a_big_reed_swing_folds_back_into_the_bark() {
        // A reed resting just outside the slot: a small swing stays on the
        // curve's slope (mostly fundamental); a big one passes through the
        // slot and out the other side, its 3rd harmonic over its fundamental.
        let ratio = |swing: f32| {
            let f0 = 220.0;
            let live = Live { rate: 96000.0, pitch: 1.0, release: 0.1, voicing: 1.2 };
            let s = Strike {
                model: Model::Reed,
                modes: reed_modes(f0),
                side: 1.0,
                high_pass: 20.0,
                f0,
                swing,
                velocity_gain: 1.0,
                level: 1.0,
                contact: 0.85 / f0,
                impact: impact_time(f0, 0.5, 1.0),
                bell: 0.0,
                bell_decay: 0.1,
                sustain: 0.0,
                decay: 20.0,
                voicing_offset: 0.0,
                beat: 1.0,
                sideways: 0.0,
                sideways_detune: 1.0,
                left: 1.0,
                right: 1.0,
            };
            let mut voice = Voice::default();
            voice.strike(&s, &live);
            // 0.1 s on, 22 whole periods of 220 Hz.
            let out = render(&mut voice, &live, 9600 * 2);
            let tail = &out[9600..];
            harmonic(tail, f0, live.rate, 3.0) / harmonic(tail, f0, live.rate, 1.0)
        };
        let (small, big) = (ratio(0.2), ratio(3.0));
        assert!(small < 0.1 && big > 1.0, "small {small}, big {big}");
    }

    #[test]
    fn harder_strikes_excite_the_bell() {
        let f0 = 262.0;
        let bell = f0 * MODES[BELL].0;
        let soft = hammer_response(bell, impact_time(f0, 0.2, 1.0));
        let hard = hammer_response(bell, impact_time(f0, 1.0, 1.0));
        assert!(hard > 0.3 && soft < hard / 5.0, "soft {soft}, hard {hard}");
    }

    #[test]
    fn contact_times_stay_within_their_bounds_on_every_key() {
        for key in 0..128 {
            let f0 = live_keys_dsp::convert::note_to_hz(key as f32);
            for velocity in [0.0, 0.3, 0.7, 1.0] {
                for hardness in [0.5, 1.0, 2.0] {
                    let contact = contact_time(f0, velocity, hardness);
                    assert!(contact > 0.0 && contact <= 0.65 / f0 * 1.0001, "key {key}: {contact}");
                }
            }
        }
    }

    #[test]
    fn a_damped_voice_falls_silent_and_stops() {
        let (mut voice, live) = strike(60, 1.0, 0.5);
        render(&mut voice, &live, 9600);
        voice.release(1.0, 0.5);
        // 0.1 s release: −90 dB well within a second.
        render(&mut voice, &live, 96000);
        assert!(!voice.active);
    }

    #[test]
    fn half_pedal_rings_on_between_free_and_damped() {
        let after = |damper: f32| {
            let (mut voice, live) = strike(60, 1.0, 0.5);
            render(&mut voice, &live, 9600);
            voice.release(damper, 0.5);
            render(&mut voice, &live, 48000);
            voice.swing()
        };
        let (free, half, damped) = (after(0.0), after(0.5), after(1.0));
        // Half a second on: free barely down, damped long gone, half-pedal
        // ringing well below the one and well above the other.
        assert!(half < free / 4.0 && half > damped * 1000.0, "free {free}, half {half}, damped {damped}");
    }
}
