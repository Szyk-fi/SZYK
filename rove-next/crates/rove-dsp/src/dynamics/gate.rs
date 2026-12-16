//! Original ROVE linked noise gate, downward expander and multiband expansion.
//! Prepared linear-domain controls, no logarithm or allocation in the callback.

use super::multiband::Crossover;
use crate::finite_sample;

#[derive(Clone, Copy, Debug)]
pub struct GateControl {
    open: f64,
    close: f64,
    floor: f64,
    attack: f64,
    release: f64,
    hold: u32,
}

impl GateControl {
    /// Thresholds are linear amplitudes; close <= open.
    /// Attack opens the gain, release closes it. Hold counts samples.
    pub fn new(
        open: f32,
        close: f32,
        floor: f32,
        attack: f32,
        release: f32,
        hold: u32,
    ) -> Option<Self> {
        if !(0.0001..=1.0).contains(&open)
            || !(0.0..=open).contains(&close)
            || !(0.0..=1.0).contains(&floor)
            || !(0.000001..=1.0).contains(&attack)
            || !(0.000001..=1.0).contains(&release)
        {
            return None;
        }
        Some(Self {
            open: f64::from(open),
            close: f64::from(close),
            floor: f64::from(floor),
            attack: f64::from(attack),
            release: f64::from(release),
            hold,
        })
    }
}

/// Hysteretic gate with sidechain input, hold and smoothed gain.
/// Initial/reset gain equals the closed floor.
pub struct Gate {
    control: GateControl,
    opened: bool,
    remaining: u32,
    gain: f64,
}

impl Gate {
    pub fn new(control: GateControl) -> Self {
        Self {
            control,
            opened: false,
            remaining: 0,
            gain: control.floor,
        }
    }

    pub fn reset(&mut self) {
        *self = Self::new(self.control);
    }

    /// Update validated controls without clearing the detector or gain history.
    pub fn configure(&mut self, control: GateControl) {
        self.control = control;
        self.remaining = self.remaining.min(control.hold);
    }

    pub fn is_open(&self) -> bool {
        self.opened
    }

    pub fn gain(&self) -> f64 {
        self.gain
    }

    /// The sidechain is independent of the processed stereo signal.
    /// Equal open/close thresholds are allowed; equality holds state
    /// after opening. Hold begins once the detector is below close.
    pub fn tick(&mut self, input: [f32; 2], sidechain: f32) -> [f32; 2] {
        let level = f64::from(finite_sample(sidechain).abs());
        if level >= self.control.open {
            self.opened = true;
            self.remaining = self.control.hold;
        } else if self.opened {
            if level >= self.control.close {
                self.remaining = self.control.hold;
            } else if self.remaining > 0 {
                self.remaining -= 1;
            } else {
                self.opened = false;
            }
        }
        let target = if self.opened { 1.0 } else { self.control.floor };
        let coefficient = if target > self.gain {
            self.control.attack
        } else {
            self.control.release
        };
        self.gain += coefficient * (target - self.gain);
        input.map(|v| finite_sample((f64::from(finite_sample(v)) * self.gain) as f32))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Expansion {
    threshold: f64,
    strength: f64,
    floor: f64,
    attack: f64,
    release: f64,
}

impl Expansion {
    /// Below threshold, blend unity with a linear gain ramp reaching
    /// floor at zero level. Strength 0 is neutral, 1 is full expansion.
    /// Attack reduces gain, release restores it.
    pub fn new(
        threshold: f32,
        strength: f32,
        floor: f32,
        attack: f32,
        release: f32,
    ) -> Option<Self> {
        if !(0.0001..=1.0).contains(&threshold)
            || !(0.0..=1.0).contains(&strength)
            || !(0.0..=1.0).contains(&floor)
            || !(0.000001..=1.0).contains(&attack)
            || !(0.000001..=1.0).contains(&release)
        {
            return None;
        }
        Some(Self {
            threshold: f64::from(threshold),
            strength: f64::from(strength),
            floor: f64::from(floor),
            attack: f64::from(attack),
            release: f64::from(release),
        })
    }

    fn update(self, gain: &mut f64, peak: f64) {
        let fraction = (peak / self.threshold).clamp(0.0, 1.0);
        let target = 1.0 - self.strength * (1.0 - self.floor) * (1.0 - fraction);
        let coefficient = if target < *gain {
            self.attack
        } else {
            self.release
        };
        *gain += coefficient * (target - *gain);
    }
}

/// Linked downward expansion, not a dB-ratio expander.
pub struct Expander {
    control: Expansion,
    gain: f64,
}

impl Expander {
    pub fn new(control: Expansion) -> Self {
        Self { control, gain: 1.0 }
    }

    pub fn reset(&mut self) {
        self.gain = 1.0;
    }

    /// Update validated controls while retaining the current gain.
    pub fn configure(&mut self, control: Expansion) {
        self.control = control;
    }

    pub fn tick(&mut self, input: [f32; 2]) -> [f32; 2] {
        let [l, r] = input.map(finite_sample);
        self.control
            .update(&mut self.gain, f64::from(l.abs().max(r.abs())));
        [l, r].map(|v| finite_sample((f64::from(v) * self.gain) as f32))
    }
}

/// Three overlapping complementary bands; each has linked stereo gain.
/// Unity expansion reconstructs the sanitized normalized input.
pub struct MultibandExpander {
    crossover: Crossover,
    controls: [Expansion; 3],
    gains: [f64; 3],
}

impl MultibandExpander {
    pub fn new(crossover: Crossover, controls: [Expansion; 3]) -> Self {
        Self {
            crossover,
            controls,
            gains: [1.0; 3],
        }
    }

    pub fn set_bands(&mut self, controls: [Expansion; 3]) {
        self.controls = controls;
    }

    pub fn reset(&mut self) {
        self.crossover.reset();
        self.gains = [1.0; 3];
    }

    pub fn tick(&mut self, input: [f32; 2]) -> [f32; 2] {
        let bands = self.crossover.tick(input);
        let mut left = 0.0;
        let mut right = 0.0;
        for (([l, r], control), gain) in bands.into_iter().zip(self.controls).zip(&mut self.gains) {
            control.update(gain, l.abs().max(r.abs()));
            left += l * *gain;
            right += r * *gain;
        }
        [finite_sample(left as f32), finite_sample(right as f32)]
    }
}

#[cfg(test)]
mod tests {
    use super::{Crossover, Expander, Expansion, Gate, GateControl, MultibandExpander};

    #[test]
    fn sidechain_hysteresis_and_hold() -> Result<(), &'static str> {
        let control = GateControl::new(0.5, 0.25, 0.0, 1.0, 1.0, 2).ok_or("gate")?;
        let mut gate = Gate::new(control);
        let input = [0.8, -0.4];
        assert_eq!(gate.tick(input, 0.4), [0.0; 2]);
        assert_eq!(gate.tick(input, 0.5), input);
        assert_eq!(gate.tick(input, 0.3), input);
        assert_eq!(gate.tick(input, 0.0), input);
        assert_eq!(gate.tick(input, 0.0), input);
        assert_eq!(gate.tick(input, 0.0), [0.0; 2]);
        assert!(!gate.is_open());
        gate.reset();
        assert_eq!(gate.gain(), 0.0);
        Ok(())
    }

    #[test]
    fn expansion_transfer_and_linking() -> Result<(), &'static str> {
        let control = Expansion::new(0.5, 1.0, 0.0, 1.0, 1.0).ok_or("expansion")?;
        let mut expander = Expander::new(control);
        assert_eq!(expander.tick([0.25, -0.125]), [0.125, -0.0625]);
        assert_eq!(expander.tick([0.5, -0.25]), [0.5, -0.25]);
        assert_eq!(expander.tick([f32::NAN, f32::INFINITY]), [0.0; 2]);
        assert!(Expansion::new(0.0, 1.0, 0.0, 1.0, 1.0).is_none());
        Ok(())
    }

    #[test]
    fn neutral_multiband_reconstructs() -> Result<(), &'static str> {
        let control = Expansion::new(0.5, 0.0, 0.0, 0.01, 0.01).ok_or("expansion")?;
        let mut processor =
            MultibandExpander::new(Crossover::new(0.02, 0.3).ok_or("crossover")?, [control; 3]);
        for n in 0..4096 {
            let input = [(n % 23) as f32 / 23.0 - 0.5, (n % 31) as f32 / 31.0 - 0.5];
            for (a, b) in processor.tick(input).into_iter().zip(input) {
                assert!((a - b).abs() < 1e-6);
            }
        }
        Ok(())
    }
}
