// Copyright 2015 Emilie Gillet.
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
//! Marbles random-loop mutation and three Bernoulli gate laws.
//! Original random-only sequence subset, with instance-owned LCG.
//! Deterministic recording/rewrite and upstream timing modes are separate.
use crate::stmlib::Random;

pub const LOOP_CAPACITY: usize = 16;

pub struct Sequence {
    random: Random,
    values: [f32; LOOP_CAPACITY],
    head: usize,
    step: usize,
    length: usize,
}

impl Sequence {
    pub fn new(seed: u32) -> Self {
        let mut random = Random::new(seed);
        let values = core::array::from_fn(|_| random.unit());
        Self {
            random,
            values,
            head: 0,
            step: 0,
            length: 8,
        }
    }

    pub fn reset(&mut self) {
        self.step = self.length - 1;
    }

    pub fn next_value(&mut self, length: usize, deja_vu: f32) -> Option<f32> {
        if !(1..=LOOP_CAPACITY).contains(&length) || !(0.0..=1.0).contains(&deja_vu) {
            return None;
        }
        self.length = length;
        self.step %= length;
        let p = 2.0 * deja_vu - 1.0;
        let mutate = self.random.unit() < p * p;
        if mutate && deja_vu <= 0.5 {
            *self.values.get_mut(self.head)? = self.random.unit();
            self.head = (self.head + 1) % LOOP_CAPACITY;
            self.step = length - 1;
        } else if mutate {
            self.step = ((self.random.unit() * length as f32) as usize).min(length - 1);
        } else {
            self.step = (self.step + 1) % length;
        }
        let i = (self.head + LOOP_CAPACITY - length + self.step) % LOOP_CAPACITY;
        self.values.get(i).copied()
    }

    pub fn vector<const N: usize>(&mut self, length: usize, deja_vu: f32) -> Option<[f32; N]> {
        let seed = self.next_value(length, deja_vu)?;
        let mut random = Random::new((seed * 4_294_967_296.0) as u32);
        let mut word = random.state();
        Some(core::array::from_fn(|_| {
            let value = word as f32 / 4_294_967_296.0;
            word = random.word();
            value
        }))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GateModel {
    #[default]
    Complementary,
    Independent,
    ThreeStates,
}

/// The three original Bernoulli gate masks, before slave-ramp scheduling.
pub fn gates(model: GateModel, random: [f32; 2], bias: f32) -> Option<[bool; 2]> {
    let [a, b] = random;
    if !(0.0..=1.0).contains(&bias) || !random.iter().all(|u| (0.0..=1.0).contains(u)) {
        return None;
    }
    Some(match model {
        GateModel::Complementary => [a > bias, a <= bias],
        GateModel::Independent => [a > bias, b <= bias],
        GateModel::ThreeStates => {
            let none = 0.75 - (bias - 0.5).abs();
            let threshold = none + (1.0 - none) * (0.25 + bias * 0.5);
            [a > threshold, a > none && a <= threshold]
        }
    })
}

/// ROVE normalized CV mapping, not the original beta-distribution/scale engine.
pub fn cv(uniform: f32, bias: f32, spread: f32, steps: u32) -> Option<f32> {
    if ![uniform, bias, spread]
        .iter()
        .all(|x| (0.0..=1.0).contains(x))
        || steps > 48
    {
        return None;
    }
    let value = (bias + spread * (uniform - 0.5) * 2.0).clamp(0.0, 1.0);
    Some(if steps == 0 {
        value
    } else {
        ((value * steps as f32 + 0.5) as u32) as f32 / steps as f32
    })
}
