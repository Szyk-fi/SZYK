// The MIT License (MIT)
//
// Copyright (c) 2020 Paul Batchelor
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
//! Soundpipe panst.c at 3efb43bdabd0ed23b17c694292b5a79f1692a3ea.
//! Corrected square-root orientation to match the linear and equal-power laws.

use crate::plaits::sine::sine_no_wrap;

#[derive(Clone, Copy)]
pub enum PanLaw {
    Linear,
    EqualPower,
    SquareRoot,
}

fn sqrt_unit(x: f32) -> f32 {
    // Bounded bisection; this helper is used during control preparation.
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..24 {
        let m = (low + high) * 0.5;
        if m * m <= x {
            low = m;
        } else {
            high = m;
        }
    }
    if x == 1.0 {
        1.0
    } else {
        low
    }
}

/// Prepared dual-channel balance, not a stereo-image rotation or mono mixer.
#[derive(Clone, Copy)]
pub struct StereoPan {
    gains: [f32; 2],
}

impl StereoPan {
    pub fn new(pan: f32, law: PanLaw) -> Option<Self> {
        if !(-1.0..=1.0).contains(&pan) {
            return None;
        }
        let x = (pan + 1.0) * 0.5;
        let gains = match law {
            PanLaw::Linear => [1.0 - x, x],
            PanLaw::EqualPower => [sine_no_wrap(0.25 + 0.25 * x)?, sine_no_wrap(0.25 * x)?],
            PanLaw::SquareRoot => [sqrt_unit(1.0 - x), sqrt_unit(x)],
        };
        Some(Self { gains })
    }

    pub fn tick(self, channels: [f32; 2]) -> Option<[f32; 2]> {
        let [left, right] = channels;
        let [a, b] = self.gains;
        if !(-16.0..=16.0).contains(&left) || !(-16.0..=16.0).contains(&right) {
            return None;
        }
        Some([left * a, right * b])
    }
}
