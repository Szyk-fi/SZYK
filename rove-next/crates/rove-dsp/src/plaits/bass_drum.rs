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
//! Pinned bass_drum_engine.cc and analog_bass_drum.h (f4cfa7697095a28d292bff758beb51deb49b5a86).
use super::{
    fm::{note_frequency, valid},
    overdrive::Overdrive,
    sine::SineOscillator,
    synthetic_bass_drum::Synthetic,
    virtual_analog::Parameters,
};
use crate::stmlib::{
    filter::{dirty_tan_extended, Svf},
    units::semitones_to_ratio,
    Interpolator,
};

#[derive(Clone, Copy)]
pub(super) struct DrumControls {
    pub(super) f0: f32,
    pub(super) tone: f32,
    pub(super) decay: f32,
    pub(super) harmonics: f32,
    pub(super) accent: f32,
    pub(super) sustain: bool,
    pub(super) trigger: bool,
}

fn diode(x: f32) -> f32 {
    if x >= 0.0 {
        x
    } else {
        1.4 * x / (1.0 + 2.0 * x.abs())
    }
}

#[derive(Clone, Copy, Debug)]
struct Analog {
    rate: u32,
    pulse_remaining: u32,
    fm_remaining: u32,
    pulse: f32,
    height: f32,
    pulse_lp: f32,
    fm_lp: f32,
    retrig: f32,
    lp: f32,
    tone_lp: f32,
    sustain_gain: f32,
    resonator: Svf,
    oscillator: SineOscillator,
}

impl Analog {
    fn new(rate: u32) -> Option<Self> {
        Some(Self {
            rate,
            pulse_remaining: 0,
            fm_remaining: 0,
            pulse: 0.0,
            height: 0.0,
            pulse_lp: 0.0,
            fm_lp: 0.0,
            retrig: 0.0,
            lp: 0.0,
            tone_lp: 0.0,
            sustain_gain: 0.0,
            resonator: Svf::new(dirty_tan_extended(0.01)?, 100.0)?,
            oscillator: SineOscillator::default(),
        })
    }

    fn render(&mut self, p: DrumControls, out: &mut [f32]) -> Option<()> {
        let rate = self.rate as f32;
        let scale = 0.001 / p.f0;
        let q = 1500.0 * semitones_to_ratio(p.decay * 80.0)?;
        let tone_f = (4.0 * p.f0 * semitones_to_ratio(p.tone * 108.0)?).min(1.0);
        let leak = 0.08 * (p.tone + 0.25);
        let attack = (p.harmonics * 4.0).min(1.0);
        let self_fm = (p.harmonics * 4.0 - 1.0).clamp(0.0, 1.0);
        if p.trigger {
            self.pulse_remaining = (rate * 0.001) as u32;
            self.fm_remaining = (rate * 0.006) as u32;
            self.height = 3.0 + 7.0 * p.accent;
            self.lp = 0.0;
        }
        let mut gain = Interpolator::new(self.sustain_gain, p.accent * p.decay, out.len() as u32)?;
        let pulse_filter = (1.0 / (0.0001 * rate)).min(1.0);
        for sample in out {
            if self.pulse_remaining > 0 {
                self.pulse_remaining -= 1;
                self.pulse = if self.pulse_remaining > 0 {
                    self.height
                } else {
                    self.height - 1.0
                };
            } else {
                self.pulse *= (1.0 - 1.0 / (0.0002 * rate)).max(0.0);
            }
            let pulse = if p.sustain { 0.0 } else { self.pulse };
            self.pulse_lp += pulse_filter * (pulse - self.pulse_lp);
            let pulse = diode(pulse - self.pulse_lp + pulse * 0.044);
            let fm = if self.fm_remaining > 0 {
                self.fm_remaining -= 1;
                self.retrig = if self.fm_remaining > 0 { 0.0 } else { -0.8 };
                1.0
            } else {
                self.retrig *= 1.0 - 1.0 / (0.05 * rate);
                0.0
            };
            let fm = if p.sustain { 0.0 } else { fm };
            self.fm_lp += pulse_filter * (fm - self.fm_lp);
            let punch = 0.7 + diode(10.0 * self.lp - 1.0);
            let f =
                (p.f0 * (1.0 + self.fm_lp * 1.7 * attack + punch * 0.08 * self_fm)).clamp(0.0, 0.4);
            let g = gain.advance()?.clamp(0.0, 1.0);
            let resonated = if p.sustain {
                let (sine, cosine) = self.oscillator.quadrature(f, g)?;
                self.lp = cosine;
                sine
            } else {
                if !self
                    .resonator
                    .set_g_q(dirty_tan_extended(f)?, (1.0 + q * f).min(2048.0))
                {
                    return None;
                }
                let modes = self.resonator.tick((pulse - self.retrig * 0.2) * scale)?;
                self.lp = modes.low;
                modes.band
            };
            self.tone_lp += tone_f * (pulse * leak + resonated - self.tone_lp);
            *sample = self.tone_lp;
        }
        self.sustain_gain = gain.value();
        Some(())
    }
}

#[derive(Clone, Copy, Debug)]
pub struct BassDrum {
    rate: u32,
    analog: Analog,
    synthetic: Synthetic,
    overdrive: Overdrive,
}

impl BassDrum {
    pub fn new(rate: u32) -> Option<Self> {
        if !(8_000..=192_000).contains(&rate) {
            return None;
        }
        Some(Self {
            rate,
            analog: Analog::new(rate)?,
            synthetic: Synthetic::new(rate)?,
            overdrive: Overdrive::default(),
        })
    }

    pub fn render_triggered(
        &mut self,
        p: Parameters,
        sustain: bool,
        trigger: bool,
        accent: f32,
        out: &mut [f32],
        aux: &mut [f32],
    ) -> Option<()> {
        if !valid(p)
            || !(0.0..=1.0).contains(&accent)
            || out.len() != aux.len()
            || out.is_empty()
            || out.len() > 128
        {
            return None;
        }
        let f0 = note_frequency(p.note, self.rate)?.clamp(0.0000001, 0.4);
        let controls = DrumControls {
            f0,
            tone: p.timbre,
            decay: p.morph,
            harmonics: p.harmonics,
            accent,
            sustain,
            trigger,
        };
        self.analog.render(controls, out)?;
        let drive = (p.harmonics * 2.0 - 1.0).max(0.0) * (1.0 - 16.0 * f0).max(0.0);
        self.overdrive.process(0.5 + 0.5 * drive, out)?;
        self.synthetic.render(controls, aux)
    }
}
