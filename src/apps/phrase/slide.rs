//! Phrase's slide, the "Terrain" look: the app as it is, laid out as one long slide with no menu to dive into.
//!
//! HOME is the pattern: the terrain across the whole width (tap a step to add or remove a note, hold one for its chance
//! to play, drag to scroll and zoom, as before), UNDO, REDO, A / B, MUTATE and the four lanes under it, and the four
//! settings turned most (length, density, surprise, tempo). To the right every other setting sits beside one of the
//! app's own six pictures of the pattern, four to a section: FORM, KEY, FEEL, SWING, ARC, LEAD, RULES, HARM, MIX, LANES,
//! OUT and TIME, then the settings of the instrument the lane plays (when it has any) and EDIT, the eighteen actions as
//! keys. GENERATE, the transport and the moon stay put along the top; the bar along the bottom says where you are.
//!
//! The platter turns the lit setting (relative, half its range a turn, L1 five times finer), K2 and the D-pad too; R1
//! goes to the next section. As in the app, density and surprise make the pattern again at once and every other
//! setting waits for GENERATE (so notes written by hand are never thrown away by a slip of the finger); the key lights
//! while it is waiting. The light look turns the finished picture's lightness over and keeps its hues.

use super::model::*;
use super::ui::*;
use super::views;
use super::{Act, PhraseApp, Row, ROWS};
use crate::app::Input;
use crate::apps::beads::ui::{Bl, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::apps::podcast::ride::{Ride, Target};
use crate::platter::Motor;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::{load_theme, save_theme, system_dark, BAR_W, BAR_X};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::{self as kit};
use std::f32::consts::PI;
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;

const N_: Bl = Bl::Normal;
const DT: f32 = 1.0 / 60.0;
const LIGHT_BG: [i32; 3] = [0xf3, 0xee, 0xe4];
pub const S_RULE: i32 = 358;
const S_READOUT: i32 = 376;
const S_TRACK: i32 = 388;
const S_NAME: i32 = 424;
pub const S_BAR_HIT: i32 = 378;
pub const S_NAMES_HIT: i32 = 404;
pub const MOON_X: f32 = 776.0;
pub const MOON_Y: f32 = 24.0;
pub const MOON_RECT: Rect = Rect::new(752, 0, 48, 48);
pub const GEN_RECT: Rect = Rect::new(548, 4, 116, 40);
pub const PLAY_RECT: Rect = Rect::new(668, 0, 48, 48);
/// HOME: the terrain, the keys under it, the four settings.
pub const HOME_PLOT: R = (24, 56, 752, 196);
pub const KEY_Y: i32 = 258;
pub const KEY_H: i32 = 42;
pub const MACRO_Y: i32 = 306;
pub const MACROS: [Row; 4] = [Row::P(P_LEN), Row::P(P_DENS), Row::P(P_SURP), Row::P(P_BPM)];
/// A section of settings: its picture and its rows.
pub const SEC_PLOT: R = (24, 56, 372, 294);
const ROW_X: i32 = 412;
const ROW_W: i32 = 364;
/// EDIT: the terrain strip and the keys.
pub const EDIT_PLOT: R = (24, 56, 752, 120);

pub fn home_key(k: usize) -> Rect {
    Rect::new(24 + k as i32 * 84, KEY_Y, 80, KEY_H)
}
pub fn lane_key(i: usize) -> Rect {
    Rect::new(372 + i as i32 * 101, KEY_Y, 98, KEY_H)
}
pub fn macro_rect(k: usize) -> Rect {
    Rect::new(24 + k as i32 * 190, MACRO_Y, 182, 50)
}
pub fn row_rect(i: usize) -> Rect {
    Rect::new(ROW_X - 8, 60 + i as i32 * 72, ROW_W + 16, 70)
}
pub fn act_rect(k: usize) -> Rect {
    Rect::new(24 + (k as i32 % 6) * 126, 186 + (k as i32 / 6) * 56, 120, 50)
}

struct SecDef {
    name: &'static str,
    view: usize,
    rows: &'static [Row],
}

const V_TERRAIN: usize = 0;
const V_SPIRAL: usize = 1;
const V_STARS: usize = 2;
const V_LAB: usize = 3;
const V_FALL: usize = 4;
const V_HEAT: usize = 5;

static SECS: [SecDef; 12] = [
    SecDef { name: "FORM", view: V_SPIRAL, rows: &[Row::P(P_LEN), Row::P(P_METER), Row::P(P_RES), Row::P(P_SEED)] },
    SecDef { name: "KEY", view: V_STARS, rows: &[Row::P(P_SCALE), Row::P(P_ROOT), Row::P(P_OCT), Row::P(P_RANGE)] },
    SecDef { name: "FEEL", view: V_HEAT, rows: &[Row::P(P_INTENT), Row::P(P_DENS), Row::P(P_SURP), Row::P(P_REP)] },
    SecDef { name: "SWING", view: V_FALL, rows: &[Row::P(P_HUMAN), Row::P(P_SWING), Row::P(P_GATE), Row::P(P_DYN)] },
    SecDef { name: "ARC", view: V_LAB, rows: &[Row::P(P_TENS), Row::P(P_PHRASE), Row::P(P_RATCH), Row::P(P_FILL)] },
    SecDef { name: "LEAD", view: V_LAB, rows: &[Row::P(P_LEAD), Row::P(P_CONTOUR), Row::P(P_MARK), Row::P(P_LEAP)] },
    SecDef { name: "RULES", view: V_LAB, rows: &[Row::P(P_ROT), Row::P(P_RULE), Row::P(P_POLY), Row::P(P_STYLE)] },
    SecDef { name: "HARM", view: V_STARS, rows: &[Row::P(P_PROG), Row::P(P_HARM), Row::P(P_COMP), Row::P(P_BASS)] },
    SecDef { name: "MIX", view: V_TERRAIN, rows: &[Row::P(P_LV0), Row::P(P_LV1), Row::P(P_LV2), Row::P(P_LV3)] },
    SecDef { name: "LANES", view: V_TERRAIN, rows: &[Row::P(P_ON0), Row::P(P_ON1), Row::P(P_ON2), Row::P(P_ON3)] },
    // OUT gets the played instrument's engine / preset beside "Plays" (see `slide_pages`), so KEY moved to TIME
    SecDef { name: "OUT", view: V_FALL, rows: &[Row::P(P_LANE), Row::Plays, Row::P(P_KIT)] },
    SecDef { name: "TIME", view: V_TERRAIN, rows: &[Row::P(P_BPM), Row::P(P_SYNC), Row::P(P_KEY)] },
];

const ONE: Panel = Panel { name: "PHRASE", width: W };
macro_rules! panels {
    ($name:ident, $spec:ident, $n:expr) => {
        static $name: [Panel; $n] = [ONE; $n];
        static $spec: WideSpec = WideSpec { panels: &$name, gap: 0, margin: 0 };
    };
}
panels!(P14, W14, 14);
panels!(P15, W15, 15);
panels!(P16, W16, 16);
panels!(P17, W17, 17);
panels!(P18, W18, 18);

pub fn wide_for(count: usize) -> &'static WideSpec {
    match count {
        0..=14 => &W14,
        15 => &W15,
        16 => &W16,
        17 => &W17,
        _ => &W18,
    }
}

/// A section of the slide.
#[derive(Clone, PartialEq, Debug)]
pub enum Page {
    Home,
    Rows { name: String, view: usize, rows: Vec<Row> },
    Edit,
}

impl Page {
    pub fn name(&self) -> &str {
        match self {
            Page::Home => "HOME",
            Page::Rows { name, .. } => name,
            Page::Edit => "EDIT",
        }
    }
    /// The settings the platter, K2 and the D-pad can be on.
    pub fn rows(&self) -> &[Row] {
        match self {
            Page::Home => &MACROS,
            Page::Rows { rows, .. } => rows,
            Page::Edit => &[],
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Drag {
    Bar,
    Nav { x: f32, s: f32 },
    Row { i: usize, x0: f32, w: f32 },
    Plot { x: f32, y: f32, lx: f32, t0: f32, moved: f32, long: bool },
}

/// What the slide remembers between frames.
pub struct PhSlide {
    pub scroll: f32,
    pub target: f32,
    pub dark: bool,
    pub dir: PathBuf,
    pub lit: usize,
    pub motor: Motor,
    ride: Ride,
    /// Where the platter has the lit setting, 0..1 (a stepped setting only shows its nearest step).
    acc: f32,
    acc_id: usize,
    drag: Option<Drag>,
    down: bool,
}

impl PhSlide {
    pub fn new() -> PhSlide {
        PhSlide::at(crate::util::saves_dir().join(crate::util::instance::save_key(super::ID)))
    }
    pub fn at(dir: PathBuf) -> PhSlide {
        let dark = load_theme(&dir).unwrap_or_else(system_dark);
        PhSlide { scroll: 0.0, target: 0.0, dark, dir, lit: 0, motor: Motor::OFF, ride: Ride::new(), acc: 0.0, acc_id: usize::MAX, drag: None, down: false }
    }
    pub fn snap(&mut self, sc: usize) {
        self.target = (sc as i32 * W) as f32;
        self.scroll = self.target;
    }
    pub fn toggle_theme(&mut self) {
        self.dark = !self.dark;
        let _ = save_theme(&self.dir, self.dark);
    }
}

impl Default for PhSlide {
    fn default() -> Self {
        PhSlide::new()
    }
}

fn lighten(px: &mut [u8]) {
    for p in px.chunks_exact_mut(4) {
        let c = [p[0] as i32, p[1] as i32, p[2] as i32];
        let (mx, mn) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
        let shift = 255 - (mx + mn);
        for k in 0..3 {
            p[k] = ((c[k] + shift).clamp(0, 255) * LIGHT_BG[k] / 255) as u8;
        }
    }
}

/// The step of setting `i` nearest to `f` (0..1 across its range).
fn value_at(i: usize, f: f32) -> i32 {
    let d = &DEFS[i];
    let step = d.step.max(1);
    d.min + ((f.clamp(0.0, 1.0) * (d.max - d.min) as f32) / step as f32).round() as i32 * step
}

fn key(c: &mut Canvas, r: Rect, label: &str, on: bool, ink: u32) {
    tile(c, r.x, r.y, r.w, r.h, 8.0, if on { accent() } else { TILE });
    text(c, &kit::elide(label, Face::C14, 0.8, r.w - 8), r.x + r.w / 2, r.y + r.h / 2 + 5, Face::C14, if on { 0x000000 } else { ink }, 0, 0.8);
}

impl PhraseApp {
    pub fn slide_pages(&self) -> Vec<Page> {
        let mut v = vec![Page::Home];
        let engine = self.engine_row();
        v.extend(SECS.iter().map(|s| {
            let mut rows = s.rows.to_vec();
            // the instrument's engine / preset sits right under "Plays", turned like any row
            if let (Some(e), Some(at)) = (engine, rows.iter().position(|r| *r == Row::Plays)) {
                rows.insert(at + 1, Row::Inst(e));
            }
            Page::Rows { name: s.name.to_string(), view: s.view, rows }
        }));
        let inst: Vec<Row> = (0..self.routes[self.lane()].settings().len()).map(Row::Inst).collect();
        let parts = inst.chunks(4).count();
        for (k, part) in inst.chunks(4).take(3).enumerate() {
            v.push(Page::Rows { name: if parts > 1 { format!("INST {}", k + 1) } else { "INST".to_string() }, view: V_FALL, rows: part.to_vec() });
        }
        v.push(Page::Edit);
        v
    }

    pub fn slide_count(&self) -> usize {
        self.slide_pages().len()
    }

    /// Puts setting `i` at `f` of its range, as the app's own rows would: a style brings its own values, density and
    /// surprise make the pattern again at once, the rest wait for GENERATE.
    fn slide_set(&mut self, i: usize, f: f32) {
        let v = value_at(i, f);
        if self.sh.get(i) == v {
            return;
        }
        self.sh.t.set(i, v);
        if i == P_STYLE {
            for (k, val) in style_values(v.max(0) as usize) {
                self.sh.t.set(k, val);
            }
        }
        if !matches!(i, P_VIEW | P_MODE | P_LANE | P_SYNC | P_BPM | P_ON0 | P_ON1 | P_ON2 | P_ON3 | P_LV0 | P_LV1 | P_LV2 | P_LV3) {
            self.dirty = true;
        }
        self.slide_again(i);
    }

    fn slide_again(&mut self, i: usize) {
        if matches!(i, P_DENS | P_SURP) && !self.is_empty() {
            self.generate(false, false);
        }
    }

    fn slide_step(&mut self, r: Row, d: i32) {
        self.adjust(r, d, false);
        if let Row::P(i) = r {
            self.slide_again(i);
        }
    }

    fn slide_view<'a>(&'a self, lane_on: [bool; 4]) -> views::VD<'a> {
        let (scroll, span) = self.window();
        views::VD { pat: &self.pat, info: &self.info, spec: &self.made, pos: self.sh.out.pos.get(), running: self.sh.out.running.load(Relaxed), t: self.t, scroll, span, lane: self.lane(), lane_on, cursor: self.cursor }
    }

    fn slide_plot(&self, c: &mut Canvas, r: R, view: usize, vd: &views::VD) {
        let mut sub = Canvas::new(r.2 as usize, r.3 as usize);
        views::paint(&mut sub, view, vd);
        add_layer(c, &sub, r.0, r.1);
    }

    fn slide_row(&self, c: &mut Canvas, r: Row, x: i32, y: i32, w: i32, lit: bool) {
        let label = self.label(r).trim().to_uppercase();
        let value = self.value(r).to_uppercase();
        let lw = text(c, &kit::elide(&label, Face::M14, 0.8, w / 2), x, y + 18, Face::M14, if lit { accent() } else { DIM }, -1, 0.8);
        text(c, &kit::elide(&value, Face::C24, 0.0, w - lw - 12), x + w, y + 22, Face::C24, INK, 1, 0.0);
        let by = (y + 36) as f32;
        let mut pen = Pen::new(c);
        match r {
            Row::P(_) => {
                let f = self.frac(r).clamp(0.0, 1.0);
                pen.rect(x as f32, by, w as f32, 6.0, LINE2, 1.0, N_);
                pen.rect(x as f32, by, w as f32 * f, 6.0, accent(), 1.0, N_);
                pen.disc(x as f32 + w as f32 * f, by + 3.0, 7.0, INK, 1.0, N_);
                if lit {
                    pen.ring(x as f32 + w as f32 * f, by + 3.0, 11.0, 2.0, accent(), 1.0, N_);
                }
            }
            _ => {
                // a list with no ends to drag between: the two halves step it
                pen.rect(x as f32, by + 2.0, w as f32, 2.0, LINE2, 1.0, N_);
                for (cx, dir) in [(x as f32 + 8.0, -1.0f32), ((x + w) as f32 - 8.0, 1.0)] {
                    pen.line(cx - 4.0 * dir, by - 5.0, cx + 4.0 * dir, by + 3.0, 2.0, INK, 1.0, N_);
                    pen.line(cx + 4.0 * dir, by + 3.0, cx - 4.0 * dir, by + 11.0, 2.0, INK, 1.0, N_);
                }
            }
        }
    }

    fn slide_draw(&self, c: &mut Canvas, page: &Page, vd: &views::VD, lit: Option<usize>) {
        c.fill(BG);
        match page {
            Page::Home => {
                self.slide_plot(c, HOME_PLOT, V_TERRAIN, vd);
                let (undo, redo) = self.hist.depth();
                key(c, home_key(0), "UNDO", false, if undo > 0 { INK } else { OFF });
                key(c, home_key(1), "REDO", false, if redo > 0 { INK } else { OFF });
                key(c, home_key(2), if self.side == 1 { "A / B: B" } else { "A / B: A" }, self.side == 1, INK);
                key(c, home_key(3), "MUTATE", false, INK);
                for i in 0..4 {
                    let r = lane_key(i);
                    tile(c, r.x, r.y, r.w, r.h, 8.0, TILE);
                    let name = if self.layers.lock[i] { format!("{} LOCKED", LANE_WORDS[i]) } else { LANE_WORDS[i].to_string() };
                    text(c, &kit::elide(&name, Face::C14, 0.8, r.w - 8), r.x + r.w / 2, r.y + r.h / 2 + 5, Face::C14, if vd.lane_on[i] { LANE_RGB[i] } else { OFF }, 0, 0.8);
                    if self.lane() == i {
                        c.rect(r.x + 10, r.y + r.h - 6, r.w - 20, 3, LANE_RGB[i]);
                    }
                }
                for (k, r) in MACROS.iter().enumerate() {
                    let m = macro_rect(k);
                    self.slide_row(c, *r, m.x, m.y - 4, m.w - 8, lit == Some(k));
                }
            }
            Page::Rows { view, rows, .. } => {
                self.slide_plot(c, SEC_PLOT, *view, vd);
                for (i, r) in rows.iter().enumerate() {
                    self.slide_row(c, *r, ROW_X, row_rect(i).y, ROW_W, lit == Some(i));
                }
            }
            Page::Edit => {
                self.slide_plot(c, EDIT_PLOT, V_TERRAIN, vd);
                for (k, a) in ROWS.iter().filter_map(|r| if let Row::Act(a) = r { Some(*a) } else { None }).enumerate() {
                    let r = act_rect(k);
                    tile(c, r.x, r.y, r.w, r.h, 8.0, TILE);
                    let val = self.value(Row::Act(a));
                    let plain = val == "TAP";
                    text(c, &kit::elide(&a.label().to_uppercase(), Face::C14, 0.6, r.w - 8), r.x + r.w / 2, r.y + if plain { 30 } else { 21 }, Face::C14, INK, 0, 0.6);
                    if !plain {
                        text(c, &kit::elide(&val, Face::C14, 0.4, r.w - 8), r.x + r.w / 2, r.y + 40, Face::C14, DIM, 0, 0.4);
                    }
                }
            }
        }
    }

    /// The row that stays put along the top, the moon and the bar.
    fn slide_fixed(&self, c: &mut Canvas, pages: &[Page], scroll: f32, near: usize, lit: usize) {
        let n = pages.len();
        let max_scroll = ((n - 1) as i32 * W) as f32;
        let sw = BAR_W / n as f32;
        c.rect(0, 0, W, 50, BG);
        let w = text(c, "PHRASE", 24, 34, Face::C24, INK, -1, 4.0);
        let w2 = text(c, pages[near].name(), 24 + w + 14, 34, Face::C24, accent(), -1, 1.5);
        let status = if !self.status.is_empty() {
            self.status.to_uppercase()
        } else if self.dirty && !self.is_empty() {
            "SETTINGS CHANGED: PRESS GENERATE".to_string()
        } else {
            format!("{}  \u{b7}  {}  \u{b7}  {} BPM", self.show(P_STYLE), self.show(P_LEN), self.transport.bpm().round() as i32)
        };
        let x0 = 24 + w + 14 + w2 + 18;
        text(c, &kit::elide(&status, Face::R14, 1.0, (GEN_RECT.x - 10 - x0).max(40)), x0, 30, Face::R14, if self.status.is_empty() { DIM } else { INK }, -1, 1.0);
        key(c, GEN_RECT, "GENERATE", self.dirty || self.is_empty(), INK);
        {
            let mut pen = Pen::new(c);
            let (px, py) = (PLAY_RECT.x as f32 + 24.0, 24.0);
            pen.ring(px, py, 17.0, 1.5, INK, 1.0, N_);
            if self.transport.running() {
                pen.rect(px - 6.0, py - 6.0, 12.0, 12.0, accent(), 1.0, N_);
            } else {
                pen.poly(&[(px - 5.0, py - 8.0), (px - 5.0, py + 8.0), (px + 8.0, py)], INK, 1.0);
            }
            pen.ring(MOON_X, MOON_Y, 12.0, 2.0, INK, 1.0, N_);
            let half: Vec<(f32, f32)> = (0..=24)
                .map(|k| {
                    let a = PI / 2.0 + k as f32 / 24.0 * PI;
                    (MOON_X + 12.0 * a.cos(), MOON_Y + 12.0 * a.sin())
                })
                .collect();
            pen.poly(&half, INK, 1.0);
            pen.rect(0.0, S_RULE as f32, 800.0, (H - S_RULE) as f32, BG, 1.0, N_);
            pen.rect(0.0, S_RULE as f32, 800.0, 1.0, LINE2, 1.0, N_);
            pen.rect(BAR_X, S_TRACK as f32, BAR_W, 2.0, LINE2, 1.0, N_);
            let f = (scroll / max_scroll.max(1.0)).clamp(0.0, 1.0);
            pen.rect(BAR_X + f * (BAR_W - sw), S_TRACK as f32 - 3.0, sw, 8.0, accent(), 1.0, N_);
        }
        for (i, p) in pages.iter().enumerate() {
            let on = i == near;
            let face = if on { Face::S14 } else { Face::C14 };
            text(c, &kit::elide(p.name(), face, 0.2, sw as i32 - 2), (BAR_X + (i as f32 + 0.5) * sw) as i32, S_NAME, face, if on { INK } else { DIM }, 0, 0.2);
        }
        let w = text(c, "PLATTER", 24, S_READOUT, Face::M14, DIM, -1, 1.0);
        let line = match pages[near].rows().get(lit) {
            Some(r) => format!("{}  {}", self.label(*r).trim().to_uppercase(), self.value(*r).to_uppercase()),
            None => "RESTS HERE".to_string(),
        };
        text(c, &kit::elide(&line, Face::S14, 0.5, 520), 24 + w + 14, S_READOUT, Face::S14, INK, -1, 0.5);
    }

    pub fn slide_paint(&mut self) -> Vec<u8> {
        let Some((scroll, dark, lit)) = self.slide.as_ref().map(|s| (s.scroll, s.dark, s.lit)) else { return Vec::new() };
        let pages = self.slide_pages();
        let n = pages.len();
        let max_scroll = ((n - 1) as i32 * W) as f32;
        let sc = scroll.clamp(0.0, max_scroll);
        let a = (sc / W as f32).floor() as usize;
        let off = (sc - a as f32 * W as f32).round() as i32;
        let near = ((sc / W as f32).round() as usize).min(n - 1);
        let lane_on = [self.sh.get(P_ON0) != 0, self.sh.get(P_ON1) != 0, self.sh.get(P_ON2) != 0, self.sh.get(P_ON3) != 0];
        let vd = self.slide_view(lane_on);
        let mut out = Canvas::new(W as usize, H as usize);
        out.fill(BG);
        for (k, s) in [a, a + 1].into_iter().enumerate() {
            if s >= n || (k == 1 && off == 0) {
                continue;
            }
            let mut page = Canvas::new(W as usize, H as usize);
            let rows = pages[s].rows().len();
            self.slide_draw(&mut page, &pages[s], &vd, (s == near && rows > 0).then(|| lit.min(rows - 1)));
            let dx = k as i32 * W - off;
            for y in 0..H {
                let (x0, x1) = (dx.max(0), (dx + W).min(W));
                if x1 <= x0 {
                    break;
                }
                let src = ((y * W + (x0 - dx)) * 4) as usize;
                let dst = ((y * W + x0) * 4) as usize;
                let len = ((x1 - x0) * 4) as usize;
                out.px[dst..dst + len].copy_from_slice(&page.px[src..src + len]);
            }
        }
        let rows = pages[near].rows().len();
        self.slide_fixed(&mut out, &pages, sc, near, if rows > 0 { lit.min(rows - 1) } else { usize::MAX });
        let mut px = out.px;
        if !dark {
            lighten(&mut px);
        }
        px
    }

    /// A finger in window pixels; `(-1, -1)` is the lift. Always true: the whole window answers.
    pub fn slide_pointer(&mut self, x: f32, y: f32) -> bool {
        let Some(mut st) = self.slide.take() else { return false };
        self.slide_pointer_in(&mut st, x, y);
        self.slide = Some(st);
        true
    }

    fn slide_pointer_in(&mut self, st: &mut PhSlide, x: f32, y: f32) {
        let pages = self.slide_pages();
        let n = pages.len();
        let max_scroll = ((n - 1) as i32 * W) as f32;
        let sw = BAR_W / n as f32;
        let bar_scroll = |x: f32| ((x - BAR_X - sw / 2.0) / (BAR_W - sw) * max_scroll).clamp(0.0, max_scroll);
        if x < 0.0 || y < 0.0 {
            match st.drag.take() {
                Some(Drag::Bar) | Some(Drag::Nav { .. }) => st.target = (st.scroll / W as f32).round() * W as f32,
                Some(Drag::Plot { lx, y: py, moved, long, .. }) if moved < 10.0 && !long => self.tap_terrain_at(HOME_PLOT, lx, py, false),
                _ => {}
            }
            st.down = false;
            return;
        }
        if st.down {
            match st.drag {
                Some(Drag::Bar) => {
                    st.scroll = bar_scroll(x);
                    st.target = st.scroll;
                }
                Some(Drag::Nav { x: x0, s }) => {
                    st.scroll = (s - (x - x0)).clamp(0.0, max_scroll);
                    st.target = st.scroll;
                }
                Some(Drag::Row { i, x0, w }) => {
                    self.slide_set(i, (x - x0) / w);
                }
                Some(Drag::Plot { x: px, y: py, lx, t0, moved, long }) => {
                    let (dx, dy) = (x - px, y - py);
                    let moved = moved + dx.abs() + dy.abs();
                    if moved >= 10.0 {
                        // across scrolls the terrain, up and down zooms it
                        let (_, span) = self.window();
                        if dx.abs() >= dy.abs() {
                            self.scroll -= dx / (HOME_PLOT.2 - views::TERRAIN_GUTTER) as f32 * span;
                        } else {
                            self.zoom = (self.zoom * (1.0 + dy * 0.01)).clamp(1.0, 16.0);
                        }
                        let (s, _) = self.window();
                        self.scroll = s;
                    }
                    // the press itself stays where it landed: a tap is told from a drag by how far the finger went
                    st.drag = Some(Drag::Plot { x, y, lx, t0, moved, long });
                }
                None => {}
            }
            return;
        }
        st.down = true;
        st.drag = None;
        if y >= S_BAR_HIT as f32 {
            if y >= S_NAMES_HIT as f32 {
                let k = ((x - BAR_X) / sw).floor().clamp(0.0, (n - 1) as f32) as usize;
                st.target = (k as i32 * W) as f32;
            } else {
                st.scroll = bar_scroll(x);
                st.target = st.scroll;
                st.drag = Some(Drag::Bar);
            }
            return;
        }
        if MOON_RECT.contains(x, y) {
            st.toggle_theme();
            return;
        }
        if GEN_RECT.contains(x, y) {
            self.act(Act::Generate);
            return;
        }
        if PLAY_RECT.contains(x, y) {
            self.toggle_play();
            return;
        }
        if y < 50.0 {
            return;
        }
        let sc = (((x + st.scroll) / W as f32).floor().max(0.0) as usize).min(n - 1);
        let ox = (sc as i32 * W) as f32 - st.scroll;
        let lx = x - ox;
        match &pages[sc] {
            Page::Home => {
                let p = HOME_PLOT;
                if Rect::new(p.0, p.1, p.2, p.3).contains(lx, y) {
                    st.drag = Some(Drag::Plot { x, y, lx, t0: self.t, moved: 0.0, long: false });
                    return;
                }
                if let Some(k) = (0..4).find(|k| home_key(*k).contains(lx, y)) {
                    match k {
                        0 => self.undo(),
                        1 => self.redo(),
                        2 => self.toggle_ab(),
                        _ => self.act(Act::Mutate),
                    }
                    return;
                }
                if let Some(i) = (0..4).find(|i| lane_key(*i).contains(lx, y)) {
                    // the lane on screen; a second tap locks it, as on the old bar
                    if self.lane() == i {
                        self.act(Act::Lock);
                    } else {
                        self.sh.t.set(P_LANE, i as i32);
                    }
                    return;
                }
                if let Some(k) = (0..4).find(|k| macro_rect(*k).contains(lx, y)) {
                    st.lit = k;
                    if let Row::P(i) = MACROS[k] {
                        let m = macro_rect(k);
                        let (x0, w) = (ox + m.x as f32, (m.w - 8) as f32);
                        st.drag = Some(Drag::Row { i, x0, w });
                        self.slide_set(i, (x - x0) / w);
                    }
                    return;
                }
            }
            Page::Rows { rows, .. } => {
                if let Some(k) = (0..rows.len()).find(|k| row_rect(*k).contains(lx, y)) {
                    st.lit = k;
                    match rows[k] {
                        Row::P(i) => {
                            let (x0, w) = (ox + ROW_X as f32, ROW_W as f32);
                            st.drag = Some(Drag::Row { i, x0, w });
                            self.slide_set(i, (x - x0) / w);
                        }
                        r => self.slide_step(r, if lx < (ROW_X + ROW_W / 2) as f32 { -1 } else { 1 }),
                    }
                    return;
                }
            }
            Page::Edit => {
                let acts: Vec<Act> = ROWS.iter().filter_map(|r| if let Row::Act(a) = r { Some(*a) } else { None }).collect();
                if let Some(k) = (0..acts.len()).find(|k| act_rect(*k).contains(lx, y)) {
                    self.act(acts[k]);
                    return;
                }
            }
        }
        st.drag = Some(Drag::Nav { x, s: st.scroll });
    }

    /// One frame of the slide: the view, a held step, the platter, R1, K2 and the D-pad. Gives back the input the
    /// app's own frame sees, with what the slide used taken out.
    pub fn slide_tick(&mut self, input: &Input) -> Input {
        let mut i2 = input.clone();
        let Some(mut st) = self.slide.take() else { return i2 };
        let pages = self.slide_pages();
        let n = pages.len();
        let max_scroll = ((n - 1) as i32 * W) as f32;
        st.target = st.target.min(max_scroll);
        st.scroll = st.scroll.min(max_scroll);
        if !matches!(st.drag, Some(Drag::Bar) | Some(Drag::Nav { .. })) {
            if (st.target - st.scroll).abs() > 0.5 {
                st.scroll += (st.target - st.scroll) * 0.22;
            } else {
                st.scroll = st.target;
            }
        }
        // a finger held still on a step: its chance to play
        if let Some(Drag::Plot { x, y, lx, t0, moved, long: false }) = st.drag {
            if moved < 10.0 && self.t - t0 > 0.55 {
                st.drag = Some(Drag::Plot { x, y, lx, t0, moved, long: true });
                self.tap_terrain_at(HOME_PLOT, lx, y, true);
            }
        }
        let sc = ((st.target / W as f32).round().max(0.0) as usize).min(n - 1);
        let rows = pages[sc].rows();
        i2.shoulder_press[1] = false;
        if input.shoulder_press[1] {
            st.target = (((sc + 1) % n) as i32 * W) as f32;
        }
        st.motor = Motor::OFF;
        if !rows.is_empty() {
            st.lit = st.lit.min(rows.len() - 1);
            if input.navigation_steps != 0 {
                st.lit = (st.lit as i32 + input.navigation_steps.signum()).clamp(0, rows.len() as i32 - 1) as usize;
            }
            let r = rows[st.lit];
            if input.nav_x != 0 {
                self.slide_step(r, input.nav_x.signum());
            }
            if input.knob2 != 0 && !input.shoulders[0] {
                self.slide_step(r, input.knob2.signum());
            }
            if input.knob2_press {
                self.reset(r);
            }
            if let Row::P(i) = r {
                // the platter: a place of its own on 0..1, so a setting of a few steps still takes a smooth turn
                if st.acc_id != i || value_at(i, st.acc) != self.sh.get(i) {
                    st.acc_id = i;
                    st.acc = self.sh.t.norm(i);
                }
                let fine = input.shoulders[0];
                let t = Target { id: i, min: 0.0, max: 1.0, per_turn: 0.5, detent: None };
                if let Some(v) = st.ride.step(&input.platter, &t, st.acc, fine, DT) {
                    st.acc = v;
                    self.slide_set(i, v);
                }
                st.motor = st.ride.motor(&input.platter, &t, fine);
            }
        }
        i2.navigation_steps = 0;
        i2.nav_x = 0;
        i2.knob2 = 0;
        i2.knob2_press = false;
        self.menu = false;
        self.slide = Some(st);
        i2
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;
    use crate::clock::Clock;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    static M: AtomicUsize = AtomicUsize::new(0);

    fn app() -> PhraseApp {
        let mut a = PhraseApp::bare(Arc::new(Clock::new()));
        let dir = std::env::temp_dir().join(format!("phrase-slide-{}-{}", std::process::id(), M.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&dir);
        a.slide = Some(PhSlide::at(dir));
        if a.is_empty() {
            a.generate(false, false);
        }
        frames(&mut a, 3);
        a
    }
    fn frames(a: &mut PhraseApp, n: usize) {
        for _ in 0..n {
            a.tick(&Input::default());
        }
    }
    fn tap(a: &mut PhraseApp, x: f32, y: f32) {
        a.slint_pointer_wide(x, y, 0.0);
        frames(a, 2);
        a.slint_pointer_wide(-1.0, -1.0, 0.0);
        frames(a, 2);
    }
    fn goto(a: &mut PhraseApp, sc: usize) {
        a.slide.as_mut().unwrap().snap(sc);
        frames(a, 2);
    }
    fn mid(r: Rect) -> (f32, f32) {
        (r.x as f32 + r.w as f32 / 2.0, r.y as f32 + r.h as f32 / 2.0)
    }
    fn differing(a: &[u8], b: &[u8]) -> usize {
        a.chunks(4).zip(b.chunks(4)).filter(|(x, y)| x != y).count()
    }
    fn save(px: &[u8], name: &str) {
        if let Ok(out) = std::env::var("SLIDE_PICS") {
            let _ = std::fs::create_dir_all(&out);
            if let Ok(f) = std::fs::File::create(std::path::Path::new(&out).join(name)) {
                let mut enc = png::Encoder::new(std::io::BufWriter::new(f), 800, 432);
                enc.set_color(png::ColorType::Rgba);
                enc.set_depth(png::BitDepth::Eight);
                if let Ok(mut w) = enc.write_header() {
                    let _ = w.write_image_data(px);
                }
            }
        }
    }

    #[test]
    fn it_is_a_slide_and_every_section_paints_in_both_looks() {
        let mut a = app();
        assert!(a.wide().is_some() && a.wide_modal() && a.wide_own_bar() && a.platter().is_some());
        let pages = a.slide_pages();
        assert_eq!(a.wide().unwrap().count(), pages.len());
        for dark in [true, false] {
            a.slide.as_mut().unwrap().dark = dark;
            let mut shots: Vec<Vec<u8>> = Vec::new();
            for (sc, p) in pages.iter().enumerate() {
                goto(&mut a, sc);
                let px = a.paint_window(0, 800, 432);
                assert_eq!(px.len(), 800 * 432 * 4);
                let bg = [px[4 * 3], px[4 * 3 + 1], px[4 * 3 + 2]];
                let ink = px.chunks(4).filter(|q| [q[0], q[1], q[2]] != bg).count();
                assert!(ink > 3000, "{}: {ink} marked pixels", p.name());
                save(&px, &format!("phrase-{sc:02}-{}-{}.png", p.name().to_lowercase().replace(' ', "-"), if dark { "dark" } else { "light" }));
                shots.push(px);
            }
            for i in 0..shots.len() {
                for j in i + 1..shots.len() {
                    assert!(differing(&shots[i], &shots[j]) > 1200, "sections {i} and {j} differ");
                }
            }
        }
        assert!(a.paint_window(0, 800, 432)[4 * 3] > 200, "the light ground");
        a.slide.as_mut().unwrap().scroll = 400.0;
        assert_eq!(a.paint_window(0, 800, 432).len(), 800 * 432 * 4);
    }

    #[test]
    fn every_setting_and_every_action_is_on_the_slide() {
        let a = app();
        let pages = a.slide_pages();
        let mut seen = vec![false; NP];
        // the old screen's own switches have no place on a slide: which picture, and QUICK or ADVANCED
        seen[P_VIEW] = true;
        seen[P_MODE] = true;
        let mut plays = false;
        for p in &pages {
            assert!(p.rows().len() <= 4, "{}", p.name());
            for r in p.rows() {
                match r {
                    Row::P(i) => seen[*i] = true,
                    Row::Plays => plays = true,
                    _ => {}
                }
            }
        }
        assert!(seen.iter().all(|s| *s), "a setting is on no section: {:?}", seen.iter().position(|s| !*s).map(|i| DEFS[i].label));
        assert!(plays, "what the lane plays");
        assert_eq!(ROWS.iter().filter(|r| matches!(r, Row::Act(_))).count(), 18, "EDIT's grid is six by three");
        assert!(matches!(pages.last(), Some(Page::Edit)));
        assert!(act_rect(17).y + act_rect(17).h <= S_RULE);
    }

    #[test]
    fn home_is_the_pattern() {
        let mut a = app();
        // a tap on the terrain adds or removes a note
        let before = a.pat.notes.len();
        tap(&mut a, 200.0, 150.0);
        assert_ne!(a.pat.notes.len(), before, "a step was written");
        let (x, y) = mid(home_key(0));
        tap(&mut a, x, y);
        assert_eq!(a.pat.notes.len(), before, "UNDO took it back");
        // the lanes
        let (x, y) = mid(lane_key(2));
        tap(&mut a, x, y);
        assert_eq!(a.lane(), 2);
        tap(&mut a, x, y);
        assert!(a.layers.lock[2], "a second tap locks the lane");
        // density follows the finger and the pattern is made again at once
        let m = macro_rect(1);
        tap(&mut a, m.x as f32 + 2.0, m.y as f32 + 30.0);
        assert_eq!(a.sh.get(P_DENS), 0);
        tap(&mut a, m.x as f32 + m.w as f32 - 9.0, m.y as f32 + 30.0);
        assert_eq!(a.sh.get(P_DENS), 10);
        assert!(!a.dirty, "density made the pattern again");
        // the transport and GENERATE along the top
        let was = a.transport.running();
        let (x, y) = mid(PLAY_RECT);
        tap(&mut a, x, y);
        assert_ne!(a.transport.running(), was);
        let seed = a.sh.get(P_SEED);
        let (x, y) = mid(GEN_RECT);
        tap(&mut a, x, y);
        assert_ne!(a.sh.get(P_SEED), seed, "GENERATE makes a new one");
    }

    #[test]
    fn a_row_follows_the_finger_the_platter_and_the_keys() {
        let mut a = app();
        let pages = a.slide_pages();
        let groove = pages.iter().position(|p| p.name() == "SWING").unwrap();
        goto(&mut a, groove);
        let r = row_rect(1);
        tap(&mut a, (ROW_X + ROW_W) as f32, r.y as f32 + 40.0);
        assert_eq!(a.sh.get(P_SWING), 10, "Swing at the right end");
        assert!(a.dirty, "and it waits for GENERATE");
        tap(&mut a, ROW_X as f32, r.y as f32 + 40.0);
        assert_eq!(a.sh.get(P_SWING), 0);
        // the platter turns the lit row: half a turn is half its range
        let mut angle = 0.0f64;
        for k in 0..70u64 {
            let mut i = Input::default();
            angle += 0.07;
            i.platter = crate::platter::Reading { angle, velocity: 2.0, touched: true, present: true, stamp_us: k * 33_000 };
            a.tick(&i);
        }
        assert!(a.sh.get(P_SWING) >= 3, "the platter took Swing to {}", a.sh.get(P_SWING));
        // the D-pad walks the rows and K2 turns the lit one
        let mut i = Input::default();
        i.navigation_steps = 1;
        a.tick(&i);
        assert_eq!(a.slide.as_ref().unwrap().lit, 2);
        let gate = a.sh.get(P_GATE);
        let mut i = Input::default();
        i.knob2 = 1;
        a.tick(&i);
        assert_eq!(a.sh.get(P_GATE), (gate + 1).min(10));
        // R1 goes on and never opens the old sheet
        let mut i = Input::default();
        i.shoulder_press[1] = true;
        a.tick(&i);
        frames(&mut a, 90);
        assert!(!a.menu);
        assert_eq!(a.slide.as_ref().unwrap().scroll, ((groove + 1) as i32 * 800) as f32);
    }

    #[test]
    fn edit_is_the_actions_and_the_bar_and_the_moon_work() {
        let mut a = app();
        let n = a.slide_count();
        goto(&mut a, n - 1);
        let notes = a.pat.notes.len();
        assert!(notes > 0);
        // CLEAR ALL is the sixteenth action
        let acts: Vec<Act> = ROWS.iter().filter_map(|r| if let Row::Act(x) = r { Some(*x) } else { None }).collect();
        let k = acts.iter().position(|x| *x == Act::ClearAll).unwrap();
        let (x, y) = mid(act_rect(k));
        tap(&mut a, x, y);
        assert!(a.pat.notes.is_empty(), "CLEAR ALL cleared the pattern");
        let was = a.paint_window(0, 800, 432);
        tap(&mut a, MOON_X, MOON_Y);
        assert!(differing(&was, &a.paint_window(0, 800, 432)) > 20000, "the moon swaps the look");
        assert!(load_theme(&a.slide.as_ref().unwrap().dir).is_some());
        tap(&mut a, BAR_X + 0.5 * BAR_W / n as f32, S_NAMES_HIT as f32 + 8.0);
        frames(&mut a, 120);
        assert_eq!(a.slide.as_ref().unwrap().scroll, 0.0, "HOME on the bar goes home");
    }
}
