//! Field's slide (Kind::Field of the Collection), the "Fältbok" look: a field notebook on graph paper. HOME is the take
//! drawn across the page (the live input when there is none), with the record state, its length and the level above
//! it and the scene and source below; eight stamped keys to the right are the eight pad actions. Then INPUT, TAKE and
//! SCENES. The controls are the Collection's own play-kit controls for Field; nothing here changes the sound.

use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Page, Preset, SlideSpec, HERO, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::{self, Face};

// Field's play-kit controls (`controls(Kind::Field)`).
pub const GAIN: usize = 0;
pub const OUTPUT: usize = 1;
pub const LOWCUT: usize = 2;
pub const PREROLL: usize = 3;
pub const LIMITER: usize = 4;
pub const MONITOR: usize = 5;
pub const SCENE: usize = 6;

/// The eight stamped keys: the pad actions, in pad order.
pub const KEYS: [&str; 8] = ["REC", "PLAY", "SAVE", "MARK", "AUTO", "MON", "LIMIT", "LOCUT"];
const SCENES: [&str; 4] = ["NATURAL", "QUIET DETAIL", "LOUD ROOM", "LOW-CUT VOICE"];

const N_: Bl = Bl::Normal;

pub const LIGHT: Pal = Pal { dark: false, bg: 0xe9e2c6, fg: 0x25200f, dim: 0x6f6950, hair: 0xc6bfa4, acc: 0xb8661a, acc2: 0x3f7a56, card: 0xd9d2b6, card2: 0xcfc8ac, chip: 0xd9d2b6, chip_t: 0x25200f, on: 0xb8661a, on_t: 0xe9e2c6, mid: 0x9a9479, core: 0x25200f };
pub const DARK: Pal = Pal { dark: true, bg: 0x221f14, fg: 0xefe8ce, dim: 0xa29d88, hair: 0x48443a, acc: 0xf0a53a, acc2: 0x6fb089, card: 0x312e23, card2: 0x3d3a2f, chip: 0x312e23, chip_t: 0xefe8ce, on: 0xf0a53a, on_t: 0x221f14, mid: 0x787462, core: 0xefe8ce };

static PANELS: [Panel; 4] = [Panel { name: "FIELD", width: W }, Panel { name: "INPUT", width: W }, Panel { name: "TAKE", width: W }, Panel { name: "SCENES", width: W }];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 3] = [
    Page { name: "INPUT", note: "Pick a source in the menu first. Input gain 0 to 4x, Low cut 0 to 200 Hz, the Limiter catches the peaks; AUTO sets the gain from the last peak.", ctrls: &[GAIN, LOWCUT, LIMITER], graph: g_input },
    Page { name: "TAKE", note: "A take is up to eight seconds, with the pre-roll before REC in front of it. MARK drops a marker, SAVE puts the take in the library.", ctrls: &[PREROLL, OUTPUT, MONITOR], graph: g_take },
    Page { name: "SCENES", note: "Each scene sets the input gain and the low cut for a kind of place. Pads: 1 REC 2 PLAY 3 SAVE 4 MARK 5 AUTO 6 MON 7 LIMIT 8 LOCUT.", ctrls: &[SCENE, MONITOR, OUTPUT, LIMITER], graph: g_scenes },
];

static PRESETS: [Preset; 4] = [
    Preset { name: "NATURAL", vals: &[(SCENE, 0.0)] },
    Preset { name: "QUIET", vals: &[(SCENE, 1.0 / 3.0)] },
    Preset { name: "LOUD ROOM", vals: &[(SCENE, 2.0 / 3.0)] },
    Preset { name: "VOICE", vals: &[(SCENE, 1.0)] },
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "field",
    title: "FIELD",
    sub: "F\u{c4}LTBOK",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero,
    pad: None,
    pad_box: HERO,
    macros: [GAIN, LOWCUT, PREROLL, OUTPUT, SCENE],
    presets: &PRESETS,
    pages: &PAGES,
};

// HOME's own keys and the page, in window pixels.
pub const PAPER: Rect = Rect::new(24, 112, 476, 128);
pub fn key_rect(i: usize) -> Rect {
    Rect::new(520 + (i % 2) as i32 * 130, 102 + (i / 2) as i32 * 40, 124, 36)
}
/// The stamped key under a finger.
pub fn key_at(x: f32, y: f32) -> Option<usize> {
    (0..8).find(|&i| key_rect(i).contains(x, y))
}

fn outline(c: &mut Canvas, r: Rect, w: f32, col: u32) {
    let mut p = Pen::new(c);
    let (x, y, ww, hh) = (r.x as f32, r.y as f32, r.w as f32, r.h as f32);
    p.rect(x, y, ww, w, col, 1.0, N_);
    p.rect(x, y + hh - w, ww, w, col, 1.0, N_);
    p.rect(x, y, w, hh, col, 1.0, N_);
    p.rect(x + ww - w, y, w, hh, col, 1.0, N_);
}

fn on(ctx: &Ctx, i: usize) -> bool {
    ctx.n(i) > 0.5
}
fn recording(ctx: &Ctx) -> bool {
    ctx.meter("REC") > 0.5
}
fn playing(ctx: &Ctx) -> bool {
    ctx.meter("PLAY") > 0.5
}
/// Whether pad action `i` is lit.
fn lit(ctx: &Ctx, i: usize) -> bool {
    match i {
        0 => recording(ctx),
        1 => playing(ctx),
        5 => on(ctx, MONITOR),
        6 => on(ctx, LIMITER),
        7 => ctx.n(LOWCUT) > 0.0,
        _ => false,
    }
}
fn db(ctx: &Ctx) -> String {
    let pk = ctx.meter("PEAK");
    format!("{:.0} dB", if pk > 0.0001 { 20.0 * pk.log10() } else { -60.0 })
}

/// The take as bars across a box (the live input, dim, when there is no take), the play head and the record head.
fn take(c: &mut Canvas, ctx: &Ctx, r: Rect, col: u32) {
    let p = &ctx.pal;
    let buf = ctx.lanes.first().filter(|b| !b.is_empty());
    let (src, ink) = match buf {
        Some(b) => (b.as_slice(), col),
        None => (ctx.trace.as_slice(), p.dim),
    };
    bars(c, ctx, src, r, ink);
    let head = |c: &mut Canvas, u: f32| Pen::new(c).rect(r.x as f32 + u.clamp(0.0, 1.0) * r.w as f32 - 1.5, r.y as f32 - 4.0, 3.0, r.h as f32 + 8.0, p.acc, 1.0, N_);
    if playing(ctx) {
        head(c, ctx.meter("POS"));
    } else if recording(ctx) {
        head(c, 1.0);
    }
}

fn stamp(c: &mut Canvas, p: &Pal, r: Rect, label: &str, lit: bool, rec: bool) {
    let col = if rec { p.acc } else { p.acc2 };
    if lit {
        Pen::new(c).rect(r.x as f32, r.y as f32, r.w as f32, r.h as f32, col, 1.0, N_);
    }
    outline(c, r, 1.5, if lit { col } else { p.fg });
    txt(c, label, r.x + r.w / 2, r.y + r.h / 2 + 5, Face::S14, if lit { p.bg } else { p.fg }, 0, 1.0);
}

fn hero(c: &mut Canvas, ctx: &Ctx, _r: Rect) {
    let p = &ctx.pal;
    // the graph paper
    let (x0, y0, x1, y1) = (24.0f32, 100.0f32, 500.0f32, 252.0f32);
    let mut x = x0;
    while x <= x1 {
        Pen::new(c).rect(x, y0, 1.0, y1 - y0, p.hair, 1.0, N_);
        x += 17.0;
    }
    let mut y = y0;
    while y <= y1 {
        Pen::new(c).rect(x0, y, x1 - x0, 1.0, p.hair, 1.0, N_);
        y += 19.0;
    }
    let state = if recording(ctx) { "\u{25cf} REC" } else if playing(ctx) { "PLAY" } else { "TAKE" };
    txt(c, &format!("{state}  {:.1} S", ctx.meter("LEN")), 28, 116, Face::S14, if recording(ctx) { p.acc } else { p.fg }, -1, 1.0);
    txt(c, &db(ctx), 496, 116, Face::M14, p.dim, 1, 0.0);
    take(c, ctx, Rect::new(28, 124, 468, 110), p.fg);
    let scene = SCENES[ctx.step(SCENE).min(3)];
    let line = if ctx.status.is_empty() { scene.to_string() } else { format!("{scene}  \u{b7}  {}", ctx.status) };
    txt(c, &ui_kit::elide(&line, Face::M14, 0.0, 476), 24, 258, Face::M14, p.fg, -1, 0.0);
    for (i, k) in KEYS.iter().enumerate() {
        stamp(c, p, key_rect(i), k, lit(ctx, i), i == 0);
    }
}

fn g_input(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    // the live input, a VU bar beside it
    bars(c, ctx, &ctx.trace, Rect::new(r.x, r.y + 8, r.w - 34, r.h - 44), p.fg);
    let vu = Rect::new(r.x + r.w - 24, r.y + 4, 22, r.h - 36);
    outline(c, vu, 1.5, p.fg);
    let a = ctx.meter("PEAK").clamp(0.0, 1.0);
    let h = (vu.h - 6) as f32 * a;
    Pen::new(c).rect((vu.x + 3) as f32, (vu.y + vu.h - 3) as f32 - h, (vu.w - 6) as f32, h, if a > 0.9 { p.acc } else { p.fg }, 1.0, N_);
    let src = if ctx.meter("SRC") > 0.5 { "LIVE" } else { "NO SOURCE" };
    cap(c, ctx, &format!("{src} \u{b7} {}", db(ctx)), r.x, r.y + r.h - 2);
}

fn g_take(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let b = Rect::new(r.x, r.y + 4, r.w, r.h - 60);
    Pen::new(c).rect(b.x as f32, b.y as f32, b.w as f32, b.h as f32, p.card, 1.0, N_);
    take(c, ctx, Rect::new(b.x + 4, b.y + 6, b.w - 8, b.h - 12), p.fg);
    txt(c, "0 S", r.x, b.y + b.h + 18, Face::R14, p.dim, -1, 0.0);
    txt(c, "8 S MAX", r.x + r.w, b.y + b.h + 18, Face::R14, p.dim, 1, 0.0);
    cap(c, ctx, &format!("TAKE {:.1} S \u{b7} PRE-ROLL {}", ctx.meter("LEN"), ctx.t(PREROLL)), r.x, r.y + r.h - 2);
}

fn g_scenes(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let cur = ctx.step(SCENE).min(3);
    let h = (r.h - 30) / 4;
    for (i, s) in SCENES.iter().enumerate() {
        let b = Rect::new(r.x, r.y + i as i32 * h, r.w, h - 4);
        let lit = i == cur;
        if lit {
            Pen::new(c).rect(b.x as f32, b.y as f32, b.w as f32, b.h as f32, p.acc, 1.0, N_);
        } else {
            outline(c, b, 1.0, p.hair);
        }
        txt(c, s, b.x + 8, b.y + b.h / 2 + 5, Face::S14, if lit { p.on_t } else { p.fg }, -1, 0.0);
    }
    cap(c, ctx, &format!("GAIN {} \u{b7} LOW CUT {}", ctx.t(GAIN), ctx.t(LOWCUT)), r.x, r.y + r.h - 2);
}

/// Levels as bars about a centre line.
fn bars(c: &mut Canvas, ctx: &Ctx, src: &[f32], r: Rect, ink: u32) {
    let mid = r.y as f32 + r.h as f32 / 2.0;
    Pen::new(c).rect(r.x as f32, mid, r.w as f32, 1.0, ctx.pal.hair, 1.0, N_);
    if !src.is_empty() {
        let n = src.len();
        let bw = r.w as f32 / n as f32;
        for (i, v) in src.iter().enumerate() {
            let h = v.abs().min(1.0) * r.h as f32 / 2.0;
            Pen::new(c).rect(r.x as f32 + i as f32 * bw, mid - h, bw.max(1.0), (h * 2.0).max(1.0), ink, 1.0, N_);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_indices_name_fields_own_controls() {
        use crate::app::play_kit::PlayHost;
        let app = super::super::field_slide_test_app();
        for (i, n) in [(GAIN, "Input gain"), (OUTPUT, "Output"), (LOWCUT, "Low cut Hz"), (PREROLL, "Pre-roll seconds"), (LIMITER, "Limiter"), (MONITOR, "Monitor"), (SCENE, "Scene")] {
            assert_eq!(app.kit_label(i), n, "control {i}");
        }
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        use crate::app::App;
        let mut app = super::super::field_slide_test_app();
        let dir = std::env::temp_dir().join(format!("field-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn App, &SPEC, &dir);
    }

    #[test]
    fn a_tap_selects_and_a_double_tap_puts_back() {
        use crate::app::App;
        let mut app = super::super::field_slide_test_app();
        let before = app.instrument_settings()[GAIN].value.clone();
        let x = crate::ui_kit::slide_kit::macro_x(0) as f32 + 40.0;
        let y = crate::ui_kit::slide_kit::MACRO_Y as f32 + 40.0;
        app.slint_pointer_wide(x, y, 0.0);
        app.slint_pointer_wide(-1.0, -1.0, 0.0);
        assert_eq!(app.instrument_settings()[GAIN].value, before, "a tap only selects");
        use crate::app::play_kit::PlayHost;
        app.kit_set_norm(GAIN, 0.9);
        assert_ne!(app.instrument_settings()[GAIN].value, before);
        for _ in 0..2 {
            app.slint_pointer_wide(x, y, 0.0);
            app.slint_pointer_wide(-1.0, -1.0, 0.0);
        }
        assert_eq!(app.instrument_settings()[GAIN].value, before, "a double tap is the default");
    }

    #[test]
    fn the_stamped_keys_are_the_pad_actions() {
        use crate::app::play_kit::PlayHost;
        use crate::app::{App, Input};
        let mut app = super::super::field_slide_test_app();
        let mon = app.kit_value(MONITOR);
        let r = key_rect(5);
        app.slint_pointer_wide(r.x as f32 + 10.0, r.y as f32 + 10.0, 0.0);
        app.slint_pointer_wide(-1.0, -1.0, 0.0);
        app.tick(&Input::default());
        app.tick(&Input::default());
        assert_ne!(app.kit_value(MONITOR), mon, "MON flips the monitor");
        let lim = app.kit_value(LIMITER);
        let r = key_rect(6);
        app.slint_pointer_wide(r.x as f32 + 10.0, r.y as f32 + 10.0, 0.0);
        app.slint_pointer_wide(-1.0, -1.0, 0.0);
        app.tick(&Input::default());
        assert_ne!(app.kit_value(LIMITER), lim, "LIMIT flips the limiter");
    }
}
