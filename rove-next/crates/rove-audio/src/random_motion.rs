//! Clocked random gates and three held CV channels.
use rove_dsp::{
    marbles::{self, GateModel, Sequence},
    stmlib::Gate,
};
use rove_sdk::{
    signal::{Kind, Port, SignalProcessor},
    AudioConfig, PrepareError,
};

pub const INPUTS: [Port; 2] = [
    Port {
        id: "clock",
        kind: Kind::Gate,
    },
    Port {
        id: "reset",
        kind: Kind::Trigger,
    },
];
pub const OUTPUTS: [Port; 6] = [
    Port {
        id: "t1",
        kind: Kind::Trigger,
    },
    Port {
        id: "t2",
        kind: Kind::Trigger,
    },
    Port {
        id: "t3",
        kind: Kind::Trigger,
    },
    Port {
        id: "x1",
        kind: Kind::Cv,
    },
    Port {
        id: "x2",
        kind: Kind::Cv,
    },
    Port {
        id: "x3",
        kind: Kind::Cv,
    },
];
pub const DEFAULTS: [f32; 10] = [2.0, 0.0, 0.0, 0.5, 0.0, 8.0, 0.5, 1.0, 0.0, 0.0];
pub const BOUNDS: [(f32, f32); 10] = [
    (0.1, 100.0),
    (0.0, 1.0),
    (0.0, 2.0),
    (0.0, 1.0),
    (0.0, 1.0),
    (1.0, 16.0),
    (0.0, 1.0),
    (0.0, 1.0),
    (0.0, 48.0),
    (0.0, 1.0),
];

pub struct RandomMotion {
    values: [f32; 10],
    gates: Sequence,
    cv: Sequence,
    clock: Gate,
    reset: Gate,
    phase: f64,
    held: [f32; 3],
    rate: u32,
}

impl Default for RandomMotion {
    fn default() -> Self {
        Self {
            values: DEFAULTS,
            gates: Sequence::new(0x4d41_5242),
            cv: Sequence::new(0x4c45_5358),
            clock: Gate::Low,
            reset: Gate::Low,
            phase: 1.0,
            held: [0.0; 3],
            rate: 0,
        }
    }
}

impl SignalProcessor for RandomMotion {
    fn inputs(&self) -> &'static [Port] {
        &INPUTS
    }

    fn outputs(&self) -> &'static [Port] {
        &OUTPUTS
    }

    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError> {
        if !(8000..=192000).contains(&config.sample_rate) || config.max_frames == 0 {
            return Err(PrepareError::InvalidConfig);
        }
        let values = self.values;
        *self = Self {
            values,
            rate: config.sample_rate,
            ..Self::default()
        };
        Ok(())
    }

    fn set_control(&mut self, id: u32, value: f32) -> bool {
        let Some(&(min, max)) = BOUNDS.get(id as usize) else {
            return false;
        };
        if !(min..=max).contains(&value) {
            return false;
        }
        let Some(slot) = self.values.get_mut(id as usize) else {
            return false;
        };
        *slot = value;
        true
    }

    fn tick(&mut self, inputs: &[f32], outputs: &mut [f32]) {
        outputs.fill(0.0);
        let ([clock, reset], [t1, t2, t3, x1, x2, x3]) = (inputs, outputs) else {
            return;
        };
        if self.rate == 0 {
            return;
        }
        let [hz, external, model, bias, deja, length, center, spread, steps, correlation] =
            self.values;
        let clock = self.clock.tick(*clock == 1.0);
        let reset = self.reset.tick(*reset == 1.0);
        if reset == Gate::Rising {
            self.gates.reset();
            self.cv.reset();
            self.phase = 1.0;
            self.held = [0.0; 3];
        }
        let pulse = if external >= 0.5 {
            clock == Gate::Rising
        } else {
            self.phase += f64::from(hz) / f64::from(self.rate);
            if self.phase >= 1.0 {
                self.phase -= 1.0;
                true
            } else {
                false
            }
        };
        if pulse {
            let length = length.round() as usize;
            let model = match model.round() as u8 {
                0 => GateModel::Complementary,
                1 => GateModel::Independent,
                _ => GateModel::ThreeStates,
            };
            if let Some([a, b]) = self
                .gates
                .vector::<2>(length, deja)
                .and_then(|random| marbles::gates(model, random, bias))
            {
                *t1 = f32::from(u8::from(a));
                *t2 = 1.0;
                *t3 = f32::from(u8::from(b));
            }
            if let Some([a, b, c]) = self.cv.vector::<3>(length, deja) {
                let values = [a + (b - a) * correlation, b, c + (b - c) * correlation];
                self.held = values
                    .map(|u| marbles::cv(u, center, spread, steps.round() as u32).unwrap_or(0.0));
            }
        }
        [*x1, *x2, *x3] = self.held;
    }
}
