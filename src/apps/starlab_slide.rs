//! Starlab's slide, the "Affisch" look (a printed concert poster): type is the control. HOME sets the three textures
//! huge (a tap picks one), INFINITE as a word you press, the scope small in a card at the right with the LFO ring, the
//! tank's state, CLEAR and KARPLUS / DELAY. Then REVERB, HARMONICS, FILTER, STRING and LFO. The controls are
//! `starlab.rs`'s own play-kit controls; nothing here changes the sound.

use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Page, Preset, SlideSpec, HERO, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::{self, Face};
use std::f32::consts::{PI, TAU};

// `starlab.rs`'s CONTROLS indices.
pub const DECAY: usize = 0;
pub const SIZE: usize = 1;
pub const WET: usize = 2;
pub const SHIMMER: usize = 3;
pub const TUNE: usize = 4;
pub const FEEDBACK: usize = 5;
pub const DAMP: usize = 6;
pub const SPARKLE: usize = 7;
pub const LFO_DEPTH: usize = 8;
pub const LFO_SPEED: usize = 9;
pub const DRY: usize = 10;
pub const ECHO: usize = 11;
pub const TEXTURE: usize = 12;
pub const INFINITE: usize = 13;
pub const KARPLUS: usize = 14;
pub const OCTAVE: usize = 15;

pub const TEXTURES: [&str; 3] = ["SPARSE", "DENSE", "DIFFUSE"];
const TOPO: [&str; 3] = ["2 combs, sample-and-hold", "4 combs, 2 allpasses", "4 combs, 4 allpasses"];
const LFO_TARGETS: [&str; 3] = ["DELAY", "PITCH", "FILTER"];
const LFO_SHAPES: [&str; 6] = ["TRIANGLE", "SQUARE", "RAMP", "SAW", "RANDOM", "ENVELOPE"];

const N_: Bl = Bl::Normal;

pub const LIGHT: Pal = Pal { dark: false, bg: 0xf4f1ea, fg: 0x111111, dim: 0x6c6b68, hair: 0xcbc9c3, acc: 0xc42a16, acc2: 0x1f4fa0, card: 0xe2dfd9, card2: 0xd4d2cc, chip: 0xe2dfd9, chip_t: 0x111111, on: 0xc42a16, on_t: 0xf4f1ea, mid: 0x999793, core: 0x111111 };
pub const DARK: Pal = Pal { dark: true, bg: 0x0e0e0e, fg: 0xf4f1ea, dim: 0x989692, hair: 0x373736, acc: 0xff5a40, acc2: 0x6a9cff, card: 0x202020, card2: 0x2e2e2d, chip: 0x202020, chip_t: 0xf4f1ea, on: 0xff5a40, on_t: 0x0e0e0e, mid: 0x6a6966, core: 0xf4f1ea };

static PANELS: [Panel; 6] = [
    Panel { name: "STARLAB", width: W },
    Panel { name: "REVERB", width: W },
    Panel { name: "HARMONICS", width: W },
    Panel { name: "FILTER", width: W },
    Panel { name: "STRING", width: W },
    Panel { name: "LFO", width: W },
];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 5] = [
    Page { name: "REVERB", note: "Each texture is a different tank. Size/Pitch stretches it (and pitches it down); Infinite lets nothing new in.", ctrls: &[DECAY, TEXTURE, SIZE, INFINITE, WET], graph: g_reverb },
    Page { name: "HARMONICS", note: "Shimmer pitches the tail up into itself; Sparkle adds back a soft-clipped band. The stick's Y pours in shimmer.", ctrls: &[SHIMMER, SPARKLE, DECAY, WET], graph: g_harm },
    Page { name: "FILTER", note: "High Damp darkens the tank's feedback. Dry and Wet set the mix at the output.", ctrls: &[DAMP, DRY, WET], graph: g_filter },
    Page { name: "STRING", note: "Karplus: a pad plucks the string, a held pad bows it, Delay/Tune is its pitch. Delay: two taps on the pads set the time.", ctrls: &[TUNE, FEEDBACK, KARPLUS, ECHO, OCTAVE], graph: g_string },
    Page { name: "LFO", note: "The LFO moves the delay, the pitch or the filter (the menu picks which, and its shape).", ctrls: &[LFO_DEPTH, LFO_SPEED, SIZE, DAMP], graph: g_lfo },
];

static PRESETS: [Preset; 5] = [
    Preset { name: "ROOM", vals: &[(TEXTURE, 0.0), (DECAY, 0.4), (WET, 0.4), (SHIMMER, 0.0)] },
    Preset { name: "HALL", vals: &[(TEXTURE, 0.5), (DECAY, 0.75), (WET, 0.6), (SHIMMER, 0.0)] },
    Preset { name: "SHIMMER", vals: &[(TEXTURE, 1.0), (DECAY, 0.85), (WET, 0.7), (SHIMMER, 0.7)] },
    Preset { name: "DARK", vals: &[(TEXTURE, 0.5), (DECAY, 0.8), (DAMP, 0.85), (SHIMMER, 0.0)] },
    Preset { name: "FROZEN", vals: &[(TEXTURE, 1.0), (DECAY, 1.0), (WET, 0.8), (INFINITE, 1.0)] },
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "starlab",
    title: "STARLAB",
    sub: "AFFISCH",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero,
    pad: None,
    pad_box: HERO,
    macros: [DECAY, SIZE, WET, SHIMMER, FEEDBACK],
    presets: &PRESETS,
    pages: &PAGES,
};

// HOME's own keys, in window pixels (the app answers them before the slide does).
pub fn tex_rect(i: usize) -> Rect {
    Rect::new(24, 98 + i as i32 * 41, 400, 38)
}
pub const INF: Rect = Rect::new(24, 222, 400, 38);
pub const CARD: Rect = Rect::new(452, 98, 324, 76);
pub const CLEAR: Rect = Rect::new(540, 230, 112, 30);
pub const MODE: Rect = Rect::new(664, 230, 112, 30);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Key {
    Texture(usize),
    Infinite,
    Clear,
    Mode,
}

pub fn key_at(x: f32, y: f32) -> Option<Key> {
    for i in 0..3 {
        if tex_rect(i).contains(x, y) {
            return Some(Key::Texture(i));
        }
    }
    [(INF, Key::Infinite), (CLEAR, Key::Clear), (MODE, Key::Mode)].into_iter().find(|(r, _)| r.contains(x, y)).map(|(_, k)| k)
}

/// The texture by Texture's position.
pub fn texture(ctx: &Ctx) -> usize {
    ctx.step(TEXTURE).min(2)
}
fn on(ctx: &Ctx, i: usize) -> bool {
    ctx.n(i) > 0.5
}

fn outline(c: &mut Canvas, r: Rect, w: f32, col: u32) {
    let mut p = Pen::new(c);
    let (x, y, ww, hh) = (r.x as f32, r.y as f32, r.w as f32, r.h as f32);
    p.rect(x, y, ww, w, col, 1.0, N_);
    p.rect(x, y + hh - w, ww, w, col, 1.0, N_);
    p.rect(x, y, w, hh, col, 1.0, N_);
    p.rect(x + ww - w, y, w, hh, col, 1.0, N_);
}

fn chip(c: &mut Canvas, p: &Pal, r: Rect, label: &str, lit: bool) {
    Pen::new(c).rect(r.x as f32, r.y as f32, r.w as f32, r.h as f32, if lit { p.acc } else { p.bg }, 1.0, N_);
    outline(c, r, 1.5, if lit { p.acc } else { p.fg });
    txt(c, &ui_kit::elide(label, Face::S14, 0.0, r.w - 8), r.x + r.w / 2, r.y + r.h / 2 + 5, Face::S14, if lit { p.on_t } else { p.fg }, 0, 0.0);
}

fn scope(c: &mut Canvas, ctx: &Ctx, r: Rect, col: u32, t: f32) {
    let mid = r.y as f32 + r.h as f32 / 2.0;
    Pen::new(c).rect(r.x as f32, mid, r.w as f32, 1.0, ctx.pal.hair, 1.0, N_);
    if ctx.trace.len() > 1 {
        let n = ctx.trace.len();
        let pts: Vec<(f32, f32)> = ctx.trace.iter().enumerate().map(|(i, v)| (r.x as f32 + i as f32 / (n - 1) as f32 * r.w as f32, mid - v.clamp(-1.0, 1.0) * r.h as f32 * 0.46)).collect();
        Pen::new(c).polyline(&pts, t, col, 1.0);
    }
}

/// The LFO ring: the tank's energy as the arc round it, the LFO's phase as a dot (pulled in and out by its value).
fn ring(c: &mut Canvas, ctx: &Ctx, cx: f32, cy: f32, r: f32) {
    let p = &ctx.pal;
    let e = ctx.meter("E").clamp(0.0, 1.0);
    let mut pen = Pen::new(c);
    pen.ring(cx, cy, r, 7.0, p.hair, 1.0, N_);
    if e > 0.004 {
        pen.arc(cx, cy, r, 7.0, -PI / 2.0, -PI / 2.0 + (e * TAU * 0.999).max(0.05), p.acc2);
    }
    let a = ctx.meter("PH") * TAU - PI / 2.0;
    let rr = r - 16.0 + ctx.meter("LV") * 8.0;
    pen.ring(cx, cy, r - 16.0, 1.0, p.hair, 1.0, N_);
    pen.disc(cx + a.cos() * rr, cy + a.sin() * rr, 6.0, p.acc, 1.0, N_);
}

fn tag(ctx: &Ctx) -> String {
    if on(ctx, INFINITE) {
        "INFINITE".into()
    } else {
        format!("ENERGY {:.0}%", ctx.meter("E").clamp(0.0, 1.0) * 100.0)
    }
}
fn lfo_target(ctx: &Ctx) -> &'static str {
    LFO_TARGETS[(ctx.meter("TGT").round().max(0.0) as usize).min(2)]
}

fn hero(c: &mut Canvas, ctx: &Ctx, _r: Rect) {
    let p = &ctx.pal;
    let tx = texture(ctx);
    // the three textures, set huge: the chosen one printed in red
    for (i, name) in TEXTURES.iter().enumerate() {
        let r = tex_rect(i);
        let lit = i == tx;
        if lit {
            Pen::new(c).rect(r.x as f32, r.y as f32, r.w as f32, r.h as f32, p.acc, 1.0, N_);
        }
        txt(c, name, r.x + 8, r.y + r.h - 4, Face::C46, if lit { p.on_t } else { p.fg }, -1, -0.5);
    }
    // INFINITE, a word you press
    let inf = on(ctx, INFINITE);
    Pen::new(c).rect(INF.x as f32, INF.y as f32, INF.w as f32, INF.h as f32, if inf { p.fg } else { p.bg }, 1.0, N_);
    outline(c, INF, 3.0, p.fg);
    txt(c, "INFINITE", INF.x + 8, INF.y + INF.h - 4, Face::C46, if inf { p.bg } else { p.fg }, -1, -0.5);
    // the picture, small in the corner
    Pen::new(c).rect(CARD.x as f32, CARD.y as f32, CARD.w as f32, CARD.h as f32, p.card, 1.0, N_);
    scope(c, ctx, Rect::new(CARD.x + 4, CARD.y + 4, CARD.w - 8, CARD.h - 8), p.fg, 2.0);
    ring(c, ctx, 488.0, 216.0, 34.0);
    txt(c, &tag(ctx), 540, 196, Face::S14, p.fg, -1, 0.0);
    txt(c, &format!("LFO {}", lfo_target(ctx)), 540, 216, Face::M14, p.dim, -1, 0.0);
    txt(c, &ui_kit::elide(&ctx.status, Face::M14, 0.0, 236), 776, 196, Face::M14, p.dim, 1, 0.0);
    chip(c, p, CLEAR, "CLEAR", false);
    chip(c, p, MODE, if on(ctx, KARPLUS) { "KARPLUS" } else { "DELAY" }, false);
}

fn g_reverb(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let tx = texture(ctx);
    let ch = (r.h - 24) / 3;
    for i in 0..3 {
        let y = r.y + i as i32 * ch;
        let lit = i == tx;
        let b = Rect::new(r.x, y, r.w, ch - 4);
        if lit {
            Pen::new(c).rect(b.x as f32, b.y as f32, b.w as f32, b.h as f32, p.card, 1.0, N_);
        }
        outline(c, b, if lit { 2.5 } else { 1.0 }, if lit { p.acc } else { p.hair });
        txt(c, TEXTURES[i], b.x + 8, b.y + 20, Face::S14, if lit { p.acc } else { p.fg }, -1, 0.0);
        txt(c, &ui_kit::elide(TOPO[i], Face::R14, 0.0, b.w - 16), b.x + 8, b.y + b.h - 6, Face::R14, p.dim, -1, 0.0);
        // the combs as bars (they grow with Size)
        let n = if i == 0 { 2 } else { 4 };
        let sm = 2f32.powf((ctx.n(SIZE) - 0.5) * 2.0);
        for k in 0..n {
            let w = (30.0 + k as f32 * 6.0) * sm * 0.7;
            Pen::new(c).rect((b.x + b.w - 90) as f32, (b.y + 8 + k * 6) as f32, w.min(84.0), 3.0, if lit { p.fg } else { p.dim }, 1.0, N_);
        }
    }
    cap(c, ctx, &format!("{}{}", TEXTURES[tx], if on(ctx, INFINITE) { " \u{b7} INFINITE" } else { "" }), r.x, r.y + r.h - 2);
}

fn g_harm(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    // the scope with the shimmer's octave above it drawn faint
    let top = Rect::new(r.x, r.y + 4, r.w, (r.h - 30) / 2);
    let lo = Rect::new(r.x, top.y + top.h + 4, r.w, top.h);
    scope(c, ctx, lo, p.acc, 1.5);
    let sh = ctx.n(SHIMMER);
    let mid = top.y as f32 + top.h as f32 / 2.0;
    if ctx.trace.len() > 1 {
        let n = ctx.trace.len();
        let pts: Vec<(f32, f32)> = (0..n).map(|i| (top.x as f32 + i as f32 / (n - 1) as f32 * top.w as f32, mid - ctx.trace[(i * 2) % n].clamp(-1.0, 1.0) * top.h as f32 * 0.46 * sh)).collect();
        Pen::new(c).polyline(&pts, 1.5, p.acc2, 1.0);
    }
    cap(c, ctx, &format!("SHIMMER {} \u{b7} SPARKLE {}", ctx.t(SHIMMER), ctx.t(SPARKLE)), r.x, r.y + r.h - 2);
}

fn g_filter(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let g = Rect::new(r.x, r.y, r.w, r.h - 24);
    outline(c, g, 1.0, p.hair);
    let hd = ctx.n(DAMP);
    plot(c, Rect::new(g.x + 2, g.y + 8, g.w - 4, g.h - 16), 60, 3.0, p.acc, |u| {
        let f = 20.0 * 1000f32.powf(u);
        let fc = 20_000.0 * (1.0 - hd).powi(2) + 400.0;
        (1.0 / (1.0 + (f / fc).powi(2)).sqrt()).clamp(0.0, 1.0)
    });
    for (f, lab) in [(100.0f32, "100"), (1000.0, "1k"), (10_000.0, "10k")] {
        let x = g.x as f32 + (f / 20.0).log10() / 3.0 * g.w as f32;
        Pen::new(c).rect(x, g.y as f32, 1.0, g.h as f32, p.hair, 1.0, N_);
        txt(c, lab, x as i32 + 3, g.y + g.h - 4, Face::R14, p.dim, -1, 0.0);
    }
    cap(c, ctx, &format!("HIGH DAMP {}", ctx.t(DAMP)), r.x, r.y + r.h - 2);
}

fn g_string(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let kar = on(ctx, KARPLUS);
    let held = ctx.meter("HELD").round() as i32;
    let (cw, ch) = (r.w as f32 / 4.0, (r.h - 24) as f32 / 4.0);
    for k in 0..16usize {
        let (row, col) = (k / 4, k % 4);
        let rank = crate::pad_order::rank(k);
        let (x, y) = (r.x as f32 + col as f32 * cw, r.y as f32 + row as f32 * ch);
        let lit = held == k as i32;
        Pen::new(c).rect(x + 2.0, y + 2.0, cw - 4.0, ch - 4.0, if lit { p.acc } else { p.bg }, 1.0, N_);
        outline(c, Rect::new(x as i32 + 2, y as i32 + 2, cw as i32 - 4, ch as i32 - 4), 1.0, if lit { p.acc } else { p.hair });
        let lab = if kar { crate::util::note_name(48 + rank as i32 + 12 * ctx.meter("OCT").round() as i32) } else { "TAP".into() };
        txt(c, &lab, (x + cw / 2.0) as i32, (y + ch / 2.0 + 5.0) as i32, Face::C14, if lit { p.on_t } else { p.fg }, 0, 0.0);
    }
    cap(c, ctx, &format!("{} \u{b7} {}", if kar { "KARPLUS" } else { "DELAY" }, ctx.t(TUNE)), r.x, r.y + r.h - 2);
}

fn lfo_raw(shape: usize, u: f32) -> f32 {
    match shape {
        0 => 1.0 - 4.0 * (u - 0.5).abs(),
        1 => if u < 0.5 { 1.0 } else { -1.0 },
        2 => u * 2.0 - 1.0,
        3 => 1.0 - u * 2.0,
        4 => ((u * 5.0).floor() * 12.9898).sin() * 0.9,
        _ => (if u < 0.1 { u * 10.0 } else { (-(u - 0.1) * 4.0).exp() }) * 2.0 - 1.0,
    }
}

fn g_lfo(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let shape = (ctx.meter("SHP").round().max(0.0) as usize).min(5);
    let g = Rect::new(r.x, r.y + 4, r.w, r.h - 64);
    outline(c, g, 1.0, p.hair);
    let n = 48;
    let pts: Vec<(f32, f32)> = (0..=n).map(|i| {
        let u = i as f32 / n as f32;
        (g.x as f32 + u * g.w as f32, g.y as f32 + g.h as f32 / 2.0 - lfo_raw(shape, u) * (g.h as f32 - 12.0) / 2.0)
    }).collect();
    Pen::new(c).polyline(&pts, 1.5, p.dim, 1.0);
    let ph = ctx.meter("PH").clamp(0.0, 1.0);
    let x = g.x as f32 + ph * g.w as f32;
    Pen::new(c).rect(x - 1.0, g.y as f32, 2.0, g.h as f32, p.acc, 1.0, N_);
    Pen::new(c).disc(x, g.y as f32 + g.h as f32 / 2.0 - ctx.meter("LV") * (g.h as f32 - 12.0) / 2.0, 5.0, p.acc, 1.0, N_);
    txt(c, LFO_SHAPES[shape], r.x, g.y + g.h + 20, Face::S14, p.fg, -1, 0.0);
    txt(c, &format!("\u{2192} {}", lfo_target(ctx)), r.x + r.w, g.y + g.h + 20, Face::M14, p.acc2, 1, 0.0);
    cap(c, ctx, &format!("RATE {} \u{b7} OUT {:+.2}", ctx.t(LFO_SPEED), ctx.meter("LV")), r.x, r.y + r.h - 2);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_indices_name_starlabs_own_controls() {
        use crate::app::play_kit::PlayHost;
        let app = super::super::slide_test_app();
        for (i, n) in [(DECAY, "Decay"), (SIZE, "Size/Pitch"), (WET, "Wet"), (SHIMMER, "Shimmer"), (TUNE, "Delay/Tune"), (FEEDBACK, "Feedback"), (DAMP, "High Damp"), (SPARKLE, "Sparkle"), (LFO_DEPTH, "LFO Depth"), (LFO_SPEED, "LFO Speed"), (DRY, "Dry"), (ECHO, "Echo On"), (TEXTURE, "Texture"), (INFINITE, "Infinite"), (KARPLUS, "Delay/Karplus"), (OCTAVE, "Octave")] {
            assert_eq!(app.kit_label(i), n, "control {i}");
        }
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        use crate::app::App;
        let mut app = super::super::slide_test_app();
        let dir = std::env::temp_dir().join(format!("starlab-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn App, &SPEC, &dir);
    }

    #[test]
    fn a_tap_selects_and_a_double_tap_puts_back() {
        use crate::app::App;
        let mut app = super::super::slide_test_app();
        let before = app.instrument_settings()[WET].value.clone();
        let x = crate::ui_kit::slide_kit::macro_x(2) as f32 + 40.0;
        let y = crate::ui_kit::slide_kit::MACRO_Y as f32 + 40.0;
        app.slint_pointer_wide(x, y, 0.0);
        app.slint_pointer_wide(-1.0, -1.0, 0.0);
        assert_eq!(app.instrument_settings()[WET].value, before, "a tap only selects");
        use crate::app::play_kit::PlayHost;
        app.kit_set_norm(WET, 0.95);
        assert_ne!(app.instrument_settings()[WET].value, before);
        for _ in 0..2 {
            app.slint_pointer_wide(x, y, 0.0);
            app.slint_pointer_wide(-1.0, -1.0, 0.0);
        }
        assert_eq!(app.instrument_settings()[WET].value, before, "a double tap is the default");
    }

    #[test]
    fn the_big_words_pick_the_texture_and_freeze() {
        use crate::app::play_kit::PlayHost;
        use crate::app::App;
        let mut app = super::super::slide_test_app();
        let tap = |app: &mut super::super::StarlabApp, r: Rect| {
            app.slint_pointer_wide(r.x as f32 + 20.0, r.y as f32 + 10.0, 0.0);
            app.slint_pointer_wide(-1.0, -1.0, 0.0);
        };
        tap(&mut app, tex_rect(2));
        assert_eq!(app.kit_value(TEXTURE), "Diffuse");
        tap(&mut app, tex_rect(0));
        assert_eq!(app.kit_value(TEXTURE), "Sparse");
        let off = app.kit_norm(INFINITE).unwrap_or(0.0);
        tap(&mut app, INF);
        assert!(app.kit_norm(INFINITE).unwrap_or(0.0) > off, "INFINITE presses on");
        tap(&mut app, INF);
        assert_eq!(app.kit_norm(INFINITE).unwrap_or(0.0), off, "and off");
        let k = app.kit_norm(KARPLUS).unwrap_or(0.0);
        tap(&mut app, MODE);
        assert_ne!(app.kit_norm(KARPLUS).unwrap_or(0.0), k, "KARPLUS / DELAY switches the mode");
    }
}
