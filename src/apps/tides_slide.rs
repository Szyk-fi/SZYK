//! Tides' slide, the approved "Curves" look (rove-final-tides-30nov): HOME is the one ramp-and-fall shape that SLOPE,
//! SHAPE and SMOOTHNESS draw (from `Tides::model`), drawn four times, one row per output, with the run part of the
//! cycle lit and a dot where the output is now.
//! RATE, SHAPE and OUTPUTS hold the eight controls of `tides.rs`.

use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Page, Preset, SlideSpec, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::Face;

// The control indices of `tides.rs` (a test checks their names).
pub const FREQUENCY: usize = 0;
pub const SHAPE: usize = 1;
pub const SLOPE: usize = 2;
pub const SMOOTHNESS: usize = 3;
pub const SHIFT: usize = 4;
pub const RAMP: usize = 5;
pub const OUTPUTS: usize = 6;
pub const RANGE: usize = 7;
pub const NAMES: [&str; 8] = ["Frequency", "Shape", "Slope", "Smoothness", "Shift", "Ramp", "Outputs", "Range"];

const N_: Bl = Bl::Normal;

pub const LIGHT: Pal = Pal { dark: false, bg: 0xeceef3, fg: 0x131620, dim: 0x6e7179, hair: 0xc9cbd1, acc: 0x1b3ea7, acc2: 0x8f1e8f, card: 0xdddfe4, card2: 0xd0d2d8, chip: 0xd0d2d8, chip_t: 0x131620, on: 0x1b3ea7, on_t: 0xeceef3, mid: 0x95989f, core: 0x131620 };
pub const DARK: Pal = Pal { dark: true, bg: 0x0b0d13, fg: 0xf1f1f4, dim: 0x909196, hair: 0x303137, acc: 0x4572f7, acc2: 0xf042f0, card: 0x1b1d23, card2: 0x292b30, chip: 0x292b30, chip_t: 0xf1f1f4, on: 0x4572f7, on_t: 0x0b0d13, mid: 0x67686d, core: 0xf1f1f4 };

static PANELS: [Panel; 4] = [Panel { name: "HOME", width: W }, Panel { name: "RATE", width: W }, Panel { name: "SHAPE", width: W }, Panel { name: "OUTPUTS", width: W }];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 3] = [
    Page { name: "RATE", note: "How fast it goes round. The range sets the scale, from slow swells to audio, and the ramp says whether it loops or fires once.", ctrls: &[FREQUENCY, RANGE, RAMP], graph: g_rate },
    Page { name: "SHAPE", note: "One ramp and one fall. Slope moves the peak, shape bends both sides, smoothness rounds the corners.", ctrls: &[SLOPE, SHAPE, SMOOTHNESS], graph: g_shape },
    Page { name: "OUTPUTS", note: "Four outputs from the one shape. Shift spreads them apart in time, or in level, by the output mode.", ctrls: &[SHIFT, OUTPUTS], graph: g_outs },
];

macro_rules! pre {
    ($n:expr, [$(($c:expr, $v:expr)),* $(,)?]) => { Preset { name: $n, vals: &[$(($c, $v)),*] } };
}

// Switch positions are fractions of their steps: Ramp AD 0, Looping .5, AR 1; Range Slow 0, Medium .5, Audio 1.
static PRESETS: [Preset; 6] = [
    pre!("SLOW SWELL", [(RANGE, 0.0), (RAMP, 0.5), (FREQUENCY, 0.55), (SLOPE, 0.8), (SHAPE, 0.4), (SMOOTHNESS, 0.5), (SHIFT, 0.25)]),
    pre!("LOOP PAIR", [(RANGE, 0.5), (RAMP, 0.5), (OUTPUTS, 0.67), (FREQUENCY, 0.5), (SLOPE, 0.5), (SHAPE, 0.5), (SMOOTHNESS, 0.1), (SHIFT, 0.5)]),
    pre!("FAST WOBBLE", [(RANGE, 0.5), (RAMP, 0.5), (FREQUENCY, 0.7), (SLOPE, 0.3), (SHAPE, 0.7), (SMOOTHNESS, 0.6), (SHIFT, 0.15)]),
    pre!("AUDIO RATE", [(RANGE, 1.0), (RAMP, 0.5), (FREQUENCY, 0.5), (SLOPE, 0.5), (SMOOTHNESS, 0.3), (SHIFT, 0.3)]),
    pre!("ENVELOPE", [(RAMP, 0.0), (RANGE, 0.5), (FREQUENCY, 0.5), (SLOPE, 0.15), (SHAPE, 0.8), (SMOOTHNESS, 0.0), (SHIFT, 0.1)]),
    pre!("SYNC QUAD", [(RAMP, 0.5), (RANGE, 0.5), (OUTPUTS, 0.67), (FREQUENCY, 0.5), (SLOPE, 0.5), (SHAPE, 0.5), (SMOOTHNESS, 0.0), (SHIFT, 1.0)]),
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "tides",
    title: "TIDES",
    sub: "CURVES",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero: hero,
    pad: Some((SLOPE, SHAPE)),
    pad_box: crate::ui_kit::slide_kit::HERO,
    macros: [FREQUENCY, SLOPE, SHAPE, SMOOTHNESS, SHIFT],
    presets: &PRESETS,
    pages: &PAGES,
};

fn curve_pts(ctx: &Ctx, r: Rect, off: f32) -> Vec<(f32, f32)> {
    let n = ctx.curve.len();
    if n < 2 {
        return Vec::new();
    }
    // Shift moves a copy along the time axis (wrapping), so the outputs show their spread
    let o = (off * n as f32 * 0.5) as usize;
    (0..n).map(|i| {
        let y = ctx.curve[(i + n - o % n) % n].clamp(0.0, 1.0);
        (r.x as f32 + i as f32 / (n - 1) as f32 * r.w as f32, r.y as f32 + r.h as f32 - y * r.h as f32)
    }).collect()
}

/// The four output colours of the look: acc, acc2, then the look's third and fourth hues.
pub fn out_col(p: &Pal, k: usize) -> u32 {
    let (c3, d4) = if p.dark { (0xeaa23e, 0x5ff2b5) } else { (0x936525, 0x279b6b) };
    [p.acc, p.acc2, c3, d4][k % 4]
}

/// Where output `k` stands on one cycle of the shape (0..1): the point of the cycle whose height is the output's
/// level now, on the rising side while the output's history rises and on the falling side while it falls.
pub fn out_phase(ctx: &Ctx, k: usize) -> Option<f32> {
    let n = ctx.curve.len() / 2;
    if n < 2 {
        return None;
    }
    let v = ctx.meters.get(k).map(|m| m.1).unwrap_or(0.0).clamp(0.0, 1.0);
    let falling = ctx.lanes.get(k).map(|h| h.len() > 1 && h[h.len() - 1] < h[h.len() - 2]).unwrap_or(false);
    let peak = (0..n).max_by(|a, b| ctx.curve[*a].total_cmp(&ctx.curve[*b])).unwrap_or(0);
    let side: Vec<usize> = if falling { (peak..n).collect() } else { (0..=peak).collect() };
    side.into_iter().min_by(|a, b| (ctx.curve[*a] - v).abs().total_cmp(&(ctx.curve[*b] - v).abs())).map(|i| i as f32 / (n - 1) as f32)
}

/// The "Curves" look: the shape you have made drawn four times, one row per output. The part of the cycle the output
/// has run is lit in its colour, and the dot is where it is now, at its real level.
fn hero(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let n = ctx.curve.len() / 2;
    let rh = (r.h - 4) as f32 / 4.0;
    let ax = r.x as f32 + 60.0;
    let aw = (r.w - 60) as f32;
    for k in 0..4 {
        let yy = r.y as f32 + 2.0 + k as f32 * rh;
        let base = yy + rh - 5.0;
        let hh = rh - 10.0;
        let col = out_col(p, k);
        txt(c, &format!("OUT {}", k + 1), r.x, (base - 3.0) as i32, Face::M14, p.dim, -1, 0.0);
        Pen::new(c).line(ax, base, ax + aw, base, 1.2, p.hair, 1.0, N_);
        if n < 2 {
            continue;
        }
        let pts: Vec<(f32, f32)> = (0..n).map(|i| (ax + i as f32 / (n - 1) as f32 * aw, base - ctx.curve[i].clamp(0.0, 1.0) * hh)).collect();
        Pen::new(c).polyline(&pts, 3.0, p.hair, 1.0);
        if let Some(ph) = out_phase(ctx, k) {
            let upto = ((ph * (n - 1) as f32).round() as usize + 1).min(n);
            if upto > 1 {
                Pen::new(c).polyline(&pts[..upto], 3.2, col, 1.0);
            }
            let v = ctx.meters.get(k).map(|m| m.1).unwrap_or(0.0).clamp(0.0, 1.0);
            Pen::new(c).disc(ax + ph * aw, base - v * hh, 6.0, col, 1.0, N_);
        }
    }
    if ctx.running == Some(false) {
        txt(c, "STOPPED · F3 RUNS IT", r.x + r.w - 8, r.y + 14, Face::S14, p.acc2, 1, 0.8);
    }
}

fn g_rate(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    // the three ranges as three rows; the lit one is the current range
    let names = ["SLOW", "MEDIUM", "AUDIO"];
    let at = ctx.step(RANGE);
    for (i, n) in names.iter().enumerate() {
        let y = r.y + 10 + i as i32 * 34;
        let on = i == at;
        Pen::new(c).rect(r.x as f32, y as f32, r.w as f32, 28.0, if on { p.acc } else { p.chip }, 1.0, N_);
        txt(c, n, r.x + 10, y + 19, Face::S14, if on { p.on_t } else { p.chip_t }, -1, 1.0);
    }
    txt(c, &ctx.t(FREQUENCY).to_uppercase(), r.x, r.y + r.h - 24, Face::C24, p.fg, -1, 0.0);
    cap(c, ctx, &ctx.t(RAMP).to_uppercase(), r.x, r.y + r.h - 4);
}

fn g_shape(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let area = Rect::new(r.x, r.y + 8, r.w, r.h - 36);
    let pts = curve_pts(ctx, area, 0.0);
    if pts.len() > 1 {
        let mut fill = pts.clone();
        fill.push(((area.x + area.w) as f32, (area.y + area.h) as f32));
        fill.push((area.x as f32, (area.y + area.h) as f32));
        Pen::new(c).poly(&fill, p.acc, 0.22);
        Pen::new(c).polyline(&pts, 2.5, p.acc, 1.0);
    }
    cap(c, ctx, "TWO CYCLES", r.x, r.y + r.h - 4);
}

fn g_outs(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let shift = ctx.n(SHIFT);
    for k in 0..4 {
        let row = Rect::new(r.x, r.y + 4 + k as i32 * 34, r.w, 28);
        // each output's copy of the curve, spread by shift
        let pts = curve_pts(ctx, row, shift * k as f32 * 0.5);
        if pts.len() > 1 {
            Pen::new(c).polyline(&pts, 2.0, out_col(p, k), 1.0);
        }
    }
    cap(c, ctx, &ctx.t(OUTPUTS).to_uppercase(), r.x, r.y + r.h - 4);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_indices_name_tides_own_controls() {
        for (i, n) in NAMES.iter().enumerate() {
            assert_eq!(super::super::tides::control_name(i), *n, "control {i}");
        }
    }

    #[test]
    fn an_outputs_dot_sits_where_the_curve_meets_its_level() {
        let mut ctx = crate::ui_kit::slide_kit::Ctx { pal: LIGHT, label: vec![], text: vec![], norm: vec![], stepped: vec![], steps: vec![], meters: vec![], lanes: vec![], curve: vec![], trace: vec![], secs: 0.0, lit: 0, preset: 0, status: String::new(), running: None };
        assert_eq!(out_phase(&ctx, 0), None);
        // a triangle, two cycles of 11 points each, peak at the middle
        let cyc: Vec<f32> = (0..11).map(|i| 1.0 - ((i as f32 - 5.0) / 5.0).abs()).collect();
        ctx.curve = [cyc.clone(), cyc].concat();
        ctx.meters = vec![("OUT 1".into(), 0.4)];
        assert!((out_phase(&ctx, 0).unwrap() - 0.2).abs() < 1e-3, "rising side");
        ctx.lanes = vec![vec![0.6, 0.4]];
        assert!((out_phase(&ctx, 0).unwrap() - 0.8).abs() < 1e-3, "falling side");
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        use crate::app::App;
        let modbus = std::sync::Arc::new(crate::modbus::ModBus::new());
        let mut app = { let _ = &modbus; super::super::tides::slide_test_app() };
        let dir = std::env::temp_dir().join(format!("tides-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn App, &SPEC, &dir);
    }
}
