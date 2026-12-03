//! Elements' slide, the "Korrugerad" look: HOME is a stack of corrugated sheets, one per resonance of the body, the
//! lowest at the bottom, each with one more ripple than the sheet below; a sheet ripples deeper and turns to the accent
//! while that resonance sounds (the first three from the measured output, the rest from the body's own shape and the
//! output level). The presets pick the model; EXCITE, COLOUR, BODY and TUNE hold the rest of the panel. The settings are
//! `elements.rs`'s own; nothing here changes the sound.

use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Page, Preset, SlideSpec, HERO, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::{self, Face};
use std::f32::consts::PI;

// `elements.rs`'s control indices (a test checks their names); INPUT is the extra row after the seventeen.
pub const CONTOUR: usize = 0;
pub const BOW: usize = 1;
pub const BOW_TIMBRE: usize = 2;
pub const BLOW: usize = 3;
pub const FLOW: usize = 4;
pub const BLOW_TIMBRE: usize = 5;
pub const STRIKE: usize = 6;
pub const MALLET: usize = 7;
pub const STRIKE_TIMBRE: usize = 8;
pub const GEOMETRY: usize = 9;
pub const BRIGHTNESS: usize = 10;
pub const DAMPING: usize = 11;
pub const POSITION: usize = 12;
pub const SPACE: usize = 13;
pub const MODEL: usize = 14;
pub const OCTAVE: usize = 15;
pub const FM: usize = 16;
pub const INPUT: usize = 17;
pub const NAMES: [&str; 17] = ["Contour", "Bow", "Bow Timbre", "Blow", "Flow", "Blow Timbre", "Strike", "Mallet", "Strike Timbre", "Geometry", "Brightness", "Damping", "Position", "Space", "Model", "Octave", "FM"];

const N_: Bl = Bl::Normal;

pub const LIGHT: Pal = Pal { dark: false, bg: 0xefeee8, fg: 0x20201c, dim: 0x73726e, hair: 0xcac9c3, acc: 0x9a5a10, acc2: 0x3a6a58, card: 0xdeded8, card2: 0xd2d1cb, chip: 0xdeded8, chip_t: 0x20201c, on: 0x9a5a10, on_t: 0xefeee8, mid: 0x92918c, core: 0x20201c };
pub const DARK: Pal = Pal { dark: true, bg: 0x161612, fg: 0xefeee4, dim: 0x989890, hair: 0x3d3d38, acc: 0xe8a84a, acc2: 0x7ac8a8, card: 0x272723, card2: 0x34342f, chip: 0x272723, chip_t: 0xefeee4, on: 0xe8a84a, on_t: 0x161612, mid: 0x787770, core: 0xefeee4 };

static PANELS: [Panel; 5] = [Panel { name: "PLAY", width: W }, Panel { name: "EXCITE", width: W }, Panel { name: "COLOUR", width: W }, Panel { name: "BODY", width: W }, Panel { name: "TUNE", width: W }];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 4] = [
    Page { name: "EXCITE", note: "Three ways to set the body going: the bow and the breath sustain while a pad is held, the mallet strikes. Contour shapes a held note.", ctrls: &[BOW, BLOW, STRIKE, CONTOUR], graph: g_excite },
    Page { name: "COLOUR", note: "The tone of each exciter: the bow's and the breath's timbre, the breath's flow, the mallet's hardness. Bars are partials, low to high.", ctrls: &[BOW_TIMBRE, BLOW_TIMBRE, FLOW, MALLET, STRIKE_TIMBRE], graph: g_colour },
    Page { name: "BODY", note: "Which body rings and the room behind it. Space at the top freezes the reverb. Input sends another app's audio in as the strike.", ctrls: &[MODEL, SPACE, INPUT], graph: g_body },
    Page { name: "TUNE", note: "The pads play from C3; Octave moves them, FM detunes in semitones. The V/Oct jack adds to both.", ctrls: &[OCTAVE, FM], graph: g_tune },
];

static PRESETS: [Preset; 6] = [
    Preset { name: "MODAL", vals: &[(MODEL, 0.0)] },
    Preset { name: "STRING", vals: &[(MODEL, 1.0 / 3.0)] },
    Preset { name: "STRINGS", vals: &[(MODEL, 2.0 / 3.0)] },
    Preset { name: "OMINOUS", vals: &[(MODEL, 1.0)] },
    Preset { name: "BOWED", vals: &[(STRIKE, 0.0), (BOW, 0.8), (BLOW, 0.0), (CONTOUR, 0.6)] },
    Preset { name: "FROZEN", vals: &[(SPACE, 1.0)] },
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "elements",
    title: "ELEMENTS",
    sub: "KORRUGERAD",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero,
    pad: None,
    pad_box: HERO,
    macros: [GEOMETRY, BRIGHTNESS, DAMPING, POSITION, SPACE],
    presets: &PRESETS,
    pages: &PAGES,
};

const MODELS: [&str; 4] = ["MODAL", "STRING", "STRINGS", "OMINOUS"];

/// The body's resonances as the panel sets them: (k, ratio, strength 0..1, how loud now 0..1).
fn modes(ctx: &Ctx, n: usize) -> Vec<(usize, f32, f32, f32)> {
    let md = ctx.step(MODEL);
    let g = ctx.n(GEOMETRY);
    let e = if md == 0 { 2.0 - 1.3 * g } else { 1.0 + g * 0.06 };
    let out = ctx.meter("output").clamp(0.0, 1.0);
    (1..=n)
        .map(|k| {
            let kf = k as f32;
            let r = kf.powf(e);
            let w = 0.15 + 0.85 * (kf * PI * ctx.n(POSITION)).cos().abs();
            let a = (kf.powf(-(2.2 - 2.2 * ctx.n(BRIGHTNESS))) * w).min(1.0);
            // the first three are measured at their harmonics; the rest follow the body's shape
            let lv = match ctx.curve.get(k - 1) {
                Some(m) if k <= 3 => m * out * 1.6,
                _ => a * out * 1.6,
            };
            (k, r, a, lv.clamp(0.0, 1.0))
        })
        .collect()
}

fn sheets(c: &mut Canvas, ctx: &Ctx, r: Rect, n: usize, depth: f32, t: f32) {
    let p = &ctx.pal;
    let gap = (r.h as f32 - 16.0) / n as f32;
    for (i, (k, _, _, lv)) in modes(ctx, n).into_iter().enumerate() {
        let y = (r.y + r.h) as f32 - 10.0 - i as f32 * gap;
        let amp = (2.0 + lv * depth) * (t * (5.0 + k as f32)).cos();
        let pts: Vec<(f32, f32)> = (0..=120).map(|j| {
            let u = j as f32 / 120.0;
            (r.x as f32 + u * r.w as f32, y - (u * PI * k as f32).sin() * amp)
        }).collect();
        let hot = lv > 0.12;
        Pen::new(c).polyline(&pts, if hot { 3.0 } else { 1.6 }, if hot { p.acc } else { p.fg }, 1.0);
    }
}

fn pct(v: f32) -> String {
    format!("{:.0}%", v * 100.0)
}

fn hero(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let field = Rect::new(r.x + 4, r.y + 4, 520, r.h - 8);
    sheets(c, ctx, field, 8, 9.0, ctx.secs);
    // the position the body is struck at, under the sheets
    let px = field.x as f32 + ctx.n(POSITION) * field.w as f32;
    Pen::new(c).poly(&[(px - 7.0, (r.y + r.h) as f32), (px + 7.0, (r.y + r.h) as f32), (px, (r.y + r.h) as f32 - 10.0)], p.acc2, 1.0);
    let x = r.x + 548;
    Pen::new(c).rect(x as f32 - 12.0, r.y as f32 + 4.0, 1.0, r.h as f32 - 8.0, p.hair, 1.0, N_);
    txt(c, MODELS[ctx.step(MODEL).min(3)], x, r.y + 48, Face::C46, p.acc, -1, 1.0);
    txt(c, &format!("BOW {}  BLOW {}", pct(ctx.n(BOW)), pct(ctx.n(BLOW))), x, r.y + 82, Face::M14, p.fg, -1, 0.3);
    txt(c, &format!("STRIKE {}", pct(ctx.n(STRIKE))), x, r.y + 102, Face::M14, p.fg, -1, 0.3);
    txt(c, &ui_kit::elide(&format!("SPACE {}", ctx.t(SPACE).to_uppercase()), Face::M14, 0.3, 190), x, r.y + 122, Face::M14, p.dim, -1, 0.3);
    let lvl = ctx.meter("output").clamp(0.0, 1.0);
    Pen::new(c).rect(x as f32, (r.y + r.h - 18) as f32, 190.0, 6.0, p.card2, 1.0, N_);
    Pen::new(c).rect(x as f32, (r.y + r.h - 18) as f32, 190.0 * lvl, 6.0, p.acc, 1.0, N_);
}

fn g_excite(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let by = (r.y + r.h - 30) as f32;
    for (k, (name, i)) in [("BOW", BOW), ("BLOW", BLOW), ("HIT", STRIKE)].into_iter().enumerate() {
        let x = r.x as f32 + k as f32 * 40.0;
        let hh = ctx.n(i) * (r.h - 50) as f32;
        let mut pen = Pen::new(c);
        pen.rect(x, by - (r.h - 50) as f32, 30.0, (r.h - 50) as f32, p.card, 1.0, N_);
        pen.rect(x, by - hh, 30.0, hh, if k == 2 { p.acc } else { p.fg }, 1.0, N_);
        txt(c, name, x as i32 + 15, by as i32 + 18, Face::C14, p.dim, 0, 0.0);
    }
    // the contour of a held note
    let gx = r.x as f32 + 126.0;
    let gw = (r.w - 126) as f32;
    let a = 0.02 + ctx.n(CONTOUR) * 0.4;
    let mut q = vec![(gx, by)];
    for i in 0..=40 {
        let tt = i as f32 / 40.0;
        q.push((gx + tt * gw * 0.7, by - (1.0 - (-tt * 0.6 / a).exp()) * (r.h - 60) as f32));
    }
    q.push((gx + gw, by));
    Pen::new(c).rect(gx, by, gw, 1.0, p.hair, 1.0, N_);
    Pen::new(c).polyline(&q, 2.5, p.fg, 1.0);
    cap(c, ctx, "CONTOUR", gx as i32, r.y + r.h - 12);
}

fn g_colour(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    for (k, (name, tim, spread)) in [("BOW", BOW_TIMBRE, 0.2), ("BLOW", BLOW_TIMBRE, ctx.n(FLOW)), ("MALLET", STRIKE_TIMBRE, 1.0 - ctx.n(MALLET))].into_iter().enumerate() {
        let y = r.y + 8 + k as i32 * 54;
        txt(c, name, r.x, y + 14, Face::C14, p.fg, -1, 0.5);
        for i in 0..14 {
            let a = (i as f32 + 1.0).powf(-(1.6 - 1.5 * ctx.n(tim))) * (1.0 - spread * 0.5 * hs(i as f32 * 7.0 + k as f32));
            let h = a * 30.0 + 1.0;
            Pen::new(c).rect(r.x as f32 + i as f32 * 15.0, (y + 50) as f32 - h, 10.0, h, if i % 2 == 1 { p.fg } else { p.acc }, 1.0, N_);
        }
    }
}

fn g_body(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    // the body: its sheets, small
    sheets(c, ctx, Rect::new(r.x, r.y + 4, r.w, 90), 5, 6.0, ctx.secs);
    // the room: the reverb's tail, frozen at the top of Space
    let sp = ctx.n(SPACE) * 2.0;
    let frozen = sp >= 1.75;
    let fb = if frozen { 0.97 } else { 0.3 + sp / 1.75 * 0.5 };
    let by = (r.y + r.h - 24) as f32;
    for k in 0..14 {
        let a = sp.min(1.0) * fb.powi(k);
        Pen::new(c).rect(r.x as f32 + k as f32 * 15.0, by - a * 50.0 - 1.0, 10.0, a * 50.0 + 1.0, if frozen { p.acc } else { p.fg }, 1.0, N_);
    }
    cap(c, ctx, if frozen { "FROZEN" } else { "REVERB TAIL" }, r.x, r.y + r.h - 4);
}

fn g_tune(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let note = 48.0 + (ctx.n(OCTAVE) * 6.0 - 3.0).round() * 12.0 + (ctx.n(FM) * 24.0 - 12.0);
    let x_of = |m: f32| r.x as f32 + (m - 12.0) / 84.0 * r.w as f32;
    for m in 12..=96 {
        let x = x_of(m as f32);
        let cc = m % 12 == 0;
        Pen::new(c).rect(x - 0.5, (r.y + if cc { 70 } else { 92 }) as f32, if cc { 2.0 } else { 1.0 }, if cc { 70.0 } else { 48.0 }, if cc { p.fg } else { p.dim }, 1.0, N_);
    }
    Pen::new(c).rect(x_of(note.clamp(12.0, 96.0)) - 2.0, (r.y + 20) as f32, 4.0, 120.0, p.acc, 1.0, N_);
    let hz = 440.0 * 2f32.powf((note - 69.0) / 12.0);
    cap(c, ctx, &format!("FIRST PAD {} \u{b7} {hz:.0} HZ", crate::util::note_name(note.round() as i32)), r.x, r.y + r.h - 4);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_indices_name_elements_own_controls() {
        for (i, n) in NAMES.iter().enumerate() {
            assert_eq!(super::super::elements::control_name(i), *n, "control {i}");
        }
        assert_eq!(INPUT, NAMES.len());
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        use crate::app::App;
        let mut app = super::super::elements::slide_test_app();
        let dir = std::env::temp_dir().join(format!("elements-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn App, &SPEC, &dir);
    }

    #[test]
    fn a_preset_picks_the_model_and_a_double_tap_resets_a_macro() {
        use crate::app::{App, Input};
        use crate::ui_kit::slide_kit::{macro_x, preset_rect, MACRO_Y};
        let mut app = super::super::elements::slide_test_app();
        app.set_slide_dir(std::env::temp_dir().join(format!("elements-slide-b-{}", std::process::id())));
        let tap = |app: &mut super::super::elements::ElementsApp, x: f32, y: f32| {
            app.slint_pointer_wide(x, y, 0.0);
            app.tick(&Input::default());
            app.slint_pointer_wide(-1.0, -1.0, 0.0);
            app.tick(&Input::default());
        };
        let r = preset_rect(1);
        tap(&mut app, r.x as f32 + 20.0, r.y as f32 + 10.0);
        assert_eq!(app.instrument_settings()[MODEL].value, "String");
        // a tap on a macro selects it and does not move it; a drag moves it; a double tap puts it back
        let before = app.instrument_settings()[GEOMETRY].value.clone();
        let (x, y) = (macro_x(0) as f32 + 60.0, MACRO_Y as f32 + 30.0);
        tap(&mut app, x, y);
        assert_eq!(app.instrument_settings()[GEOMETRY].value, before);
        std::thread::sleep(std::time::Duration::from_millis(450));
        app.slint_pointer_wide(x, y, 0.0);
        for k in 1..=8 {
            app.slint_pointer_wide(x + k as f32 * 8.0, y, 0.0);
        }
        app.slint_pointer_wide(-1.0, -1.0, 0.0);
        assert_ne!(app.instrument_settings()[GEOMETRY].value, before);
        std::thread::sleep(std::time::Duration::from_millis(450));
        tap(&mut app, x, y);
        tap(&mut app, x, y);
        assert_eq!(app.instrument_settings()[GEOMETRY].value, before);
    }
}
