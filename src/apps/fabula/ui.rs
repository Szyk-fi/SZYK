//! Fabula's screen furniture: the top bar with six view tabs, the bottom bar with the transport and the edit buttons, the QUICK
//! panel (style chips, length chips, density and surprise), the settings sheet and every touch target.
//!
//! The picture is 720 x 432 pixels (it maps 1:1 under the shell's bottom bar). Text is the 8 x 16 font or larger, so nothing is
//! under 14 px; every touch target is at least 48 px each way. Black background, flat fills and soft light only.

use crate::apps::pedalboard::canvas::{mix, Canvas, Fnt};
pub use crate::apps::vantage::ui::{add_layer, addp, fade, glow, label, pill, soft_arc, soft_line, soft_ring, text_width};

pub const W: i32 = 720;
pub const H: i32 = 432;
pub const PY: i32 = 52;
pub const BAR_H: i32 = 48;

pub const BG: u32 = 0x000000;
pub const INK: u32 = 0xF2EEE6;
pub const DIM: u32 = 0x8E897E;
pub const ACCENT: u32 = 0xFFB347;
pub const COOL: u32 = 0x6CC4FF;
pub const LIVE: u32 = 0x5CFFB0;
pub const BAD: u32 = 0xFF6B7A;
pub const TAB_RGB: [u32; 6] = [0xFFB347, 0x6CC4FF, 0xC59BFF, 0x7CE38B, 0xFF8FB8, 0xFFE06B];
pub const TAB_W: i32 = 82;
pub const TAB_GAP: i32 = 4;

/// The lengths the QUICK chips choose (indices into `LEN_NAMES`) and their labels.
pub const QUICK_LENS: [usize; 6] = [0, 3, 4, 6, 8, 10];
pub const QUICK_LEN_NAMES: [&str; 6] = ["1 NOTE", "1 BAR", "2 BARS", "4 BARS", "8 BARS", "16 BARS"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HitId {
    Tab(usize),
    Mode,
    Menu,
    /// The picture: tap to edit a step, drag to scroll.
    Plot,
    Play,
    Gen,
    Undo,
    Redo,
    Ab,
    Lane(usize),
    Style(usize),
    Len(usize),
    /// A QUICK slider: 0 density, 1 surprise.
    Slider(usize),
    /// A row of the settings sheet (0..12 on a page).
    Row(usize),
    Page,
    Presets,
    Export,
    Close,
}

#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub id: HitId,
}

impl Hit {
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
}

pub type R = (i32, i32, i32, i32);

pub const ROW_H: i32 = 48;
pub const ROWS_PER_PAGE: usize = 12;
const COL_X: [i32; 2] = [8, 364];
const COL_W: i32 = 348;
const ROW_Y0: i32 = 56;

/// The rectangle of sheet row `i` on its page, column-major: six down the left, six down the right.
pub fn row_rect(i: usize) -> R {
    let (col, r) = (i / 6, i % 6);
    (COL_X[col.min(1)], ROW_Y0 + r as i32 * ROW_H, COL_W, ROW_H)
}

pub fn tab_rect(i: usize) -> R {
    (8 + i as i32 * (TAB_W + TAB_GAP), 2, TAB_W, BAR_H)
}

pub const MODE: R = (528, 2, 88, BAR_H);
pub const MENU: R = (624, 2, 88, BAR_H);
pub const PLAY: R = (8, H - BAR_H, 92, BAR_H);
pub const GEN: R = (104, H - BAR_H, 148, BAR_H);
pub const UNDO: R = (256, H - BAR_H, 76, BAR_H);
pub const REDO: R = (336, H - BAR_H, 76, BAR_H);
pub const AB: R = (416, H - BAR_H, 64, BAR_H);
pub fn lane_rect(i: usize) -> R {
    (484 + i as i32 * 57, H - BAR_H, 55, BAR_H)
}
pub fn style_rect(i: usize) -> R {
    (8 + (i % 6) as i32 * 118, 172 + (i / 6) as i32 * 50, 114, 48)
}
pub fn len_rect(i: usize) -> R {
    (8 + i as i32 * 118, 274, 114, 48)
}
pub fn slider_rect(i: usize) -> R {
    (8 + i as i32 * 358, 326, 346, 48)
}

/// The plot's rectangle on screen for the mode.
pub fn plot_rect(quick: bool) -> R {
    if quick {
        (0, PY, W, 116)
    } else {
        (0, PY, W, H - BAR_H - PY)
    }
}

/// The touch targets on screen, first match wins. `menu`: the settings sheet is open (`rows`: how many rows this page has).
pub fn hits(quick: bool, menu: bool, rows: usize) -> Vec<Hit> {
    let mut v = Vec::new();
    let h = |r: R, id: HitId| Hit { x: r.0 as f32, y: r.1 as f32, w: r.2 as f32, h: r.3 as f32, id };
    if menu {
        for i in 0..rows.min(ROWS_PER_PAGE) {
            v.push(h(row_rect(i), HitId::Row(i)));
        }
        v.push(h((8, 372, 148, 52), HitId::Page));
        v.push(h((164, 372, 148, 52), HitId::Presets));
        v.push(h((320, 372, 148, 52), HitId::Export));
        v.push(h((564, 372, 148, 52), HitId::Close));
        return v;
    }
    for i in 0..6 {
        v.push(h(tab_rect(i), HitId::Tab(i)));
    }
    v.push(h(MODE, HitId::Mode));
    v.push(h(MENU, HitId::Menu));
    v.push(h(PLAY, HitId::Play));
    v.push(h(GEN, HitId::Gen));
    v.push(h(UNDO, HitId::Undo));
    v.push(h(REDO, HitId::Redo));
    v.push(h(AB, HitId::Ab));
    for i in 0..4 {
        v.push(h(lane_rect(i), HitId::Lane(i)));
    }
    if quick {
        for i in 0..12 {
            v.push(h(style_rect(i), HitId::Style(i)));
        }
        for i in 0..6 {
            v.push(h(len_rect(i), HitId::Len(i)));
        }
        for i in 0..2 {
            v.push(h(slider_rect(i), HitId::Slider(i)));
        }
    }
    v.push(h(plot_rect(quick), HitId::Plot));
    v
}

// ---------------------------------------------------------------------------------------------- bars

pub fn paint_top(c: &mut Canvas, view: usize, quick: bool, names: &[&str; 6]) {
    for i in 0..6 {
        let (x, y, w, _) = tab_rect(i);
        let on = i == view;
        pill(c, x, y + 2, w, 44, TAB_RGB[i], 1.0, on);
        label(c, names[i], x + w / 2, y + 16, Fnt::M, if on { INK } else { DIM }, 0);
    }
    pill(c, MODE.0, 4, MODE.2, 44, ACCENT, 1.0, false);
    label(c, if quick { "QUICK" } else { "ADVANCED" }, MODE.0 + 44, 18, Fnt::M, INK, 0);
    pill(c, MENU.0, 4, MENU.2, 44, ACCENT, 1.0, false);
    label(c, "MENU", MENU.0 + 44, 18, Fnt::M, INK, 0);
}

/// What the bottom bar shows.
pub struct Bottom {
    pub playing: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    pub b_side: bool,
    pub lane: usize,
    pub lock: [bool; 4],
    pub on: [bool; 4],
    pub status: String,
}

pub fn paint_bottom(c: &mut Canvas, b: &Bottom, lane_rgb: &[u32; 4]) {
    let btn = |c: &mut Canvas, r: R, text: &str, col: u32, on: bool, dim: bool| {
        pill(c, r.0 + 1, r.1 + 2, r.2 - 2, r.3 - 4, col, if dim { 0.4 } else { 1.0 }, on);
        label(c, text, r.0 + r.2 / 2, r.1 + 16, Fnt::M, if dim { DIM } else { INK }, 0);
    };
    btn(c, PLAY, if b.playing { "STOP" } else { "PLAY" }, LIVE, b.playing, false);
    btn(c, GEN, "GENERATE", ACCENT, false, false);
    btn(c, UNDO, "UNDO", COOL, false, !b.can_undo);
    btn(c, REDO, "REDO", COOL, false, !b.can_redo);
    btn(c, AB, if b.b_side { "B" } else { "A" }, 0xC59BFF, b.b_side, false);
    for i in 0..4 {
        let r = lane_rect(i);
        let name = ["LEAD", "BASS", "CHRD", "DRUM"][i];
        btn(c, r, name, lane_rgb[i], b.lane == i, !b.on[i]);
        if b.lock[i] {
            c.circle((r.0 + r.2 - 8) as f32, (r.1 + 8) as f32, 3.0, INK);
        }
    }
    if !b.status.is_empty() {
        label(c, &b.status, W / 2, H - BAR_H - 22, Fnt::M, ACCENT, 0);
    }
}

/// The QUICK panel: style chips, length chips and two sliders.
pub fn paint_quick(c: &mut Canvas, styles: &[&str; 12], style: usize, len_i: usize, dens: i32, surp: i32) {
    for i in 0..12 {
        let r = style_rect(i);
        pill(c, r.0, r.1, r.2, r.3, TAB_RGB[i % 6], 1.0, i == style);
        label(c, styles[i], r.0 + r.2 / 2, r.1 + 16, Fnt::M, if i == style { INK } else { DIM }, 0);
    }
    for i in 0..6 {
        let r = len_rect(i);
        let on = QUICK_LENS[i] == len_i;
        pill(c, r.0, r.1, r.2, r.3, COOL, 1.0, on);
        label(c, QUICK_LEN_NAMES[i], r.0 + r.2 / 2, r.1 + 16, Fnt::M, if on { INK } else { DIM }, 0);
    }
    for (i, (name, v)) in [("DENSITY", dens), ("SURPRISE", surp)].iter().enumerate() {
        let r = slider_rect(i);
        pill(c, r.0, r.1, r.2, r.3, ACCENT, 1.0, false);
        label(c, name, r.0 + 14, r.1 + 16, Fnt::M, INK, -1);
        let (tx, tw) = (r.0 + 110, r.2 - 130);
        c.rrect_a(tx, r.1 + 22, tw, 4, 2.0, 0x3A3328, 0.9);
        let fw = (tw as f32 * *v as f32 / 10.0) as i32;
        if fw > 3 {
            c.rrect_a(tx, r.1 + 22, fw, 4, 2.0, ACCENT, 0.9);
        }
        glow(c, (tx + fw) as f32, (r.1 + 24) as f32, 12.0, ACCENT, 0.4);
        c.circle((tx + fw) as f32, (r.1 + 24) as f32, 5.0, INK);
    }
}

/// The value 0 to 10 a tap at screen x gives a QUICK slider.
pub fn slider_value(i: usize, x: f32) -> i32 {
    let r = slider_rect(i);
    let (tx, tw) = ((r.0 + 110) as f32, (r.2 - 130) as f32);
    (((x - tx) / tw).clamp(0.0, 1.0) * 10.0).round() as i32
}

pub struct RowText {
    pub label: String,
    pub value: String,
    pub frac: f32,
}

pub fn paint_menu(c: &mut Canvas, title: &str, rows: &[RowText], focus: usize, page: usize, pages: usize, hint: &str) {
    c.rect(0, PY - 2, W, H - PY + 2, 0x000000);
    label(c, title, 360, 22, Fnt::L, INK, 0);
    for (i, row) in rows.iter().enumerate().take(ROWS_PER_PAGE) {
        let (x, y, w, h) = row_rect(i);
        let on = i == focus;
        if on {
            c.rrect_a(x, y + 2, w, h - 4, 12.0, ACCENT, 0.12);
            glow(c, (x + 14) as f32, (y + h / 2) as f32, 28.0, ACCENT, 0.30);
        }
        c.text(&row.label.to_uppercase(), x + 22, y + 7, Fnt::M, 1, if on { INK } else { DIM }, -1);
        c.text(&row.value, x + w - 16, y + 7, Fnt::M, 1, if on { INK } else { mix(DIM, INK, 0.55) }, 1);
        let (bx, bw) = (x + 22, w - 38);
        c.rrect_a(bx, y + h - 15, bw, 4, 2.0, 0x3A3328, 0.8);
        let fw = (bw as f32 * row.frac.clamp(0.0, 1.0)) as i32;
        if fw > 3 {
            c.rrect_a(bx, y + h - 15, fw, 4, 2.0, if on { ACCENT } else { 0x9A7236 }, 0.9);
            glow(c, (bx + fw) as f32, (y + h - 13) as f32, 9.0, ACCENT, if on { 0.4 } else { 0.12 });
        }
    }
    pill(c, 8, 374, 148, 48, ACCENT, 1.0, false);
    label(c, &format!("PAGE {}/{}", page + 1, pages), 8 + 74, 374 + 16, Fnt::M, INK, 0);
    pill(c, 164, 374, 148, 48, ACCENT, 1.0, false);
    label(c, "PRESETS", 164 + 74, 374 + 16, Fnt::M, INK, 0);
    pill(c, 320, 374, 148, 48, COOL, 1.0, false);
    label(c, "MIDI FILE", 320 + 74, 374 + 16, Fnt::M, INK, 0);
    pill(c, 564, 374, 148, 48, ACCENT, 1.0, true);
    label(c, "CLOSE", 564 + 74, 374 + 16, Fnt::M, INK, 0);
    if !hint.is_empty() {
        label(c, hint, 476, 350, Fnt::M, DIM, 0);
    }
}
