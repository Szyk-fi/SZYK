//! Monsoon's slide, the "Stänk" look: HOME is sixteen paving slabs, one per surface. Each fills with spots as the
//! drops land on it and dries when the rain stops, so you read where it falls hardest; the lightning rings the slabs.
//! Beside them, the weather in words and the barometer (what it did, what is coming). WEATHER, SOUND and GROOVE hold
//! the twelve settings of `monsoon.rs`; the preset chips are six of the twenty factory kits.

use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Page, Preset, SlideSpec, HERO, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::Face;

// The setting indices of `monsoon.rs` (a test checks their names).
pub const ROOT: usize = 0;
pub const WEATHER: usize = 1;
pub const CHANGE: usize = 2;
pub const WIND: usize = 3;
pub const LOCK: usize = 4;
pub const SPACE: usize = 5;
pub const TUNING: usize = 6;
pub const SURFACE: usize = 7;
pub const GROOVE: usize = 8;
pub const SWING: usize = 9;
pub const THUNDER: usize = 10;
pub const KIT: usize = 11;
pub const NAMES: [&str; 12] = ["Root", "Weather", "Change", "Wind", "Lock", "Space", "Tuning", "Surface", "Groove", "Swing", "Thunder", "Preset"];

const N_: Bl = Bl::Normal;

pub const LIGHT: Pal = Pal { dark: false, bg: 0xf1efe9, fg: 0x1f1e1c, dim: 0x73726e, hair: 0xcbc9c4, acc: 0x2a4b8d, acc2: 0xc23a14, card: 0xe0ded9, card2: 0xd4d2cc, chip: 0xdcdad4, chip_t: 0x1f1e1c, on: 0x2a4b8d, on_t: 0xf1efe9, mid: 0x92918d, core: 0x1f1e1c };
pub const DARK: Pal = Pal { dark: true, bg: 0x151514, fg: 0xf0eee8, dim: 0x989793, hair: 0x3c3c3a, acc: 0x7aa0e8, acc2: 0xff6a3c, card: 0x272625, card2: 0x343332, chip: 0x2b2b29, chip_t: 0xf0eee8, on: 0x7aa0e8, on_t: 0x151514, mid: 0x787773, core: 0xf0eee8 };

static PANELS: [Panel; 4] = [Panel { name: "HOME", width: W }, Panel { name: "WEATHER", width: W }, Panel { name: "SOUND", width: W }, Panel { name: "GROOVE", width: W }];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 3] = [
    Page { name: "WEATHER", note: "Weather is where it sits, mist to storm; Change how fast it moves by itself (0 holds it). Wind leans the rain, Lock tightens the drips, Space is the room.", ctrls: &[WEATHER, CHANGE, WIND, LOCK, SPACE], graph: g_baro },
    Page { name: "SOUND", note: "Root and Tuning give the chords the lightning moves through, Surface the material the drops strike, Thunder what follows the lightning.", ctrls: &[ROOT, TUNING, SURFACE, THUNDER], graph: g_slabs },
    Page { name: "GROOVE", note: "Groove lays drips on a grid that follows the tempo, Swing pushes its off steps. Preset loads one of the twenty kits.", ctrls: &[GROOVE, SWING, KIT], graph: g_groove },
];

macro_rules! pre {
    ($n:expr, $v:expr) => {
        Preset { name: $n, vals: &[(KIT, $v)] }
    };
}

// Six of the twenty factory kits (the Preset row, 0..19): choosing one loads the whole kit (`MonsoonApp::tick`).
static PRESETS: [Preset; 6] = [
    pre!("OPEN SKY", 0.0),
    pre!("SOFT MIST", 1.0 / 19.0),
    pre!("GLASS", 2.0 / 19.0),
    pre!("DRIP GROOVE", 8.0 / 19.0),
    pre!("METAL ROOF", 12.0 / 19.0),
    pre!("FAR STORM", 17.0 / 19.0),
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "monsoon",
    title: "MONSOON",
    sub: "STÄNK",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero: hero,
    pad: None,
    pad_box: HERO,
    macros: [WEATHER, CHANGE, WIND, SPACE, ROOT],
    presets: &PRESETS,
    pages: &PAGES,
};

// What the app hands over: lane 0 the wetness of the 16 slabs (0..1), lane 1 the rain's history, lane 2 the forecast,
// lane 3 the pads; meters Rain, Flash, Boom, Step, Run; `status` the chord.

fn lane(ctx: &Ctx, k: usize) -> Vec<f32> {
    ctx.lanes.get(k).cloned().unwrap_or_default()
}

fn weather_name(rain: f32) -> &'static str {
    match rain {
        r if r < 0.15 => "MIST",
        r if r < 0.4 => "DRIZZLE",
        r if r < 0.65 => "RAIN",
        r if r < 0.85 => "DOWNPOUR",
        _ => "STORM",
    }
}

/// The sixteen slabs in `r`, spotted as wet as each is; held pads ring their slab.
fn slabs(c: &mut Canvas, ctx: &Ctx, r: Rect, spot: f32) {
    let p = &ctx.pal;
    let (heat, pads) = (lane(ctx, 0), lane(ctx, 3));
    let (cw, ch) = (r.w as f32 / 4.0, r.h as f32 / 4.0);
    for i in 0..16 {
        let (x, y) = (r.x as f32 + (i % 4) as f32 * cw, r.y as f32 + (i / 4) as f32 * ch);
        Pen::new(c).rect(x + 2.0, y + 2.0, cw - 4.0, ch - 4.0, p.card, 1.0, N_);
        let n = (heat.get(i).copied().unwrap_or(0.0).clamp(0.0, 1.0) * 18.0).round() as usize;
        for k in 0..n {
            let sx = x + cw / 2.0 + (hs((i * 31 + k) as f32) - 0.5) * (cw - 16.0);
            let sy = y + ch / 2.0 + (hs((i * 17 + k * 3) as f32) - 0.5) * (ch - 10.0);
            let rad = spot * (0.6 + hs((k + i) as f32) * 0.9);
            Pen::new(c).disc(sx, sy, rad, if k + 1 == n { p.acc } else { p.fg }, 1.0, N_);
        }
        if pads.get(i).copied().unwrap_or(0.0) > 0.02 {
            Pen::new(c).rect(x + 2.0, y + 2.0, cw - 4.0, 2.0, p.acc2, 1.0, N_);
            Pen::new(c).rect(x + 2.0, y + ch - 4.0, cw - 4.0, 2.0, p.acc2, 1.0, N_);
        }
    }
    let (flash, boom) = (ctx.meter("Flash"), ctx.meter("Boom"));
    if flash > 0.15 || boom > 0.4 {
        let col = if flash > 0.15 { p.acc } else { p.acc2 };
        let mut pen = Pen::new(c);
        pen.rect(r.x as f32, r.y as f32, r.w as f32, 4.0, col, 1.0, N_);
        pen.rect(r.x as f32, (r.y + r.h) as f32 - 4.0, r.w as f32, 4.0, col, 1.0, N_);
        pen.rect(r.x as f32, r.y as f32, 4.0, r.h as f32, col, 1.0, N_);
        pen.rect((r.x + r.w) as f32 - 4.0, r.y as f32, 4.0, r.h as f32, col, 1.0, N_);
    }
}

/// The barometer: the history on the left three quarters, the forecast on the last quarter.
fn baro(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let (past, next) = (lane(ctx, 1), lane(ctx, 2));
    let split = r.x as f32 + r.w as f32 * 0.75;
    let y_of = |v: f32| (r.y + r.h) as f32 - v.clamp(0.0, 1.0) * r.h as f32;
    Pen::new(c).rect(r.x as f32, (r.y + r.h) as f32, r.w as f32, 1.0, p.hair, 1.0, N_);
    Pen::new(c).rect(split, r.y as f32, 1.0, r.h as f32, p.hair, 1.0, N_);
    if past.len() > 1 {
        let n = past.len();
        let pts: Vec<(f32, f32)> = past.iter().enumerate().map(|(i, v)| (split - (n - 1 - i) as f32 * (split - r.x as f32) / 119.0, y_of(*v))).collect();
        Pen::new(c).polyline(&pts, 2.0, p.fg, 1.0);
    }
    if next.len() > 1 {
        let n = next.len();
        let pts: Vec<(f32, f32)> = next.iter().enumerate().map(|(i, v)| (split + 3.0 + i as f32 * (r.w as f32 * 0.25 - 3.0) / (n - 1) as f32, y_of(*v))).collect();
        Pen::new(c).polyline(&pts, 2.0, p.acc, 0.8);
    }
}

fn hero(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    slabs(c, ctx, Rect::new(r.x, r.y + 4, 460, r.h - 8), 3.0);
    let x = r.x + 486;
    let run = ctx.running != Some(false);
    let word = if run { weather_name(ctx.meter("Rain")) } else { "STOPPED" };
    txt(c, word, x, r.y + 52, Face::C46, if run { p.fg } else { p.acc2 }, -1, 1.0);
    txt(c, &ctx.status, x, r.y + 84, Face::C24, p.acc, -1, 1.0);
    baro(c, ctx, Rect::new(x, r.y + 100, r.w - 494, 44));
    let say = if run { "BAROMETER \u{b7} 3 MIN BACK, 1 AHEAD" } else { "START LETS IT RAIN" };
    cap(c, ctx, say, x, r.y + r.h - 4);
}

fn g_baro(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    txt(c, weather_name(ctx.meter("Rain")), r.x, r.y + 22, Face::C24, p.fg, -1, 1.0);
    baro(c, ctx, Rect::new(r.x, r.y + 40, r.w, r.h - 64));
    cap(c, ctx, "BACK \u{b7} AHEAD", r.x, r.y + r.h - 2);
}

fn g_slabs(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    slabs(c, ctx, Rect::new(r.x, r.y + 30, r.w, r.h - 30), 2.0);
    txt(c, &ctx.status, r.x, r.y + 22, Face::C24, p.acc, -1, 1.0);
}

fn g_groove(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let step = ctx.meter("Step");
    txt(c, ctx.t(GROOVE), r.x, r.y + 22, Face::C24, p.fg, -1, 1.0);
    for i in 0..16 {
        let x = r.x as f32 + 6.0 + i as f32 * (r.w as f32 - 12.0) / 15.0;
        let y = r.y as f32 + r.h as f32 / 2.0 + if i % 2 == 1 { ctx.n(SWING) * 10.0 } else { 0.0 };
        let on = step >= 0.0 && step.round() as usize == i;
        Pen::new(c).disc(x, y, if on { 7.0 } else { 3.0 }, if on { p.acc2 } else { p.fg }, 1.0, N_);
    }
    txt(c, ctx.t(KIT), r.x, r.y + r.h - 4, Face::C16, p.dim, -1, 0.5);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;

    #[test]
    fn the_indices_name_monsoons_own_settings() {
        for (i, n) in NAMES.iter().enumerate() {
            assert_eq!(super::super::monsoon::control_name(i), *n, "control {i}");
        }
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        let mut app = super::super::monsoon::slide_test_app();
        let dir = std::env::temp_dir().join(format!("monsoon-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn App, &SPEC, &dir);
    }

    #[test]
    fn a_double_tap_on_a_macro_puts_it_back() {
        let mut app = super::super::monsoon::slide_test_app();
        app.set_slide_dir(std::env::temp_dir().join(format!("monsoon-slide-dt-{}", std::process::id())));
        let first = super::super::monsoon::control_text(WEATHER, &app);
        let x = crate::ui_kit::slide_kit::macro_x(0) as f32 + 30.0;
        let y = crate::ui_kit::slide_kit::MACRO_Y as f32 + 30.0;
        app.slint_pointer_wide(x, y, 0.0);
        app.slint_pointer_wide(x + 60.0, y, 0.0);
        app.slint_pointer_wide(-1.0, -1.0, 0.0);
        assert_ne!(super::super::monsoon::control_text(WEATHER, &app), first, "the drag moved it");
        for _ in 0..2 {
            app.slint_pointer_wide(x, y, 0.0);
            app.slint_pointer_wide(-1.0, -1.0, 0.0);
        }
        assert_eq!(super::super::monsoon::control_text(WEATHER, &app), first, "two taps put it back");
    }

    #[test]
    fn a_kit_chip_loads_the_kit() {
        let mut app = super::super::monsoon::slide_test_app();
        app.set_slide_dir(std::env::temp_dir().join(format!("monsoon-slide-kit-{}", std::process::id())));
        let r = crate::ui_kit::slide_kit::preset_rect(5);
        app.slint_pointer_wide((r.x + 10) as f32, 60.0, 0.0);
        app.slint_pointer_wide(-1.0, -1.0, 0.0);
        app.tick(&crate::app::Input::default());
        assert_eq!(super::super::monsoon::control_text(KIT, &app), "FAR STORM");
    }
}
