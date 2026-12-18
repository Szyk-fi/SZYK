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
//! Soundpipe reverse.c, rpt.c and smoothdelay.c at
//! 3efb43bdabd0ed23b17c694292b5a79f1692a3ea. All buffers are caller-owned.

/// Source mirrored read/write ring. Length must be even; the two halves
/// alternate between capture and reverse playback. Initialize off callback.
pub struct ReverseBuffer<'a> {
    buffer: &'a mut [f32],
    position: usize,
}

impl<'a> ReverseBuffer<'a> {
    pub fn new(buffer: &'a mut [f32]) -> Option<Self> {
        if !(2..=2_097_152).contains(&buffer.len()) || !buffer.len().is_multiple_of(2) {
            return None;
        }
        buffer.fill(0.0);
        Some(Self {
            buffer,
            position: 0,
        })
    }

    pub fn tick(&mut self, input: f32) -> Option<f32> {
        if !(-16.0..=16.0).contains(&input) {
            return None;
        }
        let output = *self.buffer.get(self.position)?;
        let opposite = self.buffer.len() - 1 - self.position;
        *self.buffer.get_mut(opposite)? = input;
        self.position = (self.position + 1) % self.buffer.len();
        Some(output)
    }
}

/// Triggered beat repeat: capture one exact period while passing audio,
/// repeat that period N more times, then return to dry. Unlike source rpt,
/// capture/replay lengths cannot change while running or outgrow the buffer.
pub struct BeatRepeat<'a> {
    buffer: &'a mut [f32],
    length: usize,
    position: usize,
    repeats: u16,
    capturing: bool,
}

impl<'a> BeatRepeat<'a> {
    pub fn new(buffer: &'a mut [f32]) -> Option<Self> {
        if !(1..=1_048_576).contains(&buffer.len()) {
            return None;
        }
        Some(Self {
            buffer,
            length: 0,
            position: 0,
            repeats: 0,
            capturing: false,
        })
    }

    pub fn trigger(&mut self, length: usize, repeats: u16) -> bool {
        if !(1..=self.buffer.len()).contains(&length) || repeats > 128 {
            return false;
        }
        self.length = length;
        self.position = 0;
        self.repeats = repeats;
        self.capturing = true;
        true
    }

    pub fn stop(&mut self) {
        self.capturing = false;
        self.repeats = 0;
    }

    pub fn tick(&mut self, input: f32) -> Option<f32> {
        if !(-16.0..=16.0).contains(&input) {
            return None;
        }
        if self.capturing {
            *self.buffer.get_mut(self.position)? = input;
            self.position += 1;
            if self.position == self.length {
                self.position = 0;
                self.capturing = false;
            }
            return Some(input);
        }
        if self.repeats == 0 {
            return Some(input);
        }
        let output = *self.buffer.get(self.position)?;
        self.position += 1;
        if self.position == self.length {
            self.position = 0;
            self.repeats -= 1;
        }
        Some(output)
    }
}

/// Click-reduced changes between integer delay taps. Adapted from
/// smoothdelay's two-buffer crossfade: both taps read one continuous ring,
/// and use one blended feedback path. No mass clearing in tick.
pub struct SmoothDelay<'a> {
    buffer: &'a mut [f32],
    write: usize,
    from: usize,
    to: usize,
    fade: u32,
    elapsed: u32,
}

impl<'a> SmoothDelay<'a> {
    pub fn new(buffer: &'a mut [f32], delay: usize) -> Option<Self> {
        if !(2..=2_097_152).contains(&buffer.len()) || !(1..buffer.len()).contains(&delay) {
            return None;
        }
        buffer.fill(0.0);
        Some(Self {
            buffer,
            write: 0,
            from: delay,
            to: delay,
            fade: 0,
            elapsed: 0,
        })
    }

    /// Reject changes during a crossfade rather than abruptly switching taps.
    /// A zero transition duration takes effect immediately.
    pub fn retune(&mut self, delay: usize, fade: u32) -> bool {
        if !(1..self.buffer.len()).contains(&delay) || self.elapsed < self.fade {
            return false;
        }
        self.from = if fade == 0 { delay } else { self.to };
        self.to = delay;
        self.fade = fade;
        self.elapsed = 0;
        true
    }

    pub fn tick(&mut self, input: f32, feedback: f32) -> Option<f32> {
        if !(-16.0..=16.0).contains(&input) || !(-0.99..=0.99).contains(&feedback) {
            return None;
        }
        let length = self.buffer.len();
        let a = *self
            .buffer
            .get((self.write + length - self.from) % length)?;
        let b = *self.buffer.get((self.write + length - self.to) % length)?;
        let mix = if self.elapsed < self.fade {
            let value = f64::from(self.elapsed) / f64::from(self.fade);
            self.elapsed += 1;
            value as f32
        } else {
            1.0
        };
        let output = a + (b - a) * mix;
        *self.buffer.get_mut(self.write)? = (input + output * feedback).clamp(-32.0, 32.0);
        self.write = (self.write + 1) % length;
        Some(output)
    }
}
