//! Trusted percussion event at an exact sample boundary.
//! This is an optional processor capability, not a MIDI wire format.

pub const LANES: u8 = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strike {
    pub channel: u8,
    pub lane: u8,
    pub velocity: f32,
    pub semitones: f32,
    pub pan: f32,
}

impl Strike {
    pub fn valid(self) -> bool {
        self.channel < 16
            && self.lane < LANES
            && self.velocity > 0.0
            && self.velocity <= 1.0
            && (-24.0..=24.0).contains(&self.semitones)
            && (-1.0..=1.0).contains(&self.pan)
    }
}
