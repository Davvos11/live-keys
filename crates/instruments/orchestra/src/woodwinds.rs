//! Woodwinds: VSCO 2's flute, piccolo, oboe, clarinet and bassoon
//! (`woodwinds.sfz`, from `gen/woodwinds.py`). **Instrument** picks who plays —
//! Ensemble layers bassoon, clarinet, oboe and flute in unison over
//! overlapping ranges — and **Articulation** how: sustain (no vibrato),
//! vibrato (the piccolo and clarinet have none and play their sustain, as does
//! the bassoon outside the part of its range recorded with vibrato) or
//! staccato. The piccolo plays where it sounds, an octave above its written
//! notes. Sustains loop while held (crossfaded 0.25 s); Layers, Expression and
//! the rest work as in the strings. Solo players: a chord sounds like several
//! flutes.

use crate::family::{self, Family};
use live_keys_instrument::Control;

pub const INSTRUMENTS: &[&str] = &["Ensemble", "Flute", "Piccolo", "Oboe", "Clarinet", "Bassoon"];
pub const ARTICULATIONS: &[&str] = &["Sustain", "Vibrato", "Staccato"];

const CONTROLS: [Control; 10] = family::sustained_controls(Control::choice("instrument", "Instrument", INSTRUMENTS, 0), ARTICULATIONS, 0.4);

pub const FAMILY: Family = Family {
    id: "woodwinds",
    name: "Woodwinds",
    sfz: include_str!("../woodwinds.sfz"),
    manifest: include_str!("../woodwinds.sha256"),
    sample_set: "VSCO 2 Community Edition",
    licence: "CC0",
    credit: "VSCO 2 Community Edition by Versilian Studios (CC0)",
    // An Ensemble note is up to three instruments, two layers each while they
    // crossfade; staccatos ring on after the key.
    voices: 192,
    download_mb: 290,
    installed_mb: 290,
    controls: &CONTROLS,
    targets: &family::SUSTAINED_TARGETS,
    presets: &[
        ("Woodwind Choir", &[]),
        ("Swell Woodwinds", &[("layers", 1.0), ("attack", 0.2), ("release", 0.8), ("dynamics", 40.0)]),
        ("Staccato Woodwinds", &[("articulation", 2.0), ("dynamics", 75.0)]),
        ("Flute", &[("instrument", 1.0), ("articulation", 1.0), ("dynamics", 70.0)]),
        ("Piccolo", &[("instrument", 2.0), ("dynamics", 70.0)]),
        ("Oboe", &[("instrument", 3.0), ("articulation", 1.0), ("dynamics", 70.0)]),
        ("Clarinet", &[("instrument", 4.0), ("dynamics", 70.0)]),
        ("Bassoon", &[("instrument", 5.0), ("dynamics", 70.0)]),
    ],
};
