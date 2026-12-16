//! Original ROVE spectral envelope transfer and per-bin dynamics.
//! Operates on unnormalized positive-frequency FFT frames.

use super::{Complex, MAX_COMPONENT, MAX_FFT};

fn valid(bins: &[Complex]) -> bool {
    (2..=MAX_FFT / 2 + 1).contains(&bins.len()) && bins.iter().all(|bin| bin.valid())
}

fn magnitude(bin: Complex) -> f64 {
    let power = bin.power();
    if power < 1e-24 {
        return 0.0;
    }
    let mut root = f64::from_bits((power.to_bits() >> 1) + 0x1ff8_0000_0000_0000);
    for _ in 0..6 {
        root = 0.5 * (root + power / root);
    }
    root
}

fn scale(bin: &mut Complex, gain: f64) {
    bin.re = (bin.re * gain).clamp(-MAX_COMPONENT, MAX_COMPONENT);
    bin.im = (bin.im * gain).clamp(-MAX_COMPONENT, MAX_COMPONENT);
}

/// Transfer a smoothed modulator magnitude envelope onto a carrier.
/// Carrier phase and relative fine structure are retained. The local
/// carrier envelope is compensated with a bounded gain to avoid
/// amplifying silent bins. Both inputs use the same FFT normalization.
/// Radius is in bins. No speech-specific pitch or transient tracking.
pub struct CrossSynthesis<const B: usize> {
    carrier_envelope: [f64; B],
    modulator_envelope: [f64; B],
}

impl<const B: usize> CrossSynthesis<B> {
    pub fn new() -> Option<Self> {
        if !(2..=MAX_FFT / 2 + 1).contains(&B) {
            return None;
        }
        Some(Self {
            carrier_envelope: [0.0; B],
            modulator_envelope: [0.0; B],
        })
    }

    pub fn process(
        &mut self,
        carrier: &mut [Complex],
        modulator: &[Complex],
        radius: usize,
        amount: f64,
        max_gain: f64,
    ) -> Option<()> {
        if carrier.len() != B
            || modulator.len() != B
            || !valid(carrier)
            || !valid(modulator)
            || radius >= B
            || radius > 64
            || !(0.0..=1.0).contains(&amount)
            || !(1.0..=64.0).contains(&max_gain)
        {
            return None;
        }
        if amount == 0.0 {
            return Some(());
        }
        smooth(carrier, &mut self.carrier_envelope, radius)?;
        smooth(modulator, &mut self.modulator_envelope, radius)?;
        for ((bin, dry), wet) in carrier
            .iter_mut()
            .zip(&self.carrier_envelope)
            .zip(&self.modulator_envelope)
        {
            let ratio = if *dry > 1e-12 {
                (wet / dry).min(max_gain)
            } else {
                0.0
            };
            scale(bin, 1.0 - amount + amount * ratio);
        }
        carrier.first_mut()?.im = 0.0;
        carrier.last_mut()?.im = 0.0;
        Some(())
    }
}

/// Sliding box average, O(B), with shortened windows at spectrum edges.
fn smooth(input: &[Complex], output: &mut [f64], radius: usize) -> Option<()> {
    let mut sum = input
        .iter()
        .take(radius + 1)
        .map(|bin| magnitude(*bin))
        .sum::<f64>();
    for (i, out) in output.iter_mut().enumerate() {
        let start = i.saturating_sub(radius);
        let end = (i + radius + 1).min(input.len());
        *out = (sum / (end - start) as f64).max(0.0);
        if i >= radius {
            sum -= magnitude(*input.get(i - radius)?);
        }
        if let Some(bin) = input.get(i + radius + 1) {
            sum += magnitude(*bin);
        }
    }
    Some(())
}

/// Linear-magnitude compressor above a threshold, with attack/release
/// smoothing per frame. A ratio of 1 is neutral in steady state.
/// The transfer uses excess magnitude divided by ratio, not a dB slope.
/// All bins are processed independently; no stereo linking.
pub struct SpectralDynamics<const B: usize> {
    gain: [f64; B],
}

impl<const B: usize> SpectralDynamics<B> {
    pub fn new() -> Option<Self> {
        if !(2..=MAX_FFT / 2 + 1).contains(&B) {
            return None;
        }
        Some(Self { gain: [1.0; B] })
    }

    pub fn reset(&mut self) {
        self.gain.fill(1.0);
    }

    /// Smoothing factors in [0,1]; 1 means immediate response.
    pub fn process(
        &mut self,
        bins: &mut [Complex],
        threshold: f64,
        ratio: f64,
        attack: f64,
        release: f64,
    ) -> Option<()> {
        if bins.len() != B
            || !valid(bins)
            || !(0.0..=MAX_COMPONENT).contains(&threshold)
            || !(1.0..=100.0).contains(&ratio)
            || !(0.0..=1.0).contains(&attack)
            || !(0.0..=1.0).contains(&release)
        {
            return None;
        }
        for (bin, gain) in bins.iter_mut().zip(&mut self.gain) {
            let level = magnitude(*bin);
            let target = if level > threshold {
                (threshold + (level - threshold) / ratio) / level
            } else {
                1.0
            };
            let coefficient = if target < *gain { attack } else { release };
            *gain += coefficient * (target - *gain);
            scale(bin, *gain);
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::{smooth, Complex, CrossSynthesis, SpectralDynamics};

    #[test]
    fn box_envelope_matches_edges() -> Result<(), &'static str> {
        let input = [1.0, 3.0, 5.0, 7.0].map(|re| Complex { re, im: 0.0 });
        let mut output = [0.0; 4];
        smooth(&input, &mut output, 1).ok_or("smooth")?;
        for (a, b) in output.iter().zip([2.0, 3.0, 5.0, 6.0]) {
            assert!((*a - b).abs() < 1e-12);
        }
        Ok(())
    }

    #[test]
    fn cross_synthesis_transfers_magnitude_without_phase_loss() -> Result<(), &'static str> {
        let mut cross = CrossSynthesis::<3>::new().ok_or("cross")?;
        let mut carrier = [Complex::ZERO, Complex { re: 0.0, im: -2.0 }, Complex::ZERO];
        let modulator = [Complex::ZERO, Complex { re: 5.0, im: 0.0 }, Complex::ZERO];
        cross
            .process(&mut carrier, &modulator, 0, 1.0, 4.0)
            .ok_or("frame")?;
        assert!((carrier.get(1).ok_or("bin")?.im + 5.0).abs() < 1e-12);
        assert_eq!(carrier.first().copied(), Some(Complex::ZERO));
        let saved = carrier;
        assert!(cross
            .process(&mut carrier, &modulator, 3, 1.0, 4.0)
            .is_none());
        assert_eq!(carrier, saved);
        Ok(())
    }

    #[test]
    fn dynamics_attack_release_and_phase() -> Result<(), &'static str> {
        let mut dynamics = SpectralDynamics::<2>::new().ok_or("dynamics")?;
        let loud = [Complex { re: 3.0, im: 4.0 }; 2];
        let mut bins = loud;
        dynamics
            .process(&mut bins, 1.0, 4.0, 1.0, 0.5)
            .ok_or("compress")?;
        for bin in bins {
            assert!((bin.re - 1.2).abs() < 1e-12);
            assert!((bin.im - 1.6).abs() < 1e-12);
        }
        let mut quiet = [Complex { re: 1.0, im: 0.0 }; 2];
        dynamics
            .process(&mut quiet, 1.0, 4.0, 1.0, 0.5)
            .ok_or("release")?;
        assert!(quiet.iter().all(|v| (v.re - 0.7).abs() < 1e-12));
        dynamics.reset();
        let mut bins = loud;
        dynamics
            .process(&mut bins, 1.0, 1.0, 1.0, 1.0)
            .ok_or("neutral")?;
        assert_eq!(bins, loud);
        Ok(())
    }
}
