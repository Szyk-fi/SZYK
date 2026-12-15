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
//! Pinned naive_speech_synth.cc and sam_speech_synth.cc.
use super::tables::{AMPLITUDE, NAIVE, SAM};
use crate::{
    plaits::{
        oscillator::{Oscillator, Shape},
        sine::sine_raw,
    },
    stmlib::{
        blep,
        filter::{dirty_tan_extended, Svf},
        units::semitones_to_ratio,
        Interpolator,
    },
};

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Naive {
    pulse: Oscillator,
    coloration: Svf,
    filters: [Svf; 5],
    click: usize,
    rate: u32,
}

impl Naive {
    pub(super) fn new(rate: u32) -> Option<Self> {
        Some(Self {
            pulse: Oscillator::new(Shape::ImpulseTrain),
            coloration: Svf::new(dirty_tan_extended(800.0 / rate as f32)?, 0.5)?,
            filters: [Svf::new(0.0, 20.0)?; 5],
            click: 0,
            rate,
        })
    }

    pub(super) fn render(
        &mut self,
        trigger: bool,
        frequency: f32,
        phoneme: f32,
        register: f32,
        out: &mut [f32],
        aux: &mut [f32],
    ) -> Option<()> {
        if trigger {
            self.click = (self.rate / 20) as usize;
        }
        self.click = self.click.saturating_sub(out.len());
        let f = frequency * if self.click > 0 { 0.5 } else { 1.0 };
        for sample in aux.iter_mut() {
            *sample = 4.0 * self.coloration.tick(self.pulse.tick(f, 0.5, None)?)?.band;
        }
        out.fill(0.0);
        let p = phoneme * 3.999;
        let r = register * 3.999;
        let (pi, ri) = (p as usize, r as usize);
        let (pf, rf) = (p - pi as f32, r - ri as f32);
        let a = NAIVE.get(pi * 5 + ri)?;
        let b = NAIVE.get(pi * 5 + ri + 1)?;
        let c = NAIVE.get((pi + 1) * 5 + ri)?;
        let d = NAIVE.get((pi + 1) * 5 + ri + 1)?;
        for (i, ((((filter, a), b), c), d)) in self
            .filters
            .iter_mut()
            .zip(a)
            .zip(b)
            .zip(c)
            .zip(d)
            .enumerate()
        {
            let blend = |j| {
                Some(mix(
                    mix(f32::from(*a.get(j)?), f32::from(*b.get(j)?), rf),
                    mix(f32::from(*c.get(j)?), f32::from(*d.get(j)?), rf),
                    pf,
                ))
            };
            let pitch: f32 = blend(0)?;
            let gain = blend(1)? / 256.0;
            let f = (55.0 / self.rate as f32) * semitones_to_ratio(pitch.min(160.0) - 33.0)?;
            let f = f * if self.click > 0 && i == 0 { 0.5 } else { 1.0 };
            if !filter.set_g_q(dirty_tan_extended(f.min(0.49))?, 20.0) {
                return None;
            }
            for (output, &input) in out.iter_mut().zip(aux.iter()) {
                *output += filter.tick(input)?.band * gain;
            }
        }
        Some(())
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Sam {
    rate: u32,
    phase: f32,
    frequency: f32,
    next: f32,
    low: f32,
    phases: [u32; 3],
    consonant_samples: usize,
    consonant: usize,
}

impl Sam {
    pub(super) fn new(rate: u32) -> Self {
        Self {
            rate,
            phase: 0.0,
            frequency: 0.0,
            next: 0.0,
            low: 0.0,
            phases: [0; 3],
            consonant_samples: 0,
            consonant: 0,
        }
    }

    pub(super) fn render(
        &mut self,
        trigger: bool,
        frequency: f32,
        vowel: f32,
        shift: f32,
        out: &mut [f32],
        aux: &mut [f32],
    ) -> Option<()> {
        let frequency = frequency.min(0.0625);
        if trigger {
            self.consonant_samples = (self.rate / 20) as usize;
            self.consonant = ((vowel + 3.0 * frequency + 7.0 * shift) * 8.0) as usize % 8;
        }
        self.consonant_samples = self.consonant_samples.saturating_sub(out.len());
        let p = if self.consonant_samples > 0 {
            (self.consonant + 9) as f32
        } else {
            vowel * 7.9999
        };
        let i = p as usize;
        let fraction = p - i as f32;
        let a = SAM.get(i)?;
        let b = SAM.get(i + 1)?;
        let mut increments = [0; 3];
        let mut gains = [0.0; 3];
        for (((inc, gain), &[fa, aa]), &[fb, ab]) in
            increments.iter_mut().zip(&mut gains).zip(a).zip(b)
        {
            let f = mix(f32::from(fa), f32::from(fb), fraction) * 8.0 * (1.0 + shift * 2.5)
                / self.rate as f32;
            *inc = (f.min(0.499) * 4_294_967_296.0) as u32;
            *gain = mix(
                f32::from_bits(*AMPLITUDE.get(usize::from(aa))?),
                f32::from_bits(*AMPLITUDE.get(usize::from(ab))?),
                fraction,
            );
        }
        let mut ramp = Interpolator::new(self.frequency, frequency, out.len() as u32)?;
        for (output, excitation) in out.iter_mut().zip(aux.iter_mut()) {
            let f = ramp.advance()?.clamp(0.0, 0.0625);
            let mut current = self.next;
            let mut next = 0.0;
            self.phase += f;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
                let t = (self.phase / f).clamp(0.0, 1.0);
                for (phase, inc) in self.phases.iter_mut().zip(increments) {
                    *phase = (t * inc as f32) as u32;
                }
                let (a, b) = blep(t)?;
                current -= a;
                next -= b;
            } else {
                for (phase, inc) in self.phases.iter_mut().zip(increments) {
                    *phase = phase.wrapping_add(inc);
                }
            }
            self.next = next + self.phase;
            let d = current - 0.5 - self.low;
            self.low += (16.0 * f).min(1.0) * d;
            *excitation = d;
            *output = self
                .phases
                .iter()
                .zip(gains)
                .map(|(&phase, gain)| sine_raw(phase) * gain)
                .sum::<f32>()
                * (1.0 - self.phase);
        }
        self.frequency = ramp.value();
        Some(())
    }
}
