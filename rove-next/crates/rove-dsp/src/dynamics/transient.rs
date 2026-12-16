//! Original ROVE stereo-linked transient shaper.
//! Two rectified envelope followers with separately adjustable attack/body gain.

use crate::finite_sample;

#[derive(Clone, Copy, Debug)]
pub struct Control {
    fast: f64,
    slow: f64,
    attack: f64,
    sustain: f64,
}

impl Control {
    /// Follower coefficients are per-sample update fractions, fast > slow.
    /// Attack and sustain are signed adjustments to linear gain, in [-1,1].
    pub fn new(fast: f32, slow: f32, attack: f32, sustain: f32) -> Option<Self> {
        if !(0.000001..=1.0).contains(&slow)
            || !(0.000001..=1.0).contains(&fast)
            || fast <= slow
            || !(-1.0..=1.0).contains(&attack)
            || !(-1.0..=1.0).contains(&sustain)
        {
            return None;
        }
        Some(Self {
            fast: f64::from(fast),
            slow: f64::from(slow),
            attack: f64::from(attack),
            sustain: f64::from(sustain),
        })
    }
}

/// The faster envelope exceeding the slower one indicates an onset.
/// The complementary slow/fast fraction estimates sustained body.
/// Shared gain preserves the instantaneous stereo balance.
/// This is a relative-envelope effect, not a compressor or limiter.
#[derive(Default)]
pub struct TransientShaper {
    fast: f64,
    slow: f64,
    gain: f64,
}

impl TransientShaper {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn gain(&self) -> f64 {
        self.gain
    }

    pub fn tick(&mut self, left: f32, right: f32, control: Control) -> [f32; 2] {
        let l = finite_sample(left).clamp(-1.0, 1.0);
        let r = finite_sample(right).clamp(-1.0, 1.0);
        let level = f64::from(l.abs().max(r.abs()));
        self.fast += control.fast * (level - self.fast);
        self.slow += control.slow * (level - self.slow);
        let onset = if self.fast > 1e-12 {
            ((self.fast - self.slow) / self.fast).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let body = if self.slow > 1e-12 || self.fast > 1e-12 {
            1.0 - onset
        } else {
            0.0
        };
        self.gain = (1.0 + control.attack * onset + control.sustain * body).clamp(0.0, 2.0);
        [
            finite_sample((f64::from(l) * self.gain) as f32),
            finite_sample((f64::from(r) * self.gain) as f32),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::{Control, TransientShaper};

    #[test]
    fn neutral_and_invalid_controls() -> Result<(), &'static str> {
        let control = Control::new(0.5, 0.01, 0.0, 0.0).ok_or("control")?;
        let mut shaper = TransientShaper::default();
        for n in 0..1024 {
            let input = (n % 17) as f32 / 17.0 - 0.5;
            assert_eq!(
                shaper.tick(input, input * 0.5, control),
                [input, input * 0.5]
            );
        }
        assert!(Control::new(0.01, 0.5, 0.0, 0.0).is_none());
        assert!(Control::new(0.5, 0.01, f32::NAN, 0.0).is_none());
        Ok(())
    }

    #[test]
    fn attack_and_sustain_are_separate_and_stereo_linked() -> Result<(), &'static str> {
        let control = Control::new(1.0, 0.01, 1.0, -0.5).ok_or("control")?;
        let mut shaper = TransientShaper::default();
        let [l, r] = shaper.tick(0.5, -0.25, control);
        assert!(l > 0.9 && (l + 2.0 * r).abs() < 1e-6);
        for _ in 0..4096 {
            shaper.tick(0.5, -0.25, control);
        }
        let [l, r] = shaper.tick(0.5, -0.25, control);
        assert!((l - 0.25).abs() < 1e-6);
        assert!((r + 0.125).abs() < 1e-6);
        shaper.reset();
        assert_eq!(shaper.tick(f32::NAN, f32::INFINITY, control), [0.0; 2]);
        Ok(())
    }
}
