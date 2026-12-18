// The MIT License (MIT)
//
// Copyright (c) 2022 Paul Batchelor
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

//! sndkit swell.org and envar.org, pinned f85a5437de51a6f142e4e0c637e7b28aa770c11a.

fn valid_pole(p: f32) -> bool {
    (0.0..1.0).contains(&p)
}

/// Direction-dependent smoothing with inertia on a prepared pole rather
/// than the source's smoothing-time parameter. No exponentiation in tick.
pub struct Swell {
    rise: f32,
    fall: f32,
    inertia: f32,
    pole: f32,
    rising: bool,
    previous: f32,
    value: f32,
}

impl Swell {
    pub fn new(rise: f32, fall: f32, inertia: f32) -> Option<Self> {
        if ![rise, fall, inertia].into_iter().all(valid_pole) {
            return None;
        }
        Some(Self {
            rise,
            fall,
            inertia,
            pole: rise,
            rising: true,
            previous: 0.0,
            value: 0.0,
        })
    }

    pub fn reset(&mut self, value: f32) -> bool {
        if !(-16.0..=16.0).contains(&value) {
            return false;
        }
        self.pole = self.rise;
        self.rising = true;
        self.previous = value;
        self.value = value;
        true
    }

    pub fn tick(&mut self, input: f32) -> Option<f32> {
        if !(-16.0..=16.0).contains(&input) {
            return None;
        }
        if input > self.previous {
            self.rising = true;
        } else if input < self.previous {
            self.rising = false;
        }
        self.previous = input;
        let target = if self.rising { self.rise } else { self.fall };
        self.pole += (1.0 - self.inertia) * (target - self.pole);
        self.value += (1.0 - self.pole) * (input - self.value);
        Some(self.value)
    }
}

/// Analog gate-controlled attack/release smoother. Preserve the source's
/// directional 0.5 threshold crossing and track the gate level itself.
pub struct GateAr {
    attack: f32,
    release: f32,
    previous: f32,
    value: f32,
    attacking: bool,
}

impl GateAr {
    /// Poles are prepared by the caller, e.g. exp(-ln(1000)/(T60*rate)).
    /// Zero means an immediate transition.
    pub fn new(attack: f32, release: f32) -> Option<Self> {
        if !valid_pole(attack) || !valid_pole(release) {
            return None;
        }
        Some(Self {
            attack,
            release,
            previous: 0.0,
            value: 0.0,
            attacking: true,
        })
    }

    pub fn reset(&mut self) {
        self.previous = 0.0;
        self.value = 0.0;
        self.attacking = true;
    }

    pub fn tick(&mut self, gate: f32) -> Option<f32> {
        if !(0.0..=1.0).contains(&gate) {
            return None;
        }
        if gate > 0.5 && self.previous <= 0.5 {
            self.attacking = true;
        } else if gate < 0.5 && self.previous >= 0.5 {
            self.attacking = false;
        }
        self.previous = gate;
        let pole = if self.attacking {
            self.attack
        } else {
            self.release
        };
        self.value = (1.0 - pole) * gate + pole * self.value;
        Some(self.value)
    }
}
