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
//! Pinned synthetic_bass_drum.h (f4cfa7697095a28d292bff758beb51deb49b5a86).
use super::{bass_drum::DrumControls, sine::sine};
use crate::stmlib::{
    filter::{fast_tan, Svf},
    units::semitones_to_ratio,
    Interpolator, Random,
};

#[derive(Clone, Copy, Debug)]
pub(super) struct Synthetic {
    rate: u32,
    phase: f32,
    phase_noise: f32,
    f0: f32,
    fm: f32,
    fm_lp: f32,
    body: f32,
    body_lp: f32,
    transient: f32,
    transient_lp: f32,
    body_pulse: u32,
    fm_pulse: u32,
    tone_lp: f32,
    sustain_gain: f32,
    click_lp: f32,
    click_hp: f32,
    click: Svf,
    noise_lp: f32,
    noise_hp: f32,
    random: Random,
}

fn body(phase: f32, noise: f32, dirt: f32) -> Option<f32> {
    let phase = phase + noise * dirt;
    let fraction = phase - phase as i32 as f32;
    let phase = if fraction < 0.0 {
        fraction + 1.0
    } else {
        fraction
    };
    let triangle = if phase < 0.5 { phase } else { 1.0 - phase } * 4.0 - 1.0;
    let distorted = 2.0 * triangle / (1.0 + triangle.abs());
    Some(distorted + (1.0 - dirt) * (sine(phase + 0.75)? - distorted))
}

fn vca(sample: f32, gain: f32) -> f32 {
    let s = (sample - 0.6) * gain;
    3.0 * s / (2.0 + s.abs()) + gain * 0.3
}

impl Synthetic {
    pub(super) fn new(rate: u32) -> Option<Self> {
        Some(Self {
            rate,
            phase: 0.0,
            phase_noise: 0.0,
            f0: 0.0,
            fm: 0.0,
            fm_lp: 0.0,
            body: 0.0,
            body_lp: 0.0,
            transient: 0.0,
            transient_lp: 0.0,
            body_pulse: 0,
            fm_pulse: 0,
            tone_lp: 0.0,
            sustain_gain: 0.0,
            click_lp: 0.0,
            click_hp: 0.0,
            click: Svf::new(fast_tan((5000.0 / rate as f32).min(0.499))?, 2.0)?,
            noise_lp: 0.0,
            noise_hp: 0.0,
            random: Random::default(),
        })
    }

    fn click_noise(&mut self, click: f32) -> Option<f32> {
        let error = click - self.click_lp;
        self.click_lp += error * if error > 0.0 { 0.5 } else { 0.1 };
        self.click_hp += 0.04 * (self.click_lp - self.click_hp);
        let click = self.click.tick(self.click_lp - self.click_hp)?.low;
        self.noise_lp += 0.05 * (self.random.unit() - self.noise_lp);
        self.noise_hp += 0.005 * (self.noise_lp - self.noise_hp);
        Some(click + self.noise_lp - self.noise_hp)
    }

    pub(super) fn render(&mut self, p: DrumControls, out: &mut [f32]) -> Option<()> {
        let rate = self.rate as f32;
        let decay = p.decay * p.decay;
        let fm_decay = (p.harmonics * 2.0 - 1.0).max(0.0);
        let fm_decay = 1.0 - 1.0 / (0.008 * (1.0 + fm_decay * fm_decay * 4.0) * rate);
        let fm_amount = (p.harmonics * 2.0).min(1.0);
        let body_decay = 1.0 - semitones_to_ratio(-decay * 60.0)? / (0.02 * rate);
        let transient_decay = 1.0 - 1.0 / (0.005 * rate);
        let tone_f = (4.0 * p.f0 * semitones_to_ratio(p.tone * 108.0)?).min(1.0);
        let dirt = if p.sustain {
            p.harmonics
        } else {
            0.4 - 0.25 * decay
        };
        let dirt = dirt * (1.0 - 8.0 * p.f0).max(0.0);
        if p.trigger {
            self.fm = 1.0;
            self.body = 0.3 + 0.7 * p.accent;
            self.transient = self.body;
            self.body_pulse = (rate * 0.001) as u32;
            self.fm_pulse = (rate * 0.0013) as u32;
        }
        let n = out.len() as u32;
        let mut f = Interpolator::new(self.f0, p.f0, n)?;
        let mut g = Interpolator::new(self.sustain_gain, p.accent * decay, n)?;
        for sample in out {
            self.phase_noise += 0.002 * (self.random.unit() - 0.5 - self.phase_noise);
            let mut mix = 0.0;
            if p.sustain {
                self.phase += f.advance()?.clamp(0.0, 0.5);
                if self.phase >= 1.0 {
                    self.phase -= 1.0;
                }
                mix -= vca(body(self.phase, self.phase_noise, dirt)?, g.advance()?);
            } else {
                if self.fm_pulse > 0 {
                    self.fm_pulse -= 1;
                    self.phase = 0.25;
                } else {
                    self.fm *= fm_decay;
                    let fm = 1.0 + fm_amount * 3.5 * self.fm_lp;
                    self.phase += (f.advance()? * fm).clamp(0.0, 0.5);
                    if self.phase >= 1.0 {
                        self.phase -= 1.0;
                    }
                }
                if self.body_pulse > 0 {
                    self.body_pulse -= 1;
                } else {
                    self.body *= body_decay;
                    self.transient *= transient_decay;
                }
                self.body_lp += 0.1 * (self.body - self.body_lp);
                self.transient_lp += 0.1 * (self.transient - self.transient_lp);
                self.fm_lp += 0.1 * (self.fm - self.fm_lp);
                let body = body(self.phase, self.phase_noise, dirt)?;
                let transient = self.click_noise(if self.body_pulse > 0 { 0.0 } else { 1.0 })?;
                mix -= vca(body, self.body_lp) + transient * self.transient_lp * p.tone;
            }
            self.tone_lp += tone_f * (mix - self.tone_lp);
            *sample = self.tone_lp;
        }
        self.f0 = f.value();
        self.sustain_gain = g.value();
        Some(())
    }
}
