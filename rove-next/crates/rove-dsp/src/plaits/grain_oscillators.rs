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
//! Pinned grainlet_oscillator.h and z_oscillator.h (f4cfa7697095a28d292bff758beb51deb49b5a86).
//! Per-sample oscillators with explicit sub-sample control ramps.

use super::sine::sine;
use crate::stmlib::{blep, Interpolator};

pub(super) struct Controls {
    carrier: Interpolator,
    formant: Interpolator,
    shape: Interpolator,
    mode: Interpolator,
}

impl Controls {
    pub(super) fn new(start: [f32; 4], target: [f32; 4], frames: u32) -> Option<Self> {
        let [c, f, s, m] = start;
        let [tc, tf, ts, tm] = target;
        Some(Self {
            carrier: Interpolator::new(c, tc.clamp(0.0, 0.125), frames)?,
            formant: Interpolator::new(f, tf.clamp(0.0, 0.25), frames)?,
            shape: Interpolator::new(s, ts, frames)?,
            mode: Interpolator::new(m, tm, frames)?,
        })
    }

    pub(super) fn values(&self) -> [f32; 4] {
        [
            self.carrier.value(),
            self.formant.value(),
            self.shape.value(),
            self.mode.value(),
        ]
    }
}

fn lookup(phase: f32) -> f32 {
    sine(phase).unwrap_or(0.0)
}

fn window(mut phase: f32, shape: f32) -> f32 {
    let shape = shape * 3.0;
    let segment = shape as u32;
    let t = 1.0 - (shape - segment as f32);
    if segment == 0 {
        phase = (phase * (1.0 + t * t * t * 15.0)).min(1.0) + 0.75;
    } else if segment == 1 {
        let point = 0.001 + 0.499 * t * t * t;
        phase = if phase < point {
            phase * (0.5 / point)
        } else {
            0.5 + (phase - point) * 0.5 / (1.0 - point)
        };
        phase += 0.75;
    } else {
        let t = 1.0 - t;
        phase = (0.25 + phase * (0.5 + t * t * t * 14.5)).min(0.75);
    }
    (lookup(phase) + 1.0) * 0.25
}

fn grainlet(c: f32, f: f32, shape: f32, bleed: f32) -> f32 {
    window(c, shape) * (lookup(f) + bleed) / (1.0 + bleed)
}

fn correct(current: &mut f32, next: &mut f32, time: f32, delta: f32) {
    if let Some((a, b)) = blep(time.clamp(0.0, 1.0)) {
        *current += delta * a;
        *next += delta * b;
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Grainlet {
    carrier: f32,
    formant: f32,
    next: f32,
}

impl Grainlet {
    pub(super) fn tick(&mut self, r: &mut Controls) -> Option<f32> {
        let f0 = r.carrier.advance()?.clamp(0.0, 0.125);
        let f1 = r.formant.advance()?.clamp(0.0, 0.25);
        let mut current = self.next;
        let mut next = 0.0;
        self.carrier += f0;
        if self.carrier >= 1.0 {
            self.carrier -= 1.0;
            let t = (self.carrier / f0).clamp(0.0, 1.0);
            let before = grainlet(
                1.0,
                self.formant + (1.0 - t) * f1,
                r.shape.subsample(1.0 - t)?.clamp(0.0, 1.0),
                r.mode.subsample(1.0 - t)?.clamp(0.0, 1.0),
            );
            let after = grainlet(
                0.0,
                0.0,
                r.shape.subsample(1.0)?.clamp(0.0, 1.0),
                r.mode.subsample(1.0)?.clamp(0.0, 1.0),
            );
            correct(&mut current, &mut next, t, after - before);
            self.formant = t * f1;
        } else {
            self.formant += f1;
            if self.formant >= 1.0 {
                self.formant -= 1.0;
            }
        }
        let shape = r.shape.advance()?.clamp(0.0, 1.0);
        let bleed = r.mode.advance()?.clamp(0.0, 1.0);
        self.next = next + grainlet(self.carrier, self.formant, shape, bleed);
        Some(current)
    }
}

fn z(c: f32, d: f32, f: f32, shape: f32, mode: f32) -> f32 {
    let mut ramp = 0.5 * (1.0 + lookup(0.5 * d + 0.25));
    let (offset, shift) = if mode < 0.333 {
        (1.0, 0.25 + mode * 1.5)
    } else {
        let shift = 0.7495 - (mode - 0.33) * 0.75;
        (if mode < 0.666 { -lookup(shift) } else { 0.001 }, shift)
    };
    let contour = if shape < 0.5 {
        let shape = shape * 2.0;
        if c >= 0.5 {
            ramp *= shape;
        }
        1.0 + (lookup(c + 0.25) - 1.0) * shape
    } else {
        lookup(c + shape * 0.5)
    };
    (ramp * (offset + lookup(f + shift)) - offset) * contour
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct ZOscillator {
    carrier: f32,
    discontinuity: f32,
    formant: f32,
    next: f32,
}

impl ZOscillator {
    pub(super) fn tick(&mut self, r: &mut Controls) -> Option<f32> {
        let f0 = r.carrier.advance()?.clamp(0.0, 0.125);
        let f1 = r.formant.advance()?.clamp(0.0, 0.25);
        let mut current = self.next;
        let mut next = 0.0;
        self.discontinuity += 2.0 * f0;
        self.carrier += f0;
        if self.discontinuity >= 1.0 {
            self.discontinuity -= 1.0;
            let t = (self.discontinuity / (2.0 * f0)).clamp(0.0, 1.0);
            let (before_c, after_c) = if self.carrier >= 1.0 {
                (1.0, 0.0)
            } else {
                (0.5, 0.5)
            };
            let before = z(
                before_c,
                1.0,
                self.formant + (1.0 - t) * f1,
                r.shape.subsample(1.0 - t)?.clamp(0.0, 1.0),
                r.mode.subsample(1.0 - t)?.clamp(0.0, 1.0),
            );
            let after = z(
                after_c,
                0.0,
                0.0,
                r.shape.subsample(1.0)?.clamp(0.0, 1.0),
                r.mode.subsample(1.0)?.clamp(0.0, 1.0),
            );
            correct(&mut current, &mut next, t, after - before);
            self.formant = t * f1;
            if self.carrier > 1.0 {
                self.carrier = self.discontinuity * 0.5;
            }
        } else {
            self.formant += f1;
            if self.formant >= 1.0 {
                self.formant -= 1.0;
            }
        }
        if self.carrier >= 1.0 {
            self.carrier -= 1.0;
        }
        let shape = r.shape.advance()?.clamp(0.0, 1.0);
        let mode = r.mode.advance()?.clamp(0.0, 1.0);
        self.next = next + z(self.carrier, self.discontinuity, self.formant, shape, mode);
        Some(current)
    }
}
