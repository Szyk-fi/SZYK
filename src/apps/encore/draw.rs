//! Encore's type and its few shapes.
//!
//! The app pictures are drawn on a plain RGBA canvas that has no font engine (its own text is the Spleen bitmaps), so
//! the Barlow faces Encore uses are baked into small coverage atlases by `tools/gen_encore_type.py` from the fonts
//! in `assets/fonts/` and included here. Three sizes only: 14, 24 and 46 px; nothing is smaller than 14.
//!
//! The shapes are the ones the look needs and the canvas does not have: a ring of stepped segments, a thin arc with
//! round ends, and a stack of flat translucent discs (the only glow there is: no gradients, no shadows, no blur).

use crate::apps::pedalboard::canvas::Canvas;
use std::f32::consts::TAU;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Face {
    /// Barlow 400, 14 px: captions.
    R14,
    /// Barlow 500, 14 px: labels and values.
    M14,
    /// Barlow 600, 14 px: the notes on the pads.
    S14,
    /// Barlow Condensed 600, 14 px: the lane names in the small rings.
    C14,
    /// Barlow Condensed 600, 24 px: the wordmark, numerals and the mode name.
    C24,
    /// Barlow Condensed 600, 46 px: the name of the lane in your hands.
    C46,
}

impl Face {
    fn blob(self) -> &'static [u8] {
        match self {
            Face::R14 => include_bytes!("type/barlow-regular-14.bin"),
            Face::M14 => include_bytes!("type/barlow-medium-14.bin"),
            Face::S14 => include_bytes!("type/barlow-semibold-14.bin"),
            Face::C14 => include_bytes!("type/barlow-condensed-semibold-14.bin"),
            Face::C24 => include_bytes!("type/barlow-condensed-semibold-24.bin"),
            Face::C46 => include_bytes!("type/barlow-condensed-semibold-46.bin"),
        }
    }
    /// The size in pixels.
    pub fn px(self) -> i32 {
        self.blob()[4] as i32
    }
}

struct Glyph {
    adv: f32,
    left: i32,
    top: i32,
    w: i32,
    h: i32,
    cov: &'static [u8],
}

fn glyph(face: Face, ch: char) -> Glyph {
    let b = face.blob();
    let n = b[5] as usize;
    let i = match ch {
        ' '..='~' => ch as usize - 32,
        '\u{b7}' => 95,
        _ => '?' as usize - 32,
    }
    .min(n - 1);
    let r = &b[6 + i * 12..6 + i * 12 + 12];
    let (w, h) = (r[6] as usize, r[7] as usize);
    let off = 6 + n * 12 + u32::from_le_bytes([r[8], r[9], r[10], r[11]]) as usize;
    Glyph { adv: u16::from_le_bytes([r[0], r[1]]) as f32 / 16.0, left: i16::from_le_bytes([r[2], r[3]]) as i32, top: i16::from_le_bytes([r[4], r[5]]) as i32, w: w as i32, h: h as i32, cov: &b[off..off + w * h] }
}

/// The width of `s` in pixels with `track` pixels between the letters.
pub fn width(s: &str, face: Face, track: f32) -> i32 {
    let n = s.chars().count();
    if n == 0 {
        return 0;
    }
    (s.chars().map(|ch| glyph(face, ch).adv).sum::<f32>() + track * (n - 1) as f32).ceil() as i32
}

/// `s` cut to the characters that fit in `max` pixels.
pub fn clip(s: &str, face: Face, track: f32, max: i32) -> String {
    let mut out = String::new();
    let mut w = 0.0;
    for ch in s.chars() {
        w += glyph(face, ch).adv;
        if w > max as f32 {
            break;
        }
        w += track;
        out.push(ch);
    }
    out.trim_end().to_string()
}

/// Text with its baseline at `y`; `align`: -1 left, 0 centre, 1 right of `x`. Returns the width drawn.
pub fn text(c: &mut Canvas, s: &str, x: i32, y: i32, face: Face, rgb: u32, align: i8, track: f32) -> i32 {
    let w = width(s, face, track);
    let mut pen = match align {
        0 => x as f32 - w as f32 / 2.0,
        a if a > 0 => (x - w) as f32,
        _ => x as f32,
    };
    for ch in s.chars() {
        let g = glyph(face, ch);
        let (gx, gy) = (pen.round() as i32 + g.left, y - g.top);
        for row in 0..g.h {
            for col in 0..g.w {
                let a = g.cov[(row * g.w + col) as usize];
                if a != 0 {
                    c.put(gx + col, gy + row, rgb, a as f32 / 255.0);
                }
            }
        }
        pen += g.adv + track;
    }
    w
}

/// A ring of `lit.len()` stepped segments, the first starting at the top, clockwise. A lit step (its value is its
/// opacity) is `w` thick in `rgb`; the others are thin and dark. Under them runs a one-pixel circle.
pub fn steps(c: &mut Canvas, cx: f32, cy: f32, r: f32, w: f32, lit: &[f32], rgb: u32, gap: f32) {
    let n = lit.len().max(1);
    let pad = r + w / 2.0 + 1.0;
    let (lo, hi) = ((r - w / 2.0 - 1.0).max(0.0).powi(2), pad * pad);
    for yy in ((cy - pad) as i32).max(0)..((cy + pad) as i32 + 1).min(c.h) {
        for xx in ((cx - pad) as i32).max(0)..((cx + pad) as i32 + 1).min(c.w) {
            let (px, py) = (xx as f32 + 0.5 - cx, yy as f32 + 0.5 - cy);
            let d2 = px * px + py * py;
            if d2 < lo || d2 > hi {
                continue;
            }
            let rr = d2.sqrt();
            let off = (rr - r).abs();
            c.put(xx, yy, 0x242424, (1.0 - off).clamp(0.0, 1.0));
            let f = px.atan2(-py).rem_euclid(TAU) / TAU * n as f32;
            let i = (f as usize).min(n - 1);
            let fr = f - i as f32;
            let along = fr.min(1.0 - fr) * (TAU * rr / n as f32) - gap / 2.0;
            let (hw, col, a) = if lit[i] > 0.0 { (w / 2.0, rgb, lit[i]) } else { (w * 0.175, 0x2C2C2C, 1.0) };
            c.put(xx, yy, col, (along + 0.5).clamp(0.0, 1.0) * (hw - off + 0.5).clamp(0.0, 1.0) * a);
        }
    }
}

/// A thin arc with round ends from angle `a0` to `a1` (radians, 0 = up, clockwise, `a1` > `a0`), `w` thick.
pub fn arc(c: &mut Canvas, cx: f32, cy: f32, r: f32, w: f32, a0: f32, a1: f32, rgb: u32, alpha: f32) {
    let at = |a: f32| (cx + r * a.sin(), cy - r * a.cos());
    let (e0, e1) = (at(a0), at(a1));
    let (mut x0, mut x1, mut y0, mut y1) = (e0.0.min(e1.0), e0.0.max(e1.0), e0.1.min(e1.1), e0.1.max(e1.1));
    let n = (((a1 - a0) / 0.1).ceil() as i32).max(1);
    for k in 1..n {
        let p = at(a0 + (a1 - a0) * k as f32 / n as f32);
        (x0, x1, y0, y1) = (x0.min(p.0), x1.max(p.0), y0.min(p.1), y1.max(p.1));
    }
    let pad = w / 2.0 + 2.0;
    for yy in ((y0 - pad) as i32).max(0)..((y1 + pad) as i32 + 1).min(c.h) {
        for xx in ((x0 - pad) as i32).max(0)..((x1 + pad) as i32 + 1).min(c.w) {
            let (px, py) = (xx as f32 + 0.5, yy as f32 + 0.5);
            let rel = ((px - cx).atan2(cy - py) - a0).rem_euclid(TAU);
            let d = if rel <= a1 - a0 {
                (((px - cx).powi(2) + (py - cy).powi(2)).sqrt() - r).abs()
            } else {
                ((px - e0.0).powi(2) + (py - e0.1).powi(2)).min((px - e1.0).powi(2) + (py - e1.1).powi(2)).sqrt()
            };
            c.put(xx, yy, rgb, (w / 2.0 - d + 0.5).clamp(0.0, 1.0) * alpha);
        }
    }
}

/// The glow: flat translucent discs (radius, opacity) on top of each other, with the middle (`inner`) left black.
pub fn halo(c: &mut Canvas, cx: f32, cy: f32, discs: &[(f32, f32)], inner: f32, rgb: u32) {
    let pad = discs.iter().fold(0.0f32, |m, d| m.max(d.0));
    for yy in ((cy - pad) as i32).max(0)..((cy + pad) as i32 + 1).min(c.h) {
        for xx in ((cx - pad) as i32).max(0)..((cx + pad) as i32 + 1).min(c.w) {
            let d2 = (xx as f32 + 0.5 - cx).powi(2) + (yy as f32 + 0.5 - cy).powi(2);
            if d2 < inner * inner {
                continue;
            }
            for (r, a) in discs {
                if d2 <= r * r {
                    c.put(xx, yy, rgb, *a);
                }
            }
        }
    }
}

/// A chevron pointing left (`dir` < 0) or right, 8 px deep and 16 px tall, its point at (`x`, `y`).
pub fn chevron(c: &mut Canvas, x: f32, y: f32, dir: f32, rgb: u32) {
    c.line(x - 8.0 * dir, y - 8.0, x, y, 1.5, rgb);
    c.line(x, y, x - 8.0 * dir, y + 8.0, 1.5, rgb);
}

/// A small arrow, 10 px long, pointing up (`up`) or right, its middle at (`x`, `y`).
pub fn arrow(c: &mut Canvas, x: f32, y: f32, up: bool, rgb: u32) {
    if up {
        c.line(x, y + 5.0, x, y - 5.0, 1.2, rgb);
        c.line(x - 3.5, y - 1.5, x, y - 5.0, 1.2, rgb);
        c.line(x + 3.5, y - 1.5, x, y - 5.0, 1.2, rgb);
    } else {
        c.line(x - 5.0, y, x + 5.0, y, 1.2, rgb);
        c.line(x + 1.5, y - 3.5, x + 5.0, y, 1.2, rgb);
        c.line(x + 1.5, y + 3.5, x + 5.0, y, 1.2, rgb);
    }
}
