//! CLEANUP: voice cleanup that runs on the device, per channel. This is classic spectral DSP, not a neural network:
//!
//! * noise: a short-time Fourier transform (512 frames, 50% overlap, sqrt-Hann windows) with a Wiener-style gain per bin
//!   (decision-directed SNR, smoothed across bins and time). The noise it removes is a *learned room tone* (LEARN
//!   averages the spectrum of a few seconds of silence) or, until you learn one, a minimum-statistics tracker.
//! * room: late-reverb suppression (the power of the frame 43 ms ago, decayed by the room's estimated RT60, is taken off).
//! * plosives: a time-domain detector of low-frequency bursts that pulls the band under 120 Hz down while a "p" or "b" lasts.
//! * PURIFY sets how hard the noise gain bites (over-subtraction and the floor), DRY/WET mixes the original back.
//!
//! Latency is one frame (512 samples); the path is delayed by the same amount whether it is on or off, so switching it or
//! comparing (A/B) never moves a voice against the other channels.

use super::dsp::{coef, db_to_lin, Biquad};
use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};
use std::f32::consts::PI;
use std::sync::Arc;

pub const N: usize = 512;
pub const HOP: usize = 256;
pub const BINS: usize = N / 2 + 1;
const D: usize = 8;
pub const LATENCY: usize = N;

/// The settings the stage takes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CleanSet {
    pub on: bool,
    pub purify: f32,
    pub derev: f32,
    pub deplo: f32,
    pub wet: f32,
    /// compare: hear the channel without the cleanup (the wet path is faded out)
    pub ab: bool,
}

impl CleanSet {
    pub fn off() -> CleanSet {
        CleanSet { on: false, purify: 0.5, derev: 0.0, deplo: 0.0, wet: 1.0, ab: false }
    }
}

#[derive(Clone, Debug)]
struct DePlosive {
    lp: Biquad,
    lp2: Biquad,
    hp: Biquad,
    hp2: Biquad,
    fast: f32,
    slow: f32,
    a_f: f32,
    r_f: f32,
    gain: f32,
}

impl DePlosive {
    fn new(sr: f32) -> DePlosive {
        let mk = |hp: bool| {
            let mut b = Biquad::identity();
            if hp {
                b.hpf(sr, 120.0, 0.707);
            } else {
                b.lpf(sr, 120.0, 0.707);
            }
            b
        };
        // a Linkwitz-Riley split (low + high is flat), so turning the low band down really takes it down
        DePlosive { lp: mk(false), lp2: mk(false), hp: mk(true), hp2: mk(true), fast: 0.0, slow: 0.0, a_f: coef(sr, 0.003), r_f: coef(sr, 0.02), gain: 1.0 }
    }

    #[inline]
    fn process(&mut self, x: f32, amount: f32, sr: f32) -> f32 {
        let low = self.lp2.process(self.lp.process(x));
        let high = self.hp2.process(self.hp.process(x));
        let a = low.abs();
        self.fast = if a > self.fast { a + (self.fast - a) * self.a_f } else { a + (self.fast - a) * self.r_f };
        self.slow += (a - self.slow) * (1.0 - coef(sr, 0.5));
        let ratio = self.fast / self.slow.max(0.002);
        // a burst of three times the band's usual level (10 dB) starts to take the band down, up to 15 dB at full amount
        let want = if amount > 0.01 && ratio > 3.0 { db_to_lin(-(ratio.log10() * 20.0 - 9.5).clamp(0.0, 15.0 * amount)) } else { 1.0 };
        let c = if want < self.gain { 0.7 } else { 0.9995 };
        self.gain = want + (self.gain - want) * c;
        high + low * self.gain
    }
}

pub struct Cleaner {
    sr: f32,
    fft: Arc<dyn Fft<f32>>,
    ifft: Arc<dyn Fft<f32>>,
    scratch: Vec<Complex<f32>>,
    buf: Vec<Complex<f32>>,
    win: Vec<f32>,
    inr: Vec<f32>,
    pos: usize,
    hopc: usize,
    acc: Vec<f32>,
    fifo: Vec<f32>,
    fi: usize,
    dry: Vec<f32>,
    noise: Vec<f32>,
    track: Vec<f32>,
    ps: Vec<f32>,
    prev_g: Vec<f32>,
    prev_pow: Vec<f32>,
    p: Vec<f32>,
    g: Vec<f32>,
    sm: Vec<f32>,
    hist: Vec<Vec<f32>>,
    hist_pos: usize,
    learn_sum: Vec<f32>,
    learn_frames: u32,
    learn_left: usize,
    pub learned: bool,
    set: CleanSet,
    w: f32,
    w_c: f32,
    plo: DePlosive,
    /// how much quieter the cleanup made the channel, dB (0 when off)
    pub removed_db: f32,
}

impl Cleaner {
    pub fn new(sr: f32) -> Cleaner {
        let mut pl = FftPlanner::<f32>::new();
        let fft = pl.plan_fft_forward(N);
        let ifft = pl.plan_fft_inverse(N);
        let sl = fft.get_inplace_scratch_len().max(ifft.get_inplace_scratch_len());
        Cleaner {
            sr,
            fft,
            ifft,
            scratch: vec![Complex::new(0.0, 0.0); sl],
            buf: vec![Complex::new(0.0, 0.0); N],
            win: (0..N).map(|i| (PI * (i as f32 + 0.5) / N as f32).sin()).collect(),
            inr: vec![0.0; N],
            pos: 0,
            hopc: 0,
            acc: vec![0.0; N],
            fifo: vec![0.0; HOP],
            fi: 0,
            dry: vec![0.0; N],
            noise: vec![1e-9; BINS],
            track: vec![1e-3; BINS],
            ps: vec![0.0; BINS],
            prev_g: vec![1.0; BINS],
            prev_pow: vec![0.0; BINS],
            p: vec![0.0; BINS],
            g: vec![1.0; BINS],
            sm: vec![1.0; BINS],
            hist: vec![vec![0.0; BINS]; D],
            hist_pos: 0,
            learn_sum: vec![0.0; BINS],
            learn_frames: 0,
            learn_left: 0,
            learned: false,
            set: CleanSet::off(),
            w: 0.0,
            w_c: coef(sr, 0.02),
            plo: DePlosive::new(sr),
            removed_db: 0.0,
        }
    }

    pub fn set_rate(&mut self, sr: f32) {
        let keep = (self.set, self.learned, self.noise.clone());
        *self = Cleaner::new(sr);
        self.set = keep.0;
        self.learned = keep.1;
        self.noise = keep.2;
    }

    pub fn apply(&mut self, s: CleanSet) {
        self.set = s;
    }

    /// Starts learning the room tone from the next `secs` seconds (keep quiet: breath, a fan, the hiss of the preamp).
    pub fn learn(&mut self, secs: f32) {
        self.learn_sum.iter_mut().for_each(|v| *v = 0.0);
        self.learn_frames = 0;
        self.learn_left = ((secs.max(0.5) * self.sr) as usize).max(HOP * 4);
    }

    pub fn forget(&mut self) {
        self.learned = false;
        self.learn_left = 0;
    }

    pub fn learning_left_secs(&self) -> f32 {
        self.learn_left as f32 / self.sr
    }

    pub fn noise_profile(&self) -> &[f32] {
        &self.noise
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let out = self.fifo[self.fi.min(HOP - 1)];
        self.fi += 1;
        let active = self.set.on && !self.set.ab && self.learn_left == 0;
        let target = if active { self.set.wet.clamp(0.0, 1.0) } else { 0.0 };
        self.w = target + (self.w - target) * self.w_c;
        let busy = self.w > 0.001 || target > 0.0 || self.learn_left > 0;
        let xp = if busy { self.plo.process(x, if active { self.set.deplo } else { 0.0 }, self.sr) } else { x };
        let dry = self.dry[self.pos];
        self.dry[self.pos] = x;
        self.inr[self.pos] = xp;
        self.pos = (self.pos + 1) % N;
        self.hopc += 1;
        if self.hopc == HOP {
            self.hopc = 0;
            if busy {
                self.frame();
            } else {
                self.fifo.iter_mut().for_each(|v| *v = 0.0);
                self.acc.iter_mut().for_each(|v| *v = 0.0);
                self.removed_db *= 0.9;
            }
            self.fi = 0;
        }
        dry + (out - dry) * self.w
    }

    fn frame(&mut self) {
        for i in 0..N {
            self.buf[i] = Complex::new(self.inr[(self.pos + i) % N] * self.win[i], 0.0);
        }
        self.fft.process_with_scratch(&mut self.buf, &mut self.scratch);
        for k in 0..BINS {
            self.p[k] = self.buf[k].norm_sqr() + 1e-12;
        }
        if self.learn_left > 0 {
            for k in 0..BINS {
                self.learn_sum[k] += self.p[k];
            }
            self.learn_frames += 1;
            self.learn_left = self.learn_left.saturating_sub(HOP);
            if self.learn_left == 0 && self.learn_frames > 0 {
                for k in 0..BINS {
                    self.noise[k] = (self.learn_sum[k] / self.learn_frames as f32).max(1e-12);
                }
                self.learned = true;
            }
        }
        // the running floor: the smoothed power, followed down at once and up slowly
        for k in 0..BINS {
            self.ps[k] = 0.9 * self.ps[k] + 0.1 * self.p[k];
            self.track[k] = if self.ps[k] < self.track[k] { self.ps[k] } else { self.track[k] * 1.004 };
        }
        let (purify, derev) = (self.set.purify.clamp(0.0, 1.0), self.set.derev.clamp(0.0, 1.0));
        let alpha = 1.0 + 3.0 * purify;
        let floor = db_to_lin(-6.0 - 24.0 * purify);
        let late = 10f32.powf(-6.0 * (D as f32 * HOP as f32 / self.sr) / 0.6);
        let old = (self.hist_pos + 1) % D; // the oldest frame in the ring
        let (mut pin, mut pout) = (0.0f32, 0.0f32);
        for k in 0..BINS {
            let n = if self.learned { self.noise[k] } else { self.track[k] * 1.5 };
            let post = (self.p[k] / n.max(1e-12)).max(1e-3);
            let xi = (0.92 * self.prev_pow[k] / n.max(1e-12) + 0.08 * (post - 1.0).max(0.0)).max(1e-3);
            let mut g = (xi / (xi + alpha)).sqrt().clamp(floor, 1.0);
            if purify < 0.01 {
                g = 1.0;
            }
            if derev > 0.01 {
                let r = late * self.hist[old][k];
                g *= (1.0 - derev * 1.5 * r / self.p[k]).clamp(0.25, 1.0).sqrt();
            }
            self.g[k] = g;
        }
        // smooth across the bins, and let the gain rise at once but fall a little slowly (musical noise is the cure's side effect)
        for k in 0..BINS {
            self.sm[k] = (self.g[k.saturating_sub(1)] + 2.0 * self.g[k] + self.g[(k + 1).min(BINS - 1)]) * 0.25;
        }
        for k in 0..BINS {
            let g = self.sm[k].max(self.prev_g[k] * 0.6);
            self.prev_g[k] = g;
            self.prev_pow[k] = self.p[k] * g * g;
            pin += self.p[k];
            pout += self.p[k] * g * g;
            self.buf[k] *= g;
        }
        self.hist[self.hist_pos].copy_from_slice(&self.p);
        self.hist_pos = (self.hist_pos + 1) % D;
        for k in 1..N / 2 {
            self.buf[N - k] = self.buf[k].conj();
        }
        self.buf[0].im = 0.0;
        self.buf[N / 2].im = 0.0;
        self.ifft.process_with_scratch(&mut self.buf, &mut self.scratch);
        let inv = 1.0 / N as f32;
        for i in 0..N {
            self.acc[i] += self.buf[i].re * inv * self.win[i];
        }
        self.fifo.copy_from_slice(&self.acc[..HOP]);
        self.acc.copy_within(HOP.., 0);
        self.acc[N - HOP..].iter_mut().for_each(|v| *v = 0.0);
        let rem = 10.0 * (pin.max(1e-12) / pout.max(1e-12)).log10();
        self.removed_db += (rem - self.removed_db) * 0.2;
    }
}
