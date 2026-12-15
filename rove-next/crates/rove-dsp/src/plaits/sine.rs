// Copyright 2016 Emilie Gillet.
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
//! Pinned eurorack f4cfa7697095a28d292bff758beb51deb49b5a86.
//! plaits/dsp/oscillator/sine_oscillator.h and plaits/resources.cc.
//! Per-sample API; upstream block interpolation is the caller's responsibility.

mod table;

fn interpolate(position: f32) -> Option<f32> {
    let i = position as usize;
    let a = f32::from_bits(*table::SINE.get(i)?);
    let b = f32::from_bits(*table::SINE.get(i.checked_add(1)?)?);
    Some(a + (b - a) * (position - i as f32))
}

/// Nonnegative phase, wrapped as in upstream Sine.
pub fn sine(phase: f32) -> Option<f32> {
    if !phase.is_finite() || !(0.0..2_147_483_648.0).contains(&phase) {
        return None;
    }
    interpolate((phase - (phase as i32) as f32) * 512.0)
}

/// Direct quadrature-capable lookup within the upstream guard range.
pub fn sine_no_wrap(phase: f32) -> Option<f32> {
    if !(0.0..1.25).contains(&phase) {
        return None;
    }
    interpolate(phase * 512.0)
}

pub fn sine_raw(phase: u32) -> f32 {
    table::SINE
        .get((phase >> 23) as usize)
        .map_or(0.0, |&bits| f32::from_bits(bits))
}

/// Fixed-point phase modulation with the upstream 32-cycle index limit.
/// The upper endpoint wraps explicitly rather than casting 2^32 to u32.
pub fn sine_pm(phase: u32, pm: f32) -> Option<f32> {
    if !(-32.0..=32.0).contains(&pm) {
        return None;
    }
    let offset = ((pm + 32.0) * 67_108_864.0) as u64 as u32;
    let phase = phase.wrapping_add(offset.wrapping_mul(64));
    let i = (phase >> 23) as usize;
    let fraction = (phase << 9) as f32 / 4_294_967_296.0;
    let a = f32::from_bits(*table::SINE.get(i)?);
    let b = f32::from_bits(*table::SINE.get(i.checked_add(1)?)?);
    Some(a + (b - a) * fraction)
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SineOscillator {
    phase: f32,
}

impl SineOscillator {
    pub fn phase(&self) -> f32 {
        self.phase
    }

    pub fn tick(&mut self, frequency: f32) -> Option<f32> {
        if !frequency.is_finite() || frequency < 0.0 {
            return None;
        }
        let mut phase = self.phase + frequency.min(0.5);
        if phase >= 1.0 {
            phase -= 1.0;
        }
        let sample = sine_no_wrap(phase)?;
        self.phase = phase;
        Some(sample)
    }

    /// Sine and cosine from the same advancing phase.
    pub fn quadrature(&mut self, frequency: f32, amplitude: f32) -> Option<(f32, f32)> {
        if !(-1.0..=1.0).contains(&amplitude) {
            return None;
        }
        let sample = self.tick(frequency)?;
        Some((
            amplitude * sample,
            amplitude * sine_no_wrap(self.phase + 0.25)?,
        ))
    }
}

/// Plaits magic-circle oscillator. Explicit begin_block preserves upstream
/// block-rate normalization and interpolation of epsilon and amplitude.
#[derive(Clone, Copy, Debug)]
pub struct FastSine {
    x: f32,
    y: f32,
    epsilon: f32,
    amplitude: f32,
}

impl Default for FastSine {
    fn default() -> Self {
        Self {
            x: 1.0,
            y: 0.0,
            epsilon: 0.0,
            amplitude: 0.0,
        }
    }
}

pub struct FastSineBlock<'a> {
    oscillator: &'a mut FastSine,
    epsilon: crate::stmlib::Interpolator,
    amplitude: crate::stmlib::Interpolator,
}

impl FastSine {
    pub fn begin_block(
        &mut self,
        frequency: f32,
        amplitude: f32,
        frames: u32,
    ) -> Option<FastSineBlock<'_>> {
        if !frequency.is_finite() || frequency < 0.0 || !(-1.0..=1.0).contains(&amplitude) {
            return None;
        }
        let frequency = frequency.min(0.25);
        let amplitude = amplitude * (1.0 - frequency * 4.0);
        let f_pi = frequency * core::f32::consts::PI;
        let target = f_pi * (2.0 - (2.0 * 0.96 / 6.0) * f_pi * f_pi);
        let epsilon = crate::stmlib::Interpolator::new(self.epsilon, target, frames)?;
        let amplitude = crate::stmlib::Interpolator::new(self.amplitude, amplitude, frames)?;
        let norm = self.x * self.x + self.y * self.y;
        if norm <= 0.5 || norm >= 2.0 {
            let scale = crate::stmlib::util::rsqrt_carmack(norm)?;
            self.x *= scale;
            self.y *= scale;
        }
        Some(FastSineBlock {
            oscillator: self,
            epsilon,
            amplitude,
        })
    }
}

impl FastSineBlock<'_> {
    /// Unscaled normal output and scaled quadrature. The latter can also
    /// be accumulated by the caller for the upstream additive mode.
    pub fn tick(&mut self) -> Option<(f32, (f32, f32))> {
        let e = self.epsilon.advance()?;
        let a = self.amplitude.advance()?;
        let o = &mut self.oscillator;
        o.x += e * o.y;
        o.y -= e * o.x;
        o.epsilon = e;
        o.amplitude = a;
        Some((o.x, (a * o.x, a * o.y)))
    }
}
