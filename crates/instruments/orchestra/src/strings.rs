//! Strings: VSCO 2's string sections, solo violin, solo contrabass and harp
//! (`strings.sfz`, from `gen/strings.py`). **Section** picks who plays — Full
//! layers the contrabass, cellos, violas and violins in unison over
//! overlapping ranges (each turned down by how many sound at a key) — and
//! **Articulation** how: sustain (with vibrato), tremolo, pizzicato or
//! spiccato (the harp has one). Sustains and tremolos loop (`loop_sustain`,
//! crossfaded: 0.5 s for sections, 0.25 s solo) while held, then play the
//! recording's own release. Their soft and loud recordings crossfade by
//! velocity at note-on, or — **Layers** set to Mod wheel — by the mod wheel,
//! live while notes are held (soft at rest, loud fully up; velocity then only
//! sets the level, through Dynamics). Expression is a control (so it can be
//! mapped to a pedal) and CC 11 too; the two multiply.

use crate::family::{self, Family};
use live_keys_instrument::Control;

pub const SECTIONS: &[&str] = &["Full", "Violins", "Violas", "Cellos", "Contrabass", "Solo violin", "Harp"];
pub const ARTICULATIONS: &[&str] = &["Sustain", "Tremolo", "Pizzicato", "Spiccato"];

const CONTROLS: [Control; 10] = family::sustained_controls(Control::choice("section", "Section", SECTIONS, 0), ARTICULATIONS, 0.75);

pub const FAMILY: Family = Family {
    id: "strings",
    name: "Strings",
    sfz: include_str!("../strings.sfz"),
    manifest: include_str!("../strings.sha256"),
    sample_set: "VSCO 2 Community Edition",
    licence: "CC0",
    credit: "VSCO 2 Community Edition by Versilian Studios (CC0)",
    // A Full note is up to three sections, two velocity layers each while they
    // crossfade, and released notes ring on.
    voices: 256,
    download_mb: 700,
    installed_mb: 700,
    controls: &CONTROLS,
    targets: &family::SUSTAINED_TARGETS,
    presets: &[
        ("String Section", &[]),
        ("Slow Strings", &[("attack", 0.6), ("release", 1.8), ("brightness", -3.0), ("dynamics", 40.0)]),
        ("Swell Strings", &[("layers", 1.0), ("attack", 0.3), ("release", 1.2), ("dynamics", 40.0)]),
        ("Tremolo Strings", &[("articulation", 1.0)]),
        ("Pizzicato Strings", &[("articulation", 2.0), ("dynamics", 75.0)]),
        ("Spiccato Strings", &[("articulation", 3.0), ("dynamics", 75.0)]),
        ("Cellos", &[("section", 3.0), ("release", 1.2)]),
        ("Solo Violin", &[("section", 5.0), ("dynamics", 75.0)]),
        ("Harp", &[("section", 6.0), ("dynamics", 75.0)]),
    ],
};
