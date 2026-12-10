//! The numbers: levels (plain and A-weighted), harmonics, brightness, decay and
//! octave bands, as markdown tables.

use crate::{CHORDS, KEYS, REFERENCE, RATE, Results, Take, VELOCITIES};
use rustfft::{FftPlanner, num_complex::Complex};
use std::fmt::Write;

/// RMS of `signal` between `from` and `to` seconds.
pub fn rms(signal: &[f32], from: f32, to: f32) -> f32 {
    let part = window(signal, from, to);
    (part.iter().map(|x| x * x).sum::<f32>() / part.len().max(1) as f32).sqrt()
}

fn window(signal: &[f32], from: f32, to: f32) -> &[f32] {
    let a = ((from * RATE) as usize).min(signal.len());
    let b = ((to * RATE) as usize).clamp(a, signal.len());
    &signal[a..b]
}

/// A Hann-windowed power spectrum, zero-padded to a power of two, scaled so
/// the bins' sum over positive frequencies is the window's mean square.
pub struct Spectrum {
    pub power: Vec<f32>,
    pub bin_hz: f32,
}

impl Spectrum {
    pub fn new(signal: &[f32], gain: f32, from: f32, to: f32) -> Self {
        Self::padded(signal, gain, from, to, 1024)
    }

    /// As [`Spectrum::new`], zero-padded to at least `size` (finer peaks).
    pub fn padded(signal: &[f32], gain: f32, from: f32, to: f32, size: usize) -> Self {
        let part = window(signal, from, to);
        let n = part.len().next_power_of_two().max(size);
        let len = part.len().max(1) as f32;
        let hann = |i: usize| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / len).cos();
        let mut buf: Vec<Complex<f32>> = (0..n)
            .map(|i| Complex::new(part.get(i).map_or(0.0, |x| x * gain * hann(i)), 0.0))
            .collect();
        FftPlanner::new().plan_fft_forward(n).process(&mut buf);
        let w2: f32 = (0..part.len()).map(|i| hann(i).powi(2)).sum::<f32>().max(1e-9);
        let scale = 2.0 / (n as f32 * w2);
        let power = buf[..n / 2].iter().map(|c| c.norm_sqr() * scale).collect();
        Self { power, bin_hz: RATE / n as f32 }
    }

    fn bin(&self, hz: f32) -> usize {
        ((hz / self.bin_hz).round() as usize).min(self.power.len() - 1)
    }

    /// Mean square between two frequencies, each bin weighted by `weight(f)`.
    fn band(&self, lo: f32, hi: f32, weight: impl Fn(f32) -> f32) -> f32 {
        (self.bin(lo).max(1)..=self.bin(hi)).map(|k| self.power[k] * weight(k as f32 * self.bin_hz)).sum()
    }

    /// The strongest peak within a quarter-tone of `hz`, as a mean square
    /// (a Hann window spreads a sinusoid over ~3 bins).
    fn peak(&self, hz: f32) -> f32 {
        let (lo, hi) = (self.bin(hz * 0.9715), self.bin(hz * 1.0293));
        let k = (lo..=hi.max(lo)).max_by(|&a, &b| self.power[a].total_cmp(&self.power[b])).unwrap_or(lo);
        self.power[k.saturating_sub(1)..=(k + 1).min(self.power.len() - 1)].iter().sum()
    }
}

/// The A-weighting curve as a power gain.
fn a_weight(f: f32) -> f32 {
    let f2 = f * f;
    let ra = 12194.0f32.powi(2) * f2 * f2
        / ((f2 + 20.6f32.powi(2)) * ((f2 + 107.7f32.powi(2)) * (f2 + 737.9f32.powi(2))).sqrt() * (f2 + 12194.0f32.powi(2)));
    (ra * 1.2589).powi(2) // +2.0 dB: 0 dB at 1 kHz
}

fn db(power: f32) -> f32 {
    10.0 * power.max(1e-20).log10()
}

fn f0(key: u8) -> f32 {
    440.0 * 2f32.powf((key as f32 - 69.0) / 12.0)
}

fn note_name(key: u8) -> String {
    const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    format!("{}{}", NAMES[key as usize % 12], key as i32 / 12 - 1)
}

/// The windows measured: the attack and early tone, and later on.
const EARLY: (f32, f32) = (0.0, 0.5);
const TONE: (f32, f32) = (0.05, 0.45);
const LATE: (f32, f32) = (1.0, 2.0);
/// The strike: where a bell or tonebar transient lives.
const ATTACK: (f32, f32) = (0.0, 0.06);
/// Where the inharmonic energy is measured: the strike, just after, later.
const INHARMONIC_WINDOWS: [(f32, f32); 3] = [(0.0, 0.03), (0.03, 0.1), (0.1, 0.3)];

/// The attack's strongest peaks above the fundamental (ratio × f0 @ dB against
/// it), harmonic ones in bold, and the energy away from every harmonic.
fn attack_partials(take: &Take, gain: f32, key: u8) -> String {
    let s = Spectrum::padded(&take.signal, gain, ATTACK.0, ATTACK.1, 1 << 15);
    let f0 = f0(key);
    let fundamental = s.peak(f0).max(1e-20);
    // Near a harmonic: within 3 %, or within a window's main lobe (a Hann
    // window of T seconds spreads a sinusoid ±2/T), so a strong harmonic's
    // skirt doesn't count as inharmonic.
    let near_harmonic = |f: f32, seconds: f32| {
        let n = (f / f0).round().max(1.0);
        (f - n * f0).abs() < (0.03 * n * f0).max(2.0 / seconds)
    };
    let harmonic = |f: f32| near_harmonic(f, ATTACK.1 - ATTACK.0);
    let lo = s.bin(f0 * 1.5).max(1);
    let hi = s.bin(20000.0f32.min(RATE * 0.45));
    let mut peaks: Vec<(f32, f32)> = (lo..hi)
        .filter(|&k| s.power[k] > s.power[k - 1] && s.power[k] >= s.power[k + 1])
        .map(|k| (k as f32 * s.bin_hz, s.power[k - 1] + s.power[k] + s.power[k + 1]))
        .filter(|&(_, p)| p > fundamental * 1e-6)
        .collect();
    peaks.sort_by(|a, b| b.1.total_cmp(&a.1));
    peaks.truncate(6);
    peaks.sort_by(|a, b| a.0.total_cmp(&b.0));
    let list: Vec<String> = peaks
        .iter()
        .map(|&(f, p)| {
            let text = format!("{:.2}@{:.0}", f / f0, db(p / fundamental));
            if harmonic(f) { format!("**{text}**") } else { text }
        })
        .collect();
    // The energy away from every harmonic over time, against the attack's
    // fundamental: how loud the bell is and how long it rings.
    let inharmonic: Vec<String> = INHARMONIC_WINDOWS
        .iter()
        .map(|&(from, to)| {
            let w = Spectrum::padded(&take.signal, gain, from, to, 1 << 15);
            let (lo, hi) = (w.bin(f0 * 1.5).max(1), w.bin(20000.0f32.min(RATE * 0.45)));
            let energy: f32 = (lo..hi).filter(|&k| !near_harmonic(k as f32 * w.bin_hz, to - from)).map(|k| w.power[k]).sum();
            format!("{:.0}", db(energy / fundamental))
        })
        .collect();
    format!("{} · inh {}", list.join(" "), inharmonic.join("/"))
}

struct NoteStats {
    rms_db: f32,
    a_db: f32,
    late_db: f32,
    /// H1…H8 in dB against the window's total.
    harmonics: [f32; 8],
    centroid: f32,
    /// Seconds from the loudest 20 ms to 20 dB below it (None: not within the hold).
    decay20: Option<f32>,
}

fn stats(take: &Take, gain: f32, key: u8) -> NoteStats {
    let early = Spectrum::new(&take.signal, gain, EARLY.0, EARLY.1);
    let tone = Spectrum::new(&take.signal, gain, TONE.0, TONE.1);
    let total = tone.band(20.0, 20000.0, |_| 1.0);
    let mut harmonics = [f32::NAN; 8];
    for (h, level) in harmonics.iter_mut().enumerate() {
        let f = f0(key) * (h + 1) as f32;
        if f < RATE * 0.45 {
            *level = db(tone.peak(f) / total);
        }
    }
    let centroid = (tone.bin(20.0)..=tone.bin(16000.0)).map(|k| k as f32 * tone.bin_hz * tone.power[k]).sum::<f32>()
        / tone.band(20.0, 16000.0, |_| 1.0).max(1e-20);
    let frame = (RATE * 0.02) as usize;
    let levels: Vec<f32> = take.signal[..((take.hold * RATE) as usize).min(take.signal.len())]
        .chunks(frame)
        .map(|c| c.iter().map(|x| x * x).sum::<f32>() / c.len() as f32)
        .collect();
    let (peak_at, peak) = levels.iter().enumerate().fold((0, 0.0f32), |m, (i, &l)| if l > m.1 { (i, l) } else { m });
    let decay20 = levels[peak_at..].iter().position(|&l| l < peak * 0.01).map(|i| i as f32 * 0.02);
    NoteStats {
        rms_db: db(early.band(20.0, 20000.0, |_| 1.0)),
        a_db: db(early.band(20.0, 20000.0, a_weight)),
        late_db: db(rms(&take.signal, LATE.0, LATE.1).powi(2) * gain * gain),
        harmonics,
        centroid,
        decay20,
    }
}

fn signed(x: f32) -> String {
    if x.is_nan() { "–".into() } else { format!("{x:+.0}") }
}

pub fn report(out: &mut String, results: &[Results]) -> std::fmt::Result {
    // stats[instrument][velocity][key]
    let all: Vec<Vec<Vec<NoteStats>>> = results
        .iter()
        .map(|r| {
            VELOCITIES
                .iter()
                .enumerate()
                .map(|(v, _)| KEYS.iter().enumerate().map(|(k, &key)| stats(&r.notes[v][k], r.gain, key)).collect())
                .collect()
        })
        .collect();
    let v_ref = VELOCITIES.iter().position(|&v| v == REFERENCE.1).unwrap();
    let k_ref = KEYS.iter().position(|&k| k == REFERENCE.0).unwrap();

    let header = |out: &mut String, first: &str| -> std::fmt::Result {
        write!(out, "| {first} |")?;
        for r in results {
            write!(out, " {} |", r.label)?;
        }
        writeln!(out)?;
        write!(out, "|---|")?;
        for _ in results {
            write!(out, "---|")?;
        }
        writeln!(out)
    };

    for (title, pick) in [
        ("Level, first 0.5 s (dB against C4 v80; v40 / v80 / v120)", 0),
        ("A-weighted level, first 0.5 s (dB(A) against C4 v80's; v40 / v80 / v120) — roughly how loud it sounds", 1),
    ] {
        writeln!(out, "## {title}\n")?;
        header(out, "key")?;
        for (k, &key) in KEYS.iter().enumerate() {
            write!(out, "| {} |", note_name(key))?;
            for stats in &all {
                let value = |s: &NoteStats| if pick == 0 { s.rms_db } else { s.a_db };
                let reference = value(&stats[v_ref][k_ref]);
                let cells: Vec<String> = (0..VELOCITIES.len()).map(|v| signed(value(&stats[v][k]) - reference)).collect();
                write!(out, " {} |", cells.join(" / "))?;
            }
            writeln!(out)?;
        }
        writeln!(out)?;
    }

    for v in [v_ref, VELOCITIES.len() - 1] {
        writeln!(
            out,
            "## Harmonics at v{} ({:.2}–{:.2} s; H1…H8 in dB against the note's whole level), centroid as × f0\n",
            VELOCITIES[v], TONE.0, TONE.1
        )?;
        header(out, "key")?;
        for (k, &key) in KEYS.iter().enumerate() {
            write!(out, "| {} |", note_name(key))?;
            for stats in &all {
                let s = &stats[v][k];
                let h: Vec<String> = s.harmonics.iter().map(|&x| signed(x)).collect();
                write!(out, " {} · {:.1}× |", h.join(" "), s.centroid / f0(key))?;
            }
            writeln!(out)?;
        }
        writeln!(out)?;
    }

    writeln!(out, "## Decay at v80: seconds to −20 dB · level at 1–2 s against the first 0.5 s\n")?;
    header(out, "key")?;
    for (k, &key) in KEYS.iter().enumerate() {
        write!(out, "| {} |", note_name(key))?;
        for stats in &all {
            let s = &stats[v_ref][k];
            let decay = s.decay20.map_or(">2.5".to_string(), |t| format!("{t:.2}"));
            write!(out, " {decay} · {} |", signed(s.late_db - s.rms_db))?;
        }
        writeln!(out)?;
    }
    writeln!(out)?;

    writeln!(
        out,
        "## Attack partials from C4 up ({:.0}–{:.0} ms): the strongest peaks above f0 as ratio×f0 @ dB against the fundamental; harmonic ones in bold, then the energy away from every harmonic at 0–30 / 30–100 / 100–300 ms (dB against the attack's fundamental)\n",
        ATTACK.0 * 1000.0,
        ATTACK.1 * 1000.0
    )?;
    for v in [v_ref, VELOCITIES.len() - 1] {
        writeln!(out, "**v{}**\n", VELOCITIES[v])?;
        header(out, "key")?;
        for (k, &key) in KEYS.iter().enumerate().filter(|(_, k)| **k >= 60) {
            write!(out, "| {} |", note_name(key))?;
            for r in results {
                write!(out, " {} |", attack_partials(&r.notes[v][k], r.gain, key))?;
            }
            writeln!(out)?;
        }
        writeln!(out)?;
    }

    let (loud, soft, at) = crate::RESTRIKE;
    writeln!(
        out,
        "## Re-strike: v{loud} with the pedal down, the same key again at v{soft} {at:.1} s later — the level just before, just after (+0–0.1 s) and later (+0.2–0.5 s), each against the loud note left alone (dB; below 0, the soft strike cut the loud note)\n"
    )?;
    header(out, "key")?;
    for (k, &key) in crate::RESTRIKE_KEYS.iter().enumerate() {
        write!(out, "| {} |", note_name(key))?;
        for r in results {
            let (alone, again) = &r.restrikes[k];
            let change = |from: f32, to: f32| signed(20.0 * (rms(&again.signal, from, to) / rms(&alone.signal, from, to).max(1e-12)).log10());
            write!(out, " {} / {} / {} |", change(at - 0.1, at - 0.01), change(at, at + 0.1), change(at + 0.2, at + 0.5))?;
        }
        writeln!(out)?;
    }
    writeln!(out)?;

    const BANDS: [f32; 10] = [31.5, 63.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];
    writeln!(
        out,
        "## Chords at v{}: level, A-weighted (dB against C4 v80), centroid, octave bands 31.5 Hz…16 kHz (dB, 0.05–1 s)\n",
        crate::CHORD_VELOCITY
    )?;
    for (c, (name, _)) in CHORDS.iter().enumerate() {
        writeln!(out, "**{name}**\n")?;
        writeln!(out, "| instrument | level | dB(A) | centroid | 31 | 63 | 125 | 250 | 500 | 1k | 2k | 4k | 8k | 16k |")?;
        writeln!(out, "|---|---|---|---|---|---|---|---|---|---|---|---|---|---|")?;
        for (r, stats) in results.iter().zip(&all) {
            let take = &r.chords[c];
            let reference = &stats[v_ref][k_ref];
            let early = Spectrum::new(&take.signal, r.gain, EARLY.0, EARLY.1);
            let s = Spectrum::new(&take.signal, r.gain, 0.05, 1.0);
            let centroid = (s.bin(20.0)..=s.bin(16000.0)).map(|k| k as f32 * s.bin_hz * s.power[k]).sum::<f32>()
                / s.band(20.0, 16000.0, |_| 1.0).max(1e-20);
            write!(
                out,
                "| {} | {} | {} | {:.0} Hz |",
                r.label,
                signed(db(early.band(20.0, 20000.0, |_| 1.0)) - reference.rms_db),
                signed(db(early.band(20.0, 20000.0, a_weight)) - reference.a_db),
                centroid
            )?;
            for fc in BANDS {
                let lo = fc / std::f32::consts::SQRT_2;
                write!(out, " {} |", signed(db(s.band(lo, (fc * std::f32::consts::SQRT_2).min(RATE * 0.49), |_| 1.0))))?;
            }
            writeln!(out)?;
        }
        writeln!(out)?;
    }
    Ok(())
}
