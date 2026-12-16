//! Original ROVE fixed-hop phase-vocoder time-scaling core.
//! Separate analysis and synthesis hops; normalized weighted overlap-add.
//! No phase locking, automatic transient detector, or pitch resampling.

use super::{
    mirror_real,
    phase::{Estimate, PhaseTracker},
    sin_cos, transform, valid_size, Complex,
};

pub struct Vocoder<const N: usize, const B: usize> {
    tracker: PhaseTracker<B>,
    analysis_hop: usize,
    synthesis_hop: usize,
    history: [f32; N],
    window: [f64; N],
    spectrum: [Complex; N],
    estimates: [Estimate; B],
    phase: [f64; B],
    overlap: [f64; N],
    weights: [f64; N],
    ready: bool,
}

impl<const N: usize, const B: usize> Vocoder<N, B> {
    /// Arbitrary integer
    /// hops in 1..=N/2 are supported. Output/input duration ratio is
    /// synthesis_hop / analysis_hop. Construct off the audio stack.
    pub fn new(analysis_hop: usize, synthesis_hop: usize) -> Option<Self> {
        if N < 16
            || !valid_size(N)
            || B != N / 2 + 1
            || !(1..=N / 2).contains(&analysis_hop)
            || !(1..=N / 2).contains(&synthesis_hop)
        {
            return None;
        }
        let tracker = PhaseTracker::new(analysis_hop)?;
        Some(Self {
            tracker,
            analysis_hop,
            synthesis_hop,
            history: [0.0; N],
            window: core::array::from_fn(|i| {
                sin_cos(core::f64::consts::PI * (i as f64 + 0.5) / N as f64).0
            }),
            spectrum: [Complex::ZERO; N],
            estimates: [Estimate::default(); B],
            phase: [0.0; B],
            overlap: [0.0; N],
            weights: [0.0; N],
            ready: false,
        })
    }

    pub fn reset(&mut self) {
        self.tracker.reset();
        self.history.fill(0.0);
        self.spectrum.fill(Complex::ZERO);
        self.estimates.fill(Estimate::default());
        self.phase.fill(0.0);
        self.overlap.fill(0.0);
        self.weights.fill(0.0);
        self.ready = false;
    }

    pub fn hops(&self) -> (usize, usize) {
        (self.analysis_hop, self.synthesis_hop)
    }

    /// The caller can request a phase reset at a detected transient.
    /// This may introduce phase discontinuities; no crossfade is implied.
    /// At unity hop ratio, original analysis phases are retained.
    /// Startup and flush need zero-padding by the host. Output is finite
    /// but is not clipped; overlapping modified frames may amplify audio.
    pub fn process(&mut self, input: &[f32], output: &mut [f32], reset_phase: bool) -> Option<()> {
        if input.len() != self.analysis_hop || output.len() != self.synthesis_hop {
            return None;
        }
        self.history.rotate_left(self.analysis_hop);
        for (sample, value) in self
            .history
            .iter_mut()
            .skip(N - self.analysis_hop)
            .zip(input)
        {
            *sample = crate::finite_sample(*value).clamp(-1.0, 1.0);
        }
        for ((bin, sample), weight) in self
            .spectrum
            .iter_mut()
            .zip(&self.history)
            .zip(&self.window)
        {
            *bin = Complex {
                re: f64::from(*sample) * weight,
                im: 0.0,
            };
        }
        transform(&mut self.spectrum, false)?;
        let positive = self.spectrum.get_mut(..B)?;
        self.tracker.process(positive, &mut self.estimates)?;

        let unity = self.analysis_hop == self.synthesis_hop;
        for (index, ((bin, estimate), phase)) in positive
            .iter_mut()
            .zip(&self.estimates)
            .zip(&mut self.phase)
            .enumerate()
        {
            let measured = super::phase::argument(*bin);
            if unity || !self.ready || reset_phase || !estimate.reliable {
                *phase = measured / core::f64::consts::TAU;
            } else {
                *phase += estimate.bin * self.synthesis_hop as f64 / N as f64;
            }
            *phase -= *phase as i64 as f64;
            if *phase < 0.0 {
                *phase += 1.0;
            }
            if !unity && index > 0 && index + 1 < B {
                let mag = super::effects::magnitude(*bin);
                let rot = super::phase::rotation(*phase);
                *bin = Complex {
                    re: mag * rot.re,
                    im: mag * rot.im,
                };
            }
        }
        self.ready = true;
        mirror_real(&mut self.spectrum)?;
        transform(&mut self.spectrum, true)?;

        for (((sum, weights), bin), window) in self
            .overlap
            .iter_mut()
            .zip(&mut self.weights)
            .zip(&self.spectrum)
            .zip(&self.window)
        {
            *sum += bin.re * window;
            *weights += window * window;
        }
        for ((out, sum), weight) in output.iter_mut().zip(&self.overlap).zip(&self.weights) {
            *out = if *weight > 1e-12 {
                crate::finite_sample((sum / weight) as f32)
            } else {
                0.0
            };
        }
        self.overlap.rotate_left(self.synthesis_hop);
        self.weights.rotate_left(self.synthesis_hop);
        self.overlap
            .iter_mut()
            .skip(N - self.synthesis_hop)
            .for_each(|v| *v = 0.0);
        self.weights
            .iter_mut()
            .skip(N - self.synthesis_hop)
            .for_each(|v| *v = 0.0);
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::Vocoder;

    #[test]
    fn unity_hop_reconstructs_with_known_delay() -> Result<(), &'static str> {
        let mut vocoder = Vocoder::<64, 33>::new(16, 16).ok_or("vocoder")?;
        let source: [f32; 256] = core::array::from_fn(|i| (i % 19) as f32 / 19.0 - 0.5);
        let mut output = [0.0; 16];
        for block in 0..19 {
            let input: [f32; 16] =
                core::array::from_fn(|i| source.get(block * 16 + i).copied().unwrap_or(0.0));
            vocoder.process(&input, &mut output, false).ok_or("hop")?;
            for (index, actual) in output.iter().enumerate() {
                let expected = (block * 16 + index)
                    .checked_sub(48)
                    .and_then(|i| source.get(i))
                    .copied()
                    .unwrap_or(0.0);
                assert!((*actual - expected).abs() < 1e-6);
            }
        }
        Ok(())
    }

    #[test]
    fn unequal_hops_and_reset_remain_finite() -> Result<(), &'static str> {
        let mut vocoder = Vocoder::<64, 33>::new(16, 24).ok_or("vocoder")?;
        let mut output = [0.0; 24];
        for hop in 0..128 {
            let input = core::array::from_fn::<_, 16, _>(|i| {
                crate::plaits::sine::sine_no_wrap(((hop * 16 + i) % 32) as f32 / 32.0)
                    .unwrap_or(0.0)
                    * 0.25
            });
            vocoder
                .process(&input, &mut output, hop == 24)
                .ok_or("hop")?;
            assert!(output.iter().all(|v| v.is_finite()));
        }
        vocoder.reset();
        vocoder
            .process(&[0.0; 16], &mut output, false)
            .ok_or("reset")?;
        assert!(output.iter().all(|v| v.abs() < 1e-7));
        assert!(Vocoder::<64, 32>::new(16, 16).is_none());
        assert!(Vocoder::<64, 33>::new(0, 16).is_none());
        assert!(vocoder.process(&[0.0; 15], &mut output, false).is_none());
        Ok(())
    }
}
