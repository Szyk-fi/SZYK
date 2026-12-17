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

//! sndkit biramp, phsclk and phasewarp, pinned f85a5437de51a6f142e4e0c637e7b28aa770c11a.

fn unit(value: f32) -> bool {
    (0.0..=1.0).contains(&value)
}

/// Asymmetric triangular shape. At either extreme the output is constant,
/// matching the source's explicit endpoint policy.
pub fn biramp(phase: f32, position: f32) -> Option<f32> {
    if !unit(phase) || !unit(position) {
        return None;
    }
    Some(if position == 0.0 || position == 1.0 {
        position
    } else if phase < position {
        phase / position
    } else {
        (1.0 - phase) / (1.0 - position)
    })
}

/// Latch the triangle peak on the first sample and each descending wrap.
#[derive(Default)]
pub struct LatchedBiramp {
    previous: Option<f32>,
    position: f32,
}

impl LatchedBiramp {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn tick(&mut self, phase: f32, position: f32) -> Option<f32> {
        if !unit(phase) || !unit(position) {
            return None;
        }
        if match self.previous {
            Some(previous) => phase < previous,
            None => true,
        } {
            self.position = position;
        }
        self.previous = Some(phase);
        biramp(phase, self.position)
    }
}

/// Alternate the direction of successive input ramp cycles.
#[derive(Default)]
pub struct AlternatingRamp {
    previous: Option<f32>,
    reversed: bool,
}

impl AlternatingRamp {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn tick(&mut self, phase: f32) -> Option<f32> {
        if !unit(phase) {
            return None;
        }
        if self.previous.is_some_and(|previous| phase < previous) {
            self.reversed = !self.reversed;
        }
        self.previous = Some(phase);
        Some(if self.reversed { 1.0 - phase } else { phase })
    }
}

/// Move the midpoint using the source's piecewise-linear warp.
/// At warp=1, phase=1 the original returns zero.
pub fn phase_warp(phase: f32, warp: f32) -> Option<f32> {
    if !unit(phase) || !(-1.0..=1.0).contains(&warp) {
        return None;
    }
    let middle = (warp + 1.0) * 0.5;
    Some(if phase < middle {
        0.5 / middle * phase
    } else if middle < 1.0 {
        0.5 / (1.0 - middle) * (phase - middle) + 0.5
    } else {
        0.0
    })
}

/// One pulse when phase crosses into another subdivision, not phase=1.
/// A first phase below 1 pulses; a phase decrease is a wrap for one tick.
#[derive(Default)]
pub struct PhaseClock {
    previous: Option<f32>,
}

impl PhaseClock {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn tick(&mut self, phase: f32, subdivisions: u16) -> Option<bool> {
        if !unit(phase) || !(1..=128).contains(&subdivisions) {
            return None;
        }
        let count = f32::from(subdivisions);
        let pulse = phase < 1.0
            && match self.previous {
                None => true,
                Some(previous) if subdivisions == 1 => previous > phase,
                Some(previous) => (phase * count) as u16 != (previous * count) as u16,
            };
        self.previous = Some(phase);
        Some(pulse)
    }
}
