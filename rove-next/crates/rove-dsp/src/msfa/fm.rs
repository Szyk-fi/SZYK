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

//! MSFA scalar six-operator FM bus core, fm_core.cc and fm_op_kernel.cc.
//! Pinned upstream f67d41d313b7dc85f6fb99e79e515cc9d208cfff.
//! Fixed native 64-sample blocks; caller supplies prepared Q24 frequencies
//! and gains. No voice allocator, patch mapping, or host resampler yet.
use super::sine::Sine;

pub const BLOCK: usize = 64;
pub const OPERATORS: usize = 6;
pub const ALGORITHMS: usize = 32;
pub const MAX_INCREMENT: u32 = 1 << 23;
pub const MAX_GAIN: i32 = 1 << 27;
pub(super) const THRESHOLD: i32 = 1120;

const ROUTING: [[u8; OPERATORS]; ALGORITHMS] = [
    [0xc1, 0x11, 0x11, 0x14, 0x01, 0x14],
    [0x01, 0x11, 0x11, 0x14, 0xc1, 0x14],
    [0xc1, 0x11, 0x14, 0x01, 0x11, 0x14],
    [0x41, 0x11, 0x94, 0x01, 0x11, 0x14],
    [0xc1, 0x14, 0x01, 0x14, 0x01, 0x14],
    [0x41, 0x94, 0x01, 0x14, 0x01, 0x14],
    [0xc1, 0x11, 0x05, 0x14, 0x01, 0x14],
    [0x01, 0x11, 0xc5, 0x14, 0x01, 0x14],
    [0x01, 0x11, 0x05, 0x14, 0xc1, 0x14],
    [0x01, 0x05, 0x14, 0xc1, 0x11, 0x14],
    [0xc1, 0x05, 0x14, 0x01, 0x11, 0x14],
    [0x01, 0x05, 0x05, 0x14, 0xc1, 0x14],
    [0xc1, 0x05, 0x05, 0x14, 0x01, 0x14],
    [0xc1, 0x05, 0x11, 0x14, 0x01, 0x14],
    [0x01, 0x05, 0x11, 0x14, 0xc1, 0x14],
    [0xc1, 0x11, 0x02, 0x25, 0x05, 0x14],
    [0x01, 0x11, 0x02, 0x25, 0xc5, 0x14],
    [0x01, 0x11, 0x11, 0xc5, 0x05, 0x14],
    [0xc1, 0x14, 0x14, 0x01, 0x11, 0x14],
    [0x01, 0x05, 0x14, 0xc1, 0x14, 0x14],
    [0x01, 0x14, 0x14, 0xc1, 0x14, 0x14],
    [0xc1, 0x14, 0x14, 0x14, 0x01, 0x14],
    [0xc1, 0x14, 0x14, 0x01, 0x14, 0x04],
    [0xc1, 0x14, 0x14, 0x14, 0x04, 0x04],
    [0xc1, 0x14, 0x14, 0x04, 0x04, 0x04],
    [0xc1, 0x05, 0x14, 0x01, 0x14, 0x04],
    [0x01, 0x05, 0x14, 0xc1, 0x14, 0x04],
    [0x04, 0xc1, 0x11, 0x14, 0x01, 0x14],
    [0xc1, 0x14, 0x01, 0x14, 0x04, 0x04],
    [0x04, 0xc1, 0x11, 0x14, 0x04, 0x04],
    [0xc1, 0x14, 0x04, 0x04, 0x04, 0x04],
    [0xc4, 0x04, 0x04, 0x04, 0x04, 0x04],
];

pub fn routing(algorithm: u8) -> Option<&'static [u8; OPERATORS]> {
    ROUTING.get(usize::from(algorithm))
}

pub fn carrier_count(algorithm: u8) -> Option<usize> {
    Some(
        routing(algorithm)?
            .iter()
            .filter(|&&flags| flags & 7 == 4)
            .count(),
    )
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Operator {
    pub phase: u32,
    pub increment: u32,
    pub gain_start: i32,
    pub gain_end: i32,
}

impl Operator {
    fn valid(self) -> bool {
        self.increment <= MAX_INCREMENT
            && (0..=MAX_GAIN).contains(&self.gain_start)
            && (0..=MAX_GAIN).contains(&self.gain_end)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Algorithm,
    Feedback,
    Operator,
    Routing,
}

#[derive(Default)]
pub struct Core {
    previous: i32,
    last: i32,
}

impl Core {
    pub fn reset_feedback(&mut self) {
        self.previous = 0;
        self.last = 0;
    }

    /// Renders a fresh mono block. Gain/phase follow the scalar MSFA kernel;
    /// feedback uses the original two-sample average. Like that upstream
    /// implementation, split feedback loops in algorithms 4 and 6 are
    /// not implemented. Algorithm indices are 0..31, feedback 0..7.
    /// Invalid public inputs do not mutate phases or feedback.
    pub fn render(
        &mut self,
        sine: &Sine,
        algorithm: u8,
        feedback: u8,
        operators: &mut [Operator; OPERATORS],
    ) -> Result<[i32; BLOCK], Error> {
        let row = routing(algorithm).ok_or(Error::Algorithm)?;
        if feedback > 7 {
            return Err(Error::Feedback);
        }
        if !operators.iter().all(|op| op.valid()) {
            return Err(Error::Operator);
        }
        let mut buses = [[0_i32; BLOCK]; 3];
        let mut has = [true, false, false];
        for (op, &flags) in operators.iter_mut().zip(row) {
            let input_bus = usize::from((flags >> 4) & 3);
            let output_bus = usize::from(flags & 3);
            let add_flag = flags & 4 != 0;
            let active = op.gain_start >= THRESHOLD || op.gain_end >= THRESHOLD;
            let input_present = input_bus != 0 && *has.get(input_bus).ok_or(Error::Routing)?;
            let input = if input_present {
                *buses.get(input_bus).ok_or(Error::Routing)?
            } else {
                [0; BLOCK]
            };
            let occupied = has.get_mut(output_bus).ok_or(Error::Routing)?;
            if active {
                let add = add_flag && *occupied;
                let output = buses.get_mut(output_bus).ok_or(Error::Routing)?;
                let feedback_shift = if feedback != 0 && !input_present && flags & 0xc0 == 0xc0 {
                    Some(9 - feedback)
                } else {
                    None
                };
                self.operator(sine, op, input, output, add, feedback_shift);
                *occupied = true;
            } else if !add_flag {
                *occupied = false;
                // Keep stale internal samples unreachable, and a silent
                // final bus deterministic if it ever becomes unoccupied.
                if output_bus == 0 {
                    buses.first_mut().ok_or(Error::Routing)?.fill(0);
                }
            }
            op.phase = op
                .phase
                .wrapping_add(op.increment.wrapping_mul(BLOCK as u32));
        }
        buses.first().copied().ok_or(Error::Routing)
    }

    fn operator(
        &mut self,
        sine: &Sine,
        op: &Operator,
        input: [i32; BLOCK],
        output: &mut [i32; BLOCK],
        add: bool,
        feedback_shift: Option<u8>,
    ) {
        let delta = (op.gain_end - op.gain_start + 32) >> 6;
        let mut gain = op.gain_start;
        let mut phase = op.phase;
        for (out, input) in output.iter_mut().zip(input) {
            gain += delta;
            let modulation = match feedback_shift {
                Some(shift) => self.previous.wrapping_add(self.last) >> shift,
                None => input,
            };
            let wave = sine.lookup(phase.wrapping_add(modulation as u32));
            let sample = ((i64::from(wave) * i64::from(gain)) >> 24) as i32;
            if feedback_shift.is_some() {
                self.previous = self.last;
                self.last = sample;
            }
            *out = if add {
                out.wrapping_add(sample)
            } else {
                sample
            };
            phase = phase.wrapping_add(op.increment);
        }
    }
}
