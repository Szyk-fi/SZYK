//! The drum machine: twelve synthesised voices in two kits. Nothing is sampled; every sound is a few sine
//! partials with a pitch sweep, filtered noise and a bank of detuned square oscillators, shaped by exponential
//! envelopes. KIT A is round and sub-heavy with long decays; KIT B is crisp, punchy and short.

use super::dsp::*;
use std::f32::consts::TAU;

pub const NV: usize = 12;
pub const VOICE_NAMES: [&str; NV] = ["KICK", "SNARE", "RIM", "CLAP", "C-HAT", "O-HAT", "TOM LO", "TOM MID", "TOM HI", "CRASH", "RIDE", "COWBELL"];
pub const VOICE_SHORT: [&str; NV] = ["BD", "SD", "RS", "CP", "CH", "OH", "LT", "MT", "HT", "CY", "RD", "CB"];
pub const KIT_NAMES: [&str; 2] = ["KIT A", "KIT B"];
pub const KIT_ABOUT: [&str; 2] = ["round, sub-heavy, long decays", "crisp, punchy, short"];
pub const V_KICK: usize = 0;
pub const V_CHAT: usize = 4;
pub const V_OHAT: usize = 5;

/// The sound of one voice. Times are time constants in seconds (the envelope falls 60 dB in about 6.9 of them).
#[derive(Clone, Copy)]
pub struct Recipe {
    /// tone: starts at f0, falls to f1 with time constant `sweep`
    pub f0: f32,
    pub f1: f32,
    pub sweep: f32,
    pub t_dec: f32,
    pub t_lvl: f32,
    /// second partial at this ratio of the tone, decaying faster
    pub t2: f32,
    pub t2_lvl: f32,
    /// noise: level, decay, mode (0 low, 1 band, 2 high), cutoff, Q
    pub n_lvl: f32,
    pub n_dec: f32,
    pub n_mode: u8,
    pub n_f: f32,
    pub n_q: f32,
    /// metal bank: level, decay, base frequency, high-pass corner
    pub m_lvl: f32,
    pub m_dec: f32,
    pub m_f: f32,
    pub m_hp: f32,
    /// short noise click at the start
    pub click: f32,
    /// drive on the tone part
    pub drive: f32,
    /// clap: number of quick noise bursts before the tail
    pub bursts: u8,
}

const Z: Recipe = Recipe { f0: 0.0, f1: 0.0, sweep: 0.01, t_dec: 0.1, t_lvl: 0.0, t2: 0.0, t2_lvl: 0.0, n_lvl: 0.0, n_dec: 0.1, n_mode: 1, n_f: 2000.0, n_q: 0.8, m_lvl: 0.0, m_dec: 0.1, m_f: 300.0, m_hp: 6000.0, click: 0.0, drive: 1.0, bursts: 0 };

pub const RECIPES: [[Recipe; NV]; 2] = [
    // ---- KIT A: round, sub-heavy, long
    [
        Recipe { f0: 170.0, f1: 46.0, sweep: 0.045, t_dec: 0.13, t_lvl: 1.0, click: 0.12, drive: 1.7, ..Z },
        Recipe { f0: 190.0, f1: 172.0, sweep: 0.02, t_dec: 0.07, t_lvl: 0.55, t2: 1.8, t2_lvl: 0.3, n_lvl: 0.7, n_dec: 0.09, n_mode: 1, n_f: 2400.0, n_q: 0.7, ..Z },
        Recipe { f0: 1650.0, f1: 1600.0, sweep: 0.01, t_dec: 0.012, t_lvl: 0.6, t2: 2.1, t2_lvl: 0.35, n_lvl: 0.35, n_dec: 0.01, n_mode: 2, n_f: 3500.0, n_q: 0.7, ..Z },
        Recipe { n_lvl: 0.95, n_dec: 0.12, n_mode: 1, n_f: 1300.0, n_q: 1.1, bursts: 3, ..Z },
        Recipe { m_lvl: 0.5, m_dec: 0.025, m_f: 340.0, m_hp: 6500.0, n_lvl: 0.2, n_dec: 0.02, n_mode: 2, n_f: 7500.0, n_q: 0.7, ..Z },
        Recipe { m_lvl: 0.5, m_dec: 0.16, m_f: 340.0, m_hp: 6200.0, n_lvl: 0.2, n_dec: 0.14, n_mode: 2, n_f: 7500.0, n_q: 0.7, ..Z },
        Recipe { f0: 150.0, f1: 80.0, sweep: 0.06, t_dec: 0.22, t_lvl: 0.9, click: 0.08, drive: 1.3, ..Z },
        Recipe { f0: 190.0, f1: 110.0, sweep: 0.055, t_dec: 0.2, t_lvl: 0.9, click: 0.08, drive: 1.3, ..Z },
        Recipe { f0: 250.0, f1: 150.0, sweep: 0.05, t_dec: 0.18, t_lvl: 0.9, click: 0.08, drive: 1.3, ..Z },
        Recipe { m_lvl: 0.45, m_dec: 0.55, m_f: 300.0, m_hp: 3800.0, n_lvl: 0.35, n_dec: 0.6, n_mode: 2, n_f: 5200.0, n_q: 0.7, ..Z },
        Recipe { m_lvl: 0.35, m_dec: 0.3, m_f: 410.0, m_hp: 4800.0, f0: 3100.0, f1: 3100.0, t_dec: 0.2, t_lvl: 0.12, ..Z },
        Recipe { f0: 560.0, f1: 555.0, sweep: 0.02, t_dec: 0.09, t_lvl: 0.6, t2: 1.5, t2_lvl: 0.55, drive: 2.6, n_lvl: 0.05, n_dec: 0.02, n_mode: 2, n_f: 4000.0, n_q: 0.7, ..Z },
    ],
    // ---- KIT B: crisp, punchy, short
    [
        Recipe { f0: 240.0, f1: 52.0, sweep: 0.018, t_dec: 0.075, t_lvl: 1.0, click: 0.5, drive: 2.2, ..Z },
        Recipe { f0: 230.0, f1: 210.0, sweep: 0.012, t_dec: 0.035, t_lvl: 0.5, t2: 1.6, t2_lvl: 0.25, n_lvl: 0.85, n_dec: 0.05, n_mode: 1, n_f: 3200.0, n_q: 0.6, ..Z },
        Recipe { f0: 1900.0, f1: 1850.0, sweep: 0.008, t_dec: 0.008, t_lvl: 0.6, t2: 2.2, t2_lvl: 0.3, n_lvl: 0.4, n_dec: 0.006, n_mode: 2, n_f: 4200.0, n_q: 0.7, ..Z },
        Recipe { n_lvl: 0.95, n_dec: 0.05, n_mode: 1, n_f: 1800.0, n_q: 1.3, bursts: 4, ..Z },
        Recipe { m_lvl: 0.5, m_dec: 0.014, m_f: 420.0, m_hp: 8200.0, n_lvl: 0.25, n_dec: 0.012, n_mode: 2, n_f: 9000.0, n_q: 0.7, ..Z },
        Recipe { m_lvl: 0.5, m_dec: 0.07, m_f: 420.0, m_hp: 7800.0, n_lvl: 0.25, n_dec: 0.06, n_mode: 2, n_f: 9000.0, n_q: 0.7, ..Z },
        Recipe { f0: 175.0, f1: 110.0, sweep: 0.03, t_dec: 0.09, t_lvl: 0.9, click: 0.3, drive: 1.5, ..Z },
        Recipe { f0: 220.0, f1: 140.0, sweep: 0.028, t_dec: 0.085, t_lvl: 0.9, click: 0.3, drive: 1.5, ..Z },
        Recipe { f0: 290.0, f1: 190.0, sweep: 0.025, t_dec: 0.08, t_lvl: 0.9, click: 0.3, drive: 1.5, ..Z },
        Recipe { m_lvl: 0.45, m_dec: 0.3, m_f: 380.0, m_hp: 5600.0, n_lvl: 0.35, n_dec: 0.28, n_mode: 2, n_f: 7000.0, n_q: 0.7, ..Z },
        Recipe { m_lvl: 0.35, m_dec: 0.16, m_f: 480.0, m_hp: 6200.0, f0: 4100.0, f1: 4100.0, t_dec: 0.1, t_lvl: 0.12, ..Z },
        Recipe { f0: 700.0, f1: 690.0, sweep: 0.02, t_dec: 0.05, t_lvl: 0.6, t2: 1.5, t2_lvl: 0.55, drive: 2.6, n_lvl: 0.05, n_dec: 0.015, n_mode: 2, n_f: 5000.0, n_q: 0.7, ..Z },
    ],
];

/// Inharmonic ratios of the metal bank (chosen by ear-free trial: dense, no strong pitch).
const METAL: [f32; 6] = [1.0, 1.342, 1.617, 1.933, 2.382, 2.791];

/// Where each voice sits in the stereo field (-1 left .. 1 right).
pub const PAN: [f32; NV] = [0.0, -0.05, 0.28, 0.08, 0.32, 0.38, -0.4, 0.0, 0.4, -0.45, 0.5, 0.22];

pub struct Voice {
    r: Recipe,
    active: bool,
    t: u32,
    ph1: f64,
    ph2: f64,
    mph: [f64; 6],
    e_t: f32,
    e_n: f32,
    e_m: f32,
    c_t: f32,
    c_n: f32,
    c_m: f32,
    tune: f32,
    vel: f32,
    level: f32,
    svf_n: Svf,
    svf_m: Svf,
    noise: Noise,
    choke: f32,
    choking: bool,
    burst_gap: u32,
    burst_len: u32,
    tail_started: bool,
}

impl Voice {
    pub fn new(seed: u32) -> Voice {
        Voice { r: Z, active: false, t: 0, ph1: 0.0, ph2: 0.0, mph: [0.0; 6], e_t: 0.0, e_n: 0.0, e_m: 0.0, c_t: 0.0, c_n: 0.0, c_m: 0.0, tune: 1.0, vel: 0.0, level: 1.0, svf_n: Svf::default(), svf_m: Svf::default(), noise: Noise(seed), choke: 1.0, choking: false, burst_gap: 0, burst_len: 0, tail_started: false }
    }
    pub fn busy(&self) -> bool {
        self.active
    }
    pub fn choke(&mut self) {
        if self.active {
            self.choking = true;
        }
    }
    pub fn kill(&mut self) {
        self.active = false;
        self.e_t = 0.0;
        self.e_n = 0.0;
        self.e_m = 0.0;
    }
    pub fn trigger(&mut self, r: &Recipe, vel: f32, tune_semi: f32, decay_mul: f32, level: f32, sr: f32) {
        self.r = *r;
        self.active = true;
        self.t = 0;
        self.ph1 = 0.0;
        self.ph2 = 0.0;
        self.mph = [0.0; 6];
        self.e_t = 1.0;
        self.e_n = 1.0;
        self.e_m = 1.0;
        let dm = decay_mul.clamp(0.2, 4.0);
        let coef = |tau: f32| (-1.0 / ((tau * dm).max(0.0005) * sr)).exp();
        self.c_t = coef(r.t_dec);
        self.c_n = coef(r.n_dec);
        self.c_m = coef(r.m_dec);
        self.tune = (tune_semi / 12.0).exp2();
        self.vel = vel;
        self.level = level;
        self.svf_n.reset();
        self.svf_m.reset();
        self.choke = 1.0;
        self.choking = false;
        self.burst_gap = (0.011 * sr) as u32;
        self.burst_len = (r.bursts as u32) * self.burst_gap;
        self.tail_started = false;
    }
    #[inline]
    pub fn render(&mut self, sr: f32) -> f32 {
        if !self.active {
            return 0.0;
        }
        let r = self.r;
        let ts = self.t as f32 / sr;
        let mut out = 0.0f32;
        // tone
        if r.t_lvl > 0.0 {
            let f = (r.f1 + (r.f0 - r.f1) * (-ts / r.sweep.max(1e-4)).exp()) * self.tune;
            self.ph1 += (f / sr) as f64;
            if self.ph1 >= 1.0 {
                self.ph1 -= 1.0;
            }
            let mut s = (self.ph1 as f32 * TAU).sin();
            if r.t2 > 0.0 {
                self.ph2 += (f * r.t2 / sr) as f64;
                if self.ph2 >= 1.0 {
                    self.ph2 -= 1.0;
                }
                s += (self.ph2 as f32 * TAU).sin() * r.t2_lvl / r.t_lvl.max(0.1) * self.e_t;
            }
            let shaped = if r.drive > 1.01 { tanh_fast(s * r.drive) / tanh_fast(r.drive.min(3.0)) } else { s };
            out += shaped * self.e_t * r.t_lvl;
        }
        // noise
        let nz = self.noise.next();
        if r.n_lvl > 0.0 || r.click > 0.0 {
            let g = svf_g(r.n_f * if r.n_mode == 1 { self.tune.sqrt() } else { 1.0 }, sr);
            let (lo, bp, hi) = self.svf_n.run(nz, g, 1.0 / r.n_q.max(0.2));
            let f = match r.n_mode {
                0 => lo,
                1 => bp,
                _ => hi,
            };
            let env = if r.bursts > 0 {
                if self.t < self.burst_len {
                    let into = (self.t % self.burst_gap.max(1)) as f32 / sr;
                    (-into / 0.0022).exp() * 0.85
                } else {
                    if !self.tail_started {
                        self.tail_started = true;
                        self.e_n = 0.85;
                    }
                    self.e_n
                }
            } else {
                self.e_n
            };
            out += f * env * r.n_lvl * 1.6;
            if r.click > 0.0 && ts < 0.003 {
                out += nz * r.click * (1.0 - ts / 0.003);
            }
        }
        // metal
        if r.m_lvl > 0.0 {
            let mut s = 0.0;
            for i in 0..6 {
                self.mph[i] += (r.m_f * METAL[i] * self.tune / sr) as f64;
                if self.mph[i] >= 1.0 {
                    self.mph[i] -= 1.0;
                }
                s += if self.mph[i] < 0.5 { 1.0 } else { -1.0 };
            }
            let (_, _, hi) = self.svf_m.run(s * 0.25, svf_g(r.m_hp, sr), 1.0);
            out += hi * self.e_m * r.m_lvl;
        }
        // envelopes
        self.e_t *= self.c_t;
        if !(r.bursts > 0 && self.t < self.burst_len) {
            self.e_n *= self.c_n;
        }
        self.e_m *= self.c_m;
        self.t += 1;
        if self.choking {
            self.choke *= 0.995;
        }
        let alive = self.e_t > 3e-4 || self.e_n > 3e-4 || self.e_m > 3e-4 || self.t < self.burst_len;
        if !alive || self.choke < 1e-3 {
            self.active = false;
        }
        clean(out) * self.vel * self.level * self.choke
    }
}

pub struct Drums {
    pub v: Vec<Voice>,
    sr: f32,
}

impl Drums {
    pub fn new(sr: f32) -> Drums {
        Drums { v: (0..NV).map(|i| Voice::new(0x9E37_79B9u32.wrapping_mul(i as u32 + 1))).collect(), sr }
    }
    pub fn set_sr(&mut self, sr: f32) {
        self.sr = sr;
    }
    pub fn trigger(&mut self, voice: usize, kit: usize, vel: f32, tune_semi: f32, decay_mul: f32, level: f32) {
        if voice >= NV {
            return;
        }
        if voice == V_CHAT {
            self.v[V_OHAT].choke();
        }
        let r = RECIPES[kit.min(1)][voice];
        self.v[voice].trigger(&r, vel, tune_semi, decay_mul, level, self.sr);
    }
    pub fn kill_all(&mut self) {
        for v in self.v.iter_mut() {
            v.kill();
        }
    }
    pub fn busy(&self) -> bool {
        self.v.iter().any(|v| v.busy())
    }
    /// One stereo frame plus the kick on its own (the side-chain's key).
    #[inline]
    pub fn render(&mut self) -> (f32, f32, f32) {
        let (mut l, mut r, mut kick) = (0.0, 0.0, 0.0);
        for i in 0..NV {
            let s = self.v[i].render(self.sr);
            if i == V_KICK {
                kick = s;
            }
            let p = PAN[i];
            l += s * (1.0 - p.max(0.0));
            r += s * (1.0 + p.min(0.0));
        }
        (l, r, kick)
    }
}
