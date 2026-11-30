//! PATINA: forty kinds of wear on any sound, from a clean tape to a collapse.
//!
//! An effect. Pick a source (the Input row: the audio input, Test Tone or any app) and the pads pick the wear:
//! forty characters in five banks of eight, ordered from subtle to extreme (bottom-left is the gentlest, the top
//! row of the last page the roughest). Each is a real model built from shared blocks (`patina/blocks.rs`,
//! `patina/wear.rs`): reels at two speeds, cassettes, a record, a radio, a phone line, a sampler, video tape,
//! toys, a chewed tape, a ghost, a collapse. AGE slides the chosen character from mild to ruined; AMOUNT is the
//! dry against the wet; NOISE and WOW scale the hiss and the speed error; MORPH crossfades from the chosen wear
//! (A) to a second one (B).
//!
//! Controls: pads pick the wear (A), L1 + a pad picks the second one (B); the D-pad up and down pick a setting,
//! left and right change it, SELECT puts it back; L1 + D-pad left or right moves AGE from anywhere; R1 opens the
//! menu. A hand over the left depth sensor ages the sound, over the right sensor it crossfades towards B.
//!
//! The wet path is delayed by a fixed 40 samples and the dry signal by the same, so any mix is free of comb
//! filtering. AMOUNT 0 passes the input through bit for bit. With nothing playing nothing is heard: the noise
//! bed only lives while the input has sounded in the last two seconds.
//!
//! Audio thread: no locks, no allocation (everything is made in `new`), NaN-guarded output.

#[path = "patina/blocks.rs"]
mod blocks;
#[path = "patina/wear.rs"]
mod wear;
#[path = "patina/icons.rs"]
mod icons;
/// The slide (look #2 "Kassett"): `create()` sets it, so the older tests stay on the Szyk panel.
#[path = "patina/slide.rs"]
pub mod slide;

use super::szyk_kit::{fill, polyline, scene, small, title, trace_push, trace_read, ParamDef, Params};
use super::voice_kit::{hardware_input, publish, source_shape, step_source, SourceReader};
use crate::app::{App, Input, RowShape, SlintExtra, SzykDial};
use crate::audio::AudioProcessor;
use crate::audio_bus::{source_opt, AudioBus, BUS_FRAMES, NO_SOURCE};
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::util::AtomicF32;
use blocks::DelayLine;
use embedded_graphics::pixelcolor::Rgb565;
use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use wear::{Wear, BANKS, BASE_DELAY, CHARS, NCH, PER_BANK};

pub const NAME: &str = "Patina";
pub const ID: &str = "patina";
const HISTORY: usize = 64;
const PAGES: usize = 3;

const P_WEAR: usize = 0;
const P_AGE: usize = 1;
const P_AMOUNT: usize = 2;
const P_NOISE: usize = 3;
const P_WOW: usize = 4;
const P_TO: usize = 5;
const P_MORPH: usize = 6;
const P_PAGE: usize = 7;
const P_LEVEL: usize = 8;

fn show_percent(v: f32) -> String {
    format!("{v:.0}%")
}
fn show_wear(v: f32) -> String {
    CHARS[(v.max(0.0) as usize).min(NCH - 1)].name.to_string()
}
fn show_page(v: f32) -> String {
    format!("{} OF {PAGES}", v as i32)
}

static DEFS: [ParamDef; 9] = [
    ParamDef { label: "Wear", lo: 0.0, hi: (NCH - 1) as f32, default: 4.0, step: 1.0, show: show_wear },
    ParamDef { label: "Age", lo: 0.0, hi: 100.0, default: 35.0, step: 5.0, show: show_percent },
    ParamDef { label: "Amount", lo: 0.0, hi: 100.0, default: 100.0, step: 5.0, show: show_percent },
    ParamDef { label: "Noise", lo: 0.0, hi: 200.0, default: 100.0, step: 10.0, show: show_percent },
    ParamDef { label: "Wow", lo: 0.0, hi: 200.0, default: 100.0, step: 10.0, show: show_percent },
    ParamDef { label: "Morph to", lo: 0.0, hi: (NCH - 1) as f32, default: 8.0, step: 1.0, show: show_wear },
    ParamDef { label: "Morph", lo: 0.0, hi: 100.0, default: 0.0, step: 5.0, show: show_percent },
    ParamDef { label: "Page", lo: 1.0, hi: PAGES as f32, default: 1.0, step: 1.0, show: show_page },
    ParamDef { label: "Level", lo: 0.0, hi: 150.0, default: 100.0, step: 5.0, show: show_percent },
];
/// The Input row, then the settings.
const ROWS: usize = DEFS.len() + 1;

// What the audio thread tells the screen (all real state).
const S_LEVEL: usize = 0;
const S_VU: usize = 1;
const S_REEL_A: usize = 2;
const S_REEL_B: usize = 3;
const S_POS: usize = 4;
const S_SPEED: usize = 5;
const S_ALIVE: usize = 6;
const S_OUT: usize = 7; // ..HISTORY+1: the output, one value a block
const S_LEN: usize = S_OUT + HISTORY + 1;

const BG: Rgb565 = Rgb565::new(3, 6, 2);
const TITLE: Rgb565 = Rgb565::new(28, 42, 10);
const DIM: Rgb565 = Rgb565::new(18, 32, 10);

struct Shared {
    source: AtomicUsize,
    hands: [AtomicF32; 2],
}

pub struct PatinaApp {
    params: Arc<Params>,
    scope: Arc<Vec<AtomicF32>>,
    sh: Arc<Shared>,
    bus: Arc<AudioBus>,
    own: usize,
    mixer_gain: (Arc<AtomicF32>, Arc<AtomicF32>),
    amount_cv: Arc<AtomicF32>,
    age_cv: Arc<AtomicF32>,
    bus_out: Arc<Mutex<Vec<f32>>>,
    menu: bool,
    row: usize,
    from: Cell<usize>,
    prev_pads: u16,
    taken: bool,
    /// The slide (`slide.rs`); `None`: the Szyk panel and its menu.
    slide: Option<crate::ui_kit::slide_kit::Slide>,
    /// The bank HOME's tiles show, PADS SET B, the wear last seen (the bank follows a new wear), a finger on HOME's keys.
    view_bank: usize,
    set_b: bool,
    seen_wear: usize,
    key_down: bool,
    slide_down: bool,
}

impl PatinaApp {
    /// Sets the character, its age and the morph in one go (the picture test and the tests use it; the pads and the D-pad do
    /// the same one step at a time).
    pub fn set_look(&mut self, wear: usize, age: f32, morph_to: usize, morph: f32) {
        self.params.set(P_WEAR, wear.min(NCH - 1) as f32);
        self.params.set(P_PAGE, (wear.min(NCH - 1) / 16 + 1) as f32);
        self.params.set(P_AGE, age);
        self.params.set(P_TO, morph_to.min(NCH - 1) as f32);
        self.params.set(P_MORPH, morph);
    }

    pub fn new(modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>) -> Self {
        let bus_out = bus.register(NAME);
        let own = bus.index_of(NAME).unwrap_or(NO_SOURCE);
        let mixer_gain = mixer.register(NAME, &modbus);
        Self {
            params: Params::new(&DEFS),
            scope: super::szyk_kit::scope(S_LEN),
            sh: Arc::new(Shared { source: AtomicUsize::new(NO_SOURCE), hands: [AtomicF32::new(0.0), AtomicF32::new(0.0)] }),
            bus,
            own,
            mixer_gain,
            amount_cv: modbus.register("Patina: Amount"),
            age_cv: modbus.register("Patina: Age"),
            bus_out,
            menu: false,
            row: 1,
            from: Cell::new(0),
            prev_pads: 0,
            taken: false,
            slide: None,
            view_bank: DEFS[P_WEAR].default as usize / PER_BANK,
            set_b: false,
            seen_wear: DEFS[P_WEAR].default as usize,
            key_down: false,
            slide_down: false,
        }
    }

    /// What the slide's pictures read besides the settings.
    fn slide_live(&self) -> crate::ui_kit::slide_kit::Live {
        let sc = &self.scope;
        let meters = vec![
            ("VB".to_string(), self.view_bank as f32),
            ("SETB".to_string(), if self.set_b { 1.0 } else { 0.0 }),
            ("PAGE".to_string(), self.params.get(P_PAGE)),
            ("POS".to_string(), sc[S_POS].get()),
            ("REEL A".to_string(), sc[S_REEL_A].get()),
            ("REEL B".to_string(), sc[S_REEL_B].get()),
            ("SPEED".to_string(), sc[S_SPEED].get()),
            ("Level".to_string(), sc[S_LEVEL].get()),
        ];
        let trace = trace_read(&sc[S_OUT..S_OUT + HISTORY + 1]);
        let status = if self.sh.source.load(Ordering::Relaxed) == NO_SOURCE { "No input: pick Test Tone".to_string() } else { self.source_name() };
        crate::ui_kit::slide_kit::Live { meters, trace, status, ..Default::default() }
    }

    fn slide_with<R>(&mut self, f: impl FnOnce(&mut dyn crate::app::play_kit::PlayHost) -> R) -> R {
        f(&mut crate::ui_kit::slide_kit::ParamsHost(&self.params))
    }

    /// Points the slide's theme file at another folder (tests).
    #[cfg(test)]
    pub fn set_slide_dir(&mut self, dir: std::path::PathBuf) {
        if let Some(s) = self.slide.as_mut() {
            s.set_dir(dir);
        }
    }

    /// Picks wear `ch` as A, or as B when PADS SET B is on or `b` is asked for.
    fn pick(&mut self, ch: usize, b: bool) {
        if ch >= NCH {
            return;
        }
        if b || self.set_b {
            self.params.set(P_TO, ch as f32);
        } else {
            self.params.set(P_WEAR, ch as f32);
            self.params.set(P_PAGE, (ch / 16 + 1) as f32);
        }
    }

    /// A finger landing on HOME's own keys (tiles, paging, A / B, default). True when one took it.
    fn home_key(&mut self, x: f32, y: f32) -> bool {
        let Some(s) = self.slide.as_ref() else { return false };
        if s.scroll.abs() > 0.5 {
            return false;
        }
        let lit = s.lit;
        match slide::key_at(x, y) {
            Some(slide::Key::Tile(j)) => self.pick(self.view_bank * PER_BANK + j, false),
            Some(slide::Key::Prev) => self.view_bank = (self.view_bank + BANKS.len() - 1) % BANKS.len(),
            Some(slide::Key::Next) => self.view_bank = (self.view_bank + 1) % BANKS.len(),
            Some(slide::Key::Ab) => self.set_b = !self.set_b,
            Some(slide::Key::Default) => {
                if lit < DEFS.len() {
                    self.params.reset(lit);
                    if lit == P_WEAR {
                        self.params.set(P_PAGE, (self.char_a() / 16 + 1) as f32);
                    }
                }
            }
            None => return false,
        }
        true
    }

    /// One frame with the slide up: the slide takes the platter, R1, K1, K2 and the D-pad; the pads pick the wear
    /// (L1 or PADS SET B: the second one) and the hands age and morph, as on the panel.
    fn tick_slide(&mut self, input: &Input, mut s: crate::ui_kit::slide_kit::Slide) {
        s.tick(&mut crate::ui_kit::slide_kit::ParamsHost(&self.params), input);
        self.slide = Some(s);
        let mask = input.grid.iter().enumerate().fold(0u16, |m, (i, d)| m | ((*d as u16) << i));
        let fresh = mask & !self.prev_pads;
        self.prev_pads = mask;
        if fresh != 0 {
            let page = (self.params.get(P_PAGE) as usize).clamp(1, PAGES) - 1;
            for pad in 0..16 {
                if fresh >> pad & 1 == 1 {
                    self.pick(page * 16 + crate::pad_order::rank(pad), input.shoulders[0]);
                }
            }
        }
        self.sh.hands[0].set(input.hands[0].clamp(0.0, 1.0));
        self.sh.hands[1].set(input.hands[1].clamp(0.0, 1.0));
        // HOME's tiles follow a newly picked wear to its bank
        let a = self.char_a();
        if a != self.seen_wear {
            self.seen_wear = a;
            self.view_bank = a / PER_BANK;
        }
    }

    fn source_name(&self) -> String {
        let s = self.sh.source.load(Ordering::Relaxed);
        if s == NO_SOURCE { "Audio input".into() } else { self.bus.source_name(s) }
    }

    fn rows(&self) -> Vec<(String, String, bool)> {
        let mut rows = vec![("Input".to_string(), self.source_name(), false)];
        rows.extend(self.params.rows());
        rows
    }

    fn edit(&mut self, row: usize, d: i32) {
        if row == 0 {
            let cur = self.sh.source.load(Ordering::Relaxed);
            self.sh.source.store(step_source(&self.bus, cur, d, &[self.own]), Ordering::Relaxed);
        } else if row <= DEFS.len() {
            self.params.nudge(row - 1, d);
            // The page follows the wear: stepping past the end of a page turns it.
            if row - 1 == P_WEAR {
                self.params.set(P_PAGE, (self.params.get(P_WEAR) as usize / 16 + 1) as f32);
            }
        }
    }

    /// The card for row `row` on the panel.
    fn card(&self, row: usize, lit: bool) -> SzykDial {
        if row == 0 {
            let src = self.sh.source.load(Ordering::Relaxed) != NO_SOURCE;
            SzykDial { label: "INPUT".into(), setting: "Input".into(), value: self.source_name().to_uppercase(), unit: String::new(), norm: if src { 1.0 } else { 0.0 }, lit }
        } else {
            self.params.dial(row - 1, lit)
        }
    }

    /// The four cards: a window of the rows with the selected one lit, moving as little as it must.
    fn cards(&self) -> Vec<SzykDial> {
        let room = 4usize;
        let mut from = self.from.get().min(ROWS - room);
        if self.row < from {
            from = self.row;
        } else if self.row >= from + room {
            from = self.row + 1 - room;
        }
        self.from.set(from);
        (from..from + room).map(|i| self.card(i, i == self.row)).collect()
    }

    fn char_a(&self) -> usize {
        (self.params.get(P_WEAR) as usize).min(NCH - 1)
    }
    fn char_b(&self) -> usize {
        (self.params.get(P_TO) as usize).min(NCH - 1)
    }
}

impl App for PatinaApp {
    fn play_surface(&self) -> bool {
        true
    }
    fn wants_fullscreen(&self) -> bool {
        self.slide.is_some()
    }
    fn wide(&self) -> Option<&'static crate::ui_kit::pan::WideSpec> {
        self.slide.as_ref().map(|s| s.spec.wide)
    }
    fn wide_modal(&self) -> bool {
        self.slide.is_some()
    }
    fn platter(&self) -> Option<crate::platter::Motor> {
        self.slide.as_ref().map(|s| s.motor)
    }
    fn paint_window(&mut self, _view_x: i32, _w: i32, _h: i32) -> Vec<u8> {
        let live = self.slide_live();
        match self.slide.take() {
            Some(s) => {
                let out = self.slide_with(|h| s.paint(&*h, live));
                self.slide = Some(s);
                out
            }
            None => Vec::new(),
        }
    }
    /// HOME's own keys answer first (the finger stays theirs until it lifts); everything else is the slide's.
    fn slint_pointer_wide(&mut self, x: f32, y: f32, _view_x: f32) -> bool {
        if self.slide.is_none() {
            return false;
        }
        let lift = x < 0.0 || y < 0.0;
        if self.key_down {
            if lift {
                self.key_down = false;
            }
            return true;
        }
        if !lift && !self.slide_down && self.home_key(x, y) {
            self.key_down = true;
            return true;
        }
        self.slide_down = !lift;
        match self.slide.take() {
            Some(mut s) => {
                let r = self.slide_with(|h| s.pointer(h, x, y));
                self.slide = Some(s);
                r
            }
            None => false,
        }
    }
    fn instrument_settings(&self) -> Vec<crate::app::Setting> {
        if self.slide.is_some() {
            // the slide's controls are the settings themselves, in their own order (the source is the shell's)
            return self.params.rows().into_iter().map(|(label, value, _)| crate::app::Setting { label, value }).collect();
        }
        self.slint_rows().into_iter().filter(|(_, _, g)| !g).map(|(label, value, _)| crate::app::Setting { label, value }).collect()
    }
    fn owns_shoulders(&self) -> bool {
        true
    }
    fn audio_input_source(&self, port: usize) -> Option<Option<usize>> {
        (port == 0).then(|| source_opt(self.sh.source.load(Ordering::Relaxed)))
    }
    fn set_audio_input(&mut self, port: usize, source: Option<usize>) -> bool {
        if port != 0 {
            return false;
        }
        self.sh.source.store(source.unwrap_or(NO_SOURCE), Ordering::Relaxed);
        true
    }
    fn needs_background_audio(&self) -> bool {
        self.sh.source.load(Ordering::Relaxed) != NO_SOURCE
    }
    fn hint(&self) -> String {
        if self.menu {
            "\u{2191}\u{2193} ROW \u{B7} \u{25C0}\u{25B6} VALUE \u{B7} SELECT DEFAULT \u{B7} R1 PLAY VIEW".into()
        } else {
            "PADS WEAR \u{B7} L1+PAD MORPH TO \u{B7} \u{2191}\u{2193} PICK \u{B7} \u{25C0}\u{25B6} CHANGE \u{B7} L1+\u{25C0}\u{25B6} AGE \u{B7} SELECT DEFAULT \u{B7} R1 MENU".into()
        }
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        self.rows()
    }
    fn slint_selected(&self) -> usize {
        self.row
    }
    fn slint_row_shapes(&self) -> Vec<RowShape> {
        let mut shapes = vec![source_shape(&self.bus, self.sh.source.load(Ordering::Relaxed), &[self.own])];
        shapes.extend(self.params.shapes());
        shapes
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        self.edit(index, delta);
    }
    fn reset_setting(&mut self, label: &str) -> bool {
        match self.params.index(label) {
            Some(i) => {
                self.params.reset(i);
                true
            }
            None if label == "Input" => self.reset_row(0),
            None => false,
        }
    }
    fn reset_row(&mut self, row: usize) -> bool {
        if row == 0 {
            self.sh.source.store(NO_SOURCE, Ordering::Relaxed);
            true
        } else if row <= DEFS.len() {
            self.params.reset(row - 1);
            true
        } else {
            false
        }
    }
    fn focus_setting(&mut self, label: &str) -> bool {
        if label == "Input" {
            self.row = 0;
            return true;
        }
        match self.params.index(label) {
            Some(i) => {
                self.row = i + 1;
                true
            }
            None => false,
        }
    }
    // SELECT resets the selected setting here, so a tap on a menu row must not also press it.
    fn row_tap_presses_select(&self) -> bool {
        false
    }
    fn instance_params(&self) -> Vec<crate::app::Param> {
        self.params.save()
    }
    fn restore_params(&mut self, saved: &[crate::app::Param]) {
        self.params.restore(saved);
    }

    fn tick(&mut self, input: &Input) {
        if let Some(s) = self.slide.take() {
            self.tick_slide(input, s);
            return;
        }
        if input.shoulder_press[1] {
            self.menu = !self.menu;
        }
        if input.navigation_steps != 0 {
            self.row = (self.row as i32 + input.navigation_steps).rem_euclid(ROWS as i32) as usize;
        }
        // D-pad left and right (the shell sends them as nav_x and, from the keyboard, also as the second dial).
        let lr = if input.nav_x != 0 { input.nav_x } else { input.knob2 };
        if input.shoulders[0] {
            // The second dial: L1 and the D-pad's left and right, AGE from anywhere.
            let d = lr + input.knob1;
            if d != 0 {
                self.params.nudge(P_AGE, d);
            }
        } else {
            if lr != 0 {
                self.edit(self.row, lr);
            }
            if input.knob1 != 0 {
                self.params.nudge(P_AGE, input.knob1);
            }
        }
        if input.knob1_press || input.knob2_press {
            self.reset_row(self.row);
        }
        // The pads pick a wear on the page; L1 and a pad picks the one to morph to.
        let mask = if self.menu { 0 } else { input.grid.iter().enumerate().fold(0u16, |m, (i, d)| m | ((*d as u16) << i)) };
        let fresh = mask & !self.prev_pads;
        self.prev_pads = mask;
        if fresh != 0 {
            let page = (self.params.get(P_PAGE) as usize).clamp(1, PAGES) - 1;
            for pad in 0..16 {
                if fresh >> pad & 1 == 1 {
                    let ch = page * 16 + crate::pad_order::rank(pad);
                    if ch < NCH {
                        self.params.set(if input.shoulders[0] { P_TO } else { P_WEAR }, ch as f32);
                    }
                }
            }
        }
        let hand = |i: usize| if self.menu { 0.0 } else { input.hands[i].clamp(0.0, 1.0) };
        self.sh.hands[0].set(hand(0));
        self.sh.hands[1].set(hand(1));
    }

    fn slint_extra(&mut self) -> SlintExtra {
        if self.slide.is_some() {
            return match crate::ui_kit::pan::rest_picture(self, 0) {
                Some(e) => SlintExtra::Screen(e),
                None => SlintExtra::None,
            };
        }
        if self.menu {
            return SlintExtra::None;
        }
        let p = &self.params;
        let sc = &self.scope;
        let (a, b) = (self.char_a(), self.char_b());
        let morph = (p.get(P_MORPH) / 100.0).clamp(0.0, 1.0);
        let age = p.get(P_AGE);
        let alive = sc[S_ALIVE].get();
        let has_source = self.sh.source.load(Ordering::Relaxed) != NO_SOURCE;
        // The ladder: forty ticks, a taller one at the start of each bank, and the wear (and the morph target).
        let lx = |i: usize| 14.0 + i as f32 * 12.2;
        let mut ladder = String::new();
        for i in 0..NCH {
            let h = if i % PER_BANK == 0 { 14.0 } else { 7.0 };
            ladder.push_str(&format!("M {:.1} {:.1} L {:.1} {:.1} ", lx(i), 24.0 - h, lx(i), 24.0));
        }
        let mark = |i: usize| format!("M {:.1} 4 L {:.1} 28 M {:.1} 4 L {:.1} 4 ", lx(i), lx(i), lx(i) - 4.0, lx(i) + 4.0);
        let second = if morph > 0.0 { mark(b) } else { String::new() };
        // The tape: two reels whose packs trade size as the tape goes by, spokes turning with the real speed.
        let pos = sc[S_POS].get().clamp(0.0, 1.0);
        let (ra, rb) = (24.0 + 40.0 * (1.0 - pos), 24.0 + 40.0 * pos);
        let (ca, cb) = ((110.0f32, 170.0f32), (410.0f32, 170.0f32));
        let mut spokes = String::new();
        for (c, ang) in [(ca, sc[S_REEL_A].get()), (cb, sc[S_REEL_B].get())] {
            for k in 0..3 {
                let t = (ang + k as f32 / 3.0) * std::f32::consts::TAU;
                spokes.push_str(&format!("M {:.1} {:.1} L {:.1} {:.1} ", c.0, c.1, c.0 + 12.0 * t.cos(), c.1 + 12.0 * t.sin()));
            }
        }
        let mut quiet = ladder;
        quiet.push_str(&format!("M {:.1} {:.1} L 225 232 M 295 232 L {:.1} {:.1} M 225 226 L 295 226 L 295 240 L 225 240 L 225 226 ", ca.0 + ra * 0.62, ca.1 + ra * 0.78, cb.0 - rb * 0.62, cb.1 + rb * 0.78));
        // The needle: the output level on a scale from -40 to +3 dB, with a meter's own ballistics.
        let vu = sc[S_VU].get();
        let vu_db = if vu > 1.0e-4 { 20.0 * vu.log10() } else { -80.0 };
        let n = ((vu_db + 40.0) / 43.0).clamp(0.0, 1.0);
        let (pivot, radius) = ((260.0f32, 175.0f32), 70.0f32);
        let at = |t: f32, r: f32| {
            let a = (-50.0 + 100.0 * t).to_radians();
            (pivot.0 + r * a.sin(), pivot.1 - r * a.cos())
        };
        quiet.push_str(&polyline((0..=20).map(|i| at(i as f32 / 20.0, radius))));
        for i in 0..=8 {
            let (p0, p1) = (at(i as f32 / 8.0, radius), at(i as f32 / 8.0, radius - 8.0));
            quiet.push_str(&format!("M {:.1} {:.1} L {:.1} {:.1} ", p0.0, p0.1, p1.0, p1.1));
        }
        let tip = at(n, radius - 6.0);
        let needle = format!("M {:.1} {:.1} L {:.1} {:.1} ", pivot.0, pivot.1, tip.0, tip.1);
        let out_trace = trace_read(&sc[S_OUT..S_OUT + HISTORY + 1]);
        let wave = polyline(out_trace.iter().enumerate().map(|(i, v)| (i as f32 * 520.0 / (HISTORY - 1) as f32, 26.0 - v.clamp(-1.0, 1.0) * 22.0)));
        let level = sc[S_LEVEL].get().min(1.0);
        let marks = vec![
            ca.0, ca.1, ra, 0.0, cb.0, cb.1, rb, 0.0, ca.0, ca.1, 13.0, 4.0, cb.0, cb.1, 13.0, 4.0, 260.0, 233.0, 6.0 + level * 22.0, 3.0,
        ];
        let status = if morph > 0.0 { format!("{} + {}", CHARS[a].name, CHARS[b].name) } else { CHARS[a].name.to_string() };
        let kicker = if has_source { format!("{}  \u{B7}  SPEED {:.1}%", self.source_name().to_uppercase(), sc[S_SPEED].get() * 100.0) } else { "NO INPUT: PICK TEST TONE AS THE SOURCE".to_string() };
        let mut pads = [0.0f32; 16];
        let page = (p.get(P_PAGE) as usize).clamp(1, PAGES) - 1;
        for (pad, lit) in pads.iter_mut().enumerate() {
            let ch = page * 16 + crate::pad_order::rank(pad);
            *lit = if ch == a { 1.0 } else if morph > 0.0 && ch == b { 0.5 } else { 0.0 };
        }
        let mut extra = scene(
            20,
            "PATINA",
            &kicker,
            &status,
            alive > 0.05,
            level,
            self.cards(),
            [quiet, spokes + &mark(a), second + &needle, wave],
            pads,
            marks,
            "OUTPUT",
            "PADS wear   L1+PAD morph to   D-PAD pick and change   L1+D-PAD age   R1 menu",
        );
        let sub = if has_source {
            format!("BANK {} {}   \u{B7}   AGE {:.0}%   \u{B7}   PAGE {} OF {PAGES}", a / PER_BANK + 1, BANKS[a / PER_BANK], age, page + 1)
        } else {
            "NO INPUT PATCHED: PICK TEST TONE AS THE SOURCE TO HEAR IT".to_string()
        };
        let to = if morph > 0.0 { format!("{:.0}% {}", morph * 100.0, CHARS[b].name) } else { String::new() };
        extra.labels.extend([CHARS[a].name.to_string(), sub, to]);
        SlintExtra::Szyk(extra)
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        fill(fb, 0, 0, WIDTH as u32, HEIGHT as u32, BG);
        title(fb, NAME, TITLE);
        let a = self.char_a();
        small(fb, &format!("{}   {}", self.source_name(), CHARS[a].name), 20, 120, TITLE);
        for (i, (label, value, _)) in self.rows().iter().enumerate().take(ROWS) {
            let y = 150 + i as i32 * 18;
            small(fb, &format!("{}{}  {}", if i == self.row { "> " } else { "  " }, label, value), 20, y, if i == self.row { TITLE } else { DIM });
        }
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        if self.taken {
            return None;
        }
        self.taken = true;
        Some(Box::new(Proc {
            params: Arc::clone(&self.params),
            scope: Arc::clone(&self.scope),
            sh: Arc::clone(&self.sh),
            reader: SourceReader::new(Arc::clone(&self.bus)),
            hw: hardware_input(&self.bus),
            mono_in: Vec::with_capacity(BUS_FRAMES),
            wet_a: vec![0.0; BUS_FRAMES],
            wet_b: vec![0.0; BUS_FRAMES],
            pre: vec![0.0; BUS_FRAMES],
            dry: DelayLine::new(128),
            a: Wear::new(0x7061_7469),
            b: Wear::new(0x6e61_7469),
            gain: (Arc::clone(&self.mixer_gain.0), Arc::clone(&self.mixer_gain.1)),
            amount_cv: Arc::clone(&self.amount_cv),
            age_cv: Arc::clone(&self.age_cv),
            bus_out: Arc::clone(&self.bus_out),
            amount_s: -1.0,
            morph_s: 0.0,
            vu: 0.0,
            pos: 0.0,
            reel: [0.0; 2],
        }))
    }
}

struct Proc {
    params: Arc<Params>,
    scope: Arc<Vec<AtomicF32>>,
    sh: Arc<Shared>,
    reader: SourceReader,
    hw: usize,
    mono_in: Vec<f32>,
    wet_a: Vec<f32>,
    wet_b: Vec<f32>,
    pre: Vec<f32>,
    dry: DelayLine,
    a: Wear,
    b: Wear,
    gain: (Arc<AtomicF32>, Arc<AtomicF32>),
    amount_cv: Arc<AtomicF32>,
    age_cv: Arc<AtomicF32>,
    bus_out: Arc<Mutex<Vec<f32>>>,
    amount_s: f32,
    morph_s: f32,
    vu: f32,
    pos: f32,
    reel: [f32; 2],
}

impl AudioProcessor for Proc {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sr: f32) {
        buffer.fill(0.0);
        let channels = channels.max(1);
        let frames = (buffer.len() / channels).min(BUS_FRAMES);
        if frames == 0 || !sr.is_finite() || sr < 8000.0 {
            return;
        }
        let p = &self.params;
        let src = self.sh.source.load(Ordering::Relaxed);
        let src = if src == NO_SOURCE { self.hw } else { src };
        self.mono_in.clear();
        self.mono_in.extend(self.reader.read(src).iter().take(frames));
        self.mono_in.resize(frames, 0.0);
        let hand = [self.sh.hands[0].get(), self.sh.hands[1].get()];
        let amount = (p.get(P_AMOUNT) / 100.0 + self.amount_cv.get()).clamp(0.0, 1.0);
        let age_p = p.get(P_AGE) / 100.0;
        let age = (age_p + hand[0] * (1.0 - age_p) + self.age_cv.get()).clamp(0.0, 1.0);
        let morph_p = p.get(P_MORPH) / 100.0;
        let morph = (morph_p + hand[1] * (1.0 - morph_p)).clamp(0.0, 1.0);
        let (noise, wow) = (p.get(P_NOISE) / 100.0, p.get(P_WOW) / 100.0);
        let (ca, cb) = ((p.get(P_WEAR) as usize).min(NCH - 1), (p.get(P_TO) as usize).min(NCH - 1));
        self.a.set(ca, age, noise, wow);
        self.a.process(&self.mono_in, &mut self.wet_a[..frames], sr);
        let morphing = morph > 0.0005 || self.morph_s > 0.0005;
        if morphing {
            self.b.set(cb, age, noise, wow);
            self.b.process(&self.mono_in, &mut self.wet_b[..frames], sr);
        }
        if self.amount_s < 0.0 {
            self.amount_s = amount;
        }
        let own_level = (p.get(P_LEVEL) / 100.0).clamp(0.0, 1.5);
        let level = own_level * (self.gain.0.get() + self.gain.1.get()).clamp(0.0, 1.0);
        let (mut peak, mut energy) = (0.0f32, 0.0f32);
        for n in 0..frames {
            let x = self.mono_in[n];
            self.dry.write(x);
            // Smoothed so that moving AMOUNT or MORPH does not click; at rest they snap to the exact value.
            self.amount_s += (amount - self.amount_s) * 0.004;
            if (amount - self.amount_s).abs() < 1.0e-4 {
                self.amount_s = amount;
            }
            self.morph_s += (morph - self.morph_s) * 0.004;
            if (morph - self.morph_s).abs() < 1.0e-4 {
                self.morph_s = morph;
            }
            let wet = if morphing { self.wet_a[n] + (self.wet_b[n] - self.wet_a[n]) * self.morph_s } else { self.wet_a[n] };
            let s = if self.amount_s == 0.0 { x } else { self.dry.read_lin(BASE_DELAY as f32) * (1.0 - self.amount_s) + wet * self.amount_s };
            let s = if s.is_finite() { s.clamp(-4.0, 4.0) } else { 0.0 };
            self.pre[n] = s * own_level;
            let v = s * level;
            peak = peak.max(v.abs());
            energy += v * v;
            for c in buffer[n * channels..(n + 1) * channels].iter_mut() {
                *c = v;
            }
        }
        publish(&self.bus_out, &self.pre[..frames]);
        // The screen: meter ballistics (about 0.3 s), the tape's position and the reels' turn.
        let dt = frames as f32 / sr;
        let rms = (energy / frames as f32).sqrt();
        self.vu += (rms - self.vu) * (1.0 - (-dt / 0.3).exp());
        let moving = self.a.presence();
        let spd = self.a.speed * moving;
        self.pos += dt * spd / 40.0;
        if self.pos >= 1.0 {
            self.pos = 0.0;
        }
        let (rad_a, rad_b) = (0.4 + 0.6 * (1.0 - self.pos), 0.4 + 0.6 * self.pos);
        self.reel[0] = (self.reel[0] + dt * 0.8 * spd / rad_a).fract();
        self.reel[1] = (self.reel[1] + dt * 0.8 * spd / rad_b).fract();
        let sc = &self.scope;
        sc[S_LEVEL].set(peak);
        sc[S_VU].set(self.vu);
        sc[S_REEL_A].set(self.reel[0]);
        sc[S_REEL_B].set(self.reel[1]);
        sc[S_POS].set(self.pos);
        sc[S_SPEED].set(self.a.speed);
        sc[S_ALIVE].set(moving);
        trace_push(&sc[S_OUT..S_OUT + HISTORY + 1], self.pre[frames - 1].clamp(-1.0, 1.0));
    }
}

// `ctx` by that exact name: build.rs finds an app by this signature's text.
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    let mut app = PatinaApp::new(ctx.get(), ctx.get(), ctx.get());
    app.slide = Some(crate::ui_kit::slide_kit::Slide::new(&slide::SPEC));
    Box::new(app)
}

/// A fresh app with its slide up, for the slide's tests.
#[cfg(test)]
pub fn slide_test_app() -> PatinaApp {
    let modbus = Arc::new(ModBus::new());
    let mixer = Arc::new(MixerBus::new());
    let bus = Arc::new(AudioBus::new());
    let mut app = PatinaApp::new(modbus, mixer, bus);
    app.slide = Some(crate::ui_kit::slide_kit::Slide::new(&slide::SPEC));
    app
}

#[cfg(test)]
#[path = "patina/tests.rs"]
mod tests;
