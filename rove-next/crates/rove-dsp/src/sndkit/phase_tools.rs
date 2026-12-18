// The MIT License (MIT)
//
// Copyright (c) 2022 Paul Batchelor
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

//! sndkit phasor, biramp, bezier and bitosc algorithms.
//! Source revision f85a5437de51a6f142e4e0c637e7b28aa770c11a.
//! Normalized phase, explicit bounded input, no allocation.

/// Signed phase accumulator. Output precedes the increment as in sndkit.
/// Frequency is expressed in cycles/sample, including zero and reverse.
pub struct Phasor {
    phase: f64,
    increment: f64,
}

impl Phasor {
    pub fn new(phase: f64, increment: f64) -> Option<Self> {
        if !(0.0..1.0).contains(&phase) || !(-1.0..=1.0).contains(&increment) {
            return None;
        }
        Some(Self { phase, increment })
    }

    pub fn reset(&mut self, phase: f64) -> bool {
        if !(0.0..1.0).contains(&phase) {
            return false;
        }
        self.phase = phase;
        true
    }

    pub fn set_increment(&mut self, increment: f64) -> bool {
        if !(-1.0..=1.0).contains(&increment) {
            return false;
        }
        self.increment = increment;
        true
    }

    pub fn tick(&mut self) -> f64 {
        let output = self.phase;
        let next = self.phase + self.increment;
        self.phase = if next >= 1.0 {
            next - 1.0
        } else if next < 0.0 {
            next + 1.0
        } else {
            next
        };
        // Rounding near the wrap can produce exactly one.
        if self.phase >= 1.0 {
            self.phase = 0.0;
        }
        output
    }
}

/// Triangle-like ramp with a movable peak. Preserves sndkit's constant
/// endpoint behavior (position zero or one). Phase includes both endpoints.
pub fn biramp(phase: f64, position: f64) -> Option<f32> {
    if !(0.0..=1.0).contains(&phase) || !(0.0..=1.0).contains(&position) {
        return None;
    }
    let output = if position == 0.0 || position == 1.0 {
        position
    } else if phase < position {
        phase / position
    } else {
        (1.0 - phase) / (1.0 - position)
    };
    Some(output as f32)
}

/// Capture a new triangle peak only on the first sample or a phase wrap.
/// The supplied phase must be an ascending normalized phasor.
#[derive(Default)]
pub struct LatchedBiramp {
    previous: Option<f64>,
    position: f64,
}

impl LatchedBiramp {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn tick(&mut self, phase: f64, position: f64) -> Option<f32> {
        if !(0.0..=1.0).contains(&phase) || !(0.0..=1.0).contains(&position) {
            return None;
        }
        if self.previous.is_none_or(|previous| phase < previous) {
            self.position = position;
        }
        self.previous = Some(phase);
        biramp(phase, self.position)
    }
}

/// Alternate ramp direction on each wrap of an ascending input phasor.
#[derive(Default)]
pub struct PhaseFlipper {
    previous: Option<f64>,
    inverted: bool,
}

impl PhaseFlipper {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn tick(&mut self, phase: f64) -> Option<f32> {
        if !(0.0..=1.0).contains(&phase) {
            return None;
        }
        if self.previous.is_some_and(|previous| phase < previous) {
            self.inverted = !self.inverted;
        }
        self.previous = Some(phase);
        let output = if self.inverted { 1.0 - phase } else { phase };
        Some(output as f32)
    }
}

/// The bit table is intentionally not band-limited. Its least-significant
/// bit is the first cell, and phase 1 selects the last cell.
pub fn bit_oscillator(phase: f64, table: u32, bits: u32) -> Option<f32> {
    if !(0.0..=1.0).contains(&phase) || !(1..=32).contains(&bits) {
        return None;
    }
    let cell = ((phase * f64::from(bits)) as u32).min(bits - 1);
    let bit = (table >> cell) & 1;
    Some(if bit == 0 { -1.0 } else { 1.0 })
}

/// Quadratic Bezier mapping with endpoints (0,0) and (1,1).
/// Invert the monotonic x-coordinate with a fixed 24-step search, avoiding
/// the cancellation and division-by-zero cases of the source quadratic
/// formula. Intended for control-rate mapping; no transcendental calls.
pub fn bezier(input: f64, cx: f64, cy: f64) -> Option<f32> {
    if ![input, cx, cy]
        .iter()
        .all(|value| (0.0..=1.0).contains(value))
    {
        return None;
    }
    if input == 0.0 || input == 1.0 || cx == cy {
        return Some(input as f32);
    }
    let mut lo = 0.0;
    let mut hi = 1.0;
    for _ in 0..24 {
        let t = (lo + hi) * 0.5;
        let x = 2.0 * (1.0 - t) * t * cx + t * t;
        if x < input {
            lo = t;
        } else {
            hi = t;
        }
    }
    let t = (lo + hi) * 0.5;
    Some((2.0 * (1.0 - t) * t * cy + t * t) as f32)
}
