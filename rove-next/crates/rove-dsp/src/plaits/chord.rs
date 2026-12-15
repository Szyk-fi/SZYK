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
//! Pinned chord_engine.cc and wavetable_oscillator.h (f4cfa7697095a28d292bff758beb51deb49b5a86).
use super::{
    chord_bank::{inversion, ChordBank},
    divide_down::DivideDown,
    fm::{note_frequency, valid},
    virtual_analog::Parameters,
    wave_data::wave,
    wavetable::Differentiator,
};
use crate::stmlib::Interpolator;

const FADE: [f32; 5] = [0.55, 0.47, 0.49, 0.51, 0.53];
const WAVES: [usize; 15] = [
    177, 182, 180, 48, 49, 50, 55, 167, 166, 165, 164, 163, 162, 161, 160,
];
const REGISTRATIONS: [[f32; 7]; 8] = [
    [0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    [0.5, 0.0, 0.5, 0.0, 0.0, 0.0, 0.0],
    [0.33, 0.0, 0.33, 0.0, 0.33, 0.0, 0.0],
    [0.33, 0.0, 0.0, 0.33, 0.0, 0.33, 0.0],
    [0.5, 0.0, 0.0, 0.0, 0.0, 0.5, 0.0],
    [0.0, 0.5, 0.0, 0.0, 0.0, 0.5, 0.0],
    [0.0, 0.1, 0.1, 0.0, 0.2, 0.6, 0.0],
];

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn registration(value: f32) -> Option<[f32; 7]> {
    let v = value.clamp(0.0, 1.0) * 6.999;
    let i = v as usize;
    let mut result = [0.0; 7];
    for ((value, &a), &b) in result
        .iter_mut()
        .zip(REGISTRATIONS.get(i)?)
        .zip(REGISTRATIONS.get(i + 1)?)
    {
        *value = mix(a, b, v - i as f32);
    }
    Some(result)
}

fn read(index: usize, phase: f32) -> Option<f32> {
    let table = wave(*WAVES.get(index)?)?;
    let p = phase * 128.0;
    let i = p as usize;
    Some(mix(
        f32::from(*table.get(i)?),
        f32::from(*table.get(i + 1)?),
        p - i as f32,
    ))
}

#[derive(Clone, Copy, Debug, Default)]
struct WaveVoice {
    phase: f32,
    low: f32,
    diff: Differentiator,
    controls: [f32; 3],
}

impl WaveVoice {
    fn render(&mut self, frequency: f32, gain: f32, shape: f32, out: &mut [f32]) -> Option<()> {
        let f = frequency.clamp(0.0000001, 0.25);
        let gain = gain * (1.0 - 2.0 * f) / (f * 131072.0);
        let n = out.len() as u32;
        let mut fr = Interpolator::new(self.controls[0], f, n)?;
        let mut ar = Interpolator::new(self.controls[1], gain, n)?;
        let mut wr = Interpolator::new(self.controls[2], shape.clamp(0.0, 1.0) * 13.9999, n)?;
        for sample in out {
            let f = fr.advance()?.clamp(0.0, 0.25);
            self.phase += f;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
            }
            let w = wr.advance()?.clamp(0.0, 13.9999);
            let i = w as usize;
            let x = mix(read(i, self.phase)?, read(i + 1, self.phase)?, w - i as f32);
            let cutoff = (128.0 * f).min(1.0);
            let s = self.diff.tick(cutoff, x);
            self.low += cutoff * (s - self.low);
            *sample += ar.advance()? * self.low;
        }
        self.controls = [fr.value(), ar.value(), wr.value()];
        Some(())
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Chord {
    rate: u32,
    bank: ChordBank,
    divide: [DivideDown; 5],
    waves: [WaveVoice; 5],
    morph: f32,
    timbre: f32,
}

impl Chord {
    pub fn new(rate: u32) -> Option<Self> {
        if !(8_000..=192_000).contains(&rate) {
            return None;
        }
        Some(Self {
            rate,
            bank: ChordBank::new()?,
            divide: [DivideDown::default(); 5],
            waves: [WaveVoice::default(); 5],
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
        let voicing = inversion(self.bank.select(p.harmonics)?, self.timbre.clamp(0.0, 1.0))?;
        let registration = registration((1.0 - self.morph * 2.15).max(0.0))?;
        let waveform = ((self.morph - 0.535) * 2.15).max(0.0);
        let f0 = note_frequency(p.note, self.rate)? * 0.998;
        out.fill(0.0);
        aux.fill(0.0);
        for (i, fade) in FADE.into_iter().enumerate() {
            let wave_amount = (50.0 * (self.morph - fade)).clamp(0.0, 1.0);
            let f = f0 * *voicing.ratios.get(i)?;
            let divide_amount = (1.0 - wave_amount) * (4.0 - f * 32.0).clamp(0.0, 1.0);
            let destination = if voicing.root_mask & (1 << i) != 0 {
                &mut *aux
            } else {
                &mut *out
            };
            if wave_amount > 0.0 {
                self.waves.get_mut(i)?.render(
                    f * 1.004,
                    *voicing.amplitudes.get(i)? * wave_amount,
                    waveform,
                    destination,
                )?;
            }
            if divide_amount > 0.0 {
                self.divide.get_mut(i)?.render(
                    f,
                    registration,
                    *voicing.amplitudes.get(i)? * divide_amount,
                    destination,
                )?;
            }
        }
        for (main, secondary) in out.iter_mut().zip(aux.iter_mut()) {
            *main += *secondary;
            *secondary *= 3.0;
        }
        Some(())
    }
}
