//! Phrase's screen furniture: the top bar (wordmark, what just happened, QUICK / ADVANCED, the transport, MENU), the
//! rail of six view names, the bottom bar (GENERATE, UNDO, REDO, A / B and the four lanes), the QUICK panel (styles,
//! lengths, density and surprise), the settings sheet and every touch target.
//!
//! The picture is 800 x 432 (the whole width, 1:1, above the shell's bottom bar), in the plain look Phrase shares with
//! Encore and Chipset (`crate::ui_kit`): a black ground, warm ink, flat dark tiles and hairlines, Barlow and Barlow
//! Condensed in three sizes (14, 24, 46). One accent (a mint green) marks the playhead and the thing in focus; the
//! four lanes have the four lane colours wherever their notes are drawn. Every touch target is 48 px each way or more.

use crate::apps::pedalboard::canvas::Canvas;
pub use crate::apps::vantage::ui::add_layer;
pub use crate::ui_kit::{clip, halo, segments, sheet_row as row_rect, steps, text, tile, trace, width, Face, BG, DIM, H, INK, LINE, LINE2, OFF, ROWS_PER_PAGE, SHEET_H, SHEET_W, SHEET_X, SHEET_Y, SOFT, TICK, TILE, W};

/// The plot: right of the rail, between the top and bottom bars.
pub const PX: i32 = 148;
pub const PY: i32 = 56;
pub const PW: i32 = 628;
pub const PH: i32 = 312;
/// The plot's height above the QUICK panel.
pub const PH_QUICK: i32 = 104;
pub const BAR_Y: i32 = 380;
pub const BAR_H: i32 = 52;

/// The highlight this app is drawn with when the owner has chosen nothing else.
pub const NATIVE_ACCENT: u32 = 0x7FE0C0;
/// The highlight now: the app's own colour, the shared accent when apps follow it, else `NATIVE_ACCENT` (docs/THEME.md).
pub fn accent() -> u32 {
    crate::theme::accent_for("Phrase", NATIVE_ACCENT)
}
/// Lead, bass, chords, drums: the lane colours (LEAD, BASS, KEYS and KIT of the shared look).
pub const LANE_RGB: [u32; 4] = [0xE9B44C, 0x4FB6D9, 0xA58BE8, 0xE8705F];
pub const LANE_WORDS: [&str; 4] = ["LEAD", "BASS", "CHORDS", "DRUMS"];

/// The lengths the QUICK control chooses (indices into `LEN_NAMES`) and their labels.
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

/// A view's name on the rail.
pub fn tab_rect(i: usize) -> R {
    (16, PY + i as i32 * 52, 116, 52)
}

pub const MODE: R = (444, 0, 206, 48);
pub const PLAY: R = (662, 0, 56, 48);
pub const MENU: R = (722, 0, 78, 48);
pub const GEN: R = (24, BAR_Y, 110, BAR_H);
pub const UNDO: R = (134, BAR_Y, 70, BAR_H);
pub const REDO: R = (204, BAR_Y, 70, BAR_H);
pub const AB: R = (284, BAR_Y, 96, BAR_H);
pub const LANE_W: i32 = 96;
pub fn lane_rect(i: usize) -> R {
    (392 + i as i32 * LANE_W, BAR_Y, LANE_W, BAR_H)
}
pub fn style_rect(i: usize) -> R {
    (PX + (i % 6) as i32 * PW / 6, 168 + (i / 6) as i32 * 52, 100, 48)
}
pub fn len_rect(i: usize) -> R {
    (PX + i as i32 * PW / 6, 274, PW / 6, 48)
}
pub fn slider_rect(i: usize) -> R {
    (PX + i as i32 * 326, 326, 302, 48)
}

/// The plot's rectangle on screen for the mode.
pub fn plot_rect(quick: bool) -> R {
    (PX, PY, PW, if quick { PH_QUICK } else { PH })
}

/// The touch targets on screen, first match wins. `menu`: the settings sheet is open (`rows`: how many rows this page has).
pub fn hits(quick: bool, menu: bool, rows: usize) -> Vec<Hit> {
    let mut v = Vec::new();
    let h = |r: R, id: HitId| Hit { x: r.0 as f32, y: r.1 as f32, w: r.2 as f32, h: r.3 as f32, id };
    if menu {
        for i in 0..rows.min(ROWS_PER_PAGE) {
            v.push(h(row_rect(i), HitId::Row(i)));
        }
        for (k, id) in [HitId::Page, HitId::Presets, HitId::Export, HitId::Close].into_iter().enumerate() {
            v.push(h((SHEET_X[k], SHEET_Y, SHEET_W, SHEET_H), id));
        }
        return v;
    }
    for i in 0..6 {
        v.push(h(tab_rect(i), HitId::Tab(i)));
    }
    v.push(h(MODE, HitId::Mode));
    v.push(h(PLAY, HitId::Play));
    v.push(h(MENU, HitId::Menu));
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

/// What the bars show.
pub struct Bars<'a> {
    pub view: usize,
    pub names: &'a [&'a str; 6],
    pub quick: bool,
    pub playing: bool,
    /// The words after the wordmark when nothing just happened (the style, the length, the tempo).
    pub info: &'a str,
    pub status: &'a str,
    pub can_undo: bool,
    pub can_redo: bool,
    pub b_side: bool,
    pub lane: usize,
    pub lock: [bool; 4],
    pub on: [bool; 4],
}

pub fn paint_bars(c: &mut Canvas, b: &Bars) {
    // the top bar
    let x = 24 + text(c, "PHRASE", 24, 31, Face::C24, INK, -1, 7.0) + 22;
    if !b.status.is_empty() {
        text(c, &clip(&b.status.to_uppercase(), Face::M14, 1.5, MODE.0 - 14 - x), x, 30, Face::M14, INK, -1, 1.5);
    } else {
        text(c, &clip(b.info, Face::R14, 1.5, MODE.0 - 14 - x), x, 30, Face::R14, DIM, -1, 1.5);
    }
    segments(c, &["QUICK", "ADVANCED"], MODE.0, 6, MODE.2, 36, Some(if b.quick { 0 } else { 1 }), Face::M14);
    c.ring(690.0, 24.0, 17.0, 1.5, INK);
    if b.playing {
        c.rect(684, 18, 12, 12, INK);
    } else {
        for dy in -7i32..=7 {
            c.rect(686, 24 + dy, 12 - dy.abs() * 12 / 7, 1, INK);
        }
    }
    text(c, "MENU", 776, 29, Face::M14, INK, 1, 2.5);
    // the rail: the views as plain words, the one on screen underlined
    for i in 0..6 {
        let (_, y, _, h) = tab_rect(i);
        let on = i == b.view;
        let base = y + h / 2 + 5;
        text(c, b.names[i], 24, base, Face::M14, if on { accent() } else { INK }, -1, 2.0);
        if on {
            c.rect(24, base + 9, 30, 2, accent());
        }
        if i > 0 {
            c.rect(24, y, 92, 1, LINE);
        }
    }
    // the bottom bar: three words, A / B, the four lanes
    c.rect(24, SHEET_Y, 752, 1, LINE);
    text(c, "GENERATE", GEN.0 + GEN.2 / 2, 411, Face::M14, accent(), 0, 2.0);
    for (r, name, usable) in [(UNDO, "UNDO", b.can_undo), (REDO, "REDO", b.can_redo)] {
        c.rect(r.0, BAR_Y + 14, 1, 24, LINE2);
        text(c, name, r.0 + r.2 / 2, 411, Face::M14, if usable { INK } else { OFF }, 0, 2.0);
    }
    segments(c, &["A", "B"], AB.0, BAR_Y + 6, AB.2, 40, Some(if b.b_side { 1 } else { 0 }), Face::M14);
    let l0 = lane_rect(0);
    tile(c, l0.0, BAR_Y + 6, 4 * LANE_W, 40, 12.0, TILE);
    for i in 0..4 {
        let r = lane_rect(i);
        let on = b.lane == i;
        if on {
            tile(c, r.0 + 3, BAR_Y + 9, r.2 - 6, 34, 9.0, INK);
        }
        let ink = if on {
            0x000000
        } else if b.on[i] {
            INK
        } else {
            OFF
        };
        text(c, LANE_WORDS[i], r.0 + 11, 411, Face::M14, ink, -1, 1.0);
        // the lane's colour: a dot, ringed when the lane is locked
        let (dx, dy) = ((r.0 + r.2 - 14) as f32, (BAR_Y + 26) as f32);
        c.circle(dx, dy, 3.0, LANE_RGB[i]);
        if b.lock[i] {
            c.ring(dx, dy, 6.0, 1.2, if on { 0x000000 } else { INK });
        }
    }
}

/// The QUICK panel: twelve styles as flat tiles, the length as one segmented control, and two hairline sliders.
pub fn paint_quick(c: &mut Canvas, styles: &[&str; 12], style: usize, len_i: usize, dens: i32, surp: i32) {
    for i in 0..12 {
        let r = style_rect(i);
        let on = i == style;
        tile(c, r.0, r.1, r.2, r.3, 10.0, if on { INK } else { TILE });
        text(c, styles[i], r.0 + r.2 / 2, r.1 + 29, Face::M14, if on { 0x000000 } else { SOFT }, 0, 1.5);
    }
    segments(c, &QUICK_LEN_NAMES, PX, 276, PW, 44, QUICK_LENS.iter().position(|l| *l == len_i), Face::M14);
    for (i, (name, v)) in [("DENSITY", dens), ("SURPRISE", surp)].iter().enumerate() {
        let r = slider_rect(i);
        text(c, name, r.0, r.1 + 20, Face::R14, DIM, -1, 2.5);
        text(c, &v.to_string(), r.0 + r.2, r.1 + 20, Face::M14, INK, 1, 1.0);
        let fw = (r.2 as f32 * *v as f32 / 10.0) as i32;
        c.rect(r.0, r.1 + 35, r.2, 1, LINE2);
        if fw > 0 {
            c.rect(r.0, r.1 + 34, fw, 2, accent());
        }
        c.circle((r.0 + fw) as f32, (r.1 + 35) as f32, 5.0, INK);
    }
}

/// The value 0 to 10 a touch at screen x gives a QUICK slider.
pub fn slider_value(i: usize, x: f32) -> i32 {
    let r = slider_rect(i);
    (((x - r.0 as f32) / r.2 as f32).clamp(0.0, 1.0) * 10.0).round() as i32
}

pub struct RowText {
    pub label: String,
    pub value: String,
    pub frac: f32,
}

/// The settings sheet (the shared one), with the page's name after SETTINGS.
pub fn paint_menu(c: &mut Canvas, title: &str, rows: &[RowText], focus: usize, page: usize, pages: usize, status: &str) {
    let rows: Vec<crate::ui_kit::SheetRow> = rows.iter().map(|r| crate::ui_kit::SheetRow { label: &r.label, value: &r.value, frac: r.frac }).collect();
    let page_words = format!("PAGE {}/{}", page + 1, pages);
    crate::ui_kit::sheet(c, &crate::ui_kit::Sheet { sub: "PHRASE  \u{b7}", name: title, accent: accent(), rows: &rows, focus, page, pages, status, words: [&page_words, "PRESETS", "MIDI FILE", "CLOSE"] });
}
