//! live-keys' own instruments, as plugins of the built-in format
//! (`PluginFormat::Builtin`): the front-end that wraps an instrument core in a
//! [`HostedPlugin`], with presets. A core is an [`Engine`] with its
//! [`Control`]s (`live-keys-instrument`); what makes the sound is the core's
//! own ([`Core`]): an SFZ instrument (`live-keys-piano`, `live-keys-orchestra`)
//! or a model (`live-keys-epiano`).
//!
//! - **Ids**: [`ID_PREFIX`] + the core's id (`builtin:piano`).
//! - **Parameters**: the core's controls, in order: id = index, symbol = the
//!   control's symbol, values in the control's own range.
//! - **Presets**: the core's shipped presets, plus user presets as files in the
//!   core's state format (`live_keys_instrument`) under
//!   `<data dir>/live-keys/presets/<core id>/<name>.lkpreset`. State files
//!   (slot presets, the session) are the same format.
//! - **Samples**: an SFZ core loads its own; an instrument is loaded once and
//!   shared by every instance while any is alive.

use anyhow::{Context, Result, bail};
use live_keys_core::{HostedPlugin, MidiEvent, ParamChoice, ParamInfo, ParamKind, PluginFormat, PluginInfo, PluginKind, PresetInfo};
use live_keys_instrument::{Control, Engine};
use live_keys_sfz::{ControlTarget, Instrument, Preload, SfzEngine, Synth};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};

pub const ID_PREFIX: &str = "builtin:";
/// The extension of a state file ([`BuiltinHost::save_file`]).
pub const STATE_FILE_EXTENSION: &str = "lkstate";
const PRESET_EXTENSION: &str = "lkpreset";
/// Preset ids: a shipped preset's name, or a user preset's file.
const SHIPPED: &str = "shipped\t";
const FILE: &str = "file\t";

/// One of our instruments, as the host sees it.
struct Definition {
    /// The core's id; the plugin id is [`ID_PREFIX`] + this.
    id: &'static str,
    name: &'static str,
    controls: &'static [Control],
    presets: &'static [(&'static str, &'static [(&'static str, f32)])],
    core: Core,
}

/// What makes a definition's sound.
enum Core {
    /// An SFZ instrument: control `i` drives `targets[i]`.
    Sfz {
        targets: &'static [ControlTarget],
        voices: usize,
        load: fn(Preload) -> Result<Instrument>,
        /// The samples it downloads, if any.
        samples: Option<SampleSet>,
    },
    /// A model: nothing to load, an engine made at the sample rate.
    Modelled { new: fn(f32) -> Box<dyn Engine> },
}

/// A downloadable sample set.
struct SampleSet {
    name: &'static str,
    /// Its licences, short ("CC0"), for a one-line summary beside the name.
    licence: &'static str,
    /// What installing into a folder takes, given what's there already, and
    /// who made what it downloads.
    size: fn(&Path) -> Size,
    dir: fn() -> Option<PathBuf>,
    is_installed: fn(&Path) -> bool,
    install: fn(&Path, &DownloadProgress) -> Result<()>,
    /// Deletes exactly its files (and the folders that leaves empty).
    remove: fn(&Path) -> Result<()>,
}

/// An orchestral family's definition (`live_keys_orchestra::$family::FAMILY`).
macro_rules! orchestral {
    ($family:ident) => {{
        use live_keys_orchestra::$family::FAMILY;
        Definition {
            id: FAMILY.id,
            name: FAMILY.name,
            controls: FAMILY.controls,
            presets: FAMILY.presets,
            core: Core::Sfz {
                targets: FAMILY.targets,
                voices: FAMILY.voices,
                load: |preload| {
                    let dir = live_keys_orchestra::samples::default_sample_dir().context("no data folder to find the samples in")?;
                    FAMILY.load(&dir, preload)
                },
                samples: Some(SampleSet {
                    name: FAMILY.sample_set,
                    licence: FAMILY.licence,
                    size: |dir| {
                        // In proportion to the files missing (a set grown by
                        // an update, files deleted by hand); the whole set's
                        // once installed.
                        let files = FAMILY.file_count();
                        let missing = match FAMILY.missing_count(dir) {
                            0 => files,
                            missing => missing,
                        };
                        let part = |mb: u32| (u64::from(mb) * u64::from(missing)).div_ceil(u64::from(files.max(1))).max(1) as u32;
                        Size {
                            download_mb: part(FAMILY.download_mb),
                            installed_mb: part(FAMILY.installed_mb),
                            files,
                            credit: FAMILY.credit,
                        }
                    },
                    dir: live_keys_orchestra::samples::default_sample_dir,
                    is_installed: |dir| FAMILY.is_installed(dir),
                    install: |dir, progress| FAMILY.install(dir, progress),
                    remove: |dir| FAMILY.remove(dir),
                }),
            },
        }
    }};
}

const DEFINITIONS: &[Definition] = &[Definition {
    id: live_keys_piano::ID,
    name: live_keys_piano::NAME,
    controls: &live_keys_piano::CONTROLS,
    presets: live_keys_piano::PRESETS,
    core: Core::Sfz {
        targets: &live_keys_piano::TARGETS,
        voices: live_keys_piano::VOICES,
        load: load_piano,
        samples: Some(SampleSet {
            name: "Salamander Grand Piano and the VCSL upright",
            licence: "CC BY 3.0, CC0",
            size: piano_size,
            dir: live_keys_piano::default_sample_dir,
            is_installed: live_keys_piano::samples::is_installed,
            install: live_keys_piano::samples::install,
            remove: live_keys_piano::samples::remove,
        }),
    },
},
    orchestral!(strings),
    orchestral!(brass),
    orchestral!(woodwinds),
    orchestral!(mallets),
    orchestral!(saxophones),
    orchestral!(bass),
    Definition {
    id: live_keys_epiano::ID,
    name: live_keys_epiano::NAME,
    controls: &live_keys_epiano::CONTROLS,
    presets: live_keys_epiano::PRESETS,
    core: Core::Modelled { new: |rate| Box::new(live_keys_epiano::EPiano::new(rate)) },
}];

/// A sample download's progress: files done, bytes, and a cancel flag.
pub use live_keys_instrument::DownloadProgress;
/// What a running instrument shows a GUI (see [`BuiltinPlugin::monitor`]).
pub use live_keys_instrument::Monitor;

/// What a sample download takes: megabytes downloaded and on disk, files
/// written (counting those already there); who made what it downloads.
struct Size {
    download_mb: u32,
    installed_mb: u32,
    files: u32,
    credit: &'static str,
}

/// A built-in instrument's downloadable samples, and whether they're in.
#[derive(Clone)]
pub struct Samples {
    /// The instrument's plugin id (`builtin:piano`) and name ("Piano").
    pub plugin_id: String,
    pub instrument: &'static str,
    /// The sample set's name, its licences in short ("CC0"), and who made it
    /// under which licence.
    pub name: &'static str,
    pub licence: &'static str,
    pub credit: &'static str,
    /// What installing them takes now (installed: the whole set's size).
    pub download_mb: u32,
    pub installed_mb: u32,
    /// Files an install writes (for progress).
    pub files: u32,
    /// Where they go.
    pub dir: PathBuf,
    /// Whether every file is in place.
    pub installed: bool,
    install: fn(&Path, &DownloadProgress) -> Result<()>,
    remove: fn(&Path) -> Result<()>,
}

impl Samples {
    /// Downloads and installs them. Blocking (minutes): run it on a thread of
    /// its own; `progress` shows how far it is and can cancel it.
    pub fn install(&self, progress: &DownloadProgress) -> Result<()> {
        (self.install)(&self.dir, progress)
    }

    /// Deletes them: exactly the files of this instrument's manifests, then the
    /// folders that leaves empty; nothing else in the samples folder. Never
    /// while an instance of the instrument is alive (it streams from them).
    pub fn remove(&self) -> Result<()> {
        (self.remove)(&self.dir)
    }
}

/// `plugin_id`'s samples, if it's a built-in instrument that downloads them.
/// Checks every file on disk.
pub fn samples(plugin_id: &str) -> Option<Samples> {
    samples_of(definition(plugin_id).ok()?)
}

/// Every built-in instrument's downloadable samples, in the instruments' order.
pub fn sample_sets() -> Vec<Samples> {
    DEFINITIONS.iter().filter_map(samples_of).collect()
}

/// The samples `plugin_id` still needs, if it's a built-in instrument that
/// downloads them and they aren't installed.
pub fn missing_samples(plugin_id: &str) -> Option<Samples> {
    samples(plugin_id).filter(|samples| !samples.installed)
}

fn samples_of(definition: &Definition) -> Option<Samples> {
    let Core::Sfz { samples: Some(set), .. } = &definition.core else {
        return None;
    };
    let dir = (set.dir)()?;
    let size = (set.size)(&dir);
    Some(Samples {
        plugin_id: format!("{ID_PREFIX}{}", definition.id),
        instrument: definition.name,
        name: set.name,
        licence: set.licence,
        credit: size.credit,
        download_mb: size.download_mb,
        installed_mb: size.installed_mb,
        files: size.files,
        installed: (set.is_installed)(&dir),
        dir,
        install: set.install,
        remove: set.remove,
    })
}

/// The piano's download: the upright's alone once the grand's are in (an
/// install from before it had the upright); the whole set once both are.
fn piano_size(dir: &Path) -> Size {
    use live_keys_piano::samples::*;
    if grand_installed(dir) && !is_installed(dir) {
        Size { download_mb: UPRIGHT_MB, installed_mb: UPRIGHT_MB, files: upright_file_count(), credit: UPRIGHT_CREDIT }
    } else {
        Size { download_mb: DOWNLOAD_MB, installed_mb: INSTALLED_MB, files: file_count(), credit: CREDIT }
    }
}

fn load_piano(preload: Preload) -> Result<Instrument> {
    let dir = live_keys_piano::default_sample_dir().context("no data folder to find the samples in")?;
    live_keys_piano::load(&dir, preload)
}

fn definition(plugin_id: &str) -> Result<&'static Definition> {
    let id = plugin_id.strip_prefix(ID_PREFIX).with_context(|| format!("not a built-in plugin: {plugin_id}"))?;
    DEFINITIONS.iter().find(|d| d.id == id).with_context(|| format!("no built-in plugin {plugin_id}"))
}

/// The built-in instruments: listing, loading, presets.
#[derive(Default)]
pub struct BuiltinHost {
    /// Loaded instruments by core id, shared while any instance holds them.
    loaded: Mutex<HashMap<&'static str, Weak<Instrument>>>,
    /// How SFZ cores hold their samples.
    preload: Preload,
}

impl BuiltinHost {
    /// For playing live: SFZ cores stream their samples.
    pub fn new() -> Self {
        Self::default()
    }

    /// For rendering offline, faster than real time, where streaming would fall
    /// behind: SFZ cores load every sample whole.
    pub fn offline() -> Self {
        Self { preload: Preload::Whole, ..Self::default() }
    }

    pub fn list_plugins(&self) -> Vec<PluginInfo> {
        DEFINITIONS
            .iter()
            .map(|d| PluginInfo {
                id: format!("{ID_PREFIX}{}", d.id),
                name: d.name.to_string(),
                format: PluginFormat::Builtin,
                kind: PluginKind::Instrument,
            })
            .collect()
    }

    /// The plugin's parameters: its controls.
    pub fn params(&self, plugin_id: &str) -> Result<Vec<ParamInfo>> {
        Ok(definition(plugin_id)?.controls.iter().enumerate().map(|(i, c)| param_info(i, c)).collect())
    }

    /// A new instance at `sample_rate`, rendering up to `max_block_size` frames a
    /// call, its controls at their defaults. An SFZ core loads its instrument
    /// (samples included) unless another instance already has.
    pub fn instantiate(&self, plugin_id: &str, sample_rate: f64, max_block_size: usize) -> Result<BuiltinPlugin> {
        let definition = definition(plugin_id)?;
        let mut engine: Box<dyn Engine> = match &definition.core {
            Core::Sfz { targets, voices, load, .. } => {
                let instrument = {
                    let mut loaded = self.loaded.lock().unwrap();
                    match loaded.get(definition.id).and_then(Weak::upgrade) {
                        Some(instrument) => instrument,
                        None => {
                            let instrument = Arc::new(load(self.preload)?);
                            loaded.insert(definition.id, Arc::downgrade(&instrument));
                            instrument
                        }
                    }
                };
                let synth = Synth::new(instrument, sample_rate as f32, *voices);
                Box::new(SfzEngine::new(synth, definition.controls, targets))
            }
            Core::Modelled { new } => new(sample_rate as f32),
        };
        for (i, control) in definition.controls.iter().enumerate() {
            engine.set_control(i, control.default);
        }
        Ok(BuiltinPlugin {
            name: definition.name.to_string(),
            engine,
            controls: definition.controls.len(),
            left: vec![0.0; max_block_size],
            right: vec![0.0; max_block_size],
            frames: 0,
        })
    }

    /// Shipped presets first, then the user's (by name).
    pub fn presets(&self, plugin_id: &str) -> Vec<PresetInfo> {
        let Ok(definition) = definition(plugin_id) else { return Vec::new() };
        let mut presets: Vec<PresetInfo> = definition
            .presets
            .iter()
            .map(|(name, _)| PresetInfo { id: format!("{SHIPPED}{name}"), name: name.to_string(), user: false })
            .collect();
        let mut user: Vec<PresetInfo> = user_preset_dir(definition)
            .and_then(|dir| std::fs::read_dir(dir).ok())
            .into_iter()
            .flatten()
            .filter_map(|entry| {
                let path = entry.ok()?.path();
                (path.extension()? == PRESET_EXTENSION).then_some(())?;
                let name = path.file_stem()?.to_string_lossy().into_owned();
                Some(PresetInfo { id: format!("{FILE}{}", path.display()), name, user: true })
            })
            .collect();
        user.sort_by_key(|p| p.name.to_lowercase());
        presets.extend(user);
        presets
    }

    /// A preset's value for every parameter (defaults where it says nothing).
    pub fn preset_values(&self, plugin_id: &str, preset_id: &str) -> Result<Vec<(u32, f32)>> {
        let definition = definition(plugin_id)?;
        if let Some(name) = preset_id.strip_prefix(SHIPPED) {
            let (_, values) = definition.presets.iter().find(|(n, _)| *n == name).context("no such preset")?;
            let values = definition
                .controls
                .iter()
                .map(|c| values.iter().find(|(s, _)| *s == c.symbol).map_or(c.default, |&(_, v)| v));
            return Ok(values.enumerate().map(|(i, v)| (i as u32, v)).collect());
        }
        let path = preset_id.strip_prefix(FILE).context("unknown preset")?;
        self.load_file(plugin_id, Path::new(path))
    }

    /// Saves user preset `name` from `value` (per parameter id), replacing one of
    /// the same name.
    pub fn save_preset(&self, plugin_id: &str, name: &str, value: &dyn Fn(u32) -> f32) -> Result<PresetInfo> {
        let definition = definition(plugin_id)?;
        let name = name.trim();
        if name.is_empty() || name.contains(['/', '\\']) || name.starts_with('.') {
            bail!("not a usable preset name: {name:?}");
        }
        let dir = user_preset_dir(definition).context("no data folder for presets")?;
        std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
        let path = dir.join(format!("{name}.{PRESET_EXTENSION}"));
        self.save_file(plugin_id, &path, value)?;
        Ok(PresetInfo { id: format!("{FILE}{}", path.display()), name: name.to_string(), user: true })
    }

    /// Deletes a user preset (shipped ones can't be).
    pub fn delete_preset(&self, plugin_id: &str, preset_id: &str) -> Result<()> {
        let definition = definition(plugin_id)?;
        let path = PathBuf::from(preset_id.strip_prefix(FILE).context("only user presets can be deleted")?);
        // Only files in the plugin's own preset folder.
        if user_preset_dir(definition).is_none_or(|dir| path.parent() != Some(dir.as_path())) {
            bail!("not one of this plugin's user presets");
        }
        std::fs::remove_file(&path).with_context(|| format!("deleting {}", path.display()))
    }

    /// Writes a state file of `value` (per parameter id).
    pub fn save_file(&self, plugin_id: &str, path: &Path, value: &dyn Fn(u32) -> f32) -> Result<()> {
        let definition = definition(plugin_id)?;
        let text = live_keys_instrument::write_state(definition.controls, |i| value(i as u32));
        std::fs::write(path, text).with_context(|| format!("writing {}", path.display()))
    }

    /// Reads a state file: every parameter's value.
    pub fn load_file(&self, plugin_id: &str, path: &Path) -> Result<Vec<(u32, f32)>> {
        let definition = definition(plugin_id)?;
        let text = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        let values = live_keys_instrument::read_state(definition.controls, &text).with_context(|| format!("in {}", path.display()))?;
        Ok(values.into_iter().enumerate().map(|(i, v)| (i as u32, v)).collect())
    }
}

fn user_preset_dir(definition: &Definition) -> Option<PathBuf> {
    Some(dirs::data_dir()?.join("live-keys").join("presets").join(definition.id))
}

fn param_info(index: usize, control: &Control) -> ParamInfo {
    let choice = !control.choices.is_empty();
    ParamInfo {
        id: index as u32,
        symbol: control.symbol.to_string(),
        name: control.name.to_string(),
        default_value: control.default,
        min_value: control.min,
        max_value: control.max,
        kind: if choice { ParamKind::Choice } else { ParamKind::Continuous },
        steps: 0,
        logarithmic: false,
        unit: control.unit.to_string(),
        group: control.group.to_string(),
        choices: control
            .choices
            .iter()
            .enumerate()
            .map(|(i, label)| ParamChoice { value: i as f32, label: label.to_string() })
            .collect(),
    }
}

/// A running instance: the core's engine, its controls as parameters.
pub struct BuiltinPlugin {
    name: String,
    engine: Box<dyn Engine>,
    /// How many controls (parameters) it has.
    controls: usize,
    left: Vec<f32>,
    right: Vec<f32>,
    /// Frames the last `process` rendered.
    frames: usize,
}

impl BuiltinPlugin {
    /// What its core shows a GUI while it plays, if anything: take it before
    /// handing the plugin to the audio thread.
    pub fn monitor(&self) -> Option<Arc<Monitor>> {
        self.engine.monitor()
    }
}

impl HostedPlugin for BuiltinPlugin {
    fn name(&self) -> &str {
        &self.name
    }

    fn audio_output_count(&self) -> usize {
        2
    }

    fn audio_input_count(&self) -> usize {
        0
    }

    fn audio_input_mut(&mut self, _channel: usize) -> &mut [f32] {
        &mut []
    }

    fn process(&mut self, midi_in: &[MidiEvent], frames: usize) {
        let frames = frames.min(self.left.len());
        // Render up to each event's frame, then apply it.
        let mut done = 0;
        for event in midi_in {
            let at = (event.frame_offset as usize).min(frames);
            if at > done {
                self.engine.render(&mut self.left[done..at], &mut self.right[done..at]);
                done = at;
            }
            self.engine.midi(event.as_slice());
        }
        if done < frames {
            self.engine.render(&mut self.left[done..frames], &mut self.right[done..frames]);
        }
        self.frames = frames;
    }

    fn audio_output(&self, channel: usize) -> &[f32] {
        let buffer = if channel == 0 { &self.left } else { &self.right };
        &buffer[..self.frames]
    }

    fn set_param(&mut self, id: u32, value: f32) {
        if (id as usize) < self.controls {
            self.engine.set_control(id as usize, value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sfz_cores_have_a_target_per_control() {
        for definition in DEFINITIONS {
            let Core::Sfz { targets, .. } = &definition.core else { continue };
            assert_eq!(targets.len(), definition.controls.len(), "{}", definition.id);
        }
    }

    #[test]
    fn shipped_preset_values_cover_every_parameter() {
        let host = BuiltinHost::new();
        let id = format!("{ID_PREFIX}{}", live_keys_piano::ID);
        let presets = host.presets(&id);
        assert!(presets.len() >= live_keys_piano::PRESETS.len());
        let params = host.params(&id).unwrap();
        let values = host.preset_values(&id, &presets[1].id).unwrap();
        assert_eq!(values.len(), params.len());
        let brightness = params.iter().position(|p| p.symbol == "brightness").unwrap();
        assert_eq!(values[brightness].1, -6.0);
        // Unspecified ones are at their defaults.
        let tune = params.iter().position(|p| p.symbol == "tune").unwrap();
        assert_eq!(values[tune].1, params[tune].default_value);
    }

    #[test]
    fn state_files_round_trip() {
        let host = BuiltinHost::new();
        let id = format!("{ID_PREFIX}{}", live_keys_piano::ID);
        let path = std::env::temp_dir().join(format!("live-keys-builtin-{}.{STATE_FILE_EXTENSION}", std::process::id()));
        host.save_file(&id, &path, &|i| if i == 8 { 1.0 } else { i as f32 }).unwrap();
        let values = host.load_file(&id, &path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(values[1], (1, 1.0));
        assert_eq!(values[8], (8, 1.0));
    }
}
