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

//! Adapted sndkit bitosc, sparse and tsmp, pinned f85a5437de51a6f142e4e0c637e7b28aa770c11a.

/// Packed bipolar waveform. The low bit comes first; phase 1 reads the last
/// bit. Unsigned shifts also support bit 31 without the C signed-shift issue.
pub fn bit_oscillator(phase: f32, word: u32, bits: u8) -> Option<f32> {
    if !(0.0..=1.0).contains(&phase) || !(1..=32).contains(&bits) {
        return None;
    }
    let index = ((phase * f32::from(bits)) as u32).min(u32::from(bits) - 1);
    Some(if (word >> index) & 1 == 0 { -1.0 } else { 1.0 })
}

/// Seeded bipolar sparse impulses. One draw per sample, a second on an
/// event. Probability is event density / sample rate; no shared RNG.
pub struct SparseImpulse {
    state: u32,
    initial: u32,
}

impl SparseImpulse {
    pub fn new(seed: u32) -> Self {
        let seed = seed & 0x7fff_ffff;
        Self {
            state: seed,
            initial: seed,
        }
    }

    pub fn reset(&mut self) {
        self.state = self.initial;
    }

    fn draw(&mut self) -> f32 {
        self.state = self.state.wrapping_mul(1_103_515_245).wrapping_add(12_345) & 0x7fff_ffff;
        self.state as f32 / 2_147_483_648.0
    }

    pub fn tick(&mut self, probability: f32) -> Option<f32> {
        if !(0.0..=1.0).contains(&probability) {
            return None;
        }
        let r = self.draw();
        // Preserve the pinned source's f32 threshold, including rounding.
        Some(if r < probability {
            2.0 * self.draw() - 1.0
        } else {
            0.0
        })
    }
}

/// Forward retriggerable one-shot with linearly interpolated borrowed samples.
/// The final isolated endpoint is silent, matching the original tsmp.
pub struct TriggeredSample<'a> {
    samples: &'a [f32],
    position: Option<f64>,
}

impl<'a> TriggeredSample<'a> {
    /// Validate the immutable table once, outside sample processing.
    pub fn new(samples: &'a [f32]) -> Option<Self> {
        if !(2..=16_777_216).contains(&samples.len())
            || samples
                .iter()
                .any(|sample| !(-16.0..=16.0).contains(sample))
        {
            return None;
        }
        Some(Self {
            samples,
            position: None,
        })
    }

    pub fn reset(&mut self) {
        self.position = None;
    }

    /// A zero rate holds the current sample; a trigger restarts at sample 0.
    pub fn tick(&mut self, trigger: bool, rate: f32) -> Option<f32> {
        if !(0.0..=16.0).contains(&rate) {
            return None;
        }
        if trigger {
            self.position = Some(0.0);
        }
        let Some(position) = self.position else {
            return Some(0.0);
        };
        let last = (self.samples.len() - 1) as f64;
        if position >= last {
            self.position = None;
            return Some(0.0);
        }
        let index = position as usize;
        let fraction = position - index as f64;
        let first = *self.samples.get(index)?;
        let second = *self.samples.get(index + 1)?;
        self.position = Some(position + f64::from(rate));
        Some((f64::from(first) + f64::from(second - first) * fraction) as f32)
    }
}
