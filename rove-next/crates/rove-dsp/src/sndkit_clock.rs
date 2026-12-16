// The MIT License (MIT)
//
// Copyright (c) 2022 Paul Batchelor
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

//! sndkit dsp/clkphs.org, revision f85a5437de51a6f142e4e0c637e7b28aa770c11a.
//! Host adaptation of measured-period clock recovery and spillover correction.
//! Counts elapsed samples exactly; explicitly bounds correction and timeout.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Output {
    pub phase: f32,
    pub locked: bool,
    pub wrap: bool,
}

#[derive(Default)]
pub struct ClockPhase {
    seen: bool,
    period: u32,
    elapsed: u32,
    phase: f64,
    increment: f64,
    correction: f64,
    spillover: bool,
    waiting: bool,
    pending_wrap: bool,
}

impl ClockPhase {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn tick(&mut self, pulse: bool, timeout: u32) -> Output {
        if timeout < 2 {
            self.reset();
            return Output::default();
        }
        if self.seen {
            self.elapsed = self.elapsed.saturating_add(1);
            if self.elapsed > timeout {
                self.reset();
            }
        }
        let mut wrap = core::mem::take(&mut self.pending_wrap);
        if pulse {
            if !self.seen {
                self.seen = true;
                self.elapsed = 0;
                return Output::default();
            }
            self.period = self.elapsed.max(1);
            self.elapsed = 0;
            self.increment = 1.0 / f64::from(self.period);
            self.correction = 1.0;
            if self.waiting || self.spillover || self.phase == 0.0 {
                self.phase = 0.0;
                self.spillover = false;
                wrap = true;
            } else if self.phase >= 1.0 - 1e-12 {
                self.phase = (self.phase - 1.0).max(0.0);
                wrap = true;
            } else {
                self.spillover = true;
                self.correction = (1.0 / self.phase).min(8.0);
            }
            self.waiting = false;
        }
        if self.period == 0 {
            return Output::default();
        }
        let phase = self.phase.clamp(0.0, 1.0) as f32;
        if !self.waiting {
            self.phase += self.increment * self.correction;
            if self.phase >= 1.0 {
                if self.spillover {
                    self.phase = (self.phase - 1.0).clamp(0.0, 1.0);
                    self.spillover = false;
                    self.correction = 1.0;
                    self.pending_wrap = true;
                } else {
                    self.phase = 1.0;
                    self.waiting = true;
                }
            }
        }
        Output {
            phase,
            locked: true,
            wrap,
        }
    }

    pub fn period(&self) -> Option<u32> {
        (self.period != 0).then_some(self.period)
    }
}
