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
//! Original 32 six-operator routing rows and floating-point operator kernel.
use crate::plaits::sine::sine_pm;

pub const OPERATORS: usize = 6;
pub const ALGORITHMS: usize = 32;
const ROUTING: [[u8; OPERATORS]; ALGORITHMS] = [
    [0x71, 0x11, 0x11, 0x14, 0x01, 0x14],
    [0x01, 0x11, 0x11, 0x14, 0x71, 0x14],
    [0x71, 0x11, 0x14, 0x01, 0x11, 0x14],
    [0x31, 0x11, 0x54, 0x01, 0x11, 0x14],
    [0x71, 0x14, 0x01, 0x14, 0x01, 0x14],
    [0x31, 0x54, 0x01, 0x14, 0x01, 0x14],
    [0x71, 0x11, 0x05, 0x14, 0x01, 0x14],
    [0x01, 0x11, 0x75, 0x14, 0x01, 0x14],
    [0x01, 0x11, 0x05, 0x14, 0x71, 0x14],
    [0x01, 0x05, 0x14, 0x71, 0x11, 0x14],
    [0x71, 0x05, 0x14, 0x01, 0x11, 0x14],
    [0x01, 0x05, 0x05, 0x14, 0x71, 0x14],
    [0x71, 0x05, 0x05, 0x14, 0x01, 0x14],
    [0x71, 0x05, 0x11, 0x14, 0x01, 0x14],
    [0x01, 0x05, 0x11, 0x14, 0x71, 0x14],
    [0x71, 0x11, 0x02, 0x25, 0x05, 0x14],
    [0x01, 0x11, 0x02, 0x25, 0x75, 0x14],
    [0x01, 0x11, 0x11, 0x75, 0x05, 0x14],
    [0x71, 0x14, 0x14, 0x01, 0x11, 0x14],
    [0x01, 0x05, 0x14, 0x71, 0x14, 0x14],
    [0x01, 0x14, 0x14, 0x71, 0x14, 0x14],
    [0x71, 0x14, 0x14, 0x14, 0x01, 0x14],
    [0x71, 0x14, 0x14, 0x01, 0x14, 0x04],
    [0x71, 0x14, 0x14, 0x14, 0x04, 0x04],
    [0x71, 0x14, 0x14, 0x04, 0x04, 0x04],
    [0x71, 0x05, 0x14, 0x01, 0x14, 0x04],
    [0x01, 0x05, 0x14, 0x71, 0x14, 0x04],
    [0x04, 0x71, 0x11, 0x14, 0x01, 0x14],
    [0x71, 0x14, 0x01, 0x14, 0x04, 0x04],
    [0x04, 0x71, 0x11, 0x14, 0x04, 0x04],
    [0x71, 0x14, 0x04, 0x04, 0x04, 0x04],
    [0x74, 0x04, 0x04, 0x04, 0x04, 0x04],
];

pub fn routing(algorithm: u8) -> Option<&'static [u8; OPERATORS]> {
    ROUTING.get(usize::from(algorithm))
}

pub fn is_modulator(algorithm: u8, operator: usize) -> Option<bool> {
    Some(routing(algorithm)?.get(operator)? & 3 != 0)
}

#[derive(Clone, Copy, Debug, Default)]
struct Operator {
    phase: u32,
    amplitude: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Core {
    operators: [Operator; OPERATORS],
    feedback: [f32; 2],
}

impl Core {
    pub fn reset_phases(&mut self) {
        for op in &mut self.operators {
            op.phase = 0;
        }
    }

    pub fn feedback_state(&self) -> [f32; 2] {
        self.feedback
    }

    /// Overwrite a mono output block. Frequencies are cycles/sample, levels
    /// are linear amplitudes. Advance phase before evaluation, and interpolate
    /// amplitude after each sample, in the same order as the source kernel.
    pub fn render(
        &mut self,
        algorithm: u8,
        feedback: u8,
        frequencies: [f32; OPERATORS],
        amplitudes: [f32; OPERATORS],
        out: &mut [f32],
    ) -> Option<()> {
        let row = routing(algorithm)?;
        if feedback > 7
            || out.is_empty()
            || out.len() > 128
            || !frequencies.iter().all(|f| f.is_finite() && *f >= 0.0)
            || !amplitudes.iter().all(|a| a.is_finite() && *a >= 0.0)
        {
            return None;
        }
        let increments = frequencies.map(|f| (f.min(0.5) * 4_294_967_296.0) as u32);
        let mut steps = [0.0; OPERATORS];
        for ((step, op), a) in steps.iter_mut().zip(&self.operators).zip(amplitudes) {
            *step = (a.min(4.0) - op.amplitude) / out.len() as f32;
        }
        let scale = if feedback == 0 {
            0.0
        } else {
            (1_u32 << feedback) as f32 / 512.0
        };
        for sample in out {
            let mut buses = [0.0_f32; 3];
            for (((op, &flags), increment), step) in self
                .operators
                .iter_mut()
                .zip(row)
                .zip(increments)
                .zip(steps)
            {
                let input = match (flags >> 4) & 3 {
                    0 => 0.0,
                    3 => (self.feedback[0] + self.feedback[1]) * scale,
                    bus => *buses.get(usize::from(bus))?,
                };
                op.phase = op.phase.wrapping_add(increment);
                let value = sine_pm(op.phase, input)? * op.amplitude;
                op.amplitude += step;
                if flags & 0x40 != 0 {
                    self.feedback = [value, self.feedback[0]];
                }
                let output = buses.get_mut(usize::from(flags & 3))?;
                if flags & 4 != 0 {
                    *output += value;
                } else {
                    *output = value;
                }
            }
            *sample = *buses.first()?;
        }
        Some(())
    }
}
