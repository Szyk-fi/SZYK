//! Extra output pairs: a way for a host app (Busker) to send its own mix to device outputs 3-4 and 5-6.
//!
//! Every ordinary app writes its sound into all the channels of the device block (see `MixBus::process`), so a device
//! with more than two outputs plays the same mix on all of them. A pair changes that only for the channels it owns,
//! and only once a host has written to it: from then on `MixBus` overwrites those two channels with the pair's block
//! (what the host wrote, or silence when it stopped), so nothing else leaks into a PA feed or a cue mix. Until then,
//! and on a stereo device, nothing is touched.
//!
//! Pairs ignore the master volume (they are separate feeds with their own levels at the host) and are written after
//! the master taps, so the visuals and the recorder still see the main mix. The block is mono: one signal on both
//! channels of the pair.
use crate::audio_bus::BUS_FRAMES;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};

/// Pairs after the main two: device outputs 3-4 (pair 0, "Out 2") and 5-6 (pair 1, "Out 3").
pub const PAIRS: usize = 2;

pub struct OutPairs {
    blocks: [Mutex<Vec<f32>>; PAIRS],
    /// Set by the first write; from then on the pair's two channels belong to it.
    owned: [AtomicBool; PAIRS],
}

impl Default for OutPairs {
    fn default() -> Self {
        Self::new()
    }
}

impl OutPairs {
    pub fn new() -> Self {
        Self { blocks: std::array::from_fn(|_| Mutex::new(Vec::with_capacity(BUS_FRAMES))), owned: std::array::from_fn(|_| AtomicBool::new(false)) }
    }

    /// The device's one set of pairs, which `MixBus` plays and hosts write.
    pub fn shared() -> Arc<OutPairs> {
        static S: OnceLock<Arc<OutPairs>> = OnceLock::new();
        Arc::clone(S.get_or_init(|| Arc::new(OutPairs::new())))
    }

    /// How many pairs a device with `channels` outputs can play.
    pub fn reachable(channels: usize) -> usize {
        (channels.saturating_sub(2) / 2).min(PAIRS)
    }

    /// A host's block for `pair` this callback (mono). Never blocks: a busy block costs one block of that pair.
    pub fn write(&self, pair: usize, mono: &[f32]) {
        let Some(b) = self.blocks.get(pair) else { return };
        if let Ok(mut b) = b.try_lock() {
            b.clear();
            b.extend_from_slice(&mono[..mono.len().min(BUS_FRAMES)]);
            self.owned[pair].store(true, Relaxed);
        }
    }

    /// Whether a host has written to `pair`.
    pub fn in_use(&self, pair: usize) -> bool {
        self.owned.get(pair).is_some_and(|o| o.load(Relaxed))
    }

    /// Called by `MixBus` at the end of a block: puts each owned pair's block on its two channels. The block is taken,
    /// so a host that stops writing goes silent on the next block.
    pub fn render_into(&self, buffer: &mut [f32], channels: usize) {
        for p in 0..Self::reachable(channels) {
            if !self.owned[p].load(Relaxed) {
                continue;
            }
            let ch = 2 + 2 * p;
            let mut taken = Vec::new();
            if let Ok(mut b) = self.blocks[p].try_lock() {
                std::mem::swap(&mut *b, &mut taken);
            }
            for (f, frame) in buffer.chunks_mut(channels).enumerate() {
                let v = taken.get(f).copied().filter(|v| v.is_finite()).unwrap_or(0.0).tanh();
                frame[ch] = v;
                frame[ch + 1] = v;
            }
            // hand the allocation back so the audio thread keeps no growing garbage
            taken.clear();
            if let Ok(mut b) = self.blocks[p].try_lock() {
                if b.is_empty() {
                    std::mem::swap(&mut *b, &mut taken);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_written_pair_owns_its_channels_and_others_are_untouched() {
        let p = OutPairs::new();
        let mut buf = vec![0.5f32; 6 * 4];
        p.render_into(&mut buf, 6);
        assert!(buf.iter().all(|v| *v == 0.5), "nothing changes until a host writes");
        p.write(0, &[0.25, 0.25, 0.25, 0.25]);
        p.render_into(&mut buf, 6);
        for f in buf.chunks(6) {
            assert_eq!(f[0], 0.5);
            assert_eq!(f[1], 0.5);
            assert!((f[2] - 0.25f32.tanh()).abs() < 1e-6 && f[2] == f[3]);
            assert_eq!((f[4], f[5]), (0.5, 0.5), "pair 1 was never written");
        }
        // the host stops: its channels go silent rather than keep the last block or the bleed
        p.render_into(&mut buf, 6);
        assert!(buf.chunks(6).all(|f| f[2] == 0.0 && f[3] == 0.0));
    }

    #[test]
    fn a_stereo_device_has_no_pairs_and_bad_samples_are_scrubbed() {
        assert_eq!(OutPairs::reachable(2), 0);
        assert_eq!(OutPairs::reachable(4), 1);
        assert_eq!(OutPairs::reachable(8), 2);
        let p = OutPairs::new();
        p.write(0, &[0.3; 4]);
        let mut st = vec![0.7f32; 2 * 4];
        p.render_into(&mut st, 2);
        assert!(st.iter().all(|v| *v == 0.7));
        p.write(0, &[f32::NAN, f32::INFINITY, 0.1, 0.1]);
        let mut buf = vec![0.0f32; 4 * 4];
        p.render_into(&mut buf, 4);
        assert!(buf.iter().all(|v| v.is_finite()));
        p.write(7, &[1.0]);
        assert!(!p.in_use(7));
    }
}
