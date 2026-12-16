//! Original bounded excitation utilities and creative coupled instrument cores.

pub mod coupled;
pub mod shaker;
use crate::{finite_sample, stmlib::Random};

#[derive(Clone, Copy, Debug)]
pub struct Strike {
    frames: u32,
    accent: f32,
    noise: f32,
}

impl Strike {
    /// Duration in samples, peak amplitude and noise blend.
    pub fn new(frames: u32, accent: f32, noise: f32) -> Option<Self> {
        if !(3..=192_000).contains(&frames)
            || !(0.0..=1.0).contains(&accent)
            || !(0.0..=1.0).contains(&noise)
        {
            return None;
        }
        Some(Self {
            frames,
            accent,
            noise,
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Continuous {
    breath: f32,
    brightness: f32,
    pressure: f32,
    velocity: f32,
}

impl Continuous {
    pub fn new(breath: f32, brightness: f32, pressure: f32, velocity: f32) -> Option<Self> {
        if !(0.0..=1.0).contains(&breath)
            || !(0.0..=1.0).contains(&brightness)
            || !(0.0..=1.0).contains(&pressure)
            || !(-1.0..=1.0).contains(&velocity)
        {
            return None;
        }
        Some(Self {
            breath,
            brightness,
            pressure,
            velocity,
        })
    }
}

/// Memoryless friction approximation: peak traction at slip speed 0.25.
pub fn bow_force(relative: f32, pressure: f32) -> Option<f32> {
    if !(-2.0..=2.0).contains(&relative) || !(0.0..=1.0).contains(&pressure) {
        return None;
    }
    let denominator = 1.0 + 4.0 * relative.abs();
    Some(finite_sample(
        pressure * 16.0 * relative / (denominator * denominator),
    ))
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sources {
    pub contact: f32,
    pub breath: f32,
    pub bow: f32,
}

impl Sources {
    pub fn mono(self) -> f32 {
        finite_sample((self.contact + self.breath + self.bow) / 3.0)
    }
}

pub struct PhysicalExciter {
    strike: Option<Strike>,
    age: u32,
    contact_rng: Random,
    breath_rng: Random,
    contact_low: f32,
    breath_low: f32,
}

impl PhysicalExciter {
    pub fn new(seed: u32) -> Self {
        Self {
            strike: None,
            age: 0,
            contact_rng: Random::new(seed),
            breath_rng: Random::new(seed ^ 0x9e37_79b9),
            contact_low: 0.0,
            breath_low: 0.0,
        }
    }

    pub fn reset(&mut self, seed: u32) {
        *self = Self::new(seed);
    }

    /// Replace the current contact event. Retriggering can click.
    pub fn trigger(&mut self, strike: Strike) {
        self.strike = Some(strike);
        self.age = 0;
        self.contact_low = 0.0;
    }

    pub fn striking(&self) -> bool {
        self.strike.is_some()
    }

    /// Surface velocity is normalized and supplied by the caller.
    /// Any resonator feedback must have explicit causal delay.
    /// Brightness is a one-pole blend, not a calibrated cutoff frequency.
    pub fn tick(&mut self, control: Continuous, surface_velocity: f32) -> Sources {
        let color = 0.02 + 0.98 * control.brightness * control.brightness;
        let mut contact = 0.0;
        if let Some(strike) = self.strike {
            let phase = f64::from(self.age) / f64::from(strike.frames - 1);
            let pulse = (4.0 * phase * (1.0 - phase)) as f32;
            let white = 2.0 * self.contact_rng.unit() - 1.0;
            self.contact_low = finite_sample(self.contact_low + color * (white - self.contact_low));
            contact =
                pulse * strike.accent * ((1.0 - strike.noise) + strike.noise * self.contact_low);
            self.age += 1;
            if self.age == strike.frames {
                self.strike = None;
                self.contact_low = 0.0;
            }
        }
        let white = 2.0 * self.breath_rng.unit() - 1.0;
        self.breath_low = finite_sample(self.breath_low + color * (white - self.breath_low));
        let relative = control.velocity - finite_sample(surface_velocity).clamp(-1.0, 1.0);
        let bow = bow_force(relative, control.pressure).unwrap_or(0.0);
        Sources {
            contact: finite_sample(contact.clamp(-1.0, 1.0)),
            breath: finite_sample((control.breath * self.breath_low).clamp(-1.0, 1.0)),
            bow: bow.clamp(-1.0, 1.0),
        }
    }
}
