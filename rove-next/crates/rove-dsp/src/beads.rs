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
//! Beads free-running pulse train subset. External clock divider and
//! fractional trigger interpolation are not implemented here.
use crate::stmlib::{units::semitones_to_ratio, Random};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Density {
    Regular(f32),
    Manual,
    Random(f32),
}

pub fn density(value: f32) -> Option<Density> {
    if !(0.0..=1.0).contains(&value) {
        return None;
    }
    // The shared semitone table has a finite input range. Split the
    // original exponent in half so the complete density range is legal.
    let rate = |distance: f32| -> Option<f32> {
        let half = semitones_to_ratio(-distance * 96.0)?;
        Some(130.81278 * half * half)
    };
    Some(if value < 0.48 {
        Density::Regular(rate(value)?)
    } else if value > 0.52 {
        Density::Random(0.5 * rate(1.0 - value)?)
    } else {
        Density::Manual
    })
}

pub struct PulseTrain {
    phase: f32,
    ratio: f32,
    random: Random,
}

impl PulseTrain {
    pub fn new(seed: u32) -> Self {
        Self {
            phase: 0.0,
            ratio: 1.0,
            random: Random::new(seed),
        }
    }

    pub fn tick(&mut self, density: Density, rate: u32, trigger: bool) -> bool {
        if rate == 0 {
            return false;
        }
        let (hz, randomized) = match density {
            Density::Manual => return trigger,
            Density::Regular(hz) => (hz, false),
            Density::Random(hz) => (hz, true),
        };
        if !hz.is_finite() || hz <= 0.0 {
            return false;
        }
        if !randomized {
            self.ratio = 1.0;
        }
        self.phase += (hz * self.ratio / rate as f32).clamp(0.000001, 0.25);
        if trigger {
            self.phase = 0.0;
        } else if self.phase >= 1.0 {
            self.phase -= 1.0;
        } else {
            return false;
        }
        if randomized {
            let x = 0.1 + 0.9 * self.random.unit();
            self.ratio = 1.0 / (x * (1.0 + x * (0.5 + x * (0.3333 + x * 0.25))));
        }
        true
    }
}
