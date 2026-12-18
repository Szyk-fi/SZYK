//! A device stand-in that consumes the ring at the real 48 kHz pace. Used
//! where there is no DAC (CI, the cloud, a board before its codec works) so
//! the worker, ring and timing counters still run exactly as with hardware.
use crate::{worker::DeviceCounters, BLOCK, SAMPLE_RATE};
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

pub struct NullOutput {
    stop: Arc<AtomicBool>,
    /// Highest absolute sample seen, as f32 bits, so callers can check sound.
    pub peak: Arc<AtomicU32>,
    thread: Option<thread::JoinHandle<()>>,
}

impl NullOutput {
    pub fn start(mut ring: rtrb::Consumer<f32>, counters: Arc<DeviceCounters>) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let peak = Arc::new(AtomicU32::new(0));
        let (flag, level) = (Arc::clone(&stop), Arc::clone(&peak));
        let period = Duration::from_nanos(BLOCK as u64 * 1_000_000_000 / u64::from(SAMPLE_RATE));
        let thread = thread::spawn(move || {
            counters.running.store(true, Ordering::Relaxed);
            let mut next = Instant::now();
            while !flag.load(Ordering::Relaxed) {
                let mut loudest = f32::from_bits(level.load(Ordering::Relaxed));
                if ring.slots() >= BLOCK * 2 {
                    if let Ok(chunk) = ring.read_chunk(BLOCK * 2) {
                        for s in chunk.into_iter() {
                            loudest = loudest.max(s.abs());
                        }
                    }
                    level.store(loudest.to_bits(), Ordering::Relaxed);
                } else {
                    counters.underruns.fetch_add(1, Ordering::Relaxed);
                }
                next += period;
                thread::sleep(next.saturating_duration_since(Instant::now()));
            }
            counters.running.store(false, Ordering::Relaxed);
        });
        Self {
            stop,
            peak,
            thread: Some(thread),
        }
    }

    pub fn peak(&self) -> f32 {
        f32::from_bits(self.peak.load(Ordering::Relaxed))
    }

    pub fn reset_peak(&self) {
        self.peak.store(0, Ordering::Relaxed);
    }
}

impl Drop for NullOutput {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
