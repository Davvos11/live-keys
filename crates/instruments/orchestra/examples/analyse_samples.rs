//! Measures samples for an instrument's SFZ: each one's level, and loop points
//! for sustained ones (`loop_start`/`loop_end`, played with `loop_crossfade`):
//! VSCO 2's sustains aren't looped, and run out after 6–20 s.
//!
//! cargo run -p live-keys-orchestra --example analyse_samples --release -- <sample folder> <sample>…
//!
//! Prints `<sample>\t<loudest>\t<loop level>\t<loop_start>\t<loop_end>` per
//! sample, with what the loop's ends differ by and the sample's pitch (as a
//! MIDI note, to check a mapping's `pitch_keycenter`) as a comment: levels in dBFS
//! (mono RMS; the loudest 100 ms, and the loop's whole), positions in frames;
//! the loop fields are empty for a sample too short to loop. A sample's steady
//! part is where its level is within 3 dB of its median (20 ms windows, those
//! within 20 dB of the peak); the loop runs from early in it to late in it, at
//! the pair of points whose level and brightness (the level of the signal's
//! first difference, against the plain level) match best, longer loops
//! preferred — a crossfaded loop hides the jump, but not a step in level or
//! tone that repeats every cycle. The start is then moved to the sample where
//! the audio correlates best with the end's.

use anyhow::{Context, Result};
use std::path::Path;

/// Analysis window: 20 ms at 44.1 kHz.
const HOP: usize = 882;
/// Windows averaged for a point's level and brightness (±100 ms).
const SMOOTH: usize = 5;
/// Frames compared either side of a point when aligning the start.
const ALIGN: usize = 1024;

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let dir = args.next().context("usage: analyse_samples <sample folder> <sample>…")?;
    for sample in args {
        let path = Path::new(&dir).join(&sample);
        let (mono, rate) = read_mono(&path).with_context(|| format!("reading {}", path.display()))?;
        let loudest = loudest(&mono, (0.1 * rate) as usize);
        let pitch = pitch(&mono, rate).map_or("?".to_string(), |note| format!("{note:.1}"));
        match find_loop(&mono, rate) {
            Some(found) => println!(
                "{sample}\t{loudest:.2}\t{:.2}\t{}\t{}\t# pitch {pitch}, {:.1} s, level {:+.2} dB, brightness {:+.2} dB, correlation {:.2}",
                rms_db(&mono[found.start..found.end]),
                found.start,
                found.end,
                (found.end - found.start) as f32 / rate,
                found.level_db,
                found.brightness_db,
                found.correlation
            ),
            None => println!("{sample}\t{loudest:.2}\t\t\t\t# pitch {pitch}"),
        }
    }
    Ok(())
}

/// The pitch of the loudest part after the attack, as a MIDI note: the first
/// strong peak of the normalized difference function (YIN's), 30 Hz–4 kHz.
fn pitch(x: &[f32], rate: f32) -> Option<f32> {
    const N: usize = 4096;
    let window = (0.05 * rate) as usize;
    let start = (0..x.len().saturating_sub(N + window).max(1))
        .step_by(window)
        .skip(2)
        .max_by(|&a, &b| rms_db(&x[a..a + window]).total_cmp(&rms_db(&x[b..b + window])))?;
    let frame = x.get(start..start + 2 * N)?;
    let (min_lag, max_lag) = ((rate / 4000.0) as usize, ((rate / 30.0) as usize).min(N));
    let mut d = vec![0.0f32; max_lag + 1];
    for (lag, value) in d.iter_mut().enumerate().skip(1) {
        *value = (0..N).map(|i| (frame[i] - frame[i + lag]).powi(2)).sum();
    }
    let mut sum = 0.0;
    let normalized: Vec<f32> = (0..=max_lag)
        .map(|lag| {
            if lag == 0 {
                return 1.0;
            }
            sum += d[lag];
            d[lag] * lag as f32 / sum.max(1e-12)
        })
        .collect();
    let mut lag = (min_lag..max_lag).find(|&l| normalized[l] < 0.15)?;
    while lag + 1 < max_lag && normalized[lag + 1] < normalized[lag] {
        lag += 1;
    }
    // Parabolic interpolation around the minimum.
    let (a, b, c) = (normalized[lag - 1], normalized[lag], normalized[lag + 1]);
    let shift = 0.5 * (a - c) / (a - 2.0 * b + c).max(1e-9);
    let frequency = rate / (lag as f32 + shift.clamp(-0.5, 0.5));
    Some(69.0 + 12.0 * (frequency / 440.0).log2())
}

fn rms_db(x: &[f32]) -> f32 {
    db(x.iter().map(|s| s * s).sum::<f32>() / x.len().max(1) as f32)
}

/// The loudest `window` frames' level (dB), in steps of a quarter window.
fn loudest(x: &[f32], window: usize) -> f32 {
    let window = window.min(x.len()).max(1);
    (0..=x.len() - window).step_by((window / 4).max(1)).map(|at| rms_db(&x[at..at + window])).fold(f32::MIN, f32::max)
}

fn read_mono(path: &Path) -> Result<(Vec<f32>, f32)> {
    let mut reader = hound::WavReader::open(path)?;
    let spec = reader.spec();
    let channels = spec.channels as usize;
    let samples: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => reader.samples::<f32>().collect::<Result<_, _>>()?,
        hound::SampleFormat::Int => {
            let scale = 1.0 / (1u64 << (spec.bits_per_sample - 1)) as f32;
            reader.samples::<i32>().map(|s| s.map(|s| s as f32 * scale)).collect::<Result<_, _>>()?
        }
    };
    let mono = samples.chunks(channels).map(|frame| frame.iter().sum::<f32>() / channels as f32).collect();
    Ok((mono, spec.sample_rate as f32))
}

struct Loop {
    start: usize,
    end: usize,
    level_db: f32,
    brightness_db: f32,
    correlation: f32,
}

fn db(power: f32) -> f32 {
    10.0 * power.max(1e-12).log10()
}

fn find_loop(x: &[f32], rate: f32) -> Option<Loop> {
    let windows = x.len() / HOP;
    // Per window: power, and the power of the first difference (brightness).
    let power: Vec<f32> = (0..windows).map(|k| x[k * HOP..(k + 1) * HOP].iter().map(|s| s * s).sum::<f32>() / HOP as f32).collect();
    let diff: Vec<f32> = (0..windows)
        .map(|k| x[k * HOP + 1..(k + 1) * HOP].windows(2).map(|w| (w[1] - w[0]).powi(2)).sum::<f32>() / HOP as f32)
        .collect();
    // The steady level: the median of what sounds (within 20 dB of the peak), so
    // an accented attack (tremolo's) doesn't count as the level.
    let peak = db(power.iter().copied().fold(0.0, f32::max));
    let mut sounding: Vec<f32> = power.iter().map(|&p| db(p)).filter(|&d| d >= peak - 20.0).collect();
    sounding.sort_by(f32::total_cmp);
    let median = *sounding.get(sounding.len() / 2)?;
    let steady = |k: usize| (db(power[k]) - median).abs() <= 3.0;
    let first = (0..windows).find(|&k| steady(k))?;
    let last = (0..windows).rev().find(|&k| steady(k))?;
    let per_second = rate / HOP as f32;
    // Past the attack's settling, and with room for averaging either side.
    let begin = (first + (0.3 * per_second) as usize).max(SMOOTH);
    let finish = last.saturating_sub((0.15 * per_second) as usize).min(windows.saturating_sub(SMOOTH + 1));
    if finish <= begin || ((finish - begin) as f32) < 1.5 * per_second {
        return None;
    }
    let body = finish - begin;
    let average = |v: &[f32], k: usize| v[k - SMOOTH..=k + SMOOTH].iter().sum::<f32>() / (2 * SMOOTH + 1) as f32;
    let level = |k: usize| db(average(&power, k));
    let brightness = |k: usize| db(average(&diff, k)) - level(k);
    let starts = begin..=begin + body * 35 / 100;
    let ends = finish - body / 4..=finish;
    let mut best: Option<(f32, usize, usize)> = None;
    for s in starts {
        for e in ends.clone() {
            let cost = 3.0 * (level(s) - level(e)).abs() + (brightness(s) - brightness(e)).abs()
                - 0.5 * (e - s) as f32 / body as f32;
            if best.is_none_or(|(c, _, _)| cost < c) {
                best = Some((cost, s, e));
            }
        }
    }
    let (_, s, e) = best?;
    let end = e * HOP + HOP / 2;
    let rough = s * HOP + HOP / 2;
    // The start whose surroundings correlate best with the end's.
    let around = |at: usize| &x[at - ALIGN..at + ALIGN];
    let target = around(end);
    let mut aligned = (f32::MIN, rough);
    for start in rough - HOP / 2..rough + HOP / 2 {
        let candidate = around(start);
        let dot: f32 = target.iter().zip(candidate).map(|(a, b)| a * b).sum();
        let norm = (target.iter().map(|a| a * a).sum::<f32>() * candidate.iter().map(|b| b * b).sum::<f32>()).sqrt();
        let correlation = dot / norm.max(1e-12);
        if correlation > aligned.0 {
            aligned = (correlation, start);
        }
    }
    Some(Loop {
        start: aligned.1,
        end,
        level_db: level(e) - level(s),
        brightness_db: brightness(e) - brightness(s),
        correlation: aligned.0,
    })
}
