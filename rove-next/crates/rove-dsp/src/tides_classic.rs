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
//! Original Tides 1 control waveforms and slope compression.
//! Host phase and gate handling are separate from the original clock PLL.
mod bump;
mod bump_exp;
mod linear;
mod normal;
mod reversed;
mod slope;
mod spiky;
mod spiky_exp;

const WAVES: [&[i16; 2049]; 7] = [
    &reversed::DATA,
    &spiky_exp::DATA,
    &spiky::DATA,
    &linear::DATA,
    &bump::DATA,
    &bump_exp::DATA,
    &normal::DATA,
];

pub fn breakpoint(width: f32) -> Option<f32> {
    if !(0.0..=1.0).contains(&width) {
        return None;
    }
    let position = width * 256.0;
    let index = (position as usize).min(255);
    let a = f32::from(*slope::DATA.get(index)?);
    let b = f32::from(*slope::DATA.get(index + 1)?);
    Some((a + (b - a) * (position - index as f32)) / 65535.0)
}

fn lookup(table: &[i16; 2049], phase: f32) -> Option<f32> {
    let coordinate = phase * 2048.0;
    let i = (coordinate as usize).min(2047);
    let a = f32::from(*table.get(i)?);
    let b = f32::from(*table.get(i + 1)?);
    Some((a + (b - a) * (coordinate - i as f32)) / 32767.0)
}

/// Seven original control waveforms, continuously interpolated by shape.
/// Bipolar output uses twice the phase and the original half-cycle sign.
pub fn waveform(phase: f32, shape: f32) -> Option<[f32; 2]> {
    if !(0.0..=1.0).contains(&phase) || !(0.0..=1.0).contains(&shape) {
        return None;
    }
    let position = shape * 6.0;
    let index = (position as usize).min(5);
    let a = *WAVES.get(index)?;
    let b = *WAVES.get(index + 1)?;
    let t = position - index as f32;
    let blend = |p| -> Option<f32> {
        let first = lookup(a, p)?;
        Some(first + (lookup(b, p)? - first) * t)
    };
    let (bipolar_phase, sign) = if phase < 0.5 {
        (phase * 2.0, 1.0)
    } else {
        (phase * 2.0 - 1.0, -1.0)
    };
    Some([blend(phase)?, sign * blend(bipolar_phase)?])
}
