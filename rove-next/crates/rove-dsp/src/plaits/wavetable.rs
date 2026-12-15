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
//! Pinned factory wavetable engine (f4cfa7697095a28d292bff758beb51deb49b5a86).
//! Factory bank four uses the upstream deterministic permutation unless a
//! prepared user bank is supplied.
use super::{
    fm::{note_frequency, valid},
    virtual_analog::Parameters,
    wave_data::{read, FACTORY_WAVES},
    wavetable_user::Bank,
};
use crate::stmlib::Interpolator;

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Differentiator {
    previous: f32,
    low: f32,
}

impl Differentiator {
    pub(super) fn tick(&mut self, coefficient: f32, sample: f32) -> f32 {
        self.low += coefficient * (sample - self.previous - self.low);
        self.previous = sample;
        self.low
    }
}

fn mix(a: f32, b: f32, fraction: f32) -> f32 {
    a + (b - a) * fraction
}

fn coordinate(x: f32, quantization: f32) -> f32 {
    let i = x as u32;
    let f = x - i as f32;
    let stepped = ((f - 0.5) * 16.0).clamp(-0.5, 0.5) + 0.5;
    i as f32 + mix(f, stepped, quantization)
}

fn bank(z: usize) -> usize {
    if z >= 4 {
        7 - z
    } else {
        z
    }
}

fn corner(x: usize, y: usize, z: usize, phase: f32, user: Option<&Bank>) -> Option<f32> {
    if let Some(user) = user {
        if bank(z) == 3 {
            return user.read(x + y * 8, phase);
        }
    }
    let i = x + y * 8 + bank(z) * 64;
    let wave = if i >= FACTORY_WAVES {
        i * 101 % FACTORY_WAVES
    } else {
        i
    };
    read(wave, phase)
}

fn terrain(coords: [f32; 3], phase: f32, user: Option<&Bank>) -> Option<f32> {
    let [x, y, z] = coords.map(|v| v.clamp(0.0, 6.9999));
    let (xi, yi, zi) = (x as usize, y as usize, z as usize);
    let (xf, yf, zf) = (x - xi as f32, y - yi as f32, z - zi as f32);
    let plane = |z| -> Option<f32> {
        let a = mix(
            corner(xi, yi, z, phase, user)?,
            corner(xi + 1, yi, z, phase, user)?,
            xf,
        );
        let b = mix(
            corner(xi, yi + 1, z, phase, user)?,
            corner(xi + 1, yi + 1, z, phase, user)?,
            xf,
        );
        Some(mix(a, b, yf))
    };
    Some(mix(plane(zi)?, plane(zi + 1)?, zf))
}

#[derive(Clone, Copy, Debug)]
pub struct Wavetable {
    rate: u32,
    phase: f32,
    pre: [f32; 3],
    low: [f32; 3],
    controls: [f32; 4],
    diff: Differentiator,
}

impl Wavetable {
    pub fn new(rate: u32) -> Option<Self> {
        if !(8_000..=192_000).contains(&rate) {
            return None;
        }
        Some(Self {
            rate,
            phase: 0.0,
            pre: [0.0; 3],
            low: [0.0; 3],
            controls: [0.0, 0.0, 0.0, (440.0 / 8.0) / rate as f32],
            diff: Differentiator::default(),
        })
    }

    pub fn render(&mut self, p: Parameters, out: &mut [f32], aux: &mut [f32]) -> Option<()> {
        self.render_with_bank(p, None, out, aux)
    }

    pub fn render_with_bank(
        &mut self,
        p: Parameters,
        user: Option<&Bank>,
        out: &mut [f32],
        aux: &mut [f32],
    ) -> Option<()> {
        if !valid(p) || out.len() != aux.len() || out.is_empty() || out.len() > 128 {
            return None;
        }
        let f0 = note_frequency(p.note, self.rate)?.clamp(0.0000001, 0.5);
        for ((pre, target), coefficient) in self
            .pre
            .iter_mut()
            .zip([p.timbre, p.morph, p.harmonics])
            .zip([0.2, 0.2, 0.05])
        {
            *pre += coefficient * (target * 6.9999 - *pre);
        }
        let quantization = (self.pre[2] - 3.0).clamp(0.0, 1.0);
        let coefficient = (2.0 * f0 * (4.0 - 3.0 * quantization)).clamp(0.01, 0.1);
        let [x, y, z] = self.pre.map(|v| coordinate(v, quantization));
        let n = out.len() as u32;
        let mut xr = Interpolator::new(self.controls[0], x, n)?;
        let mut yr = Interpolator::new(self.controls[1], y, n)?;
        let mut zr = Interpolator::new(self.controls[2], z, n)?;
        let mut fr = Interpolator::new(self.controls[3], f0, n)?;
        for (main, secondary) in out.iter_mut().zip(aux.iter_mut()) {
            let f = fr.advance()?.clamp(0.0000001, 0.5);
            let gain = (1.0 / (f * 131072.0)) * (0.95 - f);
            let cutoff = (128.0 * f).min(1.0);
            for (low, target) in
                self.low
                    .iter_mut()
                    .zip([xr.advance()?, yr.advance()?, zr.advance()?])
            {
                *low += coefficient * (target - *low);
            }
            self.phase += f;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
            }
            let sample = self.diff.tick(cutoff, terrain(self.low, self.phase, user)?) * gain;
            *main = sample;
            *secondary = (sample * 32.0) as i32 as f32 / 32.0;
        }
        self.controls = [xr.value(), yr.value(), zr.value(), fr.value()];
        Some(())
    }
}
