//! Soundpipe scale.c, biscale.c, clamp.c and crossfade.c (MIT; parent notice).
//! Pinned 3efb43bdabd0ed23b17c694292b5a79f1692a3ea.
//! Validated controls, f64 interpolation and explicit signal bounds.

#[derive(Clone, Copy)]
pub struct SignalRange {
    minimum: f32,
    maximum: f32,
}

impl SignalRange {
    /// Output endpoints may be reversed for an inverted mapping.
    pub fn new(minimum: f32, maximum: f32) -> Option<Self> {
        (minimum.is_finite() && maximum.is_finite()).then_some(Self { minimum, maximum })
    }

    pub fn unipolar(self, input: f32) -> Option<f32> {
        if !(0.0..=1.0).contains(&input) {
            return None;
        }
        crossfade(self.minimum, self.maximum, input)
    }

    pub fn bipolar(self, input: f32) -> Option<f32> {
        if !(-1.0..=1.0).contains(&input) {
            return None;
        }
        crossfade(self.minimum, self.maximum, (input + 1.0) * 0.5)
    }
}

/// Reject nonfinite or unordered ranges rather than letting clamp panic.
pub fn clamp_signal(input: f32, minimum: f32, maximum: f32) -> Option<f32> {
    if !input.is_finite() || !minimum.is_finite() || !maximum.is_finite() || minimum > maximum {
        return None;
    }
    Some(input.clamp(minimum, maximum))
}

/// Linear two-input crossfade. Double-precision intermediate arithmetic
/// prevents f32 overflow for finite, opposite-sign extreme inputs.
pub fn crossfade(first: f32, second: f32, position: f32) -> Option<f32> {
    if !first.is_finite() || !second.is_finite() || !(0.0..=1.0).contains(&position) {
        return None;
    }
    let position = f64::from(position);
    Some((f64::from(first) * (1.0 - position) + f64::from(second) * position) as f32)
}

#[cfg(test)]
mod tests {
    use super::{clamp_signal, crossfade, SignalRange};

    #[test]
    fn scale_endpoints_reverse_and_extremes() -> Result<(), &'static str> {
        let range = SignalRange::new(2.0, -2.0).ok_or("range")?;
        assert_eq!(range.unipolar(0.0), Some(2.0));
        assert_eq!(range.unipolar(1.0), Some(-2.0));
        assert_eq!(range.bipolar(0.0), Some(0.0));
        assert_eq!(range.bipolar(-1.0), Some(2.0));
        assert_eq!(range.bipolar(1.0), Some(-2.0));
        assert!(range.bipolar(f32::NAN).is_none());
        let extreme = SignalRange::new(-f32::MAX, f32::MAX).ok_or("extreme")?;
        assert_eq!(extreme.unipolar(0.5), Some(0.0));
        assert_eq!(extreme.unipolar(1.0), Some(f32::MAX));
        Ok(())
    }

    #[test]
    fn clamp_and_crossfade_validate_controls() {
        assert_eq!(clamp_signal(-2.0, -1.0, 1.0), Some(-1.0));
        assert_eq!(clamp_signal(2.0, -1.0, 1.0), Some(1.0));
        assert_eq!(clamp_signal(0.0, 1.0, -1.0), None);
        assert_eq!(clamp_signal(f32::INFINITY, 0.0, 1.0), None);
        assert_eq!(crossfade(1.0, -1.0, 0.25), Some(0.5));
        assert_eq!(crossfade(1.0, -1.0, 1.0), Some(-1.0));
        assert_eq!(crossfade(1.0, -1.0, -0.5), None);
        assert_eq!(crossfade(f32::MAX, -f32::MAX, 0.5), Some(0.0));
    }
}
