// DaisySP, copyright (c) 2020 Electrosmith, Corp.
//
// Published under the MIT license:
//
// Permission is hereby granted, free of charge, to any person obtaining a copy
// of this software and associated documentation files (the "Software"), to deal
// in the Software without restriction, including without limitation the rights
// to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
// copies of the Software, and to permit persons to whom the Software is
// furnished to do so, subject to the following conditions:
//
// The above copyright notice and this permission notice shall be included in all
// copies or substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
// AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
// OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
// SOFTWARE.
//
// -------------------------------------------------------------------------------
//
// Plaits, copyright 2016 Emilie Gillet (emilie.o.gillet@gmail.com)
//
// Published under the MIT license:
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
// -------------------------------------------------------------------------------
//
// Soundpipe, copyright 2015 Paul Batchelor
//
// Published under the MIT license:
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
//! Pinned DaisySP effects/utility subset: decimator, wavefolder, overdrive
//! and sample/track-and-hold. Additional copyright: Nick Donaldson (2020).
//! Explicit range validation and initialized state are host adaptations.
pub mod autowah;
pub mod creative;
pub mod curved_ad;
pub mod drip;
pub mod fade;
pub mod filters;
pub mod formants;
pub mod fractal;
pub mod modulated_delay;
pub mod particle;
pub mod phaser;
pub mod rate_reducer;

#[cfg(test)]
mod reference_tests;

#[cfg(test)]
mod expansion_tests;

use crate::finite_sample;

#[derive(Clone, Copy, Debug)]
pub struct Decimator {
    held: f32,
    counter: u32,
    downsample: f32,
    bits: u32,
    overflow: f32,
    smooth: bool,
}

impl Default for Decimator {
    fn default() -> Self {
        Self {
            held: 0.0,
            counter: 0,
            downsample: 1.0,
            bits: 0,
            overflow: 2.0,
            smooth: false,
        }
    }
}

impl Decimator {
    pub fn configure(&mut self, downsample: f32, crush: f32, smooth: bool) -> bool {
        if !(0.0..=1.0).contains(&downsample) || !(0.0..=1.0).contains(&crush) {
            return false;
        }
        self.downsample = downsample;
        self.bits = (crush * 16.0) as u32;
        self.overflow = 2.0 - crush * 16.0 + self.bits as f32;
        self.smooth = smooth;
        true
    }

    pub fn tick(&mut self, input: f32) -> f32 {
        let threshold = (self.downsample * self.downsample * 96.0) as u32;
        self.counter += 1;
        if self.counter > threshold {
            self.counter = 0;
            self.held = finite_sample(input).clamp(-1.0, 1.0);
        }
        let (scale, shift) = if self.smooth {
            (65536.0 * self.overflow, self.bits + 1)
        } else {
            (65536.0, self.bits)
        };
        let code = (self.held * scale) as i32;
        ((code >> shift) << shift) as f32 / scale
    }
}

/// Source triangular folder, including negative (through-zero) gain.
pub fn wavefold(input: f32, gain: f32, offset: f32) -> Option<f32> {
    if !(-1.0..=1.0).contains(&input)
        || !(-32.0..=32.0).contains(&gain)
        || !(-1.0..=1.0).contains(&offset)
    {
        return None;
    }
    let input = (input + offset) * gain;
    let coordinate = (input + 1.0) * 0.5;
    let truncated = coordinate as i32;
    let floor = if coordinate < truncated as f32 {
        truncated - 1
    } else {
        truncated
    };
    let sign = if floor % 2 == 0 { 1.0 } else { -1.0 };
    Some(sign * (input - 2.0 * floor as f32))
}

fn clip(x: f32) -> f32 {
    if x < -3.0 {
        -1.0
    } else if x > 3.0 {
        1.0
    } else {
        x * (27.0 + x * x) / (27.0 + 9.0 * x * x)
    }
}

/// Source overdrive transfer and compensation, originally from Plaits.
#[derive(Clone, Copy, Debug)]
pub struct Overdrive {
    pre: f32,
    post: f32,
}

impl Overdrive {
    pub fn new(drive: f32) -> Option<Self> {
        if !(0.0..=1.0).contains(&drive) {
            return None;
        }
        let d = 2.0 * drive;
        let d2 = d * d;
        let a = d * 0.5;
        let b = d2 * d2 * d * 24.0;
        let pre = a + (b - a) * d2;
        let squashed = d * (2.0 - d);
        let post = 1.0 / clip(0.33 + squashed * (pre - 0.33));
        Some(Self { pre, post })
    }

    pub fn tick(self, input: f32) -> f32 {
        clip(self.pre * finite_sample(input).clamp(-1.0, 1.0)) * self.post
    }
}

/// Both hold paths update in parallel exactly as in the DaisySP utility.
#[derive(Default)]
pub struct SampleHold {
    sample: f32,
    track: f32,
    previous: bool,
}

impl SampleHold {
    pub fn tick(&mut self, trigger: bool, input: f32) -> [f32; 2] {
        let input = finite_sample(input);
        if trigger {
            if !self.previous {
                self.sample = input;
            }
            self.track = input;
        }
        self.previous = trigger;
        [self.sample, self.track]
    }
}

/// DaisySP Dust, ported by Ben Sergentanis from Emilie Gillet's Plaits.
/// Copyright (c) 2020 Electrosmith, Corp, Emilie Gillet; MIT.
/// Uses an instance-local stmlib random stream instead of libc rand().
pub struct Dust {
    random: crate::stmlib::Random,
}

impl Dust {
    pub fn new(seed: u32) -> Self {
        Self {
            random: crate::stmlib::Random::new(seed),
        }
    }

    pub fn tick(&mut self, density: f32) -> Option<f32> {
        if !(0.0..=1.0).contains(&density) {
            return None;
        }
        let density = density * 0.3;
        let random = self.random.unit();
        Some(if density > 0.0 && random < density {
            random / density
        } else {
            0.0
        })
    }
}

/// DaisySP Tremolo gain law (Electrosmith, 2020; MIT).
/// The caller supplies its normalized bipolar oscillator sample.
pub fn tremolo_gain(oscillator: f32, depth: f32) -> Option<f32> {
    if !(-1.0..=1.0).contains(&oscillator) || !(0.0..=1.0).contains(&depth) {
        return None;
    }
    let depth = depth * 0.5;
    Some(1.0 - depth + oscillator * depth)
}
