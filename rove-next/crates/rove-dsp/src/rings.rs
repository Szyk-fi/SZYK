// Copyright 2014, 2015 Emilie Gillet.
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
// See http://creativecommons.org/licenses/MIT/ for more information.
//
//! Modal filter-plan adaptation of the pinned Rings resonator.cc.
//! Shared ModalBank uses f64 filter state; pickup and coefficients are
//! latched at strike time rather than interpolated across upstream blocks.
mod tables;

use crate::modal::{ModalPlan, Mode};

pub const MODES: usize = 16;

#[derive(Clone, Copy, Debug)]
pub struct Patch {
    pub structure: f32,
    pub brightness: f32,
    pub damping: f32,
    pub position: f32,
}

fn lookup(table: &[u32; 257], value: f32) -> Option<f32> {
    if !(0.0..=1.0).contains(&value) {
        return None;
    }
    let position = value * 256.0;
    let index = (position as usize).min(255);
    let a = f32::from_bits(*table.get(index)?);
    let b = f32::from_bits(*table.get(index + 1)?);
    Some(a + (b - a) * (position - index as f32))
}

// Approximate cosine recurrence from the pinned stmlib cosine oscillator.
// The output is unipolar; a pickup node can attenuate individual partials.
fn pickup_coefficient(position: f32) -> f32 {
    let mut frequency = position - 0.25;
    let mut sign = 16.0;
    if frequency < 0.0 {
        frequency = -frequency;
    } else if frequency > 0.5 {
        frequency -= 0.5;
    } else {
        sign = -16.0;
    }
    sign * frequency * (1.0 - 2.0 * frequency)
}

pub fn plan(fundamental: f32, patch: Patch) -> Option<ModalPlan> {
    plan_inner(fundamental, patch, MODES, true)
}

pub(crate) fn plan_inner(
    fundamental: f32,
    patch: Patch,
    resolution: usize,
    square_brightness: bool,
) -> Option<ModalPlan> {
    if !(0.000001..0.49).contains(&fundamental)
        || !(0.0..=1.0).contains(&patch.brightness)
        || !(0.0..=1.0).contains(&patch.position)
    {
        return None;
    }
    let mut stiffness = lookup(&tables::STIFFNESS, patch.structure)?;
    let mut q = 500.0 * lookup(&tables::DECADES, patch.damping)?;
    let mut attenuation = 1.0 - patch.structure;
    for _ in 0..3 {
        attenuation *= attenuation;
    }
    let brightness = if square_brightness {
        patch.brightness * patch.brightness
    } else {
        patch.brightness
    } * (1.0 - 0.2 * attenuation);
    let mut loss = brightness * (2.0 - brightness) * 0.85 + 0.15;
    let loss_rate = patch.structure * (2.0 - patch.structure) * 0.1;
    let coefficient = pickup_coefficient(patch.position);
    let mut y0: f32 = 0.5;
    let mut y1 = coefficient * 0.25;
    let mut harmonic = fundamental;
    let mut stretch = 1.0;
    let mut modes = [Mode::new(fundamental, 1.0, 0.0)?; crate::modal::MAX_MODES];
    let mut count = 0;
    for mode in modes.iter_mut().take(resolution) {
        let frequency = harmonic * stretch;
        if !(0.000001..0.49).contains(&frequency) {
            break;
        }
        let gain = (y0 + 0.5).clamp(0.0, 1.0);
        *mode = Mode::new(frequency, 1.0 + frequency * q, gain)?;
        count += 1;
        let next = coefficient * y0 - y1;
        y1 = y0;
        y0 = next;
        stretch += stiffness;
        stiffness *= if stiffness < 0.0 { 0.93 } else { 0.98 };
        loss += loss_rate * (1.0 - loss);
        harmonic += fundamental;
        q *= loss;
    }
    ModalPlan::new(modes.get(..count)?)
}
