//! Independent, deterministic modal excitation primitives.
//! Not a port of the full Plaits mallet or Elements exciter models.

use crate::stmlib::Random;

pub struct Exciter {
    random: Random,
    impulse: f32,
}

impl Exciter {
    pub fn new(seed: u32) -> Self {
        Self {
            random: Random::new(seed),
            impulse: 0.0,
        }
    }

    /// Replace the pending one-sample strike. Invalid accents are rejected.
    pub fn strike(&mut self, accent: f32) -> bool {
        if !(0.0..=1.0).contains(&accent) {
            return false;
        }
        self.impulse = accent;
        true
    }

    /// Sustain is a unipolar noise level. Invalid controls consume no state.
    pub fn tick(&mut self, sustain: f32) -> Option<f32> {
        if !(0.0..=1.0).contains(&sustain) {
            return None;
        }
        let impulse = core::mem::take(&mut self.impulse);
        let noise = if sustain > 0.0 {
            (2.0 * self.random.unit() - 1.0) * sustain
        } else {
            0.0
        };
        Some(impulse + noise)
    }
}
