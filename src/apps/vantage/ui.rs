//! Vantage's screen furniture: the painting helpers (soft light only, no hard edges, no gradient fills), the top bar
//! with the five view tabs, the bottom readouts, the settings sheet and every touch target.
//!
//! The picture is 720 x 432 pixels (it maps 1:1 under the shell's bottom bar). Text is the 8 x 16 font or larger,
//! so nothing is under 14 px; every touch target is at least 48 px each way. The background is black.

use crate::apps::pedalboard::canvas::{mix, text_w, Canvas, Fnt};
pub use crate::apps::tidepool::ui::{glow, soft_line, soft_ring};

pub const W: i32 = 720;
pub const H: i32 = 432;
/// The plot area between the bars.
pub const PX: i32 = 0;
pub const PY: i32 = 52;
pub const PW: i32 = 720;
pub const PH: i32 = 332;

pub const BG: u32 = 0x000000;
pub const INK: u32 = 0xE8F4EE;
pub const DIM: u32 = 0x7E958C;
/// The highlight this app is drawn with when the owner has chosen nothing else.
pub const NATIVE_ACCENT: u32 = 0x5CFFB0;
/// The highlight now: the app's own colour, the shared accent when apps follow it, else `NATIVE_ACCENT` (docs/THEME.md).
pub fn accent() -> u32 {
    crate::theme::accent_for("Vantage", NATIVE_ACCENT)
}
pub const WARN: u32 = 0xFFB454;
pub const BAD: u32 = 0xFF6B7A;

pub const TAB_W: i32 = 100;
pub const TAB_GAP: i32 = 4;
pub const BAR_H: i32 = 48;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HitId {
    Tab(usize),
    Mode,
    Menu,
    Hold,
    Plot,
    /// A row of the settings sheet (an index into the sheet's rows, 0 to 11 on a page).
    Row(usize),
    Page,
    Presets,
    Close,
    Release,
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

/// The rectangle of sheet row `i` on its page (0..12), column-major: six down the left, six down the right.
pub fn row_rect(i: usize) -> (i32, i32, i32, i32) {
    let (col, r) = (i / 6, i % 6);
    (COL_X[col.min(1)], ROW_Y0 + r as i32 * ROW_H, COL_W, ROW_H)
}

/// The touch targets on screen. `menu`: the settings sheet is open (`rows`: how many of its rows this page has).
pub fn hits(menu: bool, rows: usize) -> Vec<Hit> {
    let mut v = Vec::new();
    let h = |x: i32, y: i32, w: i32, hh: i32, id: HitId| Hit { x: x as f32, y: y as f32, w: w as f32, h: hh as f32, id };
    if menu {
        for i in 0..rows.min(ROWS_PER_PAGE) {
            let (x, y, w, hh) = row_rect(i);
            v.push(h(x, y, w, hh, HitId::Row(i)));
        }
        v.push(h(8, 372, 148, 52, HitId::Page));
        v.push(h(164, 372, 148, 52, HitId::Presets));
        v.push(h(320, 372, 148, 52, HitId::Release));
        v.push(h(564, 372, 148, 52, HitId::Close));
        return v;
    }
    for i in 0..5 {
        v.push(h(8 + i as i32 * (TAB_W + TAB_GAP), 2, TAB_W, BAR_H, HitId::Tab(i)));
    }
    v.push(h(528, 2, 88, BAR_H, HitId::Mode));
    v.push(h(624, 2, 88, BAR_H, HitId::Menu));
    v.push(h(608, H - BAR_H, 104, BAR_H, HitId::Hold));
    v.push(h(PX, PY, PW, PH, HitId::Plot));
    v
}

// ---------------------------------------------------------------------------------------------- soft light helpers

#[inline]
pub fn addp(c: &mut Canvas, x: i32, y: i32, rgb: u32, a: f32) {
    if x < 0 || y < 0 || x >= c.w || y >= c.h || a <= 0.0 {
        return;
    }
    let i = ((y * c.w + x) * 4) as usize;
    let a = a.min(1.0);
    c.px[i] = (c.px[i] as f32 + ((rgb >> 16) & 255) as f32 * a).min(255.0) as u8;
    c.px[i + 1] = (c.px[i + 1] as f32 + ((rgb >> 8) & 255) as f32 * a).min(255.0) as u8;
    c.px[i + 2] = (c.px[i + 2] as f32 + (rgb & 255) as f32 * a).min(255.0) as u8;
}

/// Darkens the whole canvas by `k256`/256 (a phosphor's fade). RGB only; alpha stays opaque.
pub fn fade(c: &mut Canvas, k256: u32) {
    for p in c.px.chunks_exact_mut(4) {
        p[0] = ((p[0] as u32 * k256) >> 8) as u8;
        p[1] = ((p[1] as u32 * k256) >> 8) as u8;
        p[2] = ((p[2] as u32 * k256) >> 8) as u8;
    }
}

/// Adds `src` onto `dst` with its top-left at (ox, oy), light on light.
pub fn add_layer(dst: &mut Canvas, src: &Canvas, ox: i32, oy: i32) {
    for y in 0..src.h {
        let dy = y + oy;
        if dy < 0 || dy >= dst.h {
            continue;
        }
        for x in 0..src.w {
            let dx = x + ox;
            if dx < 0 || dx >= dst.w {
                continue;
            }
            let (si, di) = (((y * src.w + x) * 4) as usize, ((dy * dst.w + dx) * 4) as usize);
            for k in 0..3 {
                let v = dst.px[di + k] as u32 + src.px[si + k] as u32;
                dst.px[di + k] = v.min(255) as u8;
            }
        }
    }
}

/// A soft arc of radius `r` from angle `a0` to `a1` (radians, 0 = up, clockwise), half-width `w`.
pub fn soft_arc(c: &mut Canvas, cx: f32, cy: f32, r: f32, a0: f32, a1: f32, w: f32, rgb: u32, a: f32) {
    let steps = (((a1 - a0).abs() * r) / 3.0).ceil().max(1.0) as i32;
    let mut prev = (cx + r * a0.sin(), cy - r * a0.cos());
    for k in 1..=steps {
        let t = a0 + (a1 - a0) * k as f32 / steps as f32;
        let p = (cx + r * t.sin(), cy - r * t.cos());
        soft_line(c, prev.0, prev.1, p.0, p.1, w, rgb, a);
        prev = p;
    }
}

/// A soft pill (a rounded bar made of translucent layers, no hard edge): the buttons' look.
pub fn pill(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, rgb: u32, a: f32, on: bool) {
    let r = (h as f32 / 2.0).min(22.0);
    c.rrect_a(x, y, w, h, r, rgb, a * if on { 0.30 } else { 0.10 });
    if on {
        c.rrect_line(x, y, w, h, r, 1.4, mix(0x000000, rgb, 0.8));
        glow(c, (x + w / 2) as f32, (y + h / 2) as f32, w as f32 * 0.55, rgb, 0.10);
    } else {
        c.rrect_line(x, y, w, h, r, 1.0, mix(0x000000, rgb, 0.28));
    }
}

/// Text with a dark halo so it reads over any light.
pub fn label(c: &mut Canvas, s: &str, x: i32, y: i32, f: Fnt, rgb: u32, align: i8) {
    c.text_halo(s, x, y, f, 1, rgb, 0x000000, align);
}

pub fn text_width(s: &str, f: Fnt) -> i32 {
    text_w(s, f, 1)
}

// ---------------------------------------------------------------------------------------------- the data the bars need

/// One sheet row as the screen shows it.
pub struct RowText {
    pub label: String,
    pub value: String,
    pub frac: f32,
}

/// What the bars say about the player and the sound.
pub struct Bars<'a> {
    pub view: usize,
    pub mode: &'a str,
    pub hold: bool,
    pub latched: bool,
    pub armed: bool,
    pub stale: bool,
    pub present: [bool; 2],
    /// Range readout per hand, 0..1 where 0 is touching the sensor.
    pub range: [f32; 2],
    pub note: [String; 2],
    pub pitch_hand: usize,
    pub scale: &'a str,
    pub root: &'a str,
    pub voice: &'a str,
    pub touch_hand: [bool; 2],
}

pub const TAB_NAMES: [&str; 5] = ["LIDAR", "CLOUD", "TERRAIN", "AURORA", "RINGS"];
pub const TAB_RGB: [u32; 5] = [0x5CFF9A, 0x6AC8FF, 0xFFB86B, 0xB58CFF, 0xFF7FC6];

pub fn paint_top(c: &mut Canvas, b: &Bars, t: f32) {
    for i in 0..5 {
        let x = 8 + i as i32 * (TAB_W + TAB_GAP);
        let on = i == b.view;
        pill(c, x, 4, TAB_W, 44, TAB_RGB[i], 1.0, on);
        label(c, TAB_NAMES[i], x + TAB_W / 2, 4 + 14, Fnt::M, if on { INK } else { DIM }, 0);
    }
    pill(c, 528, 4, 88, 44, accent(), 1.0, false);
    label(c, b.mode, 528 + 44, 4 + 14, Fnt::M, INK, 0);
    pill(c, 624, 4, 88, 44, accent(), 1.0, false);
    label(c, "MENU", 624 + 44, 4 + 14, Fnt::M, INK, 0);
    let _ = t;
}

pub fn paint_bottom(c: &mut Canvas, b: &Bars, t: f32) {
    let y = H - BAR_H + 15;
    for h in 0..2 {
        let x = 10 + h as i32 * 216;
        let name = if h == 0 { "L" } else { "R" };
        let pitch = h == b.pitch_hand;
        let lit = b.present[h];
        let col = if lit { INK } else { DIM };
        // a small lamp: the sensor's LED
        let lamp = if lit { accent() } else { 0x2A3A33 };
        glow(c, (x + 8) as f32, (y + 8) as f32, if lit { 14.0 } else { 8.0 }, lamp, if lit { 0.7 } else { 0.25 });
        label(c, name, x + 22, y, Fnt::M, if pitch { accent() } else { col }, -1);
        let txt = if lit { format!("{:>3}% {}", (b.range[h] * 100.0).round() as i32, b.note[h]) } else if b.touch_hand[h] { "TOUCH".to_string() } else { "NO RETURN".to_string() };
        label(c, &txt, x + 44, y, Fnt::M, col, -1);
    }
    let sc = format!("{} {}", b.root, b.scale);
    let sc = if sc.len() > 17 { sc[..17].to_string() } else { sc };
    label(c, &sc, 452, y, Fnt::M, DIM, -1);
    pill(c, 608, H - BAR_H + 2, 104, 44, WARN, 1.0, b.hold);
    let hl = if b.latched { "HELD" } else if b.hold { "LATCH" } else { "HOLD" };
    label(c, hl, 608 + 52, H - BAR_H + 16, Fnt::M, if b.hold { INK } else { DIM }, 0);
    if !b.armed {
        let pulse = 0.6 + 0.4 * (t * 3.0).sin();
        label(c, "DISARMED", 360, 62, Fnt::M, mix(0x401018, BAD, pulse), 0);
    } else if b.stale {
        label(c, "SIGNAL LOST", 360, 62, Fnt::M, BAD, 0);
    }
}

/// The settings sheet over the whole plot: twelve rows a page in two columns of six, a page chip, PRESETS, a button that lets
/// go of a latch, and CLOSE.
pub fn paint_menu(c: &mut Canvas, rows: &[RowText], focus: usize, page: usize, pages: usize, hint: &str) {
    c.rect(0, PY - 2, W, H - PY + 2, 0x000000);
    label(c, "SETTINGS", 360, 22, Fnt::L, INK, 0);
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
        c.rrect_a(bx, y + h - 15, bw, 4, 2.0, 0x24372F, 0.8);
        let fw = (bw as f32 * row.frac.clamp(0.0, 1.0)) as i32;
        if fw > 3 {
            c.rrect_a(bx, y + h - 15, fw, 4, 2.0, if on { accent() } else { 0x3F8F70 }, 0.9);
            glow(c, (bx + fw) as f32, (y + h - 13) as f32, 9.0, accent(), if on { 0.4 } else { 0.12 });
        }
    }
    pill(c, 8, 374, 148, 48, accent(), 1.0, false);
    label(c, &format!("PAGE {}/{}", page + 1, pages), 8 + 74, 374 + 16, Fnt::M, INK, 0);
    pill(c, 164, 374, 148, 48, accent(), 1.0, false);
    label(c, "PRESETS", 164 + 74, 374 + 16, Fnt::M, INK, 0);
    pill(c, 320, 374, 148, 48, WARN, 1.0, false);
    label(c, "RELEASE", 320 + 74, 374 + 16, Fnt::M, INK, 0);
    pill(c, 564, 374, 148, 48, accent(), 1.0, true);
    label(c, "CLOSE", 564 + 74, 374 + 16, Fnt::M, INK, 0);
    if !hint.is_empty() {
        label(c, hint, 476, 350, Fnt::M, DIM, 0);
    }
}
