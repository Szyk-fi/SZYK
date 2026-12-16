//! Stereo-linked dynamics processing.

pub mod gate;
pub mod lookahead;
pub mod multiband;
pub mod transient;
pub const CURVE_POINTS: usize = 1025;
pub const CURVE_PEAK: f32 = 4.0;

pub struct GainCurve {
    values: [f32; CURVE_POINTS],
}

impl GainCurve {
    pub fn new(values: [f32; CURVE_POINTS]) -> Option<Self> {
        if values.first().copied() != Some(1.0)
            || values
                .iter()
                .any(|v| !v.is_finite() || *v <= 0.0 || *v > 1.0)
            || values.windows(2).any(|p| {
                let [a, b] = p else { return true };
                b > a
            })
        {
            return None;
        }
        Some(Self { values })
    }

    /// Interpolate the curve. Beyond the table, hold the maximum output
    /// amplitude rather than extrapolating an unbounded gain.
    pub fn gain(&self, peak: f32) -> f32 {
        if !peak.is_finite() || peak <= 0.0 {
            return 1.0;
        }
        if peak >= CURVE_PEAK {
            return self.values.last().copied().unwrap_or(1.0) * (CURVE_PEAK / peak);
        }
        let position = peak * ((CURVE_POINTS - 1) as f32 / CURVE_PEAK);
        let index = position as usize;
        let fraction = position - index as f32;
        let a = self.values.get(index).copied().unwrap_or(1.0);
        let b = self.values.get(index + 1).copied().unwrap_or(a);
        a + (b - a) * fraction
    }
}

pub struct Compressor {
    curve: GainCurve,
    attack: f32,
    release: f32,
    gain: f32,
}

impl Compressor {
    /// Coefficients are one-pole update fractions in (0,1].
    pub fn new(curve: GainCurve, attack: f32, release: f32) -> Option<Self> {
        if !(0.0..=1.0).contains(&attack)
            || !(0.0..=1.0).contains(&release)
            || attack <= 0.0
            || release <= 0.0
        {
            return None;
        }
        Some(Self {
            curve,
            attack,
            release,
            gain: 1.0,
        })
    }

    pub fn gain(&self) -> f32 {
        self.gain
    }

    pub fn reset(&mut self) {
        self.gain = 1.0;
    }

    pub fn tick(&mut self, left: f32, right: f32) -> [f32; 2] {
        let l = crate::finite_sample(left);
        let r = crate::finite_sample(right);
        let target = self.curve.gain(l.abs().max(r.abs()));
        let coefficient = if target < self.gain {
            self.attack
        } else {
            self.release
        };
        self.gain = (self.gain + coefficient * (target - self.gain)).clamp(0.0, 1.0);
        [
            crate::finite_sample(l * self.gain),
            crate::finite_sample(r * self.gain),
        ]
    }
}
