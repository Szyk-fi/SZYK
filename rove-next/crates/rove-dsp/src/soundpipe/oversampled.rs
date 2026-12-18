// The MIT License (MIT)
//
// Copyright (c) 2020 Paul Batchelor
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
//
//! Soundpipe saturator.c at 3efb43bdabd0ed23b17c694292b5a79f1692a3ea.
//! Source filter sections with corrected output cascade. Fixed 8x oversampling;
//! costly relative to the other sample kernels, not target-performance tested.

use crate::biquad::{Biquad, Coefficients};

fn sections() -> Option<[Biquad; 6]> {
    let c = [
        Coefficients::new([2.60687e-5, 2.98697e-5, 2.60687e-5], [-1.31885, 0.437162])?,
        Coefficients::new([1.0, -0.800256, 1.0], [-1.38301, 0.496576])?,
        Coefficients::new([1.0, -1.42083, 1.0], [-1.48787, 0.594413])?,
        Coefficients::new([1.0, -1.6374, 1.0], [-1.60688, 0.707142])?,
        Coefficients::new([1.0, -1.7261, 1.0], [-1.7253, 0.822156])?,
        Coefficients::new([1.0, -1.75999, 1.0], [-1.84111, 0.938811])?,
    ];
    Some(c.map(Biquad::new))
}

pub struct OversampledSaturator {
    up: [Biquad; 6],
    dc: [Biquad; 2],
    down: [Biquad; 6],
}

impl OversampledSaturator {
    pub fn new(sample_rate: u32) -> Option<Self> {
        if !(8000..=192000).contains(&sample_rate) {
            return None;
        }
        let f = f64::from(sample_rate) * 16.0;
        let w = 10.0 * core::f64::consts::PI;
        let b = f / (f + w);
        let c = Coefficients::new([b, -b, 0.0], [(w - f) / (w + f), 0.0])?;
        Some(Self {
            up: sections()?,
            dc: [Biquad::new(c), Biquad::new(c)],
            down: sections()?,
        })
    }

    pub fn reset(&mut self) {
        for section in self
            .up
            .iter_mut()
            .chain(self.dc.iter_mut())
            .chain(self.down.iter_mut())
        {
            section.reset();
        }
    }

    pub fn tick(&mut self, input: f32, drive: f32, offset: f32) -> Option<f32> {
        if !(-1.0..=1.0).contains(&input)
            || !(0.0..=16.0).contains(&drive)
            || !(-1.0..=1.0).contains(&offset)
        {
            return None;
        }
        let mut output = 0.0;
        for i in 0..8 {
            let mut u = if i == 0 { 8.0 * input * drive } else { 0.0 };
            for section in &mut self.up {
                u = section.tick(u);
            }
            u += offset;
            u /= 1.0 + u.abs();
            for section in &mut self.dc {
                u = section.tick(u);
            }
            for section in &mut self.down {
                u = section.tick(u);
            }
            output = u;
        }
        Some(output)
    }
}
