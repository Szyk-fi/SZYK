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

//! Adapted Soundpipe modules/tseq.c and modules/incr.c,
//! pinned revision 3efb43bdabd0ed23b17c694292b5a79f1692a3ea.

use crate::stmlib::Random;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Sequential,
    Shuffle,
}

/// Triggered table sequencer with an instance-local RNG.
/// A true trigger advances once; callers supply edge detection.
/// Shuffle samples with replacement, as in Soundpipe.
pub struct TableSequence<'a> {
    table: &'a [f32],
    next: usize,
    value: f32,
    random: Random,
}

impl<'a> TableSequence<'a> {
    pub fn new(table: &'a [f32], seed: u32) -> Option<Self> {
        if !(1..=65536).contains(&table.len()) || table.iter().any(|v| !v.is_finite()) {
            return None;
        }
        Some(Self {
            table,
            next: 0,
            value: 0.0,
            random: Random::new(seed),
        })
    }

    pub fn reset(&mut self, seed: u32) {
        self.next = 0;
        self.value = 0.0;
        self.random = Random::new(seed);
    }

    pub fn tick(&mut self, trigger: bool, order: Order) -> f32 {
        if trigger {
            let index = match order {
                Order::Sequential => self.next,
                Order::Shuffle => (self.random.word() as usize) % self.table.len(),
            };
            self.value = self.table.get(index).copied().unwrap_or(0.0);
            self.next = (index + 1) % self.table.len();
        }
        self.value
    }
}

/// Signed trigger increments/decrements with saturating bounds.
/// f64 state avoids overflow for finite f32 endpoints.
pub struct Increment {
    minimum: f64,
    maximum: f64,
    step: f64,
    initial: f64,
    value: f64,
}

impl Increment {
    pub fn new(minimum: f32, maximum: f32, step: f32, initial: f32) -> Option<Self> {
        if !minimum.is_finite()
            || !maximum.is_finite()
            || minimum > maximum
            || !(minimum..=maximum).contains(&initial)
            || !step.is_finite()
            || step < 0.0
        {
            return None;
        }
        Some(Self {
            minimum: f64::from(minimum),
            maximum: f64::from(maximum),
            step: f64::from(step),
            initial: f64::from(initial),
            value: f64::from(initial),
        })
    }

    /// Change the increment while preserving the accumulated value.
    pub fn set_step(&mut self, step: f32) -> bool {
        if !step.is_finite() || step < 0.0 {
            return false;
        }
        self.step = f64::from(step);
        true
    }

    pub fn reset(&mut self) {
        self.value = self.initial;
    }

    pub fn tick(&mut self, trigger: f32) -> f32 {
        if trigger.is_finite() {
            if trigger > 0.0 {
                self.value = (self.value + self.step).min(self.maximum);
            } else if trigger < 0.0 {
                self.value = (self.value - self.step).max(self.minimum);
            }
        }
        self.value as f32
    }
}

#[cfg(test)]
mod tests {
    use super::{Increment, Order, TableSequence};

    #[test]
    fn sequence_wrap_and_hold() -> Result<(), &'static str> {
        let mut seq = TableSequence::new(&[0.25, 0.5, 0.75], 7).ok_or("sequence")?;
        assert_eq!(seq.tick(false, Order::Sequential), 0.0);
        for expected in [0.25, 0.5, 0.75, 0.25] {
            assert_eq!(seq.tick(true, Order::Sequential), expected);
            assert_eq!(seq.tick(false, Order::Sequential), expected);
        }
        assert!(TableSequence::new(&[], 7).is_none());
        Ok(())
    }

    #[test]
    fn shuffle_is_repeatable() -> Result<(), &'static str> {
        let table = [1.0, 2.0, 3.0, 4.0, 5.0];
        let mut a = TableSequence::new(&table, 42).ok_or("sequence")?;
        let mut b = TableSequence::new(&table, 42).ok_or("sequence")?;
        for _ in 0..4096 {
            let value = a.tick(true, Order::Shuffle);
            assert_eq!(value, b.tick(true, Order::Shuffle));
            assert!(table.contains(&value));
        }
        a.reset(7);
        b.reset(7);
        assert_eq!(a.tick(true, Order::Shuffle), b.tick(true, Order::Shuffle));
        Ok(())
    }

    #[test]
    fn increment_clamps_and_resets() -> Result<(), &'static str> {
        let mut inc = Increment::new(-1.0, 1.0, 0.75, 0.0).ok_or("increment")?;
        for (trigger, expected) in [
            (1.0, 0.75),
            (1.0, 1.0),
            (0.0, 1.0),
            (-1.0, 0.25),
            (-1.0, -0.5),
            (-1.0, -1.0),
            (f32::NAN, -1.0),
        ] {
            assert_eq!(inc.tick(trigger), expected);
        }
        inc.reset();
        assert_eq!(inc.tick(0.0), 0.0);
        let mut wide = Increment::new(-f32::MAX, f32::MAX, f32::MAX, f32::MAX).ok_or("wide")?;
        assert_eq!(wide.tick(1.0), f32::MAX);
        assert_eq!(wide.tick(-1.0), 0.0);
        assert_eq!(wide.tick(-1.0), -f32::MAX);
        assert!(Increment::new(1.0, -1.0, 1.0, 0.0).is_none());
        Ok(())
    }
}
