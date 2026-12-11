# crates/instrument-compare (live-keys-instrument-compare)

An offline A/B tool for tuning our instruments by numbers against others. It plays one fixed MIDI
test set on each instrument given and writes a comparison to `target/instrument-compare/` (or
`--out <dir>`).

```shell
cargo run -p live-keys-instrument-compare --release -- [--out <dir>] [instrument…]
```

An instrument is `builtin:<id>[@<preset>]` (SFZ cores load every sample whole: streaming
can't keep up with an offline render), an LV2 URI (through `live-keys-lv2-host`), or
`sf2:<file>[#<program>]` (a General MIDI soundfont, bank 0, rendered by `rustysynth` with reverb
and chorus off; program 4, Electric Piano 1, by default), or `sfz:<file>` (an SFZ instrument
through `live-keys-sfz`, every sample loaded whole), each optionally followed by
`,symbol=value…` to set parameters (by symbol or name). Without any it runs our electric piano,
MDA ePiano and FluidR3's Electric Piano 1. Several variants of one instrument in one run
(`builtin:epiano builtin:epiano,register=100`) are how settings and model changes get compared.

**The tests**: single notes E1–E7 (22 keys, about every third) at velocities 40, 80 and 120,
held 2.5 s; then six chords at v90, from a bass octave-and-fifth to C6–C7, held 3 s. Each take
starts from silence (CC 120/123 and 1.5 s rendered in between). Mono: the channels' mean.

**Normalisation**: every instrument is scaled so its C4 v80's first half-second has an RMS of 1,
so levels are each instrument's own balance across the keyboard, not its output gain.

**Output**:
- `report.md` — the spectrograms, then tables: level and A-weighted level (first 0.5 s, dB
  against C4 v80; A-weighting as a rough stand-in for loudness), harmonics H1–H8 at v80 and v120
  (0.05–0.45 s, dB against the note's whole level; the peak within a quarter-tone, so detuned or
  stretched samples still count) with the spectral centroid as × f0, decay (seconds to −20 dB
  from the loudest 20 ms; level at 1–2 s), and per chord: level, dB(A), centroid and octave bands
  31.5 Hz–16 kHz (0.05–1 s); and from C4 up, the attack's partials (0–60 ms: the six strongest
  peaks above f0 as ratio × f0 @ dB against the fundamental, harmonic ones in bold) and the energy
  away from every harmonic at 0–30, 30–100 and 100–300 ms — how loud a bell or tonebar
  transient is and how long it rings. "Away" means beyond 3 % of a harmonic and beyond the
  window's main lobe (±2/T), so strong harmonics' skirts don't count; in a sample, a level that
  stays flat over the three windows is its noise floor, not a bell. Last, re-strikes: at C2, C4
  and C6 a v110 note held by the pedal, the same key at v40 a second later, its level just
  before, just after and later against the loud note left alone (below 0: the soft strike cut
  it; a sampler stacking voices gives +1…+4).
- `notes-v80.png`, `notes-v120.png`, `bass-v80.png`, `bass-v120.png` (E1–E3, 25 Hz–4 kHz, the
  release included), `chords.png` — one strip per instrument, top to bottom in the order given;
  log frequency with a faint line at every C, −80…0 dB on a magma ramp, white lines between takes.
- `<n>-<label>.wav` — every take back to back, the reference at −20 dBFS RMS, for listening.

The whole run takes seconds. No unit tests: it's a measuring instrument, checked by its results
against what the instruments are known to do.

**References for the reed (Wurlitzer)**: none of the defaults is one (mda EPiano and FluidR3
#4 are Rhodes, GM #5 an FM piano). The Open Samples 200A (`pumodi/open-samples`, Kontakt `.ncw`
files: free to play, not to resell, never shipped here) was decoded with the `ncw` crate
(MIT/Apache) in a scratch project and mapped by an SFZ (pp/mp/f/ff layers, `amp_veltrack=0`:
the layers carry the dynamics). Its files are normalised one by one, so its levels across
keys and velocities mean nothing; its harmonics, decay and chords' bands do. Midnight Wurli
(GPL-3.0, line out and contact mic) would be a second; its samples are a paid download.
