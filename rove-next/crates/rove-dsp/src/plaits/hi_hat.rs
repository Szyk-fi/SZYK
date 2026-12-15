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
//! Pinned hi_hat.h and hi_hat_engine.h/.cc (f4cfa7697095a28d292bff758beb51deb49b5a86).
use super::{
    bass_drum::DrumControls,
    fm::{note_frequency, valid},
    oscillator::{Oscillator, Shape},
    virtual_analog::Parameters,
};
use crate::stmlib::{
    filter::{accurate_tan, Svf},
    units::semitones_to_ratio,
    Interpolator, Random,
};

#[derive(Clone, Copy, Debug)]
enum Metal {
    Square([u32; 6]),
    Ring([(Oscillator, Oscillator); 3]),
}

impl Metal {
    fn tick(&mut self, frequency: f32, rate: u32) -> Option<f32> {
        match self {
            Self::Square(phases) => {
                let mut count = 0;
                for (phase, ratio) in phases
                    .iter_mut()
                    .zip([1.0, 1.304, 1.466, 1.787, 1.932, 2.536])
                {
                    let increment = ((frequency * ratio).min(0.499) * 4_294_967_296.0) as u32;
                    *phase = phase.wrapping_add(increment);
                    count += *phase >> 31;
                }
                Some(0.33 * count as f32 - 1.0)
            }
            Self::Ring(pairs) => {
                let ratio = frequency / (0.01 + frequency) / rate as f32;
                let mut output = 0.0;
                for ((square, saw), (a, b)) in
                    pairs
                        .iter_mut()
                        .zip([(200.0, 7530.0), (510.0, 8075.0), (730.0, 10500.0)])
                {
                    output +=
                        square.tick(a * ratio, 0.5, None)? * saw.tick(b * ratio, 0.5, None)?;
                }
                Some(output)
            }
        }
    }

    fn is_square(&self) -> bool {
        matches!(self, Self::Square(_))
    }
}

#[derive(Clone, Copy, Debug)]
struct Hat {
    rate: u32,
    metal: Metal,
    envelope: f32,
    noise_clock: f32,
    noise_sample: f32,
    sustain_gain: f32,
    coloration: Svf,
    high_pass: Svf,
    random: Random,
}

impl Hat {
    fn new(rate: u32, square: bool) -> Option<Self> {
        let metal = if square {
            Metal::Square([0; 6])
        } else {
            Metal::Ring([(Oscillator::new(Shape::Square), Oscillator::new(Shape::Saw)); 3])
        };
        Some(Self {
            rate,
            metal,
            envelope: 0.0,
            noise_clock: 0.0,
            noise_sample: 0.0,
            sustain_gain: 0.0,
            coloration: Svf::new(0.01, 1.0)?,
            high_pass: Svf::new(0.01, 0.5)?,
            random: Random::new(if square { 0x21 } else { 0x42 }),
        })
    }

    fn render(&mut self, p: DrumControls, out: &mut [f32]) -> Option<()> {
        let rate = self.rate as f32;
        let rate_scale = 47_872.34 / rate;
        let decay = (1.0 - 0.003 * rate_scale * semitones_to_ratio(-p.decay * 84.0)?).max(0.0);
        let cut = (1.0 - 0.0025 * rate_scale * semitones_to_ratio(-p.decay * 36.0)?).max(0.0);
        if p.trigger {
            self.envelope = (1.5 + 0.5 * (1.0 - p.decay)) * (0.3 + 0.7 * p.accent);
        }
        let square = self.metal.is_square();
        let cutoff = (150.0 / rate * semitones_to_ratio(p.tone * 72.0)?)
            .min(16_000.0 / rate)
            .min(0.49);
        let g = accurate_tan(cutoff)?;
        if !self
            .coloration
            .set_g_q(g, if square { 3.0 + 3.0 * p.tone } else { 1.0 })
            || !self.high_pass.set_g_q(g, 0.5)
        {
            return None;
        }
        let noisiness = p.harmonics * p.harmonics;
        let noise_f = (p.f0 * (16.0 + 16.0 * (1.0 - noisiness))).min(0.5);
        let mut gain = Interpolator::new(self.sustain_gain, p.accent * p.decay, out.len() as u32)?;
        for sample in out {
            let metal = self.metal.tick(2.0 * p.f0, self.rate)?;
            let metal = self.coloration.tick(metal)?.band;
            self.noise_clock += noise_f;
            if self.noise_clock >= 1.0 {
                self.noise_clock -= 1.0;
                self.noise_sample = self.random.unit() - 0.5;
            }
            let mut signal = metal + noisiness * (self.noise_sample - metal);
            self.envelope *= if self.envelope > 0.5 || square {
                decay
            } else {
                cut
            };
            let sustain_gain = gain.advance()?.clamp(0.0, 1.0);
            let amplitude = if p.sustain {
                sustain_gain
            } else {
                self.envelope
            };
            if square {
                signal *= if signal > 0.0 { 4.0 } else { 0.1 };
                signal = signal / (1.0 + signal.abs()) + 0.1;
            }
            *sample = self.high_pass.tick(signal * amplitude)?.high;
        }
        self.sustain_gain = gain.value();
        Some(())
    }
}

#[derive(Clone, Copy, Debug)]
pub struct HiHat {
    rate: u32,
    square: Hat,
    ring: Hat,
}

impl HiHat {
    pub fn new(rate: u32) -> Option<Self> {
        if !(8_000..=192_000).contains(&rate) {
            return None;
        }
        Some(Self {
            rate,
            square: Hat::new(rate, true)?,
            ring: Hat::new(rate, false)?,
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
        self.square.render(controls, out)?;
        self.ring.render(controls, aux)
    }
}
