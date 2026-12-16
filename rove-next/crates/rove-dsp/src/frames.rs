// Copyright 2013 Emilie Gillet.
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
//! Frames keyframe interpolation and original easing resources.
//! No hardware DAC calibration or flash storage; the host owns persistence.
mod bounce;
mod quartic_in;
mod quartic_out;
mod sine;

pub const CHANNELS: usize = 4;
pub const CAPACITY: usize = 64;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Curve {
    Step,
    #[default]
    Linear,
    QuarticIn,
    QuarticOut,
    Sine,
    Bounce,
}

pub fn ease(from: u16, to: u16, scale: u16, curve: Curve) -> u16 {
    // Exact endpoints, including full scale, avoid reading beyond the LUT.
    if scale == 0 {
        return from;
    }
    if scale == u16::MAX {
        return to;
    }
    let table = match curve {
        Curve::QuarticIn => Some(&quartic_in::DATA),
        Curve::QuarticOut => Some(&quartic_out::DATA),
        Curve::Sine => Some(&sine::DATA),
        Curve::Bounce => Some(&bounce::DATA),
        _ => None,
    };
    let shaped = if let Some(table) = table {
        let index = usize::from(scale >> 6);
        let a = i64::from(table.get(index).copied().unwrap_or(0));
        let b = i64::from(table.get(index + 1).copied().unwrap_or(65535));
        let fraction = i64::from((u32::from(scale) << 10) & 65535);
        a + ((((b - a) >> 1) * fraction) >> 15)
    } else if curve == Curve::Step {
        if scale < 32768 {
            0
        } else {
            65535
        }
    } else {
        i64::from(scale)
    };
    let from = i64::from(from);
    (from + (((i64::from(to) - from) * (shaped >> 1)) >> 15)).clamp(0, 65535) as u16
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Frame {
    pub timestamp: u16,
    pub levels: [u16; CHANNELS],
}

pub struct Keyframes {
    frames: [Frame; CAPACITY],
    count: usize,
}

impl Default for Keyframes {
    fn default() -> Self {
        Self {
            frames: [Frame::default(); CAPACITY],
            count: 0,
        }
    }
}

impl Keyframes {
    pub fn len(&self) -> usize {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub fn frames(&self) -> &[Frame] {
        self.frames.get(..self.count).unwrap_or(&[])
    }

    /// Sorted insertion or replacement, including an existing full bank.
    pub fn insert(&mut self, frame: Frame) -> bool {
        let index = self
            .frames()
            .partition_point(|f| f.timestamp < frame.timestamp);
        if let Some(existing) = self
            .frames
            .get_mut(index)
            .filter(|existing| index < self.count && existing.timestamp == frame.timestamp)
        {
            *existing = frame;
            return true;
        }
        if self.count == CAPACITY {
            return false;
        }
        self.frames.copy_within(index..self.count, index + 1);
        if let Some(slot) = self.frames.get_mut(index) {
            *slot = frame;
            self.count += 1;
            true
        } else {
            false
        }
    }

    pub fn remove(&mut self, timestamp: u16) -> bool {
        let index = self.frames().partition_point(|f| f.timestamp < timestamp);
        if !self
            .frames()
            .get(index)
            .is_some_and(|f| f.timestamp == timestamp)
        {
            return false;
        }
        self.frames.copy_within(index + 1..self.count, index);
        self.count -= 1;
        true
    }

    /// Clamp outside the first/last frame and preserve exact keyframe values.
    pub fn evaluate(
        &self,
        timestamp: u16,
        curves: [Curve; CHANNELS],
        immediate: [u16; CHANNELS],
    ) -> [u16; CHANNELS] {
        let frames = self.frames();
        let index = frames.partition_point(|f| f.timestamp < timestamp);
        match (
            index.checked_sub(1).and_then(|i| frames.get(i)),
            frames.get(index),
        ) {
            (None, None) => immediate,
            (Some(a), None) => a.levels,
            (None, Some(b)) => b.levels,
            (Some(a), Some(b)) => {
                if timestamp == b.timestamp {
                    return b.levels;
                }
                let span = u32::from(b.timestamp - a.timestamp);
                let scale = ((u32::from(timestamp - a.timestamp) << 16) / span) as u16;
                let mut out = [0; CHANNELS];
                for (((slot, from), to), curve) in
                    out.iter_mut().zip(a.levels).zip(b.levels).zip(curves)
                {
                    *slot = ease(from, to, scale, curve);
                }
                out
            }
        }
    }
}
