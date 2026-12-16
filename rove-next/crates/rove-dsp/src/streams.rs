// Copyright 2014 Emilie Gillet.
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
//! Streams source Lorenz recurrence and Gompertz response resource.
//! Normalized host outputs replace the analog DAC calibration.
mod gompertz;
mod lorenz_rate;

const Q: i64 = 1 << 24;

pub fn lorenz_increment(index: usize) -> Option<u32> {
    lorenz_rate::DATA.get(index).copied()
}

pub fn gompertz(value: f32) -> Option<f32> {
    if !(0.0..=1.0).contains(&value) {
        return None;
    }
    let position = value * 1024.0;
    let index = (position as usize).min(1023);
    let a = f32::from(*gompertz::DATA.get(index)?);
    let b = f32::from(*gompertz::DATA.get(index + 1)?);
    Some((a + (b - a) * (position - index as f32)) / 32767.0)
}

pub struct Lorenz {
    x: i64,
    y: i64,
    z: i64,
}

impl Default for Lorenz {
    fn default() -> Self {
        Self {
            x: Q / 10,
            y: 0,
            z: 0,
        }
    }
}

impl Lorenz {
    pub fn tick(&mut self, dt: u32) -> Option<[f32; 2]> {
        if dt > 335_544 {
            return None;
        }
        let dt = i64::from(dt);
        let x = self.x + ((dt * (10 * (self.y - self.x))) >> 24);
        let y = self.y + ((dt * (((self.x * (28 * Q - self.z)) >> 24) - self.y)) >> 24);
        let z =
            self.z + ((dt * (((self.x * self.y) >> 24) - (((8 * Q / 3) * self.z) >> 24))) >> 24);
        // Bound state explicitly if a future adapter supplies a bad step sequence.
        if [x, y, z].iter().any(|v| v.abs() > 64 * Q) {
            *self = Self::default();
            return Some([0.0, 0.5]);
        }
        self.x = x;
        self.y = y;
        self.z = z;
        Some([
            (z as f32 / (64 * Q) as f32).clamp(0.0, 1.0),
            (0.5 + x as f32 / (64 * Q) as f32).clamp(0.0, 1.0),
        ])
    }
}

/// Source local-maximum detector, with host-selected one-pole smoothing.
#[derive(Default)]
pub struct PeakFollower {
    older: f32,
    previous: f32,
    peak: f32,
    smooth: f32,
}

impl PeakFollower {
    pub fn tick(&mut self, input: f32, attack: f32, release: f32) -> Option<f32> {
        if !(-1.0..=1.0).contains(&input)
            || !(0.0..=1.0).contains(&attack)
            || !(0.0..=1.0).contains(&release)
        {
            return None;
        }
        let energy = input * input;
        if self.older < self.previous && self.previous < energy && energy > self.peak {
            self.peak = energy;
        }
        if self.older <= self.previous && self.previous >= energy {
            self.peak = self.previous;
        }
        self.older = self.previous;
        self.previous = energy;
        let error = self.peak - self.smooth;
        self.smooth =
            crate::finite_sample(self.smooth + error * if error > 0.0 { attack } else { release });
        Some(self.smooth.clamp(0.0, 1.0))
    }
}
