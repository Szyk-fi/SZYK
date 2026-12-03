//! Rings' slide, the "Årsringar" look: HOME is the end of a felled log, its growth rings the resonator's modes, the
//! lower modes inside; a ring thickens and takes the accent while it sounds (the resonator's measured low, mid and high
//! bands and the output level, shared out over the modes by the body's own shape). The presets pick the model; MODEL,
//! PITCH and MINI hold the rest. The settings are `rings.rs`'s own; nothing here changes the sound.

use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Page, Preset, SlideSpec, HERO, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::{self, Face};
use std::f32::consts::PI;

// `rings.rs`'s control indices (a test checks their names); EXCITER is the extra row after the fifteen.
pub const STRUCTURE: usize = 0;
pub const BRIGHTNESS: usize = 1;
pub const DAMPING: usize = 2;
pub const POSITION: usize = 3;
pub const MODEL: usize = 4;
pub const POLY: usize = 5;
pub const OCTAVE: usize = 6;
pub const FM: usize = 7;
pub const PEACE_FX: usize = 8;
pub const FIRMWARE: usize = 9;
pub const MINI_MODE: usize = 10;
pub const MINI_EXCITER: usize = 11;
pub const MINI_HOLD: usize = 12;
pub const CHORD_TABLE: usize = 13;
pub const MINI_TIMBRE: usize = 14;
pub const EXCITER: usize = 15;
pub const NAMES: [&str; 15] = ["Structure", "Brightness", "Damping", "Position", "Model", "Polyphony", "Octave", "FM", "Peace FX", "Firmware", "Mini Mode", "Mini Exciter", "Mini Hold", "Chord Table", "Mini Timbre"];

const N_: Bl = Bl::Normal;

pub const LIGHT: Pal = Pal { dark: false, bg: 0xf1eee7, fg: 0x1c1a16, dim: 0x716f6a, hair: 0xcbc8c1, acc: 0x8a5a22, acc2: 0x2f5d50, card: 0xe0ddd6, card2: 0xd3d0ca, chip: 0xe0ddd6, chip_t: 0x1c1a16, on: 0x8a5a22, on_t: 0xf1eee7, mid: 0x918f89, core: 0x1c1a16 };
pub const DARK: Pal = Pal { dark: true, bg: 0x14120f, fg: 0xefe9dd, dim: 0x97938b, hair: 0x3b3934, acc: 0xe0a65a, acc2: 0x7ac0a4, card: 0x26231f, card2: 0x33302c, chip: 0x26231f, chip_t: 0xefe9dd, on: 0xe0a65a, on_t: 0x14120f, mid: 0x77736c, core: 0xefe9dd };

static PANELS: [Panel; 4] = [Panel { name: "PLAY", width: W }, Panel { name: "MODEL", width: W }, Panel { name: "PITCH", width: W }, Panel { name: "MINI", width: W }];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 3] = [
    Page { name: "MODEL", note: "The resonator: modal, sympathetic strings, a string, an FM voice and their quantised and reverb kinds. Peace FX is the Disastrous Peace string's effect.", ctrls: &[MODEL, POLY, PEACE_FX, STRUCTURE], graph: g_model },
    Page { name: "PITCH", note: "What sets it ringing (the internal exciter, or another app's audio) and how far it is tuned. The pads strum from C3.", ctrls: &[OCTAVE, FM, EXCITER, DAMPING], graph: g_pitch },
    Page { name: "MINI", note: "Lyle Mills' Mini-Elements firmware: its mode, exciter, hold, chord table and timbre. They do nothing on Stock.", ctrls: &[FIRMWARE, MINI_MODE, MINI_EXCITER, MINI_HOLD, CHORD_TABLE, MINI_TIMBRE], graph: g_mini },
];

static PRESETS: [Preset; 6] = [
    Preset { name: "MODAL", vals: &[(MODEL, 0.0)] },
    Preset { name: "SYMPATHETIC", vals: &[(MODEL, 1.0 / 6.0)] },
    Preset { name: "STRING", vals: &[(MODEL, 2.0 / 6.0)] },
    Preset { name: "FM VOICE", vals: &[(MODEL, 3.0 / 6.0)] },
    Preset { name: "QUANTISED", vals: &[(MODEL, 4.0 / 6.0)] },
    Preset { name: "STRING+VERB", vals: &[(MODEL, 5.0 / 6.0)] },
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "rings",
    title: "RINGS",
    sub: "\u{c5}RSRINGAR",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero,
    pad: None,
    pad_box: HERO,
    macros: [STRUCTURE, BRIGHTNESS, DAMPING, POSITION, POLY],
    presets: &PRESETS,
    pages: &PAGES,
};

const MODELS: [&str; 7] = ["MODAL", "SYMPATHETIC", "STRING", "FM VOICE", "SYMP. QUANT", "STRING+VERB", "DIS. PEACE"];

/// The resonator's modes as the panel sets them: (ratio, strength 0..1, how loud now 0..1).
fn modes(ctx: &Ctx) -> Vec<(f32, f32, f32)> {
    let md = ctx.step(MODEL);
    let st = ctx.n(STRUCTURE);
    let br = ctx.n(BRIGHTNESS);
    let mut o: Vec<(usize, f32, f32)> = Vec::new();
    match md {
        0 => (1..=10).for_each(|k| o.push((k, (k as f32).powf(2.0 - 1.3 * st), (k as f32).powf(-(2.2 - 2.2 * br))))),
        1 | 4 => {
            let ch: [f32; 4] = if md == 4 { [1.0, 1.25, 1.5, 2.0] } else { [1.0, 1.0 + st * 0.5, 1.5, 2.0] };
            let mut k = 0;
            for (j, c) in ch.iter().enumerate() {
                for h in 1..=3 {
                    k += 1;
                    o.push((k, c * h as f32, (h as f32).powf(-(2.0 - 1.6 * br)) * if j > 0 { 0.6 } else { 1.0 }));
                }
            }
        }
        2 | 5 => (1..=10).for_each(|k| o.push((k, k as f32 * (1.0 + st * 0.004 * (k * k) as f32), (k as f32).powf(-(2.0 - 1.8 * br))))),
        3 => {
            let r = 0.5 + st * 3.0;
            for n in -3i32..=3 {
                o.push(((n + 4) as usize, (1.0 + n as f32 * r).abs().max(0.2), 0.6f32.powi(n.abs()) * (0.4 + br)));
            }
        }
        _ => (1..=10).for_each(|k| o.push((k, k as f32 * (1.0 + 0.07 * (k as f32 * 5.3).sin() * (0.3 + st)), (k as f32).powf(-(1.6 - br))))),
    }
    // the resonator's own measured bands (low, mid, high), each shared by a third of the modes
    let bands: Vec<f32> = ctx.curve.iter().copied().collect();
    let top = bands.iter().fold(1e-4f32, |m, v| m.max(*v));
    let out = ctx.meter("output").clamp(0.0, 1.0);
    let n = o.len().max(1);
    o.into_iter()
        .enumerate()
        .map(|(i, (k, r, a))| {
            let a = (a * (0.15 + 0.85 * (k as f32 * PI * ctx.n(POSITION)).cos().abs())).min(1.0);
            let band = bands.get(i * 3 / n).map(|b| b / top).unwrap_or(1.0);
            (r, a, (a * out * 2.2 * (0.4 + 0.6 * band)).clamp(0.0, 1.0))
        })
        .collect()
}

fn log_end(c: &mut Canvas, ctx: &Ctx, cx: f32, cy: f32, rmax: f32) {
    let p = &ctx.pal;
    let m = modes(ctx);
    for (i, (r, _, lv)) in m.iter().enumerate() {
        let rad = 8.0 + ((r + 0.5).log2() * 60.0 + i as f32 * 6.0).clamp(0.0, 100.0) / 100.0 * (rmax - 8.0);
        let on = *lv > 0.02;
        Pen::new(c).ring(cx, cy, rad, 1.0 + lv * 6.0, if on { p.acc } else { p.hair }, 1.0, N_);
    }
    Pen::new(c).disc(cx, cy, 3.5, p.fg, 1.0, N_);
}

fn pct(v: f32) -> String {
    format!("{:.0}%", v * 100.0)
}

fn hero(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let cy = (r.y + r.h / 2) as f32;
    log_end(c, ctx, r.x as f32 + 250.0, cy, 80.0);
    // the position the strings are excited at, along the grain
    let px = r.x as f32 + 40.0 + ctx.n(POSITION) * 420.0;
    Pen::new(c).rect(r.x as f32 + 40.0, (r.y + r.h - 4) as f32, 420.0, 1.0, p.hair, 1.0, N_);
    Pen::new(c).poly(&[(px - 6.0, (r.y + r.h) as f32), (px + 6.0, (r.y + r.h) as f32), (px, (r.y + r.h - 10) as f32)], p.acc2, 1.0);
    let x = r.x + 520;
    Pen::new(c).rect(x as f32 - 12.0, r.y as f32 + 4.0, 1.0, r.h as f32 - 8.0, p.hair, 1.0, N_);
    txt(c, &ui_kit::elide(MODELS[ctx.step(MODEL).min(6)], Face::C24, 1.0, 220), x, r.y + 34, Face::C24, p.acc, -1, 1.0);
    txt(c, &format!("POLY {}  \u{b7}  {}", ctx.t(POLY), ctx.t(FIRMWARE).to_uppercase()), x, r.y + 62, Face::M14, p.fg, -1, 0.3);
    txt(c, &format!("STRUCTURE {}", pct(ctx.n(STRUCTURE))), x, r.y + 86, Face::M14, p.dim, -1, 0.3);
    txt(c, &format!("DAMPING {}", pct(ctx.n(DAMPING))), x, r.y + 106, Face::M14, p.dim, -1, 0.3);
    txt(c, &ui_kit::elide(&format!("EXCITER {}", ctx.t(EXCITER).to_uppercase()), Face::M14, 0.3, 220), x, r.y + 126, Face::M14, p.dim, -1, 0.3);
    let lvl = ctx.meter("output").clamp(0.0, 1.0);
    Pen::new(c).rect(x as f32, (r.y + r.h - 18) as f32, 220.0, 6.0, p.card2, 1.0, N_);
    Pen::new(c).rect(x as f32, (r.y + r.h - 18) as f32, 220.0 * lvl, 6.0, p.acc, 1.0, N_);
}

/// A column of choices, the current one filled.
fn chips(c: &mut Canvas, ctx: &Ctx, r: Rect, y: i32, names: &[&str], on: usize, cols: usize) -> i32 {
    let p = &ctx.pal;
    let cw = (r.w - (cols as i32 - 1) * 4) / cols as i32;
    for (j, n) in names.iter().enumerate() {
        let x = r.x + (j % cols) as i32 * (cw + 4);
        let yy = y + (j / cols) as i32 * 24;
        let sel = j == on;
        Pen::new(c).rect(x as f32, yy as f32, cw as f32, 20.0, if sel { p.acc } else { p.chip }, 1.0, N_);
        txt(c, &ui_kit::elide(n, Face::C14, 0.0, cw - 4), x + cw / 2, yy + 15, Face::C14, if sel { p.on_t } else { p.chip_t }, 0, 0.0);
    }
    y + names.len().div_ceil(cols) as i32 * 24
}

fn g_model(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    log_end(c, ctx, (r.x + r.w / 2) as f32, (r.y + 52) as f32, 50.0);
    chips(c, ctx, r, r.y + 112, &MODELS, ctx.step(MODEL), 2);
}

fn g_pitch(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    txt(c, "OCTAVE", r.x, r.y + 16, Face::C14, p.dim, -1, 0.5);
    Pen::new(c).rect(r.x as f32, (r.y + 34) as f32, r.w as f32, 4.0, p.card2, 1.0, N_);
    let oct = (ctx.n(OCTAVE) * 6.0).round() as usize;
    for k in 0..7 {
        let x = r.x as f32 + 6.0 + k as f32 * (r.w - 12) as f32 / 6.0;
        Pen::new(c).rect(x - 3.0, (r.y + 26) as f32, 6.0, 20.0, if k == oct { p.acc } else { p.hair }, 1.0, N_);
    }
    txt(c, "FM", r.x, r.y + 76, Face::C14, p.dim, -1, 0.5);
    Pen::new(c).rect(r.x as f32, (r.y + 94) as f32, r.w as f32, 4.0, p.card2, 1.0, N_);
    Pen::new(c).rect(r.x as f32 + ctx.n(FM) * (r.w - 6) as f32, (r.y + 86) as f32, 6.0, 20.0, p.acc, 1.0, N_);
    cap(c, ctx, &ui_kit::elide(&format!("{} \u{b7} {}", ctx.t(FM), ctx.t(EXCITER).to_uppercase()), Face::M14, 0.0, r.w), r.x, r.y + r.h - 4);
}

fn g_mini(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let y = chips(c, ctx, r, r.y + 4, &["STOCK", "MINI-ELEMENTS"], ctx.step(FIRMWARE), 2);
    let live = ctx.step(FIRMWARE) == 1;
    let y = chips(c, ctx, r, y + 8, &["RINGS", "+ WAVE", "MINI-EL.", "+ EXCITER"], ctx.step(MINI_MODE), 2);
    chips(c, ctx, r, y + 8, &["CLASSIC", "JON", "JOE"], ctx.step(CHORD_TABLE), 3);
    if !live {
        cap(c, ctx, "ONLY ON MINI-ELEMENTS", r.x, r.y + r.h - 4);
    } else {
        txt(c, &ui_kit::elide(&format!("HOLD {} \u{b7} {}", ctx.t(MINI_HOLD).to_uppercase(), ctx.t(MINI_EXCITER).to_uppercase()), Face::M14, 0.0, r.w), r.x, r.y + r.h - 4, Face::M14, p.fg, -1, 0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_indices_name_rings_own_controls() {
        for (i, n) in NAMES.iter().enumerate() {
            assert_eq!(super::super::rings::control_name(i), *n, "control {i}");
        }
        assert_eq!(EXCITER, NAMES.len());
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        use crate::app::App;
        let mut app = super::super::rings::slide_test_app();
        let dir = std::env::temp_dir().join(format!("rings-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn App, &SPEC, &dir);
    }

    #[test]
    fn a_preset_picks_the_model_and_a_double_tap_resets_a_macro() {
        use crate::app::{App, Input};
        use crate::ui_kit::slide_kit::{macro_x, preset_rect, MACRO_Y};
        let mut app = super::super::rings::slide_test_app();
        app.set_slide_dir(std::env::temp_dir().join(format!("rings-slide-b-{}", std::process::id())));
        let tap = |app: &mut super::super::rings::RingsApp, x: f32, y: f32| {
            app.slint_pointer_wide(x, y, 0.0);
            app.tick(&Input::default());
            app.slint_pointer_wide(-1.0, -1.0, 0.0);
            app.tick(&Input::default());
        };
        let r = preset_rect(2);
        tap(&mut app, r.x as f32 + 20.0, r.y as f32 + 10.0);
        assert_eq!(app.instrument_settings()[MODEL].value, "String");
        let before = app.instrument_settings()[DAMPING].value.clone();
        let (x, y) = (macro_x(2) as f32 + 60.0, MACRO_Y as f32 + 30.0);
        tap(&mut app, x, y);
        assert_eq!(app.instrument_settings()[DAMPING].value, before, "a tap only selects");
        std::thread::sleep(std::time::Duration::from_millis(450));
        app.slint_pointer_wide(x, y, 0.0);
        for k in 1..=8 {
            app.slint_pointer_wide(x + k as f32 * 8.0, y, 0.0);
        }
        app.slint_pointer_wide(-1.0, -1.0, 0.0);
        assert_ne!(app.instrument_settings()[DAMPING].value, before);
        std::thread::sleep(std::time::Duration::from_millis(450));
        tap(&mut app, x, y);
        tap(&mut app, x, y);
        assert_eq!(app.instrument_settings()[DAMPING].value, before);
    }
}
