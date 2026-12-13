//! Bass: Karoryfer's Black And Blue Basses (a fingered and a picked electric
//! bass) and Meatbass (a 1958 double bass, plucked and bowed), in `bass.sfz`
//! from `gen/bass.py`. **Instrument** picks the bass, **Articulation** how it's
//! played: normal, staccato or ghost notes — only the fingered bass has the last
//! two recorded; the others play their normal notes. Plucked notes ring while
//! held and stop on release (Release sets how fast); the bowed bass loops while
//! held. All play where they sound (bass guitar is usually written an octave
//! higher): the electric basses are five-strings, from B0; the double bass from
//! A0. Move a slot's transpose up an octave to play them from the left hand's
//! usual keys.

use crate::family::{self, Family};
use live_keys_instrument::Control;
use live_keys_sfz::ControlTarget;

pub const INSTRUMENTS: &[&str] = &["Fingered", "Picked", "Upright", "Bowed"];
pub const ARTICULATIONS: &[&str] = &["Normal", "Staccato", "Ghost"];

const CONTROLS: [Control; 9] = [
    Control::choice("instrument", "Instrument", INSTRUMENTS, 0).in_group(family::SOUND),
    Control::choice("articulation", "Articulation", ARTICULATIONS, 0).in_group(family::SOUND),
    family::dynamics(60.0),
    family::brightness(),
    family::attack(),
    family::release(0.15),
    family::width(),
    family::tune(),
    family::expression(),
];

const TARGETS: [ControlTarget; 9] = [
    family::INSTRUMENT_CC,
    family::ARTICULATION_CC,
    family::DYNAMICS_CC,
    family::BRIGHTNESS_CC,
    family::ATTACK_CC,
    family::RELEASE_CC,
    family::WIDTH_CC,
    family::TUNE_CC,
    family::EXPRESSION_CC,
];

pub const FAMILY: Family = Family {
    id: "bass",
    name: "Bass",
    sfz: include_str!("../bass.sfz"),
    manifest: include_str!("../bass.sha256"),
    sample_set: "Black And Blue Basses and Meatbass",
    licence: "CC0",
    credit: "Black And Blue Basses and Meatbass by Karoryfer Samples (CC0)",
    // A bass line is mostly single notes, but they ring on while held and the
    // bowed bass crossfades its loops.
    voices: 64,
    download_mb: 1050,
    installed_mb: 1050,
    controls: &CONTROLS,
    targets: &TARGETS,
    presets: &[
        ("Fingered Bass", &[]),
        ("Muted Fingered", &[("articulation", 1.0), ("brightness", -4.0)]),
        ("Picked Bass", &[("instrument", 1.0)]),
        ("Dark Picked", &[("instrument", 1.0), ("brightness", -6.0)]),
        ("Upright Bass", &[("instrument", 2.0), ("release", 0.3)]),
        ("Bowed Bass", &[("instrument", 3.0), ("attack", 0.1), ("release", 0.5)]),
    ],
};
