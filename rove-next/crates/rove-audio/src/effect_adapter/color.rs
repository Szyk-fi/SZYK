//! Fixed prepared filters, ADAA shapers and sine-driven stereo effects.
use super::Effect;
use rove_dsp::{
    biquad::Biquad,
    finite_sample,
    nonlinear::adaa::{Curve, Shaper},
    plaits::sine::sine,
    sndkit::filters::{peak_eq, Formant, VowelFilter},
};

type Peaks = [[Biquad; 3]; 2];
type Vowels = [[VowelFilter; 2]; 2];

pub(super) enum Color {
    Peaks(Box<Peaks>),
    Vowels(Box<Vowels>),
    Shapers([Shaper; 2]),
    Oscillator { effect: Effect, phase: f32 },
}

fn peaks(rate: u32) -> Option<[Biquad; 3]> {
    Some([
        Biquad::new(peak_eq(rate, 250.0, 150.0, 2.0)?),
        Biquad::new(peak_eq(rate, 1000.0, 500.0, 2.0)?),
        Biquad::new(peak_eq(rate, 3000.0, 900.0, 2.0)?),
    ])
}

fn vowels(rate: u32) -> Option<[VowelFilter; 2]> {
    // Original illustrative shapes, not measured third-party voice data.
    let open = [
        Formant::new(800.0, 100.0, 1.0)?,
        Formant::new(1150.0, 120.0, 0.8)?,
        Formant::new(2500.0, 150.0, 0.5)?,
        Formant::new(3000.0, 200.0, 0.3)?,
        Formant::new(3400.0, 250.0, 0.2)?,
    ];
    let closed = [
        Formant::new(300.0, 70.0, 1.0)?,
        Formant::new(2200.0, 100.0, 0.8)?,
        Formant::new(2900.0, 150.0, 0.5)?,
        Formant::new(3200.0, 200.0, 0.3)?,
        Formant::new(3400.0, 250.0, 0.2)?,
    ];
    Some([
        VowelFilter::new(rate, open)?,
        VowelFilter::new(rate, closed)?,
    ])
}

fn blend(dry: f32, wet: f32, mix: f32) -> f32 {
    finite_sample(dry + (wet - dry) * mix)
}

impl Color {
    pub(super) fn new(effect: Effect, rate: u32) -> Option<Self> {
        match effect {
            Effect::PeakBank => Some(Self::Peaks(Box::new([peaks(rate)?, peaks(rate)?]))),
            Effect::VowelMorph => Some(Self::Vowels(Box::new([vowels(rate)?, vowels(rate)?]))),
            Effect::AdaaHard | Effect::AdaaSoft | Effect::AdaaRectify => {
                let curve = match effect {
                    Effect::AdaaHard => Curve::HardClip,
                    Effect::AdaaSoft => Curve::CubicSoftClip,
                    _ => Curve::FullWave,
                };
                Some(Self::Shapers([
                    Shaper::new(curve, 8.0, 0.0, 1.0)?,
                    Shaper::new(curve, 8.0, 0.0, 1.0)?,
                ]))
            }
            Effect::Tremolo | Effect::RingMod | Effect::AutoPan => {
                Some(Self::Oscillator { effect, phase: 0.0 })
            }
            _ => None,
        }
    }

    pub(super) fn heap_bytes(effect: Effect) -> usize {
        match effect {
            Effect::PeakBank => core::mem::size_of::<Peaks>(),
            Effect::VowelMorph => core::mem::size_of::<Vowels>(),
            _ => 0,
        }
    }

    pub(super) fn tick(&mut self, input: [f32; 2], p: [f32; 4], rate: f32) -> [f32; 2] {
        let [a, b, c, d] = p;
        let mut output = input.map(finite_sample);
        match self {
            Self::Peaks(channels) => {
                for (sample, filters) in output.iter_mut().zip(channels.iter_mut()) {
                    let dry = *sample;
                    let wet = filters
                        .iter_mut()
                        .zip([a, b, c])
                        .fold(dry, |sum, (filter, gain)| {
                            sum + (filter.tick(dry) - dry) * (gain - 1.0)
                        });
                    *sample = blend(dry, wet, d);
                }
            }
            Self::Vowels(channels) => {
                for (sample, [open, closed]) in output.iter_mut().zip(channels.iter_mut()) {
                    let dry = *sample;
                    let wet = blend(open.tick(dry), closed.tick(dry), a);
                    *sample = blend(dry, wet, b);
                }
            }
            Self::Shapers(channels) => {
                for (sample, shaper) in output.iter_mut().zip(channels) {
                    let dry = *sample;
                    // Modulate the input, not the fixed antiderivative curve.
                    let wet = shaper.tick(dry.clamp(-1.0, 1.0) * a);
                    *sample = blend(dry, wet, b);
                }
            }
            Self::Oscillator { effect, phase } => {
                let wave = sine(*phase).unwrap_or(0.0);
                *phase = (*phase + a.min(rate * 0.45) / rate).fract();
                let [l, r] = output;
                output = match effect {
                    Effect::Tremolo => {
                        let gain = 1.0 - b * (1.0 - wave) * 0.5;
                        [l * gain, r * gain]
                    }
                    Effect::RingMod => [blend(l, l * wave, b), blend(r, r * wave, b)],
                    Effect::AutoPan => [
                        l * (1.0 - (wave * b).max(0.0)),
                        r * (1.0 - (-wave * b).max(0.0)),
                    ],
                    _ => output,
                };
            }
        }
        output.map(finite_sample)
    }
}
