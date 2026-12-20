# CLAUDE.md

Guidance for Claude Code in this repository. Details live in `docs/`:

- `docs/architecture/*.md` — per-crate reference (core, lv2, vst3, clap, engine, gui, surfaces,
  instruments, plugin-check, instrument-compare) and `known-simplifications.md` (full reasoning).
- `docs/development.md` — manual smoke tests, examples, GUI dev modes, fetching the music machine's data.
- `docs/licensing.md` — licence rules in full.
- `docs/releases.md` — release workflow, `.deb`s, APT repository, Renovate.
- `docs/design/*.md` — designs and decisions: `plugins.md` (panel profiles, inline displays,
  first-party plugins, recommended plugins), `own-plugins.md`, `sounds.md` (the sounds to
  cover, by category, and where each comes from), `midi-learn.md`,
  `nektar-impact.md` (LX88+ protocol, pages/drivers), `plugin-extensions.md`, `levels.md`
  (loudness measured against YouTube and a real session, the master limiter,
  the meter styles), `windows-macos.md` (known gaps for Windows/macOS builds, plugin downloads
  included).

## Keeping docs current

Whenever a change alters something documented here or in `docs/` — a crate, a `HostedPlugin`/core
API, a CLI flag, a real-time constraint, a simplification — update the relevant text in the same
piece of work. Stale docs are a bug in the change. Keep CLAUDE.md terse: a summary and the rules;
put detail in `docs/architecture/`.

## Saved data survives updates

Installations and scenes must keep working after an update. A change to a saved format (the
GUI's `config.json`, `session.json`, `slot.json`, `scene.json`) appends a migration to that
format's list (`crates/gui/src/migrate.rs`: JSON → JSON, one version to the next) instead of
keeping old fields, serde aliases or fallbacks in the structs. Renaming what saved data refers
to (a plugin id, a preset name) needs a migration too; a built-in control's symbol is its key in
state files and presets, so it stays put. A built-in's sample set may grow: the GUI offers the
new files when a session needs them. Where a change isn't simple (plugin state formats, a change with no clear mapping), ask the developer first:
breaking their files is acceptable if they agree. CLI flags and APIs need no compatibility.

## What this is

A cross-platform audio plugin host in Rust for live performance from a MIDI keyboard — an
"instrument rack", not a DAW. Linux first; Windows/macOS secondary. Hosts LV2, VST3, CLAP and our
own built-in instruments. A Slint GUI (`live-keys-gui`) and a headless CLI (`live-keys`).

## Dev dependencies

```shell
sudo apt install liblilv-dev lv2-dev libsuil-dev
```

Without them the build fails in a build script (`lilv-sys`/`live-keys-lv2-ui`) with a
`pkg-config` error — not a code bug. VST3 (`vst3` crate, pre-generated bindings) and CLAP
(`clap-sys`) need no system packages.

## Common commands

```shell
cargo check --workspace
cargo build --release          # always test in release (real-time audio); the release profile
                               # keeps debug symbols for gdb backtraces

cargo run --release -- --list            # instruments (id, format, name)
cargo run --release -- --list-effects    # effects
cargo run --release -- --list-midi       # MIDI input ports
cargo run --release -- --list-audio      # audio outputs: id, engine, name
cargo run --release -- --plugin <id> --effect <id> --midi-port <substr> --audio-device <id|substr>
  # <id>: an LV2 URI, `vst3:` + class ID, `clap:` + CLAP id, or `builtin:` + id; each --effect
  # goes to the section its kind belongs to

cargo run -p live-keys-gui --release

cargo run -p live-keys-plugin-check --release [-- <filter>]
  # end-to-end check against installed plugins (~2 min, windows pop up). Run it after touching
  # plugin or GUI hosting; add a case when a plugin shows a new quirk.

cargo test -p live-keys-core -p live-keys-lv2-host -p live-keys-engine -p live-keys-vst3-host \
  -p live-keys-clap-host -p live-keys-gui -p live-keys-sfz -p live-keys-dsp -p live-keys-piano \
  -p live-keys-builtin -p live-keys-surfaces -p live-keys-instrument \
  -p live-keys-epiano -p live-keys-orchestra -p live-keys-packages   # the crates with unit tests
```

Smoke tests, examples (the instruments' offline renders and live play included) and GUI dev modes (`SLINT_LIVE_PREVIEW`, `LIVE_KEYS_MOCK_DATA`):
`docs/development.md`.

Run `cargo clippy --workspace --all-targets` once a feature is otherwise complete (not on every
intermediate edit) and fix what it flags. There is no lint/test CI.

### Where the GUI keeps things

- `~/.config/live-keys/config.json` — settings, saved as they change: audio device, MIDI inputs,
  plugin folders, pinned plugins/presets, master volume/mute/transpose, metronome, surfaces panel,
  MIDI learn's global mappings and control settings, selected slot, fullscreen, per-slot routing and
  volume, the master limiter (on, boost, look-ahead), appearance (colour scheme, accent, meter styles, clip lights' hold), the "Sounds and plugins" rows the first-start popup is done with.
- `~/.local/share/live-keys/` — `session/` (the rack: every chain, master chain, plugin state,
  current scene, open windows; saved on exit and when quiet, restored on start), `scenes/`,
  `scene-drafts/`, `surfaces/*.json` (user control surfaces), `profiles/` (user panel profiles,
  `rows.json`), `presets/`, `clap-presets/`, `samples/`, `undo/`.

## Licensing

- MIT (`LICENSE`; set once in `[workspace.package]`, `publish = false`).
- Slint under its royalty-free licence: keep the `AboutSlint` widget in the Settings window.
- `cargo deny --workspace check` rejects non-permissive licences (Slint crates excepted). Run it
  after adding/updating a dependency. A new licence or Slint crate is the developer's decision.
- `vendor/livi` is livi 0.9.0 plus `Plugin::instantiate_with_features` and `World::load_bundle`
  (via `[patch.crates-io]`, excluded from the workspace). Updating livi means re-applying them.
- GUI assets (`crates/gui/ui/assets/`) carry licences beside them: Source Sans 3 (OFL), Lucide
  (ISC, lucide-static 0.460.0 — add icons from that version), photos CC0/public domain only, each
  in `photos/CREDITS.md`, checked on the file's own page (no CC BY(-SA), Unsplash/Pexels/Pixabay).
  The effect glyphs (`fx/`) are our own drawings, MIT.
  These licence files ship in the tarball (`licenses/`) and `.deb`; a new kind of asset adds its own.
- Our instruments' sample sets are downloaded on request, never shipped: CC0 or CC BY only,
  credited. The piano SFZ is adapted from Salamander (CC BY 3.0) and VCSL (CC0), the orchestra's from VSCO 2 CE,
  VCSL and Karoryfer's sets (CC0); their `CREDITS.md` files ship too.

## Releases and dependencies

Publishing a GitHub release (`vX.Y.Z`) builds a Linux x86_64 tarball and two `.deb`s and rebuilds
the signed APT repository on `gh-pages`. A new `-sys` dependency linking a system library needs its
`-dev` package in the workflow's apt list and the README's runtime list. Renovate updates
dependencies weekly; run `cargo deny --workspace check` after a Cargo update. Details:
`docs/releases.md`.

## Testing philosophy

Small unit tests, only for genuinely non-trivial logic (bit-packing, boundaries, parsing,
non-obvious invariants) — not one per function, not adapter/glue code. When a test fails, ask
whether it caught a real bug or is brittle; passing-by-construction tests aren't worth keeping.

## Architecture

A Cargo workspace isolating format- and UI-specific unsafe/FFI code behind format-agnostic cores.

- **`crates/core`** — no system deps. `MidiEvent` (fixed 3 bytes + frame offset; sysex dropped,
  so it moves through lock-free rings), `ParamChange`, `ring_buffer` (rtrb SPSC), the
  `HostedPlugin` trait (`process` renders into the plugin's own buffers, then `audio_output(ch)`
  reads them — no slice-of-slices; `audio_input_mut`, `midi_output`, `set_param`,
  `set_transport`), metadata (`PluginInfo` with an id unique across formats, `ParamInfo` in the
  format's own terms, `PresetInfo` in the format's own preset storage), and
  `MidiFilter`/`MidiRouter` (a slot's zone; note-offs follow tracked note-ons, never the filter,
  so changing a filter or transposition never strands a note). → `docs/architecture/core.md`
- **`crates/lv2-host`** — LV2 via `livi`/`lilv`: scan (`Lv2Scan`, off-thread), instantiation,
  atom ports (MIDI out, GUI channel, setBfree's control ring), control outputs (meters), params,
  presets and state files (a raw lilv `PresetWorld`; state save/restore must not overlap `run`),
  `time:Position`, inline displays, the worker thread. A plugin's `Drop` waits for its GUI leases
  (up to 3 s, then leaks). → `docs/architecture/lv2.md`
- **`crates/lv2-ui-host`** — an LV2 plugin's own GUI (External UI or X11UI via `suil`), each on a
  thread of its own; port messages are forwarded to the single engine-driving thread, never
  written to the engine directly. UI binaries are pinned (`RTLD_NODELETE`). **Gotcha:** don't use
  `lv2_raw`'s External UI host struct (unimplementable `ui_closed` signature, `Option<*const>`
  fields) — check new `lv2_raw` structs for `Option<*…>` fields. → `docs/architecture/lv2.md`
- **`crates/vst3-host`**, **`crates/vst3-ui-host`** — VST3 on the `vst3` bindings: modules loaded
  once and **never unloaded** (JUCE), kinds probed and cached, a plugin split into `Vst3Plugin`
  (audio thread) and `Vst3Controller` (main thread); CCs via `IMidiMapping`; `.vstpreset` files.
  Editors run on the main thread, pumped by `idle()`. → `docs/architecture/vst3.md`
- **`crates/clap-host`**, **`crates/clap-ui-host`** — CLAP on `clap-sys`: modules never unloaded,
  `ClapPlugin`/`ClapController` split, host extensions, preset discovery (cached), our own state
  files for user presets, remote controls, param indications; the controller's `idle` must run
  every ~16 ms on the main thread. GUIs embedded via X11 on the main thread.
  → `docs/architecture/clap.md`
- **`crates/engine`** — the real-time wiring shared by CLI and GUI: 6 slots
  (`SLOT_COUNT`), each up to 8 MIDI effects → instrument → up to 8 audio effects, then the master
  chain (addressed as slot `MASTER_SLOT`), master gain and boost, the metronome (also the plugins'
  transport), then the master limiter (−1 dBFS, 1–5 ms look-ahead; `limiter.rs`). Slot and master
  level meters through atomics (`meter.rs`). `rack.rs` is the audio thread; `engine.rs` the control side, which mirrors every
  chain and addresses plugins by stable `PluginKey`. One command queue keeps everything in order.
  Also: MIDI inputs, control surfaces and MIDI learn's mapping thread, lending (for work that
  mustn't overlap processing), mono effects replicated per channel (the first instance stands
  for both), device switching without reload, presets/state files, setBfree's
  atom protocol. `Engine`'s `running` field is declared before the hosts on purpose (drop order).
  → `docs/architecture/engine.md`
- **`crates/gui`** — the Slint app: scenes pane, 6 slots (header, instrument panel from panel
  profiles, FX squares with sliders and inline displays, MIDI routing), right sidebar (settings,
  panic, transpose, metronome, master), control surfaces panel and MIDI learn, presets, scenes
  with drafts, session save/restore, the electric piano's own window (`EpianoWindow`), the
  Settings window (tabs: Sounds and plugins, Plugin folders, Appearance, Audio, About) and the first-start
  "Sounds and plugins" popup, one list component for both. `AppState`/`AppLogic` globals are the Rust↔UI contract.
  → `docs/architecture/gui.md`
- **`crates/surfaces`** — control surfaces (MIDI controllers as banks of controls) as JSON:
  ports, pages, variants, shift twins, drivers (Nektar LX88+), default mappings, feedback.
  → `docs/architecture/surfaces.md`
- **`crates/instruments/{common,sfz,dsp,piano,orchestra,epiano}`**, **`crates/builtin`** — what cores
  share (`Control`, the state format, the `Engine` trait), our SFZ sampler (streaming, real-time
  safe), DSP blocks, the piano (Salamander grand, VCSL upright) and its sample download, the orchestral families
  (strings, brass, woodwinds, mallets, saxophones, bass; SFZs generated by `orchestra/gen/`), the modelled electric piano (tine and reed), and the `Builtin` plugin format wrapping any core. → `docs/architecture/instruments.md`
- **`crates/packages`** — installing recommended plugins: where each comes from (distribution
  package per family, pinned vendor package, pinned archive, website), a blocking PackageKit
  D-Bus client (zbus; interactive transactions so polkit asks for the password) and, without
  PackageKit, the archive unpacked into the per-user plugin folders. → `docs/architecture/gui.md`
- **`crates/plugin-check`** — end-to-end check against real plugins. → `docs/architecture/plugin-check.md`
- **`crates/instrument-compare`** — renders fixed MIDI tests (notes, chords) offline on our
  instruments, LV2 plugins, GM soundfonts and SFZ instruments; levels, harmonics, decay, spectrograms side by side.
  → `docs/architecture/instrument-compare.md`
- **`src/main.rs`** — the headless CLI: loads one `--plugin` into slot 0, then loops on
  `idle_plugins`/`collect_retired`.

### Slint gotcha

A widget that sets its own property on interaction (`Slider.value`, `Switch.checked`,
`ComboBox.current-index`, checkable `Button.checked`) replaces that property's binding for good.
Controls that must follow outside changes re-assign it from a `changed source =>` handler, or use
a property the widget never writes. Every Slint window has its own globals: secondary windows'
callbacks are forwarded by Rust.

### Real-time audio thread rules

The audio callback never allocates, locks or blocks:
- `MidiEvent`/`ParamChange`/`MapperCommand` move via `rtrb` rings, pre-allocated.
- All buffers are pre-allocated before `stream.play()`; chains are fixed arrays rearranged by
  rotation; stage-to-stage MIDI overflow is dropped, never grown.
- Plugins enter the callback already instantiated and leave via the retired ring; they are never
  constructed or dropped on the audio thread.
- The callback loops over `data` in `max_block_size` sub-chunks (some devices exceed it).

On the callback path (`Engine::start`'s closure, `crates/engine/src/rack.rs`, `HostedPlugin`
`process`/`set_param` implementations): no `Vec::new()`/`.collect()`/`format!()`/`log::info!`.
Only `log::error!`/`log::warn!` on rare error paths are tolerated.

### Known simplifications (not bugs)

Full reasoning in `docs/architecture/known-simplifications.md`.

- Fixed rack, not an audio graph: no inter-slot routing, sends, sidechains (fed silence),
  per-effect bypass or latency compensation. Mixing is **in-process** by decision.
- MIDI events always get `frame_offset = 0`; only F32 output; only 3-byte messages between stages.
- An output device at another sample rate reloads the rack (a plugin rescan doesn't).
- VST3 and CLAP hosting are minimal (restart requests mostly ignored, main buses only); VST3
  values read back after a state load can be stale (Surge XT).
- VST3/CLAP GUIs run on the main thread: a hanging one freezes the app.
- LV2 UI hosting: bare X11UI and External UI only validated; float and atom protocols only.
- A wedged plugin GUI (Helm's JUCE LV2 wrapper) is never joined; the GUI clears its open state
  regardless. JUCE's shared lock then blocks re-instantiating that plugin until restart —
  accepted. **Don't propose out-of-process plugin isolation** reactively; it was designed and
  rejected (conflicts with in-process mixing).
- setBfree-style atom-only settings aren't recorded host-side (presets still capture them).

## Remaining format work

VST2/LXVST via `vst2-sys`/bindgen — lowest priority, for legacy plugins only. Each format gets its
own adapter crate implementing `HostedPlugin`; our instruments are the `Builtin` format.

## Plugin GUIs and Wayland (decided)

The app's own windows are native Wayland; every plugin GUI is an X11 window via Xwayland (VST3
defines only X11 editors, LV2 has no Wayland UI type, installed CLAP plugins all offer X11).
Costs: plugin windows can't be tied to the main window, may blur under fractional scaling. Don't
force the app onto X11. Revisit only if plugins adopt CLAP/VST3 Wayland interfaces. Test runs that
take screenshots unset `WAYLAND_DISPLAY`.
