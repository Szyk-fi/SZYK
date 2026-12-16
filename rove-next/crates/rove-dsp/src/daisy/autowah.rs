//! DaisySP, Electrosmith and Paul Batchelor (2020, MIT; parent notice).
//! Source/Effects/autowah.cpp at 2c72eaf9eac5fc0dca1919d65d606da907832618.
//! Source envelope/swept resonator recurrence with shared lookup math.

use crate::plaits::sine::sine;
use crate::stmlib::units::semitones_to_ratio;

fn exp_neg(x: f64) -> f64 {
    // x <= 0.0125 at supported rates; bounded control-plane Taylor polynomial.
    1.0 - x * (1.0 - x * (0.5 - x * (1.0 / 6.0 - x / 24.0)))
}

#[derive(Clone, Copy)]
pub struct WahControl {
    amount: f64,
    wet: f64,
    level: f64,
}

impl WahControl {
    pub fn new(amount: f32, wet: f32, level: f32) -> Option<Self> {
        if ![amount, wet, level].iter().all(|v| (0.0..=1.0).contains(v)) {
            return None;
        }
        Some(Self {
            amount: f64::from(amount),
            wet: f64::from(wet),
            level: f64::from(level),
        })
    }
}

/// Envelope-driven resonant autowah. The original additive dry law
/// (1 - wet) + (1 - amount) is retained; dry gain may exceed unity.
/// Controls are linear [0,1], input is clamped to normalized audio.
pub struct AutoWah {
    scale: f64,
    fast: f64,
    slow: f64,
    peak: f64,
    envelope: f64,
    a1: f64,
    a2: f64,
    gain: f64,
    y1: f64,
    y2: f64,
}

impl AutoWah {
    pub fn new(sample_rate: u32) -> Option<Self> {
        if !(8000..=192000).contains(&sample_rate) {
            return None;
        }
        let rate = f64::from(sample_rate);
        Some(Self {
            scale: 1413.72 / rate,
            fast: exp_neg(100.0 / rate),
            slow: exp_neg(10.0 / rate),
            peak: 0.0,
            envelope: 0.0,
            a1: 0.0,
            a2: 0.0,
            gain: 0.0,
            y1: 0.0,
            y2: 0.0,
        })
    }

    pub fn reset(&mut self) {
        self.peak = 0.0;
        self.envelope = 0.0;
        self.a1 = 0.0;
        self.a2 = 0.0;
        self.gain = 0.0;
        self.y1 = 0.0;
        self.y2 = 0.0;
    }

    pub fn tick(&mut self, input: f32, control: WahControl) -> f32 {
        let input = f64::from(crate::finite_sample(input).clamp(-1.0, 1.0));
        let magnitude = input.abs();
        self.peak = magnitude.max(self.peak * self.slow + (1.0 - self.slow) * magnitude);
        self.envelope = self.fast * self.envelope + (1.0 - self.fast) * self.peak;
        let env = self.envelope.clamp(0.0, 1.0) as f32;
        let sweep = f64::from(semitones_to_ratio(27.6 * env).unwrap_or(1.0));
        let ratio = f64::from(semitones_to_ratio(51.6 * env - 36.0).unwrap_or(0.125));
        let radius = (1.0 - self.scale * ratio).clamp(0.0, 0.999999);
        let phase = (self.scale * sweep / core::f64::consts::PI + 0.25) as f32;
        let cosine = f64::from(sine(phase).unwrap_or(0.0));
        self.a1 = 0.999 * self.a1 - 0.002 * radius * cosine;
        self.a2 = 0.999 * self.a2 + 0.001 * radius * radius;
        let power = f64::from(semitones_to_ratio(24.0 * env).unwrap_or(1.0));
        self.gain = 0.999 * self.gain + 0.0001 * power;
        let y = control.wet * control.level * self.gain * input
            - self.a1 * self.y1 - self.a2 * self.y2;
        // Bound time-varying filter state even during extreme sweeps.
        if !y.is_finite() || y.abs() > 32.0 {
            self.y1 = 0.0;
            self.y2 = 0.0;
            return ((2.0 - control.wet - control.amount) * input) as f32;
        }
        let out = control.amount * (y - self.y1)
            + (2.0 - control.wet - control.amount) * input;
        self.y2 = self.y1;
        self.y1 = y;
        crate::finite_sample(out.clamp(-4.0, 4.0) as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::{AutoWah, WahControl};

    #[test]
    fn bounds_reset_and_invalid_controls() -> Result<(), &'static str> {
        let control = WahControl::new(1.0, 1.0, 1.0).ok_or("control")?;
        assert!(WahControl::new(f32::NAN, 1.0, 1.0).is_none());
        for rate in [8000, 44100, 48000, 96000, 192000] {
            let mut wah = AutoWah::new(rate).ok_or("rate")?;
            assert_eq!(wah.tick(0.0, control), 0.0);
            for i in 0..(rate * 2) {
                let input = if i % 31 < 15 { 1.0 } else { -1.0 };
                let out = wah.tick(input, control);
                assert!(out.is_finite() && out.abs() <= 4.0);
            }
            wah.reset();
            assert_eq!(wah.tick(f32::NAN, control), 0.0);
        }
        Ok(())
    }
}
