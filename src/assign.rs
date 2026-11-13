//! ASSIGN: which expression source pushes which parameter, by how much, and how.
//!
//! One routing model for the whole device. The stick, the two depth sensors, a keyboard's mod wheel and
//! aftertouch and the pads' pressure are *sources*; every app's own parameters (with their real labels and live
//! values) are *targets*. A source can push up to `MAX_SLOTS` targets, each with its own signed amount
//! (-100..+100 %, negative inverts), a curve (linear, expo, soft) and a mode (spring: the target returns to its
//! own setting when the source lets go; latch: it stays where the source left it).
//!
//! The model is pure data (`Table`) plus a small engine (`Engine`) that applies it to anything that can say
//! what its controls are (`PlayHost`): the play kit's apps use it directly, every other app is wrapped by
//! `assign_menu::MenuHost` (its menu rows), and Plaits maps its own expression settings onto the same sheet.
//!
//! Rules kept from the play kit: a push is an *offset* on the control's own setting (never overwrites it, letting
//! go returns exactly to it), and a stepped control (a mode, a preset, a switch) is never pushed.
//!
//! Persistence: `saves/<app>/routes.json`. The old format (`stick_x`, `stick_y`, `hand_l`, `hand_r`, `pressure`:
//! a control index or null) still loads, and is still written alongside the new `assign` block so an older build
//! keeps reading the primary routes.

#![allow(dead_code)]

use super::play_kit::{PlayHost, Routes, HAND_FLOOR};
use std::path::PathBuf;

/// Targets one source can push at once.
pub const MAX_SLOTS: usize = 3;
pub const N_SOURCES: usize = 8;
/// A source must leave rest by more than this to count as "moving" (for latch).
const REST: f32 = 1e-6;
/// How far a control must move (0..1) while learning to count as "touched".
const LEARN_MOVE: f32 = 0.02;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Source {
    StickX,
    StickY,
    StickClick,
    HandL,
    HandR,
    ModWheel,
    Aftertouch,
    Pressure,
}

pub const SOURCES: [Source; N_SOURCES] =
    [Source::StickX, Source::StickY, Source::StickClick, Source::HandL, Source::HandR, Source::ModWheel, Source::Aftertouch, Source::Pressure];

impl Source {
    pub fn index(self) -> usize {
        SOURCES.iter().position(|s| *s == self).unwrap_or(0)
    }
    pub fn from_index(i: usize) -> Option<Source> {
        SOURCES.get(i).copied()
    }
    pub fn name(self) -> &'static str {
        match self {
            Source::StickX => "Stick X",
            Source::StickY => "Stick Y",
            Source::StickClick => "Stick click",
            Source::HandL => "Left hand",
            Source::HandR => "Right hand",
            Source::ModWheel => "Mod wheel",
            Source::Aftertouch => "Aftertouch",
            Source::Pressure => "Pad pressure",
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Source::StickX => "stick_x",
            Source::StickY => "stick_y",
            Source::StickClick => "stick_click",
            Source::HandL => "hand_l",
            Source::HandR => "hand_r",
            Source::ModWheel => "mod_wheel",
            Source::Aftertouch => "aftertouch",
            Source::Pressure => "pressure",
        }
    }
    /// Stick axes swing both ways from the middle; everything else rises from 0.
    pub fn bipolar(self) -> bool {
        matches!(self, Source::StickX | Source::StickY)
    }
    /// What a new assignment starts at (the play kit's long-standing spans: stick 50 %, hands and pressure 60 %).
    pub fn default_amount(self) -> f32 {
        match self {
            Source::StickX | Source::StickY | Source::ModWheel | Source::Aftertouch => 0.5,
            Source::HandL | Source::HandR | Source::Pressure => 0.6,
            Source::StickClick => 0.5,
        }
    }
    /// A source nobody has set follows another one (a keyboard's wheel drives what Stick Y drives).
    pub fn follows(self) -> Option<Source> {
        match self {
            Source::ModWheel => Some(Source::StickY),
            Source::Aftertouch => Some(Source::StickX),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Curve {
    Linear,
    /// Slow start, fast end (v squared).
    Expo,
    /// Fast start, slow end (square root).
    Soft,
}

impl Curve {
    pub fn apply(self, v: f32) -> f32 {
        match self {
            Curve::Linear => v,
            Curve::Expo => (v.abs().min(1.0) * v.abs().min(1.0)).copysign(v),
            Curve::Soft => v.abs().min(1.0).sqrt().copysign(v),
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Curve::Linear => "Linear",
            Curve::Expo => "Expo",
            Curve::Soft => "Soft",
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Curve::Linear => "linear",
            Curve::Expo => "expo",
            Curve::Soft => "soft",
        }
    }
    pub fn from_key(k: &str) -> Curve {
        match k {
            "expo" => Curve::Expo,
            "soft" => Curve::Soft,
            _ => Curve::Linear,
        }
    }
    pub fn from_index(i: u8) -> Curve {
        [Curve::Linear, Curve::Expo, Curve::Soft][(i as usize).min(2)]
    }
    pub fn index(self) -> u8 {
        match self {
            Curve::Linear => 0,
            Curve::Expo => 1,
            Curve::Soft => 2,
        }
    }
    pub fn next(self) -> Curve {
        Curve::from_index((self.index() + 1) % 3)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    /// The target returns to its own setting when the source lets go.
    Spring,
    /// The target stays where the source left it; the next push starts from there.
    Latch,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Mode::Spring => "Spring",
            Mode::Latch => "Latch",
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Mode::Spring => "spring",
            Mode::Latch => "latch",
        }
    }
    pub fn from_key(k: &str) -> Mode {
        if k == "latch" { Mode::Latch } else { Mode::Spring }
    }
}

/// One source pushing one target.
#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    /// Index into the app's control list.
    pub target: usize,
    /// The control's label when it was assigned: how a saved assignment finds its control again if the list changed.
    pub label: String,
    /// Fraction of the control's range at full source travel; negative inverts.
    pub amount: f32,
    pub curve: Curve,
    pub mode: Mode,
    /// The saved control is no longer in the app's list: the slot is kept but pushes nothing.
    pub stale: bool,
}

impl Slot {
    pub fn new(target: usize, source: Source) -> Slot {
        Slot { target, label: String::new(), amount: source.default_amount(), curve: Curve::Linear, mode: Mode::Spring, stale: false }
    }
    pub fn pct(&self) -> i32 {
        (self.amount * 100.0).round() as i32
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    pub slots: [Vec<Slot>; N_SOURCES],
    /// False for a source the player has never set: Mod wheel and Aftertouch then follow the stick, Stick click
    /// keeps the pushed sound. True once it has slots of its own, or was cleared on purpose.
    pub explicit: [bool; N_SOURCES],
}

impl Table {
    /// The table an app's own `Routes` (and suggested pressure route) describe: what the play kit always did.
    pub fn from_routes(r: Routes, pressure: Option<usize>) -> Table {
        let mut t = Table::default();
        for (s, c) in [(Source::StickX, r.stick_x), (Source::StickY, r.stick_y), (Source::HandL, r.hand_l), (Source::HandR, r.hand_r), (Source::Pressure, pressure)] {
            t.explicit[s.index()] = true;
            if let Some(c) = c {
                t.slots[s.index()].push(Slot::new(c, s));
            }
        }
        t
    }
    pub fn primary(&self, s: Source) -> Option<usize> {
        self.slots[s.index()].iter().find(|x| !x.stale).map(|x| x.target)
    }
    /// The legacy four routes.
    pub fn routes(&self) -> Routes {
        Routes { stick_x: self.primary(Source::StickX), stick_y: self.primary(Source::StickY), hand_l: self.primary(Source::HandL), hand_r: self.primary(Source::HandR) }
    }
    pub fn count(&self) -> usize {
        self.slots.iter().map(|s| s.len()).sum()
    }
    /// The slots that actually drive a source: its own, or (when never set) the ones it follows.
    pub fn effective(&self, s: Source) -> &[Slot] {
        let i = s.index();
        match s.follows() {
            Some(f) if !self.explicit[i] && self.slots[i].is_empty() => &self.slots[f.index()],
            _ => &self.slots[i],
        }
    }
    pub fn click_toggles(&self) -> bool {
        self.slots[Source::StickClick.index()].iter().any(|s| !s.stale)
    }
    /// Does any source that needs the stick, the hands or the pads (rather than a wheel) have a target?
    pub fn wants_surface(&self) -> bool {
        self.slots.iter().any(|v| v.iter().any(|s| !s.stale))
    }
}

// ------------------------------------------------------------------------------------------------ persistence

#[derive(serde::Serialize, serde::Deserialize, Default)]
struct SavedSlot {
    target: String,
    index: usize,
    /// Percent, -100..100.
    amount: f32,
    #[serde(default)]
    curve: String,
    #[serde(default)]
    mode: String,
}

#[derive(serde::Serialize, serde::Deserialize, Default)]
struct SavedSource {
    #[serde(default)]
    explicit: bool,
    #[serde(default)]
    slots: Vec<SavedSlot>,
}

#[derive(serde::Serialize, serde::Deserialize, Default)]
struct SavedAssign {
    version: u32,
    sources: std::collections::BTreeMap<String, SavedSource>,
}

/// `routes.json`: the legacy keys (an index or null) and, beside them, the full table.
#[derive(serde::Serialize, serde::Deserialize, Default)]
pub struct SavedFile {
    #[serde(default)]
    stick_x: Option<usize>,
    #[serde(default)]
    stick_y: Option<usize>,
    #[serde(default)]
    hand_l: Option<usize>,
    #[serde(default)]
    hand_r: Option<usize>,
    #[serde(default)]
    pressure: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    assign: Option<SavedAssign>,
}

impl SavedFile {
    pub fn parse(text: &str) -> Option<SavedFile> {
        serde_json::from_str(text).ok()
    }
    /// The table this file describes. `defaults` supplies what a legacy file does not say (the sources it never had).
    pub fn table(&self) -> Table {
        let mut t = Table::default();
        match &self.assign {
            Some(a) => {
                for s in SOURCES {
                    let Some(src) = a.sources.get(s.key()) else { continue };
                    t.explicit[s.index()] = src.explicit;
                    for sl in src.slots.iter().take(MAX_SLOTS) {
                        t.slots[s.index()].push(Slot {
                            target: sl.index,
                            label: sl.target.clone(),
                            amount: (sl.amount / 100.0).clamp(-1.0, 1.0),
                            curve: Curve::from_key(&sl.curve),
                            mode: Mode::from_key(&sl.mode),
                            stale: false,
                        });
                    }
                }
            }
            None => {
                t = Table::from_routes(
                    Routes { stick_x: self.stick_x, stick_y: self.stick_y, hand_l: self.hand_l, hand_r: self.hand_r },
                    self.pressure,
                );
            }
        }
        t
    }
    pub fn of(t: &Table) -> SavedFile {
        let mut a = SavedAssign { version: 1, sources: Default::default() };
        for s in SOURCES {
            let i = s.index();
            if t.slots[i].is_empty() && !t.explicit[i] {
                continue;
            }
            a.sources.insert(
                s.key().to_string(),
                SavedSource {
                    explicit: t.explicit[i],
                    slots: t.slots[i]
                        .iter()
                        .map(|x| SavedSlot { target: x.label.clone(), index: x.target, amount: x.amount * 100.0, curve: x.curve.key().into(), mode: x.mode.key().into() })
                        .collect(),
                },
            );
        }
        SavedFile {
            stick_x: t.primary(Source::StickX),
            stick_y: t.primary(Source::StickY),
            hand_l: t.primary(Source::HandL),
            hand_r: t.primary(Source::HandR),
            pressure: t.primary(Source::Pressure),
            assign: Some(a),
        }
    }
}

// ------------------------------------------------------------------------------------------------ commands

/// What the sheet asks an app's router to do. Small and `Copy` so it can ride on `Input`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cmd {
    /// Point slot `slot` of `src` at control `control` (a slot one past the end adds a new one).
    Target { src: u8, slot: u8, control: u16 },
    Remove { src: u8, slot: u8 },
    ClearSource { src: u8 },
    /// Absolute amount in percent.
    Amount { src: u8, slot: u8, pct: i16 },
    AmountStep { src: u8, slot: u8, delta: i16 },
    CycleCurve { src: u8, slot: u8 },
    ToggleMode { src: u8, slot: u8 },
    /// Learn: the next control the player touches or turns goes into this slot (one past the end adds).
    Learn { src: u8, slot: u8 },
    CancelLearn,
    /// Back to the app's own routing.
    ResetDefaults,
    /// Every source cleared.
    ClearAll,
}

/// How an app takes part in ASSIGN.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Routing {
    /// Built on the play kit: its dials are the targets.
    Kit,
    /// Routes its own expression (Plaits), mapped onto the same sheet.
    Own,
    /// The generic path: its menu rows are the targets.
    Menu,
    /// Not routable, and why.
    Excluded(&'static str),
    /// Not asked yet (the app has not been built).
    Unknown,
}

// ------------------------------------------------------------------------------------------------ the view

#[derive(Clone, Debug, Default)]
pub struct SlotView {
    pub label: String,
    pub value: String,
    pub norm: f32,
    pub pct: i32,
    pub curve: &'static str,
    pub mode: &'static str,
    pub stale: bool,
}

#[derive(Clone, Debug, Default)]
pub struct SourceView {
    pub name: &'static str,
    /// 0..1 position of the source right now (a stick axis is centred at 0.5).
    pub position: f32,
    pub bipolar: bool,
    /// What the source does when it has no slot.
    pub note: String,
    pub slots: Vec<SlotView>,
    pub can_add: bool,
}

#[derive(Clone, Debug, Default)]
pub struct TargetView {
    pub label: String,
    pub value: String,
    pub norm: f32,
    /// False for a choice or a switch: nothing can push it.
    pub pushable: bool,
}

#[derive(Clone, Debug, Default)]
pub struct AssignView {
    pub app: String,
    pub sources: Vec<SourceView>,
    pub targets: Vec<TargetView>,
    /// The (source, slot) waiting for the player to touch a control.
    pub learning: Option<(usize, usize)>,
    /// The routing is the app's own, untouched.
    pub is_default: bool,
    pub status: String,
    /// Latch is not available (Plaits renders its expression itself and only springs).
    pub spring_only: bool,
}

// ------------------------------------------------------------------------------------------------ the engine

/// One frame of the sources, gathered by whoever owns the input.
#[derive(Clone, Copy, Debug, Default)]
pub struct Frame {
    pub stick: [f32; 2],
    pub click: bool,
    pub hands: [f32; 2],
    pub mod_wheel: f32,
    pub aftertouch: f32,
    /// The firmest pad being played (0 when the pads on show do not play).
    pub pressure: f32,
    /// The stick is setting a dial directly (L1 held): it does not also push.
    pub setting: bool,
    /// A control the player picked this frame (tapped its pad, moved the menu cursor onto it).
    pub touched: Option<usize>,
}

pub struct Engine {
    pub table: Table,
    defaults: Table,
    applied: Vec<f32>,
    /// A control's own setting while a source holds it elsewhere: (base, what we wrote), so letting go restores the
    /// base bit for bit if nobody else moved the control meanwhile.
    base_mem: Vec<Option<(f32, f32)>>,
    throw_orig: Vec<Option<f32>>,
    stick_kept: bool,
    last: [[f32; MAX_SLOTS]; N_SOURCES],
    click_on: bool,
    learn: Option<(usize, usize)>,
    learn_base: Vec<f32>,
    values: [f32; N_SOURCES],
    path: Option<PathBuf>,
    /// A saved set was found, so an app's suggested defaults do not apply.
    pub loaded: bool,
    synced: bool,
    status: String,
    status_new: bool,
}

impl Default for Engine {
    fn default() -> Self {
        Engine::new(Table::default(), None)
    }
}

impl Engine {
    /// `defaults`: the app's own routing. `path`: where `routes.json` lives (None = in memory only).
    pub fn new(defaults: Table, path: Option<PathBuf>) -> Engine {
        let mut table = defaults.clone();
        let mut loaded = false;
        if let Some(f) = path.as_ref().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| SavedFile::parse(&t)) {
            table = f.table();
            loaded = true;
        }
        Engine {
            table,
            defaults,
            applied: Vec::new(),
            base_mem: Vec::new(),
            throw_orig: Vec::new(),
            stick_kept: false,
            last: Default::default(),
            click_on: false,
            learn: None,
            learn_base: Vec::new(),
            values: [0.0; N_SOURCES],
            path,
            loaded,
            synced: false,
            status: String::new(),
            status_new: false,
        }
    }

    pub fn set_path(&mut self, path: Option<PathBuf>) {
        self.path = path;
    }

    /// A message the engine wants shown (taken once).
    pub fn take_status(&mut self) -> Option<String> {
        if self.status_new {
            self.status_new = false;
            Some(self.status.clone())
        } else {
            None
        }
    }
    fn say(&mut self, msg: impl Into<String>) {
        self.status = msg.into();
        self.status_new = true;
    }

    pub fn is_default(&self) -> bool {
        self.table == self.defaults
    }
    /// Something is still pushed (or held) and needs a frame to be put back.
    pub fn busy(&self) -> bool {
        self.click_on || self.applied.iter().any(|a| *a != 0.0) || self.throw_orig.iter().any(|t| t.is_some()) || self.last.iter().flatten().any(|v| *v != 0.0)
    }
    pub fn learning(&self) -> bool {
        self.learn.is_some()
    }
    pub fn defaults(&self) -> &Table {
        &self.defaults
    }
    pub fn values(&self) -> [f32; N_SOURCES] {
        self.values
    }

    /// An app's suggestion for what pad pressure should push, used only until the player (or a saved set) says otherwise.
    pub fn suggest_pressure(&mut self, control: usize) {
        let i = Source::Pressure.index();
        if !self.loaded && self.table.slots[i].is_empty() {
            self.table.slots[i].push(Slot::new(control, Source::Pressure));
            self.defaults.slots[i] = self.table.slots[i].clone();
        }
    }

    // --- bookkeeping ---------------------------------------------------------------------------------------

    fn ensure(&mut self, n: usize) {
        self.applied.resize(n, 0.0);
        self.throw_orig.resize(n, None);
        self.base_mem.resize(n, None);
    }

    /// Fills in labels and re-finds controls whose index no longer matches their saved label.
    fn sync(&mut self, host: &dyn PlayHost) {
        let n = host.kit_control_count();
        let mut changed = false;
        for v in self.table.slots.iter_mut() {
            for s in v.iter_mut() {
                if s.target < n && (s.label.is_empty() || host.kit_label(s.target) == s.label) {
                    if s.label.is_empty() {
                        s.label = host.kit_label(s.target);
                        changed = true;
                    }
                    s.stale = false;
                } else if let Some(i) = (0..n).find(|&i| host.kit_label(i) == s.label) {
                    s.target = i;
                    s.stale = false;
                    changed = true;
                } else {
                    s.stale = true;
                }
            }
        }
        for v in self.defaults.slots.iter_mut() {
            for s in v.iter_mut() {
                if s.target < n && s.label.is_empty() {
                    s.label = host.kit_label(s.target);
                }
            }
        }
        self.synced = true;
        if changed && self.path.as_ref().is_some_and(|p| p.exists()) {
            self.save();
        }
    }

    pub fn save(&self) {
        let Some(path) = &self.path else { return };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).ok();
        }
        // A failed save only loses the assignment on the next launch.
        std::fs::write(path, serde_json::to_string_pretty(&SavedFile::of(&self.table)).unwrap_or_default()).ok();
    }

    fn base_of(&self, c: usize, cur: f32) -> f32 {
        match self.base_mem.get(c).copied().flatten() {
            Some((base, wrote)) if (cur - wrote).abs() < 1e-6 => base,
            _ => (cur - self.applied.get(c).copied().unwrap_or(0.0)).clamp(0.0, 1.0),
        }
    }

    /// Puts every control back on its own setting (before a snapshot or recall, so a moment never captures a
    /// passing gesture; before a route moves, so the old target is not left pushed).
    pub fn clear_offsets(&mut self, host: &mut dyn PlayHost) {
        for i in 0..self.applied.len() {
            if self.applied[i] != 0.0 {
                if let Some(cur) = host.kit_norm(i) {
                    let base = self.base_of(i, cur);
                    host.kit_set_norm(i, base);
                }
                self.applied[i] = 0.0;
            }
            self.base_mem[i] = None;
        }
        self.last = Default::default();
        self.click_on = false;
    }

    /// Lets go of everything: pushes, held throws.
    pub fn release(&mut self, host: &mut dyn PlayHost) {
        self.clear_offsets(host);
        for c in 0..self.throw_orig.len() {
            if let Some(orig) = self.throw_orig[c].take() {
                host.kit_set_norm(c, orig);
            }
        }
    }

    // --- applying the table --------------------------------------------------------------------------------

    /// One frame: every source's pushes added on top of each control's own setting, then `fixed` (held throws)
    /// placed. `fixed[c]` = Some(v) holds control c at v.
    pub fn run(&mut self, host: &mut dyn PlayHost, f: &Frame, fixed: &[Option<f32>]) {
        let n = host.kit_control_count();
        self.ensure(n);
        if !self.synced {
            self.sync(host);
        }
        if f.click {
            if self.table.click_toggles() {
                self.click_on = !self.click_on;
                let names: Vec<String> = self.table.slots[Source::StickClick.index()].iter().filter(|s| !s.stale).map(|s| s.label.clone()).collect();
                self.say(format!("Click {}: {}", if self.click_on { "on" } else { "off" }, names.join(", ")));
            } else {
                // Keep: whatever is applied becomes the new setting.
                self.applied.iter_mut().for_each(|a| *a = 0.0);
                self.base_mem.iter_mut().for_each(|b| *b = None);
                self.stick_kept = true;
                self.say("Kept the stick's sound");
            }
        }
        if f.stick[0].abs() < 0.08 && f.stick[1].abs() < 0.08 {
            self.stick_kept = false;
        }
        let stick = if self.stick_kept || f.setting { [0.0; 2] } else { f.stick };
        let hand = |v: f32| if v > HAND_FLOOR { v } else { 0.0 };
        let mut v = [0.0f32; N_SOURCES];
        v[Source::StickX.index()] = stick[0];
        v[Source::StickY.index()] = stick[1];
        v[Source::StickClick.index()] = if self.click_on { 1.0 } else { 0.0 };
        v[Source::HandL.index()] = hand(f.hands[0]);
        v[Source::HandR.index()] = hand(f.hands[1]);
        v[Source::ModWheel.index()] = f.mod_wheel;
        v[Source::Aftertouch.index()] = f.aftertouch;
        v[Source::Pressure.index()] = f.pressure;
        self.values = v;

        let mut want = vec![0.0f32; n];
        let mut commit = vec![0.0f32; n];
        for src in SOURCES {
            let si = src.index();
            let val = v[si];
            let slots: Vec<(usize, Slot)> = self.table.effective(src).iter().cloned().enumerate().take(MAX_SLOTS).collect();
            for (k, slot) in slots {
                // A stepped control is never pushed: nothing can push a choice.
                if slot.stale || slot.target >= n || host.kit_stepped(slot.target) {
                    continue;
                }
                let c = slot.target;
                if slot.mode == Mode::Latch && val.abs() <= REST {
                    // The source let go: keep where it left the control.
                    commit[c] += self.last[si][k];
                    self.last[si][k] = 0.0;
                    continue;
                }
                let push = slot.amount * slot.curve.apply(val);
                want[c] += push;
                self.last[si][k] = push;
            }
        }
        for c in 0..n {
            if commit[c] != 0.0 {
                self.applied[c] -= commit[c];
                self.base_mem[c] = None;
            }
        }
        for c in 0..n {
            if want[c] == 0.0 && fixed.get(c).copied().flatten().is_none() && self.applied[c] == 0.0 && self.throw_orig[c].is_none() {
                continue;
            }
            if host.kit_stepped(c) {
                // Stepped choices (freeze, a mode) can be thrown -- held at the throw's value, put back exactly on
                // release -- but are never pushed by the stick or hands.
                match (fixed.get(c).copied().flatten(), self.throw_orig[c]) {
                    (Some(to), orig) => {
                        if orig.is_none() {
                            self.throw_orig[c] = host.kit_norm(c);
                        }
                        host.kit_set_norm(c, to);
                    }
                    (None, Some(orig)) => {
                        host.kit_set_norm(c, orig);
                        self.throw_orig[c] = None;
                    }
                    (None, None) => {}
                }
                continue;
            }
            let Some(cur) = host.kit_norm(c) else { continue };
            let base = self.base_of(c, cur);
            let returning = want[c] == 0.0 && self.applied[c] != 0.0;
            let new = fixed.get(c).copied().flatten().unwrap_or(base + want[c]).clamp(0.0, 1.0);
            if (new - cur).abs() > 1e-5 || (returning && new != cur) {
                host.kit_set_norm(c, new);
            }
            // What actually landed, so a stepped setter cannot drift the base.
            let landed = host.kit_norm(c).unwrap_or(new);
            self.applied[c] = landed - base;
            self.base_mem[c] = if self.applied[c] != 0.0 { Some((base, landed)) } else { None };
        }
        self.watch_learn(host, f.touched);
    }

    // --- learn ---------------------------------------------------------------------------------------------

    fn start_learn(&mut self, host: &mut dyn PlayHost, src: usize, slot: usize) {
        self.clear_offsets(host);
        let n = host.kit_control_count();
        self.learn_base = (0..n).map(|c| host.kit_norm(c).unwrap_or(0.0)).collect();
        self.learn = Some((src, slot));
        let name = Source::from_index(src).map_or("", |s| s.name());
        self.say(format!("Learn: turn or touch a parameter for {name}"));
    }

    fn watch_learn(&mut self, host: &mut dyn PlayHost, touched: Option<usize>) {
        let Some((src, slot)) = self.learn else { return };
        let n = host.kit_control_count();
        if self.learn_base.len() != n {
            self.learn_base = (0..n).map(|c| host.kit_norm(c).unwrap_or(0.0)).collect();
            return;
        }
        let mut hit = touched.filter(|&c| c < n);
        if hit.is_none() {
            hit = (0..n).find(|&c| host.kit_norm(c).is_some_and(|v| (v - self.applied.get(c).copied().unwrap_or(0.0) - self.learn_base[c]).abs() > LEARN_MOVE));
        }
        if let Some(c) = hit {
            if host.kit_stepped(c) {
                // A choice cannot be pushed: say so, keep listening for another.
                self.say(format!("{} is a choice: nothing can push it", host.kit_label(c)));
                self.learn_base[c] = host.kit_norm(c).unwrap_or(0.0);
                return;
            }
            self.learn = None;
            self.set_target(host, src, slot, c);
        }
    }

    // --- editing -------------------------------------------------------------------------------------------

    /// Points a slot at a control (adds the slot when `slot` is one past the end). Refuses a stepped control.
    pub fn set_target(&mut self, host: &mut dyn PlayHost, src: usize, slot: usize, control: usize) {
        let Some(s) = Source::from_index(src) else { return };
        if control >= host.kit_control_count() {
            return;
        }
        let label = host.kit_label(control);
        if host.kit_stepped(control) {
            self.say(format!("{label} is a choice: nothing can push it"));
            return;
        }
        self.clear_offsets(host);
        let v = &mut self.table.slots[src];
        if slot < v.len() {
            v[slot].target = control;
            v[slot].label = label.clone();
            v[slot].stale = false;
        } else if v.len() < MAX_SLOTS {
            let mut n = Slot::new(control, s);
            n.label = label.clone();
            v.push(n);
        } else {
            self.say(format!("{} already pushes {MAX_SLOTS} parameters", s.name()));
            return;
        }
        self.table.explicit[src] = true;
        self.say(format!("{} now pushes {label}", s.name()));
        self.save();
    }

    /// The wiggle-to-bind gesture of the Controls layer: a source with this control as its first target lets go of
    /// it, any other takes it as its first target.
    pub fn toggle_primary(&mut self, host: &mut dyn PlayHost, src: usize, control: usize) {
        let Some(s) = Source::from_index(src) else { return };
        if host.kit_stepped(control) {
            self.say(format!("{} is a choice: nothing can push it", host.kit_label(control)));
            return;
        }
        self.clear_offsets(host);
        let label = host.kit_label(control);
        let v = &mut self.table.slots[src];
        if v.first().is_some_and(|x| x.target == control) {
            v.remove(0);
            self.say(format!("{} no longer pushes {label}", s.name()));
        } else {
            let mut n = Slot::new(control, s);
            n.label = label.clone();
            if let Some(first) = v.first_mut() {
                first.target = control;
                first.label = label.clone();
                first.stale = false;
            } else {
                v.push(n);
            }
            self.say(format!("{} now pushes {label}", s.name()));
        }
        self.table.explicit[src] = true;
        self.save();
    }

    /// The stick was just used to set a dial: ignore it until it springs back to the middle.
    pub fn keep_stick(&mut self) {
        self.stick_kept = true;
    }

    /// Where a source's first target points (for the column's summary and the legacy tests).
    pub fn primary(&self, s: Source) -> Option<usize> {
        self.table.primary(s)
    }

    pub fn command(&mut self, host: &mut dyn PlayHost, cmd: Cmd) {
        let n = host.kit_control_count();
        self.ensure(n);
        if !self.synced {
            self.sync(host);
        }
        let in_range = |src: u8, slot: u8, t: &Table| (src as usize) < N_SOURCES && (slot as usize) < t.slots[src as usize].len();
        match cmd {
            Cmd::Target { src, slot, control } => {
                if (src as usize) < N_SOURCES {
                    self.set_target(host, src as usize, slot as usize, control as usize);
                }
            }
            Cmd::Remove { src, slot } => {
                if in_range(src, slot, &self.table) {
                    self.clear_offsets(host);
                    let s = self.table.slots[src as usize].remove(slot as usize);
                    self.table.explicit[src as usize] = true;
                    self.say(format!("{} no longer pushes {}", SOURCES[src as usize].name(), s.label));
                    self.save();
                }
            }
            Cmd::ClearSource { src } => {
                if (src as usize) < N_SOURCES {
                    self.clear_offsets(host);
                    self.table.slots[src as usize].clear();
                    self.table.explicit[src as usize] = true;
                    self.say(format!("{} cleared", SOURCES[src as usize].name()));
                    self.save();
                }
            }
            Cmd::Amount { src, slot, pct } => {
                if in_range(src, slot, &self.table) {
                    self.table.slots[src as usize][slot as usize].amount = (pct as f32 / 100.0).clamp(-1.0, 1.0);
                    self.save();
                }
            }
            Cmd::AmountStep { src, slot, delta } => {
                if in_range(src, slot, &self.table) {
                    let a = &mut self.table.slots[src as usize][slot as usize].amount;
                    *a = (((*a * 100.0).round() + delta as f32) / 100.0).clamp(-1.0, 1.0);
                    self.save();
                }
            }
            Cmd::CycleCurve { src, slot } => {
                if in_range(src, slot, &self.table) {
                    let c = &mut self.table.slots[src as usize][slot as usize].curve;
                    *c = c.next();
                    self.save();
                }
            }
            Cmd::ToggleMode { src, slot } => {
                if in_range(src, slot, &self.table) {
                    self.clear_offsets(host);
                    let m = &mut self.table.slots[src as usize][slot as usize].mode;
                    *m = if *m == Mode::Spring { Mode::Latch } else { Mode::Spring };
                    self.save();
                }
            }
            Cmd::Learn { src, slot } => {
                if (src as usize) < N_SOURCES {
                    self.start_learn(host, src as usize, slot as usize);
                }
            }
            Cmd::CancelLearn => {
                if self.learn.take().is_some() {
                    self.say("Learn cancelled");
                }
            }
            Cmd::ResetDefaults => {
                self.clear_offsets(host);
                self.table = self.defaults.clone();
                self.learn = None;
                self.synced = false;
                self.say("Back to this app's own routing");
                if let Some(p) = &self.path {
                    std::fs::remove_file(p).ok();
                }
            }
            Cmd::ClearAll => {
                self.clear_offsets(host);
                for s in SOURCES {
                    self.table.slots[s.index()].clear();
                    self.table.explicit[s.index()] = true;
                }
                self.say("All assignments cleared");
                self.save();
            }
        }
    }

    // --- the sheet's model ---------------------------------------------------------------------------------

    pub fn view(&self, host: &dyn PlayHost, app: &str) -> AssignView {
        let n = host.kit_control_count();
        let sources = SOURCES
            .iter()
            .map(|&s| {
                let i = s.index();
                let slots: Vec<SlotView> = self.table.slots[i]
                    .iter()
                    .map(|x| {
                        let ok = !x.stale && x.target < n;
                        SlotView {
                            label: if ok { host.kit_label(x.target) } else { format!("{} (gone)", x.label) },
                            value: if ok { host.kit_value(x.target) } else { String::new() },
                            norm: if ok { host.kit_norm(x.target).unwrap_or(0.0).clamp(0.0, 1.0) } else { 0.0 },
                            pct: x.pct(),
                            curve: x.curve.name(),
                            mode: if s == Source::StickClick { "Toggle" } else { x.mode.name() },
                            stale: !ok,
                        }
                    })
                    .collect();
                let note = if !slots.is_empty() {
                    String::new()
                } else if let (Some(f), false) = (s.follows(), self.table.explicit[i]) {
                    let fs = &self.table.slots[f.index()];
                    if fs.is_empty() { format!("follows {}", f.name()) } else { format!("follows {} ({})", f.name(), fs.iter().map(|x| x.label.clone()).collect::<Vec<_>>().join(", ")) }
                } else if s == Source::StickClick && !self.table.explicit[i] {
                    "keeps the pushed sound".to_string()
                } else if s == Source::StickClick {
                    "toggles nothing; keeps the pushed sound".to_string()
                } else {
                    "not assigned".to_string()
                };
                let v = self.values[i];
                SourceView {
                    name: s.name(),
                    position: if s.bipolar() { ((v + 1.0) / 2.0).clamp(0.0, 1.0) } else { v.clamp(0.0, 1.0) },
                    bipolar: s.bipolar(),
                    note,
                    slots,
                    can_add: self.table.slots[i].len() < MAX_SLOTS,
                }
            })
            .collect();
        let targets = (0..n)
            .map(|c| TargetView { label: host.kit_label(c), value: host.kit_value(c), norm: host.kit_norm(c).unwrap_or(0.0).clamp(0.0, 1.0), pushable: !host.kit_stepped(c) && host.kit_norm(c).is_some() })
            .collect();
        AssignView {
            app: app.to_string(),
            sources,
            targets,
            learning: self.learn,
            is_default: self.is_default(),
            status: self.status.clone(),
            spring_only: false,
        }
    }
}

// ------------------------------------------------------------------------------------------------ tests

#[cfg(test)]
mod tests {
    use super::*;

    /// A host with continuous controls 0..5 and a stepped one (6), values stored as plain norms.
    struct Fake {
        v: Vec<f32>,
        mode: i32,
    }
    impl PlayHost for Fake {
        fn kit_control_count(&self) -> usize {
            7
        }
        fn kit_label(&self, i: usize) -> String {
            format!("C{i}")
        }
        fn kit_value(&self, i: usize) -> String {
            if i == 6 { self.mode.to_string() } else { format!("{:.2}", self.v[i]) }
        }
        fn kit_norm(&self, i: usize) -> Option<f32> {
            Some(if i == 6 { self.mode as f32 / 3.0 } else { self.v[i] })
        }
        fn kit_stepped(&self, i: usize) -> bool {
            i == 6
        }
        fn kit_edit(&mut self, i: usize, d: i32) {
            if i < 6 { self.v[i] = (self.v[i] + d as f32 * 0.01).clamp(0.0, 1.0) }
        }
        fn kit_reset(&mut self, _i: usize) {}
        fn kit_set_norm(&mut self, i: usize, v: f32) {
            if i == 6 { self.mode = (v * 3.0).round() as i32 } else { self.v[i] = v }
        }
    }
    fn fake() -> Fake {
        Fake { v: vec![0.5; 6], mode: 0 }
    }
    fn engine(r: Routes) -> Engine {
        Engine::new(Table::from_routes(r, None), None)
    }
    fn stick(x: f32, y: f32) -> Frame {
        Frame { stick: [x, y], ..Default::default() }
    }
    const NONE: [Option<f32>; 0] = [];

    #[test]
    fn the_default_table_pushes_exactly_as_the_play_kit_always_did() {
        let mut e = engine(Routes { stick_x: Some(0), stick_y: Some(1), hand_l: Some(2), hand_r: None });
        let mut f = fake();
        e.run(&mut f, &Frame { stick: [1.0, -1.0], hands: [0.5, 0.0], ..Default::default() }, &NONE);
        assert!((f.v[0] - 1.0).abs() < 1e-6 && (f.v[1] - 0.0).abs() < 1e-6 && (f.v[2] - 0.8).abs() < 1e-6);
        e.run(&mut f, &Frame::default(), &NONE);
        assert!(f.v.iter().all(|v| *v == 0.5), "{:?}", f.v);
    }

    #[test]
    fn amount_scales_and_a_negative_amount_inverts() {
        let mut e = engine(Routes::default());
        let mut f = fake();
        e.command(&mut f, Cmd::Target { src: 0, slot: 0, control: 0 });
        e.command(&mut f, Cmd::Amount { src: 0, slot: 0, pct: 100 });
        e.run(&mut f, &stick(0.5, 0.0), &NONE);
        assert!((f.v[0] - 1.0).abs() < 1e-6, "100% x 0.5 stick on 0.5 = {}", f.v[0]);
        e.command(&mut f, Cmd::Amount { src: 0, slot: 0, pct: -40 });
        e.run(&mut f, &stick(1.0, 0.0), &NONE);
        assert!((f.v[0] - 0.1).abs() < 1e-6, "-40% inverts: {}", f.v[0]);
        e.run(&mut f, &stick(-1.0, 0.0), &NONE);
        assert!((f.v[0] - 0.9).abs() < 1e-6, "{}", f.v[0]);
        e.command(&mut f, Cmd::AmountStep { src: 0, slot: 0, delta: 5 });
        assert_eq!(e.table.slots[0][0].pct(), -35);
        e.command(&mut f, Cmd::Amount { src: 0, slot: 0, pct: 900 });
        assert_eq!(e.table.slots[0][0].pct(), 100, "clamped to 100");
    }

    #[test]
    fn curves_shape_the_travel_and_keep_the_sign() {
        assert_eq!(Curve::Linear.apply(-0.5), -0.5);
        assert!((Curve::Expo.apply(0.5) - 0.25).abs() < 1e-6 && (Curve::Expo.apply(-0.5) + 0.25).abs() < 1e-6);
        assert!((Curve::Soft.apply(0.25) - 0.5).abs() < 1e-6 && (Curve::Soft.apply(-0.25) + 0.5).abs() < 1e-6);
        assert_eq!(Curve::Expo.apply(0.0), 0.0);
        assert_eq!(Curve::Expo.apply(1.0), 1.0);
        let mut e = engine(Routes::default());
        let mut f = fake();
        e.command(&mut f, Cmd::Target { src: 0, slot: 0, control: 2 });
        e.command(&mut f, Cmd::Amount { src: 0, slot: 0, pct: 100 });
        e.command(&mut f, Cmd::CycleCurve { src: 0, slot: 0 });
        e.run(&mut f, &stick(0.5, 0.0), &NONE);
        assert!((f.v[2] - 0.75).abs() < 1e-6, "expo: 0.5 + 0.25 = {}", f.v[2]);
    }

    #[test]
    fn one_source_pushes_several_targets_each_with_its_own_amount() {
        let mut e = engine(Routes::default());
        let mut f = fake();
        e.command(&mut f, Cmd::Target { src: 0, slot: 0, control: 0 });
        e.command(&mut f, Cmd::Target { src: 0, slot: 1, control: 3 });
        e.command(&mut f, Cmd::Target { src: 0, slot: 2, control: 4 });
        e.command(&mut f, Cmd::Target { src: 0, slot: 3, control: 5 });
        assert_eq!(e.table.slots[0].len(), MAX_SLOTS, "a fourth target is refused");
        e.command(&mut f, Cmd::Amount { src: 0, slot: 0, pct: 40 });
        e.command(&mut f, Cmd::Amount { src: 0, slot: 1, pct: -20 });
        e.run(&mut f, &stick(1.0, 0.0), &NONE);
        assert!((f.v[0] - 0.9).abs() < 1e-6 && (f.v[3] - 0.3).abs() < 1e-6 && (f.v[4] - 1.0).abs() < 1e-6, "{:?}", f.v);
        assert_eq!(f.v[5], 0.5, "the refused fourth target is untouched");
        e.run(&mut f, &Frame::default(), &NONE);
        assert!(f.v.iter().all(|v| *v == 0.5), "{:?}", f.v);
    }

    #[test]
    fn two_sources_on_one_control_add_up() {
        let mut e = engine(Routes { stick_x: Some(1), stick_y: None, hand_l: Some(1), hand_r: None });
        let mut f = fake();
        e.run(&mut f, &Frame { stick: [0.4, 0.0], hands: [0.5, 0.0], ..Default::default() }, &NONE);
        assert!((f.v[1] - (0.5 + 0.2 + 0.3)).abs() < 1e-6, "{}", f.v[1]);
    }

    #[test]
    fn spring_returns_to_the_base_bit_for_bit_and_latch_keeps_where_it_was_left() {
        let mut e = engine(Routes { stick_x: Some(0), stick_y: Some(1), ..Default::default() });
        let mut f = fake();
        f.v[0] = 0.3141592;
        let base = f.v[0];
        e.run(&mut f, &stick(0.7, 0.0), &NONE);
        assert!(f.v[0] != base);
        e.run(&mut f, &stick(0.0, 0.0), &NONE);
        assert_eq!(f.v[0], base, "spring: exactly the base");
        // Latch on stick Y -> control 1
        e.command(&mut f, Cmd::ToggleMode { src: 1, slot: 0 });
        assert_eq!(e.table.slots[1][0].mode, Mode::Latch);
        e.run(&mut f, &stick(0.0, 0.8), &NONE);
        assert!((f.v[1] - 0.9).abs() < 1e-6);
        e.run(&mut f, &stick(0.0, 0.0), &NONE);
        assert!((f.v[1] - 0.9).abs() < 1e-6, "latch keeps the pushed value: {}", f.v[1]);
        e.run(&mut f, &stick(0.0, -1.0), &NONE);
        assert!((f.v[1] - 0.4).abs() < 1e-6, "the next push starts from the latched value: {}", f.v[1]);
        e.run(&mut f, &stick(0.0, 0.0), &NONE);
        assert!((f.v[1] - 0.4).abs() < 1e-6);
        // Back to spring: the latched value is now the control's own setting.
        e.command(&mut f, Cmd::ToggleMode { src: 1, slot: 0 });
        e.run(&mut f, &stick(0.0, 1.0), &NONE);
        e.run(&mut f, &stick(0.0, 0.0), &NONE);
        assert!((f.v[1] - 0.4).abs() < 1e-6, "{}", f.v[1]);
    }

    #[test]
    fn turning_the_knob_mid_push_moves_the_base_not_the_push() {
        let mut e = engine(Routes { stick_x: Some(0), ..Default::default() });
        let mut f = fake();
        e.run(&mut f, &stick(0.2, 0.0), &NONE);
        f.v[0] -= 0.1;
        e.run(&mut f, &stick(0.2, 0.0), &NONE);
        e.run(&mut f, &stick(0.0, 0.0), &NONE);
        assert!((f.v[0] - 0.4).abs() < 1e-6, "{}", f.v[0]);
    }

    #[test]
    fn a_stepped_control_is_never_pushed_by_any_source() {
        let mut e = engine(Routes::default());
        let mut f = fake();
        e.command(&mut f, Cmd::Target { src: 0, slot: 0, control: 6 });
        assert!(e.table.slots[0].is_empty(), "the sheet refuses to assign it");
        assert!(e.take_status().unwrap().contains("is a choice"));
        // Even a table that names one (an old file, a changed app) pushes nothing.
        e.table.slots[0].push(Slot::new(6, Source::StickX));
        e.table.slots[3].push(Slot::new(6, Source::HandL));
        e.run(&mut f, &Frame { stick: [1.0, 0.0], hands: [1.0, 0.0], ..Default::default() }, &NONE);
        assert_eq!(f.mode, 0);
        e.command(&mut f, Cmd::Learn { src: 0, slot: 0 });
        f.mode = 2;
        e.run(&mut f, &Frame::default(), &NONE);
        assert!(e.learning(), "touching a choice does not end learn");
        assert!(e.take_status().unwrap().contains("is a choice"));
    }

    #[test]
    fn clearing_restores_the_base_value_exactly() {
        let mut e = engine(Routes { stick_x: Some(0), stick_y: Some(1), hand_l: Some(2), hand_r: None });
        let mut f = fake();
        f.v = vec![0.123456, 0.654321, 0.777777, 0.1, 0.2, 0.3];
        let before = f.v.clone();
        e.run(&mut f, &Frame { stick: [0.9, -0.4], hands: [0.7, 0.0], ..Default::default() }, &NONE);
        assert!(f.v != before);
        e.command(&mut f, Cmd::ClearAll);
        assert_eq!(f.v, before, "clearing mid-push puts every control back exactly");
        e.run(&mut f, &Frame { stick: [1.0, 1.0], hands: [1.0, 1.0], ..Default::default() }, &NONE);
        assert_eq!(f.v, before, "and nothing is pushed any more");
        e.command(&mut f, Cmd::ResetDefaults);
        e.run(&mut f, &stick(1.0, 0.0), &NONE);
        assert!(f.v[0] > before[0], "reset brings the app's routing back");
        e.command(&mut f, Cmd::Remove { src: 0, slot: 0 });
        assert_eq!(f.v[0], before[0], "removing one slot mid-push restores its control exactly");
    }

    #[test]
    fn mod_wheel_and_aftertouch_follow_the_stick_until_set_and_stick_click_keeps_or_toggles() {
        let mut e = engine(Routes { stick_x: Some(0), stick_y: Some(1), ..Default::default() });
        let mut f = fake();
        e.run(&mut f, &Frame { mod_wheel: 1.0, aftertouch: 1.0, ..Default::default() }, &NONE);
        assert!((f.v[1] - 1.0).abs() < 1e-6 && (f.v[0] - 1.0).abs() < 1e-6, "legacy: wheel pushes what Y pushes, aftertouch what X pushes");
        e.run(&mut f, &Frame::default(), &NONE);
        // Own target: the wheel stops following.
        e.command(&mut f, Cmd::Target { src: 5, slot: 0, control: 4 });
        e.run(&mut f, &Frame { mod_wheel: 1.0, ..Default::default() }, &NONE);
        assert!((f.v[4] - 1.0).abs() < 1e-6 && (f.v[1] - 0.5).abs() < 1e-6, "{:?}", f.v);
        e.run(&mut f, &Frame::default(), &NONE);
        // Click keeps by default...
        e.run(&mut f, &stick(0.4, 0.0), &NONE);
        e.run(&mut f, &Frame { stick: [0.4, 0.0], click: true, ..Default::default() }, &NONE);
        e.run(&mut f, &stick(0.1, 0.0), &NONE);
        assert!((f.v[0] - 0.7).abs() < 1e-6, "kept: {}", f.v[0]);
        e.run(&mut f, &Frame::default(), &NONE);
        // ... and toggles once it has a target.
        e.command(&mut f, Cmd::Target { src: 2, slot: 0, control: 3 });
        e.command(&mut f, Cmd::Amount { src: 2, slot: 0, pct: 30 });
        e.run(&mut f, &Frame { click: true, ..Default::default() }, &NONE);
        assert!((f.v[3] - 0.8).abs() < 1e-6, "{}", f.v[3]);
        e.run(&mut f, &Frame { click: true, ..Default::default() }, &NONE);
        assert!((f.v[3] - 0.5).abs() < 1e-6, "second click toggles back: {}", f.v[3]);
    }

    #[test]
    fn learn_assigns_the_next_control_the_player_turns_and_a_touch_works_too() {
        let mut e = engine(Routes::default());
        let mut f = fake();
        e.command(&mut f, Cmd::Learn { src: 3, slot: 0 });
        assert!(e.learning());
        e.run(&mut f, &Frame::default(), &NONE);
        assert!(e.learning(), "nothing touched yet");
        f.v[4] = 0.7;
        e.run(&mut f, &Frame::default(), &NONE);
        assert!(!e.learning());
        assert_eq!(e.table.slots[3][0].target, 4);
        assert_eq!(e.table.slots[3][0].label, "C4");
        // touch (a pad tap / cursor move) assigns without a value change
        e.command(&mut f, Cmd::Learn { src: 4, slot: 0 });
        e.run(&mut f, &Frame { touched: Some(2), ..Default::default() }, &NONE);
        assert_eq!(e.table.slots[4][0].target, 2);
        // learning into a free slot adds a second target
        e.command(&mut f, Cmd::Learn { src: 4, slot: 1 });
        e.run(&mut f, &Frame { touched: Some(5), ..Default::default() }, &NONE);
        assert_eq!(e.table.slots[4].iter().map(|s| s.target).collect::<Vec<_>>(), vec![2, 5]);
        e.command(&mut f, Cmd::Learn { src: 0, slot: 0 });
        e.command(&mut f, Cmd::CancelLearn);
        assert!(!e.learning());
    }

    #[test]
    fn learn_does_not_mistake_its_own_push_for_a_touch() {
        let mut e = engine(Routes { stick_x: Some(0), ..Default::default() });
        let mut f = fake();
        e.command(&mut f, Cmd::Learn { src: 3, slot: 0 });
        e.run(&mut f, &stick(1.0, 0.0), &NONE);
        assert!(e.learning(), "the stick pushing control 0 is not the player touching it");
    }

    #[test]
    fn a_table_round_trips_through_json_and_an_old_file_still_loads() {
        let mut t = Table::from_routes(Routes { stick_x: Some(2), stick_y: Some(3), hand_l: None, hand_r: Some(1) }, Some(5));
        let mut s = Slot::new(4, Source::StickX);
        s.amount = -0.35;
        s.curve = Curve::Expo;
        s.mode = Mode::Latch;
        s.label = "Cutoff".into();
        t.slots[0].push(s);
        t.explicit[Source::ModWheel.index()] = true;
        let text = serde_json::to_string_pretty(&SavedFile::of(&t)).unwrap();
        let back = SavedFile::parse(&text).unwrap().table();
        assert_eq!(back.slots[0].len(), 2);
        assert_eq!(back.slots[0][1].target, 4);
        assert_eq!(back.slots[0][1].label, "Cutoff");
        assert!((back.slots[0][1].amount + 0.35).abs() < 1e-6);
        assert_eq!(back.slots[0][1].curve, Curve::Expo);
        assert_eq!(back.slots[0][1].mode, Mode::Latch);
        assert_eq!(back.primary(Source::Pressure), Some(5));
        assert!(back.explicit[Source::ModWheel.index()]);
        // The legacy keys are still written, for an older build.
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["stick_x"], 2);
        assert_eq!(v["hand_r"], 1);
        assert!(v["hand_l"].is_null());
        // A file from before the table existed.
        let old = r#"{"stick_x": 3, "stick_y": null, "hand_l": 1, "hand_r": null, "pressure": 7}"#;
        let t = SavedFile::parse(old).unwrap().table();
        assert_eq!(t.primary(Source::StickX), Some(3));
        assert_eq!(t.primary(Source::StickY), None);
        assert_eq!(t.primary(Source::HandL), Some(1));
        assert_eq!(t.primary(Source::Pressure), Some(7));
        assert!((t.slots[0][0].amount - 0.5).abs() < 1e-6 && (t.slots[3][0].amount - 0.6).abs() < 1e-6, "legacy spans");
        assert!(!t.explicit[Source::ModWheel.index()] && !t.explicit[Source::StickClick.index()], "the sources the old format never had keep their defaults");
        // A file with only some keys, or junk fields, still loads.
        assert!(SavedFile::parse(r#"{"stick_x": 1, "future": [1,2]}"#).is_some());
        assert!(SavedFile::parse("not json").is_none());
    }

    #[test]
    fn assignments_survive_a_restart_by_label_even_if_the_list_moved() {
        let dir = std::env::temp_dir().join(format!("assign_engine_{}", std::process::id()));
        let path = dir.join("routes.json");
        let mut e = Engine::new(Table::from_routes(Routes { stick_x: Some(0), ..Default::default() }, None), Some(path.clone()));
        let mut f = fake();
        e.command(&mut f, Cmd::Target { src: 1, slot: 0, control: 3 });
        e.command(&mut f, Cmd::Amount { src: 1, slot: 0, pct: -60 });
        assert!(path.exists());
        // A new session: same host.
        let e2 = Engine::new(Table::default(), Some(path.clone()));
        assert!(e2.loaded);
        assert_eq!(e2.table.slots[1][0].target, 3);
        assert_eq!(e2.table.slots[1][0].pct(), -60);
        // A host whose controls moved: C3 is now at index 1, C9 is gone.
        struct Moved(Fake);
        impl PlayHost for Moved {
            fn kit_control_count(&self) -> usize { 4 }
            fn kit_label(&self, i: usize) -> String { ["C0", "C3", "C2", "C1"][i].into() }
            fn kit_value(&self, _i: usize) -> String { String::new() }
            fn kit_norm(&self, i: usize) -> Option<f32> { Some(self.0.v[i]) }
            fn kit_edit(&mut self, _i: usize, _d: i32) {}
            fn kit_reset(&mut self, _i: usize) {}
            fn kit_set_norm(&mut self, i: usize, v: f32) { self.0.v[i] = v }
        }
        let mut e3 = Engine::new(Table::default(), Some(path.clone()));
        let mut m = Moved(fake());
        e3.run(&mut m, &stick(0.0, 1.0), &NONE);
        assert_eq!(e3.table.slots[1][0].target, 1, "found again by its label");
        assert!(m.0.v[1] < 0.5, "and pushed (inverted)");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_saved_control_that_no_longer_exists_is_kept_but_pushes_nothing() {
        let mut t = Table::default();
        let mut s = Slot::new(2, Source::StickX);
        s.label = "Gone".into();
        t.slots[0].push(s);
        let mut e = Engine::new(t, None);
        let mut f = fake();
        e.run(&mut f, &stick(1.0, 0.0), &NONE);
        assert!(f.v.iter().all(|v| *v == 0.5));
        assert!(e.table.slots[0][0].stale);
        let v = e.view(&f, "Test");
        assert!(v.sources[0].slots[0].stale && v.sources[0].slots[0].label.contains("gone"));
    }

    #[test]
    fn the_view_reports_live_positions_values_and_defaults() {
        let mut e = engine(Routes { stick_x: Some(0), ..Default::default() });
        let mut f = fake();
        let v = e.view(&f, "Test");
        assert!(v.is_default && v.sources.len() == N_SOURCES && v.targets.len() == 7);
        assert!(!v.targets[6].pushable && v.targets[0].pushable);
        assert_eq!(v.sources[5].note, "follows Stick Y");
        e.run(&mut f, &stick(1.0, 0.0), &NONE);
        let v = e.view(&f, "Test");
        assert!((v.sources[0].position - 1.0).abs() < 1e-6, "the stick is fully right");
        assert!((v.sources[0].slots[0].norm - 1.0).abs() < 1e-6, "and the target is seen moving");
        assert_eq!(v.sources[0].slots[0].value, "1.00");
        e.command(&mut f, Cmd::Amount { src: 0, slot: 0, pct: 10 });
        assert!(!e.view(&f, "Test").is_default);
    }
}
