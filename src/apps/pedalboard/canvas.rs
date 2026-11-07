//! A small anti-aliased RGBA canvas for the pedalboard's own picture: filled and stroked shapes from signed
//! distance fields, arcs, gradients, and text from the bundled Spleen bitmap fonts (drawn through embedded-graphics
//! into a mask, so the glyphs are exactly the ones the rest of the device uses), optionally scaled up in whole steps.

use crate::spleen_fonts::*;
use embedded_graphics::mono_font::{MonoFont, MonoTextStyle};
use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;
use embedded_graphics::text::{Baseline, Text};
use embedded_graphics::Pixel;

pub const W: usize = 800;
pub const H: usize = 480;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fnt {
    S,
    M,
    L,
    XL,
}
impl Fnt {
    fn font(self) -> &'static MonoFont<'static> {
        match self {
            Fnt::S => &SPLEEN_6X12,
            Fnt::M => &SPLEEN_8X16,
            Fnt::L => &SPLEEN_12X24,
            Fnt::XL => &SPLEEN_16X32,
        }
    }
    pub fn cw(self) -> i32 {
        self.font().character_size.width as i32
    }
    pub fn ch(self) -> i32 {
        self.font().character_size.height as i32
    }
}
/// Width of `s` in pixels at font `f` and integer scale `k`.
pub fn text_w(s: &str, f: Fnt, k: i32) -> i32 {
    s.chars().count() as i32 * f.cw() * k
}

struct Mask {
    w: i32,
    h: i32,
    on: Vec<bool>,
}
impl OriginDimensions for Mask {
    fn size(&self) -> Size {
        Size::new(self.w as u32, self.h as u32)
    }
}
impl DrawTarget for Mask {
    type Color = BinaryColor;
    type Error = core::convert::Infallible;
    fn draw_iter<I: IntoIterator<Item = Pixel<BinaryColor>>>(&mut self, pixels: I) -> Result<(), Self::Error> {
        for Pixel(p, c) in pixels {
            if c == BinaryColor::On && p.x >= 0 && p.y >= 0 && p.x < self.w && p.y < self.h {
                self.on[(p.y * self.w + p.x) as usize] = true;
            }
        }
        Ok(())
    }
}

pub struct Canvas {
    pub px: Vec<u8>,
    pub w: i32,
    pub h: i32,
}

#[inline]
fn lerp8(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t).round().clamp(0.0, 255.0) as u8
}
pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let ch = |s: u32| lerp8(((a >> s) & 255) as u8, ((b >> s) & 255) as u8, t) as u32;
    (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

impl Canvas {
    pub fn new(w: usize, h: usize) -> Canvas {
        Canvas { px: vec![255; w * h * 4], w: w as i32, h: h as i32 }
    }
    pub fn fill(&mut self, c: u32) {
        for p in self.px.chunks_exact_mut(4) {
            p.copy_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, c as u8, 255]);
        }
    }
    #[inline]
    pub fn put(&mut self, x: i32, y: i32, c: u32, a: f32) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h || a <= 0.0 {
            return;
        }
        let i = ((y * self.w + x) * 4) as usize;
        let a = a.min(1.0);
        self.px[i] = lerp8(self.px[i], (c >> 16) as u8, a);
        self.px[i + 1] = lerp8(self.px[i + 1], (c >> 8) as u8, a);
        self.px[i + 2] = lerp8(self.px[i + 2], c as u8, a);
    }
    pub fn get(&self, x: i32, y: i32) -> u32 {
        let x = x.clamp(0, self.w - 1);
        let y = y.clamp(0, self.h - 1);
        let i = ((y * self.w + x) * 4) as usize;
        ((self.px[i] as u32) << 16) | ((self.px[i + 1] as u32) << 8) | self.px[i + 2] as u32
    }
    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: u32) {
        for yy in y.max(0)..(y + h).min(self.h) {
            for xx in x.max(0)..(x + w).min(self.w) {
                self.put(xx, yy, c, 1.0);
            }
        }
    }
    pub fn rect_a(&mut self, x: i32, y: i32, w: i32, h: i32, c: u32, a: f32) {
        for yy in y.max(0)..(y + h).min(self.h) {
            for xx in x.max(0)..(x + w).min(self.w) {
                self.put(xx, yy, c, a);
            }
        }
    }
    /// A vertical gradient from `c0` at the top to `c1` at the bottom, clipped to a rounded rect of radius `r`.
    pub fn gradient(&mut self, x: i32, y: i32, w: i32, h: i32, r: f32, c0: u32, c1: u32) {
        let (cx, cy) = (x as f32 + w as f32 / 2.0, y as f32 + h as f32 / 2.0);
        for yy in y.max(0)..(y + h).min(self.h) {
            let col = mix(c0, c1, (yy - y) as f32 / h.max(1) as f32);
            for xx in x.max(0)..(x + w).min(self.w) {
                let d = sd_rrect(xx as f32 + 0.5 - cx, yy as f32 + 0.5 - cy, w as f32 / 2.0, h as f32 / 2.0, r);
                self.put(xx, yy, col, (0.5 - d).clamp(0.0, 1.0));
            }
        }
    }
    pub fn rrect(&mut self, x: i32, y: i32, w: i32, h: i32, r: f32, c: u32) {
        self.rrect_a(x, y, w, h, r, c, 1.0);
    }
    pub fn rrect_a(&mut self, x: i32, y: i32, w: i32, h: i32, r: f32, c: u32, alpha: f32) {
        let (cx, cy) = (x as f32 + w as f32 / 2.0, y as f32 + h as f32 / 2.0);
        for yy in (y - 1).max(0)..(y + h + 1).min(self.h) {
            for xx in (x - 1).max(0)..(x + w + 1).min(self.w) {
                let d = sd_rrect(xx as f32 + 0.5 - cx, yy as f32 + 0.5 - cy, w as f32 / 2.0, h as f32 / 2.0, r);
                self.put(xx, yy, c, (0.5 - d).clamp(0.0, 1.0) * alpha);
            }
        }
    }
    pub fn rrect_line(&mut self, x: i32, y: i32, w: i32, h: i32, r: f32, t: f32, c: u32) {
        let (cx, cy) = (x as f32 + w as f32 / 2.0, y as f32 + h as f32 / 2.0);
        for yy in (y - 1).max(0)..(y + h + 1).min(self.h) {
            for xx in (x - 1).max(0)..(x + w + 1).min(self.w) {
                let d = sd_rrect(xx as f32 + 0.5 - cx, yy as f32 + 0.5 - cy, w as f32 / 2.0, h as f32 / 2.0, r);
                self.put(xx, yy, c, (0.5 - (d.abs() - t / 2.0)).clamp(0.0, 1.0));
            }
        }
    }
    pub fn circle(&mut self, cx: f32, cy: f32, r: f32, c: u32) {
        self.circle_a(cx, cy, r, c, 1.0);
    }
    pub fn circle_a(&mut self, cx: f32, cy: f32, r: f32, c: u32, alpha: f32) {
        for yy in ((cy - r - 1.0) as i32).max(0)..((cy + r + 2.0) as i32).min(self.h) {
            for xx in ((cx - r - 1.0) as i32).max(0)..((cx + r + 2.0) as i32).min(self.w) {
                let d = ((xx as f32 + 0.5 - cx).powi(2) + (yy as f32 + 0.5 - cy).powi(2)).sqrt() - r;
                self.put(xx, yy, c, (0.5 - d).clamp(0.0, 1.0) * alpha);
            }
        }
    }
    pub fn ring(&mut self, cx: f32, cy: f32, r: f32, t: f32, c: u32) {
        for yy in ((cy - r - t - 1.0) as i32).max(0)..((cy + r + t + 2.0) as i32).min(self.h) {
            for xx in ((cx - r - t - 1.0) as i32).max(0)..((cx + r + t + 2.0) as i32).min(self.w) {
                let d = ((xx as f32 + 0.5 - cx).powi(2) + (yy as f32 + 0.5 - cy).powi(2)).sqrt() - r;
                self.put(xx, yy, c, (0.5 - (d.abs() - t / 2.0)).clamp(0.0, 1.0));
            }
        }
    }
    pub fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, t: f32, c: u32) {
        let (dx, dy) = (x1 - x0, y1 - y0);
        let l2 = (dx * dx + dy * dy).max(1e-6);
        let pad = t + 2.0;
        for yy in ((y0.min(y1) - pad) as i32).max(0)..((y0.max(y1) + pad) as i32).min(self.h) {
            for xx in ((x0.min(x1) - pad) as i32).max(0)..((x0.max(x1) + pad) as i32).min(self.w) {
                let (px, py) = (xx as f32 + 0.5 - x0, yy as f32 + 0.5 - y0);
                let u = ((px * dx + py * dy) / l2).clamp(0.0, 1.0);
                let d = ((px - u * dx).powi(2) + (py - u * dy).powi(2)).sqrt() - t / 2.0;
                self.put(xx, yy, c, (0.5 - d).clamp(0.0, 1.0));
            }
        }
    }
    /// An arc of a ring, angles in radians measured clockwise from straight up, from `a0` to `a1` (a1 > a0).
    pub fn arc(&mut self, cx: f32, cy: f32, r: f32, t: f32, a0: f32, a1: f32, c: u32) {
        let pad = r + t + 2.0;
        for yy in ((cy - pad) as i32).max(0)..((cy + pad) as i32).min(self.h) {
            for xx in ((cx - pad) as i32).max(0)..((cx + pad) as i32).min(self.w) {
                let (px, py) = (xx as f32 + 0.5 - cx, yy as f32 + 0.5 - cy);
                let rr = (px * px + py * py).sqrt();
                let d = (rr - r).abs() - t / 2.0;
                if d > 1.0 {
                    continue;
                }
                let mut a = px.atan2(-py);
                if a < a0 - 0.0001 {
                    a += std::f32::consts::TAU;
                }
                // soften the two ends by the angular distance in pixels
                let end = ((a1 - a).min(a - a0) * rr.max(1.0)).clamp(-1.0, 1.0) * 0.5 + 0.5;
                if a > a1 + 0.2 {
                    continue;
                }
                self.put(xx, yy, c, (0.5 - d).clamp(0.0, 1.0) * end.clamp(0.0, 1.0));
            }
        }
    }
    /// Text with its top-left at (x, y); `align`: -1 left, 0 centre, 1 right of x. `k` scales the glyphs by whole steps.
    pub fn text(&mut self, s: &str, x: i32, y: i32, f: Fnt, k: i32, c: u32, align: i8) {
        if s.is_empty() {
            return;
        }
        let font = f.font();
        let n = s.chars().count() as i32;
        let (mw, mh) = (n * font.character_size.width as i32, font.character_size.height as i32);
        let mut m = Mask { w: mw, h: mh, on: vec![false; (mw * mh) as usize] };
        let style = MonoTextStyle::new(font, BinaryColor::On);
        let _ = Text::with_baseline(s, Point::zero(), style, Baseline::Top).draw(&mut m);
        let x0 = match align {
            0 => x - mw * k / 2,
            a if a > 0 => x - mw * k,
            _ => x,
        };
        for yy in 0..mh {
            for xx in 0..mw {
                if m.on[(yy * mw + xx) as usize] {
                    for dy in 0..k {
                        for dx in 0..k {
                            self.put(x0 + xx * k + dx, y + yy * k + dy, c, 1.0);
                        }
                    }
                }
            }
        }
    }
    /// Text with a dark halo so it stays legible over a busy picture.
    pub fn text_halo(&mut self, s: &str, x: i32, y: i32, f: Fnt, k: i32, c: u32, halo: u32, align: i8) {
        for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            self.text(s, x + dx, y + dy, f, k, halo, align);
        }
        self.text(s, x, y, f, k, c, align);
    }
}

/// Signed distance to a rounded rect with half sizes (hw, hh) and corner radius r, centred on the origin.
pub fn sd_rrect(px: f32, py: f32, hw: f32, hh: f32, r: f32) -> f32 {
    let r = r.min(hw).min(hh);
    let qx = px.abs() - hw + r;
    let qy = py.abs() - hh + r;
    (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_cover_the_pixels_they_should_and_not_the_rest() {
        let mut c = Canvas::new(64, 64);
        c.fill(0x000000);
        c.circle(32.0, 32.0, 10.3, 0xFFFFFF);
        assert_eq!(c.get(32, 32), 0xFFFFFF);
        assert_eq!(c.get(32, 50), 0x000000);
        let edge = c.get(42, 32) & 255;
        assert!(edge > 0 && edge < 255, "the rim is anti-aliased ({edge})");
        c.fill(0);
        c.rrect(8, 8, 20, 20, 6.0, 0xFF0000);
        assert_eq!(c.get(18, 18), 0xFF0000);
        assert_eq!(c.get(8, 8), 0, "the corner is rounded off");
    }

    #[test]
    fn text_lands_where_it_is_asked_and_scales() {
        let mut c = Canvas::new(200, 80);
        c.fill(0);
        c.text("HI", 10, 10, Fnt::M, 1, 0xFFFFFF, -1);
        let lit1 = c.px.chunks(4).filter(|p| p[0] > 0).count();
        assert!(lit1 > 20);
        c.fill(0);
        c.text("HI", 10, 10, Fnt::M, 2, 0xFFFFFF, -1);
        let lit2 = c.px.chunks(4).filter(|p| p[0] > 0).count();
        assert_eq!(lit2, lit1 * 4);
        c.fill(0);
        c.text("HI", 100, 10, Fnt::M, 1, 0xFFFFFF, 0);
        let xs: Vec<i32> = (0..200).filter(|x| (0..80).any(|y| c.get(*x, y as i32) != 0)).collect();
        let mid = (xs[0] + xs[xs.len() - 1]) as f32 / 2.0;
        assert!((mid - 100.0).abs() < 5.0, "centred on x ({mid})");
    }

    #[test]
    fn an_arc_stops_where_it_ends() {
        let mut c = Canvas::new(80, 80);
        c.fill(0);
        c.arc(40.0, 40.0, 25.0, 4.0, 0.0, std::f32::consts::PI, 0xFFFFFF);
        assert!(c.get(65, 40) > 0x808080, "right side (90 deg) is lit");
        assert_eq!(c.get(15, 40), 0, "left side (270 deg) is not");
    }
}
