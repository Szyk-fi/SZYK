//! The drum machine's audio side: shared state, the step sequencer and the
//! processor that renders the sixteen voices.
//!
//! Real-time rules (the same as the Studio's): the audio thread never
//! allocates, locks or frees. The UI thread and the audio thread share
//! `Shared`, which is nothing but pre-allocated atomics: the patterns
//! themselves are atomic bytes, so editing a step while the pattern plays is
//! safe and takes effect on the next pass. Anything the UI wants played
//! (a pad, a button) goes through a per-voice mailbox word; notes come from the
//! note bus inbox, polled here; gates come from `GateJack`s.
//!
//! Timing: the sequencer follows the device clock (`clock.rs`) and fires each
//! step on the exact sample it begins, swing included, whatever the block
//! size is. A swing step is delayed by the clock's own `step_at`, so every app
//! that follows the clock swings the same way. Ratchets and flams are counted
//! in samples from the step.

use super::bass::{AcidP, AcidRun, BassShared};
use super::dsp::{Compressor, Rng, Voice};
use super::kits::{chokes, note_voice, recipe, Kit, VOICES};
use crate::clock::{Snap, StepFollower, Transport};
use crate::modbus::{GateJack, ModBus};
use crate::note_bus::{NoteInboxRef, NoteView};
use crate::util::AtomicF32;
use std::f32::consts::TAU;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

pub const PATTERNS: usize = 16;
/// 16 voices and the global accent lane.
pub const LANES: usize = VOICES + 1;
pub const ACCENT_LANE: usize = VOICES;
pub const MAXSTEPS: usize = 64;
pub const SONG_MAX: usize = 32;
pub const DIALS: usize = 5;
pub const NONE: u32 = u32::MAX;
/// Parameter locks per step: tune, decay, level (a byte of 0 is "no lock",
/// 1..=255 is the value 0..1) and a chance (0..=100 percent, 100 = always).
pub const LOCKS: usize = 3;
pub const NO_CHANCE: u8 = 100;
/// The step rates: steps per beat. Rate 0 is the sixteenth grid every other app follows.
pub const RATES: [(&str, u32); 6] = [("x1", 4), ("x2", 8), ("x1/2", 2), ("x3/2", 6), ("x3/4", 3), ("x3", 12)];
pub fn lock_byte(x: f32) -> u8 {
    1 + (x.clamp(0.0, 1.0) * 254.0).round() as u8
}
pub fn lock_value(b: u8) -> Option<f32> {
    if b == 0 {
        None
    } else {
        Some((b - 1) as f32 / 254.0)
    }
}

/// A step byte: bit 0 on, bit 1 accent, bits 2-3 ratchet (hits - 1), bit 4 flam.
pub const ST_ON: u8 = 1;
pub const ST_ACC: u8 = 2;
pub const ST_FLAM: u8 = 16;
pub fn ratchet_of(b: u8) -> u8 {
    (b >> 2) & 3
}

const MAXB: usize = 512;
const HOLD_BLOCKS: u8 = 2;
const TRIG_SECONDS: f32 = 0.015;

pub struct Shared {
    pub kit: AtomicU8,
    dial: Vec<AtomicF32>,
    pub pan: Vec<AtomicF32>,
    pub mute: Vec<AtomicBool>,
    pub solo: Vec<AtomicBool>,
    pub accent: AtomicF32,
    pub swing: AtomicF32,
    pub drift: AtomicF32,
    /// A flam's grace hit: its level (0..1 of a full hit) and the gap before the real one (8 to 88 ms).
    pub flam_level: AtomicF32,
    pub flam_gap: AtomicF32,
    pub drive: AtomicF32,
    pub filter: AtomicF32,
    pub comp: AtomicF32,
    steps: Vec<AtomicU8>,
    locks: Vec<AtomicU8>,
    chance: Vec<AtomicU8>,
    /// Index into `RATES`: the sequencer's own step rate against the shared clock.
    pub rate: AtomicU8,
    plen: Vec<AtomicU8>,
    pub play_pat: AtomicU8,
    pub queued: AtomicU8,
    pub song_on: AtomicBool,
    song: Vec<AtomicU8>,
    pub song_len: AtomicU8,
    pub song_pos: AtomicU8,
    hits: Vec<AtomicU32>,
    pub strikes: Vec<AtomicU32>,
    pub playhead: AtomicU32,
    pub meters: Vec<AtomicF32>,
    pub rec: AtomicBool,
    pub rec_writes: AtomicU32,
    /// The acid bass line (its knobs and one 16-step line per pattern slot).
    pub bass: BassShared,
    /// FILL: the last four steps of the loop roll on the snare, toms and clap.
    pub fill: AtomicBool,
}

impl Shared {
    pub fn new() -> Shared {
        let mut dial = Vec::with_capacity(VOICES * DIALS);
        for _ in 0..VOICES {
            for d in super::kits::defaults(Kit::Boom8, 0) {
                dial.push(AtomicF32::new(d));
            }
        }
        Shared {
            kit: AtomicU8::new(Kit::Boom8.index() as u8),
            dial,
            pan: (0..VOICES).map(|_| AtomicF32::new(0.0)).collect(),
            mute: (0..VOICES).map(|_| AtomicBool::new(false)).collect(),
            solo: (0..VOICES).map(|_| AtomicBool::new(false)).collect(),
            accent: AtomicF32::new(0.7),
            swing: AtomicF32::new(0.0),
            drift: AtomicF32::new(0.25),
            flam_level: AtomicF32::new(0.5),
            flam_gap: AtomicF32::new(0.2),
            drive: AtomicF32::new(0.0),
            filter: AtomicF32::new(1.0),
            comp: AtomicF32::new(0.0),
            steps: (0..PATTERNS * LANES * MAXSTEPS).map(|_| AtomicU8::new(0)).collect(),
            locks: (0..PATTERNS * VOICES * MAXSTEPS * LOCKS).map(|_| AtomicU8::new(0)).collect(),
            chance: (0..PATTERNS * VOICES * MAXSTEPS).map(|_| AtomicU8::new(NO_CHANCE)).collect(),
            rate: AtomicU8::new(0),
            plen: (0..PATTERNS).map(|_| AtomicU8::new(16)).collect(),
            play_pat: AtomicU8::new(0),
            queued: AtomicU8::new(255),
            song_on: AtomicBool::new(false),
            song: (0..SONG_MAX).map(|_| AtomicU8::new(255)).collect(),
            song_len: AtomicU8::new(0),
            song_pos: AtomicU8::new(0),
            hits: (0..VOICES).map(|_| AtomicU32::new(0)).collect(),
            strikes: (0..VOICES).map(|_| AtomicU32::new(0)).collect(),
            playhead: AtomicU32::new(NONE),
            meters: (0..VOICES).map(|_| AtomicF32::new(0.0)).collect(),
            rec: AtomicBool::new(false),
            rec_writes: AtomicU32::new(0),
            bass: BassShared::new(PATTERNS),
            fill: AtomicBool::new(false),
        }
    }

    pub fn kit(&self) -> Kit {
        Kit::from_index(self.kit.load(Relaxed) as usize)
    }
    pub fn dial(&self, v: usize, i: usize) -> f32 {
        self.dial[v.min(VOICES - 1) * DIALS + i.min(DIALS - 1)].get()
    }
    pub fn set_dial(&self, v: usize, i: usize, x: f32) {
        self.dial[v.min(VOICES - 1) * DIALS + i.min(DIALS - 1)].set(x.clamp(0.0, 1.0));
    }
    fn idx(pat: usize, lane: usize, s: usize) -> usize {
        (pat.min(PATTERNS - 1) * LANES + lane.min(LANES - 1)) * MAXSTEPS + s.min(MAXSTEPS - 1)
    }
    pub fn step(&self, pat: usize, lane: usize, s: usize) -> u8 {
        self.steps[Self::idx(pat, lane, s)].load(Relaxed)
    }
    pub fn set_step(&self, pat: usize, lane: usize, s: usize, b: u8) {
        self.steps[Self::idx(pat, lane, s)].store(b, Relaxed);
    }
    fn cell(pat: usize, v: usize, s: usize) -> usize {
        (pat.min(PATTERNS - 1) * VOICES + v.min(VOICES - 1)) * MAXSTEPS + s.min(MAXSTEPS - 1)
    }
    /// The lock `k` (0 tune, 1 decay, 2 level) of a step, if any.
    pub fn lock(&self, pat: usize, v: usize, s: usize, k: usize) -> Option<f32> {
        lock_value(self.locks[Self::cell(pat, v, s) * LOCKS + k.min(LOCKS - 1)].load(Relaxed))
    }
    pub fn set_lock(&self, pat: usize, v: usize, s: usize, k: usize, x: Option<f32>) {
        self.locks[Self::cell(pat, v, s) * LOCKS + k.min(LOCKS - 1)].store(x.map_or(0, lock_byte), Relaxed);
    }
    pub fn lock_raw(&self, pat: usize, v: usize, s: usize, k: usize) -> u8 {
        self.locks[Self::cell(pat, v, s) * LOCKS + k.min(LOCKS - 1)].load(Relaxed)
    }
    pub fn set_lock_raw(&self, pat: usize, v: usize, s: usize, k: usize, b: u8) {
        self.locks[Self::cell(pat, v, s) * LOCKS + k.min(LOCKS - 1)].store(b, Relaxed);
    }
    /// Percent chance (0..=100) that a step fires.
    pub fn chance(&self, pat: usize, v: usize, s: usize) -> u8 {
        self.chance[Self::cell(pat, v, s)].load(Relaxed).min(100)
    }
    pub fn set_chance(&self, pat: usize, v: usize, s: usize, p: u8) {
        self.chance[Self::cell(pat, v, s)].store(p.min(100), Relaxed);
    }
    pub fn has_locks(&self, pat: usize, v: usize, s: usize) -> bool {
        (0..LOCKS).any(|k| self.lock_raw(pat, v, s, k) != 0) || self.chance(pat, v, s) != NO_CHANCE
    }
    pub fn clear_step_locks(&self, pat: usize, v: usize, s: usize) {
        for k in 0..LOCKS {
            self.set_lock_raw(pat, v, s, k, 0);
        }
        self.set_chance(pat, v, s, NO_CHANCE);
    }
    pub fn rate_steps(&self) -> u32 {
        RATES[(self.rate.load(Relaxed) as usize).min(RATES.len() - 1)].1
    }
    pub fn plen(&self, pat: usize) -> usize {
        (self.plen[pat.min(PATTERNS - 1)].load(Relaxed) as usize).clamp(1, MAXSTEPS)
    }
    pub fn set_plen(&self, pat: usize, n: usize) {
        self.plen[pat.min(PATTERNS - 1)].store(n.clamp(1, MAXSTEPS) as u8, Relaxed);
    }
    pub fn clear_pattern(&self, pat: usize) {
        for lane in 0..LANES {
            for s in 0..MAXSTEPS {
                self.set_step(pat, lane, s, 0);
            }
        }
        for v in 0..VOICES {
            for s in 0..MAXSTEPS {
                self.clear_step_locks(pat, v, s);
            }
        }
        self.bass.clear(pat);
    }
    pub fn copy_pattern(&self, from: usize, to: usize) {
        self.bass.copy_pattern(from, to);
        for lane in 0..LANES {
            for s in 0..MAXSTEPS {
                self.set_step(to, lane, s, self.step(from, lane, s));
            }
        }
        for v in 0..VOICES {
            for s in 0..MAXSTEPS {
                for k in 0..LOCKS {
                    self.set_lock_raw(to, v, s, k, self.lock_raw(from, v, s, k));
                }
                self.set_chance(to, v, s, self.chance(from, v, s));
            }
        }
        self.set_plen(to, self.plen(from));
    }
    pub fn pattern_used(&self, pat: usize) -> bool {
        (0..LANES).any(|l| (0..MAXSTEPS).any(|s| self.step(pat, l, s) & ST_ON != 0)) || self.bass.used(pat)
    }
    pub fn song(&self, i: usize) -> u8 {
        self.song[i.min(SONG_MAX - 1)].load(Relaxed)
    }
    pub fn set_song(&self, i: usize, p: u8) {
        self.song[i.min(SONG_MAX - 1)].store(p, Relaxed);
    }
    /// Ask the audio thread to play voice `v` (a pad, a button, the screen).
    /// `rec` marks a player's hit, which is written into the pattern when RECORD is on.
    pub fn hit(&self, v: usize, vel: f32, accent: bool, rec: bool) {
        let v = v.min(VOICES - 1);
        let vel = ((vel.clamp(0.01, 1.0) * 127.0) as u32).clamp(1, 127);
        let flags = vel | if accent { 0x100 } else { 0 } | if rec { 0x200 } else { 0 };
        let _ = self.hits[v].try_update(Relaxed, Relaxed, |old| {
            let mut seq = ((old >> 16) + 1) & 0xffff;
            if seq == 0 {
                seq = 1;
            }
            Some(seq << 16 | flags)
        });
    }
    fn take_hit(&self, v: usize, seen: &mut u16) -> Option<(f32, bool, bool)> {
        let h = self.hits[v].load(Relaxed);
        let seq = (h >> 16) as u16;
        if seq == *seen {
            return None;
        }
        *seen = seq;
        Some(((h & 0x7f) as f32 / 127.0, h & 0x100 != 0, h & 0x200 != 0))
    }
    pub fn audible(&self, v: usize) -> bool {
        let any_solo = self.solo.iter().any(|s| s.load(Relaxed));
        !self.mute[v].load(Relaxed) && (!any_solo || self.solo[v].load(Relaxed))
    }
}

/// Everything the processor is wired to; built once by the app.
pub struct Wiring {
    pub sh: Arc<Shared>,
    pub clock: Arc<Transport>,
    pub modbus: Arc<ModBus>,
    pub inbox: Option<Arc<NoteInboxRef>>,
    pub trig: Vec<GateJack>,
    pub acc_gate: GateJack,
    pub lvl_cv: Vec<Arc<AtomicF32>>,
    pub tune_cv: Vec<Arc<AtomicF32>>,
    pub decay_cv: Vec<Arc<AtomicF32>>,
    pub accent_cv: Arc<AtomicF32>,
    pub out_gate: Vec<usize>,
    pub out_step: usize,
    pub out_accent: usize,
    pub mix_level: Arc<AtomicF32>,
    pub ext_mix_level: Arc<AtomicF32>,
    pub bus_mix: Arc<Mutex<Vec<f32>>>,
    pub bus_voice: Vec<Arc<Mutex<Vec<f32>>>>,
    /// The bass line: CVs in the order of `CV_PARAMS`, the gate output, its audio bus, its note in and out.
    pub bass_cv: Vec<Arc<AtomicF32>>,
    pub bass_gate: usize,
    pub bus_bass: Arc<Mutex<Vec<f32>>>,
    pub bass_inbox: Option<Arc<NoteInboxRef>>,
    pub bass_out: crate::note_bus::NoteOut,
}

#[derive(Clone, Copy, Default)]
struct Burst {
    left: u8,
    cd: u32,
    every: u32,
    vel: f32,
    acc: bool,
    lk: [u8; LOCKS],
}

pub const LOG: usize = 256;

pub struct DrumProcessor {
    w: Wiring,
    view: NoteView,
    seen_strikes: [u8; 128],
    seen_hits: [u16; VOICES],
    voices: Vec<Voice>,
    noise: Rng,
    follower: StepFollower,
    /// The transport mode last block: a switch re-syncs to the other clock.
    was_follow: bool,
    last_spb: u32,
    epoch: u64,
    started: bool,
    local: u32,
    pat: u8,
    song_pos: u8,
    age: u32,
    step_len: f32,
    bursts: [Burst; VOICES],
    gate_hold: [u8; VOICES + 2],
    gate_samples: [u32; VOICES + 2],
    comp: [Compressor; 2],
    filt: [[f32; 2]; 2],
    voice_buf: Vec<f32>,
    mix_l: Vec<f32>,
    mix_r: Vec<f32>,
    pub sample_pos: u64,
    /// The last `LOG` strikes: (voice, absolute sample). For the timing tests.
    pub fire_log: [(u8, u64); LOG],
    pub fire_n: usize,
    peak: [f32; VOICES],
    acid: AcidRun,
    bass_view: NoteView,
    bass_seen: [u8; 128],
    bass_play_seen: u16,
    bass_l: Vec<f32>,
    bass_r: Vec<f32>,
    bass_peak: f32,
    bass_gate_hold: u8,
}

impl DrumProcessor {
    pub fn new(w: Wiring) -> DrumProcessor {
        DrumProcessor {
            view: NoteView::default(),
            seen_strikes: [0; 128],
            seen_hits: [0; VOICES],
            voices: (0..VOICES).map(|i| Voice::new(0x9E37_79B9u32.wrapping_mul(i as u32 + 1))).collect(),
            noise: Rng::new(0x1234_5678),
            follower: StepFollower::default(),
            was_follow: false,
            last_spb: 4,
            epoch: u64::MAX,
            started: false,
            local: 0,
            pat: 0,
            song_pos: 0,
            age: 0,
            step_len: 6000.0,
            bursts: [Burst::default(); VOICES],
            gate_hold: [0; VOICES + 2],
            gate_samples: [0; VOICES + 2],
            comp: [Compressor::new(); 2],
            filt: [[0.0; 2]; 2],
            voice_buf: vec![0.0; VOICES * MAXB],
            mix_l: vec![0.0; MAXB],
            mix_r: vec![0.0; MAXB],
            sample_pos: 0,
            fire_log: [(0, 0); LOG],
            fire_n: 0,
            peak: [0.0; VOICES],
            acid: AcidRun::new(),
            bass_view: NoteView::default(),
            bass_seen: [0; 128],
            bass_play_seen: 0,
            bass_l: vec![0.0; MAXB],
            bass_r: vec![0.0; MAXB],
            bass_peak: 0.0,
            bass_gate_hold: 0,
            w,
        }
    }

    fn fire(&mut self, v: usize, vel: f32, acc: bool, sr: f32) {
        self.fire_l(v, vel, acc, sr, [0; LOCKS]);
    }

    /// The bass knobs (plus the CVs patched into them) as physical values.
    fn acid_params(&self) -> AcidP {
        let mut cv = [0.0f32; 7];
        for (k, c) in self.w.bass_cv.iter().take(7).enumerate() {
            cv[k] = c.get();
        }
        AcidP::read(&self.w.sh.bass, &cv)
    }

    /// `lk` are the step's parameter locks (0 = none): tune and decay replace the dials, level scales the hit.
    fn fire_l(&mut self, v: usize, vel: f32, acc: bool, sr: f32, lk: [u8; LOCKS]) {
        let sh = &self.w.sh;
        let kit = sh.kit();
        // Gate outputs fire whether or not the voice is audible: the pattern drives other modules too.
        self.gate_hold[v] = HOLD_BLOCKS;
        self.gate_samples[v] = (TRIG_SECONDS * sr) as u32;
        sh.strikes[v].fetch_add(1, Relaxed);
        self.fire_log[self.fire_n % LOG] = (v as u8, self.sample_pos);
        self.fire_n += 1;
        if !sh.audible(v) {
            return;
        }
        let tune = (lock_value(lk[0]).unwrap_or(sh.dial(v, 0)) + 0.5 * self.w.tune_cv[v].get()).clamp(0.0, 1.0);
        let decay = (lock_value(lk[1]).unwrap_or(sh.dial(v, 1)) + 0.5 * self.w.decay_cv[v].get()).clamp(0.0, 1.0);
        let acc_amt = if acc { (sh.accent.get() + self.w.accent_cv.get()).clamp(0.0, 1.0) } else { 0.0 };
        let rec = recipe(kit, v, [tune, decay, sh.dial(v, 2), sh.dial(v, 3)], acc_amt);
        if let Some(t) = chokes(v) {
            self.voices[t].choke(sr);
        }
        let vel = vel * lock_value(lk[2]).unwrap_or(1.0);
        let cents = 14.0 * sh.drift.get();
        self.voices[v].trigger(&rec, vel * (0.4 + 0.6 * vel.min(1.0)), cents, sr);
    }

    /// A player's hit lands on the nearest step of the playing pattern.
    fn record(&mut self, v: usize, acc: bool) {
        if !self.started || !self.w.sh.rec.load(Relaxed) {
            return;
        }
        let pat = self.pat as usize;
        let len = self.w.sh.plen(pat) as u32;
        let s = if self.age as f32 > 0.5 * self.step_len { (self.local + 1) % len } else { self.local };
        let old = self.w.sh.step(pat, v, s as usize);
        self.w.sh.set_step(pat, v, s as usize, old | ST_ON | if acc { ST_ACC } else { 0 });
        self.w.sh.rec_writes.fetch_add(1, Relaxed);
    }

    fn on_step(&mut self, abs: u64, snap: &Snap, sr: f32) {
        let sh = Arc::clone(&self.w.sh);
        let song_ok = sh.song_on.load(Relaxed) && sh.song_len.load(Relaxed) > 0;
        if !self.started || snap.epoch != self.epoch {
            if snap.epoch != self.epoch || abs == 0 {
                self.song_pos = 0;
            }
            self.started = true;
            self.epoch = snap.epoch;
            self.pat = if song_ok { sh.song(self.song_pos as usize).min(PATTERNS as u8 - 1) } else { sh.play_pat.load(Relaxed) };
            self.local = (abs % sh.plen(self.pat as usize) as u64) as u32;
        } else {
            self.local += 1;
            if self.local >= sh.plen(self.pat as usize) as u32 {
                self.local = 0;
                if song_ok {
                    self.song_pos = (self.song_pos + 1) % sh.song_len.load(Relaxed).min(SONG_MAX as u8);
                    self.pat = sh.song(self.song_pos as usize).min(PATTERNS as u8 - 1);
                } else {
                    let q = sh.queued.swap(255, Relaxed);
                    if (q as usize) < PATTERNS {
                        self.pat = q;
                        sh.play_pat.store(q, Relaxed);
                    }
                }
            }
        }
        sh.song_pos.store(self.song_pos, Relaxed);
        sh.playhead.store(self.local, Relaxed);
        self.age = 0;
        self.step_len = sr * 60.0 / (snap.bpm.max(1.0) * sh.rate_steps() as f32);
        let pat = self.pat as usize;
        let s = self.local as usize;
        let acc_all = sh.step(pat, ACCENT_LANE, s) & ST_ON != 0;
        self.gate_hold[VOICES] = HOLD_BLOCKS;
        self.gate_samples[VOICES] = (TRIG_SECONDS * sr) as u32;
        if acc_all {
            self.gate_hold[VOICES + 1] = HOLD_BLOCKS;
            self.gate_samples[VOICES + 1] = (TRIG_SECONDS * sr) as u32;
        }
        // FILL: in the last four steps of the loop the snare, toms and clap roll (and the snare answers on the last two).
        let fill = sh.fill.load(Relaxed) && self.local as usize + 4 >= sh.plen(pat);
        {
            let b = &sh.bass;
            let (len, i) = (b.plen(pat), self.local as usize);
            let (st, nx) = (b.step(pat, i % len), b.step(pat, (i + 1) % len));
            let ap = self.acid_params();
            let out = self.acid.on_step(st, nx, b.transpose(), self.step_len, &ap, b.mute.load(Relaxed));
            if let Some(n) = out.on {
                self.w.bass_out.note_on(n.0, n.1);
            }
            if let Some(n) = out.off {
                self.w.bass_out.note_off(n);
            }
            if st & super::bass::S_ON != 0 {
                self.bass_gate_hold = HOLD_BLOCKS;
            }
            b.step_now.store((i % len) as u8, Relaxed);
        }
        for v in 0..VOICES {
            let mut b = sh.step(pat, v, s);
            if fill && v == 1 && b & ST_ON == 0 && self.local as usize + 2 >= sh.plen(pat) {
                b = ST_ON;
            }
            if b & ST_ON == 0 {
                continue;
            }
            let chance = sh.chance(pat, v, s);
            if chance < NO_CHANCE && (chance == 0 || self.noise.next_u32() % 100 >= chance as u32) {
                continue;
            }
            let lk = [sh.lock_raw(pat, v, s, 0), sh.lock_raw(pat, v, s, 1), sh.lock_raw(pat, v, s, 2)];
            let acc = acc_all || b & ST_ACC != 0;
            let mut hits = 1 + ratchet_of(b) as u32;
            if fill && matches!(v, 1 | 2 | 3 | 4 | 6) {
                hits = hits.max(if self.local as usize + 2 >= sh.plen(pat) { 3 } else { 2 });
            }
            if b & ST_FLAM != 0 {
                // A flam: a soft grace hit (FLAM LEVEL), then the real one FLAM GAP later (24 ms by default).
                let gap = ((0.008 + 0.08 * sh.flam_gap.get().clamp(0.0, 1.0)) * sr) as u32;
                self.fire_l(v, sh.flam_level.get().clamp(0.0, 1.0).max(0.05), acc, sr, lk);
                self.bursts[v] = Burst { left: 1, cd: gap, every: gap, vel: 1.0, acc, lk };
            } else {
                self.fire_l(v, 1.0, acc, sr, lk);
                if hits > 1 {
                    let every = (self.step_len / hits as f32) as u32;
                    self.bursts[v] = Burst { left: (hits - 1) as u8, cd: every, every, vel: 0.8, acc, lk };
                }
            }
        }
    }

    pub fn process_block(&mut self, buffer: &mut [f32], channels: usize, sr: f32) {
        let ch = channels.max(1);
        let frames = buffer.len() / ch;
        if frames == 0 {
            return;
        }
        let follow = self.w.clock.follows();
        if follow != self.was_follow {
            // the other clock has its own beat and epochs: join it from the next step
            self.was_follow = follow;
            self.follower = StepFollower::default();
            self.epoch = u64::MAX;
            self.started = false;
        }
        let snap0 = self.w.clock.snap();
        if !snap0.running {
            self.started = false;
            self.w.sh.playhead.store(NONE, Relaxed);
            if let Some(n) = self.acid.stop() {
                self.w.bass_out.note_off(n);
            }
        }
        let ap = self.acid_params();
        // The bass: a note played from the screen, then the note bus (monophonic, overlapping notes slide).
        if let Some((m, acc, slide)) = self.w.sh.bass.take_play(&mut self.bass_play_seen) {
            self.acid.audition(m, acc, slide, 0.25 * sr, &ap);
        }
        if let Some(inbox) = self.w.bass_inbox.clone() {
            inbox.poll(&mut self.bass_view);
            for n in 0..128 {
                if self.bass_view.strikes[n] != self.bass_seen[n] {
                    self.bass_seen[n] = self.bass_view.strikes[n];
                    let others = (0..128).any(|k| k != n && self.bass_view.keys[k] > 0);
                    let vel = self.bass_view.keys[n].max(1);
                    self.acid.live_on(n as i32, vel >= 112, others, &ap);
                }
            }
            if !self.bass_view.any() {
                self.acid.live_off();
            }
        }
        // Block-rate inputs: gates, the mailbox, the note bus.
        let acc_gate = {
            self.w.acc_gate.poll();
            self.w.acc_gate.gate()
        };
        for v in 0..VOICES {
            if self.w.trig[v].poll() {
                self.fire(v, 1.0, acc_gate, sr);
            }
        }
        for v in 0..VOICES {
            let mut seen = self.seen_hits[v];
            let h = self.w.sh.take_hit(v, &mut seen);
            self.seen_hits[v] = seen;
            if let Some((vel, acc, rec)) = h {
                self.fire(v, vel, acc || acc_gate, sr);
                if rec {
                    self.record(v, acc);
                }
            }
        }
        if let Some(inbox) = self.w.inbox.clone() {
            inbox.poll(&mut self.view);
            for n in 0..128 {
                if self.view.strikes[n] != self.seen_strikes[n] {
                    self.seen_strikes[n] = self.view.strikes[n];
                    if let Some(v) = note_voice(n as u8) {
                        let vel = self.view.keys[n].max(1);
                        self.fire(v, vel as f32 / 127.0, vel >= 112 || acc_gate, sr);
                        self.record(v, vel >= 112);
                    }
                }
            }
        }

        let sh = Arc::clone(&self.w.sh);
        let swing = (sh.swing.get()).clamp(0.0, 0.4);
        let master = (self.w.mix_level.get() + self.w.ext_mix_level.get()).clamp(0.0, 2.0);
        let drive = sh.drive.get().clamp(0.0, 1.0);
        let dg = 1.0 + 3.0 * drive;
        let dn = dg.tanh();
        let comp_amt = sh.comp.get().clamp(0.0, 1.0);
        let fil = sh.filter.get().clamp(0.0, 1.0);
        let fa = 1.0 - (-TAU * (200.0 * 100f32.powf(fil)) / sr).exp();
        let mut lgain = [0.0f32; VOICES];
        let mut pan_l = [0.0f32; VOICES];
        let mut pan_r = [0.0f32; VOICES];
        for v in 0..VOICES {
            lgain[v] = if sh.audible(v) { (sh.dial(v, 4) + self.w.lvl_cv[v].get()).clamp(0.0, 1.0) * 1.25 } else { 0.0 };
            let p = (sh.pan[v].get().clamp(-1.0, 1.0) + 1.0) * 0.25 * std::f32::consts::PI;
            pan_l[v] = p.cos();
            pan_r[v] = p.sin();
        }

        // A change of rate restarts the follower (it counts steps in the old unit); it joins at the next step.
        let spb = sh.rate_steps();
        if spb != self.last_spb {
            self.last_spb = spb;
            self.follower = StepFollower::default();
        }
        let mut done = 0;
        while done < frames {
            let n = (frames - done).min(MAXB);
            for i in 0..n {
                let g = done + i;
                let beat = snap0.beat_at(g, sr);
                if let Some(step) = self.follower.poll(&snap0, beat, spb, swing) {
                    self.on_step(step, &snap0, sr);
                }
                for v in 0..VOICES {
                    if self.bursts[v].left > 0 {
                        let b = &mut self.bursts[v];
                        if b.cd > 0 {
                            b.cd -= 1;
                        }
                        if b.cd == 0 {
                            b.left -= 1;
                            b.cd = b.every;
                            let (vel, acc, lk) = (b.vel, b.acc, b.lk);
                            self.fire_l(v, vel, acc, sr, lk);
                        }
                    }
                }
                let (mut l, mut r) = (0.0f32, 0.0f32);
                for v in 0..VOICES {
                    let s = self.voices[v].tick(sr, &mut self.noise) * lgain[v];
                    self.voice_buf[v * MAXB + i] = s;
                    l += s * pan_l[v];
                    r += s * pan_r[v];
                }
                // the bass line
                if let Some(nt) = self.acid.countdown() {
                    self.w.bass_out.note_off(nt);
                }
                let bd = super::bass::soft(self.acid.voice.tick(&ap, sr) * 0.7);
                let (wl, wr) = if ap.send > 0.001 || ap.dly_fb > 0.001 { self.acid.delay.run(bd * ap.send, &ap, snap0.bpm, sr) } else { (0.0, 0.0) };
                let pa = (ap.pan + 1.0) * 0.25 * std::f32::consts::PI;
                let bg = ap.level * 0.9 * if sh.bass.mute.load(Relaxed) { 0.0 } else { 1.0 };
                self.bass_l[i] = (bd * pa.cos() * 1.414 + wl) * bg;
                self.bass_r[i] = (bd * pa.sin() * 1.414 + wr) * bg;
                self.age = self.age.saturating_add(1);
                self.sample_pos += 1;
                self.mix_l[i] = l;
                self.mix_r[i] = r;
            }
            // The master section: drive, compressor, output filter.
            for i in 0..n {
                let mut o = [self.mix_l[i], self.mix_r[i]];
                for c in 0..2 {
                    let mut x = o[c];
                    if drive > 0.001 {
                        x = (x * dg).tanh() / dn;
                    }
                    x = self.comp[c].run(x, comp_amt, sr);
                    if fil < 0.995 {
                        self.filt[c][0] += (x - self.filt[c][0]) * fa;
                        self.filt[c][1] += (self.filt[c][0] - self.filt[c][1]) * fa;
                        x = self.filt[c][1];
                    }
                    o[c] = super::bass::limit(x * 0.8 + if c == 0 { self.bass_l[i] } else { self.bass_r[i] });
                }
                self.bass_peak = self.bass_peak.max(self.bass_l[i].abs().max(self.bass_r[i].abs()));
                let at = (done + i) * ch;
                if ch == 1 {
                    buffer[at] += (o[0] + o[1]) * 0.5 * master;
                } else {
                    buffer[at] += o[0] * master;
                    buffer[at + 1] += o[1] * master;
                }
                // What the audio bus carries: the master section's output with the Mixer fader at unity.
                self.mix_l[i] = (o[0] + o[1]) * 0.5;
            }
            for v in 0..VOICES {
                let mut pk = 0.0f32;
                for i in 0..n {
                    pk = pk.max(self.voice_buf[v * MAXB + i].abs());
                }
                self.peak[v] = self.peak[v].max(pk);
                if let Ok(mut b) = self.w.bus_voice[v].try_lock() {
                    if done == 0 {
                        b.clear();
                    }
                    b.extend_from_slice(&self.voice_buf[v * MAXB..v * MAXB + n]);
                }
            }
            if let Ok(mut b) = self.w.bus_bass.try_lock() {
                if done == 0 {
                    b.clear();
                }
                for i in 0..n {
                    b.push(0.5 * (self.bass_l[i] + self.bass_r[i]));
                }
            }
            if let Ok(mut b) = self.w.bus_mix.try_lock() {
                if done == 0 {
                    b.clear();
                }
                b.extend_from_slice(&self.mix_l[..n]);
            }
            done += n;
        }

        // Publish: meters, the pulses on the gate outputs.
        for v in 0..VOICES {
            let old = sh.meters[v].get();
            sh.meters[v].set(if self.peak[v] > old { self.peak[v] } else { old * 0.85 });
            self.peak[v] = 0.0;
        }
        {
            let old = sh.bass.meter.get();
            sh.bass.meter.set(if self.bass_peak > old { self.bass_peak } else { old * 0.85 });
            self.bass_peak = 0.0;
            let g = self.acid.voice.gate_open();
            sh.bass.gate.store(g, Relaxed);
            self.w.modbus.set_source(self.w.bass_gate, if g || self.bass_gate_hold > 0 { 1.0 } else { 0.0 });
            self.bass_gate_hold = self.bass_gate_hold.saturating_sub(1);
        }
        for k in 0..VOICES + 2 {
            let high = self.gate_hold[k] > 0 || self.gate_samples[k] > 0;
            let idx = if k < VOICES { self.w.out_gate[k] } else if k == VOICES { self.w.out_step } else { self.w.out_accent };
            self.w.modbus.set_source(idx, if high { 1.0 } else { 0.0 });
            self.gate_hold[k] = self.gate_hold[k].saturating_sub(1);
            self.gate_samples[k] = self.gate_samples[k].saturating_sub(frames as u32);
        }
        // Its own clock moves on one block (a Follow drum machine rides the mix engine's shared one)
        self.w.clock.end_block(frames, sr);
    }
}

impl crate::audio::AudioProcessor for DrumProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        self.process_block(buffer, channels, sample_rate);
    }
}
