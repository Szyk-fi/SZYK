// The MIT License (MIT)
//
// Copyright (c) 2020 Paul Batchelor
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

//! Adapted from Soundpipe modules/tenv.c and modules/tenvx.c,
//! pinned revision 3efb43bdabd0ed23b17c694292b5a79f1692a3ea.
//! Sample-counted durations and prepared exponential coefficients.

#[derive(Clone, Copy, Debug)]
pub struct AhrControl {
    attack: u32,
    hold: u32,
    release: u32,
}

impl AhrControl {
    pub fn new(attack: u32, hold: u32, release: u32) -> Option<Self> {
        attack.checked_add(hold)?.checked_add(release)?;
        Some(Self {
            attack,
            hold,
            release,
        })
    }
}

/// Triggered attack-hold-release envelope. Retrigger starts from the
/// current level. Zero-length stages are skipped without division by zero.
pub struct Ahr {
    control: AhrControl,
    age: u32,
    level: f64,
    start: f64,
    active: bool,
}

impl Ahr {
    pub fn new(control: AhrControl) -> Self {
        Self {
            control,
            age: 0,
            level: 0.0,
            start: 0.0,
            active: false,
        }
    }

    /// Change the settings for the next trigger while retaining current level.
    pub fn configure(&mut self, control: AhrControl) {
        self.control = control;
    }

    pub fn reset(&mut self) {
        *self = Self::new(self.control);
    }

    pub fn tick(&mut self, trigger: bool) -> f32 {
        if trigger {
            self.age = 0;
            self.start = self.level;
            self.active = true;
        }
        if !self.active {
            return 0.0;
        }
        let c = self.control;
        let release_start = c.attack + c.hold;
        let total = release_start + c.release;
        if self.age >= total {
            self.level = 0.0;
            self.active = false;
            return 0.0;
        }
        self.level = if self.age < c.attack {
            let phase = f64::from(self.age + 1) / f64::from(c.attack);
            self.start + (1.0 - self.start) * phase
        } else if self.age < release_start {
            1.0
        } else {
            1.0 - f64::from(self.age - release_start + 1) / f64::from(c.release)
        };
        self.age += 1;
        self.level as f32
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ExponentialControl {
    hold: u32,
    attack: f64,
    release: f64,
}

impl ExponentialControl {
    /// Coefficients are one-pole update fractions in (0,1].
    /// Hold specifies the complete rising phase, as in tenvx.
    pub fn new(hold: u32, attack: f32, release: f32) -> Option<Self> {
        if !(0.000001..=1.0).contains(&attack) || !(0.000001..=1.0).contains(&release) {
            return None;
        }
        Some(Self {
            hold,
            attack: f64::from(attack),
            release: f64::from(release),
        })
    }
}

/// Exponential triggered rise for hold samples, followed by decay.
/// Retrigger extends the rise from its current value; no automatic start.
pub struct ExponentialAhr {
    control: ExponentialControl,
    remaining: u32,
    level: f64,
}

impl ExponentialAhr {
    pub fn new(control: ExponentialControl) -> Self {
        Self {
            control,
            remaining: 0,
            level: 0.0,
        }
    }

    /// Change the settings for the next trigger while retaining current level.
    pub fn configure(&mut self, control: ExponentialControl) {
        self.control = control;
    }

    pub fn reset(&mut self) {
        *self = Self::new(self.control);
    }

    pub fn tick(&mut self, trigger: bool) -> f32 {
        if trigger {
            self.remaining = self.control.hold;
        }
        if self.remaining > 0 {
            self.level += self.control.attack * (1.0 - self.level);
            self.remaining -= 1;
        } else {
            self.level *= 1.0 - self.control.release;
        }
        if self.level < 1e-12 {
            self.level = 0.0;
        }
        self.level as f32
    }
}

#[cfg(test)]
mod tests {
    use super::{Ahr, AhrControl, ExponentialAhr, ExponentialControl};

    #[test]
    fn exact_linear_stages_and_retrigger() -> Result<(), &'static str> {
        let control = AhrControl::new(2, 1, 2).ok_or("control")?;
        let mut env = Ahr::new(control);
        assert_eq!(env.tick(false), 0.0);
        assert_eq!(env.tick(true), 0.5);
        assert_eq!(env.tick(true), 0.75);
        for expected in [1.0, 1.0, 0.5, 0.0, 0.0] {
            assert_eq!(env.tick(false), expected);
        }
        assert!(AhrControl::new(u32::MAX, 1, 0).is_none());
        Ok(())
    }

    #[test]
    fn zero_duration_stages() -> Result<(), &'static str> {
        let mut env = Ahr::new(AhrControl::new(0, 0, 0).ok_or("control")?);
        assert_eq!(env.tick(true), 0.0);
        let mut env = Ahr::new(AhrControl::new(0, 1, 0).ok_or("control")?);
        assert_eq!(env.tick(true), 1.0);
        assert_eq!(env.tick(false), 0.0);
        Ok(())
    }

    #[test]
    fn exponential_rise_and_decay() -> Result<(), &'static str> {
        let control = ExponentialControl::new(2, 0.5, 0.5).ok_or("control")?;
        let mut env = ExponentialAhr::new(control);
        assert_eq!(env.tick(false), 0.0);
        assert_eq!(env.tick(true), 0.5);
        assert_eq!(env.tick(false), 0.75);
        assert_eq!(env.tick(false), 0.375);
        assert_eq!(env.tick(true), 0.6875);
        env.reset();
        assert_eq!(env.tick(false), 0.0);
        Ok(())
    }
}
