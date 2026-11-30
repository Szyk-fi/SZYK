//! Patina's forty moving drawings, one per wear (the "Kassett" look): small line drawings in a 48-unit box centred on
//! 0,0, ported from the mockup's `ICO`. `draw(c, i, x, y, size, t, line, accent, bg)` draws wear `i` centred at
//! `x, y`, `size` pixels across, at time `t` seconds.

use crate::apps::beads::ui::{Bl, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::slide_kit::shapes::hs as h;
use std::f32::consts::{PI, TAU};

const N_: Bl = Bl::Normal;
const W: f32 = 2.0;

fn cl(v: f32, a: f32, b: f32) -> f32 {
    v.max(a).min(b)
}

struct Ic<'a> {
    c: &'a mut Canvas,
    m: [f32; 6],
    k: f32,
    x0: f32,
    y0: f32,
    lc: u32,
    ac: u32,
}

impl Ic<'_> {
    fn p(&self, x: f32, y: f32) -> (f32, f32) {
        let m = self.m;
        (self.x0 + (m[0] * x + m[2] * y + m[4]) * self.k, self.y0 + (m[1] * x + m[3] * y + m[5]) * self.k)
    }
    fn s(&self) -> f32 {
        self.k * (self.m[0] * self.m[0] + self.m[1] * self.m[1]).sqrt()
    }
    fn mul(&mut self, n: [f32; 6]) {
        let m = self.m;
        self.m = [m[0] * n[0] + m[2] * n[1], m[1] * n[0] + m[3] * n[1], m[0] * n[2] + m[2] * n[3], m[1] * n[2] + m[3] * n[3], m[0] * n[4] + m[2] * n[5] + m[4], m[1] * n[4] + m[3] * n[5] + m[5]];
    }
    fn tr(&mut self, x: f32, y: f32) {
        self.mul([1.0, 0.0, 0.0, 1.0, x, y]);
    }
    fn scale(&mut self, s: f32) {
        self.mul([s, 0.0, 0.0, s, 0.0, 0.0]);
    }
    /// Degrees about `cx, cy`.
    fn rot(&mut self, deg: f32, cx: f32, cy: f32) {
        let (sn, cs) = deg.to_radians().sin_cos();
        self.tr(cx, cy);
        self.mul([cs, sn, -sn, cs, 0.0, 0.0]);
        self.tr(-cx, -cy);
    }
    #[allow(clippy::too_many_arguments)]
    fn line_w(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, col: u32, w: f32, a: f32) {
        let (p, q) = (self.p(x1, y1), self.p(x2, y2));
        Pen::new(self.c).line(p.0, p.1, q.0, q.1, w, col, a, N_);
    }
    fn l(&mut self, x1: f32, y1: f32, x2: f32, y2: f32) {
        self.line_w(x1, y1, x2, y2, self.lc, W, 1.0);
    }
    fn la(&mut self, x1: f32, y1: f32, x2: f32, y2: f32) {
        self.line_w(x1, y1, x2, y2, self.ac, W, 1.0);
    }
    /// A circle: filled with `fill` if given, its outline in `stroke` (the line colour when neither is given).
    fn o(&mut self, x: f32, y: f32, r: f32, fill: Option<u32>, stroke: Option<u32>) {
        let (p, rr) = (self.p(x, y), r * self.s());
        if let Some(f) = fill {
            Pen::new(self.c).disc(p.0, p.1, rr, f, 1.0, N_);
        }
        let st = if fill.is_some() { stroke } else { Some(stroke.unwrap_or(self.lc)) };
        if let Some(s) = st {
            Pen::new(self.c).ring(p.0, p.1, rr, W, s, 1.0, N_);
        }
    }
    fn ol(&mut self, x: f32, y: f32, r: f32) {
        self.o(x, y, r, None, None);
    }
    fn path(&mut self, pts: &[(f32, f32)], closed: bool, fill: Option<u32>, stroke: Option<u32>, w: f32, a: f32) {
        let mut v: Vec<(f32, f32)> = pts.iter().map(|q| self.p(q.0, q.1)).collect();
        if let Some(f) = fill {
            Pen::new(self.c).poly(&v, f, a);
        }
        if let Some(s) = stroke {
            if closed && !v.is_empty() {
                v.push(v[0]);
            }
            Pen::new(self.c).polyline(&v, w, s, a);
        }
    }
    fn pl(&mut self, pts: &[(f32, f32)]) {
        self.path(pts, false, None, Some(self.lc), W, 1.0);
    }
    fn pla(&mut self, pts: &[(f32, f32)]) {
        self.path(pts, false, None, Some(self.ac), W, 1.0);
    }
    /// A rectangle: filled with `fill` if given, outlined in `stroke` (the line colour when neither is given).
    fn r(&mut self, x: f32, y: f32, w: f32, hh: f32, fill: Option<u32>, stroke: Option<u32>) {
        let pts = [(x, y), (x + w, y), (x + w, y + hh), (x, y + hh)];
        let st = if fill.is_some() { stroke } else { Some(stroke.unwrap_or(self.lc)) };
        self.path(&pts, true, fill, st, W, 1.0);
    }
    fn rl(&mut self, x: f32, y: f32, w: f32, hh: f32) {
        self.r(x, y, w, hh, None, None);
    }
    /// Spokes from `r0` to `r1` round `x, y`.
    #[allow(clippy::too_many_arguments)]
    fn sp(&mut self, x: f32, y: f32, r0: f32, r1: f32, an: f32, n: usize, col: u32) {
        for j in 0..n {
            let q = an + j as f32 * TAU / n as f32;
            self.line_w(x + q.cos() * r0, y + q.sin() * r0, x + q.cos() * r1, y + q.sin() * r1, col, W, 1.0);
        }
    }
    /// The cassette every tape drawing shares.
    fn cas(&mut self, an: f32) {
        let lc = self.lc;
        self.rl(-21.0, -14.0, 42.0, 28.0);
        self.rl(-13.0, -7.0, 26.0, 10.0);
        self.ol(-7.0, -2.0, 3.5);
        self.ol(7.0, -2.0, 3.5);
        self.sp(-7.0, -2.0, 1.0, 3.5, an, 6, lc);
        self.sp(7.0, -2.0, 1.0, 3.5, an * 1.1, 6, lc);
        self.pl(&[(-13.0, 14.0), (-10.0, 8.0), (10.0, 8.0), (13.0, 14.0)]);
    }
}

fn arc(cx: f32, cy: f32, rx: f32, ry: f32, a0: f32, a1: f32, n: usize) -> Vec<(f32, f32)> {
    (0..=n)
        .map(|j| {
            let a = a0 + (a1 - a0) * j as f32 / n as f32;
            (cx + rx * a.cos(), cy + ry * a.sin())
        })
        .collect()
}

fn quad(p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), n: usize) -> Vec<(f32, f32)> {
    (0..=n)
        .map(|j| {
            let v = j as f32 / n as f32;
            let u = 1.0 - v;
            (u * u * p0.0 + 2.0 * u * v * p1.0 + v * v * p2.0, u * u * p0.1 + 2.0 * u * v * p1.1 + v * v * p2.1)
        })
        .collect()
}

fn wave(f: impl Fn(f32) -> f32, x0: f32, x1: f32, n: usize) -> Vec<(f32, f32)> {
    (0..=n)
        .map(|j| {
            let x = x0 + (x1 - x0) * j as f32 / n as f32;
            (x, f(x))
        })
        .collect()
}

/// Wear `i`'s drawing, `size` px across, centred at `x, y`, at `t` seconds: lines in `line`, the moving part in
/// `accent`, holes in `bg`.
#[allow(clippy::too_many_arguments, unused_assignments)] // a transform put back at the end of a drawing is never read again
pub fn draw(c: &mut Canvas, i: usize, x: f32, y: f32, size: f32, t: f32, line: u32, accent: u32, bg: u32) {
    let mut g = Ic { c, m: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], k: size / 48.0, x0: x, y0: y, lc: line, ac: accent };
    let (lc, a, bgc) = (line, accent, bg);
    match i {
        0 => {
            let an = t * 2.0;
            g.rl(-16.0, -23.0, 32.0, 46.0);
            g.ol(-8.0, -14.0, 6.5);
            g.ol(8.0, -14.0, 6.5);
            g.sp(-8.0, -14.0, 1.5, 6.5, an, 3, lc);
            g.sp(8.0, -14.0, 1.5, 6.5, an, 3, lc);
            g.l(-8.0, -7.5, 8.0, -7.5);
            g.rl(-11.0, -1.0, 22.0, 12.0);
            let q = -PI / 2.0 + (t * 3.0).sin() * 0.6;
            g.la(0.0, 10.0, q.cos() * 8.0, 10.0 + q.sin() * 8.0);
            for x in [-8.0, 0.0, 8.0] {
                g.o(x, 17.0, 2.0, Some(lc), None);
            }
        }
        1 | 2 => {
            let fast = i == 1;
            let an = t * if fast { 5.0 } else { 1.4 };
            let q = (t * if fast { 0.12 } else { 0.05 }).fract();
            g.ol(-12.0, -6.0, 10.0);
            g.ol(12.0, -6.0, 10.0);
            g.o(-12.0, -6.0, 3.0 + 6.0 * (1.0 - q), None, Some(a));
            g.o(12.0, -6.0, 3.0 + 6.0 * q, None, Some(a));
            g.sp(-12.0, -6.0, 1.5, 10.0, an, 3, lc);
            g.sp(12.0, -6.0, 1.5, 10.0, an, 3, lc);
            g.l(-12.0, 4.0, 12.0, 4.0);
            let dx = (t * if fast { 10.0 } else { 3.0 }) % 4.0;
            for j in 0..if fast { 2 } else { 1 } {
                let x = -5.0 + j as f32 * 7.0 + dx;
                g.pla(&[(x, 11.0), (x + 4.0, 15.0), (x, 19.0)]);
            }
        }
        3 => {
            let gx = (t * 20.0) % 44.0 - 22.0;
            g.cas(t * 2.5);
            if gx.abs() < 14.0 {
                g.la(gx - 3.0, 9.0, gx + 4.0, -11.0);
                g.la(gx + 2.0, 9.0, gx + 7.0, -4.0);
            }
            let z = 2.0 + (t * 3.0).sin().abs() * 3.0;
            g.la(18.0, -24.0, 18.0, -24.0 + 2.0 * z);
            g.la(18.0 - z, -24.0 + z, 18.0 + z, -24.0 + z);
        }
        4 => {
            g.cas(t * 3.0);
            g.r(-17.0, -11.0, 34.0, 3.0, Some(a), None);
            g.la(-7.0, 1.5, 7.0, 1.5);
        }
        5 => {
            let an = t * 3.0;
            g.ol(0.0, 0.0, 21.0);
            g.ol(0.0, 0.0, 16.5);
            g.ol(0.0, 0.0, 12.5);
            g.o(0.0, 0.0, 6.0, Some(a), None);
            g.o(0.0, 0.0, 1.5, Some(bgc), None);
            g.pla(&arc(0.0, 0.0, 19.0, 19.0, an, an + 0.8, 8));
            g.l(22.0, -22.0, 15.0, -4.0);
            g.l(15.0, -4.0, 9.0, 3.0);
            g.o(22.0, -22.0, 2.0, Some(lc), None);
        }
        6 => {
            let nx = 8.0 + (t * 0.9).sin() * 6.0;
            g.l(9.0, -10.0, 19.0, -23.0);
            g.rl(-21.0, -10.0, 42.0, 30.0);
            g.ol(-10.0, 5.0, 8.0);
            g.ol(-10.0, 5.0, 3.5);
            g.rl(1.0, -5.0, 16.0, 7.0);
            g.la(nx, -5.0, nx, 2.0);
            g.ol(5.0, 12.0, 2.5);
            g.ol(13.0, 12.0, 2.5);
        }
        7 => {
            let b = (t * 12.0).sin() * 0.6;
            let m = g.m;
            g.tr(0.0, b);
            g.path(&[(-22.0, 6.0), (-22.0, -2.0), (-14.0, -5.0), (-8.0, -13.0), (8.0, -13.0), (14.0, -5.0), (22.0, -3.0), (22.0, 6.0)], true, None, Some(lc), W, 1.0);
            g.l(0.0, -13.0, 0.0, -5.0);
            g.m = m;
            g.o(-12.0, 7.0, 5.0, Some(bgc), Some(lc));
            g.o(12.0, 7.0, 5.0, Some(bgc), Some(lc));
            g.sp(-12.0, 7.0, 0.0, 5.0, t * 8.0, 2, lc);
            g.sp(12.0, 7.0, 0.0, 5.0, t * 8.0, 2, lc);
            for j in 0..3 {
                let x = ((j as f32 * 16.0 - t * 30.0) % 48.0 + 72.0) % 48.0 - 24.0;
                g.la(x, 17.0, x + 7.0, 17.0);
            }
        }
        8 => {
            let w = (t * 2.3).sin();
            let m = g.m;
            g.rot(-8.0, 0.0, 0.0);
            g.cas(t * 2.0 + (t * 5.0).sin() * 0.6);
            g.m = m;
            let mut pts = quad((-5.0, 12.0), (-12.0 + w * 3.0, 22.0), (2.0 + w * 2.0, 21.0), 8);
            pts.extend(quad((2.0 + w * 2.0, 21.0), (9.0 - w * 2.0, 17.0), (6.0, 12.0), 8));
            g.pla(&pts);
        }
        9 => {
            for j in 0..8 {
                let hh = (((j as f32 * 0.8 + t * 3.0).sin() + 1.0) * 2.0).round();
                g.r(-22.0 + j as f32 * 5.6, 14.0 - (hh + 1.0) * 5.0, 4.6, (hh + 1.0) * 5.0, Some(if j % 2 == 1 { a } else { lc }), None);
            }
            g.l(-23.0, 18.0, 23.0, 18.0);
        }
        10 => {
            let ring = (t * 2.0).sin() > 0.4;
            let dx = if ring { (t * 45.0).sin() * 1.2 } else { 0.0 };
            g.path(&[(-19.0, 20.0), (-14.0, 3.0), (14.0, 3.0), (19.0, 20.0)], true, None, Some(lc), W, 1.0);
            g.ol(0.0, 12.0, 6.0);
            g.o(0.0, 12.0, 2.0, Some(a), None);
            for j in 0..6 {
                let q = t * 0.8 + j as f32 * TAU / 8.0;
                g.o(q.cos() * 4.2, 12.0 + q.sin() * 4.2, 0.9, Some(lc), None);
            }
            let m = g.m;
            g.tr(dx, 0.0);
            let mut hp = quad((-14.0, -6.0), (-14.0, -14.0), (0.0, -14.0), 6);
            hp.extend(quad((0.0, -14.0), (14.0, -14.0), (14.0, -6.0), 6));
            g.path(&hp, false, None, Some(lc), 4.0, 1.0);
            g.r(-21.0, -9.0, 10.0, 6.0, Some(lc), None);
            g.r(11.0, -9.0, 10.0, 6.0, Some(lc), None);
            g.m = m;
        }
        11 => {
            g.pl(&[(-8.0, 22.0), (0.0, -12.0), (8.0, 22.0)]);
            g.l(-6.0, 14.0, 6.0, 14.0);
            g.l(-4.0, 5.0, 4.0, 5.0);
            g.l(-6.0, 14.0, 4.0, 5.0);
            g.o(0.0, -14.0, 2.5, Some(lc), None);
            for j in 0..3 {
                let q = (t * 0.7 + j as f32 / 3.0).fract();
                let rr = 5.0 + q * 17.0;
                g.path(&arc(0.0, -14.0, rr, rr, 1.25 * PI, 0.75 * PI, 8), false, None, Some(a), W, 1.0 - q);
                g.path(&arc(0.0, -14.0, rr, rr, -0.25 * PI, 0.25 * PI, 8), false, None, Some(a), W, 1.0 - q);
            }
        }
        12 => {
            g.ol(0.0, 10.0, 12.0);
            g.l(-12.0, 10.0, 12.0, 10.0);
            g.path(&arc(0.0, 10.0, 5.0, 12.0, 0.0, TAU, 24), false, None, Some(lc), W, 1.0);
            let mut d = quad((-15.0, 6.0), (-10.0, -24.0), (-1.0, -4.0), 10);
            d.extend(quad((-1.0, -4.0), (8.0, -24.0), (15.0, 6.0), 10));
            for s in d.windows(2).step_by(2) {
                g.la(s[0].0, s[0].1, s[1].0, s[1].1);
            }
            let u = (t * 0.4).fract();
            let v = (u % 0.5) * 2.0;
            let (p0, p1, p2) = if u < 0.5 { ((-15.0, 6.0), (-10.0, -24.0), (-1.0, -4.0)) } else { ((-1.0, -4.0), (8.0, -24.0), (15.0, 6.0)) };
            let w = 1.0 - v;
            let b = (w * w * p0.0 + 2.0 * w * v * p1.0 + v * v * p2.0, w * w * p0.1 + 2.0 * w * v * p1.1 + v * v * p2.1);
            g.o(b.0, b.1, 2.5, Some(a), None);
        }
        13 => {
            let an = t * 2.0;
            g.rl(-22.0, -10.0, 44.0, 28.0);
            g.rl(-17.0, -5.0, 17.0, 11.0);
            g.ol(-12.5, 0.5, 2.5);
            g.ol(-4.5, 0.5, 2.5);
            g.sp(-12.5, 0.5, 0.0, 2.5, an, 2, lc);
            g.sp(-4.5, 0.5, 0.0, 2.5, an, 2, lc);
            g.rl(4.0, -5.0, 6.0, 4.0);
            g.rl(12.0, -5.0, 6.0, 4.0);
            let blink = (t * 2.0).fract() < 0.5;
            g.o(15.0, 9.0, 2.5, if blink { Some(a) } else { None }, Some(a));
            g.l(-16.0, 11.0, -2.0, 11.0);
            g.l(-16.0, 14.0, -2.0, 14.0);
            g.pl(&[(-14.0, -10.0), (-14.0, -15.0), (14.0, -15.0), (14.0, -10.0)]);
        }
        14 => {
            let lid = -12.0 - (t * 10.0).sin().abs() * 2.5;
            g.path(&arc(0.0, lid, 17.0, 5.0, 0.0, TAU, 24), false, None, Some(lc), W, 1.0);
            g.l(-16.0, -8.0, -16.0, 16.0);
            g.l(16.0, -8.0, 16.0, 16.0);
            g.pl(&arc(0.0, -8.0, 16.0, 5.0, PI, 0.0, 12));
            g.pl(&arc(0.0, 16.0, 16.0, 5.0, PI, 0.0, 12));
            g.ol(0.0, 5.0, 5.0);
            g.o(0.0, 5.0, 1.5, Some(a), None);
            g.pla(&quad((20.0, -2.0), (24.0, 5.0), (20.0, 12.0), 8));
        }
        15 => {
            let by = -5.0 + (t * 9.0) % 20.0;
            g.l(-4.0, -11.0, -12.0, -23.0);
            g.l(4.0, -11.0, 12.0, -23.0);
            g.rl(-21.0, -11.0, 42.0, 30.0);
            g.rl(-17.0, -7.0, 26.0, 22.0);
            g.line_w(-16.0, by, 8.0, by, a, 3.0, 1.0);
            g.ol(14.0, -2.0, 2.5);
            g.ol(14.0, 7.0, 2.5);
            g.l(-14.0, 19.0, -14.0, 22.0);
            g.l(14.0, 19.0, 14.0, 22.0);
        }
        16 | 17 => {
            let torn = i == 17;
            let an = t * 2.4 + if torn { (t * 7.0).sin() } else { 0.0 };
            g.rl(-23.0, -12.0, 46.0, 26.0);
            if !torn {
                g.rl(-15.0, -7.0, 30.0, 11.0);
            }
            g.ol(-8.0, -1.5, 4.0);
            g.ol(8.0, -1.5, 4.0);
            g.sp(-8.0, -1.5, 0.0, 4.0, an, 4, lc);
            g.sp(8.0, -1.5, 0.0, 4.0, an, 4, lc);
            if !torn {
                g.l(-23.0, 8.0, 23.0, 8.0);
                if (t * 3.0).fract() < 0.15 {
                    g.la(-19.0, 11.0, -11.0, 11.0);
                }
            } else {
                let f6 = (t * 6.0).floor();
                for j in 0..3 {
                    let jf = j as f32;
                    let y = -10.0 + h(f6 + jf * 3.1) * 20.0;
                    let x = -20.0 + h(f6 * 1.7 + jf) * 10.0;
                    g.pla(&wave(|z| y + (h(z + jf + f6) - 0.5) * 3.0, x, x + 18.0, 6));
                }
            }
        }
        18 => {
            let on = (t * 4.0).floor() as usize % 7;
            g.rl(-23.0, -10.0, 46.0, 26.0);
            for x in [-17.0, -13.0, -9.0] {
                g.o(x, -6.0, 1.2, Some(lc), None);
            }
            g.r(10.0, -8.0, 9.0, 4.0, Some(a), None);
            for j in 0..7 {
                let x = -20.0 + j as f32 * 5.7;
                if j == on {
                    g.r(x, -2.0, 5.7, 15.0, Some(a), Some(lc));
                } else {
                    g.rl(x, -2.0, 5.7, 15.0);
                }
            }
            for j in [0, 1, 3, 4, 5] {
                g.r(-20.0 + j as f32 * 5.7 + 4.0, -2.0, 3.4, 8.0, Some(lc), None);
            }
        }
        19 => {
            let sp2 = t * (6.0 + (t * 0.9).sin() * 3.0);
            let m = 1.5 + sp2.sin().abs() * 6.0;
            g.rl(-14.0, -14.0, 28.0, 28.0);
            g.l(0.0, -14.0, 0.0, -20.0);
            g.o(0.0, -22.0, 2.5, Some(a), None);
            g.o(-6.0, -5.0, 2.5, Some(lc), None);
            g.o(6.0, -5.0, 2.5, Some(lc), None);
            g.r(-7.0, 4.0, 14.0, m, Some(a), None);
            g.l(14.0, 6.0, 20.0, 6.0);
            g.ol(22.0, 6.0, 2.0);
        }
        20 => {
            let an = t * 2.0;
            g.pl(&[(-18.0, 2.0), (-14.0, -14.0), (14.0, -14.0), (12.0, 2.0)]);
            g.rl(-20.0, 2.0, 32.0, 17.0);
            g.l(-16.0, 6.0, 8.0, 6.0);
            g.l(12.0, 10.0, 18.0, 10.0);
            g.l(18.0, 10.0, 18.0 + an.cos() * 6.0, 10.0 + an.sin() * 6.0);
            g.o(18.0 + an.cos() * 6.0, 10.0 + an.sin() * 6.0, 1.6, Some(lc), None);
            let q = (t * 0.6).fract();
            let m = g.m;
            g.tr(-2.0 + q * 8.0, -6.0 - q * 16.0);
            g.o(0.0, 0.0, 2.0, Some(a), None);
            g.la(2.0, 0.0, 2.0, -7.0);
            g.m = m;
        }
        21 => {
            let ph = (t * 3.0).floor() as usize % 8;
            let px = -7.0 + ph as f32 * 1.8;
            g.rl(-13.0, -23.0, 26.0, 46.0);
            g.rl(-9.0, -19.0, 18.0, 15.0);
            g.r(px, -14.0 + (ph % 2) as f32 * 3.0, 3.0, 3.0, Some(a), None);
            g.line_w(-9.0, 9.0, -1.0, 9.0, lc, 3.0, 1.0);
            g.line_w(-5.0, 5.0, -5.0, 13.0, lc, 3.0, 1.0);
            g.o(5.0, 11.0, 2.2, Some(lc), None);
            g.o(9.0, 7.0, 2.2, Some(lc), None);
            g.l(-3.0, 18.0, 0.0, 18.0);
            g.l(3.0, 18.0, 6.0, 18.0);
        }
        22 => {
            let lv = 1.0 - (t % 14.0) / 14.0;
            let blink = lv < 0.2 && (t * 3.0).fract() < 0.5;
            g.rl(-20.0, -10.0, 36.0, 20.0);
            g.r(16.0, -4.0, 4.0, 8.0, Some(lc), None);
            if !blink {
                g.r(-17.0, -7.0, 30.0 * lv, 14.0, Some(if lv < 0.2 { a } else { lc }), None);
            }
        }
        23 => {
            let on = (t * 3.0).sin() > -0.2;
            g.rl(-8.0, -6.0, 16.0, 28.0);
            g.line_w(-4.0, -6.0, -4.0, -22.0, lc, 3.0, 1.0);
            for y in [1.0, 5.0, 9.0] {
                g.l(-4.0, y, 4.0, y);
            }
            g.r(-4.0, 14.0, 8.0, 4.0, Some(a), None);
            if on {
                for j in 1..3 {
                    let x = -4.0 + 4.0 * j as f32;
                    let s = if j == 1 { 2.0 } else { 0.83 };
                    g.pla(&quad((x, -26.0), (x + 2.0 * s, -22.0), (x, -18.0), 6));
                }
            }
        }
        24 => {
            let j = 1.5 + (t * 3.0).sin().abs() * 6.0;
            let (mut tp, mut bt) = (Vec::new(), Vec::new());
            for n in 0..6 {
                let x = -18.0 + n as f32 * 7.0;
                tp.extend([(x, -j - 6.0), (x + 3.5, -j)]);
                bt.extend([(x, j + 6.0), (x + 3.5, j)]);
            }
            tp.push((24.0, -j - 6.0));
            bt.push((24.0, j + 6.0));
            let wv = wave(|x| (x * 0.4 + t * 6.0).sin() * 1.6, -24.0, 24.0, 16);
            g.path(&wv, false, None, Some(a), 3.0, 1.0);
            g.pl(&tp);
            g.pl(&bt);
            g.l(-20.0, -j - 10.0, 22.0, -j - 10.0);
            g.l(-20.0, j + 10.0, 22.0, j + 10.0);
        }
        25 => {
            let an = t * 4.0;
            let m = g.m;
            g.tr(0.0, -9.0);
            g.scale(0.8);
            g.cas(t * 3.0);
            g.m = m;
            g.o(0.0, 13.0, 8.0, None, Some(a));
            g.rot(an.to_degrees(), 0.0, 13.0);
            g.pla(&[(5.0, 9.0), (8.0, 13.0), (11.0, 9.0)]);
            g.m = m;
        }
        26 => {
            let mut mag = arc(0.0, -4.0, 12.0, 12.0, PI, TAU, 12);
            mag.insert(0, (-12.0, 10.0));
            mag.push((12.0, 10.0));
            g.path(&mag, false, None, Some(lc), 5.0, 1.0);
            g.r(-15.0, 8.0, 6.0, 5.0, Some(a), None);
            g.r(9.0, 8.0, 6.0, 5.0, Some(a), None);
            let sh = (t * 8.0) % 6.0;
            for j in 0..8 {
                let x = -24.0 + j as f32 * 6.0 + sh;
                if x.abs() >= 12.0 {
                    g.l(x, 19.0, x, 22.0);
                }
            }
            g.l(-24.0, 17.0, 24.0, 17.0);
            g.l(-24.0, 23.0, 24.0, 23.0);
            let q = (t * 1.2).fract();
            g.path(&quad((-9.0, 15.0), (0.0, 15.0 + q * 6.0), (9.0, 15.0), 8), false, None, Some(a), W, 1.0 - q);
        }
        27 => {
            g.pl(&wave(|x| -17.0 + (x * 0.35 + t * 3.0).sin() * 2.0, -23.0, 23.0, 12));
            for j in 0..4 {
                let jf = j as f32;
                let y = 20.0 - (t * 9.0 + jf * 11.0) % 36.0;
                let x = -12.0 + jf * 8.0 + (t * 3.0 + jf).sin() * 2.0;
                if y > -14.0 {
                    g.o(x, y, 1.5 + (j % 2) as f32 * 1.5, None, Some(a));
                }
            }
            let mut b = quad((-23.0, 21.0), (-12.0, 17.0), (0.0, 21.0), 6);
            b.extend(quad((0.0, 21.0), (12.0, 25.0), (23.0, 21.0), 6));
            g.pl(&b);
        }
        28 => {
            let dy = (t * 2.0).sin() * 2.0;
            let ghost = |x: f32| {
                let mut p = vec![(x - 12.0, 18.0)];
                p.extend(arc(x, -4.0, 12.0, 12.0, PI, TAU, 12));
                p.extend([(x + 12.0, 18.0), (x + 8.0, 14.0), (x + 4.0, 18.0), (x, 14.0), (x - 4.0, 18.0), (x - 8.0, 14.0)]);
                p
            };
            let m = g.m;
            g.tr(0.0, -dy);
            g.path(&ghost(5.0), true, None, Some(a), W, 0.45);
            g.m = m;
            g.tr(0.0, dy);
            g.path(&ghost(-3.0), true, Some(bgc), Some(lc), W, 1.0);
            g.path(&arc(-7.0, -3.0, 2.0, 3.0, 0.0, TAU, 12), true, Some(lc), None, W, 1.0);
            g.path(&arc(1.0, -3.0, 2.0, 3.0, 0.0, TAU, 12), true, Some(lc), None, W, 1.0);
            g.m = m;
        }
        29 => {
            let q = (t * 0.5).fract();
            g.o(-14.0, -15.0, 5.0, Some(a), None);
            g.sp(-14.0, -15.0, 7.0, 10.0, t * 0.5, 8, a);
            let mut p = vec![(-12.0, -2.0), (20.0, -2.0), (20.0, 10.0)];
            p.extend(quad((20.0, 10.0), (16.0, 10.0), (16.0, 14.0 + q * 6.0), 4));
            p.extend(quad((16.0, 14.0 + q * 6.0), (14.0, 10.0), (8.0, 10.0), 4));
            p.extend(quad((8.0, 10.0), (4.0, 10.0), (4.0, 12.0 + q * 3.0), 4));
            p.extend(quad((4.0, 12.0 + q * 3.0), (2.0, 10.0), (-12.0, 10.0), 4));
            g.path(&p, true, None, Some(lc), W, 1.0);
            g.ol(-2.0, 4.0, 2.5);
            g.ol(10.0, 4.0, 2.5);
            g.o(16.0, 16.0 + q * 8.0, 1.4, Some(a), None);
        }
        30 => {
            let nx = (t * 0.7).sin() * 12.0;
            g.rl(-22.0, -14.0, 44.0, 18.0);
            for j in 0..11 {
                let x = -19.0 + j as f32 * 3.8;
                g.l(x, -10.0, x, if j % 5 == 0 { -4.0 } else { -7.0 });
            }
            g.r(-13.0, -12.0, 3.0, 8.0, Some(a), None);
            g.r(11.0, -12.0, 3.0, 8.0, Some(a), None);
            g.line_w(nx, -16.0, nx, 6.0, a, 2.5, 1.0);
            let f10 = (t * 10.0).floor();
            for j in 0..7 {
                let jf = j as f32;
                g.o(-20.0 + h(f10 + jf) * 40.0, 10.0 + h(f10 * 2.0 + jf) * 10.0, 1.0, Some(lc), None);
            }
        }
        31 => {
            let lk = (t * 1.3).sin() * 1.5;
            let bl = t % 3.5 < 0.15;
            g.path(&[(-18.0, 22.0), (-18.0, -2.0), (0.0, -18.0), (18.0, -2.0), (18.0, 22.0)], true, None, Some(lc), W, 1.0);
            g.rl(-12.0, 0.0, 10.0, 9.0);
            g.rl(2.0, 0.0, 10.0, 9.0);
            g.rl(-4.0, 12.0, 8.0, 10.0);
            if !bl {
                g.o(-7.0 + lk, 4.5, 2.0, Some(a), None);
                g.o(7.0 + lk, 4.5, 2.0, Some(a), None);
            }
            g.pla(&wave(|x| -21.0 + (x * 0.5 + t * 4.0).sin() * 1.5, 8.0, 22.0, 7));
        }
        32 => {
            let dx = (t * 50.0).sin() * 0.8;
            g.tr(dx, 0.0);
            g.ol(0.0, 0.0, 19.0);
            g.ol(0.0, 0.0, 9.0);
            g.o(0.0, 0.0, 3.0, Some(lc), None);
            g.pla(&[(-5.0, -18.0), (-1.0, -11.0), (-6.0, -6.0), (-2.0, -2.0)]);
            g.pla(&[(12.0, 9.0), (7.0, 13.0), (10.0, 17.0)]);
        }
        33 => {
            let an = t * 1.2;
            let mut d = Vec::new();
            for j in 0..16 {
                let q = an + j as f32 * TAU / 16.0;
                let rr = if j % 2 == 1 { 10.0 } else { 14.0 };
                let q2 = q + TAU / 16.0;
                d.push((q.cos() * rr - 4.0, q.sin() * rr - 4.0));
                d.push(((q2 - 0.05).cos() * rr - 4.0, (q2 - 0.05).sin() * rr - 4.0));
            }
            g.path(&d, true, None, Some(lc), W, 1.0);
            g.ol(-4.0, -4.0, 4.0);
            for j in 0..6 {
                let jf = j as f32;
                let y = -6.0 + (t * 10.0 + jf * 7.0) % 28.0;
                let x = 10.0 + h(jf) * 12.0;
                g.o(x, y, 1.0 + h(jf * 3.0) * 0.8, Some(a), None);
            }
        }
        34 => {
            g.la(-24.0, -9.0, 24.0, -9.0);
            g.la(-24.0, 9.0, 24.0, 9.0);
            let wv = wave(|x| cl((x / 5.0 + t * 4.0).sin() * 20.0, -9.0, 9.0), -24.0, 24.0, 30);
            g.path(&wv, false, None, Some(lc), 3.0, 1.0);
        }
        35 => {
            g.rl(-11.0, -23.0, 22.0, 10.0);
            g.rl(-19.0, -14.0, 38.0, 16.0);
            g.l(-14.0, -4.0, 14.0, -4.0);
            g.o(13.0, -9.0, 1.5, Some(a), None);
            for j in 0..6 {
                let jf = j as f32;
                let x = -12.0 + jf * 4.8;
                let ln = 6.0 + (t * 8.0 + jf * 3.0) % 14.0;
                g.line_w(x, 2.0, x + (t * 4.0 + jf).sin() * 1.2, 2.0 + ln, if j % 2 == 1 { a } else { lc }, W, 1.0);
            }
        }
        36 => {
            let q = (t * 0.8).fract();
            g.l(-24.0, 4.0, 24.0, 4.0);
            g.pl(&[(-14.0, 4.0), (-14.0, -8.0), (8.0, -8.0), (8.0, 4.0)]);
            g.ol(-8.0, -2.0, 2.5);
            g.ol(2.0, -2.0, 2.5);
            for j in 0..7 {
                g.o(-20.0 + j as f32 * 7.0, 10.0 + (j % 2) as f32 * 5.0, 1.2, Some(lc), None);
            }
            let m = g.m;
            g.rot((t * 2.0).sin() * 8.0, 18.0, 4.0);
            g.l(20.0, -22.0, 17.0, 0.0);
            g.path(&[(13.0, 0.0), (21.0, 1.0), (19.0, 8.0), (13.0, 7.0)], true, Some(a), Some(lc), W, 1.0);
            g.m = m;
            g.o(10.0 + q * 6.0, -4.0 - (q * PI).sin() * 10.0, 1.4, Some(a), None);
        }
        37 => {
            let lv = 5 - ((t * 1.5) % 6.0).floor() as i32;
            for j in 0..5 {
                let hh = 4.0 + j as f32 * 4.5;
                let fill = if j < lv { Some(if lv < 3 { a } else { lc }) } else { None };
                g.r(-20.0 + j as f32 * 9.0, 18.0 - hh, 6.0, hh, fill, Some(lc));
            }
            if lv < 3 {
                g.la(16.0, -20.0, 22.0, -14.0);
                g.la(22.0, -20.0, 16.0, -14.0);
            }
        }
        38 => {
            let am = 6.0 + (t * 1.7).sin() * 10.0;
            let wv = wave(|x| (x * (0.35 + 0.15 * (t * 1.1).sin()) + t * 6.0).sin() * am * (1.0 - x.abs() / 40.0), -24.0, 24.0, 40);
            g.path(&wv, false, None, Some(a), 3.0, 1.0);
            g.l(-24.0, 0.0, 24.0, 0.0);
        }
        _ => {
            let q = (t * 0.45).fract();
            let fall = if q > 0.45 { ((q - 0.45) / 0.55).powi(2) } else { 0.0 };
            let blocks = [(-15.0, 8.0), (-3.0, 8.0), (9.0, 8.0), (-9.0, -4.0), (3.0, -4.0), (-3.0, -16.0)];
            for (j, b) in blocks.iter().enumerate() {
                let up = j > 2;
                let dv = fall * ((j % 3) as f32 * 9.0 + 10.0) * if up { 1.6 } else { 0.5 };
                let ro = fall * if j % 2 == 1 { 60.0 } else { -45.0 } * if up { 1.0 } else { 0.3 };
                let x = b.0 + fall * if j % 2 == 1 { 6.0 } else { -6.0 } * if up { 1.0 } else { 0.2 };
                let y = (b.1 + dv).min(12.0);
                let m = g.m;
                g.rot(ro, x + 5.0, y + 5.0);
                g.r(x, y, 10.0, 10.0, if j == 5 { Some(a) } else { None }, Some(lc));
                g.m = m;
            }
            g.l(-24.0, 22.0, 24.0, 22.0);
        }
    }
}
