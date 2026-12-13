# LV2 hosting: `crates/lv2-host` and `crates/lv2-ui-host`

Detailed reference; CLAUDE.md has the summary. Keep this in step with the code, like CLAUDE.md.

## crates/lv2-host (live-keys-lv2-host)

Wraps `livi` (built on `lilv`) for LV2 plugin
discovery/hosting. `Lv2Host` owns the `livi::World` and the shared real-time `Features`
(URID map, block size bounds). Building the world is the slow part (~3 s with LSP installed:
livi reads every plugin's ports up front), so it's split out as `Lv2Scan::run` — `Send`,
unlike the host — and `Lv2Host::from_scan` makes the host from it; `Lv2Host::rescan` takes a
later scan's world while keeping the features (see `engine.md`, scanning). After an install,
`Lv2Host::load_bundles` loads only the bundles installed since (`Lv2Host::new_bundles`: the
bundle folders of `LV2_PATH` not in the set the scan recorded; `None` if one of those is gone,
for a whole scan) into the world there is, through
`livi::World::load_bundle` (our vendored addition: `lilv_world_load_bundle`, then livi's checks
for the plugins it didn't know), and into the preset world if it's loaded. That mutates a
world plugins were made from, which is safe because only the control thread touches it:
running instances, their GUI threads (given paths and URIs) and the worker never use the world.
A bundle already loaded is never loaded again (lilv would re-read it under the plugins made
from it). `Lv2Host::instantiate` accepts plugins with audio input ports
(e.g. effects, not just MIDI-only instruments) — see [known-simplifications.md](known-simplifications.md) for what
feeds those inputs. It also accepts
plugins that write an atom-sequence or CV output port (e.g. an arpeggiator's MIDI-out, or a
synth's combined MIDI/UI-state port — seen on Surge XT and the LSP samplers): each atom
output is reset to an empty chunk before every `run` (as LV2 requires — the plugin learns
its capacity from it), and afterwards its MIDI events are read back into a pre-allocated
`midi_out` (`HostedPlugin::midi_output`) — that's how a MIDI effect's output reaches the
next stage; for any other plugin it's simply ignored. Every event on an atom output (MIDI or
not) also goes to the plugin's **GUI channel**: a plugin with atom ports gets a pair of
`rtrb` rings of fixed-size `PortEvent`s (an atom body up to `PORT_EVENT_BYTES`, its type
and port index; larger ones are dropped), whose control-thread end (`UiChannel`) is taken
once with `Lv2Plugin::take_ui_channel`. `process` puts the GUI's atoms into the matching atom
input at frame 0, ahead of the block's MIDI. A plugin with atom inputs has a second input
ring too, whose producer `Lv2Plugin::take_control_channel` hands out once (MIDI learn's
mapping thread sends setBfree's control messages on it); its atoms follow the GUI's. Some GUIs talk to their DSP only this way —
setBfree has no control ports at all: settings go GUI → `control` input, and its state and
lit keys come back on `notify` (`ui:portNotification`). Atom buffers are
`MIDI_EVENT_BUFFER_BYTES`, or a port's `rsz:minimumSize` if larger (x42-eq wants 4320). CV
outputs go to a discarded scratch buffer. **Control outputs** (meters, gain reduction,
latency — LSP's meters are these) are stored after every `run` into a `ControlOutputs`
(`control_outputs.rs`: one atomic per port, `Lv2Plugin::control_outputs()`), which the
control thread reads through a `ControlOutputWatcher` (`changed`: the ones that moved since
it last looked; unit-tested) — LV2 GUIs learn them only from the host. `plugin_kind` classifies at scan time: an instrument by class (or audio out + MIDI in
and no audio in), a MIDI effect by having atom outputs (or the "MIDI Plugin" class) and no
audio ports at all — a class counts when the plugin declares it as an `rdf:type` or lilv's
class tree says so; the tree exists only when lv2core's own bundle is installed (Ubuntu ships
it in `lv2-dev`), so without it livi's `classes()`/`is_instrument()` see plain `lv2:Plugin`
and synthv1/padthv1/samplv1/drumkv1 (audio inputs too) would read as effects — an audio effect otherwise (onset triggers — audio in, MIDI out — included,
since a MIDI chain has no audio to give them). `Lv2Plugin::process` pushes
MIDI into a persistent `LV2AtomSequence` per atom-sequence input port — the same MIDI in each
(most effects have none, unlike instruments) — and renders
into persistent per-channel `Vec<f32>` buffers sized to `max_block_size` at instantiation — no
allocation happens on the audio thread. Audio inputs read per-port `input_buffers` the host
fills (`audio_input_mut`); CV inputs, which nothing routes, get a shared silent buffer.
**GUI leases**: a plugin GUI with `instance-access` can still use the DSP instance while it
closes on its own thread (Surge XT's does), so whoever opens one holds a `GuiLease`
(`Lv2Plugin::gui_leases()`, a `Weak` the engine keeps in `PluginEditor::Lv2 { gui_leases }`)
until the GUI is torn down, and `Lv2Plugin`'s `Drop` waits for its leases (the instance is a
`ManuallyDrop`) — up to `GUI_TEARDOWN_TIMEOUT` (3 s), after which the instance is leaked rather
than freed under a wedged GUI. Plugins are never dropped on the audio thread, so waiting is
fine; it covers every way a plugin goes (removal, stream restart, app exit).
`Lv2Plugin::params()` returns a `ParamInfo` (port
index as id) for every control-input port, for a parameter-editor UI, read once at
instantiation (`read_params`, via the raw `lilv` world/plugin since `livi::Port` lacks this
metadata): `lv2:toggled` → toggle, `lv2:enumeration` + scale points → choice, the
`units:midiNote` unit with a non-negative range → note (a negative range is a transposition:
stepped), `lv2:integer` → stepped, `pprops:logarithmic` (min > 0) → log slider; the unit's
`units:symbol` as `unit`; scale points as `choices`; the port symbol as `symbol`;
`pprops:notOnGUI` ports left out;
`lv2:sampleRate` bounds/default scaled to the sample rate. `min`/`max` always come back finite
(an LV2 port with no declared range falls back to a span around its default) since a UI can't
usefully expose an infinite slider.
**Presets** (`preset.rs`): lilv's state API (`lilv_state_new_from_world`/`_restore`/
`_new_from_instance`/`_save`/`_delete`) takes raw world/plugin/instance pointers that `livi`
and the `lilv` crate keep private, so presets use a `PresetWorld` of their own — a raw
`lilv-sys` world loaded from the same `LV2_PATH`, created lazily on first use (it parses every
bundle again) — and a stand-in `LilvInstance` built from an `InstanceRef` (descriptor +
handle, `Lv2Plugin::instance_ref`), since lilv only reads those two fields. URIDs come from
the shared `livi::Features` map, so state keys match the instances'. `Lv2Host::presets` lists
`pset:Preset`s related to the plugin (user = under `~/.lv2`); `restore_preset` returns the
preset's port values for the caller to apply (lilv only restores the plugin's own state);
`save_preset` writes `~/.lv2/<Plugin>_<Preset>.lv2/` (Ardour's layout) and reloads that
bundle; `delete_preset` only touches user presets. `save_file`/`restore_file` do the same
with a state bundle anywhere (`state.ttl`) that the world never loads, so it isn't listed as
a preset — for slot presets. **Threading:** LV2 state save/restore must
not overlap `run`, so both are `unsafe fn`s whose caller guarantees that for a plugin with
state (`InstanceRef::has_state`, asked of the plugin's `extension_data`, since metadata
doesn't always declare it); for a plugin without state they only read/report port values.
`Lv2Plugin` also exposes `plugin()`/`features()`/`raw_handle()` — not used by audio processing
itself, but needed by `live-keys-lv2-ui` to open a plugin's own GUI against the *same* running
instance (see below). Re-exports `livi`/`lv2_raw` so downstream crates don't each need their
own dependency on them.
**Musical time** (`time_position.rs`): atom inputs that `atom:supports time:Position`
(found at instantiation; LSP's plugins, Helm, x42's step sequencer and MIDI filter) get a
`time:Position` object — frame, speed (0/1), bar, barBeat, beat, beatUnit, beatsPerBar,
beatsPerMinute — at frame 0, ahead of the GUI's atoms, whenever `set_transport` brings a
new basis (the first block, start/stop, tempo, signature); in between, plugins
extrapolate. Encoded by hand into a fixed buffer (unit-tested). `cargo run -p
live-keys-lv2-host --example transport --release` checks it on x42's step sequencer
(notes counted at two tempos and stopped).
**Inline displays** (`inline_display.rs`; Ardour's `http://harrisonconsoles.com/lv2/inlinedisplay`,
see Part C of `docs/design/plugins.md`): every plugin is offered the `queue_draw` feature (via
the vendored livi's `instantiate_with_features`), whose callback — called from `run()`, on the
audio thread — only sets a per-plugin `AtomicBool`; its data lives in the `Lv2Plugin` (leaked
with a leaked instance). `Lv2Plugin::inline_display()` is the plugin's `render` (from
`extension_data`), its handle and that flag, as a `Send` `InlineDisplay`: `is_dirty`, and
`unsafe render(max_w, max_h)` → an `InlinePicture` (premultiplied RGBA; the plugin's surface
is premultiplied native-endian Cairo ARGB32, reordered by `argb32_to_rgba`, unit-tested).
`render` may run while the plugin processes (that's how Ardour calls it; x42 and LSP
synchronise themselves), but not after the instance is dropped, nor on two threads at once.
The flag starts set, so a display is drawn once at load.
**The worker** (`worker.rs`; `work:schedule`/`work:interface`, which every LSP plugin, x42's
zeroconvo and setBfree declare): livi queues the jobs a plugin schedules from `run` and hands
their responses back in its next `run`, but someone has to do them — `Workers`, a thread
of the `Lv2Host`'s (`lv2-worker`), calls `WorkerManager::run_workers` every 2 ms (cheap
when idle) until the host is dropped (it's joined then). LV2 forbids `work` during a state
save or restore, so `restore_preset`/`save_preset`/`save_file`/`restore_file` hold
`Workers::pause` meanwhile (every plugin's jobs wait, briefly). Without it, jobs were queued
and never done: setBfree schedules one on a state restore, LSP's samplers and impulse
reverbs to load files.


## crates/lv2-ui-host (live-keys-lv2-ui)

Hosts an LV2 *plugin's own* GUI (not this
app's GUI). Deliberately isolated from audio hosting: it's X11-specific unsafe FFI that a future
Windows/macOS UI-hosting backend would replace wholesale. `best_supported_ui`/`launch_ui`
(`discovery.rs`) pick between two mechanisms, preferring whichever needs less from the host:
- **External UI** (`external_ui.rs`) — the kxstudio "external-ui" extension. The plugin manages
  its own top-level window entirely; hosting is `dlopen` (via `libloading`) + finding
  `lv2ui_descriptor` + calling `show`/`run`/`hide`/`cleanup`. No window creation needed on our
  side. Requires the `instance-access` feature (the DSP instance's raw `LV2_Handle`, from
  `Lv2Plugin::raw_handle()`) — confirmed via Helm.
  **Gotcha:** `lv2_raw`'s `LV2_External_UI_Host` binding is unusable, so `external_ui.rs`
  declares its own `#[repr(C)] ExternalUiHost`. `lv2_raw` types `ui_closed` as
  `extern "C" fn(...) -> libc::c_void` — impossible to honestly implement, since `c_void` has
  no legally constructible value. This callback fires on the plugin's *own* thread the moment
  the user closes its window (the normal path, not an edge case — confirmed via Helm's JUCE
  wrapper calling it from its own timer thread), so panicking to satisfy the type checker
  (e.g. `unreachable!()`) would abort the whole process the instant anyone closes a plugin
  window. And since 0.3 it types `plugin_human_id` as `Option<*const c_char>`, which isn't
  laid out like a C pointer (raw pointers have no null niche, so the `Option` carries a tag).
  Check new `lv2_raw` versions for `Option<*…>` fields before using a struct from it.
- **X11UI** (`x11_ui.rs`, `suil_sys.rs`) — a plain X11 window the host must create and embed
  the plugin's widget into. Uses hand-written bindings to `suil` (the reference LV2
  UI-wrapping library; no Rust crate exists, hence `suil_sys.rs` instead of a `suil-sys`
  crate — linked via `build.rs` + the `pkg-config` crate) to load/wrap the UI, and `x11rb` to
  create/manage the parent window (mapped, `WM_DELETE_WINDOW`-aware). Sizing follows
  `ui:resize` both ways: the host offers the feature (a UI's size request is recorded in a
  `Cell` and applied by the idle loop, since it can come while the UI is still being
  created), the window starts at the requested size or else the widget's geometry, and when
  the user resizes the window, the widget is resized to match and the UI's own `ui:resize`
  interface, if any, is told — called with the UI's own handle (`suil_instance_get_handle`),
  like the idle interface, not the struct's `handle` field, which JUCE leaves null (passing
  it crashed Surge XT). ConfigureNotify events with another size than the one we last
  gave the window are ignored until it's confirmed (or `RESIZE_SETTLE`, 500 ms, passes):
  KWin reports the initial 800x600 after we've resized it, and passing that on made LSP's
  UI, which answers `ui:resize` by asking for the size it was given, flip the window
  between two sizes until it was moved. Only sizes we didn't ask for (the user's) are
  passed to the UI's `ui:resize`. Confirmed via Surge XT, setBfree and LSP.

Both mechanisms run their instantiate→show→idle-loop→cleanup lifecycle synchronously on a
**dedicated background thread per open UI** (not the audio thread, not the GUI's own event-loop
thread), and report closure back via `PluginUiHandle::is_closed()`/an internal `Arc<AtomicBool>`.
Traffic between DSP and GUI is a `PortMessage`: `Control { port, value }`
(`ui:floatProtocol`) or `Atom { port, atom }` (`atom:eventTransfer`; the `LV2_Atom` header
plus body). A UI's writes reach the caller's `port_write: Fn(PortMessage) + Send` (parsed by
`port_message`) — it does *not* touch the audio engine directly; the caller is expected to
forward it across a channel to whichever single thread drives the engine (see
`crates/gui/src/main.rs`'s `poll_timer` for the pattern), since `rtrb`'s producer side isn't
safe to call from more than one thread. The other way, `PluginUiHandle::notify` queues a
`PortMessage` for the hosting thread, which delivers it on its next idle tick
(`suil_instance_port_event`, or the External UI descriptor's `port_event`, read as an
`Option` since C allows NULL there although `lv2_raw` types it non-null). `LaunchUiRequest`'s
`keep_alive` (a `GuiLease`, see lv2-host) is dropped by the hosting thread only after the UI is
torn down. UI binaries are first `dlopen`ed with `RTLD_NODELETE` (`pin_library`) so they're
never unmapped: x42's UIs leave GLib thread-local data with destructors in their own code on
the hosting thread, which ran at thread exit after suil's `dlclose` and crashed the process.
`PluginUiHandle::window()` is an X11 UI's window (for the plugin check's resizing).
