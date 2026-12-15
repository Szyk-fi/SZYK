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
//! Pinned stmlib and Plaits delay-line recurrence. Fixed owned storage,
//! checked access, no allocator. Delay one returns the most recent write.
use super::hermite;

#[derive(Clone, Debug)]
pub struct DelayLine<const N: usize> {
    samples: [f32; N],
    write: usize,
}

impl<const N: usize> Default for DelayLine<N> {
    fn default() -> Self {
        Self {
            samples: [0.0; N],
            write: 0,
        }
    }
}

impl<const N: usize> DelayLine<N> {
    pub fn reset(&mut self) {
        self.samples.fill(0.0);
        self.write = 0;
    }

    pub fn write(&mut self, value: f32) -> Option<()> {
        if !value.is_finite() {
            return None;
        }
        *self.samples.get_mut(self.write)? = value;
        self.write = if self.write == 0 {
            N - 1
        } else {
            self.write - 1
        };
        Some(())
    }

    pub fn read(&self, delay: usize) -> Option<f32> {
        if N == 0 || delay >= N {
            return None;
        }
        self.wrapped(delay)
    }

    fn wrapped(&self, offset: usize) -> Option<f32> {
        let index = self.write.checked_add(offset)?.checked_rem(N)?;
        self.samples.get(index).copied()
    }

    pub fn linear(&self, delay: f32) -> Option<f32> {
        if N < 2 || !(0.0..N as f32).contains(&delay) {
            return None;
        }
        let i = delay as usize;
        let a = self.wrapped(i)?;
        let b = self.wrapped(i + 1)?;
        Some(a + (b - a) * (delay - i as f32))
    }

    pub fn cubic(&self, delay: f32) -> Option<f32> {
        if N < 4 || !(1.0..(N - 2) as f32).contains(&delay) {
            return None;
        }
        let i = delay as usize;
        hermite(
            [
                self.wrapped(i - 1)?,
                self.wrapped(i)?,
                self.wrapped(i + 1)?,
                self.wrapped(i + 2)?,
            ],
            delay - i as f32,
        )
    }

    pub fn allpass(&mut self, sample: f32, delay: usize, coefficient: f32) -> Option<f32> {
        if !sample.is_finite() || !(-0.999..=0.999).contains(&coefficient) {
            return None;
        }
        let delayed = self.read(delay)?;
        let write = sample + coefficient * delayed;
        let result = delayed - write * coefficient;
        if !result.is_finite() {
            return None;
        }
        self.write(write)?;
        Some(result)
    }
}
