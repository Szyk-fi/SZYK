//! Lets one app's rendered audio be tapped by another before the final
//! mix -- e.g. Clouds granulating Plaits' live output. Parallel to
//! modbus.rs, but carries a whole per-block signal instead of one
//! number: a source app overwrites its published buffer with its
//! rendered mono block every `process()` call; a consumer (Clouds)
//! reads whatever's currently there.
//!
//! Since every app's processor runs once per callback in the shared
//! MixBus (see audio.rs) in a fixed order, a consumer sees the
//! source's block for the *same* callback if the source happens to run
//! first, or the previous callback's block otherwise -- at most one
//! block (a few ms) of latency, same tradeoff already accepted for
//! ModBus-based modulation.

use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration,Instant};

/// What an app's dry sound does in the Mixer while its audio also goes down cables to effects.
///
/// The cable (a bus source's published block) is the app's raw output, before the Mixer. The gate is applied after it,
/// by the app's runtime wrapper, to the part of the app's output that goes to the Mixer: so closing the dry send never
/// scales what an effect hears, and the Mixer fader stays where the player left it.
pub struct SourceGate {
    dry: AtomicU32,
    feeds: AtomicU32,
    /// MONITOR (docs/AUDIO_PATHS.md): the player keeps this source audible in the Mixer while a processor reads it.
    keep_direct: std::sync::atomic::AtomicBool,
    /// HEAR (for a processor's own output): 0 processed, 1 dry source, 2 both. See `Hear`.
    hear: std::sync::atomic::AtomicU8,
    /// Reads of this source by processors since the source's wrapper last looked (audio thread, `note_read`).
    reads: AtomicU32,
    /// The same, by processors whose HEAR is Dry or Both (they ask for the source to stay audible).
    wants_direct: AtomicU32,
    /// Reads this app, as a processor, made of other sources since its wrapper last looked.
    reading: AtomicU32,
    /// What the wrapper decided last block (for the Mixer's labels): bit 0 consumed, bit 1 reading, bit 2 direct audible, bit 3 own output silenced.
    status: AtomicU32,
}

/// What a processor lets you hear (per processor; docs/AUDIO_PATHS.md). Dry and Both keep its source audible in the Mixer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hear {
    /// Only the processor's output; its source's direct sound is out of the Mixer (the default).
    Processed,
    /// Only the original signal: the processor keeps running but its output is out of the Mixer.
    Dry,
    /// The processor and its source's direct sound together.
    Both,
}

impl Hear {
    pub fn from_u8(v: u8) -> Hear { match v { 1 => Hear::Dry, 2 => Hear::Both, _ => Hear::Processed } }
    pub fn next(self) -> Hear { match self { Hear::Processed => Hear::Dry, Hear::Dry => Hear::Both, Hear::Both => Hear::Processed } }
    pub fn label(self) -> &'static str { match self { Hear::Processed => "PROCESSED", Hear::Dry => "DRY", Hear::Both => "BOTH" } }
}

/// How long (seconds) a source stays "consumed" after a processor last read it. A processor reads every block, so
/// this only bridges blocks the processor skipped; it is also how long the direct sound takes to come back after
/// the processor lets go of its source.
pub const CONSUMED_HOLD_S: f32 = 0.25;

thread_local! {
    /// Set by a processor's runtime wrapper (`app_runtime::DeferredProcessor`) for the length of its `process()`:
    /// the gate of the processor that is reading the bus right now. Audio thread only; const-initialised, so it
    /// never allocates.
    static READER: std::cell::Cell<*const SourceGate> = const { std::cell::Cell::new(std::ptr::null()) };
}

/// While alive, bus reads on this thread are made by the processor owning `gate`.
pub struct ReaderScope { prev: *const SourceGate }
impl ReaderScope {
    pub fn enter(gate: &SourceGate) -> Self {
        let prev = READER.with(|r| r.replace(gate as *const SourceGate));
        ReaderScope { prev }
    }
}
impl Drop for ReaderScope {
    fn drop(&mut self) { READER.with(|r| r.set(self.prev)); }
}

/// The audio-thread bookkeeping of one source's wrapper: how long the source has been read, and the factors that
/// follow from it. Plain integers; no allocation.
#[derive(Default)]
pub struct MonitorTrack { consumed: i64, direct: i64, reading: i64 }

impl MonitorTrack {
    /// Looks at the gate once per block. Returns `(source factor, own factor)`: what the source's direct sound is
    /// multiplied by in the Mixer, and what this app's own output is multiplied by (Dry hides a processor's output).
    pub fn update(&mut self, g: &SourceGate, frames: usize, rate: f32) -> (f32, f32) {
        let hold = (CONSUMED_HOLD_S * rate.max(1.0)) as i64;
        let f = frames as i64;
        self.consumed = if g.reads.swap(0, Ordering::AcqRel) > 0 { hold } else { (self.consumed - f).max(0) };
        self.direct = if g.wants_direct.swap(0, Ordering::AcqRel) > 0 { hold } else { (self.direct - f).max(0) };
        self.reading = if g.reading.swap(0, Ordering::AcqRel) > 0 { hold } else { (self.reading - f).max(0) };
        let consumed = self.consumed > 0;
        let reading = self.reading > 0;
        // Cables are governed by the Patch's own dry send (`dry`); only rows that pick a source are governed here.
        let direct_open = g.feeds() > 0 || !consumed || g.keep_direct() || self.direct > 0;
        let silenced = reading && g.hear() == Hear::Dry;
        g.status.store(consumed as u32 | (reading as u32) << 1 | (direct_open as u32) << 2 | (silenced as u32) << 3, Ordering::Relaxed);
        (if direct_open { 1.0 } else { 0.0 }, if silenced { 0.0 } else { 1.0 })
    }
}

impl SourceGate {
    pub fn new() -> Self {
        Self { dry: AtomicU32::new(1.0f32.to_bits()), feeds: AtomicU32::new(0), keep_direct: Default::default(), hear: Default::default(), reads: AtomicU32::new(0), wants_direct: AtomicU32::new(0), reading: AtomicU32::new(0), status: AtomicU32::new(4) }
    }
    /// A processor (`reader`) read this source on the audio thread.
    fn note_read(&self, reader: &SourceGate) {
        self.reads.fetch_add(1, Ordering::Relaxed);
        if reader.hear() != Hear::Processed { self.wants_direct.fetch_add(1, Ordering::Relaxed); }
        reader.reading.fetch_add(1, Ordering::Relaxed);
    }
    /// DIRECT: this source stays audible in the Mixer even while a processor reads it (default off: it is heard only through the processor).
    pub fn keep_direct(&self) -> bool { self.keep_direct.load(Ordering::Relaxed) }
    pub fn set_keep_direct(&self, on: bool) { self.keep_direct.store(on, Ordering::Relaxed); }
    /// HEAR of this app as a processor.
    pub fn hear(&self) -> Hear { Hear::from_u8(self.hear.load(Ordering::Relaxed)) }
    pub fn set_hear(&self, h: Hear) { self.hear.store(h as u8, Ordering::Relaxed); }
    /// A processor read this source recently (the wrapper's last look).
    pub fn consumed(&self) -> bool { self.status.load(Ordering::Relaxed) & 1 != 0 }
    /// This app, as a processor, is reading a source.
    pub fn reading_source(&self) -> bool { self.status.load(Ordering::Relaxed) & 2 != 0 }
    /// Whether the source's direct sound is in the Mixer (cables: the Patch's dry send; rows: the monitor).
    pub fn direct_audible(&self) -> bool { self.status.load(Ordering::Relaxed) & 4 != 0 && self.dry() >= 0.5 }
    /// This app's own output is out of the Mixer because HEAR is Dry.
    pub fn output_silenced(&self) -> bool { self.status.load(Ordering::Relaxed) & 8 != 0 }
    /// 0 = the dry sound is out of the Mixer, 1 = in.
    pub fn dry(&self) -> f32 {
        f32::from_bits(self.dry.load(Ordering::Relaxed))
    }
    pub fn set_dry(&self, v: f32) {
        self.dry.store(if v.is_finite() { v.clamp(0.0, 1.0) } else { 1.0 }.to_bits(), Ordering::Relaxed);
    }
    /// How many cables take this app's audio to an effect.
    pub fn feeds(&self) -> u32 {
        self.feeds.load(Ordering::Relaxed)
    }
    pub fn set_feeds(&self, n: u32) {
        self.feeds.store(n, Ordering::Relaxed);
    }
}

impl Default for SourceGate {
    fn default() -> Self {
        Self::new()
    }
}

struct AudioSource {
    gate: Arc<SourceGate>,
    name: String,
    owner: Option<String>,
    claimed: bool,
    last_read: Option<Instant>,
    buffer: Arc<Mutex<Vec<f32>>>,
    /// Handed back (`release_owner`): no name, left out of lists, reused by the next source made.
    dead: bool,
}

/// Frames a source's buffer holds without growing: the audio thread writes into it every block and must not allocate.
pub const BUS_FRAMES: usize = 4096;

/// A bus buffer whose mutex has been locked once. On this platform a std `Mutex` boxes its pthread mutex the
/// first time it is locked, which is an allocation: that must happen here, not in the first audio block.
fn primed(v: Vec<f32>) -> Arc<Mutex<Vec<f32>>> {
    let m = Arc::new(Mutex::new(v));
    drop(m.lock());
    m
}

pub struct AudioBus {
    sources: Mutex<Vec<AudioSource>>,
    /// One live-scope tap per app name (see `ScopeTap`); looked up on the UI thread only.
    scopes: Mutex<Vec<(String, Arc<ScopeTap>)>>,
    /// The stop-sound control every app's runtime wrapper shares (STOP, PANIC, stop on leave, pins).
    sound: Arc<SoundCtl>,
}

/// How long the STOP / PANIC message stays in the top line.
const TOAST_MS: u64 = 2200;

/// The shared "stop the sound" state of the shell (docs/STOP_SOUND_AUDIT.md). Every app's runtime wrapper
/// (`app_runtime::LazyApp`) reads it, so a new app gets STOP, PANIC and stop-on-leave without any code of its own.
/// Plain atomics and short UI-thread mutexes only: the audio thread never touches it (it sees a per-app mute flag).
pub struct SoundCtl {
    stop_on_leave: std::sync::atomic::AtomicBool,
    /// Bumped by `panic()`; each app silences itself when it sees a new value.
    epoch: AtomicU32,
    /// A system app (Mixer, Settings) is on screen: leaving an app for it does not stop the app.
    system_foreground: std::sync::atomic::AtomicBool,
    /// App ids that keep playing when left ("keep playing in background" pin).
    pins: Mutex<Vec<String>>,
    toast: Mutex<Option<(String, Instant)>>,
    path: Mutex<Option<std::path::PathBuf>>,
    /// The player's MONITOR / HEAR choices by source name (saved with the other sound settings): `(direct, hear)`.
    monitor: Mutex<std::collections::BTreeMap<String, (bool, u8)>>,
}

impl SoundCtl {
    pub fn new() -> Self {
        Self { stop_on_leave: std::sync::atomic::AtomicBool::new(true), epoch: AtomicU32::new(0), system_foreground: std::sync::atomic::AtomicBool::new(false), pins: Mutex::new(Vec::new()), toast: Mutex::new(None), path: Mutex::new(None), monitor: Mutex::new(Default::default()) }
    }
    /// Keeps the two user settings (stop on leave, pins) in `path` (JSON); reads them now if the file is there.
    pub fn persist_to(&self, path: std::path::PathBuf) {
        if let Some(v) = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()) {
            if let Some(b) = v.get("stop_on_leave").and_then(|b| b.as_bool()) { self.stop_on_leave.store(b, Ordering::Relaxed); }
            if let Some(m) = v.get("monitor").and_then(|m| m.as_object()) {
                *self.monitor.lock().unwrap() = m.iter().map(|(k, e)| (k.clone(), (e.get("direct").and_then(|b| b.as_bool()).unwrap_or(false), match e.get("hear").and_then(|h| h.as_str()) { Some("dry") => 1, Some("both") => 2, _ => 0 }))).collect();
            }
            if let Some(a) = v.get("pins").and_then(|a| a.as_array()) { *self.pins.lock().unwrap() = a.iter().filter_map(|s| s.as_str().map(String::from)).collect(); }
        }
        *self.path.lock().unwrap() = Some(path);
    }
    fn save(&self) {
        let Some(path) = self.path.lock().unwrap().clone() else { return };
        let monitor: serde_json::Map<String, serde_json::Value> = self.monitor.lock().unwrap().iter().filter(|(_, (d, h))| *d || *h != 0).map(|(k, (d, h))| (k.clone(), serde_json::json!({ "direct": d, "hear": match h { 1 => "dry", 2 => "both", _ => "processed" } }))).collect();
        let v = serde_json::json!({ "stop_on_leave": self.stop_on_leave(), "pins": self.pins(), "monitor": monitor });
        if let Some(dir) = path.parent() { let _ = std::fs::create_dir_all(dir); }
        let _ = std::fs::write(path, serde_json::to_string_pretty(&v).unwrap_or_default());
    }
    /// Remembers a MONITOR (direct) and/or HEAR choice for source `name` and saves.
    pub fn remember_monitor(&self, name: &str, direct: Option<bool>, hear: Option<Hear>) {
        { let mut m = self.monitor.lock().unwrap(); let e = m.entry(name.to_string()).or_insert((false, 0)); if let Some(d) = direct { e.0 = d; } if let Some(h) = hear { e.1 = h as u8; } }
        self.save();
    }
    /// Gives a new source's gate the choices saved under its name.
    pub fn apply_monitor(&self, name: &str, gate: &SourceGate) {
        if let Some((d, h)) = self.monitor.lock().unwrap().get(name) { gate.set_keep_direct(*d); gate.set_hear(Hear::from_u8(*h)); }
    }
    /// Whether an app that is not patched, not pinned and not routed stops (with a short fade) when you leave it. Default on.
    pub fn stop_on_leave(&self) -> bool { self.stop_on_leave.load(Ordering::Relaxed) }
    pub fn set_stop_on_leave(&self, on: bool) { self.stop_on_leave.store(on, Ordering::Relaxed); self.save(); }
    pub fn pinned(&self, id: &str) -> bool { self.pins.lock().unwrap().iter().any(|p| p == id) }
    pub fn pins(&self) -> Vec<String> { self.pins.lock().unwrap().clone() }
    pub fn set_pinned(&self, id: &str, on: bool) {
        { let mut p = self.pins.lock().unwrap(); p.retain(|x| x != id); if on { p.push(id.to_string()); } }
        self.save();
    }
    /// PANIC: every app stops, wherever it is and however it is patched. Apps take it up on their next background tick.
    pub fn panic(&self) { self.epoch.fetch_add(1, Ordering::AcqRel); self.flash("PANIC: ALL SOUND STOPPED"); }
    pub fn epoch(&self) -> u32 { self.epoch.load(Ordering::Acquire) }
    pub fn system_foreground(&self) -> bool { self.system_foreground.load(Ordering::Acquire) }
    pub fn set_system_foreground(&self, on: bool) { self.system_foreground.store(on, Ordering::Release); }
    /// A short message for the shell's top line (the STOP / PANIC indicator).
    pub fn flash(&self, msg: impl Into<String>) { *self.toast.lock().unwrap() = Some((msg.into(), Instant::now())); }
    pub fn toast(&self) -> Option<String> {
        let t = self.toast.lock().unwrap();
        t.as_ref().filter(|(_, at)| at.elapsed() < Duration::from_millis(TOAST_MS)).map(|(m, _)| m.clone())
    }
}

impl Default for SoundCtl { fn default() -> Self { Self::new() } }

impl AudioBus {
    pub fn new() -> Self {
        Self { sources: Mutex::new(Vec::new()), scopes: Mutex::new(Vec::new()), sound: Arc::new(SoundCtl::new()) }
    }
    /// The shared stop-sound control (see `SoundCtl`).
    pub fn sound(&self) -> Arc<SoundCtl> { Arc::clone(&self.sound) }

    /// The live-scope tap of app `name` (made on first use, shared with the app's audio processor).
    /// UI/construction thread only: it takes a lock the audio thread never does.
    pub fn scope(&self, name: &str) -> Arc<ScopeTap> {
        let mut scopes = self.scopes.lock().unwrap();
        if let Some((_, t)) = scopes.iter().find(|(n, _)| n == name) {
            return Arc::clone(t);
        }
        let t = Arc::new(ScopeTap::new());
        scopes.push((name.to_string(), Arc::clone(&t)));
        t
    }

    /// Registers a new tappable output and returns the buffer the
    /// owning app should overwrite (not append to) with its rendered
    /// mono block every `process()` call. Call once per source during
    /// app construction, not per-block.
    pub fn register(&self, name: impl Into<String>) -> Arc<Mutex<Vec<f32>>> {
        let name:String=name.into();let name=crate::util::instance::rename_reg(&name);let mut sources=self.sources.lock().unwrap();
        if let Some(source)=sources.iter_mut().find(|s|s.name==name) {source.claimed=true;return source.buffer.clone();}
        let buffer=primed(Vec::with_capacity(BUS_FRAMES));
        let gate=Arc::new(SourceGate::new());self.sound.apply_monitor(&name,&gate);
        let s=AudioSource{gate,name,owner:crate::util::instance::owner(),claimed:true,last_read:None,buffer:buffer.clone(),dead:false};
        sources.push(s);
        buffer
    }

    /// Reserve only metadata and an empty buffer. No app or DSP is constructed.
    pub fn declare(&self, owner:&str, name:&str) {
        let name=crate::util::instance::rename_reg(name);let owner=crate::util::instance::owner_or(owner);
        let mut sources=self.sources.lock().unwrap();
        if let Some(s)=sources.iter_mut().find(|s|s.name==name) {s.owner=Some(owner);return;}
        let gate=Arc::new(SourceGate::new());self.sound.apply_monitor(&name,&gate);
        let s=AudioSource{gate,name,owner:Some(owner),claimed:false,last_read:None,buffer:primed(Vec::with_capacity(BUS_FRAMES)),dead:false};
        sources.push(s)
    }
    /// Hands back every source `owner` made (a copy of an app going away) and its scope taps (`name` is
    /// the copy's display name): the slots lose their name and stay as dead slots. A dead slot is NEVER reused or
    /// dropped, so an input that was set to it (apps keep a raw index) reads silence and shows "none" for good,
    /// and can never end up listening to some other app's source that took the slot over. Returns how many.
    pub fn release_owner(&self,owner:&str,name:&str)->usize{
        let mut n=0;
        {let mut sources=self.sources.lock().unwrap();
        for s in sources.iter_mut(){if s.owner.as_deref()==Some(owner)&&!s.dead{*s=AudioSource{gate:Arc::new(SourceGate::new()),name:String::new(),owner:None,claimed:false,last_read:None,buffer:Arc::new(Mutex::new(Vec::new())),dead:true};n+=1;}}
        }
        self.scopes.lock().unwrap().retain(|(k,_)|k!=name);
        n
    }
    /// Sources that exist (a freed slot is not counted) and scope taps held, for leak tests.
    pub fn live_counts(&self)->(usize,usize){(self.sources.lock().unwrap().iter().filter(|s|!s.dead).count(),self.scopes.lock().unwrap().len())}
    pub fn index_of(&self,name:&str)->Option<usize>{let name=crate::util::instance::rename(name);self.sources.lock().unwrap().iter().position(|s|s.name==name)}
    pub fn owned_indices(&self,owner:&str)->Vec<usize>{self.sources.lock().unwrap().iter().enumerate().filter(|(_,s)|s.owner.as_deref()==Some(owner)).map(|(i,_)|i).collect()}
    pub fn is_claimed(&self,index:usize)->bool{self.sources.lock().unwrap().get(index).is_some_and(|s|s.claimed)}
    pub fn requested(&self,owner:&str)->bool {self.sources.lock().unwrap().iter().any(|s|s.owner.as_deref()==Some(owner)&&s.last_read.is_some_and(|t|t.elapsed()<Duration::from_millis(500)))}
    /// Read without waking a source: metering and cleanup must not start engines.
    pub fn peek(&self,idx:usize)->Option<Arc<Mutex<Vec<f32>>>>{self.sources.lock().unwrap().get(idx).map(|s|s.buffer.clone())}

    pub fn names(&self) -> Vec<String> {
        self.sources.lock().unwrap().iter().map(|s| s.name.clone()).collect()
    }

    /// The dry-send gate of source `idx` (UI/patch thread: it takes the source-table lock).
    pub fn gate(&self, idx: usize) -> Option<Arc<SourceGate>> {
        self.sources.lock().unwrap().get(idx).map(|s| Arc::clone(&s.gate))
    }

    /// DIRECT for source `idx` (Mixer toggle): kept in the saved monitor choices by name.
    pub fn set_keep_direct(&self, idx: usize, on: bool) {
        let g = { let s = self.sources.lock().unwrap(); s.get(idx).map(|s| (s.name.clone(), Arc::clone(&s.gate))) };
        if let Some((name, g)) = g { g.set_keep_direct(on); self.sound.remember_monitor(&name, Some(on), None); }
    }
    /// HEAR for the processor whose output is source `idx` (Mixer toggle): kept in the saved monitor choices by name.
    pub fn set_hear(&self, idx: usize, h: Hear) {
        let g = { let s = self.sources.lock().unwrap(); s.get(idx).map(|s| (s.name.clone(), Arc::clone(&s.gate))) };
        if let Some((name, g)) = g { g.set_hear(h); self.sound.remember_monitor(&name, None, Some(h)); }
    }

    /// Makes `gate` (the one an app's runtime wrapper applies) the gate of source `idx`, carrying over its state.
    pub fn attach_gate(&self, idx: usize, gate: &Arc<SourceGate>) {
        if let Some(s) = self.sources.lock().unwrap().get_mut(idx) {
            if !Arc::ptr_eq(&s.gate, gate) {
                gate.set_dry(s.gate.dry());
                gate.set_feeds(s.gate.feeds());
                gate.set_keep_direct(s.gate.keep_direct());
                gate.set_hear(s.gate.hear());
                s.gate = Arc::clone(gate);
            }
        }
    }

    pub fn len(&self) -> usize {
        self.sources.lock().unwrap().len()
    }

    pub fn get(&self, idx: usize) -> Option<Arc<Mutex<Vec<f32>>>> {
        self.sources.lock().unwrap().get_mut(idx).map(|s| {
            s.last_read=Some(Instant::now());
            // A processor reading on the audio thread marks the source as consumed (see `ReaderScope`).
            READER.with(|r| { let p = r.get(); if !p.is_null() && !std::ptr::eq(p, Arc::as_ptr(&s.gate)) { s.gate.note_read(unsafe { &*p }); } });
            Arc::clone(&s.buffer)
        })
    }

    /// This index's display name, or `"none"` for `NO_SOURCE`/an
    /// out-of-range index.
    pub fn source_name(&self, idx: usize) -> String {
        if idx == NO_SOURCE {
            "none".to_string()
        } else {
            match self.names().get(idx) {
                Some(n) if !n.is_empty() => n.clone(),
                // A freed source (its copy was deleted) has no name: it is "none", and it plays nothing.
                Some(_) => "none".to_string(),
                None => "none found".into(),
            }
        }
    }

    /// Whether `idx` is a source that exists (not freed, not out of range).
    pub fn is_live(&self, idx: usize) -> bool {
        self.sources.lock().unwrap().get(idx).is_some_and(|s| !s.dead)
    }

    /// `cycle_source` over this bus: steps through the sources that exist and "none", skipping freed slots.
    pub fn cycle(&self, cur: usize, step: i32) -> usize {
        let live: Vec<bool> = self.sources.lock().unwrap().iter().map(|s| !s.dead).collect();
        cycle_live(cur, step, &live)
    }

    /// `cycle`, but never lands on the source whose buffer is `own`: an app's own output is not something it can
    /// listen to (it would be a unity-gain loop through the bus).
    pub fn cycle_excluding(&self, cur: usize, step: i32, own: &Arc<Mutex<Vec<f32>>>) -> usize {
        let live: Vec<bool> = self.sources.lock().unwrap().iter().map(|s| !s.dead && !Arc::ptr_eq(&s.buffer, own)).collect();
        cycle_live(cur, step, &live)
    }
}

/// Sentinel meaning "nothing patched into this input" -- every app
/// that taps another app's audio should default its own Source to
/// this, not to index `0`. `0` is whichever app the registry happens
/// to construct first (alphabetically, "Beads"), so an app defaulting
/// to `0` silently starts processing that app's output the moment the
/// engine runs -- audible, unprompted, and in Beads' own case a
/// literal unity-gain self-feedback loop (Beads registers its own bus
/// first, so its own default Source pointed at itself).
/// The bus source an effect hears when nothing is patched into it (an effect that listens to nothing is silent, and a
/// silent effect on screen looks broken). Written by an effect's own runtime wrapper, only while that effect is on screen.
pub const TEST_TONE: &str = "Test Tone";
/// Its pitch and level: a clear A3, well under full scale.
pub const TEST_TONE_HZ: f32 = 220.0;
pub const TEST_TONE_LEVEL: f32 = 0.25;
pub const NO_SOURCE: usize = usize::MAX;
/// A stored source index as an `Option` (`NO_SOURCE` is `None`).
pub fn source_opt(v: usize) -> Option<usize> { (v != NO_SOURCE).then_some(v) }

/// `cycle_source` that skips the slots that are not `live` (a freed source is never offered, and a pick
/// that sits on one steps off it).
pub fn cycle_live(cur: usize, step: i32, live: &[bool]) -> usize {
    let step = if step == 0 { return cur } else { step };
    let mut cur = if cur != NO_SOURCE && cur >= live.len() { NO_SOURCE } else { cur };
    for _ in 0..=live.len() {
        cur = cycle_source(cur, step.signum(), live.len());
        if cur == NO_SOURCE || live[cur] {
            return cur;
        }
    }
    NO_SOURCE
}

/// Steps a Source selection (an index into a bus, or `NO_SOURCE`) by
/// `step`, cycling through every real index plus one extra "none"
/// position at the start of the wrap.
pub fn cycle_source(cur: usize, step: i32, len: usize) -> usize {
    if len == 0 { return NO_SOURCE; }
    let n = len as i32;
    // "None" occupies position 0, real index i occupies position i+1 --
    // a clean 0..=n range (n+1 positions) `rem_euclid` can cycle
    // through symmetrically in either direction.
    let cur_pos = if cur == NO_SOURCE { 0 } else { (cur as i32 + 1).min(n) };
    let next_pos = (cur_pos + step).rem_euclid(n + 1);
    if next_pos == 0 {
        NO_SOURCE
    } else {
        (next_pos - 1) as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Regression test: an earlier version of this function could
    /// only move *away* from "None" in one direction (turning the
    /// knob the other way from a fresh "None" state did nothing) --
    /// both directions must always move the selection.
    #[test]
    fn cycles_symmetrically_in_both_directions_from_none() {
        let len = 5;
        assert_eq!(cycle_source(NO_SOURCE, 1, len), 0, "forward from None must reach the first real source");
        assert_eq!(cycle_source(NO_SOURCE, -1, len), 4, "backward from None must wrap to the last real source");
    }

    #[test]
    fn cycles_symmetrically_at_the_real_index_boundaries() {
        let len = 5;
        assert_eq!(cycle_source(0, -1, len), NO_SOURCE, "backward from the first source must reach None");
        assert_eq!(cycle_source(4, 1, len), NO_SOURCE, "forward from the last source must reach None");
    }

    #[test]
    fn a_full_round_trip_returns_to_the_start() {
        let len = 5;
        let mut cur = NO_SOURCE;
        for _ in 0..(len + 1) {
            cur = cycle_source(cur, 1, len);
        }
        assert_eq!(cur, NO_SOURCE, "cycling forward len+1 times must return to the starting state");
    }
}

#[cfg(test)]
mod optional_source_tests {
    use super::*;
    #[test]
    fn no_installed_sources_stays_unpatched() {
        for old in [NO_SOURCE, 0, 99] { for step in [-1, 1] {
            assert_eq!(cycle_source(old, step, 0), NO_SOURCE);
        }}
    }
}

#[cfg(test)] mod catalog_tests {
 use super::*;
 #[test] fn declared_port_is_stable_and_browsing_never_requests_dsp(){let bus=AudioBus::new();bus.declare("bloom","Anemone");let before=bus.peek(0).unwrap();assert_eq!(bus.names(),vec!["Anemone"]);assert!(!bus.requested("bloom"));assert!(!bus.is_claimed(0));let published=bus.register("Anemone");assert!(Arc::ptr_eq(&before,&published));assert_eq!(bus.len(),1);assert!(!bus.requested("bloom"));bus.get(0);assert!(bus.requested("bloom"));bus.sources.lock().unwrap()[0].last_read=Some(Instant::now()-Duration::from_secs(1));assert!(!bus.requested("bloom"));}
}

// ---------------------------------------------------------------------------
// Live scope taps: what an app's audio output looks like right now, for the Patch map's zoomed box.
//
// The audio thread (`ScopeWriter::push`) folds the block it just rendered into fixed bins of
// SCOPE_BIN frames (their lowest and highest sample) and writes each finished bin into a
// preallocated ring of atomics: no lock, no allocation, no free. It only does so while the UI is
// watching (`arm`): an unwatched tap costs one relaxed load per block. The UI (`ScopeReader::drain`)
// takes whatever bins arrived since its last look. Nothing here can block either side.
// ---------------------------------------------------------------------------

/// Frames folded into one bin (5.3 ms at 48 kHz).
pub const SCOPE_BIN: usize = 256;
/// Bins kept: 256 x 5.3 ms is about 1.4 s, far more than a UI frame needs.
pub const SCOPE_RING: usize = 256;
/// Blocks the audio thread keeps capturing after the last `arm` (the UI re-arms every frame).
pub const SCOPE_ARM_BLOCKS: u32 = 400;

pub struct ScopeTap {
    lo: Box<[AtomicU32]>,
    hi: Box<[AtomicU32]>,
    /// Bins finished so far (wraps); bin `n` lives in slot `n % SCOPE_RING`.
    head: AtomicU32,
    /// Blocks left to capture; 0 = nobody is watching.
    armed: AtomicU32,
}

impl Default for ScopeTap {
    fn default() -> Self {
        Self::new()
    }
}

impl ScopeTap {
    pub fn new() -> Self {
        let ring = || (0..SCOPE_RING).map(|_| AtomicU32::new(0)).collect::<Vec<_>>().into_boxed_slice();
        Self { lo: ring(), hi: ring(), head: AtomicU32::new(0), armed: AtomicU32::new(0) }
    }
    /// The UI is looking: keep capturing for a while.
    pub fn arm(&self) {
        self.armed.store(SCOPE_ARM_BLOCKS, Ordering::Relaxed);
    }
    pub fn is_armed(&self) -> bool {
        self.armed.load(Ordering::Relaxed) > 0
    }
    /// How many bins have been finished (wrapping).
    pub fn head(&self) -> u32 {
        self.head.load(Ordering::Acquire)
    }
    /// Bin `n` as (lowest, highest) sample; only meaningful for the last SCOPE_RING - 2 bins.
    pub fn bin(&self, n: u32) -> (f32, f32) {
        let i = n as usize % SCOPE_RING;
        (f32::from_bits(self.lo[i].load(Ordering::Relaxed)), f32::from_bits(self.hi[i].load(Ordering::Relaxed)))
    }
    #[cfg(test)]
    pub(crate) fn set_head_for_test(&self, h: u32) {
        self.head.store(h, Ordering::Release);
    }
}

/// The audio thread's end of a tap: the bin being filled. Plain fields, no heap.
pub struct ScopeWriter {
    n: usize,
    lo: f32,
    hi: f32,
}

impl Default for ScopeWriter {
    fn default() -> Self {
        Self::new()
    }
}

impl ScopeWriter {
    pub fn new() -> Self {
        Self { n: 0, lo: f32::MAX, hi: f32::MIN }
    }
    /// Folds one rendered block (interleaved by `channels`) into the tap, if anyone is watching.
    /// Atomics only: no lock, no allocation. Non-finite samples are skipped.
    pub fn push(&mut self, tap: &ScopeTap, out: &[f32], channels: usize) {
        let armed = tap.armed.load(Ordering::Relaxed);
        if armed == 0 {
            self.n = 0;
            self.lo = f32::MAX;
            self.hi = f32::MIN;
            return;
        }
        tap.armed.store(armed - 1, Ordering::Relaxed);
        for frame in out.chunks(channels.max(1)) {
            for &s in frame {
                if s.is_finite() {
                    self.lo = self.lo.min(s);
                    self.hi = self.hi.max(s);
                }
            }
            self.n += 1;
            if self.n >= SCOPE_BIN {
                let (lo, hi) = if self.lo <= self.hi { (self.lo, self.hi) } else { (0.0, 0.0) };
                let head = tap.head.load(Ordering::Relaxed);
                let i = head as usize % SCOPE_RING;
                tap.lo[i].store(lo.to_bits(), Ordering::Relaxed);
                tap.hi[i].store(hi.to_bits(), Ordering::Relaxed);
                tap.head.store(head.wrapping_add(1), Ordering::Release);
                self.n = 0;
                self.lo = f32::MAX;
                self.hi = f32::MIN;
            }
        }
    }
}

/// The UI's end of a tap: which bins it has already seen.
pub struct ScopeReader {
    seen: u32,
}

impl ScopeReader {
    /// Starts at "now": bins from before the view opened are not shown.
    pub fn new(tap: &ScopeTap) -> Self {
        Self { seen: tap.head() }
    }
    /// The lowest and highest sample of every bin finished since the last call, or `None` when
    /// nothing new arrived (the app is asleep, or silent apps are not rendered at all). If the UI
    /// fell more than the ring behind, the oldest bins are dropped.
    pub fn drain(&mut self, tap: &ScopeTap) -> Option<(f32, f32)> {
        let head = tap.head();
        let mut n = head.wrapping_sub(self.seen) as usize;
        if n == 0 {
            return None;
        }
        if n > SCOPE_RING - 2 {
            n = SCOPE_RING - 2;
            self.seen = head.wrapping_sub(n as u32);
        }
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for k in 0..n as u32 {
            let (l, h) = tap.bin(self.seen.wrapping_add(k));
            lo = lo.min(l);
            hi = hi.max(h);
        }
        self.seen = head;
        Some((lo, hi))
    }
}

#[cfg(test)]
mod scope_tests {
    use super::*;

    fn sine(amp: f32, hz: f32, frames: usize, start: usize) -> Vec<f32> {
        (0..frames).flat_map(|i| { let v = amp * (2.0 * std::f32::consts::PI * hz * (start + i) as f32 / 48_000.0).sin(); [v, v] }).collect()
    }

    #[test]
    fn a_sine_is_captured_at_its_real_amplitude() {
        let tap = ScopeTap::new();
        let (mut w, mut r) = (ScopeWriter::new(), ScopeReader::new(&tap));
        tap.arm();
        for b in 0..8 { w.push(&tap, &sine(0.5, 440.0, 512, b * 512), 2); }
        let (lo, hi) = r.drain(&tap).expect("bins arrived");
        assert!((hi - 0.5).abs() < 0.01 && (lo + 0.5).abs() < 0.01, "0.5 sine: {lo}..{hi}");
        assert!(r.drain(&tap).is_none(), "nothing new until more audio arrives");
    }

    #[test]
    fn a_square_wave_and_silence_and_dc_are_exact() {
        let tap = ScopeTap::new();
        let (mut w, mut r) = (ScopeWriter::new(), ScopeReader::new(&tap));
        tap.arm();
        let sq: Vec<f32> = (0..1024).map(|i| if (i / 50) % 2 == 0 { 0.3 } else { -0.3 }).collect();
        w.push(&tap, &sq, 1);
        assert_eq!(r.drain(&tap), Some((-0.3, 0.3)), "square +-0.3");
        w.push(&tap, &[0.0; 1024], 2);
        assert_eq!(r.drain(&tap), Some((0.0, 0.0)), "silence is captured as silence");
        w.push(&tap, &[0.25; 1024], 2);
        assert_eq!(r.drain(&tap), Some((0.25, 0.25)), "DC offset is visible (min and max, not just |peak|)");
    }

    #[test]
    fn nothing_is_captured_until_the_ui_watches_and_stops_after_it_leaves() {
        let tap = ScopeTap::new();
        let (mut w, mut r) = (ScopeWriter::new(), ScopeReader::new(&tap));
        w.push(&tap, &[0.9; 2048], 2);
        assert!(r.drain(&tap).is_none() && tap.head() == 0, "an unwatched tap records nothing");
        tap.arm();
        w.push(&tap, &[0.9; 2048], 2);
        assert!(r.drain(&tap).is_some());
        for _ in 0..SCOPE_ARM_BLOCKS + 5 { w.push(&tap, &[0.9; 512], 2); }
        let _ = r.drain(&tap);
        w.push(&tap, &[0.9; 2048], 2);
        assert!(r.drain(&tap).is_none(), "the tap goes quiet again when nobody re-arms it");
    }

    #[test]
    fn the_ring_wraps_and_a_slow_reader_still_sees_the_newest_bins() {
        let tap = ScopeTap::new();
        let (mut w, mut r) = (ScopeWriter::new(), ScopeReader::new(&tap));
        tap.arm();
        // 3 rings of bins at 0.1 and then ten at 0.9, with the reader asleep: it sees the newest.
        for _ in 0..3 * SCOPE_RING { w.push(&tap, &vec![0.1; SCOPE_BIN], 1); tap.arm(); }
        for _ in 0..10 { w.push(&tap, &vec![0.9; SCOPE_BIN], 1); }
        let (lo, hi) = r.drain(&tap).unwrap();
        assert_eq!(hi, 0.9, "the newest bins survive the wrap");
        assert_eq!(lo, 0.1, "and the reader is capped to the ring, not to everything ever written");
        assert!(r.drain(&tap).is_none());
    }

    #[test]
    fn the_bin_counter_wraps_past_u32_max() {
        let tap = ScopeTap::new();
        tap.set_head_for_test(u32::MAX - 2);
        let (mut w, mut r) = (ScopeWriter::new(), ScopeReader::new(&tap));
        tap.arm();
        w.push(&tap, &vec![0.4; SCOPE_BIN * 6], 1);
        assert_eq!(tap.head(), 3, "wrapped");
        assert_eq!(r.drain(&tap), Some((0.4, 0.4)), "all six bins read across the wrap");
    }

    #[test]
    fn non_finite_samples_are_skipped_not_drawn() {
        let tap = ScopeTap::new();
        let (mut w, mut r) = (ScopeWriter::new(), ScopeReader::new(&tap));
        tap.arm();
        let mut b = vec![0.2; SCOPE_BIN];
        b[10] = f32::NAN; b[11] = f32::INFINITY;
        w.push(&tap, &b, 1);
        assert_eq!(r.drain(&tap), Some((0.2, 0.2)));
    }

    #[test]
    fn the_scope_lookup_is_shared_by_name() {
        let bus = AudioBus::new();
        assert!(Arc::ptr_eq(&bus.scope("Plaits"), &bus.scope("Plaits")));
        assert!(!Arc::ptr_eq(&bus.scope("Plaits"), &bus.scope("Clouds")));
    }

    #[test]
    fn writing_a_tap_never_allocates_or_frees() {
        use crate::apps::studio::tests::alloc_guard;
        let tap = ScopeTap::new();
        let mut w = ScopeWriter::new();
        let block = sine(0.7, 220.0, 512, 0);
        tap.arm();
        let ((), n) = alloc_guard::count(|| { for _ in 0..200 { tap.arm(); w.push(&tap, &block, 2); } });
        assert_eq!(n, 0, "ScopeWriter::push made {n} allocator calls");
        assert!(tap.head() > 100, "and it really captured");
        let (mut idle, quiet) = (ScopeWriter::new(), ScopeTap::new());
        let ((), n) = alloc_guard::count(|| { for _ in 0..200 { idle.push(&quiet, &block, 2); } });
        assert_eq!(n, 0, "an unwatched tap allocates nothing either");
    }

    #[test]
    fn cycle_excluding_never_lands_on_the_excluded_source() {
        let bus = AudioBus::new();
        let a = bus.register("A");
        let b = bus.register("B");
        let _c = bus.register("C");
        for step in [1, -1] {
            let mut cur = NO_SOURCE;
            let mut seen = Vec::new();
            for _ in 0..6 {
                cur = bus.cycle_excluding(cur, step, &b);
                seen.push(cur);
            }
            assert!(!seen.contains(&1), "landed on B: {seen:?}");
            assert!(seen.contains(&0) && seen.contains(&2) && seen.contains(&NO_SOURCE), "{seen:?}");
        }
        let _ = a;
        // A pick that sits on the excluded one steps off it.
        assert_ne!(bus.cycle_excluding(1, 1, &b), 1);
    }
}
