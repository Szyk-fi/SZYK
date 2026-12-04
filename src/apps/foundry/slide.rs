//! Foundry's slide, the "Casting Floor" look: HOME is the eight lanes laid out as rows of steps at their own
//! lengths (so the polymeter can be seen: a seven-step lane ends before a sixteen-step one), the hits of the cycle
//! that is playing, accents and ratchets marked, the playhead of each lane, a texture lane drawn as its cloud.
//! Then LANE, FEEL, SOURCE, MIX, TEXTURE, GROOVE, SPACE, SCENES and KIT. Every control is the app's own
//! (`FoundryApp::raw` / `set_raw`); the lane controls act on the lane picked (LANE, or the last pad struck), the
//! rhythm controls on the side being edited (A or B).

use super::gen::{self, lane_len, lane_step, Cond, M_TEXTURE};
use super::model::*;
use super::sources::{mode_ratios, NSRC, SOURCES, S_BAR, S_BOWL, S_PLATE, S_SKIN};
use super::FoundryApp;
use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Live, Page, Preset, SlideSpec, HERO, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::Face;
use std::f32::consts::{PI, TAU};
use std::sync::atomic::Ordering::Relaxed;

pub const DENSITY: usize = 0;
pub const CHAOS: usize = 1;
pub const TENSION: usize = 2;
pub const SPACE: usize = 3;
pub const TEMPO: usize = 4;
pub const LANE: usize = 5;
pub const MODE: usize = 6;
pub const STEPS: usize = 7;
pub const HITS: usize = 8;
pub const ROTATE: usize = 9;
pub const CHANCE: usize = 10;
pub const ACCENT: usize = 11;
pub const RATCHET: usize = 12;
pub const NUDGE: usize = 13;
pub const HUMAN: usize = 14;
pub const SOURCE: usize = 15;
pub const PITCH: usize = 16;
pub const MAT: usize = 17;
pub const SIZE: usize = 18;
pub const DAMP: usize = 19;
pub const GRIT: usize = 20;
pub const LEVEL: usize = 21;
pub const PAN: usize = 22;
pub const SEND: usize = 23;
pub const RESO: usize = 24;
pub const MUTE: usize = 25;
pub const SOLO: usize = 26;
pub const TEXRATE: usize = 27;
pub const SCATTER: usize = 28;
pub const SWELL: usize = 29;
pub const SWING: usize = 30;
pub const MORPH: usize = 31;
pub const EDIT: usize = 32;
pub const TRANSPORT: usize = 33;
pub const ROOM: usize = 34;
pub const DECAY: usize = 35;
pub const TONE: usize = 36;
pub const RPITCH: usize = 37;
pub const RFB: usize = 38;
pub const SCENE: usize = 39;
pub const STORE: usize = 40;
pub const MUTATE: usize = 41;
pub const COPY: usize = 42;
pub const REC: usize = 43;
pub const CLEAR: usize = 44;
pub const KIT: usize = 45;
pub const SEED: usize = 46;
pub const MASTER: usize = 47;
pub const HITSTO: usize = 48;
pub const N: usize = 49;

pub const NAMES: [&str; N] = [
    "DENSITY", "CHAOS", "TENSION", "SPACE", "TEMPO", "LANE", "MODE", "STEPS", "HITS", "ROTATE", "CHANCE", "ACCENT", "RATCHET", "NUDGE", "HUMAN", "SOURCE", "PITCH", "MATERIAL", "SIZE", "DAMP", "CHAOS", "LEVEL", "PAN", "REVERB", "RESONATOR", "MUTE", "SOLO", "RATE", "SCATTER", "SWELL", "SWING", "MORPH", "EDIT", "TRANSPORT", "ROOM", "DECAY", "TONE", "RESO ROOT", "RESO RING", "SCENE", "STORE", "MUTATE", "COPY A>B", "RECORD", "CLEAR REC", "KIT", "SEED", "MASTER", "HITS TO",
];

/// A control's range: in its own units, the step one click moves, how many steps if it is a choice, whether it is
/// a one-shot action, whether its values are whole numbers.
pub struct Spec {
    pub min: f32,
    pub max: f32,
    pub step: f32,
    pub steps: usize,
    pub action: bool,
    pub whole: bool,
}

const fn u() -> Spec {
    Spec { min: 0.0, max: 1.0, step: 0.02, steps: 0, action: false, whole: false }
}
const fn ch(n: usize) -> Spec {
    Spec { min: 0.0, max: (n - 1) as f32, step: 1.0, steps: n, action: false, whole: true }
}
const fn act() -> Spec {
    Spec { min: 0.0, max: 1.0, step: 1.0, steps: 0, action: true, whole: false }
}
const fn whole(min: f32, max: f32) -> Spec {
    Spec { min, max, step: 1.0, steps: 0, action: false, whole: true }
}

pub static SPECS: [Spec; N] = [
    u(),
    u(),
    u(),
    u(),
    whole(40.0, 240.0),
    ch(NL),
    ch(3),
    Spec { min: 1.0, max: 32.0, step: 1.0, steps: 32, action: false, whole: true },
    Spec { min: 0.0, max: 32.0, step: 1.0, steps: 33, action: false, whole: true },
    ch(32),
    u(),
    u(),
    u(),
    u(),
    u(),
    ch(NSRC),
    whole(-24.0, 24.0),
    u(),
    u(),
    u(),
    u(),
    u(),
    Spec { min: -1.0, max: 1.0, step: 0.05, steps: 0, action: false, whole: false },
    u(),
    u(),
    ch(2),
    ch(2),
    u(),
    u(),
    u(),
    u(),
    u(),
    ch(2),
    ch(2),
    u(),
    u(),
    u(),
    whole(-24.0, 24.0),
    u(),
    ch(NSCENES),
    act(),
    act(),
    act(),
    ch(2),
    act(),
    ch(KITS.len()),
    whole(1.0, 999.0),
    u(),
    ch(2),
];

// ------------------------------------------------------------------------------------------------ the look

pub const LIGHT: Pal = Pal { dark: false, bg: 0xebe7e0, fg: 0x1c1a18, dim: 0x6b655c, hair: 0xd5cfc4, acc: 0xc4501a, acc2: 0x2f6f5e, card: 0xdfd9cd, card2: 0xd0c8b8, chip: 0xdbd4c6, chip_t: 0x1c1a18, on: 0xc4501a, on_t: 0xebe7e0, mid: 0x9c9486, core: 0x1c1a18 };
pub const DARK: Pal = Pal { dark: true, bg: 0x0e0d0c, fg: 0xeee8dc, dim: 0x958d80, hair: 0x2a2724, acc: 0xff7a33, acc2: 0x5fd3b0, card: 0x1a1816, card2: 0x26231f, chip: 0x1c1a17, chip_t: 0xeee8dc, on: 0xff7a33, on_t: 0x0e0d0c, mid: 0x5f5a52, core: 0xeee8dc };

static PANELS: [Panel; 10] = [
    Panel { name: "HOME", width: W },
    Panel { name: "LANE", width: W },
    Panel { name: "FEEL", width: W },
    Panel { name: "SOURCE", width: W },
    Panel { name: "MIX", width: W },
    Panel { name: "TEXTURE", width: W },
    Panel { name: "GROOVE", width: W },
    Panel { name: "SPACE", width: W },
    Panel { name: "SCENES", width: W },
    Panel { name: "KIT", width: W },
];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 9] = [
    Page { name: "LANE", note: "Pick a lane (or strike its pad). Euclid spreads the hits evenly over the steps; chance rolls each step; texture is a cloud. Lanes of unequal length drift.", ctrls: &[LANE, MODE, STEPS, HITS, ROTATE], graph: g_lane },
    Page { name: "FEEL", note: "Chance thins the hits, accent and ratchet are how often a hit is strong or rolled, nudge lays the lane back, human makes every hit a little late.", ctrls: &[CHANCE, ACCENT, RATCHET, NUDGE, HUMAN], graph: g_feel },
    Page { name: "SOURCE", note: "What the lane strikes. The four dials are the source's own: a struck object's material, size, damping and chaos; a string's preparation; a spring's length.", ctrls: &[SOURCE, PITCH, MAT, SIZE, DAMP, GRIT], graph: g_source },
    Page { name: "MIX", note: "The lane's level and place, how much goes to the reverb and to the resonator bank, mute and solo.", ctrls: &[LEVEL, PAN, SEND, RESO, MUTE, SOLO], graph: g_mix },
    Page { name: "TEXTURE", note: "A texture lane strikes its source as a cloud: rate is strikes a second, scatter spreads pitch and place, swell breathes once round the lane's length.", ctrls: &[TEXRATE, SCATTER, SWELL, MODE], graph: g_texture },
    Page { name: "GROOVE", note: "Every lane has two rhythms, A and B. Morph hands steps from A to B one at a time; edit says which one the dials change.", ctrls: &[SWING, MORPH, EDIT, TRANSPORT, TEMPO], graph: g_groove },
    Page { name: "SPACE", note: "A reverb and a bank of four tuned resonators (root, fifth, octave, twelfth) for the lanes to ring into.", ctrls: &[ROOM, DECAY, TONE, RPITCH, RFB, SPACE], graph: g_space },
    Page { name: "SCENES", note: "Eight scenes hold everything. Store keeps the piece in the scene picked; mutate nudges the lane's rhythm; record writes struck pads into the steps.", ctrls: &[SCENE, STORE, MUTATE, COPY, REC, CLEAR], graph: g_scenes },
    Page { name: "KIT", note: "Ten kits, each a whole piece. Seed changes every roll of the dice; hits to sends each strike as a note to another app.", ctrls: &[KIT, SEED, MASTER, HITSTO], graph: g_kit },
];

macro_rules! pre {
    ($n:expr, $k:expr) => {
        Preset { name: $n, vals: &[(KIT, $k as f32 / 9.0)] }
    };
}

/// The first seven kits on HOME's chips (all ten are on KIT).
static PRESETS: [Preset; 7] = [pre!("FOUNDRY", 0), pre!("GLASS", 1), pre!("GEIGER", 2), pre!("TEMPLE", 3), pre!("PAPER", 4), pre!("SCRAP", 5), pre!("SPRING", 6)];

pub static SPEC: SlideSpec = SlideSpec { key: "foundry", title: "FOUNDRY", sub: "CASTING FLOOR", light: LIGHT, dark: DARK, wide: &WIDE, hero, pad: None, pad_box: HERO, macros: [DENSITY, CHAOS, TENSION, SPACE, TEMPO], presets: &PRESETS, pages: &PAGES };

const N_: Bl = Bl::Normal;

// ------------------------------------------------------------------------------------------------ live numbers

// a lane's row in `Live::lanes`
pub const F_LEN: usize = 0;
pub const F_CUR: usize = 1;
pub const F_MODE: usize = 2;
pub const F_AUD: usize = 3;
pub const F_MET: usize = 4;
pub const F_SRC: usize = 5;
pub const F_FLASH: usize = 6;
pub const F_SWELL: usize = 7;
pub const F_STEPS: usize = 8;
/// The header row (after the eight lanes).
pub const L_HEAD: usize = NL;
pub const H_SEL: usize = 0;
pub const H_RUN: usize = 1;
pub const H_EDITB: usize = 2;
pub const H_SCENES: usize = 3;
pub const H_SCENE: usize = 4;
pub const H_KIT: usize = 5;
pub const H_REC: usize = 6;
pub const H_DEN: usize = 7;
pub const H_CHAOS: usize = 8;
pub const H_TEN: usize = 9;
/// The selected lane's A and B rows over its length (1 = hit, 2 = accent, 3 = ratchet), then which side decides.
pub const L_A: usize = NL + 1;
pub const L_B: usize = NL + 2;
pub const L_WHO: usize = NL + 3;
/// The velocity and lateness of the selected lane's steps this cycle.
pub const L_VEL: usize = NL + 4;
pub const L_DEL: usize = NL + 5;

fn code(h: &gen::StepHit) -> f32 {
    if !h.hit {
        0.0
    } else if h.ratchet > 1 {
        3.0
    } else if h.accent {
        2.0
    } else {
        1.0
    }
}

pub fn live(app: &FoundryApp) -> Live {
    let m = &app.m;
    let sh = &app.sh;
    let running = app.clock.running();
    let c = Cond { density: m.density, chaos: m.chaos, tension: m.tension };
    let any_solo = m.lanes.iter().any(|l| l.solo);
    let mut lanes: Vec<Vec<f32>> = Vec::with_capacity(NL + 6);
    for l in 0..NL {
        let ln = &m.lanes[l];
        let len = lane_len(&ln.a, &ln.b, m.morph);
        let pos = sh.pos[l].load(Relaxed);
        let (cur, start) = if running && pos != u64::MAX { ((pos % len as u64) as f32, pos - pos % len as u64) } else { (-1.0, 0) };
        let flash = (1.0 - app.flash_age(l) as f32 / 12.0).clamp(0.0, 1.0);
        let aud = !ln.mute && (!any_solo || ln.solo);
        let mut row = vec![len as f32, cur, ln.mode as f32, aud as u8 as f32, sh.f(&sh.meter[l]), ln.src as f32, flash, ln.swell];
        for s in 0..len as u64 {
            row.push(code(&lane_step(&ln.a, &ln.b, m.morph, &c, ln.mode, m.seed, l, start + s, ln.rec, ln.rec_acc)));
        }
        lanes.push(row);
    }
    let stored = app.scenes.iter().enumerate().fold(0u32, |a, (i, s)| a | (s.is_some() as u32) << i);
    lanes.push(vec![app.sel as f32, running as u8 as f32, app.edit_b as u8 as f32, stored as f32, app.scene as f32, app.kit as f32, app.rec as u8 as f32, sh.f(&sh.cond[0]), sh.f(&sh.cond[1]), sh.f(&sh.cond[2])]);
    let ln = &m.lanes[app.sel];
    let calm = Cond { chaos: 0.0, ..c };
    let row = |g: &gen::Gen, side: u64| (0..g.steps as u64).map(|s| code(&gen::side_step(g, &calm, ln.mode, m.seed, app.sel, side, s))).collect::<Vec<f32>>();
    lanes.push(row(&ln.a, 0));
    lanes.push(row(&ln.b, 1));
    let len = lane_len(&ln.a, &ln.b, m.morph);
    lanes.push((0..len as u64).map(|s| (gen::unit(&[m.seed as u64, app.sel as u64, s, 9]) < m.morph) as u8 as f32).collect());
    let pos = sh.pos[app.sel].load(Relaxed);
    let start = if running && pos != u64::MAX { pos - pos % len as u64 } else { 0 };
    let hits: Vec<gen::StepHit> = (0..len as u64).map(|s| lane_step(&ln.a, &ln.b, m.morph, &c, ln.mode, m.seed, app.sel, start + s, ln.rec, ln.rec_acc)).collect();
    lanes.push(hits.iter().map(|h| if h.hit { h.vel } else { 0.0 }).collect());
    lanes.push(hits.iter().map(|h| h.delay).collect());
    let status = if app.status.is_empty() { format!("{} \u{b7} {}", KITS[app.kit], app.text(TEMPO)) } else { app.status.clone() };
    Live { meters: vec![("PEAK".into(), sh.f(&sh.peak))], lanes, status, running: Some(running), ..Default::default() }
}

fn f(ctx: &Ctx, lane: usize, k: usize) -> f32 {
    ctx.lanes.get(lane).and_then(|l| l.get(k)).copied().filter(|x| x.is_finite()).unwrap_or(0.0)
}

fn sel(ctx: &Ctx) -> usize {
    (f(ctx, L_HEAD, H_SEL) as usize).min(NL - 1)
}

fn src_name(s: usize) -> &'static str {
    SOURCES[s.min(NSRC - 1)]
}

// ------------------------------------------------------------------------------------------------ HOME

fn hero(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let s = sel(ctx);
    let rh = r.h as f32 / NL as f32;
    let x0 = r.x as f32 + 112.0;
    let cell = (r.w as f32 - 112.0 - 40.0) / 32.0;
    for l in 0..NL {
        let y = r.y as f32 + l as f32 * rh;
        let cy = y + rh * 0.5;
        let aud = f(ctx, l, F_AUD) > 0.5;
        let flash = f(ctx, l, F_FLASH);
        if l == s {
            Pen::new(c).rect(r.x as f32, y + 1.0, r.w as f32, rh - 2.0, p.card, 1.0, N_);
            Pen::new(c).rect(r.x as f32, y + 1.0, 3.0, rh - 2.0, p.acc, 1.0, N_);
        }
        let name = format!("{} {}", l + 1, src_name(f(ctx, l, F_SRC) as usize));
        txt(c, &name, r.x + 10, (cy + 5.0) as i32, Face::C14, if aud { p.fg } else { p.mid }, -1, 0.4);
        if flash > 0.0 {
            Pen::new(c).disc(r.x as f32 + 102.0, cy, 4.0, p.acc, flash, N_);
        }
        let len = (f(ctx, l, F_LEN) as usize).clamp(1, 32);
        let cur = f(ctx, l, F_CUR);
        if f(ctx, l, F_MODE) as u8 == M_TEXTURE {
            // the cloud: a band of grains that breathes with the swell
            let sw = f(ctx, l, F_SWELL);
            let w = cell * len as f32;
            for k in 0..60 {
                let u = hs(k as f32 + l as f32 * 61.0 + (ctx.secs * 4.0).floor());
                let v = hs(k as f32 * 3.1 + l as f32);
                let ph = (u + ctx.secs * 0.05).fract();
                let env = 1.0 - sw * 0.5 * (1.0 + (TAU * ph).cos());
                Pen::new(c).disc(x0 + u * w, cy + (v - 0.5) * (rh - 6.0) * env, 1.5 + env, if aud { p.acc2 } else { p.mid }, 0.35 + 0.5 * env, N_);
            }
        } else {
            for st in 0..len {
                let cx = x0 + (st as f32 + 0.5) * cell;
                let v = f(ctx, l, F_STEPS + st) as u8;
                let col = if !aud { p.mid } else if v >= 2 { p.acc } else { p.fg };
                if v == 0 {
                    Pen::new(c).disc(cx, cy, 1.5, p.mid, 0.8, N_);
                } else {
                    Pen::new(c).rect(cx - cell * 0.32, cy - rh * 0.3, cell * 0.64, rh * 0.6, col, if v >= 2 { 1.0 } else { 0.85 }, N_);
                    if v == 3 {
                        Pen::new(c).rect(cx - cell * 0.32, cy + rh * 0.34, cell * 0.64, 2.0, p.acc2, 1.0, N_);
                    }
                }
                if cur >= 0.0 && cur as usize == st {
                    Pen::new(c).ring(cx, cy, cell * 0.5, 1.5, p.acc2, 1.0, N_);
                }
            }
            // where the lane's length ends: the polymeter made visible
            Pen::new(c).rect(x0 + len as f32 * cell + 1.0, y + 4.0, 1.5, rh - 8.0, p.hair, 1.0, N_);
        }
        let met = f(ctx, l, F_MET).sqrt().clamp(0.0, 1.0);
        let mx = (r.x + r.w - 30) as f32;
        Pen::new(c).rect(mx, cy - 1.5, 26.0, 3.0, p.hair, 1.0, N_);
        Pen::new(c).rect(mx, cy - 1.5, 26.0 * met, 3.0, p.acc, 1.0, N_);
    }
    if ctx.running == Some(false) {
        txt(c, "STOPPED \u{b7} SELECT OR F3 PLAYS", r.x + r.w - 4, r.y - 4, Face::S14, p.acc, 1, 0.3);
    }
}

// ------------------------------------------------------------------------------------------------ the pages

fn g_lane(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let s = sel(ctx);
    let len = (f(ctx, s, F_LEN) as usize).clamp(1, 32);
    let (cx, cy, rad) = ((r.x + r.w / 2) as f32, (r.y + 70) as f32, 58.0);
    Pen::new(c).ring(cx, cy, rad, 1.0, p.hair, 1.0, N_);
    let texture = f(ctx, s, F_MODE) as u8 == M_TEXTURE;
    let mut pts = Vec::new();
    for st in 0..len {
        let a = -PI / 2.0 + st as f32 / len as f32 * TAU;
        let (x, y) = (cx + rad * a.cos(), cy + rad * a.sin());
        let v = f(ctx, s, F_STEPS + st) as u8;
        if v > 0 && !texture {
            pts.push((x, y));
            Pen::new(c).disc(x, y, if v >= 2 { 7.0 } else { 5.5 }, if v >= 2 { p.acc } else { p.fg }, 1.0, N_);
        } else {
            Pen::new(c).disc(x, y, 2.5, p.mid, 1.0, N_);
        }
        if f(ctx, s, F_CUR) as i32 == st as i32 && f(ctx, s, F_CUR) >= 0.0 {
            Pen::new(c).ring(x, y, 9.0, 1.5, p.acc2, 1.0, N_);
        }
    }
    if pts.len() > 2 {
        Pen::new(c).poly(&pts, p.acc, 0.15);
    }
    let cap_s = if texture { "A CLOUD, NO STEPS".to_string() } else { format!("{} \u{b7} {} OF {}", ctx.t(MODE), ctx.t(HITS), ctx.t(STEPS)) };
    cap(c, ctx, &cap_s, r.x, r.y + r.h - 4);
}

fn g_feel(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let vel = ctx.lanes.get(L_VEL).cloned().unwrap_or_default();
    let del = ctx.lanes.get(L_DEL).cloned().unwrap_or_default();
    let s = sel(ctx);
    let n = vel.len().max(1);
    let bw = r.w as f32 / n as f32;
    let base = (r.y + r.h - 28) as f32;
    Pen::new(c).rect(r.x as f32, base, r.w as f32, 1.0, p.hair, 1.0, N_);
    for (i, v) in vel.iter().enumerate() {
        let x = r.x as f32 + i as f32 * bw;
        Pen::new(c).rect(x + bw * 0.5 - 0.5, base - 120.0, 1.0, 120.0, p.hair, 0.6, N_);
        if *v > 0.0 {
            // how late the hit lands, drawn as a shift right inside its step
            let dx = del.get(i).copied().unwrap_or(0.0) * bw;
            let acc = f(ctx, s, F_STEPS + i) as u8 >= 2;
            Pen::new(c).rect(x + 1.0 + dx, base - 110.0 * v, (bw - 2.0).max(1.0), 110.0 * v, if acc { p.acc } else { p.fg }, 0.9, N_);
            if f(ctx, s, F_STEPS + i) as u8 == 3 {
                Pen::new(c).rect(x + 1.0 + dx, base + 4.0, (bw - 2.0).max(1.0), 3.0, p.acc2, 1.0, N_);
            }
        }
    }
    cap(c, ctx, &format!("CHANCE {} \u{b7} ACCENT {}", ctx.t(CHANCE), ctx.t(ACCENT)), r.x, r.y + r.h - 4);
}

fn g_source(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let src = ctx.step(SOURCE);
    let area = Rect::new(r.x, r.y + 4, r.w, r.h - 34);
    Pen::new(c).rect(area.x as f32, area.y as f32, area.w as f32, area.h as f32, p.card, 1.0, N_);
    if [S_BAR, S_PLATE, S_BOWL, S_SKIN].contains(&src) {
        // the modes of the shape on a log axis of three and a half octaves, each line as high as it rings long
        let ratios = mode_ratios(src);
        let mat = ctx.n(MAT);
        let k = 0.4 + 1.4 * (1.0 - mat);
        for (i, rt) in ratios.iter().enumerate() {
            let x = area.x as f32 + 8.0 + (rt.log2() / 5.5).min(1.0) * (area.w - 16) as f32;
            let h = (area.h - 12) as f32 * (ratios[0] / rt).powf(k).max(0.05);
            Pen::new(c).rect(x - 1.5, (area.y + area.h - 6) as f32 - h, 3.0, h, if i == 0 { p.acc } else { p.acc2 }, 1.0, N_);
        }
    } else {
        // how the strike dies away: size makes it longer, damp shorter
        let len = 0.15 + 0.85 * ctx.n(SIZE);
        let d = 1.0 - 0.8 * ctx.n(DAMP);
        let shape = move |u: f32| (-u * 6.0 / (len * d).max(0.05)).exp();
        let inner = Rect::new(area.x + 4, area.y + 6, area.w - 8, area.h - 12);
        fill_under(c, inner, 60, p.acc, 0.22, shape);
        plot(c, inner, 60, 2.0, p.acc, shape);
    }
    cap(c, ctx, &format!("{} \u{b7} {}", src_name(src), ctx.t(PITCH)), r.x, r.y + r.h - 4);
}

fn g_mix(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let s = sel(ctx);
    let bw = r.w as f32 / NL as f32;
    let base = (r.y + 120) as f32;
    for l in 0..NL {
        let m = f(ctx, l, F_MET).sqrt().clamp(0.0, 1.0);
        let h = 2.0 + 110.0 * m;
        let col = if l == s { p.acc } else if f(ctx, l, F_AUD) > 0.5 { p.fg } else { p.mid };
        Pen::new(c).rect(r.x as f32 + l as f32 * bw + 2.0, base - h, bw - 4.0, h, col, 0.85, N_);
        txt(c, &format!("{}", l + 1), (r.x as f32 + (l as f32 + 0.5) * bw) as i32, base as i32 + 18, Face::C14, if l == s { p.acc } else { p.dim }, 0, 0.0);
    }
    let ry = (r.y + r.h - 22) as f32;
    Pen::new(c).rect(r.x as f32, ry, r.w as f32, 2.0, p.hair, 1.0, N_);
    Pen::new(c).disc(r.x as f32 + ctx.n(PAN) * r.w as f32, ry + 1.0, 5.0, p.acc, 1.0, N_);
    cap(c, ctx, &format!("LANE {} \u{b7} PAN {}", s + 1, ctx.t(PAN)), r.x, r.y + r.h - 4);
}

fn g_texture(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let area = Rect::new(r.x, r.y + 4, r.w, r.h - 34);
    Pen::new(c).rect(area.x as f32, area.y as f32, area.w as f32, area.h as f32, p.card, 1.0, N_);
    let rate = tex_rate(ctx.n(TEXRATE));
    let n = (rate * 1.5).clamp(3.0, 120.0) as usize;
    let sc = ctx.n(SCATTER);
    let sw = ctx.n(SWELL);
    for k in 0..n {
        let u = hs(k as f32 * 1.7);
        let v = hs(k as f32 * 7.3 + 2.0);
        let env = 1.0 - sw * 0.5 * (1.0 + (TAU * u).cos());
        let y = area.y as f32 + area.h as f32 * 0.5 + (v - 0.5) * (area.h - 12) as f32 * (0.1 + 0.9 * sc);
        Pen::new(c).disc(area.x as f32 + 4.0 + u * (area.w - 8) as f32, y, 1.5 + 2.0 * env, p.acc2, 0.3 + 0.6 * env, N_);
    }
    plot(c, Rect::new(area.x + 4, area.y + 4, area.w - 8, 24), 40, 1.5, p.acc, move |u| 1.0 - sw * 0.5 * (1.0 + (TAU * u).cos()));
    let on = ctx.step(MODE) as u8 == M_TEXTURE;
    cap(c, ctx, &if on { format!("{} \u{b7} CLOUD ON", ctx.t(TEXRATE)) } else { "MODE IS NOT TEXTURE".to_string() }, r.x, r.y + r.h - 4);
}

fn g_groove(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    // the selected lane's A over B, and which of the two plays each step
    let a = ctx.lanes.get(L_A).cloned().unwrap_or_default();
    let b = ctx.lanes.get(L_B).cloned().unwrap_or_default();
    let who = ctx.lanes.get(L_WHO).cloned().unwrap_or_default();
    let editb = f(ctx, L_HEAD, H_EDITB) > 0.5;
    for (row, (v, name)) in [(&a, "A"), (&b, "B")].iter().enumerate() {
        let y = (r.y + 14 + row as i32 * 44) as f32;
        let mine = (row == 1) == editb;
        txt(c, name, r.x + 4, y as i32 + 12, Face::C14, if mine { p.acc } else { p.dim }, -1, 0.0);
        let n = v.len().max(1);
        let bw = (r.w - 24) as f32 / n as f32;
        for (i, x) in v.iter().enumerate() {
            let cx = r.x as f32 + 22.0 + i as f32 * bw;
            if *x > 0.0 {
                Pen::new(c).rect(cx + 1.0, y, (bw - 2.0).max(1.0), 18.0, if *x >= 2.0 { p.acc } else { p.fg }, 0.9, N_);
            } else {
                Pen::new(c).rect(cx + 1.0, y + 8.0, (bw - 2.0).max(1.0), 2.0, p.hair, 1.0, N_);
            }
        }
    }
    let n = who.len().max(1);
    let bw = (r.w - 24) as f32 / n as f32;
    let y = (r.y + 108) as f32;
    for (i, x) in who.iter().enumerate() {
        Pen::new(c).rect(r.x as f32 + 22.0 + i as f32 * bw + 1.0, y, (bw - 2.0).max(1.0), 10.0, if *x > 0.5 { p.acc2 } else { p.mid }, 1.0, N_);
    }
    cap(c, ctx, &format!("MORPH {} \u{b7} SWING {}", ctx.t(MORPH), ctx.t(SWING)), r.x, r.y + r.h - 4);
}

fn g_space(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let area = Rect::new(r.x, r.y + 4, r.w, r.h - 34);
    Pen::new(c).rect(area.x as f32, area.y as f32, area.w as f32, area.h as f32, p.card, 1.0, N_);
    let t60 = decay_secs(ctx.n(DECAY));
    let inner = Rect::new(area.x + 4, area.y + 6, area.w - 8, area.h - 12);
    // ten seconds across: the level falls 60 dB in T60
    let shape = move |u: f32| (-(u * 10.0) * 6.9 / t60).exp();
    fill_under(c, inner, 60, p.acc, 0.2, shape);
    plot(c, inner, 60, 2.0, p.acc, shape);
    // the resonator's four combs, at root, fifth, octave, twelfth on an octave axis
    let fb = ctx.n(RFB);
    for (i, rt) in [1.0f32, 1.5, 2.0, 3.0].iter().enumerate() {
        let x = inner.x as f32 + 20.0 + rt.log2() / 1.6 * (inner.w - 40) as f32;
        let h = 20.0 + 50.0 * fb;
        Pen::new(c).rect(x - 1.5, (inner.y + inner.h) as f32 - h, 3.0, h, p.acc2, 0.5 + 0.1 * i as f32, N_);
    }
    cap(c, ctx, &format!("RINGS {} \u{b7} ROOT {}", ctx.t(DECAY), ctx.t(RPITCH)), r.x, r.y + r.h - 4);
}

fn g_scenes(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let stored = f(ctx, L_HEAD, H_SCENES) as u32;
    let cur = f(ctx, L_HEAD, H_SCENE) as usize;
    let (cw, chh) = ((r.w - 12) as f32 / 4.0, 52.0);
    for i in 0..NSCENES {
        let x = r.x as f32 + (i % 4) as f32 * (cw + 4.0);
        let y = r.y as f32 + 6.0 + (i / 4) as f32 * (chh + 6.0);
        let on = stored >> i & 1 == 1;
        Pen::new(c).rect(x, y, cw, chh, if i == cur { p.acc } else if on { p.card2 } else { p.card }, 1.0, N_);
        txt(c, &format!("{}", i + 1), (x + cw / 2.0) as i32, (y + 32.0) as i32, Face::C24, if i == cur { p.on_t } else if on { p.fg } else { p.mid }, 0, 0.0);
    }
    let rec = f(ctx, L_HEAD, H_REC) > 0.5;
    cap(c, ctx, if rec { "RECORDING \u{b7} PLAY THE PADS" } else { "HOLD A SCENE PAD TO STORE" }, r.x, r.y + r.h - 4);
}

fn g_kit(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let k = f(ctx, L_HEAD, H_KIT) as usize;
    let rh = (r.h as f32) / KITS.len() as f32;
    for (i, name) in KITS.iter().enumerate() {
        let y = r.y as f32 + i as f32 * rh;
        if i == k {
            Pen::new(c).rect(r.x as f32, y, r.w as f32, rh - 1.0, p.acc, 1.0, N_);
        }
        txt(c, name, r.x + 8, (y + rh - 3.0) as i32, Face::C14, if i == k { p.on_t } else { p.dim }, -1, 0.5);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::play_kit::PlayHost;

    #[test]
    fn every_control_is_on_the_slide_and_named() {
        let mut on: Vec<usize> = SPEC.macros.to_vec();
        for pg in SPEC.pages {
            on.extend_from_slice(pg.ctrls);
        }
        for c in 0..N {
            assert!(on.contains(&c), "{} is on no page", NAMES[c]);
            assert!(!NAMES[c].is_empty());
        }
        assert_eq!(SPECS.len(), N);
    }

    #[test]
    fn every_control_sets_reads_back_and_resets() {
        let mut app = super::super::slide_test_app();
        for i in 0..N {
            if SPECS[i].action || i == KIT || i == SCENE || i == HITSTO {
                continue;
            }
            for want in [0.0f32, 1.0] {
                app.kit_set_norm(i, want);
                let got = app.kit_norm(i).unwrap();
                // HITS and ROTATE are capped by STEPS
                if (i == HITS || i == ROTATE) && want == 1.0 {
                    assert!(got > 0.0);
                    continue;
                }
                assert!((got - want).abs() < 0.02, "{} went to {got} for {want}", NAMES[i]);
            }
            let before = app.kit_value(i);
            app.kit_set_norm(i, 0.37);
            app.kit_reset(i);
            let after = app.kit_value(i);
            app.kit_set_norm(i, 0.81);
            app.kit_reset(i);
            assert_eq!(after, app.kit_value(i), "{}: a double tap lands on the same default (was {before})", NAMES[i]);
        }
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        use crate::app::App;
        let mut app = super::super::slide_test_app();
        let dir = std::env::temp_dir().join(format!("foundry-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn App, &SPEC, &dir);
    }
}
