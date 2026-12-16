//! Eight editable keyframe slots mapped to four independent CV outputs.
use rove_dsp::frames::{Curve, Frame, Keyframes};
use rove_sdk::{
    signal::{Kind, Port, SignalProcessor},
    AudioConfig, PrepareError,
};

pub const SLOTS: usize = 8;
pub const COUNT: usize = 46;
pub const INPUTS: [Port; 1] = [Port {
    id: "position_mod",
    kind: Kind::Cv,
}];
pub const OUTPUTS: [Port; 4] = [
    Port {
        id: "out_a",
        kind: Kind::Cv,
    },
    Port {
        id: "out_b",
        kind: Kind::Cv,
    },
    Port {
        id: "out_c",
        kind: Kind::Cv,
    },
    Port {
        id: "out_d",
        kind: Kind::Cv,
    },
];

pub const DEFAULTS: [f32; COUNT] = [
    0.0, 4.0, 1.0, 1.0, 1.0, 1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.33333334, 0.0, 1.0, 0.0, 0.0,
    0.6666667, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.5, 0.5, 0.5, 0.5, 0.5, 0.625, 0.5,
    0.5, 0.5, 0.5, 0.75, 0.5, 0.5, 0.5, 0.5, 0.875, 0.5, 0.5, 0.5, 0.5,
];

fn curve(value: f32) -> Curve {
    match value.round() as u8 {
        0 => Curve::Step,
        1 => Curve::Linear,
        2 => Curve::QuarticIn,
        3 => Curve::QuarticOut,
        4 => Curve::Sine,
        _ => Curve::Bounce,
    }
}

fn code(value: f32) -> u16 {
    (value * 65535.0).round() as u16
}

fn bank(values: &[f32; COUNT]) -> Keyframes {
    let count = values[1].round() as usize;
    let mut bank = Keyframes::default();
    for frame in values[6..].as_chunks::<5>().0.iter().take(count) {
        let [timestamp, a, b, c, d] = *frame;
        bank.insert(Frame {
            timestamp: code(timestamp),
            levels: [a, b, c, d].map(code),
        });
    }
    bank
}

pub struct FrameMorph {
    values: [f32; COUNT],
    curves: [Curve; 4],
    bank: Keyframes,
}

impl Default for FrameMorph {
    fn default() -> Self {
        Self {
            values: DEFAULTS,
            curves: [Curve::Linear; 4],
            bank: bank(&DEFAULTS),
        }
    }
}

impl SignalProcessor for FrameMorph {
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
        Ok(())
    }

    fn set_control(&mut self, id: u32, value: f32) -> bool {
        let (min, max) = match id {
            1 => (1.0, SLOTS as f32),
            2..=5 => (0.0, 5.0),
            _ => (0.0, 1.0),
        };
        if !(min..=max).contains(&value) {
            return false;
        }
        let Some(slot) = self.values.get_mut(id as usize) else {
            return false;
        };
        *slot = value;
        match id {
            0 => {}
            2..=5 => self.curves[(id - 2) as usize] = curve(value),
            _ => self.bank = bank(&self.values),
        }
        true
    }

    fn tick(&mut self, inputs: &[f32], outputs: &mut [f32]) {
        outputs.fill(0.0);
        let [modulation] = inputs else {
            return;
        };
        if outputs.len() != 4 {
            return;
        }
        let position = (self.values[0] + Kind::Cv.sanitize(*modulation)).clamp(0.0, 1.0);
        let levels = self.bank.evaluate(code(position), self.curves, [0; 4]);
        for (out, level) in outputs.iter_mut().zip(levels) {
            *out = f32::from(level) / 65535.0;
        }
    }
}
