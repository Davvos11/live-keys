use std::path::PathBuf;

use anyhow::{Context, Result};
use live_keys_engine::{MidiFilter, list_midi_ports, midi_device_name};
use serde::{Deserialize, Serialize};

use crate::migrate::Format;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppConfig {
    /// The audio output's id (`live_keys_engine::list_outputs`); `None` for
    /// the system default.
    pub audio_device: Option<String>,
    /// The MIDI inputs slots can listen to, in order; never empty after [`load`].
    #[serde(default)]
    pub midi_inputs: Vec<MidiInputConfig>,
    #[serde(default)]
    pub extra_plugin_dirs: Vec<PathBuf>,
    /// Live-tab slots, indexed by slot. Empty in a new config; callers pad it.
    #[serde(default)]
    pub slots: Vec<SlotConfig>,
    /// `PluginInfo::id`s pinned to the top of the plugin picker.
    #[serde(default)]
    pub pinned_plugins: Vec<String>,
    /// `PresetInfo::id`s of favourite presets, listed first in a parameter
    /// window's preset browser. Unique across plugins (a preset URI or file path).
    #[serde(default)]
    pub pinned_presets: Vec<String>,
    /// The master output's volume in dB (at or below [`MIN_VOLUME_DB`]:
    /// silent), and whether it's muted.
    #[serde(default)]
    pub master_volume_db: f32,
    #[serde(default)]
    pub master_muted: bool,
    /// Semitones added to every slot's notes, on top of the slot's own
    /// transposition.
    #[serde(default)]
    pub master_transpose: i8,
    #[serde(default)]
    pub metronome: crate::metronome::MetronomeConfig,
    #[serde(default)]
    pub surfaces: SurfacesConfig,
    /// The selected slot (what "the selected slot" mappings drive).
    #[serde(default)]
    pub selected_slot: usize,
    /// Whether the main window was fullscreen; it opens that way next time.
    #[serde(default)]
    pub fullscreen: bool,
    /// The "Sounds and plugins" rows (sample sets' and curated plugins' ids)
    /// the first-start popup is done with: all it listed, once dismissed with
    /// "Don't show this again" or once "Download selected" started from it. It
    /// shows again at start only for a row not in here and not installed (one
    /// an update added), listing only those.
    pub sounds_popup_seen: Vec<String>,
    /// The master limiter and the boost in front of it.
    pub limiter: LimiterConfig,
    pub appearance: AppearanceConfig,
}

/// The master output's limiter (see `Engine::set_limiter`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LimiterConfig {
    pub enabled: bool,
    /// The gain in front of it, dB, 0 to [`MAX_BOOST_DB`].
    pub boost_db: f32,
    /// Its look-ahead (and latency), ms, [`MIN_LOOKAHEAD_MS`] to [`MAX_LOOKAHEAD_MS`].
    pub lookahead_ms: f32,
}

impl Default for LimiterConfig {
    fn default() -> Self {
        Self { enabled: true, boost_db: 0.0, lookahead_ms: DEFAULT_LOOKAHEAD_MS }
    }
}

impl LimiterConfig {
    /// [`LimiterConfig::boost_db`] as a linear gain.
    pub fn boost(&self) -> f32 {
        10f32.powf(self.boost_db.clamp(0.0, MAX_BOOST_DB) / 20.0)
    }

    /// [`LimiterConfig::lookahead_ms`] in seconds, within the range.
    pub fn lookahead(&self) -> f64 {
        f64::from(self.lookahead_ms.clamp(MIN_LOOKAHEAD_MS, MAX_LOOKAHEAD_MS)) / 1000.0
    }
}

pub const DEFAULT_LOOKAHEAD_MS: f32 = (live_keys_engine::LIMITER_DEFAULT_LOOKAHEAD_SECONDS * 1000.0) as f32;
pub const MIN_LOOKAHEAD_MS: f32 = (live_keys_engine::LIMITER_MIN_LOOKAHEAD_SECONDS * 1000.0) as f32;
pub const MAX_LOOKAHEAD_MS: f32 = (live_keys_engine::LIMITER_MAX_LOOKAHEAD_SECONDS * 1000.0) as f32;

/// Most the limiter's boost goes up to, dB.
pub const MAX_BOOST_DB: f32 = 12.0;

/// How the app looks, where it doesn't follow the system.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppearanceConfig {
    pub color_scheme: ColorSchemeChoice,
    /// The accent colour as `#rrggbb`, or `None` for the system's.
    pub accent: Option<String>,
    /// How the slots' and the master's level meters look.
    pub slot_meter: SlotMeterStyle,
    pub master_meter: MasterMeterStyle,
    /// How long a meter's clip light stays lit after the clipping stops,
    /// seconds; `None`: until it's clicked.
    pub clip_hold_seconds: Option<f32>,
}

impl Default for AppearanceConfig {
    fn default() -> Self {
        Self {
            color_scheme: ColorSchemeChoice::default(),
            accent: None,
            slot_meter: SlotMeterStyle::default(),
            master_meter: MasterMeterStyle::default(),
            clip_hold_seconds: Some(DEFAULT_CLIP_HOLD_SECONDS),
        }
    }
}

/// The clip lights' hold Settings offers (`None`: until clicked), and the default.
pub const CLIP_HOLD_CHOICES: [Option<f32>; 4] = [Some(2.0), Some(5.0), Some(10.0), None];
pub const DEFAULT_CLIP_HOLD_SECONDS: f32 = 5.0;

/// A slot's level meter (the Slint `SlotMeterStyle`, in its order).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SlotMeterStyle {
    /// LEDs around the volume knob, the clip LED in the gap at the bottom.
    #[default]
    Ring,
    /// A continuous arc around the volume knob.
    Halo,
    /// Thin left and right bars with a scale and the highest peak in dB, top left.
    Bar,
    /// A line along the header's bottom edge.
    Edge,
    /// Left and right bars along the header's right edge.
    Vertical,
}

/// The master's level meter (the Slint `MasterMeterStyle`, in its order).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MasterMeterStyle {
    /// Rows of LEDs, as on a mixing desk.
    Ladder,
    /// The volume as a knob with an LED ring; the boost knob's ring shows the
    /// limiter's reduction.
    #[default]
    Ring,
    /// As `Ring`, with continuous arcs.
    Halo,
    /// Thin left and right bars with a scale and the highest peak in dB.
    Bar,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ColorSchemeChoice {
    /// The system's dark or light.
    #[default]
    System,
    Dark,
    Light,
}

impl AppearanceConfig {
    /// [`AppearanceConfig::accent`] as a colour, if it's set and reads as one.
    pub fn accent_color(&self) -> Option<(u8, u8, u8)> {
        let hex = self.accent.as_deref()?.strip_prefix('#')?;
        if hex.len() != 6 {
            return None;
        }
        let channel = |at: usize| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok();
        Some((channel(0)?, channel(2)?, channel(4)?))
    }
}

/// The control surfaces panel.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SurfacesConfig {
    /// The MIDI devices shown, in order — by `midi_device_name`, or for a
    /// surface spanning several ports, the device they make
    /// (`Library::device_of`); `None` until the user picks: then every device
    /// plugged in that has a known surface.
    pub devices: Option<Vec<String>>,
    /// Collapsed to one row by the user.
    pub collapsed: bool,
    /// MIDI-learn mappings kept in every scene.
    pub mappings: Vec<crate::mappings::GlobalMapping>,
    /// Settings of surface controls that have any, by `surface/label`
    /// (`ControlRef::key`).
    pub controls: std::collections::BTreeMap<String, crate::mappings::ControlSettings>,
    /// Per device, the variant of each page with variants that isn't on its
    /// first (a keyboard's preset), by page id.
    pub variants: std::collections::BTreeMap<String, std::collections::BTreeMap<String, usize>>,
    /// The surfaces' default mappings installed so far, each as
    /// `<surface id>/<its JSON>`: they're the user's from then on.
    pub defaults_installed: Vec<String>,
    /// Devices whose surface's driver the user switched off (a keyboard left
    /// in its own mode rather than DAW mode).
    pub without_driver: Vec<String>,
}

impl AppConfig {
    /// The master output's volume as a linear gain (muting is apart).
    pub fn master_gain(&self) -> f32 {
        gain(self.master_volume_db)
    }
}

/// Linear gain for `volume_db`: silence at the bottom.
pub fn gain(volume_db: f32) -> f32 {
    if volume_db <= MIN_VOLUME_DB { 0.0 } else { 10f32.powf(volume_db / 20.0) }
}

/// One MIDI input: the devices feeding it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MidiInputConfig {
    /// By `midi_device_name`. Devices not plugged in stay listed and are
    /// connected when they appear.
    pub devices: Vec<String>,
}

/// One Live-tab slot's saved setup.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SlotConfig {
    /// Which MIDI inputs (bit `n` = `AppConfig::midi_inputs[n]`) it listens to.
    pub midi_inputs: u32,
    /// 0-based MIDI channel, or `None` for omni.
    pub midi_channel: Option<u8>,
    pub note_low: u8,
    pub note_high: u8,
    pub velocity_low: u8,
    pub velocity_high: u8,
    /// Output volume in dB; at or below [`MIN_VOLUME_DB`] the slot is muted.
    pub volume_db: f32,
    /// Silenced by its mute button, whatever its volume.
    pub muted: bool,
    /// Semitones added to the notes it plays.
    pub transpose: i8,
}

/// Bottom of the volume fader's range, treated as silence.
pub const MIN_VOLUME_DB: f32 = -60.0;
pub const MAX_VOLUME_DB: f32 = 6.0;
/// The transposition range, in semitones either way.
pub const MAX_TRANSPOSE: i32 = 48;

impl Default for SlotConfig {
    fn default() -> Self {
        let filter = MidiFilter::default();
        Self {
            midi_inputs: 1,
            midi_channel: filter.channel,
            note_low: filter.note_low,
            note_high: filter.note_high,
            velocity_low: filter.velocity_low,
            velocity_high: filter.velocity_high,
            volume_db: 0.0,
            muted: false,
            transpose: filter.transpose,
        }
    }
}

/// A slot's MIDI routing (transposition included), volume and mute: what a scene
/// recalls besides the chain.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SlotRouting {
    pub midi_inputs: u32,
    pub midi_channel: Option<u8>,
    pub note_low: u8,
    pub note_high: u8,
    pub velocity_low: u8,
    pub velocity_high: u8,
    pub volume_db: f32,
    pub muted: bool,
    pub transpose: i8,
}

impl SlotConfig {
    pub fn routing(&self) -> SlotRouting {
        SlotRouting {
            midi_inputs: self.midi_inputs,
            midi_channel: self.midi_channel,
            note_low: self.note_low,
            note_high: self.note_high,
            velocity_low: self.velocity_low,
            velocity_high: self.velocity_high,
            volume_db: self.volume_db,
            muted: self.muted,
            transpose: self.transpose,
        }
    }

    pub fn set_routing(&mut self, routing: SlotRouting) {
        self.midi_inputs = routing.midi_inputs;
        self.midi_channel = routing.midi_channel;
        self.note_low = routing.note_low;
        self.note_high = routing.note_high;
        self.velocity_low = routing.velocity_low;
        self.velocity_high = routing.velocity_high;
        self.volume_db = routing.volume_db;
        self.muted = routing.muted;
        self.transpose = routing.transpose;
    }

    /// The slot's MIDI filter, its transposition plus the master's.
    pub fn filter(&self, master_transpose: i8) -> MidiFilter {
        MidiFilter {
            inputs: self.midi_inputs,
            channel: self.midi_channel,
            note_low: self.note_low,
            note_high: self.note_high,
            velocity_low: self.velocity_low,
            velocity_high: self.velocity_high,
            transpose: self.transpose + master_transpose,
        }
    }

    /// Linear gain for [`SlotConfig::volume_db`] (muting is apart).
    pub fn gain(&self) -> f32 {
        gain(self.volume_db)
    }
}

fn config_path() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join("live-keys").join("config.json"))
}

/// `config.json`, versioned (see `migrate`).
pub const FORMAT: Format = Format { name: "config", migrations: &[add_sounds_popup_seen, add_limiter_and_appearance, add_lookahead_and_meter_styles, add_clip_hold, audio_device_by_id] };

/// Version 2 remembers which rows the first-start popup is done with: none yet.
fn add_sounds_popup_seen(json: &mut serde_json::Value) -> Result<()> {
    json.as_object_mut().context("not an object")?.insert("sounds_popup_seen".into(), serde_json::Value::Array(Vec::new()));
    Ok(())
}

/// Version 3 has the master limiter (on, no boost: the volume stays as it
/// was, only overs are caught) and appearance settings (following the system).
fn add_limiter_and_appearance(json: &mut serde_json::Value) -> Result<()> {
    let object = json.as_object_mut().context("not an object")?;
    object.insert("limiter".into(), serde_json::json!({ "enabled": true, "boost_db": 0.0 }));
    object.insert("appearance".into(), serde_json::json!({ "color_scheme": "system", "accent": null }));
    Ok(())
}

/// Version 4 has the limiter's look-ahead (1 ms, as before) and the meters'
/// styles (the defaults).
fn add_lookahead_and_meter_styles(json: &mut serde_json::Value) -> Result<()> {
    let object = json.as_object_mut().context("not an object")?;
    object
        .get_mut("limiter")
        .and_then(|limiter| limiter.as_object_mut())
        .context("no limiter")?
        .insert("lookahead_ms".into(), serde_json::json!(1.0));
    let appearance = object.get_mut("appearance").and_then(|appearance| appearance.as_object_mut()).context("no appearance")?;
    appearance.insert("slot_meter".into(), serde_json::json!("ring"));
    appearance.insert("master_meter".into(), serde_json::json!("ring"));
    Ok(())
}

/// Version 5 lets clip lights go off by themselves, after 5 s.
fn add_clip_hold(json: &mut serde_json::Value) -> Result<()> {
    json.as_object_mut()
        .context("not an object")?
        .get_mut("appearance")
        .and_then(|appearance| appearance.as_object_mut())
        .context("no appearance")?
        .insert("clip_hold_seconds".into(), serde_json::json!(DEFAULT_CLIP_HOLD_SECONDS));
    Ok(())
}

/// Version 6 saves the audio output by its id (`live_keys_engine::list_outputs`)
/// instead of its name. The servers' names map to their ids, though under
/// PipeWire PipeWire's own is the system default and the Pulse and JACK ones
/// aren't offered any more; a sound card's name says nothing of its ALSA id,
/// so a card goes back to the system default (choose it again).
fn audio_device_by_id(json: &mut serde_json::Value) -> Result<()> {
    let object = json.as_object_mut().context("not an object")?;
    let id = match object.get("audio_device").and_then(|device| device.as_str()) {
        None => None,
        Some("PulseAudio Sound Server") => Some("pulse"),
        Some("JACK Audio Connection Kit") => Some("jack"),
        Some(_) => None,
    };
    object.insert("audio_device".into(), id.map_or(serde_json::Value::Null, |id| id.into()));
    Ok(())
}

/// Loads the saved config (upgraded if it's from an older version), or a default
/// (empty) one if none exists yet. One that can't be read is kept beside it as
/// `config.json.unreadable`, since the next save replaces it.
pub fn load() -> AppConfig {
    let mut config = config_path().and_then(read).unwrap_or_default();
    if config.midi_inputs.is_empty() {
        // First run: every device plugged in now, so a keyboard works right away.
        let devices = list_midi_ports()
            .unwrap_or_default()
            .iter()
            .filter(|port| !port.starts_with("Midi Through"))
            .map(|port| midi_device_name(port).to_string())
            .collect();
        config.midi_inputs.push(MidiInputConfig { devices });
    }
    config
}

fn read(path: PathBuf) -> Option<AppConfig> {
    let text = std::fs::read_to_string(&path).ok()?;
    match FORMAT.read(&text) {
        Ok(config) => Some(config),
        Err(err) => {
            let kept = path.with_extension("json.unreadable");
            log::error!("ignoring {}: {err:#}; kept as {}", path.display(), kept.display());
            if let Err(err) = std::fs::rename(&path, &kept) {
                log::error!("keeping {}: {err}", path.display());
            }
            None
        }
    }
}

pub fn save(config: &AppConfig) -> Result<()> {
    let path = config_path().context("could not determine the OS config directory")?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, FORMAT.write(config)?)?;
    Ok(())
}
