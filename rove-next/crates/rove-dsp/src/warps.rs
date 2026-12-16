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
// See http://creativecommons.org/licenses/MIT/ for more information.
//
//! Pinned Warps cross-modulation kernels. No original 6x SRC, VCA,
//! quadrature path or vocoder is implied by these scalar operations.
mod fades;
mod fold0;
mod fold1;
mod fold2;
mod fold3;

fn sample_fold(index: usize) -> Option<f32> {
    let table: &[u32] = match index / 1024 {
        0 => &fold0::DATA,
        1 => &fold1::DATA,
        2 => &fold2::DATA,
        3 | 4 => &fold3::DATA,
        _ => return None,
    };
    Some(f32::from_bits(
        *table.get(index - (index / 1024).min(3) * 1024)?,
    ))
}

fn fade(table: &[u32; 257], parameter: f32) -> Option<f32> {
    let pos = parameter * 256.0;
    let i = (pos as usize).min(255);
    let a = f32::from_bits(*table.get(i)?);
    let b = f32::from_bits(*table.get(i + 1)?);
    Some(a + (b - a) * (pos - i as f32))
}

fn fold(x: f32) -> Option<f32> {
    let pos = (x * (2048.0 / (2.25 * 1.02))).clamp(-2048.0, 2048.0);
    // Source truncates the signed coordinate before adding the table center.
    let index = pos as i32;
    let i = (index + 2048) as usize;
    let a = sample_fold(i)?;
    let b = sample_fold((i + 1).min(4096))?;
    Some(a + (b - a) * (pos - index as f32))
}

fn diode(x: f32) -> f32 {
    let sign = if x > 0.0 { 1.0 } else { -1.0 };
    let zone = x.abs() - 0.667;
    let zone = zone + zone.abs();
    0.043_247_66 * (zone * zone) * sign
}

fn soft_limit(x: f32) -> f32 {
    x * (27.0 + x * x) / (27.0 + 9.0 * x * x)
}

fn xor_sample(x: f32) -> i16 {
    (x * 32768.0) as i16
}

/// Algorithms 0..6: crossfade, fold, analog ring, digital ring, XOR,
/// comparator, raw modulator. Inputs must be normalized signed samples.
pub fn algorithm(mode: usize, modulator: f32, carrier: f32, parameter: f32) -> Option<f32> {
    if !(-1.0..=1.0).contains(&modulator)
        || !(-1.0..=1.0).contains(&carrier)
        || !(0.0..=1.0).contains(&parameter)
    {
        return None;
    }
    let a = modulator;
    let b = carrier;
    Some(match mode {
        0 => a * fade(&fades::FADE_IN, parameter)? + b * fade(&fades::FADE_OUT, parameter)?,
        1 => fold((a + b + a * b * 0.25) * (0.02 + parameter))?,
        2 => {
            let b = b * 2.0;
            soft_limit((diode(a + b) + diode(a - b)) * (4.0 + parameter * 24.0))
        }
        3 => {
            let ring = 4.0 * a * b * (1.0 + parameter * 8.0);
            ring / (1.0 + ring.abs())
        }
        4 => {
            let digital = f32::from(xor_sample(a) ^ xor_sample(b)) / 32768.0;
            let sum = (a + b) * 0.7;
            sum + (digital - sum) * parameter
        }
        5 => {
            let x = parameter * 2.995;
            let i = x as usize;
            let direct = a.min(b);
            let threshold = if b > 0.05 { b } else { a };
            let window = if a.abs() > b.abs() { a } else { b };
            let window2 = if a.abs() > b.abs() { a.abs() } else { -b.abs() };
            let sequence = [direct, threshold, window, window2];
            let first = *sequence.get(i)?;
            let second = *sequence.get(i + 1)?;
            first + (second - first) * (x - i as f32)
        }
        6 => a,
        _ => return None,
    })
}

/// Continuous adjacent-mode interpolation over the six source transitions.
pub fn morph(mode: f32, modulator: f32, carrier: f32, parameter: f32) -> Option<f32> {
    if !(0.0..=6.0).contains(&mode) {
        return None;
    }
    let i = (mode as usize).min(5);
    let a = algorithm(i, modulator, carrier, parameter)?;
    let b = algorithm(i + 1, modulator, carrier, parameter)?;
    Some(a + (b - a) * (mode - i as f32))
}
