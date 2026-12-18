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
//! Soundpipe slice.c and tblrec.c at 3efb43bdabd0ed23b17c694292b5a79f1692a3ea.

/// Indexed one-shot slices defined by strictly increasing sample offsets.
/// The last marker extends to the end of the source buffer.
pub struct SlicePlayer<'a> {
    samples: &'a [f32],
    markers: &'a [usize],
    position: usize,
    end: usize,
}

impl<'a> SlicePlayer<'a> {
    pub fn new(samples: &'a [f32], markers: &'a [usize]) -> Option<Self> {
        if !(1..=16_777_216).contains(&samples.len())
            || !(1..=65_536).contains(&markers.len())
            || samples.iter().any(|v| !(-16.0..=16.0).contains(v))
            || markers.iter().any(|&v| v >= samples.len())
            || markers
                .windows(2)
                .any(|pair| matches!(pair, [a, b] if a >= b))
        {
            return None;
        }
        Some(Self {
            samples,
            markers,
            position: 0,
            end: 0,
        })
    }

    pub fn trigger(&mut self, index: usize) -> bool {
        let Some(&start) = self.markers.get(index) else {
            return false;
        };
        self.end = self
            .markers
            .get(index + 1)
            .copied()
            .unwrap_or(self.samples.len());
        self.position = start;
        true
    }

    pub fn stop(&mut self) {
        self.position = self.end;
    }

    pub fn tick(&mut self) -> f32 {
        if self.position >= self.end {
            return 0.0;
        }
        let sample = self.samples.get(self.position).copied().unwrap_or(0.0);
        self.position += 1;
        sample
    }
}

/// Toggle capture on each trigger. The ring overwrites old samples when full.
/// On restart, logical validity resets without clearing the entire table.
/// The input passes through; capture does not allocate or expose stale tails.
pub struct TableRecorder<'a> {
    buffer: &'a mut [f32],
    write: usize,
    valid: usize,
    recording: bool,
}

impl<'a> TableRecorder<'a> {
    pub fn new(buffer: &'a mut [f32]) -> Option<Self> {
        if !(1..=16_777_216).contains(&buffer.len()) {
            return None;
        }
        Some(Self {
            buffer,
            write: 0,
            valid: 0,
            recording: false,
        })
    }

    pub fn toggle(&mut self) {
        self.recording = !self.recording;
        if self.recording {
            self.write = 0;
            self.valid = 0;
        }
    }

    pub fn tick(&mut self, input: f32) -> Option<f32> {
        if !(-16.0..=16.0).contains(&input) {
            return None;
        }
        if self.recording {
            *self.buffer.get_mut(self.write)? = input;
            self.write = (self.write + 1) % self.buffer.len();
            self.valid = (self.valid + 1).min(self.buffer.len());
        }
        Some(input)
    }

    /// Return the recorded span as chronological segments; no copy or clear.
    pub fn recorded(&self) -> (&[f32], &[f32]) {
        if self.valid < self.buffer.len() {
            return (self.buffer.get(..self.valid).unwrap_or(&[]), &[]);
        }
        let first = self.buffer.get(self.write..).unwrap_or(&[]);
        let second = self.buffer.get(..self.write).unwrap_or(&[]);
        (first, second)
    }
}
