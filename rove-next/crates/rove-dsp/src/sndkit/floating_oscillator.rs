// The MIT License (MIT)
//
// Copyright (c) 2022 Paul Batchelor
//
// Permission is hereby granted, free of charge, to any person obtaining a copy
// of this software and associated documentation files (the "Software"), to deal
// in the Software without restriction, including without limitation the rights
// to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
// copies of the Software, and to permit persons to whom the Software is
// furnished to do so, subject to the following conditions:
//
// The above copyright notice and this permission notice shall be included in
// all copies or substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
// AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
// OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
// THE SOFTWARE.

//! Adapted sndkit dsp/oscf.org, pinned revision
//! f85a5437de51a6f142e4e0c637e7b28aa770c11a.
//! Arbitrary-length periodic table oscillator with signed phase advance.

/// Borrowed normalized single-cycle waveform. Table size need not be
/// a power of two. Interpolation is linear, not bandlimited.
pub struct FloatingOscillator<'a> {
    table: &'a [f32],
    phase: f64,
    increment: f64,
}

impl<'a> FloatingOscillator<'a> {
    pub fn new(table: &'a [f32], phase: f64, increment: f64) -> Option<Self> {
        if !(2..=65536).contains(&table.len())
            || table.iter().any(|v| !(-1.0..=1.0).contains(v))
            || !(0.0..1.0).contains(&phase)
            || !(-0.49..=0.49).contains(&increment)
        {
            return None;
        }
        Some(Self {
            table,
            phase,
            increment,
        })
    }

    pub fn set_increment(&mut self, increment: f64) -> bool {
        if !(-0.49..=0.49).contains(&increment) {
            return false;
        }
        self.increment = increment;
        true
    }

    pub fn reset(&mut self, phase: f64) -> bool {
        if !(0.0..1.0).contains(&phase) {
            return false;
        }
        self.phase = phase;
        true
    }

    pub fn phase(&self) -> f64 {
        self.phase
    }

    pub fn tick(&mut self) -> Option<f32> {
        let length = self.table.len();
        let position = self.phase * length as f64;
        let index = (position as usize).min(length - 1);
        let fraction = position - index as f64;
        let next = (index + 1) % length;
        let a = f64::from(*self.table.get(index)?);
        let b = f64::from(*self.table.get(next)?);
        let output = a + (b - a) * fraction;
        self.phase += self.increment;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        } else if self.phase < 0.0 {
            self.phase += 1.0;
        }
        // Rounding a tiny negative phase plus one may produce 1.0.
        if self.phase >= 1.0 {
            self.phase = 0.0;
        }
        Some(crate::finite_sample(output as f32))
    }
}

#[cfg(test)]
mod tests {
    use super::FloatingOscillator;

    #[test]
    fn non_power_of_two_table_and_reverse() -> Result<(), &'static str> {
        let table = [0.0, 0.75, -0.75];
        let mut oscillator = FloatingOscillator::new(&table, 0.0, 1.0 / 3.0).ok_or("oscillator")?;
        for _ in 0..8 {
            for expected in [0.0, 0.75, -0.75] {
                assert!((oscillator.tick().ok_or("tick")? - expected).abs() < 1e-6);
            }
        }
        assert!(oscillator.reset(0.0));
        assert!(oscillator.set_increment(-1.0 / 3.0));
        for expected in [0.0, -0.75, 0.75] {
            assert!((oscillator.tick().ok_or("tick")? - expected).abs() < 1e-6);
        }
        Ok(())
    }

    #[test]
    fn fractional_wrap_and_invalid_inputs() -> Result<(), &'static str> {
        let mut oscillator =
            FloatingOscillator::new(&[0.0, 1.0, 0.0, -1.0, -0.5], 0.9, 0.0).ok_or("oscillator")?;
        assert!((oscillator.tick().ok_or("tick")? + 0.25).abs() < 1e-6);
        assert!(oscillator.set_increment(0.49));
        for _ in 0..8192 {
            assert!((-1.0..=1.0).contains(&oscillator.tick().ok_or("tick")?));
            assert!((0.0..1.0).contains(&oscillator.phase()));
        }
        assert!(!oscillator.reset(1.0));
        assert!(!oscillator.set_increment(f64::NAN));
        assert!(FloatingOscillator::new(&[0.0], 0.0, 0.0).is_none());
        Ok(())
    }
}
