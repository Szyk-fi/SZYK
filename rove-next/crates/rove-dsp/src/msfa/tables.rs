// Copyright 2012 Google Inc.
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Shared integer pitch and level conversion, adapted from MSFA dx7note.cc,
//! freqlut.cc and exp2.cc at f67d41d313b7dc85f6fb99e79e515cc9d208cfff.
//! The fractional exponential table is normalized Q30; frequency is
//! derived from it with 64-bit division rather than a rate-specific LUT.

pub const OCTAVE: i32 = 1 << 24;
const MAX_INCREMENT: u32 = super::fm::MAX_INCREMENT;
const MAX_GAIN: i32 = super::fm::MAX_GAIN;
const COARSE: [i32; 32] = [
    -16777216, 0, 16777216, 26591258, 33554432, 38955489, 43368474, 47099600, 50331648, 53182516,
    55732705, 58039632, 60145690, 62083076, 63876816, 65546747, 67108864, 68576247, 69959732,
    71268397, 72509921, 73690858, 74816848, 75892776, 76922906, 77910978, 78860292, 79773775,
    80654032, 81503396, 82323963, 83117622,
];

const FINE: [i32; 100] = [
    0, 240842, 479311, 715453, 949314, 1180937, 1410364, 1637637, 1862796, 2085880, 2306926,
    2525972, 2743054, 2958205, 3171461, 3382855, 3592418, 3800183, 4006179, 4210437, 4412985,
    4613853, 4813067, 5010655, 5206643, 5401057, 5593922, 5785262, 5975102, 6163464, 6350371,
    6535847, 6719911, 6902587, 7083894, 7263853, 7442485, 7619807, 7795840, 7970602, 8144111,
    8316385, 8487441, 8657298, 8825970, 8993475, 9159829, 9325048, 9489146, 9652139, 9814042,
    9974869, 10134635, 10293353, 10451037, 10607700, 10763356, 10918018, 11071697, 11224407,
    11376159, 11526966, 11676839, 11825789, 11973829, 12120969, 12267219, 12412591, 12557096,
    12700743, 12843542, 12985504, 13126637, 13266953, 13406460, 13545168, 13683085, 13820221,
    13956584, 14092183, 14227027, 14361124, 14494482, 14627109, 14759014, 14890203, 15020685,
    15150468, 15279559, 15407964, 15535692, 15662750, 15789144, 15914881, 16039969, 16164413,
    16288221, 16411399, 16533954, 16655890,
];

const VELOCITY: [u8; 64] = [
    0, 70, 86, 97, 106, 114, 121, 126, 132, 138, 142, 148, 152, 156, 160, 163, 166, 170, 173,
    174, 178, 181, 184, 186, 189, 190, 194, 196, 198, 200, 202, 205, 206, 209, 211, 214, 216,
    218, 220, 222, 224, 225, 227, 229, 230, 232, 233, 235, 237, 238, 240, 241, 242, 243, 244,
    246, 246, 248, 249, 250, 251, 252, 253, 254,
];

const EXP_SCALE: [u8; 33] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 14, 16, 19, 23, 27, 33, 39, 47, 56, 66, 80, 94, 110, 126,
    142, 158, 174, 190, 206, 222, 238, 250,
];

const LEVEL: [i32; 20] = [
    0, 5, 9, 13, 17, 20, 23, 25, 27, 29, 31, 33, 35, 37, 39, 41, 42, 43, 45, 46,
];

/// Q30, 2^(1/1024); recurrence matches the scalar table preparation
/// within integer rounding. The last point is exactly 2.0.
const STEP: f64 = 1.000_677_130_693_066_4;

pub struct Tables {
    exp: [u32; 1025],
    rate: u32,
}

impl Tables {
    pub fn new(rate: u32) -> Option<Self> {
        if !(8000..=192000).contains(&rate) {
            return None;
        }
        let mut exp = [0; 1025];
        let mut value = f64::from(1_u32 << 30);
        for slot in &mut exp {
            *slot = (value + 0.5) as u32;
            value *= STEP;
        }
        *exp.last_mut()? = 1 << 31;
        Some(Self { exp, rate })
    }

    pub fn sample_rate(&self) -> u32 {
        self.rate
    }

    fn fractional(&self, x: i32) -> u64 {
        let index = ((x as u32 & 0x00ff_ffff) >> 14) as usize;
        let fraction = u64::from(x as u32 & 16383);
        let Some(&a) = self.exp.get(index) else {
            return 0;
        };
        let Some(&b) = self.exp.get(index + 1) else {
            return 0;
        };
        u64::from(a) + ((u64::from(b - a) * fraction) >> 14)
    }

    /// Converts Q24 log2(Hz) to a Q24 phase increment. Out-of-band
    /// frequencies clamp at Nyquist instead of overflowing the original LUT.
    pub fn increment(&self, log_hz: i32) -> u32 {
        let octave = log_hz >> 24;
        if octave < -24 {
            return 0;
        }
        if octave > 20 {
            return MAX_INCREMENT;
        }
        let shift = octave - 6;
        let base = self.fractional(log_hz);
        let scaled = if shift >= 0 {
            base << shift
        } else {
            base >> -shift
        };
        (scaled / u64::from(self.rate)).min(u64::from(MAX_INCREMENT)) as u32
    }

    /// Q24 log2 gain to Q24 linear gain. Saturates outside the accepted
    /// operator range; very small gains return zero without oversized shifts.
    pub fn gain(&self, log_gain: i32) -> i32 {
        let octave = log_gain >> 24;
        if octave < -24 {
            return 0;
        }
        if octave >= 3 {
            return MAX_GAIN;
        }
        (self.fractional(log_gain) >> (6 - octave)) as i32
    }
}

pub fn scale_level(level: u8) -> Option<i32> {
    match level {
        0..=19 => LEVEL.get(usize::from(level)).copied(),
        20..=99 => Some(28 + i32::from(level)),
        _ => None,
    }
}

pub fn scale_velocity(velocity: u8, sensitivity: u8) -> Option<i32> {
    if velocity > 127 || sensitivity > 7 {
        return None;
    }
    let raw = i32::from(*VELOCITY.get(usize::from(velocity >> 1))?) - 239;
    Some(((i32::from(sensitivity) * raw + 7) >> 3) * 16)
}

pub fn scale_rate(note: u8, sensitivity: u8) -> Option<u8> {
    if note > 127 || sensitivity > 7 {
        return None;
    }
    let x = (i32::from(note) / 3 - 7).clamp(0, 31);
    Some(((i32::from(sensitivity) * x) >> 3) as u8)
}

fn curve(group: i32, depth: u8, kind: u8) -> Option<i32> {
    let depth = i32::from(depth);
    let value = match kind {
        0 | 3 => (group * depth * 329) >> 12,
        1 | 2 => {
            let raw = i32::from(*EXP_SCALE.get((group as usize).min(EXP_SCALE.len() - 1))?);
            (raw * depth * 329) >> 15
        }
        _ => return None,
    };
    Some(if kind < 2 { -value } else { value })
}

pub fn key_level(note: u8, breakpoint: u8, left: (u8, u8), right: (u8, u8)) -> Option<i32> {
    if note > 127
        || breakpoint > 99
        || left.0 > 99
        || right.0 > 99
        || left.1 > 3
        || right.1 > 3
    {
        return None;
    }
    let offset = i32::from(note) - i32::from(breakpoint) - 17;
    if offset >= 0 {
        curve(offset / 3, right.0, right.1)
    } else {
        curve(-offset / 3, left.0, left.1)
    }
}

/// Original MSFA ratio/fixed-frequency equations, Q24 log2(Hz).
pub fn oscillator_pitch(note: u8, mode: u8, coarse: u8, fine: u8, detune: u8) -> Option<i32> {
    if note > 127 || mode > 1 || coarse > 31 || fine > 99 || detune > 14 {
        return None;
    }
    if mode == 0 {
        Some(
            50_857_777 + (OCTAVE / 12) * i32::from(note)
                + *COARSE.get(usize::from(coarse))?
                + *FINE.get(usize::from(fine))?
                + 12_606 * (i32::from(detune) - 7),
        )
    } else {
        Some(
            ((4_458_616 * (i32::from(coarse & 3) * 100 + i32::from(fine))) >> 3)
                + 13_457 * (i32::from(detune) - 7).max(0),
        )
    }
}
