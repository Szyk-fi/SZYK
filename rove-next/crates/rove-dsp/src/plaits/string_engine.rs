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
//! Pinned string_engine.cc and string_voice.cc (f4cfa7697095a28d292bff758beb51deb49b5a86).
use super::{
    fm::{note_frequency, valid},
    physical_string::PhysicalString,
    virtual_analog::Parameters,
};
use crate::stmlib::{
    delay_line::DelayLine,
    filter::{dirty_tan_extended, Svf},
    units::semitones_to_ratio,
    Random,
};

#[derive(Clone, Debug)]
struct Voice {
    excitation: Svf,
    string: PhysicalString,
    remaining_noise: usize,
    random: Random,
}

impl Voice {
    fn new(rate: u32, seed: u32) -> Option<Self> {
        Some(Self {
            excitation: Svf::new(dirty_tan_extended(0.01)?, 100.0)?,
            string: PhysicalString::new(rate, seed)?,
            remaining_noise: 0,
            random: Random::new(seed.wrapping_add(17)),
        })
    }

    fn render(
        &mut self,
        p: Parameters,
        f0: f32,
        gate: (bool, bool),
        accent: f32,
        out: &mut [f32],
        aux: &mut [f32],
    ) -> Option<()> {
        let (sustain, trigger) = gate;
        let brightness = p.timbre * p.timbre;
        let density = brightness * brightness;
        let brightness = brightness + 0.25 * accent * (1.0 - brightness);
        let damping = p.morph + 0.25 * accent * (1.0 - p.morph);
        if trigger || sustain {
            let cutoff =
                (4.0 * f0 * semitones_to_ratio((brightness * (2.0 - brightness) - 0.5) * 72.0)?)
                    .min(0.49);
            self.remaining_noise = (1.0 / f0) as usize;
            if !self
                .excitation
                .set_g_q(dirty_tan_extended(cutoff)?, if sustain { 1.0 } else { 0.5 })
            {
                return None;
            }
        }
        let dust_f = 0.00005 + 0.99995 * density * density;
        let mut excitation = [0.0; 128];
        let excitation = excitation.get_mut(..out.len())?;
        for (sample, secondary) in excitation.iter_mut().zip(aux.iter_mut()) {
            let raw = if sustain {
                let u = self.random.unit();
                if u < dust_f {
                    u / dust_f * (8.0 - dust_f * 6.0) * accent
                } else {
                    0.0
                }
            } else if self.remaining_noise > 0 {
                self.remaining_noise -= 1;
                self.random.unit() * 2.0 - 1.0
            } else {
                0.0
            };
            *sample = self.excitation.tick(raw)?.low;
            *secondary += *sample;
        }
        let nonlinearity = if p.harmonics < 0.24 {
            (p.harmonics - 0.24) * 4.166
        } else if p.harmonics > 0.26 {
            (p.harmonics - 0.26) * 1.35135
        } else {
            0.0
        };
        self.string.process(
            f0,
            nonlinearity.clamp(-1.0, 1.0),
            brightness,
            damping,
            excitation,
            out,
        )
    }
}

#[derive(Clone, Debug)]
pub struct StringEngine {
    rate: u32,
    voices: [Voice; 3],
    frequencies: [f32; 3],
    active: usize,
    pitch_history: DelayLine<16>,
}

impl StringEngine {
    pub fn new(rate: u32) -> Option<Self> {
        Some(Self {
            rate,
            voices: [
                Voice::new(rate, 0x21)?,
                Voice::new(rate, 0x42)?,
                Voice::new(rate, 0x63)?,
            ],
            frequencies: [0.01; 3],
            active: 2,
            pitch_history: DelayLine::default(),
        })
    }

    pub fn render(&mut self, p: Parameters, out: &mut [f32], aux: &mut [f32]) -> Option<()> {
        self.render_triggered(p, true, false, 1.0, out, aux)
    }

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
        if trigger {
            let previous = self.pitch_history.read(14)?;
            // Until the pitch history fills, retain the previous valid pitch.
            if previous > 0.0 {
                *self.frequencies.get_mut(self.active)? = previous;
            }
            self.active = (self.active + 1) % 3;
        }
        let f0 = note_frequency(p.note, self.rate)?.clamp(0.0000001, 0.25);
        *self.frequencies.get_mut(self.active)? = f0;
        self.pitch_history.write(f0)?;
        out.fill(0.0);
        aux.fill(0.0);
        for (i, (voice, f)) in self.voices.iter_mut().zip(self.frequencies).enumerate() {
            voice.render(
                p,
                f,
                (sustain && i == self.active, trigger && i == self.active),
                accent,
                out,
                aux,
            )?;
        }
        Some(())
    }
}
