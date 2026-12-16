//! Original ROVE complementary three-band crossover and linked dynamics.
//! First-order lowpass differences: flat summed response at unity gains,
//! but overlapping bands and shallow slopes, not a Linkwitz-Riley crossover.

use crate::finite_sample;

#[derive(Clone, Copy, Debug)]
pub struct Band {
    threshold: f64,
    ratio: f64,
    attack: f64,
    release: f64,
    makeup: f64,
}

impl Band {
    /// Ratio applies to linear amplitude above the threshold.
    /// Attack/release are prepared per-sample update fractions.
    pub fn new(threshold: f32, ratio: f32, attack: f32, release: f32, makeup: f32) -> Option<Self> {
        if !(0.0001..=1.0).contains(&threshold)
            || !(1.0..=100.0).contains(&ratio)
            || !(0.000001..=1.0).contains(&attack)
            || !(0.000001..=1.0).contains(&release)
            || !(0.0..=4.0).contains(&makeup)
        {
            return None;
        }
        Some(Self {
            threshold: f64::from(threshold),
            ratio: f64::from(ratio),
            attack: f64::from(attack),
            release: f64::from(release),
            makeup: f64::from(makeup),
        })
    }

    pub const UNITY: Self = Self {
        threshold: 1.0,
        ratio: 1.0,
        attack: 1.0,
        release: 1.0,
        makeup: 1.0,
    };
}

pub struct Crossover {
    low: [f64; 2],
    upper: [f64; 2],
    low_coefficient: f64,
    upper_coefficient: f64,
}

impl Crossover {
    /// Prepared one-pole update fractions; low coefficient < upper.
    pub fn new(low: f32, upper: f32) -> Option<Self> {
        if !(0.000001..=1.0).contains(&low) || !(0.000001..=1.0).contains(&upper) || low >= upper {
            return None;
        }
        Some(Self {
            low: [0.0; 2],
            upper: [0.0; 2],
            low_coefficient: f64::from(low),
            upper_coefficient: f64::from(upper),
        })
    }

    pub fn reset(&mut self) {
        self.low = [0.0; 2];
        self.upper = [0.0; 2];
    }

    /// Low, mid, high stereo pairs. Their sum reconstructs sanitized input.
    pub fn tick(&mut self, input: [f32; 2]) -> [[f64; 2]; 3] {
        let input = input.map(|v| f64::from(finite_sample(v).clamp(-1.0, 1.0)));
        for ((lo, hi), sample) in self.low.iter_mut().zip(&mut self.upper).zip(input) {
            *lo += self.low_coefficient * (sample - *lo);
            *hi += self.upper_coefficient * (sample - *hi);
        }
        let [l, r] = self.low;
        let [ul, ur] = self.upper;
        let [x, y] = input;
        [[l, r], [ul - l, ur - r], [x - ul, y - ur]]
    }
}

pub struct Multiband {
    crossover: Crossover,
    settings: [Band; 3],
    gains: [f64; 3],
}

impl Multiband {
    pub fn new(crossover: Crossover, settings: [Band; 3]) -> Self {
        Self {
            crossover,
            settings,
            gains: [1.0; 3],
        }
    }

    pub fn reset(&mut self) {
        self.crossover.reset();
        self.gains = [1.0; 3];
    }

    pub fn gains(&self) -> [f64; 3] {
        self.gains
    }

    pub fn set_bands(&mut self, settings: [Band; 3]) {
        self.settings = settings;
    }

    /// Per-band stereo-linked peak detection and gain smoothing.
    /// Output is not clipped; makeup gain requires downstream headroom.
    pub fn tick(&mut self, input: [f32; 2]) -> [f32; 2] {
        let bands = self.crossover.tick(input);
        let mut left = 0.0;
        let mut right = 0.0;
        for (([l, r], setting), gain) in bands.into_iter().zip(&self.settings).zip(&mut self.gains)
        {
            let peak = l.abs().max(r.abs());
            let target = if peak > setting.threshold {
                (setting.threshold + (peak - setting.threshold) / setting.ratio) / peak
            } else {
                1.0
            };
            let coefficient = if target < *gain {
                setting.attack
            } else {
                setting.release
            };
            *gain += coefficient * (target - *gain);
            left += l * *gain * setting.makeup;
            right += r * *gain * setting.makeup;
        }
        [finite_sample(left as f32), finite_sample(right as f32)]
    }
}

#[cfg(test)]
mod tests {
    use super::{Band, Crossover, Multiband};

    #[test]
    fn complementary_bands_reconstruct_input() -> Result<(), &'static str> {
        let mut effect = Multiband::new(
            Crossover::new(0.01, 0.3).ok_or("crossover")?,
            [Band::UNITY; 3],
        );
        for n in 0..8192 {
            let input = [(n % 23) as f32 / 23.0 - 0.5, (n % 31) as f32 / 31.0 - 0.5];
            let out = effect.tick(input);
            for (a, b) in out.into_iter().zip(input) {
                assert!((a - b).abs() < 1e-6);
            }
        }
        assert!(Crossover::new(0.3, 0.01).is_none());
        Ok(())
    }

    #[test]
    fn dc_low_band_compression_preserves_stereo_ratio() -> Result<(), &'static str> {
        let low = Band::new(0.25, 4.0, 1.0, 1.0, 1.0).ok_or("band")?;
        let mut effect = Multiband::new(
            Crossover::new(0.05, 0.5).ok_or("crossover")?,
            [low, Band::UNITY, Band::UNITY],
        );
        for _ in 0..2048 {
            effect.tick([1.0, -0.5]);
        }
        let [l, r] = effect.tick([1.0, -0.5]);
        assert!((l - 0.4375).abs() < 1e-6);
        assert!((r + 0.21875).abs() < 1e-6);
        effect.reset();
        assert_eq!(effect.gains(), [1.0; 3]);
        assert!(Band::new(0.0, 4.0, 1.0, 1.0, 1.0).is_none());
        Ok(())
    }
}
