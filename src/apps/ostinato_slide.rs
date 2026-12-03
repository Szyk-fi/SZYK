//! Ostinato's slide, the "Score" look: HOME is a field of dots, every note just played, new ones on the right and
//! the older ones sliding left, high notes high, the chord of the moment named above and the four chords of the
//! progression along the top with the sounding one lit. PHRASE holds the cell and the layers, HARMONY the chords,
//! VOICE the sounds and the build. The settings are those of `ostinato.rs`.

use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Page, Preset, SlideSpec, HERO, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::Face;

// The setting indices of `ostinato.rs` (a test checks their names).
pub const ROOT: usize = 0;
pub const CHORDS: usize = 1;
pub const BARS: usize = 2;
pub const PATTERN: usize = 3;
pub const CELL: usize = 4;
pub const SPEED: usize = 5;
pub const LAYERS: usize = 6;
pub const DRIFT: usize = 7;
pub const PLUCK: usize = 8;
pub const ORGAN: usize = 9;
pub const BUILD: usize = 10;
pub const SPACE: usize = 11;
pub const CELLO: usize = 12;
pub const BOW: usize = 13;
pub const STRINGS: usize = 14;
pub const BASS: usize = 15;
pub const SWING: usize = 16;
pub const MOTION: usize = 17;
pub const RATE: usize = 18;
pub const NAMES: [&str; 19] = ["Root", "Chords", "Bars", "Pattern", "Cell", "Speed", "Layers", "Drift", "Pluck", "Organ", "Build", "Space", "Cello", "Bow", "Strings", "Bass", "Swing", "Motion", "Rate"];

const N_: Bl = Bl::Normal;

pub const LIGHT: Pal = Pal { dark: false, bg: 0xeef2ec, fg: 0x14231a, dim: 0x5f7466, hair: 0xd6e0d6, acc: 0x1f7a4d, acc2: 0xb4571b, card: 0xe1e9e0, card2: 0xd2ddd1, chip: 0xdbe5da, chip_t: 0x14231a, on: 0x1f7a4d, on_t: 0xeef2ec, mid: 0x8aa08f, core: 0x14231a };
pub const DARK: Pal = Pal { dark: true, bg: 0x07110c, fg: 0xe6f3e8, dim: 0x7f9a87, hair: 0x15271c, acc: 0x59d98f, acc2: 0xffa24a, card: 0x0e1c14, card2: 0x182b20, chip: 0x112218, chip_t: 0xd3e8d8, on: 0x59d98f, on_t: 0x07110c, mid: 0x5d7566, core: 0xe6f3e8 };

static PANELS: [Panel; 6] = [Panel { name: "HOME", width: W }, Panel { name: "PHRASE", width: W }, Panel { name: "HARMONY", width: W }, Panel { name: "VOICE", width: W }, Panel { name: "SECTION", width: W }, Panel { name: "MOTION", width: W }];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 5] = [
    Page { name: "PHRASE", note: "The cell is the short figure that turns again and again. Cell sets its length in steps: 8 sits with the bar, 7 or 11 leaves it behind. Layers play it together, and Drift lets them slide apart.", ctrls: &[PATTERN, CELL, SPEED, LAYERS, DRIFT], graph: g_phrase },
    Page { name: "HARMONY", note: "A progression of four chords, each lasting Bars bars. Root is the key it is built on.", ctrls: &[ROOT, CHORDS, BARS], graph: g_harmony },
    Page { name: "VOICE", note: "Pluck is how long the notes ring, Organ the slow chord under them, Build lifts everything together, Space is the room.", ctrls: &[PLUCK, ORGAN, BUILD, SPACE], graph: g_voice },
    Page { name: "SECTION", note: "The cellos hold the root, fifth and octave of the chord, bowed: Bow is how slowly they arrive and how much they sing. Strings is the section above, Bass the pulse beneath.", ctrls: &[CELLO, BOW, STRINGS, BASS], graph: g_section },
    Page { name: "MOTION", note: "Swing holds back every second step. A slow oscillator moves the sustained voices: Motion is how far, Rate how fast.", ctrls: &[SWING, MOTION, RATE], graph: g_motion },
];

macro_rules! pre {
    ($n:expr, [$(($c:expr, $v:expr)),* $(,)?]) => { Preset { name: $n, vals: &[$(($c, $v)),*] } };
}

// Root 24..60, Chords 0..5, Bars 1..4, Pattern 0..5, Cell 3..12, Layers 1..3; the rest are percents.
static PRESETS: [Preset; 6] = [
    pre!("FIELD", [(ROOT, 0.25), (CHORDS, 0.0), (BARS, 0.333), (PATTERN, 0.2), (CELL, 0.556), (SPEED, 0.5), (LAYERS, 0.5), (DRIFT, 0.15), (PLUCK, 0.5), (ORGAN, 0.6), (BUILD, 0.3), (SPACE, 0.5), (CELLO, 0.5), (BOW, 0.4), (STRINGS, 0.35), (BASS, 0.3), (SWING, 0.0), (MOTION, 0.2), (RATE, 0.25)]),
    pre!("THREE AGAINST FOUR", [(ROOT, 0.25), (CHORDS, 0.6), (BARS, 0.0), (PATTERN, 0.2), (CELL, 0.444), (SPEED, 0.6), (LAYERS, 1.0), (DRIFT, 0.4), (PLUCK, 0.3), (ORGAN, 0.3), (BUILD, 0.5), (SPACE, 0.3), (CELLO, 0.3), (BOW, 0.3), (STRINGS, 0.2), (BASS, 0.5), (SWING, 0.2), (MOTION, 0.3), (RATE, 0.4)]),
    pre!("NIGHT TRAIN", [(ROOT, 0.2), (CHORDS, 0.8), (BARS, 0.333), (PATTERN, 0.8), (CELL, 0.556), (SPEED, 0.75), (LAYERS, 1.0), (DRIFT, 0.1), (PLUCK, 0.35), (ORGAN, 0.5), (BUILD, 0.7), (SPACE, 0.35), (CELLO, 0.6), (BOW, 0.2), (STRINGS, 0.5), (BASS, 0.7), (SWING, 0.0), (MOTION, 0.15), (RATE, 0.2)]),
    pre!("SWELL", [(ROOT, 0.25), (CHORDS, 0.2), (BARS, 1.0), (PATTERN, 0.0), (CELL, 0.556), (SPEED, 0.35), (LAYERS, 0.5), (DRIFT, 0.05), (PLUCK, 0.7), (ORGAN, 1.0), (BUILD, 0.9), (SPACE, 0.8), (CELLO, 1.0), (BOW, 0.8), (STRINGS, 0.8), (BASS, 0.2), (SWING, 0.0), (MOTION, 0.4), (RATE, 0.1)]),
    pre!("PHASE", [(ROOT, 0.3), (CHORDS, 1.0), (BARS, 0.667), (PATTERN, 1.0), (CELL, 0.444), (SPEED, 0.5), (LAYERS, 1.0), (DRIFT, 1.0), (PLUCK, 0.4), (ORGAN, 0.4), (BUILD, 0.4), (SPACE, 0.4), (CELLO, 0.4), (BOW, 0.5), (STRINGS, 0.3), (BASS, 0.4), (SWING, 0.0), (MOTION, 0.5), (RATE, 0.5)]),
    pre!("STILL", [(CHORDS, 0.0), (PATTERN, 0.0), (CELL, 0.556), (SPEED, 0.2), (LAYERS, 0.0), (DRIFT, 0.0), (ORGAN, 0.3), (BUILD, 0.0), (SPACE, 0.7), (CELLO, 0.2), (BOW, 0.6), (STRINGS, 0.1), (BASS, 0.0), (SWING, 0.0), (MOTION, 0.0), (RATE, 0.1)]),
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "ostinato",
    title: "OSTINATO",
    sub: "SCORE",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero: hero,
    pad: None,
    pad_box: HERO,
    macros: [BUILD, DRIFT, ORGAN, SPACE, SPEED],
    presets: &PRESETS,
    pages: &PAGES,
};

/// The header the audio thread publishes (`lane 0`): the step of the cell, the chord, how far through it, the build.
struct Head {
    step: usize,
    chord: usize,
    share: f32,
    build: f32,
    cello: f32,
    lfo: f32,
}

fn head(ctx: &Ctx) -> Head {
    let f = ctx.lanes.first().cloned().unwrap_or_default();
    let get = |i: usize| f.get(i).copied().unwrap_or(0.0);
    Head { step: get(0) as usize, chord: (get(1) as usize).min(3), share: get(2), build: get(3), cello: get(4), lfo: get(5) }
}

fn hero(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let h = head(ctx);
    // the four chords of the progression, the sounding one lit
    let bw = 120.0;
    for k in 0..4 {
        let x = r.x as f32 + 8.0 + k as f32 * (bw + 6.0);
        let on = k == h.chord;
        Pen::new(c).rect(x, r.y as f32 + 6.0, bw, 26.0, if on { p.acc } else { p.card }, 1.0, N_);
        if on {
            Pen::new(c).rect(x, r.y as f32 + 30.0, bw * h.share.clamp(0.0, 1.0), 3.0, p.acc2, 1.0, N_);
        }
        txt(c, &["I", "II", "III", "IV"][k], (x + bw / 2.0) as i32, r.y + 26, Face::S14, if on { p.on_t } else { p.dim }, 0, 1.0);
    }
    txt(c, &ctx.t(CHORDS).to_uppercase(), r.x + r.w - 8, r.y + 26, Face::S14, p.fg, 1, 1.0);
    // the field of notes: oldest on the left
    let area = Rect::new(r.x + 8, r.y + 44, r.w - 16, r.h - 62);
    Pen::new(c).rect(area.x as f32, area.y as f32, area.w as f32, area.h as f32, p.card, 1.0, N_);
    for k in 0..5 {
        let y = area.y as f32 + area.h as f32 * (k as f32 + 0.5) / 5.0;
        Pen::new(c).rect(area.x as f32, y, area.w as f32, 1.0, p.hair, 1.0, N_);
    }
    // the cellos: a long band along the foot of the field that swells with the bow
    let band = h.cello.clamp(0.0, 1.0);
    Pen::new(c).rect(area.x as f32, (area.y + area.h) as f32 - 6.0 - 26.0 * band, area.w as f32, 6.0 + 26.0 * band, p.acc, 0.12 + 0.3 * band, N_);
    let n = ctx.lanes.len().saturating_sub(1);
    for e in 0..n {
        let ev = &ctx.lanes[e + 1];
        let (midi, layer, age) = (ev.first().copied().unwrap_or(0.0), ev.get(1).copied().unwrap_or(0.0), ev.get(2).copied().unwrap_or(99.0));
        if age > 6.0 || midi <= 0.0 {
            continue;
        }
        let x = area.x as f32 + area.w as f32 - 14.0 - age / 6.0 * (area.w as f32 - 28.0);
        let y = area.y as f32 + area.h as f32 - 10.0 - ((midi - 30.0) / 60.0).clamp(0.0, 1.0) * (area.h as f32 - 20.0);
        let fresh = (1.0 - age * 2.0).clamp(0.0, 1.0);
        let col = if layer < 0.5 { p.acc } else if layer < 1.5 { p.acc2 } else { p.fg };
        Pen::new(c).disc(x, y, 4.0 + 5.0 * fresh, col, 0.45 + 0.55 * (1.0 - age / 6.0).clamp(0.0, 1.0), N_);
    }
    // the build, along the bottom
    Pen::new(c).rect(area.x as f32, (area.y + area.h + 6) as f32, area.w as f32, 4.0, p.hair, 1.0, N_);
    Pen::new(c).rect(area.x as f32, (area.y + area.h + 6) as f32, area.w as f32 * h.build.clamp(0.0, 1.0), 4.0, p.acc2, 1.0, N_);
    if ctx.running == Some(false) {
        txt(c, "STOPPED \u{b7} START PLAYS", r.x + r.w / 2, r.y + r.h / 2, Face::S14, p.acc2, 0, 0.9);
    }
}

fn picked(ctx: &Ctx, i: usize, lo: f32, hi: f32) -> usize {
    (lo + ctx.norm.get(i).copied().unwrap_or(0.0) * (hi - lo)).round() as usize
}

/// The cell as it will turn: a dot per step at the height of its chord tone, the step now playing marked.
fn g_phrase(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let pat = picked(ctx, PATTERN, 0.0, 5.0).min(5);
    let cell = picked(ctx, CELL, 3.0, 12.0).clamp(3, 12);
    let h = head(ctx);
    let cells = &crate::apps::ostinato::engine::PATTERNS[pat];
    let dx = (r.w as f32 - 40.0) / 12.0;
    for s in 0..12 {
        let x = r.x as f32 + 20.0 + s as f32 * dx;
        let inside = s < cell;
        let y = r.y as f32 + r.h as f32 - 24.0 - cells[s % 12] as f32 / 6.0 * (r.h as f32 - 60.0);
        Pen::new(c).rect(x - 1.0, r.y as f32 + 8.0, 2.0, r.h as f32 - 28.0, p.hair, 1.0, N_);
        Pen::new(c).disc(x, y, if s == h.step && inside { 9.0 } else { 6.0 }, if inside { if s == h.step { p.acc2 } else { p.acc } } else { p.mid }, if inside { 1.0 } else { 0.25 }, N_);
    }
    cap(c, ctx, &format!("CELL OF {}  \u{b7}  {} LAYERS", cell, picked(ctx, LAYERS, 1.0, 3.0)), r.x, r.y + r.h - 4);
}

fn g_harmony(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let h = head(ctx);
    let bw = (r.w as f32 - 30.0) / 4.0;
    for k in 0..4 {
        let x = r.x as f32 + k as f32 * (bw + 10.0);
        let on = k == h.chord;
        Pen::new(c).rect(x, r.y as f32 + 10.0, bw, r.h as f32 - 50.0, if on { p.acc } else { p.card }, 1.0, N_);
        txt(c, &["I", "II", "III", "IV"][k], (x + bw / 2.0) as i32, r.y + r.h / 2, Face::M14, if on { p.on_t } else { p.fg }, 0, 1.0);
    }
    cap(c, ctx, &format!("{} \u{b7} {} BARS EACH", ctx.t(CHORDS), ctx.t(BARS)), r.x, r.y + r.h - 4);
}

fn g_section(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let h = head(ctx);
    // four layers of the sound, bottom to top: bass, cellos, section, and the notes above
    let rows = [("BASS", BASS), ("CELLO", CELLO), ("STRINGS", STRINGS)];
    for (k, (name, ctl)) in rows.iter().enumerate() {
        let y = r.y as f32 + 14.0 + k as f32 * ((r.h as f32 - 50.0) / 3.0);
        let v = ctx.norm.get(*ctl).copied().unwrap_or(0.0);
        Pen::new(c).rect(r.x as f32 + 90.0, y, r.w as f32 - 100.0, 14.0, p.hair, 1.0, N_);
        Pen::new(c).rect(r.x as f32 + 90.0, y, (r.w as f32 - 100.0) * v, 14.0, if *ctl == CELLO { p.acc2 } else { p.acc }, 1.0, N_);
        txt(c, name, r.x, (y + 13.0) as i32, Face::M14, p.fg, -1, 1.0);
    }
    Pen::new(c).disc(r.x as f32 + 90.0 + (r.w as f32 - 100.0) * h.cello.clamp(0.0, 1.0), r.y as f32 + 14.0 + (r.h as f32 - 50.0) / 3.0 + 7.0, 6.0, p.fg, 1.0, N_);
    cap(c, ctx, &format!("CELLO {} \u{b7} BOW {}", ctx.t(CELLO), ctx.t(BOW)), r.x, r.y + r.h - 4);
}

fn g_motion(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let h = head(ctx);
    let area = Rect::new(r.x, r.y + 10, r.w, r.h - 44);
    Pen::new(c).rect(area.x as f32, area.y as f32, area.w as f32, area.h as f32, p.card, 1.0, N_);
    let depth = ctx.norm.get(MOTION).copied().unwrap_or(0.0);
    let rate = ctx.norm.get(RATE).copied().unwrap_or(0.0);
    let cycles = 1.0 + 7.0 * rate;
    let pts: Vec<(f32, f32)> = (0..=80).map(|k| {
        let t = k as f32 / 80.0;
        (area.x as f32 + t * area.w as f32, area.y as f32 + area.h as f32 * 0.5 - (t * cycles * std::f32::consts::TAU).sin() * depth * area.h as f32 * 0.42)
    }).collect();
    Pen::new(c).polyline(&pts, 2.5, p.acc, 1.0);
    Pen::new(c).disc(area.x as f32 + area.w as f32 - 14.0, area.y as f32 + area.h as f32 * 0.5 - h.lfo.clamp(-1.0, 1.0) * area.h as f32 * 0.42, 6.0, p.acc2, 1.0, N_);
    cap(c, ctx, &format!("SWING {} \u{b7} {} \u{b7} {}", ctx.t(SWING), ctx.t(MOTION), ctx.t(RATE)), r.x, r.y + r.h - 4);
}

fn g_voice(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let area = Rect::new(r.x, r.y + 10, r.w, r.h - 44);
    Pen::new(c).rect(area.x as f32, area.y as f32, area.w as f32, area.h as f32, p.card, 1.0, N_);
    if ctx.trace.len() > 1 {
        let n = ctx.trace.len();
        let pts: Vec<(f32, f32)> = ctx.trace.iter().enumerate().map(|(i, v)| (area.x as f32 + i as f32 / (n - 1) as f32 * area.w as f32, area.y as f32 + area.h as f32 * 0.5 - v.clamp(-1.0, 1.0) * area.h as f32 * 0.45)).collect();
        Pen::new(c).polyline(&pts, 2.0, p.acc, 1.0);
    }
    cap(c, ctx, &format!("OUT \u{b7} BUILD {}", ctx.t(BUILD)), r.x, r.y + r.h - 4);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_indices_name_ostinatos_own_settings() {
        for (i, n) in NAMES.iter().enumerate() {
            assert_eq!(super::super::ostinato::control_name(i), *n, "control {i}");
        }
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        use crate::app::App;
        let mut app = super::super::ostinato::slide_test_app();
        let dir = std::env::temp_dir().join(format!("ostinato-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn App, &SPEC, &dir);
    }
}
