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

//! MSFA DX7 LFO, lfo.cc at f67d41d313b7dc85f6fb99e79e515cc9d208cfff.
//! One tick per native 64-sample block. State belongs to each voice;
//! the original instrument's globally shared LFO phase is not reproduced.
use super::{sine::Sine, tables::OCTAVE};

#[derive(Clone, Copy, Debug)]
pub struct Settings {
    pub speed: u8,
    pub delay: u8,
    pub sync: bool,
    pub wave: u8,
}

pub struct Lfo {
    phase: u32,
    delta: u32,
    delay_state: u32,
    delay_inc: u32,
    delay_inc2: u32,
    wave: u8,
    sync: bool,
    random: u8,
    delay_done: bool,
}

impl Lfo {
    pub fn new(settings: Settings, rate: u32) -> Option<Self> {
        if settings.speed > 99
            || settings.delay > 99
            || settings.wave > 5
            || !(8000..=192000).contains(&rate)
        {
            return None;
        }
        let unit = (64.0 * 25_190_424.0 / f64::from(rate) + 0.5) as u32;
        let mut speed = if settings.speed == 0 {
            1
        } else {
            (165 * u32::from(settings.speed)) >> 6
        };
        speed *= if speed < 160 {
            11
        } else {
            11 + ((speed - 160) >> 4)
        };
        let a = 99 - u32::from(settings.delay);
        let (delay_inc, delay_inc2) = if a == 99 {
            (u32::MAX, u32::MAX)
        } else {
            let b = (16 + (a & 15)) << (1 + (a >> 4));
            (unit * b, unit * (b & 0xff80).max(0x80))
        };
        Some(Self {
            phase: 0,
            delta: unit * speed,
            delay_state: 0,
            delay_inc,
            delay_inc2,
            wave: settings.wave,
            sync: settings.sync,
            random: 0,
            delay_done: false,
        })
    }

    pub fn keydown(&mut self) {
        if self.sync {
            self.phase = (1 << 31) - 1;
        }
        self.delay_state = 0;
        self.delay_done = false;
    }

    /// Returns unipolar Q24 waveform and delay gain.
    pub fn tick(&mut self, sine: &Sine) -> (i32, i32) {
        self.phase = self.phase.wrapping_add(self.delta);
        let phase = self.phase;
        let wave = match self.wave {
            0 => {
                let sign = 0_u32.wrapping_sub(phase >> 31);
                (((phase >> 7) ^ sign) & 0x00ff_ffff) as i32
            }
            1 => ((!phase ^ (1 << 31)) >> 8) as i32,
            2 => ((phase ^ (1 << 31)) >> 8) as i32,
            3 => ((!phase >> 7) & (1 << 24)) as i32,
            4 => (1 << 23) + (sine.lookup(phase >> 8) >> 1),
            5 => {
                if phase < self.delta {
                    self.random = self.random.wrapping_mul(179).wrapping_add(17);
                }
                (i32::from(self.random ^ 0x80) + 1) << 16
            }
            _ => 1 << 23,
        };
        (wave, self.delay())
    }

    fn delay(&mut self) -> i32 {
        if self.delay_done || self.delay_inc == u32::MAX {
            return OCTAVE;
        }
        let delta = if self.delay_state < (1 << 31) {
            self.delay_inc
        } else {
            self.delay_inc2
        };
        let Some(next) = self.delay_state.checked_add(delta) else {
            self.delay_done = true;
            return OCTAVE;
        };
        self.delay_state = next;
        if next < (1 << 31) {
            0
        } else {
            ((next >> 7) & 0x00ff_ffff) as i32
        }
    }
}

pub fn pitch_modulation(depth: u8, sensitivity: u8, wave: i32, delay: i32) -> Option<i32> {
    const SENSITIVITY: [i64; 8] = [0, 10, 20, 33, 55, 92, 153, 255];
    if depth > 99 || !(0..=OCTAVE).contains(&wave) || !(0..=OCTAVE).contains(&delay) {
        return None;
    }
    let depth = (i64::from(depth) * 165) >> 6;
    let sensitivity = *SENSITIVITY.get(usize::from(sensitivity))?;
    let centered = i64::from(wave - OCTAVE / 2);
    Some(((depth * i64::from(delay) * sensitivity * centered) >> 39) as i32)
}

/// Original MSFA pitch-bend range is approximately three semitones.
pub fn pitch_bend(value: u16) -> Option<i32> {
    (value <= 16383).then(|| (i32::from(value) - 8192) << 9)
}

/// ROVE extension: unipolar LFO attenuation in Q24 log2 gain.
/// MSFA's scalar DX7 implementation does not implement AMS. This
/// monotonic approximation deliberately does not claim DX7 calibration.
pub fn amplitude_attenuation(depth: u8, sensitivity: u8, wave: i32, delay: i32) -> Option<i32> {
    if depth > 99
        || sensitivity > 3
        || !(0..=OCTAVE).contains(&wave)
        || !(0..=OCTAVE).contains(&delay)
    {
        return None;
    }
    let range = [0_i64, 1, 2, 4].get(usize::from(sensitivity)).copied()?;
    let value = range * i64::from(depth) * i64::from(wave) * i64::from(delay);
    Some((value / (99 * i64::from(OCTAVE))) as i32)
}
