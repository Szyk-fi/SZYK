// Adapted from the Plinky project, sw/Core/Src/arp.h.
// Upstream revision ee4a340fe66fd2705299b4c15381acec44008f42.
// Upstream LICENSE.md: "The rest of the software of plinky is licensed
// under the MIT License https://opensource.org/licenses/MIT".
// Attribution: the Plinky project and its software contributors.
//
// MIT License
//
// Permission is hereby granted, free of charge, to any person obtaining a copy
// of this software and associated documentation files (the "Software"), to deal
// in the Software without restriction, including without limitation the rights
// to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
// copies of the Software, and to permit persons to whom the Software is
// furnished to do so, subject to the following conditions:
//
// The above copyright notice and this permission notice shall be included in all
// copies or substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
// AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
// OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
// SOFTWARE.

//! Hardware-independent adaptations of Plinky's sequencer traversal and
//! random-without-replacement finger selection. No panel or audio assets.

use crate::stmlib::Random;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Forward,
    Backward,
    PingPong,
    RepeatEnds,
    Random,
    Pause,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub index: u8,
    /// Forward/backward: wrap; pingpong: turn; random: new bag.
    pub boundary: bool,
}

fn select_bit(mut mask: u64, random: &mut Random) -> Option<u8> {
    let count = mask.count_ones();
    if count == 0 {
        return None;
    }
    let rank = random.word() % count;
    for _ in 0..rank {
        mask &= mask - 1;
    }
    Some(mask.trailing_zeros() as u8)
}

/// A loop can cross the end of a 64-step storage bank. Traversal
/// operates on relative indices so wrapped loops do not lose bits.
pub struct Traversal {
    start: u8,
    length: u8,
    relative: u8,
    descending: bool,
    used: u64,
    random: Random,
}

impl Traversal {
    pub fn new(start: u8, length: u8, seed: u32) -> Option<Self> {
        if start >= 64 || !(1..=64).contains(&length) {
            return None;
        }
        Some(Self {
            start,
            length,
            relative: 0,
            descending: false,
            used: 1,
            random: Random::new(seed),
        })
    }

    pub fn reset(&mut self, seed: u32) {
        self.relative = 0;
        self.descending = false;
        self.used = 1;
        self.random = Random::new(seed);
    }

    pub fn current(&self) -> u8 {
        (self.start + self.relative) % 64
    }

    /// Pause holds position. Non-random steps also mark the position
    /// visited, so switching to random avoids already visited steps
    /// until the current bag is exhausted.
    pub fn advance(&mut self, mode: Direction) -> Step {
        let last = self.length - 1;
        let mut boundary = false;
        match mode {
            Direction::Forward => {
                boundary = self.relative == last;
                self.relative = (self.relative + 1) % self.length;
            }
            Direction::Backward => {
                boundary = self.relative == 0;
                self.relative = if boundary { last } else { self.relative - 1 };
            }
            Direction::PingPong | Direction::RepeatEnds => {
                if last == 0 {
                    boundary = true;
                } else {
                    boundary = if self.descending {
                        self.relative == 0
                    } else {
                        self.relative == last
                    };
                    if boundary {
                        self.descending = !self.descending;
                    }
                    if !boundary || mode == Direction::PingPong {
                        self.relative = if self.descending {
                            self.relative - 1
                        } else {
                            self.relative + 1
                        };
                    }
                }
            }
            Direction::Random => {
                let mask = u64::MAX >> (64 - self.length);
                let mut available = mask & !self.used;
                if available == 0 {
                    boundary = true;
                    self.used = 0;
                    available = mask;
                }
                if let Some(step) = select_bit(available, &mut self.random) {
                    self.relative = step;
                }
            }
            Direction::Pause => {}
        }
        self.used |= 1_u64 << self.relative;
        Step {
            index: self.current(),
            boundary,
        }
    }
}

/// Random arpeggiator over eight held-note slots. Every available
/// slot is emitted once before another bag begins, provided the
/// held set is unchanged. Held slots are supplied each clock.
pub struct RandomArp {
    used: u8,
    held: u8,
    random: Random,
}

impl RandomArp {
    pub fn new(seed: u32) -> Self {
        Self {
            used: 0,
            held: 0,
            random: Random::new(seed),
        }
    }

    pub fn reset(&mut self, seed: u32) {
        *self = Self::new(seed);
    }

    /// Returns a slot number, not a MIDI note. Octave mapping and
    /// gate length remain host responsibilities.
    pub fn tick(&mut self, held: u8) -> Option<u8> {
        if held != self.held {
            self.used &= held;
            self.held = held;
        }
        if held == 0 {
            self.used = 0;
            return None;
        }
        let mut available = held & !self.used;
        if available == 0 {
            self.used = 0;
            available = held;
        }
        let index = select_bit(u64::from(available), &mut self.random)?;
        self.used |= 1_u8 << index;
        Some(index)
    }
}

#[cfg(test)]
mod tests {
    use super::{Direction, RandomArp, Traversal};

    #[test]
    fn wrapped_loop_directions() -> Result<(), &'static str> {
        let mut seq = Traversal::new(62, 4, 7).ok_or("loop")?;
        assert_eq!(seq.current(), 62);
        for expected in [63, 0, 1, 62] {
            assert_eq!(seq.advance(Direction::Forward).index, expected);
        }
        for expected in [1, 0, 63, 62] {
            assert_eq!(seq.advance(Direction::Backward).index, expected);
        }
        seq.reset(7);
        for expected in [63, 0, 1, 0, 63, 62, 63] {
            assert_eq!(seq.advance(Direction::PingPong).index, expected);
        }
        seq.reset(7);
        for expected in [63, 0, 1, 1, 0, 63, 62, 62] {
            assert_eq!(seq.advance(Direction::RepeatEnds).index, expected);
        }
        Ok(())
    }

    #[test]
    fn all_random_loop_lengths_visit_every_step() -> Result<(), &'static str> {
        for length in 1..=64 {
            let mut seq = Traversal::new(61, length, 42).ok_or("loop")?;
            let mut seen = 1_u64 << seq.current();
            for _ in 1..length {
                let next = seq.advance(Direction::Random);
                let bit = 1_u64 << next.index;
                assert_eq!(seen & bit, 0);
                assert!(!next.boundary);
                seen |= bit;
            }
            assert_eq!(seen.count_ones(), u32::from(length));
            assert!(seq.advance(Direction::Random).boundary);
        }
        Ok(())
    }

    #[test]
    fn every_held_note_mask_and_seeded_reset() -> Result<(), &'static str> {
        for held in 1..=u8::MAX {
            let mut arp = RandomArp::new(42);
            for _ in 0..4 {
                let mut seen = 0;
                for _ in 0..held.count_ones() {
                    let bit = 1_u8 << arp.tick(held).ok_or("note")?;
                    assert_eq!(held & bit, bit);
                    assert_eq!(seen & bit, 0);
                    seen |= bit;
                }
                assert_eq!(seen, held);
            }
            assert_eq!(arp.tick(0), None);
            arp.reset(42);
            let mut other = RandomArp::new(42);
            assert_eq!(arp.tick(held), other.tick(held));
        }
        Ok(())
    }
}
