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
//! Pinned string_machine_engine.cc (f4cfa7697095a28d292bff758beb51deb49b5a86).
use super::{
    chord_bank::{ChordBank, CHORDS},
    divide_down::DivideDown,
    ensemble::Ensemble,
    fm::{note_frequency, valid},
    virtual_analog::Parameters,
};
use crate::stmlib::units::semitones_to_ratio;

const REGISTRATIONS: [[f32; 7]; 11] = [
    [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    [0.5, 0.0, 0.5, 0.0, 0.0, 0.0, 0.0],
    [0.4, 0.0, 0.2, 0.0, 0.4, 0.0, 0.0],
    [0.3, 0.0, 0.0, 0.3, 0.0, 0.4, 0.0],
    [0.3, 0.0, 0.0, 0.0, 0.0, 0.7, 0.0],
    [0.2, 0.0, 0.0, 0.2, 0.0, 0.6, 0.0],
    [0.0, 0.2, 0.1, 0.0, 0.2, 0.5, 0.0],
    [0.0, 0.3, 0.0, 0.3, 0.0, 0.4, 0.0],
    [0.0, 0.4, 0.0, 0.3, 0.0, 0.3, 0.0],
    [0.0, 0.5, 0.0, 0.5, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0],
];

/// stmlib NaiveSvf dirty approximation, Q=1 as used by the source engine.
#[derive(Clone, Copy, Debug, Default)]
struct Filter {
    low: f32,
    band: f32,
}

impl Filter {
    fn tick(&mut self, input: f32, frequency: f32) -> f32 {
        let f = 2.0 * core::f32::consts::PI * frequency.clamp(0.0, 0.158);
        let notch = input - self.band;
        self.low += f * self.band;
        self.band += f * (notch - self.low);
        self.low
    }
}

#[derive(Clone, Debug)]
pub struct StringMachine {
    rate: u32,
    bank: ChordBank,
    divide: [DivideDown; 4],
    filters: [Filter; 2],
    ensemble: Ensemble,
    morph: f32,
    timbre: f32,
}

impl StringMachine {
    pub fn new(rate: u32) -> Option<Self> {
        Some(Self {
            rate,
            bank: ChordBank::new()?,
            divide: [DivideDown::default(); 4],
            filters: [Filter::default(); 2],
            ensemble: Ensemble::new(rate)?,
            morph: 0.0,
            timbre: 0.0,
        })
    }

    pub fn render(&mut self, p: Parameters, out: &mut [f32], aux: &mut [f32]) -> Option<()> {
        if !valid(p) || out.len() != aux.len() || out.is_empty() || out.len() > 128 {
            return None;
        }
        self.morph += 0.1 * (p.morph - self.morph);
        self.timbre += 0.1 * (p.timbre - self.timbre);
        let chord = CHORDS.get(self.bank.select(p.harmonics)?)?;
        let pos = self.morph.clamp(0.0, 1.0) * 9.999;
        let i = pos as usize;
        let mut registration = [0.0; 7];
        for ((value, &a), &b) in registration
            .iter_mut()
            .zip(REGISTRATIONS.get(i)?)
            .zip(REGISTRATIONS.get(i + 1)?)
        {
            *value = a + (b - a) * (pos - i as f32);
        }
        let f0 = note_frequency(p.note, self.rate)? * 0.998;
        out.fill(0.0);
        aux.fill(0.0);
        for (i, &note) in chord.iter().enumerate() {
            let f = f0 * semitones_to_ratio(note)?;
            let gain = 0.25 * (4.0 - f * 32.0).clamp(0.0, 1.0);
            let dest = if i & 1 == 0 { &mut *out } else { &mut *aux };
            self.divide
                .get_mut(i)?
                .render(f, registration, gain, dest)?;
        }
        let cutoff = 2.2 * f0 * semitones_to_ratio(120.0 * p.timbre)?;
        let amount = (p.timbre - 0.5).abs() * 2.0;
        let depth = 0.35 + 0.65 * p.timbre;
        for (left, right) in out.iter_mut().zip(aux.iter_mut()) {
            let l = self.filters[0].tick(*left, cutoff);
            let r = self.filters[1].tick(*right, cutoff * 1.5);
            (*left, *right) =
                self.ensemble
                    .tick(0.66 * l + 0.33 * r, 0.66 * r + 0.33 * l, amount, depth)?;
        }
        Some(())
    }
}
