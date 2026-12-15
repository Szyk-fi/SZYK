// Copyright 2016, 2021 Emilie Gillet.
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
//! Pinned NES triangle and SuperSquare oscillator recurrences (f4cfa7697095a28d292bff758beb51deb49b5a86).
use crate::stmlib::{blep, integrated_blep, Interpolator};

fn correction(current: &mut f32, next: &mut f32, time: f32, delta: f32, slope: bool) {
    let t = time.clamp(0.0, 1.0);
    if let Some((a, b)) = if slope { integrated_blep(t) } else { blep(t) } {
        *current += a * delta;
        *next += b * delta;
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct NesTriangle {
    phase: f32,
    next: f32,
    step: usize,
    ascending: bool,
    frequency: f32,
}

impl Default for NesTriangle {
    fn default() -> Self {
        Self {
            phase: 0.0,
            next: 0.0,
            step: 0,
            ascending: true,
            frequency: 0.001,
        }
    }
}

impl NesTriangle {
    pub(super) fn render(&mut self, frequency: f32, out: &mut [f32]) -> Option<()> {
        let mut ramp =
            Interpolator::new(self.frequency, frequency.clamp(0.0, 0.25), out.len() as u32)?;
        for sample in out {
            let f = ramp.advance()?.clamp(0.0, 0.25);
            self.phase += f;
            let fade = ((f - 0.5 / 32.0) * 64.0).clamp(0.0, 1.0);
            let nes = 1.0 - fade;
            let tri = fade * 15.0;
            let mut current = self.next;
            let mut next = 0.0;
            if self.ascending && self.phase >= 0.5 {
                if f > 0.0 && tri > 0.0 {
                    correction(
                        &mut current,
                        &mut next,
                        (self.phase - 0.5) / f,
                        -4.0 * f * tri,
                        true,
                    );
                }
                self.ascending = false;
            }
            let mut step = (self.phase * 32.0) as usize;
            if step != self.step {
                let wrap = step >= 32;
                if wrap {
                    self.phase -= 1.0;
                    step -= 32;
                }
                let delta = if step == 0 || step == 16 {
                    0.0
                } else if step < 16 {
                    nes
                } else {
                    -nes
                };
                if delta != 0.0 && f > 0.0 {
                    correction(
                        &mut current,
                        &mut next,
                        (self.phase * 32.0 - step as f32) / (f * 32.0),
                        delta,
                        false,
                    );
                }
                if wrap {
                    if tri > 0.0 && f > 0.0 {
                        correction(&mut current, &mut next, self.phase / f, 4.0 * f * tri, true);
                    }
                    self.ascending = true;
                }
            }
            self.step = step;
            next += nes * (if step < 16 { step } else { 31 - step }) as f32;
            next += tri
                * if self.phase < 0.5 {
                    2.0 * self.phase
                } else {
                    2.0 - 2.0 * self.phase
                };
            self.next = next;
            *sample = current * (4.0 / 30.0) - 1.0;
        }
        self.frequency = ramp.value();
        Some(())
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct SuperSquare {
    master: f32,
    slave: f32,
    next: f32,
    high: bool,
    frequencies: [f32; 2],
}

impl Default for SuperSquare {
    fn default() -> Self {
        Self {
            master: 0.0,
            slave: 0.0,
            next: 0.0,
            high: false,
            frequencies: [0.0, 0.01],
        }
    }
}

impl SuperSquare {
    pub(super) fn render(&mut self, f: f32, shape: f32, out: &mut [f32]) -> Option<()> {
        let multiplier = if shape < 0.5 {
            0.51 + 0.98 * shape
        } else {
            1.0 + 16.0 * (shape - 0.5) * (shape - 0.5)
        };
        let n = out.len() as u32;
        let mut mr = Interpolator::new(self.frequencies[0], f.clamp(0.0, 0.25), n)?;
        let mut sr = Interpolator::new(self.frequencies[1], (f * multiplier).clamp(0.0, 0.25), n)?;
        for sample in out {
            let m = mr.advance()?.clamp(0.0, 0.25);
            let s = sr.advance()?.clamp(0.0, 0.25);
            let mut current = self.next;
            let mut next = 0.0;
            self.master += m;
            let reset = self.master >= 1.0;
            let mut t = 0.0;
            let mut transition = false;
            if reset {
                self.master -= 1.0;
                t = (self.master / m).clamp(0.0, 1.0);
                let mut at = self.slave + (1.0 - t) * s;
                if at >= 1.0 {
                    at -= 1.0;
                    transition = true;
                }
                if !self.high && at >= 0.5 {
                    transition = true;
                }
                if at >= 0.5 {
                    correction(&mut current, &mut next, t, -1.0, false);
                }
            }
            self.slave += s;
            // A bounded 0.25-cycle step crosses at most one edge.
            if (transition || !reset) && s > 0.0 {
                if !self.high && self.slave >= 0.5 {
                    correction(&mut current, &mut next, (self.slave - 0.5) / s, 1.0, false);
                    self.high = true;
                }
                if self.high && self.slave >= 1.0 {
                    self.slave -= 1.0;
                    correction(&mut current, &mut next, self.slave / s, -1.0, false);
                    self.high = false;
                }
            }
            if reset {
                self.slave = t * s;
                self.high = false;
            }
            self.next = next + if self.slave < 0.5 { 0.0 } else { 1.0 };
            *sample = 2.0 * current - 1.0;
        }
        self.frequencies = [mr.value(), sr.value()];
        Some(())
    }
}
