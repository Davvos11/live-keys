# Known simplifications (not bugs)

The full reasoning behind each; CLAUDE.md has the short list.

- Changing the output device to one that can't run at the current sample rate reloads every
  plugin (LV2 fixes the rate at instantiation); their settings are carried over through the
  session, so only as faithfully as each plugin saves its state, and slots are silent while
  they reload. (Rescanning plugins leaves the rack alone.)
- After a VST3 state load (preset or slot preset), the parameter values read back from the
  controller can be stale: Surge XT applies a loaded state on its audio thread, and its JUCE
  controller only catches up asynchronously, which doesn't happen without its editor open
  (confirmed: the component's state after loading equals the saved one byte for byte, while
  `getParamNormalized` keeps the old value). The sound is right; the parameter window and the
  recorded values may not be. Surge also calls `restartComponent(kParamValuesChanged)`, on
  which the values are read again (`idle_plugins`), but its controller is still stale then
  (the engine's presets example shows it: "after idling"). Where the controller is current
  (a preset picked in Surge's own open editor) the re-read brings the panel up to date.
- Settings an LV2 plugin only exchanges with its GUI as atoms (setBfree's drawbars etc.) aren't
  recorded host-side: they don't show in the parameter window or mark presets "changed" —
  though plugin and slot presets do capture them, through the plugin's state.
- MIDI events always get `frame_offset = 0` — `midir`'s callback doesn't hand back a
  sample-accurate offset relative to the audio clock, so events are applied at the start of
  whichever block consumes them. Fine for a keyboard-driven rack; would need revisiting for
  tight sequencer/clock sync.
- Only the default `F32` sample format is supported for audio output (`Engine::start`
  bails if the device's default config isn't `F32`).
- "Logical" audio device filtering (`is_logical_output_device` in `crates/engine/src/audio.rs`)
  keeps a device only if its ALSA driver id names a real sound card (`CARD=`) or is one of a
  small allowlist of card-less names that genuinely route to real output (`default`, `pulse`,
  `pipewire`, `jack`) — everything else (raw `hw:`/`plughw:` numeric nodes, and generic
  plugin-*type* registrations like `null`/`samplerate`/`speexrate`/`oss`/`upmix` that ALSA
  advertises regardless of whether they're usable endpoints) is excluded. This still surfaces
  several same-named entries per sound card (e.g. `front`, `dmix`, `surround51`, `sysdefault` all
  share the card's display name) — these are genuinely different logical PCM configs, not a
  filter bug; cpal's `Display` just doesn't expose the distinguishing driver id.
- The rack is a fixed `SLOT_COUNT` (6) parallel slots, each a serial MIDI effects → instrument
  → audio effects chain (max 8 of each kind of effect) with its own MIDI filter and volume,
  summed into one output, then through the master chain and gain.
  Not a general audio graph: no routing between slots, no sends/parallel branches, no
  sidechains, no per-effect bypass or dry/wet (beyond what an effect offers itself), no latency
  compensation (the master limiter's 1 ms look-ahead delays everything alike), no MIDI
  velocity curves. It follows the intended **in-process** direction: every loaded plugin's audio is mixed in our own code,
  with only the final mix reaching `cpal` — not one independent OS audio stream per plugin
  (which would only work via OS-level mixing like PipeWire/JACK, isn't cross-platform,
  and would make routing plugin output through our own EQ/compression/mixing code
  impossible once the OS has already mixed it). This was decided explicitly when
  weighing out-of-process plugin isolation (see below) against this direction.
  An effect's main audio inputs get the previous chain stage's output; LV2 CV inputs and
  VST3 secondary input buses (sidechains) are still fed silence, since nothing routes to them.
  MIDI effects run in block steps on the audio thread: output events keep their frame offset
  within the block; their tempo and position are the metronome's (`set_transport`), which
  runs only while it plays — there's no song position apart from it, no looping. Only 3-byte channel messages pass between stages (no sysex); a MIDI effect's
  audio output, if any, is ignored, and so is any plugin's MIDI output outside the MIDI
  section (an instrument's MIDI out goes nowhere).
- Mono effects (one audio input, one output) are replicated, one instance per channel (see
  `engine.md`), always 2: after a mono source both instances get the same signal, at twice the
  cost. The first instance stands for both: its GUI, meters, inline display and the state
  saved; the second gets every parameter change, GUI atom and loaded state, so they stay alike
  — except for what a plugin keeps to itself between its GUI and DSP without parameters or
  atoms (LV2 `instance-access` GUIs talking to their DSP directly, a VST3 controller's private
  messages to its processor, a CLAP GUI's non-parameter settings): those reach the first
  instance only until a state is saved and loaded. Plugins with random modulation drift apart
  as any two instances would. Other narrow layouts aren't replicated: a 1-in/2-out effect gets
  the channels' mean (not the left, as before), a 2-in/1-out one (a mono sidechain compressor
  in LV2, whose sidechain counts as an input) gets left and right on its two inputs, and its
  mono output is duplicated.
- VST3 hosting, deliberately minimal so far: messages between a separate controller and its
  processor (`IMessage`/`IAttributeList` over `IConnectionPoint`) work, but are made and sent
  on whatever thread the plugin uses — LSP's processor may allocate one on the audio thread,
  as with any host. `restartComponent` only does `kParamValuesChanged`/`kReloadComponent`:
  a flag (`ComponentHandler::values_changed`, any thread) that `Engine::idle_plugins` takes
  (`Vst3Controller::take_values_changed`) to read every value again and report the plugin,
  like a CLAP plugin's late state; the rest is ignored (no re-setup for latency/IO
  changes, no parameter-list refresh). Only the main audio buses are activated (others get
  buffers but stay inactive; only output bus 0 is read). The processor's
  `outputParameterChanges`/output events are discarded. The `ProcessContext` is the
  metronome's transport (`set_transport`: tempo, time signature, playing, project time and
  bar position in quarter notes, samples); no system time or SMPTE. Presets are `.vstpreset` files only — factory programs
  exposed through `IUnitInfo` program lists aren't listed yet.
- CLAP hosting, minimal like VST3's: `request_restart` is ignored (no deactivate/reactivate for
  new latency or ports), `params.rescan` only re-reads values (no new parameters or metadata),
  no `audio-ports-config`/`audio-ports-activation`, `thread-pool`, `note-name`, `voice-info`,
  `context-menu`, `track-info`, `preset-load`'s host callbacks (see
  `docs/design/plugin-extensions.md`); the
  transport is the metronome's (no loop); no note expressions, polyphonic modulation, note ids,
  parameter cookies, MIDI 2 or sysex; only output port 0 is read. The plugin's `PARAM_VALUE`
  output events are taken as its GUI's edits (recorded and shown), gesture events ignored.
  Preset discovery reads every preset file the first time a plugin's presets are listed (~2 s
  for Surge XT, on the main thread: the app stalls once). User presets are this host's own state
  files, since CLAP has no shared format for them (other hosts won't list them). After a state
  load, values are re-read 100 ms later; a plugin that takes longer shows stale values.
- A VST3 editor or CLAP GUI runs on the GUI's main thread (see `crates/vst3-ui-host`,
  `crates/clap-ui-host`), so — unlike an LV2
  GUI, which wedges only its own thread — one that hangs inside a call freezes the
  whole app. There's no way around it within the VST3 threading rules short of out-of-process
  hosting (see the out-of-process note below).
- LV2 UI hosting: Gtk/Qt-wrapped UIs may work via suil's adapter modules but aren't the
  validated/primary target (bare X11UI and External UI are); only `ui:floatProtocol` and
  `atom:eventTransfer` are handled (not `ui:peakProtocol` and the like), every atom output
  and control output goes to the GUI whether it asked for that port or not, and no
  `ui:portSubscribe`. Control outputs go at the GUI's pace (~60 Hz), each the latest block's
  value: a peak between two ticks is missed unless the plugin holds it itself. An External
  UI can't be resized by the host (it owns its window).
- `PluginUiHandle` never joins its hosting thread (see its doc comment in
  `crates/lv2-ui-host/src/lib.rs`) — closing/reopening a plugin's GUI must never block the
  caller (typically the GUI's main thread) on that plugin's own teardown code finishing.
  (Dropping the *plugin* does wait for that, up to 3 s — see GUI leases under lv2-host.)
  Observed concretely with Helm's LV2 build: closing its window very soon after opening
  (before its JUCE wrapper finishes initializing) can wedge its internal message pump inside
  our `run_fn` call — the window goes permanently unresponsive/black and the hosting thread
  never returns from that call. This is a bug in Helm's own JUCE-based UI wrapper, not
  something the host can reach in or fix; the mitigation here is only that it no longer takes
  the rest of the app down with it. A wedged thread like this can still make the *whole
  process* hang on exit later, if a library's `atexit`/global-destructor logic tries to
  synchronize with it — not addressed here.
- **Accepted limitation, decided against fixing further**: JUCE keeps one `MessageManager`
  lock shared by every instance of a JUCE plugin loaded from the same `.so` in a process, not
  per-instance. Once Helm's UI wedges (see above), that shared lock is poisoned — *any* later
  attempt to instantiate Helm again (even fresh DSP with no UI involved) hangs inside
  `JuceLv2Wrapper`'s constructor for the rest of the process's life; only restarting the whole
  app recovers it. No other loaded plugin is affected (each has its own `.so`/lock), and audio
  already playing is unaffected. The obvious full fix — one OS process per loaded plugin, with
  `SIGKILL` as an unconditional last resort (REAPER ships exactly this for crash isolation) —
  was designed in detail and then explicitly rejected: it requires each plugin to own an
  independent OS audio stream (mixed only via the OS/audio server), which conflicts with the
  in-process mixing/FX direction above, isn't cross-platform, and is disproportionate effort
  for what may be specific to this one LV2 port (the VST3 build of Helm, once that phase
  exists, is a plausible workaround). Don't re-propose out-of-process isolation reactively
  against a single plugin bug — if it's revisited, design it together with the in-process
  mixing engine above, not standalone.
- Because a plugin's own UI can wedge (see above) and — for External UI specifically — the host
  has *no* channel to detect a closed window except the plugin itself calling `ui_closed`, a
  wedged plugin can never report closed on its own. `AppState.plugin-gui-open` is therefore
  tracked independently of that: the GUI's "Close Plugin GUI" button
  (`on_close_plugin_gui` in `crates/gui/src/main.rs`) sends a best-effort close request and then
  unconditionally clears the local `open_plugin_ui` state, regardless of whether the hosting
  thread ever actually finishes. Confirmed via `/proc/<pid>/task/<tid>/stat` CPU-time snapshots
  (frozen solid across multiple checks = genuinely stuck, not just slow) that a wedged hosting
  thread does *not* block the GUI's own main thread (which keeps cycling normally) — the button
  existing is purely to recover the ability to open a *fresh* session, since nothing else can.
