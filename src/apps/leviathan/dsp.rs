//! The building blocks of Leviathan, each a real, named topology (no stand-ins):
//!
//! - `Saw`: a PolyBLEP sawtooth (the two-sample polynomial band-limited step of Valimaki and Huovilainen).
//! - `Svf`: the trapezoidal-integrated state-variable filter (Zavalishin / Simper "Cytomic" form), giving low, band and
//!   high pass from one pair of states. Used for the formants, the crossover, the safety high-pass and the noise.
//! - `Ladder`: a four-pole transistor-ladder low-pass in zero-delay-feedback form, the feedback loop solved exactly for
//!   the linear ladder each sample. The drive before it is a soft clip, so the loop itself stays linear and stable.
//! - `Fdn`: an eight-line feedback delay network reverb (orthonormal Hadamard mix, per-line decay gains set from T60,
//!   one-pole damping in each line).
//! - `Ensemble`: a three-tap modulated delay (the string-machine "ensemble" chorus), taps 120 degrees apart.
//! - `Glue`: a feed-forward peak compressor with a soft knee (dB domain).
//! - `Limiter`: a look-ahead brick-wall limiter whose detector reads the inter-sample peak from a 4x polyphase
//!   windowed-sinc interpolator, with a window-minimum then box-average gain path so the gain is down before a peak
//!   arrives (the delay is chosen so that this is guaranteed, see `Limiter::tick`).
//! - `DcBlock`: the one-pole, one-zero DC blocker.
//!
//! Everything here is allocation-free after `new`, and nothing panics on any input (non-finite input is zeroed where
//! it could otherwise lodge in a state).

use std::f32::consts::PI;

/// xorshift32 noise: one word of state, deterministic for a seed.
#[derive(Clone, Copy)]
pub struct Rng(pub u32);

impl Rng {
    #[inline]
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }
    /// Uniform in [-1, 1).
    #[inline]
    pub fn bipolar(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 * (2.0 / 16_777_216.0) - 1.0
    }
    /// Uniform in [0, 1).
    #[inline]
    pub fn unit(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 * (1.0 / 16_777_216.0)
    }
}

/// tanh by its Pade approximant, clamped so the result never leaves -1..1.
#[inline]
pub fn soft(x: f32) -> f32 {
    let x = x.clamp(-3.0, 3.0);
    (x * (27.0 + x * x) / (27.0 + 9.0 * x * x)).clamp(-1.0, 1.0)
}

/// A triangle wavefolder: the identity between -1 and 1, folded back at each edge for anything larger (the classic
/// Buchla/Serge folding characteristic in its idealised, piecewise-linear form).
#[inline]
pub fn fold(x: f32) -> f32 {
    if !x.is_finite() {
        return 0.0;
    }
    // Period 4: rises -1..1 over [-1, 1], falls back over [1, 3].
    let t = (x + 1.0) * 0.25;
    let f = t - t.floor();
    if f < 0.5 {
        4.0 * f - 1.0
    } else {
        3.0 - 4.0 * f
    }
}

/// The PolyBLEP correction for a unit step at phase 0 (two-sample polynomial residual).
#[inline]
fn blep(t: f32, dt: f32) -> f32 {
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

/// A PolyBLEP sawtooth, -1..1 (before the small overshoot of the correction).
#[derive(Clone, Copy, Default)]
pub struct Saw {
    pub phase: f32,
}

impl Saw {
    /// One sample at `dt` = frequency / sample rate (0 stops it; the tape at rest).
    #[inline]
    pub fn next(&mut self, dt: f32) -> f32 {
        let dt = dt.clamp(0.0, 0.45);
        let t = self.phase;
        let y = 2.0 * t - 1.0 - if dt > 0.0 { blep(t, dt) } else { 0.0 };
        self.phase += dt;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        y
    }
}

/// The trapezoidal SVF (Andrew Simper's form of Zavalishin's TPT state-variable filter).
#[derive(Clone, Copy, Default)]
pub struct Svf {
    ic1: f32,
    ic2: f32,
    pub k: f32,
    a1: f32,
    a2: f32,
    a3: f32,
}

pub struct SvfOut {
    pub lp: f32,
    pub bp: f32,
    pub hp: f32,
}

impl Svf {
    pub fn new(fc: f32, q: f32, fs: f32) -> Svf {
        let mut s = Svf::default();
        s.set(fc, q, fs);
        s
    }
    /// Corner `fc` Hz, quality `q`. Costs one `tan`: call it at control rate.
    pub fn set(&mut self, fc: f32, q: f32, fs: f32) {
        let g = (PI * (fc / fs).clamp(1.0e-5, 0.49)).tan();
        let k = 1.0 / q.max(0.05);
        self.k = k;
        self.a1 = 1.0 / (1.0 + g * (g + k));
        self.a2 = g * self.a1;
        self.a3 = g * self.a2;
    }
    #[inline]
    pub fn tick(&mut self, v0: f32) -> SvfOut {
        let v3 = v0 - self.ic2;
        let v1 = self.a1 * self.ic1 + self.a2 * v3;
        let v2 = self.ic2 + self.a2 * self.ic1 + self.a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        if !(self.ic1.is_finite() && self.ic2.is_finite()) {
            self.reset();
        }
        SvfOut { lp: v2, bp: v1, hp: v0 - self.k * v1 - v2 }
    }
    #[inline]
    pub fn lp(&mut self, x: f32) -> f32 {
        self.tick(x).lp
    }
    #[inline]
    pub fn hp(&mut self, x: f32) -> f32 {
        self.tick(x).hp
    }
    /// Band-pass normalised to unity gain at the centre.
    #[inline]
    pub fn bp(&mut self, x: f32) -> f32 {
        let k = self.k;
        self.tick(x).bp * k
    }
    pub fn reset(&mut self) {
        self.ic1 = 0.0;
        self.ic2 = 0.0;
    }
}

/// A four-pole ladder low-pass in zero-delay-feedback form.
///
/// Each stage is a trapezoidal one-pole, y = G x + (1 - G) s with G = g / (1 + g), g = tan(pi fc / fs). Chaining four
/// gives y4 = G^4 u + sigma, sigma being the states' share; with u = x - k y4 the loop solves to
/// y4 = (G^4 x + sigma) / (1 + k G^4), so the feedback is exact and there is no unit delay in it.
#[derive(Clone, Copy, Default)]
pub struct Ladder {
    s: [f32; 4],
    big_g: f32,
    k: f32,
}

impl Ladder {
    /// `res` 0..1 maps to feedback 0..3.6 (just short of self-oscillation at 4).
    pub fn set(&mut self, fc: f32, res: f32, fs: f32) {
        let g = (PI * (fc / fs).clamp(1.0e-5, 0.45)).tan();
        self.big_g = g / (1.0 + g);
        self.k = 3.6 * res.clamp(0.0, 1.0);
    }
    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        let g = self.big_g;
        let m = 1.0 - g;
        // A ladder loses low end as resonance rises (DC gain 1 / (1 + k)); part of it is given back at the input, which
        // matters for a bass instrument.
        let x = x * (1.0 + 0.6 * self.k);
        let sigma = g * g * g * m * self.s[0] + g * g * m * self.s[1] + g * m * self.s[2] + m * self.s[3];
        let g4 = g * g * g * g;
        let y4 = (g4 * x + sigma) / (1.0 + self.k * g4);
        let mut u = x - self.k * y4;
        for s in self.s.iter_mut() {
            let v = (u - *s) * g;
            let y = v + *s;
            *s = y + v;
            u = y;
        }
        if !u.is_finite() {
            self.reset();
            return 0.0;
        }
        u
    }
    pub fn reset(&mut self) {
        self.s = [0.0; 4];
    }
}

/// One-pole smoothing coefficient for a time constant of `secs`.
#[inline]
pub fn coef(secs: f32, fs: f32) -> f32 {
    1.0 - (-1.0 / (secs.max(1.0e-4) * fs)).exp()
}

/// The DC blocker y = x - x[-1] + R y[-1], corner about 5 Hz.
#[derive(Clone, Copy, Default)]
pub struct DcBlock {
    x1: f32,
    y1: f32,
}

impl DcBlock {
    #[inline]
    pub fn tick(&mut self, x: f32, r: f32) -> f32 {
        let y = x - self.x1 + r * self.y1;
        self.x1 = x;
        self.y1 = if y.is_finite() { y } else { 0.0 };
        self.y1
    }
}

// ------------------------------------------------------------------------------------------------ reverb

/// Line lengths at 48 kHz: mutually prime, 40 to 102 ms, so the echo density builds fast and no two lines share a
/// period.
const FDN_LEN: [usize; 8] = [1931, 2251, 2687, 3137, 3571, 4013, 4457, 4877];
/// Room for every line at up to 192 kHz.
const FDN_CAP: usize = 4877 * 4 + 8;

pub struct Fdn {
    lines: Vec<f32>,
    len: [usize; 8],
    w: usize,
    g: [f32; 8],
    lp: [f32; 8],
    damp: f32,
}

impl Fdn {
    pub fn new(fs: f32) -> Fdn {
        let mut f = Fdn { lines: vec![0.0; FDN_CAP * 8], len: [1; 8], w: 0, g: [0.0; 8], lp: [0.0; 8], damp: 0.5 };
        f.set_rate(fs);
        f.set(6.0, 4000.0, fs);
        f
    }
    pub fn set_rate(&mut self, fs: f32) {
        for (l, base) in self.len.iter_mut().zip(FDN_LEN) {
            *l = ((base as f32 * fs / 48_000.0) as usize).clamp(16, FDN_CAP - 2);
        }
        self.lines.iter_mut().for_each(|v| *v = 0.0);
        self.lp = [0.0; 8];
    }
    /// `t60` seconds to fall 60 dB (at low frequencies), damping corner `damp_hz`.
    pub fn set(&mut self, t60: f32, damp_hz: f32, fs: f32) {
        for k in 0..8 {
            self.g[k] = 10f32.powf(-3.0 * self.len[k] as f32 / (fs * t60.max(0.1)));
        }
        self.damp = (-2.0 * PI * damp_hz.clamp(200.0, fs * 0.45) / fs).exp();
    }
    #[inline]
    pub fn tick(&mut self, l: f32, r: f32) -> (f32, f32) {
        let mut y = [0.0f32; 8];
        for k in 0..8 {
            let mut at = self.w + FDN_CAP - self.len[k];
            if at >= FDN_CAP {
                at -= FDN_CAP;
            }
            let v = self.lines[k * FDN_CAP + at];
            // damping: a one-pole low-pass in each line, so the highs die first
            self.lp[k] = v + (self.lp[k] - v) * self.damp;
            y[k] = self.lp[k];
        }
        // the 8 x 8 Hadamard mix by three butterfly stages, scaled to be orthonormal
        let mut h = y;
        let mut span = 1;
        while span < 8 {
            let mut i = 0;
            while i < 8 {
                for j in i..i + span {
                    let (a, b) = (h[j], h[j + span]);
                    h[j] = a + b;
                    h[j + span] = a - b;
                }
                i += span * 2;
            }
            span *= 2;
        }
        let norm = 0.353_553_4;
        for k in 0..8 {
            let input = if k % 2 == 0 { l } else { r } * if k & 2 == 0 { 0.5 } else { -0.5 };
            let mut v = input + h[k] * norm * self.g[k];
            if !(v.abs() > 1.0e-15) || !v.is_finite() {
                v = 0.0; // flush: a decaying tail would otherwise end in denormals
            }
            self.lines[k * FDN_CAP + self.w] = v;
        }
        self.w += 1;
        if self.w >= FDN_CAP {
            self.w = 0;
        }
        ((y[0] - y[2] + y[4] - y[6]) * 0.5, (y[1] - y[3] + y[5] - y[7]) * 0.5)
    }
}

// ------------------------------------------------------------------------------------------------ ensemble

const ENS_CAP: usize = 8192;

/// A three-tap modulated delay fed from one input, read at two sets of phases for left and right.
pub struct Ensemble {
    buf: Vec<f32>,
    w: usize,
    ph: f32,
    ph2: f32,
}

impl Ensemble {
    pub fn new() -> Ensemble {
        Ensemble { buf: vec![0.0; ENS_CAP], w: 0, ph: 0.0, ph2: 0.0 }
    }
    #[inline]
    fn read(&self, delay: f32) -> f32 {
        let d = delay.clamp(1.0, (ENS_CAP - 2) as f32);
        let i = d.floor();
        let f = d - i;
        let a = (self.w + ENS_CAP - i as usize) % ENS_CAP;
        let b = (a + ENS_CAP - 1) % ENS_CAP;
        self.buf[a] * (1.0 - f) + self.buf[b] * f
    }
    /// One sample in, (left, right) chorus out. The slow LFO (0.21 Hz) gives the swirl, the fast one (5.3 Hz, a tenth of
    /// the depth) the shimmer, as in the string-machine ensembles this models.
    #[inline]
    pub fn tick(&mut self, x: f32, fs: f32) -> (f32, f32) {
        self.buf[self.w] = if x.is_finite() { x } else { 0.0 };
        self.ph += 0.21 / fs;
        if self.ph >= 1.0 {
            self.ph -= 1.0;
        }
        self.ph2 += 5.3 / fs;
        if self.ph2 >= 1.0 {
            self.ph2 -= 1.0;
        }
        let base = 0.009 * fs;
        let depth = 0.0035 * fs;
        let mut l = 0.0;
        let mut r = 0.0;
        for t in 0..3 {
            let o = t as f32 / 3.0;
            let dl = base + depth * ((self.ph + o) * 2.0 * PI).sin() + 0.1 * depth * ((self.ph2 + o) * 2.0 * PI).sin();
            let dr = base + depth * ((self.ph + o + 1.0 / 6.0) * 2.0 * PI).sin() + 0.1 * depth * ((self.ph2 + o + 0.5) * 2.0 * PI).sin();
            l += self.read(dl);
            r += self.read(dr);
        }
        self.w = (self.w + 1) % ENS_CAP;
        (l / 3.0, r / 3.0)
    }
}

// ------------------------------------------------------------------------------------------------ dynamics

/// A feed-forward compressor, stereo-linked (one gain for both sides, so it cannot move the image).
#[derive(Clone, Copy, Default)]
pub struct Glue {
    env: f32,
    gr_db: f32,
}

impl Glue {
    /// The gain for this sample. `thr_db` threshold, `ratio`, 6 dB soft knee, 30 ms attack, 300 ms release on the gain
    /// reduction (slow attack on purpose: the transient of a hit gets through before the glue grips, which is the punch).
    #[inline]
    pub fn tick(&mut self, l: f32, r: f32, thr_db: f32, ratio: f32, fs: f32) -> f32 {
        let x = l.abs().max(r.abs());
        let x = if x.is_finite() { x } else { 0.0 };
        // peak detector: 2 ms up, 120 ms down
        let c = if x > self.env { coef(0.002, fs) } else { coef(0.12, fs) };
        self.env += (x - self.env) * c;
        let db = 20.0 * (self.env + 1.0e-9).log10();
        let over = db - thr_db;
        let knee = 6.0;
        let slope = 1.0 - 1.0 / ratio.max(1.0);
        let want = if over <= -knee * 0.5 {
            0.0
        } else if over >= knee * 0.5 {
            over * slope
        } else {
            slope * (over + knee * 0.5).powi(2) / (2.0 * knee)
        };
        let c = if want > self.gr_db { coef(0.03, fs) } else { coef(0.3, fs) };
        self.gr_db += (want - self.gr_db) * c;
        10f32.powf(-self.gr_db / 20.0)
    }
    pub fn reduction_db(&self) -> f32 {
        self.gr_db
    }
}

/// Look-ahead, in samples (2 ms at 48 kHz): the gain ramps down over this long before a peak.
pub const LOOK: usize = 96;
/// Taps per phase of the 4x interpolator.
const TP_TAPS: usize = 12;
/// The interpolated point lies between taps `TP_MID` and `TP_MID + 1` of the history.
const TP_MID: usize = 5;
/// The ring for the delayed audio. The history's middle sample is already `TP_TAPS - TP_MID - 1` samples old when it
/// is written here; `LOOK - 1` more puts it exactly under the gain that was computed for it (see `tick`).
const DELAY: usize = LOOK - 1;

/// The true-peak-aware limiter (see the module notes).
pub struct Limiter {
    hist: [[f32; TP_TAPS]; 2],
    kern: [[f32; TP_TAPS]; 3],
    delay: [[f32; DELAY + 1]; 2],
    dw: usize,
    req: [f32; LOOK],
    rw: usize,
    run_min: f32,
    min_age: usize,
    boxv: [f32; LOOK],
    sum: f64,
    gain: f32,
    pub ceiling: f32,
}

impl Limiter {
    pub fn new() -> Limiter {
        // 4x polyphase windowed sinc (Hann window over the 12 taps), phases at 1/4, 2/4, 3/4 of the way from tap
        // TP_MID to TP_MID + 1, each normalised to unity gain at DC.
        let mut kern = [[0.0f32; TP_TAPS]; 3];
        for (p, row) in kern.iter_mut().enumerate() {
            let at = TP_MID as f32 + (p + 1) as f32 * 0.25;
            let mut sum = 0.0;
            for (k, v) in row.iter_mut().enumerate() {
                let t = at - k as f32;
                let sinc = if t.abs() < 1e-6 { 1.0 } else { (PI * t).sin() / (PI * t) };
                let w = 0.5 + 0.5 * (PI * t / (TP_TAPS as f32 * 0.5 + 0.5)).cos();
                *v = sinc * w.max(0.0);
                sum += *v;
            }
            for v in row.iter_mut() {
                *v /= sum;
            }
        }
        Limiter { hist: [[0.0; TP_TAPS]; 2], kern, delay: [[0.0; DELAY + 1]; 2], dw: 0, req: [1.0; LOOK], rw: 0, run_min: 1.0, min_age: 0, boxv: [1.0; LOOK], sum: LOOK as f64, gain: 1.0, ceiling: 0.891 }
    }

    /// The highest absolute value the signal reaches between the two middle samples of the history, read at four
    /// points (the two samples and three interpolated between them).
    #[inline]
    fn true_peak(&self, ch: usize) -> f32 {
        let h = &self.hist[ch];
        let mut m = h[TP_MID].abs().max(h[TP_MID + 1].abs());
        for row in &self.kern {
            let mut acc = 0.0;
            for k in 0..TP_TAPS {
                acc += row[k] * h[k];
            }
            m = m.max(acc.abs());
        }
        m
    }

    /// One stereo sample in; the limited sample from `DELAY` samples ago out, with the gain applied.
    ///
    /// Why it is safe: `req[n]` is the gain that sample pair n needs. The window minimum m[n] covers req[n - LOOK + 1
    /// ..= n], and the box average s[n] of m over the last LOOK values averages only values that all include
    /// req[n - LOOK + 1], so s[n] <= req[n - LOOK + 1]. The release only ever raises the gain towards s, never above it.
    /// So the gain applied to the sample that req[n - LOOK + 1] was computed for is at most what it needs; the delay
    /// line is sized to hand out exactly that sample now.
    #[inline]
    pub fn tick(&mut self, l: f32, r: f32, rel: f32) -> (f32, f32) {
        for (ch, x) in [l, r].into_iter().enumerate() {
            let h = &mut self.hist[ch];
            h.copy_within(1.., 0);
            h[TP_TAPS - 1] = if x.is_finite() { x } else { 0.0 };
        }
        let tp = self.true_peak(0).max(self.true_peak(1));
        let need = if tp > self.ceiling { self.ceiling / tp } else { 1.0 };
        // the sliding minimum over LOOK values, recomputed only when the minimum leaves the window
        self.req[self.rw] = need;
        self.rw = (self.rw + 1) % LOOK;
        self.min_age += 1;
        if need <= self.run_min {
            self.run_min = need;
            self.min_age = 0;
        } else if self.min_age >= LOOK {
            let mut m = 1.0f32;
            let mut age = 0;
            for a in 0..LOOK {
                let v = self.req[(self.rw + LOOK - 1 - a) % LOOK];
                if v < m {
                    m = v;
                    age = a;
                }
            }
            self.run_min = m;
            self.min_age = age;
        }
        // the box average of the minimum
        let old = self.boxv[self.rw];
        self.boxv[self.rw] = self.run_min;
        self.sum += self.run_min as f64 - old as f64;
        let s = ((self.sum / LOOK as f64) as f32).clamp(0.0, 1.0);
        self.gain = if s < self.gain { s } else { self.gain + (s - self.gain) * rel };
        // the delayed audio: the sample in the middle of the history that req[n - LOOK + 1] covered
        let mut out = [0.0f32; 2];
        for ch in 0..2 {
            let x = self.hist[ch][TP_MID + 1];
            self.delay[ch][self.dw] = x;
            let rd = (self.dw + 1) % (DELAY + 1);
            out[ch] = self.delay[ch][rd] * self.gain;
        }
        self.dw = (self.dw + 1) % (DELAY + 1);
        (out[0], out[1])
    }

    /// The gain applied now (1 = no limiting).
    pub fn gain(&self) -> f32 {
        self.gain
    }
}
