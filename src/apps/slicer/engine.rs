//! Slicer's audio side.
//!
//! Real-time rules (AGENTS.md, CLAUDE.md): `Engine::process` never blocks,
//! allocates or frees. Everything the UI changes arrives through atomics (the
//! slice cells, the pad map, the settings), a fixed ring of packed events (pad
//! and note presses, audition) or a `try_lock` hand-over (a new clip, a
//! recording). A lock that is busy just means "next block". The clip that
//! was replaced is handed back in the same slot so the UI thread frees it.

use super::model::*;
use crate::modbus::{ModBus, ModuleJacks};
use crate::note_bus::{NoteInboxRef, NoteView};
use crate::util::AtomicF32;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, AtomicUsize, Ordering::*};
use std::sync::{Arc, Mutex};

pub const VOICES: usize = 16;
/// Cell index of the clip preview (play from the cursor), after the real slices.
pub const PREVIEW: usize = MAX_SLICES;
/// Slices whose gate is a patchable output.
pub const GATES: usize = 16;
/// One gate per bank of 16 slices (`model::BANK`), high while any slice of the bank sounds: reaches the
/// slices past the 16 that have a gate of their own.
pub const BANK_GATES: usize = MAX_SLICES / super::model::BANK;
/// Longest recording, frames (30 s). The buffer is reserved up front.
pub const REC_MAX: usize = 48_000 * 30;
pub const NO_PAD: u8 = 255;

const TAG_NOTE: u16 = 128;
const TAG_AUDITION: u16 = 300;
const TAG_TRIG: u16 = 400;

pub struct Clip {
    pub id: u64,
    /// The mono clip (left and right averaged for a stereo file): what the screen draws and the
    /// detector analyses, and what plays when there is no `stereo`.
    pub data: Vec<f32>,
    /// Left and right of a stereo file, same length as `data`; the slices are cut on `data` and play
    /// both channels from the same positions.
    pub stereo: Option<(Vec<f32>, Vec<f32>)>,
}

/// One slice as the audio thread reads it.
pub struct Cell {
    pub start: AtomicU32,
    pub end: AtomicU32,
    pub tune: AtomicF32,
    pub gain: AtomicF32,
    pub mode: AtomicU8,
    pub reverse: AtomicBool,
    pub attack_ms: AtomicF32,
    pub decay_ms: AtomicF32,
    pub sustain: AtomicF32,
    pub release_ms: AtomicF32,
    pub choke: AtomicU8,
    /// Detected MIDI pitch, or -1.
    pub pitch: AtomicF32,
}

impl Cell {
    fn new() -> Cell {
        Cell {
            start: AtomicU32::new(0),
            end: AtomicU32::new(0),
            tune: AtomicF32::new(0.0),
            gain: AtomicF32::new(1.0),
            mode: AtomicU8::new(0),
            reverse: AtomicBool::new(false),
            attack_ms: AtomicF32::new(2.0),
            decay_ms: AtomicF32::new(100.0),
            sustain: AtomicF32::new(1.0),
            release_ms: AtomicF32::new(20.0),
            choke: AtomicU8::new(0),
            pitch: AtomicF32::new(-1.0),
        }
    }
}

const RING: usize = 256;

/// Single producer (the UI thread), single consumer (the audio thread).
struct Ring {
    buf: Vec<AtomicU32>,
    head: AtomicUsize,
    tail: AtomicUsize,
}

impl Ring {
    fn new() -> Ring {
        Ring { buf: (0..RING).map(|_| AtomicU32::new(0)).collect(), head: AtomicUsize::new(0), tail: AtomicUsize::new(0) }
    }
    fn push(&self, ev: u32) -> bool {
        let h = self.head.load(Relaxed);
        if h.wrapping_sub(self.tail.load(Acquire)) >= RING {
            return false;
        }
        self.buf[h % RING].store(ev, Relaxed);
        self.head.store(h.wrapping_add(1), Release);
        true
    }
    fn pop(&self) -> Option<u32> {
        let t = self.tail.load(Relaxed);
        if t == self.head.load(Acquire) {
            return None;
        }
        let ev = self.buf[t % RING].load(Relaxed);
        self.tail.store(t.wrapping_add(1), Release);
        Some(ev)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Ev {
    PadOn = 1,
    PadOff = 2,
    SliceOn = 3,
    SliceOff = 4,
    /// Plays the slice once from start to end whatever its mode.
    Audition = 5,
    AuditionOff = 6,
    /// Releases every voice.
    AllOff = 7,
    /// Silences every voice at once (a new clip, leaving the app).
    Kill = 8,
}

pub struct Shared {
    clip_slot: Mutex<Option<Arc<Clip>>>,
    clip_dirty: AtomicBool,
    pub cells: Vec<Cell>,
    pub nslices: AtomicUsize,
    pub pad_slice: Vec<AtomicU8>,
    pub poly: AtomicUsize,
    pub stereo: AtomicBool,
    pub note_mode: AtomicU8,
    pub base_note: AtomicU8,
    pub selected: AtomicUsize,
    ring: Ring,
    /// Where each voice is in the clip, or `u32::MAX`; and which slice it plays.
    pub head_pos: Vec<AtomicU32>,
    pub head_slice: Vec<AtomicU8>,
    pub active: AtomicUsize,
    pub level: AtomicF32,
    pub rec_on: AtomicBool,
    pub rec_len: AtomicUsize,
    pub rec_peak: AtomicF32,
    pub source: Mutex<Option<Arc<Mutex<Vec<f32>>>>>,
    spare: Mutex<Option<Vec<f32>>>,
    finished: Mutex<Option<Vec<f32>>>,
}

impl Shared {
    pub fn new() -> Shared {
        let s = Shared::build();
        // On some platforms a std Mutex allocates its lock on first use; do that here, not on
        // the audio thread.
        drop(s.clip_slot.lock());
        drop(s.source.lock());
        drop(s.spare.lock());
        drop(s.finished.lock());
        s
    }

    fn build() -> Shared {
        Shared {
            clip_slot: Mutex::new(None),
            clip_dirty: AtomicBool::new(false),
            cells: (0..=MAX_SLICES).map(|_| Cell::new()).collect(),
            nslices: AtomicUsize::new(0),
            pad_slice: (0..PADS).map(|_| AtomicU8::new(NO_PAD)).collect(),
            poly: AtomicUsize::new(8),
            stereo: AtomicBool::new(true),
            note_mode: AtomicU8::new(0),
            base_note: AtomicU8::new(36),
            selected: AtomicUsize::new(0),
            ring: Ring::new(),
            head_pos: (0..VOICES).map(|_| AtomicU32::new(u32::MAX)).collect(),
            head_slice: (0..VOICES).map(|_| AtomicU8::new(0)).collect(),
            active: AtomicUsize::new(0),
            level: AtomicF32::new(0.0),
            rec_on: AtomicBool::new(false),
            rec_len: AtomicUsize::new(0),
            rec_peak: AtomicF32::new(0.0),
            source: Mutex::new(None),
            spare: Mutex::new(Some(Vec::with_capacity(REC_MAX))),
            finished: Mutex::new(None),
        }
    }

    /// UI thread: sends an event. A full ring drops it (a held-down key never fills 256).
    pub fn send(&self, ev: Ev, idx: usize, vel: f32) -> bool {
        self.ring.push(((ev as u32) << 24) | ((idx.min(255) as u32) << 16) | (((vel.clamp(0.0, 1.0) * 127.0) as u32) << 8))
    }

    /// UI thread: hands the audio thread a new clip.
    pub fn post_clip(&self, clip: Arc<Clip>) {
        *self.clip_slot.lock().unwrap() = Some(clip);
        self.clip_dirty.store(true, Release);
    }

    /// UI thread: frees whatever clip the audio thread handed back.
    pub fn reap(&self) {
        if !self.clip_dirty.load(Acquire) {
            if let Ok(mut g) = self.clip_slot.try_lock() {
                g.take();
            }
        }
    }

    /// UI thread: makes the audio side match the model.
    pub fn sync(&self, set: &SliceSet, settings: &Settings) {
        self.nslices.store(set.slices.len(), Release);
        for (i, s) in set.slices.iter().enumerate() {
            let c = &self.cells[i];
            c.start.store(s.start as u32, Relaxed);
            c.end.store(s.end as u32, Relaxed);
            c.tune.set(s.tone.tune);
            c.gain.set(10f32.powf(s.tone.gain_db / 20.0));
            c.mode.store(s.tone.mode.code(), Relaxed);
            c.reverse.store(s.tone.reverse, Relaxed);
            c.attack_ms.set(s.tone.attack_ms);
            c.decay_ms.set(s.tone.decay_ms);
            c.sustain.set(s.tone.sustain);
            c.release_ms.set(s.tone.release_ms);
            c.choke.store(s.tone.choke, Relaxed);
            c.pitch.set(s.pitch.unwrap_or(-1.0));
        }
        for (p, slot) in self.pad_slice.iter().enumerate() {
            slot.store(set.pads.get(p).copied().flatten().map_or(NO_PAD, |s| s as u8), Relaxed);
        }
        self.poly.store(settings.poly.clamp(1, VOICES), Relaxed);
        self.note_mode.store(settings.note_mode as u8, Relaxed);
        self.base_note.store(settings.base_note, Relaxed);
        self.stereo.store(settings.stereo, Relaxed);
    }

    /// The cell the clip preview plays: from `start` to the end of the clip.
    pub fn set_preview(&self, start: usize, end: usize) {
        let c = &self.cells[PREVIEW];
        c.start.store(start as u32, Relaxed);
        c.end.store(end as u32, Relaxed);
        c.mode.store(Mode::OneShot.code(), Relaxed);
        c.release_ms.set(10.0);
        c.attack_ms.set(2.0);
        c.sustain.set(1.0);
        c.decay_ms.set(0.0);
        c.pitch.set(-1.0);
        c.tune.set(0.0);
        c.gain.set(1.0);
        c.choke.store(0, Relaxed);
        c.reverse.store(false, Relaxed);
    }

    /// UI thread: the finished recording, if there is one; also refills the spare.
    pub fn take_recording(&self) -> Option<Vec<f32>> {
        let got = self.finished.lock().unwrap().take();
        if got.is_some() {
            *self.spare.lock().unwrap() = Some(Vec::with_capacity(REC_MAX));
        }
        got
    }
}

impl Default for Shared {
    fn default() -> Self {
        Shared::new()
    }
}

// ---------------------------------------------------------------------------
// Voices

const ATTACK: u8 = 0;
const DECAY: u8 = 1;
const SUSTAIN: u8 = 2;
const RELEASE: u8 = 3;

#[derive(Clone, Copy)]
struct Voice {
    on: bool,
    tag: u16,
    slice: u8,
    choke: u8,
    mode: u8,
    /// Being cut off (choke, steal): does not count against polyphony.
    fast: bool,
    lo: f64,
    hi: f64,
    pos: f64,
    step: f64,
    gain: f32,
    env: f32,
    stage: u8,
    atk: f32,
    dec: f32,
    sus: f32,
    rel: f32,
    rel_frames: f32,
    /// Source frames before the end at which the tail fade starts.
    tail_src: f64,
    xf: f64,
    born: u32,
}

impl Voice {
    const OFF: Voice = Voice {
        on: false, tag: 0, slice: 0, choke: 0, mode: 0, fast: false, lo: 0.0, hi: 0.0, pos: 0.0, step: 1.0, gain: 0.0, env: 0.0, stage: 0, atk: 0.0, dec: 0.0, sus: 1.0, rel: 0.0, rel_frames: 0.0,
        tail_src: 0.0, xf: 0.0, born: 0,
    };

    /// Starts (or speeds up) a fade to silence over `frames`. It never slows one down.
    fn release(&mut self, frames: f32) {
        let r = self.env / frames.max(1.0);
        if self.stage != RELEASE {
            self.stage = RELEASE;
            self.rel = r;
        } else if r > self.rel {
            self.rel = r;
        }
    }

    fn cut(&mut self, sr: f32) {
        self.fast = true;
        self.release(sr * 0.003);
    }

    /// The key came up. A one-shot ignores it.
    fn key_up(&mut self) {
        if self.mode != Mode::OneShot.code() {
            let f = self.rel_frames;
            self.release(f);
        }
    }

    fn render(&mut self, data: &[f32], st: Option<(&[f32], &[f32])>) -> (f32, f32) {
        match self.stage {
            ATTACK => {
                self.env += self.atk;
                if self.env >= 1.0 {
                    self.env = 1.0;
                    self.stage = DECAY;
                }
            }
            DECAY => {
                self.env -= self.dec;
                if self.env <= self.sus {
                    self.env = self.sus;
                    self.stage = SUSTAIN;
                }
            }
            RELEASE => {
                self.env -= self.rel;
                if self.env <= 0.0 {
                    self.on = false;
                    return (0.0, 0.0);
                }
            }
            _ => {}
        }
        let fwd = self.step > 0.0;
        let looping = self.mode == Mode::Loop.code();
        if !looping {
            let left = if fwd { self.hi - self.pos } else { self.pos - self.lo };
            if left <= 0.0 {
                self.on = false;
                return (0.0, 0.0);
            }
            if left <= self.tail_src {
                // Fade so that the voice reaches silence exactly at the end of the slice.
                let frames_left = (left / self.step.abs()).max(1.0) as f32;
                let need = self.env / frames_left;
                if need > self.rel || self.stage != RELEASE {
                    self.rel = need.max(if self.stage == RELEASE { self.rel } else { 0.0 });
                    self.stage = RELEASE;
                }
            }
        }
        let read = |d: &[f32]| {
            let mut s = cubic(d, self.pos);
            if looping && self.xf > 0.0 {
                let span = self.hi - self.lo;
                let dist = if fwd { self.hi - self.pos } else { self.pos - self.lo };
                if dist < self.xf {
                    let t = (1.0 - dist / self.xf) as f32;
                    let other = if fwd { self.pos - span } else { self.pos + span };
                    s = s * (1.0 - t) + cubic(d, other) * t;
                }
            }
            s
        };
        let k = self.env * self.gain;
        let out = match st {
            Some((l, r)) => (read(l) * k, read(r) * k),
            None => {
                let s = read(data) * k;
                (s, s)
            }
        };
        self.pos += self.step;
        if looping {
            let span = self.hi - self.lo;
            if fwd && self.pos >= self.hi {
                self.pos -= span;
            } else if !fwd && self.pos < self.lo {
                self.pos += span;
            }
        }
        out
    }
}

/// Catmull-Rom interpolation; reads outside the clip are clamped to its edges.
#[inline]
fn cubic(d: &[f32], pos: f64) -> f32 {
    if d.is_empty() {
        return 0.0;
    }
    let fl = pos.floor();
    let i = fl as isize;
    let f = (pos - fl) as f32;
    let last = d.len() as isize - 1;
    let g = |k: isize| d[(i + k).clamp(0, last) as usize];
    let (a, b, c, e) = (g(-1), g(0), g(1), g(2));
    b + 0.5 * f * ((c - a) + f * ((2.0 * a - 5.0 * b + 4.0 * c - e) + f * (3.0 * (b - c) + e - a)))
}

// ---------------------------------------------------------------------------

/// What the engine publishes on the mod bus: 16 slice gates, the pitch of the
/// last note played (V/Oct) and the output level.
pub struct ModOut {
    pub bus: Arc<ModBus>,
    pub gates: Vec<usize>,
    /// `Bank k Gate`: any slice of bank k sounding.
    pub bank_gates: Vec<usize>,
    pub voct: Option<usize>,
    pub env: Option<usize>,
}

pub struct Engine {
    s: Arc<Shared>,
    clip: Option<Arc<Clip>>,
    voices: [Voice; VOICES],
    inbox: Option<Arc<NoteInboxRef>>,
    view: NoteView,
    strikes: [u8; 128],
    keys: [u8; 128],
    jacks: ModuleJacks,
    mix_level: Arc<AtomicF32>,
    ext_mix_level: Arc<AtomicF32>,
    out: Option<ModOut>,
    born: u32,
    trig_on: bool,
    last_midi: f32,
    follow: f32,
    rec: Option<Vec<f32>>,
    semis: f32,
}

impl Engine {
    pub fn new(s: Arc<Shared>, inbox: Option<Arc<NoteInboxRef>>, jacks: ModuleJacks, mix_level: Arc<AtomicF32>, ext_mix_level: Arc<AtomicF32>, out: Option<ModOut>) -> Engine {
        Engine {
            s,
            clip: None,
            voices: [Voice::OFF; VOICES],
            inbox,
            view: NoteView::default(),
            strikes: [0; 128],
            keys: [0; 128],
            jacks,
            mix_level,
            ext_mix_level,
            out,
            born: 0,
            trig_on: false,
            last_midi: 60.0,
            follow: 0.0,
            rec: None,
            semis: 0.0,
        }
    }

    fn start(&mut self, tag: u16, slice: usize, vel: f32, extra: f32, oneshot: bool, sr: f32) {
        let len = self.clip.as_ref().map_or(0, |c| c.data.len());
        if slice > PREVIEW || len == 0 {
            return;
        }
        let c = &self.s.cells[slice];
        let lo = (c.start.load(Relaxed) as usize).min(len);
        let hi = (c.end.load(Relaxed) as usize).min(len);
        if hi < lo + 2 {
            return;
        }
        let choke = c.choke.load(Relaxed);
        let mode = if oneshot { Mode::OneShot.code() } else { c.mode.load(Relaxed) };
        // A pad hit again cuts its own previous note; a choke group cuts its members.
        for v in self.voices.iter_mut() {
            if v.on && !v.fast && (v.tag == tag || (choke > 0 && v.choke == choke)) {
                v.cut(sr);
            }
        }
        let poly = self.s.poly.load(Relaxed).clamp(1, VOICES);
        let playing = self.voices.iter().filter(|v| v.on && !v.fast).count();
        if playing >= poly {
            if let Some(v) = self.voices.iter_mut().filter(|v| v.on && !v.fast).min_by_key(|v| v.born) {
                v.cut(sr);
            }
        }
        let slot = match self.voices.iter().position(|v| !v.on) {
            Some(i) => i,
            None => (0..VOICES).min_by_key(|i| self.voices[*i].born).unwrap_or(0),
        };
        let semis = c.tune.get() + extra + self.semis;
        let rate = 2f64.powf(semis as f64 / 12.0) * 48_000.0 / sr as f64;
        let reverse = c.reverse.load(Relaxed);
        let step = if reverse { -rate } else { rate };
        let sus = c.sustain.get().clamp(0.0, 1.0);
        let atk_frames = (c.attack_ms.get() * 0.001 * sr).max(48.0);
        let dec_frames = c.decay_ms.get() * 0.001 * sr;
        let rel_frames = (c.release_ms.get() * 0.001 * sr).max(96.0);
        let span = hi - lo;
        let tail_frames = (rel_frames as f64).min(span as f64 / rate / 2.0).max(1.0);
        self.born = self.born.wrapping_add(1);
        let pitch = c.pitch.get();
        self.last_midi = if pitch > 0.0 { pitch + semis } else { 60.0 + semis };
        self.voices[slot] = Voice {
            on: true,
            tag,
            slice: slice.min(255) as u8,
            choke,
            mode,
            fast: false,
            lo: lo as f64,
            hi: hi as f64,
            pos: if reverse { hi as f64 - 1.0 } else { lo as f64 },
            step,
            gain: c.gain.get() * (0.3 + 0.7 * vel.clamp(0.0, 1.0)),
            env: 0.0,
            stage: ATTACK,
            atk: 1.0 / atk_frames,
            dec: if sus >= 0.999 || dec_frames < 1.0 { 1.0 } else { (1.0 - sus) / dec_frames },
            sus,
            rel: 0.0,
            rel_frames,
            tail_src: tail_frames * rate,
            xf: (96.0f64).min(span as f64 / 4.0),
            born: self.born,
        };
    }

    fn release_tag(&mut self, tag: u16) {
        for v in self.voices.iter_mut() {
            if v.on && v.tag == tag {
                v.key_up();
            }
        }
    }

    fn root_of(&self, slice: usize) -> f32 {
        let p = self.s.cells[slice.min(PREVIEW)].pitch.get();
        if p > 0.0 { p } else { 60.0 }
    }

    fn note_on(&mut self, n: usize, vel: u8, sr: f32) {
        let base = self.s.base_note.load(Relaxed) as usize;
        let v = vel as f32 / 127.0;
        let count = self.s.nslices.load(Acquire);
        match self.s.note_mode.load(Relaxed) {
            0 => {
                if n >= base && n - base < PADS {
                    let sl = self.s.pad_slice[n - base].load(Relaxed);
                    if sl != NO_PAD {
                        self.start(TAG_NOTE + n as u16, sl as usize, v, 0.0, false, sr);
                    }
                }
            }
            1 => {
                if n >= base && n - base < count {
                    self.start(TAG_NOTE + n as u16, n - base, v, 0.0, false, sr);
                }
            }
            _ => {
                let sel = self.s.selected.load(Relaxed);
                if sel < count {
                    let extra = n as f32 - self.root_of(sel);
                    self.start(TAG_NOTE + n as u16, sel, v, extra, false, sr);
                }
            }
        }
    }

    fn pre_block(&mut self, frames: usize, sr: f32) {
        // A new clip.
        if self.s.clip_dirty.load(Acquire) {
            if let Ok(mut g) = self.s.clip_slot.try_lock() {
                std::mem::swap(&mut *g, &mut self.clip);
                self.s.clip_dirty.store(false, Release);
                for v in self.voices.iter_mut() {
                    v.on = false;
                }
            }
        }
        self.semis = self.jacks.semitones();
        // Events from the UI.
        while let Some(ev) = self.s.ring.pop() {
            let kind = (ev >> 24) as u8;
            let idx = ((ev >> 16) & 0xff) as usize;
            let vel = ((ev >> 8) & 0xff) as f32 / 127.0;
            match kind {
                k if k == Ev::PadOn as u8 => {
                    if idx < PADS {
                        let sl = self.s.pad_slice[idx].load(Relaxed);
                        if sl != NO_PAD {
                            self.start(idx as u16, sl as usize, vel, 0.0, false, sr);
                        }
                    }
                }
                k if k == Ev::PadOff as u8 => self.release_tag(idx as u16),
                k if k == Ev::SliceOn as u8 => self.start(TAG_NOTE + 128 + idx as u16, idx, vel, 0.0, false, sr),
                k if k == Ev::SliceOff as u8 => self.release_tag(TAG_NOTE + 128 + idx as u16),
                k if k == Ev::Audition as u8 => self.start(TAG_AUDITION, idx, vel.max(0.8), 0.0, true, sr),
                k if k == Ev::AuditionOff as u8 => self.release_tag(TAG_AUDITION),
                k if k == Ev::AllOff as u8 => {
                    for v in self.voices.iter_mut() {
                        if v.on {
                            let f = v.rel_frames;
                            v.release(f);
                        }
                    }
                }
                k if k == Ev::Kill as u8 => {
                    for v in self.voices.iter_mut() {
                        v.on = false;
                    }
                }
                _ => {}
            }
        }
        // Notes from other apps and MIDI.
        if let Some(inbox) = self.inbox.clone() {
            inbox.poll(&mut self.view);
            for n in 0..128 {
                if self.view.strikes[n] != self.strikes[n] {
                    self.strikes[n] = self.view.strikes[n];
                    self.note_on(n, self.view.keys[n].max(1), sr);
                } else if self.view.keys[n] == 0 && self.keys[n] > 0 {
                    self.release_tag(TAG_NOTE + n as u16);
                }
                self.keys[n] = self.view.keys[n];
            }
        }
        // The Trig jack strikes the selected slice and holds it while the CV is high.
        if self.jacks.poll_trig() {
            let sel = self.s.selected.load(Relaxed);
            if sel < self.s.nslices.load(Acquire) {
                self.trig_on = true;
                self.start(TAG_TRIG, sel, 1.0, 0.0, false, sr);
            }
        }
        if self.trig_on && !self.jacks.gate() {
            self.trig_on = false;
            self.release_tag(TAG_TRIG);
        }
        // Recording from the chosen audio source.
        let want = self.s.rec_on.load(Relaxed);
        if want && self.rec.is_none() {
            if let Ok(mut sp) = self.s.spare.try_lock() {
                if let Some(mut b) = sp.take() {
                    b.clear();
                    self.rec = Some(b);
                }
            }
        }
        let mut done = false;
        if let Some(rec) = self.rec.as_mut() {
            if want {
                if let Ok(src) = self.s.source.try_lock() {
                    if let Some(b) = src.as_ref() {
                        if let Ok(b) = b.try_lock() {
                            let n = b.len().min(frames).min(rec.capacity() - rec.len());
                            let mut peak = 0.0f32;
                            for x in &b[..n] {
                                peak = peak.max(x.abs());
                            }
                            rec.extend_from_slice(&b[..n]);
                            self.s.rec_peak.set(peak);
                        }
                    }
                }
                self.s.rec_len.store(rec.len(), Relaxed);
            }
            done = !want || rec.len() >= rec.capacity();
        }
        if done {
            if let Ok(mut f) = self.s.finished.try_lock() {
                *f = self.rec.take();
                self.s.rec_on.store(false, Relaxed);
            }
        }
    }

    fn post_block(&mut self, peak: f32) {
        let mut n = 0;
        let mut gates = 0u32;
        let mut banks = 0u32;
        for (i, v) in self.voices.iter().enumerate() {
            if v.on {
                n += 1;
                self.s.head_pos[i].store(v.pos.max(0.0) as u32, Relaxed);
                self.s.head_slice[i].store(v.slice, Relaxed);
                if v.stage != RELEASE && !v.fast && (v.slice as usize) < GATES {
                    gates |= 1 << v.slice;
                }
                if v.stage != RELEASE && !v.fast && (v.slice as usize) < MAX_SLICES {
                    banks |= 1 << (v.slice as usize / super::model::BANK);
                }
            } else {
                self.s.head_pos[i].store(u32::MAX, Relaxed);
            }
        }
        self.s.active.store(n, Relaxed);
        self.follow = peak.max(self.follow * 0.9);
        self.s.level.set(self.follow);
        if let Some(o) = &self.out {
            for (k, idx) in o.gates.iter().enumerate() {
                o.bus.set_source(*idx, if gates & (1 << k) != 0 { 1.0 } else { 0.0 });
            }
            for (k, idx) in o.bank_gates.iter().enumerate() {
                o.bus.set_source(*idx, if banks & (1 << k) != 0 { 1.0 } else { 0.0 });
            }
            if let Some(i) = o.voct {
                o.bus.set_source(i, ((self.last_midi - 60.0) / crate::modbus::VOCT_SEMITONES_PER_UNIT).clamp(-1.0, 1.0));
            }
            if let Some(i) = o.env {
                o.bus.set_source(i, self.follow.clamp(0.0, 1.0));
            }
        }
    }
}

impl crate::audio::AudioProcessor for Engine {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        let ch = channels.max(1);
        let frames = buffer.len() / ch;
        if frames == 0 {
            return;
        }
        self.pre_block(frames, sample_rate);
        let (g0, g1) = self.jacks.level_span();
        let mix = (self.mix_level.get() + self.ext_mix_level.get()).clamp(0.0, 2.0);
        let mut peak = 0.0f32;
        {
            let data: &[f32] = match &self.clip {
                Some(c) => &c.data,
                None => &[],
            };
            let st: Option<(&[f32], &[f32])> = match &self.clip {
                Some(c) if self.s.stereo.load(Relaxed) => c.stereo.as_ref().map(|(l, r)| (l.as_slice(), r.as_slice())),
                _ => None,
            };
            let voices = &mut self.voices;
            for f in 0..frames {
                let (mut al, mut ar) = (0.0, 0.0);
                for v in voices.iter_mut() {
                    if v.on {
                        let (l, r) = v.render(data, st);
                        al += l;
                        ar += r;
                    }
                }
                let g = g0 + (g1 - g0) * ((f + 1) as f32 / frames as f32);
                let (l, r) = (al * g * mix, ar * g * mix);
                peak = peak.max(l.abs().max(r.abs()));
                if ch >= 2 {
                    buffer[f * ch] += l;
                    buffer[f * ch + 1] += r;
                    for c in 2..ch {
                        buffer[f * ch + c] += 0.5 * (l + r);
                    }
                } else {
                    buffer[f * ch] += 0.5 * (l + r);
                }
            }
        }
        self.post_block(peak);
    }
}
