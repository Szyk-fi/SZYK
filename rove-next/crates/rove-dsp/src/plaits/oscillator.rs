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
//! Pinned Plaits oscillator.h (f4cfa7697095a28d292bff758beb51deb49b5a86).
//! Per-sample adaptation of the eight waveform algorithms. Parameter smoothing
//! belongs to the caller. Fixed shape per instance; reset to change shape.

use crate::stmlib::{blep, integrated_blep};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    ImpulseTrain,
    Saw,
    Triangle,
    Slope,
    Square,
    SquareBright,
    SquareDark,
    SquareTriangle,
}

#[derive(Clone, Copy, Debug)]
pub struct Oscillator {
    shape: Shape,
    phase: f32,
    next: f32,
    lp: f32,
    hp: f32,
    high: bool,
}

impl Oscillator {
    pub fn new(shape: Shape) -> Self {
        Self {
            shape,
            phase: 0.5,
            next: 0.0,
            lp: 1.0,
            hp: 0.0,
            high: true,
        }
    }

    pub fn phase(&self) -> f32 {
        self.phase
    }

    pub fn reset(&mut self) {
        *self = Self::new(self.shape);
    }

    /// Frequency in cycles/sample, width in [0,1]. FM is the upstream
    /// linear multiplier (1 + fm); negative resulting frequency reverses
    /// phase. Without FM, the upstream positive minimum applies.
    /// Filtered square variants require nonnegative effective frequency:
    /// their upstream signed integrator would be unstable in reverse.
    pub fn tick(&mut self, frequency: f32, width: f32, fm: Option<f32>) -> Option<f32> {
        if !frequency.is_finite()
            || !(0.0..=1.0).contains(&width)
            || fm.is_some_and(|v| !v.is_finite())
        {
            return None;
        }
        let f = match fm {
            Some(m) => (frequency * (1.0 + m)).clamp(-0.25, 0.25),
            None => frequency.clamp(0.000001, 0.25),
        };
        if !f.is_finite()
            || (f < 0.0
                && matches!(
                    self.shape,
                    Shape::SquareBright | Shape::SquareDark | Shape::SquareTriangle
                ))
        {
            return None;
        }
        let margin = 2.0 * f.abs();
        let pw = if matches!(self.shape, Shape::Triangle | Shape::SquareTriangle) {
            0.5
        } else {
            // Avoid zero denominators at exact through-zero frequency.
            width.clamp(margin.max(0.000001), (1.0 - margin).min(0.999999))
        };
        let mut candidate = *self;
        let output = candidate.advance(f, pw);
        if !output.is_finite() || !candidate.next.is_finite() || !candidate.lp.is_finite() {
            return None;
        }
        *self = candidate;
        Some(output)
    }

    fn advance(&mut self, f: f32, pw: f32) -> f32 {
        let mut current = self.next;
        let mut next = 0.0;
        self.phase += f;

        match self.shape {
            Shape::ImpulseTrain | Shape::Saw => {
                if self.phase >= 1.0 {
                    self.phase -= 1.0;
                    correction(&mut current, &mut next, self.phase / f, -1.0, false);
                } else if self.phase < 0.0 {
                    correction(&mut current, &mut next, self.phase / f, 1.0, false);
                    self.phase += 1.0;
                }
                next += self.phase;
                if self.shape == Shape::Saw {
                    current = 2.0 * current - 1.0;
                } else {
                    self.lp += 0.25 * ((self.hp - current) - self.lp);
                    self.hp = current;
                    current = 4.0 * self.lp;
                }
            }
            Shape::Triangle | Shape::Slope => {
                let (up, down) = if self.shape == Shape::Slope {
                    (1.0 / pw, 1.0 / (1.0 - pw))
                } else {
                    (2.0, 2.0)
                };
                let delta = (up + down) * f;
                if self.high != (self.phase < pw) {
                    correction(
                        &mut current,
                        &mut next,
                        crossing(self.phase - pw, f),
                        -delta.abs(),
                        true,
                    );
                    self.high = self.phase < pw;
                }
                if self.phase >= 1.0 {
                    self.phase -= 1.0;
                    correction(&mut current, &mut next, self.phase / f, delta, true);
                    self.high = true;
                } else if self.phase < 0.0 {
                    correction(&mut current, &mut next, self.phase / f, -delta, true);
                    self.phase += 1.0;
                    self.high = false;
                }
                next += if self.high {
                    self.phase * up
                } else {
                    1.0 - (self.phase - pw) * down
                };
                current = 2.0 * current - 1.0;
            }
            _ => {
                if self.high != (self.phase >= pw) {
                    let delta = if f < 0.0 { -1.0 } else { 1.0 };
                    correction(
                        &mut current,
                        &mut next,
                        crossing(self.phase - pw, f),
                        delta,
                        false,
                    );
                    self.high = self.phase >= pw;
                }
                if self.phase >= 1.0 {
                    self.phase -= 1.0;
                    correction(&mut current, &mut next, self.phase / f, -1.0, false);
                    self.high = false;
                } else if self.phase < 0.0 {
                    correction(&mut current, &mut next, self.phase / f, 1.0, false);
                    self.phase += 1.0;
                    self.high = true;
                }
                next += if self.phase < pw { 0.0 } else { 1.0 };
                current = self.square_output(current, f);
            }
        }
        self.next = next;
        current
    }

    fn square_output(&mut self, sample: f32, f: f32) -> f32 {
        match self.shape {
            Shape::SquareTriangle => {
                self.lp += (f * 0.0625) * (128.0 * (sample - 0.5) - self.lp);
                self.lp
            }
            Shape::SquareDark => {
                self.lp += (f * 2.0) * (4.0 * (sample - 0.5) - self.lp);
                self.lp
            }
            Shape::SquareBright => {
                let bipolar = 2.0 * sample - 1.0;
                self.lp += (f * 2.0) * (bipolar - self.lp);
                (bipolar - self.lp) * 0.5
            }
            _ => 2.0 * sample - 1.0,
        }
    }
}

fn crossing(distance: f32, frequency: f32) -> f32 {
    if frequency == 0.0 {
        0.0
    } else {
        distance / frequency
    }
}

fn correction(current: &mut f32, next: &mut f32, t: f32, delta: f32, integrated: bool) {
    // Limit discontinuity time for abrupt per-sample PWM and exact zero FM.
    let t = t.clamp(0.0, 1.0);
    let pair = if integrated {
        integrated_blep(t)
    } else {
        blep(t)
    };
    if let Some((a, b)) = pair {
        *current += a * delta;
        *next += b * delta;
    }
}
