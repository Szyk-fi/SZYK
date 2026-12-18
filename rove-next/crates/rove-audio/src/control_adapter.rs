//! Independently prepared sample-domain modulation and sequencing cartridges.
use rove_dsp::{
    bastl::{rungler::Rungler, Feed},
    sndkit::{
        euclid::{Euclid, Pattern},
        modulators::{Jitter, RandomLine, Rate},
        Metro, TriggerDivider,
    },
    soundpipe::{
        envelopes::{Ahr, AhrControl, ExponentialAhr, ExponentialControl},
        sequence::{Order, TableSequence},
        CountMode, ProbabilityGate, ProbabilityMode, TimedGate, TriggerCounter, TriggerRandom,
    },
};
use rove_sdk::{
    signal::{Kind, Port, SignalProcessor},
    AudioConfig, PrepareError,
};

mod catalog;
mod extra;
mod utility;
pub use catalog::{ControlKind, Spec};
use extra::Extra;
use utility::Utility;

const SEED: u32 = 0x524f_5645;
const STEPS: [f32; 8] = [0.0, 0.25, 0.5, 0.75, 0.5, 0.875, 0.375, 1.0];

const RESET: Port = Port {
    id: "reset",
    kind: Kind::Trigger,
};
const CLOCK: Port = Port {
    id: "clock",
    kind: Kind::Trigger,
};
const CLOCKED: [Port; 2] = [CLOCK, RESET];
const FREE: [Port; 1] = [RESET];
const PULSE: [Port; 1] = [Port {
    id: "pulse",
    kind: Kind::Trigger,
}];
const GATE: [Port; 1] = [Port {
    id: "gate",
    kind: Kind::Gate,
}];
const CV: [Port; 1] = [Port {
    id: "cv",
    kind: Kind::Cv,
}];

impl ControlKind {
    pub fn inputs(self) -> &'static [Port] {
        if let Some(ports) = utility::inputs(self).or_else(|| extra::inputs(self)) {
            return ports;
        }
        match self {
            Self::Metro | Self::Line | Self::Jitter => &FREE,
            _ => &CLOCKED,
        }
    }

    pub fn outputs(self) -> &'static [Port] {
        if let Some(ports) = utility::outputs(self).or_else(|| extra::outputs(self)) {
            return ports;
        }
        match self {
            Self::Metro | Self::Divider | Self::Euclid | Self::Probability => &PULSE,
            Self::Timed => &GATE,
            _ => &CV,
        }
    }
}

enum Kernel {
    Metro(Metro),
    Divider(TriggerDivider),
    Euclid(Euclid),
    Timed(TimedGate),
    Probability(ProbabilityGate),
    Random(TriggerRandom),
    Line(RandomLine),
    Jitter(Jitter),
    Counter(TriggerCounter, i32),
    Rungler(Rungler),
    Sequence(TableSequence<'static>),
    Ahr(Ahr),
    Exponential(ExponentialAhr),
    Extra(Extra),
    Utility(Utility),
}

fn pulse(value: bool) -> f32 {
    f32::from(u8::from(value))
}

fn duration(ms: f32, rate: u32) -> u32 {
    (ms * rate as f32 / 1000.0).round() as u32
}

fn coefficient(ms: f32, rate: u32) -> f32 {
    (1000.0 / (ms * rate as f32)).clamp(0.000001, 1.0)
}

impl Kernel {
    fn new(kind: ControlKind, rate: u32, p: [f32; 3]) -> Option<Self> {
        let [a, b, c] = p;
        Some(match kind {
            ControlKind::Metro => Self::Metro(Metro::new(rate, a)?),
            ControlKind::Divider => Self::Divider(TriggerDivider::default()),
            ControlKind::Euclid => Self::Euclid(Euclid::new(Pattern::new(5, 16, 0)?)),
            ControlKind::Timed => Self::Timed(TimedGate::default()),
            ControlKind::Probability => Self::Probability(ProbabilityGate::new(SEED)),
            ControlKind::RandomHold => Self::Random(TriggerRandom::new(SEED)),
            ControlKind::Line => Self::Line(RandomLine::new(SEED)),
            ControlKind::Jitter => Self::Jitter(Jitter::new(SEED, SEED ^ 123)),
            ControlKind::Counter => {
                let length = a.round() as i32;
                Self::Counter(TriggerCounter::new(length, CountMode::Loop)?, length)
            }
            ControlKind::Rungler => Self::Rungler(Rungler::new(0b1011_0010, SEED)),
            ControlKind::Sequence => Self::Sequence(TableSequence::new(&STEPS, SEED)?),
            ControlKind::Ahr => Self::Ahr(Ahr::new(AhrControl::new(
                duration(a, rate),
                duration(b, rate),
                duration(c, rate),
            )?)),
            ControlKind::ExpAhr => Self::Exponential(ExponentialAhr::new(ExponentialControl::new(
                duration(b, rate),
                coefficient(a, rate),
                coefficient(c, rate),
            )?)),
            ControlKind::Quantize
            | ControlKind::Deadband
            | ControlKind::DualHold
            | ControlKind::GateEdges
            | ControlKind::DustPulse => Self::Utility(Utility::new(kind, p)?),
            _ => Self::Extra(Extra::new(kind, p)?),
        })
    }

    fn tick(&mut self, p: [f32; 3], rate: u32, clock: bool) -> f32 {
        let [a, b, c] = p;
        match self {
            Self::Metro(engine) => {
                engine.set_frequency(rate, a);
                pulse(engine.tick())
            }
            Self::Divider(engine) => {
                let division = a.round() as u32;
                engine.configure(division, (b.round() as u32).min(division - 1));
                pulse(engine.tick(clock))
            }
            Self::Euclid(engine) => {
                if clock {
                    let steps = a.round() as u8;
                    if let Some(pattern) =
                        Pattern::new((b.round() as u8).min(steps), steps, c.round() as u8)
                    {
                        engine.set_pattern(pattern);
                    }
                }
                pulse(engine.tick(clock))
            }
            Self::Timed(engine) => pulse(engine.tick(clock, duration(a, rate))),
            Self::Probability(engine) => {
                engine.configure(a, ProbabilityMode::Pulse);
                pulse(engine.tick(clock))
            }
            Self::Random(engine) => {
                engine.configure(0.0, a);
                engine.tick(clock)
            }
            Self::Line(engine) => {
                Rate::new(f64::from(a) / f64::from(rate)).map_or(0.0, |step| engine.tick(step) * b)
            }
            Self::Jitter(engine) => {
                let scale = 1.0 / f64::from(rate);
                let Some(minimum) = Rate::new(f64::from(a) * scale * 0.1) else {
                    return 0.0;
                };
                let Some(maximum) = Rate::new(f64::from(a) * scale) else {
                    return 0.0;
                };
                let Some(change) = Rate::new(f64::from(b) * scale) else {
                    return 0.0;
                };
                engine.tick(minimum, maximum, change).unwrap_or(0.0) * c
            }
            Self::Counter(engine, previous) => {
                let length = a.round() as i32;
                if length != *previous {
                    engine.configure(length, CountMode::Loop);
                    *previous = length;
                }
                engine.tick(clock).max(0) as f32 / (length - 1) as f32
            }
            Self::Rungler(engine) => {
                if clock {
                    let feed = match a.round() as u8 {
                        0 => Feed::Same,
                        1 => Feed::Invert,
                        _ => Feed::Random,
                    };
                    engine.step(feed)
                } else {
                    engine.output()
                }
            }
            Self::Sequence(engine) => {
                let order = if a >= 0.5 {
                    Order::Shuffle
                } else {
                    Order::Sequential
                };
                engine.tick(clock, order) * b
            }
            Self::Ahr(engine) => {
                if clock {
                    if let Some(control) =
                        AhrControl::new(duration(a, rate), duration(b, rate), duration(c, rate))
                    {
                        engine.configure(control);
                    }
                }
                engine.tick(clock)
            }
            Self::Exponential(engine) => {
                if clock {
                    if let Some(control) = ExponentialControl::new(
                        duration(b, rate),
                        coefficient(a, rate),
                        coefficient(c, rate),
                    ) {
                        engine.configure(control);
                    }
                }
                engine.tick(clock)
            }
            Self::Extra(_) | Self::Utility(_) => 0.0,
        }
    }
}

pub struct Adapter {
    kind: ControlKind,
    kernel: Option<Kernel>,
    values: [f32; 3],
    rate: u32,
    clock_high: bool,
    reset_high: bool,
}

impl Adapter {
    pub fn native_buffer_bytes(kind: ControlKind) -> u64 {
        let extra = if kind == ControlKind::Curve {
            core::mem::size_of::<rove_dsp::sndkit::control::ExponentialMap>()
        } else {
            0
        };
        (core::mem::size_of::<Self>() + extra) as u64
    }

    pub fn new(kind: ControlKind) -> Self {
        let mut values = [0.0; 3];
        for (value, spec) in values.iter_mut().zip(kind.specs()) {
            *value = spec.default;
        }
        Self {
            kind,
            kernel: None,
            values,
            rate: 0,
            clock_high: false,
            reset_high: false,
        }
    }
}

impl SignalProcessor for Adapter {
    fn inputs(&self) -> &'static [Port] {
        self.kind.inputs()
    }

    fn outputs(&self) -> &'static [Port] {
        self.kind.outputs()
    }

    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError> {
        if !(8000..=192000).contains(&config.sample_rate) || config.max_frames == 0 {
            return Err(PrepareError::InvalidConfig);
        }
        self.kernel = Some(
            Kernel::new(self.kind, config.sample_rate, self.values)
                .ok_or(PrepareError::InvalidConfig)?,
        );
        self.rate = config.sample_rate;
        self.clock_high = false;
        self.reset_high = false;
        Ok(())
    }

    fn set_control(&mut self, id: u32, value: f32) -> bool {
        let Some(spec) = self.kind.specs().get(id as usize) else {
            return false;
        };
        if !(spec.min..=spec.max).contains(&value) {
            return false;
        }
        self.values[id as usize] = value;
        true
    }

    fn tick(&mut self, inputs: &[f32], outputs: &mut [f32]) {
        outputs.fill(0.0);
        let ports = self.kind.inputs();
        if self.rate == 0
            || inputs.len() != ports.len()
            || outputs.len() != self.kind.outputs().len()
        {
            return;
        }
        let clock = ports
            .first()
            .is_some_and(|p| p.id == "clock" || p.id == "up")
            && inputs.first() == Some(&1.0);
        let reset = inputs.last() == Some(&1.0);
        let trigger = clock && !self.clock_high;
        let restart = reset && !self.reset_high;
        self.clock_high = clock;
        self.reset_high = reset;
        if restart {
            // Stateless prepared curve needs no reset or allocation.
            if self.kind != ControlKind::Curve {
                self.kernel = Kernel::new(self.kind, self.rate, self.values);
            }
            return;
        }
        match &mut self.kernel {
            Some(Kernel::Utility(engine)) => {
                engine.tick(self.values, self.rate, inputs, outputs);
            }
            Some(Kernel::Extra(engine)) => {
                engine.tick(self.values, self.rate, trigger, inputs, outputs);
            }
            Some(kernel) => {
                if let [output] = outputs {
                    *output = kernel.tick(self.values, self.rate, trigger);
                }
            }
            None => {}
        }
        for (port, output) in self.kind.outputs().iter().zip(outputs) {
            *output = port.kind.sanitize(*output);
        }
    }
}
