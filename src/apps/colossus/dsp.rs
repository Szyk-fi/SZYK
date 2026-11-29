//! COLOSSUS's DSP parts: band-limited oscillator pieces, the two-pole state-variable filter used for the high-pass and
//! the low-pass stage, the multi-stage envelope, a small noise source and the stereo ensemble. Everything here is
//! allocation-free after construction and deterministic (the only randomness is a seeded xorshift).

use std::f32::consts::{PI, TAU};

/// A cheap tanh (accurate to about 2 % up to |x| = 3, exactly +-1 beyond): the soft saturation of the filters and the VCA.
#[inline]
pub fn tanh_a(x: f32) -> f32 {
    let x = x.clamp(-3.0, 3.0);
    let x2 = x * x;
    x * (27.0 + x2) / (27.0 + 9.0 * x2)
}

#[inline]
pub fn midi_hz(note: f32) -> f32 {
    440.0 * ((note - 69.0) / 12.0).exp2()
}

/// xorshift32: the app's only source of randomness (noise, drift, tuning scatter).
#[derive(Clone, Copy)]
pub struct Rng(pub u32);
impl Rng {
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
    pub fn unit(&mut self) -> f32 {
        (self.next() >> 8) as f32 / 16_777_216.0
    }
    /// -1..1
    #[inline]
    pub fn bi(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }
}

/// A stable pseudo-random -1..1 for a (voice, layer, kind) triple: the fixed part of the analog scatter.
pub fn scatter(voice: usize, layer: usize, kind: u32) -> f32 {
    let mut r = Rng(0x9E37_79B9u32 ^ (voice as u32 + 1).wrapping_mul(0x85EB_CA6B) ^ (layer as u32 + 1).wrapping_mul(0xC2B2_AE35) ^ (kind.wrapping_mul(0x27D4_EB2F)));
    for _ in 0..4 {
        r.next();
    }
    r.bi()
}

/// PolyBLEP correction for a discontinuity at phase 0 (`t` is the phase in 0..1, `dt` the increment).
#[inline]
pub fn blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let t = t / dt;
        t + t - t * t - 1.0
    } else if t > 1.0 - dt {
        let t = (t - 1.0) / dt;
        t * t + t + t + 1.0
    } else {
        0.0
    }
}

/// Band-limited sawtooth, -1..1, rising.
#[inline]
pub fn saw(ph: f32, dt: f32) -> f32 {
    2.0 * ph - 1.0 - blep(ph, dt)
}

/// Band-limited pulse of width `pw` (0..1), DC removed.
#[inline]
pub fn pulse(ph: f32, pw: f32, dt: f32) -> f32 {
    let mut v = if ph < pw { 1.0 } else { -1.0 };
    v += blep(ph, dt);
    let shifted = ph - pw + if ph < pw { 1.0 } else { 0.0 };
    v -= blep(shifted, dt);
    v - (2.0 * pw - 1.0)
}

/// A two-pole (12 dB/oct) state-variable filter in the zero-delay-feedback form. `lp`, `hp` and `bp` come out of the
/// same pass. The integrator state is soft-limited, which is where the filter's non-linearity lives: small signals are
/// linear, a resonant peak rounds off instead of running away.
#[derive(Clone, Copy, Default)]
pub struct Svf {
    s1: f32,
    s2: f32,
}

#[derive(Clone, Copy, Default)]
pub struct SvfCoef {
    pub g: f32,
    pub k: f32,
    a1: f32,
}

impl SvfCoef {
    /// `fc` in Hz, `res` 0..1 (0: gentle, no peak; 1: just short of self-oscillation).
    pub fn new(fc: f32, res: f32, sr: f32) -> SvfCoef {
        let fc = fc.clamp(8.0, sr * 0.45);
        let g = (PI * fc / sr).tan();
        let k = 1.6 - 1.54 * res.clamp(0.0, 1.0).powf(0.85);
        SvfCoef { g, k, a1: 1.0 / (1.0 + g * (g + k)) }
    }
}

impl Svf {
    #[inline]
    pub fn tick(&mut self, x: f32, c: &SvfCoef) -> (f32, f32, f32) {
        let hp = (x - (c.k + c.g) * self.s1 - self.s2) * c.a1;
        let bp = c.g * hp + self.s1;
        let lp = c.g * bp + self.s2;
        self.s1 = tanh_a(bp + c.g * hp);
        self.s2 = tanh_a(lp + c.g * bp);
        (hp, bp, lp)
    }
    pub fn reset(&mut self) {
        *self = Svf::default();
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    Idle,
    Attack,
    Decay,
    Sustain,
    Release,
}

/// What an envelope needs per audio block: its levels and the three one-pole coefficients.
#[derive(Clone, Copy, Debug, Default)]
pub struct EnvP {
    pub il: f32,
    pub al: f32,
    pub sl: f32,
    /// the level the release heads for
    pub rt: f32,
    pub ca: f32,
    pub cd: f32,
    pub cr: f32,
    /// the decay never ends (sustain at the peak)
    pub hold: bool,
}

/// One-pole coefficient for a segment that covers `ln_span` time constants in `secs`.
#[inline]
fn coef(secs: f32, ln_span: f32, sr: f32) -> f32 {
    let tau = (secs.max(0.0005) / ln_span) * sr;
    1.0 - (-1.0 / tau).exp()
}

impl EnvP {
    /// Times in seconds. The attack aims 36 % past its peak, like a capacitor charged toward a rail above the
    /// threshold, so it bends the way the analog ones do; decay and release are exponentials (the release is
    /// "done" in the stated time to about -40 dB). `slow` stretches all three a little (voice-to-voice scatter).
    #[allow(clippy::too_many_arguments)]
    pub fn new(il: f32, al: f32, sl: f32, rt: f32, attack: f32, decay: f32, release: f32, slow: f32, sr: f32) -> EnvP {
        EnvP {
            il,
            al,
            sl,
            rt,
            ca: coef(attack * slow, 1.33, sr),
            cd: if decay.is_finite() { coef(decay * slow, 4.6, sr) } else { 0.0 },
            cr: coef(release * slow, 4.6, sr),
            hold: !decay.is_finite(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Env {
    pub stage: Stage,
    pub x: f32,
    tgt: f32,
}

impl Default for Env {
    fn default() -> Self {
        Env { stage: Stage::Idle, x: 0.0, tgt: 0.0 }
    }
}

impl Env {
    /// Start (or restart) the envelope. A fresh one starts at the initial level; one that is still sounding carries on
    /// from where it is, so a stolen or re-struck voice does not click.
    pub fn gate_on(&mut self, p: &EnvP) {
        if self.stage == Stage::Idle {
            self.x = p.il;
        }
        let dir = if p.al >= self.x { 1.0 } else { -1.0 };
        self.tgt = p.al + dir * 0.36 * (p.al - self.x).abs().max(0.05);
        self.stage = Stage::Attack;
    }
    pub fn gate_off(&mut self) {
        if self.stage != Stage::Idle {
            self.stage = Stage::Release;
        }
    }
    #[inline]
    pub fn tick(&mut self, p: &EnvP) -> f32 {
        match self.stage {
            Stage::Idle => {}
            Stage::Attack => {
                self.x += (self.tgt - self.x) * p.ca;
                let up = p.al >= p.il;
                if (up && self.x >= p.al) || (!up && self.x <= p.al) || (self.x - p.al).abs() < 1e-4 {
                    self.x = p.al;
                    self.stage = if p.hold { Stage::Sustain } else { Stage::Decay };
                }
            }
            Stage::Decay => {
                self.x += (p.sl - self.x) * p.cd;
                if (self.x - p.sl).abs() < 5e-4 {
                    self.stage = Stage::Sustain;
                }
            }
            Stage::Sustain => {
                // follows the sustain control as it moves, slowly enough not to zipper
                let target = if p.hold { p.al } else { p.sl };
                self.x += (target - self.x) * 0.004;
            }
            Stage::Release => {
                self.x += (p.rt - self.x) * p.cr;
                if (self.x - p.rt).abs() < 2e-4 {
                    self.x = p.rt;
                    self.stage = Stage::Idle;
                }
            }
        }
        self.x
    }
    pub fn idle(&self) -> bool {
        self.stage == Stage::Idle
    }
}

/// The stereo ensemble: a mono sum of the keyboard goes into one delay line read by three taps whose delay times are
/// swept by a slow triangle-ish LFO at 0, 120 and 240 degrees, plus a faster shallow sweep; the taps are panned left,
/// centre and right and rolled off like a bucket-brigade line. The dry stereo signal passes untouched.
pub struct Ensemble {
    buf: Vec<f32>,
    w: usize,
    slow: f32,
    fast: f32,
    lp: [f32; 3],
}

const ENS_LEN: usize = 8192;

impl Ensemble {
    pub fn new() -> Ensemble {
        Ensemble { buf: vec![0.0; ENS_LEN], w: 0, slow: 0.0, fast: 0.3, lp: [0.0; 3] }
    }
    pub fn reset(&mut self) {
        self.buf.iter_mut().for_each(|v| *v = 0.0);
        self.lp = [0.0; 3];
    }
    #[inline]
    fn read(&self, delay: f32) -> f32 {
        let pos = self.w as f32 - delay;
        let pos = if pos < 0.0 { pos + ENS_LEN as f32 } else { pos };
        let i = pos.floor();
        let fr = pos - i;
        let i0 = (i as usize) & (ENS_LEN - 1);
        let i1 = (i0 + 1) & (ENS_LEN - 1);
        self.buf[i0] * (1.0 - fr) + self.buf[i1] * fr
    }
    /// `mix` 0..1 (0 is bypass), `rate` Hz of the slow sweep, `depth` 0..1.
    #[inline]
    pub fn process(&mut self, l: f32, r: f32, mix: f32, rate: f32, depth: f32, sr: f32) -> (f32, f32) {
        self.buf[self.w] = (l + r) * 0.5;
        self.slow = (self.slow + rate / sr).fract();
        self.fast = (self.fast + 5.7 / sr).fract();
        let tri = |p: f32| {
            let q = p.fract();
            if q < 0.5 { 4.0 * q - 1.0 } else { 3.0 - 4.0 * q }
        };
        let centre = 0.0065 * sr;
        let swing = (0.0007 + 0.0028 * depth) * sr;
        let jitter = 0.0003 * depth * sr;
        let mut taps = [0.0f32; 3];
        for (k, t) in taps.iter_mut().enumerate() {
            let ph = self.slow + k as f32 / 3.0;
            let d = centre + swing * ((TAU * ph).sin() * 0.5 + tri(ph) * 0.5) + jitter * (TAU * (self.fast + k as f32 * 0.31)).sin();
            *t = self.read(d.clamp(2.0, ENS_LEN as f32 - 4.0));
        }
        // the line's low-pass: about 6 kHz
        let a = 1.0 - (-TAU * 6000.0 / sr).exp();
        for k in 0..3 {
            self.lp[k] += (taps[k] - self.lp[k]) * a;
            taps[k] = tanh_a(self.lp[k] * 1.2) / 1.2;
        }
        self.w = (self.w + 1) & (ENS_LEN - 1);
        let wet_l = taps[0] * 0.9 + taps[1] * 0.5 + taps[2] * 0.15;
        let wet_r = taps[2] * 0.9 + taps[1] * 0.5 + taps[0] * 0.15;
        let m = mix.clamp(0.0, 1.0);
        (l * (1.0 - 0.25 * m) + wet_l * m * 0.8, r * (1.0 - 0.25 * m) + wet_r * m * 0.8)
    }
}

impl Default for Ensemble {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SR: f32 = 48_000.0;

    /// Steady-state gain in dB of a sine at `f` through `run`.
    fn gain_db(f: f32, mut run: impl FnMut(f32) -> f32) -> f32 {
        let n = 24_000usize;
        let (mut s, mut c) = (0.0f64, 0.0f64);
        let (mut e_in, mut e_out) = (0.0f64, 0.0f64);
        for i in 0..n {
            let x = 0.05 * (TAU * f * i as f32 / SR).sin();
            let y = run(x);
            if i > n / 2 {
                e_in += (x * x) as f64;
                e_out += (y * y) as f64;
                s += 0.0;
                c += 0.0;
            }
        }
        let _ = (s, c);
        (10.0 * (e_out / e_in.max(1e-30)).log10()) as f32
    }

    fn lp_db(fc: f32, res: f32, f: f32) -> f32 {
        let c = SvfCoef::new(fc, res, SR);
        let mut s = Svf::default();
        gain_db(f, |x| s.tick(x, &c).2)
    }
    fn hp_db(fc: f32, res: f32, f: f32) -> f32 {
        let c = SvfCoef::new(fc, res, SR);
        let mut s = Svf::default();
        gain_db(f, |x| s.tick(x, &c).0)
    }

    #[test]
    fn the_low_pass_falls_twelve_db_per_octave() {
        let a = lp_db(1000.0, 0.0, 4000.0);
        let b = lp_db(1000.0, 0.0, 8000.0);
        let slope = a - b;
        assert!((slope - 12.0).abs() < 1.5, "slope {slope} dB/oct (4k {a}, 8k {b})");
        assert!(lp_db(1000.0, 0.0, 100.0).abs() < 0.5, "passband flat");
    }

    #[test]
    fn the_high_pass_rises_twelve_db_per_octave_and_mirrors_the_low_pass() {
        let a = hp_db(2000.0, 0.0, 250.0);
        let b = hp_db(2000.0, 0.0, 500.0);
        assert!((b - a - 12.0).abs() < 1.5, "slope {} dB/oct", b - a);
        assert!(hp_db(2000.0, 0.0, 15000.0).abs() < 0.7, "passband flat");
    }

    #[test]
    fn resonance_raises_a_peak_at_the_cutoff_without_blowing_up() {
        let flat = lp_db(1000.0, 0.0, 1000.0);
        let peak = lp_db(1000.0, 0.9, 1000.0);
        assert!(peak - flat > 10.0, "resonant peak {peak} vs {flat}");
        // full resonance on an impulse stays bounded
        let c = SvfCoef::new(1500.0, 1.0, SR);
        let mut s = Svf::default();
        let mut m = 0.0f32;
        for i in 0..96_000 {
            let (_, _, lp) = s.tick(if i == 0 { 1.0 } else { 0.0 }, &c);
            assert!(lp.is_finite());
            m = m.max(lp.abs());
        }
        assert!(m < 20.0, "bounded: {m}");
    }

    #[test]
    fn the_cutoff_follows_the_coefficient_not_the_resonance() {
        // the -3 dB point of the flat (res 0) low-pass sits near fc scaled by the damping, and moves with fc
        let f1 = (2..40).map(|i| i as f32 * 100.0).find(|f| lp_db(1000.0, 0.0, *f) < -3.0).unwrap();
        let f2 = (2..80).map(|i| i as f32 * 100.0).find(|f| lp_db(2000.0, 0.0, *f) < -3.0).unwrap();
        assert!((f2 / f1 - 2.0).abs() < 0.2, "{f1} -> {f2}");
    }

    #[test]
    fn the_envelope_runs_initial_attack_decay_sustain_release() {
        let p = EnvP::new(0.2, 1.0, 0.5, 0.0, 0.02, 0.1, 0.05, 1.0, SR);
        let mut e = Env::default();
        e.gate_on(&p);
        let first = e.tick(&p);
        assert!(first > 0.2 && first < 0.5, "starts from the initial level, got {first}");
        let mut peak = 0.0f32;
        for _ in 0..(SR * 0.05) as usize {
            peak = peak.max(e.tick(&p));
        }
        assert!((peak - 1.0).abs() < 1e-3, "reaches the attack level {peak}");
        for _ in 0..(SR * 1.0) as usize {
            e.tick(&p);
        }
        assert_eq!(e.stage, Stage::Sustain);
        assert!((e.x - 0.5).abs() < 0.01, "settles at the sustain level {}", e.x);
        e.gate_off();
        for _ in 0..(SR * 0.5) as usize {
            e.tick(&p);
        }
        assert!(e.idle() && e.x == 0.0, "released to the rest level");
    }

    #[test]
    fn the_attack_is_a_curve_that_bends_and_takes_about_its_time() {
        let p = EnvP::new(0.0, 1.0, 1.0, 0.0, 0.2, 1.0, 0.1, 1.0, SR);
        let mut e = Env::default();
        e.gate_on(&p);
        let mut t_half = 0usize;
        let mut t_full = 0usize;
        for i in 0..(SR * 1.0) as usize {
            let v = e.tick(&p);
            if t_half == 0 && v >= 0.5 {
                t_half = i;
            }
            if v >= 0.999 {
                t_full = i;
                break;
            }
        }
        let full = t_full as f32 / SR;
        assert!((full - 0.2).abs() < 0.03, "peak after {full} s");
        // an exponential approach is faster at first than a ramp: half way well before half the time
        assert!((t_half as f32 / t_full as f32) < 0.4, "bends: half at {} of the way", t_half as f32 / t_full as f32);
    }

    #[test]
    fn a_retriggered_envelope_carries_on_from_where_it_was() {
        let p = EnvP::new(0.0, 1.0, 0.8, 0.0, 0.01, 0.5, 0.5, 1.0, SR);
        let mut e = Env::default();
        e.gate_on(&p);
        for _ in 0..(SR * 0.3) as usize {
            e.tick(&p);
        }
        e.gate_off();
        for _ in 0..(SR * 0.05) as usize {
            e.tick(&p);
        }
        let before = e.x;
        e.gate_on(&p);
        let after = e.tick(&p);
        assert!(before > 0.3 && (after - before).abs() < 0.1, "{before} -> {after}");
    }

    #[test]
    fn the_polyblep_saw_has_little_alias_energy() {
        let f = 3150.0;
        let dt = f / SR;
        let mut ph = 0.0f32;
        let n = 16384;
        let x: Vec<f32> = (0..n)
            .map(|_| {
                ph = (ph + dt).fract();
                saw(ph, dt)
            })
            .collect();
        // goertzel at an alias frequency that a naive saw would show (the folded 8th harmonic) versus the fundamental
        let mag = |fr: f32| {
            let w = TAU * fr / SR;
            let (mut re, mut im) = (0.0f64, 0.0f64);
            for (i, v) in x.iter().enumerate() {
                let win = 0.5 - 0.5 * (TAU * i as f32 / n as f32).cos();
                re += (v * win * (w * i as f32).cos()) as f64;
                im -= (v * win * (w * i as f32).sin()) as f64;
            }
            (re * re + im * im).sqrt()
        };
        let fund = mag(f);
        let alias = mag(SR - 8.0 * f).max(mag(SR - 9.0 * f));
        // an ideal saw has its 8th harmonic 18 dB below the fundamental, and a naive one folds all of it back
        assert!(20.0 * (alias / fund).log10() < -24.0, "alias at {:.1} dB", 20.0 * (alias / fund).log10());
    }

    #[test]
    fn the_pulse_has_no_dc_at_any_width() {
        for pw in [0.5f32, 0.7, 0.9] {
            let dt = 220.0 / SR;
            let mut ph = 0.0f32;
            let mut sum = 0.0f64;
            let n = 48_000;
            for _ in 0..n {
                ph = (ph + dt).fract();
                sum += pulse(ph, pw, dt) as f64;
            }
            assert!((sum / n as f64).abs() < 0.02, "pw {pw}: dc {}", sum / n as f64);
        }
    }

    #[test]
    fn the_ensemble_is_transparent_when_off_and_widens_a_mono_signal_when_on() {
        let mut e = Ensemble::new();
        let mut x = Rng(5);
        let mut diff_off = 0.0f32;
        for _ in 0..4000 {
            let s = x.bi() * 0.3;
            let (l, r) = e.process(s, s, 0.0, 0.6, 0.5, SR);
            diff_off = diff_off.max((l - s).abs()).max((r - s).abs());
        }
        assert!(diff_off < 1e-6, "bypass is exact: {diff_off}");
        let mut e = Ensemble::new();
        let mut side = 0.0f64;
        let mut mid = 0.0f64;
        for i in 0..48_000 {
            let s = 0.3 * (TAU * 330.0 * i as f32 / SR).sin() + 0.2 * x.bi();
            let (l, r) = e.process(s, s, 1.0, 0.6, 0.8, SR);
            if i > 8000 {
                side += ((l - r) * (l - r)) as f64;
                mid += (((l + r) * 0.5) * ((l + r) * 0.5)) as f64;
            }
        }
        assert!(side / mid > 0.01, "the ensemble opens the stereo image: side/mid {}", side / mid);
    }

    #[test]
    fn scatter_is_stable_and_spread() {
        assert_eq!(scatter(3, 1, 7), scatter(3, 1, 7));
        let v: Vec<f32> = (0..8).map(|i| scatter(i, 0, 1)).collect();
        assert!(v.iter().all(|x| x.abs() <= 1.0));
        let mut s = v.clone();
        s.sort_by(|a, b| a.partial_cmp(b).unwrap());
        s.dedup();
        assert_eq!(s.len(), 8, "every voice differs");
    }
}
