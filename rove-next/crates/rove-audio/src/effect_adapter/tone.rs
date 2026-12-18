//! Small stereo tone processors backed by existing ROVE, stmlib and sndkit kernels.
use super::Effect;
use rove_dsp::{
    biquad::{Biquad, Coefficients},
    finite_sample,
    nonlinear::{Shape, Shaper},
    sndkit::filters::{peak_eq, Formant},
    stmlib::filter::{accurate_tan, DcBlocker, OnePole, Svf},
};

pub(super) enum Tone {
    Pole(Effect, [OnePole; 2]),
    Variable(Effect, [Svf; 2]),
    Tuned(Effect, [Biquad; 2], Option<[f32; 3]>),
    Dc([DcBlocker; 2]),
    Direct(Shape),
}

fn mix(dry: f32, wet: f32, amount: f32) -> f32 {
    if amount == 0.0 {
        dry
    } else {
        finite_sample(dry + (wet - dry) * amount)
    }
}

impl Tone {
    pub(super) fn new(effect: Effect, rate: u32) -> Option<Self> {
        Some(match effect {
            Effect::PoleLow | Effect::PoleHigh => Self::Pole(effect, [OnePole::new(0.1)?; 2]),
            Effect::SvfNotch | Effect::SvfAllpass => {
                Self::Variable(effect, [Svf::new(0.1, 0.707)?; 2])
            }
            Effect::SndPeak | Effect::SndFormant => Self::Tuned(
                effect,
                core::array::from_fn(|_| Biquad::new(Coefficients::IDENTITY)),
                None,
            ),
            Effect::DcReject => {
                let pole = (-core::f32::consts::TAU * 10.0 / rate as f32).exp();
                Self::Dc([DcBlocker::new(pole)?; 2])
            }
            Effect::DirectHard => Self::Direct(Shape::HardClip),
            Effect::DirectSoft => Self::Direct(Shape::SoftClip),
            Effect::DirectFold => Self::Direct(Shape::Fold),
            _ => return None,
        })
    }

    pub(super) fn tick(&mut self, input: [f32; 2], p: [f32; 4], rate: f32) -> [f32; 2] {
        let [a, b, c, d] = p;
        let mut output = input.map(finite_sample);
        match self {
            Self::Pole(effect, filters) => {
                let Some(g) = accurate_tan((a / rate).min(0.4)) else {
                    return output;
                };
                for (sample, filter) in output.iter_mut().zip(filters) {
                    let dry = *sample;
                    if !filter.set_g(g) {
                        continue;
                    }
                    if let Some((low, high)) = filter.tick(dry.clamp(-1.0, 1.0)) {
                        let wet = if *effect == Effect::PoleLow {
                            low
                        } else {
                            high
                        };
                        *sample = mix(dry, wet, b);
                    }
                }
            }
            Self::Variable(effect, filters) => {
                let Some(g) = accurate_tan((a / rate).min(0.4)) else {
                    return output;
                };
                for (sample, filter) in output.iter_mut().zip(filters) {
                    let dry = *sample;
                    if !filter.set_g_q(g, b) {
                        continue;
                    }
                    if let Some(bands) = filter.tick(dry.clamp(-1.0, 1.0)) {
                        let notch = bands.low + bands.high;
                        let wet = if *effect == Effect::SvfAllpass {
                            notch - bands.normalized_band
                        } else {
                            notch
                        };
                        *sample = mix(dry, wet, c);
                    }
                }
            }
            Self::Tuned(effect, filters, previous) => {
                let center = a.min(rate * 0.425);
                let bandwidth = b.min(rate * 0.425);
                let settings = [center, bandwidth, c];
                if *previous != Some(settings) {
                    let coeff = if *effect == Effect::SndPeak {
                        peak_eq(rate as u32, center, bandwidth, c)
                    } else {
                        Formant::new(center, bandwidth, c)
                            .and_then(|formant| formant.prepare(rate as u32))
                    };
                    let Some(coeff) = coeff else {
                        return output;
                    };
                    for filter in filters.iter_mut() {
                        filter.set_coefficients(coeff);
                    }
                    *previous = Some(settings);
                }
                for (sample, filter) in output.iter_mut().zip(filters) {
                    let dry = *sample;
                    let wet = filter.tick(dry.clamp(-1.0, 1.0));
                    *sample = mix(dry, wet, d);
                }
            }
            Self::Dc(filters) => {
                for (sample, filter) in output.iter_mut().zip(filters) {
                    let dry = *sample;
                    let wet = filter.tick(dry.clamp(-1.0, 1.0)).unwrap_or(dry);
                    *sample = mix(dry, wet, a);
                }
            }
            Self::Direct(shape) => {
                if let Some(shaper) = Shaper::new(*shape, a, b, 1.0) {
                    output = output.map(|dry| mix(dry, shaper.tick(dry), c));
                }
            }
        }
        output
    }
}
