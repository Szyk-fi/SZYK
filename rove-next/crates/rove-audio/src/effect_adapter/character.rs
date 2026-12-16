//! Standalone adapters for existing licensed DaisySP and Warps kernels.
use super::Effect;
use rove_dsp::{
    daisy::{wavefold, Decimator, Overdrive},
    finite_sample, warps,
};

pub(super) struct Character {
    effect: Effect,
    decimators: [Decimator; 2],
}

impl Character {
    pub(super) fn new(effect: Effect) -> Self {
        Self {
            effect,
            decimators: [Decimator::default(); 2],
        }
    }

    pub(super) fn tick(&mut self, input: [f32; 2], p: [f32; 4]) -> [f32; 2] {
        let [a, b, c, d] = p;
        let dry = input.map(finite_sample);
        let normalized = dry.map(|v| v.clamp(-1.0, 1.0));
        let (wet, mix) = match self.effect {
            Effect::DaisyDecimate => {
                let mut wet = normalized;
                for (sample, engine) in wet.iter_mut().zip(&mut self.decimators) {
                    engine.configure(a, b, c >= 0.5);
                    *sample = engine.tick(*sample);
                }
                (wet, d)
            }
            Effect::DaisyFold => (normalized.map(|v| wavefold(v, a, b).unwrap_or(v)), c),
            Effect::DaisyDrive => {
                let wet = Overdrive::new(a)
                    .map_or(normalized, |engine| normalized.map(|v| engine.tick(v)));
                (wet, b)
            }
            _ => {
                let mode = match self.effect {
                    Effect::WarpsFold => 1,
                    Effect::WarpsAnalog => 2,
                    Effect::WarpsDigital => 3,
                    Effect::WarpsXor => 4,
                    Effect::WarpsCompare => 5,
                    Effect::WarpsFade => 0,
                    _ => return dry,
                };
                let [left, right] = normalized;
                let wet = warps::algorithm(mode, left, right, a).unwrap_or(0.0);
                ([wet; 2], b)
            }
        };
        if mix == 0.0 {
            return dry;
        }
        let [l, r] = dry;
        let [wl, wr] = wet;
        [
            finite_sample(l + (wl - l) * mix),
            finite_sample(r + (wr - r) * mix),
        ]
    }
}
