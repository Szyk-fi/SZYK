//! PATINA's building blocks: small real-time-safe pieces every wear character is made of. Nothing here allocates
//! after `new`, locks, or panics; every state is flushed so a decaying filter never turns denormal; every public
//! function takes the sample rate as an argument so the same code runs at 44.1, 48 or 96 kHz.
//!
//! Noise: a seeded xorshift [`Rng`] (white) and [`Pink`] (three leaky integrators, Paul Kellet's economy filter).
//! Filters: [`OnePole`] and an RBJ [`Biquad`] (low-pass, high-pass, band-pass, peaking, shelves).
//! Time: a power-of-two [`DelayLine`] with linear and cubic (Catmull-Rom) fractional reads, a dual-tap [`Shifter`]
//! (pitch change in a bounded delay) and a [`Reverser`] (overlapped backwards windows).
//! Level: [`sat`] (soft clip), [`Crusher`] (bit depth and zero-order-hold rate), [`Follower`], [`Compander`].
//! Faults: [`Crackle`] (Poisson clicks and pops), [`Dropout`] (random gain dips), [`Wander`] (smooth random),
//! [`WowFlutter`] (slow and fast speed error as a delay offset) and a [`Lfsr`] (the pulse hash of a small console).

use std::f32::consts::TAU;

/// Anything smaller than this (or not a number, or huge) is replaced by zero in a filter state.
#[inline]
pub fn flush(x: f32) -> f32 {
    let a = x.abs();
    if a >= 1.0e-20 && a < 1.0e6 { x } else { 0.0 }
}

/// dB to a linear amplitude; -120 dB and below is exactly zero.
#[inline]
pub fn db(x: f32) -> f32 {
    if x <= -119.0 { 0.0 } else { fast_exp2(x * 0.166_096_4) }
}

/// A sine from a phase in turns (any value), a parabola corrected once; error below 0.002.
#[inline]
pub fn fast_sin(turns: f32) -> f32 {
    let x = turns - turns.floor();
    let x = if x > 0.5 { x - 1.0 } else { x };
    let y = 16.0 * x * (0.5 - x.abs());
    y * (0.775 + 0.225 * y.abs())
}

/// Natural log of a positive number from its exponent and a polynomial of the mantissa; error below 1e-4.
#[inline]
pub fn fast_ln(x: f32) -> f32 {
    let x = x.max(1.0e-30);
    let bits = x.to_bits();
    let e = ((bits >> 23) & 255) as i32 - 127;
    let m = f32::from_bits((bits & 0x007F_FFFF) | 0x3F80_0000);
    let p = -1.741_793_9 + (2.821_202_6 + (-1.469_956_8 + (0.447_179_55 - 0.056_570_851 * m) * m) * m) * m;
    e as f32 * 0.693_147_2 + p
}

#[inline]
pub fn fast_log2(x: f32) -> f32 {
    fast_ln(x) * 1.442_695
}

/// 2^x for |x| below 100 (clamped); error below 1e-4 relative.
#[inline]
pub fn fast_exp2(x: f32) -> f32 {
    let x = x.clamp(-100.0, 100.0);
    let xi = x.floor();
    let f = x - xi;
    let p = 1.0 + f * (0.693_147_2 + f * (0.240_226_5 + f * (0.055_504_1 + f * (0.009_618_1 + f * 0.001_333_3))));
    f32::from_bits(((xi as i32 + 127) as u32) << 23) * p
}

/// A tanh-shaped curve (a Pade form, exact 1 at 3).
#[inline]
pub fn tanh_fast(x: f32) -> f32 {
    let x = x.clamp(-3.0, 3.0);
    x * (27.0 + x * x) / (27.0 + 9.0 * x * x)
}

/// Tape-style soft clipping: unity for small signals at any `drive`, a rounded ceiling above. `drive` 0 is the
/// identity (exactly).
#[inline]
pub fn sat(x: f32, drive: f32) -> f32 {
    if drive <= 1.0e-3 {
        return x;
    }
    let x = x.clamp(-4.0, 4.0);
    tanh_fast(x * drive) / (0.5 * drive + 0.5 * tanh_fast(drive))
}

/// The last stage of every character: untouched below 0.9, a soft knee above, never beyond 1.4.
#[inline]
pub fn soft_limit(x: f32) -> f32 {
    if !(x.abs() < 1.0e6) {
        return 0.0;
    }
    let a = x.abs();
    if a <= 0.9 { x } else { (0.9 + 0.5 * tanh_fast((a - 0.9) * 2.0)).copysign(x) }
}

// ---------------------------------------------------------------------------------------------------------------
// Noise
// ---------------------------------------------------------------------------------------------------------------

/// xorshift32: the same seed always gives the same noise.
#[derive(Clone)]
pub struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Self {
        Rng(if seed == 0 { 0x9E37_79B9 } else { seed })
    }
    #[inline]
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }
    /// -1..1.
    #[inline]
    pub fn bipolar(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 * (2.0 / 16_777_216.0) - 1.0
    }
    /// 0..1.
    #[inline]
    pub fn unit(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 * (1.0 / 16_777_216.0)
    }
    /// True with probability `p` (per call).
    #[inline]
    pub fn chance(&mut self, p: f32) -> bool {
        self.unit() < p
    }
}

/// Pink-ish noise (-3 dB per octave to within 0.5 dB, 9 Hz to 20 kHz) from white input.
#[derive(Clone, Default)]
pub struct Pink {
    b: [f32; 3],
}

impl Pink {
    #[inline]
    pub fn tick(&mut self, w: f32) -> f32 {
        self.b[0] = flush(0.997_65 * self.b[0] + w * 0.099_046);
        self.b[1] = flush(0.963 * self.b[1] + w * 0.296_516_4);
        self.b[2] = flush(0.57 * self.b[2] + w * 1.052_691_3);
        (self.b[0] + self.b[1] + self.b[2] + w * 0.1848) * 0.2
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Filters
// ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, Default)]
pub struct OnePole {
    a: f32,
    z: f32,
}

impl OnePole {
    pub fn set(&mut self, fc: f32, sr: f32) {
        self.a = 1.0 - fast_exp2(-TAU * fc.clamp(1.0, sr * 0.45) / sr * 1.442_695);
    }
    #[inline]
    pub fn lp(&mut self, x: f32) -> f32 {
        self.z = flush(self.z + self.a * (x - self.z));
        self.z
    }
    #[inline]
    pub fn hp(&mut self, x: f32) -> f32 {
        x - self.lp(x)
    }
    pub fn state(&self) -> f32 {
        self.z
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Lp,
    Hp,
    Bp,
    Peak,
    LowShelf,
    HighShelf,
}

/// An RBJ biquad in transposed direct form II.
#[derive(Clone)]
pub struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Default for Biquad {
    fn default() -> Self {
        Biquad { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0, z1: 0.0, z2: 0.0 }
    }
}

impl Biquad {
    /// Sets the response; `gain_db` is for the peaking and shelf kinds. Frequencies are clamped to 10 Hz..0.45 sr
    /// and Q to 0.1..40, so any setting is stable.
    pub fn set(&mut self, kind: Kind, fc: f32, q: f32, gain_db: f32, sr: f32) {
        let fc = if fc.is_finite() { fc.clamp(10.0, sr * 0.45) } else { 1000.0 };
        let q = if q.is_finite() { q.clamp(0.1, 40.0) } else { 0.707 };
        let g = if gain_db.is_finite() { gain_db.clamp(-40.0, 40.0) } else { 0.0 };
        let w0 = TAU * fc / sr;
        let (s, c) = (w0.sin(), w0.cos());
        let alpha = s / (2.0 * q);
        let a = 10f32.powf(g / 40.0);
        let (b0, b1, b2, a0, a1, a2) = match kind {
            Kind::Lp => ((1.0 - c) * 0.5, 1.0 - c, (1.0 - c) * 0.5, 1.0 + alpha, -2.0 * c, 1.0 - alpha),
            Kind::Hp => ((1.0 + c) * 0.5, -(1.0 + c), (1.0 + c) * 0.5, 1.0 + alpha, -2.0 * c, 1.0 - alpha),
            Kind::Bp => (alpha, 0.0, -alpha, 1.0 + alpha, -2.0 * c, 1.0 - alpha),
            Kind::Peak => (1.0 + alpha * a, -2.0 * c, 1.0 - alpha * a, 1.0 + alpha / a, -2.0 * c, 1.0 - alpha / a),
            Kind::LowShelf => {
                let beta = 2.0 * a.sqrt() * alpha;
                (a * ((a + 1.0) - (a - 1.0) * c + beta), 2.0 * a * ((a - 1.0) - (a + 1.0) * c), a * ((a + 1.0) - (a - 1.0) * c - beta), (a + 1.0) + (a - 1.0) * c + beta, -2.0 * ((a - 1.0) + (a + 1.0) * c), (a + 1.0) + (a - 1.0) * c - beta)
            }
            Kind::HighShelf => {
                let beta = 2.0 * a.sqrt() * alpha;
                (a * ((a + 1.0) + (a - 1.0) * c + beta), -2.0 * a * ((a - 1.0) + (a + 1.0) * c), a * ((a + 1.0) + (a - 1.0) * c - beta), (a + 1.0) - (a - 1.0) * c + beta, 2.0 * ((a - 1.0) - (a + 1.0) * c), (a + 1.0) - (a - 1.0) * c - beta)
            }
        };
        let r = 1.0 / a0;
        self.b0 = b0 * r;
        self.b1 = b1 * r;
        self.b2 = b2 * r;
        self.a1 = a1 * r;
        self.a2 = a2 * r;
    }
    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = flush(self.b1 * x - self.a1 * y + self.z2);
        self.z2 = flush(self.b2 * x - self.a2 * y);
        y
    }
    pub fn states(&self) -> [f32; 2] {
        [self.z1, self.z2]
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Delay
// ---------------------------------------------------------------------------------------------------------------

/// A circular buffer of power-of-two length. `d` in the read functions counts samples behind the newest one
/// (`d = 0` is the newest).
#[derive(Clone)]
pub struct DelayLine {
    buf: Vec<f32>,
    mask: usize,
    w: usize,
}

impl DelayLine {
    pub fn new(len: usize) -> Self {
        let len = len.next_power_of_two().max(8);
        DelayLine { buf: vec![0.0; len], mask: len - 1, w: 0 }
    }
    pub fn len(&self) -> usize {
        self.buf.len()
    }
    #[inline]
    pub fn write(&mut self, x: f32) {
        self.buf[self.w] = x;
        self.w = (self.w + 1) & self.mask;
    }
    #[inline]
    fn at(&self, k: usize) -> f32 {
        self.buf[(self.w.wrapping_sub(1).wrapping_sub(k)) & self.mask]
    }
    /// Linear interpolation.
    #[inline]
    pub fn read_lin(&self, d: f32) -> f32 {
        let d = d.clamp(0.0, (self.buf.len() - 3) as f32);
        let k = d as usize;
        let f = d - k as f32;
        self.at(k) * (1.0 - f) + self.at(k + 1) * f
    }
    /// Cubic (Catmull-Rom) interpolation; `d` is held to 1..len-3.
    #[inline]
    pub fn read_cubic(&self, d: f32) -> f32 {
        let d = d.clamp(1.0, (self.buf.len() - 3) as f32);
        let k = d as usize;
        let t = d - k as f32;
        let (y0, y1, y2, y3) = (self.at(k - 1), self.at(k), self.at(k + 1), self.at(k + 2));
        let c1 = 0.5 * (y2 - y0);
        let c2 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
        let c3 = 0.5 * (y3 - y0) + 1.5 * (y1 - y2);
        ((c3 * t + c2) * t + c1) * t + y1
    }
    pub fn clear(&mut self) {
        self.buf.iter_mut().for_each(|s| *s = 0.0);
    }
}

/// Pitch change inside a bounded delay: two taps a half window apart, each faded in and out with a raised cosine,
/// the delay of each growing (ratio below 1) or shrinking (above 1) every sample. Ratio 1 is a plain delay of
/// half a window with the taps' gains fixed, so callers bypass it there.
#[derive(Clone)]
pub struct Shifter {
    line: DelayLine,
    ph: f32,
}

impl Shifter {
    pub const WIN: f32 = 2048.0;
    pub fn new() -> Self {
        Shifter { line: DelayLine::new(4096), ph: 0.0 }
    }
    #[inline]
    pub fn tick(&mut self, x: f32, ratio: f32) -> f32 {
        self.line.write(x);
        let ratio = if ratio.is_finite() { ratio.clamp(0.25, 4.0) } else { 1.0 };
        self.ph += (1.0 - ratio) / Self::WIN;
        self.ph -= self.ph.floor();
        let p2 = {
            let p = self.ph + 0.5;
            p - p.floor()
        };
        // sin^2(pi p) = (1 - cos(2 pi p)) / 2, and the other tap's window is the rest.
        let g1 = 0.5 - 0.5 * fast_sin(self.ph + 0.25);
        let a = self.line.read_cubic(2.0 + self.ph * Self::WIN);
        let b = self.line.read_cubic(2.0 + p2 * Self::WIN);
        a * g1 + b * (1.0 - g1)
    }
}

/// Plays the sound backwards in overlapped windows of `N` samples (two taps, raised-cosine windows): the quiet
/// reversed copy of a ghost.
#[derive(Clone)]
pub struct Reverser {
    line: DelayLine,
    ph: f32,
}

impl Reverser {
    pub const N: f32 = 4096.0;
    pub fn new() -> Self {
        Reverser { line: DelayLine::new(16384), ph: 0.0 }
    }
    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        self.line.write(x);
        self.ph += 1.0 / Self::N;
        self.ph -= self.ph.floor();
        let p2 = {
            let p = self.ph + 0.5;
            p - p.floor()
        };
        let g1 = 0.5 - 0.5 * fast_sin(self.ph + 0.25);
        // The delay grows by two per output sample, so the read position runs backwards at normal speed.
        let a = self.line.read_lin(2.0 + 2.0 * self.ph * Self::N);
        let b = self.line.read_lin(2.0 + 2.0 * p2 * Self::N);
        a * g1 + b * (1.0 - g1)
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Level
// ---------------------------------------------------------------------------------------------------------------

/// Bit depth and sample rate reduction: a zero-order hold (no anti-alias filter, so it aliases like the real
/// thing) that rounds to `2^(bits-1)` levels each side of zero. 16 bits and a ratio of 1 or more pass the signal
/// through exactly.
#[derive(Clone, Default)]
pub struct Crusher {
    held: f32,
    phase: f32,
}

impl Crusher {
    #[inline]
    pub fn tick(&mut self, x: f32, bits: f32, ratio: f32) -> f32 {
        if bits >= 16.0 && ratio >= 1.0 {
            self.held = x;
            self.phase = 0.0;
            return x;
        }
        self.phase += ratio.clamp(0.001, 1.0);
        if self.phase >= 1.0 {
            self.phase -= 1.0;
            let levels = fast_exp2((bits.clamp(1.0, 16.0)) - 1.0);
            self.held = ((x.clamp(-1.0, 1.0) * levels).round() / levels).clamp(-1.0, 1.0);
        }
        self.held
    }
}

/// Peak follower: instant-ish attack, slow release.
#[derive(Clone, Default)]
pub struct Follower {
    pub env: f32,
}

impl Follower {
    #[inline]
    pub fn tick(&mut self, x: f32, att: f32, rel: f32) -> f32 {
        let a = x.abs();
        let k = if a > self.env { att } else { rel };
        self.env = flush(self.env + (a - self.env) * k);
        self.env
    }
}

/// One-pole smoothing coefficient for a time constant `secs`.
#[inline]
pub fn coef(secs: f32, sr: f32) -> f32 {
    1.0 - fast_exp2(-1.442_695 / (secs.max(1.0e-5) * sr))
}

/// A compander: gain from a level detector, `amount` 0..1 of a ratio law around `reference`. Quiet passages come
/// up and loud ones come down (a radio's limiter); with a slow release it pumps, the noise breathing in the gaps.
#[derive(Clone, Default)]
pub struct Compander {
    env: Follower,
    pub gain: f32,
}

impl Compander {
    #[inline]
    pub fn tick(&mut self, x: f32, amount: f32, att: f32, rel: f32) -> f32 {
        if amount <= 0.0 {
            self.gain = 1.0;
            return x;
        }
        let e = self.env.tick(x, att, rel).max(1.0e-4);
        let g = fast_exp2(-fast_log2(e / 0.25) * 0.7 * amount).clamp(0.2, 6.0);
        self.gain += (g - self.gain) * 0.02;
        x * self.gain
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Faults
// ---------------------------------------------------------------------------------------------------------------

/// Poisson clicks (short) and pops (longer, lower), at their own rates per second.
#[derive(Clone, Default)]
pub struct Crackle {
    click: f32,
    pop: f32,
    lp: OnePole,
    sr: f32,
    pub events: u32,
}

impl Crackle {
    pub fn tick(&mut self, rng: &mut Rng, clicks: f32, pops: f32, amp: f32, sr: f32) -> f32 {
        if clicks > 0.0 && rng.chance(clicks / sr) {
            self.click = amp * (0.15 + 0.85 * rng.unit()) * if rng.next_u32() & 1 == 0 { 1.0 } else { -1.0 };
            self.events += 1;
        }
        if pops > 0.0 && rng.chance(pops / sr) {
            self.pop = amp * (1.0 + rng.unit()) * 1.5 * if rng.next_u32() & 1 == 0 { 1.0 } else { -1.0 };
            self.events += 1;
        }
        if self.sr != sr {
            self.sr = sr;
            self.lp.set(900.0, sr);
        }
        let y = self.click + self.lp.lp(self.pop) * 2.0;
        self.click = flush(self.click * 0.9);
        self.pop = flush(self.pop * 0.992);
        y
    }
}

/// Random gain dips: at `rate` per second the gain falls to `1 - depth` for about `ms` milliseconds (half to one
/// and a half times that) and comes back, with 1 ms ramps.
#[derive(Clone)]
pub struct Dropout {
    g: f32,
    left: u32,
    depth: f32,
    pub events: u32,
}

impl Default for Dropout {
    fn default() -> Self {
        Dropout { g: 1.0, left: 0, depth: 0.0, events: 0 }
    }
}

impl Dropout {
    #[inline]
    pub fn tick(&mut self, rng: &mut Rng, rate: f32, depth: f32, ms: f32, sr: f32) -> f32 {
        if rate <= 0.0 && self.left == 0 {
            self.g += (1.0 - self.g) * coef(0.001, sr);
            return self.g;
        }
        if self.left == 0 && rng.chance(rate / sr) {
            self.left = (ms * (0.5 + rng.unit()) * 0.001 * sr) as u32 + 1;
            self.depth = depth.clamp(0.0, 1.0) * (0.6 + 0.4 * rng.unit());
            self.events += 1;
        }
        let target = if self.left > 0 {
            self.left -= 1;
            1.0 - self.depth
        } else {
            1.0
        };
        self.g += (target - self.g) * coef(0.001, sr);
        self.g
    }
}

/// Smooth random in -1..1: a new random target `rate` times a second, reached through two one-poles.
#[derive(Clone, Default)]
pub struct Wander {
    a: f32,
    b: f32,
    tgt: f32,
    cnt: f32,
}

impl Wander {
    #[inline]
    pub fn tick(&mut self, rng: &mut Rng, rate: f32, sr: f32) -> f32 {
        let rate = rate.clamp(0.01, sr * 0.1);
        self.cnt += rate / sr;
        if self.cnt >= 1.0 {
            self.cnt -= 1.0;
            self.tgt = rng.bipolar();
        }
        let k = (rate * 2.2 / sr).clamp(1.0e-6, 0.5);
        self.a = flush(self.a + k * (self.tgt - self.a));
        self.b = flush(self.b + k * (self.a - self.b));
        (self.b * 1.6).clamp(-1.0, 1.0)
    }
}

/// How far a tape or record is off speed, as a delay offset in samples (zero mean). The deviations are the peak
/// pitch error as a fraction (0.002 is 0.2 %, 3.5 cents): `wow` a slow sine, `flutter` a fast one with a random
/// part, `drift` a slow random walk. Pitch error is the offset's rate of change, so each term's offset is its
/// deviation divided by 2 pi times its rate.
#[derive(Clone, Default)]
pub struct WowFlutter {
    pw: f32,
    pf: f32,
    drift: Wander,
    jitter: Wander,
}

impl WowFlutter {
    #[allow(clippy::too_many_arguments)]
    #[inline]
    pub fn tick(&mut self, rng: &mut Rng, wow: f32, wow_hz: f32, flutter: f32, flutter_hz: f32, drift: f32, sr: f32) -> f32 {
        let mut o = 0.0;
        self.pw += wow_hz / sr;
        self.pw -= self.pw.floor();
        self.pf += flutter_hz / sr;
        self.pf -= self.pf.floor();
        if wow > 0.0 {
            o += wow / (TAU * wow_hz.max(0.05)) * sr * fast_sin(self.pw);
        }
        if flutter > 0.0 {
            let j = self.jitter.tick(rng, flutter_hz * 0.7, sr);
            o += flutter / (TAU * flutter_hz.max(0.5)) * sr * (0.7 * fast_sin(self.pf) + 0.3 * j);
        }
        if drift > 0.0 {
            o += drift / (TAU * 0.7) * sr * self.drift.tick(rng, 0.7, sr);
        }
        o.clamp(-3000.0, 3000.0)
    }
}

/// A 15-bit linear-feedback shift register stepped at `hz`: the one-bit noise channel of a small console.
#[derive(Clone)]
pub struct Lfsr {
    reg: u16,
    phase: f32,
    bit: f32,
}

impl Default for Lfsr {
    fn default() -> Self {
        Lfsr { reg: 0x4000, phase: 0.0, bit: 1.0 }
    }
}

impl Lfsr {
    #[inline]
    pub fn tick(&mut self, hz: f32, sr: f32) -> f32 {
        self.phase += (hz / sr).clamp(0.0, 1.0);
        if self.phase >= 1.0 {
            self.phase -= 1.0;
            let fb = (self.reg ^ (self.reg >> 1)) & 1;
            self.reg = (self.reg >> 1) | (fb << 14);
            self.bit = if self.reg & 1 == 1 { 1.0 } else { -1.0 };
        }
        self.bit
    }
}

#[cfg(test)]
#[path = "blocks/tests.rs"]
mod tests;
