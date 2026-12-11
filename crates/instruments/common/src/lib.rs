//! What live-keys' own instrument cores share, whatever makes their sound (the
//! SFZ engine, a model): their controls, the state format, and [`Engine`], the
//! interface a front-end (the built-in plugin format, a standalone plugin
//! later) drives a running core through.
//!
//! **Controls** are named parameters (what a panel, a host or a preset sees),
//! each with a range, a default and optionally choices and a group. What a
//! control drives is the core's business: [`Engine::set_control`] takes its
//! index.
//!
//! **The state format**, for presets and saved state: UTF-8 text, a
//! `symbol = value` line per control, `#` comments. Unknown symbols are ignored
//! and missing ones take their default, so controls can be added.

use anyhow::{Context, Result};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Control {
    /// Stable across versions: what presets and host-side settings refer to.
    pub symbol: &'static str,
    pub name: &'static str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    /// Shown after a value ("dB", "%"); empty for none.
    pub unit: &'static str,
    /// For a choice: its options, as values 0, 1, … (`min` 0, `max` their count − 1).
    pub choices: &'static [&'static str],
    /// The heading it's listed under in a parameter list ("Hammer"); empty for none.
    pub group: &'static str,
}

impl Control {
    /// A continuous control, ungrouped.
    pub const fn new(symbol: &'static str, name: &'static str, (min, max, default): (f32, f32, f32), unit: &'static str) -> Self {
        Self { symbol, name, min, max, default, unit, choices: &[], group: "" }
    }

    /// A choice between `choices` (values 0, 1, …), ungrouped.
    pub const fn choice(symbol: &'static str, name: &'static str, choices: &'static [&'static str], default: usize) -> Self {
        Self {
            symbol,
            name,
            min: 0.0,
            max: choices.len().saturating_sub(1) as f32,
            default: default as f32,
            unit: "",
            choices,
            group: "",
        }
    }

    /// The same control, listed under `group`.
    pub const fn in_group(self, group: &'static str) -> Self {
        Self { group, ..self }
    }

    /// `value` as 0..=1 across the control's range.
    pub fn normalized(&self, value: f32) -> f32 {
        if self.max > self.min { ((value - self.min) / (self.max - self.min)).clamp(0.0, 1.0) } else { 0.0 }
    }

    /// A choice's index for `value`, within its choices.
    pub fn choice_index(&self, value: f32) -> usize {
        value.round().clamp(0.0, self.choices.len().saturating_sub(1) as f32) as usize
    }
}

/// A running instrument core, as a front-end drives it. Every method is
/// real-time safe: no allocation, locking or blocking.
pub trait Engine: Send {
    /// Handles one MIDI message (status byte first).
    fn midi(&mut self, message: &[u8]);
    /// Renders the next `left.len()` frames, overwriting both buffers (same length).
    fn render(&mut self, left: &mut [f32], right: &mut [f32]);
    /// Sets control `index` (of the core's controls) to `value`, in its own range.
    fn set_control(&mut self, index: usize, value: f32);
    /// What it shows a GUI while it plays, if anything (asked once, before it
    /// starts running).
    fn monitor(&self) -> Option<Arc<Monitor>> {
        None
    }
}

/// How many values a [`Monitor`] holds.
pub const MONITOR_VALUES: usize = 16;

/// Values a running core shows a GUI (the last note, levels, an LFO's phase):
/// written by the core as it renders, read from any thread, lock-free. What
/// each index means is the core's own business.
pub struct Monitor {
    values: [AtomicU32; MONITOR_VALUES],
}

impl Default for Monitor {
    fn default() -> Self {
        Self { values: std::array::from_fn(|_| AtomicU32::new(0)) }
    }
}

impl Monitor {
    /// Real-time safe.
    pub fn set(&self, index: usize, value: f32) {
        if let Some(slot) = self.values.get(index) {
            slot.store(value.to_bits(), Ordering::Relaxed);
        }
    }

    pub fn get(&self, index: usize) -> f32 {
        self.values.get(index).map_or(0.0, |slot| f32::from_bits(slot.load(Ordering::Relaxed)))
    }
}

/// A sample download's progress, shared between the thread installing and
/// whoever watches it.
#[derive(Debug, Default)]
pub struct DownloadProgress {
    /// Files written and checked so far.
    pub files: AtomicU32,
    /// Bytes downloaded so far.
    pub bytes: AtomicU64,
    /// Set to stop the install; it then fails with "cancelled".
    pub cancel: AtomicBool,
}

/// The controls' values (by index) as state text.
pub fn write_state(controls: &[Control], value: impl Fn(usize) -> f32) -> String {
    let mut text = String::from("# live-keys instrument state\n");
    for (i, control) in controls.iter().enumerate() {
        text.push_str(&format!("{} = {}\n", control.symbol, value(i)));
    }
    text
}

/// Every control's value from state text, by index: as saved, else its default.
pub fn read_state(controls: &[Control], text: &str) -> Result<Vec<f32>> {
    let mut values: Vec<f32> = controls.iter().map(|c| c.default).collect();
    for (number, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (symbol, value) = line.split_once('=').with_context(|| format!("line {}: no '='", number + 1))?;
        let value: f32 = value.trim().parse().with_context(|| format!("line {}: not a number", number + 1))?;
        if let Some(i) = controls.iter().position(|c| c.symbol == symbol.trim()) {
            values[i] = value.clamp(controls[i].min, controls[i].max);
        }
    }
    Ok(values)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONTROLS: [Control; 2] = [Control::new("tone", "Tone", (-12.0, 12.0, 0.0), "dB"), Control::choice("mode", "Mode", &["A", "B"], 0)];

    #[test]
    fn state_round_trip_with_defaults_and_unknowns() {
        let text = write_state(&CONTROLS, |i| [6.5, 1.0][i]);
        assert_eq!(read_state(&CONTROLS, &text).unwrap(), [6.5, 1.0]);
        assert_eq!(read_state(&CONTROLS, "# c\nold = 3\ntone = 40\n").unwrap(), [12.0, 0.0]);
        assert!(read_state(&CONTROLS, "tone 3").is_err());
        assert_eq!(CONTROLS[0].normalized(0.0), 0.5);
    }
}
