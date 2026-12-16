//! Original ROVE collision-driven shaker percussion.
//! A bounded energy envelope excites a fixed bandpass body resonator.
//! No grain trajectory simulation or measured instrument calibration.

use crate::{
    filter::{StateVariable, SvfCoefficients},
    finite_sample,
    stmlib::Random,
};

#[derive(Clone, Copy)]
pub struct ShakerControl {
    body: SvfCoefficients,
    probability: f64,
    retention: f64,
}

impl ShakerControl {
    /// Collision frequency is the expected events/second at full energy.
    /// Decay samples define an approximate 1/e energy time constant.
    /// g and damping are the prepared state-variable filter parameters.
    pub fn new(
        rate: u32,
        collisions: f32,
        decay_samples: u32,
        g: f64,
        damping: f64,
    ) -> Option<Self> {
        if !(8000..=192000).contains(&rate)
            || !(0.0..=2000.0).contains(&collisions)
            || !(8..=1_000_000).contains(&decay_samples)
            || !(0.5..=4.0).contains(&damping)
        {
            return None;
        }
        Some(Self {
            body: SvfCoefficients::new(g, damping)?,
            probability: f64::from(collisions) / f64::from(rate),
            retention: 1.0 - 1.0 / f64::from(decay_samples),
        })
    }
}

/// Each shake adds bounded energy to the current tail. Collision events
/// become less frequent and quieter as energy decays. Seeded randomness
/// is instance-local and deterministic.
pub struct Shaker {
    control: ShakerControl,
    body: StateVariable,
    random: Random,
    energy: f64,
}

impl Shaker {
    pub fn new(control: ShakerControl, seed: u32) -> Self {
        Self {
            control,
            body: StateVariable::new(control.body),
            random: Random::new(seed),
            energy: 0.0,
        }
    }

    pub fn reset(&mut self, seed: u32) {
        *self = Self::new(self.control, seed);
    }

    pub fn shake(&mut self, accent: f32) -> bool {
        if !(0.0..=1.0).contains(&accent) {
            return false;
        }
        self.energy = (self.energy + f64::from(accent)).min(1.0);
        true
    }

    pub fn tick(&mut self) -> f32 {
        let event = f64::from(self.random.word()) / 4_294_967_296.0;
        let mut excitation = 0.0;
        if event < self.control.probability * self.energy {
            let noise = 2.0 * self.random.unit() - 1.0;
            excitation = (f64::from(noise) * self.energy) as f32;
        }
        self.energy *= self.control.retention;
        if self.energy < 1e-12 {
            self.energy = 0.0;
        }
        finite_sample(self.body.tick(excitation).band).clamp(-1.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::{Shaker, ShakerControl};

    #[test]
    fn seeded_shakes_repeat_and_decay() -> Result<(), &'static str> {
        let control = ShakerControl::new(48000, 1000.0, 2000, 0.3, 0.8)
            .ok_or("control")?;
        let mut a = Shaker::new(control, 17);
        let mut b = Shaker::new(control, 17);
        assert!(a.shake(1.0) && b.shake(1.0));
        let mut peak = 0.0_f32;
        for n in 0..65536 {
            let x = a.tick();
            assert_eq!(x, b.tick());
            assert!((-1.0..=1.0).contains(&x));
            peak = peak.max(x.abs());
            if n > 60000 {
                assert!(x.abs() < 1e-5);
            }
        }
        assert!(peak > 0.001);
        a.reset(17);
        b.reset(17);
        assert!(!a.shake(f32::NAN));
        assert_eq!(a.tick(), b.tick());
        Ok(())
    }

    #[test]
    fn zero_collision_rate_stays_silent() -> Result<(), &'static str> {
        let control = ShakerControl::new(8000, 0.0, 100, 0.1, 1.0)
            .ok_or("control")?;
        let mut shaker = Shaker::new(control, 1);
        assert!(shaker.shake(1.0));
        for _ in 0..1024 {
            assert_eq!(shaker.tick(), 0.0);
        }
        assert!(ShakerControl::new(0, 1.0, 100, 0.1, 1.0).is_none());
        Ok(())
    }
}
