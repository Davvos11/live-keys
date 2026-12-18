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

## Built

- The master limiter is the output's last stage, after the click: −1 dBFS, 1 ms look-ahead,
  on by default (`docs/architecture/engine.md`, `limiter.rs`). The boost is the gain in front
  of it. With the limiter on, the output can't clip.
- Meters for each slot and the master: peak, RMS, master loudness (LUFS) and gain reduction,
  through atomics (`meter.rs`). The GUI's display state is in `meters.rs`.
- Config: `limiter` (on, boost) and `appearance` (colour scheme, accent), config version 3.

## Open decisions

- **Boost**: a plain drive into the limiter (as built), or a one-knob maximizer that also
  compresses gently as it goes up? What default: 0 (as built), or about +6 dB?
- **Master volume**: stays in front of the limiter (as built, up to +6 dB, so it drives the
  limiter like the boost), or becomes a listening volume after it, capped at 0 dB?
- **Meter style**: pick from the variants (a separate mock-up page), probably several,
  chosen in a Settings → Appearance tab that also holds the colour scheme and accent.
- How the slot compressor the developer uses on the piano combines with this.
- Whether our own instruments' default levels should be evened out (the strings run hot).
