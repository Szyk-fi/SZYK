//! CLEANUP: voice cleanup that runs on the device, per channel. Two engines, chosen per channel:
//!
//! * **CLASSIC (spectral)**: classic signal processing, not a neural network (the rest of this comment).
//! * **RNNOISE (learned)**: Xiph's RNNoise, a small recurrent neural network trained on speech and noise
//!   (`nnnoiseless`, a pure-Rust port, BSD-3-Clause; the weights are inside the binary, nothing is sent anywhere). It
//!   works at 48 kHz in 480-sample frames, so below / above 48 kHz the channel is resampled (`Resampler`, a 32-tap
//!   windowed sinc) around it. PURIFY is its strength (how much of the network's output replaces the original), the
//!   de-plosive runs in front of it as before and DE-REVERB after it as a broadband tail suppressor (`TailCut`).
//!
//! Every path (dry, classic, rnnoise) has the same fixed delay (`Cleaner::latency`, 960 samples at 48 kHz), so
//! switching the engine, the cleanup or A/B never moves a voice against the other channels and never clicks: a path is
//! warmed up for 100 ms before it is heard and the engines are cross-faded over 30 ms.
//!
//! The classic engine:
//!
//! * noise: a short-time Fourier transform (512 frames, 50% overlap, sqrt-Hann windows) with a Wiener-style gain per bin
//!   (decision-directed SNR, smoothed across bins and time). The noise it removes is a *learned room tone* (LEARN
//!   averages the spectrum of a few seconds of silence) or, until you learn one, a minimum-statistics tracker.
//! * room: late-reverb suppression (the power of the frame 43 ms ago, decayed by the room's estimated RT60, is taken off).
//! * plosives: a time-domain detector of low-frequency bursts that pulls the band under 120 Hz down while a "p" or "b" lasts.
//! * PURIFY sets how hard the noise gain bites (over-subtraction and the floor), DRY/WET mixes the original back.
//!
//! The classic STFT itself is one frame (512 samples) late; it is padded up to the common delay.

use super::dsp::{coef, db_to_lin, Biquad};
use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};
use std::collections::VecDeque;
use std::f32::consts::PI;
use std::sync::Arc;

pub const N: usize = 512;
pub const HOP: usize = 256;
pub const BINS: usize = N / 2 + 1;
const D: usize = 8;
/// The classic STFT's own delay (the frame length).
pub const STFT_LATENCY: usize = N;
/// RNNoise works on 480 samples (10 ms) at 48 kHz.
pub const RNN_FRAME: usize = 480;
pub const RNN_RATE: f32 = 48_000.0;
/// The delay every path of the cleanup has at 48 kHz: RNNoise's frame, plus its half-window, in samples. At other
/// rates see `Cleaner::latency`.
pub const LATENCY: usize = 2 * RNN_FRAME;
/// How long a path that was not running is run before it is heard.
const WARM_SECS: f32 = 0.1;
/// The cross-fade between the engines.
const XFADE_SECS: f32 = 0.03;

/// Which engine does the noise reduction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Engine {
    #[default]
    Classic,
    Rnn,
}

impl Engine {
    pub fn from_index(i: usize) -> Engine {
        if i == 1 {
            Engine::Rnn
        } else {
            Engine::Classic
        }
    }
}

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
    pub engine: Engine,
}

impl CleanSet {
    pub fn off() -> CleanSet {
        CleanSet { on: false, purify: 0.5, derev: 0.0, deplo: 0.0, wet: 1.0, ab: false, engine: Engine::Classic }
    }
}

/// A plain delay line (0 samples is a wire).
#[derive(Clone, Debug)]
pub struct Delay {
    buf: Vec<f32>,
    pos: usize,
}

impl Delay {
    pub fn new(n: usize) -> Delay {
        Delay { buf: vec![0.0; n], pos: 0 }
    }
    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        if self.buf.is_empty() {
            return x;
        }
        let y = self.buf[self.pos];
        self.buf[self.pos] = x;
        self.pos += 1;
        if self.pos == self.buf.len() {
            self.pos = 0;
        }
        y
    }
}

const HALF: usize = 16;
const PHASES: usize = 512;

/// A streaming windowed-sinc sample-rate converter (32 taps, Blackman window, 512 phases with linear interpolation,
/// unity gain at every phase). Output `k` is the input at time `k * step` (no delay of its own: it only needs `HALF`
/// input samples more than it has produced for, which the caller pays for with a fixed pre-delay).
pub struct Resampler {
    buf: VecDeque<f32>,
    t: f64,
    step: f64,
    tab: Vec<f32>,
    half: usize,
}

impl Resampler {
    /// `step`: input samples per output sample (in rate / out rate).
    pub fn new(step: f64) -> Resampler {
        Resampler::with_half(step, HALF)
    }

    /// The same converter with `half` taps each side of the point (the recorder uses 32, for 64 taps).
    pub fn with_half(step: f64, half: usize) -> Resampler {
        let fc = (1.0 / step).min(1.0) * 0.97;
        let mut tab = vec![0.0f32; (PHASES + 1) * 2 * half];
        for p in 0..=PHASES {
            let frac = p as f64 / PHASES as f64;
            let mut sum = 0.0f64;
            let mut w = vec![0.0f64; 2 * half];
            for (k, wk) in w.iter_mut().enumerate() {
                // tap k is the input sample at floor(t) - (half - 1) + k; its distance from t
                let d = (k as f64 - (half as f64 - 1.0)) - frac;
                let x = std::f64::consts::PI * fc * d;
                let sinc = if x.abs() < 1e-9 { 1.0 } else { x.sin() / x };
                let u = d / half as f64;
                let win = if u.abs() >= 1.0 { 0.0 } else { 0.42 + 0.5 * (std::f64::consts::PI * u).cos() + 0.08 * (2.0 * std::f64::consts::PI * u).cos() };
                *wk = fc * sinc * win;
                sum += *wk;
            }
            for k in 0..2 * half {
                tab[p * 2 * half + k] = (w[k] / sum) as f32;
            }
        }
        let mut buf = VecDeque::with_capacity(8192);
        buf.extend(std::iter::repeat_n(0.0, half - 1));
        Resampler { buf, t: (half - 1) as f64, step, tab, half }
    }

    #[inline]
    pub fn push(&mut self, x: f32) {
        self.buf.push_back(x);
    }

    /// Enough input for the next output?
    #[inline]
    pub fn ready(&self) -> bool {
        self.buf.len() > self.t as usize + self.half
    }

    /// The next output sample (call only when `ready`).
    #[inline]
    pub fn next(&mut self) -> f32 {
        let half = self.half;
        let i = self.t as usize;
        let frac = (self.t - i as f64) as f32;
        let pf = frac * PHASES as f32;
        let p = (pf as usize).min(PHASES - 1);
        let a = pf - p as f32;
        let (t0, t1) = (&self.tab[p * 2 * half..(p + 1) * 2 * half], &self.tab[(p + 1) * 2 * half..(p + 2) * 2 * half]);
        let base = i + 1 - half;
        let (s0, s1) = self.buf.as_slices();
        let mut acc = 0.0f32;
        for k in 0..2 * half {
            let idx = base + k;
            let v = if idx < s0.len() { s0[idx] } else { s1[idx - s0.len()] };
            acc += v * (t0[k] + (t1[k] - t0[k]) * a);
        }
        self.t += self.step;
        // forget what can no longer be reached
        let drop = (self.t as usize).saturating_sub(half - 1);
        if drop > 0 {
            for _ in 0..drop {
                self.buf.pop_front();
            }
            self.t -= drop as f64;
        }
        acc
    }
}

/// Runs a few noisy frames through a throwaway network on the calling thread. The network's FFT (`easyfft`) keeps its
/// plans and scratch in thread-local caches, so the first frame on any thread allocates (about 60 calls) and takes
/// several milliseconds: the audio thread does it once, in its first callback (`Proc::process`), so that choosing the
/// engine later costs it nothing.
pub fn prime_thread() {
    let mut warm = nnnoiseless::DenoiseState::new();
    let (mut out, mut inp) = ([0.0f32; RNN_FRAME], [0.0f32; RNN_FRAME]);
    let mut seed = 12345u32;
    for _ in 0..6 {
        for v in inp.iter_mut() {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *v = ((seed >> 16) as f32 - 32768.0) * 0.1;
        }
        warm.process_frame(&mut out, &inp);
    }
}

/// An RNNoise state built off the audio thread, ready to be handed to a `Cleaner` (`Cleaner::install_rnn`). Building
/// one copies the network's weights and makes its FFT plans (about 10 ms on a Mac), which is why the audio thread must
/// never do it: the app builds it on a worker thread (`PodcastApp::prepare_rnn`) and the audio thread only moves the box.
pub struct PreparedRnn {
    rnn: Box<Rnn>,
    rate: f32,
}

impl PreparedRnn {
    /// Builds the state for a host running at `sr`. Not for the audio thread.
    pub fn build(sr: f32) -> PreparedRnn {
        let rnn = Box::new(Rnn::new(sr));
        PreparedRnn { rnn, rate: sr }
    }

    pub fn rate(&self) -> f32 {
        self.rate
    }
}

/// The RNNoise engine in its own time: a 480-sample frame at 48 kHz, resampled around it when the host runs at another
/// rate, with a fixed delay (see `Cleaner::latency`).
struct Rnn {
    nn: Box<nnnoiseless::DenoiseState<'static>>,
    up: Option<Resampler>,
    down: Option<Resampler>,
    inbuf: [f32; RNN_FRAME],
    inpos: usize,
    outbuf: [f32; RNN_FRAME],
    v: VecDeque<f32>,
    startup: usize,
    underruns: u32,
    bypass: bool,
    held: [f32; RNN_FRAME],
}

impl Rnn {
    fn new(sr: f32) -> Rnn {
        let (up, down) = if (sr - RNN_RATE).abs() < 0.5 { (None, None) } else { (Some(Resampler::new(sr as f64 / RNN_RATE as f64)), Some(Resampler::new(RNN_RATE as f64 / sr as f64))) };
        let mut v = VecDeque::with_capacity(4096);
        v.extend(std::iter::repeat_n(0.0, RNN_FRAME));
        Rnn { nn: nnnoiseless::DenoiseState::new(), up, down, inbuf: [0.0; RNN_FRAME], inpos: 0, outbuf: [0.0; RNN_FRAME], v, startup: Self::extra(sr), underruns: 0, bypass: false, held: [0.0; RNN_FRAME] }
    }

    /// Host samples the output is held back so that the resamplers never run dry.
    fn extra(sr: f32) -> usize {
        if (sr - RNN_RATE).abs() < 0.5 {
            0
        } else {
            (HALF as f32 + HALF as f32 * sr / RNN_RATE).ceil() as usize + 2
        }
    }

    fn latency(sr: f32) -> usize {
        (2.0 * RNN_FRAME as f32 * sr / RNN_RATE).round() as usize + Self::extra(sr)
    }

    #[inline]
    fn feed(&mut self, u: f32) {
        self.inbuf[self.inpos] = u * 32768.0;
        self.inpos += 1;
        if self.inpos == RNN_FRAME {
            self.inpos = 0;
            if self.bypass {
                // the network's own half-window delay (one frame), so that a bypassed path is timed like the real one
                self.outbuf = self.held;
                self.held = self.inbuf;
            } else {
                self.nn.process_frame(&mut self.outbuf, &self.inbuf);
            }
            for o in self.outbuf {
                self.v.push_back(o * (1.0 / 32768.0));
            }
        }
    }

    /// One host sample in, one (delayed) host sample out.
    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        match (self.up.is_some(), self.down.is_some()) {
            (true, true) => {
                let mut up = self.up.take().unwrap();
                up.push(x);
                while up.ready() {
                    let u = up.next();
                    self.feed(u);
                }
                self.up = Some(up);
                if self.startup > 0 {
                    self.startup -= 1;
                    return 0.0;
                }
                let mut dn = self.down.take().unwrap();
                while !dn.ready() {
                    match self.v.pop_front() {
                        Some(s) => dn.push(s),
                        None => {
                            self.underruns += 1;
                            dn.push(0.0);
                        }
                    }
                }
                let y = dn.next();
                self.down = Some(dn);
                y
            }
            _ => {
                self.feed(x);
                match self.v.pop_front() {
                    Some(s) => s,
                    None => {
                        self.underruns += 1;
                        0.0
                    }
                }
            }
        }
    }
}

/// A broadband late-reverb suppressor for the RNNoise path: the power 43 ms ago, decayed by a 0.6 s room, is taken off
/// the gain (the same model as the spectral engine's, with one band).
struct TailCut {
    hist: Vec<f32>,
    pos: usize,
    p: f32,
    a: f32,
    late: f32,
    gain: f32,
    c_att: f32,
    c_rel: f32,
}

impl TailCut {
    fn new(sr: f32) -> TailCut {
        let n = ((0.043 * sr) as usize).max(2);
        TailCut { hist: vec![0.0; n], pos: 0, p: 0.0, a: 1.0 - coef(sr, 0.005), late: 10f32.powf(-6.0 * (n as f32 / sr) / 0.6), gain: 1.0, c_att: coef(sr, 0.004), c_rel: coef(sr, 0.05) }
    }

    #[inline]
    fn process(&mut self, y: f32, amount: f32) -> f32 {
        self.p += (y * y - self.p) * self.a;
        let r = self.late * self.hist[self.pos];
        self.hist[self.pos] = self.p;
        self.pos += 1;
        if self.pos == self.hist.len() {
            self.pos = 0;
        }
        let want = if amount > 0.01 && self.p > 1e-10 { (1.0 - amount * 1.5 * r / self.p).clamp(0.25, 1.0).sqrt() } else { 1.0 };
        let c = if want < self.gain { self.c_att } else { self.c_rel };
        self.gain = want + (self.gain - want) * c;
        y * self.gain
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
    // the second engine and the common delay
    lat: usize,
    dry_d: Delay,
    cpad: Delay,
    /// pads the RNNoise path up to the common delay at low host rates (below about 23 kHz the STFT is the longer one)
    rpad: Delay,
    /// The RNNoise state: built with the cleaner (`new`) or delivered later (`new_lazy`, `install_rnn`). Until it is
    /// there a channel that asks for RNNoise hears the classic engine, cross-faded to RNNoise once it arrives.
    rnn: Option<Box<Rnn>>,
    /// built without the state: the app's strips, whose state comes from a worker thread
    lazy: bool,
    tail: TailCut,
    run_c: bool,
    run_r: bool,
    warm_c: usize,
    warm_r: usize,
    warm_len: usize,
    /// 0 = the classic engine is heard, 1 = RNNoise
    e: f32,
    e_t: f32,
    e_c: f32,
    amt: f32,
    pin: f32,
    pout: f32,
    pow_c: f32,
    xp_d: Delay,
    rc: u32,
}

impl Cleaner {
    /// A cleaner with its RNNoise state built now (tests, tools: anything that is not the audio thread).
    pub fn new(sr: f32) -> Cleaner {
        Cleaner::build(sr, false)
    }

    /// A cleaner without the RNNoise state: cheap, and the state arrives with `install_rnn`.
    pub fn new_lazy(sr: f32) -> Cleaner {
        Cleaner::build(sr, true)
    }

    fn build(sr: f32, lazy: bool) -> Cleaner {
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
            lat: Rnn::latency(sr).max(N),
            dry_d: Delay::new(Rnn::latency(sr).max(N)),
            cpad: Delay::new(Rnn::latency(sr).max(N) - N),
            rpad: Delay::new(Rnn::latency(sr).max(N) - Rnn::latency(sr)),
            rnn: if lazy { None } else { Some(Box::new(Rnn::new(sr))) },
            lazy,
            tail: TailCut::new(sr),
            run_c: false,
            run_r: false,
            warm_c: 0,
            warm_r: 0,
            warm_len: (WARM_SECS * sr) as usize,
            e: 0.0,
            e_t: 0.0,
            e_c: coef(sr, XFADE_SECS),
            amt: 0.0,
            pin: 0.0,
            pout: 0.0,
            pow_c: coef(sr, 0.3),
            xp_d: Delay::new(Rnn::latency(sr).max(N)),
            rc: 0,
        }
    }

    /// The delay, in samples at `sr`, that every path of the cleanup has.
    pub fn latency_at(sr: f32) -> usize {
        Rnn::latency(sr).max(N)
    }

    pub fn latency(&self) -> usize {
        self.lat
    }

    /// Which engine is being heard now (for the picture): the one the cross-fade has reached.
    pub fn heard(&self) -> Engine {
        if self.e > 0.5 {
            Engine::Rnn
        } else {
            Engine::Classic
        }
    }

    /// The engine the settings ask for.
    pub fn selected_engine(&self) -> Engine {
        self.set.engine
    }

    /// Frames RNNoise could not deliver in time (should stay 0).
    pub fn rnn_underruns(&self) -> u32 {
        self.rnn.as_ref().map(|r| r.underruns).unwrap_or(0)
    }

    /// Is the RNNoise state there (so that choosing the engine is heard at once, after its warm-up)?
    pub fn rnn_ready(&self) -> bool {
        self.rnn.is_some()
    }

    /// Does this cleaner take that state (its host rate, and it has none yet)? Checked before the audio thread takes it
    /// out of the inbox, so that a state of the wrong rate is never dropped there.
    pub fn accepts_rnn(&self, p: &PreparedRnn) -> bool {
        self.rnn.is_none() && (p.rate - self.sr).abs() < 0.5
    }

    /// Takes a state built elsewhere. Only moves a box: no allocation, no waiting.
    pub fn install_rnn(&mut self, p: PreparedRnn) -> bool {
        if self.accepts_rnn(&p) {
            self.rnn = Some(p.rnn);
            true
        } else {
            false
        }
    }

    /// The engine that is really in use: RNNoise only once its state is there.
    #[inline]
    fn rnn_sel(&self) -> bool {
        self.set.engine == Engine::Rnn && self.rnn.is_some()
    }

    #[cfg(test)]
    pub fn set_bypass_nn(&mut self, b: bool) {
        if let Some(r) = self.rnn.as_mut() {
            r.bypass = b;
        }
    }

    pub fn set_rate(&mut self, sr: f32) {
        let keep = (self.set, self.learned, self.noise.clone());
        *self = Cleaner::build(sr, self.lazy);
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

    fn classic_step(&mut self, xp: f32) -> f32 {
        let out = self.fifo[self.fi.min(HOP - 1)];
        self.fi += 1;
        self.inr[self.pos] = xp;
        self.pos = (self.pos + 1) % N;
        self.hopc += 1;
        if self.hopc == HOP {
            self.hopc = 0;
            self.frame();
            self.fi = 0;
        }
        out
    }

    fn classic_idle(&mut self) {
        self.fifo.iter_mut().for_each(|v| *v = 0.0);
        self.acc.iter_mut().for_each(|v| *v = 0.0);
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let dry = self.dry_d.process(x);
        let sel_r = self.rnn_sel();
        let learning = self.learn_left > 0;
        let busy = (self.set.on && self.set.wet > 0.0) || self.w > 0.001 || learning;
        // ---- which engines run, which is heard
        if busy {
            if sel_r && !self.run_r {
                self.run_r = true;
                self.warm_r = self.warm_len;
                if !self.run_c {
                    self.e = 1.0;
                    self.e_t = 1.0;
                }
            }
            if (!sel_r || learning) && !self.run_c {
                self.run_c = true;
                if self.run_r && !learning {
                    self.warm_c = self.warm_len;
                } else if !self.run_r {
                    self.warm_c = 0;
                    self.e = 0.0;
                    self.e_t = 0.0;
                }
            }
            if self.run_r && self.warm_r > 0 {
                self.warm_r -= 1;
            }
            if self.run_c && self.warm_c > 0 {
                self.warm_c -= 1;
            }
            if sel_r && self.run_r && self.warm_r == 0 {
                self.e_t = 1.0;
            }
            if !sel_r && self.run_c && self.warm_c == 0 {
                self.e_t = 0.0;
            }
            if !sel_r && self.e < 0.001 && self.e_t == 0.0 {
                self.run_r = false;
            }
            if sel_r && !learning && self.e > 0.999 && self.e_t == 1.0 && self.run_c {
                self.run_c = false;
                self.classic_idle();
            }
        } else {
            if self.run_c {
                self.classic_idle();
            }
            self.run_c = false;
            self.run_r = false;
        }
        let ready = if sel_r { self.run_r && self.warm_r == 0 } else { self.run_c && self.warm_c == 0 };
        let active = self.set.on && !self.set.ab && !learning && ready;
        let target = if active { self.set.wet.clamp(0.0, 1.0) } else { 0.0 };
        self.w = target + (self.w - target) * self.w_c;
        self.e = self.e_t + (self.e - self.e_t) * self.e_c;
        let xp = if busy { self.plo.process(x, if active { self.set.deplo } else { 0.0 }, self.sr) } else { x };
        let xpd = self.xp_d.process(xp);
        let c_in = if self.run_c { self.classic_step(xp) } else { 0.0 };
        let c_out = self.cpad.process(c_in);
        let nn_out = if self.run_r { self.rnn.as_mut().map(|r| r.process(xp)) } else { None };
        let r_out = if let Some(nn_raw) = nn_out {
            let nn = self.rpad.process(nn_raw);
            let p = self.set.purify.clamp(0.0, 1.0);
            let amt_t = 1.0 - (1.0 - p) * (1.0 - p);
            self.amt = amt_t + (self.amt - amt_t) * self.w_c;
            let mix = xpd + (nn - xpd) * self.amt;
            self.pin += (xpd * xpd - self.pin) * (1.0 - self.pow_c);
            self.pout += (mix * mix - self.pout) * (1.0 - self.pow_c);
            self.rc = self.rc.wrapping_add(1);
            if self.rc % 128 == 0 && sel_r {
                let rem = 10.0 * (self.pin.max(1e-12) / self.pout.max(1e-12)).log10();
                self.removed_db += (rem.max(0.0) - self.removed_db) * 0.2;
            }
            self.tail.process(mix, if active { self.set.derev } else { 0.0 })
        } else {
            0.0
        };
        let wet = if self.run_c && self.run_r {
            c_out + (r_out - c_out) * self.e
        } else if self.run_r {
            r_out
        } else {
            c_out
        };
        if !busy {
            self.removed_db *= 0.9995;
        }
        dry + (wet - dry) * self.w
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
        if !self.rnn_sel() {
            self.removed_db += (rem - self.removed_db) * 0.2;
        }
    }
}
