//! Loom: a sequencer for the handheld. Sixteen tracks of sixteen patterns,
//! each pattern its own length (a sixteenth up to 32 bars) so tracks drift
//! against each other, four run modes, loop points, per-note chance,
//! conditions, ratchets, micro timing and parameter locks, a six-slot effect
//! chain per track, sections and a song, LFOs and automation, snapshots, undo
//! and hi-res (192 ppqn) recording. It plays instruments over cables on the
//! patch map: every track is a note output (with velocity) and also V/Oct,
//! Gate, Trig, Velocity and two mod lanes for modular use. See docs/SEQUENCER.md.

#[allow(dead_code)]
pub mod ctl;
#[allow(dead_code)]
pub mod engine;
#[allow(dead_code)]
pub mod fx;
#[allow(dead_code)]
pub mod model;
#[allow(dead_code)]
pub mod persist;
#[allow(dead_code)]
pub mod shared;
#[allow(dead_code)]
pub mod ui;

use crate::app::{App, Input, SeqExtra, Setting, SlintExtra};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::clock::Clock;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::led_output::PadColor;
use crate::mixer_bus::MixerBus;
use crate::modbus::{GateJack, ModBus};
use crate::note_bus::NoteBus;
use crate::spleen_fonts::{SPLEEN_16X32, SPLEEN_6X12};
use crate::util::AtomicF32;
use ctl::Ctl;
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use embedded_graphics::text::Text;
use engine::{Engine, Wiring, NAME};
use model::*;
use shared::Shared;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};
use ui::{nav, Id, Ui, View, B, H, P, W};

const BG: Rgb565 = Rgb565::new(0, 0, 0);
const INKC: Rgb565 = Rgb565::new(31, 63, 31);
const DIM: Rgb565 = Rgb565::new(14, 28, 14);
const MONO_MAX: usize = 8192;
pub const LAYERS: [&str; 4] = ["STEPS", "PLAY", "CHORD", "TRACKS"];

pub struct LoomApp {
    pub ctl: Ctl,
    pub ui: Ui,
    pub sh: Arc<Shared>,
    clock: Arc<Clock>,
    wiring: Option<Wiring>,
    run_jack: GateJack,
    run_was: bool,
    bus_out: Arc<Mutex<Vec<f32>>>,
    mix_level: Arc<AtomicF32>,
    ext_mix_level: Arc<AtomicF32>,
    prev_pads: [bool; 16],
    held: [[u8; 3]; 16],
    autosave_age: u32,
    pub autosave_dir: Option<std::path::PathBuf>,
    /// The slide (`slide_kit`), up as the app's face; L1 + R1 parks it and brings the sequencer's own editor back.
    slide: Option<crate::ui_kit::slide_kit::Slide>,
    parked: Option<crate::ui_kit::slide_kit::Slide>,
}

impl LoomApp {
    pub fn new(clock: Arc<Clock>, notes: Option<Arc<NoteBus>>, modbus: Arc<ModBus>, audio_bus: Arc<AudioBus>, mixer_bus: Arc<MixerBus>) -> LoomApp {
        let sh = Arc::new(Shared::new());
        let (mix_level, ext_mix_level) = mixer_bus.register(NAME, &modbus);
        let bus_out = audio_bus.register(NAME);
        bus_out.lock().unwrap().reserve(MONO_MAX);
        let run_jack = GateJack::register(&modbus, &format!("{NAME}: Run"));
        let wiring = Wiring::build(Arc::clone(&sh), Arc::clone(&clock), notes.as_ref(), &modbus);
        let mut ctl = Ctl::new(Arc::clone(&sh), Arc::clone(&clock));
        ctl.routes = wiring.outs.iter().map(|o| o.route_handle()).collect();
        ctl.notes = notes.clone();
        let autosave_dir = if cfg!(test) { None } else { Some(persist::dir()) };
        if let Some(d) = &autosave_dir {
            if let Ok(p) = persist::load_from(d, persist::AUTOSAVE) {
                ctl.load_project(p);
            }
        }
        LoomApp { ctl, ui: Ui::new(), sh, clock, wiring: Some(wiring), run_jack, run_was: false, bus_out, mix_level, ext_mix_level, prev_pads: [false; 16], held: [[0; 3]; 16], autosave_age: 0, autosave_dir, slide: None, parked: None }
    }

    /// Puts the slide up as the app's face.
    pub fn with_slide(mut self) -> LoomApp {
        self.slide = Some(crate::ui_kit::slide_kit::Slide::new(&crate::apps::loom_slide::SPEC));
        self.parked = None;
        self
    }

    /// Points the slide's theme file at another folder (tests).
    pub fn set_slide_dir(&mut self, dir: std::path::PathBuf) {
        for s in [self.slide.as_mut(), self.parked.as_mut()].into_iter().flatten() {
            s.set_dir(dir.clone());
        }
    }

    /// What the slide's pictures read besides the settings: each track's thread, the selected pattern, the beat.
    fn slide_live(&self) -> crate::ui_kit::slide_kit::Live {
        use crate::apps::loom_slide::fill_lane;
        let mut lanes = Vec::with_capacity(TRACKS + 1);
        for t in 0..TRACKS {
            let cur = self.ctl.playing_pat(t);
            let pd = self.ctl.pd(t, cur);
            let pos = self.sh.tr[t].pos.load(Relaxed);
            lanes.push(fill_lane(pd.len, pos, self.ctl.cfg(t).mute, t == self.ctl.sel, pd.notes.iter().map(|n| (n.eff_tick(pd.len_ticks()) as u32, n.len, n.key)), false));
        }
        let (t, ep) = (self.ctl.sel, self.ctl.edit_pat());
        let pd = self.ctl.pd(t, ep);
        let pos = if self.ctl.playing_pat(t) == ep { self.sh.tr[t].pos.load(Relaxed) } else { 0 };
        lanes.push(fill_lane(pd.len, pos, self.ctl.cfg(t).mute, true, pd.notes.iter().map(|n| (n.tick, n.len, n.key)), true));
        let snap = self.clock.snap();
        crate::ui_kit::slide_kit::Live { meters: vec![("Beat".into(), (snap.beat.rem_euclid(4.0)) as f32)], lanes, running: Some(self.clock.running()), ..Default::default() }
    }

    /// Lends the slide the settings as a `PlayHost`.
    fn slide_with<R>(&mut self, f: impl FnOnce(&mut dyn crate::app::play_kit::PlayHost) -> R) -> R {
        f(&mut LoomKit { ctl: &mut self.ctl, ui: &mut self.ui, clock: &self.clock })
    }

    pub fn frame(&mut self) -> SeqExtra {
        let (items, wids) = self.ui.frame(&self.ctl);
        self.ui.wids = wids;
        SeqExtra { items, w: W, h: H }
    }

    /// Touch and mouse in the panel's 784 x 360 units; (-1, -1) is a release.
    pub fn pointer(&mut self, x: f32, y: f32) {
        if self.ui.wids.is_empty() {
            self.frame();
        }
        self.ui.pointer(&mut self.ctl, x, y);
    }

    pub fn rect_of(&self, id: Id) -> Option<ui::R> {
        self.ui.wids.iter().find(|w| w.id == id).map(|w| w.r)
    }

    fn common(&mut self) {
        let edge = self.run_jack.poll();
        let high = self.run_jack.gate();
        if edge {
            self.clock.start();
        } else if self.run_was && !high {
            self.clock.stop();
        }
        self.run_was = high;
        self.ctl.pump_rec();
        self.autosave_age += 1;
        if self.autosave_age > 180 {
            self.autosave_age = 0;
            self.autosave();
        }
    }

    pub fn autosave(&mut self) {
        if self.ctl.dirty {
            if let Some(d) = &self.autosave_dir {
                if persist::save_to(d, persist::AUTOSAVE, &self.ctl.p).is_ok() {
                    self.ctl.dirty = false;
                }
            }
        }
    }

    fn play_key(&self, i: usize) -> u8 {
        let (row, col) = (i / 4, i % 4);
        let n = col as i32 + (3 - row as i32) * 3;
        if self.ctl.scale_lock {
            let b = self.ui.base_key as i32;
            let tonic = b - (b - self.ctl.p.root as i32).rem_euclid(12);
            degree_shift(tonic, self.ctl.p.root, self.ctl.p.scale, n).clamp(0, 127) as u8
        } else {
            (self.ui.base_key as i32 + col as i32 + (3 - row as i32) * 4).clamp(0, 127) as u8
        }
    }

    fn chord_keys(&self, i: usize) -> [u8; 3] {
        let b = self.ui.base_key as i32;
        let (r, s) = (self.ctl.p.root, self.ctl.p.scale);
        let tonic = b - (b - r as i32).rem_euclid(12);
        let root = degree_shift(tonic, r, s, i as i32);
        [root.clamp(0, 127) as u8, degree_shift(root, r, s, 2).clamp(0, 127) as u8, degree_shift(root, r, s, 4).clamp(0, 127) as u8]
    }

    fn pad_press(&mut self, i: usize, input: &Input) {
        let vel = self.ui.new_vel.max(40);
        match self.ui.layer % LAYERS.len() {
            1 => {
                let k = self.play_key(i);
                self.held[i] = [k, 0, 0];
                self.sh.live.note_on(k, vel);
            }
            2 => {
                let ks = self.chord_keys(i);
                self.held[i] = ks;
                for k in ks {
                    self.sh.live.note_on(k, vel);
                }
            }
            3 => {
                if input.shoulders[0] {
                    self.ctl.toggle_mute(i);
                } else {
                    self.ctl.select_track(i);
                    self.ui.sel_note = None;
                }
            }
            _ => self.step_pad(i, vel),
        }
    }

    fn step_pad(&mut self, i: usize, vel: u8) {
        let t = self.ctl.sel;
        match self.ui.view {
            View::Tracks => self.ctl.launch_pattern(t, i),
            View::Roll => {
                let drum = self.ctl.cfg(t).kind == Kind::Drum;
                let page = (self.ui.cur_tick / (16 * STEP)) as usize * 16;
                let ep = self.ctl.edit_pat();
                let (step, key) = if drum { (page + (i % 4) * 4 + (i / 4), DRUM_KEYS[(self.ui.page % 2) * 4 + i / 4 % 4]) } else { (page + i, self.ui.cur_key) };
                if step < self.ctl.pd(t, ep).len as usize {
                    self.ctl.toggle_step(t, ep, step, key, vel);
                    self.ui.sel_note = None;
                }
            }
            View::Song => self.ctl.launch_section(i),
            View::Fx | View::Mod => {
                self.ctl.select_track(i);
                self.ui.sel_note = None;
            }
        }
    }

    fn pad_release(&mut self, i: usize) {
        for k in std::mem::take(&mut self.held[i]) {
            if k != 0 {
                self.sh.live.note_off(k);
            }
        }
    }

    fn release_all(&mut self) {
        for i in 0..16 {
            self.pad_release(i);
        }
        self.prev_pads = [false; 16];
    }

    fn centre(&mut self) {
        match self.ui.focus {
            Id::Roll => self.roll_select(),
            id => self.ui.press(&mut self.ctl, id),
        }
    }

    fn roll_select(&mut self) {
        let (t, ep) = (self.ctl.sel, self.ctl.edit_pat());
        let tick = self.ui.cur_tick.max(0) as u32;
        let key = self.ui.cur_key;
        match self.ctl.note_at(t, ep, tick, key) {
            Some(i) => self.ui.sel_note = Some(i),
            None => {
                let len = if self.ctl.cfg(t).kind == Kind::Drum { self.ui.grid_ticks().min(24) } else { self.ui.grid_ticks() };
                let n = Note::new(tick, len as u32, key, self.ui.new_vel);
                self.ui.sel_note = self.ctl.add_note(t, ep, n);
            }
        }
    }

    fn reset_focus(&mut self) {
        let (t, ep) = (self.ctl.sel, self.ctl.edit_pat());
        match self.ui.focus {
            Id::Roll => {
                if let Some(i) = self.ctl.note_at(t, ep, self.ui.cur_tick.max(0) as u32, self.ui.cur_key) {
                    self.ctl.remove_note(t, ep, i);
                    self.ui.sel_note = None;
                }
            }
            Id::Cell(tt, p) => {
                self.ctl.select_track(tt as usize);
                self.ctl.clear_pattern(tt as usize, p as usize);
                self.ui.say("Pattern cleared");
            }
            Id::Mute(tt) => {
                if self.ctl.cfg(tt as usize).mute {
                    self.ctl.toggle_mute(tt as usize);
                }
            }
            Id::Slider(P::Transp) | Id::Stp(P::Transp, _) => {
                let d = -(self.ctl.cfg(t).transpose as i32);
                if d != 0 {
                    self.ui.p_adjust(&mut self.ctl, P::Transp, d);
                }
            }
            _ => {}
        }
    }

    fn roll_cursor(&mut self, dx: i32, dy: i32) {
        let (t, ep) = (self.ctl.sel, self.ctl.edit_pat());
        let len = self.ctl.pd(t, ep).len_ticks();
        let g = self.ui.grid_ticks();
        if dx != 0 {
            self.ui.cur_tick = (self.ui.cur_tick + dx as i64 * g).clamp(0, (len - 1).max(0) / g * g);
            let span = (ui::CW * STEP as f32 / self.ui.ppx()) as i64;
            if self.ui.cur_tick < self.ui.left {
                self.ui.left = self.ui.cur_tick;
            } else if self.ui.cur_tick >= self.ui.left + span - g {
                self.ui.left = self.ui.cur_tick - span + 2 * g;
            }
            self.ui.left = self.ui.left.max(0);
        }
        if dy != 0 {
            if self.ctl.cfg(t).kind == Kind::Drum {
                let i = DRUM_KEYS.iter().position(|k| *k == self.ui.cur_key).unwrap_or(0) as i32;
                self.ui.cur_key = DRUM_KEYS[(i + dy).clamp(0, DRUM_KEYS.len() as i32 - 1) as usize];
            } else {
                let k = self.ui.cur_key as i32;
                let nk = if self.ctl.scale_lock { degree_shift(k, self.ctl.p.root, self.ctl.p.scale, -dy) } else { k - dy };
                self.ui.cur_key = nk.clamp(0, 127) as u8;
                let rows = self.ui.rows(&self.ctl) as i32;
                if (self.ui.cur_key as i32) > self.ui.top_key {
                    self.ui.top_key = self.ui.cur_key as i32;
                } else if (self.ui.cur_key as i32) <= self.ui.top_key - rows {
                    self.ui.top_key = self.ui.cur_key as i32 + rows - 1;
                }
            }
        }
        self.ui.sel_note = self.ctl.note_at(t, ep, self.ui.cur_tick.max(0) as u32, self.ui.cur_key);
    }

    fn dpad(&mut self, input: &Input) {
        let (dx, dy) = (input.nav_x.signum(), input.navigation_steps.signum());
        if dx == 0 && dy == 0 {
            return;
        }
        if input.shoulders[0] {
            if dx != 0 {
                self.ctl.set_bpm(self.clock.bpm() + dx as f32);
            }
            if dy != 0 && self.ui.focus == Id::Roll {
                self.ui.focus = Id::Tab(View::Roll);
            }
            return;
        }
        let cur = self.ui.focus;
        if cur == Id::Roll && self.ui.view == View::Roll {
            if dy > 0 && self.ui.cur_key == 0 {
                return;
            }
            self.roll_cursor(dx, dy);
            return;
        }
        if let (true, Id::Stp(p, _) | Id::Slider(p)) = (dx != 0 && cur.adjustable(), cur) {
            self.ui.p_adjust(&mut self.ctl, p, dx);
            return;
        }
        let mut f = cur;
        if let Some(n) = nav(&self.ui.wids, f, (dx, dy)) {
            f = n;
        } else if self.ui.view == View::Tracks && dy != 0 {
            if let Id::Cell(t, p) = cur {
                let nt = (t as i32 + dy).clamp(0, TRACKS as i32 - 1) as u8;
                f = Id::Cell(nt, p);
                if nt as usize >= self.ui.t0 + 8 {
                    self.ui.t0 = nt as usize - 7;
                } else if (nt as usize) < self.ui.t0 {
                    self.ui.t0 = nt as usize;
                }
            }
        }
        self.ui.focus = f;
        match f {
            Id::Cell(t, p) => {
                self.ctl.select_track(t as usize);
                self.ctl.ed[t as usize] = p;
            }
            Id::Name(t) | Id::Mute(t) => self.ctl.select_track(t as usize),
            Id::Sec(s) => self.ui.sec_sel = s as usize,
            _ => {}
        }
    }

    fn handle(&mut self, input: &Input) {
        if input.shoulder_press[1] {
            let d = if input.shoulders[0] { -1 } else { 1 };
            let v = self.ui.view.step(d);
            self.ui.set_view(v);
        }
        if input.shoulders[0] && input.nav_select {
            self.reset_focus();
        } else if input.knob1_press || input.nav_select {
            self.centre();
        }
        self.dpad(input);
        for i in 0..16 {
            if input.grid[i] && !self.prev_pads[i] {
                self.pad_press(i, input);
            } else if !input.grid[i] && self.prev_pads[i] {
                self.pad_release(i);
            }
        }
        self.prev_pads = input.grid;
        if self.ctl.auto_rec && self.sh.playing.load(Relaxed) {
            let h = input.hands[0].max(input.hands[1]);
            let v = if h > 0.03 {
                Some(h)
            } else if input.stick[1].abs() > 0.05 {
                Some(input.stick[1] * 0.5 + 0.5)
            } else {
                None
            };
            if let Some(v) = v {
                let t = self.ctl.sel;
                let pat = self.ctl.playing_pat(t);
                let step = self.sh.tr[t].pos.load(Relaxed).max(0) as usize;
                self.ctl.set_auto(t, pat, self.ctl.auto_lane, step, (v.clamp(0.0, 1.0) * 127.0) as u8);
            }
        }
    }

    fn lights(&self) -> [PadColor; 16] {
        let mut out = [PadColor::Off; 16];
        let t = self.ctl.sel;
        let layer = self.ui.layer % LAYERS.len();
        match layer {
            0 => match self.ui.view {
                View::Tracks => {
                    for (p, o) in out.iter_mut().enumerate() {
                        *o = if self.ctl.playing_pat(t) == p {
                            PadColor::Green
                        } else if self.ctl.queued_pat(t) == Some(p) {
                            PadColor::Yellow
                        } else if !self.ctl.pd(t, p).is_empty() {
                            PadColor::Blue
                        } else {
                            PadColor::Off
                        };
                    }
                }
                View::Roll => {
                    let page = (self.ui.cur_tick / (16 * STEP)) as usize * 16;
                    let ep = self.ctl.edit_pat();
                    let head = self.sh.tr[t].pos.load(Relaxed).max(0) as usize;
                    for (i, o) in out.iter_mut().enumerate() {
                        let s = page + i;
                        let on = self.ctl.pd(t, ep).notes.iter().any(|n| n.key == self.ui.cur_key && n.tick as i64 / STEP == s as i64);
                        *o = if self.sh.playing.load(Relaxed) && head == s && self.ctl.playing_pat(t) == ep {
                            PadColor::Red
                        } else if on {
                            PadColor::Green
                        } else if s < self.ctl.pd(t, ep).len as usize {
                            PadColor::Blue
                        } else {
                            PadColor::Off
                        };
                    }
                }
                View::Song => {
                    for (s, o) in out.iter_mut().enumerate() {
                        *o = if self.sh.section_now.load(Relaxed) == s as i32 {
                            PadColor::Green
                        } else if self.ctl.p.sections[s].iter().any(|p| *p != NONE8) {
                            PadColor::Blue
                        } else {
                            PadColor::Off
                        };
                    }
                }
                _ => {
                    for (i, o) in out.iter_mut().enumerate() {
                        *o = if i == t { PadColor::Yellow } else { PadColor::Blue };
                    }
                }
            },
            3 => {
                for (i, o) in out.iter_mut().enumerate() {
                    *o = if self.ctl.cfg(i).mute {
                        PadColor::Red
                    } else if i == t {
                        PadColor::Yellow
                    } else {
                        PadColor::Blue
                    };
                }
            }
            _ => {
                for (i, o) in out.iter_mut().enumerate() {
                    *o = if self.held[i][0] != 0 {
                        PadColor::Red
                    } else if layer == 1 && self.play_key(i) % 12 == self.ctl.p.root {
                        PadColor::Yellow
                    } else {
                        PadColor::Blue
                    };
                }
            }
        }
        out
    }

    fn view_hint(&self) -> String {
        match (self.ui.view, self.ui.focus) {
            (View::Roll, Id::Roll) => "\u{25C0}\u{25B6} STEP \u{B7} \u{25B2}\u{25BC} PITCH \u{B7} SELECT NOTE \u{B7} L1+SELECT ERASE \u{B7} R1 VIEW".into(),
            (View::Tracks, _) => "\u{25C0}\u{25B6}\u{25B2}\u{25BC} MOVE \u{B7} SELECT LAUNCH \u{B7} L1+SELECT CLEAR \u{B7} R1 VIEW".into(),
            (View::Song, _) => "\u{25C0}\u{25B6}\u{25B2}\u{25BC} MOVE \u{B7} SELECT LAUNCH \u{B7} R1 VIEW".into(),
            _ => "\u{25C0}\u{25B6} VALUE \u{B7} \u{25B2}\u{25BC} MOVE \u{B7} SELECT PRESS \u{B7} R1 VIEW".into(),
        }
    }
}

impl LoomApp {
    fn adjust_row(&mut self, index: usize, delta: i32) {
        let d = delta.signum();
        match index {
            5 => self.ui.p_adjust(&mut self.ctl, P::Root, d),
            6 => self.ui.p_adjust(&mut self.ctl, P::Scale, d),
            0 => self.ui.p_adjust(&mut self.ctl, P::Track, d),
            1 => self.ui.p_adjust(&mut self.ctl, P::PatSel, d),
            2 => self.ctl.set_bpm(self.clock.bpm() + delta as f32 * 0.5),
            3 => self.ui.p_adjust(&mut self.ctl, P::Transp, d),
            _ => self.ctl.set_launch_q((self.ctl.p.launch_q as i32 + d).rem_euclid(Q_END as i32 + 1) as u8),
        }
    }
}

impl App for LoomApp {
    crate::slide_app_hooks!();

    fn needs_background_audio(&self) -> bool {
        self.clock.running() || self.sh.live.busy() || self.sh.playing.load(Relaxed)
    }
    fn play_surface(&self) -> bool {
        true
    }
    fn owns_shoulders(&self) -> bool {
        true
    }
    fn hint(&self) -> String {
        if self.slide.is_some() {
            return crate::ui_kit::slide_kit::HINT.into();
        }
        self.view_hint()
    }
    fn on_exit(&mut self) {
        self.release_all();
        self.ui.pointer(&mut self.ctl, -1.0, -1.0);
    }
    fn on_performance_blur(&mut self) {
        self.release_all();
    }
    fn grid_mode_label(&self) -> Option<&'static str> {
        Some(LAYERS[self.ui.layer % LAYERS.len()])
    }
    fn toggle_grid_mode(&mut self) {
        self.release_all();
        self.ui.layer = (self.ui.layer + 1) % LAYERS.len();
    }
    fn grid_led_overlay(&self) -> [PadColor; 16] {
        self.lights()
    }
    fn running(&self) -> Option<bool> {
        Some(self.clock.running())
    }
    fn toggle_running(&mut self) {
        self.ui.button(&mut self.ctl, B::Play);
    }
    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        if self.slide.is_none() {
            self.pointer(x, y);
        }
    }
    fn slint_extra(&mut self) -> SlintExtra {
        if self.slide.is_some() {
            return match crate::ui_kit::pan::rest_picture(self, 0) {
                Some(e) => SlintExtra::Screen(e),
                None => SlintExtra::None,
            };
        }
        SlintExtra::Seq(self.frame())
    }
    fn background_tick(&mut self) {
        self.common();
    }
    fn tick(&mut self, input: &Input) {
        if input.shoulders[0] && input.shoulder_press[1] && (self.slide.is_some() || self.parked.is_some()) {
            self.release_all();
            if self.slide.is_some() {
                self.parked = self.slide.take();
            } else {
                self.slide = self.parked.take();
            }
            return;
        }
        if let Some(mut s) = self.slide.take() {
            self.ui.tick();
            self.handle(&crate::ui_kit::slide_kit::Slide::strip(input));
            self.common();
            self.slide_with(|h| s.tick(h, input));
            self.slide = Some(s);
            return;
        }
        self.ui.tick();
        self.handle(input);
        self.common();
    }
    fn controller_settings(&self) -> Option<Vec<Setting>> {
        let t = self.ctl.sel;
        let row = |l: &str, v: String| Setting { label: l.into(), value: v };
        Some(vec![
            row("Track", format!("{} {}", t + 1, self.ctl.cfg(t).kind.name())),
            row("Pattern", format!("{}", self.ctl.edit_pat() + 1)),
            row("Tempo", format!("{:.1}", self.clock.bpm())),
            row("Transpose", format!("{:+}", self.ctl.cfg(t).transpose)),
            row("Launch", Q_NAMES[self.ctl.p.launch_q as usize].to_string()),
            row("Root", self.ui.p_text(&self.ctl, P::Root).0),
            row("Scale", self.ui.p_text(&self.ctl, P::Scale).0),
        ])
    }
    fn slint_row_shapes(&self) -> Vec<crate::app::RowShape> {
        use crate::app::RowShape as S;
        // Same order as `controller_settings`.
        let t = self.ctl.sel;
        vec![
            S::choice(t, TRACKS),
            S::choice(self.ctl.edit_pat(), PATS),
            S::slider(self.clock.bpm(), 30.0, 300.0),
            S::slider(self.ctl.cfg(t).transpose as f32, -48.0, 48.0),
            S::choice(self.ctl.p.launch_q as usize, Q_NAMES.len()),
            S::choice(self.ctl.p.root as usize % 12, 12),
            S::choice(self.ctl.p.scale as usize, SCALES.len()),
        ]
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        self.controller_settings().unwrap_or_default().into_iter().map(|s| (s.label, s.value, false)).collect()
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        self.adjust_row(index, delta);
    }
    fn controller_adjust(&mut self, index: usize, delta: i32) {
        self.adjust_row(index, delta);
    }
    /// A double tap on a menu row: with the slide up the knobs are the slide's, so the row (one per slide control, same
    /// order) is put back exactly by the slide's own reset.
    fn reset_row(&mut self, row: usize) -> bool {
        if self.slide.is_none() || row >= KIT_LABELS.len() {
            return false;
        }
        self.slide_with(|h| h.kit_reset(row));
        true
    }
    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        let w = self.wiring.take()?;
        Some(Box::new(LoomProcessor {
            clock: Arc::clone(&self.clock),
            eng: Engine::new(w),
            bus_out: Arc::clone(&self.bus_out),
            mix_level: Arc::clone(&self.mix_level),
            ext_mix_level: Arc::clone(&self.ext_mix_level),
            mono: vec![0.0; MONO_MAX],
            click_env: 0.0,
            click_phase: 0.0,
            click_freq: 1500.0,
        }))
    }
    fn draw(&mut self, fb: &mut FrameBuffer) {
        Rectangle::new(Point::new(0, 0), Size::new(WIDTH as u32, HEIGHT as u32)).into_styled(PrimitiveStyle::with_fill(BG)).draw(fb).ok();
        Text::new(NAME, Point::new(16, 30), MonoTextStyle::new(&SPLEEN_16X32, INKC)).draw(fb).ok();
        let ink = MonoTextStyle::new(&SPLEEN_6X12, INKC);
        let dim = MonoTextStyle::new(&SPLEEN_6X12, DIM);
        let t = self.ctl.sel;
        let lines = [
            format!("View {}   Track {} {}   Pattern {}", self.ui.view.name(), t + 1, self.ctl.cfg(t).kind.name(), self.ctl.edit_pat() + 1),
            format!("Tempo {:.1}   {}   Launch {}", self.clock.bpm(), if self.clock.running() { "running" } else { "stopped" }, Q_NAMES[self.ctl.p.launch_q as usize]),
        ];
        for (i, l) in lines.iter().enumerate() {
            Text::new(l, Point::new(16, 60 + i as i32 * 16), ink).draw(fb).ok();
        }
        Text::new(&self.view_hint(), Point::new(16, 340), dim).draw(fb).ok();
    }
}

struct LoomProcessor {
    clock: Arc<Clock>,
    eng: Engine,
    bus_out: Arc<Mutex<Vec<f32>>>,
    mix_level: Arc<AtomicF32>,
    ext_mix_level: Arc<AtomicF32>,
    mono: Vec<f32>,
    click_env: f32,
    click_phase: f32,
    click_freq: f32,
}

impl AudioProcessor for LoomProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        let ch = channels.max(1);
        let frames = buffer.len() / ch;
        let snap0 = self.clock.snap();
        let mix = (self.mix_level.get() + self.ext_mix_level.get()).clamp(0.0, 2.0);
        let mut done = 0;
        while done < frames {
            let n = (frames - done).min(MONO_MAX);
            let mut snap = snap0;
            snap.beat = snap0.beat_at(done, sample_rate);
            self.eng.block(&snap, sample_rate, n);
            let mut next_click = 0;
            for k in 0..n {
                while next_click < self.eng.nclicks && self.eng.clicks[next_click].0 as usize <= k {
                    self.click_env = 1.0;
                    self.click_phase = 0.0;
                    self.click_freq = if self.eng.clicks[next_click].1 { 2200.0 } else { 1500.0 };
                    next_click += 1;
                }
                let s = if self.click_env > 0.001 {
                    self.click_phase += self.click_freq / sample_rate;
                    if self.click_phase >= 1.0 {
                        self.click_phase -= 1.0;
                    }
                    self.click_env *= 1.0 - 90.0 / sample_rate;
                    (self.click_phase * std::f32::consts::TAU).sin() * self.click_env * 0.35 * mix
                } else {
                    0.0
                };
                let at = (done + k) * ch;
                buffer[at] += s;
                if ch > 1 {
                    buffer[at + 1] += s;
                }
                self.mono[k] = s;
            }
            if let Ok(mut out) = self.bus_out.try_lock() {
                if done == 0 {
                    out.clear();
                }
                out.extend_from_slice(&self.mono[..n]);
            }
            done += n;
        }
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(LoomApp::new(Clock::shared(), ctx.try_get(), ctx.get(), ctx.get(), ctx.get()).with_slide())
}

/// A fresh app, slide up, for the slide's tests.
#[cfg(test)]
pub fn slide_test_app() -> LoomApp {
    LoomApp::new(Arc::new(Clock::new()), None, Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new())).with_slide()
}

/// The settings of the slide, as the kit sees them: the order of `controller_settings`.
struct LoomKit<'a> {
    ctl: &'a mut Ctl,
    ui: &'a mut Ui,
    clock: &'a Arc<Clock>,
}

const KIT_LABELS: [&str; 7] = ["Track", "Pattern", "Tempo", "Transpose", "Launch", "Root", "Scale"];

impl crate::app::play_kit::PlayHost for LoomKit<'_> {
    fn kit_control_count(&self) -> usize {
        KIT_LABELS.len()
    }
    fn kit_label(&self, i: usize) -> String {
        KIT_LABELS.get(i).copied().unwrap_or("").to_string()
    }
    fn kit_value(&self, i: usize) -> String {
        let t = self.ctl.sel;
        match i {
            0 => format!("{} {}", t + 1, self.ctl.cfg(t).kind.name()),
            1 => format!("{}", self.ctl.edit_pat() + 1),
            2 => format!("{:.1}", self.clock.bpm()),
            3 => format!("{:+}", self.ctl.cfg(t).transpose),
            4 => Q_NAMES[self.ctl.p.launch_q as usize % Q_NAMES.len()].to_string(),
            5 => self.ui.p_text(self.ctl, P::Root).0,
            6 => self.ui.p_text(self.ctl, P::Scale).0,
            _ => String::new(),
        }
    }
    fn kit_norm(&self, i: usize) -> Option<f32> {
        let t = self.ctl.sel;
        Some(match i {
            0 => t as f32 / (TRACKS - 1) as f32,
            1 => self.ctl.edit_pat() as f32 / (PATS - 1) as f32,
            2 => (self.clock.bpm() - 30.0) / 270.0,
            3 => (self.ctl.cfg(t).transpose as f32 + 48.0) / 96.0,
            4 => self.ctl.p.launch_q as f32 / Q_END as f32,
            5 => self.ctl.p.root as f32 / 11.0,
            6 => self.ctl.p.scale as f32 / (SCALES.len() - 1) as f32,
            _ => return None,
        }
        .clamp(0.0, 1.0))
    }
    fn kit_stepped(&self, i: usize) -> bool {
        i != 2 && i != 3
    }
    fn kit_steps(&self, i: usize) -> usize {
        match i {
            0 => TRACKS,
            1 => PATS,
            4 => Q_END as usize + 1,
            5 => 12,
            6 => SCALES.len(),
            _ => 0,
        }
    }
    fn kit_edit(&mut self, i: usize, delta: i32) {
        let d = delta.signum();
        match i {
            0 => self.ui.p_adjust(self.ctl, P::Track, d),
            1 => self.ui.p_adjust(self.ctl, P::PatSel, d),
            2 => self.ctl.set_bpm(self.clock.bpm() + delta as f32 * 0.5),
            3 => self.ui.p_adjust(self.ctl, P::Transp, d),
            4 => self.ctl.set_launch_q((self.ctl.p.launch_q as i32 + d).rem_euclid(Q_END as i32 + 1) as u8),
            5 => self.ui.p_adjust(self.ctl, P::Root, d),
            6 => self.ui.p_adjust(self.ctl, P::Scale, d),
            _ => {}
        }
    }
    fn kit_reset(&mut self, i: usize) {
        let d = Project::default();
        match i {
            0 => self.kit_set_norm(0, 0.0),
            1 => self.kit_set_norm(1, 0.0),
            2 => self.ctl.set_bpm(d.bpm),
            3 => {
                let t = self.ctl.sel;
                self.ctl.set_transpose(t, 0);
            }
            4 => self.ctl.set_launch_q(d.launch_q),
            5 => self.ctl.set_scale(d.root, self.ctl.p.scale),
            6 => self.ctl.set_scale(self.ctl.p.root, d.scale),
            _ => {}
        }
    }
    fn kit_set_norm(&mut self, i: usize, v: f32) {
        let v = v.clamp(0.0, 1.0);
        let pick = |n: usize| (v * (n - 1) as f32).round() as usize;
        let t = self.ctl.sel;
        match i {
            0 => {
                self.ctl.select_track(pick(TRACKS));
                self.ui.sel_note = None;
            }
            1 => {
                self.ctl.ed[t] = pick(PATS) as u8;
                self.ui.sel_note = None;
            }
            2 => self.ctl.set_bpm(((30.0 + v * 270.0) * 2.0).round() / 2.0),
            3 => self.ctl.set_transpose(t, (v * 96.0).round() as i32 - 48),
            4 => self.ctl.set_launch_q(pick(Q_END as usize + 1) as u8),
            5 => self.ctl.set_scale(pick(12) as u8, self.ctl.p.scale),
            6 => self.ctl.set_scale(self.ctl.p.root, pick(SCALES.len()) as u8),
            _ => {}
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
