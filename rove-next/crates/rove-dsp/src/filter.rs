//! Topology-preserving state variable filter, with control-prepared coefficients.

#[derive(Clone, Copy)]
pub struct SvfCoefficients {
    a1: f64,
    a2: f64,
    a3: f64,
    damping: f64,
}

impl SvfCoefficients {
    /// g = tan(pi * cutoff / sample_rate), damping = 1 / Q.
    /// The control plane computes g; no transcendental functions in the callback.
    /// Limits exclude zero cutoff, Nyquist singularity and extreme resonance.
    pub fn new(g: f64, damping: f64) -> Option<Self> {
        if !(0.000001..=32.0).contains(&g) || !(0.1..=4.0).contains(&damping) {
            return None;
        }
        let a1 = 1.0 / (1.0 + g * (g + damping));
        let a2 = g * a1;
        Some(Self {
            a1,
            a2,
            a3: g * a2,
            damping,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FilterOutput {
    pub low: f32,
    pub band: f32,
    pub high: f32,
}

pub struct StateVariable {
    coefficients: SvfCoefficients,
    integrator1: f64,
    integrator2: f64,
}

impl StateVariable {
    pub fn new(coefficients: SvfCoefficients) -> Self {
        Self {
            coefficients,
            integrator1: 0.0,
            integrator2: 0.0,
        }
    }

    /// Retain the integrator state; the caller must smooth audible changes.
    pub fn set_coefficients(&mut self, coefficients: SvfCoefficients) {
        self.coefficients = coefficients;
    }

    pub fn reset(&mut self) {
        self.integrator1 = 0.0;
        self.integrator2 = 0.0;
    }

    pub fn tick(&mut self, input: f32) -> FilterOutput {
        let x = f64::from(crate::finite_sample(input));
        let c = self.coefficients;
        let v3 = x - self.integrator2;
        let v1 = c.a1 * self.integrator1 + c.a2 * v3;
        let v2 = self.integrator2 + c.a2 * self.integrator1 + c.a3 * v3;
        self.integrator1 = clean_state(2.0 * v1 - self.integrator1);
        self.integrator2 = clean_state(2.0 * v2 - self.integrator2);
        FilterOutput {
            low: crate::finite_sample(v2 as f32),
            band: crate::finite_sample(v1 as f32),
            high: crate::finite_sample((x - c.damping * v1 - v2) as f32),
        }
    }
}

fn clean_state(value: f64) -> f64 {
    if value.is_finite() && value.abs() >= f64::from(f32::MIN_POSITIVE) {
        value
    } else {
        0.0
    }
}
