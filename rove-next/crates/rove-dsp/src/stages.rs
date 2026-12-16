// Copyright 2017 Emilie Gillet.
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
//! Stages phase-warp law and a ROVE six-segment control generator.
//! Explicit frame counts replace the module's rate LUT and patch autodetection.
use crate::stmlib::Gate;

pub const SEGMENTS: usize = 6;

pub fn warp_phase(mut t: f32, curve: f32) -> Option<f32> {
    if !(0.0..=1.0).contains(&t) || !(0.0..=1.0).contains(&curve) {
        return None;
    }
    let curve = curve - 0.5;
    let flip = curve < 0.0;
    if flip {
        t = 1.0 - t;
    }
    let a = 128.0 * curve * curve;
    t = (1.0 + a) * t / (1.0 + a * t);
    if flip {
        t = 1.0 - t;
    }
    Some(t)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Ramp,
    Hold,
    Step,
}

#[derive(Clone, Copy, Debug)]
pub struct Segment {
    kind: Kind,
    target: f32,
    frames: u32,
    curve: f32,
}

impl Segment {
    pub fn new(kind: Kind, target: f32, frames: u32, curve: f32) -> Option<Self> {
        if !(-1.0..=1.0).contains(&target)
            || !(1..=5_760_000).contains(&frames)
            || !(0.0..=1.0).contains(&curve)
        {
            return None;
        }
        Some(Self {
            kind,
            target,
            frames,
            curve,
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Program {
    segments: [Segment; SEGMENTS],
    count: usize,
    looping: bool,
    sustain: Option<usize>,
}

impl Program {
    pub fn new(
        segments: [Segment; SEGMENTS],
        count: usize,
        looping: bool,
        sustain: Option<usize>,
    ) -> Option<Self> {
        if !(1..=SEGMENTS).contains(&count) || sustain.is_some_and(|s| s >= count) {
            return None;
        }
        Some(Self {
            segments,
            count,
            looping,
            sustain,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Output {
    pub value: f32,
    pub phase: f32,
    pub segment: usize,
    pub complete: bool,
}

#[derive(Default)]
pub struct Generator {
    active: bool,
    index: usize,
    elapsed: u32,
    start: f32,
    value: f32,
}

impl Generator {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn tick(&mut self, program: &Program, gate: Gate, reset: bool) -> Output {
        if reset {
            self.reset();
            return Output::default();
        }
        if gate == Gate::Rising {
            self.active = true;
            self.index = 0;
            self.elapsed = 0;
            self.start = self.value;
        }
        if !self.active {
            return Output {
                value: self.value,
                ..Output::default()
            };
        }
        if self.index >= program.count {
            self.index = 0;
            self.elapsed = 0;
            self.start = self.value;
        }
        let Some(segment) = program.segments.get(self.index).copied() else {
            self.reset();
            return Output::default();
        };
        let duration = if segment.kind == Kind::Step {
            1
        } else {
            segment.frames
        };
        self.elapsed = self.elapsed.saturating_add(1).min(duration);
        let phase = self.elapsed as f32 / duration as f32;
        self.value = match segment.kind {
            Kind::Ramp => {
                let t = warp_phase(phase, segment.curve).unwrap_or(phase);
                self.start + (segment.target - self.start) * t
            }
            Kind::Hold | Kind::Step => segment.target,
        };
        let sustain =
            program.sustain == Some(self.index) && matches!(gate, Gate::High | Gate::Rising);
        let mut output = Output {
            value: self.value,
            phase,
            segment: self.index,
            complete: false,
        };
        if self.elapsed == duration && !sustain {
            self.elapsed = 0;
            self.start = self.value;
            self.index += 1;
            if self.index == program.count {
                output.complete = true;
                self.index = 0;
                self.active = program.looping;
            }
        }
        output
    }
}
