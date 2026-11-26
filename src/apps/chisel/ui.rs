//! Chisel's screen furniture: the top bar with the six view tabs, the bottom bar with the honest caption and the transport,
//! the simulator's stage panel, the settings sheet and every touch target.
//!
//! The picture is 720 x 432 pixels (it maps 1:1 under the shell's bottom bar). Text is the 8 x 16 font, so nothing is under
//! 14 px; every touch target is at least 48 px each way. Black background, flat fills and soft light only.

use crate::apps::pedalboard::canvas::{mix, Canvas, Fnt};
pub use crate::apps::vantage::ui::{add_layer, addp, fade, glow, label, pill, soft_arc, soft_line, soft_ring, text_width};

pub const W: i32 = 720;
pub const H: i32 = 432;
pub const PY: i32 = 52;
pub const BAR_H: i32 = 48;
/// The stage panel (simulator only) sits on the right of the plot.
pub const STAGE_X: i32 = 512;

pub const BG: u32 = 0x000000;
pub const INK: u32 = 0xF2EEE6;
pub const DIM: u32 = 0x8E897E;
/// The highlight this app is drawn with when the owner has chosen nothing else.
pub const NATIVE_ACCENT: u32 = 0xFFB347;
/// The highlight now: the app's own colour, the shared accent when apps follow it, else `NATIVE_ACCENT` (docs/THEME.md).
pub fn accent() -> u32 {
    crate::theme::accent_for("Chisel", NATIVE_ACCENT)
}
pub const COOL: u32 = 0x6CC4FF;
/// The colour of everything that is model, not sensor: unmistakable on purpose.
pub const MODEL: u32 = 0xFF4FA3;
pub const LIVE: u32 = 0x5CFFB0;
pub const WARN: u32 = 0xFFD24A;
pub const BAD: u32 = 0xFF6B7A;

pub const TAB_W: i32 = 82;
pub const TAB_GAP: i32 = 4;
pub const TAB_RGB: [u32; 6] = [0xFFB347, 0x6CC4FF, 0xC59BFF, 0x7CE38B, 0xFF8FB8, 0xFFE06B];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HitId {
    Tab(usize),
    Map,
    Menu,
    /// The picture: drag to turn the 3D views.
    Plot,
    Obj(usize),
    Pos,
    Height,
    Tilt,
    Open,
    Auto,
    Flat,
    StageToggle,
    Freeze,
    Rec,
    Loop,
    ClearScan,
    /// A row of the settings sheet (0..12 on a page).
    Row(usize),
    Page,
    Presets,
    ClearTake,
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

pub const ROW_H: i32 = 48;
pub const ROWS_PER_PAGE: usize = 12;
const COL_X: [i32; 2] = [8, 364];
const COL_W: i32 = 348;
const ROW_Y0: i32 = 56;

/// The rectangle of sheet row `i` on its page, column-major: six down the left, six down the right.
pub fn row_rect(i: usize) -> (i32, i32, i32, i32) {
    let (col, r) = (i / 6, i % 6);
    (COL_X[col.min(1)], ROW_Y0 + r as i32 * ROW_H, COL_W, ROW_H)
}

pub fn tab_rect(i: usize) -> (i32, i32, i32, i32) {
    (8 + i as i32 * (TAB_W + TAB_GAP), 2, TAB_W, BAR_H)
}

/// The stage panel's rectangles (x, y, w, h).
pub mod stage {
    pub fn obj(i: usize) -> (i32, i32, i32, i32) {
        (514 + i as i32 * 50, 56, 48, 48)
    }
    pub const POS: (i32, i32, i32, i32) = (516, 108, 124, 100);
    pub const HEIGHT: (i32, i32, i32, i32) = (646, 108, 66, 100);
    pub const TILT: (i32, i32, i32, i32) = (516, 212, 124, 84);
    pub const OPEN: (i32, i32, i32, i32) = (646, 212, 66, 84);
    pub const AUTO: (i32, i32, i32, i32) = (516, 300, 96, 48);
    pub const FLAT: (i32, i32, i32, i32) = (616, 300, 96, 48);
}

/// The chip that shows or hides the stage panel.
pub fn toggle_rect(stage_on: bool) -> (i32, i32, i32, i32) {
    if stage_on {
        (452, PY + 4, 56, 48)
    } else {
        (656, PY + 4, 56, 48)
    }
}

pub const FREEZE: (i32, i32, i32, i32) = (452, H - BAR_H, 84, BAR_H);
pub const REC: (i32, i32, i32, i32) = (540, H - BAR_H, 76, BAR_H);
pub const LOOP: (i32, i32, i32, i32) = (620, H - BAR_H, 92, BAR_H);
pub const CLEAR_SCAN: (i32, i32, i32, i32) = (8, H - BAR_H - 52, 96, 48);

/// The touch targets on screen, first match wins. `menu`: the settings sheet is open (`rows`: how many rows this page has).
pub fn hits(menu: bool, stage_on: bool, scan_view: bool, rows: usize) -> Vec<Hit> {
    let mut v = Vec::new();
    let h = |r: (i32, i32, i32, i32), id: HitId| Hit { x: r.0 as f32, y: r.1 as f32, w: r.2 as f32, h: r.3 as f32, id };
    if menu {
        for i in 0..rows.min(ROWS_PER_PAGE) {
            v.push(h(row_rect(i), HitId::Row(i)));
        }
        v.push(h((8, 372, 148, 52), HitId::Page));
        v.push(h((164, 372, 148, 52), HitId::Presets));
        v.push(h((320, 372, 148, 52), HitId::ClearTake));
        v.push(h((564, 372, 148, 52), HitId::Close));
        return v;
    }
    for i in 0..6 {
        v.push(h(tab_rect(i), HitId::Tab(i)));
    }
    v.push(h((528, 2, 88, BAR_H), HitId::Map));
    v.push(h((624, 2, 88, BAR_H), HitId::Menu));
    v.push(h(FREEZE, HitId::Freeze));
    v.push(h(REC, HitId::Rec));
    v.push(h(LOOP, HitId::Loop));
    v.push(h(toggle_rect(stage_on), HitId::StageToggle));
    if stage_on {
        for i in 0..4 {
            v.push(h(stage::obj(i), HitId::Obj(i)));
        }
        v.push(h(stage::POS, HitId::Pos));
        v.push(h(stage::HEIGHT, HitId::Height));
        v.push(h(stage::TILT, HitId::Tilt));
        v.push(h(stage::OPEN, HitId::Open));
        v.push(h(stage::AUTO, HitId::Auto));
        v.push(h(stage::FLAT, HitId::Flat));
    }
    if scan_view {
        v.push(h(CLEAR_SCAN, HitId::ClearScan));
    }
    let vw = if stage_on { STAGE_X } else { W };
    v.push(Hit { x: 0.0, y: PY as f32, w: vw as f32, h: (H - BAR_H - PY) as f32, id: HitId::Plot });
    v
}

// ---------------------------------------------------------------------------------------------- bars

/// What the bars say.
pub struct Bars<'a> {
    pub view: usize,
    pub map: &'a str,
    pub stage_on: bool,
    pub model: bool,
    pub frozen: bool,
    pub recording: bool,
    pub looping: bool,
    pub has_take: bool,
    pub armed: bool,
    pub stale: bool,
    pub caption: String,
    pub hud: [String; 3],
    pub sensors: [bool; 2],
}

pub fn paint_top(c: &mut Canvas, b: &Bars, view_names: &[&str; 6]) {
    for i in 0..6 {
        let (x, y, w, _) = tab_rect(i);
        let on = i == b.view;
        pill(c, x, y + 2, w, 44, TAB_RGB[i], 1.0, on);
        label(c, view_names[i], x + w / 2, y + 16, Fnt::M, if on { INK } else { DIM }, 0);
    }
    pill(c, 528, 4, 88, 44, accent(), 1.0, false);
    label(c, b.map, 528 + 44, 4 + 14, Fnt::M, INK, 0);
    pill(c, 624, 4, 88, 44, accent(), 1.0, false);
    label(c, "MENU", 624 + 44, 4 + 14, Fnt::M, INK, 0);
}

/// The tag that says where the numbers come from. Model data must never be mistaken for sensor data.
pub fn paint_tag(c: &mut Canvas, model: bool, t: f32) {
    let (txt, col) = if model { ("SIMULATED SENSOR MODEL", MODEL) } else { ("LIVE SENSORS", LIVE) };
    let w = text_width(txt, Fnt::M) + 20;
    let pulse = 0.75 + 0.25 * (t * 2.2).sin();
    c.rrect_a(8, PY + 6, w, 26, 13.0, col, 0.16);
    c.rrect_line(8, PY + 6, w, 26, 13.0, 1.4, mix(0x000000, col, 0.9 * pulse));
    label(c, txt, 18, PY + 11, Fnt::M, col, -1);
}

pub fn paint_bottom(c: &mut Canvas, b: &Bars, t: f32) {
    let y = H - BAR_H;
    let (tag, col) = if b.model { ("SIMULATED SENSOR MODEL", MODEL) } else { ("LIVE SENSORS", LIVE) };
    label(c, tag, 10, y + 5, Fnt::M, col, -1);
    for s in 0..2 {
        let x = 10 + text_width(tag, Fnt::M) + 14 + s as i32 * 24;
        let on = b.sensors[s];
        glow(c, (x + 6) as f32, (y + 13) as f32, if on { 13.0 } else { 7.0 }, if on { accent() } else { 0x40382A }, if on { 0.7 } else { 0.3 });
    }
    label(c, &b.caption, 10, y + 27, Fnt::M, DIM, -1);
    pill(c, FREEZE.0, FREEZE.1 + 2, FREEZE.2, 44, COOL, 1.0, b.frozen);
    label(c, "FREEZE", FREEZE.0 + FREEZE.2 / 2, FREEZE.1 + 16, Fnt::M, if b.frozen { INK } else { DIM }, 0);
    pill(c, REC.0, REC.1 + 2, REC.2, 44, BAD, 1.0, b.recording);
    label(c, if b.recording { "STOP" } else { "REC" }, REC.0 + REC.2 / 2, REC.1 + 16, Fnt::M, if b.recording { INK } else { DIM }, 0);
    pill(c, LOOP.0, LOOP.1 + 2, LOOP.2, 44, LIVE, 1.0, b.looping);
    label(c, "LOOP", LOOP.0 + LOOP.2 / 2, LOOP.1 + 16, Fnt::M, if b.looping { INK } else if b.has_take { mix(DIM, INK, 0.5) } else { 0x5A564E }, 0);
    if !b.armed {
        let pulse = 0.6 + 0.4 * (t * 3.0).sin();
        label(c, "DISARMED", 360, PY + 10, Fnt::M, mix(0x401018, BAD, pulse), 0);
    } else if b.stale {
        label(c, "SIGNAL LOST", 360, PY + 10, Fnt::M, BAD, 0);
    }
}

/// The readout in the corner of the picture.
pub fn paint_hud(c: &mut Canvas, b: &Bars) {
    let mut y = PY + 38;
    for l in b.hud.iter() {
        if !l.is_empty() {
            label(c, l, 12, y, Fnt::M, INK, -1);
        }
        y += 18;
    }
}

/// The chip that hides or shows the stage panel.
pub fn paint_toggle(c: &mut Canvas, stage_on: bool) {
    let (x, y, w, _) = toggle_rect(stage_on);
    pill(c, x, y + 2, w, 44, MODEL, 1.0, false);
    label(c, if stage_on { "HIDE" } else { "STAGE" }, x + w / 2, y + 16, Fnt::M, INK, 0);
}

// ---------------------------------------------------------------------------------------------- the stage panel

/// What the stage panel shows of the virtual scene.
pub struct StageView {
    pub shape: usize,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub roll: f32,
    pub pitch: f32,
    pub open: f32,
    pub auto: bool,
}

pub fn paint_stage(c: &mut Canvas, s: &StageView, shapes: &[&str; 4], t: f32) {
    c.rect(STAGE_X, PY, W - STAGE_X, H - BAR_H - PY, 0x07060A);
    c.rect(STAGE_X, PY, 1, H - BAR_H - PY, mix(0x000000, MODEL, 0.35));
    for i in 0..4 {
        let (x, y, w, _) = stage::obj(i);
        pill(c, x, y, w, 48, MODEL, 1.0, i == s.shape);
        label(c, shapes[i], x + w / 2, y + 16, Fnt::M, if i == s.shape { INK } else { DIM }, 0);
    }
    // position: a top view with the two sensors at the bottom
    let (px, py, pw, ph) = stage::POS;
    c.rrect_a(px, py, pw, ph, 10.0, MODEL, 0.08);
    c.rrect_line(px, py, pw, ph, 10.0, 1.0, mix(0x000000, MODEL, 0.4));
    label(c, "POSITION", px + 8, py + 4, Fnt::M, DIM, -1);
    let to_px = |x: f32, y: f32| (px as f32 + pw as f32 * (x + 24.0) / 48.0, py as f32 + ph as f32 * (15.0 - y) / 30.0);
    for sx in [-8.0f32, 8.0] {
        let (qx, qy) = to_px(sx, 0.0);
        glow(c, qx, qy, 9.0, accent(), 0.7);
    }
    let (qx, qy) = to_px(s.x, s.y);
    glow(c, qx, qy, 15.0, MODEL, 0.8);
    c.circle_a(qx, qy, 4.0, INK, 0.95);
    // height: up is higher above the device
    let (hx, hy, hw, hh) = stage::HEIGHT;
    c.rrect_a(hx, hy, hw, hh, 10.0, MODEL, 0.08);
    c.rrect_line(hx, hy, hw, hh, 10.0, 1.0, mix(0x000000, MODEL, 0.4));
    label(c, "HEIGHT", hx + hw / 2, hy + 4, Fnt::M, DIM, 0);
    let fy = hy as f32 + 24.0 + (hh as f32 - 30.0) * (1.0 - ((s.z - 4.0) / 66.0).clamp(0.0, 1.0));
    c.rrect_a(hx + 10, fy as i32 - 3, hw - 20, 6, 3.0, MODEL, 0.9);
    label(c, &format!("{:.0}CM", s.z), hx + hw / 2, hy + hh - 20, Fnt::M, INK, 0);
    // tilt
    let (tx, ty, tw, th) = stage::TILT;
    c.rrect_a(tx, ty, tw, th, 10.0, MODEL, 0.08);
    c.rrect_line(tx, ty, tw, th, 10.0, 1.0, mix(0x000000, MODEL, 0.4));
    label(c, "TILT", tx + 8, ty + 4, Fnt::M, DIM, -1);
    let (cx, cy) = (tx as f32 + tw as f32 / 2.0, ty as f32 + th as f32 / 2.0 + 6.0);
    soft_line(c, cx - 22.0, cy, cx + 22.0, cy, 1.0, DIM, 0.4);
    soft_line(c, cx, cy - 18.0, cx, cy + 18.0, 1.0, DIM, 0.4);
    let (kx, ky) = (cx + (s.roll / 0.7).clamp(-1.0, 1.0) * 44.0, cy - (s.pitch / 0.7).clamp(-1.0, 1.0) * 24.0);
    glow(c, kx, ky, 13.0, MODEL, 0.8);
    c.circle_a(kx, ky, 4.0, INK, 0.95);
    // open
    let (ox, oy, ow, oh) = stage::OPEN;
    c.rrect_a(ox, oy, ow, oh, 10.0, MODEL, 0.08);
    c.rrect_line(ox, oy, ow, oh, 10.0, 1.0, mix(0x000000, MODEL, 0.4));
    label(c, "OPEN", ox + ow / 2, oy + 4, Fnt::M, DIM, 0);
    let fy = oy as f32 + 24.0 + (oh as f32 - 30.0) * (1.0 - s.open.clamp(0.0, 1.0));
    c.rrect_a(ox + 10, fy as i32 - 3, ow - 20, 6, 3.0, MODEL, 0.9);
    let (ax, ay, aw, _) = stage::AUTO;
    pill(c, ax, ay, aw, 48, MODEL, 1.0, s.auto);
    label(c, "AUTO", ax + aw / 2, ay + 16, Fnt::M, if s.auto { INK } else { DIM }, 0);
    let (fx, fy2, fw, _) = stage::FLAT;
    pill(c, fx, fy2, fw, 48, MODEL, 1.0, false);
    label(c, "FLAT", fx + fw / 2, fy2 + 16, Fnt::M, INK, 0);
    let pulse = 0.7 + 0.3 * (t * 2.2).sin();
    label(c, "SIMULATED SENSOR MODEL", STAGE_X + 104, 358, Fnt::M, mix(0x000000, MODEL, pulse), 0);
}

// ---------------------------------------------------------------------------------------------- the settings sheet

/// One sheet row as the screen shows it.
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
            c.rrect_a(x, y + 2, w, h - 4, 12.0, accent(), 0.12);
            glow(c, (x + 14) as f32, (y + h / 2) as f32, 28.0, accent(), 0.30);
        }
        c.text(&row.label.to_uppercase(), x + 22, y + 7, Fnt::M, 1, if on { INK } else { DIM }, -1);
        c.text(&row.value, x + w - 16, y + 7, Fnt::M, 1, if on { INK } else { mix(DIM, INK, 0.55) }, 1);
        let (bx, bw) = (x + 22, w - 38);
        c.rrect_a(bx, y + h - 15, bw, 4, 2.0, 0x3A3328, 0.8);
        let fw = (bw as f32 * row.frac.clamp(0.0, 1.0)) as i32;
        if fw > 3 {
            c.rrect_a(bx, y + h - 15, fw, 4, 2.0, if on { accent() } else { 0x9A7236 }, 0.9);
            glow(c, (bx + fw) as f32, (y + h - 13) as f32, 9.0, accent(), if on { 0.4 } else { 0.12 });
        }
    }
    pill(c, 8, 374, 148, 48, accent(), 1.0, false);
    label(c, &format!("PAGE {}/{}", page + 1, pages), 8 + 74, 374 + 16, Fnt::M, INK, 0);
    pill(c, 164, 374, 148, 48, accent(), 1.0, false);
    label(c, "PRESETS", 164 + 74, 374 + 16, Fnt::M, INK, 0);
    pill(c, 320, 374, 148, 48, BAD, 1.0, false);
    label(c, "CLEAR TAKE", 320 + 74, 374 + 16, Fnt::M, INK, 0);
    pill(c, 564, 374, 148, 48, accent(), 1.0, true);
    label(c, "CLOSE", 564 + 74, 374 + 16, Fnt::M, INK, 0);
    if !hint.is_empty() {
        label(c, hint, 476, 350, Fnt::M, DIM, 0);
    }
}
