//! DREAD's DSP building blocks. Everything here is plain `std` (no crate types) so it can be tested in isolation, and
//! nothing allocates after construction: every delay line, table and FFT plan is sized in `new`.
//!
//! * `Tables`: a bank of 16 generated wavetable frames, each stored as 19 half-octave band-limited mips (the harmonics
//!   above the mip's limit are simply not in it), so a note reads the mip that keeps its highest partial under Nyquist.
//!   The frames are additive recipes written for this project (no sampled or third-party content).
//! * `Fft`: radix-2 complex FFT (tables, spectral freeze, the visualiser spectrum).
//! * `Env`, `Lfo`, `Evolve`: modulators, with envelope times up to two minutes.
//! * `Svf`, `Ladder`, `Formant`: filters (the ladder is a zero-delay-feedback four-pole with a saturating input).
#![allow(dead_code)]

use std::f32::consts::{PI, TAU};
use std::sync::OnceLock;

#[inline]
pub fn flush(x: f32) -> f32 {
    // denormals, NaN and infinities all collapse to zero: a feedback path can never carry them
    if x.abs() > 1e-18 && x.is_finite() {
        x
    } else {
        0.0
    }
}

#[inline]
pub fn tanh_fast(x: f32) -> f32 {
    let x = x.clamp(-3.0, 3.0);
    x * (27.0 + x * x) / (27.0 + 9.0 * x * x)
}

#[inline]
pub fn hash32(n: u32) -> u32 {
    let mut x = n.wrapping_mul(0x9E37_79B1) ^ 0x85EB_CA6B;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297A_2D39);
    x ^ (x >> 15)
}

#[derive(Clone)]
pub struct Rng(pub u32);
impl Rng {
    pub fn new(seed: u32) -> Rng {
        Rng(hash32(seed).max(1))
    }
    #[inline]
    pub fn next(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }
    /// 0..1
    #[inline]
    pub fn unit(&mut self) -> f32 {
        (self.next() >> 8) as f32 * (1.0 / 16_777_216.0)
    }
    /// -1..1
    #[inline]
    pub fn bi(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }
}

// ------------------------------------------------------------------ FFT

pub struct Fft {
    pub n: usize,
    wr: Vec<f32>,
    wi: Vec<f32>,
    rev: Vec<u32>,
}

impl Fft {
    pub fn new(n: usize) -> Fft {
        assert!(n.is_power_of_two() && n >= 4);
        let bits = n.trailing_zeros();
        let wr = (0..n / 2).map(|k| (TAU * k as f32 / n as f32).cos()).collect();
        let wi = (0..n / 2).map(|k| -(TAU * k as f32 / n as f32).sin()).collect();
        let rev = (0..n as u32).map(|i| i.reverse_bits() >> (32 - bits)).collect();
        Fft { n, wr, wi, rev }
    }
    /// In place, unnormalised: X[k] = sum x[n] e^{-i 2 pi k n / N}.
    pub fn forward(&self, re: &mut [f32], im: &mut [f32]) {
        let n = self.n;
        for i in 0..n {
            let j = self.rev[i] as usize;
            if j > i {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut len = 2;
        while len <= n {
            let half = len / 2;
            let step = n / len;
            let mut i = 0;
            while i < n {
                for k in 0..half {
                    let (wr, wi) = (self.wr[k * step], self.wi[k * step]);
                    let (a, b) = (i + k, i + k + half);
                    let tr = re[b] * wr - im[b] * wi;
                    let ti = re[b] * wi + im[b] * wr;
                    re[b] = re[a] - tr;
                    im[b] = im[a] - ti;
                    re[a] += tr;
                    im[a] += ti;
                }
                i += len;
            }
            len <<= 1;
        }
    }
    /// Unnormalised inverse (swap trick: IDFT(x) = swap(DFT(swap(x)))).
    pub fn inverse(&self, re: &mut [f32], im: &mut [f32]) {
        self.forward(im, re);
    }
}

// ------------------------------------------------------------------ wavetables

pub const TW: usize = 2048;
pub const NFRAMES: usize = 16;
pub const NMIP: usize = 19;
const HMAX0: f32 = 512.0;
pub const FRAME_NAMES: [&str; NFRAMES] = ["RAMP", "HOLLOW", "SOFT", "NARROW", "REED", "BRASS", "GLASS", "BELL", "AH", "OO", "DARK", "SPIKE", "METAL", "GRAIN", "VOICE", "COMB"];
/// Frame index of the saw (ramp) used by the SAW and PULSE waves, and of the voice-like frame used by the choir bank.
pub const FRAME_SAW: usize = 0;
pub const FRAME_VOICE: usize = 14;

pub fn mip_hmax(m: usize) -> usize {
    ((HMAX0 * 2f32.powf(-(m as f32) / 2.0)).floor() as usize).max(1)
}

/// The mip that keeps every partial of a note whose highest oscillator runs at `f` Hz below Nyquist.
#[inline]
pub fn mip_for(f: f32, sr: f32) -> usize {
    let allowed = (0.5 * sr / f.max(1.0)).floor().max(1.0);
    if allowed >= HMAX0 {
        return 0;
    }
    ((2.0 * (HMAX0 / allowed).log2()).ceil() as usize).min(NMIP - 1)
}

/// Harmonic `h` (1-based) of frame `f`: (amplitude, phase of a sine).
fn spec(f: usize, h: usize) -> (f32, f32) {
    let hf = h as f32;
    let rnd = |salt: u32| (hash32((h as u32).wrapping_mul(7919).wrapping_add((f as u32).wrapping_mul(104_729)).wrapping_add(salt)) >> 8) as f32 / 16_777_216.0;
    let odd = h % 2 == 1;
    let bump = |c: f32, w: f32| (-((hf - c) / w).powi(2)).exp();
    match f {
        0 => (1.0 / hf, 0.0),
        1 => (if odd { 1.0 / hf } else { 0.0 }, 0.0),
        2 => (if odd { 1.0 / (hf * hf) } else { 0.0 }, if (h / 2) % 2 == 0 { 0.0 } else { PI }),
        3 => {
            let s = (hf * PI * 0.2).sin();
            (s.abs() / hf, PI / 2.0 - hf * PI * 0.2 + if s < 0.0 { PI } else { 0.0 })
        }
        4 => (if h % 4 == 0 { 0.0 } else { 1.0 / hf.powf(0.9) } * (1.0 + 0.8 * bump(5.0, 2.0)), 0.0),
        5 => (hf.powf(-0.55) * (0.3 + bump(4.0, 2.5) + 0.5 * bump(9.0, 3.0)), 0.0),
        6 => (if odd { 0.8 / hf } else { 0.0 } + 0.6 * bump(10.0, 2.0) + 0.3 * bump(17.0, 2.0), rnd(1) * TAU),
        7 => {
            let on = matches!(h, 1 | 2 | 3 | 5 | 6 | 9 | 11 | 14 | 19 | 23);
            (if on { 1.0 / hf.sqrt() } else { 0.02 / hf }, 0.0)
        }
        8 => (hf.powf(-0.7) * (0.25 + 1.4 * bump(3.0, 1.2) + 0.9 * bump(7.0, 1.6) + 0.4 * bump(14.0, 2.5)), 0.0),
        9 => (hf.powf(-0.9) * (0.1 + 1.6 * bump(2.0, 0.9) + 0.5 * bump(5.0, 1.4)), 0.0),
        10 => (1.0 / (hf * hf) * (1.0 + 2.5 * bump(2.0, 0.6)), 0.0),
        11 => (if h <= 96 { 1.0 / hf.sqrt() } else { 0.0 }, 0.0),
        12 => (if h <= 160 { (0.3 + 0.7 * rnd(2)) / hf.sqrt() * if rnd(3) < 0.55 { 1.0 } else { 0.15 } } else { 0.0 }, rnd(4) * TAU),
        13 => (if h <= 200 { (0.2 + 0.8 * rnd(5)) / hf.powf(0.8) } else { 0.0 }, rnd(6) * TAU),
        14 => (hf.powf(-0.8) * (0.4 + 1.2 * bump(5.0, 2.0) + 0.9 * bump(11.0, 3.0) + 0.5 * bump(19.0, 4.0)), rnd(7) * 0.5),
        _ => (if h % 3 == 1 { 1.0 / hf.sqrt() } else { 0.05 / hf }, 0.0),
    }
}

pub struct Tables {
    /// frame-major, then mip, each TW+1 samples (one guard sample so the linear read needs no wrap)
    pub wave: Vec<f32>,
    pub sine: Vec<f32>,
}

impl Tables {
    fn build() -> Tables {
        let fft = Fft::new(TW);
        let mut wave = vec![0.0f32; NFRAMES * NMIP * (TW + 1)];
        let (mut re, mut im) = (vec![0.0f32; TW], vec![0.0f32; TW]);
        for f in 0..NFRAMES {
            let mut scale = 1.0;
            for m in 0..NMIP {
                re.fill(0.0);
                im.fill(0.0);
                for h in 1..=mip_hmax(m).min(TW / 2 - 1) {
                    let (a, p) = spec(f, h);
                    re[h] = a * p.cos();
                    im[h] = a * p.sin();
                }
                fft.inverse(&mut re, &mut im);
                if m == 0 {
                    let rms = (im.iter().map(|x| x * x).sum::<f32>() / TW as f32).sqrt().max(1e-6);
                    scale = 0.3 / rms;
                }
                let base = (f * NMIP + m) * (TW + 1);
                for i in 0..TW {
                    wave[base + i] = im[i] * scale;
                }
                wave[base + TW] = wave[base];
            }
        }
        let sine = (0..=TW).map(|i| (TAU * i as f32 / TW as f32).sin()).collect();
        Tables { wave, sine }
    }
    #[inline]
    pub fn base(frame: usize, mip: usize) -> usize {
        (frame * NMIP + mip) * (TW + 1)
    }
    /// One frame read at `phase` (0..1, may sit at 1.0 after rounding).
    #[inline]
    pub fn read(&self, base: usize, phase: f32) -> f32 {
        let p = phase * TW as f32;
        let i = (p as usize).min(TW - 1);
        let fr = p - i as f32;
        let a = self.wave[base + i];
        let b = self.wave[base + i + 1];
        a + (b - a) * fr
    }
    #[inline]
    pub fn sin(&self, phase: f32) -> f32 {
        let p = phase * TW as f32;
        let i = (p as usize).min(TW - 1);
        let fr = p - i as f32;
        let a = self.sine[i];
        a + (self.sine[i + 1] - a) * fr
    }
}

static TABLES: OnceLock<Tables> = OnceLock::new();
/// The shared bank. The first call builds it (about 50 ms): the engine's constructor calls it on the UI thread.
pub fn tables() -> &'static Tables {
    TABLES.get_or_init(Tables::build)
}

#[inline]
pub fn wrap1(p: f32) -> f32 {
    p - p.floor()
}

// ------------------------------------------------------------------ envelope / lfo / evolve

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    Idle,
    Attack,
    Decay,
    Sustain,
    Release,
}

#[derive(Clone, Copy)]
pub struct Env {
    pub stage: Stage,
    pub level: f32,
    /// a one-shot decays to zero whatever the sustain says (impact hits)
    pub one_shot: bool,
}

impl Env {
    pub fn new() -> Env {
        Env { stage: Stage::Idle, level: 0.0, one_shot: false }
    }
    /// The level carries on from where it is, so a retrigger never clicks.
    pub fn gate_on(&mut self, one_shot: bool) {
        self.stage = Stage::Attack;
        self.one_shot = one_shot;
    }
    pub fn gate_off(&mut self) {
        if self.stage != Stage::Idle {
            self.stage = Stage::Release;
        }
    }
    pub fn kill(&mut self) {
        self.stage = Stage::Idle;
        self.level = 0.0;
    }
    pub fn active(&self) -> bool {
        self.stage != Stage::Idle
    }
    /// One control step of `dt` seconds with times in seconds. Attack is linear, decay and release are exponential
    /// (the release falls 60 dB in `r` seconds).
    pub fn step(&mut self, dt: f32, a: f32, d: f32, s: f32, r: f32) -> f32 {
        match self.stage {
            Stage::Idle => {}
            Stage::Attack => {
                self.level += dt / a.max(1e-4);
                if self.level >= 1.0 {
                    self.level = 1.0;
                    self.stage = Stage::Decay;
                }
            }
            Stage::Decay => {
                let target = if self.one_shot { 0.0 } else { s };
                let c = (-dt * 4.6 / d.max(1e-3)).exp();
                self.level = target + (self.level - target) * c;
                if self.one_shot {
                    if self.level < 1e-4 {
                        self.kill();
                    }
                } else if (self.level - s).abs() < 1e-4 {
                    self.level = s;
                    self.stage = Stage::Sustain;
                }
            }
            Stage::Sustain => self.level = s,
            Stage::Release => {
                self.level *= (-dt * 6.9 / r.max(1e-3)).exp();
                if self.level < 1e-5 {
                    self.kill();
                }
            }
        }
        self.level
    }
}

#[derive(Clone)]
pub struct Lfo {
    pub ph: f32,
    prev: f32,
    cur: f32,
    rng: Rng,
}

impl Lfo {
    pub fn new(seed: u32) -> Lfo {
        let mut rng = Rng::new(seed);
        let (prev, cur) = (rng.bi(), rng.bi());
        Lfo { ph: rng.unit(), prev, cur, rng }
    }
    pub fn reset(&mut self, ph: f32) {
        self.ph = ph;
    }
    /// shape: 0 sine, 1 triangle, 2 saw, 3 square, 4 sample and hold, 5 smooth random. Output -1..1.
    pub fn step(&mut self, rate: f32, shape: usize, dt: f32) -> f32 {
        self.ph += rate * dt;
        if self.ph >= 1.0 {
            self.ph -= self.ph.floor();
            self.prev = self.cur;
            self.cur = self.rng.bi();
        }
        let p = self.ph;
        match shape {
            0 => (TAU * p).sin(),
            1 => 4.0 * (p - 0.5).abs() - 1.0,
            2 => 2.0 * p - 1.0,
            3 => {
                if p < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            4 => self.cur,
            _ => {
                let t = 0.5 - 0.5 * (PI * p).cos();
                self.prev + (self.cur - self.prev) * t
            }
        }
    }
}

/// A slow random walk: a new target every 1/rate seconds, approached along a smooth curve.
#[derive(Clone)]
pub struct Evolve {
    pub value: f32,
    from: f32,
    to: f32,
    t: f32,
    rng: Rng,
}

impl Evolve {
    pub fn new(seed: u32) -> Evolve {
        let mut rng = Rng::new(seed);
        let (from, to) = (rng.bi(), rng.bi());
        Evolve { value: from, from, to, t: 0.0, rng }
    }
    pub fn step(&mut self, rate: f32, dt: f32) -> f32 {
        self.t += rate * dt;
        if self.t >= 1.0 {
            self.t -= self.t.floor();
            self.from = self.to;
            self.to = self.rng.bi();
        }
        let k = 0.5 - 0.5 * (PI * self.t).cos();
        self.value = self.from + (self.to - self.from) * k;
        self.value
    }
}

// ------------------------------------------------------------------ filters

#[derive(Clone, Copy, Default)]
pub struct SvfCoef {
    pub a1: f32,
    pub a2: f32,
    pub a3: f32,
    pub k: f32,
}

impl SvfCoef {
    pub fn new(freq: f32, q: f32, sr: f32) -> SvfCoef {
        let g = (PI * freq.clamp(10.0, sr * 0.45) / sr).tan();
        let k = 1.0 / q.max(0.3);
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        SvfCoef { a1, a2, a3: g * a2, k }
    }
}

/// Zero-delay-feedback state-variable filter (trapezoidal integrators).
#[derive(Clone, Copy, Default)]
pub struct Svf {
    s1: f32,
    s2: f32,
}

impl Svf {
    /// (low, band, high)
    #[inline]
    pub fn tick(&mut self, x: f32, c: &SvfCoef) -> (f32, f32, f32) {
        let v3 = x - self.s2;
        let v1 = c.a1 * self.s1 + c.a2 * v3;
        let v2 = self.s2 + c.a2 * self.s1 + c.a3 * v3;
        self.s1 = flush(2.0 * v1 - self.s1);
        self.s2 = flush(2.0 * v2 - self.s2);
        (v2, v1, x - c.k * v1 - v2)
    }
    pub fn reset(&mut self) {
        *self = Svf::default();
    }
}

#[derive(Clone, Copy, Default)]
pub struct LadderCoef {
    pub gg: f32,
    pub inv: f32,
    pub k: f32,
    pub norm: f32,
    pub drive: f32,
    pub inv_drive: f32,
    pub makeup: f32,
}

impl LadderCoef {
    /// `res` 0..1 (1 is just past self-oscillation), `drive` 0..1.
    pub fn new(freq: f32, res: f32, drive: f32, sr: f32) -> LadderCoef {
        let g = (PI * freq.clamp(10.0, sr * 0.45) / sr).tan();
        let gg = g / (1.0 + g);
        let k = res.clamp(0.0, 1.0) * 4.05;
        let d = 1.0 + drive.clamp(0.0, 1.0) * 5.0;
        LadderCoef { gg, inv: 1.0 / (1.0 + g), k, norm: 1.0 / (1.0 + k * gg * gg * gg * gg), drive: d, inv_drive: 1.0 / d, makeup: (1.0 + k).powf(0.65) }
    }
}

/// Four-pole ladder (Zavalishin's zero-delay-feedback form) with a saturating input, and four output taps mixed
/// into LP24, LP12, BP, HP and notch.
#[derive(Clone, Copy, Default)]
pub struct Ladder {
    z: [f32; 4],
}

pub const FILTER_MODES: [&str; 5] = ["LP24", "LP12", "BP", "HP", "NOTCH"];

impl Ladder {
    #[inline]
    pub fn tick(&mut self, x: f32, c: &LadderCoef, mode: usize) -> f32 {
        let g = c.gg;
        let s = (g * g * g * self.z[0] + g * g * self.z[1] + g * self.z[2] + self.z[3]) * c.inv;
        let u = (x - c.k * s) * c.norm;
        let u = tanh_fast(u * c.drive) * c.inv_drive;
        let v = (u - self.z[0]) * g;
        let y1 = v + self.z[0];
        self.z[0] = flush(y1 + v);
        let v = (y1 - self.z[1]) * g;
        let y2 = v + self.z[1];
        self.z[1] = flush(y2 + v);
        let v = (y2 - self.z[2]) * g;
        let y3 = v + self.z[2];
        self.z[2] = flush(y3 + v);
        let v = (y3 - self.z[3]) * g;
        let y4 = v + self.z[3];
        self.z[3] = flush(y4 + v);
        let y = match mode {
            0 => y4,
            1 => y2,
            2 => (y2 - y4) * 2.0,
            3 => u - 4.0 * y1 + 6.0 * y2 - 4.0 * y3 + y4,
            _ => u - 2.0 * y1 + 2.0 * y2,
        };
        y * c.makeup
    }
    pub fn reset(&mut self) {
        self.z = [0.0; 4];
    }
}

/// Vowel formants (frequency of the first three resonances in Hz, adult male speech averages), A E I O U.
pub const VOWELS: [[f32; 3]; 5] = [[730.0, 1090.0, 2440.0], [530.0, 1840.0, 2480.0], [270.0, 2290.0, 3010.0], [570.0, 840.0, 2410.0], [300.0, 870.0, 2240.0]];
pub const FORMANT_GAIN: [f32; 3] = [1.0, 0.55, 0.3];
pub const FORMANT_Q: [f32; 3] = [7.0, 9.0, 11.0];

/// Formant frequencies for a vowel position 0..1 across A E I O U, scaled by `shift` (1.0 = unchanged).
pub fn vowel_freqs(pos: f32, shift: f32) -> [f32; 3] {
    let p = pos.clamp(0.0, 1.0) * 4.0;
    let i = (p as usize).min(3);
    let t = p - i as f32;
    let mut out = [0.0; 3];
    for k in 0..3 {
        out[k] = (VOWELS[i][k] + (VOWELS[i + 1][k] - VOWELS[i][k]) * t) * shift;
    }
    out
}

#[derive(Clone, Copy, Default)]
pub struct Formant {
    f: [Svf; 3],
}

#[derive(Clone, Copy, Default)]
pub struct FormantCoef {
    c: [SvfCoef; 3],
}

impl FormantCoef {
    pub fn new(pos: f32, shift: f32, q_scale: f32, sr: f32) -> FormantCoef {
        let fr = vowel_freqs(pos, shift);
        let mut c = [SvfCoef::default(); 3];
        for k in 0..3 {
            c[k] = SvfCoef::new(fr[k], FORMANT_Q[k] * q_scale, sr);
        }
        FormantCoef { c }
    }
}

impl Formant {
    #[inline]
    pub fn tick(&mut self, x: f32, c: &FormantCoef) -> f32 {
        let mut y = 0.0;
        for k in 0..3 {
            let (_, bp, _) = self.f[k].tick(x, &c.c[k]);
            y += bp * FORMANT_GAIN[k];
        }
        y * 1.6
    }
    pub fn reset(&mut self) {
        *self = Formant::default();
    }
}

// ------------------------------------------------------------------ delay lines

#[derive(Clone)]
pub struct Delay {
    buf: Vec<f32>,
    w: usize,
    mask: usize,
}

impl Delay {
    pub fn new(min_len: usize) -> Delay {
        let n = min_len.next_power_of_two().max(8);
        Delay { buf: vec![0.0; n], w: 0, mask: n - 1 }
    }
    pub fn len(&self) -> usize {
        self.buf.len()
    }
    pub fn clear(&mut self) {
        self.buf.fill(0.0);
    }
    #[inline]
    pub fn push(&mut self, x: f32) {
        self.buf[self.w] = x;
        self.w = (self.w + 1) & self.mask;
    }
    /// `d` samples back (d >= 1 is the newest sample), linear interpolation. Clamped to the line.
    #[inline]
    pub fn read(&self, d: f32) -> f32 {
        let d = d.clamp(1.0, (self.mask - 1) as f32);
        let di = d as usize;
        let fr = d - di as f32;
        let a = self.buf[self.w.wrapping_sub(di) & self.mask];
        let b = self.buf[self.w.wrapping_sub(di + 1) & self.mask];
        a + (b - a) * fr
    }
    #[inline]
    pub fn tap(&self, d: usize) -> f32 {
        self.buf[self.w.wrapping_sub(d.clamp(1, self.mask)) & self.mask]
    }
}

/// Schroeder allpass built on a delay line.
#[derive(Clone)]
pub struct Allpass {
    d: Delay,
    n: usize,
    g: f32,
}

impl Allpass {
    pub fn new(n: usize, g: f32) -> Allpass {
        Allpass { d: Delay::new(n + 2), n, g }
    }
    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        let z = self.d.tap(self.n);
        let v = x - self.g * z;
        self.d.push(flush(v));
        z + self.g * v
    }
}

#[derive(Clone, Copy, Default)]
pub struct OnePole {
    pub z: f32,
}
impl OnePole {
    #[inline]
    pub fn lp(&mut self, x: f32, a: f32) -> f32 {
        self.z = flush(self.z + (x - self.z) * a);
        self.z
    }
}

/// One-pole smoothing coefficient for a time constant in seconds.
#[inline]
pub fn coef(t: f32, sr: f32) -> f32 {
    1.0 - (-1.0 / (t.max(1e-5) * sr)).exp()
}

// ------------------------------------------------------------------ noise colours

/// White, pink, brown and blue noise cross-faded by colour 0 (brown) .. 1 (blue).
#[derive(Clone)]
pub struct Noise {
    rng: Rng,
    b: [f32; 3],
    brown: f32,
    last: f32,
}

impl Noise {
    pub fn new(seed: u32) -> Noise {
        Noise { rng: Rng::new(seed), b: [0.0; 3], brown: 0.0, last: 0.0 }
    }
    #[inline]
    pub fn white(&mut self) -> f32 {
        self.rng.bi()
    }
    /// colour 0 brown, 1/3 pink, 2/3 white, 1 blue
    #[inline]
    pub fn tick(&mut self, colour: f32) -> f32 {
        let w = self.rng.bi();
        self.brown = flush((self.brown + 0.02 * w) / 1.02);
        let brown = self.brown * 7.0;
        self.b[0] = 0.99765 * self.b[0] + w * 0.0990460;
        self.b[1] = 0.96300 * self.b[1] + w * 0.2965164;
        self.b[2] = 0.57000 * self.b[2] + w * 1.0526913;
        let pink = (self.b[0] + self.b[1] + self.b[2] + w * 0.1848) * 0.35;
        let blue = (w - self.last) * 0.7;
        self.last = w;
        let c = colour.clamp(0.0, 1.0) * 3.0;
        if c < 1.0 {
            brown + (pink - brown) * c
        } else if c < 2.0 {
            pink + (w - pink) * (c - 1.0)
        } else {
            w + (blue - w) * (c - 2.0)
        }
    }
}

// ------------------------------------------------------------------ 2x oversampling around a nonlinearity

pub struct Os2 {
    xh: [f32; 12],
    zo: [f32; 12],
    ze: [f32; 6],
}

fn halfband() -> ([f32; 12], [f32; 12]) {
    // h[j] = sinc(j/2) * Blackman(j) for odd j in -11..=11; a[i] = h[2i - 11]
    let mut a = [0.0f32; 12];
    for i in 0..12 {
        let j = 2.0 * i as f32 - 11.0;
        let sinc = (PI * j / 2.0).sin() / (PI * j / 2.0);
        let t = (j + 12.0) / 24.0;
        let w = 0.42 - 0.5 * (TAU * t).cos() + 0.08 * (2.0 * TAU * t).cos();
        a[i] = sinc * w;
    }
    let sum: f32 = a.iter().sum();
    let mut b = [0.0f32; 12];
    for i in 0..12 {
        a[i] /= sum;
        b[i] = a[i] * 0.5;
    }
    (a, b)
}

static HB: OnceLock<([f32; 12], [f32; 12])> = OnceLock::new();

impl Os2 {
    pub fn new() -> Os2 {
        HB.get_or_init(halfband);
        Os2 { xh: [0.0; 12], zo: [0.0; 12], ze: [0.0; 6] }
    }
    /// Runs `f` at twice the sample rate. Latency about 11 samples.
    #[inline]
    pub fn process(&mut self, x: f32, mut f: impl FnMut(f32) -> f32) -> f32 {
        let (a, b) = HB.get().expect("halfband");
        self.xh.copy_within(0..11, 1);
        self.xh[0] = x;
        let even = self.xh[6];
        let mut odd = 0.0;
        for i in 0..12 {
            odd += a[i] * self.xh[i];
        }
        let e = f(even);
        let o = f(odd);
        self.zo.copy_within(0..11, 1);
        self.zo[0] = o;
        self.ze.copy_within(0..5, 1);
        self.ze[0] = e;
        let mut y = 0.5 * self.ze[5];
        for i in 0..12 {
            y += b[i] * self.zo[i];
        }
        y
    }
}

// ------------------------------------------------------------------ analysis helpers (visualiser, tests)

/// Magnitude spectrum in dB of `x` (Hann window) into `out` (n/2 bins). `re`/`im` are scratch of length `fft.n`.
pub fn spectrum_db(fft: &Fft, x: &[f32], re: &mut [f32], im: &mut [f32], out: &mut [f32]) {
    let n = fft.n;
    for i in 0..n {
        let w = 0.5 - 0.5 * (TAU * i as f32 / n as f32).cos();
        re[i] = x.get(i).copied().unwrap_or(0.0) * w;
        im[i] = 0.0;
    }
    fft.forward(re, im);
    for k in 0..n / 2 {
        let m = (re[k] * re[k] + im[k] * im[k]).sqrt() * 4.0 / n as f32;
        out[k] = 20.0 * m.max(1e-9).log10();
    }
}
