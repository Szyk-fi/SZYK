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
//! Pinned Plaits overdrive.h.
use crate::stmlib::{util::soft_clip, Interpolator};

#[derive(Clone, Copy, Debug, Default)]
pub struct Overdrive {
    pre: f32,
    post: f32,
}

impl Overdrive {
    pub fn process(&mut self, drive: f32, samples: &mut [f32]) -> Option<()> {
        if !(0.0..=1.0).contains(&drive)
            || samples.is_empty()
            || samples.len() > 128
            || !samples.iter().all(|v| v.is_finite())
        {
            return None;
        }
        let d2 = drive * drive;
        let a = drive * 0.5;
        let b = d2 * d2 * drive * 24.0;
        let pre = a + (b - a) * d2;
        let post = 1.0 / soft_clip(0.33 + drive * (2.0 - drive) * (pre - 0.33))?;
        let n = samples.len() as u32;
        let mut pr = Interpolator::new(self.pre, pre, n)?;
        let mut po = Interpolator::new(self.post, post, n)?;
        for sample in samples {
            *sample = soft_clip(pr.advance()? * *sample)? * po.advance()?;
        }
        self.pre = pr.value();
        self.post = po.value();
        Some(())
    }
}
