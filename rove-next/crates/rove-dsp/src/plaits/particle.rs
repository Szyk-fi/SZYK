// Copyright 2016 Emilie Gillet.
//
// Author: Emilie Gillet (emilie.o.gillet@gmail.com)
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
//
//! Pinned particle_engine.cc and noise/particle.h (f4cfa7697095a28d292bff758beb51deb49b5a86).
use super::{
    fm::{note_frequency, valid},
    particle_diffuser::ParticleDiffuser,
    virtual_analog::Parameters,
};
use crate::stmlib::{
    filter::{dirty_tan_extended, Svf},
    units::semitones_to_ratio,
    util::positive_sqrt,
    Random,
};

#[derive(Clone, Copy, Debug)]
struct Particle {
    filter: Svf,
    pre_gain: f32,
}

impl Particle {
    fn new() -> Option<Self> {
        Some(Self {
            filter: Svf::new(dirty_tan_extended(0.01)?, 100.0)?,
            pre_gain: 0.0,
        })
    }
}

#[derive(Clone, Debug)]
pub struct Particles {
    rate: u32,
    particles: [Particle; 6],
    random: Random,
    post: Svf,
    diffuser: ParticleDiffuser,
}

impl Particles {
    pub fn new(rate: u32) -> Option<Self> {
        Some(Self {
            rate,
            particles: [Particle::new()?; 6],
            random: Random::default(),
            post: Svf::new(dirty_tan_extended(0.01)?, 100.0)?,
            diffuser: ParticleDiffuser::new(rate)?,
        })
    }

    pub fn render(&mut self, p: Parameters, out: &mut [f32], aux: &mut [f32]) -> Option<()> {
        self.render_triggered(p, false, out, aux)
    }

    pub fn render_triggered(
        &mut self,
        p: Parameters,
        sync: bool,
        out: &mut [f32],
        aux: &mut [f32],
    ) -> Option<()> {
        if !valid(p) || out.len() != aux.len() || out.is_empty() || out.len() > 128 {
            return None;
        }
        let f0 = note_frequency(p.note, self.rate)?.max(0.0000001);
        let d = note_frequency(60.0 + p.timbre * p.timbre * 72.0, self.rate)?;
        let density = (d * d / 6.0).clamp(0.000000000001, 1.0);
        let gain = 1.0 / density;
        let qs = semitones_to_ratio((p.morph - 0.5).max(0.0) * 120.0)?;
        let q = 0.5 + qs * qs;
        let spread = 48.0 * p.harmonics * p.harmonics;
        let diffusion = if p.morph < 0.5 {
            let d = 2.0 * (p.morph - 0.5).abs();
            d * d
        } else {
            0.0
        };
        out.fill(0.0);
        aux.fill(0.0);
        for particle in &mut self.particles {
            let mut u = self.random.unit();
            if sync {
                u = density;
            }
            let mut retune = true;
            for (main, secondary) in out.iter_mut().zip(aux.iter_mut()) {
                let mut sample = 0.0;
                if u <= density {
                    sample = u * gain;
                    if retune {
                        let offset = 2.0 * self.random.unit() - 1.0;
                        let f = (semitones_to_ratio(spread * offset)? * f0)
                            .clamp(0.0000001, 0.25);
                        particle.pre_gain = 0.5 / positive_sqrt(q * f * positive_sqrt(density)?)?;
                        particle.filter.set_g_q(dirty_tan_extended(f)?, q);
                        retune = false;
                    }
                }
                *secondary += sample;
                *main += particle.filter.tick(particle.pre_gain * sample)?.band;
                u = self.random.unit();
            }
        }
        self.post.set_g_q(dirty_tan_extended(f0.min(0.49))?, 0.5);
        for sample in out {
            let low = self.post.tick(*sample)?.low;
            *sample = self
                .diffuser
                .tick(low, 0.8 * diffusion * diffusion, 0.25 + 0.5 * diffusion)?;
        }
        Some(())
    }
}
