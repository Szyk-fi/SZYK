//! Original ROVE uniform partitioned overlap-add FFT convolution.
//! Caller-owned spectral storage, fixed half-FFT hop and no heap allocation.
//! Kernel preparation and history clearing belong outside the audio callback.

use super::{transform, valid_size, Complex};

pub const MAX_PARTITIONS: usize = 256;

/// Two equally sized spectral buffers: one for kernel partitions, one
/// for the input spectrum history. Scratch and overlap are owned by the core.
pub struct PartitionedEngine<M, const N: usize> {
    kernels: M,
    history: M,
    scratch: [Complex; N],
    tail: [f64; N],
    partitions: usize,
    write: usize,
}

impl<M: AsRef<[Complex]> + AsMut<[Complex]>, const N: usize> PartitionedEngine<M, N> {
    /// Returns the required length of EACH spectral storage buffer.
    /// A partition represents N/2 impulse-response coefficients.
    pub fn storage_len(impulse_len: usize) -> Option<usize> {
        if N < 16 || !valid_size(N) || impulse_len == 0 {
            return None;
        }
        let hop = N / 2;
        let partitions = impulse_len.div_ceil(hop);
        if partitions > MAX_PARTITIONS {
            return None;
        }
        partitions.checked_mul(N)
    }

    /// Kernel coefficients must be finite and normalized to [-1,1].
    /// No implicit gain normalization. Both buffers are exclusively
    /// borrowed for the processor lifetime.
    pub fn new(
        impulse: &[f32],
        mut kernels: M,
        mut history: M,
    ) -> Option<Self> {
        let needed = Self::storage_len(impulse.len())?;
        if kernels.as_ref().len() != needed
            || history.as_ref().len() != needed
            || impulse.iter().any(|v| !(-1.0..=1.0).contains(v))
        {
            return None;
        }

        for (partition, source) in kernels
            .as_mut()
            .as_chunks_mut::<N>()
            .0
            .iter_mut()
            .zip(impulse.chunks(N / 2))
        {
            partition.fill(Complex::ZERO);
            for (bin, sample) in partition.iter_mut().zip(source) {
                bin.re = f64::from(*sample);
            }
            transform(partition, false)?;
        }
        history.as_mut().fill(Complex::ZERO);
        Some(Self {
            kernels,
            history,
            scratch: [Complex::ZERO; N],
            tail: [0.0; N],
            partitions: needed / N,
            write: 0,
        })
    }

    pub const fn hop_size(&self) -> usize {
        N / 2
    }

    pub fn partitions(&self) -> usize {
        self.partitions
    }

    /// Preserve the impulse response while clearing all audio history.
    pub fn reset(&mut self) {
        self.history.as_mut().fill(Complex::ZERO);
        self.scratch.fill(Complex::ZERO);
        self.tail.fill(0.0);
        self.write = 0;
    }

    /// Exactly one hop of normalized real input and one hop of output.
    /// Host buffering defines streaming latency. The returned samples
    /// are not clipped; output gain depends on the impulse response.
    pub fn process(&mut self, input: &[f32], output: &mut [f32]) -> Option<()> {
        let hop = N / 2;
        if input.len() != hop || output.len() != hop {
            return None;
        }
        self.scratch.fill(Complex::ZERO);
        for (bin, sample) in self.scratch.iter_mut().zip(input) {
            bin.re = f64::from(crate::finite_sample(*sample).clamp(-1.0, 1.0));
        }
        transform(&mut self.scratch, false)?;
        self.history
            .as_mut()
            .get_mut(self.write * N..(self.write + 1) * N)?
            .copy_from_slice(&self.scratch);

        self.scratch.fill(Complex::ZERO);
        for (index, kernel) in self.kernels.as_ref().as_chunks::<N>().0.iter().enumerate() {
            let frame = (self.write + self.partitions - index) % self.partitions;
            let source = self.history.as_ref().get(frame * N..(frame + 1) * N)?;
            for ((sum, sample), coefficient) in self.scratch.iter_mut().zip(source).zip(kernel) {
                let product = sample.product(*coefficient);
                sum.re += product.re;
                sum.im += product.im;
            }
        }
        transform(&mut self.scratch, true)?;
        let (first, second) = self.scratch.split_at(hop);
        for (((out, tail), a), b) in output
            .iter_mut()
            .zip(self.tail.iter_mut())
            .zip(first)
            .zip(second)
        {
            *out = crate::finite_sample((a.re + *tail) as f32);
            *tail = b.re;
        }
        self.write = (self.write + 1) % self.partitions;
        Some(())
    }
}

/// Borrowed-storage compatibility alias.
pub type Partitioned<'a, const N: usize> = PartitionedEngine<&'a mut [Complex], N>;

#[cfg(test)]
mod tests {
    use super::{Complex, Partitioned};

    #[test]
    fn impulse_across_partitions_and_ring_wrap() -> Result<(), &'static str> {
        let mut kernel = [Complex::ZERO; 48];
        let mut history = [Complex::ZERO; 48];
        let impulse: [f32; 21] = core::array::from_fn(|i| (i + 1) as f32 * 0.02);
        let mut convolver =
            Partitioned::<16>::new(&impulse, &mut kernel, &mut history).ok_or("kernel")?;
        assert_eq!(convolver.partitions(), 3);
        let mut output = [0.0; 8];
        for block in 0..10 {
            let input: [f32; 8] =
                core::array::from_fn(|i| if block == 0 && i == 7 { 1.0 } else { 0.0 });
            convolver.process(&input, &mut output).ok_or("block")?;
            for (index, sample) in output.iter().enumerate() {
                let expected = (block * 8 + index)
                    .checked_sub(7)
                    .and_then(|i| impulse.get(i))
                    .copied()
                    .unwrap_or(0.0);
                assert!((*sample - expected).abs() < 1e-6);
            }
        }
        convolver.reset();
        convolver.process(&[0.0; 8], &mut output).ok_or("reset")?;
        assert!(output.iter().all(|v| v.abs() < 1e-6));
        Ok(())
    }

    #[test]
    fn matches_direct_convolution() -> Result<(), &'static str> {
        let impulse: [f32; 77] = core::array::from_fn(|i| (i % 7) as f32 * 0.03 - 0.08);
        let source: [f32; 192] = core::array::from_fn(|i| (i % 13) as f32 * 0.07 - 0.4);
        let mut kernel = [Complex::ZERO; 160];
        let mut history = [Complex::ZERO; 160];
        let mut convolver =
            Partitioned::<32>::new(&impulse, &mut kernel, &mut history).ok_or("kernel")?;
        let mut output = [0.0; 16];
        for block in 0..18 {
            let input: [f32; 16] =
                core::array::from_fn(|i| source.get(block * 16 + i).copied().unwrap_or(0.0));
            convolver.process(&input, &mut output).ok_or("block")?;
            for (index, sample) in output.iter().enumerate() {
                let position = block * 16 + index;
                let mut expected = 0.0;
                for (offset, coefficient) in impulse.iter().enumerate() {
                    if let Some(value) = position.checked_sub(offset).and_then(|i| source.get(i)) {
                        expected += f64::from(*value) * f64::from(*coefficient);
                    }
                }
                assert!((f64::from(*sample) - expected).abs() < 1e-6);
            }
        }
        Ok(())
    }

    #[test]
    fn storage_contract_and_invalid_hops() -> Result<(), &'static str> {
        assert_eq!(Partitioned::<16>::storage_len(2048), Some(4096));
        assert!(Partitioned::<16>::storage_len(2049).is_none());
        assert!(Partitioned::<15>::storage_len(1).is_none());
        let mut kernel = [Complex::ZERO; 16];
        let mut history = [Complex::ZERO; 16];
        let mut convolver =
            Partitioned::<16>::new(&[1.0], &mut kernel, &mut history).ok_or("kernel")?;
        let mut output = [0.0; 8];
        assert!(convolver.process(&[1.0; 7], &mut output).is_none());
        convolver
            .process(&[0.5; 8], &mut output)
            .ok_or("identity")?;
        assert!(output.iter().all(|v| (*v - 0.5).abs() < 1e-6));
        Ok(())
    }
}
