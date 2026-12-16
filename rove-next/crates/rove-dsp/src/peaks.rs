// Copyright 2013 Emilie Gillet.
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
//! Peaks free-running fixed-point LFO kernels and original resources.
//! External pattern prediction and tap-clock synchronization are separate.
mod cosine;
mod fold_power;
mod fold_sine;
mod increments;
mod sine;

use crate::stmlib::Random;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shape {
    #[default]
    Sine,
    Triangle,
    Square,
    Steps,
    Noise,
}

/// Native phase increment at the 48 kHz source rate.
pub fn increment(rate: u16) -> Option<u32> {
    let index = usize::from(rate >> 8);
    let a = *increments::DATA.get(index)?;
    let b = *increments::DATA.get(index + 1)?;
    Some(a + ((((b - a) >> 1) * u32::from(rate & 255)) >> 7))
}

fn interpolate(table: &[i16; 1025], phase: u32) -> i32 {
    let index = (phase >> 22) as usize;
    let a = i64::from(table.get(index).copied().unwrap_or(0));
    let b = i64::from(table.get(index + 1).copied().unwrap_or(0));
    (a + (((b - a) * i64::from((phase >> 6) & 65535)) >> 16)) as i32
}

fn triangle_phase(phase: u32) -> u32 {
    if phase < 0x8000_0000 {
        phase << 1
    } else {
        !(phase << 1)
    }
}

fn blend(a: i32, b: i32, balance: i32) -> i32 {
    (i64::from(a) + ((i64::from(b - a) * i64::from(balance)) >> 15)) as i32
}

fn sine_sample(phase: u32, parameter: i16) -> i32 {
    let original = interpolate(&sine::DATA, phase);
    let p = i32::from(parameter);
    if p > 0 {
        let gain = 2048 + ((p * (65535 - 2048)) >> 15);
        let coordinate = (original * gain) as u32;
        let folded = interpolate(&fold_sine::DATA, coordinate.wrapping_add(0x8000_0000));
        blend(original, folded, p)
    } else {
        let tri = triangle_phase(phase.wrapping_add(0x4000_0000));
        blend(original, interpolate(&fold_power::DATA, tri), -p)
    }
}

fn triangle_sample(phase: u32, parameter: i16) -> i32 {
    let offset = (i32::from(parameter) + 32768) as u32;
    let (decay, attack) = if offset <= 1 {
        (32768 << 12, 1 << 11)
    } else {
        ((32768 << 12) / offset, (32768 << 12) / (65536 - offset))
    };
    let end = offset << 16;
    let skewed = if phase < end {
        (phase >> 12).wrapping_mul(decay)
    } else {
        ((phase - end) >> 12)
            .wrapping_mul(attack)
            .wrapping_add(0x8000_0000)
    };
    if skewed < 0x8000_0000 {
        -32768 + (skewed >> 15) as i32
    } else {
        32767 - (skewed >> 15) as i32
    }
}

fn square_sample(phase: u32, increment: u32, parameter: i16) -> i32 {
    let guard = increment.saturating_mul(2).min(0x7fff_ffff);
    let threshold = (((i32::from(parameter) + 32768) as u32) << 16).clamp(guard, !guard);
    if phase < threshold {
        32767
    } else {
        -32767
    }
}

fn steps_sample(phase: u32, parameter: i16) -> i32 {
    let levels = 2 + ((((i32::from(parameter) + 32768) as u32) * 15) >> 16);
    let scale = 65535 / (levels - 1);
    ((((triangle_phase(phase) >> 16) * levels) >> 16) * scale) as i32 - 32768
}

fn raised_cosine(phase: u32) -> i32 {
    let index = (phase >> 24) as usize;
    let a = u32::from(cosine::DATA.get(index).copied().unwrap_or(0));
    let b = u32::from(cosine::DATA.get(index + 1).copied().unwrap_or(0));
    ((a + (((b - a) * ((phase >> 8) & 65535)) >> 16)) >> 1) as i32
}

pub struct Lfo {
    phase: u32,
    random: Random,
    value: i32,
    next: i32,
}

impl Lfo {
    pub fn new(seed: u32) -> Self {
        let mut random = Random::new(seed);
        let value = i32::from(random.sample());
        let next = i32::from(random.sample());
        Self {
            phase: 0,
            random,
            value,
            next,
        }
    }

    pub fn tick(
        &mut self,
        increment: u32,
        shape: Shape,
        parameter: i16,
        reset: Option<u32>,
    ) -> i16 {
        if let Some(phase) = reset {
            self.phase = phase;
        }
        self.phase = self.phase.wrapping_add(increment);
        let phase = self.phase;
        let value = match shape {
            Shape::Sine => sine_sample(phase, parameter),
            Shape::Triangle => triangle_sample(phase, parameter),
            Shape::Square => square_sample(phase, increment, parameter),
            Shape::Steps => steps_sample(phase, parameter),
            Shape::Noise => {
                if phase < increment {
                    self.value = self.next;
                    self.next = i32::from(self.random.sample());
                }
                let linear = blend(self.value, self.next, (phase >> 17) as i32);
                if parameter < 0 {
                    blend(self.value, linear, i32::from(parameter) + 32767)
                } else {
                    let smooth = blend(self.value, self.next, raised_cosine(phase));
                    blend(linear, smooth, i32::from(parameter))
                }
            }
        };
        value.clamp(-32768, 32767) as i16
    }
}
