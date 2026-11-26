//! How the PEDALBOARD looks on the wide canvas: pedals you can recognise as pedals, joined by patch cables.
//!
//! The picture is drawn here from what the engine knows (the order of the slots, which are empty or bypassed, the lane of
//! each, the level coming out of each) and what a finger does on it is worked out from the same geometry. Four things:
//! the STRIP (ten small pedals in a row, with their cables) at the top of the PEDAL panel; the BOARD (the same ten as
//! larger pedals, five to a row, each with its footswitch) on the BOARD panel; the BODY of the pedal being worked on
//! (its enclosure in its family's colour, the name plate in the family's own lettering, four screws); and the DIALS,
//! each a printed legend, a ring of tick marks, a knob and the value in a small recessed window.
//!
//! The lettering is printed on the enclosure the way a pedal maker prints it: the name in a display face chosen by the
//! family of the pedal (Righteous, Rajdhani Bold or DM Serif Display, all licensed under the SIL OFL and baked by
//! `tools/gen_ui_type.py`), a rule under it, the family in tracked Barlow Condensed capitals, a pictogram beside it.
//! Ink is black or white, whichever has the better contrast on that enclosure (`theme::contrast`), and nothing is
//! smaller than 14 px. Flat shapes only: no gradients, shadows or rotation.

use super::canvas::{mix, Canvas};
use super::defs::{all, Cat, PedalDef};
use super::engine::{Shared, EMPTY, SLOTS};
use super::ui::Ui;
use crate::theme;
use crate::ui_kit::wide_kit::{accent, Rect, DIM, LINE, WHITE};
use crate::ui_kit::{self, text as draw_text, width as text_width, Face};
use std::sync::atomic::Ordering::{Acquire, Relaxed};

pub const C_STRIP: usize = 10;
pub const C_BOARD: usize = 11;
pub const C_BODY: usize = 12;
pub const C_FOOT: usize = 13;
pub const C_LOUPE: usize = 14;
/// A dial of the pedal's face (`C_DIAL + control`), big, and the small kind when there are more than six (`C_DIALS + control`).
pub const C_DIAL: usize = 300;
pub const C_DIALS: usize = 400;

pub const STRIP_Y: i32 = 52;
pub const STRIP_H: i32 = 62;
pub const TILE_W: i32 = 56;
pub const TILE_PITCH: i32 = 72;
pub const BODY_Y: i32 = 118;
pub const BODY_H: i32 = 254;
pub const HEAD_Y: i32 = 124;
pub const DIAL_Y: i32 = 178;
pub const ROW_Y: i32 = 322;
pub const MAX_DIALS: usize = 12;
pub const BIG_W: i32 = 113;
pub const BIG_H: i32 = 130;
pub const SMALL_H: i32 = 62;
pub const COL_W: i32 = 117;

pub const BOARD_Y: i32 = 52;
pub const BOARD_H: i32 = 204;
pub const BT_W: i32 = 128;
pub const BT_H: i32 = 98;
pub const BT_PITCH: i32 = 144;
pub const BT_ROW: i32 = 106;
pub const BT_FOOT: i32 = 50;
/// The first row of the controls under the board.
pub const BELOW_Y: i32 = 262;

const CABLE_OFF: u32 = 0x4A4C52;
const LED_OFF: u32 = 0x3C2826;

pub fn cat_colour(c: Cat) -> u32 {
    match c {
        Cat::Drive => 0xC4701C,
        Cat::Amp => 0x8A5A3C,
        Cat::Dynamics => 0x3E6280,
        Cat::Modulation => 0x2A7872,
        Cat::Delay => 0x68529A,
        Cat::Reverb => 0x3C704E,
        Cat::Pitch => 0x9A4A7A,
        Cat::Filter => 0x908E3C,
        Cat::LoFi => 0x6A6A70,
        Cat::Looper => 0x9A4040,
        Cat::Utility => 0x505560,
    }
}

/// The enclosure colour of a pedal: its family's, darkened when it is bypassed.
pub fn body_of(def: &PedalDef, on: bool) -> u32 {
    let b = cat_colour(def.cat);
    if on { b } else { mix(b, 0x101012, 0.58) }
}

/// Black or white, whichever reads better on `body`.
pub fn ink_on(body: u32) -> u32 {
    if theme::contrast(body, 0x121214) >= theme::contrast(body, 0xF6F6F6) { 0x121214 } else { 0xF6F6F6 }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Badge {
    Bolt,
    Vu,
    Wave,
    Echo,
    Spring,
    Arrows,
    Sweep,
    Steps,
    Loop,
    Dots,
    Cab,
}

/// The lettering of a family: the name's face and the pictogram printed beside it.
pub fn style(c: Cat) -> (Face, Badge) {
    match c {
        Cat::Drive => (Face::PRight, Badge::Bolt),
        Cat::Amp => (Face::PSerif, Badge::Cab),
        Cat::Dynamics => (Face::PRaj, Badge::Vu),
        Cat::Modulation => (Face::PSerif, Badge::Wave),
        Cat::Delay => (Face::PRight, Badge::Echo),
        Cat::Reverb => (Face::PSerif, Badge::Spring),
        Cat::Pitch => (Face::PRaj, Badge::Arrows),
        Cat::Filter => (Face::PRaj, Badge::Sweep),
        Cat::LoFi => (Face::PRaj, Badge::Steps),
        Cat::Looper => (Face::PRight, Badge::Loop),
        Cat::Utility => (Face::PRaj, Badge::Dots),
    }
}

fn poly(c: &mut Canvas, pts: &[(f32, f32)], t: f32, col: u32) {
    for w in pts.windows(2) {
        c.line(w[0].0, w[0].1, w[1].0, w[1].1, t, col);
    }
}

/// The small picture printed beside a name, about 16 x 12 px.
pub fn paint_badge(c: &mut Canvas, b: Badge, x: f32, y: f32, col: u32) {
    match b {
        Badge::Bolt => poly(c, &[(x, y + 10.0), (x + 8.0, y), (x + 6.0, y + 8.0), (x + 14.0, y - 2.0)], 3.0, col),
        Badge::Vu => {
            for (i, h) in [6, 12, 9].iter().enumerate() {
                c.rect(x as i32 + i as i32 * 7, y as i32 + 10 - h, 4, *h, col);
            }
        }
        Badge::Wave => {
            let pts: Vec<(f32, f32)> = (0..=14).map(|i| (x + i as f32, y + 5.0 + 6.0 * (i as f32 / 14.0 * std::f32::consts::TAU).sin())).collect();
            poly(c, &pts, 3.0, col);
        }
        Badge::Echo => {
            for (i, r) in [6.0f32, 4.5, 3.0, 1.8].iter().enumerate() {
                c.circle(x + i as f32 * 9.0, y + 5.0, *r, col);
            }
        }
        Badge::Spring => {
            let pts: Vec<(f32, f32)> = (0..=14).map(|i| (x + i as f32, y + if i % 4 < 2 { 0.0 } else { 10.0 })).collect();
            poly(c, &pts, 3.0, col);
        }
        Badge::Arrows => {
            poly(c, &[(x + 3.0, y + 10.0), (x + 3.0, y), (x + 0.0, y + 3.0)], 2.5, col);
            poly(c, &[(x + 3.0, y), (x + 6.0, y + 3.0)], 2.5, col);
            poly(c, &[(x + 11.0, y), (x + 11.0, y + 10.0), (x + 8.0, y + 7.0)], 2.5, col);
            poly(c, &[(x + 11.0, y + 10.0), (x + 14.0, y + 7.0)], 2.5, col);
        }
        Badge::Sweep => poly(c, &[(x, y + 2.0), (x + 6.0, y + 2.0), (x + 10.0, y + 5.0), (x + 14.0, y + 10.0)], 3.0, col),
        Badge::Steps => poly(c, &[(x, y + 10.0), (x, y + 6.0), (x + 5.0, y + 6.0), (x + 5.0, y + 2.0), (x + 10.0, y + 2.0), (x + 10.0, y - 2.0), (x + 15.0, y - 2.0)], 2.5, col),
        Badge::Loop => c.ring(x + 7.0, y + 5.0, 6.0, 2.5, col),
        Badge::Dots => {
            for i in 0..3 {
                c.circle(x + 2.0 + i as f32 * 6.0, y + 5.0, 2.2, col);
            }
        }
        Badge::Cab => c.rrect_line(x as i32, y as i32 - 2, 14, 13, 2.0, 2.0, col),
    }
}

/// The name that fits `maxw` px: in the family's face, else in condensed capitals, else cut. Returns (face, text, track).
pub fn fit_name(name: &str, face: Face, maxw: i32) -> (Face, String, f32) {
    let up = name.to_uppercase();
    for (f, tr) in [(face, 1.5f32), (face, 0.5), (Face::C24, 1.0), (Face::C16, 1.0)] {
        if text_width(&up, f, tr) <= maxw {
            return (f, up, tr);
        }
    }
    (Face::C16, ui_kit::clip(&up, Face::C16, 1.0, maxw), 1.0)
}

/// The plate of a pedal: pictogram, name in the family's lettering with a rule under it, the legend under that.
/// `(x, y)` is the top left; about 330 x 54 px.
pub fn paint_plate(c: &mut Canvas, x: i32, y: i32, def: &PedalDef, ink: u32, maxw: i32, legend: &str) {
    let (face, badge) = style(def.cat);
    paint_badge(c, badge, x as f32, (y + 10) as f32, ink);
    let (f, s, tr) = fit_name(def.name, face, maxw - 26);
    let w = draw_text(c, &s, x + 26, y + 24, f, ink, -1, tr);
    c.rect(x + 26, y + 29, w, 2, ink);
    draw_text(c, legend, x + 26, y + 48, Face::C16, ink, -1, 2.4);
}

fn ticks(c: &mut Canvas, cx: f32, cy: f32, r: f32, ink: u32) {
    for i in 0..11 {
        let a = (225.0 - 270.0 * i as f32 / 10.0).to_radians();
        let r2 = r + if i % 5 == 0 { 11.0 } else { 8.0 };
        c.line(cx + a.cos() * (r + 5.0), cy - a.sin() * (r + 5.0), cx + a.cos() * r2, cy - a.sin() * r2, 2.0, ink);
    }
}

/// A knob with its tick marks: `v` 0..1, `sel` the one the D-pad or dial is on, `held` a finger on it.
#[allow(clippy::too_many_arguments)]
pub fn paint_knob(c: &mut Canvas, cx: f32, cy: f32, r: f32, v: f32, ink: u32, sel: bool, held: bool, tick: bool) {
    if tick {
        ticks(c, cx, cy, r, ink);
    }
    c.circle(cx, cy, r, 0x1E1F23);
    c.ring(cx, cy, r - 1.0, if sel || held { 3.0 } else { 2.0 }, if sel || held { accent() } else { 0x60626A });
    c.circle(cx, cy, r - 7.0, 0x282A2E);
    let a = (225.0 - 270.0 * v.clamp(0.0, 1.0)).to_radians();
    c.line(cx + a.cos() * 5.0, cy - a.sin() * 5.0, cx + a.cos() * (r - 3.0), cy - a.sin() * (r - 3.0), 4.0, 0xFAFAFA);
}

fn screw(c: &mut Canvas, x: f32, y: f32, body: u32) {
    c.circle(x, y, 4.0, mix(body, 0x000000, 0.4));
    c.line(x - 2.5, y + 1.5, x + 2.5, y - 1.5, 1.5, mix(body, 0x000000, 0.75));
}

pub fn paint_footswitch(c: &mut Canvas, cx: f32, cy: f32, on: bool) {
    c.circle(cx, cy, 22.0, 0x1E1E22);
    c.circle(cx, cy, 19.0, if on { 0xA8AAB0 } else { 0x646670 });
    c.circle(cx, cy, 10.0, if on { 0xCDCFD4 } else { 0x7D7F85 });
}

pub fn slot_def(sh: &Shared, slot: usize) -> Option<&'static PedalDef> {
    let k = sh.slots[slot.min(SLOTS - 1)].kind.load(Acquire);
    (k != EMPTY).then(|| all()[k])
}

fn slot_at(sh: &Shared, pos: usize) -> usize {
    sh.order[pos.min(SLOTS - 1)].load(Relaxed).min(SLOTS - 1)
}

// ------------------------------------------------------------------------------------------------ the signal path

/// One cable: from pedal position `a` (None: the input) to pedal position `b` (None: the output) on one lane.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Run {
    pub lane: usize,
    pub a: Option<usize>,
    pub b: Option<usize>,
}

/// `lanes[pos]` is None for an empty slot, else the lane (0 or 1) its pedal is on (always 0 in series).
pub fn runs(lanes: &[Option<usize>; SLOTS]) -> Vec<Run> {
    let mut out = Vec::new();
    for lane in 0..2 {
        let list: Vec<usize> = (0..SLOTS).filter(|p| lanes[*p] == Some(lane)).collect();
        if list.is_empty() && lane == 1 {
            continue;
        }
        let mut prev = None;
        for p in list {
            out.push(Run { lane, a: prev, b: Some(p) });
            prev = Some(p);
        }
        out.push(Run { lane, a: prev, b: None });
    }
    out
}

pub fn lane_map(sh: &Shared) -> [Option<usize>; SLOTS] {
    let par = sh.parallel.load(Relaxed);
    std::array::from_fn(|pos| {
        let s = slot_at(sh, pos);
        (sh.slots[s].kind.load(Acquire) != EMPTY).then(|| if par { sh.slots[s].lane.load(Relaxed).min(1) as usize } else { 0 })
    })
}

fn cable_colour(sh: &Shared, a: Option<usize>) -> u32 {
    if sh.mute.load(Relaxed) {
        return CABLE_OFF;
    }
    let lv = a.map(|p| sh.slots[slot_at(sh, p)].level.get()).unwrap_or(0.4);
    mix(CABLE_OFF, accent(), 0.4 + 0.6 * (lv * 6.0).clamp(0.0, 1.0))
}

fn cable(c: &mut Canvas, x0: i32, x1: i32, y: i32, col: u32) {
    if x1 > x0 {
        c.rect(x0, y - 2, x1 - x0, 4, col);
    }
}

// ------------------------------------------------------------------------------------------------ the strip

pub fn strip_x(pos: usize) -> i32 {
    pos as i32 * TILE_PITCH
}
/// The pedal under local x (the gaps between belong to the nearer one), None past the ends.
pub fn strip_hit(lx: f32) -> Option<usize> {
    if !(0.0..PANEL_W_F).contains(&lx) {
        return None;
    }
    Some((((lx + 8.0) / TILE_PITCH as f32).floor().max(0.0) as usize).min(SLOTS - 1))
}
const PANEL_W_F: f32 = 704.0;

/// What a finger is carrying: the pedal position and where the finger is, local to the surface.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct DragView {
    pub pos: usize,
    pub x: f32,
    pub y: f32,
}

pub fn paint_strip(c: &mut Canvas, r: Rect, sh: &Shared, cursor: usize, drag: Option<DragView>) {
    let lanes = lane_map(sh);
    for run in runs(&lanes) {
        let y = r.y + 26 + run.lane as i32 * 12;
        let x0 = run.a.map(|p| r.x + strip_x(p) + TILE_W - 2).unwrap_or(r.x);
        let x1 = run.b.map(|p| r.x + strip_x(p) + 2).unwrap_or(r.x + 704);
        cable(c, x0, x1, y, cable_colour(sh, run.a));
    }
    for pos in 0..SLOTS {
        if drag.is_some_and(|d| d.pos == pos) {
            continue;
        }
        strip_tile(c, r.x + strip_x(pos), r.y, sh, pos, cursor == pos, 0);
    }
    if let Some(d) = drag {
        let tx = (d.x as i32 - TILE_W / 2).clamp(0, 704 - TILE_W);
        let to = strip_hit(d.x).unwrap_or(0);
        c.rect(r.x + strip_x(to) - 6, r.y + 4, 4, STRIP_H - 8, accent());
        strip_tile(c, r.x + tx, r.y - 4, sh, d.pos, true, 0);
    }
}

fn strip_tile(c: &mut Canvas, x: i32, y: i32, sh: &Shared, pos: usize, selected: bool, _unused: i32) {
    let slot = slot_at(sh, pos);
    let Some(def) = slot_def(sh, slot) else {
        c.rrect(x, y, TILE_W, STRIP_H, 8.0, 0x08080A);
        c.rrect_line(x, y, TILE_W, STRIP_H, 8.0, 2.0, LINE);
        c.rect(x + TILE_W / 2 - 8, y + STRIP_H / 2 - 1, 16, 3, LINE);
        c.rect(x + TILE_W / 2 - 1, y + STRIP_H / 2 - 8, 3, 16, LINE);
        if selected {
            c.rrect_line(x, y, TILE_W, STRIP_H, 8.0, 3.0, accent());
        }
        return;
    };
    let on = !sh.slots[slot].bypass.load(Relaxed);
    let body = body_of(def, on);
    let ink = ink_on(body);
    c.rrect(x, y, TILE_W, STRIP_H, 8.0, body);
    if selected {
        c.rrect_line(x, y, TILE_W, STRIP_H, 8.0, 3.0, accent());
    }
    let full = def.name.to_uppercase();
    let word = if text_width(&full, Face::C16, 0.6) <= TILE_W - 6 { full.as_str() } else { full.split(' ').next().unwrap_or(&full) };
    let name = ui_kit::clip(word, Face::C16, 0.6, TILE_W - 6);
    draw_text(c, &name, x + TILE_W / 2, y + 36, Face::C16, ink, 0, 0.6);
    c.circle((x + TILE_W - 10) as f32, (y + 10) as f32, 3.5, if on { accent() } else { LED_OFF });
    c.circle((x + TILE_W / 2) as f32, (y + STRIP_H - 12) as f32, 6.0, if on { 0xBEC0C6 } else { 0x6E6F74 });
}

// ------------------------------------------------------------------------------------------------ the board

pub fn board_rect(pos: usize) -> (i32, i32) {
    ((pos % 5) as i32 * BT_PITCH, (pos / 5) as i32 * BT_ROW)
}
/// (pedal position, true on its footswitch) under local (x, y).
pub fn board_hit(lx: f32, ly: f32) -> Option<(usize, bool)> {
    for pos in 0..SLOTS {
        let (x, y) = board_rect(pos);
        if lx >= (x - 8) as f32 && lx < (x + BT_W + 8) as f32 && ly >= y as f32 && ly < (y + BT_H) as f32 {
            return Some((pos, ly >= (y + BT_H - BT_FOOT) as f32));
        }
    }
    None
}
/// The position a pedal dropped at local (x, y) goes to: the nearest tile.
pub fn board_drop(lx: f32, ly: f32) -> usize {
    let col = (((lx - BT_W as f32 / 2.0) / BT_PITCH as f32).round().max(0.0) as usize).min(4);
    let row = if ly >= (BT_ROW + BT_H / 2 - 40) as f32 { 1 } else { 0 };
    row * 5 + col
}

pub fn paint_board(c: &mut Canvas, r: Rect, sh: &Shared, cursor: usize, drag: Option<DragView>) {
    ui_kit::tile(c, r.x, r.y, 704, BOARD_H, 8.0, 0x101012);
    let lanes = lane_map(sh);
    for run in runs(&lanes) {
        let col = cable_colour(sh, run.a);
        let ra = run.a.map(|p| p / 5).unwrap_or(0);
        let rb = run.b.map(|p| p / 5).unwrap_or(1);
        for row in ra..=rb {
            let y = r.y + row as i32 * BT_ROW + 32 + run.lane as i32 * 14;
            let x0 = if row == ra { run.a.map(|p| r.x + board_rect(p).0 + BT_W - 2).unwrap_or(r.x) } else { r.x };
            let x1 = if row == rb { run.b.map(|p| r.x + board_rect(p).0 + 2).unwrap_or(r.x + 704) } else { r.x + 704 };
            cable(c, x0, x1, y, col);
        }
    }
    for pos in 0..SLOTS {
        if drag.is_some_and(|d| d.pos == pos) {
            continue;
        }
        let (x, y) = board_rect(pos);
        board_tile(c, r.x + x, r.y + y, sh, pos, cursor == pos, lanes[pos]);
    }
    if let Some(d) = drag {
        let to = board_drop(d.x, d.y);
        let (tx, ty) = board_rect(to);
        c.rect(r.x + tx - 8, r.y + ty + 4, 4, BT_H - 8, accent());
        let x = (d.x as i32 - BT_W / 2).clamp(0, 704 - BT_W);
        let y = (d.y as i32 - 30).clamp(0, BOARD_H - BT_H);
        board_tile(c, r.x + x, r.y + y, sh, d.pos, true, lanes[d.pos]);
    }
}

fn board_tile(c: &mut Canvas, x: i32, y: i32, sh: &Shared, pos: usize, selected: bool, lane: Option<usize>) {
    let slot = slot_at(sh, pos);
    let Some(def) = slot_def(sh, slot) else {
        c.rrect(x, y, BT_W, BT_H, 10.0, 0x08080A);
        c.rrect_line(x, y, BT_W, BT_H, 10.0, 2.0, LINE);
        c.rect(x + BT_W / 2 - 9, y + BT_H / 2 - 1, 18, 3, LINE);
        c.rect(x + BT_W / 2 - 1, y + BT_H / 2 - 9, 3, 18, LINE);
        draw_text(c, &format!("SLOT {}", pos + 1), x + BT_W / 2, y + BT_H - 10, Face::C16, DIM, 0, 1.5);
        if selected {
            c.rrect_line(x, y, BT_W, BT_H, 10.0, 3.0, accent());
        }
        return;
    };
    let ss = &sh.slots[slot];
    let on = !ss.bypass.load(Relaxed);
    let body = body_of(def, on);
    let ink = ink_on(body);
    c.rrect(x, y, BT_W, BT_H, 10.0, body);
    if selected {
        c.rrect_line(x, y, BT_W, BT_H, 10.0, 3.0, accent());
    }
    let (face, _) = style(def.cat);
    let (f, s, tr) = fit_name(def.name, face, BT_W - 28);
    draw_text(c, &s, x + BT_W / 2, y + 26, f, ink, 0, tr);
    draw_text(c, &ui_kit::clip(def.cat.name(), Face::C16, 1.6, BT_W - 20), x + BT_W / 2, y + 46, Face::C16, ink, 0, 1.6);
    c.circle((x + BT_W - 12) as f32, (y + 12) as f32, 4.0, if on { accent() } else { LED_OFF });
    if let Some(l) = lane.filter(|_| sh.parallel.load(Relaxed)) {
        draw_text(c, if l == 0 { "A" } else { "B" }, x + 14, y + 16, Face::C16, ink, 0, 0.0);
    }
    draw_text(c, if on { "ON" } else { "BYPASS" }, x + 14, y + BT_H - 22, Face::C16, ink, -1, 2.0);
    paint_footswitch(c, (x + BT_W - 36) as f32, (y + BT_H - 28) as f32, on);
    c.rrect(x - 4, y + 25, 8, 14, 2.0, 0x3C3E44);
    c.rrect(x + BT_W - 4, y + 25, 8, 14, 2.0, 0x3C3E44);
}

// ------------------------------------------------------------------------------------------------ the pedal being worked on

/// The face controls shown as dials (at most `MAX_DIALS`); the rest are on EDIT.
pub fn dial_ctls(def: &PedalDef) -> Vec<usize> {
    Ui::items(def).into_iter().take(MAX_DIALS).collect()
}

/// Where dial `k` of `n` sits, in a panel whose left edge is at `x0`.
pub fn dial_rect(x0: i32, k: usize, n: usize) -> Rect {
    if n <= 6 {
        let left = (704 - n as i32 * COL_W) / 2;
        Rect::new(x0 + left + k as i32 * COL_W, DIAL_Y, BIG_W, BIG_H)
    } else {
        Rect::new(x0 + (k % 6) as i32 * COL_W, DIAL_Y + (k / 6) as i32 * (SMALL_H + 4), BIG_W, SMALL_H)
    }
}
pub fn dial_id(n: usize, ctl: usize) -> usize {
    if n <= 6 { C_DIAL + ctl } else { C_DIALS + ctl }
}
pub fn is_dial(id: usize) -> Option<(usize, bool)> {
    if (C_DIAL..C_DIAL + 16).contains(&id) {
        Some((id - C_DIAL, false))
    } else if (C_DIALS..C_DIALS + 16).contains(&id) {
        Some((id - C_DIALS, true))
    } else {
        None
    }
}

fn fit_text(s: &str, face: Face, tr: f32, w: i32) -> String {
    ui_kit::elide(s, face, tr, w)
}

/// The enclosure: body colour, four screws, the name plate, and the printed footswitch legend.
pub fn paint_body(c: &mut Canvas, r: Rect, sh: &Shared, slot: usize, pos: usize) {
    let Some(def) = slot_def(sh, slot) else {
        ui_kit::tile(c, r.x, r.y, r.w, r.h, 12.0, 0x1B1C1F);
        draw_text(c, &format!("SLOT {} IS EMPTY", pos + 1), r.x + r.w / 2, r.y + 120, Face::C24, DIM, 0, 2.0);
        return;
    };
    let on = !sh.slots[slot].bypass.load(Relaxed);
    let body = body_of(def, on);
    let ink = ink_on(body);
    c.rrect(r.x, r.y, r.w, r.h, 12.0, body);
    c.rrect_line(r.x, r.y, r.w, r.h, 12.0, 3.0, accent());
    for (sx, sy) in [(12, 12), (r.w - 12, 12), (12, r.h - 12), (r.w - 12, r.h - 12)] {
        screw(c, (r.x + sx) as f32, (r.y + sy) as f32, body);
    }
    paint_plate(c, r.x + 26, r.y + 8, def, ink, 300, &format!("{} \u{b7} SLOT {}", def.cat.name(), pos + 1));
}

/// The printed footswitch under the enclosure's right corner.
pub fn paint_foot(c: &mut Canvas, r: Rect, sh: &Shared, slot: usize) {
    let Some(def) = slot_def(sh, slot) else { return };
    let on = !sh.slots[slot].bypass.load(Relaxed);
    let ink = ink_on(body_of(def, on));
    draw_text(c, if on { "ON" } else { "BYPASS" }, r.x + 8, r.y + r.h / 2 + 5, Face::C16, ink, -1, 2.0);
    paint_footswitch(c, (r.x + r.w - 28) as f32, (r.y + r.h / 2) as f32, on);
}

/// One dial of the face: the printed legend, the ticks and the knob, and the value in its window.
#[allow(clippy::too_many_arguments)]
pub fn paint_dial(c: &mut Canvas, r: Rect, sh: &Shared, slot: usize, ctl: usize, small: bool, sel: bool, held: bool) {
    let Some(def) = slot_def(sh, slot) else { return };
    let on = !sh.slots[slot].bypass.load(Relaxed);
    let ink = ink_on(body_of(def, on));
    let n = sh.slots[slot].pos(ctl);
    let name = Ui::ctl_name(def, ctl).to_uppercase();
    let val = Ui::ctl_text(def, ctl, n);
    if small {
        paint_knob(c, (r.x + 28) as f32, (r.y + 31) as f32, 16.0, n, ink, sel, held, true);
        let label = fit_text(&name, Face::C16, 1.2, r.w - 60);
        draw_text(c, &label, r.x + 60, r.y + 24, Face::C16, ink, -1, 1.2);
        let v = fit_text(&val, Face::S14, 0.0, r.w - 60);
        draw_text(c, &v, r.x + 60, r.y + 46, Face::S14, ink, -1, 0.0);
    } else {
        let label = fit_text(&name, Face::C16, 2.2, r.w - 4);
        draw_text(c, &label, r.x + r.w / 2, r.y + 18, Face::C16, ink, 0, 2.2);
        paint_knob(c, (r.x + r.w / 2) as f32, (r.y + 62) as f32, 30.0, n, ink, sel, held, true);
        ui_kit::tile(c, r.x + r.w / 2 - 38, r.y + 104, 76, 24, 6.0, 0x121214);
        let v = fit_text(&val, Face::S14, 0.0, 70);
        draw_text(c, &v, r.x + r.w / 2, r.y + 121, Face::S14, WHITE, 0, 0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_family_has_ink_that_reads_on_its_enclosure_lit_and_dark() {
        for cat in Cat::ALL {
            for on in [true, false] {
                let b = if on { cat_colour(cat) } else { mix(cat_colour(cat), 0x101012, 0.58) };
                let c = theme::contrast(b, ink_on(b));
                assert!(c >= 4.5, "{:?} on={on}: contrast {c:.2}", cat);
            }
        }
    }

    #[test]
    fn a_series_board_is_one_cable_run_through_every_pedal() {
        let mut lanes = [None; SLOTS];
        for p in [0, 2, 3] {
            lanes[p] = Some(0);
        }
        let r = runs(&lanes);
        assert_eq!(r, vec![Run { lane: 0, a: None, b: Some(0) }, Run { lane: 0, a: Some(0), b: Some(2) }, Run { lane: 0, a: Some(2), b: Some(3) }, Run { lane: 0, a: Some(3), b: None }]);
        assert_eq!(runs(&[None; SLOTS]), vec![Run { lane: 0, a: None, b: None }], "an empty board is a cable from in to out");
    }

    #[test]
    fn a_parallel_board_has_a_rail_for_each_lane() {
        let mut lanes = [None; SLOTS];
        lanes[0] = Some(0);
        lanes[1] = Some(1);
        lanes[2] = Some(0);
        let r = runs(&lanes);
        assert!(r.contains(&Run { lane: 0, a: Some(0), b: Some(2) }));
        assert!(r.contains(&Run { lane: 1, a: None, b: Some(1) }) && r.contains(&Run { lane: 1, a: Some(1), b: None }));
    }

    #[test]
    fn the_strip_and_the_board_hit_the_pedal_drawn_there() {
        for pos in 0..SLOTS {
            let cx = strip_x(pos) as f32 + TILE_W as f32 / 2.0;
            assert_eq!(strip_hit(cx), Some(pos));
            let (x, y) = board_rect(pos);
            assert_eq!(board_hit((x + 40) as f32, (y + 10) as f32), Some((pos, false)), "body of {pos}");
            assert_eq!(board_hit((x + 40) as f32, (y + BT_H - 10) as f32), Some((pos, true)), "foot of {pos}");
            assert_eq!(board_drop((x + BT_W / 2) as f32, (y + BT_H / 2) as f32), pos);
        }
        assert_eq!(strip_hit(-3.0), None);
        assert_eq!(strip_hit(704.0), None);
    }

    #[test]
    fn the_foot_of_a_pedal_and_every_dial_are_at_least_48_px() {
        assert!(BT_FOOT >= 48 && BT_W >= 48);
        for n in 1..=MAX_DIALS {
            for k in 0..n {
                let r = dial_rect(0, k, n);
                assert!(r.w >= 48 && r.h >= 48, "dial {k} of {n}: {r:?}");
                assert!(r.y >= 52 && r.y + r.h <= 372 && r.x >= 0 && r.x + r.w <= 704, "{r:?}");
                for j in 0..k {
                    assert!(!r.overlaps(&dial_rect(0, j, n)), "dials {j} and {k} of {n} overlap");
                }
            }
        }
    }

    #[test]
    fn dial_ids_round_trip() {
        for n in [4, 6, 8, 12] {
            for ctl in 0..16 {
                assert_eq!(is_dial(dial_id(n, ctl)), Some((ctl, n > 6)));
            }
        }
        assert_eq!(is_dial(C_STRIP), None);
    }

    #[test]
    fn a_long_name_still_fits_its_plate() {
        let (f, s, tr) = fit_name("A Very Long Pedal Name Indeed Yes", Face::PRight, 200);
        assert!(text_width(&s, f, tr) <= 200);
    }
}
