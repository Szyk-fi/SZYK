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

//! sndkit dsp/modalres.org, revision f85a5437de51a6f142e4e0c637e7b28aa770c11a.
//! MIT option for the tangled implementation. Coefficients use a restricted
//! frequency domain to preserve stability of the original recurrence.
use crate::finite_sample;

#[derive(Clone, Copy, Debug)]
pub struct Coefficients {
    b1: f32,
    a1: f32,
    a2: f32,
    scale: f32,
}

impl Coefficients {
    pub fn new(frequency: f32, sample_rate: u32, q: f32) -> Option<Self> {
        if !(8000..=192000).contains(&sample_rate)
            || !(20.0..=sample_rate as f32 * 0.2).contains(&frequency)
            || !(0.5..=500.0).contains(&q)
        {
            return None;
        }
        let w = (f64::from(frequency) * 2.0 * core::f64::consts::PI) as f32;
        let a = sample_rate as f32 / w;
        let b = a * a;
        let d = a * 0.5;
        let b1 = (1.0 / f64::from(b + d / q)) as f32;
        let a1 = ((1.0 - 2.0 * f64::from(b)) * f64::from(b1)) as f32;
        let a2 = (b - d / q) * b1;
        // Jury stability conditions for the stored (rounded) coefficients.
        if !(a2.abs() < 1.0
            && 1.0 + f64::from(a1) + f64::from(a2) > 0.0
            && 1.0 - f64::from(a1) + f64::from(a2) > 0.0)
        {
            return None;
        }
        Some(Self {
            b1,
            a1,
            a2,
            scale: d,
        })
    }
}

/// One-sample-delayed excitation, just as in the source.
#[derive(Default)]
pub struct Resonator {
    input: f32,
    current: f32,
    previous: f32,
}

impl Resonator {
    pub fn tick(&mut self, input: f32, c: Coefficients) -> f32 {
        let out = finite_sample(c.b1 * self.input - c.a1 * self.current - c.a2 * self.previous);
        self.previous = self.current;
        self.current = out;
        self.input = finite_sample(input).clamp(-1.0, 1.0);
        finite_sample(out * c.scale)
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}
