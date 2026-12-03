//! Gearbox's slide, the "Gears" look: HOME is the eight gears of the box turning, each as big as it has teeth, a
//! tooth that hits standing proud, the engaged ones filled and the braked one crossed. MOTOR and ROOM hold the five
//! settings of `gearbox.rs`.

use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Page, Preset, SlideSpec, HERO, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::Face;
use std::f32::consts::TAU;

// The setting indices of `gearbox.rs` (a test checks their names).
pub const ROOT: usize = 0;
pub const MOTOR: usize = 1;
pub const SLIP: usize = 2;
pub const WEAR: usize = 3;
pub const SPACE: usize = 4;
pub const GEAR: usize = 5;
pub const IN: usize = 6;
pub const BRAKE: usize = 7;
pub const CUT: usize = 8;
pub const NAMES: [&str; 9] = ["Root", "Motor", "Slip", "Wear", "Space", "Gear", "In train", "Brake", "Cut new"];
pub const GEARS: [&str; 8] = ["KICK", "SNARE", "HAT", "OPEN", "TOM", "CLAVE", "BASS", "BELL"];

const N_: Bl = Bl::Normal;

pub const LIGHT: Pal = Pal { dark: false, bg: 0xf3efe6, fg: 0x2a1e0a, dim: 0x7a6a4c, hair: 0xe0d8c4, acc: 0x9a6a00, acc2: 0xc2410c, card: 0xe9e3d3, card2: 0xdcd4bd, chip: 0xe3dcc8, chip_t: 0x2a1e0a, on: 0x9a6a00, on_t: 0xf3efe6, mid: 0x9c8a62, core: 0x2a1e0a };
pub const DARK: Pal = Pal { dark: true, bg: 0x120c04, fg: 0xf6ecd6, dim: 0xa8987a, hair: 0x2c2210, acc: 0xf5b81c, acc2: 0xff7a3d, card: 0x1c1409, card2: 0x2c2210, chip: 0x241b0c, chip_t: 0xeadfc4, on: 0xf5b81c, on_t: 0x120c04, mid: 0x8a7a58, core: 0xf6ecd6 };

static PANELS: [Panel; 4] = [Panel { name: "HOME", width: W }, Panel { name: "MOTOR", width: W }, Panel { name: "GEAR", width: W }, Panel { name: "ROOM", width: W }];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 3] = [
    Page { name: "MOTOR", note: "The motor turns every gear a tooth a tick. Slip lets a gear skip a tooth now and then, and wear rounds the teeth so the groove drifts.", ctrls: &[MOTOR, SLIP, WEAR], graph: g_train },
    Page { name: "GEAR", note: "Pick a gear, then put it in or out of the train, hold its brake, or cut it new: fresh teeth, a fresh turn.", ctrls: &[GEAR, IN, BRAKE, CUT], graph: g_gear },
    Page { name: "ROOM", note: "Root is the pitch the gears are tuned from. Space is the room the strikes ring in.", ctrls: &[ROOT, SPACE], graph: g_room },
];

macro_rules! pre {
    ($n:expr, [$(($c:expr, $v:expr)),* $(,)?]) => { Preset { name: $n, vals: &[$(($c, $v)),*] } };
}

// Root 24..60 (36 is .333), the rest are percents.
static PRESETS: [Preset; 6] = [
    pre!("STEADY", [(ROOT, 0.333), (MOTOR, 0.5), (SLIP, 0.0), (WEAR, 0.0), (SPACE, 0.2)]),
    pre!("DRIFT", [(ROOT, 0.333), (MOTOR, 0.5), (SLIP, 0.35), (WEAR, 0.5), (SPACE, 0.3)]),
    pre!("WORN", [(ROOT, 0.30), (MOTOR, 0.45), (SLIP, 0.30), (WEAR, 0.9), (SPACE, 0.4)]),
    pre!("SLOW TURN", [(ROOT, 0.25), (MOTOR, 0.22), (SLIP, 0.10), (WEAR, 0.2), (SPACE, 0.5)]),
    pre!("RUN HOT", [(ROOT, 0.40), (MOTOR, 0.85), (SLIP, 0.15), (WEAR, 0.3), (SPACE, 0.2)]),
    pre!("ROOMY", [(ROOT, 0.333), (MOTOR, 0.5), (SLIP, 0.1), (WEAR, 0.2), (SPACE, 0.9)]),
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "gearbox",
    title: "GEARBOX",
    sub: "GEARS",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero: hero,
    pad: None,
    pad_box: HERO,
    macros: [MOTOR, SLIP, WEAR, SPACE, ROOT],
    presets: &PRESETS,
    pages: &PAGES,
};

/// What the audio thread says of gear `g`: teeth, where it stands, engaged, braked, how lately it hit, which teeth hit.
struct Gear {
    teeth: usize,
    at: f32,
    engaged: bool,
    braked: bool,
    flash: f32,
    mask: u32,
}

fn gear(ctx: &Ctx, g: usize) -> Gear {
    let f = ctx.lanes.get(g).cloned().unwrap_or_default();
    let get = |i: usize| f.get(i).copied().unwrap_or(0.0);
    Gear { teeth: (get(0) as usize).clamp(3, 32), at: get(1), engaged: get(2) > 0.5, braked: get(3) > 0.5, flash: get(4), mask: get(5) as u32 | (get(6) as u32) << 16 }
}

fn rim(gr: &Gear, cx: f32, cy: f32, r: f32) -> Vec<(f32, f32)> {
    (0..=gr.teeth * 4)
        .map(|k| {
            let tooth = (k / 4) % gr.teeth;
            let tall = gr.mask >> tooth & 1 == 1 && (k % 4 == 1 || k % 4 == 2);
            let a = ((k as f32 / 4.0 - 0.375 - gr.at) / gr.teeth as f32 - 0.25) * TAU;
            let rr = if tall { r + 5.0 } else { r };
            (cx + rr * a.cos(), cy + rr * a.sin())
        })
        .collect()
}

fn draw_gear(c: &mut Canvas, ctx: &Ctx, g: usize, cx: f32, cy: f32, scale: f32) {
    let p = &ctx.pal;
    let gr = gear(ctx, g);
    let r = (12.0 + gr.teeth as f32 * 0.85) * scale;
    let pts = rim(&gr, cx, cy, r);
    let col = if gr.flash > 0.3 { p.acc2 } else { p.acc };
    if gr.engaged {
        Pen::new(c).poly(&pts, col, 0.28);
        Pen::new(c).polyline(&pts, 2.2, col, 1.0);
        Pen::new(c).disc(cx, cy, 4.0, col, 1.0, N_);
        // the pawl above it
        Pen::new(c).poly(&[(cx, cy - r - 4.0), (cx - 4.0, cy - r - 11.0), (cx + 4.0, cy - r - 11.0)], col, 1.0);
    } else {
        Pen::new(c).polyline(&pts, 1.5, p.mid, 0.9);
        Pen::new(c).disc(cx, cy, 3.0, p.mid, 0.9, N_);
    }
    if gr.braked {
        Pen::new(c).line(cx - 7.0, cy - 7.0, cx + 7.0, cy + 7.0, 2.0, p.acc2, 1.0, N_);
        Pen::new(c).line(cx - 7.0, cy + 7.0, cx + 7.0, cy - 7.0, 2.0, p.acc2, 1.0, N_);
    }
    if gr.flash > 0.05 {
        Pen::new(c).ring(cx, cy, r + 6.0 + 8.0 * gr.flash, 2.0, p.acc2, gr.flash, N_);
    }
}

fn hero(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    for g in 0..8 {
        let cx = r.x as f32 + 47.0 + g as f32 * 94.0;
        let cy = r.y as f32 + 78.0;
        draw_gear(c, ctx, g, cx, cy, 1.0);
        if g == selected(ctx) {
            Pen::new(c).rect(cx - 45.0, r.y as f32 + 4.0, 90.0, 2.0, ctx.pal.acc2, 1.0, N_);
        }
        let gr = gear(ctx, g);
        txt(c, &format!("{} {}", GEARS[g], gr.teeth), cx as i32, r.y + r.h - 6, Face::M14, if gr.engaged { p.fg } else { p.dim }, 0, 0.0);
    }
    let train = (0..8).filter(|g| gear(ctx, *g).engaged).count();
    cap(c, ctx, &format!("{train} IN THE TRAIN"), r.x + 8, r.y + 14);
    if ctx.running == Some(false) {
        txt(c, "STOPPED \u{b7} START RUNS THE MOTOR", r.x + r.w - 8, r.y + 14, Face::S14, p.acc2, 1, 0.8);
    }
}

fn g_train(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    // the beat map: every gear's teeth in a row, a lit dot where the tooth hits
    let rh = (r.h - 8) as f32 / 8.0;
    for g in 0..8 {
        let gr = gear(ctx, g);
        let y = r.y as f32 + 6.0 + g as f32 * rh;
        txt(c, GEARS[g], r.x, (y + rh - 3.0) as i32, Face::M14, if gr.engaged { p.fg } else { p.dim }, -1, 0.0);
        for t in 0..gr.teeth {
            let on = gr.mask >> t & 1 == 1;
            Pen::new(c).disc(r.x as f32 + 62.0 + t as f32 * 4.5, y + rh / 2.0, if on { 2.0 } else { 1.0 }, if on { p.acc } else { p.mid }, if gr.engaged { 1.0 } else { 0.5 }, N_);
        }
    }
}

fn g_gear(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let g = selected(ctx);
    let gr = gear(ctx, g);
    draw_gear(c, ctx, g, (r.x + 70) as f32, (r.y + r.h / 2) as f32, 1.3);
    txt(c, &format!("{} \u{b7} {} TEETH", GEARS[g], gr.teeth), r.x + 160, r.y + 40, Face::M14, p.fg, -1, 0.0);
    txt(c, if gr.engaged { "IN THE TRAIN" } else { "OUT OF THE TRAIN" }, r.x + 160, r.y + 70, Face::S14, if gr.engaged { p.acc } else { p.dim }, -1, 0.0);
    txt(c, if gr.braked { "BRAKED" } else { "FREE" }, r.x + 160, r.y + 96, Face::S14, if gr.braked { p.acc2 } else { p.dim }, -1, 0.0);
}

/// The gear the GEAR page has picked.
fn selected(ctx: &Ctx) -> usize {
    (ctx.norm.get(GEAR).copied().unwrap_or(0.0) * 7.0).round().clamp(0.0, 7.0) as usize
}

fn g_room(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let area = Rect::new(r.x, r.y + 10, r.w, r.h - 44);
    Pen::new(c).rect(area.x as f32, area.y as f32, area.w as f32, area.h as f32, p.card, 1.0, N_);
    if ctx.trace.len() > 1 {
        let n = ctx.trace.len();
        let pts: Vec<(f32, f32)> = ctx.trace.iter().enumerate().map(|(i, v)| (area.x as f32 + i as f32 / (n - 1) as f32 * area.w as f32, area.y as f32 + area.h as f32 * 0.5 - v.clamp(-1.0, 1.0) * area.h as f32 * 0.45)).collect();
        Pen::new(c).polyline(&pts, 2.0, p.acc, 1.0);
    }
    cap(c, ctx, &format!("OUT \u{b7} ROOM {}", ctx.t(SPACE)), r.x, r.y + r.h - 4);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_indices_name_gearboxs_own_settings() {
        for (i, n) in NAMES.iter().enumerate() {
            assert_eq!(super::super::gearbox::control_name(i), *n, "control {i}");
        }
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        use crate::app::App;
        let mut app = super::super::gearbox::slide_test_app();
        let dir = std::env::temp_dir().join(format!("gearbox-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn App, &SPEC, &dir);
    }
}
