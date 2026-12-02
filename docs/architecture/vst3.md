# VST3 hosting: `crates/vst3-host` and `crates/vst3-ui-host`

Detailed reference; CLAUDE.md has the summary. Keep this in step with the code, like CLAUDE.md.

## crates/vst3-host (live-keys-vst3-host)

VST3 hosting on the MIT-licensed `vst3`
bindings crate (COM smart pointers `ComPtr`/`ComWrapper` from `com-scrape-types`; all calls
`unsafe`). Modules:
- `module.rs` — finds `.vst3` bundles (`default_search_paths()`: `~/.vst3`, `/usr/lib/vst3`,
  `/usr/local/lib/vst3`, plus extra folders; walks a few levels deep), resolves
  `<name>.vst3/Contents/<arch>-linux/<name>.so`, `dlopen`s it, calls `ModuleEntry(handle)` and
  `GetPluginFactory`, and lists the factory's "Audio Module Class" classes (instrument iff
  `PClassInfo2::subCategories` contains `Instrument`). Sub-categories can't identify a MIDI
  effect (JUCE ones claim `Fx|…`), so every non-instrument class is briefly created and
  initialized at scan time (`plugin::probe_kind`) to look at its buses: MIDI out and no
  audio in = MIDI effect. That's slow (~45 ms a class; LSP has ~190, which made startup
  ~11 s), so results are cached (`kind_cache.rs`: `~/.cache/live-keys/vst3-kinds.tsv`,
  keyed by binary path + size + mtime + class ID, rewritten after each scan) and only new
  or changed binaries are probed. **Modules are loaded once per process
  and never unloaded** (`ModuleExit` is never called; a global cache keyed by path) — JUCE and
  similar frameworks keep process-wide state that doesn't survive unload/reload, and every
  rescan would otherwise do exactly that. Scanning has to load every module (VST3 has no
  metadata-only discovery), so a plugin that crashes on load crashes the scan.
- `com.rs` — host-side COM objects implemented in Rust: `HostApplication` (the `initialize`
  context; its `createInstance` makes `HostMessage`s — `IMessage`, an id and an
  `AttributeList` — and `AttributeList`s — `IAttributeList`: ints, floats, UTF-16 strings,
  binary, behind a mutex —, which a separate controller and its processor send each other over
  `IConnectionPoint`: LSP's editor gets its meters and graphs that way; unit-tested),
  `ComponentHandler` (receives `performEdit` from the plugin's editor and forwards
  it to a settable `EditCallback`), and the per-block `EventList`/`ParameterChanges`/
  `ParamValueQueue` — fixed-capacity, pre-allocated, never reallocating, using
  `UnsafeCell`/`Cell` with `unsafe impl Send/Sync` justified by only ever being touched by the
  thread running `process`. Every parameter change lands at sample offset 0 (no
  sample-accurate source exists), so each queue holds a single point; a later change in the
  same block overwrites it. Plus `MemoryStream` (`IBStream`) for the load-time
  `component.getState` → `controller.setComponentState` sync.
- `plugin.rs` — `instantiate` creates and initializes the component, gets the edit controller
  (same object via `queryInterface`, or a separate class via `getControllerClassId`, then
  connected over `IConnectionPoint`), syncs state, installs the component handler, activates
  the main audio in/out and event in/out buses, and sets up 32-bit realtime processing. The result
  is split in two halves sharing an `Arc<Instance>` whose `Drop` disconnects and `terminate`s
  once neither half is left: **`Vst3Plugin`** (the `HostedPlugin`, moved to the audio thread;
  `unsafe impl Send`; its `Drop` switches processing/activation off) and **`Vst3Controller`**
  (main thread only, per the VST3 threading rules: `params()`, `set_param_normalized` to keep
  the plugin's editor in sync with host-side edits, `set_edit_callback`, `edit_controller()`
  for creating the editor). Input bus 0's channels get host-filled buffers
  (`audio_input_mut`); any further input bus (e.g. a sidechain) gets a shared silent buffer,
  re-zeroed every block. MIDI translation in `Vst3Plugin::process`: note on/off and poly
  pressure become VST3 events; CCs, channel pressure and pitch bend become parameter changes
  via the plugin's `IMidiMapping` (looked up once at load into a 16×130 table) — VST3 has no
  CC events, and JUCE plugins rely on this for sustain pedal etc. `Vst3Controller::params()`
  leaves out hidden/read-only parameters **and every `IMidiMapping` target**: JUCE plugins
  expose 2080 per-channel MIDI-CC stand-in parameters without flagging them hidden (Surge XT:
  2855 parameters → 775 real ones). Kinds come from `ParameterInfo`: `kIsBypass` or
  `stepCount == 1` → toggle, `kIsList` with 2–256 steps → choice (labels from the controller's
  `getParamStringByValue` for each step), other `stepCount > 1` → stepped; `units` → `unit`.
  JUCE plugins leave `stepCount` at 0 for most choice/int parameters (Surge XT: 774 of 775
  continuous), so those stay sliders — their value text still reads right, see
  `Vst3Controller::value_text`. The other direction, for MIDI effects: after each
  `process`, the output event list becomes `midi_output()` (`event_to_midi`: note on/off,
  poly pressure, and `kLegacyMIDICCOutEvent` → CC/channel pressure/pitch bend/program
  change).
- `preset.rs` — `.vstpreset` files (48-byte header with the class ID in ASCII hex, chunk
  data, then a `List` of `Comp`/`Cont` chunks; little-endian): `find` scans
  `~/.vst3/presets`, `/usr/share/vst3/presets`, `/usr/local/share/vst3/presets` and matches by
  the header's class ID (folder names vary by host); new presets go to
  `~/.vst3/presets/<vendor>/<plugin>/<name>.vstpreset` (vendor from `PClassInfo2`/
  `PFactoryInfo`). `Vst3Controller::state`/`set_state` get/set the component's and the
  controller's state (`setState`, then `setComponentState`, then the controller's own) —
  allowed from the main thread while processing, so no lending needed. Round-trip unit-tested.
  `Vst3Host::save_file` writes a `.vstpreset` anywhere (for slot presets; `load_preset`
  reads it back).
`Vst3Host` (`lib.rs`) owns one scan's results, instantiates by `PluginInfo::id`, and wraps
presets (`presets`/`load_preset`/`save_preset`/`delete_preset`). The scan itself is
`Vst3Scan`, run a step at a time (`step`: one bundle loaded or one class looked at;
`finish` does the rest) — it has to stay on the main thread, where the plugins' editors will
run, so a GUI interleaves it with drawing; `Vst3Host::new` runs it in one go.


## crates/vst3-ui-host (live-keys-vst3-ui)

Hosts a VST3 plugin's own editor
(`IPlugView`, platform type `X11EmbedWindowID`) in an `x11rb`-created top-level window. Unlike
the LV2 UI host, it **runs on the main (GUI) thread**, not a thread of its own: the VST3
threading rules bind the editor, like the edit controller, to the thread the plugin was
created on. `Vst3Editor` does no work by itself — the host calls `Vst3Editor::idle()` every
poll tick (~16 ms), which pumps the window's X11 events (`WM_DELETE_WINDOW` → close;
`ConfigureNotify` → `checkSizeConstraint`/`onSize` when the view `canResize`) and everything
the plugin registered with the host's run loop. That run loop is the same Rust COM object as
the `IPlugFrame` (`PlugFrame` implements both `IPlugFrame` and `Steinberg::Linux::IRunLoop`,
since plugins — JUCE included — find the run loop by `queryInterface` on their frame): it
records registered fds and timers and services them non-blockingly in `idle()` (`poll` with
zero timeout; due timers fire once, missed ticks skipped). Handler lists are snapshotted
before dispatch since callbacks may (un)register re-entrantly. `resizeView` from the plugin
resizes the window, then calls `onSize` — also for a non-resizable editor, which gets min=max WM
size hints that move along with it (a fixed-size editor can still resize itself: Sledge
Distortion's display-scale setting; with the old hints, the window manager kept the old size).
`Vst3Editor::window()` is its X11 window (for the plugin check).
Confirmed with Surge XT (JUCE) and OT P1ANO S (HISE/JUCE).
