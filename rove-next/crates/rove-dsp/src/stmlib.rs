// Copyright 2012, 2014, 2015, 2017, 2019 Emilie Gillet.
// Rust adaptations for SZYK ROVE; original MIT notice retained.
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

//! Shared, safe Rust ports of stmlib sample-domain primitives.
//! Upstream revision: e3bd7c9cc00e4364166f9905c0509b6ffd0535ec.
//! Each instance owns its state. Invalid control values never mutate state.

pub mod delay_line;
pub mod filter;
pub mod units;
pub mod util;

/// Original stmlib LCG, with explicit per-instance rather than global state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Random {
    state: u32,
}

impl Default for Random {
    fn default() -> Self {
        Self::new(0x21)
    }
}

impl Random {
    pub const fn new(seed: u32) -> Self {
        Self { state: seed }
    }

    pub const fn state(&self) -> u32 {
        self.state
    }

    pub fn word(&mut self) -> u32 {
        self.state = self
            .state
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        self.state
    }

    pub fn sample(&mut self) -> i16 {
        (self.word() >> 16) as i16
    }

    /// Retains the upstream f32 conversion (may round to 1.0).
    pub fn unit(&mut self) -> f32 {
        self.word() as f32 / 4_294_967_296.0
    }
}

/// Values preserve the upstream gate flag bit encoding.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Gate {
    #[default]
    Low = 0,
    High = 1,
    Rising = 3,
    Falling = 4,
}

impl Gate {
    pub fn tick(&mut self, current: bool) -> Self {
        let previous = matches!(self, Self::High | Self::Rising);
        *self = match (previous, current) {
            (false, false) => Self::Low,
            (false, true) => Self::Rising,
            (true, false) => Self::Falling,
            (true, true) => Self::High,
        };
        *self
    }
}

/// stmlib HysteresisQuantizer2, with validated normalized input and
/// a bounded configuration. Supports both endpoint and bin-centered modes.
#[derive(Clone, Copy, Debug)]
pub struct Quantizer {
    steps: u16,
    hysteresis: f32,
    scale: f32,
    offset: f32,
    value: u16,
}

impl Quantizer {
    pub fn new(steps: u16, hysteresis: f32, symmetric: bool) -> Option<Self> {
        if steps == 0 || !(0.0..=0.5).contains(&hysteresis) {
            return None;
        }
        Some(Self {
            steps,
            hysteresis,
            scale: f32::from(if symmetric { steps - 1 } else { steps }),
            offset: if symmetric { 0.0 } else { -0.5 },
            value: 0,
        })
    }

    pub fn value(&self) -> u16 {
        self.value
    }

    pub fn reset(&mut self) {
        self.value = 0;
    }

    pub fn process(&mut self, base: i32, input: f32) -> Option<u16> {
        if !(0.0..=1.0).contains(&input) {
            return None;
        }
        let v = input * self.scale + self.offset + base as f32;
        let h = if v > f32::from(self.value) {
            -self.hysteresis
        } else {
            self.hysteresis
        };
        self.value = ((v + h + 0.5) as i32).clamp(0, i32::from(self.steps - 1)) as u16;
        Some(self.value)
    }
}

/// Upstream deadband filter for control signals.
#[derive(Clone, Copy, Debug)]
pub struct HysteresisFilter {
    value: f32,
    threshold: f32,
}

impl HysteresisFilter {
    pub fn new(threshold: f32) -> Option<Self> {
        if !threshold.is_finite() || threshold < 0.0 {
            return None;
        }
        Some(Self {
            value: 0.0,
            threshold,
        })
    }

    /// Update the deadband while retaining its current output value.
    pub fn set_threshold(&mut self, threshold: f32) -> bool {
        if !threshold.is_finite() || threshold < 0.0 {
            return false;
        }
        self.threshold = threshold;
        true
    }

    pub fn value(&self) -> f32 {
        self.value
    }

    pub fn process(&mut self, value: f32) -> Option<f32> {
        if !value.is_finite() {
            return None;
        }
        let error = value - self.value;
        if self.threshold == 0.0 {
            self.value = value;
        } else if error > self.threshold {
            self.value = value - self.threshold;
        } else if error < -self.threshold {
            self.value = value + self.threshold;
        }
        Some(self.value)
    }
}

/// Polynomial band-limited step corrections (this sample, next sample).
pub fn blep(t: f32) -> Option<(f32, f32)> {
    if !(0.0..=1.0).contains(&t) {
        return None;
    }
    let next = 1.0 - t;
    Some((0.5 * t * t, -0.5 * next * next))
}

fn next_integrated(t: f32) -> f32 {
    let t1 = 0.5 * t;
    let t2 = t1 * t1;
    let t4 = t2 * t2;
    0.1875 - t1 + 1.5 * t2 - t4
}

/// Integrated BLEP corrections for slope discontinuities.
pub fn integrated_blep(t: f32) -> Option<(f32, f32)> {
    if !(0.0..=1.0).contains(&t) {
        return None;
    }
    Some((next_integrated(1.0 - t), next_integrated(t)))
}

/// Upstream additive interpolation, with explicit block lifetime instead
/// of a destructor writing through a pointer. Does not snap the final value.
#[derive(Clone, Copy, Debug)]
pub struct Interpolator {
    value: f32,
    increment: f32,
    remaining: u32,
}

impl Interpolator {
    pub fn new(start: f32, target: f32, frames: u32) -> Option<Self> {
        if !start.is_finite() || !target.is_finite() || frames == 0 {
            return None;
        }
        let increment = (target - start) / frames as f32;
        if !increment.is_finite() {
            return None;
        }
        Some(Self {
            value: start,
            increment,
            remaining: frames,
        })
    }

    pub fn advance(&mut self) -> Option<f32> {
        if self.remaining == 0 {
            return None;
        }
        let next = self.value + self.increment;
        if !next.is_finite() {
            return None;
        }
        self.value = next;
        self.remaining -= 1;
        Some(next)
    }

    pub fn value(&self) -> f32 {
        self.value
    }

    pub fn subsample(&self, t: f32) -> Option<f32> {
        if self.remaining == 0 || !(0.0..=1.0).contains(&t) {
            return None;
        }
        let value = self.value + self.increment * t;
        value.is_finite().then_some(value)
    }
}

/// Four-point cubic Hermite interpolation in upstream f32 operation order.
/// The central samples are x0 and x1; fraction is in [0, 1].
pub fn hermite(samples: [f32; 4], fraction: f32) -> Option<f32> {
    if !(0.0..=1.0).contains(&fraction) || !samples.iter().all(|x| x.is_finite()) {
        return None;
    }
    let [xm1, x0, x1, x2] = samples;
    let c = (x1 - xm1) * 0.5;
    let v = x0 - x1;
    let w = c + v;
    let a = w + v + (x2 - x0) * 0.5;
    let b_neg = w + a;
    let result = (((a * fraction) - b_neg) * fraction + c) * fraction + x0;
    result.is_finite().then_some(result)
}

/// Sample-index coordinates, not normalized phase. The caller supplies
/// a preceding guard sample and two following samples for every legal cell.
pub fn hermite_lut(table: &[f32], position: f32) -> Option<f32> {
    if !position.is_finite() || position < 1.0 || position >= table.len() as f32 {
        return None;
    }
    let index = position as usize;
    let fraction = position - index as f32;
    hermite(
        [
            *table.get(index.checked_sub(1)?)?,
            *table.get(index)?,
            *table.get(index.checked_add(1)?)?,
            *table.get(index.checked_add(2)?)?,
        ],
        fraction,
    )
}

#[cfg(test)]
mod threshold_tests {
    use super::HysteresisFilter;

    #[test]
    fn live_threshold_preserves_state_and_rejects_invalid_values() -> Result<(), &'static str> {
        let mut filter = HysteresisFilter::new(0.125).ok_or("filter")?;
        assert_eq!(filter.process(0.5), Some(0.375));
        assert!(!filter.set_threshold(f32::NAN));
        assert!(!filter.set_threshold(-1.0));
        assert_eq!(filter.process(0.5), Some(0.375));
        assert!(filter.set_threshold(0.25));
        assert_eq!(filter.value(), 0.375);
        assert_eq!(filter.process(0.5), Some(0.375));
        assert!(filter.set_threshold(0.0));
        assert_eq!(filter.process(0.5), Some(0.5));
        Ok(())
    }
}
