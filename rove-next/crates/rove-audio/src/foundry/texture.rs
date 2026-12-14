//! Foundry texture-cloud strike generator. The caller supplies shared clock phase.
//! No local transport, routing or voice allocation.
use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug)]
pub struct Settings {
    pub rate: f32,
    pub scatter: f32,
    pub swell: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strike {
    pub velocity: f32,
    pub semitones: f32,
    pub pan: f32,
}

pub struct Cloud {
    state: u32,
    probability: f32,
    settings: Settings,
}

impl Cloud {
    pub fn new(settings: Settings, sample_rate: u32, seed: u32) -> Option<Self> {
        if !(8000..=192000).contains(&sample_rate)
            || ![settings.rate, settings.scatter, settings.swell]
                .iter()
                .all(|v| (0.0..=1.0).contains(v))
        {
            return None;
        }
        Some(Self {
            state: seed.wrapping_mul(0x9e3779b9).wrapping_add(0x7f4a7c15) | 1,
            probability: 0.5 * 2_f32.powf(settings.rate * 7.3) / sample_rate as f32,
            settings,
        })
    }

    fn unit(&mut self) -> f32 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.state = x;
        (x >> 8) as f32 / (1_u32 << 24) as f32
    }

    /// One sample of the original Bernoulli approximation to a Poisson cloud.
    /// Phase is the lane's normalized cycle position supplied by the transport.
    pub fn tick(&mut self, phase: f32, audible: bool, running: bool) -> Option<Strike> {
        if !audible || !running || !(0.0..=1.0).contains(&phase) {
            return None;
        }
        let env = 1.0 - self.settings.swell * 0.5 * (1.0 + (TAU * phase).cos());
        if self.unit() >= self.probability * env {
            return None;
        }
        let velocity = 0.3 + 0.45 * self.unit();
        let semitones = self.settings.scatter * 12.0 * (2.0 * self.unit() - 1.0);
        let pan = self.settings.scatter * (2.0 * self.unit() - 1.0);
        Some(Strike {
            velocity,
            semitones,
            pan,
        })
    }
}
