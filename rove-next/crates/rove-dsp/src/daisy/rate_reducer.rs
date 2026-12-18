//! DaisySP and Emilie Gillet (2020/2014, MIT; parent notice).
//! Source/Effects/sampleratereducer.cpp at
//! 2c72eaf9eac5fc0dca1919d65d606da907832618.

use crate::stmlib::blep;

/// Fractional sample-and-hold with BLEP-corrected transitions, independent
/// of the integer downsampling/bit-depth Decimator.
#[derive(Default)]
pub struct SampleRateReducer {
    phase: f32,
    held: f32,
    previous: f32,
    next: f32,
}

impl SampleRateReducer {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Rate ratio 0 freezes the hold, 1 updates on every sample.
    /// This recurrence has one sample of output state; at ratio 1 the
    /// BLEP still corrects the transition, so it is not a hard bypass.
    pub fn tick(&mut self, input: f32, ratio: f32) -> Option<f32> {
        if !(0.0..=1.0).contains(&ratio) {
            return None;
        }
        let input = crate::finite_sample(input).clamp(-16.0, 16.0);
        let mut current = self.next;
        let mut next = 0.0;
        self.phase += ratio;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
            let t = (self.phase / ratio).clamp(0.0, 1.0);
            let sample = self.previous + (input - self.previous) * (1.0 - t);
            let delta = sample - self.held;
            let (a, b) = blep(t)?;
            current += delta * a;
            next += delta * b;
            self.held = sample;
        }
        self.next = next + self.held;
        self.previous = input;
        Some(crate::finite_sample(current))
    }
}

#[cfg(test)]
mod tests {
    use super::SampleRateReducer;

    #[test]
    fn freeze_reset_invalid_controls_and_finite_samples() {
        let mut reducer = SampleRateReducer::default();
        for _ in 0..8 {
            assert!(reducer.tick(1.0, 0.5).is_some());
        }
        assert_eq!(reducer.tick(0.0, 0.0), Some(1.0));
        assert_eq!(reducer.tick(-1.0, 0.0), Some(1.0));
        assert!(reducer.tick(0.0, f32::NAN).is_none());
        assert_eq!(reducer.tick(f32::INFINITY, 0.0), Some(1.0));
        reducer.reset();
        assert_eq!(reducer.tick(1.0, 0.0), Some(0.0));
    }
}
