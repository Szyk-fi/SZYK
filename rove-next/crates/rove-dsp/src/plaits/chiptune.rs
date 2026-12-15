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
//! Pinned chiptune_engine.cc (f4cfa7697095a28d292bff758beb51deb49b5a86).
//! Explicit clock input replaces firmware trigger flags.
use super::{
    arpeggiator::{Arpeggiator, Mode},
    chip_oscillators::{NesTriangle, SuperSquare},
    chord_bank::{inversion, ChordBank, CHORDS},
    fm::{note_frequency, valid},
    virtual_analog::Parameters,
};
use crate::stmlib::{units::semitones_to_ratio, Quantizer};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Trigger {
    #[default]
    Unpatched,
    Hold,
    Rising,
}

#[derive(Clone, Copy, Debug)]
pub struct Chiptune {
    rate: u32,
    bank: ChordBank,
    voices: [SuperSquare; 5],
    bass: NesTriangle,
    arp: Arpeggiator,
    pattern: Quantizer,
    ratio: f32,
    octave: usize,
    envelope_shape: Option<f32>,
    envelope: f32,
    aux_envelope: f32,
}

impl Chiptune {
    pub fn new(rate: u32) -> Option<Self> {
        if !(8_000..=192_000).contains(&rate) {
            return None;
        }
        Some(Self {
            rate,
            bank: ChordBank::new()?,
            voices: [SuperSquare::default(); 5],
            bass: NesTriangle::default(),
            arp: Arpeggiator::default(),
            pattern: Quantizer::new(12, 0.075, false)?,
            ratio: 1.0,
            octave: 0,
            envelope_shape: None,
            envelope: 0.0,
            aux_envelope: 0.0,
        })
    }

    pub fn set_envelope(&mut self, shape: Option<f32>) -> bool {
        if shape.is_some_and(|s| !(-1.0..=1.0).contains(&s)) {
            return false;
        }
        self.envelope_shape = shape;
        true
    }

    pub fn render(&mut self, p: Parameters, out: &mut [f32], aux: &mut [f32]) -> Option<()> {
        self.render_triggered(p, Trigger::Unpatched, out, aux)
    }

    pub fn render_triggered(
        &mut self,
        p: Parameters,
        trigger: Trigger,
        out: &mut [f32],
        aux: &mut [f32],
    ) -> Option<()> {
        if !valid(p) || out.len() != aux.len() || out.is_empty() || out.len() > 128 {
            return None;
        }
        let f0 = note_frequency(p.note, self.rate)?;
        let shape = p.morph * 0.995;
        let mut transposition = 1.0;
        if trigger == Trigger::Unpatched {
            let v = inversion(self.bank.select(p.harmonics)?, p.timbre)?;
            out.fill(0.0);
            for (i, voice) in self.voices.iter_mut().enumerate() {
                voice.render(f0 * *v.ratios.get(i)?, shape, aux)?;
                let amplitude = *v.amplitudes.get(i)? * if i & 1 == 0 { 1.0 } else { -1.0 };
                for (main, &sample) in out.iter_mut().zip(aux.iter()) {
                    *main += sample * amplitude;
                }
            }
        } else {
            if trigger == Trigger::Rising {
                let chord = CHORDS.get(self.bank.select(p.harmonics)?)?;
                let mut ratios = [1.0; 4];
                let mut count = 0;
                for (ratio, &note) in ratios.iter_mut().zip(chord) {
                    *ratio = semitones_to_ratio(note)?;
                    while *ratio > 2.0 {
                        *ratio *= 0.5;
                    }
                    if ![0.01, 7.01, 11.99, 12.0].contains(&note) {
                        count += 1;
                    }
                }
                // Fixed insertion sort: no allocation on the audio thread.
                for i in 1..4 {
                    let mut j = i;
                    while j > 0 && ratios.get(j)? < ratios.get(j - 1)? {
                        ratios.swap(j, j - 1);
                        j -= 1;
                    }
                }
                let pattern = self.pattern.process(0, p.timbre)? as usize;
                let mode = *[Mode::Up, Mode::Down, Mode::UpDown, Mode::Random].get(pattern / 3)?;
                let (note, octave) = self.arp.clock(count, 1 << (pattern % 3), mode)?;
                self.ratio = *ratios.get(note)?;
                self.octave = octave;
                self.envelope = 1.0;
            }
            transposition = (1_u32 << self.octave) as f32;
            self.voices[0].render(f0 * self.ratio * transposition, shape, out)?;
        }
        self.bass.render(f0 * 0.5 * transposition, aux)?;
        if let Some(shape) = self.envelope_shape {
            let magnitude = shape.abs();
            let decay =
                1.0 - 2.0 / self.rate as f32 * semitones_to_ratio(60.0 * magnitude)? * magnitude;
            let amount = (shape * 20.0).clamp(0.0, 1.0);
            for (main, secondary) in out.iter_mut().zip(aux.iter_mut()) {
                self.aux_envelope += 0.01 * (amount - self.aux_envelope);
                self.envelope *= decay;
                *main *= self.envelope;
                *secondary *= 1.0 + self.aux_envelope * (self.envelope - 1.0);
            }
        }
        Some(())
    }
}
