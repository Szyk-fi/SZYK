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
pub const CENTRE: (f32, f32) = (150.0, 128.0);
pub const R0: f32 = 24.0;
pub const DR: f32 = 17.0;
pub const SNAP_CENTRE: (f32, f32) = (104.0, 106.0);
pub const SNAP_R0: f32 = 24.0;
pub const SNAP_DR: f32 = 13.0;
pub const ROW_X: i32 = 440;
pub const ROW_W: i32 = 272;
pub const ROW_H: i32 = 48;
pub const ROW_Y: i32 = 6;
pub const VISIBLE: usize = 8;
/// The sixteen step cells of the focused ring (two rows of eight, 52 x 48 px each) and the button strip under them.
pub const GRID_X: i32 = 12;
pub const GRID_Y: i32 = 262;
pub const CELL_W: i32 = 52;
pub const CELL_H: i32 = 48;
pub const STRIP_X: i32 = 12;
pub const STRIP_Y: i32 = 372;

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
    /// The rows of the page being shown, and which of them has the focus.
    pub rows: &'a [RowText],
    pub focus: usize,
    pub ring: usize,
    pub hint: &'a str,
    pub shift: bool,
    pub keys: [[&'a str; 4]; 2],
    pub key_name: &'a str,
    pub page: usize,
    pub page_name: &'a str,
    pub undo_ready: bool,
    pub scene_pick: usize,
    pub evolve: u8,
    pub tap_step: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum HitId {
    Row(usize),
    Step(usize),
    Hold,
    Undo,
    Scene(usize),
    Disc,
}

/// What a touch at (x, y) lands on, given how many rows the page shows. Every zone is at least 48 px each way except
/// the disc's, which is one big zone (a tap picks the next ring).
pub fn hit(x: f32, y: f32, rows: usize) -> Option<HitId> {
    if x >= ROW_X as f32 && x < (ROW_X + ROW_W) as f32 && y >= ROW_Y as f32 {
        let i = ((y - ROW_Y as f32) / ROW_H as f32) as usize;
        if i < VISIBLE.min(rows) {
            return Some(HitId::Row(i));
        }
        return None;
    }
    let (gx, gy) = (x - GRID_X as f32, y - GRID_Y as f32);
    if gx >= 0.0 && gy >= 0.0 && gx < (CELL_W * 8) as f32 && gy < (CELL_H * 2) as f32 {
        return Some(HitId::Step((gy as i32 / CELL_H * 8 + gx as i32 / CELL_W) as usize));
    }
    let (sx, sy) = (x - STRIP_X as f32, y - STRIP_Y as f32);
    if sx >= 0.0 && sy >= 0.0 && sy < 48.0 {
        if sx < 70.0 {
            return Some(HitId::Hold);
        }
        if (74.0..144.0).contains(&sx) {
            return Some(HitId::Undo);
        }
        for k in 0..SCENES {
            let s0 = 150.0 + k as f32 * 68.0;
            if sx >= s0 && sx < s0 + 64.0 {
                return Some(HitId::Scene(k));
            }
        }
        return None;
    }
    let d = ((x - CENTRE.0).powi(2) + (y - CENTRE.1).powi(2)).sqrt();
    if d <= R0 + DR * 5.0 + DR {
        return Some(HitId::Disc);
    }
    None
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

fn ring_label(r: &Ring) -> String {
    if r.on {
        r.name()
    } else {
        "-".to_string()
    }
}

fn fit(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// The disc: rings, planets, hands.
fn paint_disc(c: &mut Canvas, sc: &Scene, centre: (f32, f32), r0: f32, dr: f32, small: bool) {
    let sc_k = dr / 30.0;
    let pad = 1.0;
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
        // the steps: planets where there is a hit (a ghost note is a small dim one), a quiet dot where there is not
        for s in 0..STEPS {
            let (x, y) = polar(centre, r, s as f32 / 16.0);
            let st = ring.step_state(s);
            let fl = sc.flash[k][s];
            if st > 0 {
                let pr = (match st { 2 => 14.0, 3 => 6.5, _ => 10.5 }) * sc_k + pad;
                let a = (if focus { 0.95 } else { 0.7 }) * ga * if st == 3 { 0.6 } else { 1.0 };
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
        let trail = if small { 8 } else { 12 };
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
            let n = if small { 14 } else { 20 };
            for i in 1..n {
                let f = i as f32 / n as f32;
                let (x, y) = polar(centre, r * f, hand);
                glow(c, x, y, 5.0 * sc_k + 1.0, col, 0.055);
            }
        }
    }
    // the top of the disc is step 1: a soft mark where every ring begins
    let (x, y) = polar(centre, r0 + dr * (RINGS as f32 - 1.0) + dr * 0.8, 0.0);
    glow(c, x, y, 7.0 + dr * 0.3, 0xFFFFFF, 0.28);
}

fn paint_centre(c: &mut Canvas, sc: &Scene, centre: (f32, f32), small: bool) {
    let rv = &sc.view.rings[sc.ring];
    let r = &rv.ring;
    glow(c, centre.0, centre.1, if small { 20.0 } else { 20.0 }, 0x14123A, 0.9);
    let name = if r.on { ratio_name(r.ratio as usize) } else { "-".to_string() };
    c.text(&name, centre.0 as i32, centre.1 as i32 - 8, Fnt::M, 1, if r.on { RING_RGB[sc.ring] } else { DIM }, 0);
}

/// The bar counter and the downbeat marker: BAR n, four beat pips, and a flash on the one.
fn paint_bar(c: &mut Canvas, sc: &Scene, x: i32, y: i32) {
    let v = sc.view;
    let col = RING_RGB[sc.ring];
    c.text(&format!("BAR {}", v.bars + 1), x, y, Fnt::M, 1, if v.running { INK } else { DIM }, -1);
    let beat = if v.running { Some(((v.beat * 4.0) as usize).min(3)) } else { None };
    for i in 0..4 {
        let (px, py) = (x as f32 + 78.0 + i as f32 * 16.0, y as f32 + 8.0);
        let lit = beat == Some(i);
        let base = if i == 0 { 5.0 } else { 3.5 };
        glow(c, px, py, base * 2.0, if i == 0 { 0xFFFFFF } else { col }, if lit { 0.95 } else { 0.18 });
        if lit && i == 0 {
            glow(c, px, py, 16.0, 0xFFFFFF, 0.35 * (1.0 - (v.beat * 4.0).fract()));
        }
    }
}

fn pill(c: &mut Canvas, x: i32, y: i32, w: i32, text: &str, rgb: u32) {
    c.rrect_a(x, y, w, 24, 12.0, rgb, 0.30);
    c.rrect_line(x, y, w, 24, 12.0, 1.0, rgb);
    c.text(text, x + w / 2, y + 4, Fnt::M, 1, INK, 0);
}

fn wrap2(s: &str, n: usize) -> [String; 2] {
    let mut lines = [String::new(), String::new()];
    let mut i = 0;
    for w in s.split_whitespace() {
        let add = if lines[i].is_empty() { w.len() } else { lines[i].len() + 1 + w.len() };
        if add > n && i == 0 {
            i = 1;
        }
        if i == 1 && lines[1].len() + w.len() + 1 > n {
            break;
        }
        if !lines[i].is_empty() {
            lines[i].push(' ');
        }
        lines[i].push_str(w);
    }
    lines
}

pub fn paint_rove(c: &mut Canvas, sc: &Scene) {
    c.px.copy_from_slice(background(false));
    let v = sc.view;
    let col = RING_RGB[sc.ring];
    paint_disc(c, sc, CENTRE, R0, DR, false);
    paint_centre(c, sc, CENTRE, false);
    if sc.capture > 0.0 {
        glow(c, CENTRE.0, CENTRE.1, 200.0, 0xFFFFFF, 0.30 * sc.capture);
    }
    paint_bar(c, sc, 10, 6);
    if v.hold {
        pill(c, 292, 6, 68, "HOLD", 0xFFB020);
    }
    if sc.evolve > 0 {
        pill(c, if v.hold { 366 } else { 292 }, 6, 70, "EVOLVE", 0x6FE3FF);
    }
    // the ring legend: what each ring plays
    for k in 0..RINGS {
        let r = &v.rings[k].ring;
        let y = 40 + k as i32 * 32;
        let on = r.on;
        glow(c, 302.0, y as f32 + 8.0, 9.0, RING_RGB[k], if on { 0.9 } else { 0.25 });
        let lock = if r.lock { " L" } else { "" };
        c.text(&format!("{}{}", fit(&ring_label(r), 13), lock), 316, y, Fnt::M, 1, if k == sc.ring { INK } else if on { 0xC8C2EE } else { 0x6F69A0 }, -1);
        if k == sc.ring {
            soft_ring(c, 302.0, y as f32 + 8.0, 12.0, 2.0, RING_RGB[k], 0.45);
        }
    }
    // the sixteen steps of the focused ring: tap one to toggle it, tap again quickly for accent, ghost, off
    let ring = &v.rings[sc.ring];
    let now = if ring.ring.on && v.running { Some(((ring.phase * 16.0) as usize) % 16) } else { None };
    for s in 0..16 {
        let (x, y) = (GRID_X + (s % 8) as i32 * CELL_W, GRID_Y + (s / 8) as i32 * CELL_H);
        let st = if ring.ring.on { ring.ring.step_state(s) } else { 0 };
        let (fill, a) = match st {
            1 => (mix(BG, col, 0.62), 0.92),
            2 => (mix(col, 0xFFFFFF, 0.25), 0.95),
            3 => (mix(BG, col, 0.35), 0.55),
            _ => (0x24215A, 0.55),
        };
        c.rrect_a(x + 3, y + 3, CELL_W - 6, CELL_H - 6, 9.0, fill, a);
        let fl = sc.flash[sc.ring][s];
        if fl > 0.02 {
            glow(c, (x + CELL_W / 2) as f32, (y + CELL_H / 2) as f32, 34.0, col, 0.5 * fl);
        }
        if st == 2 {
            glow(c, (x + CELL_W / 2) as f32, (y + CELL_H / 2) as f32, 16.0, 0xFFFFFF, 0.40);
        }
        if st == 3 {
            c.rrect_line(x + 3, y + 3, CELL_W - 6, CELL_H - 6, 9.0, 1.0, mix(col, 0xFFFFFF, 0.2));
        }
        if now == Some(s) {
            c.rrect_line(x + 3, y + 3, CELL_W - 6, CELL_H - 6, 9.0, 2.0, 0xFFFFFF);
        }
        if s == 0 {
            // the downbeat: a warm edge, not a blob
            c.rrect_line(x + 3, y + 3, CELL_W - 6, CELL_H - 6, 9.0, 1.5, 0xFFD9A0);
        }
        let num = format!("{}", s + 1);
        c.text(&num, x + CELL_W / 2, y + CELL_H / 2 - 8, Fnt::M, 1, if st > 0 { INK } else if s == 0 { INK } else { 0x8E88C4 }, 0);
    }
    // HOLD, UNDO and the four scenes
    let hold_on = v.hold;
    c.rrect_a(STRIP_X, STRIP_Y, 70, 48, 12.0, if hold_on { 0xFFB020 } else { 0x24215A }, if hold_on { 0.60 } else { 0.8 });
    c.rrect_line(STRIP_X, STRIP_Y, 70, 48, 12.0, 1.2, if hold_on { 0xFFB020 } else { 0x4A4590 });
    c.text("HOLD", STRIP_X + 35, STRIP_Y + 16, Fnt::M, 1, INK, 0);
    c.rrect_a(STRIP_X + 74, STRIP_Y, 70, 48, 12.0, 0x24215A, if sc.undo_ready { 0.8 } else { 0.35 });
    c.rrect_line(STRIP_X + 74, STRIP_Y, 70, 48, 12.0, 1.2, if sc.undo_ready { 0x8E88C4 } else { 0x3A3870 });
    c.text("UNDO", STRIP_X + 109, STRIP_Y + 16, Fnt::M, 1, if sc.undo_ready { INK } else { 0x6F69A0 }, 0);
    for k in 0..SCENES {
        let x = STRIP_X + 150 + k as i32 * 68;
        let has = v.scene_has[k];
        let now_k = v.scene_now == k;
        let queued = v.scene_q == Some(k);
        c.rrect_a(x, STRIP_Y, 64, 48, 12.0, if has { mix(BG, col, 0.5) } else { 0x24215A }, if has { 0.7 } else { 0.4 });
        if now_k {
            c.rrect_line(x, STRIP_Y, 64, 48, 12.0, 2.0, 0xFFFFFF);
        } else if queued && (sc.time * 4.0).fract() < 0.5 {
            c.rrect_line(x, STRIP_Y, 64, 48, 12.0, 2.0, col);
        } else if sc.scene_pick == k {
            c.rrect_line(x, STRIP_Y, 64, 48, 12.0, 1.2, 0x8E88C4);
        }
        c.text(SCENE_NAMES[k], x + 32, STRIP_Y + 16, Fnt::M, 1, if has { INK } else { 0x8E88C4 }, 0);
    }
    // the rows of this page
    for i in 0..VISIBLE.min(sc.rows.len()) {
        let row = &sc.rows[i];
        let y = ROW_Y + i as i32 * ROW_H;
        let on = i == sc.focus;
        if on {
            c.rrect_a(ROW_X, y + 2, ROW_W, ROW_H - 4, 12.0, mix(BG, col, 0.5), 0.30);
            c.rrect_line(ROW_X, y + 2, ROW_W, ROW_H - 4, 12.0, 1.2, col);
        }
        c.text(&row.label, ROW_X + 14, y + 8, Fnt::M, 1, if on { INK } else { DIM }, -1);
        c.text(&fit(&row.value, 20), ROW_X + ROW_W - 14, y + 8, Fnt::M, 1, if on { INK } else { 0xC8C2EE }, 1);
        let bw = ROW_W - 28;
        c.rect_a(ROW_X + 14, y + 33, bw, 3, 0x6A64A8, 0.35);
        c.rect_a(ROW_X + 14, y + 33, ((bw as f32) * row.frac.clamp(0.0, 1.0)) as i32, 3, col, 0.9);
    }
    // the hint, in two lines
    let lines = wrap2(sc.hint, 34);
    c.text(&lines[0], ROW_X + 4, 400, Fnt::M, 1, DIM, -1);
    c.text(&lines[1], ROW_X + 4, 416, Fnt::M, 1, DIM, -1);
    c.text(sc.key_name, 292, 222, Fnt::M, 1, 0x8E88C4, -1);
    c.text(&format!("{} {}/4", sc.page_name, sc.page + 1), 292, 240, Fnt::M, 1, 0x8E88C4, -1);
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
    c.text(&format!("RING {}", sc.ring + 1), x, 6, Fnt::M, 1, col, -1);
    c.text(&fit(&ring_label(r), 12), x, 24, Fnt::M, 1, INK, -1);
    if let Some(row) = sc.rows.get(sc.focus) {
        c.text(&row.label, x, 52, Fnt::M, 1, DIM, -1);
        c.text(&fit(&row.value, 12), x, 70, Fnt::M, 1, INK, -1);
        c.rect_a(x, 90, 98, 3, 0x6A64A8, 0.35);
        c.rect_a(x, 90, (98.0 * row.frac.clamp(0.0, 1.0)) as i32, 3, col, 0.9);
    }
    c.text(&format!("BAR {}", sc.view.bars + 1), x, 102, Fnt::M, 1, if sc.view.running { INK } else { DIM }, -1);
    let mut tag = String::new();
    if sc.view.hold {
        tag.push_str("HOLD ");
    }
    if sc.evolve > 0 {
        tag.push_str("EVOLVE");
    }
    c.text(&tag, x, 122, Fnt::M, 1, if sc.view.hold { 0xFFB020 } else { 0x6FE3FF }, -1);
    for k in 0..SCENES {
        let lit = sc.view.scene_has[k];
        c.text(SCENE_NAMES[k], 220 + k as i32 * 22, 142, Fnt::M, 1, if sc.view.scene_now == k { 0xFFFFFF } else if lit { col } else { 0x5A5490 }, 0);
    }
    c.text(sc.hint, 4, 200, Fnt::M, 1, DIM, -1);
    let names = &sc.keys[sc.shift as usize];
    for i in 0..4 {
        let bx = 3 + i as i32 * 79;
        c.rrect_a(bx, 220, 76, 18, 5.0, if sc.shift { 0x3A2F7A } else { 0x24215A }, 0.9);
        c.text(names[i], bx + 38, 221, Fnt::M, 1, INK, 0);
    }
}
