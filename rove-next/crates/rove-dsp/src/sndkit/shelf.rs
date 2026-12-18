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

//! sndkit shelf.org, pinned f85a5437de51a6f142e4e0c637e7b28aa770c11a.
//! Coefficient preparation for high/low shelf biquads, using shared ROVE LUTs.

use crate::biquad::Coefficients;
use crate::plaits::sine::sine_no_wrap;
use crate::stmlib::units::semitones_to_ratio;

#[derive(Clone, Copy)]
pub enum ShelfKind {
    Low,
    High,
}

fn positive_sqrt(x: f64) -> f64 {
    let (mut low, mut high) = (0.0, x.max(1.0));
    for _ in 0..40 {
        let middle = (low + high) * 0.5;
        if middle * middle <= x {
            low = middle;
        } else {
            high = middle;
        }
    }
    (low + high) * 0.5
}

/// Return Jury-checked coefficients for a shared Biquad. Gain in dB,
/// frequency in cycles/sample, slope in 0.25..=1 to keep the radicand real.
/// Preparation only; callers handle smooth coefficient transitions.
pub fn shelf_coefficients(
    kind: ShelfKind,
    frequency: f32,
    gain_db: f32,
    slope: f32,
) -> Option<Coefficients> {
    if !(0.001..=0.45).contains(&frequency)
        || !(-24.0..=24.0).contains(&gain_db)
        || !(0.25..=1.0).contains(&slope)
    {
        return None;
    }
    if gain_db == 0.0 {
        return Some(Coefficients::IDENTITY);
    }
    let a = f64::from(semitones_to_ratio(gain_db * 0.99657845)?);
    let s = f64::from(sine_no_wrap(frequency)?);
    let c = f64::from(sine_no_wrap(frequency + 0.25)?);
    let alpha = s * 0.5 * positive_sqrt((a + 1.0 / a) * (1.0 / f64::from(slope) - 1.0) + 2.0);
    let k = positive_sqrt(a) * alpha * 2.0;
    let plus = a + 1.0;
    let minus = a - 1.0;
    let (b0, b1, b2, a0, a1, a2) = match kind {
        ShelfKind::Low => (
            a * (plus - minus * c + k),
            2.0 * a * (minus - plus * c),
            a * (plus - minus * c - k),
            plus + minus * c + k,
            -2.0 * (minus + plus * c),
            plus + minus * c - k,
        ),
        ShelfKind::High => (
            a * (plus + minus * c + k),
            -2.0 * a * (minus + plus * c),
            a * (plus + minus * c - k),
            plus - minus * c + k,
            2.0 * (minus - plus * c),
            plus - minus * c - k,
        ),
    };
    Coefficients::new([b0 / a0, b1 / a0, b2 / a0], [a1 / a0, a2 / a0])
}
