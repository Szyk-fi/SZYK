//! Bounded waveguide instruments, with a preallocated retunable ring.
use super::InstrumentKind;
use rove_dsp::{
    finite_sample,
    physical_excitation::coupled::{BowedStringEngine, ReedPipeEngine},
    stmlib::Random,
};

const CAPACITY: usize = 8192;
type Memory = Box<[f32]>;

enum Engine {
    Bow(BowedStringEngine<Memory>),
    Reed(ReedPipeEngine<Memory>),
}

pub(super) struct Waveguide {
    engine: Engine,
    random: Random,
    color: f32,
    shape: f32,
    previous: f32,
    dc: f32,
    pole: f32,
}

impl Waveguide {
    pub(super) fn new(kind: InstrumentKind, rate: u32, p: [f32; 3]) -> Option<Self> {
        let memory = vec![0.0; CAPACITY].into_boxed_slice();
        let engine = match kind {
            InstrumentKind::Bow => Engine::Bow(BowedStringEngine::new(memory, 0.96, 0.1)?),
            InstrumentKind::Reed => Engine::Reed(ReedPipeEngine::new(memory, 0.95, 0.1)?),
            _ => return None,
        };
        let mut voice = Self {
            engine,
            random: Random::new(0),
            color: 0.0,
            shape: 0.0,
            previous: 0.0,
            dc: 0.0,
            pole: 0.0,
        };
        voice.start(rate, 220.0, p, 0)?;
        Some(voice)
    }

    pub(super) fn heap_bytes() -> usize {
        core::mem::size_of::<Self>() + CAPACITY * core::mem::size_of::<f32>()
    }

    pub(super) fn start(&mut self, rate: u32, hz: f32, p: [f32; 3], seed: u32) -> Option<()> {
        let [_, color, shape] = p;
        let damping = 0.03 + 0.25 * (1.0 - shape);
        let feedback = 0.90 + 0.09 * shape;
        let length = |divisor: f32| {
            (rate as f32 / (divisor * hz))
                .round()
                .clamp(4.0, CAPACITY as f32) as usize
        };
        let accepted = match &mut self.engine {
            Engine::Bow(engine) => engine.retune(length(1.0), feedback, damping),
            Engine::Reed(engine) => engine.retune(length(2.0), feedback, damping),
        };
        if !accepted {
            return None;
        }
        self.color = color;
        self.shape = shape;
        self.random = Random::new(seed);
        self.previous = 0.0;
        self.dc = 0.0;
        self.pole = 1.0 / (1.0 + core::f32::consts::TAU * 12.0 / rate as f32);
        Some(())
    }

    pub(super) fn tick(&mut self) -> f32 {
        let noise = 2.0 * self.random.unit() - 1.0;
        let value = match &mut self.engine {
            Engine::Bow(engine) => {
                let speed = (0.25 + 0.55 * self.color + 0.03 * noise).clamp(-1.0, 1.0);
                engine.tick(speed, 0.2 + 0.7 * self.shape)
            }
            Engine::Reed(engine) => {
                engine.tick(0.2 + 0.5 * self.color, 0.5 + 2.0 * self.shape, noise)
            }
        }
        .unwrap_or(0.0);
        // Reject static pressure offsets rather than sending DC to the output.
        self.dc = finite_sample(value - self.previous + self.pole * self.dc);
        self.previous = value;
        self.dc.clamp(-1.0, 1.0)
    }
}
