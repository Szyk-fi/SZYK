//! Building blocks shared by every instrument model: band-limited oscillators, a ladder and a state-variable filter,
//! an envelope, an LFO, delay lines and a noise source. Nothing here allocates after construction.

use std::f32::consts::{PI, TAU};

#[inline]
pub fn flush(x: f32) -> f32 {
    if x.abs() < 1e-15 { 0.0 } else { x }
}

#[inline]
pub fn midi_hz(n: f32) -> f32 {
    440.0 * ((n - 69.0) / 12.0).exp2()
}

/// A cheap tanh: exact enough at the knee, bounded by +-1.
#[inline]
pub fn tanh_f(x: f32) -> f32 {
    let x = x.clamp(-3.0, 3.0);
    x * (27.0 + x * x) / (27.0 + 9.0 * x * x)
}

/// Sine of a phase in turns (0..1), parabolic with one correction step.
#[inline]
pub fn sin_t(p: f32) -> f32 {
    let mut t = p - p.floor();
    if t > 0.5 {
        t -= 1.0;
    }
    let x = t * TAU;
    let y = 1.273_239_5 * x - 0.405_284_73 * x * x.abs();
    0.225 * (y * y.abs() - y) + y
}

/// White noise, -1..1 (xorshift).
#[derive(Clone, Copy)]
pub struct Rng(pub u32);
impl Rng {
    pub fn new(seed: u32) -> Self {
        Rng(seed.max(1))
    }
    #[inline]
    pub fn next(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x >> 8) as f32 / 8_388_608.0 - 1.0
    }
    /// 0..1
    #[inline]
    pub fn unit(&mut self) -> f32 {
        self.next() * 0.5 + 0.5
    }
}

/// PolyBLEP residual for a discontinuity at phase 0 (phase `t` in 0..1, step `dt`).
#[inline]
pub fn blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let x = t / dt;
        x + x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}

#[inline]
pub fn saw(p: f32, dt: f32) -> f32 {
    2.0 * p - 1.0 - blep(p, dt)
}

#[inline]
pub fn pulse(p: f32, dt: f32, pw: f32) -> f32 {
    let mut q = p - pw;
    if q < 0.0 {
        q += 1.0;
    }
    (if p < pw { 1.0 } else { -1.0 }) + blep(p, dt) - blep(q, dt)
}

#[inline]
pub fn tri(p: f32) -> f32 {
    4.0 * (p - 0.5).abs() - 1.0
}

/// A free-running phase accumulator in turns.
#[derive(Clone, Copy, Default)]
pub struct Phase {
    pub p: f32,
}
impl Phase {
    /// Advances by `dt` (turns per sample); true when it wrapped.
    #[inline]
    pub fn step(&mut self, dt: f32) -> bool {
        self.p += dt;
        if self.p >= 1.0 {
            self.p -= self.p.floor();
            true
        } else {
            false
        }
    }
}

/// Coefficient for a one-pole that reaches ~99% in `t` seconds.
#[inline]
pub fn coef_t(t: f32, sr: f32) -> f32 {
    1.0 - (-4.6 / (t.max(1e-4) * sr)).exp()
}

/// One-pole lowpass / highpass.
#[derive(Clone, Copy, Default)]
pub struct OnePole {
    pub y: f32,
}
impl OnePole {
    #[inline]
    pub fn lp(&mut self, x: f32, a: f32) -> f32 {
        self.y += a * (x - self.y);
        self.y = flush(self.y);
        self.y
    }
    #[inline]
    pub fn hp(&mut self, x: f32, a: f32) -> f32 {
        x - self.lp(x, a)
    }
}

#[inline]
pub fn pole_a(fc: f32, sr: f32) -> f32 {
    1.0 - (-TAU * fc.clamp(1.0, sr * 0.45) / sr).exp()
}

/// Zero-delay-feedback state-variable filter (Zavalishin): lowpass, bandpass, highpass out of one state.
#[derive(Clone, Copy, Default)]
pub struct Svf {
    s1: f32,
    s2: f32,
    a1: f32,
    a2: f32,
    a3: f32,
    pub k: f32,
}
impl Svf {
    /// `q`: 0.5 (damped) up to ~20 (ringing).
    pub fn set(&mut self, fc: f32, q: f32, sr: f32) {
        let g = (PI * fc.clamp(10.0, sr * 0.45) / sr).tan();
        self.k = 1.0 / q.max(0.3);
        self.a1 = 1.0 / (1.0 + g * (g + self.k));
        self.a2 = g * self.a1;
        self.a3 = g * self.a2;
    }
    #[inline]
    pub fn run(&mut self, x: f32) -> (f32, f32, f32) {
        let v3 = x - self.s2;
        let v1 = self.a1 * self.s1 + self.a2 * v3;
        let v2 = self.s2 + self.a2 * self.s1 + self.a3 * v3;
        self.s1 = flush(2.0 * v1 - self.s1);
        self.s2 = flush(2.0 * v2 - self.s2);
        (v2, v1, x - self.k * v1 - v2)
    }
    pub fn clear(&mut self) {
        self.s1 = 0.0;
        self.s2 = 0.0;
    }
}

/// A four-pole transistor-ladder lowpass with a saturating feedback path. `res` 0..1 (1 self-oscillates).
#[derive(Clone, Copy, Default)]
pub struct Ladder {
    s: [f32; 4],
    g: f32,
    k: f32,
    y: f32,
    pub drive: f32,
}
impl Ladder {
    pub fn set(&mut self, fc: f32, res: f32, sr: f32) {
        let g = (PI * fc.clamp(15.0, sr * 0.42) / sr).tan();
        self.g = g / (1.0 + g);
        self.k = res.clamp(0.0, 1.05) * 4.0;
    }
    /// Returns (4-pole out, 2-pole tap).
    #[inline]
    pub fn run(&mut self, x: f32) -> (f32, f32) {
        let d = 1.0 + self.drive * 3.0;
        let mut u = tanh_f(x * d - self.k * self.y * 0.96) / d.sqrt();
        let mut two = 0.0;
        for i in 0..4 {
            let v = (u - self.s[i]) * self.g;
            let y = v + self.s[i];
            self.s[i] = flush(y + v);
            u = y;
            if i == 1 {
                two = y;
            }
        }
        self.y = flush(u);
        (u, two)
    }
    pub fn clear(&mut self) {
        self.s = [0.0; 4];
        self.y = 0.0;
    }
}

/// A Chamberlin state-variable filter with a saturating band integrator and doubled sampling: the screaming 2-pole.
#[derive(Clone, Copy, Default)]
pub struct Scream {
    lp: f32,
    bp: f32,
    f: f32,
    q: f32,
    pub sat: f32,
}
impl Scream {
    /// `peak` 0..1 raises the resonance up to self-oscillation.
    pub fn set(&mut self, fc: f32, peak: f32, sr: f32) {
        self.f = 2.0 * (PI * fc.clamp(15.0, sr * 0.16) / (2.0 * sr)).sin();
        self.q = (2.0 - peak.clamp(0.0, 1.0) * 1.97).max(0.03);
    }
    /// (lowpass, highpass)
    #[inline]
    pub fn run(&mut self, x: f32) -> (f32, f32) {
        let d = 1.0 + self.sat * 2.0;
        let mut hp = 0.0;
        for _ in 0..2 {
            hp = x - self.lp - self.q * self.bp;
            self.bp = flush(self.bp + self.f * tanh_f(hp * d) / d);
            self.lp = flush(self.lp + self.f * self.bp);
        }
        (self.lp, hp)
    }
    pub fn clear(&mut self) {
        self.lp = 0.0;
        self.bp = 0.0;
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    Idle,
    Att,
    Dec,
    Rel,
}

/// An analog-style ADSR: the attack aims past 1 so it is round, the decay and release are exponential. Times are the
/// seconds to settle within a percent.
#[derive(Clone, Copy)]
pub struct Env {
    pub lvl: f32,
    pub st: Stage,
    ac: f32,
    dc: f32,
    rc: f32,
    pub sus: f32,
    pub gate: bool,
}
impl Default for Env {
    fn default() -> Self {
        Env { lvl: 0.0, st: Stage::Idle, ac: 0.01, dc: 0.001, rc: 0.001, sus: 1.0, gate: false }
    }
}
impl Env {
    pub fn set(&mut self, a: f32, d: f32, s: f32, r: f32, sr: f32) {
        self.ac = 1.0 - (-2.04 / (a.max(0.0005) * sr)).exp();
        self.dc = coef_t(d, sr);
        self.rc = coef_t(r, sr);
        self.sus = s.clamp(0.0, 1.0);
    }
    pub fn on(&mut self) {
        self.gate = true;
        self.st = Stage::Att;
    }
    pub fn off(&mut self) {
        self.gate = false;
        if self.st != Stage::Idle {
            self.st = Stage::Rel;
        }
    }
    pub fn kill(&mut self) {
        self.st = Stage::Idle;
        self.lvl = 0.0;
        self.gate = false;
    }
    #[inline]
    pub fn idle(&self) -> bool {
        self.st == Stage::Idle
    }
    #[inline]
    pub fn run(&mut self) -> f32 {
        match self.st {
            Stage::Idle => {}
            Stage::Att => {
                self.lvl += (1.15 - self.lvl) * self.ac;
                if self.lvl >= 1.0 {
                    self.lvl = 1.0;
                    self.st = Stage::Dec;
                }
            }
            Stage::Dec => {
                self.lvl += (self.sus - self.lvl) * self.dc;
            }
            Stage::Rel => {
                self.lvl -= self.lvl * self.rc;
                if self.lvl < 1e-4 {
                    self.lvl = 0.0;
                    self.st = Stage::Idle;
                }
            }
        }
        self.lvl = flush(self.lvl);
        self.lvl
    }
}

/// A low-frequency oscillator with sine, triangle, saw down, square and sample-and-hold shapes.
#[derive(Clone, Copy)]
pub struct Lfo {
    pub ph: Phase,
    held: f32,
    rng: Rng,
}
impl Lfo {
    pub fn new(seed: u32) -> Self {
        Lfo { ph: Phase::default(), held: 0.0, rng: Rng::new(seed) }
    }
    /// shape: 0 sine, 1 triangle, 2 saw, 3 square, 4 sample & hold. Returns -1..1.
    #[inline]
    pub fn run(&mut self, hz: f32, shape: usize, sr: f32) -> f32 {
        if self.ph.step(hz / sr) {
            self.held = self.rng.next();
        }
        let p = self.ph.p;
        match shape {
            0 => sin_t(p),
            1 => tri(p),
            2 => 1.0 - 2.0 * p,
            3 => if p < 0.5 { 1.0 } else { -1.0 },
            _ => self.held,
        }
    }
}

/// A delay line with fractional (linear) read; the buffer is sized once.
pub struct Delay {
    buf: Vec<f32>,
    w: usize,
}
impl Delay {
    pub fn new(len: usize) -> Self {
        Delay { buf: vec![0.0; len.max(8)], w: 0 }
    }
    pub fn len(&self) -> usize {
        self.buf.len()
    }
    #[inline]
    pub fn push(&mut self, x: f32) {
        self.buf[self.w] = x;
        self.w += 1;
        if self.w >= self.buf.len() {
            self.w = 0;
        }
    }
    /// The sample `d` samples back (d >= 1 after a push).
    #[inline]
    pub fn read(&self, d: f32) -> f32 {
        let n = self.buf.len();
        let d = d.clamp(1.0, (n - 2) as f32);
        let i = d.floor() as usize;
        let f = d - i as f32;
        let a = self.buf[(self.w + n - i) % n];
        let b = self.buf[(self.w + n - i - 1) % n];
        a + (b - a) * f
    }
    pub fn clear(&mut self) {
        self.buf.iter_mut().for_each(|v| *v = 0.0);
    }
}

/// Moves `cur` a fraction `a` of the way to `target`.
#[inline]
pub fn slew(cur: &mut f32, target: f32, a: f32) -> f32 {
    *cur += (target - *cur) * a;
    *cur
}

/// Picks the voice to give a new note: a free one, else the oldest releasing, else the oldest held.
/// `state[i]`: 0 free, 1 releasing, 2 held; `age[i]` grows with time (bigger is older).
pub fn pick_voice(state: &[u8], age: &[u32]) -> usize {
    let mut best = 0usize;
    let mut best_key = (u8::MAX, 0u32);
    for i in 0..state.len() {
        // lower class steals first: free(0) < releasing(1) < held(2); within a class the oldest
        let key = (state[i], u32::MAX - age[i]);
        if i == 0 || key < best_key {
            best = i;
            best_key = key;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sine_approximation_is_accurate() {
        let mut worst = 0.0f32;
        for i in 0..1000 {
            let p = i as f32 / 1000.0;
            worst = worst.max((sin_t(p) - (p * TAU).sin()).abs());
        }
        assert!(worst < 0.002, "{worst}");
    }

    #[test]
    fn voice_picker_prefers_free_then_oldest_release() {
        assert_eq!(pick_voice(&[2, 0, 2], &[5, 1, 9]), 1);
        assert_eq!(pick_voice(&[2, 1, 1], &[5, 3, 9]), 2);
        assert_eq!(pick_voice(&[2, 2, 2], &[5, 3, 9]), 2);
    }
}
