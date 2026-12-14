//! Sample-peak, mean-square and stereo cross-power accumulation.
/// Use control-side sqrt/log10 for RMS, dBFS and correlation. No LUFS claim.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reading {
    pub frames: u64,
    pub peak: [f32; 2],
    pub mean_square: [f64; 2],
    pub cross_power: f64,
    pub clipped_frames: u64,
    pub invalid_frames: u64,
}

#[derive(Default)]
pub struct Meter {
    frames: u64,
    peak: [f32; 2],
    sum: [f64; 2],
    cross: f64,
    clipped: u64,
    invalid: u64,
}

impl Meter {
    pub fn tick(&mut self, left: f32, right: f32) {
        if !left.is_finite() || !right.is_finite() {
            self.invalid = self.invalid.saturating_add(1);
        }
        let l = crate::finite_sample(left);
        let r = crate::finite_sample(right);
        self.frames = self.frames.saturating_add(1);
        let [peak_l, peak_r] = &mut self.peak;
        *peak_l = peak_l.max(l.abs());
        *peak_r = peak_r.max(r.abs());
        if l.abs() >= 1.0 || r.abs() >= 1.0 {
            self.clipped = self.clipped.saturating_add(1);
        }
        let [sum_l, sum_r] = &mut self.sum;
        *sum_l += f64::from(l) * f64::from(l);
        *sum_r += f64::from(r) * f64::from(r);
        self.cross += f64::from(l) * f64::from(r);
    }

    /// Snapshot and reset a measurement window without allocation.
    pub fn take(&mut self) -> Reading {
        let count = self.frames.max(1) as f64;
        let reading = Reading {
            frames: self.frames,
            peak: self.peak,
            mean_square: self.sum.map(|v| v / count),
            cross_power: self.cross / count,
            clipped_frames: self.clipped,
            invalid_frames: self.invalid,
        };
        *self = Self::default();
        reading
    }
}
