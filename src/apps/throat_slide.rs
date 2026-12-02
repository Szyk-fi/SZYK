//! Throat's slide, the "Rörledning" look (a ventilation duct seen from the side): HOME is the tube itself, its two
//! walls closing in where a pad squeezes and opening again to the lips, the glottis a mark on the left and the
//! sound a ring at the lips. TUBE shows the sixteen widths as columns; VOICE the sound at the lips. The settings
//! are `throat.rs`'s own; nothing here changes the sound.

use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Page, Preset, SlideSpec, HERO, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::Face;

// The setting indices of `throat.rs` (a test checks their names).
pub const ROOT: usize = 0;
pub const TENSION: usize = 1;
pub const BREATH: usize = 2;
pub const VIBRATO: usize = 3;
pub const NAMES: [&str; 4] = ["Root", "Tension", "Breath", "Vibrato"];

const N_: Bl = Bl::Normal;

pub const LIGHT: Pal = Pal { dark: false, bg: 0xf1eee7, fg: 0x1c1a16, dim: 0x716f6a, hair: 0xcbc8c1, acc: 0x2f6b55, acc2: 0xb0401c, card: 0xe0ddd6, card2: 0xd3d0ca, chip: 0xe0ddd6, chip_t: 0x1c1a16, on: 0x2f6b55, on_t: 0xf1eee7, mid: 0x9c9993, core: 0x1c1a16 };
pub const DARK: Pal = Pal { dark: true, bg: 0x14120f, fg: 0xefe9dd, dim: 0x97938b, hair: 0x3b3934, acc: 0x6ad0a4, acc2: 0xff8a5a, card: 0x26231f, card2: 0x33302c, chip: 0x26231f, chip_t: 0xefe9dd, on: 0x6ad0a4, on_t: 0x14120f, mid: 0x6c6861, core: 0xefe9dd };

static PANELS: [Panel; 3] = [Panel { name: "PLAY", width: W }, Panel { name: "TUBE", width: W }, Panel { name: "VOICE", width: W }];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 2] = [
    Page { name: "TUBE", note: "Sixteen places along the tube, glottis to lips. A pad narrows the tube there; a tight squeeze hisses, a full one stops the sound. L1 holds the shape, a stick click lets it go.", ctrls: &[TENSION, BREATH], graph: g_tube },
    Page { name: "VOICE", note: "Root is the pitch a touch voices; routed notes play their own. Tension runs from pressed to breathy-loose, Breath adds noise to the pulse, Vibrato wobbles it.", ctrls: &[ROOT, TENSION, BREATH, VIBRATO], graph: g_voice },
];

macro_rules! pre {
    ($n:expr, [$(($c:expr, $v:expr)),* $(,)?]) => { Preset { name: $n, vals: &[$(($c, $v)),*] } };
}

// Root 24..72 (45 = 0.4375); the rest 0..100 %.
static PRESETS: [Preset; 5] = [
    pre!("THROAT", [(ROOT, 0.4375), (TENSION, 0.60), (BREATH, 0.20), (VIBRATO, 0.30)]),
    pre!("PRESSED", [(TENSION, 0.92), (BREATH, 0.06), (VIBRATO, 0.18)]),
    pre!("BREATHY", [(TENSION, 0.18), (BREATH, 0.70), (VIBRATO, 0.24)]),
    pre!("CHANT", [(ROOT, 0.25), (TENSION, 0.70), (BREATH, 0.10), (VIBRATO, 0.04)]),
    pre!("WOBBLE", [(TENSION, 0.50), (BREATH, 0.30), (VIBRATO, 0.90)]),
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "throat",
    title: "THROAT",
    sub: "R\u{d6}RLEDNING",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero,
    pad: None,
    pad_box: HERO,
    macros: [TENSION, BREATH, ROOT, VIBRATO, TENSION],
    presets: &PRESETS,
    pages: &PAGES,
};

/// The tube's width at pad `i` (0..1), as the audio thread reports it.
fn width(ctx: &Ctx, i: usize) -> f32 {
    ctx.lanes.first().and_then(|l| l.get(i)).copied().unwrap_or(1.0).clamp(0.0, 1.0)
}

fn pad(ctx: &Ctx, i: usize) -> f32 {
    ctx.lanes.get(2).and_then(|l| l.get(i)).copied().unwrap_or(0.0)
}

/// The duct box on HOME.
pub const DUCT: Rect = Rect::new(36, 96, 520, 166);

fn hero(c: &mut Canvas, ctx: &Ctx, _r: Rect) {
    let p = &ctx.pal;
    let d = DUCT;
    let cy = d.y as f32 + d.h as f32 / 2.0;
    let xs = |i: usize| d.x as f32 + 14.0 + i as f32 * (d.w as f32 - 28.0) / 15.0;
    let wall = |i: usize, k: f32| cy + k * (8.0 + width(ctx, i) * 60.0);
    // the centre line, the pressure wave riding on it, the two walls
    Pen::new(c).line(d.x as f32 + 10.0, cy, (d.x + d.w) as f32 - 10.0, cy, 1.0, p.hair, 1.0, N_);
    if let Some(wave) = ctx.lanes.get(1).filter(|w| w.len() > 1) {
        let top = wave.iter().fold(0.05f32, |m, v| m.max(v.abs()));
        let n = wave.len();
        let pts: Vec<(f32, f32)> = wave.iter().enumerate().map(|(i, v)| (xs(0) + i as f32 / (n - 1) as f32 * (xs(15) - xs(0)), cy - v / top * 6.0)).collect();
        Pen::new(c).polyline(&pts, 1.5, p.acc2, 0.6);
    }
    for k in [-1.0f32, 1.0] {
        let pts: Vec<(f32, f32)> = (0..16).map(|i| (xs(i), wall(i, k))).collect();
        Pen::new(c).polyline(&pts, 3.0, p.fg, 1.0);
    }
    // where the pads are, and which are squeezing
    for i in 0..16 {
        let on = pad(ctx, i) > 0.02;
        Pen::new(c).rect(xs(i) - 1.0, cy + 76.0, 2.0, if on { 8.0 } else { 4.0 }, if on { p.acc } else { p.hair }, 1.0, N_);
    }
    // the glottis on the left, the sound at the lips on the right
    Pen::new(c).rect(d.x as f32 + 10.0, cy - 8.0, 4.0, 16.0, p.acc, 1.0, N_);
    let lv = ctx.meter("Level").clamp(0.0, 1.0);
    if ctx.meter("Voiced") > 0.5 {
        Pen::new(c).ring((d.x + d.w) as f32 - 10.0, cy, 6.0 + lv * 40.0, 2.0, p.acc, 1.0, N_);
    }
    // the readings
    let rx = d.x + d.w + 24;
    txt(c, &ctx.t(TENSION).to_uppercase(), rx, d.y + 34, Face::C24, p.fg, -1, 0.0);
    cap(c, ctx, "TENSION", rx, d.y + 54);
    txt(c, &ctx.t(BREATH).to_uppercase(), rx + 100, d.y + 34, Face::C24, p.fg, -1, 0.0);
    cap(c, ctx, "BREATH", rx + 100, d.y + 54);
    txt(c, &ctx.t(ROOT).to_uppercase(), rx, d.y + 96, Face::C24, p.fg, -1, 0.0);
    cap(c, ctx, "ROOT", rx, d.y + 116);
    let state = if ctx.meter("Held") > 0.5 { "SHAPE HELD" } else if ctx.meter("Voiced") > 0.5 { "VOICED" } else { "SILENT" };
    txt(c, state, rx, d.y + 152, Face::S14, if ctx.meter("Voiced") > 0.5 { p.acc } else { p.dim }, -1, 0.5);
}

fn g_tube(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let base = (r.y + r.h - 34) as f32;
    let cw = r.w as f32 / 16.0;
    for i in 0..16 {
        let h = 4.0 + width(ctx, i) * (r.h as f32 - 50.0);
        let x = r.x as f32 + i as f32 * cw;
        Pen::new(c).rect(x + 1.5, base - h, cw - 3.0, h, if pad(ctx, i) > 0.02 { p.acc } else { p.fg }, 1.0, N_);
    }
    Pen::new(c).rect(r.x as f32, base, r.w as f32, 1.0, p.hair, 1.0, N_);
    cap(c, ctx, "GLOTTIS  \u{b7}  WIDTHS  \u{b7}  LIPS", r.x, r.y + r.h - 4);
}

fn g_voice(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let area = Rect::new(r.x, r.y + 30, r.w, r.h - 64);
    let mid = (area.y + area.h / 2) as f32;
    Pen::new(c).rect(area.x as f32, mid, area.w as f32, 1.0, p.hair, 1.0, N_);
    if ctx.trace.len() > 1 {
        let n = ctx.trace.len();
        let top = ctx.trace.iter().fold(0.05f32, |m, v| m.max(v.abs()));
        let pts: Vec<(f32, f32)> = ctx.trace.iter().enumerate().map(|(i, v)| (area.x as f32 + i as f32 / (n - 1) as f32 * area.w as f32, mid - v / top * area.h as f32 * 0.45)).collect();
        Pen::new(c).polyline(&pts, 2.0, p.acc, 1.0);
    }
    txt(c, &ctx.t(ROOT).to_uppercase(), r.x + r.w, r.y + 20, Face::C24, p.fg, 1, 0.0);
    cap(c, ctx, "AT THE LIPS", r.x, r.y + r.h - 4);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_indices_name_throats_own_settings() {
        for (i, n) in NAMES.iter().enumerate() {
            assert_eq!(super::super::throat::control_name(i), *n, "control {i}");
        }
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        use crate::app::App;
        let mut app = super::super::throat::slide_test_app();
        let dir = std::env::temp_dir().join(format!("throat-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn App, &SPEC, &dir);
    }

    #[test]
    fn the_walls_follow_the_widths() {
        let mk = |w: f32| Ctx {
            pal: LIGHT,
            label: NAMES.iter().map(|s| s.to_string()).collect(),
            text: vec!["A2".into(), "60%".into(), "20%".into(), "30%".into()],
            norm: vec![0.4, 0.6, 0.2, 0.3],
            stepped: vec![false; 4],
            steps: vec![0; 4],
            meters: vec![],
            lanes: vec![vec![w; 16]],
            curve: vec![],
            trace: vec![],
            secs: 0.0,
            lit: 0,
            preset: 0,
            status: String::new(),
            running: None,
        };
        let mut a = Canvas::new(W as usize, 432);
        let mut b = Canvas::new(W as usize, 432);
        hero(&mut a, &mk(1.0), HERO);
        hero(&mut b, &mk(0.1), HERO);
        assert!(a.px != b.px, "a squeezed tube draws differently");
    }
}
