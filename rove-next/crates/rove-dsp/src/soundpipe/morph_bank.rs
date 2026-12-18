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
//! Soundpipe oscmorph.c at 3efb43bdabd0ed23b17c694292b5a79f1692a3ea.

/// User-provided equal-width wave tables in one contiguous borrowed bank.
/// Linear interpolation across both phase and table coordinates. No
/// anti-aliasing; use bandwidth-limited tables prepared for the pitch range.
pub struct MorphBank<'a> {
    samples: &'a [f32],
    width: usize,
    count: usize,
    phase: f64,
}

impl<'a> MorphBank<'a> {
    pub fn new(samples: &'a [f32], width: usize) -> Option<Self> {
        if !(2..=65_536).contains(&width)
            || !samples.len().is_multiple_of(width)
            || !(2..=256).contains(&(samples.len() / width))
            || samples.iter().any(|v| !(-16.0..=16.0).contains(v))
        {
            return None;
        }
        Some(Self {
            samples,
            width,
            count: samples.len() / width,
            phase: 0.0,
        })
    }

    pub fn reset(&mut self, phase: f64) -> bool {
        if !(0.0..1.0).contains(&phase) {
            return false;
        }
        self.phase = phase;
        true
    }

    fn interpolate(&self, table: usize) -> Option<f64> {
        let p = self.phase * self.width as f64;
        let i = (p as usize).min(self.width - 1);
        let fraction = p - i as f64;
        let offset = table * self.width;
        let a = f64::from(*self.samples.get(offset + i)?);
        let b = f64::from(*self.samples.get(offset + (i + 1) % self.width)?);
        Some(a + (b - a) * fraction)
    }

    pub fn tick(&mut self, increment: f64, morph: f32, amplitude: f32) -> Option<f32> {
        if !(-0.5..=0.5).contains(&increment)
            || !(0.0..=1.0).contains(&morph)
            || !(-1.0..=1.0).contains(&amplitude)
        {
            return None;
        }
        let x = f64::from(morph) * (self.count - 1) as f64;
        let i = (x as usize).min(self.count - 1);
        let j = (i + 1).min(self.count - 1);
        let a = self.interpolate(i)?;
        let b = self.interpolate(j)?;
        let p = self.phase + increment;
        self.phase = if p < 0.0 {
            p + 1.0
        } else if p >= 1.0 {
            p - 1.0
        } else {
            p
        };
        Some(((a + (b - a) * (x - i as f64)) * f64::from(amplitude)) as f32)
    }
}
