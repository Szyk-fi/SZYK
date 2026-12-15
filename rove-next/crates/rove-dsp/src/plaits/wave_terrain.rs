// Copyright 2021 Emilie Gillet.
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
//! Pinned engine2/wave_terrain_engine.cc (f4cfa7697095a28d292bff758beb51deb49b5a86).
//! Eight factory terrains and optional borrowed 64-by-64 user terrain.
use super::{
    fm::{note_frequency, valid},
    sine::{sine, FastSine},
    virtual_analog::Parameters,
    wave_data::wave,
};
use crate::stmlib::Interpolator;

pub const FACTORY_TERRAINS: usize = 8;
pub const USER_TERRAIN_SIZE: usize = 4096;

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn differentiated(index: usize, sample: f32) -> Option<f32> {
    let table = wave(index)?;
    let i = sample as usize;
    let a = f32::from(*table.get(i)?);
    let b = f32::from(*table.get(i + 1)?);
    let c = f32::from(*table.get(i + 2)?);
    Some((b - a) + (c - b - b + a) * (sample - i as f32))
}

fn wavetable_terrain(x: f32, y: f32, bank: usize) -> Option<f32> {
    let sample = (y + 1.0) * 64.0;
    let position = (x + 1.0) * 31.5;
    let i = position as usize;
    let base = bank * 64;
    let a = differentiated(base + i, sample)?;
    // At the last exact coordinate, the upper corner is the same wave.
    let b = differentiated(base + (i + 1).min(63), sample)?;
    Some(mix(a, b, position - i as f32) / 1024.0)
}

fn user_terrain(x: f32, y: f32, table: &[i8; USER_TERRAIN_SIZE]) -> Option<f32> {
    // ROVE assets contain all 64 rows and columns, without guard cells.
    let x = (x + 1.0) * 31.5;
    let y = (y + 1.0) * 31.5;
    let (i, j) = (x as usize, y as usize);
    let next_i = (i + 1).min(63);
    let next_j = (j + 1).min(63);
    let row = |j| {
        let start = j * 64;
        Some(mix(
            f32::from(*table.get(start + i)?),
            f32::from(*table.get(start + next_i)?),
            x - i as f32,
        ))
    };
    Some(mix(row(j)?, row(next_j)?, y - j as f32) / 128.0)
}

/// Evaluate one terrain at normalized coordinates. The optional ninth
/// terrain is supplied by the caller and never allocated by this DSP.
pub fn terrain(
    x: f32,
    y: f32,
    index: usize,
    user: Option<&[i8; USER_TERRAIN_SIZE]>,
) -> Option<f32> {
    if !(-1.0..=1.0).contains(&x) || !(-1.0..=1.0).contains(&y) {
        return None;
    }
    let k = 4.0;
    let xy = x * y;
    match index {
        0 => {
            let s = 2.0 * sine(k + x * 1.273)?;
            Some((s / (1.0 + s.abs()) - sine(k + y * (x + 1.571) * 0.637)?) * 0.57)
        }
        1 => sine(k + sine(k + (x + y) * 0.637)? / (0.2 + xy * xy) * 0.159),
        2 => sine(k + sine(k + 2.387 * xy)? / (0.350 + xy * xy) * 0.159),
        3 => sine(k + xy / (2.0 + (5.0 * (x - 0.25) * (y + 0.25)).abs()) * 6.366),
        4 => sine(
            0.159 / (0.170 + (y - 0.25).abs())
                + 0.477 / (0.350 + ((x + 0.5) * (y + 1.5)).abs())
                + k,
        ),
        5..=7 => wavetable_terrain(x, y, 7 - index),
        8 => user_terrain(x, y, user?),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug)]
pub struct WaveTerrain {
    rate: u32,
    path: FastSine,
    offset: f32,
    terrain: f32,
}

impl WaveTerrain {
    pub fn new(rate: u32) -> Option<Self> {
        if !(8_000..=192_000).contains(&rate) {
            return None;
        }
        Some(Self {
            rate,
            path: FastSine::default(),
            offset: 0.0,
            terrain: 0.0,
        })
    }

    pub fn render(&mut self, p: Parameters, out: &mut [f32], aux: &mut [f32]) -> Option<()> {
        self.render_with_terrain(p, None, out, aux)
    }

    pub fn render_with_terrain(
        &mut self,
        p: Parameters,
        user: Option<&[i8; USER_TERRAIN_SIZE]>,
        out: &mut [f32],
        aux: &mut [f32],
    ) -> Option<()> {
        if !valid(p) || out.len() != aux.len() || out.is_empty() || out.len() > 128 {
            return None;
        }
        let f0 = note_frequency(p.note, self.rate)?;
        let attenuation = (1.0 - 8.0 * f0).max(0.0);
        let radius = 0.1 + 0.9 * p.timbre * attenuation * (2.0 - attenuation);
        let count = if user.is_some() { 9.0 } else { 8.0 };
        let frames = out.len() as u32;
        let mut path = self
            .path
            .begin_block(f0 * 0.5, radius.clamp(0.0, 1.0), frames * 2)?;
        let mut offset = Interpolator::new(self.offset, 1.9 * p.morph - 1.0, frames)?;
        let mut z = Interpolator::new(
            self.terrain.min(count - 1.0001),
            (p.harmonics * 1.05).min(1.0) * (count - 1.0001),
            frames,
        )?;
        for (main, secondary) in out.iter_mut().zip(aux.iter_mut()) {
            let offset = offset.advance()?.clamp(-1.0, 0.9);
            let position = z.advance()?.clamp(0.0, count - 1.0001);
            let i = position as usize;
            let mut sum = 0.0;
            let mut aux_sum = 0.0;
            for _ in 0..2 {
                let (_, (x, y)) = path.tick()?;
                let x = (x * (1.0 - offset.abs()) + offset).clamp(-1.0, 1.0);
                let y = y.clamp(-1.0, 1.0);
                let value = mix(
                    terrain(x, y, i, user)?,
                    terrain(x, y, i + 1, user)?,
                    position - i as f32,
                );
                sum += value;
                aux_sum += y + value;
            }
            *main = sum * 0.5;
            // Shift by whole cycles to guard against negative phases from
            // differentiated factory waves with large peak excursions.
            *secondary = sine(4.0 + 0.25 * aux_sum)?;
        }
        self.offset = offset.value();
        self.terrain = z.value();
        Some(())
    }
}
