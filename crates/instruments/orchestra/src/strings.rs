//! Strings: VSCO 2's string sections, solo violin, solo contrabass and harp
//! (`strings.sfz`). **Section** picks who plays — Full layers the contrabass,
//! cellos, violas and violins in unison over overlapping ranges (each turned
//! down by how many sound at a key) — and **Articulation** how: sustain (with
//! vibrato), tremolo, pizzicato or spiccato (the harp has one). Sustains and
//! tremolos loop (`loop_sustain`, crossfaded: 0.5 s for sections, 0.25 s solo)
//! while held, then play the recording's own release. Their soft and loud
//! recordings crossfade by velocity at note-on, or — **Layers** set to Mod
//! wheel — by the mod wheel, live while notes are held (soft at rest, loud
//! fully up; velocity then only sets the level, through Dynamics). Expression is a control (so it can be mapped to a pedal or the
//! mod wheel) and CC 11 too; the two multiply.

use crate::vsco;
use anyhow::{Context, Result};
use live_keys_instrument::{Control, DownloadProgress};
use live_keys_sfz::{ControlTarget, Instrument, Preload};
use std::path::Path;

/// Stable name of this instrument (front-ends derive their ids from it).
pub const ID: &str = "strings";
pub const NAME: &str = "Strings";

/// The SFZ; its samples resolve against the VSCO sample folder.
pub const SFZ: &str = include_str!("../strings.sfz");
/// `<sha256>  <path>` per sample it plays.
const MANIFEST: &str = include_str!("../strings.sha256");

/// Polyphony: a Full note is up to three sections, two velocity layers each
/// while they crossfade, and released notes ring on.
pub const VOICES: usize = 256;

/// Roughly what's downloaded, and what it takes on disk.
pub const DOWNLOAD_MB: u32 = 700;
pub const INSTALLED_MB: u32 = 700;

const SOUND: &str = "Sound";
const SHAPE: &str = "Shape";

pub const SECTIONS: &[&str] = &["Full", "Violins", "Violas", "Cellos", "Contrabass", "Solo violin", "Harp"];
pub const ARTICULATIONS: &[&str] = &["Sustain", "Tremolo", "Pizzicato", "Spiccato"];
/// What picks between a sustain's soft and loud recordings.
pub const LAYERS: &[&str] = &["Velocity", "Mod wheel"];

/// The controls; [`TARGETS`] says what each drives in `strings.sfz`.
pub const CONTROLS: [Control; 10] = [
    Control::choice("section", "Section", SECTIONS, 0).in_group(SOUND),
    Control::choice("articulation", "Articulation", ARTICULATIONS, 0).in_group(SOUND),
    Control::new("dynamics", "Dynamics", (0.0, 100.0, 60.0), "%").in_group(SHAPE),
    Control::new("brightness", "Brightness", (-12.0, 12.0, 0.0), "dB").in_group(SOUND),
    Control::new("attack", "Attack", (0.0, 2.0, 0.0), "s").in_group(SHAPE),
    Control::new("release", "Release", (0.0, 3.0, 0.75), "s").in_group(SHAPE),
    Control::new("width", "Stereo width", (0.0, 100.0, 100.0), "%").in_group(SOUND),
    Control::new("tune", "Tune", (-100.0, 100.0, 0.0), "ct").in_group(SOUND),
    Control::new("expression", "Expression", (0.0, 100.0, 100.0), "%").in_group(SHAPE),
    Control::choice("layers", "Layers", LAYERS, 0).in_group(SHAPE),
];

/// What each of [`CONTROLS`] drives, in the same order: controllers beyond
/// MIDI's, so a keyboard's knobs can't move them.
pub const TARGETS: [ControlTarget; 10] = [
    ControlTarget::Cc(200),
    ControlTarget::Cc(201),
    ControlTarget::Cc(202),
    ControlTarget::Cc(203),
    ControlTarget::Cc(206),
    ControlTarget::Cc(207),
    ControlTarget::Cc(205),
    ControlTarget::Cc(204),
    ControlTarget::Cc(208),
    ControlTarget::Cc(209),
];

/// Shipped presets: a name and the controls that differ from their defaults.
pub const PRESETS: &[(&str, &[(&str, f32)])] = &[
    ("String Section", &[]),
    ("Slow Strings", &[("attack", 0.6), ("release", 1.8), ("brightness", -3.0), ("dynamics", 40.0)]),
    ("Swell Strings", &[("layers", 1.0), ("attack", 0.3), ("release", 1.2), ("dynamics", 40.0)]),
    ("Tremolo Strings", &[("articulation", 1.0)]),
    ("Pizzicato Strings", &[("articulation", 2.0), ("dynamics", 75.0)]),
    ("Spiccato Strings", &[("articulation", 3.0), ("dynamics", 75.0)]),
    ("Cellos", &[("section", 3.0), ("release", 1.2)]),
    ("Solo Violin", &[("section", 5.0), ("dynamics", 75.0)]),
    ("Harp", &[("section", 6.0), ("dynamics", 75.0)]),
];

/// How many files an install writes.
pub fn file_count() -> u32 {
    vsco::files(MANIFEST).count() as u32
}

/// Whether every sample is in `dir`.
pub fn is_installed(dir: &Path) -> bool {
    vsco::is_installed(dir, MANIFEST)
}

/// Downloads the samples `dir` lacks.
pub fn install(dir: &Path, progress: &DownloadProgress) -> Result<()> {
    vsco::install(dir, MANIFEST, progress)
}

/// Loads the strings from the VSCO sample folder: streaming their samples
/// (`Preload::default()`), or whole for offline rendering.
pub fn load(sample_dir: &Path, preload: Preload) -> Result<Instrument> {
    if !is_installed(sample_dir) {
        anyhow::bail!("the strings' samples (VSCO 2) aren't installed (expected in {})", sample_dir.display());
    }
    Instrument::from_sfz_with(SFZ, Some(sample_dir), preload).context("loading the strings")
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
    }

    #[test]
    fn sfz_plays_only_listed_samples_and_its_defaults_match_the_controls() {
        let sections = live_keys_sfz::parse::parse_str(SFZ, None).unwrap();
        let listed: std::collections::HashSet<&str> = vsco::files(MANIFEST).map(|(path, _)| path).collect();
        let mut played = std::collections::HashSet::new();
        for section in &sections {
            for (opcode, value) in &section.opcodes {
                if opcode == "sample" {
                    assert!(listed.contains(value.as_str()), "{value} isn't in the manifest");
                    played.insert(value.as_str());
                }
            }
        }
        assert_eq!(played.len(), listed.len(), "the manifest lists samples nothing plays");
        // Without samples no regions load, but the <control> header is read.
        let instrument = Instrument::from_sfz(SFZ, None).unwrap();
        for (control, target) in CONTROLS.iter().zip(TARGETS) {
            let ControlTarget::Cc(cc) = target else { unreachable!() };
            let expected = control.normalized(control.default);
            assert!((instrument.initial_cc(cc) - expected).abs() < 1e-6, "{}", control.symbol);
        }
    }

    /// Each choice's value lands in its own `locc`/`hicc` range in the SFZ.
    #[test]
    fn choices_select_their_regions() {
        for (index, choices) in [(0, SECTIONS), (1, ARTICULATIONS), (9, LAYERS)] {
            let control = &CONTROLS[index];
            let ControlTarget::Cc(cc) = TARGETS[index] else { unreachable!() };
            let ranges: Vec<(f32, f32)> = SFZ
                .lines()
                .filter_map(|line| {
                    let lo = line.split(&format!("locc{cc}=")).nth(1)?.split(' ').next()?.parse().ok()?;
                    let hi = line.split(&format!("hicc{cc}=")).nth(1)?.split(' ').next()?.parse().ok()?;
                    Some((lo, hi))
                })
                .collect();
            for choice in 0..choices.len() {
                let value = control.normalized(choice as f32) * 127.0;
                let matching: std::collections::HashSet<_> =
                    ranges.iter().filter(|(lo, hi)| (*lo..=*hi).contains(&value)).map(|r| format!("{r:?}")).collect();
                assert_eq!(matching.len(), 1, "{}: choice {choice} ({value}) matches {matching:?}", control.symbol);
            }
        }
    }
}
