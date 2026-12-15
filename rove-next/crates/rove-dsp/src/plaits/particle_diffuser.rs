// Copyright 2016 Emilie Gillet.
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
//! Pinned diffuser.h and fx_engine.h, with stmlib cosine LFO recurrence.
//! The original 12-bit fixed-point storage and delay topology are retained.
const MASK: usize = 8191;
const LENGTHS: [usize; 7] = [126, 180, 269, 444, 1653, 2010, 3411];
const BASES: [usize; 7] = [0, 127, 308, 578, 1023, 2677, 4688];

#[derive(Clone, Debug)]
pub struct ParticleDiffuser {
    buffer: [i16; 8192],
    write: usize,
    low: f32,
    y0: f32,
    y1: f32,
    coefficient: f32,
    lfo: f32,
}

impl ParticleDiffuser {
    pub fn new(rate: u32) -> Option<Self> {
        if !(8_000..=192_000).contains(&rate) {
            return None;
        }
        let frequency = 0.3 / rate as f32 * 32.0;
        let f = 0.25 - frequency;
        let coefficient = 16.0 * f * (1.0 - 2.0 * f);
        let y1 = coefficient * 0.25;
        Some(Self {
            buffer: [0; 8192],
            write: 0,
            low: 0.0,
            y0: 0.5,
            y1,
            coefficient,
            lfo: y1 + 0.5,
        })
    }

    fn read(&self, line: usize, offset: usize) -> f32 {
        let base = BASES.get(line).copied().unwrap_or(0);
        let index = (self.write + base + offset) & MASK;
        f32::from(self.buffer.get(index).copied().unwrap_or(0)) / 4096.0
    }

    fn tap(&self, line: usize, offset: f32) -> f32 {
        let i = offset as usize;
        let a = self.read(line, i);
        let b = self.read(line, i + 1);
        a + (b - a) * (offset - i as f32)
    }

    fn store(&mut self, line: usize, value: f32) {
        if let Some(&base) = BASES.get(line) {
            if let Some(sample) = self.buffer.get_mut((self.write + base) & MASK) {
                *sample = (value * 4096.0) as i16;
            }
        }
    }

    fn allpass(&mut self, line: usize, delayed: f32, input: f32, k: f32) -> f32 {
        let accumulator = input + delayed * k;
        self.store(line, accumulator);
        accumulator * -k + delayed
    }

    pub fn tick(&mut self, input: f32, amount: f32, rt: f32) -> Option<f32> {
        if !input.is_finite()
            || !(0.0..=1.0).contains(&amount)
            || !(0.0..=0.75).contains(&rt)
        {
            return None;
        }
        self.write = self.write.wrapping_sub(1) & MASK;
        if self.write & 31 == 0 {
            let temp = self.y0;
            self.y0 = self.coefficient * self.y0 - self.y1;
            self.y1 = temp;
        }
        // Keep the modulated reads inside their original allocated lines.
        self.lfo = (self.y1 + 0.5).clamp(0.0, 1.0);
        let k = 0.625;
        let mut value = input;
        for (i, length) in LENGTHS.iter().take(3).enumerate() {
            value = self.allpass(i, self.read(i, length - 1), value, k);
        }
        value = self.allpass(3, self.tap(3, 400.0 + 43.0 * self.lfo), value, k);
        value += self.tap(6, 3070.0 + 340.0 * self.lfo) * rt;
        self.low += 0.75 * (value - self.low);
        value = self.allpass(4, self.read(4, LENGTHS[4] - 1), self.low, -k);
        value = self.allpass(5, self.read(5, LENGTHS[5] - 1), value, k);
        self.store(6, value);
        Some(input + amount * (2.0 * value - input))
    }
}
