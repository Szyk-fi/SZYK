//! Foundry's state: eight lanes (a source, its sound and two rhythms), the conductor, the space, and the kits.
//!
//! The UI owns a `Model` and edits it; once a frame it is written into `Shared`, a flat array of atomics the audio
//! thread reads back into its own `Model` once a block (`decode`). No lock, no allocation on either side.

use super::gen::{Gen, M_CHANCE, M_EUCLID, M_TEXTURE};
use super::sources::*;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};

pub const NL: usize = 8;
pub const NSCENES: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Lane {
    pub src: u8,
    /// Semitones from the source's own pitch, -24..24.
    pub pitch: f32,
    pub mat: f32,
    pub size: f32,
    pub damp: f32,
    pub grit: f32,
    pub level: f32,
    pub pan: f32,
    pub send: f32,
    pub reso: f32,
    pub mute: bool,
    pub solo: bool,
    pub mode: u8,
    /// TEXTURE: strikes per second (0..1 maps to 0.5..80), pitch and place scatter, swell with the lane's cycle.
    pub rate: f32,
    pub scatter: f32,
    pub swell: f32,
    pub a: Gen,
    pub b: Gen,
    /// Hits played in on the pads (bit per step).
    pub rec: u32,
    pub rec_acc: u32,
}

impl Default for Lane {
    fn default() -> Lane {
        Lane { src: 0, pitch: 0.0, mat: 0.5, size: 0.5, damp: 0.3, grit: 0.2, level: 0.7, pan: 0.0, send: 0.2, reso: 0.0, mute: false, solo: false, mode: M_EUCLID, rate: 0.4, scatter: 0.3, swell: 0.3, a: Gen::default(), b: Gen::default(), rec: 0, rec_acc: 0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Model {
    pub lanes: [Lane; NL],
    pub density: f32,
    pub chaos: f32,
    pub tension: f32,
    /// The reverb's return.
    pub space: f32,
    /// 0..1 = 50 % to 70 % (the clock's swing 0..0.4 of a step).
    pub swing: f32,
    pub morph: f32,
    pub room: f32,
    pub decay: f32,
    pub tone: f32,
    /// The resonator's root, semitones from A2 (110 Hz).
    pub reso_pitch: f32,
    pub reso_fb: f32,
    pub master: f32,
    pub seed: u32,
    pub tempo: f32,
}

impl Default for Model {
    fn default() -> Model {
        kit(0)
    }
}

/// strikes per second of a TEXTURE lane
pub fn tex_rate(r: f32) -> f32 {
    0.5 * 2f32.powf(r.clamp(0.0, 1.0) * 7.3)
}

pub fn decay_secs(d: f32) -> f32 {
    0.3 * 2f32.powf(d.clamp(0.0, 1.0) * 5.0)
}

// ------------------------------------------------------------------------------------------------ the atomics

const LS: usize = 34;
const G0: usize = NL * LS;
pub const NP: usize = G0 + 16;

fn put_gen(v: &mut [u32], at: usize, g: &Gen) {
    let f = [g.steps as f32, g.hits as f32, g.rot as f32, g.chance, g.accent, g.ratchet, g.nudge, g.human];
    for (i, x) in f.iter().enumerate() {
        v[at + i] = x.to_bits();
    }
}

fn get_gen(v: &[u32], at: usize) -> Gen {
    let f = |i: usize| f32::from_bits(v[at + i]);
    Gen { steps: f(0) as u8, hits: f(1) as u8, rot: f(2) as u8, chance: f(3), accent: f(4), ratchet: f(5), nudge: f(6), human: f(7) }.sane()
}

pub fn encode(m: &Model, v: &mut [u32; NP]) {
    for (l, ln) in m.lanes.iter().enumerate() {
        let b = l * LS;
        let f = [ln.src as f32, ln.pitch, ln.mat, ln.size, ln.damp, ln.grit, ln.level, ln.pan, ln.send, ln.reso, ln.mute as u8 as f32, ln.solo as u8 as f32, ln.mode as f32, ln.rate, ln.scatter, ln.swell];
        for (i, x) in f.iter().enumerate() {
            v[b + i] = x.to_bits();
        }
        v[b + 16] = ln.rec;
        v[b + 17] = ln.rec_acc;
        put_gen(v, b + 18, &ln.a);
        put_gen(v, b + 26, &ln.b);
    }
    let g = [m.density, m.chaos, m.tension, m.space, m.swing, m.morph, m.room, m.decay, m.tone, m.reso_pitch, m.reso_fb, m.master, 0.0, m.tempo];
    for (i, x) in g.iter().enumerate() {
        v[G0 + i] = x.to_bits();
    }
    v[G0 + 12] = m.seed;
}

pub fn decode(v: &[u32; NP]) -> Model {
    let f = |i: usize| {
        let x = f32::from_bits(v[i]);
        if x.is_finite() {
            x
        } else {
            0.0
        }
    };
    let lanes = std::array::from_fn(|l| {
        let b = l * LS;
        Lane {
            src: (f(b) as usize).min(NSRC - 1) as u8,
            pitch: f(b + 1).clamp(-24.0, 24.0),
            mat: f(b + 2).clamp(0.0, 1.0),
            size: f(b + 3).clamp(0.0, 1.0),
            damp: f(b + 4).clamp(0.0, 1.0),
            grit: f(b + 5).clamp(0.0, 1.0),
            level: f(b + 6).clamp(0.0, 1.0),
            pan: f(b + 7).clamp(-1.0, 1.0),
            send: f(b + 8).clamp(0.0, 1.0),
            reso: f(b + 9).clamp(0.0, 1.0),
            mute: f(b + 10) > 0.5,
            solo: f(b + 11) > 0.5,
            mode: (f(b + 12) as u8).min(M_TEXTURE),
            rate: f(b + 13).clamp(0.0, 1.0),
            scatter: f(b + 14).clamp(0.0, 1.0),
            swell: f(b + 15).clamp(0.0, 1.0),
            rec: v[b + 16],
            rec_acc: v[b + 17],
            a: get_gen(v, b + 18),
            b: get_gen(v, b + 26),
        }
    });
    let u = |i: usize| f(G0 + i).clamp(0.0, 1.0);
    Model {
        lanes,
        density: u(0),
        chaos: u(1),
        tension: u(2),
        space: u(3),
        swing: u(4),
        morph: u(5),
        room: u(6),
        decay: u(7),
        tone: u(8),
        reso_pitch: f(G0 + 9).clamp(-24.0, 24.0),
        reso_fb: u(10),
        master: u(11),
        seed: v[G0 + 12],
        tempo: f(G0 + 13).clamp(20.0, 300.0),
    }
}

fn f32a(x: f32) -> AtomicU32 {
    AtomicU32::new(x.to_bits())
}

/// What the UI and the audio thread share.
pub struct Shared {
    pub p: Box<[AtomicU32]>,
    /// Pad strikes: a counter per lane, the strike's velocity, and whether the pad is held and how hard (a roll).
    pub trig: [AtomicU32; NL],
    pub trig_vel: [AtomicU32; NL],
    pub held: [AtomicBool; NL],
    pub press: [AtomicU32; NL],
    /// Published by the audio thread: each lane's step count (u64::MAX before the first), the clock's place within
    /// the step (0..1), each lane's level and how many strikes it has made.
    pub pos: [AtomicU64; NL],
    pub phase: AtomicU32,
    pub meter: [AtomicU32; NL],
    pub flash: [AtomicU32; NL],
    pub peak: AtomicU32,
    /// The conductor as heard (the macros plus their modulation inputs).
    pub cond: [AtomicU32; 3],
    /// The lane a keyboard plays chromatically (notes from 48 up).
    pub sel: AtomicU32,
}

impl Default for Shared {
    fn default() -> Shared {
        Shared::new()
    }
}

impl Shared {
    pub fn new() -> Shared {
        let s = Shared {
            p: (0..NP).map(|_| AtomicU32::new(0)).collect(),
            trig: std::array::from_fn(|_| AtomicU32::new(0)),
            trig_vel: std::array::from_fn(|_| f32a(0.0)),
            held: std::array::from_fn(|_| AtomicBool::new(false)),
            press: std::array::from_fn(|_| f32a(0.0)),
            pos: std::array::from_fn(|_| AtomicU64::new(u64::MAX)),
            phase: f32a(0.0),
            meter: std::array::from_fn(|_| f32a(0.0)),
            flash: std::array::from_fn(|_| AtomicU32::new(0)),
            peak: f32a(0.0),
            cond: std::array::from_fn(|_| f32a(0.0)),
            sel: AtomicU32::new(0),
        };
        s.publish(&Model::default());
        s
    }
    pub fn publish(&self, m: &Model) {
        let mut v = [0u32; NP];
        encode(m, &mut v);
        for (a, x) in self.p.iter().zip(v.iter()) {
            a.store(*x, Relaxed);
        }
    }
    pub fn read(&self) -> Model {
        let mut v = [0u32; NP];
        for (x, a) in v.iter_mut().zip(self.p.iter()) {
            *x = a.load(Relaxed);
        }
        decode(&v)
    }
    pub fn f(&self, a: &AtomicU32) -> f32 {
        f32::from_bits(a.load(Relaxed))
    }
    pub fn set(a: &AtomicU32, x: f32) {
        a.store(x.to_bits(), Relaxed);
    }
}

// ------------------------------------------------------------------------------------------------ the kits

pub const KITS: [&str; 10] = ["FOUNDRY", "GLASS RAIN", "GEIGER", "TEMPLE", "PAPER LUNGS", "SCRAP YARD", "SPRING TIDE", "DATA ROT", "SLOW BELLS", "STICK SLIP"];

/// A lane: source, pitch, the four macros, then mode, steps, hits, rotation, chance. B starts as A with two more
/// hits turned by one, so MORPH has somewhere to go.
#[allow(clippy::too_many_arguments)]
fn l(src: usize, pitch: f32, mat: f32, size: f32, damp: f32, grit: f32, mode: u8, steps: u8, hits: u8, rot: u8, chance: f32) -> Lane {
    let a = Gen { steps, hits, rot, chance, ..Gen::default() }.sane();
    let b = Gen { hits: (hits + 2).min(steps), rot: (rot + 1) % steps.max(1), ..a }.sane();
    Lane { src: src as u8, pitch, mat, size, damp, grit, mode, a, b, ..Lane::default() }
}

fn tex(src: usize, pitch: f32, mat: f32, size: f32, damp: f32, grit: f32, rate: f32, scatter: f32, swell: f32) -> Lane {
    Lane { mode: M_TEXTURE, rate, scatter, swell, level: 0.45, send: 0.5, ..l(src, pitch, mat, size, damp, grit, M_TEXTURE, 16, 0, 0, 1.0) }
}

const E: u8 = M_EUCLID;
const C: u8 = M_CHANCE;

/// Kit `k` (wraps). Every kit is a whole piece: eight lanes, the conductor, the space and a tempo. None of them has
/// been listened to; they are starting points reasoned from the parts.
pub fn kit(k: usize) -> Model {
    let base = Model {
        lanes: [Lane::default(); NL],
        density: 0.5,
        chaos: 0.2,
        tension: 0.3,
        space: 0.3,
        swing: 0.0,
        morph: 0.0,
        room: 0.5,
        decay: 0.45,
        tone: 0.5,
        reso_pitch: 0.0,
        reso_fb: 0.5,
        master: 0.8,
        seed: 1 + k as u32 * 101,
        tempo: 112.0,
    };
    let (lanes, tune): ([Lane; NL], fn(&mut Model)) = match k % KITS.len() {
        0 => (
            [
                l(S_THUMP, 0.0, 0.3, 0.45, 0.4, 0.2, E, 16, 4, 0, 1.0),
                l(S_GLITCH, 0.0, 0.6, 0.3, 0.2, 0.5, E, 16, 2, 4, 1.0),
                l(S_METAL, 0.0, 0.4, 0.2, 0.6, 0.2, E, 16, 7, 1, 0.8),
                l(S_DUST, 0.0, 0.5, 0.2, 0.5, 0.6, C, 16, 0, 0, 0.35),
                l(S_BAR, 5.0, 0.6, 0.4, 0.2, 0.2, E, 12, 5, 0, 0.9),
                l(S_STRING, -5.0, 0.1, 0.5, 0.3, 0.5, E, 7, 3, 0, 1.0),
                l(S_FRICTION, 0.0, 0.85, 0.3, 0.3, 0.4, E, 10, 3, 2, 0.9),
                tex(S_BOWL, -12.0, 0.9, 0.7, 0.2, 0.2, 0.25, 0.2, 0.5),
            ],
            |_| {},
        ),
        1 => (
            [
                l(S_BOWL, 12.0, 1.0, 0.2, 0.1, 0.3, C, 16, 0, 0, 0.3),
                l(S_BAR, 19.0, 0.95, 0.1, 0.2, 0.4, E, 13, 5, 0, 0.8),
                tex(S_DUST, 12.0, 0.7, 0.1, 0.6, 0.8, 0.55, 0.6, 0.4),
                l(S_PLATE, 7.0, 0.9, 0.3, 0.2, 0.2, E, 11, 3, 2, 1.0),
                l(S_SKIN, 0.0, 0.7, 0.2, 0.5, 0.1, E, 16, 3, 0, 1.0),
                l(S_METAL, 12.0, 0.2, 0.1, 0.4, 0.1, C, 16, 0, 0, 0.2),
                l(S_STRING, 7.0, 0.4, 0.2, 0.2, 0.3, E, 9, 2, 0, 1.0),
                tex(S_BOWL, 0.0, 1.0, 0.9, 0.0, 0.2, 0.15, 0.4, 0.7),
            ],
            |m| {
                m.space = 0.55;
                m.decay = 0.7;
                m.tempo = 96.0;
                m.tone = 0.8;
            },
        ),
        2 => (
            [
                l(S_THUMP, -3.0, 0.5, 0.3, 0.6, 0.1, E, 16, 3, 0, 1.0),
                l(S_DUST, 0.0, 0.2, 0.05, 0.9, 1.0, C, 16, 0, 0, 0.55),
                l(S_DUST, 12.0, 0.6, 0.15, 0.6, 0.9, C, 12, 0, 0, 0.45),
                tex(S_DUST, -12.0, 0.4, 0.3, 0.4, 1.0, 0.6, 0.3, 0.6),
                l(S_GLITCH, 5.0, 0.55, 0.1, 0.1, 0.8, C, 16, 0, 0, 0.2),
                l(S_SKIN, -5.0, 0.3, 0.3, 0.5, 0.3, E, 7, 2, 0, 1.0),
                l(S_METAL, 7.0, 0.8, 0.05, 0.8, 0.6, C, 16, 0, 0, 0.25),
                tex(S_FRICTION, 0.0, 0.1, 0.5, 0.3, 0.3, 0.2, 0.2, 0.8),
            ],
            |m| {
                m.chaos = 0.5;
                m.tempo = 124.0;
            },
        ),
        3 => (
            [
                l(S_BOWL, -12.0, 0.9, 0.8, 0.1, 0.2, E, 5, 2, 0, 1.0),
                l(S_PLATE, 0.0, 0.8, 0.6, 0.3, 0.3, E, 7, 3, 0, 1.0),
                l(S_SKIN, -7.0, 0.5, 0.6, 0.4, 0.2, E, 9, 4, 1, 1.0),
                l(S_METAL, -5.0, 0.6, 0.5, 0.3, 0.3, E, 11, 5, 3, 0.9),
                l(S_BAR, 7.0, 0.9, 0.3, 0.2, 0.1, E, 13, 6, 0, 0.9),
                l(S_THUMP, 0.0, 0.2, 0.7, 0.3, 0.1, E, 16, 2, 0, 1.0),
                l(S_SPRING, 0.0, 0.2, 0.5, 0.3, 0.3, E, 15, 2, 7, 1.0),
                tex(S_BOWL, -24.0, 1.0, 1.0, 0.0, 0.1, 0.1, 0.1, 0.8),
            ],
            |m| {
                m.tempo = 84.0;
                m.space = 0.45;
                m.reso_fb = 0.8;
                m.reso_pitch = -5.0;
                for l in m.lanes.iter_mut() {
                    l.reso = 0.25;
                }
            },
        ),
        4 => (
            [
                l(S_FRICTION, 0.0, 0.1, 0.3, 0.4, 0.3, E, 16, 3, 0, 1.0),
                l(S_STRING, 0.0, 0.5, 0.4, 0.3, 0.8, E, 12, 5, 1, 0.9),
                l(S_STRING, 7.0, 0.5, 0.2, 0.4, 0.9, E, 7, 3, 2, 1.0),
                l(S_GLITCH, 0.0, 0.3, 0.05, 0.4, 0.3, C, 16, 0, 0, 0.3),
                l(S_THUMP, 3.0, 0.2, 0.3, 0.5, 0.0, E, 16, 4, 0, 1.0),
                tex(S_FRICTION, 5.0, 0.2, 0.6, 0.3, 0.5, 0.3, 0.5, 0.6),
                l(S_FRICTION, -5.0, 0.5, 0.2, 0.3, 0.6, E, 9, 4, 0, 0.8),
                l(S_DUST, 0.0, 0.3, 0.1, 0.5, 0.5, C, 16, 0, 0, 0.25),
            ],
            |m| {
                m.tempo = 100.0;
                m.swing = 0.5;
            },
        ),
        5 => (
            [
                l(S_METAL, -7.0, 0.7, 0.6, 0.3, 0.6, E, 16, 3, 0, 1.0),
                l(S_SPRING, 0.0, 0.8, 0.3, 0.3, 0.7, E, 16, 5, 2, 0.9),
                l(S_SPRING, 7.0, 0.9, 0.1, 0.5, 0.9, E, 12, 5, 0, 0.8),
                l(S_PLATE, 0.0, 0.0, 0.4, 0.5, 0.4, E, 10, 3, 0, 1.0),
                l(S_FRICTION, 0.0, 0.5, 0.4, 0.3, 0.7, E, 16, 2, 6, 1.0),
                l(S_THUMP, -2.0, 0.6, 0.4, 0.3, 0.6, E, 16, 4, 0, 1.0),
                l(S_BAR, -12.0, 0.2, 0.6, 0.4, 0.5, E, 7, 2, 0, 1.0),
                l(S_GLITCH, 0.0, 0.8, 0.2, 0.3, 0.6, C, 16, 0, 0, 0.3),
            ],
            |m| {
                m.tension = 0.6;
                m.tempo = 132.0;
            },
        ),
        6 => (
            [
                l(S_THUMP, -5.0, 0.4, 0.6, 0.3, 0.2, E, 16, 4, 0, 1.0),
                l(S_SPRING, 0.0, 0.1, 0.6, 0.2, 0.4, E, 16, 3, 2, 1.0),
                l(S_SPRING, 5.0, 0.3, 0.3, 0.3, 0.6, E, 11, 4, 0, 0.9),
                tex(S_SPRING, 0.0, 0.2, 0.8, 0.1, 0.5, 0.3, 0.3, 0.7),
                l(S_SKIN, 0.0, 0.4, 0.4, 0.4, 0.2, E, 8, 3, 1, 1.0),
                l(S_DUST, 7.0, 0.4, 0.2, 0.5, 0.6, C, 16, 0, 0, 0.3),
                l(S_STRING, -12.0, 0.2, 0.7, 0.2, 0.4, E, 13, 3, 0, 1.0),
                tex(S_BOWL, -5.0, 0.8, 0.8, 0.1, 0.2, 0.12, 0.3, 0.9),
            ],
            |m| {
                m.space = 0.5;
                m.decay = 0.65;
                m.tempo = 90.0;
            },
        ),
        7 => (
            [
                l(S_GLITCH, 0.0, 0.1, 0.2, 0.5, 0.9, E, 16, 5, 0, 1.0),
                l(S_GLITCH, 12.0, 0.6, 0.05, 0.9, 1.0, C, 16, 0, 0, 0.45),
                l(S_GLITCH, -12.0, 0.9, 0.3, 0.3, 0.7, E, 12, 4, 3, 0.9),
                l(S_THUMP, 0.0, 0.9, 0.2, 0.6, 0.9, E, 16, 4, 0, 1.0),
                l(S_DUST, 0.0, 0.9, 0.05, 0.9, 1.0, C, 16, 0, 0, 0.4),
                l(S_METAL, 5.0, 0.9, 0.05, 0.8, 1.0, E, 9, 4, 0, 0.8),
                tex(S_GLITCH, 0.0, 0.6, 0.1, 0.2, 0.9, 0.5, 0.8, 0.5),
                l(S_STRING, 0.0, 0.8, 0.2, 0.5, 1.0, E, 5, 2, 0, 1.0),
            ],
            |m| {
                m.chaos = 0.6;
                m.tension = 0.6;
                m.tempo = 140.0;
                m.space = 0.15;
            },
        ),
        8 => (
            [
                tex(S_BOWL, -12.0, 1.0, 0.9, 0.0, 0.2, 0.1, 0.2, 0.8),
                tex(S_BAR, 7.0, 1.0, 0.6, 0.1, 0.3, 0.2, 0.5, 0.6),
                tex(S_STRING, 0.0, 0.1, 0.9, 0.1, 0.3, 0.15, 0.3, 0.7),
                l(S_BOWL, 0.0, 1.0, 0.7, 0.1, 0.2, E, 23, 3, 0, 1.0),
                l(S_PLATE, -5.0, 1.0, 0.8, 0.1, 0.2, E, 29, 3, 5, 1.0),
                l(S_THUMP, -7.0, 0.1, 1.0, 0.2, 0.0, E, 32, 2, 0, 1.0),
                tex(S_FRICTION, 0.0, 0.05, 0.9, 0.2, 0.2, 0.1, 0.3, 0.9),
                l(S_SKIN, -12.0, 0.6, 0.9, 0.1, 0.1, E, 19, 2, 0, 1.0),
            ],
            |m| {
                m.tempo = 70.0;
                m.space = 0.6;
                m.decay = 0.85;
                m.density = 0.4;
                m.chaos = 0.3;
            },
        ),
        _ => (
            [
                l(S_FRICTION, 0.0, 0.8, 0.5, 0.3, 0.2, E, 16, 4, 0, 1.0),
                l(S_FRICTION, 7.0, 0.9, 0.3, 0.4, 0.6, E, 12, 5, 1, 0.9),
                l(S_FRICTION, -7.0, 1.0, 0.7, 0.2, 0.4, E, 9, 3, 0, 1.0),
                l(S_FRICTION, 12.0, 0.7, 0.2, 0.3, 0.8, C, 16, 0, 0, 0.3),
                l(S_THUMP, 0.0, 0.3, 0.4, 0.4, 0.2, E, 16, 3, 0, 1.0),
                l(S_PLATE, 0.0, 0.1, 0.5, 0.4, 0.3, E, 7, 2, 0, 1.0),
                tex(S_FRICTION, 0.0, 0.5, 0.5, 0.3, 0.5, 0.25, 0.4, 0.5),
                l(S_SPRING, 0.0, 0.7, 0.2, 0.4, 0.5, E, 11, 2, 4, 1.0),
            ],
            |m| {
                m.tempo = 104.0;
                m.chaos = 0.35;
            },
        ),
    };
    let mut m = Model { lanes, ..base };
    // spread the lanes a little across the field
    for (i, ln) in m.lanes.iter_mut().enumerate() {
        if ln.pan == 0.0 {
            ln.pan = [0.0, -0.3, 0.3, -0.5, 0.5, -0.15, 0.15, 0.0][i];
        }
    }
    tune(&mut m);
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_survives_the_atomics() {
        for k in 0..KITS.len() {
            let mut m = kit(k);
            m.lanes[3].rec = 0b1011;
            m.lanes[3].rec_acc = 0b10;
            m.lanes[2].mute = true;
            let mut v = [0u32; NP];
            encode(&m, &mut v);
            assert_eq!(decode(&v), m, "kit {k}");
        }
    }

    #[test]
    fn the_kits_are_different_and_name_every_lane() {
        assert!(KITS.len() >= 8);
        for i in 0..KITS.len() {
            for j in i + 1..KITS.len() {
                assert_ne!(kit(i), kit(j));
            }
            let m = kit(i);
            let srcs: std::collections::HashSet<u8> = m.lanes.iter().map(|l| l.src).collect();
            assert!(srcs.len() >= 2 || i == 9, "kit {i} uses more than one source");
        }
    }
}
