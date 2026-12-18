//! Shared sample-domain adapter for small, independently owned stereo effects.
use rove_dsp::{
    dynamics::{
        gate::{Expander, Expansion, Gate, GateControl},
        transient::{Control as TransientControl, TransientShaper},
    },
    filter::morph::MorphFilter,
    nonlinear::exciter::{Control as ExciterControl, StereoExciter},
    stereo::{Crossfeed, Width},
    Ramp,
};
use rove_sdk::{AudioConfig, PrepareError, Processor};

mod tone;
use tone::Tone;

mod character;
use character::Character;

mod color;
use color::Color;

mod delays;
use delays::Delays;

mod space;
use space::Space;

mod frames;
use frames::Frames;
mod spectral_pair;
use spectral_pair::SpectralPair;

mod capture_effects;
use capture_effects::CaptureEffects;

mod multiband;
use multiband::Bands;

mod catalog;
pub use catalog::{Effect, Spec};

enum Kernel {
    Width(Width),
    Crossfeed(Crossfeed),
    Transient(TransientShaper),
    Exciter(StereoExciter),
    MorphFilter(Option<[MorphFilter; 2]>),
    Gate(Option<Gate>),
    Expander(Option<Expander>),
    Bands(Option<Bands>),
    Color(Option<Color>),
    Character(Character),
    Tone(Option<Tone>),
    Delay(Option<Box<Delays>>),
    Space(Option<Box<Space>>),
    Frames(Option<Box<Frames>>),
    SpectralPair(Option<SpectralPair>),
    Capture(Option<CaptureEffects>),
}

impl Kernel {
    fn new(effect: Effect, rate: u32) -> Self {
        match effect {
            Effect::Width => Self::Width(Width::default()),
            Effect::Crossfeed => Self::Crossfeed(Crossfeed::default()),
            Effect::Transient => Self::Transient(TransientShaper::default()),
            Effect::Exciter => Self::Exciter(StereoExciter::default()),
            Effect::MorphFilter => Self::MorphFilter(
                MorphFilter::new(0.1, 1.0)
                    .zip(MorphFilter::new(0.1, 1.0))
                    .map(|(left, right)| [left, right]),
            ),
            Effect::Gate => {
                Self::Gate(GateControl::new(0.05, 0.025, 1.0, 0.01, 0.01, 0).map(Gate::new))
            }
            Effect::Expander => {
                Self::Expander(Expansion::new(0.1, 0.0, 0.1, 0.01, 0.01).map(Expander::new))
            }
            Effect::ThreeBand | Effect::MultibandCompressor | Effect::MultibandExpander => {
                Self::Bands(Bands::new(effect, rate.max(8000)))
            }
            Effect::PeakBank
            | Effect::VowelMorph
            | Effect::AdaaHard
            | Effect::AdaaSoft
            | Effect::AdaaRectify
            | Effect::Tremolo
            | Effect::RingMod
            | Effect::AutoPan => Self::Color(Color::new(effect, rate)),
            Effect::PoleLow
            | Effect::PoleHigh
            | Effect::SvfNotch
            | Effect::SvfAllpass
            | Effect::SndPeak
            | Effect::SndFormant
            | Effect::DcReject
            | Effect::DirectHard
            | Effect::DirectSoft
            | Effect::DirectFold => Self::Tone(Tone::new(effect, rate)),
            Effect::DaisyDecimate
            | Effect::DaisyFold
            | Effect::DaisyDrive
            | Effect::WarpsFold
            | Effect::WarpsAnalog
            | Effect::WarpsDigital
            | Effect::WarpsXor
            | Effect::WarpsCompare
            | Effect::WarpsFade => Self::Character(Character::new(effect)),
            Effect::SndChorus
            | Effect::DaisyFlanger
            | Effect::DaisyChorus
            | Effect::DaisyPhaser
            | Effect::ClockEcho
            | Effect::MultiEcho
            | Effect::CombDelay
            | Effect::Decorrelate => Self::Delay(Delays::new(effect, rate).map(Box::new)),
            Effect::Diffusion
            | Effect::SpringReverb
            | Effect::PlateReverb
            | Effect::ShimmerReverb
            | Effect::PitchUp
            | Effect::PitchDown
            | Effect::PitchFifth
            | Effect::ShortConvolution => Self::Space(Space::new(effect, rate).map(Box::new)),
            Effect::SpectralGate
            | Effect::SpectralBlur
            | Effect::MagnitudeHold
            | Effect::PhaseHold
            | Effect::SpectralComp
            | Effect::HarmonicMask
            | Effect::SpectralEcho => Self::Frames(Frames::new(effect).map(Box::new)),
            Effect::CrossSpectrum | Effect::MorphSpectrum | Effect::OnsetGate => {
                Self::SpectralPair(SpectralPair::new(effect))
            }
            Effect::LiveGrains
            | Effect::ReverseGrains
            | Effect::CaptureLoop
            | Effect::Lookahead
            | Effect::PartitionedConv => Self::Capture(CaptureEffects::new(effect)),
        }
    }

    fn ready(&self) -> bool {
        match self {
            Self::MorphFilter(kernel) => kernel.is_some(),
            Self::Gate(kernel) => kernel.is_some(),
            Self::Expander(kernel) => kernel.is_some(),
            Self::Bands(kernel) => kernel.is_some(),
            Self::Color(kernel) => kernel.is_some(),
            Self::Tone(kernel) => kernel.is_some(),
            Self::Delay(kernel) => kernel.is_some(),
            Self::Space(kernel) => kernel.is_some(),
            Self::Frames(kernel) => kernel.is_some(),
            Self::SpectralPair(kernel) => kernel.is_some(),
            Self::Capture(kernel) => kernel.is_some(),
            _ => true,
        }
    }

    fn tick(&mut self, input: [f32; 2], p: [f32; 4], rate: f32) -> [f32; 2] {
        let [l, r] = input;
        let [a, b, c, d] = p;
        // Backward-Euler one-pole coefficient; bounded without transcendental work.
        let coefficient = |hz: f32| {
            let x = core::f32::consts::TAU * hz / rate;
            x / (1.0 + x)
        };
        match self {
            Self::Width(kernel) => {
                kernel.set(a, 0);
                kernel.tick(l, r)
            }
            Self::Crossfeed(kernel) => kernel.tick(l, r, 1.0 - coefficient(a), b).unwrap_or(input),
            Self::Transient(kernel) => {
                let fast = 1.0 / (0.001 * rate);
                let slow = 1.0 / (0.05 * rate);
                TransientControl::new(fast, slow, a, b)
                    .map_or(input, |control| kernel.tick(l, r, control))
            }
            Self::Exciter(kernel) => {
                ExciterControl::new(coefficient(a), coefficient(10.0), b, c, d)
                    .map_or(input, |control| kernel.tick(input, control))
            }
            Self::MorphFilter(kernel) => {
                let Some(filters) = kernel else {
                    return input;
                };
                let normalized = (a / rate).min(0.45);
                let Some(g) = rove_dsp::stmlib::filter::accurate_tan(normalized) else {
                    return input;
                };
                let mut output = input;
                for (sample, filter) in output.iter_mut().zip(filters) {
                    if filter.configure(f64::from(g), f64::from(b)).is_some() {
                        let dry = rove_dsp::finite_sample(*sample);
                        let wet = filter.tick(dry, f64::from(c)).unwrap_or(dry);
                        *sample = rove_dsp::finite_sample(dry + (wet - dry) * d);
                    }
                }
                output
            }
            Self::Gate(kernel) => {
                let Some(gate) = kernel else {
                    return input;
                };
                let attack = 1.0 / (0.002 * rate).max(1.0);
                let release = 1.0 / (0.03 * rate).max(1.0);
                let hold = (c * rate / 1000.0).round() as u32;
                let Some(control) = GateControl::new(a, a * b, d, attack, release, hold) else {
                    return input;
                };
                gate.configure(control);
                let peak = rove_dsp::finite_sample(l)
                    .abs()
                    .max(rove_dsp::finite_sample(r).abs());
                gate.tick(input, peak)
            }
            Self::Expander(kernel) => {
                let Some(expander) = kernel else {
                    return input;
                };
                let attack = 1.0 / (0.005 * rate).max(1.0);
                let release = 1.0 / (d * rate / 1000.0).max(1.0);
                let Some(control) = Expansion::new(a, b, c, attack, release) else {
                    return input;
                };
                expander.configure(control);
                expander.tick(input)
            }
            Self::Bands(kernel) => kernel
                .as_mut()
                .map_or(input, |bands| bands.tick(input, p, rate)),
            Self::Color(kernel) => kernel
                .as_mut()
                .map_or(input, |color| color.tick(input, p, rate)),
            Self::Character(kernel) => kernel.tick(input, p),
            Self::Tone(kernel) => kernel
                .as_mut()
                .map_or(input, |tone| tone.tick(input, p, rate)),
            Self::Delay(kernel) => kernel
                .as_mut()
                .map_or(input, |delay| delay.tick(input, p, rate)),
            Self::Space(kernel) => kernel.as_mut().map_or(input, |space| space.tick(input, p)),
            Self::Frames(kernel) => kernel
                .as_mut()
                .map_or(input, |frames| frames.tick(input, p, rate)),
            Self::SpectralPair(kernel) => kernel
                .as_mut()
                .map_or(input, |engine| engine.tick(input, p, rate)),
            Self::Capture(kernel) => kernel
                .as_mut()
                .map_or(input, |effect| effect.tick(input, p, rate)),
        }
    }
}

/// Controls use physical values; modulation is a separate signed normalized offset.
/// All kernels use prepared, bounded state and sample-counted 5 ms base ramps.
pub struct Adapter {
    effect: Effect,
    kernel: Kernel,
    base: [f32; 4],
    ramps: [Ramp; 4],
    offsets: [f32; 4],
    rate: u32,
}

impl Adapter {
    pub fn native_buffer_bytes(effect: Effect) -> u64 {
        (core::mem::size_of::<Self>()
            + Color::heap_bytes(effect)
            + Delays::heap_bytes(effect)
            + Space::heap_bytes(effect)
            + Frames::heap_bytes(effect)
            + CaptureEffects::heap_bytes(effect)
            + SpectralPair::heap_bytes(effect)) as u64
    }

    pub fn new(effect: Effect) -> Self {
        let mut base = [0.0; 4];
        for (value, spec) in base.iter_mut().zip(effect.specs()) {
            *value = spec.default;
        }
        Self {
            effect,
            kernel: Kernel::new(effect, 48000),
            base,
            ramps: base.map(Ramp::new),
            offsets: [0.0; 4],
            rate: 0,
        }
    }
}

impl Processor for Adapter {
    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError> {
        if !(8000..=192000).contains(&config.sample_rate) || config.max_frames == 0 {
            return Err(PrepareError::InvalidConfig);
        }
        let kernel = Kernel::new(self.effect, config.sample_rate);
        if !kernel.ready() {
            return Err(PrepareError::InvalidConfig);
        }
        self.rate = config.sample_rate;
        self.kernel = kernel;
        self.ramps = self.base.map(Ramp::new);
        self.offsets.fill(0.0);
        Ok(())
    }

    fn set_parameter(&mut self, id: u32, value: f32) -> bool {
        let i = id as usize;
        let Some(spec) = self.effect.specs().get(i) else {
            return false;
        };
        if !(spec.min..=spec.max).contains(&value) {
            return false;
        }
        if self.base[i] != value {
            self.base[i] = value;
            self.ramps[i].set(value, self.rate / 200);
        }
        true
    }

    fn supports_modulation(&self, id: u32) -> bool {
        self.effect.specs().get(id as usize).is_some()
    }

    fn set_modulation(&mut self, id: u32, offset: f32) -> bool {
        if !self.supports_modulation(id) || !(-1.0..=1.0).contains(&offset) {
            return false;
        }
        self.offsets[id as usize] = offset;
        true
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        if self.rate == 0 {
            return;
        }
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let mut effective = [0.0; 4];
            for (i, spec) in self.effect.specs().iter().enumerate() {
                effective[i] = (self.ramps[i].tick() + self.offsets[i] * (spec.max - spec.min))
                    .clamp(spec.min, spec.max);
            }
            [*l, *r] = self.kernel.tick([*l, *r], effective, self.rate as f32);
        }
    }
}
