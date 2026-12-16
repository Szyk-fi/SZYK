//! Signal adapter for the six-segment control generator.
use rove_dsp::{
    stages::{Generator, Kind as SegmentKind, Program, Segment, SEGMENTS},
    stmlib::Gate,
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
        id: "reset",
        kind: Kind::Trigger,
    },
];

pub const OUTPUTS: [Port; 4] = [
    Port {
        id: "value",
        kind: Kind::Cv,
    },
    Port {
        id: "phase",
        kind: Kind::Cv,
    },
    Port {
        id: "segment",
        kind: Kind::Cv,
    },
    Port {
        id: "complete",
        kind: Kind::Trigger,
    },
];

pub const COUNT: u32 = 0;
pub const LOOP: u32 = 1;
pub const SUSTAIN: u32 = 2;
pub const FIRST: u32 = 3;
pub const CONTROL_COUNT: usize = 3 + SEGMENTS * 4;
pub const DEFAULTS: [f32; CONTROL_COUNT] = [
    4.0, 0.0, 3.0, 1.0, 0.1, 0.5, 0.0, 0.7, 0.2, 0.5, 0.0, 0.7, 0.1, 0.5, 1.0, 0.0, 0.5, 0.5, 0.0,
    0.0, 0.1, 0.5, 0.0, 0.0, 0.1, 0.5, 0.0,
];

pub const fn bounds(id: u32) -> Option<(f32, f32, f32)> {
    if id as usize >= CONTROL_COUNT {
        return None;
    }
    let (min, max) = match id {
        COUNT => (1.0, 6.0),
        LOOP => (0.0, 1.0),
        SUSTAIN => (0.0, 6.0),
        _ => match (id - FIRST) % 4 {
            0 => (-1.0, 1.0),
            1 => (0.001, 30.0),
            2 => (0.0, 1.0),
            _ => (0.0, 2.0),
        },
    };
    Some((min, max, DEFAULTS[id as usize]))
}

fn program(values: &[f32; CONTROL_COUNT], rate: u32) -> Option<Program> {
    let mut segments = [Segment::new(SegmentKind::Ramp, 0.0, 1, 0.5)?; SEGMENTS];
    for (segment, values) in segments
        .iter_mut()
        .zip(values[FIRST as usize..].as_chunks::<4>().0)
    {
        let [target, seconds, curve, mode] = *values;
        let kind = match mode.round() as u8 {
            0 => SegmentKind::Ramp,
            1 => SegmentKind::Hold,
            _ => SegmentKind::Step,
        };
        *segment = Segment::new(
            kind,
            target,
            (seconds * rate as f32).round().max(1.0) as u32,
            curve,
        )?;
    }
    let count = values[COUNT as usize].round() as usize;
    let sustain = values[SUSTAIN as usize].round() as usize;
    let sustain = sustain.checked_sub(1).filter(|&s| s < count);
    Program::new(segments, count, values[LOOP as usize] >= 0.5, sustain)
}

pub struct SegmentEnvelope {
    values: [f32; CONTROL_COUNT],
    generator: Generator,
    program: Option<Program>,
    gate: Gate,
    reset: Gate,
    rate: u32,
}

impl Default for SegmentEnvelope {
    fn default() -> Self {
        Self {
            values: DEFAULTS,
            generator: Generator::default(),
            program: None,
            gate: Gate::Low,
            reset: Gate::Low,
            rate: 0,
        }
    }
}

impl SignalProcessor for SegmentEnvelope {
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
        self.program =
            Some(program(&self.values, config.sample_rate).ok_or(PrepareError::InvalidConfig)?);
        self.rate = config.sample_rate;
        self.generator.reset();
        self.gate = Gate::Low;
        self.reset = Gate::Low;
        Ok(())
    }

    fn set_control(&mut self, id: u32, value: f32) -> bool {
        let Some((min, max, _)) = bounds(id) else {
            return false;
        };
        if !(min..=max).contains(&value) {
            return false;
        }
        let mut candidate = self.values;
        candidate[id as usize] = value;
        if self.rate != 0 {
            let Some(p) = program(&candidate, self.rate) else {
                return false;
            };
            self.program = Some(p);
        }
        self.values = candidate;
        true
    }

    fn tick(&mut self, inputs: &[f32], outputs: &mut [f32]) {
        outputs.fill(0.0);
        let ([gate, reset], [value, phase, segment, complete], Some(program)) =
            (inputs, outputs, &self.program)
        else {
            return;
        };
        let gate = self.gate.tick(*gate == 1.0);
        let reset = self.reset.tick(*reset == 1.0);
        let result = self.generator.tick(program, gate, reset == Gate::Rising);
        *value = result.value;
        *phase = result.phase;
        *segment = result.segment as f32 / (SEGMENTS - 1) as f32;
        *complete = if result.complete { 1.0 } else { 0.0 };
    }
}
