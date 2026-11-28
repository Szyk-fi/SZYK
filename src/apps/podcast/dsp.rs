//! The signal processing of the Podcast app: biquads, a gate, a compressor, a de-esser, a three-band tone control, a
//! look-ahead limiter, a ducker, and the loudness meter (ITU-R BS.1770-4 K-weighting with the -70 LUFS and -10 LU gates,
//! 4x oversampled true peak). Nothing here allocates after construction and nothing can panic on a strange value: every
//! input is clamped and every output is finite.

use std::f32::consts::PI;

pub fn db_to_lin(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

pub fn lin_to_db(x: f32) -> f32 {
    20.0 * x.max(1e-9).log10()
}

/// One-pole smoothing coefficient for a time constant in seconds (0 = instant).
pub fn coef(sr: f32, secs: f32) -> f32 {
    if secs <= 0.0 {
        0.0
    } else {
        (-1.0 / (secs * sr)).exp()
    }
}

fn fin(x: f32) -> f32 {
    if x.is_finite() {
        x
    } else {
        0.0
    }
}

// ------------------------------------------------------------------------------------------------ biquad

#[derive(Clone, Copy, Debug)]
pub struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Biquad {
    pub fn identity() -> Biquad {
        Biquad { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0, z1: 0.0, z2: 0.0 }
    }

    fn set(&mut self, b0: f32, b1: f32, b2: f32, a0: f32, a1: f32, a2: f32) {
        let k = 1.0 / a0;
        self.b0 = b0 * k;
        self.b1 = b1 * k;
        self.b2 = b2 * k;
        self.a1 = a1 * k;
        self.a2 = a2 * k;
    }

    pub fn set_raw(&mut self, b: [f32; 3], a1: f32, a2: f32) {
        self.b0 = b[0];
        self.b1 = b[1];
        self.b2 = b[2];
        self.a1 = a1;
        self.a2 = a2;
    }

    /// Second-order high-pass (RBJ cookbook).
    pub fn hpf(&mut self, sr: f32, f: f32, q: f32) {
        let w = 2.0 * PI * f.clamp(5.0, sr * 0.45) / sr;
        let (s, c) = w.sin_cos();
        let al = s / (2.0 * q.max(0.1));
        self.set((1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0, 1.0 + al, -2.0 * c, 1.0 - al);
    }

    pub fn lpf(&mut self, sr: f32, f: f32, q: f32) {
        let w = 2.0 * PI * f.clamp(5.0, sr * 0.45) / sr;
        let (s, c) = w.sin_cos();
        let al = s / (2.0 * q.max(0.1));
        self.set((1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0, 1.0 + al, -2.0 * c, 1.0 - al);
    }

    pub fn low_shelf(&mut self, sr: f32, f: f32, gain_db: f32) {
        let a = 10f32.powf(gain_db / 40.0);
        let w = 2.0 * PI * f.clamp(5.0, sr * 0.45) / sr;
        let (s, c) = w.sin_cos();
        let beta = 2.0 * a.sqrt() * (s / 2.0 * (2.0f32).sqrt());
        self.set(
            a * ((a + 1.0) - (a - 1.0) * c + beta),
            2.0 * a * ((a - 1.0) - (a + 1.0) * c),
            a * ((a + 1.0) - (a - 1.0) * c - beta),
            (a + 1.0) + (a - 1.0) * c + beta,
            -2.0 * ((a - 1.0) + (a + 1.0) * c),
            (a + 1.0) + (a - 1.0) * c - beta,
        );
    }

    pub fn high_shelf(&mut self, sr: f32, f: f32, gain_db: f32) {
        let a = 10f32.powf(gain_db / 40.0);
        let w = 2.0 * PI * f.clamp(5.0, sr * 0.45) / sr;
        let (s, c) = w.sin_cos();
        let beta = 2.0 * a.sqrt() * (s / 2.0 * (2.0f32).sqrt());
        self.set(
            a * ((a + 1.0) + (a - 1.0) * c + beta),
            -2.0 * a * ((a - 1.0) + (a + 1.0) * c),
            a * ((a + 1.0) + (a - 1.0) * c - beta),
            (a + 1.0) - (a - 1.0) * c + beta,
            2.0 * ((a - 1.0) - (a + 1.0) * c),
            (a + 1.0) - (a - 1.0) * c - beta,
        );
    }

    pub fn peak(&mut self, sr: f32, f: f32, q: f32, gain_db: f32) {
        let a = 10f32.powf(gain_db / 40.0);
        let w = 2.0 * PI * f.clamp(5.0, sr * 0.45) / sr;
        let (s, c) = w.sin_cos();
        let al = s / (2.0 * q.max(0.1));
        self.set(1.0 + al * a, -2.0 * c, 1.0 - al * a, 1.0 + al / a, -2.0 * c, 1.0 - al / a);
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        if !y.is_finite() {
            self.z1 = 0.0;
            self.z2 = 0.0;
            return 0.0;
        }
        y
    }

    /// The magnitude response at `f` Hz, in dB (for the EQ picture).
    pub fn response_db(&self, sr: f32, f: f32) -> f32 {
        let w = 2.0 * PI * f / sr;
        let (c1, s1, c2, s2) = (w.cos(), w.sin(), (2.0 * w).cos(), (2.0 * w).sin());
        let nr = self.b0 + self.b1 * c1 + self.b2 * c2;
        let ni = -(self.b1 * s1 + self.b2 * s2);
        let dr = 1.0 + self.a1 * c1 + self.a2 * c2;
        let di = -(self.a1 * s1 + self.a2 * s2);
        let n = (nr * nr + ni * ni).max(1e-20);
        let d = (dr * dr + di * di).max(1e-20);
        10.0 * (n / d).log10()
    }
}

// ------------------------------------------------------------------------------------------------ gate

/// A downward expander that closes to `-range_db`: the level follower sees the peak, the gate opens at the threshold and
/// closes 4 dB below it (hysteresis), holds for 150 ms and moves with its own attack and release.
#[derive(Clone, Debug)]
pub struct Gate {
    env: f32,
    open: bool,
    hold: u32,
    gain: f32,
    a_env: f32,
    r_env: f32,
    a_gain: f32,
    r_gain: f32,
    hold_len: u32,
    pub on: bool,
    pub threshold_db: f32,
    pub range_db: f32,
}

impl Gate {
    pub fn new(sr: f32) -> Gate {
        Gate { env: 0.0, open: false, hold: 0, gain: 0.0, a_env: coef(sr, 0.0005), r_env: coef(sr, 0.05), a_gain: coef(sr, 0.004), r_gain: coef(sr, 0.12), hold_len: (sr * 0.15) as u32, on: false, threshold_db: -80.0, range_db: 40.0 }
    }

    pub fn set_rate(&mut self, sr: f32) {
        *self = Gate { on: self.on, threshold_db: self.threshold_db, range_db: self.range_db, ..Gate::new(sr) };
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        if !self.on {
            self.gain = 1.0;
            return x;
        }
        let a = x.abs();
        self.env = if a > self.env { a + (self.env - a) * self.a_env } else { a + (self.env - a) * self.r_env };
        let db = lin_to_db(self.env);
        if db > self.threshold_db {
            self.open = true;
            self.hold = self.hold_len;
        } else if db < self.threshold_db - 4.0 {
            if self.hold > 0 {
                self.hold -= 1;
            } else {
                self.open = false;
            }
        }
        let floor = db_to_lin(-self.range_db.max(0.0));
        let target = if self.open { 1.0 } else { floor };
        let c = if target > self.gain { self.a_gain } else { self.r_gain };
        self.gain = target + (self.gain - target) * c;
        x * self.gain
    }

    pub fn is_open(&self) -> bool {
        !self.on || self.open
    }

    /// How far the gate is closed now, in dB (0 when open).
    pub fn reduction_db(&self) -> f32 {
        -lin_to_db(self.gain.max(1e-4)).min(0.0).max(-80.0) * if self.on { 1.0 } else { 0.0 }
    }
}

// ------------------------------------------------------------------------------------------------ compressor

#[derive(Clone, Debug)]
pub struct Comp {
    env_db: f32,
    gr_db: f32,
    a: f32,
    r: f32,
    ga: f32,
    gr: f32,
    pub threshold_db: f32,
    pub ratio: f32,
    pub makeup_db: f32,
    pub knee_db: f32,
}

impl Comp {
    pub fn new(sr: f32) -> Comp {
        Comp { env_db: -90.0, gr_db: 0.0, a: coef(sr, 0.002), r: coef(sr, 0.05), ga: coef(sr, 0.010), gr: coef(sr, 0.150), threshold_db: 0.0, ratio: 1.0, makeup_db: 0.0, knee_db: 6.0 }
    }

    pub fn set_rate(&mut self, sr: f32) {
        *self = Comp { threshold_db: self.threshold_db, ratio: self.ratio, makeup_db: self.makeup_db, knee_db: self.knee_db, ..Comp::new(sr) };
    }

    /// The static curve: output level for an input level, both in dB (the picture draws this).
    pub fn curve_db(threshold: f32, ratio: f32, knee: f32, x: f32) -> f32 {
        let r = ratio.max(1.0);
        let over = x - threshold;
        if r <= 1.001 {
            x
        } else if 2.0 * over < -knee {
            x
        } else if 2.0 * over.abs() <= knee {
            x + (1.0 / r - 1.0) * (over + knee / 2.0).powi(2) / (2.0 * knee.max(1e-3))
        } else {
            threshold + over / r
        }
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let lev = lin_to_db(x.abs());
        let c = if lev > self.env_db { self.a } else { self.r };
        self.env_db = lev + (self.env_db - lev) * c;
        let want = if self.ratio <= 1.001 { 0.0 } else { Self::curve_db(self.threshold_db, self.ratio, self.knee_db, self.env_db) - self.env_db };
        // want is zero or negative
        let c2 = if want < self.gr_db { self.ga } else { self.gr };
        self.gr_db = want + (self.gr_db - want) * c2;
        if !self.gr_db.is_finite() {
            self.gr_db = 0.0;
        }
        x * db_to_lin(self.gr_db + self.makeup_db)
    }

    /// The gain reduction now, dB (0 or positive).
    pub fn reduction_db(&self) -> f32 {
        (-self.gr_db).max(0.0)
    }
}

// ------------------------------------------------------------------------------------------------ de-esser

/// Split-band de-esser: the band above ~5.5 kHz is turned down when its level passes a threshold, the rest passes alone.
#[derive(Clone, Debug)]
pub struct DeEss {
    hp: Biquad,
    hp2: Biquad,
    lp: Biquad,
    lp2: Biquad,
    env: f32,
    gain_db: f32,
    a: f32,
    r: f32,
    pub amount: f32,
}

impl DeEss {
    pub fn new(sr: f32) -> DeEss {
        let mk = |hp: bool| {
            let mut b = Biquad::identity();
            if hp {
                b.hpf(sr, 5500.0, 0.707);
            } else {
                b.lpf(sr, 5500.0, 0.707);
            }
            b
        };
        // two Butterworth stages each side make a Linkwitz-Riley crossover: low + high is flat, so only the high band is turned down
        DeEss { hp: mk(true), hp2: mk(true), lp: mk(false), lp2: mk(false), env: 0.0, gain_db: 0.0, a: coef(sr, 0.001), r: coef(sr, 0.04), amount: 0.0 }
    }

    pub fn set_rate(&mut self, sr: f32) {
        *self = DeEss { amount: self.amount, ..DeEss::new(sr) };
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        if self.amount <= 0.001 {
            self.gain_db *= 0.99;
            return x;
        }
        let hi = self.hp2.process(self.hp.process(x));
        let lo = self.lp2.process(self.lp.process(x));
        let a = hi.abs();
        self.env = if a > self.env { a + (self.env - a) * self.a } else { a + (self.env - a) * self.r };
        let db = lin_to_db(self.env);
        let thr = -32.0;
        let over = (db - thr).max(0.0);
        let target = -(over * 0.75 * self.amount.clamp(0.0, 1.0)).min(14.0);
        let c = if target < self.gain_db { 0.9 } else { 0.998 };
        self.gain_db = target + (self.gain_db - target) * c;
        fin(lo + hi * db_to_lin(self.gain_db))
    }

    pub fn reduction_db(&self) -> f32 {
        (-self.gain_db).max(0.0)
    }
}

// ------------------------------------------------------------------------------------------------ the tone control

pub const EQ_LOW_HZ: f32 = 100.0;
pub const EQ_MID_HZ: f32 = 2500.0;
pub const EQ_HIGH_HZ: f32 = 8000.0;

#[derive(Clone, Debug)]
pub struct Eq3 {
    lo: Biquad,
    mid: Biquad,
    hi: Biquad,
    gains: [f32; 3],
    pub sr: f32,
}

impl Eq3 {
    pub fn new(sr: f32) -> Eq3 {
        Eq3 { lo: Biquad::identity(), mid: Biquad::identity(), hi: Biquad::identity(), gains: [0.0; 3], sr }
    }

    pub fn set(&mut self, low_db: f32, mid_db: f32, high_db: f32) {
        let g = [low_db.clamp(-18.0, 18.0), mid_db.clamp(-18.0, 18.0), high_db.clamp(-18.0, 18.0)];
        if (g[0] - self.gains[0]).abs() > 1e-4 {
            if g[0].abs() < 0.05 { self.lo = Biquad { z1: self.lo.z1, z2: self.lo.z2, ..Biquad::identity() } } else { self.lo.low_shelf(self.sr, EQ_LOW_HZ, g[0]) }
        }
        if (g[1] - self.gains[1]).abs() > 1e-4 {
            if g[1].abs() < 0.05 { self.mid = Biquad { z1: self.mid.z1, z2: self.mid.z2, ..Biquad::identity() } } else { self.mid.peak(self.sr, EQ_MID_HZ, 0.9, g[1]) }
        }
        if (g[2] - self.gains[2]).abs() > 1e-4 {
            if g[2].abs() < 0.05 { self.hi = Biquad { z1: self.hi.z1, z2: self.hi.z2, ..Biquad::identity() } } else { self.hi.high_shelf(self.sr, EQ_HIGH_HZ, g[2]) }
        }
        self.gains = g;
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let y = self.lo.process(x);
        let y = self.mid.process(y);
        self.hi.process(y)
    }

    /// The combined response in dB at `f` (for the picture).
    pub fn response_db(&self, f: f32) -> f32 {
        self.lo.response_db(self.sr, f) + self.mid.response_db(self.sr, f) + self.hi.response_db(self.sr, f)
    }
}

// ------------------------------------------------------------------------------------------------ the channel strip

/// The settings a strip's processing takes, in real units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StripSet {
    pub hpf_hz: f32,
    pub gate_db: f32,
    pub comp_thr: f32,
    pub comp_ratio: f32,
    pub comp_make: f32,
    pub deess: f32,
    pub low: f32,
    pub mid: f32,
    pub high: f32,
    pub clean: super::clean::CleanSet,
}

impl StripSet {
    pub fn neutral() -> StripSet {
        StripSet { hpf_hz: 20.0, gate_db: -80.0, comp_thr: 0.0, comp_ratio: 1.0, comp_make: 0.0, deess: 0.0, low: 0.0, mid: 0.0, high: 0.0, clean: super::clean::CleanSet::off() }
    }
}

/// high-pass, gate, compressor, de-esser, tone: in that fixed order (docs/PODCAST.md says why).
pub struct Strip {
    sr: f32,
    hpf: Biquad,
    pub gate: Gate,
    pub comp: Comp,
    pub deess: DeEss,
    pub eq: Eq3,
    pub clean: super::clean::Cleaner,
    cur: StripSet,
    hpf_on: bool,
}

impl Strip {
    pub fn new(sr: f32) -> Strip {
        Strip::with_cleaner(sr, super::clean::Cleaner::new(sr))
    }

    /// A strip whose cleanup has no RNNoise state yet (the app's: a worker thread builds it, `Cleaner::install_rnn`).
    pub fn new_lazy(sr: f32) -> Strip {
        Strip::with_cleaner(sr, super::clean::Cleaner::new_lazy(sr))
    }

    fn with_cleaner(sr: f32, clean: super::clean::Cleaner) -> Strip {
        let mut s = Strip { sr, hpf: Biquad::identity(), gate: Gate::new(sr), comp: Comp::new(sr), deess: DeEss::new(sr), eq: Eq3::new(sr), clean, cur: StripSet::neutral(), hpf_on: false };
        s.apply(&StripSet { hpf_hz: 21.0, ..StripSet::neutral() });
        s.apply(&StripSet::neutral());
        s
    }

    pub fn set_rate(&mut self, sr: f32) {
        if (sr - self.sr).abs() < 0.5 {
            return;
        }
        self.sr = sr;
        self.gate.set_rate(sr);
        self.comp.set_rate(sr);
        self.deess.set_rate(sr);
        self.eq = Eq3::new(sr);
        self.clean.set_rate(sr);
        let cur = self.cur;
        self.cur = StripSet::neutral();
        self.hpf = Biquad::identity();
        self.hpf.hpf(sr, 21.0, 0.707);
        self.apply(&cur);
    }

    /// Takes new settings (cheap: coefficients are recomputed only for what moved).
    pub fn apply(&mut self, s: &StripSet) {
        if (s.hpf_hz - self.cur.hpf_hz).abs() > 0.01 {
            self.hpf.hpf(self.sr, s.hpf_hz, 0.707);
        }
        self.hpf_on = s.hpf_hz > 21.0;
        self.gate.on = s.gate_db > -79.0;
        self.gate.threshold_db = s.gate_db;
        self.comp.threshold_db = s.comp_thr;
        self.comp.ratio = s.comp_ratio.max(1.0);
        self.comp.makeup_db = s.comp_make;
        self.deess.amount = s.deess;
        self.eq.set(s.low, s.mid, s.high);
        self.clean.apply(s.clean);
        self.cur = *s;
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let mut y = x;
        if self.hpf_on {
            y = self.hpf.process(y);
        }
        y = self.clean.process(y);
        y = self.gate.process(y);
        y = self.comp.process(y);
        y = self.deess.process(y);
        y = self.eq.process(y);
        fin(y)
    }

    pub fn settings(&self) -> StripSet {
        self.cur
    }
}

// ------------------------------------------------------------------------------------------------ limiter

/// A look-ahead brick-wall limiter on a stereo pair: the gain needed for each incoming frame is the minimum over the
/// look-ahead window, smoothed by a moving average as long as the window (so the gain is already down when the peak
/// arrives), then given a slow release. The output never exceeds the ceiling at the samples, and the peaks between them are looked for with the 4x true-peak interpolator.
#[derive(Clone, Debug)]
pub struct Limiter {
    n: usize,
    need: Vec<f32>,
    avg: Vec<f32>,
    delay: Vec<[f32; 2]>,
    pos: usize,
    tp: [TruePeak; 2],
    sum: f32,
    last: f32,
    rel: f32,
    min_v: f32,
    min_age: usize,
    pub ceiling: f32,
    pub reduction_db: f32,
}

impl Limiter {
    pub fn new(sr: f32) -> Limiter {
        let n = ((sr * 0.0015) as usize).max(8);
        Limiter { n, need: vec![1.0; n], avg: vec![1.0; n], delay: vec![[0.0; 2]; n], pos: 0, tp: [TruePeak::new(), TruePeak::new()], sum: n as f32, last: 1.0, rel: coef(sr, 0.08), min_v: 1.0, min_age: 0, ceiling: 0.891, reduction_db: 0.0 }
    }

    /// Frames the output lags the input.
    pub fn latency(&self) -> usize {
        self.n - 1
    }

    /// The same for a host at `sr`, without building one.
    pub fn latency_at(sr: f32) -> usize {
        ((sr * 0.0015) as usize).max(8) - 1
    }

    pub fn set_ceiling_db(&mut self, db: f32) {
        self.ceiling = db_to_lin(db.clamp(-24.0, 0.0));
    }

    #[inline]
    pub fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        let (l, r) = (fin(l), fin(r));
        let mut peak = l.abs().max(r.abs());
        // the peaks between the samples, from the same 4x interpolator the meter uses (its answer is a few samples late, which the look-ahead covers)
        self.tp[0].max = 0.0;
        self.tp[1].max = 0.0;
        peak = peak.max(self.tp[0].push(l)).max(self.tp[1].push(r));
        let need = if peak > self.ceiling { self.ceiling / peak } else { 1.0 };
        let i = self.pos;
        self.need[i] = need;
        // the minimum over the window, kept as a running value (a rescan only when the minimum has aged out)
        if need <= self.min_v {
            self.min_v = need;
            self.min_age = 0;
        } else {
            self.min_age += 1;
            if self.min_age >= self.n {
                let (mut m, mut at) = (1.0f32, i);
                for (j, v) in self.need.iter().enumerate() {
                    if *v < m {
                        m = *v;
                        at = j;
                    }
                }
                self.min_v = m;
                self.min_age = (i + self.n - at) % self.n;
            }
        }
        let m = self.min_v;
        self.sum += m - self.avg[i];
        self.avg[i] = m;
        let g = (self.sum / self.n as f32).clamp(0.0, 1.0);
        // release: the gain may not rise faster than the release allows; it may always fall
        let g = if g > self.last { g.min(self.last + (1.0 - self.last).max(0.0) * (1.0 - self.rel) + 1e-6) } else { g };
        self.last = g;
        self.delay[i] = [l, r];
        self.pos = (i + 1) % self.n;
        self.reduction_db = -lin_to_db(g).min(0.0);
        // the frame n-1 steps back: every window that holds it has been averaged into `g`, so the gain is at most its own
        let out = self.delay[self.pos];
        (out[0] * g, out[1] * g)
    }
}

// ------------------------------------------------------------------------------------------------ ducker

/// Turns the music down while a voice is speaking: the voice level is followed fast, and the duck gain goes down at
/// the attack rate and comes back at the release.
#[derive(Clone, Debug)]
pub struct Ducker {
    env: f32,
    gain_db: f32,
    a_env: f32,
    r_env: f32,
    a: f32,
    r: f32,
    pub amount_db: f32,
    pub threshold_db: f32,
}

impl Ducker {
    pub fn new(sr: f32, release_s: f32) -> Ducker {
        Ducker { env: 0.0, gain_db: 0.0, a_env: coef(sr, 0.005), r_env: coef(sr, 0.08), a: coef(sr, 0.03), r: coef(sr, release_s), amount_db: 12.0, threshold_db: -40.0 }
    }

    pub fn set_release(&mut self, sr: f32, release_s: f32) {
        self.r = coef(sr, release_s);
    }

    /// One sample: `voice` is the level of the speakers (>= 0). Returns the linear gain for the music.
    #[inline]
    pub fn process(&mut self, voice: f32) -> f32 {
        let a = voice.abs();
        self.env = if a > self.env { a + (self.env - a) * self.a_env } else { a + (self.env - a) * self.r_env };
        let talking = lin_to_db(self.env) > self.threshold_db;
        let target = if talking { -self.amount_db.max(0.0) } else { 0.0 };
        let c = if target < self.gain_db { self.a } else { self.r };
        self.gain_db = target + (self.gain_db - target) * c;
        db_to_lin(self.gain_db)
    }

    pub fn reduction_db(&self) -> f32 {
        (-self.gain_db).max(0.0)
    }
}

// ------------------------------------------------------------------------------------------------ true peak

/// 4x oversampled peak (ITU-R BS.1770-4 annex 2 in spirit: a 49-tap windowed-sinc interpolator).
#[derive(Clone, Debug)]
pub struct TruePeak {
    h: [f32; 49],
    hist: [f32; 13],
    pos: usize,
    pub max: f32,
}

impl Default for TruePeak {
    fn default() -> Self {
        TruePeak::new()
    }
}

impl TruePeak {
    pub fn new() -> TruePeak {
        let mut h = [0.0f32; 49];
        for (m, v) in h.iter_mut().enumerate() {
            let x = (m as f32 - 24.0) / 4.0;
            let sinc = if x.abs() < 1e-6 { 1.0 } else { (PI * x).sin() / (PI * x) };
            let w = 0.5 * (1.0 + (PI * (m as f32 - 24.0) / 24.0).cos());
            *v = sinc * w;
        }
        TruePeak { h, hist: [0.0; 13], pos: 0, max: 0.0 }
    }

    pub fn reset(&mut self) {
        self.max = 0.0;
    }

    /// Feeds one sample, returns the largest of its four interpolated values.
    #[inline]
    pub fn push(&mut self, x: f32) -> f32 {
        self.pos = (self.pos + 12) % 13;
        self.hist[self.pos] = fin(x);
        // far under the running peak nothing between the samples can pass it: skip the interpolation
        let near = self.hist.iter().fold(0.0f32, |a, b| a.max(b.abs()));
        if near < 0.3 * self.max {
            return near;
        }
        let mut best = 0.0f32;
        for p in 0..4 {
            let mut acc = 0.0;
            for k in 0..13 {
                let idx = 4 * k + p;
                if idx < 49 {
                    acc += self.hist[(self.pos + k) % 13] * self.h[idx];
                }
            }
            best = best.max(acc.abs());
        }
        if best > self.max {
            self.max = best;
        }
        best
    }
}

// ------------------------------------------------------------------------------------------------ loudness

/// K-weighting for a sample rate (the two stages of BS.1770-4: a high shelf and the RLB high-pass).
pub fn k_weighting(sr: f32) -> (Biquad, Biquad) {
    let sr64 = sr.max(8000.0) as f64;
    let f0 = 1681.974450955533f64;
    let g = 3.999843853973347f64;
    let q = 0.7071752369554196f64;
    let k = (std::f64::consts::PI * f0 / sr64).tan();
    let vh = 10f64.powf(g / 20.0);
    let vb = vh.powf(0.4996667741545416);
    let a0 = 1.0 + k / q + k * k;
    let mut s1 = Biquad::identity();
    s1.set_raw([((vh + vb * k / q + k * k) / a0) as f32, (2.0 * (k * k - vh) / a0) as f32, ((vh - vb * k / q + k * k) / a0) as f32], (2.0 * (k * k - 1.0) / a0) as f32, ((1.0 - k / q + k * k) / a0) as f32);
    let f1 = 38.13547087613982f64;
    let q1 = 0.5003270373253953f64;
    let k1 = (std::f64::consts::PI * f1 / sr64).tan();
    let a01 = 1.0 + k1 / q1 + k1 * k1;
    let mut s2 = Biquad::identity();
    s2.set_raw([1.0, -2.0, 1.0], (2.0 * (k1 * k1 - 1.0) / a01) as f32, ((1.0 - k1 / q1 + k1 * k1) / a01) as f32);
    (s1, s2)
}

const BINS: usize = 800; // 0.1 LU steps from -70 to +10
const BIN_LU: f32 = 0.1;
const LOUD_OFFSET: f32 = -0.691;

fn bin_of(l: f32) -> usize {
    (((l + 70.0) / BIN_LU).floor().max(0.0) as usize).min(BINS - 1)
}

fn z_of_bin(b: usize) -> f64 {
    let l = -70.0 + (b as f32 + 0.5) * BIN_LU;
    10f64.powf(((l - LOUD_OFFSET) / 10.0) as f64)
}

/// Momentary (400 ms), short-term (3 s) and integrated (gated) loudness of a stereo signal, in LUFS, with no
/// allocation after construction (the integrated value is kept as a 0.1 LU histogram, as EBU TECH 3341 allows).
#[derive(Clone, Debug)]
pub struct Loudness {
    sr: f32,
    kl: (Biquad, Biquad),
    kr: (Biquad, Biquad),
    sub_len: usize,
    acc: f64,
    n: usize,
    /// the last 30 sub-blocks (100 ms each) of K-weighted mean squares, summed over the two channels
    subs: [f64; 30],
    subs_n: usize,
    head: usize,
    hist: Vec<u32>,
    pub momentary: f32,
    pub short_term: f32,
}

impl Loudness {
    pub fn new(sr: f32) -> Loudness {
        let sr = sr.max(8000.0);
        Loudness { sr, kl: k_weighting(sr), kr: k_weighting(sr), sub_len: (sr / 10.0) as usize, acc: 0.0, n: 0, subs: [0.0; 30], subs_n: 0, head: 0, hist: vec![0; BINS], momentary: -120.0, short_term: -120.0 }
    }

    pub fn reset(&mut self) {
        *self = Loudness::new(self.sr);
    }

    fn lufs(z: f64) -> f32 {
        if z <= 1e-12 {
            -120.0
        } else {
            LOUD_OFFSET + 10.0 * (z as f32).log10()
        }
    }

    #[inline]
    pub fn push(&mut self, l: f32, r: f32) {
        let a = self.kl.1.process(self.kl.0.process(fin(l))) as f64;
        let b = self.kr.1.process(self.kr.0.process(fin(r))) as f64;
        self.acc += a * a + b * b;
        self.n += 1;
        if self.n >= self.sub_len {
            let z = self.acc / self.n as f64;
            self.acc = 0.0;
            self.n = 0;
            self.subs[self.head] = z;
            self.head = (self.head + 1) % 30;
            self.subs_n = (self.subs_n + 1).min(30);
            // momentary: the last four sub-blocks; short-term: all thirty
            let last = |k: usize| -> f64 { (0..k).map(|i| self.subs[(self.head + 30 - 1 - i) % 30]).sum::<f64>() / k as f64 };
            if self.subs_n >= 4 {
                let zm = last(4);
                self.momentary = Self::lufs(zm);
                let lm = self.momentary;
                if lm > -70.0 {
                    let b = bin_of(lm);
                    self.hist[b] = self.hist[b].saturating_add(1);
                }
            }
            if self.subs_n >= 30 {
                self.short_term = Self::lufs(last(30));
            } else if self.subs_n >= 4 {
                self.short_term = Self::lufs(last(self.subs_n));
            }
        }
    }

    /// The gated integrated loudness so far (-120 when nothing has passed the absolute gate).
    pub fn integrated(&self) -> f32 {
        let (mut n, mut sum) = (0u64, 0.0f64);
        for (b, c) in self.hist.iter().enumerate() {
            if *c > 0 {
                n += *c as u64;
                sum += z_of_bin(b) * *c as f64;
            }
        }
        if n == 0 {
            return -120.0;
        }
        let rel = Self::lufs(sum / n as f64) - 10.0;
        let (mut n2, mut sum2) = (0u64, 0.0f64);
        for (b, c) in self.hist.iter().enumerate() {
            let lb = -70.0 + (b as f32 + 0.5) * BIN_LU;
            if *c > 0 && lb > rel {
                n2 += *c as u64;
                sum2 += z_of_bin(b) * *c as f64;
            }
        }
        if n2 == 0 {
            -120.0
        } else {
            Self::lufs(sum2 / n2 as f64)
        }
    }
}

/// What a whole file measures: integrated loudness, true peak (dBTP) and loudness range (LU, EBU TECH 3342).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measure {
    pub integrated: f32,
    pub true_peak_db: f32,
    pub range: f32,
    pub sample_peak_db: f32,
}

/// Measures a stereo signal as it streams past: loudness, true peak, sample peak, and the short-term values for the range.
pub struct Measurer {
    ld: Loudness,
    tp: [TruePeak; 2],
    sp: f32,
    st: Vec<f32>,
    n: usize,
    hop: usize,
    warm: usize,
}

impl Measurer {
    pub fn new(sr: f32) -> Measurer {
        Measurer { ld: Loudness::new(sr), tp: [TruePeak::new(), TruePeak::new()], sp: 0.0, st: Vec::new(), n: 0, hop: (sr / 10.0) as usize, warm: (sr * 3.0) as usize }
    }

    #[inline]
    pub fn push(&mut self, l: f32, r: f32) {
        self.ld.push(l, r);
        self.tp[0].push(l);
        self.tp[1].push(r);
        self.sp = self.sp.max(l.abs()).max(r.abs());
        self.n += 1;
        if self.hop > 0 && self.n % self.hop == 0 && self.n >= self.warm {
            self.st.push(self.ld.short_term);
        }
    }

    pub fn finish(&self) -> Measure {
        Measure { integrated: self.ld.integrated(), true_peak_db: lin_to_db(self.tp[0].max.max(self.tp[1].max)), range: loudness_range(&self.st), sample_peak_db: lin_to_db(self.sp) }
    }
}

/// Measures a stereo signal held in memory.
pub fn measure(l: &[f32], r: &[f32], sr: f32) -> Measure {
    let mut m = Measurer::new(sr);
    for i in 0..l.len().min(r.len()) {
        m.push(l[i], r[i]);
    }
    m.finish()
}

fn loudness_range(st: &[f32]) -> f32 {
    let mut v: Vec<f32> = st.iter().copied().filter(|x| *x > -70.0).collect();
    if v.len() < 2 {
        return 0.0;
    }
    let zm: f64 = v.iter().map(|x| 10f64.powf((*x as f64) / 10.0)).sum::<f64>() / v.len() as f64;
    let rel = 10.0 * zm.log10() as f32 - 20.0;
    v.retain(|x| *x > rel);
    if v.len() < 2 {
        return 0.0;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let at = |p: f32| v[((v.len() - 1) as f32 * p).round() as usize];
    (at(0.95) - at(0.10)).max(0.0)
}
