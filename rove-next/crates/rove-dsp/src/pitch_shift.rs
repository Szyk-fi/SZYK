//! Original ROVE dual-read-head delay pitch shifter.
//! Fixed pitch ratio, borrowed audio memory and complementary triangular
//! crossfades. A creative real-time effect, not transparent time stretching.

use crate::{delay::DelayCursor, finite_sample};

pub struct PitchShiftEngine<M> {
    memory: M,
    cursor: DelayCursor,
    phase: f64,
    increment: f64,
    ratio: f64,
}

impl<M: AsRef<[f32]> + AsMut<[f32]>> PitchShiftEngine<M> {
    /// Storage length determines the sweep range and latency.
    /// Ratio is output pitch / input pitch; 1 is an unmodulated delay.
    /// The fixed ratio avoids discontinuities from abrupt parameter changes.
    pub fn new(mut memory: M, ratio: f64) -> Option<Self> {
        if !(16..=8192).contains(&memory.as_ref().len()) || !(0.5..=2.0).contains(&ratio) {
            return None;
        }
        let increment = (1.0 - ratio) / (memory.as_ref().len() - 2) as f64;
        memory.as_mut().fill(0.0);
        Some(Self {
            memory,
            cursor: DelayCursor::default(),
            phase: 0.0,
            increment,
            ratio,
        })
    }

    pub fn ratio(&self) -> f64 {
        self.ratio
    }

    pub fn reset(&mut self) {
        self.cursor.reset(self.memory.as_mut());
        self.phase = 0.0;
    }

    fn read(&self, phase: f64) -> Option<f64> {
        let delay = 1.0 + phase * (self.memory.as_ref().len() - 2) as f64;
        let whole = delay as usize;
        let fraction = delay - whole as f64;
        let a = f64::from(self.cursor.read(self.memory.as_ref(), whole)?);
        let b = f64::from(self.cursor.read(self.memory.as_ref(), whole + 1)?);
        Some(a + (b - a) * fraction)
    }

    /// The two heads share one ring. Each head has zero weight when
    /// wrapping, so the read-position jump is crossfaded by the other.
    /// Linear interpolation is not bandlimited and can produce aliasing.
    pub fn tick(&mut self, input: f32) -> Option<f32> {
        let second = if self.phase < 0.5 {
            self.phase + 0.5
        } else {
            self.phase - 0.5
        };
        let weight = 1.0 - (2.0 * self.phase - 1.0).abs();
        let a = self.read(self.phase)?;
        let b = self.read(second)?;
        let wet = a * weight + b * (1.0 - weight);
        self.cursor
            .write_sample(self.memory.as_mut(), finite_sample(input).clamp(-1.0, 1.0))?;
        self.phase += self.increment;
        if self.phase < 0.0 {
            self.phase += 1.0;
        } else if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        Some(finite_sample(wet as f32))
    }
}

/// Borrowed-storage compatibility alias.
pub type PitchShift<'a> = PitchShiftEngine<&'a mut [f32]>;

#[cfg(test)]
mod tests {
    use super::PitchShift;

    #[test]
    fn unity_is_a_fixed_causal_delay() -> Result<(), &'static str> {
        let mut memory = [0.0; 32];
        let mut shift = PitchShift::new(&mut memory, 1.0).ok_or("shift")?;
        for n in 0..64 {
            let wet = shift.tick(if n == 0 { 1.0 } else { 0.0 }).ok_or("tick")?;
            assert_eq!(wet, if n == 16 { 1.0 } else { 0.0 });
        }
        Ok(())
    }

    #[test]
    fn constant_input_and_wrapping_are_bounded() -> Result<(), &'static str> {
        for ratio in [0.5, 0.75, 1.25, 1.5, 2.0] {
            let mut memory = [0.0; 257];
            let mut shift = PitchShift::new(&mut memory, ratio).ok_or("shift")?;
            for n in 0..8192 {
                let wet = shift.tick(0.5).ok_or("tick")?;
                assert!((0.0..=0.5).contains(&wet));
                if n >= 257 {
                    assert!((wet - 0.5).abs() < 1e-6);
                }
            }
            shift.reset();
            assert_eq!(shift.tick(0.0), Some(0.0));
        }
        assert!(PitchShift::new(&mut [0.0; 8], 1.0).is_none());
        assert!(PitchShift::new(&mut [0.0; 32], f64::NAN).is_none());
        Ok(())
    }
}
