//! Fixed-capacity stereo summing with smoothed faders, balance, mute and solo.
use crate::{finite_sample, Ramp};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StripSettings {
    pub gain: f32,
    pub balance: f32,
    pub mute: bool,
    pub solo: bool,
}

impl Default for StripSettings {
    fn default() -> Self {
        Self {
            gain: 1.0,
            balance: 0.0,
            mute: false,
            solo: false,
        }
    }
}

struct Strip {
    settings: StripSettings,
    left: Ramp,
    right: Ramp,
}

/// Center balance is unity on both channels. No automatic normalization:
/// summing may exceed full scale. Use gain staging and output protection.
pub struct Mixer<const N: usize> {
    strips: [Strip; N],
    smoothing: u32,
}

impl<const N: usize> Mixer<N> {
    pub fn new(smoothing: u32) -> Self {
        Self {
            strips: core::array::from_fn(|_| Strip {
                settings: StripSettings::default(),
                left: Ramp::new(1.0),
                right: Ramp::new(1.0),
            }),
            smoothing,
        }
    }

    pub fn settings(&self, index: usize) -> Option<StripSettings> {
        self.strips.get(index).map(|strip| strip.settings)
    }

    /// Mute overrides solo. Invalid updates leave all strips unchanged.
    pub fn configure(&mut self, index: usize, settings: StripSettings) -> bool {
        if !(0.0..=4.0).contains(&settings.gain) || !(-1.0..=1.0).contains(&settings.balance) {
            return false;
        }
        let Some(strip) = self.strips.get_mut(index) else {
            return false;
        };
        strip.settings = settings;
        let solo = self.strips.iter().any(|strip| strip.settings.solo);
        for strip in &mut self.strips {
            let s = strip.settings;
            let gain = if s.mute || (solo && !s.solo) {
                0.0
            } else {
                s.gain
            };
            strip
                .left
                .set(gain * (1.0 - s.balance.max(0.0)), self.smoothing);
            strip
                .right
                .set(gain * (1.0 + s.balance.min(0.0)), self.smoothing);
        }
        true
    }

    pub fn tick(&mut self, inputs: &[[f32; 2]; N]) -> [f32; 2] {
        let mut left = 0.0_f64;
        let mut right = 0.0_f64;
        for (strip, &[l, r]) in self.strips.iter_mut().zip(inputs) {
            left += f64::from(finite_sample(l)) * f64::from(strip.left.tick());
            right += f64::from(finite_sample(r)) * f64::from(strip.right.tick());
        }
        [finite_sample(left as f32), finite_sample(right as f32)]
    }
}
