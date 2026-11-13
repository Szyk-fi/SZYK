//! Small DSP parts shared by the amp's stages: biquads (RBJ cookbook), a one-pole, the noise gate, the
//! half-band oversampler and the level helpers. No allocation after construction.

use super::nam::fast_tanh;
use std::f64::consts::PI;

#[inline]
pub fn db_to_lin(db: f32) -> f32 {
    10f32.powf(db * 0.05)
}

#[cfg(test)]
#[inline]
pub fn lin_to_db(x: f32) -> f32 {
    20.0 * x.max(1e-9).log10()
}

/// One-pole smoothing coefficient for a time constant in seconds at `rate`.
#[inline]
pub fn pole(seconds: f32, rate: f32) -> f32 {
    1.0 - (-1.0 / (seconds.max(1e-5) * rate)).exp()
}

#[inline]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[derive(Clone, Copy, Debug)]
pub struct Coef {
    pub b0: f64,
    pub b1: f64,
    pub b2: f64,
    pub a1: f64,
    pub a2: f64,
}

impl Coef {
    pub const IDENTITY: Coef = Coef { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0 };

    fn norm(b0: f64, b1: f64, b2: f64, a0: f64, a1: f64, a2: f64) -> Coef {
        Coef { b0: b0 / a0, b1: b1 / a0, b2: b2 / a0, a1: a1 / a0, a2: a2 / a0 }
    }

    fn parts(f: f32, sr: f32) -> (f64, f64) {
        let f = (f as f64).clamp(10.0, sr as f64 * 0.49);
        let w = 2.0 * PI * f / sr as f64;
        (w.cos(), w.sin())
    }

    pub fn lowpass(f: f32, q: f32, sr: f32) -> Coef {
        let (c, s) = Self::parts(f, sr);
        let al = s / (2.0 * q as f64);
        Self::norm((1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0, 1.0 + al, -2.0 * c, 1.0 - al)
    }

    pub fn highpass(f: f32, q: f32, sr: f32) -> Coef {
        let (c, s) = Self::parts(f, sr);
        let al = s / (2.0 * q as f64);
        Self::norm((1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0, 1.0 + al, -2.0 * c, 1.0 - al)
    }

    pub fn peaking(f: f32, gain_db: f32, q: f32, sr: f32) -> Coef {
        let (c, s) = Self::parts(f, sr);
        let a = 10f64.powf(gain_db as f64 / 40.0);
        let al = s / (2.0 * q as f64);
        Self::norm(1.0 + al * a, -2.0 * c, 1.0 - al * a, 1.0 + al / a, -2.0 * c, 1.0 - al / a)
    }

    pub fn lowshelf(f: f32, gain_db: f32, sr: f32) -> Coef {
        let (c, s) = Self::parts(f, sr);
        let a = 10f64.powf(gain_db as f64 / 40.0);
        let beta = 2.0 * a.sqrt() * (s / std::f64::consts::SQRT_2);
        Self::norm(
            a * ((a + 1.0) - (a - 1.0) * c + beta),
            2.0 * a * ((a - 1.0) - (a + 1.0) * c),
            a * ((a + 1.0) - (a - 1.0) * c - beta),
            (a + 1.0) + (a - 1.0) * c + beta,
            -2.0 * ((a - 1.0) + (a + 1.0) * c),
            (a + 1.0) + (a - 1.0) * c - beta,
        )
    }

    pub fn highshelf(f: f32, gain_db: f32, sr: f32) -> Coef {
        let (c, s) = Self::parts(f, sr);
        let a = 10f64.powf(gain_db as f64 / 40.0);
        let beta = 2.0 * a.sqrt() * (s / std::f64::consts::SQRT_2);
        Self::norm(
            a * ((a + 1.0) + (a - 1.0) * c + beta),
            -2.0 * a * ((a - 1.0) + (a + 1.0) * c),
            a * ((a + 1.0) + (a - 1.0) * c - beta),
            (a + 1.0) - (a - 1.0) * c + beta,
            2.0 * ((a - 1.0) - (a + 1.0) * c),
            (a + 1.0) - (a - 1.0) * c - beta,
        )
    }

    #[cfg(test)]
    /// Magnitude of the response at `f` Hz.
    pub fn magnitude(&self, f: f32, sr: f32) -> f32 {
        let w = 2.0 * PI * f as f64 / sr as f64;
        let (c1, s1, c2, s2) = (w.cos(), w.sin(), (2.0 * w).cos(), (2.0 * w).sin());
        let nr = self.b0 + self.b1 * c1 + self.b2 * c2;
        let ni = -(self.b1 * s1 + self.b2 * s2);
        let dr = 1.0 + self.a1 * c1 + self.a2 * c2;
        let di = -(self.a1 * s1 + self.a2 * s2);
        (((nr * nr + ni * ni) / (dr * dr + di * di).max(1e-30)).sqrt()) as f32
    }
}

/// Transposed direct form II with f64 state: low shelves near 70 Hz at 48 kHz are numerically touchy in f32.
#[derive(Clone, Copy, Debug)]
pub struct Biquad {
    pub c: Coef,
    z1: f64,
    z2: f64,
}

impl Default for Biquad {
    fn default() -> Self {
        Biquad { c: Coef::IDENTITY, z1: 0.0, z2: 0.0 }
    }
}

impl Biquad {
    pub fn new(c: Coef) -> Self {
        Biquad { c, z1: 0.0, z2: 0.0 }
    }

    #[inline]
    pub fn run(&mut self, x: f32) -> f32 {
        let x = x as f64;
        let y = self.c.b0 * x + self.z1;
        self.z1 = self.c.b1 * x - self.c.a1 * y + self.z2;
        self.z2 = self.c.b2 * x - self.c.a2 * y;
        y as f32
    }

    pub fn clear(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }
}

#[derive(Clone, Copy, Default)]
pub struct OnePole {
    z: f32,
}

impl OnePole {
    #[inline]
    pub fn lp(&mut self, x: f32, a: f32) -> f32 {
        self.z += a * (x - self.z);
        self.z
    }
    #[inline]
    pub fn hp(&mut self, x: f32, a: f32) -> f32 {
        self.z += a * (x - self.z);
        x - self.z
    }
}

/// One-pole coefficient for a corner frequency.
#[inline]
pub fn corner(f: f32, rate: f32) -> f32 {
    1.0 - (-std::f32::consts::TAU * f / rate).exp()
}

/// Downward expander noise gate with hysteresis, hold and a release the player sets.
pub struct Gate {
    env: f32,
    gain: f32,
    hold: f32,
    open: bool,
}

impl Gate {
    pub fn new() -> Self {
        Gate { env: 0.0, gain: 1.0, hold: 0.0, open: true }
    }

    /// Returns the gain applied this sample (1 open, `floor` shut).
    #[inline]
    pub fn run(&mut self, x: f32, thr: f32, rel: f32, rate: f32, enabled: bool) -> f32 {
        let a = x.abs();
        let fall = pole(0.02, rate);
        self.env = if a > self.env { a } else { self.env + (a - self.env) * fall };
        if !enabled {
            self.gain += (1.0 - self.gain) * 0.01;
            self.open = true;
            return self.gain;
        }
        if self.env > thr {
            self.open = true;
            self.hold = 0.03 * rate;
        } else if self.env < thr * 0.7 {
            if self.hold > 0.0 {
                self.hold -= 1.0;
            } else {
                self.open = false;
            }
        }
        let (target, c) = if self.open { (1.0, pole(0.0015, rate)) } else { (0.0, pole(rel, rate)) };
        self.gain += (target - self.gain) * c;
        self.gain
    }
}

/// A 31-tap Kaiser-window half-band filter, shared by every stage of the oversampler.
fn halfband() -> [f32; 31] {
    fn i0(x: f64) -> f64 {
        let (mut s, mut t) = (1.0, 1.0);
        for k in 1..30 {
            t *= (x / (2.0 * k as f64)).powi(2);
            s += t;
        }
        s
    }
    let beta = 8.0;
    let m = 15i32;
    let mut h = [0f32; 31];
    for (i, v) in h.iter_mut().enumerate() {
        let n = i as i32 - m;
        let sinc = if n == 0 { 0.5 } else { (PI * n as f64 / 2.0).sin() / (PI * n as f64) };
        let r = n as f64 / m as f64;
        let w = i0(beta * (1.0 - r * r).max(0.0).sqrt()) / i0(beta);
        *v = (sinc * w) as f32;
    }
    let sum: f32 = h.iter().sum();
    for v in h.iter_mut() {
        *v /= sum;
    }
    h
}

struct Up2 {
    h: [f32; 31],
    x: [f32; 16],
    p: usize,
}

impl Up2 {
    fn new(h: [f32; 31]) -> Self {
        Up2 { h, x: [0.0; 16], p: 0 }
    }
    /// One input in, two outputs (at twice the rate). Gain 2 on the zero-stuffed signal restores unity.
    #[inline]
    fn run(&mut self, v: f32) -> (f32, f32) {
        self.p = (self.p + 15) & 15;
        self.x[self.p] = v;
        let (mut e, mut o) = (0.0, 0.0);
        for j in 0..16 {
            let xv = self.x[(self.p + j) & 15];
            e += self.h[2 * j] * xv;
            if 2 * j + 1 < 31 {
                o += self.h[2 * j + 1] * xv;
            }
        }
        (2.0 * e, 2.0 * o)
    }
}

struct Down2 {
    h: [f32; 31],
    v: [f32; 32],
    p: usize,
}

impl Down2 {
    fn new(h: [f32; 31]) -> Self {
        Down2 { h, v: [0.0; 32], p: 0 }
    }
    #[inline]
    fn run(&mut self, a: f32, b: f32) -> f32 {
        for s in [a, b] {
            self.p = (self.p + 31) & 31;
            self.v[self.p] = s;
        }
        let mut y = 0.0;
        for k in 0..31 {
            y += self.h[k] * self.v[(self.p + k) & 31];
        }
        y
    }
}

/// 1x, 2x or 4x oversampling around a nonlinear per-sample function.
pub struct Oversampler {
    pub factor: usize,
    u1: Up2,
    u2: Up2,
    d1: Down2,
    d2: Down2,
}

impl Oversampler {
    pub fn new() -> Self {
        let h = halfband();
        Oversampler { factor: 1, u1: Up2::new(h), u2: Up2::new(h), d1: Down2::new(h), d2: Down2::new(h) }
    }

    #[cfg(test)]
    /// Latency in input samples that the filters add.
    pub fn latency(&self) -> f32 {
        match self.factor {
            2 => 15.0,
            4 => 22.5,
            _ => 0.0,
        }
    }

    #[inline]
    pub fn run(&mut self, x: f32, f: &mut impl FnMut(f32) -> f32) -> f32 {
        match self.factor {
            2 => {
                let (a, b) = self.u1.run(x);
                let (a, b) = (f(a), f(b));
                self.d1.run(a, b)
            }
            4 => {
                let (a, b) = self.u1.run(x);
                let (a1, a2) = self.u2.run(a);
                let (b1, b2) = self.u2.run(b);
                let (a1, a2, b1, b2) = (f(a1), f(a2), f(b1), f(b2));
                let a = self.d2.run(a1, a2);
                let b = self.d2.run(b1, b2);
                self.d1.run(a, b)
            }
            _ => f(x),
        }
    }
}

/// Asymmetric triode-like transfer: soft on the grid-current side, a lower ceiling on the cut-off side.
#[inline]
pub fn triode(x: f32, bias: f32) -> f32 {
    #[inline]
    fn f(a: f32) -> f32 {
        if a >= 0.0 {
            fast_tanh(a)
        } else {
            0.75 * fast_tanh(a * (1.0 / 0.75))
        }
    }
    f(x + bias) - f(bias)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn biquad_designs_have_the_gains_they_claim() {
        let sr = 48_000.0;
        let ls = Coef::lowshelf(100.0, 12.0, sr);
        assert!((20.0 * ls.magnitude(20.0, sr).log10() - 12.0).abs() < 0.6);
        assert!(ls.magnitude(8000.0, sr) > 0.99 && ls.magnitude(8000.0, sr) < 1.01);
        let hs = Coef::highshelf(3000.0, -9.0, sr);
        assert!((20.0 * hs.magnitude(15000.0, sr).log10() + 9.0).abs() < 0.7);
        let pk = Coef::peaking(650.0, 8.0, 1.0, sr);
        assert!((20.0 * pk.magnitude(650.0, sr).log10() - 8.0).abs() < 0.05);
        let lp = Coef::lowpass(1000.0, 0.7071, sr);
        assert!((lp.magnitude(1000.0, sr) - 0.7071).abs() < 0.01);
        let hp = Coef::highpass(1000.0, 0.7071, sr);
        assert!((hp.magnitude(1000.0, sr) - 0.7071).abs() < 0.01 && hp.magnitude(50.0, sr) < 0.01);
        // the running filter agrees with the analytic response
        let mut b = Biquad::new(pk);
        let n = 20_000;
        let y: Vec<f32> = (0..n).map(|i| b.run((std::f32::consts::TAU * 650.0 * i as f32 / sr).sin())).collect();
        let peak = y[n - 2000..].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!((peak - pk.magnitude(650.0, sr)).abs() < 0.02, "{peak}");
    }

    #[test]
    fn the_gate_closes_on_a_quiet_tail_and_opens_on_a_pluck() {
        let sr = 48_000.0;
        let mut g = Gate::new();
        let thr = db_to_lin(-50.0);
        let mut last = 1.0;
        for i in 0..(sr as usize) {
            last = g.run(0.001 * (i as f32 * 0.1).sin(), thr, 0.05, sr, true);
        }
        assert!(last < 0.01, "gate still open at {last}");
        for i in 0..2000 {
            last = g.run(0.3 * (i as f32 * 0.1).sin(), thr, 0.05, sr, true);
        }
        assert!(last > 0.95, "gate did not open: {last}");
        let mut off = Gate::new();
        let mut v = 0.0;
        for _ in 0..1000 {
            v = off.run(0.0001, thr, 0.05, sr, false);
        }
        assert!(v > 0.99);
    }

    #[test]
    fn oversampling_passes_a_tone_unchanged_and_suppresses_aliases_of_a_hard_clip() {
        let sr = 48_000.0f32;
        let tone = |i: usize| 0.4 * (std::f32::consts::TAU * 1000.0 * i as f32 / sr).sin();
        for factor in [1usize, 2, 4] {
            let mut o = Oversampler::new();
            o.factor = factor;
            let y: Vec<f32> = (0..9600).map(|i| o.run(tone(i), &mut |v| v)).collect();
            let lat = o.latency();
            let at = |t: f32| 0.4 * (std::f32::consts::TAU * 1000.0 * t / sr).sin();
            let err_at = |lat: f32| ((2000..9000).map(|i| (y[i] - at(i as f32 - lat)).powi(2)).sum::<f32>() / 7000.0).sqrt();
            let (mut best, mut err) = (lat, f32::MAX);
            for k in -20..=20 {
                let l = lat + k as f32 * 0.05;
                let e = err_at(l);
                if e < err {
                    err = e;
                    best = l;
                }
            }
            assert!((best - lat).abs() < 1.0, "factor {factor}: measured delay {best}, claimed {lat}");
            let rms: f32 = (y[2000..].iter().map(|v| v * v).sum::<f32>() / 7600.0).sqrt();
            assert!((rms - 0.4 / 2f32.sqrt()).abs() < 0.01, "factor {factor}: rms {rms}");
            assert!(err < 0.01, "factor {factor}: the tone is off by {err} after {lat} samples of delay");
        }
        // a 6.7 kHz tone hard-clipped: its 3rd harmonic (20.1k) is fine, its 5th (33.5k) folds to 14.5 kHz at 1x
        let alias = |factor: usize| {
            let mut o = Oversampler::new();
            o.factor = factor;
            let n = 8192;
            let y: Vec<f32> = (0..n).map(|i| o.run(0.9 * (std::f32::consts::TAU * 6700.0 * i as f32 / sr).sin(), &mut |v| (v * 4.0).clamp(-0.5, 0.5))).collect();
            // energy at the alias frequency 14500 Hz by a Goertzel over the tail
            let w = std::f32::consts::TAU * 14_500.0 / sr;
            let (mut re, mut im) = (0.0, 0.0);
            for (i, v) in y[1024..].iter().enumerate() {
                re += v * (w * i as f32).cos();
                im += v * (w * i as f32).sin();
            }
            ((re * re + im * im).sqrt() / (n - 1024) as f32).max(1e-9)
        };
        let (a1, a4) = (alias(1), alias(4));
        assert!(20.0 * (a1 / a4).log10() > 15.0, "4x only improves the alias by {} dB", 20.0 * (a1 / a4).log10());
    }

    #[test]
    fn the_triode_is_asymmetric_and_rests_at_zero() {
        assert!(triode(0.0, 0.2).abs() < 1e-6);
        let (p, n) = (triode(3.0, 0.2), triode(-3.0, 0.2));
        assert!(p > 0.7 && p < 1.0 && n < -0.7 && n > -1.0 && (p + n).abs() > 0.05, "{p} {n}");
        assert!((triode(0.01, 0.0) - 0.01).abs() < 1e-3);
    }
}
