// Copyright 2021 Emilie Gillet.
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
//! Pinned Plaits engine2/phase_distortion_engine.cc (f4cfa7697095a28d292bff758beb51deb49b5a86).
//! Two-times oversampled synced and free-running phase distortion.
//! Uses the existing bounded variable-shape recurrence and original sine LUT.

use super::{
    fm::{note_frequency, ratio_semitones, valid},
    sine::sine,
    virtual_analog::Parameters,
};
use crate::{
    stmlib::{units::semitones_to_ratio, Interpolator},
    variable_shape::{ShapeControl, VariableShape},
};

#[derive(Clone, Copy, Debug)]
pub struct PhaseDistortion {
    rate: u32,
    synced: VariableShape,
    free: VariableShape,
    controls: [f32; 4],
}

fn cosine(phase: f32) -> Option<f32> {
    let phase = phase + 0.25;
    // Explicit signed wrapping for BLEP transients below zero.
    let mut wrapped = phase - (phase as i32) as f32;
    if wrapped < 0.0 {
        wrapped += 1.0;
    }
    sine(wrapped)
}

impl PhaseDistortion {
    pub fn new(rate: u32) -> Option<Self> {
        if !(8_000..=192_000).contains(&rate) {
            return None;
        }
        Some(Self {
            rate,
            synced: VariableShape::default(),
            free: VariableShape::default(),
            controls: [0.0, 0.01, 0.5, 0.0],
        })
    }

    pub fn render(&mut self, p: Parameters, out: &mut [f32], aux: &mut [f32]) -> Option<()> {
        if !valid(p) || out.len() != aux.len() || out.is_empty() || out.len() > 128 {
            return None;
        }
        let f0 = 0.5 * note_frequency(p.note, self.rate)?;
        let mf = (f0 * semitones_to_ratio(ratio_semitones(p.harmonics)?)?).min(0.25);
        let width = 0.5 + p.morph * 0.49;
        let amount = 8.0 * p.timbre * p.timbre * (1.0 - mf * 3.8);
        let target = ShapeControl::new(f0.min(0.25), mf, width, 0.0)?.values();
        let [m0, f0, w0, a0] = self.controls;
        let [m1, f1, w1, _] = target;
        let frames = 2 * out.len() as u32;
        let mut master = Interpolator::new(m0, m1, frames)?;
        let mut frequency = Interpolator::new(f0, f1, frames)?;
        let mut width = Interpolator::new(w0, w1, frames)?;
        let mut depth = Interpolator::new(a0, amount, frames)?;
        for (main, secondary) in out.iter_mut().zip(aux.iter_mut()) {
            let mut x = 0.0;
            let mut y = 0.0;
            for _ in 0..2 {
                let control = ShapeControl::new(
                    master.advance()?.clamp(0.0, 0.25),
                    frequency.advance()?.clamp(0.0, 0.25),
                    width.advance()?.clamp(0.0, 1.0),
                    0.0,
                )?;
                let depth = depth.advance()?.clamp(0.0, 8.0);
                x += 0.5 * cosine(self.synced.tick_phase(control, depth, true)?)?;
                y += 0.5 * cosine(self.free.tick_phase(control, depth, false)?)?;
            }
            *main = x;
            *secondary = y;
        }
        self.controls = [
            master.value(),
            frequency.value(),
            width.value(),
            depth.value(),
        ];
        Some(())
    }
}
