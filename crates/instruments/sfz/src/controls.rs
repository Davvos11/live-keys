//! An SFZ instrument's controls: each drives one SFZ controller or keyswitch.
//! The instrument's SFZ is written so that each controller, 0..=1, spans the
//! control's range linearly; the sound design stays in the SFZ.

use crate::synth::Synth;
use live_keys_instrument::{Control, Engine};

/// What a control drives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlTarget {
    /// An SFZ controller (`set_hdccN`, `*_onccN`).
    Cc(u16),
    /// A keyswitch per choice (`sw_last`).
    Keyswitch(&'static [u8]),
}

impl ControlTarget {
    /// Applies `control` at `value` to the synth. Real-time safe.
    pub fn apply(self, control: &Control, synth: &mut Synth, value: f32) {
        match self {
            ControlTarget::Cc(cc) => synth.set_cc(0, cc, control.normalized(value)),
            ControlTarget::Keyswitch(keys) => synth.set_keyswitch(keys.get(control.choice_index(value)).copied()),
        }
    }
}

/// A [`Synth`] as an [`Engine`]: control `i` is `controls[i]`, driving `targets[i]`.
pub struct SfzEngine {
    synth: Synth,
    controls: &'static [Control],
    targets: &'static [ControlTarget],
}

impl SfzEngine {
    /// `controls` and `targets` must be the same length.
    pub fn new(synth: Synth, controls: &'static [Control], targets: &'static [ControlTarget]) -> Self {
        assert_eq!(controls.len(), targets.len(), "a target per control");
        Self { synth, controls, targets }
    }
}

impl Engine for SfzEngine {
    fn midi(&mut self, message: &[u8]) {
        self.synth.midi(message);
    }

    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.synth.render(left, right);
    }

    fn set_control(&mut self, index: usize, value: f32) {
        if let (Some(control), Some(target)) = (self.controls.get(index), self.targets.get(index)) {
            target.apply(control, &mut self.synth, value);
        }
    }
}
