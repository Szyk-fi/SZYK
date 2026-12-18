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

//! Adapted sndkit clkphs/rephasor, pinned f85a5437de51a6f142e4e0c637e7b28aa770c11a.

/// Recover normalized phase from repeated discrete clock pulses.
/// Unlike sndkit's spillover, early pulses hard-reset phase; late pulses
/// hold at 1. Exact sample interval includes consecutive pulses.
#[derive(Default)]
pub struct ClockPhase {
    elapsed: u32,
    period: Option<u32>,
    started: bool,
}

impl ClockPhase {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// None means fewer than two clock pulses have been received.
    /// The interval counter saturates after u32::MAX samples.
    pub fn tick(&mut self, pulse: bool) -> Option<f32> {
        if self.started {
            self.elapsed = self.elapsed.saturating_add(1);
        }
        if pulse {
            if self.started {
                self.period = Some(self.elapsed.max(1));
            }
            self.started = true;
            self.elapsed = 0;
        }
        self.period
            .map(|period| (f64::from(self.elapsed) / f64::from(period)).min(1.0) as f32)
    }
}

/// Multiply/divide a running input phasor with the sndkit bounded feedback
/// correction, or use its free-running truncated-phasor mode.
pub struct Rephasor {
    phase: f32,
    external: f32,
    external_previous: f32,
    correction_phase: f32,
    correction_previous: f32,
    correction: f32,
    input_increment: f32,
    output_increment: f32,
    sync: bool,
}

impl Rephasor {
    pub fn new(sync: bool) -> Self {
        Self {
            phase: 0.0,
            external: 0.0,
            external_previous: 0.0,
            correction_phase: 0.0,
            correction_previous: 0.0,
            correction: 1.0,
            input_increment: 0.0,
            output_increment: 0.0,
            sync,
        }
    }

    pub fn reset(&mut self) {
        *self = Self::new(self.sync);
    }

    fn advance(phase: f32, increment: f32) -> f32 {
        let next = phase + increment;
        if next > 1.0 {
            0.0
        } else {
            next
        }
    }

    pub fn tick(&mut self, external: f32, scale: f32) -> Option<f32> {
        if !(0.0..=1.0).contains(&external) || !(0.0625..=16.0).contains(&scale) {
            return None;
        }
        if external > self.external {
            self.input_increment = external - self.external;
        }
        let gain = if self.sync { self.correction } else { 1.0 };
        let next = Self::advance(self.phase, scale * self.input_increment * gain);
        if self.sync {
            if next > self.phase {
                self.output_increment = next - self.phase;
            }
            let corrected =
                Self::advance(self.correction_phase, (1.0 / scale) * self.output_increment);
            if self.correction_previous != 0.0 {
                self.correction = self.external_previous / self.correction_previous;
            }
            if !(0.5..=2.0).contains(&self.correction) {
                self.correction = 1.0;
            }
            self.correction_previous = self.correction_phase;
            self.correction_phase = corrected;
            self.external_previous = self.external;
        }
        self.external = external;
        self.phase = next;
        Some(next)
    }
}
