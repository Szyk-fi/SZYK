//! DSP building blocks for the pedalboard. Everything here is allocation free after construction:
//! buffers are sized in `new`, `process`-time code only indexes them. Recursive states are flushed
//! so a decaying tail never reaches the denormal range (which is slow on x86 and some ARM cores).

use std::f32::consts::{PI, TAU};

#[inline]
pub fn flush(x: f32) -> f32 {
    if x.abs() < 1.0e-18 || !x.is_finite() { 0.0 } else { x }
}
#[inline]
pub fn db(db: f32) -> f32 { 10f32.powf(db * 0.05) }
#[inline]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * t }
#[inline]
pub fn expmap(n: f32, lo: f32, hi: f32) -> f32 { lo * (hi / lo).powf(n.clamp(0.0, 1.0)) }
/// Rational tanh approximation (error < 2e-3 up to |x| = 3, then saturates to +-1).
#[inline]
pub fn tanh_f(x: f32) -> f32 {
    let x = x.clamp(-3.0, 3.0);
    x * (27.0 + x * x) / (27.0 + 9.0 * x * x)
}
/// Soft knee clip with threshold `vf` (a diode pair's forward voltage): smooth, odd, bounded by vf.
#[inline]
pub fn knee(x: f32, vf: f32) -> f32 { vf * tanh_f(x / vf) }
/// Harder knee (4th-order): flat above `vf`, nearly linear below - a diode pair to ground driven from a low impedance.
#[inline]
pub fn clip4(x: f32, vf: f32) -> f32 { let r = x / vf; x / (1.0 + r * r * r * r).sqrt().sqrt() }
/// Asymmetric knee: different forward drops for the two polarities (one diode against two in series).
#[inline]
pub fn knee2(x: f32, vp: f32, vn: f32) -> f32 { if x >= 0.0 { knee(x, vp) } else { knee(x, vn) } }
#[inline]
pub fn one_pole_coef(fc: f32, sr: f32) -> f32 { 1.0 - (-TAU * (fc / sr).min(0.49)).exp() }
#[inline]
pub fn time_coef(seconds: f32, sr: f32) -> f32 { 1.0 - (-1.0 / (seconds.max(1e-5) * sr)).exp() }

/// One-pole smoother for control values.
#[derive(Clone, Copy)]
pub struct Sm { pub y: f32, c: f32 }
impl Sm {
    pub fn new(v: f32, seconds: f32, sr: f32) -> Self { Sm { y: v, c: time_coef(seconds, sr) } }
    #[inline]
    pub fn next(&mut self, target: f32) -> f32 { self.y += (target - self.y) * self.c; self.y }
}

#[derive(Clone, Copy, Default)]
pub struct OnePole { pub z: f32, pub a: f32 }
impl OnePole {
    pub fn lp(fc: f32, sr: f32) -> Self { OnePole { z: 0.0, a: one_pole_coef(fc, sr) } }
    pub fn set(&mut self, fc: f32, sr: f32) { self.a = one_pole_coef(fc, sr); }
    #[inline]
    pub fn lowpass(&mut self, x: f32) -> f32 { self.z = flush(self.z + self.a * (x - self.z)); self.z }
    #[inline]
    pub fn highpass(&mut self, x: f32) -> f32 { x - self.lowpass(x) }
}

/// RBJ biquad, transposed direct form II.
#[derive(Clone, Copy, Default)]
pub struct Biquad { b0: f32, b1: f32, b2: f32, a1: f32, a2: f32, z1: f32, z2: f32 }
impl Biquad {
    fn from(b0: f32, b1: f32, b2: f32, a0: f32, a1: f32, a2: f32) -> Biquad {
        let i = 1.0 / a0;
        Biquad { b0: b0 * i, b1: b1 * i, b2: b2 * i, a1: a1 * i, a2: a2 * i, z1: 0.0, z2: 0.0 }
    }
    fn w(f: f32, sr: f32) -> (f32, f32) { let w = TAU * (f / sr).clamp(1e-4, 0.49); (w.cos(), w.sin()) }
    pub fn lowpass(f: f32, q: f32, sr: f32) -> Biquad {
        let (c, s) = Self::w(f, sr); let al = s / (2.0 * q.max(0.1));
        Self::from((1.0 - c) * 0.5, 1.0 - c, (1.0 - c) * 0.5, 1.0 + al, -2.0 * c, 1.0 - al)
    }
    pub fn highpass(f: f32, q: f32, sr: f32) -> Biquad {
        let (c, s) = Self::w(f, sr); let al = s / (2.0 * q.max(0.1));
        Self::from((1.0 + c) * 0.5, -(1.0 + c), (1.0 + c) * 0.5, 1.0 + al, -2.0 * c, 1.0 - al)
    }
    pub fn bandpass(f: f32, q: f32, sr: f32) -> Biquad {
        let (c, s) = Self::w(f, sr); let al = s / (2.0 * q.max(0.1));
        Self::from(al, 0.0, -al, 1.0 + al, -2.0 * c, 1.0 - al)
    }
    pub fn peak(f: f32, q: f32, gain_db: f32, sr: f32) -> Biquad {
        let (c, s) = Self::w(f, sr); let a = db(gain_db * 0.5); let al = s / (2.0 * q.max(0.1));
        Self::from(1.0 + al * a, -2.0 * c, 1.0 - al * a, 1.0 + al / a, -2.0 * c, 1.0 - al / a)
    }
    pub fn lowshelf(f: f32, gain_db: f32, sr: f32) -> Biquad {
        let (c, s) = Self::w(f, sr); let a = db(gain_db * 0.5); let b = 2.0 * a.sqrt() * s * 0.70710678;
        Self::from(a * ((a + 1.0) - (a - 1.0) * c + b), 2.0 * a * ((a - 1.0) - (a + 1.0) * c), a * ((a + 1.0) - (a - 1.0) * c - b),
            (a + 1.0) + (a - 1.0) * c + b, -2.0 * ((a - 1.0) + (a + 1.0) * c), (a + 1.0) + (a - 1.0) * c - b)
    }
    pub fn highshelf(f: f32, gain_db: f32, sr: f32) -> Biquad {
        let (c, s) = Self::w(f, sr); let a = db(gain_db * 0.5); let b = 2.0 * a.sqrt() * s * 0.70710678;
        Self::from(a * ((a + 1.0) + (a - 1.0) * c + b), -2.0 * a * ((a - 1.0) + (a + 1.0) * c), a * ((a + 1.0) + (a - 1.0) * c - b),
            (a + 1.0) - (a - 1.0) * c + b, 2.0 * ((a - 1.0) - (a + 1.0) * c), (a + 1.0) - (a - 1.0) * c - b)
    }
    /// Swap in new coefficients but keep the state (no click while a knob moves).
    pub fn retune(&mut self, n: Biquad) { self.b0 = n.b0; self.b1 = n.b1; self.b2 = n.b2; self.a1 = n.a1; self.a2 = n.a2; }
    #[inline]
    pub fn run(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = flush(self.b1 * x - self.a1 * y + self.z2);
        self.z2 = flush(self.b2 * x - self.a2 * y);
        y
    }
}

/// Topology preserving (zero delay feedback) state variable filter, stable under fast modulation.
#[derive(Clone, Copy, Default)]
pub struct Svf { g: f32, k: f32, a1: f32, a2: f32, a3: f32, s1: f32, s2: f32 }
pub struct SvfOut { pub lp: f32, pub bp: f32, pub hp: f32 }
impl Svf {
    pub fn new(f: f32, q: f32, sr: f32) -> Svf { let mut s = Svf::default(); s.set(f, q, sr); s }
    pub fn set(&mut self, f: f32, q: f32, sr: f32) {
        self.g = (PI * (f / sr).clamp(1e-4, 0.49)).tan();
        self.k = 1.0 / q.max(0.05);
        self.a1 = 1.0 / (1.0 + self.g * (self.g + self.k));
        self.a2 = self.g * self.a1;
        self.a3 = self.g * self.a2;
    }
    #[inline]
    pub fn run(&mut self, x: f32) -> SvfOut {
        let v3 = x - self.s2;
        let v1 = self.a1 * self.s1 + self.a2 * v3;
        let v2 = self.s2 + self.a2 * self.s1 + self.a3 * v3;
        self.s1 = flush(2.0 * v1 - self.s1);
        self.s2 = flush(2.0 * v2 - self.s2);
        SvfOut { lp: v2, bp: v1, hp: x - self.k * v1 - v2 }
    }
}

#[derive(Clone, Copy, Default)]
pub struct DcBlock { x1: f32, y1: f32 }
impl DcBlock {
    #[inline]
    pub fn run(&mut self, x: f32) -> f32 { let y = x - self.x1 + 0.9975 * self.y1; self.x1 = x; self.y1 = flush(y); y }
}

/// Fractional delay line with cubic (Hermite) read. `len` is rounded up to a power of two.
pub struct Delay { buf: Vec<f32>, w: usize, mask: usize }
impl Delay {
    pub fn new(len: usize) -> Delay {
        let n = (len + 4).next_power_of_two();
        Delay { buf: vec![0.0; n], w: 0, mask: n - 1 }
    }
    pub fn len(&self) -> usize { self.buf.len() }
    pub fn clear(&mut self) { self.buf.iter_mut().for_each(|v| *v = 0.0); }
    #[inline]
    pub fn push(&mut self, x: f32) { self.w = (self.w + 1) & self.mask; self.buf[self.w] = x; }
    /// Sample written `d` samples ago (d >= 0), linear.
    #[inline]
    pub fn lin(&self, d: f32) -> f32 {
        let d = d.clamp(0.0, (self.buf.len() - 4) as f32);
        let i = d as usize; let f = d - i as f32;
        let a = self.buf[(self.w.wrapping_sub(i)) & self.mask];
        let b = self.buf[(self.w.wrapping_sub(i + 1)) & self.mask];
        a + (b - a) * f
    }
    /// Cubic Hermite interpolated read, `d` samples ago (d >= 1 for a clean cubic).
    #[inline]
    pub fn cubic(&self, d: f32) -> f32 {
        let d = d.clamp(1.0, (self.buf.len() - 4) as f32);
        let i = d as usize; let f = d - i as f32;
        let m = self.mask; let w = self.w;
        let y0 = self.buf[w.wrapping_sub(i - 1) & m];
        let y1 = self.buf[w.wrapping_sub(i) & m];
        let y2 = self.buf[w.wrapping_sub(i + 1) & m];
        let y3 = self.buf[w.wrapping_sub(i + 2) & m];
        let c1 = 0.5 * (y2 - y0);
        let c2 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
        let c3 = 0.5 * (y3 - y0) + 1.5 * (y1 - y2);
        ((c3 * f + c2) * f + c1) * f + y1
    }
    /// Raw read at an absolute offset behind the write head (integer).
    #[inline]
    pub fn at(&self, d: usize) -> f32 { self.buf[self.w.wrapping_sub(d) & self.mask] }
    #[inline]
    pub fn write_at(&mut self, d: usize, v: f32) { let i = self.w.wrapping_sub(d) & self.mask; self.buf[i] = v; }
}

/// Allpass with a fixed delay (reverb diffusers), coefficient `g`.
pub struct Ap { d: Delay, n: usize, pub g: f32 }
impl Ap {
    pub fn new(n: usize, g: f32) -> Ap { Ap { d: Delay::new(n + 1), n, g } }
    #[inline]
    pub fn run(&mut self, x: f32) -> f32 {
        let z = self.d.at(self.n);
        let v = x - self.g * z;
        self.d.push(flush(v));
        z + self.g * v
    }
}

/// Free running phase accumulator, 0..1.
#[derive(Clone, Copy, Default)]
pub struct Phase(pub f32);
impl Phase {
    #[inline]
    pub fn step(&mut self, hz: f32, sr: f32) -> f32 { self.0 += hz / sr; if self.0 >= 1.0 { self.0 -= self.0.floor(); } self.0 }
}
#[inline]
pub fn sine(p: f32) -> f32 { (p * TAU).sin() }
#[inline]
pub fn tri(p: f32) -> f32 { 1.0 - 4.0 * (p - 0.5).abs() }
#[inline]
pub fn square(p: f32) -> f32 { if p < 0.5 { 1.0 } else { -1.0 } }
/// Bandlimited-ish square: a sine squashed by tanh, with rise time ~ 1/32 cycle (what an LFO into a slew does).
#[inline]
pub fn soft_square(p: f32) -> f32 { tanh_f(sine(p) * 6.0) }

#[derive(Clone, Copy)]
pub struct Noise(u32);
impl Noise {
    pub fn new(seed: u32) -> Noise { Noise(seed | 1) }
    #[inline]
    pub fn white(&mut self) -> f32 {
        self.0 ^= self.0 << 13; self.0 ^= self.0 >> 17; self.0 ^= self.0 << 5;
        (self.0 as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
    /// 0..1
    #[inline]
    pub fn uni(&mut self) -> f32 { self.white() * 0.5 + 0.5 }
}
/// Smooth random drift (filtered noise), roughly unit amplitude at `hz` bandwidth.
#[derive(Clone, Copy)]
pub struct Drift { n: Noise, lp: OnePole, gain: f32 }
impl Drift {
    pub fn new(seed: u32, hz: f32, sr: f32) -> Drift { Drift { n: Noise::new(seed), lp: OnePole::lp(hz, sr), gain: (sr / hz / 4.0).sqrt().min(40.0) } }
    #[inline]
    pub fn next(&mut self) -> f32 { (self.lp.lowpass(self.n.white()) * self.gain).clamp(-1.5, 1.5) }
}

/// Peak/RMS-ish envelope follower with separate attack and release.
#[derive(Clone, Copy)]
pub struct Env { pub y: f32, a: f32, r: f32 }
impl Env {
    pub fn new(att: f32, rel: f32, sr: f32) -> Env { Env { y: 0.0, a: time_coef(att, sr), r: time_coef(rel, sr) } }
    pub fn set(&mut self, att: f32, rel: f32, sr: f32) { self.a = time_coef(att, sr); self.r = time_coef(rel, sr); }
    #[inline]
    pub fn run(&mut self, x: f32) -> f32 {
        let x = x.abs();
        let c = if x > self.y { self.a } else { self.r };
        self.y = flush(self.y + (x - self.y) * c);
        self.y
    }
}

const HB_M: usize = 10;
const KAISER_BETA: f32 = 7.5;
fn bessel_i0(x: f32) -> f32 {
    let (mut sum, mut term) = (1.0f32, 1.0f32);
    for k in 1..30 { term *= (x / (2.0 * k as f32)).powi(2); sum += term; }
    sum
}
fn halfband_taps() -> [f32; HB_M] {
    // Windowed sinc evaluated at half-sample offsets (k + 1/2); Kaiser window over +-HB_M samples.
    let mut t = [0.0; HB_M];
    for (k, v) in t.iter_mut().enumerate() {
        let x = k as f32 + 0.5;
        let s = (PI * x).sin() / (PI * x);
        let u = (x / HB_M as f32).clamp(0.0, 1.0);
        let w = bessel_i0(KAISER_BETA * (1.0 - u * u).max(0.0).sqrt()) / bessel_i0(KAISER_BETA);
        *v = s * w;
    }
    // normalise so the filter has exactly unity gain at DC (sum over both sides = 1)
    let sum: f32 = t.iter().sum::<f32>() * 2.0;
    for v in t.iter_mut() { *v /= sum; }
    t
}

/// 2x up/down sampler pair (polyphase half-band). `latency()` is in base-rate samples.
#[derive(Clone)]
pub struct Os2 { t: [f32; HB_M], up: [f32; 2 * HB_M], upi: usize, dn: [f32; 4 * HB_M], dni: usize }
impl Os2 {
    pub fn new() -> Os2 { Os2 { t: halfband_taps(), up: [0.0; 2 * HB_M], upi: 0, dn: [0.0; 4 * HB_M], dni: 0 } }
    /// Push one base-rate sample, get the two upsampled samples.
    #[inline]
    pub fn up(&mut self, x: f32) -> [f32; 2] {
        const N: usize = 2 * HB_M;
        self.upi = (self.upi + 1) % N; self.up[self.upi] = x;
        let at = |j: usize| self.up[(self.upi + N - j) % N]; // j = 0 newest
        let mut o = 0.0;
        for k in 0..HB_M { o += self.t[k] * (at(HB_M - 1 - k) + at(HB_M + k)); }
        [o, at(HB_M - 1)]
    }
    /// Push two high-rate samples, get one base-rate sample.
    #[inline]
    pub fn down(&mut self, a: f32, b: f32) -> f32 {
        const N: usize = 4 * HB_M;
        self.dni = (self.dni + 1) % N; self.dn[self.dni] = a;
        self.dni = (self.dni + 1) % N; self.dn[self.dni] = b;
        let at = |j: usize| self.dn[(self.dni + N - j) % N];
        // centre at j = 2*HB_M - 1 (an input sample), odd offsets carry the taps
        let c = 2 * HB_M - 1;
        let mut o = 0.5 * at(c);
        for k in 0..HB_M { o += self.t[k] * 0.5 * (at(c - (2 * k + 1)) + at(c + (2 * k + 1))); }
        o
    }
}
impl Default for Os2 { fn default() -> Self { Os2::new() } }

/// 4x oversampler: two cascaded half-band stages. Total latency is `LATENCY4` base-rate samples (approx.).
pub struct Os4 { s1: Os2, s2: Os2 }
pub const LATENCY4: f32 = 28.0;
impl Os4 {
    pub fn new() -> Os4 { Os4 { s1: Os2::new(), s2: Os2::new() } }
    /// Run `f` four times per base sample (at 4x rate) and return the decimated result.
    #[inline]
    pub fn run<F: FnMut(f32) -> f32>(&mut self, x: f32, mut f: F) -> f32 {
        let u = self.s1.up(x);
        let mut o = [0.0f32; 2];
        for i in 0..2 {
            let v = self.s2.up(u[i]);
            let a = f(v[0]); let b = f(v[1]);
            o[i] = self.s2.down(a, b);
        }
        self.s1.down(o[0], o[1])
    }
}
impl Default for Os4 { fn default() -> Self { Os4::new() } }
/// 2x oversampler (one stage) for cheaper shapers.
pub struct Os2x { s: Os2 }
impl Os2x {
    pub fn new() -> Os2x { Os2x { s: Os2::new() } }
    #[inline]
    pub fn run<F: FnMut(f32) -> f32>(&mut self, x: f32, mut f: F) -> f32 { let u = self.s.up(x); let a = f(u[0]); let b = f(u[1]); self.s.down(a, b) }
}
impl Default for Os2x { fn default() -> Self { Os2x::new() } }

/// First order allpass for phasers: y = (a + z^-1)/(1 + a z^-1).
#[derive(Clone, Copy, Default)]
pub struct Ap1 { z: f32 }
impl Ap1 {
    #[inline]
    pub fn run(&mut self, x: f32, a: f32) -> f32 { let y = a * x + self.z; self.z = flush(x - a * y); y }
}

/// Short Hann-windowed grain reader for delay-line pitch shifting: two overlapping read taps.
pub struct Shifter { d: Delay, ph: f32, win: f32, max_win: f32 }
impl Shifter {
    pub fn new(win_samples: usize) -> Shifter { Shifter { d: Delay::new(win_samples * 2 + 8), ph: 0.0, win: win_samples as f32, max_win: win_samples as f32 } }
    /// Window length in samples (<= the length it was built with).
    pub fn set_win(&mut self, w: f32) { self.win = w.clamp(32.0, self.max_win); }
    pub fn clear(&mut self) { self.d.clear(); }
    /// `ratio` is the pitch ratio (2 = up an octave). Returns the shifted sample.
    #[inline]
    pub fn run(&mut self, x: f32, ratio: f32) -> f32 {
        self.d.push(x);
        // read head moves at (1 - ratio) samples per sample relative to the write head
        self.ph += (1.0 - ratio) / self.win;
        self.ph -= self.ph.floor();
        let p2 = (self.ph + 0.5).fract();
        let w1 = 0.5 - 0.5 * (TAU * self.ph).cos();
        let w2 = 0.5 - 0.5 * (TAU * p2).cos();
        let r1 = self.d.cubic(1.0 + self.ph * self.win);
        let r2 = self.d.cubic(1.0 + p2 * self.win);
        r1 * w1 + r2 * w2
    }
}
