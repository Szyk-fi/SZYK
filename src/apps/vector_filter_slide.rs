//! Vector Filter's slide, the "Pad" look: HOME is the filter's own pad. Cutoff runs across it and resonance up it,
//! the puck is where the filter stands (its ring grows with drive) and the response curve the filter really has runs
//! over it. FILTER and MIX hold the settings, and the MIX page picks the source (without one nothing sounds).

use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Page, Preset, SlideSpec, HERO, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::Face;

// The controls of the play view (`vector_filter.rs`), then the source the menu picks.
pub const CUTOFF: usize = 0;
pub const RESONANCE: usize = 1;
pub const DRIVE: usize = 2;
pub const WET: usize = 3;
pub const MODE: usize = 4;
pub const ENABLED: usize = 5;
pub const SOURCE: usize = 6;
pub const NAMES: [&str; 7] = ["Cutoff", "Resonance", "Drive", "Wet", "Filter type", "Filter on", "Source"];

const N_: Bl = Bl::Normal;

pub const LIGHT: Pal = Pal { dark: false, bg: 0xeaf1f6, fg: 0x0a2233, dim: 0x587388, hair: 0xd0dde6, acc: 0x0b7a9a, acc2: 0xd2540a, card: 0xdde8ef, card2: 0xcbdae4, chip: 0xd5e2eb, chip_t: 0x0a2233, on: 0x0b7a9a, on_t: 0xeaf1f6, mid: 0x6b8da1, core: 0x0a2233 };
pub const DARK: Pal = Pal { dark: true, bg: 0x03101a, fg: 0xdff3fb, dim: 0x7fa3b6, hair: 0x0e2a3b, acc: 0x37d4ff, acc2: 0xff9340, card: 0x08202e, card2: 0x0e2a3b, chip: 0x0a2432, chip_t: 0xc9e6f2, on: 0x37d4ff, on_t: 0x03101a, mid: 0x4f7c93, core: 0xdff3fb };

static PANELS: [Panel; 3] = [Panel { name: "HOME", width: W }, Panel { name: "FILTER", width: W }, Panel { name: "MIX", width: W }];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 2] = [
    Page { name: "FILTER", note: "Where the filter stands: the cutoff it opens at, the resonance that rings there and the drive that pushes into it.", ctrls: &[CUTOFF, RESONANCE, DRIVE], graph: g_filter },
    Page { name: "MIX", note: "What comes in and what goes out. The source is what the filter listens to; wet blends it with the dry sound, and the type picks low, band or high pass.", ctrls: &[WET, MODE, ENABLED, SOURCE], graph: g_mix },
];

macro_rules! pre {
    ($n:expr, [$(($c:expr, $v:expr)),* $(,)?]) => { Preset { name: $n, vals: &[$(($c, $v)),*] } };
}

static PRESETS: [Preset; 6] = [
    pre!("OPEN", [(CUTOFF, 0.9), (RESONANCE, 0.1), (DRIVE, 0.1), (MODE, 0.0), (WET, 1.0)]),
    pre!("DARK", [(CUTOFF, 0.25), (RESONANCE, 0.2), (DRIVE, 0.1), (MODE, 0.0), (WET, 1.0)]),
    pre!("SQUEAL", [(CUTOFF, 0.55), (RESONANCE, 0.9), (DRIVE, 0.5), (MODE, 0.0), (WET, 1.0)]),
    pre!("BAND", [(CUTOFF, 0.5), (RESONANCE, 0.5), (DRIVE, 0.2), (MODE, 0.5), (WET, 1.0)]),
    pre!("THIN", [(CUTOFF, 0.7), (RESONANCE, 0.3), (DRIVE, 0.1), (MODE, 1.0), (WET, 1.0)]),
    pre!("DIRTY", [(CUTOFF, 0.45), (RESONANCE, 0.4), (DRIVE, 0.85), (MODE, 0.0), (WET, 0.8)]),
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "vector_filter",
    title: "VECTOR FILTER",
    sub: "PAD",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero: hero,
    pad: Some((CUTOFF, RESONANCE)),
    pad_box: HERO,
    macros: [CUTOFF, RESONANCE, DRIVE, WET, MODE],
    presets: &PRESETS,
    pages: &PAGES,
};

/// The sources, as `Live::meters` carries them: name and 1.0 for the one in use.
fn sources(ctx: &Ctx) -> &[(String, f32)] {
    &ctx.meters
}

fn curve_pts(ctx: &Ctx, r: Rect) -> Vec<(f32, f32)> {
    let n = ctx.curve.len();
    if n < 2 {
        return Vec::new();
    }
    (0..n).map(|i| (r.x as f32 + i as f32 / (n - 1) as f32 * r.w as f32, (r.y + r.h) as f32 - ctx.curve[i].clamp(0.0, 1.0) * r.h as f32)).collect()
}

fn draw_curve(c: &mut Canvas, ctx: &Ctx, r: Rect, t: f32) {
    let p = &ctx.pal;
    let pts = curve_pts(ctx, r);
    if pts.len() > 1 {
        let mut fill = pts.clone();
        fill.push(((r.x + r.w) as f32, (r.y + r.h) as f32));
        fill.push((r.x as f32, (r.y + r.h) as f32));
        Pen::new(c).poly(&fill, p.acc, 0.2);
        Pen::new(c).polyline(&pts, t, p.acc, 1.0);
    }
}

fn hero(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    grid(c, ctx, r, 12, 4);
    draw_curve(c, ctx, r, 3.0);
    // the puck: cutoff across, resonance up, its ring as wide as the drive
    let (x, y) = (r.x as f32 + ctx.n(CUTOFF) * r.w as f32, (r.y + r.h) as f32 - ctx.n(RESONANCE) * r.h as f32);
    Pen::new(c).line(x, r.y as f32, x, (r.y + r.h) as f32, 1.0, p.acc2, 0.5, N_);
    Pen::new(c).line(r.x as f32, y, (r.x + r.w) as f32, y, 1.0, p.acc2, 0.5, N_);
    Pen::new(c).ring(x, y, 10.0 + ctx.n(DRIVE) * 16.0, 2.0, p.acc2, 1.0, N_);
    Pen::new(c).disc(x, y, 7.0, p.acc2, 1.0, N_);
    txt(c, &format!("{} \u{b7} Q {}", ctx.t(CUTOFF).to_uppercase(), ctx.t(RESONANCE).to_uppercase()), r.x + 8, r.y + 16, Face::M14, p.dim, -1, 0.0);
    let src = sources(ctx).iter().find(|s| s.1 > 0.5).map(|s| s.0.to_uppercase());
    match src {
        Some(s) => {
            txt(c, &format!("{} \u{b7} {}", s, ctx.t(MODE).to_uppercase()), r.x + r.w - 8, r.y + 16, Face::M14, p.dim, 1, 0.0);
        }
        None => {
            txt(c, "NO SOURCE \u{b7} PICK ONE ON MIX", r.x + r.w - 8, r.y + 16, Face::S14, p.acc2, 1, 0.6);
        }
    }
    if ctx.t(ENABLED) == "bypassed" {
        txt(c, "BYPASSED", r.x + r.w / 2, r.y + r.h / 2, Face::C24, p.acc2, 0, 1.0);
    }
}

fn g_filter(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let area = Rect::new(r.x, r.y + 8, r.w, r.h - 36);
    grid(c, ctx, area, 8, 4);
    draw_curve(c, ctx, area, 2.5);
    cap(c, ctx, &format!("{} \u{b7} {}", ctx.t(CUTOFF), ctx.t(DRIVE)), r.x, r.y + r.h - 4);
}

fn g_mix(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    // the sources the menu would offer; the one in use lit (a long list shows the first six)
    let list = sources(ctx);
    if list.is_empty() {
        txt(c, "NO OTHER APP MAKES SOUND YET", r.x, r.y + 24, Face::S14, p.dim, -1, 0.5);
    }
    for (i, (name, on)) in list.iter().take(6).enumerate() {
        let y = r.y + 4 + i as i32 * 28;
        let lit = *on > 0.5;
        Pen::new(c).rect(r.x as f32, y as f32, r.w as f32, 24.0, if lit { p.acc } else { p.chip }, 1.0, N_);
        txt(c, &name.to_uppercase(), r.x + 8, y + 17, Face::S14, if lit { p.on_t } else { p.chip_t }, -1, 0.6);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_indices_name_the_filters_own_controls() {
        use crate::app::play_kit::PlayHost;
        let mut app = super::super::vector_filter::slide_test_app();
        super::super::vector_filter::slide_with(&mut app, |h| {
            for (i, n) in NAMES.iter().enumerate() {
                assert_eq!(h.kit_label(i), *n, "control {i}");
            }
        });
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        use crate::app::App;
        let mut app = super::super::vector_filter::slide_test_app();
        let dir = std::env::temp_dir().join(format!("vf-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn App, &SPEC, &dir);
    }
}
