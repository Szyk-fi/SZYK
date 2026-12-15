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
//! Pinned synthetic_snare_drum.h (f4cfa7697095a28d292bff758beb51deb49b5a86).
use super::bass_drum::DrumControls;
use crate::stmlib::{
    filter::{fast_tan, OnePole, Svf},
    units::semitones_to_ratio,
    util::positive_sqrt,
    Interpolator, Random,
};

fn distorted_sine(phase: f32) -> f32 {
    let triangle = (if phase < 0.5 { phase } else { 1.0 - phase }) * 4.0 - 1.3;
    2.0 * triangle / (1.0 + triangle.abs())
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Synthetic {
    rate: u32,
    phase: [f32; 2],
    drum_amplitude: f32,
    snare_amplitude: f32,
    fm: f32,
    hold: u32,
    sustain_gain: f32,
    parity: bool,
    drum_lp: OnePole,
    snare_hp: OnePole,
    snare_lp: Svf,
    random: Random,
}

impl Synthetic {
    pub(super) fn new(rate: u32) -> Option<Self> {
        Some(Self {
            rate,
            phase: [0.0; 2],
            drum_amplitude: 0.0,
            snare_amplitude: 0.0,
            fm: 0.0,
            hold: 0,
            sustain_gain: 0.0,
            parity: false,
            drum_lp: OnePole::new(0.01)?,
            snare_hp: OnePole::new(0.01)?,
            snare_lp: Svf::new(0.01, 1.0)?,
            random: Random::new(0x42),
        })
    }

    pub(super) fn render(&mut self, p: DrumControls, out: &mut [f32]) -> Option<()> {
        let rate = self.rate as f32;
        let decay_xt = p.decay * (1.0 + p.decay * (p.decay - 1.0));
        let fm_amount = p.tone * p.tone;
        let drum_decay = (1.0
            - semitones_to_ratio(-decay_xt * 72.0 - fm_amount * 12.0 + p.harmonics * 7.0)?
                / (0.015 * rate))
            .max(0.0);
        let snare_decay = (1.0
            - semitones_to_ratio(-p.decay * 60.0 - p.harmonics * 7.0)? / (0.01 * rate))
            .max(0.0);
        let fm_decay = (1.0 - 1.0 / (0.007 * rate)).max(0.0);
        let snappy = (p.harmonics * 1.1 - 0.05).clamp(0.0, 1.0);
        let drum_level = positive_sqrt(1.0 - snappy)?;
        let snare_level = positive_sqrt(snappy)?;
        if !self.snare_hp.set_g(fast_tan((10.0 * p.f0).min(0.499))?)
            || !self
                .snare_lp
                .set_g_q(fast_tan((35.0 * p.f0).min(0.499))?, 0.5 + 2.0 * snappy)
            || !self.drum_lp.set_g(fast_tan((3.0 * p.f0).min(0.499))?)
        {
            return None;
        }
        if p.trigger {
            self.drum_amplitude = 0.3 + 0.7 * p.accent;
            self.snare_amplitude = self.drum_amplitude;
            self.fm = 1.0;
            self.phase = [0.0; 2];
            self.hold = ((0.04 + p.decay * 0.03) * rate) as u32;
        }
        let mut gain = Interpolator::new(self.sustain_gain, p.accent * p.decay, out.len() as u32)?;
        let reset = ((0.125 - p.f0) * 8.0).clamp(0.0, 1.0);
        let reset = reset * reset * fm_amount;
        for sample in out {
            let sustain_gain = gain.advance()?.clamp(0.0, 1.0);
            if p.sustain {
                self.snare_amplitude = sustain_gain;
                self.drum_amplitude = sustain_gain;
                self.fm = 0.0;
            } else {
                self.parity = !self.parity;
                if self.drum_amplitude > 0.03 || self.parity {
                    self.drum_amplitude *= drum_decay;
                }
                if self.hold > 0 {
                    self.hold -= 1;
                } else {
                    self.snare_amplitude *= snare_decay;
                }
                self.fm *= fm_decay;
            }
            let [a, b] = self.phase;
            let noise = (if a > 0.5 { -1.0 } else { 1.0 }) + (if b > 0.5 { -1.0 } else { 1.0 });
            let reset_noise = noise * reset * 0.025;
            let f = (p.f0 * (1.0 + fm_amount * 4.0 * self.fm)).min(0.499 / 1.47);
            for (phase, ratio) in self.phase.iter_mut().zip([1.0, 1.47]) {
                *phase += f * ratio;
                if reset > 0.1 {
                    if *phase >= 1.0 + reset_noise {
                        *phase = 1.0 - *phase;
                    }
                } else if *phase >= 1.0 {
                    *phase -= 1.0;
                }
            }
            let [a, b] = self.phase;
            let drum = (-0.1 + distorted_sine(a) * 0.6 + distorted_sine(b) * 0.25)
                * self.drum_amplitude
                * drum_level;
            let drum = self.drum_lp.tick(drum)?.0;
            let noise = self.snare_lp.tick(self.random.unit())?.low;
            let snare = self.snare_hp.tick(noise)?.1;
            *sample = (snare + 0.1) * (self.snare_amplitude + self.fm) * snare_level + drum;
        }
        self.sustain_gain = gain.value();
        Some(())
    }
}
