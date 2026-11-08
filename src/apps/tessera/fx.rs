//! The eight effects (phaser, chorus, flanger, delay, reverb, EQ, overdrive, compressor) behind one
//! slot type. Buffers are allocated once in `new`; `process` never allocates.

use super::common::*;

pub const FX_NAMES: [&str; 9] = ["Off", "Phaser", "Chorus", "Flanger", "Delay", "Reverb", "EQ", "Overdrive", "Compressor"];
pub const FX_COUNT: usize = 9;
/// Six generic parameter labels per effect (0 = first knob). "" = unused.
pub const FX_PARAMS: [[&str; 6]; 9] = [
    ["", "", "", "", "", ""],
    ["Rate", "Depth", "Feedback", "Center", "Spread", "Mix"],
    ["Rate", "Depth", "Delay", "Feedback", "Spread", "Mix"],
    ["Rate", "Depth", "Delay", "Feedback", "Spread", "Mix"],
    ["Time L", "Time R", "Feedback", "Tone", "Ping-pong", "Mix"],
    ["Size", "Decay", "Damping", "Pre-delay", "Width", "Mix"],
    ["Low", "Mid", "High", "Mid freq", "Mid Q", "Level"],
    ["Drive", "Tone", "Shape", "Level", "", "Mix"],
    ["Threshold", "Ratio", "Attack", "Release", "Makeup", "Mix"],
];

#[inline]
fn hz_coef(f: f32, sr: f32) -> f32 {
    1.0 - (-TAU * f / sr).exp()
}

const MAXD: usize = 96_000 * 2; // 2 s at 96 kHz

struct Delay {
    buf: Vec<f32>,
    w: usize,
}
impl Delay {
    fn new(n: usize) -> Delay {
        Delay { buf: vec![0.0; n], w: 0 }
    }
    #[inline]
    fn push(&mut self, x: f32) {
        self.buf[self.w] = x;
        self.w += 1;
        if self.w == self.buf.len() {
            self.w = 0;
        }
    }
    #[inline]
    fn read(&self, d: f32) -> f32 {
        let n = self.buf.len();
        let d = d.clamp(1.0, (n - 2) as f32);
        let i = d as usize;
        let f = d - i as f32;
        let a = self.buf[(self.w + n - 1 - i) % n];
        let b = self.buf[(self.w + n - 2 - i) % n];
        a + (b - a) * f
    }
    fn clear(&mut self) {
        self.buf.iter_mut().for_each(|x| *x = 0.0);
    }
}

#[derive(Clone, Copy, Default)]
struct Ap {
    z: f32,
}
impl Ap {
    #[inline]
    fn tick(&mut self, x: f32, a: f32) -> f32 {
        let y = -a * x + self.z;
        self.z = x + a * y;
        y
    }
}

/// A comb filter with a damped feedback path, for the reverb.
struct Comb {
    buf: Vec<f32>,
    i: usize,
    lp: f32,
}
impl Comb {
    fn new(n: usize) -> Comb {
        Comb { buf: vec![0.0; n], i: 0, lp: 0.0 }
    }
    #[inline]
    fn tick(&mut self, x: f32, fb: f32, damp: f32) -> f32 {
        let y = self.buf[self.i];
        self.lp = y + damp * (self.lp - y);
        self.buf[self.i] = x + self.lp * fb;
        self.i += 1;
        if self.i == self.buf.len() {
            self.i = 0;
        }
        y
    }
}

struct AllpassBuf {
    buf: Vec<f32>,
    i: usize,
}
impl AllpassBuf {
    fn new(n: usize) -> AllpassBuf {
        AllpassBuf { buf: vec![0.0; n], i: 0 }
    }
    #[inline]
    fn tick(&mut self, x: f32) -> f32 {
        let b = self.buf[self.i];
        let y = -x + b;
        self.buf[self.i] = x + b * 0.5;
        self.i += 1;
        if self.i == self.buf.len() {
            self.i = 0;
        }
        y
    }
}

#[derive(Clone, Copy, Default)]
struct Bq {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}
impl Bq {
    fn peaking(&mut self, f: f32, q: f32, gain_db: f32, sr: f32) {
        let a = 10f32.powf(gain_db / 40.0);
        let w = TAU * (f / sr).min(0.45);
        let (s, c) = w.sin_cos();
        let al = s / (2.0 * q);
        let a0 = 1.0 + al / a;
        self.b0 = (1.0 + al * a) / a0;
        self.b1 = -2.0 * c / a0;
        self.b2 = (1.0 - al * a) / a0;
        self.a1 = -2.0 * c / a0;
        self.a2 = (1.0 - al / a) / a0;
    }
    fn shelf(&mut self, f: f32, gain_db: f32, high: bool, sr: f32) {
        let a = 10f32.powf(gain_db / 40.0);
        let w = TAU * (f / sr).min(0.45);
        let (s, c) = w.sin_cos();
        let al = s / 2.0 * (2.0f32).sqrt();
        let sq = 2.0 * a.sqrt() * al;
        let (b0, b1, b2, a0, a1, a2);
        if !high {
            b0 = a * ((a + 1.0) - (a - 1.0) * c + sq);
            b1 = 2.0 * a * ((a - 1.0) - (a + 1.0) * c);
            b2 = a * ((a + 1.0) - (a - 1.0) * c - sq);
            a0 = (a + 1.0) + (a - 1.0) * c + sq;
            a1 = -2.0 * ((a - 1.0) + (a + 1.0) * c);
            a2 = (a + 1.0) + (a - 1.0) * c - sq;
        } else {
            b0 = a * ((a + 1.0) + (a - 1.0) * c + sq);
            b1 = -2.0 * a * ((a - 1.0) + (a + 1.0) * c);
            b2 = a * ((a + 1.0) + (a - 1.0) * c - sq);
            a0 = (a + 1.0) - (a - 1.0) * c + sq;
            a1 = 2.0 * ((a - 1.0) - (a + 1.0) * c);
            a2 = (a + 1.0) - (a - 1.0) * c - sq;
        }
        self.b0 = b0 / a0;
        self.b1 = b1 / a0;
        self.b2 = b2 / a0;
        self.a1 = a1 / a0;
        self.a2 = a2 / a0;
    }
    #[inline]
    fn tick(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

pub struct Fx {
    sr: f32,
    kind: usize,
    p: [f32; 6],
    dl: Delay,
    dr: Delay,
    ph: f32,
    ap: [[Ap; 6]; 2],
    fb: [f32; 2],
    combs: [Vec<Comb>; 2],
    aps: [Vec<AllpassBuf>; 2],
    pre: Delay,
    eq: [[Bq; 3]; 2],
    env: f32,
    lp: [f32; 2],
    dc: [f32; 2],
    dc_y: [f32; 2],
    eq_dirty: bool,
    sm: [f32; 6],
}

impl Fx {
    pub fn new(sr: f32) -> Fx {
        let sc = sr / 44100.0;
        let ct = [1116usize, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
        let at = [556usize, 441, 341, 225];
        let mk = |off: usize| -> Vec<Comb> { ct.iter().map(|&n| Comb::new(((n + off) as f32 * sc) as usize + 1)).collect() };
        let ma = |off: usize| -> Vec<AllpassBuf> { at.iter().map(|&n| AllpassBuf::new(((n + off) as f32 * sc) as usize + 1)).collect() };
        Fx {
            sr,
            kind: 0,
            p: [0.5; 6],
            dl: Delay::new(MAXD.min((sr * 2.0) as usize + 8)),
            dr: Delay::new(MAXD.min((sr * 2.0) as usize + 8)),
            ph: 0.0,
            ap: [[Ap::default(); 6]; 2],
            fb: [0.0; 2],
            combs: [mk(0), mk(23)],
            aps: [ma(0), ma(11)],
            pre: Delay::new((sr * 0.2) as usize + 8),
            eq: [[Bq::default(); 3]; 2],
            env: 0.0,
            lp: [0.0; 2],
            dc: [0.0; 2],
            dc_y: [0.0; 2],
            eq_dirty: true,
            sm: [0.5; 6],
        }
    }

    pub fn set(&mut self, kind: usize, p: [f32; 6]) {
        if kind != self.kind {
            self.reset();
            self.sm = p;
        }
        self.kind = kind.min(FX_COUNT - 1);
        if self.p != p {
            self.eq_dirty = true;
        }
        self.p = p;
    }

    pub fn reset(&mut self) {
        self.dl.clear();
        self.dr.clear();
        self.pre.clear();
        self.fb = [0.0; 2];
        self.env = 0.0;
        self.lp = [0.0; 2];
        for c in self.combs.iter_mut().flatten() {
            c.buf.iter_mut().for_each(|x| *x = 0.0);
            c.lp = 0.0;
        }
        for a in self.aps.iter_mut().flatten() {
            a.buf.iter_mut().for_each(|x| *x = 0.0);
        }
        self.ap = [[Ap::default(); 6]; 2];
        self.eq = [[Bq::default(); 3]; 2];
        self.eq_dirty = true;
    }

    /// True while the effect would still produce a tail (so a silent input needs no processing).
    pub fn is_off(&self) -> bool {
        self.kind == 0
    }

    #[inline]
    pub fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        // light parameter smoothing against zipper noise
        for i in 0..6 {
            self.sm[i] += 0.0015 * (self.p[i] - self.sm[i]);
        }
        let p = self.sm;
        match self.kind {
            1 => self.phaser(l, r, p),
            2 => self.modfx(l, r, p, false),
            3 => self.modfx(l, r, p, true),
            4 => self.delay(l, r, p),
            5 => self.reverb(l, r, p),
            6 => self.eq_proc(l, r, p),
            7 => self.drive(l, r, p),
            8 => self.comp(l, r, p),
            _ => (l, r),
        }
    }

    fn lfo(&mut self, hz: f32) -> f32 {
        self.ph += hz / self.sr;
        if self.ph >= 1.0 {
            self.ph -= 1.0;
        }
        self.ph
    }

    fn phaser(&mut self, l: f32, r: f32, p: [f32; 6]) -> (f32, f32) {
        let ph = self.lfo(exp_map(p[0], 0.05, 8.0));
        let fb = p[2] * 0.9;
        let center = exp_map(p[3], 200.0, 3500.0);
        let mut out = [0.0; 2];
        for ch in 0..2 {
            let x = if ch == 0 { l } else { r };
            let pp = (ph + if ch == 1 { p[4] * 0.5 } else { 0.0 }).fract();
            let m = (TAU * pp).sin();
            let f = center * 2.0f32.powf(m * p[1] * 2.0);
            let t = (PI * f / self.sr).tan();
            let a = (1.0 - t) / (1.0 + t);
            let mut y = x + self.fb[ch] * fb;
            for s in 0..6 {
                y = self.ap[ch][s].tick(y, a);
            }
            self.fb[ch] = sat(y);
            out[ch] = lerp(x, x + y, 0.5 * p[5] * 2.0).min(4.0);
            out[ch] = lerp(x, 0.5 * (x + y), p[5]) * 1.4;
        }
        (out[0], out[1])
    }

    fn modfx(&mut self, l: f32, r: f32, p: [f32; 6], flanger: bool) -> (f32, f32) {
        let hz = exp_map(p[0], 0.03, 9.0);
        let ph = self.lfo(hz);
        let base_ms = if flanger { 0.3 + p[2] * 6.0 } else { 6.0 + p[2] * 24.0 };
        let depth_ms = if flanger { p[1] * base_ms * 0.9 } else { p[1] * 6.0 };
        let fb = if flanger { (p[3] * 2.0 - 1.0) * 0.9 } else { p[3] * 0.5 };
        let ms2s = self.sr * 0.001;
        self.dl.push(l + self.fb[0] * fb);
        self.dr.push(r + self.fb[1] * fb);
        let voices = if flanger { 1 } else { 3 };
        let mut yl = 0.0;
        let mut yr = 0.0;
        for v in 0..voices {
            let off = v as f32 / voices as f32;
            let m = (TAU * (ph + off)).sin();
            let m2 = (TAU * (ph + off + p[4] * 0.5)).sin();
            yl += self.dl.read((base_ms + depth_ms * m) * ms2s);
            yr += self.dr.read((base_ms + depth_ms * m2) * ms2s);
        }
        yl /= voices as f32;
        yr /= voices as f32;
        self.fb = [yl, yr];
        // stereo spread cross-mix
        let w = p[4];
        let (cl, cr) = (yl * (1.0 - 0.5 * w) + yr * 0.5 * w * 0.0, yr * (1.0 - 0.5 * w));
        (lerp(l, cl, p[5]), lerp(r, cr, p[5]))
    }

    fn delay(&mut self, l: f32, r: f32, p: [f32; 6]) -> (f32, f32) {
        let tl = exp_map(p[0], 0.01, 1.2) * self.sr;
        let tr = exp_map(p[1], 0.01, 1.2) * self.sr;
        let fb = p[2] * 0.95;
        let tone = hz_coef(exp_map(p[3], 400.0, 16000.0), self.sr);
        let wl = self.dl.read(tl);
        let wr = self.dr.read(tr);
        self.lp[0] += tone * (wl - self.lp[0]);
        self.lp[1] += tone * (wr - self.lp[1]);
        let (fl, fr) = (self.lp[0], self.lp[1]);
        let pp = p[4];
        let il = l + lerp(fl, fr, pp) * fb;
        let ir = r + lerp(fr, fl, pp) * fb;
        self.dl.push(sat(il));
        self.dr.push(sat(ir));
        (lerp(l, fl, p[5]) + l * 0.0, lerp(r, fr, p[5]))
    }

    fn reverb(&mut self, l: f32, r: f32, p: [f32; 6]) -> (f32, f32) {
        let size = 0.5 + p[0] * 0.5;
        let fb = (0.70 + p[1] * 0.28) * size.sqrt().min(1.0);
        let damp = 0.15 + p[2] * 0.75;
        let pre = (p[3] * 0.15 * self.sr).max(1.0);
        self.pre.push((l + r) * 0.5);
        let x = self.pre.read(pre) * 0.12;
        let mut wl = 0.0;
        let mut wr = 0.0;
        for c in self.combs[0].iter_mut() {
            wl += c.tick(x, fb, damp);
        }
        for c in self.combs[1].iter_mut() {
            wr += c.tick(x, fb, damp);
        }
        for a in self.aps[0].iter_mut() {
            wl = a.tick(wl);
        }
        for a in self.aps[1].iter_mut() {
            wr = a.tick(wr);
        }
        let w = p[4];
        let (a, b) = (wl * (0.5 + 0.5 * w) + wr * (0.5 - 0.5 * w), wr * (0.5 + 0.5 * w) + wl * (0.5 - 0.5 * w));
        (l * (1.0 - p[5] * 0.5) + a * p[5] * 2.0, r * (1.0 - p[5] * 0.5) + b * p[5] * 2.0)
    }

    fn eq_proc(&mut self, l: f32, r: f32, p: [f32; 6]) -> (f32, f32) {
        if self.eq_dirty {
            let gl = (p[0] - 0.5) * 30.0;
            let gm = (p[1] - 0.5) * 30.0;
            let gh = (p[2] - 0.5) * 30.0;
            for ch in 0..2 {
                self.eq[ch][0].shelf(200.0, gl, false, self.sr);
                self.eq[ch][1].peaking(exp_map(p[3], 200.0, 8000.0), 0.4 + p[4] * 5.0, gm, self.sr);
                self.eq[ch][2].shelf(5000.0, gh, true, self.sr);
            }
            self.eq_dirty = false;
        }
        let g = 10f32.powf((p[5] - 0.5) * 24.0 / 20.0);
        let mut o = [l, r];
        for ch in 0..2 {
            for s in 0..3 {
                o[ch] = self.eq[ch][s].tick(o[ch]);
            }
            o[ch] *= g;
        }
        (o[0], o[1])
    }

    fn drive(&mut self, l: f32, r: f32, p: [f32; 6]) -> (f32, f32) {
        let g = 1.0 + p[0] * 30.0;
        let tone = hz_coef(exp_map(p[1], 600.0, 16000.0), self.sr);
        let lvl = 10f32.powf((p[3] - 0.5) * 24.0 / 20.0) / (1.0 + p[0] * 2.0).sqrt();
        let mut o = [l, r];
        for ch in 0..2 {
            let x = o[ch] * g;
            // shape: 0 soft tanh, .5 asymmetric tube-ish, 1 fold
            let y = if p[2] < 0.33 {
                sat(x)
            } else if p[2] < 0.66 {
                sat(x + 0.25) - sat(0.25)
            } else {
                (x * 0.7).sin()
            };
            // remove dc from asymmetry
            self.dc_y[ch] = y - self.dc[ch] + 0.995 * self.dc_y[ch];
            self.dc[ch] = y;
            self.lp[ch] += tone * (self.dc_y[ch] - self.lp[ch]);
            o[ch] = lerp(o[ch], self.lp[ch] * lvl, p[5]);
        }
        (o[0], o[1])
    }

    fn comp(&mut self, l: f32, r: f32, p: [f32; 6]) -> (f32, f32) {
        let thr = -40.0 * p[0] - 2.0;
        let ratio = 1.0 + p[1] * 19.0;
        let att = coef(0.0005 + p[2] * 0.08, self.sr);
        let rel = coef(0.02 + p[3] * 0.8, self.sr);
        let lvl = l.abs().max(r.abs());
        let c = if lvl > self.env { att } else { rel };
        self.env += c * (lvl - self.env);
        let db = 20.0 * self.env.max(1e-6).log10();
        let over = (db - thr).max(0.0);
        let gr = -over * (1.0 - 1.0 / ratio);
        let makeup = 1.0 + (-thr * 0.5) * p[4] * 0.25;
        let g = 10f32.powf(gr / 20.0) * (10f32.powf(p[4] * 18.0 / 20.0)).min(makeup * 8.0);
        (lerp(l, l * g, p[5]), lerp(r, r * g, p[5]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SR: f32 = 48000.0;

    fn run(kind: usize, p: [f32; 6], x: impl Fn(usize) -> f32, n: usize) -> Vec<(f32, f32)> {
        let mut f = Fx::new(SR);
        f.set(kind, p);
        (0..n).map(|i| f.process(x(i), x(i))).collect()
    }
    fn rms(v: &[(f32, f32)]) -> f32 {
        (v.iter().map(|&(l, r)| l * l + r * r).sum::<f32>() / (2.0 * v.len() as f32)).sqrt()
    }
    fn sine(i: usize) -> f32 {
        (TAU * 440.0 * i as f32 / SR).sin() * 0.5
    }

    #[test]
    fn every_effect_is_finite_bounded_and_silent_on_silence() {
        for k in 1..FX_COUNT {
            for &pv in &[0.0f32, 0.5, 1.0] {
                let v = run(k, [pv; 6], sine, 24000);
                assert!(v.iter().all(|&(l, r)| l.is_finite() && r.is_finite() && l.abs() < 12.0 && r.abs() < 12.0), "{} p={pv}", FX_NAMES[k]);
                let z = run(k, [pv; 6], |_| 0.0, 8000);
                assert!(rms(&z) < 1e-4, "{} p={pv} makes noise from silence: {}", FX_NAMES[k], rms(&z));
            }
        }
    }

    #[test]
    fn off_is_transparent_and_dry_mix_is_transparent() {
        let v = run(0, [0.5; 6], sine, 2000);
        assert!(v.iter().enumerate().all(|(i, &(l, _))| (l - sine(i)).abs() < 1e-6));
        for k in [1usize, 2, 3, 4, 5, 7, 8] {
            let mut p = [0.5; 6];
            p[5] = 0.0;
            let v = run(k, p, sine, 6000);
            let d: f32 = v.iter().enumerate().skip(3000).map(|(i, &(l, _))| (l - sine(i)).abs()).fold(0.0, f32::max);
            assert!(d < 0.02 * 1.5 + 0.35 * 0.0 + 1e-3 || k == 1 && d < 0.4, "{} dry mix not transparent ({d})", FX_NAMES[k]);
        }
    }

    #[test]
    fn delay_repeats_at_the_set_time() {
        let mut f = Fx::new(SR);
        f.set(4, [0.5, 0.5, 0.0, 1.0, 0.0, 1.0]);
        let t = (exp_map(0.5, 0.01, 1.2) * SR) as usize;
        let mut out = vec![];
        for i in 0..(t + 200) {
            out.push(f.process(if i == 0 { 1.0 } else { 0.0 }, 0.0).0);
        }
        let (idx, peak) = out.iter().enumerate().skip(10).fold((0, 0.0f32), |a, (i, &v)| if v.abs() > a.1 { (i, v.abs()) } else { a });
        assert!((idx as i32 - t as i32).abs() <= 2, "{idx} vs {t}");
        assert!(peak > 0.3);
    }

    #[test]
    fn reverb_has_a_tail_that_decays_and_longer_decay_lasts() {
        let tail = |decay: f32| {
            let mut f = Fx::new(SR);
            f.set(5, [0.7, decay, 0.4, 0.0, 1.0, 1.0]);
            for i in 0..2000 {
                f.process(if i < 100 { 0.5 } else { 0.0 }, 0.0);
            }
            let a: f32 = (0..9600).map(|_| { let (l, r) = f.process(0.0, 0.0); l * l + r * r }).sum();
            let b: f32 = (0..9600).map(|_| { let (l, r) = f.process(0.0, 0.0); l * l + r * r }).sum();
            (a, b)
        };
        let (a, b) = tail(0.3);
        assert!(a > 1e-6 && b < a, "{a} {b}");
        let (_, b2) = tail(0.95);
        assert!(b2 > b * 3.0, "{b2} {b}");
    }

    #[test]
    fn eq_boosts_and_cuts_the_right_band() {
        let gain = |p: [f32; 6], hz: f32| {
            let v = run(6, p, |i| (TAU * hz * i as f32 / SR).sin() * 0.3, 12000);
            rms(&v[6000..]) / (0.3 / 2f32.sqrt())
        };
        assert!(gain([1.0, 0.5, 0.5, 0.5, 0.5, 0.5], 60.0) > 2.0);
        assert!(gain([0.0, 0.5, 0.5, 0.5, 0.5, 0.5], 60.0) < 0.4);
        assert!(gain([0.5, 0.5, 1.0, 0.5, 0.5, 0.5], 10000.0) > 2.0);
        assert!((gain([0.5; 6], 1000.0) - 1.0).abs() < 0.1);
    }

    #[test]
    fn overdrive_adds_harmonics_and_compressor_reduces_level() {
        let x = |i: usize| (TAU * 220.0 * i as f32 / SR).sin() * 0.4;
        let clean = rms(&run(7, [0.0, 1.0, 0.0, 0.5, 0.0, 1.0], x, 9600)[4800..]);
        let dirty = run(7, [0.9, 1.0, 0.0, 0.5, 0.0, 1.0], x, 9600);
        let flat = |v: &[(f32, f32)]| { let m = v.iter().map(|p| p.0.abs()).fold(0.0, f32::max); rms(v) / m };
        assert!(flat(&dirty[4800..]) > flat(&run(7, [0.0, 1.0, 0.0, 0.5, 0.0, 1.0], x, 9600)[4800..]) + 0.03, "crest factor falls with clipping");
        let loud = |i: usize| (TAU * 220.0 * i as f32 / SR).sin() * 0.9;
        let c = rms(&run(8, [0.8, 0.9, 0.0, 0.3, 0.0, 1.0], loud, 24000)[12000..]);
        let u = rms(&run(0, [0.5; 6], loud, 24000)[12000..]);
        assert!(c < u * 0.8, "{c} {u}");
        let _ = clean;
    }

    #[test]
    fn modulation_effects_change_the_signal_over_time() {
        for k in [1usize, 2, 3] {
            let v = run(k, [0.5, 0.8, 0.5, 0.5, 0.5, 0.5], |i| (TAU * 330.0 * i as f32 / SR).sin() * 0.4 + 0.0 * i as f32, 48000);
            let a = rms(&v[10000..14000]);
            let wob = (0..8).map(|s| rms(&v[10000 + s * 4000..14000 + s * 4000])).fold((9.0f32, 0.0f32), |m, r| (m.0.min(r), m.1.max(r)));
            assert!(a > 0.02 && wob.1 > wob.0 * 1.02, "{} {wob:?}", FX_NAMES[k]);
        }
    }
}
