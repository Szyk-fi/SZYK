//! The cross-app modulation registry. Any app can expose a parameter
//! as a modulation target by calling `register` during its own
//! construction and keeping the returned handle as an "external
//! modulation input" -- an atomic it adds into its own computation
//! every block, on top of whatever its own knobs/internal modulators
//! already contribute (see plaits.rs's Harmonics/Timbre/Morph/Decay and
//! sequencer.rs's per-track Volume for the pattern).
//!
//! A source app (Pam's) enumerates `names()` to show the user what's
//! available, then writes into the handle for whichever target a
//! channel is routed to. Because every app's processor now runs
//! continuously in the mix bus (see audio.rs) rather than only the one
//! on screen, this is live modulation, not just a value that sits there
//! until the target app happens to be active.

//!
//! Receivers are declared up front. Each app's manifest lists the
//! modulation inputs it registers (`mod_inputs`), and the registry
//! declares them all at startup, before any app is constructed. So every
//! installed app's inputs show in every source's picker from the start,
//! in stable positions, even though apps are only built when first used;
//! and writing into a declared input wakes its app (see `requested`, used
//! by app_runtime.rs) the same way reading an audio output does.
//!
//! Pickers browse two levels -- app, then that app's input -- through
//! `apps()` / `inputs_of()` and the `Patch` helper below.

use crate::util::AtomicF32;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

struct ModTarget {
    name: String,
    value: Arc<AtomicF32>,
    /// Installed app id that declared it ("" if only registered).
    owner: String,
    /// The owning app has been constructed and registered it.
    claimed: bool,
    /// Milliseconds since `epoch()` of the last write through `get` /
    /// `contribution`, or 0 if never.
    last_use: Arc<AtomicU64>,
    /// Handed back (see `release_owner`): the slot keeps its index so every other index stays valid,
    /// has no name, is left out of the pickers and is reused by the next input that is declared.
    dead: bool,
}

fn epoch() -> Instant {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    *EPOCH.get_or_init(Instant::now)
}

fn now_ms() -> u64 {
    epoch().elapsed().as_millis() as u64 + 1
}

/// How long after the last write a declared input keeps its app awake.
const WAKE_MS: u64 = 1000;

/// A receiver name split for display: "Plaits: Harmonics" ->
/// ("Plaits", "Harmonics"). Names without ": " are their own app.
pub fn split_name(name: &str) -> (&str, &str) {
    match name.split_once(": ") {
        Some((app, param)) => (app, param),
        None => (name, name),
    }
}

/// How many modulation outputs (sources) the bus can hold.
pub const MAX_SOURCES: usize = 1024;

/// How many modulation cables may stack on one input. Each cable has its own
/// pre-allocated slot on the input (`AtomicF32::contribution`, 16 in all) and
/// the input is read as the sum of its own value and all of them.
pub const MAX_STACK: usize = 8;

/// One cable's hold on an input: writing sets only this cable's share, the
/// input reads the sum of every cable, and dropping it lets go. Writing is
/// lock-free and also keeps the input's app awake (it stamps `last_use`).
pub struct ModCable {
    contribution: crate::util::AtomicContribution,
    last_use: Arc<AtomicU64>,
}

impl ModCable {
    pub fn set(&self, value: f32) {
        self.last_use.store(now_ms(), Ordering::Relaxed);
        self.contribution.set(value);
    }
}

/// The cable an app's own output holds on the input it is patched to (Pam's Workout, Turing Machine, Natural
/// Gate, Bloom...). It writes only ITS share of the dial, so it adds to the dial's own value and to every other
/// cable on it (a patch cable, another app's output) instead of overwriting them, and it zeroes its share when the
/// app is patched elsewhere or unpatched. `target` is 1 + the input's index, 0 = unpatched (the apps' own convention).
#[derive(Default)]
pub struct CableOut {
    target: usize,
    cable: Option<ModCable>,
}

impl CableOut {
    /// Writes `value` to the input `target - 1` (nothing when 0). The slot is taken when the target changes (a
    /// short lock on the input list, no allocation: the same cost as the `ModBus::get` it replaces).
    pub fn write(&mut self, modbus: &ModBus, target: usize, value: f32) {
        if target != self.target {
            self.cable = None;
            self.target = target;
            if target > 0 {
                self.cable = modbus.cable(target - 1);
            }
        }
        if let Some(c) = &self.cable {
            c.set(value);
        }
    }
    /// Lets go of the input now (this output is silent): its share goes back to 0.
    pub fn release(&mut self) {
        self.cable = None;
        self.target = 0;
    }
}

/// A modulation output an app publishes ("Marbles: X1"): the other side of
/// an input. Its value is 0..1; a dial's mod sheet picks one to move it.
struct ModSource {
    name: String,
    /// Installed app id that declared it.
    owner: String,
    /// Handed back (see `release_owner`), reusable.
    dead: bool,
}

pub struct ModBus {
    targets: Mutex<Vec<ModTarget>>,
    sources: Mutex<Vec<ModSource>>,
    /// The sources' latest values and last-read times, indexed like `sources`,
    /// so the audio thread reads and writes them without a lock.
    source_values: Vec<std::sync::atomic::AtomicU32>,
    source_used: Vec<AtomicU64>,
    /// The highest positive value each source was set to since the screen last looked, so a trigger
    /// shorter than a UI frame still shows (`take_source_peak`). One relaxed `fetch_max` per set.
    source_peak: Vec<std::sync::atomic::AtomicU32>,
    /// Who moves what, for the screens: (source, target) pairs set by the UI.
    uses: Mutex<Vec<(usize, usize)>>,
}

impl ModBus {
    pub fn new() -> Self {
        Self {
            targets: Mutex::new(Vec::new()),
            sources: Mutex::new(Vec::new()),
            source_values: (0..MAX_SOURCES).map(|_| std::sync::atomic::AtomicU32::new(0)).collect(),
            source_used: (0..MAX_SOURCES).map(|_| AtomicU64::new(0)).collect(),
            source_peak: (0..MAX_SOURCES).map(|_| std::sync::atomic::AtomicU32::new(0)).collect(),
            uses: Mutex::new(Vec::new()),
        }
    }

    /// Declares a modulation output of installed app `owner` ("Marbles: X1").
    /// Idempotent per name; returns its index, or `None` when the bus is full.
    pub fn declare_source(&self, owner: &str, name: &str) -> Option<usize> {
        // A copy of an app (util::instance) declares under its own name and owner.
        let name = crate::util::instance::rename_reg(name);
        let name = name.as_str();
        let owner = crate::util::instance::owner_or(owner);
        let mut sources = self.sources.lock().unwrap();
        if let Some(i) = sources.iter().position(|s| s.name == name) {
            return Some(i);
        }
        // A freed slot is NEVER handed to another source while there is room: a picker (CV Tools "From") keeps a
        // raw index, and a reused slot would silently listen to some other app's output. Only a full bus
        // (MAX_SOURCES slots, most of them dead) takes one back, the last resort.
        if sources.len() >= MAX_SOURCES {
            if let Some(i) = sources.iter().position(|s| s.dead) {
                self.source_values[i].store(0, Ordering::Relaxed);
                self.source_used[i].store(0, Ordering::Relaxed);
                self.source_peak[i].store(0, Ordering::Relaxed);
                sources[i] = ModSource { name: name.into(), owner, dead: false };
                return Some(i);
            }
            return None;
        }
        sources.push(ModSource { name: name.into(), owner, dead: false });
        Some(sources.len() - 1)
    }

    pub fn source_names(&self) -> Vec<String> {
        self.sources.lock().unwrap().iter().map(|s| s.name.clone()).collect()
    }

    pub fn source_len(&self) -> usize {
        self.sources.lock().unwrap().len()
    }

    /// Whether `idx` is an output that exists (not freed, not out of range).
    pub fn is_source_live(&self, idx: usize) -> bool {
        self.sources.lock().unwrap().get(idx).is_some_and(|s| !s.dead)
    }

    /// A source picker's step: through the outputs that exist and "none", skipping freed slots; a pick that
    /// sits on a freed slot steps off it (same rule as `AudioBus::cycle`).
    pub fn cycle_source(&self, cur: usize, step: i32) -> usize {
        let live: Vec<bool> = self.sources.lock().unwrap().iter().map(|s| !s.dead).collect();
        crate::audio_bus::cycle_live(cur, step, &live)
    }

    pub fn source_index(&self, name: &str) -> Option<usize> {
        let name = crate::util::instance::rename(name);
        self.sources.lock().unwrap().iter().position(|s| s.name == name)
    }

    pub fn source_label(&self, idx: usize) -> String {
        self.sources.lock().unwrap().get(idx).map(|s| s.name.clone()).unwrap_or_default()
    }

    /// The apps that publish outputs, with each one's source indices, sorted
    /// by name: the first level of a dial's picker.
    pub fn source_apps(&self) -> Vec<(String, Vec<usize>)> {
        let sources = self.sources.lock().unwrap();
        let mut out: Vec<(String, Vec<usize>)> = Vec::new();
        for (i, s) in sources.iter().enumerate() {
            if s.dead {
                continue;
            }
            let app = split_name(&s.name).0;
            match out.iter_mut().find(|(a, _)| a == app) {
                Some((_, v)) => v.push(i),
                None => out.push((app.to_string(), vec![i])),
            }
        }
        out.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
        out
    }

    /// An app publishes source `idx`'s value (0..1). Lock-free.
    pub fn set_source(&self, idx: usize, value: f32) {
        if let Some(v) = self.source_values.get(idx) {
            let value = if value.is_finite() { value.clamp(-1.0, 1.0) } else { 0.0 };
            v.store(value.to_bits(), Ordering::Relaxed);
            // Non-negative floats order like their bits, so a max over the bits is a max over the values.
            if value > 0.0 { self.source_peak[idx].fetch_max(value.to_bits(), Ordering::Relaxed); }
        }
    }

    /// For a screen: the highest positive value source `idx` was set to since the last call (0 if none),
    /// and start over. Never wakes the owner; lock-free.
    pub fn take_source_peak(&self, idx: usize) -> f32 {
        self.source_peak.get(idx).map_or(0.0, |p| f32::from_bits(p.swap(0, Ordering::Relaxed)))
    }

    /// Source `idx` as something is using it: reading counts as a use, which
    /// keeps the publishing app awake. Lock-free.
    pub fn read_source(&self, idx: usize) -> f32 {
        let Some(v) = self.source_values.get(idx) else { return 0.0 };
        self.source_used[idx].store(now_ms(), Ordering::Relaxed);
        f32::from_bits(v.load(Ordering::Relaxed))
    }

    /// Source `idx` for a screen: not a use, never wakes the owner.
    pub fn peek_source(&self, idx: usize) -> f32 {
        self.source_values.get(idx).map_or(0.0, |v| f32::from_bits(v.load(Ordering::Relaxed)))
    }

    /// True while something has read one of `owner`'s sources in the last
    /// second: the app should be awake to publish it.
    pub fn source_requested(&self, owner: &str) -> bool {
        let now = now_ms();
        let sources = self.sources.lock().unwrap();
        sources.iter().enumerate().any(|(i, s)| {
            s.owner == owner && {
                let used = self.source_used[i].load(Ordering::Relaxed);
                used != 0 && now.saturating_sub(used) < WAKE_MS
            }
        })
    }

    /// Records that source `source` moves input `target` (the UI does this
    /// when a dial is assigned), so the source's own screen can say so.
    pub fn bind(&self, source: usize, target: usize) {
        let mut uses = self.uses.lock().unwrap();
        if !uses.contains(&(source, target)) {
            uses.push((source, target));
        }
    }

    /// Forgets every binding of `target`.
    pub fn unbind_target(&self, target: usize) {
        self.uses.lock().unwrap().retain(|(_, t)| *t != target);
    }

    /// Forgets the one binding of `source` to `target` (other cables on the
    /// same input, and the source's other targets, stay).
    pub fn unbind(&self, source: usize, target: usize) {
        self.uses.lock().unwrap().retain(|u| *u != (source, target));
    }

    /// The sources stacked on `target`, in the order they were bound.
    pub fn sources_of_target(&self, target: usize) -> Vec<String> {
        let uses = self.uses.lock().unwrap().clone();
        let sources = self.sources.lock().unwrap();
        uses.iter().filter(|(_, t)| *t == target).filter_map(|(s, _)| sources.get(*s).map(|s| s.name.clone())).collect()
    }

    /// A new cable onto input `idx`, or `None` when the input does not exist or
    /// all its slots are taken. Takes no allocation (the slots are made when the
    /// input is declared), so the audio thread may call it.
    pub fn cable(&self, idx: usize) -> Option<ModCable> {
        let targets = self.targets.lock().unwrap();
        let t = targets.get(idx)?;
        Some(ModCable { contribution: t.value.contribution()?, last_use: Arc::clone(&t.last_use) })
    }

    /// What a module's outputs are moving, for its own screen:
    /// "X1 \u{2192} Plaits: Pulse W  \u{B7}  Y \u{2192} ...". `patched` is each output's
    /// own menu patch (0 = none, else input index + 1). Empty when nothing is moved.
    pub fn moving_text(&self, names: &[&str], sources: &[usize], patched: &[usize]) -> String {
        let all = self.names();
        let mut parts = Vec::new();
        for (i, name) in names.iter().enumerate() {
            let mut to: Vec<String> = sources.get(i).map(|s| self.targets_of_source(*s)).unwrap_or_default();
            if let Some(&t) = patched.get(i) {
                if t > 0 {
                    if let Some(n) = all.get(t - 1) { if !to.contains(n) { to.push(n.clone()); } }
                }
            }
            if !to.is_empty() { parts.push(format!("{name} \u{2192} {}", to.join(", "))); }
        }
        parts.join("  \u{B7}  ")
    }

    /// The inputs source `source` is moving, by full name ("Plaits: Pulse W").
    pub fn targets_of_source(&self, source: usize) -> Vec<String> {
        let uses = self.uses.lock().unwrap().clone();
        let targets = self.targets.lock().unwrap();
        uses.iter().filter(|(s, _)| *s == source).filter_map(|(_, t)| targets.get(*t).map(|t| t.name.clone())).collect()
    }

    /// Declares an installed app's input before the app exists, so it can
    /// be listed and patched. Idempotent per name.
    pub fn declare(&self, owner: &str, name: &str) {
        let name = crate::util::instance::rename_reg(name);
        let owner = crate::util::instance::owner_or(owner);
        let mut targets = self.targets.lock().unwrap();
        if targets.iter().any(|t| t.name == name) {
            return;
        }
        let value = Arc::new(AtomicF32::new(0.0));
        value.prepare_contributions();
        let t = ModTarget { name, value, owner, claimed: false, last_use: Arc::new(AtomicU64::new(0)), dead: false };
        match targets.iter().position(|t| t.dead) {
            Some(i) => targets[i] = t,
            None => targets.push(t),
        }
    }

    /// Registers a new modulation target and returns the atomic the
    /// owning app should read (and add into its own value) every block.
    /// Call once per target during app construction, not per-frame. If
    /// the input was declared, this hands back the declared handle, so
    /// anything already patched to it keeps working.
    pub fn register(&self, name: impl Into<String>) -> Arc<AtomicF32> {
        self.register_tracked(name).0
    }

    /// `register`, plus the input's "last written" clock (milliseconds, 0 =
    /// never): `get` stamps it on every write through the bus, so the owner
    /// can tell a patched input from a quiet one without waking anything.
    pub fn register_tracked(&self, name: impl Into<String>) -> (Arc<AtomicF32>, Arc<AtomicU64>) {
        let name: String = name.into();
        let name = crate::util::instance::rename_reg(&name);
        let mut targets = self.targets.lock().unwrap();
        if let Some(t) = targets.iter_mut().find(|t| t.name == name && !t.claimed) {
            t.claimed = true;
            return (Arc::clone(&t.value), Arc::clone(&t.last_use));
        }
        let value = Arc::new(AtomicF32::new(0.0));
        value.prepare_contributions();
        let last_use = Arc::new(AtomicU64::new(0));
        let t = ModTarget { name, value: Arc::clone(&value), owner: crate::util::instance::owner().unwrap_or_default(), claimed: true, last_use: Arc::clone(&last_use), dead: false };
        match targets.iter().position(|t| t.dead) {
            Some(i) => targets[i] = t,
            None => targets.push(t),
        }
        (value, last_use)
    }

    pub fn names(&self) -> Vec<String> {
        self.targets.lock().unwrap().iter().map(|t| t.name.clone()).collect()
    }

    pub fn len(&self) -> usize {
        self.targets.lock().unwrap().len()
    }

    /// Test only: how many holders besides the bus itself keep input `name`'s handle. 0 means the
    /// app registered the input and dropped the handle, so nothing in it can ever read the value.
    #[cfg(test)]
    pub fn handle_holders(&self, name: &str) -> Option<usize> {
        self.targets.lock().unwrap().iter().find(|t| t.name == name).map(|t| Arc::strong_count(&t.value) - 1)
    }

    /// Hands back every input and output `owner` made (a copy of an app that is going away): the slots
    /// lose their name and cables, keep their index, and are reused by the next ones declared. Trailing
    /// free slots are dropped. Returns (inputs, outputs) freed. UI thread only.
    pub fn release_owner(&self, owner: &str) -> (usize, usize) {
        if owner.is_empty() {
            return (0, 0);
        }
        let (mut freed_t, mut freed_s) = (Vec::new(), Vec::new());
        {
            let mut targets = self.targets.lock().unwrap();
            for (i, t) in targets.iter_mut().enumerate() {
                if t.owner == owner && !t.dead {
                    let value = Arc::new(AtomicF32::new(0.0));
                    value.prepare_contributions();
                    *t = ModTarget { name: String::new(), value, owner: String::new(), claimed: false, last_use: Arc::new(AtomicU64::new(0)), dead: true };
                    freed_t.push(i);
                }
            }
            while targets.last().is_some_and(|t| t.dead) {
                targets.pop();
            }
        }
        {
            let mut sources = self.sources.lock().unwrap();
            for (i, s) in sources.iter_mut().enumerate() {
                if s.owner == owner && !s.dead {
                    *s = ModSource { name: String::new(), owner: String::new(), dead: true };
                    self.source_values[i].store(0, Ordering::Relaxed);
                    self.source_used[i].store(0, Ordering::Relaxed);
                    self.source_peak[i].store(0, Ordering::Relaxed);
                    freed_s.push(i);
                }
            }
            // Dead sources stay in the list, even at the end: a picker's raw index must never meet a new source.
        }
        self.uses.lock().unwrap().retain(|(s, t)| !freed_s.contains(s) && !freed_t.contains(t));
        (freed_t.len(), freed_s.len())
    }

    /// (inputs, outputs) that exist (a freed slot is not counted), for the leak tests and the map.
    pub fn live_counts(&self) -> (usize, usize) {
        (self.targets.lock().unwrap().iter().filter(|t| !t.dead).count(), self.sources.lock().unwrap().iter().filter(|s| !s.dead).count())
    }

    /// Whether the app behind input `idx` has been built and registered it.
    #[allow(dead_code)] // tests and tools
    pub fn is_claimed(&self, idx: usize) -> bool {
        self.targets.lock().unwrap().get(idx).is_some_and(|t| t.claimed)
    }

    /// Index of a receiver by its full name.
    #[allow(dead_code)] // tests and tools
    pub fn index_of(&self, name: &str) -> Option<usize> {
        let name = crate::util::instance::rename(name);
        self.targets.lock().unwrap().iter().position(|t| t.name == name)
    }

    /// The apps that have inputs, in order of first appearance, each with
    /// its inputs' indices in registration order. A source's picker shows
    /// this as two levels: pick the app, then the input.
    pub fn apps(&self) -> Vec<(String, Vec<usize>)> {
        let targets = self.targets.lock().unwrap();
        let mut out: Vec<(String, Vec<usize>)> = Vec::new();
        for (i, t) in targets.iter().enumerate() {
            if t.dead {
                continue;
            }
            let app = split_name(&t.name).0;
            match out.iter_mut().find(|(a, _)| a == app) {
                Some((_, v)) => v.push(i),
                None => out.push((app.to_string(), vec![i])),
            }
        }
        out.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
        out
    }

    /// True while something has written into one of `owner`'s declared
    /// inputs within the last second: the app should be awake to hear it.
    pub fn requested(&self, owner: &str) -> bool {
        let now = now_ms();
        self.targets.lock().unwrap().iter().any(|t| {
            t.owner == owner && {
                let used = t.last_use.load(Ordering::Relaxed);
                used != 0 && now.saturating_sub(used) < WAKE_MS
            }
        })
    }

    /// Writes `value` into input `name` the way a CV cable does (tests).
    #[cfg(test)]
    pub fn cv_write(&self, name: &str, value: f32) {
        self.get(self.index_of(name).unwrap_or_else(|| panic!("no input {name}"))).unwrap().set(value);
    }

    /// The handle to write into for target `idx`, or `None` once
    /// nothing is routed there (or the index is out of range).
    pub fn contribution(&self, idx: usize) -> Option<crate::util::AtomicContribution> {
        self.get(idx)?.contribution()
    }

    /// The modulation at `idx` right now, for a screen; unlike `get` it
    /// does not count as a use (it never wakes the owner).
    pub fn peek(&self, idx: usize) -> Option<f32> {
        self.targets.lock().unwrap().get(idx).map(|t| t.value.get())
    }

    pub fn get(&self, idx: usize) -> Option<Arc<AtomicF32>> {
        let targets = self.targets.lock().unwrap();
        let t = targets.get(idx)?;
        t.last_use.store(now_ms(), Ordering::Relaxed);
        Some(Arc::clone(&t.value))
    }
}

impl Default for ModBus {
    fn default() -> Self {
        Self::new()
    }
}

/// Which standard jacks a module registers (`ModuleJacks::register`).
pub mod jack {
    /// "V/Oct": pitch CV, added to the played note. 1.0 = 5 V = 5 octaves.
    pub const VOCT: u8 = 1;
    /// "Trig": a gate/trigger input. Rising through 0.5 fires the voice.
    pub const TRIG: u8 = 2;
    /// "Level": amplitude CV. Unpatched = full; patched = the CV is the gain.
    pub const LEVEL: u8 = 4;
    pub const ALL: u8 = VOCT | TRIG | LEVEL;
}

/// Semitones per unit of V/Oct CV: the bus carries -1..1 for +-5 V, and
/// 1 V/oct is 12 semitones per volt, so 1.0 is 60 semitones.
pub const VOCT_SEMITONES_PER_UNIT: f32 = 60.0;
/// Schmitt thresholds for the Trig jack (rise to fire, fall below to re-arm).
pub const TRIG_RISE: f32 = 0.5;
pub const TRIG_FALL: f32 = 0.25;

#[derive(Clone)]
struct Jack {
    value: Arc<AtomicF32>,
    used: Arc<AtomicU64>,
}

impl Jack {
    fn new(modbus: &ModBus, name: String) -> Jack {
        let (value, used) = modbus.register_tracked(name);
        Jack { value, used }
    }
    /// Something wrote to the jack in the last second: a cable is on it.
    /// Lock-free, never wakes anything.
    fn patched(&self) -> bool {
        let used = self.used.load(Ordering::Relaxed);
        used != 0 && now_ms().saturating_sub(used) < WAKE_MS
    }
    fn read(&self) -> Option<f32> {
        self.patched().then(|| self.value.get())
    }
}

/// A plain CV input read as a value: `read()` is `None` while nothing is patched to it, so an unpatched
/// jack never acts. (Loom's per-track Pattern select.)
#[derive(Clone)]
pub struct CvJack {
    jack: Jack,
}

impl CvJack {
    pub fn register(modbus: &ModBus, full_name: &str) -> CvJack {
        CvJack { jack: Jack::new(modbus, full_name.to_string()) }
    }
    pub fn read(&self) -> Option<f32> {
        self.jack.read()
    }
}

/// A trigger/gate input with Schmitt hysteresis: rising through `TRIG_RISE`
/// fires, falling below `TRIG_FALL` re-arms. `ModuleJacks` has one ("Trig");
/// a module with two trigger inputs (Peaks) registers one of these per input.
#[derive(Clone)]
pub struct GateJack {
    jack: Jack,
    high: bool,
}

impl GateJack {
    /// Registers `full_name` ("Peaks: Trig A") on the bus.
    pub fn register(modbus: &ModBus, full_name: &str) -> GateJack {
        GateJack { jack: Jack::new(modbus, full_name.to_string()), high: false }
    }

    /// Steps once per block. True on a rising edge. Unpatched: never fires.
    pub fn poll(&mut self) -> bool {
        let Some(v) = self.jack.read() else {
            self.high = false;
            return false;
        };
        if !self.high && v >= TRIG_RISE {
            self.high = true;
            return true;
        }
        if self.high && v < TRIG_FALL {
            self.high = false;
        }
        false
    }

    /// Whether the CV is high after the last `poll`.
    pub fn gate(&self) -> bool {
        self.high
    }
}

/// The standard Eurorack-style jacks a voice exposes on the patch map, in
/// one place so every module means the same thing by them:
///
/// * `V/Oct`: pitch CV. The CV adds to the pitch of the played note
///   (1 V/oct: 1.0 on the bus = 5 V = 60 semitones), so unpatched the voice
///   plays the keyboard pitch and patched a source transposes or bends it.
/// * `Trig`: a gate. A rising edge (through 0.5) strikes the voice, and
///   the gate stays high while the CV does, like a note held. Notes still
///   trigger it; the cable adds to them.
/// * `Level`: amplitude CV for an envelope or LFO. Unpatched the voice is at
///   full level; patched, the CV (0..1) is the voice's gain, smoothed over
///   the block so a slow envelope does not zipper.
///
/// A module registers the ones that make musical sense for it with the
/// `jack` flags during construction (so the manifest lists them), keeps the
/// template in its params, and hands the audio thread a `clone()`. Every
/// read is lock-free and none of them wakes the source app.
#[derive(Clone)]
pub struct ModuleJacks {
    voct: Option<Jack>,
    trig: Option<GateJack>,
    level: Option<Jack>,
    gain: f32,
}

impl ModuleJacks {
    /// Registers `"{app}: V/Oct"`, `"{app}: Trig"`, `"{app}: Level"` for the
    /// flags set in `which`, in that order.
    pub fn register(modbus: &ModBus, app: &str, which: u8) -> ModuleJacks {
        let j = |flag: u8, name: &str| (which & flag != 0).then(|| Jack::new(modbus, format!("{app}: {name}")));
        let voct = j(jack::VOCT, "V/Oct");
        let trig = (which & jack::TRIG != 0).then(|| GateJack::register(modbus, &format!("{app}: Trig")));
        let level = j(jack::LEVEL, "Level");
        ModuleJacks { voct, trig, level, gain: 1.0 }
    }

    /// Semitones to add to the played pitch: 0 unpatched.
    pub fn semitones(&self) -> f32 {
        match self.voct.as_ref().and_then(Jack::read) {
            Some(v) => (v * VOCT_SEMITONES_PER_UNIT).clamp(-120.0, 120.0),
            None => 0.0,
        }
    }

    /// Whether something is writing the V/Oct input now (a cable, a held CC). A Trig-only
    /// voice then plays middle C + the CV (V/Oct is absolute then), not its stored note + the CV.
    pub fn voct_patched(&self) -> bool {
        self.voct.as_ref().and_then(Jack::read).is_some()
    }

    /// Steps the trigger once per block. True on a rising edge; `gate()` then
    /// says whether the CV is still high. Unpatched: never fires.
    pub fn poll_trig(&mut self) -> bool {
        self.trig.as_mut().is_some_and(GateJack::poll)
    }

    /// The Trig jack's gate after the last `poll_trig`.
    pub fn gate(&self) -> bool {
        self.trig.as_ref().is_some_and(GateJack::gate)
    }

    /// The gain the Level jack asks for now: 1.0 unpatched, else 0..1.
    pub fn level(&self) -> f32 {
        match self.level.as_ref().and_then(Jack::read) {
            Some(v) => v.clamp(0.0, 1.0),
            None => 1.0,
        }
    }

    /// Scales `n` frames by Level, ramping from last block's gain to this
    /// one's. Call `level_span` once per block, then `gain_at` per frame.
    pub fn level_span(&mut self) -> (f32, f32) {
        let span = (self.gain, self.level());
        self.gain = span.1;
        span
    }

    /// Interleaved buffer; a no-op (no work at all) while unpatched.
    pub fn apply_level(&mut self, buf: &mut [f32], channels: usize) {
        let (g0, g1) = self.level_span();
        if g0 == 1.0 && g1 == 1.0 {
            return;
        }
        let n = (buf.len() / channels.max(1)).max(1) as f32;
        for (i, frame) in buf.chunks_mut(channels.max(1)).enumerate() {
            let g = g0 + (g1 - g0) * ((i + 1) as f32 / n);
            for s in frame {
                *s *= g;
            }
        }
    }

    /// Stereo frames, same ramp.
    pub fn apply_level_stereo(&mut self, buf: &mut [[f32; 2]]) {
        let (g0, g1) = self.level_span();
        if g0 == 1.0 && g1 == 1.0 {
            return;
        }
        let n = buf.len().max(1) as f32;
        for (i, f) in buf.iter_mut().enumerate() {
            let g = g0 + (g1 - g0) * ((i + 1) as f32 / n);
            f[0] *= g;
            f[1] *= g;
        }
    }
}

/// For voices that pitch a note when it starts (sample, FM-chip and wavetable
/// engines): V/Oct is read at the moment the note begins, as the sample-per-key
/// engines of a hardware sampler do, and the same pitch is used to end it.
/// Unpatched, `on` returns the key unchanged.
#[derive(Clone)]
pub struct NoteMap {
    sounding: [u8; 128],
}

impl NoteMap {
    pub fn new() -> Self {
        NoteMap { sounding: std::array::from_fn(|i| i as u8) }
    }
    /// The key to start for played key `note`, with the V/Oct `semitones` added.
    pub fn on(&mut self, note: u8, semitones: f32) -> u8 {
        let n = (note as f32 + semitones).round().clamp(0.0, 127.0) as u8;
        if let Some(s) = self.sounding.get_mut(note as usize) {
            *s = n;
        }
        n
    }
    /// The key that `note` actually started, to end it.
    pub fn off(&self, note: u8) -> u8 {
        self.sounding.get(note as usize).copied().unwrap_or(note)
    }
}

impl Default for NoteMap {
    fn default() -> Self {
        Self::new()
    }
}

/// One note event for a voice driven only by the Trig jack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteEdge {
    On(u8),
    Off(u8),
}

/// The Trig jack as a held note for note-start engines: a rising edge starts
/// the last key played (60 until one is) transposed by V/Oct, the gate falling
/// ends it, and a new edge restarts it. Like `NoteMap`, V/Oct is read at the start.
#[derive(Clone)]
pub struct TrigNote {
    sounding: Option<u8>,
    last: u8,
}

impl TrigNote {
    pub fn new() -> Self {
        TrigNote { sounding: None, last: 60 }
    }
    /// The key the player last struck: what a bare gate plays.
    pub fn played(&mut self, note: u8) {
        self.last = note;
    }
    /// Once per block, with what `ModuleJacks::poll_trig` returned. `semitones` is
    /// the V/Oct to start the note with (`jacks.semitones()`, or 0 for an engine
    /// that applies V/Oct to its sounding notes itself). At most `[Off, On]`, in that order.
    pub fn step(&mut self, jacks: &ModuleJacks, fired: bool, semitones: f32) -> [Option<NoteEdge>; 2] {
        let mut ev = [None, None];
        if let Some(n) = self.sounding {
            if fired || !jacks.gate() {
                ev[0] = Some(NoteEdge::Off(n));
                self.sounding = None;
            }
        }
        if fired {
            let n = (self.last as f32 + semitones).round().clamp(0.0, 127.0) as u8;
            self.sounding = Some(n);
            ev[1] = Some(NoteEdge::On(n));
        }
        ev
    }
}

impl Default for TrigNote {
    fn default() -> Self {
        Self::new()
    }
}

/// A source's route, held as the usual `0 = none, else index + 1` and
/// edited in two steps: the App row moves between apps (landing on the
/// app's first input), the Input row moves only within the chosen app.
pub struct Patch;

impl Patch {
    /// Value for an "App" row.
    pub fn app_label(bus: &ModBus, route: usize) -> String {
        if route == 0 {
            return "None".into();
        }
        bus.names().get(route - 1).map_or_else(|| "None".into(), |n| split_name(n).0.to_string())
    }

    /// Value for an "Input" row.
    pub fn input_label(bus: &ModBus, route: usize) -> String {
        if route == 0 {
            return "--".into();
        }
        bus.names().get(route - 1).map_or_else(|| "--".into(), |n| split_name(n).1.to_string())
    }

    /// One-line "App > Input" summary.
    pub fn label(bus: &ModBus, route: usize) -> String {
        if route == 0 {
            return "None".into();
        }
        match bus.names().get(route - 1) {
            Some(n) => {
                let (a, p) = split_name(n);
                if a == p { a.to_string() } else { format!("{a} > {p}") }
            }
            None => "None".into(),
        }
    }

    /// Step the App row: None, then each app in turn, wrapping.
    pub fn step_app(bus: &ModBus, route: usize, delta: i32) -> usize {
        if delta == 0 {
            return route;
        }
        let apps = bus.apps();
        let cur = if route == 0 { 0 } else { apps.iter().position(|(_, v)| v.contains(&(route - 1))).map_or(0, |p| p + 1) };
        let next = (cur as i32 + delta.signum()).rem_euclid(apps.len() as i32 + 1) as usize;
        if next == 0 { 0 } else { apps[next - 1].1[0] + 1 }
    }

    /// The chosen app's first input (what resetting the Input row does).
    pub fn first_input(bus: &ModBus, route: usize) -> usize {
        if route == 0 {
            return 0;
        }
        bus.apps().iter().find(|(_, v)| v.contains(&(route - 1))).map_or(route, |(_, v)| v[0] + 1)
    }

    /// Step the Input row within the current app (wrapping). With no app
    /// chosen, it does nothing.
    pub fn step_input(bus: &ModBus, route: usize, delta: i32) -> usize {
        if delta == 0 || route == 0 {
            return route;
        }
        let apps = bus.apps();
        let Some((_, inputs)) = apps.iter().find(|(_, v)| v.contains(&(route - 1))) else { return route };
        let at = inputs.iter().position(|&i| i == route - 1).unwrap_or(0);
        let next = (at as i32 + delta.signum()).rem_euclid(inputs.len() as i32) as usize;
        inputs[next] + 1
    }
}

#[cfg(test)]
mod patch_tests {
    use super::*;

    fn bus() -> ModBus {
        let b = ModBus::new();
        b.register("Plaits: Harmonics");
        b.register("Plaits: Timbre");
        b.declare("bloom", "Anemone: Density");
        b.register("Clouds: Size");
        b.declare("bloom", "Anemone: Pitch");
        b
    }

    #[test]
    fn app_row_walks_apps_then_input_row_walks_that_apps_inputs() {
        let b = bus();
        let mut r = 0;
        r = Patch::step_app(&b, r, 1);
        assert_eq!((Patch::app_label(&b, r), Patch::input_label(&b, r)), ("Anemone".into(), "Density".into()));
        r = Patch::step_input(&b, r, 1);
        assert_eq!(Patch::label(&b, r), "Anemone > Pitch");
        r = Patch::step_input(&b, r, 1);
        assert_eq!(Patch::label(&b, r), "Anemone > Density", "input row wraps inside the app");
        r = Patch::step_app(&b, r, 1);
        assert_eq!(Patch::label(&b, r), "Clouds > Size");
        r = Patch::step_app(&b, r, 1);
        assert_eq!(Patch::label(&b, r), "Plaits > Harmonics");
        r = Patch::step_app(&b, r, 1);
        assert_eq!(r, 0, "past the last app is None");
        assert_eq!(Patch::step_app(&b, 0, -1), b.index_of("Plaits: Harmonics").unwrap() + 1);
        assert_eq!(Patch::step_input(&b, 0, 1), 0);
    }

    #[test]
    fn a_declared_input_keeps_its_handle_when_the_app_registers_it() {
        let b = ModBus::new();
        b.declare("plaits", "Plaits: Harmonics");
        let patched = b.get(0).unwrap();
        patched.set(0.5);
        let mine = b.register("Plaits: Harmonics");
        assert_eq!(mine.get(), 0.5);
        assert_eq!(b.len(), 1);
        // a second instance registering the same name gets its own
        b.register("Plaits: Harmonics");
        assert_eq!(b.len(), 2);
    }

    #[test]
    fn writing_a_declared_input_requests_its_app() {
        let b = ModBus::new();
        b.declare("plaits", "Plaits: Harmonics");
        assert!(!b.requested("plaits"));
        b.names();
        b.apps();
        assert!(!b.requested("plaits"), "browsing doesn't wake anything");
        b.get(0);
        assert!(b.requested("plaits"));
        assert!(!b.requested("bloom"));
    }
}

#[cfg(test)] mod cable_tests {
    use super::*;
    #[test] fn cables_sum_with_existing_writers_and_disconnect_independently() {
        let bus=ModBus::new();let target=bus.register("test");target.set(0.2);
        let a=bus.contribution(0).unwrap();let b=bus.contribution(0).unwrap();a.set(0.3);b.set(-0.1);
        assert!((target.get()-0.4).abs()<1e-6);
        target.set(0.5);assert!((target.get()-0.7).abs()<1e-6);
        drop(a);assert!((target.get()-0.4).abs()<1e-6);drop(b);assert!((target.get()-0.5).abs()<1e-6);
    }
    #[test] fn cable_slots_are_bounded_reusable_and_reject_nan() {
        let bus=ModBus::new();let target=bus.register("test");let mut cables:Vec<_>=(0..16).map(|_|bus.contribution(0).unwrap()).collect();
        assert!(bus.contribution(0).is_none());cables[0].set(f32::NAN);assert_eq!(target.get(),0.);cables.pop();assert!(bus.contribution(0).is_some());
    }
}

#[cfg(test)]
mod jack_tests {
    use super::*;

    fn bus_with(app: &str, which: u8) -> (ModBus, ModuleJacks) {
        let bus = ModBus::new();
        let j = ModuleJacks::register(&bus, app, which);
        (bus, j)
    }
    fn write(bus: &ModBus, name: &str, v: f32) {
        bus.get(bus.index_of(name).unwrap()).unwrap().set(v);
    }

    #[test]
    fn jacks_register_under_the_shared_names() {
        let (bus, _) = bus_with("Plaits", jack::ALL);
        assert_eq!(bus.names(), vec!["Plaits: V/Oct", "Plaits: Trig", "Plaits: Level"]);
        let (bus, _) = bus_with("Marbles", jack::LEVEL);
        assert_eq!(bus.names(), vec!["Marbles: Level"]);
    }

    #[test]
    fn unpatched_jacks_leave_the_voice_alone() {
        let (bus, mut j) = bus_with("X", jack::ALL);
        // A stale value with nothing writing it is not a cable.
        bus.register("never-mind");
        assert_eq!(j.semitones(), 0.0);
        assert_eq!(j.level(), 1.0);
        assert!(!j.poll_trig() && !j.gate());
        let mut buf = [0.5f32; 8];
        j.apply_level(&mut buf, 2);
        assert!(buf.iter().all(|v| *v == 0.5), "unpatched Level is full");
    }

    #[test]
    fn voct_is_one_volt_per_octave_added_to_the_note() {
        let (bus, j) = bus_with("X", jack::VOCT);
        write(&bus, "X: V/Oct", 0.2); // 1 V
        assert!((j.semitones() - 12.0).abs() < 1e-4);
        write(&bus, "X: V/Oct", -0.4); // -2 V
        assert!((j.semitones() + 24.0).abs() < 1e-4);
    }

    #[test]
    fn trig_fires_on_a_rising_edge_and_rearms_below_the_low_threshold() {
        let (bus, mut j) = bus_with("X", jack::TRIG);
        write(&bus, "X: Trig", 1.0);
        assert!(j.poll_trig() && j.gate(), "rising edge fires");
        assert!(!j.poll_trig() && j.gate(), "held high: gate, no new edge");
        write(&bus, "X: Trig", 0.4);
        assert!(!j.poll_trig() && j.gate(), "hysteresis: still high between the thresholds");
        write(&bus, "X: Trig", 0.0);
        assert!(!j.poll_trig() && !j.gate());
        write(&bus, "X: Trig", 0.9);
        assert!(j.poll_trig(), "fires again");
    }

    #[test]
    fn level_is_the_gain_once_patched_and_ramps_across_the_block() {
        let (bus, mut j) = bus_with("X", jack::LEVEL);
        write(&bus, "X: Level", 0.0);
        let mut buf = vec![1.0f32; 64 * 2];
        j.apply_level(&mut buf, 2);
        assert!(buf[0] > 0.9 && buf[buf.len() - 1].abs() < 1e-6, "ramps from full to the CV: {} .. {}", buf[0], buf[buf.len() - 1]);
        let mut buf = vec![1.0f32; 64 * 2];
        write(&bus, "X: Level", 0.5);
        j.apply_level(&mut buf, 2);
        assert!((buf[buf.len() - 1] - 0.5).abs() < 1e-6);
        write(&bus, "X: Level", 3.0);
        assert_eq!(j.level(), 1.0, "clamped to unity");
    }
}

/// Shared helpers for the apps' jack tests.
#[cfg(test)]
pub mod jack_test_util {
    use super::*;
    use crate::audio::AudioProcessor;

    /// `blocks` stereo blocks of 512 frames at 48 kHz, as left + right (a module may keep one channel quiet).
    pub fn render(p: &mut Box<dyn AudioProcessor>, blocks: usize) -> Vec<f32> {
        let mut all = Vec::new();
        let mut buf = vec![0.0f32; 512 * 2];
        for _ in 0..blocks {
            p.process(&mut buf, 2, 48_000.0);
            assert!(buf.iter().all(|v| v.is_finite()));
            all.extend(buf.chunks(2).map(|f| f[0] + f[1]));
        }
        all
    }

    pub fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    /// Fundamental in Hz: the shortest lag nearly as strong as the best one.
    pub fn fundamental(x: &[f32]) -> f32 {
        let n = 8192.min(x.len().saturating_sub(2048));
        let r: Vec<f32> = (0..1500).map(|lag| (0..n).map(|i| x[i] * x[i + lag]).sum::<f32>()).collect();
        let best = r.iter().skip(40).cloned().fold(f32::MIN, f32::max);
        let lag = (40..1499).find(|&l| r[l] > 0.9 * best && r[l] >= r[l - 1] && r[l] >= r[l + 1]).unwrap_or(1499);
        48_000.0 / lag as f32
    }

    #[test]
    fn note_start_voices_read_voct_when_the_note_begins_and_end_the_same_pitch() {
        let mut m = NoteMap::new();
        assert_eq!(m.on(60, 0.0), 60);
        assert_eq!(m.on(62, 12.4), 74);
        assert_eq!(m.off(62), 74, "the note ends where it started, even if the CV moved");
        assert_eq!(m.on(127, 30.0), 127, "clamped");
        assert_eq!(m.off(5), 5, "a key never started is itself");
    }

    #[test]
    fn a_bare_gate_plays_the_last_key_transposed_and_ends_with_the_gate() {
        let modbus = ModBus::new();
        let mut j = ModuleJacks::register(&modbus, "T", jack::VOCT | jack::TRIG);
        let mut t = TrigNote::new();
        let trig = modbus.get(modbus.index_of("T: Trig").unwrap()).unwrap();
        let voct = modbus.get(modbus.index_of("T: V/Oct").unwrap()).unwrap();
        t.played(64);
        voct.set(0.2);
        trig.set(1.0);
        let fired = j.poll_trig();
        assert_eq!(t.step(&j, fired, j.semitones()), [None, Some(NoteEdge::On(76))], "64 + an octave");
        voct.set(0.0);
        let fired = j.poll_trig();
        assert_eq!(t.step(&j, fired, j.semitones()), [None, None], "held: nothing new");
        trig.set(0.0);
        let fired = j.poll_trig();
        assert_eq!(t.step(&j, fired, j.semitones()), [Some(NoteEdge::Off(76)), None], "ends the pitch it began");
        trig.set(1.0);
        let fired = j.poll_trig();
        assert_eq!(t.step(&j, fired, j.semitones()), [None, Some(NoteEdge::On(64))]);
    }
}

#[cfg(test)]
mod source_peak_tests {
    use super::*;

    #[test]
    fn a_trigger_shorter_than_the_screens_frame_is_still_seen() {
        let bus = ModBus::new();
        let i = bus.declare_source("x", "X: Trig").unwrap();
        bus.set_source(i, 0.0);
        bus.set_source(i, 1.0); // a one-block pulse ...
        bus.set_source(i, 0.0); // ... that is over before the screen looks
        assert_eq!(bus.peek_source(i), 0.0, "the value now is low");
        assert_eq!(bus.take_source_peak(i), 1.0, "but the pulse was seen");
        assert_eq!(bus.take_source_peak(i), 0.0, "and is taken once");
        bus.set_source(i, -0.7);
        assert_eq!(bus.take_source_peak(i), 0.0, "only the positive side is held");
        bus.set_source(i, 0.2); bus.set_source(i, 0.6); bus.set_source(i, 0.3);
        assert_eq!(bus.take_source_peak(i), 0.6);
        assert_eq!(bus.take_source_peak(9999), 0.0, "an unknown source is quiet, not a panic");
    }
}
