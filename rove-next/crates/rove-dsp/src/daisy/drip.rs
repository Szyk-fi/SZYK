// DaisySP, copyright (c) 2020 Electrosmith, Corp.; Soundpipe, Paul Batchelor.
// Original water-drop model: Perry Cook (2000).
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

//! Bounded adaptation of DaisySP Source/PhysicalModeling/drip.cpp and drip.h.
//! Source revision 2c72eaf9eac5fc0dca1919d65d606da907832618.
//! Three swept resonators with stochastic excitation, not sample parity.
//! Complex poles replace the time-varying direct-form resonators.

use crate::plaits::sine::sine_no_wrap;
use crate::stmlib::Random;

#[derive(Clone, Copy, Debug)]
pub struct DripConfig {
    root: f32,
    duration: u32,
    probability: f32,
    energy_decay: f32,
    radius: f32,
    sweep: f32,
}

impl DripConfig {
    /// Duration limits excitation, not the resonator tail.
    /// Collision rate is in events per second; damping and sweep are normalized.
    pub fn new(
        sample_rate: u32,
        root_hz: f32,
        duration: u32,
        collision_rate: f32,
        damping: f32,
        sweep: f32,
    ) -> Option<Self> {
        if !(8000..=192000).contains(&sample_rate)
            || !(20.0..=sample_rate as f32 * 0.1).contains(&root_hz)
            || !(0.0..=1000.0).contains(&collision_rate)
            || !(0.0..=1.0).contains(&damping)
            || !(0.0..=1.0).contains(&sweep)
        {
            return None;
        }
        let rate = sample_rate as f32;
        let scale = 48000.0 / rate;
        Some(Self {
            root: root_hz / rate,
            duration,
            probability: collision_rate / rate,
            energy_decay: 1.0 - (0.004 - 0.002 * damping) * scale,
            radius: 1.0 - 0.0015 * scale,
            sweep: 1.0 + 0.0001 * scale * sweep,
        })
    }
}

#[derive(Clone, Copy, Default)]
struct Mode {
    frequency: f32,
    gain: f32,
    real: f32,
    imaginary: f32,
}

impl Mode {
    fn tick(&mut self, input: f32, config: DripConfig) -> f32 {
        self.frequency = (self.frequency * config.sweep).min(0.24);
        self.gain = crate::finite_sample(self.gain * config.radius);
        let sin = sine_no_wrap(self.frequency).unwrap_or(0.0);
        let cos = sine_no_wrap(self.frequency + 0.25).unwrap_or(0.0);
        let real = config.radius * (cos * self.real - sin * self.imaginary) + input * self.gain;
        let imaginary = config.radius * (sin * self.real + cos * self.imaginary);
        self.real = crate::finite_sample(real);
        self.imaginary = crate::finite_sample(imaginary);
        self.imaginary * self.gain
    }
}

pub struct Drip {
    config: DripConfig,
    modes: [Mode; 3],
    random: Random,
    remaining: u32,
    energy: f32,
    previous: [f32; 2],
}

impl Drip {
    pub fn new(config: DripConfig, seed: u32) -> Self {
        Self {
            config,
            modes: [Mode::default(); 3],
            random: Random::new(seed),
            remaining: 0,
            energy: 0.0,
            previous: [0.0; 2],
        }
    }

    /// Clear the voice and restore its deterministic random sequence.
    pub fn reset(&mut self, seed: u32) {
        *self = Self::new(self.config, seed);
    }

    /// Retrigger clears the previous resonators, as in the upstream model.
    /// An invalid accent leaves all state untouched.
    pub fn trigger(&mut self, accent: f32) -> bool {
        if !(0.0..=1.0).contains(&accent) {
            return false;
        }
        self.remaining = self.config.duration;
        self.energy = if self.remaining > 0 { accent } else { 0.0 };
        self.previous = [0.0; 2];
        for (mode, ratio) in self.modes.iter_mut().zip([0.75, 1.0, 1.25]) {
            *mode = Mode {
                frequency: self.config.root * ratio,
                gain: 0.25,
                ..Mode::default()
            };
        }
        true
    }

    pub fn tick(&mut self) -> f32 {
        if self.remaining == 0 {
            self.energy = 0.0;
        } else {
            self.remaining -= 1;
            self.energy = crate::finite_sample(self.energy * self.config.energy_decay);
            if self.random.unit() < self.config.probability {
                let index = (self.random.word() % 3) as usize;
                let jitter = 0.75 + 0.5 * self.random.unit();
                let gain = self.random.unit();
                if let Some(mode) = self.modes.get_mut(index) {
                    let ratio = 0.75 + 0.25 * index as f32;
                    mode.frequency = self.config.root * ratio * jitter;
                    mode.gain = gain;
                }
            }
        }
        let noise = 2.0 * self.random.unit() - 1.0;
        let input = noise * self.energy * 0.08;
        let mut sum = 0.0;
        for mode in &mut self.modes {
            sum += mode.tick(input, self.config);
        }
        let [last, older] = self.previous;
        self.previous = [sum, last];
        crate::finite_sample((older - sum) * 4.0).clamp(-1.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::{Drip, DripConfig};

    #[test]
    fn seeded_drips_are_bounded_and_decay() -> Result<(), &'static str> {
        for rate in [8000, 44100, 48000, 96000, 192000] {
            let config = DripConfig::new(rate, 600.0, rate / 4, 100.0, 0.7, 1.0)
                .ok_or("config")?;
            let mut first = Drip::new(config, 7);
            let mut second = Drip::new(config, 7);
            assert_eq!(first.tick(), 0.0);
            assert_eq!(second.tick(), 0.0);
            assert!(first.trigger(1.0));
            assert!(second.trigger(1.0));
            let mut peak = 0.0_f32;
            for _ in 0..rate {
                let sample = first.tick();
                assert_eq!(sample, second.tick());
                assert!(sample.is_finite() && sample.abs() <= 1.0);
                peak = peak.max(sample.abs());
            }
            assert!(peak > 0.0001);
            for _ in 0..rate / 8 {
                assert!(first.tick().abs() < 0.00001);
            }
        }
        Ok(())
    }

    #[test]
    fn invalid_accent_does_not_change_state() -> Result<(), &'static str> {
        assert!(DripConfig::new(0, 600.0, 20, 1.0, 0.5, 0.5).is_none());
        assert!(DripConfig::new(8000, 900.0, 20, 1.0, 0.5, 0.5).is_none());
        assert!(DripConfig::new(48000, 600.0, 20, f32::NAN, 0.5, 0.5).is_none());
        let config = DripConfig::new(48000, 600.0, 1000, 1.0, 0.5, 0.5)
            .ok_or("config")?;
        let mut a = Drip::new(config, 1);
        let mut b = Drip::new(config, 1);
        assert!(a.trigger(0.6));
        assert!(b.trigger(0.6));
        for _ in 0..100 {
            assert_eq!(a.tick(), b.tick());
        }
        assert!(!a.trigger(f32::NAN));
        for _ in 0..100 {
            assert_eq!(a.tick(), b.tick());
        }
        a.reset(1);
        assert_eq!(a.tick(), 0.0);
        let zero = DripConfig::new(48000, 600.0, 0, 100.0, 0.5, 0.5)
            .ok_or("zero config")?;
        let mut silent = Drip::new(zero, 9);
        assert!(silent.trigger(1.0));
        assert!((0..1000).all(|_| silent.tick() == 0.0));
        Ok(())
    }
}
