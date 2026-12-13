//! Last-stage sample-peak protection, not a true-peak or lookahead limiter.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProtectionStats {
    pub invalid_frames: u64,
    pub limited_frames: u64,
}

pub struct OutputGuard {
    ceiling: f32,
    stats: ProtectionStats,
}

impl OutputGuard {
    pub fn new(ceiling: f32) -> Option<Self> {
        if !(0.0..=1.0).contains(&ceiling) || ceiling == 0.0 || ceiling.is_subnormal() {
            return None;
        }
        Some(Self {
            ceiling,
            stats: ProtectionStats::default(),
        })
    }

    pub fn stats(&self) -> ProtectionStats {
        self.stats
    }

    pub fn reset_stats(&mut self) {
        self.stats = ProtectionStats::default();
    }

    /// Mute a nonfinite pair; apply a common gain when the sample peak exceeds
    /// the ceiling. This preserves stereo balance but may introduce distortion.
    pub fn tick(&mut self, left: f32, right: f32) -> (f32, f32) {
        if !left.is_finite() || !right.is_finite() {
            self.stats.invalid_frames = self.stats.invalid_frames.saturating_add(1);
            return (0.0, 0.0);
        }
        let peak = left.abs().max(right.abs());
        let (left, right) = if peak > self.ceiling {
            self.stats.limited_frames = self.stats.limited_frames.saturating_add(1);
            let scale = f64::from(self.ceiling) / f64::from(peak);
            (
                (f64::from(left) * scale) as f32,
                (f64::from(right) * scale) as f32,
            )
        } else {
            (left, right)
        };
        (
            crate::finite_sample(left),
            crate::finite_sample(right),
        )
    }
}
