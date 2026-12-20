//! The audio-thread side of the rack: each slot's chain of plugins, the commands
//! that change it, and rendering one callback's worth of audio. Nothing in here
//! allocates after construction.

use live_keys_core::{
    Consumer, HostedPlugin, MidiEvent, MidiFilter, MidiRouter, ParamChange, Producer, PushError, Transport,
};

use std::sync::Arc;

use crate::engine::{MASTER_SLOT, PluginKey, SLOT_COUNT, SlotSettings};
use crate::limiter::Limiter;
use crate::meter::{MasterMeter, Meter, Meters};
use crate::metronome::{Click, MetronomeSettings};
use crate::midi::RoutedMidi;

/// Most audio effects one slot's chain can hold after its instrument.
pub const MAX_EFFECTS: usize = 8;
/// Most MIDI effects one slot's chain can hold before its instrument.
pub const MAX_MIDI_EFFECTS: usize = 8;
/// Instrument + audio effects.
const CHAIN_LEN: usize = 1 + MAX_EFFECTS;
/// CC 123 (all notes off) on every channel, sent to an instrument whenever the
/// MIDI effects in front of it change: notes they started (or transposed) would
/// otherwise never get their note-off.
const ALL_NOTES_OFF: [[u8; 3]; 16] = {
    let mut events = [[0xB0, 123, 0]; 16];
    let mut channel = 0;
    while channel < 16 {
        events[channel][0] |= channel as u8;
        channel += 1;
    }
    events
};

/// Sent to every slot by [`RackCommand::Panic`], on every channel: sustain off,
/// all sound off, reset all controllers, all notes off.
const PANIC: [[u8; 3]; 64] = {
    let mut events = [[0xB0, 0, 0]; 64];
    let mut channel = 0;
    while channel < 16 {
        let mut message = 0;
        while message < 4 {
            let controller = [64, 120, 121, 123][message];
            events[channel * 4 + message] = [0xB0 | channel as u8, controller, 0];
            message += 1;
        }
        channel += 1;
    }
    events
};

pub(crate) type BoxedPlugin = Box<dyn HostedPlugin>;

/// The two effect chains of a slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    /// MIDI effects, in front of the instrument.
    Midi,
    /// Audio effects, after the instrument.
    Audio,
}

impl Section {
    pub fn capacity(self) -> usize {
        match self {
            Section::Midi => MAX_MIDI_EFFECTS,
            Section::Audio => MAX_EFFECTS,
        }
    }
}

/// Where a plugin sits in a slot's chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChainPosition {
    /// The nth MIDI effect in front of the instrument.
    MidiEffect(usize),
    Instrument,
    /// The nth audio effect after the instrument.
    Effect(usize),
}

/// A request from the control thread to the audio callback. Everything shares one
/// queue so it's applied in the order it was sent — e.g. a param change queued for
/// a plugin can never land on whatever replaced it. Indices are valid for the
/// chain as it will be when the command is applied; the control side mirrors every
/// change to know that.
pub(crate) enum RackCommand {
    /// `key` is the plugin's (ignored without one).
    SetInstrument { slot: usize, key: PluginKey, plugin: Option<BoxedPlugin> },
    InsertEffect { slot: usize, section: Section, index: usize, key: PluginKey, plugin: BoxedPlugin },
    RemoveEffect { slot: usize, section: Section, index: usize },
    MoveEffect { slot: usize, section: Section, from: usize, to: usize },
    /// `copies_only`: for every instance of a replicated plugin but the first
    /// (see [`HostedPlugin::set_param_on_copies`]); a no-op for others.
    Param { slot: usize, position: ChainPosition, change: ParamChange, copies_only: bool },
    Filter { slot: usize, filter: MidiFilter },
    /// The slot's volume as a linear gain; muting is apart, so a volume set
    /// from elsewhere (a mapped fader) can't unmute it.
    Gain { slot: usize, gain: f32 },
    Mute { slot: usize, muted: bool },
    /// Takes the plugin at `position` out of the chain, leaving its place empty
    /// (the chain skips it), and hands it to the control thread for work that
    /// mustn't overlap its processing (LV2 state save/restore).
    Lend { slot: usize, position: ChainPosition },
    /// Puts a lent plugin back in its place.
    Return { slot: usize, position: ChainPosition, plugin: BoxedPlugin },
    /// The master output's volume as a linear gain.
    MasterGain(f32),
    MasterMute(bool),
    /// The master limiter on or off, and the gain in front of it (linear).
    Limiter { enabled: bool, boost: f32 },
    /// The limiter's look-ahead, seconds.
    LimiterLookahead(f64),
    Metronome(MetronomeSettings),
    /// Every slot's plugins get [`PANIC`], and their routers forget held notes.
    Panic,
    /// Hands the whole rack back to the control thread, for a new output
    /// stream (handled by the callback, not [`Rack::apply`]).
    Detach,
}

/// A value from the mapping thread (MIDI learn), on a queue of its own (see
/// `crate::mapper`). Plugins are addressed by key, resolved here, so a value
/// can't land on whatever replaced its plugin, whichever queue is drained first.
pub(crate) enum MapperCommand {
    Param { key: PluginKey, change: ParamChange },
    /// A slot's volume ([`MASTER_SLOT`]: the master's) as a linear gain.
    Volume { slot: usize, gain: f32 },
}

/// One slot as the audio callback sees it.
struct SlotRuntime {
    /// Contiguous from `[0]`, so a removal shifts the ones after it down.
    midi_chain: [Option<BoxedPlugin>; MAX_MIDI_EFFECTS],
    /// `[0]` is the instrument; audio effects follow contiguously from `[1]`.
    chain: [Option<BoxedPlugin>; CHAIN_LEN],
    /// The keys of `midi_chain`'s and `chain`'s plugins, moved along with them.
    midi_keys: [Option<PluginKey>; MAX_MIDI_EFFECTS],
    keys: [Option<PluginKey>; CHAIN_LEN],
    router: MidiRouter,
    /// This callback's MIDI after `router`, rebuilt every callback.
    midi: Vec<MidiEvent>,
    /// The MIDI chain's output for the current block.
    midi_scratch: Vec<MidiEvent>,
    /// What the instrument gets ahead of the next block: `ALL_NOTES_OFF` when
    /// the MIDI chain changed, `PANIC` on a panic, else nothing.
    reset_notes: &'static [[u8; 3]],
    /// Set by a panic: the MIDI chain's first stage gets `PANIC` too.
    panic: bool,
    /// Gain applied at the end of the last rendered block; each block ramps from
    /// here to `target_gain` so fader moves don't click.
    gain: f32,
    /// The volume; the block ramps to it, or to 0 while `muted`.
    target_gain: f32,
    muted: bool,
}

impl SlotRuntime {
    /// Sends `ALL_NOTES_OFF` ahead of the next block if `reset` (a pending
    /// `PANIC` already covers it).
    fn reset_notes_if(&mut self, reset: bool) {
        if reset && self.reset_notes.is_empty() {
            self.reset_notes = &ALL_NOTES_OFF;
        }
    }

    /// A section's plugins and their keys.
    fn section_mut(&mut self, section: Section) -> (&mut [Option<BoxedPlugin>], &mut [Option<PluginKey>]) {
        match section {
            Section::Midi => (&mut self.midi_chain, &mut self.midi_keys),
            Section::Audio => (&mut self.chain[1..], &mut self.keys[1..]),
        }
    }

    /// The plugin with `key`, wherever it is in the chain.
    fn plugin_by_key(&mut self, key: PluginKey) -> Option<&mut BoxedPlugin> {
        if let Some(index) = self.keys.iter().position(|&k| k == Some(key)) {
            return self.chain[index].as_mut();
        }
        let index = self.midi_keys.iter().position(|&k| k == Some(key))?;
        self.midi_chain[index].as_mut()
    }

    /// Where the gain ramps to.
    fn target(&self) -> f32 {
        if self.muted { 0.0 } else { self.target_gain }
    }

    fn place_mut(&mut self, position: ChainPosition) -> Option<&mut Option<BoxedPlugin>> {
        match position {
            ChainPosition::MidiEffect(index) => self.midi_chain.get_mut(index),
            ChainPosition::Instrument => Some(&mut self.chain[0]),
            ChainPosition::Effect(index) => self.chain.get_mut(1 + index),
        }
    }

    fn plugin_mut(&mut self, position: ChainPosition) -> Option<&mut BoxedPlugin> {
        self.place_mut(position)?.as_mut()
    }
}

/// Runs `input` through every MIDI effect in `chain` in order, and returns what
/// comes out of the last one (`input` itself if there are none), preceded by
/// the `reset` events. MIDI effects run every block, not only ones with
/// input, since some (arpeggiators, delays) produce MIDI on their own.
fn process_midi_chain<'a>(
    chain: &mut [Option<BoxedPlugin>; MAX_MIDI_EFFECTS],
    input: &'a [MidiEvent],
    scratch: &'a mut Vec<MidiEvent>,
    reset: &[[u8; 3]],
    frames: usize,
) -> &'a [MidiEvent] {
    let mut in_scratch = false;
    for stage in chain.iter_mut().flatten() {
        stage.process(if in_scratch { scratch.as_slice() } else { input }, frames);
        scratch.clear();
        let room = scratch.capacity();
        scratch.extend(stage.midi_output().iter().take(room));
        in_scratch = true;
    }
    if reset.is_empty() {
        let scratch: &'a Vec<MidiEvent> = scratch;
        return if in_scratch { scratch } else { input };
    }
    if !in_scratch {
        scratch.clear();
        let room = scratch.capacity() - reset.len();
        scratch.extend(input.iter().take(room));
    } else {
        scratch.truncate(scratch.capacity() - reset.len());
    }
    let events = scratch.len();
    scratch.extend(reset.iter().filter_map(|bytes| MidiEvent::from_raw(0, bytes)));
    let added = scratch.len() - events;
    scratch.rotate_right(added);
    scratch.as_slice()
}

/// Runs every plugin in `chain` in order, each fed the previous one's output (the
/// first one `first`: interleaved audio and its channel count, or silence), and
/// returns the index of the last one — whose output is the slot's — or `None` if
/// the chain is empty.
fn process_chain(
    chain: &mut [Option<BoxedPlugin>; CHAIN_LEN],
    first: Option<(&[f32], usize)>,
    midi: &[MidiEvent],
    frames: usize,
) -> Option<usize> {
    let mut previous: Option<usize> = None;
    for index in 0..CHAIN_LEN {
        let (before, rest) = chain.split_at_mut(index);
        let Some(stage) = rest[0].as_deref_mut() else {
            continue;
        };
        match previous {
            Some(previous) => feed_inputs(stage, before[previous].as_deref(), frames),
            None => match first {
                Some((audio, channels)) => feed_interleaved(stage, audio, channels),
                None => feed_inputs(stage, None, frames),
            },
        }
        // Effects get the slot's MIDI too: most ignore it, but some (vocoders,
        // MIDI-triggered gates) need it.
        stage.process(midi, frames);
        previous = Some(index);
    }
    previous
}

/// Copies `source`'s output into `stage`'s inputs, wrapping channels around when
/// the counts differ (mono → stereo duplicates), or zeroes them without a
/// source. A stage with one input (a mono-in, stereo-out reverb) gets the mix of
/// all of `source`'s channels, rather than the left alone. (Mono effects, one
/// in and one out, are [`Replicated`]: two inputs.)
fn feed_inputs(stage: &mut dyn HostedPlugin, source: Option<&dyn HostedPlugin>, frames: usize) {
    let sources = source.map_or(0, |source| source.audio_output_count());
    if stage.audio_input_count() == 1
        && sources > 1
        && let Some(source) = source
    {
        let input = &mut stage.audio_input_mut(0)[..frames];
        input.copy_from_slice(&source.audio_output(0)[..frames]);
        for channel in 1..sources {
            input.iter_mut().zip(source.audio_output(channel)).for_each(|(sample, other)| *sample += *other);
        }
        let scale = 1.0 / sources as f32;
        input.iter_mut().for_each(|sample| *sample *= scale);
        return;
    }
    for channel in 0..stage.audio_input_count() {
        let input = &mut stage.audio_input_mut(channel)[..frames];
        match source {
            Some(source) if sources > 0 => {
                let output = source.audio_output(channel % sources);
                input.copy_from_slice(&output[..frames]);
            }
            _ => input.fill(0.0),
        }
    }
}

/// Copies interleaved `audio` (`channels` wide) into `stage`'s inputs, wrapping
/// channels around (or mixing them for one input) like [`feed_inputs`].
fn feed_interleaved(stage: &mut dyn HostedPlugin, audio: &[f32], channels: usize) {
    if stage.audio_input_count() == 1 && channels > 1 {
        let scale = 1.0 / channels as f32;
        let input = stage.audio_input_mut(0);
        for (sample, frame) in input.iter_mut().zip(audio.chunks_exact(channels)) {
            *sample = frame.iter().sum::<f32>() * scale;
        }
        return;
    }
    for channel in 0..stage.audio_input_count() {
        let input = stage.audio_input_mut(channel);
        let source = audio.iter().skip(channel % channels).step_by(channels);
        for (sample, source) in input.iter_mut().zip(source) {
            *sample = *source;
        }
    }
}

/// How many instances of a mono effect run in an audio chain: one per channel
/// of the rack's stereo signal.
pub(crate) const REPLICAS: usize = 2;

/// A mono audio effect (one input, one output) run as one instance per channel
/// of the stereo chain, as Ardour replicates a plugin narrower than its track:
/// instance `n` takes channel `n` in and puts it out. Everything else goes to
/// every instance (MIDI, parameters, the transport), so they stay alike; the
/// first stands for all where only one can (its MIDI output, and on the
/// control side its GUI, state and displays — see the engine). Built off the
/// audio thread like any plugin; nothing here allocates.
pub(crate) struct Replicated {
    instances: Vec<BoxedPlugin>,
}

impl Replicated {
    /// Whether `plugin` is a mono effect, which an audio chain replicates.
    pub(crate) fn fits(plugin: &dyn HostedPlugin) -> bool {
        plugin.audio_input_count() == 1 && plugin.audio_output_count() == 1
    }

    /// `instances`: alike, each [`Replicated::fits`]; the first stands for all.
    pub(crate) fn new(instances: Vec<BoxedPlugin>) -> Self {
        debug_assert!(!instances.is_empty() && instances.iter().all(|plugin| Self::fits(plugin.as_ref())));
        Self { instances }
    }
}

impl HostedPlugin for Replicated {
    fn name(&self) -> &str {
        self.instances[0].name()
    }

    fn audio_output_count(&self) -> usize {
        self.instances.len()
    }

    fn audio_input_count(&self) -> usize {
        self.instances.len()
    }

    fn audio_input_mut(&mut self, channel: usize) -> &mut [f32] {
        self.instances[channel].audio_input_mut(0)
    }

    fn process(&mut self, midi_in: &[MidiEvent], frames: usize) {
        for instance in &mut self.instances {
            instance.process(midi_in, frames);
        }
    }

    fn audio_output(&self, channel: usize) -> &[f32] {
        self.instances[channel].audio_output(0)
    }

    fn midi_output(&self) -> &[MidiEvent] {
        self.instances[0].midi_output()
    }

    fn set_param(&mut self, id: u32, value: f32) {
        for instance in &mut self.instances {
            instance.set_param(id, value);
        }
    }

    fn set_param_on_copies(&mut self, id: u32, value: f32) {
        for instance in &mut self.instances[1..] {
            instance.set_param(id, value);
        }
    }

    fn set_transport(&mut self, transport: &Transport) {
        for instance in &mut self.instances {
            instance.set_transport(transport);
        }
    }
}

/// Every slot's chain and mixer state, owned by the audio callback.
pub(crate) struct Rack {
    /// The slots, then the master chain ([`MASTER_SLOT`]: audio effects only,
    /// fed the slots' mix).
    slots: [SlotRuntime; SLOT_COUNT + 1],
    /// The master gain (volume times boost) at the end of the last block, and
    /// the volume and boost it heads for.
    master_gain: f32,
    master_target: f32,
    master_muted: bool,
    boost: f32,
    click: Click,
    limiter: Limiter,
    midi_batch: Vec<RoutedMidi>,
    /// Plugins taken out of a chain, handed back to the control thread to drop —
    /// a plugin's teardown can deallocate or block.
    retired_tx: Producer<BoxedPlugin>,
    /// Plugins lent to the control thread (see [`RackCommand::Lend`]).
    lent_tx: Producer<BoxedPlugin>,
    channels: usize,
    max_block_size: usize,
    meters: Arc<Meters>,
    slot_meters: [Meter; SLOT_COUNT],
    master_meter: MasterMeter,
}

/// The master section's settings a rack starts with.
pub(crate) struct MasterSettings {
    pub gain: f32,
    pub muted: bool,
    pub limiter: bool,
    pub boost: f32,
}

impl Rack {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        settings: &[SlotSettings; SLOT_COUNT],
        master: MasterSettings,
        sample_rate: f64,
        click: Click,
        limiter: Limiter,
        retired_tx: Producer<BoxedPlugin>,
        lent_tx: Producer<BoxedPlugin>,
        channels: usize,
        max_block_size: usize,
        midi_capacity: usize,
        meters: Arc<Meters>,
    ) -> Self {
        let mut limiter = limiter;
        limiter.set_enabled(master.limiter);
        Self {
            slots: std::array::from_fn(|slot| {
                let settings = settings.get(slot).copied().unwrap_or_default();
                SlotRuntime {
                    midi_chain: Default::default(),
                    chain: Default::default(),
                    midi_keys: Default::default(),
                    keys: Default::default(),
                    router: MidiRouter::new(settings.filter),
                    // Room for a full callback's input plus `PANIC`.
                    midi: Vec::with_capacity(midi_capacity + PANIC.len()),
                    midi_scratch: Vec::with_capacity(midi_capacity + PANIC.len()),
                    reset_notes: &[],
                    panic: false,
                    gain: if settings.muted { 0.0 } else { settings.gain },
                    target_gain: settings.gain,
                    muted: settings.muted,
                }
            }),
            master_gain: if master.muted { 0.0 } else { master.gain * master.boost },
            master_target: master.gain,
            master_muted: master.muted,
            boost: master.boost,
            click,
            limiter,
            midi_batch: Vec::with_capacity(midi_capacity),
            retired_tx,
            lent_tx,
            channels,
            max_block_size,
            meters,
            slot_meters: std::array::from_fn(|_| Meter::new(sample_rate)),
            master_meter: MasterMeter::new(sample_rate),
        }
    }

    /// Sets the output's channel count, for a rack moved to another stream.
    /// Allocates: only while the rack is off the audio thread.
    pub fn set_channels(&mut self, channels: usize) {
        self.channels = channels;
        self.limiter.set_channels(channels);
    }

    fn retire(&mut self, plugin: Option<BoxedPlugin>) {
        // The queue being full means the control thread hasn't collected in a long
        // while; leaking the plugin then beats running its teardown here.
        if let Some(plugin) = plugin
            && let Err(PushError::Full(plugin)) = self.retired_tx.push(plugin)
        {
            log::warn!("retired plugin queue full, leaking a plugin");
            std::mem::forget(plugin);
        }
    }

    /// Applies one command. Out-of-range indices are ignored rather than trusted —
    /// a panic here would take the audio thread down.
    pub fn apply(&mut self, command: RackCommand) {
        match command {
            // The callback's business; never gets here.
            RackCommand::Detach => {}
            RackCommand::SetInstrument { slot, key, plugin } => {
                let Some(runtime) = self.slots.get_mut(slot) else {
                    return;
                };
                // The new instrument never got the old one's note-ons.
                runtime.router.clear_held();
                runtime.keys[0] = plugin.is_some().then_some(key);
                let old = std::mem::replace(&mut runtime.chain[0], plugin);
                self.retire(old);
            }
            RackCommand::MasterGain(gain) => self.master_target = gain,
            RackCommand::MasterMute(muted) => self.master_muted = muted,
            RackCommand::Limiter { enabled, boost } => {
                self.limiter.set_enabled(enabled);
                self.boost = boost;
            }
            RackCommand::LimiterLookahead(seconds) => self.limiter.set_lookahead(seconds),
            RackCommand::Metronome(settings) => self.click.set(settings),
            RackCommand::Panic => {
                for runtime in &mut self.slots[..SLOT_COUNT] {
                    runtime.router.clear_held();
                    runtime.reset_notes = &PANIC;
                    runtime.panic = true;
                }
            }
            RackCommand::InsertEffect {
                slot,
                section,
                index,
                key,
                plugin,
            } => {
                let Some(runtime) = self.slots.get_mut(slot) else {
                    return self.retire(Some(plugin));
                };
                let (chain, keys) = runtime.section_mut(section);
                if index < chain.len() && chain[chain.len() - 1].is_none() {
                    chain[index..].rotate_right(1);
                    chain[index] = Some(plugin);
                    keys[index..].rotate_right(1);
                    keys[index] = Some(key);
                    runtime.reset_notes_if(section == Section::Midi);
                } else {
                    self.retire(Some(plugin));
                }
            }
            RackCommand::RemoveEffect {
                slot,
                section,
                index,
            } => {
                let Some(runtime) = self.slots.get_mut(slot) else {
                    return;
                };
                let (chain, keys) = runtime.section_mut(section);
                if index >= chain.len() {
                    return;
                }
                let old = chain[index].take();
                chain[index..].rotate_left(1);
                keys[index] = None;
                keys[index..].rotate_left(1);
                runtime.reset_notes_if(section == Section::Midi);
                self.retire(old);
            }
            RackCommand::MoveEffect {
                slot,
                section,
                from,
                to,
            } => {
                let Some(runtime) = self.slots.get_mut(slot) else {
                    return;
                };
                let (chain, keys) = runtime.section_mut(section);
                if from < chain.len() && to < chain.len() {
                    if from < to {
                        chain[from..=to].rotate_left(1);
                        keys[from..=to].rotate_left(1);
                    } else {
                        chain[to..=from].rotate_right(1);
                        keys[to..=from].rotate_right(1);
                    }
                    runtime.reset_notes_if(section == Section::Midi);
                }
            }
            RackCommand::Param {
                slot,
                position,
                change,
                copies_only,
            } => {
                if let Some(plugin) = self
                    .slots
                    .get_mut(slot)
                    .and_then(|runtime| runtime.plugin_mut(position))
                {
                    if copies_only {
                        plugin.set_param_on_copies(change.param_id, change.value);
                    } else {
                        plugin.set_param(change.param_id, change.value);
                    }
                }
            }
            RackCommand::Filter { slot, filter } => {
                if let Some(runtime) = self.slots.get_mut(slot) {
                    runtime.router.set_filter(filter);
                }
            }
            RackCommand::Gain { slot, gain } => {
                if let Some(runtime) = self.slots.get_mut(slot) {
                    runtime.target_gain = gain;
                }
            }
            RackCommand::Mute { slot, muted } => {
                if let Some(runtime) = self.slots.get_mut(slot) {
                    runtime.muted = muted;
                }
            }
            RackCommand::Lend { slot, position } => {
                let Some(place) = self.slots.get_mut(slot).and_then(|runtime| runtime.place_mut(position))
                else {
                    return;
                };
                if let Some(plugin) = place.take()
                    && let Err(PushError::Full(plugin)) = self.lent_tx.push(plugin)
                {
                    // Nobody's waiting for this many; keep playing it.
                    *place = Some(plugin);
                }
            }
            RackCommand::Return {
                slot,
                position,
                plugin,
            } => {
                let Some(runtime) = self.slots.get_mut(slot) else {
                    return self.retire(Some(plugin));
                };
                // Notes that ended while it was away never reached it.
                runtime.reset_notes_if(position == ChainPosition::Instrument);
                match runtime.place_mut(position) {
                    Some(place) if place.is_none() => *place = Some(plugin),
                    _ => self.retire(Some(plugin)),
                }
            }
        }
    }

    /// Applies a value from the mapping thread; one for a plugin that's gone
    /// (removed, or lent meanwhile) is dropped.
    pub fn apply_mapped(&mut self, command: MapperCommand) {
        match command {
            MapperCommand::Param { key, change } => {
                if let Some(plugin) = self.slots.iter_mut().find_map(|runtime| runtime.plugin_by_key(key)) {
                    plugin.set_param(change.param_id, change.value);
                }
            }
            MapperCommand::Volume { slot, gain } if slot == MASTER_SLOT => self.master_target = gain,
            MapperCommand::Volume { slot, gain } => {
                if let Some(runtime) = self.slots[..SLOT_COUNT].get_mut(slot) {
                    runtime.target_gain = gain;
                }
            }
        }
    }

    /// Renders one callback: drains MIDI, runs every slot's chain, and sums the
    /// slots' outputs (each at its gain) into the interleaved `data`.
    /// Notes a callback's size (`samples`, interleaved) and how long until
    /// what it writes plays, for [`crate::Engine::latency`].
    pub fn note_timing(&self, samples: usize, output_delay: std::time::Duration) {
        self.meters.set_timing(samples / self.channels.max(1), output_delay);
    }

    pub fn render(&mut self, midi_rx: &mut Consumer<RoutedMidi>, data: &mut [f32]) {
        self.midi_batch.clear();
        while let Ok(event) = midi_rx.pop() {
            self.midi_batch.push(event);
        }
        for runtime in &mut self.slots[..SLOT_COUNT] {
            runtime.midi.clear();
            // The MIDI effects get a panic too (an arpeggiator holding notes);
            // without any, the instrument gets it through `reset_notes`.
            if std::mem::take(&mut runtime.panic) && runtime.midi_chain[0].is_some() {
                runtime.midi.extend(PANIC.iter().filter_map(|bytes| MidiEvent::from_raw(0, bytes)));
            }
            for routed in &self.midi_batch {
                if runtime.midi.len() < runtime.midi.capacity()
                    && let Some(event) = runtime.router.route(routed.inputs, &routed.event)
                {
                    runtime.midi.push(event);
                }
            }
        }

        let channels = self.channels;
        // The backend can hand back a buffer spanning more frames than
        // `max_block_size` in one callback (observed with a Bluetooth output
        // device, whose negotiated period can reach/exceed it) — render it as
        // multiple `process` calls instead of silently leaving the tail of `data`
        // unwritten. Only the first sub-block gets this callback's freshly drained
        // MIDI; later sub-blocks get none, since no further real time has passed
        // for them (see "MIDI events always get frame_offset = 0" in CLAUDE.md).
        for (chunk_index, data_chunk) in data.chunks_mut(channels * self.max_block_size).enumerate()
        {
            let frames = data_chunk.len() / channels;
            data_chunk.fill(0.0);
            // Every plugin (the master chain's too) gets the metronome's time
            // for this sub-block; the click moves on after them.
            let transport = self.click.transport();
            for runtime in &mut self.slots {
                for plugin in runtime.midi_chain.iter_mut().chain(runtime.chain.iter_mut()).flatten() {
                    plugin.set_transport(&transport);
                }
            }
            for (slot, runtime) in self.slots[..SLOT_COUNT].iter_mut().enumerate() {
                let input: &[MidiEvent] = if chunk_index == 0 { &runtime.midi } else { &[] };
                let midi = process_midi_chain(
                    &mut runtime.midi_chain,
                    input,
                    &mut runtime.midi_scratch,
                    std::mem::take(&mut runtime.reset_notes),
                    frames,
                );
                let Some(last) = process_chain(&mut runtime.chain, None, midi, frames) else {
                    continue;
                };
                let output_stage = runtime.chain[last].as_deref().unwrap();
                let output_channels = output_stage.audio_output_count();
                let target_gain = runtime.target();
                if output_channels > 0 {
                    let (from, step) = (runtime.gain, (target_gain - runtime.gain) / frames as f32);
                    for channel in 0..channels {
                        let rendered = output_stage.audio_output(channel % output_channels);
                        for (frame_index, (frame, sample)) in
                            data_chunk.chunks_mut(channels).zip(rendered).enumerate()
                        {
                            frame[channel] += sample * (from + step * frame_index as f32);
                        }
                    }
                    // Left and right as they go into the mix (a mono output's
                    // one channel on both).
                    self.slot_meters[slot].measure_slot(&self.meters, slot, frames, |side| {
                        let channel = (side % channels) % output_channels;
                        let rendered = &output_stage.audio_output(channel)[..frames];
                        rendered.iter().enumerate().map(move |(i, sample)| sample * (from + step * i as f32))
                    });
                }
                runtime.gain = target_gain;
            }
            self.render_master(data_chunk, frames);
            self.click.render(data_chunk, channels);
            self.limiter.process(data_chunk);
            let min_gain = self.limiter.take_min_gain();
            self.master_meter.measure(&self.meters, data_chunk, channels, min_gain);
        }
    }

    /// Runs the slots' mix in `data` through the master chain, if any, and
    /// applies the master gain and the boost (the limiter's drive).
    fn render_master(&mut self, data: &mut [f32], frames: usize) {
        let channels = self.channels;
        let master = &mut self.slots[MASTER_SLOT];
        if let Some(last) = process_chain(&mut master.chain, Some((data, channels)), &[], frames) {
            let output_stage = master.chain[last].as_deref().unwrap();
            let output_channels = output_stage.audio_output_count();
            for channel in 0..channels {
                let samples = data.iter_mut().skip(channel).step_by(channels);
                if output_channels == 0 {
                    samples.for_each(|sample| *sample = 0.0);
                } else {
                    let rendered = output_stage.audio_output(channel % output_channels);
                    samples.zip(rendered).for_each(|(sample, rendered)| *sample = *rendered);
                }
            }
        }
        let target = if self.master_muted { 0.0 } else { self.master_target * self.boost };
        let gain_step = (target - self.master_gain) / frames as f32;
        for (frame_index, frame) in data.chunks_mut(channels).enumerate() {
            let gain = self.master_gain + gain_step * frame_index as f32;
            frame.iter_mut().for_each(|sample| *sample *= gain);
        }
        self.master_gain = target;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use live_keys_core::{ALL_INPUTS, ring_buffer};
    use std::sync::atomic::Ordering;

    const BLOCK: usize = 16;

    /// Outputs `op` applied to its input (a source ignores input), plus its one
    /// parameter. Stereo in/out.
    struct Fake {
        op: fn(f32) -> f32,
        offset: f32,
        inputs: Vec<Vec<f32>>,
        outputs: Vec<Vec<f32>>,
        frames: usize,
    }

    fn fake(op: fn(f32) -> f32) -> BoxedPlugin {
        Box::new(Fake {
            op,
            offset: 0.0,
            inputs: vec![vec![0.0; BLOCK]; 2],
            outputs: vec![vec![0.0; BLOCK]; 2],
            frames: 0,
        })
    }

    impl HostedPlugin for Fake {
        fn name(&self) -> &str {
            "fake"
        }
        fn audio_output_count(&self) -> usize {
            2
        }
        fn audio_input_count(&self) -> usize {
            2
        }
        fn audio_input_mut(&mut self, channel: usize) -> &mut [f32] {
            &mut self.inputs[channel]
        }
        fn process(&mut self, _midi_in: &[MidiEvent], frames: usize) {
            for (input, output) in self.inputs.iter().zip(&mut self.outputs) {
                for (i, o) in input[..frames].iter().zip(&mut output[..frames]) {
                    *o = (self.op)(*i) + self.offset;
                }
            }
            self.frames = frames;
        }
        fn audio_output(&self, channel: usize) -> &[f32] {
            &self.outputs[channel][..self.frames]
        }
        fn set_param(&mut self, _id: u32, value: f32) {
            self.offset = value;
        }
    }

    fn rack() -> Rack {
        let (retired_tx, _retired_rx) = ring_buffer(64);
        let (lent_tx, _lent_rx) = ring_buffer(4);
        let click = Click::new(Default::default(), 48_000.0, Arc::default());
        // Off and without look-ahead: the tests' levels go over the ceiling,
        // and their output is read in the block it's rendered in.
        let limiter = Limiter::with_window(48_000.0, 2, 1, false);
        let master = MasterSettings { gain: 1.0, muted: false, limiter: false, boost: 1.0 };
        Rack::new(&Default::default(), master, 48_000.0, click, limiter, retired_tx, lent_tx, 2, BLOCK, 16, Default::default())
    }

    /// A fresh plugin key.
    fn key() -> PluginKey {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        NEXT.fetch_add(1, Ordering::Relaxed)
    }

    /// Renders one block and returns slot 0's first output sample (every slot but
    /// 0 is empty).
    fn render(rack: &mut Rack) -> f32 {
        let (_midi_tx, mut midi_rx) = ring_buffer::<RoutedMidi>(1);
        let mut data = vec![0.0; 2 * BLOCK];
        rack.render(&mut midi_rx, &mut data);
        assert!(data.iter().all(|&s| s == data[0]), "every sample should match");
        data[0]
    }

    /// Returns the effect's key.
    fn insert(rack: &mut Rack, index: usize, op: fn(f32) -> f32) -> PluginKey {
        let key = key();
        rack.apply(RackCommand::InsertEffect {
            slot: 0,
            section: Section::Audio,
            index,
            key,
            plugin: fake(op),
        });
        key
    }

    fn mapped_param(rack: &mut Rack, key: PluginKey, value: f32) {
        let change = ParamChange { param_id: 0, value };
        rack.apply_mapped(MapperCommand::Param { key, change });
    }

    const ONE: fn(f32) -> f32 = |_| 1.0;
    const PLUS_ONE: fn(f32) -> f32 = |x| x + 1.0;
    const TIMES_TWO: fn(f32) -> f32 = |x| x * 2.0;

    #[test]
    fn effects_process_in_chain_order() {
        let mut rack = rack();
        rack.apply(RackCommand::SetInstrument {
            slot: 0,
            key: key(),
            plugin: Some(fake(ONE)),
        });
        assert_eq!(render(&mut rack), 1.0);
        insert(&mut rack, 0, PLUS_ONE);
        insert(&mut rack, 1, TIMES_TWO);
        assert_eq!(render(&mut rack), 4.0); // (1 + 1) * 2

        rack.apply(RackCommand::MoveEffect {
            slot: 0,
            section: Section::Audio,
            from: 1,
            to: 0,
        });
        assert_eq!(render(&mut rack), 3.0); // 1 * 2 + 1

        rack.apply(RackCommand::RemoveEffect {
            slot: 0,
            section: Section::Audio,
            index: 0,
        });
        assert_eq!(render(&mut rack), 2.0); // 1 + 1

        insert(&mut rack, 0, TIMES_TWO);
        assert_eq!(render(&mut rack), 3.0); // 1 * 2 + 1
    }

    #[test]
    fn mapped_params_follow_their_plugin() {
        let mut rack = rack();
        rack.apply(RackCommand::SetInstrument { slot: 0, key: key(), plugin: Some(fake(ONE)) });
        let plus = insert(&mut rack, 0, PLUS_ONE);
        let times = insert(&mut rack, 1, TIMES_TWO);
        assert_eq!(render(&mut rack), 4.0); // (1 + 1) * 2
        rack.apply(RackCommand::MoveEffect { slot: 0, section: Section::Audio, from: 1, to: 0 });
        mapped_param(&mut rack, plus, 10.0);
        assert_eq!(render(&mut rack), 13.0); // 1 * 2 + 1 + 10
        rack.apply(RackCommand::RemoveEffect { slot: 0, section: Section::Audio, index: 1 });
        // Gone: dropped, not applied to what took its place.
        mapped_param(&mut rack, plus, 20.0);
        assert_eq!(render(&mut rack), 2.0);
        mapped_param(&mut rack, times, 1.0);
        assert_eq!(render(&mut rack), 3.0);
    }

    #[test]
    fn mute_holds_whatever_the_volume() {
        let mut rack = rack();
        rack.apply(RackCommand::SetInstrument { slot: 0, key: key(), plugin: Some(fake(ONE)) });
        rack.apply(RackCommand::Mute { slot: 0, muted: true });
        render_ramp(&mut rack);
        rack.apply_mapped(MapperCommand::Volume { slot: 0, gain: 0.5 });
        render_ramp(&mut rack);
        assert_eq!(render(&mut rack), 0.0);
        rack.apply(RackCommand::Mute { slot: 0, muted: false });
        render_ramp(&mut rack);
        assert_eq!(render(&mut rack), 0.5);
    }

    /// Renders a block, for a gain change to ramp in.
    fn render_ramp(rack: &mut Rack) {
        let (_midi_tx, mut midi_rx) = ring_buffer::<RoutedMidi>(1);
        rack.render(&mut midi_rx, &mut [0.0; 2 * BLOCK]);
    }

    #[test]
    fn master_chain_processes_the_mix() {
        let mut rack = rack();
        for slot in [0, 1] {
            rack.apply(RackCommand::SetInstrument { slot, key: key(), plugin: Some(fake(ONE)) });
        }
        rack.apply(RackCommand::InsertEffect {
            slot: MASTER_SLOT,
            section: Section::Audio,
            index: 0,
            key: key(),
            plugin: fake(TIMES_TWO),
        });
        assert_eq!(render(&mut rack), 4.0); // (1 + 1) * 2
        rack.apply(RackCommand::MasterGain(0.5));
        render_ramp(&mut rack);
        assert_eq!(render(&mut rack), 2.0);
    }

    #[test]
    fn chain_without_instrument_starts_from_silence() {
        let mut rack = rack();
        insert(&mut rack, 0, PLUS_ONE);
        assert_eq!(render(&mut rack), 1.0);
        rack.apply(RackCommand::SetInstrument {
            slot: 0,
            key: key(),
            plugin: Some(fake(ONE)),
        });
        assert_eq!(render(&mut rack), 2.0);
    }

    #[test]
    fn full_chain_rejects_another_effect() {
        let mut rack = rack();
        for index in 0..MAX_EFFECTS {
            insert(&mut rack, index, PLUS_ONE);
        }
        insert(&mut rack, 0, TIMES_TWO);
        assert_eq!(render(&mut rack), MAX_EFFECTS as f32);
    }

    /// A MIDI effect applying `op` to every note number.
    struct FakeMidiEffect {
        op: fn(u8) -> u8,
        out: Vec<MidiEvent>,
    }

    impl HostedPlugin for FakeMidiEffect {
        fn name(&self) -> &str {
            "fake midi"
        }
        fn audio_output_count(&self) -> usize {
            0
        }
        fn audio_input_count(&self) -> usize {
            0
        }
        fn audio_input_mut(&mut self, _channel: usize) -> &mut [f32] {
            &mut []
        }
        fn process(&mut self, midi_in: &[MidiEvent], _frames: usize) {
            self.out.clear();
            for event in midi_in {
                let mut bytes = [0; 3];
                bytes[..event.as_slice().len()].copy_from_slice(event.as_slice());
                if bytes[0] & 0xE0 == 0x80 {
                    bytes[1] = (self.op)(bytes[1]);
                }
                self.out.extend(MidiEvent::from_raw(0, &bytes[..event.as_slice().len()]));
            }
        }
        fn audio_output(&self, _channel: usize) -> &[f32] {
            &[]
        }
        fn midi_output(&self) -> &[MidiEvent] {
            &self.out
        }
        fn set_param(&mut self, _id: u32, _value: f32) {}
    }

    /// An instrument whose output is the last note-on it got, or -1 right after
    /// an all-notes-off on channel 1.
    struct FakeInstrument {
        level: f32,
        outputs: Vec<f32>,
    }

    impl HostedPlugin for FakeInstrument {
        fn name(&self) -> &str {
            "fake instrument"
        }
        fn audio_output_count(&self) -> usize {
            1
        }
        fn audio_input_count(&self) -> usize {
            0
        }
        fn audio_input_mut(&mut self, _channel: usize) -> &mut [f32] {
            &mut []
        }
        fn process(&mut self, midi_in: &[MidiEvent], frames: usize) {
            for event in midi_in {
                match event.as_slice() {
                    [0x90, note, _] => self.level = f32::from(*note),
                    [0xB0, 123, 0] => self.level = -1.0,
                    _ => {}
                }
            }
            self.outputs[..frames].fill(self.level);
        }
        fn audio_output(&self, _channel: usize) -> &[f32] {
            &self.outputs
        }
        fn set_param(&mut self, _id: u32, _value: f32) {}
    }

    #[test]
    fn midi_effects_process_in_order_and_reset_notes_on_change() {
        let mut rack = rack();
        rack.apply(RackCommand::SetInstrument {
            slot: 0,
            key: key(),
            plugin: Some(Box::new(FakeInstrument {
                level: 0.0,
                outputs: vec![0.0; BLOCK],
            })),
        });
        for (index, op) in [(0, (|n| n + 1) as fn(u8) -> u8), (1, |n| n * 2)] {
            rack.apply(RackCommand::InsertEffect {
                slot: 0,
                section: Section::Midi,
                index,
                key: key(),
                plugin: Box::new(FakeMidiEffect {
                    op,
                    out: Vec::with_capacity(16),
                }),
            });
        }
        let (mut midi_tx, mut midi_rx) = ring_buffer::<RoutedMidi>(4);
        let mut play = |rack: &mut Rack, note: Option<u8>| {
            if let Some(note) = note {
                let event = MidiEvent::from_raw(0, &[0x90, note, 100]).unwrap();
                midi_tx.push(RoutedMidi { inputs: ALL_INPUTS, event }).unwrap();
            }
            let mut data = vec![0.0; 2 * BLOCK];
            rack.render(&mut midi_rx, &mut data);
            data[0]
        };

        // The inserts changed the MIDI chain: the instrument is reset first, then
        // gets the note.
        assert_eq!(play(&mut rack, Some(10)), 22.0); // (10 + 1) * 2
        rack.apply(RackCommand::MoveEffect {
            slot: 0,
            section: Section::Midi,
            from: 1,
            to: 0,
        });
        assert_eq!(play(&mut rack, None), -1.0); // reset, no note
        assert_eq!(play(&mut rack, Some(10)), 21.0); // 10 * 2 + 1
    }

    /// One input, one output: `op` of the input plus its parameter.
    struct Mono {
        op: fn(f32) -> f32,
        offset: f32,
        input: Vec<f32>,
        output: Vec<f32>,
        frames: usize,
    }

    fn mono(op: fn(f32) -> f32) -> BoxedPlugin {
        Box::new(Mono { op, offset: 0.0, input: vec![0.0; BLOCK], output: vec![0.0; BLOCK], frames: 0 })
    }

    impl HostedPlugin for Mono {
        fn name(&self) -> &str {
            "mono"
        }
        fn audio_output_count(&self) -> usize {
            1
        }
        fn audio_input_count(&self) -> usize {
            1
        }
        fn audio_input_mut(&mut self, _channel: usize) -> &mut [f32] {
            &mut self.input
        }
        fn process(&mut self, _midi_in: &[MidiEvent], frames: usize) {
            for (i, o) in self.input[..frames].iter().zip(&mut self.output[..frames]) {
                *o = (self.op)(*i) + self.offset;
            }
            self.frames = frames;
        }
        fn audio_output(&self, _channel: usize) -> &[f32] {
            &self.output[..self.frames]
        }
        fn set_param(&mut self, _id: u32, value: f32) {
            self.offset = value;
        }
    }

    /// A source playing 1 on the left and 3 on the right.
    struct LeftRight {
        outputs: [Vec<f32>; 2],
    }

    impl HostedPlugin for LeftRight {
        fn name(&self) -> &str {
            "left-right"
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
        fn process(&mut self, _midi_in: &[MidiEvent], frames: usize) {
            self.outputs[0][..frames].fill(1.0);
            self.outputs[1][..frames].fill(3.0);
        }
        fn audio_output(&self, channel: usize) -> &[f32] {
            &self.outputs[channel]
        }
        fn set_param(&mut self, _id: u32, _value: f32) {}
    }

    /// Renders one block; slot 0's left and right output.
    fn render_stereo(rack: &mut Rack) -> (f32, f32) {
        let (_midi_tx, mut midi_rx) = ring_buffer::<RoutedMidi>(1);
        let mut data = vec![0.0; 2 * BLOCK];
        rack.render(&mut midi_rx, &mut data);
        (data[2 * BLOCK - 2], data[2 * BLOCK - 1])
    }

    #[test]
    fn mono_effects_run_once_per_channel() {
        let mut rack = rack();
        let source = Box::new(LeftRight { outputs: [vec![0.0; BLOCK], vec![0.0; BLOCK]] });
        rack.apply(RackCommand::SetInstrument { slot: 0, key: key(), plugin: Some(source) });
        let replicated = Box::new(Replicated::new(vec![mono(TIMES_TWO), mono(TIMES_TWO)]));
        let effect = key();
        rack.apply(RackCommand::InsertEffect { slot: 0, section: Section::Audio, index: 0, key: effect, plugin: replicated });
        assert_eq!(render_stereo(&mut rack), (2.0, 6.0));

        // Parameters reach every instance; an edit the first applied itself, the others.
        let param = |value, copies_only| RackCommand::Param {
            slot: 0,
            position: ChainPosition::Effect(0),
            change: ParamChange { param_id: 0, value },
            copies_only,
        };
        rack.apply(param(10.0, false));
        assert_eq!(render_stereo(&mut rack), (12.0, 16.0));
        rack.apply(param(20.0, true));
        assert_eq!(render_stereo(&mut rack), (12.0, 26.0));
        mapped_param(&mut rack, effect, 0.0);
        assert_eq!(render_stereo(&mut rack), (2.0, 6.0));

        // One that runs alone (no second instance) gets the channels' mix.
        rack.apply(RackCommand::RemoveEffect { slot: 0, section: Section::Audio, index: 0 });
        rack.apply(RackCommand::InsertEffect { slot: 0, section: Section::Audio, index: 0, key: key(), plugin: mono(TIMES_TWO) });
        assert_eq!(render_stereo(&mut rack), (4.0, 4.0)); // (1 + 3) / 2 * 2
    }
}
