//! CV Tools' slide, the "Patchbay" look: jacks are jacks (a ring that fills with the lane's level, a plug in the
//! middle) and a route is a sagging cable with a plug at each end. HOME is the chosen module's sixteen jacks with the
//! chosen lane's cable and trace; then RACK (all 20 x 16 expander jacks, 320 lanes), LANE, TIME, SHAPE and RANGE.
//! The controls are CV Tools' own play controls (`PlayHost`); nothing here changes what a lane does.

use super::*;
use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Page, Preset, SlideSpec, HERO, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::{self, Face};
use std::f32::consts::{PI, TAU};

const N_: Bl = Bl::Normal;

pub const LIGHT: Pal = Pal { dark: false, bg: 0xe9ebf0, fg: 0x12151c, dim: 0x686b71, hair: 0xc2c4ca, acc: 0x4a4cd0, acc2: 0xb06a00, card: 0xd8dadf, card2: 0xcbcdd2, chip: 0xd8dadf, chip_t: 0x12151c, on: 0x4a4cd0, on_t: 0xe9ebf0, mid: 0x93959b, core: 0x12151c };
pub const DARK: Pal = Pal { dark: true, bg: 0x0e1216, fg: 0xe8eaf0, dim: 0x919499, hair: 0x35393d, acc: 0x7c7ef0, acc2: 0xe0a03a, card: 0x1f2327, card2: 0x2d3035, chip: 0x1f2327, chip_t: 0xe8eaf0, on: 0x7c7ef0, on_t: 0x0e1216, mid: 0x65686d, core: 0xe8eaf0 };

static PANELS: [Panel; 6] = [
    Panel { name: "HOME", width: W },
    Panel { name: "RACK", width: W },
    Panel { name: "LANE", width: W },
    Panel { name: "TIME", width: W },
    Panel { name: "SHAPE", width: W },
    Panel { name: "RANGE", width: W },
];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 5] = [
    Page { name: "RACK", note: "All twenty expander modules, sixteen jacks each: 320 lanes. A ring is a lane at its level; the ringed jack is the chosen one. Tap a jack on HOME to pick it.", ctrls: &[C_BPM, C_MASTER], graph: g_rack },
    Page { name: "LANE", note: "The chosen lane: its level, its source (fifteen, From jack reads an expander input), awake or asleep, inverted.", ctrls: &[C_LEVEL, C_SOURCE, C_AWAKE, C_INVERT], graph: g_lanes },
    Page { name: "TIME", note: "The shared clock, this lane's multiply or divide, swing, human timing, phase and sync.", ctrls: &[C_BPM, C_CLOCK_MOD, C_SWING, C_HUMAN, C_PHASE, C_SYNC], graph: g_time },
    Page { name: "SHAPE", note: "Width bends the hump and the square, slew rounds the steps, attack and release shape the envelope and the follower.", ctrls: &[C_WIDTH, C_SLEW, C_ATTACK, C_RELEASE], graph: g_shape },
    Page { name: "RANGE", note: "Offset and level set where the lane sits; the quantizer snaps it to the lane's scale.", ctrls: &[C_OFFSET, C_LEVEL, C_QUANT, C_INVERT], graph: g_range },
];

const fn src(i: u32) -> f32 {
    i as f32 / 14.0
}
static PRESETS: [Preset; 6] = [
    Preset { name: "LFO", vals: &[(C_SOURCE, src(5)), (C_LEVEL, 1.0), (C_OFFSET, 0.5), (C_SLEW, 0.0), (C_CLOCK_MOD, 3.0 / 8.0)] },
    Preset { name: "RAMP", vals: &[(C_SOURCE, src(0)), (C_LEVEL, 1.0), (C_OFFSET, 0.5), (C_CLOCK_MOD, 2.0 / 8.0)] },
    Preset { name: "GATES", vals: &[(C_SOURCE, src(6)), (C_LEVEL, 1.0), (C_SLEW, 0.0), (C_CLOCK_MOD, 6.0 / 8.0)] },
    Preset { name: "S&H", vals: &[(C_SOURCE, src(7)), (C_LEVEL, 0.8), (C_SLEW, 0.1), (C_CLOCK_MOD, 4.0 / 8.0)] },
    Preset { name: "DRIFT", vals: &[(C_SOURCE, src(8)), (C_LEVEL, 0.5), (C_SLEW, 0.6), (C_CLOCK_MOD, 0.0)] },
    Preset { name: "FROM JACK", vals: &[(C_SOURCE, src(14)), (C_LEVEL, 1.0), (C_OFFSET, 0.5), (C_SLEW, 0.2)] },
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "cv_tools",
    title: "CV TOOLS",
    sub: "PATCHBAY",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero,
    pad: None,
    pad_box: HERO,
    macros: [C_LEVEL, C_OFFSET, C_SLEW, C_BPM, C_CLOCK_MOD],
    presets: &PRESETS,
    pages: &PAGES,
};

// HOME's own keys, in window pixels (the app answers them before the slide does).
pub const PREV: Rect = Rect::new(24, 100, 40, 30);
pub const NEXT: Rect = Rect::new(456, 100, 40, 30);
/// Jack `j` (0..16) of the module on HOME: two rows of eight.
pub fn jack(j: usize) -> Rect {
    Rect::new(28 + (j % 8) as i32 * 58, 140 + (j / 8) as i32 * 62, 52, 56)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Key {
    Jack(usize),
    Prev,
    Next,
}

pub fn key_at(x: f32, y: f32) -> Option<Key> {
    if PREV.contains(x, y) {
        return Some(Key::Prev);
    }
    if NEXT.contains(x, y) {
        return Some(Key::Next);
    }
    (0..JACKS_PER_MODULE).find(|j| jack(*j).contains(x, y)).map(Key::Jack)
}

/// The live meters the pictures read (`CvToolsApp::slide_live` fills them).
fn lane_of(ctx: &Ctx) -> usize {
    ctx.meter("LANE").max(0.0) as usize
}
fn count_of(ctx: &Ctx) -> usize {
    ctx.meter("COUNT").max(1.0) as usize
}
/// A lane's live value from `curve` (NaN: not in use; below -2: asleep).
fn val(ctx: &Ctx, i: usize) -> f32 {
    ctx.curve.get(i).copied().unwrap_or(f32::NAN)
}

/// A patchbay jack: a ring that fills with the value, a plug, a hole.
fn cell(c: &mut Canvas, p: &Pal, x: f32, y: f32, r: f32, v: f32, off: bool, col: u32) {
    let mut pen = Pen::new(c);
    pen.disc(x, y, r, p.bg, 1.0, N_);
    pen.ring(x, y, r, (r * 0.14).max(2.0), if off { p.hair } else { p.dim }, 1.0, N_);
    if !off {
        let a0 = -PI / 2.0;
        pen.arc(x, y, r, (r * 0.2).max(2.5), a0, a0 + (v.abs().clamp(0.0, 1.0) * TAU * 0.999).max(0.06 * TAU), col);
    }
    pen.disc(x, y, r * 0.42, if off { p.hair } else { p.fg }, 1.0, N_);
    pen.disc(x, y, r * 0.18, p.bg, 1.0, N_);
}

/// A sagging cable with a plug at each end.
fn cable(c: &mut Canvas, a: (f32, f32), b: (f32, f32), sag: f32, w: f32, col: u32) {
    let pts: Vec<(f32, f32)> = (0..=32)
        .map(|k| {
            let t = k as f32 / 32.0;
            let u = 1.0 - t;
            let (x0, y0, x1, y1, x2, y2, x3, y3) = (a.0, a.1, a.0, a.1 + sag, b.0, b.1 + sag, b.0, b.1);
            (u * u * u * x0 + 3.0 * u * u * t * x1 + 3.0 * u * t * t * x2 + t * t * t * x3, u * u * u * y0 + 3.0 * u * u * t * y1 + 3.0 * u * t * t * y2 + t * t * t * y3)
        })
        .collect();
    let mut pen = Pen::new(c);
    pen.polyline(&pts, w, col, 1.0);
    pen.disc(a.0, a.1, 8.0, col, 1.0, N_);
    pen.disc(b.0, b.1, 8.0, col, 1.0, N_);
}

/// A cable of fixed shape with the lane's signal travelling down it, dots that swell with the value.
fn flow_cable(c: &mut Canvas, p: &Pal, a: (f32, f32), b: (f32, f32), hist: &[f32], col: u32) {
    let sag = 56.0;
    let at = |t: f32| {
        let u = 1.0 - t;
        let (x1, y1, x2, y2) = (a.0, a.1 + sag, b.0, b.1 + sag);
        (u * u * u * a.0 + 3.0 * u * u * t * x1 + 3.0 * u * t * t * x2 + t * t * t * b.0, u * u * u * a.1 + 3.0 * u * u * t * y1 + 3.0 * u * t * t * y2 + t * t * t * b.1)
    };
    let pts: Vec<(f32, f32)> = (0..=32).map(|k| at(k as f32 / 32.0)).collect();
    let mut pen = Pen::new(c);
    pen.polyline(&pts, 4.0, p.hair, 1.0);
    pen.disc(a.0, a.1, 8.0, p.dim, 1.0, N_);
    pen.disc(b.0, b.1, 8.0, p.dim, 1.0, N_);
    let n = hist.len();
    if n < 2 {
        return;
    }
    for k in 0..=40 {
        let t = k as f32 / 40.0;
        let v = hist[((1.0 - t) * (n - 1) as f32).round() as usize].clamp(-1.0, 1.0).abs();
        let (x, y) = at(t);
        pen.disc(x, y, 2.0 + 4.0 * v, col, 0.35 + 0.65 * v, N_);
    }
}

fn trace(c: &mut Canvas, p: &Pal, r: Rect, a: &[f32], col: u32) {
    Pen::new(c).rect(r.x as f32, (r.y + r.h / 2) as f32, r.w as f32, 1.0, p.hair, 1.0, N_);
    if a.len() < 2 {
        return;
    }
    let n = a.len();
    let pts: Vec<(f32, f32)> = a.iter().enumerate().map(|(i, v)| (r.x as f32 + i as f32 / (n - 1) as f32 * r.w as f32, r.y as f32 + r.h as f32 * 0.5 - v.clamp(-1.0, 1.0) * r.h as f32 * 0.46)).collect();
    let last = pts[n - 1];
    let mut pen = Pen::new(c);
    pen.polyline(&pts, 2.5, col, 1.0);
    pen.disc(last.0, last.1, 5.0, col, 1.0, N_);
}

fn arrow(c: &mut Canvas, p: &Pal, r: Rect, left: bool) {
    let mut pen = Pen::new(c);
    pen.rect(r.x as f32, r.y as f32, r.w as f32, r.h as f32, p.card, 1.0, N_);
    let (cx, cy) = (r.x as f32 + r.w as f32 / 2.0, r.y as f32 + r.h as f32 / 2.0);
    let s = if left { -1.0 } else { 1.0 };
    pen.poly(&[(cx + 6.0 * s, cy), (cx - 5.0 * s, cy - 7.0), (cx - 5.0 * s, cy + 7.0)], p.fg, 1.0);
}

fn hero(c: &mut Canvas, ctx: &Ctx, _r: Rect) {
    let p = &ctx.pal;
    let lane = lane_of(ctx);
    let count = count_of(ctx);
    let m = lane / JACKS_PER_MODULE;
    // the module's front panel: sixteen jacks
    arrow(c, p, PREV, true);
    arrow(c, p, NEXT, false);
    txt(c, &format!("MODULE {} OF {}  \u{b7}  {} LANES", m + 1, MODULES, count), 260, 121, Face::S14, p.fg, 0, 1.0);
    let mut chosen = (0.0, 0.0);
    for j in 0..JACKS_PER_MODULE {
        let i = m * JACKS_PER_MODULE + j;
        let r = jack(j);
        let (cx, cy) = (r.x as f32 + r.w as f32 / 2.0, r.y as f32 + 22.0);
        let v = val(ctx, i);
        let off = v.is_nan() || v < -2.0;
        if i == lane {
            Pen::new(c).ring(cx, cy, 25.0, 2.0, p.acc2, 1.0, N_);
            chosen = (cx, cy);
        }
        cell(c, p, cx, cy, 18.0, if off { 0.0 } else { v }, off, if i == lane { p.acc2 } else { p.acc });
        txt(c, &format!("{}", j + 1), cx as i32, r.y + r.h, Face::M14, if i == lane { p.acc2 } else { p.dim }, 0, 0.0);
    }
    // the chosen lane: its cable out to where it goes. The cable keeps its shape; the signal runs along it,
    // newest at the jack, the history of the lane carried out towards the far plug.
    let out = (560.0, 236.0);
    flow_cable(c, p, chosen, out, &ctx.trace, p.acc2);
    trace(c, p, Rect::new(540, 140, 236, 70), &ctx.trace, p.acc);
    txt(c, &format!("LANE {}  {}", lane + 1, ctx.t(C_SOURCE).to_uppercase()), 776, 132, Face::S14, p.fg, 1, 0.5);
    txt(c, &ui_kit::elide(&ctx.status.to_uppercase(), Face::M14, 0.0, 200), 776, 258, Face::M14, p.dim, 1, 0.0);
}

fn g_rack(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let lane = lane_of(ctx);
    let (cw, ch) = (r.w as f32 / JACKS_PER_MODULE as f32, (r.h - 18) as f32 / MODULES as f32);
    for i in 0..MAX_LANES {
        let (m, j) = (i / JACKS_PER_MODULE, i % JACKS_PER_MODULE);
        let (x, y) = (r.x as f32 + (j as f32 + 0.5) * cw, r.y as f32 + (m as f32 + 0.5) * ch);
        let v = val(ctx, i);
        let rad = (cw.min(ch) * 0.5 - 0.5).max(2.0);
        let mut pen = Pen::new(c);
        if v.is_nan() {
            pen.disc(x, y, rad * 0.5, p.hair, 1.0, N_);
        } else if v < -2.0 {
            pen.ring(x, y, rad, 1.0, p.dim, 1.0, N_);
        } else {
            pen.disc(x, y, rad, p.acc, 0.25 + 0.75 * v.abs().min(1.0), N_);
        }
        if i == lane {
            pen.ring(x, y, rad + 1.5, 1.5, p.acc2, 1.0, N_);
        }
    }
    cap(c, ctx, &format!("20 x 16 \u{b7} {} IN USE", count_of(ctx)), r.x, r.y + r.h - 2);
}

fn g_lanes(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let n = ctx.lanes.len().min(6);
    let h = (r.h - 20) / 7;
    for (k, a) in ctx.lanes.iter().take(6).enumerate() {
        trace(c, p, Rect::new(r.x, r.y + k as i32 * h, r.w, h - 2), a, p.dim);
    }
    trace(c, p, Rect::new(r.x, r.y + n as i32 * h, r.w, h * (7 - n as i32).max(1) - 2), &ctx.trace, p.acc);
    cap(c, ctx, &format!("LANE {} \u{b7} {}", lane_of(ctx) + 1, ctx.t(C_SOURCE).to_uppercase()), r.x, r.y + r.h - 2);
}

fn g_time(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let (steps, pulses, rot) = (ctx.meter("ESTEPS").max(1.0) as usize, ctx.meter("EPULSES").max(0.0) as usize, ctx.meter("EROT").max(0.0) as usize);
    let mut pat = [false; MAX_EUCLID_STEPS];
    euclidean_pattern(steps, pulses, rot, &mut pat);
    let (cx, cy, rad) = (r.x as f32 + r.w as f32 / 2.0, r.y as f32 + 66.0, 58.0);
    for (k, on) in pat.iter().take(steps).enumerate() {
        let a = -PI / 2.0 + k as f32 / steps as f32 * TAU;
        cell(c, p, cx + a.cos() * rad, cy + a.sin() * rad, 7.0, if *on { 1.0 } else { 0.0 }, !*on, p.acc);
    }
    txt(c, ctx.t(C_CLOCK_MOD), cx as i32, cy as i32 + 8, Face::C24, p.fg, 0, 0.0);
    cap(c, ctx, &format!("{} BPM \u{b7} {} OF {}", ctx.t(C_BPM), pulses, steps), r.x, r.y + r.h - 2);
}

fn g_shape(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let w = ctx.n(C_WIDTH);
    let area = Rect::new(r.x, r.y, r.w, r.h / 2 - 6);
    grid(c, ctx, area, 4, 2);
    plot(c, area, 64, 2.0, p.acc, |u| (shape_value(2, u, w) + 1.0) * 0.5);
    trace(c, p, Rect::new(r.x, r.y + r.h / 2, r.w, r.h / 2 - 22), &ctx.trace, p.acc2);
    cap(c, ctx, &format!("WIDTH {} \u{b7} SLEW {}", ctx.t(C_WIDTH), ctx.t(C_SLEW)), r.x, r.y + r.h - 2);
}

fn g_range(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let lvl = ctx.n(C_LEVEL);
    let off = ctx.n(C_OFFSET) * 2.0 - 1.0;
    let area = Rect::new(r.x + 40, r.y, r.w - 40, r.h - 22);
    let y = |v: f32| area.y as f32 + area.h as f32 * 0.5 - v.clamp(-1.0, 1.0) * area.h as f32 * 0.5;
    {
        let mut pen = Pen::new(c);
        pen.rect(area.x as f32, area.y as f32, area.w as f32, area.h as f32, p.bg, 1.0, N_);
        let (top, bot) = (y(off + lvl), y(off - lvl));
        pen.rect(area.x as f32, top, area.w as f32, (bot - top).max(1.0), p.acc, 0.25, N_);
        pen.rect(area.x as f32, y(off) - 1.0, area.w as f32, 2.0, p.acc2, 1.0, N_);
        if ctx.n(C_QUANT) > 0.5 {
            for k in 0..=12 {
                pen.rect(area.x as f32, area.y as f32 + k as f32 * area.h as f32 / 12.0, 10.0, 1.0, p.fg, 1.0, N_);
            }
        }
    }
    let v = ctx.trace.last().copied().unwrap_or(0.0);
    cell(c, p, r.x as f32 + 16.0, y(v), 12.0, v, false, p.acc);
    cap(c, ctx, &format!("OFFSET {} \u{b7} LEVEL {}", ctx.t(C_OFFSET), ctx.t(C_LEVEL)), r.x, r.y + r.h - 2);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;

    fn app() -> CvToolsApp {
        let mut a = slide_test_app();
        a.set_slide_dir(std::env::temp_dir().join(format!("cv-tools-slide-{}-{:?}", std::process::id(), std::thread::current().id())));
        a
    }
    fn tap(a: &mut CvToolsApp, x: f32, y: f32) {
        a.slint_pointer_wide(x, y, 0.0);
        a.slint_pointer_wide(-1.0, -1.0, 0.0);
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        let mut a = slide_test_app();
        let dir = std::env::temp_dir().join(format!("cv-tools-slide-conf-{}", std::process::id()));
        a.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut a as &mut dyn App, &SPEC, &dir);
    }

    #[test]
    fn a_jack_picks_its_lane_and_the_arrows_page_the_modules() {
        let mut a = app();
        let r = jack(5);
        tap(&mut a, r.x as f32 + 20.0, r.y as f32 + 20.0);
        assert_eq!(a.last_lane, 5);
        a.set_lane_count(320);
        tap(&mut a, NEXT.x as f32 + 10.0, NEXT.y as f32 + 10.0);
        assert_eq!(a.last_lane, 21, "next module, same jack");
        tap(&mut a, PREV.x as f32 + 10.0, PREV.y as f32 + 10.0);
        tap(&mut a, PREV.x as f32 + 10.0, PREV.y as f32 + 10.0);
        assert_eq!(a.last_lane, 19 * 16 + 5, "the modules wrap");
    }

    #[test]
    fn a_tap_on_a_slider_selects_and_a_double_tap_resets() {
        let mut a = app();
        // LANE page: Level first
        a.slide.as_mut().unwrap().snap(2);
        a.lane(0).level.set(0.3);
        let x = crate::ui_kit::slide_kit::slider_x(4, 0);
        tap(&mut a, x, 150.0);
        assert!((a.lane(0).level.get() - 0.3).abs() < 1e-6, "a tap selects only");
        assert_eq!(a.slide.as_ref().unwrap().lit, C_LEVEL);
        tap(&mut a, x, 150.0);
        assert!((a.lane(0).level.get() - 1.0).abs() < 1e-6, "a double tap is the default");
    }

    #[test]
    fn from_jack_reads_the_expander_input() {
        let mut a = app();
        a.set_lane_count(320);
        a.lane(300).source.store(S_JACK, Ordering::Relaxed);
        a.set_jack_in(300, 0.5);
        assert_eq!(a.leaf_value(Selection::Jack(300)), "M19 J13");
        assert!((a.params.jack_in[300].get() - 0.5).abs() < 1e-6);
        assert_eq!(MODULES * JACKS_PER_MODULE, 320);
    }
}
