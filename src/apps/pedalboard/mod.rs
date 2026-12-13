//! Pedalboard: ten pedal slots in a chain (or two parallel lanes), 36 pedal models across drive, dynamics,
//! modulation, delay, reverb, pitch, filter and lo-fi, each with every knob and switch its face shows plus the
//! hidden layer (dip switches, deep knobs) and a per-control expression/ramp mapping.
//!
//! * `dsp.rs`, `drive.rs` ... `lofi.rs`: the models. Every pedal is mono, preallocated, allocation-free and lock-free
//!   on the audio thread; nonlinearities run 4x oversampled through a polyphase half-band pair.
//! * `engine.rs`: the board (audio thread). `defs.rs`: what a pedal is. `model.rs`: scenes, tap tempo, the tuner.
//! * `canvas.rs`, `ui.rs`: the self-drawn 800x480 picture and its touch zones. This file is the `App` glue.
//!
//! Neural capture (NAM/AIDA-X) slots are deliberately absent: see docs/PEDALBOARD.md.

macro_rules! mk {
    ($f:ident, $t:ty) => {
        fn $f(sr: f32) -> Box<dyn Pedal> {
            Box::new(<$t>::new(sr))
        }
    };
}
pub mod amps;
pub mod art;
pub mod canvas;
pub mod capture;
pub mod defs;
pub mod delay;
pub mod drive;
pub mod dsp;
pub mod dynamics;
pub mod dynamics_more;
pub mod engine;
pub mod eq;
pub mod filter;
pub mod fuzz;
pub mod lofi;
pub mod looper;
pub mod model;
pub mod modfx;
pub mod picker;
pub mod pitch;
pub mod bass;
pub mod pluck;
pub mod reverb;
pub mod time_fx;
pub mod tone_fx;
pub mod tone_fx2;
pub mod time_fx_verbs;
pub mod ui;
pub mod board_view;
pub mod wide;
pub mod slide;
#[cfg(test)]
mod tests_dsp;
#[cfg(test)]
mod tests_stereo;
#[cfg(test)]
mod tests_fx;
#[cfg(test)]
mod tests_picker;
#[cfg(test)]
mod tests_gear;
#[cfg(test)]
mod tests_nam;
#[cfg(test)]
mod catalogue_dump;
mod presets;
#[cfg(test)]
mod preset_tests;
#[cfg(test)]
mod boards_tests;

use crate::app::{PresetSource, App, Input, Param, RowShape, ScreenExtra, SlintExtra};
use crate::ui_kit::wide_kit::{Out as WOut, Phase, WideCore};
use crate::audio::AudioProcessor;
use crate::audio_bus::{AudioBus, NO_SOURCE};
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::util::AtomicF32;
use canvas::{Canvas, H as PH, W as PW};
use defs::*;
use engine::*;
use model::*;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use ui::*;

const NAME: &str = "Pedalboard";

struct Touch {
    z: Option<Zone>,
    sx: f32,
    sy: f32,
    v0: f32,
    moved: bool,
}

/// A finger on the board's drawn surfaces: the strip, the board, a dial or a footswitch.
#[derive(Clone, Copy)]
struct BDrag {
    id: usize,
    /// where it went down, and where it is now (0..1 of the widget)
    fx0: f32,
    fy0: f32,
    fx: f32,
    fy: f32,
    /// the control's value when it went down
    v0: f32,
    /// the pedal position it went down on, and whether that was its footswitch
    pos: usize,
    foot: bool,
    moved: bool,
}

pub struct PedalboardApp {
    sh: Arc<Shared>,
    ui: Ui,
    canvas: Canvas,
    scenes: Vec<Scene>,
    pre: presets::PedPresets,
    cur_scene: Option<usize>,
    dir: PathBuf,
    tap: TapTempo,
    t0: Instant,
    tap_flash: u32,
    /// the last slider pressed and when (seconds since `t0`): a second press inside 0.45 s resets it to default
    wide_tap: Option<(usize, f32)>,
    toast: (String, u32),
    board_name: String,
    board_count: usize,
    /// The BOARDS button was pressed: the shell takes this once and opens its preset sheet.
    preset_req: bool,
    board_tick: u32,
    pitch: Option<Pitch>,
    pitch_hold: u32,
    cents: f32,
    a4: f32,
    tuner_tick: u32,
    scene_cv: Arc<AtomicF32>,
    last_scene_cv: i32,
    exp_now: [f32; NEXP],
    touch: Option<Touch>,
    prev_pads: [bool; 16],
    prev_stick: f32,
    built_rate: f32,
    bus: Arc<AudioBus>,
    out_bus: Arc<Mutex<Vec<f32>>>,
    out_l: Arc<Mutex<Vec<f32>>>,
    out_r: Arc<Mutex<Vec<f32>>>,
    gain: (Arc<AtomicF32>, Arc<AtomicF32>),
    taken: bool,
    dirty: bool,
    /// Per slot: the capture request generation whose failure has been announced.
    nam_warned: [u32; SLOTS],
    /// the wide canvas (true) or the old 800 x 480 picture (false, the Layout setting)
    pub(crate) wide_on: bool,
    /// The slide (`slide.rs`): the wide canvas's panels as one long slide with its own bar. `None`: the wide canvas
    /// or the classic picture, by `wide_on`.
    pub(crate) slide: Option<slide::PbSlide>,
    /// The app was made for the device (`create`), so its Layout setting offers the slide.
    pub(crate) slide_able: bool,
    core: WideCore,
    at: usize,
    seen: usize,
    bd: Option<BDrag>,
    started: bool,
}

impl PedalboardApp {
    pub fn new(modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>, dir: PathBuf) -> Self {
        Self::new_with_captures(modbus, mixer, bus, dir, None)
    }

    /// As `new`, with the folders the capture pedals read `.nam` files from (the card's `nam/` and the factory examples
    /// when `None`). The folders are set before the saved board is applied, so its captures load from them.
    pub fn new_with_captures(modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>, dir: PathBuf, caps: Option<Vec<PathBuf>>) -> Self {
        let out_bus = bus.register(NAME);
        let gain = mixer.register(NAME, &modbus);
        let exp: [Arc<AtomicF32>; NEXP] = std::array::from_fn(|k| modbus.register(format!("{NAME}: Exp {}", k + 1)));
        let scene_cv = modbus.register(format!("{NAME}: Scene"));
        let out_l = bus.register(&format!("{NAME}: Left"));
        let out_r = bus.register(&format!("{NAME}: Right"));
        let sh = Arc::new(Shared::with_cv(exp, modbus.register(format!("{NAME}: Mix")), modbus.register(format!("{NAME}: Width")), modbus.register(format!("{NAME}: Balance"))));
        if let Some(d) = caps {
            sh.nam_lib.set_dirs(d);
        }
        let scenes = load_scenes(&dir);
        let pre = presets::PedPresets::new(sh.clone(), dir.clone());
        let first = load_board(&dir).unwrap_or_else(|| scenes[0].clone());
        first.apply(&sh);
        let mut ui = Ui::new();
        let (favs, recent) = picker::load(&dir);
        if !recent.is_empty() { ui.cat = picker::F_RECENT; }
        ui.favs = favs;
        ui.recent = recent;
        let mut app = PedalboardApp {
            sh, ui, canvas: Canvas::new(PW, PH), scenes, pre, cur_scene: None, dir, tap: TapTempo::default(), t0: Instant::now(), tap_flash: 0, wide_tap: None,
            toast: (String::new(), 0), board_name: String::new(), board_count: 0, preset_req: false, board_tick: 0, pitch: None, pitch_hold: 0, cents: 0.0, a4: 440.0, tuner_tick: 0, scene_cv, last_scene_cv: -1, exp_now: [0.0; NEXP],
            touch: None, prev_pads: [false; 16], prev_stick: 0.0, built_rate: 48000.0, bus, out_bus, out_l, out_r, gain, taken: false, dirty: false, nam_warned: [0; SLOTS], wide_on: false, slide: None, slide_able: false, core: WideCore::new(), at: 0, seen: 0, bd: None, started: false,
        };
        app.ui.slot = app.sh.order[0].load(Ordering::Relaxed);
        app
    }

    /// A capture that could not be used (file missing or changed, too heavy, ...) is announced once, with the slot.
    fn nam_warnings(&mut self) {
        for i in 0..SLOTS {
            let n = &self.sh.slots[i].nam;
            if n.state() != capture::ST_FAULT || !self.def(i).is_some_and(capture::is_capture) {
                continue;
            }
            let g = n.generation();
            if self.nam_warned[i] != g {
                self.nam_warned[i] = g;
                let msg = format!("Slot {}: {}", self.pos_of(i) + 1, n.status().text);
                self.say(msg);
            }
        }
    }

    fn say(&mut self, s: impl Into<String>) {
        self.toast = (s.into(), 75);
    }
    fn kind(&self, slot: usize) -> usize {
        self.sh.slots[slot.min(SLOTS - 1)].kind.load(Ordering::Acquire)
    }
    fn def(&self, slot: usize) -> Option<&'static PedalDef> {
        let k = self.kind(slot);
        (k != EMPTY).then(|| all()[k])
    }
    fn slot_at(&self, pos: usize) -> usize {
        self.sh.order[pos.min(SLOTS - 1)].load(Ordering::Relaxed).min(SLOTS - 1)
    }
    fn order(&self) -> Vec<usize> {
        (0..SLOTS).map(|p| self.slot_at(p)).collect()
    }
    fn set_order(&mut self, o: &[usize]) {
        for (p, s) in o.iter().enumerate() {
            self.sh.order[p].store(*s, Ordering::Relaxed);
        }
    }
    fn pos_of(&self, slot: usize) -> usize {
        self.order().iter().position(|s| *s == slot).unwrap_or(0)
    }

    /// Move the pedal at chain position `from` so it ends up at `to`, the others shifting along.
    pub fn reorder(&mut self, from: usize, to: usize) {
        if from == to || from >= SLOTS || to >= SLOTS {
            return;
        }
        let mut o = self.order();
        let s = o.remove(from);
        o.insert(to, s);
        self.set_order(&o);
        self.ui.cursor = to;
        self.dirty = true;
    }

    fn toggle_bypass(&mut self, slot: usize) {
        if self.kind(slot) == EMPTY {
            self.say("That slot is empty");
            return;
        }
        let b = &self.sh.slots[slot].bypass;
        let now = !b.load(Ordering::Relaxed);
        b.store(now, Ordering::Relaxed);
        self.dirty = true;
    }

    fn set_norm(&mut self, slot: usize, i: usize, n: f32) {
        let ss = &self.sh.slots[slot];
        let n = match (self.def(slot), i) {
            (Some(d), i) if i != RAMP && i < d.ctls.len() => d.ctls[i].snap(n),
            _ => n.clamp(0.0, 1.0),
        };
        ss.set_pos(i, n);
        self.dirty = true;
    }

    fn step_ctl(&mut self, slot: usize, i: usize, dir: i32, coarse: bool) {
        let Some(def) = self.def(slot) else { return };
        let now = self.sh.slots[slot].pos(i);
        if let Some(steps) = Ui::ctl_switch(def, i) {
            let cur = (now * (steps - 1) as f32).round() as i32;
            let nx = (cur + dir).clamp(0, steps as i32 - 1);
            self.set_norm(slot, i, nx as f32 / (steps - 1) as f32);
        } else {
            self.set_norm(slot, i, now + dir as f32 * if coarse { 0.08 } else { 0.02 });
        }
    }

    fn open_slot(&mut self, slot: usize) {
        self.ui.slot = slot;
        self.sh.nam_lib.rescan();
        self.ui.cursor = self.pos_of(slot);
        if let Some(d) = self.def(slot) {
            self.ui.ctl = Ui::items(d)[0];
            self.ui.view = View::Face;
        } else {
            self.ui.view = View::Browse;
            self.ui.pick = 0;
        }
    }

    fn neighbour(&mut self, dir: i32) {
        let mut pos = self.pos_of(self.ui.slot) as i32;
        for _ in 0..SLOTS {
            pos = (pos + dir).rem_euclid(SLOTS as i32);
            let s = self.slot_at(pos as usize);
            if self.kind(s) != EMPTY {
                self.open_slot(s);
                if self.ui.view == View::Edit {
                    self.ui.view = View::Edit;
                }
                return;
            }
        }
    }

    pub fn recall(&mut self, i: usize) {
        if let Some(s) = self.scenes.get(i).cloned() {
            s.apply(&self.sh);
            self.cur_scene = Some(i);
            self.say(format!("Scene {}: {}", i + 1, s.name));
            if self.kind(self.ui.slot) == EMPTY && self.ui.view != View::Board {
                self.ui.view = View::Board;
            }
        }
    }

    fn save_scene(&mut self, i: usize) {
        let s = Scene::capture(&self.sh, &format!("My Scene {}", i + 1));
        if i < self.scenes.len() {
            self.scenes[i] = s;
        }
        match save_scenes(&self.dir, &self.scenes) {
            Ok(()) => self.say(format!("Saved scene {}", i + 1)),
            Err(e) => self.say(format!("Could not save: {e}")),
        }
        self.cur_scene = Some(i);
    }

    fn tap_tempo(&mut self) {
        if let Some(b) = self.tap.tap(self.t0.elapsed().as_secs_f64()) {
            self.sh.bpm.set(b);
            self.sh.tapped.store(true, Ordering::Relaxed);
        }
        self.tap_flash = 6;
    }

    fn slide(&mut self, a: Act, n: f32) {
        let n = n.clamp(0.0, 1.0);
        let slot = self.ui.slot;
        match a {
            Act::Slide(i) => self.set_norm(slot, i, n),
            Act::Toe(i) => {
                self.sh.slots[slot].toe[i].set(n);
                self.dirty = true;
            }
            Act::Bal => self.sh.bal.set(n),
            Act::Wet => self.sh.wet.set(n),
            Act::Width => self.sh.width.set(n),
            Act::PanOut => self.sh.pan.set(n),
            Act::InGain => self.sh.in_norm.set(n),
            Act::OutGain => self.sh.out_norm.set(n),
            Act::BpmSlide => {
                self.sh.bpm.set(30.0 + n * 270.0);
                self.sh.tapped.store(true, Ordering::Relaxed);
            }
            _ => {}
        }
    }

    fn act(&mut self, a: Act) {
        let slot = self.ui.slot;
        match a {
            Act::View(v) => {
                self.ui.view = v;
                if v == View::Board {
                    self.ui.cursor = self.pos_of(slot);
                }
            }
            Act::Foot(s) => self.toggle_bypass(s),
            Act::Aux(s) => {
                if self.def(s).is_some() {
                    let b = &self.sh.slots[s].aux;
                    b.store(!b.load(Ordering::Relaxed), Ordering::Relaxed);
                    self.dirty = true;
                }
            }
            Act::Lane(s) => {
                let l = &self.sh.slots[s].lane;
                l.store(1 - l.load(Ordering::Relaxed).min(1), Ordering::Relaxed);
                self.dirty = true;
            }
            Act::Knob(i) | Act::Slide(i) => self.ui.ctl = i,
            Act::Toggle(i) => {
                self.ui.ctl = i;
                if let Some(d) = self.def(slot) {
                    if let Some(steps) = Ui::ctl_switch(d, i) {
                        let cur = (self.sh.slots[slot].pos(i) * (steps - 1) as f32).round() as usize;
                        self.set_norm(slot, i, ((cur + 1) % steps) as f32 / (steps - 1) as f32);
                    }
                }
            }
            Act::Seg(i, s) => {
                self.ui.ctl = i;
                if let Some(steps) = self.def(slot).and_then(|d| Ui::ctl_switch(d, i)) {
                    self.set_norm(slot, i, s as f32 / (steps - 1) as f32);
                }
            }
            Act::Src(i) => {
                self.ui.ctl = i;
                let s = &self.sh.slots[slot].src[i];
                s.store((s.load(Ordering::Relaxed) + 1) % SRC_NAMES.len() as u8, Ordering::Relaxed);
                self.dirty = true;
            }
            Act::Dir(i) => {
                let f = &self.sh.slots[slot].fall[i];
                f.store(!f.load(Ordering::Relaxed), Ordering::Relaxed);
                self.dirty = true;
            }
            Act::Opt(o) => {
                let ss = &self.sh.slots[slot];
                match o {
                    0 => ss.bounce.store(!ss.bounce.load(Ordering::Relaxed), Ordering::Relaxed),
                    1 => ss.sweep_top.store(!ss.sweep_top.load(Ordering::Relaxed), Ordering::Relaxed),
                    2 => ss.tap_ramp.store(!ss.tap_ramp.load(Ordering::Relaxed), Ordering::Relaxed),
                    3 => ss.lane.store(1 - ss.lane.load(Ordering::Relaxed).min(1), Ordering::Relaxed),
                    _ => ss.aux.store(!ss.aux.load(Ordering::Relaxed), Ordering::Relaxed),
                }
                self.dirty = true;
            }
            Act::Cat(i) => {
                self.ui.cat = i.min(picker::NFILT - 1);
                self.ui.pick = 0;
                self.ui.letter = 0;
            }
            Act::Page(d) => {
                let n = self.ui.list().len();
                if n > 0 {
                    let page = (self.ui.pick / picker::PER_PAGE) as i32 + d;
                    let pages = n.div_ceil(picker::PER_PAGE) as i32;
                    self.ui.pick = (page.rem_euclid(pages) as usize) * picker::PER_PAGE;
                }
            }
            Act::Letter(d) => self.ui.step_letter(d),
            Act::Fav(k) => {
                if let Some(&di) = self.ui.list().get(k) {
                    let id = all()[di].id;
                    let on = picker::toggle(&mut self.ui.favs, id);
                    picker::save(&self.dir, &self.ui.favs, &self.ui.recent);
                    self.say(format!("{} {} favourites", all()[di].name, if on { "added to" } else { "removed from" }));
                }
            }
            Act::Page(d) => {
                let n = Ui::defs_in(self.ui.cat).len().max(1);
                let pages = n.div_ceil(8) as i32;
                let p = (self.ui.pick as i32 / 8 + d).rem_euclid(pages);
                self.ui.pick = (p as usize * 8).min(n - 1);
            }
            Act::Pick(k) => {
                self.ui.pick = k;
                if let Some(&di) = self.ui.list().get(k) {
                    picker::touch_recent(&mut self.ui.recent, all()[di].id);
                    picker::save(&self.dir, &self.ui.favs, &self.ui.recent);
                    self.sh.load(slot, di, true);
                    self.sh.slots[slot].bypass.store(false, Ordering::Relaxed);
                    self.ui.ctl = Ui::items(all()[di])[0];
                    self.ui.view = View::Face;
                    self.dirty = true;
                    self.say(format!("{} in slot {}", all()[di].name, self.pos_of(slot) + 1));
                }
            }
            Act::Scene(i) => {
                if self.ui.scene_save {
                    self.save_scene(i)
                } else {
                    self.recall(i)
                }
            }
            Act::SceneMode(save) => self.ui.scene_save = save,
            Act::SceneQuick(i) => self.recall(i),
            Act::Boards => self.preset_req = true,
            Act::Tap => self.tap_tempo(),
            Act::Parallel(p) => {
                self.sh.parallel.store(p, Ordering::Relaxed);
                self.dirty = true;
            }
            Act::Bass => {
                self.sh.demo.store(true, Ordering::Relaxed);
                self.sh.bass.store(true, Ordering::Relaxed);
                self.sh.restart_demo.store(true, Ordering::Relaxed);
            }
            Act::CycleInput => {
                let next = match self.input_mode() { 0 => Act::Source(true), 1 => Act::Bass, _ => Act::Source(false) };
                self.act(next);
            }
            Act::Source(demo) => {
                self.sh.demo.store(demo, Ordering::Relaxed);
                self.sh.bass.store(false, Ordering::Relaxed);
                if demo { self.sh.restart_demo.store(true, Ordering::Relaxed); }
                if !demo && self.sh.source.load(Ordering::Relaxed) == NO_SOURCE {
                    self.say("Pick an input in the rig's Source row");
                }
            }
            Act::OutMode(m) => {
                self.sh.out_mode.store(m.min(2), Ordering::Relaxed);
                self.dirty = true;
            }
            Act::Split(s) => {
                self.sh.split.store(s, Ordering::Relaxed);
                self.dirty = true;
            }
            Act::Mute => self.sh.mute.store(!self.sh.mute.load(Ordering::Relaxed), Ordering::Relaxed),
            Act::Replay => self.sh.restart_demo.store(true, Ordering::Relaxed),
            Act::Back => {
                self.ui.view = match self.ui.view {
                    View::Edit => View::Face,
                    View::Browse if self.def(slot).is_some() => View::Face,
                    _ => View::Board,
                };
            }
            Act::Prev => self.neighbour(-1),
            Act::Next => self.neighbour(1),
            Act::Swap => {
                if let Some(d) = self.def(slot) {
                    self.ui.cat = Cat::ALL.iter().position(|c| *c == d.cat).unwrap_or(0);
                    self.ui.pick = Ui::defs_in(self.ui.cat).iter().position(|k| all()[*k].id == d.id).unwrap_or(0);
                }
                self.ui.view = View::Browse;
            }
            Act::Clear => {
                self.sh.load(slot, EMPTY, false);
                self.ui.view = View::Board;
                self.dirty = true;
            }
            Act::Edit => self.ui.view = View::Edit,
            Act::Cap(d) => {
                if self.def(slot).is_some_and(capture::is_capture) {
                    match self.sh.slots[slot].nam.step(d) {
                        Some(name) => self.say(format!("Capture: {name}")),
                        None => self.say(capture::EMPTY_MSG),
                    }
                    self.dirty = true;
                }
            }
            Act::Tile(_) | Act::Wet | Act::Width | Act::PanOut | Act::Bal | Act::InGain | Act::OutGain | Act::BpmSlide | Act::Toe(_) | Act::Nothing => {}
        }
    }

    // ---------------------------------------------------------------------------------------------- touch

    fn touch_down(&mut self, x: f32, y: f32) {
        let z = self.ui.hit(x, y);
        let mut t = Touch { z, sx: x, sy: y, v0: 0.0, moved: false };
        if let Some(z) = z {
            match (z.k, z.act) {
                (ZK::Knob, Act::Knob(i)) => {
                    self.ui.ctl = i;
                    t.v0 = self.sh.slots[self.ui.slot].pos(i);
                    if self.ui.taps.tap(i as u64 + 1, x, y, Instant::now()) {
                        let slot = self.ui.slot;
                        if let Some(d) = self.def(slot).filter(|_| i != RAMP && i < all()[self.kind(slot).min(all().len() - 1)].ctls.len()) {
                            let dv = d.ctls[i].def;
                            self.set_norm(slot, i, dv);
                            t.v0 = dv;
                            t.moved = true;
                        }
                    }
                }
                (ZK::Slide, a) => {
                    if let Act::Slide(i) | Act::Toe(i) = a {
                        self.ui.ctl = i;
                    }
                    self.slide(a, (x - z.tx as f32) / z.tw.max(1) as f32);
                }
                (ZK::Tile, Act::Tile(p)) => {
                    self.ui.cursor = p;
                }
                _ => self.act(z.act),
            }
        }
        self.touch = Some(t);
    }

    fn touch_move(&mut self, x: f32, y: f32) {
        let Some(t) = self.touch.as_mut() else { return };
        let Some(z) = t.z else { return };
        if (x - t.sx).abs() + (y - t.sy).abs() > 10.0 {
            t.moved = true;
        }
        let (sx, sy, v0, moved) = (t.sx, t.sy, t.v0, t.moved);
        match (z.k, z.act) {
            (ZK::Knob, Act::Knob(i)) => {
                let slot = self.ui.slot;
                self.set_norm(slot, i, crate::touch_range::knob(v0, sy - y));
            }
            (ZK::Slide, a) => self.slide(a, (x - z.tx as f32) / z.tw.max(1) as f32),
            (ZK::Tile, Act::Tile(p)) if moved => {
                let slot = self.slot_at(p);
                if self.kind(slot) != EMPTY {
                    self.ui.drag_from = Some(p);
                    self.ui.drag_xy = (x, y);
                    self.ui.drag_trash = y >= Ui::STRIP_Y as f32;
                    self.ui.drag_to = if self.ui.drag_trash { None } else { Ui::tile_at(x, y) };
                }
            }
            _ => {
                let _ = sx;
            }
        }
    }

    fn touch_up(&mut self) {
        let Some(t) = self.touch.take() else { return };
        if let Some(z) = t.z {
            if let (ZK::Tile, Act::Tile(p)) = (z.k, z.act) {
                if let (Some(from), true) = (self.ui.drag_from, self.ui.drag_trash) {
                    let slot = self.slot_at(from);
                    self.sh.load(slot, EMPTY, false);
                    self.dirty = true;
                    self.say("Pedal removed");
                } else if let (Some(from), Some(to)) = (self.ui.drag_from, self.ui.drag_to) {
                    self.reorder(from, to);
                } else if !t.moved {
                    let slot = self.slot_at(p);
                    self.open_slot(slot);
                }
            }
        }
        self.ui.drag_from = None;
        self.ui.drag_to = None;
        self.ui.drag_trash = false;
    }

    // ---------------------------------------------------------------------------------------------- hardware

    fn cycle_view(&mut self) {
        self.ui.view = match self.ui.view {
            View::Board => View::Tuner,
            View::Tuner => View::Scenes,
            View::Scenes => View::Setup,
            _ => View::Board,
        };
    }

    fn hardware(&mut self, input: &Input) {
        let steps = input.navigation_steps.signum();
        let k2 = input.knob2.signum();
        let k1 = input.knob1.signum();
        let slot = self.ui.slot;
        if input.shoulder_press[1] {
            match self.ui.view {
                View::Face => self.ui.view = View::Edit,
                View::Edit => self.ui.view = View::Face,
                View::Browse => self.act(Act::Back),
                _ => self.cycle_view(),
            }
            return;
        }
        match self.ui.view {
            View::Board => {
                if steps != 0 {
                    self.ui.cursor = (self.ui.cursor as i32 + steps * 5).rem_euclid(SLOTS as i32 * 5) as usize % SLOTS;
                }
                if k2 != 0 {
                    self.ui.cursor = (self.ui.cursor as i32 + k2).rem_euclid(SLOTS as i32) as usize;
                }
                if k1 != 0 {
                    let to = (self.ui.cursor as i32 + k1).clamp(0, SLOTS as i32 - 1) as usize;
                    self.reorder(self.ui.cursor, to);
                }
                if input.knob2_press {
                    let s = self.slot_at(self.ui.cursor);
                    self.open_slot(s);
                }
                if input.knob1_press {
                    let s = self.slot_at(self.ui.cursor);
                    self.toggle_bypass(s);
                }
            }
            View::Face => {
                let Some(def) = self.def(slot) else { return self.act(Act::Back) };
                let items = Ui::items(def);
                let at = items.iter().position(|i| *i == self.ui.ctl).unwrap_or(0) as i32;
                if steps != 0 {
                    self.ui.ctl = items[(at - steps).rem_euclid(items.len() as i32) as usize];
                }
                if input.shoulders[0] && k2 != 0 {
                    return self.neighbour(k2);
                }
                if input.shoulders[0] && k1 != 0 && capture::is_capture(def) {
                    return self.act(Act::Cap(k1));
                }
                if k2 != 0 {
                    self.step_ctl(slot, self.ui.ctl, k2, false);
                }
                if k1 != 0 {
                    self.step_ctl(slot, self.ui.ctl, k1, true);
                }
                if input.knob2_press {
                    self.toggle_bypass(slot);
                }
                if input.knob1_press {
                    if def.aux.is_some() {
                        self.act(Act::Aux(slot));
                    } else if self.ui.ctl != RAMP {
                        let d = def.ctls[self.ui.ctl].def;
                        self.set_norm(slot, self.ui.ctl, d);
                    }
                }
            }
            View::Edit => {
                let Some(def) = self.def(slot) else { return self.act(Act::Back) };
                let rows = Ui::edit_rows(def);
                let at = rows.iter().position(|i| *i == self.ui.ctl).unwrap_or(0) as i32;
                if steps != 0 {
                    self.ui.ctl = rows[(at - steps).clamp(0, rows.len() as i32 - 1) as usize];
                }
                if k2 != 0 {
                    self.step_ctl(slot, self.ui.ctl, k2, false);
                }
                if k1 != 0 && self.ui.ctl != RAMP {
                    let s = &self.sh.slots[slot].src[self.ui.ctl];
                    s.store((s.load(Ordering::Relaxed) as i32 + k1).rem_euclid(SRC_NAMES.len() as i32) as u8, Ordering::Relaxed);
                    self.dirty = true;
                }
                if input.knob2_press && self.ui.ctl != RAMP {
                    self.act(Act::Dir(self.ui.ctl));
                }
                if input.knob1_press {
                    self.act(Act::Back);
                }
            }
            View::Browse => {
                let list = self.ui.list();
                if k1 != 0 {
                    self.ui.cat = picker::step_filter(self.ui.cat, k1);
                    self.ui.pick = 0;
                    self.ui.letter = 0;
                }
                if steps != 0 && !list.is_empty() {
                    self.ui.pick = (self.ui.pick as i32 - steps * 2).clamp(0, list.len() as i32 - 1) as usize;
                }
                if k2 != 0 {
                    let np = self.ui.pick as i32 + k2;
                    if list.is_empty() || np < 0 || np >= list.len() as i32 {
                        // run off either end: carry on into the neighbouring filter
                        self.ui.cat = picker::step_filter(self.ui.cat, k2);
                        self.ui.letter = 0;
                        let n = self.ui.list().len();
                        self.ui.pick = if k2 < 0 { n.saturating_sub(1) } else { 0 };
                    } else {
                        self.ui.pick = np as usize;
                    }
                }
                if input.knob2_press {
                    self.act(Act::Pick(self.ui.pick));
                }
                if input.knob1_press {
                    self.act(Act::Back);
                }
            }
            View::Scenes => {
                let n = SCENES as i32;
                if k2 != 0 {
                    self.ui.pick = (self.ui.pick as i32 + k2).rem_euclid(n) as usize;
                }
                if steps != 0 {
                    self.ui.pick = (self.ui.pick as i32 - steps * 4).rem_euclid(n) as usize;
                }
                if input.knob2_press {
                    self.act(Act::Scene(self.ui.pick));
                }
                if input.knob1_press || k1 != 0 {
                    self.ui.scene_save = !self.ui.scene_save;
                }
            }
            View::Setup => {
                let row = self.ui.pick % 8;
                if steps != 0 {
                    self.ui.pick = (row as i32 - steps).rem_euclid(8) as usize;
                }
                let d = k2 as f32 * 0.01 + k1 as f32 * 0.05;
                if d != 0.0 {
                    match self.ui.pick % 8 {
                        0 => self.sh.in_norm.set((self.sh.in_norm.get() + d).clamp(0.0, 1.0)),
                        1 => self.sh.out_norm.set((self.sh.out_norm.get() + d).clamp(0.0, 1.0)),
                        2 => self.sh.bpm.set((self.sh.bpm.get() + d * 100.0).clamp(30.0, 300.0)),
                        3 => self.sh.bal.set((self.sh.bal.get() + d).clamp(0.0, 1.0)),
                        4 => self.sh.wet.set((self.sh.wet.get() + d).clamp(0.0, 1.0)),
                        5 => self.sh.width.set((self.sh.width.get() + d).clamp(0.0, 1.0)),
                        6 => self.sh.pan.set((self.sh.pan.get() + d).clamp(0.0, 1.0)),
                        _ => {
                            // the output mode steps with the knob
                            let m = (self.sh.out_mode.load(Ordering::Relaxed) as i32 + if d > 0.0 { 1 } else { -1 }).clamp(0, 2);
                            self.act(Act::OutMode(m as u8));
                        }
                    }
                }
                if input.knob2_press {
                    self.act(Act::CycleInput);
                }
            }
            View::Tuner => {
                if k2 != 0 || k1 != 0 {
                    self.a4 = (self.a4 + k2 as f32 + k1 as f32 * 5.0).clamp(415.0, 466.0);
                }
                if input.knob2_press {
                    self.act(Act::Mute);
                }
            }
        }
        // the sixteen pads: ten footswitches, then tap, tuner, scene -/+, mute, routing
        for p in 0..16 {
            let down = input.grid[p];
            if down && !self.prev_pads[p] {
                match p {
                    0..=9 => {
                        let s = self.slot_at(p);
                        self.toggle_bypass(s);
                    }
                    10 => self.tap_tempo(),
                    11 => self.ui.view = if self.ui.view == View::Tuner { View::Board } else { View::Tuner },
                    12 => self.recall(self.cur_scene.map_or(SCENES - 1, |c| (c + SCENES - 1) % SCENES)),
                    13 => self.recall(self.cur_scene.map_or(0, |c| (c + 1) % SCENES)),
                    14 => self.act(Act::Mute),
                    _ => self.act(Act::Parallel(!self.sh.parallel.load(Ordering::Relaxed))),
                }
            }
            self.prev_pads[p] = down;
        }
        // the stick steps through pedals
        let sx = input.stick[0];
        if sx.abs() > 0.7 && self.prev_stick.abs() <= 0.7 {
            if self.ui.view == View::Board {
                self.ui.cursor = (self.ui.cursor as i32 + sx.signum() as i32).rem_euclid(SLOTS as i32) as usize;
            } else if matches!(self.ui.view, View::Face | View::Edit) {
                self.neighbour(sx.signum() as i32);
            }
        }
        self.prev_stick = sx;
    }

    fn update_tuner(&mut self) {
        self.tuner_tick += 1;
        if self.tuner_tick % 3 != 0 {
            return;
        }
        let rate = self.sh.rate.get();
        let mut win = vec![0.0f32; 4096];
        if let Ok(ring) = self.sh.ring.try_lock() {
            let w = self.sh.ring_w.load(Ordering::Acquire) as usize;
            for (i, o) in win.iter_mut().enumerate() {
                *o = ring[(w.wrapping_sub(4096).wrapping_add(i)) & (RING - 1)];
            }
        } else {
            return;
        }
        match detect(&win, rate, self.a4) {
            Some(p) => {
                self.cents += (p.cents - self.cents) * if self.pitch.is_some() { 0.4 } else { 1.0 };
                self.pitch = Some(p);
                self.pitch_hold = 10;
            }
            None => {
                if self.pitch_hold > 0 {
                    self.pitch_hold -= 1;
                } else {
                    self.pitch = None;
                }
            }
        }
    }

    fn view_name(&self) -> &'static str {
        match self.ui.view {
            View::Board => "Board",
            View::Face => "Pedal",
            View::Edit => "Edit",
            View::Browse => "Add pedal",
            View::Tuner => "Tuner",
            View::Scenes => "Scenes",
            View::Setup => "Setup",
        }
    }

    fn paint(&mut self) {
        if self.board_count == 0 {
            self.refresh_board();
        }
        let f = Frame {
            sh: &self.sh,
            scenes: &self.scenes,
            cur_scene: self.cur_scene,
            pitch: self.pitch,
            cents: self.cents,
            toast: if self.toast.1 > 0 { &self.toast.0 } else { "" },
            tap_flash: self.tap_flash > 0,
            exp: self.exp_now,
            a4: self.a4,
            board: &self.board_name,
            board_count: self.board_count,
        };
        self.ui.draw(&mut self.canvas, &f);
    }

    fn refresh_board(&mut self) {
        let e = self.pre.entries();
        self.board_count = e.len();
        self.board_name = match self.pre.current().and_then(|i| e.get(i)) {
            Some(x) => x.name.clone(),
            None => String::from("Your own board"),
        };
    }

    pub fn picture(&mut self) -> &Canvas {
        if self.board_count == 0 {
            self.refresh_board();
        }
        self.paint();
        &self.canvas
    }
}

impl PedalboardApp {
    /// 0 live input, 1 demo guitar, 2 demo bass.
    pub fn input_mode(&self) -> u8 {
        if !self.sh.demo.load(Ordering::Relaxed) { 0 } else if self.sh.bass.load(Ordering::Relaxed) { 2 } else { 1 }
    }
}

impl PedalboardApp {
    fn base_len(&self) -> usize {
        self.slint_rows().len() - 5
    }
    fn layout_row(&self) -> (String, String, bool) {
        let v = if self.slide.is_some() {
            "Slide"
        } else if self.wide_on && self.slide_able {
            "Wide panels"
        } else if self.wide_on {
            "Wide"
        } else {
            "Classic"
        };
        ("Layout".to_string(), v.to_string(), false)
    }
    fn slide_dir() -> PathBuf {
        saves_dir(&crate::util::instance::save_key("pedalboard"))
    }

    pub(crate) fn wide_model(&self) -> wide::Model<'_> {
        wide::Model {
            sh: &self.sh,
            ui: &self.ui,
            scenes: &self.scenes,
            cur_scene: self.cur_scene,
            board: &self.board_name,
            board_count: self.board_count,
            toast: if self.toast.1 > 0 { &self.toast.0 } else { "" },
            pitch: self.pitch,
            cents: self.cents,
            a4: self.a4,
            tap_flash: self.tap_flash > 0,
        }
    }
    fn wide_paint<'a>(&self, sh: &'a Shared) -> wide::Paint<'a> {
        use board_view as bv;
        let drag = self.bd.filter(|d| d.moved && (d.id == bv::C_STRIP || d.id == bv::C_BOARD)).map(|d| {
            let (w, h) = if d.id == bv::C_STRIP { (704.0, bv::STRIP_H as f32) } else { (704.0, bv::BOARD_H as f32) };
            bv::DragView { pos: d.pos, x: d.fx * w, y: d.fy * h }
        });
        wide::Paint {
            sh,
            pitch: self.pitch,
            cents: self.cents,
            a4: self.a4,
            slot: self.ui.slot,
            pos: self.pos_of(self.ui.slot),
            cursor: self.ui.cursor,
            ctl: self.ui.ctl,
            held: self.bd.is_some_and(|d| bv::is_dial(d.id).is_some()),
            drag,
        }
    }

    /// A finger on one of the drawn surfaces (the strip, the board, a dial, a footswitch).
    fn touch_wide(&mut self, id: usize, fx: f32, fy: f32, phase: Phase) {
        use board_view as bv;
        match phase {
            Phase::Down => {
                let mut d = BDrag { id, fx0: fx, fy0: fy, fx, fy, v0: 0.0, pos: 0, foot: false, moved: false };
                if id == bv::C_STRIP {
                    d.pos = bv::strip_hit(fx * 704.0).unwrap_or(0);
                } else if id == bv::C_BOARD {
                    match bv::board_hit(fx * 704.0, fy * bv::BOARD_H as f32) {
                        Some((p, foot)) => (d.pos, d.foot) = (p, foot),
                        None => return,
                    }
                } else if let Some((ctl, _)) = bv::is_dial(id) {
                    self.ui.ctl = ctl;
                    d.v0 = self.sh.slots[self.ui.slot].pos(ctl);
                } else if id == bv::C_FOOT {
                    let s = self.ui.slot;
                    self.toggle_bypass(s);
                    return;
                }
                self.bd = Some(d);
            }
            Phase::Move => {
                let Some(mut d) = self.bd else { return };
                let (px, py) = (fx - d.fx, fy - d.fy);
                if let Some((ctl, small)) = bv::is_dial(id) {
                    let slot = self.ui.slot;
                    let h = if small { bv::SMALL_H } else { bv::BIG_H } as f32;
                    if let Some(def) = self.def(slot) {
                        // up turns it up: 100 px is the whole sweep, a finger well to the side turns it a quarter as fast
                        let side = ((fx - d.fx0).abs() * bv::BIG_W as f32 > 40.0) as u8;
                        if let Some(steps) = Ui::ctl_switch(def, ctl) {
                            let k = (-(fy - d.fy0) * h / 28.0).round() as i32;
                            let cur0 = (d.v0 * (steps - 1) as f32).round() as i32;
                            let nx = (cur0 + k).clamp(0, steps as i32 - 1);
                            self.set_norm(slot, ctl, nx as f32 / (steps - 1).max(1) as f32);
                            d.moved |= k != 0;
                        } else {
                            let now = self.sh.slots[slot].pos(ctl);
                            let gain = if side == 1 { 0.25 } else { 1.0 };
                            self.set_norm(slot, ctl, now - py * h / 100.0 * gain);
                            d.moved |= (fy - d.fy0).abs() * h > 3.0;
                        }
                    }
                } else if (id == bv::C_STRIP || id == bv::C_BOARD) && !d.foot && (d.moved || ((fx - d.fx0).abs() * 704.0).max((fy - d.fy0).abs() * 100.0) > 14.0) {
                    d.moved = true;
                }
                d.fx = fx;
                d.fy = fy;
                let _ = px;
                self.bd = Some(d);
            }
            Phase::Up => {
                let Some(d) = self.bd.take() else { return };
                if d.id == bv::C_STRIP || d.id == bv::C_BOARD {
                    if d.foot {
                        if d.fy >= 0.0 {
                            let s = self.slot_at(d.pos);
                            self.toggle_bypass(s);
                        }
                    } else if d.moved {
                        let to = if d.id == bv::C_STRIP { bv::strip_hit(d.fx * 704.0).unwrap_or(d.pos) } else { bv::board_drop(d.fx * 704.0, d.fy * bv::BOARD_H as f32) };
                        self.reorder(d.pos, to);
                    } else {
                        self.wide_act(wide::WAct::Ui(Act::Tile(d.pos)));
                    }
                } else if let Some((ctl, _)) = bv::is_dial(d.id) {
                    // a tap on a switch takes it to its next position
                    if !d.moved {
                        let slot = self.ui.slot;
                        if let Some(def) = self.def(slot) {
                            if let Some(steps) = Ui::ctl_switch(def, ctl) {
                                let cur = (self.sh.slots[slot].pos(ctl) * (steps - 1) as f32).round() as i32;
                                let nx = (cur + 1) % steps as i32;
                                self.set_norm(slot, ctl, nx as f32 / (steps - 1).max(1) as f32);
                            }
                        }
                    }
                }
            }
        }
    }

    /// The first time the wide canvas runs it opens on the first pedal of the board: the strip and its dials.
    fn start_wide(&mut self) {
        if self.started {
            return;
        }
        self.started = true;
        if let Some(pos) = (0..SLOTS).find(|p| self.kind(self.slot_at(*p)) != EMPTY) {
            let s = self.slot_at(pos);
            self.open_slot(s);
            self.seen = wide::P_PEDAL;
            self.core.want_panel(wide::P_PEDAL);
        }
    }

    pub(crate) fn wide_ws(&self) -> Vec<crate::ui_kit::wide_kit::Wd<wide::WAct>> {
        wide::build(&self.wide_model())
    }
    pub(crate) fn paint_wide(&mut self, view_x: i32) -> Vec<u8> {
        if self.board_count == 0 {
            self.refresh_board();
        }
        let ws = wide::build(&self.wide_model());
        let shared = Arc::clone(&self.sh);
        let p = self.wide_paint(&shared);
        self.core.paint(&ws, view_x, &mut |c, r, id| wide::paint_custom(c, r, id, &p))
    }
    pub(crate) fn pointer_wide(&mut self, x: f32, y: f32, view_x: f32) -> bool {
        let ws = self.wide_ws();
        let (hit, out) = self.core.pointer_at(&ws, x, y, view_x);
        self.apply_wide(out);
        hit
    }
    fn apply_wide(&mut self, out: WOut<wide::WAct>) {
        match out {
            WOut::None => {}
            WOut::Touch { id, fx, fy, phase } => self.touch_wide(id, fx, fy, phase),
            WOut::Act(a) => self.wide_act(a),
            WOut::Set { id, t, idx, first } => {
                // a double tap on a slider puts it back to its default
                let now = self.t0.elapsed().as_secs_f32();
                let again = first && self.wide_tap.map(|(p, at)| p == id && now - at < 0.45).unwrap_or(false);
                if first {
                    self.wide_tap = if again { None } else { Some((id, now)) };
                }
                if again {
                    if id <= RAMP {
                        let slot = self.ui.slot;
                        self.ui.ctl = id;
                        let d = match self.def(slot) {
                            Some(d) if id != RAMP && id < d.ctls.len() => d.ctls[id].def,
                            _ => 0.4,
                        };
                        self.set_norm(slot, id, d);
                    } else if let Some(a) = wide::board_act(id) {
                        let d = match a {
                            Act::Bal | Act::Width | Act::PanOut | Act::InGain => 0.5,
                            Act::OutGain => 0.7,
                            Act::Wet => 1.0,
                            Act::BpmSlide => (100.0 - 30.0) / 270.0,
                            _ => t,
                        };
                        if let Act::Toe(i) = a {
                            // the toe has no position until it is set: -1 is "off"
                            self.sh.slots[self.ui.slot].toe[i].set(-1.0);
                        } else {
                            self.slide(a, d);
                        }
                        self.dirty = true;
                    }
                    return;
                }
                if id <= RAMP {
                    let slot = self.ui.slot;
                    if first {
                        // a press only selects: writing the reported value back would snap it to the slider's grid
                        self.ui.ctl = id;
                        return;
                    }
                    let res = wide::res_of(self.def(slot), id);
                    let n = if idx >= 0 && res > 1 { idx as f32 / (res - 1) as f32 } else { t };
                    self.set_norm(slot, id, n);
                } else if let Some(a) = wide::board_act(id) {
                    if first {
                        return;
                    }
                    self.slide(a, t);
                    self.dirty = true;
                }
            }
        }
    }
    pub(crate) fn wide_act(&mut self, a: wide::WAct) {
        use wide::WAct;
        let before = self.ui.view;
        match a {
            WAct::Ui(Act::Tile(pos)) => {
                let s = self.slot_at(pos);
                self.open_slot(s);
            }
            WAct::Ui(x) => self.act(x),
            WAct::Move(d) => {
                let p = self.pos_of(self.ui.slot) as i32;
                let to = (p + d).clamp(0, SLOTS as i32 - 1) as usize;
                self.reorder(p as usize, to);
            }
            WAct::A4(d) => self.a4 = (self.a4 + d as f32).clamp(415.0, 466.0),
            WAct::Scroll(d) => {
                let n = self.def(self.ui.slot).map(|df| Ui::edit_rows(df).len()).unwrap_or(0);
                let max = n.saturating_sub(wide::EDIT_ROWS) as i32;
                self.ui.edit_scroll = (self.ui.edit_scroll as i32 + d * wide::EDIT_ROWS as i32).clamp(0, max) as usize;
            }
        }
        if self.ui.view != before {
            self.core.want_panel(wide::panel_of_view(self.ui.view));
        }
    }
    /// The hardware on the wide canvas: R1 is the next panel, the rest is what the old screen does with the view the
    /// panel stands for; a swipe moves the view along, and a view the app changes pulls its panel into sight.
    fn tick_wide(&mut self, input: &Input) {
        self.start_wide();
        self.core.tick();
        let panel = self.core.current_panel(&wide::SPEC);
        if panel != self.seen {
            self.seen = panel;
            self.ui.view = wide::view_of(panel);
        }
        if input.shoulder_press[1] {
            self.core.next_panel(&wide::SPEC, true);
            return;
        }
        let before = self.ui.view;
        self.hardware(input);
        if self.ui.view != before {
            let p = wide::panel_of_view(self.ui.view);
            self.seen = p;
            self.core.want_panel(p);
        }
    }
}

impl App for PedalboardApp {
    fn take_preset_request(&mut self) -> bool {
        std::mem::take(&mut self.preset_req)
    }
    fn instance_params(&self) -> Vec<Param> {
        let l = self.layout_row();
        let mut v = vec![Param { label: l.0, value: l.1, norm: None }];
        v.extend(self.core.pan_params());
        v
    }
    fn restore_params(&mut self, saved: &[Param]) {
        if let Some(l) = saved.iter().find(|p| p.label == "Layout") {
            self.wide_on = l.value != "Classic";
            if self.slide_able {
                // "Wide" is what a save made before the slide says: it opens as the slide
                self.slide = if l.value == "Classic" || l.value == "Wide panels" { None } else { self.slide.take().or_else(|| Some(slide::PbSlide::at(Self::slide_dir()))) };
            }
        }
        self.core.pan_restore(saved);
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        let base = self.base_len();
        if index == base {
            if delta != 0 && self.slide_able {
                // Slide, Wide panels, Classic, round again
                if self.slide.is_some() {
                    self.slide = None;
                    self.wide_on = true;
                } else if self.wide_on {
                    self.wide_on = false;
                } else {
                    self.wide_on = true;
                    self.slide = Some(slide::PbSlide::at(Self::slide_dir()));
                }
            } else if delta != 0 {
                self.wide_on = !self.wide_on;
            }
        } else if index > base {
            self.core.pan_adjust(index - base - 1, delta);
        }
    }
    fn wide(&self) -> Option<&'static crate::ui_kit::pan::WideSpec> {
        if self.slide.is_some() {
            return Some(slide::wide_for(self.slide_secs().len()));
        }
        self.wide_on.then_some(&wide::SPEC)
    }
    fn wide_modal(&self) -> bool {
        self.slide.is_some()
    }
    fn wide_own_bar(&self) -> bool {
        self.slide.is_some()
    }
    /// The slide keeps the platter: it turns the dial touched last (`slide.rs`). The other layouts leave it to the shell.
    fn platter(&self) -> Option<crate::platter::Motor> {
        self.slide.as_ref().map(|s| s.motor)
    }
    fn paint_window(&mut self, view_x: i32, _w: i32, _h: i32) -> Vec<u8> {
        if self.slide.is_some() {
            return self.slide_paint();
        }
        self.paint_wide(view_x)
    }
    fn slint_pointer_wide(&mut self, x: f32, y: f32, view_x: f32) -> bool {
        if self.slide.is_some() {
            return self.slide_pointer(x, y);
        }
        self.pointer_wide(x, y, view_x)
    }
    fn focus_panel(&mut self) -> Option<usize> {
        if self.slide.is_some() {
            return None;
        }
        self.core.take_focus()
    }
    fn take_panel_hop(&mut self) -> i32 {
        if self.slide.is_some() {
            self.core.take_hop();
            return 0;
        }
        self.core.take_hop()
    }
    fn pan_settings(&self) -> crate::ui_kit::pan::PanSettings {
        self.core.pan
    }
    fn presets(&mut self) -> Option<&mut dyn crate::app::PresetSource> {
        Some(&mut self.pre)
    }
    fn play_surface(&self) -> bool {
        true
    }
    /// L1 is this app's own: with it held, left / right goes to the next pedal and SELECT is the second press (bypass,
    /// open, add). Without this the shell blanks L1 in a play app's screen and none of that was reachable from the D-pad.
    fn owns_shoulders(&self) -> bool {
        true
    }
    fn wants_fullscreen(&self) -> bool {
        true
    }
    fn needs_background_audio(&self) -> bool {
        !self.sh.demo.load(Ordering::Relaxed) && self.sh.source.load(Ordering::Relaxed) != NO_SOURCE
    }
    /// What audio input `port` listens to now (`None`: no such port; `Some(None)`: nothing).
    fn audio_input_source(&self, port: usize) -> Option<Option<usize>> {
        (port == 0).then(|| crate::audio_bus::source_opt(self.sh.source.load(Ordering::Relaxed)))
    }
    fn set_audio_input(&mut self, port: usize, source: Option<usize>) -> bool {
        if port != 0 {
            return false;
        }
        self.sh.source.store(source.unwrap_or(NO_SOURCE), Ordering::Relaxed);
        self.sh.demo.store(false, Ordering::Relaxed);
        self.sh.bass.store(false, Ordering::Relaxed);
        true
    }
    fn hint(&self) -> String {
        if self.slide.is_some() {
            return "R1 NEXT SECTION - TOUCH A DIAL, THEN THE PLATTER TURNS IT (L1 FINE) - D-PAD AND STICK AS ON THE OLD SCREEN - HOLD A SLIDER FOR FINE".to_string();
        }
        if self.wide_on {
            return "SWIPE OR R1 FOR NEXT PANEL - D-PAD AND STICK AS ON THE OLD SCREEN - HOLD A SLIDER FOR FINE".to_string();
        }
        match self.ui.view {
            View::Board => "D-PAD CURSOR - SELECT BYPASS - L1+SELECT OPEN - PADS 1-10 FOOTSWITCH - R1 NEXT VIEW",
            View::Face if self.def(self.ui.slot).is_some_and(capture::is_capture) => "UP/DOWN CONTROL - LEFT/RIGHT VALUE - SELECT RESET - L1+SELECT BYPASS - TAP PREV/NEXT FOR CAPTURES",
            View::Face => "UP/DOWN CONTROL - LEFT/RIGHT VALUE - SELECT RESET - L1+SELECT BYPASS - R1 EDIT",
            View::Edit => "UP/DOWN ROW - LEFT/RIGHT VALUE - L1+SELECT RISE/FALL - TAP A SOURCE - SELECT BACK",
            View::Browse => "UP/DOWN ROW - LEFT/RIGHT PEDAL - L1+SELECT ADD - SELECT BACK - R1 CANCEL",
            View::Scenes => "LEFT/RIGHT PICK - L1+SELECT LOAD OR SAVE - SELECT RECALL/SAVE - R1 NEXT VIEW",
            View::Setup => "UP/DOWN ROW - LEFT/RIGHT VALUE - LAST ROW OUTPUT MODE - L1+SELECT INPUT",
            View::Tuner => "PLAY A STRING - LEFT/RIGHT REFERENCE PITCH - L1+SELECT MUTE",
        }
        .into()
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        let mut v = (|| {
        let slot = self.ui.slot;
        let s = |a: &str, b: String| (a.to_string(), b, false);
        vec![
            s("View", self.view_name().into()),
            s("Pedal", self.def(slot).map_or("empty".into(), |d| format!("{}: {}", self.pos_of(slot) + 1, d.name))),
            s("Scene", self.cur_scene.map_or("-".into(), |i| format!("{}", i + 1))),
            s("Routing", if self.sh.parallel.load(Ordering::Relaxed) { "Parallel" } else { "Series" }.into()),
            s("Input", ["Live", "Demo guitar", "Demo bass"][self.input_mode() as usize].into()),
            s("Tempo", format!("{:.0} BPM", self.sh.bpm.get())),
            s("Input gain", format!("{:+.1} dB", self.sh.in_gain_db())),
            s("Output level", format!("{:+.1} dB", self.sh.out_gain_db())),
            s("Output", OUT_MODES[self.sh.out_mode.load(Ordering::Relaxed).min(2) as usize].to_lowercase()),
            s("Width", format!("{:.0} %", self.sh.width.get() * 200.0)),
            s("Balance", format!("{:+.0}", (self.sh.pan.get() - 0.5) * 200.0)),
        ]
        })();
        v.push(self.layout_row());
        v.extend(self.core.pan.rows().into_iter().map(|(l, val)| (l.to_string(), val, false)));
        v
    }
    fn slint_row_shapes(&self) -> Vec<RowShape> {
        let sh = &self.sh;
        let n = self.slint_rows().len() - 5;
        let mut out: Vec<RowShape> = self.slint_rows()
            .iter()
            .take(n)
            .map(|(l, v, _)| match l.as_str() {
                "Tempo" => RowShape::slider(sh.bpm.get(), 30.0, 300.0),
                "Input gain" => RowShape::slider(sh.in_gain_db(), -18.0, 24.0),
                "Output level" => RowShape::slider(sh.out_gain_db(), -30.0, 9.0),
                "Width" => RowShape::slider(sh.width.get() * 200.0, 0.0, 200.0),
                "Balance" => RowShape::slider((sh.pan.get() - 0.5) * 200.0, -100.0, 100.0),
                _ => RowShape::from_text(v, false),
            })
            .collect();
        out.push(RowShape::choice(self.wide_on as usize, 2));
        out.extend(self.core.pan_shapes());
        out
    }
    fn slint_selected(&self) -> usize {
        0
    }
    fn slint_extra(&mut self) -> SlintExtra {
        if self.wide_on {
            if self.slide.is_some() {
                self.at = 0;
            } else if let Some(f) = self.core.take_focus() {
                self.at = f;
            }
            let at = self.at;
            return match crate::ui_kit::pan::rest_picture(self, at) {
                Some(e) => SlintExtra::Screen(e),
                None => SlintExtra::None,
            };
        }
        self.paint();
        SlintExtra::Screen(ScreenExtra { frame_rgba: self.canvas.px.clone(), width: PW as u32, height: PH as u32 })
    }
    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        if x < 0.0 || y < 0.0 {
            self.touch_up();
        } else if self.touch.is_none() {
            self.touch_down(x, y);
        } else {
            self.touch_move(x, y);
        }
    }
    fn tick(&mut self, input: &Input) {
        self.sh.reap();
        self.nam_warnings();
        self.board_tick += 1;
        if self.board_tick % 8 == 1 {
            self.refresh_board();
        }
        let rate = self.sh.rate.get();
        if (rate - self.built_rate).abs() > 1.0 {
            self.built_rate = rate;
            self.sh.rebuild_all();
        }
        for k in 0..2 {
            self.sh.hand[k].set(input.hands[k].clamp(0.0, 1.0));
        }
        self.exp_now = std::array::from_fn(|k| self.sh.exp[k].get().max(if k < 2 { input.hands[k] } else { 0.0 }).clamp(0.0, 1.0));
        let idx = (self.scene_cv.get().clamp(0.0, 1.0) * (SCENES - 1) as f32).round() as i32;
        if self.last_scene_cv >= 0 && idx != self.last_scene_cv {
            self.recall(idx as usize);
        }
        self.last_scene_cv = idx;
        self.toast.1 = self.toast.1.saturating_sub(1);
        self.tap_flash = self.tap_flash.saturating_sub(1);
        if self.slide.is_some() {
            self.tick_slide(input);
        } else if self.wide_on {
            self.tick_wide(input);
        } else {
            self.hardware(input);
        }
        if self.ui.view == View::Tuner {
            self.update_tuner();
        }
    }
    fn draw(&mut self, fb: &mut FrameBuffer) {
        use embedded_graphics::pixelcolor::Rgb565;
        use embedded_graphics::prelude::*;
        self.paint();
        let c = &self.canvas;
        let px = (0..HEIGHT as i32).flat_map(|y| {
            (0..WIDTH as i32).map(move |x| (x, y))
        }).map(|(x, y)| {
            let (sx, sy) = (x * PW as i32 / WIDTH as i32, y * PH as i32 / HEIGHT as i32);
            let i = ((sy * c.w + sx) * 4) as usize;
            Pixel(Point::new(x, y), Rgb565::new(c.px[i] >> 3, c.px[i + 1] >> 2, c.px[i + 2] >> 3))
        });
        let _ = fb.draw_iter(px);
    }
    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        if self.taken {
            return None;
        }
        self.taken = true;
        Some(Box::new(Board::new(Arc::clone(&self.sh), Arc::clone(&self.bus), Arc::clone(&self.out_bus), Arc::clone(&self.gain.0), Arc::clone(&self.gain.1)).with_stereo_bus(Arc::clone(&self.out_l), Arc::clone(&self.out_r))))
    }
    fn background_tick(&mut self) {
        if self.dirty {
            self.dirty = false;
            let _ = save_board(&self.dir, &Scene::capture(&self.sh, "Board"));
        }
    }
    fn silence(&mut self) {
        // new pedals have empty delay lines and reverb tanks
        self.sh.rebuild_all();
    }
    fn on_exit(&mut self) {
        let _ = save_board(&self.dir, &Scene::capture(&self.sh, "Board"));
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    let mut a = PedalboardApp::new(ctx.get(), ctx.get(), ctx.get(), saves_dir(&crate::util::instance::save_key("pedalboard")));
    a.wide_on = true;
    a.slide_able = true;
    a.slide = Some(slide::PbSlide::at(PedalboardApp::slide_dir()));
    Box::new(a)
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod wide_tests;
