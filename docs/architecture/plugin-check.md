# Plugin check: `crates/plugin-check`

Detailed reference; CLAUDE.md has the summary. Keep this in step with the code, like CLAUDE.md.

## crates/plugin-check (live-keys-plugin-check, binary plugin-check)

An end-to-end
check against real installed plugins, not part of the app (see Common commands). `cases.rs`
is the table of plugin classes and their quirks (`Case`: plugin id, role — instrument, or an
effect around `mda EPiano` — whether a note should sound, a `ParamCheck` by exact name with an
optional dB drop it must cause, what resizing should do — `Resize::Follows`/`Fixed`/
`NotByHost`/`NoGui` — whether atoms should cross both ways, whether its GUI shows meters, a
warm-up). A meters case holds a note with the GUI open: an LV2 GUI must be sent control
output values on more than one port, and every GUI's window must change from silence
(`METERS_MIN_PIXELS`; LSP's LV2, VST3 and CLAP compressors). `main.rs` runs each
case as `plugin-check --case <name>` in a child (the child prints `STEP\t<step>\t<PASS|FAIL|
SKIP>\t<detail>` lines; a crash, hang — `CASE_TIMEOUT` — or nonzero exit fails the case, and
the child's stderr is shown). Sound is measured with `Engine::take_slot_peak`, GUI windows
are looked at and resized from outside through X11 (`x11.rs`: size, first child = the
plugin's widget, distinct colours in a pixel sample — at most 2 means a blank window). The
GUI side is pumped like the app's poll timer (edits forwarded, `drain_ui_events` to the GUI,
`idle_plugins` for CLAP). A CLAP case's parameter check also asks the plugin for the value.
