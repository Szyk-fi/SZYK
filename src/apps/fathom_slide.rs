//! Fathom's slide, the "Tape" look: HOME is the six tape loops laid side by side at their true lengths, each with
//! its phrase marked and a head running along it, so the unequal lengths and the way they slide apart can be seen,
//! beside the scene's arc and how long it is until the loops line up again. LOOPS and PHRASE hold a voice (the
//! VOICE slider picks which), SCENE the arc, HARMONY the notes, SPACE, TAIL and ECHOES the very long room, TAPE
//! the speed and the platter. The settings are Fathom's own (`fathom/model.rs`); `MAP` says which one each slider
//! stands for, and `fathom/slide.rs` is what turns them.

use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::fathom::horizon::horizon;
use crate::apps::fathom::model::*;
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Page, Preset, SlideSpec, HERO, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::Face;
use std::f32::consts::{PI, TAU};

/// What a slider of the slide stands for.
#[derive(Clone, Copy, Debug)]
pub enum Map {
    /// A global setting.
    G(usize),
    /// A setting of the selected voice.
    V(usize),
    /// Which voice is selected.
    Sel,
}

// The sliders (indices into `MAP` and `LABELS`).
pub const WEATHER: usize = 0;
pub const DRIFT: usize = 1;
pub const SPEED: usize = 2;
pub const DECAY: usize = 3;
pub const MASTER: usize = 4;
pub const VOICE: usize = 5;
pub const LENGTH: usize = 6;
pub const SOURCE: usize = 7;
pub const VOLUME: usize = 8;
pub const PAN: usize = 9;
pub const PHRASE: usize = 10;
pub const REST: usize = 11;
pub const AGE: usize = 12;
pub const OCTAVE: usize = 13;
pub const PASS: usize = 14;
pub const SCENE: usize = 15;
pub const ARC: usize = 16;
pub const END: usize = 17;
pub const VOICES: usize = 18;
pub const SEED: usize = 19;
pub const KEY: usize = 20;
pub const MODE: usize = 21;
pub const HARMONY: usize = 22;
pub const LDRIFT: usize = 23;
pub const SIZE: usize = 24;
pub const PRE: usize = 25;
pub const DAMP: usize = 26;
pub const MIX: usize = 27;
pub const TAIL: usize = 28;
pub const SWELL: usize = 29;
pub const SHIMMER: usize = 30;
pub const FREEZE: usize = 31;
pub const ECHO1: usize = 32;
pub const ECHO2: usize = 33;
pub const ECHO3: usize = 34;
pub const EMIX: usize = 35;
pub const CROSS: usize = 36;
pub const PLATTER: usize = 37;
pub const PITCH: usize = 38;
pub const SCRUB: usize = 39;
pub const TAKE: usize = 40;
pub const N: usize = 41;

pub const MAP: [Map; N] = [
    Map::G(G_WEATHER),
    Map::G(G_DRIFT),
    Map::G(G_SPEED),
    Map::G(G_DECAY),
    Map::G(G_LEVEL),
    Map::Sel,
    Map::V(V_LEN),
    Map::V(V_SOURCE),
    Map::V(V_LEVEL),
    Map::V(V_PAN),
    Map::V(V_PHRASE),
    Map::V(V_REST),
    Map::V(V_AGE),
    Map::V(V_OCT),
    Map::V(V_PASS),
    Map::G(G_SCENE),
    Map::G(G_LEN),
    Map::G(G_END),
    Map::G(G_VOICES),
    Map::G(G_SEED),
    Map::G(G_KEY),
    Map::G(G_MODE),
    Map::G(G_HARM),
    Map::G(G_LDRIFT),
    Map::G(G_SIZE),
    Map::G(G_PRE),
    Map::G(G_DAMP),
    Map::G(G_RMIX),
    Map::G(G_TAIL),
    Map::G(G_SWELL),
    Map::G(G_SHIMMER),
    Map::G(G_FREEZE),
    Map::G(G_E1T),
    Map::G(G_E2T),
    Map::G(G_E3T),
    Map::G(G_EMIX),
    Map::G(G_ECROSS),
    Map::G(G_PLATTER),
    Map::G(G_PITCH),
    Map::G(G_SCRUB),
    Map::G(G_TAKE),
];

pub const LABELS: [&str; N] = [
    "Weather", "Drift", "Speed", "Decay", "Master", "Voice", "Length", "Source", "Volume", "Pan", "Phrase", "Rest", "Age", "Octave", "Pass", "Scene", "Arc", "End", "Voices", "Seed", "Key", "Mode", "Harmony", "Len drift", "Size", "Pre-delay", "Damp", "Mix", "Tail", "Swell", "Shimmer", "Freeze", "Echo 1", "Echo 2", "Echo 3", "Echo mix", "Cross", "Platter", "Pitch", "Scrub", "Take",
];

// What the app publishes in `Live::lanes`: a lane per voice, then a header, then the selected voice's score.
pub const L_HEAD: usize = NV;
pub const L_DEG: usize = NV + 1;
pub const L_CHANCE: usize = NV + 2;
// a voice's lane
pub const F_POS: usize = 0;
pub const F_A: usize = 1;
pub const F_B: usize = 2;
pub const F_LEVEL: usize = 3;
pub const F_LEN: usize = 4;
pub const F_ON: usize = 5;
pub const F_MUTE: usize = 6;
// the header
pub const H_FRAC: usize = 0;
pub const H_SPEED: usize = 1;
pub const H_NV: usize = 2;
pub const H_SPCT: usize = 3;
pub const H_LDRIFT: usize = 4;
pub const H_SEL: usize = 5;
pub const H_WEATHER: usize = 6;
/// Samples of each of the scene's four lanes in `Live::curve`.
pub const CURVE_N: usize = 40;

const N_: Bl = Bl::Normal;

pub const LIGHT: Pal = Pal { dark: false, bg: 0xece8df, fg: 0x1d1a16, dim: 0x6f685c, hair: 0xd9d3c6, acc: 0xb8360f, acc2: 0x1f5f6b, card: 0xe0dacd, card2: 0xd1cab9, chip: 0xdad3c4, chip_t: 0x1d1a16, on: 0xb8360f, on_t: 0xece8df, mid: 0x9a9282, core: 0x1d1a16 };
pub const DARK: Pal = Pal { dark: true, bg: 0x070b10, fg: 0xe8e4da, dim: 0x7d8791, hair: 0x16202a, acc: 0xff6a3a, acc2: 0x4fc1c9, card: 0x0d141b, card2: 0x16212b, chip: 0x101a22, chip_t: 0xd6dde2, on: 0xff6a3a, on_t: 0x070b10, mid: 0x56626d, core: 0xe8e4da };

static PANELS: [Panel; 9] = [
    Panel { name: "HOME", width: W },
    Panel { name: "LOOPS", width: W },
    Panel { name: "PHRASE", width: W },
    Panel { name: "SCENE", width: W },
    Panel { name: "HARMONY", width: W },
    Panel { name: "SPACE", width: W },
    Panel { name: "TAIL", width: W },
    Panel { name: "ECHOES", width: W },
    Panel { name: "TAPE", width: W },
];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 8] = [
    Page { name: "LOOPS", note: "Every loop has its own length, so they never quite line up. Pick a voice, then set its length, sound, level and place.", ctrls: &[VOICE, LENGTH, SOURCE, VOLUME, PAN], graph: g_loops },
    Page { name: "PHRASE", note: "A phrase is a few notes inside a loop. Rest leaves gaps, Age wears it down, Pass re-rolls it each time round.", ctrls: &[PHRASE, REST, AGE, OCTAVE, PASS], graph: g_phrase },
    Page { name: "SCENE", note: "A scene is an arc of ten to sixty minutes. End says what follows it, Voices how many loops play.", ctrls: &[SCENE, ARC, END, VOICES, SEED], graph: g_scene },
    Page { name: "HARMONY", note: "Key and mode set the notes the loops may use. Drift moves the loops, Len drift changes their lengths.", ctrls: &[KEY, MODE, HARMONY, DRIFT, LDRIFT], graph: g_harmony },
    Page { name: "SPACE", note: "A reverb that can ring for two minutes. Size is the room, Decay how long it rings, Damp how dark it goes.", ctrls: &[SIZE, DECAY, PRE, DAMP, MIX], graph: g_space },
    Page { name: "TAIL", note: "What the tail does when notes stop. Swell is how slowly it grows, Shimmer adds octaves, Freeze holds it.", ctrls: &[TAIL, SWELL, SHIMMER, FREEZE, MASTER], graph: g_tail },
    Page { name: "ECHOES", note: "Three echoes of unequal time feed the reverb. Mix is how much you hear, Cross sends them to the other side.", ctrls: &[ECHO1, ECHO2, ECHO3, EMIX, CROSS], graph: g_echoes },
    Page { name: "TAPE", note: "The tape moves every loop together. Platter is what a hand on it does, Take writes a long recording.", ctrls: &[SPEED, PLATTER, PITCH, SCRUB, TAKE], graph: g_tape },
];

macro_rules! pre {
    ($n:expr, [$(($c:expr, $v:expr)),* $(,)?]) => { Preset { name: $n, vals: &[$(($c, $v)),*] } };
}

// Scene 0..15, Arc 10..60, Key 0..11, Mode 0..15, Decay 1..120, Size 20..200, Voices 1..6, Speed 25..200; the rest percents.
static PRESETS: [Preset; 7] = [
    pre!("DAWN", [(SCENE, 0.0), (ARC, 0.4), (KEY, 0.636), (MODE, 0.067), (WEATHER, 0.2), (DRIFT, 0.4), (DECAY, 0.244), (SHIMMER, 0.4), (SIZE, 0.289), (SPEED, 0.429), (MIX, 0.45)]),
    pre!("STORM", [(SCENE, 0.067), (ARC, 0.28), (KEY, 0.818), (MODE, 0.133), (WEATHER, 0.7), (DRIFT, 0.5), (DECAY, 0.37), (SHIMMER, 0.2), (SIZE, 0.389), (SPEED, 0.429), (MIX, 0.45)]),
    pre!("ABYSS", [(SCENE, 0.133), (ARC, 0.6), (KEY, 0.182), (MODE, 0.2), (WEATHER, 0.3), (DRIFT, 0.4), (DECAY, 0.311), (SHIMMER, 0.3), (SIZE, 0.289), (SPEED, 0.429), (MIX, 0.45)]),
    pre!("EBB", [(SCENE, 0.2), (ARC, 0.2), (KEY, 0.182), (MODE, 0.2), (WEATHER, 0.2), (DRIFT, 0.3), (DECAY, 0.496), (SHIMMER, 0.25), (SIZE, 0.289), (SPEED, 0.429), (MIX, 0.45)]),
    pre!("VIGIL", [(SCENE, 0.267), (ARC, 0.0), (VOICES, 0.4), (MODE, 0.4), (WEATHER, 0.1), (DRIFT, 0.2), (DECAY, 0.412), (SPEED, 0.286), (MIX, 0.45)]),
    pre!("THAW", [(SCENE, 0.333), (ARC, 0.4), (KEY, 0.455), (MODE, 0.6), (WEATHER, 0.35), (DRIFT, 0.5), (DECAY, 0.311), (SHIMMER, 0.6), (SIZE, 0.289), (SPEED, 0.429), (MIX, 0.45)]),
    pre!("HOLLOW", [(SCENE, 0.4), (ARC, 0.4), (SIZE, 0.667), (DECAY, 0.748), (VOICES, 0.4), (MIX, 0.7), (WEATHER, 0.25), (DRIFT, 0.35), (SPEED, 0.429)]),
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "fathom",
    title: "FATHOM",
    sub: "TAPE",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero,
    pad: None,
    pad_box: HERO,
    macros: [WEATHER, DRIFT, SPEED, DECAY, MASTER],
    presets: &PRESETS,
    pages: &PAGES,
};

// ------------------------------------------------------------------------------------------------ reading the live lanes

fn f(ctx: &Ctx, lane: usize, k: usize) -> f32 {
    ctx.lanes.get(lane).and_then(|l| l.get(k)).copied().filter(|x| x.is_finite()).unwrap_or(0.0)
}

fn active(ctx: &Ctx, v: usize) -> bool {
    f(ctx, v, F_ON) > 0.5 && f(ctx, v, F_LEN) > 0.0
}

fn selected(ctx: &Ctx) -> usize {
    (f(ctx, L_HEAD, H_SEL) as usize).min(NV - 1)
}

fn counted(ctx: &Ctx) -> usize {
    (f(ctx, L_HEAD, H_NV) as usize).clamp(1, NV)
}

/// Where the loop lengths stand (units) of the voices that play.
fn lengths(ctx: &Ctx) -> Vec<i32> {
    (0..NV).filter(|v| active(ctx, *v)).map(|v| f(ctx, v, F_LEN) as i32).collect()
}

// ------------------------------------------------------------------------------------------------ HOME

fn hero(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let sel = selected(ctx);
    let lens = lengths(ctx);
    let longest = lens.iter().copied().max().unwrap_or(1).max(1) as f32;
    let (x0, wmax) = (r.x as f32 + 34.0, 396.0);
    for v in 0..NV {
        let y = r.y as f32 + 8.0 + v as f32 * 26.0;
        txt(c, &format!("{}", v + 1), r.x + 14, y as i32 + 17, Face::S14, if v == sel { p.acc } else { p.dim }, 0, 0.0);
        if !active(ctx, v) {
            Pen::new(c).rect(x0, y + 11.0, wmax, 1.0, p.hair, 1.0, N_);
            continue;
        }
        let len = f(ctx, v, F_LEN);
        let w = (len / longest * wmax).max(8.0);
        let muted = f(ctx, v, F_MUTE) > 0.5;
        let level = f(ctx, v, F_LEVEL).clamp(0.0, 1.0);
        let (a, b) = (f(ctx, v, F_A).clamp(0.0, 1.0), f(ctx, v, F_B).clamp(0.0, 1.0));
        let pos = f(ctx, v, F_POS).clamp(0.0, 1.0);
        {
            let mut pen = Pen::new(c);
            pen.rect(x0, y + 3.0, w, 18.0, p.card, 1.0, N_);
            pen.rect(x0 + a * w, y + 3.0, ((b - a) * w).max(2.0), 18.0, if muted { p.mid } else { p.acc }, if muted { 0.3 } else { 0.4 }, N_);
            if v == sel {
                pen.rect(x0, y + 1.0, w, 2.0, p.acc, 1.0, N_);
                pen.rect(x0, y + 21.0, w, 2.0, p.acc, 1.0, N_);
            }
            pen.rect(x0 + pos * w - 1.0, y + 1.0, 2.0, 22.0, p.fg, 1.0, N_);
            pen.disc(x0 + pos * w, y + 12.0, 3.0 + 6.0 * level, p.acc2, 0.35 + 0.5 * level, N_);
        }
        txt(c, &secs_text(len as i32), r.x + 440, y as i32 + 17, Face::M14, p.dim, -1, 0.0);
    }
    // the scene's arc: weather, depth, light and density, and where the piece is on it
    let area = Rect::new(r.x + 532, r.y + 8, 212, 76);
    Pen::new(c).rect(area.x as f32, area.y as f32, area.w as f32, area.h as f32, p.card, 1.0, N_);
    let cols = [p.acc, p.acc2, p.mid, p.dim];
    for l in 0..LANES {
        let pts: Vec<(f32, f32)> = (0..CURVE_N)
            .map(|k| {
                let v = ctx.curve.get(l * CURVE_N + k).copied().unwrap_or(0.5).clamp(0.0, 1.0);
                (area.x as f32 + 6.0 + k as f32 / (CURVE_N - 1) as f32 * (area.w - 12) as f32, area.y as f32 + area.h as f32 - 8.0 - v * (area.h - 16) as f32)
            })
            .collect();
        Pen::new(c).polyline(&pts, if l == 0 { 2.5 } else { 1.5 }, cols[l], if l < 2 { 1.0 } else { 0.7 });
    }
    let nowx = area.x as f32 + 6.0 + f(ctx, L_HEAD, H_FRAC).clamp(0.0, 1.0) * (area.w - 12) as f32;
    Pen::new(c).rect(nowx - 1.0, area.y as f32 + 3.0, 2.0, area.h as f32 - 6.0, p.fg, 1.0, N_);
    // how long until they line up again
    let spct = f(ctx, L_HEAD, H_SPCT).round().max(1.0) as i32;
    let hz = if lens.is_empty() { "-".to_string() } else { horizon(&lens, spct, f(ctx, L_HEAD, H_LDRIFT) as i32).text.to_uppercase() };
    txt(c, "LINE UP AGAIN IN", r.x + 532, r.y + 108, Face::S14, p.dim, -1, 0.8);
    txt(c, &crate::ui_kit::elide(&hz, Face::C24, 0.0, 212), r.x + 532, r.y + 136, Face::C24, p.fg, -1, 0.0);
    if ctx.running == Some(false) {
        txt(c, "STOPPED \u{b7} START PLAYS", r.x + 532, r.y + 158, Face::M14, p.acc2, -1, 0.5);
    } else {
        let w = f(ctx, L_HEAD, H_WEATHER);
        let word = WEATHER_WORDS[if w < 0.34 { 0 } else if w < 0.67 { 1 } else { 2 }];
        txt(c, &format!("{word} \u{b7} {} LOOPS", counted(ctx)), r.x + 532, r.y + 158, Face::M14, p.dim, -1, 0.5);
    }
}

// ------------------------------------------------------------------------------------------------ the pages' pictures

/// The loops as rings: each dot goes round in its own time, the arc marks where its phrase sits.
fn g_loops(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let sel = selected(ctx);
    let (cx, cy) = ((r.x + r.w / 2) as f32, (r.y + 72) as f32);
    for v in 0..NV {
        let rad = 14.0 + v as f32 * 10.5;
        let on = active(ctx, v);
        Pen::new(c).ring(cx, cy, rad, if v == sel { 2.5 } else { 1.5 }, if on { p.mid } else { p.hair }, 1.0, N_);
        if !on {
            continue;
        }
        let a = f(ctx, v, F_A).clamp(0.0, 1.0);
        let b = f(ctx, v, F_B).clamp(0.0, 1.0).max(a + 0.02);
        let col = if v == sel { p.acc } else { p.acc2 };
        Pen::new(c).arc(cx, cy, rad, 4.0, PI * 1.5 + a * TAU, PI * 1.5 + b * TAU, col);
        let ang = PI * 1.5 + f(ctx, v, F_POS).clamp(0.0, 1.0) * TAU;
        Pen::new(c).disc(cx + rad * ang.cos(), cy + rad * ang.sin(), 3.5 + 3.0 * f(ctx, v, F_LEVEL).clamp(0.0, 1.0), p.fg, 1.0, N_);
    }
    cap(c, ctx, &format!("V{} \u{b7} {}", sel + 1, ctx.t(LENGTH)), r.x, r.y + r.h - 4);
}

/// The eight cells of the voice's phrase: how high each degree sits, how likely it is to sound.
fn g_phrase(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let bw = (r.w - 14) as f32 / NCELL as f32;
    let top = r.y as f32 + 6.0;
    let base = (r.y + r.h - 26) as f32;
    Pen::new(c).rect(r.x as f32, base, r.w as f32, 1.0, p.hair, 1.0, N_);
    for k in 0..NCELL {
        let deg = (f(ctx, L_DEG, k) / 13.0).clamp(0.0, 1.0);
        let chance = (f(ctx, L_CHANCE, k) / 100.0).clamp(0.0, 1.0);
        let h = (4.0 + deg * (base - top - 4.0)).max(4.0);
        let x = r.x as f32 + 4.0 + k as f32 * (bw + 2.0);
        Pen::new(c).rect(x, base - h, bw - 2.0, h, p.acc, 0.12 + 0.88 * chance, N_);
    }
    cap(c, ctx, &format!("8 CELLS \u{b7} REST {}", ctx.t(REST)), r.x, r.y + r.h - 4);
}

/// The scene's lanes across its arc, and where the piece is.
fn g_scene(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let area = Rect::new(r.x, r.y + 4, r.w, r.h - 32);
    Pen::new(c).rect(area.x as f32, area.y as f32, area.w as f32, area.h as f32, p.card, 1.0, N_);
    let cols = [p.acc, p.acc2, p.mid, p.dim];
    for l in 0..LANES {
        let pts: Vec<(f32, f32)> = (0..CURVE_N)
            .map(|k| {
                let v = ctx.curve.get(l * CURVE_N + k).copied().unwrap_or(0.5).clamp(0.0, 1.0);
                (area.x as f32 + 4.0 + k as f32 / (CURVE_N - 1) as f32 * (area.w - 8) as f32, area.y as f32 + area.h as f32 - 6.0 - v * (area.h - 12) as f32)
            })
            .collect();
        Pen::new(c).polyline(&pts, if l == 0 { 3.0 } else { 1.5 }, cols[l], 1.0);
    }
    let nowx = area.x as f32 + 4.0 + f(ctx, L_HEAD, H_FRAC).clamp(0.0, 1.0) * (area.w - 8) as f32;
    Pen::new(c).rect(nowx - 1.0, area.y as f32 + 2.0, 2.0, area.h as f32 - 4.0, p.fg, 1.0, N_);
    cap(c, ctx, &format!("{} \u{b7} {} MIN", ctx.t(SCENE), ctx.t(ARC).trim_end_matches(":00")), r.x, r.y + r.h - 4);
}

/// The twelve notes round a circle with the key on top: the ones the mode uses are lit.
fn g_harmony(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let mode = ((ctx.n(MODE) * 15.0).round() as usize).min(15);
    let scale = crate::app::music_scales::SCALE_TYPES[mode].1;
    let (cx, cy, rad) = ((r.x + r.w / 2) as f32, (r.y + 68) as f32, 58.0);
    let at = |i: i32| {
        let a = PI * 1.5 + i as f32 / 12.0 * TAU;
        (cx + rad * a.cos(), cy + rad * a.sin())
    };
    let pts: Vec<(f32, f32)> = scale.iter().map(|i| at(*i)).collect();
    if pts.len() > 2 {
        Pen::new(c).poly(&pts, p.acc, 0.12 + 0.2 * ctx.n(HARMONY));
    }
    Pen::new(c).ring(cx, cy, rad, 1.0, p.hair, 1.0, N_);
    for i in 0..12 {
        let (x, y) = at(i);
        let on = scale.contains(&i);
        Pen::new(c).disc(x, y, if on { 7.0 } else { 3.0 }, if i == 0 { p.acc2 } else if on { p.acc } else { p.mid }, 1.0, N_);
    }
    cap(c, ctx, &format!("{} {}", ctx.t(KEY), ctx.t(MODE)), r.x, r.y + r.h - 4);
}

/// How the room rings out over two minutes: the low part and the darker high part, and the pre-delay before it.
fn g_space(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let area = Rect::new(r.x, r.y + 4, r.w, r.h - 32);
    Pen::new(c).rect(area.x as f32, area.y as f32, area.w as f32, area.h as f32, p.card, 1.0, N_);
    let decay = 1.0 + ctx.n(DECAY) * 119.0;
    let pre = ctx.n(PRE) / 120.0;
    let size = 0.35 + 0.65 * ctx.n(SIZE);
    let damp = ctx.n(DAMP);
    let k = (1000.0f32).ln();
    let low = move |u: f32| if u < pre { 0.0 } else { size * (-(u - pre) * 120.0 * k / decay).exp() };
    let high = move |u: f32| if u < pre { 0.0 } else { size * (-(u - pre) * 120.0 * k / (decay / (1.0 + 3.0 * damp))).exp() };
    let inner = Rect::new(area.x + 4, area.y + 6, area.w - 8, area.h - 12);
    fill_under(c, inner, 60, p.acc, 0.22, low);
    plot(c, inner, 60, 2.5, p.acc, low);
    plot(c, inner, 60, 1.5, p.acc2, high);
    cap(c, ctx, &format!("RINGS {} \u{b7} OF 2 MIN", ctx.t(DECAY)), r.x, r.y + r.h - 4);
}

/// The four tails as shapes over time, a slow swell stretching the start, a freeze holding it flat.
fn g_tail(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let area = Rect::new(r.x, r.y + 4, r.w, r.h - 32);
    Pen::new(c).rect(area.x as f32, area.y as f32, area.w as f32, area.h as f32, p.card, 1.0, N_);
    let kind = ctx.step(TAIL);
    let swell = ctx.n(SWELL);
    let frozen = ctx.n(FREEZE) > 0.5;
    let shape = move |u: f32| {
        let base = match kind {
            0 => u * u,
            1 => (u * (1.0 - u) * 4.0).max(0.0).powf(0.7),
            2 => (u * 10.0).min(1.0) * (-u * 2.2).exp(),
            _ => 0.9 * (-u * 6.0).exp() + 0.06,
        };
        let env = (u / (0.04 + 0.4 * swell)).min(1.0);
        if frozen { 0.8 } else { base * env }
    };
    let inner = Rect::new(area.x + 4, area.y + 6, area.w - 8, area.h - 12);
    fill_under(c, inner, 50, p.acc2, 0.2, shape);
    plot(c, inner, 50, 2.5, p.acc2, shape);
    let dots = (ctx.n(SHIMMER) * 6.0).round() as usize;
    for k in 0..dots {
        let u = (k as f32 + 1.0) / (dots as f32 + 1.0);
        let y = inner.y as f32 + inner.h as f32 - shape(u).clamp(0.0, 1.0) * inner.h as f32 - 10.0;
        Pen::new(c).disc(inner.x as f32 + u * inner.w as f32, y.max(inner.y as f32 + 3.0), 3.0, p.acc, 0.9, N_);
    }
    cap(c, ctx, &format!("{}{}", ctx.t(TAIL), if frozen { " \u{b7} HELD" } else { "" }), r.x, r.y + r.h - 4);
}

/// The three echoes, each on a line of its own: where its first repeat falls and how the repeats thin out.
fn g_echoes(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let mix = 0.3 + 0.7 * ctx.n(EMIX);
    let cols = [p.acc, p.acc2, p.fg];
    for (row, ctl) in [ECHO1, ECHO2, ECHO3].iter().enumerate() {
        let base = (r.y + 44 + row as i32 * 44) as f32;
        Pen::new(c).rect(r.x as f32, base, r.w as f32, 1.0, p.hair, 1.0, N_);
        let t = 0.5 + ctx.n(*ctl) * 11.5;
        let mut k = 1;
        while t * k as f32 <= 12.5 {
            let x = r.x as f32 + 4.0 + t * k as f32 / 12.5 * (r.w - 8) as f32;
            let h = 34.0 * mix * 0.62f32.powi(k - 1);
            Pen::new(c).rect(x - 2.0, base - h, 4.0, h, cols[row], 1.0, N_);
            k += 1;
        }
    }
    cap(c, ctx, &format!("MIX {} \u{b7} CROSS {}", ctx.t(EMIX), ctx.t(CROSS)), r.x, r.y + r.h - 4);
}

/// Two reels turning at the tape's speed, the tape between them dipping past the head.
fn g_tape(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let speed = f(ctx, L_HEAD, H_SPEED).clamp(-3.0, 3.0);
    let ang = ctx.secs * speed * 3.0;
    let ys = (r.y + 62) as f32;
    let xs = [(r.x + 50) as f32, (r.x + r.w - 50) as f32];
    for x in xs {
        Pen::new(c).ring(x, ys, 34.0, 3.0, p.mid, 1.0, N_);
        Pen::new(c).disc(x, ys, 5.0, p.fg, 1.0, N_);
        for s in 0..3 {
            let a = ang + s as f32 * TAU / 3.0;
            Pen::new(c).polyline(&[(x, ys), (x + 30.0 * a.cos(), ys + 30.0 * a.sin())], 3.0, p.acc, 1.0);
        }
    }
    let mid = (r.x + r.w / 2) as f32;
    Pen::new(c).polyline(&[(xs[0] + 34.0, ys + 6.0), (mid - 14.0, ys + 70.0), (mid + 14.0, ys + 70.0), (xs[1] - 34.0, ys + 6.0)], 2.0, p.fg, 1.0);
    Pen::new(c).rect(mid - 6.0, ys + 66.0, 12.0, 8.0, p.acc2, 1.0, N_);
    cap(c, ctx, &format!("{} \u{b7} {}", ctx.t(PLATTER), ctx.t(SPEED)), r.x, r.y + r.h - 4);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_slider_stands_for_a_setting_that_exists() {
        assert_eq!(MAP.len(), LABELS.len());
        for (i, m) in MAP.iter().enumerate() {
            match m {
                Map::G(g) => assert!(*g < G_COUNT, "slider {i}"),
                Map::V(k) => assert!(*k < V_COUNT, "slider {i}"),
                Map::Sel => assert_eq!(i, VOICE),
            }
        }
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        use crate::app::App;
        let mut app = super::super::fathom::slide_test_app();
        let dir = std::env::temp_dir().join(format!("fathom-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn App, &SPEC, &dir);
    }
}
