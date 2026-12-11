//! What a GUI draws of the piano, from the same formulas the model plays by:
//! the hammer's excitation, a note's envelope, decay and detune per key, the
//! pickup's curve (the tine's flux, the reed's capacitance) and output, the
//! preamp's curve, the tone shelves and the stereo spread — each for the
//! model the Model control picks. Every function takes the controls' values
//! (by index into [`CONTROLS`]); none allocate except where they return a
//! curve.

use crate::voice::{self, Model};
use crate::{AGE, BELL, CONTROLS, DECAY, HARDNESS, REGISTER, RELEASE, SUSTAIN, Settings, WIDTH, amp, bell_decay, bell_weight, full_swing, hammer_times, key_character, modes};
use live_keys_dsp::convert::note_to_hz;
use std::f32::consts::TAU;

/// Controls' values by index, as the display functions take them.
pub type Values = [f32; CONTROLS.len()];

/// The values of `values` (as many as there are controls; missing ones take
/// their default).
pub fn values(values: &[f32]) -> Values {
    std::array::from_fn(|i| values.get(i).copied().unwrap_or(CONTROLS[i].default))
}

/// The key the displays show a note of when none was played: middle C.
pub const SHOWN_KEY: u8 = 60;

fn model(values: &Values) -> Model {
    Settings::new(values).model
}

/// The reed (a Wurlitzer) is playing, not the tine.
pub fn is_reed(values: &Values) -> bool {
    model(values) == Model::Reed
}

/// The frequencies of `key`'s modes (fundamental, then the bell's two — the
/// reed's overtones).
pub fn partials(values: &Values, key: u8) -> [f32; 3] {
    let f0 = note_to_hz(key as f32);
    let modes = modes(model(values), f0);
    [f0 * modes[0].0, f0 * modes[voice::BELL].0, f0 * modes[voice::BELL + 1].0]
}

/// The hammer's impact time (its sharp edge, which rings the bell) at `key`
/// and `velocity` (0..=1), seconds.
pub fn impact_time(values: &Values, key: u8, velocity: f32) -> f32 {
    hammer_times(model(values), note_to_hz(key as f32), velocity, values[HARDNESS] / 100.0).1
}

/// The hammer's contact time (how long it pushes the tine or reed) at `key`
/// and `velocity` (0..=1), seconds.
pub fn contact_time(values: &Values, key: u8, velocity: f32) -> f32 {
    hammer_times(model(values), note_to_hz(key as f32), velocity, values[HARDNESS] / 100.0).0
}

/// The bell's weight at `key` against middle C's (Register's tilt; Bell not
/// included).
pub fn key_bell_weight(values: &Values, key: u8) -> f32 {
    bell_weight(model(values), note_to_hz(key as f32), values[REGISTER] / 100.0)
}

/// How much the impact of a strike of `key` at `velocity` excites a mode at
/// `f` Hz (1 at DC).
pub fn excitation(values: &Values, key: u8, velocity: f32, f: f32) -> f32 {
    voice::hammer_response(f, impact_time(values, key, velocity))
}

/// The heard level (relative to the fundamental's) of each of `key`'s
/// partials ([`partials`]) at `velocity`: the bell's weight, scaled by Bell
/// and the key's register (Register), times how much the impact excites it.
pub fn partial_levels(values: &Values, key: u8, velocity: f32) -> [f32; 3] {
    let bell = values[BELL] / 100.0 * key_bell_weight(values, key);
    let modes = modes(model(values), note_to_hz(key as f32));
    let fundamental = modes[0].1 + modes[1].1;
    let freqs = partials(values, key);
    let level = |i: usize, mode: usize| modes[mode].1 * excitation(values, key, velocity, freqs[i]) / fundamental;
    [1.0, bell * level(1, voice::BELL), bell * level(2, voice::BELL + 1)]
}

/// The fundamental's T60 at `key` (seconds), before the key's own character.
pub fn key_decay(values: &Values, key: u8) -> f32 {
    crate::key_decay(model(values), key) * values[DECAY] / 100.0
}

/// A key's own detune from Age, cents.
pub fn key_detune(values: &Values, key: u8) -> f32 {
    key_character(key)[0] * 6.0 * values[AGE] / 100.0
}

/// A note of `key` held for `key_up` seconds: the fundamental's and the bell's
/// levels (amplitude relative to the fundamental at the strike) `t` seconds
/// after it was struck at `velocity`.
pub fn envelope(values: &Values, key: u8, velocity: f32, key_up: f32, t: f32) -> (f32, f32) {
    let decay = key_decay(values, key);
    let release = values[RELEASE];
    // A mode's amplitude at t: free decay to key-up, then the damper's.
    let mode = |weight: f32, ratio: f32, factor: f32| {
        let free = decay * factor / ratio.powf(0.9);
        let damped = free.min(release * ratio.powf(-0.3));
        let held = t.min(key_up);
        let after = (t - key_up).max(0.0);
        weight * (-6.907_755 * (held / free + after / damped)).exp()
    };
    // The tine and the tonebar's long second stage, shared out by Sustain
    // (a reed has no tonebar).
    let model = model(values);
    let f0 = note_to_hz(key as f32);
    let modes = modes(model, f0);
    let sustain = if model == Model::Reed { 0.0 } else { 0.5 * values[SUSTAIN] / 100.0 };
    let tine = mode(1.0 - sustain, modes[0].0, modes[0].2) + mode(sustain, modes[1].0, modes[1].2);
    let [_, bell, _] = partial_levels(values, key, velocity);
    let bell_t60 = bell_decay(model, f0);
    // `mode`'s factor that frees the first bell mode for that T60.
    let ratio = modes[voice::BELL].0;
    let bell = bell * mode(1.0, ratio, bell_t60 * ratio.powf(0.9) / decay);
    (tine, bell)
}

/// The pickup's curve at offset `y`, 1 at its peak: the flux through the
/// tine's coil with the tine `y` pickup widths off its axis, or the reed's
/// capacitance with the reed `y` of the comb's half-thickness off the slot's
/// middle.
pub fn pickup_curve(values: &Values, y: f32) -> f32 {
    match model(values) {
        Model::Tine => voice::flux(y),
        Model::Reed => voice::capacitance(y),
    }
}

/// How far either side of the pickup's axis its display reaches, in the
/// model's units.
pub fn pickup_span(values: &Values) -> f32 {
    match model(values) {
        Model::Tine => 2.5,
        Model::Reed => 4.0,
    }
}

/// `key`'s rest position against its pickup (Voicing; the reed's signed,
/// below the slot in the bass) and its swing either side at full velocity
/// (Bark; larger in the bass, as Register voices it), in the model's units.
pub fn pickup(values: &Values, key: u8) -> (f32, f32) {
    let settings = Settings::new(values);
    (rest(values, key, settings.voicing), full_swing(&settings, note_to_hz(key as f32)))
}

/// `key`'s rest for the voicing offset `voicing` (the instrument's live
/// [`crate::live::VOICING`], the sweep included), in the model's units.
pub fn rest(values: &Values, key: u8, voicing: f32) -> f32 {
    crate::rest(model(values), key, voicing)
}

/// The pickup's voicing (its offset from the tines, pickup widths) `t`
/// seconds into the sweep.
pub fn sweep(values: &Values, t: f32) -> f32 {
    let s = Settings::new(values);
    s.voicing + s.voicing_mod * (std::f32::consts::TAU * s.voicing_rate * t).sin()
}

/// One period of the pickup's output (`points` samples, peak 1) for a tine
/// or reed swinging `swing` either side of `offset`: the tine's coil gives
/// the flux's change; the reed's comb (above its input's corner) the
/// capacitance itself, less its mean.
pub fn pickup_output(values: &Values, offset: f32, swing: f32, points: usize) -> Vec<f32> {
    let at = |n: usize| pickup_curve(values, offset + swing * (TAU * n as f32 / points as f32).sin());
    let out: Vec<f32> = match model(values) {
        Model::Tine => (0..points).map(|n| at(n + 1) - at(n)).collect(),
        Model::Reed => {
            let c: Vec<f32> = (0..points).map(at).collect();
            let mean = c.iter().sum::<f32>() / points as f32;
            c.into_iter().map(|x| x - mean).collect()
        }
    };
    let peak = out.iter().fold(1e-9f32, |m, x| m.max(x.abs()));
    out.into_iter().map(|x| x / peak).collect()
}

/// The amp's settings.
pub fn amp_settings(values: &Values) -> amp::Settings {
    Settings::new(values).amp
}

/// The preamp's output for input `x` (the mix into its saturation).
pub fn drive_curve(values: &Values, x: f32) -> f32 {
    amp::curve(&amp_settings(values), x)
}

/// The tone stack's gain at `f` Hz (Bright included), dB.
pub fn tone(values: &Values, f: f32) -> f32 {
    amp::tone_db(&amp_settings(values), f)
}

/// The cabinet's gain at `f` Hz, dB.
pub fn cabinet(values: &Values, f: f32) -> f32 {
    amp::cabinet_db(&amp_settings(values), f)
}

/// Where the Mid band sits, Hz.
pub fn mid_hz(values: &Values) -> f32 {
    amp::mid_hz(&amp_settings(values))
}

/// A key's pan, −1 (left) to 1 (right).
pub fn pan(values: &Values, key: u8) -> f32 {
    crate::pan(key, values[WIDTH] / 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shelves_reach_their_gain_and_leave_the_rest() {
        let mut v = values(&[]);
        v[crate::BASS] = 6.0;
        v[crate::TREBLE] = -6.0;
        assert!((tone(&v, 30.0) - 6.0).abs() < 0.3, "{}", tone(&v, 30.0));
        assert!((tone(&v, 15000.0) + 6.0).abs() < 0.3, "{}", tone(&v, 15000.0));
        assert!(tone(&v, 600.0).abs() < 1.0, "{}", tone(&v, 600.0));
    }
}
