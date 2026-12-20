# GUI: `crates/gui`

Detailed reference; CLAUDE.md has the summary. Keep this in step with the code, like CLAUDE.md.

## crates/gui (live-keys-gui, binary live-keys-gui)

The Slint app. `build.rs`
(`slint-build`) compiles `ui/app.slint`: one window, no tabs — `live_tab.slint` (the scenes
and slots) with the **right sidebar** (`sidebar.slint`, 300 wide) beside it, and the
**control surfaces panel** (`surfaces.slint`) under both, the window's whole width (so a
keyboard like the LX88+ fits without scrolling at the minimum width). The window opens at, and can't shrink
below, 1500×995 (in the Penpot design, the Live view is 1200×995 and the right sidebar
300×995, as drawn inside its "MIDI learn" window boards — "MIDI learn 1" at the minimum
size, "MIDI learn 8" full screen with the LX88+). Its layout is pinned to the window (`x`/`y`/`width`/`height`) because the panel's
room is computed from the window's height (`AppWindow`'s `fits-expanded`/`squeeze`): tall
enough (≥ 983 px), the panel is docked and expanded (140 px, `SurfaceSizes`) unless the user
collapsed it (`AppConfig.surfaces.collapsed`, `set-surfaces-collapsed`); otherwise it's one
44 px row whose button shows it expanded over the bottom of the slots. Whatever the panel
takes beyond the 995 px the slots need, the slots give up as padding: `SlotPanel.squeeze`
(0..1, through `LiveTab`) shrinks the header by up to 40 px — taken from above the preset
dropdown (top padding, gaps, a smaller name row and volume knob), so the dropdown keeps a
margin above the tab bar —, closes the gap between the zigzag knob rows, and the first tab's padding and
spacing. F11 and the fullscreen icon at the top of the sidebar toggle `full-screen`, remembered in
`AppConfig.fullscreen` (`changed full-screen` → `AppLogic.fullscreen-changed`) and applied with
`Window::set_fullscreen` before `run`, so the app starts as it was left;
Escape leaves MIDI learn — both in the `key-pressed` of a `FocusScope` around the whole
window (key events go up from the focused element through its parents; `KeyBinding`s in it
didn't fire), which gets the focus back when learn mode starts or stops. **The surfaces panel**
(`src/surfaces.rs`: `SurfacesUi`): a device is a port, or the ports one surface spans
(`Library::device_of`, so the LX88+'s MIDI1 and MIDI2 are one "Nektar Impact LX88+");
the devices shown are `AppConfig.surfaces.devices`, or,
until the user picks (`None`), every device plugged in that has a known surface; a
checklist like a MIDI input's (`AppState.surface-devices`, `toggle-surface-device`) picks
them, and `sync_surfaces` hands their ports to `Engine::set_surface_devices`. Each shown device
is a `SurfaceView` of `SurfaceControlView`s (kind, label, cell, last value, pressed/moving,
hidden — another page's, or a shift twin), with its pages (clickable: `surface-page`), the
shown page's variant (click/right-click steps it: `surface-variant`, kept in
`AppConfig.surfaces.variants`) and its driver's switch ("DAW mode on/off":
`toggle-surface-driver`, off = in `AppConfig.surfaces.without_driver`, read as one port),
drawn by `SurfaceDrawing` (`SurfaceFader`/`Knob`/`Pad`/`Button`, which follow their
cell's size), or a note that no surface
is known for it; the poll timer's `learn::Learn::poll` feeds the surface events of
`Engine::take_mapper_reports` to `SurfacesUi::apply` (a `Reader` per device; a pad's
channel pressure goes to the held pads) and `tick` (faders/knobs stop showing as moving after
250 ms; `AppState.surface-activity` lights the row's dot). **MIDI learn** (see
`docs/design/midi-learn.md`): `src/mappings.rs` (`MappingsUi`, in `Rack::mappings`) keeps
the mappings — with the scene: `SceneMapping`s per plugin key, saved in each plugin's
`PluginState.mappings` in `slot.json` (slot presets, scenes, the session, undo; through
`Rack::plugin_extras`) and replaced by `load_slot_preset`, with the bases of the plugin's
modulated targets (`PluginState.values`, `MappingsUi::saved_values`, put back after its
state file by `restore_values`; setBfree's through `Engine::restore_setbfree`, which sends
them again once the plugin reports its loaded state); in every scene:
`GlobalMapping`s (`RackTarget`: a plugin by slot and id, a panel position, a slot's or the
master's volume, mute or transposition, the metronome's volume, play or tempo, the
**selected slot**'s panel position or drawbar, and actions on a press — select the
slot `step` on, load the selected slot's instrument's preset `step` on
(`step_instrument_preset` in `main`), recall the scene `step` on in the list's order, one
by name or the list's `number`th (`step-scene`/`recall-scene`/`recall-scene-number`:
`Rack::scene_stepped`, `load_scene`), MIDI
panic; a row of one shows "On press") and
`ControlSettings` per `surface/label`, in `AppConfig.surfaces` (`MappingsUi::store`
writes them back; each of a surface's `defaults` is added once,
`MappingsUi::install_defaults`, remembered as `<surface id>/<its JSON>` in
`AppConfig.surfaces.defaults_installed` — so one deleted stays deleted and one added later
arrives) — resolves them against what's loaded (`Concrete`; a plugin target's
conversions go through its panel control, `profiles::Control::to_value`/`position`/
`steps`/`text_at`, or a plain one) into the engine's setup (`build_setup`; not handed over
if it does what the last did, so takeover state survives; rebuilt when `setup_dirty`, set
by `refresh_slot`, panel rebuilds, surface changes and edits; `Installed::indications`
collects each plugin parameter a shown control drives, labelled with the control — several
joined, "K1, F1" — and described with the device, which `Learn::rebuild_setup` hands to
`Engine::set_param_indications` with each new setup), and runs learn mode: the
selected control (clicked in the panel — `learn-select`, which also starts learn mode,
there being no button for it, and ends it when the control clicked is the one selected —
or moved while learning), the targets pane's rows (`LearnTargetRow`s; a target just
assigned — clicked, Assign, an action — opens expanded, `MappingsUi::expand_next`), the
right-click popup (a draft until "Assign"), and `LearnFlags`
— per on-screen target 0/1/2 (not a target, possible, the selected control's), and for a
selected button or pad the **actions menu** (the "+ Action" row ending the learn pane's
targets, `AddActionRow`, opens `ActionsPopup`:
`mappings::actions(ActionMenu, scenes)` — previous/next scene, "Scene by name…" and
"Scene by number…" (each opening a second list, `ActionItem::Open`; numbers up to at least
8, so buttons can be mapped before the scenes exist), previous/next slot, the selected
slot's previous/next preset, MIDI panic — as `AppState.learn-actions` (`LearnAction`: text,
whether it opens a list), picked by `learn-add-action` → `MappingsUi::add_action`, a press
kept in every scene; `learn-open-actions` starts on the first list) — and, for any
selected control, "+ Parameter": a search over every parameter of every loaded plugin
(`learn-filter-params` fills `AppState.learn-param-rows`, "<slot> · <plugin> ·
<parameter>", and `learn-param-count`; `Learn::filter_params`), `learn-pick-param` mapping
one like a click on screen (`MappingsUi::add_param`: kept with the scene, expanded next;
the row ending the pane's targets, `AddRow`, opens `ParamPickPopup`: a search field
over `LearnParamRow`s — the name, then its slot and plugin in grey), in
`SlotState`'s `cell-learn`/`drawbar-learn`/`volume-learn`/`mute-learn`/`transpose-learn`
and `AppState`'s master and metronome fields, and each effect slider's
`EffectControl.learn` (`LearnFlags.effects` by key, shown by `Rack::show_effect_learn`;
learn kind `kinds::EFFECT_CONTROL`, index `effect_control_index` — (section ×
max(`MAX_EFFECTS`, `MAX_MIDI_EFFECTS`) + effect) × `MAX_EFFECT_CONTROLS` + slider, slot
`MASTER_SLOT` for the master chain; `Ctx.effects` the effects' panels, which
`Ctx::control_for` also looks in). `src/learn.rs` (`Learn`) is the glue: each
poll it applies the reports (`Applied`: shows a plugin value like a mouse edit would, sets
a volume in the config without sending it again, and does mute/transpose/metronome
through their `AppLogic` handlers; `Waiting`: the panel's ghost), rebuilds the setup if
needed, tells the engine of targets moved elsewhere (`sync_positions`, against what was
last seen), and refreshes the view; it also handles every `learn-*` callback. A
modulated target's base is kept per setup target (`MappingsUi::reported`, and `edited`
for a knob dragged on screen); `MappingsUi::decorate` shows it on the panel's knobs
(`PanelCell.modulated`/`mod-low`/`mod-high`/`mod-value`: `Knob`'s outer arc and dot),
and a volume's base is what the config keeps.
**The surface editor** (`src/surface_editor.rs`: `Editor`, a working `SurfaceSpec` for
a device, logic only and unit-tested — add, reshape, renumber, move and delete banks;
learning a bank in turn, one control, or a whole device grouped into banks; its glue is
`Learn::connect_editor`/`refresh_editor` in `learn.rs`, the `edit-*` callbacks and
`AppState.editing`/`edit-*`, with the editor's bank and control models refilled in place
so a dragged handle survives) is `SurfaceEditor` in `ui/surfaces.slint`, laid over the
bottom of the slots by `app.slint`; it's opened by "Edit" beside a surface's name or a
device-without-surface card's buttons. Saving reloads the library
(`SurfacesUi::reload`) and `sync_surfaces`.
`ui/learn.slint`: `LearnPane` (over the scenes pane while `AppState.learning`),
`TargetSettings` (mode, range, levels, momentary value; for a control with feedback a
"Light" section — "Follows this target", "Invert light", and a `Select` of the control's
palette with swatches (`LearnControl.palette`/`palette-colours`, from
`driver::palette` while its driver runs) or else a "Lit value" `Stepper`, all through
`learn-set-light(row, what, value)` → `MappingsUi::set_light`; kept per mapping as
`LightSettings` — `light_follows`, `invert_light` (`None` = the target's default, on for
mutes, `RackTarget::inverts_light`), `light_colour`, `lit_value` — flattened into a
`GlobalMapping`/`SceneMapping`), kept with the scene or in every
scene, this parameter or this panel position; a toggle's level sliders are in a `for`, so
`MappingsUi::refresh_view` refills the rows' (and the popup's) levels models in place —
a new model would rebuild the sliders mid-drag), and `LearnTarget`, laid over each target
widget while learning (outlined; filled and badged when the selected control's; click
adds or removes, right-click opens its popup). **Look:** the Live view and sidebar follow the Penpot
design (its components have Slint counterparts): `ui/theme.slint` has `Theme` (the design's
greys in dark mode, a derived light variant otherwise — following `Palette.color-scheme` —
with `Palette.accent-background`/`-foreground` as the primary colour, so the style's accent
theming keeps working; sizes; the font), `Icons` (Lucide SVGs, recoloured with `colorize`)
and `Artwork` (header photos). Bundled assets live in `ui/assets/`: Source Sans 3
(`fonts/`, imported in `theme.slint`, the window's `default-font-family`), Lucide icons
(`icons/`, lucide-static 0.460.0 — add new ones from the same version) and CC0/public-domain
photos (`photos/`, 600×300, with `CREDITS.md`). The app has no icon of its own yet: the
desktop shows `live-keys.desktop`'s generic one, matched to the windows by the app id `main`
sets with `slint::set_xdg_app_id` (after the first window exists, before any is shown). `ui/widgets.slint` has the design's
components: `KButton` (icon and/or label; `active` = the primary colour; `tooltip`, shown
by Slint's `Tooltip` on hover and its accessible label; `icon-size`), `TextField`,
`DropdownButton`, `Select` (a ComboBox look-alike on a `PopupWindow`), `ListItem`, `TabBar`,
`Stepper`, `PillTab` (a labelled tab filled in the primary colour when current: the
picker's and Settings' tabs), `Tick` (a checkbox in the primary colour with an optional
label; it only asks, through `toggled`), `FxSlot` (an 80px square: the effect's inline display — `display`/`has-display`, from
`AppState.inline-displays` at `EffectRow.display` − 1 —, fitted, with the name only on hover; else the name over a compressor/filter
curve — `EffectRow.graph`, guessed from the name by `slot_view::graph` — or a faint +; it
reports a click, or a drag once the pointer moves 4 px: `drag-moved`/`dropped`/
`drag-cancelled`, `pressed-x/y`) and `ScrollIndicator`; `Knob`/
`LabelledKnob` in `knob.slint`; `RangeSlider` and `SingleSlider` (the design's one-handle
Single slider, never setting its own value) in `range_slider.slint`. `KButton`'s `small`
is a list row's button (Remove, Get it). The plugin picker and parameter window still use
std-widgets (with the new default font). `globals.slint` defines the host/UI interop
contract (`AppState` = state Rust pushes in, `AppLogic` = actions the UI asks Rust to handle),
per the project's Slint skill guidance; the structs exchanged live in `types.slint`
(re-exported by `globals.slint`). **Preview data:** every `AppState` property the host fills,
and `ParamsWindow`'s, defaults to `Platform.uses-mock-data ? MockData.x : …` — true only in
the editor's preview/`slint-viewer`, and compiled away in the app — with `MockData` in the
generated `ui/mock_data.slint`: a real session's UI state, written on exit when the app runs
with `LIVE_KEYS_MOCK_DATA` (`src/mock_data.rs`: a `ToSlint` trait writing values as Slint
literals, implemented per struct by `slint_struct!` from a field list — add new struct fields
there, and new `AppState` properties to `generate` and to `MockData`). **Panel profiles**
(`src/profiles.rs`, the slot's first tab; see "Panel profiles" in `docs/design/plugins.md`):
`Profiles::panel(plugin id, params)` gives a `Panel` — an optional fixed section of drawbars,
a pool of `Control`s (id, name, label, switch text, `Widget` knob/switch/lever/drawbar,
`Target::Param(id)` or `Target::Setbfree(function)`, `choices`, `Overrides`
min/max/steps/invert/default) and the shown controls (`row`: pool indices, at most `max` — `MAX_CONTROLS` (10), or
`MAX_CONTROLS_WITH_DRAWBARS` (5) under drawbars). `Control::read`/`write`
convert between a target's value and the UI's `CellValue` (`Position` 0..1 — log-scaled
through `slot_view::position`/`knob_value` —, `On`, or `Index`: the nearest choice, or a
drawbar's level 0..=8; setBfree's drawbars are inverted, `level = rint((127 − v)·8/127)`), and
`value_text` shows it. Shipped profiles are `crates/gui/profiles/*.json` (setBfree, mda
EPiano, Helm, Surge XT and Vital — the CLAP builds — and our instruments, `builtin:piano`,
`builtin:strings`, `builtin:brass`, `builtin:woodwinds`, `builtin:mallets`, `builtin:saxophones`, `builtin:bass` and
`builtin:epiano`; for
effects the LSP compressors' LV2 builds, mono, stereo and sidechain), compiled in (`SHIPPED`; add new ones
there). A profile's `plugins` lists the ids it applies to (variants sharing parameter
symbols share one file); a profile's pool is its controls only (more through "More
parameters…"), so a plugin with many technical parameters gets a short menu. A control's `{ "param": "<symbol>" }` target matches `ParamInfo::symbol`, and is left
out if the plugin lacks it. User profiles are `<data dir>/live-keys/profiles/*.json` (same
format, replacing a shipped one wholesale), and `rows.json` there is the user's row per
plugin (`UserRow`: the shown controls' ids, plus `param:<id>` controls added via "More
parameters…", which stay in the pool), written by `add_control` (appends; replaces the
control at a given index when full) and `remove_control`, and removed by `reset_row`
(both take a `PanelKind`: an instrument's panel, or an **effect's** — `effect_panel`: no
drawbars, at most `MAX_EFFECT_CONTROLS` (4), its profile's row or else its first
`DEFAULT_EFFECT_CONTROLS` (2) continuous parameters; same `rows.json`, by plugin id). A plugin without a profile gets every parameter
(`param_control`) as its pool and its first ten continuous ones shown — unless it suggests
some (`Profiles::set_suggested`, by plugin id: pages of parameter ids, a CLAP plugin's
remote controls from `Engine::suggested_params`, given whenever its panel or sliders are
built): those lead the pool in page order, and its first page with any of its parameters
is the default row, up to the panel's or sliders' default count (`generic_pool`); a default
whose controls went missing is filled from the pool, up to its own length; a user's choice
just loses the missing ones. Unit-tested (value mappings, row resolution and adding, the
shipped files parsing). `config.rs` handles settings persistence (`dirs` +
`serde_json`; a `config.json` that can't be read is renamed `config.json.unreadable` and
the defaults used, rather than overwritten at the next save; version 2 added
`sounds_popup_seen`, empty in an older file). **Saved files survive
updates** (`src/migrate.rs`): `config.json`, `session.json`, `slot.json` and `scene.json`
are each a `migrate::Format` — a `"version"` key (missing = 1) and a list of migrations,
`fn(&mut serde_json::Value)`, each upgrading one version to the next. `Format::read` runs
the ones a file needs before deserializing, so the structs only describe the current
format; `Format::write` adds the current version (a `#[serde(flatten)]` wrapper, keeping
the field order). A file from a newer version is an error. The scene order list and the
profiles' `rows.json` aren't versioned yet (not objects); user profiles and surfaces are
hand-edited formats shipped with the app, whose shipped files change with them. `main.rs` wires it all to `live-keys-engine`/`live-keys-lv2-ui`/
`live-keys-vst3-ui`. **MIDI inputs** (`AppConfig.midi_inputs`, never empty; input 1 can't be
removed; on a first run, every device present but Midi Through becomes input 1's devices): the sidebar lists them
(`MidiInputItem` in `sidebar.slint`: its number, then a dropdown summarising its devices that opens
a `PopupWindow` checklist of every device present plus the input's remembered ones marked
"(not connected)" (`src/midi_inputs.rs`: `MidiInputsUi`, its per-input device models refilled
in place so an open checklist survives updates). Devices stay assigned until unticked. Every
`MIDI_PORT_POLL_INTERVAL` (1 s) the GUI calls `Engine::sync_midi_inputs`, which reconnects
assigned devices that reappeared. Each slot has a numbered toggle button per input
(`SlotConfig.midi_inputs` mask, default input 1; `SlotState.midi-inputs: [bool]`); a new
input starts off in every slot, and removing one shifts later inputs' bits down
(`remove_input_bit`). Changes go through `apply_midi_inputs`. Plugins are added through one **plugin picker** popup
(`ui/plugin_picker.slint`: `PluginPicker`, a `PopupWindow` over the whole window, wrapping
`PickerPanel`) for one `PluginKind` (`Category` global: 0 instrument, 1 MIDI effect,
2 audio effect), with a search field (focused on open; Enter picks the first match). Each slot
section's "+ Add"/"+ Choose"/"Replace" button opens it for that section's kind; the master
chain's for audio effects. The MIDI-effect picker is just a hint line, the search and the
list. The **instrument picker** has two tabs (`PickerTarget.tab`, reset to 0 on open):
**Instruments**, a scrolling two-column grid of curated cards, and **Custom**, the full list;
the **audio-effect picker** likewise **Effects** (curated rows, below) and **Custom** (the hint
line, search and list).
A popup's own properties can't be set from outside it, so its slot, kind and tab live in the
`PickerTarget` global. Everything is filtered in Rust (`Picker`: every plugin sorted by name;
`AppLogic.filter-picker(category, query)` refills `AppState.picker-rows` — every search word
must appear in name + format, pinned first, the first unpinned row flagged `after-pinned` for a
divider — and, for instruments, `AppState.picker-cards`). Pins (a row's or a card's star) are
`AppConfig.pinned_plugins`, toggled by `toggle-pin`.
The cards (`InstrumentCard`, built by `curated.rs`) come from the fixed table
`curated::CURATED`: per instrument the id of its one default format variant (built-ins, setBfree
LV2, Surge XT and Vital CLAP), an alias, a description (what the search matches, with the
format), an `Artwork` index and a default preset; pinned cards first, otherwise in table order.
A card shows the photo under its tint, the alias, format, an (i) when the plugin has a note
(`InstrumentCard.info`, from `live_keys_packages::about`; `InfoButton` in `widgets.slint`: a
16 px Lucide `info` icon that opens a 300 px popover with the text, closed by a click
elsewhere, here opening leftwards) and star, the description, a preset
`Select` and an **Insert** button. Its presets are listed without loading the plugin
(`Engine::plugin_presets`: built-ins' tables and preset files, LV2 presets via lilv, VST3
`.vstpreset` files, CLAP preset discovery, plus our own state files); with none, the dropdown
has one "Default" entry (id "", no preset applied). A CLAP plugin's first preset listing runs its
preset discovery (Surge XT's 2,966 presets: 0.7 s; cached per run, kept across rescans for a
plugin found in the same file), so until then (`Engine::plugin_presets_listed`) its card isn't
given them: `presets-pending`, the dropdown holds only the default preset's name with id
`curated::DEFAULT_PRESET` (or "Default", ""). Opening it (`Select.opening`, before the popup)
calls `AppLogic.list-card-presets(id)`, which lists them into that card's row only (a refilter
would rebuild the card under the open dropdown); Insert with the pending id looks the default
preset up then (`curated::preset_id`) — loading the plugin lists its presets for the slot anyway. The default preset is selected if present, else the first. A curated
plugin not found by the scan, or a built-in instrument whose samples aren't downloaded, gives
a greyed card (`installed: false`) whose accent button (`install-label`) is **Install**,
**Download** (a built-in's samples), or **Get it** for one that only has a website (Vital); a
plugin with no install sources keeps a disabled "Not installed". The button calls
`AppLogic.install-plugin(id)`, which adds it to the **download queue** (below; a website-only
plugin opens its site with `xdg-open` instead); while queued or running the card shows it
(`installing`, `install-status` — "Waiting…", "Downloading… 120 of 280 MB", PackageKit's
status, "Unpacking…" —, `install-progress`, below 0 for an indeterminate bar), in place of the preset
dropdown and button. A built-in's card turns active once its samples are in (the cards are
refiltered, which lists its presets); it isn't inserted. A plugin's, once its packages are in:
`Scanner::start_quiet` scans without `AppState.scanning` (the picker keeps its cards; the card
says "Adding it…"), and only the formats of the plugins waiting for it
(`Downloads::scan_formats`, from their ids via `live_keys_engine::plugin_format`), through
`Engine::rescan(extra_dirs, formats)` — for LV2 only the bundles new since the last scan are
loaded (see `engine.md`). Any install that ends in `State::NeedsScan` (a package, a download) gets the same. When that scan is installed `Downloads::scanned` lets the card turn
active, or shows "Installed, but live-keys didn't find the plugin". Failures (the password
dialog cancelled, nothing to install it from here, a download that doesn't match its checksum…) show in place of
the description for `ERROR_SHOWN`, then the button comes back. A plan that ends at the website
(no package for this system) opens it too.

**The curated effects** (after the Penpot boards "Add effect 1/2"): the audio-effect picker's
(a slot's and the master chain's) **Effects** tab. Its layout: the search, a row of category
chips (`Chip`: 26 px pills, the active one in the primary colour; the picker opens on All:
`choose-plugin` in `app.slint` calls `set-effect-category(0)`), then the sections scrolling,
each an uppercase heading (`EffectSectionHeading`, as "Sounds and plugins"' headings) over one
54 px row per effect (`EffectCardItem`): its glyph (26 px, in its category's colour, at 45 %
when not installed), name with an (i) for its note, the description (or the install error, in
the error colour), on the right the format pill, star and Insert / Install / Get it — or while
it installs the status text, with a 3 px bar (`ThinProgress`, a sliding segment when the
progress isn't known) under the description. Enter inserts the first row if it's installed.
The glyphs are our own drawings (`ui/assets/fx/*.svg`, white 24×24 line drawings) in the
`FxGlyphs` global (`theme.slint`): `images` indexed by `EffectCard.glyph`
(`curated::EffectGlyph`'s order, each `CuratedEffect` naming its own), `colors` by
`EffectCard.category-index` (`EffectCategory::ALL`'s order), darker variants in the light
scheme. The Effects tab's data is `AppState.picker-effect-sections: [EffectSection]` (`title`, `cards:
[EffectCard]`), refilled by `filter-picker` for audio effects from `curated::CURATED_EFFECTS`
(per effect: the id of its one format variant, an alias, the plugin's own name, vendor, a
description naming the vendor, an `EffectCategory`, an `EffectGlyph`). `curated::effect_groups` makes the
sections: with the "All" chip, "Pinned" first (pinned effects matching, not repeated in
their categories) then EQ, Dynamics, Reverb, Delay, Modulation, Distortion, leaving out empty
ones; with a category's chip (`AppState.effect-categories` "All", then the headings;
`effect-category`, set by `AppLogic.set-effect-category(index)`, kept in `Picker`) that
section alone, its pinned effects first. The search (alias, plugin name, vendor, category,
description, format) combines with the chip. An `EffectCard` is `id`, `name` (alias),
`description`, `category`, `category-index`, `glyph`, `info`, `format`, `pinned`, `installed` and the same install fields
as `InstrumentCard` (`install-label`, `installing`, `install-status`, `install-progress`,
`install-error`, filled by `Downloads::show` through its `Card` trait); no presets (an effect
starts from the plugin's defaults). Insert is `pick-plugin(slot, Category.audio-effect, id)`,
the star `toggle-pin`, Install/Get it `install-plugin`. Each section's cards are a model of
their own (`Picker::effect_cards`) so `Picker::show_downloads` updates them in place.

**The download queue** (`downloads.rs`'s `Downloads`, held by the `Picker`): one queue for
our instruments' sample sets (`live_keys_builtin::Samples::install`) and curated plugins'
installs (`live_keys_packages::install`), each item on a thread of its own, one at a time in
the order asked for — the cards, the "Sounds and plugins" view and the missing-samples dialog
all add to it and all show it, so each shows what the others started. Per item: waiting,
running (progress text and fraction: a sample set's megabytes against its estimated size;
PackageKit's status), a plugin's "Adding it…" until a scan finds it (no longer holding up the
queue), failed with a message (kept until retried or cancelled). `cancel(id)` drops a waiting
or failed item and stops a running download; `cancel_all` stops the running one and drops the
rest. A plugin's install can't be stopped from here (its password dialog can). It also caches
whether each sample set is installed (`live_keys_builtin::sample_sets`, checked on disk at
start, after a download and after a removal: `recheck`), so cards and rows don't stat
thousands of files per refresh. It removes sample sets too (`Downloads::remove`, not queued:
a thread each, `Samples::remove`), refused while the set is queued or downloading; meanwhile
the set counts as not installed and shows "Removing…" with an indeterminate bar (as
"Waiting…" does) on its card and row, `pick` refuses to load it and `enqueue` to download it;
once done it's checked on disk again, and a failure is the view's `message`. Likewise a
plugin installed from its archive (`archive_installed`: its package is in the archive
manifest, `archive::installed_packages`, cached, re-read after an install and a removal): `remove` deletes it on a thread
(`live_keys_packages::archive::remove`), refused while it's queued or installing, and once
done asks for a scan of its format (`Polled::needs_scan`, `scan_formats`), so it disappears
from the plugin list and its card greys out. `kick` in `main`
refreshes the cards and rows at once and runs `INSTALL_POLL_INTERVAL`'s timer while the queue
is busy or a removal runs (`Downloads::poll` collects finished items and removals and starts
the next item). A plugin's item stands for its package (`downloads::same_package`): every card and row
of a plugin of that package shows it (the three Dragonfly reverbs alike), and asking for another
of them, cancelling or removing one, acts on that item. At start it also asks, on a thread, how
each curated plugin's package would be installed here (once per package, plans kept by package name) (`live_keys_packages::plan_all`: one PackageKit connection, `Resolve` only, no
password; collected by `poll`, which `kick` runs at start: the plans count as busy), so
`Downloads::source_line` can say it on the plugin's row, with its size: "From your
distribution's packages", "From your system's packages" (installed, yet not found), "Surge's
own package; asks for your password", "Surge's own download, into your plugin folder" (the
archive's download size; once installed from it "…, in your plugin folder" and what it takes
on disk), "From Vital's website" — the name from `About.name`, the sizes from
`About.archive_sizes`. Until the plans are in, and for a plugin installed some other way, the
row shows the curated description instead.

**"Sounds and plugins"** (`sounds.rs`; the view is `ui/sounds.slint`'s
`SoundsAndPluginsList`, one component for the Settings window's first tab and the main
window's first-start popup, after the Penpot boards "Sounds and plugins 1" and "Settings
1–2"; `docs/design/plugins.md` Part D): the data contract is the
`SoundsAndPlugins` global (`globals.slint`), which both windows have (each its own instance,
with its own rows: every row in Settings, the popup's in the main window; Rust wires both's
callbacks alike, each acting on its window's rows). `rows: [AssetRow]`
(`types.slint`): per built-in sample set (section 0, in the instruments' order: Grand Piano,
Strings, Brass, Woodwinds, Mallets, Saxophones, Bass — the Electric Piano has none) and per
curated plugin (section 1: setBfree, Surge XT, Vital) and per package of curated effects
(section 2, "EFFECTS", `curated::effect_packages`, in the order of their first effect: LSP
Plugins, x42 Plugins, Dragonfly Reverb, ZAM Plugins, x42 Whirl, Sledge Distortion; its `id` is
its first curated effect's, which the install looks for, and it counts as installed when the
scan finds that one): `id` (the plugin id), `name` (the card's alias; a package's title),
`provides` (an effect package's effects by alias, "Hall Reverb, Room Reverb, Plate Reverb"; ""
otherwise), `detail` (a sample set's name and short licence, "VSCO 2 Community Edition (CC0)";
a plugin's source line, above, or its description), `credit` (a sample set's full credit; ""
for plugins), `info` (a plugin's note, behind an (i) beside the name, as on the cards; ""
for none), `size` (download, or on disk once installed; "" for a plugin of unknown size),
`state` (`AssetState`: not-installed, installed, waiting, running, failed, removing), `progress`,
`status`, `selected`, `get-it` (website only), `can-remove` and `remove-note` ("In use").
Totals: `selected-size` ("4.1 GB + 1 plugin": plugins of known size, from their archives,
count in the size instead), `selected-count`, `all-selected`, `busy`,
`message` (a removal failed or refused), `queue` (while busy, how far through what was
queued since the queue was last empty: "2 of 3 · 1.5 GB in all", `Sounds::batch`),
`batch-failed` (that batch ended with one of its rows not installed, judged when it ended:
`Sounds::batch_failed`) and
`samples-folder` (where samples go, `~`-relative, said under the popup's rows). Callbacks: `toggle(id)`, `select-all(bool)`,
`download-selected()` (queues the ticked rows in order), `cancel()` (`cancel_all`),
`remove(id)`, `get-it(id)`. Every row not installed is ticked until the user unticks it
(`Sounds::choices`). Plugins count as installed when the scan found them. **Remove** deletes
a set, or a plugin installed from its archive (PackageKit's installs are left to the system's
tools), on a thread (above), refused while its instrument is in a slot (`loaded_instruments`;
the UI poll timer refreshes the rows when that set changes) or being downloaded. **The
popup** lists the rows whose ids aren't in `AppConfig.sounds_popup_seen` (as of this start),
and `AppState.show-sounds-popup` is set once the first scan is in and the session restored
(`start_up`) if one of them isn't installed (`Sounds::popup_wanted`). Every id it listed is
added to `sounds_popup_seen` (`mark_popup_seen`) when it's dismissed with "Don't show this
again" (`AppLogic.dismiss-sounds-popup(true)`) or "Download selected" starts from it (from
Settings or a card it changes nothing): so it doesn't come back, and an update adding
instruments brings it back with only the new rows, ticked. **The list** (`SoundsAndPluginsList`):
a frame of rows under "OUR INSTRUMENTS" and "PLUGINS" headings — a `Tick` (rows not
installed nor queued), the name, the `detail` line (a failure's message in red instead; the
full credit as its tooltip), a progress bar while queued/removing (indeterminate) or downloading (determinate); on
the right the size or "Installed · size"/"Waiting · size"/the status, then Remove
(`can-remove`; else `remove-note`) or Get it (website only, not installed) — scrolling past
`max-list-height`; below it "Select all" and the queue or "… selected", followed by the
place's own buttons (its children). `locked` disables the ticks. Settings' footer: Cancel
while busy, Download selected (also while busy, adding to the queue). The popup (`app.slint`,
over everything but the samples dialog, on the dimmed window) has a welcome line, the list,
the samples folder, "Don't show this again", Later and "Download selected (size)"; after that
it stays open showing the progress (ticks locked, Close — the downloads go on, shown on the
cards and in Settings — and Cancel), and once the queue is idle it ends in a finished state:
"Done" closes it, and if something of the batch failed or was cancelled (`batch-failed`;
its rows ticked again, the failure on its row) the text says so; "Download selected" shows
whenever rows are ticked (tries again, or gets back what was removed meanwhile: a removal
after the batch doesn't make it say something failed). Its `started`/
`dont-show-again` state is the popup's own.

**`crates/packages`** (`live-keys-packages`, UI-independent; the cards and the "Sounds and
plugins" view use it): `recommended.rs` lists `Package`s — plugins that install together (a
name, their plugin ids, exact or a prefix ending in `*`: LSP's ~200 LV2 URIs) — and
`package(id)`/`sources(id)` map a plugin id to its package and its `Sources` — distribution
package names per `Family` (Debian/Ubuntu, Fedora, Arch, as checked in `docs/design/plugins.md`),
pinned vendor packages (URL, SHA-256, family, architecture: Surge XT's `.deb`), pinned
archives (`PluginArchive`: OS, architecture, URL, SHA-256, `ArchiveKind` tar.gz/tar.xz/zip/7z,
and which items to take into which `Folder`; the list per plugin in `docs/design/plugins.md`)
and a website. The packages: setBfree, Surge XT, Vital, AVL Drums, Dragonfly Reverb, ZAM, LSP,
x42-plugins and Calf (distribution packages only), x42 Whirl and Sledge Distortion. An archive takes the
format the distributions' packages give (LV2, Surge's CLAP, Sledge's VST3), so a plugin keeps
its id whichever way it got installed; a package lists only the plugins its archive has
(setBfree's x42 archive has no `b_whirl`, so x42 Whirl is a package of its own: setBfree's
distribution packages, x42's `x42-whirl` archives). Installing any of a
package's plugins installs the package; removing one removes the package. Beside it `about.rs` has `about(id)` → `About` (kept per package, looked up by any of its plugins' ids): the name the UI's source
lines use ("Surge"), an optional note (Sledge Distortion's telemetry; the (i) on rows and
cards) and the archives' sizes by URL (download and installed MB). `plan_all(ids)` says what
installing each would do (as `plan_install`, PackageKit connected once), for the rows.
`install(plugin id)` first looks for PackageKit: none when the
system bus has no `org.freedesktop.PackageKit` (neither owned nor activatable), it doesn't
answer, or `LIVE_KEYS_NO_PACKAGEKIT` is set (to test the archive path). With PackageKit it
asks `DistroId` (`ubuntu;26.04;x86_64`, plus `/etc/os-release`'s `ID_LIKE` for derivatives)
for the family and `Resolve`s the names (no password). Then `plan`: the repositories'
packages when every name resolves for the native architecture (all installed already → just
rescan), else the vendor package for this family and architecture (downloaded into `<cache
dir>/live-keys/packages/`, checked, installed with `InstallFiles`); without PackageKit or
with nothing from it, the archive for this OS and architecture; else the website.

**The plugin download** (`archive.rs`): the archive is downloaded like a vendor package
(progress "Downloading… 120 of 351 MB"; a copy in the cache that still matches is reused,
deleted once unpacked), then "Unpacking…" (by compressed bytes read) by our own code over
`tar`/`flate2`/`lzma-rust2`/`zip`/`sevenz-rust2` (7z with LZMA2 and BCJ2, for LSP; a
7z entry's Unix mode and symlink-ness come from the high 16 bits of its attributes): only the entries under the wanted items, file modes kept
(`& 0o777`; folders always `u+rwx`), symlinks kept; refused outright: entries with `..` or
absolute paths, symlinks whose target (read as written) leaves their item, an item that is
itself a symlink, writing through a symlink, hard links to outside the item (others become
copies). Each item is unpacked into a hidden `.live-keys-unpack-*` folder inside its target
folder (same filesystem; stale ones from an interrupted install are deleted first, once per
folder before any item's), then
renamed into place — all items or none (undone on a failure); an older copy of ours is
replaced. The folders (`Folder::path`): `~/.clap`, `~/.vst3`, `~/.lv2` and the data folder
(`$XDG_DATA_HOME`, for Surge's factory data in `surge-xt`) on Linux; Windows
`%LOCALAPPDATA%\Programs\Common\{CLAP,VST3}` and `%APPDATA%\LV2`, macOS
`~/Library/Audio/Plug-Ins/{CLAP,VST3,LV2}` (archives listed, not tried on those systems). An item already there that isn't ours stops the install
for a plugin folder ("… is there already"); in the data folder it's kept and used. What was
put in place is recorded per package in `<data dir>/live-keys/plugin-downloads.json`
(`{"version": 1, "packages": {name: {url, paths}}}`; `archive::installed_packages`), which
Remove (`archive::remove(plugin id)`: its package) deletes again, only paths directly in one
of the folders. Remove's in-use check in the GUI covers every plugin of the package, in any slot or chain
(`downloads::same_package`).

`packagekit.rs` is a blocking zbus client: a transaction per call,
`SetHints(["interactive=true"])` first (without it installs fail at once with "Failed to
obtain authentication" instead of polkit's password dialog), its signals followed through a
`MessageIterator` on the transaction's path (`Package`, `ErrorCode`, `PropertiesChanged`'s
`Status`/`Percentage`, `Finished`); error codes and statuses get readable texts.
`cargo run -p live-keys-packages --example plan -- <plugin id>…` shows what an install would
do, without installing; `--example install` installs (`docs/development.md`).
Picking a row calls `pick-plugin(slot, category, id)` and a card's Insert
`insert-instrument(slot, id, preset id)`; both go through `pick` in `main`, which loads an
instrument (replacing) or appends to the matching effect section, then applies the preset
(`load_plugin_preset`) — except a built-in instrument whose samples are
missing (`live_keys_builtin::missing_samples`): that offers the **sample download** instead,
a dialog over the whole window (`AppState.download-state`: 1 offered, 2 downloading, 3 failed;
`start-download`/`cancel-download`). It lists sample sets, a row each (`download-rows`,
`DownloadRow`: instrument, credit, "Used by the last session and the scenes …" — three names
at most, then "and N more" —, size; in a framed list that scrolls past three rows; while downloading the set in progress
is highlighted, those installed get a check by their size, the one that failed an alert),
then the total and folder (`download-total`, `~` for the home folder), one `ProgressIndicator` over all sets (weighted by their
download sizes) and a status line naming the set ("Piano: Downloading… 0.3 of 1.1 GB", or
"Waiting for the other downloads…" while the queue runs something else first). One set: "Download samples for Piano?",
"Not now"/"Download"; several (startup's check): "Download samples your scenes use?",
"Later"/"Download all" ("…your last session uses?" when no scene does); failed: the error, "Close"/"Try again". `SampleDownload` in `main`
keeps what waits for it (`AfterDownload`: an `Insert` of slot, plugin and preset,
`RestoreSession`, or `RecallScene`), the sets (`sample_check::Needed`: the `Samples` and what
uses it), whether it was started and which sets it queued itself. It runs on the **download
queue** (below): `start-download` queues every set not installed, in order (one a card queued
already is followed there, not queued twice; after a failure, the sets not in yet are queued
again, so Try again resumes from the one that failed, finished ones skipped). The poll
timer's `poll_download` reads the sets' items: rows and progress; a failure cancels the other
sets the dialog queued (they stop at the first failure) and shows it; once none of its sets is
in the queue any more, it hands what waited to `after_download` with whether all are in.
`cancel-download` cancels what the dialog queued (not a card's download), forgets its sets'
failures and closes it at once. An insert invokes `insert-instrument` again (if the
samples are in), which now loads it; a scene is recalled, with or without them. Every scene
load — a recall (click, number, name, step) or discarding the current scene's changes — goes
through `recall` in `main` with a `SceneLoad` (as recalled, or as saved), which first checks
the instruments that load brings (a recall's draft's, if any: `scene_missing_samples`) and
offers what's missing. The size shown is what this install downloads and its credit
(`SampleSet.size`: the piano's is the upright's alone when the grand's are in; an orchestral
family's is its set's share in proportion to the files missing). **The sidebar** (`ui/sidebar.slint`, after the design's
sidebar): a row of icon buttons — Settings, MIDI panic (`midi-panic` → `Engine::panic`)
and, at its end, fullscreen (`ToolbarSection`) —, the master transposition (`TransposeSection`: a `Stepper`,
`set-master-transpose` → `AppConfig.master_transpose`, ±`MAX_TRANSPOSE`, added to every
slot's own in its `MidiFilter` — `SlotConfig::filter(master_transpose)` — and not part of
scenes), the metronome (`MetronomeSection`: a volume `LabelledKnob`, `BeatDots` from
`AppState.metronome-beats`/`-beat` — which the poll timer sets from `Engine::metronome_beat`
— a BPM `Stepper` (`signed: false`; Enter/Escape leave its field, and it shows values set
from elsewhere, like Tap's, even while focused), play/stop under the knob, then a
time-signature button and a subdivision button (♫) opening `MenuPopup`s, and Tap), the master output (`MasterSection`, top to bottom in the order the sound goes through
it: an `FxStrip` of `AppState.master-effects`
(exported from `slot_panel.slint`, as slot `AppState.master-slot`) with its own
`PresetPopup`, the volume, the limiter — `LimiterSwitch`, the Boost knob, how much it's
taking off —, the output's meter, then a mute button and the output device `Select` (the
engine's `list_outputs`, listed again as it opens — `list-audio-outputs` —, each with its engine
as a `Badge`; `AppConfig.audio_device` is the output's id, `None` for the system default, and a
saved one not present now is listed as "(not connected)")
(Penpot: the window boards' sidebars; the board "Meters" has every style). By
`AppState.master-meter-style`: "LED rows" and "Bars" have the volume as a `SingleSlider`
(value beside the title while hovered) and the meter under the limiter row (`LedStrip`s
with a `ClipLight`, or `LevelBar`s with a `PeakBox`); "LED ring" and "Halo" make the
volume a knob carrying the output's ring and the Boost knob one with the reduction's
(`MasterKnob`)), then the MIDI inputs; the rest of its height is empty, as it
ends above the surfaces panel. The metronome's settings are `AppConfig.metronome`
(`src/metronome.rs`: `MetronomeConfig` — BPM, time signature and subdivision as indices into
`SIGNATURES`/`Subdivision::ALL`, volume 0..1, squared into the click's level — plus
`TapTempo`: the average of up to five taps, starting over after a 2 s pause; unit-tested);
whether it plays isn't saved (it starts stopped), and playing starts the output stream if no
plugin has. Every metronome edit goes through `apply_metronome` in `main`. Master volume and
mute are `AppConfig.master_volume_db`/`master_muted` (`AppConfig::master_gain`); the master
limiter is `AppConfig.limiter` (`LimiterConfig`: on/off, boost 0..`MAX_BOOST_DB` dB,
look-ahead 1–5 ms), all
given to the engine by `set_master_mix`, set from the UI by `AppLogic.set-limiter`/
`set-limiter-boost` (`AppState.limiter-enabled`/`limiter-boost-db`, `max-boost-db`,
`limiter-ceiling-db`). **Level meters** (`src/meters.rs`): `meter_timer` polls the engine
every `POLL_INTERVAL` (33 ms) and turns readings into what a meter shows — dB down to
`FLOOR_DB` (−60), peaks falling back at 20 dB/s, a peak hold line held 1.5 s, RMS, and a clip
light (a slot alone over full scale; the master's output at full scale, only possible with the
limiter off) kept for `AppConfig.appearance.clip_hold_seconds` after the last clip (2, 5 —
the default — or 10 s, or `None`: until clicked) or until `AppLogic.reset-clip(slot)`
(`master-slot` for the master). They're
`AppState.slot-meters` (one `MeterView` per slot), `master-meter`, `master-loudness` (LUFS)
and `limiter-reduction-db`; a silent meter isn't updated, so a quiet rack doesn't redraw.
Unit-tested (fall-back and hold, clip latch, the clip hold). `MeterView.max` is the highest peak since the
clip light's reset (the Bars styles' readout). They're drawn by `ui/meters.slint` (variants the
developer picked from a design page): `MeterScale` (the IEC
60268-18 scale and the zone colours: green to −12 dB, amber to −3, red above; reduction
amber), `LedRing`/`HaloRing` around a knob, `LevelBar`, `LedStrip`, `ReductionBar`,
`ClipLight`, `PeakBox`, `ScaleMarks`. A slot's header draws `AppState.slot-meter-style`: an
LED ring or a halo around the volume knob, bars with a scale and `PeakBox` in the top left
corner, a line along the bottom edge, or bars along the right edge (the header's content
moves 14 px left for them). A click on a lit clip light or a peak readout resets it.
`MockData` has meter values for the editor's preview. **Appearance**
(`AppConfig.appearance`: `color_scheme` system/dark/light, `accent` as `#rrggbb` or none,
`slot_meter` and `master_meter` styles, as `SlotMeterStyle`/`MasterMeterStyle`, and
`clip_hold_seconds`) is
put into the main window's `Theme` global (`scheme`, `custom-accent`, `accent-color`,
`on-accent-color`) by `apply_appearance` and copied to every other window's by
`share_theme` (each window has its own globals); `ThemeScheme`, placed in every window,
forces the std widgets' `Palette.color-scheme` from `Theme.scheme`, remembering the
system's to go back to. Settings → Appearance changes it (`settings.on_set_color_scheme`,
`set-accent`, `set-*-meter-style`, through one closure that saves, re-applies the theme to
every open window and sets the styles in `AppState`). The master
chain lives in the session, not in scenes or slot presets. On the Rust side it's slot
`MASTER_SLOT` too: `slot_of` finds its plugins, and `Rack::refresh_slot` hands it to
`refresh_master` (its effect rows and `AppState.master-status`, through the window handle in
`Rack::app`); `mark_slot_changed` only notes a session change
for it. **The Settings window** (`ui/settings_window.slint`: `SettingsWindow`, created once
at startup, shown by `open-settings`; Penpot boards "Settings 1–6", 5 and 6 the Appearance and Audio tabs) has five `PillTab`s:
"Sounds and plugins" (above), "Plugin folders" (the default folders greyed with a "Default"
tag, the user's own with Remove — by index, `remove-plugin-folder(int)` —, all shown
`~`-relative by `home_relative`; Add folder…, Rescan, and every discovered plugin as a
`DiscoveredPlugin` name and "Kind (format)"), "Appearance" (System/Dark/Light with
icons, the accent — the system's, eight swatches or any `#rrggbb` —, the slot and master
meter styles as cards with a preview each — `ui/meter_previews.slint`, the real meter
components at a fixed level —, and how long clip lights stay lit), "Audio" (the
limiter's look-ahead, 1–5 ms, `set-lookahead`, explained under an (i); the delay from key
to sound as one number, from `Engine::latency`, refreshed every 500 ms by `latency_timer`
while the window is visible: half a block on average + output + look-ahead; beside it the
block in frames and ms, the number Ardour shows) and "About"
(the `AboutSlint` attribution). Its texts are kept short: labels, no explanations under
them;
being a window of its own (own globals, its own `SoundsAndPlugins`), its properties are set
and callbacks handled from Rust (`refresh_plugin_folders`, `refresh_plugin_list`,
`set_scanning`). **Plugin scans** run after the window is up, so it shows at once: `Scanner`
holds the `PluginScan` and a timer that runs it in `SCAN_SLICE`s every `SCAN_TICK` (the VST3
half is on this thread) and installs it once done — at startup with the configured extra
folders, later from Rescan, which `AppState.scanning` replaces by a spinner meanwhile (the plugin
picker shows one instead of its list, and is refiltered once the scan is installed), and
quietly after an install (above). A rescan leaves the rack alone: loaded plugins keep
playing, their GUIs open (see `Engine::install_plugins`). At startup nothing is
loaded until the first scan is installed and the session restored, so until then
`AppState.starting` lays a spinner over the Live tab (over it, not instead of it, so the
window still sizes itself to the tab), and the session is neither autosaved nor saved on
exit (`started` in `main`) — that would overwrite the last session with an empty rack. One slot is **selected** (`AppConfig.selected_slot`, `AppState.selected-slot`: outlined in
the primary colour; a click on the slot where nothing else takes it, or a mapped Track −/+,
selects one — `select-slot`, which rebuilds the mapping setup), what "the selected slot"
mapping targets drive. The Live tab (`live_tab.slint`) is the scenes pane, then
one `SlotPanel` (`ui/slot_panel.slint`) per `AppState.slots` entry in a grid of
`SlotGrid.columns` (3) equal cells (`SlotState`: `instrument: EffectRow` — key -1 when empty —
`midi-effects`/`audio-effects: [EffectRow]`, the panel's `drawbars`/`cells`/`pool`, `artwork`, `muted`,
`closed-name`, status, routing; an `EffectRow` is one plugin's name/key, whether its
GUI/parameter window is open, its FX-square curve and its current preset). A slot with
nothing in it is a big + (picks an instrument); one just cleared
by ✕ also shows a card over the bottom of it, 'Closed "<name>"…' with Undo and Dismiss. Otherwise: a **header** — the photo
(`Artwork.photos[artwork]`, `slot_view::artwork` matching words in the instrument's name)
under a dark gradient, buttons for the instrument's own GUI (gear; without one — our own
instruments — it toggles the parameter window, lit while open), mute (`toggle-slot-mute`:
`SlotConfig.muted`, silencing the slot whatever its volume; part of `SlotRouting`, so
scenes recall it; ✕ unmutes) and ✕ (`clear-slot`), the instrument's name (click: a menu
to replace or remove it or open its parameter window; "+ Instrument" without one), a volume
`Knob` (dB, value shown while hovered), the slot's level meter (above), and the
instrument's preset `DropdownButton`. Then a
`TabBar` (the selected tab is per slot, in the UI only) over a scrolling area
(`Flickable` + `ScrollIndicator`; tab 1 is laid out to fit and never scrolls): tab 1 the
instrument's **panel** (`ui/panel.slint`, from
its profile, see `src/profiles.rs`) — an optional fixed section of `Drawbar`s
(`DrawbarSection`; `SlotState.drawbars: [DrawbarCell]`, level 0..=8, dragged vertically or
scrolled) and the controls, 56 px `PanelCellView`s in a `PanelControls` (`SlotState.cells:
[PanelCell]`) — one row spaced evenly under drawbars or when there are 3 or fewer, else
zigzag over two rows (the first half on top, the rest below between them, so they read in
order — and a keyboard's knobs mapped to positions 1–8 go row by row), so up to ten
fit; each: a `LabelledKnob` (position 0..1; `steps` for stepped parameters), a stepped
knob (a control with choices: snaps to them, shows the option's label), a `Toggle` (the
design's switch) or a `Lever` (2–3 options: click a part, drag sideways or up/down, scroll).
While there's room, a last empty cell (`widget` -1) shows a + that opens its menu. The tab
spaces its parts (the drawbars, the controls, the FX strip) evenly down the slot
(`LayoutAlignment.space-evenly`, the content exactly the visible height), and the drawbars
evenly across. Right-clicking a cell (`ContextMenuArea`; any click on the +) lists the pool
(`SlotState.pool: [PanelPoolRow]` — at most 16 plus the shown ones) as a checklist: shown
ones ticked, choosing one takes it off, choosing another adds it — instead of this cell's
when full (`set-panel-cell`), "More parameters…" (`ParamSearchPopup`: a search
over every parameter, filtered in Rust — `open-param-search`/`filter-param-search`/
`pick-param-search`, `AppState.param-search-rows`) and "Reset row" (`reset-panel-row`);
the choice is per plugin (`Profiles::add_control`/`remove_control`/`reset_row`), so `Rack::rebuild_panels` rebuilds
every slot with that instrument. `Rack` keeps each slot's `profiles::Panel`
(`Rack::panels`, built by `refresh_panel` when the instrument changes) and turns it into
rows with `slot_view::panel_cells`/`panel_drawbars`/`panel_pool`; edits
(`set-cell-position`/`-on`/`-index`, `set-drawbar`) go through `Control::write`
(`Rack::write_control`, which then shows the value like `set-param` does and marks presets
changed), and values are re-read (`Control::read`, `Rack::refresh_panel_of`) on every
parameter change, preset load and `idle_plugins` re-read, and for each plugin in
`Engine::take_setbfree_changes` after `drain_ui_events` — and the audio
effects as an `FxStrip`: one row of `EffectSquare`s (+ appends one), three fitting a slot,
scrolling sideways by dragging in the gaps between squares, the mouse wheel (anywhere on
it) or a thin scrollbar under it (shown when they don't fit; its thumb can be dragged);
tab 2 the
MIDI effects (another `FxGrid`), input toggles, channel `Select`, note and velocity
`RangeSlider`s, and a transpose `Stepper` (`set-slot-transpose`: `SlotConfig.transpose`,
±`MAX_TRANSPOSE` (48) semitones, into the slot's `MidiFilter`; part of `SlotRouting`, so
scenes recall it). **An effect's square** (`EffectSquare`, an `FxSlot` with the chain row):
clicking opens its own GUI (`gui-supported`), else its parameter window, and clicking while
either is open closes it (the square has the primary colour's outline while one is);
right-clicking (`ContextMenuArea`) gives Open/Close GUI, Parameters, Presets… (the
slot's `PresetPopup`), Move left/right and Remove; dragging it moves it within its chain
(`FxStrip`/`FxGrid`: the original fades, an opaque copy follows the pointer, a `DropLine`
marks the gap it lands in — before the square under its centre when moving back, after it
when moving forward — and dropping calls `move-effect`; in a strip, holding it within 24 px
of either end scrolls the row). **An effect's sliders** (the Penpot board "Effect controls 1"):
`EffectSlider`s in `slot_panel.slint`, up to four stacked along the bottom of its square
(the first on top, over the name or display), each the label inside the bar, the filled
part the value, a modulated one's range lighter with a tick where it is now, the value at
its right end while hovered or dragged (at most half the bar); dragged sideways (Shift:
finer, relative, so a click doesn't jump), scrolled (a step, or 1/50), double-click or
Ctrl+click for the default; one with steps — an on/off switch, a choice — also by a click
(on ↔ off, or the next option, wrapping), its value text "On"/the option's name; snapping to `steps` is UI-side; while learning each gets a
`LearnTarget` (kind 8). The square's menu has "Sliders ›": the pool ticked, "More
parameters…" (a `ParamSearchPopup` of the square's own) and "Reset sliders"; the pool is
one list, filled when the pointer enters a square (`FxSlot.hovered`, or a slider's hover).
`EffectRow.controls: [EffectControl]` (label, position 0..1, `default-position`, value
text, steps, learn flag, modulation like a `PanelCell`'s), filled by `Rack::effect_row`
from the effect's `EffectPanel` (`Rack::effect_panels`, by key: its panel and a model
refilled in place; built on first show, dropped by `forget`, rebuilt for every instance
by `rebuild_effect_panels`; values re-read wherever `refresh_panel_of` runs, modulation by
`MappingsUi::decorate_effect`); `set-effect-control(key, index, position)` writes through
`Control::cell_at`/`write_control`; `open-effect-controls(key)` fills
`AppState.effect-control-pool` for the square's menu, `toggle-effect-control(key, pool)`
shows or hides one (full: instead of the last), `reset-effect-controls(key)`, and
`open-effect-param-search(key)` starts "More parameters…" for it (`ParamSearch.target`:
`SearchFor::Cell` or `Effect`); `AppState.max-effect-controls` is the constant.
**Inline displays** (`src/inline_displays.rs`): the poll
timer's `Rack::render_inline_displays` renders, for every row of a section whose tab shows
(a slot's audio effects on tab 1, MIDI effects on tab 2 — `set-slot-tab` reports the
slot's tab — the master chain always), the displays that asked (`Engine::
inline_display_dirty`), at most every 33 ms each, at 78 px × the window's scale factor
(redrawn when that changes), into `AppState.inline-displays` (`InlineDisplays::pictures`,
one row per plugin with a picture, reused), which a chain row points into
(`EffectRow.display`, 1-based; 0 none): a redraw changes only the picture, and the row
only when the plugin gets a picture or loses it — rewriting the row ~30 times a second
rebuilt the square's open context menu, which emptied its "Sliders" submenu. **Clear with undo:** `clear-slot` first saves the chain as a slot
preset in `<data dir>/live-keys/undo/slot-<n>/` (`slot_view::snapshot`) and keeps it with the
routing in `Rack::closed`; `undo-clear` loads it back through
`load_slot_preset` and restores the routing; `dismiss-closed`, or anything loading into the slot
(`refresh_slot` sees plugins), forgets it. Scene recalls that clear a slot don't keep one.
Each plugin's presets (instrument from its dropdown, an effect's from its popup) open
`PresetPopup` (`ui/preset_bar.slint`, a `PopupWindow` closing itself when the browser closes
in Rust): the current preset (with a grey "changed" once a parameter moved since it was loaded or saved
— `Rack::mark_changed`, on host-side edits and on plugin-GUI edits that actually change a
value, so GUIs echoing values back don't count; LV2 plugin state changed outside its ports
isn't seen), and the browser — a search field (every word must appear in the
name; Enter loads the first match) over a list with a star per row to make it a favourite
(`AppConfig.pinned_presets`, by `PresetInfo::id`, listed first) — plus "Save…" (an inline
name field, prefilled with the current user preset's name — saving the same name
overwrites) and "Delete" (the current preset, user presets only, confirmed inline). Only
one browser is open at a time: it lives in `AppState` (`preset-browser-key`,
`preset-rows`, `preset-count`, `preset-query`) and in Rust as `Rack::browser`
(`PresetBrowser`: the plugin's presets, read when it opens, the query and the shown ones),
filtered in Rust like the plugin picker. Preset errors go to the slot's status line.
**Slot presets** (`src/slot_presets.rs`): a slot's whole chain as a folder with
`slot.json` (each plugin's id, name, state file, its plugin preset + changed flag, so its
preset bar shows them again, and its scene mappings) and one state file per plugin from
`Engine::save_state_file` (`slot_presets::write`; `replace_dir` fills a temporary folder
and swaps it in, so a failed save keeps the old one). Not browsable in the UI (the slot
tab for a library of them was dropped): scenes, the session and clear-with-undo are made
of them. `load_slot_preset` loads one into a slot: the instrument is kept if it's already
the same plugin, a section's effects are kept if their ids match in order, otherwise
replaced; then every plugin's state is restored; plugins that fail to load are skipped and
reported in the slot's status line. They don't include the MIDI routing or volume (scenes
keep those beside them).
**Scenes** (`src/scenes.rs`, `ui/scenes.slint`: `ScenesPane`, a fixed-width pane left of the
slots — a search field, then a list starting with "+ New scene", which opens the save form):
what recalling does to each slot — `SlotMode` restore, clear (`clear_slot`: remove
its plugins and reset its routing and volume to the defaults) or leave unchanged — under a
name. Saving (`save_scene`, `slots_to_save`) restores every slot with an instrument and
clears every slot without; leave unchanged is no longer offered (older scenes may still
have it). A folder
`<data dir>/live-keys/scenes/<name>/` with `scene.json` (per slot: its index, mode, and,
if it was saved as restored, a `SavedSlot`: its `config::SlotRouting` — MIDI inputs mask,
channel, note/velocity ranges, transposition, volume, mute — and its chain
subfolder) plus per saved slot a subfolder `slot-<n>/` that is a complete slot preset
(`slot_presets::write`; saved via `slot_presets::replace_dir`, the same temp-folder swap).
The form saves (the same name overwrites) or renames (`scenes::rename`, refusing a name
another scene has). The list is in the user's order — rows are
dragged (`SceneItem`'s touch area: past 4 px a press becomes a drag, with a drop line;
`move-scene`) and the order kept in `<root>/order.json` (`scenes::move_to`; new scenes go
last). Right-clicking a row (`ContextMenuArea`, on top of the touch area, which would
otherwise take the right-click) offers Load, Save (overwrite: the slots' current setups),
Rename…, Duplicate (`scenes::duplicate`: "<name> copy", "copy 2", …,
placed right after it; not its draft) and Delete…; rename and delete act on
`Rack::scene_target` (set by `begin-scene-edit`/`begin-scene-delete`; -1 would mean the
current scene). Clicking a scene recalls it (`recall_scene` → `load_scene`): restored
slots go through `load_slot_preset` (plugins already in place are kept) and get their
routing and volume back, cleared ones go through `clear_slot` (also behind each slot's ✕),
the rest are left alone. A
grey "changed" shows once a restored or cleared slot's chain, any of its plugins'
parameters, a plugin preset, its routing or its volume changes
(`Rack::mark_scene_changed`, called from `mark_slot_changed` and the routing handlers).
**Drafts:** recalling another scene while the current one is changed first saves the
rack as that scene's draft (`scenes::save_draft`, same rule and layout, in
`<data dir>/live-keys/scene-drafts/<folder>/`; if that fails nothing is recalled), so its
row keeps "changed" (`SceneRow.changed`: the current scene's flag, else
`scenes::has_draft`); recalling a scene with a draft loads the draft, as changed.
Recalling the current scene while it's changed does nothing. Hovering a changed row shows
two icon buttons (`KButton`s with a `tooltip`): save (`save-scene-changes`: the current
scene from the rack, another from its draft, `scenes::apply_draft`) and discard
(`discard-scene-changes`: drops the draft, and recalls the current scene as saved).
Saving a scene, renaming and deleting carry its draft along (dropped, moved, removed).
Scene state lives in `Rack` (`scene_store`, `scene_query`, `current_scene`, `scene_rows`)
and is pushed to `AppState` by `Rack::refresh_scenes`, which the poll timer runs whenever
`scenes_dirty` is set, since most
changes happen where there's no window handle.
**Session** (`src/session.rs`): the rack as last saved — per slot a complete slot preset
in `<data dir>/live-keys/session/slot-<n>/`, and the master chain likewise in `master/`
(`slot_presets::write`, the folder swapped in
via `replace_dir`), and `session.json` with which plugins
had their GUI or parameter window open (`session::Position`, from
`SlotChain::position_of`), and the current scene with its changed flag. Routing, volumes,
devices etc. aren't in it: the config has them. `save_session` runs on exit (always — some
plugin settings, like setBfree's atoms, change unseen — unless the last session wasn't
restored and nothing changed since) and from the autosave timer: once
`Rack::session_changed_since` (set by `session_changed`, from the change markers, slot and
plugin preset changes and scene changes) is `AUTOSAVE_DELAY` old and every slot has been
silent (`Engine::take_slot_peak` ≤ `SILENCE`) for `AUTOSAVE_QUIET` — saving lends LV2
plugins with state, which silences them, so never while playing. Once the first plugin scan is installed, `start_up` in `main` checks
everything saved for built-in instruments without their samples, on every start (an update
can add samples to an instrument; samples can be deleted by hand): `sample_check::missing`
(`src/sample_check.rs`)
reads the session, every scene and every scene's draft (only slots in Restore mode load
anything) and returns each missing set once, with whether the session uses it and the names
of the scenes that do (a scene whose draft and saved version both use it counts once). If
there are any, it offers them all in one dialog first, over the starting screen; done,
cancelled or turned down ("Later", which sets `samples_declined`), it comes back and restores.
Whoever chose Later still gets each scene's offer as it loads (`recall`). `restore_session`: each slot through `load_slot_preset`, then
the scene shown, then the plugin windows reopened (`invoke_open_plugin_gui`,
`invoke_toggle_params`). A marker file (`session.restoring`) is written for the duration:
if it's there at startup, the last restore crashed or hung, so this one is skipped (with
a note in slot 1's status line) and the marker cleared, so the next start tries again.
Closing the main window quits the app (`on_close_requested` → `quit_event_loop`), even
with parameter windows open, so the exit save always runs. `AppLogic` actions take the slot index for structural changes
(`pick-plugin`, `remove-effect(slot, section, index)`, `move-effect(slot, section, from,
to)` — `section` 0 = MIDI, 1 = audio, …) and a `PluginKey` (as `int`) for per-plugin ones
(`open-plugin-gui`, `toggle-params`, `set-param`, `save-preset`, `delete-preset`); the
preset browser's actions act on the open browser's plugin. The engine stream is started lazily by the
first load (on the audio device chosen in Settings) and restarted — closing all plugin GUIs first,
since their instance handles go stale (and keys change) — when the device selection changes
while running. Replacing/removing a plugin likewise closes its GUI and parameter window
first (`Rack::forget`). On the Rust side, `Rack` owns the slots' `VecModel`s, every open GUI
keyed by `PluginKey` as an `OpenEditor` (`Lv2(PluginUiHandle)` — its own thread — or
`Vst3(Vst3Editor)`/`Clap(ClapEditor)` — main thread), every open parameter window (`ParamWindow`: the window and
its rows model), and the preset last loaded/saved per plugin (`current_presets`, with its
changed flag); the poll timer calls
`Rack::poll_uis`, which pumps open VST3 editors and CLAP GUIs (`idle`) and forgets any GUI or parameter
window that has closed (a window closed by its title bar is only hidden, so it's noticed by
`is_visible`). Each slot's effect models are created once and refilled in place, changing only rows
that differ (`sync_model`), so refreshing a slot doesn't rebuild its rows (and lose a
half-typed preset name). The parameter editor is a separate
top-level window per plugin (`ParamsWindow` in `ui/params_window.slint`, exported from
`app.slint` so Rust can create it; `Rack::open_params`) — except for `builtin:epiano`, which
gets **its own window** instead (`EpianoWindow` in `ui/epiano_window.slint`, `src/epiano.rs`;
`ParamWindow.window` is a `ParamWindowKind`): the Penpot board "Electric piano 1: its own
window" — a header (preset `Select`, the Model dropdown: Tine or Reed, the `model` control),
the Hammer, Tine, Pickup and Amp sections (each a display over its knobs, `ParamKnob`s on the same
`ParamRow` model in the core's control order, so `show_param_value`/`refresh_param_rows`
keep it current; Hammer: Touch, Bell, Hammer, and Lift and Noises below; Tine: Decay, Release, Sustain and Age below;
Pickup: Bark, Voicing, Register; with Model = Reed (`EpianoDrawing.reed`) the subtitle, the
second card's title ("REED", no Sustain), the Hammer, Reed and Pickup tooltips and the pickup's
labels follow it, and every display draws the reed — its modes, felt hammer, decay, the
comb's capacitance curve in its own span (`display::pickup_span`) with the rest on the key's
side of the slot (`display::rest`), the folded-back output; the 200A tremolo's curve is one
settled cycle of its light cell (`effects::ldr_cycle`); the Amp card has the amp type and cabinet `Select`s under its
displays, then Drive, Width and a Bright `Toggle`, then Bass, Mid, Treble), then
along the bottom the tremolo (its gains over a second, a type `Select`, Depth, Rate), the
compressor (its static curve with a dot where the detector's level is on it now, a
gain-reduction bar falling from the top, Amount, Attack) and
the sweep (the voicing LFO: two seconds of it, the voicing now as a dot); each section's explanation is the tooltip of an (i) by its
title. Rust draws the displays (`EpianoDrawing`: SVG path commands in each display's pixels,
from `live_keys_epiano::display`, redrawn by `EpianoView::tick` when a value changes) and
their live parts (`EpianoLive`, every poll, from the instrument's `Monitor` —
`Engine::monitor`: the last strike's excitation and envelope with a playhead, the tine's swing
on the pickup curve, its rest point and swing band moving with the voicing LFO, the
preamp's level, the tremolo's gains and curves at its depth now — wheel included; the Depth knob shows the wheel's
reach and where it has it with the knob's modulation ring — and a cursor that
sweeps the tremolo display's whole second in step with its curves, counting phase wraps
in `EpianoView` and starting over at the left past the second), through
`Rack::tick_instrument_windows` on the poll timer, which also points its preset dropdown at
the current preset; picking one is `AppLogic.load-plugin-preset(key, index)`
(`load_plugin_preset`). The envelope's Decay (up/down) and Release (sideways) handles and
the tone's Bass/Mid/Treble handles (up/down, 3 px per dB; the tone curve is the tone stack
with Bright, the cabinet's response drawn faint beside it) are dragged by a `TouchArea` over
their display, relative to where the drag began. Every Slint window has its own
instance of each global, so it can't call `AppLogic` itself: its `set-param` is forwarded by
Rust (`with_logic`) to the main window's `AppLogic`. Loading a preset rebuilds every row of
an open window from `Engine::param_value`. It lists one `ParamControl`
(`ParamRow`) per parameter, grouped by `ParamInfo::group` (groups in order of first
appearance, `param_rows`; the group's name as a heading on its first row), by kind: a `Switch` (toggle), a `ComboBox` beside the name (choice), a slider with
`step` (stepped/note), a 0..1 slider mapped exponentially (logarithmic), or a plain slider —
each with the value text (`param_text`) beside the name. **Slint gotcha:** a widget that sets its
own property on interaction (`Slider.value`, `Switch.checked`, `ComboBox.current-index`,
`Button.checked` when `checkable`) replaces that property's binding for good, so later model
updates stop reaching it. Controls that must follow changes from elsewhere (the plugin's own
GUI, a window closing) re-assign it from a `changed source =>` handler on a bound helper
property, or use a property the widget never writes (`Button.primary` for the GUI/Params
toggles). Snapping is host-side: `set-param`
snaps via `ParamInfo::snap` and skips values equal to the last one sent, so a stepped slider
only sends when it crosses a step. Sending a value calls `Engine::set_param`, while edits from a plugin's own GUI arrive over the
`GuiEdit` channel (`Param`, or `Atom` for an LV2 plugin's atom input → `Engine::send_ui_atom`)
and go through `Engine::send_param_change`; the engine records the value either way, and
`Rack::show_param_value` updates an open window's row, so a window shows current values, not
defaults. An open LV2 GUI is told host-side changes (`Rack::notify_ui`; every value on opening
and after a preset load, in `refresh_param_rows`), and the poll timer forwards
`Engine::drain_ui_events` to open LV2 GUIs (dropping events of plugins without one), and
`Engine::drain_control_outputs` as `PortMessage::Control` (meters; a GUI opening is sent
`Engine::control_outputs` first).
Meant as the base for
future macro knobs/MIDI-bound parameters. Each slot also has channel (`Select`, index 0 =
omni), note-range and velocity-range (each one two-handle `RangeSlider` — a custom component
in `ui/range_slider.slint`, since std-widgets has none; note names shown using C4 = 60) and a
volume knob in dB (`MIN_VOLUME_DB` = -60 means muted,
up to +6; converted to linear gain in `config::SlotConfig::gain`). These live in
`AppConfig.slots` (`SlotConfig`) as the GUI's source of truth and are pushed to the engine on
startup and on every edit; `Rack::refresh_slot` only touches a row's plugin/GUI fields,
`Rack::set_routing` its filter/volume fields. Since a recalled scene changes them from Rust,
the channel `Select`, both `RangeSlider`s, the volume `Knob` and the panel's knobs follow
their values through `changed source =>` helpers (dragging replaces their bindings); the
panel's `Toggle`, `Lever` and `Drawbar` never set their own value, only report the new one. Edits that fire continuously (knob drags)
mark the config dirty and the poll timer saves it, rather than writing the file per step.
