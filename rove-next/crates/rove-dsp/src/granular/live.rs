//! Original ROVE rolling mono capture and live granular playback.
//! Caller-owned audio memory; fixed grain slots; no allocation or I/O.

use super::GrainControl;
use crate::finite_sample;

pub struct CaptureEngine<M> {
    memory: M,
    write: usize,
    valid: usize,
}

impl<M: AsRef<[f32]> + AsMut<[f32]>> CaptureEngine<M> {
    pub fn new(mut memory: M) -> Option<Self> {
        if !(2..=16_777_216).contains(&memory.as_ref().len()) {
            return None;
        }
        memory.as_mut().fill(0.0);
        Some(Self {
            memory,
            write: 0,
            valid: 0,
        })
    }

    pub fn len(&self) -> usize {
        self.valid
    }

    pub fn is_empty(&self) -> bool {
        self.valid == 0
    }

    pub fn capacity(&self) -> usize {
        self.memory.as_ref().len()
    }

    /// Constant-time logical reset; old samples cannot be read.
    pub fn reset(&mut self) {
        self.write = 0;
        self.valid = 0;
    }

    pub fn push(&mut self, input: f32) -> Option<()> {
        *self.memory.as_mut().get_mut(self.write)? = finite_sample(input).clamp(-1.0, 1.0);
        self.write = (self.write + 1) % self.memory.as_ref().len();
        self.valid = (self.valid + 1).min(self.memory.as_ref().len());
        Some(())
    }

    fn integer_age(&self, age: usize) -> Option<f32> {
        if age >= self.valid {
            return None;
        }
        let index =
            (self.write + self.memory.as_ref().len() - 1 - age) % self.memory.as_ref().len();
        self.memory.as_ref().get(index).copied()
    }

    /// Age zero is the most recently recorded sample. No wrapping
    /// across the oldest/newest boundary or interpolation into stale data.
    pub fn read(&self, age: f64) -> Option<f32> {
        if self.valid == 0 || !(0.0..=(self.valid - 1) as f64).contains(&age) {
            return None;
        }
        let whole = age as usize;
        let fraction = (age - whole as f64) as f32;
        let a = self.integer_age(whole)?;
        if fraction == 0.0 {
            return Some(a);
        }
        let b = self.integer_age(whole + 1)?;
        Some(finite_sample(a + (b - a) * fraction))
    }

    /// Copy the most recent output.len() samples in chronological order.
    /// Intended for offline/control-side use, not the audio callback.
    pub fn snapshot(&self, output: &mut [f32]) -> Option<()> {
        if output.len() > self.valid {
            return None;
        }
        let count = output.len();
        for (i, sample) in output.iter_mut().enumerate() {
            *sample = self.integer_age(count - 1 - i)?;
        }
        Some(())
    }
}

#[derive(Clone, Copy)]
struct LiveGrain {
    control: GrainControl,
    age: u32,
}

/// GrainControl position is interpreted as age in captured frames,
/// rather than an absolute source position. Positive increment moves
/// forward in recorded time. Capture can be frozen independently.
pub struct LivePoolEngine<M, const N: usize> {
    capture: CaptureEngine<M>,
    grains: [Option<LiveGrain>; N],
    frozen: bool,
}

impl<M: AsRef<[f32]> + AsMut<[f32]>, const N: usize> LivePoolEngine<M, N> {
    pub fn new(memory: M) -> Option<Self> {
        if !(1..=64).contains(&N) {
            return None;
        }
        Some(Self {
            capture: CaptureEngine::new(memory)?,
            grains: [None; N],
            frozen: false,
        })
    }

    pub fn capture(&self) -> &CaptureEngine<M> {
        &self.capture
    }

    pub fn set_frozen(&mut self, frozen: bool) {
        self.frozen = frozen;
    }

    pub fn reset(&mut self) {
        self.capture.reset();
        self.grains.fill(None);
        self.frozen = false;
    }

    pub fn active(&self) -> usize {
        self.grains.iter().filter(|slot| slot.is_some()).count()
    }

    /// A start outside captured history or a full pool is rejected.
    pub fn spawn(&mut self, control: GrainControl) -> bool {
        if self.capture.read(control.position).is_none() {
            return false;
        }
        if let Some(slot) = self.grains.iter_mut().find(|slot| slot.is_none()) {
            *slot = Some(LiveGrain { control, age: 0 });
            true
        } else {
            false
        }
    }

    /// Render first, then optionally record input. Grain positions advance
    /// relative to the moving capture head. A grain that outruns capture
    /// or enters overwritten history is retired, potentially clicking.
    pub fn tick(&mut self, input: f32) -> Option<[f32; 2]> {
        let mut left = 0.0_f64;
        let mut right = 0.0_f64;
        let advance = if self.frozen { 0.0 } else { 1.0 };
        for slot in &mut self.grains {
            if let Some(grain) = slot {
                let c = grain.control;
                let Some(sample) = self.capture.read(c.position) else {
                    *slot = None;
                    continue;
                };
                let phase = grain.age as f32 / (c.duration - 1) as f32;
                let window = if grain.age == 0 || grain.age == c.duration - 1 {
                    0.0
                } else {
                    c.window.gain(phase)
                };
                let value = f64::from(sample * window * c.level);
                let pan = f64::from((c.pan + 1.0) * 0.5);
                left += value * (1.0 - pan);
                right += value * pan;
                grain.age += 1;
                grain.control.position += advance - c.increment;
                if grain.age >= c.duration {
                    *slot = None;
                }
            }
        }
        if !self.frozen {
            self.capture.push(input)?;
        }
        Some([(left / N as f64) as f32, (right / N as f64) as f32])
    }
}

/// Borrowed-storage compatibility aliases for existing callers.
pub type Capture<'a> = CaptureEngine<&'a mut [f32]>;
pub type LivePool<'a, const N: usize> = LivePoolEngine<&'a mut [f32], N>;

#[cfg(test)]
mod tests {
    use super::{Capture, GrainControl, LivePool};
    use crate::granular::Window;

    #[test]
    fn capture_wrap_snapshot_and_reset() -> Result<(), &'static str> {
        let mut memory = [0.0; 4];
        let mut capture = Capture::new(&mut memory).ok_or("capture")?;
        assert!(capture.read(0.0).is_none());
        for i in 0..6 {
            capture.push(i as f32 * 0.1).ok_or("push")?;
        }
        let mut result = [0.0; 4];
        capture.snapshot(&mut result).ok_or("snapshot")?;
        for (a, b) in result.into_iter().zip([0.2, 0.3, 0.4, 0.5]) {
            assert!((a - b).abs() < 1e-6);
        }
        assert!((capture.read(1.5).ok_or("read")? - 0.35).abs() < 1e-6);
        assert!(capture.read(3.1).is_none());
        capture.reset();
        assert!(capture.read(0.0).is_none());
        Ok(())
    }

    #[test]
    fn live_grain_and_frozen_capture() -> Result<(), &'static str> {
        let mut memory = [0.0; 8];
        let mut pool = LivePool::<1>::new(&mut memory).ok_or("pool")?;
        for _ in 0..8 {
            assert_eq!(pool.tick(0.5), Some([0.0; 2]));
        }
        pool.set_frozen(true);
        let c = GrainControl::new(4.0, 1.0, 5, 1.0, -1.0, Window::Triangle).ok_or("control")?;
        assert!(pool.spawn(c));
        assert_eq!(pool.tick(-1.0), Some([0.0; 2]));
        assert_eq!(pool.tick(-1.0), Some([0.25, 0.0]));
        assert_eq!(pool.tick(-1.0), Some([0.5, 0.0]));
        pool.tick(-1.0).ok_or("tick")?;
        assert_eq!(pool.tick(-1.0), Some([0.0; 2]));
        assert_eq!(pool.active(), 0);
        assert_eq!(pool.capture().read(0.0), Some(0.5));
        Ok(())
    }
}
