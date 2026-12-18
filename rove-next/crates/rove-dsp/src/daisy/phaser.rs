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

//! Adapted single-engine DaisySP Source/Effects/phaser.cpp.
//! Pinned revision 2c72eaf9eac5fc0dca1919d65d606da907832618.
//! Triangle-modulated integer allpass delay. Not the parallel
//! multi-engine wrapper; changing integer taps can introduce artifacts.

use crate::{delay::DelayCursor, finite_sample};

#[derive(Clone, Copy, Debug)]
pub struct PhaserControl {
    rate: f64,
    frequency: f64,
    depth: f64,
    step: f64,
    feedback: f32,
    slew: f64,
    mix: f32,
}

impl PhaserControl {
    pub fn new(
        sample_rate: u32,
        frequency: f64,
        depth: f64,
        lfo_hz: f64,
        feedback: f32,
        slew: f64,
        mix: f32,
    ) -> Option<Self> {
        if !(8000..=192000).contains(&sample_rate)
            || !(20.0..=f64::from(sample_rate) * 0.25).contains(&frequency)
            || !(0.0..=0.95).contains(&depth)
            || !(0.0..=20.0).contains(&lfo_hz)
            || !(-0.75..=0.75).contains(&feedback)
            || !(0.000001..=1.0).contains(&slew)
            || !(0.0..=1.0).contains(&mix)
        {
            return None;
        }
        let rate = f64::from(sample_rate);
        Some(Self {
            rate,
            frequency,
            depth,
            step: 4.0 * lfo_hz / rate,
            feedback,
            slew,
            mix,
        })
    }

    fn delay(self, phase: f64) -> f64 {
        self.rate / (30.0 + self.frequency * (1.0 + self.depth * phase))
    }
}

/// A single swept allpass stage, with a damped delay target and
/// delayed feedback. Feedback excitation and state writes are
/// bounded by explicit saturation at the stage boundary.
pub struct PhaserEngine<M> {
    memory: M,
    cursor: DelayCursor,
    control: PhaserControl,
    phase: f64,
    direction: f64,
    delay: f64,
    previous: f32,
}

impl<M: AsRef<[f32]> + AsMut<[f32]>> PhaserEngine<M> {
    pub fn new(mut memory: M, control: PhaserControl) -> Option<Self> {
        if !(2..=16384).contains(&memory.as_ref().len())
            || control.delay(-1.0) > memory.as_ref().len() as f64
        {
            return None;
        }
        memory.as_mut().fill(0.0);
        Some(Self {
            memory,
            cursor: DelayCursor::default(),
            control,
            phase: 0.0,
            direction: 1.0,
            delay: control.delay(0.0),
            previous: 0.0,
        })
    }

    pub fn reset(&mut self) {
        self.cursor.reset(self.memory.as_mut());
        self.phase = 0.0;
        self.direction = 1.0;
        self.delay = self.control.delay(0.0);
        self.previous = 0.0;
    }

    /// Retain the allpass state and LFO phase across validated changes.
    pub fn configure(&mut self, control: PhaserControl) -> bool {
        if control.delay(-1.0) > self.memory.as_ref().len() as f64 {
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
        self.delay += c.slew * (c.delay(self.phase) - self.delay);
        let tap = (self.delay as usize).clamp(1, self.memory.as_ref().len());
        let dry = finite_sample(input).clamp(-1.0, 1.0);
        let excitation = (dry + c.feedback * self.previous).clamp(-1.0, 1.0);
        let delayed = self.cursor.read(self.memory.as_ref(), tap)?;
        let write = (excitation + 0.3 * delayed).clamp(-2.0, 2.0);
        self.cursor.write_sample(self.memory.as_mut(), write)?;
        self.previous = finite_sample(delayed - 0.3 * write);
        Some(finite_sample((1.0 - c.mix) * dry + c.mix * self.previous))
    }
}

/// Borrowed-storage compatibility alias for existing callers.
pub type Phaser<'a> = PhaserEngine<&'a mut [f32]>;

#[cfg(test)]
mod tests {
    use super::{Phaser, PhaserControl};

    #[test]
    fn static_allpass_impulse_energy() -> Result<(), &'static str> {
        let c = PhaserControl::new(48000, 2970.0, 0.0, 0.0, 0.0, 1.0, 1.0).ok_or("control")?;
        let mut memory = [0.0; 32];
        let mut phaser = Phaser::new(&mut memory, c).ok_or("phaser")?;
        let mut energy = 0.0;
        for n in 0..4096 {
            let x = phaser.tick(if n == 0 { 1.0 } else { 0.0 }).ok_or("tick")?;
            energy += f64::from(x) * f64::from(x);
            if n == 0 {
                assert!((x + 0.3).abs() < 1e-6);
            }
            if n == 16 {
                assert!((x - 0.91).abs() < 1e-6);
            }
        }
        assert!((energy - 1.0).abs() < 1e-6);
        phaser.reset();
        assert_eq!(phaser.tick(0.0), Some(0.0));
        Ok(())
    }

    #[test]
    fn sweep_remains_finite_and_rejects_small_memory() -> Result<(), &'static str> {
        let c = PhaserControl::new(48000, 1000.0, 0.9, 20.0, 0.75, 0.1, 0.5).ok_or("control")?;
        assert!(Phaser::new(&mut [0.0; 4], c).is_none());
        let mut memory = [0.0; 512];
        let mut phaser = Phaser::new(&mut memory, c).ok_or("phaser")?;
        for n in 0..32768 {
            let x = if n % 17 < 8 { 1.0 } else { -1.0 };
            let y = phaser.tick(x).ok_or("tick")?;
            assert!(y.is_finite() && y.abs() <= 2.6);
        }
        Ok(())
    }
}
