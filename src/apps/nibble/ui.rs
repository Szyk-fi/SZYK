//! Nibble's screen furniture: the four colour themes, the touch targets of every view, the top and bottom bars and the
//! settings sheet. The picture is 720 x 432 (it maps 1:1 under the shell's bottom bar); text is the 8 x 16 font or
//! larger (nothing under 14 px), every touch target is 48 px each way or more, the background is black and nothing is a
//! gradient fill: glows are layered translucent discs and rectangles.

use crate::apps::pedalboard::canvas::{mix, Canvas, Fnt};
pub use crate::apps::vantage::ui::{addp, fade, glow, label, paint_menu, pill, row_rect, soft_arc, soft_line, soft_ring, text_width, RowText, ROWS_PER_PAGE};

pub const W: i32 = 720;
pub const H: i32 = 432;
pub const PX: i32 = 0;
pub const PY: i32 = 52;
pub const PW: i32 = 720;
pub const PH: i32 = 332;
pub const BAR_H: i32 = 48;
pub const BG: u32 = 0x000000;

/// A colour theme: one colour for each generator (pulse, triangle, wave, noise), the accent, ink and dim text.
#[derive(Clone, Copy)]
pub struct Theme {
    pub name: &'static str,
    pub pal: [u32; 5],
    pub ink: u32,
    pub dim: u32,
    /// A very dark shade of the theme for panels.
    pub deep: u32,
}

pub const THEMES_RGB: [Theme; 4] = [
    // a four-shade phosphor green
    Theme { name: "GREEN", pal: [0x7CFF8C, 0x2FBF4F, 0xB5FFBE, 0x1F8F3A, 0x7CFF8C], ink: 0xD6FFD9, dim: 0x3F8F4F, deep: 0x0A2410 },
    // amber on black
    Theme { name: "AMBER", pal: [0xFFB000, 0xC77A00, 0xFFD97A, 0x8A5200, 0xFFB000], ink: 0xFFE6A0, dim: 0x9A6A1A, deep: 0x241400 },
    // a bright sprite palette: one hue for each generator
    Theme { name: "SPRITE", pal: [0xFF5A4F, 0x3FE0C5, 0x4FA3FF, 0xFFD23F, 0xFFD23F], ink: 0xFFF3DA, dim: 0x8C8A9E, deep: 0x16121E },
    // magenta, cyan, lime and white
    Theme { name: "NEON", pal: [0xFF2BD6, 0x2BF0FF, 0xB6FF2B, 0xFFFFFF, 0x2BF0FF], ink: 0xF4F0FF, dim: 0x7C6FA8, deep: 0x120A24 },
];

pub fn theme(i: i32) -> Theme {
    THEMES_RGB[(i.max(0) as usize).min(3)]
}

pub const TABS: [&str; 6] = ["STRIP", "PIXELS", "WAVE", "MACRO", "SPECTRUM", "SPRITE"];
pub const TAB_W: i32 = 86;
pub const TAB_STEP: i32 = 90;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HitId {
    Tab(usize),
    Theme,
    Menu,
    VoicePrev,
    VoiceNext,
    Keys,
    Look,
    Presets,
    Plot,
    // the settings sheet
    Row(usize),
    Page,
    SheetPresets,
    Release,
    Close,
    // the wave editor
    WaveGrid,
    WavePrev,
    WaveNext,
    WaveInvert,
    WaveSmooth,
    // the macro editor
    MacLine(usize),
    MacInstr,
    MacMode,
    MacGrid,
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

// the wave editor
pub const WG_X: i32 = 8;
pub const WG_Y: i32 = PY + 4;
pub const WG_CW: i32 = 18;
pub const WG_CH: i32 = 17;
// the macro editor
pub const MG_X: i32 = 120;
pub const MG_Y: i32 = PY + 4;
pub const MG_CW: i32 = 18;
pub const MG_RAIL: i32 = 28;
pub const MG_VH: i32 = 236;

/// The keys of the PIXELS view: (x, y, w, h) of key `i` of `n`. Twelve in a row, or sixteen drum pads in two rows.
pub fn key_rect(i: usize, drums: bool) -> (i32, i32, i32, i32) {
    if drums {
        let (r, c) = (i / 8, i % 8);
        (4 + c as i32 * 89, PY + PH - 100 + r as i32 * 50, 87, 48)
    } else {
        (4 + i as i32 * 60, PY + PH - 76, 56, 72)
    }
}

pub fn key_count(drums: bool) -> usize {
    if drums {
        16
    } else {
        12
    }
}

/// The touch targets on screen for a view. `menu`: the settings sheet is open (`rows`: how many rows this page has).
pub fn hits(view: usize, menu: bool, rows: usize) -> Vec<Hit> {
    let mut v = Vec::new();
    let h = |x: i32, y: i32, w: i32, hh: i32, id: HitId| Hit { x: x as f32, y: y as f32, w: w as f32, h: hh as f32, id };
    if menu {
        for i in 0..rows.min(ROWS_PER_PAGE) {
            let (x, y, w, hh) = row_rect(i);
            v.push(h(x, y, w, hh, HitId::Row(i)));
        }
        v.push(h(8, 372, 148, 52, HitId::Page));
        v.push(h(164, 372, 148, 52, HitId::SheetPresets));
        v.push(h(320, 372, 148, 52, HitId::Release));
        v.push(h(564, 372, 148, 52, HitId::Close));
        return v;
    }
    for i in 0..6 {
        v.push(h(8 + i as i32 * TAB_STEP, 2, TAB_W, BAR_H, HitId::Tab(i)));
    }
    v.push(h(552, 2, 80, BAR_H, HitId::Theme));
    v.push(h(640, 2, 72, BAR_H, HitId::Menu));
    let by = H - BAR_H;
    v.push(h(8, by, 56, BAR_H, HitId::VoicePrev));
    v.push(h(276, by, 56, BAR_H, HitId::VoiceNext));
    v.push(h(340, by, 112, BAR_H, HitId::Keys));
    v.push(h(460, by, 100, BAR_H, HitId::Look));
    v.push(h(568, by, 144, BAR_H, HitId::Presets));
    match view {
        2 => {
            v.push(h(WG_X, WG_Y, 32 * WG_CW, 16 * WG_CH, HitId::WaveGrid));
            v.push(h(596, PY + 4, 116, 48, HitId::WavePrev));
            v.push(h(596, PY + 56, 116, 48, HitId::WaveNext));
            v.push(h(596, PY + 108, 116, 48, HitId::WaveInvert));
            v.push(h(596, PY + 160, 116, 48, HitId::WaveSmooth));
        }
        3 => {
            for i in 0..4 {
                v.push(h(8, PY + 4 + i as i32 * 52, 104, 48, HitId::MacLine(i)));
            }
            v.push(h(8, PY + 212, 104, 48, HitId::MacInstr));
            v.push(h(8, PY + 264, 104, 48, HitId::MacMode));
            v.push(h(MG_X, MG_Y, 32 * MG_CW, MG_RAIL + MG_VH, HitId::MacGrid));
        }
        _ => v.push(h(PX, PY, PW, PH, HitId::Plot)),
    }
    v
}

/// The top bar: the six view tabs, the theme and MENU.
pub fn paint_top(c: &mut Canvas, th: &Theme, view: usize) {
    for i in 0..6 {
        let x = 8 + i as i32 * TAB_STEP;
        let on = i == view;
        let col = th.pal[i % 4];
        pill(c, x, 4, TAB_W, 44, col, 1.0, on);
        label(c, TABS[i], x + TAB_W / 2, 4 + 14, Fnt::M, if on { th.ink } else { th.dim }, 0);
    }
    pill(c, 552, 4, 80, 44, th.pal[4], 1.0, false);
    label(c, th.name, 552 + 40, 4 + 14, Fnt::M, th.ink, 0);
    pill(c, 640, 4, 72, 44, th.pal[4], 1.0, false);
    label(c, "MENU", 640 + 36, 4 + 14, Fnt::M, th.ink, 0);
}

/// What the bottom bar says.
pub struct Bottom<'a> {
    pub voice: &'a str,
    pub keys: &'a str,
    pub look: &'a str,
    pub status: &'a str,
}

pub fn paint_bottom(c: &mut Canvas, th: &Theme, b: &Bottom) {
    let y = H - BAR_H;
    pill(c, 8, y + 2, 56, 44, th.pal[0], 1.0, false);
    label(c, "<", 8 + 28, y + 16, Fnt::M, th.ink, 0);
    pill(c, 72, y + 2, 196, 44, th.pal[1], 1.0, false);
    let name = if b.status.is_empty() { b.voice } else { b.status };
    label(c, name, 72 + 98, y + 16, Fnt::M, th.ink, 0);
    pill(c, 276, y + 2, 56, 44, th.pal[0], 1.0, false);
    label(c, ">", 276 + 28, y + 16, Fnt::M, th.ink, 0);
    pill(c, 340, y + 2, 112, 44, th.pal[2], 1.0, false);
    label(c, b.keys, 340 + 56, y + 16, Fnt::M, th.ink, 0);
    pill(c, 460, y + 2, 100, 44, th.pal[3], 1.0, false);
    label(c, b.look, 460 + 50, y + 16, Fnt::M, th.ink, 0);
    pill(c, 568, y + 2, 144, 44, th.pal[4], 1.0, false);
    label(c, "PRESETS", 568 + 72, y + 16, Fnt::M, th.ink, 0);
}

/// A flat-fill block with a soft glow made of layered translucent rectangles (never a gradient).
pub fn block(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, rgb: u32, glow_a: f32) {
    if glow_a > 0.0 {
        for k in 1..=3 {
            let g = k * 3;
            c.rect_a(x - g, y - g, w + g * 2, h + g * 2, rgb, glow_a * 0.30 / k as f32);
        }
    }
    c.rect(x, y, w, h, rgb);
    // a lighter top-left edge reads as a lit pixel
    c.rect_a(x, y, w, 2, 0xFFFFFF, 0.28);
    c.rect_a(x, y, 2, h, 0xFFFFFF, 0.16);
    c.rect_a(x, y + h - 2, w, 2, 0x000000, 0.28);
}

/// The retro screen: flat translucent scan lines over the plot, and for CRT a darkened frame of nested outlines and a slow
/// bright band.
pub fn crt(c: &mut Canvas, mode: i32, t: f32) {
    if mode <= 0 {
        return;
    }
    let mut y = PY;
    while y < PY + PH {
        c.rect_a(PX, y, PW, 1, 0x000000, if mode == 1 { 0.28 } else { 0.38 });
        y += 3;
    }
    if mode >= 2 {
        for k in 0..7 {
            c.rect_a(PX + k * 2, PY, 2, PH, 0x000000, 0.20 - k as f32 * 0.025);
            c.rect_a(PX + PW - 2 - k * 2, PY, 2, PH, 0x000000, 0.20 - k as f32 * 0.025);
            c.rect_a(PX, PY + k * 2, PW, 2, 0x000000, 0.20 - k as f32 * 0.025);
            c.rect_a(PX, PY + PH - 2 - k * 2, PW, 2, 0x000000, 0.20 - k as f32 * 0.025);
        }
        let by = PY + ((t * 40.0) as i32).rem_euclid(PH + 40) - 20;
        for k in 0..6 {
            c.rect_a(PX, by + k * 3, PW, 3, 0xFFFFFF, 0.012 * (6 - k) as f32);
        }
    }
}
