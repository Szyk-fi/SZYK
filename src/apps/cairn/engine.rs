//! Cairn's audio: everything the audio thread does, and the shared store it reads.
//!
//! Real-time rules: `Shared` is built on the UI thread and holds only atomics; the audio thread reads them and never
//! locks, allocates or frees (the `Engine` and its room are built before the first block). A project is copied into
//! `Shared` with `publish` (cell by cell, so an edit is heard on the next step and a half-written project can not be
//! heard half-way: each cell is one 64-bit atomic).
//!
//! What plays what (all of it reused, nothing new in the way of synthesis except the small poly voice):
//! * BEAT and PERC: the Analog Drums voices (`analog_drums::dsp::Voice` and `kits::recipe`), eight of them.
//! * BASS: the Acid Lab bass voice (`acidlab::dsp::Bass`: oscillator, ladder filter, envelopes).
//! * CHORD, LEAD, PLUCK: a six-voice poly built from Acid Lab's oscillator and ladder filter (`Poly`, below).
//! * SPACE: the shared small room (`szyk_kit::Room`). Limiter: Acid Lab's.

use super::model::*;
use crate::apps::acidlab::dsp as acid;
use crate::apps::analog_drums::{dsp as drum, kits};
use crate::apps::szyk_kit::Room;
use crate::clock::{Snap, StepFollower};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, AtomicU8, Ordering::Relaxed};

pub const MAXB: usize = 256;
const HITS: usize = 64;
/// The drum voice (an Analog Drums voice number) of each lane of BEAT and PERC.
pub const DRUM_VOICE: [[usize; LANES]; 2] = [[0, 1, 7, 6], [8, 2, 5, 9]];
pub const SOUND_NAMES: [[&str; SOUND_COUNT]; 4] = [["ROUND", "ACID", "SUB", "GROWL"], ["SOFT", "KEYS", "GLASS", "SWELL"], ["BRIGHT", "ROUND", "REED", "AIRY"], ["PLUCK", "PING", "WOOD", "BLIP"]];
pub fn sound_name(track: usize, sound: u8) -> &'static str {
    SOUND_NAMES[track.saturating_sub(2).min(3)][(sound as usize).min(SOUND_COUNT - 1)]
}

/// A plain atomic float.
pub struct Af(AtomicU32);
impl Af {
    pub fn new(x: f32) -> Af {
        Af(AtomicU32::new(x.to_bits()))
    }
    pub fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Relaxed))
    }
    pub fn set(&self, x: f32) {
        self.0.store(x.to_bits(), Relaxed)
    }
}

pub struct Shared {
    cells: Vec<AtomicU64>,
    pub steps: AtomicU8,
    pub root: AtomicU8,
    pub scale: AtomicU8,
    pub kit: AtomicU8,
    pub swing: Af,
    pub sounds: [AtomicU8; TRACKS],
    pub level: [Af; TRACKS],
    pub mute: [AtomicBool; TRACKS],
    pub solo: [AtomicBool; TRACKS],
    pub scene_mutes: [AtomicU8; SCENES],
    pub macros: [Af; 4],
    blocks: [AtomicU32; MAX_BLOCKS],
    pub block_n: AtomicU8,
    pub song_mode: AtomicBool,
    pub scene: AtomicU8,
    // what the audio thread reports
    /// The step inside the clip that played last (-1: stopped).
    pub pos: AtomicI32,
    /// The block that plays (-1: none, loop mode).
    pub pos_block: AtomicI32,
    /// Steps since the start of the song (or the loop).
    pub pos_song: AtomicI32,
    pub meters: [Af; TRACKS + 1],
    hits: [AtomicU32; HITS],
    hit_head: AtomicU32,
}

impl Shared {
    pub fn new() -> Shared {
        Shared {
            cells: (0..SCENES * TRACKS * MAX_STEPS).map(|_| AtomicU64::new(0)).collect(),
            steps: AtomicU8::new(32),
            root: AtomicU8::new(0),
            scale: AtomicU8::new(1),
            kit: AtomicU8::new(3),
            swing: Af::new(0.0),
            sounds: std::array::from_fn(|_| AtomicU8::new(0)),
            level: std::array::from_fn(|_| Af::new(0.8)),
            mute: std::array::from_fn(|_| AtomicBool::new(false)),
            solo: std::array::from_fn(|_| AtomicBool::new(false)),
            scene_mutes: std::array::from_fn(|_| AtomicU8::new(0)),
            macros: [Af::new(0.25), Af::new(0.0), Af::new(0.5), Af::new(0.8)],
            blocks: std::array::from_fn(|_| AtomicU32::new(0)),
            block_n: AtomicU8::new(0),
            song_mode: AtomicBool::new(false),
            scene: AtomicU8::new(0),
            pos: AtomicI32::new(-1),
            pos_block: AtomicI32::new(-1),
            pos_song: AtomicI32::new(-1),
            meters: std::array::from_fn(|_| Af::new(0.0)),
            hits: std::array::from_fn(|_| AtomicU32::new(0)),
            hit_head: AtomicU32::new(0),
        }
    }

    fn idx(scene: usize, track: usize, step: usize) -> usize {
        (scene.min(SCENES - 1) * TRACKS + track.min(TRACKS - 1)) * MAX_STEPS + step.min(MAX_STEPS - 1)
    }
    pub fn cell(&self, scene: usize, track: usize, step: usize) -> Cell {
        Cell::unpack(self.cells[Self::idx(scene, track, step)].load(Relaxed))
    }
    pub fn set_cell(&self, scene: usize, track: usize, step: usize, c: Cell) {
        self.cells[Self::idx(scene, track, step)].store(c.pack(), Relaxed);
    }
    pub fn block(&self, i: usize) -> Block {
        let x = self.blocks[i.min(MAX_BLOCKS - 1)].load(Relaxed);
        Block { scene: (x & 0xFF) as u8, repeats: ((x >> 8) & 0xFF) as u8, fill: x >> 16 & 1 == 1, riser: x >> 17 & 1 == 1, label: (x >> 24) as u8 }
    }
    pub fn set_block(&self, i: usize, b: Block) {
        let x = b.scene as u32 | (b.repeats as u32) << 8 | (b.fill as u32) << 16 | (b.riser as u32) << 17 | (b.label as u32) << 24;
        self.blocks[i.min(MAX_BLOCKS - 1)].store(x, Relaxed);
    }

    /// Copies everything but the clips (cheap: call it after any edit).
    pub fn publish_settings(&self, p: &Project) {
        self.steps.store(p.steps() as u8, Relaxed);
        self.root.store(p.root % 12, Relaxed);
        self.scale.store(p.scale, Relaxed);
        self.kit.store(p.kit, Relaxed);
        self.swing.set(p.swing());
        for t in 0..TRACKS {
            self.sounds[t].store(p.sounds[t], Relaxed);
            self.level[t].set(p.level[t]);
            self.mute[t].store(p.mute[t], Relaxed);
            self.solo[t].store(p.solo[t], Relaxed);
        }
        for s in 0..SCENES {
            self.scene_mutes[s].store(p.scene_mutes[s], Relaxed);
        }
        for m in 0..4 {
            self.macros[m].set(p.macros[m]);
        }
        self.block_n.store(p.blocks.len().min(MAX_BLOCKS) as u8, Relaxed);
        for (i, b) in p.blocks.iter().take(MAX_BLOCKS).enumerate() {
            self.set_block(i, *b);
        }
        self.song_mode.store(p.song_mode && !p.blocks.is_empty(), Relaxed);
        self.scene.store(p.scene, Relaxed);
    }
    /// Copies one clip.
    pub fn publish_clip(&self, p: &Project, scene: usize, track: usize) {
        let clip = p.clip(scene, track);
        for (i, c) in clip.cells.iter().enumerate() {
            self.set_cell(scene, track, i, *c);
        }
    }
    pub fn publish(&self, p: &Project) {
        for s in 0..SCENES {
            for t in 0..TRACKS {
                self.publish_clip(p, s, t);
            }
        }
        self.publish_settings(p);
    }

    /// A note played from the screen, heard at once. `value` is a lane (drums) or `degree + DEG_BIAS + 1`.
    pub fn hit(&self, track: usize, value: u8, vel: u8) {
        let code = 1 << 31 | (track as u32 & 7) << 16 | (value as u32) << 8 | vel.min(127) as u32;
        let h = self.hit_head.load(Relaxed);
        self.hits[(h as usize) % HITS].store(code, Relaxed);
        self.hit_head.store(h.wrapping_add(1), Relaxed);
    }
    fn take_hit(&self, tail: &mut u32) -> Option<(usize, u8, u8)> {
        let head = self.hit_head.load(Relaxed);
        if head.wrapping_sub(*tail) > HITS as u32 {
            *tail = head.wrapping_sub(HITS as u32);
        }
        if *tail == head {
            return None;
        }
        let code = self.hits[(*tail as usize) % HITS].load(Relaxed);
        *tail = tail.wrapping_add(1);
        (code >> 31 == 1).then(|| (((code >> 16) & 7) as usize, ((code >> 8) & 0xFF) as u8, (code & 0x7F) as u8))
    }
}

// ---------------------------------------------------------------- the poly voice

#[derive(Clone, Copy)]
pub(crate) struct Sound {
    square: bool,
    detune: f32,
    cutoff: f32,
    reso: f32,
    env_oct: f32,
    att: f32,
    dec: f32,
    sus: f32,
    rel: f32,
    gain: f32,
}

const fn snd(square: bool, detune: f32, cutoff: f32, reso: f32, env_oct: f32, att: f32, dec: f32, sus: f32, rel: f32, gain: f32) -> Sound {
    Sound { square, detune, cutoff, reso, env_oct, att, dec, sus, rel, gain }
}

/// Four sounds for each of CHORD, LEAD, PLUCK.
pub(crate) const SOUNDS: [[Sound; SOUND_COUNT]; 3] = [
    [snd(false, 9.0, 1500.0, 0.3, 0.6, 0.06, 0.6, 0.7, 0.5, 0.9), snd(true, 5.0, 1900.0, 0.4, 1.4, 0.004, 0.5, 0.35, 0.3, 0.8), snd(false, 14.0, 4200.0, 0.5, 1.0, 0.01, 0.8, 0.5, 0.7, 0.7), snd(false, 18.0, 900.0, 0.2, 1.8, 0.35, 1.2, 0.8, 1.2, 0.9)],
    [snd(false, 7.0, 3600.0, 0.8, 1.2, 0.008, 0.4, 0.6, 0.25, 0.8), snd(true, 4.0, 1600.0, 0.5, 0.8, 0.01, 0.3, 0.7, 0.2, 0.8), snd(true, 10.0, 2600.0, 1.4, 1.0, 0.02, 0.5, 0.5, 0.3, 0.7), snd(false, 12.0, 2200.0, 0.3, 0.5, 0.12, 0.8, 0.8, 0.8, 0.8)],
    [snd(false, 3.0, 2800.0, 0.9, 2.2, 0.002, 0.18, 0.0, 0.12, 0.9), snd(false, 0.0, 5200.0, 0.4, 1.2, 0.001, 0.5, 0.0, 0.4, 0.7), snd(true, 2.0, 1300.0, 1.0, 2.6, 0.002, 0.12, 0.0, 0.08, 1.0), snd(true, 0.0, 4200.0, 0.3, 0.6, 0.001, 0.07, 0.0, 0.05, 0.7)],
];

#[derive(Clone, Copy)]
struct PolyVoice {
    o1: acid::Osc,
    o2: acid::Osc,
    lad: acid::Ladder,
    hz: f32,
    vel: f32,
    /// 0 idle, 1 attack, 2 decay to sustain, 3 release
    stage: u8,
    env: f32,
    fenv: f32,
    steps_left: i32,
    /// Samples left for a note played from the screen (0: not one).
    hold: i32,
    age: u32,
}

impl PolyVoice {
    fn new() -> PolyVoice {
        PolyVoice { o1: acid::Osc::new(), o2: acid::Osc::new(), lad: acid::Ladder::new(), hz: 440.0, vel: 0.0, stage: 0, env: 0.0, fenv: 0.0, steps_left: 0, hold: 0, age: 0 }
    }
}

pub(crate) const POLY: usize = 6;

pub(crate) struct Poly {
    v: [PolyVoice; POLY],
    clock: u32,
    /// A pitch ratio applied to every voice (1.0 = none): a host app glides or arpeggiates with it.
    pub(crate) bend: f32,
}

impl Poly {
    pub(crate) fn new() -> Poly {
        Poly { v: [PolyVoice::new(); POLY], clock: 0, bend: 1.0 }
    }
    pub(crate) fn note_on(&mut self, midi: i32, vel: f32, steps: i32, hold: i32) {
        self.clock = self.clock.wrapping_add(1);
        let slot = self.v.iter().position(|v| v.stage == 0).unwrap_or_else(|| {
            let mut best = 0;
            for i in 0..POLY {
                if self.v[i].age < self.v[best].age {
                    best = i;
                }
            }
            best
        });
        let v = &mut self.v[slot];
        v.hz = acid::midi_hz(midi as f32);
        v.vel = vel;
        v.stage = 1;
        v.fenv = 1.0;
        v.steps_left = steps.max(1);
        v.hold = hold;
        v.age = self.clock;
        if v.env < 0.001 {
            v.o1.phase = 0.0;
            v.o2.phase = 0.37;
            v.lad.reset();
        }
    }
    pub(crate) fn step_tick(&mut self) {
        for v in self.v.iter_mut() {
            if v.stage != 0 && v.stage != 3 && v.hold == 0 {
                v.steps_left -= 1;
                if v.steps_left <= 0 {
                    v.stage = 3;
                }
            }
        }
    }
    pub(crate) fn release_all(&mut self) {
        for v in self.v.iter_mut() {
            if v.stage != 0 {
                v.stage = 3;
            }
        }
    }
    /// Silences every voice at once (a host app's transport stop, after its own fade).
    pub(crate) fn kill(&mut self) {
        for v in self.v.iter_mut() {
            v.stage = 0;
            v.env = 0.0;
            v.hold = 0;
        }
    }
    pub(crate) fn busy(&self) -> bool {
        self.v.iter().any(|v| v.stage != 0)
    }
    #[inline]
    pub(crate) fn tick(&mut self, s: &Sound, sr: f32) -> f32 {
        let mut out = 0.0;
        let bend = self.bend;
        let att = 1.0 / (s.att.max(0.0005) * sr);
        let dec = (-1.0 / (s.dec.max(0.01) * sr)).exp();
        let rel = (-1.0 / (s.rel.max(0.01) * sr * 0.35)).exp();
        let fdec = (-1.0 / (s.dec.max(0.02) * sr * 0.6)).exp();
        let det = (s.detune / 1200.0).exp2();
        for v in self.v.iter_mut() {
            if v.stage == 0 {
                continue;
            }
            if v.hold > 0 {
                v.hold -= 1;
                if v.hold == 0 {
                    v.stage = 3;
                }
            }
            match v.stage {
                1 => {
                    v.env += att;
                    if v.env >= 1.0 {
                        v.env = 1.0;
                        v.stage = 2;
                    }
                }
                2 => v.env = s.sus + (v.env - s.sus) * dec,
                _ => {
                    v.env *= rel;
                    if v.env < 0.0004 {
                        v.env = 0.0;
                        v.stage = 0;
                        continue;
                    }
                }
            }
            v.fenv *= fdec;
            let a = v.o1.next(v.hz * bend / det, sr, s.square);
            let b = v.o2.next(v.hz * bend * det, sr, s.square);
            let fc = s.cutoff * (s.env_oct * v.fenv * (0.5 + 0.5 * v.vel)).min(6.0).exp2();
            let y = v.lad.process((a + b) * 0.5, fc, s.reso, sr);
            out += y * v.env * v.vel * s.gain * 0.35;
        }
        out
    }
}

// ---------------------------------------------------------------- bass sounds

pub(crate) fn bass_params(sound: u8) -> acid::BassParams {
    match sound % 4 {
        0 => acid::BassParams { square: false, tune: 0.0, cutoff: 260.0, reso: 0.9, envmod: 1.3, decay: 0.28, accent: 0.5, dist: 0.05, slide: 0.0 },
        1 => acid::BassParams { square: false, tune: 0.0, cutoff: 380.0, reso: 3.0, envmod: 2.6, decay: 0.2, accent: 0.8, dist: 0.2, slide: 0.0 },
        2 => acid::BassParams { square: false, tune: 0.0, cutoff: 150.0, reso: 0.2, envmod: 0.4, decay: 0.5, accent: 0.3, dist: 0.0, slide: 0.0 },
        _ => acid::BassParams { square: true, tune: 0.0, cutoff: 300.0, reso: 1.6, envmod: 1.8, decay: 0.32, accent: 0.7, dist: 0.5, slide: 0.0 },
    }
}

// ---------------------------------------------------------------- the master section

#[derive(Clone, Copy, Default)]
struct Svf {
    ic1: f32,
    ic2: f32,
}
impl Svf {
    /// Returns (low, high). TPT state variable filter, Q about 0.7.
    #[inline]
    fn run(&mut self, x: f32, fc: f32, sr: f32) -> (f32, f32) {
        let g = (std::f32::consts::PI * fc.clamp(10.0, sr * 0.45) / sr).tan();
        let k = 1.4;
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        let v3 = x - self.ic2;
        let v1 = a1 * self.ic1 + a2 * v3;
        let v2 = self.ic2 + a2 * self.ic1 + a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        if !(self.ic1.is_finite() && self.ic2.is_finite()) {
            *self = Svf::default();
        }
        (v2, x - k * v1 - v2)
    }
}

/// Where a step of the transport lands in the project.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Loc {
    pub scene: usize,
    /// The step inside the clip.
    pub pos: usize,
    pub block: i32,
    pub song_pos: usize,
    pub first_of_block: bool,
    pub fill: bool,
    /// 0..1 through the riser's bar, or -1 when there is none.
    pub riser: f32,
    pub gap: bool,
    pub crash: bool,
}

/// Which scene and step the transport's step number is on: the loop, or the song.
pub fn locate(sh: &Shared, step: u64) -> Loc {
    let steps = (sh.steps.load(Relaxed) as usize).clamp(16, MAX_STEPS);
    let n = (sh.block_n.load(Relaxed) as usize).min(MAX_BLOCKS);
    if !sh.song_mode.load(Relaxed) || n == 0 {
        let pos = (step % steps as u64) as usize;
        return Loc { scene: sh.scene.load(Relaxed) as usize % SCENES, pos, block: -1, song_pos: step as usize, first_of_block: false, fill: false, riser: -1.0, gap: false, crash: false };
    }
    let total: usize = (0..n).map(|i| sh.block(i).repeats.max(1) as usize * steps).sum();
    let p = (step % total.max(1) as u64) as usize;
    let mut at = 0;
    for i in 0..n {
        let b = sh.block(i);
        let len = b.repeats.max(1) as usize * steps;
        if p < len + at {
            let within = p - at;
            let pos = within % steps;
            let last_rep = within / steps == b.repeats.max(1) as usize - 1;
            let last_bar = last_rep && pos >= steps - 16;
            let into = (pos + 16).saturating_sub(steps);
            let prev = if i > 0 { Some(sh.block(i - 1)) } else if n > 1 { Some(sh.block(n - 1)) } else { None };
            return Loc {
                scene: b.scene as usize % SCENES,
                pos,
                block: i as i32,
                song_pos: p,
                first_of_block: within == 0,
                fill: b.fill && last_bar && into >= 12,
                riser: if b.riser && last_bar { into as f32 / 16.0 } else { -1.0 },
                gap: b.riser && last_bar && into >= 12,
                crash: within == 0 && (prev.map_or(false, |q| q.fill || q.riser) || b.label == 3),
            };
        }
        at += len;
    }
    Loc { scene: 0, pos: 0, block: -1, song_pos: p, first_of_block: false, fill: false, riser: -1.0, gap: false, crash: false }
}

/// The fill that closes a block: what BEAT and PERC play on the last four steps of the last bar.
const FILL_BEAT: [(u8, u8); 4] = [(0b0011, 80), (0b0010, 78), (0b0010, 92), (0b1010, 118)];
const FILL_PERC: [(u8, u8); 4] = [(0, 0), (0b0010, 80), (0b0010, 92), (0b0010, 104)];

pub struct Engine {
    voices: [drum::Voice; 8],
    noise: drum::Rng,
    bass: acid::Bass,
    bass_hold: i32,
    bass_gate_steps: i32,
    poly: [Poly; 3],
    room: Room,
    limiter: acid::Limiter,
    lp: [Svf; 2],
    follower: StepFollower,
    was_running: bool,
    riser_noise: u32,
    riser_f: [Svf; 2],
    riser_amp: f32,
    riser_prog: f32,
    hit_tail: u32,
    crush: [f32; 2],
    crush_n: u32,
    pub steps_played: u64,
    peak: [f32; TRACKS + 1],
    gap: bool,
    sr: f32,
    swing: f32,
    sm: [f32; 4],
}

impl Engine {
    /// Not for the audio thread: it allocates the room.
    pub fn new(sr: f32) -> Engine {
        Engine {
            voices: std::array::from_fn(|i| drum::Voice::new(0x5EED + i as u32 * 7919)),
            noise: drum::Rng::new(0xC0FFEE),
            bass: acid::Bass::new(sr),
            bass_hold: 0,
            bass_gate_steps: 0,
            poly: [Poly::new(), Poly::new(), Poly::new()],
            room: Room::new(sr),
            limiter: acid::Limiter::new(),
            lp: [Svf::default(); 2],
            follower: StepFollower::default(),
            was_running: false,
            riser_noise: 0x1234_5678,
            riser_f: [Svf::default(); 2],
            riser_amp: 0.0,
            riser_prog: -1.0,
            hit_tail: 0,
            crush: [0.0; 2],
            crush_n: 0,
            steps_played: 0,
            peak: [0.0; TRACKS + 1],
            gap: false,
            sr,
            swing: 0.0,
            sm: [0.25, 0.0, 0.5, 0.8],
        }
    }

    pub fn set_rate(&mut self, sr: f32) {
        self.sr = sr;
        self.bass.set_sr(sr);
        self.room.set_rate(sr);
    }

    fn audible(sh: &Shared, track: usize, scene: usize) -> bool {
        if sh.mute[track].load(Relaxed) {
            return false;
        }
        if sh.scene_mutes[scene].load(Relaxed) >> track & 1 == 1 {
            return false;
        }
        let any_solo = sh.solo.iter().any(|s| s.load(Relaxed));
        !any_solo || sh.solo[track].load(Relaxed)
    }

    fn fire_drum(&mut self, sh: &Shared, track: usize, lane: usize, vel: u8) {
        let kit = kits::Kit::from_index(sh.kit.load(Relaxed) as usize % 6);
        let v = DRUM_VOICE[track][lane];
        let acc = if vel >= 100 { 1.0 } else { 0.0 };
        let rec = kits::recipe(kit, v, [0.5, 0.5, 0.5, 0.5], acc);
        let i = track * LANES + lane;
        // The closed hat chokes the open one, as on the machines.
        if track == 0 && lane == 2 {
            self.voices[LANES].choke(self.sr);
        }
        self.voices[i].trigger(&rec, (vel.max(20) as f32 / 100.0).min(1.3), 0.0, self.sr);
    }

    fn fire_melodic(&mut self, sh: &Shared, track: usize, deg: i32, vel: u8, steps: i32, hold: i32) {
        let midi = midi_of(track, sh.root.load(Relaxed), sh.scale.load(Relaxed), deg);
        let v = (vel.max(20) as f32 / 110.0).min(1.2);
        if track == 2 {
            self.bass.note_on(midi as f32, vel >= 100, false);
            self.bass_gate_steps = steps.max(1);
            self.bass_hold = hold;
        } else {
            self.poly[track - 3].note_on(midi, v, steps, hold);
        }
    }

    fn on_step(&mut self, sh: &Shared, step: u64) {
        let loc = locate(sh, step);
        self.steps_played += 1;
        sh.pos.store(loc.pos as i32, Relaxed);
        sh.pos_block.store(loc.block, Relaxed);
        sh.pos_song.store(loc.song_pos as i32, Relaxed);
        // time moves for the held notes
        for p in self.poly.iter_mut() {
            p.step_tick();
        }
        if self.bass_hold == 0 && self.bass_gate_steps > 0 {
            self.bass_gate_steps -= 1;
            if self.bass_gate_steps == 0 {
                self.bass.gate_off();
            }
        }
        // the riser
        self.riser_prog = loc.riser;
        if loc.gap && !self.gap {
            for p in self.poly.iter_mut() {
                p.release_all();
            }
            self.bass.gate_off();
            self.bass_gate_steps = 0;
        }
        self.gap = loc.gap;
        if loc.gap {
            return;
        }
        for t in 0..TRACKS {
            if !Self::audible(sh, t, loc.scene) {
                continue;
            }
            let c = sh.cell(loc.scene, t, loc.pos);
            if t < 2 {
                let (mask, vel) = if loc.fill && t == 0 {
                    FILL_BEAT[loc.pos % 16 - 12]
                } else if loc.fill && t == 1 && FILL_PERC[loc.pos % 16 - 12].0 != 0 {
                    FILL_PERC[loc.pos % 16 - 12]
                } else {
                    (c.lanes(), if c.vel == 0 { 90 } else { c.vel })
                };
                let mask = if t == 1 && loc.crash && loc.first_of_block { mask | 0b1000 } else { mask };
                for lane in 0..LANES {
                    if mask >> lane & 1 == 1 {
                        self.fire_drum(sh, t, lane, if lane == 3 && t == 1 && loc.crash { 105 } else { vel });
                    }
                }
            } else if t == 2 {
                if let Some(d) = c.degrees().next() {
                    self.fire_melodic(sh, 2, d, c.vel, c.len.max(1) as i32, 0);
                }
            } else {
                for d in c.degrees() {
                    self.fire_melodic(sh, t, d, c.vel, c.len.max(1) as i32, 0);
                }
            }
        }
    }

    fn all_off(&mut self) {
        for p in self.poly.iter_mut() {
            p.release_all();
        }
        self.bass.gate_off();
        self.bass_gate_steps = 0;
        self.riser_prog = -1.0;
        self.gap = false;
    }

    /// Renders `l.len()` frames (at most `MAXB`) at the transport state `snap`.
    pub fn render(&mut self, sh: &Shared, snap: &Snap, sr: f32, l: &mut [f32], r: &mut [f32]) {
        let n = l.len().min(r.len()).min(MAXB);
        if (sr - self.sr).abs() > 1.0 {
            self.set_rate(sr);
        }
        if !snap.running {
            if self.was_running {
                self.all_off();
                sh.pos.store(-1, Relaxed);
                sh.pos_block.store(-1, Relaxed);
                self.follower = StepFollower::default();
            }
            self.was_running = false;
        } else {
            self.was_running = true;
        }
        // notes played from the screen
        while let Some((track, value, vel)) = sh.take_hit(&mut self.hit_tail) {
            if track < 2 {
                self.fire_drum(sh, track, (value as usize).min(LANES - 1), vel.max(60));
            } else if track < TRACKS {
                self.fire_melodic(sh, track, value as i32 - 1 - DEG_BIAS, vel.max(60), 1, (0.35 * self.sr) as i32);
            }
        }
        self.swing = sh.swing.get();
        let pans: [f32; TRACKS] = [0.5, 0.62, 0.5, 0.4, 0.58, 0.68];
        let mut lvl = [0.0f32; TRACKS];
        for t in 0..TRACKS {
            lvl[t] = sh.level[t].get();
        }
        // The macros glide so a drag does not click.
        let target = [sh.macros[0].get(), sh.macros[1].get(), sh.macros[2].get(), sh.macros[3].get()];
        let sounds: [Sound; 3] = std::array::from_fn(|i| SOUNDS[i][(sh.sounds[i + 3].load(Relaxed) as usize).min(SOUND_COUNT - 1)]);
        let bp = bass_params(sh.sounds[2].load(Relaxed));
        let glide = 1.0 - (-1.0 / (0.02 * self.sr)).exp();
        let bpm = snap.bpm;
        let _ = bpm;
        for i in 0..n {
            for k in 0..4 {
                self.sm[k] += (target[k] - self.sm[k]) * glide;
            }
            if snap.running {
                let beat = snap.beat_at(i, sr);
                if let Some(step) = self.follower.poll(snap, beat, 4, self.swing) {
                    self.on_step(sh, step);
                }
            }
            // drums
            let mut tl = [0.0f32; TRACKS];
            for t in 0..2 {
                let mut s = 0.0;
                for lane in 0..LANES {
                    s += self.voices[t * LANES + lane].tick(self.sr, &mut self.noise);
                }
                tl[t] = s * 0.9;
            }
            if self.bass_hold > 0 {
                self.bass_hold -= 1;
                if self.bass_hold == 0 {
                    self.bass.gate_off();
                }
            }
            tl[2] = self.bass.render(&bp) * 0.8;
            for k in 0..3 {
                tl[3 + k] = self.poly[k].tick(&sounds[k], self.sr);
            }
            // mix
            let (mut ml, mut mr) = (0.0f32, 0.0f32);
            for t in 0..TRACKS {
                let s = tl[t] * lvl[t];
                self.peak[t] = self.peak[t].max(s.abs());
                let a = pans[t] * std::f32::consts::FRAC_PI_2;
                ml += s * a.cos() * 1.414;
                mr += s * a.sin() * 1.414;
            }
            // the riser
            if self.riser_prog >= 0.0 {
                self.riser_noise = self.riser_noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let w = (self.riser_noise >> 8) as f32 / 8_388_608.0 - 1.0;
                let fc = 300.0 * 30f32.powf(self.riser_prog);
                let (_, hl) = self.riser_f[0].run(w, fc, self.sr);
                let (_, hr) = self.riser_f[1].run(-w * 0.9 + 0.1 * w, fc, self.sr);
                let amp = 0.04 + 0.34 * self.riser_prog * self.riser_prog;
                self.riser_amp += (amp - self.riser_amp) * glide;
                ml += hl * self.riser_amp;
                mr += hr * self.riser_amp;
            } else {
                self.riser_amp *= 0.999;
            }
            // SWEEP: below the middle a low-pass closes, above it a high-pass opens
            let sweep = self.sm[2];
            if (sweep - 0.5).abs() > 0.012 {
                let (fl, fr) = (self.lp[0].run(ml, if sweep < 0.5 { 120.0 * 150f32.powf(sweep * 2.0) } else { 20.0 * 400f32.powf((sweep - 0.5) * 2.0) }, self.sr), self.lp[1].run(mr, if sweep < 0.5 { 120.0 * 150f32.powf(sweep * 2.0) } else { 20.0 * 400f32.powf((sweep - 0.5) * 2.0) }, self.sr));
                if sweep < 0.5 {
                    ml = fl.0;
                    mr = fr.0;
                } else {
                    ml = fl.1;
                    mr = fr.1;
                }
            }
            // GRIT: drive, and past halfway the sound is also held for a few samples (a crush)
            let grit = self.sm[1];
            if grit > 0.01 {
                let d = 1.0 + 7.0 * grit;
                ml = (ml * d).tanh() / d.tanh();
                mr = (mr * d).tanh() / d.tanh();
                if grit > 0.5 {
                    let hold = 1 + ((grit - 0.5) * 2.0 * 5.0) as u32;
                    if self.crush_n % hold == 0 {
                        self.crush = [ml, mr];
                    }
                    self.crush_n = self.crush_n.wrapping_add(1);
                    ml = self.crush[0];
                    mr = self.crush[1];
                }
            }
            // SPACE: the room
            let space = self.sm[0];
            if space > 0.005 {
                self.room.set_tail(0.6 + 2.4 * space);
                let (wl, wr) = self.room.step(ml * 0.5, mr * 0.5);
                ml += wl * space * 0.9;
                mr += wr * space * 0.9;
            }
            let master = self.sm[3] * 1.1;
            let (ol, or) = self.limiter.process(ml * master, mr * master, 0.95, 0.0006);
            let (ol, or) = (if ol.is_finite() { ol } else { 0.0 }, if or.is_finite() { or } else { 0.0 });
            self.peak[TRACKS] = self.peak[TRACKS].max(ol.abs().max(or.abs()));
            l[i] = ol;
            r[i] = or;
        }
        for t in 0..=TRACKS {
            let old = sh.meters[t].get();
            sh.meters[t].set(if self.peak[t] > old { self.peak[t] } else { old * 0.9 });
            self.peak[t] = 0.0;
        }
    }

    /// True while anything still sounds (a tail, a note, a hit).
    pub fn ringing(&self) -> bool {
        self.poly.iter().any(|p| p.busy()) || !self.bass.idle() || self.voices.iter().any(|v| v.active) || self.riser_amp > 0.001
    }
}

/// Renders `steps` steps of the project through the same engine the audio thread runs, then lets the tail ring out.
/// Deterministic: the same project always gives the same frames. Not for the audio thread.
pub fn render_offline(sh: &Shared, bpm: f32, steps: usize, tail_seconds: f32, sr: f32) -> Vec<[f32; 2]> {
    let mut e = Engine::new(sr);
    let frames_per_step = sr as f64 * 60.0 / bpm as f64 / 4.0;
    let body = (steps as f64 * frames_per_step).round() as usize;
    let total = body + (tail_seconds * sr) as usize;
    let mut out = Vec::with_capacity(total);
    let (mut l, mut r) = ([0.0f32; MAXB], [0.0f32; MAXB]);
    let bps = bpm as f64 / 60.0 / sr as f64;
    let mut done = 0usize;
    while done < total {
        let n = (total - done).min(MAXB);
        let running = done < body;
        // Cut the last block of the body exactly at its end so a note does not start in the tail.
        let n = if running { n.min(body - done) } else { n };
        let snap = Snap { beat: done as f64 * bps, bpm, running, epoch: 1 };
        e.render(sh, &snap, sr, &mut l[..n], &mut r[..n]);
        for i in 0..n {
            out.push([l[i], r[i]]);
        }
        done += n;
    }
    out
}
