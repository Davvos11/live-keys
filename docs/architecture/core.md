# Core: `crates/core`

Detailed reference; CLAUDE.md has the summary. Keep this in step with the code, like CLAUDE.md.

## crates/core (live-keys-core)

No system dependencies, compiles standalone. Defines:
- `MidiEvent` (`src/midi.rs`) — fixed-size (3-byte) MIDI channel-voice message + frame offset.
  Fixed size is deliberate: it has to move through a lock-free ring buffer without allocation,
  so sysex/variable-length messages are dropped at `MidiEvent::from_raw`.
- `ParamChange` (`src/param.rs`) — a parameter write request (`param_id` + `value`), carried
  the same way as `MidiEvent`. This is how a parameter slider or a plugin's own open GUI
  (turning a knob) reaches the audio thread.
- `HostedPlugin` trait (`src/plugin.rs`) — the format-agnostic plugin abstraction:
  `process(midi_in, frames)` renders into the plugin's own internal buffers, then
  `audio_output(channel)` reads the result back. This split (render, then read) is intentional
  — it lets adapters hand real-time-safe *iterators* to their underlying plugin API instead of
  materializing a `Vec<&mut [f32]>`/slice-of-slices on every audio callback. Audio *input*
  mirrors that: `audio_input_count()`/`audio_input_mut(channel)` hand out the plugin's own
  pre-allocated input buffers for the host to fill before `process` (contents persist, so a
  host with nothing to feed must zero them). `midi_output()` (default: empty) is the MIDI
  the last `process` produced — a MIDI effect's output, fed to the next chain stage.
  `set_param` applies one `ParamChange`; `set_param_on_copies` (default: nothing) is for a
  plugin that runs as several instances (the engine's replicated mono effects) — every
  instance but the first, for an edit the first one's own GUI applied already. `set_transport` (default: ignored) is the musical
  time for the next block, a `Transport` (also `src/plugin.rs`): tempo, playing, time
  signature, and the position — beats since the transport started, the bar and where it
  started, frames — in the signature's beat unit (`quarters`/`quarter_tempo` convert for
  formats that count quarter notes).
- Format-agnostic metadata, also in `src/plugin.rs`: `PluginFormat` (`Lv2`/`Vst3`/`Clap`/`Builtin`),
  `PluginKind` (`Instrument` = MIDI → audio, `MidiEffect` = MIDI → MIDI, `AudioEffect` =
  audio → audio and anything else), `PluginInfo` (`id`, name, format, kind — `id` is unique
  across formats: an LV2 URI, `vst3:` + the VST3 class ID in hex, `clap:` + the CLAP
  plugin id, or `builtin:` + one of our instruments' id), and `ParamInfo` (`id`, `symbol` — a stable reference for panel profiles: the
  LV2 port symbol, or the VST3/CLAP id in decimal —
  name, default/min/max, `kind: ParamKind`, `steps`, `logarithmic`, `unit`, `group` — a heading
  for parameter lists, so far set only by our own instruments —, `choices`).
  A `ParamInfo`'s id and values are in the format's own terms — an LV2 control-input port
  index and its real range, or a VST3 `ParamID` and its normalized `0.0..=1.0` — so the
  generic parameter editor needs no per-format logic. `ParamKind` (`Continuous`, `Toggle`,
  `Stepped`, `Choice`, `Note`) picks the control; `steps` counts the steps between min and max
  for stepped/note kinds; `choices` (`ParamChoice { value, label }`) are a choice's options,
  or labels for particular values of other kinds. `snap` moves a value onto one the parameter
  can take, `format_value` renders one as text (label, On/Off, note name via `note_name` —
  C4 = 60 — or a ~3-significant-digit number plus unit). Unit-tested.
- `PresetInfo` (`src/plugin.rs`) — one preset of a plugin in its format's own storage
  (`id`: an LV2 preset URI, a `.vstpreset` path, or a CLAP preset's location — see
  `crates/clap-host`; `name`; `user`: saved by the user, so deletable). Presets are
  deliberately the formats' standard ones, not an app-specific format, so they're shared with
  Ardour/Carla/DAWs both ways — except CLAP user presets, which CLAP has no format for.
- `ring_buffer<T>()` (`src/ring.rs`) — generic thin wrapper over `rtrb::RingBuffer` (SPSC,
  lock-free); `midi_ring_buffer()`/`param_ring_buffer()` are the `MidiEvent`/`ParamChange`
  instantiations actually used.
- `MidiFilter`/`MidiRouter` (`src/filter.rs`) — a slot's keyboard zone (channel or omni,
  inclusive note range, inclusive velocity range, transposition in semitones) and the
  fixed-size, allocation-free router that applies it on the audio thread:
  `route(inputs, event)` returns the event to pass on (a note transposed) or `None`.
  **Invariant:** note-offs are routed by tracking, not by the filter — the router keeps a
  `[u128; 16]` bitset of the (channel, note) pairs it passed note-ons for, as played, plus
  the transposition each got (`[[i8; 128]; 16]`), and a note-off passes iff its note-on did,
  shifted as its note-on was. So changing a filter (or the transposition) while keys are
  held never strands a note, and a note-off meant for another slot's zone never cuts this
  slot's voice. The note range is about the key played, before transposing; a note-on
  transposed outside 0..=127 is dropped (and so is its note-off). Velocity applies only to
  note-ons; poly aftertouch follows held notes and their shift; CCs/pitch bend/program
  change only check the channel. The filter's `inputs` mask picks which of the host's MIDI
  inputs the slot listens to (`route` gets the mask an event arrived on; `ALL_INPUTS` =
  every one); note-offs follow tracking here too. Unit-tested.
