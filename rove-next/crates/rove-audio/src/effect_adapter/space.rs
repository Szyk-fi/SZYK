//! Prepared space and pitch effects; no callback allocation.
use super::Effect;
use rove_dsp::{
    finite_sample,
    pitch_shift::PitchShiftEngine,
    reverb::{
        diffusion::{DiffuserEngine, SpringControl, SpringEngine},
        plate::{Control, PlateEngine},
    },
    spectral::convolution::Convolver,
};

type Memory = Box<[f32]>;
type Diffuser = DiffuserEngine<Memory>;
type Spring = SpringEngine<Memory>;
type Plate = PlateEngine<Memory>;
type Shift = PitchShiftEngine<Memory>;

const DIFF: [usize; 4] = [149, 211, 263, 293];
const TANK: [usize; 8] = [1423, 1559, 1747, 1999, 2137, 2381, 2593, 2801];
const SPRING: usize = 1801;
const SHIFT: usize = 2048;
const HOP: usize = 64;

fn length(samples: usize, rate: u32) -> usize {
    ((samples as u64 * u64::from(rate) + 24000) / 48000) as usize
}

fn memory(samples: usize, rate: u32) -> Memory {
    vec![0.0; length(samples, rate)].into_boxed_slice()
}

fn diffusion(rate: u32) -> Option<Diffuser> {
    Diffuser::new(DIFF.map(|n| memory(n, rate)), [0.6, -0.5, 0.6, -0.5])
}

fn plate(rate: u32) -> Option<Plate> {
    Plate::new(
        diffusion(rate)?,
        TANK.map(|n| memory(n, rate)),
        Control::new(0.85, 0.4, 1.0)?,
    )
}

fn spring(rate: u32) -> Option<Spring> {
    Spring::new(
        memory(SPRING, rate),
        SpringControl::new(0.8, 0.4, [0.4, -0.6, 0.7], 1.0)?,
    )
}

fn shift(rate: u32, ratio: f64) -> Option<Shift> {
    Shift::new(memory(SHIFT, rate), ratio)
}

fn blend(dry: f32, wet: f32, mix: f32) -> f32 {
    finite_sample(dry + (wet - dry) * mix)
}

pub(super) struct Convolution {
    engine: Convolver<128>,
    input: [f32; HOP],
    output: [f32; HOP],
    cursor: usize,
}

impl Convolution {
    fn new() -> Option<Self> {
        // Original sparse short coloration kernel, no external IR data.
        let mut impulse = [0.0; HOP];
        impulse[0] = 0.6;
        impulse[13] = 0.22;
        impulse[29] = -0.12;
        impulse[47] = 0.06;
        Some(Self {
            engine: Convolver::new(&impulse)?,
            input: [0.0; HOP],
            output: [0.0; HOP],
            cursor: 0,
        })
    }

    fn tick(&mut self, input: f32) -> f32 {
        let wet = self.output[self.cursor];
        self.input[self.cursor] = input;
        self.cursor += 1;
        if self.cursor == HOP {
            self.cursor = 0;
            if self.engine.process(&self.input, &mut self.output).is_none() {
                self.output.fill(0.0);
            }
        }
        wet
    }
}

pub(super) enum Space {
    Diffusion([Diffuser; 2]),
    Spring([Spring; 2]),
    Plate(Plate),
    Shimmer(Plate, Shift),
    Pitch([Shift; 2]),
    Convolution(Box<[Convolution; 2]>),
}

impl Space {
    pub(super) fn new(effect: Effect, rate: u32) -> Option<Self> {
        match effect {
            Effect::Diffusion => Some(Self::Diffusion([diffusion(rate)?, diffusion(rate)?])),
            Effect::SpringReverb => Some(Self::Spring([spring(rate)?, spring(rate)?])),
            Effect::PlateReverb => Some(Self::Plate(plate(rate)?)),
            Effect::ShimmerReverb => Some(Self::Shimmer(plate(rate)?, shift(rate, 2.0)?)),
            Effect::PitchUp | Effect::PitchDown | Effect::PitchFifth => {
                let ratio = match effect {
                    Effect::PitchUp => 2.0,
                    Effect::PitchDown => 0.5,
                    _ => 1.5,
                };
                Some(Self::Pitch([shift(rate, ratio)?, shift(rate, ratio)?]))
            }
            Effect::ShortConvolution => Some(Self::Convolution(Box::new([
                Convolution::new()?,
                Convolution::new()?,
            ]))),
            _ => None,
        }
    }

    pub(super) fn heap_bytes(effect: Effect) -> usize {
        // Reserve maximum supported rate, including the boxed enum.
        let diff = DIFF.into_iter().sum::<usize>();
        let tank = TANK.into_iter().sum::<usize>();
        let samples = match effect {
            Effect::Diffusion => diff * 2,
            Effect::SpringReverb => SPRING * 2,
            Effect::PlateReverb => diff + tank,
            Effect::ShimmerReverb => diff + tank + SHIFT,
            Effect::PitchUp | Effect::PitchDown | Effect::PitchFifth => SHIFT * 2,
            Effect::ShortConvolution => {
                return core::mem::size_of::<Self>()
                    + core::mem::size_of::<[Convolution; 2]>();
            }
            _ => return 0,
        };
        core::mem::size_of::<Self>() + samples * 4 * core::mem::size_of::<f32>()
    }

    pub(super) fn tick(&mut self, input: [f32; 2], p: [f32; 4]) -> [f32; 2] {
        let [a, b, _, _] = p;
        let dry = input.map(finite_sample);
        let mut wet = dry;
        match self {
            Self::Diffusion(channels) => {
                for (sample, engine) in wet.iter_mut().zip(channels) {
                    *sample = engine.tick(*sample).unwrap_or(0.0);
                }
            }
            Self::Spring(channels) => {
                for (sample, engine) in wet.iter_mut().zip(channels) {
                    *sample = engine.tick(*sample).unwrap_or(0.0);
                }
            }
            Self::Plate(engine) => wet = engine.tick(dry).unwrap_or([0.0; 2]),
            Self::Shimmer(engine, shift) => {
                let [l, r] = engine.tick(dry).unwrap_or([0.0; 2]);
                let octave = shift.tick((l + r) * 0.5).unwrap_or(0.0);
                return [
                    blend(dry[0], blend(l, octave, a), b),
                    blend(dry[1], blend(r, octave, a), b),
                ];
            }
            Self::Pitch(channels) => {
                for (sample, engine) in wet.iter_mut().zip(channels) {
                    *sample = engine.tick(*sample).unwrap_or(0.0);
                }
            }
            Self::Convolution(channels) => {
                for (sample, engine) in wet.iter_mut().zip(channels.iter_mut()) {
                    *sample = engine.tick(*sample);
                }
            }
        }
        let [l, r] = dry;
        let [wl, wr] = wet;
        [blend(l, wl, a), blend(r, wr, a)]
    }
}
