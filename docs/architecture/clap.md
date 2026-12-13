# CLAP hosting: `crates/clap-host` and `crates/clap-ui-host`

Detailed reference; CLAUDE.md has the summary. Keep this in step with the code, like CLAUDE.md.

## crates/clap-host (live-keys-clap-host)

CLAP hosting on `clap-sys` (MIT/Apache
bindings to the CLAP headers; all calls `unsafe`). Modules:
- `module.rs` — finds `.clap` files (`default_search_paths()`: `CLAP_PATH`'s entries, `~/.clap`,
  `/usr/lib/clap`, `/usr/local/lib/clap`, plus extra folders; a few levels deep; on Linux a
  `.clap` is a plain shared library), loads them, calls `clap_entry.init` and reads the plugin
  factory's descriptors. Like VST3 modules, **loaded once per process and never unloaded**
  (`deinit` never called; a global cache by path). No probing: a descriptor's features say the
  kind (`instrument` → instrument, `note-effect` without `audio-effect` → MIDI effect, else
  audio effect). `ClapScan` loads a file per `step`, on the main thread.
- `host.rs` — one `HostShared` per plugin instance (boxed; the `clap_host` it was created with
  has `host_data` pointing back at it) and the host extensions, as `static` tables:
  `thread-check` (main = the thread that created the plugin; audio = a thread-local flag set
  around `start_processing`/`process`/`stop_processing`, `as_audio_thread`), `log` (to `log`),
  `params` (`rescan` with values flags sets `values_changed`; nothing else), `gui`
  (`request_resize`/`closed` recorded in `GuiRequests` for the editor), `timer-support` and
  `posix-fd-support` (registries the controller's `idle` services), `state`, `note-ports`
  (dialects CLAP + MIDI), `audio-ports`, `latency` (no-ops), `remote-controls` (`changed`
  sets `remote_controls_changed`; a suggested page is ignored). `request_callback` sets a flag
  for `idle`; `request_restart`/`request_process` are ignored.
- `plugin.rs` — `instantiate` creates, `init`s and `activate`s the plugin (main thread; `1 ..=
  max_block_size` frames) and splits it, like VST3, into halves sharing an `Arc<Instance>`:
  **`ClapPlugin`** (the `HostedPlugin`; `start_processing` lazily on its first `process`,
  `stop_processing` in its `Drop`, both as the audio thread) and **`ClapController`** (main
  thread only). `Instance`'s `Drop` `deactivate`s and `destroy`s — on the main thread, or, if
  the last owner goes on another thread (a stream dropped on a thread of its own), it's queued
  for `destroy_pending()`, which `Engine::collect_retired` calls. Audio ports: every port gets
  buffers, input port 0 the host-filled ones, others a shared silent buffer; output port 0 is
  read back. Events (`events.rs`, fixed capacity): `set_param` pushes a `PARAM_VALUE` (time 0,
  plain value, no cookie) and `process` appends the block's MIDI after it — note on/off as
  CLAP note events if the first note input supports the CLAP dialect, everything else (and
  notes otherwise) as `CLAP_EVENT_MIDI` if it supports MIDI; a plugin without note input
  gets none. Output events: note on/off and MIDI become `midi_output()` (a MIDI effect's), and
  `PARAM_VALUE`s — **the plugin's own GUI's edits, which the plugin has already applied** —
  go over a ring to the controller. The transport is a `clap_event_transport` built by
  `set_transport` (`clap_transport`: tempo, beats and seconds timelines in CLAP's fixed
  point, quarter notes, bar start and number, time signature, playing), `null` until the
  host sets one. Parameters
  (`read_params`, once at load): hidden/read-only left out; bypass → toggle, stepped + enum
  (≤ 256 values) → choice labelled by `value_to_text`, stepped spanning 1 → toggle, other
  stepped → stepped; plain min/max/default. `ClapController`: `params`, `remote_controls`
  (`remote.rs`: the plugin's `clap.remote-controls` pages — section, name, up to 8 parameter
  ids — and `take_remote_controls_changed`), `set_indications` (`clap.param-indication`: the
  parameters a controller drives now, each with a label and description; it sends only what
  changed since the last call, clearing the ones gone), `value_text` (the
  plugin's, unit included), `param_value` (`get_value` — CLAP plugins can be asked),
  `state`/`set_state` (`clap.state`, allowed while processing — no lending), `has_gui`/`gui`
  (`ClapGui`: the `clap.gui` calls with X11 as the API, holding the instance alive), and
  **`idle(on_edit) -> bool`**: runs `on_main_thread` if asked for, fires due timers (missed
  ticks skipped), polls registered fds without blocking, hands over the GUI's edits, and
  returns `true` when values should be re-read — after `params.rescan`, or `STATE_SETTLE`
  (100 ms) after a state/preset load, since Surge XT applies a loaded state on its next audio
  block without saying so.
- `preset.rs` — presets: **preset discovery** (`clap.preset-discovery-factory/2` or its draft
  id): each provider is created with our indexer, its declared locations are walked (a
  file location's folder for the declared extensions; a plugin location asked once) and each
  file's metadata collected for presets naming this plugin's id (`user` from the
  `IS_USER_CONTENT` flag); loaded with `clap.preset-load`'s `from_location`. Surge XT finds
  ~3000 in ~0.7 s, so `ClapHost` caches them per plugin, and the picker's cards wait for a
dropdown to open before asking (`ClapHost::presets_listed`; see `gui.md`); a CLAP rescan keeps
the cache for plugins found in the same file (`ClapHost::keep_presets`). CLAP has no shared user-preset file
  format, so **user presets saved here are state files** (`state.rs`: `LKCLAPS1`, the plugin
  id, then its state; `.clapstate`) in `<data dir>/live-keys/clap-presets/<plugin id>/`;
  discovered user presets that are a file of their own can be deleted too. Preset ids are
  `state\t<path>` or `clap-preset\t<kind>\t<location>\t<load key>`.
`ClapHost` (`lib.rs`) owns one scan's results, instantiates by `PluginInfo::id`, and wraps
presets (`presets`/`load_preset`/`save_preset`/`delete_preset`) and state files
(`save_file`/`load_file`, for slot presets).


## crates/clap-ui-host (live-keys-clap-ui)

Hosts a CLAP plugin's own GUI. Like VST3
editors, on the main thread: `ClapEditor::open(controller, title)` embeds it (`create("x11",
false)`, `set_parent` on an `x11rb` window of ours, sized from `get_size` once embedded, since
LSP's only knows its size then; min=max WM hints when `can_resize` is false), or, for a
plugin that only offers that, lets it open a floating window of its own. `ClapEditor::idle`
pumps the window's X11 events (`WM_DELETE_WINDOW` → close; a user resize → `adjust_size` +
`set_size`) and applies `request_resize`; the plugin's timers and fds are pumped by
`ClapController::idle`, GUI open or not. `close` hides, destroys, then drops the window.
Confirmed with Surge XT, Vital and LSP.
