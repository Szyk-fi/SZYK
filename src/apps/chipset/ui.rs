//! Chipset's screen furniture: the accent colours, the touch targets of every view, the top bar, the rail of view
//! names, the bottom bar and the settings sheet.
//!
//! The picture is 800 x 432 (the whole width, 1:1, above the shell's bottom bar), in the plain look Chipset shares
//! with Encore and Phrase (`crate::ui_kit`): a black ground, warm ink, flat dark tiles and hairlines, Barlow and
//! Barlow Condensed in three sizes (14, 24, 46), and one accent colour, used sparingly (the Theme setting picks which
//! of four). Every touch target is 48 px each way or more.

use crate::apps::pedalboard::canvas::Canvas;
pub use crate::apps::vantage::ui::RowText;
pub use crate::ui_kit::{chevron, clip, segments, sheet_row as row_rect, text, tile, trace, width, words, Face, BG, DIM, H, INK, LINE, LINE2, OFF, ROWS_PER_PAGE, SHEET_H, SHEET_W, SHEET_X, SHEET_Y, SOFT, TICK, TILE, W};

/// The plot: right of the rail, between the top and bottom bars.
pub const PX: i32 = 148;
pub const PY: i32 = 56;
pub const PW: i32 = 628;
pub const PH: i32 = 312;
pub const BAR_Y: i32 = 380;
pub const BAR_H: i32 = 52;

/// A theme is the one accent colour of the screen.
#[derive(Clone, Copy)]
pub struct Theme {
    pub name: &'static str,
    pub accent: u32,
}

pub const THEMES_RGB: [Theme; 4] = [Theme { name: "GREEN", accent: 0x9BD67A }, Theme { name: "AMBER", accent: 0xE9B44C }, Theme { name: "CORAL", accent: 0xE8705F }, Theme { name: "NEON", accent: 0x5FE3D2 }];

pub fn theme(i: i32) -> Theme {
    THEMES_RGB[(i.max(0) as usize).min(3)]
}

pub const TABS: [&str; 5] = ["STRIP", "PLAY", "WAVE", "MACRO", "SPECTRUM"];
pub const NVIEWS: usize = TABS.len();

/// A view's name on the rail.
pub fn tab_rect(i: usize) -> (i32, i32, i32, i32) {
    (16, 58 + i as i32 * 62, 116, 62)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HitId {
    Tab(usize),
    Menu,
    VoicePrev,
    VoiceNext,
    /// The KEYS control: POLY, ARP or DRUMS, by where it is touched.
    Keys,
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

pub type R = (i32, i32, i32, i32);
pub const MENU: R = (722, 0, 78, 48);
pub const VOICE_PREV: R = (72, BAR_Y, 139, BAR_H);
pub const VOICE_NEXT: R = (211, BAR_Y, 139, BAR_H);
pub const KEYS_SEG: R = (436, BAR_Y, 210, BAR_H);
pub const PRESETS: R = (664, BAR_Y, 112, BAR_H);

// the wave editor: thirty-two steps of sixteen levels, and a row of four words under it
pub const WG_X: i32 = PX;
pub const WG_Y: i32 = PY + 4;
pub const WG_CW: i32 = 19;
pub const WG_CH: i32 = 15;
pub const WORDS_Y: i32 = 316;
pub const WORD_W: i32 = 96;
// the macro editor: the four lines as words, the markers' rail, the values, then two segmented controls
pub const MG_X: i32 = PX;
pub const MG_Y: i32 = PY + 52;
pub const MG_CW: i32 = 19;
pub const MG_RAIL: i32 = 24;
pub const MG_VH: i32 = 176;
pub const LINE_W: i32 = 80;
pub const MAC_INSTR: R = (PX, WORDS_Y, 140, 48);
pub const MAC_MODE: R = (PX + 160, WORDS_Y, 320, 48);

/// The keys of the PLAY view: (x, y, w, h) of key `i`. Twelve in a row, or sixteen drum pads in two rows.
pub fn key_rect(i: usize, drums: bool) -> R {
    if drums {
        let (r, c) = (i / 8, i % 8);
        (PX + c as i32 * PW / 8, PY + PH - 104 + r as i32 * 52, 74, 48)
    } else {
        (PX + i as i32 * PW / 12, PY + PH - 76, 48, 72)
    }
}

pub fn key_count(drums: bool) -> usize {
    if drums {
        16
    } else {
        12
    }
}

/// Which of `n` equal segments of a control `r` a touch at `x` is on.
pub fn segment_at(r: R, n: usize, x: f32) -> usize {
    (((x - r.0 as f32) / r.2 as f32 * n as f32).floor().max(0.0) as usize).min(n - 1)
}

/// The touch targets on screen for a view. `menu`: the settings sheet is open (`rows`: how many rows this page has).
pub fn hits(view: usize, menu: bool, rows: usize) -> Vec<Hit> {
    let mut v = Vec::new();
    let h = |r: R, id: HitId| Hit { x: r.0 as f32, y: r.1 as f32, w: r.2 as f32, h: r.3 as f32, id };
    if menu {
        for i in 0..rows.min(ROWS_PER_PAGE) {
            v.push(h(row_rect(i), HitId::Row(i)));
        }
        for (k, id) in [HitId::Page, HitId::SheetPresets, HitId::Release, HitId::Close].into_iter().enumerate() {
            v.push(h((SHEET_X[k], SHEET_Y, SHEET_W, SHEET_H), id));
        }
        return v;
    }
    for i in 0..NVIEWS {
        v.push(h(tab_rect(i), HitId::Tab(i)));
    }
    v.push(h(MENU, HitId::Menu));
    v.push(h(VOICE_PREV, HitId::VoicePrev));
    v.push(h(VOICE_NEXT, HitId::VoiceNext));
    v.push(h(KEYS_SEG, HitId::Keys));
    v.push(h(PRESETS, HitId::Presets));
    match view {
        2 => {
            v.push(h((WG_X, WG_Y, 32 * WG_CW, 16 * WG_CH), HitId::WaveGrid));
            for (k, id) in [HitId::WavePrev, HitId::WaveNext, HitId::WaveInvert, HitId::WaveSmooth].into_iter().enumerate() {
                v.push(h((PX + k as i32 * WORD_W, WORDS_Y, WORD_W, 48), id));
            }
        }
        3 => {
            for i in 0..4 {
                v.push(h((PX + i as i32 * LINE_W, PY, LINE_W, 48), HitId::MacLine(i)));
            }
            v.push(h(MAC_INSTR, HitId::MacInstr));
            v.push(h(MAC_MODE, HitId::MacMode));
            v.push(h((MG_X, MG_Y, 32 * MG_CW, MG_RAIL + MG_VH), HitId::MacGrid));
        }
        _ => v.push(h((PX, PY, PW, PH), HitId::Plot)),
    }
    v
}

/// What the bars say.
pub struct Bars<'a> {
    pub view: usize,
    pub voice: &'a str,
    /// The words after the wordmark when nothing just happened.
    pub info: &'a str,
    pub status: &'a str,
    /// Short notices at the right of the top bar (DISARMED, RAW).
    pub flags: &'a [&'a str],
    pub keys: usize,
}

/// The top bar (the wordmark, what just happened or the voicing and key, MENU), the rail of view names and the
/// bottom bar (the voice between two chevrons, KEYS as one segmented control, PRESETS).
pub fn paint_bars(c: &mut Canvas, th: &Theme, b: &Bars) {
    let x = 24 + text(c, "CHIPSET", 24, 31, Face::C24, INK, -1, 7.0) + 22;
    if !b.status.is_empty() {
        text(c, &clip(&b.status.to_uppercase(), Face::M14, 1.5, 700 - x), x, 30, Face::M14, INK, -1, 1.5);
    } else {
        text(c, b.info, x, 30, Face::R14, DIM, -1, 1.5);
        let mut fx = 700;
        for f in b.flags {
            fx -= text(c, f, fx, 30, Face::R14, DIM, 1, 2.0) + 18;
        }
    }
    text(c, "MENU", 776, 29, Face::M14, INK, 1, 2.5);
    // the rail: the views as plain words, the one on screen underlined
    for i in 0..NVIEWS {
        let (_, y, _, h) = tab_rect(i);
        let on = i == b.view;
        let base = y + h / 2 + 5;
        text(c, TABS[i], 24, base, Face::M14, if on { th.accent } else { INK }, -1, 2.0);
        if on {
            c.rect(24, base + 9, 30, 2, th.accent);
        }
        if i > 0 {
            c.rect(24, y, 92, 1, LINE);
        }
    }
    // the bottom bar
    c.rect(24, SHEET_Y, 752, 1, LINE);
    text(c, "VOICE", 24, 411, Face::R14, DIM, -1, 2.5);
    chevron(c, 92.0, 406.0, -1.0, INK);
    chevron(c, 330.0, 406.0, 1.0, INK);
    text(c, &clip(&b.voice.to_uppercase(), Face::C24, 3.0, 200), 211, 414, Face::C24, INK, 0, 3.0);
    text(c, "KEYS", 384, 411, Face::R14, DIM, -1, 2.5);
    segments(c, &super::model::KEYS, KEYS_SEG.0, BAR_Y + 6, KEYS_SEG.2, 40, Some(b.keys.min(2)), Face::M14);
    c.rect(PRESETS.0, BAR_Y + 14, 1, 24, LINE2);
    text(c, "PRESETS", PRESETS.0 + PRESETS.2 / 2, 411, Face::M14, INK, 0, 2.0);
}

/// The Look setting: flat translucent scan lines over the plot, and for CRT a slow bright band as well.
pub fn crt(c: &mut Canvas, mode: i32, t: f32) {
    if mode <= 0 {
        return;
    }
    let mut y = PY;
    while y < PY + PH {
        c.rect_a(PX, y, PW, 1, 0x000000, if mode == 1 { 0.16 } else { 0.30 });
        y += 3;
    }
    if mode >= 2 {
        let by = PY + ((t * 40.0) as i32).rem_euclid(PH + 40) - 20;
        for k in 0..6 {
            let (y0, y1) = ((by + k * 3).max(PY), (by + k * 3 + 3).min(PY + PH));
            if y1 > y0 {
                c.rect_a(PX, y0, PW, y1 - y0, 0xFFFFFF, 0.005 * (6 - k) as f32);
            }
        }
    }
}
