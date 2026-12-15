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
//! Pinned physical_modelling/string.cc (f4cfa7697095a28d292bff758beb51deb49b5a86).
//! Curved bridge and dispersive waveguide; source-sized delay buffers.
use super::string_shift::compensation;
use crate::stmlib::{
    delay_line::DelayLine,
    filter::{fast_tan, DcBlocker, Svf},
    units::semitones_to_ratio,
    Interpolator, Random,
};

#[derive(Clone, Debug)]
pub struct PhysicalString {
    rate: u32,
    string: DelayLine<1024>,
    stretch: DelayLine<256>,
    damping: Svf,
    dc: DcBlocker,
    delay: f32,
    dispersion_noise: f32,
    curved_bridge: f32,
    src_phase: f32,
    previous: f32,
    current: f32,
    random: Random,
}

impl PhysicalString {
    pub fn new(rate: u32, seed: u32) -> Option<Self> {
        if !(8_000..=192_000).contains(&rate) {
            return None;
        }
        Some(Self {
            rate,
            string: DelayLine::default(),
            stretch: DelayLine::default(),
            damping: Svf::new(fast_tan(0.01)?, 0.5)?,
            dc: DcBlocker::new(1.0 - 20.0 / rate as f32)?,
            delay: 100.0,
            dispersion_noise: 0.0,
            curved_bridge: 0.0,
            src_phase: 0.0,
            previous: 0.0,
            current: 0.0,
            random: Random::new(seed),
        })
    }

    pub fn process(
        &mut self,
        f0: f32,
        nonlinearity: f32,
        mut brightness: f32,
        damping: f32,
        input: &[f32],
        output: &mut [f32],
    ) -> Option<()> {
        if !(0.0000001..=0.25).contains(&f0)
            || !(-1.0..=1.0).contains(&nonlinearity)
            || !(0.0..=1.0).contains(&brightness)
            || !(0.0..=1.0).contains(&damping)
            || input.len() != output.len()
            || input.is_empty()
            || input.len() > 128
            || !input.iter().chain(output.iter()).all(|v| v.is_finite())
        {
            return None;
        }

        let delay = (1.0 / f0).clamp(4.0, 1020.0);
        let mut src_ratio = delay * f0;
        if src_ratio >= 0.9999 {
            self.src_phase = 1.0;
            src_ratio = 1.0;
        }
        let mut cutoff = (12.0 + damping * damping * 60.0 + brightness * 24.0).min(84.0);
        let mut f = (f0 * semitones_to_ratio(cutoff)?).min(0.499);
        if damping >= 0.95 {
            let infinite = 20.0 * (damping - 0.95);
            brightness += infinite * (1.0 - brightness);
            f += infinite * (0.4999 - f);
            cutoff += infinite * (128.0 - cutoff);
        }
        if !self.damping.set_g_q(fast_tan(f.min(0.499))?, 0.5) {
            return None;
        }
        let mut ramp = Interpolator::new(
            self.delay,
            delay * compensation(cutoff.min(128.0))?,
            input.len() as u32,
        )?;
        let amount = nonlinearity.abs();
        let stretch_point = amount * (2.0 - amount) * 0.225;
        let stretch_correction = (160.0 / self.rate as f32 * delay).clamp(1.0, 2.1);
        let noise = (4.0 * (amount - 0.75)).max(0.0);
        let noise_amount = noise * noise * 0.1;
        let noise_filter = 0.06 + 0.94 * brightness * brightness;
        let bridge_curving = amount * amount * 0.01;
        let ap_gain = -0.618 * amount / (0.15 + amount);
        for (&excitation, out) in input.iter().zip(output.iter_mut()) {
            self.src_phase += src_ratio;
            if self.src_phase > 1.0 {
                self.src_phase -= 1.0;
                let mut delay = ramp.advance()?;
                if nonlinearity > 0.0 {
                    self.dispersion_noise +=
                        noise_filter * (self.random.unit() - 0.5 - self.dispersion_noise);
                    delay *= 1.0 + self.dispersion_noise * noise_amount;
                } else {
                    delay *= 1.0 - self.curved_bridge * bridge_curving;
                }
                delay = delay.clamp(1.0, 1020.0);
                let mut sample = if nonlinearity > 0.0 {
                    let ap_delay = delay * stretch_point;
                    let main_delay =
                        delay - ap_delay * (0.408 - stretch_point * 0.308) * stretch_correction;
                    if ap_delay >= 4.0 && main_delay >= 4.0 {
                        self.stretch.allpass(
                            self.string.linear(main_delay)?,
                            (ap_delay as usize).min(255),
                            ap_gain,
                        )?
                    } else {
                        self.string.cubic(delay)?
                    }
                } else {
                    self.string.cubic(delay)?
                };
                if nonlinearity <= 0.0 {
                    let value = sample.abs() - 0.025;
                    self.curved_bridge =
                        (value.abs() + value) * if sample > 0.0 { 1.0 } else { -1.5 };
                }
                sample = (sample + excitation).clamp(-20.0, 20.0);
                sample = self.damping.tick(self.dc.tick(sample)?)?.low;
                self.string.write(sample)?;
                self.previous = self.current;
                self.current = sample;
            }
            *out += self.previous + (self.current - self.previous) * self.src_phase;
        }
        self.delay = ramp.value();
        Some(())
    }
}
