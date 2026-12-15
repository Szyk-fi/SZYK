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
//! Phoneme-only subset of the pinned speech_engine.cc (f4cfa7697095a28d292bff758beb51deb49b5a86).
//! Original TI ROM word data is deliberately not redistributed.
pub mod decoder;
mod formants;
pub mod lpc;
mod tables;
pub mod word;

use super::{
    fm::{note_frequency, valid},
    virtual_analog::Parameters,
};
use formants::{Naive, Sam};
use lpc::Controller;

#[derive(Clone, Copy, Debug)]
pub struct Speech {
    rate: u32,
    naive: Naive,
    sam: Sam,
    lpc: Controller,
    word: Option<word::Player>,
}

impl Speech {
    pub fn new(rate: u32) -> Option<Self> {
        if !(8_000..=192_000).contains(&rate) {
            return None;
        }
        Some(Self {
            rate,
            naive: Naive::new(rate)?,
            sam: Sam::new(rate),
            lpc: Controller::default(),
            word: None,
        })
    }

    /// Install already-decoded speech data outside audio processing.
    pub fn set_word(&mut self, data: word::Word) -> Option<()> {
        self.word = Some(word::Player::new(self.rate, data)?);
        Some(())
    }

    /// One-shot completion is reported only when a word asset is installed.
    pub fn word_complete(&self) -> bool {
        self.word
            .as_ref()
            .is_some_and(|player| !player.is_playing())
    }

    /// Reset oscillator state but keep the prepared word asset.
    pub fn reset(&mut self, rate: u32) -> Option<()> {
        if rate != self.rate {
            return None;
        }
        self.naive = Naive::new(rate)?;
        self.sam = Sam::new(rate);
        self.lpc = Controller::default();
        if let Some(player) = &mut self.word {
            player.stop();
        }
        Some(())
    }

    pub fn render_triggered(
        &mut self,
        p: Parameters,
        trigger: bool,
        out: &mut [f32],
        aux: &mut [f32],
    ) -> Option<()> {
        if !valid(p) || out.len() != aux.len() || out.is_empty() || out.len() > 128 {
            return None;
        }
        if let Some(player) = &mut self.word {
            if trigger {
                player.trigger();
            }
            return player.render(
                word::Controls {
                    pitch: (p.note - 43.349_957).clamp(-48.0, 48.0),
                    formant: (p.timbre - 0.5) * 36.0,
                    speed: 0.25 + 3.75 * p.morph,
                    prosody: p.harmonics,
                },
                out,
                aux,
            );
        }
        let f = note_frequency(p.note, self.rate)?;
        let group = p.harmonics * 2.0;
        let blend = if group <= 1.0 {
            self.naive.render(trigger, f, p.morph, p.timbre, out, aux)?;
            group
        } else {
            self.lpc
                .render(self.rate, trigger, f, p.morph, p.timbre, (out, aux))?;
            2.0 - group
        };
        let mut temp = [0.0; 128];
        let mut excitation = [0.0; 128];
        let temp = temp.get_mut(..out.len())?;
        let excitation = excitation.get_mut(..out.len())?;
        self.sam
            .render(trigger, f, p.morph, p.timbre, temp, excitation)?;
        let blend = blend * blend * (3.0 - 2.0 * blend);
        let blend = blend * blend * (3.0 - 2.0 * blend);
        for ((main, aux), (&sample, &e)) in out
            .iter_mut()
            .zip(aux.iter_mut())
            .zip(temp.iter().zip(excitation.iter()))
        {
            *main += (sample - *main) * blend;
            *aux += (e - *aux) * blend;
        }
        Some(())
    }
}
