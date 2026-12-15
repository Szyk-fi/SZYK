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
//! Pinned noise_engine.cc and noise/clocked_noise.h (f4cfa7697095a28d292bff758beb51deb49b5a86).
use super::{
    fm::{note_frequency, valid},
    virtual_analog::Parameters,
};
use crate::stmlib::{
    blep,
    filter::{accurate_tan, Svf},
    units::semitones_to_ratio,
    util::positive_sqrt,
    Interpolator, Random,
};

#[derive(Clone, Copy, Debug)]
pub struct ClockedNoise {
    phase: f32,
    sample: f32,
    next: f32,
    frequency: f32,
    random: Random,
}

impl ClockedNoise {
    pub fn new(seed: u32) -> Self {
        Self {
            phase: 0.0,
            sample: 0.0,
            next: 0.0,
            frequency: 0.001,
            random: Random::new(seed),
        }
    }

    pub fn render(&mut self, sync: bool, frequency: f32, out: &mut [f32]) -> Option<()> {
        if !frequency.is_finite() || out.is_empty() || out.len() > 128 {
            return None;
        }
        let mut f = Interpolator::new(
            self.frequency,
            frequency.clamp(0.0, 1.0),
            out.len() as u32,
        )?;
        if sync {
            self.phase = 1.0;
        }
        for output in out {
            let mut current = self.next;
            let mut next = 0.0;
            let frequency = f.advance()?.clamp(0.0, 1.0);
            let raw = self.random.unit() * 2.0 - 1.0;
            let amount = (4.0 * (frequency - 0.25)).clamp(0.0, 1.0);
            self.phase += frequency;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
                let t = if frequency > 0.0 {
                    (self.phase / frequency).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let (a, b) = blep(t)?;
                let delta = raw - self.sample;
                current += delta * a;
                next += delta * b;
                self.sample = raw;
            }
            self.next = next + self.sample;
            *output = current + amount * (raw - current);
        }
        self.frequency = f.value();
        Some(())
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Noise {
    rate: u32,
    clocks: [ClockedNoise; 2],
    filters: [Svf; 3],
    controls: [f32; 4],
}

impl Noise {
    pub fn new(rate: u32) -> Option<Self> {
        if !(8_000..=192_000).contains(&rate) {
            return None;
        }
        Some(Self {
            rate,
            clocks: [ClockedNoise::new(0x21), ClockedNoise::new(0x42)],
            filters: [Svf::new(0.01, 100.0)?; 3],
            controls: [0.0; 4],
        })
    }

    pub fn render(&mut self, p: Parameters, out: &mut [f32], aux: &mut [f32]) -> Option<()> {
        self.render_triggered(p, false, false, out, aux)
    }

    pub fn render_triggered(
        &mut self,
        p: Parameters,
        patched: bool,
        sync: bool,
        out: &mut [f32],
        aux: &mut [f32],
    ) -> Option<()> {
        if !valid(p) || out.len() != aux.len() || out.is_empty() || out.len() > 128 {
            return None;
        }
        let f0 = note_frequency(p.note, self.rate)?.clamp(0.0000001, 0.49);
        let f1 = note_frequency(p.note + p.harmonics * 48.0 - 24.0, self.rate)?.min(0.49);
        let lowest = if patched { -24.0 } else { 0.0 };
        let clock = note_frequency(p.timbre * (128.0 - lowest) + lowest, self.rate)?;
        let q = 0.5 * semitones_to_ratio(p.morph * 120.0)?;
        let mut temp = [0.0; 128];
        let temp = temp.get_mut(..out.len())?;
        self.clocks[0].render(sync, clock, aux)?;
        self.clocks[1].render(sync, clock * f1 / f0, temp)?;
        let n = out.len() as u32;
        let mut ar = Interpolator::new(self.controls[0], f0, n)?;
        let mut br = Interpolator::new(self.controls[1], f1, n)?;
        let mut qr = Interpolator::new(self.controls[2], q, n)?;
        let mut mr = Interpolator::new(self.controls[3], p.harmonics, n)?;
        for ((main, secondary), &noise) in out.iter_mut().zip(aux.iter_mut()).zip(temp.iter()) {
            let f = ar.advance()?.clamp(0.0000001, 0.49);
            let f1 = br.advance()?.clamp(0.0000001, 0.49);
            let q = qr.advance()?.clamp(0.01, 2048.0);
            let mode = mr.advance()?.clamp(0.0, 1.0);
            let gain = 1.0 / positive_sqrt((0.5 + q) * 40.0 * f)?;
            let g = accurate_tan(f)?;
            self.filters[0].set_g_q(g, q);
            self.filters[1].set_g_q(g, q);
            self.filters[2].set_g_q(accurate_tan(f1)?, q);
            let a = *secondary * gain;
            let b = noise * gain;
            let x = self.filters[0].tick(a)?;
            *main = (1.0 - 2.0 * mode).min(0.0) * x.high
                + (1.0 - 2.0 * (mode - 0.5).abs()) * x.band
                + (1.0 - 2.0 * mode).max(0.0) * x.low;
            *secondary = self.filters[1].tick(a)?.band + self.filters[2].tick(b)?.band;
        }
        self.controls = [ar.value(), br.value(), qr.value(), mr.value()];
        Some(())
    }
}
