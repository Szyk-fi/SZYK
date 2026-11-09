//! EMCEE's voice: a formant synthesiser that babbles syllables -- the sound of a flow without words. It is a small
//! Klatt-style model: a glottal pulse train (Rosenberg shape, with jitter, shimmer and optional vocal fry) feeds a
//! cascade of five two-pole resonators for the vowel; consonants are shaped noise bursts, frication, nasal hums and
//! formant glides built from a table; breaths are filtered noise. Everything runs sample by sample on fixed state:
//! no allocation, no locks, no tables built at run time.
//!
//! It makes vowel-and-consonant shapes only. There is no text, no phoneme dictionary and no recording inside, and
//! nothing here models a particular person's voice: the four voice types are generic tract sizes.
//!
//! The control rate is every 16 samples (segment timing, smoothing, resonator coefficients); the audio rate is
//! only the oscillator, the five resonators and the noise.
#![allow(dead_code)]

use super::flow::*;
use std::f32::consts::{PI, TAU};

pub const VOICE_NAMES: [&str; 4] = ["LOW", "MID", "HIGH", "RASP"];
pub const VOICE_ABOUT: [&str; 4] = ["deep chest, long tract", "mid, the plain speaking range", "bright, short tract", "mid with fry and air"];
const CTL: u32 = 16;

struct VType {
    f0: f32,
    fscale: f32,
    oq: f32,
    breathy: f32,
    jitter: f32,
    fry: f32,
}
const VTYPES: [VType; 4] = [
    VType { f0: 100.0, fscale: 0.94, oq: 0.55, breathy: 0.02, jitter: 0.004, fry: 0.10 },
    VType { f0: 135.0, fscale: 1.00, oq: 0.60, breathy: 0.03, jitter: 0.004, fry: 0.0 },
    VType { f0: 205.0, fscale: 1.17, oq: 0.65, breathy: 0.05, jitter: 0.004, fry: 0.0 },
    VType { f0: 125.0, fscale: 1.00, oq: 0.50, breathy: 0.20, jitter: 0.020, fry: 0.35 },
];

/// F1, F2, F3 in Hz for an average adult tract.
pub const VOWELS: [[f32; 3]; N_VOWELS] = [
    [730.0, 1090.0, 2440.0], // ah
    [530.0, 1840.0, 2480.0], // eh
    [270.0, 2290.0, 3010.0], // ee
    [570.0, 840.0, 2410.0],  // oh
    [300.0, 870.0, 2240.0],  // oo
    [660.0, 1720.0, 2410.0], // ae
    [640.0, 1190.0, 2390.0], // uh
    [490.0, 1350.0, 1690.0], // er
    [390.0, 1990.0, 2550.0], // ih
    [590.0, 880.0, 2540.0],  // aw
];
const BW: [f32; 5] = [70.0, 90.0, 130.0, 250.0, 350.0];

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    None,
    StopVl,
    StopVd,
    FricVl,
    FricVd,
    Nasal,
    Approx,
    Aspir,
}

struct Cons {
    kind: Kind,
    locus: [f32; 3],
    fc: f32,
    bw: f32,
    gain: f32,
}
const fn cons(kind: Kind, locus: [f32; 3], fc: f32, bw: f32, gain: f32) -> Cons {
    Cons { kind, locus, fc, bw, gain }
}
const CONS: [Cons; N_CONS] = [
    cons(Kind::None, [0.0; 3], 0.0, 0.0, 0.0),
    cons(Kind::StopVl, [400.0, 800.0, 2200.0], 1100.0, 1200.0, 0.8), // p
    cons(Kind::StopVl, [400.0, 1800.0, 2700.0], 4300.0, 2400.0, 1.0), // t
    cons(Kind::StopVl, [400.0, 1500.0, 2300.0], 2100.0, 1500.0, 0.9), // k
    cons(Kind::StopVd, [250.0, 800.0, 2200.0], 900.0, 1100.0, 0.6),  // b
    cons(Kind::StopVd, [250.0, 1700.0, 2600.0], 3900.0, 2200.0, 0.7), // d
    cons(Kind::StopVd, [250.0, 1400.0, 2300.0], 1900.0, 1400.0, 0.65), // g
    cons(Kind::FricVl, [0.0; 3], 6500.0, 2600.0, 1.0),               // s
    cons(Kind::FricVl, [0.0; 3], 3300.0, 1800.0, 1.0),               // sh
    cons(Kind::FricVl, [0.0; 3], 5200.0, 4200.0, 0.45),              // f
    cons(Kind::FricVd, [250.0, 1700.0, 2600.0], 6200.0, 2600.0, 0.8), // z
    cons(Kind::Nasal, [250.0, 1100.0, 2200.0], 0.0, 0.0, 0.0),       // m
    cons(Kind::Nasal, [250.0, 1600.0, 2500.0], 0.0, 0.0, 0.0),       // n
    cons(Kind::Approx, [360.0, 1200.0, 2700.0], 0.0, 0.0, 0.0),      // l
    cons(Kind::Approx, [350.0, 1250.0, 1600.0], 0.0, 0.0, 0.0),      // r
    cons(Kind::Approx, [300.0, 700.0, 2200.0], 0.0, 0.0, 0.0),       // w
    cons(Kind::Approx, [280.0, 2200.0, 3000.0], 0.0, 0.0, 0.0),      // y
    cons(Kind::Aspir, [0.0; 3], 0.0, 0.0, 0.0),                      // h
    cons(Kind::FricVd, [250.0, 1400.0, 2400.0], 4800.0, 3500.0, 0.4), // v
];

#[derive(Clone, Copy)]
pub struct Evt {
    /// Syllable length in samples (onset to nominal end); the voice adds its own release.
    pub dur: u32,
    pub f0: f32,
    pub v1: u8,
    pub v2: u8,
    pub onset: u8,
    pub coda: u8,
    /// 0..1
    pub vel: f32,
    pub accent: bool,
    pub adlib: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub struct VoiceParams {
    pub vtype: u8,
    /// 0..1, 0.5 = the type as it is; larger is a longer tract (lower formants, lower pitch).
    pub size: f32,
    pub grit: f32,
    /// 0..1 spectral tilt.
    pub bright: f32,
    pub glide_ms: f32,
    pub breathy: f32,
}

impl VoiceParams {
    pub const fn plain() -> VoiceParams {
        VoiceParams { vtype: 1, size: 0.5, grit: 0.0, bright: 0.5, glide_ms: 16.0, breathy: 0.0 }
    }
    /// Formant scale for this type and size.
    pub fn fscale(&self) -> f32 {
        VTYPES[(self.vtype as usize).min(3)].fscale * 2f32.powf(-(self.size.clamp(0.0, 1.0) - 0.5) * 0.7)
    }
    /// The speaking centre pitch, Hz.
    pub fn centre_hz(&self) -> f32 {
        VTYPES[(self.vtype as usize).min(3)].f0 * 2f32.powf(-(self.size.clamp(0.0, 1.0) - 0.5) * 0.5)
    }
}

#[derive(Clone, Copy)]
struct Res {
    a: f32,
    b: f32,
    c: f32,
    y1: f32,
    y2: f32,
}
impl Res {
    const fn new() -> Res {
        Res { a: 1.0, b: 0.0, c: 0.0, y1: 0.0, y2: 0.0 }
    }
    fn set(&mut self, f: f32, bw: f32, sr: f32) {
        let f = f.clamp(60.0, 0.45 * sr);
        let r = (-PI * bw / sr).exp();
        self.c = -r * r;
        self.b = 2.0 * r * (TAU * f / sr).cos();
        self.a = 1.0 - self.b - self.c;
    }
    #[inline]
    fn tick(&mut self, x: f32) -> f32 {
        let y = self.a * x + self.b * self.y1 + self.c * self.y2;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

#[derive(Clone, Copy)]
struct Seg {
    n: u32,
    av: f32,
    /// aspiration through the vowel filter
    ac: f32,
    /// parallel noise (bursts, frication)
    an: f32,
    fc: f32,
    bw: f32,
    /// formant targets; f[0] == 0 holds the current ones
    f: [f32; 3],
    nasal: bool,
    /// voicing smoothing time in ms (0 = the default 3.5): closures cut fast, releases fade
    tau: f32,
}
const SEG0: Seg = Seg { n: 0, av: 0.0, ac: 0.0, an: 0.0, fc: 3000.0, bw: 2000.0, f: [0.0; 3], nasal: false, tau: 0.0 };

pub struct Voice {
    sr: f32,
    // glottal source
    phase: f32,
    inc_mult: f32,
    amp_mult: f32,
    odd: bool,
    g_prev: f32,
    tilt: f32,
    tilt_y: f32,
    rng: u32,
    // vowel filter
    res: [Res; 5],
    f_cur: [f32; 5],
    f_tgt: [f32; 5],
    bw_cur: [f32; 5],
    // consonant noise filter
    nres: Res,
    nbw: f32,
    fc: f32,
    // controls (smoothed at control rate)
    f0_cur: f32,
    f0_tgt: f32,
    av: f32,
    av_tgt: f32,
    av_tau: f32,
    bw_scale: f32,
    bw_tgt: f32,
    ac: f32,
    ac_tgt: f32,
    an: f32,
    an_tgt: f32,
    // timeline
    segs: [Seg; 10],
    nseg: usize,
    seg_i: usize,
    seg_left: i32,
    active: bool,
    ctl_n: u32,
    scale: f32,
    // breath
    br_left: u32,
    br_total: u32,
    br_level: f32,
    br_res: Res,
    // last block's analysis for the screen
    pub level_peak: f32,
}

impl Voice {
    pub fn new(sr: f32, seed: u32) -> Voice {
        let mut v = Voice {
            sr,
            phase: 0.0,
            inc_mult: 1.0,
            amp_mult: 1.0,
            odd: false,
            g_prev: 0.0,
            tilt: 0.0,
            tilt_y: 0.0,
            rng: seed.max(1) | 1,
            res: [Res::new(); 5],
            f_cur: [500.0, 1500.0, 2500.0, 3300.0, 3750.0],
            f_tgt: [500.0, 1500.0, 2500.0, 3300.0, 3750.0],
            bw_cur: BW,
            nres: Res::new(),
            nbw: 2000.0,
            fc: 3000.0,
            f0_cur: 130.0,
            f0_tgt: 130.0,
            av: 0.0,
            av_tgt: 0.0,
            av_tau: 3.5,
            bw_scale: 1.0,
            bw_tgt: 1.0,
            ac: 0.0,
            ac_tgt: 0.0,
            an: 0.0,
            an_tgt: 0.0,
            segs: [SEG0; 10],
            nseg: 0,
            seg_i: 0,
            seg_left: 0,
            active: false,
            ctl_n: 0,
            scale: 1.0,
            br_left: 0,
            br_total: 1,
            br_level: 0.0,
            br_res: Res::new(),
            level_peak: 0.0,
        };
        v.br_res.set(2300.0, 3200.0, sr);
        v.refresh_filters();
        v
    }

    pub fn set_sr(&mut self, sr: f32) {
        self.sr = sr;
        self.br_res.set(2300.0, 3200.0, sr);
        self.refresh_filters();
    }

    pub fn reset(&mut self) {
        self.active = false;
        self.av = 0.0;
        self.av_tgt = 0.0;
        self.ac = 0.0;
        self.an = 0.0;
        self.ac_tgt = 0.0;
        self.an_tgt = 0.0;
        self.br_left = 0;
        for r in self.res.iter_mut().chain(std::iter::once(&mut self.nres)) {
            r.y1 = 0.0;
            r.y2 = 0.0;
        }
    }

    #[inline]
    fn noise(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        (x >> 8) as f32 / 8_388_608.0 - 1.0
    }

    fn refresh_filters(&mut self) {
        for i in 0..5 {
            self.res[i].set(self.f_cur[i], self.bw_cur[i], self.sr);
        }
        self.nres.set(self.fc, self.nbw, self.sr);
    }

    /// Formants as they are now (F1, F2), for the screen.
    pub fn formants(&self) -> (f32, f32) {
        (self.f_cur[0], self.f_cur[1])
    }
    /// Voicing level as it is now, 0..1-ish.
    pub fn voicing(&self) -> f32 {
        self.av
    }
    pub fn busy(&self) -> bool {
        self.active || self.av > 0.001 || self.an > 0.001 || self.br_left > 0
    }

    pub fn breath(&mut self, level: f32, ms: f32) {
        self.br_total = ((ms * 0.001 * self.sr) as u32).max(64);
        self.br_left = self.br_total;
        self.br_level = level.clamp(0.0, 1.0);
    }

    /// Starts a syllable. A new one cuts the old one's tail (the voice is monophonic).
    pub fn trigger(&mut self, e: &Evt, vp: &VoiceParams) {
        let sr = self.sr;
        let ms = |x: f32| ((x * 0.001 * sr) as u32).max(1);
        let fs = vp.fscale();
        self.scale = fs;
        let v1 = VOWELS[(e.v1 as usize).min(N_VOWELS - 1)].map(|x| x * fs);
        let v2 = VOWELS[(e.v2 as usize).min(N_VOWELS - 1)].map(|x| x * fs);
        let amp = ((0.40 + 0.60 * e.vel.clamp(0.0, 1.0)) * if e.accent { 1.12 } else { 1.0 } * if e.adlib { 1.05 } else { 1.0 }).min(1.2);
        let t = e.dur.max(ms(28.0));
        let mut segs = [SEG0; 10];
        let mut n = 0usize;
        let push = |s: Seg, segs: &mut [Seg; 10], n: &mut usize| {
            if *n < 10 {
                segs[*n] = s;
                *n += 1;
            }
        };
        // ---- onset ----
        let oc = &CONS[(e.onset as usize).min(N_CONS - 1)];
        let on_start = n;
        match oc.kind {
            Kind::None => {}
            Kind::StopVl => {
                push(Seg { n: ms(12.0), f: oc.locus.map(|x| x * fs), tau: 1.2, ..SEG0 }, &mut segs, &mut n);
                push(Seg { n: ms(9.0), an: oc.gain, fc: oc.fc * fs.sqrt(), bw: oc.bw, f: oc.locus.map(|x| x * fs), ..SEG0 }, &mut segs, &mut n);
                push(Seg { n: ms(14.0), ac: 0.9, av: 0.25 * amp, ..SEG0 }, &mut segs, &mut n);
            }
            Kind::StopVd => {
                push(Seg { n: ms(10.0), av: 0.22 * amp, f: [250.0 * fs, oc.locus[1] * fs, oc.locus[2] * fs], nasal: true, ..SEG0 }, &mut segs, &mut n);
                push(Seg { n: ms(8.0), an: oc.gain * 0.6, fc: oc.fc * fs.sqrt(), bw: oc.bw, av: 0.4 * amp, ..SEG0 }, &mut segs, &mut n);
            }
            Kind::FricVl => push(Seg { n: ms(58.0), an: oc.gain, fc: oc.fc * fs.sqrt(), bw: oc.bw, f: [300.0 * fs, 1500.0 * fs, 2500.0 * fs], ..SEG0 }, &mut segs, &mut n),
            Kind::FricVd => push(Seg { n: ms(50.0), an: oc.gain * 0.55, av: 0.40 * amp, fc: oc.fc * fs.sqrt(), bw: oc.bw, f: oc.locus.map(|x| x * fs), ..SEG0 }, &mut segs, &mut n),
            Kind::Nasal => push(Seg { n: ms(46.0), av: 0.55 * amp, f: oc.locus.map(|x| x * fs), nasal: true, ..SEG0 }, &mut segs, &mut n),
            Kind::Approx => push(Seg { n: ms(42.0), av: 0.85 * amp, f: oc.locus.map(|x| x * fs), ..SEG0 }, &mut segs, &mut n),
            Kind::Aspir => push(Seg { n: ms(40.0), ac: 1.0, f: v1, ..SEG0 }, &mut segs, &mut n),
        }
        let on_end = n;
        // ---- coda ----
        let cc = &CONS[(e.coda as usize).min(N_CONS - 1)];
        let co_start = n;
        // nucleus goes between; the coda is appended after it below, so remember it
        let mut coda_segs = [SEG0; 3];
        let mut nc = 0usize;
        let cpush = |s: Seg, c: &mut [Seg; 3], k: &mut usize| {
            if *k < 3 {
                c[*k] = s;
                *k += 1;
            }
        };
        match cc.kind {
            Kind::StopVl | Kind::StopVd => {
                cpush(Seg { n: ms(14.0), tau: 1.2, ..SEG0 }, &mut coda_segs, &mut nc);
                cpush(Seg { n: ms(10.0), an: cc.gain * 0.7, fc: cc.fc * fs.sqrt(), bw: cc.bw, ..SEG0 }, &mut coda_segs, &mut nc);
            }
            Kind::FricVl | Kind::FricVd => cpush(Seg { n: ms(52.0), an: cc.gain * 0.8, fc: cc.fc * fs.sqrt(), bw: cc.bw, av: if cc.kind == Kind::FricVd { 0.3 * amp } else { 0.0 }, ..SEG0 }, &mut coda_segs, &mut nc),
            Kind::Nasal => cpush(Seg { n: ms(40.0), av: 0.5 * amp, f: cc.locus.map(|x| x * fs), nasal: true, ..SEG0 }, &mut coda_segs, &mut nc),
            _ => {}
        }
        let _ = (co_start, on_start);
        // ---- scale the consonants so they never take more than ~55% of a short syllable ----
        let on_n: u32 = segs[..on_end].iter().map(|s| s.n).sum();
        let co_n: u32 = coda_segs[..nc].iter().map(|s| s.n).sum();
        let k = ((0.55 * t as f32) / (on_n + co_n).max(1) as f32).min(1.0);
        if k < 1.0 {
            for s in segs[..on_end].iter_mut().chain(coda_segs[..nc].iter_mut()) {
                s.n = ((s.n as f32 * k) as u32).max(1);
            }
        }
        let on_n: u32 = segs[..on_end].iter().map(|s| s.n).sum();
        let co_n: u32 = coda_segs[..nc].iter().map(|s| s.n).sum();
        let nuc = t.saturating_sub(on_n + co_n).max(ms(12.0));
        // ---- nucleus: one vowel, or a glide from the first to the second ----
        if e.v2 != e.v1 && nuc > ms(60.0) {
            push(Seg { n: nuc / 2, av: amp, f: v1, ..SEG0 }, &mut segs, &mut n);
            push(Seg { n: nuc - nuc / 2, av: amp * 0.95, f: v2, ..SEG0 }, &mut segs, &mut n);
        } else {
            push(Seg { n: nuc, av: amp, f: v1, ..SEG0 }, &mut segs, &mut n);
        }
        for s in &coda_segs[..nc] {
            push(*s, &mut segs, &mut n);
        }
        // release
        let rel = if e.adlib { 70.0 } else if nuc > ms(120.0) { 45.0 } else { 26.0 };
        push(Seg { n: ms(rel), av: 0.0, tau: rel * 0.3, ..SEG0 }, &mut segs, &mut n);
        self.segs = segs;
        self.nseg = n;
        self.seg_i = 0;
        self.seg_left = 0;
        self.active = true;
        self.f0_tgt = e.f0.clamp(40.0, 1200.0);
        self.begin_seg();
    }

    fn begin_seg(&mut self) {
        while self.seg_i < self.nseg {
            let s = self.segs[self.seg_i];
            self.seg_left += s.n as i32;
            self.av_tgt = s.av;
            self.av_tau = if s.tau > 0.0 { s.tau } else { 3.5 };
            self.ac_tgt = s.ac;
            self.an_tgt = s.an;
            if s.an > 0.0 {
                self.fc = s.fc;
                self.nbw = s.bw.max(300.0);
            }
            if s.f[0] > 0.0 {
                self.f_tgt[0] = s.f[0];
                self.f_tgt[1] = s.f[1];
                self.f_tgt[2] = s.f[2];
                self.f_tgt[3] = 3300.0 * self.scale;
                self.f_tgt[4] = 3750.0 * self.scale;
            }
            // a nasal murmur and a stop's closure damp the whole tract: broad, quickly dying resonances
            self.bw_tgt = if s.nasal { 2.0 } else if s.tau > 0.0 && s.tau < 2.0 { 6.0 } else { 1.0 };
            if self.seg_left > 0 {
                return;
            }
            self.seg_i += 1;
        }
        self.active = false;
        self.av_tgt = 0.0;
        self.ac_tgt = 0.0;
        self.an_tgt = 0.0;
    }

    fn ctl(&mut self, vp: &VoiceParams) {
        let sr = self.sr;
        let k = |tau_ms: f32| 1.0 - (-(CTL as f32) / (sr * tau_ms * 0.001)).exp();
        // segment clock
        if self.active {
            self.seg_left -= CTL as i32;
            while self.active && self.seg_left <= 0 {
                self.seg_i += 1;
                self.begin_seg();
            }
        }
        // smoothing
        let ka = k(self.av_tau);
        self.av += (self.av_tgt - self.av) * ka;
        self.ac += (self.ac_tgt - self.ac) * k(2.0);
        self.an += (self.an_tgt - self.an) * k(0.8);
        let kf = k(11.0);
        for i in 0..5 {
            self.f_cur[i] += (self.f_tgt[i] - self.f_cur[i]) * kf;
        }
        self.f0_cur += (self.f0_tgt - self.f0_cur) * k(vp.glide_ms.max(0.5));
        self.bw_scale += (self.bw_tgt - self.bw_scale) * 0.5;
        for i in 0..5 {
            self.bw_cur[i] = BW[i] * self.bw_scale;
        }
        self.refresh_filters();
        // brightness: one-pole tilt cutoff 1.5k .. 12k
        let fc = 1500.0 * 2f32.powf(vp.bright.clamp(0.0, 1.0) * 3.0);
        self.tilt = 1.0 - (-TAU * fc / sr).exp();
        if !self.active && self.av < 0.0005 && self.an < 0.0005 && self.ac < 0.0005 {
            self.av = 0.0;
        }
    }

    /// One output sample.
    #[inline]
    pub fn next(&mut self, vp: &VoiceParams) -> f32 {
        if self.ctl_n == 0 {
            self.ctl(vp);
        }
        self.ctl_n = (self.ctl_n + 1) % CTL;
        let vt = &VTYPES[(vp.vtype as usize).min(3)];
        // glottal source
        let mut out = 0.0;
        let busy_v = self.av > 1e-4 || self.ac > 1e-4;
        let busy_n = self.an > 1e-4;
        if busy_v || self.br_left > 0 || busy_n {
            self.phase += self.f0_cur * self.inc_mult / self.sr;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
                let j = vt.jitter + vp.grit * 0.035;
                let sh = 0.03 + vp.grit * 0.18;
                let fry = (vt.fry + vp.grit * 0.45).min(0.9);
                self.odd = !self.odd;
                let r1 = self.noise();
                let r2 = self.noise();
                self.inc_mult = (1.0 + r1 * j) * if fry > 0.0 { if self.odd { 1.0 + fry * 0.55 } else { 1.0 - fry * 0.3 } } else { 1.0 };
                self.amp_mult = (1.0 + r2 * sh) * if fry > 0.0 && self.odd { 1.0 - 0.5 * fry } else { 1.0 };
            }
            let oq = vt.oq;
            let tp = 0.62 * oq;
            let tn = 0.38 * oq;
            let p = self.phase;
            let g = if p < tp {
                0.5 * (1.0 - (PI * p / tp).cos())
            } else if p < tp + tn {
                ((PI * (p - tp)) / (2.0 * tn)).cos()
            } else {
                0.0
            };
            let d = (g - self.g_prev) * 28.0;
            self.g_prev = g;
            let src = d * self.av * self.amp_mult;
            // tilt
            self.tilt_state_update(src);
            let asp_amt = vt.breathy + vp.breathy * 0.3 + vp.grit * 0.04;
            let asp = self.noise() * (self.ac * 0.9 + asp_amt * self.av * 0.35) * 0.35;
            let mut u = self.tilt_y + asp;
            for r in self.res.iter_mut() {
                u = r.tick(u);
            }
            out += u * 0.55;
        } else {
            self.g_prev = 0.0;
        }
        if busy_n {
            let n = self.noise();
            out += self.nres.tick(n) * self.an * 1.1;
        }
        if self.br_left > 0 {
            let x = 1.0 - self.br_left as f32 / self.br_total as f32;
            let env = (PI * x).sin().powi(2);
            let n = self.noise();
            out += self.br_res.tick(n) * env * self.br_level * 0.9;
            self.br_left -= 1;
        }
        // grit: soft clipping, heavier with the knob
        let drive = 1.0 + vp.grit * 3.0;
        let y = (out * drive).tanh() / drive.sqrt().max(1.0);
        if y.abs() > self.level_peak {
            self.level_peak = y.abs();
        }
        y
    }

    #[inline]
    fn tilt_state_update(&mut self, src: f32) {
        self.tilt_y += self.tilt * (src - self.tilt_y);
    }
}

/// The doubler: up to three voices saying the same syllables with a little detune, delay and pan each.
pub struct Stack {
    v: [Voice; 3],
    pend: [Option<(u32, Evt)>; 3],
}

const DETUNE_CENTS: [f32; 3] = [0.0, 9.0, -11.0];
const DELAY_MS: [f32; 3] = [0.0, 11.0, 19.0];
const GAINS: [f32; 3] = [1.0, 0.6, 0.6];
const PANS: [(f32, f32); 3] = [(0.7071, 0.7071), (0.93, 0.37), (0.37, 0.93)];

impl Stack {
    pub fn new(sr: f32) -> Stack {
        Stack { v: [Voice::new(sr, 0x1234_5679), Voice::new(sr, 0x9E37_79B9), Voice::new(sr, 0x85EB_CA6B)], pend: [None; 3] }
    }
    pub fn set_sr(&mut self, sr: f32) {
        for v in self.v.iter_mut() {
            v.set_sr(sr);
        }
    }
    pub fn reset(&mut self) {
        for v in self.v.iter_mut() {
            v.reset();
        }
        self.pend = [None; 3];
    }
    /// `n` voices (1..3) say it.
    pub fn trigger(&mut self, e: &Evt, vp: &VoiceParams, n: usize, sr: f32) {
        for i in 0..n.clamp(1, 3) {
            let mut ev = *e;
            ev.f0 *= 2f32.powf(DETUNE_CENTS[i] / 1200.0);
            let d = (DELAY_MS[i] * 0.001 * sr) as u32;
            if let Some((_, old)) = self.pend[i].take() {
                self.v[i].trigger(&old, vp);
            }
            if d == 0 {
                self.v[i].trigger(&ev, vp);
            } else {
                self.pend[i] = Some((d, ev));
            }
        }
    }
    pub fn breath(&mut self, level: f32, ms: f32) {
        self.v[0].breath(level, ms);
    }
    pub fn busy(&self) -> bool {
        self.v.iter().any(|v| v.busy()) || self.pend.iter().any(|p| p.is_some())
    }
    pub fn formants(&self) -> (f32, f32) {
        self.v[0].formants()
    }
    pub fn voicing(&self) -> f32 {
        self.v[0].voicing()
    }
    #[inline]
    pub fn next(&mut self, vp: &VoiceParams, n: usize) -> (f32, f32) {
        let n = n.clamp(1, 3);
        let (mut l, mut r) = (0.0, 0.0);
        for i in 0..3 {
            if let Some((d, ev)) = self.pend[i] {
                if d <= 1 {
                    self.pend[i] = None;
                    self.v[i].trigger(&ev, vp);
                } else {
                    self.pend[i] = Some((d - 1, ev));
                }
            }
            if i < n || self.v[i].busy() {
                let x = self.v[i].next(vp) * GAINS[i];
                l += x * PANS[i].0;
                r += x * PANS[i].1;
            }
        }
        let norm = 1.0 / (1.0 + 0.45 * (n as f32 - 1.0));
        (l * norm, r * norm)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SR: f32 = 44_100.0;

    fn evt(v: u8, onset: u8, coda: u8, ms: f32) -> Evt {
        Evt { dur: (ms * 0.001 * SR) as u32, f0: 130.0, v1: v, v2: v, onset, coda, vel: 0.9, accent: false, adlib: false }
    }
    fn render(e: &Evt, vp: &VoiceParams, tail_ms: f32) -> Vec<f32> {
        let mut v = Voice::new(SR, 7);
        v.f0_cur = e.f0;
        v.trigger(e, vp);
        let n = e.dur as usize + (tail_ms * 0.001 * SR) as usize;
        (0..n).map(|_| v.next(vp)).collect()
    }
    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }
    /// Spectral centroid of `x` between lo and hi Hz (Goertzel scan over a Hann window).
    fn centroid(x: &[f32], lo: f32, hi: f32) -> f32 {
        let n = x.len();
        let (mut num, mut den) = (0.0, 0.0);
        let mut f = lo;
        while f < hi {
            let w = TAU * f / SR;
            let c = 2.0 * w.cos();
            let (mut s1, mut s2) = (0.0f32, 0.0f32);
            for (i, v) in x.iter().enumerate() {
                let h = 0.5 - 0.5 * (TAU * i as f32 / n as f32).cos();
                let s = v * h + c * s1 - s2;
                s2 = s1;
                s1 = s;
            }
            let p = s1 * s1 + s2 * s2 - c * s1 * s2;
            num += f * p;
            den += p;
            f += 20.0;
        }
        num / den.max(1e-12)
    }
    fn band_energy(x: &[f32], lo: f32, hi: f32) -> f32 {
        let n = x.len();
        let mut e = 0.0;
        let mut f = lo;
        while f < hi {
            let w = TAU * f / SR;
            let c = 2.0 * w.cos();
            let (mut s1, mut s2) = (0.0f32, 0.0f32);
            for (i, v) in x.iter().enumerate() {
                let h = 0.5 - 0.5 * (TAU * i as f32 / n as f32).cos();
                let s = v * h + c * s1 - s2;
                s2 = s1;
                s1 = s;
            }
            e += s1 * s1 + s2 * s2 - c * s1 * s2;
            f += 40.0;
        }
        e / n as f32
    }
    fn mid(x: &[f32]) -> &[f32] {
        &x[x.len() / 3..x.len() * 2 / 3]
    }

    fn peak(x: &[f32], lo: f32, hi: f32) -> f32 {
        let n = x.len();
        let (mut best, mut bf) = (0.0f32, lo);
        let mut f = lo;
        while f < hi {
            let w = TAU * f / SR;
            let c = 2.0 * w.cos();
            let (mut s1, mut s2) = (0.0f32, 0.0f32);
            for (i, v) in x.iter().enumerate() {
                let h = 0.5 - 0.5 * (TAU * i as f32 / n as f32).cos();
                let s = v * h + c * s1 - s2;
                s2 = s1;
                s1 = s;
            }
            let p = s1 * s1 + s2 * s2 - c * s1 * s2;
            if p > best {
                best = p;
                bf = f;
            }
            f += 10.0;
        }
        bf
    }

    #[test]
    fn vowels_have_their_formants_in_the_right_order() {
        let vp = VoiceParams::plain();
        let get = |v: u8| render(&evt(v, C_NONE, C_NONE, 500.0), &vp, 40.0);
        let (ah, ee, oo) = (get(V_AH), get(V_EE), get(V_OO));
        let f2 = |x: &[f32]| centroid(mid(x), 800.0, 3200.0);
        let f1 = |x: &[f32]| centroid(mid(x), 150.0, 1000.0);
        assert!(f2(&ee) > f2(&ah) + 400.0 && f2(&ee) > f2(&oo) + 400.0, "F2 band: ee {} ah {} oo {}", f2(&ee), f2(&ah), f2(&oo));
        assert!(f1(&ah) > f1(&ee) + 120.0 && f1(&ah) > f1(&oo) + 120.0, "F1 band: ah {} ee {} oo {}", f1(&ah), f1(&ee), f1(&oo));
    }

    #[test]
    fn the_strongest_low_partial_sits_at_each_vowels_first_formant() {
        let vp = VoiceParams::plain();
        let mut bad = Vec::new();
        for v in 0..N_VOWELS as u8 {
            let x = render(&evt(v, C_NONE, C_NONE, 500.0), &vp, 40.0);
            let f1 = VOWELS[v as usize][0];
            let p = peak(mid(&x), 150.0, 1100.0);
            if (p - f1).abs() > (0.18 * f1) + 135.0 {
                bad.push(format!("vowel {v}: F1 {f1} Hz, strongest partial {p} Hz"));
            }
        }
        assert!(bad.is_empty(), "{bad:?}");
    }

    #[test]
    fn a_bigger_tract_lowers_the_formants_and_a_smaller_one_raises_them() {
        let small = VoiceParams { size: 0.0, ..VoiceParams::plain() };
        let big = VoiceParams { size: 1.0, ..VoiceParams::plain() };
        let a = render(&evt(V_AH, C_NONE, C_NONE, 500.0), &small, 40.0);
        let b = render(&evt(V_AH, C_NONE, C_NONE, 500.0), &big, 40.0);
        assert!(centroid(mid(&a), 500.0, 2800.0) > centroid(mid(&b), 500.0, 2800.0) + 150.0);
        assert!(small.centre_hz() > big.centre_hz() * 1.2);
    }

    #[test]
    fn voice_types_sit_at_their_own_pitch_and_size() {
        let c: Vec<f32> = (0..4).map(|t| VoiceParams { vtype: t, ..VoiceParams::plain() }.centre_hz()).collect();
        assert!(c[0] < c[1] && c[1] < c[2], "{c:?}");
        let s: Vec<f32> = (0..4).map(|t| VoiceParams { vtype: t, ..VoiceParams::plain() }.fscale()).collect();
        assert!(s[0] < s[1] && s[1] < s[2], "{s:?}");
    }

    #[test]
    fn consonants_are_shaped_like_what_they_are() {
        let vp = VoiceParams::plain();
        let ms = |m: f32| (m * 0.001 * SR) as usize;
        // s: strong high-frequency noise at the start, much weaker in the vowel
        let s = render(&evt(V_AH, C_S, C_NONE, 300.0), &vp, 40.0);
        let hf_on = band_energy(&s[ms(8.0)..ms(50.0)], 4500.0, 9000.0);
        let hf_vow = band_energy(&s[ms(200.0)..ms(260.0)], 4500.0, 9000.0);
        assert!(hf_on > hf_vow * 8.0, "s: onset {hf_on} vs vowel {hf_vow}");
        // t: silent closure, then a burst, then the vowel
        let t = render(&evt(V_AH, C_T, C_NONE, 300.0), &vp, 40.0);
        let closure = rms(&t[ms(1.0)..ms(10.0)]);
        let burst = t[ms(12.0)..ms(30.0)].iter().fold(0.0f32, |a, b| a.max(b.abs()));
        let vowel = rms(&t[ms(150.0)..ms(250.0)]);
        assert!(closure < vowel * 0.05, "t closure {closure} vs vowel {vowel}");
        assert!(burst > closure * 10.0, "t burst {burst} vs closure {closure}");
        // m: a quieter, low murmur before the vowel
        let m = render(&evt(V_AH, C_M, C_NONE, 300.0), &vp, 40.0);
        let hum = &m[ms(15.0)..ms(40.0)];
        assert!(rms(hum) < rms(&m[ms(150.0)..ms(250.0)]) * 0.8, "m not quieter than its vowel");
        assert!(band_energy(hum, 100.0, 600.0) > band_energy(hum, 1500.0, 5000.0) * 3.0, "m should be low");
        // a coda t closes the syllable: quiet closure, then a burst
        let c = render(&evt(V_AH, C_NONE, C_T, 300.0), &vp, 40.0);
        let closure = rms(&c[ms(279.0)..ms(288.0)]);
        let burst = c[ms(289.0)..ms(303.0)].iter().fold(0.0f32, |a, b| a.max(b.abs()));
        assert!(closure < rms(&c[ms(150.0)..ms(250.0)]) * 0.15, "coda closure {closure}");
        assert!(burst > closure * 5.0, "coda burst {burst} vs closure {closure}");
    }

    #[test]
    fn everything_it_can_make_is_finite_and_inside_full_scale() {
        for vt in 0..4u8 {
            for grit in [0.0, 1.0] {
                for v in 0..N_VOWELS as u8 {
                    for on in [C_NONE, C_T, C_B, C_S, C_Z, C_M, C_L, C_H] {
                        let vp = VoiceParams { vtype: vt, grit, size: if v % 2 == 0 { 0.0 } else { 1.0 }, bright: 1.0, glide_ms: 5.0, breathy: 1.0 };
                        let mut e = evt(v, on, C_K, 120.0);
                        e.accent = true;
                        e.vel = 1.0;
                        e.f0 = 80.0 + 60.0 * vt as f32;
                        let x = render(&e, &vp, 80.0);
                        assert!(x.iter().all(|s| s.is_finite() && s.abs() <= 1.0), "vt {vt} vowel {v} onset {on}");
                        let r = rms(&x);
                        assert!(r > 0.002, "silent: vt {vt} vowel {v} onset {on}: {r}");
                    }
                }
            }
        }
    }

    #[test]
    fn level_sits_in_a_usable_band_at_full_and_half_velocity() {
        let vp = VoiceParams::plain();
        for v in 0..N_VOWELS as u8 {
            let mut e = evt(v, C_NONE, C_NONE, 400.0);
            e.vel = 1.0;
            let loud = rms(mid(&render(&e, &vp, 40.0)));
            e.vel = 0.4;
            let soft = rms(mid(&render(&e, &vp, 40.0)));
            assert!((0.05..0.45).contains(&loud), "vowel {v}: rms {loud}");
            assert!(soft < loud && soft > loud * 0.4, "vowel {v}: velocity range {soft}..{loud}");
        }
    }

    #[test]
    fn grit_adds_roughness_so_consecutive_periods_stop_matching() {
        let clean = VoiceParams { vtype: 1, ..VoiceParams::plain() };
        let rough = VoiceParams { grit: 1.0, ..clean };
        let e = evt(V_AH, C_NONE, C_NONE, 700.0);
        // normalised correlation between a stretch of the voice and the same stretch one period later
        let match_score = |x: &[f32]| {
            let x = mid(x);
            let p = (SR / 130.0) as usize;
            let w = p * 6;
            let mut best = -1.0f32;
            for lag in (p as f32 * 0.9) as usize..(p as f32 * 1.1) as usize {
                let (mut ab, mut aa, mut bb) = (0.0f32, 0.0f32, 0.0f32);
                for i in 0..w {
                    ab += x[i] * x[i + lag];
                    aa += x[i] * x[i];
                    bb += x[i + lag] * x[i + lag];
                }
                best = best.max(ab / (aa * bb).sqrt().max(1e-9));
            }
            best
        };
        let (a, b) = (match_score(&render(&e, &clean, 20.0)), match_score(&render(&e, &rough, 20.0)));
        assert!(a > 0.9, "a clean voice repeats from period to period: {a}");
        assert!(b < a - 0.05, "grit {b} should match worse than clean {a}");
    }

    #[test]
    fn a_breath_is_noise_with_a_shaped_envelope() {
        let vp = VoiceParams::plain();
        let mut v = Voice::new(SR, 3);
        v.breath(0.8, 150.0);
        let x: Vec<f32> = (0..(0.2 * SR) as usize).map(|_| v.next(&vp)).collect();
        let n = (0.150 * SR) as usize;
        assert!(rms(&x[n / 3..n * 2 / 3]) > rms(&x[..n / 12]) * 3.0, "breath should swell");
        assert!(rms(&x[n + 100..]) < 1e-4, "breath should end");
        assert!(rms(&x[n / 3..n * 2 / 3]) > 0.01);
    }

    #[test]
    fn pitch_follows_the_target_and_glides() {
        let vp = VoiceParams { glide_ms: 60.0, ..VoiceParams::plain() };
        let mut v = Voice::new(SR, 1);
        let mut e = evt(V_AH, C_NONE, C_NONE, 800.0);
        e.f0 = 100.0;
        v.f0_cur = 100.0;
        v.trigger(&e, &vp);
        for _ in 0..4000 {
            v.next(&vp);
        }
        let mut e2 = e;
        e2.f0 = 200.0;
        v.trigger(&e2, &vp);
        for _ in 0..300 {
            v.next(&vp);
        }
        assert!(v.f0_cur > 100.0 && v.f0_cur < 190.0, "mid-glide {}", v.f0_cur);
        for _ in 0..(0.3 * SR) as usize {
            v.next(&vp);
        }
        assert!((v.f0_cur - 200.0).abs() < 6.0, "arrived {}", v.f0_cur);
    }

    #[test]
    fn it_costs_a_small_fraction_of_the_audio_budget() {
        let vp = VoiceParams { grit: 0.5, ..VoiceParams::plain() };
        let mut v = Voice::new(48_000.0, 1);
        let mut e = evt(V_AH, C_T, C_K, 90.0);
        e.accent = true;
        let t0 = std::time::Instant::now();
        let mut sum = 0.0f32;
        for k in 0..400u32 {
            if k % 20 == 0 {
                v.trigger(&e, &vp);
            }
            for _ in 0..480 {
                sum += v.next(&vp);
            }
        }
        let secs = t0.elapsed().as_secs_f32(); // 400 * 480 samples = 4 s of audio at 48k
        assert!(sum.is_finite());
        let load = secs / 4.0;
        eprintln!("voice cost: {:.2}% of one core in a debug-or-release test build", load * 100.0);
        assert!(load < 0.25, "a voice used {:.1}% of real time", load * 100.0);
    }
}
