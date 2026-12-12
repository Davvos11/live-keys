//! live-keys' sampled piano, a grand or an upright (the Piano choice): the
//! Salamander Grand Piano samples (CC BY 3.0, Alexander Holm) and the Versilian
//! Community Sample Library's Knight upright (CC0), played by the SFZ engine
//! through our own SFZ (`salamander.sfz`, adapted from sfzinstruments', then
//! `upright.sfz`, generated from VCSL's by `gen/upright.py`; see their headers),
//! with the controls a panel shows ([`CONTROLS`], driving [`TARGETS`]) and
//! shipped presets ([`PRESETS`]). String resonance and Tuning are the grand's.
//!
//! No host code: a front-end (live-keys' built-in one, a standalone plugin later)
//! loads the instrument and wraps a `Synth` of it in an `SfzEngine`.
//!
//! The samples aren't part of the build: they're downloaded into
//! [`default_sample_dir`] (a copy of sfzinstruments/SalamanderGrandPiano) and the
//! `vcsl/` folder beside it by [`samples::install`].

pub mod samples;

use anyhow::{Context, Result};
use live_keys_instrument::Control;
use live_keys_sfz::{ControlTarget, Instrument, Preload};
use std::path::{Path, PathBuf};

/// Stable name of this instrument (front-ends derive their ids from it).
pub const ID: &str = "piano";
pub const NAME: &str = "Piano";

/// The piano's SFZ; its includes and samples resolve against the sample folder.
pub const SFZ: &str = concat!(include_str!("../salamander.sfz"), include_str!("../upright.sfz"));

/// Polyphony: notes, release noises and resonances, pedal noises.
pub const VOICES: usize = 256;

const SOUND: &str = "Sound";
const NOISE: &str = "Noises and resonance";

/// The controls; [`TARGETS`] says what each drives in `salamander.sfz`.
pub const CONTROLS: [Control; 10] = [
    Control::choice("piano", "Piano", &["Grand", "Upright"], 0).in_group(SOUND),
    Control::new("dynamics", "Dynamics", (0.0, 100.0, 73.0), "%").in_group(SOUND),
    Control::new("brightness", "Brightness", (-12.0, 12.0, 0.0), "dB").in_group(SOUND),
    Control::new("release", "Release", (0.0, 2.0, 1.0), "s").in_group(SOUND),
    Control::new("resonance", "String resonance", (0.0, 200.0, 100.0), "%").in_group(NOISE),
    Control::new("key_noise", "Key noise", (0.0, 200.0, 100.0), "%").in_group(NOISE),
    Control::new("pedal_noise", "Pedal noise", (0.0, 200.0, 100.0), "%").in_group(NOISE),
    Control::new("width", "Stereo width", (0.0, 100.0, 100.0), "%").in_group(SOUND),
    Control::new("tune", "Tune", (-100.0, 100.0, 0.0), "ct").in_group(SOUND),
    Control::choice("tuning", "Tuning", &["Natural", "Retuned"], 0).in_group(SOUND),
];

/// What each of [`CONTROLS`] drives, in the same order: an SFZ controller of
/// `salamander.sfz`, or its keyswitch.
pub const TARGETS: [ControlTarget; 10] = [
    // $MODEL (beyond MIDI's controllers, so no knob switches it): the grand's
    // regions below 64, the upright's above
    ControlTarget::Cc(200),
    ControlTarget::Cc(99),
    ControlTarget::Cc(23),
    ControlTarget::Cc(72),
    ControlTarget::Cc(20),
    ControlTarget::Cc(21),
    ControlTarget::Cc(22),
    ControlTarget::Cc(25),
    ControlTarget::Cc(24),
    // $NATURAL (C0) and $RETUNED (C#0)
    ControlTarget::Keyswitch(&[12, 13]),
];

/// Shipped presets: a name and the controls that differ from their defaults.
pub const PRESETS: &[(&str, &[(&str, f32)])] = &[
    ("Concert Grand", &[]),
    ("Soft and Warm", &[("brightness", -6.0), ("dynamics", 85.0), ("resonance", 130.0), ("key_noise", 60.0), ("release", 1.4)]),
    ("Bright Pop", &[("brightness", 6.0), ("dynamics", 55.0), ("resonance", 80.0), ("width", 80.0)]),
    ("Felt", &[("brightness", -11.0), ("dynamics", 90.0), ("key_noise", 160.0), ("pedal_noise", 150.0), ("release", 0.6)]),
    ("Retuned", &[("tuning", 1.0)]),
    ("Upright", &[("piano", 1.0)]),
    ("Warm Upright", &[("piano", 1.0), ("brightness", -5.0), ("dynamics", 85.0), ("release", 1.3)]),
    ("Bright Upright", &[("piano", 1.0), ("brightness", 5.0), ("dynamics", 60.0), ("width", 80.0)]),
];

/// Where the samples are downloaded: `<data dir>/live-keys/samples/salamander/`.
pub fn default_sample_dir() -> Option<PathBuf> {
    Some(dirs::data_dir()?.join("live-keys").join("samples").join("salamander"))
}

/// Loads the piano from the Salamander sample folder: streaming its samples
/// (`Preload::default()`), or whole for offline rendering.
pub fn load(sample_dir: &Path, preload: Preload) -> Result<Instrument> {
    if !samples::is_installed(sample_dir) {
        anyhow::bail!(
            "the piano's samples aren't installed (expected in {} and vcsl/ beside it)",
            sample_dir.display()
        );
    }
    Instrument::from_sfz_with(SFZ, Some(sample_dir), preload).context("loading the piano")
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
    fn sfz_parses_and_its_controller_defaults_match_the_controls() {
        // Without samples no regions load, but the <control> header is read.
        let sections = live_keys_sfz::parse::parse_str(SFZ, None);
        assert!(sections.is_err(), "includes need the sample folder");
        let dir = std::env::temp_dir().join(format!("live-keys-piano-test-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Data")).unwrap();
        for name in ["tune_nat", "tune_ret", "notes", "str_res", "hammer", "pedal"] {
            std::fs::write(dir.join(format!("Data/{name}.txt")), "").unwrap();
        }
        // The grand's part only: it has the <control> block, and the upright's
        // samples would be missing.
        let instrument = Instrument::from_sfz(include_str!("../salamander.sfz"), Some(&dir));
        std::fs::remove_dir_all(&dir).unwrap();
        let instrument = instrument.unwrap();
        for (control, target) in CONTROLS.iter().zip(TARGETS) {
            if let ControlTarget::Cc(cc) = target {
                let expected = control.normalized(control.default);
                assert!((instrument.initial_cc(cc) - expected).abs() < 1e-6, "{}", control.symbol);
            }
        }
    }
}
