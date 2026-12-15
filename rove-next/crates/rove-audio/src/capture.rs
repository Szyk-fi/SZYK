//! Prepared stereo capture ring with absolute sample identities.
use crate::sample::MAX_SAMPLE_FRAMES;
use rove_dsp::finite_sample;

pub struct Capture {
    frames: Vec<[f32; 2]>,
    head: u64,
    frozen: bool,
}

impl Capture {
    pub fn new(capacity: usize) -> Option<Self> {
        if !(4..=MAX_SAMPLE_FRAMES).contains(&capacity) {
            return None;
        }
        Some(Self {
            frames: vec![[0.0; 2]; capacity],
            head: 0,
            frozen: false,
        })
    }

    pub fn capacity(&self) -> usize {
        self.frames.len()
    }

    /// Absolute identity of the next recording frame.
    pub fn head(&self) -> u64 {
        self.head
    }

    pub fn oldest(&self) -> u64 {
        self.head.saturating_sub(self.capacity() as u64)
    }

    pub fn frozen(&self) -> bool {
        self.frozen
    }

    pub fn set_frozen(&mut self, frozen: bool) {
        self.frozen = frozen;
    }

    pub fn record(&mut self, frame: [f32; 2]) -> bool {
        if self.frozen || self.head == u64::MAX {
            return false;
        }
        let index = (self.head % self.capacity() as u64) as usize;
        self.frames[index] = frame.map(|x| finite_sample(x).clamp(-1.0, 1.0));
        self.head += 1;
        true
    }

    /// Reject unwritten and overwritten frames despite physical slot reuse.
    pub fn read(&self, sequence: u64) -> Option<[f32; 2]> {
        if sequence < self.oldest() || sequence >= self.head {
            return None;
        }
        self.frames
            .get((sequence % self.capacity() as u64) as usize)
            .copied()
    }

    pub fn interpolate(&self, sequence: u64, fraction: f32) -> Option<[f32; 2]> {
        if !(0.0..1.0).contains(&fraction) {
            return None;
        }
        let [a, b] = self.read(sequence)?;
        if fraction == 0.0 {
            return Some([a, b]);
        }
        let [c, d] = self.read(sequence.checked_add(1)?)?;
        Some([a + (c - a) * fraction, b + (d - b) * fraction])
    }

    /// Cubic reads use four valid samples, falling back to linear at
    /// either chronological boundary. Clamp overshoot to capture range.
    pub fn interpolate_cubic(&self, sequence: u64, fraction: f32) -> Option<[f32; 2]> {
        let linear = self.interpolate(sequence, fraction)?;
        if fraction == 0.0 {
            return Some(linear);
        }
        let guards = sequence
            .checked_sub(1)
            .and_then(|i| self.read(i))
            .zip(self.read(sequence))
            .zip(sequence.checked_add(1).and_then(|i| self.read(i)))
            .zip(sequence.checked_add(2).and_then(|i| self.read(i)));
        let Some((((a, b), c), d)) = guards else {
            return Some(linear);
        };
        let l = rove_dsp::stmlib::hermite([a[0], b[0], c[0], d[0]], fraction)?;
        let r = rove_dsp::stmlib::hermite([a[1], b[1], c[1], d[1]], fraction)?;
        Some([l.clamp(-1.0, 1.0), r.clamp(-1.0, 1.0)])
    }
}
