// Copyright 2012, 2014 Emilie Gillet.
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
//! Pinned stmlib dsp/dsp.h and dsp/rsqrt.h (e3bd7c9cc00e4364166f9905c0509b6ffd0535ec).
//! Invalid inputs are rejected rather than entering an undefined domain.

pub fn crossfade(a: f32, b: f32, fade: f32) -> Option<f32> {
    if !a.is_finite() || !b.is_finite() || !(0.0..=1.0).contains(&fade) {
        return None;
    }
    let value = a + (b - a) * fade;
    value.is_finite().then_some(value)
}

pub fn interpolate(table: &[f32], position: f32) -> Option<f32> {
    if !position.is_finite() || position < 0.0 || position >= table.len() as f32 {
        return None;
    }
    let i = position as usize;
    crossfade(
        *table.get(i)?,
        *table.get(i.checked_add(1)?)?,
        position - i as f32,
    )
}

pub fn smooth_step(value: f32) -> Option<f32> {
    (0.0..=1.0)
        .contains(&value)
        .then_some(value * value * (3.0 - 2.0 * value))
}

pub fn soft_limit(x: f32) -> Option<f32> {
    if !x.is_finite() {
        return None;
    }
    let y = x * (27.0 + x * x) / (27.0 + 9.0 * x * x);
    y.is_finite().then_some(y)
}

pub fn soft_clip(x: f32) -> Option<f32> {
    if !x.is_finite() {
        return None;
    }
    soft_limit(x.clamp(-3.0, 3.0))
}

pub fn soft_convert(x: f32) -> Option<i16> {
    Some((soft_limit(x * 0.5)? * 32768.0) as i16)
}

/// Original one-step reciprocal square root, with safe bit conversions.
pub fn rsqrt_carmack(x: f32) -> Option<f32> {
    if !x.is_normal() || x <= 0.0 {
        return None;
    }
    let y = f32::from_bits(0x5f37_59df - (x.to_bits() >> 1));
    Some(y * (1.5 - (x * 0.5 * y * y)))
}

/// Positive normal-domain square root without a platform math dependency.
pub fn positive_sqrt(x: f32) -> Option<f32> {
    if x == 0.0 {
        return Some(0.0);
    }
    let mut y = rsqrt_carmack(x)?;
    for _ in 0..2 {
        y *= 1.5 - x * 0.5 * y * y;
    }
    let result = x * y;
    result.is_finite().then_some(result)
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Smoother {
    value: f32,
}

impl Smoother {
    pub fn value(&self) -> f32 {
        self.value
    }

    pub fn slope(&mut self, input: f32, positive: f32, negative: f32) -> Option<f32> {
        if !input.is_finite()
            || !(0.0..=1.0).contains(&positive)
            || !(0.0..=1.0).contains(&negative)
        {
            return None;
        }
        let error = input - self.value;
        let coefficient = if error > 0.0 { positive } else { negative };
        self.commit(self.value + coefficient * error)
    }

    pub fn one_pole(&mut self, input: f32, coefficient: f32) -> Option<f32> {
        self.slope(input, coefficient, coefficient)
    }

    pub fn slew(&mut self, input: f32, delta: f32) -> Option<f32> {
        if !input.is_finite() || !delta.is_finite() || delta < 0.0 {
            return None;
        }
        self.commit(self.value + (input - self.value).clamp(-delta, delta))
    }

    fn commit(&mut self, next: f32) -> Option<f32> {
        if !next.is_finite() {
            return None;
        }
        self.value = next;
        Some(next)
    }
}
