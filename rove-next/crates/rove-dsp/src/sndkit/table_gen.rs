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

//! sndkit gen.org (sine, saw, sinesum, line), pinned
//! f85a5437de51a6f142e4e0c637e7b28aa770c11a.
//! All generation runs off the sample callback; output is caller-owned.

use crate::plaits::sine::sine;

fn length_ok(table: &[f32]) -> bool {
    (1..=65_536).contains(&table.len())
}

/// One periodic sine cycle, no duplicated wrap endpoint.
pub fn sine_table(table: &mut [f32]) -> Option<()> {
    if !length_ok(table) {
        return None;
    }
    let n = table.len() as f32;
    for (i, value) in table.iter_mut().enumerate() {
        *value = sine(i as f32 / n)?;
    }
    Some(())
}

/// Naive saw cycle; intended as a table source, not a bandlimited oscillator.
pub fn saw_table(table: &mut [f32]) -> Option<()> {
    if !length_ok(table) {
        return None;
    }
    let n = table.len() as f32;
    for (i, value) in table.iter_mut().enumerate() {
        *value = 2.0 * i as f32 / n - 1.0;
    }
    Some(())
}

/// Positive-amplitude harmonic sum, optionally normalized by amplitude
/// sum. Unlike upstream, this overwrites the destination and rejects zero
/// normalized sum before changing the table. No text parsing/heap storage.
pub fn harmonic_table(table: &mut [f32], amplitudes: &[f32], normalize: bool) -> Option<()> {
    if !length_ok(table)
        || !(1..=128).contains(&amplitudes.len())
        || amplitudes.iter().any(|a| !(0.0..=16.0).contains(a))
    {
        return None;
    }
    let sum: f64 = amplitudes.iter().map(|&a| f64::from(a)).sum();
    if normalize && sum == 0.0 {
        return None;
    }
    let n = table.len();
    let scale = if normalize { 1.0 / sum } else { 1.0 };
    for (i, value) in table.iter_mut().enumerate() {
        let mut sample = 0.0;
        for (h, &amplitude) in amplitudes.iter().enumerate() {
            let p = ((i * (h + 1)) % n) as f32 / n as f32;
            sample += f64::from(sine(p)?) * f64::from(amplitude);
        }
        *value = (sample * scale) as f32;
    }
    Some(())
}

/// Piecewise linear table from typed (index, value) breakpoints. Like
/// source gen_line, each interval includes its two y endpoints, so adjacent
/// intervals duplicate their boundary value. One-sample segments hold y1.
/// Must cover the full destination (first x=0, last x=length).
pub fn line_table(table: &mut [f32], points: &[(usize, f32)]) -> Option<()> {
    if !length_ok(table)
        || !(2..=65_536).contains(&points.len())
        || points.first()?.0 != 0
        || points.last()?.0 != table.len()
        || points.iter().any(|(_, y)| !(-16.0..=16.0).contains(y))
        || points.windows(2).any(|p| matches!(p, [a, b] if a.0 >= b.0))
    {
        return None;
    }
    for pair in points.windows(2) {
        let [(x0, y0), (x1, y1)] = pair else {
            return None;
        };
        let segment = table.get_mut(*x0..*x1)?;
        let denom = segment.len().saturating_sub(1).max(1) as f64;
        for (i, value) in segment.iter_mut().enumerate() {
            *value = (f64::from(*y0) + (f64::from(*y1) - f64::from(*y0)) * i as f64 / denom) as f32;
        }
    }
    Some(())
}
