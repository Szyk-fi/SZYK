//! Fixed-frame, half-overlap real STFT with sine analysis/synthesis windows.
//! Processing is synchronous per hop. The host must budget the frame burst.
use super::{mirror_real, sin_cos, transform, valid_size, Complex};

pub struct Stft<const N: usize> {
    window: [f64; N],
    history: [f32; N],
    spectrum: [Complex; N],
    tail: [f64; N],
}

impl<const N: usize> Stft<N> {
    pub fn new() -> Option<Self> {
        if N < 16 || !valid_size(N) {
            return None;
        }
        let window =
            core::array::from_fn(|i| sin_cos(core::f64::consts::PI * i as f64 / N as f64).0);
        Some(Self {
            window,
            history: [0.0; N],
            spectrum: [Complex::ZERO; N],
            tail: [0.0; N],
        })
    }

    pub const fn hop_size(&self) -> usize {
        N / 2
    }

    /// The identity processor has one hop of latency.
    pub fn reset(&mut self) {
        self.history.fill(0.0);
        self.spectrum.fill(Complex::ZERO);
        self.tail.fill(0.0);
    }

    /// Process exactly one hop. The callback sees DC through Nyquist,
    /// inclusive. Negative frequencies are rebuilt for real output.
    /// Input/output lengths are validated before state changes.
    pub fn process(
        &mut self,
        input: &[f32],
        output: &mut [f32],
        edit: impl FnOnce(&mut [Complex]),
    ) -> Option<()> {
        let half = N / 2;
        if input.len() != half || output.len() != half {
            return None;
        }
        self.history.rotate_left(half);
        for (target, sample) in self.history.iter_mut().skip(half).zip(input) {
            *target = crate::finite_sample(*sample).clamp(-1.0, 1.0);
        }
        for ((bin, sample), weight) in self
            .spectrum
            .iter_mut()
            .zip(&self.history)
            .zip(&self.window)
        {
            *bin = Complex {
                re: f64::from(*sample) * *weight,
                im: 0.0,
            };
        }
        transform(&mut self.spectrum, false)?;
        edit(self.spectrum.get_mut(..=half)?);
        mirror_real(&mut self.spectrum)?;
        transform(&mut self.spectrum, true)?;

        let (first, second) = self.spectrum.split_at(half);
        let (w1, w2) = self.window.split_at(half);
        for ((((out, tail), a), b), (wa, wb)) in output
            .iter_mut()
            .zip(self.tail.iter_mut())
            .zip(first)
            .zip(second)
            .zip(w1.iter().zip(w2))
        {
            *out = crate::finite_sample((a.re * wa + *tail) as f32);
            *tail = b.re * wb;
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::Stft;

    #[test]
    fn identity_overlap_add_and_latency() -> Result<(), &'static str> {
        let mut stft = Stft::<128>::new().ok_or("stft")?;
        let mut previous = [0.0; 64];
        let mut output = [0.0; 64];
        for hop in 0..24 {
            let input: [f32; 64] =
                core::array::from_fn(|i| ((i + hop * 64) % 31) as f32 / 31.0 - 0.5);
            stft.process(&input, &mut output, |_| {}).ok_or("hop")?;
            for (a, b) in previous.iter().zip(output) {
                assert!((*a - b).abs() < 1e-6);
            }
            previous = input;
        }
        stft.reset();
        stft.process(&[0.0; 64], &mut output, |_| {})
            .ok_or("reset")?;
        assert!(output.iter().all(|v| v.abs() < 1e-7));
        Ok(())
    }

    #[test]
    fn mute_spectrum_and_invalid_hop() -> Result<(), &'static str> {
        let mut stft = Stft::<64>::new().ok_or("stft")?;
        let mut output = [0.0; 32];
        assert!(stft.process(&[0.0; 31], &mut output, |_| {}).is_none());
        for _ in 0..4 {
            stft.process(&[1.0; 32], &mut output, |bins| {
                bins.fill(super::Complex::ZERO)
            })
            .ok_or("hop")?;
            assert!(output.iter().all(|v| *v == 0.0));
        }
        assert!(Stft::<15>::new().is_none());
        Ok(())
    }
}
