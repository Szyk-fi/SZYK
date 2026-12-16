//! Original ROVE multimode filter blends and feedforward/feedback combs.
//! Prepared coefficients, fixed memory, no allocation in sample processing.

use super::{StateVariable, SvfCoefficients};
use crate::{delay::DelayCursor, finite_sample};

/// Morph from lowpass through bandpass to highpass. Bandpass is scaled
/// by the supplied damping (1/Q) to normalize its resonant peak.
/// Not a constant-loudness crossfade.
pub struct MorphFilter {
    filter: StateVariable,
    damping: f64,
}

impl MorphFilter {
    pub fn new(g: f64, damping: f64) -> Option<Self> {
        Some(Self {
            filter: StateVariable::new(SvfCoefficients::new(g, damping)?),
            damping,
        })
    }

    pub fn reset(&mut self) {
        self.filter.reset();
    }

    /// Retains integrator state; smooth parameter changes externally.
    pub fn configure(&mut self, g: f64, damping: f64) -> Option<()> {
        self.filter
            .set_coefficients(SvfCoefficients::new(g, damping)?);
        self.damping = damping;
        Some(())
    }

    pub fn tick(&mut self, input: f32, morph: f64) -> Option<f32> {
        if !(0.0..=1.0).contains(&morph) {
            return None;
        }
        let bands = self.filter.tick(finite_sample(input).clamp(-1.0, 1.0));
        let low = f64::from(bands.low);
        let band = f64::from(bands.band) * self.damping;
        let high = f64::from(bands.high);
        let value = if morph <= 0.5 {
            low + (band - low) * (2.0 * morph)
        } else {
            band + (high - band) * (2.0 * morph - 1.0)
        };
        Some(finite_sample(value as f32))
    }
}

/// A causal integer-delay comb with independently adjustable feedforward
/// and feedback coefficients. Static settings define the usual transfer
/// H(z)=(1+feedforward*z^-D)/(1-feedback*z^-D).
/// Caller owns the delay storage; output is not normalized or clipped.
pub struct Comb<'a> {
    memory: &'a mut [f32],
    cursor: DelayCursor,
    feedforward: f32,
    feedback: f32,
}

impl<'a> Comb<'a> {
    pub fn new(memory: &'a mut [f32], feedforward: f32, feedback: f32) -> Option<Self> {
        if !(1..=1_000_000).contains(&memory.len())
            || !(-1.0..=1.0).contains(&feedforward)
            || !(-0.95..=0.95).contains(&feedback)
        {
            return None;
        }
        memory.fill(0.0);
        Some(Self {
            memory,
            cursor: DelayCursor::default(),
            feedforward,
            feedback,
        })
    }

    pub fn reset(&mut self) {
        self.cursor.reset(self.memory);
    }

    pub fn tick(&mut self, input: f32) -> Option<f32> {
        let dry = finite_sample(input).clamp(-1.0, 1.0);
        let delayed = self.cursor.read(self.memory, self.memory.len())?;
        let internal = finite_sample(dry + self.feedback * delayed);
        self.cursor.write_sample(self.memory, internal)?;
        Some(finite_sample(internal + self.feedforward * delayed))
    }
}

#[cfg(test)]
mod tests {
    use super::{Comb, MorphFilter};

    #[test]
    fn morph_endpoints_and_rejected_control() -> Result<(), &'static str> {
        let mut low = MorphFilter::new(0.1, 0.7).ok_or("low")?;
        let mut band = MorphFilter::new(0.1, 0.7).ok_or("band")?;
        let mut high = MorphFilter::new(0.1, 0.7).ok_or("high")?;
        for _ in 0..4096 {
            low.tick(0.5, 0.0).ok_or("low")?;
            band.tick(0.5, 0.5).ok_or("band")?;
            high.tick(0.5, 1.0).ok_or("high")?;
        }
        assert!((low.tick(0.5, 0.0).ok_or("low")? - 0.5).abs() < 1e-6);
        assert!(band.tick(0.5, 0.5).ok_or("band")?.abs() < 1e-6);
        assert!(high.tick(0.5, 1.0).ok_or("high")?.abs() < 1e-6);
        assert!(low.tick(0.5, f64::NAN).is_none());
        assert!(low.configure(0.0, 1.0).is_none());
        Ok(())
    }

    #[test]
    fn comb_matches_geometric_impulse() -> Result<(), &'static str> {
        let mut storage = [0.0; 7];
        let mut comb = Comb::new(&mut storage, 0.25, 0.5).ok_or("comb")?;
        let mut expected = 0.75;
        for n in 0..100 {
            let actual = comb.tick(if n == 0 { 1.0 } else { 0.0 }).ok_or("sample")?;
            if n == 0 {
                assert_eq!(actual, 1.0);
            } else if n % 7 == 0 {
                assert!((actual - expected).abs() < 1e-6);
                expected *= 0.5;
            } else {
                assert_eq!(actual, 0.0);
            }
        }
        comb.reset();
        assert_eq!(comb.tick(0.0), Some(0.0));
        Ok(())
    }
}
