//! ORRERY: an orrery of rhythm. Up to six rings turn round a middle, each at a ratio of the main tempo; a hit sounds
//! when a ring's hand passes a planet. Rings at different ratios (3 : 4, 5 : 4, 7 : 4 ...) slide against each other and
//! come back exactly together at the least common multiple of their turns. EVOLVE slowly rewires the rings (a seeded,
//! musically constrained mutation: the backbeat stays, the density stays inside bounds, nothing sticks). See
//! docs/ORRERY.md.
//!
//! The rings, the voices and the evolve engine run on the audio thread (`engine.rs`, the rules in `model.rs`); this
//! file is the app around it: rows, pads, stick, presets, kept moments, the saved state and the picture (`ui.rs`).

#![allow(dead_code, deprecated)]

pub mod engine;
pub mod files;
pub mod model;
pub mod snap; // snap
pub mod ui;

#[cfg(test)]
mod engine_tests;
#[cfg(test)]
mod model_tests;
#[cfg(test)]
mod snap_tests; // snap
#[cfg(test)]
pub(crate) mod tests;

use crate::app::{App, Input, Param, RowShape, ScreenExtra, SlintExtra};
use crate::apps::pedalboard::canvas::Canvas;
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::clock::{Clock, Snap, Transport, TransportMode, TRANSPORT_LABEL};
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::led_output::PadColor;
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::presets::bank::{Bank, GPreset};
use engine::*;
use model::*;
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex, OnceLock};
use ui::*;

pub const NAME: &str = "Orrery";
pub const ID: &str = "orrery";
pub const MAXB: usize = 256;
pub const SAVE_EVERY: u32 = 120;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Row {
    Preset,
    Tempo,
    Evolve,
    Swing,
    Ring,
    Sound,
    Ratio,
    Hits,
    Chance,
    Key,
    Volume,
    Sync,
}
pub const ROWS: [Row; 12] = [Row::Preset, Row::Tempo, Row::Evolve, Row::Swing, Row::Ring, Row::Sound, Row::Ratio, Row::Hits, Row::Chance, Row::Key, Row::Volume, Row::Sync];

/// The factory rhythms (`assets/presets/orrery.json`, written by `tools/gen_orrery.py`), read once.
pub fn presets() -> &'static [GPreset] {
    static BANK: OnceLock<Vec<GPreset>> = OnceLock::new();
    BANK.get_or_init(|| Bank::for_app(ID).map(|b| b.presets).unwrap_or_default())
}

/// The music a preset stands for.
pub fn preset_music(i: usize) -> Option<Orrery> {
    presets().get(i).map(|p| Orrery::from_params(&p.values))
}

/// Same rings, evolve, swing, key, seed and tempo (the volume and the sync choice are the player's).
pub fn same_music(a: &Orrery, b: &Orrery) -> bool {
    a.rings == b.rings && a.evolve == b.evolve && a.drift == b.drift && a.swing == b.swing && a.seed == b.seed && a.key == b.key && a.bpm == b.bpm
}

pub struct Wiring {
    pub sh: Arc<Shared>,
    pub transport: Arc<Transport>,
    pub mix_level: Arc<crate::util::AtomicF32>,
    pub ext_mix_level: Arc<crate::util::AtomicF32>,
    pub bus_mix: Arc<Mutex<Vec<f32>>>,
    pub modbus: Arc<ModBus>,
    pub gates: [Option<usize>; RINGS],
    pub evolve_in: Arc<crate::util::AtomicF32>,
    pub swing_in: Arc<crate::util::AtomicF32>,
}

pub struct OrreryApp {
    pub sh: Arc<Shared>,
    pub transport: Arc<Transport>,
    wiring: Option<Wiring>,
    pub focus: usize,
    pub ring: usize,
    pub bpm: u32,
    pub view: View,
    pub flash: [[f32; STEPS]; RINGS],
    last_hit: [u32; RINGS],
    last_mut: u32,
    pub ripple: (usize, f32),
    pub capture_glow: f32,
    pub moments: [Option<Orrery>; MOMENTS],
    next_slot: usize,
    pub preset: Option<usize>,
    /// What the orrery held when the app last saved (a recallable entry at the end of the PRESET row).
    pub last: Option<Orrery>,
    reference: Orrery,
    dir: PathBuf,
    saved_text: String,
    since_save: u32,
    prev_pads: [bool; 16],
    prev_stick: [i8; 2],
    pad_flash: [u8; 16],
    pub status: String,
    status_age: u32,
    pub time: f32,
    last_select: u32,
    pub layout: crate::snap_input::Layout, // snap
    pub snap: snap::SnapState, // snap
    pub frames: u32,
}

impl OrreryApp {
    pub fn new(clock: Arc<Clock>, modbus: Arc<ModBus>, audio_bus: Arc<AudioBus>, mixer_bus: Arc<MixerBus>) -> OrreryApp {
        let sh = Arc::new(Shared::new());
        let transport = Arc::new(Transport::new(clock));
        let (mix_level, ext_mix_level) = mixer_bus.register(NAME, &modbus);
        let bus_mix = audio_bus.register(NAME);
        bus_mix.lock().unwrap().reserve(16_384);
        let evolve_in = modbus.register("Orrery: Evolve");
        let swing_in = modbus.register("Orrery: Swing");
        let mut gates = [None; RINGS];
        for (k, g) in gates.iter_mut().enumerate() {
            *g = modbus.declare_source("", &format!("Orrery: Ring {} Gate", k + 1));
        }
        let wiring = Wiring { sh: Arc::clone(&sh), transport: Arc::clone(&transport), mix_level, ext_mix_level, bus_mix, modbus, gates, evolve_in, swing_in };
        let dir = files::dir_for(&crate::util::instance::save_key(ID));
        OrreryApp::build(sh, transport, Some(wiring), dir)
    }

    /// An app with no audio wiring, saving under `dir` (the tests).
    pub fn bare(dir: PathBuf) -> OrreryApp {
        OrreryApp::build(Arc::new(Shared::new()), Arc::new(Transport::new(Clock::shared())), None, dir)
    }

    fn build(sh: Arc<Shared>, transport: Arc<Transport>, wiring: Option<Wiring>, dir: PathBuf) -> OrreryApp {
        let mut app = OrreryApp {
            sh,
            transport,
            wiring,
            focus: 0,
            ring: 0,
            bpm: DEFAULT_BPM,
            view: View::default(),
            flash: [[0.0; STEPS]; RINGS],
            last_hit: [0; RINGS],
            last_mut: 0,
            ripple: (0, 0.0),
            capture_glow: 0.0,
            moments: [None; MOMENTS],
            next_slot: 0,
            preset: None,
            last: None,
            reference: Orrery::default(),
            dir,
            saved_text: String::new(),
            since_save: 0,
            prev_pads: [false; 16],
            prev_stick: [0; 2],
            pad_flash: [0; 16],
            status: String::new(),
            status_age: 0,
            time: 0.0,
            last_select: 1000,
            layout: snap::ROVE, // snap
            snap: snap::SnapState::default(), // snap
            frames: 0,
        };
        // It always opens empty and silent. What was saved comes back as kept moments, and the last music as the final
        // entry of the PRESET row (LAST SESSION): one step away, never sounding by itself.
        if let Some(sv) = files::load_from(&app.dir) {
            app.moments = sv.moments;
            app.last = if sv.now.active() > 0 { Some(sv.now) } else { None };
        }
        let o = Orrery::default();
        app.load_state(&o, false, false);
        app.reference = o;
        app.saved_text = app.save_text();
        app.view = app.sh.view();
        app
    }

    pub fn say(&mut self, s: impl Into<String>) {
        self.status = s.into();
        self.status_age = 0;
    }

    // ------------------------------------------------------------------------------------------ the state

    /// The music as it is now.
    pub fn state(&self) -> Orrery {
        self.sh.state(self.bpm, self.transport.follows())
    }

    /// Puts `o` into the engine. `keep_volume` / `keep_sync` leave the player's own volume and Own / Follow choice.
    pub fn load_state(&mut self, o: &Orrery, keep_volume: bool, keep_sync: bool) {
        let mut o = *o;
        o.sanitise();
        if keep_volume {
            o.volume = self.sh.volume_pct();
        }
        self.sh.load(&o);
        self.bpm = o.bpm;
        self.transport.set_bpm(o.bpm as f32);
        if !keep_sync {
            self.transport.set_mode(if o.follow { TransportMode::Follow } else { TransportMode::Own });
        }
        self.sh.resync.fetch_add(1, Relaxed);
        if !o.rings[self.ring].on {
            if let Some(k) = (0..RINGS).find(|k| o.rings[*k].on) {
                self.ring = k;
            }
        }
    }

    fn save_text(&self) -> String {
        Save { now: if self.active() > 0 { self.state() } else { self.last.unwrap_or_default() }, moments: self.moments, preset: self.preset.unwrap_or(0), ring: self.ring }.to_text()
    }

    pub fn save(&mut self) {
        let text = self.save_text();
        if text != self.saved_text && files::save_text(&self.dir, &text).is_ok() {
            self.saved_text = text;
        }
        self.since_save = 0;
    }

    pub fn is_empty(&self) -> bool {
        !(0..RINGS).any(|k| self.sh.ring(k).on)
    }
    pub fn active(&self) -> usize {
        (0..RINGS).filter(|k| self.sh.ring(*k).on).count()
    }

    /// True when the music has moved since the preset (or moment) it was loaded from.
    pub fn edited(&self) -> bool {
        !same_music(&self.state(), &self.reference)
    }

    // ------------------------------------------------------------------------------------------ presets and moments

    pub fn preset_ids(&self) -> Vec<usize> {
        let nf = presets().len();
        let mut v: Vec<usize> = (0..nf).collect();
        for (k, m) in self.moments.iter().enumerate() {
            if m.is_some() {
                v.push(nf + k);
            }
        }
        if self.last.is_some() {
            v.push(nf + MOMENTS);
        }
        v
    }

    pub fn preset_name(&self) -> String {
        let nf = presets().len();
        if self.is_empty() {
            return "EMPTY".to_string();
        }
        let base = match self.preset {
            Some(i) if i < nf => presets()[i].name.to_uppercase(),
            Some(i) if i == nf + MOMENTS => "LAST SESSION".to_string(),
            Some(i) => format!("MOMENT {}", i - nf + 1),
            None => "CUSTOM".to_string(),
        };
        let base: String = base.chars().take(18).collect();
        if self.preset.is_some() && self.edited() {
            format!("{}*", base)
        } else {
            base
        }
    }

    pub fn load_preset(&mut self, id: usize) -> bool {
        let nf = presets().len();
        let music = if id < nf {
            preset_music(id)
        } else if id == nf + MOMENTS {
            self.last
        } else {
            self.moments.get(id - nf).copied().flatten()
        };
        let Some(o) = music else { return false };
        self.load_state(&o, true, true);
        self.preset = Some(id);
        self.reference = o;
        self.say(format!("{}", self.preset_name()));
        true
    }

    /// The blank orrery: every ring off, everything else at its default (the volume and SYNC stay the player's).
    pub fn clear(&mut self) {
        let o = Orrery::default();
        self.load_state(&o, true, true);
        self.preset = None;
        self.reference = o;
        self.say("EMPTY: PRESS A PAD TO START");
    }

    /// The PRESET row is a ring of entries: EMPTY, the factory rhythms, the kept moments, LAST SESSION.
    fn preset_slot(&self) -> Option<usize> {
        if self.is_empty() {
            return Some(0);
        }
        let ids = self.preset_ids();
        self.preset.and_then(|p| ids.iter().position(|i| *i == p)).map(|k| k + 1)
    }

    fn step_preset(&mut self, d: i32) {
        let ids = self.preset_ids();
        let n = ids.len() as i32 + 1;
        let to = match self.preset_slot() {
            Some(k) => (k as i32 + d.signum()).rem_euclid(n) as usize,
            None => if d > 0 { 1 } else { ids.len() },
        };
        if to == 0 {
            self.clear();
        } else {
            self.load_preset(ids[to - 1]);
        }
    }

    pub fn capture(&mut self) {
        if self.is_empty() {
            self.say("NOTHING TO KEEP YET");
            return;
        }
        let slot = self.moments.iter().position(|m| m.is_none()).unwrap_or(self.next_slot % MOMENTS);
        self.next_slot = slot + 1;
        self.moments[slot] = Some(self.state());
        self.capture_glow = 1.0;
        self.say(format!("MOMENT {} KEPT", slot + 1));
        self.save();
    }

    pub fn next_moment(&mut self) {
        let nf = presets().len();
        let filled: Vec<usize> = (0..MOMENTS).filter(|k| self.moments[*k].is_some()).collect();
        if filled.is_empty() {
            self.say("NO MOMENTS KEPT YET");
            return;
        }
        let cur = self.preset.and_then(|p| p.checked_sub(nf)).and_then(|k| filled.iter().position(|f| *f == k));
        let to = filled[cur.map_or(0, |c| (c + 1) % filled.len())];
        self.load_preset(nf + to);
    }

    // ------------------------------------------------------------------------------------------ the rings

    pub fn select_ring(&mut self, k: usize) {
        self.ring = k.min(RINGS - 1);
    }

    fn ensure_ring(&mut self) {
        if !self.sh.ring(self.ring).on {
            self.sh.set_ring(self.ring, &starter_ring(self.ring));
        }
    }

    /// Adds the next ring of the plan and selects it.
    pub fn add_ring(&mut self) {
        match (0..RINGS).find(|k| !self.sh.ring(*k).on) {
            Some(k) => {
                self.sh.set_ring(k, &starter_ring(k));
                self.ring = k;
                self.start_if_stopped();
                self.say(format!("RING {} ADDED: {}", k + 1, PLAN[k].sound.name()));
            }
            None => self.say("SIX RINGS IS THE MOST"),
        }
    }

    pub fn drop_ring(&mut self) {
        if self.active() == 0 || !self.sh.ring(self.ring).on {
            return;
        }
        self.sh.set_ring(self.ring, &Ring::OFF);
        self.say(format!("RING {} DROPPED", self.ring + 1));
    }

    pub fn toggle_lock(&mut self) {
        let k = self.ring;
        if !self.sh.ring(k).on {
            return;
        }
        let on = !self.sh.ring(k).lock;
        self.sh.edit_cfg(k, |r| r.lock = on);
        self.say(if on { format!("RING {} LOCKED: EVOLVE LEAVES IT", k + 1) } else { format!("RING {} FREE TO EVOLVE", k + 1) });
    }

    pub fn spin(&mut self, d: i32) {
        let k = self.ring;
        if !self.sh.ring(k).on {
            return;
        }
        self.sh.edit_pat(k, |m, a| (rotl(m, d), rotl(a, d)));
    }

    pub fn reseed(&mut self) {
        let s = (self.sh.seed() * 31 + 17) % 1024;
        self.sh.seed.store(s, Relaxed);
        self.say(format!("NEW SEED {}", s));
    }

    pub fn toggle_evolve(&mut self) {
        let on = self.sh.evolve_pct() > 0;
        self.sh.evolve.store(if on { 0 } else { EVOLVE_ON as u32 }, Relaxed);
        self.say(if on { "EVOLVE OFF" } else { "EVOLVE ON: THE RINGS REWIRE THEMSELVES" });
    }

    fn start_if_stopped(&mut self) {
        if !self.transport.running() && !self.transport.follows() {
            self.transport.start();
        }
    }

    /// A pad (step 0 to 15 of the focused ring) is pressed. On an empty orrery it starts the first ring.
    pub fn press_pad(&mut self, pad: usize, accent: bool) {
        let pad = pad.min(15);
        self.pad_flash[pad] = 8;
        if self.is_empty() {
            self.ring = 0;
            self.sh.set_ring(0, &kick_start(pad));
            self.start_if_stopped();
            self.say("A KICK, TURNING. PADS EDIT IT; R1 ADDS A RING");
            return;
        }
        if !self.sh.ring(self.ring).on {
            self.ensure_ring();
            self.start_if_stopped();
            self.say(format!("RING {}: {}", self.ring + 1, self.sh.ring(self.ring).sound().name()));
            return;
        }
        let k = self.ring;
        let before = self.sh.ring(k);
        let bit = 1u16 << pad;
        let (was_hit, was_acc) = (before.mask & bit != 0, before.accent & bit != 0);
        let mut acc_now = false;
        if accent {
            self.sh.edit_pat(k, |m, a| (m | bit, if was_hit && was_acc { a & !bit } else { a | bit }));
            acc_now = !(was_hit && was_acc);
        } else {
            self.sh.edit_pat(k, |m, a| if was_hit { (m & !bit, a & !bit) } else { (m | bit, a) });
        }
        if !was_hit || accent {
            self.audition(k, pad, acc_now);
        }
        self.start_if_stopped();
    }

    fn audition(&mut self, ring: usize, step: usize, accent: bool) {
        self.sh.aud_what.store(ring as u32 | (step as u32) << 4 | (accent as u32) << 8, Relaxed);
        self.sh.aud_seq.fetch_add(1, Relaxed);
    }

    // ------------------------------------------------------------------------------------------ rows

    pub fn label(&self, r: Row) -> &'static str {
        match r {
            Row::Preset => "PRESET",
            Row::Tempo => "TEMPO",
            Row::Evolve => "EVOLVE",
            Row::Swing => "SWING",
            Row::Ring => "RING",
            Row::Sound => "SOUND",
            Row::Ratio => "RATIO",
            Row::Hits => "HITS",
            Row::Chance => "CHANCE",
            Row::Key => "KEY",
            Row::Volume => "VOLUME",
            Row::Sync => "SYNC",
        }
    }

    pub fn value(&self, r: Row) -> String {
        let sh = &self.sh;
        let ring = sh.ring(self.ring);
        match r {
            Row::Preset => self.preset_name(),
            Row::Tempo => if self.transport.follows() { format!("{} FOLLOW", self.transport.bpm().round() as i32) } else { format!("{} BPM", self.bpm) },
            Row::Evolve => {
                if sh.evolve_pct() == 0 {
                    "OFF".to_string()
                } else if sh.drift() != 0 {
                    format!("{}% {:+}", sh.evolve_pct(), sh.drift())
                } else {
                    format!("{}%", sh.evolve_pct())
                }
            }
            Row::Swing => format!("{}%", sh.swing_pct()),
            Row::Ring => format!("{} {}", self.ring + 1, if ring.on { if ring.lock { "LOCKED" } else { "ON" } } else { "EMPTY" }),
            Row::Sound => if ring.on { ring.sound().name().to_string() } else { "-".to_string() },
            Row::Ratio => if ring.on { ratio_name(ring.ratio as usize) } else { "-".to_string() },
            Row::Hits => if ring.on { format!("{} / 16", ring.hits()) } else { "-".to_string() },
            Row::Chance => if ring.on { format!("{}%", ring.chance) } else { "-".to_string() },
            Row::Key => key_name(sh.key.load(Relaxed).min(24) as u8),
            Row::Volume => format!("{}%", sh.volume_pct()),
            Row::Sync => if self.transport.follows() { "Follow" } else { "Own" }.to_string(),
        }
    }

    pub fn frac(&self, r: Row) -> f32 {
        let sh = &self.sh;
        let ring = sh.ring(self.ring);
        match r {
            Row::Preset => {
                let n = self.preset_ids().len() + 1;
                self.preset_slot().map_or(0.0, |k| k as f32 / (n - 1).max(1) as f32)
            }
            Row::Tempo => (self.bpm as f32 - MIN_BPM as f32) / (MAX_BPM - MIN_BPM) as f32,
            Row::Evolve => sh.evolve_pct() as f32 / 100.0,
            Row::Swing => sh.swing_pct() as f32 / 100.0,
            Row::Ring => self.ring as f32 / (RINGS - 1) as f32,
            Row::Sound => if ring.on { ring.sound as f32 / (N_SOUNDS - 1) as f32 } else { 0.0 },
            Row::Ratio => if ring.on { ring.ratio as f32 / (N_RATIOS - 1) as f32 } else { 0.0 },
            Row::Hits => if ring.on { ring.hits() as f32 / 16.0 } else { 0.0 },
            Row::Chance => if ring.on { ring.chance as f32 / 100.0 } else { 0.0 },
            Row::Key => sh.key.load(Relaxed).min(24) as f32 / 24.0,
            Row::Volume => sh.volume_pct() as f32 / 100.0,
            Row::Sync => self.transport.follows() as u8 as f32,
        }
    }

    /// Changes a row by `d` steps. `coarse` is the second dial: drift on EVOLVE, spin on HITS, bigger steps elsewhere.
    pub fn adjust(&mut self, r: Row, d: i32, coarse: bool) {
        if d == 0 {
            return;
        }
        let d = d.clamp(-8, 8);
        let sh = Arc::clone(&self.sh);
        let k = self.ring;
        match r {
            Row::Preset => self.step_preset(d),
            Row::Tempo => {
                self.bpm = (self.bpm as i32 + d * if coarse { 10 } else { 1 }).clamp(MIN_BPM as i32, MAX_BPM as i32) as u32;
                self.transport.set_bpm(self.bpm as f32);
            }
            Row::Evolve => {
                if coarse {
                    sh.drift.store((sh.drift.load(Relaxed) as i32 + d * 10).clamp(0, 200) as u32, Relaxed);
                } else {
                    sh.evolve.store((sh.evolve_pct() as i32 + d * 5).clamp(0, 100) as u32, Relaxed);
                }
            }
            Row::Swing => sh.swing.store((sh.swing_pct() as i32 + d * if coarse { 20 } else { 5 }).clamp(0, 100) as u32, Relaxed),
            Row::Ring => self.ring = (self.ring as i32 + d.signum()).rem_euclid(RINGS as i32) as usize,
            Row::Sound | Row::Ratio | Row::Hits | Row::Chance if !sh.ring(k).on => self.say(format!("RING {} IS EMPTY: R1 OR A PAD ADDS IT", k + 1)),
            Row::Sound => {
                let n = (sh.ring(k).sound as i32 + d.signum()).rem_euclid(N_SOUNDS as i32) as u8;
                sh.edit_cfg(k, |x| x.sound = n);
            }
            Row::Ratio => {
                let n = (sh.ring(k).ratio as i32 + d.signum()).rem_euclid(N_RATIOS as i32) as u8;
                sh.edit_cfg(k, |x| x.ratio = n);
            }
            Row::Hits => {
                if coarse {
                    self.spin(d.signum());
                } else {
                    let ring = sh.ring(k);
                    let n = (ring.hits() as i32 + d.signum()).clamp(1, 16) as u32;
                    sh.edit_pat(k, |_, a| (euclid(n), a));
                }
            }
            Row::Chance => {
                let n = (sh.ring(k).chance as i32 + d * if coarse { 20 } else { 5 }).clamp(5, 100) as u8;
                sh.edit_cfg(k, |x| x.chance = n);
            }
            Row::Key => sh.key.store((sh.key.load(Relaxed) as i32 + d * if coarse { 2 } else { 1 }).rem_euclid(N_KEYS as i32) as u32, Relaxed),
            Row::Volume => sh.volume.store((sh.volume_pct() as i32 + d * if coarse { 20 } else { 5 }).clamp(0, 100) as u32, Relaxed),
            Row::Sync => {
                let to = if self.transport.follows() { TransportMode::Own } else { TransportMode::Follow };
                self.transport.set_mode(to);
            }
        }
    }

    pub fn reset(&mut self, r: Row) {
        let sh = Arc::clone(&self.sh);
        let k = self.ring;
        match r {
            Row::Preset => self.clear(),
            Row::Tempo => {
                self.bpm = DEFAULT_BPM;
                self.transport.set_bpm(self.bpm as f32);
            }
            Row::Evolve => {
                sh.evolve.store(0, Relaxed);
                sh.drift.store(100, Relaxed);
            }
            Row::Swing => sh.swing.store(0, Relaxed),
            Row::Ring => self.ring = 0,
            Row::Sound => {
                let s = PLAN[k].sound.index() as u8;
                sh.edit_cfg(k, |x| x.sound = s);
            }
            Row::Ratio => {
                let n = PLAN[k].ratio;
                sh.edit_cfg(k, |x| x.ratio = n);
            }
            Row::Hits => {
                if sh.ring(k).on {
                    let m = steps_mask(PLAN[k].steps);
                    sh.edit_pat(k, |_, _| (m, steps_mask(PLAN[k].accents)));
                }
            }
            Row::Chance => sh.edit_cfg(k, |x| x.chance = 100),
            Row::Key => sh.key.store(1, Relaxed),
            Row::Volume => sh.volume.store(DEFAULT_VOLUME as u32, Relaxed),
            Row::Sync => self.transport.set_mode(TransportMode::Own),
        }
    }

    pub fn row(&self) -> Row {
        ROWS[self.focus.min(ROWS.len() - 1)]
    }

    pub fn texts(&self) -> Vec<RowText> {
        ROWS.iter().map(|&r| RowText { label: self.label(r).to_string(), value: self.value(r), frac: self.frac(r) }).collect()
    }

    pub fn hint_line(&self) -> String {
        if !self.status.is_empty() {
            return self.status.clone();
        }
        if self.is_empty() {
            return "PRESS ANY PAD TO START A KICK".to_string();
        }
        if !self.transport.running() && !self.transport.follows() {
            return "PLAY STARTS IT. PADS TOGGLE THE STEPS OF THE RING".to_string();
        }
        format!("RING {}: PADS EDIT IT. R1 ADDS A RING. EVOLVE REWIRES", self.ring + 1)
    }

    // ------------------------------------------------------------------------------------------ the picture

    pub fn paint(&mut self) -> Vec<u8> {
        let on_snap = self.layout.is_snap(); // snap
        let (cw, ch) = if on_snap { (SNAP_W, SNAP_H) } else { (W, H) }; // snap
        let mut c = Canvas::new(cw as usize, ch as usize);
        let rows = self.texts();
        let hint = self.hint_line();
        let key = format!("KEY {}", key_name(self.sh.key.load(Relaxed).min(24) as u8));
        let sc = Scene {
            view: &self.view,
            flash: &self.flash,
            ripple: self.ripple,
            capture: self.capture_glow,
            time: self.time,
            rows: &rows,
            focus: self.focus,
            ring: self.ring,
            hint: &hint,
            shift: self.snap.shift, // snap
            keys: snap::KEYS, // snap
            moments: [self.moments[0].is_some(), self.moments[1].is_some(), self.moments[2].is_some(), self.moments[3].is_some()],
            key_name: &key,
        };
        if on_snap {
            paint_snap(&mut c, &sc); // snap
        } else {
            paint_rove(&mut c, &sc);
        }
        c.px
    }

    pub fn pointer(&mut self, x: f32, y: f32) {
        if x < 0.0 || y < 0.0 {
            return;
        }
        let top = first_row(self.focus, ROWS.len());
        match hit(x, y, top) {
            Some(HitId::Row(i)) if i < ROWS.len() => {
                if self.focus == i {
                    let mid = (ROW_X + ROW_W / 2) as f32;
                    self.adjust(ROWS[i], if x >= mid { 1 } else { -1 }, false);
                } else {
                    self.focus = i;
                }
            }
            Some(HitId::Ring(k)) => self.select_ring(k),
            _ => {}
        }
    }

    fn handle(&mut self, input: &Input) {
        if self.layout.is_snap() {
            crate::snap_input::SnapApp::snap_tick(self, &crate::snap_input::Keys::from_input(input)); // snap
            return; // snap
        } // snap
        let l1 = input.shoulders[0];
        Shared::set_f(&self.sh.hand, input.hands[0].clamp(0.0, 1.0));
        if input.navigation_steps != 0 {
            let n = ROWS.len() as i32;
            self.focus = (self.focus as i32 + input.navigation_steps).rem_euclid(n) as usize;
        }
        let r = self.row();
        if input.nav_select {
            if l1 {
                self.capture();
            } else if self.last_select < 40 {
                for &q in ROWS.iter() {
                    if q != Row::Preset && q != Row::Ring {
                        self.reset(q);
                    }
                }
                self.say("EVERY ROW BACK TO ITS DEFAULT");
            } else {
                self.reset(r);
                self.say("BACK TO ITS DEFAULT");
            }
            self.last_select = 0;
        }
        self.last_select = self.last_select.saturating_add(1);
        if input.dial1() != 0 {
            self.adjust(r, input.dial1(), true);
        }
        if input.dial2() != 0 {
            self.adjust(r, input.dial2(), false);
        }
        // the stick: left / right picks the ring, up / down changes its sound (L1: left / right spins it)
        let q = |v: f32| if v > 0.6 { 1i8 } else if v < -0.6 { -1 } else { 0 };
        let st = [q(input.stick[0]), q(input.stick[1])];
        if st[0] != self.prev_stick[0] && st[0] != 0 {
            if l1 {
                self.spin(st[0] as i32);
            } else {
                self.select_ring((self.ring as i32 + st[0] as i32).rem_euclid(RINGS as i32) as usize);
            }
        }
        if st[1] != self.prev_stick[1] && st[1] != 0 && !l1 {
            self.adjust(Row::Sound, st[1] as i32, false);
        }
        self.prev_stick = st;
        if input.stick_click {
            if l1 {
                self.reseed();
            } else {
                self.toggle_lock();
            }
        }
        if input.shoulder_press[1] {
            if l1 {
                self.drop_ring();
            } else {
                self.add_ring();
            }
        }
        for i in 0..16 {
            if input.grid[i] && !self.prev_pads[i] {
                self.press_pad(i, l1);
            }
        }
        self.prev_pads = input.grid;
    }

    pub fn lights(&self) -> [PadColor; 16] {
        let mut out = [PadColor::Off; 16];
        let rv = &self.view.rings[self.ring];
        let now = ((rv.phase * 16.0) as usize) % 16;
        for i in 0..16 {
            out[i] = if self.pad_flash[i] > 0 {
                PadColor::Red
            } else if rv.ring.on && self.view.running && i == now {
                PadColor::Green
            } else if rv.ring.on && rv.ring.accent >> i & 1 == 1 {
                PadColor::Yellow
            } else if rv.ring.on && rv.ring.mask >> i & 1 == 1 {
                PadColor::Blue
            } else {
                PadColor::Off
            };
        }
        out
    }

    fn follow_view(&mut self) {
        self.view = self.sh.view();
        for k in 0..RINGS {
            let rv = &self.view.rings[k];
            if rv.hit_n != self.last_hit[k] {
                self.last_hit[k] = rv.hit_n;
                self.flash[k][rv.hit_step] = rv.hit_vel.max(0.4);
            }
            for f in self.flash[k].iter_mut() {
                *f *= 0.90;
                if *f < 0.01 {
                    *f = 0.0;
                }
            }
        }
        if self.view.mut_n != self.last_mut {
            self.last_mut = self.view.mut_n;
            self.ripple = (self.view.mut_ring, 1.0);
            self.say(format!("EVOLVE: RING {} {}", self.view.mut_ring + 1, self.view.mut_kind.name()));
        }
        self.ripple.1 = (self.ripple.1 - 0.025).max(0.0);
        self.capture_glow = (self.capture_glow - 0.04).max(0.0);
    }
}

impl App for OrreryApp {
    fn instance_params(&self) -> Vec<Param> {
        let mut o = self.state();
        o.follow = self.transport.follows();
        o.params()
            .into_iter()
            .map(|(label, norm)| {
                let value = if label == TRANSPORT_LABEL { if o.follow { "Follow" } else { "Own" }.to_string() } else { format!("{}", (norm * 100.0).round() as i32) };
                Param { label, value, norm: Some(norm) }
            })
            .collect()
    }
    fn restore_params(&mut self, saved: &[Param]) {
        let list: Vec<(String, f32)> = saved.iter().filter_map(|p| p.norm.filter(|n| n.is_finite()).map(|n| (p.label.clone(), n.clamp(0.0, 1.0)))).collect();
        let mut o = self.state();
        o.apply(&list);
        let keep_sync = !list.iter().any(|(l, _)| l == TRANSPORT_LABEL);
        let keep_vol = !list.iter().any(|(l, _)| l.eq_ignore_ascii_case("volume"));
        self.load_state(&o, keep_vol, keep_sync);
        self.preset = (0..presets().len()).find(|i| preset_music(*i).is_some_and(|m| same_music(&m, &o)));
        self.reference = o;
    }
    fn play_surface(&self) -> bool {
        true
    }
    fn owns_shoulders(&self) -> bool {
        true
    }
    fn hint(&self) -> String {
        "PADS TOGGLE STEPS \u{B7} STICK PICKS RING AND SOUND \u{B7} R1 ADDS A RING \u{B7} L1 + SELECT KEEPS A MOMENT".to_string()
    }
    /// A running orrery keeps playing when the player leaves the app (like the other generative apps).
    fn needs_background_audio(&self) -> bool {
        self.transport.running() || self.view.ringing
    }
    fn running(&self) -> Option<bool> {
        Some(self.transport.running())
    }
    fn transport_action(&self) -> Option<&'static str> {
        Some(if self.transport.running() { "STOP" } else { "PLAY" })
    }
    /// PLAY on an empty orrery starts a kick first, so there is always something to hear.
    fn toggle_running(&mut self) {
        if self.transport.running() {
            self.transport.stop();
        } else {
            if self.is_empty() {
                self.ring = 0;
                self.sh.set_ring(0, &starter_ring(0));
            }
            if !self.transport.follows() {
                self.transport.start();
            }
        }
    }
    fn silence(&mut self) {
        self.transport.stop();
        self.sh.kill.fetch_add(1, Relaxed);
    }
    fn on_enter(&mut self) {}
    fn on_exit(&mut self) {
        self.prev_pads = [false; 16];
        self.prev_stick = [0; 2];
        self.snap.map.reset(); // snap
        self.save();
    }
    fn grid_led_overlay(&self) -> [PadColor; 16] {
        self.lights()
    }
    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        self.pointer(x, y);
    }
    fn slint_extra(&mut self) -> SlintExtra {
        let px = self.paint();
        let (w, h) = if self.layout.is_snap() { (SNAP_W, SNAP_H) } else { (W, H) }; // snap
        SlintExtra::Screen(ScreenExtra { frame_rgba: px, width: w as u32, height: h as u32 })
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        ROWS.iter().map(|&r| (if r == Row::Sync { TRANSPORT_LABEL.to_string() } else { self.label(r).to_string() }, self.value(r), false)).collect()
    }
    fn slint_row_shapes(&self) -> Vec<RowShape> {
        let sh = &self.sh;
        let ring = sh.ring(self.ring);
        let n = self.preset_ids().len() + 1;
        let at = self.preset_slot().unwrap_or(0);
        vec![
            RowShape::choice(at, n.max(2)),
            RowShape::slider(self.bpm as f32, MIN_BPM as f32, MAX_BPM as f32),
            RowShape::Slider(sh.evolve_pct() as f32 / 100.0),
            RowShape::Slider(sh.swing_pct() as f32 / 100.0),
            RowShape::choice(self.ring, RINGS),
            RowShape::choice(ring.sound as usize % N_SOUNDS, N_SOUNDS),
            RowShape::choice(ring.ratio as usize % N_RATIOS, N_RATIOS),
            RowShape::slider(ring.hits() as f32, 0.0, 16.0),
            RowShape::Slider(ring.chance as f32 / 100.0),
            RowShape::choice(sh.key.load(Relaxed).min(24) as usize, N_KEYS),
            RowShape::Slider(sh.volume_pct() as f32 / 100.0),
            RowShape::choice(self.transport.follows() as usize, 2),
        ]
    }
    fn slint_selected(&self) -> usize {
        self.focus.min(ROWS.len() - 1)
    }
    fn reset_row(&mut self, row: usize) -> bool {
        match ROWS.get(row) {
            Some(&r) => {
                self.reset(r);
                true
            }
            None => false,
        }
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        if let Some(&r) = ROWS.get(index) {
            self.focus = index;
            self.adjust(r, delta, delta.abs() > 1);
        }
    }
    fn tick(&mut self, input: &Input) {
        self.frames = self.frames.wrapping_add(1);
        self.time += 1.0 / 60.0;
        if !self.status.is_empty() {
            self.status_age += 1;
            if self.status_age > 180 {
                self.status.clear();
            }
        }
        for f in self.pad_flash.iter_mut() {
            *f = f.saturating_sub(1);
        }
        self.handle(input);
        self.follow_view();
        self.since_save += 1;
        if self.since_save >= SAVE_EVERY {
            self.save();
        }
    }
    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        self.wiring.take().map(|w| Box::new(OrreryProcessor::new(w)) as Box<dyn AudioProcessor>)
    }
    fn draw(&mut self, fb: &mut FrameBuffer) {
        use embedded_graphics::mono_font::MonoTextStyle;
        use embedded_graphics::pixelcolor::Rgb565;
        use embedded_graphics::prelude::*;
        use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
        use embedded_graphics::text::Text;
        let ink = Rgb565::new(28, 56, 28);
        Rectangle::new(Point::new(0, 0), Size::new(WIDTH as u32, HEIGHT as u32)).into_styled(PrimitiveStyle::with_fill(Rgb565::new(0, 1, 3))).draw(fb).ok();
        Text::new(NAME, Point::new(16, 30), MonoTextStyle::new(&crate::spleen_fonts::SPLEEN_16X32, ink)).draw(fb).ok();
        let line = format!("{}   {} rings", self.preset_name(), self.active());
        Text::new(&line, Point::new(16, 60), MonoTextStyle::new(&crate::spleen_fonts::SPLEEN_6X12, ink)).draw(fb).ok();
        Text::new(&self.hint_line(), Point::new(16, 340), MonoTextStyle::new(&crate::spleen_fonts::SPLEEN_6X12, Rgb565::new(12, 24, 16))).draw(fb).ok();
    }
}

pub struct OrreryProcessor {
    w: Wiring,
    eng: Box<Engine>,
    l: [f32; MAXB],
    r: [f32; MAXB],
    mono: [f32; MAXB],
}

impl OrreryProcessor {
    pub fn new(w: Wiring) -> OrreryProcessor {
        OrreryProcessor { w, eng: Engine::new(48_000.0), l: [0.0; MAXB], r: [0.0; MAXB], mono: [0.0; MAXB] }
    }
}

impl AudioProcessor for OrreryProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        let ch = channels.max(1);
        let frames = buffer.len() / ch;
        if frames == 0 {
            return;
        }
        let snap = self.w.transport.snap();
        let master = (self.w.mix_level.get() + self.w.ext_mix_level.get()).clamp(0.0, 2.0);
        Shared::set_f(&self.w.sh.mod_evolve, self.w.evolve_in.get().clamp(0.0, 1.0));
        Shared::set_f(&self.w.sh.mod_swing, self.w.swing_in.get().clamp(0.0, 1.0));
        let mut done = 0;
        while done < frames {
            let n = (frames - done).min(MAXB);
            let sub = Snap { beat: snap.beat_at(done, sample_rate), ..snap };
            self.eng.render(&self.w.sh, &sub, sample_rate, &mut self.l[..n], &mut self.r[..n]);
            for i in 0..n {
                let at = (done + i) * ch;
                if ch == 1 {
                    buffer[at] += (self.l[i] + self.r[i]) * 0.5 * master;
                } else {
                    buffer[at] += self.l[i] * master;
                    buffer[at + 1] += self.r[i] * master;
                }
                self.mono[i] = (self.l[i] + self.r[i]) * 0.5;
            }
            if let Ok(mut b) = self.w.bus_mix.try_lock() {
                if done == 0 {
                    b.clear();
                }
                b.extend_from_slice(&self.mono[..n]);
            }
            done += n;
        }
        for k in 0..RINGS {
            if let Some(idx) = self.w.gates[k] {
                self.w.modbus.set_source(idx, Shared::get_f(&self.w.sh.gate[k]));
            }
        }
        self.w.transport.end_block(frames, sample_rate);
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(OrreryApp::new(Clock::shared(), ctx.get(), ctx.get(), ctx.get()))
}
