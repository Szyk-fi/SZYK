//! Modulation sources that are not the matrix itself: the six-stage envelopes, the LFOs and the
//! Komplex modulator. Each is stepped once per control tick (`CTRL` samples) and returns its value
//! at the end of the tick; the voice ramps across the tick.

use super::common::*;

pub const LFO_SHAPES: [&str; 10] = ["Sine", "Triangle", "Saw Up", "Saw Down", "Square", "Pulse 25%", "Sample & Hold", "Smooth Random", "Staircase", "Spike"];
/// Beats per LFO cycle for the sync divisions.
pub const LFO_DIVS: [f32; 16] = [16.0, 8.0, 6.0, 4.0, 3.0, 2.0, 1.5, 1.0, 0.75, 0.5, 0.375, 0.25, 0.1875, 0.125, 0.0833, 0.0625];
pub const LFO_DIV_NAMES: [&str; 16] = ["4 bars", "2 bars", "1.5 bars", "1 bar", "3/4", "1/2", "3/8", "1/4", "3/16", "1/8", "1/8 d", "1/16", "1/16 d", "1/32", "1/32 t", "1/64"];

// ================================================================ envelope

#[derive(Clone, Copy, Debug)]
pub struct EnvP {
    pub delay: f32,
    pub attack: f32,
    pub decay: f32,
    pub sustain: f32,
    pub release: f32,
    pub c_attack: f32,
    pub c_decay: f32,
    pub c_release: f32,
    /// 0 off, 1 loop attack-decay while held, 2 one-shot (ignores the key-up).
    pub looped: usize,
    pub key_time: f32,
    pub legato: bool,
}

impl Default for EnvP {
    fn default() -> Self {
        EnvP { delay: 0.0, attack: 0.005, decay: 0.3, sustain: 0.7, release: 0.3, c_attack: 0.3, c_decay: 0.4, c_release: 0.4, looped: 0, key_time: 0.0, legato: false }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    Idle,
    Delay,
    Attack,
    Decay,
    Sustain,
    Release,
}

#[derive(Clone, Copy)]
pub struct Env {
    stage: Stage,
    t: f32,
    level: f32,
    from: f32,
    gate: bool,
    time_scale: f32,
}

impl Env {
    pub fn new() -> Env {
        Env { stage: Stage::Idle, t: 0.0, level: 0.0, from: 0.0, gate: false, time_scale: 1.0 }
    }

    pub fn is_idle(&self) -> bool {
        self.stage == Stage::Idle
    }

    pub fn level(&self) -> f32 {
        self.level
    }

    pub fn note_on(&mut self, p: &EnvP, note: f32, retrigger: bool) {
        self.gate = true;
        self.time_scale = 2.0f32.powf(-p.key_time * (note - 60.0) / 12.0);
        if retrigger || !p.legato {
            self.from = if p.legato { self.level } else { 0.0 };
            if !p.legato {
                self.level = 0.0;
            }
            self.t = 0.0;
            self.stage = if p.delay > 0.0005 { Stage::Delay } else { Stage::Attack };
        } else if self.stage == Stage::Idle || self.stage == Stage::Release {
            self.from = self.level;
            self.t = 0.0;
            self.stage = Stage::Attack;
        }
    }

    pub fn note_off(&mut self, p: &EnvP) {
        self.gate = false;
        if p.looped == 2 {
            return;
        }
        if self.stage != Stage::Idle && self.stage != Stage::Release {
            self.from = self.level;
            self.t = 0.0;
            self.stage = Stage::Release;
        }
    }

    pub fn kill(&mut self) {
        self.stage = Stage::Idle;
        self.level = 0.0;
    }

    /// Advance one control tick. `rate` is a speed multiplier (1 = as set; 2 = twice as fast).
    pub fn tick(&mut self, p: &EnvP, rate: f32, sr: f32) -> f32 {
        let dt = CTRL as f32 / sr * rate.max(0.01) / self.time_scale.max(0.01);
        match self.stage {
            Stage::Idle => {
                self.level = 0.0;
            }
            Stage::Delay => {
                self.t += dt;
                if self.t >= p.delay {
                    self.t = 0.0;
                    self.stage = Stage::Attack;
                }
            }
            Stage::Attack => {
                self.t += dt;
                let x = (self.t / p.attack.max(0.0003)).min(1.0);
                self.level = lerp(self.from, 1.0, curve(x, p.c_attack));
                if x >= 1.0 {
                    self.t = 0.0;
                    self.from = 1.0;
                    self.stage = Stage::Decay;
                }
            }
            Stage::Decay => {
                self.t += dt;
                let x = (self.t / p.decay.max(0.0003)).min(1.0);
                self.level = lerp(1.0, p.sustain, curve(x, p.c_decay));
                if x >= 1.0 {
                    self.t = 0.0;
                    self.from = self.level;
                    if p.looped == 1 && self.gate {
                        self.stage = Stage::Attack;
                        self.from = p.sustain.min(self.level);
                    } else if p.looped == 2 {
                        self.from = self.level;
                        self.stage = Stage::Release;
                    } else if self.gate {
                        self.stage = Stage::Sustain;
                    } else {
                        self.stage = Stage::Release;
                    }
                }
            }
            Stage::Sustain => {
                self.level = p.sustain;
                if !self.gate {
                    self.from = self.level;
                    self.t = 0.0;
                    self.stage = Stage::Release;
                }
            }
            Stage::Release => {
                self.t += dt;
                let x = (self.t / p.release.max(0.0003)).min(1.0);
                self.level = self.from * (1.0 - curve(x, p.c_release));
                if x >= 1.0 || self.level < 1e-5 {
                    self.level = 0.0;
                    self.stage = Stage::Idle;
                }
            }
        }
        self.level
    }
}

// ================================================================ LFO

#[derive(Clone, Copy, Debug)]
pub struct LfoP {
    pub shape: usize,
    pub hz: f32,
    pub sync: bool,
    pub beats: f32,
    pub phase0: f32,
    pub delay: f32,
    pub fade_in: f32,
    pub fade_out: f32,
    /// 0 poly (restarts per note), 1 global, 2 one-shot.
    pub mode: usize,
    pub key_track: f32,
    pub bipolar: bool,
    pub symmetry: f32,
}

impl Default for LfoP {
    fn default() -> Self {
        LfoP { shape: 0, hz: 5.0, sync: false, beats: 1.0, phase0: 0.0, delay: 0.0, fade_in: 0.0, fade_out: 0.0, mode: 0, key_track: 0.0, bipolar: true, symmetry: 0.5 }
    }
}

#[derive(Clone, Copy)]
pub struct Lfo {
    phase: f32,
    age: f32,
    rng: Rng,
    hold: f32,
    target: f32,
    prev: f32,
    done: bool,
    out: f32,
}

impl Lfo {
    pub fn new(seed: u32) -> Lfo {
        Lfo { phase: 0.0, age: 0.0, rng: Rng::new(seed), hold: 0.0, target: 0.0, prev: 0.0, done: false, out: 0.0 }
    }

    pub fn restart(&mut self, p: &LfoP) {
        self.phase = p.phase0;
        self.age = 0.0;
        self.done = false;
        self.hold = self.rng.next();
        self.target = self.rng.next();
        self.prev = self.hold;
    }

    pub fn value(&self) -> f32 {
        self.out
    }

    fn shape_value(&mut self, p: &LfoP, ph: f32) -> f32 {
        let mut x = ph;
        // symmetry warps the phase so the first half is longer or shorter
        if (p.symmetry - 0.5).abs() > 0.01 {
            let k = 2.0f32.powf((0.5 - p.symmetry) * 4.0);
            x = x.powf(k);
        }
        match p.shape {
            0 => (TAU * x).sin(),
            1 => 1.0 - 4.0 * (x - 0.5).abs(),
            2 => 2.0 * x - 1.0,
            3 => 1.0 - 2.0 * x,
            4 => if x < 0.5 { 1.0 } else { -1.0 },
            5 => if x < 0.25 { 1.0 } else { -1.0 },
            6 => self.hold,
            7 => {
                let t = x * x * (3.0 - 2.0 * x);
                lerp(self.prev, self.target, t)
            }
            8 => ((x * 8.0).floor() / 3.5) - 1.0,
            _ => {
                let c = (TAU * x).cos();
                c * c * c * c * c.signum() * 1.0
            }
        }
    }

    pub fn tick(&mut self, p: &LfoP, note: f32, bpm: f32, rate_mul: f32, sr: f32) -> f32 {
        let dt_s = CTRL as f32 / sr;
        self.age += dt_s;
        let hz = if p.sync { bpm / 60.0 / p.beats.max(0.01) } else { p.hz } * 2.0f32.powf(p.key_track * (note - 60.0) / 12.0) * rate_mul;
        let inc = hz * dt_s;
        if !self.done {
            self.phase += inc;
            while self.phase >= 1.0 {
                self.phase -= 1.0;
                self.prev = self.target;
                self.hold = self.rng.next();
                self.target = self.rng.next();
                if p.mode == 2 {
                    self.done = true;
                    self.phase = 0.999;
                    break;
                }
            }
        }
        let mut v = self.shape_value(p, self.phase.clamp(0.0, 1.0));
        // delay, fade-in, fade-out
        let mut g = 1.0;
        if self.age < p.delay {
            g = 0.0;
        } else if p.fade_in > 0.001 {
            g = ((self.age - p.delay) / p.fade_in).min(1.0);
        }
        if p.fade_out > 0.001 {
            g *= (1.0 - (self.age - p.delay).max(0.0) / p.fade_out).max(0.0);
        }
        v *= g;
        self.out = if p.bipolar { v } else { 0.5 + 0.5 * v } * if p.bipolar { 1.0 } else { 1.0 };
        if !p.bipolar && g < 1.0 {
            self.out = 0.5 + 0.5 * v;
        }
        self.out
    }
}

// ================================================================ Komplex modulator

#[derive(Clone, Copy, Debug)]
pub struct KomP {
    pub hz: f32,
    pub sync: bool,
    pub beats: f32,
    pub blend: f32,
    pub warp: f32,
    pub slew: f32,
    pub jitter: f32,
    /// 0 voice loop, 1 voice one-shot, 2 global
    pub mode: usize,
    pub a: [f32; 8],
    pub b: [f32; 8],
}

impl Default for KomP {
    fn default() -> Self {
        KomP { hz: 1.0, sync: false, beats: 4.0, blend: 0.0, warp: 0.0, slew: 0.0, jitter: 0.0, mode: 0, a: [0.0, 1.0, 0.0, -1.0, 0.0, 1.0, 0.0, -1.0], b: [1.0, -1.0, 1.0, -1.0, 1.0, -1.0, 1.0, -1.0] }
    }
}

#[derive(Clone, Copy)]
pub struct Komplex {
    phase: f32,
    out: f32,
    rng: Rng,
    speed: f32,
    done: bool,
}

#[inline]
fn periodic_cubic(pts: &[f32; 8], x: f32) -> f32 {
    let p = x * 8.0;
    let i = p as usize % 8;
    let t = p - p.floor();
    let y0 = pts[(i + 7) % 8];
    let y1 = pts[i];
    let y2 = pts[(i + 1) % 8];
    let y3 = pts[(i + 2) % 8];
    let c1 = 0.5 * (y2 - y0);
    let c2 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
    let c3 = 0.5 * (y3 - y0) + 1.5 * (y1 - y2);
    (((c3 * t + c2) * t + c1) * t + y1).clamp(-1.2, 1.2)
}

impl Komplex {
    pub fn new(seed: u32) -> Komplex {
        Komplex { phase: 0.0, out: 0.0, rng: Rng::new(seed), speed: 1.0, done: false }
    }

    pub fn restart(&mut self) {
        self.phase = 0.0;
        self.done = false;
    }

    pub fn value(&self) -> f32 {
        self.out
    }

    pub fn tick(&mut self, p: &KomP, bpm: f32, rate_mul: f32, blend_add: f32, sr: f32) -> f32 {
        let dt_s = CTRL as f32 / sr;
        let hz = if p.sync { bpm / 60.0 / p.beats.max(0.01) } else { p.hz } * rate_mul;
        if !self.done {
            self.phase += hz * dt_s * self.speed;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
                self.speed = 1.0 + p.jitter * 0.4 * self.rng.next();
                if p.mode == 1 {
                    self.done = true;
                    self.phase = 0.9999;
                }
            }
        }
        let x = if p.warp.abs() > 0.01 { self.phase.powf(2.0f32.powf(p.warp * 2.0)) } else { self.phase };
        let a = periodic_cubic(&p.a, x);
        let b = periodic_cubic(&p.b, x);
        let v = lerp(a, b, clamp01(p.blend + blend_add));
        let c = if p.slew > 0.001 { coef(p.slew * p.slew * 0.5, sr / CTRL as f32) } else { 1.0 };
        self.out += c * (v - self.out);
        self.out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_env(p: &EnvP, gate_ticks: usize, total: usize) -> Vec<f32> {
        let mut e = Env::new();
        e.note_on(p, 60.0, true);
        (0..total)
            .map(|i| {
                if i == gate_ticks {
                    e.note_off(p);
                }
                e.tick(p, 1.0, 48000.0)
            })
            .collect()
    }

    #[test]
    fn the_envelope_attacks_decays_sustains_and_releases() {
        let p = EnvP { attack: 0.02, decay: 0.05, sustain: 0.5, release: 0.05, c_attack: 0.0, c_decay: 0.0, c_release: 0.0, ..EnvP::default() };
        let v = run_env(&p, 800, 1500);
        let peak = v.iter().cloned().fold(0.0f32, f32::max);
        assert!((peak - 1.0).abs() < 0.02, "{peak}");
        assert!((v[700] - 0.5).abs() < 0.02, "sustain {}", v[700]);
        assert!(v[1499] < 1e-3, "released");
        assert!(v.iter().all(|x| (0.0..=1.001).contains(x)));
    }

    #[test]
    fn attack_time_is_respected() {
        let p = EnvP { attack: 0.1, decay: 0.2, c_attack: 0.0, ..EnvP::default() };
        let v = run_env(&p, 4000, 400);
        let t_full = v.iter().position(|&x| x > 0.99).unwrap() as f32 * CTRL as f32 / 48000.0;
        assert!((t_full - 0.1).abs() < 0.02, "{t_full}");
    }

    #[test]
    fn loop_mode_keeps_retriggering_while_held_and_one_shot_ignores_key_up() {
        let p = EnvP { attack: 0.01, decay: 0.01, sustain: 0.0, looped: 1, ..EnvP::default() };
        let v = run_env(&p, 4000, 1500);
        let peaks = v.windows(3).filter(|w| w[1] > 0.9 && w[1] >= w[0] && w[1] >= w[2]).count();
        assert!(peaks >= 4, "{peaks}");
        let q = EnvP { attack: 0.01, decay: 0.05, sustain: 0.7, release: 0.05, looped: 2, ..EnvP::default() };
        let w = run_env(&q, 3, 600);
        assert!(w.iter().cloned().fold(0.0f32, f32::max) > 0.95, "one-shot completes its attack despite an early key-up");
    }

    #[test]
    fn key_time_makes_high_notes_faster() {
        let p = EnvP { attack: 0.2, key_time: 1.0, c_attack: 0.0, ..EnvP::default() };
        let t = |note: f32| {
            let mut e = Env::new();
            e.note_on(&p, note, true);
            (0..2000).position(|_| e.tick(&p, 1.0, 48000.0) > 0.99).unwrap()
        };
        assert!(t(84.0) * 3 < t(60.0), "{} {}", t(84.0), t(60.0));
    }

    #[test]
    fn lfo_rates_shapes_and_delay() {
        let p = LfoP { hz: 3.0, ..LfoP::default() };
        let mut l = Lfo::new(1);
        l.restart(&p);
        let v: Vec<f32> = (0..3000 * 4).map(|_| l.tick(&p, 60.0, 120.0, 1.0, 48000.0)).collect();
        let zc = v.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        // 12000 ticks * 16 / 48000 = 4 s at 3 Hz = 12 cycles
        assert!((zc as i32 - 12).abs() <= 1, "{zc}");
        assert!(v.iter().all(|x| x.abs() <= 1.0001));
        let d = LfoP { delay: 0.5, fade_in: 0.5, ..p };
        let mut l2 = Lfo::new(1);
        l2.restart(&d);
        let early: f32 = (0..1000).map(|_| l2.tick(&d, 60.0, 120.0, 1.0, 48000.0).abs()).fold(0.0, f32::max);
        assert!(early == 0.0, "silent during the delay");
        let late: f32 = (0..6000).map(|_| l2.tick(&d, 60.0, 120.0, 1.0, 48000.0).abs()).fold(0.0, f32::max);
        assert!(late > 0.9);
    }

    #[test]
    fn synced_lfo_follows_the_tempo() {
        let p = LfoP { sync: true, beats: 1.0, ..LfoP::default() };
        let cycles = |bpm: f32| {
            let mut l = Lfo::new(1);
            l.restart(&p);
            let v: Vec<f32> = (0..12000).map(|_| l.tick(&p, 60.0, bpm, 1.0, 48000.0)).collect();
            v.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count()
        };
        let (a, b) = (cycles(60.0), cycles(120.0));
        assert!(b + 1 >= a * 2 && b > a, "{a} {b}");
    }

    #[test]
    fn every_lfo_shape_is_bounded_and_one_shot_stops() {
        for s in 0..10 {
            let p = LfoP { shape: s, hz: 7.0, ..LfoP::default() };
            let mut l = Lfo::new(3);
            l.restart(&p);
            for _ in 0..3000 {
                let v = l.tick(&p, 60.0, 120.0, 1.0, 48000.0);
                assert!(v.is_finite() && v.abs() <= 1.3, "shape {s} {v}");
            }
        }
        let p = LfoP { shape: 2, hz: 10.0, mode: 2, ..LfoP::default() };
        let mut l = Lfo::new(1);
        l.restart(&p);
        let v: Vec<f32> = (0..2000).map(|_| l.tick(&p, 60.0, 120.0, 1.0, 48000.0)).collect();
        assert!((v[1999] - v[1500]).abs() < 1e-3, "holds its end value");
    }

    #[test]
    fn komplex_blends_two_curves_and_slews() {
        let mut p = KomP { hz: 2.0, blend: 0.0, ..KomP::default() };
        let mut k = Komplex::new(1);
        let a: Vec<f32> = (0..3000).map(|_| k.tick(&p, 120.0, 1.0, 0.0, 48000.0)).collect();
        p.blend = 1.0;
        let mut k2 = Komplex::new(1);
        let b: Vec<f32> = (0..3000).map(|_| k2.tick(&p, 120.0, 1.0, 0.0, 48000.0)).collect();
        let d: f32 = a.iter().zip(&b).map(|(x, y)| (x - y).abs()).sum::<f32>() / 3000.0;
        assert!(d > 0.2, "{d}");
        p.slew = 0.8;
        let mut k3 = Komplex::new(1);
        let c: Vec<f32> = (0..3000).map(|_| k3.tick(&p, 120.0, 1.0, 0.0, 48000.0)).collect();
        let rough = |x: &[f32]| x.windows(2).map(|w| (w[1] - w[0]).abs()).sum::<f32>();
        assert!(rough(&c) < rough(&b) * 0.6);
        assert!(a.iter().chain(&b).chain(&c).all(|v| v.is_finite() && v.abs() <= 1.3));
    }
}
