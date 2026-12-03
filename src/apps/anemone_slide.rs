//! Anemone's slide, the "Tentacles" look: HOME is the focused shape's orbit (its notes on their rings, its triggers on the
//! boundary, a flare where one fires), the eight shapes as little rosettes to tap, and four keys (RUN, STOP ALL, BELL,
//! RANDOM). Then RHYTHM, TURN, NOTES and VOICE hold the shape's own controls. The controls are `bloom.rs`'s play-kit
//! controls (the focused shape's); nothing here changes the sound.

use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Page, Preset, SlideSpec, HERO, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::{self, Face};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

// `bloom.rs`'s play-kit control indices (`C_*` there).
pub const SPEED: usize = 0;
pub const TURN: usize = 1;
pub const CHANCE: usize = 2;
pub const FAN: usize = 3;
pub const TIMBRE: usize = 4;
pub const HARMONICS: usize = 5;
pub const DECAY: usize = 6;
pub const TWIST: usize = 7;
pub const DOTS: usize = 8;
pub const TRIGGERS: usize = 9;
pub const PATTERN: usize = 10;
pub const ENGINE: usize = 11;
pub const SCALE: usize = 12;
pub const ROOT: usize = 13;
pub const RANDOM: usize = 14;
pub const SHAPE: usize = 15;
pub const CONTROLS: usize = 16;

// The lanes `BloomApp::slide_live` hands the pictures.
pub const L_META: usize = 0; // shape, running, triggers, notes, bell age
pub const L_OUTER: usize = 1; // x, y, active, lit per trigger
pub const L_INNER: usize = 2; // x, y, lit, height per note
pub const L_RUN: usize = 3; // running, per shape
pub const L_COUNTS: usize = 4; // notes per shape (8), then triggers per shape (8)
pub const L_FLASH_O: usize = 5;
pub const L_FLASH_D: usize = 6;
pub const L_SCALE: usize = 7; // 12 semitones in the scale (from the root), then the root

const N_: Bl = Bl::Normal;

pub const LIGHT: Pal = Pal { dark: false, bg: 0xfaf0ee, fg: 0x32101f, dim: 0x84616f, hair: 0xe8d3d6, acc: 0xc4305f, acc2: 0x0d8a77, card: 0xf2e1e2, card2: 0xe7cfd3, chip: 0xefdcde, chip_t: 0x32101f, on: 0xc4305f, on_t: 0xfaf0ee, mid: 0xb58b98, core: 0x32101f };
pub const DARK: Pal = Pal { dark: true, bg: 0x130910, fg: 0xf7e9ee, dim: 0xb19aa6, hair: 0x35212c, acc: 0xff8fb0, acc2: 0x7fe8d0, card: 0x211219, card2: 0x33202a, chip: 0x2a1822, chip_t: 0xf7e9ee, on: 0xff8fb0, on_t: 0x130910, mid: 0x8a6878, core: 0xf7e9ee };

static PANELS: [Panel; 5] = [Panel { name: "HOME", width: W }, Panel { name: "RHYTHM", width: W }, Panel { name: "TURN", width: W }, Panel { name: "NOTES", width: W }, Panel { name: "VOICE", width: W }];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 4] = [
    Page { name: "RHYTHM", note: "Speed turns the note dots round their rings. Dots are the notes, triggers are the points on the boundary that sound a note when a dot crosses them; chance lets some crossings pass.", ctrls: &[SPEED, DOTS, TRIGGERS, CHANCE, PATTERN], graph: g_rhythm },
    Page { name: "TURN", note: "Turn the triggers round the boundary, fan the dots apart, twist every other ring. Each move changes which crossings sound, and when.", ctrls: &[TURN, FAN, TWIST], graph: g_turn },
    Page { name: "NOTES", note: "The scale and its root: the dots' heights are snapped to these notes, lit on the ring.", ctrls: &[SCALE, ROOT], graph: g_notes },
    Page { name: "VOICE", note: "The voice that plays the shape: its engine, how bright and how rich it is, and how long a note rings.", ctrls: &[ENGINE, HARMONICS, TIMBRE, DECAY], graph: g_voice },
];

macro_rules! pre {
    ($n:expr, [$(($c:expr, $v:expr)),* $(,)?]) => { Preset { name: $n, vals: &[$(($c, $v)),*] } };
}

// Speed 0.02..4 Hz (0.04 is 0.18), dots 2..32, triggers 1..8, the rest 0..1; the three offsets are -1..1 turns on 0..1.
static PRESETS: [Preset; 6] = [
    pre!("OPEN", [(SPEED, 0.04), (DOTS, 0.17), (TRIGGERS, 0.57), (CHANCE, 1.0), (TIMBRE, 0.5), (DECAY, 0.5), (TURN, 0.52), (FAN, 0.555), (TWIST, 0.625)]),
    pre!("TIDE", [(SPEED, 0.02), (DOTS, 0.3), (TRIGGERS, 0.43), (CHANCE, 0.9), (TIMBRE, 0.35), (DECAY, 0.8), (TURN, 0.5), (FAN, 0.65), (TWIST, 0.5)]),
    pre!("SWARM", [(SPEED, 0.12), (DOTS, 0.75), (TRIGGERS, 0.85), (CHANCE, 0.6), (TIMBRE, 0.7), (DECAY, 0.25), (TURN, 0.6), (FAN, 0.8), (TWIST, 0.7)]),
    pre!("SPARSE", [(SPEED, 0.06), (DOTS, 0.1), (TRIGGERS, 0.15), (CHANCE, 0.5), (TIMBRE, 0.6), (DECAY, 0.9), (TURN, 0.5), (FAN, 0.5), (TWIST, 0.5)]),
    pre!("SHIMMER", [(SPEED, 0.09), (DOTS, 0.5), (TRIGGERS, 0.7), (CHANCE, 0.8), (TIMBRE, 0.9), (DECAY, 0.35), (TURN, 0.55), (FAN, 0.6), (TWIST, 0.8)]),
    pre!("DEEP", [(SPEED, 0.03), (DOTS, 0.2), (TRIGGERS, 0.3), (CHANCE, 1.0), (TIMBRE, 0.15), (DECAY, 0.95), (TURN, 0.45), (FAN, 0.5), (TWIST, 0.4)]),
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "anemone",
    title: "ANEMONE",
    sub: "TENTACLES",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero,
    pad: None,
    pad_box: HERO,
    macros: [SPEED, DOTS, TRIGGERS, CHANCE, TIMBRE],
    presets: &PRESETS,
    pages: &PAGES,
};

// ------------------------------------------------------------------------------------------------ HOME's keys

/// The orbit and the keys on HOME, in window pixels.
pub const ORBIT_C: (f32, f32, f32) = (107.0, 179.0, 72.0);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Key {
    Orbit,
    Tile(usize),
    Run,
    StopAll,
    Bell,
    Random,
}

pub fn tile_rect(i: usize) -> Rect {
    Rect::new(420 + (i as i32 % 4) * 89, 102 + (i as i32 / 4) * 58, 85, 54)
}

pub fn button_rect(k: usize) -> Rect {
    Rect::new(420 + k as i32 * 90, 222, 86, 34)
}

pub fn key_at(x: f32, y: f32) -> Option<Key> {
    for i in 0..8 {
        if tile_rect(i).contains(x, y) {
            return Some(Key::Tile(i));
        }
    }
    for (k, key) in [Key::Run, Key::StopAll, Key::Bell, Key::Random].into_iter().enumerate() {
        if button_rect(k).contains(x, y) {
            return Some(key);
        }
    }
    let (cx, cy, r) = ORBIT_C;
    ((x - cx).hypot(y - cy) <= r + 6.0).then_some(Key::Orbit)
}

// ------------------------------------------------------------------------------------------------ small helpers

fn lane(ctx: &Ctx, i: usize) -> &[f32] {
    ctx.lanes.get(i).map(|v| v.as_slice()).unwrap_or(&[])
}

fn at(l: &[f32], i: usize) -> f32 {
    l.get(i).copied().unwrap_or(0.0)
}

fn mix(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let ch = |s: u32| {
        let (x, y) = (((a >> s) & 255) as f32, ((b >> s) & 255) as f32);
        ((x + (y - x) * t).round() as u32) & 255
    };
    ch(16) << 16 | ch(8) << 8 | ch(0)
}

/// The warm colour of a note that is high, against `acc` for a low one.
fn gold(ctx: &Ctx) -> u32 {
    if ctx.pal.dark {
        0xffc46b
    } else {
        0xb7791f
    }
}

fn running(ctx: &Ctx) -> bool {
    at(lane(ctx, L_META), 1) > 0.5
}

/// The focused shape's orbit: the boundary, a spiral through the notes, the triggers on the boundary and the notes on
/// their rings, a flare where one just fired, and the bell as one slow ring out from the middle.
fn orbit(c: &mut Canvas, ctx: &Ctx, cx: f32, cy: f32, r: f32) {
    let p = &ctx.pal;
    let live = if running(ctx) { 1.0 } else { 0.55 };
    let outer = lane(ctx, L_OUTER);
    let inner = lane(ctx, L_INNER);
    let (fo, fd) = (lane(ctx, L_FLASH_O), lane(ctx, L_FLASH_D));
    let hot = gold(ctx);
    let bell = at(lane(ctx, L_META), 4);
    let mut pen = Pen::new(c);
    pen.disc(cx, cy, r + 4.0, p.card, 1.0, N_);
    pen.ring(cx, cy, r, 2.0, p.mid, live, N_);
    if bell < 9.0 {
        let t = bell / 9.0;
        pen.ring(cx, cy, 6.0 + t * r, 2.0 + t * 5.0, p.acc2, 0.5 * (1.0 - t) * (1.0 - t), N_);
    }
    let pts: Vec<(f32, f32)> = inner.chunks(4).filter(|d| d.len() == 4).map(|d| (cx + d[0] * r, cy + d[1] * r)).collect();
    pen.polyline(&pts, 1.2, p.mid, 0.55 * live);
    for (o, d) in outer.chunks(4).enumerate().filter(|(_, d)| d.len() == 4) {
        let (px, py) = (cx + d[0] * r, cy + d[1] * r);
        let flash = at(fo, o).clamp(0.0, 1.0);
        if d[2] > 0.5 {
            pen.line(cx, cy, px, py, 1.0, p.acc, 0.15 + 0.5 * flash, N_);
            if flash > 0.0 {
                pen.ring(px, py, 6.0 + (1.0 - flash) * 14.0, 2.0, hot, 0.7 * flash, N_);
            }
            pen.disc(px, py, 5.0, p.acc, live, N_);
        } else {
            pen.ring(px, py, 4.0, 1.5, p.mid, 0.8, N_);
        }
    }
    let n = inner.len() / 4;
    for (d, v) in inner.chunks(4).enumerate().filter(|(_, v)| v.len() == 4) {
        let (px, py) = (cx + v[0] * r, cy + v[1] * r);
        let col = mix(p.acc, hot, v[3]);
        let flash = at(fd, d).clamp(0.0, 1.0);
        if flash > 0.0 {
            pen.disc(px, py, 9.0 * flash + 4.0, hot, 0.4 * flash, N_);
        }
        pen.disc(px, py, if n > 16 { 2.6 } else { 3.6 }, col, live, N_);
    }
}

/// Shape `i` as a rosette: a ring with one bead per note.
fn rosette(c: &mut Canvas, ctx: &Ctx, i: usize, cx: f32, cy: f32, r: f32) {
    let p = &ctx.pal;
    let counts = lane(ctx, L_COUNTS);
    let notes = (at(counts, i) as usize).clamp(2, 32);
    let on = at(lane(ctx, L_RUN), i) > 0.5;
    let col = if on { p.acc } else { p.mid };
    let mut pen = Pen::new(c);
    pen.ring(cx, cy, r, 1.5, col, 1.0, N_);
    for k in 0..notes {
        let a = k as f32 / notes as f32 * TAU - FRAC_PI_2;
        let rr = r * (0.35 + 0.65 * (k as f32 + 1.0) / notes as f32);
        pen.disc(cx + rr * a.cos(), cy + rr * a.sin(), if notes > 16 { 1.2 } else { 1.8 }, col, 1.0, N_);
    }
}

fn button(c: &mut Canvas, ctx: &Ctx, r: Rect, label: &str, on: bool) {
    let p = &ctx.pal;
    Pen::new(c).rect(r.x as f32, r.y as f32, r.w as f32, r.h as f32, if on { p.acc } else { p.chip }, 1.0, N_);
    txt(c, label, r.x + r.w / 2, r.y + r.h / 2 + 5, Face::S14, if on { p.on_t } else { p.chip_t }, 0, 0.3);
}

// ------------------------------------------------------------------------------------------------ HOME

fn hero(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let meta = lane(ctx, L_META);
    let (cx, cy, rad) = ORBIT_C;
    orbit(c, ctx, cx, cy, rad);
    let focus = at(meta, 0) as usize;
    let on = running(ctx);

    // what the shape is, in words, between the orbit and the tiles
    let x = r.x + 176;
    txt(c, &format!("SHAPE {} OF 8", focus + 1), x, r.y + 18, Face::M14, p.dim, -1, 0.6);
    txt(c, &ui_kit::elide(&ctx.status.to_uppercase(), Face::C24, 0.0, 210), x, r.y + 46, Face::C24, p.fg, -1, 0.0);
    txt(c, &format!("{} NOTES \u{b7} {} TRIGGERS", at(meta, 3) as usize, at(meta, 2) as usize), x, r.y + 70, Face::M14, p.dim, -1, 0.0);
    let rows = [("SPEED", SPEED), ("SCALE", SCALE), ("VOICE", ENGINE)];
    for (k, (name, ctrl)) in rows.iter().enumerate() {
        let y = r.y + 98 + k as i32 * 24;
        txt(c, name, x, y, Face::M14, p.dim, -1, 0.6);
        let value = if *ctrl == SCALE { format!("{} {}", ctx.t(ROOT), ctx.t(SCALE)) } else { ctx.t(*ctrl).to_string() };
        txt(c, &ui_kit::elide(&value.to_uppercase(), Face::S14, 0.0, 130), x + 64, y, Face::S14, p.fg, -1, 0.0);
    }
    if !on {
        txt(c, "STOPPED \u{b7} TAP THE ORBIT", x, r.y + 166 - 6, Face::S14, p.acc2, -1, 0.4);
    }

    // the eight shapes
    for i in 0..8 {
        let t = tile_rect(i);
        let sel = i == focus;
        {
            let mut pen = Pen::new(c);
            pen.rect(t.x as f32, t.y as f32, t.w as f32, t.h as f32, if sel { p.card2 } else { p.card }, 1.0, N_);
            if sel {
                pen.rect(t.x as f32, (t.y + t.h) as f32 - 3.0, t.w as f32, 3.0, p.acc2, 1.0, N_);
            }
        }
        txt(c, &format!("{}", i + 1), t.x + 10, t.y + 34, Face::C24, if sel { p.fg } else { p.dim }, -1, 0.0);
        rosette(c, ctx, i, (t.x + 56) as f32, (t.y + 25) as f32, 18.0);
    }
    for (k, (label, lit)) in [(if on { "STOP" } else { "RUN" }, on), ("STOP ALL", false), ("BELL", at(meta, 4) < 3.0), ("RANDOM", false)].into_iter().enumerate() {
        button(c, ctx, button_rect(k), label, lit);
    }
}

// ------------------------------------------------------------------------------------------------ the pages

fn g_rhythm(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    orbit(c, ctx, (r.x + r.w / 2) as f32, (r.y + r.h / 2 - 6) as f32, 74.0);
    let meta = lane(ctx, L_META);
    txt(c, &format!("{} \u{b7} {}", at(meta, 3) as usize, at(meta, 2) as usize), r.x + r.w / 2, r.y + r.h - 2, Face::M14, ctx.pal.dim, 0, 0.4);
}

fn g_turn(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let (cx, cy) = ((r.x + r.w / 2) as f32, (r.y + r.h / 2 - 4) as f32);
    orbit(c, ctx, cx, cy, 58.0);
    // a protractor round the boundary: a tick every 15 degrees, the trigger turn swept from the top as a gold arc
    {
        let mut pen = Pen::new(c);
        for k in 0..24 {
            let a = k as f32 / 24.0 * TAU;
            let (s, co) = (a.sin(), a.cos());
            let (r0, r1) = (68.0, if k % 6 == 0 { 76.0 } else { 72.0 });
            pen.line(cx + r0 * co, cy + r0 * s, cx + r1 * co, cy + r1 * s, 1.0, p.mid, 1.0, N_);
        }
        let turn = ctx.n(TURN) * 2.0 - 1.0;
        if turn.abs() > 0.01 {
            pen.arc(cx, cy, 64.0, 3.0, -FRAC_PI_2, -FRAC_PI_2 + turn * TAU, gold(ctx));
        }
    }
    txt(c, &format!("TURN {}", ctx.t(TURN).to_uppercase()), r.x + r.w / 2, r.y + r.h - 2, Face::M14, p.dim, 0, 0.4);
}

fn g_notes(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let sc = lane(ctx, L_SCALE);
    let (cx, cy, rad) = ((r.x + r.w / 2) as f32, (r.y + r.h / 2 - 8) as f32, 62.0);
    let pos = |k: usize| {
        let a = k as f32 / 12.0 * TAU - FRAC_PI_2;
        (cx + rad * a.cos(), cy + rad * a.sin())
    };
    let lit: Vec<usize> = (0..12).filter(|k| at(sc, *k) > 0.5).collect();
    let poly: Vec<(f32, f32)> = lit.iter().map(|k| pos(*k)).collect();
    let mut pen = Pen::new(c);
    pen.ring(cx, cy, rad, 1.0, p.hair, 1.0, N_);
    if poly.len() >= 3 {
        pen.poly(&poly, p.acc, 0.18);
        let mut closed = poly.clone();
        closed.push(poly[0]);
        pen.polyline(&closed, 1.5, p.acc, 0.8);
    }
    for k in 0..12 {
        let (x, y) = pos(k);
        if at(sc, k) > 0.5 {
            pen.disc(x, y, if k == 0 { 8.0 } else { 5.5 }, if k == 0 { gold(ctx) } else { p.acc }, 1.0, N_);
        } else {
            pen.ring(x, y, 3.5, 1.5, p.mid, 1.0, N_);
        }
    }
    txt(c, &format!("{} {}", ctx.t(ROOT), ctx.t(SCALE)).to_uppercase(), r.x + r.w / 2, r.y + r.h - 2, Face::M14, p.dim, 0, 0.4);
}

fn g_voice(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    // the note's ring-out above, its harmonics below
    let env = Rect::new(r.x, r.y + 4, r.w, 66);
    let k = 1.5 + (1.0 - ctx.n(DECAY)) * 9.0;
    fill_under(c, env, 40, p.acc, 0.2, |u| (-u * k).exp());
    plot(c, env, 40, 2.0, p.acc, |u| (-u * k).exp());
    let bars = Rect::new(r.x, r.y + 84, r.w, 66);
    let (rich, bright) = (ctx.n(HARMONICS), ctx.n(TIMBRE));
    let mut pen = Pen::new(c);
    for i in 0..8 {
        let w = r.w as f32 / 8.0;
        let amp = (1.0 / (i as f32 + 1.0)).powf(2.2 - 1.8 * bright) * (0.35 + 0.65 * rich.max(if i == 0 { 1.0 } else { 0.0 }));
        let h = (amp.clamp(0.02, 1.0) * bars.h as f32).max(2.0);
        pen.rect(bars.x as f32 + i as f32 * w + 3.0, (bars.y + bars.h) as f32 - h, w - 6.0, h, if i == 0 { gold(ctx) } else { p.acc2 }, 1.0, N_);
    }
    cap(c, ctx, &format!("{} \u{b7} RING {}", ctx.t(ENGINE).to_uppercase(), ctx.t(DECAY)), r.x, r.y + r.h - 2);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_slide_names_every_kit_control() {
        use crate::app::play_kit::PlayHost;
        let app = super::super::slide_test_app();
        assert_eq!(PlayHost::kit_control_count(&app), CONTROLS);
        for i in [SPEED, DOTS, TRIGGERS, SCALE, ROOT, ENGINE] {
            assert!(!PlayHost::kit_label(&app, i).is_empty());
        }
    }

    #[test]
    fn home_keys_do_not_overlap() {
        for i in 0..8 {
            assert_eq!(key_at((tile_rect(i).x + 5) as f32, (tile_rect(i).y + 5) as f32), Some(Key::Tile(i)));
        }
        assert_eq!(key_at(button_rect(3).x as f32 + 4.0, button_rect(3).y as f32 + 4.0), Some(Key::Random));
        assert_eq!(key_at(ORBIT_C.0, ORBIT_C.1), Some(Key::Orbit));
        assert_eq!(key_at(300.0, 150.0), None);
        let _ = PI;
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        use crate::app::App;
        let mut app = super::super::slide_test_app();
        let dir = std::env::temp_dir().join(format!("anemone-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn App, &SPEC, &dir);
    }
}
