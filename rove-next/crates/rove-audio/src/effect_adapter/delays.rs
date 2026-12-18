//! Prepared delay-family adapters. The callback never allocates.
use super::Effect;
use rove_dsp::{
    daisy::{
        modulated_delay::{FlangerEngine, Sweep},
        phaser::{PhaserControl, PhaserEngine},
    },
    delay::DelayCursor,
    finite_sample,
    sndkit::delays::{Chorus, ChorusControl, ClockDelay, MultiTap, Tap},
    stereo::Decorrelator,
};

type Memory = Box<[f32]>;
type Flanger = FlangerEngine<Memory>;
type Phaser = PhaserEngine<Memory>;
type Channel<T> = (T, Memory);

const CHORUS: usize = 8192;
const FLANGER: usize = 4096;
const PHASER: usize = 4096;
const CLOCK: usize = 192000;
const MULTI: usize = 36000;
const COMB: usize = 4096;
const DECOR: usize = 8192;

pub(super) enum Delays {
    Chorus([Channel<Chorus>; 2]),
    Flange {
        channels: [Flanger; 2],
        stereo: bool,
    },
    Phaser([Phaser; 2]),
    Clock {
        channels: [Channel<ClockDelay>; 2],
        phase: f64,
    },
    Multi(Channel<MultiTap<3>>),
    Comb([Channel<DelayCursor>; 2]),
    Decor(Channel<Decorrelator>),
}

fn memory(len: usize) -> Memory {
    vec![0.0; len].into_boxed_slice()
}

fn blend(dry: f32, wet: f32, mix: f32) -> f32 {
    finite_sample(dry + (wet - dry) * mix)
}

fn sweep(rate: f32, stereo: bool, channel: usize, p: [f32; 4]) -> Option<Sweep> {
    let [hz, depth, feedback, mix] = p;
    let base_ms = if stereo { 12.0 } else { 3.0 };
    let ratio = if stereo && channel == 1 { 1.13 } else { 1.0 };
    Sweep::new(
        f64::from(base_ms * rate * 0.001),
        f64::from(depth),
        f64::from(hz * ratio / rate),
        feedback,
        if stereo { 1.0 } else { mix },
    )
}

fn phaser_control(rate: u32, p: [f32; 4]) -> Option<PhaserControl> {
    let [hz, depth, feedback, mix] = p;
    PhaserControl::new(
        rate,
        800.0,
        f64::from(depth),
        f64::from(hz),
        feedback,
        0.01,
        mix,
    )
}

fn clock(rate: u32) -> Option<Channel<ClockDelay>> {
    let mut buffer = memory(CLOCK);
    let engine = ClockDelay::new(&mut buffer, rate as usize / 4)?;
    Some((engine, buffer))
}

impl Delays {
    pub(super) fn new(effect: Effect, rate: u32) -> Option<Self> {
        let initial = [0.5, 0.5, 0.0, 0.0];
        match effect {
            Effect::SndChorus => Some(Self::Chorus(core::array::from_fn(|_| {
                (Chorus::default(), memory(CHORUS))
            }))),
            Effect::DaisyFlanger | Effect::DaisyChorus => {
                let stereo = effect == Effect::DaisyChorus;
                Some(Self::Flange {
                    channels: [
                        Flanger::new(
                            memory(FLANGER * if stereo { 2 } else { 1 }),
                            sweep(rate as f32, stereo, 0, initial)?,
                        )?,
                        Flanger::new(
                            memory(FLANGER * if stereo { 2 } else { 1 }),
                            sweep(rate as f32, stereo, 1, initial)?,
                        )?,
                    ],
                    stereo,
                })
            }
            Effect::DaisyPhaser => {
                let control = phaser_control(rate, initial)?;
                Some(Self::Phaser([
                    Phaser::new(memory(PHASER), control)?,
                    Phaser::new(memory(PHASER), control)?,
                ]))
            }
            Effect::ClockEcho => Some(Self::Clock {
                channels: [clock(rate)?, clock(rate)?],
                phase: 1.0,
            }),
            Effect::MultiEcho => {
                let mut buffer = memory(MULTI);
                let samples = |ms: f64| (f64::from(rate) * ms / 1000.0).round() as usize;
                let taps = [
                    Tap::new(samples(60.0), 1.0, 0.2)?,
                    Tap::new(samples(120.0), 0.2, 1.0)?,
                    Tap::new(samples(180.0), 0.7, 0.7)?,
                ];
                let engine = MultiTap::new(&mut buffer, taps)?;
                Some(Self::Multi((engine, buffer)))
            }
            Effect::CombDelay => Some(Self::Comb(core::array::from_fn(|_| {
                (DelayCursor::default(), memory(COMB))
            }))),
            Effect::Decorrelate => Some(Self::Decor((Decorrelator::default(), memory(DECOR)))),
            _ => None,
        }
    }

    pub(super) fn heap_bytes(effect: Effect) -> usize {
        let samples = match effect {
            Effect::SndChorus => CHORUS * 2,
            Effect::DaisyFlanger => FLANGER * 2,
            Effect::DaisyChorus => FLANGER * 4,
            Effect::DaisyPhaser => PHASER * 2,
            Effect::ClockEcho => CLOCK * 2,
            Effect::MultiEcho => MULTI,
            Effect::CombDelay => COMB * 2,
            Effect::Decorrelate => DECOR,
            _ => return 0,
        };
        core::mem::size_of::<Self>() + samples * core::mem::size_of::<f32>()
    }

    pub(super) fn tick(&mut self, input: [f32; 2], p: [f32; 4], rate: f32) -> [f32; 2] {
        let [a, b, c, d] = p;
        let dry_input = input.map(finite_sample);
        let mut output = dry_input.map(|v| v.clamp(-1.0, 1.0));
        match self {
            Self::Chorus(channels) => {
                let base = f64::from(rate) * 0.015;
                let Some(control) = ChorusControl::new(
                    base,
                    (base - 1.0) * f64::from(b),
                    f64::from(a / rate),
                    c,
                    d,
                ) else {
                    return output;
                };
                for (sample, (engine, buffer)) in output.iter_mut().zip(channels) {
                    *sample = engine.tick(buffer, *sample, control).unwrap_or(*sample);
                }
            }
            Self::Flange { channels, stereo } => {
                let [l, r] = output;
                let mid = (l + r) * 0.5;
                for (i, (sample, engine)) in output.iter_mut().zip(channels).enumerate() {
                    let Some(control) = sweep(rate, *stereo, i, p) else {
                        continue;
                    };
                    if engine.configure(control) {
                        let excitation = if *stereo { mid } else { *sample };
                        let wet = engine.tick(excitation).unwrap_or(excitation);
                        *sample = if *stereo { blend(*sample, wet, d) } else { wet };
                    }
                }
            }
            Self::Phaser(channels) => {
                let Some(control) = phaser_control(rate as u32, p) else {
                    return output;
                };
                for (sample, engine) in output.iter_mut().zip(channels) {
                    if engine.configure(control) {
                        *sample = engine.tick(*sample).unwrap_or(*sample);
                    }
                }
            }
            Self::Clock { channels, phase } => {
                let pulse = *phase >= 1.0;
                if pulse {
                    *phase -= 1.0;
                }
                *phase += f64::from(a) / (60.0 * f64::from(rate));
                for (sample, (engine, buffer)) in output.iter_mut().zip(channels) {
                    let dry = *sample;
                    let wet = engine
                        .tick(buffer, dry, pulse, f64::from(b), 0.25, c)
                        .unwrap_or(dry);
                    *sample = blend(dry, wet, d);
                }
            }
            Self::Multi((engine, buffer)) => {
                let [l, r] = output;
                if let Some([wl, wr]) = engine.tick(buffer, (l + r) * 0.5) {
                    output = [blend(l, wl, a), blend(r, wr, a)];
                }
            }
            Self::Comb(channels) => {
                let delay = f64::from((a * rate / 1000.0).max(1.0));
                for (sample, (engine, buffer)) in output.iter_mut().zip(channels) {
                    let dry = *sample;
                    let wet = engine.tick(buffer, dry, delay, c).unwrap_or(0.0);
                    *sample = blend(dry, dry + (b + c) * wet, d);
                }
            }
            Self::Decor((engine, buffer)) => {
                let [l, r] = output;
                let delay = f64::from((a * rate / 1000.0).max(1.0));
                output = engine.tick(buffer, l, r, delay, b).unwrap_or(output);
            }
        }
        // A zero wet setting is transparent even for finite signals above unity.
        let mix = match self {
            Self::Multi(_) => a,
            Self::Decor(_) => b,
            _ => d,
        };
        if mix == 0.0 {
            dry_input
        } else {
            output.map(finite_sample)
        }
    }
}
