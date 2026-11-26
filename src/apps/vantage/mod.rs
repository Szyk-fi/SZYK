//! Vantage: the two depth sensors as an instrument and as a lidar screen. Hold a hand over either sensor and it sounds;
//! the same hands draw themselves five ways: CLASSIC LIDAR (a radar sweep with phosphor returns), a POINT CLOUD, a
//! TERRAIN of ridge lines, an AURORA of particles and light, and a pitch wheel of RINGS. See docs/VANTAGE.md.
//!
//! The sensors are two time-of-flight sensors that each give one range number (`Input::hands`: 0 = no hand, rising to 1
//! as a hand comes close). One number each, no angle and no zones: the views draw that number over time and say so.
//! In the simulator the hands are the sensor strips of the frame, the O and P keys, or a drag on this app's picture.
//!
//! The sound runs on the audio thread (`engine.rs`, voices and effects in `dsp.rs`); the rules that turn a reading into
//! a note are in `model.rs`; the picture is painted into an RGBA canvas (`ui.rs` for the bars and the settings sheet,
//! `v_*.rs` for the five views, `live.rs` for what they remember).
//!
//! The SNAP has no depth sensors, so Vantage has no SNAP layout (nothing here is faked for it).

#![allow(dead_code)]

pub mod depth;
pub mod dsp;
pub mod engine;
pub mod live;
pub mod model;
pub mod ui;
pub mod v_aurora;
pub mod v_cloud;
pub mod v_ppi;
pub mod v_rings;
pub mod v_terrain;

#[cfg(test)]
mod engine_tests;
#[cfg(test)]
mod model_tests;
#[cfg(test)]
pub(crate) mod tests;

use crate::app::{App, Input, Param, RowShape, ScreenExtra, SlintExtra};
use crate::app::music_scales::ROOT_NAMES;
use crate::apps::pedalboard::canvas::Canvas;
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::note_bus::{NoteBus, NoteOut, NoteRoute};
use crate::util::AtomicF32;
use engine::*;
use live::*;
use model::*;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};
use ui::*;

pub const NAME: &str = "Vantage";
pub const ID: &str = "vantage";
/// Frames a status line stays up (at about 60 a second).
pub const STATUS_FRAMES: u32 = 150;

/// A row of the settings sheet.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Row {
    P(usize),
    Plays,
    /// A setting of the instrument the notes go to, listed under Plays in the list view (not on this app's own sheet).
    Inst(usize),
}

/// The sheet's rows, in pages of at most twelve: PLAY, RESPONSE and SOUND, PATTERNS.
pub const PAGES: [(usize, usize); 3] = [(0, 12), (12, 8), (20, 6)];
pub const ROWS: [Row; 26] = [
    Row::P(P_MODE),
    Row::P(P_VOICE),
    Row::P(P_HAND),
    Row::P(P_OTHER),
    Row::P(P_SCALE),
    Row::P(P_ROOT),
    Row::P(P_LOW),
    Row::P(P_RANGE),
    Row::P(P_GLIDE),
    Row::P(P_HOLD),
    Row::P(P_VIEW),
    Row::Plays,
    Row::P(P_CURVE_P),
    Row::P(P_CURVE_O),
    Row::P(P_FAR),
    Row::P(P_NEAR),
    Row::P(P_BRIGHT),
    Row::P(P_VIB),
    Row::P(P_ECHO),
    Row::P(P_SPACE),
    Row::P(P_CHORD),
    Row::P(P_PATTERN),
    Row::P(P_RATE),
    Row::P(P_BPM),
    Row::P(P_OFFSET),
    Row::P(P_DEPTH),
];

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
    pub src: [usize; 4],
    pub cv: [Arc<AtomicF32>; 2],
}

pub struct VantageApp {
    pub sh: Arc<Shared>,
    wiring: Option<Wiring>,
    route: NoteRoute,
    pub visuals: Visuals,
    pub depth: depth::Depth,
    pub live: Live,
    pub focus: usize,
    pub menu: bool,
    pub status: String,
    status_age: u32,
    /// The hands a finger or mouse has put on the picture (they stay where they are dropped).
    pub vhand: [f32; 2],
    grab: Option<usize>,
    down: bool,
    armed: bool,
    preset_request: bool,
    last_select: u32,
    pub frames: u32,
}

impl VantageApp {
    pub fn new(modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>, notes: Option<Arc<NoteBus>>) -> VantageApp {
        let (mix_level, ext_mix_level) = mixer.register(NAME, &modbus);
        let bus_mix = bus.register(NAME);
        bus_mix.lock().unwrap().reserve(16_384);
        let cv = [modbus.register("Vantage: Space"), modbus.register("Vantage: Brightness")];
        let names = ["V/Oct Out", "Gate Out", "Left Hand", "Right Hand"];
        let src = std::array::from_fn(|i| modbus.declare_source(ID, &format!("{NAME}: {}", names[i])).unwrap_or(usize::MAX));
        let (route, out) = NoteRoute::new(notes, NAME, ID, true);
        let sh = Arc::new(Shared::new());
        let wiring = Wiring { sh: Arc::clone(&sh), mix_level, ext_mix_level, bus_mix, notes: out, modbus, src, cv };
        VantageApp::build(sh, Some(wiring), route)
    }

    /// An app with no audio wiring (the tests build their own engine on its link).
    pub fn bare() -> VantageApp {
        let (route, _out) = NoteRoute::new(None, NAME, ID, true);
        VantageApp::build(Arc::new(Shared::new()), None, route)
    }

    fn build(sh: Arc<Shared>, wiring: Option<Wiring>, route: NoteRoute) -> VantageApp {
        VantageApp {
            sh,
            wiring,
            route,
            visuals: Visuals::new(),
            depth: depth::Depth::new(),
            live: Live::default(),
            focus: 0,
            menu: false,
            status: String::new(),
            status_age: 0,
            vhand: [0.0; 2],
            grab: None,
            down: false,
            armed: true,
            preset_request: false,
            last_select: 1000,
            frames: 0,
        }
    }

    pub fn say(&mut self, s: impl Into<String>) {
        self.status = s.into();
        self.status_age = 0;
    }

    // ------------------------------------------------------------------ the rows

    pub fn label(&self, r: Row) -> String {
        match r {
            Row::P(i) => DEFS[i].label.to_string(),
            Row::Plays => "Plays".to_string(),
            Row::Inst(i) => format!("  {}", self.route.settings().get(i).map_or(String::new(), |s| s.label.clone())),
        }
    }

    pub fn show(&self, i: usize) -> String {
        let v = self.sh.get(i);
        let pick = |names: &[&str]| names[(v.max(0) as usize).min(names.len() - 1)].to_string();
        match i {
            P_MODE => pick(&MODES),
            P_VOICE => pick(&VOICES),
            P_HAND => pick(&HANDS),
            P_OTHER => pick(&OTHERS),
            P_SCALE => scale_label(v),
            P_ROOT => ROOT_NAMES[v.rem_euclid(12) as usize].to_string(),
            P_LOW => note_name(v),
            P_RANGE => format!("{v} OCT"),
            P_GLIDE => format!("{:.0} MS", GLIDES_MS[v.clamp(0, 9) as usize]),
            P_HOLD => pick(&HOLDS),
            P_VIEW => pick(&VIEWS),
            P_CURVE_P | P_CURVE_O => pick(&CURVES),
            P_FAR => format!("{}%", (Window::from_settings(v, 0).far * 100.0).round() as i32),
            P_NEAR => format!("{}%", (Window::from_settings(0, v).near * 100.0).round() as i32),
            P_BRIGHT | P_VIB | P_ECHO | P_SPACE => format!("{}%", v * 10),
            P_CHORD => pick(&CHORDS),
            P_PATTERN => pick(&PATTERNS),
            P_RATE => RATES[v.clamp(0, 5) as usize].0.to_string(),
            P_BPM => format!("{v} BPM"),
            P_OFFSET => format!("{:+} ST", v),
            P_DEPTH => pick(&DEPTHS),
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
            Row::Plays | Row::Inst(_) => 0.0,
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
                    } else if coarse && (i == P_BPM || i == P_OFFSET) {
                        self.sh.t.set(i, self.sh.get(i) + 6 * d.signum());
                    } else {
                        self.sh.t.nudge(i, d);
                    }
                }
                if i == P_HOLD && self.sh.get(P_HOLD) == 0 {
                    self.sh.release.fetch_add(1, Relaxed);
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

    /// The rows as the list view and the generic readers see them: Plays first with the instrument's own settings listed
    /// under it (the menu rule for note sources), then this app's rows. The picture's own sheet (`ROWS`) keeps Plays on
    /// the first page and does not list the instrument's settings.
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
        self.sh.get(P_VIEW).clamp(0, 4) as usize
    }

    pub fn set_view(&mut self, v: usize) {
        self.sh.t.set(P_VIEW, v as i32);
    }

    /// The note a pad plays on the current scale: the lowest pad is the Low note's first scale note.
    pub fn pad_note(&self, pad: usize) -> i32 {
        let rank = crate::pad_order::rank(pad);
        let (low, scale, root) = (self.sh.get(P_LOW), self.sh.get(P_SCALE), self.sh.get(P_ROOT));
        if scale <= 0 {
            return low + rank as i32;
        }
        let mask = ScaleMask::new(scale, root);
        let first = mask.nearest(low as f32);
        mask.step(first, rank as i32).clamp(0, 127)
    }

    // ------------------------------------------------------------------ touch

    /// Puts a hand on the picture at height `y` (up is closer). The bottom edge takes the hand away.
    fn set_touch(&mut self, h: usize, y: f32) {
        let v = 1.0 - (y - PY as f32) / PH as f32;
        self.vhand[h] = if v < 0.05 { 0.0 } else { (0.03 + 0.97 * v).clamp(0.0, 1.0) };
    }

    pub fn pointer(&mut self, x: f32, y: f32) {
        if x < 0.0 || y < 0.0 {
            self.down = false;
            self.grab = None;
            return;
        }
        let first = !self.down;
        self.down = true;
        if !first {
            if let Some(h) = self.grab {
                if self.armed {
                    self.set_touch(h, y);
                }
            }
            return;
        }
        let rows_on_page = PAGES[self.page()].1;
        for hit in hits(self.menu, rows_on_page) {
            if !hit.contains(x, y) {
                continue;
            }
            match hit.id {
                HitId::Tab(i) => self.set_view(i),
                HitId::Mode => self.adjust(Row::P(P_MODE), 1, false),
                HitId::Menu => {
                    self.menu = true;
                }
                HitId::Hold => {
                    self.adjust(Row::P(P_HOLD), 1, false);
                    let on = self.sh.get(P_HOLD) != 0;
                    self.say(if on { "LATCH: THE NOTE STAYS WHEN YOUR HAND LEAVES" } else { "LATCH OFF" });
                }
                HitId::Plot => {
                    if self.armed {
                        let h = if x < W as f32 / 2.0 { 0 } else { 1 };
                        self.grab = Some(h);
                        self.set_touch(h, y);
                    }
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
                HitId::Release => {
                    self.sh.release.fetch_add(1, Relaxed);
                    self.say("LATCH RELEASED");
                }
                HitId::Close => self.menu = false,
            }
            return;
        }
    }

    // ------------------------------------------------------------------ the frame

    fn handle(&mut self, input: &Input) {
        let sh = Arc::clone(&self.sh);
        self.armed = !input.performance_off;
        sh.armed.store(self.armed, Relaxed);
        if !self.armed {
            self.grab = None;
            self.vhand = [0.0; 2];
        }
        // the hands: the sensors, and the ones a finger or mouse put on the picture
        let mut hands = [input.hands[0].max(self.vhand[0]), input.hands[1].max(self.vhand[1])];
        // zone grids, from the sensors or the simulator's model, give a better hand: its height from the whole silhouette
        let mut open = 0.5;
        if let Some((h, o)) = self.depth.step(sh.get(P_DEPTH), input, hands, 1.0 / 60.0) {
            hands = [h[0].max(self.vhand[0]), h[1].max(self.vhand[1])];
            open = o;
        }
        sh.open.set(open);
        sh.publish_hands(if self.armed { hands } else { [0.0; 2] });
        // pads and MIDI keys play the scale (lowest first), for a player with no sensors
        let pad = (0..16).filter(|i| self.armed && input.grid[*i]).min_by_key(|i| crate::pad_order::rank(*i));
        sh.pad.store(pad.map_or(-1, |i| self.pad_note(i)), Relaxed);
        let key = (0..128usize).find(|n| self.armed && input.midi_keys.0[*n] > 0);
        sh.key.store(key.map_or(-1, |n| n as i32), Relaxed);
        sh.stick[0].set(if input.stick[0].abs() < 0.04 { 0.0 } else { input.stick[0] });
        sh.stick[1].set(input.stick[1].max(input.mod_wheel));
        sh.bend.set(input.pitch_bend);
        if input.shoulder_press[1] {
            self.menu = !self.menu;
        }
        if input.stick_click {
            let on = sh.get(P_HOLD) == 0;
            self.sh.t.set(P_HOLD, on as i32);
            if !on {
                sh.release.fetch_add(1, Relaxed);
            }
            self.say(if on { "LATCH ON" } else { "LATCH OFF" });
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
            if input.dial2() != 0 {
                let v = (self.view() as i32 + input.dial2().signum()).rem_euclid(5) as usize;
                self.set_view(v);
            }
            if input.dial1() != 0 {
                self.adjust(Row::P(P_MODE), input.dial1().signum(), false);
            }
            if input.navigation_steps != 0 {
                self.adjust(Row::P(P_SCALE), -input.navigation_steps.signum(), false);
            }
            if input.nav_select {
                self.adjust(Row::P(P_VOICE), 1, false);
            }
        }
        self.last_select = self.last_select.saturating_add(1);
    }

    fn read_live(&mut self) {
        let sh = &self.sh;
        let o = &sh.out;
        let l = &mut self.live;
        for h in 0..2 {
            l.v[h] = o.hand_v[h].get();
            l.present[h] = o.present[h].load(Relaxed);
            l.semis[h] = o.semis[h].get();
            l.touch[h] = self.vhand[h] > 0.0;
        }
        for i in 0..NV {
            l.notes[i] = o.notes[i].load(Relaxed);
            l.amps[i] = o.amps[i].get();
        }
        for i in 0..8 {
            l.bands[i] = o.bands[i].get();
        }
        l.level = o.level.get();
        l.bright = o.bright.get();
        l.space = o.space.get();
        l.root = sh.get(P_ROOT);
        l.low = sh.get(P_LOW);
        l.range = sh.get(P_RANGE);
        l.scale = sh.get(P_SCALE);
        l.mode = sh.get(P_MODE);
        l.pitch_hand = sh.get(P_HAND).clamp(0, 1) as usize;
        l.depth = self.depth.live;
        l.armed = self.armed;
        l.latched = o.latched.load(Relaxed);
    }

    fn bars(&self) -> (String, String, [String; 2]) {
        let mask = ScaleMask::new(self.live.scale, self.live.root);
        let duet = self.sh.get(P_MODE) == 1;
        let nm = |h: usize| {
            if !duet && h != self.live.pitch_hand {
                return String::new();
            }
            let s = self.live.semis[h];
            let n = if self.live.scale <= 0 { s.round() as i32 } else { mask.nearest(s) };
            note_name(n)
        };
        (self.show(P_SCALE).replace("PENTATONIC", "PENT."), ROOT_NAMES[self.live.root.rem_euclid(12) as usize].to_string(), [nm(0), nm(1)])
    }

    pub fn paint(&mut self) -> Vec<u8> {
        let mut c = Canvas::new(W as usize, H as usize);
        c.fill(BG);
        let (scale, root, note) = self.bars();
        let mode = MODES[self.sh.get(P_MODE).clamp(0, 3) as usize];
        let voice = VOICES[self.sh.get(P_VOICE).clamp(0, 5) as usize];
        let bars = Bars {
            view: self.view(),
            mode,
            hold: self.sh.get(P_HOLD) != 0,
            latched: self.live.latched,
            armed: self.armed,
            stale: self.sh.out.stale.load(Relaxed),
            present: self.live.present,
            range: [1.0 - self.live.v[0], 1.0 - self.live.v[1]],
            note,
            pitch_hand: self.live.pitch_hand,
            scale: &scale,
            root: &root,
            voice,
            touch_hand: self.live.touch,
        };
        let live = self.live;
        self.visuals.paint(&mut c, &live, &bars);
        if self.menu {
            let rows = self.page_texts();
            let (a, _) = PAGES[self.page()];
            let hint = if self.status.is_empty() { String::new() } else { self.status.clone() };
            paint_menu(&mut c, &rows, self.focus - a, self.page(), PAGES.len(), &hint);
        } else {
            paint_top(&mut c, &bars, self.visuals.t);
            paint_bottom(&mut c, &bars, self.visuals.t);
            if !self.status.is_empty() {
                label(&mut c, &self.status, 360, PY + 8, crate::apps::pedalboard::canvas::Fnt::M, accent(), 0);
            }
        }
        c.px
    }

    pub fn lights(&self) -> [crate::led_output::PadColor; 16] {
        use crate::led_output::PadColor;
        let mut out = [PadColor::Off; 16];
        let mask = ScaleMask::new(self.live.scale, self.live.root);
        for i in 0..16 {
            let n = self.pad_note(i);
            let sounding = self.live.notes.iter().any(|x| *x == n);
            out[i] = if sounding {
                PadColor::Green
            } else if (n - self.live.root).rem_euclid(12) == 0 && mask.has(n) {
                PadColor::Blue
            } else {
                PadColor::Off
            };
        }
        out
    }

    /// Lets go of everything: the hands, the pads, the latch, any note ringing.
    fn let_go(&mut self) {
        self.grab = None;
        self.down = false;
        self.vhand = [0.0; 2];
        self.depth.clear();
        self.sh.publish_hands([0.0; 2]);
        self.sh.pad.store(-1, Relaxed);
        self.sh.key.store(-1, Relaxed);
        self.sh.stick[0].set(0.0);
        self.sh.stick[1].set(0.0);
        self.sh.release.fetch_add(1, Relaxed);
    }
}

impl App for VantageApp {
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
    fn supports_pad_lock(&self) -> bool {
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
        self.route.external() && self.sh.out.notes.iter().any(|n| n.load(Relaxed) >= 0)
    }
    fn hint(&self) -> String {
        if self.menu {
            "\u{2191}\u{2193} ROW \u{B7} \u{25C0}\u{25B6} VALUE \u{B7} SELECT RESETS \u{B7} R1 CLOSES".into()
        } else {
            "HANDS PLAY \u{B7} \u{25C0}\u{25B6} VIEW \u{B7} \u{2191}\u{2193} SCALE \u{B7} L1+\u{25C0}\u{25B6} MODE \u{B7} CLICK LATCH \u{B7} R1 SETTINGS".into()
        }
    }
    /// STOP and PANIC: everything quiet, the latch let go.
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
                    if d.max - d.min < 2 || matches!(*i, P_MODE | P_VOICE | P_HAND | P_OTHER | P_SCALE | P_ROOT | P_GLIDE | P_HOLD | P_VIEW | P_CURVE_P | P_CURVE_O | P_CHORD | P_PATTERN | P_RATE | P_DEPTH) {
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
    fn grid_led_overlay(&self) -> [crate::led_output::PadColor; 16] {
        self.lights()
    }
    fn tick(&mut self, input: &Input) {
        self.frames = self.frames.wrapping_add(1);
        if !self.status.is_empty() {
            self.status_age += 1;
            if self.status_age > STATUS_FRAMES {
                self.status.clear();
            }
        }
        self.sh.heartbeat();
        self.handle(input);
        self.read_live();
        let (live, view) = (self.live, self.view());
        self.visuals.update(&live, view, 1.0 / 60.0);
    }
    fn draw(&mut self, fb: &mut FrameBuffer) {
        use embedded_graphics::mono_font::MonoTextStyle;
        use embedded_graphics::pixelcolor::Rgb565;
        use embedded_graphics::prelude::*;
        use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
        use embedded_graphics::text::Text;
        Rectangle::new(Point::new(0, 0), Size::new(WIDTH as u32, HEIGHT as u32)).into_styled(PrimitiveStyle::with_fill(Rgb565::new(0, 0, 0))).draw(fb).ok();
        let ink = Rgb565::new(10, 56, 24);
        Text::new(NAME, Point::new(16, 30), MonoTextStyle::new(&crate::spleen_fonts::SPLEEN_16X32, ink)).draw(fb).ok();
        let line = format!("{}  {}  {}", MODES[self.sh.get(P_MODE).clamp(0, 3) as usize], VOICES[self.sh.get(P_VOICE).clamp(0, 5) as usize], VIEWS[self.view()]);
        Text::new(&line, Point::new(16, 60), MonoTextStyle::new(&crate::spleen_fonts::SPLEEN_6X12, ink)).draw(fb).ok();
        Text::new("HOLD A HAND OVER EITHER SENSOR", Point::new(16, 340), MonoTextStyle::new(&crate::spleen_fonts::SPLEEN_6X12, Rgb565::new(8, 30, 14))).draw(fb).ok();
    }
    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        self.wiring.take().map(|w| Box::new(VantageProcessor::new(w)) as Box<dyn AudioProcessor>)
    }
}

pub struct VantageProcessor {
    w: Wiring,
    eng: Box<Engine>,
    l: [f32; MAXB],
    r: [f32; MAXB],
    cur: [Option<(u8, u8)>; NV],
}

impl VantageProcessor {
    pub fn new(w: Wiring) -> VantageProcessor {
        VantageProcessor { w, eng: Engine::new(48_000.0), l: [0.0; MAXB], r: [0.0; MAXB], cur: [None; NV] }
    }
}

impl AudioProcessor for VantageProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        let ch = channels.max(1);
        let frames = buffer.len() / ch;
        if frames == 0 || !sample_rate.is_finite() || sample_rate < 1000.0 {
            return;
        }
        self.eng.set_rate(sample_rate);
        let w = &self.w;
        // the app is heard here unless its notes go to another instrument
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
                // the picture's analyser and the Scope read a mono copy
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
        // the notes it plays: one per sounding voice, to whatever instrument "Plays" names
        let now = *self.eng.sounding();
        for v in 0..NV {
            if self.cur[v] != now[v] {
                if let Some((old, _)) = self.cur[v] {
                    self.w.notes.note_off(old);
                }
                if let Some((new, vel)) = now[v] {
                    self.w.notes.note_on(new, vel);
                }
                self.cur[v] = now[v];
            }
        }
        let on = |b: bool| if b { 1.0 } else { 0.0 };
        let out = [self.eng.voct_cv, on(self.eng.gate_cv), self.eng.hand_cv[0], self.eng.hand_cv[1]];
        for (s, v) in self.w.src.iter().zip(out) {
            if *s != usize::MAX {
                self.w.modbus.set_source(*s, v);
            }
        }
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(VantageApp::new(ctx.get(), ctx.get(), ctx.get(), ctx.try_get()))
}
