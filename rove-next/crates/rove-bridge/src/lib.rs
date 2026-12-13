//! Bounded SPSC parameter updates using atomic words, without unsafe code.
//! Allocate the channel before starting audio; destroy its handles off-thread.
//! Events are consumed at block boundaries, not yet sample scheduled.
use std::sync::{
    atomic::{AtomicU64, AtomicUsize, Ordering},
    Arc,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParameterEvent {
    /// Runtime-assigned parameter slot, including the instance mapping.
    pub slot: u32,
    pub value: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PushError {
    Full,
    InvalidValue,
}

struct Queue {
    read: AtomicUsize,
    write: AtomicUsize,
    slots: Box<[AtomicU64]>,
    mask: usize,
}

/// Unique writer. No Clone implementation; only a mutable handle can publish.
pub struct Producer {
    queue: Arc<Queue>,
}

/// Unique reader. No Clone implementation; only a mutable handle can consume.
pub struct Consumer {
    queue: Arc<Queue>,
}

/// Create on the control thread. A power-of-two capacity preserves slot mapping
/// even when the sequence counters wrap.
pub fn channel(capacity: usize) -> Option<(Producer, Consumer)> {
    if !(2..=4096).contains(&capacity) || !capacity.is_power_of_two() {
        return None;
    }
    let queue = Arc::new(Queue {
        read: AtomicUsize::new(0),
        write: AtomicUsize::new(0),
        slots: (0..capacity).map(|_| AtomicU64::new(0)).collect(),
        mask: capacity - 1,
    });
    Some((
        Producer {
            queue: Arc::clone(&queue),
        },
        Consumer { queue },
    ))
}

impl Producer {
    /// Nonblocking publish. On overflow, the caller retains responsibility for
    /// retrying or coalescing the event. Previously accepted events are intact.
    pub fn try_push(&mut self, event: ParameterEvent) -> Result<(), PushError> {
        if !event.value.is_finite() {
            return Err(PushError::InvalidValue);
        }
        let q = &self.queue;
        let write = q.write.load(Ordering::Relaxed);
        let read = q.read.load(Ordering::Acquire);
        if write.wrapping_sub(read) >= q.slots.len() {
            return Err(PushError::Full);
        }
        let slot = q.slots.get(write & q.mask).ok_or(PushError::Full)?;
        let word = (u64::from(event.slot) << 32) | u64::from(event.value.to_bits());
        slot.store(word, Ordering::Relaxed);
        q.write.store(write.wrapping_add(1), Ordering::Release);
        Ok(())
    }
}

impl Consumer {
    /// Nonblocking read. Acquire observes the complete published atomic word.
    pub fn try_pop(&mut self) -> Option<ParameterEvent> {
        let q = &self.queue;
        let read = q.read.load(Ordering::Relaxed);
        if read == q.write.load(Ordering::Acquire) {
            return None;
        }
        let word = q.slots.get(read & q.mask)?.load(Ordering::Relaxed);
        q.read.store(read.wrapping_add(1), Ordering::Release);
        Some(ParameterEvent {
            slot: (word >> 32) as u32,
            value: f32::from_bits(word as u32),
        })
    }

    /// Bound callback work explicitly even when the producer keeps publishing.
    pub fn drain(&mut self, limit: usize, mut apply: impl FnMut(ParameterEvent)) -> usize {
        let mut count = 0;
        for _ in 0..limit.min(self.queue.slots.len()) {
            let Some(event) = self.try_pop() else { break };
            apply(event);
            count += 1;
        }
        count
    }
}
