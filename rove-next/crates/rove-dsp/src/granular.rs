//! Original ROVE sample-based granular playback, not a port of Clouds/Beads.
//! Borrowed sample data; fixed voice count; no heap or I/O.

pub mod cloud;
pub mod live;
pub mod loop_player;

use crate::finite_sample;
use crate::plaits::sine::sine_no_wrap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Window {
    Triangle,
    Parabolic,
    Hann,
}

impl Window {
    fn gain(self, phase: f32) -> f32 {
        match self {
            Self::Triangle => 1.0 - (2.0 * phase - 1.0).abs(),
            Self::Parabolic => 4.0 * phase * (1.0 - phase),
            Self::Hann => {
                let sine = sine_no_wrap(phase * 0.5).unwrap_or(0.0);
                sine * sine
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct GrainControl {
    position: f64,
    increment: f64,
    duration: u32,
    level: f32,
    pan: f32,
    window: Window,
}

impl GrainControl {
    /// Position is in source frames; increment is signed source frames
    /// per output sample. Duration is in output samples, not source frames.
    pub fn new(
        position: f64,
        increment: f64,
        duration: u32,
        level: f32,
        pan: f32,
        window: Window,
    ) -> Option<Self> {
        if !(0.0..=16_777_216.0).contains(&position)
            || !(-8.0..=8.0).contains(&increment)
            || !(3..=1_000_000).contains(&duration)
            || !(0.0..=1.0).contains(&level)
            || !(-1.0..=1.0).contains(&pan)
        {
            return None;
        }
        Some(Self {
            position,
            increment,
            duration,
            level,
            pan,
            window,
        })
    }
}

#[derive(Clone, Copy)]
struct Grain {
    control: GrainControl,
    age: u32,
}

impl Grain {
    fn tick(&mut self, source: &[f32]) -> [f32; 2] {
        let c = self.control;
        let length = source.len();
        let index = c.position as usize;
        let next = if index + 1 == length { 0 } else { index + 1 };
        let fraction = (c.position - index as f64) as f32;
        let a = finite_sample(source.get(index).copied().unwrap_or(0.0)).clamp(-1.0, 1.0);
        let b = finite_sample(source.get(next).copied().unwrap_or(0.0)).clamp(-1.0, 1.0);
        let phase = self.age as f32 / (c.duration - 1) as f32;
        let window = if self.age == 0 || self.age == c.duration - 1 {
            0.0
        } else {
            c.window.gain(phase)
        };
        let sample = (a + (b - a) * fraction) * window * c.level;
        self.age += 1;
        let position = c.position + c.increment;
        let length = length as f64;
        // The source has at least two frames and increment is bounded to
        // eight, so at most four wraps are needed even in the shortest loop.
        let wraps = (position / length) as i32;
        let mut wrapped = position - f64::from(wraps) * length;
        if wrapped < 0.0 {
            wrapped += length;
        }
        if wrapped >= length {
            wrapped = 0.0;
        }
        self.control.position = wrapped;
        let right = (c.pan + 1.0) * 0.5;
        [sample * (1.0 - right), sample * right]
    }
}

/// A looped mono source rendered to stereo. Each grain has an independent
/// playback cursor and window. No capture, scheduler, time-stretch analysis,
/// resampling filter or voice stealing is included.
pub struct GrainPool<'a, const N: usize> {
    source: &'a [f32],
    grains: [Option<Grain>; N],
}

impl<'a, const N: usize> GrainPool<'a, N> {
    pub fn new(source: &'a [f32]) -> Option<Self> {
        if N == 0 || N > 64 || !(2..=16_777_216).contains(&source.len()) {
            return None;
        }
        Some(Self {
            source,
            grains: [None; N],
        })
    }

    /// Reject a full pool or out-of-range start without disturbing voices.
    pub fn spawn(&mut self, control: GrainControl) -> bool {
        if control.position >= self.source.len() as f64 {
            return false;
        }
        if let Some(slot) = self.grains.iter_mut().find(|slot| slot.is_none()) {
            *slot = Some(Grain { control, age: 0 });
            true
        } else {
            false
        }
    }

    pub fn active(&self) -> usize {
        self.grains.iter().filter(|slot| slot.is_some()).count()
    }

    pub fn reset(&mut self) {
        self.grains.fill(None);
    }

    /// Fixed normalization by configured capacity avoids gain pumping when
    /// a voice ends. The host can apply makeup gain outside the pool.
    pub fn tick(&mut self) -> [f32; 2] {
        let mut left = 0.0_f64;
        let mut right = 0.0_f64;
        for slot in &mut self.grains {
            if let Some(grain) = slot {
                let [l, r] = grain.tick(self.source);
                left += f64::from(l);
                right += f64::from(r);
                if grain.age >= grain.control.duration {
                    *slot = None;
                }
            }
        }
        [(left / N as f64) as f32, (right / N as f64) as f32]
    }
}

#[cfg(test)]
mod tests {
    use super::{GrainControl, GrainPool, Window};

    #[test]
    fn exact_window_endpoints_and_lifetime() -> Result<(), &'static str> {
        for window in [Window::Triangle, Window::Parabolic, Window::Hann] {
            let mut pool = GrainPool::<1>::new(&[1.0; 8]).ok_or("pool")?;
            let control = GrainControl::new(0.0, 1.0, 5, 1.0, -1.0, window).ok_or("control")?;
            assert!(pool.spawn(control));
            assert!(!pool.spawn(control));
            assert_eq!(pool.tick(), [0.0; 2]);
            assert!(pool.tick().first().copied().unwrap_or(0.0) > 0.0);
            let [peak, right] = pool.tick();
            assert!((peak - 1.0).abs() < 0.00001);
            assert_eq!(right, 0.0);
            pool.tick();
            assert_eq!(pool.tick(), [0.0; 2]);
            assert_eq!(pool.active(), 0);
            assert_eq!(pool.tick(), [0.0; 2]);
        }
        Ok(())
    }

    #[test]
    fn reverse_fractional_wrapping_and_pan() -> Result<(), &'static str> {
        let mut pool = GrainPool::<1>::new(&[0.0, 1.0, 0.0, -1.0]).ok_or("pool")?;
        let control =
            GrainControl::new(0.0, -0.5, 3, 1.0, 1.0, Window::Triangle).ok_or("control")?;
        assert!(pool.spawn(control));
        assert_eq!(pool.tick(), [0.0; 2]);
        assert_eq!(pool.tick(), [0.0, -0.5]);
        assert_eq!(pool.tick(), [0.0; 2]);
        assert_eq!(pool.active(), 0);
        Ok(())
    }

    #[test]
    fn bounded_overlap_and_invalid_controls() -> Result<(), &'static str> {
        assert!(GrainPool::<0>::new(&[0.0, 1.0]).is_none());
        assert!(GrainPool::<1>::new(&[0.0]).is_none());
        assert!(GrainControl::new(0.0, f64::NAN, 9, 1.0, 0.0, Window::Hann).is_none());
        let mut pool = GrainPool::<8>::new(&[f32::NAN, f32::MAX]).ok_or("pool")?;
        for i in 0..8 {
            let control = GrainControl::new(0.0, i as f64 - 4.0, 257, 1.0, 0.0, Window::Hann)
                .ok_or("control")?;
            assert!(pool.spawn(control));
        }
        assert_eq!(pool.active(), 8);
        for _ in 0..257 {
            let [left, right] = pool.tick();
            assert!((-1.0..=1.0).contains(&left));
            assert!((-1.0..=1.0).contains(&right));
        }
        assert_eq!(pool.active(), 0);
        pool.reset();
        assert_eq!(pool.tick(), [0.0; 2]);
        Ok(())
    }
}
