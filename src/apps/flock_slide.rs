//! Flock's slide, the "Murmuration" look: HOME is the flock as one body, a halftone of dots that swell where the
//! birds are thick (a tight flock is a dark mass, a loose one a mist), the singing parts in the accent. Beside it the
//! state, the six scenes and the sound. VOICE sets each bird on the note it sings; FLOCK holds the flocking. The
//! settings are `flock.rs`'s own; nothing here changes the sound.

use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Page, Preset, SlideSpec, HERO, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::Face;

// The setting indices of `flock.rs` (a test checks their names).
pub const ROOT: usize = 0;
pub const BIRDS: usize = 1;
pub const COHESION: usize = 2;
pub const GRAIN: usize = 3;
pub const LIFT: usize = 4;
pub const NAMES: [&str; 5] = ["Root", "Birds", "Cohesion", "Grain", "Lift"];

const N_: Bl = Bl::Normal;

pub const LIGHT: Pal = Pal { dark: false, bg: 0xf1ecf3, fg: 0x1b1620, dim: 0x716c74, hair: 0xcac5cd, acc: 0xb85a00, acc2: 0x0a7a98, card: 0xe0dbe2, card2: 0xd3ced5, chip: 0xe0dbe2, chip_t: 0x1b1620, on: 0xb85a00, on_t: 0xf1ecf3, mid: 0x9b969f, core: 0x1b1620 };
pub const DARK: Pal = Pal { dark: true, bg: 0x17131c, fg: 0xf0eaf4, dim: 0x99949e, hair: 0x3e3a43, acc: 0xf09a4a, acc2: 0x6ac8e0, card: 0x28242d, card2: 0x35313a, chip: 0x28242d, chip_t: 0xf0eaf4, on: 0xf09a4a, on_t: 0x17131c, mid: 0x6e6972, core: 0xf0eaf4 };

static PANELS: [Panel; 3] = [Panel { name: "HOME", width: W }, Panel { name: "VOICE", width: W }, Panel { name: "FLOCK", width: W }];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 2] = [
    Page { name: "VOICE", note: "Each bird sits on the note it sings: how high it flies is its pitch in a minor pentatonic over three octaves, left to right where it sits between the speakers. Routed notes move the bottom of the scale.", ctrls: &[ROOT, GRAIN, BIRDS], graph: g_voice },
    Page { name: "FLOCK", note: "Cohesion: a tight flock is a tone, a loose one a cloud. Lift: where in the square the flock likes to be. A held pad calls it there and lets it sing; L1 freezes it, a stick click scatters it.", ctrls: &[COHESION, LIFT, BIRDS], graph: g_flock },
];

macro_rules! pre {
    ($n:expr, [$(($c:expr, $v:expr)),* $(,)?]) => { Preset { name: $n, vals: &[$(($c, $v)),*] } };
}

// Birds 2..24: (n - 2) / 22.
static PRESETS: [Preset; 6] = [
    pre!("TIGHT", [(COHESION, 0.95), (LIFT, 0.5), (BIRDS, 10.0 / 22.0), (GRAIN, 0.5)]),
    pre!("CLOUD", [(COHESION, 0.1), (LIFT, 0.5), (BIRDS, 1.0), (GRAIN, 0.7)]),
    pre!("LOW", [(COHESION, 0.6), (LIFT, 0.1), (BIRDS, 14.0 / 22.0), (GRAIN, 0.6)]),
    pre!("HIGH", [(COHESION, 0.6), (LIFT, 0.9), (BIRDS, 14.0 / 22.0), (GRAIN, 0.2)]),
    pre!("FEW", [(COHESION, 0.5), (LIFT, 0.5), (BIRDS, 1.0 / 22.0), (GRAIN, 0.9)]),
    pre!("SWARM", [(COHESION, 0.35), (LIFT, 0.5), (BIRDS, 1.0), (GRAIN, 0.1)]),
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "flock",
    title: "FLOCK",
    sub: "MURMURATION",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero,
    pad: None,
    pad_box: HERO,
    macros: [COHESION, LIFT, BIRDS, GRAIN, ROOT],
    presets: &PRESETS,
    pages: &PAGES,
};

/// The square on HOME.
pub const SQUARE: Rect = Rect::new(24, 96, 166, 166);

fn lane(ctx: &Ctx, k: usize, i: usize) -> f32 {
    ctx.lanes.get(k).and_then(|l| l.get(i)).copied().unwrap_or(0.0)
}

/// The birds there are: (x, y, how loud it sings), x and y on 0..1, y down.
fn birds(ctx: &Ctx) -> Vec<(f32, f32, f32)> {
    let n = ctx.lanes.first().map(|l| l.len()).unwrap_or(0);
    (0..n).map(|i| (lane(ctx, 0, i).clamp(0.0, 1.0), lane(ctx, 1, i).clamp(0.0, 1.0), lane(ctx, 2, i).max(0.0))).collect()
}

/// The murmuration: a halftone over the square, dots swelling where the birds are thick.
fn halftone(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let bs = birds(ctx);
    let g = 14.0f32;
    let n = (r.w as f32 / g).floor().max(1.0) as usize;
    let cell = r.w as f32 / n as f32;
    for i in 0..n {
        for j in 0..n {
            let (cx, cy) = ((i as f32 + 0.5) / n as f32, (j as f32 + 0.5) / n as f32);
            let (mut d, mut sg) = (0.0f32, 0.0f32);
            for (x, y, s) in &bs {
                let q = (-((x - cx).powi(2) + (y - cy).powi(2)) / 0.006).exp();
                d += q;
                sg += q * s;
            }
            if d > 0.05 {
                let rad = (cell * 0.48).min(1.2 + d * 2.6);
                Pen::new(c).disc(r.x as f32 + cx * r.w as f32, r.y as f32 + cy * r.h as f32, rad, if sg > 0.25 { p.acc } else { p.fg }, 1.0, N_);
            }
        }
    }
}

fn hero(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let sq = SQUARE;
    Pen::new(c).rect(sq.x as f32, sq.y as f32, sq.w as f32, sq.h as f32, p.card, 1.0, N_);
    // the sixteen pitch lines the birds snap to, as ticks on both edges
    for i in 1..16 {
        let y = sq.y as f32 + i as f32 * sq.h as f32 / 16.0;
        Pen::new(c).rect(sq.x as f32, y, 5.0, 1.0, p.dim, 1.0, N_);
        Pen::new(c).rect((sq.x + sq.w) as f32 - 5.0, y, 5.0, 1.0, p.dim, 1.0, N_);
    }
    // the pads held, as the quarter of the square they call to
    let q = sq.w as f32 / 4.0;
    for k in 0..16 {
        if lane(ctx, 3, k) > 0.02 {
            let (x, y) = (sq.x as f32 + (k % 4) as f32 * q, sq.y as f32 + (k / 4) as f32 * q);
            let rr = Rect::new(x as i32 + 2, y as i32 + 2, q as i32 - 4, q as i32 - 4);
            let mut pen = Pen::new(c);
            pen.rect(rr.x as f32, rr.y as f32, rr.w as f32, 2.5, p.acc2, 1.0, N_);
            pen.rect(rr.x as f32, (rr.y + rr.h) as f32 - 2.5, rr.w as f32, 2.5, p.acc2, 1.0, N_);
            pen.rect(rr.x as f32, rr.y as f32, 2.5, rr.h as f32, p.acc2, 1.0, N_);
            pen.rect((rr.x + rr.w) as f32 - 2.5, rr.y as f32, 2.5, rr.h as f32, p.acc2, 1.0, N_);
        }
    }
    halftone(c, ctx, sq);
    // the state, the count and the scale, the sound
    let bx = sq.x + sq.w + 32;
    let heard = ctx.meter("Heard") > 0.5;
    let st = if ctx.meter("Frozen") > 0.5 { "FROZEN" } else if heard { "SINGING" } else { "FLYING" };
    txt(c, st, bx, r.y + 34, Face::C24, if heard { p.acc } else { p.fg }, -1, 0.1);
    let count = ctx.meter("Count").round().max(0.0) as usize;
    txt(c, &format!("{count} BIRDS   {} MINOR PENTATONIC", ctx.t(ROOT).to_uppercase()), bx, r.y + 58, Face::M14, p.dim, -1, 0.0);
    txt(c, &ctx.t(COHESION).to_uppercase(), bx, r.y + 100, Face::C24, p.fg, -1, 0.0);
    cap(c, ctx, "COHESION", bx, r.y + 118);
    txt(c, &ctx.t(LIFT).to_uppercase(), bx + 120, r.y + 100, Face::C24, p.fg, -1, 0.0);
    cap(c, ctx, "LIFT", bx + 120, r.y + 118);
    txt(c, &ctx.t(GRAIN).to_uppercase(), bx + 240, r.y + 100, Face::C24, p.fg, -1, 0.0);
    cap(c, ctx, "GRAIN", bx + 240, r.y + 118);
    let wave = Rect::new(bx + 360, r.y + 70, (r.x + r.w) - (bx + 360), 56);
    let mid = (wave.y + wave.h / 2) as f32;
    Pen::new(c).rect(wave.x as f32, mid, wave.w as f32, 1.0, p.hair, 1.0, N_);
    if ctx.trace.len() > 1 {
        let n = ctx.trace.len();
        let pts: Vec<(f32, f32)> = ctx.trace.iter().enumerate().map(|(i, v)| (wave.x as f32 + i as f32 / (n - 1) as f32 * wave.w as f32, mid - (v * 3.0).clamp(-1.0, 1.0) * wave.h as f32 * 0.45)).collect();
        Pen::new(c).polyline(&pts, 2.0, p.acc, 1.0);
    }
    cap(c, ctx, "PADS CALL THE FLOCK AND LET IT SING  \u{b7}  L1 FREEZE  \u{b7}  CLICK SCATTER", bx, r.y + r.h - 8);
}

fn g_voice(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let area = Rect::new(r.x, r.y + 4, r.w, r.h - 28);
    let rh = area.h as f32 / 16.0;
    for d in 0..16 {
        let y = area.y as f32 + (15 - d) as f32 * rh + rh / 2.0;
        Pen::new(c).rect(area.x as f32, y, area.w as f32, 1.0, if d % 5 == 0 { p.dim } else { p.hair }, 1.0, N_);
    }
    for (x, y, s) in birds(ctx) {
        let d = (((1.0 - y) * 16.0).floor() as usize).min(15);
        let (bx, by) = (area.x as f32 + x * area.w as f32, area.y as f32 + (15 - d) as f32 * rh + rh / 2.0);
        Pen::new(c).disc(bx, by, 2.5 + s.min(1.0) * 5.0, if s > 0.05 { p.acc } else { p.fg }, 1.0, N_);
        if s > 0.05 {
            Pen::new(c).ring(bx, by, 6.0 + s.min(1.0) * 8.0, 1.5, p.acc2, 1.0, N_);
        }
    }
    cap(c, ctx, "LEFT  \u{b7}  EACH BIRD ON ITS NOTE  \u{b7}  RIGHT", r.x, r.y + r.h - 4);
}

fn g_flock(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let s = (r.h - 28).min(r.w);
    let sq = Rect::new(r.x + (r.w - s) / 2, r.y + 2, s, s);
    Pen::new(c).rect(sq.x as f32, sq.y as f32, s as f32, s as f32, p.card, 1.0, N_);
    halftone(c, ctx, sq);
    cap(c, ctx, &format!("COHESION {}  \u{b7}  LIFT {}", ctx.t(COHESION), ctx.t(LIFT)), r.x, r.y + r.h - 4);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_indices_name_flocks_own_settings() {
        for (i, n) in NAMES.iter().enumerate() {
            assert_eq!(super::super::flock::control_name(i), *n, "control {i}");
        }
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        use crate::app::App;
        let mut app = super::super::flock::slide_test_app();
        let dir = std::env::temp_dir().join(format!("flock-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn App, &SPEC, &dir);
    }
}
