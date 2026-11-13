//! Retro's audio hand-off: the emulator (UI thread) produces interleaved stereo samples, the audio
//! callback consumes them. Real-time rules (`rt_audit`): the callback never allocates and never takes
//! a blocking lock, so the hand-off is a fixed ring of atomics (single producer, single consumer), the
//! controls it reads are atomics, and the audio bus buffer is only `try_lock`ed.
//!
//! The processor also measures what the game sounds like and publishes it on the mod bus: a level
//! envelope and a trigger for each sound onset (a jump, a shot, a drum hit in a tune), so a game can
//! drive a patch.
use crate::audio::AudioProcessor;
use crate::modbus::ModBus;
use crate::util::AtomicF32;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// Interleaved samples the ring holds (about 1.4 s of stereo at 48 kHz). A power of two.
pub const RING_SAMPLES: usize = 1 << 17;

/// Single-producer single-consumer ring of f32 samples. Writes beyond capacity are dropped (the
/// emulator is then ahead of the speakers), reads from an empty ring give silence.
pub struct Ring {
    buf: Box<[AtomicU32]>,
    mask: usize,
    head: AtomicUsize,
    tail: AtomicUsize,
    /// Set by the producer: the consumer drops what was queued up to `flush_mark` at the start of its next block.
    flush: AtomicBool,
    flush_mark: AtomicUsize,
}

impl Ring {
    pub fn new() -> Self {
        Self { buf: (0..RING_SAMPLES).map(|_| AtomicU32::new(0)).collect(), mask: RING_SAMPLES - 1, head: AtomicUsize::new(0), tail: AtomicUsize::new(0), flush: AtomicBool::new(false), flush_mark: AtomicUsize::new(0) }
    }
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.head.load(Ordering::Acquire).wrapping_sub(self.tail.load(Ordering::Acquire))
    }
    #[cfg(test)]
    pub fn free(&self) -> usize {
        RING_SAMPLES - 1 - self.len().min(RING_SAMPLES - 1)
    }
    /// Producer side. False when full.
    pub fn push(&self, s: f32) -> bool {
        let head = self.head.load(Ordering::Relaxed);
        if head.wrapping_sub(self.tail.load(Ordering::Acquire)) >= RING_SAMPLES - 1 {
            return false;
        }
        self.buf[head & self.mask].store(s.to_bits(), Ordering::Relaxed);
        self.head.store(head.wrapping_add(1), Ordering::Release);
        true
    }
    /// Producer side: asks the consumer to forget what is queued (a new game, a state load).
    pub fn clear(&self) {
        self.flush_mark.store(self.head.load(Ordering::Acquire), Ordering::Release);
        self.flush.store(true, Ordering::Release);
    }
    /// Consumer side.
    pub fn pop(&self) -> Option<f32> {
        let tail = self.tail.load(Ordering::Relaxed);
        if tail == self.head.load(Ordering::Acquire) {
            return None;
        }
        let v = f32::from_bits(self.buf[tail & self.mask].load(Ordering::Relaxed));
        self.tail.store(tail.wrapping_add(1), Ordering::Release);
        Some(v)
    }
    fn take_flush(&self) {
        if self.flush.swap(false, Ordering::AcqRel) {
            // Only what was queued when the flush was asked for: sound pushed since then is for the new game.
            let mark = self.flush_mark.load(Ordering::Acquire);
            let tail = self.tail.load(Ordering::Relaxed);
            if (mark.wrapping_sub(tail) as isize) > 0 {
                self.tail.store(mark, Ordering::Release);
            }
        }
    }
}

/// What both threads touch besides the ring. All atomics.
pub struct Shared {
    pub ring: Ring,
    /// The device's rate, discovered by the audio thread (the only place it is known).
    pub sample_rate: AtomicF32,
    /// 0..1, the game's own volume (per game setting).
    pub volume: AtomicF32,
    /// Output muted (a speed other than 100%, where the pitch would be wrong).
    pub muted: AtomicBool,
    /// Louder of the last block, 0..1 (read by the UI for the meter).
    pub peak: AtomicF32,
}

impl Shared {
    pub fn new() -> Self {
        Self { ring: Ring::new(), sample_rate: AtomicF32::new(48_000.0), volume: AtomicF32::new(0.8), muted: AtomicBool::new(false), peak: AtomicF32::new(0.0) }
    }
}

/// The mod bus outputs the processor drives (indices from `ModBus::declare_source`).
#[derive(Clone, Copy)]
pub struct Outs {
    pub level: Option<usize>,
    pub hit: Option<usize>,
}

pub struct RetroAudioProcessor {
    pub shared: Arc<Shared>,
    pub bus_out: Arc<Mutex<Vec<f32>>>,
    pub mix_level: Arc<AtomicF32>,
    pub ext_mix_level: Arc<AtomicF32>,
    pub modbus: Arc<ModBus>,
    pub outs: Outs,
    env: f32,
    slow: f32,
    holdoff: u32,
    pulse: u32,
}

impl RetroAudioProcessor {
    pub fn new(shared: Arc<Shared>, bus_out: Arc<Mutex<Vec<f32>>>, mix_level: Arc<AtomicF32>, ext_mix_level: Arc<AtomicF32>, modbus: Arc<ModBus>, outs: Outs) -> Self {
        // The bus buffer's mutex is locked once here, never for the first time in a block.
        drop(bus_out.lock());
        Self { shared, bus_out, mix_level, ext_mix_level, modbus, outs, env: 0.0, slow: 0.0, holdoff: 0, pulse: 0 }
    }
}

impl AudioProcessor for RetroAudioProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        self.shared.sample_rate.set(sample_rate);
        self.shared.ring.take_flush();
        let channels = channels.max(1);
        let frames = buffer.len() / channels;
        let muted = self.shared.muted.load(Ordering::Relaxed);
        let volume = if muted { 0.0 } else { self.shared.volume.get().clamp(0.0, 1.0) };
        let mix_level = (self.mix_level.get() + self.ext_mix_level.get()).clamp(0.0, 2.0);
        let mut bus = self.bus_out.try_lock().ok();
        if let Some(b) = bus.as_mut() {
            b.clear();
        }
        let mut peak = 0.0f32;
        for frame in buffer.chunks_mut(channels) {
            // Always consume, so a muted game does not pile up in the ring.
            let l = self.shared.ring.pop().unwrap_or(0.0) * volume;
            let r = self.shared.ring.pop().unwrap_or(0.0) * volume;
            let mono = (l + r) * 0.5;
            if let Some(b) = bus.as_mut() {
                if b.len() < b.capacity() {
                    b.push(mono);
                }
            }
            peak = peak.max(l.abs()).max(r.abs());
            if channels >= 2 {
                frame[0] = l * mix_level;
                frame[1] = r * mix_level;
                for extra in frame.iter_mut().skip(2) {
                    *extra = mono * mix_level;
                }
            } else {
                frame[0] = mono * mix_level;
            }
        }
        // Level: a peak follower (fast attack, about 120 ms release), 0..1.
        let block_seconds = frames as f32 / sample_rate.max(1.0);
        let release = (-block_seconds / 0.12).exp();
        self.env = if peak > self.env { peak } else { self.env * release };
        // Onset: the fast envelope jumps well above a slow average of itself.
        let onset = peak > 0.04 && peak > self.slow * 1.8 + 0.02 && self.holdoff == 0;
        self.slow += (peak - self.slow) * (1.0 - (-block_seconds / 0.25).exp());
        if self.holdoff > 0 {
            self.holdoff -= 1;
        }
        if onset {
            self.holdoff = (0.08 / block_seconds.max(1e-4)) as u32;
            self.pulse = 2;
        }
        self.shared.peak.set(peak);
        if let Some(i) = self.outs.level {
            self.modbus.set_source(i, self.env.min(1.0));
        }
        if let Some(i) = self.outs.hit {
            self.modbus.set_source(i, if self.pulse > 0 { 1.0 } else { 0.0 });
            self.pulse = self.pulse.saturating_sub(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ring_keeps_order_drops_when_full_and_flushes() {
        let r = Ring::new();
        for i in 0..10 {
            assert!(r.push(i as f32));
        }
        assert_eq!(r.len(), 10);
        assert_eq!(r.pop(), Some(0.0));
        assert_eq!(r.pop(), Some(1.0));
        r.clear();
        r.push(5.0);
        r.take_flush();
        assert_eq!(r.pop(), Some(5.0), "a flush drops what was queued, not what came after");
        assert_eq!(r.pop(), None);
        let mut n = 0;
        while r.push(1.0) {
            n += 1;
        }
        assert_eq!(n, RING_SAMPLES - 1, "full ring refuses, never overwrites");
        assert_eq!(r.free(), 0);
    }

    #[test]
    fn the_ring_survives_a_producer_and_consumer_on_two_threads() {
        let r = Arc::new(Ring::new());
        let p = Arc::clone(&r);
        let producer = std::thread::spawn(move || {
            let mut next = 0u32;
            while next < 200_000 {
                if p.push(next as f32) {
                    next += 1;
                } else {
                    std::thread::yield_now();
                }
            }
        });
        let mut expect = 0u32;
        while expect < 200_000 {
            match r.pop() {
                Some(v) => {
                    assert_eq!(v, expect as f32, "samples arrive in order, none lost");
                    expect += 1;
                }
                None => std::thread::yield_now(),
            }
        }
        producer.join().unwrap();
    }
}
