//! Soundpipe line.c, tenv2.c and tseg.c adaptations (MIT; parent notice).
//! Pinned 3efb43bdabd0ed23b17c694292b5a79f1692a3ea.
//! Bounded sample-counted segments with explicit endpoint semantics.

use crate::sndkit::control::ExponentialMap;

#[derive(Clone, Copy)]
pub struct LineControl {
    start: f64,
    end: f64,
    samples: u32,
}

impl LineControl {
    pub fn new(start: f32, end: f32, samples: u32) -> Option<Self> {
        if !start.is_finite() || !end.is_finite() {
            return None;
        }
        Some(Self {
            start: f64::from(start),
            end: f64::from(end),
            samples,
        })
    }
}

/// A trigger starts at the configured start value and reaches the target
/// after exactly N further samples. Zero duration jumps immediately.
pub struct TriggeredLine {
    control: LineControl,
    age: u32,
    started: bool,
}

impl TriggeredLine {
    pub fn new(control: LineControl) -> Self {
        Self {
            control,
            age: 0,
            started: false,
        }
    }

    /// Explicit configuration resets the line to its untriggered state.
    pub fn configure(&mut self, control: LineControl) {
        *self = Self::new(control);
    }

    pub fn tick(&mut self, trigger: bool) -> f32 {
        if trigger {
            self.age = 0;
            self.started = true;
        }
        if !self.started {
            return 0.0;
        }
        let c = self.control;
        if self.age >= c.samples {
            return c.end as f32;
        }
        let fraction = f64::from(self.age) / f64::from(c.samples);
        self.age += 1;
        (c.start + (c.end - c.start) * fraction) as f32
    }
}

/// Alternating triggers start attack/release. Unlike the source fixed
/// full-scale slope, interrupted ramps travel from the instantaneous
/// value to the new endpoint over the entire selected duration.
pub struct ToggleEnvelope {
    ramp: crate::Ramp,
    attack: u32,
    release: u32,
    on: bool,
}

impl ToggleEnvelope {
    pub fn new(attack: u32, release: u32) -> Self {
        Self {
            ramp: crate::Ramp::new(0.0),
            attack,
            release,
            on: false,
        }
    }

    pub fn configure(&mut self, attack: u32, release: u32) {
        self.attack = attack;
        self.release = release;
    }

    pub fn reset(&mut self) {
        *self = Self::new(self.attack, self.release);
    }

    pub fn tick(&mut self, trigger: bool) -> f32 {
        if trigger {
            self.on = !self.on;
            let (target, duration) = if self.on {
                (1.0, self.attack)
            } else {
                (0.0, self.release)
            };
            self.ramp.set(target, duration);
        }
        self.ramp.tick()
    }
}

/// Retriggerable curved segment using the existing prepared exponential
/// response table. The first sample is the old value and the Nth sample
/// is the exact target. Zero/one duration jumps immediately. Preparation
/// of the immutable 257-point map belongs outside the sample callback.
pub struct CurvedSegment<'a> {
    curve: &'a ExponentialMap,
    value: f32,
    start: f32,
    target: f32,
    age: u32,
    samples: u32,
}

impl<'a> CurvedSegment<'a> {
    pub fn new(initial: f32, curve: &'a ExponentialMap) -> Option<Self> {
        initial.is_finite().then_some(Self {
            curve,
            value: initial,
            start: initial,
            target: initial,
            age: 0,
            samples: 0,
        })
    }

    pub fn trigger(&mut self, target: f32, samples: u32) -> bool {
        if !target.is_finite() {
            return false;
        }
        self.start = self.value;
        self.target = target;
        self.samples = samples;
        self.age = 0;
        if samples <= 1 {
            self.value = target;
        }
        true
    }

    pub fn tick(&mut self) -> f32 {
        if self.samples <= 1 || self.age >= self.samples - 1 {
            self.value = self.target;
        } else {
            let phase = f64::from(self.age) / f64::from(self.samples - 1);
            let weight = f64::from(self.curve.map(phase).unwrap_or(0.0));
            let start = f64::from(self.start);
            self.value = (start + (f64::from(self.target) - start) * weight) as f32;
            self.age += 1;
        }
        self.value
    }
}

#[cfg(test)]
mod tests {
    use super::{CurvedSegment, LineControl, ToggleEnvelope, TriggeredLine};
    use crate::sndkit::control::ExponentialMap;

    #[test]
    fn line_endpoints_restart_and_zero_duration() -> Result<(), &'static str> {
        let control = LineControl::new(-1.0, 1.0, 4).ok_or("control")?;
        let mut line = TriggeredLine::new(control);
        assert_eq!(line.tick(false), 0.0);
        assert_eq!(line.tick(true), -1.0);
        for expected in [-0.5, 0.0, 0.5, 1.0, 1.0] {
            assert_eq!(line.tick(false), expected);
        }
        assert_eq!(line.tick(true), -1.0);
        line.configure(LineControl::new(0.25, 0.75, 0).ok_or("zero duration")?);
        assert_eq!(line.tick(true), 0.75);
        assert!(LineControl::new(f32::NAN, 1.0, 1).is_none());
        Ok(())
    }

    #[test]
    fn toggle_reverses_from_instantaneous_level() {
        let mut env = ToggleEnvelope::new(4, 2);
        assert_eq!(env.tick(false), 0.0);
        assert_eq!(env.tick(true), 0.25);
        assert_eq!(env.tick(false), 0.5);
        assert_eq!(env.tick(true), 0.25);
        assert_eq!(env.tick(false), 0.0);
        env.configure(0, 0);
        assert_eq!(env.tick(true), 1.0);
        assert_eq!(env.tick(true), 0.0);
        env.reset();
        assert_eq!(env.tick(false), 0.0);
    }

    #[test]
    fn curved_segment_endpoints_retrigger_and_reject() -> Result<(), &'static str> {
        let curve = ExponentialMap::new(-3.0).ok_or("curve")?;
        let mut seg = CurvedSegment::new(0.0, &curve).ok_or("segment")?;
        assert!(seg.trigger(1.0, 9));
        assert_eq!(seg.tick(), 0.0);
        let middle = seg.tick();
        assert!((0.125..1.0).contains(&middle));
        assert!(!seg.trigger(f32::NAN, 1));
        assert!(seg.trigger(-1.0, 3));
        assert_eq!(seg.tick(), middle);
        let _ = seg.tick();
        assert_eq!(seg.tick(), -1.0);
        assert_eq!(seg.tick(), -1.0);
        assert!(seg.trigger(f32::MAX, 1));
        assert_eq!(seg.tick(), f32::MAX);
        Ok(())
    }
}
