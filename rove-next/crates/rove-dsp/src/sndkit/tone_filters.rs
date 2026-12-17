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

//! sndkit dsp/valp1.org and dsp/shelf.org.
//! Source revision f85a5437de51a6f142e4e0c637e7b28aa770c11a.
//! TPT one-pole (Zavalishin) and RBJ shelf equations; control preparation
//! uses the existing ROVE sine table and stable biquad coefficient check.

use crate::biquad::Coefficients;
use crate::plaits::sine::sine_no_wrap;

/// Topology-preserving one-pole low-pass with prewarped coefficient g.
pub struct OnePole {
    gain: f64,
    state: f64,
}

impl OnePole {
    pub fn new(g: f64) -> Option<Self> {
        if !(0.000_001..=32.0).contains(&g) {
            return None;
        }
        Some(Self {
            gain: g / (1.0 + g),
            state: 0.0,
        })
    }

    /// Compute the prewarp off the callback at a supported sample rate.
    pub fn prepare(sample_rate: u32, cutoff: f32) -> Option<Self> {
        let phase = normalized(sample_rate, cutoff)? * 0.5;
        let sine = f64::from(sine_no_wrap(phase)?);
        let cosine = f64::from(sine_no_wrap(phase + 0.25)?);
        Self::new(sine / cosine)
    }

    pub fn set_prewarp(&mut self, g: f64) -> bool {
        if !(0.000_001..=32.0).contains(&g) {
            return false;
        }
        self.gain = g / (1.0 + g);
        true
    }

    pub fn reset(&mut self) {
        self.state = 0.0;
    }

    pub fn tick(&mut self, input: f32) -> f32 {
        let input = f64::from(crate::finite_sample(input));
        let v = (input - self.state) * self.gain;
        let output = v + self.state;
        let next = output + v;
        self.state = if next.abs() >= f64::from(f32::MIN_POSITIVE) && next.is_finite() {
            next
        } else {
            0.0
        };
        crate::finite_sample(output as f32)
    }
}

fn normalized(sample_rate: u32, cutoff: f32) -> Option<f32> {
    if !(8000..=192000).contains(&sample_rate)
        || !(20.0..=0.45 * sample_rate as f32).contains(&cutoff)
    {
        return None;
    }
    Some(cutoff / sample_rate as f32)
}

// Positive bounded inputs only, on the control plane. Fixed Newton iterations
// avoid platform libm and provide ample precision for the shelf coefficient range.
fn root(value: f64) -> f64 {
    let mut estimate = value.max(1.0);
    for _ in 0..12 {
        estimate = 0.5 * (estimate + value / estimate);
    }
    estimate
}

/// The argument a is the square root of the desired linear shelf gain:
/// a=2 gives +12.04 dB, a=0.5 gives -12.04 dB. Slope is 0.1..=1.
pub fn low_shelf(sample_rate: u32, cutoff: f32, a: f64, slope: f64) -> Option<Coefficients> {
    shelf(sample_rate, cutoff, a, slope, false)
}

/// High-frequency counterpart of low_shelf, using the same parameters.
pub fn high_shelf(sample_rate: u32, cutoff: f32, a: f64, slope: f64) -> Option<Coefficients> {
    shelf(sample_rate, cutoff, a, slope, true)
}

fn shelf(sample_rate: u32, cutoff: f32, a: f64, slope: f64, high: bool) -> Option<Coefficients> {
    let phase = normalized(sample_rate, cutoff)?;
    if !(0.5..=2.0).contains(&a) || !(0.1..=1.0).contains(&slope) {
        return None;
    }
    if a == 1.0 {
        return Some(Coefficients::IDENTITY);
    }
    let half_sine = f64::from(sine_no_wrap(phase * 0.5)?);
    let cosine = 1.0 - 2.0 * half_sine * half_sine;
    let sine = f64::from(sine_no_wrap(phase)?);
    let k = sine * root(a * ((a + 1.0 / a) * (1.0 / slope - 1.0) + 2.0));
    let plus = a + 1.0;
    let minus = a - 1.0;
    let (b0, b1, b2, a0, a1, a2) = if high {
        (
            a * (plus + minus * cosine + k),
            -2.0 * a * (minus + plus * cosine),
            a * (plus + minus * cosine - k),
            plus - minus * cosine + k,
            2.0 * (minus - plus * cosine),
            plus - minus * cosine - k,
        )
    } else {
        (
            a * (plus - minus * cosine + k),
            2.0 * a * (minus - plus * cosine),
            a * (plus - minus * cosine - k),
            plus + minus * cosine + k,
            -2.0 * (minus + plus * cosine),
            plus + minus * cosine - k,
        )
    };
    Coefficients::new([b0 / a0, b1 / a0, b2 / a0], [a1 / a0, a2 / a0])
}
