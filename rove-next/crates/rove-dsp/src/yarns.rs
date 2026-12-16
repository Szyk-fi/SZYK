// Copyright 2013 Emilie Gillet.
//
// Author: Emilie Gillet (emilie.o.gillet@gmail.com)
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
//
// See http://creativecommons.org/licenses/MIT/ for more information.
//
//! Yarns arpeggiator rhythm masks and bounded note ordering.
//! Host clock/gate scheduling and MIDI/CV calibration are separate.
use crate::stmlib::Random;

pub const MAX_NOTES: usize = 12;
pub const PATTERNS: [u16; 22] = [
    21845, 62965, 46517, 54741, 43861, 22869, 38293, 2313, 37449, 21065, 18761, 54553, 27499,
    23387, 30583, 28087, 22359, 28527, 30431, 43281, 28609, 53505,
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Note {
    pub key: u8,
    pub velocity: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Direction {
    #[default]
    Up,
    Down,
    UpDown,
    Random,
    AsPlayed,
}

pub struct Arpeggiator {
    notes: [Note; MAX_NOTES],
    count: usize,
    position: usize,
    step: usize,
    random: Random,
}

impl Arpeggiator {
    pub fn new(seed: u32) -> Self {
        Self {
            notes: [Note::default(); MAX_NOTES],
            count: 0,
            position: 0,
            step: 0,
            random: Random::new(seed),
        }
    }

    pub fn reset(&mut self) {
        self.position = 0;
        self.step = 0;
    }

    pub fn clear(&mut self) {
        self.count = 0;
        self.reset();
    }

    pub fn note_on(&mut self, note: Note) -> bool {
        if note.key > 127 || !(1..=127).contains(&note.velocity) {
            return false;
        }
        let Some(active) = self.notes.get_mut(..self.count) else {
            return false;
        };
        if let Some(existing) = active.iter_mut().find(|n| n.key == note.key) {
            *existing = note;
            return true;
        }
        let Some(slot) = self.notes.get_mut(self.count) else {
            return false;
        };
        *slot = note;
        self.count += 1;
        true
    }

    pub fn note_off(&mut self, key: u8) -> bool {
        let Some(index) = self
            .notes
            .get(..self.count)
            .and_then(|notes| notes.iter().position(|n| n.key == key))
        else {
            return false;
        };
        self.notes.copy_within(index + 1..self.count, index);
        self.count -= 1;
        if self.count == 0 {
            self.reset();
        }
        true
    }

    /// The pattern advances on every clock, note order on sounding steps only.
    pub fn clock(&mut self, direction: Direction, octaves: u8, pattern: usize) -> Option<Note> {
        if !(1..=4).contains(&octaves) {
            return None;
        }
        let mask = *PATTERNS.get(pattern)?;
        let hit = mask & (1 << self.step) != 0;
        self.step = (self.step + 1) % 16;
        if !hit || self.count == 0 {
            return None;
        }
        let length = self.count * usize::from(octaves);
        let index = match direction {
            Direction::Up | Direction::AsPlayed => self.position % length,
            Direction::Down => length - 1 - self.position % length,
            Direction::UpDown => {
                let period = (2 * length).saturating_sub(2).max(1);
                let p = self.position % period;
                if p < length {
                    p
                } else {
                    period - p
                }
            }
            Direction::Random => {
                let word = self.random.word() >> 16;
                (word as usize & 255) % usize::from(octaves) * self.count
                    + (word as usize >> 8) % self.count
            }
        };
        self.position = self.position.wrapping_add(1);
        let mut ordered = self.notes;
        let active = ordered.get_mut(..self.count)?;
        if direction != Direction::AsPlayed {
            active.sort_unstable_by_key(|n| n.key);
        }
        let mut note = *active.get(index % self.count)?;
        let mut key = u16::from(note.key) + 12 * (index / self.count) as u16;
        while key > 127 {
            key -= 12;
        }
        note.key = key as u8;
        Some(note)
    }
}
