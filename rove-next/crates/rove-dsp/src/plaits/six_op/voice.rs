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
//! Pinned fm/voice.h and six_op_engine.cc; shared strict DX patch codec.
use super::{
    core::{is_modulator, Core, OPERATORS},
    envelope::Envelope,
    lfo::Lfo,
    units,
};
use crate::{
    msfa::Patch,
    stmlib::{units::semitones_to_ratio_safe, util::soft_clip},
};

#[derive(Clone, Copy, Debug)]
struct Operator {
    envelope: Envelope,
    ratio: f32,
    fixed: bool,
    headroom: f32,
    breakpoint: u8,
    depths: [u8; 2],
    curves: [u8; 2],
    rate_scaling: u8,
    velocity: u8,
    ams: f32,
}

impl Operator {
    fn new(p: &[u8; 21], rate: u32) -> Option<Self> {
        let [r1, r2, r3, r4, l1, l2, l3, l4, bp, ld, rd, lc, rc, rs, ams, kvs, level, mode, coarse, fine, detune] =
            *p;
        Some(Self {
            envelope: Envelope::operator([r1, r2, r3, r4], [l1, l2, l3, l4], level, rate)?,
            ratio: units::frequency_ratio(mode, coarse, fine, detune)?,
            fixed: mode != 0,
            headroom: (127 - units::operator_level(level)) as f32,
            breakpoint: bp,
            depths: [ld, rd],
            curves: [lc, rc],
            rate_scaling: rs,
            velocity: kvs,
            ams: units::amp_sensitivity(ams)?,
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Controls {
    pub note: f32,
    pub velocity: f32,
    pub brightness: f32,
    pub envelope: f32,
    pub gate: bool,
    pub sustain: bool,
    pub strike: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Voice {
    rate: u32,
    core: Core,
    ops: [Operator; OPERATORS],
    pitch: Envelope,
    lfo: Lfo,
    algorithm: u8,
    feedback: u8,
    reset_phase: bool,
    gate: bool,
    note: f32,
    velocity: f32,
}

impl Voice {
    pub fn new(patch: &Patch, rate: u32) -> Option<Self> {
        let mut ops = [Operator::new(patch.operator(0)?, rate)?; OPERATORS];
        for (i, op) in ops.iter_mut().enumerate() {
            *op = Operator::new(patch.operator(i)?, rate)?;
        }
        let data = patch.bytes();
        Some(Self {
            rate,
            core: Core::default(),
            ops,
            pitch: Envelope::pitch(
                data.get(126..130)?.try_into().ok()?,
                data.get(130..134)?.try_into().ok()?,
                rate,
            )?,
            lfo: Lfo::new(patch, rate)?,
            algorithm: *data.get(134)?,
            feedback: *data.get(135)?,
            reset_phase: *data.get(136)? != 0,
            gate: false,
            note: 48.0,
            velocity: 10.0,
        })
    }

    /// Operator envelopes determine the lifetime of a released note.
    pub fn release_complete(&self) -> bool {
        !self.gate && self.ops.iter().all(|op| op.envelope.release_complete())
    }

    /// The pitch path follows Plaits' note mapping, without applying the
    /// DX7 transpose byte (the firmware's voice does not apply it).
    pub fn render(&mut self, p: Controls, out: &mut [f32]) -> Option<()> {
        if !(-119.0..=120.0).contains(&p.note)
            || ![p.velocity, p.brightness, p.envelope]
                .iter()
                .all(|v| (0.0..=1.0).contains(v))
            || out.is_empty()
            || out.len() > 128
        {
            return None;
        }
        let frames = out.len() as f32;
        let duration = 1.5 * self.rate as f32;
        let sample = duration * p.envelope;
        let ad = units::pow2_linear((0.5 - p.envelope) * 8.0)?;
        let release = units::pow2_linear(-(p.envelope - 0.3).abs() * 8.0)?;
        let note_on = p.gate && (!self.gate || p.strike);
        if note_on {
            self.lfo.reset();
            if p.strike && self.gate {
                self.pitch.render(false, 0.0, ad, release)?;
                for op in &mut self.ops {
                    op.envelope.render(false, 0.0, ad, release)?;
                }
            }
            if self.reset_phase {
                self.core.reset_phases();
            }
        }
        self.gate = p.gate;
        if note_on || p.sustain {
            self.note = p.note;
            self.velocity = units::normalize_velocity(p.velocity)?;
        }
        let (pitch_mod, amp_mod) = if p.sustain {
            self.lfo.scrub(2.0 * self.rate as f32 * p.envelope)?
        } else {
            self.lfo.step(out.len() as u32)?
        };
        let pitch = if p.sustain {
            self.pitch.scrub(sample, duration)?
        } else {
            self.pitch.render(p.gate, frames, ad, release)?
        };
        let f0 = 13.75 / self.rate as f32
            * semitones_to_ratio_safe(p.note - 9.0 + (pitch + pitch_mod) * 12.0)?;
        let mut frequencies = [0.0; OPERATORS];
        let mut amplitudes = [0.0; OPERATORS];
        for (i, ((op, f), a)) in self
            .ops
            .iter_mut()
            .zip(&mut frequencies)
            .zip(&mut amplitudes)
            .enumerate()
        {
            *f = op.ratio * if op.fixed { 1.0 / self.rate as f32 } else { f0 };
            let rate = units::rate_scaling(self.note, op.rate_scaling)?;
            let mut level = if p.sustain {
                op.envelope.scrub(sample, duration)?
            } else {
                op.envelope.render(p.gate, frames * rate, ad, release)?
            };
            let keyboard = units::keyboard_scaling(self.note, op.breakpoint, op.depths, op.curves);
            let brightness = if is_modulator(self.algorithm, i)? {
                (p.brightness - 0.5) * 32.0
            } else {
                0.0
            };
            level += 0.125
                * (keyboard + self.velocity * f32::from(op.velocity) + brightness).min(op.headroom);
            let modulation = 1.0 - units::pow2(6.4 * (op.ams * amp_mod - 1.0))?;
            *a = units::pow2(-14.0 + level * modulation)?;
        }
        self.core
            .render(self.algorithm, self.feedback, frequencies, amplitudes, out)?;
        for v in out {
            *v = soft_clip(*v * 0.25)?;
        }
        Some(())
    }
}
