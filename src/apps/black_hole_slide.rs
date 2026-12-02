//! Umbra's slide, the "Ritning" look: HOME is the real signal path drawn as a plan -- source, In Level, the algorithm
//! box with its three knobs, Crush on the wet line only, the analogue dry line around it, the mix, the output with its
//! scope. Then ALGORITHMS (all 24), IN / OUT, THROWS and PATCH. The controls are `black_hole.rs`'s own play-kit
//! controls; nothing here changes the sound.

use super::{algo_category, ALGORITHMS, NUM_ALGORITHMS};
use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Page, Preset, SlideSpec, HERO, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::{self, Face};

// `black_hole.rs`'s CONTROLS indices.
pub const P1: usize = 0;
pub const P2: usize = 1;
pub const P3: usize = 2;
pub const WET: usize = 3;
pub const CRUSH: usize = 4;
pub const IN: usize = 5;
pub const ALGO: usize = 6;
pub const SAVE: usize = 7;
pub const RECALL: usize = 8;

const N_: Bl = Bl::Normal;

pub const LIGHT: Pal = Pal { dark: false, bg: 0xe8eef4, fg: 0x10304c, dim: 0x667c8f, hair: 0xc1ccd6, acc: 0x1060c0, acc2: 0xc02a2a, card: 0xd7dfe7, card2: 0xc5d0d9, chip: 0xd7dfe7, chip_t: 0x10304c, on: 0x1060c0, on_t: 0xe8eef4, mid: 0x8798a8, core: 0x10304c };
pub const DARK: Pal = Pal { dark: true, bg: 0x0a1e33, fg: 0xd8e8f8, dim: 0x8697a9, hair: 0x2f4256, acc: 0x7ac8ff, acc2: 0xff7a6a, card: 0x1a2e43, card2: 0x2b3e53, chip: 0x1a2e43, chip_t: 0xd8e8f8, on: 0x7ac8ff, on_t: 0x0a1e33, mid: 0x67798c, core: 0xd8e8f8 };

static PANELS: [Panel; 5] = [Panel { name: "UMBRA", width: W }, Panel { name: "ALGORITHMS", width: W }, Panel { name: "IN / OUT", width: W }, Panel { name: "THROWS", width: W }, Panel { name: "PATCH", width: W }];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 4] = [
    Page { name: "ALGORITHMS", note: "All twenty-four, in their families. The three dials take the chosen algorithm's own names and units; a ! may raise the output sharply.", ctrls: &[ALGO, WET, CRUSH, IN], graph: g_algos },
    Page { name: "IN / OUT", note: "In Level drives the chip (CLIP lights when it is too hot). Crush is on the wet line only; the dry line is analogue and skips the chip.", ctrls: &[IN, CRUSH, WET], graph: g_io },
    Page { name: "THROWS", note: "Hold a pad to throw a control; the stick, the hands and the D-pad play the algorithm as the play view always did.", ctrls: &[P1, P2, P3], graph: g_throws },
    Page { name: "PATCH", note: "One memory per algorithm: P1 to P3, Crush, Dry/Wet and In Level. Double-tap SAVE to save, RECALL to recall.", ctrls: &[ALGO, SAVE, RECALL, IN], graph: g_patch },
];

const fn alg(i: usize) -> f32 {
    i as f32 / (NUM_ALGORITHMS - 1) as f32
}
static PRESETS: [Preset; 5] = [
    Preset { name: "DELAY", vals: &[(ALGO, alg(0)), (WET, 0.4)] },
    Preset { name: "SHIMMER", vals: &[(ALGO, alg(6)), (WET, 0.5)] },
    Preset { name: "REVERB", vals: &[(ALGO, alg(9)), (WET, 0.45)] },
    Preset { name: "FREEZE", vals: &[(ALGO, alg(21)), (WET, 1.0)] },
    Preset { name: "DRONE", vals: &[(ALGO, alg(23)), (WET, 1.0), (CRUSH, 0.2)] },
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "black_hole",
    title: "UMBRA",
    sub: "RITNING",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero,
    pad: None,
    pad_box: HERO,
    macros: [P1, P2, P3, WET, CRUSH],
    presets: &PRESETS,
    pages: &PAGES,
};

/// The algorithm by Algorithm's position.
fn algo(ctx: &Ctx) -> usize {
    ((ctx.n(ALGO) * (NUM_ALGORITHMS - 1) as f32).round() as usize).min(NUM_ALGORITHMS - 1)
}
/// `Live.status` is "source", the output peak dB and CLIP are meters.
fn source(ctx: &Ctx) -> &str {
    ctx.status.as_str()
}

fn outline(c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, t: f32, col: u32) {
    let mut p = Pen::new(c);
    p.rect(x, y, w, t, col, 1.0, N_);
    p.rect(x, y + h - t, w, t, col, 1.0, N_);
    p.rect(x, y, t, h, col, 1.0, N_);
    p.rect(x + w - t, y, t, h, col, 1.0, N_);
}

fn bx(c: &mut Canvas, p: &Pal, x: i32, y: i32, w: i32, h: i32, title: &str, val: &str, val_col: u32) {
    outline(c, x as f32, y as f32, w as f32, h as f32, 1.5, p.fg);
    txt(c, &ui_kit::elide(title, Face::M14, 0.0, w - 6), x + w / 2, y + 20, Face::M14, p.fg, 0, 0.0);
    txt(c, &ui_kit::elide(val, Face::M14, 0.0, w - 6), x + w / 2, y + h - 10, Face::M14, val_col, 0, 0.0);
}

fn wire(c: &mut Canvas, p: &Pal, x0: f32, x1: f32, y: f32) {
    Pen::new(c).rect(x0, y - 0.75, x1 - x0, 1.5, p.fg, 1.0, N_);
}

fn dashed_h(c: &mut Canvas, col: u32, x0: f32, x1: f32, y: f32) {
    let mut x = x0;
    while x < x1 {
        Pen::new(c).rect(x, y - 0.75, (x1 - x).min(5.0), 1.5, col, 1.0, N_);
        x += 9.0;
    }
}
fn dashed_v(c: &mut Canvas, col: u32, x: f32, y0: f32, y1: f32) {
    let mut y = y0;
    while y < y1 {
        Pen::new(c).rect(x - 0.75, y, 1.5, (y1 - y).min(5.0), col, 1.0, N_);
        y += 9.0;
    }
}

fn scope(c: &mut Canvas, ctx: &Ctx, r: Rect, col: u32) {
    let mid = r.y as f32 + r.h as f32 / 2.0;
    Pen::new(c).rect(r.x as f32, mid, r.w as f32, 1.0, ctx.pal.hair, 1.0, N_);
    if ctx.trace.len() > 1 {
        let n = ctx.trace.len();
        let pts: Vec<(f32, f32)> = ctx.trace.iter().enumerate().map(|(i, v)| (r.x as f32 + i as f32 / (n - 1) as f32 * r.w as f32, mid - v.clamp(-1.0, 1.0) * r.h as f32 * 0.45)).collect();
        Pen::new(c).polyline(&pts, 1.5, col, 1.0);
    }
}

fn hero(c: &mut Canvas, ctx: &Ctx, _r: Rect) {
    let p = &ctx.pal;
    let a = algo(ctx);
    let clip = ctx.meter("CLIP") > 0.5;
    let line_y = 168.0;
    // source -> IN
    bx(c, p, 32, 140, 92, 56, &source(ctx).to_uppercase(), "SOURCE", p.dim);
    wire(c, p, 124.0, 140.0, line_y);
    bx(c, p, 140, 140, 70, 56, "IN", if clip { "CLIP" } else { ctx.t(IN) }, if clip { p.acc2 } else { p.dim });
    wire(c, p, 210.0, 226.0, line_y);
    // the algorithm box: number, name, the three knobs
    let (ax, ay, aw, ah) = (226, 104, 266, 128);
    Pen::new(c).rect(ax as f32, ay as f32, aw as f32, ah as f32, p.card, 1.0, N_);
    outline(c, ax as f32, ay as f32, aw as f32, ah as f32, 2.0, p.acc);
    txt(c, &ui_kit::elide(&format!("{} {}", a + 1, ALGORITHMS[a].name.to_uppercase()), Face::S14, 0.0, aw - 20), ax + 10, ay + 22, Face::S14, p.acc, -1, 0.0);
    for i in 0..3 {
        let y = ay + 50 + i as i32 * 24;
        let lit = ctx.lit == i;
        let bold = ALGORITHMS[a].bold[i];
        let lab = ctx.label.get(i).cloned().unwrap_or_default();
        txt(c, &ui_kit::elide(&lab, Face::M14, 0.0, 150), ax + 10, y, Face::M14, if lit { p.acc } else if bold { p.acc2 } else { p.dim }, -1, 0.0);
        txt(c, &ui_kit::elide(ctx.t(i), Face::M14, 0.0, 96), ax + aw - 10, y, Face::M14, if lit { p.acc } else { p.fg }, 1, 0.0);
    }
    txt(c, "CAPTURE BUFFER 2.5 S", ax + 10, ay + ah - 8, Face::R14, p.dim, -1, 0.0);
    // crush (wet line only) -> mix -> out
    wire(c, p, 492.0, 508.0, line_y);
    bx(c, p, 508, 140, 74, 56, "CRUSH", ctx.t(CRUSH), p.dim);
    wire(c, p, 582.0, 600.0, line_y);
    Pen::new(c).ring(628.0, line_y, 28.0, 1.5, p.fg, 1.0, N_);
    txt(c, "MIX", 628, line_y as i32 - 2, Face::M14, p.fg, 0, 0.0);
    txt(c, &ui_kit::elide(ctx.t(WET), Face::M14, 0.0, 52), 628, line_y as i32 + 16, Face::M14, p.dim, 0, 0.0);
    wire(c, p, 656.0, 672.0, line_y);
    outline(c, 672.0, 104.0, 96.0, 128.0, 1.5, p.fg);
    scope(c, ctx, Rect::new(676, 110, 88, 74), p.acc);
    txt(c, "OUT", 720, 206, Face::M14, p.fg, 0, 0.0);
    let db = ctx.meter("DB");
    txt(c, &format!("{}dB", db.round() as i32), 720, 224, Face::M14, p.dim, 0, 0.0);
    // the dry line: analogue, around the chip
    dashed_v(c, p.dim, 78.0, 196.0, 244.0);
    dashed_h(c, p.dim, 78.0, 628.0, 244.0);
    dashed_v(c, p.dim, 628.0, 196.0, 244.0);
    txt(c, "DRY: ANALOGUE, SKIPS THE CHIP", 352, 258, Face::R14, p.dim, 0, 0.0);
    // the kicker
    let (fam, _) = algo_category(a);
    txt(c, &format!("{} \u{b7} EFFECT", fam.to_uppercase()), 32, 120, Face::M14, p.dim, -1, 0.0);
}

fn g_algos(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let a = algo(ctx);
    let (cw, ch) = (r.w as f32 / 6.0, (r.h - 22) as f32 / 4.0);
    for i in 0..NUM_ALGORITHMS {
        let (x, y) = (r.x as f32 + (i % 6) as f32 * cw, r.y as f32 + (i / 6) as f32 * ch);
        let on = i == a;
        Pen::new(c).rect(x + 1.0, y + 1.0, cw - 2.0, ch - 2.0, if on { p.acc } else { p.card }, 1.0, N_);
        txt(c, &format!("{}", i + 1), (x + cw / 2.0) as i32, (y + ch / 2.0 + 5.0) as i32, Face::M14, if on { p.on_t } else { p.fg }, 0, 0.0);
    }
    cap(c, ctx, &ui_kit::elide(ALGORITHMS[a].name, Face::M14, 0.0, r.w), r.x, r.y + r.h - 2);
}

fn g_io(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let clip = ctx.meter("CLIP") > 0.5;
    scope(c, ctx, Rect::new(r.x, r.y + 8, r.w, r.h - 70), p.acc);
    // In Level and Crush as two bars
    for (k, (name, i)) in [("IN", IN), ("CRUSH", CRUSH), ("WET", WET)].into_iter().enumerate() {
        let y = r.y + r.h - 56 + k as i32 * 16;
        txt(c, name, r.x, y + 10, Face::C14, p.dim, -1, 0.0);
        Pen::new(c).rect(r.x as f32 + 52.0, y as f32 + 4.0, r.w as f32 - 52.0, 6.0, p.hair, 1.0, N_);
        Pen::new(c).rect(r.x as f32 + 52.0, y as f32 + 4.0, (r.w as f32 - 52.0) * ctx.n(i), 6.0, if i == IN && clip { p.acc2 } else { p.acc }, 1.0, N_);
    }
    Pen::new(c).disc(r.x as f32 + r.w as f32 - 8.0, r.y as f32 + 8.0, 6.0, if clip { p.acc2 } else { p.hair }, 1.0, N_);
    cap(c, ctx, &ui_kit::elide(&format!("{} \u{b7} {}", source(ctx), if clip { "CLIP" } else { "OK" }), Face::M14, 0.0, r.w), r.x, r.y + r.h - 2);
}

fn g_throws(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let rows = [("STICK X", ctx.label.get(P2).cloned().unwrap_or_default()), ("STICK Y", ctx.label.get(P1).cloned().unwrap_or_default()), ("HAND L", "Dry/Wet".to_string()), ("HAND R", ctx.label.get(P3).cloned().unwrap_or_default()), ("D-PAD", "algorithm".to_string()), ("PADS", "throws".to_string())];
    for (i, (k, v)) in rows.iter().enumerate() {
        let y = r.y + 18 + i as i32 * 24;
        txt(c, k, r.x, y, Face::C14, p.dim, -1, 0.0);
        txt(c, &ui_kit::elide(v, Face::M14, 0.0, r.w - 74), r.x + 72, y, Face::M14, p.fg, -1, 0.0);
        Pen::new(c).rect(r.x as f32, (y + 7) as f32, r.w as f32, 1.0, p.hair, 1.0, N_);
    }
    cap(c, ctx, "THE SHARED PLAY KIT", r.x, r.y + r.h - 2);
}

fn g_patch(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let a = algo(ctx);
    let saved = ctx.lanes.first();
    let (cw, ch) = (r.w as f32 / 6.0, (r.h - 22) as f32 / 4.0);
    for i in 0..NUM_ALGORITHMS {
        let (x, y) = (r.x as f32 + (i % 6) as f32 * cw, r.y as f32 + (i / 6) as f32 * ch);
        let on = i == a;
        let sv = saved.and_then(|l| l.get(i)).copied().unwrap_or(0.0) > 0.5;
        if on {
            Pen::new(c).rect(x + 1.0, y + 1.0, cw - 2.0, ch - 2.0, p.acc, 1.0, N_);
        } else {
            outline(c, x + 1.0, y + 1.0, cw - 2.0, ch - 2.0, 1.0, if sv { p.fg } else { p.hair });
        }
        txt(c, &format!("{}", i + 1), (x + cw / 2.0) as i32, (y + ch / 2.0 + 5.0) as i32, Face::M14, if on { p.on_t } else if sv { p.fg } else { p.dim }, 0, 0.0);
        if sv {
            Pen::new(c).disc(x + cw - 6.0, y + 6.0, 2.5, if on { p.on_t } else { p.acc }, 1.0, N_);
        }
    }
    let here = saved.and_then(|l| l.get(a)).copied().unwrap_or(0.0) > 0.5;
    cap(c, ctx, &format!("SLOT {} \u{b7} {}", a + 1, if here { "SAVED" } else { "EMPTY" }), r.x, r.y + r.h - 2);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_indices_name_umbras_own_controls() {
        use crate::app::play_kit::PlayHost;
        let app = super::super::slide_test_app();
        assert_eq!(app.kit_label(WET), "Dry/Wet");
        assert_eq!(app.kit_label(CRUSH), "Crush");
        assert_eq!(app.kit_label(IN), "In Level");
        assert_eq!(app.kit_label(ALGO), "Algorithm");
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        use crate::app::App;
        let mut app = super::super::slide_test_app();
        let dir = std::env::temp_dir().join(format!("umbra-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn App, &SPEC, &dir);
    }

    #[test]
    fn a_tap_selects_and_a_double_tap_puts_back() {
        use crate::app::App;
        let mut app = super::super::slide_test_app();
        let before = app.instrument_settings()[WET].value.clone();
        let x = crate::ui_kit::slide_kit::macro_x(3) as f32 + 40.0;
        let y = crate::ui_kit::slide_kit::MACRO_Y as f32 + 40.0;
        app.slint_pointer_wide(x, y, 0.0);
        app.slint_pointer_wide(-1.0, -1.0, 0.0);
        assert_eq!(app.instrument_settings()[WET].value, before, "a tap only selects");
        // move it, then a double tap puts it back
        use crate::app::play_kit::PlayHost;
        app.kit_set_norm(WET, 0.9);
        assert_ne!(app.instrument_settings()[WET].value, before);
        for _ in 0..2 {
            app.slint_pointer_wide(x, y, 0.0);
            app.slint_pointer_wide(-1.0, -1.0, 0.0);
        }
        assert_eq!(app.instrument_settings()[WET].value, before, "a double tap is the default");
    }
}
