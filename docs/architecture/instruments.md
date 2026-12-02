# Our own instruments: `crates/instruments/*` and `crates/builtin`

Detailed reference; CLAUDE.md has the summary. Keep this in step with the code, like CLAUDE.md.

## crates/instruments/sfz (live-keys-sfz)

Our own SFZ sampler engine, the sound core
for our sampled (and partly modelled) instruments; see `docs/design/own-plugins.md`. No host
code and no dependency on the other crates: a front-end (the built-in `PluginFormat`, a
standalone plugin) wraps it. `parse.rs` preprocesses (`#define`s applied in order — Salamander
redefines `$VEL` between includes —, `#include` relative to the root file, also mid-line;
comments) and tokenizes into `Section`s (a value runs to the next opcode, header or line end,
so paths can have spaces). `region.rs`: `Region` with typed fields, built by applying the
`<global>`, `<master>`, `<group>` and `<region>` opcodes in order (`Region::apply`; unknown
opcodes are collected and logged once, not fatal); `*_onccN`/`*_ccN`/`*ccN`/`*_curveccN`
become `CcMod`s (`Target`: amplitude multiplies, the rest add; pitch/volume/pan/width/position
follow the controller live, the rest are read at note-on). `curve.rs`: built-in curves 0–6
and `<curve>`s. `sample.rs`: a `Decoder` (FLAC via claxon, WAV via hound; block by block,
`f32`, at most 2 channels) and `Sample`: interleaved with zero padding around it for 4-point
interpolation, held whole or only its **head**. **Streaming** (`stream.rs`, `Preload`): by
default each sample keeps its first `DEFAULT_HEAD_FRAMES` (8192) frames — plus the furthest
`offset` a region can start it at — in memory (Salamander: 58 MB instead of 2.6 GB). A voice
starting on a sample counts itself as a user of its `Slot` and, if the full data isn't
loaded, queues a request (one `rtrb` ring per synth, `StreamClient`); a dispatcher thread
hands it to one of 4 loader threads, which decode the whole file into a `StreamData` buffer
and publish it as they go (`available`, release/acquire), so voices read past the head as
soon as frames exist (`Sample::window`). Not there yet = an underrun: silence, counted
(`Instrument::underruns`). Data with no users for 5 s is freed by the dispatcher (swap the
pointer to null, re-check users, put it back if one appeared — SeqCst, so a voice holding it
is always seen); the audio thread never allocates, frees or waits. `Preload::Whole` loads
everything (offline rendering). Dropping the `Instrument` joins its threads: not on the
audio thread. `instrument.rs`: `Instrument::load`/`load_with`/`from_sfz_with` (samples
loaded once each, on all cores; regions whose sample fails are dropped with a warning;
`load_with_base` for an SFZ kept apart from its samples), per-key indexes of
attack and release regions, controller-triggered regions, keyswitch range, initial CCs (MIDI
defaults, then `set_cc`/`set_hdcc`). `synth.rs`: `Synth` — real-time safe (fixed voice
pool, no allocation): `midi`/`note_on`/`note_off`/`control_change`/`set_cc`/`pitch_bend`,
`render(left, right)` (overwrites). Conditions: key, velocity, channel, `locc`/`hicc`,
`lorand`/`hirand`, round robin, keyswitches (`sw_last`); `trigger`
attack/release/release_key/first/legato;
`on_loccN` regions fire when the controller *enters* the range (pedal noises; played at full
velocity). **Sustain pedal:** a key let go while it's down keeps sounding, and its release
(and its release-trigger regions, with `rt_decay` over the time held) come when the pedal
lifts — except `trigger=release_key` regions (key-up noises) and `sustain_sw=off` ones, which
play at key-up regardless. `off_by`, `polyphony` (per group) and `note_polyphony` (per key and group) fade the
oldest voices (`off_mode`/`off_time`); a full pool steals the oldest fading, then released,
then sounding voice. Gains: velocity curve with `amp_veltrack` (sfizz's formula), velocity
crossfades, `amp_keytrack`, then a 2×2 width/pan matrix ramped per block. **Modulation**
(from `live-keys-dsp`): one filter per voice when `cutoff` is given (`fil_type`, `resonance`,
`fil_gain`, key/velocity tracking), the filter and pitch envelopes (`fileg_*`/`pitcheg_*`,
depth in cents; sustain defaults to 0 as in SFZ) and SFZ v1's three LFOs (`amplfo_*` in dB,
`fillfo_*`/`pitchlfo_*` in cents; sine, per voice; `freq`, `delay`, `fade`), with CC targets
for cutoff, resonance, the envelopes' depths and the LFOs' depths and rates. `render_voice`
works in `CONTROL_BLOCK`s (32 frames): pitch, cutoff and the amplitude LFO (ramped) are set
per block from `Live` (what follows the controllers, read once per `render`), then per
frame source (`next_frame`) → filter → amplitude envelope × LFO → matrix. Generators
(`sample=*sine`, `*saw`, `*noise`…) are the hook for modelled layers. Not yet: SFZ v2's
numbered `lfoN_*`/`egN_*`, a second filter, effects, loop points from the file.


## crates/instruments/common (live-keys-instrument)

What every instrument core shares, whatever makes its sound. `Control` (symbol, name, range,
default, unit, choices, `group` — a parameter list's heading; `Control::new`/`choice`/
`in_group` are `const`), the state format (`write_state`/`read_state`: `symbol = value` lines,
`#` comments, unknown symbols ignored, missing ones at their defaults; unit-tested), and the
`Engine` trait a front-end drives a running core through — `midi`, `render(left, right)`,
`set_control(index, value)`, all real-time safe. What a control drives is the core's own
business.


## crates/instruments/sfz controls

`controls.rs`: `ControlTarget` — what an SFZ instrument's control drives: `Cc(n)` (the control's
range scaled linearly onto 0..1) or `Keyswitch(keys)` (one per choice); `apply(control, synth,
value)` is real-time safe. `SfzEngine` is a `Synth` as an `Engine`, given the controls and a
target per control. `Synth::set_keyswitch` selects a keyswitch directly; `fil_gain` is a CC
target too. A bell or shelf at 0 dB is skipped (`Filter::is_identity`).


## crates/instruments/dsp (live-keys-dsp)

DSP building blocks for our instruments,
shared by the SFZ engine and any synth later; no dependencies, nothing SFZ-specific, all
`Copy` and real-time safe. `filter.rs`: `Filter` — Simper's trapezoidal SVF (stable under
modulation) with every mode as a mix of its outputs (low/high/band-pass, notch, all-pass,
bell, shelves), one-pole low/high-pass, and 4-/6-pole cascades (Butterworth Qs, resonance on
the last stage); `set(cutoff, resonance_db, gain_db, rate)` each control block, `process(channel,
x)` per sample, two channels of state. `lfo.rs`: `Lfo` (sine, triangle, saws, square,
sample-and-hold; delay, fade-in, start phase; `advance(n)` at control rate). `envelope.rs`:
`Dahdsr` settings and `Envelope` (linear attack, exponential decay/release to −60 dB in the
given time, done at −80 dB; `tick` per sample, `advance(n)` for modulation). `convert.rs`: dB,
cents, note ↔ Hz. Unit-tested (filter responses measured on sines, LFO timing, envelope).


## crates/instruments/piano (live-keys-piano)

The Salamander piano, host-agnostic: its
own SFZ (`salamander.sfz`, compiled in as `SFZ`; Salamander's file with the key-release noises
on `release_key`, plus controllers 23–25 for brightness — a ±12 dB high shelf at 1.5 kHz —,
tune and width, neutral by default), `CONTROLS` (nine `live_keys_instrument::Control`s, in two
groups) and `TARGETS` (what each drives, same order: an SFZ controller of that file or the
natural/retuned keyswitch; the controls' defaults equal the SFZ's `set_hdcc`s, unit-tested), `PRESETS` (shipped: name + the controls that differ from their
defaults), `default_sample_dir()` (`<data dir>/live-keys/samples/salamander/`) and
`load(sample_dir)` (an error saying the samples aren't installed if they aren't).
`samples.rs` installs them: GitHub's tarball of sfzinstruments/SalamanderGrandPiano at a
pinned `COMMIT` (ureq; TLS with the system's certificates through rustls-platform-verifier
and ring, not webpki-roots), unpacked (flate2 + tar) into `<dir>.download/`, each file
checked against `salamander.sha256` (`sha256sum` output for that commit, compiled in — the
tarball's own bytes aren't guaranteed stable, its files are; only listed files are
written), then swapped in for `<dir>`. `is_installed` = every listed file present (a manual
`git clone` counts); `Progress` (files, bytes, cancel) is shared with the caller. Blocking:
run it on a thread. `cargo run -p live-keys-piano --example install_samples --release --
[folder]` does it from the command line.


## crates/builtin (live-keys-builtin)

Our instruments as plugins of the built-in format
(`PluginFormat::Builtin`), the only crate that knows both an instrument core and live-keys'
plugin API. `DEFINITIONS` lists the cores (id, name, controls, presets, and a `Core` — what
makes the sound: `Core::Sfz` with its control targets, voices, loader and sample set);
`BuiltinHost` lists them (`builtin:` + id), instantiates a `BuiltinPlugin` (a `HostedPlugin`
around a `Box<dyn Engine>`: renders between MIDI events' frame offsets; `set_param` =
`Engine::set_control`; an SFZ core is an `SfzEngine`, its instrument loaded once and shared
— a `Weak` per core — while any instance holds it), and handles presets: shipped ones (`shipped\t<name>` ids) and user ones as files in
the core's state format (`<data dir>/live-keys/presets/<core id>/<name>.lkpreset`, `file\t<path>`
ids); state files (`.lkstate`, for slot presets and the session) are the same format.
`missing_samples(plugin id)` is a core's sample set (`SampleSet` in its definition) if it
isn't installed: a `MissingSamples` (names, credit, sizes, folder, file count) whose
`install(&DownloadProgress)` downloads it.
Parameters are the controls: id = index, symbol = the control's symbol, values in its range
(a choice: 0, 1, …), `group` = the control's group.
