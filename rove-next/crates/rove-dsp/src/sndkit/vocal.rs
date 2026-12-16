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

//! Oral waveguide adapted from sndkit dsp/tract.org, revision
//! f85a5437de51a6f142e4e0c637e7b28aa770c11a (Pink Trombone lineage).
//! Glottal source is an independent polynomial flow-derivative model,
//! not the upstream Liljencrants-Fant implementation.

use crate::finite_sample;
use crate::stmlib::Random;

#[derive(Clone, Copy, Debug)]
pub struct GlottalControl {
    increment: f64,
    opening: f64,
    closing: f64,
    level: f32,
    aspiration: f32,
}

impl GlottalControl {
    /// Open fraction and skew control the open interval and the fraction
    /// spent opening. Aspiration is independent of the pulse shape.
    pub fn new(
        rate: u32,
        frequency: f32,
        open_fraction: f32,
        skew: f32,
        level: f32,
        aspiration: f32,
    ) -> Option<Self> {
        if !(8000..=192000).contains(&rate)
            || !(20.0..=rate as f32 * 0.1).contains(&frequency)
            || !(0.2..=0.9).contains(&open_fraction)
            || !(0.2..=0.8).contains(&skew)
            || !(0.0..=1.0).contains(&level)
            || !(0.0..=1.0).contains(&aspiration)
        {
            return None;
        }
        let opening = f64::from(open_fraction) * f64::from(skew);
        let closing = f64::from(open_fraction) - opening;
        Some(Self {
            increment: f64::from(frequency) / f64::from(rate),
            opening,
            closing,
            level,
            aspiration,
        })
    }

    /// Derivative of a smoothstep rise/fall flow pulse. Both lobes have
    /// equal continuous-time area; the closed interval has zero flow.
    fn pulse(self, phase: f64) -> f32 {
        let scale = self.opening.min(self.closing);
        let (u, gain) = if phase < self.opening {
            (phase / self.opening, scale / self.opening)
        } else if phase < self.opening + self.closing {
            ((phase - self.opening) / self.closing, -scale / self.closing)
        } else {
            return 0.0;
        };
        (4.0 * u * (1.0 - u) * gain) as f32
    }
}

pub struct Glottis {
    phase: f64,
    random: Random,
}

impl Glottis {
    pub fn new(seed: u32) -> Self {
        Self {
            phase: 0.0,
            random: Random::new(seed),
        }
    }

    pub fn reset(&mut self, seed: u32) {
        *self = Self::new(seed);
    }

    pub fn tick(&mut self, control: GlottalControl) -> f32 {
        let pulse = control.pulse(self.phase);
        self.phase += control.increment;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        let noise = 2.0 * self.random.unit() - 1.0;
        control.level * (0.8 * pulse + 0.2 * control.aspiration * noise)
    }
}

pub const SECTIONS: usize = 44;

#[derive(Clone, Copy)]
pub struct TractShape {
    reflection: [f64; SECTIONS - 1],
}

impl TractShape {
    /// Positive cross-sectional diameters in arbitrary relative units.
    /// No complete closure: the minimum diameter avoids singularities.
    pub fn new(diameters: [f32; SECTIONS]) -> Option<Self> {
        if diameters.iter().any(|d| !(0.1..=4.0).contains(d)) {
            return None;
        }
        let mut reflection = [0.0; SECTIONS - 1];
        for (pair, r) in diameters.windows(2).zip(&mut reflection) {
            let [a, b] = pair else { return None };
            let a = f64::from(*a);
            let b = f64::from(*b);
            *r = (a * a - b * b) / (a * a + b * b);
        }
        Some(Self { reflection })
    }

    /// Original neutral oral shape: narrow glottal region, intermediate
    /// region, then the wider oral cavity.
    pub fn neutral() -> Self {
        let diameters = core::array::from_fn(|i| {
            if i < 7 {
                0.6
            } else if i < 12 {
                1.1
            } else {
                1.5
            }
        });
        Self::new(diameters).unwrap_or(Self {
            reflection: [0.0; SECTIONS - 1],
        })
    }
}

/// Fixed-size bidirectional oral pressure waveguide. Two propagation steps
/// per host sample; resonances scale with host rate. No nasal branch,
/// turbulence model, or continuous geometry modulation in this version.
pub struct OralTract {
    shape: TractShape,
    left: [f64; SECTIONS],
    right: [f64; SECTIONS],
}

impl OralTract {
    pub fn new(shape: TractShape) -> Self {
        Self {
            shape,
            left: [0.0; SECTIONS],
            right: [0.0; SECTIONS],
        }
    }

    pub fn reset(&mut self) {
        self.left = [0.0; SECTIONS];
        self.right = [0.0; SECTIONS];
    }

    /// Replace the geometry and clear the delay history; callers must
    /// crossfade independent tracts if changing geometry during playback.
    pub fn set_shape(&mut self, shape: TractShape) {
        self.shape = shape;
        self.reset();
    }

    fn step(&mut self, input: f64) -> f64 {
        let mut left = [0.0; SECTIONS];
        let mut right = [0.0; SECTIONS];
        if let (Some(next), Some(old)) = (right.first_mut(), self.left.first()) {
            *next = input + 0.75 * old;
        }
        if let (Some(next), Some(old)) = (left.last_mut(), self.right.last()) {
            *next = -0.85 * old;
        }

        for ((((r_in, l_in), r_out), l_out), reflection) in self
            .right
            .iter()
            .zip(self.left.iter().skip(1))
            .zip(right.iter_mut().skip(1))
            .zip(left.iter_mut())
            .zip(self.shape.reflection.iter())
        {
            let scattered = reflection * (r_in + l_in);
            *r_out = r_in - scattered;
            *l_out = l_in + scattered;
        }

        // All internal propagation is lossy; do not clip individual waves
        // because that would change the junction's reflection behavior.
        for (destination, source) in self.left.iter_mut().zip(left) {
            *destination = clean_wave(source * 0.999);
        }
        for (destination, source) in self.right.iter_mut().zip(right) {
            *destination = clean_wave(source * 0.999);
        }
        self.right.last().copied().unwrap_or(0.0)
    }

    pub fn tick(&mut self, excitation: f32) -> f32 {
        let input = f64::from(finite_sample(excitation).clamp(-1.0, 1.0));
        let first = self.step(input);
        let second = self.step(input);
        finite_sample(((first + second) * 0.125) as f32).clamp(-1.0, 1.0)
    }
}

fn clean_wave(value: f64) -> f64 {
    if value.is_finite() && value.abs() >= f64::from(f32::MIN_POSITIVE) {
        value
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::{GlottalControl, Glottis, OralTract, TractShape, SECTIONS};

    #[test]
    fn source_is_bounded_seeded_and_silent_at_zero_level() -> Result<(), &'static str> {
        let control = GlottalControl::new(48000, 120.0, 0.6, 0.7, 1.0, 0.4)
            .ok_or("control")?;
        let mut a = Glottis::new(7);
        let mut b = Glottis::new(7);
        let mut peak = 0.0_f32;
        for _ in 0..48000 {
            let sample = a.tick(control);
            assert_eq!(sample, b.tick(control));
            assert!(sample.is_finite() && sample.abs() <= 1.0);
            peak = peak.max(sample.abs());
        }
        assert!(peak > 0.2);
        let silent = GlottalControl::new(48000, 120.0, 0.6, 0.7, 0.0, 1.0)
            .ok_or("silent")?;
        assert_eq!(a.tick(silent), 0.0);
        a.reset(7);
        b.reset(7);
        assert_eq!(a.tick(control), b.tick(control));
        assert!(GlottalControl::new(48000, f32::NAN, 0.6, 0.7, 1.0, 0.4).is_none());
        Ok(())
    }

    #[test]
    fn uniform_tube_delay_and_reset() -> Result<(), &'static str> {
        let shape = TractShape::new([1.0; SECTIONS]).ok_or("shape")?;
        let mut tract = OralTract::new(shape);
        assert_eq!(tract.tick(1.0), 0.0);
        for _ in 1..21 {
            assert_eq!(tract.tick(0.0), 0.0);
        }
        assert!(tract.tick(0.0) > 0.0);
        tract.reset();
        assert_eq!(tract.tick(0.0), 0.0);
        tract.set_shape(TractShape::neutral());
        assert_eq!(tract.tick(f32::NAN), 0.0);
        assert!(TractShape::new([0.0; SECTIONS]).is_none());
        assert!(TractShape::new([f32::NAN; SECTIONS]).is_none());
        Ok(())
    }

    #[test]
    fn extreme_geometry_has_finite_decaying_response() -> Result<(), &'static str> {
        let shape = TractShape::new(core::array::from_fn(|i| {
            if i % 2 == 0 {
                0.1
            } else {
                4.0
            }
        }))
        .ok_or("shape")?;
        let mut tract = OralTract::new(shape);
        let mut peak = 0.0_f32;
        for n in 0..48000 {
            let sample = tract.tick(if n == 0 { 1.0 } else { 0.0 });
            assert!(sample.is_finite() && sample.abs() <= 1.0);
            peak = peak.max(sample.abs());
            if n > 47000 {
                assert!(sample.abs() < 0.00001);
            }
        }
        assert!(peak > 0.00001);
        Ok(())
    }
}
