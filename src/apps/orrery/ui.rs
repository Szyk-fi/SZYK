//! ORRERY's picture: concentric soft rings, planets that are feathered radial glows, a hand with a trail on every ring,
//! hits that flash and bloom, a quiet ratio label in the middle and a dust of stars behind. Painted into an RGBA canvas
//! (720 x 432 for the Rove, 320 x 240 for the SNAP). Nothing has a hard edge: every light is `(1 - (d / r)^2)^2`.
//!
//! No text is under 14 px (the 8 x 16 font); the touch rows are 48 px each way.

use super::engine::View;
use super::model::*;
use crate::apps::pedalboard::canvas::{mix, Canvas, Fnt};
use std::sync::OnceLock;

pub const W: i32 = 720;
pub const H: i32 = 432;
pub const SNAP_W: i32 = 320;
pub const SNAP_H: i32 = 240;
/// The Rove's orrery: centre and the radius of the first ring and the gap between rings.
pub const CENTRE: (f32, f32) = (216.0, 216.0);
pub const R0: f32 = 52.0;
pub const DR: f32 = 30.0;
pub const SNAP_CENTRE: (f32, f32) = (104.0, 106.0);
pub const SNAP_R0: f32 = 24.0;
pub const SNAP_DR: f32 = 13.0;
pub const ROW_X: i32 = 440;
pub const ROW_W: i32 = 272;
pub const ROW_H: i32 = 48;
pub const ROW_Y: i32 = 6;
pub const VISIBLE: usize = 8;

pub const INK: u32 = 0xF1EAFF;
pub const DIM: u32 = 0x9A93C0;
pub const BG: u32 = 0x04050D;
pub const RING_RGB: [u32; RINGS] = [0xFFB36B, 0x6FE3FF, 0xC59BFF, 0xFF7FA6, 0x9BFFB4, 0xFFE27A];

pub struct RowText {
    pub label: String,
    pub value: String,
    pub frac: f32,
}

pub struct Scene<'a> {
    pub view: &'a View,
    /// Hit bloom per ring and step, 1 down to 0.
    pub flash: &'a [[f32; STEPS]; RINGS],
    /// Mutation ripple: ring and its strength 1 down to 0.
    pub ripple: (usize, f32),
    pub capture: f32,
    pub time: f32,
    pub rows: &'a [RowText],
    pub focus: usize,
    pub ring: usize,
    pub hint: &'a str,
    pub shift: bool,
    pub keys: [[&'a str; 4]; 2],
    pub moments: [bool; MOMENTS],
    pub key_name: &'a str,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum HitId {
    Row(usize),
    Ring(usize),
}

/// The ring a point on the Rove's disc is nearest to, if it is on the disc.
pub fn ring_at(x: f32, y: f32) -> Option<usize> {
    let d = ((x - CENTRE.0).powi(2) + (y - CENTRE.1).powi(2)).sqrt();
    if d > R0 + DR * 5.0 + DR * 0.6 {
        return None;
    }
    let k = ((d - R0) / DR).round().clamp(0.0, 5.0);
    Some(k as usize)
}

/// What a touch at (x, y) lands on, given which row is the first shown.
pub fn hit(x: f32, y: f32, top: usize) -> Option<HitId> {
    if x >= ROW_X as f32 && x < (ROW_X + ROW_W) as f32 && y >= ROW_Y as f32 {
        let i = ((y - ROW_Y as f32) / ROW_H as f32) as usize;
        if i < VISIBLE {
            return Some(HitId::Row(top + i));
        }
    }
    ring_at(x, y).map(HitId::Ring)
}

pub fn first_row(focus: usize, total: usize) -> usize {
    if total <= VISIBLE {
        0
    } else {
        focus.saturating_sub(VISIBLE - 1).min(total - VISIBLE)
    }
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

/// A soft round light: strength `a` in the middle, falling smoothly to nothing at radius `r`.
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
    let iw = 1.0 / w;
    for y in y0..=y1 {
        let dy = y as f32 + 0.5 - cy;
        for x in x0..=x1 {
            let dx = x as f32 + 0.5 - cx;
            let d = ((dx * dx + dy * dy).sqrt() - r).abs() * iw;
            if d < 1.0 {
                let t = 1.0 - d * d;
                add_px(c, x, y, rgb, a * t * t);
            }
        }
    }
}

fn dust(w: i32, h: i32) -> Vec<u8> {
    let mut c = Canvas::new(w as usize, h as usize);
    c.fill(BG);
    let mut s = 0x9E37_79B9u32;
    let mut rnd = || {
        s ^= s << 13;
        s ^= s >> 17;
        s ^= s << 5;
        s as f32 / u32::MAX as f32
    };
    let n = (w * h / 900) as usize;
    for _ in 0..n {
        let (x, y, b) = (rnd() * w as f32, rnd() * h as f32, rnd());
        let tint = if b > 0.85 { 0xB8C8FF } else { 0x8A86C8 };
        glow(&mut c, x, y, 1.6 + b * 2.0, tint, 0.10 + b * 0.30);
    }
    // a faint breath of light behind the orrery
    glow(&mut c, CENTRE.0 * w as f32 / W as f32, CENTRE.1 * h as f32 / H as f32, h as f32 * 0.56, 0x1B1A44, 0.55);
    c.px
}

fn background(snap: bool) -> &'static [u8] {
    static ROVE: OnceLock<Vec<u8>> = OnceLock::new();
    static SNAP: OnceLock<Vec<u8>> = OnceLock::new();
    if snap {
        SNAP.get_or_init(|| dust(SNAP_W, SNAP_H))
    } else {
        ROVE.get_or_init(|| dust(W, H))
    }
}

fn polar(c: (f32, f32), r: f32, turns: f32) -> (f32, f32) {
    let a = turns * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
    (c.0 + a.cos() * r, c.1 + a.sin() * r)
}

fn sound_label(r: &Ring) -> &'static str {
    r.sound().name()
}

/// The disc: rings, planets, hands.
fn paint_disc(c: &mut Canvas, sc: &Scene, centre: (f32, f32), r0: f32, dr: f32, small: bool) {
    let sc_k = if small { 0.5 } else { 1.0 };
    // an empty orrery shows a faint ghost of the plan, turning slowly: it says what a press will start
    let ghost = sc.view.rings.iter().all(|r| !r.ring.on);
    let ga = if ghost { 0.30 } else { 1.0 };
    for k in 0..RINGS {
        let rv = &sc.view.rings[k];
        let r = r0 + dr * k as f32;
        let col = RING_RGB[k];
        let focus = k == sc.ring && !ghost;
        let ghost_ring = starter_ring(k);
        let ring = if ghost { &ghost_ring } else { &rv.ring };
        let phase = if ghost { (sc.time * 0.05 * steps_per_beat(ring.ratio as usize) as f32 / 4.0).fract() } else { rv.phase };
        let base = if ghost { 0.14 } else if ring.on { if focus { 0.55 } else { 0.26 } } else if focus { 0.22 } else { 0.07 };
        soft_ring(c, centre.0, centre.1, r, 2.2 * sc_k + 0.6, col, base);
        if focus {
            soft_ring(c, centre.0, centre.1, r, 7.0 * sc_k, col, 0.07);
        }
        // a mutation ripple travels outwards over the ring that just changed
        if sc.ripple.1 > 0.0 && sc.ripple.0 == k {
            let t = 1.0 - sc.ripple.1;
            soft_ring(c, centre.0, centre.1, r + t * dr * 1.2, 3.0 * sc_k + 1.0, mix(col, 0xFFFFFF, 0.5), 0.30 * sc.ripple.1);
        }
        if !ring.on {
            continue;
        }
        // the steps: planets where there is a hit, a quiet dot where there is not
        for s in 0..STEPS {
            let (x, y) = polar(centre, r, s as f32 / 16.0);
            let hit = ring.mask >> s & 1 == 1;
            let acc = ring.accent >> s & 1 == 1;
            let fl = sc.flash[k][s];
            if hit {
                let pr = (if acc { 14.0 } else { 10.5 }) * sc_k + if small { 1.0 } else { 0.0 };
                let a = (if focus { 0.95 } else { 0.7 }) * ga;
                glow(c, x, y, pr * 2.6, col, 0.26 * a);
                glow(c, x, y, pr, mix(col, 0xFFFFFF, 0.25), a);
                glow(c, x, y, pr * 0.45, 0xFFFFFF, 0.55 * a);
            } else {
                glow(c, x, y, 3.2 * sc_k + 0.8, col, if focus { 0.40 } else { 0.18 });
            }
            if fl > 0.01 {
                let bloom = (1.0 - fl) * 14.0 * sc_k;
                glow(c, x, y, (16.0 * sc_k + 2.0) + bloom, col, 0.55 * fl);
                glow(c, x, y, 8.0 * sc_k + 1.0, 0xFFFFFF, 0.5 * fl);
            }
        }
        // the hand and its trail
        let hand = phase;
        let trail = if small { 8 } else { 16 };
        for t in 0..trail {
            let f = t as f32 / trail as f32;
            let (x, y) = polar(centre, r, hand - f * 0.075);
            glow(c, x, y, (7.0 - 4.0 * f) * sc_k + 1.0, col, 0.33 * (1.0 - f) * (1.0 - f) * ga);
        }
        let (hx, hy) = polar(centre, r, hand);
        glow(c, hx, hy, 8.5 * sc_k + 1.5, 0xFFFFFF, 0.5 * ga);
        glow(c, hx, hy, 15.0 * sc_k + 2.0, col, 0.28 * ga);
        if focus {
            // a faint spoke from the middle to the focused ring's hand
            let n = if small { 14 } else { 30 };
            for i in 1..n {
                let f = i as f32 / n as f32;
                let (x, y) = polar(centre, r * f, hand);
                glow(c, x, y, 5.0 * sc_k + 1.0, col, 0.055);
            }
        }
    }
}

fn paint_centre(c: &mut Canvas, sc: &Scene, centre: (f32, f32), small: bool) {
    let rv = &sc.view.rings[sc.ring];
    let r = &rv.ring;
    glow(c, centre.0, centre.1, if small { 20.0 } else { 44.0 }, 0x14123A, 0.9);
    let name = if r.on { ratio_name(r.ratio as usize) } else { "-".to_string() };
    c.text(&name, centre.0 as i32, centre.1 as i32 - 8, Fnt::M, 1, if r.on { RING_RGB[sc.ring] } else { DIM }, 0);
    if !small {
        let line = if r.on { sound_label(r) } else { "EMPTY" };
        c.text(line, centre.0 as i32, centre.1 as i32 + 12, Fnt::M, 1, DIM, 0);
    }
}

pub fn paint_rove(c: &mut Canvas, sc: &Scene) {
    c.px.copy_from_slice(background(false));
    paint_disc(c, sc, CENTRE, R0, DR, false);
    paint_centre(c, sc, CENTRE, false);
    if sc.capture > 0.0 {
        glow(c, CENTRE.0, CENTRE.1, 235.0, 0xFFFFFF, 0.30 * sc.capture);
    }
    // the rows
    let top = first_row(sc.focus, sc.rows.len());
    for i in 0..VISIBLE.min(sc.rows.len()) {
        let row = &sc.rows[top + i];
        let y = ROW_Y + i as i32 * ROW_H;
        let on = top + i == sc.focus;
        if on {
            c.rrect_a(ROW_X, y + 2, ROW_W, ROW_H - 4, 12.0, mix(BG, RING_RGB[sc.ring], 0.5), 0.30);
            c.rrect_line(ROW_X, y + 2, ROW_W, ROW_H - 4, 12.0, 1.2, RING_RGB[sc.ring]);
        }
        c.text(&row.label, ROW_X + 14, y + 8, Fnt::M, 1, if on { INK } else { DIM }, -1);
        c.text(&row.value, ROW_X + ROW_W - 14, y + 8, Fnt::M, 1, if on { INK } else { 0xC8C2EE }, 1);
        let bw = ROW_W - 28;
        c.rect_a(ROW_X + 14, y + 33, bw, 3, 0x6A64A8, 0.35);
        c.rect_a(ROW_X + 14, y + 33, ((bw as f32) * row.frac.clamp(0.0, 1.0)) as i32, 3, RING_RGB[sc.ring], 0.9);
    }
    if sc.rows.len() > VISIBLE {
        let more = if top + VISIBLE < sc.rows.len() { "MORE BELOW" } else { "MORE ABOVE" };
        c.text(more, ROW_X + ROW_W / 2, ROW_Y + VISIBLE as i32 * ROW_H + 1, Fnt::M, 1, 0x6F69A0, 0);
    }
    // the moments, four small lights, and the hint
    for m in 0..MOMENTS {
        let (x, y) = (24.0 + m as f32 * 20.0, 26.0);
        glow(c, x, y, 8.0, if sc.moments[m] { 0xFFFFFF } else { 0x3A3870 }, if sc.moments[m] { 0.75 } else { 0.5 });
    }
    c.text(sc.key_name, W - 14, 408, Fnt::M, 1, DIM, 1);
    c.text(sc.hint, 14, 408, Fnt::M, 1, DIM, -1);
}

pub fn paint_snap(c: &mut Canvas, sc: &Scene) {
    c.px.copy_from_slice(background(true));
    paint_disc(c, sc, SNAP_CENTRE, SNAP_R0, SNAP_DR, true);
    paint_centre(c, sc, SNAP_CENTRE, true);
    if sc.capture > 0.0 {
        glow(c, SNAP_CENTRE.0, SNAP_CENTRE.1, 110.0, 0xFFFFFF, 0.30 * sc.capture);
    }
    let r = &sc.view.rings[sc.ring].ring;
    let col = RING_RGB[sc.ring];
    let x = 214;
    c.text(&format!("RING {}", sc.ring + 1), x, 8, Fnt::M, 1, col, -1);
    c.text(if r.on { sound_label(r) } else { "EMPTY" }, x, 28, Fnt::M, 1, INK, -1);
    if let Some(row) = sc.rows.get(sc.focus) {
        c.text(&row.label, x, 62, Fnt::M, 1, DIM, -1);
        c.text(&row.value, x, 82, Fnt::M, 1, INK, -1);
        c.rect_a(x, 104, 98, 3, 0x6A64A8, 0.35);
        c.rect_a(x, 104, (98.0 * row.frac.clamp(0.0, 1.0)) as i32, 3, col, 0.9);
    }
    let on = sc.view.rings.iter().filter(|r| r.ring.on).count();
    c.text(&format!("{} RINGS", on), x, 124, Fnt::M, 1, DIM, -1);
    for m in 0..MOMENTS {
        glow(c, 220.0 + m as f32 * 18.0, 158.0, 7.0, if sc.moments[m] { 0xFFFFFF } else { 0x3A3870 }, if sc.moments[m] { 0.75 } else { 0.5 });
    }
    c.text(sc.hint, 4, 200, Fnt::M, 1, DIM, -1);
    let names = &sc.keys[sc.shift as usize];
    for i in 0..4 {
        let bx = 3 + i as i32 * 79;
        c.rrect_a(bx, 220, 76, 18, 5.0, if sc.shift { 0x3A2F7A } else { 0x24215A }, 0.9);
        c.text(names[i], bx + 38, 221, Fnt::M, 1, INK, 0);
    }
}
