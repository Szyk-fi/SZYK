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
//! Pinned LPC10 excitation and lattice filter, with bounded resampling.
use super::tables::{PHONEMES, PULSE};
use crate::stmlib::{blep, units::semitones_to_ratio, Random};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Frame {
    pub energy: u8,
    pub period: u8,
    pub coefficients: [i16; 10],
}

impl Frame {
    pub(super) fn from_table(row: [i16; 12]) -> Self {
        let [energy, period, a, b, c, d, e, f, g, h, i, j] = row;
        Self {
            energy: energy as u8,
            period: period as u8,
            coefficients: [
                a,
                b,
                c * 256,
                d * 256,
                e * 256,
                f * 256,
                g * 256,
                h * 256,
                i * 256,
                j * 256,
            ],
        }
    }
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[derive(Clone, Copy, Debug)]
pub struct Lpc {
    phase: f32,
    frequency: f32,
    noise: f32,
    pulse: f32,
    next: f32,
    pulse_index: usize,
    k: [f32; 10],
    state: [f32; 10],
    random: Random,
}

impl Default for Lpc {
    fn default() -> Self {
        Self {
            phase: 0.0,
            frequency: 0.0125,
            noise: 0.0,
            pulse: 0.0,
            next: 0.0,
            pulse_index: 0,
            k: [0.0; 10],
            state: [0.0; 10],
            random: Random::default(),
        }
    }
}

impl Lpc {
    pub fn play(&mut self, a: Frame, b: Frame, blend: f32) -> Option<()> {
        if !(0.0..=1.0).contains(&blend) {
            return None;
        }
        let frequency = |frame: Frame| {
            if frame.period == 0 {
                self.frequency
            } else {
                1.0 / f32::from(frame.period)
            }
        };
        self.frequency = mix(frequency(a), frequency(b), blend);
        let energy = |frame: Frame, voiced: bool| {
            if (frame.period != 0) == voiced {
                f32::from(frame.energy) / 256.0
            } else {
                0.0
            }
        };
        self.noise = mix(energy(a, false), energy(b, false), blend);
        self.pulse = mix(energy(a, true), energy(b, true), blend);
        for ((k, a), b) in self.k.iter_mut().zip(a.coefficients).zip(b.coefficients) {
            *k = mix(f32::from(a), f32::from(b), blend) / 32768.0;
        }
        Some(())
    }

    pub fn tick(&mut self, prosody: f32, pitch: f32) -> Option<(f32, f32)> {
        if !(0.0..=1.0).contains(&prosody) || !pitch.is_finite() || pitch < 0.0 {
            return None;
        }
        let f = ((0.0125 + (self.frequency - 0.0125) * prosody) * pitch).clamp(0.0, 0.5);
        self.phase += f;
        let mut current = self.next;
        let mut next = 0.0;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
            let t = (self.phase / f).clamp(0.0, 1.0);
            let reset = (32.0 * t) as usize;
            let discontinuity = self
                .pulse_index
                .checked_sub(reset)
                .and_then(|i| PULSE.get(i))
                .map_or(0.0, |&s| f32::from(s) / 128.0 * self.pulse);
            let (a, b) = blep(t)?;
            current -= discontinuity * a;
            next -= discontinuity * b;
            self.pulse_index = reset;
        }
        if let Some(&sample) = PULSE.get(self.pulse_index) {
            next += f32::from(sample) / 128.0 * self.pulse;
            self.pulse_index += 32;
        }
        self.next = next;
        let noise = if self.random.sample() > 0 {
            self.noise
        } else {
            -self.noise
        };
        let excitation = (noise + current) * 1.5;
        let mut forward = excitation;
        let mut errors = [0.0; 10];
        for ((error, &k), &state) in errors.iter_mut().zip(&self.k).zip(&self.state).rev() {
            forward -= k * state;
            *error = forward;
        }
        forward = forward.clamp(-2.0, 2.0);
        *errors.first_mut()? = forward;
        let old = self.state;
        let (first, rest) = self.state.split_first_mut()?;
        *first = forward;
        for (((state, &previous), &k), &error) in
            rest.iter_mut().zip(&old).zip(&self.k).zip(&errors)
        {
            *state = previous + k * error;
        }
        if !self.state.iter().all(|v| v.is_finite()) {
            return None;
        }
        Some((forward, excitation))
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Controller {
    synth: Lpc,
    phase: f32,
    sample: [f32; 2],
    next: [f32; 2],
    hold: usize,
    consonant: usize,
}

impl Controller {
    pub(super) fn render(
        &mut self,
        rate: u32,
        trigger: bool,
        frequency: f32,
        address: f32,
        shift: f32,
        outputs: (&mut [f32], &mut [f32]),
    ) -> Option<()> {
        let (out, aux) = outputs;
        let ratio = semitones_to_ratio((shift - 0.5) * 36.0)?;
        let clock = (ratio * 8000.0 / rate as f32).min(1.0);
        let pitch = frequency / (clock * 0.0125);
        if trigger {
            self.consonant = 5 + ((address + 3.0 * shift + 7.0 * frequency) * 8.0) as usize % 10;
            self.hold = (rate / 40) as usize;
        }
        let position = if self.hold > 0 {
            self.consonant as f32
        } else {
            address * 3.9999
        };
        let i = position as usize;
        let a = Frame::from_table(*PHONEMES.get(i)?);
        let b = Frame::from_table(*PHONEMES.get((i + 1).min(14))?);
        self.synth.play(a, b, position - i as f32)?;
        self.hold = self.hold.saturating_sub(out.len());
        for (main, secondary) in out.iter_mut().zip(aux.iter_mut()) {
            let mut current = self.next;
            self.next = [0.0; 2];
            self.phase += clock;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
                let t = (self.phase / clock).clamp(0.0, 1.0);
                let (a, b) = blep(t)?;
                let (main, aux) = self.synth.tick(0.0, pitch)?;
                for (((now, next), sample), new) in current
                    .iter_mut()
                    .zip(&mut self.next)
                    .zip(&mut self.sample)
                    .zip([main, aux])
                {
                    let delta = new - *sample;
                    *now += a * delta;
                    *next += b * delta;
                    *sample = new;
                }
            }
            for (next, sample) in self.next.iter_mut().zip(self.sample) {
                *next += sample;
            }
            [*main, *secondary] = current;
        }
        Some(())
    }
}
