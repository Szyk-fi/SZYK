//! DaisySP and Emilie Gillet (2020, MIT; parent notice).
//! Source/Noise/fractal_noise.h at 2c72eaf9eac5fc0dca1919d65d606da907832618.
//! Reuses the existing Plaits clocked-noise primitive rather than duplicating it.

use crate::plaits::noise::ClockedNoise;

/// Fixed octave stack of independently seeded clocked noise sources.
/// The original unnormalized half-gain/geometric-color law is retained.
/// Output can exceed unity at high order/color; mix with headroom.
pub struct FractalNoise<const N: usize> {
    clocks: [ClockedNoise; N],
}

impl<const N: usize> FractalNoise<N> {
    pub fn new(seed: u32) -> Option<Self> {
        if !(1..=8).contains(&N) {
            return None;
        }
        Some(Self {
            clocks: core::array::from_fn(|i| {
                ClockedNoise::new(seed.wrapping_add((i as u32).wrapping_mul(0x9e37_79b9)))
            }),
        })
    }

    pub fn reset(&mut self, seed: u32) {
        if let Some(new) = Self::new(seed) {
            *self = new;
        }
    }

    /// Lowest octave is normalized cycles/sample; color is in [0,1].
    /// Octave clocks saturate at the sample rate.
    pub fn tick(&mut self, frequency: f32, color: f32) -> Option<f32> {
        if !(0.0..=1.0).contains(&frequency) || !(0.0..=1.0).contains(&color) {
            return None;
        }
        let mut frequency = frequency;
        let mut gain = 0.5;
        let mut sum = 0.0;
        for clock in &mut self.clocks {
            let mut sample = [0.0];
            clock.render(false, frequency, &mut sample)?;
            let [value] = sample;
            sum += gain * value;
            gain *= color;
            frequency = (2.0 * frequency).min(1.0);
        }
        Some(crate::finite_sample(sum))
    }
}

#[cfg(test)]
mod tests {
    use super::FractalNoise;

    #[test]
    fn zero_color_retains_only_first_octave_and_reset() -> Result<(), &'static str> {
        let mut single = FractalNoise::<1>::new(7).ok_or("single")?;
        let mut stack = FractalNoise::<4>::new(7).ok_or("stack")?;
        for _ in 0..2048 {
            assert_eq!(single.tick(0.09, 1.0), stack.tick(0.09, 0.0));
        }
        assert!(FractalNoise::<0>::new(0).is_none());
        assert!(FractalNoise::<9>::new(0).is_none());
        stack.reset(7);
        let mut other = FractalNoise::<4>::new(7).ok_or("other")?;
        assert!(stack.tick(0.0, f32::NAN).is_none());
        for _ in 0..2048 {
            let a = stack.tick(0.1, 0.8).ok_or("sample")?;
            assert!(a.is_finite() && a.abs() <= 4.0);
            assert_eq!(Some(a), other.tick(0.1, 0.8));
        }
        Ok(())
    }
}
