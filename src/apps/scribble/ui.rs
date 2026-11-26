//! Scribble's screen: the furniture every mode shares (the rail of modes, the tiles, the segmented control, the
//! words, the stepped choice) and where a finger can land. The type and shapes are `crate::ui_kit`'s.

use super::model::*;
use super::modes::{Panel, ART_R, CX, CY};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::{self as kit, Face, H, W};

/// The rail holds seven places. With more than seven modes the seventh is MORE, which turns the page.
pub const RAIL_SLOTS: usize = 7;
const RAIL_X: i32 = 8;
const RAIL_W: i32 = 120;
const RAIL_Y: i32 = 59;
const RAIL_H: i32 = 50;
/// The right-hand column.
pub const RX: i32 = 520;
pub const RW: i32 = 256;
const TILE: i32 = 58;
const TILE_PITCH: i32 = 66;
const TILE_Y: i32 = 60;
const SEG_Y: i32 = 222;
const SEG_H: i32 = 50;
const WORD_Y: i32 = 287;
const WORD_H: i32 = 52;
const FOOT_Y: i32 = 344;
const FOOT_H: i32 = 50;
const FOOT_PREV_X: i32 = 578;
const FOOT_NEXT_X: i32 = 700;
const FOOT_W: i32 = 52;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HitId {
    Play,
    Menu,
    /// A place on the rail (0..7).
    Rail(usize),
    Tile(usize),
    Seg(usize),
    Word(usize),
    FootPrev,
    FootNext,
    /// The platter and its art: a finger here turns the platter.
    Disc,
    Row(usize),
    Page,
    SheetPresets,
    Close,
}

#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub id: HitId,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Hit {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        let inside = x >= self.x as f32 && x < (self.x + self.w) as f32 && y >= self.y as f32 && y < (self.y + self.h) as f32;
        if self.id == HitId::Disc {
            return inside && (x - CX).hypot(y - CY) <= ART_R;
        }
        inside
    }
}

/// How many pages the rail has for `modes` modes, and which mode (if any) is at `slot` on `page`.
pub fn rail_pages(modes: usize) -> usize {
    if modes <= RAIL_SLOTS {
        1
    } else {
        modes.div_ceil(RAIL_SLOTS - 1)
    }
}
pub fn rail_mode(modes: usize, page: usize, slot: usize) -> Option<usize> {
    if modes <= RAIL_SLOTS {
        return (slot < modes).then_some(slot);
    }
    if slot >= RAIL_SLOTS - 1 {
        return None;
    }
    let m = page * (RAIL_SLOTS - 1) + slot;
    (m < modes).then_some(m)
}
/// The rail page mode `m` is on.
pub fn rail_page_of(modes: usize, m: usize) -> usize {
    if modes <= RAIL_SLOTS {
        0
    } else {
        m / (RAIL_SLOTS - 1)
    }
}

pub fn row_rect(i: usize) -> (i32, i32, i32, i32) {
    kit::sheet_row(i)
}

/// Everything a finger can land on: the play screen for `modes` modes and a control of `segs` segments, or the
/// settings sheet with `rows` rows on its page.
pub fn hits(menu: bool, rows: usize, modes: usize, segs: usize) -> Vec<Hit> {
    let h = |id, x, y, w, h| Hit { id, x, y, w, h };
    let mut v = Vec::new();
    if menu {
        for i in 0..rows.min(kit::ROWS_PER_PAGE) {
            let (x, y, w, hh) = row_rect(i);
            v.push(h(HitId::Row(i), x, y, w, hh));
        }
        v.push(h(HitId::Page, kit::SHEET_X[0], kit::SHEET_Y, kit::SHEET_W, kit::SHEET_H));
        v.push(h(HitId::SheetPresets, kit::SHEET_X[1], kit::SHEET_Y, kit::SHEET_W, kit::SHEET_H));
        v.push(h(HitId::Close, kit::SHEET_X[3], kit::SHEET_Y, kit::SHEET_W, kit::SHEET_H));
        return v;
    }
    v.push(h(HitId::Play, 662, 0, 56, 48));
    v.push(h(HitId::Menu, 722, 0, 78, 48));
    let slots = if modes <= RAIL_SLOTS { modes } else { RAIL_SLOTS };
    for s in 0..slots {
        v.push(h(HitId::Rail(s), RAIL_X, RAIL_Y + s as i32 * RAIL_H, RAIL_W, RAIL_H));
    }
    v.push(h(HitId::Disc, (CX - ART_R) as i32, (CY - ART_R) as i32, (2.0 * ART_R) as i32, (2.0 * ART_R) as i32));
    for k in 0..8 {
        v.push(h(HitId::Tile(k), RX + (k as i32 % 4) * TILE_PITCH, TILE_Y + (k as i32 / 4) * TILE_PITCH, TILE, TILE));
    }
    let n = segs.clamp(1, 4) as i32;
    for k in 0..n {
        let x0 = RX + k * RW / n;
        v.push(h(HitId::Seg(k as usize), x0, SEG_Y, RX + (k + 1) * RW / n - x0, SEG_H));
    }
    for k in 0..4 {
        v.push(h(HitId::Word(k), RX + k as i32 * 64, WORD_Y, 64, WORD_H));
    }
    v.push(h(HitId::FootPrev, FOOT_PREV_X, FOOT_Y, FOOT_W, FOOT_H));
    v.push(h(HitId::FootNext, FOOT_NEXT_X, FOOT_Y, FOOT_W, FOOT_H));
    v
}

pub struct View<'a> {
    pub mode: usize,
    pub rail_page: usize,
    pub panel: &'a Panel,
    pub running: bool,
    pub status: &'a str,
    pub armed: bool,
}

/// The wordmark, the transport ring and MENU; the rail; the right-hand column. The platter and its art are drawn by
/// the mode, between these.
pub fn paint_chrome(c: &mut Canvas, v: &View) {
    let p = v.panel;
    let x = 24 + kit::text(c, "SCRIBBLE", 24, 31, Face::C24, kit::INK, -1, 7.0) + 22;
    if !v.armed {
        kit::text(c, "MIDI IS OFF: THE PADS AND HANDS ARE NOT PLAYED", x, 30, Face::R14, kit::DIM, -1, 1.5);
    } else if !v.status.is_empty() {
        kit::text(c, &kit::clip(&v.status.to_uppercase(), Face::M14, 1.5, 640 - x), x, 30, Face::M14, kit::INK, -1, 1.5);
    } else {
        kit::text(c, &kit::clip(&p.sub, Face::R14, 1.5, 640 - x), x, 30, Face::R14, kit::DIM, -1, 1.5);
    }
    // the transport: a ring with a square (running: stop) or a triangle (stopped: play)
    c.ring(690.0, 24.0, 17.0, 1.5, kit::INK);
    if v.running {
        c.rect(684, 18, 12, 12, kit::INK);
    } else {
        for k in 0..12 {
            let half = 6.0 - k as f32 * 0.5;
            c.line(685.0 + k as f32, 24.0 - half, 685.0 + k as f32, 24.0 + half, 1.2, kit::INK);
        }
    }
    kit::text(c, "MENU", 776, 29, Face::M14, kit::INK, 1, 2.5);

    let modes = MODES;
    let paged = modes > RAIL_SLOTS;
    for s in 0..RAIL_SLOTS {
        let y = RAIL_Y + s as i32 * RAIL_H;
        if paged && s == RAIL_SLOTS - 1 {
            kit::text(c, "MORE", 24, y + 30, Face::M14, kit::DIM, -1, 2.0);
            kit::dots(c, 104.0, y as f32 + 25.0, rail_pages(modes), v.rail_page, kit::INK);
            continue;
        }
        let Some(m) = rail_mode(modes, v.rail_page, s) else { continue };
        let on = m == v.mode;
        kit::text(c, MODE_NAMES[m], 24, y + 30, Face::M14, if on { accent() } else { kit::INK }, -1, 2.0);
        if on {
            c.rect(24, y + 38, 30, 2, accent());
        }
        if s + 1 < RAIL_SLOTS && (paged || rail_mode(modes, v.rail_page, s + 1).is_some()) {
            c.rect(24, y + RAIL_H - 1, 80, 1, kit::LINE);
        }
    }

    for (k, t) in p.tiles.iter().enumerate() {
        let (x, y) = (RX + (k as i32 % 4) * TILE_PITCH, TILE_Y + (k as i32 / 4) * TILE_PITCH);
        kit::tile(c, x, y, TILE, TILE, 10.0, if t.on { accent() } else { kit::TILE });
        let face = if kit::width(&t.text, Face::M14, 0.0) <= TILE - 14 { Face::M14 } else { Face::C14 };
        kit::text(c, &kit::clip(&t.text, face, 0.0, TILE - 12), x + 9, y + 46, face, if t.on { 0x000000 } else { kit::SOFT }, -1, 0.0);
        if let Some(rgb) = t.dot {
            c.circle(x as f32 + TILE as f32 - 12.0, y as f32 + 13.0, 3.0, if t.on { 0x000000 } else { rgb });
        }
    }
    kit::text(c, p.seg_cap, RX, 212, Face::R14, kit::DIM, -1, 2.5);
    // four choices are narrow: words that would be cut are set in the condensed face
    let seg_w = RW / p.seg.len().max(1) as i32 - 10;
    let seg_face = if p.seg.iter().all(|n| kit::width(n, Face::M14, 1.5) <= seg_w) { Face::M14 } else { Face::C14 };
    kit::segments(c, &p.seg, RX, SEG_Y, RW, SEG_H, p.seg_on, seg_face);
    c.rect(RX, 286, RW, 1, kit::LINE);
    c.rect(RX, 340, RW, 1, kit::LINE);
    for (k, name) in p.words.iter().enumerate() {
        let x0 = RX + k as i32 * 64;
        let lit = p.words_on[k];
        let face = if kit::width(name, Face::M14, 1.5) <= 58 { Face::M14 } else { Face::C14 };
        kit::text(c, name, x0 + 32, 318, face, if lit { accent() } else { kit::INK }, 0, 1.5);
        if lit {
            c.rect(x0 + 18, 326, 28, 2, accent());
        }
        if k > 0 {
            c.rect(x0, 300, 1, 26, kit::LINE2);
        }
    }
    kit::text(c, p.foot_cap, RX, 372, Face::R14, kit::DIM, -1, 2.5);
    kit::chevron(c, 596.0, 368.0, -1.0, kit::INK);
    kit::chevron(c, 732.0, 368.0, 1.0, kit::INK);
    let name = p.foot.to_uppercase();
    let face = if kit::width(&name, Face::C24, 3.0) <= 112 { Face::C24 } else { Face::C14 };
    kit::text(c, &kit::clip(&name, face, if face == Face::C24 { 3.0 } else { 1.0 }, 112), 664, if face == Face::C24 { 376 } else { 372 }, face, kit::INK, 0, if face == Face::C24 { 3.0 } else { 1.0 });
    kit::text(c, &kit::clip(&p.hint, Face::R14, 1.5, RW), RX, 414, Face::R14, kit::DIM, -1, 1.5);

    // the two captions under the platter
    kit::text(c, &kit::clip(&p.left, Face::R14, 1.5, 230), 140, 426, Face::R14, kit::DIM, -1, 1.5);
    kit::text(c, &kit::clip(&p.right, Face::R14, 1.5, 120), 500, 426, Face::R14, kit::DIM, 1, 1.5);
    let _ = (W, H);
}
