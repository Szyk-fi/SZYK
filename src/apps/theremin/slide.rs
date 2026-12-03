//! The Theremin's slide, the "Antenn" look: HOME is the instrument's own antenna, a vertical rod with its field lines
//! around it, crowding in as the pitch hand comes closer and lighting while the voice sounds, and the volume loop
//! beside it, as heavy as the control hand is near. VOICE, TUNING and EXPRESSION hold the settings. The settings are
//! `theremin.rs`'s own; nothing here changes the sound.

use super::*;
use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Page, Preset, SlideSpec, HERO, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::{self, Face};
use std::f32::consts::TAU;

const N_: Bl = Bl::Normal;

pub const LIGHT: Pal = Pal { dark: false, bg: 0xf1eee7, fg: 0x1c1a16, dim: 0x716f6a, hair: 0xcbc8c1, acc: 0x2f6b55, acc2: 0xb0401c, card: 0xe0ddd6, card2: 0xd3d0ca, chip: 0xe0ddd6, chip_t: 0x1c1a16, on: 0x2f6b55, on_t: 0xf1eee7, mid: 0x918f89, core: 0x1c1a16 };
pub const DARK: Pal = Pal { dark: true, bg: 0x14120f, fg: 0xefe9dd, dim: 0x97938b, hair: 0x3b3934, acc: 0x6ad0a4, acc2: 0xff8a5a, card: 0x26231f, card2: 0x33302c, chip: 0x26231f, chip_t: 0xefe9dd, on: 0x6ad0a4, on_t: 0x14120f, mid: 0x77736c, core: 0xefe9dd };

static PANELS: [Panel; 4] = [Panel { name: "PLAY", width: W }, Panel { name: "VOICE", width: W }, Panel { name: "TUNING", width: W }, Panel { name: "EXPRESSION", width: W }];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 3] = [
    Page { name: "VOICE", note: "The voice, the vowel the Vocal voice sings, which hand plays the pitch, and what the other hand does: volume, filter or both.", ctrls: &[P_VOICE, P_PITCH_HAND, P_VOWEL, P_CONTROL], graph: g_voice },
    Page { name: "TUNING", note: "The lowest note and how many octaves the pitch hand spans, and the scale it snaps to (Free is the classic glide). The pads play the scale.", ctrls: &[P_LOW, P_RANGE, P_SCALE, P_ROOT], graph: g_tuning },
    Page { name: "EXPRESSION", note: "Glide between notes, the vibrato's rate and depth (the stick adds more), and the control hand's job.", ctrls: &[P_GLIDE, P_VIB_RATE, P_VIB_DEPTH, P_CONTROL], graph: g_expression },
];

const fn at(i: usize, v: i32) -> f32 {
    (v - DEFS[i].min) as f32 / (DEFS[i].max - DEFS[i].min) as f32
}
static PRESETS: [Preset; 6] = [
    Preset { name: "CLASSIC", vals: &[(P_VOICE, 0.0), (P_SCALE, 0.0), (P_GLIDE, at(P_GLIDE, 5)), (P_VIB_DEPTH, at(P_VIB_DEPTH, 8))] },
    Preset { name: "PENTATONIC", vals: &[(P_SCALE, at(P_SCALE, 7))] },
    Preset { name: "VOCAL", vals: &[(P_VOICE, at(P_VOICE, 1))] },
    Preset { name: "STRING", vals: &[(P_VOICE, at(P_VOICE, 2))] },
    Preset { name: "GLASS", vals: &[(P_VOICE, at(P_VOICE, 3))] },
    Preset { name: "FREE", vals: &[(P_SCALE, 0.0)] },
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "theremin",
    title: "THEREMIN",
    sub: "ANTENN",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero,
    pad: None,
    pad_box: HERO,
    macros: [P_VOICE, P_SCALE, P_ROOT, P_GLIDE, P_RANGE],
    presets: &PRESETS,
    pages: &PAGES,
};

/// The rod and its field lines at (cx, cy), `reach` the largest ring.
fn antenna(c: &mut Canvas, ctx: &Ctx, cx: f32, cy: f32, h: f32, reach: f32) {
    let p = &ctx.pal;
    let near = ctx.meter("handp").clamp(0.0, 1.0);
    let on = ctx.meter("gate") > 0.5;
    let step = reach / 6.0 * (1.0 - near * 0.47);
    for k in 1..=6 {
        Pen::new(c).ring(cx, cy, 6.0 + k as f32 * step, if on { 1.8 } else { 1.2 }, if on { p.acc } else { p.hair }, 1.0, N_);
    }
    Pen::new(c).rect(cx - 3.0, cy - h / 2.0, 6.0, h, p.fg, 1.0, N_);
    Pen::new(c).disc(cx, cy - h / 2.0, 5.0, p.fg, 1.0, N_);
}

fn hero(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let cy = (r.y + r.h / 2) as f32;
    antenna(c, ctx, r.x as f32 + 300.0, cy, (r.h - 16) as f32, 80.0);
    // the volume loop, at the left, as heavy as the control hand is near
    let ctl = ctx.meter("handc").clamp(0.0, 1.0);
    let (lx, ly) = (r.x as f32 + 90.0, (r.y + r.h - 40) as f32);
    let mut pts = Vec::new();
    for i in 0..=48 {
        let a = i as f32 / 48.0 * TAU;
        pts.push((lx + a.cos() * 60.0, ly + a.sin() * 18.0));
    }
    Pen::new(c).polyline(&pts, 2.0 + ctl * 6.0, if ctl > 0.05 { p.acc2 } else { p.fg }, 1.0);
    Pen::new(c).rect(lx + 58.0, ly - 2.0, 120.0, 4.0, p.fg, 1.0, N_);
    txt(c, "VOLUME", r.x + 90, r.y + r.h - 4, Face::C14, p.dim, 0, 0.5);
    txt(c, "PITCH", r.x + 300, r.y + r.h - 1, Face::C14, p.dim, 0, 0.5);
    // the note and the settings, at the right
    let x = r.x + 528;
    Pen::new(c).rect(x as f32 - 12.0, r.y as f32 + 4.0, 1.0, r.h as f32 - 8.0, p.hair, 1.0, N_);
    let on = ctx.meter("gate") > 0.5;
    let pitch = ctx.meter("pitch");
    let note = if on { crate::util::note_name(pitch.round() as i32) } else { "\u{2014}".into() };
    let cents = ((pitch - pitch.round()) * 100.0).round() as i32;
    txt(c, &note, x, r.y + 50, Face::C46, if on { p.acc } else { p.dim }, -1, 1.0);
    if on {
        txt(c, &format!("{cents:+} CT"), x + 110, r.y + 50, Face::M14, p.dim, -1, 0.3);
    }
    txt(c, &ui_kit::elide(&format!("{} \u{b7} {} {}", ctx.t(P_VOICE).to_uppercase(), ctx.t(P_ROOT), ctx.t(P_SCALE).to_uppercase()), Face::M14, 0.3, 220), x, r.y + 80, Face::M14, p.fg, -1, 0.3);
    for (k, (name, m)) in [("PITCH HAND", "handp"), ("CONTROL", "handc"), ("LEVEL", "amp")].into_iter().enumerate() {
        let y = r.y + 96 + k as i32 * 22;
        let v = ctx.meter(m).clamp(0.0, 1.0);
        Pen::new(c).rect(x as f32 + 96.0, y as f32 + 4.0, 124.0, 6.0, p.card2, 1.0, N_);
        Pen::new(c).rect(x as f32 + 96.0, y as f32 + 4.0, 124.0 * v, 6.0, if k == 2 { p.acc } else { p.fg }, 1.0, N_);
        txt(c, name, x, y + 13, Face::C14, p.dim, -1, 0.5);
    }
}

fn g_voice(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let sel = ctx.step(P_VOICE);
    for (k, name) in VOICES.iter().enumerate() {
        let y = r.y + 4 + k as i32 * 34;
        let on = k == sel;
        Pen::new(c).rect(r.x as f32, y as f32, r.w as f32, 30.0, if on { p.acc } else { p.chip }, 1.0, N_);
        let ink = if on { p.on_t } else { p.chip_t };
        txt(c, &name.to_uppercase(), r.x + 8, y + 20, Face::C14, ink, -1, 0.5);
        // a cycle of the voice's shape
        let w = Rect::new(r.x + 80, y + 4, r.w - 88, 22);
        plot(c, w, 60, 1.5, ink, |u| {
            let a = u * TAU * 2.0;
            0.5 + 0.45 * match k {
                0 => a.sin(),
                1 => (a.sin() + 0.5 * (a * 3.0).sin() * (a * 0.5).cos()).clamp(-1.0, 1.0),
                2 => (1.0 - 2.0 * (u * 2.0).fract()) * 0.9,
                _ => (a.sin() + 0.35 * (a * 2.83).sin() + 0.14 * (a * 5.42).sin()) / 1.5,
            }
        });
    }
    cap(c, ctx, &ui_kit::elide(&format!("VOWEL {} \u{b7} PITCH {}", ctx.t(P_VOWEL).to_uppercase(), ctx.t(P_PITCH_HAND).to_uppercase()), Face::M14, 0.0, r.w), r.x, r.y + r.h - 4);
}

fn g_tuning(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let low = DEFS[P_LOW].min + (ctx.n(P_LOW) * (DEFS[P_LOW].max - DEFS[P_LOW].min) as f32).round() as i32;
    let range = DEFS[P_RANGE].min + (ctx.n(P_RANGE) * (DEFS[P_RANGE].max - DEFS[P_RANGE].min) as f32).round() as i32;
    let scale = DEFS[P_SCALE].min + (ctx.n(P_SCALE) * (DEFS[P_SCALE].max - DEFS[P_SCALE].min) as f32).round() as i32;
    let root = DEFS[P_ROOT].min + (ctx.n(P_ROOT) * (DEFS[P_ROOT].max - DEFS[P_ROOT].min) as f32).round() as i32;
    // the whole keyboard 24..96, the hand's span on it, the scale's notes marked
    let x_of = |m: i32| r.x as f32 + (m - 24) as f32 / 72.0 * r.w as f32;
    let (a, b) = (x_of(low), x_of((low + range * 12).min(96)));
    Pen::new(c).rect(a, (r.y + 20) as f32, b - a, 100.0, p.card, 1.0, N_);
    for m in 24..=96 {
        let x = x_of(m);
        let inside = m >= low && m <= low + range * 12;
        let fits = scale <= 0 || scale_has(scale, root, m);
        let cc = m % 12 == 0;
        let h = if cc { 80.0 } else { 56.0 };
        Pen::new(c).rect(x - 0.5, (r.y + 120) as f32 - h, if cc { 2.0 } else { 1.0 }, h, if inside && fits { p.acc } else if cc { p.fg } else { p.hair }, 1.0, N_);
    }
    let pitch = ctx.meter("pitch");
    if ctx.meter("gate") > 0.5 {
        Pen::new(c).rect(x_of(pitch.round() as i32) - 2.0, (r.y + 8) as f32, 4.0, 120.0, p.acc2, 1.0, N_);
    }
    cap(c, ctx, &format!("{} + {} OCT", ctx.t(P_LOW), range), r.x, r.y + r.h - 4);
}

fn g_expression(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    // the vibrato: a wave as fast and as deep as it is set
    let area = Rect::new(r.x, r.y + 8, r.w, 70);
    Pen::new(c).rect(area.x as f32, (area.y + area.h / 2) as f32, area.w as f32, 1.0, p.hair, 1.0, N_);
    let rate = 2.0 + ctx.n(P_VIB_RATE) * 7.0;
    let depth = ctx.n(P_VIB_DEPTH);
    let ph = ctx.secs * 2.0;
    plot(c, area, 120, 2.5, p.acc, |u| 0.5 + 0.45 * depth * (u * rate * 1.5 + ph).sin());
    // the glide: a step from one note to the next, as slow as it is set
    let g = Rect::new(r.x, r.y + 96, r.w, 50);
    let tau = ctx.n(P_GLIDE).max(0.01) * 0.6;
    plot(c, g, 80, 2.5, p.fg, |u| if u < 0.25 { 0.1 } else { 0.1 + 0.8 * (1.0 - (-(u - 0.25) / tau).exp()) });
    cap(c, ctx, &format!("GLIDE {} \u{b7} VIB {}", ctx.t(P_GLIDE), ctx.t(P_VIB_DEPTH)), r.x, r.y + r.h - 4);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_indices_name_the_theremins_own_settings() {
        for (i, n) in [(P_VOICE, "Voice"), (P_SCALE, "Scale"), (P_ROOT, "Root"), (P_GLIDE, "Glide"), (P_RANGE, "Range"), (P_VIB_DEPTH, "Vibrato depth")] {
            assert_eq!(DEFS[i].label, n);
        }
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        use crate::app::App;
        let mut app = super::super::slide_test_app();
        let dir = std::env::temp_dir().join(format!("theremin-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn App, &SPEC, &dir);
    }

    #[test]
    fn a_preset_sets_the_voice_and_a_double_tap_resets_a_macro() {
        use crate::app::{App, Input};
        use crate::ui_kit::slide_kit::{macro_x, preset_rect, MACRO_Y};
        let mut app = super::super::slide_test_app();
        app.set_slide_dir(std::env::temp_dir().join(format!("theremin-slide-b-{}", std::process::id())));
        let tap = |app: &mut ThereminApp, x: f32, y: f32| {
            app.slint_pointer_wide(x, y, 0.0);
            app.tick(&Input::default());
            app.slint_pointer_wide(-1.0, -1.0, 0.0);
            app.tick(&Input::default());
        };
        let r = preset_rect(4);
        tap(&mut app, r.x as f32 + 20.0, r.y as f32 + 10.0);
        assert_eq!(app.p.get(P_VOICE), 3, "GLASS");
        app.p.set(P_GLIDE, 7);
        let (x, y) = (macro_x(3) as f32 + 60.0, MACRO_Y as f32 + 30.0);
        tap(&mut app, x, y);
        assert_eq!(app.p.get(P_GLIDE), 7, "a tap only selects");
        tap(&mut app, x, y);
        assert_eq!(app.p.get(P_GLIDE), DEFS[P_GLIDE].default, "a double tap is the default");
    }
}
