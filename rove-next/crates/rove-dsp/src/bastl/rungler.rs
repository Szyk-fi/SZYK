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

//! Adapted Kastle 2 KastleRungler.cpp/.hpp,
//! revision a4a7a0451038bc4ed4719f46573c3eff92e7c7ce.
//! Rungler-inspired eight-bit rotating register; normalized CV.

use super::Feed;
use crate::stmlib::Random;

pub struct Rungler {
    register: u8,
    initial: u8,
    position: u8,
    random: Random,
}

impl Rungler {
    pub fn new(register: u8, seed: u32) -> Self {
        Self {
            register,
            initial: register,
            position: 0,
            random: Random::new(seed),
        }
    }

    pub fn register(&self) -> u8 {
        self.register
    }

    /// Restore the initial pattern and RNG, unlike the upstream
    /// rotation-only reset. Use realign to retain mutations.
    pub fn reset(&mut self, seed: u32) {
        *self = Self::new(self.initial, seed);
    }

    /// Rotate the current pattern back to its original alignment.
    /// This does not undo mutations or reset the RNG.
    pub fn realign(&mut self) {
        self.register = self.register.rotate_right(u32::from(self.position));
        self.position = 0;
    }

    pub fn output(&self) -> f32 {
        const MAP: [u8; 8] = [0, 80, 120, 150, 180, 200, 220, 255];
        let index = (self.register & 1)
            | ((self.register >> 2) & 2)
            | ((self.register >> 3) & 4);
        f32::from(MAP.get(usize::from(index)).copied().unwrap_or(0)) / 255.0
    }

    pub fn step(&mut self, feed: Feed) -> f32 {
        let bit = self.register >> 7;
        let next = match feed {
            Feed::Same => bit,
            Feed::Invert => bit ^ 1,
            Feed::Random => (self.random.word() >> 31) as u8,
        };
        self.register = (self.register << 1) | next;
        self.position = (self.position + 1) % 8;
        self.output()
    }
}

#[cfg(test)]
mod tests {
    use super::{Feed, Rungler};

    #[test]
    fn all_registers_rotate_and_realign() {
        for initial in 0..=u8::MAX {
            let mut voice = Rungler::new(initial, 7);
            for _ in 0..8 {
                assert!((0.0..=1.0).contains(&voice.step(Feed::Same)));
            }
            assert_eq!(voice.register(), initial);
            for _ in 0..3 {
                voice.step(Feed::Same);
            }
            voice.realign();
            assert_eq!(voice.register(), initial);
            for _ in 0..8 {
                voice.step(Feed::Invert);
            }
            assert_eq!(voice.register(), !initial);
            voice.reset(7);
            assert_eq!(voice.register(), initial);
        }
    }

    #[test]
    fn taps_and_seeded_randomness() {
        let mut a = Rungler::new(0b0010_1001, 42);
        let mut b = Rungler::new(0b0010_1001, 42);
        assert_eq!(a.output(), 1.0);
        for _ in 0..4096 {
            assert_eq!(a.step(Feed::Random), b.step(Feed::Random));
            assert_eq!(a.register(), b.register());
        }
    }
}
