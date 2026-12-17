//! Prepared crossover and shared-control stereo multiband effects.
use super::Effect;
use rove_dsp::{
    dynamics::{
        gate::{Expansion, MultibandExpander},
        multiband::{Band, Crossover, Multiband},
    },
    finite_sample,
};

pub(super) enum Bands {
    Eq(Crossover),
    Compressor(Multiband),
    Expander(MultibandExpander),
}

impl Bands {
    pub(super) fn new(effect: Effect, rate: u32) -> Option<Self> {
        let coefficient = |hz: f32| {
            let x = core::f32::consts::TAU * hz / rate as f32;
            x / (1.0 + x)
        };
        let crossover = Crossover::new(coefficient(200.0), coefficient(2000.0))?;
        match effect {
            Effect::ThreeBand => Some(Self::Eq(crossover)),
            Effect::MultibandCompressor => Some(Self::Compressor(Multiband::new(
                crossover,
                [Band::UNITY; 3],
            ))),
            Effect::MultibandExpander => {
                let control = Expansion::new(0.1, 0.0, 0.1, 0.01, 0.01)?;
                Some(Self::Expander(MultibandExpander::new(
                    crossover,
                    [control; 3],
                )))
            }
            _ => None,
        }
    }

    pub(super) fn tick(&mut self, input: [f32; 2], p: [f32; 4], rate: f32) -> [f32; 2] {
        let dry = input.map(|v| finite_sample(v).clamp(-1.0, 1.0));
        let [a, b, c, mix] = p;
        let attack = 1.0 / (0.005 * rate).max(1.0);
        let release = 1.0 / (0.05 * rate).max(1.0);
        let wet = match self {
            Self::Eq(crossover) => {
                let mut out = [0.0_f64; 2];
                for (band, gain) in crossover.tick(dry).into_iter().zip([a, b, c]) {
                    for (sample, value) in out.iter_mut().zip(band) {
                        *sample += value * f64::from(gain);
                    }
                }
                out.map(|v| finite_sample(v as f32))
            }
            Self::Compressor(kernel) => {
                let Some(control) = Band::new(a, b, attack, release, c) else {
                    return dry;
                };
                kernel.set_bands([control; 3]);
                kernel.tick(dry)
            }
            Self::Expander(kernel) => {
                let Some(control) = Expansion::new(a, b, c, attack, release) else {
                    return dry;
                };
                kernel.set_bands([control; 3]);
                kernel.tick(dry)
            }
        };
        let [l, r] = dry;
        let [wl, wr] = wet;
        [
            finite_sample(l + (wl - l) * mix),
            finite_sample(r + (wr - r) * mix),
        ]
    }
}
