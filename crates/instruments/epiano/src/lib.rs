//! live-keys' modelled electric piano: a Rhodes-style tine piano or a
//! Wurlitzer-style reed piano ([`MODELS`]), physically modelled, nothing
//! sampled. See
//! `docs/design/own-plugins.md` §2 and `docs/architecture/instruments.md`.
//!
//! No host code: a front-end (live-keys' built-in one, a standalone plugin
//! later) makes an [`EPiano`] and drives it as an [`Engine`], with the
//! [`CONTROLS`] and shipped [`PRESETS`].
//!
//! The signal path: per key a [`voice`] (hammer → tine or reed modes → pickup), all at
//! twice the sample rate, summed (panned by key across the stereo width) into
//! the preamp's soft saturation; then down to the sample rate
//! ([`oversample`]), treble and bass shelves, and the Suitcase's tremolo or
//! auto-pan.

pub mod amp;
pub mod display;
pub mod effects;
mod noises;
mod oversample;
mod voice;

use live_keys_dsp::convert::{cents_to_ratio, db_to_gain, note_to_hz};
use live_keys_dsp::{Filter, FilterMode};
use live_keys_instrument::{Control, Engine, Monitor};
use noises::Noises;
use oversample::Decimator;
use std::f32::consts::{FRAC_PI_4, TAU};
use std::sync::Arc;
use voice::{Live, Model, Strike, Voice};

/// Stable name of this instrument (front-ends derive their ids from it).
pub const ID: &str = "epiano";
pub const NAME: &str = "Electric Piano";

/// Frames rendered at a time inside [`Engine::render`].
const BLOCK: usize = 64;
const OVERSAMPLE: usize = 2;

/// What the piano shows on its [`Monitor`], by index.
pub mod live {
    /// Notes struck so far (a new one when it changes).
    pub const STRIKES: usize = 0;
    /// The last struck key and its velocity (0..=1).
    pub const KEY: usize = 1;
    pub const VELOCITY: usize = 2;
    /// That key's tine: how far it swings now, and its rest position against
    /// the pickup's axis, both in pickup widths.
    pub const SWING: usize = 3;
    pub const OFFSET: usize = 4;
    /// 1 while that key sounds undamped (held, or by the pedal), 0 once its
    /// damper rests on it (between: half-pedal).
    pub const HELD: usize = 5;
    /// The preamp's input peak over the last block (the drive curve's input
    /// before Drive's gain).
    pub const LEVEL: usize = 6;
    /// The tremolo's phase, 0..1.
    pub const TREMOLO: usize = 7;
    /// The pickup's offset from the tines now (Voicing, modulated), pickup widths.
    pub const VOICING: usize = 8;
    /// The tremolo's depth now (the knob plus the mod wheel), 0..=1.
    pub const TREMOLO_DEPTH: usize = 9;
    /// The compressor's gain reduction now, dB.
    pub const COMPRESSION: usize = 10;
    /// The level the compressor's detector hears now, dB.
    pub const COMP_INPUT: usize = 11;
}

const HAMMER: &str = "Hammer";
const TINE: &str = "Tine";
const PICKUP: &str = "Pickup";
const AMP: &str = "Amp";
const TREMOLO: &str = "Tremolo";
const SWEEP: &str = "Sweep";
const COMPRESSOR: &str = "Compressor";
const INSTRUMENT: &str = "Instrument";

/// The instruments modelled: a Rhodes-style tine piano and a Wurlitzer
/// 200A-style reed piano. The controls are shared, meaning the same part of
/// either ([`Settings`]); the reed has no tonebar (Sustain does nothing).
pub const MODELS: [&str; 2] = ["Tine", "Reed"];

/// Indices into [`CONTROLS`].
pub const DYNAMICS: usize = 0;
pub const BELL: usize = 1;
pub const HARDNESS: usize = 2;
pub const LIFT: usize = 3;
pub const NOISES: usize = 4;
pub const DECAY: usize = 5;
pub const SUSTAIN: usize = 6;
pub const RELEASE: usize = 7;
pub const AGE: usize = 8;
pub const BARK: usize = 9;
pub const VOICING: usize = 10;
pub const REGISTER: usize = 11;
pub const AMP_TYPE: usize = 12;
pub const CABINET: usize = 13;
pub const DRIVE: usize = 14;
pub const WIDTH: usize = 15;
pub const BRIGHT: usize = 16;
pub const BASS: usize = 17;
pub const MID: usize = 18;
pub const TREBLE: usize = 19;
pub const TREM_TYPE: usize = 20;
pub const TREM_DEPTH: usize = 21;
pub const TREM_RATE: usize = 22;
pub const COMP: usize = 23;
pub const COMP_ATTACK: usize = 24;
pub const SWEEP_DEPTH: usize = 25;
pub const SWEEP_RATE: usize = 26;
pub const MODEL: usize = 27;

pub const CONTROLS: [Control; 28] = [
    Control::new("dynamics", "Dynamics", (0.0, 100.0, 50.0), "%").in_group(HAMMER),
    Control::new("bell", "Bell", (0.0, 200.0, 100.0), "%").in_group(HAMMER),
    Control::new("hardness", "Hammer hardness", (50.0, 200.0, 100.0), "%").in_group(HAMMER),
    Control::new("lift", "Lift", (0.0, 100.0, 0.0), "%").in_group(HAMMER),
    Control::new("noises", "Noises", (0.0, 100.0, 25.0), "%").in_group(HAMMER),
    Control::new("decay", "Decay", (25.0, 400.0, 100.0), "%").in_group(TINE),
    Control::new("sustain", "Sustain", (0.0, 100.0, 50.0), "%").in_group(TINE),
    Control::new("release", "Release", (0.02, 1.0, 0.12), "s").in_group(TINE),
    Control::new("age", "Age", (0.0, 100.0, 25.0), "%").in_group(TINE),
    Control::new("bark", "Bark", (0.0, 200.0, 100.0), "%").in_group(PICKUP),
    Control::new("voicing", "Voicing", (0.0, 100.0, 40.0), "%").in_group(PICKUP),
    Control::new("register", "Register", (-100.0, 100.0, 0.0), "%").in_group(PICKUP),
    Control::choice("amp", "Amp", &amp::AMP_TYPES, 0).in_group(AMP),
    Control::choice("cabinet", "Cabinet", &amp::CABINETS, 0).in_group(AMP),
    Control::new("drive", "Drive", (0.0, 100.0, 15.0), "%").in_group(AMP),
    Control::new("width", "Stereo width", (0.0, 100.0, 20.0), "%").in_group(AMP),
    Control::choice("bright", "Bright", &["Off", "On"], 0).in_group(AMP),
    Control::new("bass", "Bass", (-12.0, 12.0, 0.0), "dB").in_group(AMP),
    Control::new("mid", "Mid", (-12.0, 12.0, 0.0), "dB").in_group(AMP),
    Control::new("treble", "Treble", (-12.0, 12.0, 0.0), "dB").in_group(AMP),
    Control::choice("trem_type", "Tremolo type", &effects::TREMOLO_TYPES, 0).in_group(TREMOLO),
    Control::new("trem_depth", "Tremolo depth", (0.0, 100.0, 0.0), "%").in_group(TREMOLO),
    Control::new("trem_rate", "Tremolo rate", (1.0, 10.0, 4.5), "Hz").in_group(TREMOLO),
    Control::new("comp", "Compression", (0.0, 100.0, 0.0), "%").in_group(COMPRESSOR),
    Control::new("comp_attack", "Compressor attack", (1.0, 50.0, 10.0), "ms").in_group(COMPRESSOR),
    Control::new("sweep_depth", "Sweep depth", (0.0, 100.0, 0.0), "%").in_group(SWEEP),
    Control::new("sweep_rate", "Sweep rate", (0.1, 8.0, 0.6), "Hz").in_group(SWEEP),
    Control::choice("model", "Model", &MODELS, 0).in_group(INSTRUMENT),
];

/// The action's noises' peak at Noises 100 and full velocity (after the amp),
/// and a damper's on a tine ringing at a full-velocity strike's swing (in the
/// mix, before it).
const NOISE_LEVEL: f32 = 0.12;
const DAMPER_NOISE: f32 = 0.2;
/// How long the pedal takes to move the dampers, seconds.
const PEDAL_SEAT: f32 = 0.015;

/// The velocity Lift leaves as loud as it was (100 of 127).
const LIFT_PIVOT: f32 = 100.0 / 127.0;

/// The sweep's (the voicing LFO's) swing at full depth, pickup widths either
/// side.
const SWEEP_RANGE: f32 = 0.4;

/// Shipped presets: a name and the controls that differ from their defaults.
pub const PRESETS: &[(&str, &[(&str, f32)])] = &[
    // A Mark I stage piano into a clean Suitcase: the reference.
    ("Classic", &[]),
    // The Suitcase's own stereo vibrato: the Peterson's lamp-and-cell pan,
    // spread wide, a little warmth from its preamp.
    ("Suitcase", &[("trem_depth", 55.0), ("trem_rate", 4.5), ("width", 40.0), ("bass", 3.0), ("drive", 20.0), ("noises", 30.0)]),
    // Hard hammers and voiced close into a stage valve amp with Bright: cuts
    // through a band.
    (
        "Stage Bright",
        &[("bell", 135.0), ("hardness", 125.0), ("voicing", 30.0), ("bark", 115.0), ("amp", 1.0), ("bright", 1.0), ("drive", 25.0), ("treble", 3.0), ("lift", 20.0)],
    ),
    // Soft hammers, little bell, a long bloom and a slow, gentle pan; Lift
    // keeps the quiet playing present.
    (
        "Ballad",
        &[("bell", 50.0), ("hardness", 75.0), ("bark", 60.0), ("dynamics", 65.0), ("decay", 130.0), ("sustain", 70.0), ("release", 0.25), ("lift", 25.0), ("noises", 15.0), ("amp", 3.0), ("treble", -4.0), ("width", 40.0), ("trem_depth", 25.0), ("trem_rate", 3.5)],
    ),
    // Dark and dry, the bell nearly gone: a small club's combo, close-miked.
    (
        "Jazz Club",
        &[("bell", 40.0), ("hardness", 70.0), ("bark", 50.0), ("voicing", 45.0), ("decay", 120.0), ("lift", 15.0), ("noises", 30.0), ("amp", 2.0), ("cabinet", 3.0), ("bass", 2.0), ("treble", -6.0)],
    ),
    // Warm, a little worn, evened out by the compressor, a slow vibrato and
    // the action audible: the modern R&B sound.
    (
        "Neo Soul",
        &[("bark", 120.0), ("voicing", 45.0), ("bell", 70.0), ("hardness", 90.0), ("sustain", 60.0), ("age", 40.0), ("lift", 40.0), ("noises", 40.0), ("drive", 20.0), ("bass", 2.0), ("treble", -2.0), ("comp", 40.0), ("comp_attack", 20.0), ("trem_depth", 30.0), ("trem_rate", 3.2)],
    ),
    // Short, percussive and barking, straight to the desk; a slow compressor
    // attack lets each strike snap through.
    (
        "Funk",
        &[("bark", 160.0), ("voicing", 50.0), ("hardness", 130.0), ("decay", 70.0), ("sustain", 30.0), ("release", 0.06), ("noises", 35.0), ("amp", 3.0), ("mid", 2.0), ("treble", 3.0), ("comp", 45.0), ("comp_attack", 15.0)],
    ),
    // Voiced off-centre and pushed into a valve amp: the bass growls, the
    // whole keyboard more so (Register).
    (
        "Barky",
        &[("bark", 180.0), ("voicing", 55.0), ("hardness", 110.0), ("dynamics", 60.0), ("register", 40.0), ("noises", 35.0), ("amp", 1.0), ("drive", 45.0), ("mid", 3.0), ("comp", 20.0), ("comp_attack", 25.0)],
    ),
    // A well-played '70s instrument: keys unevenly voiced, shorter tines,
    // a noisy action, the Suitcase's vibrato.
    (
        "Vintage",
        &[("age", 70.0), ("noises", 50.0), ("decay", 85.0), ("sustain", 45.0), ("voicing", 50.0), ("register", 20.0), ("drive", 30.0), ("trem_depth", 40.0), ("trem_rate", 5.0)],
    ),
    // Dyno-My-Piano: pickups as close as they go, tines set for overtones, its
    // own preamp; the '80s ballad sound, evened out.
    (
        "Dyno",
        &[("bark", 150.0), ("voicing", 18.0), ("hardness", 120.0), ("bell", 130.0), ("lift", 30.0), ("noises", 15.0), ("amp", 4.0), ("width", 40.0), ("trem_type", 1.0), ("trem_depth", 35.0), ("trem_rate", 4.0), ("comp", 35.0)],
    ),
    // Not a real Rhodes: the voicing sweeping slowly under a fast, hard
    // tremolo, through a driven valve amp.
    (
        "Swirl",
        &[("sweep_depth", 55.0), ("sweep_rate", 0.4), ("amp", 1.0), ("drive", 45.0), ("trem_type", 1.0), ("trem_depth", 45.0), ("trem_rate", 7.0), ("width", 50.0)],
    ),
    // A Wurlitzer 200A as it comes: its own amp and speakers, the vibrato
    // ready at its factory rate.
    ("Reed 200A", &[("model", 1.0), ("amp", 5.0), ("trem_type", 3.0), ("trem_rate", 5.6), ("noises", 30.0)]),
    // The same with its vibrato on: the choppy light-cell pulse.
    ("Reed Vibrato", &[("model", 1.0), ("amp", 5.0), ("trem_type", 3.0), ("trem_depth", 65.0), ("trem_rate", 5.6), ("noises", 30.0)]),
    // Played hard into a valve amp: the reeds fold over and growl.
    (
        "Reed Bark",
        &[("model", 1.0), ("bark", 140.0), ("dynamics", 60.0), ("register", 30.0), ("hardness", 115.0), ("amp", 1.0), ("drive", 40.0), ("mid", 2.0), ("trem_type", 3.0), ("trem_rate", 5.6), ("noises", 35.0)],
    ),
    // The line out straight to the desk, evened out: the studio sound.
    ("Reed Direct", &[("model", 1.0), ("amp", 3.0), ("comp", 30.0), ("comp_attack", 15.0), ("trem_type", 3.0), ("trem_rate", 5.6), ("noises", 20.0), ("width", 30.0)]),
    // Soft felts, little bark, a slow vibrato; Lift keeps quiet playing present.
    (
        "Reed Ballad",
        &[("model", 1.0), ("bark", 70.0), ("hardness", 80.0), ("lift", 25.0), ("voicing", 50.0), ("amp", 5.0), ("treble", -2.0), ("width", 30.0), ("trem_type", 3.0), ("trem_depth", 35.0), ("trem_rate", 4.8), ("noises", 20.0)],
    ),
];

/// Settings derived from the controls.
#[derive(Clone, Copy)]
struct Settings {
    model: Model,
    /// Dynamic range between velocity 1 and 127, dB.
    range_db: f32,
    /// How much of that range Lift takes back from the loudness (0..=1).
    lift: f32,
    /// The action's noises' level (0..=1).
    noises: f32,
    bell: f32,
    hardness: f32,
    /// The tonebar's share of the fundamental (its long second stage).
    sustain: f32,
    decay: f32,
    release: f32,
    /// Register's voicing across the keyboard, −1..=1 ([`key_swing`], [`key_bell`]).
    register: f32,
    age: f32,
    /// Full-velocity swing, pickup widths.
    swing: f32,
    voicing: f32,
    /// The voicing LFO's depth (pickup widths either side) and rate.
    voicing_mod: f32,
    voicing_rate: f32,
    amp: amp::Settings,
    width: f32,
    trem_kind: usize,
    trem_depth: f32,
    trem_rate: f32,
    comp: f32,
    /// Seconds.
    comp_attack: f32,
}

impl Settings {
    fn new(values: &[f32; CONTROLS.len()]) -> Self {
        let v = |i: usize| values[i];
        Self {
            model: if CONTROLS[MODEL].choice_index(v(MODEL)) == 1 { Model::Reed } else { Model::Tine },
            range_db: 12.0 + 0.36 * v(DYNAMICS),
            lift: v(LIFT) / 100.0,
            noises: v(NOISES) / 100.0,
            bell: v(BELL) / 100.0,
            hardness: v(HARDNESS) / 100.0,
            sustain: 0.5 * v(SUSTAIN) / 100.0,
            decay: v(DECAY) / 100.0,
            release: v(RELEASE),
            register: v(REGISTER) / 100.0,
            age: v(AGE) / 100.0,
            swing: SWING * (0.05 + v(BARK) / 100.0),
            voicing: 1.2 * v(VOICING) / 100.0,
            voicing_mod: SWEEP_RANGE * v(SWEEP_DEPTH) / 100.0,
            voicing_rate: v(SWEEP_RATE),
            amp: amp::Settings {
                kind: CONTROLS[AMP_TYPE].choice_index(v(AMP_TYPE)),
                cabinet: CONTROLS[CABINET].choice_index(v(CABINET)),
                drive: v(DRIVE) / 100.0,
                bright: CONTROLS[BRIGHT].choice_index(v(BRIGHT)) == 1,
                bass: v(BASS),
                mid: v(MID),
                treble: v(TREBLE),
            },
            width: v(WIDTH) / 100.0,
            trem_kind: CONTROLS[TREM_TYPE].choice_index(v(TREM_TYPE)),
            trem_depth: v(TREM_DEPTH) / 100.0,
            trem_rate: v(TREM_RATE),
            comp: v(COMP) / 100.0,
            comp_attack: v(COMP_ATTACK) / 1000.0,
        }
    }
}

/// The fundamental's decay time (T60) at `key` before the Decay control:
/// long in the bass, short at the top (22 s at E1 to 2.5 s at E7: shorter, the
/// bass's harmonics — fading as a power of the swing — were gone within a
/// second, where a sampled Rhodes holds them through the note).
fn decay_time(key: f32) -> f32 {
    (22.0 * (2.5f32 / 22.0).powf((key - 28.0) / 72.0)).clamp(0.8, 30.0)
}

/// How far `f0`'s tine swings at full velocity against the instrument's
/// swing (1 at middle C), in pickup widths. Rhodes' pickup patent (US
/// 4,040,321) gives about 1/8″ an octave below middle C and 1/64″ two above —
/// as 1/f0 — while the service manual sets the pickups further off in the bass
/// (3/16–3/8″) than the treble (1/32–3/32″); measured in pickup widths that
/// leaves about f0^−0.4: the bass reaches the pickup's bend and growls, the
/// treble stays clean. `register` (Register, −1..=1) scales the exponent: at
/// −1 every key swings like middle C, at +1 the contrast doubles (the limits
/// widen with it, so 0 is unchanged).
fn key_swing(f0: f32, register: f32) -> f32 {
    let up = register.max(0.0);
    (262.0 / f0).powf(0.4 * (1.0 + register)).clamp(0.4 - 0.15 * up, 2.2 + 0.8 * up)
}

/// The share of Dynamics' range over which velocity moves `f0`'s swing (1
/// from C6 up, less below it, at least 0.3 in the bass); the rest, ×
/// [`LEVEL_SHARE`], is plain level. The pickup's harmonics grow as a power of
/// the swing, so with the whole range a soft bass note shrank to a near-sine —
/// inaudible at 40–80 Hz — the bass's loudness spanned twice the middle's, and
/// a middle C at v80 was a sine where a Rhodes has its octave and third.
/// Measured against MDA ePiano and a sampled Rhodes
/// (`live-keys-instrument-compare`): both keep those harmonics at every
/// velocity.
fn swing_share(f0: f32) -> f32 {
    (f0 / 1047.0).sqrt().clamp(0.3, 1.0)
}

/// The tines' swing at Bark 100, middle C, full velocity, in pickup widths
/// (the pickup's gap). At 1 the swing stayed too near the pickup's linear part:
/// chords lacked everything above ~1 kHz the references have (the bass's
/// 1–2 kHz 20–40 dB under), and middle C its octave.
const SWING: f32 = 1.5;

/// How much of the range [`swing_share`] leaves out becomes level instead.
const LEVEL_SHARE: f32 = 0.6;

/// The bell's weight at `f0` against middle C's, greatest there: in the bass
/// it would land in the midrange as a xylophone's knock, and above middle C
/// it falls again, as ×(262/f0)^0.7 — measured against MDA ePiano and a sampled
/// Rhodes (`live-keys-instrument-compare`), whose inharmonic attack from E4 up
/// is 5–10 dB under what a bell rising with pitch gave, and which sounded
/// metallic. `register` scales the bass's exponent like [`key_swing`]'s going
/// up, but only halves it going down (middle C's bell on the bass keys is that
/// knock); going up it also flattens the fall above middle C (at +1 the treble
/// chimes as middle C does).
///
/// [`BELL_WEIGHT`] scales it all: the bell's pickup sidebands grow with the
/// swing, so with [`SWING`] at 1.5 the bell went 3 dB down.
fn key_bell(f0: f32, register: f32) -> f32 {
    let up = register.max(0.0);
    if f0 > 262.0 {
        return BELL_WEIGHT * (262.0 / f0).powf(0.7 * (1.0 - up)).max(0.2);
    }
    let tilt = if register < 0.0 { 0.5 * register } else { register };
    BELL_WEIGHT * (f0 / 262.0).powf(1.0 + tilt).max(0.15 - 0.05 * up)
}

/// Middle C's bell weight at Bell 100 %.
const BELL_WEIGHT: f32 = 0.7;

/// The first bell mode's T60 at `f0`, seconds: a short ping (~0.15 s at middle
/// C), shortest in the bass. Rung longer its inharmonic partials and their
/// pickup sidebands sound metallic and out of tune; the references' inharmonic
/// attack falls 15–20 dB in its first 50 ms, which this matches.
fn bell_time(f0: f32) -> f32 {
    0.15 * (f0 / 262.0).powf(0.15).clamp(0.6, 1.4)
}

/// The reed's decay time (T60) at `key` before the Decay control: 15 s at
/// E1, 8 s at C3, 5.7 s at middle C, 2.7 s at C6, 2 s at Bb6. One 200A's
/// recordings (Pfeifle, DAFx 2017) give ~5 s at Bb4 and ~2 s at Bb6, as
/// here, but ~20 s at F#3, where a sampled 200A's middle loses 7–9 dB in its
/// second second (a folded-back swing holds its level as it shrinks, so the
/// reed must die faster than the output does): fitted to that.
fn reed_decay_time(key: f32) -> f32 {
    (15.0 * (-0.0305 * (key - 28.0)).exp()).clamp(0.8, 25.0)
}

/// How far `f0`'s reed swings at full velocity against middle C's: long bass
/// reeds swing far through the slot (the bark), short treble ones too little
/// to leave the curve's slope (near-sine) — as (262/f0)^0.4 below middle C
/// and ^1.1 above it, measured against a sampled 200A
/// (`live-keys-instrument-compare`): its ff bass and middle bark as hard as
/// this, its treble stays nearly pure even at ff. `register` scales the
/// exponents as [`key_swing`]'s.
fn reed_swing(f0: f32, register: f32) -> f32 {
    let up = register.max(0.0);
    let exponent = if f0 < 262.0 { 0.4 } else { 1.1 };
    (262.0 / f0).powf(exponent * (1.0 + register)).clamp(0.15 - 0.05 * up, 3.0 + 1.0 * up)
}

/// The share of Dynamics' range over which velocity moves `f0`'s reed's
/// swing (as [`swing_share`], but at least half): a sampled 200A's bass
/// changes far more between mf and ff than a Rhodes' — barely folding back at
/// mf, its fundamental buried at ff — and still barks at mf.
fn reed_swing_share(f0: f32) -> f32 {
    (f0 / 1047.0).sqrt().clamp(0.5, 1.0)
}

/// Middle C's reed swing at Bark 100 and full velocity, in the comb's
/// half-thickness: through the slot and out (a sampled 200A's middle C barks
/// at ff, its 2nd and 3rd harmonics within 10 dB of the fundamental).
const REED_SWING: f32 = 3.0;

/// The reed's rest against the slot's middle (in its half-thickness: 1 at
/// the comb's face) for the Voicing control's offset `voicing`: at the
/// default (0.48), a little outside the face — at the face, the curve's
/// inflection, the 2nd harmonic all but vanished (a sampled 200A's middle C
/// has it 20 dB down, as here). Further out, less signal and more even
/// harmonic; further in, the swing folds back sooner.
fn reed_rest(voicing: f32) -> f32 {
    0.65 + 1.15 * voicing
}

/// Below this key the reeds rest under the comb, from it up above it.
const REED_SPLIT: u8 = 52;

/// The reed pickup's high-pass, Hz. The circuit read as 470 kΩ into a few
/// hundred pF puts it near 900 Hz, but a sampled 200A's line out keeps the
/// bass's fundamental within 10 dB of its loudest harmonic at mf, which a
/// corner above ~150 Hz doesn't (at 900 Hz, 25 dB under). The rest of the
/// chain evidently gives the bass back; this is the whole chain's.
const REED_HIGH_PASS: f32 = 100.0;

/// The reed's output gain: a middle C at v80 as loud (RMS) as the tine's.
const REED_GAIN: f32 = 1.25;

/// The reed's overtones' weight at Bell 100 %.
const REED_BELL: f32 = 0.5;

/// The felt hammer's contact time (seconds) for `f0`, `velocity` and a
/// hardness factor: meant to last 0.75–1 cycle of the reed's fundamental
/// (Wurlitzer's action patents), shorter played hard.
fn reed_contact_time(f0: f32, velocity: f32, hardness: f32) -> f32 {
    let touch = (2.0f32).powf((0.5 - velocity) * 0.6);
    (0.85 / f0 * touch / hardness.sqrt()).max(reed_impact_time(f0, velocity, hardness)).min(1.0 / f0)
}

/// The felt's impact edge: softer than a neoprene tip's.
fn reed_impact_time(f0: f32, velocity: f32, hardness: f32) -> f32 {
    (1.5 * voice::impact_time(f0, velocity, hardness)).min(0.006)
}

/// `model`'s modes at `f0`, as [`voice::MODES`].
fn modes(model: Model, f0: f32) -> [(f32, f32, f32); 4] {
    match model {
        Model::Tine => voice::MODES,
        Model::Reed => voice::reed_modes(f0),
    }
}

/// The hammer's contact and impact times (seconds) at `f0`, `velocity`
/// (0..=1) and a hardness factor.
fn hammer_times(model: Model, f0: f32, velocity: f32, hardness: f32) -> (f32, f32) {
    match model {
        Model::Tine => (voice::contact_time(f0, velocity, hardness), voice::impact_time(f0, velocity, hardness)),
        Model::Reed => (reed_contact_time(f0, velocity, hardness), reed_impact_time(f0, velocity, hardness)),
    }
}

/// The weight of the strike's inharmonic modes at `f0` (Bell not included).
fn bell_weight(model: Model, f0: f32, register: f32) -> f32 {
    match model {
        Model::Tine => key_bell(f0, register),
        Model::Reed => REED_BELL,
    }
}

/// The first inharmonic mode's T60 at `f0`, seconds.
fn bell_decay(model: Model, f0: f32) -> f32 {
    match model {
        Model::Tine => bell_time(f0),
        Model::Reed => 0.7 * bell_time(f0),
    }
}

/// The fundamental's T60 at `key` before the Decay control and the key's own
/// character, seconds.
fn key_decay(model: Model, key: u8) -> f32 {
    match model {
        Model::Tine => decay_time(key as f32),
        Model::Reed => reed_decay_time(key as f32),
    }
}

/// How far `f0`'s tine or reed swings at full velocity, in its pickup's units
/// (pickup widths; the comb's half-thickness).
fn full_swing(s: &Settings, f0: f32) -> f32 {
    match s.model {
        Model::Tine => s.swing * key_swing(f0, s.register),
        Model::Reed => s.swing / SWING * REED_SWING * reed_swing(f0, s.register),
    }
}

/// Which side of its pickup `key` rests on (1 or −1; the tine always 1).
fn side(model: Model, key: u8) -> f32 {
    match model {
        Model::Reed if key < REED_SPLIT => -1.0,
        _ => 1.0,
    }
}

/// `key`'s rest against its pickup for the voicing offset `voicing` (the
/// Voicing control's, as modulated): the tine's offset from the pickup's
/// axis, the reed's from the slot's middle (signed: below it in the bass).
fn rest(model: Model, key: u8, voicing: f32) -> f32 {
    match model {
        Model::Tine => voicing,
        Model::Reed => side(model, key) * reed_rest(voicing),
    }
}

/// A key's own character, fixed per key: four values in −1..=1 (detune,
/// decay, voicing, how its hammer meets the tine), from a hash of the key.
fn key_character(key: u8) -> [f32; 4] {
    let mut h = (key as u32).wrapping_mul(0x9e37_79b9) ^ 0x5bd1_e995;
    let mut next = || {
        h ^= h >> 15;
        h = h.wrapping_mul(0x2c1b_3c6d);
        h ^= h >> 12;
        h = h.wrapping_mul(0x297a_2d39);
        h ^= h >> 15;
        (h as f32 / u32::MAX as f32) * 2.0 - 1.0
    };
    [next(), next(), next(), next()]
}

/// A key's place in the stereo image at `width` (0..=1): −1 left to 1 right.
fn pan(key: u8, width: f32) -> f32 {
    ((key as f32 - 64.0) / 40.0 * width).clamp(-1.0, 1.0)
}

/// The electric piano: an [`Engine`] whose control `i` is [`CONTROLS`]`[i]`.
pub struct EPiano {
    rate: f32,
    values: [f32; CONTROLS.len()],
    settings: Settings,
    voices: Vec<Voice>,
    /// The sustain pedal's position (CC 64), 0 up to 1 down.
    pedal: f32,
    /// The action's noises (after the amp), and the dampers' (at the
    /// oversampled rate, through it).
    noises: Noises,
    damper_noises: Noises,
    /// Pitch bend, semitones.
    bend: f32,
    /// Oversampled mix, per channel.
    mix: [Vec<f32>; 2],
    decimators: [Decimator; 2],
    /// Per channel, at the oversampled rate.
    preamps: [amp::Preamp; 2],
    /// The amp's AC coupling (the preamp's asymmetry leaves DC).
    dc: Filter,
    tone: amp::ToneAndCabinet,
    /// At the oversampled rate, before the preamp.
    compressor: effects::Compressor,
    /// The tremolo's phase, 0..1, and the 200A's light cell.
    trem_phase: f32,
    ldr: effects::Ldr,
    /// The mod wheel (adds to the tremolo's depth), 0..=1.
    wheel: f32,
    /// The voicing LFO's phase (0..1), and the voicing it gives now.
    voicing_phase: f32,
    voicing: f32,
    monitor: Arc<Monitor>,
    /// The last struck key, and how many strikes so far.
    last_key: u8,
    strikes: u32,
    /// The preamp's input peak since the monitor was last written.
    level: f32,
}

impl EPiano {
    /// At `sample_rate`, every control at its default.
    pub fn new(sample_rate: f32) -> Self {
        let values = CONTROLS.map(|c| c.default);
        let mut piano = Self {
            rate: sample_rate,
            values,
            settings: Settings::new(&values),
            voices: vec![Voice::default(); 128],
            pedal: 0.0,
            noises: Noises::new(sample_rate),
            damper_noises: Noises::new(sample_rate * OVERSAMPLE as f32),
            bend: 0.0,
            mix: [vec![0.0; BLOCK * OVERSAMPLE], vec![0.0; BLOCK * OVERSAMPLE]],
            decimators: [Decimator::new(BLOCK), Decimator::new(BLOCK)],
            preamps: [amp::Preamp::new(sample_rate * OVERSAMPLE as f32); 2],
            dc: Filter::new(FilterMode::HighPass1),
            tone: amp::ToneAndCabinet::default(),
            compressor: effects::Compressor::default(),
            trem_phase: 0.0,
            ldr: effects::Ldr::default(),
            wheel: 0.0,
            voicing_phase: 0.0,
            voicing: 0.0,
            monitor: Arc::new(Monitor::default()),
            last_key: 0,
            strikes: 0,
            level: 0.0,
        };
        piano.dc.set(20.0, 0.0, 0.0, sample_rate);
        piano.update_amp();
        piano.update_compressor();
        piano.voicing = piano.settings.voicing;
        piano
    }

    /// The tremolo's depth now: the knob's plus the mod wheel's.
    fn trem_depth(&self) -> f32 {
        (self.settings.trem_depth + self.wheel).clamp(0.0, 1.0)
    }

    /// The voices sounding (for tests and examples).
    pub fn active_voices(&self) -> usize {
        self.voices.iter().filter(|v| v.active).count()
    }

    fn update_compressor(&mut self) {
        let s = &self.settings;
        self.compressor.set(s.comp, s.comp_attack, self.rate * OVERSAMPLE as f32);
    }

    fn update_amp(&mut self) {
        let amp = self.settings.amp;
        for preamp in &mut self.preamps {
            preamp.set(&amp);
        }
        self.tone.set(&amp, self.rate);
    }

    fn live(&self) -> Live {
        Live {
            rate: self.rate * OVERSAMPLE as f32,
            pitch: cents_to_ratio(100.0 * self.bend),
            release: self.settings.release,
            voicing: match self.settings.model {
                Model::Tine => self.voicing,
                Model::Reed => reed_rest(self.voicing),
            },
        }
    }

    fn note_on(&mut self, key: u8, velocity: u8) {
        let s = &self.settings;
        let velocity = velocity as f32 / 127.0;
        let [detune, decay, voicing, aim] = key_character(key);
        let f0 = note_to_hz(key as f32) * cents_to_ratio(detune * 6.0 * s.age);
        let angle = (pan(key, s.width) + 1.0) * FRAC_PI_4;
        let model = s.model;
        let reed = model == Model::Reed;
        let share = if reed { reed_swing_share(f0) } else { swing_share(f0) };
        // Lift: soft notes louder (and the hardest a little quieter, so the
        // loudest chords keep their headroom), their tone — their swing —
        // the same.
        let level = db_to_gain(s.lift * s.range_db * (LIFT_PIVOT - velocity))
            * db_to_gain(-s.range_db * (1.0 - share) * LEVEL_SHARE * (1.0 - velocity))
            * if reed { REED_GAIN } else { 1.0 };
        let (contact, impact) = hammer_times(model, f0, velocity, s.hardness);
        let strike = Strike {
            model,
            modes: modes(model, f0),
            side: side(model, key),
            high_pass: if reed { REED_HIGH_PASS } else { 0.0 },
            f0,
            swing: full_swing(s, f0),
            velocity_gain: db_to_gain(-s.range_db * share * (1.0 - velocity)),
            level,
            contact,
            impact,
            bell: s.bell * bell_weight(model, f0, s.register),
            bell_decay: bell_decay(model, f0),
            sustain: if reed { 0.0 } else { s.sustain },
            decay: key_decay(model, key) * s.decay * (1.0 + 0.3 * s.age * decay),
            voicing_offset: 0.25 * s.age * voicing,
            beat: if reed { 1.0 } else { cents_to_ratio(0.4 + 0.4 * (1.0 + decay)) },
            // A hammer never strikes quite square, nor is a tine quite round:
            // some sideways swing, a cent or so apart, more on a worn piano.
            // A reed in its slot has none to speak of.
            sideways: if reed { 0.0 } else { 0.12 + 0.2 * s.age * (1.0 + aim) },
            sideways_detune: cents_to_ratio((0.4 + 1.2 * s.age) * (1.5 + aim)),
            left: angle.cos() * std::f32::consts::SQRT_2,
            right: angle.sin() * std::f32::consts::SQRT_2,
        };
        let live = self.live();
        self.voices[key as usize].strike(&strike, &live);
        // The key hits the keybed as the hammer meets the tine.
        let loud = s.noises * NOISE_LEVEL * velocity * velocity;
        let pan = pan(key, s.width);
        self.noises.play(noises::keybed(key), loud, pan);
        self.noises.play(noises::HAMMER, 0.3 * loud, pan);
        self.last_key = key;
        self.strikes = self.strikes.wrapping_add(1);
        self.monitor.set(live::STRIKES, (self.strikes % (1 << 24)) as f32);
        self.monitor.set(live::KEY, key as f32);
        self.monitor.set(live::VELOCITY, velocity);
    }

    /// Writes what changes as it plays to the monitor.
    fn update_monitor(&mut self) {
        let voice = &self.voices[self.last_key as usize];
        self.monitor.set(live::SWING, voice.swing());
        self.monitor.set(live::OFFSET, voice.offset());
        self.monitor.set(live::HELD, if voice.active { 1.0 - voice.damping() } else { 0.0 });
        self.monitor.set(live::LEVEL, self.level);
        self.monitor.set(live::TREMOLO, self.trem_phase);
        self.monitor.set(live::VOICING, self.voicing);
        self.monitor.set(live::TREMOLO_DEPTH, self.trem_depth());
        self.monitor.set(live::COMPRESSION, self.compressor.reduction_db());
        self.monitor.set(live::COMP_INPUT, self.compressor.input_db());
        self.level = 0.0;
    }

    /// The dampers of keys that are up, from the pedal: resting (1) with it
    /// up, lifted (0) with it down, and in between brushing the tines —
    /// half-pedal, for a pedal that sends more than on and off.
    fn pedal_damper(&self) -> f32 {
        ((0.75 - self.pedal) / 0.5).clamp(0.0, 1.0)
    }

    /// The key went up, at release velocity `velocity` (0 or 64: none sent).
    fn note_off(&mut self, key: u8, velocity: u8) {
        let damper = self.pedal_damper();
        let s = &self.settings;
        let voice = &mut self.voices[key as usize];
        if !voice.active || !voice.held {
            return;
        }
        let speed = if velocity == 0 || velocity == 64 { 0.5 } else { velocity as f32 / 127.0 };
        let ringing = voice.ringing();
        voice.release(damper, speed);
        let pan = pan(key, s.width);
        self.noises.play(noises::KEY_UP, s.noises * NOISE_LEVEL * 0.35 * (0.4 + speed), pan);
        if damper > 0.5 {
            let f0 = note_to_hz(key as f32);
            self.damper_noises.play(noises::damper(f0), s.noises * DAMPER_NOISE * ringing * damper, pan);
        }
    }

    fn control_change(&mut self, cc: u8, value: u8) {
        match cc {
            64 => {
                let was = self.pedal;
                self.pedal = value as f32 / 127.0;
                let damper = self.pedal_damper();
                let s = &self.settings;
                // The rod's thump past halfway; coming up, the dampers land on
                // every ringing tine.
                let crossed_down = was < 0.5 && self.pedal >= 0.5;
                let crossed_up = was >= 0.5 && self.pedal < 0.5;
                if crossed_down {
                    self.noises.play(noises::PEDAL_DOWN, s.noises * NOISE_LEVEL * 0.7, 0.0);
                } else if crossed_up {
                    self.noises.play(noises::PEDAL_UP, s.noises * NOISE_LEVEL * 0.5, 0.0);
                }
                for (key, voice) in self.voices.iter_mut().enumerate().filter(|(_, v)| v.active && !v.held) {
                    if crossed_up {
                        let f0 = note_to_hz(key as f32);
                        self.damper_noises.play(noises::damper(f0), s.noises * DAMPER_NOISE * voice.ringing() * damper, pan(key as u8, s.width));
                    }
                    voice.set_damper(damper, PEDAL_SEAT);
                }
            }
            // All sound off: silence now.
            120 => self.voices.iter_mut().for_each(Voice::silence),
            // The mod wheel: more tremolo.
            1 => self.wheel = value as f32 / 127.0,
            // Reset controllers.
            121 => {
                self.bend = 0.0;
                self.wheel = 0.0;
                self.control_change(64, 0);
            }
            // All notes off: as if every key went up.
            123 => {
                for key in 0..128 {
                    self.note_off(key, 0);
                }
            }
            _ => {}
        }
    }

    fn render_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let frames = left.len();
        // The voicing LFO, once a block (the voices ramp to it).
        let s = &self.settings;
        self.voicing = s.voicing + s.voicing_mod * (TAU * self.voicing_phase).sin();
        self.voicing_phase = (self.voicing_phase + s.voicing_rate * frames as f32 / self.rate).fract();
        let os = frames * OVERSAMPLE;
        let live = self.live();
        let [mix_l, mix_r] = &mut self.mix;
        let (mix_l, mix_r) = (&mut mix_l[..os], &mut mix_r[..os]);
        mix_l.fill(0.0);
        mix_r.fill(0.0);
        for voice in self.voices.iter_mut().filter(|v| v.active) {
            voice.render(mix_l, mix_r, &live);
        }
        self.damper_noises.render(mix_l, mix_r);
        self.compressor.process(mix_l, mix_r);
        let mut level = self.level;
        for (mix, preamp) in [&mut *mix_l, &mut *mix_r].into_iter().zip(&mut self.preamps) {
            for x in mix.iter_mut() {
                let input = *x * 0.3;
                level = level.max(input.abs());
                *x = preamp.process(input);
            }
        }
        self.level = level;
        self.decimators[0].process(mix_l, left);
        self.decimators[1].process(mix_r, right);
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            *l = self.dc.process(0, *l);
            *r = self.dc.process(1, *r);
        }
        self.tone.process(left, right);

        let s = &self.settings;
        let step = s.trem_rate / self.rate;
        let depth = self.trem_depth();
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            if s.trem_kind == effects::LDR_TREMOLO {
                // The light cell follows its LED even at depth 0.
                let gain = self.ldr.gain(depth, self.trem_phase, self.rate);
                *l *= gain;
                *r *= gain;
            } else if depth > 0.0 {
                let [gl, gr] = effects::tremolo_gains(s.trem_kind, depth, self.trem_phase);
                *l *= gl;
                *r *= gr;
            }
            self.trem_phase = (self.trem_phase + step).fract();
        }
        self.noises.render(left, right);
    }
}

impl Engine for EPiano {
    fn midi(&mut self, message: &[u8]) {
        let (Some(&status), data1, data2) = (message.first(), message.get(1).copied().unwrap_or(0), message.get(2).copied().unwrap_or(0)) else {
            return;
        };
        match status & 0xf0 {
            0x90 if data2 > 0 => self.note_on(data1 & 0x7f, data2),
            // A note-on at velocity 0 sends no release velocity.
            0x80 => self.note_off(data1 & 0x7f, data2),
            0x90 => self.note_off(data1 & 0x7f, 0),
            0xb0 => self.control_change(data1, data2),
            // ±2 semitones.
            0xe0 => self.bend = (((data2 as i32) << 7 | data1 as i32) - 8192) as f32 / 8192.0 * 2.0,
            _ => {}
        }
    }

    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.chunks_mut(BLOCK).zip(right.chunks_mut(BLOCK)) {
            self.render_block(l, r);
        }
        self.update_monitor();
    }

    fn set_control(&mut self, index: usize, value: f32) {
        let Some(control) = CONTROLS.get(index) else {
            return;
        };
        self.values[index] = value.clamp(control.min, control.max);
        self.settings = Settings::new(&self.values);
        if (AMP_TYPE..=TREBLE).contains(&index) && index != WIDTH {
            self.update_amp();
        }
        if index == COMP || index == COMP_ATTACK {
            self.update_compressor();
        }
    }

    fn monitor(&self) -> Option<Arc<Monitor>> {
        Some(self.monitor.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_name_real_controls_within_range() {
        for (name, values) in PRESETS {
            for (symbol, value) in *values {
                let control = CONTROLS.iter().find(|c| c.symbol == *symbol).unwrap_or_else(|| panic!("{name}: {symbol}"));
                assert!((control.min..=control.max).contains(value), "{name}: {symbol} = {value}");
            }
        }
        // The index constants name the controls they mean.
        assert_eq!(CONTROLS[TREM_TYPE].symbol, "trem_type");
        assert_eq!(CONTROLS[LIFT].symbol, "lift");
        assert_eq!(CONTROLS[COMP_ATTACK].symbol, "comp_attack");
        assert_eq!(CONTROLS[VOICING].symbol, "voicing");
        assert_eq!(CONTROLS[SUSTAIN].symbol, "sustain");
        assert_eq!(CONTROLS[REGISTER].symbol, "register");
        assert_eq!(CONTROLS[SWEEP_RATE].symbol, "sweep_rate");
        assert_eq!(CONTROLS[MODEL].symbol, "model");
    }

    #[test]
    fn plays_holds_with_the_pedal_and_falls_silent() {
        let mut piano = EPiano::new(48000.0);
        let (mut l, mut r) = (vec![0.0; 4800], vec![0.0; 4800]);
        piano.midi(&[0xb0, 64, 127]);
        piano.midi(&[0x90, 60, 100]);
        piano.render(&mut l, &mut r);
        let peak = l.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(peak > 0.05 && peak < 1.0, "{peak}");
        piano.midi(&[0x80, 60, 0]);
        piano.render(&mut l, &mut r);
        assert_eq!(piano.active_voices(), 1, "the pedal holds it");
        piano.midi(&[0xb0, 64, 0]);
        for _ in 0..20 {
            piano.render(&mut l, &mut r);
        }
        assert_eq!(piano.active_voices(), 0);
        assert!(l.iter().all(|x| x.abs() < 1e-3));
    }
}
