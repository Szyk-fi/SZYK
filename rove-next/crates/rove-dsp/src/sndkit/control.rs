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

//! Adapted sndkit dsp/qgliss.org and dsp/expmap.org.
//! Pinned revision f85a5437de51a6f142e4e0c637e7b28aa770c11a.

/// Phasor-clocked table quantizer with a delayed cubic glide.
/// The table is sampled only on initialization or a phase decrease.
/// A decrease is interpreted as a wrap, not reverse playback.
pub struct QuantizedGlide<'a> {
    table: &'a [f32],
    phase: Option<f64>,
    previous: f64,
    next: f64,
    glide: f64,
}

impl<'a> QuantizedGlide<'a> {
    pub fn new(table: &'a [f32]) -> Option<Self> {
        if !(1..=65536).contains(&table.len())
            || table.iter().any(|v| !v.is_finite())
        {
            return None;
        }
        Some(Self {
            table,
            phase: None,
            previous: 0.0,
            next: 0.0,
            glide: 0.5,
        })
    }

    pub fn reset(&mut self) {
        self.phase = None;
        self.previous = 0.0;
        self.next = 0.0;
        self.glide = 0.5;
    }

    /// Glide is the fraction of a cycle to hold the previous value.
    /// Glide=1 holds until the next wrap; glide=0 starts immediately.
    /// The glide setting is latched at the cycle boundary.
    pub fn tick(&mut self, input: f64, phase: f64, glide: f64) -> Option<f32> {
        if !(0.0..=1.0).contains(&input)
            || !(0.0..=1.0).contains(&phase)
            || !(0.0..=1.0).contains(&glide)
        {
            return None;
        }
        let index = ((input * self.table.len() as f64) as usize).min(self.table.len() - 1);
        let value = f64::from(*self.table.get(index)?);
        if let Some(last) = self.phase {
            if phase < last {
                self.previous = self.next;
                self.next = value;
                self.glide = glide;
            }
        } else {
            self.previous = value;
            self.next = value;
            self.glide = glide;
        }
        self.phase = Some(phase);
        let t = if self.glide == 1.0 {
            0.0
        } else {
            ((phase - self.glide) / (1.0 - self.glide)).clamp(0.0, 1.0)
        };
        let blend = t * t * t;
        Some((self.previous + (self.next - self.previous) * blend) as f32)
    }
}

/// Evaluate exp(x)-1 on a bounded interval without a math dependency.
/// Direct series avoids cancellation near zero.
fn exp_minus_one(x: f64) -> f64 {
    let mut term = x;
    let mut sum = x;
    for n in 2..=32 {
        term *= x / f64::from(n);
        sum += term;
    }
    sum
}

/// Prepared exponential response table. Original expmap transfer
/// expm1(input*slope)/expm1(slope), with the zero-slope limit defined.
/// Linear interpolation of 257 prepared points in the sample path.
pub struct ExponentialMap {
    values: [f64; 257],
}

impl ExponentialMap {
    pub fn new(slope: f64) -> Option<Self> {
        if !(-8.0..=8.0).contains(&slope) {
            return None;
        }
        let denominator = exp_minus_one(slope);
        let mut values = [0.0; 257];
        for (index, value) in values.iter_mut().enumerate() {
            let input = index as f64 / 256.0;
            *value = if slope == 0.0 {
                input
            } else {
                (exp_minus_one(input * slope) / denominator).clamp(0.0, 1.0)
            };
        }
        Some(Self { values })
    }

    pub fn map(&self, input: f64) -> Option<f32> {
        if !(0.0..=1.0).contains(&input) {
            return None;
        }
        let position = input * 256.0;
        let index = (position as usize).min(255);
        let fraction = position - index as f64;
        let a = *self.values.get(index)?;
        let b = *self.values.get(index + 1)?;
        Some((a + (b - a) * fraction) as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::{ExponentialMap, QuantizedGlide};

    #[test]
    fn quantizer_latches_and_glides() -> Result<(), &'static str> {
        let mut glide = QuantizedGlide::new(&[0.0, 1.0]).ok_or("glide")?;
        assert_eq!(glide.tick(0.0, 0.0, 0.5), Some(0.0));
        assert_eq!(glide.tick(1.0, 0.9, 0.0), Some(0.0));
        assert_eq!(glide.tick(1.0, 0.0, 0.5), Some(0.0));
        assert_eq!(glide.tick(0.0, 0.75, 0.0), Some(0.125));
        assert_eq!(glide.tick(0.0, 1.0, 0.0), Some(1.0));
        assert!(glide.tick(f64::NAN, 0.0, 0.5).is_none());
        assert_eq!(glide.tick(0.0, 0.0, 1.0), Some(1.0));
        assert_eq!(glide.tick(0.0, 0.9, 0.0), Some(1.0));
        glide.reset();
        assert_eq!(glide.tick(1.0, 0.0, 0.0), Some(1.0));
        Ok(())
    }

    #[test]
    fn map_endpoints_monotonicity_and_linear_limit() -> Result<(), &'static str> {
        for slope in [-8.0, -1.0, -1e-10, 0.0, 1e-10, 1.0, 8.0] {
            let map = ExponentialMap::new(slope).ok_or("map")?;
            assert_eq!(map.map(0.0), Some(0.0));
            assert_eq!(map.map(1.0), Some(1.0));
            let mut last = 0.0;
            for n in 0..=4096 {
                let x = f64::from(n) / 4096.0;
                let y = map.map(x).ok_or("value")?;
                assert!((last..=1.0).contains(&y));
                if slope == 0.0 {
                    assert_eq!(y, x as f32);
                }
                last = y;
            }
        }
        assert!(ExponentialMap::new(f64::NAN).is_none());
        Ok(())
    }
}
