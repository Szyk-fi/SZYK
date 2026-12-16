//! DaisySP, Electrosmith and Emilie Gillet (2020, MIT; parent notice).
//! Pinned 2c72eaf9eac5fc0dca1919d65d606da907832618:
//! Source/Synthesis/formantosc.cpp and vosim.cpp.
//! Frequencies are explicit positive cycles/sample; negative sync is excluded.

use crate::plaits::sine::sine;
use crate::stmlib::blep;

fn wave(phase: f32) -> f32 {
    // All callers have phase >= -1; the offset permits signed phase shifts.
    sine(phase + 2.0).unwrap_or(0.0)
}

fn advance(phase: f32, increment: f32) -> f32 {
    let next = phase + increment;
    if next >= 1.0 {
        next - 1.0
    } else {
        next
    }
}

fn valid_frequency(frequency: f32) -> bool {
    (0.0..=0.25).contains(&frequency)
}

/// Synchronized single formant sine with two-sample BLEP correction.
/// Shift is in cycles [-1,1], with a per-sample transition at sync.
#[derive(Default)]
pub struct FormantOscillator {
    carrier: f32,
    formant: f32,
    shift: f32,
    next: f32,
}

impl FormantOscillator {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn tick(&mut self, carrier: f32, formant: f32, shift: f32) -> Option<f32> {
        if !valid_frequency(carrier)
            || !valid_frequency(formant)
            || !(-1.0..=1.0).contains(&shift)
        {
            return None;
        }
        let mut current = self.next;
        let mut next = 0.0;
        self.carrier += carrier;
        if self.carrier >= 1.0 {
            self.carrier -= 1.0;
            let t = (self.carrier / carrier).clamp(0.0, 1.0);
            let before = wave(self.formant + (1.0 - t) * formant
                + self.shift + (shift - self.shift) * (1.0 - t));
            let after = wave(shift);
            let delta = after - before;
            let (a, b) = blep(t)?;
            current += delta * a;
            next += delta * b;
            self.formant = t * formant;
        } else {
            self.formant = advance(self.formant, formant);
        }
        self.shift = shift;
        self.next = next + wave(self.formant + shift);
        Some(crate::finite_sample(current))
    }
}

/// Dual synchronized formant carrier with the original reset-phase
/// shape law. Separate formant frequency controls; no spectral filter.
#[derive(Default)]
pub struct VosimOscillator {
    carrier: f32,
    first: f32,
    second: f32,
}

impl VosimOscillator {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn tick(&mut self, carrier: f32, first: f32, second: f32, shape: f32) -> Option<f32> {
        if !valid_frequency(carrier)
            || !valid_frequency(first)
            || !valid_frequency(second)
            || !(-1.0..=1.0).contains(&shape)
        {
            return None;
        }
        self.carrier += carrier;
        if self.carrier >= 1.0 {
            self.carrier -= 1.0;
            let t = (self.carrier / carrier).clamp(0.0, 1.0);
            self.first = t * first;
            self.second = t * second;
        } else {
            self.first = advance(self.first, first);
            self.second = advance(self.second, second);
        }
        let carrier = wave(self.carrier * 0.5 + 0.25) + 1.0;
        let reset_phase = 0.75 - 0.25 * shape;
        let reset_amplitude = wave(reset_phase);
        let first = wave(self.first + reset_phase) - reset_amplitude;
        let second = wave(self.second + reset_phase) - reset_amplitude;
        Some(carrier * (first + second) * 0.25 + reset_amplitude)
    }
}

#[cfg(test)]
mod tests {
    use super::{FormantOscillator, VosimOscillator};

    #[test]
    fn rejects_controls_and_reset_is_deterministic() {
        let mut a = FormantOscillator::default();
        let mut b = FormantOscillator::default();
        assert_eq!(a.tick(-0.1, 0.125, 0.0), None);
        for _ in 0..1024 {
            assert_eq!(a.tick(0.03, 0.13, -0.75), b.tick(0.03, 0.13, -0.75));
        }
        a.reset();
        assert_eq!(a.tick(0.0, 0.0, 0.0), Some(0.0));
        let mut v = VosimOscillator::default();
        assert!(v.tick(0.1, 0.1, 0.1, f32::NAN).is_none());
        let initial = v.tick(0.1, 0.1, 0.2, 0.0);
        for _ in 0..1000 {
            assert!(v.tick(0.1, 0.1, 0.2, 1.0).is_some());
        }
        v.reset();
        assert_eq!(v.tick(0.1, 0.1, 0.2, 0.0), initial);
    }
}
