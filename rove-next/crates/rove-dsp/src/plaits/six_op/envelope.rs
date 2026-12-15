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
//! Source-pinned four-stage envelopes, including arbitrary-time scrubbing.
use super::units::{operator_increment, operator_level, pitch_increment, pitch_level};

#[derive(Clone, Copy, Debug)]
pub struct Envelope {
    increments: [f32; 4],
    levels: [f32; 4],
    stage: usize,
    phase: f32,
    start: Option<f32>,
    reshape: bool,
}

impl Envelope {
    fn new(increments: [f32; 4], levels: [f32; 4], reshape: bool) -> Self {
        Self {
            increments,
            levels,
            stage: 3,
            phase: 1.0,
            start: Some(0.0),
            reshape,
        }
    }

    pub fn operator(rates: [u8; 4], levels: [u8; 4], global: u8, rate: u32) -> Option<Self> {
        if !(8_000..=192_000).contains(&rate)
            || global > 99
            || rates.iter().chain(&levels).any(|&v| v > 99)
        {
            return None;
        }
        let scaled = levels.map(|v| {
            let v = (operator_level(v) & !1) + operator_level(global) - 133;
            0.125 * if v < 1 { 0.5 } else { v as f32 }
        });
        let mut increments = [0.0; 4];
        for (i, inc) in increments.iter_mut().enumerate() {
            let from = *scaled.get((i + 3) % 4)?;
            let to = *scaled.get(i)?;
            let mut value = operator_increment(*rates.get(i)?);
            if from == to {
                value *= 0.6;
                if i == 0 && *levels.first()? == 0 {
                    value *= 20.0;
                }
            } else if from < to {
                let from = from.max(6.7);
                let to = to.max(6.7);
                value = if from == to {
                    1.0
                } else {
                    value * 7.2 / (to - from)
                };
            } else {
                value /= from - to;
            }
            *inc = value * 44_100.0 / rate as f32;
        }
        Some(Self::new(increments, scaled, true))
    }

    pub fn pitch(rates: [u8; 4], levels: [u8; 4], rate: u32) -> Option<Self> {
        if !(8_000..=192_000).contains(&rate) || rates.iter().chain(&levels).any(|&v| v > 99) {
            return None;
        }
        let scaled = levels.map(pitch_level);
        let mut increments = [0.0; 4];
        for (i, inc) in increments.iter_mut().enumerate() {
            let from = *scaled.get((i + 3) % 4)?;
            let to = *scaled.get(i)?;
            let mut value = pitch_increment(*rates.get(i)?);
            if from != to {
                value /= (from - to).abs();
            } else if i != 3 {
                value = 0.2;
            }
            *inc = value * 44_100.0 / rate as f32;
        }
        Some(Self::new(increments, scaled, false))
    }

    fn value(&self, stage: usize, mut phase: f32, start: Option<f32>) -> Option<f32> {
        let mut from = start.unwrap_or(*self.levels.get((stage + 3) % 4)?);
        let mut to = *self.levels.get(stage)?;
        if self.reshape && from < to {
            from = from.max(6.7);
            to = to.max(6.7);
            phase *= (2.5 - phase) * 0.666667;
        }
        Some(phase * (to - from) + from)
    }

    pub fn render(
        &mut self,
        gate: bool,
        frames: f32,
        ad_scale: f32,
        release_scale: f32,
    ) -> Option<f32> {
        if ![frames, ad_scale, release_scale]
            .iter()
            .all(|v| v.is_finite() && *v >= 0.0)
        {
            return None;
        }
        if (gate && self.stage == 3) || (!gate && self.stage != 3) {
            self.start = Some(self.value(self.stage, self.phase, self.start)?);
            self.stage = if gate { 0 } else { 3 };
            self.phase = 0.0;
        }
        let scale = if self.stage == 3 {
            release_scale
        } else {
            ad_scale
        };
        self.phase += self.increments.get(self.stage)? * frames * scale;
        if self.phase >= 1.0 {
            if self.stage >= 2 {
                self.phase = 1.0;
            } else {
                self.stage += 1;
                self.phase = 0.0;
            }
            self.start = None;
        }
        self.value(self.stage, self.phase, self.start)
    }

    /// True only after the release segment has reached its endpoint.
    pub fn release_complete(&self) -> bool {
        self.stage == 3 && self.phase >= 1.0
    }

    fn held_at(&self, mut samples: f32) -> Option<f32> {
        for (stage, &increment) in self.increments.iter().take(3).enumerate() {
            let duration = 1.0 / increment;
            if samples < duration {
                return self.value(stage, samples * increment, None);
            }
            samples -= duration;
        }
        self.levels.get(2).copied()
    }

    pub fn scrub(&self, samples: f32, gate_duration: f32) -> Option<f32> {
        if ![samples, gate_duration]
            .iter()
            .all(|v| v.is_finite() && *v >= 0.0)
        {
            return None;
        }
        if samples <= gate_duration {
            return self.held_at(samples);
        }
        let phase = (samples - gate_duration) * self.increments.last()?;
        self.value(3, phase.min(1.0), Some(self.held_at(gate_duration)?))
    }
}
