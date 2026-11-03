//! A bounded single-producer / single-consumer ring: the only thing that
//! carries commands from the UI thread to the audio thread and events back.
//! Push and pop never lock and never allocate (the slots are made up front),
//! so the audio callback can use both ends.

use std::cell::UnsafeCell;
use std::mem::MaybeUninit;
use std::sync::atomic::{AtomicUsize, Ordering};

pub struct Spsc<T> {
    buf: Box<[UnsafeCell<MaybeUninit<T>>]>,
    /// Next slot to read (owned by the consumer).
    head: AtomicUsize,
    /// Next slot to write (owned by the producer).
    tail: AtomicUsize,
}

// One thread pushes and one pops; each index is only written by its owner and
// a slot is only touched by the side the indices say owns it.
unsafe impl<T: Send> Send for Spsc<T> {}
unsafe impl<T: Send> Sync for Spsc<T> {}

impl<T> Spsc<T> {
    pub fn new(capacity: usize) -> Self {
        let n = capacity.max(1) + 1; // one slot stays empty to tell full from empty
        Spsc { buf: (0..n).map(|_| UnsafeCell::new(MaybeUninit::uninit())).collect(), head: AtomicUsize::new(0), tail: AtomicUsize::new(0) }
    }

    /// Producer side. Gives the value back when the ring is full.
    pub fn push(&self, v: T) -> Result<(), T> {
        let tail = self.tail.load(Ordering::Relaxed);
        let next = (tail + 1) % self.buf.len();
        if next == self.head.load(Ordering::Acquire) {
            return Err(v);
        }
        // SAFETY: slot `tail` is not readable until `tail` moves past it below.
        unsafe { (*self.buf[tail].get()).write(v) };
        self.tail.store(next, Ordering::Release);
        Ok(())
    }

    /// Consumer side.
    pub fn pop(&self) -> Option<T> {
        let head = self.head.load(Ordering::Relaxed);
        if head == self.tail.load(Ordering::Acquire) {
            return None;
        }
        // SAFETY: the producer finished writing slot `head` before it published `tail`.
        let v = unsafe { (*self.buf[head].get()).assume_init_read() };
        self.head.store((head + 1) % self.buf.len(), Ordering::Release);
        Some(v)
    }

    pub fn is_empty(&self) -> bool {
        self.head.load(Ordering::Acquire) == self.tail.load(Ordering::Acquire)
    }
}

impl<T> Drop for Spsc<T> {
    fn drop(&mut self) {
        while self.pop().is_some() {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn it_keeps_order_reports_full_and_drops_what_is_left() {
        let q = Spsc::new(3);
        assert!(q.pop().is_none());
        for i in 0..3 {
            q.push(Arc::new(i)).unwrap();
        }
        let rejected = q.push(Arc::new(9)).unwrap_err();
        assert_eq!(*rejected, 9);
        assert_eq!(*q.pop().unwrap(), 0);
        q.push(Arc::new(3)).unwrap();
        let witness = Arc::new(7);
        q.push(Arc::clone(&witness)).unwrap_err();
        let held = Arc::new(5);
        let q2 = Spsc::new(2);
        q2.push(Arc::clone(&held)).unwrap();
        assert_eq!(Arc::strong_count(&held), 2);
        drop(q2);
        assert_eq!(Arc::strong_count(&held), 1, "values left in the ring are dropped with it");
        assert_eq!(*q.pop().unwrap(), 1);
        assert_eq!(*q.pop().unwrap(), 2);
        assert_eq!(*q.pop().unwrap(), 3);
        assert!(q.is_empty());
    }

    #[test]
    fn two_threads_lose_and_reorder_nothing() {
        let q = Arc::new(Spsc::new(64));
        let producer = {
            let q = Arc::clone(&q);
            std::thread::spawn(move || {
                let mut i = 0u32;
                while i < 200_000 {
                    if q.push(i).is_ok() {
                        i += 1;
                    }
                }
            })
        };
        let mut expect = 0u32;
        while expect < 200_000 {
            if let Some(v) = q.pop() {
                assert_eq!(v, expect);
                expect += 1;
            }
        }
        producer.join().unwrap();
    }
}
