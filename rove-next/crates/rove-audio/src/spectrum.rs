//! Control-side amplitude spectrum using the shared prepared FFT.

use crate::fft::{Complex, FftPlan};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Window {
    Rectangular,
    Hann,
}

/// Single-sided, coherent-gain-corrected amplitude spectrum.
/// DC and Nyquist bins are not doubled. Not a calibrated power spectral density.
pub struct Spectrum {
    window: Vec<f64>,
    plan: FftPlan,
    work: Vec<Complex>,
    amplitude: Vec<f64>,
    normalization: f64,
}

impl Spectrum {
    pub fn new(size: usize, window: Window) -> Option<Self> {
        if !(64..=8192).contains(&size) || !size.is_power_of_two() {
            return None;
        }
        let window: Vec<_> = (0..size)
            .map(|i| match window {
                Window::Rectangular => 1.0,
                Window::Hann => {
                    let phase = core::f64::consts::TAU * i as f64 / size as f64;
                    0.5 - 0.5 * phase.cos()
                }
            })
            .collect();
        let normalization = 1.0 / window.iter().sum::<f64>();
        let plan = FftPlan::new(size)?;
        Some(Self {
            window,
            plan,
            work: vec![Complex::default(); size],
            amplitude: vec![0.0; size / 2 + 1],
            normalization,
        })
    }

    pub fn bin_hz(&self, bin: usize, sample_rate: u32) -> Option<f64> {
        if bin >= self.amplitude.len() || sample_rate == 0 {
            return None;
        }
        Some(bin as f64 * f64::from(sample_rate) / self.work.len() as f64)
    }

    /// Reuse prepared buffers. Input must contain exactly one FFT window.
    pub fn analyze(&mut self, input: &[f32]) -> Option<&[f64]> {
        let n = self.work.len();
        if input.len() != n {
            return None;
        }
        for ((slot, &sample), &weight) in self.work.iter_mut().zip(input).zip(&self.window) {
            *slot = Complex {
                re: f64::from(rove_dsp::finite_sample(sample)) * weight,
                im: 0.0,
            };
        }
        if !self.plan.forward(&mut self.work) {
            return None;
        }
        for (i, (out, value)) in self.amplitude.iter_mut().zip(&self.work).enumerate() {
            let scale = if i == 0 || i == n / 2 { 1.0 } else { 2.0 };
            *out = value.re.hypot(value.im) * self.normalization * scale;
        }
        Some(&self.amplitude)
    }
}
