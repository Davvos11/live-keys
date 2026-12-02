//! What a GUI draws of the piano, from the same formulas the model plays by:
//! the hammer's excitation, a note's envelope, decay and detune per key, the
//! pickup's flux and output, the preamp's curve, the tone shelves and the
//! stereo spread. Every function takes the controls' values (by index into
//! [`CONTROLS`]); none allocate except where they return a curve.

use crate::voice::{self, MODES};
use crate::{AGE, BASS, BELL, CONTROLS, DECAY, HARDNESS, RELEASE, Settings, TREBLE, WIDTH, decay_time, key_character, preamp};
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

/// The frequencies of `key`'s tine modes (fundamental, then the bell's two).
pub fn partials(key: u8) -> [f32; 3] {
    let f0 = note_to_hz(key as f32);
    [f0 * MODES[0].0, f0 * MODES[voice::BELL].0, f0 * MODES[voice::BELL + 1].0]
}

/// The hammer's contact time at `key` and `velocity` (0..=1), seconds.
pub fn contact_time(values: &Values, key: u8, velocity: f32) -> f32 {
    voice::contact_time(note_to_hz(key as f32), velocity, values[HARDNESS] / 100.0)
}

/// How much a strike of `key` at `velocity` excites a mode at `f` Hz (1 at DC).
pub fn excitation(values: &Values, key: u8, velocity: f32, f: f32) -> f32 {
    voice::hammer_response(f, contact_time(values, key, velocity))
}

/// The heard level (relative to the fundamental's) of each of `key`'s
/// partials ([`partials`]) at `velocity`: the bell's weight, scaled by Bell,
/// times how much the strike excites it.
pub fn partial_levels(values: &Values, key: u8, velocity: f32) -> [f32; 3] {
    let bell = values[BELL] / 100.0;
    let fundamental = MODES[0].1 + MODES[1].1;
    let freqs = partials(key);
    let level = |i: usize, mode: usize| MODES[mode].1 * excitation(values, key, velocity, freqs[i]) / fundamental;
    [level(0, 0) + MODES[1].1 / fundamental * excitation(values, key, velocity, freqs[0]), bell * level(1, voice::BELL), bell * level(2, voice::BELL + 1)]
}

/// The fundamental's T60 at `key` (seconds), before the key's own character.
pub fn key_decay(values: &Values, key: u8) -> f32 {
    decay_time(key as f32) * values[DECAY] / 100.0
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
    let fundamental = MODES[0].1 + MODES[1].1;
    let tine = (mode(MODES[0].1, MODES[0].0, MODES[0].2) + mode(MODES[1].1, MODES[1].0, MODES[1].2)) / fundamental;
    let [_, bell, _] = partial_levels(values, key, velocity);
    let bell_mode = MODES[voice::BELL];
    let bell = bell * mode(1.0, bell_mode.0, bell_mode.2);
    (tine, bell)
}

/// The pickup's flux through its coil with the tine `y` pickup widths off its
/// axis (1 on the axis).
pub fn flux(y: f32) -> f32 {
    voice::flux(y)
}

/// The tine's rest position against the pickup's axis (Voicing), and its
/// swing either side at full velocity (Bark), pickup widths.
pub fn pickup(values: &Values) -> (f32, f32) {
    let settings = Settings::new(values);
    (settings.voicing, settings.swing)
}

/// One period of the pickup's output (`points` samples, peak 1) for a tine
/// swinging `swing` pickup widths either side of `offset`.
pub fn pickup_output(offset: f32, swing: f32, points: usize) -> Vec<f32> {
    let phi = |n: usize| flux(offset + swing * (TAU * n as f32 / points as f32).sin());
    let out: Vec<f32> = (0..points).map(|n| phi(n + 1) - phi(n)).collect();
    let peak = out.iter().fold(1e-9f32, |m, x| m.max(x.abs()));
    out.into_iter().map(|x| x / peak).collect()
}

/// The preamp's output for input `x` (the mix into its saturation).
pub fn drive_curve(values: &Values, x: f32) -> f32 {
    preamp(x, Settings::new(values).drive)
}

/// The tone shelves' gain at `f` Hz, dB.
pub fn tone(values: &Values, f: f32) -> f32 {
    shelf_db(f, crate::BASS_HZ, values[BASS], false) + shelf_db(f, crate::TREBLE_HZ, values[TREBLE], true)
}

/// A key's pan, −1 (left) to 1 (right).
pub fn pan(values: &Values, key: u8) -> f32 {
    crate::pan(key, values[WIDTH] / 100.0)
}

/// A second-order shelf's gain at `f` (its analog prototype, Q = 1/√2).
fn shelf_db(f: f32, corner: f32, gain_db: f32, high: bool) -> f32 {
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

    #[test]
    fn shelves_reach_their_gain_and_leave_the_rest() {
        let mut v = values(&[]);
        v[BASS] = 6.0;
        v[TREBLE] = -6.0;
        assert!((tone(&v, 30.0) - 6.0).abs() < 0.3, "{}", tone(&v, 30.0));
        assert!((tone(&v, 15000.0) + 6.0).abs() < 0.3, "{}", tone(&v, 15000.0));
        assert!(tone(&v, 600.0).abs() < 1.0, "{}", tone(&v, 600.0));
    }
}
