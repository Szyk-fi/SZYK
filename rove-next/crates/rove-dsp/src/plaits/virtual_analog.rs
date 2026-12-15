// Copyright 2016 Emilie Gillet.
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
//! Pinned Plaits virtual_analog_engine.cc, VA_VARIANT 2 (f4cfa7697095a28d292bff758beb51deb49b5a86).
//! Dual-output engine subset with sample-rate adaptation and oscillator ramps.
use super::variable_saw::VariableSaw;
use crate::{
    stmlib::{units::semitones_to_ratio, util::smooth_step, Interpolator},
    variable_shape::{ShapeControl, VariableShape},
};

pub fn detuning(harmonics: f32) -> Option<f32> {
    if !(0.0..=1.0).contains(&harmonics) {
        return None;
    }
    let intervals = [0.0, 7.01, 12.01, 19.01, 24.01];
    let d = (2.05 * harmonics - 1.025).clamp(-1.0, 1.0);
    let sign = if d < 0.0 { -1.0 } else { 1.0 };
    let position = d.abs() * 3.9999;
    let index = position as usize;
    let a = *intervals.get(index)?;
    let b = *intervals.get(index + 1)?;
    Some((a + (b - a) * smooth_step(smooth_step(position - index as f32)?)?) * sign)
}

fn frequency(note: f32, sample_rate: u32) -> Option<f32> {
    let pitch = (note - 9.0).clamp(-128.0, 127.0);
    Some(((440.0 / 8.0) / sample_rate as f32 * 0.25 * semitones_to_ratio(pitch)?).min(0.25))
}

#[derive(Clone, Copy, Debug)]
pub struct Parameters {
    pub note: f32,
    pub harmonics: f32,
    pub timbre: f32,
    pub morph: f32,
}

// Upstream parameter-interpolator initial state: master frequency, slave
// frequency, pulse width, waveform. The saw ignores master frequency.
const INITIAL: [f32; 4] = [0.0, 0.01, 0.5, 0.0];

struct ControlRamp {
    master: Interpolator,
    slave: Interpolator,
    width: Interpolator,
    shape: Interpolator,
}

impl ControlRamp {
    fn new(start: [f32; 4], target: [f32; 4], frames: u32) -> Option<Self> {
        let [m0, f0, w0, s0] = start;
        let [m1, f1, w1, s1] = target;
        Some(Self {
            master: Interpolator::new(m0, m1, frames)?,
            slave: Interpolator::new(f0, f1, frames)?,
            width: Interpolator::new(w0, w1, frames)?,
            shape: Interpolator::new(s0, s1, frames)?,
        })
    }

    fn next(&mut self) -> Option<ShapeControl> {
        ShapeControl::new(
            self.master.advance()?.clamp(0.0, 0.25),
            self.slave.advance()?.clamp(0.0, 0.25),
            self.width.advance()?.clamp(0.0, 1.0),
            self.shape.advance()?.clamp(0.0, 1.0),
        )
    }

    fn values(&self) -> [f32; 4] {
        [
            self.master.value(),
            self.slave.value(),
            self.width.value(),
            self.shape.value(),
        ]
    }
}

#[derive(Clone, Copy, Debug)]
pub struct VirtualAnalog {
    primary: VariableShape,
    auxiliary: VariableShape,
    sync: VariableShape,
    saw: VariableSaw,
    primary_controls: [f32; 4],
    auxiliary_controls: [f32; 4],
    sync_controls: [f32; 4],
    saw_controls: [f32; 4],
    square_gain: f32,
    saw_gain: f32,
    rate: u32,
}

impl VirtualAnalog {
    pub fn new(rate: u32) -> Option<Self> {
        if !(8_000..=192_000).contains(&rate) {
            return None;
        }
        let mut auxiliary = VariableShape::default();
        auxiliary.set_master_phase(0.25);
        Some(Self {
            primary: VariableShape::default(),
            auxiliary,
            sync: VariableShape::default(),
            saw: VariableSaw::default(),
            primary_controls: INITIAL,
            auxiliary_controls: INITIAL,
            sync_controls: INITIAL,
            saw_controls: INITIAL,
            square_gain: 0.0,
            saw_gain: 0.0,
            rate,
        })
    }

    /// Main and auxiliary outputs. Parameters are fixed within this block.
    /// Interpolates oscillator controls and gains over the block.
    pub fn render(&mut self, p: Parameters, out: &mut [f32], aux: &mut [f32]) -> Option<()> {
        if out.len() != aux.len()
            || out.is_empty()
            || out.len() > 128
            || !(-119.0..=120.0).contains(&p.note)
            || !(0.0..=1.0).contains(&p.timbre)
            || !(0.0..=1.0).contains(&p.morph)
        {
            return None;
        }
        let detune = detuning(p.harmonics)?;
        let sync_amount = p.timbre * p.timbre;
        let primary = frequency(p.note, self.rate)?;
        let auxiliary = frequency(p.note + detune, self.rate)?;
        let primary_sync = frequency(p.note + sync_amount * 48.0, self.rate)?;
        let auxiliary_sync = frequency(p.note + detune + sync_amount * 48.0, self.rate)?;
        let shape = (p.morph * 1.5).clamp(0.0, 1.0);
        let width = (0.5 + (p.morph - 0.66) * 1.46).clamp(0.5, 0.995);
        let primary_control = ShapeControl::new(primary, primary_sync, width, shape)?;
        let aux_control = ShapeControl::new(auxiliary, auxiliary_sync, width, shape)?;
        let square_width = (1.3 * p.timbre - 0.15).clamp(0.005, 0.5);
        let sync_ratio = (p.timbre - 0.5).max(0.0);
        let square_frequency = frequency(p.note + sync_ratio * sync_ratio * 4.0 * 48.0, self.rate)?;
        let square_control = ShapeControl::new(primary, square_frequency, square_width, 1.0)?;
        let square_gain = (p.timbre * 8.0).min(1.0);
        let saw_width = if p.morph < 0.5 {
            p.morph + 0.5
        } else {
            1.0 - (p.morph - 0.5) * 2.0
        };
        let saw_width = (saw_width * 1.1).clamp(0.005, 1.0);
        let saw_shape = (10.0 - 21.0 * p.morph).clamp(0.0, 1.0);
        let saw_gain = (8.0 * (1.0 - p.morph)).clamp(0.02, 1.0);
        let norm = 1.0 / square_gain.max(saw_gain);
        let frames = out.len() as u32;
        let saw_control = ShapeControl::new(0.0, auxiliary, saw_width, saw_shape)?;
        let mut primary_ramp =
            ControlRamp::new(self.primary_controls, primary_control.values(), frames)?;
        let mut auxiliary_ramp =
            ControlRamp::new(self.auxiliary_controls, aux_control.values(), frames)?;
        let mut sync_ramp =
            ControlRamp::new(self.sync_controls, square_control.values(), frames)?;
        let mut saw_controls =
            ControlRamp::new(self.saw_controls, saw_control.values(), frames)?;
        let mut square_ramp = Interpolator::new(self.square_gain, square_gain * 0.3 * norm, frames)?;
        let mut saw_ramp = Interpolator::new(self.saw_gain, saw_gain * 0.5 * norm, frames)?;
        for (main, secondary) in out.iter_mut().zip(aux.iter_mut()) {
            let a = self.primary.tick(primary_ramp.next()?);
            let b = self.auxiliary.tick(auxiliary_ramp.next()?);
            *secondary = (b - a) * 0.5;
            let square = self.sync.tick(sync_ramp.next()?);
            let [_, frequency, width, shape] = saw_controls.next()?.values();
            let saw = self.saw.tick(frequency, width, shape)?;
            self.saw_gain = saw_ramp.advance()?;
            self.square_gain = square_ramp.advance()?;
            *main = saw * self.saw_gain + self.square_gain * square;
        }
        self.primary_controls = primary_ramp.values();
        self.auxiliary_controls = auxiliary_ramp.values();
        self.sync_controls = sync_ramp.values();
        self.saw_controls = saw_controls.values();
        Some(())
    }
}
