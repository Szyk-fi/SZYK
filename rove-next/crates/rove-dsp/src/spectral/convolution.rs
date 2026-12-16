//! Original ROVE overlap-add FFT convolution for short impulse responses.
//! Fixed hop N/2; one unpartitioned kernel. Long IRs need partitioning.
//! Construct outside the audio callback and budget synchronous FFT bursts.

use super::{transform, valid_size, Complex};

pub struct Convolver<const N: usize> {
    kernel: [Complex; N],
    scratch: [Complex; N],
    tail: [f64; N],
}

impl<const N: usize> Convolver<N> {
    /// Kernel coefficients must be finite and in [-1,1].
    /// The kernel is zero-padded and transformed once, at construction.
    /// No implicit gain normalization: caller prepares the impulse response.
    pub fn new(impulse: &[f32]) -> Option<Self> {
        if N < 16
            || !valid_size(N)
            || !(1..=N / 2 + 1).contains(&impulse.len())
            || impulse.iter().any(|v| !(-1.0..=1.0).contains(v))
        {
            return None;
        }
        let mut kernel = [Complex::ZERO; N];
        for (bin, sample) in kernel.iter_mut().zip(impulse) {
            bin.re = f64::from(*sample);
        }
        transform(&mut kernel, false)?;
        Some(Self {
            kernel,
            scratch: [Complex::ZERO; N],
            tail: [0.0; N],
        })
    }

    pub const fn hop_size(&self) -> usize {
        N / 2
    }

    /// Retains the prepared impulse response.
    pub fn reset(&mut self) {
        self.scratch.fill(Complex::ZERO);
        self.tail.fill(0.0);
    }

    /// Linear convolution, not circular convolution. Inputs are sanitized
    /// and constrained to normalized audio. Outputs are not clipped:
    /// downstream gain staging is required. The block scheduler adds
    /// whatever buffering latency it uses to deliver a complete hop.
    pub fn process(&mut self, input: &[f32], output: &mut [f32]) -> Option<()> {
        let half = N / 2;
        if input.len() != half || output.len() != half {
            return None;
        }
        self.scratch.fill(Complex::ZERO);
        for (bin, sample) in self.scratch.iter_mut().zip(input) {
            bin.re = f64::from(crate::finite_sample(*sample).clamp(-1.0, 1.0));
        }
        transform(&mut self.scratch, false)?;
        for (bin, kernel) in self.scratch.iter_mut().zip(&self.kernel) {
            *bin = bin.product(*kernel);
        }
        transform(&mut self.scratch, true)?;
        let (first, second) = self.scratch.split_at(half);
        for (((out, tail), a), b) in output
            .iter_mut()
            .zip(self.tail.iter_mut())
            .zip(first)
            .zip(second)
        {
            *out = crate::finite_sample((a.re + *tail) as f32);
            *tail = b.re;
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::Convolver;

    #[test]
    fn impulse_crosses_block_boundary() -> Result<(), &'static str> {
        let mut convolution = Convolver::<16>::new(&[1.0, 0.5, -0.25]).ok_or("kernel")?;
        let mut input = [0.0; 8];
        *input.last_mut().ok_or("sample")? = 1.0;
        let mut output = [0.0; 8];
        convolution.process(&input, &mut output).ok_or("block")?;
        assert!(output.iter().take(7).all(|v| v.abs() < 1e-6));
        assert!((output.last().ok_or("last")? - 1.0).abs() < 1e-6);
        convolution.process(&[0.0; 8], &mut output).ok_or("tail")?;
        let expected = [0.5, -0.25, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        for (a, b) in output.iter().zip(expected) {
            assert!((*a - b).abs() < 1e-6);
        }
        convolution.reset();
        convolution.process(&[0.0; 8], &mut output).ok_or("reset")?;
        assert!(output.iter().all(|v| v.abs() < 1e-6));
        Ok(())
    }

    #[test]
    fn matches_direct_fir_at_maximum_kernel_length() -> Result<(), &'static str> {
        let kernel: [f32; 33] = core::array::from_fn(|i| (i % 7) as f32 * 0.03 - 0.08);
        let source: [f32; 256] = core::array::from_fn(|i| (i % 13) as f32 * 0.07 - 0.4);
        let mut convolution = Convolver::<64>::new(&kernel).ok_or("kernel")?;
        let mut output = [0.0; 32];
        for (block, input) in source.as_chunks::<32>().0.iter().enumerate() {
            convolution.process(input, &mut output).ok_or("block")?;
            for (index, actual) in output.iter().enumerate() {
                let position = block * 32 + index;
                let mut expected = 0.0_f64;
                for (offset, coefficient) in kernel.iter().enumerate() {
                    if let Some(sample) = position.checked_sub(offset).and_then(|i| source.get(i)) {
                        expected += f64::from(*sample) * f64::from(*coefficient);
                    }
                }
                assert!((f64::from(*actual) - expected).abs() < 1e-6);
            }
        }
        Ok(())
    }

    #[test]
    fn invalid_kernel_and_hop_do_not_disturb_state() -> Result<(), &'static str> {
        assert!(Convolver::<16>::new(&[]).is_none());
        assert!(Convolver::<16>::new(&[1.0; 10]).is_none());
        assert!(Convolver::<16>::new(&[f32::NAN]).is_none());
        let mut convolution = Convolver::<16>::new(&[1.0]).ok_or("kernel")?;
        let mut output = [0.0; 8];
        assert!(convolution.process(&[1.0; 7], &mut output).is_none());
        convolution
            .process(&[0.25; 8], &mut output)
            .ok_or("identity")?;
        assert!(output.iter().all(|v| (*v - 0.25).abs() < 1e-6));
        Ok(())
    }
}
