//! Reuse ROVE's stereo FDN and TPT state-variable filter.
use super::parameters::*;
use crate::{
    capture::Capture,
    diffusion::Diffuser,
    reverb::{Settings, StereoReverb},
};
use rove_dsp::{
    filter::{StateVariable, SvfCoefficients},
    Ramp,
};
use rove_sdk::{AudioConfig, PrepareError, Processor};

pub struct Post {
    reverbs: [StereoReverb; 4],
    diffuser: Diffuser,
    filters: [StateVariable; 2],
    cutoff: Ramp,
    resonance: Ramp,
    filter_mix: Ramp,
    space: Ramp,
    rate: u32,
    mod_history: Capture,
    phase: f32,
}

fn cutoff(value: f32, rate: u32) -> f32 {
    let high = rate as f32 * 0.42;
    let hz = 30.0 * (high / 30.0).powf(value);
    (std::f32::consts::PI * hz / rate as f32).tan()
}

fn damping(resonance: f32) -> f32 {
    1.42 - resonance * 1.12
}

impl Post {
    pub fn new(config: AudioConfig, v: &Values) -> Result<Self, PrepareError> {
        let mut reverbs =
            [(0.8, 0.18), (2.1, 0.65), (4.6, 0.28), (9.0, 0.38)].map(|(decay_seconds, damping)| {
                StereoReverb::new(Settings {
                    decay_seconds,
                    damping,
                    mix: 1.0,
                })
            });
        for reverb in &mut reverbs {
            reverb.prepare(config)?;
        }
        let rate = config.sample_rate;
        let g = cutoff(v[FILTER], rate);
        let d = damping(v[RESONANCE]);
        let coefficients =
            SvfCoefficients::new(f64::from(g), f64::from(d)).ok_or(PrepareError::InvalidConfig)?;
        let mut diffuser = Diffuser::new(rate).ok_or(PrepareError::InvalidConfig)?;
        diffuser.set(0.5, v[SPACE] * 0.55, 0);
        Ok(Self {
            reverbs,
            diffuser,
            filters: [
                StateVariable::new(coefficients),
                StateVariable::new(coefficients),
            ],
            cutoff: Ramp::new(g),
            resonance: Ramp::new(d),
            filter_mix: Ramp::new(v[FILTER]),
            space: Ramp::new(v[SPACE]),
            rate,
            mod_history: Capture::new(rate as usize / 10).ok_or(PrepareError::InvalidConfig)?,
            phase: 0.0,
        })
    }

    pub fn update(&mut self, id: usize, value: f32) {
        let ramp = self.rate / 100;
        match id {
            FILTER => {
                self.cutoff.set(cutoff(value, self.rate), ramp);
                self.filter_mix.set(value, ramp);
            }
            RESONANCE => {
                self.resonance.set(damping(value), ramp);
            }
            SPACE => {
                self.space.set(value, ramp);
                self.diffuser.set(0.5, value * 0.55, ramp);
            }
            _ => {}
        }
    }

    pub fn tick(&mut self, input: [f32; 2], v: &Values) -> [f32; 2] {
        let color = v[COLOR].round() as usize;
        let scene = v[SCENE].round() as usize;
        self.phase = (self.phase + v[MOD_RATE] / self.rate as f32).fract();
        let triangle = 1.0 - 4.0 * (self.phase - 0.5).abs();
        let delay = self.rate as f32 * (0.018 + 0.012 * triangle * v[MOD_DEPTH]);
        let whole = delay.ceil() as u64;
        let shifted = self
            .mod_history
            .head()
            .checked_sub(whole)
            .and_then(|sequence| self.mod_history.interpolate(sequence, whole as f32 - delay))
            .unwrap_or([0.0; 2]);
        self.mod_history.record(input);
        let depth = v[MOD_DEPTH] * 0.75;
        let modulated = [
            input[0] * (1.0 - depth) + shifted[0] * depth,
            input[1] * (1.0 - depth) + shifted[1] * depth,
        ];
        let mut wet = self.diffuser.tick(modulated);
        let room = v[ROOM].round() as usize;
        let mut left = [wet[0]];
        let mut right = [wet[1]];
        self.reverbs[room].process(&mut left, &mut right);
        let amount = self.space.tick();
        wet = [
            wet[0] * (1.0 - amount) + left[0] * amount,
            wet[1] * (1.0 - amount) + right[0] * amount,
        ];
        let shade = matches!(
            (scene, color),
            (1, 0 | 2) | (4, 1 | 2) | (6..=8, 2) | (10, 0 | 1)
        );
        let g = self.cutoff.tick()
            * if shade {
                0.18 + 0.55 * (triangle + 1.0) * 0.5
            } else {
                1.0
            };
        let d = self.resonance.tick();
        let mix = self.filter_mix.tick();
        if let Some(coefficients) = SvfCoefficients::new(f64::from(g), f64::from(d)) {
            for (sample, filter) in wet.iter_mut().zip(&mut self.filters) {
                filter.set_coefficients(coefficients);
                let out = filter.tick(*sample);
                let filtered = if shade {
                    out.low * 0.7 + out.band * 0.3
                } else {
                    out.low
                };
                let bypass = ((mix - 0.95) * 20.0).clamp(0.0, 1.0);
                let bypass = if shade { 0.0 } else { bypass };
                *sample = (filtered * (1.0 - bypass) + *sample * bypass) * (mix * 30.0).min(1.0);
            }
        }
        if color == 3 && matches!(scene, 1 | 6 | 7 | 8) {
            let steps = 32.0 + 224.0 * (1.0 - v[ACTIVITY]);
            wet = wet.map(|s| (s * steps).round() / steps);
        }
        wet.map(|s| rove_dsp::finite_sample(s).clamp(-1.0, 1.0))
    }
}
