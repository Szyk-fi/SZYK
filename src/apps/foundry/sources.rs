//! Foundry's sound sources: eight synthesis families, eleven sources, no samples.
//!
//! Every source is a `Voice` struck once with a `Hit` (pitch, velocity and four macros: material, size, damp and
//! grit, whose meaning each source names for itself in `MACROS`). A voice rings, decays and switches itself off;
//! every feedback path in here has a loop gain below one, so nothing can ring for ever.
//!
//! The families (what each really is):
//! * MODAL (BAR, PLATE, BOWL, SKIN): a bank of eight two-pole resonators at the mode ratios of the shape, struck by
//!   a half-sine mallet pulse whose contact time filters the high modes (a hard mallet is a short pulse). The ratios
//!   come from textbook formulas, computed here rather than typed in: free-free Euler-Bernoulli beam, simply
//!   supported Kirchhoff plate, Rayleigh's thin ring for a bowl, the ideal circular membrane (Bessel zeros).
//! * STRING: Karplus-Strong with a preparation in the loop: BOLT (loop dispersion from first-order allpasses, an
//!   approximation of a mass on the string), PAPER (a contact nonlinearity that clips and adds noise where the string
//!   touches, like a bridge buzz), RATTLE (a loose part: noise ticks fired while the string swings wide).
//! * DUST: clicks at a rate, regular to Poisson (Geiger-like), each a single impulse through a resonant band-pass.
//! * METAL: three FM pairs at inharmonic carrier and modulator ratios with a decaying index (Chowning's bell/gong
//!   recipe: non-integer c:m), modulator self-feedback for grit.
//! * FRICTION: BREATH (noise through two formant band-passes), SCRAPE (a ridge impulse train through a resonant
//!   comb), STICK-SLIP (a relaxation oscillator: a spring stretches until static friction gives, then slips; each
//!   slip strikes a two-mode body).
//! * SPRING / CAN: a feedback delay; as a spring the loop has eight first-order allpasses (dispersion: the chirp of
//!   a spring tank), as a can two cross-coupled short delays with a soft saturator in the loop.
//! * GLITCH: a short burst (sine, square, noise or a chirp) recorded and stuttered, then sample-rate and bit reduced.
//! * THUMP: a sine with an exponential pitch drop, a click and a soft drive.
//!
//! Not heard by anyone: the numbers that set levels and decay times are reasoned, not tuned by ear.

use std::f32::consts::PI;

/// The longest delay line a voice owns (samples). Sized for 96 kHz.
pub const BUF: usize = 8192;
pub const BUF2: usize = 4096;
/// Modes in a modal voice.
pub const NM: usize = 8;

pub const SOURCES: [&str; 11] = ["BAR", "PLATE", "BOWL", "SKIN", "STRING", "DUST", "METAL", "FRICTION", "SPRING", "GLITCH", "THUMP"];
pub const S_BAR: usize = 0;
pub const S_PLATE: usize = 1;
pub const S_BOWL: usize = 2;
pub const S_SKIN: usize = 3;
pub const S_STRING: usize = 4;
pub const S_DUST: usize = 5;
pub const S_METAL: usize = 6;
pub const S_FRICTION: usize = 7;
pub const S_SPRING: usize = 8;
pub const S_GLITCH: usize = 9;
pub const S_THUMP: usize = 10;
pub const NSRC: usize = SOURCES.len();

/// What each source calls its four macros (material, size, damp, grit).
pub const MACROS: [[&str; 4]; NSRC] = [
    ["MATERIAL", "SIZE", "DAMP", "CHAOS"],
    ["MATERIAL", "SIZE", "DAMP", "CHAOS"],
    ["MATERIAL", "SIZE", "DAMP", "CHAOS"],
    ["MATERIAL", "SIZE", "DAMP", "CHAOS"],
    ["PREPARE", "LENGTH", "DAMP", "AMOUNT"],
    ["DENSITY", "LENGTH", "FADE", "CHAOS"],
    ["RATIO", "SIZE", "DAMP", "FEEDBACK"],
    ["ACTION", "LENGTH", "DAMP", "GRIT"],
    ["SPRING/CAN", "SIZE", "DAMP", "CHAOS"],
    ["WAVE", "SLICE", "REPEATS", "CRUSH"],
    ["SWEEP", "LENGTH", "SNAP", "DRIVE"],
];

/// The pitch a source sits at with its PITCH at 0 (Hz).
pub const BASE_HZ: [f32; NSRC] = [523.25, 329.63, 220.0, 130.81, 110.0, 1200.0, 293.66, 392.0, 174.61, 587.33, 49.0];

/// One strike.
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub src: usize,
    pub freq: f32,
    pub vel: f32,
    pub material: f32,
    pub size: f32,
    pub damp: f32,
    pub grit: f32,
    pub seed: u32,
}

impl Default for Hit {
    fn default() -> Hit {
        Hit { src: 0, freq: 440.0, vel: 0.8, material: 0.5, size: 0.5, damp: 0.3, grit: 0.2, seed: 1 }
    }
}

// ------------------------------------------------------------------------------------------------ small parts

/// xorshift32: cheap, deterministic, never zero.
#[derive(Clone, Copy, Debug)]
pub struct Rng(pub u32);

impl Rng {
    pub fn new(seed: u32) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9).wrapping_add(0x7F4A_7C15) | 1)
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
    pub fn uni(&mut self) -> f32 {
        (self.next() >> 8) as f32 / (1u32 << 24) as f32
    }
    /// -1..1
    #[inline]
    pub fn bi(&mut self) -> f32 {
        self.uni() * 2.0 - 1.0
    }
}

/// sin(2 pi x) by a parabola with one correction (error about 0.001), for the FM voices where a libm call per
/// operator per sample would cost too much.
#[inline]
pub fn sin_cyc(x: f32) -> f32 {
    let x = x - x.floor();
    let t = if x < 0.5 { 2.0 * x } else { 2.0 * x - 2.0 };
    let y = 4.0 * t * (1.0 - t.abs());
    0.225 * (y * y.abs() - y) + y
}

/// T60 (seconds) to a per-sample gain.
#[inline]
fn decay_gain(t60: f32, sr: f32) -> f32 {
    (-6.907_755 / (t60.max(1e-4) * sr)).exp()
}

/// A two-pole resonator. With `g = sin(w)` its impulse response is `r^n sin((n+1) w)`: one unit of input rings at
/// one unit of amplitude.
#[derive(Clone, Copy, Default, Debug)]
pub struct Reso2 {
    b1: f32,
    b2: f32,
    g: f32,
    y1: f32,
    y2: f32,
}

impl Reso2 {
    pub fn set(&mut self, freq: f32, t60: f32, sr: f32) {
        let w = 2.0 * PI * (freq / sr).clamp(0.0, 0.49);
        let r = decay_gain(t60, sr);
        self.b1 = 2.0 * r * w.cos();
        self.b2 = -r * r;
        self.g = w.sin();
    }
    pub fn clear(&mut self) {
        self.y1 = 0.0;
        self.y2 = 0.0;
    }
    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        let y = self.b1 * self.y1 + self.b2 * self.y2 + self.g * x;
        self.y2 = self.y1;
        self.y1 = fz(y);
        y
    }
}

/// Flushes a decaying state to zero before it goes subnormal. Without it a ringing mode, a spring or a reverb line
/// that has died to 1e-38 costs 20-30 times a normal sample on x86 (measured: a wooden BAR went from 13 to 396 ns a
/// sample). The device's Cortex-M55 can flush in hardware; this keeps the simulation honest without touching the
/// audio thread's global float mode, which other apps share.
#[inline(always)]
pub fn fz(x: f32) -> f32 {
    // adding and taking away 1e-18 rounds anything below about 1e-25 to exactly zero, without a branch (the f32
    // ulp at 1e-18 is about 1e-25); ordinary signals lose nothing they could hear
    (x + 1e-18) - 1e-18
}

/// Zavalishin's topology-preserving state-variable filter (stable under any setting).
#[derive(Clone, Copy, Default, Debug)]
pub struct Svf {
    ic1: f32,
    ic2: f32,
    a1: f32,
    a2: f32,
    a3: f32,
    k: f32,
}

impl Svf {
    pub fn set(&mut self, fc: f32, q: f32, sr: f32) {
        let g = (PI * (fc / sr).clamp(1e-5, 0.49)).tan();
        self.k = 1.0 / q.max(0.05);
        self.a1 = 1.0 / (1.0 + g * (g + self.k));
        self.a2 = g * self.a1;
        self.a3 = g * self.a2;
    }
    pub fn clear(&mut self) {
        self.ic1 = 0.0;
        self.ic2 = 0.0;
    }
    /// (low, band, high)
    #[inline]
    pub fn tick(&mut self, v0: f32) -> (f32, f32, f32) {
        let v3 = v0 - self.ic2;
        let v1 = self.a1 * self.ic1 + self.a2 * v3;
        let v2 = self.ic2 + self.a2 * self.ic1 + self.a3 * v3;
        self.ic1 = fz(2.0 * v1 - self.ic1);
        self.ic2 = fz(2.0 * v2 - self.ic2);
        (v2, v1, v0 - self.k * v1 - v2)
    }
}

/// First-order allpass `(a + z^-1) / (1 + a z^-1)`.
#[derive(Clone, Copy, Default, Debug)]
pub struct Ap1 {
    pub a: f32,
    z: f32,
}

impl Ap1 {
    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        let y = self.a * x + self.z;
        self.z = fz(x - self.a * y);
        y
    }
}

/// Reads a circular buffer `d` samples behind `w` (fractional, linear).
#[inline]
fn tap(buf: &[f32], w: usize, d: f32) -> f32 {
    // every delay buffer here is a power of two long, so a mask wraps it (an integer divide per tap cost
    // a third of the whole engine with a lane of springs)
    let n = buf.len();
    debug_assert!(n.is_power_of_two());
    let mask = n - 1;
    let d = d.clamp(1.0, (n - 2) as f32);
    let i = d as usize;
    let f = d - i as f32;
    let a = buf[(w + n - i) & mask];
    let b = buf[(w + n - i - 1) & mask];
    a + (b - a) * f
}

// ------------------------------------------------------------------------------------------------ mode ratios

/// The first eight modes of a shape relative to its lowest.
pub fn mode_ratios(src: usize) -> [f32; NM] {
    match src {
        // Free-free uniform beam: f_n proportional to (beta_n L)^2, the roots of cos(x) cosh(x) = 1
        // (4.7300, 7.8532, then (2n+1) pi / 2 to four places). Rossing, The Science of Percussion Instruments, ch. 2.
        S_BAR => {
            let x = [4.730_04_f32, 7.853_20, 10.995_61, 14.137_17, 17.278_76, 20.420_35, 23.561_94, 26.703_54];
            std::array::from_fn(|i| (x[i] / x[0]).powi(2))
        }
        // Simply supported rectangular Kirchhoff plate, sides a and b = a * sqrt(2):
        // f_mn proportional to (m/a)^2 + (n/b)^2. The eight lowest (m, n), sorted.
        S_PLATE => {
            // a fixed array and an insertion sort: this runs on the audio thread at every strike, so no Vec
            let mut v = [0.0f32; 25];
            for i in 0..25 {
                let (m, n) = (i / 5 + 1, i % 5 + 1);
                let x = (m * m) as f32 + (n * n) as f32 / 2.0;
                let mut j = i;
                while j > 0 && v[j - 1] > x {
                    v[j] = v[j - 1];
                    j -= 1;
                }
                v[j] = x;
            }
            std::array::from_fn(|i| v[i] / v[0])
        }
        // Rayleigh's thin ring in inextensional bending, the usual model of a bowl or bell rim:
        // f_n proportional to n (n^2 - 1) / sqrt(n^2 + 1), n = 2, 3, ... (measured singing bowls sit near 1 : 2.7-2.9 : 5.1-5.4).
        S_BOWL => {
            let f = |n: f32| n * (n * n - 1.0) / (n * n + 1.0).sqrt();
            std::array::from_fn(|i| f(i as f32 + 2.0) / f(2.0))
        }
        // Ideal circular membrane: zeros of the Bessel functions j_mn over j_01 (Kinsler and Frey).
        S_SKIN => [1.0, 1.5933, 2.1355, 2.2954, 2.6531, 2.9173, 3.1554, 3.5001],
        _ => std::array::from_fn(|i| (i + 1) as f32),
    }
}

// ------------------------------------------------------------------------------------------------ the engines

#[derive(Clone, Copy, Default, Debug)]
struct Modal {
    modes: [Reso2; NM],
    amp: [f32; NM],
    n: usize,
    /// Mallet pulse: samples left, its length, and how much noise rides on it.
    left: u32,
    len: u32,
    noise: f32,
    norm: f32,
}

#[derive(Clone, Copy, Default, Debug)]
struct KString {
    len: f32,
    w: usize,
    g: f32,
    b: f32,
    prev: f32,
    kind: u8,
    amount: f32,
    th: f32,
    ap: [Ap1; 2],
    rattle: f32,
    rbp: Svf,
}

#[derive(Clone, Copy, Default, Debug)]
struct Dust {
    t: u32,
    win: u32,
    period: f32,
    next: f32,
    fade: f32,
    chaos: f32,
    base: f32,
    q: f32,
    bp: Svf,
}

#[derive(Clone, Copy, Default, Debug)]
struct Metal {
    ph: [f32; 6],
    inc: [f32; 6],
    fb: [f32; 3],
    beta: f32,
    index: f32,
    idec: f32,
    amp: f32,
    adec: f32,
}

#[derive(Clone, Copy, Default, Debug)]
struct Friction {
    kind: u8,
    t: u32,
    dur: u32,
    att: f32,
    dec: f32,
    env: f32,
    f1: Svf,
    f2: Svf,
    // scrape and stick-slip
    rate: f32,
    acc: f32,
    sign: f32,
    w: usize,
    d: f32,
    fb: f32,
    body: [Reso2; 2],
    grit: f32,
    tone: Svf,
}

#[derive(Clone, Copy, Default, Debug)]
struct Spring {
    can: bool,
    w: usize,
    d1: f32,
    d2: f32,
    g: f32,
    lp: [f32; 2],
    lpc: f32,
    ap: [Ap1; 8],
    burst: u32,
    /// Samples until the first trip down the delay comes back: the voice must not count as silent before it.
    wait: u32,
    drive: f32,
    hp: f32,
}

#[derive(Clone, Copy, Default, Debug)]
struct Glitch {
    wave: u8,
    t: u32,
    slice: u32,
    reps: u32,
    ph: f32,
    inc: f32,
    hold: u32,
    held: f32,
    hcount: u32,
    q: f32,
    lvl: f32,
}

#[derive(Clone, Copy, Default, Debug)]
struct Thump {
    ph: f32,
    f0: f32,
    depth: f32,
    pdec: f32,
    pe: f32,
    amp: f32,
    adec: f32,
    drive: f32,
    click: u32,
    clickv: f32,
}

#[derive(Clone, Copy, Debug)]
enum Eng {
    Off,
    Modal(Modal),
    Str(KString),
    Dust(Dust),
    Metal(Metal),
    Fric(Friction),
    Spring(Spring),
    Glitch(Glitch),
    Thump(Thump),
}

/// One voice: a source struck once, ringing until it has decayed.
pub struct Voice {
    eng: Eng,
    buf: Box<[f32]>,
    buf2: Box<[f32]>,
    rng: Rng,
    sr: f32,
    vel: f32,
    age: u32,
    /// The peak follower that decides when the voice is over.
    lvl: f32,
    lvl_fall: f32,
    /// A hard cap: past it the voice fades out over `FADE_S`.
    max_age: u32,
    fade: f32,
    fade_step: f32,
    pub src: usize,
    /// Per-voice stereo gains set at the strike.
    pub gl: f32,
    pub gr: f32,
}

/// Longest any voice may ring (seconds) before it is faded out.
pub const MAX_S: f32 = 12.0;
const FADE_S: f32 = 0.05;
/// A voice below this level (after its strike) is over.
const SILENT: f32 = 2e-5;

impl Default for Voice {
    fn default() -> Voice {
        Voice::new()
    }
}

impl Voice {
    pub fn new() -> Voice {
        Voice { eng: Eng::Off, buf: vec![0.0; BUF].into_boxed_slice(), buf2: vec![0.0; BUF2].into_boxed_slice(), rng: Rng::new(1), sr: 48_000.0, vel: 0.0, age: 0, lvl: 0.0, lvl_fall: 0.999, max_age: 0, fade: 1.0, fade_step: 0.0, src: 0, gl: 0.7, gr: 0.7 }
    }

    pub fn active(&self) -> bool {
        !matches!(self.eng, Eng::Off)
    }

    /// How loud the voice is now (its peak follower): the quietest is the one to steal.
    pub fn level(&self) -> f32 {
        if self.active() {
            self.lvl
        } else {
            0.0
        }
    }

    pub fn stop(&mut self) {
        self.eng = Eng::Off;
    }

    /// Strikes the voice (whatever it was doing is dropped: the caller steals the quietest voice).
    pub fn trigger(&mut self, h: &Hit, sr: f32) {
        let sr = if sr.is_finite() && sr > 1000.0 { sr } else { 48_000.0 };
        self.sr = sr;
        self.rng = Rng::new(h.seed);
        let vel = h.vel.clamp(0.0, 1.0);
        self.vel = vel;
        self.age = 0;
        self.lvl = 0.0;
        self.lvl_fall = (-1.0 / (0.02 * sr)).exp();
        self.max_age = (MAX_S * sr) as u32;
        self.fade = 1.0;
        self.fade_step = 1.0 / (FADE_S * sr);
        self.src = h.src.min(NSRC - 1);
        let m = h.material.clamp(0.0, 1.0);
        let size = h.size.clamp(0.0, 1.0);
        let damp = h.damp.clamp(0.0, 1.0);
        let grit = h.grit.clamp(0.0, 1.0);
        let freq = if h.freq.is_finite() { h.freq.clamp(20.0, sr * 0.45) } else { 440.0 };
        let nyq = sr * 0.45;
        self.eng = match self.src {
            S_BAR | S_PLATE | S_BOWL | S_SKIN => {
                let mut md = Modal::default();
                // a bigger object is lower and rings longer
                let f0 = freq * 2f32.powf(-(size - 0.5) * 1.5);
                let ratios = mode_ratios(self.src);
                // wood (0) loses its high modes fast, metal and glass (1) ring nearly evenly
                let k = 0.4 + 1.4 * (1.0 - m);
                let base = (0.06 + 3.2 * m.powf(1.5)) * (0.4 + 1.2 * size) * (1.0 - 0.92 * damp);
                let pos = 0.13 + 0.12 * self.rng.uni() * (0.3 + grit);
                let mut n = 0;
                for i in 0..NM {
                    let jit = 1.0 + grit * 0.035 * self.rng.bi() * (i as f32).min(3.0);
                    let f = f0 * ratios[i] * jit;
                    if f >= nyq {
                        break;
                    }
                    let t60 = (base * (ratios[0] / ratios[i]).powf(k)).max(0.01);
                    md.modes[i].set(f, t60, sr);
                    md.amp[i] = (0.35 + 0.65 * (PI * (i + 1) as f32 * pos).sin().abs()) / (1.0 + 0.3 * i as f32);
                    n += 1;
                }
                md.n = n.max(1);
                // the modes can all peak together, so the bank is scaled by the sum of its amplitudes: a unit-area pulse
                // gives each two-pole resonator a peak of at most 1, which keeps the strike below full scale
                md.norm = 0.75 / md.amp[..md.n].iter().sum::<f32>().max(1.0);
                // contact time: 0.4 ms (hard, loud) to 6 ms (soft, quiet)
                let hard = (0.25 + 0.55 * m + 0.2 * vel).clamp(0.0, 1.0);
                md.len = ((0.0004 + 0.0056 * (1.0 - hard)) * sr).max(2.0) as u32;
                md.left = md.len;
                md.noise = 0.25 * grit;
                Eng::Modal(md)
            }
            S_STRING => {
                let mut s = KString { kind: if m < 0.34 { 0 } else if m < 0.67 { 1 } else { 2 }, amount: grit, ..KString::default() };
                let f0 = freq * 2f32.powf(-(size - 0.5));
                s.len = (sr / f0).clamp(4.0, (BUF - 4) as f32);
                let t60 = (0.25 + 4.0 * size) * (1.0 - 0.9 * damp);
                s.g = 10f32.powf(-3.0 / (t60 * f0));
                s.b = 0.15 + 0.35 * damp;
                if s.kind == 0 {
                    let a = -(0.25 + 0.5 * grit);
                    s.ap = [Ap1 { a, ..Ap1::default() }, Ap1 { a, ..Ap1::default() }];
                }
                s.th = 0.12 * vel.max(0.2) * (1.0 - 0.7 * grit);
                s.rbp.set(2600.0 + 1800.0 * self.rng.uni(), 6.0, sr);
                // pluck: low-passed noise over one period, brighter when harder, then its mean taken out (no DC)
                let n = s.len.ceil() as usize + 1;
                let c = 0.15 + 0.8 * vel;
                let mut lp = 0.0;
                let mut mean = 0.0;
                for i in 0..n {
                    lp += (self.rng.bi() - lp) * c;
                    self.buf[i] = lp * vel;
                    mean += lp * vel;
                }
                mean /= n as f32;
                for i in 0..n {
                    self.buf[i] -= mean;
                }
                for i in n..BUF {
                    self.buf[i] = 0.0;
                }
                s.w = n & (BUF - 1);
                Eng::Str(s)
            }
            S_DUST => {
                let mut d = Dust::default();
                d.win = ((0.03 + 1.6 * size * size) * sr) as u32;
                let rate = 20.0 * 2f32.powf(m * 7.0) * (0.6 + 0.6 * vel);
                d.period = sr / rate;
                d.next = 0.0;
                d.fade = 1.0 + 5.0 * damp;
                d.chaos = grit;
                d.base = freq;
                d.q = 3.0 + 9.0 * (1.0 - grit);
                d.bp.set(freq, d.q, sr);
                Eng::Dust(d)
            }
            S_METAL => {
                let mut mt = Metal::default();
                // carriers at inharmonic ratios; the modulators sit at RATIO times the carrier
                let car = [1.0f32, 1.483, 2.137];
                let mr = 1.0 + 1.4142 * (0.5 + 1.5 * m);
                for i in 0..3 {
                    let jit = 1.0 + 0.01 * grit * self.rng.bi();
                    mt.inc[2 * i] = (freq * car[i] * jit / sr).min(0.45);
                    mt.inc[2 * i + 1] = (freq * car[i] * mr * jit / sr).min(0.45);
                    mt.ph[2 * i] = 0.0;
                    mt.ph[2 * i + 1] = self.rng.uni();
                }
                mt.beta = 0.6 * grit;
                mt.index = 1.0 + 5.0 * vel;
                mt.idec = decay_gain(0.03 + 0.4 * size, sr);
                mt.amp = 1.0;
                mt.adec = decay_gain((0.12 + 3.0 * size) * (1.0 - 0.9 * damp), sr);
                Eng::Metal(mt)
            }
            S_FRICTION => {
                let mut f = Friction { kind: if m < 0.34 { 0 } else if m < 0.67 { 1 } else { 2 }, grit, ..Friction::default() };
                f.dur = ((0.08 + 1.4 * size) * sr) as u32;
                match f.kind {
                    0 => {
                        let f1 = (freq * 1.5).clamp(150.0, 3500.0);
                        f.f1.set(f1, 4.0 + 6.0 * (1.0 - grit), sr);
                        f.f2.set((f1 * (2.4 + grit)).min(nyq), 5.0, sr);
                        f.att = 1.0 / ((0.004 + 0.15 * size) * sr);
                        f.dec = decay_gain((0.05 + 1.0 * size) * (1.0 - 0.85 * damp), sr);
                    }
                    1 => {
                        // ridges at a quarter of the pitch, through a comb at the pitch
                        f.rate = (freq / 4.0).clamp(15.0, 800.0) * (0.5 + vel);
                        f.d = (sr / freq).clamp(2.0, (BUF - 4) as f32);
                        f.fb = 0.88 * (1.0 - 0.5 * damp);
                        f.tone.set((freq * 6.0).min(nyq), 0.7, sr);
                        for i in 0..BUF.min(f.d as usize + 4) {
                            self.buf[i] = 0.0;
                        }
                    }
                    _ => {
                        // slips per second at full speed
                        f.rate = (6.0 + 140.0 * ((m - 0.67) / 0.33).clamp(0.0, 1.0)) * (0.5 + vel);
                        f.body[0].set(freq, 0.04 + 0.3 * (1.0 - damp), sr);
                        f.body[1].set((freq * 2.73).min(nyq), 0.03 + 0.15 * (1.0 - damp), sr);
                    }
                }
                f.sign = 1.0;
                Eng::Fric(f)
            }
            S_SPRING => {
                let mut sp = Spring { can: m >= 0.5, ..Spring::default() };
                let t60 = (0.3 + 3.0 * size) * (1.0 - 0.9 * damp);
                if sp.can {
                    sp.d1 = (sr / freq).clamp(4.0, (BUF2 - 4) as f32 / 1.37);
                    sp.d2 = sp.d1 * (1.37 + 0.1 * grit);
                    sp.drive = 1.0 + 3.0 * grit;
                } else {
                    // 25 to 70 ms, nudged by the pitch
                    let d = (0.025 + 0.045 * size) * (174.61 / freq).clamp(0.5, 2.0);
                    sp.d1 = (d * sr).clamp(8.0, (BUF - 4) as f32);
                    sp.d2 = 0.0;
                    let a = 0.55 + 0.2 * grit;
                    for i in 0..8 {
                        sp.ap[i] = Ap1 { a, ..Ap1::default() };
                    }
                    sp.drive = 1.0;
                }
                sp.g = 10f32.powf(-3.0 * sp.d1 / (t60 * sr));
                sp.lpc = 1.0 - (-2.0 * PI * (500.0 + 6000.0 * (1.0 - damp)) / sr).exp();
                sp.burst = (0.002 * sr) as u32;
                sp.wait = sp.d1.max(sp.d2) as u32 + sp.burst + 2;
                self.buf.iter_mut().for_each(|x| *x = 0.0);
                self.buf2.iter_mut().for_each(|x| *x = 0.0);
                Eng::Spring(sp)
            }
            S_GLITCH => {
                let mut g = Glitch { wave: ((m * 4.0) as u8).min(3), ..Glitch::default() };
                g.slice = (((0.004 + 0.08 * size) * sr) as u32).clamp(16, BUF as u32 - 1);
                g.reps = 1 + (damp * 7.0).round() as u32;
                g.inc = freq / sr;
                g.hold = 1 + (grit * grit * 24.0) as u32;
                g.q = 2f32.powf(15.0 - 12.0 * grit);
                g.lvl = 1.0;
                Eng::Glitch(g)
            }
            _ => {
                let mut t = Thump { f0: freq, depth: 1.0 + 15.0 * m, ..Thump::default() };
                t.pdec = decay_gain(0.003 + 0.08 * (1.0 - damp), sr);
                t.pe = 1.0;
                t.amp = 1.0;
                t.adec = decay_gain(0.08 + 1.4 * size, sr);
                t.drive = 1.0 + 6.0 * grit;
                t.click = (0.0015 * sr) as u32;
                t.clickv = 0.15 + 0.6 * grit;
                Eng::Thump(t)
            }
        };
    }

    /// One sample. Returns 0 and stays off once the voice has decayed.
    #[inline]
    pub fn tick(&mut self) -> f32 {
        let sr = self.sr;
        let vel = self.vel;
        let y = match &mut self.eng {
            Eng::Off => return 0.0,
            Eng::Modal(md) => {
                let mut x = 0.0;
                if md.left > 0 {
                    let k = (md.len - md.left) as f32 + 0.5;
                    // a half-sine contact pulse of unit area
                    x = (PI * k / md.len as f32).sin() * PI / (2.0 * md.len as f32);
                    x *= 1.0 + md.noise * self.rng.bi();
                    md.left -= 1;
                }
                let mut s = 0.0;
                for i in 0..md.n {
                    s += md.modes[i].tick(x * md.amp[i]);
                }
                s * vel * md.norm
            }
            Eng::Str(s) => {
                let buf = &mut self.buf;
                let y = tap(buf, s.w, s.len);
                let mut v = (1.0 - s.b) * y + s.b * s.prev;
                s.prev = y;
                let mut extra = 0.0;
                match s.kind {
                    0 => {
                        let v0 = s.ap[0].tick(v);
                        v = s.ap[1].tick(v0);
                    }
                    1 => {
                        let a = v.abs();
                        if a > s.th {
                            let over = a - s.th;
                            v = v.signum() * (s.th + over * 0.3) + self.rng.bi() * over * 1.5 * s.amount;
                        }
                    }
                    _ => {
                        if v.abs() > s.th && self.rng.uni() < 0.02 * s.amount {
                            s.rattle = 1.0;
                        }
                        s.rattle = fz(s.rattle * 0.996);
                        extra = s.rbp.tick(self.rng.bi() * s.rattle).1 * 0.5 * s.amount;
                    }
                }
                buf[s.w] = fz(v * s.g);
                s.w = (s.w + 1) & (BUF - 1);
                // a rattling snare or paper on a hot pluck can stack past full scale; it saturates instead, as a buzzing
                // bridge does (tanh is linear at ordinary levels, so the plain string is unchanged in shape)
                (y * 0.75 + extra * 0.6).tanh() * 0.95
            }
            Eng::Dust(d) => {
                let mut imp = 0.0;
                if d.t < d.win {
                    d.next -= 1.0;
                    if d.next <= 0.0 {
                        let u = self.rng.uni().max(1e-6);
                        // regular (chaos 0) to exponential gaps (Poisson: Geiger counter, crackle)
                        d.next += d.period * ((1.0 - d.chaos) + d.chaos * -u.ln());
                        let dens = (1.0 - d.t as f32 / d.win as f32).powf(d.fade);
                        imp = (0.5 + 0.5 * self.rng.uni()) * dens * if self.rng.next() & 1 == 0 { 1.0 } else { -1.0 };
                        if d.chaos > 0.05 {
                            let f = (d.base * 2f32.powf(d.chaos * 1.5 * self.rng.bi())).clamp(40.0, sr * 0.45);
                            d.bp.set(f, d.q, sr);
                        }
                    }
                }
                d.t = d.t.saturating_add(1);
                let (_, bp, _) = d.bp.tick(imp);
                (bp * 1.2 + imp * 0.25) * vel
            }
            Eng::Metal(mt) => {
                let mut s = 0.0;
                for i in 0..3 {
                    let mi = 2 * i + 1;
                    let mo = sin_cyc(mt.ph[mi] + mt.beta * mt.fb[i]);
                    mt.fb[i] = mo;
                    s += sin_cyc(mt.ph[2 * i] + mt.index * mo * 0.16);
                    mt.ph[2 * i] = (mt.ph[2 * i] + mt.inc[2 * i]).fract();
                    mt.ph[mi] = (mt.ph[mi] + mt.inc[mi]).fract();
                }
                mt.index = fz(mt.index * mt.idec);
                mt.amp = fz(mt.amp * mt.adec);
                s * mt.amp * vel * 0.3
            }
            Eng::Fric(f) => {
                let t = f.t;
                f.t = f.t.saturating_add(1);
                // the gesture: a rise and fall over its length (a hand that speeds up and slows down). The square root
                // gets the hand moving within a few milliseconds, as a stroke does, rather than easing in from rest
                let u = (t as f32 / f.dur.max(1) as f32).min(1.0);
                let gest = if t < f.dur { (PI * u).sin().max(0.0).sqrt() } else { 0.0 };
                // friction is driven, not struck: noise through a resonant band, ridges through a comb, slips that fall
                // in step with a body mode all pile up (a squeal) to several times one event's ring. The sum saturates
                // rather than running past full scale. The gains are chosen by test (peak < 1), not by ear.
                let y = match f.kind {
                    0 => {
                        f.env = if (t as f32) * f.att < 1.0 { t as f32 * f.att } else { fz(f.env * f.dec) };
                        let n = self.rng.bi();
                        let (_, b1, _) = f.f1.tick(n);
                        let (_, b2, _) = f.f2.tick(n);
                        (b1 + 0.6 * b2) * f.env * vel * 0.6
                    }
                    1 => {
                        let mut x = 0.0;
                        f.acc += f.rate * gest.max(0.02) / sr * (1.0 + f.grit * 0.8 * self.rng.bi());
                        if f.acc >= 1.0 {
                            f.acc -= 1.0;
                            f.sign = -f.sign;
                            x = f.sign * (0.4 + 0.6 * self.rng.uni()) * gest;
                        }
                        x += self.rng.bi() * 0.04 * gest * f.grit;
                        let buf = &mut self.buf;
                        let n = BUF;
                        let dl = f.d;
                        let y = tap(buf, f.w, dl);
                        let v = fz(x + y * f.fb);
                        buf[f.w] = v;
                        f.w = (f.w + 1) % n;
                        let (lp, _, _) = f.tone.tick(v);
                        lp * vel * 0.5
                    }
                    _ => {
                        let mut x = 0.0;
                        if t < f.dur {
                            f.acc += f.rate * gest.max(0.05) / sr;
                            // static friction gives way once the stretch passes its (jittered) threshold
                            if f.acc >= 1.0 {
                                let r = self.rng.uni();
                                x = f.acc.min(2.0) * (0.5 + 0.5 * r) * gest.max(0.2);
                                f.acc *= 0.05 + 0.3 * r * f.grit;
                                f.acc -= f.grit * 0.4 * self.rng.uni();
                            }
                        }
                        let a = f.body[0].tick(x);
                        let b = f.body[1].tick(x);
                        (a + 0.5 * b) * vel * 0.5
                    }
                };
                y.tanh() * 0.95
            }
            Eng::Spring(sp) => {
                let mut x = 0.0;
                if sp.burst > 0 {
                    sp.burst -= 1;
                    x = self.rng.bi() * 0.5;
                }
                sp.wait = sp.wait.saturating_sub(1);
                if sp.can {
                    let o1 = tap(&self.buf2, sp.w & (BUF2 - 1), sp.d1);
                    let o2 = tap(&self.buf2, (sp.w + BUF2 / 2) & (BUF2 - 1), sp.d2);
                    sp.lp[0] = fz(sp.lp[0] + (o1 - sp.lp[0]) * sp.lpc);
                    sp.lp[1] = fz(sp.lp[1] + (o2 - sp.lp[1]) * sp.lpc);
                    // the two delays share one buffer, half a buffer apart (each is shorter than half)
                    let in1 = x + sp.g * (0.7 * sp.lp[0] + 0.3 * sp.lp[1]);
                    let in2 = x * 0.7 + sp.g * (0.3 * sp.lp[0] + 0.7 * sp.lp[1]);
                    let d = sp.drive;
                    let w1 = sp.w & (BUF2 - 1);
                    let w2 = (sp.w + BUF2 / 2) & (BUF2 - 1);
                    self.buf2[w1] = fz((in1 * d).tanh() / d);
                    self.buf2[w2] = fz((in2 * d).tanh() / d);
                    sp.w = (sp.w + 1) & (BUF2 - 1);
                    (o1 + o2) * 0.5 * vel
                } else {
                    let o = tap(&self.buf, sp.w, sp.d1);
                    let mut v = o;
                    for a in sp.ap.iter_mut() {
                        v = a.tick(v);
                    }
                    sp.lp[0] = fz(sp.lp[0] + (v - sp.lp[0]) * sp.lpc);
                    self.buf[sp.w] = fz(x + sp.lp[0] * sp.g);
                    sp.w = (sp.w + 1) & (BUF - 1);
                    // a gentle high-pass: a tank's transducers pass little bass
                    sp.hp = fz(sp.hp + (v - sp.hp) * 0.01);
                    // a kicked tank shakes its output transducer at once as well as down the spring
                    (v - sp.hp + 0.3 * x) * vel * 0.9
                }
            }
            Eng::Glitch(g) => {
                let t = g.t;
                g.t = g.t.saturating_add(1);
                let total = g.slice * g.reps;
                if t >= total {
                    0.0
                } else {
                    let k = t % g.slice;
                    let rep = t / g.slice;
                    let raw = if rep == 0 {
                        let env = 1.0 - k as f32 / g.slice as f32;
                        let s = match g.wave {
                            0 => sin_cyc(g.ph),
                            1 => {
                                if g.ph.fract() < 0.5 {
                                    0.7
                                } else {
                                    -0.7
                                }
                            }
                            2 => self.rng.bi(),
                            _ => sin_cyc(g.ph * (1.0 + 3.0 * env)),
                        };
                        g.ph = (g.ph + g.inc).fract();
                        let v = s * env;
                        self.buf[k as usize] = v;
                        v
                    } else {
                        if k == 0 {
                            g.lvl *= 0.8;
                        }
                        self.buf[k as usize] * g.lvl
                    };
                    // a few samples of fade at each slice end: the stutter's own click, tamed
                    let edge = ((g.slice - k).min(k + 1) as f32 / 24.0).min(1.0);
                    // sample-rate reduction (hold) and bit reduction
                    if g.hcount == 0 {
                        g.held = (raw * g.q).round() / g.q;
                    }
                    g.hcount = (g.hcount + 1) % g.hold.max(1);
                    g.held * edge * vel * 0.8
                }
            }
            Eng::Thump(t) => {
                let f = t.f0 * (1.0 + t.depth * t.pe);
                t.pe = fz(t.pe * t.pdec);
                t.ph = (t.ph + f / sr).fract();
                let mut s = sin_cyc(t.ph) * t.amp;
                t.amp = fz(t.amp * t.adec);
                if t.click > 0 {
                    t.click -= 1;
                    s += self.rng.bi() * t.clickv;
                }
                (s * t.drive).tanh() / t.drive.tanh() * vel * 0.9
            }
        };
        let y = if y.is_finite() { y } else { 0.0 };
        self.age = self.age.saturating_add(1);
        let a = y.abs();
        self.lvl = if a > self.lvl { a } else { self.lvl * self.lvl_fall };
        let mut out = y;
        if self.age > self.max_age {
            self.fade -= self.fade_step;
            if self.fade <= 0.0 {
                self.eng = Eng::Off;
                return 0.0;
            }
            out *= self.fade;
        }
        // over once it has been quiet for a while after the strike (the long engines check their own clocks too)
        if self.age > (0.03 * self.sr) as u32 && self.lvl < SILENT && self.quiet_for_good() {
            self.eng = Eng::Off;
        }
        out
    }

    /// True when nothing more will start sounding by itself (a dust burst between clicks, a gesture still moving).
    fn quiet_for_good(&self) -> bool {
        match &self.eng {
            Eng::Dust(d) => d.t >= d.win,
            Eng::Fric(f) => if f.kind == 0 { f.t as f32 * f.att >= 1.0 } else { f.t >= f.dur },
            Eng::Glitch(g) => g.t >= g.slice * g.reps,
            Eng::Modal(md) => md.left == 0,
            Eng::Spring(sp) => sp.burst == 0 && sp.wait == 0,
            Eng::Thump(t) => t.click == 0,
            _ => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(h: &Hit, secs: f32) -> (Vec<f32>, Option<usize>) {
        let sr = 48_000.0;
        let mut v = Voice::new();
        v.trigger(h, sr);
        let n = (secs * sr) as usize;
        let mut out = Vec::with_capacity(n);
        let mut off_at = None;
        for i in 0..n {
            out.push(v.tick());
            if off_at.is_none() && !v.active() {
                off_at = Some(i);
            }
        }
        (out, off_at)
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    /// Every source, at the corners of its macros: it sounds, stays finite and below 1, decays, and switches off.
    #[test]
    fn every_source_sounds_decays_and_switches_itself_off() {
        for src in 0..NSRC {
            for (m, s, d, g) in [(0.5, 0.5, 0.3, 0.2), (0.0, 0.0, 0.0, 0.0), (1.0, 1.0, 0.0, 1.0), (0.2, 1.0, 1.0, 0.6), (0.9, 0.1, 0.5, 0.9)] {
                let h = Hit { src, freq: BASE_HZ[src], vel: 1.0, material: m, size: s, damp: d, grit: g, seed: 7 };
                let (out, off) = render(&h, MAX_S + 1.0);
                let name = SOURCES[src];
                assert!(out.iter().all(|x| x.is_finite()), "{name} {m} {s} {d} {g}: finite");
                let peak = out.iter().fold(0.0f32, |a, x| a.max(x.abs()));
                assert!(peak < 1.0, "{name} {m} {s} {d} {g}: peak {peak}");
                let early = rms(&out[..4800]);
                assert!(early > 0.002, "{name} {m} {s} {d} {g}: audible in its first 100 ms (rms {early})");
                let off = off.unwrap_or_else(|| panic!("{name} {m} {s} {d} {g}: never switched off"));
                assert!(off as f32 / 48_000.0 <= MAX_S + 0.1, "{name}: off by the cap");
                let tail = &out[out.len() - 4800..];
                assert!(tail.iter().all(|x| *x == 0.0), "{name}: silent once off");
            }
        }
    }

    #[test]
    fn a_short_setting_is_short_and_a_long_one_is_long() {
        for src in 0..NSRC {
            let short = Hit { src, freq: BASE_HZ[src], vel: 0.9, material: 0.5, size: 0.0, damp: 1.0, grit: 0.1, seed: 3 };
            let long = Hit { size: 1.0, damp: 0.0, ..short };
            let (_, a) = render(&short, MAX_S + 1.0);
            let (_, b) = render(&long, MAX_S + 1.0);
            let (a, b) = (a.unwrap(), b.unwrap());
            assert!(b > a, "{}: size up and damp down rings longer ({a} vs {b} samples)", SOURCES[src]);
        }
    }

    #[test]
    fn the_same_seed_is_the_same_sound() {
        for src in 0..NSRC {
            let h = Hit { src, freq: BASE_HZ[src], seed: 99, grit: 0.8, ..Hit::default() };
            assert_eq!(render(&h, 0.5).0, render(&h, 0.5).0, "{}", SOURCES[src]);
        }
    }

    #[test]
    fn mode_ratios_are_the_textbook_ones() {
        let bar = mode_ratios(S_BAR);
        assert!((bar[1] - 2.7565).abs() < 0.001 && (bar[2] - 5.4039).abs() < 0.002, "{bar:?}");
        let bowl = mode_ratios(S_BOWL);
        assert!((bowl[1] - 2.828).abs() < 0.01, "{bowl:?}");
        let plate = mode_ratios(S_PLATE);
        // (1,1) = 1.5, (1,2) = 3, (2,1) = 4.5 in the units above
        assert!((plate[1] - 2.0).abs() < 1e-4 && (plate[2] - 3.0).abs() < 1e-4, "{plate:?}");
        for s in [S_BAR, S_PLATE, S_BOWL, S_SKIN] {
            let r = mode_ratios(s);
            assert!(r.windows(2).all(|w| w[1] >= w[0]), "sorted");
        }
    }

    /// The modal bank rings at its lowest mode: the strongest frequency between 100 and 400 Hz of a long, metallic
    /// BAR strike is the pitch asked for (the second mode, 2.76 times up, lies outside that window).
    #[test]
    fn a_struck_bar_rings_at_its_pitch() {
        let f0 = 220.0f32;
        // size 0.5: no octave shift; material 0.6 so the bar rings for over a second
        let h = Hit { src: S_BAR, freq: f0, vel: 0.5, material: 0.6, size: 0.5, damp: 0.0, grit: 0.0, seed: 1 };
        let (out, _) = render(&h, 0.6);
        let seg = &out[2400..24000];
        // Goertzel power at each whole hertz
        let power = |hz: f32| {
            let c = 2.0 * (2.0 * PI * hz / 48_000.0).cos();
            let (mut s1, mut s2) = (0.0f32, 0.0f32);
            for x in seg {
                let s0 = x + c * s1 - s2;
                s2 = s1;
                s1 = s0;
            }
            s1 * s1 + s2 * s2 - c * s1 * s2
        };
        let best = (100..400).map(|h| h as f32).fold((0.0, 0.0), |(bh, bp), h| {
            let p = power(h);
            if p > bp { (h, p) } else { (bh, bp) }
        });
        assert!((best.0 - f0).abs() < 2.0, "BAR rings at {} Hz, wanted {f0}", best.0);
    }
}
