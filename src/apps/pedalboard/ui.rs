//! The pedalboard's screens, drawn into an 800x480 canvas, and the touch zones each one leaves behind.
//!
//! Every view draws and registers its hit zones in the same pass, so what you can touch is exactly what is
//! on the screen. A zone is never smaller than 36x36 px (`Ui::zone` grows it around its centre); when zones
//! overlap the smallest one under the finger wins.

use super::canvas::*;
use super::defs::*;
use super::dsp::expmap;
use super::engine::*;
use super::model::*;
use super::art::{self, chrome, cable, dashed, glow, dull, glyph, jewel, nam_chip, plug, shade, sphere, texture, cat_colour, side_jack};
use super::capture::{self, ST_FAULT, ST_LOADING, ST_READY};
use std::sync::atomic::Ordering;

/// The chrome's own colours (the pedals bring theirs).
pub mod pal {
    pub const BG: u32 = 0x14161B;
    pub const PANEL: u32 = 0x1F222A;
    pub const PANEL_HI: u32 = 0x2A2E39;
    pub const EDGE: u32 = 0x3C4252;
    pub const INK: u32 = 0xEEF0F5;
    pub const DIM: u32 = 0xA7ADBC;
    pub const AMBER: u32 = 0xFFB02E;
    pub const TEAL: u32 = 0x4FD1C5;
    pub const GREEN: u32 = 0x5CE08A;
    pub const RED: u32 = 0xFF5A4F;
    pub const DARK: u32 = 0x0C0D10;
}
use pal::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Board,
    Face,
    Edit,
    Browse,
    Tuner,
    Scenes,
    Setup,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    View(View),
    /// A tile on the board, by position in the chain: tap opens it, a drag reorders.
    Tile(usize),
    Foot(usize),
    Aux(usize),
    Lane(usize),
    /// A face knob or switch (control index; `RAMP` for the ramp time).
    Knob(usize),
    Toggle(usize),
    /// A slider row in Edit (set the value by position).
    Slide(usize),
    Seg(usize, usize),
    Src(usize),
    Dir(usize),
    Toe(usize),
    Opt(u8),
    Cat(usize),
    Pick(usize),
    /// A capture pedal's picker: step to the previous (-1) or next (+1) `.nam` file.
    Cap(i32),
    /// Picker: previous / next page, previous / next first letter, and the star on a card (index in the list).
    Page(i32),
    Letter(i32),
    Fav(usize),
    Scene(usize),
    SceneMode(bool),
    Tap,
    Parallel(bool),
    Bal,
    Wet,
    /// Output mode: 0 mono, 1 stereo, 2 ping / spread.
    OutMode(u8),
    /// Stereo width and output balance sliders.
    Width,
    PanOut,
    /// Parallel lanes: false = both feed both channels, true = lane A left, lane B right.
    Split(bool),
    InGain,
    OutGain,
    Source(bool),
    Mute,
    Replay,
    Back,
    Prev,
    Next,
    Swap,
    Clear,
    Edit,
    BpmSlide,
    /// Recall a scene straight from the board strip.
    SceneQuick(usize),
    /// The BOARDS button and the board-name chip: open the shell's preset sheet (the 200 boards and the user's own, with SAVE).
    Boards,
    /// The Input choice: Live, Demo guitar, Demo bass, round again.
    CycleInput,
    /// Demo bass.
    Bass,
    Nothing,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ZK {
    Tap,
    /// Vertical drag turns the control.
    Knob,
    /// Absolute position along `tx..tx+tw`.
    Slide,
    Tile,
}

#[derive(Clone, Copy, Debug)]
pub struct Zone {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub act: Act,
    pub k: ZK,
    pub tx: i32,
    pub tw: i32,
}
impl Zone {
    pub fn has(&self, px: f32, py: f32) -> bool {
        px >= self.x as f32 && py >= self.y as f32 && px < (self.x + self.w) as f32 && py < (self.y + self.h) as f32
    }
}

pub const MIN_TOUCH: i32 = 36;

/// The stereo / mono indicator: what the output is doing right now, or the chosen mode when it is silent.
pub fn stereo_tag(sh: &Shared) -> (&'static str, u32) {
    let mode = sh.out_mode.load(Ordering::Relaxed).min(2) as usize;
    let (rms, corr) = (sh.out_rms.get(), sh.corr.get());
    if mode == 0 {
        ("MONO", DIM)
    } else if rms > 1e-3 {
        if corr < -0.3 { ("PHASE!", RED) } else if corr > 0.999 { ("MONO", DIM) } else { ("STEREO", TEAL) }
    } else {
        (["MONO", "STEREO", "SPREAD"][mode], DIM)
    }
}

/// What the screens need from the app beyond the shared board.
pub struct Frame<'a> {
    pub sh: &'a Shared,
    pub scenes: &'a [Scene],
    pub cur_scene: Option<usize>,
    pub pitch: Option<Pitch>,
    pub cents: f32,
    pub toast: &'a str,
    pub tap_flash: bool,
    pub exp: [f32; NEXP],
    pub a4: f32,
    pub board: &'a str,
    pub board_count: usize,
}

/// The face's controls grid (see `Ui::face_grid`).
#[derive(Clone, Copy, Debug)]
pub struct FaceGrid { pub n: usize, pub cols: usize, pub rows: usize, pub gx: i32, pub gy: i32, pub gw: i32, pub tight: bool, pub cw: i32, pub ch: i32, pub kr: f32 }

pub struct Ui {
    pub view: View,
    /// The slot being worked on (physical slot index, not chain position).
    pub slot: usize,
    /// Chain position under the cursor on the board.
    pub cursor: usize,
    /// Selected control in Face and Edit.
    pub ctl: usize,
    pub cat: usize,
    pub pick: usize,
    /// Picker first-letter filter (0 = any), favourites and recent pedals by id.
    pub letter: u8,
    pub favs: Vec<String>,
    pub recent: Vec<String>,
    pub edit_scroll: usize,
    pub scene_save: bool,
    pub zones: Vec<Zone>,
    pub drag_from: Option<usize>,
    pub drag_to: Option<usize>,
    pub drag_xy: (f32, f32),
    pub drag_trash: bool,
    pub taps: crate::defaults::DoubleTap,
}

impl Ui {
    pub fn new() -> Ui {
        Ui { view: View::Board, slot: 0, cursor: 0, ctl: 0, cat: super::picker::F_ALL, pick: 0, letter: 0, favs: Vec::new(), recent: Vec::new(), edit_scroll: 0, scene_save: false, zones: Vec::new(), drag_from: None, drag_to: None, drag_xy: (0.0, 0.0), drag_trash: false, taps: Default::default() }
    }

    pub fn zone(&mut self, x: i32, y: i32, w: i32, h: i32, act: Act, k: ZK) {
        self.zone_t(x, y, w, h, act, k, x, w);
    }
    #[allow(clippy::too_many_arguments)]
    pub fn zone_t(&mut self, x: i32, y: i32, w: i32, h: i32, act: Act, k: ZK, tx: i32, tw: i32) {
        let (mut x, mut y, mut w, mut h) = (x, y, w, h);
        if w < MIN_TOUCH {
            x -= (MIN_TOUCH - w + 1) / 2;
            w = MIN_TOUCH;
        }
        if h < MIN_TOUCH {
            y -= (MIN_TOUCH - h + 1) / 2;
            h = MIN_TOUCH;
        }
        self.zones.push(Zone { x, y, w, h, act, k, tx, tw });
    }
    /// The zone under a point: of those containing it, the smallest; ties go to the later (drawn on top).
    pub fn hit(&self, px: f32, py: f32) -> Option<Zone> {
        let mut best: Option<Zone> = None;
        for z in self.zones.iter().filter(|z| z.has(px, py)) {
            if best.map_or(true, |b| z.w * z.h <= b.w * b.h) {
                best = Some(*z);
            }
        }
        best
    }

    // ------------------------------------------------------------------------------------------------ widgets

    /// A raised plate behind a group of controls.
    pub fn plate(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, r: f32) {
        c.rrect(x, y + 2, w, h, r, 0x07080A);
        c.rrect(x, y, w, h, r, 0x3B4150);
        c.gradient(x + 1, y + 1, w - 2, h - 2, r - 1.0, 0x2A2E39, 0x1B1E26);
    }

    fn button(&mut self, c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, label: &str, on: bool, act: Act) {
        self.button_c(c, x, y, w, h, label, on, act, AMBER);
    }

    #[allow(clippy::too_many_arguments)]
    fn button_c(&mut self, c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, label: &str, on: bool, act: Act, accent: u32) {
        let r = (h as f32 / 2.0).min(10.0);
        let (top, bot, edge) = if on { (shade(accent, 0.18), shade(accent, -0.2), shade(accent, 0.5)) } else { (0x363B48, 0x252932, 0x4C5365) };
        let fg = if on { DARK } else { INK };
        c.rrect(x, y + 1, w, h, r, 0x050607);
        c.rrect(x, y, w, h, r, edge);
        c.gradient(x + 1, y + 1, w - 2, h - 2, r - 1.0, top, bot);
        c.rect_a(x + r as i32, y + 2, w - 2 * r as i32, 1, 0xFFFFFF, if on { 0.45 } else { 0.16 });
        let f = if text_w(label, Fnt::M, 1) + 12 <= w { Fnt::M } else { Fnt::S };
        c.text(label, x + w / 2, y + (h - f.ch()) / 2, f, 1, fg, 0);
        self.zone(x, y, w, h, act, ZK::Tap);
    }

    #[allow(clippy::too_many_arguments)]
    fn knob(&mut self, c: &mut Canvas, cx: f32, cy: f32, r: f32, n: f32, look: &Look, sel: bool, toe: Option<f32>, live: Option<f32>) {
        art::knob(c, cx, cy, r, n, look, sel, toe, live, false, false);
    }

    /// A toggle lever for a switch with 2 or 3 positions, or a stepped selector beyond that.
    fn lever(&mut self, c: &mut Canvas, cx: f32, cy: f32, steps: usize, pos: usize, look: &Look, sel: bool) {
        if sel {
            art::glow(c, cx, cy, 46.0, AMBER, 0.25);
            c.rrect_line(cx as i32 - 26, cy as i32 - 32, 52, 64, 12.0, 2.5, AMBER);
        }
        if steps <= 3 {
            c.rrect(cx as i32 - 10, cy as i32 - 26, 20, 52, 10.0, 0x0A0B0D);
            c.rrect(cx as i32 - 9, cy as i32 - 25, 18, 50, 9.0, mix(look.body, 0x000000, 0.62));
            let t = if steps > 1 { pos as f32 / (steps - 1) as f32 } else { 0.0 };
            let ky = cy - 17.0 + 34.0 * t;
            c.circle_a(cx, ky + 3.0, 11.0, 0x000000, 0.5);
            art::sphere(c, cx, ky, 11.0, mix(look.knob, 0x000000, 0.35), mix(look.knob, 0xFFFFFF, 0.35));
            c.circle(cx, ky, 3.5, look.mark);
            for i in 0..steps {
                let ty = cy - 17.0 + 34.0 * i as f32 / (steps - 1).max(1) as f32;
                c.circle(cx + 19.0, ty, 2.2, if i == pos { look.led } else { mix(look.ink, look.body, 0.6) });
            }
        } else {
            let t = pos as f32 / (steps - 1) as f32;
            self.knob(c, cx, cy, 20.0, t, look, false, None, None);
            for i in 0..steps {
                let a = -2.356 + 4.712 * i as f32 / (steps - 1) as f32;
                c.circle(cx + a.sin() * 31.0, cy - a.cos() * 31.0, 2.2, if i == pos { look.led } else { mix(look.ink, look.body, 0.55) });
            }
        }
    }

    fn meter(&self, c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, peak: f32) {
        let db = 20.0 * peak.max(1e-5).log10();
        let lit = (((db + 48.0) / 48.0).clamp(0.0, 1.0) * 16.0).round() as i32;
        let sw = (w - 15) / 16;
        for i in 0..16 {
            let col = if i >= 14 { RED } else if i >= 11 { AMBER } else { GREEN };
            let on = i < lit;
            c.rrect(x + i * (sw + 1), y, sw, h, 1.5, if on { col } else { mix(col, BG, 0.82) });
        }
    }

    fn slider(&mut self, c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, n: f32, col: u32, act: Act) {
        let ty = y + h / 2 - 5;
        c.rrect(x, ty, w, 10, 5.0, 0x07080A);
        c.rrect(x + 1, ty + 1, w - 2, 8, 4.0, 0x15171C);
        let n = n.clamp(0.0, 1.0);
        let fw = ((w - 10) as f32 * n) as i32 + 10;
        c.gradient(x + 1, ty + 1, fw - 2, 8, 4.0, shade(col, 0.2), shade(col, -0.25));
        let (tx, tcy) = (x as f32 + 5.0 + (w - 10) as f32 * n, (y + h / 2) as f32);
        art::sphere(c, tx, tcy + 0.0, 11.0, 0x9AA0AC, 0xFAFBFD);
        c.circle(tx, tcy, 3.5, col);
        self.zone_t(x - 6, y, w + 12, h.max(MIN_TOUCH), act, ZK::Slide, x + 5, w - 10);
    }


    // ------------------------------------------------------------------------------------------------ chrome

    fn top_bar(&mut self, c: &mut Canvas, f: &Frame) {
        c.gradient(0, 0, W as i32, 44, 0.0, 0x1E212A, 0x0F1115);
        c.rect(0, 43, W as i32, 1, 0x3A4050);
        let tabs = [("BOARD", View::Board), ("TUNER", View::Tuner), ("SCENES", View::Scenes), ("SETUP", View::Setup)];
        let in_board = matches!(self.view, View::Board | View::Face | View::Edit | View::Browse);
        for (i, (name, v)) in tabs.iter().enumerate() {
            let on = if *v == View::Board { in_board } else { self.view == *v };
            self.button(c, 6 + i as i32 * 92, 4, 88, 36, name, on, Act::View(*v));
        }
        c.text("IN", 382, 6, Fnt::S, 1, DIM, -1);
        self.meter(c, 382, 20, 92, 14, f.sh.in_peak.get());
        c.text("OUT", 486, 6, Fnt::S, 1, DIM, -1);
        self.meter(c, 486, 20, 92, 6, f.sh.out_peak_l.get());
        self.meter(c, 486, 28, 92, 6, f.sh.out_peak_r.get());
        let (tag, tcol) = stereo_tag(f.sh);
        c.text(tag, 576, 6, Fnt::S, 1, tcol, 1);
        let bpm = format!("TAP {:.0}", f.sh.bpm.get());
        self.button(c, 588, 4, 94, 36, &bpm, f.tap_flash, Act::Tap);
        let cpu = format!("CPU {:.0}%", (f.sh.cpu.get() * 100.0).clamp(0.0, 99.0));
        c.text(&cpu, 790, 6, Fnt::S, 1, DIM, 1);
        let mode = if f.sh.parallel.load(Ordering::Relaxed) { "PARALLEL" } else { "SERIES" };
        c.text(mode, 790, 22, Fnt::S, 1, if f.sh.parallel.load(Ordering::Relaxed) { AMBER } else { DIM }, 1);
    }

    fn toast(&self, c: &mut Canvas, f: &Frame) {
        if f.toast.is_empty() {
            return;
        }
        let w = text_w(f.toast, Fnt::M, 1) + 32;
        let y = if self.view == View::Board { 366 } else { 436 };
        c.rrect_a(400 - w / 2 + 2, y + 4, w, 32, 16.0, 0x000000, 0.6);
        c.rrect(400 - w / 2, y, w, 32, 16.0, 0x0C0D10);
        c.rrect_line(400 - w / 2, y, w, 32, 16.0, 1.8, AMBER);
        c.text(f.toast, 400, y + 8, Fnt::M, 1, INK, 0);
    }

    pub fn draw(&mut self, c: &mut Canvas, f: &Frame) {
        self.zones.clear();
        c.fill(BG);
        match self.view {
            View::Board => self.board(c, f),
            View::Face => self.face(c, f),
            View::Edit => self.edit(c, f),
            View::Browse => self.browse(c, f),
            View::Tuner => self.tuner(c, f),
            View::Scenes => self.scenes(c, f),
            View::Setup => self.setup(c, f),
        }
        self.top_bar(c, f);
        self.toast(c, f);
    }


    // ------------------------------------------------------------------------------------------------ board

    pub const TILE_W: i32 = 128;
    pub const TILE_H: i32 = 158;
    pub const GAP_X: i32 = 28;
    pub const GAP_Y: i32 = 28;
    pub const BX: i32 = 24;
    pub const BY: i32 = 50;
    /// Where the jacks sit on a tile, from its top.
    pub const JACK_Y: i32 = 96;
    /// The strip under the board: routing, scenes, the board's name.
    pub const STRIP_Y: i32 = 406;

    /// The controls grid of a pedal's face: columns, rows, cell size and knob radius for the pedal's case and control count.
    pub fn face_grid(def: &PedalDef) -> FaceGrid {
        let lk = &def.look;
        let (ex, ey, ew, eh, _) = Ui::shell(lk.case);
        let n = Ui::items(def).len();
        let cols = if n <= 4 { n } else if n <= 6 { 3 } else if n <= 8 { 4 } else { n.div_ceil(2) }.max(1);
        let rows = n.div_ceil(cols);
        let (gx, gy) = (ex + 18, ey + if lk.case == Case::Round { 76 } else { 58 });
        let gw = ew - 36;
        let tight = n > 8;
        let gh = eh - (gy - ey) - if tight { 94 } else { 124 };
        let cw = gw / cols as i32;
        let ch = (gh / rows as i32).min(if rows == 1 { 128 } else { 104 });
        // the knob's tick ring reaches 13.7 px beyond the cap: it must fit its cell with a 4 px gap as well
        let kr = ((ch - 59) as f32 / 2.0).clamp(9.0, if rows == 1 { 34.0 } else { 27.0 }).min((cw - 4) as f32 / 2.0 - 13.7);
        FaceGrid { n, cols, rows, gx, gy, gw, tight, cw, ch, kr }
    }
    /// How far a board knob's value arc reaches beyond its cap (arc radius `r + 3.2`, stroke 2, the cap's shadow).
    pub const BOARD_KNOB_REACH: f32 = 4.2;
    /// The row of knobs on a board tile: (dx, dy, radius) from the tile's corner, for `n` (0..=4) knobs. The span is
    /// the enclosure's inner width; the radius shrinks with the count so the arcs keep a gap of at least 4 px.
    pub fn board_knobs(n: usize) -> Vec<(i32, i32, f32)> {
        let r = match n { 0 => return Vec::new(), 1 | 2 => 12.0, 3 => 11.0, _ => 7.5 };
        let (x0, span) = (6.0, Ui::TILE_W as f32 - 12.0);
        let pitch = span / n as f32;
        (0..n).map(|k| ((x0 + pitch * (k as f32 + 0.5)).round() as i32, 104, r)).collect()
    }
    pub fn tile_xy(pos: usize) -> (i32, i32) {
        (Ui::BX + (pos % 5) as i32 * (Ui::TILE_W + Ui::GAP_X), Ui::BY + (pos / 5) as i32 * (Ui::TILE_H + Ui::GAP_Y))
    }
    /// The chain position whose tile contains a point (for drops).
    pub fn tile_at(px: f32, py: f32) -> Option<usize> {
        (0..SLOTS).find(|p| {
            let (x, y) = Ui::tile_xy(*p);
            px >= x as f32 && px < (x + Ui::TILE_W) as f32 && py >= y as f32 && py < (y + Ui::TILE_H) as f32
        })
    }

    /// Dark felt with two aluminium rails the pedals sit on.
    fn board_bg(c: &mut Canvas) {
        c.gradient(0, 44, W as i32, 362, 0.0, 0x1B1E25, 0x111317);
        for y in 44..406 {
            for x in 0..W as i32 {
                let n = art::hash(x, y, 3);
                if n % 11 == 0 {
                    c.put(x, y, 0xFFFFFF, 0.035);
                } else if n % 13 == 0 {
                    c.put(x, y, 0x000000, 0.10);
                }
            }
        }
        for row in 0..2 {
            let ry = Ui::BY + row * (Ui::TILE_H + Ui::GAP_Y) + Ui::TILE_H + (Ui::GAP_Y - 8) / 2;
            c.rect_a(0, ry + 8, W as i32, 3, 0x000000, 0.35);
            c.gradient(0, ry, W as i32, 8, 0.0, 0x555B68, 0x2B2E36);
            c.rect_a(0, ry, W as i32, 1, 0xFFFFFF, 0.35);
            let mut sx = 10;
            while sx < W as i32 {
                c.rect_a(sx, ry + 2, 16, 4, 0x000000, 0.5);
                sx += 30;
            }
        }
    }

    /// The patch cables IN -> pedals -> OUT, glowing with the signal that passes through them.
    fn cables(&self, c: &mut Canvas, f: &Frame) {
        let lvl = |v: f32| (20.0 * v.max(1e-4).log10() / 48.0 + 1.0).clamp(0.0, 1.0);
        let jy = |row: i32| (Ui::BY + row * (Ui::TILE_H + Ui::GAP_Y) + Ui::JACK_Y) as f32;
        let mut flow = [0.0f32; SLOTS + 1];
        flow[0] = lvl(f.sh.in_peak.get());
        let mut empty = [false; SLOTS];
        for pos in 0..SLOTS {
            let slot = f.sh.order[pos].load(Ordering::Relaxed).min(SLOTS - 1);
            let ss = &f.sh.slots[slot];
            let k = ss.kind.load(Ordering::Acquire);
            empty[pos] = k == EMPTY;
            flow[pos + 1] = if k == EMPTY || ss.bypass.load(Ordering::Relaxed) { flow[pos] } else { lvl(ss.level.get()) };
        }
        let yg = (Ui::BY + Ui::TILE_H + Ui::GAP_Y / 2) as f32;
        let (w, bx) = (Ui::TILE_W as f32, Ui::BX as f32);
        // IN
        cable(c, &[(2.0, jy(0)), (bx + 2.0, jy(0))], flow[0]);
        for pos in 0..SLOTS {
            let (x, y) = Ui::tile_xy(pos);
            let (x, row) = (x as f32, (y - Ui::BY) / (Ui::TILE_H + Ui::GAP_Y));
            let j = jy(row);
            if empty[pos] {
                cable(c, &[(x - 2.0, j), (x + w + 2.0, j)], flow[pos + 1]);
            }
            let nx = if pos + 1 < SLOTS { Some(Ui::tile_xy(pos + 1)) } else { None };
            let col = flow[pos + 1];
            match nx {
                Some((nxx, nyy)) if nyy == y => cable(c, &[(x + w - 2.0, j), (nxx as f32 + 2.0, j)], col),
                Some((nxx, nyy)) => {
                    let j2 = jy((nyy - Ui::BY) / (Ui::TILE_H + Ui::GAP_Y));
                    cable(c, &[(x + w - 2.0, j), (x + w + 14.0, j), (x + w + 14.0, yg), (12.0, yg), (12.0, j2), (nxx as f32 + 2.0, j2)], col);
                }
                None => cable(c, &[(x + w - 2.0, j), (W as f32 - 2.0, j)], col),
            }
        }
    }

    /// Plugs go on top of the pedals' edges, so they are drawn after the tiles.
    fn plugs(&self, c: &mut Canvas, f: &Frame) {
        for pos in 0..SLOTS {
            let slot = f.sh.order[pos].load(Ordering::Relaxed).min(SLOTS - 1);
            if f.sh.slots[slot].kind.load(Ordering::Acquire) == EMPTY {
                continue;
            }
            let (x, y) = Ui::tile_xy(pos);
            let j = (y + Ui::JACK_Y) as f32;
            plug(c, x as f32 + 1.0, j, 1.0);
            plug(c, (x + Ui::TILE_W) as f32 - 1.0, j, -1.0);
        }
    }

    fn tile(&mut self, c: &mut Canvas, f: &Frame, pos: usize, ghost: bool) {
        let slot = f.sh.order[pos].load(Ordering::Relaxed).min(SLOTS - 1);
        let ss = &f.sh.slots[slot];
        let kind = ss.kind.load(Ordering::Acquire);
        let (mut x, mut y) = Ui::tile_xy(pos);
        if ghost {
            x = self.drag_xy.0 as i32 - Ui::TILE_W / 2;
            y = self.drag_xy.1 as i32 - 40;
        }
        let (w, h) = (Ui::TILE_W, Ui::TILE_H);
        let cur = self.cursor == pos && !ghost;
        if kind == EMPTY {
            c.rrect_a(x, y, w, h, 12.0, 0x000000, 0.20);
            dashed(c, x, y, w, h, 12.0, if cur { AMBER } else { 0x4A5062 });
            c.text(&format!("{}", pos + 1), x + 10, y + 9, Fnt::M, 1, DIM, -1);
            let (cx, cy) = ((x + w / 2) as f32, (y + 50) as f32);
            c.ring(cx, cy, 19.0, 2.2, if cur { AMBER } else { 0x6C7488 });
            c.rect(cx as i32 - 9, cy as i32 - 1, 18, 3, if cur { AMBER } else { 0x8A92A6 });
            c.rect(cx as i32 - 1, cy as i32 - 9, 3, 18, if cur { AMBER } else { 0x8A92A6 });
            c.text("ADD PEDAL", x + w / 2, y + 78, Fnt::S, 1, DIM, 0);
            if !ghost {
                self.zone(x, y, w, h, Act::Tile(pos), ZK::Tile);
            }
            return;
        }
        let def = all()[kind];
        let lk = &def.look;
        let on = !ss.bypass.load(Ordering::Relaxed);
        let body = if on { lk.body } else { dull(lk.body, 0.65) };
        let trim = if on { lk.trim } else { dull(lk.trim, 0.6) };
        let ink = if on { lk.ink } else { mix(dull(lk.ink, 0.7), body, 0.25) };
        c.rrect_a(x + 3, y + 7, w, h, 14.0, 0x000000, 0.62);
        if cur {
            c.rrect_a(x - 7, y - 7, w + 14, h + 14, 20.0, AMBER, 0.20);
        }
        c.gradient(x, y, w, h, 14.0, mix(body, 0xFFFFFF, 0.12), mix(body, 0x000000, 0.18));
        texture(c, x, y, w, h, 14.0, kind as i32, if on { 1.0 } else { 0.6 });
        c.rrect_line(x, y, w, h, 14.0, 3.0, if cur { AMBER } else { trim });
        c.rrect_line(x + 4, y + 4, w - 8, h - 8, 11.0, 1.0, mix(trim, body, 0.6));
        // number, lane and lamp
        c.text(&format!("{}", pos + 1), x + 11, y + 9, Fnt::M, 1, ink, -1);
        if f.sh.parallel.load(Ordering::Relaxed) {
            let lane = ss.lane.load(Ordering::Relaxed);
            let bx = x + 30;
            c.rrect(bx, y + 7, 26, 22, 6.0, mix(body, 0x000000, 0.4));
            c.text(if lane == 0 { "A" } else { "B" }, bx + 13, y + 10, Fnt::M, 1, 0xFFFFFF, 0);
            if !ghost {
                self.zone(bx, y + 7, 26, 22, Act::Lane(slot), ZK::Tap);
            }
        }
        jewel(c, (x + w - 18) as f32, (y + 18) as f32, 5.0, lk.led, on);
        // the nameplate
        let (px, py, pw, ph) = (x + 8, y + 31, w - 16, 38);
        c.rrect(px, py, pw, ph, 7.0, mix(body, 0x000000, 0.72));
        c.rrect_line(px, py, pw, ph, 7.0, 1.0, mix(trim, body, 0.5));
        let words: Vec<&str> = def.name.split(' ').collect();
        let (l1, l2) = if def.name.chars().count() > 13 && words.len() > 1 { (words[..words.len() - 1].join(" "), words[words.len() - 1].to_string()) } else { (def.name.to_string(), String::new()) };
        let nf = if l1.chars().count() > 14 { Fnt::S } else { Fnt::M };
        let nink = if on { 0xF4F6FA } else { 0xA9AEBA };
        if l2.is_empty() {
            c.text(&l1, x + w / 2, py + (ph - nf.ch()) / 2, nf, 1, nink, 0);
        } else {
            c.text(&l1, x + w / 2, py + 4, nf, 1, nink, 0);
            c.text(&l2, x + w / 2, py + 4 + nf.ch() + 1, nf, 1, nink, 0);
        }
        // the family
        let dim_ink = mix(ink, body, 0.2);
        glyph(c, def.cat, (x + 20) as f32, (y + 80) as f32, 7.0, 1.8, dim_ink);
        if capture::is_capture(def) {
            let st = ss.nam.status();
            let (txt, col) = match st.state {
                ST_FAULT => (String::from("BYPASS - NO CAPTURE"), RED),
                ST_LOADING => (String::from("LOADING..."), AMBER),
                ST_READY => (st.name.clone(), dim_ink),
                _ => (if st.name == "EMPTY" { String::from("EMPTY") } else { String::from("NO CAPTURE") }, AMBER),
            };
            let txt = if st.state == ST_FAULT { format!("BYPASS: {}", match st.reason { capture::Reason::Missing => "MISSING", capture::Reason::Changed => "CHANGED", capture::Reason::Heavy => "TOO HEAVY", capture::Reason::Numeric => "UNSTABLE", capture::Reason::Overload => "TOO SLOW", _ => "BAD FILE" }) } else { txt };
            c.text(&Ui::fit(&txt, Fnt::S, w - 44), x + 34, y + 74, Fnt::S, 1, col, -1);
        } else {
            c.text(def.cat.name(), x + 34, y + 74, Fnt::S, 1, dim_ink, -1);
        }
        // the first four knobs, laid out by `board_knobs` so they never touch (a unit test checks every pedal)
        let shown: Vec<usize> = def.face().filter(|(_, ct)| !ct.is_switch()).take(4).map(|(i, _)| i).collect();
        for (k, (dx, dy, r)) in Ui::board_knobs(shown.len()).into_iter().enumerate() {
            art::knob(c, (x + dx) as f32, (y + dy) as f32, r, ss.pos(shown[k]), lk, false, None, None, true, !on);
        }
        // the level of what leaves the pedal
        let lv = ss.level.get();
        let lw = ((w - 28) as f32 * (20.0 * lv.max(1e-4).log10() / 48.0 + 1.0).clamp(0.0, 1.0)) as i32;
        c.rrect(x + 14, y + 121, w - 28, 3, 1.5, mix(body, 0x000000, 0.5));
        if on && lw > 0 {
            c.rrect(x + 14, y + 121, lw, 3, 1.5, lk.led);
        }
        // the footswitch
        let (fx, fy) = ((x + w / 2) as f32, (y + h - 18) as f32);
        chrome(c, fx, fy - 2.0, 12.5);
        if def.aux.is_some() && ss.aux.load(Ordering::Relaxed) {
            jewel(c, x as f32 + 20.0, fy - 2.0, 3.5, lk.led, true);
        }
        if !ghost {
            self.zone(x, y, w, h, Act::Tile(pos), ZK::Tile);
            self.zone(x, y + h - 42, w, 42, Act::Foot(slot), ZK::Tap);
        }
    }

    fn board(&mut self, c: &mut Canvas, f: &Frame) {
        Ui::board_bg(c);
        self.cables(c, f);
        let dragging = self.drag_from.is_some();
        for pos in 0..SLOTS {
            if dragging && self.drag_from == Some(pos) {
                let (x, y) = Ui::tile_xy(pos);
                c.rrect_a(x, y, Ui::TILE_W, Ui::TILE_H, 12.0, 0x000000, 0.35);
                dashed(c, x, y, Ui::TILE_W, Ui::TILE_H, 12.0, 0x4A5062);
                continue;
            }
            self.tile(c, f, pos, false);
        }
        self.plugs(c, f);
        if let (Some(_), Some(to)) = (self.drag_from, self.drag_to) {
            let (x, y) = Ui::tile_xy(to);
            c.rrect_line(x - 4, y - 4, Ui::TILE_W + 8, Ui::TILE_H + 8, 17.0, 3.0, TEAL);
        }
        if let Some(from) = self.drag_from.filter(|_| dragging) {
            self.tile(c, f, from, true);
        }
        c.text_halo("IN", 14, Ui::BY + Ui::JACK_Y + 10, Fnt::S, 1, INK, 0x0B0C0F, 0);
        c.text_halo("OUT", 790, Ui::BY + Ui::TILE_H + Ui::GAP_Y + Ui::JACK_Y + 10, Fnt::S, 1, INK, 0x0B0C0F, 1);
        self.strip(c, f);
    }

    /// The strip under the board: routing, mute, input, the board's name, and the eight scenes one tap away.
    fn strip(&mut self, c: &mut Canvas, f: &Frame) {
        let y0 = Ui::STRIP_Y;
        c.gradient(0, y0, W as i32, 480 - y0, 0.0, 0x1B1E25, 0x0D0F12);
        c.rect(0, y0, W as i32, 1, 0x3A4050);
        if self.drag_from.is_some() {
            let hot = self.drag_trash;
            c.rrect(14, y0 + 8, 772, 58, 14.0, if hot { 0x7A1F1A } else { 0x2A1A1C });
            c.rrect_line(14, y0 + 8, 772, 58, 14.0, 2.5, if hot { RED } else { 0x7A3A38 });
            c.text("DROP HERE TO REMOVE THIS PEDAL", 400, y0 + 30, Fnt::L, 1, if hot { 0xFFFFFF } else { 0xD9A4A0 }, 0);
            return;
        }
        let par = f.sh.parallel.load(Ordering::Relaxed);
        let y = y0 + 3;
        self.button(c, 14, y, 84, 34, "SERIES", !par, Act::Parallel(false));
        self.button(c, 102, y, 104, 34, "PARALLEL", par, Act::Parallel(true));
        let muted = f.sh.mute.load(Ordering::Relaxed);
        self.button_c(c, 212, y, 66, 34, "MUTE", muted, Act::Mute, RED);
        let demo = f.sh.demo.load(Ordering::Relaxed);
        let label = if !demo { "LIVE INPUT" } else if f.sh.bass.load(Ordering::Relaxed) { "DEMO BASS" } else { "DEMO GUITAR" };
        self.button(c, 284, y, 106, 34, label, false, Act::CycleInput);
        // the BOARDS button opens the sheet of the factory boards and the user's own (SAVE is on it); the chip shows the name
        let (bx, bw) = (398, 290);
        self.button_c(c, 692, y, 94, 34, "BOARDS", true, Act::Boards, AMBER);
        Ui::plate(c, bx, y, bw, 34, 9.0);
        c.text("BOARD", bx + 10, y + 4, Fnt::S, 1, DIM, -1);
        let name: String = f.board.chars().take(20).collect();
        c.text(&name, bx + 10, y + 17, Fnt::M, 1, INK, -1);
        c.text(&format!("{} BOARDS", f.board_count), bx + bw - 10, y + 19, Fnt::S, 1, DIM, 1);
        self.zone(bx, y, bw, 34, Act::Boards, ZK::Tap);
        // the scenes
        let y2 = y0 + 38;
        c.text("SCENE", 14, y2 + 11, Fnt::S, 1, DIM, -1);
        for i in 0..SCENES {
            self.button(c, 62 + i as i32 * 46, y2, 42, 34, &format!("{}", i + 1), f.cur_scene == Some(i), Act::SceneQuick(i));
        }
        if par {
            c.text("A", 444, y2 + 10, Fnt::M, 1, DIM, -1);
            self.slider(c, 460, y2, 128, 34, f.sh.bal.get(), TEAL, Act::Bal);
            c.text("B", 600, y2 + 10, Fnt::M, 1, DIM, -1);
            let sp = f.sh.split.load(Ordering::Relaxed);
            self.button(c, 622, y2, 164, 34, if sp { "LANES: A>L  B>R" } else { "LANES: A+B MIXED" }, sp, Act::Split(!sp));
        } else if !demo && f.sh.source.load(Ordering::Relaxed) == usize::MAX {
            c.text("NO INPUT: press the input button to audition", 444, y2 + 11, Fnt::S, 1, AMBER, -1);
        } else {
            c.text("Drag a pedal to reorder it, or onto the bin", 444, y2 + 4, Fnt::S, 1, DIM, -1);
            c.text("Pads 1-10 are the footswitches", 444, y2 + 20, Fnt::S, 1, DIM, -1);
        }
    }


    // ------------------------------------------------------------------------------------------------ face

    /// `s` cut with "..." to fit `maxw` px.
    pub fn fit(s: &str, f: Fnt, maxw: i32) -> String {
        if text_w(s, f, 1) <= maxw {
            return s.to_string();
        }
        let mut t: Vec<char> = s.chars().collect();
        while !t.is_empty() && text_w(&(t.iter().collect::<String>() + "..."), f, 1) > maxw {
            t.pop();
        }
        t.iter().collect::<String>() + "..."
    }

    /// The capture picker on a NAM pedal's face: previous, the name of the capture on a small display (tap = next), next,
    /// and the reason line underneath when the pedal is passing sound through.
    fn cap_bar(&mut self, c: &mut Canvas, f: &Frame, def: &PedalDef, x: i32, y: i32, w: i32) {
        let lk = def.look;
        let st = f.sh.slots[self.slot].nam.status();
        let h = 46;
        let col = match st.state {
            ST_FAULT => RED,
            ST_LOADING => AMBER,
            ST_READY => mix(lk.led, 0xFFFFFF, 0.35),
            _ => AMBER,
        };
        self.button(c, x, y, 56, h, "<", false, Act::Cap(-1));
        self.button(c, x + w - 56, y, 56, h, ">", false, Act::Cap(1));
        let (dx, dw) = (x + 62, w - 124);
        c.rrect(dx, y, dw, h, 8.0, 0x050806);
        c.rrect_line(dx, y, dw, h, 8.0, 1.5, mix(col, 0x000000, 0.55));
        c.circle((dx + 14) as f32, (y + 15) as f32, 4.0, col);
        c.text(&Ui::fit(&st.name, Fnt::M, dw - 36), dx + 26, y + 8, Fnt::M, 1, col, -1);
        let pos = match st.index {
            Some(i) => format!("{}/{}  {}", i + 1, st.count, if st.factory { "FACTORY" } else { "SD CARD" }),
            None => format!("-/{}", st.count),
        };
        c.text(&pos, dx + 26, y + 28, Fnt::S, 1, DIM, -1);
        self.zone(dx, y, dw, h, Act::Cap(1), ZK::Tap);
        let line = if st.text.is_empty() { st.detail.clone() } else { st.text.clone() };
        let lc = if st.state == ST_FAULT { RED } else if st.state == ST_READY { mix(lk.ink, lk.body, 0.25) } else { AMBER };
        c.text(&Ui::fit(&line, Fnt::S, w), x + w / 2, y + h + 6, Fnt::S, 1, lc, 0);
    }

    pub fn items(def: &PedalDef) -> Vec<usize> {
        let mut v: Vec<usize> = def.face().map(|(i, _)| i).collect();
        if def.ramp_face {
            v.push(RAMP);
        }
        v
    }

    /// Enclosure geometry per case: x, y, w, h, corner radius.
    pub fn shell_for_test(case: Case) -> (i32, i32, i32, i32, f32) { Ui::shell(case) }
    fn shell(case: Case) -> (i32, i32, i32, i32, f32) {
        match case {
            Case::Wide => (16, 54, 534, 418, 18.0),
            Case::Compact => (60, 54, 446, 418, 30.0),
            Case::Slab => (16, 54, 534, 418, 6.0),
            Case::Tall => (96, 50, 360, 426, 14.0),
            Case::Rack => (8, 64, 546, 340, 3.0),
            Case::Boutique => (34, 54, 498, 418, 36.0),
            Case::Round => (44, 54, 466, 418, 74.0),
        }
    }

    pub fn ctl_name(def: &PedalDef, i: usize) -> &'static str {
        if i == RAMP { "RAMP" } else { def.ctls.get(i).map_or("", |c| c.name) }
    }
    pub fn ctl_text(def: &PedalDef, i: usize, n: f32) -> String {
        if i == RAMP { format!("{:.1} s", expmap(n, 0.3, 120.0)) } else { def.ctls.get(i).map_or(String::new(), |c| c.text(n)) }
    }
    pub fn ctl_switch(def: &PedalDef, i: usize) -> Option<usize> {
        if i == RAMP { None } else { def.ctls.get(i).filter(|c| c.is_switch()).map(|c| c.steps()) }
    }

    fn enclosure(&self, c: &mut Canvas, def: &PedalDef) -> (i32, i32, i32, i32) {
        let lk = &def.look;
        let (x, y, w, h, r) = Ui::shell(lk.case);
        c.rrect_a(x + 4, y + 9, w, h, r, 0x000000, 0.66);
        c.gradient(x, y, w, h, r, mix(lk.body, 0xFFFFFF, 0.14), mix(lk.body, 0x000000, 0.2));
        texture(c, x, y, w, h, r, def.name.len() as i32, 1.0);
        c.rrect_line(x, y, w, h, r, 3.0, lk.trim);
        c.rrect_line(x + 2, y + 2, w - 4, h - 4, (r - 2.0).max(2.0), 1.0, mix(lk.trim, 0xFFFFFF, 0.35));
        c.rrect_line(x + 7, y + 7, w - 14, h - 14, (r - 6.0).max(2.0), 1.0, mix(lk.trim, lk.body, 0.55));
        side_jack(c, x, y + h * 30 / 100, true);
        side_jack(c, x + w, y + h * 30 / 100, false);
        let screw = |c: &mut Canvas, sx: f32, sy: f32| {
            sphere(c, sx, sy, 6.0, 0x6A6F7C, 0xD7DAE2);
            c.line(sx - 3.2, sy + 2.0, sx + 3.2, sy - 2.0, 1.5, 0x4A4F5C);
        };
        match lk.case {
            Case::Wide | Case::Slab => {
                for (sx, sy) in [(x + 20, y + 20), (x + w - 20, y + 20), (x + 20, y + h - 20), (x + w - 20, y + h - 20)] {
                    screw(c, sx as f32, sy as f32);
                }
                if lk.case == Case::Slab {
                    c.rect_a(x + 4, y + 48, w - 8, 3, lk.trim, 0.9);
                }
            }
            Case::Rack => {
                c.rect(x, y, 26, h, 0x2A2D36);
                c.rect(x + w - 26, y, 26, h, 0x2A2D36);
                for sy in [y + 30, y + h - 30] {
                    screw(c, (x + 13) as f32, sy as f32);
                    screw(c, (x + w - 13) as f32, sy as f32);
                }
            }
            Case::Tall => {
                c.rect_a(x + 14, y + 48, w - 28, 3, lk.trim, 0.9);
                c.rect_a(x + 14, y + h - 150, w - 28, 2, lk.trim, 0.5);
            }
            Case::Boutique => {
                // hand-painted: diagonal stripes in the trim colour behind the controls and a ring of dots
                let (lo, hi) = ((x + 14) as f32, (x + w - 14) as f32);
                for k in 0..14 {
                    let off = k as f32 * 36.0 - 120.0;
                    let (x0, y0, x1, y1) = (x as f32 + 30.0 + off, (y + h) as f32 - 24.0, x as f32 + 150.0 + off, y as f32 + 60.0);
                    let (mut t0, mut t1) = (0.0f32, 1.0f32);
                    for (t_at, inside) in [((lo - x0) / (x1 - x0), true), ((hi - x0) / (x1 - x0), false)] {
                        if inside { t0 = t0.max(t_at) } else { t1 = t1.min(t_at) }
                    }
                    if t1 > t0 {
                        c.line(x0 + (x1 - x0) * t0, y0 + (y1 - y0) * t0, x0 + (x1 - x0) * t1, y0 + (y1 - y0) * t1, 5.0, mix(lk.body, lk.trim, 0.10));
                    }
                }
                for k in 0..9 {
                    c.circle((x + 70 + k * 44) as f32, (y + 30) as f32, 2.5, lk.trim);
                }
            }
            Case::Round => {
                c.ring((x + w / 2) as f32, (y + h / 2) as f32, (h / 2 - 14) as f32, 2.0, mix(lk.trim, lk.body, 0.4));
            }
            Case::Compact => {}
        }
        // the legend, stamped into the case, with the family badge at its right
        let ty = match lk.case {
            Case::Slab => y + 14,
            Case::Round => y + 30,
            _ => y + 18,
        };
        c.text(def.name, x + w / 2 + 1, ty + 1, Fnt::L, 1, mix(lk.body, 0x000000, 0.35), 0);
        c.text(def.name, x + w / 2, ty, Fnt::L, 1, lk.ink, 0);
        if lk.case != Case::Round && lk.case != Case::Tall {
            let fam = def.cat.name();
            let fx = x + w - 24 - text_w(fam, Fnt::S, 1);
            glyph(c, def.cat, (fx - 16) as f32, (ty + 12) as f32, 8.0, 2.0, mix(lk.ink, lk.body, 0.15));
            c.text(fam, fx, ty + 6, Fnt::S, 1, mix(lk.ink, lk.body, 0.15), -1);
        }
        (x, y, w, h)
    }

    fn face(&mut self, c: &mut Canvas, f: &Frame) {
        let ss = &f.sh.slots[self.slot];
        let kind = ss.kind.load(Ordering::Acquire);
        if kind == EMPTY {
            self.view = View::Browse;
            return self.browse(c, f);
        }
        let def = all()[kind];
        let lk = def.look;
        let (ex, ey, ew, eh) = self.enclosure(c, def);
        let items = Ui::items(def);
        if !items.contains(&self.ctl) {
            self.ctl = items[0];
        }
        // the controls grid
        let FaceGrid { n, cols, rows, gx, gy, gw, tight, cw, ch, kr } = Ui::face_grid(def);
        let fcx = ex + ew / 2;
        let fy = ey + eh - 54;
        // the family's mark, engraved big in the free space between the knobs and the footswitch
        let (free_top, free_bot) = (gy + rows as i32 * ch + 10, fy - 86);
        if capture::is_capture(def) {
            self.cap_bar(c, f, def, ex + 18, free_top + 2, ew - 36);
        } else if free_bot - free_top >= 56 {
            let s = ((free_bot - free_top) as f32 / 2.0).min(78.0);
            glyph(c, def.cat, fcx as f32, (free_top + free_bot) as f32 / 2.0, s, 6.0, mix(lk.body, lk.trim, 0.30));
        }
        let exp = f.exp;
        let ramp_now = ss.ramp_now.get();
        for (k, &i) in items.iter().enumerate() {
            let (col, row) = (k % cols, k / cols);
            // the last row is centred
            let in_row = if row == rows - 1 { n - row * cols } else { cols };
            let rx = gx + (gw - in_row as i32 * cw) / 2 + col as i32 * cw;
            let cx = (rx + cw / 2) as f32;
            let cy = (gy + row as i32 * ch) as f32 + kr + 8.0;
            let n01 = ss.pos(i);
            let sel = self.ctl == i;
            let mapped = ss.src[i].load(Ordering::Relaxed) != 0;
            let live = if mapped { Some(Board::eff(ss, i, &exp, ramp_now)) } else { None };
            let toe = if mapped { let t = ss.toe[i].get(); Some(if t >= 0.0 { t } else if ss.sweep_top.load(Ordering::Relaxed) { 1.0 } else { 0.0 }) } else { None };
            if let Some(steps) = Ui::ctl_switch(def, i) {
                let pos = (n01 * (steps - 1) as f32).round() as usize;
                self.lever(c, cx, cy + 2.0, steps, pos, &lk, sel);
                self.zone(rx, cy as i32 - 30, cw, ch, Act::Toggle(i), ZK::Tap);
            } else {
                self.knob(c, cx, cy, kr, n01, &lk, sel, toe, live);
                self.zone(rx, cy as i32 - kr as i32 - 8, cw, ch, Act::Knob(i), ZK::Knob);
            }
            let ly = cy as i32 + kr as i32 + 12;
            c.text(Ui::ctl_name(def, i), cx as i32, ly, Fnt::S, 1, lk.ink, 0);
            let shown = if let Some(l) = live { l } else { n01 };
            let vt = Ui::ctl_text(def, i, shown);
            let pw = text_w(&vt, Fnt::S, 1) + 14;
            c.rrect(cx as i32 - pw / 2, ly + 14, pw, 15, 5.0, mix(lk.body, 0x000000, 0.65));
            c.text(&vt, cx as i32, ly + 15, Fnt::S, 1, mix(lk.led, 0xFFFFFF, 0.55), 0);
            if mapped {
                let s = ss.src[i].load(Ordering::Relaxed) as usize;
                c.rrect(rx + cw - 34, cy as i32 - kr as i32 - 6, 28, 14, 4.0, TEAL);
                c.text(if s <= NEXP { ["E1", "E2", "E3", "E4"][s - 1] } else { "RMP" }, rx + cw - 20, cy as i32 - kr as i32 - 5, Fnt::S, 1, DARK, 0);
            }
        }
        // footswitches
        let on = !ss.bypass.load(Ordering::Relaxed);
        if tight {
            jewel(c, (fcx + 52) as f32, fy as f32, 7.5, lk.led, on);
        } else {
            jewel(c, fcx as f32, (fy - 58) as f32, 7.5, lk.led, on);
        }
        chrome(c, fcx as f32, fy as f32, 30.0);
        c.rrect(fcx - 30, fy + 33, 60, 15, 6.0, mix(lk.body, 0x000000, 0.6));
        c.text(if on { "ON" } else { "BYPASS" }, fcx, fy + 34, Fnt::S, 1, if on { mix(lk.led, 0xFFFFFF, 0.5) } else { mix(lk.ink, lk.body, 0.3) }, 0);
        self.zone(fcx - 46, fy - 40, 92, 80, Act::Foot(self.slot), ZK::Tap);
        if let Some(aux) = def.aux {
            let ax = ex + 70;
            let a_on = ss.aux.load(Ordering::Relaxed);
            jewel(c, ax as f32, (fy - 32) as f32, 5.0, lk.led, a_on);
            chrome(c, ax as f32, fy as f32, 21.0);
            c.text(aux, ax, fy + 28, Fnt::S, 1, lk.ink, 0);
            self.zone(ax - 30, fy - 30, 60, 60, Act::Aux(self.slot), ZK::Tap);
        }
        // the side panel
        let (px, pw) = (562, 232);
        Ui::plate(c, px, 54, pw, 418, 12.0);
        c.text(def.name, px + 12, 64, Fnt::M, 1, INK, -1);
        glyph(c, def.cat, (px + pw - 26) as f32, 72.0, 9.0, 2.2, cat_colour(def.cat));
        c.text(def.cat.name(), px + 12, 84, Fnt::S, 1, cat_colour(def.cat), -1);
        if capture::is_capture(def) {
            nam_chip(c, px + 20 + text_w(def.cat.name(), Fnt::S, 1), 82);
        }
        let mut y = 102;
        for line in wrap(def.blurb, 37).iter().take(5) {
            c.text(line, px + 12, y, Fnt::S, 1, INK, -1);
            y += 14;
        }
        // the selected control, on a small display
        let sy = 184;
        c.rrect(px + 8, sy, pw - 16, 82, 8.0, 0x050806);
        c.rrect_line(px + 8, sy, pw - 16, 82, 8.0, 1.5, 0x2B4636);
        let sel = self.ctl;
        c.text(Ui::ctl_name(def, sel), px + 18, sy + 8, Fnt::M, 1, 0x9FB8A8, -1);
        c.text(&Ui::ctl_text(def, sel, ss.pos(sel)), px + 18, sy + 28, Fnt::L, 1, AMBER, -1);
        let src = ss.src[sel].load(Ordering::Relaxed) as usize;
        let info = if src == 0 { String::from("not mapped - open EDIT to map") } else { format!("{} {}", SRC_NAMES[src.min(5)], if ss.fall[sel].load(Ordering::Relaxed) { "falling" } else { "rising" }) };
        c.text(&info, px + 18, sy + 60, Fnt::S, 1, if src == 0 { 0x8FA89A } else { TEAL }, -1);
        self.button(c, px + 8, 278, 108, 40, "EDIT", false, Act::Edit);
        self.button(c, px + 124, 278, 100, 40, "SWAP", false, Act::Swap);
        self.button(c, px + 8, 324, 70, 40, "<", false, Act::Prev);
        self.button(c, px + 82, 324, 70, 40, ">", false, Act::Next);
        self.button_c(c, px + 156, 324, 68, 40, "CLEAR", false, Act::Clear, RED);
        self.button(c, px + 8, 370, pw - 16, 40, "BACK TO BOARD", false, Act::Back);
        if capture::is_capture(def) {
            let st = ss.nam.status();
            let msg = if st.text.is_empty() { st.detail.clone() } else { st.text.clone() };
            for (n, line) in wrap(&msg, 37).iter().take(2).enumerate() {
                c.text(line, px + 12, 414 + n as i32 * 14, Fnt::S, 1, if st.state == ST_FAULT { RED } else { DIM }, -1);
            }
        } else {
            let tip = if def.aux.is_some() { format!("Second switch: {}", def.aux.unwrap_or("")) } else { String::from("Drag a dial up or down") };
            c.text(&tip, px + 12, 424, Fnt::S, 1, DIM, -1);
        }
        c.text("Double-tap a dial: back to default", px + 12, 442, Fnt::S, 1, DIM, -1);
    }


    // ------------------------------------------------------------------------------------------------ edit

    pub const ROW_H: i32 = 40;
    pub const ROWS_SHOWN: usize = 8;

    pub fn edit_rows(def: &PedalDef) -> Vec<usize> {
        let mut v: Vec<usize> = (0..def.ctls.len()).collect();
        v.push(RAMP);
        v
    }

    fn edit(&mut self, c: &mut Canvas, f: &Frame) {
        let ss = &f.sh.slots[self.slot];
        let kind = ss.kind.load(Ordering::Acquire);
        if kind == EMPTY {
            self.view = View::Board;
            return self.board(c, f);
        }
        let def = all()[kind];
        let lk = def.look;
        // header
        c.rect(0, 44, W as i32, 40, PANEL_HI);
        c.rect(0, 44, 8, 40, lk.body);
        c.text(def.name, 14, 53, Fnt::L, 1, INK, -1);
        c.text("EDIT: every dial, switch and hidden dip", 14 + text_w(def.name, Fnt::L, 1) + 14, 59, Fnt::S, 1, DIM, -1);
        self.button(c, 690, 46, 104, 36, "DONE", false, Act::Back);
        // options row
        let bounce = ss.bounce.load(Ordering::Relaxed);
        let top = ss.sweep_top.load(Ordering::Relaxed);
        let tap = ss.tap_ramp.load(Ordering::Relaxed);
        let lane = ss.lane.load(Ordering::Relaxed);
        let mut x = 14;
        let opts: [(String, bool, u8); 4] = [
            (String::from(if bounce { "RAMP BOUNCE" } else { "RAMP ONCE" }), bounce, 0),
            (String::from(if top { "SWEEP TO MAX" } else { "SWEEP TO MIN" }), false, 1),
            (String::from("TAP RAMP"), tap, 2),
            (format!("LANE {}", if lane == 0 { "A" } else { "B" }), false, 3),
        ];
        for (label, on, id) in opts.iter() {
            let w = text_w(label, Fnt::M, 1) + 20;
            self.button(c, x, 90, w, 36, label, *on, Act::Opt(*id));
            x += w + 6;
        }
        if let Some(aux) = def.aux {
            let w = text_w(aux, Fnt::M, 1) + 20;
            self.button(c, x, 90, w, 36, aux, ss.aux.load(Ordering::Relaxed), Act::Opt(4));
        }
        c.text("CONTROL", 14, 132, Fnt::S, 1, DIM, -1);
        c.text("VALUE", 236, 132, Fnt::S, 1, DIM, -1);
        c.text("SOURCE", 530, 132, Fnt::S, 1, DIM, -1);
        c.text("DIRECTION", 598, 132, Fnt::S, 1, DIM, -1);
        c.text("OTHER END", 686, 132, Fnt::S, 1, DIM, -1);
        let rows = Ui::edit_rows(def);
        let selpos = rows.iter().position(|r| *r == self.ctl).unwrap_or(0);
        if selpos < self.edit_scroll {
            self.edit_scroll = selpos;
        }
        if selpos >= self.edit_scroll + Ui::ROWS_SHOWN {
            self.edit_scroll = selpos + 1 - Ui::ROWS_SHOWN;
        }
        for (k, &i) in rows.iter().enumerate().skip(self.edit_scroll).take(Ui::ROWS_SHOWN) {
            let y = 146 + (k - self.edit_scroll) as i32 * Ui::ROW_H;
            let sel = self.ctl == i;
            c.rrect(8, y, 784, Ui::ROW_H - 3, 8.0, if sel { PANEL_HI } else { PANEL });
            if sel {
                c.rrect_line(8, y, 784, Ui::ROW_H - 3, 8.0, 2.0, AMBER);
            }
            let hidden = i != RAMP && def.ctls[i].hidden;
            c.text(Ui::ctl_name(def, i), 18, y + 4, Fnt::M, 1, INK, -1);
            c.text(if i == RAMP { "ramp time" } else if hidden { if def.ctls[i].is_switch() && def.ctls[i].steps() == 2 { "hidden dip" } else { "hidden" } } else { "face" }, 18, y + 21, Fnt::S, 1, if hidden { TEAL } else { DIM }, -1);
            let n01 = ss.pos(i);
            self.zone(8, y, 150, Ui::ROW_H - 3, Act::Nothing, ZK::Tap);
            if let Some(steps) = Ui::ctl_switch(def, i) {
                let Kind::Sw(labels) = def.ctls[i].kind else { continue };
                let seg_w = (280 / steps as i32).max(40);
                let cur = (n01 * (steps - 1) as f32).round() as usize;
                for (s, lab) in labels.iter().enumerate() {
                    let sx = 160 + s as i32 * seg_w;
                    let on = s == cur;
                    c.rrect(sx, y + 3, seg_w - 3, 30, 6.0, if on { AMBER } else { DARK });
                    let fnt = if text_w(lab, Fnt::M, 1) + 6 <= seg_w { Fnt::M } else { Fnt::S };
                    c.text(lab, sx + seg_w / 2 - 1, y + 3 + (30 - fnt.ch()) / 2, fnt, 1, if on { DARK } else { INK }, 0);
                    self.zone(sx, y, seg_w - 3, Ui::ROW_H - 3, Act::Seg(i, s), ZK::Tap);
                }
            } else {
                self.slider(c, 168, y, 270, Ui::ROW_H - 3, n01, if hidden { TEAL } else { AMBER }, Act::Slide(i));
                c.text(&Ui::ctl_text(def, i, n01), 452, y + 12, Fnt::S, 1, INK, -1);
            }
            let src = ss.src[i].load(Ordering::Relaxed) as usize;
            if i == RAMP {
                c.text("sets the speed of every RAMP-mapped control", 526, y + 12, Fnt::S, 1, DIM, -1);
                continue;
            }
            self.button(c, 526, y + 2, 64, 34, SRC_NAMES[src.min(5)], src != 0, Act::Src(i));
            if src != 0 {
                let fall = ss.fall[i].load(Ordering::Relaxed);
                self.button(c, 596, y + 2, 76, 34, if fall { "FALL" } else { "RISE" }, false, Act::Dir(i));
                let t = ss.toe[i].get();
                let tn = if t >= 0.0 { t } else if top { 1.0 } else { 0.0 };
                self.slider(c, 686, y, 96, Ui::ROW_H - 3, tn, TEAL, Act::Toe(i));
            } else {
                c.text("-", 634, y + 12, Fnt::S, 1, DIM, 0);
            }
        }
        if rows.len() > Ui::ROWS_SHOWN {
            let th = 8 * Ui::ROW_H;
            let bh = th as f32 * Ui::ROWS_SHOWN as f32 / rows.len() as f32;
            let by = 146.0 + th as f32 * self.edit_scroll as f32 / rows.len() as f32;
            c.rrect(796, by as i32, 3, bh as i32, 1.5, DIM);
        }
    }

    // ------------------------------------------------------------------------------------------------ browser

    /// Pedals of one family (catalogue order), or every pedal A to Z for the ALL filter.
    pub fn defs_in(cat: usize) -> Vec<usize> {
        if cat >= Cat::ALL.len() {
            let mut v: Vec<usize> = (0..all().len()).collect();
            v.sort_by_key(|&i| all()[i].name);
            return v;
        }
        all().iter().enumerate().filter(|(_, d)| d.cat == Cat::ALL[cat]).map(|(i, _)| i).collect()
    }

    /// The filter's pedals before the letter filter.
    fn base_list(&self) -> Vec<usize> {
        use super::picker::*;
        let ids = |l: &[String]| -> Vec<usize> { l.iter().filter_map(|id| by_id(id)).collect() };
        match self.cat {
            F_FAV => { let mut v = ids(&self.favs); v.sort_by_key(|&i| all()[i].name); v }
            F_RECENT => ids(&self.recent),
            c => Ui::defs_in(c),
        }
    }

    /// First letters that have a pedal in the current filter.
    pub fn letters(&self) -> Vec<u8> {
        let mut l: Vec<u8> = self.base_list().iter().filter_map(|&i| all()[i].name.bytes().next()).map(|b| b.to_ascii_uppercase()).collect();
        l.sort_unstable();
        l.dedup();
        l
    }

    /// What the picker shows: the filter, narrowed by the first letter.
    pub fn list(&self) -> Vec<usize> {
        let mut v = self.base_list();
        if self.letter != 0 {
            v.retain(|&i| all()[i].name.bytes().next().map(|b| b.to_ascii_uppercase()) == Some(self.letter));
        }
        v
    }

    /// Step the letter filter through the letters that exist (ANY -> A -> ... -> ANY).
    pub fn step_letter(&mut self, d: i32) {
        let ls = self.letters();
        let mut seq = vec![0u8];
        seq.extend(ls);
        let p = seq.iter().position(|&b| b == self.letter).unwrap_or(0) as i32;
        self.letter = seq[(p + d).rem_euclid(seq.len() as i32) as usize];
        self.pick = 0;
    }

    fn browse(&mut self, c: &mut Canvas, f: &Frame) {
        use super::picker::*;
        let _ = f;
        // two rows of family chips: ALL / FAV / RECENT first, then the families
        for (n, &fl) in ORDER.iter().enumerate() {
            let (label, col) = match fl { F_ALL => ("ALL", AMBER), F_FAV => ("FAVOURITES", 0xFFD84F), F_RECENT => ("RECENT", TEAL), i => (Cat::ALL[i].name(), cat_colour(Cat::ALL[i])) };
            let (x, y, w) = if n < 8 { (6 + n as i32 * 98, 46, 94) } else { (6 + (n as i32 - 8) * 98, 86, 94) };
            self.button_c(c, x, y, w, 36, label, self.cat == fl, Act::Cat(fl), col);
        }
        // first-letter stepper
        self.button(c, 604, 86, 48, 36, "<", false, Act::Letter(-1));
        c.text(if self.letter == 0 { "ANY".to_string() } else { (self.letter as char).to_string() }.as_str(), 688, 96, Fnt::M, 1, if self.letter == 0 { DIM } else { AMBER }, 0);
        self.button(c, 724, 86, 48, 36, ">", false, Act::Letter(1));

        let list = self.list();
        let pages = list.len().div_ceil(PER_PAGE).max(1);
        self.pick = self.pick.min(list.len().saturating_sub(1));
        let page = self.pick / PER_PAGE;
        if list.is_empty() {
            let msg = match self.cat { F_FAV => "No favourites yet. Tap the star on any pedal to keep it here.", F_RECENT => "Nothing added yet. The pedals you add show up here.", _ => "No pedals start with that letter here." };
            c.text(msg, 400, 250, Fnt::M, 1, DIM, 0);
        }
        for (j, &di) in list.iter().enumerate().skip(page * PER_PAGE).take(PER_PAGE) {
            let k = j;
            let jj = (j - page * PER_PAGE) as i32;
            let d = all()[di];
            let lk = d.look;
            let (x, y) = (10 + (jj % 2) * 392, 130 + (jj / 2) * 72);
            let sel = k == self.pick;
            let fav = self.favs.iter().any(|f| f == d.id);
            c.rrect_a(x + 1, y + 3, 386, 66, 10.0, 0x000000, 0.5);
            c.gradient(x, y, 386, 66, 10.0, 0x2C303B, 0x1D2028);
            c.rrect_line(x, y, 386, 66, 10.0, if sel { 2.5 } else { 1.0 }, if sel { AMBER } else { 0x3F4657 });
            c.rect(x + 1, y + 12, 3, 42, cat_colour(d.cat));
            // the pedal in miniature: body, family glyph, its knobs and LED
            c.gradient(x + 8, y + 7, 52, 52, 8.0, mix(lk.body, 0xFFFFFF, 0.12), mix(lk.body, 0x000000, 0.18));
            texture(c, x + 8, y + 7, 52, 52, 8.0, di as i32, 0.9);
            c.rrect_line(x + 8, y + 7, 52, 52, 8.0, 2.0, lk.trim);
            glyph(c, d.cat, (x + 34) as f32, (y + 24) as f32, 8.0, 1.7, mix(lk.ink, lk.body, 0.1));
            for (n, (_, _)) in d.face().filter(|(_, ct)| !ct.is_switch()).take(4).enumerate() {
                let (kx, ky) = ((x + 16 + n as i32 * 12) as f32, (y + 47) as f32);
                c.circle(kx, ky, 4.4, mix(lk.knob, 0x000000, 0.3));
                c.circle(kx, ky - 0.4, 3.6, lk.knob);
                c.circle(kx, ky - 1.1, 1.1, lk.mark);
            }
            jewel(c, (x + 52) as f32, (y + 14) as f32, 2.2, lk.led, true);
            c.text(d.name, x + 68, y + 6, Fnt::M, 1, INK, -1);
            c.text(d.cat.name(), x + 338, y + 9, Fnt::S, 1, DIM, 1);
            if capture::is_capture(d) {
                nam_chip(c, x + 338 - text_w(d.cat.name(), Fnt::S, 1) - 38, y + 7);
            }
            let mut lines = wrap(d.blurb, 44);
            if lines.len() > 3 {
                lines.truncate(3);
                let last = lines[2].chars().take(40).collect::<String>();
                lines[2] = format!("{}...", last.trim_end());
            }
            for (n, line) in lines.iter().enumerate() {
                c.text(line, x + 68, y + 24 + n as i32 * 13, Fnt::S, 1, INK, -1);
            }
            // the star (its own touch target, beside the card's)
            let (sx, sy) = ((x + 366) as f32, (y + 38) as f32);
            let col = if fav { 0xFFD84F } else { 0x6C7385 };
            let pts: Vec<(f32, f32)> = (0..5).map(|n| { let a = -std::f32::consts::FRAC_PI_2 + n as f32 * std::f32::consts::TAU / 5.0; (sx + 10.0 * a.cos(), sy + 10.0 * a.sin()) }).collect();
            if fav { c.circle(sx, sy, 7.0, col); }
            for n in 0..5 { let (a, b) = (pts[n], pts[(n + 2) % 5]); c.line(a.0, a.1, b.0, b.1, 2.0, col); }
            self.zone(x, y, 336, 66, Act::Pick(k), ZK::Tap);
            self.zone(x + 340, y + 15, 46, 51, Act::Fav(k), ZK::Tap);
        }
        // footer: page stepper, count, cancel
        let n = list.len();
        c.text(&format!("Slot {}   {} pedal{}", self.slot + 1, n, if n == 1 { "" } else { "s" }), 14, 438, Fnt::M, 1, DIM, -1);
        self.button(c, 300, 430, 60, 40, "<", false, Act::Page(-1));
        c.text(&format!("{} / {}", page + 1, pages), 405, 440, Fnt::M, 1, INK, 0);
        self.button(c, 450, 430, 60, 40, ">", false, Act::Page(1));
        self.button(c, 640, 432, 150, 40, "CANCEL", false, Act::Back);
    }


    // ------------------------------------------------------------------------------------------------ scenes

    fn scenes(&mut self, c: &mut Canvas, f: &Frame) {
        self.button(c, 14, 54, 120, 40, "RECALL", !self.scene_save, Act::SceneMode(false));
        self.button_c(c, 140, 54, 120, 40, "SAVE", self.scene_save, Act::SceneMode(true), TEAL);
        c.text(if self.scene_save { "Tap a scene to store the board in it." } else { "Tap a scene to load it." }, 276, 66, Fnt::M, 1, DIM, -1);
        for (i, sc) in f.scenes.iter().enumerate().take(SCENES) {
            let (x, y) = (14 + (i % 4) as i32 * 194, 108 + (i / 4) as i32 * 172);
            let cur = f.cur_scene == Some(i);
            c.rrect_a(x + 1, y + 4, 186, 164, 12.0, 0x000000, 0.5);
            c.gradient(x, y, 186, 164, 12.0, 0x2C303B, 0x1B1E26);
            c.rrect_line(x, y, 186, 164, 12.0, if cur { 3.0 } else { 1.5 }, if cur { AMBER } else if self.scene_save { TEAL } else { 0x3F4657 });
            c.text(&format!("{}", i + 1), x + 12, y + 10, Fnt::L, 1, AMBER, -1);
            c.text(&sc.name, x + 44, y + 14, Fnt::M, 1, INK, -1);
            let n = sc.slots.iter().flatten().count();
            c.text(&format!("{n} pedals{}", if sc.parallel { ", parallel" } else { "" }), x + 12, y + 44, Fnt::S, 1, DIM, -1);
            // the chain, as two rails of small pedals with the cable running through
            for row in 0..2 {
                let ry = y + 70 + row * 40 + 17;
                c.line((x + 6) as f32, ry as f32, (x + 180) as f32, ry as f32, 3.0, 0x343843);
            }
            for p in 0..SLOTS {
                let s = sc.order[p].min(SLOTS - 1);
                let (cx, cy) = (x + 12 + (p % 5) as i32 * 34, y + 70 + (p / 5) as i32 * 40);
                match sc.slots.get(s).and_then(|v| v.as_ref()).and_then(|v| by_id(&v.id).map(|k| (k, v.bypass))) {
                    Some((k, byp)) => {
                        let lk = all()[k].look;
                        c.rrect(cx, cy, 30, 34, 5.0, if byp { dull(lk.body, 0.7) } else { lk.body });
                        c.rrect_line(cx, cy, 30, 34, 5.0, 1.5, if byp { dull(lk.trim, 0.7) } else { lk.trim });
                        jewel(c, (cx + 15) as f32, (cy + 10) as f32, 2.6, lk.led, !byp);
                        c.circle((cx + 15) as f32, (cy + 25) as f32, 4.0, if byp { 0x7C818C } else { 0xD9DCE4 });
                    }
                    None => c.rrect_line(cx, cy, 30, 34, 5.0, 1.0, 0x4A5062),
                }
            }
            if cur {
                c.text("LOADED", x + 174, y + 148, Fnt::S, 1, AMBER, 1);
            }
            self.zone(x, y, 186, 164, Act::Scene(i), ZK::Tap);
        }
    }


    // ------------------------------------------------------------------------------------------------ setup

    /// A labelled slider in one of the Setup view's two columns.
    #[allow(clippy::too_many_arguments)]
    fn setup_slider(&mut self, c: &mut Canvas, x: i32, y: i32, label: &str, val: &str, n: f32, col: u32, act: Act) {
        c.text(label, x + 10, y + 12, Fnt::M, 1, INK, -1);
        self.slider(c, x + 124, y, 150, 40, n, col, act);
        c.text(val, x + 386, y + 12, Fnt::M, 1, AMBER, 1);
    }

    fn setup(&mut self, c: &mut Canvas, f: &Frame) {
        let sh = f.sh;
        let (l, r) = (14, 408);
        self.setup_slider(c, l, 52, "INPUT GAIN", &format!("{:+.1} dB", sh.in_gain_db()), sh.in_norm.get(), AMBER, Act::InGain);
        self.setup_slider(c, l, 96, "OUTPUT", &format!("{:+.1} dB", sh.out_gain_db()), sh.out_norm.get(), AMBER, Act::OutGain);
        self.setup_slider(c, l, 140, "TEMPO", &format!("{:.0} BPM", sh.bpm.get()), (sh.bpm.get() - 30.0) / 270.0, TEAL, Act::BpmSlide);
        self.setup_slider(c, l, 184, "WET MIX", &format!("{:.0}%", (sh.wet.get() + sh.mix_cv.get()).clamp(0.0, 1.0) * 100.0), sh.wet.get(), AMBER, Act::Wet);
        self.setup_slider(c, r, 52, "LANE BAL", &format!("A {:.0}  B {:.0}", (1.0 - sh.bal.get()) * 100.0, sh.bal.get() * 100.0), sh.bal.get(), TEAL, Act::Bal);
        self.setup_slider(c, r, 96, "WIDTH", &format!("{:.0}%", sh.width.get() * 200.0), sh.width.get(), TEAL, Act::Width);
        let p = sh.pan.get();
        let pan_txt = if (p - 0.5).abs() < 0.01 { "CENTRE".to_string() } else if p < 0.5 { format!("L {:.0}", (0.5 - p) * 200.0) } else { format!("R {:.0}", (p - 0.5) * 200.0) };
        self.setup_slider(c, r, 140, "BALANCE", &pan_txt, p, TEAL, Act::PanOut);
        // the output as it is now: left and right meters and the correlation
        c.text("L", r + 10, 188, Fnt::S, 1, DIM, -1);
        self.meter(c, r + 26, 186, 140, 8, sh.out_peak_l.get());
        c.text("R", r + 10, 204, Fnt::S, 1, DIM, -1);
        self.meter(c, r + 26, 202, 140, 8, sh.out_peak_r.get());
        let (tag, tcol) = stereo_tag(sh);
        c.text(tag, r + 386, 186, Fnt::M, 1, tcol, 1);
        c.text(&format!("CORR {:+.2}", sh.corr.get()), r + 386, 206, Fnt::S, 1, DIM, 1);
        let demo = sh.demo.load(Ordering::Relaxed);
        let par = sh.parallel.load(Ordering::Relaxed);
        let split = sh.split.load(Ordering::Relaxed);
        let mode = sh.out_mode.load(Ordering::Relaxed);
        c.text("INPUT", 24, 252, Fnt::M, 1, INK, -1);
        let bass = sh.bass.load(Ordering::Relaxed);
        self.button(c, 120, 244, 130, 40, "DEMO GUITAR", demo && !bass, Act::Source(true));
        self.button(c, 256, 244, 120, 40, "DEMO BASS", demo && bass, Act::Bass);
        self.button(c, 382, 244, 120, 40, "LIVE INPUT", !demo, Act::Source(false));
        self.button(c, 508, 244, 130, 40, "PLAY AGAIN", false, Act::Replay);
        c.text("ROUTING", 24, 298, Fnt::M, 1, INK, -1);
        self.button(c, 120, 290, 104, 40, "SERIES", !par, Act::Parallel(false));
        self.button(c, 230, 290, 112, 40, "PARALLEL", par, Act::Parallel(true));
        self.button(c, 348, 290, 112, 40, "MIX LANES", !split, Act::Split(false));
        self.button(c, 466, 290, 132, 40, "A>L  B>R", split, Act::Split(true));
        self.button(c, 604, 290, 100, 40, "MUTE", sh.mute.load(Ordering::Relaxed), Act::Mute);
        c.text("OUTPUT", 24, 344, Fnt::M, 1, INK, -1);
        self.button(c, 120, 336, 104, 40, "MONO", mode == 0, Act::OutMode(0));
        self.button(c, 230, 336, 112, 40, "STEREO", mode == 1, Act::OutMode(1));
        self.button(c, 348, 336, 150, 40, "PING/SPREAD", mode == 2, Act::OutMode(2));
        c.text(["one channel", "true stereo", "ping-pong + wide"][mode.min(2) as usize], 510, 350, Fnt::S, 1, DIM, -1);
        c.rrect(14, 384, 772, 88, 10.0, PANEL);
        let lines = [
            "EXP 1 and 2 follow the depth sensors; Pedalboard: Exp 1-4 are mod inputs, so any LFO or dial can sweep.",
            "Stereo: Pedalboard: Left and Right are cable outputs; the main output is their mono sum.",
            "Width and Balance are mod inputs too. Scene input picks 1-8. Pads 11-16: tap, tuner, scene -/+, mute, routing.",
        ];
        for (i, l) in lines.iter().enumerate() {
            c.text(l, 24, 391 + i as i32 * 16, Fnt::S, 1, INK, -1);
        }
        c.text(&format!("CPU {:.1}% of the audio thread", sh.cpu.get() * 100.0), 24, 452, Fnt::S, 1, DIM, -1);
    }

    // ------------------------------------------------------------------------------------------------ tuner

    fn tuner(&mut self, c: &mut Canvas, f: &Frame) {
        let muted = f.sh.mute.load(Ordering::Relaxed);
        self.button_c(c, 640, 428, 150, 40, "MUTE OUTPUT", muted, Act::Mute, RED);
        c.text("TUNER", 24, 56, Fnt::M, 1, DIM, -1);
        // the gauge: an arc of 100 cents with the in-tune band lit in the middle
        let (gx, gy, gr) = (400.0f32, 470.0f32, 318.0f32);
        let span = 0.95f32;
        c.arc(gx, gy, gr, 12.0, -span, span, 0x20242D);
        c.arc(gx, gy, gr, 12.0, -span * 0.4, span * 0.4, 0x4A3C16);
        c.arc(gx, gy, gr, 12.0, -span * 0.1, span * 0.1, 0x1F5A36);
        for t in -5i32..=5 {
            let a = span * t as f32 / 5.0;
            let (r0, r1) = (gr + 10.0, gr + if t == 0 { 30.0 } else if t.abs() == 5 { 24.0 } else { 18.0 });
            c.line(gx + a.sin() * r0, gy - a.cos() * r0, gx + a.sin() * r1, gy - a.cos() * r1, if t == 0 { 4.0 } else { 2.5 }, if t == 0 { GREEN } else { 0x5A6176 });
        }
        for (t, s) in [(-5i32, "-50"), (0, "0"), (5, "+50")] {
            let a = span * t as f32 / 5.0;
            c.text(s, (gx + a.sin() * (gr + 44.0)) as i32, (gy - a.cos() * (gr + 44.0)) as i32 - 6, Fnt::S, 1, DIM, 0);
        }
        match f.pitch {
            Some(p) => {
                let near = p.cents.abs() < 5.0;
                let col = if near { GREEN } else if p.cents.abs() < 20.0 { AMBER } else { RED };
                c.text(NOTE_NAMES[p.note], 24, 78, Fnt::XL, 3, col, -1);
                c.text(&format!("{:.1} Hz", p.hz), 776, 62, Fnt::L, 1, INK, 1);
                c.text(&format!("{:+.0} cents", p.cents), 776, 92, Fnt::M, 1, DIM, 1);
                c.text(if near { "IN TUNE" } else if p.cents < 0.0 { "TUNE UP" } else { "TUNE DOWN" }, 776, 118, Fnt::L, 1, col, 1);
                let a = span * (f.cents.clamp(-50.0, 50.0) / 50.0);
                glow(c, gx + a.sin() * (gr - 10.0), gy - a.cos() * (gr - 10.0), 34.0, col, 0.45);
                c.line(gx, gy, gx + a.sin() * (gr - 6.0), gy - a.cos() * (gr - 6.0), 5.0, col);
            }
            None => {
                c.text("-", 24, 78, Fnt::XL, 3, 0x3A4050, -1);
                c.text("Play a single string", 400, 214, Fnt::L, 1, DIM, 0);
                c.text("Reads the board input, so a hot drive pedal does not matter.", 400, 250, Fnt::M, 1, DIM, 0);
                c.line(gx, gy, gx, gy - (gr - 6.0), 5.0, 0x3A4050);
            }
        }
        sphere(c, gx, gy, 16.0, 0x6C717D, 0xE9ECF2);
        c.text(&format!("A4 = {:.0} Hz", f.a4), 24, 452, Fnt::S, 1, DIM, -1);
    }

}

pub fn wrap(s: &str, n: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut line = String::new();
    for w in s.split_whitespace() {
        if !line.is_empty() && line.chars().count() + 1 + w.chars().count() > n {
            out.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(w);
    }
    if !line.is_empty() {
        out.push(line);
    }
    out
}
