//! The Studio's built-in modulators and the routing table that sends them to parameters.
//!
//! Five modulators live in every project: two LFOs (free in Hz, or locked to the beat), RANDOM (a sample and
//! hold with a slew), ENV (an attack and decay fired by the notes or the hits of one track) and FOLLOW (the level
//! of one track). Each makes a 0..1 value once per audio block on the audio thread; the value is published on the
//! ModBus (`Studio: LFO 1` ...), so any app's modulation input can take it, and the same value drives the
//! Studio's own targets (a track's volume, pan and sends, an insert's parameter) right there on the audio thread.
//!
//! A route is `source -> target, signed depth`. The LFOs and RANDOM swing around the target's own setting
//! (a bipolar `2 v - 1`); ENV, FOLLOW and outside sources (Pam's, Marbles ...) push from it (`v`). The target's
//! own setting is never overwritten: a route is an offset, and taking the route away puts it back exactly.

use super::insert::{NPAR, SLOTS};
use super::model::TRACKS;
use serde::{Deserialize, Serialize};

/// Built-in sources: LFO 1, LFO 2, RANDOM, ENV, FOLLOW.
pub const N_BUILTIN: usize = 5;
/// Outside (ModBus) sources a project can route at once.
pub const N_EXT: usize = 8;
pub const MAX_ROUTES: usize = 32;
pub const NAMES: [&str; N_BUILTIN] = ["LFO 1", "LFO 2", "RANDOM", "ENV", "FOLLOW"];
pub const SHAPES: [&str; 4] = ["SINE", "TRI", "SAW", "SQUARE"];

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Lfo {
    /// 0 sine, 1 triangle, 2 saw, 3 square.
    pub shape: u8,
    /// Rate in Hz when `beats` is 0.
    pub hz: f32,
    /// A cycle is this many beats long (tempo locked); 0 = free running at `hz`.
    pub beats: f32,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Rand {
    pub hz: f32,
    pub beats: f32,
    /// 0 = steps, 1 = a slow glide between the values.
    pub slew: f32,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Env {
    /// The track whose notes and hits fire it.
    pub src: u8,
    pub attack_ms: f32,
    pub decay_ms: f32,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Follow {
    /// The track whose level it follows.
    pub src: u8,
    pub smooth_ms: f32,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct ModCfg {
    pub lfo: [Lfo; 2],
    pub rnd: Rand,
    pub env: Env,
    pub fol: Follow,
}

impl Default for ModCfg {
    fn default() -> Self {
        ModCfg {
            lfo: [Lfo { shape: 0, hz: 0.5, beats: 0.0 }, Lfo { shape: 1, hz: 1.0, beats: 4.0 }],
            rnd: Rand { hz: 2.0, beats: 1.0, slew: 0.3 },
            env: Env { src: 0, attack_ms: 5.0, decay_ms: 300.0 },
            fol: Follow { src: 0, smooth_ms: 80.0 },
        }
    }
}

impl ModCfg {
    pub fn sanitize(&mut self) {
        let f = |v: f32, lo: f32, hi: f32, d: f32| if v.is_finite() { v.clamp(lo, hi) } else { d };
        for l in &mut self.lfo {
            l.shape = l.shape.min(3);
            l.hz = f(l.hz, 0.01, 40.0, 1.0);
            l.beats = f(l.beats, 0.0, 64.0, 0.0);
        }
        self.rnd.hz = f(self.rnd.hz, 0.01, 40.0, 2.0);
        self.rnd.beats = f(self.rnd.beats, 0.0, 64.0, 0.0);
        self.rnd.slew = f(self.rnd.slew, 0.0, 1.0, 0.0);
        self.env.src = self.env.src.min(TRACKS as u8 - 1);
        self.env.attack_ms = f(self.env.attack_ms, 0.0, 5000.0, 5.0);
        self.env.decay_ms = f(self.env.decay_ms, 1.0, 10_000.0, 300.0);
        self.fol.src = self.fol.src.min(TRACKS as u8 - 1);
        self.fol.smooth_ms = f(self.fol.smooth_ms, 1.0, 2000.0, 80.0);
    }
}

/// Where a route's value comes from.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum ModSrc {
    Lfo1,
    Lfo2,
    Random,
    Env,
    Follow,
    /// An outside source on the ModBus, by its full name ("Pam's Workout: Ch 3").
    App(String),
}

impl ModSrc {
    /// 0..4 for a built-in one.
    pub fn builtin(&self) -> Option<u8> {
        Some(match self {
            ModSrc::Lfo1 => 0,
            ModSrc::Lfo2 => 1,
            ModSrc::Random => 2,
            ModSrc::Env => 3,
            ModSrc::Follow => 4,
            ModSrc::App(_) => return None,
        })
    }
    pub fn from_builtin(i: usize) -> Option<ModSrc> {
        [ModSrc::Lfo1, ModSrc::Lfo2, ModSrc::Random, ModSrc::Env, ModSrc::Follow].get(i).cloned()
    }
    pub fn label(&self) -> String {
        match self.builtin() {
            Some(i) => NAMES[i as usize].to_string(),
            None => match self {
                ModSrc::App(n) => n.clone(),
                _ => String::new(),
            },
        }
    }
}

/// What a route moves.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum ModDst {
    Vol(u8),
    Pan(u8),
    SendA(u8),
    SendB(u8),
    /// Parameter `param` (0..3) of insert `slot` on track `t`.
    Fx { t: u8, slot: u8, param: u8 },
    /// Any app's modulation input on the ModBus, by its full name ("Plaits: Harmonics").
    Input(String),
}

impl ModDst {
    pub fn in_range(&self) -> bool {
        match self {
            ModDst::Vol(t) | ModDst::Pan(t) | ModDst::SendA(t) | ModDst::SendB(t) => (*t as usize) < TRACKS,
            ModDst::Fx { t, slot, param } => (*t as usize) < TRACKS && (*slot as usize) < SLOTS && (*param as usize) < NPAR,
            ModDst::Input(n) => !n.is_empty(),
        }
    }
    pub fn label(&self) -> String {
        match self {
            ModDst::Vol(t) => format!("T{} VOLUME", t + 1),
            ModDst::Pan(t) => format!("T{} PAN", t + 1),
            ModDst::SendA(t) => format!("T{} REVERB", t + 1),
            ModDst::SendB(t) => format!("T{} DELAY", t + 1),
            ModDst::Fx { t, slot, param } => format!("T{} FX{} P{}", t + 1, slot + 1, param + 1),
            ModDst::Input(n) => n.clone(),
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Route {
    pub src: ModSrc,
    pub dst: ModDst,
    /// -1..1.
    pub depth: f32,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, Default)]
pub struct ModSetup {
    pub cfg: ModCfg,
    pub routes: Vec<Route>,
}

impl ModSetup {
    /// The routes the audio thread applies (everything but those that end on an app's input). `ext` names the
    /// outside sources by engine slot; a route from one that is not listed is left out.
    pub fn runtime_routes(&self, ext: &[String]) -> Vec<RouteRt> {
        let mut out = Vec::new();
        for r in &self.routes {
            let src = match &r.src {
                ModSrc::App(n) => match ext.iter().position(|e| e == n) {
                    Some(k) => (N_BUILTIN + k) as u8,
                    None => continue,
                },
                s => s.builtin().unwrap_or(0),
            };
            let (dst, t, slot, param) = match &r.dst {
                ModDst::Vol(t) => (0, *t, 0, 0),
                ModDst::Pan(t) => (1, *t, 0, 0),
                ModDst::SendA(t) => (2, *t, 0, 0),
                ModDst::SendB(t) => (3, *t, 0, 0),
                ModDst::Fx { t, slot, param } => (4, *t, *slot, *param),
                ModDst::Input(_) => continue,
            };
            out.push(RouteRt { src, dst, t, slot, param, depth: r.depth });
        }
        out
    }

    pub fn sanitize(&mut self) {
        self.cfg.sanitize();
        self.routes.retain(|r| r.dst.in_range());
        self.routes.truncate(MAX_ROUTES);
        for r in &mut self.routes {
            r.depth = if r.depth.is_finite() { r.depth.clamp(-1.0, 1.0) } else { 0.0 };
        }
    }
}

// ---------------------------------------------------------------- audio side

/// A route the audio thread applies itself (a Studio target; an app input is written by the UI thread).
#[derive(Clone, Copy, Debug)]
pub struct RouteRt {
    /// 0..4 built-in, 5.. = outside slot + 5.
    pub src: u8,
    /// 0 volume, 1 pan, 2 send A, 3 send B, 4 insert parameter.
    pub dst: u8,
    pub t: u8,
    pub slot: u8,
    pub param: u8,
    pub depth: f32,
}

/// The LFOs and RANDOM swing both ways around the setting.
pub fn bipolar(src: u8) -> bool {
    src <= 2
}

/// What a route adds to its target for source value `v` (0..1).
pub fn amount(src: u8, v: f32, depth: f32) -> f32 {
    depth * if bipolar(src) { 2.0 * v - 1.0 } else { v }
}

/// The offsets the routes make this block.
#[derive(Clone, Copy)]
pub struct Deltas {
    /// Volume, pan, send A, send B per track.
    pub track: [[f32; 4]; TRACKS],
    pub fx: [[[f32; NPAR]; SLOTS]; TRACKS],
}

impl Default for Deltas {
    fn default() -> Self {
        Deltas { track: [[0.0; 4]; TRACKS], fx: [[[0.0; NPAR]; SLOTS]; TRACKS] }
    }
}

/// The modulators' state: one per engine.
pub struct Mods {
    pub cfg: ModCfg,
    lfo_ph: [f32; 2],
    rnd_ph: f32,
    rnd_val: f32,
    rnd_tgt: f32,
    rng: u32,
    env_val: f32,
    env_stage: u8,
    last_trig: u32,
    fol_val: f32,
    /// LFO 1, LFO 2, RANDOM, ENV, FOLLOW, each 0..1.
    pub out: [f32; N_BUILTIN],
}

impl Mods {
    pub fn new() -> Mods {
        Mods { cfg: ModCfg::default(), lfo_ph: [0.0; 2], rnd_ph: 0.0, rnd_val: 0.5, rnd_tgt: 0.5, rng: 0x1234_5678, env_val: 0.0, env_stage: 0, last_trig: 0, fol_val: 0.0, out: [0.0; N_BUILTIN] }
    }

    pub fn reset(&mut self) {
        let cfg = self.cfg;
        *self = Mods::new();
        self.cfg = cfg;
    }

    fn rand01(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        (x >> 8) as f32 / 16_777_216.0
    }

    pub fn shape(shape: u8, ph: f32) -> f32 {
        match shape {
            0 => 0.5 - 0.5 * (ph * std::f32::consts::TAU).cos(),
            1 => {
                if ph < 0.5 { 2.0 * ph } else { 2.0 - 2.0 * ph }
            }
            2 => ph,
            _ => {
                if ph < 0.5 { 1.0 } else { 0.0 }
            }
        }
    }

    /// One block. `trig` counts the fire events of ENV's track so far (a change = fire); `level` is FOLLOW's
    /// track level in this block (0..1).
    #[allow(clippy::too_many_arguments)]
    pub fn tick(&mut self, frames: usize, sr: f32, bpm: f32, beat0: f64, running: bool, trig: u32, level: f32) {
        let dt = frames as f32 / sr.max(1.0);
        let bps = bpm.max(1.0) / 60.0;
        for i in 0..2 {
            let l = self.cfg.lfo[i];
            if l.beats > 0.0 {
                if running {
                    self.lfo_ph[i] = (beat0 / l.beats as f64).rem_euclid(1.0) as f32;
                } else {
                    self.lfo_ph[i] = (self.lfo_ph[i] + dt * bps / l.beats).rem_euclid(1.0);
                }
            } else {
                self.lfo_ph[i] = (self.lfo_ph[i] + dt * l.hz).rem_euclid(1.0);
            }
            self.out[i] = Mods::shape(l.shape, self.lfo_ph[i]);
        }
        let r = self.cfg.rnd;
        let rate = if r.beats > 0.0 { bps / r.beats } else { r.hz };
        self.rnd_ph += dt * rate;
        let mut guard = 0;
        while self.rnd_ph >= 1.0 && guard < 4 {
            self.rnd_ph -= 1.0;
            self.rnd_tgt = self.rand01();
            guard += 1;
        }
        self.rnd_ph = self.rnd_ph.fract();
        let k = 1.0 - r.slew.clamp(0.0, 1.0) * 0.98;
        let k = if r.slew > 0.0 { 1.0 - (1.0 - k).powf(dt * 200.0) } else { 1.0 };
        self.rnd_val += (self.rnd_tgt - self.rnd_val) * k.clamp(0.0, 1.0);
        self.out[2] = self.rnd_val;

        let e = self.cfg.env;
        if trig != self.last_trig {
            self.last_trig = trig;
            self.env_stage = 1;
        }
        match self.env_stage {
            1 => {
                let a = e.attack_ms * 0.001;
                if a <= dt {
                    self.env_val = 1.0;
                    self.env_stage = 2;
                } else {
                    self.env_val += dt / a;
                    if self.env_val >= 1.0 {
                        self.env_val = 1.0;
                        self.env_stage = 2;
                    }
                }
            }
            2 => {
                let tau = (e.decay_ms * 0.001 / 3.0).max(0.0005);
                self.env_val *= (-dt / tau).exp();
                if self.env_val < 1e-4 {
                    self.env_val = 0.0;
                    self.env_stage = 0;
                }
            }
            _ => {}
        }
        self.out[3] = self.env_val;

        let lv = if level.is_finite() { level.clamp(0.0, 1.0) } else { 0.0 };
        if lv > self.fol_val {
            self.fol_val = lv;
        } else {
            let tau = (self.cfg.fol.smooth_ms * 0.001).max(0.001);
            self.fol_val = lv + (self.fol_val - lv) * (-dt / tau).exp();
        }
        self.out[4] = self.fol_val;
    }
}

impl Default for Mods {
    fn default() -> Self {
        Mods::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn run(m: &mut Mods, secs: f32, bpm: f32) -> Vec<[f32; N_BUILTIN]> {
        let n = (secs * SR / 256.0) as usize;
        let mut beat = 0.0f64;
        let mut v = Vec::new();
        for _ in 0..n {
            m.tick(256, SR, bpm, beat, true, 0, 0.0);
            beat += 256.0 / SR as f64 * bpm as f64 / 60.0;
            v.push(m.out);
        }
        v
    }

    #[test]
    fn a_free_lfo_runs_at_its_rate_and_stays_in_range() {
        let mut m = Mods::new();
        m.cfg.lfo[0] = Lfo { shape: 0, hz: 2.0, beats: 0.0 };
        let v = run(&mut m, 2.0, 120.0);
        assert!(v.iter().all(|o| (0.0..=1.0).contains(&o[0])));
        // Count rising crossings of 0.5: 2 Hz for 2 s is four cycles.
        let up = v.windows(2).filter(|w| w[0][0] < 0.5 && w[1][0] >= 0.5).count();
        assert!((3..=5).contains(&up), "{up} cycles");
        for shape in 0..4u8 {
            let mut m = Mods::new();
            m.cfg.lfo[0] = Lfo { shape, hz: 3.0, beats: 0.0 };
            let v = run(&mut m, 1.0, 120.0);
            let (lo, hi) = v.iter().fold((1.0f32, 0.0f32), |a, o| (a.0.min(o[0]), a.1.max(o[0])));
            assert!(lo < 0.1 && hi > 0.9, "shape {shape} spans 0..1: {lo} {hi}");
        }
    }

    #[test]
    fn a_synced_lfo_follows_the_beat_and_the_tempo() {
        let mut m = Mods::new();
        m.cfg.lfo[1] = Lfo { shape: 2, hz: 1.0, beats: 4.0 }; // a saw over four beats
        m.tick(256, SR, 90.0, 0.0, true, 0, 0.0);
        assert!(m.out[1] < 0.01);
        m.tick(256, SR, 90.0, 2.0, true, 0, 0.0);
        assert!((m.out[1] - 0.5).abs() < 1e-4, "half way through the cycle: {}", m.out[1]);
        m.tick(256, SR, 200.0, 3.0, true, 0, 0.0);
        assert!((m.out[1] - 0.75).abs() < 1e-4, "the phase is the beat, not the tempo");
        // Stopped: it keeps going at the tempo.
        let before = m.out[1];
        for _ in 0..100 {
            m.tick(256, SR, 120.0, 3.0, false, 0, 0.0);
        }
        assert!((m.out[1] - before).abs() > 0.01);
    }

    #[test]
    fn random_holds_between_steps_and_slew_glides() {
        let mut m = Mods::new();
        m.cfg.rnd = Rand { hz: 4.0, beats: 0.0, slew: 0.0 };
        let v = run(&mut m, 2.0, 120.0);
        let changes = v.windows(2).filter(|w| w[0][2] != w[1][2]).count();
        assert!((6..=10).contains(&changes), "4 Hz for 2 s: about 8 steps, got {changes}");
        assert!(v.iter().all(|o| (0.0..=1.0).contains(&o[2])));
        let mut a = Mods::new();
        a.cfg.rnd = Rand { hz: 4.0, beats: 0.0, slew: 0.0 };
        let mut b = Mods::new();
        b.cfg.rnd = Rand { hz: 4.0, beats: 0.0, slew: 0.9 };
        let (va, vb) = (run(&mut a, 2.0, 120.0), run(&mut b, 2.0, 120.0));
        let jump = |v: &Vec<[f32; N_BUILTIN]>| v.windows(2).map(|w| (w[1][2] - w[0][2]).abs()).fold(0.0f32, f32::max);
        assert!(jump(&vb) < jump(&va) * 0.6, "slew softens the steps: {} vs {}", jump(&vb), jump(&va));
        // The same seed gives the same line.
        let mut c = Mods::new();
        c.cfg.rnd = Rand { hz: 4.0, beats: 0.0, slew: 0.0 };
        assert_eq!(run(&mut c, 2.0, 120.0), va);
    }

    #[test]
    fn env_fires_on_a_trigger_rises_and_decays() {
        let mut m = Mods::new();
        m.cfg.env = Env { src: 0, attack_ms: 20.0, decay_ms: 200.0 };
        for _ in 0..10 {
            m.tick(256, SR, 120.0, 0.0, true, 0, 0.0);
        }
        assert_eq!(m.out[3], 0.0, "idle until fired");
        m.tick(256, SR, 120.0, 0.0, true, 1, 0.0);
        let first = m.out[3];
        assert!(first > 0.0 && first < 1.0, "rising: {first}");
        let mut peak = first;
        for _ in 0..30 {
            m.tick(256, SR, 120.0, 0.0, true, 1, 0.0);
            peak = peak.max(m.out[3]);
        }
        assert!(peak > 0.99, "reaches the top: {peak}");
        for _ in 0..400 {
            m.tick(256, SR, 120.0, 0.0, true, 1, 0.0);
        }
        assert_eq!(m.out[3], 0.0, "and dies away");
        m.tick(256, SR, 120.0, 0.0, true, 2, 0.0);
        assert!(m.out[3] > 0.0, "fires again");
    }

    #[test]
    fn follow_rises_at_once_and_falls_slowly() {
        let mut m = Mods::new();
        m.cfg.fol = Follow { src: 0, smooth_ms: 100.0 };
        m.tick(256, SR, 120.0, 0.0, true, 0, 0.8);
        assert!((m.out[4] - 0.8).abs() < 1e-5);
        m.tick(256, SR, 120.0, 0.0, true, 0, 0.0);
        assert!(m.out[4] > 0.6 && m.out[4] < 0.8, "falls slowly: {}", m.out[4]);
        for _ in 0..200 {
            m.tick(256, SR, 120.0, 0.0, true, 0, 0.0);
        }
        assert!(m.out[4] < 0.01);
        m.tick(256, SR, 120.0, 0.0, true, 0, f32::NAN);
        assert!(m.out[4].is_finite());
    }

    #[test]
    fn route_amounts_swing_for_lfos_and_push_for_the_rest() {
        assert_eq!(amount(0, 0.5, 1.0), 0.0);
        assert_eq!(amount(0, 1.0, 0.5), 0.5);
        assert_eq!(amount(2, 0.0, 1.0), -1.0);
        assert_eq!(amount(3, 0.5, 1.0), 0.5);
        assert_eq!(amount(3, 0.5, -1.0), -0.5);
        assert_eq!(amount(5, 1.0, 0.25), 0.25);
    }

    #[test]
    fn setups_round_trip_and_sanitize_bad_values() {
        let mut s = ModSetup::default();
        s.routes.push(Route { src: ModSrc::Lfo1, dst: ModDst::Fx { t: 2, slot: 1, param: 0 }, depth: 0.4 });
        s.routes.push(Route { src: ModSrc::App("Pam's Workout: Ch 3".into()), dst: ModDst::Input("Plaits: Harmonics".into()), depth: -0.5 });
        let j = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<ModSetup>(&j).unwrap(), s);
        let mut bad = s.clone();
        bad.routes.push(Route { src: ModSrc::Env, dst: ModDst::Vol(40), depth: 9.0 });
        bad.routes.push(Route { src: ModSrc::Env, dst: ModDst::Fx { t: 0, slot: 9, param: 0 }, depth: f32::NAN });
        bad.routes.push(Route { src: ModSrc::Env, dst: ModDst::Pan(1), depth: 7.0 });
        bad.cfg.lfo[0].hz = f32::NAN;
        bad.cfg.env.src = 200;
        bad.sanitize();
        assert_eq!(bad.routes.len(), 3, "out of range targets are dropped");
        assert_eq!(bad.routes[2].depth, 1.0);
        assert_eq!(bad.cfg.lfo[0].hz, 1.0);
        assert_eq!(bad.cfg.env.src as usize, TRACKS - 1);
        let many = ModSetup { cfg: ModCfg::default(), routes: (0..80).map(|_| Route { src: ModSrc::Lfo1, dst: ModDst::Vol(0), depth: 0.1 }).collect() };
        let mut many = many;
        many.sanitize();
        assert_eq!(many.routes.len(), MAX_ROUTES);
    }
}
