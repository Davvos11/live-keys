//! Saxophones: Karoryfer's Weresax (alto) and Bear Sax (baritone, a 1926
//! Conn), and VCSL's tenor (`saxophones.sfz`, from `gen/saxophones.py`).
//! **Instrument** picks who plays — Section layers baritone, tenor and alto in
//! unison over overlapping ranges — and **Articulation** how: sustain, vibrato
//! (the sustains with a delayed pitch LFO) or staccato (the alto has none and
//! plays its long notes, cut at release). Sustains loop while held (crossfaded
//! 0.25 s); Layers, Expression and the rest work as in the strings.

use crate::family::{self, Family};
use live_keys_instrument::Control;

pub const INSTRUMENTS: &[&str] = &["Section", "Alto", "Tenor", "Baritone"];
pub const ARTICULATIONS: &[&str] = &["Sustain", "Vibrato", "Staccato"];

const CONTROLS: [Control; 10] = family::sustained_controls(Control::choice("instrument", "Instrument", INSTRUMENTS, 0), ARTICULATIONS, 0.4);

pub const FAMILY: Family = Family {
    id: "saxophones",
    name: "Saxophones",
    sfz: include_str!("../saxophones.sfz"),
    manifest: include_str!("../saxophones.sha256"),
    sample_set: "Weresax, Bear Sax and the Versilian Community Sample Library",
    licence: "CC0",
    credit: "Weresax and Bear Sax by Karoryfer Samples, Versilian Community Sample Library by Versilian Studios (all CC0)",
    // A Section note is up to three saxophones, two layers each while they
    // crossfade; staccatos ring on after the key.
    voices: 192,
    download_mb: 290,
    installed_mb: 290,
    controls: &CONTROLS,
    targets: &family::SUSTAINED_TARGETS,
    presets: &[
        ("Sax Section", &[]),
        ("Swell Saxes", &[("layers", 1.0), ("attack", 0.15), ("release", 0.6), ("dynamics", 40.0)]),
        ("Staccato Saxes", &[("articulation", 2.0), ("dynamics", 75.0)]),
        ("Alto Sax", &[("instrument", 1.0), ("articulation", 1.0), ("dynamics", 70.0)]),
        ("Tenor Sax", &[("instrument", 2.0), ("articulation", 1.0), ("dynamics", 70.0)]),
        ("Baritone Sax", &[("instrument", 3.0), ("dynamics", 70.0)]),
    ],
};
