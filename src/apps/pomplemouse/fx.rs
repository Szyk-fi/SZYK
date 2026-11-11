//! The effect section: chorus / flanger / phaser, a tape echo with wow, flutter and a saturating loop, a plate-ish
//! reverb, the tempo-synced sidechain pump, the master filter sweep and the limiter. Every buffer is sized when the
//! effect is built; processing never allocates and flushes denormals.

use super::dsp::*;
use std::f32::consts::PI;

/// Longest delay buffer sizes assume at most this sample rate; above it times are clamped, never out of range.
pub const MAX_RATE: f32 = 48_000.0;

// ---------------------------------------------------------------- chorus / flanger / phaser

#[derive(Clone, Copy, Debug)]
pub struct ModP {
    /// 0 off, 1 chorus, 2 flanger, 3 phaser
    pub kind: usize,
    pub rate: f32,
    pub depth: f32,
    pub fb: f32,
    pub mix: f32,
    pub sr: f32,
}

pub struct ModFx {
    d: [Delay; 2],
    lfo: f32,
    ap: [[f32; 6]; 2],
    last: [f32; 2],
    lp: [OnePole; 2],
}

impl ModFx {
    pub fn new() -> Self {
        ModFx { d: [Delay::new(4800), Delay::new(4800)], lfo: 0.0, ap: [[0.0; 6]; 2], last: [0.0; 2], lp: [OnePole::default(); 2] }
    }

    pub fn clear(&mut self) {
        self.d[0].clear();
        self.d[1].clear();
        self.ap = [[0.0; 6]; 2];
        self.last = [0.0; 2];
    }

    #[inline]
    pub fn process(&mut self, p: &ModP, l: f32, r: f32) -> (f32, f32) {
        if p.kind == 0 || p.mix <= 0.0 {
            return (l, r);
        }
        self.lfo += p.rate / p.sr;
        if self.lfo >= 1.0 {
            self.lfo -= 1.0;
        }
        let inp = [l, r];
        let mut out = [0.0f32; 2];
        for c in 0..2 {
            let ph = self.lfo + 0.25 * c as f32;
            let x = inp[c];
            out[c] = match p.kind {
                1 => {
                    let m1 = sin_t(ph);
                    let m2 = sin_t(ph + 0.5);
                    let a = (0.0075 + p.depth * 0.0035 * m1) * p.sr;
                    let b = (0.0105 + p.depth * 0.0030 * m2) * p.sr;
                    let wet = (self.d[c].read(a) + self.d[c].read(b)) * 0.5;
                    let wet = self.lp[c].lp(wet, 0.55);
                    self.d[c].push(x);
                    x * (1.0 - p.mix) + wet * p.mix
                }
                2 => {
                    let m = 0.5 + 0.5 * sin_t(ph);
                    let t = (0.0005 + p.depth * 0.004 * m) * p.sr;
                    let wet = self.d[c].read(t);
                    self.d[c].push(flush(x + wet * p.fb.clamp(-0.92, 0.92)));
                    x * (1.0 - p.mix * 0.5) + wet * p.mix
                }
                _ => {
                    let m = 0.5 + 0.5 * sin_t(ph);
                    let f = 260.0 * (p.depth * 4.2 * m).exp2();
                    let t = (PI * f.min(p.sr * 0.4) / p.sr).tan();
                    let a = (t - 1.0) / (t + 1.0);
                    let mut y = x + self.last[c] * p.fb.clamp(-0.9, 0.9);
                    for s in 0..6 {
                        let v = a * y + self.ap[c][s];
                        self.ap[c][s] = flush(y - a * v);
                        y = v;
                    }
                    self.last[c] = flush(y);
                    x * (1.0 - p.mix) + (x + y) * 0.5 * p.mix
                }
            };
        }
        (out[0], out[1])
    }
}

// ---------------------------------------------------------------- tape echo

#[derive(Clone, Copy, Debug)]
pub struct EchoP {
    pub mix: f32,
    pub time: f32,
    pub fb: f32,
    pub tone: f32,
    pub wow: f32,
    pub drive: f32,
    /// bit mask of the three playback heads
    pub heads: u32,
    pub sr: f32,
}

pub struct TapeEcho {
    d: [Delay; 2],
    t_cur: f32,
    wow_ph: f32,
    flut_ph: f32,
    lp: [OnePole; 2],
    hp: [OnePole; 2],
    rng: Rng,
    wob: f32,
    /// tape position in turns, driven by the tape speed
    pub reel: f32,
    /// the loudness of what the heads play back
    pub level: f32,
}

impl TapeEcho {
    pub fn new() -> Self {
        let n = (MAX_RATE * 3.9) as usize;
        TapeEcho { d: [Delay::new(n), Delay::new(n)], t_cur: 0.3, wow_ph: 0.0, flut_ph: 0.0, lp: [OnePole::default(); 2], hp: [OnePole::default(); 2], rng: Rng::new(99), wob: 0.0, reel: 0.0, level: 0.0 }
    }

    pub fn clear(&mut self) {
        self.d[0].clear();
        self.d[1].clear();
        self.level = 0.0;
    }

    /// Returns the wet signal (already scaled by the mix); the caller adds it to the dry.
    #[inline]
    pub fn process(&mut self, p: &EchoP, l: f32, r: f32) -> (f32, f32) {
        // the delay time glides like a tape slowing down or speeding up
        self.t_cur += (p.time - self.t_cur) * (1.0 - (-1.0 / (0.12 * p.sr)).exp());
        self.wow_ph += 0.55 / p.sr;
        self.flut_ph += 7.3 / p.sr;
        if self.wow_ph >= 1.0 {
            self.wow_ph -= 1.0;
        }
        if self.flut_ph >= 1.0 {
            self.flut_ph -= 1.0;
        }
        self.wob += (self.rng.next() - self.wob) * 0.0005;
        let wobble = (sin_t(self.wow_ph) * 0.0016 + sin_t(self.flut_ph) * 0.00025 + self.wob * 0.0006) * p.wow;
        let base = (self.t_cur + wobble).max(0.005);
        let heads = [(p.heads & 1) != 0, (p.heads & 2) != 0, (p.heads & 4) != 0];
        let nh = heads.iter().filter(|h| **h).count().max(1) as f32;
        let norm = 1.0 / nh.sqrt();
        let tone_hz = 1200.0 * (p.tone * 3.3).exp2();
        let a_lp = pole_a(tone_hz, p.sr);
        let a_hp = pole_a(110.0, p.sr);
        let inp = [l, r];
        let mut wet = [0.0f32; 2];
        for c in 0..2 {
            let skew = if c == 1 { 1.0 + 0.012 } else { 1.0 };
            let mut s = 0.0;
            for (k, on) in heads.iter().enumerate() {
                if *on {
                    s += self.d[c].read(base * skew * (k + 1) as f32 * p.sr);
                }
            }
            s *= norm;
            wet[c] = s;
            // the loop: head signal back through the tape's saturation, bandwidth and low cut
            // the loop gain is the feedback knob however many heads play; the drive only bends what is large
            let g = 1.0 + p.drive * 2.5;
            let mut f = s * norm * nh.sqrt() / nh * p.fb.clamp(0.0, 1.05);
            f = tanh_f(f * g) / g;
            f = self.lp[c].lp(f, a_lp);
            f = self.hp[c].hp(f, a_hp);
            let w = flush(inp[c] + f);
            self.d[c].push(if w.is_finite() { w } else { 0.0 });
        }
        let lvl = (wet[0].abs() + wet[1].abs()) * 0.5;
        self.level += (lvl - self.level) * 0.001;
        self.reel += (0.35 + 0.18 / base.max(0.05)) * (1.0 + 0.1 * sin_t(self.wow_ph) * p.wow) / p.sr;
        if self.reel >= 1.0 {
            self.reel -= 1.0;
        }
        (wet[0] * p.mix, wet[1] * p.mix)
    }
}

// ---------------------------------------------------------------- reverb

struct Comb {
    buf: Vec<f32>,
    idx: usize,
    len: usize,
    store: f32,
}
struct Allpass {
    buf: Vec<f32>,
    idx: usize,
    len: usize,
}

const COMBS: [usize; 8] = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
const ALLP: [usize; 4] = [556, 441, 341, 225];
const SPREAD: usize = 23;

pub struct Reverb {
    c: [Vec<Comb>; 2],
    a: [Vec<Allpass>; 2],
}

impl Reverb {
    pub fn new() -> Self {
        let scale = MAX_RATE / 44_100.0 * 1.1;
        let mk = |ch: usize| {
            (
                COMBS.iter().map(|n| { let m = ((*n + ch * SPREAD) as f32 * scale) as usize + 1; Comb { buf: vec![0.0; m], idx: 0, len: m, store: 0.0 } }).collect::<Vec<_>>(),
                ALLP.iter().map(|n| { let m = ((*n + ch * SPREAD) as f32 * scale) as usize + 1; Allpass { buf: vec![0.0; m], idx: 0, len: m } }).collect::<Vec<_>>(),
            )
        };
        let (c0, a0) = mk(0);
        let (c1, a1) = mk(1);
        Reverb { c: [c0, c1], a: [a0, a1] }
    }

    /// Sets the effective buffer lengths for the sample rate (no allocation).
    pub fn set_rate(&mut self, sr: f32) {
        let k = sr / 44_100.0;
        for ch in 0..2 {
            for (i, c) in self.c[ch].iter_mut().enumerate() {
                c.len = (((COMBS[i] + ch * SPREAD) as f32 * k) as usize).clamp(8, c.buf.len());
                c.idx %= c.len;
            }
            for (i, a) in self.a[ch].iter_mut().enumerate() {
                a.len = (((ALLP[i] + ch * SPREAD) as f32 * k) as usize).clamp(8, a.buf.len());
                a.idx %= a.len;
            }
        }
    }

    pub fn clear(&mut self) {
        for ch in 0..2 {
            for c in self.c[ch].iter_mut() {
                c.buf.iter_mut().for_each(|v| *v = 0.0);
                c.store = 0.0;
            }
            for a in self.a[ch].iter_mut() {
                a.buf.iter_mut().for_each(|v| *v = 0.0);
            }
        }
    }

    /// Returns the wet pair (before the mix).
    #[inline]
    pub fn process(&mut self, size: f32, damp: f32, l: f32, r: f32) -> (f32, f32) {
        let fb = 0.70 + size.clamp(0.0, 1.0) * 0.28;
        let dp = (damp * 0.8).clamp(0.0, 0.9);
        let inp = (l + r) * 0.015;
        let mut out = [0.0f32; 2];
        for ch in 0..2 {
            let mut s = 0.0;
            for c in self.c[ch].iter_mut() {
                let o = c.buf[c.idx];
                c.store = flush(o * (1.0 - dp) + c.store * dp);
                c.buf[c.idx] = flush(inp + c.store * fb);
                c.idx += 1;
                if c.idx >= c.len {
                    c.idx = 0;
                }
                s += o;
            }
            for a in self.a[ch].iter_mut() {
                let b = a.buf[a.idx];
                let o = -s + b;
                a.buf[a.idx] = flush(s + b * 0.5);
                a.idx += 1;
                if a.idx >= a.len {
                    a.idx = 0;
                }
                s = o;
            }
            out[ch] = s;
        }
        (out[0], out[1])
    }
}

// ---------------------------------------------------------------- the pump

/// Tempo-synced sidechain ducking: a trigger (the kick, or the clock) pulls the gain down and it swells back.
pub struct Pump {
    t: f32,
    g: f32,
    pub duck: f32,
}

impl Pump {
    pub fn new() -> Self {
        Pump { t: 10.0, g: 1.0, duck: 0.0 }
    }
    pub fn trigger(&mut self) {
        self.t = 0.0;
    }
    pub fn clear(&mut self) {
        self.t = 10.0;
        self.g = 1.0;
        self.duck = 0.0;
    }
    /// The gain for the next sample. `depth` 0..1, `rel` seconds, `curve` 0..1 (higher recovers later).
    #[inline]
    pub fn gain(&mut self, depth: f32, rel: f32, curve: f32, sr: f32) -> f32 {
        self.t += 1.0 / sr;
        let x = (self.t / rel.max(0.02)).min(1.0);
        let ease = x.powf(0.45 + curve * 2.4);
        let target = 1.0 - depth.clamp(0.0, 1.0) * (1.0 - ease);
        // a quick attack so the duck is not a click
        let a = if target < self.g { 1.0 - (-1.0 / (0.0025 * sr)).exp() } else { 1.0 };
        self.g += (target - self.g) * a;
        self.duck = 1.0 - self.g;
        self.g
    }
}

// ---------------------------------------------------------------- master filter sweep

pub struct Sweep {
    f: [Svf; 2],
    cur: f32,
    n: u32,
    lp_mode: bool,
    engaged: f32,
}

impl Sweep {
    pub fn new() -> Self {
        Sweep { f: [Svf::default(); 2], cur: 0.0, n: 0, lp_mode: true, engaged: 0.0 }
    }
    pub fn clear(&mut self) {
        self.f[0].clear();
        self.f[1].clear();
    }
    /// `x` -1..1: below zero a lowpass closing from 20 kHz to 110 Hz, above a highpass rising from 20 Hz to 5 kHz.
    #[inline]
    pub fn process(&mut self, x: f32, res: f32, sr: f32, l: f32, r: f32) -> (f32, f32) {
        self.cur += (x - self.cur) * 0.003;
        self.engaged += ((if self.cur.abs() > 0.02 { 1.0 } else { 0.0 }) - self.engaged) * 0.01;
        if self.engaged < 0.002 {
            return (l, r);
        }
        if self.n % 16 == 0 {
            let q = 0.7 + res * 7.0;
            let (fc, lp) = if self.cur < 0.0 { (20_000.0 * (110.0f32 / 20_000.0).powf(-self.cur), true) } else { (20.0 * (250.0f32).powf(self.cur), false) };
            self.lp_mode = lp;
            self.f[0].set(fc, q, sr);
            self.f[1].set(fc, q, sr);
        }
        self.n = self.n.wrapping_add(1);
        let (a, b) = (self.f[0].run(l), self.f[1].run(r));
        let (yl, yr) = if self.lp_mode { (a.0, b.0) } else { (a.2, b.2) };
        // compensate the resonant gain a little so a sweep never jumps in level
        let comp = 1.0 / (1.0 + res * 0.8);
        (l + (yl * comp - l) * self.engaged, r + (yr * comp - r) * self.engaged)
    }
}

// ---------------------------------------------------------------- limiter

const LA: usize = 64;

pub struct Limiter {
    buf: [[f32; 2]; LA],
    req: [f32; LA],
    w: usize,
    g: f32,
    pub reduction: f32,
}

impl Limiter {
    pub fn new() -> Self {
        Limiter { buf: [[0.0; 2]; LA], req: [1.0; LA], w: 0, g: 1.0, reduction: 0.0 }
    }
    pub fn clear(&mut self) {
        self.buf = [[0.0; 2]; LA];
        self.req = [1.0; LA];
        self.g = 1.0;
    }
    /// Look-ahead peak limiter: the output never exceeds `ceil`.
    #[inline]
    pub fn process(&mut self, ceil: f32, l: f32, r: f32) -> (f32, f32) {
        let pk = l.abs().max(r.abs());
        let need = if pk > ceil { ceil / pk } else { 1.0 };
        let old = self.buf[self.w];
        self.buf[self.w] = [l, r];
        self.req[self.w] = need;
        self.w = (self.w + 1) % LA;
        let mut m = 1.0f32;
        for v in self.req.iter() {
            m = m.min(*v);
        }
        let a = if m < self.g { 0.09 } else { 0.0006 };
        self.g += (m - self.g) * a;
        self.reduction = 1.0 - self.g;
        let (ol, or) = (old[0] * self.g, old[1] * self.g);
        (ol.clamp(-ceil, ceil), or.clamp(-ceil, ceil))
    }
}
