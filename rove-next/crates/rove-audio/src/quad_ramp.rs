//! Trusted control cartridge for the first Tides 2 migration slice.
//! Exposes skewed phase ramps, not the complete upstream waveform engine.
use rove_dsp::{
    stmlib::Gate,
    tides::{ratios::CONTROL, shaper::Shaper, skew, Controls, Mode, Ramps},
};
use rove_sdk::{
    signal::{Kind, Port, SignalProcessor},
    AudioConfig, PrepareError,
};

pub const INPUTS: [Port; 2] = [
    Port {
        id: "gate",
        kind: Kind::Gate,
    },
    Port {
        id: "rate_mod",
        kind: Kind::Cv,
    },
];
pub const OUTPUTS: [Port; 4] = [
    Port {
        id: "out1",
        kind: Kind::Cv,
    },
    Port {
        id: "out2",
        kind: Kind::Cv,
    },
    Port {
        id: "out3",
        kind: Kind::Cv,
    },
    Port {
        id: "out4",
        kind: Kind::Cv,
    },
];

pub struct QuadRamp {
    ramps: Ramps,
    gate: Gate,
    rate: u32,
    mode: Mode,
    hz: f32,
    width: f32,
    ratio: usize,
    shaped: bool,
    shape: f32,
    smoothness: f32,
    shapers: [Shaper; 4],
}

impl Default for QuadRamp {
    fn default() -> Self {
        Self {
            ramps: Ramps::default(),
            gate: Gate::Low,
            rate: 0,
            mode: Mode::Loop,
            hz: 1.0,
            width: 0.5,
            ratio: 10,
            shaped: false,
            shape: 0.5,
            smoothness: 0.5,
            shapers: [Shaper::default(); 4],
        }
    }
}

impl QuadRamp {
    pub fn shaped() -> Self {
        Self {
            shaped: true,
            ..Self::default()
        }
    }

    fn reset(&mut self) {
        self.ramps.reset();
        self.gate = Gate::Low;
        for shaper in &mut self.shapers {
            shaper.reset();
        }
    }
}

impl SignalProcessor for QuadRamp {
    fn inputs(&self) -> &'static [Port] {
        &INPUTS
    }
    fn outputs(&self) -> &'static [Port] {
        &OUTPUTS
    }

    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError> {
        if !(8_000..=192_000).contains(&config.sample_rate)
            || !(1..=4096).contains(&config.max_frames)
        {
            return Err(PrepareError::InvalidConfig);
        }
        self.rate = config.sample_rate;
        self.reset();
        Ok(())
    }

    fn set_control(&mut self, id: u32, value: f32) -> bool {
        match id {
            0 if (0.01..=100.0).contains(&value) => self.hz = value,
            1 if (0.0..=1.0).contains(&value) => self.width = value,
            2 if (0.0..=20.0).contains(&value) => self.ratio = value.round() as usize,
            3 if (0.0..=2.0).contains(&value) => {
                let mode = match value.round() as u8 {
                    0 => Mode::AttackDecay,
                    1 => Mode::Loop,
                    _ => Mode::AttackRelease,
                };
                if mode != self.mode {
                    self.mode = mode;
                    self.reset();
                }
            }
            4 if self.shaped && (0.0..=1.0).contains(&value) => self.shape = value,
            5 if self.shaped && (0.0..=1.0).contains(&value) => self.smoothness = value,
            _ => return false,
        }
        true
    }

    fn tick(&mut self, inputs: &[f32], outputs: &mut [f32]) {
        outputs.fill(0.0);
        let [gate, modulation] = inputs else {
            return;
        };
        if outputs.len() != 4 || self.rate == 0 {
            return;
        }
        let Some(&ratios) = CONTROL.get(self.ratio) else {
            return;
        };
        let gate = self.gate.tick(*gate == 1.0);
        // Original ROVE rate modulation: a linear 0.5–1.5 multiplier
        // across the normalized CV range.
        let multiplier = 1.0 + 0.5 * Kind::Cv.sanitize(*modulation);
        let frequency = (self.hz * multiplier / self.rate as f32).min(0.25);
        let Some(phases) = self.ramps.step(Controls {
            mode: self.mode,
            frequency,
            width: [self.width; 4],
            ratios,
            gate,
            external: None,
        }) else {
            return;
        };
        for (((out, phase), hz), shaper) in outputs
            .iter_mut()
            .zip(phases)
            .zip(self.ramps.frequencies())
            .zip(&mut self.shapers)
        {
            let raw = if self.mode == Mode::AttackRelease {
                phase
            } else {
                skew(phase, 0.0, hz, self.width).unwrap_or(0.0)
            };
            *out = if self.shaped {
                shaper
                    .tick(self.mode, raw, self.shape, self.smoothness, hz)
                    .unwrap_or(0.0)
            } else {
                raw
            };
        }
    }
}
