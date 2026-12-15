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
//! Pinned engine2/virtual_analog_vcf_engine.cc (f4cfa7697095a28d292bff758beb51deb49b5a86).
use super::{
    fm::{note_frequency, valid},
    virtual_analog::Parameters,
};
use crate::{
    stmlib::{
        filter::{fast_tan, Svf},
        units::semitones_to_ratio,
        util::soft_clip,
        Interpolator,
    },
    variable_shape::{ShapeControl, VariableShape},
};

#[derive(Clone, Copy, Debug)]
pub struct VirtualAnalogVcf {
    rate: u32,
    oscillator: VariableShape,
    sub: VariableShape,
    first: Svf,
    second: Svf,
    controls: [f32; 5],
    osc_controls: [f32; 3],
}

impl VirtualAnalogVcf {
    pub fn new(rate: u32) -> Option<Self> {
        if !(8_000..=192_000).contains(&rate) {
            return None;
        }
        Some(Self {
            rate,
            oscillator: VariableShape::default(),
            sub: VariableShape::default(),
            first: Svf::new(0.0, 0.5)?,
            second: Svf::new(0.0, 0.5)?,
            controls: [0.0; 5],
            osc_controls: [0.01, 0.5, 0.0],
        })
    }

    pub fn render(&mut self, p: Parameters, out: &mut [f32], aux: &mut [f32]) -> Option<()> {
        if !valid(p) || out.len() != aux.len() || out.is_empty() || out.len() > 128 {
            return None;
        }
        let f0 = note_frequency(p.note, self.rate)?.min(0.25);
        let shape = ((p.morph - 0.25) * 2.0 + 0.5).clamp(0.5, 1.0);
        let width = if p.morph > 0.75 {
            2.5 - p.morph * 2.0
        } else {
            (p.morph - 0.5) * 2.0 + 0.5
        };
        let width = width.clamp(0.5, 0.98);
        let sub_gain = ((p.morph - 0.5).abs() - 0.3).max(0.0) * 5.0;
        let cutoff = f0 * semitones_to_ratio((p.timbre - 0.2) * 120.0)?;
        let stage2 = (1.0 - (p.harmonics - 0.4) * 4.0).clamp(0.0, 1.0);
        let resonance = 2.667 * ((p.harmonics - 0.5).abs() - 0.125).max(0.0);
        let resonance_sq = resonance * resonance;
        let q = resonance_sq * resonance_sq * 48.0;
        let gain = (p.harmonics - 0.7 + 0.85).clamp(0.7 - resonance_sq * 0.3, 1.0);

        let n = out.len() as u32;
        let [s, c, t, r, g] = self.controls;
        let mut sub = Interpolator::new(s, sub_gain, n)?;
        let mut cutoff = Interpolator::new(c, cutoff, n)?;
        let mut stage = Interpolator::new(t, stage2, n)?;
        let mut q = Interpolator::new(r, q, n)?;
        let mut gain = Interpolator::new(g, gain, n)?;
        let [f, w, s] = self.osc_controls;
        let mut freq = Interpolator::new(f, f0, n)?;
        let mut width = Interpolator::new(w, width, n)?;
        let mut shape = Interpolator::new(s, shape, n)?;
        for (main, high) in out.iter_mut().zip(aux.iter_mut()) {
            let f = freq.advance()?.clamp(0.0, 0.25);
            let osc = self.oscillator.tick(ShapeControl::new(
                0.0,
                f,
                width.advance()?.clamp(0.0, 1.0),
                shape.advance()?.clamp(0.0, 1.0),
            )?);
            let sub_osc = self.sub.tick(ShapeControl::new(0.0, f * 0.501, 0.5, 1.0)?);
            let g = gain.advance()?.clamp(0.0, 1.0);
            let input = soft_clip((osc + sub_osc * sub.advance()?) * g)?;
            let coefficient = fast_tan(cutoff.advance()?.clamp(0.0, 0.25))?;
            let resonance = q.advance()?.max(0.0);
            if !self.first.set_g_q(coefficient, 0.5 + resonance)
                || !self.second.set_g_q(coefficient, 0.5 + 0.025 * resonance)
            {
                return None;
            }
            let filtered = self.first.tick(input)?;
            let lp = soft_clip(filtered.low * g)?;
            let lp2 = soft_clip(self.second.tick(lp)?.low)?;
            *main = lp + stage.advance()?.clamp(0.0, 1.0) * (lp2 - lp);
            *high = soft_clip(filtered.high * g)?;
        }
        self.controls = [
            sub.value(),
            cutoff.value(),
            stage.value(),
            q.value(),
            gain.value(),
        ];
        self.osc_controls = [freq.value(), width.value(), shape.value()];
        Some(())
    }
}
