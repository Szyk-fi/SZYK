// Copyright 2012 Google Inc.
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! MSFA operator and pitch envelopes, env.cc and pitchenv.cc.
//! Native cadence is one update per 64 rendered samples. The original
//! amplitude EG is block-calibrated, so its physical duration scales with
//! host sample rate. Pitch EG explicitly compensates for sample rate.
use super::tables::scale_level;

const PITCH_RATE: [u8; 100] = [
    1, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13, 14, 14, 15, 16,
    16, 17, 18, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 30, 31, 33, 34, 36, 37, 38, 39, 41, 42,
    44, 46, 47, 49, 51, 53, 54, 56, 58, 60, 62, 64, 66, 68, 70, 72, 74, 76, 79, 82, 85, 88, 91, 94,
    98, 102, 106, 110, 115, 120, 125, 130, 135, 141, 147, 153, 159, 165, 171, 178, 185, 193, 202,
    211, 232, 243, 254, 255,
];

const PITCH_LEVEL: [i8; 100] = [
    -128, -116, -104, -95, -85, -76, -68, -61, -56, -52, -49, -46, -43, -41, -39, -37, -35, -33,
    -32, -31, -30, -29, -28, -27, -26, -25, -24, -23, -22, -21, -20, -19, -18, -17, -16, -15, -14,
    -13, -12, -11, -10, -9, -8, -7, -6, -5, -4, -3, -2, -1, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11,
    12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35,
    38, 40, 43, 46, 49, 53, 58, 65, 73, 82, 92, 103, 115, 127,
];

#[derive(Clone, Copy, Debug)]
pub struct Shape {
    pub rates: [u8; 4],
    pub levels: [u8; 4],
}

impl Shape {
    pub fn valid(self) -> bool {
        self.rates.into_iter().chain(self.levels).all(|v| v <= 99)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Envelope {
    shape: Shape,
    outlevel: i32,
    rate_scaling: u8,
    stage: usize,
    value: i32,
    target: i32,
    increment: i32,
    rising: bool,
    down: bool,
}

impl Envelope {
    pub fn new(shape: Shape, outlevel: i32, rate_scaling: u8) -> Option<Self> {
        if !shape.valid() || !(0..=4288).contains(&outlevel) || rate_scaling > 63 {
            return None;
        }
        let mut e = Self {
            shape,
            outlevel,
            rate_scaling,
            stage: 0,
            value: 0,
            target: 0,
            increment: 0,
            rising: false,
            down: true,
        };
        e.advance(0);
        Some(e)
    }

    fn advance(&mut self, stage: usize) {
        self.stage = stage;
        let Some(&level) = self.shape.levels.get(stage) else {
            return;
        };
        let Some(&rate) = self.shape.rates.get(stage) else {
            return;
        };
        let scaled = scale_level(level).unwrap_or(0) >> 1;
        self.target = ((scaled << 6) + self.outlevel - 4256).max(16) << 16;
        self.rising = self.target > self.value;
        let q = (((i32::from(rate) * 41) >> 6) + i32::from(self.rate_scaling)).min(63);
        self.increment = (4 + (q & 3)) << (8 + (q >> 2));
    }

    pub fn gate(&mut self, down: bool) {
        if self.down != down {
            self.down = down;
            self.advance(if down { 0 } else { 3 });
        }
    }

    pub fn tick(&mut self) -> i32 {
        if self.stage < 3 || (self.stage == 3 && !self.down) {
            if self.rising {
                self.value = self.value.max(1716 << 16);
                let delta = i64::from(((17 << 24) - self.value) >> 24) * i64::from(self.increment);
                self.value = (i64::from(self.value) + delta).min(i64::from(self.target)) as i32;
                if self.value >= self.target {
                    self.advance(self.stage + 1);
                }
            } else {
                self.value = (self.value - self.increment).max(self.target);
                if self.value <= self.target {
                    self.advance(self.stage + 1);
                }
            }
        }
        self.value
    }

    pub fn stage(&self) -> usize {
        self.stage
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PitchEnvelope {
    shape: Shape,
    unit: i32,
    stage: usize,
    value: i32,
    target: i32,
    increment: i32,
    down: bool,
}

impl PitchEnvelope {
    pub fn new(shape: Shape, rate: u32) -> Option<Self> {
        if !shape.valid() || !(8000..=192000).contains(&rate) {
            return None;
        }
        let value = i32::from(*PITCH_LEVEL.get(usize::from(*shape.levels.last()?))?) << 19;
        let mut e = Self {
            shape,
            unit: (64.0 * 16_777_216.0 / (21.3 * f64::from(rate)) + 0.5) as i32,
            stage: 0,
            value,
            target: value,
            increment: 0,
            down: true,
        };
        e.advance(0);
        Some(e)
    }

    fn advance(&mut self, stage: usize) {
        self.stage = stage;
        if let Some((&level, &rate)) = self
            .shape
            .levels
            .get(stage)
            .zip(self.shape.rates.get(stage))
        {
            self.target =
                i32::from(PITCH_LEVEL.get(usize::from(level)).copied().unwrap_or(0)) << 19;
            self.increment =
                i32::from(PITCH_RATE.get(usize::from(rate)).copied().unwrap_or(0)) * self.unit;
        }
    }

    pub fn gate(&mut self, down: bool) {
        if self.down != down {
            self.down = down;
            self.advance(if down { 0 } else { 3 });
        }
    }

    pub fn tick(&mut self) -> i32 {
        if self.stage < 3 || (self.stage == 3 && !self.down) {
            if self.value < self.target {
                self.value = (self.value + self.increment).min(self.target);
            } else {
                self.value = (self.value - self.increment).max(self.target);
            }
            if self.value == self.target {
                self.advance(self.stage + 1);
            }
        }
        self.value
    }

    pub fn stage(&self) -> usize {
        self.stage
    }
}
