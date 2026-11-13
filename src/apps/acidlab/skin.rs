//! The look of ACID LAB: drawing helpers for the surface (brushed graphite plates lit from the top left, recessed glass
//! displays, engraved type), knobs as objects (knurled skirt, lit scale, pointer), segmented meters with peak hold and
//! fader caps. Everything is drawn from scratch on the software canvas; the static parts are drawn once per page and
//! cached by `ui.rs`, so the per-frame cost is the moving parts only.

use super::widgets::{zone_of, PeakHold, Zone};
use crate::apps::pedalboard::canvas::*;
use std::f32::consts::{PI, TAU};

pub const BLACK: u32 = 0x000000;
pub const WHITE: u32 = 0xFFFFFF;
pub const GRAPHITE: u32 = 0x1A1D25;
pub const GRAPHITE_HI: u32 = 0x2B303C;
pub const GLASS0: u32 = 0x07080B;
pub const GLASS1: u32 = 0x10131A;
pub const ZONE_GREEN: u32 = 0x3FD98C;
pub const ZONE_AMBER: u32 = 0xFFC247;
pub const ZONE_RED: u32 = 0xFF4D4D;

#[inline]
pub fn hash(n: u32) -> u32 {
    let mut x = n.wrapping_mul(0x9E37_79B1) ^ 0x85EB_CA6B;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x
}
/// -1..1, stable per index.
#[inline]
pub fn noise(n: u32) -> f32 {
    (hash(n) & 0xFFFF) as f32 / 32767.5 - 1.0
}

/// The whole chassis: dark graphite with a faint horizontal grain, lighter at the top left.
pub fn chassis(c: &mut Canvas) {
    let (w, h) = (c.w, c.h);
    for y in 0..h {
        let t = y as f32 / h as f32;
        let base = mix(0x181B23, 0x0B0C10, t);
        let row = noise(y as u32 * 977) * 3.0;
        for x in 0..w {
            let lit = (1.0 - (x as f32 / w as f32) * 0.6 - t * 0.5).max(0.0) * 5.0;
            let g = row + noise((y as u32) << 12 ^ (x as u32 / 3)) * 1.6 + lit;
            let i = ((y * w + x) * 4) as usize;
            let (r, gg, b) = (((base >> 16) & 255) as f32, ((base >> 8) & 255) as f32, (base & 255) as f32);
            c.px[i] = (r + g).clamp(0.0, 255.0) as u8;
            c.px[i + 1] = (gg + g).clamp(0.0, 255.0) as u8;
            c.px[i + 2] = (b + g * 1.1).clamp(0.0, 255.0) as u8;
            c.px[i + 3] = 255;
        }
    }
}

/// A raised, brushed plate with a soft shadow, a lit top edge and a faint tint of `tint` along the top.
pub fn plate(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, rad: f32, base: u32, tint: u32) {
    c.rrect_a(x, y + 3, w, h, rad + 1.0, BLACK, 0.30);
    c.rrect_a(x - 1, y + 1, w + 2, h + 2, rad + 1.0, BLACK, 0.35);
    c.rrect(x, y, w, h, rad, mix(base, BLACK, 0.55));
    c.rrect(x + 1, y + 1, w - 2, h - 2, (rad - 1.0).max(1.0), base);
    let r = rad as i32;
    for yy in (y + 2)..(y + h - 2) {
        let g = noise(yy as u32 * 131 + 7);
        let t = (yy - y) as f32 / h as f32;
        c.rect_a(x + r.min(4), yy, w - 2 * r.min(4), 1, if g > 0.0 { WHITE } else { BLACK }, g.abs() * 0.035 + (1.0 - t) * 0.03);
    }
    if tint != 0 {
        for yy in 0..5 {
            c.rect_a(x + 3, y + 2 + yy, w - 6, 1, tint, 0.18 - yy as f32 * 0.035);
        }
    }
    c.rect_a(x + r, y + 1, w - 2 * r, 1, WHITE, 0.20);
    c.rect_a(x + r, y + h - 2, w - 2 * r, 1, BLACK, 0.45);
}

/// A recessed glass display: a bevel with a lit lower lip, dark glass with a gentle gradient and a shadow at the top.
pub fn recess(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, rad: f32) {
    c.rrect(x, y + 1, w, h, rad, mix(GRAPHITE_HI, WHITE, 0.10));
    c.rrect(x, y, w, h, rad, 0x050608);
    c.gradient(x + 1, y + 1, w - 2, h - 2, (rad - 1.0).max(1.0), GLASS0, GLASS1);
    c.rect_a(x + 2, y + 1, w - 4, 1, BLACK, 0.8);
    c.rect_a(x + 2, y + 2, w - 4, 2, BLACK, 0.35);
}

/// Text with `track` extra pixels between glyphs. `align`: -1 left, 0 centre, 1 right.
pub fn text_t(c: &mut Canvas, s: &str, x: i32, y: i32, f: Fnt, col: u32, align: i8, track: i32) {
    let n = s.chars().count() as i32;
    if n == 0 {
        return;
    }
    let total = n * f.cw() + (n - 1) * track;
    let mut cx = match align {
        0 => x - total / 2,
        a if a > 0 => x - total,
        _ => x,
    };
    let mut buf = [0u8; 4];
    for ch in s.chars() {
        c.text(ch.encode_utf8(&mut buf), cx, y, f, 1, col, -1);
        cx += f.cw() + track;
    }
}
/// Engraved caps: tracked glyphs with a light lip one pixel below, as if cut into the plate.
pub fn engrave(c: &mut Canvas, s: &str, x: i32, y: i32, col: u32, align: i8) {
    let lip = mix(GRAPHITE, WHITE, 0.16);
    text_t(c, s, x, y + 1, Fnt::S, lip, align, 1);
    text_t(c, s, x, y, Fnt::S, col, align, 1);
}

/// A small lit lamp: a glow when on, a dark lens when off.
pub fn lamp(c: &mut Canvas, cx: f32, cy: f32, r: f32, col: u32, on: bool) {
    c.circle(cx, cy, r + 1.5, 0x050608);
    if on {
        c.circle_a(cx, cy, r + 4.0, col, 0.16);
        c.circle_a(cx, cy, r + 2.0, col, 0.22);
        c.circle(cx, cy, r, col);
        c.circle_a(cx - r * 0.3, cy - r * 0.3, r * 0.45, WHITE, 0.55);
    } else {
        c.circle(cx, cy, r, mix(col, GLASS0, 0.82));
        c.circle_a(cx - r * 0.3, cy - r * 0.3, r * 0.4, WHITE, 0.10);
    }
}

/// A recessed LCD window with a value in it. The font drops to the small one if the text would not fit.
pub fn lcd(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, text: &str, col: u32) {
    recess(c, x, y, w, h, 3.0);
    let n = text.chars().count() as i32;
    let f = if n * Fnt::M.cw() + 6 <= w && h >= 17 { Fnt::M } else { Fnt::S };
    c.text(text, x + w / 2, y + (h - f.ch()) / 2 + 1, f, 1, col, 0);
}

/// A key: raised, with a lit top edge. `on` fills it with the identity colour.
pub fn key(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, on: bool, col: u32) {
    c.rrect_a(x, y + 2, w, h, 6.0, BLACK, 0.45);
    if on {
        c.rrect(x, y, w, h, 6.0, mix(col, BLACK, 0.55));
        c.gradient(x + 1, y + 1, w - 2, h - 2, 5.0, mix(col, WHITE, 0.12), mix(col, BLACK, 0.30));
        c.rect_a(x + 5, y + 2, w - 10, 1, WHITE, 0.45);
        c.rrect_a(x - 2, y - 2, w + 4, h + 4, 8.0, col, 0.10);
    } else {
        c.rrect(x, y, w, h, 6.0, 0x090A0D);
        c.gradient(x + 1, y + 1, w - 2, h - 2, 5.0, mix(GRAPHITE_HI, WHITE, 0.05), mix(GRAPHITE, BLACK, 0.2));
        c.rect_a(x + 5, y + 2, w - 10, 1, WHITE, 0.16);
    }
}

/// A knob seen from above: a lit scale (ticks and an arc in `col` up to the value), a knurled skirt that turns with the
/// value, a domed cap and a pointer. `r` is the skirt radius.
pub fn knob_obj(c: &mut Canvas, cx: f32, cy: f32, r: f32, norm: f32, col: u32, focused: bool) {
    let (a0, a1) = (-0.75 * PI, 0.75 * PI);
    let a = a0 + (a1 - a0) * norm;
    // scale: eleven ticks, lit up to the value, and a thin lit arc
    let rt = r + 4.5;
    c.arc(cx, cy, rt + 1.5, 2.0, a0, a1, 0x0A0B0F);
    for i in 0..=10 {
        let t = i as f32 / 10.0;
        let ang = a0 + (a1 - a0) * t;
        let on = t <= norm + 0.001;
        let (s, co) = (ang.sin(), -ang.cos());
        let len = if i % 5 == 0 { 3.6 } else { 2.2 };
        c.line(cx + s * (rt - 0.5), cy + co * (rt - 0.5), cx + s * (rt + len), cy + co * (rt + len), 1.4, if on { col } else { 0x3A4050 });
    }
    if norm > 0.01 {
        c.arc(cx, cy, rt + 1.5, 2.2, a0, a, col);
    }
    // body
    c.circle_a(cx + 1.0, cy + 3.0, r + 2.0, BLACK, 0.55);
    c.circle(cx, cy, r + 0.5, 0x050608);
    c.circle(cx, cy, r, mix(GRAPHITE_HI, BLACK, 0.35));
    // knurl: alternate light and dark ridges that rotate with the knob
    let n = (r * 1.15) as i32 + 8;
    for i in 0..n {
        let ang = a + i as f32 * TAU / n as f32;
        let (s, co) = (ang.sin(), -ang.cos());
        c.line(cx + s * (r - 3.2), cy + co * (r - 3.2), cx + s * (r - 0.6), cy + co * (r - 0.6), 1.3, if i % 2 == 0 { mix(GRAPHITE_HI, WHITE, 0.28) } else { 0x0C0E13 });
    }
    // cap
    let rc = r * 0.68;
    c.circle(cx, cy, rc + 1.0, 0x07080B);
    c.circle(cx, cy, rc, mix(GRAPHITE_HI, BLACK, 0.1));
    c.circle_a(cx - rc * 0.18, cy - rc * 0.22, rc * 0.78, WHITE, 0.08);
    c.circle_a(cx - rc * 0.32, cy - rc * 0.38, rc * 0.34, WHITE, 0.10);
    // pointer, lit
    let (s, co) = (a.sin(), -a.cos());
    c.line(cx + s * rc * 0.22, cy + co * rc * 0.22, cx + s * (rc - 1.0), cy + co * (rc - 1.0), 3.0, 0x07080B);
    c.line(cx + s * rc * 0.24, cy + co * rc * 0.24, cx + s * (rc - 1.6), cy + co * (rc - 1.6), 1.8, if focused { WHITE } else { col });
}

fn zone_col(z: Zone) -> u32 {
    match z {
        Zone::Green => ZONE_GREEN,
        Zone::Amber => ZONE_AMBER,
        Zone::Red => ZONE_RED,
    }
}
/// Colour of a meter position.
pub fn zone_color(pos: f32) -> u32 {
    zone_col(zone_of(pos))
}

/// A vertical segmented meter in a recessed slot: green, amber and red zones, a bar and a held peak tick.
pub fn meter_v(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, m: &PeakHold) {
    recess(c, x - 2, y - 2, w + 4, h + 4, 3.0);
    let n = (h / 4).max(1);
    for i in 0..n {
        let pos = (i as f32 + 0.5) / n as f32;
        let zc = zone_color(pos);
        let ys = y + h - (i + 1) * 4 + 1;
        c.rect(x, ys, w, 3, if pos <= m.level { zc } else { mix(zc, GLASS0, 0.86) });
    }
    if m.peak > 0.01 {
        let i = ((m.peak * n as f32) as i32).min(n - 1);
        let ys = y + h - (i + 1) * 4 + 1;
        c.rect(x, ys, w, 3, mix(zone_color(m.peak), WHITE, 0.55));
    }
}
/// The same, laid on its side.
pub fn meter_h(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, m: &PeakHold) {
    recess(c, x - 2, y - 2, w + 4, h + 4, 3.0);
    let n = (w / 4).max(1);
    for i in 0..n {
        let pos = (i as f32 + 0.5) / n as f32;
        let zc = zone_color(pos);
        c.rect(x + i * 4, y, 3, h, if pos <= m.level { zc } else { mix(zc, GLASS0, 0.86) });
    }
    if m.peak > 0.01 {
        let i = ((m.peak * n as f32) as i32).min(n - 1);
        c.rect(x + i * 4, y, 3, h, mix(zone_color(m.peak), WHITE, 0.55));
    }
}
/// A horizontal bar in a recessed slot filled in one colour (for gain reduction): `frac` 0..1, an optional held tick.
pub fn bar_h(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, frac: f32, hold: f32, col: u32) {
    recess(c, x - 2, y - 2, w + 4, h + 4, 3.0);
    let n = (w / 4).max(1);
    for i in 0..n {
        let pos = (i as f32 + 0.5) / n as f32;
        c.rect(x + i * 4, y, 3, h, if pos <= frac { col } else { mix(col, GLASS0, 0.86) });
    }
    if hold > 0.02 {
        let i = ((hold * n as f32) as i32).min(n - 1);
        c.rect(x + i * 4, y, 3, h, mix(col, WHITE, 0.55));
    }
}

/// A fader cap: a metal block with grip ridges and a lit centre line.
pub fn fader_cap(c: &mut Canvas, x: i32, cy: i32, w: i32, col: u32) {
    let (h, y) = (26, cy - 13);
    c.rrect_a(x, y + 3, w, h, 4.0, BLACK, 0.6);
    c.rrect(x, y, w, h, 4.0, 0x07080B);
    c.gradient(x + 1, y + 1, w - 2, h - 2, 3.0, mix(0x6A7283, WHITE, 0.1), mix(0x232733, BLACK, 0.2));
    for i in 0..5 {
        let ry = y + 4 + i * 4;
        if (ry - cy).abs() > 2 {
            c.rect_a(x + 4, ry, w - 8, 1, BLACK, 0.55);
            c.rect_a(x + 4, ry + 1, w - 8, 1, WHITE, 0.12);
        }
    }
    c.rect(x + 3, cy - 1, w - 6, 2, col);
    c.rect_a(x + 3, cy - 2, w - 6, 4, col, 0.25);
    c.rect_a(x + 4, y + 1, w - 8, 1, WHITE, 0.4);
}

/// Dim a colour toward the chassis, for things that are present but not lit.
pub fn dim(col: u32, t: f32) -> u32 {
    mix(col, GLASS0, t)
}
