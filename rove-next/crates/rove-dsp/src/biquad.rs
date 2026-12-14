//! Stable second-order IIR section with control-prepared coefficients.

#[derive(Clone, Copy, Debug)]
pub struct Coefficients {
    b: [f64; 3],
    a: [f64; 2],
}

impl Coefficients {
    /// Denominator is 1 + a1*z^-1 + a2*z^-2.
    /// Strict Jury stability checks exclude poles on the unit circle.
    pub fn new(b: [f64; 3], a: [f64; 2]) -> Option<Self> {
        let [a1, a2] = a;
        if !b.iter().all(|v| v.is_finite() && v.abs() <= 16.0)
            || !a1.is_finite()
            || !a2.is_finite()
            || a2.abs() >= 1.0
            || 1.0 + a1 + a2 <= 0.0
            || 1.0 - a1 + a2 <= 0.0
        {
            return None;
        }
        Some(Self { b, a })
    }

    pub const IDENTITY: Self = Self {
        b: [1.0, 0.0, 0.0],
        a: [0.0, 0.0],
    };
}

pub struct Biquad {
    coefficients: Coefficients,
    state: [f64; 2],
}

impl Biquad {
    pub fn new(coefficients: Coefficients) -> Self {
        Self {
            coefficients,
            state: [0.0; 2],
        }
    }

    pub fn reset(&mut self) {
        self.state = [0.0; 2];
    }

    /// Retains filter state. Audible coefficient changes need a transition.
    pub fn set_coefficients(&mut self, coefficients: Coefficients) {
        self.coefficients = coefficients;
    }

    pub fn tick(&mut self, input: f32) -> f32 {
        let x = f64::from(crate::finite_sample(input));
        let [b0, b1, b2] = self.coefficients.b;
        let [a1, a2] = self.coefficients.a;
        let [s1, s2] = self.state;
        let y = b0 * x + s1;
        self.state = [clean(b1 * x - a1 * y + s2), clean(b2 * x - a2 * y)];
        crate::finite_sample(y as f32)
    }
}

fn clean(value: f64) -> f64 {
    if value.is_finite() && value.abs() >= f64::from(f32::MIN_POSITIVE) {
        value
    } else {
        0.0
    }
}
