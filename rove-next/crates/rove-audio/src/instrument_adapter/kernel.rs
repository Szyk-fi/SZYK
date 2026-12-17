//! Prepared monophonic MIDI instruments using existing DSP kernels.
use super::{
    tables::{RICH, SINE},
    InstrumentKind,
};
use rove_dsp::{
    daisy::{
        drip::{Drip, DripConfig},
        particle::{Particle, ParticleControl},
    },
    modal::struck::{self, Body, StruckBody},
    oscillator::additive::Additive,
    physical_excitation::shaker::{Shaker, ShakerControl},
    sndkit::{
        floating_oscillator::FloatingOscillator,
        modulators::{FmControl, FmPair, WaveTable},
        vocal::{GlottalControl, Glottis, OralTract, TractShape},
    },
};

mod waveguide;
use waveguide::Waveguide;
mod samples;
use samples::SampleVoice;

const SEED: u32 = 0x524f_5645;

pub(super) enum Kernel {
    Additive(Additive<16>),
    Fm(FmPair<'static>, FmControl),
    Wavetable(FloatingOscillator<'static>),
    Voice(Glottis, GlottalControl),
    Tract(Glottis, GlottalControl, Box<OralTract>),
    Shaker(Shaker),
    Struck(Box<StruckBody>),
    Drip(Drip),
    Particle(Box<Particle>),
    Waveguide(Box<Waveguide>),
    Sample(Box<SampleVoice>),
}

fn additive(rate: u32, hz: f32, p: [f32; 3]) -> Option<Additive<16>> {
    let [_, color, shape] = p;
    let amplitudes = core::array::from_fn(|i| {
        let n = (i + 1) as f32;
        let odd = if i % 2 == 0 { 1.0 } else { shape };
        odd / (1.0 + (n - 1.0) * (1.0 + 8.0 * (1.0 - color)))
    });
    Additive::new(amplitudes, f64::from(hz / rate as f32).min(0.45))
}

fn fm(rate: u32, hz: f32, p: [f32; 3]) -> Option<(FmPair<'static>, FmControl)> {
    let [_, index, ratio] = p;
    let table = WaveTable::new(&SINE)?;
    let frequency = f64::from(hz / rate as f32).min(0.45);
    let control = FmControl::new(
        frequency,
        (frequency * f64::from(ratio)).min(0.45),
        f64::from(index),
        0.0,
    )?;
    Some((FmPair::new(table, table), control))
}

fn wavetable(rate: u32, hz: f32, p: [f32; 3]) -> Option<FloatingOscillator<'static>> {
    let [_, color, shape] = p;
    let table: &[f32] = if color < 0.5 { &SINE } else { &RICH };
    FloatingOscillator::new(
        table,
        f64::from(shape) * 0.5,
        f64::from(hz / rate as f32).min(0.45),
    )
}

fn voice(rate: u32, hz: f32, p: [f32; 3]) -> Option<GlottalControl> {
    let [_, color, shape] = p;
    GlottalControl::new(
        rate,
        hz.clamp(20.0, rate as f32 * 0.1),
        0.25 + 0.6 * color,
        0.5,
        1.0,
        shape,
    )
}

fn tract(shape: f32) -> Option<TractShape> {
    TractShape::new(core::array::from_fn(|i| {
        if i < 7 {
            0.6
        } else if i < 24 {
            0.65 + shape * 0.8
        } else {
            1.6 - shape * 0.7
        }
    }))
}

fn shaker(rate: u32, p: [f32; 3], seed: u32) -> Option<Shaker> {
    let [_, color, shape] = p;
    let f = ((1000.0 + 6000.0 * color) / rate as f32).min(0.23);
    let g = rove_dsp::stmlib::filter::accurate_tan(f)?;
    let decay = ((0.08 + 0.6 * shape) * rate as f32) as u32;
    Some(Shaker::new(
        ShakerControl::new(rate, 400.0 + 1200.0 * color, decay, f64::from(g), 1.2)?,
        seed,
    ))
}

fn struck(kind: InstrumentKind, rate: u32, hz: f32, p: [f32; 3]) -> Option<StruckBody> {
    let [_, color, shape] = p;
    let body = if kind == InstrumentKind::Membrane {
        Body::Membrane
    } else {
        Body::MetalBar
    };
    let plan = struck::prepare(
        body,
        (hz / rate as f32).clamp(0.00001, 0.1),
        40.0 + 800.0 * shape,
        color,
    )?;
    Some(StruckBody::new(plan))
}

fn drip(rate: u32, hz: f32, p: [f32; 3], seed: u32) -> Option<Drip> {
    let [_, color, shape] = p;
    let config = DripConfig::new(
        rate,
        hz.clamp(20.0, rate as f32 * 0.1),
        rate / 3,
        200.0 + 700.0 * color,
        shape,
        color,
    )?;
    Some(Drip::new(config, seed))
}

fn particle(rate: u32, hz: f32, p: [f32; 3], seed: u32) -> Option<Particle> {
    let [_, color, shape] = p;
    let frequency = (hz / rate as f32).clamp(0.0001, 0.25);
    Particle::new(
        ParticleControl::new(frequency, 48.0 * shape, 0.8, 0.03 + 0.97 * color, 1.0, 0.08)?,
        seed,
    )
}

impl Kernel {
    pub(super) fn new(kind: InstrumentKind, rate: u32, p: [f32; 3]) -> Option<Self> {
        let hz = 220.0;
        Some(match kind {
            InstrumentKind::Additive => Self::Additive(additive(rate, hz, p)?),
            InstrumentKind::Fm => {
                let (engine, control) = fm(rate, hz, p)?;
                Self::Fm(engine, control)
            }
            InstrumentKind::Wavetable => Self::Wavetable(wavetable(rate, hz, p)?),
            InstrumentKind::Glottis => Self::Voice(Glottis::new(SEED), voice(rate, hz, p)?),
            InstrumentKind::Tract => Self::Tract(
                Glottis::new(SEED),
                voice(rate, hz, p)?,
                Box::new(OralTract::new(tract(p[2])?)),
            ),
            InstrumentKind::Shaker => Self::Shaker(shaker(rate, p, SEED)?),
            InstrumentKind::Membrane | InstrumentKind::Metal => {
                Self::Struck(Box::new(struck(kind, rate, hz, p)?))
            }
            InstrumentKind::Drip => Self::Drip(drip(rate, hz, p, SEED)?),
            InstrumentKind::Particle => Self::Particle(Box::new(particle(rate, hz, p, SEED)?)),
            InstrumentKind::Bow | InstrumentKind::Reed => {
                Self::Waveguide(Box::new(Waveguide::new(kind, rate, p)?))
            }
            InstrumentKind::GrainBank | InstrumentKind::LoopBank => {
                Self::Sample(Box::new(SampleVoice::new(kind, rate, hz, p, SEED)?))
            }
        })
    }

    pub(super) fn heap_bytes(kind: InstrumentKind) -> usize {
        match kind {
            InstrumentKind::Tract => core::mem::size_of::<OralTract>(),
            InstrumentKind::Membrane | InstrumentKind::Metal => core::mem::size_of::<StruckBody>(),
            InstrumentKind::Particle => core::mem::size_of::<Particle>(),
            InstrumentKind::Bow | InstrumentKind::Reed => Waveguide::heap_bytes(),
            InstrumentKind::GrainBank | InstrumentKind::LoopBank => {
                core::mem::size_of::<SampleVoice>()
            }
            _ => 0,
        }
    }

    // Reinitializes existing storage at a note boundary; no heap allocation.
    pub(super) fn start(
        &mut self,
        kind: InstrumentKind,
        rate: u32,
        hz: f32,
        p: [f32; 3],
        seed: u32,
    ) -> Option<()> {
        match self {
            Self::Additive(engine) => *engine = additive(rate, hz, p)?,
            Self::Fm(engine, control) => (*engine, *control) = fm(rate, hz, p)?,
            Self::Wavetable(engine) => *engine = wavetable(rate, hz, p)?,
            Self::Voice(engine, control) => {
                engine.reset(seed);
                *control = voice(rate, hz, p)?;
            }
            Self::Tract(engine, control, body) => {
                engine.reset(seed);
                *control = voice(rate, hz, p)?;
                body.set_shape(tract(p[2])?);
            }
            Self::Shaker(engine) => {
                *engine = shaker(rate, p, seed)?;
                engine.shake(1.0);
            }
            Self::Struck(engine) => {
                **engine = struck(kind, rate, hz, p)?;
                engine.strike(1.0);
            }
            Self::Drip(engine) => {
                *engine = drip(rate, hz, p, seed)?;
                engine.trigger(1.0);
            }
            Self::Particle(engine) => **engine = particle(rate, hz, p, seed)?,
            Self::Waveguide(engine) => engine.start(rate, hz, p, seed)?,
            Self::Sample(engine) => **engine = SampleVoice::new(kind, rate, hz, p, seed)?,
        }
        Some(())
    }

    pub(super) fn tick(&mut self) -> [f32; 2] {
        let value = match self {
            Self::Additive(engine) => engine.tick(),
            Self::Fm(engine, control) => engine.tick(*control),
            Self::Wavetable(engine) => engine.tick().unwrap_or(0.0),
            Self::Voice(engine, control) => engine.tick(*control),
            Self::Tract(engine, control, body) => body.tick(engine.tick(*control)),
            Self::Shaker(engine) => engine.tick(),
            Self::Struck(engine) => return engine.tick(),
            Self::Drip(engine) => engine.tick(),
            Self::Particle(engine) => engine.tick(false),
            Self::Waveguide(engine) => engine.tick(),
            Self::Sample(engine) => return engine.tick(),
        };
        [value; 2]
    }
}
