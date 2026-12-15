// Copyright 2014 Emilie Gillet.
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
//! Pinned stmlib dsp/filter.h (e3bd7c9cc00e4364166f9905c0509b6ffd0535ec).
//! Sample-domain DC blocker and zero-delay-feedback filters.

#[derive(Clone, Copy, Debug)]
pub struct DcBlocker {
    pole: f32,
    x: f32,
    y: f32,
}

impl DcBlocker {
    pub fn new(pole: f32) -> Option<Self> {
        (0.0..1.0).contains(&pole).then_some(Self {
            pole,
            x: 0.0,
            y: 0.0,
        })
    }

    pub fn tick(&mut self, input: f32) -> Option<f32> {
        let y = self.y * self.pole + input - self.x;
        if !input.is_finite() || !y.is_finite() {
            return None;
        }
        self.x = input;
        self.y = y;
        Some(y)
    }
}

pub fn dirty_tan(f: f32) -> Option<f32> {
    if !(0.0..=0.16).contains(&f) {
        return None;
    }
    let pi = core::f64::consts::PI;
    let a = (f64::from(0.3736_f32) * pi * pi * pi) as f32;
    Some(f * (core::f32::consts::PI + a * f * f))
}

/// Upstream accurate tangent polynomial, restricted to sub-Nyquist input.
pub fn accurate_tan(f: f32) -> Option<f32> {
    if !(0.0..=0.49).contains(&f) {
        return None;
    }
    let [a, b, c, d, e] = [
        f32::from_bits(0x4125_5da9),
        f32::from_bits(0x4223_4865),
        f32::from_bits(0x4321_348f),
        f32::from_bits(0x42ac_ec90),
        f32::from_bits(0x452e_fe23),
    ];
    let f2 = f * f;
    Some(f * (core::f32::consts::PI + f2 * (a + f2 * (b + f2 * (c + f2 * (d + f2 * e))))))
}

/// Pinned fast tangent approximation, also used by the modal resonator.
pub fn fast_tan(f: f32) -> Option<f32> {
    if !(0.0..=0.499).contains(&f) {
        return None;
    }
    let a = f32::from_bits(0x4121_ba8f);
    let b = f32::from_bits(0x425f_2649);
    let f2 = f * f;
    Some(f * (core::f32::consts::PI + f2 * (a + b * f2)))
}

/// Dirty polynomial as used by the particle engine beyond the optimized range.
pub fn dirty_tan_extended(f: f32) -> Option<f32> {
    if !(0.0..=0.49).contains(&f) {
        return None;
    }
    let a = f32::from_bits(0x4139_57d7);
    Some(f * (core::f32::consts::PI + a * f * f))
}

#[derive(Clone, Copy, Debug)]
pub struct OnePole {
    g: f32,
    gi: f32,
    state: f32,
}

impl OnePole {
    pub fn new(g: f32) -> Option<Self> {
        if !(0.0..=100.0).contains(&g) {
            return None;
        }
        Some(Self {
            g,
            gi: 1.0 / (1.0 + g),
            state: 0.0,
        })
    }

    /// Change the coefficient without discarding the integrator state.
    pub fn set_g(&mut self, g: f32) -> bool {
        if !(0.0..=100.0).contains(&g) {
            return false;
        }
        self.g = g;
        self.gi = 1.0 / (1.0 + g);
        true
    }

    /// Returns (low pass, high pass).
    pub fn tick(&mut self, input: f32) -> Option<(f32, f32)> {
        let lp = (self.g * input + self.state) * self.gi;
        let hp = input - lp;
        let state = self.g * hp + lp;
        if !state.is_finite() || !lp.is_finite() || !hp.is_finite() {
            return None;
        }
        self.state = state;
        Some((lp, hp))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Svf {
    g: f32,
    r: f32,
    h: f32,
    s1: f32,
    s2: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Outputs {
    pub low: f32,
    pub band: f32,
    pub normalized_band: f32,
    pub high: f32,
}

impl Svf {
    pub fn new(g: f32, resonance: f32) -> Option<Self> {
        if !(0.0..=100.0).contains(&g) || !(0.01..=2048.0).contains(&resonance) {
            return None;
        }
        let r = 1.0 / resonance;
        let h = 1.0 / (1.0 + r * g + g * g);
        Some(Self {
            g,
            r,
            h,
            s1: 0.0,
            s2: 0.0,
        })
    }

    /// Retune without resetting filter memory.
    pub fn set_g_q(&mut self, g: f32, resonance: f32) -> bool {
        if !(0.0..=100.0).contains(&g) || !(0.01..=2048.0).contains(&resonance) {
            return false;
        }
        self.g = g;
        self.r = 1.0 / resonance;
        self.h = 1.0 / (1.0 + self.r * g + g * g);
        true
    }

    pub fn tick(&mut self, input: f32) -> Option<Outputs> {
        let hp = (input - self.r * self.s1 - self.g * self.s1 - self.s2) * self.h;
        let bp = self.g * hp + self.s1;
        let s1 = self.g * hp + bp;
        let lp = self.g * bp + self.s2;
        let s2 = self.g * bp + lp;
        let normalized_band = bp * self.r;
        if ![hp, bp, lp, s1, s2, normalized_band]
            .iter()
            .all(|v| v.is_finite())
        {
            return None;
        }
        self.s1 = s1;
        self.s2 = s2;
        Some(Outputs {
            low: lp,
            band: bp,
            normalized_band,
            high: hp,
        })
    }
}
