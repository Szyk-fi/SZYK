//! The look of COLOSSUS: a big seventies flagship drawn from scratch on the software canvas. Dark anodised chassis with a
//! faint brushed grain, walnut cheeks, brass (layer I) and silver (layer II) section plates with engraved legends, deep
//! recessed glass, cream-capped faders and knurled knobs. One lit colour (amber) marks whatever is on or focused.

use crate::apps::pedalboard::canvas::*;
use std::f32::consts::{PI, TAU};

pub const BLACK: u32 = 0x000000;
pub const WHITE: u32 = 0xFFFFFF;
pub const CHASSIS0: u32 = 0x1D1812;
pub const CHASSIS1: u32 = 0x0C0907;
pub const BRASS: u32 = 0xC8A258;
pub const BRASS_HI: u32 = 0xE8CD8C;
pub const BRASS_LO: u32 = 0x8C6D33;
pub const SILVER: u32 = 0xB4B8BD;
pub const SILVER_HI: u32 = 0xDADDE1;
pub const SILVER_LO: u32 = 0x777C82;
pub const WALNUT0: u32 = 0x5A3219;
pub const WALNUT1: u32 = 0x2B170B;
/// cream legend on dark
pub const INK: u32 = 0xF2E8CF;
/// secondary legend on dark
pub const DIM: u32 = 0xB9AC90;
/// engraved legend on a plate
pub const CUT: u32 = 0x21180A;
pub const GLASS0: u32 = 0x070605;
pub const GLASS1: u32 = 0x17120D;
/// the one lit colour
pub const AMBER: u32 = 0xFFB02E;
pub const AMBER_DK: u32 = 0x6E4D14;
pub const CAP: u32 = 0xEDE3CA;
pub const KEY_DARK: u32 = 0x2A241C;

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

/// The chassis: warm near-black with a horizontal grain, lit from the top left.
pub fn chassis(c: &mut Canvas) {
    let (w, h) = (c.w, c.h);
    for y in 0..h {
        let t = y as f32 / h as f32;
        let base = mix(CHASSIS0, CHASSIS1, t);
        let row = noise(y as u32 * 977) * 2.5;
        for x in 0..w {
            let lit = (1.0 - (x as f32 / w as f32) * 0.5 - t * 0.6).max(0.0) * 5.0;
            let g = row + noise(((y as u32) << 12) ^ (x as u32 / 3)) * 1.4 + lit;
            let i = ((y * w + x) * 4) as usize;
            c.px[i] = (((base >> 16) & 255) as f32 + g).clamp(0.0, 255.0) as u8;
            c.px[i + 1] = (((base >> 8) & 255) as f32 + g * 0.9).clamp(0.0, 255.0) as u8;
            c.px[i + 2] = ((base & 255) as f32 + g * 0.8).clamp(0.0, 255.0) as u8;
            c.px[i + 3] = 255;
        }
    }
}

/// A walnut cheek: vertical grain with a few darker figured streaks, a lit left edge and a bevel.
pub fn walnut(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32) {
    for xx in x..x + w {
        let fx = xx as f32;
        for yy in y..y + h {
            let fy = yy as f32;
            let wave = (fx * 0.9 + (fy * 0.021).sin() * 3.2 + noise(xx as u32 * 31) * 1.5).sin();
            let streak = (noise((xx as u32) * 7 + 3) * 0.5 + 0.5).powi(3);
            let t = (0.5 + 0.35 * wave + 0.25 * streak + noise(((yy as u32) << 10) ^ xx as u32) * 0.05).clamp(0.0, 1.0);
            c.put(xx, yy, mix(WALNUT1, WALNUT0, t), 1.0);
        }
    }
    c.rect_a(x, y, 1, h, WHITE, 0.18);
    c.rect_a(x + w - 1, y, 1, h, BLACK, 0.5);
}

/// A raised metal plate: soft shadow, a body with brushed horizontal lines and a lit top edge. `hi`/`lo` are the light
/// and dark ends of its vertical tone.
pub fn plate(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, rad: f32, hi: u32, lo: u32) {
    c.rrect_a(x, y + 3, w, h, rad + 1.0, BLACK, 0.34);
    c.rrect_a(x - 1, y + 1, w + 2, h + 2, rad + 1.0, BLACK, 0.4);
    c.rrect(x, y, w, h, rad, mix(lo, BLACK, 0.55));
    c.gradient(x + 1, y + 1, w - 2, h - 2, (rad - 1.0).max(1.0), hi, lo);
    let r = rad as i32;
    for yy in (y + 2)..(y + h - 2) {
        let g = noise(yy as u32 * 131 + 7);
        c.rect_a(x + r.min(5), yy, w - 2 * r.min(5), 1, if g > 0.0 { WHITE } else { BLACK }, g.abs() * 0.05);
    }
    c.rect_a(x + r, y + 1, w - 2 * r, 1, WHITE, 0.32);
    c.rect_a(x + r, y + h - 2, w - 2 * r, 1, BLACK, 0.4);
}

/// A recessed glass window: a bevel with a lit lower lip, dark glass with a gentle gradient and a shadow at the top.
pub fn recess(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, rad: f32) {
    c.rrect(x, y + 1, w, h, rad, mix(BRASS_LO, WHITE, 0.12));
    c.rrect(x, y, w, h, rad, 0x030303);
    c.gradient(x + 1, y + 1, w - 2, h - 2, (rad - 1.0).max(1.0), GLASS0, GLASS1);
    c.rect_a(x + 2, y + 1, w - 4, 1, BLACK, 0.85);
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

/// Engraved legend on a plate: tracked caps in the cutting colour with a light lip one pixel below.
pub fn engrave(c: &mut Canvas, s: &str, x: i32, y: i32, f: Fnt, ink: u32, lip: u32, align: i8) {
    text_t(c, s, x, y + 1, f, lip, align, 1);
    text_t(c, s, x, y, f, ink, align, 1);
}

/// A lamp: a glow when lit, a dark lens when not.
pub fn lamp(c: &mut Canvas, cx: f32, cy: f32, r: f32, on: bool) {
    c.circle(cx, cy, r + 1.5, 0x050403);
    if on {
        c.circle_a(cx, cy, r + 5.0, AMBER, 0.14);
        c.circle_a(cx, cy, r + 2.5, AMBER, 0.24);
        c.circle(cx, cy, r, AMBER);
        c.circle_a(cx - r * 0.3, cy - r * 0.3, r * 0.45, WHITE, 0.6);
    } else {
        c.circle(cx, cy, r, mix(AMBER, GLASS0, 0.86));
        c.circle_a(cx - r * 0.3, cy - r * 0.3, r * 0.4, WHITE, 0.10);
    }
}

/// A recessed LCD window with amber characters.
pub fn lcd(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, text: &str) {
    recess(c, x, y, w, h, 3.0);
    let n = text.chars().count() as i32;
    let f = if n * Fnt::M.cw() + 8 <= w && h >= 20 { Fnt::M } else { Fnt::S };
    c.text(text, x + w / 2, y + (h - f.ch()) / 2 + 1, f, 1, AMBER, 0);
}

/// A key (button): raised graphite with cream legend; lit it is a filled amber lens with a dark legend.
pub fn key(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, on: bool, label: &str, f: Fnt) {
    c.rrect_a(x, y + 2, w, h, 5.0, BLACK, 0.5);
    if on {
        c.rrect(x, y, w, h, 5.0, mix(AMBER, BLACK, 0.55));
        c.gradient(x + 1, y + 1, w - 2, h - 2, 4.0, mix(AMBER, WHITE, 0.18), mix(AMBER, BLACK, 0.22));
        c.rect_a(x + 4, y + 2, w - 8, 1, WHITE, 0.5);
        c.rrect_a(x - 2, y - 2, w + 4, h + 4, 7.0, AMBER, 0.10);
        text_t(c, label, x + w / 2, y + (h - f.ch()) / 2, f, CUT, 0, 1);
    } else {
        c.rrect(x, y, w, h, 5.0, 0x070605);
        c.gradient(x + 1, y + 1, w - 2, h - 2, 4.0, mix(KEY_DARK, WHITE, 0.07), mix(KEY_DARK, BLACK, 0.25));
        c.rect_a(x + 4, y + 2, w - 8, 1, WHITE, 0.16);
        text_t(c, label, x + w / 2, y + (h - f.ch()) / 2, f, INK, 0, 1);
    }
}

/// A knob from above: lit scale, knurled skirt that turns with the value, brass cap and a pointer.
pub fn knob(c: &mut Canvas, cx: f32, cy: f32, r: f32, norm: f32, focused: bool) {
    let (a0, a1) = (-0.75 * PI, 0.75 * PI);
    let a = a0 + (a1 - a0) * norm;
    let rt = r + 5.0;
    c.arc(cx, cy, rt + 1.5, 2.0, a0, a1, 0x050403);
    for i in 0..=10 {
        let t = i as f32 / 10.0;
        let ang = a0 + (a1 - a0) * t;
        let (s, co) = (ang.sin(), -ang.cos());
        let len = if i % 5 == 0 { 3.8 } else { 2.2 };
        c.line(cx + s * (rt - 0.5), cy + co * (rt - 0.5), cx + s * (rt + len), cy + co * (rt + len), 1.4, if t <= norm + 0.001 { AMBER } else { 0x4A4132 });
    }
    if norm > 0.01 {
        c.arc(cx, cy, rt + 1.5, 2.2, a0, a, AMBER);
    }
    c.circle_a(cx + 1.0, cy + 3.0, r + 2.0, BLACK, 0.6);
    c.circle(cx, cy, r + 0.5, 0x040302);
    c.circle(cx, cy, r, mix(KEY_DARK, BLACK, 0.2));
    let n = (r * 1.15) as i32 + 8;
    for i in 0..n {
        let ang = a + i as f32 * TAU / n as f32;
        let (s, co) = (ang.sin(), -ang.cos());
        c.line(cx + s * (r - 3.2), cy + co * (r - 3.2), cx + s * (r - 0.6), cy + co * (r - 0.6), 1.3, if i % 2 == 0 { mix(KEY_DARK, WHITE, 0.30) } else { 0x0B0907 });
    }
    let rc = r * 0.68;
    c.circle(cx, cy, rc + 1.0, 0x070504);
    c.circle(cx, cy, rc, mix(BRASS_LO, BRASS, 0.5));
    c.circle_a(cx - rc * 0.18, cy - rc * 0.22, rc * 0.8, WHITE, 0.10);
    c.circle_a(cx - rc * 0.34, cy - rc * 0.4, rc * 0.34, WHITE, 0.16);
    let (s, co) = (a.sin(), -a.cos());
    c.line(cx + s * rc * 0.22, cy + co * rc * 0.22, cx + s * (rc - 1.0), cy + co * (rc - 1.0), 3.2, 0x070504);
    c.line(cx + s * rc * 0.24, cy + co * rc * 0.24, cx + s * (rc - 1.6), cy + co * (rc - 1.6), 1.8, if focused { WHITE } else { AMBER });
}

/// A fader cap: cream, with a dark groove and a lit centre line.
pub fn cap(c: &mut Canvas, cx: i32, cy: i32, w: i32, h: i32, lit: bool) {
    let (x, y) = (cx - w / 2, cy - h / 2);
    c.rrect_a(x + 1, y + 3, w, h, 3.0, BLACK, 0.6);
    c.rrect(x, y, w, h, 3.0, 0x1A140C);
    c.gradient(x + 1, y + 1, w - 2, h - 2, 2.5, mix(CAP, WHITE, 0.3), mix(CAP, 0x6D6451, 0.55));
    c.rect_a(x + 3, y + 2, w - 6, 1, WHITE, 0.6);
    c.rect_a(x + 2, cy - 1, w - 4, 1, 0x2A2114, 0.8);
    c.rect_a(x + 2, cy, w - 4, 2, if lit { AMBER } else { 0x6E6246 }, 1.0);
    c.rect_a(x + 2, cy + 2, w - 4, 1, WHITE, 0.4);
}

/// A segmented level meter, drawn upward from `y + h`; `value` and `hold` are 0..1.
pub fn meter_v(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, value: f32, hold: f32) {
    recess(c, x, y, w, h, 2.0);
    let segs = (h - 6) / 4;
    for s in 0..segs {
        let t = (s as f32 + 0.5) / segs as f32;
        let yy = y + h - 4 - (s + 1) * 4 + 1;
        let on = t <= value;
        let col = if t > 0.86 { 0xFF5A3C } else { AMBER };
        c.rect_a(x + 3, yy, w - 6, 3, if on { col } else { 0x2A2216 }, if on { 1.0 } else { 0.9 });
    }
    if hold > 0.02 {
        let s = ((hold * segs as f32) as i32).min(segs - 1);
        let yy = y + h - 4 - (s + 1) * 4 + 1;
        c.rect_a(x + 3, yy, w - 6, 3, WHITE, 0.85);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engraved_legends_clear_four_and_a_half_to_one_on_their_plates() {
        fn lum(c: u32) -> f64 {
            let f = |s: u32| {
                let v = ((c >> s) & 255) as f64 / 255.0;
                if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * f(16) + 0.7152 * f(8) + 0.0722 * f(0)
        }
        fn ratio(a: u32, b: u32) -> f64 {
            let (x, y) = (lum(a), lum(b));
            (x.max(y) + 0.05) / (x.min(y) + 0.05)
        }
        for (fg, bg, what) in [
            (CUT, BRASS, "cut on brass"),
            (CUT, SILVER, "cut on silver"),
            (INK, CHASSIS0, "cream on chassis"),
            (DIM, CHASSIS0, "dim on chassis"),
            (AMBER, GLASS0, "amber on glass"),
            (INK, KEY_DARK, "cream on key"),
            (CUT, AMBER, "cut on lit key"),
        ] {
            let r = ratio(fg, bg);
            assert!(r >= 4.5, "{what}: {r:.2}:1");
        }
    }
}
