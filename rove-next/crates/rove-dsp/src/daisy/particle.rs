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
//
// Plaits, copyright 2016 Emilie Gillet (emilie.o.gillet@gmail.com)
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

//! Bounded adaptation of DaisySP Source/Noise/particle.cpp and particle.h.
//! Pinned revision 2c72eaf9eac5fc0dca1919d65d606da907832618.
//! Original Plaits model by Emilie Gillet, DaisySP port by Ben Sergentanis.
//! Prepared frequency bank and instance-local RNG; not sample parity.

use crate::{
    filter::{StateVariable, SvfCoefficients},
    finite_sample,
    stmlib::{filter::accurate_tan, units::semitones_to_ratio, Random},
};

const SLOTS: usize = 17;

#[derive(Clone, Copy)]
pub struct ParticleControl {
    bank: [SvfCoefficients; SLOTS],
    density: f64,
    gain: f32,
    retune: f64,
}

impl ParticleControl {
    /// Frequency in cycles/sample, spread in semitones, damping=1/Q.
    /// Retune is an increment per accepted impulse, not per sample.
    /// The original density scaling of 0.3 is retained.
    pub fn new(
        frequency: f32,
        spread: f32,
        damping: f64,
        density: f32,
        gain: f32,
        retune: f64,
    ) -> Option<Self> {
        if !(0.0001..=0.25).contains(&frequency)
            || !(0.0..=48.0).contains(&spread)
            || !(0.25..=4.0).contains(&damping)
            || !(0.0..=1.0).contains(&density)
            || !(0.0..=1.0).contains(&gain)
            || !(0.0..=1.0).contains(&retune)
        {
            return None;
        }
        let initial = SvfCoefficients::new(f64::from(accurate_tan(frequency)?), damping)?;
        let mut bank = [initial; SLOTS];
        for (index, slot) in bank.iter_mut().enumerate() {
            let offset = index as f32 / (SLOTS - 1) as f32 * 2.0 - 1.0;
            let ratio = semitones_to_ratio(spread * offset)?;
            let f = (frequency * ratio).clamp(0.00001, 0.25);
            *slot = SvfCoefficients::new(f64::from(accurate_tan(f)?), damping)?;
        }
        Some(Self {
            bank,
            density: 0.3 * f64::from(density),
            gain,
            retune,
        })
    }
}

/// Random sparse excitation into a resonant filter. On retune the
/// filter resets, intentionally trading tail continuity for bounded
/// state and deterministic behavior. No density-dependent gain boost.
pub struct Particle {
    control: ParticleControl,
    filter: StateVariable,
    random: Random,
    phase: f64,
    noise: f32,
}

impl Particle {
    pub fn new(control: ParticleControl, seed: u32) -> Option<Self> {
        let middle = *control.bank.get(SLOTS / 2)?;
        Some(Self {
            control,
            filter: StateVariable::new(middle),
            random: Random::new(seed),
            phase: 0.0,
            noise: 0.0,
        })
    }

    pub fn reset(&mut self, seed: u32) -> Option<()> {
        *self = Self::new(self.control, seed)?;
        Some(())
    }

    pub fn noise(&self) -> f32 {
        self.noise
    }

    pub fn tick(&mut self, sync: bool) -> f32 {
        let u = f64::from(self.random.word()) / 4_294_967_296.0;
        let hit = u < self.control.density;
        self.noise = if hit {
            u as f32 * self.control.gain
        } else {
            0.0
        };
        if hit {
            self.phase += self.control.retune;
        }
        if sync || self.phase >= 1.0 {
            if self.phase >= 1.0 {
                self.phase -= 1.0;
            }
            let index = (self.random.word() as usize) % SLOTS;
            if let Some(coefficient) = self.control.bank.get(index).copied() {
                self.filter.set_coefficients(coefficient);
                self.filter.reset();
            }
        }
        finite_sample(self.filter.tick(self.noise).band).clamp(-1.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::{Particle, ParticleControl};

    #[test]
    fn seeded_particles_are_deterministic() -> Result<(), &'static str> {
        let control = ParticleControl::new(0.03, 24.0, 0.5, 1.0, 1.0, 0.1).ok_or("control")?;
        let mut a = Particle::new(control, 42).ok_or("particle")?;
        let mut b = Particle::new(control, 42).ok_or("particle")?;
        let mut peak = 0.0_f32;
        for n in 0..8192 {
            let sample = a.tick(n % 127 == 0);
            assert_eq!(sample, b.tick(n % 127 == 0));
            assert_eq!(a.noise(), b.noise());
            assert!((-1.0..=1.0).contains(&sample));
            peak = peak.max(sample.abs());
        }
        assert!(peak > 0.001);
        a.reset(7).ok_or("reset")?;
        b.reset(7).ok_or("reset")?;
        assert_eq!(a.tick(true), b.tick(true));
        Ok(())
    }

    #[test]
    fn zero_density_and_rejected_controls() -> Result<(), &'static str> {
        let control = ParticleControl::new(0.03, 48.0, 0.25, 0.0, 1.0, 1.0).ok_or("control")?;
        let mut p = Particle::new(control, 7).ok_or("particle")?;
        for n in 0..4096 {
            assert_eq!(p.tick(n % 7 == 0), 0.0);
            assert_eq!(p.noise(), 0.0);
        }
        assert!(ParticleControl::new(0.03, 0.0, 0.0, 0.0, 1.0, 1.0).is_none());
        Ok(())
    }
}
