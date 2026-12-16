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

//! Adapted sndkit dsp/euclid.org at f85a5437de51a6f142e4e0c637e7b28aa770c11a.
//! Bucket-based 32-step rhythm masks, with an explicit rotation convention.
//! This is the simple accumulator variant, not the recursive Bjorklund code.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pattern {
    bits: u32,
    steps: u8,
}

impl Pattern {
    /// Bit zero is the first step. Positive rotation moves hits toward
    /// higher step numbers, wrapping at steps. Zero pulses is silence.
    pub fn new(pulses: u8, steps: u8, rotation: u8) -> Option<Self> {
        if !(1..=32).contains(&steps) || pulses > steps {
            return None;
        }
        let steps_wide = u32::from(steps);
        let mut bucket = 0;
        let mut bits = 0;
        for i in 0..steps_wide {
            bucket += u32::from(pulses);
            if bucket >= steps_wide {
                bits |= 1_u32 << ((i + u32::from(rotation)) % steps_wide);
                bucket -= steps_wide;
            }
        }
        Some(Self { bits, steps })
    }

    pub fn bits(self) -> u32 {
        self.bits
    }

    pub fn steps(self) -> u8 {
        self.steps
    }

    pub fn hit(self, index: u8) -> bool {
        index < self.steps && self.bits & (1_u32 << index) != 0
    }
}

/// Advances once on each true input, with no automatic edge detector.
pub struct Euclid {
    pattern: Pattern,
    position: u8,
}

impl Euclid {
    pub fn new(pattern: Pattern) -> Self {
        Self {
            pattern,
            position: 0,
        }
    }

    /// Retains position modulo the new length, including mid-phrase edits.
    pub fn set_pattern(&mut self, pattern: Pattern) {
        self.position %= pattern.steps;
        self.pattern = pattern;
    }

    pub fn reset(&mut self) {
        self.position = 0;
    }

    pub fn tick(&mut self, trigger: bool) -> bool {
        if !trigger {
            return false;
        }
        let hit = self.pattern.hit(self.position);
        self.position = (self.position + 1) % self.pattern.steps;
        hit
    }
}

#[cfg(test)]
mod tests {
    use super::{Euclid, Pattern};

    #[test]
    fn all_lengths_pulses_and_rotations() -> Result<(), &'static str> {
        for steps in 1..=32 {
            for pulses in 0..=steps {
                for rotation in 0..steps {
                    let pattern = Pattern::new(pulses, steps, rotation).ok_or("pattern")?;
                    assert_eq!(pattern.bits().count_ones(), u32::from(pulses));
                    let unrotated = Pattern::new(pulses, steps, 0).ok_or("pattern")?;
                    for i in 0..steps {
                        assert_eq!(pattern.hit((i + rotation) % steps), unrotated.hit(i));
                    }
                }
            }
        }
        assert!(Pattern::new(0, 0, 0).is_none());
        assert!(Pattern::new(33, 32, 0).is_none());
        Ok(())
    }

    #[test]
    fn sequencer_advances_only_on_trigger() -> Result<(), &'static str> {
        let pattern = Pattern::new(3, 8, 1).ok_or("pattern")?;
        let mut sequencer = Euclid::new(pattern);
        for n in 0..32 {
            assert!(!sequencer.tick(false));
            assert_eq!(sequencer.tick(true), pattern.hit(n % 8));
        }
        sequencer.set_pattern(Pattern::new(1, 1, 0).ok_or("pattern")?);
        assert!(sequencer.tick(true));
        sequencer.reset();
        assert!(sequencer.tick(true));
        Ok(())
    }
}
