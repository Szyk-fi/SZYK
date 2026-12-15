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
//! Pinned grain_engine.cc (f4cfa7697095a28d292bff758beb51deb49b5a86).
//! Two windowed-sine Grainlets on MAIN, Z oscillator on AUX.

use super::{
    fm::{note_frequency, valid},
    grain_oscillators::{Controls, Grainlet, ZOscillator},
    virtual_analog::Parameters,
};
use crate::stmlib::{
    filter::{dirty_tan, OnePole},
    units::semitones_to_ratio,
};

#[derive(Clone, Copy, Debug)]
pub struct Grain {
    rate: u32,
    first: Grainlet,
    second: Grainlet,
    z: ZOscillator,
    controls: [[f32; 4]; 3],
    main_filter: OnePole,
    aux_filter: OnePole,
}

impl Grain {
    pub fn new(rate: u32) -> Option<Self> {
        if !(8_000..=192_000).contains(&rate) {
            return None;
        }
        Some(Self {
            rate,
            first: Grainlet::default(),
            second: Grainlet::default(),
            z: ZOscillator::default(),
            controls: [[0.0; 4]; 3],
            main_filter: OnePole::new(0.0)?,
            aux_filter: OnePole::new(0.0)?,
        })
    }

    pub fn render(&mut self, p: Parameters, out: &mut [f32], aux: &mut [f32]) -> Option<()> {
        if !valid(p) || out.len() != aux.len() || out.is_empty() || out.len() > 128 {
            return None;
        }
        let f0 = note_frequency(p.note, self.rate)?;
        let f1 = note_frequency(24.0 + 84.0 * p.timbre, self.rate)?;
        let ratio = semitones_to_ratio(-24.0 + 48.0 * p.harmonics)?;
        let bleed = (1.0 - 2.0 * p.harmonics).max(0.0);
        let bleed = bleed * (2.0 - bleed);
        let shape = 0.33 + (p.morph - 0.33) * (1.0 - f0 * 24.0).max(0.0);
        let cutoff = note_frequency(p.note + 96.0 * p.timbre, self.rate)?;
        let n = out.len() as u32;
        let mut a = Controls::new(self.controls[0], [f0, f1, shape, bleed], n)?;
        let mut b = Controls::new(self.controls[1], [f0, f1 * ratio, shape, bleed], n)?;
        let mut z = Controls::new(self.controls[2], [f0, cutoff, p.morph, p.harmonics], n)?;
        // Keep the dirty approximation within its supported frequency range.
        let g = dirty_tan((0.3 * f0).min(0.16))?;
        self.main_filter.set_g(g);
        self.aux_filter.set_g(g);
        for (main, secondary) in out.iter_mut().zip(aux.iter_mut()) {
            let mixed = self.first.tick(&mut a)? + self.second.tick(&mut b)?;
            *main = self.main_filter.tick(mixed)?.1;
            *secondary = self.aux_filter.tick(self.z.tick(&mut z)?)?.1;
        }
        self.controls = [a.values(), b.values(), z.values()];
        Some(())
    }
}
