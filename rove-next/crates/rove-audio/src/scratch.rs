//! Typed, allocation-free views into caller-owned engine scratch storage.
//!
//! The control plane owns the backing storage. Each render creates a fresh
//! lease; disjoint mutable slices can coexist but cannot outlive the lease's
//! original backing borrow. There is no hidden zeroing or runtime allocator.

pub struct Scratch<'a> {
    remaining: &'a mut [f32],
}

impl<'a> Scratch<'a> {
    pub fn new(storage: &'a mut [f32]) -> Self {
        Self { remaining: storage }
    }

    pub fn remaining(&self) -> usize {
        self.remaining.len()
    }

    /// Take a disjoint region. Failure preserves the available capacity.
    /// The caller must initialize values before using them as scratch.
    pub fn take(&mut self, frames: usize) -> Option<&'a mut [f32]> {
        if frames > self.remaining.len() {
            return None;
        }
        let storage = core::mem::take(&mut self.remaining);
        let (region, rest) = storage.split_at_mut(frames);
        self.remaining = rest;
        Some(region)
    }

    /// Reserve two equal-sized planes atomically, useful for main/aux output.
    pub fn pair(&mut self, frames: usize) -> Option<(&'a mut [f32], &'a mut [f32])> {
        let total = frames.checked_mul(2)?;
        let region = self.take(total)?;
        Some(region.split_at_mut(frames))
    }
}
