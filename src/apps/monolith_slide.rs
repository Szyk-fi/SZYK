//! Monolith's slide, the "Slab" look: HOME is a black slab on a horizon that grows as the cycle climbs, the drum
//! pattern along the bottom with the step now playing lit, and shock rings that spread from its foot when the blast
//! lands. ARC holds the build (length, riser, tension, chords), DRUMS the pattern and the boom, VOICES the brass,
//! strings and drone. The settings are those of `monolith.rs`.

use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Page, Preset, SlideSpec, HERO, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::Face;

// The setting indices of `monolith.rs` (a test checks their names).
pub const ROOT: usize = 0;
pub const CHORDS: usize = 1;
pub const RISE: usize = 2;
pub const DRONE: usize = 3;
pub const STRINGS: usize = 4;
pub const BRASS: usize = 5;
pub const BOOM: usize = 6;
pub const DRUMS: usize = 7;
pub const PULSE: usize = 8;
pub const RISER: usize = 9;
pub const TENSION: usize = 10;
pub const SPACE: usize = 11;
pub const NAMES: [&str; 12] = ["Root", "Chords", "Rise", "Drone", "Strings", "Brass", "Boom", "Drums", "Pulse", "Riser", "Tension", "Space"];

const N_: Bl = Bl::Normal;

pub const LIGHT: Pal = Pal { dark: false, bg: 0xeeece8, fg: 0x1c1814, dim: 0x6e665c, hair: 0xdcd7cf, acc: 0xb8430c, acc2: 0x7a1f0a, card: 0xe2ded7, card2: 0xd3cec5, chip: 0xdcd7cf, chip_t: 0x1c1814, on: 0xb8430c, on_t: 0xeeece8, mid: 0x9a9185, core: 0x1c1814 };
pub const DARK: Pal = Pal { dark: true, bg: 0x0a0908, fg: 0xf2ece4, dim: 0x938a7e, hair: 0x1d1a17, acc: 0xff7a2e, acc2: 0xffd08a, card: 0x14120f, card2: 0x211e1a, chip: 0x181613, chip_t: 0xe6dfd4, on: 0xff7a2e, on_t: 0x0a0908, mid: 0x6a6258, core: 0xf2ece4 };

static PANELS: [Panel; 4] = [Panel { name: "HOME", width: W }, Panel { name: "ARC", width: W }, Panel { name: "DRUMS", width: W }, Panel { name: "VOICES", width: W }];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 3] = [
    Page { name: "ARC", note: "A cycle builds for Rise bars, then lands as a blast and moves to the next chord. The riser and tension decide how hard it climbs.", ctrls: &[RISE, RISER, TENSION, CHORDS, ROOT], graph: g_arc },
    Page { name: "DRUMS", note: "Pulse is the pattern of the war drums, Drums how hard they hit (harder as the cycle climbs), Boom the sub that rings after the blast.", ctrls: &[PULSE, DRUMS, BOOM], graph: g_drums },
    Page { name: "VOICES", note: "Brass is the blast, Strings the wall that swells under the climb, Drone the low root, Space the size of the room.", ctrls: &[BRASS, STRINGS, DRONE, SPACE], graph: g_voices },
];

macro_rules! pre {
    ($n:expr, [$(($c:expr, $v:expr)),* $(,)?]) => { Preset { name: $n, vals: &[$(($c, $v)),*] } };
}

// Root 24..60, Chords 0..3, Rise 2..16 bars, Pulse 0..4; the rest are percents.
static PRESETS: [Preset; 6] = [
    pre!("SLOW BURN", [(CHORDS, 0.0), (RISE, 1.0), (DRONE, 0.6), (STRINGS, 0.7), (BRASS, 0.5), (BOOM, 0.8), (DRUMS, 0.3), (PULSE, 1.0), (RISER, 0.7), (TENSION, 0.3), (SPACE, 0.8)]),
    pre!("HEROIC RISE", [(CHORDS, 0.333), (RISE, 0.4286), (DRONE, 0.4), (STRINGS, 0.8), (BRASS, 0.8), (BOOM, 0.7), (DRUMS, 0.7), (PULSE, 0.75), (RISER, 0.6), (TENSION, 0.6), (SPACE, 0.6)]),
    pre!("BLACK SUN", [(CHORDS, 0.667), (RISE, 0.714), (DRONE, 0.9), (STRINGS, 0.5), (BRASS, 0.9), (BOOM, 1.0), (DRUMS, 0.5), (PULSE, 0.25), (RISER, 0.5), (TENSION, 0.8), (SPACE, 0.9)]),
    pre!("WAR DRUMS", [(CHORDS, 0.0), (RISE, 0.143), (DRONE, 0.5), (STRINGS, 0.4), (BRASS, 0.6), (BOOM, 0.8), (DRUMS, 1.0), (PULSE, 0.5), (RISER, 0.8), (TENSION, 0.7), (SPACE, 0.5)]),
    pre!("AWE", [(CHORDS, 1.0), (RISE, 0.4286), (DRONE, 0.3), (STRINGS, 1.0), (BRASS, 0.4), (BOOM, 0.5), (DRUMS, 0.0), (PULSE, 0.0), (RISER, 0.4), (TENSION, 0.5), (SPACE, 1.0)]),
    pre!("FINALE", [(CHORDS, 0.333), (RISE, 0.0), (DRONE, 0.9), (STRINGS, 0.9), (BRASS, 0.9), (BOOM, 0.9), (DRUMS, 0.9), (PULSE, 0.75), (RISER, 0.9), (TENSION, 0.9), (SPACE, 0.8)]),
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "monolith",
    title: "MONOLITH",
    sub: "SLAB",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero: hero,
    pad: None,
    pad_box: HERO,
    macros: [TENSION, BRASS, STRINGS, BOOM, SPACE],
    presets: &PRESETS,
    pages: &PAGES,
};

/// The header the audio thread publishes: progress, chord, step, drum / brass / boom flashes, riser, tension.
struct Head {
    progress: f32,
    chord: usize,
    step: usize,
    drum: f32,
    brass: f32,
    boom: f32,
}

fn head(ctx: &Ctx) -> Head {
    let f = ctx.lanes.first().cloned().unwrap_or_default();
    let get = |i: usize| f.get(i).copied().unwrap_or(0.0);
    Head { progress: get(0).clamp(0.0, 1.0), chord: (get(1) as usize).min(3), step: (get(2) as usize).min(15), drum: get(3), brass: get(4), boom: get(5) }
}

fn pulse_of(ctx: &Ctx) -> usize {
    (ctx.norm.get(PULSE).copied().unwrap_or(0.0) * 4.0).round().clamp(0.0, 4.0) as usize
}

/// The sixteen steps of the drum pattern; the step now playing is lit.
fn steps(c: &mut Canvas, ctx: &Ctx, x: f32, y: f32, w: f32, h: f32, now: Option<usize>) {
    let p = &ctx.pal;
    let pat = &crate::apps::monolith::engine::PULSES[pulse_of(ctx)];
    let dx = w / 16.0;
    for s in 0..16 {
        let v = pat[s];
        let lit = now == Some(s);
        let col = if lit { p.acc2 } else if v > 0.0 { p.acc } else { p.hair };
        let hh = if v > 0.0 { 8.0 + (h - 8.0) * v } else { 6.0 };
        Pen::new(c).rect(x + s as f32 * dx + 2.0, y + h - hh, dx - 4.0, hh, col, if v > 0.0 || lit { 1.0 } else { 0.8 }, N_);
    }
}

fn hero(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let h = head(ctx);
    let (cx, base) = (r.x as f32 + r.w as f32 / 2.0, r.y as f32 + r.h as f32 - 58.0);
    // the horizon, and the shock rings of the last blast spreading from the foot of the slab
    Pen::new(c).rect(r.x as f32, base, r.w as f32, 2.0, p.mid, 1.0, N_);
    if h.boom > 0.02 {
        let radius = (1.0 - h.boom) * 340.0 + 20.0;
        Pen::new(c).ring(cx, base, radius, 3.0, p.acc2, h.boom, N_);
        Pen::new(c).ring(cx, base, radius * 0.7, 2.0, p.acc, h.boom * 0.8, N_);
    }
    // the slab grows with the climb and lights on the brass
    let height = 40.0 + h.progress * (base - r.y as f32 - 40.0);
    let width = 52.0 + 40.0 * h.progress;
    let fill = if h.brass > 0.15 { p.acc2 } else { p.fg };
    Pen::new(c).rect(cx - width / 2.0, base - height, width, height, p.card2, 1.0, N_);
    Pen::new(c).rect(cx - width / 2.0, base - height, width, 3.0, fill, 1.0, N_);
    Pen::new(c).rect(cx - width / 2.0, base - height, 2.0, height, fill, 0.7, N_);
    // the chord and the cycle, top left; the pattern along the bottom
    txt(c, &format!("{}  {}", ctx.t(CHORDS), ["I", "II", "III", "IV"][h.chord]), r.x + 12, r.y + 22, Face::S14, p.fg, -1, 1.0);
    Pen::new(c).rect((r.x + 12) as f32, (r.y + 32) as f32, 220.0, 4.0, p.hair, 1.0, N_);
    Pen::new(c).rect((r.x + 12) as f32, (r.y + 32) as f32, 220.0 * h.progress, 4.0, p.acc, 1.0, N_);
    steps(c, ctx, (r.x + 12) as f32, base + 12.0, r.w as f32 - 24.0, 36.0, if ctx.running == Some(false) { None } else { Some(h.step) });
    if ctx.running == Some(false) {
        txt(c, "STOPPED \u{b7} START RUNS THE CYCLE", r.x + r.w - 12, r.y + 22, Face::S14, p.acc2, 1, 0.9);
    }
}

fn g_arc(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let h = head(ctx);
    // the climb: a curve that rises with the square of the progress, the blast at its end
    let area = Rect::new(r.x, r.y + 10, r.w, r.h - 44);
    Pen::new(c).rect(area.x as f32, area.y as f32, area.w as f32, area.h as f32, p.card, 1.0, N_);
    let pts: Vec<(f32, f32)> = (0..=40).map(|k| {
        let t = k as f32 / 40.0;
        (area.x as f32 + t * area.w as f32, area.y as f32 + area.h as f32 - t * t * area.h as f32 * 0.9 - 4.0)
    }).collect();
    Pen::new(c).polyline(&pts, 2.5, p.acc, 1.0);
    let now = (area.x as f32 + h.progress * area.w as f32, area.y as f32 + area.h as f32 - h.progress * h.progress * area.h as f32 * 0.9 - 4.0);
    Pen::new(c).disc(now.0, now.1, 7.0, p.acc2, 1.0, N_);
    cap(c, ctx, &format!("{} \u{b7} {}", ctx.t(RISE), ctx.t(CHORDS)), r.x, r.y + r.h - 4);
}

fn g_drums(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let h = head(ctx);
    steps(c, ctx, r.x as f32, (r.y + 20) as f32, r.w as f32, r.h as f32 - 70.0, if ctx.running == Some(false) { None } else { Some(h.step) });
    cap(c, ctx, &format!("{} \u{b7} BOOM {}", ctx.t(PULSE), ctx.t(BOOM)), r.x, r.y + r.h - 4);
}

fn g_voices(c: &mut Canvas, ctx: &Ctx, r: Rect) {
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
    fn the_indices_name_monoliths_own_settings() {
        for (i, n) in NAMES.iter().enumerate() {
            assert_eq!(super::super::monolith::control_name(i), *n, "control {i}");
        }
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        use crate::app::App;
        let mut app = super::super::monolith::slide_test_app();
        let dir = std::env::temp_dir().join(format!("monolith-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn App, &SPEC, &dir);
    }
}
