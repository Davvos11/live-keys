//! Mallets: VCSL's vibraphone, marimba, xylophone, glockenspiel, tubular bells
//! and timpani (`mallets.sfz`, from `gen/mallets.py`), with two or three
//! velocity layers each (VSCO 2's have one). **Instrument** picks one. Bars,
//! bells and timpani ring to their end whatever the key does (they aren't
//! damped); the vibraphone stops on release, held by the sustain pedal (its
//! damper); the timpani roll loops while held. The xylophone and glockenspiel
//! play where they sound, above their written notes.

use crate::family::{self, Family};
use live_keys_instrument::Control;
use live_keys_sfz::ControlTarget;

pub const INSTRUMENTS: &[&str] = &["Vibraphone", "Marimba", "Xylophone", "Glockenspiel", "Tubular bells", "Timpani", "Timpani roll"];

const CONTROLS: [Control; 6] = [
    Control::choice("instrument", "Instrument", INSTRUMENTS, 0).in_group(family::SOUND),
    family::dynamics(70.0),
    family::brightness(),
    family::width(),
    family::tune(),
    family::expression(),
];

const TARGETS: [ControlTarget; 6] =
    [family::INSTRUMENT_CC, family::DYNAMICS_CC, family::BRIGHTNESS_CC, family::WIDTH_CC, family::TUNE_CC, family::EXPRESSION_CC];

pub const FAMILY: Family = Family {
    id: "mallets",
    name: "Mallets",
    sfz: include_str!("../mallets.sfz"),
    manifest: include_str!("../mallets.sha256"),
    sample_set: "Versilian Community Sample Library",
    licence: "CC0",
    credit: "Versilian Community Sample Library by Versilian Studios (CC0)",
    // Undamped notes ring for seconds: a fast run piles them up.
    voices: 192,
    download_mb: 300,
    installed_mb: 300,
    controls: &CONTROLS,
    targets: &TARGETS,
    presets: &[
        ("Vibraphone", &[]),
        ("Marimba", &[("instrument", 1.0)]),
        ("Xylophone", &[("instrument", 2.0)]),
        ("Glockenspiel", &[("instrument", 3.0)]),
        ("Tubular Bells", &[("instrument", 4.0)]),
        ("Timpani", &[("instrument", 5.0), ("dynamics", 85.0)]),
        ("Timpani Roll", &[("instrument", 6.0)]),
    ],
};
