//! Original ROVE deterministic granular scheduling for immutable samples.
//! Fixed voice capacity and bounded work; no automatic beat analysis.

use super::{GrainControl, GrainPool, Window};
use crate::stmlib::Random;

#[derive(Clone, Copy, Debug)]
pub enum Timing {
    Regular,
    Random,
}

#[derive(Clone, Copy, Debug)]
pub struct Schedule {
    rate: f64,
    timing: Timing,
    position: f64,
    spread: f64,
    increment: f64,
    duration: u32,
    level: f32,
    pan: f32,
    window: Window,
}

impl Schedule {
    /// Build from a valid grain template. Position is a source frame;
    /// spread is maximum random displacement in source frames.
    /// Rate is events/sample, limited to at most one event per sample.
    pub fn new(
        template: GrainControl,
        rate: f64,
        timing: Timing,
        spread: f64,
    ) -> Option<Self> {
        if !(0.0..=1.0).contains(&rate) || !(0.0..=16_777_216.0).contains(&spread) {
            return None;
        }
        Some(Self {
            rate,
            timing,
            position: template.position,
            spread,
            increment: template.increment,
            duration: template.duration,
            level: template.level,
            pan: template.pan,
            window: template.window,
        })
    }
}

/// A scheduler and existing grain pool with independent timing and
/// position RNG streams. Full pools drop new events; no voice stealing.
pub struct Cloud<'a, const N: usize> {
    pool: GrainPool<'a, N>,
    phase: f64,
    timing: Random,
    placement: Random,
    dropped: u64,
}

impl<'a, const N: usize> Cloud<'a, N> {
    pub fn new(source: &'a [f32], seed: u32) -> Option<Self> {
        Some(Self {
            pool: GrainPool::new(source)?,
            phase: 0.0,
            timing: Random::new(seed),
            placement: Random::new(seed ^ 0x9e37_79b9),
            dropped: 0,
        })
    }

    pub fn reset(&mut self, seed: u32) {
        self.pool.reset();
        self.phase = 0.0;
        self.timing = Random::new(seed);
        self.placement = Random::new(seed ^ 0x9e37_79b9);
        self.dropped = 0;
    }

    pub fn active(&self) -> usize {
        self.pool.active()
    }

    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    /// Manual trigger is combined with the clock, not a second event.
    /// The position template wraps within the whole immutable sample.
    pub fn tick(&mut self, schedule: Schedule, trigger: bool) -> [f32; 2] {
        let clock = match schedule.timing {
            Timing::Regular => {
                self.phase += schedule.rate;
                if self.phase >= 1.0 {
                    self.phase -= 1.0;
                    true
                } else {
                    false
                }
            }
            Timing::Random => {
                f64::from(self.timing.word()) / 4_294_967_296.0 < schedule.rate
            }
        };
        if trigger || clock {
            let random = f64::from(self.placement.word()) / 4_294_967_296.0;
            let position = schedule.position + (2.0 * random - 1.0) * schedule.spread;
            let length = self.pool.source.len() as f64;
            let mut wrapped = position % length;
            if wrapped < 0.0 {
                wrapped += length;
            }
            if wrapped >= length {
                wrapped = 0.0;
            }
            let control = GrainControl {
                position: wrapped,
                increment: schedule.increment,
                duration: schedule.duration,
                level: schedule.level,
                pan: schedule.pan,
                window: schedule.window,
            };
            if !self.pool.spawn(control) {
                self.dropped = self.dropped.saturating_add(1);
            }
        }
        self.pool.tick()
    }
}

#[cfg(test)]
mod tests {
    use super::{Cloud, GrainControl, Schedule, Timing, Window};

    #[test]
    fn regular_scheduler_and_capacity() -> Result<(), &'static str> {
        let template = GrainControl::new(0.0, 0.0, 5, 1.0, -1.0, Window::Triangle)
            .ok_or("template")?;
        let schedule = Schedule::new(template, 1.0, Timing::Regular, 0.0).ok_or("schedule")?;
        let mut cloud = Cloud::<1>::new(&[1.0; 8], 7).ok_or("cloud")?;
        for _ in 0..10 {
            cloud.tick(schedule, false);
        }
        assert_eq!(cloud.dropped(), 8);
        assert_eq!(cloud.active(), 0);
        cloud.reset(7);
        assert_eq!(cloud.dropped(), 0);
        Ok(())
    }

    #[test]
    fn seeded_random_schedule_is_reproducible() -> Result<(), &'static str> {
        let template = GrainControl::new(1.0, -0.5, 9, 0.8, 0.0, Window::Hann)
            .ok_or("template")?;
        let schedule = Schedule::new(template, 0.2, Timing::Random, 9.0).ok_or("schedule")?;
        let source = [0.0, 0.5, 1.0, -0.5];
        let mut a = Cloud::<4>::new(&source, 42).ok_or("cloud")?;
        let mut b = Cloud::<4>::new(&source, 42).ok_or("cloud")?;
        for n in 0..4096 {
            let out = a.tick(schedule, n % 23 == 0);
            assert_eq!(out, b.tick(schedule, n % 23 == 0));
            assert!(out.iter().all(|v| (-1.0..=1.0).contains(v)));
        }
        assert_eq!(a.dropped(), b.dropped());
        Ok(())
    }
}
