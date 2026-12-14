//! Deterministic phase-continuous modulation oscillator.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Triangle,
    Saw,
    Square,
    SampleHold,
}

pub struct Lfo {
    phase: f64,
    increment: f64,
    shape: Shape,
    random: u32,
    held: f32,
}

impl Lfo {
    pub fn new(shape: Shape, seed: u32) -> Self {
        let mut lfo = Self {
            phase: 0.0,
            increment: 0.0,
            shape,
            random: seed.max(1),
            held: 0.0,
        };
        lfo.randomize();
        lfo
    }

    /// Cycles per sample; caller converts Hz or beat divisions.
    pub fn set_increment(&mut self, increment: f64) -> bool {
        if !(0.0..0.5).contains(&increment) {
            return false;
        }
        self.increment = increment;
        true
    }

    pub fn set_shape(&mut self, shape: Shape) {
        self.shape = shape;
    }

    pub fn reset(&mut self, phase: f64) -> bool {
        if !(0.0..1.0).contains(&phase) {
            return false;
        }
        self.phase = phase;
        true
    }

    pub fn tick(&mut self) -> f32 {
        let value = match self.shape {
            Shape::Triangle => (1.0 - 4.0 * (self.phase - 0.5).abs()) as f32,
            Shape::Saw => (2.0 * self.phase - 1.0) as f32,
            Shape::Square => {
                if self.phase < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            Shape::SampleHold => self.held,
        };
        self.phase += self.increment;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
            self.randomize();
        }
        value
    }

    fn randomize(&mut self) {
        let mut x = self.random;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.random = x;
        self.held = (f64::from(x) / f64::from(u32::MAX) * 2.0 - 1.0) as f32;
    }
}
