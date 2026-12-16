//! Streams-inspired CV utility with peak, optical and chaotic modes.
//! Host-normalized controls, not an emulation of the analog VCA/VCF.
use rove_dsp::streams::{self, Lorenz, PeakFollower};
use rove_sdk::{
    signal::{Kind, Port, SignalProcessor},
    AudioConfig, PrepareError,
};

pub const INPUTS: [Port; 2] = [
    Port {
        id: "excite",
        kind: Kind::Cv,
    },
    Port {
        id: "reset",
        kind: Kind::Trigger,
    },
];
pub const OUTPUTS: [Port; 2] = [
    Port {
        id: "gain",
        kind: Kind::Cv,
    },
    Port {
        id: "color",
        kind: Kind::Cv,
    },
];

pub struct ControlFlux {
    values: [f32; 5],
    rate: u32,
    follower: PeakFollower,
    lorenz: Lorenz,
    optical: f32,
    reset: bool,
    clock: u32,
    chaotic: [f32; 2],
}

impl Default for ControlFlux {
    fn default() -> Self {
        Self {
            values: [0.0, 0.01, 0.25, 0.5, 1.0],
            rate: 0,
            follower: PeakFollower::default(),
            lorenz: Lorenz::default(),
            optical: 0.0,
            reset: false,
            clock: 0,
            chaotic: [0.0, 0.5],
        }
    }
}

impl ControlFlux {
    fn clear(&mut self) {
        self.follower = PeakFollower::default();
        self.lorenz = Lorenz::default();
        self.optical = 0.0;
        self.clock = 0;
        self.chaotic = [0.0, 0.5];
    }
}

impl SignalProcessor for ControlFlux {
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
        self.rate = config.sample_rate;
        self.clear();
        self.reset = false;
        Ok(())
    }

    fn set_control(&mut self, id: u32, value: f32) -> bool {
        let bounds = match id {
            0 => 0.0..=2.0,
            1 | 2 => 0.001..=5.0,
            3 | 4 => 0.0..=1.0,
            _ => return false,
        };
        if !bounds.contains(&value) {
            return false;
        }
        let Some(slot) = self.values.get_mut(id as usize) else {
            return false;
        };
        let changed = id == 0 && slot.round() != value.round();
        *slot = value;
        if changed {
            self.clear();
        }
        true
    }

    fn tick(&mut self, inputs: &[f32], outputs: &mut [f32]) {
        outputs.fill(0.0);
        let ([excite, reset], [gain, color]) = (inputs, outputs) else {
            return;
        };
        if self.rate == 0 {
            return;
        }
        let reset_high = *reset == 1.0;
        if reset_high && !self.reset {
            self.clear();
        }
        self.reset = reset_high;
        let x = Kind::Cv.sanitize(*excite);
        let [mode, attack, release, speed, depth] = self.values;
        let a = 1.0 / (attack * self.rate as f32).max(1.0);
        let r = 1.0 / (release * self.rate as f32).max(1.0);
        let (g, c) = match mode.round() as u8 {
            0 => {
                let level = self.follower.tick(x, a, r).unwrap_or(0.0).sqrt();
                (level, level * level)
            }
            1 => {
                let error = x.max(0.0) - self.optical;
                self.optical =
                    rove_dsp::finite_sample(self.optical + error * if error > 0.0 { a } else { r });
                (
                    streams::gompertz(self.optical.clamp(0.0, 1.0)).unwrap_or(0.0),
                    self.optical * self.optical,
                )
            }
            _ => {
                // A fixed 8 kHz host control clock; independent of audio block size.
                self.clock += 8000;
                if self.clock >= self.rate {
                    self.clock -= self.rate;
                    let index = ((speed + 0.5 * x).clamp(0.0, 1.0) * 256.0).round() as usize;
                    if let Some(value) =
                        streams::lorenz_increment(index).and_then(|dt| self.lorenz.tick(dt))
                    {
                        self.chaotic = value;
                    }
                }
                (self.chaotic[0], self.chaotic[1])
            }
        };
        *gain = g.clamp(0.0, 1.0) * depth;
        *color = c.clamp(0.0, 1.0) * depth;
    }
}
