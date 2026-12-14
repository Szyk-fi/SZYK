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

//! Prepared single FM voice driven by the decoded MSFA patch.
//! Pitch EG, operator EGs, velocity, key scaling and fixed/ratio tuning.
//! Per-voice LFO, pitch modulation and ROVE amplitude-modulation extension.
//! Global/free-running oscillator sync behavior remains pending.
use super::{
    envelope::{Envelope, PitchEnvelope, Shape},
    fm::{Core, Operator, BLOCK, OPERATORS},
    lfo::{self, Lfo},
    sine::Sine,
    tables::{
        key_level, oscillator_pitch, scale_level, scale_rate, scale_velocity, Tables, OCTAVE,
    },
    Patch,
};

pub struct Voice {
    core: Core,
    operators: [Operator; OPERATORS],
    envelopes: [Envelope; OPERATORS],
    pitches: [i32; OPERATORS],
    pitch: PitchEnvelope,
    lfo: Lfo,
    pitch_depth: u8,
    pitch_sensitivity: u8,
    amplitude_depth: u8,
    amplitude_sensitivity: [u8; OPERATORS],
    bend: i32,
    algorithm: u8,
    feedback: u8,
    rate: u32,
    down: bool,
}

fn shape(bytes: &[u8]) -> Option<Shape> {
    Some(Shape {
        rates: bytes.get(..4)?.try_into().ok()?,
        levels: bytes.get(4..8)?.try_into().ok()?,
    })
}

fn prepare_operator(p: &[u8; 21], note: u8, velocity: u8) -> Option<(Envelope, i32)> {
    let [_, _, _, _, _, _, _, _, bp, ld, rd, lc, rc, rs, _, kvs, level, mode, coarse, fine, detune] =
        *p;
    let scaled = (scale_level(level)? + key_level(note, bp, (ld, lc), (rd, rc))?).min(127);
    let outlevel = (scaled * 32 + scale_velocity(velocity, kvs)?).max(0);
    Some((
        Envelope::new(shape(p)?, outlevel, scale_rate(note, rs)?)?,
        oscillator_pitch(note, mode, coarse, fine, detune)?,
    ))
}

impl Voice {
    pub fn new(patch: &Patch, note: u8, velocity: u8, rate: u32) -> Option<Self> {
        if note > 127 || velocity == 0 || velocity > 127 {
            return None;
        }
        let data = patch.bytes();
        let transpose = i32::from(*data.get(144)?) - 24;
        let pitch_note = (i32::from(note) + transpose).clamp(0, 127) as u8;
        let mut pairs = [prepare_operator(patch.operator(0)?, pitch_note, velocity)?; OPERATORS];
        for (i, pair) in pairs.iter_mut().enumerate() {
            *pair = prepare_operator(patch.operator(i)?, pitch_note, velocity)?;
        }
        let mut amplitude_sensitivity = [0; OPERATORS];
        for (i, sensitivity) in amplitude_sensitivity.iter_mut().enumerate() {
            *sensitivity = *patch.operator(i)?.get(14)?;
        }
        let mut lfo = Lfo::new(
            lfo::Settings {
                speed: *data.get(137)?,
                delay: *data.get(138)?,
                sync: *data.get(141)? != 0,
                wave: *data.get(142)?,
            },
            rate,
        )?;
        lfo.keydown();
        Some(Self {
            core: Core::default(),
            operators: [Operator::default(); OPERATORS],
            envelopes: pairs.map(|p| p.0),
            pitches: pairs.map(|p| p.1),
            pitch: PitchEnvelope::new(shape(data.get(126..134)?)?, rate)?,
            lfo,
            pitch_depth: *data.get(139)?,
            pitch_sensitivity: *data.get(143)?,
            amplitude_depth: *data.get(140)?,
            amplitude_sensitivity,
            bend: 0,
            algorithm: *data.get(134)?,
            feedback: *data.get(135)?,
            rate,
            down: true,
        })
    }

    pub fn release(&mut self) {
        self.down = false;
        self.pitch.gate(false);
        for env in &mut self.envelopes {
            env.gate(false);
        }
    }

    /// Renders the next native block with a prepared table for the same rate.
    pub fn render(&mut self, sine: &Sine, tables: &Tables) -> Option<[i32; BLOCK]> {
        if tables.sample_rate() != self.rate {
            return None;
        }
        let (wave, delay) = self.lfo.tick(sine);
        let modulation =
            lfo::pitch_modulation(self.pitch_depth, self.pitch_sensitivity, wave, delay)?;
        let pitch = self
            .pitch
            .tick()
            .saturating_add(modulation)
            .saturating_add(self.bend);
        for (((op, env), base), sensitivity) in self
            .operators
            .iter_mut()
            .zip(&mut self.envelopes)
            .zip(self.pitches)
            .zip(self.amplitude_sensitivity)
        {
            op.gain_start = op.gain_end;
            let attenuation =
                lfo::amplitude_attenuation(self.amplitude_depth, sensitivity, wave, delay)?;
            op.gain_end = tables.gain(env.tick() - 14 * OCTAVE - attenuation);
            op.increment = tables.increment(base.saturating_add(pitch));
        }
        self.core
            .render(sine, self.algorithm, self.feedback, &mut self.operators)
            .ok()
    }

    pub fn set_bend(&mut self, value: u16) -> bool {
        let Some(bend) = lfo::pitch_bend(value) else {
            return false;
        };
        self.bend = bend;
        true
    }

    pub fn released(&self) -> bool {
        !self.down
    }

    /// Stage completion is not silence: patches can specify nonzero L4.
    pub fn release_finished(&self) -> bool {
        !self.down && self.envelopes.iter().all(|env| env.stage() == 4)
    }

    /// Only retire finished releases when all gains are below the scalar
    /// kernel threshold. A nonzero L4 may continue sounding until stolen.
    pub fn silent_release(&self) -> bool {
        self.release_finished()
            && self.operators.iter().all(|op| {
                op.gain_start < super::fm::THRESHOLD && op.gain_end < super::fm::THRESHOLD
            })
    }
}
