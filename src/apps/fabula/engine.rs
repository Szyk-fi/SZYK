//! The audio thread's side of Fabula: the pattern banks the screen thread publishes into, the sequencer that reads them against
//! the shared transport, and four small synthesised voices (lead, bass, chords, drums) so the app is never silent for want of
//! another instrument.
//!
//! Sequencing. The pattern lives in ticks (96 to a quarter). Each block, every note's onsets are found by arithmetic on the beat
//! position (`start + k * length` inside the block's tick range), so a loop of one step and a loop of 16 bars are the same
//! code, a restart is a restart, and a block that straddles the loop end plays notes on both sides. A note's chance to play,
//! thinned by the THIN input, is decided by a hash of (seed, loop count, note), so it is random-looking but repeatable. Swing
//! delays notes on odd steps. Note-offs are counted in samples when the note starts, so a note-on always gets its note-off,
//! even if the pattern is replaced or the route changes while it sounds.
//!
//! Real-time rules: nothing here allocates, locks or blocks after construction. The screen thread publishes a new pattern into
//! one of three banks and flips an index; the audio thread reads the live bank with relaxed atomic loads.

use super::model::*;
use crate::clock::Snap;
use crate::note_bus::NoteOut;
use crate::util::AtomicF32;
use crate::apps::voice_kit::Table;
use std::sync::atomic::Ordering::{Acquire, Relaxed, Release};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize};

pub const MAXB: usize = 256;
pub const BANK_N: usize = MAX_NOTES;
const NV: usize = 24;
const NA: usize = 96;
const NE: usize = 256;
pub const FIRED_N: usize = 128;
const TAU: f32 = std::f32::consts::TAU;

pub struct Bank {
    pub n: AtomicU32,
    pub len: AtomicU32,
    pub bar: AtomicU32,
    pub step: AtomicU32,
    pub w: Vec<AtomicU64>,
}

impl Bank {
    fn new() -> Bank {
        Bank { n: AtomicU32::new(0), len: AtomicU32::new(0), bar: AtomicU32::new(384), step: AtomicU32::new(24), w: (0..BANK_N).map(|_| AtomicU64::new(0)).collect() }
    }
}

/// What the audio thread tells the screen.
pub struct Out {
    /// The loop position in ticks at the start of the last block, and whether the pattern is running.
    pub pos: AtomicF32,
    pub running: AtomicBool,
    pub beats: AtomicU32,
    /// Notes started, as (lane, pitch, velocity, start tick of the note in the pattern): a ring the screen reads from its own index.
    pub fired: Vec<AtomicU64>,
    pub fired_w: AtomicU32,
    pub lane_level: [AtomicF32; 4],
    pub blocks: AtomicU32,
}

/// The link between the screen thread and the audio thread.
pub struct Shared {
    pub t: Table<NP>,
    pub banks: [Bank; 3],
    pub live: AtomicUsize,
    /// The seed of the pattern on the banks (the chance to play hashes it).
    pub seed: AtomicU32,
    /// Counts "stop everything" requests.
    pub panic: AtomicU32,
    /// The THIN and SWING modulation inputs (-1 to 1).
    pub cv: [AtomicF32; 2],
    pub out: Out,
}

impl Shared {
    pub fn new() -> Shared {
        Shared {
            t: Table::new(&DEFS),
            banks: [Bank::new(), Bank::new(), Bank::new()],
            live: AtomicUsize::new(0),
            seed: AtomicU32::new(1),
            panic: AtomicU32::new(0),
            cv: [AtomicF32::new(0.0), AtomicF32::new(0.0)],
            out: Out {
                pos: AtomicF32::new(0.0),
                running: AtomicBool::new(false),
                beats: AtomicU32::new(0),
                fired: (0..FIRED_N).map(|_| AtomicU64::new(0)).collect(),
                fired_w: AtomicU32::new(0),
                lane_level: std::array::from_fn(|_| AtomicF32::new(0.0)),
                blocks: AtomicU32::new(0),
            },
        }
    }
    pub fn get(&self, i: usize) -> i32 {
        self.t.get(i)
    }
    /// Hands a pattern to the audio thread: written into the bank that is not live, then made live.
    pub fn publish(&self, p: &Pattern, seed: u32) {
        let next = (self.live.load(Relaxed) + 1) % 3;
        let b = &self.banks[next];
        let n = p.notes.len().min(BANK_N);
        for (i, x) in p.notes.iter().take(n).enumerate() {
            b.w[i].store(x.pack(), Relaxed);
        }
        b.n.store(n as u32, Relaxed);
        b.len.store(p.len.min(65535), Relaxed);
        b.bar.store(p.bar.max(1), Relaxed);
        b.step.store(p.step.max(1), Relaxed);
        self.seed.store(seed, Relaxed);
        self.live.store(next, Release);
    }
    /// The pattern the audio thread is playing (for the tests).
    pub fn read_back(&self) -> Pattern {
        let b = &self.banks[self.live.load(Acquire) % 3];
        let n = (b.n.load(Relaxed) as usize).min(BANK_N);
        Pattern { len: b.len.load(Relaxed), bar: b.bar.load(Relaxed), step: b.step.load(Relaxed), notes: (0..n).map(|i| Note::unpack(b.w[i].load(Relaxed))).collect() }
    }
    pub fn stop_all(&self) {
        self.panic.fetch_add(1, Relaxed);
    }
}

impl Default for Shared {
    fn default() -> Self {
        Shared::new()
    }
}

// ---------------------------------------------------------------------------------------------- voices

const K_IDLE: u8 = 0;
const K_LEAD: u8 = 1;
const K_BASS: u8 = 2;
const K_CHORD: u8 = 3;
const K_KICK: u8 = 4;
const K_SNARE: u8 = 5;
const K_HAT: u8 = 6;
const K_OPEN: u8 = 7;
const K_CLAP: u8 = 8;
const K_TOM: u8 = 9;
const K_CRASH: u8 = 10;
const K_RIM: u8 = 11;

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

fn saw(p: f32, dt: f32) -> f32 {
    2.0 * p - 1.0 - blep(p, dt)
}

#[derive(Clone, Copy)]
struct Voice {
    kind: u8,
    lane: u8,
    pitch: u8,
    gate: bool,
    env: f32,
    atk: f32,
    rel: f32,
    vel: f32,
    p1: f32,
    p2: f32,
    dt: f32,
    lp: f32,
    lp2: f32,
    age: u32,
    fenv: f32,
    fdec: f32,
    cut: f32,
    noise: u32,
    env2: f32,
    k2: f32,
    tm: f32,
    f0: f32,
}

const IDLE: Voice = Voice { kind: K_IDLE, lane: 0, pitch: 0, gate: false, env: 0.0, atk: 0.0, rel: 0.0, vel: 0.0, p1: 0.0, p2: 0.0, dt: 0.0, lp: 0.0, lp2: 0.0, age: 0, fenv: 0.0, fdec: 0.0, cut: 0.0, noise: 1, env2: 0.0, k2: 0.0, tm: 0.0, f0: 0.0 };

fn decay(sr: f32, secs: f32) -> f32 {
    (-1.0 / (sr * secs.max(0.0005))).exp()
}

impl Voice {
    fn white(&mut self) -> f32 {
        let mut x = self.noise;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.noise = x;
        (x as f32 / u32::MAX as f32) * 2.0 - 1.0
    }

    fn start(&mut self, lane: usize, pitch: u8, vel: u8, sr: f32, seed: u32) {
        let v = (vel as f32 / 127.0).powf(1.3);
        *self = Voice { lane: lane as u8, pitch, vel: v, gate: true, noise: self.noise ^ (seed | 1) ^ (pitch as u32) << 8, ..IDLE };
        if self.noise == 0 {
            self.noise = 1;
        }
        let hz = 440.0 * 2f32.powf((pitch as f32 - 69.0) / 12.0);
        self.dt = (hz / sr).min(0.45);
        match lane {
            0 => {
                self.kind = K_LEAD;
                self.atk = 1.0 - decay(sr, 0.003);
                self.rel = decay(sr, 0.12);
                self.cut = 1100.0 + v * 3800.0;
                self.fdec = decay(sr, 0.35);
                self.fenv = 1.0;
                self.p2 = 0.37;
            }
            1 => {
                self.kind = K_BASS;
                self.atk = 1.0 - decay(sr, 0.004);
                self.rel = decay(sr, 0.09);
                self.cut = 380.0 + v * 700.0;
                self.fdec = decay(sr, 0.18);
                self.fenv = 1.0;
            }
            2 => {
                self.kind = K_CHORD;
                self.atk = 1.0 - decay(sr, 0.012);
                self.rel = decay(sr, 0.25);
                self.cut = 1700.0 + v * 900.0;
                self.fdec = decay(sr, 1.0);
                self.fenv = 1.0;
                self.p2 = 0.61;
            }
            _ => {
                self.gate = false;
                self.env = 1.0;
                self.env2 = 1.0;
                let (kind, secs, tone): (u8, f32, f32) = match pitch {
                    35 | 36 => (K_KICK, 0.19, 0.035),
                    37 => (K_RIM, 0.03, 0.01),
                    38 | 40 => (K_SNARE, 0.13, 0.07),
                    39 => (K_CLAP, 0.14, 0.02),
                    42 | 44 => (K_HAT, 0.035, 0.0),
                    46 => (K_OPEN, 0.24, 0.0),
                    49 | 51 | 52 | 55 | 57 => (K_CRASH, 0.5, 0.0),
                    41 | 43 | 45 | 47 | 48 | 50 => (K_TOM, 0.22, 0.12),
                    _ => (K_RIM, 0.05, 0.01),
                };
                self.kind = kind;
                self.rel = decay(sr, secs);
                self.k2 = decay(sr, tone.max(0.001));
                self.f0 = match pitch {
                    41 | 43 => 90.0,
                    45 | 47 => 120.0,
                    48 | 50 => 160.0,
                    _ => 1700.0,
                };
            }
        }
    }

    fn release(&mut self) {
        if self.kind >= K_LEAD && self.kind <= K_CHORD {
            self.gate = false;
        }
    }

    fn tick(&mut self, sr: f32) -> f32 {
        self.age = self.age.saturating_add(1);
        match self.kind {
            K_IDLE => 0.0,
            K_LEAD | K_BASS | K_CHORD => {
                if self.gate {
                    self.env += (1.0 - self.env) * self.atk;
                } else {
                    self.env *= self.rel;
                    if self.env < 1e-4 {
                        self.kind = K_IDLE;
                        return 0.0;
                    }
                }
                self.fenv *= self.fdec;
                let dt = self.dt;
                let s = match self.kind {
                    K_LEAD => {
                        let a = saw(self.p1, dt);
                        let b = saw(self.p2, dt * 1.004);
                        self.p1 = (self.p1 + dt).fract();
                        self.p2 = (self.p2 + dt * 1.004).fract();
                        (a + b) * 0.5
                    }
                    K_BASS => {
                        let a = saw(self.p1, dt);
                        let sub = (TAU * self.p2).sin();
                        self.p1 = (self.p1 + dt).fract();
                        self.p2 = (self.p2 + dt * 0.5).fract();
                        a * 0.55 + sub * 0.9
                    }
                    _ => {
                        let a = saw(self.p1, dt);
                        let b = saw(self.p2, dt * 1.006);
                        self.p1 = (self.p1 + dt).fract();
                        self.p2 = (self.p2 + dt * 1.006).fract();
                        (a + b) * 0.5
                    }
                };
                let c = (self.cut * (0.3 + 0.7 * self.fenv)).min(sr * 0.4);
                let a = c * TAU / sr;
                let a = a / (1.0 + a);
                self.lp += a * (s - self.lp);
                self.lp2 += a * (self.lp - self.lp2);
                self.lp2 * self.env * self.vel
            }
            _ => {
                self.env *= self.rel;
                self.env2 *= self.k2;
                self.tm += 1.0 / sr;
                if self.env < 1e-3 {
                    self.kind = K_IDLE;
                    return 0.0;
                }
                let v = self.vel;
                match self.kind {
                    K_KICK => {
                        let f = 46.0 + 135.0 * self.env2;
                        self.p1 = (self.p1 + f / sr).fract();
                        let click = if self.tm < 0.002 { self.white() * 0.4 } else { 0.0 };
                        ((TAU * self.p1).sin() * 1.05 + click) * self.env * v
                    }
                    K_SNARE => {
                        let n = self.white();
                        self.lp += 0.3 * (n - self.lp);
                        let hp = n - self.lp;
                        self.p1 = (self.p1 + 185.0 / sr).fract();
                        (hp * 0.75 * self.env + (TAU * self.p1).sin() * 0.55 * self.env2) * v
                    }
                    K_HAT | K_OPEN | K_CRASH => {
                        let n = self.white();
                        self.lp += 0.65 * (n - self.lp);
                        (n - self.lp) * self.env * 0.55 * v * if self.kind == K_CRASH { 0.8 } else { 1.0 }
                    }
                    K_CLAP => {
                        let n = self.white();
                        self.lp += 0.25 * (n - self.lp);
                        let hp = n - self.lp;
                        let burst = if self.tm < 0.03 && ((self.tm * 120.0) as u32) % 2 == 0 { 1.0 } else { 0.0 };
                        hp * (self.env * 0.7 + burst * 0.6) * v
                    }
                    K_TOM => {
                        let f = self.f0 * (0.7 + 0.3 * self.env2);
                        self.p1 = (self.p1 + f / sr).fract();
                        (TAU * self.p1).sin() * self.env * v
                    }
                    _ => {
                        let f = self.f0 * (0.8 + 0.2 * self.env2);
                        self.p1 = (self.p1 + f / sr).fract();
                        (TAU * self.p1).sin() * self.env * v * 0.7
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------- the sequencer

#[derive(Clone, Copy)]
struct Active {
    used: bool,
    lane: u8,
    pitch: u8,
    /// The sample (on the engine's own clock) where the note ends.
    end: u64,
}

#[derive(Clone, Copy)]
struct Ev {
    at: u16,
    on: bool,
    lane: u8,
    pitch: u8,
    vel: u8,
    slot: u8,
}

pub struct Engine {
    sr: f32,
    voices: [Voice; NV],
    active: [Active; NA],
    ev: [Ev; NE],
    clock: u64,
    was_running: bool,
    epoch: u64,
    panic_seen: u32,
    /// How many notes of each lane are sounding.
    pub gates: [u32; 4],
    pub last_pitch: [u8; 4],
    /// Blocks left of a trigger pulse for each lane.
    pub trig: [u32; 4],
    pub bar_trig: u32,
    seed: u32,
}

fn hash01(seed: u32, cycle: u64, i: usize) -> f32 {
    let mut z = (seed as u64) << 32 ^ cycle.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (i as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 40) as f32 / (1u64 << 24) as f32
}

impl Engine {
    pub fn new(sr: f32) -> Box<Engine> {
        Box::new(Engine {
            sr,
            voices: [IDLE; NV],
            active: [Active { used: false, lane: 0, pitch: 0, end: 0 }; NA],
            ev: [Ev { at: 0, on: false, lane: 0, pitch: 0, vel: 0, slot: 0 }; NE],
            clock: 0,
            was_running: false,
            epoch: 0,
            panic_seen: 0,
            gates: [0; 4],
            last_pitch: [60; 4],
            trig: [0; 4],
            bar_trig: 0,
            seed: 1,
        })
    }

    pub fn set_rate(&mut self, sr: f32) {
        if sr.is_finite() && sr > 1000.0 {
            self.sr = sr;
        }
    }

    /// Ends every sounding note, on the voices and on the note outputs.
    pub fn all_off(&mut self, outs: &mut [NoteOut; 4]) {
        for a in self.active.iter_mut() {
            if a.used {
                outs[a.lane as usize & 3].note_off(a.pitch);
                a.used = false;
            }
        }
        for v in self.voices.iter_mut() {
            v.release();
        }
        for o in outs.iter_mut() {
            o.all_off();
        }
        self.gates = [0; 4];
    }

    fn voice_on(&mut self, lane: usize, pitch: u8, vel: u8) {
        let sr = self.sr;
        let seed = self.seed;
        // the same note again takes its own voice back
        let mut at = self.voices.iter().position(|v| v.kind != K_IDLE && v.lane as usize == lane && v.pitch == pitch && lane < 3);
        if at.is_none() {
            at = self.voices.iter().position(|v| v.kind == K_IDLE);
        }
        let i = at.unwrap_or_else(|| {
            // steal the quietest
            let mut best = 0;
            let mut be = f32::MAX;
            for (i, v) in self.voices.iter().enumerate() {
                if v.env < be {
                    be = v.env;
                    best = i;
                }
            }
            best
        });
        self.voices[i].start(lane, pitch, vel, sr, seed.wrapping_add(self.clock as u32));
    }

    fn voice_off(&mut self, lane: usize, pitch: u8) {
        for v in self.voices.iter_mut() {
            if v.kind != K_IDLE && v.lane as usize == lane && v.pitch == pitch && v.gate {
                v.release();
                break;
            }
        }
    }

    /// Renders one block (at most `MAXB` frames) into `l` and `r` (added to what is there). `internal`: which lanes sound their own voices.
    #[allow(clippy::too_many_arguments)]
    pub fn run(&mut self, sh: &Shared, snap: &Snap, outs: &mut [NoteOut; 4], internal: [bool; 4], gain: f32, l: &mut [f32], r: &mut [f32]) {
        let n = l.len().min(r.len()).min(MAXB);
        if n == 0 {
            return;
        }
        let sr = self.sr;
        let p = sh.panic.load(Relaxed);
        if p != self.panic_seen {
            self.panic_seen = p;
            self.all_off(outs);
            for v in self.voices.iter_mut() {
                *v = IDLE;
            }
        }
        let bank = &sh.banks[sh.live.load(Acquire) % 3];
        let cnt = (bank.n.load(Relaxed) as usize).min(BANK_N);
        let len = bank.len.load(Relaxed).max(1);
        let step = bank.step.load(Relaxed).max(1);
        let bar = bank.bar.load(Relaxed).max(1);
        let running = snap.running && cnt > 0 || snap.running;
        if !snap.running {
            if self.was_running {
                self.all_off(outs);
            }
            self.was_running = false;
        }
        let mut n_ev = 0usize;
        let tick0 = (snap.beat.max(0.0)) * PPQ as f64;
        let tps = snap.beats_per_sample(sr) * PPQ as f64;
        self.seed = sh.seed.load(Relaxed);
        if running && snap.running {
            if !self.was_running || snap.epoch != self.epoch {
                self.epoch = snap.epoch;
            }
            self.was_running = true;
            let abs1 = tick0 + n as f64 * tps;
            let swing = (sh.get(P_SWING) + (sh.cv[1].get().clamp(-1.0, 1.0) * 5.0).round() as i32).clamp(0, 10);
            let thin = sh.cv[0].get().clamp(0.0, 1.0);
            let lens = len as f64;
            if (abs1 / bar as f64) as u64 > (tick0 / bar as f64) as u64 {
                self.bar_trig = 4;
            }
            for i in 0..cnt {
                let note = Note::unpack(bank.w[i].load(Relaxed));
                let lane = (note.lane & 3) as usize;
                if sh.get(P_ON0 + lane) == 0 || note.d == 0 {
                    continue;
                }
                let s = (note.t + super::ops::swing_delay(note.t, step, swing)) as f64;
                let mut k = ((tick0 - s) / lens).ceil().max(0.0) as u64;
                loop {
                    let at = s + k as f64 * lens;
                    if at >= abs1 {
                        break;
                    }
                    if at >= tick0 {
                        let chance = note.prob as f32 / 100.0 * (1.0 - thin);
                        let plays = chance >= 0.999 || hash01(self.seed, k, i) < chance;
                        if plays && n_ev + 2 <= NE {
                            if let Some(slot) = self.active.iter().position(|a| !a.used) {
                                let off = if tps > 0.0 { (((at - tick0) / tps).ceil() as usize).min(n - 1) } else { 0 };
                                let dsamp = if tps > 0.0 { ((note.d as f64 / tps) as u64).max(1) } else { 1 };
                                self.active[slot] = Active { used: true, lane: lane as u8, pitch: note.p, end: self.clock + off as u64 + dsamp };
                                self.ev[n_ev] = Ev { at: off as u16, on: true, lane: lane as u8, pitch: note.p, vel: note.v, slot: slot as u8 };
                                n_ev += 1;
                                let w = sh.out.fired_w.load(Relaxed);
                                sh.out.fired[w as usize % FIRED_N].store((lane as u64) | (note.p as u64) << 8 | (note.v as u64) << 16 | (note.t as u64) << 32, Relaxed);
                                sh.out.fired_w.store(w.wrapping_add(1), Release);
                            }
                        }
                    }
                    k += 1;
                }
            }
        }
        // note-offs that fall inside this block
        let end = self.clock + n as u64;
        for (slot, a) in self.active.iter().enumerate() {
            if a.used && a.end < end && n_ev < NE {
                let at = a.end.saturating_sub(self.clock).min(n as u64 - 1) as u16;
                self.ev[n_ev] = Ev { at, on: false, lane: a.lane, pitch: a.pitch, vel: 0, slot: slot as u8 };
                n_ev += 1;
            }
        }
        // a stopped transport leaves nothing hanging: offs for everything still held come from the all_off above
        let evs = &mut self.ev[..n_ev];
        evs.sort_by_key(|e| (e.at, e.on as u8));
        let mut done = 0usize;
        let mut ei = 0usize;
        while done < n {
            while ei < n_ev && self.ev[ei].at as usize <= done {
                let e = self.ev[ei];
                ei += 1;
                let lane = e.lane as usize & 3;
                if e.on {
                    if internal[lane] {
                        self.voice_on(lane, e.pitch, e.vel);
                    }
                    outs[lane].note_on(e.pitch, e.vel);
                    self.gates[lane] += 1;
                    self.last_pitch[lane] = e.pitch;
                    if lane == 3 || lane == 0 {
                        self.trig[lane] = 4;
                    }
                    sh.out.lane_level[lane].set((e.vel as f32 / 127.0).clamp(0.0, 1.0));
                } else {
                    let sl = e.slot as usize;
                    if self.active[sl].used {
                        self.active[sl].used = false;
                        if internal[lane] {
                            self.voice_off(lane, e.pitch);
                        }
                        outs[lane].note_off(e.pitch);
                        self.gates[lane] = self.gates[lane].saturating_sub(1);
                    }
                }
            }
            let upto = if ei < n_ev { (self.ev[ei].at as usize).clamp(done + 1, n) } else { n };
            for i in done..upto {
                let mut a = 0.0f32;
                let mut b = 0.0f32;
                for v in self.voices.iter_mut() {
                    if v.kind == K_IDLE {
                        continue;
                    }
                    let s = v.tick(sr);
                    let (lg, pan): (f32, f32) = match v.lane {
                        0 => (0.26, 0.0),
                        1 => (0.34, 0.0),
                        2 => (0.085, if v.pitch % 2 == 0 { -0.35 } else { 0.35 }),
                        _ => (0.42, match v.kind {
                            K_HAT | K_OPEN => 0.3,
                            K_TOM | K_RIM => -0.25,
                            _ => 0.0,
                        }),
                    };
                    let lv = sh.get(P_LV0 + (v.lane as usize & 3)) as f32 / 10.0;
                    let s = s * lg * lv;
                    a += s * (1.0 - pan.max(0.0));
                    b += s * (1.0 + pan.min(0.0));
                }
                let soft = |x: f32| {
                    let y = (x * gain).clamp(-1.5, 1.5);
                    y - y * y * y / 6.75
                };
                l[i] += soft(a);
                r[i] += soft(b);
            }
            done = upto;
        }
        // events at the very end of the block that the loop above did not reach (an `at` of n - 1 is reached; this is a guard)
        while ei < n_ev {
            ei += 1;
        }
        self.clock += n as u64;
        for t in self.trig.iter_mut() {
            *t = t.saturating_sub(1);
        }
        self.bar_trig = self.bar_trig.saturating_sub(1);
        // what the screen sees
        let pos = if snap.running { (tick0 % len as f64) as f32 } else { sh.out.pos.get() };
        sh.out.pos.set(pos);
        sh.out.running.store(snap.running, Relaxed);
        sh.out.blocks.fetch_add(1, Relaxed);
        for lv in sh.out.lane_level.iter() {
            lv.set(lv.get() * 0.93);
        }
    }

    /// True while any voice is making sound.
    pub fn sounding(&self) -> bool {
        self.voices.iter().any(|v| v.kind != K_IDLE)
    }
}
