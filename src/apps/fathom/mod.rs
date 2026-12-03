//! FATHOM: tape loops of unequal length, a cinescape timeline and a very long space.
//!
//! Up to six voices each hold a sparse phrase on a loop of their own length (the lengths sit on a 1/16 s grid, so the
//! loops drift against one another and the exact repeat is a very long way off: the screen says how long). The voices
//! go through three unequal echoes into a two-tank reverb that can ring for two minutes. A scene is an arc of ten to
//! sixty minutes: four lanes (WEATHER, DEPTH, LIGHT, DENSITY) and a few events (MODE, HIT, BREATH, RISE, WASH, HALL,
//! VOID). The platter is the tape: its speed, its angle or a hand on it moves every loop together. docs/FATHOM.md says
//! what each part does, every control with its range, what was measured and what was not.
//!
//! The audio thread (`engine`) only plays back and mixes: phrases are rendered by a worker (`service`) into a tape of
//! atomics (`shared`), and a long take is written by a writer thread (`record`). Nothing on the audio thread
//! allocates, locks, waits for a file or can panic on a setting.

#![allow(dead_code)]

mod control;
pub mod engine;
#[cfg(test)]
mod engine_tests;
mod frame;
pub mod horizon;
pub mod bank;
pub mod model;
pub mod record;
pub mod render;
pub mod service;
pub mod shared;
pub mod space;
#[cfg(test)]
pub(crate) mod tests;
mod slide;
#[cfg(test)]
pub use slide::slide_test_app;
mod ui;

pub use frame::FathomProcessor;

use crate::app::{App, Input, Param, RowShape, ScreenExtra, SlintExtra};
use crate::apps::pedalboard::canvas::Canvas;
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::platter::{Motor, Port, Reading, Sim};
use crate::ui_kit::{self as kit, H, W};
use crate::util::AtomicF32;
use model::*;
use shared::*;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};

pub const NAME: &str = "Fathom";
pub const ID: &str = "fathom";
/// The highlight this app is drawn with when the owner has chosen nothing else.
pub const NATIVE_ACCENT: u32 = 0xCC2C00;
/// The highlight now: the app's own colour, the shared accent when apps follow it, else `NATIVE_ACCENT` (docs/THEME.md).
pub fn accent() -> u32 {
    crate::theme::accent_for(NAME, NATIVE_ACCENT)
}
pub const STATUS_FRAMES: u32 = 90;
pub const TICK_S: f32 = 1.0 / 30.0;
/// A pad held this many frames is a hold (saves a scene, mutes a voice, breathes); a shorter touch is a tap.
pub const HOLD_FRAMES: u32 = 18;
pub const S_LOOPS: usize = 0;
pub const S_SCENE: usize = 1;
pub const S_SPACE: usize = 2;
pub const S_PLATTER: usize = 3;
pub const SCREEN_NAMES: [&str; 4] = ["F1 LOOPS", "F2 SCENE", "F3 SPACE", "F4 PLATTER"];
/// The settings of a voice the LOOPS screen's first dial steps through.
pub const VPARAMS: [usize; 10] = [V_SOURCE, V_LEN, V_PHRASE, V_OFFSET, V_LEVEL, V_PAN, V_OCT, V_PASS, V_AGE, V_REST];
/// What the SPACE screen's tiles are, in the order up and down visit them.
pub const SPACE_ITEMS: [usize; 17] = [G_SIZE, G_DECAY, G_PRE, G_DAMP, G_SWELL, G_SHIMMER, G_FREEZE, G_RMIX, G_E1T, G_E1F, G_E2T, G_E2F, G_E3T, G_E3F, G_TAIL, G_LHAND, G_RHAND];
/// The rows of the SCENE screen: scene chips, length, the four lanes, the events.
pub const SCENE_ROWS: usize = 7;
/// The normal speed of the platter, rpm.
pub const NORMAL_RPM: f32 = 100.0 / 3.0;

/// What the audio processor needs.
pub struct Wiring {
    pub sh: Arc<Shared>,
    pub tape: Arc<Tape>,
    pub mix_level: Arc<AtomicF32>,
    pub ext_mix_level: Arc<AtomicF32>,
    pub bus_mix: Arc<Mutex<Vec<f32>>>,
    /// The ModBus input "Fathom: Light": what the room light is, 0..1 (nothing in this repo makes it: patch a source to it).
    pub light_in: Arc<AtomicF32>,
    /// "Fathom: Weather": added to the weather.
    pub weather_in: Arc<AtomicF32>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Grab {
    None,
    /// A node of a lane (lane, node) is being dragged.
    Node(usize, usize),
    /// An event (index) is being dragged.
    Event(usize),
    /// A slide along a tile's value: the setting.
    Slide(usize),
    /// The speed slider.
    Speed,
    /// A voice row pressed (voice): a short touch selects it.
    Voice(usize),
    Other,
}

pub struct FathomApp {
    pub sh: Arc<Shared>,
    pub tape: Arc<Tape>,
    wiring: Option<Wiring>,
    worker: Option<std::thread::JoinHandle<()>>,
    pub screen: usize,
    pub menu: bool,
    pub focus: usize,
    /// The slide (`slide_kit`, the "Tape" look in `fathom_slide.rs`); `None` gives the old four screens and sheet.
    slide: Option<crate::ui_kit::slide_kit::Slide>,
    pub status: String,
    status_age: u32,
    pub slots: Vec<Scene>,
    pub scene: Scene,
    pub sel_voice: usize,
    pub vparam: usize,
    pub scene_row: usize,
    pub sel_node: Option<usize>,
    pub sel_ev: Option<usize>,
    pub ev_kind: Ev,
    pub space_focus: usize,
    pub hand_raw: [f32; 2],
    pub hand_lag: [f32; 2],
    pub latched: Option<[f32; 2]>,
    hand_gone: [f32; 2],
    prev_grid: [bool; 16],
    pad_held: [u32; 16],
    pad_done: [bool; 16],
    pub sim: Sim,
    device: Arc<Port>,
    own: Arc<Port>,
    pub reading: Reading,
    pub motor: Motor,
    pub drag_mult: f32,
    pub hold_latch: bool,
    was_touched: bool,
    touch_frames: u32,
    pub speed_hist: Vec<f32>,
    hist_acc: u32,
    pub nudge_w: f32,
    grab: Grab,
    down: bool,
    down_frames: u32,
    press_at: (f32, f32),
    moved: bool,
    last_sig: [u64; NV],
    last_global_sig: u64,
    pub armed: bool,
    preset_request: bool,
    /// The preset the LOOPS screen's PRESET value shows (an index into `bank::presets()`).
    pub preset_ix: usize,
    /// The LOOPS screen's PRESET value was tapped last: the dial turns the preset, not the voice's setting.
    pub preset_focus: bool,
    ticked: bool,
    pub frames: u32,
    pub run_serial: u64,
    started: bool,
    pub rec_msg: String,
    scratch: Vec<f32>,
}

impl FathomApp {
    pub fn new(modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>) -> FathomApp {
        let (mix_level, ext_mix_level) = mixer.register(NAME, &modbus);
        let bus_mix = bus.register(NAME);
        bus_mix.lock().unwrap().reserve(16_384);
        let light_in = modbus.register("Fathom: Light");
        let weather_in = modbus.register("Fathom: Weather");
        let sh = Arc::new(Shared::new());
        // a copy of the app keeps its takes in a folder of its own ("fathom-2"), the original in "fathom"
        let key = crate::util::instance::save_key("fathom");
        *sh.rec.dir.lock().unwrap() = Some(crate::apps::sd_browser::sd_root().join("recordings").join(key));
        let tape = Arc::new(Tape::new());
        let wiring = Wiring { sh: Arc::clone(&sh), tape: Arc::clone(&tape), mix_level, ext_mix_level, bus_mix, light_in, weather_in };
        let mut app = FathomApp::build(sh, tape, Some(wiring));
        app.worker = service::spawn(&app.sh, &app.tape);
        app.slide = Some(crate::ui_kit::slide_kit::Slide::new(&crate::apps::fathom_slide::SPEC));
        app
    }

    /// An app with no audio wiring and no worker (the tests render the phrases themselves).
    pub fn bare() -> FathomApp {
        FathomApp::build(Arc::new(Shared::new()), Arc::new(Tape::new()), None)
    }

    fn build(sh: Arc<Shared>, tape: Arc<Tape>, wiring: Option<Wiring>) -> FathomApp {
        let slots = bank::slots();
        let scene = slots[sh.get(G_SCENE) as usize % SLOTS].clone();
        let (device, own) = (Port::shared(), Arc::new(Port::new()));
        let sim = Sim::new();
        own.publish(sim.reading());
        let mut app = FathomApp {
            sh,
            tape,
            wiring,
            worker: None,
            screen: S_LOOPS,
            menu: false,
            focus: 0,
            slide: None,
            status: String::new(),
            status_age: 0,
            slots,
            scene,
            sel_voice: 0,
            vparam: 0,
            scene_row: 0,
            sel_node: None,
            sel_ev: None,
            ev_kind: Ev::Hit,
            space_focus: 0,
            hand_raw: [0.0; 2],
            hand_lag: [0.0; 2],
            latched: None,
            hand_gone: [9.0; 2],
            prev_grid: [false; 16],
            pad_held: [0; 16],
            pad_done: [false; 16],
            sim,
            device,
            own,
            reading: Reading::default(),
            motor: Motor::OFF,
            drag_mult: 1.0,
            hold_latch: false,
            was_touched: false,
            touch_frames: 0,
            speed_hist: vec![1.0; 60],
            hist_acc: 0,
            nudge_w: 0.0,
            grab: Grab::None,
            down: false,
            down_frames: 0,
            press_at: (0.0, 0.0),
            moved: false,
            last_sig: [0; NV],
            last_global_sig: 0,
            armed: true,
            preset_request: false,
            preset_ix: 0,
            preset_focus: false,
            ticked: false,
            frames: 0,
            run_serial: 0,
            started: false,
            rec_msg: String::new(),
            scratch: Vec::new(),
        };
        app.put_scene();
        app.sync_dirty(true);
        app
    }

    pub fn say(&mut self, s: impl Into<String>) {
        self.status = s.into();
        self.status_age = 0;
    }

    /// The scene being worked on goes to the audio thread, and into its slot.
    pub fn put_scene(&mut self) {
        self.scene.sanitise();
        let k = self.sh.get(G_SCENE) as usize % SLOTS;
        self.slots[k] = self.scene.clone();
        self.sh.scene.put(&self.scene);
    }

    /// Loads scene slot `k`; the piece goes on from where it is.
    pub fn load_slot(&mut self, k: usize) {
        let k = k % SLOTS;
        self.sh.t.set(G_SCENE, k as i32);
        self.scene = self.slots[k].clone();
        self.sel_node = None;
        self.sel_ev = None;
        self.put_scene();
    }

    /// Steps the LOOPS screen's PRESET value by `d` and loads that preset: its settings, and its scene slot when it
    /// names one. Settings the preset does not name stay as they are (as the shell's preset sheet does).
    pub fn step_preset(&mut self, d: i32) {
        let all = bank::presets();
        if all.is_empty() {
            return;
        }
        self.preset_ix = (self.preset_ix as i32 + d.signum()).rem_euclid(all.len() as i32) as usize;
        let p = &all[self.preset_ix];
        let mut slot = None;
        for &(i, x) in &p.vals {
            if i == G_SCENE {
                slot = Some(x.max(0) as usize);
            } else {
                self.sh.t.set(i, x);
            }
        }
        if let Some(k) = slot {
            self.load_slot(k);
        }
        self.sync_dirty(false);
        self.say(format!("PRESET {}: {}", self.preset_ix + 1, p.name.to_uppercase()));
    }

    /// The name of the preset the PRESET value shows.
    pub fn preset_name(&self) -> String {
        let all = bank::presets();
        all.get(self.preset_ix % all.len().max(1)).map_or("none".to_string(), |p| p.name.to_string())
    }

    /// A signature of what makes a voice's phrase: when it changes, the phrase is asked for again.
    fn voice_sig(&self, v: usize) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut mix = |x: i64| {
            h ^= x as u64;
            h = h.wrapping_mul(0x100_0000_01b3);
        };
        for k in [V_SOURCE, V_PHRASE, V_OCT, V_SHIFT, V_REST, V_SAMPLE, V_PASS] {
            mix(self.sh.vget(v, k) as i64);
        }
        for k in 0..NCELL {
            mix(self.sh.vget(v, V_DEG + k) as i64);
            mix(self.sh.vget(v, V_PROB + k) as i64);
        }
        // a longer or shorter loop changes how long the phrase may be
        mix((self.sh.phrase_s(v) * 100.0) as i64);
        h
    }

    fn global_sig(&self) -> u64 {
        let mut h: u64 = 0x1234_5678;
        for k in [G_KEY, G_MODE, G_HARM, G_SEED] {
            h = h.wrapping_mul(0x100_0000_01b3) ^ self.sh.get(k) as u64;
        }
        h
    }

    /// Asks for a new phrase where what makes it has changed (`all`: for every voice).
    pub fn sync_dirty(&mut self, all: bool) {
        let g = self.global_sig();
        let gchanged = g != self.last_global_sig;
        self.last_global_sig = g;
        for v in 0..NV {
            let s = self.voice_sig(v);
            if all || gchanged || s != self.last_sig[v] {
                self.last_sig[v] = s;
                self.sh.request(v);
            }
        }
    }

    /// The seed of a run: the setting's when it is locked, else a fresh one.
    fn fresh_seed(&mut self) -> u64 {
        let locked = self.sh.get(G_SEED);
        self.run_serial += 1;
        if locked != 0 {
            locked as u64 * 7919 + 17
        } else {
            let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
            (t ^ self.run_serial.wrapping_mul(0x9E37_79B9_7F4A_7C15)) | 1
        }
    }

    /// Starts the piece from the top: a seed, phrases, the scene clock at zero.
    pub fn restart(&mut self) {
        let seed = self.fresh_seed();
        self.sh.seed.store(seed, Relaxed);
        self.sh.eff_mode.store(-1, Relaxed);
        for v in 0..NV {
            self.sh.link[v].pass.store(0, Relaxed);
        }
        self.sync_dirty(true);
        self.sh.epoch.fetch_add(1, Relaxed);
        self.started = true;
    }

    pub fn toggle_play(&mut self) {
        if self.sh.playing.load(Relaxed) {
            self.sh.playing.store(false, Relaxed);
            self.say("STOPPED: THE TAIL RINGS OUT");
        } else {
            if !self.started || self.sh.out.ended.load(Relaxed) {
                self.restart();
            }
            self.sh.playing.store(true, Relaxed);
            self.say("PLAYING");
        }
    }

    pub fn playing(&self) -> bool {
        self.sh.playing.load(Relaxed)
    }

    pub fn nv(&self) -> usize {
        self.sh.get(G_VOICES) as usize
    }

    /// The tape speed asked for, as a multiple of normal.
    pub fn base_speed(&self) -> f32 {
        self.sh.get(G_SPEED) as f32 / 100.0
    }

    /// Starts or stops the long take (what LONG TAKE says to write; MASTER when it is off).
    pub fn toggle_take(&mut self) {
        if self.sh.rec.running.load(std::sync::atomic::Ordering::Acquire) {
            record::stop(&self.sh.rec);
            let n = self.sh.rec.files.lock().map_or(0, |f| f.len());
            self.rec_msg = format!("TAKE SAVED: {n} FILE{}", if n == 1 { "" } else { "S" });
            self.say(self.rec_msg.clone());
            return;
        }
        let kinds = match self.sh.get(G_TAKE) {
            0 | 1 => 1,
            2 => 2,
            _ => 3,
        };
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        match record::start(&self.sh.rec, kinds, 48_000, stamp) {
            Ok(()) => self.say("RECORDING TO THE CARD"),
            Err(e) => {
                self.rec_msg = e.clone();
                self.say(e.to_uppercase());
            }
        }
    }

    pub fn taking(&self) -> bool {
        self.sh.rec.running.load(std::sync::atomic::Ordering::Acquire)
    }
}

impl Drop for FathomApp {
    fn drop(&mut self) {
        if self.taking() {
            record::stop(&self.sh.rec);
        }
        self.sh.quit.store(true, Relaxed);
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(FathomApp::new(ctx.get(), ctx.get(), ctx.get()))
}
