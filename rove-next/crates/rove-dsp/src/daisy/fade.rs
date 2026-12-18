//! DaisySP, Electrosmith and Paul Batchelor (2020, MIT; parent notice).
//! Source/Dynamics/crossfade.cpp at 2c72eaf9eac5fc0dca1919d65d606da907832618.

use crate::plaits::sine::sine_no_wrap;
use crate::stmlib::units::semitones_to_ratio_safe;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FadeLaw {
    Linear,
    ConstantPower,
    Logarithmic,
    Quadratic,
}

impl FadeLaw {
    /// Left/right gain pair. Constant-power mode does not imply unity
    /// summed amplitude for correlated inputs. Log mode retains the source
    /// 1e-6 gain at its quiet endpoint.
    pub fn gains(self, position: f32) -> Option<[f32; 2]> {
        if !(0.0..=1.0).contains(&position) {
            return None;
        }
        Some(match self {
            Self::Linear => [1.0 - position, position],
            Self::ConstantPower => [
                sine_no_wrap(0.25 * (1.0 - position))?,
                sine_no_wrap(0.25 * position)?,
            ],
            Self::Logarithmic => {
                let gain = semitones_to_ratio_safe(239.17882 * (position - 1.0))?;
                [1.0 - gain, gain]
            }
            Self::Quadratic => {
                let gain = position * position;
                [1.0 - gain, gain]
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::FadeLaw;

    #[test]
    fn constant_power_and_invalid_positions() -> Result<(), &'static str> {
        for i in 0..=100 {
            let [a, b] = FadeLaw::ConstantPower
                .gains(i as f32 * 0.01)
                .ok_or("gain")?;
            assert!((a * a + b * b - 1.0).abs() < 0.0001);
        }
        assert_eq!(FadeLaw::Linear.gains(f32::NAN), None);
        assert_eq!(FadeLaw::Quadratic.gains(0.5), Some([0.75, 0.25]));
        Ok(())
    }
}
