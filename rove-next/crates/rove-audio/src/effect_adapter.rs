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

mod multiband;
use multiband::Bands;

#[derive(Clone, Copy)]
pub struct Spec {
    pub id: &'static str,
    pub name: &'static str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
}

const fn spec(id: &'static str, name: &'static str, min: f32, max: f32, default: f32) -> Spec {
    Spec {
        id,
        name,
        min,
        max,
        default,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    Width,
    Crossfeed,
    Transient,
    Exciter,
    MorphFilter,
    Gate,
    Expander,
    ThreeBand,
    MultibandCompressor,
    MultibandExpander,
}

const WIDTH_SPECS: [Spec; 1] = [spec("width", "Stereo width", 0.0, 2.0, 1.0)];
const CROSSFEED_SPECS: [Spec; 2] = [
    spec("cutoff", "Crossfeed cutoff (Hz)", 100.0, 3000.0, 700.0),
    spec("mix", "Crossfeed mix", 0.0, 0.5, 0.0),
];
const TRANSIENT_SPECS: [Spec; 2] = [
    spec("attack", "Attack gain", -1.0, 1.0, 0.0),
    spec("sustain", "Sustain gain", -1.0, 1.0, 0.0),
];
const EXCITER_SPECS: [Spec; 4] = [
    spec("cutoff", "Exciter cutoff (Hz)", 200.0, 3500.0, 1500.0),
    spec("drive", "Drive", 0.0, 1.0, 0.5),
    spec("asymmetry", "Asymmetry", -1.0, 1.0, 0.0),
    spec("mix", "Residual amount", 0.0, 1.0, 0.0),
];

const MORPH_SPECS: [Spec; 4] = [
    spec("cutoff", "Cutoff (Hz)", 20.0, 18000.0, 1000.0),
    spec("damping", "Damping (1/Q)", 0.1, 4.0, 1.0),
    spec("morph", "Low / band / high", 0.0, 1.0, 0.0),
    spec("mix", "Dry / wet", 0.0, 1.0, 0.0),
];
const GATE_SPECS: [Spec; 4] = [
    spec("threshold", "Open threshold", 0.0001, 1.0, 0.05),
    spec("hysteresis", "Close threshold fraction", 0.0, 1.0, 0.5),
    spec("hold_ms", "Hold (ms)", 0.0, 500.0, 20.0),
    spec("floor", "Closed gain", 0.0, 1.0, 1.0),
];
const EXPANDER_SPECS: [Spec; 4] = [
    spec("threshold", "Threshold", 0.0001, 1.0, 0.1),
    spec("strength", "Expansion strength", 0.0, 1.0, 0.0),
    spec("floor", "Minimum gain", 0.0, 1.0, 0.1),
    spec("release_ms", "Gain recovery (ms)", 1.0, 500.0, 20.0),
];

const THREE_BAND_SPECS: [Spec; 4] = [
    spec("low_gain", "Low gain", 0.0, 2.0, 1.0),
    spec("mid_gain", "Mid gain", 0.0, 2.0, 1.0),
    spec("high_gain", "High gain", 0.0, 2.0, 1.0),
    spec("mix", "Dry / wet", 0.0, 1.0, 1.0),
];
const MULTIBAND_COMP_SPECS: [Spec; 4] = [
    spec("threshold", "Band threshold", 0.0001, 1.0, 0.25),
    spec("ratio", "Linear ratio", 1.0, 20.0, 1.0),
    spec("makeup", "Makeup gain", 0.0, 2.0, 1.0),
    spec("mix", "Dry / wet", 0.0, 1.0, 1.0),
];
const MULTIBAND_EXP_SPECS: [Spec; 4] = [
    spec("threshold", "Band threshold", 0.0001, 1.0, 0.1),
    spec("strength", "Expansion strength", 0.0, 1.0, 0.0),
    spec("floor", "Minimum gain", 0.0, 1.0, 0.1),
    spec("mix", "Dry / wet", 0.0, 1.0, 1.0),
];

impl Effect {
    pub const fn specs(self) -> &'static [Spec] {
        match self {
            Self::Width => &WIDTH_SPECS,
            Self::Crossfeed => &CROSSFEED_SPECS,
            Self::Transient => &TRANSIENT_SPECS,
            Self::Exciter => &EXCITER_SPECS,
            Self::MorphFilter => &MORPH_SPECS,
            Self::Gate => &GATE_SPECS,
            Self::Expander => &EXPANDER_SPECS,
            Self::ThreeBand => &THREE_BAND_SPECS,
            Self::MultibandCompressor => &MULTIBAND_COMP_SPECS,
            Self::MultibandExpander => &MULTIBAND_EXP_SPECS,
        }
    }
}

enum Kernel {
    Width(Width),
    Crossfeed(Crossfeed),
    Transient(TransientShaper),
    Exciter(StereoExciter),
    MorphFilter(Option<[MorphFilter; 2]>),
    Gate(Option<Gate>),
    Expander(Option<Expander>),
    Bands(Option<Bands>),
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
            Effect::Gate => Self::Gate(
                GateControl::new(0.05, 0.025, 1.0, 0.01, 0.01, 0).map(Gate::new),
            ),
            Effect::Expander => Self::Expander(
                Expansion::new(0.1, 0.0, 0.1, 0.01, 0.01).map(Expander::new),
            ),
            Effect::ThreeBand | Effect::MultibandCompressor | Effect::MultibandExpander => {
                Self::Bands(Bands::new(effect, rate.max(8000)))
            }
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
            Self::Crossfeed(kernel) => kernel
                .tick(l, r, 1.0 - coefficient(a), b)
                .unwrap_or(input),
            Self::Transient(kernel) => {
                let fast = 1.0 / (0.001 * rate);
                let slow = 1.0 / (0.05 * rate);
                TransientControl::new(fast, slow, a, b)
                    .map_or(input, |control| kernel.tick(l, r, control))
            }
            Self::Exciter(kernel) => ExciterControl::new(coefficient(a), coefficient(10.0), b, c, d)
                .map_or(input, |control| kernel.tick(input, control)),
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
            Self::Bands(kernel) => kernel.as_mut().map_or(input, |bands| bands.tick(input, p, rate)),
        }
    }
}

/// Controls use physical values; modulation is a separate signed normalized offset.
/// All kernels use fixed-size state and sample-counted 5 ms base ramps.
pub struct Adapter {
    effect: Effect,
    kernel: Kernel,
    base: [f32; 4],
    ramps: [Ramp; 4],
    offsets: [f32; 4],
    rate: u32,
}

impl Adapter {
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
        self.rate = config.sample_rate;
        self.kernel = Kernel::new(self.effect, self.rate);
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
                effective[i] = (self.ramps[i].tick()
                    + self.offsets[i] * (spec.max - spec.min))
                    .clamp(spec.min, spec.max);
            }
            [*l, *r] = self.kernel.tick([*l, *r], effective, self.rate as f32);
        }
    }
}
