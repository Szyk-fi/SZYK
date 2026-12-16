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

//! Adapted from sndkit dsp/vowel.org and dsp/peakeq.org.
//! Pinned revision f85a5437de51a6f142e4e0c637e7b28aa770c11a.
//! Shared biquad state; coefficient preparation outside the sample loop.

use crate::biquad::{Biquad, Coefficients};
use crate::plaits::sine::sine_no_wrap;

fn valid_rate(sample_rate: u32) -> bool {
    (8000..=192000).contains(&sample_rate)
}

fn tangent_half_angle(normalized: f32) -> Option<f64> {
    let phase = normalized * 0.5;
    let sin = f64::from(sine_no_wrap(phase)?);
    let cos = f64::from(sine_no_wrap(phase + 0.25)?);
    (cos > 0.0).then_some(sin / cos)
}

/// A single formant's center, nominal analog bandwidth and linear peak gain.
/// The normalized peak gain differs from sndkit's unnormalized numerator.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Formant {
    frequency: f32,
    bandwidth: f32,
    gain: f32,
}

impl Formant {
    pub fn new(frequency: f32, bandwidth: f32, gain: f32) -> Option<Self> {
        if !(20.0..=20000.0).contains(&frequency)
            || !(10.0..=10000.0).contains(&bandwidth)
            || !(0.0..=1.0).contains(&gain)
        {
            return None;
        }
        Some(Self {
            frequency,
            bandwidth,
            gain,
        })
    }

    pub fn frequency(self) -> f32 {
        self.frequency
    }

    pub fn morph(self, other: Self, amount: f32) -> Option<Self> {
        if !(0.0..=1.0).contains(&amount) {
            return None;
        }
        let mix = |a: f32, b: f32| a + (b - a) * amount;
        Self::new(
            mix(self.frequency, other.frequency),
            mix(self.bandwidth, other.bandwidth),
            mix(self.gain, other.gain),
        )
    }

    pub fn prepare(self, sample_rate: u32) -> Option<Coefficients> {
        if !valid_rate(sample_rate) || self.frequency >= 0.45 * sample_rate as f32 {
            return None;
        }
        let normalized = self.frequency / sample_rate as f32;
        let g = tangent_half_angle(normalized)?;
        let damping = f64::from(self.bandwidth) / f64::from(self.frequency);
        let g2 = g * g;
        let d = 1.0 + damping * g + g2;
        let b = f64::from(self.gain) * damping * g / d;
        Coefficients::new(
            [b, 0.0, -b],
            [2.0 * (g2 - 1.0) / d, (1.0 - damping * g + g2) / d],
        )
    }
}

/// Five parallel formants, accepting user-authored vocal shapes.
/// No third-party measured voice or preset tables are redistributed.
pub struct VowelFilter {
    bands: [Biquad; 5],
}

impl VowelFilter {
    pub fn new(sample_rate: u32, shape: [Formant; 5]) -> Option<Self> {
        let [a, b, c, d, e] = shape.map(|band| band.prepare(sample_rate));
        Some(Self {
            bands: [a?, b?, c?, d?, e?].map(Biquad::new),
        })
    }

    /// Interpolate the shape parameters before preparing a new filter bank.
    /// This does not interpolate running filter states or guarantee click-free
    /// live coefficient changes; callers may crossfade two prepared banks.
    pub fn morph_shape(
        first: [Formant; 5],
        second: [Formant; 5],
        amount: f32,
    ) -> Option<[Formant; 5]> {
        let mut pairs = first.into_iter().zip(second);
        let [a, b, c, d, e] =
            core::array::from_fn::<_, 5, _>(|_| pairs.next().and_then(|(a, b)| a.morph(b, amount)));
        Some([a?, b?, c?, d?, e?])
    }

    pub fn reset(&mut self) {
        for band in &mut self.bands {
            band.reset();
        }
    }

    pub fn tick(&mut self, input: f32) -> f32 {
        let input = crate::finite_sample(input).clamp(-1.0, 1.0);
        let sum = self
            .bands
            .iter_mut()
            .map(|band| f64::from(band.tick(input)))
            .sum::<f64>();
        crate::finite_sample((sum * 0.2) as f32)
    }
}

/// sndkit peakeq: fold the dry/allpass blend into one stable biquad.
/// Gain is a linear multiplier (1 = neutral), not decibels.
pub fn peak_eq(
    sample_rate: u32,
    frequency: f32,
    bandwidth: f32,
    gain: f32,
) -> Option<Coefficients> {
    if !valid_rate(sample_rate)
        || !(20.0..=0.45 * sample_rate as f32).contains(&frequency)
        || !(10.0..=0.45 * sample_rate as f32).contains(&bandwidth)
        || !(0.0..=4.0).contains(&gain)
    {
        return None;
    }
    let c = tangent_half_angle(bandwidth / sample_rate as f32)?;
    let alpha = (1.0 - c) / (1.0 + c);
    // Use the half-angle identity to avoid rounding cos(omega) to
    // unity at low frequencies in the f32 lookup.
    let half_sine = f64::from(sine_no_wrap(frequency / sample_rate as f32 * 0.5)?);
    let beta = 2.0 * half_sine * half_sine - 1.0;
    let a1 = beta * (1.0 + alpha);
    let gain = f64::from(gain);
    let dry = (1.0 + gain) * 0.5;
    let wet = (1.0 - gain) * 0.5;
    Coefficients::new([dry + wet * alpha, a1, dry * alpha + wet], [a1, alpha])
}

#[cfg(test)]
mod tests {
    use super::{peak_eq, Formant, VowelFilter};
    use crate::biquad::Biquad;
    use crate::plaits::sine::sine_no_wrap;

    #[test]
    fn neutral_eq_and_rejection() -> Result<(), &'static str> {
        let mut eq = Biquad::new(peak_eq(48000, 1000.0, 250.0, 1.0).ok_or("eq")?);
        for n in 0..2048 {
            let input = if n % 17 == 0 { 0.75 } else { -0.25 };
            assert!((eq.tick(input) - input).abs() < 0.00001);
        }
        assert!(peak_eq(48000, f32::NAN, 250.0, 1.0).is_none());
        assert!(peak_eq(48000, 24000.0, 250.0, 1.0).is_none());
        assert!(peak_eq(48000, 1000.0, 0.0, 1.0).is_none());
        Ok(())
    }

    #[test]
    fn eq_center_gain() -> Result<(), &'static str> {
        for gain in [0.25_f32, 1.0, 2.0, 4.0] {
            let mut eq = Biquad::new(peak_eq(48000, 1000.0, 250.0, gain).ok_or("eq")?);
            let mut source = 0.0_f64;
            let mut filtered = 0.0_f64;
            for n in 0..9600 {
                let input = sine_no_wrap((n % 48) as f32 / 48.0).ok_or("sine")? * 0.125;
                let output = eq.tick(input);
                if n >= 4800 {
                    source += f64::from(input) * f64::from(input);
                    filtered += f64::from(output) * f64::from(output);
                }
            }
            assert!((filtered / source - f64::from(gain) * f64::from(gain)).abs() < 0.01);
        }
        Ok(())
    }

    #[test]
    fn low_frequency_eq_retains_center_gain() -> Result<(), &'static str> {
        let mut eq = Biquad::new(peak_eq(192000, 20.0, 10.0, 4.0).ok_or("eq")?);
        let mut source = 0.0_f64;
        let mut filtered = 0.0_f64;
        for n in 0..192000 {
            let input = sine_no_wrap((n % 9600) as f32 / 9600.0).ok_or("sine")? * 0.125;
            let output = eq.tick(input);
            if n >= 96000 {
                source += f64::from(input) * f64::from(input);
                filtered += f64::from(output) * f64::from(output);
            }
        }
        assert!((filtered / source - 16.0).abs() < 0.01);
        Ok(())
    }

    #[test]
    fn vowel_shape_and_decay() -> Result<(), &'static str> {
        let a = Formant::new(600.0, 80.0, 1.0).ok_or("formant")?;
        let b = Formant::new(1000.0, 120.0, 0.5).ok_or("formant")?;
        let shape = VowelFilter::morph_shape([a; 5], [b; 5], 0.5).ok_or("shape")?;
        assert!(shape.iter().all(|band| band.frequency() == 800.0));
        assert!(VowelFilter::morph_shape([a; 5], [b; 5], f32::NAN).is_none());
        assert!(Formant::new(20000.0, 100.0, 1.0)
            .ok_or("high formant")?
            .prepare(8000)
            .is_none());
        let mut bank = VowelFilter::new(48000, shape).ok_or("bank")?;
        assert!(bank.tick(1.0).abs() > 0.0001);
        for n in 0..48000 {
            let value = bank.tick(0.0);
            assert!(value.is_finite());
            if n > 24000 {
                assert!(value.abs() < 0.00001);
            }
        }
        bank.reset();
        assert_eq!(bank.tick(f32::NAN), 0.0);
        Ok(())
    }
}
