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
oldest voices (`off_mode`/`off_time`) — `note_selfmask` (default on) spares voices louder than the
new note, so a softer re-strike plays alongside a louder one, as on a piano; a full pool steals the oldest fading, then released,
then sounding voice. Gains: velocity curve with `amp_veltrack` (sfizz's formula), velocity
crossfades, controller crossfades (`xfin_loccN`/`xfin_hiccN`, `xfout_*`, `xf_cccurve`; followed
live, like `amplitude_onccN`), `amp_keytrack`, then a 2×2 width/pan matrix ramped per block. **Modulation**
(from `live-keys-dsp`): one filter per voice when `cutoff` is given (`fil_type`, `resonance`,
`fil_gain`, key/velocity tracking), the filter and pitch envelopes (`fileg_*`/`pitcheg_*`,
depth in cents; sustain defaults to 0 as in SFZ) and SFZ v1's three LFOs (`amplfo_*` in dB,
`fillfo_*`/`pitchlfo_*` in cents; sine, per voice; `freq`, `delay`, `fade`), with CC targets
for cutoff, resonance, the envelopes' depths and the LFOs' depths and rates. `render_voice`
works in `CONTROL_BLOCK`s (32 frames): pitch, cutoff and the amplitude LFO (ramped) are set
per block from `Live` (what follows the controllers, read once per `render`), then per
frame source (`next_frame`) → filter → amplitude envelope × LFO → matrix. **Loops**:
`loop_mode` (`loop_continuous`, `loop_sustain`: looping while the key is held, then on to the
sample's end) between `loop_start` and `loop_end`, and `loop_crossfade` (ARIA's, seconds): over
that long before `loop_end` the audio fades into what precedes `loop_start` (equal-power,
sine/cosine — a square-root fade's steep start left a step), so the jump back lands on audio
already playing; at most `loop_start` and the loop's length. Generators
(`sample=*sine`, `*saw`, `*noise`…) are the hook for modelled layers. Not yet: SFZ v2's
numbered `lfoN_*`/`egN_*`, a second filter, effects, loop points from the file.


## crates/instruments/common (live-keys-instrument)

What every instrument core shares, whatever makes its sound. `Control` (symbol, name, range,
default, unit, choices, `group` — a parameter list's heading; `Control::new`/`choice`/
`in_group` are `const`), the state format (`write_state`/`read_state`: `symbol = value` lines,
`#` comments, unknown symbols ignored, missing ones at their defaults; unit-tested), and the
`Engine` trait a front-end drives a running core through — `midi`, `render(left, right)`,
`set_control(index, value)`, all real-time safe — and optionally `monitor()`: a `Monitor`
(`MONITOR_VALUES` (16) atomic floats the core writes as it renders and a GUI reads from any thread;
what each index means is the core's own), taken before the core starts running. What a control
drives is the core's own business. `DownloadProgress` (files, bytes, cancel; atomics) is shared
by the cores' sample installers and whoever watches one.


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


## crates/instruments/epiano (live-keys-epiano)

The modelled electric piano (design: `docs/design/own-plugins.md` §2): a Rhodes-style tine piano
or a Wurlitzer 200A-style reed piano (**Model**, `MODELS`: Tine, Reed — *the reed* below),
nothing sampled. `EPiano::new(rate)` is an `Engine`; `CONTROLS` (28, in groups Hammer, Tine,
Pickup, Amp, Tremolo, Compressor, Sweep, Instrument) and `PRESETS` as the piano's, named by model (Tine …, Reed …;
the Reed ones set Model, the Tine ones leave it), one per distinct sound. The controls are shared: each means the same part of
either model, keeping its value when the model changes. **One voice per key** (128, pre-allocated; `voice.rs`): a
key struck again re-strikes its moving tine, as on the instrument, so there is no stealing. A
re-strike's push on the fundamental pair and the sideways swing is turned to the tine's phase
and scaled so the swings add as power (`Mode::align`; pushed at whatever phase, a soft
re-strike could cancel a loud bass tine by 15 dB), and its level (Lift, velocity's plain-level
share) is blended with the ringing one's by power: a softer re-strike never cuts a louder note.
A voice is four **modes** — complex one-pole resonators `z ← p·z + g·force` (displacement = the
imaginary parts' sum; changing `|p|` when the damper falls changes the decay without a click):
the fundamental as a tine/tonebar pair a fraction of a cent apart (beat, two-stage decay: the
tine's own stage at 0.75× the fundamental's T60, the tonebar's at 1.9× — it lengthens the
sustain, ISMA 2014 — its share 0–0.5 set by **Sustain**, 0.25 by default: plucky to blooming) and a
clamped bar's inharmonic bell modes (6.267, 17.547 × f0), modes above 0.45 × the rate left out.
A struck mode's displacement goes as 1/ω; tine modes decay as T60 ∝ ratio^−0.9, the
fundamental's T60 running from 22 s (E1) to 2.5 s (E7) × Decay (shorter, the bass's
harmonics — fading as a power of the swing — were gone within a second). The **hammer** is two Gaussian
force pulses (spectrum `exp(−0.79·(fT)²)`, no nulls): the contact (`contact_time`: the tip
pushes the tine about half a swing — ~7.6 ms at C2, ~1.9 ms at middle C; 6.4 ms measured on
average by Münster & Pfeifle, ISMA 2014), driving the fundamental pair with its gain
normalised so the swing doesn't depend on it, only the onset does; and the impact
(`impact_time`: ~0.7 ms at middle C, longer in the bass, shorter the harder the strike,
÷ Hammer hardness) driving the bell modes, so the bell grows smoothly with velocity. The bell —
the tonebar's glockenspiel transient — is weighted by register (`key_bell`: greatest at middle C, × `BELL_WEIGHT` (0.7: its pickup sidebands
grow with the swing);
below it ×(f0/262)^(1+r), at least 0.15 (0.1 at r = +1) — in the bass it knocked like a
xylophone; above it ×(262/f0)^(0.7·(1−max(r,0))), at least 0.2 — rising with pitch, as Pfeifle &
Münster (DAGA 2017) suggest, it measured 5–10 dB over MDA ePiano's and a sampled Rhodes' inharmonic
attack from E4 up and sounded metallic) and is a short ping (`bell_time`: ~0.15 s at middle C,
shorter in the bass, fixed: the literature has the transient over in 10–14 ms, the references'
falls 15–20 dB in 50 ms, and rung longer or louder its inharmonic partials and their pickup
sidebands sounded metallic and out of tune). The **pickup** is `Φ(y) = 1/(1 + y²)` of the tip's offset from
its axis (Voicing + the key's own) plus the displacement, output `dΦ/dt`; in full
`Φ(y, x, z) = 1/(z² + y² + (x/2.5)²)` (`flux_2d`): the tine also swings a little along the
pickup's ridge (`x`, a fifth mode: the fundamental's sideways polarisation, 0.12–0.52 of it and a
cent or so apart, more with Age — Pfeifle, DAFx 2017, tracked both), so the tone drifts slowly
as the two go in and out of phase; and its tip swings on an arc, the gap `z = 1 + 0.02·d²`
(`1/2L` for a tine L widths long) widening twice a cycle — a little more even harmonic on big
swings. Normalised by
`2π·f0·swing·Φ'max` so pitch and swing don't change the level. The full-velocity swing is `SWING` (1.5) ×
(0.05 + Bark) × `key_swing` (`(262/f0)^(0.4·(1+r))`, 0.4–2.2 widening to 0.25–3.0 at r = +1): Rhodes' pickup patent (US 4,040,321) gives ~1/8″ an
octave below middle C and ~1/64″ two above, and the service manual sets bass pickups further
off, so in pickup widths low tines swing furthest — the bass growls when played hard, the
treble stays clean. `r` is **Register** (−1..=1): 0 as described, +1 doubles the contrast
between bass and treble, −1 makes every key swing like middle C and halves the bell's tilt below middle C (its full weight on
the bass keys is the knock); going up it also flattens the bell's fall above middle C. Centred gives the octave, off-centre the fundamental, large swings the bark.
The **sweep** (Sweep depth/rate, its own group — no real Rhodes does it): a sine LFO (once per block, the voices ramping to it) moves the pickup's offset
by up to ±0.4 widths, so the tone sweeps between octave and fundamental. Velocity scales
the swing over Dynamics' range in dB — all of it from C6 up, less below
(`swing_share`: ×(f0/1047)^0.5, at least 0.3), 0.6 of the rest going to plain level: the
pickup's harmonics grow as a power of the swing, so with the whole range a soft bass note
was a near-sine, inaudible at 40–80 Hz, and a middle C at v80 lacked its octave and third
(measured with `live-keys-instrument-compare`; `SWING` was 1 then, which left chords without
the references' 1–4 kHz); **Lift** scales a note's level the other way (a
fraction of the same range, pivoting at velocity 100, so the hardest notes come down a
little and keep the headroom): soft notes louder with their tone — their swing — unchanged. **Age** gives each key a fixed detune, decay, voicing and
sideways swing (`key_character`, a hash of the key). The **damper** (`voice.rs`) is continuous: how hard its felt rests on the tine (0..=1), the
decay blended geometrically between free ringing and Release by it, seated over a few
milliseconds. The **sustain pedal** (CC 64) is read as a position: past 3/4 the dampers of keys
that are up are lifted, below 1/4 they rest, in between they brush the tines (half-pedal, a
tail between the two; an on/off pedal is unchanged). **Release velocity** (note-off velocity; 0
and 64 mean none sent): a fast key-up seats the damper in 4 ms and shortens Release to 0.66×,
a slow one takes 40 ms and 1.5×. **Noises** (`noises.rs`, Hammer group; band-passed noise
bursts from a fixed pool of 24): the keybed's thud and the hammer's tick on a strike (as
velocity²), the key's return (more for a fast release), the pedal rod's thump going down and
up — acoustic, so added after the tremolo — and a damper landing on a ringing tine, a short
rattle in the tine's register as loud as it still rings (`Voice::ringing`), mixed with the tines
before the amp since the pickup hears it; letting the pedal up rattles every ringing tine's.
CC 120/121/123, pitch bend ±2 (the only pitch control: no Tune), the mod wheel (CC 1) adding to the tremolo's depth (up to
full; CC 121 resets it). The **signal path** (`lib.rs`): voices panned by key (Stereo width, 20 % by default: a Rhodes is mono up to the Suitcase's
vibrato)
at **2×** the rate → the preamp → `oversample.rs`'s halfband decimator (63-tap Kaiser FIR,
80 dB from 0.29 × the oversampled rate, unit-tested) → 20 Hz high-pass (AC coupling) → the
tone stack and cabinet → the tremolo. The voices' mix passes the **compressor** first
(`effects.rs`, at the oversampled rate, as a pedal before the amp would be): stereo-linked,
feed-forward, a 6 dB soft knee, a 150 ms release; Compression lowers the threshold (to
−24 dB) and raises the ratio (to 6:1) together, and make-up gain gives back half what a
mezzo-forte note loses (more, and the strikes a slow Compressor attack lets through
overshoot by as much); `compressor_gain_db` is its static curve for a window. The
**tremolo** (`tremolo_gains`, `TREMOLO_TYPES`): Peterson (the early Suitcase's optical cell —
each side's gain through a power-law photoresistor curve, so both dip together where they
cross), Janus (the late one: a harder, `tanh`-shaped swing and about 1.5 dB quieter at full
depth, as players note), Mono (both sides at once), 200A (the Wurlitzer's: an LED lit on the twin-T oscillator's
positive half, a light-dependent resistor across the preamp's feedback following it — 3 ms to
brighten, 50 ms to fade (`Ldr`, stateful, so `tremolo_gains` gives only its LED's drive and
`ldr_cycle` a settled cycle for a window) — mono, ~8 dB at full depth, choppy). **The amp** (`amp.rs`; controls
Amp, Cabinet, Drive, Bright, Bass, Mid, Treble): each type (`AMP_TYPES`: Suitcase, Valve amp,
Clean amp, DI, Dyno — the Dyno-My-Piano's clean, stiff preamp with a +5 dB presence bell at
3.2 kHz —, 200A — the Wurlitzer's two-transistor preamp, soft and evenly biased, into its lid's
speakers) voices the preamp — a soft (`tanh`) or stiff (flat, then a knee) curve, its
bias (asymmetry; it grows with the gain only up to 1.5× so high drive can't push the input
into the flat top), Drive's gain, sag (the valve amp: an envelope of the curve's input past
its linear part lowers the gain) — and the tone stack (shelf and bell corners, the valve
amp's −5 dB mid scoop); every curve is normalised so a loud note keeps its level. Bright is a
3 kHz +6 dB shelf, less as Drive rises. The cabinet (`CABINETS`: Auto — the amp type's own —,
4×12, 2×12, 1×12, None, Ovals — the 200A's two 4×8″ ovals in an open lid: 90 Hz, a +2.5 dB
bell at 1.8 kHz, 7.5 kHz) is a high-pass with a resonance, presence bells and a 24 dB/oct
low-pass. `tone_db`/`cabinet_db` give their responses (analog prototypes) for a window.
**The reed** (`Model::Reed`; per-key choices in `lib.rs`'s `modes`, `hammer_times`,
`bell_weight`, `bell_decay`, `key_decay`, `full_swing`, `side`, `rest`, which the window's
`display` uses too): the same voices, damper, pedal, Lift, Noises and effects. Its modes
(`reed_modes`): the fundamental (no tonebar: Sustain does nothing) and two short overtones at
×6.27–7.5 and ×17.5–22, higher in the bass where the tuning solder is heavier (`REED_BELL` 0.5
× Bell, T60 0.7× the tine's bell). The felt hammer pushes for 0.85 of a cycle (0.75–1 by
Wurlitzer's design; shorter played hard, at most one cycle), its edge 1.5× the tine's. The
**pickup** is the capacitance between the reed and the 147 V comb it swings through,
`capacitance(y) = (tanh((y+1)/w) − tanh((y−1)/w)) / (2·tanh(1/w))` of the reed's offset from
the slot's middle in the comb's half-thickness, `w` = 0.35 (the fringe field: how sharp the
comb's edges are sets how far up the bark's harmonics reach; at 0.6 the bass's chords lacked
10–35 dB above 2 kHz against a sampled 200A). The reed rests just outside the slot
(`reed_rest`: 0.65 + 1.15 × Voicing's offset, 1.2 by default — at the face, the curve's
inflection, the 2nd harmonic vanished), below it from E3 down and above it from there up
(`side`, only the sign of the 2nd harmonic: the display shows it). A small swing stays on the
curve's slope; a big one passes through the slot and out the other side and folds back — the
bark. The output is `C` through a one-pole high-pass, per voice (`REED_HIGH_PASS` 100 Hz: the
input's RC reads as ~900 Hz, but a sampled 200A's line out keeps its bass's fundamental within
10 dB of its loudest harmonic at mf, which only a corner at or under ~150 Hz gives),
normalised by the swing up to `REED_FOLD` (1.5; beyond it the output stops growing, and the
bass came out 10 dB quiet), × `REED_GAIN` (1.25: middle C at v80 as loud as the tine's). The
full-velocity swing is `REED_SWING` (3, through the slot and out) × (0.05 + Bark) ×
`reed_swing` (`(262/f0)^(0.4·(1+r))` below middle C, `^(1.1·(1+r))` above: the treble stays
nearly pure even at ff); velocity moves it over `reed_swing_share` of the range (×(f0/1047)^0.5,
at least 0.5: a 200A's bass barely folds at mf, its fundamental buried at ff). Decay
(`reed_decay_time`): T60 15 s at E1 to 2 s at Bb6 (2.7 s at C6), fitted to the sampled 200A —
Pfeifle's measurements (DAFx 2017) agree at Bb4 and Bb6 but give 20 s at F#3, where the sample's
middle loses 7–9 dB in its second second. Each value was tuned against the Open Samples 200A
(`live-keys-instrument-compare` with an `sfz:` reference, `docs/architecture/instrument-compare.md`):
at ff from middle C up and the bass within a few dB per harmonic, at mf the treble a little
richer and the low-mid barking less than the sample. Rendered in 64-frame blocks, nothing allocated after `new`.
`examples/partials.rs` measures a note's harmonics, bell partials and sidebands over time (dB),
for tuning by numbers. Cost: ~0.2% of a core per sounding voice at 48 kHz (all 88 keys: ~16%). **For a GUI**: its
`Monitor` (indices in `live`: the last struck key and velocity and a strike count, that key's
swing and rest offset against the pickup, whether it's still undamped, the preamp's input
peak, the tremolo's phase and depth now (with the wheel), the pickup's offset now (with
the voicing LFO), the compressor's gain reduction and the level its detector hears — written once per `render`), and `display`: the model's own
formulas as a window draws them (the hammer's excitation, a note's envelope, decay and detune
per key, the flux curve and pickup output, the drive curve, the tone stack's and the cabinet's
responses, the Mid band's place, pan by key). The control indices (`DYNAMICS`…`SWEEP_RATE`)
are public.


## crates/instruments/piano (live-keys-piano)

The piano, host-agnostic: a grand (Salamander) or an upright (VCSL's Knight), chosen by
the Piano control (controller 200, beyond MIDI's: the grand's regions take `hicc200=63`, the
upright's `locc200=64`). Its SFZ (`SFZ`, compiled in) is `salamander.sfz` — Salamander's
file with the key-release noises on `release_key`, plus controllers 23–25 for brightness — a
±12 dB high shelf at 1.5 kHz —, tune and width, neutral by default — then `upright.sfz`,
generated by `gen/upright.py` from VCSL's SFZ (its mapping, tunings, release samples and pedal
noises; the piano's controllers added, Key noise on its damper releases; 4 dB down to match
the grand at C4 v80; its samples reached as `../vcsl/…` from the grand's folder). String
resonance and Tuning are the grand's only. `CONTROLS` (ten `live_keys_instrument::Control`s, in two
groups) and `TARGETS` (what each drives, same order: an SFZ controller of that file or the
natural/retuned keyswitch; the controls' defaults equal the SFZ's `set_hdcc`s, unit-tested), `PRESETS` (shipped: name + the controls that differ from their
defaults), `default_sample_dir()` (`<data dir>/live-keys/samples/salamander/`) and
`load(sample_dir, preload)` (streamed — `Preload::default()` — or whole for offline rendering;
an error saying the samples aren't installed if they aren't).
`samples.rs` installs them: GitHub's tarball of sfzinstruments/SalamanderGrandPiano at a
pinned `COMMIT` (ureq; TLS with the system's certificates through rustls-platform-verifier
and aws-lc-rs, not webpki-roots), unpacked (flate2 + tar) into `<dir>.download/`, each file
checked against `salamander.sha256` (`sha256sum` output for that commit, compiled in — the
tarball's own bytes aren't guaranteed stable, its files are; only listed files are
written), then swapped in for `<dir>` — skipped when they're all there; then the upright's
(`upright.sha256`) file by file into the `vcsl/` folder beside it, through the orchestra's
`samples::install`. `is_installed` = every listed file of both present (a manual `git clone`
counts); a `DownloadProgress` is shared with the caller. `remove` deletes both manifests'
files (the grand's folder too, once empty). Blocking:
run it on a thread. `cargo run -p live-keys-piano --example install_samples --release --
[folder]` does it from the command line.


## crates/instruments/orchestra (live-keys-orchestra)

Sampled orchestral instruments (design: `docs/design/own-plugins.md` §4), one per family —
`FAMILIES`: Strings, Brass, Woodwinds, Mallets, Saxophones, Bass —, each with its own download.
`family.rs`: a `Family` is data — id, name, its SFZ and sample manifest (compiled in), sample
set name, its licence in short ("CC0") and credit, voices, download size, controls and the controller each drives, presets —
with `file_count`/`is_installed`/`install`/`remove`/`load(sample_dir, preload)` (as the piano's); the
same control always drives the same controller in every family's SFZ (200 instrument or
section, 201 articulation, 202 dynamics, 203 brightness, 204 tune, 205 width, 206 attack, 207
release, 208 expression, 209 layers — beyond MIDI's 0–127, so a keyboard's knobs can't move
them; a choice's value selects its regions by `locc`/`hicc`), and `sustained_controls` builds
the ten of a held family. Tests check, for every family: presets name real controls in range,
the SFZ plays exactly the manifest's samples and its `set_hdcc` defaults match the controls,
each choice selects one range.

`samples.rs`: the samples come file by file from GitHub's raw files of each of `SOURCES` —
VSCO 2 CE (`vsco2`), VCSL (`vcsl`), Karoryfer's War Tuba, Weresax, Bear Sax, Black And Blue
Basses and Meatbass — each at a
pinned commit (VSCO's repository is 3.2 GB, a family needs a part of it), into one folder,
`<data dir>/live-keys/samples/`, a subfolder per source; a manifest's paths (`sha256sum` output)
start with the source's folder, which picks the repository. `install` fetches only the missing
files, four at a time, each as `<name>.part`, checked, then renamed — so a file under its own
name is complete, `is_installed` is every listed file present, and an interrupted install picks
up where it stopped. `remove` deletes a manifest's files and the folders that leaves empty.
Same TLS set-up as the piano's (rustls with the system's certificates, aws-lc-rs).

**The SFZs are generated** by the Python scripts in `gen/` (one per family on a shared
`sfzgen.py`; steps in `gen/README.md`) from the sources' own SFZ files — their key and velocity
mapping, round robins and tunings (VCSL's velocity crossfades and Bear Sax's mod-wheel ones made
into split layers) — and from `examples/analyse_samples.rs`' measurements. The recordings'
levels vary 20 dB and more from key to key, so each region's `volume` brings its sample to one
level (a sustain's loop RMS, a short note's loudest 100 ms): −14 dBFS for a layer played up to
velocity 127, less for a softer one by how far below 127 its top velocity is (17.6 dB over the
whole range: the usual two layers 9 dB apart; a single layer at the full level), Dynamics
(velocity tracking) adding the rest. Sustains aren't looped in the sources (VSCO's end after
6–20 s): `analyse_samples` finds a loop in each — the steady part is where the 20 ms level is
within 3 dB of the median, the loop runs from early in it to late in it at the points whose
level (weighted 3×) and brightness match best, longer loops preferred, then the start moves to
where the audio correlates best with the end's — played as `loop_sustain` with
`loop_crossfade`, then the recording's own release. It also estimates each sample's pitch;
`gen/check_pitch.py` checks every `pitch_keycenter` against it (confirming an outlier by its
harmonics), which found the transposing instruments the sources map at their written pitch
(piccolo, xylophone, glockenspiel: moved to where they sound). **Ensembles** (Full strings, the
brass and woodwind Ensembles, the sax Section) layer their instruments in unison over
overlapping key ranges, each region turned down by 10·log10 of the parts sounding at its keys.
**Layers** picks how a sustain's soft and loud recordings blend: Velocity — they crossfade over
±10 velocity steps around the split, at note-on — or Mod wheel — the wheel crossfades them live
over its whole travel (layer k of n full at k/(n−1), soft at rest), velocity then only setting
the level (each sustained region is in the SFZ twice, one copy per mode, chosen by `locc209`).
Attack and Release apply to the held articulations; short ones keep their source's release.
Expression is a control (live, `x²`, so MIDI learn can put it on a pedal) and CC 11 too; the two
multiply.

- **Strings** (`strings.rs`, VSCO 2): Sections Full, Violins, Violas, Cellos, Contrabass (solo),
  Solo violin, Harp (one articulation) × Sustain (with vibrato), Tremolo, Pizzicato, Spiccato.
  Full: contrabass (C1–B2), cellos (C2–G4), violas (C3–D5), violins (G3–D6). Loops crossfade
  0.5 s (sections) or 0.25 s (solo); Release 0.75 s by default. Median loop 6 s; level steps
  between a loop's ends 0.01 dB median, a few up to 2.5 dB (soft viola F3, two solo samples).
- **Brass** (`brass.rs`, VSCO 2's trumpet, horn, trombone; War Tuba, condenser mic): Ensemble
  (tuba E1–D3, trombone E2–D4, horn D3–C5, trumpet C4–C6), Trumpet, Horn, Trombone, Tuba ×
  Sustain, Muted (trumpet straight mute, horn mute; the keys they lack, and trombone and tuba,
  play open), Staccato. War Tuba is chromatic with one sustain per note (its dynamics through
  Dynamics only) and four staccato layers with round robins.
- **Woodwinds** (`woodwinds.rs`, VSCO 2): Ensemble (bassoon, clarinet, oboe, flute), Flute,
  Piccolo, Oboe, Clarinet, Bassoon × Sustain (no vibrato), Vibrato (piccolo and clarinet have
  none: their sustain), Staccato. The piccolo plays an octave above VSCO's mapping.
- **Mallets** (`mallets.rs`, VCSL — 2–3 velocity layers, where VSCO's have one): Vibraphone (soft
  mallets), Marimba, Xylophone (medium mallets), Glockenspiel, Tubular bells (VCSL's two sets
  together, C4–G5), Timpani, Timpani roll. Six controls (no Articulation, Attack, Release,
  Layers). Bars, bells and timpani are `one_shot` (undamped: they ring to their end); the
  vibraphone stops on release (0.25 s), held by the sustain pedal; the roll loops while held.
  Xylophone and glockenspiel play where they sound (an octave above VCSL's mapping).
- **Saxophones** (`saxophones.rs`): Section (baritone, tenor, alto), Alto (Weresax, condenser:
  chromatic, soft and loud × 2 round robins), Tenor (VCSL: a sample every two keys, two
  layers), Baritone (Bear Sax: chromatic looped sustains soft and loud, staccatos four layers
  with round robins) × Sustain, Vibrato (the sustains with a delayed pitch LFO, 20 ct at
  5.2 Hz after 0.35 s), Staccato (the alto has none: its long notes, cut at release).
- **Bass** (`bass.rs`): Fingered and Picked (Karoryfer's Black And Blue Basses, five-string
  electric basses: fingered 4 velocity layers, picked 2, round robins), Upright and Bowed
  (Meatbass, a double bass: pizzicato 4 layers, bowed 3 layers on its own looped samples) ×
  Normal, Staccato, Ghost (only the fingered bass has the last two; the others play their
  normal notes). Nine controls (no Layers). Black And Blue's maps are an octave above
  sounding pitch (bass guitar's written pitch): moved down, so the basses play from B0 and
  A0 where they sound (a slot's transpose moves them up). Plucked notes ring while held and
  stop on release (Release, 0.15 s by default); bowed ones loop. Ghost notes take their key's
  plain note's gain (`emit`'s `level_of`), so they stay as far below it as they were played,
  instead of being levelled up to a note. Meatbass's percussive noises (keys 72 up) are left
  out.

## crates/builtin (live-keys-builtin)

Our instruments as plugins of the built-in format
(`PluginFormat::Builtin`), the only crate that knows both an instrument core and live-keys'
plugin API. `DEFINITIONS` lists the cores (id, name, controls, presets, and a `Core` — what
makes the sound: `Core::Sfz` with its control targets, voices, loader and sample set, or
`Core::Modelled` with a constructor — `builtin:epiano`, nothing to load or download);
`BuiltinHost` (`new()` for playing live — SFZ cores stream —, `offline()` for rendering faster
than real time — they load every sample whole) lists them (`builtin:` + id), instantiates a `BuiltinPlugin` (a `HostedPlugin`
around a `Box<dyn Engine>`: renders between MIDI events' frame offsets; `set_param` =
`Engine::set_control`; an SFZ core is an `SfzEngine`, its instrument loaded once and shared
— a `Weak` per core — while any instance holds it), and handles presets: shipped ones (`shipped\t<name>` ids) and user ones as files in
the core's state format (`<data dir>/live-keys/presets/<core id>/<name>.lkpreset`, `file\t<path>`
ids); state files (`.lkstate`, for slot presets and the session) are the same format.
`samples(plugin id)` is a core's sample set (`SampleSet` in its definition), checked on
disk: a `Samples` (plugin id, names, the set's short licence, and the credit, sizes and file count of what's still to
fetch — `SampleSet.size` of the folder: an orchestral family's in proportion to its files
missing, the piano's the upright's alone when the grand's are in; the whole set's once
installed —, folder, `installed`) whose `install(&DownloadProgress)` downloads it and
`remove()` deletes it: exactly the files of its manifests (the piano's two; no file is in two
manifests, though families share source folders), with any `.part` beside them, then the
folders that leaves empty, nothing else (the orchestra's `samples::remove_files`, unit-tested
on a temp folder). Never remove a set while an instance of its instrument is alive (it
streams from the files): the GUI checks the rack first. `sample_sets()` lists every set, in
the instruments' order; `missing_samples(plugin id)` is `samples` when not installed. A set
that grows in an update (the piano's upright) counts as not installed until the new files are
in; the GUI offers them when a saved session needs them.
Parameters are the controls: id = index, symbol = the control's symbol, values in its range
(a choice: 0, 1, …), `group` = the control's group.
