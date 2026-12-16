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

//! sndkit dsp/bitnoise.org and dsp/chaosnoise.org.
//! Pinned revision f85a5437de51a6f142e4e0c637e7b28aa770c11a.
//! MIT option selected for the tangled code. This is the sndkit bit
//! extraction algorithm, not cycle-accurate NES hardware emulation.
const PHASE_MAX: u32 = 0x0100_0000;
const PHASE_MASK: u32 = PHASE_MAX - 1;

#[derive(Default)]
struct Clock {
    phase: u32,
}

impl Clock {
    fn tick(&mut self, increment: u32) -> bool {
        self.phase += increment;
        if self.phase >= PHASE_MAX {
            self.phase &= PHASE_MASK;
            true
        } else {
            false
        }
    }
}

/// Original 24-bit phasor increment. Bound to one crossing per sample.
pub fn increment(rate: f32, sample_rate: u32) -> Option<u32> {
    if !(8000..=192000).contains(&sample_rate)
        || !(0.0..=sample_rate as f32).contains(&rate)
    {
        return None;
    }
    Some(((rate * (PHASE_MAX as f32 / sample_rate as f32)) as u32).min(PHASE_MAX))
}

pub struct BitNoise {
    clock: Clock,
    register: u16,
    bit: u8,
    held: f32,
}

impl Default for BitNoise {
    fn default() -> Self {
        Self {
            clock: Clock::default(),
            register: 1,
            bit: 0,
            held: 0.0,
        }
    }
}

impl BitNoise {
    pub fn tick(&mut self, increment: u32, short: bool) -> Option<f32> {
        if increment > PHASE_MAX {
            return None;
        }
        if self.clock.tick(increment) {
            if self.bit > 14 {
                self.bit = 0;
                let tap = if short { 6 } else { 1 };
                let feedback = (self.register & 1) ^ ((self.register >> tap) & 1);
                self.register = (self.register >> 1) | (feedback << 14);
            }
            self.held = f32::from((self.register >> self.bit) & 1) * 2.0 - 1.0;
            self.bit += 1;
        }
        Some(self.held)
    }
}

/// Clocked two-state crackle recurrence from sndkit.
/// State escape is contained rather than allowing unbounded values.
pub struct ChaosNoise {
    clock: Clock,
    initial: f32,
    current: f32,
    previous: f32,
}

impl ChaosNoise {
    pub fn new(initial: f32) -> Option<Self> {
        (0.0..=1.0).contains(&initial).then_some(Self {
            clock: Clock::default(),
            initial,
            current: initial,
            previous: 0.0,
        })
    }

    pub fn tick(&mut self, increment: u32, chaos: f32) -> Option<f32> {
        if increment > PHASE_MAX || !(1.0..=2.0).contains(&chaos) {
            return None;
        }
        if self.clock.tick(increment) {
            let next = (chaos * self.current - self.previous - 0.05).abs();
            if next <= 64.0 {
                self.previous = self.current;
                self.current = next;
            } else {
                self.previous = 0.0;
                self.current = self.initial;
            }
        }
        Some(self.current)
    }
}
