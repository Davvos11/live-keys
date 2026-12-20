# Engine: `crates/engine`

Detailed reference; CLAUDE.md has the summary. Keep this in step with the code, like CLAUDE.md.

## crates/engine (live-keys-engine)

The real-time wiring (`cpal` + `midir` + an
`Lv2Host` + a `Vst3Host`) shared by both the CLI and the GUI, so there's exactly one implementation instead of
two drifting copies. It's a fixed rack of `SLOT_COUNT` (6) slots sharing one output stream;
each slot is a serial **chain** in two `Section`s around an instrument: up to
`MAX_MIDI_EFFECTS` (8) MIDI effects in front of it, each fed the previous one's MIDI, and up
to `MAX_EFFECTS` (8) audio effects after it, each fed the previous plugin's audio. After
the slots comes the **master chain**: up to `MAX_EFFECTS` audio effects fed the slots' mix,
then the master gain (0 when muted) times the **boost**, then the metronome's click, then the
**master limiter** (`limiter.rs`), the output's last stage. It's addressed as slot
`MASTER_SLOT` (= `SLOT_COUNT`) wherever a slot index goes — `add_effect` (audio effects
only)/`remove_effect`/`move_effect`, `Engine::slot`, `RackCommand`s — so presets, plugin
GUIs, lending and stream restarts work for its plugins unchanged; `load_instrument`,
`set_slot_filter`/`set_slot_gain`, `take_slot_peak` and `take_slot_levels` reject it. Split in two:
- `rack.rs` — the audio-thread side. `Rack` owns every slot's `SlotRuntime`: the MIDI
  chain as a fixed `[Option<BoxedPlugin>; MAX_MIDI_EFFECTS]`, the audio chain as a fixed
  `[Option<BoxedPlugin>; 1 + MAX_EFFECTS]` (index 0 = instrument, effects contiguous from 1),
  the slot's `MidiRouter`, pre-allocated MIDI buffers, and its gain. `Rack::apply` takes one
  `RackCommand` (`SetInstrument`, `InsertEffect`/`RemoveEffect`/`MoveEffect` with a
  `Section`, `Param { slot, position: ChainPosition, .. }`, `Filter`, `Gain`/`Mute`,
  `MasterGain`/`MasterMute` — volume and mute are apart, so a volume set from elsewhere can't
  unmute —, `Limiter { enabled, boost }`, `LimiterLookahead`, `Metronome`, `Panic`) —
  insert/remove/move are `rotate_left`/`rotate_right` on the section's slice of the fixed
  array, so no allocation; out-of-range indices are ignored rather than trusted (a panic
  would kill the audio thread). `Rack::render` drains MIDI, runs it through each slot's
  router, then per sub-chunk runs the MIDI chain (`process_midi_chain`: every MIDI effect
  runs every sub-chunk, even with no input, since arpeggiators/delays emit MIDI on their own;
  each one's `midi_output` is copied into a scratch buffer as the next one's input) and then
  the audio chain in order — every audio stage gets the MIDI chain's output (effects too: most
  ignore it, some need it) and its inputs
  filled from the previous stage's outputs by `feed_inputs` (channels wrap around: mono →
  stereo duplicates; a stage with one input — a mono-in, stereo-out reverb — gets the mean
  of all the source's channels; zeroed when there's no previous stage,
  e.g. effects in a slot without an instrument) — and *sums* the last stage's output, times
  the slot's gain, into cpal's interleaved buffer. Gain changes ramp linearly across one block
  so fader moves don't click. Each slot's output, as it goes into the mix (after its gain,
  left and right), is metered (`meter.rs`, below). **Whenever the MIDI chain changes** (insert/remove/move), the
  instrument's next block is preceded by CC 123 (all notes off) on all 16 channels: notes a
  removed transposer shifted, or an arpeggiator started, would otherwise never get their
  note-off — the router's note-off tracking only covers what enters the MIDI chain. **MIDI
  panic** (`RackCommand::Panic`, `Engine::panic`) sends `PANIC` — CC 64, 120, 121 and 123,
  value 0, on all 16 channels — to every slot's instrument (and to its first MIDI effect, if
  any) and clears the routers' held notes. After the slots, `render_master` feeds the mix
  (interleaved, channels wrapped like `feed_inputs`) to the master chain's first effect,
  copies the last one's output back, and ramps the master gain (volume × boost) like a slot's;
  then the click is added, the limiter runs, and the result is metered. Unit-tested with fake
  plugins whose output reveals processing order (master chain included; the tests' rack has
  the limiter off and without look-ahead).
  **Mono effects are replicated**, as Ardour does with a plugin narrower than its track: an
  audio effect with one audio input and one output (`Replicated::fits`; ZamDelay, ZamTube,
  LSP's and x42's "Mono" variants) put into an audio section — a slot's or the master's — is
  instantiated `REPLICAS` (2) times by `Engine::add_effect` (`Engine::replicate`, off the
  audio thread like any load; stream restarts and sessions go through it too) and runs as one
  `Replicated` (`rack.rs`), a `HostedPlugin` over the instances: input/output channel `n` is
  instance `n`'s, `process`, MIDI, `set_param` and `set_transport` go to all, `midi_output`
  is the first's; nothing allocates. The first instance stands for all on the control side:
  its `PluginEditor` is the meta's (GUI, inline display, control outputs/meters, presets and
  state files saved, CLAP remote controls and indications), the others' main-thread halves
  are kept as `Replica`s in the meta (`LoadedPluginMeta::instances`). So: every parameter
  change from the host (sliders, MIDI learn's mapping thread, presets without state) reaches
  every instance through the rack; a plugin GUI's edits do too (`send_param_change`) — for
  CLAP, whose first instance applied its GUI's edit itself, as `RackCommand::Param {
  copies_only }` (`HostedPlugin::set_param_on_copies`); an LV2 GUI's atoms (`send_ui_atom`)
  go to every instance's GUI channel, and what the others report is drained and dropped
  (`drain_ui_events`); `restore` (presets, state files) loads into every instance — LV2 with
  state while the whole `Replicated` is lent, VST3/CLAP through each controller —, and
  `idle_plugins` pumps the other CLAP controllers too. The saved format doesn't change: a
  state saved from one instance loads into both, so sessions from before load replicated. A
  plugin whose second instance fails to load runs alone, on the channels' mean. MIDI
  effects and instruments are never replicated; other layouts (1 in / 2 out, 2 in / 1 out —
  LV2 counts a sidechain input as an audio input, so a mono LV2 sidechain compressor is one —)
  run once, as before. The `mono_effects` example checks it with real plugins.
- `limiter.rs` — the master limiter (`Limiter`), so nothing the rack plays clips at the
  converter: a stereo-linked look-ahead brickwall at `CEILING_DB` (−1 dBFS, room for a
  resampler's inter-sample peaks), look-ahead `DEFAULT_LOOKAHEAD_SECONDS` (1 ms, its
  latency; settable from `MIN_LOOKAHEAD_SECONDS` to `MAX_LOOKAHEAD_SECONDS`, 1–5 ms, with
  `Engine::set_limiter_lookahead`: its rings are sized for 5 ms, so a change doesn't
  allocate, and starts over from silence, a gap as long as the delay), release `RELEASE_SECONDS` (80 ms). Each frame's needed gain (ceiling ÷ loudest channel, 1
  below it) goes through a sliding minimum over the window (a monotonic queue in a fixed
  ring), an exponential release, and a moving average over the window, while the audio is
  delayed by window − 1 frames: every gain averaged is at most the needed gain of the frame it
  lands on, so it can't overshoot (a final clamp only catches rounding) and ramps down
  linearly ahead of a peak. Non-finite samples become 0 (a NaN would poison the gain). Off, it
  passes everything but keeps its delay (the gain releases to 1), so switching neither jumps
  nor changes the latency. The **boost** (`Engine::set_master_boost`) is the gain in front of
  it — how hard the mix drives it, so how loud the output gets. The click goes through it too.
  Unit-tested (never over the ceiling, quiet audio only delayed, ramp ahead of a peak, a
  look-ahead change mid-stream, off).
- `meter.rs` — level meters, shared through atomics (`Meters`, in an `Arc` the rack and the
  engine hold): per slot and for the master output, left and right (a mono output's one
  channel on both), the **peak** since the reader last took it (`fetch_max` on the float
  bits; the reader swaps in 0, so no peak is missed) and the running **RMS** (an exponential
  average of the square over `RMS_SECONDS`, 300 ms, folded in per block); for the master also
  the **momentary loudness** (BS.1770 K-weighting — both biquads derived for any sample rate
  from their analogue parameters, as libebur128 does — then an exponential average over
  `LOUDNESS_SECONDS`, 400 ms, standing in for R128's rectangular window; LUFS) and the
  limiter's deepest **gain reduction** since the last read. Also the last audio callback's
  size and output delay (`Meters::set_timing`, from cpal's callback and playback timestamps:
  how long until what a callback writes plays, as the device reports it), for
  `Engine::latency`. Read with
  `Engine::take_slot_levels`/`take_master_levels` (`Levels`, `MasterLevels`). Per-block work
  only besides the per-sample sums. Unit-tested (the K-weighting's coefficients at 48 kHz, and
  BS.1770's check: a full-scale 997 Hz sine in one channel reads −3.01 LUFS).
- `metronome.rs` — the metronome: `MetronomeSettings` (playing, BPM within
  `MIN_BPM`..=`MAX_BPM` (20–300), beats per bar, `Subdivision`, linear level) and `Click`,
  which the rack runs after the master gain (so neither the master volume nor its effects
  touch it; the GUI zeroes its level while the master is muted). It counts the position in
  the bar in beats (`f64`, per sample) and starts a decaying sine on each crossing: a high
  accented one on the bar's first beat, a lower one on the other beats, a soft one on
  subdivision clicks (positions measured from the bar's start, so dotted and triplet
  subdivisions realign every bar). Starting it starts a bar. The beat it's on goes to the GUI
  through an atomic (`Engine::metronome_beat`). Allocation-free; unit-tested (click onsets).
  It's also the plugins' transport: `Click::transport` (its tempo and time signature —
  `MetronomeSettings.beat_unit` from the GUI's signature — always; the bar, its start and
  the frames counted while it plays, kept where it stopped, reset when it starts), which
  `Rack::render` hands every plugin of every chain (master included) through
  `HostedPlugin::set_transport` before each sub-block. Unit-tested (`transport_follows_the_clicks`).
- `midi.rs` — **MIDI inputs**: up to `MAX_MIDI_INPUTS` (8) numbered inputs, each fed by a set
  of devices remembered by `midi_device_name` (the port name minus ALSA's trailing
  `client:port` address, which changes when a device is plugged in again). `MidiInputs`
  (owned by the engine, independent of the stream) keeps one `midir` connection per present
  port that's on any input; its callback tags each event with the port's inputs as a mask
  (`RoutedMidi`, an `AtomicU32` updated in place when assignments change) and pushes it into
  the shared MIDI producer — `None` while no stream runs, so events are dropped then.
  `Engine::set_midi_inputs(devices per input)` sets the assignments; `Engine::sync_midi_inputs`
  (the GUI calls it every second) connects devices that appeared and drops ones that went
  away; both return the ports present. So a missing device never fails a plugin load.
  **Control surfaces**: `Engine::set_surface_devices(ports)` names the ports (by
  `midi_device_name`) of the devices the GUI's surfaces panel shows; they're connected too
  (on an input or not), and the callback also sends their events (`SurfaceEvent`: port
  name + `MidiEvent`) to the mapping thread (below; a bounded `mpsc` channel, full =
  dropped). Events of mapped controls are **claimed** (`Claims`: per port, atomic bits per
  channel for CCs, notes, pitch bend and channel pressure, plus `all` for a port a surface
  claims whole) and don't reach the slots, unless their control passes through.
- **MIDI learn** (`docs/design/midi-learn.md`): `mapping.rs` is the logic alone, unit-tested
  — `Mappings` from surfaces and `ControlSetup`s (a control, its `Takeover` — jump, glide,
  pick up —, glide time, pass-through, and `Link`s to targets with a `Mode`: a range —
  mirrored is from > to —, modulate, toggle levels, momentary, momentary modulate), all in
  positions 0..1. Each target has **layers**: a base (set by ranges, toggles and edits
  from elsewhere), the offsets of its modulating links, a momentary override, and the
  effective value they make, which is what it gets. `event` turns a surface event into
  effective values (`take_writes`, each with its base), `set_position` is a target set
  elsewhere — its new base — (links whose control is elsewhere lose it: pick up waits for
  a crossing, glide slides over the glide time, `tick` moving it on), and `take_waiting`
  reports faders and knobs whose target's base is elsewhere, for the GUI's ghost, and
  `take_pick_ups` a pick-up control moved while waiting (which way to move it, for a
  driver's display). `Mappings` keeps a `Reader` per surface (`event(surface, port,
  event)`); a page change shows that page's (and page-less) controls' feedback again.
  A control with feedback (`ControlSetup::feedback`: the surface says it can show a
  value) shows its **light's link**, `ControlSetup::light` — the first whose `Link::light`
  (`Light`: `follows`, `invert`, `lit`, `colour`; the GUI's per-mapping light settings —
  and `dark`, set by the GUI for a slot's mute while the slot has no instrument)
  follows; with one it always jumps and is sent that target's state (turned around —
  1 − p, lit ↔ unlit — when `invert`; never lit when `dark`; a pad or button lit with the
  `lit` value, carried in `Feedback` to `Surface::feedback`) when it changes from
  elsewhere (`take_feedback`; `resync_feedback` sends all, and a page change that page's
  controls, past the output's "same as last sent" check), its own echo ignored; with none following it's sent
  nothing and takes its targets over like a control without feedback.
  `Mappings::mapped` gives a driver each control's colour pair (the light's link's, else
  the first's; `None` unmapped, `Some(None)` the driver's default). The thread sends those through `midir` output
  connections of its own (the device's port by name, opened on first use; at most every
  10 ms per control, no repeats; `Engine::resync_feedback`, which the GUI calls when the
  devices shown or present change, reopens them and sends everything) and reports them
  (`MapperReport::Feedback`, drawn by `SurfacesUi::show_sent`). `mapper.rs` runs it on the
  `midi-mapping` thread, which blocks on its input channel (2 ms ticks while gliding):
  `Engine::set_mappings(MapperSetup)` (`SurfaceSetup`s — device, surface as read, ports
  present with their numbers —, controls, `TargetSpec`s: an `Output` —
  `Param { key, param }`, `Setbfree { key, function }`, `Volume { slot }`, or `Gui` — a
  `ToValue` closure from position to value, and the position now) sets the claims and
  hands the setup over, returning its generation; a target's values go out at once —
  parameters and volumes as `MapperCommand`s on a ring of their own to the audio thread
  (`SharedMapperTx`, set while a stream runs; the `Rack` resolves a parameter's
  `PluginKey` itself, so it can't land on a plugin that replaced it), setBfree functions
  through `SetbfreeSink` on the plugin's second atom ring — and as `MapperReport`s (every
  surface event, `Applied` with the base, `Waiting`) to `Engine::take_mapper_reports`, which records
  applied values (`param_value`, setBfree's record, the slots' gains; a VST3 controller is
  told) before handing them on. `Engine::set_mapped_position` tells the thread of a target
  moved elsewhere. The thread also runs the surfaces' **drivers** (`State::sync_drivers`
  on each setup and resync: a shown device whose surface has a driver and isn't read as
  one port gets one, connected; one no longer shown is disconnected), sending their SysEx
  and messages through the same output connections (`FeedbackOut::raw`), their feedback
  in place of a control's own, and the pick-up hints. `Engine::close_surfaces` (the GUI
  calls it on exit) disconnects every driver and waits for it (500 ms at most).
- `engine.rs` — the control side. `Engine::start` builds the MIDI/command/retired ring
  buffers, hands the MIDI producer to `MidiInputs`, and starts the `cpal` output stream
  (`build_stream`) whose callback is just "apply pending commands, then `rack.render`"
  (re-instantiating every already-loaded plugin against the new stream, at default
  settings, since the sample rate may change). The callback owns an `AudioState` (the
  `Rack` plus its command and MIDI consumers), which **`Engine::switch_output`** moves to
  another output device without reloading anything: it opens the device at the current
  sample rate (`output_config_at`; `Ok(false)` if it can't, nothing changed), queues
  `RackCommand::Detach` — on which the callback hands the boxed state over a one-slot
  ring and plays silence from then on — waits for it (`HANDOFF_TIMEOUT`), sets the new
  channel count and builds the new stream around it (the old one is dropped on a thread).
  Keys, open plugin GUIs and every setting stay; the gap is tens of milliseconds. A
  failed hand-over is an error (the state may be stuck in the old stream, or kept in
  `Engine::orphaned` until the next teardown), after which `start` must follow. The GUI
  tries this first when the device selection changes, falling back to `start` with the
  session saved before and restored after. `load_instrument`/`unload_instrument` (a slot's effects stay)
  and `add_effect(slot, section, id)` (appends)/`remove_effect`/`move_effect` change the
  *running* chain without restarting it; `section_for(id)` gives a plugin's natural section
  from its kind (used by the CLI's `--effect`). The engine keeps a mirror of every chain
  (`SlotChain { midi_effects, instrument, audio_effects }` of `LoadedPluginMeta`), changed only after the corresponding command was successfully
  queued (`push_structural`), so its indices always match the audio side's. One queue carries
  everything, so commands apply in order — a param change queued for a plugin can never land
  on whatever replaced it. Every loaded plugin gets a `PluginKey` (a process-unique `u64`) that
  stays valid however the chain is reordered; param changes and plugin GUIs address plugins by
  key, resolved to `(slot, ChainPosition)` on the control thread at send time — consistent
  with the queue order since the mirror is updated as commands are queued. Per-slot
  `SlotSettings` (filter, linear gain and mute, set via `set_slot_filter`/`set_slot_gain`/
  `set_slot_muted`) belong to
  the slot, not its plugins: the engine keeps them even while stopped or empty and seeds each
  new stream with them.
A plugin taken out of a chain is never dropped on the audio thread — it's pushed onto a
"retired" ring buffer back to the control thread, which drops it in
`Engine::collect_retired` (called on every structural change and from the GUI's poll timer);
if that queue is ever full the plugin is leaked rather than torn down in the callback.
**Lending** (`RackCommand::Lend`/`Return`, `Engine::with_lent`): for work that mustn't overlap
a plugin's processing (LV2 state save/restore), the callback takes the plugin out of its place
— left empty, which the chain already skips: an instrument's slot goes silent, an effect is
bypassed — and hands it over on a "lent" ring; the control thread waits for it (up to
`LEND_TIMEOUT`), does the work, and queues it back (an instrument then gets all-notes-off,
since it missed note-offs). No structural command can interleave: the control thread is
blocked meanwhile. A plugin handed over after the timeout is put back by `collect_retired`.
`Engine`'s `running` field is declared before the hosts on purpose: fields drop in order, and
an LV2 plugin still in the stream or retired queue must not outlive its world (this crashed on
exit before). The callback's
`data` buffer can span more frames than `max_block_size` in one call — observed with a
Bluetooth output device, whose PipeWire-negotiated period can reach/exceed it — so the callback
loops over `data` in `max_block_size`-sized sub-chunks rather than assuming one `process` call
always covers the whole buffer; only the first sub-chunk gets that callback's freshly drained
MIDI, since no further real time has passed for the rest (consistent with the frame_offset
simplification in known-simplifications.md). Getting this wrong previously left the tail of any oversized callback
buffer unwritten — heard as short bursts of correct audio cutting to stale/silent output on
outputs with a large negotiated period. All buffers involved are pre-allocated before
`stream.play()`, never inside the callback. `Engine::list_plugins` merges every format (our
built-in instruments, then LV2, VST3, CLAP); instantiation dispatches on the id (`builtin:`
prefix → `BuiltinHost`, `vst3:` → `Vst3Host`, `clap:` → `ClapHost`, else `Lv2Host`). The
`BuiltinHost` needs no scan; it's made with the others when a scan is installed.
Scanning is a `PluginScan`: `PluginScan::start(extra_dirs)` sets `LV2_PATH` to the default
folders plus the extra ones (see `paths.rs`), builds the LV2 world on a thread of its own and
starts a `Vst3Scan` and a `ClapScan` with the same folders, which `step` advances (VST3,
then CLAP; `true` once all are done);
`Engine::rescan(extra_dirs, formats)` starts one of some formats only, after an install (the
GUI's "Adding it…"; the plugin's format comes from its id, `plugin_format`): the other formats'
hosts stay as they are. For LV2 it lists the bundle folders in `LV2_PATH`
(`Lv2Host::new_bundles`, against those the world was loaded with) and, if there are new ones,
loads just those into the existing world on installing (`Lv2Host::load_bundles`); with none
(a plugin updated in place), or with one gone (a plugin removed), it rebuilds the world as a
whole scan does. Measured on the
developer's machine: a whole rescan 1.35 s (nearly all of it livi reading LSP's ~200 plugins),
loading Surge XT's new LV2 bundle 10 ms, a CLAP or VST3 rescan under 1 ms (modules are cached).
A CLAP rescan keeps the old host's preset-discovery results for plugins found in the same file
(`ClapHost::keep_presets`). `install_plugins` logs how long the scan took.
`Engine::install_plugins(scan)` finishes it and swaps in what it found, leaving the stream and
every loaded plugin alone: VST3 and CLAP hosts are only lists of what was found (modules are
cached process-wide and never unloaded), so they're replaced; `Lv2Host::rescan` replaces the
LV2 world but keeps the host's `Features` (URID map, worker thread), which every instance and
its presets, state and GUI share — an instance from the old world keeps that world alive
through its `livi::Plugin` (lilv's world is reference-counted; the instance is freed before
it, in `Lv2Plugin`'s `Drop`). The preset world is reread on first use. A plugin that's gone
from disk keeps running where it's loaded; it just isn't listed. (Until 2026-12 a rescan
emptied the rack: the old host and its features were dropped with it.)
`Engine::new` scans the default folders before returning (CLI, examples);
`Engine::unscanned` knows no plugins until a scan is installed (the GUI).
`default_plugin_search_paths()` lists every format's default folders (for display);
`build_lv2_path` uses only the LV2 ones. `Engine::slot(slot)` returns that slot's `SlotChain`
and `Engine::plugin(key)` one `LoadedPluginMeta` (key, id, name, format, `params` —
`ParamInfo`s for a parameter-editor UI — and `editor: PluginEditor`, all captured at load time
since the running plugin itself lives in the audio callback). `PluginEditor` is what opening
the plugin's own GUI or handling its presets needs, per format: `Lv2 { plugin, features,
raw_handle, instance }`, `Vst3(Vst3Controller)`, `Clap(ClapController)` or `Builtin { monitor }` (no
GUI of its own — `gui_supported` is false, so the parameter window, or the GUI's own window for
it, and the slot's panel are its UI; `monitor` is what its core shows a GUI as it plays,
`Engine::monitor`; presets and state files through `BuiltinHost`: loading queues every parameter's
value as a param change, saving writes `Engine::param_value`s — no lending, the recorded
values are its whole state). The meta also
records the last value sent per parameter (`Engine::param_value`, falling back to the
default) — every value change goes through `send_param_change`/`set_param`, and preset loads
record theirs — since the running plugin can't be asked (a CLAP one can, on the main thread:
its record is seeded from `ClapController::param_value` at load, since Surge XT reports every
default as 0). Presets: `presets(key)` (`plugin_presets(format, id)` for one that isn't loaded, e.g. the instrument picker's cards), `load_preset(key, id)` (LV2 with state: restored while
lent, port values set on the lent plugin; LV2 without: port values queued as param changes,
no gap; VST3: `set_state` on the controller, then every parameter read back with
`getParamNormalized`; CLAP: preset discovery's `from_location` or a state file's
`set_state`, then every parameter read back with `get_value` — and again once it settles,
see `idle_plugins`), `save_preset(key, name)` (LV2 with state lent; port values from the
record), `delete_preset(key, id)`; `save_state_file(key, dir, stem)`/`load_state_file(key,
path)` are the same for a state file outside the plugin's presets (`<stem>.lv2/` or
`<stem>.vstpreset` or `<stem>.clapstate`), which slot presets are made of. Both loads go through one `restore`
(`StateSource`), both LV2 saves through `save_lv2` (lending, port values). Two ways to change a parameter: `send_param_change(key, id, value)`
only queues it to the audio thread — for edits that *came from* the plugin's own GUI; for a
CLAP plugin, which applied its GUI's edit itself, it only records it — while
`set_param` (host-side edits, e.g. a slider) also tells a VST3 controller, so the plugin's
open editor follows (an open LV2 GUI is told by the GUI crate instead, see below; a CLAP
plugin tells its own GUI). **`idle_plugins(on_edit) -> Vec<PluginKey>`** runs every CLAP
controller's `idle` — call it every ~16 ms from the main thread (the GUI's poll timer, the
CLI's loop, plugin-check's pump) — handing `on_edit` their GUIs' edits (for
`send_param_change`) and returning the plugins whose values it re-read (a late-settling
state, or a VST3 plugin's `restartComponent(kParamValuesChanged)`), for refreshing what
shows them. `suggested_params(key)` is a plugin's suggested parameters as pages (a CLAP
plugin's remote controls; empty otherwise) and `take_suggestions_changed` the plugins whose
pages changed (the GUI's poll timer rebuilds their panels); `set_param_indications(by
plugin)` tells every CLAP plugin which of its parameters a controller drives
(`ClapController::set_indications`; a plugin left out has none).
`send_midi(event)` plays MIDI as if from every MIDI input (the MIDI queue's producer is shared
with the input callback behind a `Mutex`, neither being the audio thread);
`take_slot_peak(slot)` is the slot's loudest sample since the last call, including what
`take_slot_levels` took meanwhile (`unclaimed_peaks`), so a meter and the GUI's silence check
can both read it. `take_slot_levels(slot)` and `take_master_levels()` are the meters (see
`meter.rs`); `set_limiter(on)` (on by default), `set_master_boost(gain)` and
`set_limiter_lookahead(seconds)` set the master limiter, kept across restarts like the
master volume. `latency()` is a note's way from MIDI input to the speakers (`Latency`): the
callback size (MIDI arriving during one waits for the next, up to that long), the measured
output delay, and the limiter's look-ahead; plugins' own look-ahead isn't counted.
`render_inline_display(key, max_w, max_h)` renders an LV2 plugin's inline display and
`inline_display_dirty(key)` says whether it asked to be (main thread only; safe since a
plugin is only dropped after its meta is gone, and lending is on the main thread too).
`send_ui_atom(key, port, atom)` passes an atom from an LV2 plugin's GUI to the plugin, and
`drain_ui_events` hands over everything LV2 plugins wrote to their atom outputs (keyed by
plugin), emptying their channels (`PluginEditor::Lv2 { ui_channel }`);
`drain_control_outputs` hands over their control outputs that changed since the last call
(`PluginEditor::Lv2 { control_outputs }`, a `ControlOutputWatcher`; called at the GUI's pace,
~60 Hz, which is the rate meters move at), and `control_outputs(key)` all of one plugin's,
for a GUI just opened.
**setBfree** (`setbfree.rs`; `SETBFREE_URI`) has no control ports: every setting is an
`sb3:controlmsg` atom object (`sb3:controlkey` string, e.g. `upper.drawbar16`; `sb3:controlval`
int 0..=127) on its `control` input and `notify` output (see "setBfree's protocol" in
`docs/design/plugins.md`). A loaded setBfree gets a `Setbfree` in its `LoadedPluginMeta`
(URIDs from the instance's own `livi::Features` map, the recorded values), and `instantiate`
queues an empty `sb3:uiinit` on its GUI channel at once — setBfree reports nothing before
that, then dumps every function set so far — so every load (stream restarts included) fills
the values. `send_setbfree(key, function, value)` queues a control message and records it
(setBfree doesn't echo the host's), returning the messages as the plugin would report them
on `notify`, which the GUI passes to setBfree's open GUI so that follows host edits — for
`rotary.speed-preset` also the `rotary.speed-select` it implies, since setBfree's GUI draws
its Leslie levers from that and ignores the preset; `drain_ui_events` decodes the plugin's reports into the
record before forwarding them (`special.reinit`, sent on a state restore before a full dump,
clears it; other `special.*` keys are ignored) and marks the plugin for
`take_setbfree_changes`; `send_ui_atom` records setBfree's own GUI's messages the same way.
`setbfree_value(key, function)` reads the record — `None` for functions never set (the dump
only has those). All control-thread work; the atoms travel like a GUI's. `param_text(key, id, value)` is
a value as display text: a VST3 plugin's own (`Vst3Controller::value_text`, unit appended
unless already there; main thread only), a CLAP plugin's own (`ClapController::value_text`,
unit included), else `ParamInfo::format_value`.
`audio.rs`/`midi.rs` hold device/port discovery and selection. `list_outputs` gives the audio
outputs worth choosing (`AudioOutput`: `id`, `name`, `AudioEngine` PipeWire/PulseAudio/JACK/ALSA):
ALSA's `default` as "System default", badged with the server it currently goes to; a sound
server's own device (`pipewire`, `pulse`, `jack`) only when `default` isn't PipeWire already
(under PipeWire all three are PipeWire); and each card's outputs once, as `plughw:CARD=<name>,…`
(direct to the card, with ALSA's conversions to our F32), named by the output alone ("HDMI 0",
"USB Audio"; with the card when two are alike). The rest of ALSA's list is left out: a card's
other devices (`hw`, `front`, `surround51`, `dmix`, by number `CARD=0`) are the same outputs, and
its plugin types (`null`, `samplerate`) none. `find_output_device` takes an id (any ALSA device
name), else a name substring (`--audio-device`; `--list-audio` prints id, engine, name);
`find_midi_port` a port substring (`--midi-port`, the CLI's one port becoming MIDI input 1).
