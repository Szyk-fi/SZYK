//! Original ROVE positive-frequency spectral effects.
//! These operate on frame bins, not sample-domain audio.
use super::{Complex, MAX_FFT};

pub(super) fn magnitude(bin: Complex) -> f64 {
    let power = bin.power();
    if power < 1e-24 {
        return 0.0;
    }
    // Positive normal-domain sqrt: exponent-halving seed, six Newton steps.
    let mut root = f64::from_bits((power.to_bits() >> 1) + 0x1ff8_0000_0000_0000);
    for _ in 0..6 {
        root = 0.5 * (root + power / root);
    }
    root
}

fn valid_bins(bins: &[Complex]) -> bool {
    (2..=MAX_FFT / 2 + 1).contains(&bins.len()) && bins.iter().all(|bin| bin.valid())
}

/// Attenuate bins whose magnitude is below a linear threshold. Threshold
/// uses raw, unnormalized FFT units; gain is applied to both components.
pub fn gate(bins: &mut [Complex], threshold: f64, attenuation: f64) -> Option<()> {
    if !valid_bins(bins)
        || !(0.0..=1.0e12).contains(&threshold)
        || !(0.0..=1.0).contains(&attenuation)
    {
        return None;
    }
    let power = threshold * threshold;
    for bin in bins {
        if bin.power() < power {
            bin.re *= attenuation;
            bin.im *= attenuation;
        }
    }
    Some(())
}

/// Linear complex crossfade between matching spectra. Phases can cancel;
/// this is not magnitude interpolation or phase-vocoder morphing.
pub fn morph(bins: &mut [Complex], target: &[Complex], amount: f64) -> Option<()> {
    if bins.len() != target.len()
        || !valid_bins(bins)
        || !valid_bins(target)
        || !(0.0..=1.0).contains(&amount)
    {
        return None;
    }
    for (a, b) in bins.iter_mut().zip(target) {
        a.re = (1.0 - amount) * a.re + amount * b.re;
        a.im = (1.0 - amount) * a.im + amount * b.im;
    }
    Some(())
}

/// Frozen magnitudes blended with live magnitudes while retaining live
/// phase. Near-zero live bins use the captured phase instead. This is
/// not autonomous phase propagation or a continuous frozen oscillator.
pub struct MagnitudeFreeze<const B: usize> {
    captured: [Complex; B],
    magnitudes: [f64; B],
    ready: bool,
}

impl<const B: usize> MagnitudeFreeze<B> {
    pub fn new() -> Option<Self> {
        if !(2..=MAX_FFT / 2 + 1).contains(&B) {
            return None;
        }
        Some(Self {
            captured: [Complex::ZERO; B],
            magnitudes: [0.0; B],
            ready: false,
        })
    }

    pub fn capture(&mut self, bins: &[Complex]) -> Option<()> {
        if bins.len() != B || !valid_bins(bins) {
            return None;
        }
        for ((target, mag), source) in self
            .captured
            .iter_mut()
            .zip(&mut self.magnitudes)
            .zip(bins)
        {
            *target = *source;
            *mag = magnitude(*source);
        }
        self.ready = true;
        Some(())
    }

    pub fn clear(&mut self) {
        self.ready = false;
    }

    pub fn apply(&self, bins: &mut [Complex], amount: f64) -> Option<()> {
        if !self.ready
            || bins.len() != B
            || !valid_bins(bins)
            || !(0.0..=1.0).contains(&amount)
        {
            return None;
        }
        if amount == 0.0 {
            return Some(());
        }
        for ((bin, captured), frozen) in bins
            .iter_mut()
            .zip(&self.captured)
            .zip(&self.magnitudes)
        {
            let live = magnitude(*bin);
            if live > 0.0 {
                let target = (1.0 - amount) * live + amount * frozen;
                let scale = target / live;
                bin.re = (bin.re * scale).clamp(-super::MAX_COMPONENT, super::MAX_COMPONENT);
                bin.im = (bin.im * scale).clamp(-super::MAX_COMPONENT, super::MAX_COMPONENT);
            } else {
                bin.re = captured.re * amount;
                bin.im = captured.im * amount;
            }
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::{gate, magnitude, morph, MagnitudeFreeze};
    use crate::spectral::Complex;

    #[test]
    fn gate_and_morph_preserve_expected_components() -> Result<(), &'static str> {
        let mut bins = [
            Complex { re: 1.0, im: 0.0 },
            Complex { re: 3.0, im: 4.0 },
        ];
        gate(&mut bins, 2.0, 0.25).ok_or("gate")?;
        assert_eq!(bins, [Complex { re: 0.25, im: 0.0 }, Complex { re: 3.0, im: 4.0 }]);
        let target = [Complex::ZERO; 2];
        morph(&mut bins, &target, 0.5).ok_or("morph")?;
        assert_eq!(bins, [Complex { re: 0.125, im: 0.0 }, Complex { re: 1.5, im: 2.0 }]);
        let saved = bins;
        assert!(morph(&mut bins, &target, f64::NAN).is_none());
        assert_eq!(bins, saved);
        Ok(())
    }

    #[test]
    fn freeze_retains_live_phase_and_handles_silence() -> Result<(), &'static str> {
        let mut freeze = MagnitudeFreeze::<2>::new().ok_or("freeze")?;
        let captured = [Complex { re: 3.0, im: 4.0 }, Complex { re: 0.0, im: 2.0 }];
        freeze.capture(&captured).ok_or("capture")?;
        let mut live = [Complex { re: 0.0, im: -1.0 }, Complex::ZERO];
        let saved = live;
        freeze.apply(&mut live, 0.0).ok_or("identity")?;
        assert_eq!(live, saved);
        freeze.apply(&mut live, 1.0).ok_or("apply")?;
        let [a, b] = live;
        assert!(a.re.abs() < 1e-12 && (a.im + 5.0).abs() < 1e-12);
        assert_eq!(b, Complex { re: 0.0, im: 2.0 });
        freeze.clear();
        assert!(freeze.apply(&mut live, 1.0).is_none());
        Ok(())
    }

    #[test]
    fn magnitude_matches_known_lengths() {
        for scale in [1e-9, 0.01, 1.0, 1000.0, 1e9] {
            let bin = Complex { re: 3.0 * scale, im: 4.0 * scale };
            assert!((magnitude(bin) / scale - 5.0).abs() < 1e-12);
        }
    }
}
