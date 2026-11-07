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
}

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
    pub edit_scroll: usize,
    pub scene_save: bool,
    pub zones: Vec<Zone>,
    pub drag_from: Option<usize>,
    pub drag_to: Option<usize>,
    pub drag_xy: (f32, f32),
}

impl Ui {
    pub fn new() -> Ui {
        Ui { view: View::Board, slot: 0, cursor: 0, ctl: 0, cat: 0, pick: 0, edit_scroll: 0, scene_save: false, zones: Vec::new(), drag_from: None, drag_to: None, drag_xy: (0.0, 0.0) }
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

    fn button(&mut self, c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, label: &str, on: bool, act: Act) {
        let (bg, fg) = if on { (AMBER, DARK) } else { (PANEL_HI, INK) };
        c.rrect(x, y, w, h, 8.0, EDGE);
        c.rrect(x + 1, y + 1, w - 2, h - 2, 7.0, bg);
        let f = if text_w(label, Fnt::M, 1) + 12 <= w { Fnt::M } else { Fnt::S };
        c.text(label, x + w / 2, y + (h - f.ch()) / 2, f, 1, fg, 0);
        self.zone(x, y, w, h, act, ZK::Tap);
    }

    #[allow(clippy::too_many_arguments)]
    fn knob(&mut self, c: &mut Canvas, cx: f32, cy: f32, r: f32, n: f32, look: &Look, sel: bool, toe: Option<f32>, live: Option<f32>) {
        use std::f32::consts::PI;
        let (a0, a1) = (-0.75 * PI, 0.75 * PI);
        if sel {
            c.ring(cx, cy, r + 9.0, 2.5, AMBER);
        }
        // value track and fill around the knob
        c.arc(cx, cy, r + 5.0, 3.0, a0, a1, mix(look.body, 0x000000, 0.45));
        if n > 0.003 {
            c.arc(cx, cy, r + 5.0, 3.0, a0, a0 + (a1 - a0) * n, look.led);
        }
        if let Some(t) = toe {
            let a = a0 + (a1 - a0) * t.clamp(0.0, 1.0);
            c.circle(cx + a.sin() * (r + 5.0), cy - a.cos() * (r + 5.0), 3.0, TEAL);
        }
        // the cap
        c.circle(cx, cy + 1.5, r + 1.0, mix(look.body, 0x000000, 0.55));
        c.circle(cx, cy, r, mix(look.knob, 0x000000, 0.25));
        c.circle(cx, cy - 1.0, r - 2.0, look.knob);
        c.circle_a(cx - r * 0.25, cy - r * 0.3, r * 0.55, 0xFFFFFF, 0.10);
        let a = a0 + (a1 - a0) * n;
        c.line(cx + a.sin() * r * 0.25, cy - a.cos() * r * 0.25, cx + a.sin() * (r - 3.0), cy - a.cos() * (r - 3.0), 3.0, look.mark);
        if let Some(l) = live {
            let a = a0 + (a1 - a0) * l.clamp(0.0, 1.0);
            c.circle(cx + a.sin() * (r + 5.0), cy - a.cos() * (r + 5.0), 3.6, 0xFFFFFF);
        }
    }

    /// A toggle lever for a switch with 2 or 3 positions, or a stepped selector beyond that.
    fn lever(&mut self, c: &mut Canvas, cx: f32, cy: f32, steps: usize, pos: usize, look: &Look, sel: bool) {
        if sel {
            c.rrect_line(cx as i32 - 24, cy as i32 - 30, 48, 60, 10.0, 2.5, AMBER);
        }
        if steps <= 3 {
            c.rrect(cx as i32 - 9, cy as i32 - 25, 18, 50, 9.0, mix(look.body, 0x000000, 0.55));
            let t = if steps > 1 { pos as f32 / (steps - 1) as f32 } else { 0.0 };
            let ky = cy - 17.0 + 34.0 * t;
            c.circle(cx, ky + 1.5, 11.0, mix(look.body, 0x000000, 0.5));
            c.circle(cx, ky, 11.0, look.knob);
            c.circle(cx, ky, 4.0, look.mark);
            for i in 0..steps {
                let ty = cy - 17.0 + 34.0 * i as f32 / (steps - 1).max(1) as f32;
                c.circle(cx + 17.0, ty, 2.0, if i == pos { look.led } else { mix(look.ink, look.body, 0.6) });
            }
        } else {
            let t = pos as f32 / (steps - 1) as f32;
            self.knob(c, cx, cy, 20.0, t, look, false, None, None);
            for i in 0..steps {
                let a = -2.356 + 4.712 * i as f32 / (steps - 1) as f32;
                c.circle(cx + a.sin() * 29.0, cy - a.cos() * 29.0, 2.0, if i == pos { look.led } else { mix(look.ink, look.body, 0.55) });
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
        c.rrect(x, y + h / 2 - 5, w, 10, 5.0, DARK);
        let fw = ((w - 10) as f32 * n.clamp(0.0, 1.0)) as i32 + 10;
        c.rrect(x, y + h / 2 - 5, fw, 10, 5.0, col);
        c.circle(x as f32 + 5.0 + (w - 10) as f32 * n.clamp(0.0, 1.0), (y + h / 2) as f32, 11.0, INK);
        c.circle(x as f32 + 5.0 + (w - 10) as f32 * n.clamp(0.0, 1.0), (y + h / 2) as f32, 4.0, col);
        self.zone_t(x - 6, y, w + 12, h.max(MIN_TOUCH), act, ZK::Slide, x + 5, w - 10);
    }

    // ------------------------------------------------------------------------------------------------ chrome

    fn top_bar(&mut self, c: &mut Canvas, f: &Frame) {
        c.rect(0, 0, W as i32, 44, 0x101216);
        c.rect(0, 43, W as i32, 1, EDGE);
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
        let w = text_w(f.toast, Fnt::M, 1) + 28;
        c.rrect(400 - w / 2, 436, w, 30, 15.0, DARK);
        c.rrect_line(400 - w / 2, 436, w, 30, 15.0, 1.5, AMBER);
        c.text(f.toast, 400, 443, Fnt::M, 1, INK, 0);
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

    pub const TILE_W: i32 = 148;
    pub const TILE_H: i32 = 168;
    pub fn tile_xy(pos: usize) -> (i32, i32) {
        (18 + (pos % 5) as i32 * (Ui::TILE_W + 6), 52 + (pos / 5) as i32 * (Ui::TILE_H + 6))
    }
    /// The chain position whose tile contains a point (for drops).
    pub fn tile_at(px: f32, py: f32) -> Option<usize> {
        (0..SLOTS).find(|p| {
            let (x, y) = Ui::tile_xy(*p);
            px >= x as f32 && px < (x + Ui::TILE_W) as f32 && py >= y as f32 && py < (y + Ui::TILE_H) as f32
        })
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
            c.rrect(x, y, w, h, 12.0, mix(PANEL, BG, 0.4));
            c.rrect_line(x, y, w, h, 12.0, 1.5, if cur { AMBER } else { EDGE });
            c.text(&format!("{}", pos + 1), x + 10, y + 8, Fnt::M, 1, DIM, -1);
            c.text("+", x + w / 2, y + h / 2 - 30, Fnt::XL, 2, if cur { AMBER } else { DIM }, 0);
            c.text("ADD PEDAL", x + w / 2, y + h / 2 + 24, Fnt::S, 1, DIM, 0);
            if !ghost {
                self.zone(x, y, w, h, Act::Tile(pos), ZK::Tile);
            }
            return;
        }
        let def = all()[kind];
        let lk = &def.look;
        let on = !ss.bypass.load(Ordering::Relaxed);
        c.rrect(x + 2, y + 4, w, h, 14.0, 0x07080A);
        c.gradient(x, y, w, h, 14.0, mix(lk.body, 0xFFFFFF, 0.10), mix(lk.body, 0x000000, 0.12));
        c.rrect_line(x, y, w, h, 14.0, 3.0, if cur { AMBER } else { lk.trim });
        // chain position, lane and category
        c.text(&format!("{}", pos + 1), x + 10, y + 8, Fnt::M, 1, lk.ink, -1);
        if f.sh.parallel.load(Ordering::Relaxed) {
            let lane = ss.lane.load(Ordering::Relaxed);
            let bx = x + 30;
            c.rrect(bx, y + 6, 26, 22, 6.0, mix(lk.body, 0x000000, 0.35));
            c.text(if lane == 0 { "A" } else { "B" }, bx + 13, y + 9, Fnt::M, 1, 0xFFFFFF, 0);
            if !ghost {
                self.zone(bx, y + 6, 26, 22, Act::Lane(slot), ZK::Tap);
            }
        }
        c.ring((x + w - 16) as f32, (y + 17) as f32, 7.0, 2.0, 0x0A0A0C);
        c.circle((x + w - 16) as f32, (y + 17) as f32, 6.0, if on { lk.led } else { mix(lk.body, 0x000000, 0.6) });
        if on {
            c.circle_a((x + w - 16) as f32, (y + 17) as f32, 11.0, lk.led, 0.22);
        }
        // the name, on one or two lines
        let words: Vec<&str> = def.name.split(' ').collect();
        let (l1, l2) = if def.name.chars().count() > 12 && words.len() > 1 { (words[..words.len() - 1].join(" "), words[words.len() - 1].to_string()) } else { (def.name.to_string(), String::new()) };
        c.text(&l1, x + w / 2, y + 34, Fnt::M, 1, lk.ink, 0);
        if !l2.is_empty() {
            c.text(&l2, x + w / 2, y + 52, Fnt::M, 1, lk.ink, 0);
        }
        c.text(def.cat.name(), x + w / 2, y + 72, Fnt::S, 1, mix(lk.ink, lk.body, 0.25), 0);
        // four little knobs showing the first controls
        let mut k = 0;
        for (i, ct) in def.face().filter(|(_, ct)| !ct.is_switch()).take(4) {
            let _ = ct;
            let cx = (x + 24 + k * 33) as f32;
            self.knob(c, cx, (y + 100) as f32, 10.0, ss.pos(i), lk, false, None, None);
            k += 1;
        }
        // level
        let lv = ss.level.get();
        let lw = ((w - 28) as f32 * (20.0 * lv.max(1e-4).log10() / 48.0 + 1.0).clamp(0.0, 1.0)) as i32;
        c.rrect(x + 14, y + 118, w - 28, 4, 2.0, mix(lk.body, 0x000000, 0.4));
        if on && lw > 0 {
            c.rrect(x + 14, y + 118, lw, 4, 2.0, lk.led);
        }
        // the footswitch
        let (fx, fy) = ((x + w / 2) as f32, (y + h - 26) as f32);
        c.circle(fx, fy + 2.0, 20.0, mix(lk.body, 0x000000, 0.6));
        c.circle(fx, fy, 19.0, 0xBFC3CC);
        c.circle(fx, fy - 1.0, 14.0, 0xE9ECF2);
        c.circle(fx, fy - 1.0, 5.0, 0xA7ACB8);
        if def.aux.is_some() && ss.aux.load(Ordering::Relaxed) {
            c.circle(x as f32 + 22.0, fy, 5.0, lk.led);
        }
        if !ghost {
            self.zone(x, y, w, h, Act::Tile(pos), ZK::Tile);
            self.zone(x, y + h - 46, w, 46, Act::Foot(slot), ZK::Tap);
        }
    }

    fn board(&mut self, c: &mut Canvas, f: &Frame) {
        for pos in 0..SLOTS {
            if self.drag_to.is_some() && self.drag_from == Some(pos) {
                // the tile being dragged leaves a hole
                let (x, y) = Ui::tile_xy(pos);
                c.rrect(x, y, Ui::TILE_W, Ui::TILE_H, 12.0, mix(PANEL, BG, 0.5));
                continue;
            }
            self.tile(c, f, pos, false);
        }
        if let (Some(_), Some(to)) = (self.drag_from, self.drag_to) {
            let (x, y) = Ui::tile_xy(to);
            c.rrect_line(x - 3, y - 3, Ui::TILE_W + 6, Ui::TILE_H + 6, 16.0, 3.0, TEAL);
        }
        if let Some(from) = self.drag_from.filter(|_| self.drag_to.is_some()) {
            self.tile(c, f, from, true);
        }
        // lower strip
        let y = 404;
        c.rect(0, y - 4, W as i32, 80, 0x101216);
        let par = f.sh.parallel.load(Ordering::Relaxed);
        self.button(c, 18, y + 4, 92, 36, "SERIES", !par, Act::Parallel(false));
        self.button(c, 114, y + 4, 112, 36, "PARALLEL", par, Act::Parallel(true));
        let muted = f.sh.mute.load(Ordering::Relaxed);
        self.button(c, 232, y + 4, 76, 36, "MUTE", muted, Act::Mute);
        let demo = f.sh.demo.load(Ordering::Relaxed);
        self.button(c, 314, y + 4, 112, 36, if demo { "DEMO PLUCK" } else { "LIVE INPUT" }, false, Act::Source(!demo));
        if par {
            c.text("A", 446, y + 14, Fnt::M, 1, DIM, -1);
            self.slider(c, 462, y + 4, 140, 36, f.sh.bal.get(), TEAL, Act::Bal);
            c.text("B", 618, y + 14, Fnt::M, 1, DIM, -1);
            let sp = f.sh.split.load(Ordering::Relaxed);
            self.button(c, 640, y + 4, 76, 36, if sp { "A>L B>R" } else { "A+B" }, sp, Act::Split(!sp));
        } else {
            if !demo && f.sh.source.load(Ordering::Relaxed) == usize::MAX {
                c.text("NO INPUT: press DEMO PLUCK to audition", 446, y + 14, Fnt::S, 1, AMBER, -1);
            } else {
                c.text("Drag a pedal to reorder", 446, y + 14, Fnt::S, 1, DIM, -1);
            }
        }
        let name = f.cur_scene.map_or(String::from("Scene -"), |i| format!("Scene {}", i + 1));
        c.text(&name, 790, y + 14, Fnt::M, 1, DIM, 1);
        c.text("Pads 1-10 are the footswitches", 18, y + 52, Fnt::S, 1, DIM, -1);
    }

    // ------------------------------------------------------------------------------------------------ face

    pub fn items(def: &PedalDef) -> Vec<usize> {
        let mut v: Vec<usize> = def.face().map(|(i, _)| i).collect();
        if def.ramp_face {
            v.push(RAMP);
        }
        v
    }

    /// Enclosure geometry per case: x, y, w, h, corner radius.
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
        c.rrect(x + 3, y + 6, w, h, r, 0x050607);
        c.gradient(x, y, w, h, r, mix(lk.body, 0xFFFFFF, 0.12), mix(lk.body, 0x000000, 0.14));
        c.rrect_line(x, y, w, h, r, 3.0, lk.trim);
        c.rrect_line(x + 7, y + 7, w - 14, h - 14, (r - 6.0).max(2.0), 1.0, mix(lk.trim, lk.body, 0.55));
        let screw = |c: &mut Canvas, sx: f32, sy: f32| {
            c.circle(sx, sy, 6.0, 0x8A8F9C);
            c.circle(sx - 0.5, sy - 0.5, 4.5, 0xC9CDD6);
            c.line(sx - 3.0, sy + 2.0, sx + 3.0, sy - 2.0, 1.5, 0x5A5F6C);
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
                    // keep each stripe inside the enclosure: clip its parameter range to lo..hi in x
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
        // the legend
        let ty = match lk.case {
            Case::Slab => y + 14,
            Case::Round => y + 30,
            _ => y + 18,
        };
        c.text(def.name, x + w / 2, ty, Fnt::L, 1, lk.ink, 0);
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
        let n = items.len();
        let cols = if n <= 4 { n } else if n <= 6 { 3 } else { 4 }.max(1);
        let rows = n.div_ceil(cols);
        let (gx, gy) = (ex + 18, ey + if lk.case == Case::Round { 76 } else { 58 });
        let gw = ew - 36;
        let gh = eh - (gy - ey) - 124;
        let cw = gw / cols as i32;
        let ch = (gh / rows as i32).min(104);
        let kr = ((ch - 40) as f32 / 2.0).clamp(17.0, 27.0);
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
            let ly = cy as i32 + kr as i32 + 10;
            c.text(Ui::ctl_name(def, i), cx as i32, ly, Fnt::S, 1, lk.ink, 0);
            let shown = if let Some(l) = live { l } else { n01 };
            c.text(&Ui::ctl_text(def, i, shown), cx as i32, ly + 13, Fnt::S, 1, mix(lk.ink, lk.body, 0.15), 0);
            if mapped {
                let s = ss.src[i].load(Ordering::Relaxed) as usize;
                c.rrect(rx + cw - 34, cy as i32 - kr as i32 - 6, 28, 14, 4.0, TEAL);
                c.text(if s <= NEXP { ["E1", "E2", "E3", "E4"][s - 1] } else { "RMP" }, rx + cw - 20, cy as i32 - kr as i32 - 5, Fnt::S, 1, DARK, 0);
            }
        }
        // footswitches
        let fcx = ex + ew / 2;
        let fy = ey + eh - 54;
        let on = !ss.bypass.load(Ordering::Relaxed);
        c.ring(fcx as f32, (fy - 56) as f32, 8.0, 2.0, 0x0A0A0C);
        c.circle(fcx as f32, (fy - 56) as f32, 7.0, if on { lk.led } else { mix(lk.body, 0x000000, 0.65) });
        if on {
            c.circle_a(fcx as f32, (fy - 56) as f32, 15.0, lk.led, 0.25);
        }
        c.circle(fcx as f32, fy as f32 + 3.0, 31.0, mix(lk.body, 0x000000, 0.6));
        c.circle(fcx as f32, fy as f32, 30.0, 0xB4B9C4);
        c.circle(fcx as f32, fy as f32 - 1.0, 23.0, 0xE9ECF2);
        c.circle(fcx as f32, fy as f32 - 1.0, 8.0, 0xA2A8B4);
        c.text(if on { "ON" } else { "BYPASS" }, fcx, fy + 36, Fnt::S, 1, lk.ink, 0);
        self.zone(fcx - 46, fy - 40, 92, 80, Act::Foot(self.slot), ZK::Tap);
        if let Some(aux) = def.aux {
            let ax = ex + 70;
            let a_on = ss.aux.load(Ordering::Relaxed);
            c.circle(ax as f32, (fy - 30) as f32, 5.0, if a_on { lk.led } else { mix(lk.body, 0x000000, 0.65) });
            c.circle(ax as f32, fy as f32 + 2.0, 23.0, mix(lk.body, 0x000000, 0.6));
            c.circle(ax as f32, fy as f32, 22.0, 0xB4B9C4);
            c.circle(ax as f32, fy as f32 - 1.0, 16.0, 0xE9ECF2);
            c.text(aux, ax, fy + 28, Fnt::S, 1, lk.ink, 0);
            self.zone(ax - 30, fy - 30, 60, 60, Act::Aux(self.slot), ZK::Tap);
        }
        // the side panel
        let (px, pw) = (562, 232);
        c.rrect(px, 54, pw, 418, 12.0, PANEL);
        c.text(def.name, px + 12, 64, Fnt::M, 1, INK, -1);
        c.text(def.cat.name(), px + 12, 84, Fnt::S, 1, DIM, -1);
        let mut y = 102;
        for line in wrap(def.blurb, 37).iter().take(5) {
            c.text(line, px + 12, y, Fnt::S, 1, INK, -1);
            y += 14;
        }
        // the selected control
        let sy = 184;
        c.rrect(px + 8, sy, pw - 16, 82, 8.0, DARK);
        let sel = self.ctl;
        c.text(Ui::ctl_name(def, sel), px + 18, sy + 8, Fnt::M, 1, DIM, -1);
        c.text(&Ui::ctl_text(def, sel, ss.pos(sel)), px + 18, sy + 28, Fnt::L, 1, AMBER, -1);
        let src = ss.src[sel].load(Ordering::Relaxed) as usize;
        let info = if src == 0 { String::from("not mapped - open EDIT to map") } else { format!("{} {}", SRC_NAMES[src.min(5)], if ss.fall[sel].load(Ordering::Relaxed) { "falling" } else { "rising" }) };
        c.text(&info, px + 18, sy + 60, Fnt::S, 1, if src == 0 { DIM } else { TEAL }, -1);
        self.button(c, px + 8, 278, 108, 40, "EDIT", false, Act::Edit);
        self.button(c, px + 124, 278, 100, 40, "SWAP", false, Act::Swap);
        self.button(c, px + 8, 324, 70, 40, "<", false, Act::Prev);
        self.button(c, px + 82, 324, 70, 40, ">", false, Act::Next);
        self.button(c, px + 156, 324, 68, 40, "CLEAR", false, Act::Clear);
        self.button(c, px + 8, 370, pw - 16, 40, "BACK TO BOARD", false, Act::Back);
        let tip = if def.aux.is_some() { format!("Second switch: {}", def.aux.unwrap_or("")) } else { String::from("Drag a knob up or down") };
        c.text(&tip, px + 12, 424, Fnt::S, 1, DIM, -1);
        c.text("Dpad: control, knob: value", px + 12, 440, Fnt::S, 1, DIM, -1);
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
        c.text("EDIT: every knob, switch and hidden dip", 14 + text_w(def.name, Fnt::L, 1) + 14, 59, Fnt::S, 1, DIM, -1);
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

    pub fn defs_in(cat: usize) -> Vec<usize> {
        all().iter().enumerate().filter(|(_, d)| d.cat == Cat::ALL[cat.min(Cat::ALL.len() - 1)]).map(|(i, _)| i).collect()
    }

    fn browse(&mut self, c: &mut Canvas, f: &Frame) {
        let _ = f;
        for (i, cat) in Cat::ALL.iter().enumerate() {
            self.button(c, 6 + i as i32 * 98, 48, 94, 36, cat.name(), self.cat == i, Act::Cat(i));
        }
        let list = Ui::defs_in(self.cat);
        self.pick = self.pick.min(list.len().saturating_sub(1));
        for (k, &di) in list.iter().enumerate() {
            let d = all()[di];
            let (x, y) = (10 + (k % 2) as i32 * 392, 92 + (k / 2) as i32 * 80);
            let sel = k == self.pick;
            c.rrect(x, y, 386, 74, 10.0, PANEL);
            if sel {
                c.rrect_line(x, y, 386, 74, 10.0, 2.5, AMBER);
            }
            c.rrect(x + 8, y + 8, 56, 58, 8.0, d.look.body);
            c.rrect_line(x + 8, y + 8, 56, 58, 8.0, 2.0, d.look.trim);
            for (j, (_, ct)) in d.face().filter(|(_, ct)| !ct.is_switch()).take(4).enumerate() {
                let _ = ct;
                c.circle((x + 20 + (j % 2) as i32 * 24) as f32, (y + 24 + (j / 2) as i32 * 24) as f32, 7.0, d.look.knob);
                c.circle((x + 20 + (j % 2) as i32 * 24) as f32, (y + 24 + (j / 2) as i32 * 24) as f32, 2.0, d.look.mark);
            }
            c.text(d.name, x + 74, y + 8, Fnt::M, 1, INK, -1);
            let meta = format!("{} controls{}", d.ctls.len() + 1, if d.aux.is_some() { ", 2 switches" } else { "" });
            c.text(&meta, x + 378, y + 10, Fnt::S, 1, DIM, 1);
            for (j, line) in wrap(d.blurb, 52).iter().take(3).enumerate() {
                c.text(line, x + 74, y + 28 + j as i32 * 13, Fnt::S, 1, INK, -1);
            }
            self.zone(x, y, 386, 74, Act::Pick(k), ZK::Tap);
        }
        c.text(&format!("Putting a pedal in slot {}.", self.slot + 1), 14, 436, Fnt::M, 1, DIM, -1);
        self.button(c, 640, 432, 150, 40, "CANCEL", false, Act::Back);
    }

    // ------------------------------------------------------------------------------------------------ scenes

    fn scenes(&mut self, c: &mut Canvas, f: &Frame) {
        self.button(c, 14, 54, 120, 40, "RECALL", !self.scene_save, Act::SceneMode(false));
        self.button(c, 140, 54, 120, 40, "SAVE", self.scene_save, Act::SceneMode(true));
        c.text(if self.scene_save { "Tap a scene to store the board in it." } else { "Tap a scene to load it." }, 276, 66, Fnt::M, 1, DIM, -1);
        for (i, sc) in f.scenes.iter().enumerate().take(SCENES) {
            let (x, y) = (14 + (i % 4) as i32 * 194, 108 + (i / 4) as i32 * 172);
            let cur = f.cur_scene == Some(i);
            c.rrect(x, y, 186, 164, 12.0, PANEL);
            c.rrect_line(x, y, 186, 164, 12.0, if cur { 3.0 } else { 1.5 }, if cur { AMBER } else if self.scene_save { TEAL } else { EDGE });
            c.text(&format!("{}", i + 1), x + 12, y + 10, Fnt::L, 1, AMBER, -1);
            c.text(&sc.name, x + 44, y + 14, Fnt::M, 1, INK, -1);
            let n = sc.slots.iter().flatten().count();
            c.text(&format!("{n} pedals{}", if sc.parallel { ", parallel" } else { "" }), x + 12, y + 44, Fnt::S, 1, DIM, -1);
            // the chain, as a strip of small pedal bodies
            for p in 0..SLOTS {
                let s = sc.order[p].min(SLOTS - 1);
                let (cx, cy) = (x + 12 + (p % 5) as i32 * 34, y + 70 + (p / 5) as i32 * 40);
                match sc.slots.get(s).and_then(|v| v.as_ref()).and_then(|v| by_id(&v.id).map(|k| (k, v.bypass))) {
                    Some((k, byp)) => {
                        let lk = all()[k].look;
                        c.rrect(cx, cy, 30, 34, 5.0, if byp { mix(lk.body, PANEL, 0.7) } else { lk.body });
                        c.rrect_line(cx, cy, 30, 34, 5.0, 1.5, lk.trim);
                        c.circle((cx + 15) as f32, (cy + 10) as f32, 4.0, if byp { PANEL_HI } else { lk.led });
                    }
                    None => c.rrect_line(cx, cy, 30, 34, 5.0, 1.0, EDGE),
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
        self.button(c, 120, 244, 150, 40, "DEMO PLUCK", demo, Act::Source(true));
        self.button(c, 276, 244, 150, 40, "LIVE INPUT", !demo, Act::Source(false));
        self.button(c, 432, 244, 130, 40, "PLUCK AGAIN", false, Act::Replay);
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
            "EXP 1 and 2 follow the depth sensors; Pedalboard: Exp 1-4 are mod inputs, so any LFO or knob can sweep.",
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
        c.text("TUNER", 24, 60, Fnt::M, 1, DIM, -1);
        let muted = f.sh.mute.load(Ordering::Relaxed);
        self.button(c, 640, 54, 150, 40, "MUTE OUTPUT", muted, Act::Mute);
        let cx = 400;
        match f.pitch {
            Some(p) => {
                let near = p.cents.abs() < 5.0;
                let col = if near { GREEN } else if p.cents.abs() < 20.0 { AMBER } else { RED };
                let name = NOTE_NAMES[p.note];
                c.text(name, cx, 104, Fnt::XL, 5, col, 0);
                c.text(&format!("{:.1} Hz   {:+.0} cents", p.hz, p.cents), cx, 270, Fnt::L, 1, INK, 0);
                // the strip
                let (sx, sw, sy) = (60, 680, 330);
                c.rrect(sx, sy, sw, 44, 10.0, PANEL);
                for t in -5..=5 {
                    let x = sx + sw / 2 + t * (sw - 40) / 10;
                    c.rect(x, sy + if t == 0 { 4 } else { 12 }, if t == 0 { 3 } else { 1 }, if t == 0 { 36 } else { 20 }, if t == 0 { GREEN } else { EDGE });
                }
                let nx = sx + sw / 2 + ((f.cents.clamp(-50.0, 50.0) / 50.0) * (sw as f32 / 2.0 - 20.0)) as i32;
                c.rrect(nx - 5, sy + 2, 10, 40, 4.0, col);
                c.text("FLAT", sx + 12, sy + 60, Fnt::M, 1, DIM, -1);
                c.text("SHARP", sx + sw - 12, sy + 60, Fnt::M, 1, DIM, 1);
                c.text(if near { "IN TUNE" } else if p.cents < 0.0 { "TUNE UP" } else { "TUNE DOWN" }, cx, 404, Fnt::L, 1, col, 0);
            }
            None => {
                c.text("-", cx, 104, Fnt::XL, 5, EDGE, 0);
                c.text("Play a single string", cx, 270, Fnt::L, 1, DIM, 0);
                c.text("Reads the board input, so a hot drive pedal does not matter.", cx, 310, Fnt::M, 1, DIM, 0);
            }
        }
        c.text(&format!("A4 = {:.0} Hz", f.a4), 24, 444, Fnt::S, 1, DIM, -1);
    }
}

/// Greedy word wrap to at most `n` characters a line.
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
