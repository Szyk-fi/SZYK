//! Veils' slide, the "Curve" look: HOME is the response every channel's gain goes through. The curve for each of
//! the four VCAs is drawn in decibels (exponential is a straight line there, linear bends), with a dot at where
//! that channel's gain slider puts it, and the four levels beside it. GAINS, RESPONSE and INPUTS hold the controls
//! of `mi_analog.rs`, and INPUTS picks what each VCA listens to (they hear nothing until they are patched).

use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::mi_analog::veils_gain;
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Page, Preset, SlideSpec, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::Face;

// The control indices of Veils (a test checks their names): four gains, four responses, the monitor, then the
// four audio inputs (extra rows).
pub const GAIN_1: usize = 0;
pub const RESPONSE_1: usize = 4;
pub const MONITOR: usize = 8;
pub const IN_1: usize = 9;
pub const NAMES: [&str; 13] = ["Gain 1", "Gain 2", "Gain 3", "Gain 4", "Response 1", "Response 2", "Response 3", "Response 4", "Monitor", "In 1", "In 2", "In 3", "In 4"];

const N_: Bl = Bl::Normal;

pub const LIGHT: Pal = Pal { dark: false, bg: 0xf2eef6, fg: 0x1d1530, dim: 0x6e6485, hair: 0xded6e8, acc: 0x6a3fb5, acc2: 0xc2410c, card: 0xe7e0ef, card2: 0xd8cfe4, chip: 0xe0d8ea, chip_t: 0x1d1530, on: 0x6a3fb5, on_t: 0xf2eef6, mid: 0x9283ad, core: 0x1d1530 };
pub const DARK: Pal = Pal { dark: true, bg: 0x0d0a16, fg: 0xf0eafa, dim: 0xa093ba, hair: 0x261d3a, acc: 0xb48cff, acc2: 0xffa24c, card: 0x151024, card2: 0x261d3a, chip: 0x1c1530, chip_t: 0xe3daf3, on: 0xb48cff, on_t: 0x0d0a16, mid: 0x7d6ea0, core: 0xf0eafa };

static PANELS: [Panel; 4] = [Panel { name: "HOME", width: W }, Panel { name: "GAINS", width: W }, Panel { name: "RESPONSE", width: W }, Panel { name: "INPUTS", width: W }];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 3] = [
    Page { name: "GAINS", note: "How far each of the four VCAs opens. A control voltage on a channel adds to this, so the slider is where it rests.", ctrls: &[GAIN_1, GAIN_1 + 1, GAIN_1 + 2, GAIN_1 + 3], graph: g_gains },
    Page { name: "RESPONSE", note: "Exponential keeps the quiet end quiet, so fades feel natural; linear is gain equals control. The monitor picks which output the screen meters.", ctrls: &[RESPONSE_1, RESPONSE_1 + 1, RESPONSE_1 + 2, RESPONSE_1 + 3, MONITOR], graph: g_response },
    Page { name: "INPUTS", note: "What each VCA listens to. Pick another app's sound for every channel; an unpatched channel is silent. Turn the slider to step through the sources.", ctrls: &[IN_1, IN_1 + 1, IN_1 + 2, IN_1 + 3], graph: g_inputs },
];

macro_rules! pre {
    ($n:expr, [$(($c:expr, $v:expr)),* $(,)?]) => { Preset { name: $n, vals: &[$(($c, $v)),*] } };
}

static PRESETS: [Preset; 6] = [
    pre!("EVEN FOUR", [(0, 0.8), (1, 0.8), (2, 0.8), (3, 0.8), (4, 1.0), (5, 1.0), (6, 1.0), (7, 1.0)]),
    pre!("STAIRS", [(0, 0.95), (1, 0.75), (2, 0.55), (3, 0.35), (4, 1.0), (5, 1.0), (6, 1.0), (7, 1.0)]),
    pre!("SOFT KNEE", [(0, 0.8), (1, 0.8), (2, 0.8), (3, 0.8), (4, 0.2), (5, 0.2), (6, 0.2), (7, 0.2)]),
    pre!("SHARP EXP", [(0, 0.85), (1, 0.85), (2, 0.85), (3, 0.85), (4, 0.0), (5, 0.0), (6, 0.0), (7, 0.0)]),
    pre!("SINGLE VEIL", [(0, 1.0), (1, 0.05), (2, 0.05), (3, 0.05), (4, 1.0), (5, 1.0), (6, 1.0), (7, 1.0)]),
    pre!("MIXED LAWS", [(0, 0.8), (1, 0.8), (2, 0.8), (3, 0.8), (4, 1.0), (5, 0.6), (6, 0.3), (7, 0.0)]),
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "veils",
    title: "VEILS",
    sub: "CURVE",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero: hero,
    pad: None,
    pad_box: crate::ui_kit::slide_kit::HERO,
    macros: [GAIN_1, GAIN_1 + 1, GAIN_1 + 2, GAIN_1 + 3, RESPONSE_1],
    presets: &PRESETS,
    pages: &PAGES,
};

fn col(ctx: &Ctx, ch: usize) -> u32 {
    [ctx.pal.acc, ctx.pal.acc2, ctx.pal.mid, ctx.pal.fg][ch % 4]
}

/// A channel's gain at `c` (the slider, 0..1) on its own response, in 0..1 over a 120 dB range.
fn db_pos(g: f32) -> f32 {
    ((20.0 * g.max(1e-6).log10() + 120.0) / 120.0).clamp(0.0, 1.0)
}

fn curves(c: &mut Canvas, ctx: &Ctx, r: Rect, thick: f32) {
    grid(c, ctx, r, 8, 4);
    for ch in 0..4 {
        let resp = ctx.n(RESPONSE_1 + ch);
        let pts: Vec<(f32, f32)> = (0..=60)
            .map(|i| {
                let k = i as f32 / 60.0;
                (r.x as f32 + k * r.w as f32, (r.y + r.h) as f32 - db_pos(veils_gain(k, 0.0, resp)) * r.h as f32)
            })
            .collect();
        Pen::new(c).polyline(&pts, thick, col(ctx, ch), 0.9);
        let k = ctx.n(GAIN_1 + ch);
        let (x, y) = (r.x as f32 + k * r.w as f32, (r.y + r.h) as f32 - db_pos(veils_gain(k, 0.0, resp)) * r.h as f32);
        Pen::new(c).disc(x, y, 6.0, col(ctx, ch), 1.0, N_);
        Pen::new(c).ring(x, y, 9.0, 1.5, ctx.pal.fg, 0.7, N_);
    }
}

fn hero(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let area = Rect::new(r.x + 6, r.y + 10, 440, r.h - 34);
    curves(c, ctx, area, 3.0);
    cap(c, ctx, "GAIN IN (SLIDER) \u{2192}   LEVEL OUT, 120 DB", area.x, r.y + r.h - 4);
    // the four channels as veils: each hangs as far as its gain opens
    let bx = r.x + 480;
    for ch in 0..4 {
        let x = bx + ch as i32 * 66;
        let resp = ctx.n(RESPONSE_1 + ch);
        let g = veils_gain(ctx.n(GAIN_1 + ch), 0.0, resp);
        Pen::new(c).rect(x as f32, (r.y + 12) as f32, 54.0, (r.h - 44) as f32, p.card, 1.0, N_);
        Pen::new(c).rect(x as f32, (r.y + 12) as f32, 54.0, (r.h - 44) as f32 * g.sqrt().clamp(0.02, 1.0), col(ctx, ch), 0.75, N_);
        txt(c, &format!("VCA {}", ch + 1), x + 27, r.y + r.h - 14, Face::M14, p.dim, 0, 0.0);
    }
}

fn g_gains(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let bw = r.w / 4;
    for ch in 0..4 {
        let g = veils_gain(ctx.n(GAIN_1 + ch), 0.0, ctx.n(RESPONSE_1 + ch));
        let h = (r.h - 44) as f32;
        let x = (r.x + ch as i32 * bw + 8) as f32;
        Pen::new(c).rect(x, (r.y + 6) as f32, (bw - 16) as f32, h, p.card, 1.0, N_);
        Pen::new(c).rect(x, (r.y + 6) as f32 + h * (1.0 - g.sqrt()), (bw - 16) as f32, h * g.sqrt(), col(ctx, ch), 0.85, N_);
    }
    cap(c, ctx, "WHAT EACH VEIL LETS THROUGH", r.x, r.y + r.h - 4);
}

fn g_response(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let area = Rect::new(r.x, r.y + 8, r.w, r.h - 36);
    curves(c, ctx, area, 2.0);
    cap(c, ctx, "STRAIGHT IN DB IS EXPONENTIAL", r.x, r.y + r.h - 4);
}

fn g_inputs(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    for ch in 0..4 {
        let y = r.y + 6 + ch as i32 * 38;
        Pen::new(c).rect(r.x as f32, y as f32, r.w as f32, 32.0, p.chip, 1.0, N_);
        Pen::new(c).rect(r.x as f32, y as f32, 6.0, 32.0, col(ctx, ch), 1.0, N_);
        txt(c, &format!("VCA {}", ch + 1), r.x + 14, y + 14, Face::M14, p.dim, -1, 0.0);
        txt(c, &ctx.t(IN_1 + ch).to_uppercase(), r.x + 14, y + 29, Face::S14, p.chip_t, -1, 0.5);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_indices_name_veils_own_controls() {
        for (i, n) in NAMES.iter().enumerate() {
            assert_eq!(super::super::mi_analog::veils_control_name(i), *n, "control {i}");
        }
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        use crate::app::App;
        let mut app = super::super::mi_analog::veils_slide_test_app();
        let dir = std::env::temp_dir().join(format!("veils-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn App, &SPEC, &dir);
    }
}
