//! The note bus: any app that makes notes can play any app that takes them.
//!
//! The ModBus carries continuous values and the AudioBus carries sound; this
//! carries *notes*. Two sides:
//!
//! - **Instruments** (manifest `notes_in = true`) are declared at startup,
//!   one inbox each, in stable slots. An instrument never has to know the
//!   bus exists: the app runtime (app_runtime.rs) reads its inbox every
//!   frame and hands the held notes to the app exactly like a MIDI keyboard
//!   (`Input::midi_keys`), on screen or not. So every instrument that
//!   already plays from a keyboard plays from Anemone, Swarm or a sequencer
//!   too, and a new instrument gets all of them for free.
//! - **Note sources** (manifest `note_outputs = [...]`) each hold a route:
//!   their own built-in voices (`INTERNAL`), nothing (`NONE`, the notes only
//!   drive whatever else the app sends, e.g. CV), or an instrument slot.
//!   A source sends through a `NoteOut`, which is safe on the audio thread
//!   (no locks, no allocation) and releases its notes when the route
//!   changes, so nothing is left hanging.
//!
//! Inboxes count holders per note, so two sources (or a source and the
//! pads) can hold the same note, and keep a strike counter, so a note that
//! starts and ends between two polls still sounds.
//!
//! An instrument's settings travel the other way: its runtime wrapper
//! (app_runtime.rs) publishes the app's `instrument_settings` here while
//! a source is showing them, and applies the edits the source queues, so a
//! sequencer can list and dial in the instrument it plays right under its
//! "Plays" row without ever touching the other app (`NoteRoute::settings`,
//! `NoteRoute::adjust`).
//!
//! Devices are just more endpoints: a MIDI output port registers an
//! instrument ("MIDI Out: <port>") and a MIDI input port a source, so a new
//! controller or synth shows up in every picker the moment it's plugged in.

use crate::app::Setting;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

/// Instrument slots. Fixed, so the audio thread can index without locks.
pub const MAX_INSTRUMENTS: usize = 192;
/// Route: the source plays its own built-in voices.
pub const INTERNAL: usize = usize::MAX;
/// Route: the source plays nothing (it may still send CV/gates).
pub const NONE: usize = usize::MAX - 1;

/// How long after the last note an instrument stays awake with no note held.
const WAKE_MS: u64 = 1500;
/// How long after a source last asked for them an instrument keeps
/// publishing its settings.
const ASK_MS: u64 = 1500;

fn now_ms() -> u64 {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    EPOCH.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}

/// One instrument's incoming notes. Per MIDI note, packed in one atomic:
/// bits 0..8 how many holders, 8..16 the last velocity, 16..32 a strike
/// counter bumped on every note-on.
pub struct NoteInbox {
    notes: [AtomicU32; 128],
    last_use: AtomicU64,
}

impl Default for NoteInbox {
    fn default() -> Self {
        Self { notes: std::array::from_fn(|_| AtomicU32::new(0)), last_use: AtomicU64::new(0) }
    }
}

impl NoteInbox {
    pub fn note_on(&self, note: u8, velocity: u8) {
        let Some(slot) = self.notes.get(note as usize) else { return };
        let vel = velocity.clamp(1, 127) as u32;
        let _ = slot.fetch_update(Ordering::AcqRel, Ordering::Acquire, |v| {
            let count = (v & 0xff).saturating_add(1).min(255);
            let seq = (v >> 16).wrapping_add(1) & 0xffff;
            Some(count | (vel << 8) | (seq << 16))
        });
        self.last_use.store(now_ms(), Ordering::Relaxed);
    }

    pub fn note_off(&self, note: u8) {
        let Some(slot) = self.notes.get(note as usize) else { return };
        let _ = slot.fetch_update(Ordering::AcqRel, Ordering::Acquire, |v| Some((v & !0xff) | (v & 0xff).saturating_sub(1)));
        self.last_use.store(now_ms(), Ordering::Relaxed);
    }

    /// How many note-ons this inbox has had (wrapping): the Patch map shows a pulse on a Notes
    /// cable for each one. Read-only; the audio thread is not touched.
    pub fn strike_total(&self) -> u32 {
        self.notes.iter().fold(0u32, |a, n| a.wrapping_add(n.load(Ordering::Relaxed) >> 16))
    }

    /// Forgets everything (the instrument went away).
    pub fn clear(&self) {
        for n in &self.notes {
            n.store(0, Ordering::Relaxed);
        }
        self.last_use.store(0, Ordering::Relaxed);
    }

    /// Any note held right now.
    pub fn any_held(&self) -> bool {
        self.notes.iter().any(|n| n.load(Ordering::Relaxed) & 0xff != 0)
    }

    /// Whether this instrument should be awake: a note held, or one played
    /// in the last moment (so its release tail finishes).
    pub fn busy(&self) -> bool {
        self.any_held() || {
            let t = self.last_use.load(Ordering::Relaxed);
            t != 0 && now_ms().saturating_sub(t) < WAKE_MS
        }
    }

    /// Fold what changed since `view` last looked into keyboard state.
    /// A note struck and released between two polls is held for this one
    /// poll and released on the next, so it is never lost.
    pub fn poll(&self, view: &mut NoteView) {
        for n in 0..128 {
            let cur = self.notes[n].load(Ordering::Acquire);
            let last = view.last[n];
            let (count, vel, seq) = (cur & 0xff, ((cur >> 8) & 0x7f) as u8, cur >> 16);
            if seq != last >> 16 {
                view.keys[n] = vel.max(1);
                view.strikes[n] = view.strikes[n].wrapping_add(1);
                view.release_next[n] = count == 0;
            } else if view.release_next[n] || count == 0 {
                view.keys[n] = 0;
                view.release_next[n] = false;
            }
            view.last[n] = cur;
        }
    }
}

/// An instrument's view of its inbox: the notes held as of the last poll
/// (velocity per MIDI note, 0 = off), like `Input::midi_keys`.
#[derive(Clone)]
pub struct NoteView {
    pub keys: [u8; 128],
    /// Note-ons seen per note, so a re-strike of a held note is visible.
    pub strikes: [u8; 128],
    last: [u32; 128],
    release_next: [bool; 128],
}

impl Default for NoteView {
    fn default() -> Self {
        Self { keys: [0; 128], strikes: [0; 128], last: [0; 128], release_next: [false; 128] }
    }
}

impl NoteView {
    pub fn any(&self) -> bool {
        self.keys.iter().any(|v| *v != 0)
    }
}

/// One instrument's settings, as published for other apps to list, and
/// the edits they have queued.
#[derive(Default)]
struct SettingsPort {
    rows: Mutex<Vec<Setting>>,
    /// How each row sits on its range (`App::setting_shapes`), same order as `rows`; empty = text only.
    shapes: Mutex<Vec<crate::app::RowShape>>,
    edits: Mutex<Vec<(usize, i32)>>,
    asked: AtomicU64,
}

struct InstrumentMeta {
    name: String,
    owner: String,
    claimed: bool,
    /// Handed back (`release_owner`): no name, never offered as a route, reused by the next declared.
    dead: bool,
}

struct SourceMeta {
    name: String,
    owner: String,
    route: Arc<AtomicUsize>,
    /// More instruments the source plays besides `route` (see `NoteFan`).
    fan: Arc<NoteFan>,
    claimed: bool,
    /// The source has voices of its own (`INTERNAL` is a choice).
    has_internal: bool,
}

pub struct NoteBus {
    /// What each source sent, whatever its route (see `tap`).
    taps: Mutex<Vec<(String, Arc<NoteInbox>)>>,
    inboxes: Arc<Vec<NoteInbox>>,
    ports: Vec<SettingsPort>,
    instruments: Mutex<Vec<InstrumentMeta>>,
    sources: Mutex<Vec<SourceMeta>>,
}

impl Default for NoteBus {
    fn default() -> Self {
        Self::new()
    }
}

#[allow(dead_code)] // the preview binaries use a subset
impl NoteBus {
    pub fn new() -> Self {
        Self { taps: Mutex::new(Vec::new()), inboxes: Arc::new((0..MAX_INSTRUMENTS).map(|_| NoteInbox::default()).collect()), ports: (0..MAX_INSTRUMENTS).map(|_| SettingsPort::default()).collect(), instruments: Mutex::new(Vec::new()), sources: Mutex::new(Vec::new()) }
    }

    /// Declares an installed app's instrument before the app exists, so
    /// sources can pick it. Returns its slot. Idempotent per name.
    pub fn declare_instrument(&self, owner: &str, name: &str) -> Option<usize> {
        // A copy of an app (util::instance) declares under its own name and owner.
        let name = crate::util::instance::rename_reg(name);
        let name = name.as_str();
        let owner = crate::util::instance::owner_or(owner);
        let mut list = self.instruments.lock().unwrap();
        if let Some(i) = list.iter().position(|m| m.name == name) {
            return Some(i);
        }
        if let Some(i) = list.iter().position(|m| m.dead) {
            list[i] = InstrumentMeta { name: name.into(), owner, claimed: false, dead: false };
            return Some(i);
        }
        if list.len() >= MAX_INSTRUMENTS {
            eprintln!("notes: no slot left for instrument {name:?}");
            return None;
        }
        list.push(InstrumentMeta { name: name.into(), owner, claimed: false, dead: false });
        Some(list.len() - 1)
    }

    /// Hands back what `owner` (a copy of an app going away) made: its instrument slots (any source still
    /// routed to one is set to play nothing), its note sources and their taps (`name` is the copy's display
    /// name). Returns (instruments, sources) freed.
    pub fn release_owner(&self, owner: &str, name: &str) -> (usize, usize) {
        if owner.is_empty() {
            return (0, 0);
        }
        let mut freed = Vec::new();
        {
            let mut list = self.instruments.lock().unwrap();
            for (i, m) in list.iter_mut().enumerate() {
                if m.owner == owner && !m.dead {
                    *m = InstrumentMeta { name: String::new(), owner: String::new(), claimed: false, dead: true };
                    self.inboxes[i].clear();
                    *self.ports[i].rows.lock().unwrap() = Vec::new();
                    self.ports[i].edits.lock().unwrap().clear();
                    self.ports[i].asked.store(0, Ordering::Relaxed);
                    freed.push(i);
                }
            }
            while list.last().is_some_and(|m| m.dead) {
                list.pop();
            }
        }
        let mut sources = self.sources.lock().unwrap();
        for s in sources.iter() {
            if freed.contains(&s.route.load(Ordering::Relaxed)) {
                s.route.store(NONE, Ordering::Relaxed);
            }
            for &f in &freed {
                s.fan.remove(f);
            }
        }
        let before = sources.len();
        let gone: Vec<String> = sources.iter().filter(|s| s.owner == owner).map(|s| s.name.clone()).collect();
        sources.retain(|s| s.owner != owner);
        let n = before - sources.len();
        drop(sources);
        self.taps.lock().unwrap().retain(|(k, _)| k != name && !gone.contains(k));
        (freed.len(), n)
    }

    /// (instruments, sources, taps) that exist, for leak tests.
    pub fn live_counts(&self) -> (usize, usize, usize) {
        (self.instruments.lock().unwrap().iter().filter(|m| !m.dead).count(), self.sources.lock().unwrap().len(), self.taps.lock().unwrap().len())
    }

    /// An instrument's inbox (declaring it if it wasn't). For apps and
    /// devices that read their own notes rather than through the runtime.
    pub fn register_instrument(&self, owner: &str, name: &str) -> Option<Arc<NoteInboxRef>> {
        let idx = self.declare_instrument(owner, name)?;
        self.instruments.lock().unwrap()[idx].claimed = true;
        Some(Arc::new(NoteInboxRef { inboxes: Arc::clone(&self.inboxes), idx }))
    }

    /// A read-only mirror of the notes source `name` sends, whatever its
    /// route (its own voices, nothing, or an instrument). Made on demand and
    /// shared with the source's `NoteOut`, which keeps it current without
    /// locks; the Pads node reads the Keyboard app's notes this way.
    pub fn tap(&self, name: &str) -> Arc<NoteInbox> {
        let mut taps = self.taps.lock().unwrap();
        if let Some((_, t)) = taps.iter().find(|(n, _)| n == name) {
            return Arc::clone(t);
        }
        let t = Arc::new(NoteInbox::default());
        taps.push((name.into(), Arc::clone(&t)));
        t
    }

    /// The slot of an instrument by name.
    pub fn instrument_index(&self, name: &str) -> Option<usize> {
        let name = crate::util::instance::rename(name);
        self.instruments.lock().unwrap().iter().position(|m| m.name == name)
    }

    pub fn inbox(&self, idx: usize) -> Option<&NoteInbox> {
        self.inboxes.get(idx).filter(|_| idx < self.instruments.lock().unwrap().len())
    }

    /// A shareable handle to slot `idx`'s inbox.
    pub fn inbox_ref(&self, idx: usize) -> NoteInboxRef {
        NoteInboxRef { inboxes: Arc::clone(&self.inboxes), idx }
    }

    /// (slot, name, owner app id) of every instrument, in slot order.
    pub fn instruments(&self) -> Vec<(usize, String, String)> {
        self.instruments.lock().unwrap().iter().enumerate().filter(|(_, m)| !m.dead).map(|(i, m)| (i, m.name.clone(), m.owner.clone())).collect()
    }

    /// The slots of the instruments owned by app `owner`.
    pub fn slots_of(&self, owner: &str) -> Vec<usize> {
        self.instruments.lock().unwrap().iter().enumerate().filter(|(_, m)| m.owner == owner).map(|(i, _)| i).collect()
    }

    /// Instrument `slot`'s settings as last published. Asking is what keeps
    /// them coming (and builds the app if nothing has opened it yet), so a
    /// source calls this every frame it is showing them.
    pub fn instrument_settings(&self, slot: usize) -> Vec<Setting> {
        let Some(port) = self.ports.get(slot) else { return Vec::new() };
        port.asked.store(now_ms(), Ordering::Relaxed);
        port.rows.lock().unwrap().clone()
    }

    /// Where each of instrument `slot`'s settings sits on its own range, as last published (same order as
    /// `instrument_settings`; may be shorter or empty for an instrument that gave no ranges).
    pub fn instrument_shapes(&self, slot: usize) -> Vec<crate::app::RowShape> {
        self.ports.get(slot).map(|p| p.shapes.lock().unwrap().clone()).unwrap_or_default()
    }

    /// Queues "step setting `index` by `delta`" for instrument `slot`.
    pub fn adjust_instrument_setting(&self, slot: usize, index: usize, delta: i32) {
        let Some(port) = self.ports.get(slot) else { return };
        port.asked.store(now_ms(), Ordering::Relaxed);
        let mut edits = port.edits.lock().unwrap();
        if edits.len() < 64 {
            edits.push((index, delta));
        }
    }

    /// Whether a source has asked for the settings of any instrument owned
    /// by `owner` lately (the runtime then keeps that app built and
    /// publishing).
    pub fn settings_wanted(&self, owner: &str) -> bool {
        let now = now_ms();
        self.slots_of(owner).into_iter().any(|i| {
            let t = self.ports[i].asked.load(Ordering::Relaxed);
            t != 0 && now.saturating_sub(t) < ASK_MS
        })
    }

    /// The runtime side: publishes instrument `slot`'s current settings.
    pub fn publish_settings(&self, slot: usize, rows: Vec<Setting>) {
        if let Some(port) = self.ports.get(slot) {
            *port.rows.lock().unwrap() = rows;
        }
    }

    /// `publish_settings` together with each row's place on its range (`App::setting_shapes`).
    pub fn publish_setting_shapes(&self, slot: usize, shapes: Vec<crate::app::RowShape>) {
        if let Some(port) = self.ports.get(slot) {
            *port.shapes.lock().unwrap() = shapes;
        }
    }

    /// The runtime side: the edits queued for instrument `slot`, oldest first.
    pub fn take_setting_edits(&self, slot: usize) -> Vec<(usize, i32)> {
        self.ports.get(slot).map(|p| std::mem::take(&mut *p.edits.lock().unwrap())).unwrap_or_default()
    }

    /// Whether any instrument owned by `owner` has notes for it.
    pub fn requested(&self, owner: &str) -> bool {
        let list = self.instruments.lock().unwrap();
        list.iter().enumerate().any(|(i, m)| m.owner == owner && self.inboxes[i].busy())
    }

    /// Declares a note output before its app exists, so routing UIs can
    /// list it. Routes start at `INTERNAL`.
    pub fn declare_source(&self, owner: &str, name: &str) {
        let name = crate::util::instance::rename_reg(name);
        let name = name.as_str();
        let owner = crate::util::instance::owner_or(owner);
        let owner = owner.as_str();
        let mut list = self.sources.lock().unwrap();
        if !list.iter().any(|s| s.name == name) {
            list.push(SourceMeta { name: name.into(), owner: owner.into(), route: Arc::new(AtomicUsize::new(INTERNAL)), fan: Arc::new(NoteFan::new()), claimed: false, has_internal: true });
        }
    }

    /// A note output for an app to send through. The route is shared with
    /// every routing UI (the app's own row, Portal's Notes page).
    pub fn register_source(&self, name: &str) -> NoteOut {
        self.register_source_routed(name, INTERNAL)
    }

    /// As `register_source`, with the route a newly made source starts on
    /// (an app with no voices of its own starts on `NONE`).
    pub fn register_source_routed(&self, name: &str, initial: usize) -> NoteOut {
        let name = crate::util::instance::rename_reg(name);
        let name = name.as_str();
        let mut list = self.sources.lock().unwrap();
        let route = match list.iter_mut().find(|s| s.name == name) {
            Some(s) => {
                if !s.claimed && initial != INTERNAL {
                    s.route.store(initial, Ordering::Relaxed);
                }
                s.claimed = true;
                s.has_internal = initial == INTERNAL;
                Arc::clone(&s.route)
            }
            None => {
                let route = Arc::new(AtomicUsize::new(initial));
                list.push(SourceMeta { name: name.into(), owner: crate::util::instance::owner().unwrap_or_default(), route: Arc::clone(&route), fan: Arc::new(NoteFan::new()), claimed: true, has_internal: initial == INTERNAL });
                route
            }
        };
        let mut out = NoteOut::new(Arc::clone(&self.inboxes), route);
        out.tap = Some(self.tap(name));
        out
    }

    /// The extra instruments note source `name` plays (see `NoteFan`).
    pub fn fan_of(&self, name: &str) -> Option<Arc<NoteFan>> {
        let name = crate::util::instance::rename(name);
        self.sources.lock().unwrap().iter().find(|s| s.name == name).map(|s| Arc::clone(&s.fan))
    }

    /// The instrument inboxes, for a sender on the audio thread that holds its own notes (`FanOut`).
    pub fn inboxes(&self) -> Arc<Vec<NoteInbox>> {
        Arc::clone(&self.inboxes)
    }

    /// (name, owner, route) of every note source.
    pub fn sources(&self) -> Vec<(String, String, Arc<AtomicUsize>)> {
        self.sources.lock().unwrap().iter().map(|s| (s.name.clone(), s.owner.clone(), Arc::clone(&s.route))).collect()
    }

    /// Step note source `index`'s route (for routing pages like Portal's).
    pub fn step_source(&self, index: usize, dir: i32) {
        let (route, owner, has_internal) = {
            let list = self.sources.lock().unwrap();
            let Some(s) = list.get(index) else { return };
            (Arc::clone(&s.route), s.owner.clone(), s.has_internal)
        };
        route.store(self.step_route(route.load(Ordering::Relaxed), dir, &owner, has_internal), Ordering::Relaxed);
    }

    /// Display name of a route.
    pub fn route_name(&self, route: usize) -> String {
        match route {
            INTERNAL => "Own sound".into(),
            NONE => "None (signal only)".into(),
            i => self.instruments.lock().unwrap().get(i).map(|m| m.name.clone()).unwrap_or_else(|| "?".into()),
        }
    }

    /// The next route from `current`, stepping through `INTERNAL` (only if
    /// the source has voices of its own), `NONE`, then every instrument
    /// except the source's own app.
    pub fn step_route(&self, current: usize, dir: i32, self_owner: &str, has_internal: bool) -> usize {
        let choices = self.route_choices(self_owner, has_internal);
        let pos = choices.iter().position(|c| *c == current).unwrap_or(0) as i32;
        choices[(pos + dir.signum()).rem_euclid(choices.len() as i32) as usize]
    }

    /// Where `current` sits in the routes `step_route` steps through, and how many there are (for the row's segments).
    pub fn route_position(&self, current: usize, self_owner: &str, has_internal: bool) -> (usize, usize) {
        let choices = self.route_choices(self_owner, has_internal);
        (choices.iter().position(|c| *c == current).unwrap_or(0), choices.len())
    }

    fn route_choices(&self, self_owner: &str, has_internal: bool) -> Vec<usize> {
        let mut choices = Vec::new();
        if has_internal {
            choices.push(INTERNAL);
        }
        choices.push(NONE);
        for (i, m) in self.instruments.lock().unwrap().iter().enumerate() {
            if !m.dead && (m.owner != self_owner || self_owner.is_empty()) {
                choices.push(i);
            }
        }
        choices
    }
}

/// Most instruments one source can play besides its route.
pub const FAN_MAX: usize = 64;

/// The instruments a source plays IN ADDITION to its route (`NOTE_NONE`-filled slots are unused). A route is one
/// instrument; the Pads node can be cabled to several (two copies of Plaits, a MIDI Out) and plays them all.
/// The UI edits it, the audio thread (`FanOut`) reads it: plain atomics.
pub struct NoteFan {
    slots: [AtomicUsize; FAN_MAX],
}

impl Default for NoteFan {
    fn default() -> Self {
        Self::new()
    }
}

impl NoteFan {
    pub fn new() -> Self {
        Self { slots: std::array::from_fn(|_| AtomicUsize::new(NONE)) }
    }
    /// Adds instrument `slot`. False when there is no room (it is already there: true).
    pub fn add(&self, slot: usize) -> bool {
        if self.has(slot) {
            return true;
        }
        for s in &self.slots {
            if s.compare_exchange(NONE, slot, Ordering::AcqRel, Ordering::Acquire).is_ok() {
                return true;
            }
        }
        false
    }
    pub fn remove(&self, slot: usize) {
        for s in &self.slots {
            let _ = s.compare_exchange(slot, NONE, Ordering::AcqRel, Ordering::Acquire);
        }
    }
    pub fn clear(&self) {
        for s in &self.slots {
            s.store(NONE, Ordering::Release);
        }
    }
    pub fn has(&self, slot: usize) -> bool {
        self.slots.iter().any(|s| s.load(Ordering::Acquire) == slot)
    }
    pub fn slots(&self) -> Vec<usize> {
        self.slots.iter().map(|s| s.load(Ordering::Acquire)).filter(|s| *s != NONE).collect()
    }
}

/// The audio-thread end of a `NoteFan`: given the notes a source holds now (velocity per note, 0 = off), keeps
/// every fan instrument's inbox in step (note-on when one appears, note-off when it goes, everything released
/// when a slot is removed or changed). Fixed arrays made up front: no lock, no allocation.
pub struct FanOut {
    inboxes: Arc<Vec<NoteInbox>>,
    fan: Arc<NoteFan>,
    held: Box<[[u8; 128]; FAN_MAX]>,
    on: [usize; FAN_MAX],
}

impl FanOut {
    pub fn new(inboxes: Arc<Vec<NoteInbox>>, fan: Arc<NoteFan>) -> Self {
        Self { inboxes, fan, held: Box::new([[0; 128]; FAN_MAX]), on: [NONE; FAN_MAX] }
    }
    pub fn sync(&mut self, vel: &[u8; 128]) {
        for e in 0..FAN_MAX {
            let want = self.fan.slots[e].load(Ordering::Acquire);
            if want != self.on[e] {
                // The slot changed: let go of what the old instrument holds.
                if let Some(inbox) = self.inboxes.get(self.on[e]) {
                    for n in 0..128 {
                        if self.held[e][n] > 0 {
                            inbox.note_off(n as u8);
                        }
                    }
                }
                self.held[e] = [0; 128];
                self.on[e] = want;
            }
            let Some(inbox) = self.inboxes.get(want) else { continue };
            for n in 0..128 {
                let (cur, now) = (self.held[e][n], vel[n]);
                if now > 0 && cur == 0 {
                    inbox.note_on(n as u8, now);
                    self.held[e][n] = now;
                } else if now == 0 && cur > 0 {
                    inbox.note_off(n as u8);
                    self.held[e][n] = 0;
                }
            }
        }
    }
}

/// The UI side of a note source: what its "Plays" row shows and steps.
/// Made together with the `NoteOut` the source's audio thread sends on.
pub struct NoteRoute {
    bus: Option<Arc<NoteBus>>,
    route: Arc<AtomicUsize>,
    owner: String,
    has_internal: bool,
}

#[allow(dead_code)] // each source uses what it needs
impl NoteRoute {
    /// A route named `name` for app `owner`. `has_internal`: the app has
    /// voices of its own (else it starts on `NONE`). With no bus (a
    /// preview binary) the source just plays itself.
    pub fn new(bus: Option<Arc<NoteBus>>, name: &str, owner: &str, has_internal: bool) -> (Self, NoteOut) {
        let initial = if has_internal { INTERNAL } else { NONE };
        let out = match bus.as_ref() {
            Some(b) => b.register_source_routed(name, initial),
            None => {
                let o = NoteOut::detached();
                o.set_route(initial);
                o
            }
        };
        (Self { bus, route: out.route_handle(), owner: owner.into(), has_internal }, out)
    }

    pub fn route(&self) -> usize {
        self.route.load(Ordering::Relaxed)
    }

    pub fn label(&self) -> String {
        match &self.bus {
            Some(b) => b.route_name(self.route()),
            None => if self.has_internal { "Own sound".into() } else { "None (signal only)".into() },
        }
    }

    pub fn step(&self, dir: i32) {
        if let Some(b) = &self.bus {
            self.route.store(b.step_route(self.route(), dir, &self.owner, self.has_internal), Ordering::Relaxed);
        }
    }

    pub fn reset(&self) {
        self.route.store(if self.has_internal { INTERNAL } else { NONE }, Ordering::Relaxed);
    }

    /// Points the route at the instrument (or "Own sound" / "None") called `label`, as `label()` reads it, by stepping
    /// through the routes once round. False, with the route left where it was, when nothing has that name (say, the
    /// instrument is not installed here).
    pub fn set_by_label(&self, label: &str) -> bool {
        let start = self.route();
        for _ in 0..=MAX_INSTRUMENTS + 2 {
            if self.label() == label {
                return true;
            }
            self.step(1);
        }
        self.route.store(start, Ordering::Relaxed);
        false
    }

    /// Points the route at `route` as it was read from another source's `route()`
    /// (for "set every shape the same").
    pub fn set(&self, route: usize) {
        self.route.store(route, Ordering::Relaxed);
    }

    /// Sends somewhere other than its own voices.
    pub fn external(&self) -> bool {
        self.route() < MAX_INSTRUMENTS
    }

    /// The settings of the instrument this source plays, for listing right
    /// below its "Plays" row. Empty when it plays its own voices, nothing,
    /// or an instrument that has not published any yet.
    pub fn settings(&self) -> Vec<Setting> {
        match (&self.bus, self.route()) {
            (Some(b), r) if r < MAX_INSTRUMENTS => b.instrument_settings(r),
            _ => Vec::new(),
        }
    }

    /// Where each of `settings()` sits on its range (same order; empty when the instrument gave none), so
    /// the rows listed under "Plays" get the same bars as the instrument's own menu.
    pub fn shapes(&self) -> Vec<crate::app::RowShape> {
        match (&self.bus, self.route()) {
            (Some(b), r) if r < MAX_INSTRUMENTS => b.instrument_shapes(r),
            _ => Vec::new(),
        }
    }

    /// `shapes()` with the row label each setting is listed under ("  Cutoff"), in the order listed.
    pub fn labelled_shapes(&self) -> Vec<(String, crate::app::RowShape)> {
        let shapes = self.shapes();
        // The "Plays" row itself is a pick from the routes `step` goes through (a row that is not listed is skipped by the readers).
        let plays = self.bus.as_ref().map(|b| {
            let (at, of) = b.route_position(self.route(), &self.owner, self.has_internal);
            ("Plays".to_string(), crate::app::RowShape::choice(at, of))
        });
        plays.into_iter().chain(self.settings().into_iter().zip(shapes).map(|(s, shape)| (format!("  {}", s.label), shape))).collect()
    }

    /// Steps setting `index` of `settings()` by `delta`.
    pub fn adjust(&self, index: usize, delta: i32) {
        if let (Some(b), r) = (&self.bus, self.route()) {
            if r < MAX_INSTRUMENTS {
                b.adjust_instrument_setting(r, index, delta);
            }
        }
    }
}

/// A shareable handle to one inbox (devices and apps that read their own).
pub struct NoteInboxRef {
    inboxes: Arc<Vec<NoteInbox>>,
    idx: usize,
}

impl std::ops::Deref for NoteInboxRef {
    type Target = NoteInbox;
    fn deref(&self) -> &NoteInbox {
        &self.inboxes[self.idx]
    }
}

/// A source's sending end. Lock- and allocation-free, for the audio thread.
/// Tracks what it holds so a route change (or `all_off`) releases exactly
/// its own notes, and can time note-offs for one-shot triggers.
pub struct NoteOut {
    inboxes: Arc<Vec<NoteInbox>>,
    route: Arc<AtomicUsize>,
    /// Holds per note on `held_on`.
    held: [u8; 128],
    held_on: usize,
    /// Samples left before an automatic note-off, per note (0 = none).
    timers: [u32; 128],
    /// Mirror of what this output holds, for `NoteBus::tap`, and its holds.
    tap: Option<Arc<NoteInbox>>,
    tap_held: [u8; 128],
}

#[allow(dead_code)] // each source uses what it needs
impl NoteOut {
    fn new(inboxes: Arc<Vec<NoteInbox>>, route: Arc<AtomicUsize>) -> Self {
        let held_on = route.load(Ordering::Relaxed);
        Self { inboxes, route, held: [0; 128], held_on, timers: [0; 128], tap: None, tap_held: [0; 128] }
    }

    /// A detached output that goes nowhere (tests, previews).
    pub fn detached() -> Self {
        Self::new(Arc::new(Vec::new()), Arc::new(AtomicUsize::new(INTERNAL)))
    }

    pub fn route(&self) -> usize {
        self.route.load(Ordering::Relaxed)
    }

    pub fn route_handle(&self) -> Arc<AtomicUsize> {
        Arc::clone(&self.route)
    }

    pub fn set_route(&self, route: usize) {
        self.route.store(route, Ordering::Relaxed);
    }

    /// The app should sound its own voices.
    pub fn internal(&self) -> bool {
        self.route() == INTERNAL
    }

    /// Notes go to another app.
    pub fn external(&self) -> bool {
        self.route() < MAX_INSTRUMENTS
    }

    /// Releases everything if the route moved since the last call.
    fn follow_route(&mut self) {
        let r = self.route();
        if r != self.held_on {
            self.all_off();
            self.held_on = r;
        }
    }

    fn inbox(&self) -> Option<&NoteInbox> {
        self.inboxes.get(self.held_on)
    }

    pub fn note_on(&mut self, note: u8, velocity: u8) {
        self.follow_route();
        let n = note.min(127) as usize;
        if let Some(tap) = self.tap.as_ref() {
            tap.note_on(n as u8, velocity);
            self.tap_held[n] = self.tap_held[n].saturating_add(1);
        }
        if let Some(inbox) = self.inboxes.get(self.held_on) {
            inbox.note_on(n as u8, velocity);
            self.held[n] = self.held[n].saturating_add(1);
        }
    }

    pub fn note_off(&mut self, note: u8) {
        self.follow_route();
        let n = note.min(127) as usize;
        if self.tap_held[n] > 0 {
            if let Some(tap) = self.tap.as_ref() {
                tap.note_off(n as u8);
            }
            self.tap_held[n] -= 1;
        }
        if self.held[n] > 0 {
            if let Some(inbox) = self.inbox() {
                inbox.note_off(n as u8);
            }
            self.held[n] -= 1;
        }
    }

    /// A note that ends by itself after `gate_samples` (for sources that
    /// only make triggers). Re-triggering restarts it.
    pub fn trigger(&mut self, note: u8, velocity: u8, gate_samples: u32) {
        let n = note.min(127) as usize;
        if self.timers[n] > 0 {
            self.note_off(n as u8);
        }
        self.note_on(n as u8, velocity);
        self.timers[n] = gate_samples.max(1);
    }

    /// Advance trigger gates by `samples` (call once per audio block).
    pub fn advance(&mut self, samples: u32) {
        self.follow_route();
        for n in 0..128 {
            let t = self.timers[n];
            if t > 0 {
                if t <= samples {
                    self.timers[n] = 0;
                    self.note_off(n as u8);
                } else {
                    self.timers[n] = t - samples;
                }
            }
        }
    }

    /// Release every note this output holds.
    pub fn all_off(&mut self) {
        let target = self.held_on;
        for n in 0..128 {
            while self.held[n] > 0 {
                if let Some(inbox) = self.inboxes.get(target) {
                    inbox.note_off(n as u8);
                }
                self.held[n] -= 1;
            }
            self.timers[n] = 0;
            while self.tap_held[n] > 0 {
                if let Some(tap) = self.tap.as_ref() {
                    tap.note_off(n as u8);
                }
                self.tap_held[n] -= 1;
            }
        }
    }

    /// Whether it holds anything right now.
    pub fn holding(&self) -> bool {
        self.held.iter().any(|h| *h > 0)
    }

    /// A note that ends by itself, shown ONLY on the tap (`NoteBus::tap`): no instrument gets it. For an
    /// app that plays a note on its own voices but still has to tell the CV outputs (`NoteCv`) about it.
    /// `advance` ends it, like `trigger`.
    pub fn mirror_trigger(&mut self, note: u8, velocity: u8, gate_samples: u32) {
        let n = note.min(127) as usize;
        let Some(tap) = self.tap.clone() else { return };
        if self.timers[n] > 0 {
            self.note_off(n as u8);
        }
        tap.note_on(n as u8, velocity);
        self.tap_held[n] = self.tap_held[n].saturating_add(1);
        self.timers[n] = gate_samples.max(1);
    }

    /// `mirror_trigger` for a note held until `note_off` (a key held on the app's own voices).
    pub fn mirror_on(&mut self, note: u8, velocity: u8) {
        let n = note.min(127) as usize;
        if let Some(tap) = self.tap.as_ref() {
            tap.note_on(n as u8, velocity);
            self.tap_held[n] = self.tap_held[n].saturating_add(1);
        }
    }

    /// The tap this output feeds (what `NoteCv` follows).
    pub fn tap_handle(&self) -> Option<Arc<NoteInbox>> {
        self.tap.clone()
    }
}

/// `V/Oct Out`, `Gate Out` and `Trig Out` for an app that makes notes: the same three signals a
/// Eurorack keyboard or sequencer has, on the ModBus, so the notes an app plays can also drive a
/// V/Oct input, an ADSR's gate or a trigger input with cables. They follow the notes the app sends
/// (its `NoteOut`'s tap), whether it plays them on its own voices, sends them to an instrument or to
/// nowhere. Mono, last note wins: V/Oct holds the last pitch (0 = middle C, 1.0 = 60 semitones, the
/// same as `ModuleJacks` and Pads), Gate is high while any note is held, Trig is a 15 ms pulse on a
/// fresh gate edge. Written once per audio block with atomics only.
pub const CV_OUT_NAMES: [&str; 3] = ["V/Oct Out", "Gate Out", "Trig Out"];
const CV_TRIG_SECONDS: f32 = 0.015;

/// What the constructor declares (so the outputs are on the map before the app has ever run).
#[derive(Clone)]
pub struct NoteCvPlan {
    modbus: Arc<crate::modbus::ModBus>,
    src: [usize; 3],
}

impl NoteCvPlan {
    /// Declares `"{app}: V/Oct Out"`, `"Gate Out"`, `"Trig Out"` for installed app `owner`.
    pub fn declare(modbus: &Arc<crate::modbus::ModBus>, owner: &str, app: &str) -> NoteCvPlan {
        let src = std::array::from_fn(|i| modbus.declare_source(owner, &format!("{app}: {}", CV_OUT_NAMES[i])).unwrap_or(usize::MAX));
        NoteCvPlan { modbus: Arc::clone(modbus), src }
    }

    /// The audio-thread half, following these note outputs' taps. `None` when there is nothing to follow.
    pub fn follow(&self, taps: Vec<Option<Arc<NoteInbox>>>) -> Option<NoteCv> {
        let taps: Vec<_> = taps.into_iter().flatten().map(|t| (t, NoteView::default())).collect();
        (!taps.is_empty()).then(|| NoteCv { modbus: Arc::clone(&self.modbus), src: self.src, taps, stamp: [0; 128], prev: [false; 128], clock: 0, last: 60, gate_prev: false, trig_blocks: 0 })
    }
}

pub struct NoteCv {
    modbus: Arc<crate::modbus::ModBus>,
    src: [usize; 3],
    taps: Vec<(Arc<NoteInbox>, NoteView)>,
    stamp: [u32; 128],
    prev: [bool; 128],
    clock: u32,
    last: u8,
    gate_prev: bool,
    trig_blocks: u32,
}

impl NoteCv {
    /// Once per audio block of `frames` at `rate`.
    pub fn process(&mut self, frames: usize, rate: f32) {
        let dt = frames.max(1) as f32 / rate.max(1.0);
        let mut held = [false; 128];
        for (inbox, view) in self.taps.iter_mut() {
            inbox.poll(view);
            for (h, k) in held.iter_mut().zip(view.keys.iter()) {
                *h |= *k > 0;
            }
        }
        // Last note priority: the newest held note wins, releasing it falls back to the newest still held.
        let mut newest: Option<usize> = None;
        let mut any = false;
        for n in 0..128 {
            if held[n] {
                any = true;
                if !self.prev[n] {
                    self.clock += 1;
                    self.stamp[n] = self.clock;
                }
                if newest.is_none_or(|m| self.stamp[n] > self.stamp[m]) {
                    newest = Some(n);
                }
            }
            self.prev[n] = held[n];
        }
        if let Some(n) = newest {
            self.last = n as u8;
        }
        if any && !self.gate_prev {
            self.trig_blocks = ((CV_TRIG_SECONDS / dt).ceil() as u32).max(2);
        }
        self.gate_prev = any;
        let trig = self.trig_blocks > 0;
        self.trig_blocks = self.trig_blocks.saturating_sub(1);
        let on = |b: bool| if b { 1.0 } else { 0.0 };
        self.modbus.set_source(self.src[0], (self.last as f32 - 60.0) / crate::modbus::VOCT_SEMITONES_PER_UNIT);
        self.modbus.set_source(self.src[1], on(any));
        self.modbus.set_source(self.src[2], on(trig));
    }
}

impl Drop for NoteOut {
    fn drop(&mut self) {
        self.all_off();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_source_plays_a_declared_instrument_and_releases_on_reroute() {
        let bus = NoteBus::new();
        let a = bus.declare_instrument("voltage", "Voltage").unwrap();
        let b = bus.declare_instrument("plaits", "Plaits").unwrap();
        let mut out = bus.register_source("Anemone");
        assert!(out.internal(), "sources start on their own sound");
        out.set_route(a);
        out.note_on(60, 100);
        let mut view = NoteView::default();
        bus.inbox(a).unwrap().poll(&mut view);
        assert_eq!(view.keys[60], 100);
        assert!(bus.requested("voltage"));
        assert!(!bus.requested("plaits"));
        // re-route: the held note is released on the old instrument
        out.set_route(b);
        out.note_on(64, 90);
        bus.inbox(a).unwrap().poll(&mut view);
        assert_eq!(view.keys[60], 0, "nothing left hanging on Voltage");
        assert!(bus.inbox(b).unwrap().any_held());
    }

    #[test]
    fn a_note_shorter_than_a_poll_still_sounds_for_one_poll() {
        let bus = NoteBus::new();
        let a = bus.declare_instrument("x", "X").unwrap();
        let mut out = bus.register_source("S");
        out.set_route(a);
        out.note_on(48, 80);
        out.note_off(48);
        let mut view = NoteView::default();
        bus.inbox(a).unwrap().poll(&mut view);
        assert_eq!(view.keys[48], 80, "the strike is seen");
        bus.inbox(a).unwrap().poll(&mut view);
        assert_eq!(view.keys[48], 0, "and released on the next poll");
    }

    #[test]
    fn triggers_end_by_themselves_and_two_holders_share_a_note() {
        let bus = NoteBus::new();
        let a = bus.declare_instrument("x", "X").unwrap();
        let mut s1 = bus.register_source("S1");
        let mut s2 = bus.register_source("S2");
        s1.set_route(a);
        s2.set_route(a);
        s1.trigger(60, 100, 480);
        s2.note_on(60, 100);
        s1.advance(512);
        assert!(bus.inbox(a).unwrap().any_held(), "S2 still holds it");
        s2.note_off(60);
        assert!(!bus.inbox(a).unwrap().any_held());
    }

    #[test]
    fn route_choices_skip_the_sources_own_app_and_offer_none() {
        let bus = NoteBus::new();
        bus.declare_instrument("bloom", "Anemone");
        let v = bus.declare_instrument("voltage", "Voltage").unwrap();
        let r = bus.step_route(INTERNAL, 1, "bloom", true);
        assert_eq!(r, NONE);
        assert_eq!(bus.step_route(r, 1, "bloom", true), v, "Anemone's own instrument is skipped");
        assert_eq!(bus.step_route(v, 1, "bloom", true), INTERNAL, "wraps around");
        assert_eq!(bus.route_name(NONE), "None (signal only)");
    }
}
