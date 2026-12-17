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

//! sndkit dsp/sparse.org and its 31-bit LCG.
//! Source revision f85a5437de51a6f142e4e0c637e7b28aa770c11a.

/// Bipolar noise impulses at an expected rate in impulses per sample.
/// Each generator has independent, reproducible state. The rate is a
/// probability, not a periodic clock. Frequency zero always outputs zero.
pub struct SparseNoise {
    state: u32,
}

impl SparseNoise {
    pub fn new(seed: u32) -> Self {
        Self {
            state: seed & 0x7fff_ffff,
        }
    }

    pub fn reset(&mut self, seed: u32) {
        *self = Self::new(seed);
    }

    fn unit(&mut self) -> f64 {
        self.state = self
            .state
            .wrapping_mul(1_103_515_245)
            .wrapping_add(12_345)
            & 0x7fff_ffff;
        f64::from(self.state) / 2_147_483_648.0
    }

    pub fn tick(&mut self, probability: f64) -> Option<f32> {
        if !(0.0..=1.0).contains(&probability) {
            return None;
        }
        let output = if self.unit() < probability {
            2.0 * self.unit() - 1.0
        } else {
            0.0
        };
        Some(crate::finite_sample(output as f32))
    }
}
