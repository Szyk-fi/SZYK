// Copyright 2014, 2015, 2016 Emilie Gillet.
// Rust adaptations for SZYK ROVE; original MIT notice retained.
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

//! Shared scalar modal filter bank based on Rings and Plaits resonator DSP.
//! Upstream: eurorack f4cfa769 and stmlib e3bd7c9. No heap or platform services.
//! Host-prepared mode plans preserve index identity; the caller smooths changes.

pub mod struck;

pub const MAX_MODES: usize = 64;

#[derive(Clone, Copy, Debug)]
pub struct Mode {
    frequency: f32,
    q: f32,
    gain: f32,
    g: f64,
    r: f64,
    h: f64,
}

impl Mode {
    /// Frequency in cycles/sample, Q dimensionless, gain signed.
    /// The fast tangent approximation follows stmlib's audio-rate polynomial.
    pub fn new(frequency: f32, q: f32, gain: f32) -> Option<Self> {
        if !(0.000001..=0.499).contains(&frequency)
            || !(0.5..=3_000_000.0).contains(&q)
            || !(-1.0..=1.0).contains(&gain)
        {
            return None;
        }
        let pi = core::f64::consts::PI;
        let a = 0.326 * pi * pi * pi;
        let b = 0.1823 * pi * pi * pi * pi * pi;
        let f = f64::from(frequency);
        let f2 = f * f;
        let g = f * (pi + f2 * (a + b * f2));
        let r = 1.0 / f64::from(q);
        let h = 1.0 / (1.0 + r * g + g * g);
        Some(Self {
            frequency,
            q,
            gain,
            g,
            r,
            h,
        })
    }

    pub fn frequency(self) -> f32 {
        self.frequency
    }

    pub fn q(self) -> f32 {
        self.q
    }
}

#[derive(Clone, Copy)]
pub struct ModalPlan {
    modes: [Option<Mode>; MAX_MODES],
    len: usize,
}

impl ModalPlan {
    pub fn new(modes: &[Mode]) -> Option<Self> {
        if modes.len() > MAX_MODES {
            return None;
        }
        let mut plan = Self {
            modes: [None; MAX_MODES],
            len: modes.len(),
        };
        for (slot, &mode) in plan.modes.iter_mut().zip(modes) {
            *slot = Some(mode);
        }
        Some(plan)
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn mode(&self, index: usize) -> Option<Mode> {
        self.modes.get(index).copied().flatten()
    }

    /// Original host layout using the upstream partial stretch and Q-loss
    /// recurrence, with explicit stiffness rather than module-specific LUTs.
    /// Signed gains allow pickup-position weights from a separate model.
    /// Stops at the first mode above the supported frequency range.
    pub fn stretched(
        fundamental: f32,
        mut stiffness: f32,
        mut q_scale: f32,
        brightness: f32,
        gains: &[f32],
    ) -> Option<Self> {
        if !(0.000001..=0.499).contains(&fundamental)
            || !(-0.05..=0.2).contains(&stiffness)
            || !(0.0..=5_000_000.0).contains(&q_scale)
            || !(0.0..=1.0).contains(&brightness)
            || gains.len() > MAX_MODES
            || !gains.iter().all(|x| (-1.0..=1.0).contains(x))
        {
            return None;
        }
        let mut plan = Self::new(&[])?;
        let mut harmonic = fundamental;
        let mut stretch = 1.0;
        let q_loss = brightness * (2.0 - brightness) * 0.85 + 0.15;
        for (slot, &gain) in plan.modes.iter_mut().zip(gains) {
            let frequency = harmonic * stretch;
            if frequency > 0.499 {
                break;
            }
            *slot = Some(Mode::new(frequency, 1.0 + frequency * q_scale, gain)?);
            plan.len += 1;
            stretch += stiffness;
            stiffness *= if stiffness < 0.0 { 0.93 } else { 0.98 };
            harmonic += fundamental;
            q_scale *= q_loss;
        }
        Some(plan)
    }
}

#[derive(Clone, Copy, Default)]
struct State {
    first: f64,
    second: f64,
}

fn clean(value: f64) -> f64 {
    if value.is_finite() && value.abs() >= f64::from(f32::MIN_POSITIVE) {
        value
    } else {
        0.0
    }
}

impl State {
    fn tick(&mut self, mode: Mode, input: f64) -> f64 {
        // Scalar form of Plaits ResonatorSvf; f64 intermediates deliberately
        // retain high-Q state precision instead of reproducing f32 roundoff.
        let hp = (input - (mode.r + mode.g) * self.first - self.second) * mode.h;
        let bp = mode.g * hp + self.first;
        self.first = clean(mode.g * hp + bp);
        let lp = mode.g * bp + self.second;
        self.second = clean(mode.g * bp + lp);
        bp * f64::from(mode.gain)
    }
}

/// Zero-based even indices feed main (odd harmonics in a harmonic layout).
/// Odd indices feed aux. A mono resonator may sum both outputs.
pub struct ModalBank {
    plan: ModalPlan,
    state: [State; MAX_MODES],
}

impl ModalBank {
    pub fn new(plan: ModalPlan) -> Self {
        Self {
            plan,
            state: [State::default(); MAX_MODES],
        }
    }

    pub fn reset(&mut self) {
        self.state.fill(State::default());
    }

    /// Keep surviving modes' state; clear any newly added or removed mode.
    /// Call at a prepared block boundary; this does not de-click retuning.
    pub fn set_plan(&mut self, plan: ModalPlan) {
        let retained = self.plan.len.min(plan.len);
        for state in self.state.iter_mut().skip(retained) {
            *state = State::default();
        }
        self.plan = plan;
    }

    pub fn tick(&mut self, input: f32) -> (f32, f32) {
        let input = f64::from(crate::finite_sample(input));
        let mut main = 0.0;
        let mut aux = 0.0;
        for (index, (state, mode)) in self
            .state
            .iter_mut()
            .zip(self.plan.modes.iter())
            .take(self.plan.len)
            .enumerate()
        {
            if let Some(mode) = mode {
                let output = state.tick(*mode, input);
                if index % 2 == 0 {
                    main += output;
                } else {
                    aux += output;
                }
            }
        }
        (
            crate::finite_sample(main as f32),
            crate::finite_sample(aux as f32),
        )
    }
}
