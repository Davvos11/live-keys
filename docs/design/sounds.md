# Sounds: what a stage keyboard should have, and where ours come from

A roadmap of the sounds live-keys' own instruments should cover, by category: what stage
keyboards and General MIDI ship, what we have, and where each missing sound would come from —
**quality samples** (CC0 / CC BY only, downloaded on request, never shipped: see
`docs/licensing.md`) or **a model of our own** — never a General MIDI soundfont's version of it
(GM sets are small and generic, and the free ones are GPL or MIT anyway). How each is built and
decided: `own-plugins.md` (designs, decisions) and `docs/architecture/instruments.md` (code).
Written 2026-12-12; update the status column as sounds land.

**Order (decided 2026-12-12):** the sample-based sounds first (basses, harpsichord, harmonica,
drums, guitars, on the orchestra's generator); the modelled ones (clavinet, combo and pipe
organs, string machine, pads, FM piano) later.

## What others ship

**Stage keyboards** (checked 2026-12-12) share a core set:

- **Nord Stage 4**: piano categories Grand, Upright, Electric, Digital, Layer and
  Clav/Harpsichord; organs B3, Vox, Farfisa and pipe; a synth section (virtual analog, FM,
  wavetable, samples) with a sample library of strings, basses, choirs and guitars.
- **Yamaha CP88/CP73**: grands and an upright, the CP80 electric grand, a felt piano, layered
  piano + strings and piano + synth; several tine and reed electric pianos; a "Sub" section of
  pads, choir, synth strings and orchestral strings.
- **Roland RD-2000**: tone groups Concert, Studio, Vintage and Modern pianos, Clav, Organ,
  Strings, Pad/Choir, Bass, Other.
- **Korg SV-2**: vintage digital pianos too (the M1 piano, FM pianos); tonewheel, Vox, Italian
  transistor and church organs; mallets, brass, choir, guitar, bass, pads.

**General MIDI** (the 128 programs every GM soundfont has, in 16 families of 8, plus a drum
kit on channel 10) is the wider checklist: pianos (acoustic, bright, electric grand,
honky-tonk, two electric pianos, harpsichord, clavinet); chromatic percussion (celesta,
glockenspiel, music box, vibraphone, marimba, xylophone, tubular bells, dulcimer); organs
(drawbar, percussive, rock, church, reed, accordion, harmonica, tango accordion); guitars
(nylon, steel, jazz, clean, muted, overdriven, distortion, harmonics); basses (acoustic,
finger, pick, fretless, two slap, two synth); strings (violin to contrabass, tremolo,
pizzicato, harp, timpani); ensembles (strings, synth strings, choir aahs, voice oohs, synth
voice, orchestra hit); brass; reeds (saxophones, oboe, English horn, bassoon, clarinet); pipes
(piccolo, flute, recorder, pan flute, blown bottle, shakuhachi, whistle, ocarina); synth leads
and pads (8 each); synth effects; "ethnic" (sitar, banjo, shamisen, koto, kalimba, bagpipe,
fiddle, shanai); percussive (tinkle bell, agogo, steel drums, woodblock, taiko, melodic tom,
synth drum, reverse cymbal); sound effects.

## What we have and what's next

Status: **done**, **next** (agreed, not started), **idea**. "Outside" means a recommended
plugin covers it (`plugins.md`), not one of ours.

### Keyboards

| Sound | Status | Source |
|---|---|---|
| Grand piano | done | Salamander (CC BY 3.0), `builtin:piano` |
| Upright piano | done | VCSL's Knight (CC0), the Piano's Upright choice |
| More grands (a brighter, a darker one) | idea | VCSL's Steinway B (352 files) and Kawai, as more Piano choices |
| Felt / soft piano | idea | a preset first (brightness down, key noise up); a real felt set if one turns up |
| Honky-tonk | idea | the Piano detuned: a second, slightly detuned voice per key |
| Tine and reed electric pianos | done | modelled, `builtin:epiano` |
| FM ("digital") electric piano | idea | modelled: a few FM operators is a small engine; VCSL's TX81Z samples as a reference |
| Electric grand (CP80) | idea | modelled from the piano's samples plus a pickup stage, or a set if one exists |
| Clavinet | next | modelled (no free set exists): a plucked, damped string through pickups — close to the tine model |
| Harpsichord | next | VCSL's five (English, Flemish, French, Italian, unnamed), CC0, on the orchestra's generator |
| Celesta, music box | idea | no free set found; modelled (struck bars, like the tine) |

### Organs

| Sound | Status | Source |
|---|---|---|
| Tonewheel (B3) | outside | setBfree (LV2), with a panel profile |
| Combo organs (Vox, Farfisa) | next | modelled: divider oscillators, simple filters and vibrato — cheap, and the real thing is electronic anyway |
| Pipe / church organ | next | modelled, with stops per division and a pedal division; see below |
| Accordion, harmonica | next | see Other General MIDI sounds |

### Strings, pads, choir

| Sound | Status | Source |
|---|---|---|
| Orchestral strings | done | VSCO 2 CE, `builtin:strings` |
| String machine (Solina-style) | next | modelled: saws, a divide-down string ensemble and its chorus |
| Synth pads | next | modelled: the quick pad synth (`own-plugins.md` §3) |
| Choir "aah"/"ooh" | idea | no free choir set found (2026-12-11); a formant-synthesised voice pad |
| Synth leads, basses, effects | outside | Surge XT, Vital, Helm |

### Orchestra, winds, percussion

| Sound | Status | Source |
|---|---|---|
| Brass, woodwinds, saxophones | done | VSCO 2, War Tuba, Weresax, Bear Sax, VCSL |
| Mallets, tubular bells, timpani | done | VCSL, `builtin:mallets` |
| Recorders, ocarina, pan flute | idea | VCSL's recorders and ocarinas (CC0) |

### Band

Sets found 2026-12-12, each licence read in the set's own LICENSE file or page; all on GitHub
without Git LFS (sfzinstruments' sets also as one release `.zip`). Karoryfer's are written for
Sforzando's SFZ extensions (`#include`, keyswitches, `off_by`, release triggers): our sampler
reads most; the orchestra's generator remaps what it doesn't.

| Sound | Status | Source |
|---|---|---|
| Electric bass, fingered and picked | done (`builtin:bass`) | **Black And Blue Basses** (Karoryfer, CC0; 961 MB, 2208 samples: fingered 4 layers × 4 round robins with ghost notes, staccato, behind-the-bridge, release noises; picked 2 layers × 8/4 round robins). Lighter: **Growlybass** (Squier Jazz, CC0, 159 MB, 4 × 4); **Pastabass** (Bass VI, CC0, 300 MB) for muted picked |
| Fretless, slap | idea | none free: **Ergo** (electric upright, CC0, 191 MB) is closest to fretless; slap only under CC BY-NC-SA (Rickenbacker 4001), so model it or go without |
| Upright bass | done (`builtin:bass`: Upright, Bowed) | **Meatbass** (Karoryfer, CC0, 243 MB: pizzicato 4 layers × 4 round robins, arco 3–5 layers); **Sneakybass** (same bass, soft jazz pizzicato, CC0, 324 MB) |
| Drum kit | idea | **Virtuosity Drums** (Versilian + Karoryfer, CC0, 1.17 GB, 6 mics, many articulations) for quality; FreePats' **MuldjordKit** (CC BY 4.0, 157 MB, plain SFZ) as the compact one; Big Rusty Drums (CC0, rock), Naked Drums (CC BY 4.0, 10 round robins). Not usable: AVL, Salamander Drumkit (CC BY-SA), SM Drums (no licence) |
| Electric guitar, clean | idea | **Black And Green Guitars** (Gretsch + Hofner, CC0, 459 MB); **Shinyguitar** (archtop, CC0) |
| Electric guitar, driven | idea | a DI set — **Emilyguitar** (CC0, 98 MB, 4 × 3, direct) or FreePats' FSBS direct (CC0) — through an amp model of our own (or an amp plugin) |
| Acoustic guitar | idea | none good: nylon only as FreePats' weak CC0 set, steel-string none (FreePats' is GPL); a plucked-string model for nylon at best |
| Banjo, ukulele | idea | **ganjo** (6-string guitar-banjo, CC0, 23 MB); FreePats Ukulele (CC0, basic) |
| Mandolin, sitar | idea | none usable; a plucked-string model for mandolin |

### Other General MIDI sounds

| Sound | Status | Source |
|---|---|---|
| Harmonica | next | VCSL's three Hohners (CC0) |
| Accordion | idea | FreePats Button Accordion HN (CC0, one layer) as a stopgap; better modelled (free reeds) |
| Melodica | idea | none found: modelled (a free reed) |
| Steel drums | idea | jlearman.SteelDrum (Unlicense — public domain, though not CC0; 5 layers, 44 MB), or modal synthesis |
| Celesta, music box | idea | none found: modal synthesis (struck bars and tines) |
| Mellotron, Chamberlin | — | none free (the tapes are recordings under copyright); our own strings/flutes/choir through a tape-like effect instead |
| Choir | idea | no multisampled CC0/CC BY choir exists; legato_vocal_tutorial (CC0) is one solo "a" vowel — a formant pad instead |
| "Ethnic" | idea | VCSL: Dan Tranh (koto-like), kalimbas, mbiras, balafon, psaltery; sfzinstruments: erhu, Hungarian zither, cithara barbarica, tagelharpa (all CC0) |
| Organ emulations from FreePats | — | recordings of setBfree: pointless |

## Pipe organ (investigated 2026-12-12)

Wanted: something that sounds like a real pipe organ, stops and all, with the **pedalboard**
emulated — not a GM "church organ" patch.

**Samples.** No free pipe organ with stops sampled one by one has a licence we can use: the
GrandOrgue/Hauptwerk sets are free-of-charge under their own terms, or CC BY-NC-SA
(Virtual-Organs.nl), or sold; Polyphone's "733 pipe organ samples" is of unclear origin. VCSL
(CC0) has a church organ recorded in its room — but as two fixed registrations, Quiet and
Loud, a sample every ~3 semitones (21 per registration), with matching Quiet and Loud pedal
(11 each) and the blower, 145 MB — and a small Renaissance organ (4', 8', Full). Good as a
quick sampled organ and as a reference for a model, not enough for registration.

**A model.** Flue pipes are close to steady harmonic spectra; Aeolus (Fons Adriaensen, 2004;
GPL — not to be read) showed a synthesised organ can convince: an additive synthesiser builds a
wavetable per pipe from a rank's harmonic recipe. Ours would be written from first principles:
- **Ranks** (stops): per pitch a harmonic spectrum (principal, flute, string, reed families;
  footage 16', 8', 4', 2 2/3', 2', mixtures), slightly randomised per pipe (each pipe is its
  own), a speech transient (chiff on flutes and principals, slower speech in big pipes), wind
  noise, a tiny pitch instability; reeds with a sharper attack.
- **Divisions**: Great, Swell (in its box: the expression pedal closes it, a filter plus level),
  Pedal; couplers (Swell to Great, Great to Pedal); tremulant; registrations as presets
  (pistons); stops as on/off switches on the panel (stop tabs).
- **The room is half the sound**: a convolution reverb with a church impulse response.
  OpenAIR (University of York) has church IRs under CC BY 4.0 (St Patrick's Patrington, St
  Mary's Abbey — checked on their pages; the cathedrals' licences still to check). Our DSP
  crate has no reverb yet: a partitioned convolution (real-time safe, IR loaded off-thread)
  would be new, and useful beyond the organ.

**The pedalboard** (32 notes, C1–G3; the Pedal division's 16'/8' stops, a 32' perhaps),
playable three ways, chosen per performance:
1. **Automatic pedal** (Viscount's "AP", Rodgers/Roland's bass coupler, Hammond's Manual
   Bass): the lowest note held on the manual also plays the Pedal stops, below a settable
   key (Hammond: middle B by default); for playing organ with two hands on one keyboard.
2. **Split**: the keyboard's lowest octaves play the Pedal division (the rack's zones already
   split a keyboard; the organ then needs the pedal on a channel or range of its own).
3. **A real pedalboard** (a MIDI pedal unit, or a second keyboard) on its own MIDI channel:
   divisions by channel, as GrandOrgue and Hauptwerk do (e.g. Great 1, Swell 2, Pedal 3).

The expression (swell) pedal goes on a foot controller through MIDI learn, like the
orchestra's Expression.

## Notes

- **Layers and splits are the rack's job**, not an instrument's: piano + strings or a bass
  under a piano are two slots with their MIDI zones (`docs/architecture/core.md`).
- **Modelled where samples can't be had**: electronic and electro-mechanical keyboards
  (clavinet, combo organ, string machine, FM piano) model well and need no download;
  acoustic guitars and voices don't, and wait for good sample sets.
