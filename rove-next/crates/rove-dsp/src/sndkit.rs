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
pub mod bezier;
pub mod control;
pub mod delays;
pub mod euclid;
pub mod filters;
pub mod floating_oscillator;
pub mod modulators;
pub mod phase;
pub mod phase_sync;
pub mod phase_tools;
pub mod sample_trigger;
pub mod shelf;
pub mod slew;
pub mod sources;
pub mod sparse_noise;
pub mod table_gen;
pub mod tone_filters;
pub mod tract_profile;
pub mod vocal;

#[cfg(test)]
mod phase_reference_tests;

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
    if !(8000..=192000).contains(&sample_rate) || !(0.0..=sample_rate as f32).contains(&rate) {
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

/// sndkit metro.org: a one-sample pulse immediately after construction/reset,
/// followed by phase-wrap pulses. Double precision reduces clock drift.
/// Zero frequency allows the initial pulse but disables subsequent pulses.
pub struct Metro {
    phase: f64,
    increment: f64,
    initial: bool,
}

impl Metro {
    pub fn new(sample_rate: u32, frequency: f32) -> Option<Self> {
        let mut clock = Self {
            phase: 0.0,
            increment: 0.0,
            initial: true,
        };
        clock.set_frequency(sample_rate, frequency).then_some(clock)
    }

    /// Retain the current phase when the frequency changes.
    pub fn set_frequency(&mut self, sample_rate: u32, frequency: f32) -> bool {
        if !(8000..=192000).contains(&sample_rate)
            || !(0.0..=sample_rate as f32).contains(&frequency)
            || (frequency != 0.0 && frequency < 0.000_001)
        {
            return false;
        }
        self.increment = f64::from(frequency) / f64::from(sample_rate);
        true
    }

    pub fn reset(&mut self) {
        self.phase = 0.0;
        self.initial = true;
    }

    pub fn tick(&mut self) -> bool {
        if self.initial {
            self.initial = false;
            return true;
        }
        self.phase += self.increment;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
            true
        } else {
            false
        }
    }
}

/// sndkit tdiv.org: count discrete input impulses, selecting one phase of
/// each division. A sustained true input counts once per sample, not per edge.
pub struct TriggerDivider {
    count: u32,
    division: u32,
    offset: u32,
}

impl Default for TriggerDivider {
    fn default() -> Self {
        Self {
            count: 0,
            division: 4,
            offset: 0,
        }
    }
}

impl TriggerDivider {
    /// Update both parameters atomically. If the count is outside a newly
    /// reduced division, restart the cycle rather than emit an invalid phase.
    pub fn configure(&mut self, division: u32, offset: u32) -> bool {
        if division == 0 || offset >= division {
            return false;
        }
        self.division = division;
        self.offset = offset;
        if self.count >= division {
            self.count = 0;
        }
        true
    }

    pub fn reset(&mut self) {
        self.count = 0;
    }

    pub fn tick(&mut self, pulse: bool) -> bool {
        if !pulse {
            return false;
        }
        let output = self.count == self.offset;
        self.count += 1;
        if self.count >= self.division {
            self.count = 0;
        }
        output
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Crossing {
    Rising,
    Falling,
    Either,
}

/// sndkit thresh.org: strict crossings. Samples exactly at the threshold
/// do not produce a pulse; the first comparison uses the original -1 seed.
pub struct Threshold {
    previous: f32,
    level: f32,
    mode: Crossing,
}

impl Default for Threshold {
    fn default() -> Self {
        Self {
            previous: -1.0,
            level: 0.0,
            mode: Crossing::Rising,
        }
    }
}

impl Threshold {
    pub fn configure(&mut self, level: f32, mode: Crossing) -> bool {
        if !level.is_finite() {
            return false;
        }
        self.level = level;
        self.mode = mode;
        true
    }

    pub fn reset(&mut self) {
        self.previous = -1.0;
    }

    /// Reject invalid input without losing the previous finite sample.
    pub fn tick(&mut self, input: f32) -> Option<bool> {
        if !input.is_finite() {
            return None;
        }
        let rising = input > self.level && self.previous < self.level;
        let falling = input < self.level && self.previous > self.level;
        self.previous = input;
        Some(match self.mode {
            Crossing::Rising => rising,
            Crossing::Falling => falling,
            Crossing::Either => rising || falling,
        })
    }
}

#[cfg(test)]
mod timing_tests {
    use super::{Crossing, Metro, Threshold, TriggerDivider};

    #[test]
    fn metro_first_pulse_and_exact_period() -> Result<(), &'static str> {
        let mut metro = Metro::new(48000, 12000.0).ok_or("clock")?;
        assert_eq!(
            core::array::from_fn::<_, 9, _>(|_| metro.tick()),
            [true, false, false, false, true, false, false, false, true]
        );
        assert!(!metro.set_frequency(48000, f32::NAN));
        assert!(!metro.tick());
        assert!(metro.set_frequency(48000, 0.0));
        metro.reset();
        assert!(metro.tick());
        assert!((0..1000).all(|_| !metro.tick()));
        assert!(Metro::new(7999, 2.0).is_none());
        assert!(Metro::new(48000, 48001.0).is_none());
        Ok(())
    }

    #[test]
    fn divider_offset_and_atomic_rejection() {
        let mut divider = TriggerDivider::default();
        assert!(divider.configure(3, 1));
        assert!(!divider.tick(false));
        assert!(!divider.tick(true));
        assert!(!divider.configure(0, 0));
        assert!(!divider.configure(3, 3));
        assert!(divider.tick(true));
        assert!(!divider.tick(true));
        assert!(!divider.tick(true));
        assert!(divider.tick(true));
        assert!(divider.configure(1, 0));
        assert!(divider.tick(true));
        divider.reset();
        assert!(divider.tick(true));
    }

    #[test]
    fn threshold_strict_crossing_and_state_preservation() {
        let mut threshold = Threshold::default();
        assert_eq!(threshold.tick(0.5), Some(true));
        assert_eq!(threshold.tick(-0.5), Some(false));
        assert_eq!(threshold.tick(f32::NAN), None);
        assert_eq!(threshold.tick(0.5), Some(true));
        assert!(threshold.configure(0.0, Crossing::Either));
        assert_eq!(threshold.tick(-0.5), Some(true));
        assert_eq!(threshold.tick(0.0), Some(false));
        assert_eq!(threshold.tick(0.5), Some(false));
        assert!(!threshold.configure(f32::INFINITY, Crossing::Rising));
        assert_eq!(threshold.tick(-0.5), Some(true));
        assert!(threshold.configure(0.0, Crossing::Falling));
        assert_eq!(threshold.tick(0.5), Some(false));
        assert_eq!(threshold.tick(-0.5), Some(true));
        threshold.reset();
        assert_eq!(threshold.tick(0.5), Some(false));
    }
}
