//! Control-plane render-time diagnostics; no device scheduling claims.
pub const DEADLINE_NS: u64 = rove_core::device::AUDIO_DEADLINE_NS;
const BIN_NS: u64 = 100_000;
const BINS: usize = 101;

pub struct RenderTiming {
    bins: [u64; BINS],
    blocks: u64,
    misses: u64,
    max_ns: u64,
    total_ns: u128,
}

impl Default for RenderTiming {
    fn default() -> Self {
        Self {
            bins: [0; BINS],
            blocks: 0,
            misses: 0,
            max_ns: 0,
            total_ns: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimingSummary {
    pub blocks: u64,
    pub misses: u64,
    pub mean_ns: u64,
    pub p95_upper_ns: u64,
    pub p99_upper_ns: u64,
    pub max_ns: u64,
}

impl RenderTiming {
    pub fn record(&mut self, ns: u64) {
        let bin = (ns / BIN_NS).min((BINS - 1) as u64) as usize;
        self.bins[bin] = self.bins[bin].saturating_add(1);
        self.blocks = self.blocks.saturating_add(1);
        if ns > DEADLINE_NS {
            self.misses = self.misses.saturating_add(1);
        }
        self.max_ns = self.max_ns.max(ns);
        self.total_ns = self.total_ns.saturating_add(u128::from(ns));
    }

    fn percentile_upper(&self, percentage: u64) -> u64 {
        if self.blocks == 0 {
            return 0;
        }
        let rank = (u128::from(self.blocks) * u128::from(percentage)).div_ceil(100);
        let mut count = 0_u128;
        for (index, &bin) in self.bins.iter().enumerate() {
            count += u128::from(bin);
            if count >= rank {
                return if index == BINS - 1 {
                    self.max_ns
                } else {
                    ((index as u64 + 1) * BIN_NS).min(self.max_ns)
                };
            }
        }
        self.max_ns
    }

    pub fn summary(&self) -> TimingSummary {
        TimingSummary {
            blocks: self.blocks,
            misses: self.misses,
            mean_ns: self
                .total_ns
                .checked_div(u128::from(self.blocks))
                .unwrap_or(0)
                .min(u128::from(u64::MAX)) as u64,
            p95_upper_ns: self.percentile_upper(95),
            p99_upper_ns: self.percentile_upper(99),
            max_ns: self.max_ns,
        }
    }

    pub fn reply(&self) -> String {
        let s = self.summary();
        format!(
            "audio-timing {} {} {} {} {} {} {DEADLINE_NS}",
            s.blocks, s.misses, s.mean_ns, s.p95_upper_ns, s.p99_upper_ns, s.max_ns
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simulated_deadline_overruns_are_counted() {
        let mut timing = RenderTiming::default();
        assert_eq!(timing.summary().blocks, 0);
        timing.record(DEADLINE_NS - 1);
        timing.record(DEADLINE_NS);
        timing.record(DEADLINE_NS + 1);
        timing.record(20_000_000);
        let summary = timing.summary();
        assert_eq!(summary.blocks, 4);
        assert_eq!(summary.misses, 2);
        assert_eq!(summary.max_ns, 20_000_000);
        assert_eq!(summary.p99_upper_ns, summary.max_ns);
    }
}
