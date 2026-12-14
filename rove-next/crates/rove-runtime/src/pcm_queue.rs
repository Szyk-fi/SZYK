//! Single-owner PCM queue for adapter tests and headless probes.
//! Not a cross-thread channel. No allocation or locks after construction.
use rove_sdk::TARGET;

pub const CAPACITY_FRAMES: usize = TARGET.max_frames * 8;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct QueueStats {
    pub pushed: u64,
    pub delivered: u64,
    pub silent: u64,
    pub underruns: u64,
    pub overruns: u64,
    pub high_water: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidBuffer,
    Full,
}

pub struct PcmQueue {
    frames: [[f32; 2]; CAPACITY_FRAMES],
    read: usize,
    len: usize,
    stats: QueueStats,
}

impl Default for PcmQueue {
    fn default() -> Self {
        Self {
            frames: [[0.0; 2]; CAPACITY_FRAMES],
            read: 0,
            len: 0,
            stats: QueueStats::default(),
        }
    }
}

impl PcmQueue {
    pub fn queued(&self) -> usize {
        self.len
    }

    pub fn stats(&self) -> QueueStats {
        self.stats
    }

    /// Reject the whole incoming block on overflow; never overwrite queued audio.
    pub fn push(&mut self, left: &[f32], right: &[f32]) -> Result<(), Error> {
        if left.len() != right.len()
            || left
                .iter()
                .chain(right)
                .any(|v| !v.is_finite() || v.abs() > 1.0)
        {
            return Err(Error::InvalidBuffer);
        }
        if left.len() > CAPACITY_FRAMES - self.len {
            self.stats.overruns = self.stats.overruns.saturating_add(1);
            return Err(Error::Full);
        }
        for (&l, &r) in left.iter().zip(right) {
            let index = (self.read + self.len) % CAPACITY_FRAMES;
            self.frames[index] = [l, r];
            self.len += 1;
        }
        self.stats.pushed = self.stats.pushed.saturating_add(left.len() as u64);
        self.stats.high_water = self.stats.high_water.max(self.len);
        Ok(())
    }

    /// Consume any equal-length stereo buffer; missing frames are silent.
    pub fn pull(&mut self, left: &mut [f32], right: &mut [f32]) -> Result<(), Error> {
        if left.len() != right.len() {
            return Err(Error::InvalidBuffer);
        }
        let available = self.len.min(left.len());
        left.fill(0.0);
        right.fill(0.0);
        for (l, r) in left.iter_mut().zip(right.iter_mut()).take(available) {
            [*l, *r] = self.frames[self.read];
            self.read = (self.read + 1) % CAPACITY_FRAMES;
            self.len -= 1;
        }
        self.stats.delivered = self.stats.delivered.saturating_add(available as u64);
        let missing = left.len() - available;
        if missing != 0 {
            self.stats.underruns = self.stats.underruns.saturating_add(1);
            self.stats.silent = self.stats.silent.saturating_add(missing as u64);
        }
        Ok(())
    }
}
