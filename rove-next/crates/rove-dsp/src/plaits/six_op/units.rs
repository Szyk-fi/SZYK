// Copyright 2021 Emilie Gillet.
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
//! Pinned dx_units.h/.cc, with bounded IEEE-754 exponent arithmetic.
use crate::stmlib::units::semitones_to_ratio_safe;

const COARSE: [u32; 32] = [
    0xc140_0000,
    0x0000_0000,
    0x4140_0000,
    0x4198_280a,
    0x41c0_0000,
    0x41de_e7b4,
    0x41f8_280a,
    0x4206_c0c7,
    0x4210_0000,
    0x4218_280a,
    0x421f_73da,
    0x4226_0d7f,
    0x422c_1405,
    0x4231_9f01,
    0x4236_c0c7,
    0x423b_87df,
    0x4240_0000,
    0x4244_32be,
    0x4248_280a,
    0x424b_e688,
    0x424f_73da,
    0x4252_d4cc,
    0x4256_0d7f,
    0x4259_2187,
    0x425c_1405,
    0x425e_e7b4,
    0x4261_9f01,
    0x4264_3c0f,
    0x4266_c0c7,
    0x4269_2edf,
    0x426b_87df,
    0x426d_cd2a,
];
const AMP_MOD_SENSITIVITY: [u32; 4] = [0x0000_0000, 0x3e84_816f, 0x3eda_d42c, 0x3f80_0000];
const PITCH_MOD_SENSITIVITY: [u32; 8] = [
    0x0000_0000,
    0x3da0_0000,
    0x3e20_0000,
    0x3e84_0000,
    0x3edc_0000,
    0x3f38_0000,
    0x3f99_0000,
    0x4000_0000,
];
const CUBE_ROOT: [u32; 17] = [
    0x0000_0000,
    0x3ecb_3001,
    0x3f00_0000,
    0x3f12_8604,
    0x3f21_451d,
    0x3f2d_b909,
    0x3f38_9ba6,
    0x3f42_577d,
    0x3f4b_2ff8,
    0x3f53_52c9,
    0x3f5a_e080,
    0x3f61_f13c,
    0x3f68_976a,
    0x3f6e_e178,
    0x3f74_daef,
    0x3f7a_8d31,
    0x3f80_0000,
];

pub fn pow2_linear(x: f32) -> Option<f32> {
    if !(-120.0..=120.0).contains(&x) {
        return None;
    }
    Some(f32::from_bits(((127.0 + x) * 8_388_608.0) as u32))
}

pub fn pow2(x: f32) -> Option<f32> {
    if !(-120.0..=120.0).contains(&x) {
        return None;
    }
    let i = x as i32 - i32::from(x < 0.0);
    let f = x - i as f32;
    let mantissa = 1.0 + f * (0.6565 + f * 0.3435);
    Some(f32::from_bits(
        mantissa.to_bits().wrapping_add((i << 23) as u32),
    ))
}

pub fn operator_level(level: u8) -> i32 {
    let v = i32::from(level.min(99));
    if v < 15 {
        (v * (36 - v)) >> 3
    } else if v < 20 {
        27 + v
    } else {
        v + 28
    }
}

pub fn pitch_level(level: u8) -> f32 {
    let l = (f32::from(level.min(99)) - 50.0) / 32.0;
    let tail = ((l + 0.02).abs() - 1.0).max(0.0);
    l * (1.0 + tail * tail * 5.3056)
}

pub fn operator_increment(rate: u8) -> f32 {
    let r = (u32::from(rate.min(99)) * 41) >> 6;
    ((4 + (r & 3)) << (2 + (r >> 2))) as f32 / 16_777_216.0
}

pub fn pitch_increment(rate: u8) -> f32 {
    let r = f32::from(rate.min(99)) * 0.01;
    (1.0 + 192.0 * r * (r * r * r * r + 0.3333)) / (21.3 * 44_100.0)
}

pub fn lfo_frequency(rate: u8) -> f32 {
    let r = if rate == 0 {
        1
    } else {
        (u32::from(rate.min(99)) * 165) >> 6
    };
    let scale = if r < 160 { 11 } else { 11 + ((r - 160) >> 4) };
    (r * scale) as f32 * 0.005865
}

pub fn lfo_delay(delay: u8) -> [f32; 2] {
    if delay == 0 {
        return [100_000.0; 2];
    }
    let d = 99 - u32::from(delay.min(99));
    let d = (16 + (d & 15)) << (1 + (d >> 4));
    [
        d as f32 * 0.005865,
        (d & 0xff80).max(0x80) as f32 * 0.005865,
    ]
}

pub fn normalize_velocity(velocity: f32) -> Option<f32> {
    if !(0.0..=1.0).contains(&velocity) {
        return None;
    }
    let x = velocity * 16.0;
    let i = x as usize;
    let a = f32::from_bits(*CUBE_ROOT.get(i)?);
    let b = f32::from_bits(*CUBE_ROOT.get((i + 1).min(16))?);
    Some(16.0 * (a + (b - a) * (x - i as f32) - 0.918))
}

pub fn rate_scaling(note: f32, scaling: u8) -> Option<f32> {
    pow2_linear(f32::from(scaling.min(7)) * (note * 0.33333 - 7.0) * 0.03125)
}

pub fn amp_sensitivity(index: u8) -> Option<f32> {
    Some(f32::from_bits(
        *AMP_MOD_SENSITIVITY.get(usize::from(index))?,
    ))
}

pub fn pitch_sensitivity(index: u8) -> Option<f32> {
    Some(f32::from_bits(
        *PITCH_MOD_SENSITIVITY.get(usize::from(index))?,
    ))
}

pub fn keyboard_scaling(note: f32, breakpoint: u8, depths: [u8; 2], curves: [u8; 2]) -> f32 {
    let x = note - f32::from(breakpoint) - 15.0;
    let [ld, rd] = depths;
    let [lc, rc] = curves;
    let (curve, depth) = if x > 0.0 { (rc, rd) } else { (lc, ld) };
    let mut t = x.abs();
    if curve == 1 || curve == 2 {
        t = (t * 0.010467).min(1.0);
        t = t * t * t * 96.0;
    }
    if curve < 2 {
        t = -t;
    }
    t * f32::from(depth) * 0.02677
}

pub fn frequency_ratio(mode: u8, coarse: u8, fine: u8, detune: u8) -> Option<f32> {
    if mode > 1 || coarse > 31 || fine > 99 || detune > 14 {
        return None;
    }
    let base = if mode == 0 {
        f32::from_bits(*COARSE.get(usize::from(coarse))?)
    } else {
        f32::from(u16::from(coarse & 3) * 100 + u16::from(fine)) * 0.39864
    };
    let multiplier = if mode == 0 {
        1.0 + 0.01 * f32::from(fine)
    } else {
        1.0
    };
    Some(semitones_to_ratio_safe(base + (f32::from(detune) - 7.0) * 0.015)? * multiplier)
}
