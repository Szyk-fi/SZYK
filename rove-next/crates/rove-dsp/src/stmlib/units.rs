// Copyright 2014 Emilie Gillet.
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
//! Pinned stmlib dsp/units.h and units.cc (e3bd7c9cc00e4364166f9905c0509b6ffd0535ec).
//! The 256 explicit source values of each table are preserved as binary32 bits.

const HIGH: [u32; 256] = include!("units/high_data.rs");

const LOW: [u32; 256] = include!("units/low_data.rs");

/// Direct upstream lookup, restricted to the explicitly populated table domain.
pub fn semitones_to_ratio(semitones: f32) -> Option<f32> {
    if !(-128.0..128.0).contains(&semitones) {
        return None;
    }
    let pitch = semitones + 128.0;
    let index = pitch as usize;
    let fraction = pitch - index as f32;
    let high = f32::from_bits(*HIGH.get(index)?);
    let low = f32::from_bits(*LOW.get((fraction * 256.0) as usize)?);
    Some(high * low)
}

/// Bounded adaptation of the upstream octave-range reduction.
pub fn semitones_to_ratio_safe(mut semitones: f32) -> Option<f32> {
    if !(-1200.0..=1200.0).contains(&semitones) {
        return None;
    }
    let mut scale = 1.0;
    while semitones > 120.0 {
        semitones -= 120.0;
        scale *= 1024.0;
    }
    while semitones < -120.0 {
        semitones += 120.0;
        scale *= 1.0 / 1024.0;
    }
    Some(scale * semitones_to_ratio(semitones)?)
}
