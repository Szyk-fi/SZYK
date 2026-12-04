//! GIG SAFE: the two things that keep a street set from ending in a howl or a crackle.
//!
//! * **Feedback hunter.** Acoustic feedback is one frequency that rings on and on at a steady or rising level, far
//!   above the spectrum around it. Music rarely does that: a played note decays, moves, or comes with partials. So,
//!   on each spectrum reading (`analysis.rs`, every 43 ms) the hunter takes the strongest peak between 100 Hz and
//!   8 kHz and asks: is it at least `ratio` times the median of the 40 bins around it (narrow), louder than -45 dBFS,
//!   and has the same bin (within one) stayed on top for `persist` readings without falling more than 3 dB from
//!   where it began (persistent, not decaying)? Then it gets a notch: a peaking cut of `depth` dB, Q 16 (about 1/11
//!   octave), on the input, before everything else, so the howl is neither heard nor looped. Four notches; a fifth
//!   howl replaces the oldest. They stay until cleared (a held, steady synth note or an e-bow could be mistaken for
//!   feedback: that is the trade). Untested against real feedback: the tests feed a synthetic growing sine.
//! * **Limiter.** A look-ahead peak limiter on the final mix: 64 samples (1.3 ms) of delay, the gain the next 64
//!   samples need taken at once, released over 120 ms. Nothing leaves above the ceiling. With GIG SAFE off a plain
//!   soft clip (tanh) stands in, which colours loud peaks instead of catching them.

use super::shared::NNOTCH;

/// RBJ peaking equaliser (cookbook form), used as a narrow cut.
#[derive(Clone, Copy, Default)]
pub struct Peak {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,
    pub hz: f32,
}

impl Peak {
    pub fn set(&mut self, hz: f32, db: f32, q: f32, sr: f32) {
        let a = 10f32.powf(db / 40.0);
        let w = std::f32::consts::TAU * (hz / sr).clamp(1e-4, 0.49);
        let alpha = w.sin() / (2.0 * q);
        let a0 = 1.0 + alpha / a;
        self.b0 = (1.0 + alpha * a) / a0;
        self.b1 = -2.0 * w.cos() / a0;
        self.b2 = (1.0 - alpha * a) / a0;
        self.a1 = -2.0 * w.cos() / a0;
        self.a2 = (1.0 - alpha / a) / a0;
        self.hz = hz;
    }
    #[inline]
    pub fn run(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2 - self.a1 * self.y1 - self.a2 * self.y2;
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = if y.abs() < 1e-20 { 0.0 } else { y };
        self.y1
    }
}

pub struct Hunter {
    pub notches: [Peak; NNOTCH],
    pub active: [bool; NNOTCH],
    order: [u64; NNOTCH],
    serial: u64,
    track_bin: usize,
    track_run: u32,
    track_first: f32,
    scratch: [f32; 41],
    /// The peak being watched now (Hz), for the screen (0: none).
    pub watching: f32,
    depth_db: f32,
}

impl Hunter {
    pub fn new() -> Hunter {
        Hunter { notches: [Peak::default(); NNOTCH], active: [false; NNOTCH], order: [0; NNOTCH], serial: 0, track_bin: 0, track_run: 0, track_first: 0.0, scratch: [0.0; 41], watching: 0.0, depth_db: -15.0 }
    }

    pub fn clear(&mut self) {
        self.active = [false; NNOTCH];
        for n in self.notches.iter_mut() {
            *n = Peak::default();
        }
        self.track_run = 0;
    }

    pub fn count(&self) -> usize {
        self.active.iter().filter(|a| **a).count()
    }

    /// Re-cuts every notch to a new depth.
    pub fn set_depth(&mut self, db: f32, sr: f32) {
        if (db - self.depth_db).abs() < 0.01 {
            return;
        }
        self.depth_db = db;
        for i in 0..NNOTCH {
            if self.active[i] {
                let hz = self.notches[i].hz;
                self.notches[i].set(hz, db, 16.0, sr);
            }
        }
    }

    /// One spectrum reading (`mag`: bins of `bin_hz` Hz). `sense` 0..1: how readily a peak counts as a howl. Returns
    /// the frequency of a new notch.
    pub fn look(&mut self, mag: &[f32], bin_hz: f32, sense: f32, sr: f32) -> Option<f32> {
        let lo = (100.0 / bin_hz) as usize;
        let hi = ((8000.0 / bin_hz) as usize).min(mag.len().saturating_sub(22));
        if hi <= lo + 22 {
            return None;
        }
        let mut k = lo;
        for i in lo..hi {
            if mag[i] > mag[k] {
                k = i;
            }
        }
        let peak = mag[k];
        // narrow: far above the median of its neighbourhood (the peak's own skirt, two bins each side, left out)
        let mut m = 0;
        for j in k.saturating_sub(20)..=(k + 20) {
            if j + 2 >= k && j <= k + 2 {
                continue;
            }
            if m < self.scratch.len() {
                self.scratch[m] = mag[j];
                m += 1;
            }
        }
        let s = &mut self.scratch[..m];
        s.sort_unstable_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let median = s[m / 2].max(1e-9);
        // sense 0 -> 40x (32 dB) above the floor and 12 readings (0.5 s); sense 1 -> 10x (20 dB) and 5 readings
        let ratio = 40.0 - 30.0 * sense.clamp(0.0, 1.0);
        let persist = (12.0 - 7.0 * sense.clamp(0.0, 1.0)).round() as u32;
        let loud = peak > 0.0056; // -45 dBFS
        if !(loud && peak / median > ratio) {
            self.track_run = 0;
            self.watching = 0.0;
            return None;
        }
        if self.track_run > 0 && k.abs_diff(self.track_bin) <= 1 {
            self.track_run += 1;
            // decaying more than 3 dB since it was first seen: a played note, not feedback
            if peak < self.track_first * 0.708 {
                self.track_run = 0;
                self.watching = 0.0;
                return None;
            }
        } else {
            self.track_bin = k;
            self.track_run = 1;
            self.track_first = peak;
        }
        // the true frequency between bins (parabolic fit on the log magnitudes)
        let (a, b, c) = (mag[k - 1].max(1e-12).ln(), peak.max(1e-12).ln(), mag[k + 1].max(1e-12).ln());
        let den = a - 2.0 * b + c;
        let off = if den.abs() > 1e-9 { (0.5 * (a - c) / den).clamp(-0.5, 0.5) } else { 0.0 };
        let hz = (k as f32 + off) * bin_hz;
        self.watching = hz;
        if self.track_run < persist {
            return None;
        }
        self.track_run = 0;
        // already notched here (within a quarter tone): deepen nothing, keep the slot
        if (0..NNOTCH).any(|i| self.active[i] && (self.notches[i].hz / hz).log2().abs() < 1.0 / 24.0) {
            return None;
        }
        let slot = (0..NNOTCH).find(|i| !self.active[*i]).unwrap_or_else(|| (0..NNOTCH).min_by_key(|i| self.order[*i]).unwrap_or(0));
        self.notches[slot] = Peak::default();
        self.notches[slot].set(hz, self.depth_db, 16.0, sr);
        self.active[slot] = true;
        self.serial += 1;
        self.order[slot] = self.serial;
        Some(hz)
    }

    #[inline]
    pub fn run(&mut self, mut x: f32) -> f32 {
        for i in 0..NNOTCH {
            if self.active[i] {
                x = self.notches[i].run(x);
            }
        }
        x
    }
}

pub const LOOK: usize = 64;

pub struct Limiter {
    delay: [f32; LOOK],
    need: [f32; LOOK],
    w: usize,
    gain: f32,
    /// The lowest gain applied in the last block (for the meter).
    pub min_gain: f32,
}

impl Limiter {
    pub fn new() -> Limiter {
        Limiter { delay: [0.0; LOOK], need: [1.0; LOOK], w: 0, gain: 1.0, min_gain: 1.0 }
    }

    /// One sample in, the sample `LOOK` earlier out, never above `ceiling`.
    #[inline]
    pub fn run(&mut self, x: f32, ceiling: f32, sr: f32) -> f32 {
        let x = if x.is_finite() { x } else { 0.0 };
        let a = x.abs();
        self.delay[self.w] = x;
        self.need[self.w] = if a > ceiling { ceiling / a } else { 1.0 };
        self.w = (self.w + 1) % LOOK;
        let out = self.delay[self.w];
        // the gain the next LOOK samples need, taken now so it is in place when they come out
        let mut need = 1.0f32;
        for n in self.need.iter() {
            need = need.min(*n);
        }
        let rel = 1.0 - (-1.0 / (0.12 * sr)).exp();
        if need < self.gain {
            self.gain = need;
        } else {
            self.gain += (need - self.gain) * rel;
        }
        self.min_gain = self.min_gain.min(self.gain);
        (out * self.gain).clamp(-ceiling, ceiling)
    }
}
