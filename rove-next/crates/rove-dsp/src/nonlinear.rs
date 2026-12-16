//! Original bounded nonlinear transfer functions and optional ADAA effects.

pub mod adaa;
pub mod exciter;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    HardClip,
    SoftClip,
    Fold,
}

#[derive(Clone, Copy, Debug)]
pub struct Shaper {
    shape: Shape,
    drive: f32,
    bias: f32,
    mix: f32,
}

impl Shaper {
    pub fn new(shape: Shape, drive: f32, bias: f32, mix: f32) -> Option<Self> {
        if !(0.0..=16.0).contains(&drive)
            || !(-1.0..=1.0).contains(&bias)
            || !(0.0..=1.0).contains(&mix)
        {
            return None;
        }
        Some(Self {
            shape,
            drive,
            bias,
            mix,
        })
    }

    /// Input is sanitized and constrained to +/-1 before shaping.
    /// Bias is added after drive. Output remains in +/-1.
    pub fn tick(&self, input: f32) -> f32 {
        let dry = crate::finite_sample(input).clamp(-1.0, 1.0);
        let x = dry * self.drive + self.bias;
        let wet = match self.shape {
            Shape::HardClip => x.clamp(-1.0, 1.0),
            Shape::SoftClip => {
                let v = x.clamp(-1.5, 1.5);
                v * (1.0 - 4.0 / 27.0 * v * v)
            }
            Shape::Fold => fold(x),
        };
        crate::finite_sample((dry + (wet - dry) * self.mix).clamp(-1.0, 1.0))
    }
}

/// Triangular folding with period four.
fn fold(input: f32) -> f32 {
    let shifted = (input + 1.0) * 0.25;
    let remainder = shifted - shifted as i32 as f32;
    let phase = if remainder < 0.0 {
        remainder + 1.0
    } else {
        remainder
    };
    1.0 - (phase * 4.0 - 2.0).abs()
}

pub fn ring(carrier: f32, modulator: f32, mix: f32) -> Option<f32> {
    if !(0.0..=1.0).contains(&mix) {
        return None;
    }
    let a = crate::finite_sample(carrier).clamp(-1.0, 1.0);
    let b = crate::finite_sample(modulator).clamp(-1.0, 1.0);
    Some(crate::finite_sample(a + (a * b - a) * mix))
}
