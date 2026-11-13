//! The built-in "physical model" amplifiers: conventional DSP, no captured data. Each is a chain of the parts a
//! tube amp is made of, with generic names (the app never shows a manufacturer's name):
//!
//! `input filter -> gain stages (triode waveshapers with coupling high-pass and interstage low-pass) -> tone stack
//! -> more gain stages -> push-pull power amp with supply sag -> presence`
//!
//! * Gain stages run at 1x, 2x or 4x oversampling (the oversampler wraps the nonlinear part only), so a clipped high
//!   note does not fold back as inharmonic fizz.
//! * The tone stack is three biquads voiced per amp (shelf, mid peak, shelf) around fixed voicing filters, the
//!   standard way to model the response of a passive Fender / Marshall / modern / bass stack. It is a filter model of
//!   the stack's response, not a component-level circuit solve.
//! * Sag: the power stage's headroom falls as the supply is loaded (a slow envelope of the output), so a chord
//!   compresses and blooms like a rectifier-fed amp. The Sag knob sets how much.
//!
//! The same knob positions give the same sound at any sample rate: every time constant is in seconds or Hz.

use super::dsp::{corner, lerp, pole, triode, Biquad, Coef, OnePole, Oversampler};
use super::nam::fast_tanh;

pub const AMP_NAMES: [&str; 4] = ["Clean Twin", "British Crunch", "Modern High-Gain", "Bass Drive"];

/// One gain stage of a voicing: gain at knob 0 and 1, grid bias, coupling high-pass, interstage low-pass.
#[derive(Clone, Copy)]
struct Stage {
    g0: f32,
    g1: f32,
    bias: f32,
    hp: f32,
    lp: f32,
}

#[derive(Clone, Copy)]
struct Voice {
    /// High-pass at the input (tightness) and its Q.
    in_hp: f32,
    /// Stages before the tone stack and after it.
    pre: [Option<Stage>; 3],
    post: [Option<Stage>; 2],
    /// Power amp drive at master 0 and 1, and its output scaling.
    drive: (f32, f32),
    /// Gain after the stack (a passive stack loses 10 to 20 dB; the next stage buys it back).
    stack_makeup: f32,
    out: f32,
    /// How much the bright cap helps at low gain (dB).
    bright_db: f32,
    fizz_lp: f32,
}

const fn st(g0: f32, g1: f32, bias: f32, hp: f32, lp: f32) -> Option<Stage> {
    Some(Stage { g0, g1, bias, hp, lp })
}

fn voice(kind: usize) -> Voice {
    match kind {
        // Clean: lots of headroom, bright, scooped mids, a power stage that only breaks up near full master.
        0 => Voice { in_hp: 60.0, pre: [st(0.9, 3.4, 0.12, 40.0, 14000.0), st(1.3, 1.3, 0.10, 35.0, 12000.0), None], post: [st(1.0, 1.0, 0.05, 30.0, 12000.0), None], drive: (0.3, 2.2), stack_makeup: 3.6, out: 0.62, bright_db: 6.0, fizz_lp: 16000.0 },
        // Crunch: two driven stages into a mid-forward stack, a power amp that adds its own breakup.
        1 => Voice { in_hp: 80.0, pre: [st(1.2, 14.0, 0.18, 60.0, 9500.0), st(1.5, 6.0, 0.15, 70.0, 8500.0), None], post: [st(1.4, 2.5, 0.10, 50.0, 9000.0), None], drive: (0.5, 4.2), stack_makeup: 2.2, out: 0.5, bright_db: 3.0, fizz_lp: 9500.0 },
        // Modern high gain: tight low end, three cascaded stages, a fizz filter.
        2 => Voice { in_hp: 150.0, pre: [st(1.0, 28.0, 0.22, 90.0, 7500.0), st(1.5, 6.0, 0.20, 110.0, 6500.0), st(1.2, 4.0, 0.18, 130.0, 6000.0)], post: [st(1.2, 2.5, 0.12, 80.0, 7000.0), None], drive: (0.4, 2.8), stack_makeup: 2.2, out: 0.46, bright_db: 0.0, fizz_lp: 7500.0 },
        // Bass drive: low end preserved, one driven stage blended with a clean path.
        _ => Voice { in_hp: 35.0, pre: [st(0.7, 9.0, 0.14, 25.0, 6500.0), st(1.0, 1.8, 0.08, 22.0, 9000.0), None], post: [st(1.0, 1.4, 0.05, 20.0, 10000.0), None], drive: (0.3, 2.4), stack_makeup: 3.4, out: 0.6, bright_db: 0.0, fizz_lp: 9000.0 },
    }
}

#[derive(Clone, Copy, Default)]
pub struct Knobs {
    pub gain: f32,
    pub bass: f32,
    pub mid: f32,
    pub treble: f32,
    pub presence: f32,
    pub master: f32,
    pub sag: f32,
}

/// The tone stack's three adjustable filters plus its fixed voicing filter, per amp. All gains in dB.
pub fn tone_coefs(kind: usize, k: &Knobs, sr: f32) -> [Coef; 4] {
    let b = (k.bass - 0.5) * 2.0;
    let t = (k.treble - 0.5) * 2.0;
    match kind {
        0 => [
            Coef::lowshelf(95.0, 12.0 * b - 1.0, sr),
            Coef::peaking(520.0, -15.0 + 15.0 * k.mid, 0.55, sr),
            Coef::highshelf(2900.0, 14.0 * t, sr),
            Coef::peaking(1500.0, -1.5, 0.7, sr),
        ],
        1 => [
            Coef::lowshelf(115.0, 11.0 * b, sr),
            Coef::peaking(680.0, -10.0 + 14.0 * k.mid, 0.8, sr),
            Coef::highshelf(2600.0, 13.0 * t, sr),
            Coef::peaking(1700.0, 2.5, 1.0, sr),
        ],
        2 => [
            Coef::lowshelf(88.0, 10.0 * b, sr),
            Coef::peaking(760.0, -9.0 + 17.0 * k.mid, 1.1, sr),
            Coef::highshelf(3200.0, 12.0 * t, sr),
            Coef::peaking(400.0, -3.0, 0.8, sr),
        ],
        _ => [
            Coef::lowshelf(70.0, 12.0 * b, sr),
            Coef::peaking(300.0 + 900.0 * k.mid, 6.0 * (k.mid - 0.5), 0.9, sr),
            Coef::highshelf(3500.0, 10.0 * t, sr),
            Coef::peaking(180.0, 1.5, 0.8, sr),
        ],
    }
}

pub fn presence_coef(kind: usize, presence: f32, sr: f32) -> Coef {
    let (f, range) = match kind {
        0 => (5000.0, 8.0),
        1 => (3800.0, 9.0),
        2 => (3400.0, 8.0),
        _ => (4500.0, 6.0),
    };
    Coef::highshelf(f, range * presence, sr)
}

/// The oversampled-domain state of the gain stages and the power amp (split from `TubeAmp` so the closures that run
/// inside the oversampler borrow it while the oversampler itself is borrowed separately).
struct Core {
    hp: [OnePole; 5],
    lp: [OnePole; 5],
    hp_a: [f32; 5],
    lp_a: [f32; 5],
    gains: [f32; 5],
    drive: f32,
    sag_env: f32,
    sag_a: (f32, f32),
    sag_amt: f32,
}

impl Core {
    fn new() -> Self {
        Core { hp: Default::default(), lp: Default::default(), hp_a: [0.0; 5], lp_a: [1.0; 5], gains: [1.0; 5], drive: 1.0, sag_env: 0.0, sag_a: (0.0, 0.0), sag_amt: 0.0 }
    }

    #[inline]
    fn stage(&mut self, i: usize, x: f32, s: Stage) -> f32 {
        let y = triode(x * self.gains[i], s.bias);
        let y = self.hp[i].hp(y, self.hp_a[i]);
        self.lp[i].lp(y, self.lp_a[i])
    }

    #[inline]
    fn power(&mut self, x: f32) -> f32 {
        let headroom = 1.0 - 0.7 * self.sag_amt * self.sag_env.min(1.0);
        let v = x * self.drive;
        let y = headroom * fast_tanh(v / headroom);
        let a = y.abs();
        let c = if a > self.sag_env { self.sag_a.0 } else { self.sag_a.1 };
        self.sag_env += (a - self.sag_env) * c;
        y
    }
}

pub struct TubeAmp {
    pub kind: usize,
    os_a: Oversampler,
    os_b: Oversampler,
    v: Voice,
    in_hp: [Biquad; 2],
    bright: Biquad,
    tone: [Biquad; 4],
    pres: Biquad,
    fizz: [Biquad; 2],
    clean_lp: OnePole,
    core: Core,
    blend: f32,
    sr: f32,
    out_gain: f32,
    makeup: f32,
}

impl TubeAmp {
    pub fn new(kind: usize) -> Self {
        TubeAmp {
            kind,
            os_a: Oversampler::new(),
            os_b: Oversampler::new(),
            v: voice(kind),
            in_hp: [Biquad::default(); 2],
            bright: Biquad::default(),
            tone: [Biquad::default(); 4],
            pres: Biquad::default(),
            fizz: [Biquad::default(); 2],
            clean_lp: OnePole::default(),
            core: Core::new(),
            blend: 0.0,
            sr: 48_000.0,
            out_gain: 1.0,
            makeup: 1.0,
        }
    }

    pub fn clear(&mut self) {
        self.core.hp = Default::default();
        self.core.lp = Default::default();
        self.core.sag_env = 0.0;
        self.clean_lp = OnePole::default();
        for b in self.in_hp.iter_mut().chain(self.tone.iter_mut()).chain(self.fizz.iter_mut()) {
            b.clear();
        }
        self.bright.clear();
        self.pres.clear();
    }

    #[cfg(test)]
    /// Latency the oversampler adds, in samples at the base rate.
    pub fn latency(&self) -> f32 {
        2.0 * self.os_a.latency()
    }

    /// Recompute coefficients from the knobs (call once per sub-block, not per sample). `internal_tone` false
    /// bypasses the amp's own stack (the EQ is then placed before or after the amp by the caller).
    pub fn set(&mut self, k: Knobs, sr: f32, factor: usize, internal_tone: bool) {
        self.sr = sr;
        self.os_a.factor = factor;
        self.os_b.factor = factor;
        let v = self.v;
        let fs = sr * factor as f32;
        for b in self.in_hp.iter_mut() {
            b.c = Coef::highpass(v.in_hp, 0.7071, sr);
        }
        self.bright.c = Coef::highshelf(2500.0, v.bright_db * (1.0 - k.gain).powi(2), sr);
        let tc = tone_coefs(self.kind, &k, sr);
        for (b, c) in self.tone.iter_mut().zip(tc) {
            b.c = if internal_tone { c } else { Coef::IDENTITY };
        }
        self.pres.c = if internal_tone { presence_coef(self.kind, k.presence, sr) } else { Coef::IDENTITY };
        for b in self.fizz.iter_mut() {
            b.c = Coef::lowpass(v.fizz_lp, 0.7071, sr);
        }
        let gcurve = k.gain.powf(1.6);
        for (i, s) in v.pre.iter().chain(v.post.iter()).enumerate() {
            match s {
                Some(s) => {
                    let t = if i == 0 || (i == 1 && self.kind != 0) { gcurve } else { 0.5 * gcurve };
                    self.core.gains[i] = lerp(s.g0, s.g1, t);
                    self.core.hp_a[i] = corner(s.hp, fs);
                    self.core.lp_a[i] = corner(s.lp, fs);
                }
                None => self.core.gains[i] = 1.0,
            }
        }
        self.core.drive = lerp(v.drive.0, v.drive.1, k.master.powf(1.5));
        self.out_gain = v.out * (0.35 + 0.65 * k.master.powf(0.7));
        self.core.sag_a = (pole(0.04, fs), pole(0.35, fs));
        self.core.sag_amt = k.sag;
        self.blend = if self.kind == 3 { 0.55 * k.gain } else { 0.0 };
        self.makeup = if internal_tone { v.stack_makeup } else { 1.0 };
    }

    /// One sample through the whole amp.
    #[inline]
    pub fn run(&mut self, x: f32) -> f32 {
        let v = self.v;
        let mut s = x;
        for b in self.in_hp.iter_mut() {
            s = b.run(s);
        }
        s = self.bright.run(s);
        let clean = if self.kind == 3 { self.clean_lp.lp(s, corner(700.0, self.sr)) } else { 0.0 };
        let core = &mut self.core;
        let pre = v.pre;
        s = self.os_a.run(s, &mut |u| {
            let mut y = u;
            for (i, st) in pre.iter().enumerate() {
                if let Some(st) = st {
                    y = core.stage(i, y, *st);
                }
            }
            y
        });
        for b in self.tone.iter_mut() {
            s = b.run(s);
        }
        s *= self.makeup;
        if self.kind == 3 {
            s = s * (1.0 - self.blend * 0.5) + clean * (1.0 + 0.5 * self.blend);
        }
        let post = v.post;
        s = self.os_b.run(s, &mut |u| {
            let mut y = u;
            for (i, st) in post.iter().enumerate() {
                if let Some(st) = st {
                    y = core.stage(3 + i, y, *st);
                }
            }
            core.power(y)
        });
        for b in self.fizz.iter_mut() {
            s = b.run(s);
        }
        s = self.pres.run(s);
        s * self.out_gain
    }
}

#[cfg(test)]
/// Level in dB, for tests and the UI.
pub fn db(x: f32) -> f32 {
    20.0 * x.max(1e-9).log10()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn knobs(gain: f32) -> Knobs {
        Knobs { gain, bass: 0.5, mid: 0.5, treble: 0.5, presence: 0.5, master: 0.5, sag: 0.3 }
    }

    fn render(kind: usize, k: Knobs, factor: usize, amp: f32, hz: f32, n: usize) -> Vec<f32> {
        let mut a = TubeAmp::new(kind);
        a.set(k, SR, factor, true);
        (0..n).map(|i| a.run(amp * (std::f32::consts::TAU * hz * i as f32 / SR).sin())).collect()
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    /// Goertzel magnitude at `f`.
    fn tone(x: &[f32], f: f32) -> f32 {
        let w = std::f32::consts::TAU * f / SR;
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (i, v) in x.iter().enumerate() {
            re += (*v * (w * i as f32).cos()) as f64;
            im += (*v * (w * i as f32).sin()) as f64;
        }
        (2.0 * (re * re + im * im).sqrt() / x.len() as f64) as f32
    }

    fn thd(x: &[f32], f0: f32) -> f32 {
        let fund = tone(x, f0);
        let h: f32 = (2..8).map(|k| tone(x, f0 * k as f32).powi(2)).sum::<f32>().sqrt();
        h / fund.max(1e-9)
    }

    #[test]
    fn every_amp_makes_sound_stays_finite_and_adds_distortion_as_gain_rises() {
        for kind in 0..4 {
            let tail = |g: f32| render(kind, knobs(g), 2, 0.25, 220.0, 24_000)[12_000..].to_vec();
            let (lo, hi) = (tail(0.1), tail(0.9));
            assert!(rms(&lo) > 0.01 && rms(&hi) > 0.01, "{}: silent", AMP_NAMES[kind]);
            assert!(lo.iter().chain(&hi).all(|v| v.is_finite() && v.abs() < 4.0), "{}: runaway", AMP_NAMES[kind]);
            let (t_lo, t_hi) = (thd(&lo, 220.0), thd(&hi, 220.0));
            assert!(t_hi > t_lo * 1.5 && t_hi > 0.1, "{}: THD {t_lo:.3} -> {t_hi:.3} when gain rises", AMP_NAMES[kind]);
        }
    }

    #[test]
    fn the_amps_are_ordered_from_clean_to_high_gain_at_their_default_settings() {
        let thd_at = |kind: usize, g: f32| thd(&render(kind, knobs(g), 2, 0.25, 220.0, 24_000)[12_000..], 220.0);
        let clean = thd_at(0, 0.3);
        let crunch = thd_at(1, 0.5);
        assert!(clean < 0.35, "clean twin at THD {clean}");
        assert!(crunch > clean * 1.3, "clean {clean} crunch {crunch}");
        // with the gain wide open the high-gain amp is the most distorted of the clean-to-high-gain trio
        assert!(thd_at(2, 0.9) > thd_at(0, 0.9) * 1.2, "high-gain {} clean {}", thd_at(2, 0.9), thd_at(0, 0.9));
    }

    #[test]
    fn the_knobs_really_act_on_the_sound() {
        // bass and treble move the low and high tone; presence the top; sag compresses a loud burst
        for kind in 0..4 {
            let level = |k: Knobs, f: f32| tone(&render(kind, k, 1, 0.0005, f, 12_000)[6_000..], f);
            let flat = knobs(0.3);
            let bass_up = level(Knobs { bass: 1.0, ..flat }, 100.0) / level(Knobs { bass: 0.0, ..flat }, 100.0);
            let treb_up = level(Knobs { treble: 1.0, ..flat }, 4000.0) / level(Knobs { treble: 0.0, ..flat }, 4000.0);
            let pres_up = level(Knobs { presence: 1.0, ..flat }, 4500.0) / level(Knobs { presence: 0.0, ..flat }, 4500.0);
            let mid_up = level(Knobs { mid: 1.0, ..flat }, 650.0) / level(Knobs { mid: 0.0, ..flat }, 650.0);
            assert!(bass_up > 1.5, "{}: bass moves 100 Hz by only {bass_up:.2}x", AMP_NAMES[kind]);
            assert!(treb_up > 1.8, "{}: treble moves 4 kHz by only {treb_up:.2}x", AMP_NAMES[kind]);
            assert!(pres_up > 1.4, "{}: presence moves 4.5 kHz by only {pres_up:.2}x", AMP_NAMES[kind]);
            assert!(mid_up > 1.15, "{}: mid moves 650 Hz by only {mid_up:.2}x", AMP_NAMES[kind]);
        }
        // sag: the end of a loud burst is quieter than its start with sag up, flat with sag down
        let burst = |sag: f32| {
            let y = render(2, Knobs { sag, master: 0.9, ..knobs(0.6) }, 1, 0.5, 220.0, 48_000);
            (rms(&y[3_000..6_000]), rms(&y[44_000..47_000]))
        };
        let (a0, b0) = burst(0.0);
        let (a1, b1) = burst(1.0);
        assert!(b1 / a1 < b0 / a0 * 0.97, "sag does not compress: {} vs {}", b1 / a1, b0 / a0);
    }

    #[test]
    fn oversampling_reduces_inharmonic_distortion_on_a_clipped_high_note() {
        // a 3.1 kHz note through a high-gain amp: partials fold back at 1x; count energy away from harmonics
        let inharm = |factor: usize| {
            let y = render(2, knobs(0.9), factor, 0.3, 3100.0, 24_000);
            let y = &y[12_000..];
            let total = rms(y);
            let harm: f32 = (1..8).map(|k| tone(y, 3100.0 * k as f32).powi(2) * 0.5).sum::<f32>().sqrt();
            ((total * total - harm * harm).max(0.0)).sqrt() / total
        };
        let (a1, a4) = (inharm(1), inharm(4));
        assert!(a4 < a1 * 0.8, "1x {a1:.3} vs 4x {a4:.3}");
    }

    #[test]
    fn output_levels_are_matched_across_the_amps_so_switching_does_not_jump() {
        let lv = |kind: usize, g: f32| db(rms(&render(kind, knobs(g), 1, 0.2, 196.0, 24_000)[12_000..]));
        let levels: Vec<f32> = (0..4).map(|k| lv(k, 0.5)).collect();
        let (lo, hi) = (levels.iter().cloned().fold(f32::MAX, f32::min), levels.iter().cloned().fold(f32::MIN, f32::max));
        assert!(hi - lo < 9.0, "levels {levels:?}");
        assert!(lo > -34.0 && hi < -4.0, "levels {levels:?}");
    }

    #[test]
    fn the_amp_allocates_nothing() {
        use crate::apps::studio::tests::alloc_guard;
        for kind in 0..4 {
            let mut a = TubeAmp::new(kind);
            a.set(knobs(0.6), SR, 4, true);
            let n = alloc_guard::count(|| {
                let mut s = 0.0;
                for i in 0..3000 {
                    s += a.run((i as f32 * 0.03).sin() * 0.3);
                }
                s
            })
            .1;
            assert_eq!(n, 0, "{} allocated", AMP_NAMES[kind]);
        }
    }

    /// `cargo test --release print_voicing -- --ignored --nocapture`: the numbers the voicing was tuned against.
    #[test]
    #[ignore]
    fn print_voicing() {
        for kind in 0..4 {
            let thd_at = |g: f32| thd(&render(kind, knobs(g), 2, 0.25, 220.0, 24_000)[12_000..], 220.0);
            let lv = |g: f32| db(rms(&render(kind, knobs(g), 1, 0.2, 196.0, 24_000)[12_000..]));
            let level = |k: Knobs, f: f32| tone(&render(kind, k, 1, 0.0005, f, 12_000)[6_000..], f);
            let flat = knobs(0.3);
            println!(
                "{:<18} THD {:.3} {:.3} {:.3}  level {:.1} {:.1} dB  bass {:.2}x treble {:.2}x pres {:.2}x mid {:.2}x",
                AMP_NAMES[kind],
                thd_at(0.1),
                thd_at(0.5),
                thd_at(0.9),
                lv(0.5),
                lv(0.9),
                level(Knobs { bass: 1.0, ..flat }, 100.0) / level(Knobs { bass: 0.0, ..flat }, 100.0),
                level(Knobs { treble: 1.0, ..flat }, 4000.0) / level(Knobs { treble: 0.0, ..flat }, 4000.0),
                level(Knobs { presence: 1.0, ..flat }, 4500.0) / level(Knobs { presence: 0.0, ..flat }, 4500.0),
                level(Knobs { mid: 1.0, ..flat }, 650.0) / level(Knobs { mid: 0.0, ..flat }, 650.0),
            );
        }
    }
}
