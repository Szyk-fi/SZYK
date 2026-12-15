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
//! Pinned modal_engine.cc, modal_voice.cc and noise/dust.h (f4cfa7697095a28d292bff758beb51deb49b5a86).
use super::{
    fm::{note_frequency, valid},
    resonator::{ModeFilter, Resonator},
    virtual_analog::Parameters,
};
use crate::stmlib::{units::semitones_to_ratio, Random};

#[derive(Clone, Copy, Debug)]
pub struct Modal {
    rate: u32,
    structure: f32,
    excitation: ModeFilter,
    resonator: Resonator,
    random: Random,
}

impl Modal {
    pub fn new(rate: u32) -> Option<Self> {
        if !(8_000..=192_000).contains(&rate) {
            return None;
        }
        Some(Self {
            rate,
            structure: 0.0,
            excitation: ModeFilter::default(),
            resonator: Resonator::default(),
            random: Random::default(),
        })
    }

    /// Continuous dust excitation, as in the firmware's unpatched mode.
    pub fn render(&mut self, p: Parameters, out: &mut [f32], aux: &mut [f32]) -> Option<()> {
        self.render_triggered(p, true, false, 1.0, out, aux)
    }

    /// Explicit trigger replaces upstream gate flags. AUX is filtered excitation.
    pub fn render_triggered(
        &mut self,
        p: Parameters,
        sustain: bool,
        trigger: bool,
        accent: f32,
        out: &mut [f32],
        aux: &mut [f32],
    ) -> Option<()> {
        if !valid(p)
            || !(0.0..=1.0).contains(&accent)
            || out.len() != aux.len()
            || out.is_empty()
            || out.len() > 128
        {
            return None;
        }
        self.structure += 0.01 * (p.harmonics - self.structure);
        let f0 = note_frequency(p.note, self.rate)?.clamp(0.0000001, 0.499);
        let density = p.timbre * p.timbre;
        let brightness = p.timbre + 0.25 * accent * (1.0 - p.timbre);
        let damping = p.morph + 0.25 * accent * (1.0 - p.morph);
        let range = if sustain { 36.0 } else { 60.0 };
        let f = f0 * if sustain { 4.0 } else { 2.0 };
        let cutoff = (f * semitones_to_ratio((brightness * (2.0 - brightness) - 0.5) * range)?)
            .clamp(0.0000001, 0.499);
        self.excitation
            .configure(cutoff, if sustain { 0.7 } else { 1.5 })?;
        out.fill(0.0);
        let dust_f = 0.00005 + 0.99995 * density * density;
        let amplitude = (0.12 + 0.08 * accent) * (1.0 - damping * 0.5);
        let strike = amplitude * semitones_to_ratio(cutoff * cutoff * 24.0)? / cutoff;
        for (i, sample) in aux.iter_mut().enumerate() {
            let excitation = if sustain {
                let u = self.random.unit();
                if u < dust_f {
                    u / dust_f * (4.0 - dust_f * 3.0) * accent
                } else {
                    0.0
                }
            } else if trigger && i == 0 {
                strike
            } else {
                0.0
            };
            *sample = self.excitation.tick(excitation)?.0;
        }
        self.resonator
            .process(f0, self.structure, brightness, damping, aux, out)
    }
}
