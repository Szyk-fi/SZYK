//! Vistas' slide, the "Fönster" look: HOME is a wall of twelve windows, one per scape, each with its own horizon; the
//! lit one is loaded (a tap loads another), and the scape, the chord now playing, the mood and the key sit in the frame
//! beside. Then COMPOSER, LAYERS, SPACE, and the layers' TONE, MOTION and TIMBRE. The controls are `vistas.rs`'s own
//! play-kit controls; nothing here changes the sound.

use super::{C_AMB, C_BASS, C_COMPLEXITY, C_DELAY, C_DENSITY, C_DURATION, C_MASTER, C_MODE, C_MOOD, C_NOISE, C_OCTAVE, C_PAD, C_REVERB, C_ROOT, C_SCAPE, C_SHIM, C_SPACE, C_VARIATION, C_WIDTH, LAYER_NAMES, SCAPES};
use super::{motion_ctl, timbre_ctl, tone_ctl};
use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Page, Preset, SlideSpec, HERO, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::{self, Face};

const N_: Bl = Bl::Normal;

pub const LIGHT: Pal = Pal { dark: false, bg: 0xdcd9d0, fg: 0x231f1a, dim: 0x6d6963, hair: 0xbbb8af, acc: 0x2a5a78, acc2: 0x8a4a1c, card: 0xcdcac1, card2: 0xbebbb3, chip: 0xcdcac1, chip_t: 0x231f1a, on: 0x2a5a78, on_t: 0xdcd9d0, mid: 0x89857e, core: 0x231f1a };
pub const DARK: Pal = Pal { dark: true, bg: 0x1f1d21, fg: 0xf2ece2, dim: 0x9e9995, hair: 0x454244, acc: 0x8ac0e0, acc2: 0xe89a5a, card: 0x302e30, card2: 0x413e40, chip: 0x302e30, chip_t: 0xf2ece2, on: 0x8ac0e0, on_t: 0x1f1d21, mid: 0x7e7a78, core: 0xf2ece2 };

static PANELS: [Panel; 7] = [
    Panel { name: "VISTA", width: W },
    Panel { name: "COMPOSER", width: W },
    Panel { name: "LAYERS", width: W },
    Panel { name: "SPACE", width: W },
    Panel { name: "TONE", width: W },
    Panel { name: "MOTION", width: W },
    Panel { name: "TIMBRE", width: W },
];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 6] = [
    Page { name: "COMPOSER", note: "Eight chords to a progression. Variation and Complexity shape the chords, Duration how long each one holds; Density thins the notes, Octave moves them.", ctrls: &[C_VARIATION, C_COMPLEXITY, C_DURATION, C_DENSITY, C_OCTAVE], graph: g_comp },
    Page { name: "LAYERS", note: "The five voices: pad, bass, noise, ambience and the shimmer pings. Their bars move with what each one is playing now.", ctrls: &[C_PAD, C_BASS, C_NOISE, C_AMB, C_SHIM], graph: g_layers },
    Page { name: "SPACE", note: "The room the scape sits in: reverb amount and size, the delay, the stereo width and the master level.", ctrls: &[C_REVERB, C_SPACE, C_DELAY, C_WIDTH, C_MASTER], graph: g_space },
    Page { name: "TONE", note: "Each layer's tone, dark to bright.", ctrls: &[tone_ctl(0), tone_ctl(1), tone_ctl(2), tone_ctl(3), tone_ctl(4)], graph: g_tone },
    Page { name: "MOTION", note: "How much each layer drifts and breathes on its own.", ctrls: &[motion_ctl(0), motion_ctl(1), motion_ctl(2), motion_ctl(3), motion_ctl(4)], graph: g_motion },
    Page { name: "TIMBRE", note: "Each layer's own instrument: eight timbres apiece.", ctrls: &[timbre_ctl(0), timbre_ctl(1), timbre_ctl(2), timbre_ctl(3), timbre_ctl(4)], graph: g_timbre },
];

const fn sc(i: usize) -> f32 {
    i as f32 / 11.0
}
static PRESETS: [Preset; 6] = [
    Preset { name: "OPEN SKY", vals: &[(C_SCAPE, sc(0))] },
    Preset { name: "FROZEN LAKE", vals: &[(C_SCAPE, sc(1))] },
    Preset { name: "LAST LIGHT", vals: &[(C_SCAPE, sc(2))] },
    Preset { name: "NIGHT TRAIN", vals: &[(C_SCAPE, sc(6))] },
    Preset { name: "DEEP BLUE", vals: &[(C_SCAPE, sc(10))] },
    Preset { name: "EVENT HORIZON", vals: &[(C_SCAPE, sc(3))] },
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "vistas",
    title: "VISTAS",
    sub: "FÖNSTER",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero,
    pad: None,
    pad_box: HERO,
    macros: [C_MOOD, C_ROOT, C_MODE, C_SCAPE, C_MASTER],
    presets: &PRESETS,
    pages: &PAGES,
};

/// The twelve windows, in window pixels (the app answers a tap on one before the slide does).
pub fn window(i: usize) -> Rect {
    Rect::new(24 + (i % 4) as i32 * 110, 100 + (i / 4) as i32 * 54, 104, 50)
}
pub fn window_at(x: f32, y: f32) -> Option<usize> {
    (0..12).find(|i| window(*i).contains(x, y))
}

fn scape(ctx: &Ctx) -> usize {
    (ctx.meter("SCAPE").round().max(0.0) as usize).min(11)
}

fn outline(c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, t: f32, col: u32) {
    let mut p = Pen::new(c);
    p.rect(x, y, w, t, col, 1.0, N_);
    p.rect(x, y + h - t, w, t, col, 1.0, N_);
    p.rect(x, y, t, h, col, 1.0, N_);
    p.rect(x + w - t, y, t, h, col, 1.0, N_);
}

/// A window's own horizon: a soft ridge, its shape from the scape's number, drifting slowly.
fn horizon(c: &mut Canvas, r: Rect, i: usize, t: f32, col: u32) {
    let (x0, y0, w, h) = (r.x as f32, r.y as f32, r.w as f32, r.h as f32);
    let base = y0 + h * 0.62;
    let amp = 4.0 + ((i * 7) % 9) as f32;
    let f = 1.2 + (i % 5) as f32 * 0.45;
    let mut pts = Vec::with_capacity(34);
    for k in 0..=32 {
        let u = k as f32 / 32.0;
        let y = base - amp * (u * f * 3.1 + i as f32 + t * 0.15).sin() - amp * 0.4 * (u * 7.0 + i as f32 * 1.7).sin();
        pts.push((x0 + u * w, y.clamp(y0 + 2.0, y0 + h)));
    }
    pts.push((x0 + w, y0 + h));
    pts.push((x0, y0 + h));
    Pen::new(c).poly(&pts, col, 1.0);
}

fn hero(c: &mut Canvas, ctx: &Ctx, _r: Rect) {
    let p = &ctx.pal;
    let cur = scape(ctx);
    for (i, s) in SCAPES.iter().enumerate() {
        let r = window(i);
        let on = i == cur;
        Pen::new(c).rect(r.x as f32, r.y as f32, r.w as f32, r.h as f32, if on { p.acc } else { p.card }, 1.0, N_);
        horizon(c, r, i, ctx.secs, if on { p.on_t } else { p.hair });
        outline(c, r.x as f32, r.y as f32, r.w as f32, r.h as f32, if on { 3.0 } else { 1.0 }, if on { p.acc } else { p.fg });
        let first = s.0.split(' ').next().unwrap_or("");
        txt(c, &ui_kit::elide(first, Face::M14, 0.0, r.w - 10), r.x + 6, r.y + 18, Face::M14, if on { p.on_t } else { p.fg }, -1, 0.0);
    }
    // the frame beside: scape, chord, mood, key, mode and transport
    let x = 476;
    txt(c, &SCAPES[cur].0.to_uppercase(), x, 118, Face::M14, p.dim, -1, 0.0);
    let chord = if ctx.status.is_empty() { "Ready" } else { ctx.status.as_str() };
    txt(c, &ui_kit::elide(chord, Face::C46, 0.0, 280), x, 168, Face::C46, p.fg, -1, 0.0);
    let playing = ctx.running == Some(true);
    let step = ctx.meter("STEP").round().max(0.0) as usize;
    for k in 0..8 {
        let bx = x as f32 + k as f32 * 22.0;
        if k == step % 8 && playing {
            Pen::new(c).rect(bx, 182.0, 18.0, 8.0, p.acc, 1.0, N_);
        } else {
            Pen::new(c).rect(bx, 186.0, 18.0, 2.0, p.hair, 1.0, N_);
        }
    }
    let line = format!("{} \u{b7} {} \u{b7} {}", ctx.t(C_MOOD), ctx.t(C_ROOT), ctx.t(C_MODE)).to_uppercase();
    txt(c, &ui_kit::elide(&line, Face::M14, 0.0, 290), x, 214, Face::M14, p.fg, -1, 0.0);
    // the five layers as thin level lines
    for l in 0..5 {
        let v = ctx.meter(&format!("L{l}")).clamp(0.0, 1.0);
        let y = 228.0 + l as f32 * 6.0;
        Pen::new(c).rect(x as f32, y, 200.0, 2.0, p.hair, 1.0, N_);
        Pen::new(c).rect(x as f32, y, 200.0 * v, 2.0, if l == 4 { p.acc2 } else { p.acc }, 1.0, N_);
    }
    txt(c, if playing { "PLAYING" } else { "STOPPED" }, 776, 258, Face::C14, if playing { p.acc } else { p.dim }, 1, 0.0);
}

fn g_comp(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let step = ctx.meter("STEP").round().max(0.0) as usize % 8;
    let prog = ctx.meter("PROG").clamp(0.0, 1.0);
    let cw = r.w as f32 / 8.0;
    // the recent chords as dots (lane 0: notes, one chord per 6 slots, newest first)
    let notes = ctx.lanes.first().cloned().unwrap_or_default();
    for k in 0..8 {
        let x = r.x as f32 + k as f32 * cw;
        let on = k == step;
        Pen::new(c).rect(x + 2.0, r.y as f32 + r.h as f32 - 40.0, cw - 4.0, 10.0, if on { p.acc } else { p.card }, 1.0, N_);
        if on {
            Pen::new(c).rect(x + 2.0, r.y as f32 + r.h as f32 - 28.0, (cw - 4.0) * prog, 2.0, p.acc, 1.0, N_);
        }
    }
    for (j, chunk) in notes.chunks(6).take(8).enumerate() {
        let x = r.x as f32 + r.w as f32 - (j as f32 + 0.5) * cw;
        for n in chunk.iter().filter(|n| **n > 0.0) {
            let y = r.y as f32 + 4.0 + (1.0 - ((n - 24.0) / 72.0).clamp(0.0, 1.0)) * (r.h as f32 - 54.0);
            Pen::new(c).disc(x, y, 3.0, if j == 0 { p.acc } else { p.dim }, 1.0, N_);
        }
    }
    cap(c, ctx, &ui_kit::elide(&format!("CHORD {}/8 \u{b7} {}", step + 1, ctx.status), Face::M14, 0.0, r.w), r.x, r.y + r.h - 2);
}

fn bars(c: &mut Canvas, ctx: &Ctx, r: Rect, vals: [f32; 5], hi: Option<usize>) {
    let p = &ctx.pal;
    let cw = r.w as f32 / 5.0;
    let h = r.h as f32 - 44.0;
    for (l, v) in vals.iter().enumerate() {
        let x = r.x as f32 + l as f32 * cw;
        Pen::new(c).rect(x + 6.0, r.y as f32 + 4.0, cw - 12.0, h, p.card, 1.0, N_);
        Pen::new(c).rect(x + 6.0, r.y as f32 + 4.0 + h * (1.0 - v.clamp(0.0, 1.0)), cw - 12.0, h * v.clamp(0.0, 1.0), if hi == Some(l) { p.acc2 } else { p.acc }, 1.0, N_);
        txt(c, &LAYER_NAMES[l][..3].to_uppercase(), (x + cw / 2.0) as i32, r.y + r.h - 22, Face::C14, p.dim, 0, 0.0);
    }
}

fn g_layers(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let vals = std::array::from_fn(|l| ctx.meter(&format!("L{l}")));
    bars(c, ctx, r, vals, Some(4));
    cap(c, ctx, "WHAT EACH LAYER PLAYS NOW", r.x, r.y + r.h - 2);
}
fn g_tone(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    bars(c, ctx, r, std::array::from_fn(|l| ctx.n(tone_ctl(l))), None);
    cap(c, ctx, "TONE \u{b7} DARK TO BRIGHT", r.x, r.y + r.h - 2);
}
fn g_motion(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    for l in 0..5 {
        let m = ctx.n(motion_ctl(l));
        let y = r.y as f32 + 18.0 + l as f32 * 28.0;
        plot(c, Rect::new(r.x, y as i32 - 10, r.w, 20), 48, ctx.secs, if l == 4 { p.acc2 } else { p.acc }, |u| (u * 6.0 + ctx.secs * (0.3 + 2.0 * m) + l as f32).sin() * (0.15 + 0.85 * m));
    }
    cap(c, ctx, "MOTION \u{b7} STILL TO RESTLESS", r.x, r.y + r.h - 2);
}
fn g_timbre(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    for l in 0..5 {
        let y = r.y + 20 + l as i32 * 28;
        txt(c, &LAYER_NAMES[l][..3].to_uppercase(), r.x, y, Face::C14, p.dim, -1, 0.0);
        txt(c, &ui_kit::elide(ctx.t(timbre_ctl(l)), Face::M14, 0.0, r.w - 44), r.x + 40, y, Face::M14, p.fg, -1, 0.0);
        Pen::new(c).rect(r.x as f32, (y + 7) as f32, r.w as f32, 1.0, p.hair, 1.0, N_);
    }
    cap(c, ctx, "EIGHT TIMBRES A LAYER", r.x, r.y + r.h - 2);
}

fn g_space(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let (cx, cy) = (r.x as f32 + r.w as f32 / 2.0, r.y as f32 + (r.h as f32 - 24.0) / 2.0);
    let size = ctx.n(C_SPACE);
    let amt = ctx.n(C_REVERB);
    let n = 3 + (amt * 6.0) as usize;
    for k in 0..n {
        let ph = ((ctx.secs * 0.25 + k as f32 / n as f32) % 1.0) * (30.0 + 50.0 * size);
        Pen::new(c).ring(cx, cy, 6.0 + ph, 1.5, if k % 2 == 0 { p.acc } else { p.hair }, 1.0, N_);
    }
    let w = ctx.n(C_WIDTH);
    Pen::new(c).rect(cx - 90.0 * w, r.y as f32 + r.h as f32 - 30.0, 180.0 * w, 3.0, p.acc2, 1.0, N_);
    cap(c, ctx, &format!("REVERB {} \u{b7} DELAY {}", ctx.t(C_REVERB), ctx.t(C_DELAY)), r.x, r.y + r.h - 2);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_indices_name_vistas_own_controls() {
        use crate::app::play_kit::PlayHost;
        let app = super::super::slide_test_app();
        for (i, n) in [(C_MOOD, "Mood"), (C_ROOT, "Key"), (C_SCAPE, "Scape"), (C_MASTER, "Master"), (C_OCTAVE, "Octave")] {
            assert_eq!(app.kit_label(i), n);
        }
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        use crate::app::App;
        let mut app = super::super::slide_test_app();
        let dir = std::env::temp_dir().join(format!("vistas-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn App, &SPEC, &dir);
    }

    #[test]
    fn a_window_loads_its_scape() {
        use crate::app::App;
        let mut app = super::super::slide_test_app();
        let r = window(5);
        app.slint_pointer_wide(r.x as f32 + 10.0, r.y as f32 + 10.0, 0.0);
        app.slint_pointer_wide(-1.0, -1.0, 0.0);
        assert!(app.instrument_settings()[C_SCAPE].value.contains(SCAPES[5].0));
    }

    #[test]
    fn a_tap_selects_and_a_double_tap_puts_back() {
        use crate::app::App;
        let mut app = super::super::slide_test_app();
        let before = app.instrument_settings()[C_MASTER].value.clone();
        let x = crate::ui_kit::slide_kit::macro_x(4) as f32 + 40.0;
        let y = crate::ui_kit::slide_kit::MACRO_Y as f32 + 40.0;
        app.slint_pointer_wide(x, y, 0.0);
        app.slint_pointer_wide(-1.0, -1.0, 0.0);
        assert_eq!(app.instrument_settings()[C_MASTER].value, before, "a tap only selects");
        use crate::app::play_kit::PlayHost;
        app.kit_set_norm(C_MASTER, 0.2);
        assert_ne!(app.instrument_settings()[C_MASTER].value, before);
        for _ in 0..2 {
            app.slint_pointer_wide(x, y, 0.0);
            app.slint_pointer_wide(-1.0, -1.0, 0.0);
        }
        assert_eq!(app.instrument_settings()[C_MASTER].value, before, "a double tap is the default");
    }
}
