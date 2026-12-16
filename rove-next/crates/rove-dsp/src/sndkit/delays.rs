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

//! sndkit chorus.org and vardelay.org adaptations at f85a5437de51a6f142e4e0c637e7b28aa770c11a.
//! Shared causal delay storage; no allocator. MultiTap is an original ROVE utility.
use crate::{delay::DelayCursor, finite_sample, plaits::sine::sine_no_wrap};

#[derive(Clone, Copy, Debug)]
pub struct ChorusControl {
    base: f64,
    depth: f64,
    increment: f64,
    pole: f32,
    mix: f32,
}

impl ChorusControl {
    /// Delays in samples, LFO increment in cycles/sample, lowpass pole in [0,1).
    pub fn new(base: f64, depth: f64, increment: f64, pole: f32, mix: f32) -> Option<Self> {
        if !(1.0..=1_000_000.0).contains(&base)
            || !(0.0..=base - 1.0).contains(&depth)
            || !(0.0..=0.01).contains(&increment)
            || !(0.0..1.0).contains(&pole)
            || !(0.0..=1.0).contains(&mix)
        {
            return None;
        }
        Some(Self {
            base,
            depth,
            increment,
            pole,
            mix,
        })
    }
}

/// Mono modulated delay, with sine lookup, linear interpolation and a
/// wet lowpass. Unlike the source, it does not use a magic-circle LFO
/// or recursive allpass interpolation. Keep the same initialized storage.
#[derive(Default)]
pub struct Chorus {
    cursor: DelayCursor,
    phase: f64,
    low: f32,
}

impl Chorus {
    pub fn reset(&mut self, storage: &mut [f32]) {
        self.cursor.reset(storage);
        self.phase = 0.0;
        self.low = 0.0;
    }

    pub fn tick(&mut self, storage: &mut [f32], input: f32, control: ChorusControl) -> Option<f32> {
        if control.base + control.depth > storage.len() as f64 {
            return None;
        }
        let sine = f64::from(sine_no_wrap(self.phase as f32)?);
        let delay = control.base + control.depth * sine.clamp(-1.0, 1.0);
        let dry = finite_sample(input).clamp(-1.0, 1.0);
        let wet = self.cursor.tick(storage, dry, delay, 0.0)?;
        self.low = finite_sample(self.low * control.pole + wet * (1.0 - control.pole));
        self.phase += control.increment;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        Some(finite_sample(dry + (self.low - dry) * control.mix))
    }
}

/// A measured external clock controls a feedback delay. The first pulse
/// establishes an origin; the second measures an interval in samples.
/// A missing clock holds the last valid target rather than clearing audio.
pub struct ClockDelay {
    cursor: DelayCursor,
    capacity: usize,
    elapsed: usize,
    seen: bool,
    delay: f64,
    target: f64,
}

impl ClockDelay {
    pub fn new(storage: &mut [f32], initial: usize) -> Option<Self> {
        if initial == 0 || initial > storage.len() || storage.len() > 1_000_000 {
            return None;
        }
        storage.fill(0.0);
        Some(Self {
            cursor: DelayCursor::default(),
            capacity: storage.len(),
            elapsed: 0,
            seen: false,
            delay: initial as f64,
            target: initial as f64,
        })
    }

    pub fn target(&self) -> f64 {
        self.target
    }

    /// Division/multiple is numerator/denominator. Slew is maximum delay
    /// movement per audio sample; 0 holds the read position's delay.
    pub fn tick(
        &mut self,
        storage: &mut [f32],
        input: f32,
        pulse: bool,
        ratio: f64,
        slew: f64,
        feedback: f32,
    ) -> Option<f32> {
        if storage.len() != self.capacity
            || !(0.0625..=16.0).contains(&ratio)
            || !(0.0..=1.0).contains(&slew)
            || !(-0.99..=0.99).contains(&feedback)
        {
            return None;
        }
        if self.seen {
            self.elapsed = self.elapsed.saturating_add(1);
        }
        if pulse {
            if self.seen {
                self.target = (self.elapsed as f64 * ratio).clamp(1.0, self.capacity as f64);
            }
            self.seen = true;
            self.elapsed = 0;
        }
        self.delay += (self.target - self.delay).clamp(-slew, slew);
        self.cursor.tick(
            storage,
            finite_sample(input).clamp(-1.0, 1.0),
            self.delay,
            feedback,
        )
    }
}

/// Integer stereo delay tap. Gains may be negative for phase-inverted taps.
#[derive(Clone, Copy)]
pub struct Tap {
    delay: usize,
    left: f32,
    right: f32,
}

impl Tap {
    pub fn new(delay: usize, left: f32, right: f32) -> Option<Self> {
        if delay == 0 || !(-1.0..=1.0).contains(&left) || !(-1.0..=1.0).contains(&right) {
            return None;
        }
        Some(Self { delay, left, right })
    }
}

/// Feedforward stereo multi-tap delay with one mono ring buffer and fixed
/// tap capacity. No feedback loop; output normalized by total tap count.
pub struct MultiTap<const N: usize> {
    cursor: DelayCursor,
    capacity: usize,
    taps: [Tap; N],
}

impl<const N: usize> MultiTap<N> {
    pub fn new(storage: &mut [f32], taps: [Tap; N]) -> Option<Self> {
        if N == 0 || N > 64 || taps.iter().any(|tap| tap.delay > storage.len()) {
            return None;
        }
        storage.fill(0.0);
        Some(Self {
            cursor: DelayCursor::default(),
            capacity: storage.len(),
            taps,
        })
    }

    pub fn tick(&mut self, storage: &mut [f32], input: f32) -> Option<[f32; 2]> {
        if storage.len() != self.capacity {
            return None;
        }
        let mut l = 0.0_f64;
        let mut r = 0.0_f64;
        for tap in &self.taps {
            let wet = f64::from(self.cursor.read(storage, tap.delay)?.clamp(-1.0, 1.0));
            l += wet * f64::from(tap.left);
            r += wet * f64::from(tap.right);
        }
        self.cursor
            .write_sample(storage, finite_sample(input).clamp(-1.0, 1.0))?;
        Some([(l / N as f64) as f32, (r / N as f64) as f32])
    }
}

#[cfg(test)]
mod tests {
    use super::{Chorus, ChorusControl, ClockDelay, MultiTap, Tap};

    #[test]
    fn chorus_zero_depth_is_causal() -> Result<(), &'static str> {
        let control = ChorusControl::new(4.0, 0.0, 0.001, 0.0, 1.0).ok_or("control")?;
        let mut memory = [0.0; 16];
        let mut chorus = Chorus::default();
        for n in 0..32 {
            let output = chorus.tick(&mut memory, if n == 0 { 1.0 } else { 0.0 }, control);
            assert_eq!(output, Some(if n == 4 { 1.0 } else { 0.0 }));
        }
        assert!(ChorusControl::new(4.0, 4.0, 0.001, 0.0, 1.0).is_none());
        Ok(())
    }

    #[test]
    fn clock_delay_measures_and_holds_target() -> Result<(), &'static str> {
        let mut memory = [0.0; 128];
        let mut delay = ClockDelay::new(&mut memory, 16).ok_or("delay")?;
        for n in 0..100 {
            delay
                .tick(&mut memory, 0.0, n == 0 || n == 40, 0.5, 1.0, 0.0)
                .ok_or("tick")?;
            assert_eq!(delay.target(), if n < 40 { 16.0 } else { 20.0 });
        }
        assert!(delay
            .tick(&mut memory, 1.0, true, f64::NAN, 1.0, 0.0)
            .is_none());
        assert_eq!(delay.target(), 20.0);
        Ok(())
    }

    #[test]
    fn stereo_taps_preserve_timing_and_pan() -> Result<(), &'static str> {
        let mut memory = [0.0; 16];
        let taps = [
            Tap::new(3, 1.0, 0.0).ok_or("tap")?,
            Tap::new(7, 0.0, -1.0).ok_or("tap")?,
        ];
        let mut delay = MultiTap::new(&mut memory, taps).ok_or("delay")?;
        for n in 0..32 {
            let output = delay.tick(&mut memory, if n == 0 { 1.0 } else { 0.0 });
            let expected = match n {
                3 => [0.5, 0.0],
                7 => [0.0, -0.5],
                _ => [0.0; 2],
            };
            assert_eq!(output, Some(expected));
        }
        Ok(())
    }
}
