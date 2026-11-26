//! COLOSSUS on the wide canvas: seven panels of 704 px, PLAY, OSC, FILTER, F-ENV, A-ENV, TOUCH and GLOBAL. Each panel
//! shows both layers at once (layer I in the left two columns, layer II in the right two), so the two can be compared
//! and set side by side; the old picture had to flip between a view and four pages for that. All 95 controls are on a
//! slider or a button of 48 px or more, a finger held still on a slider drops into fine adjust (`ui_kit::fine`) and
//! every graph is live. What is drawn and what answers a touch come from the one list `build` returns
//! (`ui_kit::wide_kit`), so they cannot drift apart. The old 800 x 480 picture (`ui.rs`) is kept behind the
//! "Layout" setting (Classic).

use super::dsp::EnvP;
use super::engine::Shared;
use super::params::*;
use super::ui::{env_plot, grid, held, pick_idx, poly, resp_db, Frame, ENV_SR, GREEN_OCT, VOICE_NAMES};
use crate::apps::pedalboard::canvas::{mix, Canvas};
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::wide_kit::*;
use crate::ui_kit::{self, text as draw_text, Face};
use std::f32::consts::TAU;
use std::sync::atomic::Ordering::Relaxed;

pub const P_PLAY: usize = 0;
pub const P_OSC: usize = 1;
pub const P_FILTER: usize = 2;
pub const P_FENV: usize = 3;
pub const P_AENV: usize = 4;
pub const P_TOUCH: usize = 5;
pub const P_GLOBAL: usize = 6;
pub const PANELS: [Panel; 7] = [
    Panel { name: "PLAY", width: PANEL_W },
    Panel { name: "OSC", width: PANEL_W },
    Panel { name: "FILTER", width: PANEL_W },
    Panel { name: "F-ENV", width: PANEL_W },
    Panel { name: "A-ENV", width: PANEL_W },
    Panel { name: "TOUCH", width: PANEL_W },
    Panel { name: "GLOBAL", width: PANEL_W },
];
pub static SPEC: WideSpec = WideSpec { panels: &PANELS, gap: GAP, margin: MARGIN };

/// What a touch on a button does.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    Presets,
    /// layer, front-panel voice key
    Voice(usize, usize),
    /// a stepped control set to one position
    Choice(usize, usize),
    /// a stepped control stepped on
    Cycle(usize),
}

// the ids of the widgets the app paints itself
pub const C_FILTER: usize = 10;
pub const C_FENV: usize = 12;
pub const C_AENV: usize = 14;
pub const C_ENS: usize = 16;
pub const C_SPLIT: usize = 17;
pub const C_RIBBON: usize = 18;
pub const C_BEND: usize = 19;
pub const C_METER: usize = 20;

/// What the picture shows of the app.
pub struct Model<'a> {
    pub sh: &'a Shared,
    /// controls a hero dial sits on: (parameter, badge 1 or 2)
    pub focus: &'a [(usize, u8)],
    /// the last voice key pressed on each layer: (key, variant)
    pub voice: [Option<(usize, usize)>; 2],
    pub status: &'a str,
}

/// How many positions a finger can pick on a control's slider: a stepped control's own count, 101 for a percentage
/// (so a bipolar one has an exact zero in the middle), 128 for the rest. More positions than pixels is what turns
/// fine adjust on.
pub fn res_of(p: usize) -> i32 {
    match defs()[p].kind {
        PKind::Pick(_) | PKind::Note(..) => steps(p) as i32,
        PKind::Amt | PKind::Bi => 101,
        _ => 128,
    }
}

fn sl(b: &mut Build<Act>, m: &Model, r: Rect, p: usize, label: &str) {
    let n = m.sh.n(p);
    let res = res_of(p);
    let badge = m.focus.iter().find(|(fp, _)| *fp == p).map(|x| x.1).unwrap_or(0);
    b.slider(r, p, label, &show(p, n), n, res, (n * (res - 1) as f32).round() as i32, badge);
}

/// The held notes as a line for the header.
pub fn notes_line(sh: &Shared) -> String {
    let mut v: Vec<String> = held(sh).iter().take(6).map(|k| note_name(k.0)).collect();
    if v.is_empty() {
        v.push("--".into());
    }
    format!("{} voices  {}", sh.voices.load(Relaxed), v.join(" "))
}

pub fn build(m: &Model) -> Vec<Wd<Act>> {
    let mut b = Build::new();
    header(&mut b, m);
    play(&mut b, m);
    osc(&mut b, m);
    filter(&mut b, m);
    env(&mut b, m, false);
    env(&mut b, m, true);
    touch(&mut b, m);
    global(&mut b, m);
    b.ws
}

fn header(b: &mut Build<Act>, m: &Model) {
    b.fixed_text(Rect::new(8, 0, 168, ROW), "COLOSSUS", Tone::Accent, true);
    let line = if m.status.is_empty() { notes_line(m.sh) } else { m.status.to_string() };
    b.fixed_text(Rect::new(184, 12, 236, 28), &line, if m.status.is_empty() { Tone::Quiet } else { Tone::Plain }, false);
    let n = m.sh.n(G_MASTER);
    let res = res_of(G_MASTER);
    b.fixed_slider(Rect::new(424, 0, 216, ROW), G_MASTER, "MASTER", &show(G_MASTER, n), n, res, (n * (res - 1) as f32).round() as i32, m.focus.iter().find(|(p, _)| *p == G_MASTER).map(|x| x.1).unwrap_or(0));
    b.fixed_btn(Rect::new(648, 0, 144, ROW), "PRESETS", Act::Presets, false, Tone::Plain);
}

/// A caption over a layer's two columns.
fn caption(b: &mut Build<Act>, panel: usize, q: usize) {
    let x = panel_x(panel) + q as i32 * 356;
    b.text(Rect::new(x, TOP, 340, 20), if q == 0 { "LAYER I" } else { "LAYER II" }, Tone::Quiet, false);
}

/// The content rows start under the caption row.
const BODY: i32 = TOP + 20;

fn play(b: &mut Build<Act>, m: &Model) {
    let bx = panel_x(P_PLAY);
    for q in 0..2usize {
        let x0 = bx + q as i32 * 358;
        b.text(Rect::new(x0, TOP, 120, 20), if q == 0 { "LAYER I" } else { "LAYER II" }, Tone::Quiet, false);
        b.custom(Rect::new(x0 + 130, TOP + 4, 346 - 130, 12), C_METER + q, false);
        for v in 0..8usize {
            let (col, row) = ((v % 4) as i32, (v / 4) as i32);
            let on = m.voice[q].map(|k| k.0 == v).unwrap_or(false);
            b.btn(Rect::new(x0 + col * 87, BODY + row * PITCH, 83, ROW), VOICE_NAMES[v], Act::Voice(q, v), on, Tone::Plain);
        }
        let feet = lp(q, L_FEET);
        let cur = pick_idx(feet, m.sh.n(feet));
        for (i, l) in FEET.iter().enumerate() {
            b.btn(Rect::new(x0 + i as i32 * 87, BODY + 2 * PITCH, 83, ROW), l, Act::Choice(feet, i), cur == i, Tone::Plain);
        }
        sl(b, m, Rect::new(x0, BODY + 3 * PITCH, 171, ROW), lp(q, L_LEVEL), "LEVEL");
        sl(b, m, Rect::new(x0 + 175, BODY + 3 * PITCH, 171, ROW), lp(q, L_PAN), "PAN");
        sl(b, m, Rect::new(x0, BODY + 4 * PITCH, 171, ROW), lp(q, L_LPF), "LPF");
        sl(b, m, Rect::new(x0 + 175, BODY + 4 * PITCH, 171, ROW), lp(q, L_LRES), "RES");
    }
    let y = BODY + 5 * PITCH;
    b.custom(Rect::new(bx, y, 392, ROW), C_RIBBON, true);
    b.custom(Rect::new(bx + 396, y, 152, ROW), C_BEND, true);
    sl(b, m, Rect::new(bx + 552, y, 152, ROW), G_MIX, "I-II MIX");
}

fn osc(b: &mut Build<Act>, m: &Model) {
    let a = [(L_SAW, "SAW"), (L_PULSE, "PULSE"), (L_WIDTH, "WIDTH"), (L_PWM, "PWM"), (L_SUB, "SUB"), (L_NOISE, "NOISE")];
    let c = [(L_SINE, "SINE"), (L_FINE, "FINE"), (L_RING, "RING"), (L_RPITCH, "R PITCH"), (L_RATK, "R ATTACK"), (L_RDEC, "R DECAY")];
    for q in 0..2usize {
        caption(b, P_OSC, q);
        for (row, (off, name)) in a.iter().enumerate() {
            sl(b, m, cell(P_OSC, 2 * q, 4, row, BODY), lp(q, *off), name);
        }
        for (row, (off, name)) in c.iter().enumerate() {
            sl(b, m, cell(P_OSC, 2 * q + 1, 4, row, BODY), lp(q, *off), name);
        }
    }
}

fn filter(b: &mut Build<Act>, m: &Model) {
    let list = [(L_HPF, "HPF"), (L_HRES, "HPF RES"), (L_LPF, "LPF"), (L_LRES, "LPF RES"), (L_KEY, "KEY TRACK")];
    for q in 0..2usize {
        caption(b, P_FILTER, q);
        b.custom(span(P_FILTER, 2 * q, 4, 0, BODY, 2, 2), C_FILTER + q, false);
        for (i, (off, name)) in list.iter().enumerate() {
            sl(b, m, cell(P_FILTER, 2 * q + i % 2, 4, 2 + i / 2, BODY), lp(q, *off), name);
        }
    }
}

fn env(b: &mut Build<Act>, m: &Model, amp: bool) {
    let (panel, base) = if amp { (P_AENV, C_AENV) } else { (P_FENV, C_FENV) };
    let list: Vec<(usize, &str)> = if amp {
        vec![(L_AIL, "INIT"), (L_AAL, "PEAK"), (L_AA, "ATTACK"), (L_AD, "DECAY"), (L_AS, "SUSTAIN"), (L_AR, "RELEASE")]
    } else {
        vec![(L_FIL, "INIT"), (L_FAL, "PEAK"), (L_FA, "ATTACK"), (L_FD, "DECAY"), (L_FR, "RELEASE")]
    };
    for q in 0..2usize {
        caption(b, panel, q);
        b.custom(span(panel, 2 * q, 4, 0, BODY, 2, 2), base + q, false);
        for (i, (off, name)) in list.iter().enumerate() {
            sl(b, m, cell(panel, 2 * q + i % 2, 4, 2 + i / 2, BODY), lp(q, *off), name);
        }
    }
}

fn touch(b: &mut Build<Act>, m: &Model) {
    let a = [(L_LRATE, "LFO RATE"), (L_LDEL, "LFO DELAY"), (L_LPIT, "LFO PITCH"), (L_LFIL, "LFO FILTER"), (L_VLEV, "VEL LEVEL"), (L_VBRI, "VEL BRIGHT")];
    let c = [(L_TLEV, "AT LEVEL"), (L_TBRI, "AT BRIGHT"), (L_TPIT, "AT PITCH"), (L_PAN, "PAN"), (L_LEVEL, "LEVEL")];
    for q in 0..2usize {
        caption(b, P_TOUCH, q);
        for (row, (off, name)) in a.iter().enumerate() {
            sl(b, m, cell(P_TOUCH, 2 * q, 4, row, BODY), lp(q, *off), name);
        }
        for (row, (off, name)) in c.iter().enumerate() {
            sl(b, m, cell(P_TOUCH, 2 * q + 1, 4, row, BODY), lp(q, *off), name);
        }
    }
}

fn global(b: &mut Build<Act>, m: &Model) {
    b.text(Rect::new(panel_x(P_GLOBAL), TOP, 340, 20), "ENSEMBLE", Tone::Quiet, false);
    b.text(Rect::new(panel_x(P_GLOBAL) + 356, TOP, 340, 20), "KEYBOARD", Tone::Quiet, false);
    b.custom(span(P_GLOBAL, 0, 4, 0, BODY, 2, 2), C_ENS, false);
    b.custom(span(P_GLOBAL, 2, 4, 0, BODY, 2, 2), C_SPLIT, false);
    let list = [
        (G_MASTER, "MASTER"),
        (G_MIX, "LAYER MIX"),
        (G_BRILL, "BRILLIANCE"),
        (G_RES, "RESONANCE"),
        (G_BEND, "BEND RANGE"),
        (G_RSPAN, "RIB SPAN"),
        (G_RGLIDE, "RIB GLIDE"),
        (G_CMIX, "CHORUS MIX"),
        (G_CRATE, "CH RATE"),
        (G_CDEPTH, "CH DEPTH"),
        (G_DRIFT, "DRIFT"),
        (G_SPLIT, "SPLIT"),
    ];
    for (i, (p, name)) in list.iter().enumerate() {
        sl(b, m, cell(P_GLOBAL, i % 4, 4, 2 + i / 4, BODY), *p, name);
    }
    let y = BODY + 5 * PITCH;
    let c0 = cell(P_GLOBAL, 0, 4, 5, BODY);
    let mode = pick_idx(G_MODE, m.sh.n(G_MODE));
    for (i, l) in MODES.iter().enumerate() {
        b.btn(Rect::new(c0.x + i as i32 * 87, y, 83, ROW), l, Act::Choice(G_MODE, i), mode == i, Tone::Plain);
    }
    let c1 = cell(P_GLOBAL, 1, 4, 5, BODY);
    let rib = pick_idx(G_RMODE, m.sh.n(G_RMODE));
    for (i, l) in RIBBON_MODES.iter().enumerate() {
        b.btn(Rect::new(c1.x + i as i32 * 119, y, 115, ROW), &format!("RIB {l}"), Act::Choice(G_RMODE, i), rib == i, Tone::Plain);
    }
    let c3 = cell(P_GLOBAL, 3, 4, 5, BODY);
    let oct = pick_idx(G_OCT, m.sh.n(G_OCT));
    b.btn(Rect::new(c3.x, y, c3.w, ROW), &format!("OCTAVE {}", OCTAVES[oct.min(OCTAVES.len() - 1)]), Act::Cycle(G_OCT), false, Tone::Plain);
}

// ------------------------------------------------------------------------------------------------ the graphs

fn tile(c: &mut Canvas, r: Rect) {
    ui_kit::tile(c, r.x, r.y, r.w, r.h, 8.0, TILE);
}

/// Paint one of the app's own widgets; `r` is in window coordinates.
pub fn paint_custom(c: &mut Canvas, r: Rect, id: usize, f: &Frame) {
    match id {
        C_FILTER | 11 => filter_hero(c, id - C_FILTER, r, f),
        C_FENV | 13 => env_hero(c, id - C_FENV, false, r, f),
        C_AENV | 15 => env_hero(c, id - C_AENV, true, r, f),
        C_ENS => ensemble_hero(c, r, f),
        C_SPLIT => keyboard_hero(c, r, f),
        C_RIBBON => ribbon(c, r, f),
        C_BEND => bend(c, r, f),
        C_METER | 21 => meter(c, id - C_METER, r, f),
        _ => {}
    }
}

fn filter_hero(c: &mut Canvas, q: usize, r: Rect, f: &Frame) {
    tile(c, r);
    let (x, y, w, h) = (r.x + 10, r.y + 10, r.w - 20, r.h - 20);
    let sh = f.sh;
    let n = |o: usize| sh.n(lp(q, o));
    let rr = |o: usize| real(lp(q, o), n(o));
    let brill = real(G_BRILL, sh.n(G_BRILL)) * 3.0;
    let res_add = real(G_RES, sh.n(G_RES)) * 0.6;
    let (hpf, hres, lpf, lres) = (rr(L_HPF), n(L_HRES) + res_add * 0.5, rr(L_LPF), n(L_LRES) + res_add);
    let (lo_db, hi_db) = (-54.0f32, 24.0f32);
    grid(c, x, y, w, h, 4, 5);
    let yy = |db: f32| y as f32 + h as f32 - ((db - lo_db) / (hi_db - lo_db)).clamp(0.0, 1.0) * h as f32;
    let curve = |shift: f32| -> Vec<(f32, f32)> {
        let m = (shift * 0.6).exp2();
        let sh2 = shift.exp2();
        (0..=w).step_by(2).map(|i| {
            let fr = 20.0 * 1000.0f32.powf(i as f32 / w as f32);
            (x as f32 + i as f32, yy(resp_db(fr, hpf * m, hres, lpf * sh2, lres)))
        }).collect()
    };
    let base = curve(brill);
    for p in &base {
        let top = p.1.round() as i32;
        c.rect_a(p.0 as i32, top, 2, (y + h - top).max(0), accent(), 0.16);
    }
    if sh.voices.load(Relaxed) > 0 {
        poly(c, &curve(brill + sh.env_f[q].get() * GREEN_OCT), 1.2, mix(INK, BG, 0.35));
    }
    poly(c, &base, 2.0, accent());
    for (fr, s) in [(100.0f32, "100"), (1000.0, "1k"), (10000.0, "10k")] {
        let px = x as f32 + (fr / 20.0).ln() / (1000.0f32).ln() * w as f32;
        draw_text(c, s, px as i32, y + h - 4, Face::S14, DIM, 0, 0.0);
    }
}

fn env_hero(c: &mut Canvas, q: usize, amp: bool, r: Rect, f: &Frame) {
    tile(c, r);
    let (x, y, w, h) = (r.x + 10, r.y + 10, r.w - 20, r.h - 20);
    let sh = f.sh;
    let v = |o: usize| real(lp(q, o), sh.n(lp(q, o)));
    let live = sh.voices.load(Relaxed) > 0;
    if amp {
        let ap = EnvP::new(v(L_AIL), v(L_AAL), v(L_AS), 0.0, v(L_AA), v(L_AD), v(L_AR), 1.0, ENV_SR);
        env_plot(c, &ap, (v(L_AA), v(L_AD), v(L_AR)), (0.0, 1.0), x, y, w, h, accent(), live.then(|| (0.0, sh.env_a[q].get())), f);
    } else {
        let fp = EnvP::new(-v(L_FIL), v(L_FAL), 0.0, -v(L_FIL), v(L_FA), v(L_FD), v(L_FR), 1.0, ENV_SR);
        env_plot(c, &fp, (v(L_FA), v(L_FD), v(L_FR)), (-1.0, 1.0), x, y, w, h, accent(), live.then(|| (0.0, sh.env_f[q].get())), f);
    }
}

fn ensemble_hero(c: &mut Canvas, r: Rect, f: &Frame) {
    tile(c, r);
    let sh = f.sh;
    let (mixv, rate, depth) = (sh.n(G_CMIX), real(G_CRATE, sh.n(G_CRATE)), sh.n(G_CDEPTH));
    let (x, y, w, h) = (r.x + 10, r.y + 10, r.w - 20, r.h - 20);
    grid(c, x, y, w, h, 8, 4);
    for (k, col) in [(0.0f32, accent()), (1.0, mix(accent(), INK, 0.45)), (2.0, INK)] {
        let pts: Vec<(f32, f32)> = (0..w).step_by(2).map(|i| {
            let t = i as f32 / w as f32 * 2.0;
            (x as f32 + i as f32, y as f32 + h as f32 / 2.0 - (TAU * (t + k / 3.0)).sin() * h as f32 * (0.1 + 0.3 * depth))
        }).collect();
        poly(c, &pts, 1.6, mix(col, BG, 0.1 + 0.5 * (1.0 - mixv)));
    }
    let t = (f.secs * rate / 2.0).fract();
    c.rect_a(x + (t * w as f32) as i32, y, 1, h, WHITE, 0.4);
    draw_text(c, &format!("{:.1} Hz", rate), x + w - 4, y + h - 4, Face::S14, DIM, 1, 0.0);
}

fn keyboard_hero(c: &mut Canvas, r: Rect, f: &Frame) {
    tile(c, r);
    let sh = f.sh;
    let split_mode = pick_idx(G_MODE, sh.n(G_MODE)) == 1;
    let split = real(G_SPLIT, sh.n(G_SPLIT)) as i32;
    let black = |n: i32| [1, 3, 6, 8, 10].contains(&(n % 12));
    let (lo, hi) = (36i32, 96i32);
    let whites = (lo..=hi).filter(|n| !black(*n)).count() as f32;
    let (kx, ky, kw, kh) = (r.x + 10, r.y + 34, r.w - 20, r.h - 44);
    let wk = kw as f32 / whites;
    let down: Vec<u8> = held(sh).iter().map(|k| k.0).collect();
    let white_before = |n: i32| (lo..n).filter(|m| !black(*m)).count() as f32;
    for n in lo..=hi {
        if !black(n) {
            let on = down.contains(&(n as u8));
            c.rect(kx + (white_before(n) * wk) as i32, ky, (wk - 1.0).max(1.0) as i32, kh, if on { accent() } else { 0xCFCAC0 });
        }
    }
    for n in lo..=hi {
        if black(n) {
            let on = down.contains(&(n as u8));
            c.rect(kx + (white_before(n) * wk - wk * 0.3) as i32, ky, (wk * 0.6).max(1.0) as i32, kh * 6 / 10, if on { accent() } else { 0x141414 });
        }
    }
    let sx = kx + (white_before(split) * wk) as i32;
    if split_mode {
        c.rect(kx, ky - 12, sx - kx, 5, accent());
        c.rect(sx, ky - 12, kx + kw - sx, 5, DIM);
        c.rect(sx, ky - 16, 2, kh + 16, WHITE);
    } else {
        c.rect(kx, ky - 14, kw, 4, accent());
        c.rect(kx, ky - 8, kw, 4, DIM);
    }
    draw_text(c, "I", kx + 2, ky - 18, Face::S14, accent(), -1, 0.0);
    draw_text(c, "II", kx + kw - 2, ky - 18, Face::S14, DIM, 1, 0.0);
    draw_text(c, &if split_mode { format!("SPLIT {}", note_name(split as u8)) } else { "LAYERED".to_string() }, kx + kw / 2, ky - 18, Face::S14, INK, 0, 0.0);
}

fn ribbon(c: &mut Canvas, r: Rect, f: &Frame) {
    tile(c, r);
    // a tick every semitone of the span, a long one each octave
    for i in 0..=48 {
        let x = r.x + 8 + i * (r.w - 16) / 48;
        let long = i % 12 == 0;
        c.rect(x, r.y + r.h - if long { 14 } else if i % 4 == 0 { 9 } else { 5 }, 1, if long { 14 } else if i % 4 == 0 { 9 } else { 5 }, 0x4A4740);
    }
    draw_text(c, "RIBBON", r.x + 10, r.y + 22, Face::M14, DIM, -1, 1.5);
    let rx = f.sh.ribbon_x.get().clamp(0.0, 1.0);
    let px = r.x + 8 + ((r.w - 16) as f32 * rx) as i32;
    if f.sh.ribbon_on.load(Relaxed) {
        c.rect_a(px - 14, r.y, 28, r.h, WHITE, 0.10);
        c.circle(px as f32, (r.y + r.h / 2) as f32, 9.0, accent());
        c.circle_a(px as f32 - 2.0, (r.y + r.h / 2) as f32 - 2.0, 3.0, WHITE, 0.6);
    } else {
        c.rect_a(px, r.y + 8, 1, r.h - 16, DIM, 0.6);
    }
}

fn bend(c: &mut Canvas, r: Rect, f: &Frame) {
    tile(c, r);
    draw_text(c, "BEND", r.x + 10, r.y + 22, Face::M14, DIM, -1, 1.5);
    let b = f.sh.bend.get().clamp(-1.0, 1.0);
    let mid = r.x + r.w / 2;
    c.rect(r.x + 8, r.y + r.h - 12, r.w - 16, 1, 0x4A4740);
    c.rect(mid, r.y + r.h - 18, 1, 12, 0x4A4740);
    let cx = mid + (b * (r.w as f32 / 2.0 - 12.0)) as i32;
    c.rect(cx - 5, r.y + r.h - 22, 10, 20, if b.abs() > 0.02 { accent() } else { DIM });
}

fn meter(c: &mut Canvas, q: usize, r: Rect, f: &Frame) {
    let v = f.sh.peak[q].get().clamp(0.0, 1.0).sqrt();
    c.rect(r.x, r.y, r.w, r.h, LINE);
    let fill = ((r.w - 2) as f32 * v) as i32;
    if fill > 0 {
        c.rect(r.x + 1, r.y + 1, fill, r.h - 2, accent());
    }
}
