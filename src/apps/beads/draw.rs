//! The ten screens of Beads, painted on an 800 x 432 canvas each, and the part that stays put over the slide: the
//! half-moon and the bottom bar. Geometry is in `ui.rs` (the zones the touch reads); the look is the mock's.

use super::ui::*;
use super::*;
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::{self, Face};
use std::f32::consts::PI;

const N_: Bl = Bl::Normal;

fn hs(n: f32) -> f32 {
    let x = (n * 127.1 + 311.7).sin() * 43758.5453;
    x - x.floor()
}

/// The words of a note cut to lines no wider than `w` pixels.
pub fn wrap(s: &str, w: i32) -> Vec<String> {
    let (mut out, mut line) = (Vec::new(), String::new());
    for word in s.split_whitespace() {
        let next = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
        if ui_kit::width(&next, Face::R14, 0.0) > w && !line.is_empty() {
            out.push(std::mem::take(&mut line));
            line = word.to_string();
        } else {
            line = next;
        }
    }
    if !line.is_empty() {
        out.push(line);
    }
    out
}

fn note(c: &mut Canvas, p: &Pal, s: &str, y: i32) {
    for (i, l) in wrap(s, 212).iter().enumerate() {
        txt(c, l, 24, y + i as i32 * 17, Face::R14, p.dim, -1, 0.0);
    }
}

/// The page header: its name, what Beads is doing, a rule.
fn frame(c: &mut Canvas, m: &Model, sc: usize) {
    let p = &m.pal;
    c.fill(p.bg);
    txt(c, NAMES[sc], 24, 42, Face::C24, p.fg, -1, 4.0);
    txt(c, &format!("BEADS · {}", m.mode_name()), 24, 64, Face::M14, p.dim, -1, 0.4);
    Pen::new(c).rect(0.0, RULE_Y as f32, 800.0, 1.0, p.hair, 1.0, N_);
}

/// A square tile with a centred label and, if given, a small line under it.
#[allow(clippy::too_many_arguments)]
fn tile(c: &mut Canvas, p: &Pal, r: Rect, label: &str, sub: &str, on: bool, face: Face, accent: u32) {
    Pen::new(c).rect(r.x as f32, r.y as f32, r.w as f32, r.h as f32, if on { accent } else { p.card }, 1.0, N_);
    let ink = if on { p.on_t } else { p.fg };
    if sub.is_empty() {
        txt(c, label, r.x + r.w / 2, r.y + r.h / 2 + 8, face, ink, 0, 1.2);
    } else {
        txt(c, label, r.x + r.w / 2, r.y + r.h / 2 - 4, face, ink, 0, 1.2);
        txt(c, sub, r.x + r.w / 2, r.y + r.h / 2 + 20, Face::M14, if on { p.on_t } else { p.dim }, 0, 0.0);
    }
}

fn chip(c: &mut Canvas, p: &Pal, r: Rect, label: &str, on: bool, accent: u32, face: Face) {
    Pen::new(c).rect(r.x as f32, r.y as f32, r.w as f32, r.h as f32, if on { accent } else { p.chip }, 1.0, N_);
    txt(c, label, r.x + r.w / 2, r.y + 19, face, if on { p.on_t } else { p.chip_t }, 0, 0.8);
}

fn g_box(c: &mut Canvas, p: &Pal) {
    let mut pen = Pen::new(c);
    pen.rect(24.0, 94.0, 212.0, 176.0, p.card, 1.0, N_);
    pen.rect(24.0, 94.0, 212.0, 1.0, p.hair, 1.0, N_);
    pen.rect(24.0, 269.0, 212.0, 1.0, p.hair, 1.0, N_);
}

// ------------------------------------------------------------------------------------------------ sliders

fn deco(c: &mut Canvas, p: &Pal, sel: Selection, cx: f32, first: bool) {
    let (y0, h) = (SL_Y0 as f32, SL_H as f32);
    match sel {
        Selection::Size => {
            {
                let mut pen = Pen::new(c);
                pen.rect(cx + 12.0, y0 + h - h / 3.0, 3.0, h / 3.0, p.acc2, 1.0, N_);
                pen.rect(cx + 12.0, y0, 3.0, h * 0.01 + 2.0, p.acc, 1.0, N_);
            }
            txt(c, "REV", cx as i32 + 20, (y0 + h) as i32 - 6, Face::S14, p.acc2, -1, 0.0);
            txt(c, "DELAY", cx as i32 + 20, y0 as i32 + 12, Face::S14, p.acc, -1, 0.0);
        }
        Selection::Pitch => {
            for (i, st) in PSNAP.iter().enumerate() {
                let y = y0 + h - i as f32 / 12.0 * h;
                let big = matches!(*st, -24 | -12 | 0 | 12 | 24);
                Pen::new(c).rect(cx + 10.0, y - 0.5, if big { 9.0 } else { 5.0 }, 1.0, p.fg, 0.7, N_);
                if big {
                    let s = if *st > 0 { format!("+{st}") } else { format!("{st}") };
                    txt(c, &s, cx as i32 + 22, y as i32 + 5, Face::M14, p.dim, -1, 0.0);
                }
            }
        }
        Selection::TimeAmt | Selection::SizeAmt | Selection::PitchAmt | Selection::ShapeAmt => {
            Pen::new(c).rect(cx - 14.0, y0 + h / 2.0 - 1.0, 28.0, 2.0, p.fg, 1.0, N_);
            if first {
                txt(c, "RANDOM", cx as i32 - 62, y0 as i32 + 12, Face::M14, p.dim, -1, 0.0);
                txt(c, "CV ATTEN", cx as i32 - 62, (y0 + h) as i32 - 4, Face::M14, p.dim, -1, 0.0);
            }
        }
        _ => {}
    }
}

/// A vertical slider: ticks, a track, a fill, a knob with a halo, a ring when the platter is on it, the label and the
/// value under it.
pub fn slider(c: &mut Canvas, m: &Model, cx: f32, sel: Selection, label: &str, first: bool) {
    let p = &m.pal;
    let (y0, h) = (SL_Y0 as f32, SL_H as f32);
    let v = norm_of(m, sel).clamp(0.0, 1.0);
    let ky = y0 + h - v * h;
    let lit = m.lit == sel;
    {
        let mut pen = Pen::new(c);
        for j in 0..=10 {
            pen.rect(cx - 8.0, y0 + j as f32 * h / 10.0 - 0.5, if j % 5 == 0 { 8.0 } else { 4.0 }, 1.0, p.dim, 0.5, N_);
        }
        pen.rect(cx - 1.5, y0, 3.0, h, p.hair, 1.0, N_);
        pen.rect(cx - 1.5, ky, 3.0, y0 + h - ky, p.acc, 1.0, N_);
        pen.disc(cx, ky, 15.0, p.acc, 0.2, N_);
        pen.disc(cx, ky, 8.0, p.fg, 1.0, N_);
        if lit {
            pen.ring(cx, ky, 13.0, 2.0, p.acc2, 1.0, N_);
        }
    }
    deco(c, p, sel, cx, first);
    txt(c, label, cx as i32, (y0 + h) as i32 + 24, Face::S14, if lit { p.acc2 } else { p.dim }, 0, 0.8);
    let value = ui_kit::elide(&val(m, sel), Face::C24, 0.0, 82);
    txt(c, &value, cx as i32, (y0 + h) as i32 + 54, Face::C24, p.fg, 0, 0.0);
}

fn slider_page(c: &mut Canvas, m: &Model, sc: usize, desc: &str) {
    frame(c, m, sc);
    g_box(c, &m.pal);
    let ids = page_sliders(sc);
    match sc {
        S_GRAINS => g_grains(c, m),
        S_RANDOM => g_random(c, m),
        _ => g_mix(c, m),
    }
    note(c, &m.pal, desc, 292);
    for (i, (sel, lab)) in ids.iter().enumerate() {
        slider(c, m, col_x(ids.len(), i), *sel, lab, i == 0);
    }
}

fn g_grains(c: &mut Canvas, m: &Model) {
    let p = &m.pal;
    let (x, w, y, h) = (40.0f32, 180.0f32, 108.0f32, 70.0f32);
    let shape = shape_name(m.pot(POT_SHAPE));
    {
        let mut pen = Pen::new(c);
        match shape {
            "square" => pen.rect(x, y, w, h, p.acc, 1.0, N_),
            "decay" => pen.poly(&[(x, y), (x + w * 0.06, y), (x + w, y + h), (x, y + h)], p.acc, 1.0),
            "bell" => {
                let mut pts: Vec<(f32, f32)> = (0..=40).map(|i| (x + i as f32 / 40.0 * w, y + h - (i as f32 / 40.0 * PI).sin() * h)).collect();
                pts.push((x + w, y + h));
                pen.poly(&pts, p.acc, 1.0);
            }
            _ => pen.poly(&[(x, y + h), (x + w * 0.94, y), (x + w, y), (x + w, y + h)], p.acc, 1.0),
        }
        let n = (((density_rate(m.pot(POT_DENSITY)) / 2.6).round() as i32) + 2).clamp(2, 22);
        for i in 0..n {
            pen.rect(x + i as f32 * (w - 3.0) / (n - 1) as f32, 208.0, 3.0, 22.0, p.acc2, 1.0, N_);
        }
    }
    txt(c, &format!("WINDOW · {}", shape.to_uppercase()), 40, 196, Face::M14, p.dim, -1, 0.0);
    txt(c, "GRAINS PER SECOND", 40, 252, Face::M14, p.dim, -1, 0.0);
}

fn amt(m: &Model, pot: usize) -> f32 {
    attenurandomizer(m.pot(pot)).max(0.0)
}

fn g_random(c: &mut Canvas, m: &Model) {
    let p = &m.pal;
    let (cx, cy) = (130.0f32, 182.0f32);
    {
        let mut pen = Pen::new(c);
        pen.rect(cx - 0.5, 100.0, 1.0, 162.0, p.hair, 1.0, N_);
        pen.rect(34.0, cy - 0.5, 192.0, 1.0, p.hair, 1.0, N_);
        let (at, as_, ap) = (amt(m, POT_TIME_AMT), amt(m, POT_SIZE_AMT), amt(m, POT_PITCH_AMT));
        for i in 0..26 {
            let f = i as f32;
            let dx = (hs(f) - 0.5) * 2.0 * at * 88.0;
            let dy = (hs(f + 50.0) - 0.5) * 2.0 * ap * 70.0;
            let r = 3.0 + as_ * 9.0 * hs(f + 9.0) + 2.0;
            pen.disc(cx + dx, cy + dy, r, if i % 2 == 1 { p.acc } else { p.acc2 }, 0.85, N_);
        }
        pen.ring(cx, cy, 5.0, 2.0, p.fg, 1.0, N_);
    }
    txt(c, "SPREAD AROUND THE DIAL", 40, 262, Face::M14, p.dim, -1, 0.0);
}

fn g_mix(c: &mut Canvas, m: &Model) {
    let p = &m.pal;
    let (x, y) = (40.0f32, 198.0f32);
    let (fb, dw, rv) = (m.pot(POT_FEEDBACK), m.pot(POT_DRY_WET), m.pot(POT_REVERB));
    {
        let mut pen = Pen::new(c);
        for k in 0..8 {
            let v = (fb * 0.95).powi(k);
            pen.rect(x + k as f32 * 22.0, y - v * 82.0, 16.0, v * 82.0, if k > 0 { p.acc2 } else { p.acc }, 1.0, N_);
        }
        pen.rect(x, y, 180.0, 1.0, p.fg, 1.0, N_);
        let mut pts: Vec<(f32, f32)> = (0..30).map(|i| (x + i as f32 / 29.0 * 180.0, y + 8.0 + (1.0 - i as f32 / 29.0) * rv * 40.0 * if i % 2 == 1 { 1.0 } else { 0.8 })).collect();
        pts.push((x + 180.0, y + 8.0));
        pen.poly(&pts, p.hair, 1.0);
    }
    txt(c, "ECHOES", 40, 114, Face::M14, p.dim, -1, 0.0);
    txt(c, &format!("DRY {} · WET {}", ((1.0 - dw) * 100.0).round(), (dw * 100.0).round()), 40, 262, Face::M14, p.dim, -1, 0.0);
}

// ------------------------------------------------------------------------------------------------ HOME

fn gy(st: f32) -> f32 {
    (CY0 + CY1) / 2.0 - st / 24.0 * (CY1 - CY0) * 0.45
}

fn pan_col(p: &Pal, pan: f32) -> u32 {
    if pan < -0.25 {
        p.acc
    } else if pan > 0.25 {
        p.acc2
    } else {
        p.mid
    }
}

fn draw_home(c: &mut Canvas, m: &Model) {
    let p = &m.pal;
    c.fill(p.bg);
    txt(c, "BEADS", 24, 42, Face::C24, p.fg, -1, 4.0);
    txt(c, "CLOUD", 122, 42, Face::C24, p.acc, -1, 1.5);
    chip(c, p, FREEZE_CHIP, "FREEZE", m.freeze, p.acc, Face::S14);
    chip(c, p, SEED_CHIP, "SEED", !m.seed_locked, p.acc2, Face::S14);
    let q = MEDIA_NAMES[m.media % 4].split(' ').next().unwrap_or("");
    chip(c, p, QUALITY_CHIP, q, false, p.acc, Face::S14);
    for (i, (name, _)) in PRESETS.iter().enumerate() {
        chip(c, p, preset_rect(i), name, i == m.preset, p.on, Face::C14);
    }
    Pen::new(c).rect(0.0, RULE_Y as f32, 800.0, 1.0, p.hair, 1.0, N_);
    draw_cloud(c, m);
    // the five macros, arc style
    for (i, sel) in MACROS.iter().enumerate() {
        let x = macro_x(i) as f32;
        let y = MACRO_Y as f32;
        let v = norm_of(m, *sel).clamp(0.0, 1.0);
        let lit = m.lit == *sel;
        let (cx, cy) = (x + 26.0, y + 38.0);
        {
            let mut pen = Pen::new(c);
            pen.arc(cx, cy, 22.0, 4.0, PI * 0.75, PI * 2.25, p.hair);
            pen.arc(cx, cy, 22.0, 4.0, PI * 0.75, PI * (0.75 + 1.5 * v.max(0.01)), if lit { p.acc2 } else { p.acc });
        }
        txt(c, label_of(*sel), x as i32 + 56, y as i32 + 28, Face::C14, if lit { p.acc2 } else { p.dim }, -1, 0.0);
        let value = ui_kit::elide(&val(m, *sel), Face::C24, 0.0, 84);
        txt(c, &value, x as i32 + 56, y as i32 + 54, Face::C24, p.fg, -1, 0.0);
    }
}

fn draw_cloud(c: &mut Canvas, m: &Model) {
    let p = &m.pal;
    let w = CX1 - CX0;
    let rib_y = CY1 - 16.0;
    let bl = p.blend();
    let st = pitch_semitones(m.pot(POT_PITCH));
    let (sx, sy) = (CX0 + m.pot(POT_TIME) * w, gy(st));
    let secs = m.buffer_s();
    // the ruler and the lines of pitch first, the text over the rest
    {
        let mut pen = Pen::new(c);
        pen.clip = (CX0 as i32, CY0 as i32, CX1 as i32, CY1 as i32);
        for k in [170.0f32, 125.0, 86.0, 52.0].iter().enumerate() {
            pen.disc(sx, sy, k.1 * 0.75, p.acc, 0.022 + k.0 as f32 * 0.014, N_);
        }
        for i in 0..=32 {
            for j in 0..=6 {
                let big = i % 8 == 0;
                pen.disc(CX0 + i as f32 * w / 32.0, CY0 + 10.0 + j as f32 * (CY1 - CY0 - 40.0) / 6.0, if big { 1.7 } else { 1.0 }, p.dim, if big { 0.55 } else { 0.26 }, N_);
            }
        }
        for s in [12.0f32, 0.0, -12.0] {
            pen.dashed(CX0, CX1, gy(s), 2.0, 7.0, 1.0, p.dim, if s != 0.0 { 0.3 } else { 0.5 });
        }
    }
    for s in [12, 0, -12] {
        let l = if s > 0 { format!("+{s}") } else { format!("{s}") };
        txt(c, &l, CX0 as i32 + 4, gy(s as f32) as i32 - 5, Face::M14, p.dim, -1, 0.0);
    }
    for i in 0..5 {
        let l = if i == 4 { format!("{:.0} S", secs) } else { format!("{:.1}", secs * i as f32 / 4.0).trim_end_matches(".0").to_string() };
        txt(c, &l, (CX0 + i as f32 * w / 4.0) as i32, CY0 as i32 + 20, Face::M14, p.dim, match i { 0 => -1, 4 => 1, _ => 0 }, 0.0);
    }
    let mut pen = Pen::new(c);
    pen.clip = (CX0 as i32, CY0 as i32, CX1 as i32, CY1 as i32);
    // what the cloud has played lately: a faint echo ring for 3.4 s
    for e in &m.tracker.echoes {
        let ag = m.secs - e.t;
        if !(0.0..=3.4).contains(&ag) {
            continue;
        }
        pen.ring(CX0 + e.x * w, gy(e.st), e.r * (1.15 + ag * 0.05), 1.0, pan_col(p, e.pan), 0.2 * (1.0 - ag / 3.4), N_);
    }
    // the loop as a ribbon of 250 bars, lit where grains read it
    let grains = &m.tracker.grains;
    for i in 0..250 {
        let pr = i as f32 / 249.0;
        let v = m.view.overview[((pr * (OVERVIEW - 1) as f32) as usize).min(OVERVIEW - 1)].clamp(0.0, 1.0).powf(0.6);
        let lit = grains.iter().any(|g| (pr - g.age).abs() < (0.012f32).max(g.dur / secs * 0.5));
        pen.rect(CX0 + i as f32 * w / 250.0, rib_y - v * 13.0, 1.6, v * 26.0 + 1.0, if lit { p.acc } else { p.hair }, if lit { 1.0 } else { 0.9 }, N_);
    }
    for g in grains {
        let a = ((m.secs - g.born) / (g.dur + 0.25)).clamp(0.0, 1.0);
        let k = ((1.0 - a).max(0.2)) * (0.45 + 0.55 * g.env);
        let (x, y) = (CX0 + g.age * w, gy(grain_st(g.speed, m.view.mode == 2)));
        let r = grain_radius(g.dur);
        let col = pan_col(p, g.pan);
        pen.line(x, y, x, rib_y, 1.0, col, 0.2 * k, bl);
        pen.disc(x, rib_y, 3.0, col, k, bl);
        pen.disc(x, y, r * (0.55 + 0.6 * a), col, 0.13 * k, bl);
        pen.ring(x, y, r * (0.55 + 0.6 * a), 1.6, col, 0.9 * k, bl);
        pen.ring(x, y, r * (0.78 + 0.6 * a), 1.0, col, 0.5 * k, bl);
        pen.ring(x, y, r * (1.02 + 0.6 * a), 1.0, col, 0.25 * k, bl);
        pen.disc(x, y, 2.6, p.core, k, bl);
    }
    // the cursor: where Time and Pitch stand
    pen.line(sx, CY0 + 26.0, sx, rib_y + 16.0, 1.0, p.fg, 0.28, N_);
    pen.line(CX0, sy, CX1, sy, 1.0, p.fg, 0.28, N_);
    pen.ring(sx, sy, 18.0, 1.0, p.fg, 0.4, N_);
    pen.ring(sx, sy, 9.0, 2.0, p.fg, 1.0, N_);
    pen.disc(sx, sy, 2.5, p.fg, 1.0, N_);
    pen.clip = (0, 0, 800, H);
    let lab = format!("{}  {}", val(m, Selection::Time), val(m, Selection::Pitch));
    let lw = ui_kit::width(&lab, Face::S14, 0.0) as f32 + 12.0;
    let right = sx < 620.0;
    let bx = if right { sx + 24.0 } else { sx - 24.0 - lw };
    let by = (sy - 30.0).max(CY0 + 2.0);
    pen.rect(bx, by, lw, 22.0, p.bg, 0.75, N_);
    txt(pen.c, &lab, if right { bx as i32 + 6 } else { (bx + lw) as i32 - 6 }, by as i32 + 16, Face::S14, p.fg, if right { -1 } else { 1 }, 0.0);
    if m.freeze {
        txt(pen.c, "FROZEN", CX1 as i32 - 6, CY0 as i32 + 38, Face::S14, p.acc, 1, 1.0);
    }
    if !m.seed_locked {
        txt(pen.c, "SEEDING BY HAND", CX1 as i32 - 6, CY0 as i32 + 56, Face::S14, p.acc2, 1, 1.0);
    }
}

// ------------------------------------------------------------------------------------------------ the other screens

fn dashed_seg(pen: &mut Pen, x0: f32, y0: f32, x1: f32, y1: f32, dash: f32, t: f32, col: u32) {
    let (dx, dy) = (x1 - x0, y1 - y0);
    let len = (dx * dx + dy * dy).sqrt().max(1e-3);
    let mut d = 0.0;
    while d < len {
        let e = (d + dash).min(len);
        pen.line(x0 + dx * d / len, y0 + dy * d / len, x0 + dx * e / len, y0 + dy * e / len, t, col, 1.0, N_);
        d += dash * 2.0;
    }
}

/// The rows a source list shows: the "nothing" row, then up to five of the sources from `top` on.
pub fn src_rows(m: &Model, side: usize) -> Vec<(usize, String)> {
    let mut rows = vec![(crate::audio_bus::NO_SOURCE, if side == 0 { "NONE".to_string() } else { "NORMALLED".to_string() })];
    let top = m.src_top[side].min(m.sources.len().saturating_sub(5));
    for (idx, name) in m.sources.iter().skip(top).take(5) {
        rows.push((*idx, name.to_uppercase()));
    }
    rows
}

fn draw_inputs(c: &mut Canvas, m: &Model) {
    let p = &m.pal;
    frame(c, m, S_INPUTS);
    g_box(c, p);
    let none = crate::audio_bus::NO_SOURCE;
    let (l, r) = (m.src[0] != none, m.src[1] != none);
    let state = if !l && !r { "SYNTH" } else if l && r { "STEREO" } else { "MONO" };
    {
        let mut pen = Pen::new(c);
        pen.disc(60.0, 126.0, 16.0, if l { p.acc } else { p.hair }, 1.0, N_);
        pen.disc(60.0, 190.0, 16.0, if r { p.acc2 } else { p.hair }, 1.0, N_);
        pen.line(78.0, 126.0, 150.0, 158.0, 2.0, if l { p.acc } else { p.hair }, 1.0, N_);
        if r {
            pen.line(78.0, 190.0, 150.0, 158.0, 2.0, p.acc2, 1.0, N_);
        } else if l {
            dashed_seg(&mut pen, 78.0, 190.0, 150.0, 158.0, 4.0, 1.0, p.acc2);
        } else {
            pen.line(78.0, 190.0, 150.0, 158.0, 1.0, p.hair, 1.0, N_);
        }
        pen.rect(150.0, 126.0, 70.0, 64.0, p.card2, 1.0, N_);
    }
    txt(c, "L", 60, 132, Face::C16, if l { p.on_t } else { p.dim }, 0, 0.0);
    txt(c, "R", 60, 196, Face::C16, if r { p.on_t } else { p.dim }, 0, 0.0);
    txt(c, "BEADS", 185, 163, Face::S14, p.fg, 0, 1.0);
    txt(c, state, 40, 222, Face::C24, p.acc, -1, 1.5);
    let (a, b) = match state {
        "MONO" => ("2x BUFFER, R NORMALLED", "AFTER 10 S EMPTY = SYNTH"),
        "STEREO" => ("TWO INPUTS", "AFTER 10 S EMPTY = SYNTH"),
        _ => ("OWN WAVETABLES", "PLAYING NOW"),
    };
    txt(c, a, 40, 244, Face::M14, p.dim, -1, 0.0);
    txt(c, b, 40, 262, Face::M14, p.dim, -1, 0.0);
    for side in 0..2 {
        let bx = 250 + side as i32 * 160;
        txt(c, if side == 0 { "IN L" } else { "IN R" }, bx, 112, Face::S14, p.dim, -1, 1.0);
        let accent = if side == 0 { p.acc } else { p.acc2 };
        for (row, (idx, name)) in src_rows(m, side).iter().enumerate() {
            let rc = src_rect(side, row);
            let on = m.src[side] == *idx;
            Pen::new(c).rect(rc.x as f32, rc.y as f32, rc.w as f32, rc.h as f32, if on { accent } else { p.card }, 1.0, N_);
            let name = ui_kit::elide(name, Face::C16, 0.8, rc.w - 16);
            txt(c, &name, rc.x + 10, rc.y + 22, Face::C16, if on { p.on_t } else { p.fg }, -1, 0.8);
        }
    }
    slider(c, m, GAIN_X, Selection::Gain, "GAIN", false);
    tile(c, p, FREEZE_BTN, "FREEZE", "", m.freeze, Face::C16, p.acc);
    txt(c, "HOLDS", 690, 184, Face::M14, p.dim, -1, 0.0);
    txt(c, "THE LOOP", 690, 202, Face::M14, p.dim, -1, 0.0);
    note(c, p, "Pick what Beads listens to. One input only: the other follows it, in mono.", 292);
}

fn draw_quality(c: &mut Canvas, m: &Model) {
    let p = &m.pal;
    frame(c, m, S_QUALITY);
    g_box(c, p);
    let cut = [0.38f32, 0.55, 0.7, 0.97][m.media % 4];
    let (px, pw) = (40.0f32, 180.0f32);
    {
        let mut pen = Pen::new(c);
        pen.rect(px, 226.0, pw, 1.0, p.hair, 1.0, N_);
        pen.polyline(&[(px, 140.0), (px + pw * cut, 140.0), (px + pw * (cut + 0.14).min(1.0), 214.0)], 3.0, p.acc, 1.0);
        if m.media % 4 < 2 {
            let wave: Vec<(f32, f32)> = (0..=40).map(|i| (px + i as f32 * pw / 40.0, 248.0 + (i as f32 * 0.9 + m.secs * 2.5).sin() * 5.0)).collect();
            pen.polyline(&wave, 2.0, p.acc2, 1.0);
        }
    }
    txt(c, "TOP END", 40, 116, Face::M14, p.dim, -1, 0.0);
    let cap = match m.media % 4 {
        0 | 1 => "WOW AND FLUTTER",
        2 => "LOW RATE, ALIASING",
        _ => "FULL BANDWIDTH",
    };
    txt(c, cap, 40, 266, Face::M14, p.dim, -1, 0.0);
    note(c, p, "What the loop is recorded through. Tap a card, or tap the chip at the top to cycle.", 292);
    for i in 0..4 {
        let r = media_rect(i);
        let on = m.media % 4 == i;
        {
            let mut pen = Pen::new(c);
            pen.rect(r.x as f32, r.y as f32, r.w as f32, r.h as f32, if on { p.acc } else { p.card }, 1.0, N_);
            pen.disc(r.x as f32 + 24.0, r.y as f32 + 44.0, 10.0, MEDIA_LED[i], 1.0, N_);
        }
        txt(c, MEDIA_NAMES[i], r.x + 44, r.y + 40, Face::C24, if on { p.on_t } else { p.fg }, -1, 1.0);
        txt(c, MEDIA_SUB[i], r.x + 44, r.y + 66, Face::M14, if on { p.on_t } else { p.dim }, -1, 0.0);
    }
    txt(c, "THE DOT IS THE QUALITY LED COLOUR ON THE MODULE", 260, 306, Face::M14, p.dim, -1, 0.0);
}

fn draw_throws(c: &mut Canvas, m: &Model) {
    let p = &m.pal;
    frame(c, m, S_THROWS);
    let by_hand = !m.seed_locked;
    let r = SEED_PAD;
    Pen::new(c).rect(r.x as f32, r.y as f32, r.w as f32, r.h as f32, if m.seed_on { p.acc } else if by_hand { p.acc2 } else { p.card }, 1.0, N_);
    txt(c, "SEED", r.x + r.w / 2, r.y + 74, Face::C46, if by_hand || m.seed_on { p.on_t } else { p.fg }, 0, 4.0);
    txt(c, if by_hand { "BY HAND" } else { "FREE-RUNNING" }, r.x + r.w / 2, r.y + 102, Face::M14, if by_hand { p.on_t } else { p.dim }, 0, 0.0);
    note(c, p, if by_hand { "Seeding by hand. Hold the pad 1.5 s to free-run." } else { "Seed free-running. Tap the pad to seed by hand." }, 262);
    for (i, (name, sub)) in THROWS.iter().enumerate() {
        tile(c, p, throw_rect(i), name, sub, m.thr == Some(i), Face::C24, p.acc);
    }
    txt(c, "HOLD A PAD TO THROW THE CONTROL.", 260, 306, Face::M14, p.dim, -1, 0.0);
    txt(c, "LET GO AND IT RETURNS.", 260, 326, Face::M14, p.dim, -1, 0.0);
}

fn draw_routes(c: &mut Canvas, m: &Model) {
    let p = &m.pal;
    frame(c, m, S_ROUTES);
    for (row, name) in ROUTE_ROWS.iter().enumerate() {
        let y = 98 + row as i32 * 44;
        txt(c, name, 24, y + 25, Face::C16, p.fg, -1, 1.5);
        for (i, (_, label)) in TARGETS.iter().enumerate() {
            let r = route_rect(row, i);
            let on = m.routes[row] == Some(i);
            Pen::new(c).rect(r.x as f32, r.y as f32, r.w as f32, r.h as f32, if on { p.acc } else { p.card }, 1.0, N_);
            txt(c, label, r.x + r.w / 2, r.y + 24, Face::C14, if on { p.on_t } else { p.fg }, 0, 0.4);
        }
    }
    txt(c, "TRY THE HANDS", 24, 290, Face::S14, p.dim, -1, 0.0);
    txt(c, "DRAG A BAR TO STAND IN FOR A HAND OVER THE SENSOR", 150, 290, Face::M14, p.dim, -1, 0.0);
    for (side, name) in ["HAND L", "HAND R"].iter().enumerate() {
        let by = hand_y(side) as f32;
        let v = m.hands[side].clamp(0.0, 1.0);
        txt(c, name, 24, by as i32 + 16, Face::C14, p.dim, -1, 1.0);
        let mut pen = Pen::new(c);
        pen.rect(HAND_X0, by + 6.0, HAND_W, 6.0, p.hair, 1.0, N_);
        pen.rect(HAND_X0, by + 6.0, HAND_W * v, 6.0, p.acc, 1.0, N_);
        pen.disc(HAND_X0 + HAND_W * v, by + 9.0, 9.0, p.fg, 1.0, N_);
    }
}

fn draw_moments(c: &mut Canvas, m: &Model) {
    let p = &m.pal;
    frame(c, m, S_MOMENTS);
    for i in 0..8 {
        let r = moment_rect(i);
        let on = m.mom_on == Some(i);
        Pen::new(c).rect(r.x as f32, r.y as f32, r.w as f32, r.h as f32, if on { p.acc } else { p.card }, 1.0, N_);
        txt(c, &(i + 1).to_string(), r.x + 12, r.y + 28, Face::C24, if on { p.on_t } else { p.dim }, -1, 0.0);
        match &m.moments[i] {
            Some(v) => {
                let mut pen = Pen::new(c);
                for (j, x) in v.iter().enumerate() {
                    let h = x.clamp(0.0, 1.0) * 56.0;
                    pen.rect(r.x as f32 + 40.0 + j as f32 * 16.0, r.y as f32 + 92.0 - h, 10.0, h + 1.0, if on { p.on_t } else { p.acc }, if on { 1.0 } else { 0.9 }, N_);
                }
            }
            None => {
                txt(c, "EMPTY", r.x + 88, r.y + 62, Face::C16, p.dim, 0, 2.0);
            }
        }
    }
    txt(c, "TAP TO RECALL A WHOLE SOUND. HOLD A SLOT TO STORE THE CURRENT ONE IN IT.", 24, 346, Face::M14, p.dim, -1, 0.0);
}

fn draw_buffer(c: &mut Canvas, m: &Model) {
    let p = &m.pal;
    frame(c, m, S_BUFFER);
    let (x0, w, cy) = (24.0f32, 752.0f32, 154.0f32);
    let grains = &m.tracker.grains;
    let secs = m.buffer_s();
    {
        let mut pen = Pen::new(c);
        pen.rect(x0, 98.0, w, 112.0, p.card, 1.0, N_);
        for i in 0..300 {
            let pr = i as f32 / 299.0;
            let v = m.view.overview[((pr * (OVERVIEW - 1) as f32) as usize).min(OVERVIEW - 1)].clamp(0.0, 1.0).powf(0.6);
            let lit = grains.iter().any(|g| (pr - g.age).abs() < (0.01f32).max(g.dur / secs * 0.5));
            pen.rect(x0 + 4.0 + i as f32 * (w - 8.0) / 300.0, cy - v * 46.0, 1.8, v * 92.0 + 1.0, if lit { p.acc } else { p.dim }, if lit { 1.0 } else { 0.55 }, N_);
        }
        for g in grains {
            let a = ((m.secs - g.born) / (g.dur + 0.25)).clamp(0.0, 1.0);
            let x = x0 + 4.0 + g.age * (w - 8.0);
            pen.line(x, 102.0, x, 206.0, 1.5, if g.pan < 0.0 { p.acc } else { p.acc2 }, 0.8 * (1.0 - a).max(0.2), N_);
        }
        let tx = x0 + 4.0 + m.pot(POT_TIME) * (w - 8.0);
        pen.rect(tx - 1.0, 98.0, 2.0, 112.0, p.fg, 1.0, N_);
        pen.poly(&[(tx - 7.0, 98.0), (tx + 7.0, 98.0), (tx, 110.0)], p.fg, 1.0);
        let n = grains.len().min(32);
        for i in 0..32 {
            pen.rect(x0 + i as f32 * (w / 32.0), 224.0, w / 32.0 - 5.0, 24.0, if i < n { if i % 2 == 1 { p.acc } else { p.acc2 } } else { p.card }, 1.0, N_);
        }
    }
    let n = grains.len().min(32);
    let frozen = m.freeze || m.view.frozen != 0;
    txt(c, &format!("GRAINS {n} / 32"), 24, 282, Face::C24, p.fg, -1, 1.5);
    txt(c, &format!("MODE  {}", m.mode_name()), 284, 282, Face::C24, p.fg, -1, 1.5);
    txt(c, if frozen { "FROZEN" } else { "LIVE" }, 544, 282, Face::C24, if frozen { p.acc } else { p.fg }, -1, 1.5);
    txt(c, &format!("LOOP {:.1} S · {} · TAP THE LOOP TO MOVE TIME", secs, if m.stereo() { "STEREO" } else { "MONO" }), 24, 312, Face::M14, p.dim, -1, 0.0);
}

/// Screen `sc` on an 800 x 432 canvas of its own.
pub fn draw_screen(m: &Model, sc: usize, c: &mut Canvas) {
    match sc {
        S_HOME => draw_home(c, m),
        S_INPUTS => draw_inputs(c, m),
        S_QUALITY => draw_quality(c, m),
        S_GRAINS => slider_page(c, m, sc, "Size: bottom third plays grains backwards, fully up it becomes a delay. Pitch snaps to musical steps."),
        S_RANDOM => slider_page(c, m, sc, "Centre is off. Up adds randomness, down attenuates incoming CV."),
        S_MIX => slider_page(c, m, sc, "What comes round again, how much of it you hear, and how much room it sits in."),
        S_THROWS => draw_throws(c, m),
        S_ROUTES => draw_routes(c, m),
        S_MOMENTS => draw_moments(c, m),
        _ => draw_buffer(c, m),
    }
}

// ------------------------------------------------------------------------------------------------ over the slide

fn draw_fixed(c: &mut Canvas, m: &Model) {
    let p = &m.pal;
    // the half-moon: a ring with its left half filled
    {
        let mut pen = Pen::new(c);
        pen.ring(MOON_X, MOON_Y, 12.0, 2.0, p.fg, 1.0, N_);
        let half: Vec<(f32, f32)> = (0..=24).map(|k| {
            let a = PI / 2.0 + k as f32 / 24.0 * PI;
            (MOON_X + 12.0 * a.cos(), MOON_Y + 12.0 * a.sin())
        }).collect();
        pen.poly(&half, p.fg, 1.0);
        // the bar
        pen.rect(0.0, BAR_RULE as f32, 800.0, (H - BAR_RULE) as f32, p.bg, 1.0, N_);
        pen.rect(0.0, BAR_RULE as f32, 800.0, 1.0, p.hair, 1.0, N_);
        pen.rect(BAR_X, TRACK_Y as f32, BAR_W, 2.0, p.hair, 1.0, N_);
        let sw = BAR_W / N as f32;
        let f = (m.scroll / MAX_SCROLL).clamp(0.0, 1.0);
        pen.rect(BAR_X + f * (BAR_W - sw), TRACK_Y as f32 - 3.0, sw, 8.0, p.acc, 1.0, N_);
    }
    let sw = BAR_W / N as f32;
    for (i, name) in NAMES.iter().enumerate() {
        let near = (m.scroll - i as f32 * W as f32).abs() < W as f32 / 2.0;
        txt(c, name, (BAR_X + (i as f32 + 0.5) * sw) as i32, NAME_Y, if near { Face::S14 } else { Face::C14 }, if near { p.fg } else { p.dim }, 0, 0.6);
    }
    let w = txt(c, "PLATTER", 24, READOUT_Y, Face::M14, p.dim, -1, 1.0);
    let l = label_of(m.lit);
    let w2 = txt(c, l, 24 + w + 14, READOUT_Y, Face::S14, p.fg, -1, 0.5);
    txt(c, &val(m, m.lit), 24 + w + 14 + w2 + 14, READOUT_Y, Face::S14, p.fg, -1, 0.0);
    if !m.status.is_empty() {
        txt(c, &ui_kit::elide(&m.status.to_uppercase(), Face::M14, 0.5, 300), 776, READOUT_Y, Face::M14, p.acc, 1, 0.5);
    }
}

/// The whole window: the screens at the view, the moon and the bar over them.
pub fn draw_all(m: &Model) -> Vec<u8> {
    let mut out = Canvas::new(W as usize, H as usize);
    out.fill(m.pal.bg);
    let sc = m.scroll.clamp(0.0, MAX_SCROLL);
    let a = (sc / W as f32).floor() as usize;
    let off = (sc - a as f32 * W as f32).round() as i32;
    for (k, s) in [a, a + 1].into_iter().enumerate() {
        if s >= N || (k == 1 && off == 0) {
            continue;
        }
        let mut page = Canvas::new(W as usize, H as usize);
        draw_screen(m, s, &mut page);
        let dx = k as i32 * W - off;
        for y in 0..H {
            let (x0, x1) = (dx.max(0), (dx + W).min(W));
            if x1 <= x0 {
                break;
            }
            let src = ((y * W + (x0 - dx)) * 4) as usize;
            let dst = ((y * W + x0) * 4) as usize;
            let n = ((x1 - x0) * 4) as usize;
            out.px[dst..dst + n].copy_from_slice(&page.px[src..src + n]);
        }
    }
    draw_fixed(&mut out, m);
    out.px
}
