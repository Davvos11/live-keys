//! Spectrograms, one strip per instrument stacked top to bottom in the order
//! given: a log-frequency axis (faint lines at every C), each instrument
//! normalised by its own reference note so their colours compare.

use crate::{KEYS, RATE, Results, Take};
use anyhow::Result;
use rustfft::{FftPlanner, num_complex::Complex};
use std::path::Path;

const FFT: usize = 4096;
const HEIGHT: usize = 360;
/// dB range shown: a sinusoid of the reference note's RMS sits near 0.
const FLOOR_DB: f32 = -80.0;
const TOP_DB: f32 = 0.0;

#[derive(Clone, Copy)]
enum Pick {
    Notes(u8),
    Bass(u8),
    Chords,
}

struct View {
    lo_hz: f32,
    hi_hz: f32,
    hop: usize,
}

/// Writes the images; returns (title, file name) of each.
pub fn write_all(dir: &Path, results: &[Results]) -> Result<Vec<(String, String)>> {
    let full = View { lo_hz: 25.0, hi_hz: 16000.0, hop: 960 };
    let bass = View { lo_hz: 25.0, hi_hz: 4000.0, hop: 480 };
    let mut images = Vec::new();
    for (title, file, view, pick) in [
        ("Single notes at v80, E1 to E7 (first 1.5 s of each)", "notes-v80.png", &full, Pick::Notes(80)),
        ("Single notes at v120", "notes-v120.png", &full, Pick::Notes(120)),
        ("The bass at v80, E1 to E3, 25 Hz–4 kHz (2.5 s held, then released)", "bass-v80.png", &bass, Pick::Bass(80)),
        ("The bass at v120", "bass-v120.png", &bass, Pick::Bass(120)),
        ("Chords, low to high (held 3 s)", "chords.png", &full, Pick::Chords),
    ] {
        let strips: Vec<Strip> = results.iter().map(|r| strip(&takes(r, pick), r.gain, view)).collect();
        write_png(&dir.join(file), &strips)?;
        images.push((title.to_string(), file.to_string()));
    }
    Ok(images)
}

fn takes(r: &Results, pick: Pick) -> Vec<(&Take, f32)> {
    match pick {
        Pick::Notes(v) => KEYS.iter().map(|&k| (r.note(k, v), 1.5)).collect(),
        Pick::Bass(v) => KEYS.iter().filter(|&&k| k <= 52).map(|&k| (r.note(k, v), 3.2)).collect(),
        Pick::Chords => r.chords.iter().map(|t| (t, 4.0)).collect(),
    }
}

/// RGB rows.
struct Strip {
    width: usize,
    pixels: Vec<[u8; 3]>,
}

fn strip(takes: &[(&Take, f32)], gain: f32, view: &View) -> Strip {
    let hann: Vec<f32> =
        (0..FFT).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / FFT as f32).cos()).collect();
    let w2: f32 = hann.iter().map(|w| w * w).sum();
    let fft = FftPlanner::new().plan_fft_forward(FFT);
    let bin_hz = RATE / FFT as f32;
    // Each row's bin range (log frequency, top = high).
    let rows: Vec<(f32, f32)> = (0..HEIGHT)
        .map(|y| {
            let at = |y: f32| view.lo_hz * (view.hi_hz / view.lo_hz).powf(1.0 - y / HEIGHT as f32);
            (at(y as f32 + 1.0) / bin_hz, at(y as f32) / bin_hz)
        })
        .collect();
    let c_rows: Vec<usize> = (0..10)
        .map(|o| 32.703 * 2f32.powi(o))
        .filter(|&f| f > view.lo_hz && f < view.hi_hz)
        .map(|f| ((1.0 - (f / view.lo_hz).ln() / (view.hi_hz / view.lo_hz).ln()) * HEIGHT as f32) as usize)
        .collect();

    let mut columns: Vec<Option<Vec<f32>>> = Vec::new();
    let mut buf = vec![Complex::new(0.0f32, 0.0); FFT];
    for (take, seconds) in takes {
        let len = ((seconds * RATE) as usize).min(take.signal.len());
        let mut at = 0;
        while at < len {
            for (i, (b, w)) in buf.iter_mut().zip(&hann).enumerate() {
                // Centred on `at`.
                let x = (at + i).checked_sub(FFT / 2).and_then(|j| take.signal.get(j)).copied().unwrap_or(0.0);
                *b = Complex::new(x * gain * w, 0.0);
            }
            fft.process(&mut buf);
            let power: Vec<f32> = buf[..FFT / 2].iter().map(|c| c.norm_sqr() * 2.0 / (FFT as f32 * w2)).collect();
            let column = rows
                .iter()
                .map(|&(lo, hi)| {
                    let (a, b) = (lo.floor() as usize, (hi.ceil() as usize).min(FFT / 2 - 1));
                    if b > a + 1 {
                        power[a..=b].iter().copied().fold(0.0, f32::max)
                    } else {
                        let k = (lo + hi) / 2.0;
                        let (i, t) = (k.floor() as usize, k.fract());
                        power[i] * (1.0 - t) + power[(i + 1).min(FFT / 2 - 1)] * t
                    }
                })
                .collect();
            columns.push(Some(column));
            at += view.hop;
        }
        columns.push(None);
    }
    let width = columns.len();
    let mut pixels = vec![[0u8; 3]; width * HEIGHT];
    for (x, column) in columns.iter().enumerate() {
        for y in 0..HEIGHT {
            pixels[y * width + x] = match column {
                None => [255, 255, 255],
                Some(c) => {
                    let level = ((10.0 * c[y].max(1e-20).log10() - FLOOR_DB) / (TOP_DB - FLOOR_DB)).clamp(0.0, 1.0);
                    let rgb = colour(level);
                    if c_rows.contains(&y) { rgb.map(|v| v / 2 + 60) } else { rgb }
                }
            };
        }
    }
    Strip { width, pixels }
}

/// A magma-like ramp.
fn colour(t: f32) -> [u8; 3] {
    const STOPS: [[f32; 3]; 5] = [[0.0, 0.0, 4.0], [80.0, 18.0, 123.0], [183.0, 55.0, 121.0], [252.0, 137.0, 97.0], [252.0, 253.0, 191.0]];
    let x = t * 4.0;
    let i = (x.floor() as usize).min(3);
    let f = x - i as f32;
    std::array::from_fn(|c| (STOPS[i][c] * (1.0 - f) + STOPS[i + 1][c] * f) as u8)
}

fn write_png(path: &Path, strips: &[Strip]) -> Result<()> {
    const GAP: usize = 6;
    let width = strips.iter().map(|s| s.width).max().unwrap_or(1);
    let height = strips.len() * (HEIGHT + GAP) - GAP;
    let mut data = vec![255u8; width * height * 3];
    for (i, s) in strips.iter().enumerate() {
        for y in 0..HEIGHT {
            for x in 0..s.width {
                let at = ((i * (HEIGHT + GAP) + y) * width + x) * 3;
                data[at..at + 3].copy_from_slice(&s.pixels[y * s.width + x]);
            }
        }
    }
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(path)?), width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(&data)?;
    Ok(())
}
