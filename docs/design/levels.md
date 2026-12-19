# Levels, metering and the master limiter

Why live-keys sounded much quieter than a browser, and what was built for it. Measured
2026-12-18.

## Measurements

Loudness is integrated (EBU R128, `ffmpeg -af ebur128=peak=true`), peaks are true peaks.

**YouTube** in Firefox (Ubuntu Studio VM, player at 100 %): YouTube turns loud music down to
its own −14 dB target (`getStatsForNerds().volume`, e.g. "100%/56% (cont. −8.9 dB)"), so
what plays is about **−14 to −16 LUFS** (quieter songs −19 to −20), peaks around **−4 dBFS**.
Mastering has squeezed that music to about 10 dB between peak and loudness. The player's
volume slider is linear in amplitude: 10 % is −20 dB.

**live-keys**: a fixed pop accompaniment (8 bars of eighth-note chords at velocity 55–80,
then 8 bars at 90–118 with octaves and pedal) through the CLI, at unity gain, before the
limiter existed:

| Instrument | mf | mf peak | f/ff | f/ff peak |
|---|---|---|---|---|
| Built-in piano | −21 LUFS | −5.5 dBFS | −10.7 LUFS | +3.6 dBFS |
| Built-in e-piano | −19 | −7.1 | −9 | +1.8 |
| Built-in strings | −6 | +6.1 | −2 | +9.5 |
| setBfree | −12.5 | −3.1 | −15 | −4.5 |
| Surge XT (init) | −8 | +1.9 | −7 | +2.8 |

A live piano has about 16 dB between peak and loudness, and 11 dB between mf and ff. Turning
the master down until ff doesn't clip (−6 dB) leaves mf at about −27 LUFS: 13 dB under
YouTube, more when playing softly. That's why YouTube had to go down to about 10 %. Ardour
behaves the same way: it's unmastered audio with headroom, not a bug.

Offline, the piano take through a limiter (−1 dBFS ceiling, 1 ms look-ahead):

| Chain | mf | ff |
|---|---|---|
| Master −6 dB, no limiter | −27 LUFS | −16 LUFS |
| Limiter, no boost | −21 | −10.7 |
| Limiter, +6 dB boost | −15 | −7.6 |
| Limiter, +10 dB boost | −11 | −6.8 |
| Compressor 2.5:1 + limiter, +10 dB | −15.6 | −11.2 |

With about 6 dB of boost a limiter alone brings mf to YouTube's level, at the cost of up to
about 10 dB of limiting on ff attacks. A gentle compressor in front narrows mf↔ff the way
mastering does (11 → 4.5 dB), with less hard limiting.

## Measured on the developer's session

The music machine's session (piano "Clear Pop" → LSP EQ → LSP Compressor, 2.8:1, soft knee,
20 ms attack, +2.7 dB makeup → slot −0.8 dB → master EQ), played in five steps from pp to
ff, loudness per step (LUFS):

| Setup | pp | p | mf | f | ff |
|---|---|---|---|---|---|
| As it was: master −6 dB, no limiter | −28.2 | −24.5 | −21.2 | −18.0 | −16.3 |
| Master 0 dB + limiter | −22.4 | −18.4 | −15.2 | −12.1 | −10.9 |
| … + boost +4 dB | −18.4 | −14.4 | −11.4 | −9.5 | −8.5 |
| … + boost +6 dB | −16.2 | −12.6 | −10.0 | −8.4 | −7.8 |
| … + boost +8 dB | −14.2 | −10.9 | −8.9 | −7.9 | −7.5 |
| … + boost +12 dB | −10.8 | −8.7 | −7.8 | −7.6 | −7.4 |

With the compressor, master 0 dB and the limiter already put mf at YouTube's level while
keeping 11.5 dB between pp and ff; each step of boost takes dynamics away (3.4 dB left at +12).
The compressor's 20 ms attack lets the attacks through, which is what the limiter catches.

## Decided

- Defaults: master 0 dB, limiter on, boost 0 (the "master 0 dB + limiter" row). Boost stays a
  plain drive into the limiter, and the master volume stays in front of it.
- Meter styles, chosen in Settings → Appearance: for slots the LED ring (default), halo, bars,
  edge line and side bars; for the master LED rows, the LED ring (default), halo and bars. The
  master section shows the sound's order: effects, volume, limiter and boost, output meter.
- Clip lights go off by themselves 5 s after the last clip (live, not recording); Settings →
  Appearance offers 2, 5 or 10 s, or until clicked.
- The limiter's look-ahead is a setting, 1–5 ms (default 1), in Settings → Audio, beside the
  delay from key to sound as one number (measured: half the callback size, the device's output
  delay, the look-ahead).

## Built

- The master limiter is the output's last stage, after the click: −1 dBFS, 1 ms look-ahead,
  on by default (`docs/architecture/engine.md`, `limiter.rs`). The boost is the gain in front
  of it. With the limiter on, the output can't clip.
- Meters for each slot and the master: peak, RMS, master loudness (LUFS) and gain reduction,
  through atomics (`meter.rs`). The GUI's display state is in `meters.rs`.
- Config: `limiter` (on, boost) and `appearance` (colour scheme, accent), config version 3;
  the look-ahead and the meter styles, version 4; the clip lights' hold, version 5.

## Open decisions

- Whether our own instruments' default levels should be evened out (the strings run hot).
- The output delay on PipeWire is mostly its buffering (21 ms of 28 ms on the development
  laptop, at 512-frame callbacks): asking cpal for a smaller buffer would cut it.
