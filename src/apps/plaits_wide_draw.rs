//! The drawing half of PLAITS's wide picture (`plaits_wide.rs` owns the state, the geometry and the touch): the two
//! palettes, the few shapes the canvas does not have, and the thirteen screens. Flat colours only: a fill, a stroke,
//! never a gradient. Everything that is not an upright rectangle is anti-aliased: lines and curves by the distance to
//! the stroke (`Canvas::line`, `circle`, `ring`), polygons by exact coverage (`fill_poly`), a rectangle at a fractional
//! place by the share of each pixel it covers (`rectf`), so nothing steps.
//!
//! The live pictures read the app's own numbers: the analyser's spectrum and waveform, the modulators' history and
//! values, the envelope's stage and level, the held pads, the stick and the hands.

use super::wide::*;
use super::*;
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::{self, Face};
use crate::ui_kit::wide_kit::Rect;
use std::f32::consts::{PI, TAU};

/// The colours of one theme.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pal {
    pub paper: u32,
    pub paper2: u32,
    pub ink: u32,
    pub dim: u32,
    pub hair: u32,
    pub grid: u32,
    pub ac: u32,
    pub ac2: u32,
    /// a chosen cell, and the text on it
    pub on: u32,
    pub on_t: u32,
}

pub const LIGHT: Pal = Pal { paper: 0xF3EFE3, paper2: 0xEBE6D6, ink: 0x13213A, dim: 0x6A7284, hair: 0xCFC9B6, grid: 0xB4AD98, ac: 0x1D4FD6, ac2: 0xD6402B, on: 0x13213A, on_t: 0xF3EFE3 };
pub const DARK: Pal = Pal { paper: 0x0E1830, paper2: 0x16233F, ink: 0xE4ECFF, dim: 0x8D9BBD, hair: 0x263556, grid: 0x34466D, ac: 0x6F9BFF, ac2: 0xFF7A62, on: 0xE4ECFF, on_t: 0x0E1830 };

// ------------------------------------------------------------------------------------------------ shapes

/// The size in pixels of a face (for the audit: nothing is under 14).
pub fn face_px(f: Face) -> i32 {
    match f {
        Face::R14 | Face::M14 | Face::S14 | Face::C14 => 14,
        Face::C16 => 16,
        Face::C24 => 24,
        Face::C46 => 46,
        _ => 24,
    }
}

#[cfg(test)]
thread_local! {
    /// every text drawn since the last clear: (the words, where, the face's size), for the layout audit
    pub static TEXTS: std::cell::RefCell<Vec<(String, Rect, i32)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Text with its baseline at `y`; `align` -1 left, 0 centre, 1 right of `x`.
pub fn txt(c: &mut Canvas, s: &str, x: i32, y: i32, face: Face, col: u32, align: i8, track: f32) -> i32 {
    #[cfg(test)]
    {
        let w = ui_kit::width(s, face, track);
        let px = face_px(face);
        let x0 = match align {
            0 => x - w / 2,
            a if a > 0 => x - w,
            _ => x,
        };
        TEXTS.with(|t| t.borrow_mut().push((s.to_string(), Rect::new(x0, y - px * 8 / 10, w, px), px)));
    }
    ui_kit::text(c, s, x, y, face, col, align, track)
}

/// A rectangle at fractional coordinates, each edge pixel blended by the share it covers.
pub fn rectf(c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, col: u32) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let (x1, y1) = (x + w, y + h);
    for yy in (y.floor() as i32).max(0)..(y1.ceil() as i32).min(c.h) {
        let cy = ((yy + 1) as f32).min(y1) - (yy as f32).max(y);
        for xx in (x.floor() as i32).max(0)..(x1.ceil() as i32).min(c.w) {
            let cx = ((xx + 1) as f32).min(x1) - (xx as f32).max(x);
            c.put(xx, yy, col, cx * cy);
        }
    }
}

/// A filled polygon (even-odd), edges softened by four sub-scanlines and exact horizontal coverage.
pub fn fill_poly(c: &mut Canvas, pts: &[(f32, f32)], col: u32, alpha: f32) {
    if pts.len() < 3 || alpha <= 0.0 {
        return;
    }
    let (mut y0, mut y1, mut x0, mut x1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    for p in pts {
        y0 = y0.min(p.1);
        y1 = y1.max(p.1);
        x0 = x0.min(p.0);
        x1 = x1.max(p.0);
    }
    let (ya, yb) = ((y0.floor() as i32).max(0), (y1.ceil() as i32).min(c.h));
    let (xa, xb) = ((x0.floor() as i32).max(0), (x1.ceil() as i32).min(c.w));
    if xb <= xa || yb <= ya {
        return;
    }
    const SUB: usize = 4;
    let mut cov = vec![0.0f32; (xb - xa) as usize];
    let mut xs: Vec<f32> = Vec::with_capacity(pts.len());
    for y in ya..yb {
        cov.iter_mut().for_each(|v| *v = 0.0);
        for s in 0..SUB {
            let sy = y as f32 + (s as f32 + 0.5) / SUB as f32;
            xs.clear();
            for i in 0..pts.len() {
                let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                if (a.1 <= sy && b.1 > sy) || (b.1 <= sy && a.1 > sy) {
                    xs.push(a.0 + (sy - a.1) / (b.1 - a.1) * (b.0 - a.0));
                }
            }
            xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            for pair in xs.chunks_exact(2) {
                let (l, r) = (pair[0].max(xa as f32), pair[1].min(xb as f32));
                if r <= l {
                    continue;
                }
                for px in (l.floor() as i32)..(r.ceil() as i32) {
                    let (cl, cr) = ((px as f32).max(l), ((px + 1) as f32).min(r));
                    cov[(px - xa) as usize] += (cr - cl) / SUB as f32;
                }
            }
        }
        for (k, v) in cov.iter().enumerate() {
            if *v > 0.004 {
                c.put(xa + k as i32, y, col, v.min(1.0) * alpha);
            }
        }
    }
}

/// A polyline of anti-aliased segments `t` thick.
pub fn polyline(c: &mut Canvas, pts: &[(f32, f32)], t: f32, col: u32) {
    for w in pts.windows(2) {
        c.line(w[0].0, w[0].1, w[1].0, w[1].1, t, col);
    }
}

/// A left or right pointing triangle.
pub fn tri(c: &mut Canvas, cx: f32, cy: f32, h: f32, right: bool, col: u32) {
    let d = if right { 1.0 } else { -1.0 };
    fill_poly(c, &[(cx - d * h * 0.45, cy - h), (cx + d * h * 0.75, cy), (cx - d * h * 0.45, cy + h)], col, 1.0);
}

fn outline(c: &mut Canvas, r: Rect, t: i32, col: u32) {
    c.rect(r.x, r.y, r.w, t, col);
    c.rect(r.x, r.y + r.h - t, r.w, t, col);
    c.rect(r.x, r.y, t, r.h, col);
    c.rect(r.x + r.w - t, r.y, t, r.h, col);
}

/// Grid paper: a ground with hairlines (`nx` columns, `ny` rows) and a rule top and bottom.
pub fn grid_paper(c: &mut Canvas, p: &Pal, r: Rect, nx: i32, ny: i32) {
    c.rect(r.x, r.y, r.w, r.h, p.paper2);
    for i in 1..nx {
        c.rect(r.x + (i * r.w + nx / 2) / nx, r.y, 1, r.h, p.hair);
    }
    for j in 1..ny {
        c.rect(r.x, r.y + (j * r.h + ny / 2) / ny, r.w, 1, p.hair);
    }
    c.rect(r.x, r.y, r.w, 1, p.grid);
    c.rect(r.x, r.y + r.h - 1, r.w, 1, p.grid);
}

/// The words cut into lines no wider than `max` pixels.
pub fn wrap(s: &str, face: Face, max: i32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for w in s.split_whitespace() {
        let next = if cur.is_empty() { w.to_string() } else { format!("{cur} {w}") };
        if ui_kit::width(&next, face, 0.0) > max && !cur.is_empty() {
            lines.push(std::mem::take(&mut cur));
            cur = w.to_string();
        } else {
            cur = next;
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

fn hash(k: f32, s: f32) -> f32 {
    let x = (k * 127.1 + s * 311.7).sin() * 43758.547;
    x - x.floor()
}
fn gs(k: f32, c: f32, w: f32) -> f32 {
    (-((k - c) * (k - c)) / (2.0 * w * w)).exp()
}

/// A thumbnail of an engine's spectrum for the engine list: the first twelve partials of a made-up picture of the family
/// (the same estimate for every engine, at the knobs' centre; it is a glyph, not a measurement).
fn glyph_amps(e: usize) -> [f32; 12] {
    const NB: usize = 40;
    let (h, t, m) = (0.5f32, 0.5f32, 0.5f32);
    let dft = |f: &dyn Fn(f32) -> f32| -> [f32; NB + 1] {
        let n = 96usize;
        let y: Vec<f32> = (0..n).map(|i| f(i as f32 / n as f32 * TAU)).collect();
        let mut o = [0f32; NB + 1];
        for (k, ok) in o.iter_mut().enumerate().skip(1) {
            let (mut re, mut im) = (0f32, 0f32);
            for (i, v) in y.iter().enumerate() {
                let a = k as f32 * i as f32 / n as f32 * TAU;
                re += v * a.cos();
                im += v * a.sin();
            }
            *ok = re.hypot(im) / n as f32 * 2.0;
        }
        o
    };
    let mut a = [0f32; NB + 1];
    let r8 = [1.0f32, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 9.0];
    let each = |a: &mut [f32; NB + 1], f: &dyn Fn(f32) -> f32| {
        for (k, v) in a.iter_mut().enumerate().skip(1) {
            let x = f(k as f32);
            *v = if x.is_finite() { x } else { 0.0 };
        }
    };
    match e {
        0 => {
            let c = 1.5 + t * t * 30.0;
            each(&mut a, &|k| 1.0 / k / (1.0 + (k / c).powi(4)).sqrt() + m * 2.2 * gs(k, c, 0.9) / k * c * 0.12);
        }
        1 => a = dft(&|x| (x + (t * 5.0) * (x * (1.0 + (h * 3.0).round())).sin() + m * 2.0 * (2.0 * x).sin() * t).sin()),
        2..=4 => {
            let r = r8[(h * 7.99) as usize] + (e as f32 - 2.0);
            let i = t * 5.0;
            a = dft(&|x| (x + i * (r * x).sin() + m * i * 0.7 * ((r + 1.0) * x).sin()).sin());
        }
        5 => each(&mut a, &|k| (k * (1.0 + h * 5.0) + t * 9.0).sin().abs() / k.powf(0.4 + m * 1.3)),
        6 => each(&mut a, &|k| (1.0 / k) * (1.0 + 0.8 * (k * (0.5 + h * 2.0)).cos()) / (1.0 + (k / (3.0 + m * 30.0)).powi(4)).sqrt() * (1.0 + t * 0.4 * (k * 3.1).sin())),
        7 => {
            let w = 0.08 + h * 0.42;
            each(&mut a, &|k| (PI * k * w).sin().abs() / k);
        }
        8 => {
            let pw = 0.5 - t * 0.44;
            each(&mut a, &|k| (1.0 - m) * ((PI * k * pw).sin().abs() / k * 0.6 + if (k as i32) % 2 == 1 { 0.8 / (k * k) } else { 0.0 }) + m / k * 0.9);
        }
        9 => {
            a = dft(&|x| {
                let s = (1.0 - h) * x.sin() + h * (2.0 / PI) * x.sin().asin();
                let v = s * (1.0 + t * 5.0) + m * 0.6 * (1.0 + x.sin());
                ((v + 1.0).rem_euclid(4.0) - 2.0).abs() - 1.0
            })
        }
        10 => {
            let (r, i) = (r8[(h * 7.99) as usize], t * 5.0);
            a = dft(&|x| {
                let mut y = 0.0f32;
                for _ in 0..3 {
                    y = (x + i * (r * x + m * 3.0 * y).sin()).sin();
                }
                y
            })
        }
        11 => each(&mut a, &|k| gs(k, 2.0 + h * 18.0, 0.6 + t * 5.0) / (1.0 + m * k * 0.15)),
        12 => {
            let n = 1.0 + (h * 39.0).floor();
            each(&mut a, &|k| if k <= n { k.powf(-(0.2 + t * 2.0)) * if (k as i32) % 2 == 1 { 1.0 } else { 1.0 - m * 0.95 } } else { 0.0 });
        }
        13 => each(&mut a, &|k| (k * (h * 3.0 + t * 2.4 + m * 1.6)).cos().abs() / k.powf(0.9)),
        14 => {
            let iv = [1.0f32, 1.26, 1.5, 1.78];
            each(&mut a, &|k| iv.iter().map(|r| gs(k, (k / r).round() * r, 0.35)).sum::<f32>() * k.powf(-(0.4 + m * 0.8)));
        }
        15 => {
            let (v, sh) = ([3.0f32, 15.0, 19.0], 1.0 + t * 0.5);
            each(&mut a, &|k| (gs(k, v[0] * sh, 1.6) + 0.7 * gs(k, v[1] * sh, 2.0) + 0.4 * gs(k, v[2] * sh, 2.5)) * (1.0 / k.sqrt() * 2.0));
        }
        16 => each(&mut a, &|k| k.powf(-(0.45 + (1.0 - h) * 0.4)) / (1.0 + (k / (3.0 + t * 34.0)).powi(4)).sqrt() * (1.0 + 0.35 * (k * (1.7 + m * 5.0)).sin())),
        17 => {
            let (cc, w) = (2.0 + t * 30.0, 1.0 + (1.0 - m) * 12.0);
            each(&mut a, &|k| gs(k, cc, w) * (0.6 + 0.4 * hash(k, 7.0)));
        }
        18 => each(&mut a, &|k| (if hash(k, h * 9.0) > 1.0 - (0.15 + h * 0.7) { 1.0 } else { 0.05 }) * gs(k, 5.0 + t * 30.0, 6.0 + m * 20.0)),
        19 | 20 => {
            let (inh, b) = (0.003 + h * 0.05, 1.0 - t);
            each(&mut a, &|k| {
                let f = k * (1.0 + inh * k * k).sqrt();
                (-f * (0.08 + b * 0.5)).exp() * (1.0 + 0.8 * (f * (m * 3.1 + 0.4)).cos()) * if e == 20 { if hash(k, 3.0) > 0.35 { 1.0 } else { 0.15 } } else { 1.0 } / k.sqrt()
            });
        }
        21 => each(&mut a, &|k| gs(k, 1.0, 0.6 + t * 1.4) * (1.0 + h * 2.0) + h * 0.8 * gs(k, 6.0, 5.0) * 0.4 * m),
        22 => each(&mut a, &|k| gs(k, 2.0, 1.5) * (1.0 - h) + (0.2 + m * 0.7) * gs(k, 18.0, 14.0) * (1.0 + t)),
        _ => each(&mut a, &|k| (k / NB as f32).powf(1.1 + (1.0 - t)) * (gs(k, 28.0, 12.0 + m * 10.0) + hash(k, 5.0) * 0.4)),
    }
    let mx = a.iter().skip(1).fold(1e-6f32, |m, v| m.max(*v));
    std::array::from_fn(|k| a[k + 1] / mx)
}

fn glyph(e: usize) -> [f32; 12] {
    static G: std::sync::OnceLock<Vec<[f32; 12]>> = std::sync::OnceLock::new();
    G.get_or_init(|| (0..24).map(glyph_amps).collect())[e % 24]
}

// ------------------------------------------------------------------------------------------------ pieces

/// The title and the two lines of words under it.
fn page_title(c: &mut Canvas, p: &Pal, name: &str, desc: &str) {
    txt(c, name, 24, 34, Face::C24, p.ink, -1, 3.0);
    for (i, l) in wrap(desc, Face::R14, 430).into_iter().take(2).enumerate() {
        txt(c, &l, 24, 56 + i as i32 * 16, Face::R14, p.dim, -1, 0.0);
    }
}

/// The lines under the words of a slider screen (at most three), above the picture.
fn sub_lines(c: &mut Canvas, p: &Pal, s: &str) {
    for (i, l) in wrap(s, Face::R14, 204).into_iter().take(3).enumerate() {
        txt(c, &l, 24, 100 + i as i32 * 16, Face::R14, p.dim, -1, 0.0);
    }
}

/// A tick-scale slider: the rail, ticks every tenth, a fill beside the rail and a marker at the value.
fn slider(c: &mut Canvas, p: &Pal, cx: f32, v: f32, lit: bool) {
    let (top, bot) = (SL_TOP, SL_BOT);
    let col = if lit { p.ac2 } else { p.ac };
    rectf(c, cx - 1.0, top, 2.0, bot - top, p.ink);
    rectf(c, cx - 14.0, top, 28.0, 1.0, p.grid);
    rectf(c, cx - 14.0, bot, 28.0, 1.0, p.grid);
    for q in 0..=10 {
        let len = if q % 5 == 0 { 9.0 } else { 5.0 };
        rectf(c, cx - len, top + q as f32 * (bot - top) / 10.0 - 0.5, len, 1.0, p.ink);
    }
    let y = bot - (bot - top) * v.clamp(0.0, 1.0);
    rectf(c, cx + 3.0, y, 4.0, bot - y, col);
    rectf(c, cx - 13.0, y - 6.0, 26.0, 12.0, col);
    rectf(c, cx - 13.0, y - 1.0, 26.0, 2.0, p.paper);
}

fn real_spectrum(app: &PlaitsApp) -> Vec<f32> {
    app.spectrum_levels()
}

/// Bars of the analyser's bands in a picture box (alternating the two accents).
fn bars(c: &mut Canvas, p: &Pal, r: Rect, lv: &[f32]) {
    let n = lv.len().max(1) as f32;
    let slot = (r.w as f32 - 8.0) / n;
    for (i, v) in lv.iter().enumerate() {
        let b = v.clamp(0.0, 1.0) * (r.h as f32 - 28.0);
        rectf(c, r.x as f32 + 4.0 + i as f32 * slot, (r.y + r.h) as f32 - 4.0 - b, slot - 1.5, b, if i % 2 == 0 { p.ac } else { p.ac2 });
    }
}

fn caption(c: &mut Canvas, p: &Pal, r: Rect, s: &str) {
    txt(c, s, r.x + 6, r.y + 16, Face::M14, p.dim, -1, 0.5);
}

/// A keyboard of fourteen white keys with the notes `hi` (semitones from the first C) lit, and the notes of a scale shaded.
fn kbd(c: &mut Canvas, p: &Pal, x: i32, y: i32, kw: i32, h: i32, hi: &[i32], hi_col: u32) {
    let wk = [0, 2, 4, 5, 7, 9, 11];
    let nw = 14;
    c.rect(x, y, kw * nw, h, p.paper2);
    for i in 0..nw {
        let sem = (i / 7) * 12 + wk[(i % 7) as usize];
        let on = hi.contains(&sem);
        c.rect(x + i * kw + 1, y + 1, kw - 2, h - 2, if on { hi_col } else { p.paper });
        outline(c, Rect::new(x + i * kw + 1, y + 1, kw - 2, h - 2), 1, p.ink);
    }
    for i in 0..nw {
        let pc = (i % 7) as usize;
        if ![0, 1, 3, 4, 5].contains(&pc) {
            continue;
        }
        let sem = (i / 7) * 12 + wk[pc] + 1;
        let on = hi.contains(&sem);
        c.rect(x + (i + 1) * kw - kw * 3 / 10, y, kw * 6 / 10, h * 6 / 10, if on { hi_col } else { p.ink });
    }
}

impl PlaitsApp {
    /// A row of tabs: the chosen one is solid.
    fn seg_row(&self, c: &mut Canvas, p: &Pal, r: Rect, sel: Selection, names: &[String], face: Face) {
        let cur = self.w_pick_index(sel);
        let n = names.len();
        for (i, name) in names.iter().enumerate() {
            let ro = seg_opt(r, n, i);
            let on = i == cur;
            c.rect(ro.x, ro.y, ro.w - 3, ro.h, if on { p.on } else { p.paper2 });
            let s = ui_kit::elide(name, face, 0.4, ro.w - 10);
            txt(c, &s, ro.x + (ro.w - 3) / 2, ro.y + ro.h / 2 + 5, face, if on { p.on_t } else { p.ink }, 0, 0.4);
        }
    }

    /// A caption over a choice, red when the choice is lit.
    fn cap(&self, c: &mut Canvas, p: &Pal, x: i32, y: i32, sel: Selection) {
        txt(c, &self.w_label(sel), x, y, Face::C14, if self.w.lit == sel { p.ac2 } else { p.dim }, -1, 0.6);
    }

    /// A cell that steps (target, assign): label, value, the lit frame and two small arrows.
    fn cell(&self, c: &mut Canvas, p: &Pal, r: Rect, label: &str, value: &str, sel: Selection, hot: bool) {
        c.rect(r.x, r.y, r.w, r.h, p.paper2);
        if self.w.lit == sel {
            outline(c, r, 2, p.ac2);
        }
        txt(c, label, r.x + 10, r.y + 19, Face::C16, p.ink, -1, 0.5);
        let v = ui_kit::elide(value, Face::C24, 0.3, r.w - 54);
        txt(c, &v, r.x + 10, r.y + r.h - 12, Face::C24, if hot { p.ac } else { p.dim }, -1, 0.3);
        tri(c, (r.x + r.w - 34) as f32, (r.y + 16) as f32, 5.0, false, p.dim);
        tri(c, (r.x + r.w - 16) as f32, (r.y + 16) as f32, 5.0, true, p.dim);
    }

    /// The sliders of a screen: value above, name below, the lit one in red.
    fn sliders(&self, c: &mut Canvas, p: &Pal, sels: &[Selection], labels: &[&str]) {
        let n = sels.len();
        for (i, sel) in sels.iter().enumerate() {
            let cx = col_x(i, n);
            self.slider_at(c, p, *sel, cx, labels.get(i).map(|s| s.to_string()), n);
        }
    }

    fn slider_at(&self, c: &mut Canvas, p: &Pal, sel: Selection, cx: f32, label: Option<String>, n: usize) {
        let lit = self.w.lit == sel;
        slider(c, p, cx, self.w_norm(sel), lit);
        let vt = self.w_slider_text(sel);
        let face = if vt.chars().count() > 5 { Face::S14 } else if n >= 8 { Face::C16 } else { Face::C24 };
        txt(c, &vt, cx.round() as i32, SL_TOP as i32 - 10, face, if lit { p.ac2 } else { p.ink }, 0, 0.0);
        let lab = label.unwrap_or_else(|| self.w_label(sel));
        let lines: Vec<String> = match lab.find(|ch| ch == ' ' || ch == '/') {
            Some(at) if lab.chars().count() > 8 => {
                let cut = at + 1;
                vec![lab[..cut].trim_end().to_string(), lab[cut..].trim_start().to_string()]
            }
            _ => vec![lab.clone()],
        };
        let room = col_sp(n) as i32 - 2;
        for (k, l) in lines.iter().take(2).enumerate() {
            let l = ui_kit::elide(l, Face::C14, 0.2, room);
            txt(c, &l, cx.round() as i32, SL_BOT as i32 + 22 + k as i32 * 16, Face::C14, if lit { p.ac2 } else { p.dim }, 0, 0.2);
        }
    }

    // ---------------------------------------------------------------------------------------- the pictures

    fn pic_spectrum(&self, c: &mut Canvas, p: &Pal, r: Rect) {
        grid_paper(c, p, r, 8, 4);
        bars(c, p, r, &real_spectrum(self));
        caption(c, p, r, "SPECTRUM");
    }

    fn pic_env(&self, c: &mut Canvas, p: &Pal, r: Rect) {
        grid_paper(c, p, r, 8, 4);
        let pr = &self.params;
        let a = adsr_time(pr.attack.get(), 1.0);
        let d = adsr_time(pr.decay.get(), 2.0);
        let rl = adsr_time(pr.release.get(), 2.0);
        let s = pr.sustain.get();
        let hold = 0.6f32;
        let tot = a + d + hold + rl;
        let sx = |t: f32| r.x as f32 + 6.0 + t / tot * (r.w as f32 - 12.0);
        let sy = |v: f32| (r.y + r.h) as f32 - 8.0 - v * (r.h as f32 - 26.0);
        let pts = [(sx(0.0), sy(0.0)), (sx(a), sy(1.0)), (sx(a + d), sy(s)), (sx(a + d + hold), sy(s)), (sx(tot), sy(0.0))];
        polyline(c, &pts, 2.5, p.ac);
        // the dot: where the real envelope is now
        let level = pr.env_level.get().clamp(0.0, 1.0);
        let t = match adsr_stage_from_code(pr.env_stage.load(Ordering::Relaxed)) {
            AdsrStage::Idle => 0.0,
            AdsrStage::Attack => level * a,
            AdsrStage::Decay => a + (1.0 - level) / (1.0 - s).max(0.01) * d,
            AdsrStage::Sustain => a + d + hold * 0.5,
            AdsrStage::Release => a + d + hold + (1.0 - level / s.max(0.01)).clamp(0.0, 1.0) * rl,
        };
        c.circle(sx(t), sy(level), 5.0, p.ac2);
        caption(c, p, Rect::new(r.x + 110, r.y, r.w - 110, r.h), if pr.env_mode.load(Ordering::Relaxed) == 0 { "SYNTH" } else { "PLUCK" });
    }

    fn pic_rate(&self, c: &mut Canvas, p: &Pal, r: Rect) {
        grid_paper(c, p, r, 8, 4);
        let slot = self.w.slot.min(NUM_MOD_SLOTS - 1);
        let hist: Vec<f32> = self.params.mod_history[slot].try_lock().map(|h| h.iter().copied().collect()).unwrap_or_default();
        let n = hist.len();
        if n > 1 {
            let pts: Vec<(f32, f32)> = hist.iter().enumerate().map(|(i, v)| (r.x as f32 + 2.0 + i as f32 / (MOD_HISTORY_LEN - 1) as f32 * (r.w as f32 - 4.0), (r.y + r.h / 2) as f32 - v.clamp(-1.0, 1.0) * r.h as f32 * 0.38)).collect();
            polyline(c, &pts, 2.5, p.ac);
        }
        caption(c, p, r, &format!("{}  {:.2} HZ", MOD_SLOT_NAMES[slot].to_uppercase(), self.params.mod_rate[slot].get()));
    }

    fn pic_depth(&self, c: &mut Canvas, p: &Pal, r: Rect) {
        grid_paper(c, p, r, 5, 4);
        for (i, name) in ["H", "T", "M", "D", "C"].iter().enumerate() {
            let bx = r.x as f32 + 10.0 + i as f32 * 38.0;
            let base = match i {
                0 => self.params.harmonics.get(),
                1 => self.params.timbre.get(),
                2 => self.params.morph.get(),
                3 => self.params.decay.get(),
                _ => self.params.colour.get(),
            };
            let live = self.w_eff(i);
            let full = r.h as f32 - 40.0;
            let by = (r.y + r.h) as f32 - 20.0;
            // the base as a dotted frame, what is heard as a solid bar
            let (bh, lh) = (base * full, live * full);
            for k in 0..((bh / 4.0).ceil() as i32) {
                let yy = by - bh + k as f32 * 4.0;
                rectf(c, bx, yy, 1.5, 2.0, p.ink);
                rectf(c, bx + 26.5, yy, 1.5, 2.0, p.ink);
            }
            for k in 0..7 {
                rectf(c, bx + k as f32 * 4.0, by - bh - 0.75, 2.5, 1.5, p.ink);
            }
            rectf(c, bx + 5.0, by - lh, 18.0, lh, p.ac);
            txt(c, name, (bx + 14.0) as i32, (r.y + r.h) as i32 - 4, Face::M14, p.dim, 0, 0.0);
        }
        caption(c, p, r, "BASE VS LIVE");
    }

    fn pic_voice(&self, c: &mut Canvas, p: &Pal, r: Rect) {
        grid_paper(c, p, r, 1, 1);
        let chord = self.params.chord_mode.load(Ordering::Relaxed);
        let ct = self.params.chord_type.load(Ordering::Relaxed) as usize % CHORD_TYPES.len();
        let mut iv = vec![0i32];
        if chord {
            iv.extend(CHORD_TYPES[ct].1.iter().copied());
        }
        kbd(c, p, r.x + 6, r.y + 36, 14, r.h - 46, &iv, p.ac2);
        let poly = self.params.poly_mode.load(Ordering::Relaxed);
        let cap = if chord { format!("{} · {} NOTES", CHORD_TYPES[ct].0.to_uppercase(), iv.len()) } else { "SINGLE NOTES".to_string() };
        caption(c, p, r, &cap);
        if chord && poly {
            txt(c, "CHORDS NEED MONO", r.x + 6, r.y + 32, Face::M14, p.ac2, -1, 0.3);
        }
    }

    fn pic_arp(&self, c: &mut Canvas, p: &Pal, r: Rect) {
        grid_paper(c, p, r, 8, 4);
        let held = self.params.held.try_lock().map(|h| *h).unwrap_or([false; 16]);
        let mut ranks: Vec<usize> = (0..16usize).filter(|rk| held[pad_rank(*rk as i32) as usize]).collect();
        let any = !ranks.is_empty();
        if !any {
            ranks = vec![0, 3, 5, 7];
        }
        ranks.sort();
        let n = ranks.len().min(8);
        let pat = self.params.arp.pattern.load(Ordering::Relaxed) as usize % ARP_PATTERN_NAMES.len();
        let seq: Vec<usize> = (0..8usize)
            .map(|i| match pat {
                0 => i % n,
                1 => n - 1 - i % n,
                2 => {
                    let m = (n * 2).saturating_sub(2).max(1);
                    let k = i % m;
                    if k < n { k } else { m - k }
                }
                _ => (hash(i as f32, 5.0) * n as f32) as usize % n,
            })
            .collect();
        let on = self.params.arp.enabled.load(Ordering::Relaxed);
        let rate = self.params.arp.rate_hz.get();
        let step = ((self.w.secs * rate) as usize) % 8;
        let unit = (r.h as f32 - 30.0) / n as f32;
        for (i, v) in seq.iter().enumerate() {
            let slot = (r.w as f32 - 12.0) / 8.0;
            let h = (*v + 1) as f32 * unit;
            rectf(c, r.x as f32 + 6.0 + i as f32 * slot + 2.0, (r.y + r.h) as f32 - 8.0 - h, slot - 4.0, h, if on && any && i == step { p.ac2 } else { p.ac });
        }
        caption(c, p, r, &format!("{}{}", if on { "ARP " } else { "ARP OFF · " }, ARP_PATTERN_NAMES[pat].to_uppercase()));
    }

    fn pic_assign(&self, c: &mut Canvas, p: &Pal, r: Rect) {
        grid_paper(c, p, r, 4, 4);
        let (sx, sy) = ((r.x + 52) as f32, (r.y + r.h / 2 + 8) as f32);
        c.ring(sx, sy, 40.0, 1.5, p.ink);
        let st = self.w.live.stick;
        c.circle(sx + st[0].clamp(-1.0, 1.0) * 31.0, sy - st[1].clamp(-1.0, 1.0) * 31.0, 8.0, p.ac2);
        txt(c, "STICK", sx as i32, r.y + 16, Face::M14, p.dim, 0, 0.0);
        let vals = [("L", self.w.live.hands[0]), ("R", self.w.live.hands[1]), ("W", self.w.live.wheel), ("A", self.w.live.at)];
        for (i, (nm, v)) in vals.iter().enumerate() {
            let bx = (r.x + 104 + i as i32 * 26) as f32;
            let v = v.clamp(0.0, 1.0);
            let (top, h) = (r.y as f32 + 26.0, r.h as f32 - 38.0);
            rectf(c, bx, top, 16.0, h, p.paper);
            rectf(c, bx, top + h * (1.0 - v), 16.0, h * v, p.ac);
            txt(c, nm, bx as i32 + 8, r.y + 16, Face::M14, p.dim, 0, 0.0);
        }
    }

    fn pic_range(&self, c: &mut Canvas, p: &Pal, r: Rect) {
        grid_paper(c, p, r, 8, 4);
        let br = self.expr.bend_range;
        caption(c, p, r, &format!("BEND +/-{} ST", br));
        let (x0, x1, y) = (r.x as f32 + 10.0, (r.x + r.w) as f32 - 10.0, (r.y + r.h / 2 + 4) as f32);
        rectf(c, x0, y - 1.0, x1 - x0, 2.0, p.ink);
        for q in 0..=4 {
            rectf(c, x0 + q as f32 * (x1 - x0) / 4.0 - 0.5, y - 6.0, 1.0, 12.0, p.ink);
        }
        let t = (self.w.live.bend.clamp(-1.0, 1.0) + 1.0) / 2.0;
        c.circle(x0 + t * (x1 - x0), y, 7.0, p.ac2);
        txt(c, &format!("HAND {} ST", self.expr.hand_range), r.x + 6, r.y + r.h - 12, Face::M14, p.dim, -1, 0.3);
    }

    // ---------------------------------------------------------------------------------------- the screens

    /// Screen `sc` drawn on an 800 x 432 canvas of its own (paper ground; the bar and the frame are drawn over it).
    pub(super) fn w_draw_screen(&self, sc: usize, c: &mut Canvas, p: &Pal) {
        c.fill(p.paper);
        match sc {
            S_HOME => self.d_home(c, p),
            S_ENGINES => self.d_engines(c, p),
            S_TONE => self.d_tone(c, p),
            S_ENV => self.d_env(c, p),
            S_VOICE => self.d_voice(c, p),
            S_RATE => self.d_rate(c, p),
            S_DEPTH => self.d_depth(c, p),
            S_TARGET => self.d_target(c, p),
            S_ARP => self.d_arp(c, p),
            S_ASSIGN => self.d_assign(c, p),
            S_RANGE => self.d_range(c, p),
            S_KEYS => self.d_keys(c, p),
            _ => self.d_scope(c, p),
        }
    }

    fn d_home(&self, c: &mut Canvas, p: &Pal) {
        let name = self.engine_name().to_uppercase();
        let w = txt(c, "PLAITS", 24, 34, Face::C24, p.ink, -1, 3.0);
        txt(c, &name, 24 + w + 18, 34, Face::C24, p.ac, -1, 1.5);
        for (i, pr) in PRESETS.iter().enumerate() {
            let r = preset_rect(i);
            let on = self.w_preset_on(i);
            c.rect(r.x, r.y, r.w, r.h, if on { p.on } else { p.paper2 });
            txt(c, pr.0, r.x + r.w / 2, r.y + 17, Face::C14, if on { p.on_t } else { p.ink }, 0, 0.6);
        }
        c.rect(0, 78, W, 1, p.ink);
        // the wave: the real output of the voice
        let wr = Rect::new(24, 86, 516, 100);
        grid_paper(c, p, wr, 20, 4);
        let wv = self.waveform_samples();
        let n = wv.len().max(2);
        let pts: Vec<(f32, f32)> = wv.iter().enumerate().map(|(i, v)| (wr.x as f32 + i as f32 / (n - 1) as f32 * wr.w as f32, (wr.y + wr.h / 2) as f32 - v * wr.h as f32 * 0.44)).collect();
        polyline(c, &pts, 2.5, p.ac);
        txt(c, "WAVE", wr.x + 6, wr.y + 16, Face::M14, p.dim, -1, 0.5);
        // the spectrum: the real bands
        let sr = Rect::new(24, 192, 516, 100);
        c.rect(sr.x, sr.y, sr.w, sr.h, p.paper2);
        bars(c, p, sr, &real_spectrum(self));
        txt(c, "SPECTRUM", sr.x + 6, sr.y + 16, Face::M14, p.dim, -1, 0.5);
        // the engine ticker
        txt(c, "ENGINES", 560, 98, Face::M14, p.dim, -1, 1.0);
        let len = self.params.table().len();
        let cur = self.params.engine_index();
        for k in 0..6usize {
            let q = (cur + k + len - 3) % len;
            let r = home_eng_rect(k);
            let on = k == 3;
            c.rect(r.x, r.y, r.w, r.h, if on { p.on } else { p.paper2 });
            txt(c, &format!("{:02}", q + 1), r.x + 10, r.y + 19, Face::M14, if on { p.on_t } else { p.dim }, -1, 0.0);
            txt(c, &ui_kit::elide(&self.params.table().names[q].to_uppercase(), Face::C16, 0.5, r.w - 56), r.x + 44, r.y + 20, Face::C16, if on { p.on_t } else { p.ink }, -1, 0.5);
        }
        // the five macros
        for (i, sel) in MACROS.iter().enumerate() {
            let r = macro_rect(i);
            let lit = self.w.lit == *sel;
            let v = self.w_norm(*sel);
            let ev = self.w_eff(if i == 4 { 4 } else { i });
            txt(c, &self.w_label(*sel), r.x, 322, Face::C14, if lit { p.ac2 } else { p.dim }, -1, 0.6);
            rectf(c, r.x as f32, 330.0, r.w as f32, 1.0, p.ink);
            for q in 0..=10 {
                rectf(c, r.x as f32 + q as f32 * r.w as f32 / 10.0 - 0.5, 331.0, 1.0, if q % 5 == 0 { 10.0 } else { 5.0 }, p.ink);
            }
            rectf(c, r.x as f32 + v * r.w as f32 - 3.5, 338.0, 7.0, 16.0, if lit { p.ac2 } else { p.ac });
            rectf(c, r.x as f32 + ev * r.w as f32 - 1.0, 333.0, 2.0, 5.0, p.ac2);
            txt(c, &self.leaf_value(*sel), r.x, 384, Face::C24, p.ink, -1, 0.0);
        }
    }

    fn d_engines(&self, c: &mut Canvas, p: &Pal) {
        page_title(c, p, "ENGINES", "24 engines in 3 banks. Tap one. Firmware changes the list and the control names.");
        let names: Vec<String> = self.w_pick_names(Selection::Firmware);
        self.seg_row(c, p, FW_RECT, Selection::Firmware, &names, Face::S14);
        c.rect(0, 84, W, 1, p.ink);
        let cur = self.params.engine_index();
        let tbl = self.params.table();
        for b in 0..3usize {
            txt(c, &format!("BANK {} · {}-{}", b + 1, b * 8 + 1, b * 8 + 8), 24 + b as i32 * 256, 100, Face::M14, p.dim, -1, 0.5);
        }
        for q in 0..tbl.len().min(24) {
            let r = bank_cell(q);
            let on = q == cur;
            c.rect(r.x, r.y, r.w, r.h, if on { p.on } else { p.paper2 });
            txt(c, &format!("{:02}", q + 1), r.x + 8, r.y + 18, Face::M14, if on { p.on_t } else { p.dim }, -1, 0.0);
            txt(c, &ui_kit::elide(&tbl.names[q].to_uppercase(), Face::C16, 0.4, 144), r.x + 40, r.y + 19, Face::C16, if on { p.on_t } else { p.ink }, -1, 0.4);
            let g = glyph(q);
            for (k, a) in g.iter().enumerate() {
                let h = (a * 16.0).max(1.0);
                rectf(c, (r.x + 190) as f32 + k as f32 * 4.2, (r.y + 22) as f32 - h, 3.0, h, if on { p.on_t } else { p.ac });
            }
        }
    }

    fn d_tone(&self, c: &mut Canvas, p: &Pal) {
        page_title(c, p, "TONE", "Harmonics, Timbre, Morph and the output colour for the engine you chose. Names change with the engine.");
        let names = self.params.table().params[self.params.engine_index()];
        sub_lines(c, p, &format!("{}: {}.", self.engine_name().to_uppercase(), names.join(", ").to_uppercase()));
        self.pic_spectrum(c, p, PIC);
        self.sliders(c, p, &lit_list(S_TONE), &[]);
    }

    fn d_env(&self, c: &mut Canvas, p: &Pal) {
        page_title(c, p, "ENV", "How a note starts, holds and ends. Pluck mode strikes and decays by itself.");
        sub_lines(c, p, "ATTACK, DECAY, SUSTAIN AND RELEASE SHAPE EVERY NOTE.");
        self.pic_env(c, p, PIC);
        self.sliders(c, p, &lit_list(S_ENV), &[]);
    }

    fn d_voice(&self, c: &mut Canvas, p: &Pal) {
        page_title(c, p, "VOICE", "Mono or poly, chords, what the engine does when you let go.");
        self.pic_voice(c, p, Rect::new(24, 88, 208, 112));
        c.rect(0, 84, W, 1, p.ink);
        for (sel, col, row) in VOICE_SEGS {
            let r = voice_seg_rect(col, row);
            self.cap(c, p, r.x, r.y - 6, sel);
            let names = self.w_pick_names(sel);
            self.seg_row(c, p, r, sel, &names, Face::C16);
        }
        self.cap(c, p, 24, 216, Selection::ChordType);
        let cur = self.w_pick_index(Selection::ChordType);
        for (i, ct) in CHORD_TYPES.iter().enumerate() {
            let r = chord_chip(i);
            let on = i == cur;
            c.rect(r.x, r.y, r.w, r.h, if on { p.on } else { p.paper2 });
            txt(c, &ct.0.to_uppercase(), r.x + r.w / 2, r.y + 17, Face::C14, if on { p.on_t } else { p.ink }, 0, 0.4);
        }
    }

    fn d_rate(&self, c: &mut Canvas, p: &Pal) {
        page_title(c, p, "RATE", "Speed of each of the nine modulators, 0.05 to 20 Hz.");
        sub_lines(c, p, "LFO 1 TO 4, SAMPLE AND HOLD, FOLLOWER, RAMP, DRIFT AND THE SEQUENCER.");
        self.pic_rate(c, p, PIC);
        self.sliders(c, p, &lit_list(S_RATE), &SLOT_SHORT);
    }

    fn d_depth(&self, c: &mut Canvas, p: &Pal) {
        page_title(c, p, "DEPTH", "How hard each modulator pushes its target, from nothing to full.");
        sub_lines(c, p, "DOTTED BARS ARE YOUR SETTING, SOLID BARS ARE WHAT YOU HEAR.");
        self.pic_depth(c, p, PIC);
        self.sliders(c, p, &lit_list(S_DEPTH), &SLOT_SHORT);
    }

    fn d_target(&self, c: &mut Canvas, p: &Pal) {
        page_title(c, p, "TARGET", "What each modulator moves. A modulator can also speed up or slow down another one.");
        c.rect(0, 84, W, 1, p.ink);
        for i in 0..NUM_MOD_SLOTS {
            let r = target_cell(i);
            let t = self.params.mod_target[i].load(Ordering::Relaxed);
            let lit = self.w.lit == Selection::ModTarget(i);
            c.rect(r.x, r.y, r.w, r.h, p.paper2);
            if lit {
                outline(c, r, 2, p.ac2);
            }
            txt(c, &MOD_SLOT_NAMES[i].to_uppercase(), r.x + 10, r.y + 22, Face::C16, p.ink, -1, 0.5);
            txt(c, &format!("DEPTH {:.2}", self.params.mod_depth[i].get()), r.x + r.w - 10, r.y + 22, Face::M14, p.dim, 1, 0.0);
            c.rect(r.x + 10, r.y + 30, r.w - 20, 1, p.hair);
            let name = ui_kit::elide(&format!("> {}", target_name(t).to_uppercase()), Face::C24, 0.3, r.w - 20);
            txt(c, &name, r.x + 10, r.y + 58, Face::C24, if t != 0 { p.ac } else { p.dim }, -1, 0.3);
        }
    }

    fn d_arp(&self, c: &mut Canvas, p: &Pal) {
        page_title(c, p, "ARP", "Held keys step through on their own. Choose the pattern and the speed.");
        sub_lines(c, p, "THE ARP USES THE PADS YOU HOLD, ONE STEP AT A TIME.");
        self.pic_arp(c, p, PIC);
        self.cap(c, p, 264, 100, Selection::ArpOn);
        let on = self.w_pick_names(Selection::ArpOn);
        self.seg_row(c, p, ARP_ON_RECT, Selection::ArpOn, &on, Face::C24);
        self.cap(c, p, 264, 180, Selection::ArpPattern);
        let cur = self.w_pick_index(Selection::ArpPattern);
        for (i, nm) in ARP_PATTERN_NAMES.iter().enumerate() {
            let r = arp_pat_rect(i);
            c.rect(r.x, r.y, r.w, r.h, if i == cur { p.on } else { p.paper2 });
            txt(c, &nm.to_uppercase(), r.x + r.w / 2, r.y + 31, Face::C16, if i == cur { p.on_t } else { p.ink }, 0, 0.4);
        }
        self.slider_at(c, p, Selection::ArpRate, ARP_RATE_X, Some("RATE".to_string()), 1);
    }

    fn d_assign(&self, c: &mut Canvas, p: &Pal) {
        page_title(c, p, "ASSIGN", "Pick what the stick, your hands, the wheel and pressure move.");
        sub_lines(c, p, "EACH CONTROL CAN MOVE ONE PLAITS VALUE.");
        self.pic_assign(c, p, PIC);
        for (i, sel) in ASSIGN_SELS.iter().enumerate() {
            let r = assign_cell(i);
            let idx = self.w_pick_index(*sel);
            let name = self.w_pick_names(*sel)[idx].clone();
            self.cell(c, p, r, &self.w_label(*sel), &name, *sel, idx != 0);
        }
    }

    fn d_range(&self, c: &mut Canvas, p: &Pal) {
        page_title(c, p, "RANGE", "How far the hands and the bend reach. Theremin turns the right hand into pitch.");
        sub_lines(c, p, "VELOCITY CAN OPEN THE COLOUR. AUDIO IN CAN MOVE A VALUE.");
        self.pic_range(c, p, PIC);
        self.sliders(c, p, &[Selection::HandRange, Selection::BendRange], &[]);
        for (sel, r, y) in [(Selection::Theremin, THEREMIN_RECT, 100), (Selection::VelColour, VELCOL_RECT, 168)] {
            self.cap(c, p, r.x, y, sel);
            let names = self.w_pick_names(sel);
            self.seg_row(c, p, r, sel, &names, Face::C16);
        }
        self.cap(c, p, 460, 236, Selection::AudioIn);
        let cur = self.w_pick_index(Selection::AudioIn);
        for (i, nm) in self.w_pick_names(Selection::AudioIn).iter().enumerate() {
            let r = audio_chip(i);
            c.rect(r.x, r.y, r.w - 3, r.h, if i == cur { p.on } else { p.paper2 });
            txt(c, &ui_kit::elide(nm, Face::C14, 0.2, r.w - 10), r.x + (r.w - 3) / 2, r.y + 18, Face::C14, if i == cur { p.on_t } else { p.ink }, 0, 0.2);
        }
    }

    fn d_keys(&self, c: &mut Canvas, p: &Pal) {
        page_title(c, p, "KEYS", "Root note, scale and the piano roll of the sixteen pads.");
        c.rect(0, 84, W, 1, p.ink);
        self.cap(c, p, 24, 100, Selection::RootNote);
        let cur = self.w_pick_index(Selection::RootNote);
        for (i, nm) in ROOT_NAMES.iter().enumerate() {
            let r = root_cell(i);
            c.rect(r.x, r.y, r.w, r.h, if i == cur { p.on } else { p.paper2 });
            txt(c, nm, r.x + r.w / 2, r.y + 24, Face::S14, if i == cur { p.on_t } else { p.ink }, 0, 0.0);
        }
        self.cap(c, p, 300, 100, Selection::ScaleType);
        let cur = self.w_pick_index(Selection::ScaleType);
        for (i, s) in SCALE_TYPES.iter().enumerate() {
            let r = scale_cell(i);
            c.rect(r.x, r.y, r.w, r.h, if i == cur { p.on } else { p.paper2 });
            txt(c, &ui_kit::elide(&s.0.to_uppercase(), Face::C14, 0.3, r.w - 14), r.x + 8, r.y + 17, Face::C14, if i == cur { p.on_t } else { p.ink }, -1, 0.3);
        }
        self.cap(c, p, 24, 212, Selection::RollVisible);
        let names = self.w_pick_names(Selection::RollVisible);
        self.seg_row(c, p, ROLL_SEG, Selection::RollVisible, &names, Face::S14);
        // the roll height as a sideways slider
        let lit = self.w.lit == Selection::RollHeight;
        self.cap(c, p, 24, 272, Selection::RollHeight);
        txt(c, &self.leaf_value(Selection::RollHeight), 276, 272, Face::S14, p.ink, 1, 0.0);
        let (x0, w, y) = (ROLL_SLIDER.x as f32, ROLL_SLIDER.w as f32, 298.0);
        rectf(c, x0, y - 1.0, w, 2.0, p.ink);
        for q in 0..=10 {
            rectf(c, x0 + q as f32 * w / 10.0 - 0.5, y + 2.0, 1.0, if q % 5 == 0 { 9.0 } else { 5.0 }, p.ink);
        }
        let v = self.w_norm(Selection::RollHeight);
        rectf(c, x0, y - 1.0, w * v, 2.0, if lit { p.ac2 } else { p.ac });
        rectf(c, x0 + v * w - 6.0, y - 9.0, 12.0, 18.0, if lit { p.ac2 } else { p.ac });
        // the roll itself: the sixteen pads as keys, the held ones lit, the height as set (scaled to the room there is)
        if self.params.roll_visible.load(Ordering::Relaxed) {
            let rh = self.params.roll_height.load(Ordering::Relaxed);
            let h = 28 + (rh - MIN_ROLL_HEIGHT) * 40 / (MAX_ROLL_HEIGHT - MIN_ROLL_HEIGHT);
            let top = ROLL_STRIP_BOTTOM - h;
            let held = self.params.held.try_lock().map(|g| *g).unwrap_or([false; 16]);
            for i in 0..16i32 {
                let note = self.params.note_for(i);
                let black = BLACK_KEYS[note.rem_euclid(12) as usize];
                let on = held[pad_rank(i) as usize];
                let r = Rect::new(24 + i * 47, top, 46, h);
                c.rect(r.x, r.y, r.w, r.h, if on { p.ac2 } else if black { p.hair } else { p.paper2 });
                if h >= 34 {
                    txt(c, &note_name(note), r.x + r.w / 2, r.y + r.h - 8, Face::M14, if on { p.on_t } else { p.dim }, 0, 0.0);
                }
            }
        } else {
            txt(c, "PIANO ROLL HIDDEN", 24, ROLL_STRIP_BOTTOM - 6, Face::M14, p.dim, -1, 1.0);
        }
    }

    fn d_scope(&self, c: &mut Canvas, p: &Pal) {
        page_title(c, p, "SCOPE", "Watch the sound while you turn things.");
        txt(c, "VIEW", 400, 44, Face::M14, p.dim, -1, 1.0);
        let cur = self.w_pick_index(Selection::AnalyzerType);
        for (i, nm) in self.w_pick_names(Selection::AnalyzerType).iter().enumerate() {
            let r = scope_tab(i);
            c.rect(r.x, r.y, r.w, r.h, if i == cur { p.on } else { p.paper2 });
            txt(c, nm, r.x + r.w / 2, r.y + 19, Face::C14, if i == cur { p.on_t } else { p.ink }, 0, 0.6);
        }
        c.rect(0, 84, W, 1, p.ink);
        let r = Rect::new(24, 92, 752, 284);
        grid_paper(c, p, r, 16, 8);
        match cur {
            0 => {
                let lv = real_spectrum(self);
                let n = lv.len().max(1) as f32;
                let slot = (r.w as f32 - 16.0) / n;
                for (i, v) in lv.iter().enumerate() {
                    let b = v * (r.h as f32 - 34.0);
                    rectf(c, r.x as f32 + 8.0 + i as f32 * slot, (r.y + r.h) as f32 - 8.0 - b, slot - 3.0, b, if i % 2 == 0 { p.ac } else { p.ac2 });
                }
                for db in [0.0f32, -12.0, -24.0, -36.0, -48.0] {
                    let y = (r.y + r.h) as f32 - 8.0 - (db - MIN_DB) / (MAX_DB - MIN_DB) * (r.h as f32 - 34.0);
                    txt(c, &format!("{} DB", db as i32), r.x + r.w - 6, y as i32 + 14, Face::M14, p.dim, 1, 0.0);
                }
            }
            1 => {
                let wv = self.waveform_samples();
                let n = wv.len().max(2);
                let pts: Vec<(f32, f32)> = wv.iter().enumerate().map(|(i, v)| (r.x as f32 + i as f32 / (n - 1) as f32 * r.w as f32, (r.y + r.h / 2) as f32 - v * r.h as f32 * 0.42)).collect();
                polyline(c, &pts, 2.5, p.ac);
            }
            2 => {
                let (pk, rms) = self.level_meters();
                let (pdb, rdb) = (self.params.peak_db.get(), self.params.rms_db.get());
                for (i, (nm, v, db)) in [("PEAK", pk, pdb), ("RMS", rms, rdb)].iter().enumerate() {
                    let by = r.y + 60 + i as i32 * 100;
                    txt(c, nm, r.x + 12, by - 12, Face::M14, p.dim, -1, 0.5);
                    c.rect(r.x + 12, by, r.w - 24, 40, p.paper);
                    rectf(c, (r.x + 12) as f32, by as f32, (r.w - 24) as f32 * v, 40.0, if i == 0 { p.ac2 } else { p.ac });
                    txt(c, &format!("{:.1} DB", db), r.x + r.w - 18, by + 28, Face::C16, p.ink, 1, 0.0);
                }
            }
            _ => {
                let dn = self.params.detected_note.load(Ordering::Relaxed);
                txt(c, &self.detected_note_name(), r.x + r.w / 2, r.y + r.h / 2 + 24, Face::C46, p.ink, 0, 3.0);
                let hz = if dn == NO_PITCH { "NO PITCH".to_string() } else { format!("{:.1} HZ", 440.0 * 2f32.powf((dn as f32 - 69.0) / 12.0)) };
                txt(c, &hz, r.x + r.w / 2, r.y + r.h - 30, Face::C16, p.dim, 0, 1.0);
            }
        }
    }

    /// The bar, the platter's readout, the NOTE key and the theme key: fixed over the screens.
    pub(super) fn w_draw_frame(&self, c: &mut Canvas, p: &Pal) {
        // over the screens' own heads while they travel
        c.rect(380, 6, 380, 40, p.paper);
        let (lab, val) = self.w_readout();
        txt(c, "PLATTER", 392, 30, Face::R14, p.dim, -1, 1.0);
        let line = ui_kit::elide(&format!("{lab}  {val}"), Face::S14, 0.0, 170);
        txt(c, &line, 462, 30, Face::S14, p.ink, -1, 0.0);
        c.rect(NOTE_RECT.x, NOTE_RECT.y, NOTE_RECT.w, NOTE_RECT.h, if self.w.touch { p.ac2 } else { p.paper2 });
        tri(c, (NOTE_RECT.x + 14) as f32, (NOTE_RECT.y + 15) as f32, 5.0, true, if self.w.touch { p.paper } else { p.ink });
        txt(c, "NOTE", NOTE_RECT.x + 24, NOTE_RECT.y + 20, Face::C14, if self.w.touch { p.paper } else { p.ink }, -1, 0.6);
        // the theme key: a ring with the left half filled
        let (tx, ty) = (THEME_RECT.x as f32 + 23.0, THEME_RECT.y as f32 + 19.0);
        c.ring(tx, ty, 12.0, 2.0, p.ink);
        let half: Vec<(f32, f32)> = (0..=32).map(|k| {
            let a = PI / 2.0 + k as f32 / 32.0 * PI;
            (tx + a.cos() * 12.0, ty + a.sin() * 12.0)
        }).collect();
        fill_poly(c, &half, p.ink, 1.0);
        // the bar: position only
        c.rect(0, BAR_Y, W, H - BAR_Y, p.paper);
        c.rect(0, BAR_Y, W, 2, p.ink);
        for (i, name) in SECTIONS.iter().enumerate() {
            let x = SEG_X + i as i32 * SEG_W;
            c.rect(x + 1, SEG_Y, SEG_W - 3, SEG_H, p.paper2);
            let near = (self.w.scroll - i as f32 * W as f32).abs() < W as f32 / 2.0;
            txt(c, name, x + 1 + (SEG_W - 3) / 2, SEG_Y + 16, Face::C14, if near { p.ink } else { p.dim }, 0, 0.0);
        }
        let tx = SEG_X as f32 + self.w.scroll / W as f32 * SEG_W as f32;
        let bw = SEG_W as f32 - 1.0;
        rectf(c, tx, (SEG_Y - 3) as f32, bw, 2.0, p.ink);
        rectf(c, tx, (SEG_Y + SEG_H + 1) as f32, bw, 2.0, p.ink);
        rectf(c, tx, (SEG_Y - 3) as f32, 2.0, SEG_H as f32 + 6.0, p.ink);
        rectf(c, tx + bw - 2.0, (SEG_Y - 3) as f32, 2.0, SEG_H as f32 + 6.0, p.ink);
    }
}

pub const SLOT_SHORT: [&str; 9] = ["LFO 1", "LFO 2", "LFO 3", "LFO 4", "S&H", "FOLLOW", "RAMP", "DRIFT", "SEQ"];
