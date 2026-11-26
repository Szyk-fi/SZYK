//! Chisel: sculpt sound with the shape of your hand, seen by the two depth sensors as a coarse zone grid.
//!
//! What it really is. Each of the two sensors is modelled on the ams OSRAM TMF8828: a native grid of 3 x 3, 4 x 4,
//! 3 x 6 or 8 x 8 zones (8 x 8 is four interleaved 4 x 4 captures), about 41 x 52 degrees wide in the 4 x 4 and 8 x 8 modes,
//! at 15 frames a second or so. The two windows do not overlap below about 16 cm. From that the app makes a
//! 3D picture in six views (MESH, WIRE, POINTS, HEIGHT, CONTOUR, SCAN), reads a pose from it (height, tilt, a proxy for
//! open or closed, sweeps and pushes) and turns the relief of the hand into a spectrum that plays. A take records the
//! poses and loops them as a source of sound and control.
//!
//! The Rove's firmware has no zone driver yet, so zone data comes from the simulator's sensor MODEL
//! (`zone_sim.rs`), and every picture says SIMULATED SENSOR MODEL while it does. When a driver feeds
//! `Input::zones` (`ControllerState::set_zones`) the same code runs on that data. See docs/DEPTH_IMAGING.md and docs/CHISEL.md.
//!
//! The sound runs on the audio thread (`engine.rs`); the rules are in `model.rs`; the painting is in `views.rs`, `ui.rs` and
//! `gfx.rs`. The SNAP has no depth sensors, so Chisel has no SNAP layout.

#![allow(dead_code)]

pub mod engine;
pub mod gfx;
pub mod model;
pub mod ui;
pub mod views;

#[cfg(test)]
pub(crate) mod tests;

use crate::app::music_scales::ROOT_NAMES;
use crate::app::{App, Input, Param, RowShape, ScreenExtra, SlintExtra};
use crate::apps::pedalboard::canvas::{Canvas, Fnt};
use crate::apps::vantage::model::{note_name, scale_label};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::note_bus::{NoteBus, NoteOut, NoteRoute};
use crate::util::AtomicF32;
use crate::zone_sim::{Ambient, ModelCfg, Scene, Shape, ZoneSim};
use crate::zones::*;
use engine::*;
use model::*;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};
use ui::*;
use views::*;

pub const NAME: &str = "Chisel";
pub const ID: &str = "chisel";
pub const STATUS_FRAMES: u32 = 150;
/// The screen ticks at about this rate.
pub const TICK_S: f32 = 1.0 / 60.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Row {
    P(usize),
    Plays,
    Inst(usize),
}

/// The sheet's rows, in pages of at most twelve: SENSING, SOUND, TAKES.
pub const PAGES: [(usize, usize); 3] = [(0, 12), (12, 12), (24, 2)];
pub const ROWS: [Row; 26] = [
    Row::P(P_GRID),
    Row::P(P_BUDGET),
    Row::P(P_DMODE),
    Row::P(P_AMBIENT),
    Row::P(P_XTALK),
    Row::P(P_NOISE),
    Row::P(P_REACH),
    Row::P(P_SMOOTH),
    Row::P(P_STAGE),
    Row::P(P_GHOST),
    Row::P(P_DISPLAY),
    Row::P(P_VIEW),
    Row::P(P_MAP),
    Row::P(P_SCALE),
    Row::P(P_ROOT),
    Row::P(P_LOW),
    Row::P(P_RANGE),
    Row::P(P_GLIDE),
    Row::P(P_BRIGHT),
    Row::P(P_TILT),
    Row::P(P_WIDTH),
    Row::P(P_ECHO),
    Row::P(P_SPACE),
    Row::P(P_GEST),
    Row::Plays,
    Row::P(P_TAKE),
];
pub const PAGE_TITLES: [&str; 3] = ["SENSING", "SOUND", "TAKES"];

pub fn page_of(row: usize) -> usize {
    PAGES.iter().position(|(a, n)| row >= *a && row < a + n).unwrap_or(0)
}

/// What the audio thread is given.
pub struct Wiring {
    pub sh: Arc<Shared>,
    pub mix_level: Arc<AtomicF32>,
    pub ext_mix_level: Arc<AtomicF32>,
    pub bus_mix: Arc<Mutex<Vec<f32>>>,
    pub notes: NoteOut,
    pub modbus: Arc<ModBus>,
    pub src: [usize; 6],
    pub cv: [Arc<AtomicF32>; 2],
}

pub struct ChiselApp {
    pub sh: Arc<Shared>,
    wiring: Option<Wiring>,
    route: NoteRoute,
    /// The simulator's sensor model and the virtual scene it looks at (used only when no real zone data arrives).
    pub sim: ZoneSim,
    pub frame: Frame,
    pub raw: Pose,
    /// The pose the screen shows and the sound follows (smoothed).
    pub pose: Pose,
    /// The pose that is actually played: the live one, a frozen one, or the take.
    pub eff: Pose,
    pub model_src: bool,
    readings: [Option<ZoneReading>; 2],
    seen_seq: [u32; 2],
    since_new: f32,
    last_present_t: f32,
    pub trail: Trail,
    pub scan: ScanMap,
    gest: Gestures,
    pub last_gesture: Option<(Gesture, f32)>,
    pub take: Take,
    pub frozen: Option<Pose>,
    rec_tick: u32,
    pub cam_yaw: f32,
    pub cam_pitch: f32,
    /// Where the camera looks and how close: it follows what the sensors see.
    cam_tgt: [f32; 3],
    cam_zoom: f32,
    pub focus: usize,
    pub menu: bool,
    pub status: String,
    status_age: u32,
    down: bool,
    grab: Option<HitId>,
    last_ptr: (f32, f32),
    pub auto: bool,
    pub t: f32,
    armed: bool,
    preset_request: bool,
    last_select: u32,
    pub frames: u32,
    /// New zone scans seen so far (for tests and the caption).
    pub scans: u32,
}

impl ChiselApp {
    pub fn new(modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>, notes: Option<Arc<NoteBus>>) -> ChiselApp {
        let (mix_level, ext_mix_level) = mixer.register(NAME, &modbus);
        let bus_mix = bus.register(NAME);
        bus_mix.lock().unwrap().reserve(16_384);
        let cv = [modbus.register("Chisel: Space"), modbus.register("Chisel: Brightness")];
        let names = ["V/Oct Out", "Gate Out", "Height", "Tilt", "Open", "Take"];
        let src = std::array::from_fn(|i| modbus.declare_source(ID, &format!("{NAME}: {}", names[i])).unwrap_or(usize::MAX));
        let (route, out) = NoteRoute::new(notes, NAME, ID, true);
        let sh = Arc::new(Shared::new());
        let wiring = Wiring { sh: Arc::clone(&sh), mix_level, ext_mix_level, bus_mix, notes: out, modbus, src, cv };
        ChiselApp::build(sh, Some(wiring), route)
    }

    /// An app with no audio wiring (the tests build their own engine on its link).
    pub fn bare() -> ChiselApp {
        let (route, _out) = NoteRoute::new(None, NAME, ID, true);
        ChiselApp::build(Arc::new(Shared::new()), None, route)
    }

    fn build(sh: Arc<Shared>, wiring: Option<Wiring>, route: NoteRoute) -> ChiselApp {
        let cfg = model_cfg(|i| sh.get(i));
        ChiselApp {
            sh,
            wiring,
            route,
            sim: ZoneSim::new(cfg, 0x5EED_1234),
            frame: Frame::default(),
            raw: Pose::default(),
            pose: Pose::default(),
            eff: Pose::default(),
            model_src: true,
            readings: [None; 2],
            seen_seq: [0; 2],
            since_new: 0.0,
            last_present_t: -100.0,
            trail: Trail::new(),
            scan: ScanMap::new(),
            gest: Gestures::default(),
            last_gesture: None,
            take: Take::new(),
            frozen: None,
            rec_tick: 0,
            cam_yaw: -0.45,
            cam_pitch: 0.95,
            cam_tgt: [0.0, 0.0, 16.0],
            cam_zoom: 9.0,
            focus: 0,
            menu: false,
            status: String::new(),
            status_age: 0,
            down: false,
            grab: None,
            last_ptr: (0.0, 0.0),
            auto: false,
            t: 0.0,
            armed: true,
            preset_request: false,
            last_select: 1000,
            frames: 0,
            scans: 0,
        }
    }

    pub fn say(&mut self, s: impl Into<String>) {
        self.status = s.into();
        self.status_age = 0;
    }

    // ------------------------------------------------------------------ the rows

    pub fn label(&self, r: Row) -> String {
        match r {
            Row::P(i) => {
                let l = DEFS[i].label;
                if matches!(i, P_AMBIENT | P_XTALK | P_NOISE | P_GHOST | P_STAGE) {
                    format!("{l} (model)")
                } else {
                    l.to_string()
                }
            }
            Row::Plays => "Plays".to_string(),
            Row::Inst(i) => format!("  {}", self.route.settings().get(i).map_or(String::new(), |s| s.label.clone())),
        }
    }

    pub fn show(&self, i: usize) -> String {
        let v = self.sh.get(i);
        let pick = |names: &[&str]| names[(v.max(0) as usize).min(names.len() - 1)].to_string();
        let onoff = |v: i32| if v != 0 { "ON" } else { "OFF" }.to_string();
        match i {
            P_GRID => Grid::from_index(v).label().to_string(),
            P_BUDGET => format!("{}K PULSES", ITERS_K[v.clamp(0, 4) as usize]),
            P_DMODE => DistMode::from_index(v).label().to_string(),
            P_AMBIENT => Ambient::from_index(v).label().to_string(),
            P_XTALK => pick(&XTALKS),
            P_NOISE => pick(&NOISES),
            P_REACH => format!("{v} CM"),
            P_SMOOTH => v.to_string(),
            P_VIEW => pick(&VIEWS),
            P_DISPLAY | P_GHOST | P_STAGE | P_GEST => onoff(v),
            P_MAP => pick(&MAPS),
            P_SCALE => scale_label(v),
            P_ROOT => ROOT_NAMES[v.rem_euclid(12) as usize].to_string(),
            P_LOW => note_name(v),
            P_RANGE => format!("{v} OCT"),
            P_GLIDE => format!("{:.0} MS", [0.0f32, 5.0, 10.0, 20.0, 40.0, 80.0, 150.0, 250.0, 400.0, 700.0][v.clamp(0, 9) as usize]),
            P_BRIGHT | P_TILT | P_WIDTH | P_ECHO | P_SPACE => format!("{}%", v * 10),
            P_TAKE => format!("{:.0} S", TAKE_SECS[v.clamp(0, 3) as usize]),
            _ => v.to_string(),
        }
    }

    pub fn value(&self, r: Row) -> String {
        match r {
            Row::P(i) => self.show(i),
            Row::Plays => self.route.label(),
            Row::Inst(i) => self.route.settings().get(i).map_or(String::new(), |s| s.value.clone()),
        }
    }

    pub fn frac(&self, r: Row) -> f32 {
        match r {
            Row::P(i) => self.sh.t.norm(i),
            _ => 0.0,
        }
    }

    pub fn adjust(&mut self, r: Row, d: i32, coarse: bool) {
        if d == 0 {
            return;
        }
        let n = d.abs().min(8);
        match r {
            Row::P(i) => {
                for _ in 0..n {
                    if coarse && i == P_LOW {
                        self.sh.t.set(i, self.sh.get(i) + 12 * d.signum());
                    } else {
                        self.sh.t.nudge(i, d);
                    }
                }
            }
            Row::Plays => self.route.step(d.signum()),
            Row::Inst(i) => self.route.adjust(i, d.signum()),
        }
    }

    pub fn reset(&mut self, r: Row) {
        match r {
            Row::P(i) => self.sh.t.reset(i),
            Row::Plays => self.route.reset(),
            Row::Inst(_) => {}
        }
    }

    pub fn list(&self) -> Vec<Row> {
        let mut v = vec![Row::Plays];
        v.extend((0..self.route.settings().len()).map(Row::Inst));
        v.extend(ROWS.iter().copied().filter(|r| *r != Row::Plays));
        v
    }

    pub fn row(&self) -> Row {
        ROWS[self.focus.min(ROWS.len() - 1)]
    }

    pub fn page(&self) -> usize {
        page_of(self.focus)
    }

    fn page_texts(&self) -> Vec<RowText> {
        let (a, n) = PAGES[self.page()];
        ROWS[a..a + n].iter().map(|&r| RowText { label: self.label(r), value: self.value(r), frac: self.frac(r) }).collect()
    }

    pub fn view(&self) -> usize {
        self.sh.get(P_VIEW).clamp(0, 5) as usize
    }

    pub fn set_view(&mut self, v: usize) {
        self.sh.t.set(P_VIEW, v as i32);
    }

    pub fn stage_on(&self) -> bool {
        self.model_src && self.sh.get(P_STAGE) != 0
    }

    pub fn reach(&self) -> f32 {
        self.sh.get(P_REACH) as f32
    }

    // ------------------------------------------------------------------ the virtual scene (the simulator's stage)

    fn drag(&mut self, id: HitId, x: f32, y: f32) {
        let unit = |r: (i32, i32, i32, i32)| (((x - r.0 as f32) / r.2 as f32).clamp(0.0, 1.0), ((y - r.1 as f32) / r.3 as f32).clamp(0.0, 1.0));
        let sc = &mut self.sim.scene;
        match id {
            HitId::Pos => {
                let (u, v) = unit(stage::POS);
                sc.pos[0] = -24.0 + 48.0 * u;
                sc.pos[1] = 15.0 - 30.0 * v;
            }
            HitId::Height => {
                let (_, v) = unit(stage::HEIGHT);
                sc.pos[2] = 70.0 - 66.0 * v;
            }
            HitId::Tilt => {
                let (u, v) = unit(stage::TILT);
                sc.roll = (u - 0.5) * 1.4;
                sc.pitch = (v - 0.5) * 1.4;
            }
            HitId::Open => {
                let (_, v) = unit(stage::OPEN);
                sc.open = 1.0 - v;
            }
            _ => return,
        }
        self.auto = false;
    }

    pub fn scene_mut(&mut self) -> &mut Scene {
        &mut self.sim.scene
    }

    // ------------------------------------------------------------------ touch

    pub fn pointer(&mut self, x: f32, y: f32) {
        if x < 0.0 || y < 0.0 {
            self.down = false;
            self.grab = None;
            return;
        }
        let first = !self.down;
        self.down = true;
        if !first {
            if let Some(g) = self.grab {
                match g {
                    HitId::Plot => {
                        let (dx, dy) = (x - self.last_ptr.0, y - self.last_ptr.1);
                        self.cam_yaw += dx * 0.012;
                        self.cam_pitch = (self.cam_pitch - dy * 0.008).clamp(0.2, 1.5);
                    }
                    HitId::Pos | HitId::Height | HitId::Tilt | HitId::Open => self.drag(g, x, y),
                    _ => {}
                }
            }
            self.last_ptr = (x, y);
            return;
        }
        self.last_ptr = (x, y);
        let rows_on_page = PAGES[self.page()].1;
        let scan_view = self.view() == 5;
        for hit in hits(self.menu, self.stage_on(), scan_view, rows_on_page) {
            if !hit.contains(x, y) {
                continue;
            }
            match hit.id {
                HitId::Tab(i) => self.set_view(i),
                HitId::Map => self.adjust(Row::P(P_MAP), 1, false),
                HitId::Menu => self.menu = true,
                HitId::Plot => self.grab = Some(HitId::Plot),
                HitId::Obj(i) => {
                    self.sim.scene.shape = Shape::from_index(i);
                    self.say(format!("MODEL: {}", Shape::from_index(i).label()));
                }
                HitId::Pos | HitId::Height | HitId::Tilt | HitId::Open => {
                    self.grab = Some(hit.id);
                    self.drag(hit.id, x, y);
                }
                HitId::Auto => {
                    self.auto = !self.auto;
                    self.say(if self.auto { "MODEL: AUTO MOTION" } else { "MODEL: YOUR HAND" });
                }
                HitId::Flat => {
                    let s = &mut self.sim.scene;
                    s.roll = 0.0;
                    s.pitch = 0.0;
                    s.yaw = 0.0;
                    s.open = 1.0;
                    self.auto = false;
                }
                HitId::StageToggle => self.adjust(Row::P(P_STAGE), 1, false),
                HitId::Freeze => self.toggle_freeze(),
                HitId::Rec => self.toggle_rec(),
                HitId::Loop => self.toggle_loop(),
                HitId::ClearScan => {
                    self.scan.clear();
                    self.say("SCAN CLEARED");
                }
                HitId::Row(i) => {
                    let (a, _) = PAGES[self.page()];
                    let g = a + i;
                    if self.focus == g {
                        let (rx, _, rw, _) = row_rect(i);
                        let mid = (rx + rw / 2) as f32;
                        self.adjust(ROWS[g], if x >= mid { 1 } else { -1 }, false);
                    } else {
                        self.focus = g;
                    }
                }
                HitId::Page => {
                    let next = (self.page() + 1) % PAGES.len();
                    self.focus = PAGES[next].0;
                }
                HitId::Presets => self.preset_request = true,
                HitId::ClearTake => {
                    self.take.clear();
                    self.say("TAKE CLEARED");
                }
                HitId::Close => self.menu = false,
            }
            return;
        }
    }

    // ------------------------------------------------------------------ transport

    pub fn toggle_freeze(&mut self) {
        if self.frozen.take().is_some() {
            self.say("LIVE AGAIN");
        } else if self.eff.present {
            self.frozen = Some(self.eff);
            self.say("FROZEN: THE SOUND HOLDS THIS SHAPE");
        } else {
            self.say("NOTHING TO FREEZE: NO HAND IN RANGE");
        }
    }

    pub fn toggle_rec(&mut self) {
        if self.take.recording {
            let ok = self.take.stop_recording();
            if ok {
                let s = self.take.seconds();
                self.say(format!("TAKE KEPT: {s:.1} S"));
            } else {
                self.say("TOO SHORT: HOLD A HAND OVER THE SENSORS");
            }
        } else {
            self.take.set_seconds(TAKE_SECS[self.sh.get(P_TAKE).clamp(0, 3) as usize]);
            self.take.start_recording();
            self.say("RECORDING");
        }
    }

    pub fn toggle_loop(&mut self) {
        if self.take.playing {
            self.take.playing = false;
            self.say("LOOP OFF");
        } else if self.take.start_playing() {
            self.say("LOOPING THE TAKE");
        } else {
            self.say("RECORD A TAKE FIRST");
        }
    }

    // ------------------------------------------------------------------ the frame

    /// What the model has to be told, from the settings.
    fn model_cfg(&self) -> ModelCfg {
        model_cfg(|i| self.sh.get(i))
    }

    /// Takes the zone data of this frame: real if the input carries any, else the simulator's model.
    fn sense(&mut self, input: &Input) {
        let hw = input.zones.iter().any(|z| z.is_some());
        self.model_src = !hw;
        if hw {
            self.readings = input.zones;
            return;
        }
        let cfg = self.model_cfg();
        if self.sim.cfg() != cfg {
            self.sim.set_cfg(cfg);
        }
        if self.auto {
            let shape = self.sim.scene.shape;
            self.sim.scene = auto_scene(self.t, shape);
        }
        // the sensor strips of the frame and the O and P keys put the virtual hand over a sensor
        let h = input.hands;
        if self.armed && (h[0] > 0.0 || h[1] > 0.0) {
            let (c, x) = if h[0] > 0.0 && h[1] > 0.0 { (h[0].max(h[1]), 0.0) } else if h[0] > 0.0 { (h[0], -8.0) } else { (h[1], 8.0) };
            let c = if c.is_finite() { c.clamp(0.0, 1.0) } else { 0.0 };
            self.sim.scene.pos = [x, 0.0, 6.0 + (1.0 - c) * 40.0];
            self.auto = false;
        }
        // a pad or a MIDI key, for a player with no sensors: the model hand goes over the right sensor, higher for a higher pad or key
        let pad = (0..16usize).filter(|i| self.armed && input.grid[*i]).min_by_key(|i| crate::pad_order::rank(*i));
        let key = (0..128usize).find(|n| self.armed && input.midi_keys.0[*n] > 0);
        let up = match (pad, key) {
            (Some(i), _) => Some(crate::pad_order::rank(i) as f32 / 15.0),
            (None, Some(n)) => Some((n as f32 - 36.0).clamp(0.0, 48.0) / 48.0),
            _ => None,
        };
        if let Some(u) = up {
            self.sim.scene.pos = [8.0, 0.0, 8.0 + (1.0 - u) * 36.0];
            self.auto = false;
        }
        self.readings = self.sim.advance(TICK_S * 1000.0);
    }

    fn handle(&mut self, input: &Input) {
        let sh = Arc::clone(&self.sh);
        self.armed = !input.performance_off;
        sh.armed.store(self.armed, Relaxed);
        if !self.armed {
            self.grab = None;
        }
        self.sense(input);
        let dt = TICK_S;
        let reach = self.reach();
        // a new scan?
        let seq = [self.readings[0].map_or(0, |r| r.seq), self.readings[1].map_or(0, |r| r.seq)];
        let have = self.readings.iter().any(|r| r.is_some());
        if have && seq != self.seen_seq {
            self.seen_seq = seq;
            self.frame = Frame::build(&self.readings);
            self.raw = pose_of(&self.frame, reach);
            self.since_new = 0.0;
            self.scans += 1;
            self.trail.push(&self.frame);
            if self.raw.present {
                self.scan.add(&self.frame, reach);
                self.last_present_t = self.t;
            }
            if self.armed && sh.get(P_GEST) != 0 {
                if let Some(g) = self.gest.update(&self.raw, self.t) {
                    self.on_gesture(g);
                }
            }
        } else {
            self.since_new += dt;
        }
        if !have {
            self.frame = Frame::default();
            self.raw = Pose::default();
        }
        // a sensor that went quiet (a real one that stopped scanning) is no hand
        let frame_s = self.frame.rate_hz.max(0.2).recip();
        let hold = (frame_s * 1.6).max(0.25);
        let fresh = self.since_new < hold.max(0.6) && (self.t - self.last_present_t) < hold;
        let mut target = self.raw;
        target.present = self.raw.present && fresh || (self.t - self.last_present_t) < hold && self.since_new < hold.max(0.6);
        if !self.armed {
            target.present = false;
        }
        let tau = 0.02 + sh.get(P_SMOOTH) as f32 * 0.035;
        self.pose.approach(&target, 1.0 - (-dt / tau).exp());
        // what is played
        self.take.set_seconds(TAKE_SECS[sh.get(P_TAKE).clamp(0, 3) as usize]);
        if self.take.recording {
            self.rec_tick += 1;
            if self.rec_tick % 2 == 0 {
                let p = self.pose;
                self.take.push(&p);
                if !self.take.recording {
                    let s = self.take.seconds();
                    self.say(format!("TAKE FULL: {s:.1} S"));
                }
            }
        }
        self.eff = if let Some(f) = self.frozen {
            f
        } else if self.take.playing {
            self.take.play(dt)
        } else {
            self.pose
        };
        if !self.armed {
            self.eff.present = false;
        }
        self.frame_camera();
        self.publish();
        // keys
        if input.shoulder_press[1] {
            self.menu = !self.menu;
        }
        if input.stick_click {
            self.toggle_rec();
        }
        if self.menu {
            if input.navigation_steps != 0 {
                let n = ROWS.len() as i32;
                self.focus = (self.focus as i32 + input.navigation_steps.signum()).rem_euclid(n) as usize;
            }
            let r = self.row();
            if input.nav_select {
                if self.last_select < 40 {
                    for &q in ROWS.iter() {
                        self.reset(q);
                    }
                    self.say("EVERYTHING BACK TO ITS DEFAULT");
                } else {
                    self.reset(r);
                    self.say("BACK TO ITS DEFAULT");
                }
                self.last_select = 0;
            }
            if input.dial1() != 0 {
                self.adjust(r, input.dial1(), true);
            }
            if input.dial2() != 0 {
                self.adjust(r, input.dial2(), false);
            }
        } else {
            if input.stick[0].abs() > 0.1 {
                self.cam_yaw += input.stick[0] * 0.03;
            }
            if input.stick[1].abs() > 0.1 {
                self.cam_pitch = (self.cam_pitch + input.stick[1] * 0.02).clamp(0.2, 1.5);
            }
            if input.dial2() != 0 {
                let v = (self.view() as i32 + input.dial2().signum()).rem_euclid(6) as usize;
                self.set_view(v);
            }
            if input.dial1() != 0 {
                self.adjust(Row::P(P_MAP), input.dial1().signum(), false);
            }
            if input.navigation_steps != 0 {
                self.adjust(Row::P(P_SCALE), -input.navigation_steps.signum(), false);
            }
            if input.nav_select {
                self.toggle_freeze();
            }
        }
        self.last_select = self.last_select.saturating_add(1);
    }

    /// Moves the camera to look at what the sensors see, and closer when it is small.
    fn frame_camera(&mut self) {
        let (mut sum, mut n) = ([0.0f32; 3], 0.0f32);
        for s in 0..2 {
            for k in 0..self.frame.grid[s].zones() {
                let c = &self.frame.cells[s][k];
                if c.ok {
                    for a in 0..3 {
                        sum[a] += c.p[a];
                    }
                    n += 1.0;
                }
            }
        }
        let (want_t, want_s) = if n >= 3.0 {
            let m = [sum[0] / n, sum[1] / n, sum[2] / n];
            let mut r2 = 0.0f32;
            for s in 0..2 {
                for k in 0..self.frame.grid[s].zones() {
                    let c = &self.frame.cells[s][k];
                    if c.ok {
                        r2 = r2.max((c.p[0] - m[0]).powi(2) + (c.p[1] - m[1]).powi(2) + (c.p[2] - m[2]).powi(2));
                    }
                }
            }
            (m, (150.0 / r2.sqrt().max(7.0)).clamp(8.0, 20.0))
        } else {
            ([0.0, 0.0, 16.0], 9.0)
        };
        let k = 0.06;
        for a in 0..3 {
            self.cam_tgt[a] += (want_t[a] - self.cam_tgt[a]) * k;
        }
        self.cam_zoom += (want_s - self.cam_zoom) * k;
    }

    fn on_gesture(&mut self, g: Gesture) {
        self.last_gesture = Some((g, 0.0));
        let oct = self.sh.octave.load(Relaxed);
        match g {
            Gesture::SweepRight => self.sh.octave.store((oct + 1).min(2), Relaxed),
            Gesture::SweepLeft => self.sh.octave.store((oct - 1).max(-2), Relaxed),
            Gesture::Push => {
                self.sh.accent.fetch_add(1, Relaxed);
            }
            Gesture::Pull => {
                self.sh.hush.fetch_add(1, Relaxed);
            }
        }
    }

    /// Tells the audio thread what the pose asks for, and works out the control outputs.
    fn publish(&mut self) {
        let sh = &self.sh;
        let (low, range) = (sh.get(P_LOW), sh.get(P_RANGE));
        let bright = sh.get(P_BRIGHT) as f32 / 10.0;
        let tilt = sh.get(P_TILT) as f32 / 10.0;
        let map = sh.get(P_MAP);
        let p = perf_of(&self.eff, low, range, bright, tilt, map);
        sh.publish(&p);
        let mut spec = [0.0f32; NS * NH];
        spectra(&self.eff.relief, map, p.bright, &mut spec);
        sh.publish_spectra(&spec);
        let e = &self.eff;
        sh.cv_out[0].set(if e.present { e.height } else { 0.0 });
        sh.cv_out[1].set(if e.present { (e.roll_deg / 45.0).clamp(-1.0, 1.0) } else { 0.0 });
        sh.cv_out[2].set(if e.present { e.open } else { 0.0 });
        sh.cv_out[3].set(if self.take.playing && e.present { e.height } else { 0.0 });
    }

    fn caption(&self) -> String {
        let sens = self.frame.have.iter().filter(|h| **h).count();
        if sens == 0 {
            return "NO ZONE DATA YET".to_string();
        }
        let g = self.frame.grid[if self.frame.have[0] { 0 } else { 1 }];
        format!("{sens} X {} ZONES {:.1} FRAMES/S {} {}K {} CM", g.label().to_uppercase(), self.frame.rate_hz, self.frame.mode.label(), self.frame.iters_k, self.sh.get(P_REACH))
    }

    fn hud(&self) -> [String; 3] {
        let p = &self.eff;
        let l1 = if p.present { format!("HEIGHT {:.0} CM  TILT {:+.0}/{:+.0}  OPEN {:.0}%", p.z_cm, p.roll_deg, p.pitch_deg, p.open * 100.0) } else { "NOTHING IN RANGE".to_string() };
        let l2 = match self.last_gesture {
            Some((g, age)) if age < 1.6 => format!("GESTURE {}", g.label()),
            _ => format!("ZONES {}/{}", self.frame.valid_count(), self.frame.zone_total()),
        };
        let l3 = if self.take.recording {
            format!("RECORDING {:.1} S", self.take.seconds())
        } else if self.take.playing {
            format!("LOOPING A {:.1} S TAKE", self.take.seconds())
        } else if self.frozen.is_some() {
            "FROZEN".to_string()
        } else {
            String::new()
        };
        [l1, l2, l3]
    }

    pub fn cam(&self) -> gfx::Cam {
        let vw = if self.stage_on() { STAGE_X } else { W };
        let mut c = views::default_cam(vw);
        c.target = self.cam_tgt;
        c.scale = self.cam_zoom;
        c.yaw = self.cam_yaw + 0.05 * (self.t * 0.25).sin();
        c.pitch = self.cam_pitch;
        c
    }

    pub fn paint(&mut self) -> Vec<u8> {
        let mut c = Canvas::new(W as usize, H as usize);
        c.fill(BG);
        let stage_on = self.stage_on();
        let vw = if stage_on { STAGE_X } else { W };
        let reach = self.reach();
        if !self.menu {
            let d = ViewData {
                frame: &self.frame,
                pose: &self.eff,
                reach,
                cam: self.cam(),
                vw,
                smooth: self.sh.get(P_DISPLAY) != 0,
                ghost: (self.model_src && self.sh.get(P_GHOST) != 0).then_some(&self.sim.scene),
                trail: &self.trail,
                scan: &self.scan,
                t: self.t,
            };
            views::paint(&mut c, self.view(), &d);
            c.rect(0, 0, W, PY, BG);
            c.rect(0, H - BAR_H, W, BAR_H, BG);
        }
        let bars = Bars {
            view: self.view(),
            map: if self.sh.get(P_MAP) == 0 { "HARM" } else { "SLICES" },
            stage_on,
            model: self.model_src,
            frozen: self.frozen.is_some(),
            recording: self.take.recording,
            looping: self.take.playing,
            has_take: self.take.len > 0,
            armed: self.armed,
            stale: self.sh.out.stale.load(Relaxed),
            caption: self.caption(),
            hud: self.hud(),
            sensors: self.frame.have,
        };
        if self.menu {
            let rows = self.page_texts();
            let (a, _) = PAGES[self.page()];
            let hint = if self.status.is_empty() { String::new() } else { self.status.clone() };
            paint_menu(&mut c, PAGE_TITLES[self.page()], &rows, self.focus - a, self.page(), PAGES.len(), &hint);
        } else {
            if stage_on {
                let s = &self.sim.scene;
                let sv = StageView { shape: s.shape as usize, x: s.pos[0], y: s.pos[1], z: s.pos[2], roll: s.roll, pitch: s.pitch, open: s.open, auto: self.auto };
                paint_stage(&mut c, &sv, &["HAND", "BALL", "CUP", "BLOCK"], self.t);
            }
            if self.model_src {
                paint_toggle(&mut c, stage_on);
            }
            paint_top(&mut c, &bars, &VIEWS);
            paint_tag(&mut c, self.model_src, self.t);
            paint_hud(&mut c, &bars);
            paint_bottom(&mut c, &bars, self.t);
            if !self.status.is_empty() {
                ui::label(&mut c, &self.status, vw / 2, PY + 10, Fnt::M, accent(), 0);
            }
            if !self.eff.present && !self.take.playing && self.frozen.is_none() {
                let hint = if self.model_src { "DRAG THE HAND ON THE STAGE ->" } else { "HOLD A HAND OVER EITHER SENSOR" };
                if self.view() < 3 {
                    ui::label(&mut c, hint, vw / 2, PY + 150, Fnt::L, mix_dim(), 0);
                }
            }
        }
        c.px
    }

    /// Lets go of everything: the freeze, the take, the held octave, any note ringing.
    fn let_go(&mut self) {
        self.grab = None;
        self.down = false;
        self.frozen = None;
        self.take.recording = false;
        self.take.playing = false;
        self.sh.present.store(false, Relaxed);
        self.sh.octave.store(0, Relaxed);
        self.pose.present = false;
        self.eff.present = false;
        self.auto = false;
        self.sim.scene = Scene::away();
    }
}

fn mix_dim() -> u32 {
    crate::apps::pedalboard::canvas::mix(0x000000, DIM, 0.8)
}

impl App for ChiselApp {
    fn instance_params(&self) -> Vec<Param> {
        self.sh.t.params(&[P_VIEW], |i| self.show(i))
    }
    fn restore_params(&mut self, saved: &[Param]) {
        let keep = self.sh.get(P_VIEW);
        self.sh.t.restore(saved);
        self.sh.t.set(P_VIEW, keep);
    }
    fn take_preset_request(&mut self) -> bool {
        std::mem::take(&mut self.preset_request)
    }
    fn play_surface(&self) -> bool {
        true
    }
    fn owns_shoulders(&self) -> bool {
        true
    }
    fn on_exit(&mut self) {
        self.let_go();
        self.menu = false;
    }
    fn on_performance_blur(&mut self) {
        self.let_go();
    }
    fn needs_background_audio(&self) -> bool {
        self.route.external() && self.sh.out.note.load(Relaxed) >= 0
    }
    fn hint(&self) -> String {
        if self.menu {
            "\u{2191}\u{2193} ROW \u{B7} \u{25C0}\u{25B6} VALUE \u{B7} SELECT RESETS \u{B7} R1 CLOSES".into()
        } else {
            "SHAPE A HAND OVER THE SENSORS \u{B7} \u{25C0}\u{25B6} VIEW \u{B7} STICK TURNS \u{B7} SELECT FREEZE \u{B7} CLICK REC \u{B7} R1 SETTINGS".into()
        }
    }
    fn silence(&mut self) {
        self.let_go();
    }
    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        self.pointer(x, y);
    }
    fn slint_extra(&mut self) -> SlintExtra {
        let px = self.paint();
        SlintExtra::Screen(ScreenExtra { frame_rgba: px, width: W as u32, height: H as u32 })
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        self.list().into_iter().map(|r| (self.label(r), self.value(r), false)).collect()
    }
    fn slint_row_shapes(&self) -> Vec<RowShape> {
        let mut shapes: Vec<RowShape> = self
            .list()
            .iter()
            .map(|r| match r {
                Row::P(i) => {
                    let d = &DEFS[*i];
                    if d.max - d.min < 2 || matches!(*i, P_DMODE | P_AMBIENT | P_XTALK | P_NOISE | P_VIEW | P_MAP | P_SCALE | P_ROOT | P_GLIDE | P_TAKE | P_BUDGET) {
                        self.sh.t.choice(*i)
                    } else {
                        self.sh.t.slider(*i)
                    }
                }
                _ => RowShape::from_text(&self.value(*r), false),
            })
            .collect();
        crate::app::place_route_shapes(&mut shapes, &self.slint_rows(), &self.route.labelled_shapes());
        shapes
    }
    fn slint_selected(&self) -> usize {
        let r = ROWS[self.focus.min(ROWS.len() - 1)];
        self.list().iter().position(|x| *x == r).unwrap_or(0)
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        if let Some(r) = self.list().get(index).copied() {
            if let Some(g) = ROWS.iter().position(|x| *x == r) {
                self.focus = g;
            }
            self.adjust(r, delta, delta.abs() > 1);
        }
    }
    fn tick(&mut self, input: &Input) {
        self.frames = self.frames.wrapping_add(1);
        self.t += TICK_S;
        if !self.status.is_empty() {
            self.status_age += 1;
            if self.status_age > STATUS_FRAMES {
                self.status.clear();
            }
        }
        if let Some((_, age)) = self.last_gesture.as_mut() {
            *age += TICK_S;
        }
        self.sh.heartbeat();
        self.handle(input);
    }
    fn draw(&mut self, fb: &mut FrameBuffer) {
        use embedded_graphics::mono_font::MonoTextStyle;
        use embedded_graphics::pixelcolor::Rgb565;
        use embedded_graphics::prelude::*;
        use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
        use embedded_graphics::text::Text;
        Rectangle::new(Point::new(0, 0), Size::new(WIDTH as u32, HEIGHT as u32)).into_styled(PrimitiveStyle::with_fill(Rgb565::new(0, 0, 0))).draw(fb).ok();
        let ink = Rgb565::new(31, 44, 10);
        Text::new(NAME, Point::new(16, 30), MonoTextStyle::new(&crate::spleen_fonts::SPLEEN_16X32, ink)).draw(fb).ok();
        let line = format!("{}  {}  {}", MAPS[self.sh.get(P_MAP).clamp(0, 1) as usize], VIEWS[self.view()], if self.model_src { "SIMULATED SENSOR MODEL" } else { "LIVE SENSORS" });
        Text::new(&line, Point::new(16, 60), MonoTextStyle::new(&crate::spleen_fonts::SPLEEN_6X12, ink)).draw(fb).ok();
    }
    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        self.wiring.take().map(|w| Box::new(ChiselProcessor::new(w)) as Box<dyn AudioProcessor>)
    }
}

pub struct ChiselProcessor {
    w: Wiring,
    eng: Box<Engine>,
    l: [f32; MAXB],
    r: [f32; MAXB],
    cur: Option<(u8, u8)>,
}

impl ChiselProcessor {
    pub fn new(w: Wiring) -> ChiselProcessor {
        ChiselProcessor { w, eng: Engine::new(48_000.0), l: [0.0; MAXB], r: [0.0; MAXB], cur: None }
    }
}

impl AudioProcessor for ChiselProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        let ch = channels.max(1);
        let frames = buffer.len() / ch;
        if frames == 0 || !sample_rate.is_finite() || sample_rate < 1000.0 {
            return;
        }
        self.eng.set_rate(sample_rate);
        let w = &self.w;
        let internal = if w.notes.external() { 0.0 } else { 1.0 };
        let master = (w.mix_level.get() + w.ext_mix_level.get()).clamp(0.0, 2.0) * internal;
        w.sh.cv[0].set(w.cv[0].get().clamp(-1.0, 1.0));
        w.sh.cv[1].set(w.cv[1].get().clamp(-1.0, 1.0));
        let mut done = 0;
        while done < frames {
            let n = (frames - done).min(MAXB);
            self.eng.run_block(&self.w.sh, &mut self.l[..n], &mut self.r[..n]);
            for i in 0..n {
                let at = (done + i) * ch;
                if ch == 1 {
                    buffer[at] += (self.l[i] + self.r[i]) * 0.5 * master;
                } else {
                    buffer[at] += self.l[i] * master;
                    buffer[at + 1] += self.r[i] * master;
                }
                self.l[i] = (self.l[i] + self.r[i]) * 0.5;
            }
            if let Ok(mut b) = self.w.bus_mix.try_lock() {
                if done == 0 {
                    b.clear();
                }
                b.extend_from_slice(&self.l[..n]);
            }
            done += n;
        }
        let now = self.eng.sounding();
        if self.cur != now {
            if let Some((old, _)) = self.cur {
                self.w.notes.note_off(old);
            }
            if let Some((new, vel)) = now {
                self.w.notes.note_on(new, vel);
            }
            self.cur = now;
        }
        let on = |b: bool| if b { 1.0 } else { 0.0 };
        let sh = &self.w.sh;
        let out = [self.eng.voct_cv, on(self.eng.gate_cv), sh.cv_out[0].get(), sh.cv_out[1].get(), sh.cv_out[2].get(), sh.cv_out[3].get()];
        for (s, v) in self.w.src.iter().zip(out) {
            if *s != usize::MAX {
                self.w.modbus.set_source(*s, v);
            }
        }
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(ChiselApp::new(ctx.get(), ctx.get(), ctx.get(), ctx.try_get()))
}
