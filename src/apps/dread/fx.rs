//! DREAD's effects: grit (bit and rate crush), drive and fold at twice the sample rate, the sub-harmonic impact
//! enhancer, spectral freeze (an STFT with the magnitudes held and the phases re-rolled, so a sound can sustain for
//! ever), a wide ensemble, a tempo-synced multitap delay, a modulated 8-line hall, the "abyss" shimmer reverb with
//! freeze, and a look-ahead limiter. All buffers are sized in `new`; `tick` never allocates.
#![allow(dead_code)]

use super::dsp::*;
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Default)]
pub struct DcBlock {
    x1: f32,
    y1: f32,
}
impl DcBlock {
    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        let y = flush(x - self.x1 + 0.9975 * self.y1);
        self.x1 = x;
        self.y1 = y;
        y
    }
}

// ------------------------------------------------------------------ grit

#[derive(Clone, Copy, Default)]
pub struct Grit {
    hold: [f32; 2],
    cnt: f32,
}
impl Grit {
    /// `bits` 1..16, `rate` the hold factor in samples (1 = none), `mix` 0..1.
    #[inline]
    pub fn tick(&mut self, l: f32, r: f32, bits: f32, rate: f32, mix: f32) -> (f32, f32) {
        if mix <= 0.0001 {
            self.hold = [l, r];
            self.cnt = 0.0;
            return (l, r);
        }
        self.cnt += 1.0;
        if self.cnt >= rate {
            self.cnt -= rate;
            let q = (2.0f32).powf(bits.clamp(1.0, 16.0) - 1.0);
            self.hold = [(l * q).round() / q, (r * q).round() / q];
        }
        (l + (self.hold[0] - l) * mix, r + (self.hold[1] - r) * mix)
    }
}

// ------------------------------------------------------------------ drive and fold

pub struct DriveFold {
    os: [Os2; 2],
    dc: [DcBlock; 2],
}
impl DriveFold {
    pub fn new() -> DriveFold {
        DriveFold { os: [Os2::new(), Os2::new()], dc: [DcBlock::default(); 2] }
    }
    /// `drive` 0..1 saturation, `fold` 0..1 wavefolder.
    #[inline]
    pub fn tick(&mut self, l: f32, r: f32, drive: f32, fold: f32) -> (f32, f32) {
        let dg = 1.0 + drive * 9.0;
        let dinv = 1.0 / (1.0 + drive * 1.2);
        let fg = 1.0 + fold * 5.0;
        let fmix = fold.min(1.0);
        let f = |x: f32| {
            let s = tanh_fast(x * dg) * dinv;
            // sine fold: identical to the input for small signals, folds back over the top
            let fo = (s * fg * 0.5 * PI).sin() / fg.sqrt().max(1.0);
            s + (fo - s) * fmix
        };
        let a = self.os[0].process(l, f);
        let b = self.os[1].process(r, f);
        (self.dc[0].tick(a), self.dc[1].tick(b))
    }
}

// ------------------------------------------------------------------ impact (sub-harmonic)

/// An octave-down square from the zero crossings of the low band, smoothed to a round sub and scaled by the low
/// band's own envelope, so it follows the hits and is silent in the gaps.
#[derive(Clone, Copy, Default)]
pub struct Impact {
    split: [Svf; 2],
    sub: [Svf; 2],
    state: f32,
    prev: f32,
    env: f32,
}
impl Impact {
    pub fn tick(&mut self, l: f32, r: f32, amount: f32, c_low: &SvfCoef, c_sub: &SvfCoef, atk: f32, rel: f32) -> (f32, f32) {
        if amount <= 0.0001 {
            self.env *= 0.999;
            return (l, r);
        }
        let m = (l + r) * 0.5;
        let (low, _, _) = self.split[0].tick(m, c_low);
        let (low, _, _) = self.split[1].tick(low, c_low);
        let a = low.abs();
        self.env += (a - self.env) * if a > self.env { atk } else { rel };
        // hysteresis keeps noise around zero from toggling the divider
        if self.prev <= 0.0 && low > 0.004 {
            self.state = -self.state;
            if self.state == 0.0 {
                self.state = 1.0;
            }
            self.prev = low;
        } else if low < -0.004 {
            self.prev = low;
        }
        let (s1, _, _) = self.sub[0].tick(self.state, c_sub);
        let (s2, _, _) = self.sub[1].tick(s1, c_sub);
        let o = s2 * (self.env * 2.4).min(1.2) * amount * 1.4;
        (l + o, r + o)
    }
}

// ------------------------------------------------------------------ spectral freeze

const FN: usize = 1024;
const HOP: usize = 256;

struct SpecChan {
    ring: Vec<f32>,
    pos: usize,
    mag: Vec<f32>,
    acc: Vec<f32>,
    rd: usize,
    rng: Rng,
}

pub struct Freezer {
    fft: Fft,
    win: Vec<f32>,
    re: Vec<f32>,
    im: Vec<f32>,
    ch: [SpecChan; 2],
    count: usize,
    mix: f32,
    pub frozen: bool,
}

impl Freezer {
    pub fn new() -> Freezer {
        let mk = |seed: u32| SpecChan { ring: vec![0.0; FN], pos: 0, mag: vec![0.0; FN / 2 + 1], acc: vec![0.0; FN], rd: 0, rng: Rng::new(seed) };
        Freezer {
            fft: Fft::new(FN),
            win: (0..FN).map(|i| 0.5 - 0.5 * (TAU * i as f32 / FN as f32).cos()).collect(),
            re: vec![0.0; FN],
            im: vec![0.0; FN],
            ch: [mk(0x51), mk(0xA3)],
            count: 0,
            mix: 0.0,
            frozen: false,
        }
    }
    fn frame(&mut self, c: usize) {
        let live = !self.frozen;
        let s = &mut self.ch[c];
        for i in 0..FN {
            self.re[i] = s.ring[(s.pos + i) % FN] * self.win[i];
            self.im[i] = 0.0;
        }
        if live || s.mag.iter().all(|m| *m == 0.0) {
            self.fft.forward(&mut self.re, &mut self.im);
            for k in 0..=FN / 2 {
                let m = (self.re[k] * self.re[k] + self.im[k] * self.im[k]).sqrt();
                s.mag[k] = s.mag[k] * 0.4 + m * 0.6;
            }
        }
        for k in 0..=FN / 2 {
            let ph = if k == 0 || k == FN / 2 { 0.0 } else { s.rng.unit() * TAU };
            self.re[k] = s.mag[k] * ph.cos();
            self.im[k] = s.mag[k] * ph.sin();
        }
        for k in 1..FN / 2 {
            self.re[FN - k] = self.re[k];
            self.im[FN - k] = -self.im[k];
        }
        self.fft.inverse(&mut self.re, &mut self.im);
        let g = 1.3333 / FN as f32;
        for n in 0..FN {
            s.acc[(s.rd + n) % FN] += self.re[n] * self.win[n] * g;
        }
    }
    #[inline]
    pub fn tick(&mut self, l: f32, r: f32, freeze: bool, mix: f32) -> (f32, f32) {
        self.frozen = freeze;
        let target = if freeze { mix.max(0.0) } else { mix };
        self.mix += (target - self.mix) * 0.002;
        for (c, x) in [l, r].into_iter().enumerate() {
            let s = &mut self.ch[c];
            s.ring[s.pos] = x;
            s.pos = (s.pos + 1) % FN;
        }
        self.count += 1;
        let active = self.mix > 0.001 || freeze;
        if self.count >= HOP {
            self.count = 0;
            if active {
                self.frame(0);
                self.frame(1);
            }
        }
        let mut w = [0.0f32; 2];
        for c in 0..2 {
            let s = &mut self.ch[c];
            w[c] = s.acc[s.rd];
            s.acc[s.rd] = 0.0;
            s.rd = (s.rd + 1) % FN;
        }
        if !active {
            return (l, r);
        }
        let m = self.mix.clamp(0.0, 1.0);
        (l * (1.0 - m) + flush(w[0]) * m, r * (1.0 - m) + flush(w[1]) * m)
    }
}

// ------------------------------------------------------------------ ensemble

pub struct Ensemble {
    d: [Delay; 2],
    ph: f32,
    ph2: f32,
}
impl Ensemble {
    pub fn new() -> Ensemble {
        Ensemble { d: [Delay::new(4096), Delay::new(4096)], ph: 0.0, ph2: 0.0 }
    }
    /// `depth` 0..1 sets the modulation, `rate` in Hz, `mix` 0..1.
    #[inline]
    pub fn tick(&mut self, l: f32, r: f32, depth: f32, rate: f32, mix: f32, sr: f32) -> (f32, f32) {
        self.d[0].push(l);
        self.d[1].push(r);
        if mix <= 0.0001 {
            return (l, r);
        }
        self.ph = wrap1(self.ph + rate / sr);
        self.ph2 = wrap1(self.ph2 + rate * 3.7 / sr);
        let base = 0.016 * sr;
        let dep = (0.0035 + 0.006 * depth) * sr;
        let mut w = [0.0f32; 2];
        for c in 0..2 {
            let mut acc = 0.0;
            for j in 0..3 {
                let off = j as f32 / 3.0 + if c == 1 { 0.5 / 3.0 + 0.5 } else { 0.0 };
                let m = (TAU * (self.ph + off)).sin() * 0.8 + (TAU * (self.ph2 + off * 2.0)).sin() * 0.2;
                acc += self.d[c].read(base * (0.8 + 0.2 * j as f32) + dep * m);
            }
            w[c] = acc * 0.5774;
        }
        // the wet side is cross-fed a little so the image is wide but not hollow
        let (wl, wr) = (w[0] * 0.8 + w[1] * 0.2, w[1] * 0.8 + w[0] * 0.2);
        (l * (1.0 - mix * 0.45) + wl * mix * 0.9, r * (1.0 - mix * 0.45) + wr * mix * 0.9)
    }
}

// ------------------------------------------------------------------ multitap delay

pub struct MultiDelay {
    d: [Delay; 2],
    t: f32,
    lp: [f32; 2],
}
impl MultiDelay {
    pub const MAX_SECONDS: f32 = 3.9;
    pub fn new(sr: f32) -> MultiDelay {
        let n = (Self::MAX_SECONDS * sr.max(48_000.0)) as usize + 8;
        MultiDelay { d: [Delay::new(n), Delay::new(n)], t: 0.3 * sr, lp: [0.0; 2] }
    }
    pub fn clear(&mut self) {
        self.d[0].clear();
        self.d[1].clear();
        self.lp = [0.0; 2];
    }
    /// Four taps at 1, 2, 3 and 4 times `time` seconds, alternating sides; the first tap feeds back to the other side.
    #[inline]
    pub fn tick(&mut self, l: f32, r: f32, time: f32, fb: f32, tone_a: f32, spread: f32, sr: f32) -> (f32, f32) {
        let cap = (self.d[0].len() - 4) as f32;
        let target = (time * sr).clamp(8.0, cap / 4.0);
        self.t += (target - self.t) * 0.0006;
        const G: [f32; 4] = [1.0, 0.72, 0.52, 0.38];
        let mut tl = [0.0f32; 4];
        let mut tr = [0.0f32; 4];
        for j in 0..4 {
            let dd = (self.t * (j + 1) as f32).min(cap);
            tl[j] = self.d[0].read(dd);
            tr[j] = self.d[1].read(dd);
        }
        let mut wl = 0.0;
        let mut wr = 0.0;
        for j in 0..4 {
            let s = spread * (j % 2) as f32;
            wl += G[j] * (tl[j] * (1.0 - s) + tr[j] * s) * if j % 2 == 0 { 1.0 } else { 0.8 };
            wr += G[j] * (tr[j] * (1.0 - s) + tl[j] * s) * if j % 2 == 0 { 0.8 } else { 1.0 };
        }
        let fl = self.lp[0] + (tr[0] - self.lp[0]) * tone_a;
        let fr = self.lp[1] + (tl[0] - self.lp[1]) * tone_a;
        self.lp = [flush(fl), flush(fr)];
        self.d[0].push(flush(tanh_fast(l + self.lp[0] * fb)));
        self.d[1].push(flush(tanh_fast(r + self.lp[1] * fb)));
        (wl * 0.5, wr * 0.5)
    }
}

// ------------------------------------------------------------------ hall

const HALL_LEN: [f32; 8] = [1117.0, 1423.0, 1801.0, 2203.0, 2659.0, 3109.0, 3593.0, 4093.0];
const SGN_A: [f32; 8] = [1.0, -1.0, 1.0, -1.0, 1.0, -1.0, 1.0, -1.0];
const SGN_B: [f32; 8] = [1.0, 1.0, -1.0, -1.0, 1.0, 1.0, -1.0, -1.0];

#[inline]
fn walsh8(t: &mut [f32; 8]) {
    let mut h = 1;
    while h < 8 {
        let mut i = 0;
        while i < 8 {
            for j in i..i + h {
                let (a, b) = (t[j], t[j + h]);
                t[j] = a + b;
                t[j + h] = a - b;
            }
            i += h * 2;
        }
        h *= 2;
    }
}

#[derive(Clone, Copy)]
pub struct HallCtl {
    /// 0..1
    pub size: f32,
    pub decay_s: f32,
    /// 0..1, more is darker
    pub damp: f32,
    pub pre_s: f32,
    pub freeze: bool,
}

pub struct Hall {
    lines: [Delay; 8],
    lp: [f32; 8],
    gain: [f32; 8],
    scale: f32,
    damp_a: f32,
    ph: [f32; 8],
    inc: [f32; 8],
    ap: [Allpass; 4],
    pre: Delay,
    pd: f32,
    inj: f32,
    sr: f32,
}
impl Hall {
    pub fn new(sr: f32) -> Hall {
        Hall {
            lines: std::array::from_fn(|_| Delay::new(16384)),
            lp: [0.0; 8],
            gain: [0.9; 8],
            scale: 1.0,
            damp_a: 0.5,
            ph: std::array::from_fn(|i| i as f32 / 8.0),
            inc: std::array::from_fn(|i| (0.07 + 0.043 * i as f32) / sr),
            ap: [Allpass::new(142, 0.6), Allpass::new(107, 0.6), Allpass::new(379, 0.6), Allpass::new(277, 0.6)],
            pre: Delay::new((0.25 * sr.max(48_000.0)) as usize),
            pd: 1.0,
            inj: 1.0,
            sr,
        }
    }
    pub fn set_sr(&mut self, sr: f32) {
        self.sr = sr;
        self.inc = std::array::from_fn(|i| (0.07 + 0.043 * i as f32) / sr);
    }
    pub fn clear(&mut self) {
        for l in self.lines.iter_mut() {
            l.clear();
        }
        self.lp = [0.0; 8];
        self.pre.clear();
    }
    /// Control-rate update.
    pub fn update(&mut self, c: &HallCtl) {
        self.scale = 0.4 + 2.6 * c.size.clamp(0.0, 1.0);
        let rt = c.decay_s.clamp(0.2, 120.0);
        for i in 0..8 {
            let secs = HALL_LEN[i] * self.scale / self.sr;
            self.gain[i] = if c.freeze { 0.99996 } else { 10f32.powf(-3.0 * secs / rt).min(0.9998) };
        }
        self.damp_a = if c.freeze { 1.0 } else { (1.0 - 0.93 * c.damp.clamp(0.0, 1.0)).clamp(0.05, 1.0) };
        self.pd = (c.pre_s * self.sr).clamp(1.0, self.pre.len() as f32 - 4.0);
        self.inj += ((if c.freeze { 0.0 } else { 1.0 }) - self.inj) * 0.05;
    }
    #[inline]
    pub fn tick(&mut self, l: f32, r: f32) -> (f32, f32) {
        let x = (l + r) * 0.5 * self.inj;
        self.pre.push(x);
        let mut s = self.pre.read(self.pd);
        for a in self.ap.iter_mut() {
            s = a.tick(s);
        }
        let mut t = [0.0f32; 8];
        for i in 0..8 {
            self.ph[i] += self.inc[i];
            if self.ph[i] >= 1.0 {
                self.ph[i] -= 1.0;
            }
            let d = HALL_LEN[i] * self.scale + (TAU * self.ph[i]).sin() * 0.0009 * self.sr;
            let v = self.lines[i].read(d);
            self.lp[i] = flush(self.lp[i] + (v - self.lp[i]) * self.damp_a);
            t[i] = self.lp[i];
        }
        let (mut ol, mut or) = (0.0, 0.0);
        for i in 0..8 {
            ol += t[i] * SGN_A[i];
            or += t[i] * SGN_B[i];
        }
        walsh8(&mut t);
        for i in 0..8 {
            let v = t[i] * 0.353_553 * self.gain[i] + s * if i % 2 == 0 { 0.5 } else { -0.5 } * if i < 4 { 1.0 } else { 0.7 };
            self.lines[i].push(flush(v));
        }
        (ol * 0.42, or * 0.42)
    }
}

// ------------------------------------------------------------------ pitch shifter (for the shimmer)

pub struct PitchShift {
    buf: Delay,
    ph: f32,
    win: f32,
}
impl PitchShift {
    pub fn new() -> PitchShift {
        PitchShift { buf: Delay::new(8192), ph: 0.0, win: 3072.0 }
    }
    /// Two read heads sliding across a window, cross-faded with a raised cosine.
    #[inline]
    pub fn tick(&mut self, x: f32, ratio: f32) -> f32 {
        self.buf.push(x);
        self.ph = (self.ph + (1.0 - ratio) / self.win).rem_euclid(1.0);
        let p2 = wrap1(self.ph + 0.5);
        let w1 = 0.5 - 0.5 * (TAU * self.ph).cos();
        let a = self.buf.read(self.ph * self.win + 2.0);
        let b = self.buf.read(p2 * self.win + 2.0);
        a * w1 + b * (1.0 - w1)
    }
}

// ------------------------------------------------------------------ abyss (shimmer reverb)

const ABY_LEN: [f32; 4] = [3911.0, 4999.0, 6247.0, 7681.0];

#[derive(Clone, Copy)]
pub struct AbyssCtl {
    pub decay_s: f32,
    pub shimmer: f32,
    /// pitch ratio of the shimmer voice
    pub ratio: f32,
    pub freeze: bool,
}

pub struct Abyss {
    lines: [Delay; 4],
    lp: [f32; 4],
    gain: [f32; 4],
    ap: [Allpass; 2],
    ps: PitchShift,
    ph: [f32; 4],
    inc: [f32; 4],
    shimmer: f32,
    ratio: f32,
    inj: f32,
    damp_a: f32,
    sr: f32,
}
impl Abyss {
    pub fn new(sr: f32) -> Abyss {
        Abyss {
            lines: std::array::from_fn(|_| Delay::new(16384)),
            lp: [0.0; 4],
            gain: [0.9; 4],
            ap: [Allpass::new(211, 0.6), Allpass::new(331, 0.6)],
            ps: PitchShift::new(),
            ph: [0.0, 0.25, 0.5, 0.75],
            inc: std::array::from_fn(|i| (0.05 + 0.031 * i as f32) / sr),
            shimmer: 0.0,
            ratio: 2.0,
            inj: 1.0,
            damp_a: 0.6,
            sr,
        }
    }
    pub fn set_sr(&mut self, sr: f32) {
        self.sr = sr;
        self.inc = std::array::from_fn(|i| (0.05 + 0.031 * i as f32) / sr);
    }
    pub fn clear(&mut self) {
        for l in self.lines.iter_mut() {
            l.clear();
        }
        self.lp = [0.0; 4];
    }
    pub fn update(&mut self, c: &AbyssCtl) {
        let rt = c.decay_s.clamp(0.5, 180.0);
        for i in 0..4 {
            let secs = ABY_LEN[i] * 1.3 / self.sr;
            self.gain[i] = if c.freeze { 0.99997 } else { 10f32.powf(-3.0 * secs / rt).min(0.9999) };
        }
        self.damp_a = if c.freeze { 0.9 } else { 0.55 };
        self.shimmer = c.shimmer.clamp(0.0, 0.9);
        self.ratio = c.ratio;
        self.inj += ((if c.freeze { 0.0 } else { 1.0 }) - self.inj) * 0.05;
    }
    #[inline]
    pub fn tick(&mut self, l: f32, r: f32) -> (f32, f32) {
        let x = (l + r) * 0.5 * self.inj;
        let s0 = self.ap[0].tick(x);
        let s = self.ap[1].tick(s0);
        let mut t = [0.0f32; 4];
        for i in 0..4 {
            self.ph[i] += self.inc[i];
            if self.ph[i] >= 1.0 {
                self.ph[i] -= 1.0;
            }
            let d = ABY_LEN[i] * 1.3 + (TAU * self.ph[i]).sin() * 0.0012 * self.sr;
            let v = self.lines[i].read(d);
            self.lp[i] = flush(self.lp[i] + (v - self.lp[i]) * self.damp_a);
            t[i] = self.lp[i];
        }
        let (ol, or) = ((t[0] - t[1] + t[2] - t[3]) * 0.5, (t[0] + t[1] - t[2] - t[3]) * 0.5);
        let loop_sum = (t[0] + t[1] + t[2] + t[3]) * 0.5;
        let sh = flush(self.ps.tick(loop_sum, self.ratio)) * self.shimmer;
        let a = (t[0] + t[1]) * 0.5;
        let b = (t[0] - t[1]) * 0.5;
        let c = (t[2] + t[3]) * 0.5;
        let d = (t[2] - t[3]) * 0.5;
        let m = [a + c, b + d, a - c, b - d];
        const SG: [f32; 4] = [1.0, -1.0, 1.0, -1.0];
        for i in 0..4 {
            let v = m[i] * 0.7071 * self.gain[i] + s * SG[i] * 0.45 + sh * SG[(i + 1) % 4] * 0.6;
            self.lines[i].push(flush(tanh_fast(v)));
        }
        ((ol * 0.5 + sh * 0.5) * 0.9, (or * 0.5 + sh * 0.5) * 0.9)
    }
}

// ------------------------------------------------------------------ limiter

const LA: usize = 64;
const LA_AVG: usize = 32;

pub struct Limiter {
    dl: [f32; LA],
    dr: [f32; LA],
    tg: [f32; LA],
    mv: [f32; LA_AVG],
    sum: f32,
    i: usize,
    j: usize,
    g: f32,
    pub reduction: f32,
}
impl Limiter {
    pub fn new() -> Limiter {
        Limiter { dl: [0.0; LA], dr: [0.0; LA], tg: [1.0; LA], mv: [1.0; LA_AVG], sum: LA_AVG as f32, i: 0, j: 0, g: 1.0, reduction: 1.0 }
    }
    #[inline]
    pub fn tick(&mut self, l: f32, r: f32, ceil: f32, rel_step: f32) -> (f32, f32) {
        let (l, r) = if l.is_finite() && r.is_finite() { (l, r) } else { (0.0, 0.0) };
        let pk = l.abs().max(r.abs());
        self.tg[self.i] = if pk > ceil { ceil / pk } else { 1.0 };
        let mut mn = 1.0f32;
        for v in self.tg.iter() {
            mn = mn.min(*v);
        }
        self.sum += mn - self.mv[self.j];
        self.mv[self.j] = mn;
        self.j = (self.j + 1) % LA_AVG;
        if self.j == 0 {
            // the running sum is re-added from scratch once a lap so rounding can never accumulate
            self.sum = self.mv.iter().sum();
        }
        let mut g = (self.sum / LA_AVG as f32).min(1.0);
        if g > self.g {
            g = g.min(self.g + rel_step);
        }
        self.g = g;
        self.reduction = g;
        let (ol, or) = (self.dl[self.i], self.dr[self.i]);
        self.dl[self.i] = l;
        self.dr[self.i] = r;
        self.i = (self.i + 1) % LA;
        ((ol * g).clamp(-ceil, ceil), (or * g).clamp(-ceil, ceil))
    }
}
