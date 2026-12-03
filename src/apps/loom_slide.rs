//! Loom's slide, the "Warp" look: HOME is the loom itself, sixteen threads (the tracks) laid across two bars, each
//! thread woven with the notes of the pattern it is playing and a shuttle where it stands, so tracks of other
//! lengths are seen drifting against each other. TEMPO, TRACK and KEY hold the seven settings of `loom::mod`.
//! The sequencer's own editor (roll, tracks, song) is still there: L1 + R1 swaps between it and the slide.

use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::loom::model::{NOTE_NAMES, Q_NAMES, SCALES, STEP};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::shapes::*;
use crate::ui_kit::slide_kit::{Ctx, Page, Preset, SlideSpec, HERO, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::Face;
use std::f32::consts::TAU;

// The setting indices (the order of `LoomApp::controller_settings`; a test checks their names).
pub const TRACK: usize = 0;
pub const PATTERN: usize = 1;
pub const TEMPO: usize = 2;
pub const TRANSPOSE: usize = 3;
pub const LAUNCH: usize = 4;
pub const ROOT: usize = 5;
pub const SCALE: usize = 6;
pub const NAMES: [&str; 7] = ["Track", "Pattern", "Tempo", "Transpose", "Launch", "Root", "Scale"];

/// How many sixteenths of time the hero's threads span.
pub const WINDOW: f32 = 32.0;
/// A hero lane: pattern length, step it stands on, muted, selected, notes, then (start, length) in sixteenths.
pub const HEAD: usize = 5;
/// The detail lane (index 16): the selected track's edit pattern as (start, length, key) triples after the same head.
pub const DETAIL: usize = 16;

const N_: Bl = Bl::Normal;

pub const LIGHT: Pal = Pal { dark: false, bg: 0xf1ede4, fg: 0x1b2340, dim: 0x6a6f85, hair: 0xdcd8cc, acc: 0x2f4aa8, acc2: 0xc2452d, card: 0xe6e2d6, card2: 0xd8d3c4, chip: 0xdedacd, chip_t: 0x1b2340, on: 0x2f4aa8, on_t: 0xf1ede4, mid: 0x8d91a6, core: 0x1b2340 };
pub const DARK: Pal = Pal { dark: true, bg: 0x0d1020, fg: 0xe6e9f5, dim: 0x8e95b4, hair: 0x1f2440, acc: 0x7d96ff, acc2: 0xff7a59, card: 0x161a30, card2: 0x232948, chip: 0x1b2038, chip_t: 0xdfe3f4, on: 0x7d96ff, on_t: 0x0d1020, mid: 0x5f6690, core: 0xe6e9f5 };

static PANELS: [Panel; 4] = [Panel { name: "HOME", width: W }, Panel { name: "TEMPO", width: W }, Panel { name: "TRACK", width: W }, Panel { name: "KEY", width: W }];
static WIDE: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

static PAGES: [Page; 3] = [
    Page { name: "TEMPO", note: "How fast the shuttle runs, and when a pattern you launch takes the loom: now, on the beat, on the bar, or when the old one ends.", ctrls: &[TEMPO, LAUNCH], graph: g_tempo },
    Page { name: "TRACK", note: "Pick a thread and the pattern you are weaving on it. Transpose lifts that whole thread, up to four octaves either way.", ctrls: &[TRACK, PATTERN, TRANSPOSE], graph: g_track },
    Page { name: "KEY", note: "The root and the scale every scale-locked pad and the pitch keys are held to. The lit notes are the ones that stay.", ctrls: &[ROOT, SCALE], graph: g_key },
];

macro_rules! pre {
    ($n:expr, [$(($c:expr, $v:expr)),* $(,)?]) => { Preset { name: $n, vals: &[$(($c, $v)),*] } };
}

// Tempo 30..300 (120 is .333), Launch 0..5 (a bar is .4), Root 0..11, Scale 0..11.
static PRESETS: [Preset; 6] = [
    pre!("STEADY", [(TEMPO, 0.333), (LAUNCH, 0.4), (ROOT, 0.0), (SCALE, 0.0)]),
    pre!("SLOW WEAVE", [(TEMPO, 0.15), (LAUNCH, 0.8), (SCALE, 0.0909)]),
    pre!("DRIVE", [(TEMPO, 0.45), (LAUNCH, 0.2), (SCALE, 0.0909)]),
    pre!("MINOR HOUR", [(TEMPO, 0.28), (LAUNCH, 0.6), (ROOT, 0.1818), (SCALE, 0.1818)]),
    pre!("ROOM TO DRIFT", [(TEMPO, 0.25), (LAUNCH, 1.0), (SCALE, 0.7273)]),
    pre!("PENTA RUN", [(TEMPO, 0.40), (LAUNCH, 0.2), (ROOT, 0.4545), (SCALE, 0.8182)]),
];

pub static SPEC: SlideSpec = SlideSpec {
    key: "loom",
    title: "LOOM",
    sub: "WARP",
    light: LIGHT,
    dark: DARK,
    wide: &WIDE,
    hero: hero,
    pad: None,
    pad_box: HERO,
    macros: [TEMPO, TRACK, PATTERN, TRANSPOSE, ROOT],
    presets: &PRESETS,
    pages: &PAGES,
};

struct Lane<'a> {
    len: f32,
    pos: f32,
    muted: bool,
    selected: bool,
    notes: &'a [f32],
}

fn lane<'a>(ctx: &'a Ctx, i: usize) -> Option<Lane<'a>> {
    let f = ctx.lanes.get(i)?;
    if f.len() < HEAD {
        return None;
    }
    let n = (f[4] as usize).min((f.len() - HEAD) / if i == DETAIL { 3 } else { 2 });
    Some(Lane { len: f[0].max(1.0), pos: f[1], muted: f[2] > 0.5, selected: f[3] > 0.5, notes: &f[HEAD..HEAD + n * if i == DETAIL { 3 } else { 2 }] })
}

/// Fills a lane for the picture: `notes` as (tick, length, key).
pub fn fill_lane(len: u16, pos: i32, muted: bool, selected: bool, notes: impl Iterator<Item = (u32, u32, u8)>, detail: bool) -> Vec<f32> {
    let mut v = vec![len as f32, pos.max(0) as f32, muted as u8 as f32, selected as u8 as f32, 0.0];
    let mut n = 0;
    for (tick, l, key) in notes.take(64) {
        v.push(tick as f32 / STEP as f32);
        v.push(l as f32 / STEP as f32);
        if detail {
            v.push(key as f32);
        }
        n += 1;
    }
    v[4] = n as f32;
    v
}

fn hero(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let (x0, x1) = (r.x as f32 + 10.0, (r.x + r.w) as f32 - 10.0);
    let (y0, y1) = (r.y as f32 + 30.0, (r.y + r.h) as f32 - 6.0);
    let rh = (y1 - y0) / 16.0;
    let sx = |s: f32| x0 + s / WINDOW * (x1 - x0);
    // bar lines: the weave's selvedge every sixteen sixteenths
    for k in 0..=2 {
        Pen::new(c).rect(sx(k as f32 * 16.0) - 0.5, y0 - 4.0, 1.0, y1 - y0 + 6.0, p.hair, 1.0, N_);
    }
    for t in 0..16 {
        let Some(l) = lane(ctx, t) else { continue };
        let y = y0 + t as f32 * rh + rh / 2.0;
        let live = if l.muted { 0.3 } else { 1.0 };
        let (thread, bead) = if l.selected { (p.acc2, p.acc2) } else { (p.mid, p.acc) };
        Pen::new(c).rect(x0, y - 0.5, x1 - x0, 1.0, thread, 0.55 * live, N_);
        // the pattern repeats along the thread until the window is full
        let mut base = 0.0;
        while base < WINDOW {
            for n in l.notes.chunks(2) {
                let (s, ln) = (base + n[0], n[1].max(0.5));
                if s >= WINDOW {
                    continue;
                }
                let w = (sx(s + ln.min(WINDOW - s)) - sx(s) - 1.0).max(2.0);
                Pen::new(c).rect(sx(s), y - rh / 2.0 + 1.5, w, rh - 3.0, bead, live, N_);
            }
            base += l.len;
        }
        // where the pattern starts over, a small tick
        let mut b = l.len;
        while b < WINDOW {
            Pen::new(c).rect(sx(b) - 0.5, y - rh / 2.0 + 0.5, 1.0, rh - 1.0, thread, 0.6 * live, N_);
            b += l.len;
        }
        // the shuttle
        let at = sx(l.pos.min(WINDOW - 0.5));
        if !l.muted {
            Pen::new(c).disc(at, y, rh * 0.62, p.fg, 0.9, N_);
        }
    }
    let t = ctx.step(TRACK);
    let patt = ctx.step(PATTERN);
    cap(c, ctx, &format!("TRACK {} \u{b7} PATTERN {} \u{b7} {} BPM", t + 1, patt + 1, ctx.t(TEMPO)), r.x + 8, r.y + 16);
    if ctx.running == Some(false) {
        txt(c, "STOPPED \u{b7} START RUNS THE LOOM", r.x + r.w - 8, r.y + 16, Face::S14, p.acc2, 1, 0.8);
    }
}

fn g_tempo(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let beat = ctx.meter("Beat");
    let on = (beat.floor() as i32).rem_euclid(4) as usize;
    let pulse = 1.0 - beat.fract();
    for k in 0..4 {
        let cx = r.x as f32 + 28.0 + k as f32 * 52.0;
        let cy = r.y as f32 + 44.0;
        if ctx.running != Some(false) && k == on {
            Pen::new(c).disc(cx, cy, 14.0 + 4.0 * pulse, if k == 0 { p.acc2 } else { p.acc }, 1.0, N_);
        } else {
            Pen::new(c).ring(cx, cy, 13.0, 2.0, p.mid, 1.0, N_);
        }
    }
    txt(c, &format!("{} BPM", ctx.t(TEMPO)), r.x, r.y + 100, Face::M14, p.fg, -1, 0.0);
    // the launch ruler: where a queued pattern takes the loom
    let q = ctx.step(LAUNCH);
    let ry = (r.y + 140) as f32;
    Pen::new(c).rect(r.x as f32, ry, r.w as f32, 2.0, p.mid, 1.0, N_);
    for i in 0..Q_NAMES.len() {
        let x = r.x as f32 + 6.0 + i as f32 * (r.w as f32 - 12.0) / 5.0;
        Pen::new(c).disc(x, ry + 1.0, if i == q { 6.0 } else { 3.0 }, if i == q { p.acc2 } else { p.mid }, 1.0, N_);
    }
    cap(c, ctx, &format!("LAUNCH {}", Q_NAMES[q.min(5)]), r.x, r.y + r.h - 4);
}

fn g_track(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let area = Rect::new(r.x, r.y + 8, r.w, r.h - 44);
    Pen::new(c).rect(area.x as f32, area.y as f32, area.w as f32, area.h as f32, p.card, 1.0, N_);
    if let Some(l) = lane(ctx, DETAIL) {
        let (mut lo, mut hi) = (127.0f32, 0.0f32);
        for n in l.notes.chunks(3) {
            lo = lo.min(n[2]);
            hi = hi.max(n[2]);
        }
        let span = (hi - lo).max(11.0);
        let rh = (area.h as f32 - 8.0) / (span + 1.0);
        for n in l.notes.chunks(3) {
            let x = area.x as f32 + 4.0 + n[0] / l.len * (area.w as f32 - 8.0);
            let w = (n[1] / l.len * (area.w as f32 - 8.0) - 1.0).max(2.0);
            let y = area.y as f32 + 4.0 + (hi - n[2]) / span * (area.h as f32 - 8.0 - rh);
            Pen::new(c).rect(x, y, w, rh.max(3.0), if l.muted { p.mid } else { p.acc }, 1.0, N_);
        }
        let px = area.x as f32 + 4.0 + (l.pos / l.len).clamp(0.0, 1.0) * (area.w as f32 - 8.0);
        Pen::new(c).rect(px - 0.5, area.y as f32, 1.5, area.h as f32, p.acc2, 0.9, N_);
    }
    cap(c, ctx, &format!("T{} \u{b7} PAT {} \u{b7} {}", ctx.step(TRACK) + 1, ctx.step(PATTERN) + 1, ctx.t(TRANSPOSE)), r.x, r.y + r.h - 4);
}

fn g_key(c: &mut Canvas, ctx: &Ctx, r: Rect) {
    let p = &ctx.pal;
    let (cx, cy) = (r.x as f32 + r.w as f32 / 2.0, r.y as f32 + 80.0);
    let root = ctx.step(ROOT) % 12;
    let mask = SCALES[ctx.step(SCALE).min(SCALES.len() - 1)].1;
    for i in 0..12 {
        let a = i as f32 / 12.0 * TAU - TAU / 4.0;
        let inside = mask >> ((i + 12 - root) % 12) & 1 == 1;
        let (x, y) = (cx + 50.0 * a.cos(), cy + 50.0 * a.sin());
        if i == root {
            Pen::new(c).disc(x, y, 9.0, p.acc2, 1.0, N_);
        } else if inside {
            Pen::new(c).disc(x, y, 6.0, p.acc, 1.0, N_);
        } else {
            Pen::new(c).disc(x, y, 2.5, p.mid, 0.8, N_);
        }
        txt(c, NOTE_NAMES[i], (cx + 78.0 * a.cos()) as i32, (cy + 78.0 * a.sin()) as i32 + 5, Face::M14, if inside { p.fg } else { p.dim }, 0, 0.0);
    }
    cap(c, ctx, &format!("{} {}", NOTE_NAMES[root], SCALES[ctx.step(SCALE).min(SCALES.len() - 1)].0.to_uppercase()), r.x, r.y + r.h - 4);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_indices_name_looms_own_settings() {
        let app = super::super::loom::slide_test_app();
        let rows = crate::app::App::controller_settings(&app).unwrap();
        for (i, n) in NAMES.iter().enumerate() {
            assert_eq!(rows[i].label, *n, "control {i}");
        }
    }

    #[test]
    fn the_slide_does_what_every_slide_does() {
        use crate::app::App;
        let mut app = super::super::loom::slide_test_app();
        let dir = std::env::temp_dir().join(format!("loom-slide-{}", std::process::id()));
        app.set_slide_dir(dir.clone());
        crate::ui_kit::slide_kit::conformance::run(&mut app as &mut dyn App, &SPEC, &dir);
    }
}
