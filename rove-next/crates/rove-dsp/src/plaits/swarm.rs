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
//! Pinned swarm_engine.h and swarm_engine.cc (f4cfa7697095a28d292bff758beb51deb49b5a86).
use super::{
    fm::{note_frequency, valid},
    sine::{sine, FastSine},
    virtual_analog::Parameters,
};
use crate::stmlib::{blep, units::semitones_to_ratio, Interpolator, Random};

#[derive(Clone, Copy, Debug)]
struct Envelope {
    from: f32,
    interval: f32,
    phase: f32,
    fm: f32,
    amplitude: f32,
    previous_size: f32,
    coefficient: f32,
}

impl Default for Envelope {
    fn default() -> Self {
        Self {
            from: 0.0,
            interval: 1.0,
            phase: 1.0,
            fm: 0.0,
            amplitude: 0.5,
            previous_size: 0.0,
            coefficient: 0.0,
        }
    }
}

impl Envelope {
    fn step(&mut self, rate: f32, burst: bool, start: bool, random: &mut Random) {
        let randomize = if start {
            self.phase = 0.5;
            self.fm = 16.0;
            true
        } else {
            self.phase += rate * self.fm;
            if self.phase >= 1.0 {
                self.phase -= self.phase as u32 as f32;
                true
            } else {
                false
            }
        };
        if randomize {
            self.from += self.interval;
            self.interval = random.unit() - self.from;
            if burst {
                self.fm *= 0.8 + 0.2 * random.unit();
            } else {
                self.fm = 0.5 + 1.5 * random.unit();
            }
        }
    }

    fn frequency(&self, size: f32) -> f32 {
        if size < 1.0 {
            2.0 * (self.from + self.interval * self.phase) - 1.0
        } else {
            self.from
        }
    }

    fn amplitude(&mut self, size: f32) -> Option<f32> {
        let target = if size >= 1.0 {
            let phase = ((self.phase - 0.5) * size).clamp(-1.0, 1.0);
            0.5 * (sine(0.5 * phase + 1.25)? + 1.0)
        } else {
            1.0
        };
        if (size >= 1.0) != (self.previous_size >= 1.0) {
            self.coefficient = 0.5;
        }
        self.coefficient *= 0.95;
        self.previous_size = size;
        self.amplitude += (0.5 - self.coefficient) * (target - self.amplitude);
        Some(self.amplitude)
    }
}

#[derive(Clone, Copy, Debug)]
struct Saw {
    phase: f32,
    next: f32,
    frequency: f32,
    gain: f32,
}

impl Default for Saw {
    fn default() -> Self {
        Self {
            phase: 0.0,
            next: 0.0,
            frequency: 0.01,
            gain: 0.0,
        }
    }
}

impl Saw {
    fn render(&mut self, frequency: f32, gain: f32, out: &mut [f32]) -> Option<()> {
        let n = out.len() as u32;
        let mut f = Interpolator::new(self.frequency, frequency.min(0.25), n)?;
        let mut g = Interpolator::new(self.gain, gain, n)?;
        for sample in out {
            let mut current = self.next;
            let mut next = 0.0;
            let frequency = f.advance()?.clamp(0.0, 0.25);
            self.phase += frequency;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
                let (a, b) = blep((self.phase / frequency).clamp(0.0, 1.0))?;
                current -= a;
                next -= b;
            }
            self.next = next + self.phase;
            *sample += (2.0 * current - 1.0) * g.advance()?;
        }
        self.frequency = f.value();
        self.gain = g.value();
        Some(())
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Voice {
    envelope: Envelope,
    saw: Saw,
    sine: FastSine,
}

#[derive(Clone, Copy, Debug)]
pub struct Swarm {
    rate: u32,
    voices: [Voice; 8],
    random: Random,
}

impl Swarm {
    pub fn new(rate: u32) -> Option<Self> {
        if !(8_000..=192_000).contains(&rate) {
            return None;
        }
        Some(Self {
            rate,
            voices: [Voice::default(); 8],
            random: Random::default(),
        })
    }

    pub fn render(&mut self, p: Parameters, out: &mut [f32], aux: &mut [f32]) -> Option<()> {
        self.render_triggered(p, false, false, out, aux)
    }

    pub fn render_triggered(
        &mut self,
        p: Parameters,
        burst: bool,
        start: bool,
        out: &mut [f32],
        aux: &mut [f32],
    ) -> Option<()> {
        if !valid(p) || out.len() != aux.len() || out.is_empty() || out.len() > 128 {
            return None;
        }
        let f0 = note_frequency(p.note, self.rate)?;
        let density = note_frequency(p.timbre * 120.0, self.rate)? * 0.025 * out.len() as f32;
        let spread = p.harmonics * p.harmonics * p.harmonics;
        let mut size = 0.25 * semitones_to_ratio((1.0 - p.morph) * 84.0)?;
        let frames = out.len() as u32;
        out.fill(0.0);
        aux.fill(0.0);
        for (i, voice) in self.voices.iter_mut().enumerate() {
            // C++ integer division initializes the rank denominator to 3.
            let rank = (i as f32 - 3.0) / 3.0;
            voice.envelope.step(density, burst, start, &mut self.random);
            let gain = voice.envelope.amplitude(size)? * 0.125;
            let expo = voice.envelope.frequency(size);
            let frequency = f0
                * semitones_to_ratio(48.0 * expo * spread * rank)?
                * (1.0 + rank * (rank + 0.01) * spread * 0.25);
            voice.saw.render(frequency, gain, out)?;
            let mut sine = voice.sine.begin_block(frequency, gain, frames)?;
            for sample in aux.iter_mut() {
                let (_, (x, _)) = sine.tick()?;
                *sample += x;
            }
            size *= 0.97;
        }
        Some(())
    }
}
