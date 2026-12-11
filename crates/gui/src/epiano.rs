//! The electric piano's own window (`ui/epiano_window.slint`): draws its
//! displays from the controls' values with the model's own formulas
//! (`live_keys_epiano::display`), and their live parts from what the running
//! instrument shows on its monitor (`live_keys_epiano::live`).
//!
//! Every curve is SVG path commands in its display's own pixels; the sizes
//! below are the displays' in the `.slint` file.

use crate::{EpianoDrawing, EpianoWindow, ParamRow};
use live_keys_builtin::Monitor;
use live_keys_epiano::display::{self, SHOWN_KEY, Values};
use live_keys_epiano::{COMP, CONTROLS, RELEASE, TREM_DEPTH, TREM_RATE, TREM_TYPE, effects, live};
use slint::{Model, SharedString};
use std::fmt::Write;
use std::sync::Arc;
use std::time::Instant;

/// The soft and hard strikes the hammer's display compares.
const SOFT: f32 = 0.25;
const HARD: f32 = 1.0;
/// The velocity of the envelope's shown note.
const SHOWN_VELOCITY: f32 = 0.8;
/// The envelope's time axis and its note's key-up, seconds.
const ENVELOPE_SECONDS: f32 = 4.0;
const KEY_UP: f32 = 2.4;
/// How long a released note's live drawing takes to fade, seconds.
const FADE: f32 = 0.6;

/// An open window and what it last drew.
pub struct EpianoView {
    pub window: EpianoWindow,
    monitor: Option<Arc<Monitor>>,
    /// The values drawn (empty: nothing yet).
    drawn: Vec<f32>,
    values: Values,
    strikes: f32,
    note: Option<Note>,
    /// The tremolo's phase last seen, and how often it wrapped since the
    /// live cursor last started at the left of its display.
    trem_phase: f32,
    trem_wraps: u32,
    /// The tremolo depth (knob plus wheel) its live curves were drawn at, and
    /// the 200A tremolo's cycle at it (empty: to make).
    trem_depth: f32,
    ldr: Vec<f32>,
}

/// The note the live drawing follows.
struct Note {
    key: u8,
    velocity: f32,
    struck: Instant,
    /// Seconds after the strike its damper fell, once it has.
    released: Option<f32>,
}

impl EpianoView {
    pub fn new(window: EpianoWindow, monitor: Option<Arc<Monitor>>) -> Self {
        let defaults: Vec<f32> = live_keys_epiano::CONTROLS.iter().map(|c| c.default).collect();
        window.set_defaults(slint::ModelRc::new(slint::VecModel::from(defaults)));
        let strikes = monitor.as_ref().map_or(0.0, |m| m.get(live::STRIKES));
        Self { window, monitor, drawn: Vec::new(), values: display::values(&[]), strikes, note: None, trem_phase: 0.0, trem_wraps: 0, trem_depth: -1.0, ldr: Vec::new() }
    }

    /// Redraws the displays if a value changed, and the live parts.
    pub fn tick(&mut self, rows: &impl Model<Data = ParamRow>) {
        let values: Vec<f32> = rows.iter().map(|row| row.value).collect();
        let changed = values != self.drawn;
        if changed {
            self.values = display::values(&values);
            self.window.set_drawing(drawing(&self.values));
            self.drawn = values;
        }
        self.tick_live(changed);
    }

    fn tick_live(&mut self, redraw: bool) {
        let Some(monitor) = self.monitor.clone() else {
            return;
        };
        let get = |index| monitor.get(index);
        let mut live = self.window.get_live();
        let mut note_changed = redraw;
        if get(live::STRIKES) != self.strikes {
            self.strikes = get(live::STRIKES);
            self.note = Some(Note { key: get(live::KEY) as u8, velocity: get(live::VELOCITY), struck: Instant::now(), released: None });
            note_changed = true;
        }
        let v = &self.values;
        let mut fade = 0.0;
        live.playhead = false;
        if let Some(note) = &mut self.note {
            let t = note.struck.elapsed().as_secs_f32();
            if note.released.is_none() && get(live::HELD) < 0.5 {
                note.released = Some(t);
                note_changed = true;
            }
            if note_changed {
                live.strike = curve(STRIKE.points(80).map(|(f, x)| (x, STRIKE.y(display::excitation(v, note.key, note.velocity, f)))));
                let key_up = note.released.unwrap_or(f32::INFINITY);
                live.envelope = curve(ENVELOPE.points(120).map(|(t, x)| {
                    let (tine, _) = display::envelope(v, note.key, note.velocity, key_up, t);
                    (x, ENVELOPE.y(db(tine)))
                }));
            }
            // Gone once its drop has run (or off the axis), then faded.
            let end = match note.released {
                Some(at) => at + v[RELEASE].min(0.5),
                None => ENVELOPE_SECONDS,
            };
            fade = (1.0 - (t - end) / FADE).clamp(0.0, 1.0);
            if fade > 0.0 && t < ENVELOPE_SECONDS {
                let (tine, _) = display::envelope(v, note.key, note.velocity, note.released.unwrap_or(f32::INFINITY), t);
                live.playhead = true;
                live.playhead_x = ENVELOPE.x(t);
                live.playhead_y = ENVELOPE.y(db(tine));
            }
        }
        live.fade = fade;

        // The rest point as the voicing LFO moves it, with its swing band.
        let flux = flux_plot(v);
        let key = self.note.as_ref().map_or(SHOWN_KEY, |n| n.key);
        let rest = display::rest(v, key, get(live::VOICING));
        let (_, full_swing) = display::pickup(v, key);
        live.rest = true;
        live.rest_x = flux.x(rest);
        live.rest_y = flux.y(display::pickup_curve(v, rest));
        live.band_x0 = flux.x(rest - full_swing);
        live.band_x1 = flux.x(rest + full_swing);

        let (swing, offset) = (get(live::SWING), get(live::OFFSET));
        live.swing = swing > 1e-3;
        live.swing_x0 = flux.x(offset - swing);
        live.swing_x1 = flux.x(offset + swing);

        let level = get(live::LEVEL);
        live.level = level > 1e-3;
        live.level_x = DRIVE.x(level);
        live.level_y = DRIVE.y(display::drive_curve(v, level.min(DRIVE.max)));

        // The cursor sweeps the display's second in step with its curves:
        // whole periods since it started, plus the phase; back to the left
        // (at a period's start) once past the second.
        let phase = get(live::TREMOLO);
        if phase < self.trem_phase {
            self.trem_wraps += 1;
        }
        self.trem_phase = phase;
        let rate = v[TREM_RATE].max(0.1);
        if (self.trem_wraps as f32 + phase) / rate >= LFO.max {
            self.trem_wraps = 0;
        }
        live.trem_x = LFO.x((self.trem_wraps as f32 + phase) / rate);
        live.sweep_y = SWEEP.y(get(live::VOICING).abs());
        let depth = get(live::TREMOLO_DEPTH);
        live.trem_depth = depth;
        live.comp_reduction = (get(live::COMPRESSION) / REDUCTION_DB).min(1.0);
        let input = get(live::COMP_INPUT);
        let amount = v[COMP] / 100.0;
        live.comp = amount > 0.0 && input > COMPRESSOR.min;
        live.comp_x = COMPRESSOR.x(input);
        live.comp_y = COMPRESSOR.y(input + effects::compressor_gain_db(amount, input));
        if redraw || (depth - self.trem_depth).abs() > 0.004 {
            self.trem_depth = depth;
            self.ldr.clear();
            live.lfo_left = lfo_curve(v, depth, 0);
            live.lfo_right = lfo_curve(v, depth, 1);
        }
        let [left, right] = tremolo_gains(v, depth, phase, &mut self.ldr);
        live.trem_left = left;
        live.trem_right = right;
        self.window.set_live(live);
    }
}

/// A second of the tremolo's gain on `side` (0 left, 1 right) at `depth`.
fn lfo_curve(v: &Values, depth: f32, side: usize) -> SharedString {
    let mut ldr = Vec::new();
    curve(LFO.points(200).map(|(t, x)| (x, LFO.y(tremolo_gains(v, depth, (t * v[TREM_RATE]).fract(), &mut ldr)[side]))))
}

/// A display's plot: an axis from `min` to `max` (logarithmic or not) across
/// `left..right` px, and a vertical one from `low` (at `bottom` px) to `high`
/// (at `top` px).
struct Plot {
    min: f32,
    max: f32,
    log: bool,
    left: f32,
    right: f32,
    low: f32,
    high: f32,
    bottom: f32,
    top: f32,
}

impl Plot {
    fn x(&self, value: f32) -> f32 {
        let at = if self.log { (value / self.min).ln() / (self.max / self.min).ln() } else { (value - self.min) / (self.max - self.min) };
        self.left + at.clamp(-0.05, 1.05) * (self.right - self.left)
    }

    fn y(&self, value: f32) -> f32 {
        let at = ((value - self.low) / (self.high - self.low)).clamp(0.0, 1.0);
        self.bottom + at * (self.top - self.bottom)
    }

    /// `n + 1` points evenly across the axis: (value, x).
    fn points(&self, n: usize) -> impl Iterator<Item = (f32, f32)> + '_ {
        (0..=n).map(move |i| {
            let at = i as f32 / n as f32;
            let value = if self.log { self.min * (self.max / self.min).powf(at) } else { self.min + at * (self.max - self.min) };
            (value, self.left + at * (self.right - self.left))
        })
    }
}

/// Frequency against excitation (Hammer, 212×150).
const STRIKE: Plot = Plot { min: 100.0, max: 8000.0, log: true, left: 8.0, right: 204.0, low: 0.0, high: 1.0, bottom: 126.0, top: 14.0 };
/// Seconds against dB (Tine, 212×150).
const ENVELOPE: Plot = Plot { min: 0.0, max: ENVELOPE_SECONDS, log: false, left: 6.0, right: 206.0, low: -60.0, high: 0.0, bottom: 130.0, top: 14.0 };
/// The tine's offset (pickup widths) against flux, or the reed's (the comb's
/// half-thickness) against capacitance (Pickup, 212×150).
fn flux_plot(v: &Values) -> Plot {
    let span = display::pickup_span(v);
    Plot { min: -span, max: span, log: false, left: 6.0, right: 206.0, low: 0.0, high: 1.0, bottom: 130.0, top: 20.0 }
}
/// The preamp's input against its output (Amp, 104×104).
const DRIVE: Plot = Plot { min: -0.6, max: 0.6, log: false, left: 4.0, right: 100.0, low: -0.6, high: 0.6, bottom: 100.0, top: 4.0 };
/// Frequency against dB (Amp, 104×104): 3 px per dB, as the handles drag.
const TONE: Plot = Plot { min: 30.0, max: 16000.0, log: true, left: 4.0, right: 100.0, low: -16.0, high: 16.0, bottom: 100.0, top: 4.0 };
/// Two seconds of the voicing's distance off-centre (Sweep, 110×92): centred
/// (hollow) at the top.
const SWEEP: Plot = Plot { min: 0.0, max: 2.0, log: false, left: 4.0, right: 94.0, low: 0.0, high: 1.6, bottom: 14.0, top: 82.0 };
/// A second of the tremolo's gains (Tremolo, 190×92).
const LFO: Plot = Plot { min: 0.0, max: 1.0, log: false, left: 6.0, right: 184.0, low: 0.0, high: 1.0, bottom: 82.0, top: 10.0 };
/// The compressor's input against its output, dB (Compressor, 92×92; the
/// same scale both ways, so unity is the diagonal).
const COMPRESSOR: Plot = Plot { min: -42.0, max: 6.0, log: false, left: 4.0, right: 88.0, low: -42.0, high: 6.0, bottom: 88.0, top: 4.0 };
/// The gain-reduction meter's full scale, dB.
const REDUCTION_DB: f32 = 24.0;

/// Everything drawn from the controls' values.
fn drawing(v: &Values) -> EpianoDrawing {
    let key = SHOWN_KEY;
    // Hammer.
    let strike = |velocity| curve(STRIKE.points(80).map(|(f, x)| (x, STRIKE.y(display::excitation(v, key, velocity, f)))));
    let mut partial_lines = String::new();
    let mut partial_dots = String::new();
    for f in display::partials(v, key) {
        if f > STRIKE.max {
            continue;
        }
        let x = STRIKE.x(f);
        let _ = write!(partial_lines, "M {x:.1} {:.1} L {x:.1} {:.1} ", STRIKE.top, STRIKE.bottom);
        circle(&mut partial_dots, x, STRIKE.y(display::excitation(v, key, HARD, f)), 3.0);
    }
    // The force of a soft and a hard strike: the push over the contact time
    // with the impact's sharp edge on it, of equal areas (the hard push's peak
    // near the top).
    let (soft_push, hard_push) = (display::contact_time(v, key, SOFT), display::contact_time(v, key, HARD));
    let (soft_edge, hard_edge) = (display::impact_time(v, key, SOFT), display::impact_time(v, key, HARD));
    let pulse = |push: f32, edge: f32| {
        let (left, right, base, top) = (8.0, 104.0, 46.0, 10.0);
        let span = 2.5e-3;
        let gauss = |t: f32, len: f32| {
            let z = (t - len / 2.0) / (0.2 * len);
            if t <= len { (-0.5 * z * z).exp() } else { 0.0 }
        };
        let points = (0..=80).map(|i| {
            let t = i as f32 / 80.0 * span;
            let force = 0.7 * hard_push / push * gauss(t, push) + 0.3 * hard_edge / edge * gauss(t, edge);
            (left + t / span * (right - left), base - force.min(1.1) * (base - top))
        });
        curve(points)
    };

    // Tine.
    let envelope = |part: fn((f32, f32)) -> f32| {
        ENVELOPE.points(120).map(move |(t, x)| (x, ENVELOPE.y(db(part(display::envelope(v, key, SHOWN_VELOCITY, KEY_UP, t))))))
    };
    let env_tine = curve(envelope(|(tine, _)| tine));
    let env_area = format!("{} L {:.1} {:.1} L {:.1} {:.1} Z", env_tine, ENVELOPE.right, ENVELOPE.bottom, ENVELOPE.left, ENVELOPE.bottom);
    let env_bell = curve(envelope(|(_, bell)| bell));
    let (at_key_up, _) = display::envelope(v, key, SHOWN_VELOCITY, KEY_UP, KEY_UP);
    let release_at = (KEY_UP + v[RELEASE]).min(ENVELOPE_SECONDS);
    let (at_release, _) = display::envelope(v, key, SHOWN_VELOCITY, KEY_UP, release_at);
    let mut key_bars = String::new();
    let mut key_dots = String::new();
    let (mut key_swing, mut key_bell) = (Vec::new(), Vec::new());
    let keys = 21u8..=108;
    let step = 208.0 / keys.len() as f32;
    for (i, k) in keys.enumerate() {
        let x = 2.0 + i as f32 * step;
        let decay = display::key_decay(v, k);
        let height = 4.0 + 32.0 * ((decay / 0.4).ln() / (60.0f32 / 0.4).ln()).clamp(0.0, 1.0);
        let _ = write!(key_bars, "M {x:.1} 46 L {:.1} 46 L {:.1} {:.1} L {x:.1} {:.1} Z ", x + step * 0.7, x + step * 0.7, 46.0 - height, 46.0 - height);
        let y = 6.0 - display::key_detune(v, k) * 0.7;
        let _ = write!(key_dots, "M {x:.1} {y:.1} L {:.1} {y:.1} L {:.1} {:.1} L {x:.1} {:.1} Z ", x + 1.6, x + 1.6, y + 1.6, y + 1.6);
        // Full-velocity swing (0–3 pickup widths) and the bell's weight (0–1.6).
        let middle = x + step * 0.35;
        key_swing.push((middle, 46.0 - 38.0 * (display::pickup(v, k).1 / 3.0).min(1.0)));
        key_bell.push((middle, 46.0 - 38.0 * (display::key_bell_weight(v, k) / 1.6).min(1.0)));
    }

    // Pickup.
    let plot = flux_plot(v);
    let (rest, swing) = display::pickup(v, key);
    let flux = curve(plot.points(120).map(|(y, x)| (x, plot.y(display::pickup_curve(v, y)))));
    let wave = display::pickup_output(v, rest, swing, 100);
    let output = curve((0..=200).map(|i| (6.0 + i as f32, 26.0 - 20.0 * wave[i % 100])));

    // Amp.
    let drive = curve(DRIVE.points(60).map(|(input, x)| (x, DRIVE.y(display::drive_curve(v, input)))));
    let tone = curve(TONE.points(60).map(|(f, x)| (x, TONE.y(display::tone(v, f)))));
    let cabinet = curve(TONE.points(60).map(|(f, x)| (x, TONE.y(display::cabinet(v, f)))));
    let mid_hz = display::mid_hz(v);
    let mut fan = String::new();
    for k in (21u8..=108).step_by(4) {
        let bottom = 6.0 + (k - 21) as f32 / 87.0 * 200.0;
        let top = 106.0 + display::pan(v, k) * 96.0;
        let _ = write!(fan, "M {bottom:.1} 66 L {top:.1} 14 ");
    }

    EpianoDrawing {
        strike_soft: strike(SOFT),
        strike_hard: strike(HARD),
        partial_lines: partial_lines.into(),
        partial_dots: partial_dots.into(),
        contact_soft: pulse(soft_push, soft_edge),
        contact_hard: pulse(hard_push, hard_edge),
        contact_text: format!("push {:.1} · {:.1} ms\nedge {:.1} · {:.1} ms", soft_push * 1000.0, hard_push * 1000.0, soft_edge * 1000.0, hard_edge * 1000.0).into(),
        env_tine,
        env_area: env_area.into(),
        env_bell,
        key_up_x: ENVELOPE.x(KEY_UP),
        decay_x: ENVELOPE.x(KEY_UP),
        decay_y: ENVELOPE.y(db(at_key_up)),
        release_x: ENVELOPE.x(release_at),
        release_y: ENVELOPE.y(db(at_release)),
        key_bars: key_bars.into(),
        key_dots: key_dots.into(),
        key_swing: curve(key_swing.into_iter()),
        key_bell: curve(key_bell.into_iter()),
        flux,
        band_x0: plot.x(rest - swing),
        band_x1: plot.x(rest + swing),
        rest_x: plot.x(rest),
        rest_y: plot.y(display::pickup_curve(v, rest)),
        axis_x: plot.x(0.0),
        output,
        drive,
        tone,
        cabinet,
        mid_x: TONE.x(mid_hz),
        mid_y: TONE.y(display::tone(v, mid_hz)),
        bass_x: TONE.x(50.0),
        bass_y: TONE.y(display::tone(v, 50.0)),
        treble_x: TONE.x(8000.0),
        treble_y: TONE.y(display::tone(v, 8000.0)),
        fan: fan.into(),
        comp: curve(COMPRESSOR.points(96).map(|(l, x)| (x, COMPRESSOR.y(l + effects::compressor_gain_db(v[COMP] / 100.0, l))))),
        lfo_left: lfo_curve(v, v[TREM_DEPTH] / 100.0, 0),
        sweep: curve(SWEEP.points(140).map(|(t, x)| (x, SWEEP.y(display::sweep(v, t).abs())))),
        lfo_right: lfo_curve(v, v[TREM_DEPTH] / 100.0, 1),
        reed: display::is_reed(v),
    }
}

/// The tremolo's left and right gains at `depth` (0..=1) and `phase` (0..1),
/// as the model applies them. The 200A's light cell lags its LED, so its gain
/// is read off one settled cycle (`ldr`: that cycle, made on first use).
fn tremolo_gains(v: &Values, depth: f32, phase: f32, ldr: &mut Vec<f32>) -> [f32; 2] {
    let kind = CONTROLS[TREM_TYPE].choice_index(v[TREM_TYPE]);
    if kind != effects::LDR_TREMOLO {
        return effects::tremolo_gains(kind, depth, phase);
    }
    if ldr.is_empty() {
        *ldr = effects::ldr_cycle(depth, v[TREM_RATE], LDR_POINTS);
    }
    let gain = ldr[((phase * LDR_POINTS as f32) as usize).min(LDR_POINTS - 1)];
    [gain, gain]
}

/// The 200A tremolo's cycle, in steps.
const LDR_POINTS: usize = 400;

/// An amplitude in dB, floored.
fn db(amplitude: f32) -> f32 {
    20.0 * amplitude.max(1e-6).log10()
}

/// A polyline through `points`.
fn curve(points: impl Iterator<Item = (f32, f32)>) -> SharedString {
    let mut out = String::new();
    for (i, (x, y)) in points.enumerate() {
        let _ = write!(out, "{} {x:.1} {y:.1} ", if i == 0 { "M" } else { "L" });
    }
    if out.is_empty() {
        out.push_str("M 0 0");
    }
    out.into()
}

/// Appends a filled circle at (`x`, `y`).
fn circle(out: &mut String, x: f32, y: f32, r: f32) {
    let _ = write!(out, "M {:.1} {y:.1} A {r} {r} 0 1 0 {:.1} {y:.1} A {r} {r} 0 1 0 {:.1} {y:.1} Z ", x - r, x + r, x - r);
}
