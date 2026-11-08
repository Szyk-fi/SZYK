//! Tessera: an original wavetable-and-friends polysynth in the class of the big modern digital
//! flagships, written from scratch for this project. "Iridium-class by feature set": five
//! oscillator models (wavetable, waveform, particle, resonator, kernels), two filters plus a
//! digital "former", six envelopes, six LFOs, a four-lane Komplex modulator, a 40-slot modulation
//! matrix with a "via" scaler, two layers (single, layered or split), five effects per layer, an
//! arpeggiator with rhythm patterns and a 32-step sequencer. No name, logo, panel layout, sound or
//! wavetable of any commercial instrument is used: every table, sample and program is generated or
//! written here. See `docs/TESSERA.md` and `docs/IRIDIUM_CLASS_SPEC.md`.
//!
//! The 1,700-odd stored values are 0..1 floats (`params.rs`); the play screen shows twelve of them
//! at a time through a window picked by Page / Layer / Unit / Bank, so the dial bank never changes
//! shape while you cycle.

pub mod arp;
pub mod bank;
pub mod bank_gains;
pub mod common;
pub mod engine;
pub mod fft;
pub mod filter;
pub mod fx;
pub mod modsrc;
pub mod osc;
pub mod osc_kern;
pub mod osc_particle;
pub mod osc_res;
pub mod osc_va;
pub mod osc_wt;
pub mod params;
pub mod patch;
pub mod presets;
mod sheet;
pub mod samples;
pub mod tables;
#[cfg(test)]
mod tests;

use super::mi_kit::{pad_note, Keys, NoteQueue};
use crate::{
    app::play_kit::{self as kit, KitConfig, Layer, PlayHost, PlayKit, Routes},
    app::{App, Input},
    audio::AudioProcessor,
    audio_bus::AudioBus,
    clock::Clock,
    display::FrameBuffer,
    mixer_bus::MixerBus,
    modbus::ModBus,
    paramlist::ParamList,
    util::AtomicF32,
};
use arp::{Arp, ArpP};
use embedded_graphics::{mono_font::MonoTextStyle, pixelcolor::Rgb565, prelude::*, primitives::{PrimitiveStyle, Rectangle}, text::Text};
use params::*;
use patch::*;
use presets::{presets, Program, CATEGORIES};
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc, Mutex,
};

const APP_NAME: &str = "Tessera";
const USER_SLOTS: usize = 16;

// ---------------------------------------------------------------- the controls
const C_PRESET: usize = 0;
const C_CAT: usize = 1;
const C_SEARCH: usize = 2;
const C_JUMP: usize = 3;
const C_RECENT: usize = 4;
const C_LETTER: usize = 5;
const C_PAGE: usize = 6;
const C_LAYER: usize = 7;
const C_UNIT: usize = 8;
const C_BANK: usize = 9;
const C_MASTER: usize = 10;
const C_MODE: usize = 11;
const C_SPLIT: usize = 12;
const C_MACRO: usize = 13; // 13..=16
const C_COMP: usize = 17;
const C_BASS: usize = 18;
const C_FAV: usize = 19;
const C_USER: usize = 20;
const C_STORE: usize = 21;
const C_INIT: usize = 22;
const C_BEND: usize = 23;
const C_WHEEL: usize = 24;
const C_W: usize = 25; // 25..=36
const WINDOW: usize = 12;
const N: usize = C_W + WINDOW;

const FIXED_NAMES: [&str; C_W] = [
    "Preset", "Category", "Search", "Jump", "Recent", "Letter", "Page", "Layer", "Unit", "Bank", "Master", "Layer mode", "Split key", "Macro 1", "Macro 2", "Macro 3", "Macro 4", "Compressor", "Bass boost", "Favourite", "User slot", "Store", "Init", "Bend", "Mod wheel",
];

const CV_NAMES: [&str; 6] = ["Macro 1", "Macro 2", "Macro 3", "Macro 4", "Cutoff", "Resonance"];

fn cats() -> Vec<String> {
    let mut v = vec!["All".to_string()];
    v.extend(CATEGORIES.iter().map(|s| s.to_string()));
    v.push("Favourites".into());
    v.push("User".into());
    v.push("Recent".into());
    v
}

/// The words (adjectives and nouns of the factory names) that name at least three programs, sorted: the vocabulary of the
/// Search dial, so a few turns reach "Glass" or "Choir" among hundreds of programs.
fn search_words() -> &'static [String] {
    static W: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    W.get_or_init(|| {
        let mut count: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
        for e in presets() {
            let mut seen: Vec<String> = Vec::new();
            for w in e.name.split_whitespace() {
                let w = w.to_ascii_lowercase();
                if w.len() > 2 && !seen.contains(&w) {
                    seen.push(w.clone());
                    *count.entry(w).or_default() += 1;
                }
            }
        }
        count.into_iter().filter(|&(_, n)| n >= 3).map(|(w, _)| w).collect()
    })
}

const RECENT_MAX: usize = 16;
const JUMP: i32 = 10;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Item {
    Factory(usize),
    User(usize),
}

struct Shared {
    vals: Vec<AtomicF32>,
    version: AtomicUsize,
    cv: [Arc<AtomicF32>; 6],
    bend: AtomicF32,
    wheel: AtomicF32,
    mix_level: Arc<AtomicF32>,
    ext_mix_level: Arc<AtomicF32>,
    output: Arc<Mutex<Vec<f32>>>,
    peak: AtomicF32,
    voices: AtomicUsize,
    jacks: crate::modbus::ModuleJacks,
}

impl Shared {
    fn set(&self, i: usize, v: f32) {
        self.vals[i].set(v.clamp(0.0, 1.0));
        self.version.fetch_add(1, Ordering::Release);
    }
    fn get(&self, i: usize) -> f32 {
        self.vals[i].get()
    }
}

// ---------------------------------------------------------------- audio
struct Processor {
    p: Arc<Shared>,
    notes: Arc<NoteQueue>,
    engine: engine::Engine,
    arp: Arp,
    patch: Patch,
    arp_p: ArpP,
    seen: usize,
    clock: Arc<Clock>,
    beat: f64,
    master_prev: f32,
    jacks: crate::modbus::ModuleJacks,
    trig: crate::modbus::TrigNote,
    scratch_l: Vec<f32>,
    scratch_r: Vec<f32>,
    last_arp_mode: usize,
    vals: Vec<f32>,
}

impl Processor {
    fn key_on(&mut self, note: u8, vel: f32) {
        if self.arp_p.mode != 0 {
            self.arp.key_on(&self.arp_p, note, vel);
        } else {
            self.engine.note_on(&self.patch, note, vel);
        }
    }
    fn key_off(&mut self, note: u8) {
        if self.arp_p.mode != 0 {
            self.arp.key_off(&self.arp_p, note);
        } else {
            self.engine.note_off(&self.patch, note);
        }
    }
}

impl AudioProcessor for Processor {
    fn process(&mut self, out: &mut [f32], channels: usize, rate: f32) {
        out.fill(0.0);
        if channels == 0 || !rate.is_finite() || rate < 1000.0 {
            return;
        }
        // ---- the patch: decode only when a control moved
        let v = self.p.version.load(Ordering::Acquire);
        if v != self.seen || self.vals.is_empty() {
            self.seen = v;
            if self.vals.len() != self.p.vals.len() {
                self.vals = vec![0.0; self.p.vals.len()];
            }
            for (d, s) in self.vals.iter_mut().zip(self.p.vals.iter()) {
                *d = s.get();
            }
            decode(&self.vals, layout(), &mut self.patch, &mut self.arp_p);
            if self.arp_p.mode != self.last_arp_mode {
                if self.last_arp_mode != 0 {
                    for n in 0..128u8 {
                        let _ = n;
                    }
                }
                self.arp.clear();
                self.engine.all_notes_off(&self.patch);
                self.last_arp_mode = self.arp_p.mode;
            }
        }
        // ---- performance and CV
        let semis = self.jacks.semitones();
        let mut patch = self.patch;
        for (i, m) in patch.macros.iter_mut().enumerate() {
            *m = (*m + self.p.cv[i].get()).clamp(0.0, 1.0);
        }
        for l in 0..NLAYER {
            patch.layers[l].transpose += semis;
            patch.layers[l].filt[0].cutoff = (patch.layers[l].filt[0].cutoff + self.p.cv[4].get()).clamp(0.0, 1.0);
            patch.layers[l].filt[0].res = (patch.layers[l].filt[0].res + self.p.cv[5].get()).clamp(0.0, 1.0);
        }
        self.engine.ctl.bend = self.p.bend.get() * 2.0 - 1.0;
        self.engine.ctl.wheel = self.p.wheel.get();
        let fired = self.jacks.poll_trig();
        while let Some(e) = self.notes.pop() {
            if e.velocity > 0 {
                self.trig.played(e.note);
                self.key_on(e.note, e.velocity as f32 / 127.0);
            } else {
                self.key_off(e.note);
            }
        }
        for ev in self.trig.step(&self.jacks, fired, 0.0).into_iter().flatten() {
            match ev {
                crate::modbus::NoteEdge::On(n) => self.key_on(n, 0.8),
                crate::modbus::NoteEdge::Off(n) => self.key_off(n),
            }
        }
        // ---- time
        let snap = self.clock.snap();
        let bpm = snap.bpm.clamp(20.0, 400.0);
        if snap.running && (snap.beat - self.beat).abs() > 0.05 {
            self.beat = snap.beat;
        }
        let per = bpm as f64 / 60.0 / rate as f64;
        let frames = out.len() / channels;
        let master = (self.p.mix_level.get() + self.p.ext_mix_level.get()).clamp(0.0, 2.0);
        let from = self.master_prev;
        let step = (master - from) / frames.max(1) as f32;
        self.master_prev = master;
        let mut bus = self.p.output.try_lock().ok();
        if let Some(b) = bus.as_mut() {
            b.clear();
        }
        let mut peak = 0.0f32;
        let mut done = 0usize;
        while done < frames {
            let n = (frames - done).min(self.scratch_l.len()).min(128);
            if self.arp_p.mode != 0 {
                let b0 = self.beat;
                let b1 = b0 + n as f64 * per;
                let ev = self.arp.advance(&self.arp_p, b0, b1);
                for e in ev.iter() {
                    if e.on {
                        self.engine.note_on(&patch, e.note, e.vel);
                    } else {
                        self.engine.note_off(&patch, e.note);
                    }
                }
                self.engine.ctl.step = self.arp.lane_out;
            }
            let (l, r) = (&mut self.scratch_l[..n], &mut self.scratch_r[..n]);
            self.engine.render(&patch, bpm, self.beat, l, r);
            self.beat += n as f64 * per;
            for k in 0..n {
                let gain = from + step * (done + k) as f32;
                let (a, b) = (l[k], r[k]);
                let (a, b) = (if a.is_finite() { a } else { 0.0 }, if b.is_finite() { b } else { 0.0 });
                let (ol, or) = (a * gain, b * gain);
                peak = peak.max(ol.abs()).max(or.abs());
                let frame = &mut out[(done + k) * channels..(done + k + 1) * channels];
                if channels == 1 {
                    frame[0] = (ol + or) * 0.5;
                } else {
                    frame[0] = ol;
                    frame[1] = or;
                }
                if let Some(bs) = bus.as_mut() {
                    bs.push((a + b) * 0.5);
                }
            }
            done += n;
        }
        self.p.peak.set(peak);
        self.p.voices.store(self.engine.active_voices(), Ordering::Relaxed);
    }
}

// ---------------------------------------------------------------- the app
const BG: Rgb565 = Rgb565::new(3, 6, 8);
const INK: Rgb565 = Rgb565::new(28, 56, 28);
const DIM: Rgb565 = Rgb565::new(12, 26, 14);
const ACCENT: Rgb565 = Rgb565::new(10, 50, 26);

fn kit_config() -> KitConfig {
    let w = |i: usize| C_W + i;
    KitConfig {
        app_id: "tessera",
        layers: vec![Layer::Native(0, "KEYS"), Layer::Controls, Layer::Moments],
        hero: vec![[w(0), w(1)], [w(2), w(3)], [w(4), w(5)], [w(6), w(7)], [w(8), w(9)], [w(10), w(11)], [C_PAGE, C_UNIT], [C_MACRO, C_MACRO + 1]],
        browse: Some(C_PRESET),
        routes: Routes { stick_x: Some(C_BEND), stick_y: Some(C_WHEEL), hand_l: Some(C_MACRO), hand_r: Some(C_MACRO + 1) },
        throws: Vec::new(),
        midi_to_pads: false,
        own_expression: false,
    }
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Disk {
    fav: Vec<usize>,
    user: Vec<Option<Vec<(usize, f32)>>>,
    /// Factory programs last loaded, newest first (older saves have none).
    recent: Vec<usize>,
    /// The program that was loaded last: `(is_user, index)`.
    last: Option<(bool, usize)>,
}

pub struct TesseraApp {
    p: Arc<Shared>,
    list: ParamList,
    nav: Arc<AtomicF32>,
    sensitivity: Arc<AtomicF32>,
    taken: bool,
    kit: PlayKit,
    keys: Keys,
    cur: Item,
    cat: usize,
    letter: usize,
    /// 0 = any, else an index into `search_words()` plus one.
    search: usize,
    /// Where the Recent dial has stepped to.
    recent_pos: usize,
    /// Set when the browsing state changed; saved a moment after the last change, not on every step.
    dirty: bool,
    idle: u32,
    page: usize,
    layer: usize,
    unit: usize,
    bank: usize,
    user_slot: usize,
    disk: Disk,
    disk_path: Option<PathBuf>,
    status: String,
    /// The values of the loaded program: what a double-tap puts a dial back to.
    base: Vec<f32>,
}

fn units_of(page: usize) -> usize {
    match page {
        PG_OSC => NOSC,
        PG_KERN => NOSC * NK,
        PG_MIX => 1,
        PG_FILT => 3,
        PG_ENV => NENV,
        PG_LFO => NLFO,
        PG_KOM => 1,
        PG_MATRIX => (NSLOT + 2) / 3,
        PG_FX => NFX,
        PG_VOICE => 1,
        PG_ARP => 1,
        PG_STEPS => arp::STEPS,
        _ => 1,
    }
}

impl TesseraApp {
    pub fn new(sensitivity: Arc<AtomicF32>, nav: Arc<AtomicF32>, mods: Arc<ModBus>, bus: Arc<AudioBus>, mixer: Arc<MixerBus>) -> Self {
        // Build every table and sample now, on this thread: the audio thread only ever reads them.
        let _ = tables::bank();
        let _ = samples::bank();
        let lay = layout();
        let output = bus.register(APP_NAME);
        let (mix_level, ext_mix_level) = mixer.register(APP_NAME, &mods);
        let cv: [Arc<AtomicF32>; 6] = std::array::from_fn(|i| mods.register(format!("{APP_NAME}: {}", CV_NAMES[i])));
        let jacks = crate::modbus::ModuleJacks::register(&mods, APP_NAME, crate::modbus::jack::VOCT | crate::modbus::jack::TRIG);
        let disk_path = (!cfg!(test)).then(|| PathBuf::from(format!("saves/{}/tessera.json", crate::util::instance::save_key("tessera"))));
        let disk: Disk = disk_path.as_ref().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let mut app = Self {
            p: Arc::new(Shared { vals: lay.defaults().into_iter().map(AtomicF32::new).collect(), version: AtomicUsize::new(1), cv, bend: AtomicF32::new(0.5), wheel: AtomicF32::new(0.0), mix_level, ext_mix_level, output, peak: AtomicF32::new(0.0), voices: AtomicUsize::new(0), jacks }),
            list: ParamList::new(),
            nav,
            sensitivity,
            taken: false,
            kit: PlayKit::new(kit_config(), !cfg!(test)),
            keys: Keys::default(),
            cur: Item::Factory(0),
            cat: 0,
            letter: 0,
            search: 0,
            recent_pos: 0,
            dirty: false,
            idle: 0,
            page: 0,
            layer: 0,
            unit: 0,
            bank: 0,
            user_slot: 0,
            disk,
            disk_path,
            status: String::new(),
            base: lay.defaults(),
        };
        let start = match app.disk.last {
            Some((true, s)) if app.disk.user.get(s).is_some_and(|u| u.is_some()) => Item::User(s.min(USER_SLOTS - 1)),
            Some((false, i)) => Item::Factory(i.min(presets().len() - 1)),
            _ => Item::Factory(0),
        };
        app.load_item(start);
        app.dirty = false;
        app
    }

    // ---- presets
    fn matches(&self, it: Item) -> bool {
        let name = self.item_name(it);
        if self.letter > 0 {
            let want = (b'A' + (self.letter as u8 - 1)) as char;
            if !name.chars().next().is_some_and(|c| c.to_ascii_uppercase() == want) {
                return false;
            }
        }
        if self.search > 0 {
            let Some(w) = search_words().get(self.search - 1) else { return false };
            if !name.split_whitespace().any(|x| x.eq_ignore_ascii_case(w)) {
                return false;
            }
        }
        match (self.cat, it) {
            (0, _) => true,
            (c, Item::Factory(i)) if c <= CATEGORIES.len() => presets()[i].cat == c - 1,
            (c, Item::Factory(i)) if c == CATEGORIES.len() + 1 => self.disk.fav.contains(&i),
            (c, Item::Factory(i)) if c == CATEGORIES.len() + 3 => self.disk.recent.contains(&i),
            (c, Item::User(s)) if c == CATEGORIES.len() + 2 => self.disk.user.get(s).is_some_and(|u| u.is_some()),
            _ => false,
        }
    }

    fn item_name(&self, it: Item) -> String {
        match it {
            Item::Factory(i) => presets()[i.min(presets().len() - 1)].name.to_string(),
            Item::User(s) => format!("User {:02}", s + 1),
        }
    }

    fn visible(&self) -> Vec<Item> {
        let mut v: Vec<Item> = (0..presets().len()).map(Item::Factory).collect();
        v.extend((0..USER_SLOTS).filter(|&s| self.disk.user.get(s).is_some_and(|u| u.is_some())).map(Item::User));
        v.retain(|&i| self.matches(i));
        v
    }

    fn pos(&self) -> (usize, usize) {
        let v = self.visible();
        (v.iter().position(|&i| i == self.cur).unwrap_or(0), v.len())
    }

    fn load_item(&mut self, it: Item) {
        self.load_quiet(it);
        match it {
            Item::Factory(i) => {
                self.disk.recent.retain(|&x| x != i);
                self.disk.recent.insert(0, i);
                self.disk.recent.truncate(RECENT_MAX);
                self.disk.last = Some((false, i));
            }
            Item::User(s) => self.disk.last = Some((true, s)),
        }
        self.recent_pos = 0;
        self.dirty = true;
        self.idle = 0;
    }

    /// Loads a program without touching the Recent list (stepping through it must not reorder it).
    fn load_quiet(&mut self, it: Item) {
        let lay = layout();
        let mut vals = lay.defaults();
        match it {
            Item::Factory(i) => presets::build(i.min(presets().len() - 1)).apply(lay, &mut vals),
            Item::User(s) => {
                if let Some(Some(sparse)) = self.disk.user.get(s) {
                    for &(i, v) in sparse {
                        if i < vals.len() {
                            vals[i] = v.clamp(0.0, 1.0);
                        }
                    }
                }
            }
        }
        for (i, v) in vals.iter().enumerate() {
            self.p.vals[i].set(*v);
        }
        self.base = vals;
        self.p.version.fetch_add(1, Ordering::Release);
        self.cur = it;
    }

    fn step_preset(&mut self, d: i32) {
        let v = self.visible();
        if v.is_empty() || d == 0 {
            return;
        }
        let at = v.iter().position(|&i| i == self.cur).map(|p| p as i32).unwrap_or(-d.signum().max(0));
        let next = (at + d).rem_euclid(v.len() as i32) as usize;
        self.load_item(v[next]);
    }

    fn save_disk(&self) {
        if let Some(p) = &self.disk_path {
            if let Some(dir) = p.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Ok(s) = serde_json::to_string(&self.disk) {
                let _ = std::fs::write(p, s);
            }
        }
    }

    fn store_user(&mut self) {
        let lay = layout();
        let defaults = lay.defaults();
        let sparse: Vec<(usize, f32)> = (0..self.p.vals.len()).filter(|&i| (self.p.get(i) - defaults[i]).abs() > 1e-6).map(|i| (i, self.p.get(i))).collect();
        while self.disk.user.len() <= self.user_slot {
            self.disk.user.push(None);
        }
        self.disk.user[self.user_slot] = Some(sparse);
        self.cur = Item::User(self.user_slot);
        self.status = format!("Stored as User {:02}", self.user_slot + 1);
        self.save_disk();
    }

    fn toggle_fav(&mut self) {
        if let Item::Factory(i) = self.cur {
            if let Some(p) = self.disk.fav.iter().position(|&x| x == i) {
                self.disk.fav.remove(p);
            } else {
                self.disk.fav.push(i);
            }
            self.save_disk();
        }
    }

    fn is_fav(&self) -> bool {
        matches!(self.cur, Item::Factory(i) if self.disk.fav.contains(&i))
    }

    // ---- the window
    fn layer_of(&self, id: usize) -> usize {
        let lay = layout();
        if id >= lay.lbase[1] && id < lay.abase { 1 } else { 0 }
    }

    fn osc_model(&self, layer: usize, osc: usize) -> usize {
        let lay = layout();
        lay.specs[lay.id(layer, lay.l.osc[osc].model)].idx(self.p.get(lay.id(layer, lay.l.osc[osc].model)))
    }

    fn fx_kind(&self, layer: usize, slot: usize) -> usize {
        let lay = layout();
        let id = lay.id(layer, lay.l.fx[slot][0]);
        lay.specs[id].idx(self.p.get(id))
    }

    /// The parameters of the current page/layer/unit, with their on-screen names.
    fn plist(&self) -> Vec<(usize, String)> {
        let lay = layout();
        let l = self.layer;
        let li = &lay.l;
        let id = |local: usize| lay.id(l, local);
        let u = self.unit;
        let mut v: Vec<(usize, String)> = Vec::new();
        let mut add = |i: usize, n: &str| v.push((i, n.to_string()));
        match self.page {
            PG_OSC => {
                let o = &li.osc[u.min(NOSC - 1)];
                let model = self.osc_model(l, u.min(NOSC - 1));
                add(id(o.model), "Model");
                add(id(o.level), "Level");
                for k in 0..osc::NP {
                    add(id(o.p[k]), osc_label(model, k));
                }
                add(id(o.semi), "Semitones");
                add(id(o.fine), "Fine");
                add(id(o.pan), "Pan");
                add(id(o.route), "Output to");
                add(id(o.keytrack), "Key track");
                add(id(o.retrig), "Phase reset");
            }
            PG_KERN => {
                let o = &li.osc[(u / NK).min(NOSC - 1)];
                let k = &o.kern[u % NK];
                let t = format!("K{}.", u % NK + 1);
                for (i, n) in [(k.level, "Level"), (k.src, "Source"), (k.ratio, "Ratio"), (k.fine, "Fine"), (k.pos, "Table pos"), (k.keytrack, "Key track"), (k.pan, "Pan"), (k.mod_src, "Mod from"), (k.mod_type, "Mod type"), (k.mod_amt, "Mod amount"), (k.self_mod, "Feedback"), (k.a, "Attack"), (k.d, "Decay"), (k.s, "Sustain"), (k.r, "Release"), (k.out, "Audible")] {
                    add(id(i), &format!("{t}{n}"));
                }
            }
            PG_MIX => {
                for (i, n) in [(li.ring, "Ring mod"), (li.ring_route, "Ring to"), (li.noise, "Noise"), (li.noise_route, "Noise to"), (li.filt_routing, "Routing"), (li.amp[0], "Amp level"), (li.amp[1], "Amp pan"), (li.amp[2], "Velocity")] {
                    add(id(i), n);
                }
            }
            PG_FILT => {
                if u < 2 {
                    let f = &li.filt[u];
                    let t = format!("F{} ", u + 1);
                    for (i, n) in [(f.model, "Model"), (f.mode, "Mode"), (f.cutoff, "Cutoff"), (f.res, "Resonance"), (f.drive, "Drive"), (f.keytrack, "Key track"), (f.env_amt, "Env 2 amt"), (f.fm_amt, "Osc 1 FM"), (f.pan, "Pan")] {
                        add(id(i), &format!("{t}{n}"));
                    }
                } else {
                    for (k, n) in ["Mode", "A", "B", "Freq", "Mix", "Place"].iter().enumerate() {
                        add(id(li.former[k]), &format!("Former {n}"));
                    }
                }
            }
            PG_ENV => {
                let e = &li.env[u.min(NENV - 1)];
                let t = format!("E{} ", u + 1);
                for (i, n) in [(e.attack, "Attack"), (e.decay, "Decay"), (e.sustain, "Sustain"), (e.release, "Release"), (e.delay, "Delay"), (e.c_attack, "A curve"), (e.c_decay, "D curve"), (e.c_release, "R curve"), (e.looped, "Loop"), (e.key_time, "Key time"), (e.legato, "Legato")] {
                    add(id(i), &format!("{t}{n}"));
                }
            }
            PG_LFO => {
                let e = &li.lfo[u.min(NLFO - 1)];
                let t = format!("LFO{} ", u + 1);
                for (i, n) in [(e.shape, "Shape"), (e.hz, "Rate"), (e.sync, "Sync"), (e.div, "Division"), (e.phase, "Phase"), (e.delay, "Delay"), (e.fade_in, "Fade in"), (e.fade_out, "Fade out"), (e.mode, "Mode"), (e.keytrack, "Key track"), (e.bipolar, "Bipolar"), (e.symmetry, "Symmetry")] {
                    add(id(i), &format!("{t}{n}"));
                }
            }
            PG_KOM => {
                let k = &li.kom;
                for (i, n) in [(k.hz, "Rate"), (k.sync, "Sync"), (k.div, "Division"), (k.blend, "Blend"), (k.warp, "Warp"), (k.slew, "Slew"), (k.jitter, "Jitter"), (k.mode, "Mode")] {
                    add(id(i), &format!("Kom {n}"));
                }
                for i in 0..8 {
                    add(id(k.a[i]), &format!("Kom A{}", i + 1));
                }
                for i in 0..8 {
                    add(id(k.b[i]), &format!("Kom B{}", i + 1));
                }
            }
            PG_MATRIX => {
                for s in u * 3..(u * 3 + 3).min(NSLOT) {
                    for (k, n) in ["Source", "Dest", "Amount", "Via"].iter().enumerate() {
                        add(id(li.slot[s][k]), &format!("M{} {n}", s + 1));
                    }
                }
            }
            PG_FX => {
                let s = u.min(NFX - 1);
                let kind = self.fx_kind(l, s);
                add(id(li.fx[s][0]), &format!("FX{} type", s + 1));
                for k in 0..6 {
                    let name = fx_label(kind, k);
                    if !name.is_empty() {
                        add(id(li.fx[s][1 + k]), &format!("FX{} {name}", s + 1));
                    }
                }
            }
            PG_VOICE => {
                for (k, n) in ["Play mode", "Glide", "Glide always", "Bend range", "Transpose", "Key low", "Key high", "Layer level", "Layer pan", "Unison", "Uni detune", "Uni spread"].iter().enumerate() {
                    add(id(li.play[k]), n);
                }
            }
            PG_ARP => {
                let g = &lay.g;
                for (i, n) in [(g.arp_mode, "Arp mode"), (g.pattern, "Pattern"), (g.octaves, "Octaves"), (g.div, "Rate"), (g.gate, "Gate"), (g.swing, "Swing"), (g.rhythm, "Rhythm"), (g.rhythm_on, "Rhythm on"), (g.latch, "Latch"), (g.vel_fixed, "Fixed vel"), (g.seq_len, "Seq length")] {
                    add(i, n);
                }
            }
            PG_STEPS => {
                let s = &lay.g.steps[u.min(arp::STEPS - 1)];
                let t = format!("S{} ", u + 1);
                for (i, n) in [(s.on, "On"), (s.note, "Note"), (s.vel, "Velocity"), (s.gate, "Gate"), (s.tie, "Tie"), (s.lane[0], "Lane 1"), (s.lane[1], "Lane 2")] {
                    add(i, &format!("{t}{n}"));
                }
            }
            _ => {
                let g = &lay.g;
                for (i, n) in [(g.macros[0], "Macro 1 set"), (g.macros[1], "Macro 2 set"), (g.macros[2], "Macro 3 set"), (g.macros[3], "Macro 4 set"), (g.master, "Master vol"), (g.trim, "Trim"), (g.comp, "Comp amt"), (g.bass, "Bass amt"), (g.layer_mode, "Mode sel"), (g.split, "Split sel")] {
                    add(i, n);
                }
            }
        }
        v
    }

    fn banks(&self) -> usize {
        self.plist().len().div_ceil(WINDOW).max(1)
    }

    fn window(&self, i: usize) -> Option<(usize, String)> {
        let list = self.plist();
        list.get(self.bank.min(self.banks() - 1) * WINDOW + i).cloned()
    }

    fn steps_of(&self, id: usize) -> usize {
        let lay = layout();
        match lay.specs[id].kind {
            Kind::OscP(o, k) => osc_steps(self.osc_model(self.layer_of(id), o), k),
            _ => lay.specs[id].steps(),
        }
    }

    fn id_text(&self, id: usize) -> String {
        let lay = layout();
        let n = self.p.get(id);
        match lay.specs[id].kind {
            Kind::OscP(o, k) => osc_text(self.osc_model(self.layer_of(id), o), k, n),
            _ => lay.specs[id].text(n),
        }
    }

    fn clamp_nav(&mut self) {
        self.page = self.page.min(PAGES - 1);
        self.unit = self.unit.min(units_of(self.page) - 1);
        self.bank = self.bank.min(self.banks() - 1);
    }

    fn set_id_norm(&mut self, id: usize, v: f32) {
        let lay = layout();
        let steps = self.steps_of(id);
        let v = v.clamp(0.0, 1.0);
        let v = if steps > 1 { ((v * (steps - 1) as f32 + 0.5).floor()) / (steps - 1) as f32 } else { v };
        let was = self.p.get(id);
        self.p.set(id, v);
        // a new oscillator model starts from its own sensible settings
        if (v - was).abs() > 1e-6 {
            let l = self.layer_of(id);
            let local = id - lay.lbase[l];
            for o in 0..NOSC {
                if lay.l.osc[o].model == local {
                    let m = lay.specs[id].idx(v);
                    let dp = default_p(m);
                    for k in 0..osc::NP {
                        self.p.set(lay.id(l, lay.l.osc[o].p[k]), dp[k]);
                    }
                }
            }
        }
    }

    fn edit_id(&mut self, id: usize, d: i32) {
        if d == 0 {
            return;
        }
        let steps = self.steps_of(id);
        let cur = self.p.get(id);
        if steps > 1 {
            let i = (cur * (steps - 1) as f32 + 0.5) as i32;
            let n = (i + d.signum()).clamp(0, steps as i32 - 1);
            self.set_id_norm(id, n as f32 / (steps - 1) as f32);
        } else {
            let step = d as f32 * 0.01 * self.sensitivity.get().max(0.01) * 10.0;
            self.set_id_norm(id, cur + step);
        }
    }

    // ---- the control surface
    fn fixed_id(&self, i: usize) -> Option<usize> {
        let g = &layout().g;
        match i {
            C_MASTER => Some(g.master),
            C_MODE => Some(g.layer_mode),
            C_SPLIT => Some(g.split),
            C_COMP => Some(g.comp),
            C_BASS => Some(g.bass),
            x if (C_MACRO..C_MACRO + NMACRO).contains(&x) => Some(g.macros[x - C_MACRO]),
            _ => None,
        }
    }

    fn label(&self, i: usize) -> String {
        if i < C_W {
            return FIXED_NAMES[i].to_string();
        }
        match self.window(i - C_W) {
            Some((_, n)) => n,
            None => "\u{2014}".repeat(i - C_W + 1),
        }
    }

    fn value(&self, i: usize) -> String {
        match i {
            C_PRESET => {
                let (p, n) = self.pos();
                if n == 0 { "none".into() } else { format!("{:02} {}", p + 1, self.item_name(self.cur)) }
            }
            C_CAT => cats()[self.cat.min(cats().len() - 1)].clone(),
            C_LETTER => if self.letter == 0 { "Any".into() } else { ((b'A' + self.letter as u8 - 1) as char).to_string() },
            C_PAGE => names(Names::Pages)[self.page].clone(),
            C_LAYER => ["A", "B"][self.layer].into(),
            C_UNIT => format!("{}/{}", self.unit + 1, units_of(self.page)),
            C_BANK => format!("{}/{}", self.bank + 1, self.banks()),
            C_FAV => if self.is_fav() { "\u{2605} yes".into() } else { "no".into() },
            C_USER => format!("{:02}", self.user_slot + 1),
            C_STORE => if self.status.is_empty() { "turn to store".into() } else { self.status.clone() },
            C_INIT => "turn to init".into(),
            C_JUMP => {
                let (p, n) = self.pos();
                format!("{}/{} \u{b1}{JUMP}", p + 1, n)
            }
            C_RECENT => match self.disk.recent.get(self.recent_pos) {
                Some(&i) => format!("{}/{} {}", self.recent_pos + 1, self.disk.recent.len(), self.item_name(Item::Factory(i))),
                None => "empty".into(),
            },
            C_SEARCH => match self.search {
                0 => "Any".into(),
                n => search_words().get(n - 1).map(|w| w.to_string()).unwrap_or_default(),
            },
            C_BEND => format!("{:+.1} st", (self.p.bend.get() * 2.0 - 1.0) * 2.0),
            C_WHEEL => format!("{:.0}%", self.p.wheel.get() * 100.0),
            x if x >= C_W => match self.window(x - C_W) {
                Some((id, _)) => self.id_text(id),
                None => String::new(),
            },
            _ => {
                let id = self.fixed_id(i).unwrap();
                layout().specs[id].text(self.p.get(id))
            }
        }
    }

    fn norm(&self, i: usize) -> Option<f32> {
        let pos = |v: usize, n: usize| if n < 2 { 0.0 } else { v as f32 / (n - 1) as f32 };
        match i {
            C_PRESET => {
                let (p, n) = self.pos();
                Some(pos(p, n))
            }
            C_CAT => Some(pos(self.cat, cats().len())),
            C_LETTER => Some(pos(self.letter, 27)),
            C_PAGE => Some(pos(self.page, PAGES)),
            C_LAYER => Some(self.layer as f32),
            C_UNIT => Some(pos(self.unit, units_of(self.page))),
            C_BANK => Some(pos(self.bank, self.banks())),
            C_FAV => Some(self.is_fav() as u8 as f32),
            C_USER => Some(pos(self.user_slot, USER_SLOTS)),
            C_STORE | C_INIT | C_JUMP | C_RECENT => None,
            C_SEARCH => Some(pos(self.search, search_words().len() + 1)),
            C_BEND => Some(self.p.bend.get()),
            C_WHEEL => Some(self.p.wheel.get()),
            x if x >= C_W => self.window(x - C_W).map(|(id, _)| self.p.get(id)),
            _ => self.fixed_id(i).map(|id| self.p.get(id)),
        }
    }

    fn steps(&self, i: usize) -> usize {
        match i {
            C_CAT => cats().len(),
            C_LETTER => 27,
            C_SEARCH => search_words().len() + 1,
            C_PAGE => PAGES,
            C_LAYER => 2,
            C_UNIT => units_of(self.page),
            C_BANK => self.banks(),
            C_FAV => 2,
            C_USER => USER_SLOTS,
            C_PRESET => self.pos().1,
            x if x >= C_W => self.window(x - C_W).map_or(0, |(id, _)| self.steps_of(id)),
            C_BEND | C_WHEEL | C_STORE | C_INIT | C_JUMP | C_RECENT => 0,
            _ => self.fixed_id(i).map_or(0, |id| self.steps_of(id)),
        }
    }

    fn do_edit(&mut self, i: usize, d: i32) {
        if d == 0 {
            return;
        }
        let s = d.signum();
        let wrap = |v: usize, n: usize| (v as i32 + s).rem_euclid(n as i32) as usize;
        match i {
            C_PRESET => self.step_preset(d),
            C_CAT => {
                self.cat = wrap(self.cat, cats().len());
                self.keep_visible();
            }
            C_LETTER => {
                self.letter = wrap(self.letter, 27);
                self.keep_visible();
            }
            C_JUMP => self.step_preset(s * JUMP),
            C_RECENT => {
                let n = self.disk.recent.len();
                if n > 0 {
                    self.recent_pos = (self.recent_pos as i32 + s).rem_euclid(n as i32) as usize;
                    self.load_quiet(Item::Factory(self.disk.recent[self.recent_pos]));
                }
            }
            C_SEARCH => {
                self.search = wrap(self.search, search_words().len() + 1);
                self.keep_visible();
            }
            C_PAGE => {
                self.page = wrap(self.page, PAGES);
                self.unit = 0;
                self.bank = 0;
            }
            C_LAYER => self.layer = 1 - self.layer,
            C_UNIT => {
                self.unit = wrap(self.unit, units_of(self.page));
                self.bank = self.bank.min(self.banks() - 1);
            }
            C_BANK => self.bank = wrap(self.bank, self.banks()),
            C_FAV => self.toggle_fav(),
            C_USER => self.user_slot = wrap(self.user_slot, USER_SLOTS),
            C_STORE => self.store_user(),
            C_INIT => {
                let vals = layout().defaults();
                for (k, v) in vals.iter().enumerate() {
                    self.p.vals[k].set(*v);
                }
                self.p.version.fetch_add(1, Ordering::Release);
                self.status = "Initialised".into();
            }
            C_BEND => self.p.bend.set((self.p.bend.get() + d as f32 * 0.01 * self.sensitivity.get().max(0.01) * 10.0).clamp(0.0, 1.0)),
            C_WHEEL => self.p.wheel.set((self.p.wheel.get() + d as f32 * 0.01 * self.sensitivity.get().max(0.01) * 10.0).clamp(0.0, 1.0)),
            x if x >= C_W => {
                if let Some((id, _)) = self.window(x - C_W) {
                    self.edit_id(id, d);
                }
            }
            _ => {
                if let Some(id) = self.fixed_id(i) {
                    self.edit_id(id, d);
                }
            }
        }
        if i != C_STORE && i != C_INIT {
            self.status.clear();
        }
        self.clamp_nav();
    }

    fn keep_visible(&mut self) {
        let v = self.visible();
        if !v.is_empty() && !v.contains(&self.cur) {
            self.load_item(v[0]);
        }
    }

    fn rows(&self) -> Vec<(String, String, bool)> {
        (0..N).map(|i| (self.label(i), self.value(i), false)).collect()
    }
}

impl Program {
    /// Writes this program into a value array.
    pub fn apply(&self, lay: &Layout, vals: &mut [f32]) {
        encode(self, lay, vals);
    }
}

impl PlayHost for TesseraApp {
    fn kit_control_count(&self) -> usize {
        N
    }
    fn kit_label(&self, i: usize) -> String {
        self.label(i.min(N - 1))
    }
    fn kit_value(&self, i: usize) -> String {
        self.value(i.min(N - 1))
    }
    fn kit_norm(&self, i: usize) -> Option<f32> {
        self.norm(i.min(N - 1))
    }
    fn kit_stepped(&self, i: usize) -> bool {
        let i = i.min(N - 1);
        i == C_PRESET || self.steps(i) > 0
    }
    fn kit_steps(&self, i: usize) -> usize {
        let i = i.min(N - 1);
        if i == C_PRESET { 0 } else { self.steps(i) }
    }
    fn kit_edit(&mut self, i: usize, delta: i32) {
        self.do_edit(i.min(N - 1), delta);
    }
    fn kit_reset(&mut self, i: usize) {
        let i = i.min(N - 1);
        let lay = layout();
        match i {
            C_PRESET => {
                let it = self.cur;
                self.load_item(it);
            }
            C_BEND => self.p.bend.set(0.5),
            C_WHEEL => self.p.wheel.set(0.0),
            C_CAT => {
                self.cat = 0;
                self.keep_visible();
            }
            C_LETTER => {
                self.letter = 0;
                self.keep_visible();
            }
            C_SEARCH => {
                self.search = 0;
                self.keep_visible();
            }
            C_JUMP | C_RECENT => {}
            C_PAGE | C_UNIT | C_BANK => {
                if i == C_PAGE {
                    self.page = 0;
                }
                self.unit = 0;
                self.bank = 0;
            }
            C_LAYER => self.layer = 0,
            C_USER => self.user_slot = 0,
            C_FAV | C_STORE | C_INIT => {}
            x if x >= C_W => {
                if let Some((id, _)) = self.window(x - C_W) {
                    self.set_id_norm(id, self.base.get(id).copied().unwrap_or(lay.specs[id].def));
                }
            }
            _ => {
                if let Some(id) = self.fixed_id(i) {
                    self.set_id_norm(id, self.base.get(id).copied().unwrap_or(lay.specs[id].def));
                }
            }
        }
        self.clamp_nav();
    }
    fn kit_set_norm(&mut self, i: usize, v: f32) {
        let i = i.min(N - 1);
        let v = v.clamp(0.0, 1.0);
        let pick = |v: f32, n: usize| ((v * (n.max(2) - 1) as f32) + 0.5) as usize;
        match i {
            C_PRESET => {
                let list = self.visible();
                if !list.is_empty() {
                    let t = list[pick(v, list.len()).min(list.len() - 1)];
                    if t != self.cur {
                        self.load_item(t);
                    }
                }
            }
            C_CAT => {
                self.cat = pick(v, cats().len()).min(cats().len() - 1);
                self.keep_visible();
            }
            C_LETTER => {
                self.letter = pick(v, 27).min(26);
                self.keep_visible();
            }
            C_SEARCH => {
                self.search = pick(v, search_words().len() + 1).min(search_words().len());
                self.keep_visible();
            }
            C_JUMP | C_RECENT => {}
            C_PAGE => {
                self.page = pick(v, PAGES).min(PAGES - 1);
                self.unit = 0;
                self.bank = 0;
            }
            C_LAYER => self.layer = if v > 0.5 { 1 } else { 0 },
            C_UNIT => self.unit = pick(v, units_of(self.page)).min(units_of(self.page) - 1),
            C_BANK => self.bank = pick(v, self.banks()).min(self.banks() - 1),
            C_USER => self.user_slot = pick(v, USER_SLOTS).min(USER_SLOTS - 1),
            C_FAV => {
                if (v > 0.5) != self.is_fav() {
                    self.toggle_fav();
                }
            }
            C_STORE | C_INIT => {}
            C_BEND => self.p.bend.set(v),
            C_WHEEL => self.p.wheel.set(v),
            x if x >= C_W => {
                if let Some((id, _)) = self.window(x - C_W) {
                    self.set_id_norm(id, v);
                }
            }
            _ => {
                if let Some(id) = self.fixed_id(i) {
                    self.set_id_norm(id, v);
                }
            }
        }
        self.clamp_nav();
    }
    fn kit_snapshot(&self) -> serde_json::Value {
        let defaults = layout().defaults();
        let sparse: Vec<(usize, f32)> = (0..self.p.vals.len()).filter(|&i| (self.p.get(i) - defaults[i]).abs() > 1e-6).map(|i| (i, self.p.get(i))).collect();
        serde_json::json!({ "item": match self.cur { Item::Factory(i) => serde_json::json!(["f", i]), Item::User(s) => serde_json::json!(["u", s]) }, "v": sparse })
    }
    fn kit_recall(&mut self, v: &serde_json::Value) {
        let defaults = layout().defaults();
        for (i, d) in defaults.iter().enumerate() {
            self.p.vals[i].set(*d);
        }
        if let Some(a) = v["v"].as_array() {
            for pair in a {
                if let (Some(i), Some(x)) = (pair[0].as_u64(), pair[1].as_f64()) {
                    if (i as usize) < self.p.vals.len() {
                        self.p.vals[i as usize].set((x as f32).clamp(0.0, 1.0));
                    }
                }
            }
        }
        if let (Some(k), Some(n)) = (v["item"][0].as_str(), v["item"][1].as_u64()) {
            self.cur = if k == "u" { Item::User((n as usize).min(USER_SLOTS - 1)) } else { Item::Factory((n as usize).min(presets().len() - 1)) };
        }
        self.p.version.fetch_add(1, Ordering::Release);
    }
    fn kit_line(&self) -> String {
        let (p, n) = self.pos();
        format!("{:02}/{:02} {}", p + 1, n, self.item_name(self.cur))
    }
    fn kit_pad_label(&self, _layer: u8, pad: usize) -> String {
        crate::util::note_name(pad_note(pad, 0) as i32)
    }
    fn kit_pad_color(&self, _layer: u8, pad: usize, held: bool) -> crate::led_output::PadColor {
        use crate::led_output::PadColor;
        if held {
            PadColor::Green
        } else if pad_note(pad, 0) % 12 == 0 {
            PadColor::Blue
        } else {
            PadColor::Off
        }
    }
}

fn rect(f: &mut FrameBuffer, x: i32, y: i32, w: u32, h: u32, c: Rgb565) {
    Rectangle::new(Point::new(x, y), Size::new(w, h)).into_styled(PrimitiveStyle::with_fill(c)).draw(f).ok();
}

fn label_at(f: &mut FrameBuffer, s: &str, x: i32, y: i32, c: Rgb565) {
    Text::new(s, Point::new(x, y), MonoTextStyle::new(&crate::spleen_fonts::SPLEEN_6X12, c)).draw(f).ok();
}

impl TesseraApp {
    fn draw_panel(&self, f: &mut FrameBuffer) {
        f.clear(BG).ok();
        Text::new("TESSERA", Point::new(16, 34), MonoTextStyle::new(&crate::spleen_fonts::SPLEEN_16X32, INK)).draw(f).ok();
        label_at(f, &format!("{}   {} voices", self.kit_line(), self.p.voices.load(Ordering::Relaxed)), 16, 56, DIM);
        label_at(f, &format!("{} \u{b7} layer {} \u{b7} unit {} \u{b7} bank {}", names(Names::Pages)[self.page], ["A", "B"][self.layer], self.unit + 1, self.bank + 1), 16, 74, ACCENT);
        for i in 0..WINDOW {
            let (x, y) = (16 + (i % 3) as i32 * 204, 96 + (i / 3) as i32 * 56);
            rect(f, x, y, 196, 48, Rgb565::new(2, 5, 5));
            let n = self.norm(C_W + i).unwrap_or(0.0);
            rect(f, x, y + 44, (n * 196.0) as u32, 4, ACCENT);
            label_at(f, &self.label(C_W + i).chars().take(30).collect::<String>(), x + 4, y + 14, DIM);
            label_at(f, &self.value(C_W + i).chars().take(30).collect::<String>(), x + 4, y + 34, INK);
        }
        let level = self.p.peak.get().clamp(0.0, 1.0).sqrt();
        rect(f, 16, 330, (level * 600.0) as u32, 6, ACCENT);
    }
}

impl App for TesseraApp {
    fn instrument_settings(&self) -> Vec<crate::app::Setting> {
        kit::settings_of(self)
    }
    /// Every stored value that differs from its default, keyed by name (the window controls are not
    /// a stable list, so the kit's label-based save would lose most of the patch).
    fn presets(&mut self) -> Option<&mut dyn crate::app::PresetSource> {
        Some(self)
    }
    fn instance_params(&self) -> Vec<crate::app::Param> {
        let lay = layout();
        let mut v: Vec<crate::app::Param> = (0..lay.len())
            .filter(|&i| (self.p.get(i) - lay.specs[i].def).abs() > 1e-6)
            .map(|i| crate::app::Param { label: lay.specs[i].key.clone(), value: lay.specs[i].text(self.p.get(i)), norm: Some(self.p.get(i)) })
            .collect();
        v.push(crate::app::Param { label: "item".into(), value: self.item_name(self.cur), norm: Some(match self.cur { Item::Factory(i) => i as f32, Item::User(s) => 1000.0 + s as f32 }) });
        v
    }
    fn restore_params(&mut self, saved: &[crate::app::Param]) {
        let lay = layout();
        for (i, s) in lay.specs.iter().enumerate() {
            self.p.vals[i].set(s.def);
        }
        let index: std::collections::HashMap<&str, usize> = lay.specs.iter().enumerate().map(|(i, s)| (s.key.as_str(), i)).collect();
        for p in saved {
            let Some(n) = p.norm.filter(|v| v.is_finite()) else { continue };
            if p.label == "item" {
                self.cur = if n >= 1000.0 { Item::User(((n - 1000.0) as usize).min(USER_SLOTS - 1)) } else { Item::Factory((n as usize).min(presets().len() - 1)) };
            } else if let Some(&i) = index.get(p.label.as_str()) {
                self.p.vals[i].set(n.clamp(0.0, 1.0));
            }
        }
        self.p.version.fetch_add(1, Ordering::Release);
    }
    fn controller_settings(&self) -> Option<Vec<crate::app::Setting>> {
        Some(self.instrument_settings())
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        kit::adjust_in(self, index, delta)
    }
    fn supports_pad_lock(&self) -> bool {
        true
    }
    fn play_surface(&self) -> bool {
        true
    }
    fn play_column(&self) -> Option<crate::app::PlayColumn> {
        (!self.kit.menu).then(|| self.kit.column(self))
    }
    fn grid_mode_label(&self) -> Option<&'static str> {
        Some(self.kit.layer_label())
    }
    fn toggle_grid_mode(&mut self) {
        self.kit.next_layer();
    }
    fn grid_led_overlay(&self) -> [crate::led_output::PadColor; 16] {
        self.kit.led_overlay(self)
    }
    fn tick(&mut self, input: &Input) {
        if self.dirty {
            self.idle += 1;
            if self.idle > 90 {
                self.dirty = false;
                self.save_disk();
            }
        }
        let mut play = std::mem::take(&mut self.kit);
        let step = play.tick(self, input);
        self.kit = play;
        let mut keyed = step.input.clone();
        keyed.midi_keys = input.midi_keys;
        self.keys.update(&keyed, step.native.is_some(), |p| pad_note(p, 0));
        if step.menu {
            let input = &step.input;
            self.list.navigate_input(input, N, self.nav.get() as i32);
            let sel = self.list.selected.min(N - 1);
            self.kit_edit(sel, input.knob2);
            if input.knob2_press {
                self.kit_reset(sel);
            }
        }
    }
    fn draw(&mut self, f: &mut FrameBuffer) {
        self.draw_panel(f);
    }
    fn slint_extra(&mut self) -> crate::app::SlintExtra {
        if self.kit.menu {
            return crate::app::SlintExtra::None;
        }
        let raw = self.p.output.lock().map(|d| d.clone()).unwrap_or_default();
        let stride = (raw.len() / 240).max(1);
        let trace: Vec<f32> = raw.iter().step_by(stride).take(240).map(|v| v.clamp(-1.0, 1.0)).collect();
        let peak = self.p.peak.get().clamp(0.0, 1.0);
        let db = if peak > 0.0001 { 20.0 * peak.log10() } else { -60.0 };
        let col = self.kit.column(self);
        crate::app::SlintExtra::Rove(crate::app::RoveExtra {
            graph: 0,
            trace,
            kicker: format!("WAVETABLE POLYSYNTH \u{b7} {}", names(Names::Pages)[self.page].to_uppercase()),
            title: self.kit_line(),
            layer: col.layer,
            tag_left: format!("LAYER {}", ["A", "B"][self.layer]),
            tag_right: format!("{} VOICES", self.p.voices.load(Ordering::Relaxed)),
            dials: col.dials,
            footer: format!("{} \u{b7} unit {} \u{b7} bank {}/{}", names(Names::Pages)[self.page], self.unit + 1, self.bank + 1, self.banks()),
            level: ((db + 48.0) / 48.0).clamp(0.0, 1.0),
            level_text: format!("{db:.1} dB"),
            picture_height: 180,
            tall: true,
            ..Default::default()
        })
    }
    fn slint_row_shapes(&self) -> Vec<crate::app::RowShape> {
        crate::app::play_kit::shapes_of(self, &self.slint_rows())
    }
    fn setting_shapes(&self) -> Vec<crate::app::RowShape> {
        let rows: Vec<(String, String, bool)> = self.instrument_settings().into_iter().map(|x| (x.label, x.value, false)).collect();
        crate::app::play_kit::shapes_of(self, &rows)
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        self.rows()
    }
    fn slint_selected(&self) -> usize {
        self.list.selected
    }
    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        if self.taken {
            return None;
        }
        self.taken = true;
        Some(Box::new(Processor {
            p: Arc::clone(&self.p),
            notes: Arc::clone(&self.keys.queue),
            engine: engine::Engine::new(48_000.0),
            arp: Arp::new(),
            patch: Patch::default(),
            arp_p: ArpP::default(),
            seen: 0,
            clock: Clock::shared(),
            beat: 0.0,
            master_prev: 1.0,
            jacks: self.p.jacks.clone(),
            trig: crate::modbus::TrigNote::new(),
            scratch_l: vec![0.0; 128],
            scratch_r: vec![0.0; 128],
            last_arp_mode: 0,
            vals: vec![0.0; self.p.vals.len()],
        }))
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn crate::app::App> {
    Box::new(TesseraApp::new(ctx.named("sensitivity"), ctx.named("nav_speed"), ctx.get(), ctx.get(), ctx.get()))
}
