//! Chop's slide, the "Contact sheet" look: HOME is the bank's sixteen pads laid out like frames on a sheet, the picked
//! one opened up to show its wave with the trim in grease pencil, a playhead running over every pad that sounds.
//! SAMPLE trims and tunes the picked pad, TAKE records into it and chops the take, FX holds the two effect slots.
//! The controls are `chop.rs`'s `PlayHost`; a test checks their names.

use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Page, Preset, SlideSpec, HERO, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::Face;

// The control indices of `chop.rs` (a test checks their names).
pub const START: usize = 0;
pub const END: usize = 1;
pub const PITCH: usize = 2;
pub const GAIN: usize = 3;
pub const MODE: usize = 4;
pub const TEMPO: usize = 5;
pub const TAKE: usize = 6;
pub const PAD: usize = 7;
pub const SOURCE: usize = 8;
pub const CHOP: usize = 9;
pub const FX1: usize = 10;
pub const FX1A: usize = 11;
pub const FX1B: usize = 12;
pub const FX2: usize = 13;
pub const FX2A: usize = 14;
pub const FX2B: usize = 15;
pub const N: usize = 16;
pub const NAMES: [&str; N] = ["Start", "End", "Pitch", "Gain", "Mode", "Tempo", "Take", "Pad", "Source", "Chop", "FX 1", "FX 1 A", "FX 1 B", "FX 2", "FX 2 A", "FX 2 B"];

const N_: Bl = Bl::Normal;

pub const LIGHT: Pal = Pal { dark: false, bg: 0xefece4, fg: 0x1d1b17, dim: 0x75705f, hair: 0xdcd7c8, acc: 0xc8321e, acc2: 0x0f7a72, card: 0xe4e0d3, card2: 0xd6d1c1, chip: 0xe0dbcc, chip_t: 0x1d1b17, on: 0xc8321e, on_t: 0xefece4, mid: 0xa09a86, core: 0x1d1b17 };
pub const DARK: Pal = Pal { dark: true, bg: 0x141210, fg: 0xf0ebe0, dim: 0x9d968a, hair: 0x2a2622, acc: 0xf2553d, acc2: 0x4fd1c5, card: 0x1e1b18, card2: 0x2d2925, chip: 0x221f1c, chip_t: 0xeae4d8, on: 0xf2553d, on_t: 0x141210, mid: 0x6f6a60, core: 0xf0ebe0 };

static PANELS: [Panel; 4] = [Panel { name: "HOME", width: W }, Panel { name: "SAMPLE", width: W }, Panel { name: "TAKE", width: W }, Panel { name: "FX", width: W }];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 3] = [
    Page { name: "SAMPLE", note: "Trim the picked pad: where it starts, where it ends. Pitch retunes it, gain sets how loud, mode says how it plays (R plays it backwards).", ctrls: &[START, END, PITCH, GAIN, MODE], graph: g_sample },
    Page { name: "TAKE", note: "Pick a source and how to cut it, then turn Take up to record. Source fills the picked pad, bounce records Chop itself.", ctrls: &[SOURCE, CHOP, PAD, TAKE, TEMPO], graph: g_take },
    Page { name: "FX", note: "Two effect slots in a row, everything plays through them. Each has a kind and two settings.", ctrls: &[FX1, FX1A, FX1B, FX2, FX2A, FX2B], graph: g_fx },
];

macro_rules! pre {
    ($n:expr, [$(($c:expr, $v:expr)),* $(,)?]) => { Preset { name: $n, vals: &[$(($c, $v)),*] } };
}

// Pitch -24..24 (0 is .5), gain 0..2 (1 is .5), mode 6 steps, kinds 9 steps: Off 0, Vinyl .125, Lo-fi .25, Filter .375,
// Delay .5, Reverb .625, Compress .75, Isolator .875, Tape 1.
static PRESETS: [Preset; 6] = [
    pre!("CLEAN", [(PITCH, 0.5), (GAIN, 0.5), (MODE, 0.0), (FX1, 0.0), (FX2, 0.0)]),
    pre!("DUSTY", [(PITCH, 0.458), (GAIN, 0.45), (MODE, 0.0), (FX1, 0.125), (FX1A, 0.6), (FX1B, 0.4), (FX2, 0.25), (FX2A, 0.5), (FX2B, 0.6)]),
    pre!("TAPE", [(PITCH, 0.5), (GAIN, 0.55), (MODE, 0.0), (FX1, 1.0), (FX1A, 0.5), (FX1B, 0.4), (FX2, 0.75), (FX2A, 0.4), (FX2B, 0.5)]),
    pre!("DUB", [(PITCH, 0.5), (GAIN, 0.5), (MODE, 0.2), (FX1, 0.5), (FX1A, 0.55), (FX1B, 0.6), (FX2, 0.625), (FX2A, 0.6), (FX2B, 0.35)]),
    pre!("CRUSH", [(PITCH, 0.56), (GAIN, 0.5), (MODE, 0.0), (FX1, 0.25), (FX1A, 0.35), (FX1B, 0.3), (FX2, 0.375), (FX2A, 0.45), (FX2B, 0.5)]),
    pre!("FLIP", [(PITCH, 0.396), (GAIN, 0.65), (MODE, 0.6), (FX1, 0.0), (FX2, 0.625), (FX2A, 0.5), (FX2B, 0.3)]),
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "chop",
    title: "CHOP",
    sub: "SHEET",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero: hero,
    pad: None,
    pad_box: HERO,
    macros: [GAIN, PITCH, START, END, FX1A],
    presets: &PRESETS,
    pages: &PAGES,
};

fn picked(ctx: &Ctx) -> usize {
    (ctx.n(PAD) * 127.0).round() as usize
}

/// The picked pad's wave as bars across `x..x+w`, centred on `mid`, `amp` tall at the loudest; what lies outside the
/// trim is dimmed.
fn wave(c: &mut Canvas, ctx: &Ctx, x: f32, mid: f32, w: i32, amp: f32, bar: f32) {
    let p = &ctx.pal;
    let (a, b) = (ctx.n(START), ctx.n(END));
    let n = ctx.curve.len();
    if n == 0 {
        return;
    }
    let mut pen = Pen::new(c);
    let cols = (w as f32 / bar).floor() as usize;
    for i in 0..cols {
        let u = i as f32 / cols as f32;
        let k = ((u * n as f32) as usize).min(n - 1);
        let h = (ctx.curve[k].clamp(0.0, 1.0) * amp).max(0.7);
        let inside = u >= a && u <= b;
        pen.rect(x + i as f32 * bar, mid - h, (bar - 0.4).max(0.6), h * 2.0, if inside { p.fg } else { p.mid }, if inside { 0.9 } else { 0.4 }, N_);
    }
}

fn hero(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let pad = picked(ctx);
    let bank = pad / 16;
    let (cw, ch, gap) = (90.0f32, 78.0f32, 4.0f32);
    for k in 0..16 {
        let (col, row) = ((k % 8) as f32, (k / 8) as f32);
        let x = r.x as f32 + col * (cw + gap);
        let y = r.y as f32 + row * (ch + gap);
        let lane = ctx.lanes.get(k).cloned().unwrap_or_default();
        let at = |i: usize| lane.get(i).copied().unwrap_or(0.0);
        let (has, head, secs) = (at(0) > 0.5, at(1), at(2));
        let on = bank * 16 + k == pad;
        Pen::new(c).rect(x, y, cw, ch, if has { p.card } else { p.hair }, if has { 1.0 } else { 0.55 }, N_);
        if has {
            // how long it is, as a bar along the foot of the frame
            let len = (secs / 4.0).clamp(0.04, 1.0);
            Pen::new(c).rect(x, y + ch - 4.0, cw * len, 4.0, p.acc, if on { 1.0 } else { 0.55 }, N_);
        }
        if on {
            if has {
                wave(c, ctx, x + 4.0, y + ch / 2.0 + 2.0, (cw - 8.0) as i32, 22.0, 1.0);
                let (a, b) = (ctx.n(START), ctx.n(END));
                let mut pen = Pen::new(c);
                pen.rect(x + 4.0 + a * (cw - 8.0), y + 18.0, 2.0, ch - 24.0, p.acc2, 1.0, N_);
                pen.rect(x + 4.0 + b * (cw - 8.0) - 2.0, y + 18.0, 2.0, ch - 24.0, p.acc2, 1.0, N_);
            }
            let mut pen = Pen::new(c);
            pen.rect(x, y, cw, 2.0, p.acc2, 1.0, N_);
            pen.rect(x, y + ch - 2.0, cw, 2.0, p.acc2, 1.0, N_);
            pen.rect(x, y, 2.0, ch, p.acc2, 1.0, N_);
            pen.rect(x + cw - 2.0, y, 2.0, ch, p.acc2, 1.0, N_);
        }
        if head >= 0.0 {
            let (a, b) = if on { (ctx.n(START), ctx.n(END)) } else { (0.0, 1.0) };
            let hx = x + 4.0 + (a + head.clamp(0.0, 1.0) * (b - a)) * (cw - 8.0);
            Pen::new(c).rect(hx - 1.0, y + 2.0, 2.0, ch - 4.0, p.acc2, 1.0, N_);
        }
        txt(c, &format!("{}", bank * 16 + k + 1), x as i32 + 6, y as i32 + 17, Face::M14, if on { p.acc2 } else { p.dim }, -1, 0.0);
        if has {
            txt(c, &format!("{:.1}S", secs), (x + cw) as i32 - 5, y as i32 + 17, Face::M14, p.fg, 1, 0.0);
        }
    }
    if ctx.meter("recsecs") > 0.0 {
        let (x, y) = (r.x as f32 + 7.0 * (cw + gap) + 46.0, r.y as f32 + 40.0);
        Pen::new(c).disc(x, y, 14.0, p.acc, 1.0, N_);
        txt(c, &format!("{:.0}S", ctx.meter("recsecs")), x as i32, y as i32 + 6, Face::M14, p.on_t, 0, 0.0);
    }
}

fn g_sample(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let pad = picked(ctx);
    cap(c, ctx, &format!("PAD {}", pad + 1), r.x, r.y + 12);
    let box_ = Rect::new(r.x, r.y + 24, r.w, r.h - 48);
    let mid = (box_.y + box_.h / 2) as f32;
    Pen::new(c).rect(box_.x as f32, mid - 0.5, box_.w as f32, 1.0, p.hair, 1.0, N_);
    if ctx.curve.is_empty() {
        txt(c, "NO SAMPLE", box_.x + box_.w / 2, mid as i32 + 5, Face::S14, p.dim, 0, 0.8);
    } else {
        wave(c, ctx, box_.x as f32, mid, box_.w, box_.h as f32 * 0.46, 1.0);
        let (a, b) = (ctx.n(START), ctx.n(END));
        let mut pen = Pen::new(c);
        pen.rect(box_.x as f32 + a * box_.w as f32, box_.y as f32, 2.0, box_.h as f32, p.acc2, 1.0, N_);
        pen.rect(box_.x as f32 + b * box_.w as f32 - 2.0, box_.y as f32, 2.0, box_.h as f32, p.acc2, 1.0, N_);
        let head = ctx.lanes.get(pad % 16).and_then(|l| l.get(1)).copied().unwrap_or(-1.0);
        if head >= 0.0 {
            pen.rect(box_.x as f32 + (a + head.clamp(0.0, 1.0) * (b - a)) * box_.w as f32 - 1.0, box_.y as f32, 2.0, box_.h as f32, p.acc, 1.0, N_);
        }
    }
    txt(c, &format!("{} \u{b7} {}", ctx.t(PITCH), ctx.t(MODE)), r.x, r.y + r.h - 4, Face::M14, p.fg, -1, 0.0);
}

fn g_take(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let state = ctx.step(TAKE);
    let rec = (1..=3).contains(&state);
    // the record light and what it is doing
    Pen::new(c).disc((r.x + 14) as f32, (r.y + 16) as f32, 9.0, if rec { p.acc } else { p.mid }, if rec { 1.0 } else { 0.6 }, N_);
    txt(c, ctx.t(TAKE), r.x + 32, r.y + 22, Face::S14, p.fg, -1, 0.6);
    // the level it hears
    let lv = ctx.meter("level").clamp(0.0, 1.0).sqrt();
    Pen::new(c).rect(r.x as f32, (r.y + 40) as f32, r.w as f32, 8.0, p.hair, 1.0, N_);
    Pen::new(c).rect(r.x as f32, (r.y + 40) as f32, r.w as f32 * lv, 8.0, p.acc2, 1.0, N_);
    cap(c, ctx, &ui_kit::elide(ctx.t(SOURCE), Face::M14, 0.0, r.w), r.x, r.y + 68);
    // how the take is cut: equal slices, or at each hit
    let strip = Rect::new(r.x, r.y + 80, r.w, 30);
    Pen::new(c).rect(strip.x as f32, strip.y as f32, strip.w as f32, strip.h as f32, p.card2, 1.0, N_);
    let cuts: Vec<f32> = match ctx.step(CHOP) {
        0 => vec![],
        1 => (1..4).map(|i| i as f32 / 4.0).collect(),
        2 => (1..8).map(|i| i as f32 / 8.0).collect(),
        3 => (1..16).map(|i| i as f32 / 16.0).collect(),
        _ => {
            let mut v = vec![0.0f32];
            for i in 0..9 {
                v.push((v[i] + 0.04 + hs(i as f32 + 3.0) * 0.18).min(0.98));
            }
            v.remove(0);
            v
        }
    };
    {
        let mut pen = Pen::new(c);
        for u in cuts {
            pen.rect(strip.x as f32 + u * strip.w as f32 - 1.0, strip.y as f32, 2.0, strip.h as f32, p.acc, 1.0, N_);
        }
    }
    cap(c, ctx, &ctx.t(CHOP).to_uppercase(), r.x, r.y + 130);
    // the performance loop, with its head
    let len = ctx.meter("looplen");
    if len > 0.0 {
        let head = ctx.meter("loophead").clamp(0.0, 1.0);
        Pen::new(c).rect(r.x as f32, (r.y + 142) as f32, r.w as f32, 4.0, p.hair, 1.0, N_);
        Pen::new(c).rect(r.x as f32, (r.y + 142) as f32, r.w as f32 * head, 4.0, p.acc, 1.0, N_);
        txt(c, &format!("LOOP {:.1}S", len), r.x + r.w, r.y + 130, Face::M14, p.dim, 1, 0.0);
    }
}

fn g_fx(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    for (k, (kind, a, b)) in [(FX1, FX1A, FX1B), (FX2, FX2A, FX2B)].into_iter().enumerate() {
        let y = r.y + k as i32 * 82;
        let off = ctx.step(kind) == 0;
        Pen::new(c).rect(r.x as f32, y as f32, r.w as f32, 72.0, p.card2, if off { 0.4 } else { 1.0 }, N_);
        txt(c, &format!("{} {}", k + 1, ctx.t(kind).to_uppercase()), r.x + 8, y + 22, Face::S14, if off { p.dim } else { p.fg }, -1, 0.4);
        if !off {
            for (j, ctrl) in [a, b].into_iter().enumerate() {
                let by = (y + 36 + j as i32 * 16) as f32;
                Pen::new(c).rect((r.x + 8) as f32, by, (r.w - 16) as f32, 6.0, p.hair, 1.0, N_);
                Pen::new(c).rect((r.x + 8) as f32, by, (r.w - 16) as f32 * ctx.n(ctrl), 6.0, if j == 0 { p.acc } else { p.acc2 }, 1.0, N_);
            }
        }
    }
    cap(c, ctx, "SLOT 1 THEN SLOT 2", r.x, r.y + r.h - 4);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_indices_name_chops_own_controls() {
        use crate::app::play_kit::PlayHost;
        let app = super::super::chop::slide_test_app();
        assert_eq!(app.kit_control_count(), N);
        for (i, n) in NAMES.iter().enumerate() {
            assert_eq!(app.kit_label(i), *n, "control {i}");
        }
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        use crate::app::App;
        let mut app = super::super::chop::slide_test_app();
        let dir = std::env::temp_dir().join(format!("chop-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn App, &SPEC, &dir);
    }
}
