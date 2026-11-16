//! Weave's audio: everything the audio thread does, and the shared store it reads.
//!
//! Real-time rules: `Shared` is built on the UI thread and holds only atomics (each step is one 64-bit word, each rule one
//! 32-bit word, so a half-written pattern can never be heard half-way). The audio thread reads them and never locks,
//! allocates, frees or panics: the `Engine` is built before the first block, its pending notes live in a fixed array, and
//! the rules work on arrays on the stack (`rules::effective`).
//!
//! What plays what (reused, nothing new in the way of synthesis): KICK, SNARE and HAT are Analog Drums voices; BASS is the
//! Acid Lab bass; CHORD (a triad of the scale) and LEAD are the six-voice poly Cairn built from Acid Lab's oscillator and
//! ladder filter (`cairn::engine::Poly`, shared with Runnel). The limiter is Acid Lab's.
//!
//! Time: the transport hands the engine the beat of every sample. A step is found half a step *ahead* of its time (so a
//! note nudged early can still be on time) and each hit is then queued with the number of samples to wait: the distance
//! to the step, plus the roll of a ratchet, plus the nudge.

use super::model::*;
use super::rules::*;
use crate::apps::acidlab::dsp as acid;
use crate::apps::analog_drums::{dsp as drum, kits};
use crate::apps::cairn::engine::{bass_params, Af, Poly, SOUNDS};
use crate::apps::cairn::ideas::Rng;
use crate::clock::{Clock, Snap};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, AtomicU8, Ordering::Relaxed};

pub const MAXB: usize = 256;
const HITS: usize = 32;
/// Notes waiting for their moment (ratchets and nudges). A full queue drops the new note, never blocks.
const PEND: usize = 96;
/// How far ahead of its time a step is found: half a step, in beats.
const LEAD_BEATS: f64 = 0.125;

fn wire_pack(w: &Wire) -> u32 {
    1 | (w.src as u32) << 1 | (w.dst as u32) << 5 | ((w.amt as i32 + 100) as u32) << 10
}
fn wire_unpack(x: u32) -> Option<Wire> {
    if x & 1 == 0 {
        return None;
    }
    let mut w = Wire { src: (x >> 1 & 15) as u8, dst: (x >> 5 & 31) as u8, amt: ((x >> 10 & 0xFF) as i32 - 100) as i8 };
    w.sanitise();
    Some(w)
}

pub struct Shared {
    steps: Vec<AtomicU64>,
    rules: Vec<AtomicU32>,
    wires: [AtomicU32; MAX_WIRES],
    pub len: [AtomicU8; TRACKS],
    pub sound: [AtomicU8; TRACKS],
    pub level: [AtomicU8; TRACKS],
    pan: [AtomicU8; TRACKS],
    pub mute: [AtomicBool; TRACKS],
    pub solo: [AtomicBool; TRACKS],
    pub root: AtomicU8,
    pub scale: AtomicU8,
    pub swing: AtomicU8,
    pub kit: AtomicU8,
    pub lfo: AtomicU8,
    /// What the player's hands and the outside world say, written by the UI thread and the processor.
    pub hand: [Af; 2],
    pub wheel: Af,
    pub jack: [Af; 2],
    /// What the audio thread reports: the step that was last found (-1: stopped), each track's recent activity (0 to 1),
    /// a counter that moves on every hit of a track, the track meters and the master meter.
    pub gstep: AtomicI32,
    pub activity: [Af; TRACKS],
    pub flash: [AtomicU32; TRACKS],
    pub meters: [Af; TRACKS + 1],
    /// The wires' values as the last block saw them (for the screen).
    pub wired: [Af; MAX_WIRES],
    hits: [AtomicU32; HITS],
    hit_head: AtomicU32,
}

impl Shared {
    pub fn new() -> Shared {
        Shared {
            steps: (0..TRACKS * MAXLEN).map(|_| AtomicU64::new(0)).collect(),
            rules: (0..TRACKS * MAX_RULES).map(|_| AtomicU32::new(0)).collect(),
            wires: std::array::from_fn(|_| AtomicU32::new(0)),
            len: std::array::from_fn(|_| AtomicU8::new(16)),
            sound: std::array::from_fn(|_| AtomicU8::new(0)),
            level: std::array::from_fn(|_| AtomicU8::new(80)),
            pan: std::array::from_fn(|_| AtomicU8::new(8)),
            mute: std::array::from_fn(|_| AtomicBool::new(false)),
            solo: std::array::from_fn(|_| AtomicBool::new(false)),
            root: AtomicU8::new(0),
            scale: AtomicU8::new(1),
            swing: AtomicU8::new(0),
            kit: AtomicU8::new(3),
            lfo: AtomicU8::new(2),
            hand: [Af::new(0.0), Af::new(0.0)],
            wheel: Af::new(0.0),
            jack: [Af::new(0.0), Af::new(0.0)],
            gstep: AtomicI32::new(-1),
            activity: std::array::from_fn(|_| Af::new(0.0)),
            flash: std::array::from_fn(|_| AtomicU32::new(0)),
            meters: std::array::from_fn(|_| Af::new(0.0)),
            wired: std::array::from_fn(|_| Af::new(0.0)),
            hits: std::array::from_fn(|_| AtomicU32::new(0)),
            hit_head: AtomicU32::new(0),
        }
    }

    pub fn step(&self, track: usize, i: usize) -> Step {
        Step::unpack(self.steps[track.min(TRACKS - 1) * MAXLEN + i.min(MAXLEN - 1)].load(Relaxed))
    }
    pub fn set_step(&self, track: usize, i: usize, s: Step) {
        self.steps[track.min(TRACKS - 1) * MAXLEN + i.min(MAXLEN - 1)].store(s.pack(), Relaxed);
    }
    pub fn rule(&self, track: usize, i: usize) -> Option<Rule> {
        Rule::unpack(self.rules[track.min(TRACKS - 1) * MAX_RULES + i.min(MAX_RULES - 1)].load(Relaxed))
    }
    pub fn wire(&self, i: usize) -> Option<Wire> {
        wire_unpack(self.wires[i.min(MAX_WIRES - 1)].load(Relaxed))
    }
    pub fn pan(&self, track: usize) -> i32 {
        self.pan[track.min(TRACKS - 1)].load(Relaxed) as i32 - 8
    }

    /// Copies the whole project in. Cheap enough to call after any edit.
    pub fn publish(&self, p: &Project) {
        for (t, tr) in p.tracks.iter().enumerate().take(TRACKS) {
            for i in 0..MAXLEN {
                self.set_step(t, i, tr.steps.get(i).copied().unwrap_or_default());
            }
            for i in 0..MAX_RULES {
                self.rules[t * MAX_RULES + i].store(tr.rules.get(i).map_or(0, |r| r.pack()), Relaxed);
            }
            self.len[t].store(tr.len.clamp(1, MAXLEN as u8), Relaxed);
            self.sound[t].store(tr.sound, Relaxed);
            self.level[t].store(tr.level, Relaxed);
            self.pan[t].store((tr.pan as i32 + 8) as u8, Relaxed);
            self.mute[t].store(tr.mute, Relaxed);
            self.solo[t].store(tr.solo, Relaxed);
        }
        for i in 0..MAX_WIRES {
            self.wires[i].store(p.wires.get(i).map_or(0, wire_pack), Relaxed);
        }
        self.root.store(p.root % 12, Relaxed);
        self.scale.store(p.scale, Relaxed);
        self.swing.store(p.swing, Relaxed);
        self.kit.store(p.kit, Relaxed);
        self.lfo.store(p.lfo, Relaxed);
    }

    /// A note played from the screen (a step just switched on), heard at once. The engine turns it into the same sound
    /// the step makes.
    pub fn audition(&self, track: usize, deg: i32) {
        let code = 1 << 31 | (track as u32 & 7) << 16 | ((deg + 64).clamp(0, 127) as u32) << 8 | 100;
        let h = self.hit_head.load(Relaxed);
        self.hits[(h as usize) % HITS].store(code, Relaxed);
        self.hit_head.store(h.wrapping_add(1), Relaxed);
    }
    fn take_hit(&self, tail: &mut u32) -> Option<(usize, i32, u8)> {
        let head = self.hit_head.load(Relaxed);
        if head.wrapping_sub(*tail) > HITS as u32 {
            *tail = head.wrapping_sub(HITS as u32);
        }
        if *tail == head {
            return None;
        }
        let code = self.hits[(*tail as usize) % HITS].load(Relaxed);
        *tail = tail.wrapping_add(1);
        (code >> 31 == 1).then(|| (((code >> 16) & 7) as usize % TRACKS, ((code >> 8) & 0xFF) as i32 - 64, (code & 0x7F) as u8))
    }

    /// The project as the engine holds it now (what a test or an export compares).
    pub fn read_back(&self) -> Project {
        let mut p = Project::default();
        for t in 0..TRACKS {
            let tr = &mut p.tracks[t];
            tr.len = self.len[t].load(Relaxed);
            tr.sound = self.sound[t].load(Relaxed);
            tr.level = self.level[t].load(Relaxed);
            tr.pan = self.pan(t) as i8;
            tr.mute = self.mute[t].load(Relaxed);
            tr.solo = self.solo[t].load(Relaxed);
            for i in 0..MAXLEN {
                tr.steps[i] = self.step(t, i);
            }
            tr.rules = (0..MAX_RULES).filter_map(|i| self.rule(t, i)).collect();
        }
        p.wires = (0..MAX_WIRES).filter_map(|i| self.wire(i)).collect();
        p.root = self.root.load(Relaxed);
        p.scale = self.scale.load(Relaxed);
        p.swing = self.swing.load(Relaxed);
        p.kit = self.kit.load(Relaxed);
        p.lfo = self.lfo.load(Relaxed);
        p
    }
}

// ---------------------------------------------------------------- the wires

/// What the wires add up to, this block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mods {
    /// Added to the swing, as a fraction of a step.
    pub swing: f32,
    /// Added to each track's level (0 to 1 scale).
    pub level: [f32; TRACKS],
    /// Added to the amount of each track's first rule that has one.
    pub rule: [i32; TRACKS],
    /// Added to the chance of every step of each track, in percent.
    pub chance: [i32; TRACKS],
    /// Scale degrees added to each track's notes.
    pub shift: [i32; TRACKS],
}

impl Default for Mods {
    fn default() -> Mods {
        Mods { swing: 0.0, level: [0.0; TRACKS], rule: [0; TRACKS], chance: [0; TRACKS], shift: [0; TRACKS] }
    }
}

/// The value (0 to 1) of a wire's source.
pub fn source_value(src: u8, hand: [f32; 2], wheel: f32, lfo: f32, jack: [f32; 2], follow: &[f32; TRACKS]) -> f32 {
    let v = match src as usize {
        0 => hand[0],
        1 => hand[1],
        2 => wheel,
        3 => lfo,
        4 => jack[0],
        5 => jack[1],
        n => follow[(n - 6).min(TRACKS - 1)],
    };
    if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 }
}

/// Adds one wire into `m`. `span` is how far the track's first amount rule can move (0: none).
pub fn apply_wire(m: &mut Mods, dst: Dst, v: f32, amt: i32, span: i32) {
    let x = v * amt as f32 / 100.0;
    match dst {
        Dst::Swing => m.swing += x * 0.4,
        Dst::Level(t) => m.level[t] += x,
        Dst::RuleAmount(t) => m.rule[t] += (x * span as f32).round() as i32,
        Dst::Chance(t) => m.chance[t] += (x * 100.0).round() as i32,
        Dst::Shift(t) => m.shift[t] += (x * 7.0).round() as i32,
    }
}

// ---------------------------------------------------------------- the engine

#[derive(Clone, Copy)]
struct Pending {
    track: u8,
    /// Samples to wait; the hit sounds when it reaches 0.
    wait: i32,
    vel: u8,
    n: u8,
    midi: [i32; 3],
    hold: i32,
}

const NO_PEND: Pending = Pending { track: 0, wait: 0, vel: 0, n: 0, midi: [0; 3], hold: 0 };

pub struct Engine {
    voices: [drum::Voice; 3],
    noise: drum::Rng,
    bass: acid::Bass,
    bass_hold: i32,
    poly: [Poly; 2],
    limiter: acid::Limiter,
    follow: [f32; TRACKS],
    lvl: [f32; TRACKS],
    pend: [Pending; PEND],
    np: usize,
    rng: Rng,
    next: u64,
    epoch: u64,
    primed: bool,
    was_running: bool,
    hit_tail: u32,
    peak: [f32; TRACKS + 1],
    sr: f32,
    pub mods: Mods,
    /// Steps found since the engine was built (tests).
    pub steps_played: u64,
    /// Notes dropped because the queue was full (tests).
    pub dropped: u32,
}

impl Engine {
    /// Not for the audio thread (the voices are built here), but nothing after it allocates.
    pub fn new(sr: f32) -> Engine {
        Engine {
            voices: std::array::from_fn(|i| drum::Voice::new(0x5EED + i as u32 * 7919)),
            noise: drum::Rng::new(0xC0FFEE),
            bass: acid::Bass::new(sr),
            bass_hold: 0,
            poly: [Poly::new(), Poly::new()],
            limiter: acid::Limiter::new(),
            follow: [0.0; TRACKS],
            lvl: [0.0; TRACKS],
            pend: [NO_PEND; PEND],
            np: 0,
            rng: Rng::new(0x0057_EAFE),
            next: 0,
            epoch: 0,
            primed: false,
            was_running: false,
            hit_tail: 0,
            peak: [0.0; TRACKS + 1],
            sr,
            mods: Mods::default(),
            steps_played: 0,
            dropped: 0,
        }
    }

    pub fn set_rate(&mut self, sr: f32) {
        self.sr = sr;
        self.bass.set_sr(sr);
    }

    fn audible(sh: &Shared, track: usize) -> bool {
        if sh.mute[track].load(Relaxed) {
            return false;
        }
        let any_solo = sh.solo.iter().any(|s| s.load(Relaxed));
        !any_solo || sh.solo[track].load(Relaxed)
    }

    /// The wires, worked out once a block.
    fn compute_mods(&mut self, sh: &Shared, beat: f64) {
        let mut m = Mods::default();
        let lfo_beats = LFO_BEATS[(sh.lfo.load(Relaxed) as usize).min(LFO_BEATS.len() - 1)] as f64;
        let lfo = (0.5 + 0.5 * (std::f64::consts::TAU * beat / lfo_beats).sin()) as f32;
        let hand = [sh.hand[0].get(), sh.hand[1].get()];
        let jack = [sh.jack[0].get(), sh.jack[1].get()];
        for i in 0..MAX_WIRES {
            let Some(w) = sh.wire(i) else {
                sh.wired[i].set(0.0);
                continue;
            };
            let v = source_value(w.src, hand, sh.wheel.get(), lfo, jack, &self.follow);
            sh.wired[i].set(v);
            let dst = Dst::from_code(w.dst);
            let span = if let Dst::RuleAmount(t) = dst {
                let mut rs = [Rule::new(RuleKind::Reverse); MAX_RULES];
                let mut n = 0;
                for k in 0..MAX_RULES {
                    if let Some(r) = sh.rule(t, k) {
                        rs[n] = r;
                        n += 1;
                    }
                }
                amount_target(&rs[..n]).map_or(0, |k| rs[k].kind.wire_span())
            } else {
                0
            };
            apply_wire(&mut m, dst, v, w.amt as i32, span);
        }
        self.mods = m;
    }

    fn swing_now(&self, sh: &Shared) -> f32 {
        (sh.swing.load(Relaxed) as f32 / 100.0 + self.mods.swing).clamp(0.0, 0.4)
    }

    /// The step to find at this beat, if any (half a step ahead of its time).
    fn poll(&mut self, snap: &Snap, beat: f64, swing: f32) -> Option<u64> {
        if !snap.running {
            return None;
        }
        if !self.primed || snap.epoch != self.epoch {
            self.primed = true;
            self.epoch = snap.epoch;
            let (s, _) = Clock::step_at(beat, 4, swing);
            self.next = if (beat * 4.0).fract() < 1e-6 { s } else { s + 1 };
        }
        let (ahead, _) = Clock::step_at(beat + LEAD_BEATS, 4, swing);
        if ahead >= self.next {
            let g = self.next;
            self.next += 1;
            Some(g)
        } else {
            None
        }
    }

    fn queue(&mut self, p: Pending) {
        if self.np < PEND {
            self.pend[self.np] = p;
            self.np += 1;
        } else {
            self.dropped += 1;
        }
    }

    /// Plans every hit of step `g`: reads the pattern, applies the rules and the wires, draws the chance, queues the hits.
    fn on_step(&mut self, sh: &Shared, g: u64, beat: f64, bpm: f32, swing: f32) {
        self.steps_played += 1;
        sh.gstep.store(g.min(i32::MAX as u64) as i32, Relaxed);
        let spb = self.sr as f64 * 60.0 / bpm.max(1.0) as f64;
        let step_samples = spb / 4.0;
        let due_beat = (g as f64 + (g % 2) as f64 * swing as f64) / 4.0;
        let base = ((due_beat - beat) * spb).max(0.0);
        let root = sh.root.load(Relaxed);
        let scale = sh.scale.load(Relaxed);
        for t in 0..TRACKS {
            if !Self::audible(sh, t) {
                continue;
            }
            let len = (sh.len[t].load(Relaxed) as usize).clamp(1, MAXLEN);
            let ti = (g % len as u64) as usize;
            let lp = g / len as u64;
            let mut stored = EMPTY;
            for i in 0..len {
                stored[i] = sh.step(t, i);
            }
            let mut rules = [Rule::new(RuleKind::Reverse); MAX_RULES];
            let mut nr = 0;
            for k in 0..MAX_RULES {
                if let Some(r) = sh.rule(t, k) {
                    rules[nr] = r;
                    nr += 1;
                }
            }
            let mut eff = EMPTY;
            effective(&stored, len, &rules[..nr], self.mods.rule[t], &mut eff);
            let s = eff[ti];
            if !fires(&s, lp, self.mods.chance[t], &mut self.rng) {
                continue;
            }
            let n = s.ratchet.clamp(1, 4) as usize;
            let note_steps = if t == 4 { 2.0 } else { 1.0 };
            let hold = ((step_samples * note_steps / n as f64) * 0.92).max(64.0) as i32;
            let mut degs = [0i32; 3];
            let nd = if is_drum(t) { 0 } else { degrees_of(t, s.deg as i32 + self.mods.shift[t], &mut degs) };
            let mut midi = [0i32; 3];
            for k in 0..nd {
                midi[k] = midi_of(t, root, scale, degs[k]);
            }
            for k in 0..n {
                let (off, vel) = hit_of(&s, k);
                let wait = (base + off as f64 * step_samples).max(0.0) as i32;
                self.queue(Pending { track: t as u8, wait, vel, n: nd as u8, midi, hold });
            }
        }
        let _ = scale;
    }

    fn fire_drum(&mut self, sh: &Shared, t: usize, vel: u8) {
        let kit = kits::Kit::from_index(sh.kit.load(Relaxed) as usize % 6);
        let sound = (sh.sound[t].load(Relaxed) as usize).min(SOUND_COUNT - 1);
        let v = DRUM_VOICES[t][sound];
        let acc = if vel >= 100 { 1.0 } else { 0.0 };
        let rec = kits::recipe(kit, v, [0.5, 0.5, 0.5, 0.5], acc);
        self.voices[t].trigger(&rec, (vel.max(20) as f32 / 100.0).min(1.3), 0.0, self.sr);
    }

    fn fire(&mut self, sh: &Shared, p: Pending) {
        let t = (p.track as usize).min(TRACKS - 1);
        self.follow[t] = 1.0;
        sh.flash[t].fetch_add(1, Relaxed);
        if is_drum(t) {
            self.fire_drum(sh, t, p.vel);
            return;
        }
        let v = (p.vel.max(20) as f32 / 110.0).min(1.2);
        if t == 3 {
            self.bass.note_on(p.midi[0] as f32, p.vel >= 100, false);
            self.bass_hold = p.hold.max(1);
        } else {
            for k in 0..(p.n as usize).min(3) {
                self.poly[t - 4].note_on(p.midi[k], v, 1, p.hold.max(1));
            }
        }
    }

    fn all_off(&mut self) {
        for p in self.poly.iter_mut() {
            p.release_all();
        }
        self.bass.gate_off();
        self.bass_hold = 0;
        self.np = 0;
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
                sh.gstep.store(-1, Relaxed);
                self.primed = false;
            }
            self.was_running = false;
        } else {
            self.was_running = true;
        }
        // notes played from the screen
        while let Some((t, deg, vel)) = sh.take_hit(&mut self.hit_tail) {
            let mut midi = [0i32; 3];
            let mut degs = [0i32; 3];
            let nd = if is_drum(t) { 0 } else { degrees_of(t, deg, &mut degs) };
            for k in 0..nd {
                midi[k] = midi_of(t, sh.root.load(Relaxed), sh.scale.load(Relaxed), degs[k]);
            }
            let hold = (0.3 * self.sr) as i32;
            self.fire(sh, Pending { track: t as u8, wait: 0, vel: vel.max(60), n: nd as u8, midi, hold });
        }
        self.compute_mods(sh, snap.beat);
        let swing = self.swing_now(sh);
        let sounds = [SOUNDS[0][(sh.sound[4].load(Relaxed) as usize).min(SOUND_COUNT - 1)], SOUNDS[1][(sh.sound[5].load(Relaxed) as usize).min(SOUND_COUNT - 1)]];
        let bp = bass_params(sh.sound[3].load(Relaxed));
        let glide = 1.0 - (-1.0 / (0.02 * self.sr)).exp();
        let mut target = [0.0f32; TRACKS];
        let mut angle = [0.0f32; TRACKS];
        for t in 0..TRACKS {
            let lv = (sh.level[t].load(Relaxed) as f32 / 100.0 + self.mods.level[t]).clamp(0.0, 1.0);
            target[t] = if Self::audible(sh, t) { lv } else { 0.0 };
            angle[t] = (sh.pan(t) as f32 + 8.0) / 16.0 * std::f32::consts::FRAC_PI_2;
        }
        let decay = (-(n as f32) / (0.25 * self.sr)).exp();
        let bpm = snap.bpm;
        for i in 0..n {
            for t in 0..TRACKS {
                self.lvl[t] += (target[t] - self.lvl[t]) * glide;
            }
            if snap.running {
                let beat = snap.beat_at(i, sr);
                if let Some(g) = self.poll(snap, beat, swing) {
                    self.on_step(sh, g, beat, bpm, swing);
                }
            }
            // notes whose moment has come
            let mut k = 0;
            while k < self.np {
                if self.pend[k].wait <= 0 {
                    let p = self.pend[k];
                    self.np -= 1;
                    self.pend[k] = self.pend[self.np];
                    self.fire(sh, p);
                } else {
                    self.pend[k].wait -= 1;
                    k += 1;
                }
            }
            if self.bass_hold > 0 {
                self.bass_hold -= 1;
                if self.bass_hold == 0 {
                    self.bass.gate_off();
                }
            }
            let mut tl = [0.0f32; TRACKS];
            for t in 0..3 {
                tl[t] = self.voices[t].tick(self.sr, &mut self.noise) * 0.9;
            }
            tl[3] = self.bass.render(&bp) * 0.8;
            tl[4] = self.poly[0].tick(&sounds[0], self.sr);
            tl[5] = self.poly[1].tick(&sounds[1], self.sr);
            let (mut ml, mut mr) = (0.0f32, 0.0f32);
            for t in 0..TRACKS {
                let s = tl[t] * self.lvl[t];
                self.peak[t] = self.peak[t].max(s.abs());
                ml += s * angle[t].cos() * 1.414;
                mr += s * angle[t].sin() * 1.414;
            }
            let (ol, or) = self.limiter.process(ml * 0.9, mr * 0.9, 0.95, 0.0006);
            let (ol, or) = (if ol.is_finite() { ol } else { 0.0 }, if or.is_finite() { or } else { 0.0 });
            self.peak[TRACKS] = self.peak[TRACKS].max(ol.abs().max(or.abs()));
            l[i] = ol;
            r[i] = or;
        }
        for t in 0..TRACKS {
            self.follow[t] *= decay;
            sh.activity[t].set(self.follow[t]);
        }
        for t in 0..=TRACKS {
            let old = sh.meters[t].get();
            sh.meters[t].set(if self.peak[t] > old { self.peak[t] } else { old * 0.9 });
            self.peak[t] = 0.0;
        }
    }

    /// True while anything still sounds (a tail, a note, a hit).
    pub fn ringing(&self) -> bool {
        self.np > 0 || self.poly.iter().any(|p| p.busy()) || !self.bass.idle() || self.voices.iter().any(|v| v.active)
    }
}

/// Renders `steps` steps of the pattern through the same engine the audio thread runs, then lets the tail ring out.
/// Deterministic: the same pattern always gives the same frames. Not for the audio thread (it allocates the result).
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

/// What step `g` of a track plays, worked out the way the engine does (rules, then condition and chance), with a fixed
/// draw: the pure half of `Engine::on_step`, for tests and the screen. `Some((hits, midi notes of a hit))`.
pub fn plan_step(p: &Project, track: usize, g: u64, rng: &mut Rng, mods: &Mods) -> Option<(usize, [i32; 3], usize)> {
    let tr = &p.tracks[track];
    let len = tr.len.clamp(1, MAXLEN as u8) as usize;
    let mut eff = EMPTY;
    effective(&tr.steps, len, &tr.rules, mods.rule[track], &mut eff);
    let s = eff[(g % len as u64) as usize];
    if !fires(&s, g / len as u64, mods.chance[track], rng) {
        return None;
    }
    let mut degs = [0i32; 3];
    let nd = if is_drum(track) { 0 } else { degrees_of(track, s.deg as i32 + mods.shift[track], &mut degs) };
    let mut midi = [0i32; 3];
    for k in 0..nd {
        midi[k] = midi_of(track, p.root, p.scale, degs[k]);
    }
    Some((s.ratchet.clamp(1, 4) as usize, midi, nd))
}
