//! Marbles' slide, the "Stairs" look: HOME is the last two seconds of the three voltages as the stairs they are (X1 to
//! X3 held between gates, the T gates as ticks under them); GATES, DEJA VU, VOLTAGE and SCALE hold the module's
//! controls. Marbles makes no sound, so the colours are few: ink and one red. Everything shown is what the module
//! reports (`marbles.rs`); the slide only draws it and moves the same controls the menu does.

use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Page, Preset, SlideSpec, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::Face;

// The control indices of `marbles.rs` (a test checks their names).
pub const RATE: usize = 0;
pub const T_BIAS: usize = 1;
pub const JITTER: usize = 2;
pub const DEJA_VU: usize = 3;
pub const LENGTH: usize = 4;
pub const SPREAD: usize = 5;
pub const X_BIAS: usize = 6;
pub const STEPS: usize = 7;
pub const GATE_LEN: usize = 8;
pub const Y_DIV: usize = 9;
pub const T_MODEL: usize = 10;
pub const T_RANGE: usize = 11;
pub const X_RANGE: usize = 12;
pub const SCALE: usize = 13;
pub const DV_MODE: usize = 14;
pub const X_MODE: usize = 15;
pub const OCTAVE: usize = 16;
pub const NAMES: [&str; 17] = ["Rate", "T Bias", "Jitter", "Deja Vu", "Length", "Spread", "X Bias", "Steps", "Gate Length", "Y Divider", "T Model", "T Range", "X Range", "Scale", "Deja Vu Mode", "X Mode", "Octave"];

const N_: Bl = Bl::Normal;

pub const LIGHT: Pal = Pal { dark: false, bg: 0xf3f0ea, fg: 0x17171a, dim: 0x6b6a68, hair: 0xdcd8cf, acc: 0xdf4426, acc2: 0x17171a, card: 0xece8df, card2: 0xe2ded3, chip: 0xe6e2d8, chip_t: 0x17171a, on: 0xdf4426, on_t: 0xf3f0ea, mid: 0x8a8782, core: 0x17171a };
pub const DARK: Pal = Pal { dark: true, bg: 0x0f0f12, fg: 0xf1efe8, dim: 0x8f8d88, hair: 0x242428, acc: 0xff7a52, acc2: 0xf1efe8, card: 0x17171b, card2: 0x1f1f24, chip: 0x1a1a1f, chip_t: 0xd6d3cc, on: 0xff7a52, on_t: 0x0f0f12, mid: 0x6d6b67, core: 0xf1efe8 };

static PANELS: [Panel; 5] = [Panel { name: "HOME", width: W }, Panel { name: "GATES", width: W }, Panel { name: "DEJA VU", width: W }, Panel { name: "VOLTAGE", width: W }, Panel { name: "SCALE", width: W }];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 4] = [
    Page { name: "GATES", note: "Three random gates. The model decides how T1 to T3 relate; rate and range set the pace, jitter loosens the timing.", ctrls: &[RATE, T_MODEL, T_BIAS, JITTER, GATE_LEN, T_RANGE], graph: g_gates },
    Page { name: "DEJA VU", note: "How much it repeats itself. Up, the loop locks; the length is how many steps go round.", ctrls: &[DEJA_VU, LENGTH, DV_MODE], graph: g_loop },
    Page { name: "VOLTAGE", note: "Where the voltages land: spread widens the odds, bias leans them, steps turns the glide into stairs.", ctrls: &[SPREAD, X_BIAS, STEPS, X_MODE], graph: g_density },
    Page { name: "SCALE", note: "The notes the stairs may stand on, and the span they cover. The dots are where X1 to X3 are now.", ctrls: &[SCALE, X_RANGE, OCTAVE, Y_DIV], graph: g_range },
];

macro_rules! pre {
    ($n:expr, [$(($c:expr, $v:expr)),* $(,)?]) => { Preset { name: $n, vals: &[$(($c, $v)),*] } };
}

static PRESETS: [Preset; 7] = [
    pre!("LOOSE LOOP", [(DEJA_VU, 0.55), (LENGTH, 0.5), (SPREAD, 0.5), (STEPS, 0.6)]),
    pre!("FREE FALL", [(DEJA_VU, 0.0), (SPREAD, 0.6), (T_MODEL, 0.0), (STEPS, 0.55)]),
    pre!("LOCKED EIGHT", [(DEJA_VU, 1.0), (LENGTH, 0.47), (SPREAD, 0.5), (STEPS, 0.6)]),
    pre!("NARROW WALK", [(SPREAD, 0.12), (X_BIAS, 0.5), (DEJA_VU, 0.3), (STEPS, 0.8)]),
    pre!("CLUSTERS", [(T_MODEL, 0.17), (T_BIAS, 0.55), (SPREAD, 0.6), (DEJA_VU, 0.2)]),
    pre!("DRUM BRAIN", [(T_MODEL, 0.33), (T_BIAS, 0.45), (DEJA_VU, 0.85), (LENGTH, 0.33), (JITTER, 0.05)]),
    pre!("WIDE EDGES", [(SPREAD, 0.95), (X_BIAS, 0.5), (STEPS, 0.2), (DEJA_VU, 0.1)]),
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "marbles",
    title: "MARBLES",
    sub: "STAIRS",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero: hero,
    pad: Some((STEPS, X_BIAS)),
    pad_box: crate::ui_kit::slide_kit::HERO,
    macros: [DEJA_VU, SPREAD, X_BIAS, STEPS, T_BIAS],
    presets: &PRESETS,
    pages: &PAGES,
};

/// A lane's points across `r`, oldest at the left; `f` turns a value into 0..1.
fn lane_pts(l: &[f32], r: Rect, hi: f32) -> Vec<(f32, f32)> {
    let n = l.len().max(2);
    l.iter().enumerate().map(|(i, v)| (r.x as f32 + i as f32 / (n - 1) as f32 * r.w as f32, r.y as f32 + r.h as f32 - (*v / hi).clamp(0.0, 1.0) * r.h as f32)).collect()
}

/// The gate ticks of a lane: where it rises through one half.
fn ticks(l: &[f32]) -> Vec<usize> {
    (1..l.len()).filter(|i| l[*i] > 0.5 && l[i - 1] <= 0.5).collect()
}

fn hero(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let (top, bot) = (r.y + 8, r.y + r.h - 40);
    let area = Rect::new(r.x + 8, top, r.w - 16, bot - top);
    {
        let mut pen = Pen::new(c);
        // the allowed levels
        for k in 0..=8 {
            let y = area.y as f32 + k as f32 * area.h as f32 / 8.0;
            pen.rect(area.x as f32, y - 0.5, area.w as f32, 1.0, p.hair, 1.0, N_);
        }
    }
    let live = ctx.lanes.len() >= 6 && ctx.lanes[3].iter().any(|v| *v != 0.0);
    if live {
        let cols = [p.fg, p.acc, p.dim];
        for (k, col) in cols.iter().enumerate() {
            let pts = lane_pts(&ctx.lanes[3 + k], area, 1.0);
            let mut pen = Pen::new(c);
            pen.polyline(&pts, 2.5, *col, 1.0);
            if let Some(last) = pts.last() {
                pen.disc(last.0, last.1, 5.0, *col, 1.0, N_);
            }
        }
        // the gates under the stairs
        let row = Rect::new(area.x, bot + 10, area.w, 24);
        for k in 0..3 {
            let l = &ctx.lanes[k];
            let cols = [p.fg, p.acc, p.dim];
            let mut pen = Pen::new(c);
            for t in ticks(l) {
                let x = row.x as f32 + t as f32 / (l.len() - 1).max(1) as f32 * row.w as f32;
                pen.rect(x - 1.0, (row.y + k as i32 * 8) as f32, 2.0, 6.0, cols[k], 1.0, N_);
            }
        }
        txt(c, "X1 X2 X3 OVER THE LAST 2 S · T1 T2 T3 UNDER", r.x + r.w - 8, r.y + r.h - 6, Face::M14, p.dim, 1, 0.0);
    } else {
        // not running: the levels rest at the middle with a hint, never a made-up trace
        let y = area.y as f32 + area.h as f32 / 2.0;
        let mut pen = Pen::new(c);
        pen.dashed(area.x as f32, (area.x + area.w) as f32, y, 8.0, 6.0, 2.0, p.dim, 0.8);
        txt(c, "STOPPED · F3 RUNS IT", area.x + area.w / 2, y as i32 - 12, Face::S14, p.dim, 0, 1.0);
    }
    txt(c, &format!("{} · {}", ctx.t(T_MODEL).to_uppercase(), ctx.t(SCALE).to_uppercase()), r.x + 8, r.y + r.h - 6, Face::M14, p.dim, -1, 0.0);
}

fn g_gates(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let cols = [p.fg, p.acc, p.dim];
    let live = ctx.lanes.len() >= 3 && ctx.lanes[0].iter().any(|v| *v != 0.0);
    for k in 0..3 {
        let y = r.y + 4 + k as i32 * 34;
        Pen::new(c).rect(r.x as f32, y as f32 + 26.0, r.w as f32, 1.0, p.hair, 1.0, N_);
        txt(c, &format!("T{}", k + 1), r.x, y + 18, Face::M14, p.dim, -1, 0.0);
        if live {
            let l = &ctx.lanes[k];
            let mut pen = Pen::new(c);
            for t in ticks(l) {
                let x = (r.x + 24) as f32 + t as f32 / (l.len() - 1).max(1) as f32 * (r.w - 28) as f32;
                pen.rect(x - 1.5, y as f32 + 4.0, 3.0, 20.0, cols[k], 1.0, N_);
            }
        }
    }
    txt(c, &ctx.t(T_MODEL).to_uppercase(), r.x, r.y + r.h - 8, Face::S14, p.fg, -1, 0.5);
    if !live {
        cap(c, ctx, "F3 RUNS", r.x + r.w, r.y + r.h - 8);
    }
}

fn g_loop(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let len = 1 + (ctx.n(LENGTH) * 15.0).round() as usize;
    let (cx, cy, rad) = ((r.x + r.w / 2) as f32, (r.y + r.h / 2 - 8) as f32, 62.0f32);
    let dv = ctx.n(DEJA_VU);
    let mut pen = Pen::new(c);
    pen.ring(cx, cy, rad, 1.0, p.hair, 1.0, N_);
    for i in 0..len {
        let a = -PI_2 + i as f32 / len as f32 * std::f32::consts::TAU;
        let (x, y) = (cx + rad * a.cos(), cy + rad * a.sin());
        // a step repeats when the deja vu is up; below, it is fresh
        let fresh = hs(i as f32 * 3.7 + 1.0) >= dv;
        if fresh {
            pen.ring(x, y, 6.0, 2.0, p.acc, 1.0, N_);
        } else {
            pen.disc(x, y, 7.0, p.fg, 1.0, N_);
        }
    }
    pen.disc(cx, cy, 4.0 + dv * 18.0, p.acc, 0.25 + dv * 0.6, N_);
    drop(pen);
    txt(c, &format!("{len} STEPS"), cx as i32, r.y + r.h - 8, Face::S14, p.fg, 0, 0.5);
}
const PI_2: f32 = std::f32::consts::FRAC_PI_2;

/// The odds of a landing place across the voltage range: spread widens them, bias leans them.
fn density(u: f32, spread: f32, bias: f32) -> f32 {
    let d = u - bias;
    if spread < 0.5 {
        let sg = 0.012 + spread * 2.0 * 0.15;
        (-d * d / (2.0 * sg * sg)).exp()
    } else if spread < 0.8 {
        let k = (spread - 0.5) / 0.3;
        let sg = 0.162 + k * 0.3;
        (-d * d / (2.0 * sg * sg)).exp() * (1.0 - k) + k
    } else {
        let k = (spread - 0.8) / 0.2;
        let e = (0.3 + 1.4 * bias) * (-((1.0 - u) / 0.1).powi(2)).exp() + (0.3 + 1.4 * (1.0 - bias)) * (-(u / 0.1).powi(2)).exp();
        (1.0 - k) + k * (0.12 + e)
    }
}

fn g_density(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let area = Rect::new(r.x, r.y + 8, r.w, r.h - 44);
    let (sp, bi) = (ctx.n(SPREAD), ctx.n(X_BIAS));
    fill_under(c, area, 60, p.acc, 0.35, |u| density(u, sp, bi) * 0.9);
    plot(c, area, 60, 2.0, p.acc, |u| density(u, sp, bi) * 0.9);
    // where the last three landed
    if ctx.lanes.len() >= 6 {
        let mut pen = Pen::new(c);
        for k in 0..3 {
            if let Some(v) = ctx.lanes[3 + k].last() {
                let x = area.x as f32 + v.clamp(0.0, 1.0) * area.w as f32;
                pen.rect(x - 1.0, area.y as f32, 2.0, area.h as f32 + 6.0, p.fg, 0.8, N_);
            }
        }
    }
    cap(c, ctx, "WHERE THE VOLTAGES LAND", r.x, r.y + r.h - 22);
    cap(c, ctx, &format!("STEPS {}", ctx.t(STEPS)), r.x, r.y + r.h - 4);
}

fn g_range(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let y = (r.y + r.h / 2 - 10) as f32;
    {
        let mut pen = Pen::new(c);
        pen.rect(r.x as f32, y - 1.0, r.w as f32, 2.0, p.hair, 1.0, N_);
        // the span: Narrow 0..2 V, Positive 0..5 V, Full -5..5 V, on a -5..5 V axis
        let (lo, hi) = match ctx.step(X_RANGE) {
            0 => (0.0, 2.0),
            1 => (0.0, 5.0),
            _ => (-5.0, 5.0),
        };
        let px = |v: f32| r.x as f32 + (v + 5.0) / 10.0 * r.w as f32;
        pen.rect(px(lo), y - 7.0, px(hi) - px(lo), 14.0, p.acc, 0.35, N_);
        for v in [-5.0f32, 0.0, 5.0] {
            pen.rect(px(v) - 0.5, y - 12.0, 1.0, 24.0, p.dim, 0.8, N_);
        }
        if ctx.lanes.len() >= 6 {
            for k in 0..3 {
                if let Some(u) = ctx.lanes[3 + k].last() {
                    pen.disc(px(lo) + u.clamp(0.0, 1.0) * (px(hi) - px(lo)), y, 6.0, p.fg, 1.0, N_);
                }
            }
        }
    }
    cap(c, ctx, "-5 V", r.x, (y + 32.0) as i32);
    cap(c, ctx, "5 V", r.x + r.w - 26, (y + 32.0) as i32);
    txt(c, &format!("{} · {}", ctx.t(SCALE).to_uppercase(), ctx.t(OCTAVE)), r.x, r.y + r.h - 8, Face::S14, p.fg, -1, 0.5);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_indices_name_marbles_own_controls() {
        for (i, n) in NAMES.iter().enumerate() {
            assert_eq!(super::super::marbles::control_name(i), *n, "control {i}");
        }
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        use crate::app::App;
        let modbus = std::sync::Arc::new(crate::modbus::ModBus::new());
        let mut app = { let _ = &modbus; super::super::marbles::slide_test_app() };
        let dir = std::env::temp_dir().join(format!("marbles-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn App, &SPEC, &dir);
    }

    #[test]
    fn running_it_draws_the_stairs_from_the_modules_own_lanes() {
        use crate::app::{App, Input};
        let hero_ink = |px: &[u8]| (96 * 800..262 * 800).filter(|i| px[i * 4] != px[0] || px[i * 4 + 1] != px[1]).count();
        let mut stopped = super::super::marbles::slide_test_app();
        stopped.set_slide_dir(std::env::temp_dir().join(format!("marbles-live-a-{}", std::process::id())));
        stopped.tick(&Input::default());
        let rest = hero_ink(&stopped.paint_window(0, 800, 432));
        let mut app = super::super::marbles::slide_test_app();
        app.set_slide_dir(std::env::temp_dir().join(format!("marbles-live-b-{}", std::process::id())));
        let mut proc = app.audio_processor().expect("a processor");
        app.toggle_running();
        let mut buf = vec![0.0f32; 512 * 2];
        for _ in 0..600 {
            proc.process(&mut buf, 2, 48_000.0);
        }
        app.tick(&Input::default());
        let running = hero_ink(&app.paint_window(0, 800, 432));
        assert!(running > rest + 300, "the stairs and ticks are drawn: {running} marked pixels running, {rest} stopped");
    }
}
