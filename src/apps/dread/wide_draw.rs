//! The drawing half of DREAD's wide picture (`wide.rs` owns the state, the geometry and the touch): the two palettes,
//! the few shapes the canvas does not have (a filled polygon with soft edges, a line with an opacity), the obelisk
//! slab, and the live picture that sits under the title of every slider page (`vis`). Flat colours only: a fill, a
//! stroke, never a gradient.
//!
//! The pictures draw what the sliders of their page change, from the engine's own numbers: the unit of every control
//! comes from `params::value`, the filter curve is the ladder measured by `ui::filter_response`, the arpeggiator
//! pattern is the engine's 16 step mask, the delay time the engine's table of beats.

use super::engine::Shared;
use super::params::*;
use crate::apps::pedalboard::canvas::{mix, Canvas};
use crate::ui_kit::{self, Face};
use std::f32::consts::{PI, TAU};

/// The colours of one theme.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pal {
    pub paper: u32,
    pub paper2: u32,
    pub slab: u32,
    pub mono: u32,
    pub line: u32,
    pub ink: u32,
    pub dim: u32,
    pub hair: u32,
    pub acc: u32,
    pub amber: u32,
    /// text on an accent fill
    pub on: u32,
}

pub const LIGHT: Pal = Pal { paper: 0xE9E4F2, paper2: 0xD9D1E9, slab: 0x1E1830, mono: 0xCBBCF0, line: 0x4A1FA0, ink: 0x1E1830, dim: 0x6C6485, hair: 0xC3B9DA, acc: 0x6A2FD0, amber: 0xE0901C, on: 0xFFFFFF };
pub const DARK: Pal = Pal { paper: 0x120D1C, paper2: 0x221A36, slab: 0x2B2146, mono: 0x2B2146, line: 0xB06CFF, ink: 0xECE6FA, dim: 0xA094BA, hair: 0x3A2F56, acc: 0xB06CFF, amber: 0xF2A93B, on: 0x120D1C };

pub fn pal(dark: bool) -> Pal {
    if dark {
        DARK
    } else {
        LIGHT
    }
}

// ------------------------------------------------------------------------------------------------ shapes

/// A solid rectangle at fractional coordinates (the edges snap to whole pixels, so a row of bars never shows seams).
pub fn frect(c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, col: u32) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let (x0, y0) = (x.round() as i32, y.round() as i32);
    let (x1, y1) = (((x + w).round() as i32).max(x0 + 1), ((y + h).round() as i32).max(y0 + 1));
    c.rect(x0, y0, x1 - x0, y1 - y0, col);
}

/// A rectangle drawn at an opacity over whatever is there.
pub fn frect_a(c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, col: u32, a: f32) {
    c.rect_a(x.round() as i32, y.round() as i32, (w.round() as i32).max(1), (h.round() as i32).max(1), col, a);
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

/// A line with an opacity (the canvas's own line is always opaque).
pub fn line_a(c: &mut Canvas, x0: f32, y0: f32, x1: f32, y1: f32, t: f32, col: u32, alpha: f32) {
    let (dx, dy) = (x1 - x0, y1 - y0);
    let l2 = (dx * dx + dy * dy).max(1e-6);
    let pad = t + 2.0;
    for yy in ((y0.min(y1) - pad) as i32).max(0)..((y0.max(y1) + pad) as i32).min(c.h) {
        for xx in ((x0.min(x1) - pad) as i32).max(0)..((x0.max(x1) + pad) as i32).min(c.w) {
            let (px, py) = (xx as f32 + 0.5 - x0, yy as f32 + 0.5 - y0);
            let u = ((px * dx + py * dy) / l2).clamp(0.0, 1.0);
            let d = ((px - u * dx).powi(2) + (py - u * dy).powi(2)).sqrt() - t / 2.0;
            c.put(xx, yy, col, (0.5 - d).clamp(0.0, 1.0) * alpha);
        }
    }
}

/// The outline of a closed polygon.
pub fn stroke_poly(c: &mut Canvas, pts: &[(f32, f32)], t: f32, col: u32) {
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        c.line(a.0, a.1, b.0, b.1, t, col);
    }
}

/// A polyline.
pub fn polyline(c: &mut Canvas, pts: &[(f32, f32)], t: f32, col: u32, alpha: f32) {
    for w in pts.windows(2) {
        if alpha >= 0.999 {
            c.line(w[0].0, w[0].1, w[1].0, w[1].1, t, col);
        } else {
            line_a(c, w[0].0, w[0].1, w[1].0, w[1].1, t, col, alpha);
        }
    }
}

/// Text with its baseline at `y`.
pub fn txt(c: &mut Canvas, s: &str, x: i32, y: i32, face: Face, col: u32, align: i8, track: f32) -> i32 {
    ui_kit::text(c, s, x, y, face, col, align, track)
}

/// A star (the favourite mark): five points, filled when `on`, an outline otherwise.
pub fn star(c: &mut Canvas, cx: f32, cy: f32, r: f32, on: bool, col: u32) {
    let pts: Vec<(f32, f32)> = (0..10)
        .map(|i| {
            let a = -PI / 2.0 + i as f32 * PI / 5.0;
            let rr = if i % 2 == 0 { r } else { r * 0.42 };
            (cx + a.cos() * rr, cy + a.sin() * rr)
        })
        .collect();
    if on {
        fill_poly(c, &pts, col, 1.0);
    } else {
        stroke_poly(c, &pts, 1.6, col);
    }
}

/// A left or right pointing triangle.
pub fn tri(c: &mut Canvas, cx: f32, cy: f32, h: f32, right: bool, col: u32) {
    let d = if right { 1.0 } else { -1.0 };
    fill_poly(c, &[(cx - d * h * 0.45, cy - h), (cx + d * h * 0.75, cy), (cx - d * h * 0.45, cy + h)], col, 1.0);
}

/// The obelisk: a chamfered-top slab with a fill that rises from the bottom (or from the middle for a bipolar
/// control), a marker bar at the value, and the outline. `v` is 0..1.
#[allow(clippy::too_many_arguments)]
pub fn slab(c: &mut Canvas, p: &Pal, x: f32, y: f32, w: f32, h: f32, v: f32, col: u32, bip: bool) {
    let cut = (w / 3.0).min(10.0);
    let outline = [(x, y + h), (x, y + cut), (x + cut, y), (x + w - cut, y), (x + w, y + cut), (x + w, y + h)];
    fill_poly(c, &outline, p.paper2, 1.0);
    let v = v.clamp(0.0, 1.0);
    if bip {
        let (mid, vy) = (y + h / 2.0, y + h * (1.0 - v));
        frect(c, x + 2.0, mid.min(vy), w - 4.0, (vy - mid).abs(), col);
        frect(c, x - 3.0, mid - 1.0, w + 6.0, 2.0, p.dim);
    } else {
        let fh = ((h - 2.0) * v).max(0.0);
        if fh > 0.0 {
            let (ix, iy, iw, ih, ic) = (x + 1.0, y + 1.0, w - 2.0, h - 2.0, cut - 1.0);
            if fh <= ih - ic {
                frect(c, ix, iy + ih - fh, iw, fh, col);
            } else {
                let yt = iy + ih - fh;
                let xe = iy + ic - yt;
                fill_poly(c, &[(ix, iy + ih), (ix, iy + ic), (ix + xe, yt), (ix + iw - xe, yt), (ix + iw, iy + ic), (ix + iw, iy + ih)], col, 1.0);
            }
        }
    }
    stroke_poly(c, &outline, 2.0, p.ink);
    frect(c, x - 5.0, y + h * (1.0 - v) - 2.0, w + 10.0, 4.0, p.ink);
}

/// A finished plot of one curve is drawn by `fplot`; these are the helpers every picture uses. The picture is a
/// 208 x 136 panel: a caption line, then the plot area in unit coordinates.
pub struct Plot<'a> {
    pub c: &'a mut Canvas,
    pub p: Pal,
    pub x: f32,
    pub y: f32,
    pub iw: f32,
    pub ih: f32,
    pub y0: f32,
}

impl<'a> Plot<'a> {
    pub fn new(c: &'a mut Canvas, p: Pal, x: i32, y: i32, w: i32, h: i32) -> Plot<'a> {
        fill_poly(c, &[(x as f32, y as f32), ((x + w) as f32, y as f32), ((x + w) as f32, (y + h) as f32), (x as f32, (y + h) as f32)], p.paper2, 1.0);
        stroke_poly(c, &[(x as f32 + 0.5, y as f32 + 0.5), ((x + w) as f32 - 0.5, y as f32 + 0.5), ((x + w) as f32 - 0.5, (y + h) as f32 - 0.5), (x as f32 + 0.5, (y + h) as f32 - 0.5)], 1.0, p.hair);
        Plot { c, p, x: x as f32, y: y as f32, iw: (w - 16) as f32, ih: (h - 30) as f32, y0: (y + 22) as f32 }
    }
    fn px(&self, ux: f32) -> f32 {
        self.x + 8.0 + ux * self.iw
    }
    fn py(&self, uy: f32) -> f32 {
        self.y0 + uy * self.ih
    }
    fn col(&self, col: u32, op: f32) -> u32 {
        if op >= 0.999 {
            col
        } else {
            mix(self.p.paper2, col, op)
        }
    }
    /// A polyline through points in unit coordinates.
    pub fn pl(&mut self, pts: &[(f32, f32)], col: u32, w: f32, op: f32) {
        let v: Vec<(f32, f32)> = pts.iter().map(|q| (self.px(q.0), self.py(q.1))).collect();
        let col = self.col(col, op);
        for s in v.windows(2) {
            self.c.line(s[0].0, s[0].1, s[1].0, s[1].1, w, col);
        }
    }
    /// A curve `f` sampled at `n + 1` places along 0..1.
    pub fn f(&mut self, f: impl Fn(f32) -> (f32, f32), n: usize, col: u32, w: f32, op: f32) {
        let pts: Vec<(f32, f32)> = (0..=n).map(|j| f(j as f32 / n as f32)).collect();
        self.pl(&pts, col, w, op);
    }
    /// A box in unit coordinates.
    pub fn b(&mut self, x: f32, y: f32, w: f32, h: f32, col: u32, op: f32) {
        let col = self.col(col, op);
        frect(self.c, self.px(x), self.py(y), w * self.iw, h * self.ih, col);
    }
    pub fn dot(&mut self, x: f32, y: f32, r: f32, col: u32) {
        self.c.circle(self.px(x), self.py(y), r, col);
    }
    pub fn caption(&mut self, s: &str) {
        let s = ui_kit::clip(s, Face::C14, 1.0, (self.iw as i32) + 8);
        txt(self.c, &s, self.x as i32 + 8, self.y as i32 + 15, Face::C14, self.p.dim, -1, 1.0);
    }
}

fn gs(x: f32, c: f32, w: f32) -> f32 {
    (-((x - c) / w).powi(2)).exp()
}

fn hsh(n: f32) -> f32 {
    let v = (n * 127.1 + 311.7).sin() * 43758.5453;
    v - v.floor()
}

// ------------------------------------------------------------------------------------------------ the pictures

/// What the pictures read: the engine's controls, the measured filter curve and the clock.
pub struct VisIn<'a> {
    pub sh: &'a Shared,
    /// the ladder's magnitude response, 72 points from 30 Hz to 18 kHz, in dB
    pub resp: &'a [f32],
    pub secs: f32,
}

impl VisIn<'_> {
    fn n(&self, p: P) -> f32 {
        self.sh.n(ix(p))
    }
    fn pk(&self, p: P) -> usize {
        self.sh.pick(ix(p))
    }
    fn rv(&self, p: P) -> f32 {
        self.sh.val(ix(p))
    }
}

fn osc_ids(b: bool) -> [P; 8] {
    if b {
        [P::BWave, P::BVoices, P::BDetune, P::BLevel, P::BPw, P::BTable, P::BFm, P::BFmRatio]
    } else {
        [P::AWave, P::AVoices, P::ADetune, P::ALevel, P::APw, P::ATable, P::AFm, P::AFmRatio]
    }
}

/// The 208 x 136 picture of a slider page (`sc` is the screen number). Screens without one draw nothing.
pub fn vis(c: &mut Canvas, p: Pal, sc: usize, x: i32, y: i32, w: i32, h: i32, v: &VisIn) {
    let mut o = Plot::new(c, p, x, y, w, h);
    let t: String;
    match sc {
        2 => {
            let (set, rt, nv) = (SCALE_STEPS[v.pk(P::Scale).min(6)], v.pk(P::Root), 1 + v.pk(P::Voices));
            t = format!("SCALE {} · ROOT {} · {} VOICES", SCALES[v.pk(P::Scale).min(6)], ROOTS[rt.min(11)], nv);
            for i in 0..12usize {
                let on = set.contains(&(((i as i32 - rt as i32 + 12) % 12) as i32));
                let col = if i == rt { p.amber } else if on { p.acc } else { p.hair };
                o.b(i as f32 / 12.0 + 0.004, if on { 0.0 } else { 0.24 }, 1.0 / 12.0 - 0.008, if on { 0.34 } else { 0.1 }, col, 1.0);
            }
            let (gl, dr) = (v.rv(P::Glide), v.n(P::Drift));
            o.f(|x| (x, 0.9 - (1.0 - (-x * 6.0 / (0.15 + gl * 1.4)).exp()) * 0.36 + (x * 60.0).sin() * dr * 0.03), 60, p.ink, 2.0, 1.0);
            o.pl(&[(0.0, 0.9), (1.0, 0.9)], p.hair, 1.0, 1.0);
            o.pl(&[(0.0, 0.54), (1.0, 0.54)], p.hair, 1.0, 1.0);
            for i in 0..8usize {
                let (cx, cy) = (o.x + 14.0 + i as f32 * 10.0, o.y + h as f32 - 6.0);
                if i < nv {
                    o.c.circle(cx, cy, 3.5, p.acc);
                } else {
                    o.c.ring(cx, cy, 3.0, 1.0, p.hair);
                }
            }
        }
        3 => {
            let mask = ARP_MASKS[v.pk(P::ArpPattern).min(7)];
            let (dir, oc, sw, gt) = (v.pk(P::ArpDir), 1 + v.pk(P::ArpOct), v.n(P::ArpSwing), 0.2 + 0.8 * v.n(P::ArpGate));
            t = format!("ARP {} · {} · {} OCT", ARP_RATES[v.pk(P::ArpRate).min(5)], ARP_DIRS[dir.min(5)], oc);
            const ORDER: [f32; 8] = [0.0, 3.0, 1.0, 5.0, 2.0, 6.0, 4.0, 7.0];
            for i in 0..16usize {
                let f = i as f32;
                let m = match dir {
                    0 => f / 15.0,
                    1 => 1.0 - f / 15.0,
                    2 => {
                        if i < 8 {
                            f / 7.0
                        } else {
                            (15.0 - f) / 7.0
                        }
                    }
                    3 => ORDER[i % 8] / 7.0,
                    4 => hsh(f * 3.7 + 5.0),
                    _ => {
                        if i % 2 == 1 {
                            1.0 - (i >> 1) as f32 / 7.0
                        } else {
                            (i >> 1) as f32 / 7.0
                        }
                    }
                }
                .clamp(0.0, 1.0);
                if mask >> i & 1 == 1 {
                    let lv = (0.12 + 0.88 * m) * (0.35 + 0.65 * oc as f32 / 4.0);
                    let x = f / 16.0 + if i % 2 == 1 { sw * 0.04 } else { 0.0 };
                    o.b(x + 0.003, 1.0 - lv, 0.0625 * gt, lv, if i == 0 { p.amber } else { p.acc }, 1.0);
                } else {
                    o.b(f / 16.0 + 0.008, 0.96, 0.045, 0.04, p.hair, 1.0);
                }
            }
        }
        4 | 5 => {
            let ids = osc_ids(sc == 5);
            let (wv, nv, det, lvl) = (v.pk(ids[0]).min(3), 1 + v.pk(ids[1]), v.rv(ids[2]), v.n(ids[3]));
            let (pw, tb, fm, rt) = (v.n(ids[4]), v.n(ids[5]), v.n(ids[6]), FM_RATIO_VAL[v.pk(ids[7]).min(7)]);
            let n = nv.min(7);
            let a = 0.12 + 0.88 * lvl;
            t = format!("{} · {} · UNISON {} · {:.1} ct", if sc == 5 { "B" } else { "A" }, WAVES[wv], nv, det);
            let wave = move |ph: f32, x: f32| -> f32 {
                let q = (((x * 2.0 + ph) % 1.0) + 1.0) % 1.0;
                match wv {
                    0 => 2.0 * q - 1.0,
                    1 => {
                        if q < pw {
                            1.0
                        } else {
                            -1.0
                        }
                    }
                    2 => (1.0 - tb) * (2.0 * q - 1.0) + tb * (TAU * q).sin(),
                    _ => (TAU * q + fm * 4.0 * (TAU * q * rt).sin()).sin(),
                }
            };
            for i in 0..n {
                let ph = (i as f32 / (n.max(2) - 1) as f32 - 0.5) * det / 100.0 * 0.5;
                o.f(|x| (x, 0.5 - 0.5 * a * wave(ph, x)), 120, p.acc, 1.4, 0.4);
            }
            o.f(|x| (x, 0.5 - 0.5 * a * wave(0.0, x)), 120, p.acc, 2.6, 1.0);
        }
        6 => {
            t = "SUB · NOISE · CHOIR · METAL".to_string();
            let (sub, noise, nc, choir, vw, sh_, metal, mt) = (v.n(P::SubLevel), v.n(P::NoiseLevel), v.n(P::NoiseColor), v.n(P::ChoirLevel), v.n(P::Vowel), (v.n(P::ChoirShift) - 0.5) * 0.2, v.n(P::MetalLevel), v.n(P::MetalTone));
            o.f(|x| (x, 1.0 - (sub * gs(x, 0.1, 0.07)).clamp(0.0, 1.0) * 0.95), 80, p.acc, 2.0, 1.0);
            o.f(|x| (x, 1.0 - (noise * 0.3 * (1.0 + (nc * 2.0 - 1.0) * (x * 2.0 - 1.0))).clamp(0.0, 1.0) * 0.95), 40, p.dim, 2.0, 1.0);
            o.f(|x| (x, 1.0 - (choir * (gs(x, 0.22 + 0.08 * vw + sh_, 0.05) + 0.8 * gs(x, 0.42 + 0.14 * vw + sh_, 0.05) + 0.5 * gs(x, 0.68 + sh_, 0.06))).clamp(0.0, 1.0) * 0.95), 100, p.amber, 2.0, 1.0);
            o.f(
                |x| {
                    let mut s = 0.0;
                    for q in [0.3f32, 0.37, 0.5, 0.61, 0.8] {
                        s += gs(x, q + (mt - 0.5) * 0.1, 0.012);
                    }
                    (x, 1.0 - (metal * s).clamp(0.0, 1.0) * 0.95)
                },
                200,
                p.ink,
                1.6,
                1.0,
            );
        }
        7 => {
            let (m, cn, f2, mx) = (v.pk(P::FiltMode).min(4), v.n(P::Cutoff), v.pk(P::F2Mode).min(2), v.n(P::F2Mix));
            t = format!("FILTER {}{}", FILTER_MODES_P[m], if f2 > 0 { format!(" + {}", F2_MODES[f2]) } else { String::new() });
            let (f2f, f2r) = (v.n(P::F2Freq), v.n(P::F2Res));
            let resp = v.resp;
            o.f(
                |x| {
                    // the real ladder, measured; with a second filter the mock's formant bumps or comb teeth lie over it
                    let mut amp = if resp.len() > 1 {
                        let k = x * (resp.len() - 1) as f32;
                        let (i0, fr) = (k.floor() as usize, k - k.floor());
                        let db = resp[i0.min(resp.len() - 1)] * (1.0 - fr) + resp[(i0 + 1).min(resp.len() - 1)] * fr;
                        10f32.powf(db / 20.0)
                    } else {
                        1.0
                    };
                    if f2 == 1 {
                        amp *= (1.0 - mx) + mx * (0.2 + 0.8 * (gs(x, 0.2 + 0.5 * f2f, 0.06) + gs(x, 0.3 + 0.6 * f2f, 0.05)));
                    }
                    if f2 == 2 {
                        amp *= (1.0 - mx) + mx * (0.55 + 0.45 * (0.3 + f2r * 0.7) * (x * (8.0 + f2f * 30.0) * PI).cos());
                    }
                    (x, 1.0 - amp.clamp(0.0, 1.15) * 0.86)
                },
                120,
                p.acc,
                2.6,
                1.0,
            );
            o.pl(&[(cn, 0.0), (cn, 1.0)], p.amber, 1.5, 1.0);
            o.pl(&[(0.0, 1.0), (1.0, 1.0)], p.hair, 1.0, 1.0);
        }
        8 => {
            t = "TRANSFER · DRIVE FOLD GRIT".to_string();
            let (dr, fo, gm, imp) = (v.n(P::Drive), v.n(P::Fold), v.n(P::GritMix), v.n(P::Impact));
            let lev = 2f32.powf(v.rv(P::GritBits) - 1.0);
            o.pl(&[(0.0, 1.0), (0.68, 0.0)], p.hair, 1.0, 1.0);
            o.f(
                |x| {
                    let u = (x * 2.0 - 1.0) * 1.6;
                    let mut y = super::ui::shape(u, dr, fo).clamp(-1.4, 1.4) / 1.4;
                    let q = (y * lev).round() / lev;
                    y = (1.0 - gm) * y + gm * q;
                    (x * 0.68, 0.5 - 0.5 * y.clamp(-1.0, 1.0))
                },
                160,
                p.acc,
                2.6,
                1.0,
            );
            o.f(|x| (0.74 + x * 0.26, 1.0 - imp * (-x * 5.0).exp() * 0.95), 40, p.amber, 2.4, 1.0);
            let (lx, ly) = (o.px(0.74), o.y + h as f32 - 3.0);
            txt(o.c, "IMPACT", lx as i32, ly as i32, Face::C14, p.dim, -1, 1.0);
        }
        9 => {
            t = "AMP · ENV2 · ENV3 (SQRT TIME)".to_string();
            let sets = [([P::AmpA, P::AmpD, P::AmpS, P::AmpR], p.acc), ([P::FltA, P::FltD, P::FltS, P::FltR], p.amber), ([P::ModA, P::ModD, P::ModS, P::ModR], p.ink)];
            let mut mxs = 0.0f32;
            for (k, _) in &sets {
                mxs = mxs.max(v.rv(k[0]).sqrt() + v.rv(k[1]).sqrt() + 0.8 + v.rv(k[3]).sqrt());
            }
            for (k, col) in &sets {
                let (a, d, r) = (v.rv(k[0]).sqrt() / mxs, v.rv(k[1]).sqrt() / mxs, v.rv(k[3]).sqrt() / mxs);
                let (s, hold) = (v.n(k[2]), 0.8 / mxs);
                o.pl(&[(0.0, 1.0), (a, 0.0), (a + d, 1.0 - s), (a + d + hold, 1.0 - s), (a + d + hold + r, 1.0)], *col, 2.4, 1.0);
            }
            o.pl(&[(0.0, 1.0), (1.0, 1.0)], p.hair, 1.0, 1.0);
        }
        10 => {
            t = "LFO 1 · LFO 2 · EVOLVE".to_string();
            let lw = |u: f32, sh: usize, cy: f32| -> f32 {
                let q = u * cy;
                let f = q - q.floor();
                match sh {
                    0 => (TAU * q).sin(),
                    1 => 4.0 * (f - 0.5).abs() - 1.0,
                    2 => 2.0 * f - 1.0,
                    3 => {
                        if f < 0.5 {
                            1.0
                        } else {
                            -1.0
                        }
                    }
                    4 => hsh((q * 2.0).floor()) * 2.0 - 1.0,
                    _ => {
                        let q2 = q * 2.0;
                        let (fl, ff) = (q2.floor(), q2 - q2.floor());
                        let sm = ff * ff * (3.0 - 2.0 * ff);
                        (hsh(fl) + (hsh(fl + 1.0) - hsh(fl)) * sm) * 2.0 - 1.0
                    }
                }
            };
            let (r1, r2, re) = (v.rv(P::Lfo1Rate), v.rv(P::Lfo2Rate), v.rv(P::EvolveRate));
            let (c1, c2, c3) = ((r1 * 1.2 + 0.4).min(20.0), (r2 * 1.2 + 0.4).min(20.0), re * 3.0 + 0.3);
            let (s1, s2) = (v.pk(P::Lfo1Shape).min(5), v.pk(P::Lfo2Shape).min(5));
            o.f(|x| (x, 0.2 - 0.16 * lw(x, s1, c1)), 200, p.acc, 2.2, 1.0);
            o.f(|x| (x, 0.55 - 0.16 * lw(x, s2, c2)), 200, p.amber, 2.2, 1.0);
            o.f(|x| (x, 0.9 - 0.07 * lw(x, 5, c3)), 80, p.ink, 1.6, 1.0);
            // a dot rides each curve at the rate the engine runs it
            let ph = |r: f32, cy: f32| (v.secs * r / cy).fract();
            let (x1, x2) = (ph(r1, c1), ph(r2, c2));
            o.dot(x1, 0.2 - 0.16 * lw(x1, s1, c1), 3.5, p.ink);
            o.dot(x2, 0.55 - 0.16 * lw(x2, s2, c2), 3.5, p.ink);
        }
        13 => {
            let ti = v.pk(P::DlyTime).min(7);
            let (bt, fb, mxd, sp, tone) = (DLY_BEATS[ti], v.n(P::DlyFdbk), v.n(P::DlyMix), v.n(P::DlySpread).max(0.15), v.n(P::DlyTone));
            t = format!("DELAY {} · ENSEMBLE", DLY_TIMES[ti]);
            o.pl(&[(0.0, 0.39), (1.0, 0.39)], p.hair, 1.0, 1.0);
            for i in 0..12usize {
                let x = i as f32 * bt * 0.22;
                if x > 0.97 {
                    break;
                }
                let hh = (fb * 0.95).powi(i as i32) * if i > 0 { 0.2 + 0.8 * mxd } else { 1.0 };
                let op = (0.35 + 0.65 * tone).powf(i as f32 * 0.5);
                o.b(x, 0.39 - 0.36 * hh, 0.03, 0.36 * hh, p.acc, op);
                o.b(x, 0.39, 0.03, 0.36 * hh * sp, p.amber, op);
            }
            let (er, ed, em) = (v.rv(P::EnsRate), v.n(P::EnsDepth), v.n(P::EnsMix));
            let cyc = 1.0 + er * 3.0;
            o.f(|x| (x, 0.9 + (x * cyc * TAU).sin() * ed * 0.08), 100, p.ink, 2.0, 0.3 + 0.7 * em);
        }
        14 => {
            t = "HALL · ABYSS (0-90 s)".to_string();
            let (dc, pre, ab) = (v.rv(P::HallDecay), v.rv(P::HallPre) / 1000.0, v.rv(P::AbyssDecay));
            let (hm, am) = (0.2 + 0.8 * v.n(P::HallMix), 0.2 + 0.8 * v.n(P::AbyssMix));
            let (fh, fa) = (v.pk(P::HallFreeze) > 0, v.pk(P::AbyssFreeze) > 0);
            let (damp, shim, size) = (v.n(P::HallDamp), v.n(P::AbyssShimmer), v.n(P::HallSize));
            o.f(
                |x| {
                    let tt = x * x * 90.0;
                    let l = if tt < pre {
                        0.0
                    } else if fh {
                        1.0
                    } else {
                        (-6.9 * (tt - pre) / dc).exp() * (1.0 - damp * 0.25)
                    };
                    (x, 1.0 - l * hm * 0.95)
                },
                160,
                p.acc,
                2.4,
                1.0,
            );
            o.f(
                |x| {
                    let tt = x * x * 90.0;
                    let mut l = if fa { 1.0 } else { (-6.9 * tt / ab).exp() };
                    l *= 1.0 + 0.25 * shim * (tt * 6.0).sin();
                    (x, 1.0 - (l * am).clamp(0.0, 1.0) * 0.95)
                },
                160,
                p.amber,
                2.0,
                1.0,
            );
            for i in 0..6 {
                let te = pre + 0.02 + i as f32 * (0.01 + size * 0.03);
                o.b((te / 90.0).sqrt(), 0.55, 0.012, 0.45, p.ink, 0.6);
            }
        }
        15 => {
            let on = v.pk(P::SpecFreeze) > 0;
            t = format!("WIDTH · CEILING · SPEC FREEZE {}", if on { "ON" } else { "OFF" });
            let (lv, wd) = (10f32.powf(v.rv(P::Ceiling) / 20.0), v.n(P::Width));
            let (cx, cy) = (o.px(0.2), o.py(0.5));
            let (rx, ry) = ((0.02 + 0.18 * wd) * o.iw, 0.4 * o.ih);
            let ell: Vec<(f32, f32)> = (0..48).map(|k| (cx + (k as f32 / 48.0 * TAU).cos() * rx, cy + (k as f32 / 48.0 * TAU).sin() * ry)).collect();
            fill_poly(o.c, &ell, p.acc, 0.25);
            stroke_poly(o.c, &ell, 2.0, p.acc);
            o.pl(&[(0.2, 0.0), (0.2, 1.0)], p.hair, 1.0, 1.0);
            o.pl(&[(0.45, 0.5 - 0.45 * lv), (1.0, 0.5 - 0.45 * lv)], p.amber, 1.0, 0.8);
            o.pl(&[(0.45, 0.5 + 0.45 * lv), (1.0, 0.5 + 0.45 * lv)], p.amber, 1.0, 0.8);
            o.f(|x| (0.45 + x * 0.55, 0.5 - 0.45 * (1.3 * (x * 18.85).sin()).clamp(-lv, lv)), 120, p.acc, 2.4, 1.0);
        }
        _ => return,
    }
    o.caption(&t);
}
