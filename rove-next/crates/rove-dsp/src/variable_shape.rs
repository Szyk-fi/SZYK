// Copyright 2016 Emilie Gillet.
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

//! Audio-output subset of the pinned Plaits variable-shape oscillator.
//! Upstream: eurorack f4cfa769, plaits/dsp/oscillator/variable_shape_oscillator.h.
//! Parameters are supplied per sample; smoothing is the caller's responsibility.

use crate::stmlib::{blep, integrated_blep};

/// Frequencies in cycles per sample; zero master frequency disables sync.
#[derive(Clone, Copy, Debug)]
pub struct ShapeControl {
    master: f32,
    slave: f32,
    width: f32,
    shape: f32,
}

impl ShapeControl {
    pub fn values(&self) -> [f32; 4] {
        [self.master, self.slave, self.width, self.shape]
    }

    pub fn new(master: f32, slave: f32, width: f32, shape: f32) -> Option<Self> {
        if !(0.0..=0.25).contains(&master)
            || !(0.0..=0.25).contains(&slave)
            || !(0.0..=1.0).contains(&width)
            || !(0.0..=1.0).contains(&shape)
        {
            return None;
        }
        let margin = (2.0 * slave).max(0.001);
        Some(Self {
            master,
            slave,
            width: width.clamp(margin, 1.0 - margin),
            shape,
        })
    }
}

struct Wave {
    width: f32,
    up: f32,
    down: f32,
    triangle: f32,
    square: f32,
}

impl Wave {
    fn new(control: ShapeControl) -> Self {
        Self {
            width: control.width,
            up: 1.0 / control.width,
            down: 1.0 / (1.0 - control.width),
            triangle: (1.0 - control.shape * 2.0).max(0.0),
            square: (control.shape - 0.5).max(0.0) * 2.0,
        }
    }

    fn sample(&self, phase: f32) -> f32 {
        let square = if phase < self.width { 0.0 } else { 1.0 };
        let triangle = if phase < self.width {
            phase * self.up
        } else {
            1.0 - (phase - self.width) * self.down
        };
        let saw = phase + (square - phase) * self.square;
        saw + (triangle - saw) * self.triangle
    }
}

#[derive(Clone, Copy, Debug)]
pub struct VariableShape {
    master_phase: f32,
    slave_phase: f32,
    next_sample: f32,
    previous_width: f32,
    high: bool,
}

impl Default for VariableShape {
    fn default() -> Self {
        Self {
            master_phase: 0.0,
            slave_phase: 0.0,
            next_sample: 0.0,
            previous_width: 0.5,
            high: false,
        }
    }
}

impl VariableShape {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn set_master_phase(&mut self, phase: f32) -> bool {
        if !(0.0..1.0).contains(&phase) {
            return false;
        }
        self.master_phase = phase;
        true
    }

    pub fn phases(&self) -> (f32, f32) {
        (self.master_phase, self.slave_phase)
    }

    /// One sample of the upstream two-sample BLEP/BLAMP correction scheme.
    /// No allocation; at most one width crossing, wrap and master reset.
    pub fn tick(&mut self, control: ShapeControl) -> f32 {
        crate::finite_sample(2.0 * self.advance(control, true, false) - 1.0)
    }

    /// Upstream phase-output mode for phase distortion. In free-running
    /// mode both phases advance but the master never resets the slave.
    pub fn tick_phase(
        &mut self,
        control: ShapeControl,
        amount: f32,
        sync: bool,
    ) -> Option<f32> {
        if !(0.0..=8.0).contains(&amount) {
            return None;
        }
        let mut sample = self.advance(control, sync, true);
        let mut phase = self.master_phase;
        if sync {
            let w = 4.0 * (1.0 - phase) * phase;
            sample *= w * (2.0 - w);
            let p2 = phase * phase;
            phase += (p2 * p2 - phase) * (control.width - 0.5).abs() * 2.0;
        }
        Some(phase + amount * sample)
    }

    fn advance(&mut self, control: ShapeControl, sync: bool, output_phase: bool) -> f32 {
        let wave = Wave::new(control);
        let mut current = self.next_sample;
        let mut next = 0.0;
        let mut reset = false;
        let mut transition_during_reset = false;
        let mut reset_time = 0.0;

        if sync && control.master > 0.0 {
            self.master_phase += control.master;
            if self.master_phase >= 1.0 {
                self.master_phase -= 1.0;
                reset_time = self.master_phase / control.master;
                let mut phase = self.slave_phase + (1.0 - reset_time) * control.slave;
                if phase >= 1.0 {
                    phase -= 1.0;
                    transition_during_reset = true;
                }
                if !self.high && phase >= wave.width {
                    transition_during_reset = true;
                }
                step(&mut current, &mut next, reset_time, -wave.sample(phase));
                reset = true;
            }
        }

        if !sync && output_phase {
            self.master_phase += control.master;
            if self.master_phase >= 1.0 {
                self.master_phase -= 1.0;
            }
        }

        self.slave_phase += control.slave;
        if transition_during_reset || !reset {
            let slope = (wave.up + wave.down) * control.slave * wave.triangle;
            if !self.high && self.slave_phase >= wave.width {
                let denominator = self.previous_width - wave.width + control.slave;
                let time = if denominator > 0.0 {
                    ((self.slave_phase - wave.width) / denominator).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                step(&mut current, &mut next, time, wave.square);
                bend(&mut current, &mut next, time, -slope);
                self.high = true;
            }
            if self.slave_phase >= 1.0 {
                self.slave_phase -= 1.0;
                let time = if control.slave > 0.0 {
                    self.slave_phase / control.slave
                } else {
                    0.0
                };
                step(&mut current, &mut next, time, wave.triangle - 1.0);
                bend(&mut current, &mut next, time, slope);
                self.high = false;
            }
        }

        if reset {
            self.slave_phase = reset_time * control.slave;
            self.high = false;
        }
        self.next_sample = next + wave.sample(self.slave_phase);
        self.previous_width = wave.width;
        current
    }
}

fn step(current: &mut f32, next: &mut f32, time: f32, height: f32) {
    if let Some((a, b)) = blep(time.clamp(0.0, 1.0)) {
        *current += height * a;
        *next += height * b;
    }
}

fn bend(current: &mut f32, next: &mut f32, time: f32, slope: f32) {
    if let Some((a, b)) = integrated_blep(time.clamp(0.0, 1.0)) {
        *current += slope * a;
        *next += slope * b;
    }
}
