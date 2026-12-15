// Copyright 2014 Emilie Gillet.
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
//! Initial Elements-derived modal plan and raw Flow exciter.
//! Pinned upstream elements/dsp/resonator.cc and exciter.cc.
//! The stiffness and decay LUTs are identical to the Rings resources.
//! Not the original bowed delay bank, sample exciters or stereo modulation.
use crate::{modal::ModalPlan, rings, stmlib::Random};

pub const MODES: usize = 24;
pub use crate::rings::Patch;

pub fn plan(fundamental: f32, mut patch: Patch) -> Option<ModalPlan> {
    if !(0.0..=1.0).contains(&patch.damping) {
        return None;
    }
    patch.damping *= 0.8;
    rings::plan_inner(fundamental, patch, MODES, false)
}

/// Original unfiltered Flow recurrence with instance-local random state.
pub struct Flow {
    random: Random,
    particle: f32,
}

impl Flow {
    pub fn new(seed: u32) -> Self {
        Self {
            random: Random::new(seed),
            particle: 0.5,
        }
    }

    pub fn tick(&mut self, parameter: f32) -> Option<f32> {
        if !(0.0..=1.0).contains(&parameter) {
            return None;
        }
        let scale = parameter * parameter * parameter * parameter;
        let threshold = 0.0001 + scale * 0.125;
        let sample = self.random.unit();
        if sample < threshold {
            self.particle = -self.particle;
        }
        Some(self.particle + (sample - 0.5 - self.particle) * scale)
    }
}
