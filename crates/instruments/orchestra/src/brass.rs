//! Brass: VSCO 2's trumpet, horn and trombone, and Karoryfer's War Tuba
//! (`brass.sfz`, from `gen/brass.py`). **Instrument** picks who plays —
//! Ensemble layers tuba, trombone, horn and trumpet in unison over overlapping
//! ranges, as the strings' Full section does — and **Articulation** how:
//! sustain, muted (trumpet straight mute, horn mute; trombone and tuba have no
//! muted recordings and play open, as does the trumpet below its lowest muted
//! note) or staccato. Sustains loop while held (crossfaded 0.25 s); Layers,
//! Expression and the rest work as in the strings. These are solo players: a
//! chord sounds like several trumpets.

use crate::family::{self, Family};
use live_keys_instrument::Control;

pub const INSTRUMENTS: &[&str] = &["Ensemble", "Trumpet", "Horn", "Trombone", "Tuba"];
pub const ARTICULATIONS: &[&str] = &["Sustain", "Muted", "Staccato"];

const CONTROLS: [Control; 10] = family::sustained_controls(Control::choice("instrument", "Instrument", INSTRUMENTS, 0), ARTICULATIONS, 0.4);

pub const FAMILY: Family = Family {
    id: "brass",
    name: "Brass",
    sfz: include_str!("../brass.sfz"),
    manifest: include_str!("../brass.sha256"),
    sample_set: "VSCO 2 Community Edition and War Tuba",
    licence: "CC0",
    credit: "VSCO 2 Community Edition by Versilian Studios and War Tuba by Karoryfer Samples (both CC0)",
    // An Ensemble note is up to three instruments, two layers each while they
    // crossfade; staccatos ring on after the key.
    voices: 192,
    download_mb: 280,
    installed_mb: 280,
    controls: &CONTROLS,
    targets: &family::SUSTAINED_TARGETS,
    presets: &[
        ("Brass Section", &[]),
        ("Swell Brass", &[("layers", 1.0), ("attack", 0.2), ("release", 0.8), ("dynamics", 40.0)]),
        ("Staccato Brass", &[("articulation", 2.0), ("dynamics", 75.0)]),
        ("Muted Brass", &[("articulation", 1.0)]),
        ("Trumpet", &[("instrument", 1.0), ("dynamics", 70.0)]),
        ("Muted Trumpet", &[("instrument", 1.0), ("articulation", 1.0), ("dynamics", 70.0)]),
        ("French Horns", &[("instrument", 2.0), ("release", 0.7), ("brightness", -2.0)]),
        ("Trombone", &[("instrument", 3.0), ("dynamics", 70.0)]),
        ("Tuba", &[("instrument", 4.0), ("dynamics", 70.0)]),
    ],
};
