//! Membrane's slide, the "Duk" look: HOME is the sheet of masses seen from the corner like a canvas roof on its frame,
//! rows drawn dark and columns pale, the masses a held pad pins marked in the accent, and the wave the oscillator is
//! reading beside it. SHEET and WAVE hold the three settings of `membrane.rs`.

use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Page, Preset, SlideSpec, HERO, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::Face;

// The setting indices of `membrane.rs` (a test checks their names).
pub const ROOT: usize = 0;
pub const STIFF: usize = 1;
pub const DAMP: usize = 2;
pub const NAMES: [&str; 3] = ["Root", "Stiffness", "Damping"];

const N_: Bl = Bl::Normal;

pub const LIGHT: Pal = Pal { dark: false, bg: 0xf0efea, fg: 0x1a1a18, dim: 0x706f6c, hair: 0xc9c9c4, acc: 0xb0401c, acc2: 0x1f4fa0, card: 0xdfded9, card2: 0xd2d1cd, chip: 0xdbdad5, chip_t: 0x1a1a18, on: 0xb0401c, on_t: 0xf0efea, mid: 0x908f8c, core: 0x1a1a18 };
pub const DARK: Pal = Pal { dark: true, bg: 0x121211, fg: 0xefeee8, dim: 0x979692, hair: 0x3a3a38, acc: 0xff8a5a, acc2: 0x6aa6ff, card: 0x242422, card2: 0x31312f, chip: 0x282826, chip_t: 0xefeee8, on: 0xff8a5a, on_t: 0x121211, mid: 0x757572, core: 0xefeee8 };

static PANELS: [Panel; 3] = [Panel { name: "HOME", width: W }, Panel { name: "SHEET", width: W }, Panel { name: "WAVE", width: W }];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 2] = [
    Page { name: "SHEET", note: "Stiffness is how hard the springs pull, so how fast a strike crosses the sheet and the timbre moves. Damping is how long it rings.", ctrls: &[STIFF, DAMP], graph: g_sheet },
    Page { name: "WAVE", note: "The oscillator walks the sheet row by row and plays its shape. Root is the lowest pad; the pads climb a minor pentatonic.", ctrls: &[ROOT], graph: g_wave },
];

macro_rules! pre {
    ($n:expr, [$(($c:expr, $v:expr)),* $(,)?]) => { Preset { name: $n, vals: &[$(($c, $v)),*] } };
}

// Root 24..72 (45 is .4375), the rest are percents.
static PRESETS: [Preset; 6] = [
    pre!("CANVAS", [(ROOT, 0.4375), (STIFF, 0.5), (DAMP, 0.5)]),
    pre!("DRUM", [(ROOT, 0.3), (STIFF, 0.8), (DAMP, 0.7)]),
    pre!("SLACK", [(ROOT, 0.4375), (STIFF, 0.12), (DAMP, 0.3)]),
    pre!("RINGING", [(ROOT, 0.5), (STIFF, 0.6), (DAMP, 0.06)]),
    pre!("TIGHT", [(ROOT, 0.6), (STIFF, 1.0), (DAMP, 0.45)]),
    pre!("MUFFLED", [(ROOT, 0.35), (STIFF, 0.35), (DAMP, 0.95)]),
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "membrane",
    title: "MEMBRANE",
    sub: "DUK",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero: hero,
    pad: None,
    pad_box: HERO,
    // three settings: the repeats are drawn once
    macros: [STIFF, DAMP, ROOT, STIFF, DAMP],
    presets: &PRESETS,
    pages: &PAGES,
};

/// Height of mass (i, j) as the audio thread last reported it (`ctx.curve`, 64 values, row by row).
fn at(ctx: &Ctx, i: usize, j: usize) -> f32 {
    ctx.curve.get(j * 8 + i).copied().unwrap_or(0.0).clamp(-1.5, 1.5)
}

/// Whether the mass (i, j) is pinned by a held pad (`ctx.lanes[0]`, the 16 pad pressures).
fn pinned(ctx: &Ctx, i: usize, j: usize) -> bool {
    let pads = ctx.lanes.first();
    let pad = (j / 2) * 4 + i / 2;
    pads.and_then(|p| p.get(pad)).copied().unwrap_or(0.0) > 0.02
}

fn sheet(c: &mut Canvas, ctx: &Ctx, cx: f32, y0: f32, dx: f32, dy: f32, dz: f32) {
    let p = &ctx.pal;
    let iso = |i: usize, j: usize, z: f32| (cx + (i as f32 - j as f32) * dx, y0 + (i + j) as f32 * dy - z * dz);
    // the frame the canvas is stretched on, at rest height
    let corners = [iso(0, 0, 0.0), iso(7, 0, 0.0), iso(7, 7, 0.0), iso(0, 7, 0.0), iso(0, 0, 0.0)];
    Pen::new(c).polyline(&corners, 1.0, p.hair, 1.0);
    for j in 0..8 {
        let cols: Vec<(f32, f32)> = (0..8).map(|i| iso(j, i, at(ctx, j, i))).collect();
        Pen::new(c).polyline(&cols, 1.4, p.dim, 1.0);
    }
    for j in 0..8 {
        let rows: Vec<(f32, f32)> = (0..8).map(|i| iso(i, j, at(ctx, i, j))).collect();
        Pen::new(c).polyline(&rows, 1.8, p.fg, 1.0);
    }
    for j in 0..8 {
        for i in 0..8 {
            if pinned(ctx, i, j) {
                let (x, y) = iso(i, j, at(ctx, i, j));
                Pen::new(c).disc(x, y, 5.0, p.acc, 1.0, N_);
            }
        }
    }
}

fn wave(c: &mut Canvas, ctx: &Ctx, r: Rect, t: f32) {
    let p = &ctx.pal;
    let mid = r.y as f32 + r.h as f32 / 2.0;
    Pen::new(c).rect(r.x as f32, mid, r.w as f32, 1.0, p.hair, 1.0, N_);
    let n = ctx.trace.len();
    if n > 1 {
        let pts: Vec<(f32, f32)> = ctx.trace.iter().enumerate().map(|(i, v)| (r.x as f32 + i as f32 / (n - 1) as f32 * r.w as f32, mid - v.clamp(-1.0, 1.0) * r.h as f32 * 0.45)).collect();
        Pen::new(c).polyline(&pts, t, p.acc, 1.0);
    }
}

fn hero(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    sheet(c, ctx, r.x as f32 + 250.0, r.y as f32 + 30.0, 26.0, 8.6, 22.0);
    // the wave it reads, on the right
    let wr = Rect::new(r.x + 512, r.y + 30, r.w - 520, r.h - 70);
    Pen::new(c).rect(wr.x as f32, wr.y as f32, wr.w as f32, wr.h as f32, p.card, 1.0, N_);
    wave(c, ctx, wr, 2.0);
    cap(c, ctx, "THE WAVE IT READS", wr.x, wr.y - 8);
    let held = ctx.meter("Voices").round() as i32;
    let say = if held > 0 { format!("{held} HELD") } else { "STRIKE A PAD".to_string() };
    txt(c, &say, wr.x, r.y + r.h - 6, Face::C24, if held > 0 { p.acc } else { p.dim }, -1, 1.0);
    txt(c, &format!("FROM {}", ctx.t(ROOT)), wr.x + wr.w, r.y + r.h - 6, Face::C24, p.fg, 1, 1.0);
    cap(c, ctx, "MINOR PENTATONIC \u{b7} PADS PIN THE SHEET", r.x + 8, r.y + 14);
}

fn g_sheet(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    sheet(c, ctx, r.x as f32 + r.w as f32 / 2.0, r.y as f32 + 30.0, 13.5, 6.2, 18.0);
    cap(c, ctx, &format!("STIFF {} \u{b7} DAMP {}", ctx.t(STIFF), ctx.t(DAMP)), r.x, r.y + r.h - 2);
}

fn g_wave(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    wave(c, ctx, Rect::new(r.x, r.y + 20, r.w, r.h - 50), 2.0);
    txt(c, ctx.t(ROOT), r.x, r.y + r.h - 2, Face::C24, p.fg, -1, 1.0);
    cap(c, ctx, "THE SCAN", r.x, r.y + 10);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;

    #[test]
    fn the_indices_name_membranes_own_settings() {
        for (i, n) in NAMES.iter().enumerate() {
            assert_eq!(super::super::membrane::control_name(i), *n, "control {i}");
        }
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        let mut app = super::super::membrane::slide_test_app();
        let dir = std::env::temp_dir().join(format!("membrane-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn App, &SPEC, &dir);
    }

    #[test]
    fn a_double_tap_on_a_macro_puts_it_back() {
        let mut app = super::super::membrane::slide_test_app();
        let dir = std::env::temp_dir().join(format!("membrane-slide-dt-{}", std::process::id()));
        app.set_slide_dir(dir);
        let first = super::super::membrane::control_text(STIFF, &app);
        let x = crate::ui_kit::slide_kit::macro_x(0) as f32 + 30.0;
        let y = crate::ui_kit::slide_kit::MACRO_Y as f32 + 30.0;
        app.slint_pointer_wide(x, y, 0.0);
        app.slint_pointer_wide(x + 60.0, y, 0.0);
        app.slint_pointer_wide(-1.0, -1.0, 0.0);
        assert_ne!(super::super::membrane::control_text(STIFF, &app), first, "the drag moved it");
        for _ in 0..2 {
            app.slint_pointer_wide(x, y, 0.0);
            app.slint_pointer_wide(-1.0, -1.0, 0.0);
        }
        assert_eq!(super::super::membrane::control_text(STIFF, &app), first, "two taps put it back");
    }
}
