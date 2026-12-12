//! Shared mixer. Registry apps contribute dormant processor proxies at startup.
//! Their engines are built on first use, and inactive proxies are skipped before
//! per-app buffer clearing or DSP. Transport and explicit patch routes retain
//! background processing; unneeded apps suspend after their release interval.

use crate::util::AtomicF32;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

/// Receives a copy of the final mix, on the audio thread, after the master
/// gain and limiter (remote play streams it to a phone). Implementations
/// must not block, allocate or lock -- see `remote::Hub`'s lock-free ring.
pub trait OutputTap: Send + Sync {
    fn tap(&self, mixed: &[f32], channels: usize, sample_rate: f32);
}

/// The screen recorder's copy of the final mix: a fixed ring the audio thread writes (no lock, no allocation) and
/// the recorder drains from the UI thread. One writer, one reader. Off unless `on` is set, so it costs one load.
pub struct RecTap {
    ring: Vec<std::sync::atomic::AtomicU32>,
    write: std::sync::atomic::AtomicUsize,
    pub on: std::sync::atomic::AtomicBool,
    rate: std::sync::atomic::AtomicU32,
    channels: std::sync::atomic::AtomicUsize,
}

impl RecTap {
    /// About five seconds of stereo at 48 kHz.
    const SIZE: usize = 1 << 19;
    pub fn new() -> Self {
        Self {
            ring: (0..Self::SIZE).map(|_| std::sync::atomic::AtomicU32::new(0)).collect(),
            write: std::sync::atomic::AtomicUsize::new(0),
            on: std::sync::atomic::AtomicBool::new(false),
            rate: std::sync::atomic::AtomicU32::new(48_000),
            channels: std::sync::atomic::AtomicUsize::new(2),
        }
    }
    /// Where the writer is now: a reader starts from here.
    pub fn position(&self) -> usize {
        self.write.load(std::sync::atomic::Ordering::Acquire)
    }
    /// (sample rate, channels) of the last block.
    pub fn format(&self) -> (u32, usize) {
        (self.rate.load(std::sync::atomic::Ordering::Relaxed), self.channels.load(std::sync::atomic::Ordering::Relaxed).max(1))
    }
    /// Every sample written since `from` (interleaved), and the new position. If the reader fell more than the ring
    /// behind, the oldest samples are gone and it gets the newest ring-full.
    pub fn drain(&self, from: usize, out: &mut Vec<f32>) -> usize {
        let to = self.position();
        let start = if to.wrapping_sub(from) > Self::SIZE { to.wrapping_sub(Self::SIZE) } else { from };
        let mut i = start;
        while i != to {
            out.push(f32::from_bits(self.ring[i & (Self::SIZE - 1)].load(std::sync::atomic::Ordering::Relaxed)));
            i = i.wrapping_add(1);
        }
        to
    }
}

impl Default for RecTap {
    fn default() -> Self {
        Self::new()
    }
}

impl OutputTap for RecTap {
    fn tap(&self, mixed: &[f32], channels: usize, sample_rate: f32) {
        use std::sync::atomic::Ordering::{Relaxed, Release};
        if !self.on.load(Relaxed) {
            return;
        }
        self.rate.store(sample_rate as u32, Relaxed);
        self.channels.store(channels, Relaxed);
        let mut w = self.write.load(Relaxed);
        for s in mixed {
            self.ring[w & (Self::SIZE - 1)].store(s.to_bits(), Relaxed);
            w = w.wrapping_add(1);
        }
        self.write.store(w, Release);
    }
}

pub trait AudioProcessor: Send {
    /// Cheap activity check before allocating or clearing a per-app audio block.
    fn is_active(&self) -> bool { true }
    /// `buffer` is interleaved by `channels`. Called once per output block.
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32);
}

/// A gain above this is very likely a stuck/misbehaving control, not a
/// deliberate boost -- clamped here as a last-resort safety ceiling
/// regardless of what the Mixer app's own (narrower) knob range allows.
const MAX_MASTER_VOLUME: f32 = 2.0;

/// A processor's failure count resets on any block it survives --
/// this is "N in a row," not "N ever" -- but once it hits this many
/// *consecutive* panics, it's disabled for the rest of the session
/// rather than left to keep panicking (and unwinding -- not free)
/// every single block forever.
const MAX_CONSECUTIVE_PANICS: u32 = 8;

struct ProcessorSlot {
    /// Set for the processor of a runtime copy of an app, so it can be taken out again (`remove`).
    tag: Option<String>,
    processor: Box<dyn AudioProcessor>,
    consecutive_panics: u32,
    disabled: bool,
}

/// Sums every registered processor's output into the callback's buffer,
/// then applies one final master gain stage -- see apps/mixer.rs, the
/// only thing that ever writes to `master_volume`.
/// Each processor renders into its own reused scratch buffer (never a
/// fresh allocation in the callback) and gets added in.
pub struct MixBus {
    processors: Mutex<Vec<ProcessorSlot>>,
    scratch: Mutex<Vec<f32>>,
    master_volume: Arc<AtomicF32>,
    /// Real measured engine load: this block's actual wall-clock
    /// `process()` time divided by that block's real-time budget
    /// (frames / sample_rate), as a fraction (1.0 = exactly real-time,
    /// >1.0 = the engine is behind). This is a genuine measurement of
    /// > this simulator's own host CPU cost, not a cycle-accurate model
    /// > of the real STM32H7 -- every app's processor runs on every
    /// > block here (see module doc comment), which the real hardware
    /// > never does (only the one active screen's DSP runs there), so
    /// > this number is deliberately a "how loaded is the simulation
    /// > engine" reading rather than a stand-in for real firmware load.
    load_frac: AtomicF32,
    /// Set at most once, at startup; reading it on the audio thread is one
    /// atomic load.
    tap: OnceLock<Arc<dyn OutputTap>>,
    rec_tap: OnceLock<Arc<RecTap>>,
    /// Device outputs beyond the main pair (see `out_pairs.rs`).
    pairs: Arc<crate::out_pairs::OutPairs>,
}

#[allow(dead_code)] // not used by the main binary
impl MixBus {
    pub fn new(master_volume: Arc<AtomicF32>) -> Self {
        Self { processors: Mutex::new(Vec::new()), scratch: Mutex::new(Vec::new()), master_volume, load_frac: AtomicF32::new(0.0), tap: OnceLock::new(), rec_tap: OnceLock::new(), pairs: crate::out_pairs::OutPairs::shared() }
    }

    /// This bus plays `pairs` instead of the device's shared ones (tests).
    pub fn with_pairs(mut self, pairs: Arc<crate::out_pairs::OutPairs>) -> Self {
        self.pairs = pairs;
        self
    }

    /// Installs the (single) final-mix listener. Ignored if one is already set.
    pub fn set_tap(&self, tap: Arc<dyn OutputTap>) {
        let _ = self.tap.set(tap);
    }

    /// Installs the simulator's screen recorder as a second final-mix listener, beside `set_tap`'s. Ignored if set.
    pub fn set_rec_tap(&self, tap: Arc<RecTap>) {
        let _ = self.rec_tap.set(tap);
    }

    /// This block's real measured load, as a fraction of real-time
    /// (1.0 = exactly real-time). See `load_frac`'s own doc comment.
    pub fn load(&self) -> f32 {
        self.load_frac.get()
    }

    /// Registers an audio slot. Lazy slots expose their current activity and
    /// retain state while suspended; registration itself does not start DSP.
    pub fn add(&self, processor: Box<dyn AudioProcessor>) {
        self.processors.lock().unwrap().push(ProcessorSlot { tag: None, processor, consecutive_panics: 0, disabled: false });
    }

    /// `add`, but first in the mix: a source that must have rendered before any app reads it in the same callback
    /// (the mic / line input), so the bus adds no block of delay to it.
    pub fn add_front(&self, processor: Box<dyn AudioProcessor>) {
        self.processors.lock().unwrap().insert(0, ProcessorSlot { tag: None, processor, consecutive_panics: 0, disabled: false });
    }

    /// `add`, for a processor that will be taken out again (a copy of an app, see `instances.rs`).
    pub fn add_tagged(&self, tag: &str, processor: Box<dyn AudioProcessor>) {
        self.processors.lock().unwrap().push(ProcessorSlot { tag: Some(tag.to_string()), processor, consecutive_panics: 0, disabled: false });
    }

    /// Takes out the processor added with `tag`. The audio callback holds the list while it renders, so
    /// when this returns the callback is not inside the processor; it is dropped here, on the caller's
    /// (UI) thread, never on the audio thread. Returns whether there was one.
    pub fn remove(&self, tag: &str) -> bool {
        let slot = {
            let mut processors = self.processors.lock().unwrap();
            processors.iter().position(|s| s.tag.as_deref() == Some(tag)).map(|i| processors.remove(i))
        };
        slot.is_some()
    }

    /// How many processors are in the mix (leak tests).
    pub fn len(&self) -> usize {
        self.processors.lock().unwrap().len()
    }

    pub fn process(&self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        let start = Instant::now();
        for out in buffer.iter_mut() {
            *out = 0.0;
        }
        let mut scratch = self.scratch.lock().unwrap();
        scratch.clear();
        scratch.resize(buffer.len(), 0.0);

        let mut processors = self.processors.lock().unwrap();
        for slot in processors.iter_mut() {
            if slot.disabled || !slot.processor.is_active() {
                continue;
            }
            for s in scratch.iter_mut() {
                *s = 0.0;
            }

            // Isolate a panic to *this one app* -- with N apps all
            // sharing this one audio callback (and someday possibly
            // far more), a bug in any single one of them must never
            // be able to take down the whole callback and silence
            // every other app along with it. `AssertUnwindSafe` is
            // the standard way to tell `catch_unwind` "yes, I know
            // `scratch` could be left half-written if this unwinds --
            // that's fine, it gets zeroed right below either way, so
            // there's no broken invariant for the *next* app (or the
            // next block) to inherit."
            let processor = &mut slot.processor;
            let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                processor.process(&mut scratch, channels, sample_rate);
            }))
            .is_err();
            if panicked {
                slot.consecutive_panics += 1;
                eprintln!("audio: a processor panicked ({}/{MAX_CONSECUTIVE_PANICS} consecutive); treating it as silent for this block", slot.consecutive_panics);
                for s in scratch.iter_mut() {
                    *s = 0.0;
                }
                if slot.consecutive_panics >= MAX_CONSECUTIVE_PANICS {
                    slot.disabled = true;
                    eprintln!("audio: a processor panicked {MAX_CONSECUTIVE_PANICS} blocks in a row -- disabled for the rest of this session");
                    continue;
                }
            } else {
                slot.consecutive_panics = 0;
            }

            // Sanitize *this app's own output* before it ever joins
            // the sum -- a single NaN (from, say, an unguarded 0/0 in
            // one app's DSP) would otherwise poison every sample it
            // touches forever after (NaN + anything = NaN), silently
            // wrecking every *other* app sharing the bus along with
            // it. `tanh` alone doesn't cover this: `tanh(NaN)` is
            // still NaN, only infinities are naturally tamed by it.
            for s in scratch.iter_mut() {
                if !s.is_finite() {
                    *s = 0.0;
                }
            }
            // Soft-clip *each app's own output* before it ever joins
            // the sum, not just the final mix below. An app's
            // internal headroom normalization (dividing by its own
            // active voice/track count) only bounds *that*, not a
            // single voice legitimately running hot -- a resonant
            // filter or a feedback loop pushed toward its ceiling can
            // still send this a signal several times unity on its
            // own, which the final limiter alone would then have to
            // squash so hard it's audibly fuzzed even when nothing
            // else is playing. Catching it per-app, at the source,
            // means one loud app can't ever force every *other* app
            // sharing the bus into that same squashed territory.
            for s in scratch.iter_mut() {
                *s = s.tanh();
            }
            for (out, s) in buffer.iter_mut().zip(scratch.iter()) {
                *out += *s;
            }
        }

        let requested_volume = self.master_volume.get();
        let volume = if requested_volume.is_finite() {requested_volume.clamp(0.0, MAX_MASTER_VOLUME)} else {0.0};
        for out in buffer.iter_mut() {
            *out *= volume;
        }

        // A soft limiter on the very final output -- summing now
        // routinely spans a dozen-plus apps (each headroom-normalized
        // *within itself*, but nothing upstream ever accounts for
        // several of them being loud at once), so without this the
        // device buffer can exceed +/-1 by a wide margin and the
        // audio backend just hard-clips it into harsh digital
        // distortion. `tanh` is close to transparent (≈identity) for
        // normal listening levels and only starts rounding off peaks
        // as they approach and pass +/-1, rather than slicing them
        // off abruptly -- the standard "soft clip" a hardware mixer's
        // master bus would apply too.
        for out in buffer.iter_mut() {
            *out = out.tanh();
        }

        // MILK receives the post-limiter master signal without affecting audio delivery.
        crate::apps::milk::tap(buffer, channels, sample_rate);
        crate::apps::liquid_light::tap(buffer, channels, sample_rate);

        if let Some(tap) = self.tap.get() {
            tap.tap(buffer, channels, sample_rate);
        }
        if let Some(tap) = self.rec_tap.get() {
            tap.tap(buffer, channels, sample_rate);
        }

        // Extra pairs last, so the taps above saw the main mix only and the pairs keep their own levels.
        self.pairs.render_into(buffer, channels.max(1));

        let frames = (buffer.len() / channels.max(1)) as f32;
        // Every processor has now rendered this block from the same
        // transport snapshot; move the shared clock on (see clock.rs).
        crate::clock::Clock::shared().end_block(frames as usize, sample_rate);
        let budget_secs = (frames / sample_rate.max(1.0)).max(1e-9);
        self.load_frac.set(start.elapsed().as_secs_f32() / budget_secs);
    }
}

pub type ActiveProcessor = Arc<MixBus>;

pub fn new_engine(master_volume: Arc<AtomicF32>) -> ActiveProcessor {
    Arc::new(MixBus::new(master_volume))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_host_pair_reaches_outputs_three_and_four_while_apps_keep_the_main_pair() {
        let pairs = Arc::new(crate::out_pairs::OutPairs::new());
        let bus = MixBus::new(Arc::new(AtomicF32::new(1.0))).with_pairs(Arc::clone(&pairs));
        bus.add(Box::new(ConstProcessor(0.5)));
        let main = 0.5f32.tanh().tanh();
        let mut four = vec![0.0f32; 4 * 8];
        bus.process(&mut four, 4, 48_000.0);
        assert!(four.chunks(4).all(|f| (f[2] - main).abs() < 1e-5), "before a host writes, every channel carries the mix as before");
        pairs.write(0, &[0.25; 8]);
        bus.process(&mut four, 4, 48_000.0);
        for f in four.chunks(4) {
            assert!((f[0] - main).abs() < 1e-5 && f[0] == f[1], "apps keep outputs 1-2");
            assert!((f[2] - 0.25f32.tanh()).abs() < 1e-5 && f[2] == f[3], "outputs 3-4 are the host's block alone");
        }
        let mut two = vec![0.0f32; 2 * 8];
        pairs.write(0, &[0.25; 8]);
        bus.process(&mut two, 2, 48_000.0);
        assert!(two.iter().all(|v| (*v - main).abs() < 1e-5), "a stereo device is unchanged");
    }

    /// A processor that always writes a fixed constant sample.
    struct ConstProcessor(f32);
    impl AudioProcessor for ConstProcessor {
        fn process(&mut self, buffer: &mut [f32], _channels: usize, _sample_rate: f32) {
            for s in buffer.iter_mut() {
                *s = self.0;
            }
        }
    }

    /// A processor standing in for a real bug: an unguarded division
    /// producing NaN.
    struct NanProcessor;
    impl AudioProcessor for NanProcessor {
        fn process(&mut self, buffer: &mut [f32], _channels: usize, _sample_rate: f32) {
            for s in buffer.iter_mut() {
                *s = 0.0 / 0.0;
            }
        }
    }

    /// A processor that always panics -- standing in for any other
    /// kind of real bug (an out-of-bounds index, an unwrap on a None,
    /// etc.).
    struct PanicProcessor;
    impl AudioProcessor for PanicProcessor {
        fn process(&mut self, _buffer: &mut [f32], _channels: usize, _sample_rate: f32) {
            panic!("simulated bug in this processor");
        }
    }

    /// At ordinary listening levels, the limiter should be close to
    /// transparent -- a single, modest processor's output shouldn't
    /// be audibly squashed.
    #[test]
    fn stays_near_transparent_at_normal_levels() {
        let bus = MixBus::new(Arc::new(AtomicF32::new(1.0)));
        bus.add(Box::new(ConstProcessor(0.3)));
        let mut buffer = vec![0.0f32; 16];
        bus.process(&mut buffer, 2, 48000.0);
        for v in buffer {
            assert!((v - 0.3).abs() < 0.02, "expected near-transparent output at 0.3, got {v}");
        }
    }

    /// However many processors sum together, and however hot each
    /// one runs individually, the final output must never exceed the
    /// device's +/-1 range -- this is the whole point of the limiter.
    #[test]
    fn many_hot_processors_never_exceed_unity() {
        let bus = MixBus::new(Arc::new(AtomicF32::new(2.0))); // master volume maxed too
        for _ in 0..20 {
            bus.add(Box::new(ConstProcessor(1.0)));
        }
        let mut buffer = vec![0.0f32; 16];
        bus.process(&mut buffer, 2, 48000.0);
        for v in buffer {
            assert!(v.is_finite(), "output must stay finite");
            // tanh's true range is the *open* interval (-1, 1) -- it
            // never mathematically reaches the boundary -- but at
            // extreme inputs like this (sum=20, master volume=2,
            // pre-limiter=40) f32 precision itself rounds the result
            // to exactly 1.0. Either way it's bounded, which is the
            // property under test: never *exceeding* +/-1, unlike
            // the unbounded (e.g. 40.0) value this would have been
            // pre-fix.
            assert!(v.abs() <= 1.0, "output must never exceed +/-1, got {v}");
            assert!(v > 0.9, "20 hot processors summed should still saturate close to the ceiling, got {v}");
        }
    }

    /// A *single* app running hot (a resonant filter or feedback
    /// loop legitimately pushing several times unity gain -- an
    /// app's own internal headroom normalization bounds voice/track
    /// *count*, not one voice already running hot) must be tamed at
    /// the source, before it ever reaches the shared sum -- otherwise
    /// one loud app alone would still force the *final* limiter to
    /// squash it audibly even with every other app silent.
    #[test]
    fn one_hot_processor_is_tamed_before_summing() {
        let bus = MixBus::new(Arc::new(AtomicF32::new(1.0)));
        bus.add(Box::new(ConstProcessor(8.0)));
        let mut buffer = vec![0.0f32; 16];
        bus.process(&mut buffer, 2, 48000.0);
        for v in buffer {
            assert!(v.is_finite());
            assert!(v.abs() <= 1.0, "a single hot app must already be bounded near unity before the final mix, got {v}");
        }
    }

    /// Silence in, silence out -- the limiter shouldn't introduce any
    /// DC offset or noise floor of its own.
    #[test]
    fn silence_stays_silent() {
        let bus = MixBus::new(Arc::new(AtomicF32::new(1.0)));
        bus.add(Box::new(ConstProcessor(0.0)));
        let mut buffer = vec![0.0f32; 16];
        bus.process(&mut buffer, 2, 48000.0);
        for v in buffer {
            assert_eq!(v, 0.0);
        }
    }

    /// One app producing NaN must never poison another app's
    /// perfectly good signal sharing the same sum -- NaN + anything
    /// is NaN, so without sanitizing at the source this would
    /// silently wreck every app on the bus, forever, not just the
    /// broken one.
    #[test]
    fn invalid_master_gain_is_silent_and_recovers_on_a_valid_setting() {
        let volume=Arc::new(AtomicF32::new(f32::NAN));let bus=MixBus::new(volume.clone());
        bus.add(Box::new(ConstProcessor(0.3)));let mut out=[0.;32];
        for invalid in [f32::NAN,f32::INFINITY,f32::NEG_INFINITY] {volume.set(invalid);bus.process(&mut out,2,48000.);assert!(out.iter().all(|v|*v==0.));}
        volume.set(0.6);bus.process(&mut out,2,48000.);assert!(out.iter().all(|v|v.is_finite()&&*v>0.));assert_eq!(volume.get(),0.6);
    }
    #[test]
    fn one_nan_processor_does_not_poison_others() {
        let bus = MixBus::new(Arc::new(AtomicF32::new(1.0)));
        bus.add(Box::new(NanProcessor));
        bus.add(Box::new(ConstProcessor(0.3)));
        let mut buffer = vec![0.0f32; 16];
        bus.process(&mut buffer, 2, 48000.0);
        for v in buffer {
            assert!(v.is_finite(), "a NaN from one processor must not have poisoned the shared sum");
            assert!((v - 0.3).abs() < 0.02, "the other, good processor's signal should still come through cleanly, got {v}");
        }
    }

    /// A panicking processor must not take down the whole callback --
    /// every other app sharing it must keep working normally, and the
    /// callback itself must return instead of unwinding out of it.
    #[test]
    fn one_panicking_processor_does_not_silence_others() {
        let bus = MixBus::new(Arc::new(AtomicF32::new(1.0)));
        bus.add(Box::new(PanicProcessor));
        bus.add(Box::new(ConstProcessor(0.3)));
        let mut buffer = vec![0.0f32; 16];
        bus.process(&mut buffer, 2, 48000.0); // must not unwind out of this call
        for v in buffer {
            assert!((v - 0.3).abs() < 0.02, "the other, working processor should still be audible, got {v}");
        }
    }

    /// A processor that panics every single block must eventually be
    /// disabled rather than left to keep panicking (and unwinding --
    /// real CPU cost) forever, once every other app sharing the
    /// callback is what actually matters at scale.
    #[test]
    fn repeatedly_panicking_processor_gets_disabled() {
        let bus = MixBus::new(Arc::new(AtomicF32::new(1.0)));
        bus.add(Box::new(PanicProcessor));
        let mut buffer = vec![0.0f32; 16];
        for _ in 0..MAX_CONSECUTIVE_PANICS {
            bus.process(&mut buffer, 2, 48000.0);
        }
        assert!(bus.processors.lock().unwrap()[0].disabled, "should be disabled after {MAX_CONSECUTIVE_PANICS} consecutive panics");

        // Once disabled, further calls must be cheap no-ops (no more
        // panicking/unwinding), not just silent.
        bus.process(&mut buffer, 2, 48000.0);
        for v in buffer {
            assert_eq!(v, 0.0);
        }
    }

    /// A processor that panics only *occasionally* (not every block)
    /// must not accumulate toward disablement across unrelated,
    /// successful blocks in between -- only a *consecutive* run of
    /// failures should count.
    #[test]
    fn occasional_panics_do_not_accumulate_toward_disablement() {
        struct FlakyProcessor {
            block: u32,
        }
        impl AudioProcessor for FlakyProcessor {
            fn process(&mut self, buffer: &mut [f32], _channels: usize, _sample_rate: f32) {
                self.block += 1;
                if self.block % 2 == 0 {
                    panic!("simulated intermittent bug");
                }
                for s in buffer.iter_mut() {
                    *s = 0.1;
                }
            }
        }

        let bus = MixBus::new(Arc::new(AtomicF32::new(1.0)));
        bus.add(Box::new(FlakyProcessor { block: 0 }));
        let mut buffer = vec![0.0f32; 16];
        for _ in 0..(MAX_CONSECUTIVE_PANICS * 3) {
            bus.process(&mut buffer, 2, 48000.0);
        }
        assert!(!bus.processors.lock().unwrap()[0].disabled, "alternating success/panic should never reach a *consecutive* run long enough to disable it");
    }
}

#[cfg(test)]
mod rec_tap_tests {
    use super::*;

    #[test]
    fn the_recorder_tap_keeps_nothing_while_off_and_gives_back_what_it_was_given_in_order() {
        let tap = RecTap::new();
        tap.tap(&[1.0, 2.0], 2, 48_000.0);
        let mut got = Vec::new();
        assert_eq!(tap.drain(0, &mut got), 0, "off: nothing is kept");
        tap.on.store(true, std::sync::atomic::Ordering::Relaxed);
        let from = tap.position();
        tap.tap(&[0.25, -0.5, 0.75, -1.0], 2, 44_100.0);
        let at = tap.drain(from, &mut got);
        assert_eq!((got.as_slice(), at, tap.format()), ([0.25, -0.5, 0.75, -1.0].as_slice(), 4, (44_100, 2)));
        got.clear();
        assert_eq!(tap.drain(at, &mut got), at, "nothing new: nothing given twice");
        assert!(got.is_empty());
    }

    #[test]
    fn a_reader_that_fell_a_whole_ring_behind_gets_the_newest_ring_full() {
        let tap = RecTap::new();
        tap.on.store(true, std::sync::atomic::Ordering::Relaxed);
        let block: Vec<f32> = (0..4096).map(|i| i as f32).collect();
        for _ in 0..(RecTap::SIZE / 4096 + 3) {
            tap.tap(&block, 2, 48_000.0);
        }
        let mut got = Vec::new();
        tap.drain(0, &mut got);
        assert_eq!(got.len(), RecTap::SIZE);
        assert_eq!(*got.last().unwrap(), 4095.0);
    }

    #[test]
    fn the_mix_bus_feeds_the_recorder_tap_the_final_mix() {
        let bus = MixBus::new(Arc::new(AtomicF32::new(1.0)));
        let tap = Arc::new(RecTap::new());
        bus.set_rec_tap(Arc::clone(&tap));
        tap.on.store(true, std::sync::atomic::Ordering::Relaxed);
        let mut buffer = vec![0.0f32; 512];
        bus.process(&mut buffer, 2, 48_000.0);
        let mut got = Vec::new();
        assert_eq!(tap.drain(0, &mut got), 512);
        assert_eq!(got, buffer);
    }
}
