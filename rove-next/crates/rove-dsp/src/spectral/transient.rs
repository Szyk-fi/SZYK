//! Original ROVE spectral-flux onset analysis and harmonic masking.
//! Frame-domain building blocks; no automatic beat or pitch detector.

use super::{effects::magnitude, Complex, MAX_FFT};

#[derive(Clone, Copy, Debug, Default)]
pub struct Onset {
    pub flux: f64,
    pub threshold: f64,
    pub triggered: bool,
}

/// Half-wave rectified spectral magnitude differences, normalized by
/// the current frame's magnitude sum. Tracks an adaptive flux baseline.
pub struct FluxDetector<const B: usize> {
    previous: [f64; B],
    baseline: f64,
    ready: bool,
    remaining: u32,
}

impl<const B: usize> FluxDetector<B> {
    pub fn new() -> Option<Self> {
        if !(2..=MAX_FFT / 2 + 1).contains(&B) {
            return None;
        }
        Some(Self {
            previous: [0.0; B],
            baseline: 0.0,
            ready: false,
            remaining: 0,
        })
    }

    pub fn reset(&mut self) {
        self.previous.fill(0.0);
        self.baseline = 0.0;
        self.ready = false;
        self.remaining = 0;
    }

    /// Baseline update coefficient is in frame units; sensitivity scales
    /// the baseline. Floor prevents tiny changes from causing events.
    /// Holdoff counts complete subsequent frames after a trigger.
    pub fn process(
        &mut self,
        bins: &[Complex],
        adaptation: f64,
        sensitivity: f64,
        floor: f64,
        holdoff: u32,
    ) -> Option<Onset> {
        if bins.len() != B
            || bins.iter().any(|bin| !bin.valid())
            || !(0.0..=1.0).contains(&adaptation)
            || !(1.0..=16.0).contains(&sensitivity)
            || !(0.0..=1.0).contains(&floor)
        {
            return None;
        }
        let mut increase = 0.0;
        let mut sum = 0.0;
        for (old, bin) in self.previous.iter_mut().zip(bins) {
            let current = magnitude(*bin);
            increase += (current - *old).max(0.0);
            sum += current;
            *old = current;
        }
        let flux = if self.ready && sum > 1e-12 {
            (increase / sum).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let threshold = (self.baseline * sensitivity).max(floor);
        let triggered = self.ready && self.remaining == 0 && flux > threshold;
        if triggered {
            self.remaining = holdoff;
        } else {
            self.remaining = self.remaining.saturating_sub(1);
        }
        self.baseline += adaptation * (flux - self.baseline);
        self.ready = true;
        Some(Onset {
            flux,
            threshold,
            triggered,
        })
    }
}

/// Isolate harmonics of a supplied fundamental in fractional FFT-bin units.
/// A triangular mask surrounds each nearest positive integer harmonic.
/// Width is the half-width in bins; outside gain is 1-amount.
/// No pitch estimation or separation of overlapping sources.
pub fn harmonic_mask(
    bins: &mut [Complex],
    fundamental: f64,
    width: f64,
    amount: f64,
) -> Option<()> {
    if !(2..=MAX_FFT / 2 + 1).contains(&bins.len())
        || bins.iter().any(|bin| !bin.valid())
        || !(0.5..=(bins.len() - 1) as f64).contains(&fundamental)
        || !(0.125..=64.0).contains(&width)
        || !(0.0..=1.0).contains(&amount)
    {
        return None;
    }
    for (index, bin) in bins.iter_mut().enumerate() {
        let frequency = index as f64;
        let harmonic = ((frequency / fundamental + 0.5) as u32).max(1);
        let distance = (frequency - f64::from(harmonic) * fundamental).abs();
        let mask = (1.0 - distance / width).clamp(0.0, 1.0);
        let gain = 1.0 - amount + amount * mask;
        bin.re *= gain;
        bin.im *= gain;
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::{harmonic_mask, FluxDetector};
    use crate::spectral::Complex;

    #[test]
    fn flux_detects_rise_and_ignores_fall() -> Result<(), &'static str> {
        let mut detector = FluxDetector::<3>::new().ok_or("detector")?;
        let silent = [Complex::ZERO; 3];
        let loud = [Complex { re: 1.0, im: 0.0 }; 3];
        let first = detector.process(&silent, 0.0, 2.0, 0.1, 0).ok_or("first")?;
        assert!(!first.triggered);
        let rise = detector.process(&loud, 0.0, 2.0, 0.1, 0).ok_or("rise")?;
        assert!(rise.triggered && (rise.flux - 1.0).abs() < 1e-12);
        let fall = detector.process(&silent, 0.0, 2.0, 0.1, 0).ok_or("fall")?;
        assert!(!fall.triggered && fall.flux == 0.0);
        Ok(())
    }

    #[test]
    fn holdoff_and_invalid_frames_preserve_clock() -> Result<(), &'static str> {
        let mut detector = FluxDetector::<2>::new().ok_or("detector")?;
        let silent = [Complex::ZERO; 2];
        let loud = [Complex { re: 2.0, im: 0.0 }; 2];
        detector.process(&silent, 0.0, 1.0, 0.1, 2).ok_or("first")?;
        assert!(
            detector
                .process(&loud, 0.0, 1.0, 0.1, 2)
                .ok_or("rise")?
                .triggered
        );
        assert!(detector.process(&silent, f64::NAN, 1.0, 0.1, 2).is_none());
        assert!(
            !detector
                .process(&silent, 0.0, 1.0, 0.1, 2)
                .ok_or("fall")?
                .triggered
        );
        assert!(
            !detector
                .process(&loud, 0.0, 1.0, 0.1, 2)
                .ok_or("held")?
                .triggered
        );
        detector.process(&silent, 0.0, 1.0, 0.1, 2).ok_or("fall")?;
        assert!(
            detector
                .process(&loud, 0.0, 1.0, 0.1, 2)
                .ok_or("rise")?
                .triggered
        );
        detector.reset();
        assert!(
            !detector
                .process(&loud, 0.0, 1.0, 0.1, 2)
                .ok_or("reset")?
                .triggered
        );
        Ok(())
    }

    #[test]
    fn harmonic_mask_keeps_phase_and_integer_harmonics() -> Result<(), &'static str> {
        let mut bins = [Complex { re: 1.0, im: -1.0 }; 9];
        harmonic_mask(&mut bins, 3.0, 1.0, 1.0).ok_or("mask")?;
        for (i, bin) in bins.iter().enumerate() {
            let expected = if i == 3 || i == 6 { 1.0 } else { 0.0 };
            assert_eq!(bin.re, expected);
            assert_eq!(bin.im, -expected);
        }
        let saved = bins;
        assert!(harmonic_mask(&mut bins, 0.0, 1.0, 1.0).is_none());
        assert_eq!(bins, saved);
        Ok(())
    }
}
