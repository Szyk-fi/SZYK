//! Original Tides 1 control waves with explicit host gate and freeze inputs.
use rove_dsp::{
    stmlib::Gate,
    tides_classic::{breakpoint, waveform},
};
use rove_sdk::{
    signal::{Kind, Port, SignalProcessor},
    AudioConfig, PrepareError,
};

pub const INPUTS: [Port; 3] = [
    Port {
        id: "gate",
        kind: Kind::Gate,
    },
    Port {
        id: "freeze",
        kind: Kind::Gate,
    },
    Port {
        id: "rate_mod",
        kind: Kind::Cv,
    },
];
pub const OUTPUTS: [Port; 4] = [
    Port {
        id: "unipolar",
        kind: Kind::Cv,
    },
    Port {
        id: "bipolar",
        kind: Kind::Cv,
    },
    Port {
        id: "attack_end",
        kind: Kind::Gate,
    },
    Port {
        id: "release_end",
        kind: Kind::Trigger,
    },
];

pub struct ClassicTide {
    values: [f32; 4],
    phase: f64,
    running: bool,
    completed: bool,
    gate: Gate,
    held: [f32; 4],
    rate: u32,
}

impl Default for ClassicTide {
    fn default() -> Self {
        Self {
            values: [1.0, 0.5, 0.5, 1.0],
            phase: 0.0,
            running: true,
            completed: false,
            gate: Gate::Low,
            held: [0.0; 4],
            rate: 0,
        }
    }
}

impl SignalProcessor for ClassicTide {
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
            running: values[3].round() == 1.0,
            rate: config.sample_rate,
            ..Self::default()
        };
        Ok(())
    }

    fn set_control(&mut self, id: u32, value: f32) -> bool {
        let bounds = match id {
            0 => 0.01..=100.0,
            1 | 2 => 0.0..=1.0,
            3 => 0.0..=2.0,
            _ => return false,
        };
        if !bounds.contains(&value) {
            return false;
        }
        let Some(slot) = self.values.get_mut(id as usize) else {
            return false;
        };
        if id == 3 && slot.round() != value.round() {
            self.phase = 0.0;
            self.running = value.round() == 1.0;
            self.completed = false;
            self.held = [0.0; 4];
        }
        *slot = value;
        true
    }

    fn tick(&mut self, inputs: &[f32], outputs: &mut [f32]) {
        outputs.fill(0.0);
        let ([gate, freeze, modulation], [uni, bi, attack, release]) = (inputs, outputs) else {
            return;
        };
        if self.rate == 0 {
            return;
        }
        let gate = self.gate.tick(*gate == 1.0);
        if *freeze == 1.0 {
            [*uni, *bi, *attack, *release] = self.held;
            *release = 0.0;
            return;
        }
        let [hz, width, shape, mode] = self.values;
        let mode = mode.round() as u8;
        if gate == Gate::Rising {
            self.phase = 0.0;
            self.running = true;
            self.completed = false;
        }
        if self.completed {
            *release = 1.0;
            self.completed = false;
        }
        let increment =
            f64::from(hz * (1.0 + 0.5 * Kind::Cv.sanitize(*modulation))) / f64::from(self.rate);
        let edge = increment.clamp(0.000001, 0.49);
        let split = f64::from(breakpoint(width).unwrap_or(0.5)).clamp(edge, 1.0 - edge);
        let sustain = mode == 2 && matches!(gate, Gate::High | Gate::Rising) && self.phase >= split;
        if sustain {
            self.phase = split;
        }
        if self.running {
            let warped = if self.phase <= split {
                0.5 * self.phase / split
            } else {
                0.5 + 0.5 * (self.phase - split) / (1.0 - split)
            };
            [*uni, *bi] = waveform(warped.clamp(0.0, 1.0) as f32, shape).unwrap_or([0.0; 2]);
            *attack = if self.phase >= split { 1.0 } else { 0.0 };
            if !sustain {
                self.phase += increment;
                if self.phase >= 1.0 {
                    self.completed = true;
                    if mode == 1 {
                        self.phase -= 1.0;
                    } else {
                        self.running = false;
                        self.phase = 0.0;
                    }
                }
            }
        } else {
            *attack = 1.0;
        }
        self.held = [*uni, *bi, *attack, *release];
    }
}
