//! The action's noises: short bursts of band-passed noise from a fixed pool,
//! nothing allocated after [`Noises::new`].
//!
//! A Rhodes' pickups hear only the tines, but a player hears the action too
//! (Roland, Pianoteq, Nord and Keyscape all add it): the key bottoming on the
//! keybed and the hammer's tick as it strikes, the key returning against its
//! felt, the sustain pedal's rod. Those are acoustic, so they're added after
//! the amp. One noise is electrical: a damper landing on a ringing tine
//! rattles it for a moment, which its pickup does hear — its burst goes
//! through the amp with the tines, at the tine's own register, as loud as the
//! tine still rings.

use std::f32::consts::PI;

/// How many bursts can sound at once; a new one takes the oldest's place.
const POOL: usize = 24;

#[derive(Clone, Copy, Default)]
struct Burst {
    /// The envelope: the difference of a slow and a fast decay, both from 1.
    slow: f32,
    fast: f32,
    slow_coefficient: f32,
    fast_coefficient: f32,
    left: f32,
    right: f32,
    /// A band-pass (a TPT state-variable filter, unity gain at its centre).
    a1: f32,
    a2: f32,
    a3: f32,
    k: f32,
    ic1: f32,
    ic2: f32,
}

/// One burst's shape.
#[derive(Clone, Copy)]
pub struct Sound {
    /// The band's centre, Hz, and its Q.
    pub hz: f32,
    pub q: f32,
    /// The envelope's rise and fall, seconds.
    pub attack: f32,
    pub decay: f32,
}

pub struct Noises {
    rate: f32,
    bursts: [Burst; POOL],
    next: usize,
    seed: u32,
}

impl Noises {
    pub fn new(rate: f32) -> Self {
        Self { rate, bursts: [Burst::default(); POOL], next: 0, seed: 0x1234_5678 }
    }

    /// Starts `sound` at peak `gain`, panned `pan` (−1 left to 1 right).
    pub fn play(&mut self, sound: Sound, gain: f32, pan: f32) {
        if gain <= 1e-6 {
            return;
        }
        let (attack, decay) = (sound.attack.max(1e-4), sound.decay.max(2.0 * sound.attack).max(2e-4));
        // The envelope e^(−t/decay) − e^(−t/attack) peaks at t* below; scaled
        // to 1 there.
        let peak_at = (decay / attack).ln() * attack * decay / (decay - attack);
        let peak = (-peak_at / decay).exp() - (-peak_at / attack).exp();
        let g = (PI * sound.hz.min(0.45 * self.rate) / self.rate).tan();
        let k = 1.0 / sound.q.max(0.1);
        let a1 = 1.0 / (1.0 + g * (g + k));
        let angle = (pan.clamp(-1.0, 1.0) + 1.0) * std::f32::consts::FRAC_PI_4;
        let gain = gain / peak.max(1e-3);
        self.bursts[self.next] = Burst {
            slow: 1.0,
            fast: 1.0,
            slow_coefficient: (-1.0 / (decay * self.rate)).exp(),
            fast_coefficient: (-1.0 / (attack * self.rate)).exp(),
            left: gain * angle.cos() * std::f32::consts::SQRT_2,
            right: gain * angle.sin() * std::f32::consts::SQRT_2,
            a1,
            a2: g * a1,
            a3: g * g * a1,
            k,
            ic1: 0.0,
            ic2: 0.0,
        };
        self.next = (self.next + 1) % POOL;
    }

    /// Adds the bursts sounding to `left` and `right`.
    pub fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        for burst in self.bursts.iter_mut().filter(|b| b.slow > 1e-4) {
            for (l, r) in left.iter_mut().zip(right.iter_mut()) {
                // xorshift32: white noise in −1..1.
                self.seed ^= self.seed << 13;
                self.seed ^= self.seed >> 17;
                self.seed ^= self.seed << 5;
                let noise = self.seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
                let v3 = noise - burst.ic2;
                let v1 = burst.a1 * burst.ic1 + burst.a2 * v3;
                let v2 = burst.ic2 + burst.a2 * burst.ic1 + burst.a3 * v3;
                burst.ic1 = 2.0 * v1 - burst.ic1;
                burst.ic2 = 2.0 * v2 - burst.ic2;
                let out = burst.k * v1 * (burst.slow - burst.fast);
                burst.slow *= burst.slow_coefficient;
                burst.fast *= burst.fast_coefficient;
                *l += out * burst.left;
                *r += out * burst.right;
            }
        }
    }
}

/// The key bottoming on the keybed: a thud, lower on the bass keys.
pub fn keybed(key: u8) -> Sound {
    Sound { hz: 110.0 + 1.6 * key.saturating_sub(21) as f32, q: 1.0, attack: 0.001, decay: 0.02 }
}

/// The hammer's tip meeting the tine: a tick.
pub const HAMMER: Sound = Sound { hz: 2800.0, q: 0.7, attack: 0.0002, decay: 0.003 };

/// The key coming back up against its felt.
pub const KEY_UP: Sound = Sound { hz: 230.0, q: 1.2, attack: 0.001, decay: 0.012 };

/// The sustain pedal's rod: going down, and coming back up.
pub const PEDAL_DOWN: Sound = Sound { hz: 85.0, q: 0.9, attack: 0.003, decay: 0.07 };
pub const PEDAL_UP: Sound = Sound { hz: 120.0, q: 1.0, attack: 0.002, decay: 0.05 };

/// A damper landing on a ringing tine of `f0` Hz: a short rattle, its band
/// following the tine's register.
pub fn damper(f0: f32) -> Sound {
    Sound { hz: (4.0 * f0).clamp(600.0, 4000.0), q: 2.5, attack: 0.001, decay: 0.025 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_burst_peaks_near_its_gain_and_dies_away() {
        let mut noises = Noises::new(48000.0);
        // A wide band, so the noise itself is near full scale.
        noises.play(Sound { hz: 4000.0, q: 0.3, attack: 0.001, decay: 0.02 }, 0.5, 0.0);
        let (mut l, mut r) = (vec![0.0; 48000], vec![0.0; 48000]);
        noises.render(&mut l, &mut r);
        let peak = l.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!((0.2..1.0).contains(&peak), "{peak}");
        assert!(l[24000..].iter().all(|x| x.abs() < 1e-3));
        assert!(noises.bursts.iter().all(|b| b.slow <= 1e-4));
    }
}
