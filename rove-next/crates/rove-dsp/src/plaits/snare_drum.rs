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
//! Pinned analog_snare_drum.h and snare_drum_engine.cc (f4cfa7697095a28d292bff758beb51deb49b5a86).
use super::{
    bass_drum::DrumControls,
    fm::{note_frequency, valid},
    sine::SineOscillator,
    synthetic_snare_drum::Synthetic,
    virtual_analog::Parameters,
};
use crate::stmlib::{
    filter::{fast_tan, Svf},
    units::semitones_to_ratio,
    util::soft_clip,
    Interpolator, Random,
};

const MODES: [f32; 5] = [1.0, 2.0, 3.18, 4.16, 5.62];

#[derive(Clone, Copy, Debug)]
struct Analog {
    rate: u32,
    remaining: u32,
    pulse: f32,
    height: f32,
    pulse_lp: f32,
    noise_envelope: f32,
    sustain_gain: f32,
    resonators: [Svf; 5],
    oscillators: [SineOscillator; 5],
    noise_filter: Svf,
    random: Random,
}

impl Analog {
    fn new(rate: u32) -> Option<Self> {
        Some(Self {
            rate,
            remaining: 0,
            pulse: 0.0,
            height: 0.0,
            pulse_lp: 0.0,
            noise_envelope: 0.0,
            sustain_gain: 0.0,
            resonators: [Svf::new(0.01, 1.0)?; 5],
            oscillators: [SineOscillator::default(); 5],
            noise_filter: Svf::new(0.01, 1.0)?,
            random: Random::new(0x21),
        })
    }

    fn render(&mut self, p: DrumControls, out: &mut [f32]) -> Option<()> {
        let rate = self.rate as f32;
        let decay_xt = p.decay * (1.0 + p.decay * (p.decay - 1.0));
        let q = 2000.0 * semitones_to_ratio(decay_xt * 84.0)?;
        let noise_decay = (1.0
            - 0.0017
                * (47_872.34 / rate)
                * semitones_to_ratio(-p.decay * (50.0 + p.harmonics * 10.0))?)
        .clamp(0.0, 1.0);
        let leak = p.harmonics * (2.0 - p.harmonics) * 0.1;
        let snappy = (p.harmonics * 1.1 - 0.05).clamp(0.0, 1.0);
        if p.trigger {
            self.remaining = (0.001 * rate) as u32;
            self.height = 3.0 + 7.0 * p.accent;
            self.noise_envelope = 2.0;
        }
        let frequencies = MODES.map(|ratio| (p.f0 * ratio).min(0.499));
        for (i, (filter, frequency)) in self.resonators.iter_mut().zip(frequencies).enumerate() {
            let mode_q = 1.0 + frequency * if i == 0 { q } else { q * 0.25 };
            if !filter.set_g_q(fast_tan(frequency)?, mode_q.min(2048.0)) {
                return None;
            }
        }
        let gains = if p.tone < 0.666667 {
            let t = p.tone * 1.5;
            [
                1.5 + (1.0 - t) * (1.0 - t) * 4.5,
                2.0 * t + 0.15,
                0.0,
                0.0,
                0.0,
            ]
        } else {
            let t = (p.tone - 0.666667) * 3.0;
            let t2 = t * t;
            [1.5 - t * 0.5, 2.15 - t * 0.7, t, t2, t2 * t2]
        };
        let f_noise = (p.f0 * 16.0).min(0.499);
        if !self
            .noise_filter
            .set_g_q(fast_tan(f_noise)?, 1.0 + f_noise * 1.5)
        {
            return None;
        }
        let mut gain = Interpolator::new(self.sustain_gain, p.accent * p.decay, out.len() as u32)?;
        let pulse_decay = (1.0 - 1.0 / (0.0001 * rate)).max(0.0);
        for sample in out {
            if self.remaining > 0 {
                self.remaining -= 1;
                self.pulse = if self.remaining > 0 {
                    self.height
                } else {
                    self.height - 1.0
                };
            } else {
                self.pulse *= pulse_decay;
            }
            let sustain_gain = gain.advance()?.clamp(0.0, 1.0);
            self.pulse_lp += 0.75 * (self.pulse - self.pulse_lp);
            let mut shell = 0.0;
            for (i, (((filter, oscillator), frequency), gain)) in self
                .resonators
                .iter_mut()
                .zip(&mut self.oscillators)
                .zip(frequencies)
                .zip(gains)
                .enumerate()
            {
                let excitation = if i == 0 {
                    self.pulse - self.pulse_lp + 0.006 * self.pulse
                } else {
                    0.026 * self.pulse
                };
                shell += gain
                    * if p.sustain {
                        oscillator.tick(frequency)? * sustain_gain * 0.25
                    } else {
                        filter.tick(excitation)?.band + excitation * leak
                    };
            }
            let shell = soft_clip(shell)?;
            let raw = (2.0 * self.random.unit() - 1.0).max(0.0);
            self.noise_envelope *= noise_decay;
            let amplitude = if p.sustain {
                sustain_gain
            } else {
                self.noise_envelope
            };
            let noise = self.noise_filter.tick(raw * amplitude * snappy * 2.0)?.band;
            *sample = noise + shell * (1.0 - snappy);
        }
        self.sustain_gain = gain.value();
        Some(())
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SnareDrum {
    rate: u32,
    analog: Analog,
    synthetic: Synthetic,
}

impl SnareDrum {
    pub fn new(rate: u32) -> Option<Self> {
        if !(8_000..=192_000).contains(&rate) {
            return None;
        }
        Some(Self {
            rate,
            analog: Analog::new(rate)?,
            synthetic: Synthetic::new(rate)?,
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
        let controls = DrumControls {
            f0: note_frequency(p.note, self.rate)?.clamp(0.0000001, 0.4),
            tone: p.timbre,
            decay: p.morph,
            harmonics: p.harmonics,
            accent,
            sustain,
            trigger,
        };
        self.analog.render(controls, out)?;
        self.synthetic.render(controls, aux)
    }
}
