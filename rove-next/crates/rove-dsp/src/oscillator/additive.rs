//! Original ROVE harmonic-bank additive oscillator.
//! Fixed number of partials; Nyquist fade and bounded normalization.

use crate::plaits::sine::sine_no_wrap;

/// Harmonic amplitudes are signed, so negative values invert phase.
/// The oscillator shares a fundamental phase across all partials.
pub struct Additive<const N: usize> {
    amplitudes: [f32; N],
    phase: f64,
    increment: f64,
}

impl<const N: usize> Additive<N> {
    pub fn new(amplitudes: [f32; N], increment: f64) -> Option<Self> {
        if !(1..=64).contains(&N)
            || amplitudes.iter().any(|a| !(-1.0..=1.0).contains(a))
            || !(0.0..=0.49).contains(&increment)
        {
            return None;
        }
        Some(Self {
            amplitudes,
            phase: 0.0,
            increment,
        })
    }

    pub fn set_increment(&mut self, increment: f64) -> bool {
        if !(0.0..=0.49).contains(&increment) {
            return false;
        }
        self.increment = increment;
        true
    }

    /// Retains phase; smooth amplitude changes at the host boundary.
    pub fn set_amplitudes(&mut self, amplitudes: [f32; N]) -> bool {
        if amplitudes.iter().any(|a| !(-1.0..=1.0).contains(a)) {
            return false;
        }
        self.amplitudes = amplitudes;
        true
    }

    pub fn reset(&mut self) {
        self.phase = 0.0;
    }

    /// Partials fade from 0.4 to 0.49 cycles/sample, and higher
    /// harmonics are skipped. Normalization uses the original
    /// amplitude sum, preserving the fade rather than compensating it.
    /// This avoids above-Nyquist partials at fixed pitch, but is not
    /// a guarantee against aliasing under rapid modulation.
    pub fn tick(&mut self) -> f32 {
        let mut sum = 0.0_f64;
        let mut weight = 0.0_f64;
        for (index, amplitude) in self.amplitudes.iter().enumerate() {
            let harmonic = (index + 1) as f64;
            let frequency = self.increment * harmonic;
            weight += f64::from(amplitude.abs());
            if frequency >= 0.49 {
                continue;
            }
            let fade = ((0.49 - frequency) / 0.09).clamp(0.0, 1.0);
            let phase = self.phase * harmonic;
            let fraction = phase - phase as u32 as f64;
            let sample = sine_no_wrap(fraction as f32).unwrap_or(0.0);
            sum += f64::from(sample) * f64::from(*amplitude) * fade;
        }
        self.phase += self.increment;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        crate::finite_sample((sum / weight.max(1.0)) as f32).clamp(-1.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::Additive;

    #[test]
    fn fundamental_and_reset() -> Result<(), &'static str> {
        let mut oscillator = Additive::new([1.0], 0.25).ok_or("oscillator")?;
        for expected in [0.0_f32, 1.0, 0.0, -1.0] {
            assert!((oscillator.tick() - expected).abs() < 1e-6);
        }
        oscillator.reset();
        assert_eq!(oscillator.tick(), 0.0);
        assert!(!oscillator.set_increment(f64::NAN));
        Ok(())
    }

    #[test]
    fn harmonics_above_nyquist_are_removed() -> Result<(), &'static str> {
        let mut oscillator = Additive::new([0.0, 0.0, 1.0], 0.2).ok_or("oscillator")?;
        for _ in 0..1024 {
            assert_eq!(oscillator.tick(), 0.0);
        }
        assert!(Additive::new([1.0; 65], 0.1).is_none());
        assert!(Additive::new([f32::NAN], 0.1).is_none());
        Ok(())
    }

    #[test]
    fn dense_signed_partial_bank_remains_bounded() -> Result<(), &'static str> {
        let amplitudes = core::array::from_fn::<_, 64, _>(|i| if i % 2 == 0 { 1.0 } else { -1.0 });
        let mut oscillator = Additive::new(amplitudes, 0.0007).ok_or("oscillator")?;
        for _ in 0..8192 {
            assert!((-1.0..=1.0).contains(&oscillator.tick()));
        }
        assert!(!oscillator.set_amplitudes([2.0; 64]));
        Ok(())
    }
}
