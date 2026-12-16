/*
MIT License

Copyright (c) 2024 Vaclav Mach (Bastl Instruments)

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
*/

//! Adapted Kastle 2 Sequencer.cpp/.hpp and TriggerGenerator.hpp,
//! revision a4a7a0451038bc4ed4719f46573c3eff92e7c7ce.
//! Hardware-independent trigger and CV sequencing; no PWM or IO.

pub mod rungler;
pub mod swing;

use crate::stmlib::Random;

fn mask(length: u8) -> u64 {
    u64::MAX >> (64 - length)
}

/// Explicit bit zero = first step, rather than an MSB-first table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pattern {
    length: u8,
    bits: u64,
}

impl Pattern {
    pub fn new(length: u8, bits: u64) -> Option<Self> {
        if !(2..=64).contains(&length) || bits & !mask(length) != 0 {
            return None;
        }
        Some(Self { length, bits })
    }

    pub fn bits(self) -> u64 {
        self.bits
    }

    pub fn hit(self, step: u8) -> bool {
        step < self.length && (self.bits & (1_u64 << step)) != 0
    }

    /// Integer divider in the upstream end-aligned convention.
    pub fn divider(length: u8, exponent: u8) -> Option<Self> {
        if !(2..=64).contains(&length) || exponent > 6 {
            return None;
        }
        let divisor = 1_u32 << exponent;
        let mut bits = 0;
        for i in 0..length {
            if u32::from(length - i) % divisor == 0 {
                bits |= 1_u64 << i;
            }
        }
        Self::new(length, bits)
    }

    /// Evenly spaced hits with nearest-integer rounding.
    /// Exact requested pulse count; zero pulses is permitted.
    pub fn spaced(length: u8, pulses: u8) -> Option<Self> {
        if !(2..=64).contains(&length) || pulses > length {
            return None;
        }
        let mut bits = 0;
        let p = u32::from(pulses);
        for i in 0..p {
            let position = (2 * i * u32::from(length) + p) / (2 * p);
            bits |= 1_u64 << position;
        }
        Self::new(length, bits)
    }

    /// Repeat a supplied 16-step MSB-first pattern.
    pub fn repeated(length: u8, table_pattern: u16) -> Option<Self> {
        if !(2..=64).contains(&length) {
            return None;
        }
        let mut bits = 0;
        for i in 0..length {
            if table_pattern & (1_u16 << (15 - i % 16)) != 0 {
                bits |= 1_u64 << i;
            }
        }
        Self::new(length, bits)
    }

    /// Random pattern, with optional upstream-style minimum one hit.
    pub fn random(length: u8, probability: f64, seed: u32, at_least_one: bool) -> Option<Self> {
        if !(2..=64).contains(&length) || !(0.0..=1.0).contains(&probability) {
            return None;
        }
        let mut rng = Random::new(seed);
        let mut bits = 0;
        for i in 0..length {
            if f64::from(rng.word()) / 4_294_967_296.0 < probability {
                bits |= 1_u64 << i;
            }
        }
        if bits == 0 && at_least_one {
            bits = 1_u64 << (rng.word() % u32::from(length));
        }
        Self::new(length, bits)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feed {
    Same,
    Invert,
    Random,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Output {
    pub step: u8,
    pub gate: bool,
    pub cv: f32,
}

/// Mutable trigger and three-tap CV bits. CV uses the upstream
/// voltage map normalized by 1023, not physical voltage calibration.
pub struct Sequencer {
    length: u8,
    step: u8,
    triggers: u64,
    cv: u64,
    random: Random,
}

impl Sequencer {
    pub fn new(triggers: Pattern, cv: Pattern, seed: u32) -> Option<Self> {
        if triggers.length != cv.length {
            return None;
        }
        Some(Self {
            length: triggers.length,
            step: 0,
            triggers: triggers.bits,
            cv: cv.bits,
            random: Random::new(seed),
        })
    }

    /// Reset position only, retaining the evolving pattern and RNG.
    pub fn reset(&mut self) {
        self.step = 0;
    }

    pub fn realign(&mut self, step: u64) {
        self.step = (step % u64::from(self.length)) as u8;
    }

    pub fn set_trigger(&mut self, step: u8, value: bool) -> bool {
        if step >= self.length {
            return false;
        }
        let bit = 1_u64 << step;
        self.triggers = (self.triggers & !bit) | if value { bit } else { 0 };
        true
    }

    fn mutate(&mut self, bits: u64, feed: Feed) -> u64 {
        let bit = 1_u64 << self.step;
        match feed {
            Feed::Same => bits,
            Feed::Invert => bits ^ bit,
            Feed::Random => {
                (bits & !bit)
                    | if self.random.word() >> 31 != 0 {
                        bit
                    } else {
                        0
                    }
            }
        }
    }

    /// Advance before applying feed changes, as in Kastle 2.
    pub fn advance(&mut self, trigger_feed: Feed, cv_feed: Feed) -> Output {
        self.step = (self.step + 1) % self.length;
        self.triggers = self.mutate(self.triggers, trigger_feed);
        self.cv = self.mutate(self.cv, cv_feed);
        self.output()
    }

    fn cv_at(&self, step: u8) -> f32 {
        const VOLTAGE: [u16; 8] = [0, 320, 480, 600, 720, 800, 880, 1020];
        let mut index = 0;
        for (i, offset) in [0_u8, 3, 5].into_iter().enumerate() {
            let position = (step + offset) % self.length;
            index |= (((self.cv >> position) & 1) as usize) << i;
        }
        f32::from(VOLTAGE.get(index).copied().unwrap_or(0)) / 1023.0
    }

    pub fn output(&self) -> Output {
        Output {
            step: self.step,
            gate: self.triggers & (1_u64 << self.step) != 0,
            cv: self.cv_at(self.step),
        }
    }

    /// Preview the next step before any feed mutation.
    pub fn preview_cv(&self) -> f32 {
        self.cv_at((self.step + 1) % self.length)
    }
}

#[cfg(test)]
mod tests {
    use super::{Feed, Pattern, Sequencer};

    #[test]
    fn exact_spaced_counts_and_boundaries() -> Result<(), &'static str> {
        for length in 2..=64 {
            for pulses in 0..=length {
                let pattern = Pattern::spaced(length, pulses).ok_or("pattern")?;
                assert_eq!(pattern.bits().count_ones(), u32::from(pulses));
            }
        }
        assert!(Pattern::new(0, 0).is_none());
        assert!(Pattern::new(2, 4).is_none());
        assert_eq!(
            Pattern::repeated(32, 0x8000).ok_or("repeat")?.bits(),
            0x0001_0001
        );
        assert_eq!(
            Pattern::random(64, 1.0, 7, false).ok_or("random")?.bits(),
            u64::MAX
        );
        assert_eq!(
            Pattern::random(64, 0.0, 7, true)
                .ok_or("random")?
                .bits()
                .count_ones(),
            1
        );
        Ok(())
    }

    #[test]
    fn cv_taps_preview_and_feed() -> Result<(), &'static str> {
        let pattern = Pattern::new(8, 0b0010_1001).ok_or("pattern")?;
        let mut seq = Sequencer::new(pattern, pattern, 7).ok_or("sequencer")?;
        assert_eq!(seq.output().cv, 1020.0 / 1023.0);
        let preview = seq.preview_cv();
        let out = seq.advance(Feed::Invert, Feed::Same);
        assert_eq!(out.step, 1);
        assert!(out.gate);
        assert_eq!(out.cv, preview);
        seq.realign(8);
        assert_eq!(seq.output().step, 0);
        Ok(())
    }

    #[test]
    fn seeded_mutations_repeat() -> Result<(), &'static str> {
        let pattern = Pattern::new(64, 0).ok_or("pattern")?;
        let mut a = Sequencer::new(pattern, pattern, 42).ok_or("sequencer")?;
        let mut b = Sequencer::new(pattern, pattern, 42).ok_or("sequencer")?;
        for _ in 0..8192 {
            assert_eq!(
                a.advance(Feed::Random, Feed::Random),
                b.advance(Feed::Random, Feed::Random)
            );
        }
        Ok(())
    }
}
