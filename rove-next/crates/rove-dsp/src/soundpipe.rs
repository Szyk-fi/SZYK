// The MIT License (MIT)
//
// Copyright (c) 2020 Paul Batchelor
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
//! Pinned Soundpipe modules/samphold.c and modules/port.c.
//! Coefficient preparation stays outside the sample-domain no_std library.
use crate::finite_sample;

/// Unlike edge-triggered sample-and-hold, this updates on every nonzero trigger.
#[derive(Default)]
pub struct TrackHold {
    value: f32,
}

impl TrackHold {
    pub fn tick(&mut self, trigger: f32, input: f32) -> f32 {
        if finite_sample(trigger) != 0.0 {
            self.value = finite_sample(input);
        }
        self.value
    }
}

/// Original half-time smoothing recurrence with a supplied prepared pole.
pub struct Port {
    pole: f32,
    value: f32,
}

impl Port {
    pub fn new(pole: f32) -> Option<Self> {
        (0.0..1.0).contains(&pole).then_some(Self { pole, value: 0.0 })
    }

    pub fn set_pole(&mut self, pole: f32) -> bool {
        if !(0.0..1.0).contains(&pole) {
            return false;
        }
        self.pole = pole;
        true
    }

    pub fn reset(&mut self, value: f32) {
        self.value = finite_sample(value);
    }

    pub fn tick(&mut self, input: f32) -> f32 {
        self.value = finite_sample((1.0 - self.pole) * finite_sample(input) + self.pole * self.value);
        self.value
    }
}
