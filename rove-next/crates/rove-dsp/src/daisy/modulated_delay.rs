// DaisySP, copyright (c) 2020 Electrosmith, Corp.
//
// Published under the MIT license:
//
// Permission is hereby granted, free of charge, to any person obtaining a copy
// of this software and associated documentation files (the "Software"), to deal
// in the Software without restriction, including without limitation the rights
// to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
// copies of the Software, and to permit persons to whom the Software is
// furnished to do so, subject to the following conditions:
//
// The above copyright notice and this permission notice shall be included in all
// copies or substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
// AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
// OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
// SOFTWARE.

//! Adapted DaisySP Source/Effects/flanger.cpp and chorus.cpp.
//! Pinned revision 2c72eaf9eac5fc0dca1919d65d606da907832618.
//! Triangle-modulated fractional feedback delay with bounded controls.

use crate::{delay::DelayCursor, finite_sample};

#[derive(Clone, Copy, Debug)]
pub struct Sweep {
    base: f64,
    depth: f64,
    step: f64,
    feedback: f32,
    mix: f32,
}

impl Sweep {
    /// Base is delay in samples before the causal one-sample offset.
    /// Rate is LFO cycles/sample; depth is a fraction of base delay.
    pub fn new(base: f64, depth: f64, rate: f64, feedback: f32, mix: f32) -> Option<Self> {
        if !(0.1..=8192.0).contains(&base)
            || !(0.0..=0.93).contains(&depth)
            || !(0.0..=0.01).contains(&rate)
            || !(-0.97..=0.97).contains(&feedback)
            || !(0.0..=1.0).contains(&mix)
        {
            return None;
        }
        Some(Self {
            base,
            depth: base * depth,
            step: 4.0 * rate,
            feedback,
            mix,
        })
    }

    fn fits(self, length: usize) -> bool {
        1.0 + self.base + self.depth <= length as f64
    }
}

/// Caller-owned modulated delay. The original positive feedback
/// recurrence is extended to allow negative feedback.
pub struct FlangerEngine<M> {
    memory: M,
    cursor: DelayCursor,
    control: Sweep,
    phase: f64,
    direction: f64,
}

impl<M: AsRef<[f32]> + AsMut<[f32]>> FlangerEngine<M> {
    pub fn new(mut memory: M, control: Sweep) -> Option<Self> {
        if !(2..=16384).contains(&memory.as_ref().len()) || !control.fits(memory.as_ref().len()) {
            return None;
        }
        memory.as_mut().fill(0.0);
        Some(Self {
            memory,
            cursor: DelayCursor::default(),
            control,
            phase: 0.0,
            direction: 1.0,
        })
    }

    pub fn reset(&mut self) {
        self.cursor.reset(self.memory.as_mut());
        self.phase = 0.0;
        self.direction = 1.0;
    }

    /// Retains LFO phase. Smooth delay changes at the host boundary.
    pub fn configure(&mut self, control: Sweep) -> bool {
        if !control.fits(self.memory.as_ref().len()) {
            return false;
        }
        self.control = control;
        true
    }

    pub fn tick(&mut self, input: f32) -> Option<f32> {
        let c = self.control;
        self.phase += self.direction * c.step;
        if self.phase > 1.0 {
            self.phase = 2.0 - self.phase;
            self.direction = -1.0;
        } else if self.phase < -1.0 {
            self.phase = -2.0 - self.phase;
            self.direction = 1.0;
        }
        let delay = 1.0 + c.base + self.phase * c.depth;
        let dry = finite_sample(input).clamp(-1.0, 1.0);
        let wet = self
            .cursor
            .tick(self.memory.as_mut(), dry, delay, c.feedback)?;
        Some(finite_sample((1.0 - c.mix) * dry + c.mix * wet))
    }
}

/// Borrowed-storage compatibility alias for existing callers.
pub type Flanger<'a> = FlangerEngine<&'a mut [f32]>;

/// Two independent modulated-delay engines and linear stereo panning.
/// Uses the DaisySP chorus mixing convention with a factor of one half.
/// Both engines receive mono excitation. Output can exceed unity.
pub struct StereoChorus<'a> {
    left: Flanger<'a>,
    right: Flanger<'a>,
    pan: [f32; 2],
}

impl<'a> StereoChorus<'a> {
    pub fn new(left: Flanger<'a>, right: Flanger<'a>, pan: [f32; 2]) -> Option<Self> {
        if pan.iter().any(|v| !(0.0..=1.0).contains(v)) {
            return None;
        }
        Some(Self { left, right, pan })
    }

    pub fn reset(&mut self) {
        self.left.reset();
        self.right.reset();
    }

    pub fn tick(&mut self, input: f32) -> Option<[f32; 2]> {
        let a = self.left.tick(input)?;
        let b = self.right.tick(input)?;
        let [p, q] = self.pan;
        Some([
            finite_sample(0.5 * (a * (1.0 - p) + b * (1.0 - q))),
            finite_sample(0.5 * (a * p + b * q)),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::{Flanger, StereoChorus, Sweep};

    #[test]
    fn static_delay_feedback_and_reset() -> Result<(), &'static str> {
        let mut memory = [0.0; 16];
        let control = Sweep::new(3.0, 0.0, 0.0, 0.5, 1.0).ok_or("control")?;
        let mut effect = Flanger::new(&mut memory, control).ok_or("flanger")?;
        for n in 0..32 {
            let wet = effect.tick(if n == 0 { 1.0 } else { 0.0 }).ok_or("tick")?;
            let expected = if n > 0 && n % 4 == 0 {
                let mut value = 1.0;
                for _ in 1..n / 4 {
                    value *= 0.5;
                }
                value
            } else {
                0.0
            };
            assert_eq!(wet, expected);
        }
        effect.reset();
        assert_eq!(effect.tick(0.0), Some(0.0));
        assert!(Sweep::new(3.0, 1.0, 0.0, 0.0, 1.0).is_none());
        Ok(())
    }

    #[test]
    fn stereo_panning_and_dry_mix() -> Result<(), &'static str> {
        let (mut a, mut b) = ([0.0; 16], [0.0; 16]);
        let control = Sweep::new(3.0, 0.5, 0.01, 0.0, 0.0).ok_or("control")?;
        let left = Flanger::new(&mut a, control).ok_or("left")?;
        let right = Flanger::new(&mut b, control).ok_or("right")?;
        let mut chorus = StereoChorus::new(left, right, [0.0, 1.0]).ok_or("chorus")?;
        for _ in 0..4096 {
            assert_eq!(chorus.tick(0.5), Some([0.25, 0.25]));
        }
        Ok(())
    }
}
