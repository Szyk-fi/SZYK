//! Control-side radix-2 FFT. No FFT execution belongs in the audio callback.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Window {
    Rectangular,
    Hann,
}

#[derive(Clone, Copy, Default)]
struct Complex {
    re: f64,
    im: f64,
}

impl Complex {
    fn multiply(self, rhs: Self) -> Self {
        Self {
            re: self.re * rhs.re - self.im * rhs.im,
            im: self.re * rhs.im + self.im * rhs.re,
        }
    }
}

/// Single-sided, coherent-gain-corrected amplitude spectrum.
/// DC and Nyquist bins are not doubled. Not a calibrated power spectral density.
pub struct Spectrum {
    window: Vec<f64>,
    twiddles: Vec<Complex>,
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
        let twiddles = (0..size / 2)
            .map(|i| {
                let phase = -core::f64::consts::TAU * i as f64 / size as f64;
                Complex {
                    re: phase.cos(),
                    im: phase.sin(),
                }
            })
            .collect();
        Some(Self {
            window,
            twiddles,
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
        let shift = usize::BITS - n.trailing_zeros();
        for i in 0..n {
            let reversed = i.reverse_bits() >> shift;
            if i < reversed {
                self.work.swap(i, reversed);
            }
        }
        let mut width = 2;
        while width <= n {
            let half = width / 2;
            let stride = n / width;
            for chunk in self.work.chunks_exact_mut(width) {
                let (left, right) = chunk.split_at_mut(half);
                for (i, (a, b)) in left.iter_mut().zip(right).enumerate() {
                    let t = b.multiply(self.twiddles[i * stride]);
                    let u = *a;
                    *a = Complex {
                        re: u.re + t.re,
                        im: u.im + t.im,
                    };
                    *b = Complex {
                        re: u.re - t.re,
                        im: u.im - t.im,
                    };
                }
            }
            width *= 2;
        }
        for (i, (out, value)) in self.amplitude.iter_mut().zip(&self.work).enumerate() {
            let scale = if i == 0 || i == n / 2 { 1.0 } else { 2.0 };
            *out = value.re.hypot(value.im) * self.normalization * scale;
        }
        Some(&self.amplitude)
    }
}
