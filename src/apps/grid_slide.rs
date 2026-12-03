//! Grid's slide, the "Hål" look: HOME is the monome grid as a perforated steel plate, every key a punched hole with
//! its LED behind it at its varibright level (sixteen levels), the pads' 4 x 4 window framed in the second colour and
//! the hardware's window dashed in the first. The plate is exactly as big as the grid: every key the same size, no
//! empty band inside it. Beside it in large type: the size, who plays it, and what hardware is plugged in. SIZE,
//! WINDOWS and LINK hold the ten settings of `grid.rs`. (Max: the text larger, the spaces filled.)
//!
//! A finger on the plate presses that key (the app answers it before the slide does), as the old full screen did.

use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::{mix, Canvas};
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::{Ctx, Page, Preset, SlideSpec, HERO, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::{self, Face};

// The setting indices of `grid.rs` (a test checks their names).
pub const SIZE: usize = 0;
pub const ROWS: usize = 1;
pub const COLS: usize = 2;
pub const FOLLOW: usize = 3;
pub const PLAYS: usize = 4;
pub const HARDWARE: usize = 5;
pub const HW_X: usize = 6;
pub const HW_Y: usize = 7;
pub const PADS_X: usize = 8;
pub const PADS_Y: usize = 9;
pub const NAMES: [&str; 10] = ["Size", "Rows", "Columns", "Follow hardware", "Plays", "Hardware", "Hardware column", "Hardware row", "Pads column", "Pads row"];

/// The size presets, rows x columns (the same list as `grid.rs`).
pub const SIZES: [(usize, usize); 8] = [(8, 8), (8, 16), (16, 16), (16, 32), (32, 32), (32, 64), (64, 64), (64, 128)];

const N_: Bl = Bl::Normal;

pub const LIGHT: Pal = Pal { dark: false, bg: 0xf1eee7, fg: 0x1c1a16, dim: 0x716f6a, hair: 0xcbc8c1, acc: 0x8a5a22, acc2: 0x2f5d50, card: 0xe0ddd6, card2: 0xd3d0ca, chip: 0xdcd9d2, chip_t: 0x1c1a16, on: 0x8a5a22, on_t: 0xf1eee7, mid: 0x918f89, core: 0x1c1a16 };
pub const DARK: Pal = Pal { dark: true, bg: 0x14120f, fg: 0xefe9dd, dim: 0x97938b, hair: 0x3b3934, acc: 0xe0a65a, acc2: 0x7ac0a4, card: 0x26231f, card2: 0x33302c, chip: 0x2a2824, chip_t: 0xefe9dd, on: 0xe0a65a, on_t: 0x14120f, mid: 0x77736c, core: 0xefe9dd };

static PANELS: [Panel; 4] = [Panel { name: "HOME", width: W }, Panel { name: "SIZE", width: W }, Panel { name: "WINDOWS", width: W }, Panel { name: "LINK", width: W }];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 3] = [
    Page { name: "SIZE", note: "Rows and columns, 1 x 1 to 64 x 128, or a monome size from the presets. A smaller grid crops what the app draws; a bigger one leaves the rest dark.", ctrls: &[ROWS, COLS, SIZE], graph: g_size },
    Page { name: "WINDOWS", note: "Where the 16 pads press (the 4 x 4 window) and where on a big grid the plugged-in hardware sits.", ctrls: &[PADS_X, PADS_Y, HW_X, HW_Y], graph: g_windows },
    Page { name: "LINK", note: "Follow hardware sizes the grid to the one plugged in. Plays hands the grid to another app (SELECT does too).", ctrls: &[FOLLOW, PLAYS], graph: g_link },
];

const fn size_n(k: usize) -> f32 {
    k as f32 / 7.0
}

macro_rules! pre {
    ($n:expr, [$(($c:expr, $v:expr)),* $(,)?]) => { Preset { name: $n, vals: &[$(($c, $v)),*] } };
}

static PRESETS: [Preset; 6] = [
    pre!("64  8x8", [(SIZE, size_n(0))]),
    pre!("128  8x16", [(SIZE, size_n(1))]),
    pre!("256  16x16", [(SIZE, size_n(2))]),
    pre!("512  16x32", [(SIZE, size_n(3))]),
    pre!("32x32", [(SIZE, size_n(4))]),
    pre!("64x128", [(SIZE, size_n(7))]),
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "grid",
    title: "GRID",
    sub: "H\u{c5}L",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero: hero,
    pad: None,
    pad_box: HERO,
    macros: [ROWS, COLS, SIZE, PLAYS, FOLLOW],
    presets: &PRESETS,
    pages: &PAGES,
};

// ------------------------------------------------------------------------------------------------ where the keys are

/// The box HOME's plate may fill (window pixels), inside the hero.
pub const FIELD: Rect = Rect::new(30, 102, 470, 154);

/// The keys on HOME: top-left corner and the pitch of a key, in window pixels. Every key is the same square; the plate
/// is exactly the grid, so it has no empty band; it sits at the field's left and is centred in its height.
pub fn layout(rows: usize, cols: usize) -> (f32, f32, f32) {
    let (rows, cols) = (rows.max(1) as f32, cols.max(1) as f32);
    let cell = (FIELD.w as f32 / cols).min(FIELD.h as f32 / rows);
    (FIELD.x as f32, FIELD.y as f32 + (FIELD.h as f32 - cell * rows) / 2.0, cell)
}

/// The key under a window point on HOME, if any.
pub fn key_at(rows: usize, cols: usize, x: f32, y: f32) -> Option<(usize, usize)> {
    let (x0, y0, cell) = layout(rows, cols);
    let (kx, ky) = (((x - x0) / cell).floor(), ((y - y0) / cell).floor());
    if kx < 0.0 || ky < 0.0 || kx >= cols as f32 || ky >= rows as f32 {
        return None;
    }
    Some((kx as usize, ky as usize))
}

// ------------------------------------------------------------------------------------------------ what the app hands over

// Meters: Rows, Cols, PadX, PadY (the pads' window, 0-based), HwX, HwY (the hardware's offset), HwRows, HwCols
// (0 with no hardware); `curve` the LED levels 0..15 row-major, `lanes[0]` the held keys (1 held); `status` the hint
// of the app holding the grid.
struct View {
    rows: usize,
    cols: usize,
    pad: (usize, usize),
    hw: (usize, usize),
    hw_size: (usize, usize),
}

fn view(ctx: &Ctx) -> View {
    let u = |n: &str| ctx.meter(n).round().max(0.0) as usize;
    View { rows: u("Rows").max(1), cols: u("Cols").max(1), pad: (u("PadX"), u("PadY")), hw: (u("HwX"), u("HwY")), hw_size: (u("HwRows"), u("HwCols")) }
}

fn level(ctx: &Ctx, i: usize) -> u8 {
    ctx.curve.get(i).copied().unwrap_or(0.0).round().clamp(0.0, 15.0) as u8
}

fn held(ctx: &Ctx, i: usize) -> bool {
    ctx.lanes.first().and_then(|l| l.get(i)).copied().unwrap_or(0.0) > 0.5
}

/// A lit hole: the LED's colour seen through the plate, brighter with its level (0 is the dark hole itself).
fn lit_col(p: &Pal, l: u8) -> u32 {
    if l == 0 {
        p.bg
    } else {
        mix(p.card, p.acc, 0.35 + l as f32 / 15.0 * 0.65)
    }
}

fn outline(c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, t: f32, col: u32) {
    let mut p = Pen::new(c);
    p.rect(x, y, w, t, col, 1.0, N_);
    p.rect(x, y + h - t, w, t, col, 1.0, N_);
    p.rect(x, y, t, h, col, 1.0, N_);
    p.rect(x + w - t, y, t, h, col, 1.0, N_);
}

/// A dashed frame (the hardware's window).
fn dashed(c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, t: f32, col: u32) {
    let mut p = Pen::new(c);
    let (d, g) = (6.0f32, 4.0f32);
    let mut k = 0.0;
    while k < w {
        let l = d.min(w - k);
        p.rect(x + k, y, l, t, col, 1.0, N_);
        p.rect(x + k, y + h - t, l, t, col, 1.0, N_);
        k += d + g;
    }
    let mut k = 0.0;
    while k < h {
        let l = d.min(h - k);
        p.rect(x, y + k, t, l, col, 1.0, N_);
        p.rect(x + w - t, y + k, t, l, col, 1.0, N_);
        k += d + g;
    }
}

/// The plate and its holes with their top-left key at (x0, y0), `cell` pixels to a key; the two windows over them.
fn plate(c: &mut Canvas, ctx: &Ctx, v: &View, x0: f32, y0: f32, cell: f32, frames: bool) {
    let p = &ctx.pal;
    let (pw, ph) = (cell * v.cols as f32, cell * v.rows as f32);
    let pad = (cell * 0.25).clamp(2.0, 6.0);
    Pen::new(c).rect(x0 - pad, y0 - pad, pw + 2.0 * pad, ph + 2.0 * pad, p.card, 1.0, N_);
    let r = cell * 0.40;
    for y in 0..v.rows {
        for x in 0..v.cols {
            let i = y * v.cols + x;
            let l = level(ctx, i);
            let h = held(ctx, i);
            let col = if h && l == 0 { p.acc2 } else { lit_col(p, l) };
            let (kx, ky) = (x0 + x as f32 * cell, y0 + y as f32 * cell);
            if cell >= 5.0 {
                let (cx, cy) = (kx + cell / 2.0, ky + cell / 2.0);
                let mut pen = Pen::new(c);
                if l >= 8 && cell >= 10.0 {
                    // a bright LED lights the steel round its hole
                    pen.disc(cx, cy, r + cell * 0.08, p.acc, 0.25, N_);
                }
                pen.disc(cx, cy, r, col, 1.0, N_);
                if h && l != 0 {
                    pen.ring(cx, cy, r + 1.5, 1.5, p.fg, 1.0, N_);
                }
            } else if l != 0 || h || cell >= 2.0 {
                // too small for a round hole: a square one, a pixel of steel between
                let s = if cell >= 2.0 { cell - 1.0 } else { cell };
                Pen::new(c).rect(kx, ky, s.max(0.6), s.max(0.6), col, 1.0, N_);
            }
        }
    }
    if !frames {
        return;
    }
    let t = if cell >= 8.0 { 3.0 } else { 2.0 };
    if v.hw_size.0 > 0 && v.hw.0 < v.cols && v.hw.1 < v.rows {
        let (w, h) = (v.hw_size.1.min(v.cols - v.hw.0), v.hw_size.0.min(v.rows - v.hw.1));
        dashed(c, x0 + v.hw.0 as f32 * cell - 2.0, y0 + v.hw.1 as f32 * cell - 2.0, w as f32 * cell + 4.0, h as f32 * cell + 4.0, t, p.acc);
    }
    let (w, h) = (4.min(v.cols), 4.min(v.rows));
    outline(c, x0 + v.pad.0 as f32 * cell - 1.0, y0 + v.pad.1 as f32 * cell - 1.0, w as f32 * cell + 2.0, h as f32 * cell + 2.0, t, p.acc2);
}

fn hero(c: &mut Canvas, ctx: &Ctx, _r: Rect) {
    let p = &ctx.pal;
    let v = view(ctx);
    let (x0, y0, cell) = layout(v.rows, v.cols);
    plate(c, ctx, &v, x0, y0, cell, true);
    // the words, large, right after the plate
    let x = (x0 + cell * v.cols as f32).round() as i32 + 30;
    let room = 776 - x;
    let custom = !SIZES.contains(&(v.rows, v.cols));
    txt(c, &format!("{} x {}", v.rows, v.cols), x, 146, Face::C46, p.fg, -1, 1.0);
    txt(c, &ui_kit::elide(&format!("{} KEYS{}", v.rows * v.cols, if custom { "  \u{b7}  CUSTOM" } else { "" }), Face::C24, 1.0, room), x, 176, Face::C24, p.dim, -1, 1.0);
    let plays = ctx.t(PLAYS).to_uppercase();
    txt(c, &ui_kit::elide(&format!("PLAYS  {plays}"), Face::C24, 1.0, room), x, 208, Face::C24, p.fg, -1, 1.0);
    let hw = if v.hw_size.0 > 0 { ctx.t(HARDWARE).to_uppercase() } else { "NO HARDWARE".to_string() };
    Pen::new(c).disc(x as f32 + 7.0, 232.0, 6.0, if v.hw_size.0 > 0 { p.acc } else { p.hair }, 1.0, N_);
    txt(c, &ui_kit::elide(&hw, Face::C24, 1.0, room - 22), x + 22, 240, Face::C24, if v.hw_size.0 > 0 { p.acc } else { p.dim }, -1, 1.0);
    let w = txt(c, "\u{25a1} PADS", x, 262, Face::C16, p.acc2, -1, 1.0);
    if v.hw_size.0 > 0 {
        txt(c, "- - HARDWARE", x + w + 16, 262, Face::C16, p.acc, -1, 1.0);
    }
}

/// SIZE: the eight presets drawn to scale, the current one lit.
fn g_size(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let v = view(ctx);
    let (tw, th) = ((r.w - 12) / 4, (r.h - 6) / 2);
    for (k, &(rows, cols)) in SIZES.iter().enumerate() {
        let (tx, ty) = (r.x + (k % 4) as i32 * (tw + 4), r.y + (k / 4) as i32 * (th + 6));
        let on = (rows, cols) == (v.rows, v.cols);
        Pen::new(c).rect(tx as f32, ty as f32, tw as f32, th as f32, if on { p.acc } else { p.bg }, 1.0, N_);
        outline(c, tx as f32, ty as f32, tw as f32, th as f32, 1.5, if on { p.acc } else { p.hair });
        let sc = ((tw - 10) as f32 / cols as f32).min((th - 34) as f32 / rows as f32);
        let (gw, gh) = (cols as f32 * sc, rows as f32 * sc);
        Pen::new(c).rect(tx as f32 + (tw as f32 - gw) / 2.0, ty as f32 + 6.0 + ((th - 34) as f32 - gh) / 2.0, gw, gh, if on { p.on_t } else { p.fg }, 1.0, N_);
        txt(c, &format!("{rows}x{cols}"), tx + tw / 2, ty + th - 8, Face::C16, if on { p.on_t } else { p.dim }, 0, 0.0);
    }
}

/// WINDOWS: the whole grid small, the pads' window and the hardware's on it.
fn g_windows(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let v = view(ctx);
    let cell = ((r.w - 12) as f32 / v.cols as f32).min((r.h - 52) as f32 / v.rows as f32);
    let (x0, y0) = (r.x as f32 + 6.0, r.y as f32 + 6.0);
    plate(c, ctx, &v, x0, y0, cell, true);
    txt(c, &format!("PADS  {}, {}", v.pad.0 + 1, v.pad.1 + 1), r.x, r.y + r.h - 24, Face::C16, p.acc2, -1, 0.5);
    let hw = if v.hw_size.0 > 0 { format!("HARDWARE  {}, {}", v.hw.0 + 1, v.hw.1 + 1) } else { "NO HARDWARE".into() };
    txt(c, &hw, r.x, r.y + r.h - 4, Face::C16, if v.hw_size.0 > 0 { p.acc } else { p.dim }, -1, 0.5);
}

/// LINK: what is plugged in, who plays the grid, whether it follows.
fn g_link(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let v = view(ctx);
    let on = v.hw_size.0 > 0;
    Pen::new(c).disc(r.x as f32 + 10.0, r.y as f32 + 18.0, 8.0, if on { p.acc } else { p.hair }, 1.0, N_);
    txt(c, "HARDWARE", r.x + 28, r.y + 24, Face::C16, p.dim, -1, 1.0);
    txt(c, &ui_kit::elide(&ctx.t(HARDWARE).to_uppercase(), Face::C24, 0.5, r.w), r.x, r.y + 54, Face::C24, if on { p.acc } else { p.fg }, -1, 0.5);
    txt(c, "PLAYS", r.x, r.y + 86, Face::C16, p.dim, -1, 1.0);
    txt(c, &ui_kit::elide(&ctx.t(PLAYS).to_uppercase(), Face::C24, 0.5, r.w), r.x, r.y + 114, Face::C24, p.fg, -1, 0.5);
    let f = ctx.t(FOLLOW).eq_ignore_ascii_case("on");
    Pen::new(c).rect(r.x as f32, (r.y + 128) as f32, r.w as f32, 30.0, if f { p.acc } else { p.bg }, 1.0, N_);
    outline(c, r.x as f32, (r.y + 128) as f32, r.w as f32, 30.0, 1.5, if f { p.acc } else { p.hair });
    txt(c, if f { "FOLLOWS HARDWARE" } else { "OWN SIZE" }, r.x + r.w / 2, r.y + 150, Face::C16, if f { p.on_t } else { p.fg }, 0, 1.0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;
    use crate::apps::grid_kit::{Key, Leds};

    #[test]
    fn the_indices_name_grids_own_settings() {
        let (a, _) = super::super::grid::slide_test_app();
        for (i, n) in NAMES.iter().enumerate() {
            assert_eq!(super::super::grid::control_name(i, &a), *n, "control {i}");
        }
        assert_eq!(SIZES, super::super::grid::SIZES);
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        let (mut app, _) = super::super::grid::slide_test_app();
        let dir = std::env::temp_dir().join(format!("grid-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn App, &SPEC, &dir);
    }

    #[test]
    fn a_double_tap_on_a_macro_puts_it_back() {
        let (mut app, g) = super::super::grid::slide_test_app();
        app.set_slide_dir(std::env::temp_dir().join(format!("grid-slide-dt-{}", std::process::id())));
        let x = crate::ui_kit::slide_kit::macro_x(0) as f32 + 30.0;
        let y = crate::ui_kit::slide_kit::MACRO_Y as f32 + 30.0;
        app.slint_pointer_wide(x, y, 0.0);
        app.slint_pointer_wide(x + 60.0, y, 0.0);
        app.slint_pointer_wide(-1.0, -1.0, 0.0);
        assert_ne!(g.size().0, 8, "the drag moved the rows");
        for _ in 0..2 {
            app.slint_pointer_wide(x, y, 0.0);
            app.slint_pointer_wide(-1.0, -1.0, 0.0);
        }
        assert_eq!(g.size(), (8, 16), "two taps put it back");
    }

    #[test]
    fn a_finger_on_the_plate_presses_that_key_and_the_plate_fills_its_box() {
        let (mut app, g) = super::super::grid::slide_test_app();
        app.set_slide_dir(std::env::temp_dir().join(format!("grid-slide-key-{}", std::process::id())));
        let (x0, y0, cell) = layout(8, 16);
        // 8 x 16 fills the field's height exactly, every key the same size
        assert!((cell * 8.0 - FIELD.h as f32).abs() < 0.01 && cell >= 19.0);
        let (px, py) = (x0 + 13.5 * cell, y0 + 6.5 * cell);
        app.slint_pointer_wide(px, py, 0.0);
        app.slint_pointer_wide(px + 1.0, py, 0.0);
        app.slint_pointer_wide(-1.0, -1.0, 0.0);
        assert_eq!(g.keys("Seq"), vec![Key { x: 13, y: 6, down: true }, Key { x: 13, y: 6, down: false }]);
        // a lit key shows brighter than an unlit one, in the colour of its level
        let mut l = Leds::new(8, 16);
        l.set(2, 1, 15);
        g.show("Seq", &l);
        let px = app.paint_window(0, 800, 432);
        let at = |x: f32, y: f32| {
            let i = ((y as usize) * 800 + x as usize) * 4;
            [px[i], px[i + 1], px[i + 2]]
        };
        assert_ne!(at(x0 + 2.5 * cell, y0 + 1.5 * cell), at(x0 + 3.5 * cell, y0 + 1.5 * cell));
        // every size keeps its keys inside the field
        for (r, c) in [(1, 1), (64, 128), (37, 101), (16, 16), (1, 128)] {
            let (x0, y0, cell) = layout(r, c);
            assert!(x0 >= FIELD.x as f32 && y0 >= FIELD.y as f32 - 0.01);
            assert!(x0 + cell * c as f32 <= (FIELD.x + FIELD.w) as f32 + 0.01 && y0 + cell * r as f32 <= (FIELD.y + FIELD.h) as f32 + 0.01);
            assert_eq!(key_at(r, c, x0 + cell * (c as f32 - 0.5), y0 + cell * (r as f32 - 0.5)), Some((c - 1, r - 1)));
        }
    }
}
