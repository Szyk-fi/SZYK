// Copyright 2012 Emilie Gillet.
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

//! Fixed-point Braids pitch and sine/triangle folding primitives.
//! Pinned upstream analog_oscillator.cc and macro_oscillator.cc.
//! Inputs are explicit per sample; no block interpolation or native
//! 96 kHz to host resampling is implied by these primitives.
mod tables;

pub const NATIVE_RATE: u32 = 96_000;

/// MIDI pitch in 1/128 semitone units. Host clamps to 0..127.992.
pub fn phase_increment(pitch: i16) -> Option<u32> {
    if !(0..16384).contains(&pitch) {
        return None;
    }
    let distance = 16384 - i32::from(pitch);
    let shifts = (distance + 1535) / 1536;
    let reference = (shifts * 1536 - distance) as usize;
    let a = *tables::PITCH.get(reference >> 4)?;
    let b = *tables::PITCH.get((reference >> 4) + 1)?;
    let interpolated = u64::from(a) + ((u64::from(b - a) * (reference & 15) as u64) >> 4);
    Some((interpolated as u32) >> shifts)
}

fn interpolate(table: &[i16; 257], index: usize, fraction: i64, bits: u32) -> Option<i16> {
    let a = i64::from(*table.get(index)?);
    let b = i64::from(*table.get(index + 1)?);
    Some((a + (((b - a) * fraction) >> bits)) as i16)
}

pub fn sine(phase: u32) -> i16 {
    interpolate(
        &tables::SINE,
        (phase >> 24) as usize,
        i64::from((phase >> 8) & 65535),
        16,
    )
    .unwrap_or(0)
}

pub fn triangle(phase: u32) -> i16 {
    let p = (phase >> 16) as u16;
    let folded = p.wrapping_mul(2) ^ if p & 0x8000 != 0 { 0xffff } else { 0 };
    folded.wrapping_add(32768) as i16
}

fn fold(sample: i16, parameter: u16, table: &[i16; 257]) -> i16 {
    let gain = 2048 + ((i32::from(parameter) * 30720) >> 15);
    let scaled = ((i32::from(sample) * gain) >> 15) + 32768;
    interpolate(table, (scaled >> 8) as usize, i64::from(scaled & 255), 8).unwrap_or(0)
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FoldOscillator {
    phase: u32,
}

impl FoldOscillator {
    pub fn reset(&mut self) {
        self.phase = 0;
    }

    /// The original two half-increment evaluations and signed shifts.
    /// Both waves share the same reset and phase increment. Timbre and
    /// balance use the original unsigned 15-bit control range.
    pub fn tick(&mut self, pitch: i16, timbre: u16, balance: u16, sync: bool) -> Option<i16> {
        if timbre > 32767 || balance > 32767 {
            return None;
        }
        let increment = phase_increment(pitch)?;
        let attenuation = |note: i32, slope: i32| {
            (32767 - slope * (i32::from(pitch) - (note << 7))).clamp(0, 32767)
        };
        let sine_parameter = ((i32::from(timbre) * attenuation(92, 6)) >> 15) as u16;
        let tri_parameter = ((i32::from(timbre) * attenuation(80, 7)) >> 15) as u16;
        if sync {
            self.phase = 0;
        }
        let mut a = 0i32;
        let mut b = 0i32;
        for _ in 0..2 {
            self.phase = self.phase.wrapping_add(increment >> 1);
            a += i32::from(fold(sine(self.phase), sine_parameter, &tables::SINE_FOLD)) >> 1;
            b += i32::from(fold(triangle(self.phase), tri_parameter, &tables::TRI_FOLD)) >> 1;
        }
        let mix = i64::from(balance) * 2;
        Some(((i64::from(a) * (65535 - mix) + i64::from(b) * mix) >> 16) as i16)
    }
}
