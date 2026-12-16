//! Clock recovery CV utility built on the bounded sndkit phase adapter.
use rove_dsp::{sndkit_clock::ClockPhase, stmlib::Gate};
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

pub const OUTPUTS: [Port; 4] = [
    Port {
        id: "phase",
        kind: Kind::Cv,
    },
    Port {
        id: "locked",
        kind: Kind::Gate,
    },
    Port {
        id: "wrap",
        kind: Kind::Trigger,
    },
    Port {
        id: "rate",
        kind: Kind::Cv,
    },
];

pub struct ClockLens {
    recovery: ClockPhase,
    clock: Gate,
    reset: Gate,
    timeout: f32,
    sample_rate: u32,
}

impl Default for ClockLens {
    fn default() -> Self {
        Self {
            recovery: ClockPhase::default(),
            clock: Gate::Low,
            reset: Gate::Low,
            timeout: 2.0,
            sample_rate: 0,
        }
    }
}

impl SignalProcessor for ClockLens {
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
        let timeout = self.timeout;
        *self = Self {
            timeout,
            sample_rate: config.sample_rate,
            ..Self::default()
        };
        Ok(())
    }

    fn set_control(&mut self, id: u32, value: f32) -> bool {
        if id != 0 || !(0.1..=10.0).contains(&value) {
            return false;
        }
        self.timeout = value;
        true
    }

    fn tick(&mut self, inputs: &[f32], outputs: &mut [f32]) {
        outputs.fill(0.0);
        let ([clock, reset], [phase, locked, wrap, rate]) = (inputs, outputs) else {
            return;
        };
        if self.sample_rate == 0 {
            return;
        }
        let pulse = self.clock.tick(*clock == 1.0) == Gate::Rising;
        if self.reset.tick(*reset == 1.0) == Gate::Rising {
            self.recovery.reset();
            return;
        }
        let timeout = (self.timeout * self.sample_rate as f32) as u32;
        let output = self.recovery.tick(pulse, timeout);
        *phase = output.phase;
        *locked = f32::from(u8::from(output.locked));
        *wrap = f32::from(u8::from(output.wrap));
        // Normalized host CV: 1.0 corresponds to 100 Hz.
        if let Some(period) = self.recovery.period() {
            *rate = (self.sample_rate as f32 / period as f32 / 100.0).min(1.0);
        }
    }
}
