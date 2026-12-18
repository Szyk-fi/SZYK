//! DaisySP, Electrosmith, Brian Tice, Tom Erbe, Alexander Petrov-Savchenko
//! (2020, MIT; parent notice).
//! Source/Filters/soap.cpp and fir.h at 2c72eaf9eac5fc0dca1919d65d606da907832618.

use crate::biquad::{Biquad, Coefficients};
use crate::plaits::sine::sine_no_wrap;

/// Control-plane coefficient preparation for the second-order all-pass.
/// Center and bandwidth are positive and limited to one quarter sample rate.
fn soap_coefficients(center: f32, bandwidth: f32) -> Option<Coefficients> {
    if !(0.00001..=0.25).contains(&center) || !(0.00001..=0.25).contains(&bandwidth) {
        return None;
    }
    // -cos(2*pi*center), in half-angle form to avoid loss near DC.
    let sin_center = f64::from(sine_no_wrap(center * 0.5)?);
    let d = 2.0 * sin_center * sin_center - 1.0;
    let sin_bw = f64::from(sine_no_wrap(bandwidth * 0.5)?);
    let cos_bw = f64::from(sine_no_wrap(bandwidth * 0.5 + 0.25)?);
    let tangent = sin_bw / cos_bw;
    let c = (tangent - 1.0) / (tangent + 1.0);
    let a = d * (1.0 - c);
    Coefficients::new([-c, a, 1.0], [a, -c])
}

/// Second-order all-pass split: bandpass plus the source 0.99-weighted
/// band-reject output. Retuning is explicit; coefficients are not prepared
/// inside tick. The two outputs are not an exact complementary pair.
pub struct SoapFilter {
    filter: Biquad,
}

impl SoapFilter {
    pub fn new(center: f32, bandwidth: f32) -> Option<Self> {
        Some(Self {
            filter: Biquad::new(soap_coefficients(center, bandwidth)?),
        })
    }

    pub fn configure(&mut self, center: f32, bandwidth: f32) -> bool {
        let Some(coefficients) = soap_coefficients(center, bandwidth) else {
            return false;
        };
        self.filter.set_coefficients(coefficients);
        true
    }

    pub fn reset(&mut self) {
        self.filter.reset();
    }

    pub fn tick(&mut self, input: f32) -> [f32; 2] {
        let input = crate::finite_sample(input).clamp(-16.0, 16.0);
        let allpass = self.filter.tick(input);
        [(input - allpass) * 0.5, (input + 0.99 * allpass) * 0.5]
    }
}

/// Direct zero-block-latency FIR, using caller-provided immutable
/// immediate-first coefficients and an equally sized mutable history ring.
/// Unlike FFT convolution, the processing cost is O(taps) per sample.
pub struct DirectFir<'a> {
    coefficients: &'a [f32],
    history: &'a mut [f32],
    write: usize,
}

impl<'a> DirectFir<'a> {
    /// 1..=1024 taps, coefficient magnitude <= 16.
    /// Coefficients and storage are validated/prepared off the callback.
    pub fn new(coefficients: &'a [f32], history: &'a mut [f32]) -> Option<Self> {
        if !(1..=1024).contains(&coefficients.len())
            || coefficients.len() != history.len()
            || coefficients.iter().any(|&v| !(-16.0..=16.0).contains(&v))
        {
            return None;
        }
        history.fill(0.0);
        Some(Self {
            coefficients,
            history,
            write: 0,
        })
    }

    pub fn reset(&mut self) {
        self.history.fill(0.0);
        self.write = 0;
    }

    pub fn tick(&mut self, input: f32) -> f32 {
        let Some(slot) = self.history.get_mut(self.write) else {
            return 0.0;
        };
        *slot = crate::finite_sample(input).clamp(-16.0, 16.0);
        let samples = self
            .history
            .iter()
            .take(self.write + 1)
            .rev()
            .chain(self.history.iter().skip(self.write + 1).rev());
        let sum: f64 = samples
            .zip(self.coefficients)
            .map(|(&sample, &coef)| f64::from(sample) * f64::from(coef))
            .sum();
        self.write = (self.write + 1) % self.history.len();
        crate::finite_sample(sum as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::{DirectFir, SoapFilter};

    #[test]
    fn fir_validation_and_history_wrap() -> Result<(), &'static str> {
        let mut history = [0.0; 3];
        let mut fir = DirectFir::new(&[1.0, 2.0, -1.0], &mut history).ok_or("fir")?;
        for (input, expected) in [(1.0, 1.0), (2.0, 4.0), (3.0, 6.0), (4.0, 8.0)] {
            assert_eq!(fir.tick(input), expected);
        }
        fir.reset();
        assert_eq!(fir.tick(1.0), 1.0);
        assert!(DirectFir::new(&[1.0], &mut [0.0; 2]).is_none());
        Ok(())
    }

    #[test]
    fn soap_rejects_bad_controls_and_decays() -> Result<(), &'static str> {
        let mut soap = SoapFilter::new(0.08, 0.025).ok_or("soap")?;
        assert!(!soap.configure(f32::NAN, 0.025));
        let _ = soap.tick(1.0);
        for _ in 0..2048 {
            assert!(soap.tick(0.0).iter().all(|x| x.is_finite()));
        }
        assert!(soap.tick(0.0).iter().all(|x| x.abs() < 1e-6));
        soap.reset();
        assert_eq!(soap.tick(0.0), [0.0; 2]);
        Ok(())
    }
}
