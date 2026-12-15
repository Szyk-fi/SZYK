// Copyright 2014 Emilie Gillet.
//
// Author: Emilie Gillet (emilie.o.gillet@gmail.com)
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
//! Pinned ensemble.h and fx_engine.h (f4cfa7697095a28d292bff758beb51deb49b5a86).
//! Two 511-sample delay lines in one 1024-sample circular store.
use super::sine::sine_raw;

#[derive(Clone, Debug)]
pub struct Ensemble {
    buffer: [f32; 1024],
    write: usize,
    slow: u32,
    fast: u32,
    increments: [u32; 2],
}

impl Ensemble {
    pub fn new(rate: u32) -> Option<Self> {
        if !(8_000..=192_000).contains(&rate) {
            return None;
        }
        let scale = 47_872.34 / rate as f32;
        Some(Self {
            buffer: [0.0; 1024],
            write: 0,
            slow: 0,
            fast: 0,
            increments: [(67_289.0 * scale) as u32, (589_980.0 * scale) as u32],
        })
    }

    fn tap(&self, base: usize, delay: f32) -> f32 {
        let i = delay as usize;
        let t = delay - i as f32;
        let a = self
            .buffer
            .get((self.write + base + i) & 1023)
            .copied()
            .unwrap_or(0.0);
        let b = self
            .buffer
            .get((self.write + base + i + 1) & 1023)
            .copied()
            .unwrap_or(0.0);
        a + (b - a) * t
    }

    pub fn tick(&mut self, left: f32, right: f32, amount: f32, depth: f32) -> Option<(f32, f32)> {
        if !left.is_finite()
            || !right.is_finite()
            || !(0.0..=1.0).contains(&amount)
            || !(0.0..=1.0).contains(&depth)
        {
            return None;
        }
        self.write = self.write.wrapping_sub(1) & 1023;
        *self.buffer.get_mut(self.write)? = left;
        *self.buffer.get_mut((self.write + 512) & 1023)? = right;
        self.slow = self.slow.wrapping_add(self.increments[0]);
        self.fast = self.fast.wrapping_add(self.increments[1]);
        let [a, b, c] = [0_u32, 1_417_339_207, 2_834_678_415].map(|offset| {
            192.0
                + sine_raw(self.slow.wrapping_add(offset)) * (depth * 160.0)
                + sine_raw(self.fast.wrapping_add(offset)) * (depth * 16.0)
        });
        let l = self.tap(0, a) * 0.33 + self.tap(0, b) * 0.33 + self.tap(512, c) * 0.33;
        let r = self.tap(512, a) * 0.33 + self.tap(512, b) * 0.33 + self.tap(0, c) * 0.33;
        let dry = 1.0 - amount * 0.5;
        Some((l * amount + left * dry, r * amount + right * dry))
    }
}
