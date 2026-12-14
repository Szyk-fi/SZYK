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

//! Port of the scalar MSFA sine lookup, sin.cc at f67d41d313b7dc85f6fb99e79e515cc9d208cfff.
//! Exact Q30 rotation constants for a 1024-entry table. Instance-owned storage.

const HALF: usize = 512;
const SIZE: usize = HALF * 2;
const COS: i64 = 1_073_721_611;
const SIN: i64 = 6_588_356;
const ROUND: i64 = 1 << 29;

pub struct Sine {
    table: [i32; SIZE + 1],
}

impl Default for Sine {
    fn default() -> Self {
        Self::new()
    }
}

impl Sine {
    pub fn new() -> Self {
        let mut table = [0; SIZE + 1];
        let (positive, rest) = table.split_at_mut(HALF);
        let (negative, _) = rest.split_at_mut(HALF);
        let (mut u, mut v) = (1_i64 << 30, 0_i64);
        for (a, b) in positive.iter_mut().zip(negative) {
            *a = ((v + 32) >> 6) as i32;
            *b = -*a;
            let next = (u * SIN + v * COS + ROUND) >> 30;
            u = (u * COS - v * SIN + ROUND) >> 30;
            v = next;
        }
        Self { table }
    }

    /// One cycle is 2^24 phase units; result is signed Q24.
    pub fn lookup(&self, phase: u32) -> i32 {
        let index = ((phase >> 14) & 1023) as usize;
        let fraction = i64::from(phase & 16383);
        let Some(&a) = self.table.get(index) else {
            return 0;
        };
        let Some(&b) = self.table.get(index + 1) else {
            return 0;
        };
        a + ((i64::from(b - a) * fraction) >> 14) as i32
    }
}
