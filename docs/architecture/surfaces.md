# Control surfaces: `crates/surfaces`

Detailed reference; CLAUDE.md has the summary. Keep this in step with the code, like CLAUDE.md.

## crates/surfaces (live-keys-surfaces)

Control surfaces: MIDI controllers as banks
of faders, knobs, pads and buttons, each control knowing its message (CC, note, pitch bend,
channel pressure), channel and port; see `docs/design/midi-learn.md`. JSON (format in the
crate's doc comment), shipped ones compiled in (`SHIPPED`: Nektar Impact LX88+ and Akai
LPD8, both checked on the developer's hardware — the LX88+'s whole DAW protocol is in
`docs/design/nektar-impact.md`; the original LPD8 lights pad n on note n, channel 1, and
turns a pad off itself when let go) and the user's in `<data dir>/live-keys/surfaces/`
replacing a shipped one by `id` (`Library::load`). `Surface::from_spec` places every
control (`ControlKind::cell_size`, or a bank's `cell-width`/`cell-height`; `Numbering`
top/bottom-first) and indexes them by `(port, channel, message)`. Beyond plain banks
(generic, so other controllers can use them):
- **Ports**: `ports` patterns tell a device's MIDI ports apart; `Surface::port_of(port
  name)` is the device they make together (the name minus the pattern) and the port's
  number, `Library::device_of` the same for any port (a port alone is port 1 of itself).
  `claim-ports`: ports whose every event is the surface's; `output-port`: where feedback
  goes.
- **Pages** (`PageSpec`: id, name, `button`, `variants`): banks with a `page` are drawn one
  page at a time and are controls of their own, labelled "<page> <label>" (so each page has
  its own mappings). The page follows the hardware (its button pressed, or a message only
  its controls send). **Variants** are a page's alternative messages (a keyboard's presets,
  which it doesn't announce): a bank's `variants` give the other variants' controls (and
  channel, `toggle`); which one is read is the user's `Options::variants`.
  `Surface::with_options(Options)` re-reads the spec with the variants chosen, or with
  `one_port` (everything as port 1: a device whose driver is off doesn't spread its
  messages). Duplicate messages are allowed across pages and within a variant (the
  hardware does that); `read` prefers the page shown.
- **Shift**: one control with `"shift": true`; a control with `"shifted": "<label>"` gets a
  twin (`Control::twin`/`twin_of`, appended after every other control, no message of its
  own) that its messages are while shift is held. `Surface::visible(control, page, shift)`
  says what the panel draws.
- Button banks with `"toggle": true` send a CC the hardware latches: every message is a
  press.
- **`Reader`**: the state a surface's events need beyond themselves (the page shown,
  shift held, controls pressed while shifted — their release is the twin's); `read(surface,
  port, event)` gives a `Read` (the control and `Reading` — a position, a press with
  velocity, a release —, a pad's channel pressure, whether the page changed). The mapping
  thread and the panel each keep one per device.
- **Drivers** (`driver.rs`): a surface's `driver` names code for what plain messages
  can't do; `driver::Driver` (pure, unit-tested) turns connect/disconnect, which controls
  are mapped, pick-up hints ("move it up/down") and a control's feedback into messages for
  the output port; `driver::open(id)`, `DRIVERS` (id and what the panel's switch says).
  `Driver::palette(surface, control)` is a control's light colours (`Palette`: its
  `ColourPair`s — code, unlit and lit `Colour` — and the default for a mapped control;
  `driver::palette(id, ..)` without a running driver), chosen per mapping; `mapped` gets
  each control's chosen pair.
  `NektarLxPlus`: DAW mode (USB port mode 2) and the pads as the host's (SAL) on connect,
  everything back on disconnect, pad colours (the 16 pairs of Logic's `PAD_COLOR`; mapped
  by default orange, green when lit; unmapped dark; only changed pads sent), the
  display's UP/dn, the Page button's two LEDs; Nektar's SysEx checksum (`checksum`).
- `defaults`: mappings to install the first time a surface is shown (the GUI's
  `GlobalMapping` JSON with `control` a label; the LX88+ ships Mixer → slot volumes and
  mutes, Inst → the selected slot's panel and drawbars, Track/Patch, Play, Rewind/Forward →
  previous/next scene).
Controls with `"feedback": true` (bank or control) can show a value sent back — that's
all a surface says about lights; what one shows is per mapping —, and
`Surface::feedback(control, Shown, lit)` is the message showing a position or lit state
on one (lit: a note-on with that velocity, a CC with that value; unlit: 0). The file format is public (`SurfaceSpec`/`BankSpec`/`ControlSpec`/
`PageSpec`/`VariantSpec`, serde both ways; each `Surface` keeps its `spec`, its `options`
and whether it's the user's); `Library::save` writes a spec as the user's `<id>.json`
(replacing any file with that id), `Library::delete` removes it. Labels must be unique
within a surface. Unit-tested.
