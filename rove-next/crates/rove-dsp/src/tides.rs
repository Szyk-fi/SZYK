// Copyright 2017 Emilie Gillet.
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
// See http://creativecommons.org/licenses/MIT/ for more information.
//

//! Four-channel control-range ramp generation, adapted from the pinned
//! Tides 2 ramp_generator.h and ramp_shaper.h (eurorack f4cfa769...).
//! Explicit per-sample inputs; audio-range anti-aliasing and LUT shaping
//! belong to separate layers. No global mutable state.
pub mod luts;
pub mod ratios;
pub mod shaper;

use crate::stmlib::Gate;
use ratios::{Ratio, UNITY};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    AttackDecay,
    #[default]
    Loop,
    AttackRelease,
}

#[derive(Clone, Copy, Debug)]
pub struct Controls {
    pub mode: Mode,
    pub frequency: f32,
    pub width: [f32; 4],
    pub ratios: [Ratio; 4],
    pub gate: Gate,
    pub external: Option<f32>,
}

#[derive(Clone, Copy, Debug)]
struct Channel {
    phase: f32,
    frequency: f32,
    ratio: Ratio,
    wraps: u16,
}

impl Default for Channel {
    fn default() -> Self {
        Self {
            phase: 0.0,
            frequency: 0.0,
            ratio: UNITY,
            wraps: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Ramps {
    master: f32,
    channels: [Channel; 4],
}

impl Ramps {
    pub fn phases(&self) -> [f32; 4] {
        self.channels.map(|c| c.phase)
    }

    pub fn frequencies(&self) -> [f32; 4] {
        self.channels.map(|c| c.frequency)
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Preserves the control-range AD, AR and master-locked looping
    /// recurrences. The caller chooses all four widths/ratios explicitly.
    pub fn step(&mut self, c: Controls) -> Option<[f32; 4]> {
        if !(0.0..=0.25).contains(&c.frequency)
            || c.width.iter().any(|w| !(0.0..=1.0).contains(w))
            || c.ratios.iter().any(|r| !r.valid())
            || c.external.is_some_and(|r| !(0.0..=1.0).contains(&r))
        {
            return None;
        }
        let rising = c.gate == Gate::Rising;
        match c.mode {
            Mode::AttackDecay => {
                for (channel, ratio) in self.channels.iter_mut().zip(c.ratios) {
                    if rising {
                        channel.phase = 0.0;
                    }
                    channel.frequency = (c.frequency * ratio.factor).min(0.25);
                    channel.phase = c
                        .external
                        .map_or(channel.phase + channel.frequency, |r| r * ratio.factor)
                        .min(1.0);
                }
            }
            Mode::AttackRelease => {
                let up = c
                    .external
                    .map_or(matches!(c.gate, Gate::High | Gate::Rising), |r| r < 0.5);
                let limit = if up { 0.5 } else { 1.0 };
                for ((channel, ratio), width) in self.channels.iter_mut().zip(c.ratios).zip(c.width)
                {
                    channel.frequency = (c.frequency * ratio.factor).min(0.25);
                    if !up && channel.phase < 0.5 {
                        channel.phase = 0.5;
                    } else if up && channel.phase > 0.5 {
                        channel.phase = 0.0;
                    }
                    let slope = if channel.phase < 0.5 {
                        0.5 / (0.000001 + width)
                    } else {
                        0.5 / (1.000001 - width)
                    };
                    channel.phase = (channel.phase + channel.frequency * slope).min(limit);
                }
            }
            Mode::Loop => {
                let wrapped;
                if let Some(ramp) = c.external {
                    wrapped = ramp < self.master;
                    self.master = ramp;
                } else {
                    if rising {
                        self.master = 0.0;
                        for (channel, ratio) in self.channels.iter_mut().zip(c.ratios) {
                            channel.ratio = ratio;
                            channel.wraps = 0;
                        }
                    } else {
                        self.master += c.frequency;
                    }
                    wrapped = self.master >= 1.0;
                    if wrapped {
                        self.master -= 1.0;
                    }
                }
                for (channel, ratio) in self.channels.iter_mut().zip(c.ratios) {
                    channel.frequency = (c.frequency * channel.ratio.factor).min(0.25);
                    if wrapped {
                        channel.wraps += 1;
                        if channel.wraps >= channel.ratio.denominator {
                            channel.ratio = ratio;
                            channel.wraps = 0;
                        }
                    }
                    let position = (self.master + f32::from(channel.wraps)) * channel.ratio.factor;
                    channel.phase = position - (position as u32) as f32;
                }
            }
        }
        Some(self.phases())
    }
}

/// Control-range skewed ramp. ROVE requires an explicit phase shift and
/// guards zero-width endpoints even when the frequency is zero.
pub fn skew(phase: f32, shift: f32, frequency: f32, width: f32) -> Option<f32> {
    if !(0.0..=1.0).contains(&phase)
        || !(-1.0..=1.0).contains(&shift)
        || !(0.0..=0.25).contains(&frequency)
        || !(0.0..=1.0).contains(&width)
    {
        return None;
    }
    let mut p = phase + shift;
    if shift != 0.0 {
        if p >= 1.0 {
            p -= 1.0;
        } else if p < 0.0 {
            p += 1.0;
        }
    }
    let edge = (2.0 * frequency).max(0.000001);
    let pw = width.clamp(edge, 1.0 - edge);
    Some(if p < pw {
        0.5 * p / pw
    } else {
        0.5 + 0.5 * (p - pw) / (1.0 - pw)
    })
}
