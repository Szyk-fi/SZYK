// Copyright 2021 Emilie Gillet.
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
//! Pinned engine2/arpeggiator.h; bounded per-instance random selection.
use crate::stmlib::Random;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Up,
    Down,
    UpDown,
    Random,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Arpeggiator {
    index: usize,
    descending: bool,
    random: Random,
}

impl Arpeggiator {
    pub fn clock(&mut self, notes: usize, octaves: usize, mode: Mode) -> Option<(usize, usize)> {
        if !(1..=4).contains(&notes) || !matches!(octaves, 1 | 2 | 4) {
            return None;
        }
        let count = notes * octaves;
        self.index = self.index.min(count - 1);
        if count == 1 {
            self.index = 0;
        } else {
            match mode {
                Mode::Up => {
                    self.descending = false;
                    self.index = (self.index + 1) % count;
                }
                Mode::Down => {
                    self.descending = true;
                    self.index = (self.index + count - 1) % count;
                }
                Mode::UpDown => {
                    if self.index == 0 {
                        self.descending = false;
                    } else if self.index == count - 1 {
                        self.descending = true;
                    }
                    if self.descending {
                        self.index -= 1;
                    } else {
                        self.index += 1;
                    }
                }
                Mode::Random => {
                    // Preserve source bit fields, with a finite retry bound.
                    let old = self.index;
                    for _ in 0..32 {
                        let word = self.random.word();
                        let octave = ((word >> 4) as usize) % octaves;
                        let note = ((word >> 20) as usize) % notes;
                        self.index = octave * notes + note;
                        if self.index != old {
                            break;
                        }
                    }
                    if self.index == old {
                        self.index = (old + 1) % count;
                    }
                }
            }
        }
        Some((self.index % notes, self.index / notes))
    }
}
