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
//! Pinned Plaits waveshaping_engine.cc (f4cfa7697095a28d292bff758beb51deb49b5a86).
//! Slope oscillator, interpolated transfer curves and dual Hermite wavefolds.
use super::{
    fm::{note_frequency, valid},
    fold_tables::{FOLD, FOLD_2},
    oscillator::{Oscillator, Shape},
    shape_tables::SHAPES,
    sine::sine,
    virtual_analog::Parameters,
};
use crate::stmlib::{hermite, Interpolator};

fn tame(frequency: f32, harmonics: f32, order: f32) -> f32 {
    let max_f = 0.5 / order;
    let a = (1.0 - (frequency * harmonics - max_f) / (0.5 - max_f)).clamp(0.0, 1.0);
    a * a * a
}

fn transfer(table: &[i16; 257], position: f32) -> Option<f32> {
    let i = position as usize;
    let a = f32::from(*table.get(i)?) / 32768.0;
    let b = f32::from(*table.get(i + 1)?) / 32768.0;
    Some(a + (b - a) * (position - i as f32))
}

fn fold(table: &[u32; 516], position: f32) -> Option<f32> {
    let p = position.clamp(0.0, 1.0) * 512.0;
    let i = p as usize;
    // The upstream pointer starts at lut_fold + 1; four surrounding taps
    // are therefore i, i+1, i+2, i+3 in the original guarded table.
    hermite(
        [
            f32::from_bits(*table.get(i)?),
            f32::from_bits(*table.get(i + 1)?),
            f32::from_bits(*table.get(i + 2)?),
            f32::from_bits(*table.get(i + 3)?),
        ],
        p - i as f32,
    )
}

#[derive(Clone, Copy, Debug)]
pub struct Waveshaping {
    rate: u32,
    slope: Oscillator,
    triangle: Oscillator,
    controls: [f32; 5],
}

impl Waveshaping {
    pub fn new(rate: u32) -> Option<Self> {
        if !(8_000..=192_000).contains(&rate) {
            return None;
        }
        Some(Self {
            rate,
            slope: Oscillator::new(Shape::Slope),
            triangle: Oscillator::new(Shape::Slope),
            controls: [0.001, 0.5, 0.0, 0.0, 0.0],
        })
    }

    pub fn render(&mut self, p: Parameters, out: &mut [f32], aux: &mut [f32]) -> Option<()> {
        if !valid(p) || out.len() != aux.len() || out.is_empty() || out.len() > 128 {
            return None;
        }
        let f0 = note_frequency(p.note, self.rate)?;
        let frequency = f0.clamp(0.000001, 0.25);
        let width = (p.morph * 0.45 + 0.5).clamp(frequency * 2.0, 1.0 - frequency * 2.0);
        let slope = 3.0 + (p.morph - 0.5).abs() * 5.0;
        let shape_amount = (p.harmonics - 0.5).abs() * 2.0;
        let attenuation = tame(f0, slope, 16.0);
        let fold_attenuation = tame(f0, slope * (3.0 + shape_amount * attenuation * 5.0), 12.0);
        let overtone = p.timbre * (2.0 - p.timbre);
        let [f, w, s, g, o] = self.controls;
        let n = out.len() as u32;
        let mut fr = Interpolator::new(f, frequency, n)?;
        let mut wr = Interpolator::new(w, width, n)?;
        let mut sr = Interpolator::new(s, 0.5 + (p.harmonics - 0.5) * attenuation, n)?;
        let mut gr = Interpolator::new(g, 0.03 + 0.46 * p.timbre * fold_attenuation, n)?;
        let mut or = Interpolator::new(o, overtone * (2.0 - overtone), n)?;
        for (main, secondary) in out.iter_mut().zip(aux.iter_mut()) {
            let f = fr.advance()?.clamp(0.000001, 0.25);
            let width = wr.advance()?.clamp(0.0, 1.0);
            let slope = self.slope.tick(f, width, None)?;
            let triangle = self.triangle.tick(f, 0.5, None)?;
            let shape = sr.advance()?.clamp(0.0, 1.0) * 3.9999;
            let i = shape as usize;
            // Bound transient overshoot rather than wrapping negative table indices.
            let index = (127.0 * slope + 128.0).clamp(0.0, 255.0);
            let a = transfer(SHAPES.get(i)?, index)?;
            let b = transfer(SHAPES.get(i + 1)?, index)?;
            let mix = a + (b - a) * (shape - i as f32);
            let index = mix * gr.advance()? + 0.5;
            let s = sine((triangle * 0.25 + 0.5).max(0.0))?;
            *main = fold(&FOLD, index)?;
            let folded = -fold(&FOLD_2, index)?;
            *secondary = s + (folded - s) * or.advance()?;
        }
        self.controls = [fr.value(), wr.value(), sr.value(), gr.value(), or.value()];
        Some(())
    }
}
