//! Runnel's audio: everything the audio thread does, and the shared store it reads.
//!
//! Real-time rules: `Shared` is built on the UI thread and holds only atomics; the audio thread reads them and never
//! locks, allocates or frees (the `Engine`, its voices and its room are built before the first block). A project is
//! copied into `Shared` with `publish` (a step is one 64-bit atomic, so an edit is heard on the next row and a
//! half-written step can not be heard).
//!
//! What plays what (reused, with no new synthesis):
//! * DRUMS: the Analog Drums voices and kits (`analog_drums::dsp::Voice`, `kits::recipe`), four per track.
//! * BASS: the Acid Lab bass voice (`acidlab::dsp::Bass`), one per track.
//! * KEYS, LEAD, PLUCK: Cairn's six-voice poly (`cairn::engine::Poly`, built from Acid Lab's oscillator and ladder),
//!   one of each per track.
//! * The shared small room (`szyk_kit::Room`) for SPACE and Acid Lab's limiter on the master.
//!
//! Time. The project clock gives rows (sixteenths, with the song's swing). Inside a row the engine counts six ticks
//! from the sample counter; the effect commands live on those ticks. A track is monophonic: a new note, or a note-off,
//! ends the one before it.

use super::model::*;
use crate::apps::acidlab::dsp as acid;
use crate::apps::analog_drums::{dsp as drum, kits};
use crate::apps::cairn::engine::{bass_params, Af, Poly, SOUNDS};
use crate::apps::szyk_kit::Room;
use crate::clock::{Snap, StepFollower};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, AtomicU8, Ordering::Relaxed};

pub const MAXB: usize = 256;
const HITS: usize = 64;
/// Drum voices a track can have sounding at once.
const DV: usize = 4;
const NO_DRUM: u8 = 255;

pub struct Shared {
    cells: Vec<AtomicU64>,
    lens: [AtomicU8; PATTERNS],
    order: [AtomicU8; MAX_ORDER],
    order_n: AtomicU8,
    pub song_mode: AtomicBool,
    pub pat: AtomicU8,
    inst: Vec<AtomicU32>,
    pub level: [Af; TRACKS],
    pub pan: [Af; TRACKS],
    pub mute: [AtomicBool; TRACKS],
    pub solo: [AtomicBool; TRACKS],
    pub swing: Af,
    pub space: Af,
    pub master: Af,
    pub kit: AtomicU8,
    // what the audio thread reports
    /// The row of the pattern that played last (-1: stopped).
    pub pos_row: AtomicI32,
    /// The place in the order list (-1: the pattern loops, or stopped).
    pub pos_order: AtomicI32,
    pub pos_pat: AtomicI32,
    pub meters: [Af; TRACKS + 1],
    hits: [AtomicU64; HITS],
    hit_head: AtomicU32,
}

impl Shared {
    pub fn new() -> Shared {
        Shared {
            cells: (0..PATTERNS * MAX_ROWS * TRACKS).map(|_| AtomicU64::new(0)).collect(),
            lens: std::array::from_fn(|_| AtomicU8::new(32)),
            order: std::array::from_fn(|_| AtomicU8::new(0)),
            order_n: AtomicU8::new(1),
            song_mode: AtomicBool::new(false),
            pat: AtomicU8::new(0),
            inst: (0..TRACKS * SLOTS).map(|_| AtomicU32::new(0)).collect(),
            level: std::array::from_fn(|_| Af::new(0.8)),
            pan: std::array::from_fn(|_| Af::new(0.5)),
            mute: std::array::from_fn(|_| AtomicBool::new(false)),
            solo: std::array::from_fn(|_| AtomicBool::new(false)),
            swing: Af::new(0.0),
            space: Af::new(0.2),
            master: Af::new(0.8),
            kit: AtomicU8::new(3),
            pos_row: AtomicI32::new(-1),
            pos_order: AtomicI32::new(-1),
            pos_pat: AtomicI32::new(-1),
            meters: std::array::from_fn(|_| Af::new(0.0)),
            hits: std::array::from_fn(|_| AtomicU64::new(0)),
            hit_head: AtomicU32::new(0),
        }
    }

    fn idx(pat: usize, row: usize, track: usize) -> usize {
        (pat.min(PATTERNS - 1) * MAX_ROWS + row.min(MAX_ROWS - 1)) * TRACKS + track.min(TRACKS - 1)
    }
    pub fn cell(&self, pat: usize, row: usize, track: usize) -> Step {
        Step::unpack(self.cells[Self::idx(pat, row, track)].load(Relaxed))
    }
    pub fn set_cell(&self, pat: usize, row: usize, track: usize, s: Step) {
        self.cells[Self::idx(pat, row, track)].store(s.pack(), Relaxed);
    }
    pub fn len_of(&self, pat: usize) -> usize {
        (self.lens[pat.min(PATTERNS - 1)].load(Relaxed) as usize).clamp(1, MAX_ROWS)
    }
    pub fn order_at(&self, i: usize) -> usize {
        self.order[i.min(MAX_ORDER - 1)].load(Relaxed) as usize % PATTERNS
    }
    pub fn order_len(&self) -> usize {
        (self.order_n.load(Relaxed) as usize).min(MAX_ORDER)
    }
    pub fn instrument(&self, track: usize, slot: u8) -> Instrument {
        Instrument::unpack(self.inst[track.min(TRACKS - 1) * SLOTS + (slot.max(1) as usize - 1).min(SLOTS - 1)].load(Relaxed))
    }
    pub fn set_instrument(&self, track: usize, slot: usize, i: Instrument) {
        self.inst[track.min(TRACKS - 1) * SLOTS + slot.min(SLOTS - 1)].store(i.pack(), Relaxed);
    }

    /// Copies everything but the steps (cheap: call it after any edit).
    pub fn publish_settings(&self, p: &Project) {
        self.swing.set(p.swing);
        self.space.set(p.space);
        self.master.set(p.master);
        self.kit.store(p.kit, Relaxed);
        for t in 0..TRACKS {
            self.level[t].set(p.level[t]);
            self.pan[t].set(p.pan[t]);
            self.mute[t].store(p.mute[t], Relaxed);
            self.solo[t].store(p.solo[t], Relaxed);
            for s in 0..SLOTS {
                self.set_instrument(t, s, p.inst[t][s]);
            }
        }
        for i in 0..PATTERNS {
            self.lens[i].store(p.patterns[i].len, Relaxed);
        }
        for (i, o) in p.order.iter().take(MAX_ORDER).enumerate() {
            self.order[i].store(*o, Relaxed);
        }
        self.order_n.store(p.order.len().min(MAX_ORDER) as u8, Relaxed);
        self.song_mode.store(p.song_mode, Relaxed);
        self.pat.store(p.pat, Relaxed);
    }
    pub fn publish_pattern(&self, p: &Project, pat: usize) {
        let pt = p.pattern(pat);
        for (r, row) in pt.rows.iter().enumerate() {
            for (t, s) in row.iter().enumerate() {
                self.set_cell(pat, r, t, *s);
            }
        }
        self.lens[pat.min(PATTERNS - 1)].store(pt.len, Relaxed);
    }
    pub fn publish(&self, p: &Project) {
        for pat in 0..PATTERNS {
            self.publish_pattern(p, pat);
        }
        self.publish_settings(p);
    }

    /// A note played from the screen, heard at once (slot 1..=8).
    pub fn hit(&self, track: usize, slot: u8, note: u8, vel: u8) {
        let code = 1u64 << 63 | (track as u64 & 7) << 24 | (slot as u64) << 16 | (note as u64) << 8 | vel.min(127) as u64;
        let h = self.hit_head.load(Relaxed);
        self.hits[(h as usize) % HITS].store(code, Relaxed);
        self.hit_head.store(h.wrapping_add(1), Relaxed);
    }
    pub(super) fn take_hit(&self, tail: &mut u32) -> Option<(usize, u8, u8, u8)> {
        let head = self.hit_head.load(Relaxed);
        if head.wrapping_sub(*tail) > HITS as u32 {
            *tail = head.wrapping_sub(HITS as u32);
        }
        if *tail == head {
            return None;
        }
        let code = self.hits[(*tail as usize) % HITS].load(Relaxed);
        *tail = tail.wrapping_add(1);
        (code >> 63 == 1).then(|| (((code >> 24) & 7) as usize, ((code >> 16) & 0xFF) as u8, ((code >> 8) & 0xFF) as u8, (code & 0x7F) as u8))
    }
}

/// Where a step of the transport lands in the project.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Loc {
    /// The place in the order list, or -1 when one pattern loops.
    pub order: i32,
    pub pat: usize,
    pub row: usize,
    pub song_row: usize,
}

/// Which pattern and row the transport's step number is on: the pattern looping, or the song.
pub fn locate(sh: &Shared, step: u64) -> Loc {
    let n = sh.order_len();
    if !sh.song_mode.load(Relaxed) || n == 0 {
        let pat = sh.pat.load(Relaxed) as usize % PATTERNS;
        let len = sh.len_of(pat) as u64;
        return Loc { order: -1, pat, row: (step % len) as usize, song_row: step as usize };
    }
    let total: u64 = (0..n).map(|i| sh.len_of(sh.order_at(i)) as u64).sum();
    let p = step % total.max(1);
    let mut at = 0u64;
    for i in 0..n {
        let pat = sh.order_at(i);
        let len = sh.len_of(pat) as u64;
        if p < at + len {
            return Loc { order: i as i32, pat, row: (p - at) as usize, song_row: p as usize };
        }
        at += len;
    }
    Loc { order: 0, pat: 0, row: 0, song_row: 0 }
}

#[derive(Clone, Copy)]
struct Chan {
    /// The instrument slot in force (0: none yet, which means slot 1).
    slot: u8,
    inst: Instrument,
    /// The note of this row, the velocity, and the pitch that sounded last (for a slide).
    note: u8,
    vel: f32,
    last_midi: i32,
    fx: u8,
    param: u8,
    pending: bool,
    arp: [i32; 3],
    arp_off: f32,
    retrig_gain: f32,
    /// Semitones left of a slide (the pitch starts that far away from the note and runs to it).
    slide_left: f32,
    slide_rate: f32,
    bass_hold: i32,
    bass_patch: u8,
    poly_patch: [u8; 3],
    dv_next: usize,
    dv_id: [u8; DV],
    silenced: bool,
}

impl Chan {
    fn new() -> Chan {
        Chan {
            slot: 0,
            inst: Instrument::default(),
            note: 0,
            vel: 0.0,
            last_midi: -1,
            fx: 0,
            param: 0,
            pending: false,
            arp: [0; 3],
            arp_off: 0.0,
            retrig_gain: 1.0,
            slide_left: 0.0,
            slide_rate: 0.0,
            bass_hold: 0,
            bass_patch: 0,
            poly_patch: [0; 3],
            dv_next: 0,
            dv_id: [NO_DRUM; DV],
            silenced: false,
        }
    }
}

pub struct Engine {
    chan: [Chan; TRACKS],
    voices: Vec<drum::Voice>,
    noise: drum::Rng,
    bass: Vec<acid::Bass>,
    poly: Vec<Poly>,
    room: Room,
    limiter: acid::Limiter,
    follower: StepFollower,
    was_running: bool,
    hit_tail: u32,
    rng: u32,
    pub steps_played: u64,
    /// Notes sounded per track (a counter for the tests and the screen; it costs one add).
    pub fired: [u32; TRACKS],
    peak: [f32; TRACKS + 1],
    sr: f32,
    swing: f32,
    /// Samples since the last row, the tick the row is on, and the nominal length of a row in samples.
    fading: bool,
    fade: f32,
    since: f32,
    tick_idx: u32,
    row_samples: f32,
    sm: [f32; 2],
}

impl Engine {
    /// Not for the audio thread: it allocates the voices and the room.
    pub fn new(sr: f32) -> Engine {
        Engine {
            chan: [Chan::new(); TRACKS],
            voices: (0..TRACKS * DV).map(|i| drum::Voice::new(0x5EED + i as u32 * 7919)).collect(),
            noise: drum::Rng::new(0xC0FFEE),
            bass: (0..TRACKS).map(|_| acid::Bass::new(sr)).collect(),
            poly: (0..TRACKS * 3).map(|_| Poly::new()).collect(),
            room: Room::new(sr),
            limiter: acid::Limiter::new(),
            follower: StepFollower::default(),
            was_running: false,
            hit_tail: 0,
            rng: 0x2545_F491,
            steps_played: 0,
            fired: [0; TRACKS],
            peak: [0.0; TRACKS + 1],
            sr,
            swing: 0.0,
            fading: false,
            fade: 1.0,
            since: 0.0,
            tick_idx: 0,
            row_samples: sr * 60.0 / 400.0,
            sm: [0.2, 0.8],
        }
    }

    pub fn set_rate(&mut self, sr: f32) {
        self.sr = sr;
        for b in self.bass.iter_mut() {
            b.set_sr(sr);
        }
        self.room.set_rate(sr);
    }

    fn unit(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng >> 8) as f32 / 16_777_216.0
    }

    fn audible(sh: &Shared, track: usize) -> bool {
        if sh.mute[track].load(Relaxed) {
            return false;
        }
        let any_solo = sh.solo.iter().any(|s| s.load(Relaxed));
        !any_solo || sh.solo[track].load(Relaxed)
    }

    fn apply_bend(&mut self, t: usize) {
        let c = &self.chan[t];
        let ratio = ((c.slide_left + c.arp_off) / 12.0).exp2();
        for k in 0..3 {
            self.poly[t * 3 + k].bend = ratio;
        }
    }

    fn release(&mut self, t: usize) {
        for k in 0..3 {
            self.poly[t * 3 + k].release_all();
        }
        self.bass[t].gate_off();
        self.chan[t].pending = false;
        self.chan[t].bass_hold = 0;
    }

    /// Sounds a note on a track. `slide` glides from the last pitch; `hold` (samples) is for a note played from the screen.
    fn fire(&mut self, sh: &Shared, t: usize, note: u8, ins: Instrument, vel: f32, slide: bool, hold: i32) {
        let sr = self.sr;
        let vel = vel.clamp(0.02, 1.25);
        self.fired[t] = self.fired[t].wrapping_add(1);
        match ins.kind {
            KIND_DRUM => {
                let kit = kits::Kit::from_index(sh.kit.load(Relaxed) as usize % 6);
                let patch = (ins.patch as usize).min(15);
                let dial = (0.5 + ins.tune as f32 / 48.0).clamp(0.0, 1.0);
                let rec = kits::recipe(kit, patch, [dial, 0.5, 0.5, 0.5], if vel > 0.9 { 1.0 } else { 0.0 });
                if let Some(c) = kits::chokes(patch) {
                    for i in 0..DV {
                        if self.chan[t].dv_id[i] == c as u8 {
                            self.voices[t * DV + i].choke(sr);
                        }
                    }
                }
                let i = self.chan[t].dv_next % DV;
                self.chan[t].dv_next = (i + 1) % DV;
                self.chan[t].dv_id[i] = patch as u8;
                self.voices[t * DV + i].trigger(&rec, (vel * 1.1).min(1.3), 0.0, sr);
            }
            KIND_BASS => {
                let midi = note as i32 + ins.tune as i32;
                self.chan[t].bass_patch = ins.patch;
                self.bass[t].note_on(midi as f32, vel >= 0.95, slide);
                self.chan[t].bass_hold = hold;
                self.chan[t].last_midi = midi;
            }
            k => {
                let kind = (k - 3).min(2) as usize;
                let midi = note as i32 + ins.tune as i32;
                for j in 0..3 {
                    self.poly[t * 3 + j].release_all();
                }
                self.chan[t].poly_patch[kind] = ins.patch;
                let from = self.chan[t].last_midi;
                if slide && from > 0 {
                    let c = &mut self.chan[t];
                    c.slide_left = (from - midi) as f32;
                    let ticks = c.param.max(1) as f32;
                    c.slide_rate = c.slide_left.abs() / (ticks * self.row_samples / TICKS as f32).max(1.0);
                } else {
                    self.chan[t].slide_left = 0.0;
                }
                self.apply_bend(t);
                self.poly[t * 3 + kind].note_on(midi, vel * 0.9, 1_000_000, hold);
                self.chan[t].last_midi = midi;
            }
        }
    }

    fn on_step(&mut self, sh: &Shared, step: u64) {
        let loc = locate(sh, step);
        self.steps_played += 1;
        self.since = 0.0;
        self.tick_idx = 0;
        sh.pos_row.store(loc.row as i32, Relaxed);
        sh.pos_order.store(loc.order, Relaxed);
        sh.pos_pat.store(loc.pat as i32, Relaxed);
        for p in self.poly.iter_mut() {
            p.step_tick();
        }
        for t in 0..TRACKS {
            if !Self::audible(sh, t) {
                if !self.chan[t].silenced {
                    self.chan[t].silenced = true;
                    self.release(t);
                }
                self.chan[t].fx = 0;
                continue;
            }
            self.chan[t].silenced = false;
            let s = sh.cell(loc.pat, loc.row, t);
            {
                let c = &mut self.chan[t];
                c.fx = 0;
                c.pending = false;
                c.arp_off = 0.0;
                c.retrig_gain = 1.0;
            }
            if s.note == NOTE_OFF {
                self.release(t);
                continue;
            }
            if s.inst >= 1 {
                self.chan[t].slot = s.inst.min(SLOTS as u8);
            }
            if s.note == 0 {
                continue;
            }
            let slot = self.chan[t].slot.max(1);
            let ins = sh.instrument(t, slot);
            if ins.kind == KIND_EMPTY {
                continue;
            }
            if s.fx == FX_CHANCE && self.unit() >= s.param as f32 / 255.0 {
                continue;
            }
            let v = if s.vol == 0 { 1.0 } else { s.vol as f32 / VOL_MAX as f32 };
            let vel = ins.vol as f32 / VOL_MAX as f32 * v;
            {
                let c = &mut self.chan[t];
                c.inst = ins;
                c.note = s.note;
                c.vel = vel;
                c.fx = s.fx;
                c.param = s.param;
                if s.fx == FX_ARP {
                    c.arp = [0, (s.param >> 4) as i32, (s.param & 15) as i32];
                }
            }
            if s.fx == FX_DELAY && s.param >= 1 {
                self.chan[t].pending = true;
            } else {
                self.fire(sh, t, s.note, ins, vel, s.fx == FX_SLIDE, 0);
            }
        }
    }

    fn on_tick(&mut self, sh: &Shared) {
        let k = self.tick_idx;
        for t in 0..TRACKS {
            let c = self.chan[t];
            if c.fx == FX_NONE || c.silenced {
                continue;
            }
            match c.fx {
                FX_DELAY if c.pending && k == c.param.max(1) as u32 => {
                    self.chan[t].pending = false;
                    self.fire(sh, t, c.note, c.inst, c.vel, false, 0);
                }
                FX_CUT if k == c.param.max(1) as u32 => self.release(t),
                FX_RETRIG if k % retrig_interval(c.param) == 0 => {
                    let g = (c.retrig_gain * (1.0 - (c.param >> 4) as f32 * 0.06)).max(0.05);
                    self.chan[t].retrig_gain = g;
                    self.fire(sh, t, c.note, c.inst, c.vel * g, false, 0);
                }
                FX_ARP => {
                    let off = c.arp[(k % 3) as usize];
                    self.chan[t].arp_off = off as f32;
                    if c.inst.kind == KIND_BASS {
                        self.bass[t].note_on((c.note as i32 + c.inst.tune as i32 + off) as f32, false, true);
                    } else {
                        self.apply_bend(t);
                    }
                }
                _ => {}
            }
        }
    }

    /// Silences every voice at once (after the stop fade has run).
    fn kill_all(&mut self) {
        for t in 0..TRACKS {
            for k in 0..3 {
                self.poly[t * 3 + k].kill();
            }
            self.bass[t].kill();
            for i in 0..DV {
                self.voices[t * DV + i].active = false;
            }
            self.chan[t].dv_id = [NO_DRUM; DV];
        }
    }

    fn all_off(&mut self, sh: &Shared) {
        for t in 0..TRACKS {
            self.release(t);
            self.bass[t].kill();
            let c = &mut self.chan[t];
            c.fx = 0;
            c.slide_left = 0.0;
            c.arp_off = 0.0;
            c.last_midi = -1;
            c.slot = 0;
            for i in 0..DV {
                self.voices[t * DV + i].choke(self.sr);
            }
            self.apply_bend(t);
        }
        let _ = sh;
    }

    /// Renders `l.len()` frames (at most `MAXB`) at the transport state `snap`.
    pub fn render(&mut self, sh: &Shared, snap: &Snap, sr: f32, l: &mut [f32], r: &mut [f32]) {
        let n = l.len().min(r.len()).min(MAXB);
        if (sr - self.sr).abs() > 1.0 {
            self.set_rate(sr);
        }
        if !snap.running {
            if self.was_running {
                self.all_off(sh);
                self.fading = true;
                self.fade = 1.0;
                sh.pos_row.store(-1, Relaxed);
                sh.pos_order.store(-1, Relaxed);
                sh.pos_pat.store(-1, Relaxed);
                self.follower = StepFollower::default();
            }
            self.was_running = false;
        } else {
            self.was_running = true;
        }
        self.row_samples = sr * 60.0 / (snap.bpm.max(20.0) * 4.0);
        // notes played from the screen
        while let Some((track, slot, note, vel)) = sh.take_hit(&mut self.hit_tail) {
            if track < TRACKS && note > 0 && note < NOTE_OFF {
                let ins = sh.instrument(track, slot.max(1));
                if ins.kind != KIND_EMPTY {
                    let v = ins.vol as f32 / VOL_MAX as f32 * (vel as f32 / 100.0).min(1.2);
                    self.chan[track].slide_left = 0.0;
                    self.chan[track].arp_off = 0.0;
                    self.chan[track].last_midi = -1;
                    self.fire(sh, track, note, ins, v, false, (0.45 * self.sr) as i32);
                }
            }
        }
        self.swing = sh.swing.get();
        let mut lvl = [0.0f32; TRACKS];
        let mut bps = [bass_params(0); TRACKS];
        let tick_secs = 60.0 / (snap.bpm.max(20.0) * 4.0) / TICKS as f32;
        for t in 0..TRACKS {
            lvl[t] = sh.level[t].get();
            bps[t] = bass_params(self.chan[t].bass_patch);
            if self.chan[t].fx == FX_SLIDE {
                bps[t].slide = self.chan[t].param.max(1) as f32 * tick_secs;
            }
        }
        let sounds: [[_; 3]; TRACKS] = std::array::from_fn(|t| std::array::from_fn(|k| SOUNDS[k][(self.chan[t].poly_patch[k] as usize).min(3)]));
        let target = [sh.space.get(), sh.master.get()];
        let glide = 1.0 - (-1.0 / (0.02 * self.sr)).exp();
        let tick_len = self.row_samples / TICKS as f32;
        for i in 0..n {
            for k in 0..2 {
                self.sm[k] += (target[k] - self.sm[k]) * glide;
            }
            // After a stop the voices fade out over 30 ms and are then cut, so a stop is silence, not a long release.
            if self.fading {
                self.fade -= 1.0 / (0.03 * self.sr);
                if self.fade <= 0.0 {
                    self.fade = 1.0;
                    self.fading = false;
                    self.kill_all();
                }
            }
            if snap.running {
                let beat = snap.beat_at(i, sr);
                if let Some(step) = self.follower.poll(snap, beat, 4, self.swing) {
                    self.on_step(sh, step);
                }
                self.since += 1.0;
                while self.tick_idx < TICKS - 1 && self.since >= (self.tick_idx + 1) as f32 * tick_len {
                    self.tick_idx += 1;
                    self.on_tick(sh);
                }
            }
            let (mut ml, mut mr) = (0.0f32, 0.0f32);
            for t in 0..TRACKS {
                // a slide in progress
                if self.chan[t].slide_left != 0.0 {
                    let c = &mut self.chan[t];
                    let step = c.slide_rate.max(1e-7);
                    c.slide_left = if c.slide_left.abs() <= step { 0.0 } else { c.slide_left - step * c.slide_left.signum() };
                    self.apply_bend(t);
                }
                let mut s = 0.0;
                for d in 0..DV {
                    s += self.voices[t * DV + d].tick(self.sr, &mut self.noise);
                }
                let c = &mut self.chan[t];
                if c.bass_hold > 0 {
                    c.bass_hold -= 1;
                    if c.bass_hold == 0 {
                        self.bass[t].gate_off();
                    }
                }
                if !self.bass[t].idle() {
                    s += self.bass[t].render(&bps[t]) * 0.8;
                }
                for k in 0..3 {
                    s += self.poly[t * 3 + k].tick(&sounds[t][k], self.sr);
                }
                let s = s * lvl[t] * self.fade;
                self.peak[t] = self.peak[t].max(s.abs());
                let a = sh.pan[t].get() * std::f32::consts::FRAC_PI_2;
                ml += s * a.cos() * 1.414;
                mr += s * a.sin() * 1.414;
            }
            let space = self.sm[0];
            if space > 0.005 {
                self.room.set_tail(0.6 + 2.4 * space);
                let (wl, wr) = self.room.step(ml * 0.5, mr * 0.5);
                ml += wl * space * 0.9;
                mr += wr * space * 0.9;
            }
            let master = self.sm[1] * 1.1;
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

    /// The pitch ratio the poly voices of a track are bent by (1.0: none).
    pub fn bend(&self, t: usize) -> f32 {
        self.poly[t.min(TRACKS - 1) * 3].bend
    }

    /// True while anything still sounds (a tail, a note, a hit).
    pub fn ringing(&self) -> bool {
        self.poly.iter().any(|p| p.busy()) || self.bass.iter().any(|b| !b.idle()) || self.voices.iter().any(|v| v.active)
    }
}

/// Renders `rows` rows of the project through the same engine the audio thread runs, then lets the tail ring out.
/// Deterministic: the same project always gives the same frames. Not for the audio thread.
pub fn render_offline(sh: &Shared, bpm: f32, rows: usize, tail_seconds: f32, sr: f32) -> Vec<[f32; 2]> {
    let mut e = Engine::new(sr);
    let frames_per_row = sr as f64 * 60.0 / bpm as f64 / 4.0;
    let body = (rows as f64 * frames_per_row).round() as usize;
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
