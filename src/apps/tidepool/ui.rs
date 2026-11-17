//! Tidepool's picture: the pool seen from above, painted into an RGBA canvas (720 x 432 for the Rove, 320 x 240 for the
//! SNAP). Everything that glows is a soft falloff added to the water (`(1 - (d / r)^2)^2`, zero slope at the edge), so no
//! creature, ripple or line has a hard edge. The water is a slow caustic web, the current is a field of drifting arrows,
//! bonded creatures are joined by a faint line, every note sends a ripple ring out.
//!
//! No text is under 14 px (the 8 x 16 font); every touch target is at least 48 px each way.

use super::engine::View;
use super::model::*;
use crate::apps::pedalboard::canvas::{mix, sd_rrect, Canvas, Fnt};

pub const W: i32 = 720;
pub const H: i32 = 432;
pub const SNAP_W: i32 = 320;
pub const SNAP_H: i32 = 240;
/// The Rove's pool: x, y and side, in pixels.
pub const POOL: (i32, i32, i32) = (12, 6, 300);
/// The SNAP's.
pub const SNAP_POOL: (i32, i32, i32) = (4, 2, 200);
/// Touch rows of the Rove: x, first y, width, height (48 each way or more).
pub const ROW_X: i32 = 330;
pub const ROW_W: i32 = 378;
pub const ROW_H: i32 = 48;
pub const ROW_Y: i32 = 6;

pub const INK: u32 = 0xE4F6F4;
pub const DIM: u32 = 0x86B0B6;
pub const BG: u32 = 0x040E12;
pub const SPECIES_RGB: [u32; 8] = [0xFFC46B, 0x7FE8FF, 0xB69CFF, 0xFF7A6B, 0xD8F27A, 0x5A8BFF, 0xCFE9FF, 0xFF8FD0];
pub const KIND_RGB: [u32; 4] = [0x8FA3AD, 0xFFB04A, 0xFF5E7A, 0x7CF0C0];

/// The things the screen needs from the app each frame.
pub struct Scene<'a> {
    pub view: &'a View,
    pub ripples: &'a [Ripple],
    pub time: f32,
    pub rows: &'a [RowText],
    pub focus: usize,
    pub hint: &'a str,
    pub banner: Option<(&'a str, &'a str, f32)>,
    pub free: bool,
    pub shift: bool,
    pub chart_open: bool,
    pub level_row: u8,
    pub keys: [[&'a str; 4]; 2],
}

pub struct RowText {
    pub label: String,
    pub value: String,
    /// Where the value sits on its range, 0 to 1.
    pub frac: f32,
}

#[derive(Clone, Copy)]
pub struct Ripple {
    pub x: f32,
    pub y: f32,
    pub age: f32,
    pub rgb: u32,
    pub amp: f32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum HitId {
    Row(usize),
    Pool,
}

#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub id: HitId,
}
impl Hit {
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
}

/// The touch targets of the Rove screen.
pub fn hits() -> Vec<Hit> {
    let mut v = vec![Hit { x: POOL.0 as f32, y: POOL.1 as f32, w: POOL.2 as f32, h: POOL.2 as f32, id: HitId::Pool }];
    for i in 0..8 {
        v.push(Hit { x: ROW_X as f32, y: (ROW_Y + i as i32 * ROW_H) as f32, w: ROW_W as f32, h: ROW_H as f32, id: HitId::Row(i) });
    }
    v
}

// ------------------------------------------------------------------------------------------------ soft light

#[inline]
fn add_px(c: &mut Canvas, x: i32, y: i32, rgb: u32, a: f32) {
    if x < 0 || y < 0 || x >= c.w || y >= c.h || a <= 0.0 {
        return;
    }
    let i = ((y * c.w + x) * 4) as usize;
    let a = a.min(1.0);
    c.px[i] = (c.px[i] as f32 + ((rgb >> 16) & 255) as f32 * a).min(255.0) as u8;
    c.px[i + 1] = (c.px[i + 1] as f32 + ((rgb >> 8) & 255) as f32 * a).min(255.0) as u8;
    c.px[i + 2] = (c.px[i + 2] as f32 + (rgb & 255) as f32 * a).min(255.0) as u8;
}

/// A soft round light: strength `a` at the middle, falling smoothly to nothing at radius `r`.
pub fn glow(c: &mut Canvas, cx: f32, cy: f32, r: f32, rgb: u32, a: f32) {
    if a <= 0.0 || r < 1.0 {
        return;
    }
    let (x0, x1) = (((cx - r).floor() as i32).max(0), ((cx + r).ceil() as i32).min(c.w - 1));
    let (y0, y1) = (((cy - r).floor() as i32).max(0), ((cy + r).ceil() as i32).min(c.h - 1));
    let inv = 1.0 / (r * r);
    for y in y0..=y1 {
        let dy = y as f32 + 0.5 - cy;
        for x in x0..=x1 {
            let dx = x as f32 + 0.5 - cx;
            let q = (dx * dx + dy * dy) * inv;
            if q < 1.0 {
                let t = 1.0 - q;
                add_px(c, x, y, rgb, a * t * t);
            }
        }
    }
}

/// A soft ring of radius `r` and half-width `w`.
pub fn soft_ring(c: &mut Canvas, cx: f32, cy: f32, r: f32, w: f32, rgb: u32, a: f32) {
    if a <= 0.0 || w < 0.5 {
        return;
    }
    let o = r + w;
    let (x0, x1) = (((cx - o).floor() as i32).max(0), ((cx + o).ceil() as i32).min(c.w - 1));
    let (y0, y1) = (((cy - o).floor() as i32).max(0), ((cy + o).ceil() as i32).min(c.h - 1));
    for y in y0..=y1 {
        let dy = y as f32 + 0.5 - cy;
        for x in x0..=x1 {
            let dx = x as f32 + 0.5 - cx;
            let d = ((dx * dx + dy * dy).sqrt() - r).abs();
            if d < w {
                let t = 1.0 - d / w;
                add_px(c, x, y, rgb, a * t * t * (3.0 - 2.0 * t));
            }
        }
    }
}

/// A soft line of half-width `w` between two points.
pub fn soft_line(c: &mut Canvas, x0: f32, y0: f32, x1: f32, y1: f32, w: f32, rgb: u32, a: f32) {
    let (dx, dy) = (x1 - x0, y1 - y0);
    let l2 = (dx * dx + dy * dy).max(1e-6);
    let pad = w + 1.0;
    for y in (((y0.min(y1) - pad).floor() as i32).max(0))..=(((y0.max(y1) + pad).ceil() as i32).min(c.h - 1)) {
        for x in (((x0.min(x1) - pad).floor() as i32).max(0))..=(((x0.max(x1) + pad).ceil() as i32).min(c.w - 1)) {
            let (px, py) = (x as f32 + 0.5 - x0, y as f32 + 0.5 - y0);
            let u = ((px * dx + py * dy) / l2).clamp(0.0, 1.0);
            let d = ((px - u * dx).powi(2) + (py - u * dy).powi(2)).sqrt();
            if d < w {
                let t = 1.0 - d / w;
                add_px(c, x, y, rgb, a * t * t * (3.0 - 2.0 * t));
            }
        }
    }
}

fn caustic(x: f32, y: f32, t: f32) -> f32 {
    let a = (x * 0.043 + t * 0.7 + 2.0 * (y * 0.029 + t * 0.45).sin()).sin();
    let b = (y * 0.052 - t * 0.55 + 1.7 * (x * 0.026 - t * 0.38).sin()).sin();
    let v = (a + b) * 0.5;
    (1.0 - v.abs()).clamp(0.0, 1.0).powi(5)
}

/// The water of a pool at (x, y) with side `s`: a gradient, a caustic web, a soft edge.
fn paint_water(c: &mut Canvas, pool: (i32, i32, i32), t: f32, tide: f32, snap: bool) {
    let (px, py, s) = pool;
    let step = if snap { 2 } else { 4 };
    let gx = (s / step + 2) as usize;
    let mut grid = vec![0.0f32; gx * gx];
    for j in 0..gx {
        for i in 0..gx {
            grid[j * gx + i] = caustic((i as i32 * step) as f32, (j as i32 * step) as f32, t);
        }
    }
    let half = s as f32 / 2.0;
    let r = if snap { 14.0 } else { 30.0 };
    for y in py..(py + s).min(c.h) {
        for x in px..(px + s).min(c.w) {
            let (lx, ly) = ((x - px) as f32, (y - py) as f32);
            let d = sd_rrect(lx + 0.5 - half, ly + 0.5 - half, half, half, r);
            let cover = (0.5 - d).clamp(0.0, 1.0);
            if cover <= 0.0 {
                continue;
            }
            let (fx, fy) = (lx / step as f32, ly / step as f32);
            let (ix, iy) = (fx as usize, fy as usize);
            let (ax, ay) = (fx - ix as f32, fy - iy as f32);
            let v00 = grid[iy * gx + ix];
            let v10 = grid[iy * gx + ix + 1];
            let v01 = grid[(iy + 1) * gx + ix];
            let v11 = grid[(iy + 1) * gx + ix + 1];
            let k = (v00 * (1.0 - ax) + v10 * ax) * (1.0 - ay) + (v01 * (1.0 - ax) + v11 * ax) * ay;
            let rad = (((lx - half).powi(2) + (ly - half).powi(2)).sqrt() / (half * 1.41)).min(1.0);
            let base = mix(0x0C4150, 0x062229, rad.powf(0.8));
            let lit = mix(base, 0x56C8CF, k * (0.24 + 0.2 * tide));
            // a soft inner edge: the water deepens towards the rim
            let rim = (-d / (if snap { 8.0 } else { 18.0 })).clamp(0.0, 1.0);
            let col = mix(0x021015, lit, 0.55 + 0.45 * rim);
            c.put(x, y, col, cover);
        }
    }
    // a pale rim of light
    for k in 0..2 {
        let o = k as f32 * 2.0;
        c.rrect_line(px - k, py - k, s + 2 * k, s + 2 * k, r + o, 1.6, 0x2E8E98);
    }
}

/// The arrows of the current, drifting with it.
fn paint_current(c: &mut Canvas, pool: (i32, i32, i32), v: &View, t: f32, snap: bool) {
    let (px, py, s) = pool;
    let n = if snap { 4 } else { 6 };
    let cell = s as f32 / n as f32;
    for j in 0..n {
        for i in 0..n {
            let (u, w) = ((i as f32 + 0.5) / n as f32, (j as f32 + 0.5) / n as f32);
            let f = Pool::field(v.current, u, w, t);
            let mag = (f[0] * f[0] + f[1] * f[1]).sqrt();
            if mag < 0.04 {
                continue;
            }
            let (dx, dy) = (f[0] / mag, f[1] / mag);
            let flow = (t * (0.25 + 0.5 * mag.min(1.5)) + (i * 3 + j * 5) as f32 * 0.37).fract();
            let (cx, cy) = (px as f32 + u * s as f32 + dx * (flow - 0.5) * cell * 0.9, py as f32 + w * s as f32 + dy * (flow - 0.5) * cell * 0.9);
            let len = (if snap { 6.0 } else { 11.0 }) + (if snap { 8.0 } else { 16.0 }) * mag.min(1.4);
            let env = (std::f32::consts::PI * flow).sin();
            let a = (0.12 + 0.34 * mag.min(1.2)) * env;
            let (x1, y1) = (cx + dx * len * 0.5, cy + dy * len * 0.5);
            soft_line(c, cx - dx * len * 0.5, cy - dy * len * 0.5, x1, y1, 1.6, 0xA6EEF2, a);
            let h = len * 0.32;
            for sgn in [-1.0f32, 1.0] {
                let (hx, hy) = (-dx * 0.8 - dy * sgn * 0.6, -dy * 0.8 + dx * sgn * 0.6);
                soft_line(c, x1, y1, x1 + hx * h, y1 + hy * h, 1.4, 0xA6EEF2, a);
            }
        }
    }
}

fn rgb_of(v: &super::engine::CreatureView) -> u32 {
    let a = SPECIES_RGB[v.species.index()];
    if v.size > 0 {
        mix(a, SPECIES_RGB[v.partner.index()], 0.45)
    } else {
        a
    }
}

/// The pool and everything in it.
pub fn paint_pool(c: &mut Canvas, pool: (i32, i32, i32), sc: &Scene, snap: bool) {
    let (px, py, s) = pool;
    let sf = s as f32;
    let v = sc.view;
    paint_water(c, pool, sc.time, v.tide.min(1.0), snap);
    paint_current(c, pool, v, sc.time, snap);
    // where the pads are: a faint light at each home
    for pad in 0..SLOTS {
        let (x, y) = pad_home(pad);
        if !v.c[pad].alive {
            glow(c, px as f32 + x * sf, py as f32 + y * sf, sf * 0.05, 0x9FE8F0, 0.12 + 0.03 * (sc.time * 1.3 + pad as f32).sin());
        }
    }
    // the conductor's quarters and the conductor
    if v.cond_on {
        let (cx, cy) = (px as f32 + 0.5 * sf, py as f32 + 0.5 * sf);
        soft_line(c, cx - sf * 0.45, cy, cx + sf * 0.45, cy, 1.5, 0xFFD98A, 0.07);
        soft_line(c, cx, cy - sf * 0.45, cx, cy + sf * 0.45, 1.5, 0xFFD98A, 0.07);
        let (qx, qy) = (px as f32 + v.cond[0] * sf, py as f32 + v.cond[1] * sf);
        glow(c, qx, qy, sf * 0.09, 0xFFD98A, 0.35);
        soft_ring(c, qx, qy, sf * 0.04, 3.0, 0xFFE9B0, 0.6);
        let roman = ["I", "vi", "IV", "V"][v.quarter.min(3)];
        c.text(roman, qx as i32, (qy + sf * 0.07) as i32, Fnt::M, 1, 0xFFE9B0, 0);
    }
    // bonds
    for i in 0..SLOTS {
        for j in (i + 1)..SLOTS {
            if v.c[i].alive && v.c[j].alive && v.c[i].bond >> j & 1 == 1 {
                let pulse = 0.5 + 0.5 * (std::f32::consts::TAU * v.c[i].phase).cos();
                let (x0, y0) = (px as f32 + v.c[i].x * sf, py as f32 + v.c[i].y * sf);
                let (x1, y1) = (px as f32 + v.c[j].x * sf, py as f32 + v.c[j].y * sf);
                soft_line(c, x0, y0, x1, y1, if snap { 3.0 } else { 6.0 }, 0xFFD98A, 0.13 + 0.12 * pulse);
                soft_line(c, x0, y0, x1, y1, if snap { 1.2 } else { 2.0 }, 0xFFF1CF, 0.3 + 0.2 * pulse);
            }
        }
    }
    // predators: a dark eye with a ring of the kind's colour
    for (k, p) in v.pred.iter().enumerate() {
        if !p.active {
            continue;
        }
        let (x, y) = (px as f32 + p.x * sf, py as f32 + p.y * sf);
        let r = PRED_R * sf;
        let beat = 0.5 + 0.5 * (sc.time * 2.0 + k as f32).sin();
        for yy in ((y - r * 1.5) as i32)..=((y + r * 1.5) as i32) {
            for xx in ((x - r * 1.5) as i32)..=((x + r * 1.5) as i32) {
                let q = ((xx as f32 + 0.5 - x).powi(2) + (yy as f32 + 0.5 - y).powi(2)) / (r * 1.5).powi(2);
                if q < 1.0 {
                    let t = 1.0 - q;
                    c.put(xx, yy, 0x010608, 0.55 * t * t);
                }
            }
        }
        glow(c, x, y, r * 2.2, KIND_RGB[p.kind.index()], 0.1 + 0.05 * beat);
        soft_ring(c, x, y, r * (0.95 + 0.06 * beat), if snap { 2.5 } else { 4.5 }, KIND_RGB[p.kind.index()], 0.75);
        for d in 0..6 {
            let a = d as f32 / 6.0 * std::f32::consts::TAU + sc.time * 0.7 * if k % 2 == 0 { 1.0 } else { -1.0 };
            glow(c, x + a.cos() * r * 1.25, y + a.sin() * r * 1.25, r * 0.22, KIND_RGB[p.kind.index()], 0.55);
        }
        if p.on != 0 {
            glow(c, x, y, r * 1.2, KIND_RGB[p.kind.index()], 0.2);
        }
        if !snap {
            c.text_halo(p.kind.name(), x as i32, (y + r * 1.6) as i32, Fnt::M, 1, KIND_RGB[p.kind.index()], 0x03181C, 0);
        }
    }
    // creatures
    for i in 0..SLOTS {
        let cv = &v.c[i];
        if !cv.alive {
            continue;
        }
        let rgb = rgb_of(cv);
        let radius = 0.06 + 0.012 * cv.size as f32;
        let pulse = 0.5 + 0.5 * (std::f32::consts::TAU * cv.phase).cos();
        let r = radius * sf * (1.0 + 0.07 * pulse + 0.10 * cv.glow);
        let (x, y) = (px as f32 + cv.x * sf, py as f32 + cv.y * sf);
        glow(c, x, y, r * 3.6, rgb, 0.14 + 0.2 * cv.glow + 0.04 * pulse);
        glow(c, x, y, r * 1.7, rgb, 0.5 + 0.1 * pulse);
        glow(c, x, y, r * 0.8, mix(rgb, 0xFFFFFF, 0.55), 0.7 + 0.2 * cv.glow);
        if cv.size > 0 {
            for k in 1..=cv.size as i32 {
                soft_ring(c, x, y, r * (1.55 + 0.45 * k as f32), if snap { 2.0 } else { 3.5 }, SPECIES_RGB[cv.partner.index()], 0.2 + 0.05 * pulse);
            }
        }
        let a = std::f32::consts::TAU * cv.phase - std::f32::consts::FRAC_PI_2;
        glow(c, x + a.cos() * r * 2.1, y + a.sin() * r * 2.1, r * 0.3, 0xFFFFFF, 0.6);
    }
    // ripples from the notes
    for rp in sc.ripples {
        let life = rp.age / 1.5;
        if life >= 1.0 {
            continue;
        }
        let (x, y) = (px as f32 + rp.x * sf, py as f32 + rp.y * sf);
        let fade = (1.0 - life) * (1.0 - life);
        let rad = sf * (0.05 + 0.2 * life.sqrt()) * (0.7 + 0.5 * rp.amp);
        soft_ring(c, x, y, rad, if snap { 3.0 } else { 6.0 }, rp.rgb, 0.5 * fade * rp.amp.max(0.3));
    }
    // the title and the level's name, over the water
    if !snap {
        c.text_halo("TIDEPOOL", px + 16, py + 12, Fnt::M, 1, INK, 0x03181C, -1);
        let name = if sc.free { "FREE PLAY".to_string() } else { format!("{}  {}", v.level, LEVEL_NAMES[(v.level as usize).clamp(1, 6) - 1]) };
        c.text_halo(&name, px + s - 16, py + 12, Fnt::M, 1, DIM, 0x03181C, 1);
    }
    if let Some((head, sub, a)) = sc.banner {
        let fade = a.clamp(0.0, 1.0);
        let col = mix(0x0A3440, 0xE9FBF8, fade);
        let subc = mix(0x0A3440, 0x9FD6DA, fade);
        glow(c, (px + s / 2) as f32, (py + s / 2) as f32, sf * 0.5, 0x03181C, 0.0);
        if snap {
            c.text(head, px + s / 2, py + s / 2 - 16, Fnt::M, 1, col, 0);
            c.text(sub, px + s / 2, py + s / 2 + 2, Fnt::M, 1, subc, 0);
        } else {
            c.text(head, px + s / 2, py + s / 2 - 30, Fnt::L, 1, col, 0);
            c.text(sub, px + s / 2, py + s / 2 + 4, Fnt::M, 1, subc, 0);
        }
    }
}

// ------------------------------------------------------------------------------------------------ the Rove screen

fn paint_rows(c: &mut Canvas, sc: &Scene) {
    for (i, row) in sc.rows.iter().enumerate() {
        let y = ROW_Y + i as i32 * ROW_H;
        let on = i == sc.focus;
        if on {
            c.rrect_a(ROW_X, y + 3, ROW_W, ROW_H - 6, 14.0, 0x58D6E0, 0.14);
            glow(c, (ROW_X + 12) as f32, (y + ROW_H / 2) as f32, 26.0, 0x58D6E0, 0.35);
        }
        c.text(&row.label, ROW_X + 22, y + 8, Fnt::M, 1, if on { INK } else { DIM }, -1);
        c.text(&row.value, ROW_X + ROW_W - 22, y + 8, Fnt::M, 1, if on { INK } else { mix(DIM, INK, 0.5) }, 1);
        // the value's place on its range, a soft bar
        let (bx, bw) = (ROW_X + 22, ROW_W - 44);
        c.rrect_a(bx, y + ROW_H - 14, bw, 4, 2.0, 0x2A5560, 0.5);
        let w = (bw as f32 * row.frac.clamp(0.0, 1.0)) as i32;
        if w > 3 {
            c.rrect_a(bx, y + ROW_H - 14, w, 4, 2.0, if on { 0x7FE8FF } else { 0x4A8F98 }, 0.9);
            glow(c, (bx + w) as f32, (y + ROW_H - 12) as f32, 9.0, 0x7FE8FF, if on { 0.4 } else { 0.15 });
        }
        if on {
            c.text("<", ROW_X + 4, y + 8, Fnt::M, 1, INK, -1);
            c.text(">", ROW_X + ROW_W - 12, y + 8, Fnt::M, 1, INK, -1);
        }
    }
}

/// The soft tide chart strip: the six levels as lights on a slow wave, and what to try next.
fn paint_chart(c: &mut Canvas, sc: &Scene, y0: i32) {
    let (x0, cw) = (12.0f32, 300.0f32);
    let v = sc.view;
    let unlocked = if sc.free { 6 } else { v.progress.unlocked.clamp(1, 6) };
    let inforce = v.level.clamp(1, 6);
    let t = sc.time;
    // the wave
    let mut prev = (x0, 0.0f32);
    for i in 0..=96 {
        let x = x0 + i as f32 * (cw / 96.0);
        let y = y0 as f32 + 10.0 + 4.0 * (x * 0.021 + t * 0.9).sin() + 2.0 * (x * 0.043 - t * 0.6).sin();
        if i > 0 {
            soft_line(c, prev.0, prev.1, x, y, 1.6, 0x3E9AA6, 0.32);
        }
        prev = (x, y);
    }
    // the tide's mark moving along it (level 3 and up)
    if inforce >= 3 {
        let x = x0 + v.tide.clamp(0.0, 1.0) * cw;
        glow(c, x, y0 as f32 + 10.0, 22.0, 0x7FE8FF, 0.25);
    }
    for l in 1..=6i32 {
        let x = x0 + 24.0 + (l - 1) as f32 * (cw - 48.0) / 5.0;
        let y = y0 as f32 + 10.0 + 4.0 * (x * 0.021 + t * 0.9).sin() + 2.0 * (x * 0.043 - t * 0.6).sin();
        let open = l <= unlocked as i32;
        if open {
            glow(c, x, y, 18.0, 0x7FE8FF, if l as u8 == inforce { 0.7 } else { 0.38 });
            glow(c, x, y, 7.0, 0xFFFFFF, 0.5);
        } else {
            soft_ring(c, x, y, 8.0, 3.0, 0x2E6F78, 0.45);
        }
        if l as u8 == inforce {
            soft_ring(c, x, y, 17.0, 3.0, 0xBFF6FA, 0.5 + 0.2 * (t * 2.0).sin());
        }
        c.text(&l.to_string(), x as i32, y0 + 24, Fnt::M, 1, if open { INK } else { 0x4C7F88 }, 0);
    }
    // what to try next
    let next = if sc.free {
        "FREE PLAY: EVERY LEVEL IS ON, NOTHING IS COUNTED".to_string()
    } else if unlocked >= 6 {
        "ALL SIX LEVELS OPEN. THE POOL KEEPS WHAT IT HEARS".to_string()
    } else {
        let goals = v.progress.goals(unlocked);
        let g: Vec<String> = goals.iter().map(|g| format!("{} {}/{}", g.text, g.have, g.need)).collect();
        format!("NEXT, {}: {}", LEVEL_NAMES[unlocked as usize], g.join("  +  "))
    };
    let mut line = String::new();
    let mut ly = y0 + 46;
    for word in next.split(' ').filter(|w| !w.is_empty()) {
        if !line.is_empty() && line.len() + 1 + word.len() > 37 {
            c.text(&line, x0 as i32 + 2, ly, Fnt::M, 1, 0xA6D6DB, -1);
            ly += 18;
            line.clear();
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    c.text(&line, x0 as i32 + 2, ly, Fnt::M, 1, 0xA6D6DB, -1);
}

/// The whole Rove screen. Returns nothing; the touch targets are `hits()`.
pub fn paint_rove(c: &mut Canvas, sc: &Scene) {
    c.fill(BG);
    paint_pool(c, POOL, sc, false);
    paint_rows(c, sc);
    paint_chart(c, sc, 314);
    c.text(sc.hint, 360, 412, Fnt::M, 1, mix(DIM, INK, 0.6), 0);
}

// ------------------------------------------------------------------------------------------------ the SNAP screen

pub fn paint_snap(c: &mut Canvas, sc: &Scene) {
    use crate::snap_input::{fit, fkey_cell, wrap2};
    c.fill(BG);
    if sc.chart_open {
        paint_snap_chart(c, sc);
    } else {
        paint_pool(c, SNAP_POOL, sc, true);
        let v = sc.view;
        let unlocked = if sc.free { 6 } else { v.progress.unlocked.clamp(1, 6) };
        let x = 208;
        let head = if sc.free { "FREE PLAY".to_string() } else { format!("{} {}", v.level, LEVEL_NAMES[(v.level as usize).clamp(1, 6) - 1]) };
        c.text(&fit(&head, 14), x, 2, Fnt::M, 1, INK, -1);
        if let Some(r) = sc.rows.get(sc.focus) {
            c.text(&fit(&r.label, 14), x, 22, Fnt::M, 1, DIM, -1);
            c.text(&fit(&r.value, 14), x, 40, Fnt::M, 1, INK, -1);
            let w = (100.0 * r.frac.clamp(0.0, 1.0)) as i32;
            c.rrect_a(x, 60, 100, 4, 2.0, 0x2A5560, 0.6);
            if w > 3 {
                c.rrect_a(x, 60, w, 4, 2.0, 0x7FE8FF, 0.9);
            }
        }
        // what to try next, in short words
        let goals = v.progress.goals(unlocked);
        if !sc.free && unlocked < 6 {
            let (a, b) = wrap2(&format!("{} {}", goals.first().map_or("", |g| g.text), goals.first().map_or(String::new(), |g| format!("{}/{}", g.have, g.need))));
            let _ = (&a, &b);
            let mut lines = Vec::new();
            for g in goals.iter().take(2) {
                let words: Vec<&str> = g.text.split(' ').collect();
                let mut cur = String::new();
                for w in words {
                    if cur.len() + w.len() + 1 > 12 && !cur.is_empty() {
                        lines.push(std::mem::take(&mut cur));
                    }
                    if !cur.is_empty() {
                        cur.push(' ');
                    }
                    cur.push_str(w);
                }
                lines.push(format!("{} {}/{}", cur, g.have, g.need));
            }
            c.text("NEXT", x, 76, Fnt::M, 1, 0x7FE8FF, -1);
            for (k, l) in lines.iter().take(6).enumerate() {
                c.text(&fit(l, 12), x, 94 + k as i32 * 16, Fnt::M, 1, 0xA6D6DB, -1);
            }
        }
        c.text(&fit(sc.hint, 38), 160, 204, Fnt::M, 1, mix(DIM, INK, 0.6), 0);
    }
    // the four soft keys, and their second names with SHIFT held
    let names = if sc.shift { sc.keys[1] } else { sc.keys[0] };
    for (i, name) in names.iter().enumerate() {
        let (x, y, w, h) = fkey_cell(i);
        c.rrect_a(x as i32, y as i32, w as i32, h as i32, 6.0, if sc.shift { 0x58D6E0 } else { 0x2A5560 }, 0.5);
        c.text(&fit(name, crate::snap_input::FKEY_CHARS), (x + w / 2.0) as i32, y as i32 + 2, Fnt::M, 1, INK, 0);
    }
}

fn paint_snap_chart(c: &mut Canvas, sc: &Scene) {
    use crate::snap_input::fit;
    let v = sc.view;
    let unlocked = if sc.free { 6 } else { v.progress.unlocked.clamp(1, 6) };
    c.text("TIDE CHART", 160, 2, Fnt::M, 1, INK, 0);
    for l in 1..=6usize {
        let y = 22 + (l as i32 - 1) * 30;
        let open = l as u8 <= unlocked;
        if open {
            glow(c, 18.0, y as f32 + 8.0, 12.0, 0x7FE8FF, if l as u8 == v.level { 0.7 } else { 0.35 });
        } else {
            soft_ring(c, 18.0, y as f32 + 8.0, 6.0, 2.0, 0x2E6F78, 0.5);
        }
        c.text(&fit(LEVEL_NAMES[l - 1], 10), 36, y, Fnt::M, 1, if open { INK } else { 0x4C7F88 }, -1);
        if l as u8 == unlocked + 1 || (l as u8 == unlocked && unlocked < 6 && false) {
            // the next level's goals, beside it
        }
    }
    if !sc.free && unlocked < 6 {
        let goals = v.progress.goals(unlocked);
        c.text("NEXT", 150, 22, Fnt::M, 1, 0x7FE8FF, -1);
        let mut y = 40;
        for g in goals.iter().take(2) {
            let words: Vec<&str> = g.text.split(' ').collect();
            let mut cur = String::new();
            for w in words {
                if cur.len() + w.len() + 1 > 18 && !cur.is_empty() {
                    c.text(&cur, 150, y, Fnt::M, 1, 0xA6D6DB, -1);
                    y += 16;
                    cur.clear();
                }
                if !cur.is_empty() {
                    cur.push(' ');
                }
                cur.push_str(w);
            }
            c.text(&format!("{} {}/{}", cur, g.have, g.need), 150, y, Fnt::M, 1, 0xA6D6DB, -1);
            y += 24;
        }
    } else {
        c.text("ALL OPEN", 150, 22, Fnt::M, 1, 0x7FE8FF, -1);
    }
    c.text(&fit(sc.hint, 38), 160, 204, Fnt::M, 1, mix(DIM, INK, 0.6), 0);
}
