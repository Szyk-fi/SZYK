//! Four loop tracks on one transport. The first loop sets the tempo (its length is read as a whole number of 4/4
//! bars, 75 to 150 BPM); once the tempo is set every take starts and ends on a bar line, so all four always line up.
//!
//! A track keeps two buffers: the loop as it stands (`base`) and the newest overdub (`layer`). Undo throws the layer
//! away; starting the next overdub first folds the layer into the base, so there is one step of undo, as on most
//! floor loopers. Half keeps the first half; double copies the loop after itself (both on a bar line count).
//!
//! Memory is taken once, when the processor is built: 4 tracks x 2 buffers x 24 s at 48 kHz (37 MB). The audio
//! thread never allocates; folding a layer or doubling copies up to one track (about 1.2 M samples, well under a
//! millisecond) inside one block.

use super::shared::*;

pub const MAX_S: f32 = 24.0;
/// The fade at each end of a fresh take (2.7 ms at 48 kHz), so the loop's seam does not click.
const EDGE: usize = 128;

pub struct Track {
    pub base: Vec<f32>,
    pub layer: Vec<f32>,
    pub len: usize,
    /// Transport sample at which the loop's first sample plays.
    pub origin: u64,
    pub state: u8,
    pub has_layer: bool,
    /// Samples written by the take in progress.
    pub rec_n: usize,
    /// Transport sample the armed take starts at / the take ends at (quantised); u64::MAX when not set.
    pub start_at: u64,
    pub end_at: u64,
    /// The fade toward heard / not heard.
    pub gain: f32,
    pub level: f32,
}

impl Track {
    pub fn new(cap: usize) -> Track {
        Track { base: vec![0.0; cap], layer: vec![0.0; cap], len: 0, origin: 0, state: T_EMPTY, has_layer: false, rec_n: 0, start_at: u64::MAX, end_at: u64::MAX, gain: 0.0, level: 1.0 }
    }

    pub fn cap(&self) -> usize {
        self.base.len()
    }

    pub fn has_loop(&self) -> bool {
        self.len > 0 && matches!(self.state, T_PLAY | T_DUB)
    }

    #[inline]
    pub fn index(&self, pos: u64) -> usize {
        if self.len == 0 {
            return 0;
        }
        (pos as i64 - self.origin as i64).rem_euclid(self.len as i64) as usize
    }

    pub fn clear(&mut self) {
        let n = self.len.max(self.rec_n).min(self.cap());
        self.layer[..n].fill(0.0);
        self.len = 0;
        self.rec_n = 0;
        self.state = T_EMPTY;
        self.has_layer = false;
        self.start_at = u64::MAX;
        self.end_at = u64::MAX;
    }

    /// Starts a take at transport sample `at` (now, when the transport is free).
    pub fn arm(&mut self, at: u64) {
        self.clear();
        self.state = T_ARMED;
        self.start_at = at;
    }

    /// Ends the take: the loop is `rec_n` samples from `origin`, with its ends faded.
    pub fn close(&mut self, origin: u64, len: usize) {
        let len = len.min(self.rec_n).min(self.cap()).max(1);
        self.len = len;
        self.origin = origin;
        let e = EDGE.min(len / 4);
        for i in 0..e {
            let g = i as f32 / e as f32;
            self.base[i] *= g;
            self.base[len - 1 - i] *= g;
        }
        self.state = T_PLAY;
        self.has_layer = false;
        self.start_at = u64::MAX;
        self.end_at = u64::MAX;
    }

    /// Folds the last overdub into the loop (before a new one starts).
    pub fn commit(&mut self) {
        if self.has_layer {
            let n = self.len;
            for i in 0..n {
                self.base[i] += self.layer[i];
                self.layer[i] = 0.0;
            }
            self.has_layer = false;
        }
    }

    pub fn start_dub(&mut self) {
        self.commit();
        self.state = T_DUB;
        self.has_layer = true;
    }

    /// Takes back the newest overdub, or a take that has not finished. False when there is nothing to take back.
    pub fn undo(&mut self) -> bool {
        match self.state {
            T_ARMED | T_REC => {
                self.clear();
                true
            }
            T_PLAY | T_DUB if self.has_layer => {
                self.layer[..self.len].fill(0.0);
                self.has_layer = false;
                self.state = T_PLAY;
                true
            }
            _ => false,
        }
    }

    pub fn half(&mut self, min: usize) -> bool {
        if !self.has_loop() || self.len / 2 < min.max(1) {
            return false;
        }
        self.len /= 2;
        true
    }

    pub fn double(&mut self) -> bool {
        if !self.has_loop() || self.len * 2 > self.cap() {
            return false;
        }
        let n = self.len;
        self.base.copy_within(0..n, n);
        self.layer.copy_within(0..n, n);
        self.len = n * 2;
        true
    }

    /// One sample at transport position `pos`: writes `x` when recording or overdubbing, returns the loop's sample.
    #[inline]
    pub fn tick(&mut self, pos: u64, x: f32, heard: bool, sr: f32) -> f32 {
        let target = if heard && self.has_loop() { self.level } else { 0.0 };
        // a 10 ms glide, so mutes and part changes never click
        self.gain += (target - self.gain) * (1.0 - (-1.0 / (0.01 * sr)).exp());
        match self.state {
            T_ARMED => {
                if pos >= self.start_at {
                    self.state = T_REC;
                    self.rec_n = 0;
                } else {
                    return 0.0;
                }
                self.write_rec(x);
                0.0
            }
            T_REC => {
                self.write_rec(x);
                0.0
            }
            T_PLAY | T_DUB => {
                let i = self.index(pos);
                if self.state == T_DUB {
                    self.layer[i] += x;
                }
                (self.base[i] + self.layer[i]) * self.gain
            }
            _ => 0.0,
        }
    }

    #[inline]
    fn write_rec(&mut self, x: f32) {
        if self.rec_n < self.cap() {
            self.base[self.rec_n] = x;
            self.rec_n += 1;
        }
    }

    pub fn full(&self) -> bool {
        self.rec_n >= self.cap()
    }
}

/// How many 4/4 bars a free loop of `len` samples is, read so the tempo lands between 75 and 150 BPM.
pub fn bars_for(len: usize, sr: f32) -> u32 {
    let secs = len as f32 / sr.max(1.0);
    let mut bars = 1u32;
    loop {
        let bpm = bars as f32 * 4.0 * 60.0 / secs.max(1e-3);
        if bpm >= 75.0 || bars >= 64 {
            return bars;
        }
        bars *= 2;
    }
}
