/* Ported from Audio Library for Teensy, Ladder Filter
 * Copyright (c) 2021, Richard van Hoesel
 * Copyright (c) 2024, Infrasonic Audio LLC
 *
 * Permission is hereby granted, free of charge, to any person obtaining a copy
 * of this software and associated documentation files (the "Software"), to deal
 * in the Software without restriction, including without limitation the rights
 * to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
 * copies of the Software, and to permit persons to whom the Software is
 * furnished to do so, subject to the following conditions:
 *
 * The above copyright notice, development funding notice, and this permission
 * notice shall be included in all copies or substantial portions of the Software.
 *
 * THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
 * IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
 * FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
 * AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
 * LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
 * OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
 * THE SOFTWARE.
 */

//-----------------------------------------------------------
// Huovilainen New Moog (HNM) model as per CMJ jun 2006
// Richard van Hoesel, v. 1.03, Feb. 14 2021
// v1.7 (Infrasonic/Daisy) add configurable filter mode
// v1.6 (Infrasonic/Daisy) removes polyphase FIR, uses 4x linear
//      oversampling for performance reasons
// v1.5 adds polyphase FIR or Linear interpolation
// v1.4 FC extended to 18.7kHz, max res to 1.8, 4x oversampling,
//      and a minor Q-tuning adjustment
// v.1.03 adds oversampling, extended resonance,
// and exposes parameters input_drive and passband_gain
// v.1.02 now includes both cutoff and resonance "CV" modulation inputs
// please retain this header if you use this code.
//-----------------------------------------------------------

//! Pinned DaisySP Source/Filters/ladder.cpp and ladder.h.
//! Revision 2c72eaf9eac5fc0dca1919d65d606da907832618.
//! Validated controls, initialized state and finite boundaries are ROVE adaptations.
use crate::finite_sample;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Low24,
    Low12,
    Band24,
    Band12,
    High24,
    High12,
}

#[derive(Clone, Copy, Debug)]
pub struct Settings {
    alpha: f32,
    feedback: f32,
    q_adjust: f32,
    passband: f32,
    drive: f32,
    mode: Mode,
}

impl Settings {
    pub fn new(
        sample_rate: u32,
        cutoff: f32,
        resonance: f32,
        passband: f32,
        drive: f32,
        mode: Mode,
    ) -> Option<Self> {
        if !(8000..=192000).contains(&sample_rate)
            || !(5.0..=80000.0).contains(&cutoff)
            || !(0.0..=1.8).contains(&resonance)
            || !(0.0..=0.5).contains(&passband)
            || !(0.0..=4.0).contains(&drive)
        {
            return None;
        }
        let freq = cutoff.min(sample_rate as f32 * 0.425);
        let reciprocal = 1.0 / (sample_rate as f32 * 4.0);
        let wc = freq * 2.0 * core::f32::consts::PI * reciprocal;
        let wc2 = wc * wc;
        let alpha = 0.9892 * wc - 0.4324 * wc2 + 0.1381 * wc * wc2 - 0.0202 * wc2 * wc2;
        let q = 1.006 + 0.0536 * wc - 0.095 * wc2 - 0.05 * wc2 * wc2;
        let drive = if drive > 1.0 {
            1.0 + (drive - 1.0) * (1.0 - passband)
        } else {
            drive
        };
        Some(Self {
            alpha,
            feedback: 4.0 * resonance,
            q_adjust: q,
            passband,
            drive,
            mode,
        })
    }
}

#[derive(Default)]
struct Stage {
    input: f32,
    output: f32,
}

impl Stage {
    fn tick(&mut self, input: f32, alpha: f32) -> f32 {
        let delta = input * 0.769_230_8 + 0.23076923 * self.input - self.output;
        self.output = finite_sample(delta * alpha + self.output);
        self.input = input;
        self.output
    }
}

fn saturate(x: f32) -> f32 {
    if x > 3.0 {
        1.0
    } else if x < -3.0 {
        -1.0
    } else {
        let x2 = x * x;
        x * (27.0 + x2) / (27.0 + 9.0 * x2)
    }
}

fn mix(mode: Mode, u: f32, a: f32, b: f32, c: f32, d: f32) -> f32 {
    match mode {
        Mode::Low24 => d,
        Mode::Low12 => b,
        Mode::Band24 => (b + d) * 4.0 - c * 8.0,
        Mode::Band12 => (a - b) * 2.0,
        Mode::High24 => u + d - (a + c) * 4.0 + b * 6.0,
        Mode::High12 => u + b - a * 2.0,
    }
}

/// Four cascaded nonlinear stages, four source interpolation steps per sample.
#[derive(Default)]
pub struct Ladder {
    stages: [Stage; 4],
    previous: f32,
}

impl Ladder {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn tick(&mut self, input: f32, settings: Settings) -> f32 {
        let input = finite_sample(input).clamp(-1.0, 1.0) * settings.drive;
        let [a, b, c, d] = &mut self.stages;
        let mut total = 0.0;
        for i in 0..4 {
            let t = i as f32 * 0.25;
            let x = t * self.previous + (1.0 - t) * input;
            let u = saturate(
                x - (d.output - settings.passband * x) * settings.feedback * settings.q_adjust,
            );
            let one = a.tick(u, settings.alpha);
            let two = b.tick(one, settings.alpha);
            let three = c.tick(two, settings.alpha);
            let four = d.tick(three, settings.alpha);
            total += mix(settings.mode, u, one, two, three, four) * 0.25;
        }
        self.previous = input;
        finite_sample(total)
    }
}
