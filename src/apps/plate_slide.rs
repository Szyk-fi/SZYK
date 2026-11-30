//! Plate's slide, the "Plate" look: HOME is the plate itself. Its 36 modes at the levels the audio thread reports
//! make the sand (dark where the plate is moving, light along the nodal lines), the sixteen pads sit where they
//! strike it, and the pickup is the dot you drag. TONE, RING and PICKUP hold the five settings of `plate.rs`.

use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Page, Preset, SlideSpec, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::Face;
use std::f32::consts::PI;

// The setting indices of `plate.rs` (a test checks their names).
pub const ROOT: usize = 0;
pub const DECAY: usize = 1;
pub const MATERIAL: usize = 2;
pub const PICKUP_X: usize = 3;
pub const PICKUP_Y: usize = 4;
pub const NAMES: [&str; 5] = ["Root", "Decay", "Material", "Pickup X", "Pickup Y"];

const N_: Bl = Bl::Normal;

pub const LIGHT: Pal = Pal { dark: false, bg: 0xeef2f5, fg: 0x10242e, dim: 0x5d7380, hair: 0xd3dde3, acc: 0x2a6f97, acc2: 0xc2571a, card: 0xe2e9ee, card2: 0xd3dde3, chip: 0xdae3e9, chip_t: 0x10242e, on: 0x2a6f97, on_t: 0xeef2f5, mid: 0x6f8fa3, core: 0x10242e };
pub const DARK: Pal = Pal { dark: true, bg: 0x08141c, fg: 0xe6f0f5, dim: 0x8aa3b0, hair: 0x15303d, acc: 0x6cc6ee, acc2: 0xffb066, card: 0x0e202b, card2: 0x15303d, chip: 0x122834, chip_t: 0xd2e6ef, on: 0x6cc6ee, on_t: 0x08141c, mid: 0x5f8599, core: 0xe6f0f5 };

static PANELS: [Panel; 4] = [Panel { name: "HOME", width: W }, Panel { name: "TONE", width: W }, Panel { name: "RING", width: W }, Panel { name: "PICKUP", width: W }];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 3] = [
    Page { name: "TONE", note: "The pitch of the lowest mode, and how stiff the metal is. Soft material lets the high modes die fast; hard keeps them ringing.", ctrls: &[ROOT, MATERIAL], graph: g_tone },
    Page { name: "RING", note: "How long the plate rings after a strike. The low mode lasts longest; the high modes fade first, and sooner with soft material.", ctrls: &[DECAY], graph: g_ring },
    Page { name: "PICKUP", note: "Where the pickup listens. In the exact middle every even mode is silent, off centre they all sing.", ctrls: &[PICKUP_X, PICKUP_Y], graph: g_pickup },
];

macro_rules! pre {
    ($n:expr, [$(($c:expr, $v:expr)),* $(,)?]) => { Preset { name: $n, vals: &[$(($c, $v)),*] } };
}

static PRESETS: [Preset; 6] = [
    pre!("PLATE", [(ROOT, 0.40), (DECAY, 0.56), (MATERIAL, 0.36), (PICKUP_X, 0.30), (PICKUP_Y, 0.38)]),
    pre!("SMALL BELL", [(ROOT, 0.62), (DECAY, 0.72), (MATERIAL, 0.20), (PICKUP_X, 0.30), (PICKUP_Y, 0.38)]),
    pre!("GONG", [(ROOT, 0.10), (DECAY, 0.92), (MATERIAL, 0.10), (PICKUP_X, 0.22), (PICKUP_Y, 0.30)]),
    pre!("SHEET", [(ROOT, 0.46), (DECAY, 0.24), (MATERIAL, 0.90), (PICKUP_X, 0.40), (PICKUP_Y, 0.26)]),
    pre!("GLASS", [(ROOT, 0.78), (DECAY, 0.82), (MATERIAL, 0.14), (PICKUP_X, 0.34), (PICKUP_Y, 0.44)]),
    pre!("CENTRE", [(ROOT, 0.40), (DECAY, 0.60), (MATERIAL, 0.36), (PICKUP_X, 0.50), (PICKUP_Y, 0.50)]),
];

/// The plate square of the hero: where a finger moves the pickup.
pub const PLATE: Rect = Rect::new(24, 96, 166, 166);

pub static SPEC: SlideSpec = SlideSpec {
    key: "plate",
    title: "PLATE",
    sub: "PLATE",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero: hero,
    pad: Some((PICKUP_X, PICKUP_Y)),
    pad_box: PLATE,
    macros: [DECAY, MATERIAL, ROOT, PICKUP_X, PICKUP_Y],
    presets: &PRESETS,
    pages: &PAGES,
};

/// Where pad `i` strikes the plate (0..1 each way, pad 0 top-left): the same as `plate.rs`.
fn pad_place(i: usize) -> (f32, f32) {
    ((i % 4) as f32 * 0.25 + 0.125, (i / 4) as f32 * 0.25 + 0.125)
}

fn level(ctx: &Ctx, k: usize) -> f32 {
    ctx.lanes.first().and_then(|l| l.get(k)).copied().unwrap_or(0.0).clamp(0.0, 1.0)
}

/// The sand in slow motion: dark where the plate moves, bare along its nodal lines.
fn sand(c: &mut Canvas, ctx: &Ctx, r: Rect, still_ok: bool) {
    const G: usize = 41;
    let p = &ctx.pal;
    let cell = r.w as f32 / G as f32;
    let mut shape = [[0.0f32; G]; 6];
    for (m, row) in shape.iter_mut().enumerate() {
        for (g, v) in row.iter_mut().enumerate() {
            *v = ((m + 1) as f32 * PI * (g as f32 + 0.5) / G as f32).sin();
        }
    }
    let turn: Vec<f32> = (0..36usize)
        .map(|k| {
            let ratio = (((k % 6 + 1).pow(2) + (k / 6 + 1).pow(2)) as f32) * 0.5;
            level(ctx, k) * (std::f32::consts::TAU * ctx.secs * ratio * 0.12).cos()
        })
        .collect();
    let mut field = [[0.0f32; G]; G];
    let mut top = 0.0f32;
    for (gy, row) in field.iter_mut().enumerate() {
        for (gx, v) in row.iter_mut().enumerate() {
            let mut d = 0.0;
            for (k, t) in turn.iter().enumerate() {
                if t.abs() > 0.004 {
                    d += t * shape[k % 6][gx] * shape[k / 6][gy];
                }
            }
            *v = d.abs();
            top = top.max(*v);
        }
    }
    let still = !(top > 0.004);
    for (gy, row) in field.iter().enumerate() {
        for (gx, v) in row.iter().enumerate() {
            // sand piles where the plate is at rest: a bare plate keeps it all
            let rest = if still { still_ok as i32 as f32 * 0.5 } else { (1.0 - (v / top.max(1e-4) * 3.0).min(1.0)).powi(2) };
            if rest > 0.04 {
                Pen::new(c).rect(r.x as f32 + gx as f32 * cell, r.y as f32 + gy as f32 * cell, cell + 0.5, cell + 0.5, p.acc, rest * 0.75, N_);
            }
        }
    }
}

fn hero(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let pl = PLATE;
    Pen::new(c).rect(pl.x as f32, pl.y as f32, pl.w as f32, pl.h as f32, p.card, 1.0, N_);
    sand(c, ctx, pl, true);
    // the 4 x 4 pads, where they strike
    for i in 0..16 {
        let (x, y) = pad_place(i);
        Pen::new(c).ring(pl.x as f32 + x * pl.w as f32, pl.y as f32 + y * pl.h as f32, 5.0, 1.5, p.fg, 0.5, N_);
    }
    // the pickup
    let (px, py) = (pl.x as f32 + ctx.n(PICKUP_X) * pl.w as f32, pl.y as f32 + (1.0 - ctx.n(PICKUP_Y)) * pl.h as f32);
    Pen::new(c).disc(px, py, 9.0, p.acc2, 1.0, N_);
    Pen::new(c).ring(px, py, 12.0, 2.0, p.fg, 1.0, N_);
    Pen::new(c).rect(pl.x as f32, pl.y as f32, pl.w as f32, 1.5, p.hair, 1.0, N_);
    // the 36 modes: a 6 x 6 board of their levels, the lowest top left
    let bx = pl.x + pl.w + 30;
    let cs = 24;
    cap(c, ctx, "THE 36 MODES", bx, r.y + 14);
    for k in 0..36 {
        let (cx, cy) = (bx + (k % 6) as i32 * (cs + 2), r.y + 24 + (k / 6) as i32 * (cs - 2));
        Pen::new(c).rect(cx as f32, cy as f32, cs as f32, (cs - 4) as f32, p.card2, 1.0, N_);
        let l = level(ctx, k).sqrt();
        Pen::new(c).rect(cx as f32, cy as f32, cs as f32, (cs - 4) as f32, p.acc, 0.15 + 0.85 * l, N_);
    }
    // the readings
    let rx = bx + 6 * (cs + 2) + 40;
    txt(c, &ctx.t(ROOT).to_uppercase(), rx, r.y + 46, Face::C24, p.fg, -1, 0.0);
    cap(c, ctx, "ROOT", rx, r.y + 68);
    txt(c, &ctx.t(DECAY).to_uppercase(), rx, r.y + 110, Face::C24, p.fg, -1, 0.0);
    cap(c, ctx, "DECAY", rx, r.y + 132);
    txt(c, &ctx.t(MATERIAL).to_uppercase(), rx + 150, r.y + 46, Face::C24, p.fg, -1, 0.0);
    cap(c, ctx, "MATERIAL", rx + 150, r.y + 68);
    let lv = ctx.meter("Level").max(0.0);
    Pen::new(c).rect((rx + 150) as f32, (r.y + 100) as f32, 120.0, 8.0, p.hair, 1.0, N_);
    Pen::new(c).rect((rx + 150) as f32, (r.y + 100) as f32, 120.0 * lv.min(1.0), 8.0, p.acc, 1.0, N_);
    cap(c, ctx, "LEVEL", rx + 150, r.y + 132);
}

fn g_tone(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    // the 36 modes as a bar each, in order of pitch: where the material puts their levels
    let n = 36usize;
    let bw = r.w as f32 / n as f32;
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by_key(|k| (k % 6 + 1).pow(2) + (k / 6 + 1).pow(2));
    for (i, k) in order.iter().enumerate() {
        let l = level(ctx, *k).sqrt();
        let h = 6.0 + l * (r.h as f32 - 60.0);
        Pen::new(c).rect(r.x as f32 + i as f32 * bw + 1.0, (r.y + r.h - 28) as f32 - h, bw - 2.0, h, p.acc, 1.0, N_);
    }
    cap(c, ctx, "MODES, LOW TO HIGH", r.x, r.y + r.h - 4);
    txt(c, &ctx.t(ROOT).to_uppercase(), r.x + r.w, r.y + 20, Face::C24, p.fg, 1, 0.0);
}

fn g_ring(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let seconds = 0.3 * 40f32.powf(ctx.n(DECAY));
    let area = Rect::new(r.x, r.y + 8, r.w, r.h - 36);
    // the lowest mode, and the highest (ratio 36), fading
    for (ratio, col, a) in [(1.0f32, p.acc, 1.0), (18.5, p.acc2, 1.0), (36.0, p.acc2, 0.5)] {
        let t = seconds / (1.0 + (ratio - 1.0) * (0.05 + 1.2 * ctx.n(MATERIAL)));
        let span = seconds * 1.2;
        let pts: Vec<(f32, f32)> = (0..=60)
            .map(|i| {
                let x = i as f32 / 60.0;
                (area.x as f32 + x * area.w as f32, (area.y + area.h) as f32 - (-(x * span) / t).exp() * area.h as f32)
            })
            .collect();
        Pen::new(c).polyline(&pts, 2.5, col, a);
    }
    cap(c, ctx, &format!("LOW MODE RINGS {:.1} S", seconds), r.x, r.y + r.h - 4);
}

fn g_pickup(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let s = r.h.min(r.w) - 36;
    let pl = Rect::new(r.x, r.y + 4, s, s);
    Pen::new(c).rect(pl.x as f32, pl.y as f32, s as f32, s as f32, p.card, 1.0, N_);
    let (fx, fy) = (ctx.n(PICKUP_X), ctx.n(PICKUP_Y));
    // how loudly the pickup hears each of the first 36 modes: shape(k, x, y)
    for k in 0..36usize {
        let (m, n) = ((k % 6 + 1) as f32, (k / 6 + 1) as f32);
        let hear = ((m * PI * fx).sin() * (n * PI * (1.0 - fy)).sin()).abs();
        let (cx, cy) = (pl.x + (k % 6) as i32 * s / 6, pl.y + (k / 6) as i32 * s / 6);
        Pen::new(c).rect(cx as f32 + 1.0, cy as f32 + 1.0, (s / 6 - 2) as f32, (s / 6 - 2) as f32, p.acc, 0.1 + 0.9 * hear, N_);
    }
    cap(c, ctx, "HEARD, 6 X 6 MODES", r.x, r.y + r.h - 4);
    txt(c, &format!("{} / {}", ctx.t(PICKUP_X), ctx.t(PICKUP_Y)), r.x + r.w, r.y + 20, Face::C24, p.fg, 1, 0.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_indices_name_plates_own_settings() {
        for (i, n) in NAMES.iter().enumerate() {
            assert_eq!(super::super::plate::control_name(i), *n, "control {i}");
        }
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        use crate::app::App;
        let mut app = super::super::plate::slide_test_app();
        let dir = std::env::temp_dir().join(format!("plate-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn App, &SPEC, &dir);
    }
}
