#![no_std]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

//! Pure sample-domain DSP without an allocator or platform services.

pub mod bastl;
pub mod beads;
pub mod biquad;
pub mod braids;
pub mod clouds;
pub mod daisy;
pub mod daisy_ladder;
pub mod delay;
pub mod dynamics;
pub mod elements;
pub mod envelope;
pub mod excitation;
pub mod exponential_envelope;
pub mod filter;
pub mod frames;
pub mod granular;
pub mod lfo;
pub mod marbles;
pub mod meter;
pub mod mixer;
pub mod modal;
pub mod modulation;
pub mod msfa;
pub mod nonlinear;
pub mod oscillator;
pub mod output;
pub mod peaks;
pub mod phase_distortion;
pub mod physical_excitation;
pub mod pitch;
pub mod pitch_shift;
pub mod plaits;
pub mod plinky;
pub mod resample;
pub mod reverb;
pub mod rings;
pub mod sndkit;
pub mod sndkit_clock;
pub mod sndkit_modal;
pub mod soundpipe;
pub mod spectral;
pub mod stages;
pub mod stereo;
pub mod stmlib;
pub mod streams;
pub mod tides;
pub mod tides_classic;
pub mod variable_shape;
pub mod voice;
pub mod warps;
pub mod waveguide;
pub mod yarns;

/// A one-sample feedback delay, independent of host block size.
#[derive(Default)]
pub struct Delay {
    previous: f32,
}

impl Delay {
    /// Return the previous input and retain the current finite sample.
    pub fn tick(&mut self, input: f32) -> f32 {
        let out = self.previous;
        self.previous = finite_sample(input);
        out
    }

    /// Clear the stored sample.
    pub fn reset(&mut self) {
        self.previous = 0.0;
    }
}

/// Sanitize invalid and subnormal samples at an explicit signal boundary.
pub fn finite_sample(value: f32) -> f32 {
    if value.is_finite() && !value.is_subnormal() {
        value
    } else {
        0.0
    }
}

/// A linear, sample-counted ramp that reaches its target exactly.
pub struct Ramp {
    value: f32,
    target: f32,
    remaining: u32,
}

impl Ramp {
    pub fn new(value: f32) -> Self {
        let value = finite_sample(value);
        Self {
            value,
            target: value,
            remaining: 0,
        }
    }

    /// Non-finite targets are rejected without changing the ramp.
    pub fn set(&mut self, target: f32, samples: u32) -> bool {
        if !target.is_finite() {
            return false;
        }
        self.target = finite_sample(target);
        self.remaining = samples;
        if samples == 0 {
            self.value = self.target;
        }
        true
    }

    pub fn tick(&mut self) -> f32 {
        if self.remaining > 1 {
            let v = f64::from(self.value);
            self.value = finite_sample(
                (v + (f64::from(self.target) - v) / f64::from(self.remaining)) as f32,
            );
            self.remaining -= 1;
        } else if self.remaining == 1 {
            self.value = self.target;
            self.remaining = 0;
        }
        self.value
    }
}
