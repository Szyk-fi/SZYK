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
//! Default upstream chord table and continuous five-voice inversion.
use crate::stmlib::{units::semitones_to_ratio, Quantizer};

pub const CHORDS: [[f32; 4]; 11] = [
    [0.0, 0.01, 11.99, 12.0],
    [0.0, 7.0, 7.01, 12.0],
    [0.0, 5.0, 7.0, 12.0],
    [0.0, 3.0, 7.0, 12.0],
    [0.0, 3.0, 7.0, 10.0],
    [0.0, 3.0, 10.0, 14.0],
    [0.0, 3.0, 10.0, 17.0],
    [0.0, 2.0, 9.0, 16.0],
    [0.0, 4.0, 11.0, 14.0],
    [0.0, 4.0, 7.0, 11.0],
    [0.0, 4.0, 7.0, 12.0],
];

#[derive(Clone, Copy, Debug)]
pub struct Voicing {
    pub ratios: [f32; 5],
    pub amplitudes: [f32; 5],
    pub root_mask: u8,
}

pub fn inversion(chord: usize, position: f32) -> Option<Voicing> {
    if !(0.0..=1.0).contains(&position) {
        return None;
    }
    let notes = CHORDS.get(chord)?;
    let position = position * 20.0;
    let integral = position as usize;
    let fraction = position - integral as f32;
    let rotations = integral / 4;
    let rotated = integral % 4;
    let mut result = Voicing {
        ratios: [0.0; 5],
        amplitudes: [0.0; 5],
        root_mask: 0,
    };
    for (i, &note) in notes.iter().enumerate() {
        let transposition = 0.25 * (1_u32 << ((3 + integral - i) / 4)) as f32;
        let target = (i + 5 - rotations) % 5;
        let previous = (target + 4) % 5;
        let ratio = semitones_to_ratio(note)? * transposition;
        if i == rotated {
            *result.ratios.get_mut(target)? = ratio;
            *result.ratios.get_mut(previous)? = ratio * 2.0;
            *result.amplitudes.get_mut(previous)? = 0.25 * fraction;
            *result.amplitudes.get_mut(target)? = 0.25 * (1.0 - fraction);
        } else if i < rotated {
            *result.ratios.get_mut(previous)? = ratio;
            *result.amplitudes.get_mut(previous)? = 0.25;
        } else {
            *result.ratios.get_mut(target)? = ratio;
            *result.amplitudes.get_mut(target)? = 0.25;
        }
        if i == 0 {
            if i >= rotated {
                result.root_mask |= 1 << target;
            }
            if i <= rotated {
                result.root_mask |= 1 << previous;
            }
        }
    }
    Some(result)
}

#[derive(Clone, Copy, Debug)]
pub struct ChordBank {
    quantizer: Quantizer,
}

impl ChordBank {
    pub fn new() -> Option<Self> {
        Some(Self {
            quantizer: Quantizer::new(11, 0.075, false)?,
        })
    }

    pub fn select(&mut self, harmonics: f32) -> Option<usize> {
        if !(0.0..=1.0).contains(&harmonics) {
            return None;
        }
        self.quantizer
            .process(0, (harmonics * 1.02).min(1.0))
            .map(usize::from)
    }
}
