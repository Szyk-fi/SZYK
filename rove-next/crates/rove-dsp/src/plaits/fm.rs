// Copyright 2016, 2021 Emilie Gillet.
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
//! Pinned Plaits fm_engine.cc and 4x_downsampler.h (f4cfa7697095a28d292bff758beb51deb49b5a86).
//! Two-operator feedback FM with octave-down auxiliary and original FIR.
//! Actual sample rate replaces the firmware's clock correction.

use super::{fm_tables::FIR, sine::sine_pm, virtual_analog::Parameters};
use crate::stmlib::{units::semitones_to_ratio, Interpolator};

pub use super::fm_tables::ratio_semitones;

pub(super) fn note_frequency(note: f32, rate: u32) -> Option<f32> {
    let pitch = (note - 9.0).clamp(-128.0, 127.0);
    Some((440.0 / 8.0) / rate as f32 * 0.25 * semitones_to_ratio(pitch)?)
}

pub(super) fn valid(p: Parameters) -> bool {
    (-119.0..=120.0).contains(&p.note)
        && (0.0..=1.0).contains(&p.harmonics)
        && (0.0..=1.0).contains(&p.timbre)
        && (0.0..=1.0).contains(&p.morph)
}

#[derive(Clone, Copy, Debug, Default)]
struct Downsampler {
    head: f32,
}

impl Downsampler {
    fn tick(&mut self, samples: [f32; 4]) -> f32 {
        let mut head = self.head;
        let mut tail = 0.0;
        for ((sample, forward), reverse) in samples.into_iter().zip(FIR).zip(FIR.into_iter().rev())
        {
            head += sample * f32::from_bits(reverse);
            tail += sample * f32::from_bits(forward);
        }
        self.head = tail;
        head
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Fm {
    rate: u32,
    carrier: u32,
    modulator: u32,
    sub: u32,
    previous: f32,
    controls: [f32; 4],
    main_fir: Downsampler,
    aux_fir: Downsampler,
}

impl Fm {
    pub fn new(rate: u32) -> Option<Self> {
        if !(8_000..=192_000).contains(&rate) {
            return None;
        }
        let a0 = (440.0 / 8.0) / rate as f32;
        Some(Self {
            rate,
            carrier: 0,
            modulator: 0,
            sub: 0,
            previous: 0.0,
            controls: [a0, a0, 0.0, 0.0],
            main_fir: Downsampler::default(),
            aux_fir: Downsampler::default(),
        })
    }

    pub fn render(&mut self, p: Parameters, out: &mut [f32], aux: &mut [f32]) -> Option<()> {
        if !valid(p) || out.len() != aux.len() || out.is_empty() || out.len() > 128 {
            return None;
        }
        let note = p.note - 24.0;
        let mod_note = note + ratio_semitones(p.harmonics)?;
        let carrier = note_frequency(note, self.rate)?;
        let modulator = note_frequency(mod_note, self.rate)?.min(0.5);
        let tame = (1.0 - (mod_note - 72.0) * 0.025).clamp(0.0, 1.0);
        let tame = tame * tame;
        let amount = 2.0 * p.timbre * p.timbre * tame;
        let feedback = 2.0 * p.morph - 1.0;
        let [c, m, a, f] = self.controls;
        let n = out.len() as u32;
        let mut cr = Interpolator::new(c, carrier, n)?;
        let mut mr = Interpolator::new(m, modulator, n)?;
        let mut ar = Interpolator::new(a, amount, n)?;
        let mut fr = Interpolator::new(f, feedback, n)?;
        for (main, secondary) in out.iter_mut().zip(aux.iter_mut()) {
            let c = cr.advance()?;
            let m = mr.advance()?;
            let a = ar.advance()?.clamp(0.0, 2.0);
            let f = fr.advance()?.clamp(-1.0, 1.0);
            let (x, y) = self.tick(c, m, a, f)?;
            *main = x;
            *secondary = y;
        }
        self.controls = [cr.value(), mr.value(), ar.value(), fr.value()];
        Some(())
    }

    fn tick(
        &mut self,
        carrier: f32,
        modulator: f32,
        amount: f32,
        feedback: f32,
    ) -> Option<(f32, f32)> {
        let phase_feedback = if feedback < 0.0 {
            0.5 * feedback * feedback
        } else {
            0.0
        };
        let modulator_fb = if feedback > 0.0 {
            0.25 * feedback * feedback
        } else {
            0.0
        };
        let carrier_increment = (4_294_967_296.0 * carrier) as u32;
        let mut main = [0.0; 4];
        let mut aux = [0.0; 4];
        for (x, y) in main.iter_mut().zip(aux.iter_mut()) {
            let increment =
                (4_294_967_296.0 * modulator * (1.0 + self.previous * phase_feedback)) as u32;
            self.modulator = self.modulator.wrapping_add(increment);
            self.carrier = self.carrier.wrapping_add(carrier_increment);
            self.sub = self.sub.wrapping_add(carrier_increment >> 1);
            let modulation = sine_pm(self.modulator, modulator_fb * self.previous)?;
            *x = sine_pm(self.carrier, amount * modulation)?;
            *y = sine_pm(self.sub, amount * *x * 0.25)?;
            self.previous += 0.05 * (*x - self.previous);
        }
        Some((self.main_fir.tick(main), self.aux_fir.tick(aux)))
    }
}
