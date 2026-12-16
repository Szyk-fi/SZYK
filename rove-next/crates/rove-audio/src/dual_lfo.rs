//! Two independently resettable Peaks-derived LFO channels.
use rove_dsp::{
    peaks::{self, Lfo, Shape},
    stmlib::Gate,
};
use rove_sdk::{
    signal::{Kind, Port, SignalProcessor},
    AudioConfig, PrepareError,
};

pub const INPUTS: [Port; 2] = [
    Port {
        id: "reset_a",
        kind: Kind::Gate,
    },
    Port {
        id: "reset_b",
        kind: Kind::Gate,
    },
];
pub const OUTPUTS: [Port; 2] = [
    Port {
        id: "out_a",
        kind: Kind::Cv,
    },
    Port {
        id: "out_b",
        kind: Kind::Cv,
    },
];
pub const DEFAULTS: [f32; 10] = [0.5, 0.0, 0.0, 0.0, 1.0, 0.35, 1.0, 0.0, 0.0, 1.0];

#[derive(Clone, Copy)]
struct Settings {
    increment: u32,
    shape: Shape,
    parameter: i16,
    phase: u32,
    level: f32,
}

impl Settings {
    fn new(values: &[f32; 5], rate: u32) -> Option<Self> {
        let [speed, shape, parameter, phase, level] = *values;
        let increment = peaks::increment((speed * 65535.0).round() as u16)?;
        let increment = ((u64::from(increment) * 48_000) / u64::from(rate)) as u32;
        Some(Self {
            increment,
            shape: match shape.round() as u8 {
                0 => Shape::Sine,
                1 => Shape::Triangle,
                2 => Shape::Square,
                3 => Shape::Steps,
                _ => Shape::Noise,
            },
            parameter: (parameter * 32767.0).round() as i16,
            phase: (f64::from(phase) * f64::from(u32::MAX)) as u32,
            level,
        })
    }
}

fn settings(values: &[f32; 10], rate: u32) -> Option<[Settings; 2]> {
    let ([a, b], []) = values.as_chunks::<5>() else {
        return None;
    };
    Some([Settings::new(a, rate)?, Settings::new(b, rate)?])
}

pub struct DualLfo {
    values: [f32; 10],
    settings: Option<[Settings; 2]>,
    channels: [Lfo; 2],
    gates: [Gate; 2],
    rate: u32,
}

impl Default for DualLfo {
    fn default() -> Self {
        Self {
            values: DEFAULTS,
            settings: None,
            channels: [Lfo::new(0x5045_414b), Lfo::new(0x4c46_4f42)],
            gates: [Gate::Low; 2],
            rate: 0,
        }
    }
}

impl SignalProcessor for DualLfo {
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
        self.settings =
            Some(settings(&self.values, config.sample_rate).ok_or(PrepareError::InvalidConfig)?);
        self.rate = config.sample_rate;
        self.channels = [Lfo::new(0x5045_414b), Lfo::new(0x4c46_4f42)];
        self.gates = [Gate::Low; 2];
        Ok(())
    }

    fn set_control(&mut self, id: u32, value: f32) -> bool {
        if id >= 10 {
            return false;
        }
        let (min, max) = match id % 5 {
            1 => (0.0, 4.0),
            2 => (-1.0, 1.0),
            _ => (0.0, 1.0),
        };
        if !(min..=max).contains(&value) {
            return false;
        }
        let mut candidate = self.values;
        candidate[id as usize] = value;
        if self.rate != 0 {
            let Some(settings) = settings(&candidate, self.rate) else {
                return false;
            };
            self.settings = Some(settings);
        }
        self.values = candidate;
        true
    }

    fn tick(&mut self, inputs: &[f32], outputs: &mut [f32]) {
        outputs.fill(0.0);
        let Some(settings) = self.settings else {
            return;
        };
        if inputs.len() != 2 || outputs.len() != 2 {
            return;
        }
        for ((((out, input), channel), gate), setting) in outputs
            .iter_mut()
            .zip(inputs)
            .zip(&mut self.channels)
            .zip(&mut self.gates)
            .zip(settings)
        {
            let reset = (gate.tick(*input == 1.0) == Gate::Rising).then_some(setting.phase);
            *out =
                f32::from(channel.tick(setting.increment, setting.shape, setting.parameter, reset))
                    * (setting.level / 32768.0);
        }
    }
}
