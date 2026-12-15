//! Single-bus Morph adapter with a real internal harmonic carrier.
//! The separate two-input Morph core does not imply host sidechain support.
use crate::morph::{Control, Morph};
use rove_dsp::{msfa::sine::Sine, Ramp};
use rove_sdk::{AudioConfig, PrepareError, Processor};

pub const MODE: u32 = 0;
pub const DEPTH: u32 = 1;
pub const FREQUENCY: u32 = 2;
pub const HARMONICS: u32 = 3;
pub const ATTACK: u32 = 4;
pub const RELEASE: u32 = 5;
pub const MIX: u32 = 6;
pub const GAIN: u32 = 7;

pub const BOUNDS: [(f32, f32, f32); 8] = [
    (0.0, 4.0, 1.0),
    (0.0, 1.0, 1.0),
    (0.1, 2000.0, 110.0),
    (0.0, 1.0, 0.7),
    (1.0, 100.0, 5.0),
    (10.0, 500.0, 80.0),
    (0.0, 1.0, 0.5),
    (0.0, 1.0, 0.8),
];

fn coefficient(rate: u32, ms: f32) -> f32 {
    1.0 / (f64::from(rate) * f64::from(ms) * 0.001).max(1.0) as f32
}

struct Carrier {
    table: Sine,
    phase: f64,
}

impl Carrier {
    fn new() -> Self {
        Self {
            table: Sine::new(),
            phase: 0.0,
        }
    }

    fn tick(&mut self, increment: f64, harmonics: f32) -> f32 {
        let phase = (self.phase * 16_777_216.0) as u32;
        let sample = |multiple| {
            self.table.lookup(phase.wrapping_mul(multiple)) as f32 / 16_777_216.0
        };
        let fundamental = sample(1);
        let overtone = sample(2) * 0.5 + sample(3) / 3.0 + sample(4) * 0.25;
        let output = (fundamental + harmonics * overtone) / (1.0 + harmonics * (13.0 / 12.0));
        self.phase += increment;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        output
    }
}

pub struct MorphEffect {
    engine: Option<Morph>,
    carrier: Carrier,
    base: [f32; 8],
    ramps: [Ramp; 8],
    offsets: [f32; 8],
    attack: f32,
    release: f32,
    rate: u32,
}

impl Default for MorphEffect {
    fn default() -> Self {
        let base = BOUNDS.map(|(_, _, v)| v);
        Self {
            engine: None,
            carrier: Carrier::new(),
            base,
            ramps: base.map(Ramp::new),
            offsets: [0.0; 8],
            attack: 1.0,
            release: 1.0,
            rate: 0,
        }
    }
}

impl Processor for MorphEffect {
    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError> {
        if config.max_frames == 0 {
            return Err(PrepareError::InvalidConfig);
        }
        let engine = Morph::new(config.sample_rate).ok_or(PrepareError::InvalidConfig)?;
        self.engine = Some(engine);
        self.rate = config.sample_rate;
        self.carrier.phase = 0.0;
        self.ramps = self.base.map(Ramp::new);
        self.offsets.fill(0.0);
        self.attack = coefficient(self.rate, self.base[ATTACK as usize]);
        self.release = coefficient(self.rate, self.base[RELEASE as usize]);
        Ok(())
    }

    fn set_parameter(&mut self, id: u32, value: f32) -> bool {
        let Some(&(min, max, _)) = BOUNDS.get(id as usize) else {
            return false;
        };
        if !(min..=max).contains(&value) {
            return false;
        }
        self.base[id as usize] = value;
        match id {
            ATTACK => {
                self.attack = coefficient(self.rate, value);
                true
            }
            RELEASE => {
                self.release = coefficient(self.rate, value);
                true
            }
            _ => self.ramps[id as usize].set(value, self.rate / 100),
        }
    }

    fn supports_modulation(&self, id: u32) -> bool {
        matches!(id, DEPTH | HARMONICS | MIX | GAIN)
    }

    fn set_modulation(&mut self, id: u32, offset: f32) -> bool {
        if !self.supports_modulation(id) || !(-1.0..=1.0).contains(&offset) {
            return false;
        }
        self.offsets[id as usize] = offset;
        true
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let Some(engine) = &mut self.engine else {
            return;
        };
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let values: [f32; 8] = core::array::from_fn(|i| {
                let (min, max, _) = BOUNDS[i];
                (self.ramps[i].tick() + self.offsets[i]).clamp(min, max)
            });
            let Some(control) = Control::new(
                values[MODE as usize],
                values[DEPTH as usize],
                values[MIX as usize],
                values[GAIN as usize],
                self.attack,
                self.release,
            ) else {
                continue;
            };
            let b = self.carrier.tick(
                f64::from(values[FREQUENCY as usize]) / f64::from(self.rate),
                values[HARMONICS as usize],
            );
            [*l, *r] = engine.tick([*l, *r], [b; 2], control);
        }
    }
}
