//! Clocked CV arpeggiator with an editable chord bank.
//! Incoming MIDI routing is not provided by the signal-processor interface.
use rove_dsp::{
    stmlib::Gate,
    yarns::{Arpeggiator, Direction, Note},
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
pub const OUTPUTS: [Port; 4] = [
    Port {
        id: "pitch",
        kind: Kind::Cv,
    },
    Port {
        id: "velocity",
        kind: Kind::Cv,
    },
    Port {
        id: "gate",
        kind: Kind::Gate,
    },
    Port {
        id: "trigger",
        kind: Kind::Trigger,
    },
];
pub const DEFAULTS: [f32; 16] = [
    4.0, 0.0, 0.0, 2.0, 0.0, 100.0, 3.0, 100.0, 60.0, 64.0, 67.0, 72.0, 76.0, 79.0, 84.0, 88.0,
];

pub const fn bounds(id: u32) -> Option<(f32, f32)> {
    match id {
        0 => Some((0.1, 100.0)),
        1 => Some((0.0, 1.0)),
        2 => Some((0.0, 4.0)),
        3 => Some((1.0, 4.0)),
        4 => Some((0.0, 21.0)),
        5 => Some((1.0, 1000.0)),
        6 => Some((1.0, 8.0)),
        7 => Some((1.0, 127.0)),
        8..=15 => Some((0.0, 127.0)),
        _ => None,
    }
}

pub struct ChordMotion {
    values: [f32; 16],
    arp: Arpeggiator,
    rate: u32,
    phase: f64,
    clock: Gate,
    reset: Gate,
    remaining: u32,
    held: Note,
}

impl Default for ChordMotion {
    fn default() -> Self {
        let mut engine = Self {
            values: DEFAULTS,
            arp: Arpeggiator::new(0x5941_524e),
            rate: 0,
            phase: 1.0,
            clock: Gate::Low,
            reset: Gate::Low,
            remaining: 0,
            held: Note::default(),
        };
        engine.rebuild();
        engine
    }
}

impl ChordMotion {
    fn rebuild(&mut self) {
        self.arp.clear();
        let count = self.values[6].round() as usize;
        let velocity = self.values[7].round() as u8;
        for key in self.values.iter().skip(8).take(count) {
            self.arp.note_on(Note {
                key: key.round() as u8,
                velocity,
            });
        }
        self.remaining = 0;
    }
}

impl SignalProcessor for ChordMotion {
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
        self.arp = Arpeggiator::new(0x5941_524e);
        self.rebuild();
        self.phase = 1.0;
        self.clock = Gate::Low;
        self.reset = Gate::Low;
        self.held = Note::default();
        Ok(())
    }

    fn set_control(&mut self, id: u32, value: f32) -> bool {
        let Some((min, max)) = bounds(id) else {
            return false;
        };
        if !(min..=max).contains(&value) {
            return false;
        }
        let Some(slot) = self.values.get_mut(id as usize) else {
            return false;
        };
        if *slot == value {
            return true;
        }
        *slot = value;
        if id >= 6 {
            self.rebuild();
        } else if matches!(id, 1..=4) {
            self.arp.reset();
            self.remaining = 0;
            self.phase = 1.0;
        }
        true
    }

    fn tick(&mut self, inputs: &[f32], outputs: &mut [f32]) {
        outputs.fill(0.0);
        let ([clock, reset], [pitch, velocity, gate, trigger]) = (inputs, outputs) else {
            return;
        };
        if self.rate == 0 {
            return;
        }
        let clock = self.clock.tick(*clock == 1.0);
        if self.reset.tick(*reset == 1.0) == Gate::Rising {
            self.arp.reset();
            self.remaining = 0;
            self.phase = 1.0;
            self.held = Note::default();
            return;
        }
        let pulse = if self.values[1] >= 0.5 {
            clock == Gate::Rising
        } else {
            self.phase += f64::from(self.values[0]) / f64::from(self.rate);
            if self.phase >= 1.0 {
                self.phase -= 1.0;
                true
            } else {
                false
            }
        };
        if pulse {
            let direction = match self.values[2].round() as u8 {
                0 => Direction::Up,
                1 => Direction::Down,
                2 => Direction::UpDown,
                3 => Direction::Random,
                _ => Direction::AsPlayed,
            };
            if let Some(note) = self.arp.clock(
                direction,
                self.values[3].round() as u8,
                self.values[4].round() as usize,
            ) {
                self.held = note;
                self.remaining = (self.values[5] * self.rate as f32 / 1000.0)
                    .round()
                    .max(1.0) as u32;
                *trigger = 1.0;
            }
        }
        *pitch = f32::from(self.held.key) / 127.0;
        *velocity = f32::from(self.held.velocity) / 127.0;
        *gate = if self.remaining > 0 { 1.0 } else { 0.0 };
        self.remaining = self.remaining.saturating_sub(1);
    }
}
