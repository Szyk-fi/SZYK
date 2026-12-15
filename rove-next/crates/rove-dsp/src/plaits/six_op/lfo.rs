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
//! Pinned fm/lfo.h, with local random state and bounded phase wrapping.
use super::units::{lfo_delay, lfo_frequency, pitch_sensitivity};
use crate::{msfa::Patch, plaits::sine::sine, stmlib::Random};

#[derive(Clone, Copy, Debug)]
pub struct Lfo {
    phase: f32,
    frequency: f32,
    delay_phase: f32,
    delay_increment: [f32; 2],
    random_value: f32,
    random: Random,
    waveform: u8,
    reset_phase: bool,
    pitch_depth: f32,
    amp_depth: f32,
    scrub_cycle: u32,
}

impl Lfo {
    pub fn new(patch: &Patch, rate: u32) -> Option<Self> {
        if !(8_000..=192_000).contains(&rate) {
            return None;
        }
        let bytes = patch.bytes();
        let &[speed, delay, pitch, amp, sync, wave, sensitivity] = bytes.get(137..144)? else {
            return None;
        };
        if wave > 5 {
            return None;
        }
        let one_hz = 1.0 / rate as f32;
        Some(Self {
            phase: 0.0,
            frequency: lfo_frequency(speed) * one_hz,
            delay_phase: 0.0,
            delay_increment: lfo_delay(delay).map(|d| d * one_hz),
            random_value: 0.0,
            random: Random::default(),
            waveform: wave,
            reset_phase: sync != 0,
            pitch_depth: f32::from(pitch) * 0.01 * pitch_sensitivity(sensitivity)?,
            amp_depth: f32::from(amp) * 0.01,
            scrub_cycle: 0,
        })
    }

    pub fn reset(&mut self) {
        if self.reset_phase {
            self.phase = 0.0;
        }
        self.delay_phase = 0.0;
    }

    fn modulations(&self) -> Option<(f32, f32)> {
        let v = match self.waveform {
            0 => 2.0 * (self.phase - 0.5).abs(),
            1 => 1.0 - self.phase,
            2 => self.phase,
            3 => {
                if self.phase < 0.5 {
                    0.0
                } else {
                    1.0
                }
            }
            4 => 0.5 + 0.5 * sine(self.phase + 0.5)?,
            5 => self.random_value,
            _ => return None,
        };
        let delay = ((self.delay_phase - 0.5) * 2.0).clamp(0.0, 1.0);
        Some((
            (v - 0.5) * delay * self.pitch_depth,
            (1.0 - v) * delay * self.amp_depth,
        ))
    }

    pub fn step(&mut self, frames: u32) -> Option<(f32, f32)> {
        if frames == 0 || frames > 128 {
            return None;
        }
        self.phase += frames as f32 * self.frequency;
        if self.phase >= 1.0 {
            self.phase -= self.phase as u32 as f32;
            self.random_value = self.random.unit();
        }
        let [first, second] = self.delay_increment;
        self.delay_phase = (self.delay_phase
            + frames as f32
                * if self.delay_phase < 0.5 {
                    first
                } else {
                    second
                })
        .min(1.0);
        self.modulations()
    }

    pub fn scrub(&mut self, samples: f32) -> Option<(f32, f32)> {
        if !samples.is_finite() || !(0.0..=384_000.0).contains(&samples) {
            return None;
        }
        let phase = samples * self.frequency;
        let cycle = phase as u32;
        self.phase = phase - cycle as f32;
        if self.scrub_cycle != cycle {
            self.scrub_cycle = cycle;
            self.random_value = self.random.unit();
        }
        let [first, second] = self.delay_increment;
        let initial = samples * first;
        self.delay_phase = if initial > 0.5 {
            (0.5 + (samples - 0.5 / first) * second).min(1.0)
        } else {
            initial
        };
        self.modulations()
    }
}
