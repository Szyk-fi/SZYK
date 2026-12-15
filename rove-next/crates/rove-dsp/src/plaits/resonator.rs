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
//! Pinned physical_modelling/resonator.h/.cc and resources.cc (f4cfa7697095a28d292bff758beb51deb49b5a86).
//! Six batches of four modes. The filter recurrence retains source grouping.

use crate::stmlib::{filter::fast_tan, units::semitones_to_ratio};

pub const MODE_COUNT: usize = 24;
const STIFFNESS: [u32; 65] = [
    0xbd80_0000,
    0xbd70_0000,
    0xbd60_0000,
    0xbd50_0000,
    0xbd40_0000,
    0xbd30_0000,
    0xbd20_0000,
    0xbd10_0000,
    0xbd00_0000,
    0xbce0_0000,
    0xbcc0_0000,
    0xbca0_0000,
    0xbc80_0000,
    0xbc40_0000,
    0xbc00_0000,
    0xbb80_0000,
    0x0000_0000,
    0x0000_0000,
    0x0000_0000,
    0x0000_0000,
    0x3a84_53f4,
    0x3b1e_5709,
    0x3b83_2555,
    0x3bbd_c2fc,
    0x3bff_dda4,
    0x3c25_3519,
    0x3c4f_3e6b,
    0x3c7e_a685,
    0x3c9a_0e83,
    0x3cb8_3402,
    0x3cda_336c,
    0x3d00_455c,
    0x3d15_e3f7,
    0x3d2e_45a1,
    0x3d49_c4ad,
    0x3d68_c6fa,
    0x3d85_dfb4,
    0x3d99_97c4,
    0x3daf_d4b9,
    0x3dc8_e8f8,
    0x3de5_316a,
    0x3e02_8b6b,
    0x3e14_87b4,
    0x3e28_d032,
    0x3e3f_b00a,
    0x3e59_7bfa,
    0x3e76_9394,
    0x3e8b_b150,
    0x3e9e_3155,
    0x3eb3_0e63,
    0x3eca_95c5,
    0x3ee5_1ea8,
    0x3f01_85ac,
    0x3f12_6559,
    0x3f25_6cdf,
    0x3f3a_e2bd,
    0x3f53_1676,
    0x3f6e_61b2,
    0x3f80_013c,
    0x3f80_b8c9,
    0x3f86_250a,
    0x3f97_8d01,
    0x3fba_824c,
    0x4000_0000,
    0x4000_0000,
];

pub fn stiffness(structure: f32) -> Option<f32> {
    if !(0.0..=1.0).contains(&structure) {
        return None;
    }
    let position = structure * 64.0;
    let i = position as usize;
    let a = f32::from_bits(*STIFFNESS.get(i)?);
    let b = f32::from_bits(*STIFFNESS.get((i + 1).min(64))?);
    Some(a + (b - a) * (position - i as f32))
}

fn soften(stiffness: f32) -> f32 {
    stiffness * if stiffness < 0.0 { 0.93 } else { 0.98 }
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct ModeFilter {
    s1: f32,
    s2: f32,
    g: f32,
    r_plus_g: f32,
    h: f32,
}

impl ModeFilter {
    pub(super) fn configure(&mut self, f: f32, q: f32) -> Option<()> {
        if !q.is_finite() || q <= 0.0 {
            return None;
        }
        let g = fast_tan(f)?;
        let r = 1.0 / q;
        self.g = g;
        self.r_plus_g = r + g;
        self.h = 1.0 / (1.0 + r * g + g * g);
        Some(())
    }

    pub(super) fn tick(&mut self, input: f32) -> Option<(f32, f32)> {
        let hp = (input - self.r_plus_g * self.s1 - self.s2) * self.h;
        let bp = self.g * hp + self.s1;
        let s1 = self.g * hp + bp;
        let lp = self.g * bp + self.s2;
        let s2 = self.g * bp + lp;
        if ![s1, s2, lp, bp].iter().all(|v| v.is_finite()) {
            return None;
        }
        self.s1 = s1;
        self.s2 = s2;
        Some((lp, bp))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ModeParameters {
    pub frequency: f32,
    pub q: f32,
    pub gain: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Resonator {
    filters: [ModeFilter; MODE_COUNT],
    amplitudes: [f32; MODE_COUNT],
}

impl Default for Resonator {
    fn default() -> Self {
        // Original approximate cosine oscillator initialized at position .015.
        let f = 0.25 - 0.015;
        let coefficient = 16.0 * f * (1.0 - 2.0 * f);
        let mut y0 = 0.5;
        let mut y1 = coefficient * 0.25;
        let amplitudes = core::array::from_fn(|_| {
            let temp = y0;
            y0 = coefficient * y0 - y1;
            y1 = temp;
            (temp + 0.5) * 0.25
        });
        Self {
            filters: [ModeFilter::default(); MODE_COUNT],
            amplitudes,
        }
    }
}

impl Resonator {
    pub fn modes(
        &self,
        f0: f32,
        structure: f32,
        brightness: f32,
        damping: f32,
    ) -> Option<[ModeParameters; MODE_COUNT]> {
        if !(0.0..=0.499).contains(&f0)
            || !(0.0..=1.0).contains(&brightness)
            || !(0.0..=1.0).contains(&damping)
        {
            return None;
        }
        let mut stiffness = stiffness(structure)?;
        let compensation = 1.0 / (1.0 + stiffness + soften(stiffness));
        let f0 = f0 * compensation;
        let mut harmonic = f0;
        let mut stretch = 1.0;
        let qs = semitones_to_ratio(damping * 79.7)?;
        let mut q = 500.0 * qs * qs;
        let brightness = brightness * (1.0 - structure * 0.3) * (1.0 - damping * 0.3);
        let loss = brightness * (2.0 - brightness) * 0.85 + 0.15;
        Some(self.amplitudes.map(|amplitude| {
            let frequency = (harmonic * stretch).clamp(0.0, 0.499);
            let mode = ModeParameters {
                frequency,
                q: 1.0 + frequency * q,
                gain: amplitude * (1.0 - 2.0 * frequency),
            };
            stretch += stiffness;
            stiffness = soften(stiffness);
            harmonic += f0;
            q *= loss;
            mode
        }))
    }

    /// Add the resonated signal to an existing output plane.
    pub fn process(
        &mut self,
        f0: f32,
        structure: f32,
        brightness: f32,
        damping: f32,
        input: &[f32],
        output: &mut [f32],
    ) -> Option<()> {
        if input.len() != output.len()
            || input.is_empty()
            || input.len() > 128
            || !input.iter().chain(output.iter()).all(|v| v.is_finite())
        {
            return None;
        }
        let modes = self.modes(f0, structure, brightness, damping)?;
        for (filter, mode) in self.filters.iter_mut().zip(modes) {
            filter.configure(mode.frequency, mode.q)?;
        }
        for (&sample, out) in input.iter().zip(output.iter_mut()) {
            for (filters, modes) in self.filters.chunks_mut(4).zip(modes.chunks(4)) {
                let mut sum = 0.0;
                for (filter, mode) in filters.iter_mut().zip(modes) {
                    sum += filter.tick(sample)?.1 * mode.gain;
                }
                *out += sum;
            }
        }
        Some(())
    }
}
