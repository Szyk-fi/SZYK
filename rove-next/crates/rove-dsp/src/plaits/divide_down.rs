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
//! Pinned string_synth_oscillator.h (f4cfa7697095a28d292bff758beb51deb49b5a86).
//! Seven registration controls, four phase-coherent BLEP saws.
use crate::stmlib::{blep, Interpolator};

#[derive(Clone, Copy, Debug)]
pub struct DivideDown {
    phase: f32,
    next: f32,
    segment: usize,
    controls: [f32; 5],
}

impl Default for DivideDown {
    fn default() -> Self {
        Self {
            phase: 0.0,
            next: 0.0,
            segment: 0,
            controls: [0.001, 0.0, 0.0, 0.0, 0.0],
        }
    }
}

impl DivideDown {
    pub fn render(
        &mut self,
        frequency: f32,
        registration: [f32; 7],
        gain: f32,
        out: &mut [f32],
    ) -> Option<()> {
        if !frequency.is_finite()
            || frequency < 0.0
            || !(0.0..=1.0).contains(&gain)
            || !registration.iter().all(|v| (0.0..=1.0).contains(v))
            || out.is_empty()
            || out.len() > 128
        {
            return None;
        }
        let mut frequency = frequency * 8.0;
        let mut shift = 0;
        while frequency > 0.5 {
            shift += 2;
            if shift >= 8 {
                return Some(());
            }
            frequency *= 0.5;
        }
        let mut r = [0.0; 7];
        r.get_mut(shift..)?
            .copy_from_slice(registration.get(..7 - shift)?);
        let targets = [
            frequency,
            (r[0] + 2.0 * r[1]) * gain,
            (r[2] - r[1] + 2.0 * r[3]) * gain,
            (r[4] - r[3] + 2.0 * r[5]) * gain,
            (r[6] - r[5]) * gain,
        ];
        let n = out.len() as u32;
        let [f, a, b, c, d] = self.controls;
        let mut fr = Interpolator::new(f, targets[0], n)?;
        let mut ar = Interpolator::new(a, targets[1], n)?;
        let mut br = Interpolator::new(b, targets[2], n)?;
        let mut cr = Interpolator::new(c, targets[3], n)?;
        let mut dr = Interpolator::new(d, targets[4], n)?;
        for sample in out {
            let f = fr.advance()?.clamp(0.0, 0.5);
            let a = ar.advance()?;
            let b = br.advance()?;
            let c = cr.advance()?;
            let d = dr.advance()?;
            *sample += self.tick(f, [a, b, c, d]);
        }
        self.controls = [fr.value(), ar.value(), br.value(), cr.value(), dr.value()];
        Some(())
    }

    fn tick(&mut self, frequency: f32, [a, b, c, d]: [f32; 4]) -> f32 {
        let mut current = self.next;
        let mut next = 0.0;
        self.phase += frequency;
        let mut segment = self.phase as usize;
        if segment != self.segment {
            let mut delta = -d;
            if segment == 8 {
                self.phase -= 8.0;
                segment = 0;
                delta -= a;
            }
            if segment & 3 == 0 {
                delta -= b;
            }
            if segment & 1 == 0 {
                delta -= c;
            }
            if delta != 0.0 && frequency > 0.0 {
                let t = ((self.phase - segment as f32) / frequency).clamp(0.0, 1.0);
                if let Some((x, y)) = blep(t) {
                    current += x * delta;
                    next += y * delta;
                }
            }
        }
        self.segment = segment;
        next += (self.phase - 4.0) * a * 0.125;
        next += (self.phase - (segment & 4) as f32 - 2.0) * b * 0.25;
        next += (self.phase - (segment & 6) as f32 - 1.0) * c * 0.5;
        next += (self.phase - (segment & 7) as f32 - 0.5) * d;
        self.next = next;
        2.0 * current
    }
}
