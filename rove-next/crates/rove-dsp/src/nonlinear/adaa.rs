//! Original ROVE first-order antiderivative antialiasing (ADAA).
//! Piecewise analytic antiderivatives; no oversampling or transcendental math.
//! ADAA reduces discontinuity-related aliasing but is not alias-free.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Curve {
    HardClip,
    CubicSoftClip,
    FullWave,
}

impl Curve {
    fn value(self, x: f64) -> f64 {
        match self {
            Self::HardClip => x.clamp(-1.0, 1.0),
            Self::CubicSoftClip => {
                let v = x.clamp(-1.5, 1.5);
                v * (1.0 - 4.0 / 27.0 * v * v)
            }
            Self::FullWave => x.abs().min(1.0),
        }
    }

    fn integral(self, x: f64) -> f64 {
        let a = x.abs();
        match self {
            Self::HardClip => {
                if a <= 1.0 {
                    0.5 * x * x
                } else {
                    a - 0.5
                }
            }
            Self::CubicSoftClip => {
                if a <= 1.5 {
                    let x2 = x * x;
                    0.5 * x2 - x2 * x2 / 27.0
                } else {
                    a - 0.5625
                }
            }
            Self::FullWave => {
                let magnitude = if a <= 1.0 { 0.5 * a * a } else { a - 0.5 };
                if x < 0.0 {
                    -magnitude
                } else {
                    magnitude
                }
            }
        }
    }
}

/// Fixed curve, drive, bias and mix. Use independent instances and
/// crossfades for time-varying settings; do not reuse old antiderivatives
/// across curve changes. The dry path uses the same two-sample average.
pub struct Shaper {
    curve: Curve,
    drive: f64,
    bias: f64,
    mix: f64,
    previous: Option<f64>,
}

impl Shaper {
    pub fn new(curve: Curve, drive: f32, bias: f32, mix: f32) -> Option<Self> {
        if !(0.0..=16.0).contains(&drive)
            || !(-1.0..=1.0).contains(&bias)
            || !(0.0..=1.0).contains(&mix)
        {
            return None;
        }
        Some(Self {
            curve,
            drive: f64::from(drive),
            bias: f64::from(bias),
            mix: f64::from(mix),
            previous: None,
        })
    }

    pub fn reset(&mut self) {
        self.previous = None;
    }

    pub fn tick(&mut self, input: f32) -> f32 {
        let dry = f64::from(crate::finite_sample(input).clamp(-1.0, 1.0));
        let current = dry * self.drive + self.bias;
        let old_dry = self.previous.unwrap_or(dry);
        let old = old_dry * self.drive + self.bias;
        self.previous = Some(dry);
        let delta = current - old;
        let wet = if delta.abs() < 1e-7 {
            self.curve.value((current + old) * 0.5)
        } else {
            (self.curve.integral(current) - self.curve.integral(old)) / delta
        };
        let aligned = (dry + old_dry) * 0.5;
        crate::finite_sample((aligned + (wet - aligned) * self.mix) as f32).clamp(-1.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::{Curve, Shaper};

    #[test]
    fn antiderivative_matches_curve() {
        for curve in [Curve::HardClip, Curve::CubicSoftClip, Curve::FullWave] {
            for n in -2000..=2000 {
                let x = f64::from(n) * 0.002;
                let h = 0.00001;
                let derivative = (curve.integral(x + h) - curve.integral(x - h)) / (2.0 * h);
                assert!((derivative - curve.value(x)).abs() < 0.00001);
            }
        }
    }

    #[test]
    fn constant_input_and_reset() -> Result<(), &'static str> {
        for curve in [Curve::HardClip, Curve::CubicSoftClip, Curve::FullWave] {
            let mut effect = Shaper::new(curve, 2.0, 0.0, 1.0).ok_or("effect")?;
            for value in [-1.0, -0.3, 0.0, 0.3, 1.0] {
                effect.reset();
                let expected = curve.value(f64::from(value) * 2.0) as f32;
                assert!((effect.tick(value) - expected).abs() < 0.000001);
                assert!((effect.tick(value) - expected).abs() < 0.000001);
            }
        }
        Ok(())
    }

    #[test]
    fn bounded_transitions_and_dry_alignment() -> Result<(), &'static str> {
        for curve in [Curve::HardClip, Curve::CubicSoftClip, Curve::FullWave] {
            let mut effect = Shaper::new(curve, 16.0, 1.0, 1.0).ok_or("effect")?;
            for _ in 0..1024 {
                for sample in [-1.0, 1.0, f32::NAN, f32::MAX, 0.1] {
                    let output = effect.tick(sample);
                    assert!((-1.0..=1.0).contains(&output));
                }
            }
        }
        let mut dry = Shaper::new(Curve::HardClip, 1.0, 0.0, 0.0).ok_or("dry")?;
        assert_eq!(dry.tick(1.0), 1.0);
        assert_eq!(dry.tick(-1.0), 0.0);
        assert_eq!(dry.tick(-1.0), -1.0);
        assert!(Shaper::new(Curve::HardClip, f32::NAN, 0.0, 1.0).is_none());
        Ok(())
    }
}
