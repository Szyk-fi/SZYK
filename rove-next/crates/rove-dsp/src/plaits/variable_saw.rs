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
//! Pinned Plaits variable_saw_oscillator.h (f4cfa7697095a28d292bff758beb51deb49b5a86).
//! Per-sample notch-saw to triangle morph. Smoothing belongs to the caller.
use crate::stmlib::{blep, integrated_blep};

#[derive(Clone, Copy, Debug)]
pub struct VariableSaw {
    phase: f32,
    next: f32,
    previous_width: f32,
    high: bool,
}

impl Default for VariableSaw {
    fn default() -> Self {
        Self {
            phase: 0.0,
            next: 0.0,
            previous_width: 0.5,
            high: false,
        }
    }
}

impl VariableSaw {
    pub fn tick(&mut self, frequency: f32, width: f32, shape: f32) -> Option<f32> {
        if !(0.0..=0.25).contains(&frequency)
            || !(0.0..=1.0).contains(&width)
            || !(0.0..=1.0).contains(&shape)
        {
            return None;
        }
        let margin = (frequency * 2.0).max(0.000001);
        let width = width.clamp(margin, 1.0 - margin);
        let up = 1.0 / width;
        let down = 1.0 / (1.0 - width);
        let triangle_step = (up + down) * frequency * shape;
        let notch = 1.0 - shape;
        let mut current = self.next;
        let mut next = 0.0;
        self.phase += frequency;
        if !self.high && self.phase >= width {
            let denominator = self.previous_width - width + frequency;
            let t = if denominator > 0.0 {
                ((self.phase - width) / denominator).clamp(0.0, 1.0)
            } else {
                0.0
            };
            correct(
                &mut current,
                &mut next,
                t,
                (1.2 - width) * notch,
                -triangle_step,
            );
            self.high = true;
        } else if self.phase >= 1.0 {
            self.phase -= 1.0;
            correct(
                &mut current,
                &mut next,
                (self.phase / frequency).clamp(0.0, 1.0),
                -1.2 * notch,
                triangle_step,
            );
            self.high = false;
        }
        let saw = if self.phase < width { self.phase } else { 1.2 };
        let triangle = if self.phase < width {
            self.phase * up
        } else {
            1.0 - (self.phase - width) * down
        };
        self.next = next + saw * notch + triangle * shape;
        self.previous_width = width;
        Some((2.0 * current - 1.0) / 1.2)
    }
}

fn correct(current: &mut f32, next: &mut f32, t: f32, step: f32, slope: f32) {
    if let Some((a, b)) = blep(t) {
        *current += step * a;
        *next += step * b;
    }
    if let Some((a, b)) = integrated_blep(t) {
        *current += slope * a;
        *next += slope * b;
    }
}
