# Our own instruments: brainstorm

Status: **brainstorm**. Started 2026-11-16. Ideas for the instruments live-keys could ship
itself. How they're built and packaged (one core, a built-in front-end and a standalone
plugin) is decided in `plugins.md`, Part A. This file is about *what* to build.

Order of interest: the piano first, then the rest in no particular order.

## 1. A sampled grand piano (Salamander) — decided, first

**Why.** The piano is what gets played most in a band. The free pianos that sound good
enough either have no host-visible controls (OT P1ANO S: only Bypass, and a clunky UI) or
aren't free (Pianoteq). OT P1ANO S's sound is Salamander anyway (its README: "built using
Salamander Piano sample library by Alexander Holm"), so we can rebuild the concept from the
same recordings, in our own code, with our own panel.

**Not a port.** OT P1ANO S and its successor Creatools Piano XS are GPL-3 (HISE projects).
Porting their code would make ours GPL-3 as well, which doesn't match the project's MIT
licence. Most of their sound comes from HISE's sampler and modulators anyway, so a port would
mean rewriting the engine regardless. We use them as a reference for the concept and the
sound (listen side by side), not as code.

**Samples: Salamander Grand Piano** (v3) by Alexander Holm. A Yamaha C5, two AKG C414s, 48 kHz
24-bit, 16 velocity layers. **Licence: CC-BY 3.0**, so credit Alexander Holm (in the app's
credits and next to the samples). As far as known (to verify against the download): sampled
every minor third, with release samples, string-resonance/harmonics samples and pedal noises.
OT P1ANO S builds its layers from those: piano (three variants: normal, "eco", soft),
resonances, noises, pedals.

**Delivery.** Hundreds of MB to over a GB, depending on the version and format. They aren't in
the repo or compiled in: the app downloads them on request into
`<data dir>/live-keys/samples/salamander/` (checksummed), through the install window (see
`plugins.md`, "Installing recommended plugins and samples"). A `.deb` of the samples (in our own
APT repository) could come later. The standalone plugin build looks in the same folder.

**Engine: our own SFZ engine in Rust** (decided 2026-11-16; `crates/instruments/sfz`,
`live-keys-sfz`). Not only the piano's: the base for every sampled instrument here (the
e-pianos, the sampler library of section 4), and for instruments that mix samples with
modelled sound (see "Sampled and modelled together" below). Plain, testable, MIT, no FFI.
sfizz (BSD-2, C++ via FFI) was the alternative; reading SFZ ourselves keeps the panel's
controls a plain mapping onto SFZ controllers and the core free of a C++ build.

First step, done (2026-11-16): the parser and player, enough for the whole Salamander SFZ
(sfzinstruments' version, see below) — `#define`/`#include`, the header hierarchy, curves,
key/velocity/controller/random/round-robin conditions, keyswitches, release triggers with
`rt_decay`, controller-triggered pedal noises, `off_by` and (note) polyphony, velocity curves
and crossfades, controller modulation, the amplitude envelope, sustain pedal. Loads in ~1.4 s
(641 FLACs decoded on all cores), plays at ~85× real time with 60+ voices. Two examples:
offline render to WAV, and live play from MIDI. Details in `docs/architecture/instruments.md`.

Next steps, roughly in order:

- **Streaming from disk** (done, 2026-11-16): each sample's first 8192 frames stay in memory
  (58 MB for Salamander), and a voice starting on a sample has loader threads decode the whole
  file into memory, readable as it's decoded, freed 5 s after its last voice. No underruns
  rendering at real-time pace, even with heads of 64 frames (on an NVMe disk); peak ~190 MB
  for the test passage. Details in `docs/architecture/instruments.md`. Later, if disks turn out slower: decode only
  what's ahead of each voice instead of whole files.
- **Filters, modulation envelopes, LFOs** (done, 2026-11-16): reusable building blocks in
  `crates/instruments/dsp` (`live-keys-dsp`) — state-variable filters in every mode, LFOs,
  DAHDSR envelopes — for the SFZ engine now and our own synthesis later. The SFZ engine uses
  them for `fil_type`/`cutoff`/`resonance` with tracking, `fileg_*`/`pitcheg_*` and SFZ v1's
  `amplfo_*`/`fillfo_*`/`pitchlfo_*`, all controllable by CCs (Brightness can be `cutoff_onccN`
  on a gentle low-pass or shelf).
- **The built-in front-end** (done, 2026-11-16): `PluginFormat::Builtin` (`crates/builtin`),
  the piano as `builtin:piano` ("Piano", formerly "Grand Piano") in the plugin picker, with a panel profile.
  Each control drives one SFZ controller of our SFZ (Salamander's own: string resonance, key
  noise, pedal noise, release, velocity tracking; ours: brightness, tune, width) or the
  natural/retuned keyswitch. Five shipped presets; user presets and state files in the
  core's own text format (`symbol = value`). Next: the standalone build (truce), which should
  read the same state files.
- **Shipping the samples** (done, 2026-11-22): picking the piano without its samples offers
  to download them (GitHub's tarball of sfzinstruments' repository at a pinned commit, every
  file checked against SHA-256s compiled in), with progress, then loads it. About 25 s on a
  fast connection. A samples `.deb` in our APT repository was ruled out: GitHub Pages refuses
  files over 100 MB.
- SFZ v2's numbered LFOs and envelopes (`lfoN_*`, `egN_*`) if an instrument needs them; loop
  points read from the file (`smpl` chunk) for instruments that loop; OGG samples.

**Sampled and modelled together.** SFZ's generators (`sample=*sine`, `*saw`, `*noise`) already
play through the same regions, envelopes and controllers as samples, so a layer can be
synthesised next to sampled ones. That's the hook for modelled sound: our own generators
(a tine, a reed, sympathetic resonance) with per-voice state, chosen per region like a sample.
The e-piano could be a sampled attack with a modelled sustain; the piano's sympathetic
resonance could be modelled instead of sampled.

**Panel (built, 2026-11-16):** Touch (dynamics), Release, Key noise, Width and a
Natural/Retuned lever on top; Brightness, String resonance, Pedal noise and Tune below. No
reverb or EQ of its own: those are the slot's effects. The first ideas were:

**Panel (first ideas, for the slot's first tab).** No drawbars, so up to ten controls:

- Dynamics (velocity curve), Brightness (tone), Release (release-sample level/length),
  Resonance (sympathetic strings), Pedal noise, Key noise (key-off), Width (stereo), Reverb;
- a character choice (a `lever` or stepped knob): Normal / Soft / Bright, after OT P1ANO S's
  three piano variants;
- Tune / stretch tuning, Polyphony (in the pool, not shown by default).

Presets ship in the core's own state format (so the standalone build sees them, see Part A).

**Samples, as found.** Development uses sfzinstruments' version (716 MB of FLAC, 48 kHz
24-bit stereo, kept in `~/.local/share/live-keys/samples/salamander/`): 30 notes (every minor
third) × 16 velocity layers, 88 key-release noises, 30 release string-resonance (harmonics)
samples, pedal-down/up noises with two variations each, and two tunings behind a keyswitch
(natural, retuned).

**Open questions.** Whether to stay on sfzinstruments' remap or move to Accurate-Salamander
(also CC-BY), and how close the sound should be to OT P1ANO S's
(it adds EQ, compression and convolution reverb).

## 2. A modelled electric piano — decided, next

Status: **planned** (2026-12-02). Rhodes (tine), Wurlitzer (reed) and maybe a Yamaha CP
(CP-70/80: an electric grand with strings and pickups). **Modelled**, not sampled: small,
expressive, and nothing to download.

**Decisions (2026-12-02):**

- **One instrument with a Model lever** (Rhodes / Wurli, later maybe CP), sharing one profile
  and one preset list: `builtin:epiano`, "Electric Piano", core in `crates/instruments/epiano`
  (`live-keys-epiano`).
- **Rhodes first**, then the Wurlitzer as a second model in the same core. The CP is the odd one
  out (really a string model, closer to the piano) and may never come.
- **Ambition:** start "musical and convincing in a band mix", but the goal is the best modelled
  e-piano we can make; the design must leave room for that (per-key data, more modes, a better
  hammer and pickup model) without a rewrite.
- **Our own voice engine**, not SFZ generators: a physical model needs per-voice state and
  parameters that move while a note sounds, which SFZ regions fight. It reuses `live-keys-dsp`
  (envelopes, filters, LFOs) and the SFZ synth's behaviour where it applies (sustain pedal,
  voice stealing).
- **`crates/builtin` gets a second kind of core.** Today it is wired to the SFZ engine
  (`Definition.load` returns an `Instrument`, `BuiltinPlugin` holds a `Synth`, `Control` and the
  state format live in `live-keys-sfz`). `Control` and the state format move to a place both
  cores share, a control's target becomes "a parameter of the core" (the SFZ core maps it to a
  CC or keyswitch), and `BuiltinPlugin` holds either core (an enum while there are two). Loading
  and samples become optional per core.
- **Panel and parameter window.** The panel (profile) shows the ~10 controls that matter; every
  finer tweak is a parameter, shown in the **parameter window**, which the instrument header's
  settings button opens for our instruments (it is disabled for them today). The piano may move
  its finer controls there too. With many parameters the window wants **group headings**
  (Hammer, Tine, Pickup, Preamp, Tremolo…): a `group` on `ParamInfo`, which third-party plugins
  can fill too (CLAP module paths, VST3 units, LV2 port groups). Functionality first: the
  window stays a generic list for now; it can become a styled window of its own later.
- **Tremolo in the instrument** (it's part of the Suitcase and the 200A); **chorus and phaser are
  built-in audio effects** (Part C of `plugins.md`), usable on any slot, not part of the
  instrument.

**The Rhodes model** (modal synthesis; cheap enough for 64 voices):

1. **Hammer**: a short excitation whose contact time shortens with velocity — harder means
   brighter. Most of the expression is here.
2. **Tine and tonebar**: ~4–8 damped resonators per voice; the tine's partials are inharmonic
   (a clamped bar: about 1, 6.27, 17.5 × f0) and die fast (the "bell"), plus the tonebar's mode.
   Decay times per key.
3. **Pickup**: a nonlinear function of the tine's displacement — the Rhodes sound. The tine's
   offset from the pickup's centre (the "voicing") sets the balance of even and odd harmonics, so
   Bark is a physical control. Oversampled (~2×) against aliasing.
4. **Damper and release**: damping on key-up, a little damper thud; sustain pedal.
5. **Preamp and Suitcase**: gentle saturation (Drive), then stereo tremolo (auto-pan).

**The Wurlitzer model**: the same skeleton with other blocks — reed modes, an electrostatic
pickup with a strongly asymmetric nonlinearity (the reedy bark), the 200A's preamp and mono
tremolo. Research (2026-12-02; sources: the 200/200A service manual, Pfeifle DAFx 2017 and
DAGA 2017, Andersen's pickup patent US 2,974,555, Vintage Vibe's reed notes, OpenWurli's prose
research notes — GPL, its code not read — and the AudioThing Wurly and Cherry Audio manuals):
- **Reed**: spring steel, clamped at one end, tuned by a solder blob at the tip; it moves
  nearly as a pure sine (high-speed camera: higher modes small even played hard), so the
  timbre is the pickup's. Cantilever ratios with a tip mass rise from 6.27/17.5 (bare) to
  ~7.5/22 (bass). 64 keys, A1–C7. Ringing: T60 ~20 s at F#3, ~5 s at Bb4, ~2 s at Bb6
  (one 200A's recordings). 200A reeds thicker than the 200's from note 21 up (mellower).
- **Hammer**: ply maple with felt, a miniature grand action; contact meant to last 0.75–1
  cycle (a patent's design intent); harder playing, richer tone.
- **Pickup**: a comb at 147 V (200A; 160–170 V on the 200), each reed centred in a slot
  between two fingers, its face about level with the plate's; capacitance (2–4 pF a reed) is
  greatest with the reed in the slot and falls either side. Bass reeds rest just below the
  fingers, treble just above, so the curve is asymmetric (mostly 2nd harmonic) and flips
  sign across the keyboard; a big swing passes right through the slot and folds back (3rd,
  4th, a weaker fundamental: the bark). Treble reeds swing too little: near sine. Andersen:
  without its raised ears the bass fundamental would lag its octave by up to two seconds.
  Voicing is centring the reed and bending the pickup's ends up or down. The signal is the
  bar's current (V·dC/dt) into ~470 kΩ ∥ 220 pF: a high-pass near 900 Hz (bass attenuated).
- **Preamp**: two direct-coupled transistors, ~15 dB with feedback; clean except at ff
  (soft, even clipping near 1 V in) — the bark is the pickup's, overdrive comes later.
- **Vibrato** (a tremolo): a twin-T oscillator at ~5.5–6 Hz (factory: ~6 Hz, R-17 trims it;
  the 200's 5.75 Hz), driving an LED/LDR that shunts the preamp's feedback: mono amplitude
  modulation of ~8 dB at full depth, the LDR's fast attack/slow release making it choppy.
- **Amp and speakers**: ~20 W class AB; two 4×8″ ovals in an open-backed lid (bass from
  ~90 Hz, breakup ~7–8 kHz); headphone and aux outs.
- **Models**: 200 (thinner reeds, darker/swampier), 200A (thicker, brighter, quieter),
  140B (the first transistor one, reeds as the 200's), tube 112/120 (warmer, tight pickups).
- Emulations expose: model (200/200A, bass), speaker vs direct, pickup height (asymmetry),
  pickup distance (gain, dynamics), decay/release, per-key randomness, velocity curve,
  vibrato depth (and rate, aftermarket 1–15 Hz), hammer/key-up/pedal noises, the reed's
  acoustic "clank", hum.

**Building it, with the tine model's lessons** (2026-12-10; the tine's tuning is in the order of
work below and `docs/architecture/instruments.md`):
- **Measure first**: `live-keys-instrument-compare` on every step, variants side by side
  (a temporary env switch swept, then baked in). Its references are all Rhodes (mda EPiano,
  FluidR3 program 4; GM 5 is FM), so a sampled 200A is needed. Found so far: Open Samples' 200A
  (43 Kontakt `.ncw` files, pp/mp/f/ff, sparse; free to play, not to resell, and against AI
  training) and Midnight Wurli (line out and contact mic; GPL-3.0). Neither may ship; as a local
  reference only, through an `sfz:` source in the tool, if the developer agrees. Without one,
  the papers' figures (Pfeifle's spectra and decays) are the yardstick.
- **Velocity**: mostly level, only part of it the reed's swing. Here that matters more than on
  the Rhodes: the bark *is* the swing passing through the slot, so a full-range swing would
  make soft notes sine-like and the bass's dynamic range twice the middle's. Keep each register's
  character at every velocity (as `swing_share`), barking harder only at the top.
- **Bass**: the 900 Hz high-pass leaves a weak fundamental by design — judge by A-weighted level
  and H2–H8, not RMS; a fundamental-heavy bass sounds soft. The pickup's 2nd harmonic and the
  fold-back must carry it.
- **The curve's shape**: harmonics fall off by swing against slot width, not by the curve's
  formula; the slot-overlap curve's asymmetry (rest offset) sets even against odd, the swing sets
  the top end.
- **Transients**: the reed's own higher modes (×6.3–7.5) are short and through the pickup become
  sidebands; keep them brief and not louder up high, and retune them after any swing change.
- **Decay**: the harmonics fade n times faster than the swing, so the measured T60s (20 s F#3,
  5 s Bb4, 2 s Bb6) are the reed's, and the bark's length follows from them.
- **Re-strikes**: the tine's phase-aligned push and power-summed amplitude carry over.
- **Process**: each tuning step its own commit after a listen; the model's scale constants
  change, never control defaults (presets store values relative to them); papers checked
  against recordings.

**Per-key character**: a fixed table per key (small detune, voicing and decay spread), scaled by
an Age/Character control — real instruments are uneven, and it adds life cheaply.

**Panel (draft)**: Model (lever), Tone, Bell, Bark, Drive on top; Decay, Release, Tremolo rate,
Tremolo depth, Width/Age below. In the pool: Touch (velocity curve), Tune, Key noise. Presets
(draft): Classic, Stage (bright), Ballad (dark), Barky, Suitcase tremolo, and Wurli ones once it
exists.

**Order of work:**

1. `crates/builtin` takes a second kind of core (the piano unchanged); the settings button opens
   the parameter window for our instruments; parameter groups. **Done (2026-12-02):**
   `live-keys-instrument` (`crates/instruments/common`) holds `Control`, the state format and the
   `Engine` trait; `BuiltinPlugin` runs a `Box<dyn Engine>` and a definition's `Core` says what
   makes its sound (`Core::Sfz` so far); `ParamInfo::group` heads the parameter window's groups
   (the piano's controls in two). Third-party plugins' groups are a follow-up.
2. The Rhodes core in `crates/instruments/epiano`, with an offline render-to-WAV example and a
   live-MIDI example like the SFZ crate's; tuned by ear against mda EPiano and recordings.
   **Built (2026-12-02)**, as described above (details in `docs/architecture/instruments.md`),
   with a Gaussian hammer pulse (no spectral nulls: brightness rises smoothly with velocity),
   one voice per key (a re-strike hits the moving tine) and 2× oversampling. Checked by
   measurement (velocity response, bell vs velocity, no DC or clicks), **not yet by ear**: the
   mode ratios and weights, decay times, contact times, swing and dynamics defaults are first
   guesses to tune. Later, for "the best it can be": damper and key noises, the hammer's
   thump, per-key tables from measurements, a tonebar of its own, cheaper voices (skipping
   decayed modes, SIMD).
3. `builtin:epiano`: profile, presets, a plugin-check case, docs. **Done (2026-12-02):**
   `Core::Modelled` in `crates/builtin`; the profile (`crates/gui/profiles/epiano.json`) shows
   Touch, Bell, Bark, Drive, Treble, Decay, Release, Trem, Rate and Width, with Hammer, Voicing,
   Bass, Age, Tune and the tremolo's Pan/Trem lever in the pool; plugin-check's `builtin-epiano`.
4. The Wurlitzer model. **Built (2026-12-10)** as Model = Reed in the same core (details in
   `docs/architecture/instruments.md`, "The reed"): modelled from the literature above first
   (reed modes, felt hammer, the comb's capacitance through the input's high-pass, the 200A's
   preamp, speakers and light-cell vibrato), then tuned against the Open Samples 200A through
   `live-keys-instrument-compare`, not to copy it but to correct what was off. What the
   comparison changed: the high-pass from ~900 Hz to 100 Hz (the bass's fundamental was 17 dB
   under the sample's), the rest just outside the comb's face (at it, no 2nd harmonic), a
   bigger middle C swing and a flatter one toward the bass, a steeper one toward the treble,
   velocity moving more of the swing than on the tine (a 200A's bass changes character from mf
   to ff), the output normalised only up to the fold-back (the bass was 10 dB quiet), a sharper
   comb edge (the bass's chords lacked the 2–8 kHz bark), and decay times fitted to the sample
   (Pfeifle's 20 s at F#3 left the middle ringing far too long). Five Reed presets. Not done:
   the 200 (thinner reeds, darker), the reed's acoustic clank as its own noise, hum.
5. The electric piano's own window (designed in Penpot, board "Electric piano 1: its own
   window", 2026-12-02), opened by the header's settings button in place of the parameter
   window: a header (name, preset dropdown, Model dropdown), four sections in signal order —
   Hammer (the strike's spectrum at soft and hard touch, the contact pulse), Tine (one note's
   envelope: two-stage fundamental, the bell's faster decay, the damper at key-up; below it
   decay and Age's detune per key), Pickup (the flux curve, the tine at rest on it, the swing
   band), Amp (the preamp curve, the tone stack and cabinet, the stereo fan) — each a display over its
   knobs, and the tremolo along the bottom. Decided: no explanation text on the window (an (i)
   beside each section's title holds a terse tooltip: what that part of the instrument does,
   in a keyboard player's terms); the displays react live to what is
   played; handles that map one-to-one onto a control are draggable (the envelope's Decay and
   Release, the tone's Bass and Treble), knobs staying the main input; with Model = Reed the
   same sections, the pickup curve the electrostatic one, the tremolo lever locked to mono.
   Not an ADSR (a tine has no attack or sustain to set). **Built (2026-12-02)**:
   `EpianoWindow` (`docs/architecture/gui.md`), the displays drawn from
   `live_keys_epiano::display`, live from the instrument's `Monitor`. The Model dropdown has
   only "Tine" until the Wurlitzer exists.
   Added after listening (2026-12-02): the bell made a short ping (it rang metallic and out
   of tune), with Bell decay ("Ring") as a control; the voicing modulated by an LFO (Mod,
   Rate); the mod wheel adds to the tremolo's depth. Then the amp (brainstormed from
   e-piano and guitar amps): an amp type (Suitcase, Valve amp — a stage valve combo's
   scooped, sagging breakup —, Clean amp, DI), a cabinet that follows it or is picked, Mid,
   Bright. Reverb left to a reverb plugin in the slot; compressor, chorus and phaser stay
   effects. The tremolo card is to be redesigned later to hold other effect types.
   Then, after playing it on a full keyboard (the bass knocked like a xylophone rather than
   sounding warm), from the literature (Münster & Pfeifle ISMA 2014: tine motion is a pure
   sine after 10–14 ms, hammer contact ~6.4 ms, the tonebar makes the transient's
   glockenspiel colour, the growl comes from the pickup and is strongest in the bass; DAGA
   2017: inharmonic partials most prominent up high; pickup patent US 4,040,321: tine swing
   ~1/8″ at C3, ~1/64″ at C6): the hammer split into a long contact (moves the tine) and a
   short impact (rings the bell), the bell weighted and shortened toward the bass, and the
   swing grown toward the bass. Bark and Bell now act per register, and **Register**
   replaced Tune (a global tune is the host's or the keyboard's job): a technician's voicing
   across the keyboard — up, more contrast (the bass swings further and barks, the treble
   chimes more); down, every key alike (at −100 each swings like middle C; the bell's tilt
   only halves, its full weight in the bass being the knock). Also from the literature: the
   tine's sideways swing along the pickup's ridge (Pfeifle DAFx 2017: two polarisations; a
   slow drift of the tone, more with Age) and its tip's arc (a little more even harmonic on
   big swings). Shown in the window: the Hammer's contact as a push with the impact's edge
   on it, and each key's swing and bell weight over the Tine's per-key strip. Not modelled:
   a damper thump (the magnetic pickup hears only the tine stopping, which the damping
   already is), a Hunt–Crossley hammer coupled to the tine (the two pulses match the
   measurements; worth it only if touch still feels wrong), the tonebar's own eigenfrequency
   (measured as present only in the transient, which the bell already is).
   Then the controls reviewed against the research: Ring removed (the transient is short;
   rung long it sounded metallic), Mod/Rate out of the Pickup card into their own Sweep card
   beside the tremolo (an effect, not the instrument), Register moved to Pickup (it voices
   the pickups across the keyboard), **Sustain** added to Tine (the tonebar's share of the
   fundamental: its long second stage, the tine's own made faster so the balance is
   audible), the Bell tooltip saying Voicing gives the "bell" tone, Width's default 20 %.
   Then from what current stage keyboards and modelled pianos offer for a tine piano
   (Roland's Sound Lift and tremolo types, Pianoteq's Dynamics, Nord's Dynamic Compression
   and Dyno filter, Keyscape's noises): **Lift** in Hammer (soft notes louder, their tone
   the same: they speak through a band), and the bottom row as effects — the tremolo's
   **type** (Peterson's optical pan, Janus' harder one with its level drop, Mono) replacing
   the Pan/Trem lever, a **compressor** card (Amount, Attack, a curve and a gain-reduction
   meter; make-up only half, so slow attacks don't overshoot) and the **Dyno** amp type with
   a "Dyno" preset (the Dyno-My-Piano: tines voiced for overtones, a clean preamp with a
   presence lift; no compressor is documented on it, so the preset's is ours).
   Then the damper and the action: **half-pedal** (CC 64 as a position, the dampers brushing
   the tines in between), **release velocity** (how fast the damper seats, and the release's
   length) and a **Noises** knob in Hammer (keybed thud and hammer tick, key return, pedal
   rod, and the dampers' rattle on ringing tines — through the pickup, so through the amp).
   No display shows them; the Tine and Hammer tooltips explain them.
   Presets reworked with all of it (each a recognisable use of the instrument): Classic,
   Suitcase, Stage Bright, Ballad, Jazz Club, Neo Soul, Funk, Barky, Vintage, Dyno, Swirl.
   Pruned once the reed came (2026-12-11), rendered side by side with instrument-compare:
   Suitcase measured as Classic (only its vibrato differs), Vintage and Stage Bright within a
   few dB of Classic and Funk, Jazz Club of Ballad, Reed Vibrato is Reed 200A with depth up.
   Left: Tine Classic, Ballad, Neo Soul, Funk, Barky, Dyno, Swirl; Reed 200A, Bark, Direct,
   Ballad.
   Then the bass, which sounded bad and too soft, measured against MDA ePiano and FluidR3's
   sampled Rhodes with `live-keys-instrument-compare` (2026-12-10): ours was a near-pure
   fundamental at E1–C3 (H1 −1…−4 dB, H4 and up below −24), theirs have the fundamental
   10–20 dB below the octave and H3–H8 at −8…−20; A-weighted our E1 v80 was 4–8 dB under them,
   v40 14–17, and the bass's loudness spanned 43 dB over v40–v120 against their ~20. Velocity
   moved the swing over Dynamics' whole range, and the pickup's harmonics go as a power of the
   swing. Now velocity moves the bass's swing over less of it (`swing_share`), the rest partly
   as plain level, and the fundamental decays longer (22 s at E1 to 2.5 s at E7, the tine's own
   stage at 0.75×), so the harmonics last the note as theirs do. Left: above ~1 kHz the bass
   still has almost nothing (2 kHz band 30–50 dB under theirs) — `1/(1+y²)` is smooth, so its
   harmonics fall off exponentially; a sharper pickup field is the next thing to try. The
   treble is 4–6 dB(A) louder than theirs and its early drop (the bell's ping) faster.
   Then the bell on higher notes, metallic by ear, measured the same way (the attack's partials
   and the energy off the harmonics over 0–30/30–100/100–300 ms): from C4 to G5 ours was the
   bell at 6.27 × f0 with a comb of pickup sidebands at 4.27, 5.27, 7.27, 8.27 × f0, 5–10 dB
   louder at the onset than MDA's and falling ~9 dB in 50 ms where theirs falls 15–20; the
   sampled Rhodes has almost no inharmonic attack from E4 up (its attack brightness is H2/H3).
   The bell is now a 0.15 s ping (from 0.34) and is greatest at middle C, falling above it
   (`key_bell`); the sidebands stay (MDA has a comb too). Passing the bell through the pickup
   linearly (no sidebands) was tried and dropped: physical sidebands are in the references, and
   the bell came out louder. Not the hammer's impact curve either (its velocity sensitivity
   changed the bell by 1–3 dB). Left, and where the pickup comes in: from C4 to E4 our sustained
   tone is near a sine (H2 −27…−29 dB at v80, theirs −8…−19), so any inharmonic attack stands out.
   Then the pickup. A pole of finite width (`atan((w−y)/z) + atan((w+y)/z)`, the point model
   its w → 0 limit) was tried and dropped: it gave middle C its octave but took away H3 and up
   and darkened the bass — how fast a pickup's harmonics fall off is set by the swing against
   the gap, which a wider pole doesn't change, and the bass's 1–4 kHz would need a swing 10–15
   gaps wide. What the references did show: our tines swung too little against the pickup
   everywhere, and velocity moved the middle's swing over too much range (a v80 middle C at
   0.28 of its full swing, near the linear part). So the swing is 1.5× (`SWING`; presets keep
   their Bark), velocity moves it over its whole range only from C6 up (`swing_share` ∝
   √f0), the bell 3 dB down for the sidebands that grow with it. Now the chords' octave
   bands are within a few dB of the references up to 2 kHz (the bass chord's 2 kHz band
   −56 against −42…−54, from −88), middle C at v80 is −1 −13 −11 −26 (H1–H4; MDA −1 −11 −19
   −39, the sampled Rhodes −2 −8 −11 −33), and the bass growls a little more. Above 4 kHz ours
   still falls away faster (the cabinet; the references' samples have noise there).
   Then a soft re-strike with the pedal down (the SFZ player's `note_selfmask` problem): it cut
   a ringing loud note by 18–24 dB at C2 and 5–6 at C4 — the voice's level jumped to the soft
   strike's, and the hammer's push, added at whatever phase, partly cancelled the tine. Now the
   push is turned to the tine's phase and the swings add as power (as stacked samples do on
   average), the level blended by power: −1/0/+2 dB at C2/C4/C6 against MDA's +2/−3/+4.
   That is a sampler's behaviour, chosen as the predictable one; physically it's the best case.
   **For later — a re-strike as a collision** (not measured in any source we have: Münster &
   Pfeifle and the patents only strike a tine at rest, so this is reasoning from the mechanism).
   The hammer hits near the tine's clamped end, where the tine moves far less than at its tip,
   so even a soft hammer is usually faster than the tine there and always catches it. A
   collision changes the tine's velocity, not its displacement, by an impulse proportional to
   their relative velocity: `v' = v + k·(v_h − v)`, `k` from the hammer's mass against the
   tine's effective mass at the strike point (and the felt's restitution). Hit near a turning
   point (v ≈ 0, displacement at its peak), the old swing stays and the hammer's adds in
   quadrature — what option 1 does every time; hit near the centre (v at its peak), the tine's
   velocity is largely replaced by the soft hammer's, cutting a loud tine toward the soft
   level. On average a soft re-strike of a loud tine loses some energy, by a different amount
   each time, never to silence; and the ~6 ms contact (against a C2 period of 15 ms) damps a
   little while the felt rests on the moving tine. To model it: at a re-strike, per mode of
   the fundamental pair (and the sideways swing), split `z` into displacement and velocity
   (`im`, and `re` × ω as the velocity's phase partner), apply `v' = v + k·(v_h − v)` with
   `v_h` the strike's own velocity amplitude (what `amplitude` from rest gives), keep the
   displacement, and spread the change over the contact pulse instead of a step; keep the
   level blend by power (the old level step was a click no Rhodes makes). `k` is unknown:
   tune it by ear (0 is option 1's quadrature at best, 1 resets the velocity to the hammer's);
   `live-keys-instrument-compare`'s re-strike table shows the spread, but its references stack
   samples, so it can't check the physics. Before this change the push was added at a fixed
   force whatever the tine's motion — phase-dependent like a collision, but able to cancel the
   tine almost entirely (−18…−24 dB at C2), which a collision can't.
   Later: an era choice (Mark I / II / V) in the Model dropdown.
6. Later: chorus and phaser as built-in effects, the CP, the standalone build (with the piano's).

References to study (check each one's licence before reading code): OpenWurli (a physically
modelled Wurlitzer 200A, CLAP/VST3), mda EPiano (sampled, already has a profile).

## 3. A quick pad synth

A pad that sounds good from the first preset, with a few big controls instead of a synth's
full set: e.g. Brightness, Movement, Width, Attack, Release, Shimmer/Reverb. A PADsynth-style
engine (Nasca's algorithm: wide-spectrum wavetables, lush without needing a chorus) fits.
Presets as starting points (warm, airy, dark, string-ish).

## 4. Other sampled instruments

(Which sounds to cover next, by category, and their sources: `sounds.md`.)

Orchestral sounds (strings, brass, woodwinds, choir) and others, built from freely licensed
SFZ or SF2 sets. Only **CC0 / CC BY** sets (without NonCommercial or ShareAlike strings attached
to our code), delivered like the piano's samples: downloaded on request, never shipped.

**Candidates, checked 2026-12-11** (licence read on each set's own page or LICENSE file):
- **VSCO 2 Community Edition** (Versilian Studios, sgossner/VSCO-2-CE, tag 1.1.0): **CC0 1.0**.
  Strings: violin, viola and cello sections, solo violin, solo contrabass (sustain with
  vibrato, tremolo, pizzicato, spiccato), harp; brass: trumpet (two mutes), horn, trombones,
  tuba; woodwinds: flute, piccolo, oboe, clarinet, bassoon; timpani, mallets, organ. 3.2 GB of
  16/24-bit 44.1 kHz WAV, two velocity layers mostly, very plain SFZ (all of it ours already
  parses); sustains **not looped** (6–20 s). **Chosen.**
- Karoryfer's free sets on sfzinstruments (each **CC0**): Bigcat Cello (4- and 8-player cello
  section; uses SFZ v2 numbered LFOs/envelopes and legato, which we lack), D. Smolken Double
  Bass, War Tuba, Bear Sax, Weresax; **CC BY 4.0**: MTG Solo Sax, Ixox Flute. Additions later.
- VCSL (Versilian Community Sample Library, CC0): no bowed strings, brass or choir.
- Ruled out: Sonatina Symphonic Orchestra (CC Sampling Plus 1.0, retired: whole-work
  redistribution non-commercial only — also the only free choir found), Virtual Playing
  Orchestra (mixed: Sampling Plus, CC BY-SA), Philharmonia samples (terms not readable),
  University of Iowa MIS (free use, no named licence; raw chromatic scales), FreePats' GM set
  (GPL-3), FluidR3 / MuseScore General (MIT, outside our rule; GM quality), Karoryfer's
  commercial sets. **No usable choir.**

**Decided (2026-12-11):** one built-in instrument **per family** (Strings first; Brass and
Woodwinds later on the same samples), not one Orchestra with everything: a family's download
is its own (the strings need 700 MB of VSCO's 3.2 GB), and fewer samples are held in memory.
Within a family, a choice of sound (Section, Articulation) and a few controls, on the SFZ
engine. The samples are fetched file by file at a pinned commit into one shared folder
(`samples/vsco2/`), each family listing what it needs. VSCO's sustains get loop points of our
own (found by measuring, `live-keys-orchestra`'s `analyse_samples`) played with a crossfade
(the engine's new `loop_crossfade`), and its regions' levels evened out (its recordings vary
20 dB and more from key to key). Details: `docs/architecture/instruments.md`.

**Strings, done 2026-12-11** (`builtin:strings`): Full / Violins / Violas / Cellos / Contrabass /
Solo violin / Harp × Sustain / Tremolo / Pizzicato / Spiccato. For live playing, not composing
(decided 2026-12-11): velocity always sets the level; the sustains' soft and loud recordings
blend by velocity by default, or by the mod wheel while held (Layers: Mod wheel) — the
libraries' CC 1 "dynamics" —; Expression (a control, and CC 11) is plain volume, never needed. Next, by ear: the section
balance in Full, the loops over long holds, the velocity crossfades. Later: Bigcat Cello as a second cello section once SFZ v2's LFOs/envelopes exist; a
synthesised "aah" pad in place of a choir.

**Bass, done 2026-12-12** (`builtin:bass`): Karoryfer's Black And Blue Basses (fingered and
picked electric) and Meatbass (upright, bowed), CC0, the first of `sounds.md`'s band sounds;
at sounding pitch like the other families.

**Brass, Woodwinds, Mallets and Saxophones, done 2026-12-12** (`builtin:brass`, `builtin:woodwinds`,
`builtin:mallets`, `builtin:saxophones`), on the same family scheme and controls. Other sets
were searched first (2026-12-12): nothing free beats VSCO's trumpet, horn, trombone, oboe or
bassoon, and there's no free celesta. Decided: **mallets from VCSL** (CC0; two or three velocity
layers where VSCO's have one; tubular bells and timpani too), **Karoryfer's War Tuba** in place
of VSCO's tuba (chromatic, round robins), and a **Saxophones** family — Weresax alto, VCSL tenor,
Bear Sax baritone (all CC0). The generator scripts are kept (`orchestra/gen/`); a pitch check
over every sample found the transposing instruments the sources map at written pitch. Next, by
ear: the instruments' balance, the Bear Sax staccatos that measure ~0.6 semitone sharp.

**An upright in the Piano, done 2026-12-12**: of the free uprights (VSCO 2's two, VCSL's
Yamaha and Knight) VCSL's **Knight** is the best sampled (every two semitones, two layers,
release samples, pedal noises; 420 MB; the others a sample every 4–7 semitones); liked by ear
against the grand. Decided: a **Piano: Grand / Upright choice** in `builtin:piano`, not an
instrument of its own; the download covers both (~1.1 GB, the grand skipped when present).

Note: FluidSynth, the usual SF2 player, is LGPL-2.1, which `cargo deny` would refuse; SF2 files
would be converted, or read by our own core.

## Sources

- OT P1ANO S: [repository](https://github.com/ilirbajri/ORCHESTOOLS-PIANO-S) (GPL-3; samples
  from Salamander), [HISE forum post](https://forum.hise.audio/post/28100); Creatools Piano XS:
  [SourceForge](https://sourceforge.net/projects/creatools-piano-xs/) (GPL-3)
- Salamander: [sfzinstruments page](https://sfzinstruments.github.io/pianos/salamander),
  [repository](https://github.com/sfzinstruments/SalamanderGrandPiano) (CC-BY 3.0),
  [FreePats](https://freepats.zenvoid.org/Piano/acoustic-grand-piano.html),
  [Accurate-Salamander](https://www.ir.isas.jaxa.jp/~cyamauch/AccurateSalamander/)
- Orchestral samples: [VSCO 2 CE](https://github.com/sgossner/VSCO-2-CE) (CC0),
  [VCSL](https://github.com/sgossner/VCSL) (CC0),
  [War Tuba](https://github.com/sfzinstruments/karoryfer.war-tuba),
  [Weresax](https://github.com/sfzinstruments/karoryfer.weresax),
  [Bear Sax](https://github.com/sfzinstruments/karoryfer.bear-sax) (CC0),
  [sfzinstruments' strings](https://sfzinstruments.github.io/strings),
  [Sonatina](https://github.com/peastman/sso),
  [Virtual Playing Orchestra](http://virtualplaying.com/virtual-playing-orchestra/),
  [Iowa MIS](https://theremin.music.uiowa.edu/MIS.html)
- Modelled pianos: [OpenWurli](https://github.com/hal0zer0/openwurli),
  [FigBug/Piano](https://github.com/figbug/piano)
