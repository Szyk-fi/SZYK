//! Tides' slide, the "Curves" look: HOME is the module's own picture, the one ramp-and-fall shape that SLOPE, SHAPE and
//! SMOOTHNESS draw (the same curve the board shows, from `Tides::model`), with the four outputs' levels beside it.
//! RATE, SHAPE and OUTPUTS hold the eight controls of `tides.rs`.

use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Page, Preset, SlideSpec, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::Face;

// The control indices of `tides.rs` (a test checks their names).
pub const FREQUENCY: usize = 0;
pub const SHAPE: usize = 1;
pub const SLOPE: usize = 2;
pub const SMOOTHNESS: usize = 3;
pub const SHIFT: usize = 4;
pub const RAMP: usize = 5;
pub const OUTPUTS: usize = 6;
pub const RANGE: usize = 7;
pub const NAMES: [&str; 8] = ["Frequency", "Shape", "Slope", "Smoothness", "Shift", "Ramp", "Outputs", "Range"];

const N_: Bl = Bl::Normal;

pub const LIGHT: Pal = Pal { dark: false, bg: 0xeef3f3, fg: 0x0d2b33, dim: 0x5f7479, hair: 0xd2dfdf, acc: 0x0a7f8c, acc2: 0xd9622b, card: 0xe3ecec, card2: 0xd5e2e2, chip: 0xdbe7e7, chip_t: 0x0d2b33, on: 0x0a7f8c, on_t: 0xeef3f3, mid: 0x6a8f94, core: 0x0d2b33 };
pub const DARK: Pal = Pal { dark: true, bg: 0x05131a, fg: 0xe8f4f2, dim: 0x84a0a4, hair: 0x14303a, acc: 0x3fd0c8, acc2: 0xffb454, card: 0x0a1d25, card2: 0x11303b, chip: 0x0e2831, chip_t: 0xcfe6e4, on: 0x3fd0c8, on_t: 0x05131a, mid: 0x5d8f94, core: 0xe8f4f2 };

static PANELS: [Panel; 4] = [Panel { name: "HOME", width: W }, Panel { name: "RATE", width: W }, Panel { name: "SHAPE", width: W }, Panel { name: "OUTPUTS", width: W }];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 3] = [
    Page { name: "RATE", note: "How fast it goes round. The range sets the scale, from slow swells to audio, and the ramp says whether it loops or fires once.", ctrls: &[FREQUENCY, RANGE, RAMP], graph: g_rate },
    Page { name: "SHAPE", note: "One ramp and one fall. Slope moves the peak, shape bends both sides, smoothness rounds the corners.", ctrls: &[SLOPE, SHAPE, SMOOTHNESS], graph: g_shape },
    Page { name: "OUTPUTS", note: "Four outputs from the one shape. Shift spreads them apart in time, or in level, by the output mode.", ctrls: &[SHIFT, OUTPUTS], graph: g_outs },
];

macro_rules! pre {
    ($n:expr, [$(($c:expr, $v:expr)),* $(,)?]) => { Preset { name: $n, vals: &[$(($c, $v)),*] } };
}

// Switch positions are fractions of their steps: Ramp AD 0, Looping .5, AR 1; Range Slow 0, Medium .5, Audio 1.
static PRESETS: [Preset; 6] = [
    pre!("SLOW SWELL", [(RANGE, 0.0), (RAMP, 0.5), (FREQUENCY, 0.55), (SLOPE, 0.8), (SHAPE, 0.4), (SMOOTHNESS, 0.5), (SHIFT, 0.25)]),
    pre!("LOOP PAIR", [(RANGE, 0.5), (RAMP, 0.5), (OUTPUTS, 0.67), (FREQUENCY, 0.5), (SLOPE, 0.5), (SHAPE, 0.5), (SMOOTHNESS, 0.1), (SHIFT, 0.5)]),
    pre!("FAST WOBBLE", [(RANGE, 0.5), (RAMP, 0.5), (FREQUENCY, 0.7), (SLOPE, 0.3), (SHAPE, 0.7), (SMOOTHNESS, 0.6), (SHIFT, 0.15)]),
    pre!("AUDIO RATE", [(RANGE, 1.0), (RAMP, 0.5), (FREQUENCY, 0.5), (SLOPE, 0.5), (SMOOTHNESS, 0.3), (SHIFT, 0.3)]),
    pre!("ENVELOPE", [(RAMP, 0.0), (RANGE, 0.5), (FREQUENCY, 0.5), (SLOPE, 0.15), (SHAPE, 0.8), (SMOOTHNESS, 0.0), (SHIFT, 0.1)]),
    pre!("SYNC QUAD", [(RAMP, 0.5), (RANGE, 0.5), (OUTPUTS, 0.67), (FREQUENCY, 0.5), (SLOPE, 0.5), (SHAPE, 0.5), (SMOOTHNESS, 0.0), (SHIFT, 1.0)]),
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "tides",
    title: "TIDES",
    sub: "CURVES",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero: hero,
    pad: Some((SLOPE, SHAPE)),
    pad_box: crate::ui_kit::slide_kit::HERO,
    macros: [FREQUENCY, SLOPE, SHAPE, SMOOTHNESS, SHIFT],
    presets: &PRESETS,
    pages: &PAGES,
};

fn curve_pts(ctx: &Ctx, r: Rect, off: f32) -> Vec<(f32, f32)> {
    let n = ctx.curve.len();
    if n < 2 {
        return Vec::new();
    }
    // Shift moves a copy along the time axis (wrapping), so the outputs show their spread
    let o = (off * n as f32 * 0.5) as usize;
    (0..n).map(|i| {
        let y = ctx.curve[(i + n - o % n) % n].clamp(0.0, 1.0);
        (r.x as f32 + i as f32 / (n - 1) as f32 * r.w as f32, r.y as f32 + r.h as f32 - y * r.h as f32)
    }).collect()
}

fn hero(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let area = Rect::new(r.x + 8, r.y + 12, r.w - 150, r.h - 40);
    grid(c, ctx, area, 8, 4);
    let pts = curve_pts(ctx, area, 0.0);
    if pts.len() > 1 {
        let mut fill = pts.clone();
        fill.push((area.x as f32 + area.w as f32, (area.y + area.h) as f32));
        fill.push((area.x as f32, (area.y + area.h) as f32));
        Pen::new(c).poly(&fill, p.acc, 0.22);
        Pen::new(c).polyline(&pts, 3.0, p.acc, 1.0);
    }
    // the four outputs
    let bx = r.x + r.w - 124;
    for k in 0..4 {
        let v = ctx.meters.get(k).map(|m| m.1).unwrap_or(0.0).clamp(0.0, 1.0);
        let y = r.y + 10 + k as i32 * 30;
        let mut pen = Pen::new(c);
        pen.rect(bx as f32, y as f32, 110.0, 8.0, p.hair, 1.0, N_);
        pen.rect(bx as f32, y as f32, 110.0 * v, 8.0, if k == 0 { p.acc } else { p.acc2 }, 1.0, N_);
        drop(pen);
        txt(c, &format!("OUT {}", k + 1), bx, y + 22, Face::M14, p.dim, -1, 0.0);
    }
    txt(c, &format!("{} · {} · {}", ctx.t(RAMP).to_uppercase(), ctx.t(RANGE).to_uppercase(), ctx.t(FREQUENCY).to_uppercase()), r.x + 8, r.y + r.h - 6, Face::M14, p.dim, -1, 0.0);
    if ctx.running == Some(false) {
        txt(c, "STOPPED · F3 RUNS IT", r.x + r.w - 14, r.y + r.h - 6, Face::S14, p.acc2, 1, 0.8);
    }
}

fn g_rate(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    // the three ranges as three rows; the lit one is the current range
    let names = ["SLOW", "MEDIUM", "AUDIO"];
    let at = ctx.step(RANGE);
    for (i, n) in names.iter().enumerate() {
        let y = r.y + 10 + i as i32 * 34;
        let on = i == at;
        Pen::new(c).rect(r.x as f32, y as f32, r.w as f32, 28.0, if on { p.acc } else { p.chip }, 1.0, N_);
        txt(c, n, r.x + 10, y + 19, Face::S14, if on { p.on_t } else { p.chip_t }, -1, 1.0);
    }
    txt(c, &ctx.t(FREQUENCY).to_uppercase(), r.x, r.y + r.h - 24, Face::C24, p.fg, -1, 0.0);
    cap(c, ctx, &ctx.t(RAMP).to_uppercase(), r.x, r.y + r.h - 4);
}

fn g_shape(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let area = Rect::new(r.x, r.y + 8, r.w, r.h - 36);
    let pts = curve_pts(ctx, area, 0.0);
    if pts.len() > 1 {
        let mut fill = pts.clone();
        fill.push(((area.x + area.w) as f32, (area.y + area.h) as f32));
        fill.push((area.x as f32, (area.y + area.h) as f32));
        Pen::new(c).poly(&fill, p.acc, 0.22);
        Pen::new(c).polyline(&pts, 2.5, p.acc, 1.0);
    }
    cap(c, ctx, "TWO CYCLES", r.x, r.y + r.h - 4);
}

fn g_outs(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let shift = ctx.n(SHIFT);
    for k in 0..4 {
        let row = Rect::new(r.x, r.y + 4 + k as i32 * 34, r.w, 28);
        // each output's copy of the curve, spread by shift
        let pts = curve_pts(ctx, row, shift * k as f32 * 0.5);
        if pts.len() > 1 {
            Pen::new(c).polyline(&pts, 2.0, if k == 0 { p.acc } else { p.acc2 }, 1.0);
        }
    }
    cap(c, ctx, &ctx.t(OUTPUTS).to_uppercase(), r.x, r.y + r.h - 4);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_indices_name_tides_own_controls() {
        for (i, n) in NAMES.iter().enumerate() {
            assert_eq!(super::super::tides::control_name(i), *n, "control {i}");
        }
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        use crate::app::App;
        let modbus = std::sync::Arc::new(crate::modbus::ModBus::new());
        let mut app = { let _ = &modbus; super::super::tides::slide_test_app() };
        let dir = std::env::temp_dir().join(format!("tides-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn App, &SPEC, &dir);
    }
}
