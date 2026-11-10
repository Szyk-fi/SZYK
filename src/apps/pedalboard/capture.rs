//! NAM capture pedals: "NAM Capture" (drive and pedal captures, Drive family) and "NAM Amp" (amp captures, Amp & Cab
//! family). Each holds one Neural Amp Modeler `.nam` file chosen from `sd/nam/` (and the factory example models that
//! ship in `assets/amp/models`), and runs it through the amp app's inference core (`amp_neural::neural`, not forked).
//!
//! * **Real-time rules.** Everything that allocates happens on a loader thread: the file is read, hashed, parsed and
//!   built into two voices (one per channel instance), a third copy is run over a test tone to prove it is finite, and
//!   only then are the voices handed over through a `try_lock` mailbox. The audio thread never allocates, frees or
//!   waits: it `try_lock`s the mailbox, and the voice it replaces goes back through another `try_lock` mailbox to be
//!   dropped on the UI thread (`NamSlot::reap`).
//! * **Glitch-free swap.** A new capture is faded in over 25 ms while the old one fades out (both run during the fade);
//!   dropping the capture fades to the dry signal in the same way. A capture is never cut.
//! * **Clean bypass.** With no capture, a missing / changed / corrupt / too heavy file, or a model that blows up, the
//!   pedal passes the input through untouched (unity, no trim or level) and the face says why.
//! * **Cost.** A capture costs `macs x rate` multiply-adds a second. It is refused when that is more than 85 % of one
//!   600 MHz core at 2 MAC/cycle (the same assumption `neural.rs` documents for the handheld), counting the other
//!   captures on the board; and at run time a pedal that keeps the audio block over 90 % busy drops its capture.
//! * **Persistence.** A board stores the capture by file name plus size and an FNV-1a hash of the file
//!   (`CapRef`). Loading checks both; a file that is missing or is not the one the board was saved with leaves the pedal
//!   in bypass with a warning, and the reference is kept, so saving the board again does not lose it.

use super::defs::*;
use super::dsp::db;
use super::engine::SLOTS;
use crate::apps::amp_neural::neural::{self, Loaded, Resampler};
use crate::util::primed_mutex;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub const EMPTY_MSG: &str = "EMPTY - add .nam files to sd/nam/";
/// Largest file read (a standard WaveNet is 0.4 MB).
const MAX_FILE: u64 = 32 * 1024 * 1024;
/// The handheld's compute budget for captures: one core at 600 MHz doing 2 f32 MACs a cycle, of which 85 % may be used.
const MCU_MHZ: f32 = 600.0;
const MACS_PER_CYCLE: f32 = 2.0;
pub const MAX_LOAD: f32 = 0.85;
const FADE_SECS: f32 = 0.025;
const LIB_MAX: usize = 256;
const LIB_TTL: Duration = Duration::from_secs(3);
const RETIRED: usize = 8;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// ----------------------------------------------------------------------------------------------- file references

pub fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// A file name that can only name a file inside the capture folder (a shared board is not trusted).
pub fn plain_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 160
        && !s.starts_with('.')
        && !s.contains(['/', '\\', ':'])
        && !s.contains("..")
        && !s.chars().any(|c| c.is_control())
        && s.to_ascii_lowercase().ends_with(".nam")
}

pub fn stem(file: &str) -> &str {
    file.rsplit_once('.').map_or(file, |(a, _)| a)
}

/// Which capture a pedal holds: the file name, and what the file looked like when the board was saved (`size` 0 means
/// "not checked": a capture just picked, before it has been read).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapRef {
    pub file: String,
    pub size: u64,
    pub hash: u64,
}

impl CapRef {
    pub fn named(file: &str) -> CapRef {
        CapRef { file: file.to_string(), size: 0, hash: 0 }
    }
    pub fn to_json(&self) -> Value {
        json!({ "file": self.file, "size": self.size, "hash": format!("{:016x}", self.hash) })
    }
    pub fn from_json(v: &Value) -> Option<CapRef> {
        let file = v.get("file")?.as_str()?;
        if !plain_name(file) {
            return None;
        }
        let size = v.get("size").and_then(|x| x.as_u64()).unwrap_or(0);
        let hash = v.get("hash").and_then(|x| x.as_str()).and_then(|h| u64::from_str_radix(h, 16).ok()).unwrap_or(0);
        Some(CapRef { file: file.to_string(), size, hash })
    }
}

// ----------------------------------------------------------------------------------------------- the library

#[derive(Clone, Debug)]
pub struct LibEntry {
    pub file: String,
    /// One of the examples that ship with the device (not from the card).
    pub factory: bool,
}

struct LibInner {
    dirs: Vec<PathBuf>,
    factory: Option<PathBuf>,
    cache: Vec<LibEntry>,
    at: Option<Instant>,
}

/// Where captures come from: `sd/nam/` first (the card wins a name clash), then the factory examples.
pub struct NamLib {
    inner: Mutex<LibInner>,
}

impl NamLib {
    pub fn standard() -> NamLib {
        let bundled = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets").join("amp").join("models");
        NamLib { inner: Mutex::new(LibInner { dirs: vec![crate::apps::sd_browser::sd_root().join("nam"), bundled.clone()], factory: Some(bundled), cache: Vec::new(), at: None }) }
    }
    pub fn with_dirs(dirs: Vec<PathBuf>) -> NamLib {
        NamLib { inner: Mutex::new(LibInner { dirs, factory: None, cache: Vec::new(), at: None }) }
    }
    pub fn set_dirs(&self, dirs: Vec<PathBuf>) {
        let mut g = lock(&self.inner);
        g.dirs = dirs;
        g.factory = None;
        g.at = None;
    }
    fn scan(g: &mut LibInner) {
        let mut out: Vec<LibEntry> = Vec::new();
        for d in &g.dirs {
            let Ok(rd) = std::fs::read_dir(d) else { continue };
            for e in rd.flatten() {
                let p = e.path();
                let file = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                if plain_name(&file) && p.is_file() && !out.iter().any(|q| q.file == file) {
                    let factory = g.factory.as_ref().is_some_and(|f| p.starts_with(f));
                    out.push(LibEntry { file, factory });
                }
            }
        }
        out.sort_by_key(|e| e.file.to_lowercase());
        out.truncate(LIB_MAX);
        g.cache = out;
        g.at = Some(Instant::now());
    }
    /// The captures on offer, sorted by name (re-read at most every few seconds, or at once after `rescan`).
    pub fn entries(&self) -> Vec<LibEntry> {
        let mut g = lock(&self.inner);
        if g.at.map_or(true, |t| t.elapsed() > LIB_TTL) {
            NamLib::scan(&mut g);
        }
        g.cache.clone()
    }
    pub fn rescan(&self) {
        lock(&self.inner).at = None;
    }
    pub fn find(&self, file: &str) -> Option<PathBuf> {
        if !plain_name(file) {
            return None;
        }
        let g = lock(&self.inner);
        g.dirs.iter().map(|d| d.join(file)).find(|p| p.is_file())
    }
}

// ----------------------------------------------------------------------------------------------- budget

/// The share of the real-time budget each slot's capture uses, so two heavy captures cannot both be admitted.
pub struct NamBudget {
    used: [AtomicU32; SLOTS],
    /// Serialises admissions, so two loader threads cannot both be told there is room for the same share.
    gate: Mutex<()>,
}
impl NamBudget {
    pub fn new() -> NamBudget {
        NamBudget { used: std::array::from_fn(|_| AtomicU32::new(0)), gate: Mutex::new(()) }
    }
    /// Takes `load` for `slot` (replacing what it held) unless the other slots' captures leave too little room; on
    /// refusal returns the share the others use.
    pub fn try_reserve(&self, slot: usize, load: f32) -> Result<(), f32> {
        let _g = lock(&self.gate);
        let others = self.others(slot);
        if others + load > MAX_LOAD {
            return Err(others);
        }
        self.set(slot, load);
        Ok(())
    }
    pub fn set(&self, slot: usize, load: f32) {
        self.used[slot.min(SLOTS - 1)].store((load.max(0.0) * 1e6) as u32, Ordering::Relaxed);
    }
    pub fn others(&self, slot: usize) -> f32 {
        (0..SLOTS).filter(|&i| i != slot).map(|i| self.used[i].load(Ordering::Relaxed) as f32 * 1e-6).sum()
    }
    pub fn total(&self) -> f32 {
        (0..SLOTS).map(|i| self.used[i].load(Ordering::Relaxed) as f32 * 1e-6).sum()
    }
}
impl Default for NamBudget {
    fn default() -> Self {
        NamBudget::new()
    }
}

/// Share of the budget a model needs at its own rate.
pub fn load_of(macs: u64, rate: f32) -> f32 {
    macs as f32 * rate / (MCU_MHZ * 1e6 * MACS_PER_CYCLE)
}

// ----------------------------------------------------------------------------------------------- the slot's capture

pub const ST_NONE: u8 = 0;
pub const ST_LOADING: u8 = 1;
pub const ST_READY: u8 = 2;
pub const ST_FAULT: u8 = 3;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Reason {
    Ok = 0,
    NoCapture,
    Missing,
    Changed,
    Unreadable,
    Heavy,
    Numeric,
    Overload,
}
impl Reason {
    fn from_u8(v: u8) -> Reason {
        match v {
            1 => Reason::NoCapture,
            2 => Reason::Missing,
            3 => Reason::Changed,
            4 => Reason::Unreadable,
            5 => Reason::Heavy,
            6 => Reason::Numeric,
            7 => Reason::Overload,
            _ => Reason::Ok,
        }
    }
}

#[derive(Default)]
struct Meta {
    want: Option<CapRef>,
    arch: String,
    msg: String,
    load: f32,
    loudness: Option<f32>,
}

/// What the screen shows about a pedal's capture.
#[derive(Clone, Debug)]
pub struct Status {
    pub state: u8,
    pub reason: Reason,
    /// The capture's name (file name without `.nam`), `EMPTY` or `NONE`.
    pub name: String,
    /// Why the pedal is in bypass, or `LOADING...`; empty when the capture is running.
    pub text: String,
    /// Architecture and cost, when loaded.
    pub detail: String,
    pub index: Option<usize>,
    pub count: usize,
    pub factory: bool,
}

type Inbox = Mutex<Option<(u32, Box<Voice>)>>;

/// The capture of one slot: shared between the UI (which chooses), the loader thread (which builds) and the slot's two
/// pedal instances on the audio thread (which play). See the module docs for who may do what.
pub struct NamSlot {
    index: usize,
    lib: Arc<NamLib>,
    budget: Arc<NamBudget>,
    gen: AtomicU32,
    state: AtomicU8,
    reason: AtomicU8,
    /// Bumped whenever the pedals must let go of their capture (cleared, faulted).
    clear_gen: AtomicU32,
    /// Bumped by every new pair of pedal instances; a voice is only taken by the pair it was built for.
    owner: AtomicU32,
    /// Counts voices taken by the audio side (so a test can wait for a hand-over).
    taken: AtomicU32,
    guard_on: AtomicBool,
    inbox: [Inbox; 2],
    retired: Mutex<[Option<Box<Voice>>; RETIRED]>,
    meta: Mutex<Meta>,
}

impl NamSlot {
    pub fn new(index: usize, lib: Arc<NamLib>, budget: Arc<NamBudget>) -> NamSlot {
        NamSlot {
            index,
            lib,
            budget,
            gen: AtomicU32::new(0),
            state: AtomicU8::new(ST_NONE),
            reason: AtomicU8::new(Reason::NoCapture as u8),
            clear_gen: AtomicU32::new(0),
            owner: AtomicU32::new(0),
            taken: AtomicU32::new(0),
            guard_on: AtomicBool::new(true),
            inbox: [primed_mutex(None), primed_mutex(None)],
            retired: primed_mutex(std::array::from_fn(|_| None)),
            meta: Mutex::new(Meta::default()),
        }
    }
    pub fn lib(&self) -> &Arc<NamLib> {
        &self.lib
    }
    pub fn state(&self) -> u8 {
        self.state.load(Ordering::Acquire)
    }
    pub fn reason(&self) -> Reason {
        Reason::from_u8(self.reason.load(Ordering::Acquire))
    }
    pub fn generation(&self) -> u32 {
        self.gen.load(Ordering::Acquire)
    }
    pub fn taken(&self) -> u32 {
        self.taken.load(Ordering::Acquire)
    }
    /// The run-time overload guard (on by default; a test on a busy machine may turn it off).
    pub fn set_guard(&self, on: bool) {
        self.guard_on.store(on, Ordering::Relaxed);
    }
    /// The capture this pedal holds, for a scene or a board: kept even while the file is missing, so a board shared
    /// from a card with more files survives being opened and saved on a card with fewer.
    pub fn wanted(&self) -> Option<CapRef> {
        lock(&self.meta).want.clone()
    }

    /// UI thread: a new pair of pedal instances was built for this slot. Returns their owner id.
    pub fn begin_owner(&self) -> u32 {
        self.owner.fetch_add(1, Ordering::AcqRel) + 1
    }

    /// UI thread: the slot just got a NAM pedal. A fresh pedal takes the first capture on offer; a rebuilt one (the
    /// device rate changed) asks again for the one it had.
    pub fn started(self: &Arc<Self>, fresh: bool) {
        if fresh {
            let first = self.lib.entries().first().map(|e| CapRef::named(&e.file));
            self.request(first);
        } else {
            let w = self.wanted();
            self.request(w);
        }
    }

    /// UI thread: the slot holds some other pedal (or none) now.
    pub fn release(&self) {
        let mut m = lock(&self.meta);
        self.gen.fetch_add(1, Ordering::AcqRel);
        m.want = None;
        self.drop_inbox();
        self.budget.set(self.index, 0.0);
        self.state.store(ST_NONE, Ordering::Release);
        self.reason.store(Reason::NoCapture as u8, Ordering::Release);
        self.clear_gen.fetch_add(1, Ordering::AcqRel);
    }

    fn drop_inbox(&self) {
        for b in &self.inbox {
            let old = lock(b).take();
            drop(old);
        }
    }

    /// UI thread: choose a capture (or none). Returns at once; the file is read and built on a thread. Until the new
    /// capture is ready the old one keeps playing, and then the two crossfade.
    pub fn request(self: &Arc<Self>, want: Option<CapRef>) {
        // the generation, the wish and the state change together, under the lock a loader takes to deliver
        let mut m = lock(&self.meta);
        let g = self.gen.fetch_add(1, Ordering::AcqRel) + 1;
        m.want = want.clone();
        m.msg.clear();
        m.arch.clear();
        m.loudness = None;
        m.load = 0.0;
        let Some(w) = want else {
            self.drop_inbox();
            self.budget.set(self.index, 0.0);
            self.state.store(ST_NONE, Ordering::Release);
            self.reason.store(Reason::NoCapture as u8, Ordering::Release);
            self.clear_gen.fetch_add(1, Ordering::AcqRel);
            return;
        };
        self.reason.store(Reason::Ok as u8, Ordering::Release);
        self.state.store(ST_LOADING, Ordering::Release);
        drop(m);
        let me = self.clone();
        let spawned = std::thread::Builder::new().name("nam-load".into()).spawn(move || {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| build(&me, g, &w)));
            if r.is_err() {
                me.fault(g, Reason::Unreadable, "the file crashed the loader".into());
            }
        });
        if spawned.is_err() {
            self.fault(g, Reason::Unreadable, "cannot start the loader".into());
        }
    }

    /// UI thread: make the pedal hold `want` (a scene or board is being applied). Does nothing when it already does.
    pub fn sync(self: &Arc<Self>, want: Option<CapRef>) {
        // exactly the same: a capture that was only named (not yet read) is not yet known to be the one the board used
        let same = self.wanted() == want;
        if same && self.state() != ST_FAULT {
            return;
        }
        self.request(want);
    }

    /// UI thread: the next / previous capture in the library (wrapping). Returns its name, or `None` when there are none.
    pub fn step(self: &Arc<Self>, dir: i32) -> Option<String> {
        self.lib.rescan();
        let list = self.lib.entries();
        if list.is_empty() {
            return None;
        }
        let cur = self.wanted().and_then(|w| list.iter().position(|e| e.file == w.file));
        let n = list.len() as i32;
        let at = match cur {
            Some(i) => (i as i32 + dir).rem_euclid(n),
            None if dir >= 0 => 0,
            None => n - 1,
        };
        let file = list[at as usize].file.clone();
        self.request(Some(CapRef::named(&file)));
        Some(stem(&file).to_string())
    }

    /// Blocks until a pending load has finished (tests, and anything that must not race the loader).
    pub fn wait_idle(&self, limit: Duration) -> bool {
        let t = Instant::now();
        while self.state() == ST_LOADING {
            if t.elapsed() > limit {
                return false;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        true
    }

    /// Loader thread: the capture of generation `g` cannot be used.
    fn fault(&self, g: u32, why: Reason, msg: String) {
        let mut m = lock(&self.meta);
        if self.gen.load(Ordering::Acquire) != g {
            return;
        }
        m.msg = msg;
        self.budget.set(self.index, 0.0);
        self.drop_inbox();
        self.reason.store(why as u8, Ordering::Release);
        self.state.store(ST_FAULT, Ordering::Release);
        self.clear_gen.fetch_add(1, Ordering::AcqRel);
    }

    /// Loader thread: take `load` of the board's budget for this slot. `Err(None)`: the request is stale.
    fn reserve(&self, g: u32, load: f32) -> Result<(), Option<f32>> {
        let _m = lock(&self.meta);
        if self.gen.load(Ordering::Acquire) != g {
            return Err(None);
        }
        self.budget.try_reserve(self.index, load).map_err(Some)
    }

    /// Audio thread: this capture just failed at run time. Only atomics are touched.
    fn audio_fail(&self, why: Reason) {
        self.reason.store(why as u8, Ordering::Release);
        self.state.store(ST_FAULT, Ordering::Release);
        self.clear_gen.fetch_add(1, Ordering::AcqRel);
        self.budget.set(self.index, 0.0);
    }

    /// How many voices are waiting to be dropped by `reap` (tests).
    #[cfg(test)]
    pub fn pending_retired(&self) -> usize {
        lock(&self.retired).iter().flatten().count()
    }

    /// UI thread: drop what the audio thread has handed back.
    pub fn reap(&self) {
        let mut old: [Option<Box<Voice>>; RETIRED] = std::array::from_fn(|_| None);
        if let Ok(mut g) = self.retired.try_lock() {
            for (o, s) in old.iter_mut().zip(g.iter_mut()) {
                *o = s.take();
            }
        }
        drop(old);
    }

    pub fn status(&self) -> Status {
        let state = self.state();
        let reason = self.reason();
        let (want, msg, arch, load, loudness) = {
            let m = lock(&self.meta);
            (m.want.clone(), m.msg.clone(), m.arch.clone(), m.load, m.loudness)
        };
        let list = self.lib.entries();
        let index = want.as_ref().and_then(|w| list.iter().position(|e| e.file == w.file));
        let factory = index.is_some_and(|i| list[i].factory);
        let file = want.as_ref().map(|w| w.file.clone()).unwrap_or_default();
        let name = match &want {
            Some(w) => stem(&w.file).to_string(),
            None if list.is_empty() => "EMPTY".to_string(),
            None => "NONE".to_string(),
        };
        let text = match state {
            ST_LOADING => "LOADING...".to_string(),
            ST_NONE if list.is_empty() => EMPTY_MSG.to_string(),
            ST_NONE => "NO CAPTURE CHOSEN - tap < or > (passing sound through)".to_string(),
            ST_FAULT => match reason {
                Reason::Missing => format!("BYPASSED - FILE MISSING: {file}"),
                Reason::Changed => format!("BYPASSED - FILE CHANGED: {file} is not the one this board used"),
                Reason::Heavy => format!("BYPASSED - {msg}"),
                Reason::Numeric => "BYPASSED - MODEL UNSTABLE (output left the safe range)".to_string(),
                Reason::Overload => "BYPASSED - TOO SLOW for real time on this device".to_string(),
                _ => format!("BYPASSED - CANNOT LOAD: {msg}"),
            },
            _ => String::new(),
        };
        let detail = if state == ST_READY {
            let lm = match loudness {
                Some(l) if l.is_finite() => format!("  loudness {l:.1} dB"),
                _ => "  no loudness data".to_string(),
            };
            format!("{arch}  {:.0}% of budget{lm}", load * 100.0 / MAX_LOAD)
        } else {
            String::new()
        };
        Status { state, reason, name, text, detail, index, count: list.len(), factory }
    }
}

fn read_capped(path: &Path) -> Result<Vec<u8>, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("cannot read: {e}"))?;
    if meta.len() > MAX_FILE {
        return Err("file too large".into());
    }
    std::fs::read(path).map_err(|e| format!("cannot read: {e}"))
}

/// The loader thread's whole job for one request. Every step checks that nobody has asked for something else since.
fn build(slot: &Arc<NamSlot>, g: u32, want: &CapRef) {
    let stale = || slot.gen.load(Ordering::Acquire) != g;
    if stale() {
        return;
    }
    let Some(path) = slot.lib.find(&want.file) else { return slot.fault(g, Reason::Missing, String::new()) };
    let bytes = match read_capped(&path) {
        Ok(b) => b,
        Err(e) => return slot.fault(g, Reason::Unreadable, e),
    };
    let (size, hash) = (bytes.len() as u64, fnv1a(&bytes));
    if want.size != 0 && (want.size != size || want.hash != hash) {
        return slot.fault(g, Reason::Changed, String::new());
    }
    let json: Value = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(e) => return slot.fault(g, Reason::Unreadable, format!("not valid JSON ({e})").chars().take(60).collect()),
    };
    drop(bytes);
    if stale() {
        return;
    }
    // Every weight is used about once per sample, so half the weight count is a safe floor for the cost: a model that
    // is far too big is refused before the (slow) build and warm-up.
    let weights = json.get("weights").and_then(|w| w.as_array()).map_or(0, |w| w.len());
    let guess = json.get("sample_rate").and_then(|r| r.as_f64()).map_or(48_000.0, |r| r as f32).clamp(8_000.0, 192_000.0);
    if load_of(weights as u64 / 2, guess) > MAX_LOAD {
        return slot.fault(g, Reason::Heavy, format!("TOO HEAVY: needs at least {:.0}% of the real-time budget", load_of(weights as u64 / 2, guess) * 100.0 / MAX_LOAD));
    }
    let first = match neural::load_value(&json) {
        Ok(m) => m,
        Err(e) => return slot.fault(g, Reason::Unreadable, e.chars().take(60).collect()),
    };
    let rate = first.info.rate.filter(|r| r.is_finite() && *r > 4000.0).unwrap_or(48_000.0);
    let load = load_of(first.info.macs, rate);
    if load > MAX_LOAD {
        return slot.fault(g, Reason::Heavy, format!("TOO HEAVY: needs {:.0}% of the real-time budget", load * 100.0 / MAX_LOAD));
    }
    match slot.reserve(g, load) {
        Ok(()) => {}
        Err(None) => return,
        Err(Some(others)) => return slot.fault(g, Reason::Heavy, format!("TOO HEAVY: the board's other captures already use {:.0}% of the budget", others * 100.0 / MAX_LOAD)),
    }
    // a third copy proves the model is finite on a guitar-like signal before anyone hears it
    let (second, mut probe) = match (neural::load_value(&json), neural::load_value(&json)) {
        (Ok(a), Ok(b)) => (a, b),
        _ => return slot.fault(g, Reason::Unreadable, "the model builds only once".into()),
    };
    let mut worst = 0.0f32;
    for i in 0..2400 {
        let env = if i < 1200 { 0.25 } else { 1.0 };
        let y = probe.tick(env * (i as f32 * 0.0286).sin());
        if !y.is_finite() {
            return slot.fault(g, Reason::Numeric, String::new());
        }
        worst = worst.max(y.abs());
    }
    if worst > 200.0 {
        return slot.fault(g, Reason::Numeric, String::new());
    }
    drop(probe);
    if stale() {
        return;
    }
    let info = first.info.clone();
    let (va, vb) = (Voice::new(first), Voice::new(second));
    let owner = slot.owner.load(Ordering::Acquire);
    let mut m = lock(&slot.meta);
    if stale() {
        return;
    }
    let mut i0 = lock(&slot.inbox[0]);
    let mut i1 = lock(&slot.inbox[1]);
    *i0 = Some((owner, va));
    *i1 = Some((owner, vb));
    m.want = Some(CapRef { file: want.file.clone(), size, hash });
    m.arch = info.arch.clone();
    m.load = load;
    m.loudness = info.loudness;
    m.msg.clear();
    slot.budget.set(slot.index, load);
    slot.reason.store(Reason::Ok as u8, Ordering::Release);
    slot.state.store(ST_READY, Ordering::Release);
}

// ----------------------------------------------------------------------------------------------- a voice

const CHUNK: usize = 32;

/// One running copy of a capture: the model, the sample-rate bridge for a device whose rate differs from the model's,
/// and the loudness-match gain. Built on the loader thread, played on the audio thread, dropped on the UI thread.
pub struct Voice {
    m: Box<Loaded>,
    down: Resampler,
    up: Resampler,
    fifo: [f32; 256],
    head: usize,
    len: usize,
    last: f32,
    match_gain: f32,
    mg: f32,
}

impl Voice {
    pub fn new(m: Box<Loaded>) -> Box<Voice> {
        let match_gain = m.level_match_gain();
        Box::new(Voice { m, down: Resampler::new(1.0), up: Resampler::new(1.0), fifo: [0.0; 256], head: 0, len: 4, last: 0.0, match_gain, mg: match_gain })
    }
    pub fn match_gain(&self) -> f32 {
        self.match_gain
    }

    #[inline]
    fn push(&mut self, x: f32) {
        if self.len < self.fifo.len() {
            let at = (self.head + self.len) % self.fifo.len();
            self.fifo[at] = x;
            self.len += 1;
        }
    }
    #[inline]
    fn pop(&mut self) -> f32 {
        if self.len == 0 {
            return self.last;
        }
        let x = self.fifo[self.head];
        self.head = (self.head + 1) % self.fifo.len();
        self.len -= 1;
        self.last = x;
        x
    }

    /// Runs the model over `x` (at the device rate `sr`) into `y`, scaled by the smoothed match gain. Returns false when
    /// the model produced a non-finite sample (those are replaced by 0 here, but the caller must drop the voice).
    pub fn run(&mut self, x: &[f32], y: &mut [f32], sr: f32, match_on: bool) -> bool {
        let n = x.len().min(y.len());
        let mut ok = true;
        let mut at = 0;
        while at < n {
            let m = (n - at).min(CHUNK);
            ok &= self.run_chunk(&x[at..at + m], &mut y[at..at + m], sr);
            at += m;
        }
        let tgt = if match_on { self.match_gain } else { 1.0 };
        let coef = 1.0 - (-1.0 / (0.02 * sr)).exp();
        for v in y[..n].iter_mut() {
            self.mg += (tgt - self.mg) * coef;
            *v *= self.mg;
        }
        ok
    }

    fn run_chunk(&mut self, x: &[f32], y: &mut [f32], sr: f32) -> bool {
        let mut ok = true;
        let mr = self.m.info.rate.filter(|r| r.is_finite() && *r > 4000.0).unwrap_or(sr);
        let ratio = (mr / sr).clamp(0.25, 4.0);
        if (ratio - 1.0).abs() < 0.002 {
            for (o, i) in y.iter_mut().zip(x) {
                let v = self.m.tick(*i);
                *o = if v.is_finite() { v } else { ok = false; 0.0 };
            }
            return ok;
        }
        self.down.set_step(1.0 / ratio as f64);
        self.up.set_step(ratio as f64);
        let mut a = [0.0f32; 160];
        let mut b = [0.0f32; 160];
        let mut c = [0.0f32; 160];
        let k = self.down.process(x, &mut a);
        for i in 0..k {
            let v = self.m.tick(a[i]);
            b[i] = if v.is_finite() { v } else { ok = false; 0.0 };
        }
        let j = self.up.process(&b[..k], &mut c);
        for i in 0..j {
            self.push(c[i]);
        }
        for o in y.iter_mut() {
            *o = self.pop();
        }
        ok
    }
}

// ----------------------------------------------------------------------------------------------- run-time guard

/// Drops a capture that keeps the audio block nearly full: the exponential average of busy time over the block time
/// must stay above `LIMIT` for `BLOCKS` blocks in a row.
pub struct Guard {
    ema: f32,
    over: u32,
}
impl Guard {
    pub const LIMIT: f32 = 0.9;
    pub const BLOCKS: u32 = 200;
    pub fn new() -> Guard {
        Guard { ema: 0.0, over: 0 }
    }
    /// `busy` = time spent / time available for the block. True when the capture must go.
    pub fn feed(&mut self, busy: f32) -> bool {
        self.ema += (busy.min(8.0) - self.ema) * 0.1;
        if self.ema > Guard::LIMIT {
            self.over += 1;
        } else {
            self.over = 0;
        }
        self.over >= Guard::BLOCKS
    }
}
impl Default for Guard {
    fn default() -> Self {
        Guard::new()
    }
}

// ----------------------------------------------------------------------------------------------- the pedal

pub struct NamPedal {
    slot: Option<Arc<NamSlot>>,
    ch: usize,
    owner: u32,
    seen_clear: u32,
    cur: Option<Box<Voice>>,
    prev: Option<Box<Voice>>,
    spare: [Option<Box<Voice>>; 2],
    w_c: f32,
    w_p: f32,
    g_in: f32,
    g_out: f32,
    guard: Guard,
}

impl NamPedal {
    pub fn new(_sr: f32) -> NamPedal {
        NamPedal { slot: None, ch: 0, owner: 0, seen_clear: 0, cur: None, prev: None, spare: [None, None], w_c: 0.0, w_p: 0.0, g_in: f32::NAN, g_out: f32::NAN, guard: Guard::new() }
    }
    pub fn has_capture(&self) -> bool {
        self.cur.is_some()
    }
}

/// Audio thread: give a voice back for the UI thread to drop. Never drops it here.
fn retire(slot: &NamSlot, spare: &mut [Option<Box<Voice>>; 2], v: Box<Voice>) {
    let mut v = Some(v);
    if let Ok(mut g) = slot.retired.try_lock() {
        for s in g.iter_mut() {
            if s.is_none() {
                *s = v.take();
                return;
            }
        }
    }
    for s in spare.iter_mut() {
        if s.is_none() {
            *s = v.take();
            return;
        }
    }
    // the UI has not reaped for a long time: leak rather than free on the audio thread
    std::mem::forget(v);
}

impl Pedal for NamPedal {
    fn attach_capture(&mut self, slot: Arc<NamSlot>, ch: usize, owner: u32) {
        self.seen_clear = slot.clear_gen.load(Ordering::Acquire);
        self.slot = Some(slot);
        self.ch = ch.min(1);
        self.owner = owner;
    }

    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let Some(slot) = self.slot.clone() else { return };
        let slot: &NamSlot = &slot;
        // hand-backs that could not be placed earlier
        for i in 0..2 {
            if let Some(old) = self.spare[i].take() {
                retire(slot, &mut self.spare, old);
            }
        }
        // the capture was cleared or failed: fade it out
        let cg = slot.clear_gen.load(Ordering::Acquire);
        if cg != self.seen_clear {
            self.seen_clear = cg;
            if let Some(old) = self.cur.take() {
                if let Some(p) = self.prev.take() {
                    retire(slot, &mut self.spare, p);
                }
                self.prev = Some(old);
                self.w_p = self.w_c;
                self.w_c = 0.0;
            }
        }
        // a new capture is waiting (unless the last swap is still fading out)
        if self.prev.is_none() || self.w_p < 0.02 {
            if let Ok(mut g) = slot.inbox[self.ch].try_lock() {
                let tag = g.as_ref().map(|(o, _)| *o);
                match tag {
                    Some(o) if o == self.owner => {
                        if let Some((_, nv)) = g.take() {
                            if let Some(p) = self.prev.take() {
                                retire(slot, &mut self.spare, p);
                            }
                            if let Some(old) = self.cur.take() {
                                self.w_p = self.w_c;
                                self.prev = Some(old);
                            } else {
                                self.w_p = 0.0;
                            }
                            self.cur = Some(nv);
                            self.w_c = 0.0;
                            slot.taken.fetch_add(1, Ordering::AcqRel);
                        }
                    }
                    // built for an older pair of pedals: hand it back
                    Some(o) if o < self.owner => {
                        if let Some((_, old)) = g.take() {
                            retire(slot, &mut self.spare, old);
                        }
                    }
                    _ => {}
                }
            }
        }
        if self.cur.is_none() && self.prev.is_none() {
            self.w_c = 0.0;
            self.w_p = 0.0;
            return;
        }
        for chunk in io.chunks_mut(CHUNK) {
            self.block(slot, chunk, v, c);
        }
    }
}

impl NamPedal {
    fn block(&mut self, slot: &NamSlot, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let n = io.len();
        let (trim, outg, match_on) = (db(v[0]), db(v[1]), v[2] > 0.5);
        if self.g_in.is_nan() {
            self.g_in = trim;
            self.g_out = outg;
        }
        let (gi0, go0) = (self.g_in, self.g_out);
        self.g_in = trim;
        self.g_out = outg;
        let mut dry = [0.0f32; CHUNK];
        let mut xin = [0.0f32; CHUNK];
        for i in 0..n {
            let t = (i + 1) as f32 / n as f32;
            let x = if io[i].is_finite() { io[i] } else { 0.0 };
            dry[i] = x;
            xin[i] = (x * (gi0 + (trim - gi0) * t)).clamp(-8.0, 8.0);
        }
        let t0 = Instant::now();
        let mut yc = [0.0f32; CHUNK];
        let mut yp = [0.0f32; CHUNK];
        let mut bad = false;
        if let Some(m) = self.cur.as_mut() {
            bad = !m.run(&xin[..n], &mut yc[..n], c.sr, match_on);
        }
        if let Some(m) = self.prev.as_mut() {
            m.run(&xin[..n], &mut yp[..n], c.sr, match_on);
        }
        if bad {
            if let Some(old) = self.cur.take() {
                retire(slot, &mut self.spare, old);
            }
            self.w_c = 0.0;
            slot.audio_fail(Reason::Numeric);
            self.seen_clear = slot.clear_gen.load(Ordering::Acquire);
        } else if self.cur.is_some() && slot.guard_on.load(Ordering::Relaxed) {
            let busy = t0.elapsed().as_secs_f32() / (n as f32 / c.sr.max(8000.0));
            if self.guard.feed(busy) {
                if let Some(old) = self.cur.take() {
                    retire(slot, &mut self.spare, old);
                }
                self.w_c = 0.0;
                slot.audio_fail(Reason::Overload);
                self.seen_clear = slot.clear_gen.load(Ordering::Acquire);
                self.guard = Guard::new();
            }
        }
        let step = 1.0 / (FADE_SECS * c.sr.max(8000.0));
        let has_c = self.cur.is_some();
        for i in 0..n {
            if has_c {
                self.w_c = (self.w_c + step).min(1.0);
            }
            self.w_p = (self.w_p - step).max(0.0);
            if self.w_c + self.w_p > 1.0 {
                self.w_c = 1.0 - self.w_p;
            }
            let wd = 1.0 - self.w_c - self.w_p;
            let t = (i + 1) as f32 / n as f32;
            let go = go0 + (outg - go0) * t;
            let y = dry[i] * wd + (yc[i] * self.w_c + yp[i] * self.w_p) * go;
            io[i] = if y.is_finite() { y } else { dry[i] };
        }
        if self.prev.is_some() && self.w_p <= 0.0 {
            if let Some(p) = self.prev.take() {
                retire(slot, &mut self.spare, p);
            }
        }
    }
}

// ----------------------------------------------------------------------------------------------- the two pedals

static CAPTURE_CTLS: [Ctl; 3] = [knob("TRIM", 0.5, Unit::db(-12.0, 12.0)), knob("LEVEL", 0.5, Unit::db(-18.0, 18.0)), sw("MATCH", &["OFF", "ON"], 1)];
static AMP_CTLS: [Ctl; 3] = [knob("TRIM", 0.5, Unit::db(-12.0, 12.0)), knob("LEVEL", 0.5, Unit::db(-18.0, 18.0)), sw("MATCH", &["OFF", "ON"], 1)];

fn make_nam(sr: f32) -> Box<dyn Pedal> {
    Box::new(NamPedal::new(sr))
}

pub static DEFS: [PedalDef; 2] = [
    pdef("nam_capture", "NAM Capture", Cat::Drive, &CAPTURE_CTLS, look(0x15262B, 0x4FD1C5, 0x0A1214, 0xE6FFFB, 0xE4FBF7, 0x4FD1C5, Case::Compact), make_nam,
        "A NAM capture (.nam file from sd/nam/) of a drive, fuzz or boost pedal. TRIM sets how hard it is hit, LEVEL the output; MATCH evens out loud and quiet captures."),
    pdef("nam_amp", "NAM Amp", Cat::Amp, &AMP_CTLS, look(0x3A1F2E, 0xF0C8A0, 0x120A0E, 0xFFEAD2, 0xFBEBDD, 0xFFB070, Case::Wide), make_nam,
        "A NAM capture (.nam file from sd/nam/) of an amp, or of an amp and cab. Follow it with a cab pedal for a bare head. MATCH evens out loud and quiet captures."),
];

/// True for the pedals that hold a capture.
pub fn is_capture(def: &PedalDef) -> bool {
    DEFS.iter().any(|d| d.id == def.id)
}
