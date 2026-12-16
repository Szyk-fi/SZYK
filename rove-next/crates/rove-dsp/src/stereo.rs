//! Original ROVE stereo imaging and speaker crossfeed utilities.
//! All paths use normalized audio input; output may require gain staging.

use crate::{delay::DelayCursor, finite_sample, Ramp};

fn clean(input: f32) -> f64 {
    f64::from(finite_sample(input).clamp(-1.0, 1.0))
}

/// Mid-side matrix with unity round trip: M=(L+R)/2, S=(L-R)/2.
pub fn encode(left: f32, right: f32) -> [f32; 2] {
    let l = clean(left);
    let r = clean(right);
    [((l + r) * 0.5) as f32, ((l - r) * 0.5) as f32]
}

pub fn decode(mid: f32, side: f32) -> [f32; 2] {
    let m = f64::from(finite_sample(mid));
    let s = f64::from(finite_sample(side));
    [finite_sample((m + s) as f32), finite_sample((m - s) as f32)]
}

/// Smooth, mono-compatible width control. Width=0 is mono, 1 is
/// unchanged, 2 doubles side amplitude. No peak normalization.
pub struct Width {
    width: Ramp,
}

impl Default for Width {
    fn default() -> Self {
        Self {
            width: Ramp::new(1.0),
        }
    }
}

impl Width {
    pub fn set(&mut self, width: f32, samples: u32) -> bool {
        (0.0..=2.0).contains(&width) && self.width.set(width, samples)
    }

    pub fn tick(&mut self, left: f32, right: f32) -> [f32; 2] {
        let [mid, side] = encode(left, right);
        decode(mid, side * self.width.tick())
    }
}

/// Delay-based stereo decorrelator. Adds opposite-polarity delayed mid
/// to the two channels so the mono sum remains unchanged. This is not
/// binaural rendering, and decorrelation depends on source and delay.
#[derive(Default)]
pub struct Decorrelator {
    cursor: DelayCursor,
}

impl Decorrelator {
    pub fn reset(&mut self, storage: &mut [f32]) {
        self.cursor.reset(storage);
    }

    pub fn tick(
        &mut self,
        storage: &mut [f32],
        left: f32,
        right: f32,
        delay: f64,
        amount: f32,
    ) -> Option<[f32; 2]> {
        if !(0.0..=1.0).contains(&amount) {
            return None;
        }
        let [mid, side] = encode(left, right);
        let wet = self.cursor.tick(storage, mid, delay, 0.0)?;
        Some(decode(mid, side + amount * wet))
    }
}

/// Simple symmetric low-frequency headphone crossfeed. A one-pole
/// lowpass is applied to the opposite channel; dry and wet gains sum
/// to one. No HRTF, head tracking, or externalization claim.
#[derive(Default)]
pub struct Crossfeed {
    low: [f64; 2],
}

impl Crossfeed {
    pub fn reset(&mut self) {
        self.low = [0.0; 2];
    }

    /// Pole is the retained lowpass state, amount is cross-channel mix.
    pub fn tick(&mut self, left: f32, right: f32, pole: f32, amount: f32) -> Option<[f32; 2]> {
        if !(0.0..1.0).contains(&pole) || !(0.0..=0.5).contains(&amount) {
            return None;
        }
        let [l, r] = [clean(left), clean(right)];
        let pole = f64::from(pole);
        let [low_l, low_r] = &mut self.low;
        *low_l = pole * *low_l + (1.0 - pole) * l;
        *low_r = pole * *low_r + (1.0 - pole) * r;
        let mix = f64::from(amount);
        Some([
            finite_sample(((1.0 - mix) * l + mix * *low_r) as f32),
            finite_sample(((1.0 - mix) * r + mix * *low_l) as f32),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::{decode, encode, Crossfeed, Decorrelator, Width};

    #[test]
    fn width_preserves_mono_and_ramps() {
        let mut width = Width::default();
        assert_eq!(decode(0.25, 0.5), [0.75, -0.25]);
        assert_eq!(encode(0.75, -0.25), [0.25, 0.5]);
        assert_eq!(width.tick(0.75, -0.25), [0.75, -0.25]);
        assert!(width.set(0.0, 2));
        assert_eq!(width.tick(0.75, -0.25), [0.5, 0.0]);
        assert_eq!(width.tick(0.75, -0.25), [0.25, 0.25]);
        assert!(!width.set(f32::NAN, 1));
    }

    #[test]
    fn decorrelation_cancels_in_mono() -> Result<(), &'static str> {
        let mut effect = Decorrelator::default();
        let mut memory = [0.0; 16];
        for n in 0..64 {
            let input = if n == 0 { 0.5 } else { 0.0 };
            let [l, r] = effect
                .tick(&mut memory, input, input, 5.0, 1.0)
                .ok_or("tick")?;
            assert!((l + r - 2.0 * input).abs() < 1e-6);
            if n == 5 {
                assert_eq!([l, r], [0.5, -0.5]);
            }
        }
        Ok(())
    }

    #[test]
    fn crossfeed_is_symmetric_and_bounded() -> Result<(), &'static str> {
        let mut effect = Crossfeed::default();
        let mut mirror = Crossfeed::default();
        for n in 0..1024 {
            let l = if n % 17 == 0 { 1.0 } else { 0.0 };
            let r = if n % 19 == 0 { -1.0 } else { 0.0 };
            let [a, b] = effect.tick(l, r, 0.9, 0.3).ok_or("tick")?;
            let [c, d] = mirror.tick(r, l, 0.9, 0.3).ok_or("mirror")?;
            assert_eq!([a, b], [d, c]);
            assert!(a.abs() <= 1.0 && b.abs() <= 1.0);
        }
        Ok(())
    }
}
