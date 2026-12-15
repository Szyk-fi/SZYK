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
//! Pinned Plaits additive_engine.cc and harmonic_oscillator.h (f4cfa7697095a28d292bff758beb51deb49b5a86).
//! Main: 24 integer partials. Auxiliary: eight organ harmonics in 12 slots.
//! Amplitude normalization intentionally runs once per render block, as upstream.

use super::{
    fm::{note_frequency, valid},
    sine::{sine, sine_no_wrap},
    virtual_analog::Parameters,
};
use crate::stmlib::Interpolator;

const INTEGER: [usize; 24] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
];
const ORGAN: [usize; 8] = [0, 1, 2, 3, 5, 7, 9, 11];

#[derive(Clone, Copy, Debug, Default)]
struct HarmonicBank {
    phase: f32,
    frequency: f32,
    amplitudes: [f32; 12],
}

impl HarmonicBank {
    fn render(
        &mut self,
        first: u32,
        frequency: f32,
        target: &[f32],
        out: &mut [f32],
    ) -> Option<()> {
        if target.len() != 12 {
            return None;
        }
        let n = out.len() as u32;
        let mut frequency_ramp = Interpolator::new(self.frequency, frequency, n)?;
        let mut ramps = [Interpolator::new(0.0, 0.0, n)?; 12];
        for (i, ((ramp, start), end)) in ramps
            .iter_mut()
            .zip(self.amplitudes)
            .zip(target)
            .enumerate()
        {
            let f = (frequency * (first + i as u32) as f32).min(0.5);
            *ramp = Interpolator::new(start, end * (1.0 - f * 2.0), n)?;
        }
        for output in out {
            self.phase += frequency_ramp.advance()?.clamp(0.0, 0.5);
            if self.phase >= 1.0 {
                self.phase -= 1.0;
            }
            let two_x = 2.0 * sine_no_wrap(self.phase)?;
            let (mut previous, mut current) = if first == 1 {
                (1.0, two_x * 0.5)
            } else {
                (
                    sine(self.phase * (first - 1) as f32 + 0.25)?,
                    sine(self.phase * first as f32)?,
                )
            };
            let mut sum = 0.0;
            for ramp in &mut ramps {
                sum += ramp.advance()? * current;
                let next = two_x * current - previous;
                previous = current;
                current = next;
            }
            if first == 1 {
                *output = sum;
            } else {
                *output += sum;
            }
        }
        self.frequency = frequency_ramp.value();
        self.amplitudes = ramps.map(|r| r.value());
        Some(())
    }
}

fn update(
    centroid: f32,
    slope: f32,
    bumps: f32,
    amplitudes: &mut [f32],
    indices: &[usize],
) -> Option<()> {
    let n = indices.len() as f32 - 1.0;
    let margin = (1.0 / slope - 1.0) / (1.0 + bumps);
    let center = centroid * (n + margin) - 0.5 * margin;
    let mut sum = 0.001;
    for (i, &j) in indices.iter().enumerate() {
        let order = (i as f32 - center).abs() * slope;
        let mut gain = 1.0 - order;
        gain += gain.abs();
        gain *= gain;
        gain *= 1.0 + sine(0.25 + order * bumps)?;
        gain *= gain;
        gain *= gain;
        let value = amplitudes.get_mut(j)?;
        *value += 0.001 * (gain - *value);
        sum += *value;
    }
    let norm = 1.0 / sum;
    for &j in indices {
        *amplitudes.get_mut(j)? *= norm;
    }
    Some(())
}

#[derive(Clone, Copy, Debug)]
pub struct Additive {
    rate: u32,
    amplitudes: [f32; 36],
    banks: [HarmonicBank; 3],
}

impl Additive {
    pub fn new(rate: u32) -> Option<Self> {
        if !(8_000..=192_000).contains(&rate) {
            return None;
        }
        Some(Self {
            rate,
            amplitudes: [0.0; 36],
            banks: [HarmonicBank::default(); 3],
        })
    }

    pub fn render(&mut self, p: Parameters, out: &mut [f32], aux: &mut [f32]) -> Option<()> {
        if !valid(p) || out.len() != aux.len() || out.is_empty() || out.len() > 128 {
            return None;
        }
        let frequency = note_frequency(p.note, self.rate)?.min(0.5);
        let raw = (1.0 - 0.6 * p.harmonics) * p.morph;
        let slope = 0.01 + 1.99 * raw * raw * raw;
        let bumps = 16.0 * p.harmonics * p.harmonics;
        let (integer, organ) = self.amplitudes.split_at_mut(24);
        update(p.timbre, slope, bumps, integer, &INTEGER)?;
        update(p.timbre, slope, bumps, organ, &ORGAN)?;
        let (low, high) = integer.split_at(12);
        let [a, b, c] = &mut self.banks;
        a.render(1, frequency, low, out)?;
        b.render(13, frequency, high, out)?;
        c.render(1, frequency, organ, aux)?;
        Some(())
    }
}
