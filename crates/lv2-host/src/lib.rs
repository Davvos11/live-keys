mod control_outputs;
mod inline_display;
mod preset;
mod time_position;
mod worker;

use std::cell::OnceCell;
use std::collections::BTreeSet;
use std::mem::ManuallyDrop;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use live_keys_core::{
    HostedPlugin, MidiEvent, ParamChoice, ParamInfo, ParamKind, PluginFormat, PluginInfo, PluginKind,
    PresetInfo,
};
use livi::event::LV2AtomSequence;

pub use livi;
pub use lv2_raw;
pub use control_outputs::{ControlOutputWatcher, ControlOutputs};
pub use inline_display::{InlineDisplay, InlinePicture, argb32_to_rgba};
use inline_display::QueueDraw;
pub use preset::InstanceRef;
use preset::{PresetWorld, StateFeatures};
use worker::Workers;

/// Capacity, in bytes, of the atom sequence buffer used to hand MIDI events to a
/// plugin each block. Generous enough for a dense chord/arpeggio burst.
const MIDI_EVENT_BUFFER_BYTES: usize = 4096;
/// Upper bound on the size of a single MIDI message written into the atom sequence.
const MAX_MIDI_MESSAGE_BYTES: usize = 32;
/// Most MIDI events read back from a plugin's MIDI output per block.
const MIDI_OUT_CAPACITY: usize = 512;
/// Largest atom body passed between a plugin and its GUI; bigger ones are dropped.
pub const PORT_EVENT_BYTES: usize = 512;
/// Capacity of each direction of a plugin's GUI channel, in events. A GUI asking
/// for the plugin's whole state (setBfree does on opening) gets a burst of them.
const PORT_EVENT_CAPACITY: usize = 512;
/// How long dropping an [`Lv2Plugin`] waits for its GUIs to finish tearing down
/// before leaking the instance instead (see [`GuiLease`]).
const GUI_TEARDOWN_TIMEOUT: Duration = Duration::from_secs(3);

/// Keeps an [`Lv2Plugin`]'s DSP instance alive while held: a GUI hosting thread
/// holds one until its UI is completely torn down, since a UI with
/// `instance-access` can still use the instance while closing (Surge XT's does).
/// Dropping the plugin waits for every lease to go, up to
/// [`GUI_TEARDOWN_TIMEOUT`]; a GUI that doesn't finish by then (a wedged one)
/// gets the instance leaked rather than freed under it.
pub struct GuiLease(#[allow(dead_code)] Arc<()>);

/// Where [`GuiLease`]s for one plugin come from; holding it doesn't keep the
/// plugin alive.
#[derive(Clone)]
pub struct GuiLeases(Weak<()>);

impl GuiLeases {
    /// A lease, unless the plugin is already gone.
    pub fn lease(&self) -> Option<GuiLease> {
        self.0.upgrade().map(GuiLease)
    }
}

/// An atom passed between a plugin and its GUI through one of its atom ports,
/// fixed-size so it can cross to and from the audio thread without allocating.
#[derive(Clone, Copy)]
pub struct PortEvent {
    pub port: u32,
    pub atom_type: u32,
    pub size: u32,
    pub body: [u8; PORT_EVENT_BYTES],
}

impl PortEvent {
    /// From an atom as a GUI writes it (`LV2_Atom` header, then body). `None` if
    /// it's malformed or too big.
    pub fn from_atom(port: u32, atom: &[u8]) -> Option<Self> {
        let size = u32::from_ne_bytes(atom.get(0..4)?.try_into().ok()?);
        let atom_type = u32::from_ne_bytes(atom.get(4..8)?.try_into().ok()?);
        let data = atom.get(8..8 + size as usize)?;
        let mut body = [0; PORT_EVENT_BYTES];
        body.get_mut(..data.len())?.copy_from_slice(data);
        Some(Self { port, atom_type, size, body })
    }

    /// As an atom for a GUI (`LV2_Atom` header, then body).
    pub fn to_atom(&self) -> Vec<u8> {
        let mut atom = Vec::with_capacity(8 + self.size as usize);
        atom.extend_from_slice(&self.size.to_ne_bytes());
        atom.extend_from_slice(&self.atom_type.to_ne_bytes());
        atom.extend_from_slice(&self.body[..self.size as usize]);
        atom
    }
}

/// The control thread's end of a plugin's GUI channel: atoms for the plugin's
/// atom inputs (from its GUI), and what the plugin wrote to its atom outputs (for
/// its GUI). See [`Lv2Plugin::take_ui_channel`].
pub struct UiChannel {
    pub to_plugin: rtrb::Producer<PortEvent>,
    pub from_plugin: rtrb::Consumer<PortEvent>,
}

/// Classifies by class and ports. Atom-sequence ports usually carry MIDI, but not
/// always (a synth's UI-state messages), so a class saying "instrument" wins over
/// ports. Audio → MIDI plugins (onset triggers) count as audio effects: a MIDI
/// chain has no audio to give them.
fn plugin_kind(world: &livi::World, plugin: &livi::Plugin) -> PluginKind {
    let ports = plugin.port_counts();
    if ports.audio_outputs > 0
        && (has_class(world, plugin, "InstrumentPlugin", "Instrument Plugin")
            || (ports.audio_inputs == 0 && ports.atom_sequence_inputs > 0))
    {
        PluginKind::Instrument
    } else if ports.audio_inputs == 0
        && ports.audio_outputs == 0
        && (ports.atom_sequence_outputs > 0 || has_class(world, plugin, "MIDIPlugin", "MIDI Plugin"))
    {
        PluginKind::MidiEffect
    } else {
        PluginKind::AudioEffect
    }
}

/// Whether `plugin` is of the `lv2:` class `class` (`label` its lv2core label):
/// declared directly as an `rdf:type`, or by lilv's class tree (subclasses).
/// lilv only knows the class tree when lv2core's own bundle is installed (Ubuntu
/// ships it in `lv2-dev`); without it every plugin's class is plain `lv2:Plugin`,
/// so livi's `classes()` and `is_instrument()` say nothing — synthv1 & co., which
/// have audio inputs, read as effects. The `rdf:type` check needs no schema.
fn has_class(world: &livi::World, plugin: &livi::Plugin, class: &str, label: &str) -> bool {
    let world = world.raw();
    let types = plugin.raw().value(&world.new_uri(RDF_TYPE));
    types.contains(&world.new_uri(&format!("{LV2_CORE}{class}"))) || plugin.classes().any(|c| c == label)
}

const LV2_CORE: &str = "http://lv2plug.in/ns/lv2core#";
const RDF_TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
const PORT_PROPS: &str = "http://lv2plug.in/ns/ext/port-props#";
const UNITS: &str = "http://lv2plug.in/ns/extensions/units#";
const RESIZE_PORT: &str = "http://lv2plug.in/ns/ext/resize-port#";

/// The buffer size for atom port `port`: [`MIDI_EVENT_BUFFER_BYTES`], or the
/// port's `rsz:minimumSize` if that's more (x42-eq wants 4320 bytes and
/// disables its GUI's spectrum display with less).
fn atom_buffer_bytes(world: &livi::World, plugin: &livi::Plugin, port: u32) -> usize {
    let minimum_size = world.raw().new_uri(&format!("{RESIZE_PORT}minimumSize"));
    plugin
        .raw()
        .port_by_index(port as usize)
        .and_then(|port| port.get(&minimum_size))
        .and_then(|size| size.as_int())
        .map_or(MIDI_EVENT_BUFFER_BYTES, |size| (size.max(0) as usize).max(MIDI_EVENT_BUFFER_BYTES))
}

/// A `ParamInfo` for every control-input port, read from the plugin's metadata:
/// kind from `lv2:toggled`/`lv2:integer`/`lv2:enumeration` and the
/// `units:midiNote` unit, labels from scale points, the unit's symbol, and
/// `pprops:logarithmic`. Ports marked `pprops:notOnGUI` are left out, and
/// `lv2:sampleRate` ranges are scaled to `sample_rate`.
fn read_params(world: &livi::World, plugin: &livi::Plugin, sample_rate: f64) -> Vec<ParamInfo> {
    let lilv_world = world.raw();
    let uri = |base: &str, name: &str| lilv_world.new_uri(&format!("{base}{name}"));
    let (toggled, integer, enumeration, sample_rate_prop) = (
        uri(LV2_CORE, "toggled"),
        uri(LV2_CORE, "integer"),
        uri(LV2_CORE, "enumeration"),
        uri(LV2_CORE, "sampleRate"),
    );
    let (logarithmic, not_on_gui) = (uri(PORT_PROPS, "logarithmic"), uri(PORT_PROPS, "notOnGUI"));
    let (unit_pred, symbol_pred) = (uri(UNITS, "unit"), uri(UNITS, "symbol"));
    let midi_note = format!("{UNITS}midiNote");

    plugin
        .ports_with_type(livi::PortType::ControlInput)
        .filter_map(|port| {
            let raw = plugin.raw().port_by_index(port.index.0)?;
            if raw.has_property(&not_on_gui) {
                return None;
            }
            // `lv2:sampleRate` bounds and default are fractions of the sample rate.
            let scale = if raw.has_property(&sample_rate_prop) { sample_rate as f32 } else { 1.0 };
            let default_value = port.default_value * scale;
            // A control port with no declared range can't be given a usable
            // slider bound, so fall back to a range around its default.
            let min_value = port.min_value.map_or_else(|| default_value.min(0.0), |v| v * scale);
            let max_value = port.max_value.map_or(
                if default_value > min_value { default_value * 2.0 } else { min_value + 1.0 },
                |v| v * scale,
            );
            let mut info =
                ParamInfo::continuous(port.index.0 as u32, port.name, default_value, min_value, max_value);
            info.symbol = port.symbol;

            let unit = raw.get(&unit_pred);
            let is_note = unit.as_ref().and_then(|unit| unit.as_uri()) == Some(midi_note.as_str());
            if !is_note && let Some(unit) = &unit {
                // The units spec gives every standard unit a symbol; a plugin's own
                // unit (a blank node) usually has one too.
                info.unit = lilv_world
                    .get(Some(unit), Some(&symbol_pred), None)
                    .and_then(|symbol| symbol.as_str().map(str::to_string))
                    .unwrap_or_default();
            }

            let mut choices: Vec<ParamChoice> = raw
                .scale_points()
                .iter()
                .filter_map(|point| {
                    // lilv's `as_float` is `None` for an integer literal
                    // (`rdf:value 3`), which most plugins write.
                    let value = point.value();
                    Some(ParamChoice {
                        value: value.as_float().or_else(|| value.as_int().map(|v| v as f32))?,
                        label: point.label().as_str()?.to_string(),
                    })
                })
                .collect();
            choices.sort_by(|a, b| a.value.total_cmp(&b.value));
            info.choices = choices;

            let whole_steps = (max_value - min_value).round().max(0.0) as u32;
            if raw.has_property(&toggled) {
                info.kind = ParamKind::Toggle;
            } else if raw.has_property(&enumeration) && !info.choices.is_empty() {
                info.kind = ParamKind::Choice;
            } else if is_note && min_value >= 0.0 {
                // A negative range with the note unit is a transposition (x42's
                // keysplit), where note names would be wrong; it falls through to
                // a stepped number below.
                info.kind = ParamKind::Note;
                info.steps = whole_steps;
            } else if raw.has_property(&integer) || is_note {
                info.kind = ParamKind::Stepped;
                info.steps = whole_steps;
            } else {
                info.logarithmic = raw.has_property(&logarithmic) && min_value > 0.0;
            }
            Some(info)
        })
        .collect()
}

/// The slow part of [`Lv2Host::new`] — loading every bundle in `LV2_PATH` and
/// reading each plugin's data (seconds, with LSP installed) — which, unlike the
/// host itself, can be done on another thread.
pub struct Lv2Scan {
    world: livi::World,
    /// The bundle folders in `LV2_PATH` when it ran.
    bundles: BTreeSet<PathBuf>,
}

impl Lv2Scan {
    pub fn run() -> Self {
        // Listed first: a bundle installed meanwhile is loaded again by
        // `Lv2Host::load_bundles` rather than missed.
        let bundles = bundle_dirs();
        Self { world: livi::World::new(), bundles }
    }
}

/// Every bundle folder (one with a `manifest.ttl`) in the folders of `LV2_PATH`,
/// as `lilv_world_load_all` loads them (lilv's defaults when it isn't set).
fn bundle_dirs() -> BTreeSet<PathBuf> {
    let path = std::env::var_os("LV2_PATH").unwrap_or_else(|| {
        // lilv's default as distributions build it: Debian/Ubuntu add the multiarch folder
        // (where Calf installs), Fedora `/usr/lib64`. Folders that don't exist are skipped.
        let home = dirs::home_dir().unwrap_or_default();
        let multiarch = format!("/usr/lib/{}-linux-gnu/lv2", std::env::consts::ARCH);
        std::env::join_paths([
            home.join(".lv2"),
            "/usr/local/lib/lv2".into(),
            multiarch.into(),
            "/usr/lib64/lv2".into(),
            "/usr/lib/lv2".into(),
        ])
        .unwrap_or_default()
    });
    std::env::split_paths(&path)
        .filter_map(|dir| std::fs::read_dir(dir).ok())
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|bundle| bundle.join("manifest.ttl").is_file())
        .collect()
}

/// The URI lilv names the bundle folder `bundle` by: a file URI ending in `/`.
fn bundle_uri(world: &livi::lilv::World, bundle: &Path) -> Option<String> {
    let uri = world.new_file_uri(None, bundle.to_str()?);
    Some(format!("{}/", uri.as_uri()?.trim_end_matches('/')))
}

/// Owns the LV2 plugin world and the real-time features (URID map, block size) that
/// every plugin instantiated from it shares.
pub struct Lv2Host {
    world: livi::World,
    /// The bundle folders the world has loaded (see [`Lv2Host::new_bundles`]).
    bundles: BTreeSet<PathBuf>,
    features: Arc<livi::Features>,
    max_block_size: usize,
    /// Loaded on first use: it parses every bundle a second time.
    presets: OnceCell<PresetWorld>,
    /// The thread doing the jobs plugins schedule (see `worker.rs`).
    workers: Workers,
}

impl Lv2Host {
    /// `max_block_size` must be at least as large as the largest number of frames
    /// that will ever be passed to `Lv2Plugin::process` in one call.
    pub fn new(max_block_size: usize) -> Self {
        Self::from_scan(Lv2Scan::run(), max_block_size)
    }

    /// The host for the plugins `scan` found; see [`Lv2Host::new`].
    pub fn from_scan(scan: Lv2Scan, max_block_size: usize) -> Self {
        let Lv2Scan { world, bundles } = scan;
        let features = world
            .try_build_features(livi::FeaturesBuilder { min_block_length: 1, max_block_length: max_block_size })
            .expect("block lengths from 1 to max_block_size");
        let workers = Workers::start(features.worker_manager().clone());
        Self {
            world,
            bundles,
            features,
            max_block_size,
            presets: OnceCell::new(),
            workers,
        }
    }

    /// Replaces the plugins known with what `scan` found, keeping the features
    /// (URID map, worker thread) every instance shares. Instances made from the
    /// old world keep working: each holds its `livi::Plugin`, which keeps that
    /// world alive until the instance is gone, and their presets, state and
    /// GUIs go through the same features. Presets are read again on first use.
    pub fn rescan(&mut self, scan: Lv2Scan) {
        self.world = scan.world;
        self.bundles = scan.bundles;
        self.presets = OnceCell::new();
    }

    /// The bundle folders in `LV2_PATH` the world hasn't loaded: those
    /// installed since the last scan. `None` if one it loaded is gone (removed:
    /// only a whole scan forgets its plugins). Cheap (lists the folders).
    pub fn new_bundles(&self) -> Option<Vec<PathBuf>> {
        let now = bundle_dirs();
        self.bundles
            .is_subset(&now)
            .then(|| now.difference(&self.bundles).cloned().collect())
    }

    /// Loads `bundles` (from [`Lv2Host::new_bundles`]) into the world, in place
    /// of a whole new scan: only their plugins' data is read. Returns how many
    /// plugins they added. A bundle already loaded is skipped (lilv would
    /// re-read it under the plugins made from it); so is a plugin some loaded
    /// bundle already describes.
    ///
    /// Safe on the world plugins were made from: lilv isn't thread-safe, but
    /// only this thread uses the world — running instances, their GUIs (handed
    /// paths and URIs) and the worker don't.
    pub fn load_bundles(&mut self, bundles: &[PathBuf]) -> usize {
        let mut added = 0;
        for bundle in bundles {
            if !self.bundles.insert(bundle.clone()) {
                continue;
            }
            let Some(uri) = bundle_uri(self.world.raw(), bundle) else {
                log::warn!("LV2 bundle {} has no URI", bundle.display());
                continue;
            };
            added += self.world.load_bundle(&uri);
            if let Some(presets) = self.presets.get() {
                presets.load_bundle(&uri);
            }
        }
        added
    }

    fn preset_world(&self) -> &PresetWorld {
        self.presets.get_or_init(PresetWorld::new)
    }

    /// Every preset of the plugin at `plugin_uri` — shipped with it, or saved by
    /// the user from any host — sorted by name.
    pub fn presets(&self, plugin_uri: &str) -> Vec<PresetInfo> {
        self.preset_world().presets(plugin_uri)
    }

    /// Restores preset `preset_uri` onto `instance` (of the plugin at
    /// `plugin_uri`) and returns its control port values `(port index, value)`,
    /// which the caller has to apply — this only restores the plugin's own state.
    ///
    /// # Safety
    /// If `instance.has_state()`, the plugin mustn't be running on another
    /// thread meanwhile.
    pub unsafe fn restore_preset(
        &self,
        instance: InstanceRef,
        plugin_uri: &str,
        preset_uri: &str,
    ) -> anyhow::Result<Vec<(u32, f32)>> {
        let _paused = self.workers.pause();
        let features = StateFeatures::new(&self.features);
        unsafe { self.preset_world().restore(&features, instance, plugin_uri, preset_uri) }
    }

    /// Saves `instance`'s current settings as a user preset called `name`
    /// (replacing one of the same name); `value` gives each control port's value
    /// by port index.
    ///
    /// # Safety
    /// As for [`Lv2Host::restore_preset`].
    pub unsafe fn save_preset(
        &self,
        instance: InstanceRef,
        plugin_uri: &str,
        plugin_name: &str,
        name: &str,
        value: &dyn Fn(u32) -> f32,
    ) -> anyhow::Result<PresetInfo> {
        let _paused = self.workers.pause();
        let features = StateFeatures::new(&self.features);
        unsafe {
            self.preset_world()
                .save(&features, instance, plugin_uri, plugin_name, name, value)
        }
    }

    /// Saves `instance`'s current settings as a state bundle at `bundle` that
    /// isn't one of the plugin's presets (e.g. part of a bigger preset of this
    /// app's); returns the state file to pass to [`Lv2Host::restore_file`].
    ///
    /// # Safety
    /// As for [`Lv2Host::restore_preset`].
    pub unsafe fn save_file(
        &self,
        instance: InstanceRef,
        plugin_uri: &str,
        bundle: &std::path::Path,
        value: &dyn Fn(u32) -> f32,
    ) -> anyhow::Result<std::path::PathBuf> {
        let _paused = self.workers.pause();
        let features = StateFeatures::new(&self.features);
        unsafe { self.preset_world().save_file(&features, instance, plugin_uri, bundle, value) }
    }

    /// Like [`Lv2Host::restore_preset`], from a state file written by
    /// [`Lv2Host::save_file`].
    ///
    /// # Safety
    /// As for [`Lv2Host::restore_preset`].
    pub unsafe fn restore_file(
        &self,
        instance: InstanceRef,
        plugin_uri: &str,
        path: &std::path::Path,
    ) -> anyhow::Result<Vec<(u32, f32)>> {
        let _paused = self.workers.pause();
        let features = StateFeatures::new(&self.features);
        unsafe { self.preset_world().restore_file(&features, instance, plugin_uri, path) }
    }

    /// Deletes a user preset (see [`PresetInfo::user`]).
    pub fn delete_preset(&self, preset_uri: &str) -> anyhow::Result<()> {
        let features = StateFeatures::new(&self.features);
        self.preset_world().delete(&features, preset_uri)
    }

    pub fn list_plugins(&self) -> Vec<PluginInfo> {
        self.world
            .iter_plugins()
            .map(|p| PluginInfo {
                id: p.uri(),
                name: p.name(),
                format: PluginFormat::Lv2,
                kind: plugin_kind(&self.world, &p),
            })
            .collect()
    }

    /// Instantiate the plugin at `uri`. Plugins with audio input ports (effects)
    /// get one input buffer per port for the host to fill; CV inputs, which
    /// nothing routes yet, are fed silence. Plugins that write an atom-sequence or CV output port (e.g. an
    /// arpeggiator's MIDI-out, or a synth's combined MIDI/UI-state port, as seen
    /// on Surge XT and the LSP samplers) are also accepted — that output is
    /// wired to a discarded scratch buffer so the plugin runs without error,
    /// even though nothing downstream consumes it yet (no MIDI-out routing or
    /// CV-out routing exists).
    pub fn instantiate(&self, uri: &str, sample_rate: f64) -> anyhow::Result<Lv2Plugin> {
        let plugin = self
            .world
            .plugin_by_uri(uri)
            .ok_or_else(|| anyhow::anyhow!("LV2 plugin not found: {uri}"))?;
        let port_counts = *plugin.port_counts();

        let name = plugin.name();
        // Offered to every plugin; its data must outlive the instance (see `Drop`).
        let queue_draw = QueueDraw::new();
        let instance =
            unsafe { plugin.instantiate_with_features(self.features.clone(), sample_rate, &[queue_draw.feature()])? };
        let output_buffers = (0..port_counts.audio_outputs)
            .map(|_| vec![0.0f32; self.max_block_size])
            .collect();
        let cv_out_buffers = (0..port_counts.cv_outputs)
            .map(|_| vec![0.0f32; self.max_block_size])
            .collect();

        let params = read_params(&self.world, &plugin, sample_rate);
        let port_indices = |kind: livi::PortType| -> Vec<u32> {
            plugin.ports_with_type(kind).map(|port| port.index.0 as u32).collect()
        };
        let atom_in_ports = port_indices(livi::PortType::AtomSequenceInput);
        let atom_out_ports = port_indices(livi::PortType::AtomSequenceOutput);
        let atom_buffers = |ports: &[u32]| -> Vec<LV2AtomSequence> {
            ports
                .iter()
                .map(|&port| LV2AtomSequence::new(&self.features, atom_buffer_bytes(&self.world, &plugin, port)))
                .collect()
        };
        let atom_sequence_out = atom_buffers(&atom_out_ports);
        let atom_in = atom_buffers(&atom_in_ports);
        // Atom inputs that take the host's musical time.
        let time_position_uri = self.world.raw().new_uri("http://lv2plug.in/ns/ext/time#Position");
        let time_ports: Vec<usize> = atom_in_ports
            .iter()
            .enumerate()
            .filter(|&(_, &port)| {
                plugin.raw().port_by_index(port as usize).is_some_and(|port| port.supports_event(&time_position_uri))
            })
            .map(|(index, _)| index)
            .collect();
        let time_position = (!time_ports.is_empty()).then(|| {
            let urids = time_position::Urids::new(|uri| {
                self.features.urid(&std::ffi::CString::new(uri).expect("a URI has no NUL"))
            });
            time_position::TimePosition::new(urids, time_ports)
        });
        // Only plugins with atom ports can talk to their GUI through them.
        let (ui_channel, ui_ends) = if atom_in_ports.is_empty() && atom_out_ports.is_empty() {
            (None, None)
        } else {
            let (to_plugin, ui_in) = rtrb::RingBuffer::new(PORT_EVENT_CAPACITY);
            let (ui_out, from_plugin) = rtrb::RingBuffer::new(PORT_EVENT_CAPACITY);
            (Some(UiChannel { to_plugin, from_plugin }), Some((ui_in, ui_out)))
        };
        let (control_channel, control_in) = if atom_in_ports.is_empty() {
            (None, None)
        } else {
            let (producer, consumer) = rtrb::RingBuffer::new(PORT_EVENT_CAPACITY);
            (Some(producer), Some(consumer))
        };
        let control_outputs = ControlOutputs::new(
            instance.iter_control_outputs().map(|port| (port.port_index.0 as u32, port.value)),
        );
        let mut lv2 = Lv2Plugin {
            control_outputs,
            params,
            name,
            plugin,
            features: self.features.clone(),
            instance: ManuallyDrop::new(instance),
            gui_leases: Arc::new(()),
            atom_in,
            atom_in_ports,
            atom_out_ports,
            time_position,
            ui_channel,
            ui_ends,
            control_channel,
            control_in,
            midi_urid: self.features.midi_urid(),
            output_buffers,
            frames_rendered: 0,
            input_buffers: (0..port_counts.audio_inputs)
                .map(|_| vec![0.0f32; self.max_block_size])
                .collect(),
            cv_silence: vec![0.0f32; self.max_block_size],
            cv_input_count: port_counts.cv_inputs,
            atom_sequence_out,
            midi_out: Vec::with_capacity(MIDI_OUT_CAPACITY),
            cv_out_buffers,
            queue_draw: None,
            inline_display: None,
        };
        lv2.inline_display = queue_draw.display(lv2.instance_ref());
        lv2.queue_draw = Some(queue_draw);
        Ok(lv2)
    }
}

/// A running instance of an LV2 instrument plugin.
pub struct Lv2Plugin {
    /// Its control output ports' values after each block, for its GUI.
    control_outputs: ControlOutputs,
    params: Vec<ParamInfo>,
    name: String,
    plugin: livi::Plugin,
    features: Arc<livi::Features>,
    /// Dropped by hand, once no GUI uses it any more (see `Drop`).
    instance: ManuallyDrop<livi::Instance>,
    /// Counts the plugin's [`GuiLease`]s, besides this one.
    gui_leases: Arc<()>,
    /// The inline display's `queue_draw` feature, which the instance points
    /// into: always `Some` (an `Option` only so `Drop` can leak it with a leaked
    /// instance).
    queue_draw: Option<QueueDraw>,
    /// Ardour's inline display, if the plugin has one.
    inline_display: Option<InlineDisplay>,
    /// One per atom-sequence input port (a pure effect commonly has none, unlike
    /// an instrument), each getting the block's MIDI and any atoms its GUI sent
    /// to that port (see `process`).
    atom_in: Vec<LV2AtomSequence>,
    /// The port indices of `atom_in` and `atom_sequence_out`, in order.
    atom_in_ports: Vec<u32>,
    atom_out_ports: Vec<u32>,
    /// The host's musical time, for atom inputs that take it.
    time_position: Option<time_position::TimePosition>,
    /// The control thread's end of the GUI channel, until taken.
    ui_channel: Option<UiChannel>,
    /// The audio thread's end: atoms from the GUI, and atom output for it.
    ui_ends: Option<(rtrb::Consumer<PortEvent>, rtrb::Producer<PortEvent>)>,
    /// A second way into the atom inputs, until taken (see
    /// [`Lv2Plugin::take_control_channel`]), and the audio thread's end.
    control_channel: Option<rtrb::Producer<PortEvent>>,
    control_in: Option<rtrb::Consumer<PortEvent>>,
    midi_urid: u32,
    output_buffers: Vec<Vec<f32>>,
    frames_rendered: usize,
    /// One per audio input port, filled by the host (see
    /// `HostedPlugin::audio_input_mut`).
    input_buffers: Vec<Vec<f32>>,
    /// Always-zero buffer fed to every CV input port — never written to; nothing
    /// routes CV yet.
    cv_silence: Vec<f32>,
    cv_input_count: usize,
    /// Buffer(s) connected to the plugin's atom-sequence output port(s), if any —
    /// written by the plugin each block (e.g. MIDI-out, or a synth's UI-state
    /// messages): MIDI goes to `midi_out`, and every event to the GUI channel.
    atom_sequence_out: Vec<LV2AtomSequence>,
    /// MIDI events found in `atom_sequence_out` after the last block — a MIDI
    /// effect's output (see `HostedPlugin::midi_output`).
    midi_out: Vec<MidiEvent>,
    /// Scratch buffer(s) connected to the plugin's CV output port(s), if any —
    /// same discard-after-render treatment as `atom_sequence_out`.
    cv_out_buffers: Vec<Vec<f32>>,
}

impl Lv2Plugin {
    /// The plugin's metadata handle (URI, port list, `uis()`, ...) — everything
    /// needed to discover and launch this plugin's own GUI without needing a
    /// reference back to the [`Lv2Host`] it came from.
    pub fn plugin(&self) -> &livi::Plugin {
        &self.plugin
    }

    /// The real-time features (URID map, block size) this instance was created
    /// with. A plugin's own GUI must be instantiated with the *same* URID map, or
    /// port/atom types won't match between the DSP instance and its UI.
    pub fn features(&self) -> &Arc<livi::Features> {
        &self.features
    }

    /// What saving and restoring presets needs of this instance.
    pub fn instance_ref(&self) -> InstanceRef {
        let instance = self.instance.raw().instance();
        InstanceRef {
            descriptor: instance.descriptor().map_or(std::ptr::null(), |d| d as *const _),
            handle: instance.handle(),
        }
    }

    /// The raw handle to the running DSP instance, for the LV2 `instance-access`
    /// feature — some plugin UIs (e.g. Helm's) require direct access to it. A GUI
    /// using it should hold a [`GuiLease`] (see [`Lv2Plugin::gui_leases`]).
    pub fn raw_handle(&self) -> lv2_raw::core::LV2Handle {
        self.instance.raw().instance().handle()
    }

    /// Metadata for every control-input port meant for a UI, for a parameter
    /// editor, with the port index as the param ID. Order matches the plugin's own
    /// port order, not necessarily display priority.
    pub fn params(&self) -> &[ParamInfo] {
        &self.params
    }

    /// The control thread's end of the channel between this plugin's atom ports
    /// and its GUI, for a plugin that has atom ports (once; `None` after). The
    /// audio thread passes the GUI's atoms to the plugin's atom inputs and every
    /// event the plugin writes to its atom outputs back — some GUIs (setBfree)
    /// talk to the DSP only this way. Output events are dropped while the channel
    /// is full, so the owner should drain it even with no GUI open.
    pub fn take_ui_channel(&mut self) -> Option<UiChannel> {
        self.ui_channel.take()
    }

    /// A second producer of atoms for the plugin's atom inputs, for a plugin
    /// that has any (once; `None` after): the GUI channel's belongs to one
    /// thread, and the mapping thread (MIDI learn) sends setBfree's control
    /// messages too. Passed on after the GUI channel's, at frame 0.
    pub fn take_control_channel(&mut self) -> Option<rtrb::Producer<PortEvent>> {
        self.control_channel.take()
    }

    /// The plugin's control output ports (meters and the like), as the audio
    /// thread last stored them, for its GUI: LV2 GUIs learn them only from the
    /// host. Empty if it has none.
    pub fn control_outputs(&self) -> ControlOutputs {
        self.control_outputs.clone()
    }

    /// Where the plugin's GUIs get their [`GuiLease`]s.
    pub fn gui_leases(&self) -> GuiLeases {
        GuiLeases(Arc::downgrade(&self.gui_leases))
    }

    /// The plugin's inline display (Ardour's extension), if it has one: a small
    /// live picture for its FX square. Rendering it must stop before the plugin
    /// is dropped (see [`InlineDisplay::render`]).
    pub fn inline_display(&self) -> Option<InlineDisplay> {
        self.inline_display.clone()
    }
}

impl Drop for Lv2Plugin {
    fn drop(&mut self) {
        // Never runs on the audio thread (plugins leave it via the retired queue),
        // so waiting here is allowed.
        let deadline = Instant::now() + GUI_TEARDOWN_TIMEOUT;
        while Arc::strong_count(&self.gui_leases) > 1 {
            if Instant::now() >= deadline {
                log::warn!("{}: its GUI didn't finish closing, leaking the plugin instance", self.name);
                std::mem::forget(self.queue_draw.take());
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        // SAFETY: dropped exactly once, here, and never used after.
        unsafe { ManuallyDrop::drop(&mut self.instance) };
    }
}

impl HostedPlugin for Lv2Plugin {
    fn name(&self) -> &str {
        &self.name
    }

    fn audio_output_count(&self) -> usize {
        self.output_buffers.len()
    }

    fn audio_input_count(&self) -> usize {
        self.input_buffers.len()
    }

    fn audio_input_mut(&mut self, channel: usize) -> &mut [f32] {
        &mut self.input_buffers[channel]
    }

    fn process(&mut self, midi_in: &[MidiEvent], frames: usize) {
        for sequence in &mut self.atom_in {
            sequence.clear();
        }
        // The musical time first, if it changed.
        if let Some(time) = &mut self.time_position {
            let object = time.object_type();
            let ports = std::mem::take(&mut time.ports);
            if let Some(body) = time.take()
                && let Ok(atom) =
                    livi::event::LV2AtomEventBuilder::<{ time_position::BODY_BYTES }>::new(0, object, body)
            {
                for &index in &ports {
                    let _ = self.atom_in[index].push_event(&atom);
                }
            }
            time.ports = ports;
        }
        // The GUI's (and the mapping thread's) atoms next, at frame 0, so each
        // sequence stays in time order.
        let ui_in = self.ui_ends.as_mut().map(|(ui_in, _)| ui_in);
        for queue in ui_in.into_iter().chain(self.control_in.as_mut()) {
            while let Ok(event) = queue.pop() {
                let Some(index) = self.atom_in_ports.iter().position(|&port| port == event.port) else {
                    continue;
                };
                let body = &event.body[..event.size as usize];
                if let Ok(atom) =
                    livi::event::LV2AtomEventBuilder::<PORT_EVENT_BYTES>::new(0, event.atom_type, body)
                {
                    let _ = self.atom_in[index].push_event(&atom);
                }
            }
        }
        for sequence in &mut self.atom_in {
            for event in midi_in {
                // Dropping an event that doesn't fit the sequence buffer is
                // preferable to blocking or growing it on the audio thread.
                let _ = sequence.push_midi_event::<MAX_MIDI_MESSAGE_BYTES>(
                    i64::from(event.frame_offset),
                    self.midi_urid,
                    event.as_slice(),
                );
            }
        }
        self.frames_rendered = frames;

        // An output sequence goes in as an empty chunk whose size says how much the
        // plugin may write; the plugin turns it into a sequence.
        for sequence in &mut self.atom_sequence_out {
            sequence.clear_as_chunk();
        }

        // Audio inputs read what the host wrote into `input_buffers`; every CV
        // input gets the same silent buffer.
        let cv_silence = &self.cv_silence[..frames];
        let ports = livi::EmptyPortConnections::new()
            .with_audio_inputs(self.input_buffers.iter().map(|buf| &buf[..frames]))
            .with_cv_inputs(std::iter::repeat_n(cv_silence, self.cv_input_count))
            .with_atom_sequence_inputs(self.atom_in.iter())
            .with_audio_outputs(self.output_buffers.iter_mut().map(|buf| &mut buf[..frames]))
            .with_atom_sequence_outputs(self.atom_sequence_out.iter_mut())
            .with_cv_outputs(self.cv_out_buffers.iter_mut().map(|buf| &mut buf[..frames]));

        if let Err(err) = unsafe { self.instance.run(frames, ports) } {
            log::error!("LV2 plugin '{}' failed to run: {err:?}", self.name);
        }
        let instance = &self.instance;
        self.control_outputs.store(|port| instance.control_output(livi::PortIndex(port as usize)));

        self.midi_out.clear();
        for (index, sequence) in self.atom_sequence_out.iter().enumerate() {
            for event in sequence.iter() {
                if let Some((_, ui_out)) = &mut self.ui_ends
                    && !ui_out.is_full()
                    && event.data.len() <= PORT_EVENT_BYTES
                {
                    let mut body = [0; PORT_EVENT_BYTES];
                    body[..event.data.len()].copy_from_slice(event.data);
                    let _ = ui_out.push(PortEvent {
                        port: self.atom_out_ports[index],
                        atom_type: event.event.body.type_,
                        size: event.data.len() as u32,
                        body,
                    });
                }
                if event.event.body.type_ != self.midi_urid {
                    continue;
                }
                if self.midi_out.len() == self.midi_out.capacity() {
                    continue;
                }
                let offset = event.event.time_in_frames.clamp(0, frames as i64) as u32;
                if let Some(midi) = MidiEvent::from_raw(offset, event.data) {
                    self.midi_out.push(midi);
                }
            }
        }
    }

    fn midi_output(&self) -> &[MidiEvent] {
        &self.midi_out
    }

    fn audio_output(&self, channel: usize) -> &[f32] {
        &self.output_buffers[channel][..self.frames_rendered]
    }

    fn set_param(&mut self, id: u32, value: f32) {
        self.instance
            .set_control_input(livi::PortIndex(id as usize), value);
    }

    fn set_transport(&mut self, transport: &live_keys_core::Transport) {
        if let Some(time) = &mut self.time_position {
            time.set(transport);
        }
    }
}

