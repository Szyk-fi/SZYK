//! A small anti-aliased RGBA canvas for the pedalboard's own picture: filled and stroked shapes from signed
//! distance fields, arcs, gradients, and text from the bundled Spleen bitmap fonts (drawn through embedded-graphics
//! into a mask, so the glyphs are exactly the ones the rest of the device uses), optionally scaled up in whole steps.

use crate::raster::{self, line_cover, row_span};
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
    /// An anti-aliased line `t` thick with round ends: the coverage of a pixel is its distance to the segment.
    pub fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, t: f32, c: u32) {
        self.line_a(x0, y0, x1, y1, t, c, 1.0);
    }
    /// `line` at an opacity. Only the pixels near the segment are visited, so a long diagonal costs its length, not
    /// its bounding box.
    #[allow(clippy::too_many_arguments)]
    pub fn line_a(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, t: f32, c: u32, alpha: f32) {
        if alpha <= 0.0 || ![x0, y0, x1, y1, t].iter().all(|v| v.is_finite()) {
            return;
        }
        let pad = t * 0.5 + 1.0;
        let ya = ((y0.min(y1) - pad).floor().max(0.0)) as i32;
        let yb = ((y0.max(y1) + pad).ceil().min(self.h as f32)) as i32;
        for yy in ya..yb {
            let Some((xa, xb)) = row_span(x0, y0, x1, y1, yy as f32 + 0.5, pad) else { continue };
            for xx in (xa.floor().max(0.0) as i32)..(xb.ceil().min(self.w as f32) as i32) {
                let cov = line_cover(x0, y0, x1, y1, t, xx as f32 + 0.5, yy as f32 + 0.5);
                if cov > 0.0 {
                    self.put(xx, yy, c, cov * alpha);
                }
            }
        }
    }
    /// A connected line through `pts`, `t` thick, anti-aliased with round joins. Every pixel is blended once with the
    /// largest coverage of any segment, so a translucent line shows no darker dots where its segments meet.
    pub fn polyline(&mut self, pts: &[(f32, f32)], t: f32, c: u32, alpha: f32) {
        if pts.len() < 2 || alpha <= 0.0 || !t.is_finite() || pts.iter().any(|p| !p.0.is_finite() || !p.1.is_finite()) {
            return;
        }
        let pad = t * 0.5 + 1.0;
        let (mut lx, mut ly, mut hx, mut hy) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for p in pts {
            lx = lx.min(p.0);
            hx = hx.max(p.0);
            ly = ly.min(p.1);
            hy = hy.max(p.1);
        }
        let (xa, xb) = (((lx - pad).floor().max(0.0)) as i32, ((hx + pad).ceil().min(self.w as f32)) as i32);
        let (ya, yb) = (((ly - pad).floor().max(0.0)) as i32, ((hy + pad).ceil().min(self.h as f32)) as i32);
        if xb <= xa || yb <= ya {
            return;
        }
        let bw = (xb - xa) as usize;
        let mut cov = vec![0.0f32; bw * (yb - ya) as usize];
        for s in pts.windows(2) {
            let ((x0, y0), (x1, y1)) = (s[0], s[1]);
            let (sa, sb) = (((y0.min(y1) - pad).floor().max(ya as f32)) as i32, ((y0.max(y1) + pad).ceil().min(yb as f32)) as i32);
            for yy in sa..sb {
                let Some((a, b)) = row_span(x0, y0, x1, y1, yy as f32 + 0.5, pad) else { continue };
                for xx in (a.floor().max(xa as f32) as i32)..(b.ceil().min(xb as f32) as i32) {
                    let v = line_cover(x0, y0, x1, y1, t, xx as f32 + 0.5, yy as f32 + 0.5);
                    let i = (yy - ya) as usize * bw + (xx - xa) as usize;
                    if v > cov[i] {
                        cov[i] = v;
                    }
                }
            }
        }
        for yy in ya..yb {
            for xx in xa..xb {
                let v = cov[(yy - ya) as usize * bw + (xx - xa) as usize];
                if v > 0.0 {
                    self.put(xx, yy, c, v * alpha);
                }
            }
        }
    }
    /// A filled polygon with exact area coverage on every edge (a diagonal edge steps through every grey, not four).
    pub fn fill_poly(&mut self, pts: &[(f32, f32)], c: u32, alpha: f32) {
        self.fill_poly_clip(pts, c, alpha, (0, 0, self.w, self.h));
    }
    /// `fill_poly`, drawing only inside `clip` (x, y, w, h).
    pub fn fill_poly_clip(&mut self, pts: &[(f32, f32)], c: u32, alpha: f32, clip: (i32, i32, i32, i32)) {
        if alpha <= 0.0 {
            return;
        }
        let clip = (clip.0.max(0), clip.1.max(0), (clip.0 + clip.2).min(self.w) - clip.0.max(0), (clip.1 + clip.3).min(self.h) - clip.1.max(0));
        let Some(cv) = raster::poly_cover(pts, clip) else { return };
        for row in 0..cv.h {
            for col in 0..cv.w {
                let v = cv.v[row * cv.w + col];
                if v > 0.002 {
                    self.put(cv.x + col as i32, cv.y + row as i32, c, v * alpha);
                }
            }
        }
    }
    /// The area between a curve (points left to right) and the horizontal line `base`, filled with exact coverage.
    pub fn fill_under(&mut self, pts: &[(f32, f32)], base: f32, c: u32, alpha: f32) {
        if pts.len() < 2 {
            return;
        }
        let mut poly = Vec::with_capacity(pts.len() + 2);
        poly.push((pts[0].0, base));
        poly.extend_from_slice(pts);
        poly.push((pts[pts.len() - 1].0, base));
        self.fill_poly(&poly, c, alpha);
    }
    /// A rectangle at fractional coordinates: an edge that cuts a pixel takes that share of the colour.
    pub fn rect_f(&mut self, x: f32, y: f32, w: f32, h: f32, c: u32, alpha: f32) {
        if w <= 0.0 || h <= 0.0 || alpha <= 0.0 || ![x, y, w, h].iter().all(|v| v.is_finite()) {
            return;
        }
        let (x1, y1) = (x + w, y + h);
        for yy in (y.floor().max(0.0) as i32)..(y1.ceil().min(self.h as f32) as i32) {
            let cy = ((yy + 1) as f32).min(y1) - (yy as f32).max(y);
            for xx in (x.floor().max(0.0) as i32)..(x1.ceil().min(self.w as f32) as i32) {
                let cx = ((xx + 1) as f32).min(x1) - (xx as f32).max(x);
                self.put(xx, yy, c, (cx * cy).clamp(0.0, 1.0) * alpha);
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

pub use crate::raster::sd_rrect;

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

    /// How much of the white drawn on black is lit in one pixel (0..1).
    fn lum(c: &Canvas, x: i32, y: i32) -> f32 {
        (c.get(x, y) & 255) as f32 / 255.0
    }
    fn total(c: &Canvas) -> f32 {
        (0..c.h).flat_map(|y| (0..c.w).map(move |x| (x, y))).map(|(x, y)| lum(c, x, y)).sum()
    }
    fn black(w: usize, h: usize) -> Canvas {
        let mut c = Canvas::new(w, h);
        c.fill(0);
        c
    }

    #[test]
    fn a_diagonal_line_steps_through_the_greys_and_a_flat_one_does_not() {
        let mut c = black(60, 60);
        c.line(5.0, 5.0, 55.0, 25.0, 1.5, 0xFFFFFF);
        let mut greys = 0;
        for y in 0..60 {
            for x in 0..60 {
                let v = lum(&c, x, y);
                if v > 0.1 && v < 0.9 {
                    greys += 1;
                }
            }
        }
        assert!(greys > 60, "the edge of a shallow diagonal is made of intermediate pixels ({greys})");
        // every column the line crosses is lit by at least two pixels' worth of grey, never a one-pixel stair
        for x in 10..50 {
            let col: f32 = (0..60).map(|y| lum(&c, x, y)).sum();
            assert!((1.3..2.4).contains(&col), "column {x} carries the line's thickness ({col})");
        }
        // a flat line on a pixel centre is crisp: one full row, nothing beside it
        let mut f = black(40, 20);
        f.line(5.0, 10.5, 35.0, 10.5, 1.0, 0xFFFFFF);
        assert!(lum(&f, 20, 10) > 0.99 && lum(&f, 20, 9) < 0.01 && lum(&f, 20, 11) < 0.01);
    }

    #[test]
    fn a_line_has_the_thickness_it_is_asked_for_and_round_ends() {
        let mut c = black(40, 40);
        c.line(10.0, 20.0, 30.0, 20.0, 3.0, 0xFFFFFF);
        // 3 px thick centred on a pixel edge: two full rows and a half row either side
        assert!(lum(&c, 20, 19) > 0.99 && lum(&c, 20, 20) > 0.99);
        assert!((lum(&c, 20, 18) - 0.5).abs() < 0.05 && (lum(&c, 20, 21) - 0.5).abs() < 0.05, "half rows on the edges");
        assert!(lum(&c, 20, 17) < 0.01 && lum(&c, 20, 22) < 0.01);
        // the end is a cap that reaches t/2 past the end point and is soft at its tip
        assert!(lum(&c, 30, 19) > 0.9, "the cap covers the end point");
        assert!(lum(&c, 31, 19) > 0.1 && lum(&c, 31, 19) < 0.9, "the cap's tip is a grey, not a cut");
        assert!(lum(&c, 33, 19) < 0.01, "and stops");
        // area of the stadium: length * t + pi (t/2)^2
        let want = 20.0 * 3.0 + std::f32::consts::PI * 1.5 * 1.5;
        assert!((total(&c) - want).abs() < want * 0.04, "area {} vs {want}", total(&c));
    }

    #[test]
    fn line_a_matches_a_brute_force_scan_of_the_bounding_box() {
        for (x0, y0, x1, y1, t) in [(3.2, 4.7, 70.1, 45.3, 2.0), (60.0, 5.0, 8.0, 50.0, 1.2), (10.0, 10.0, 10.0, 10.0, 4.0), (5.5, 40.5, 75.5, 41.0, 6.0), (-8.0, -3.0, 40.0, 30.0, 2.5)] {
            let mut fast = black(80, 60);
            fast.line_a(x0, y0, x1, y1, t, 0xFFFFFF, 1.0);
            let mut slow = black(80, 60);
            for yy in 0..60 {
                for xx in 0..80 {
                    let v = line_cover(x0, y0, x1, y1, t, xx as f32 + 0.5, yy as f32 + 0.5);
                    slow.put(xx, yy, 0xFFFFFF, v);
                }
            }
            assert_eq!(fast.px, slow.px, "the per-row scan finds every pixel the full scan does ({x0},{y0})-({x1},{y1})");
        }
    }

    #[test]
    fn drawing_off_the_canvas_or_with_bad_numbers_never_panics_and_is_deterministic() {
        let mut a = black(32, 24);
        let mut b = black(32, 24);
        for c in [&mut a, &mut b] {
            c.line(-50.0, -50.0, 100.0, 80.0, 3.0, 0xFF0000);
            c.line(1e9, 0.0, -1e9, 10.0, 2.0, 0x00FF00);
            c.line(f32::NAN, 1.0, 2.0, 3.0, 2.0, 0xFFFFFF);
            c.line(0.0, 0.0, f32::INFINITY, 3.0, 2.0, 0xFFFFFF);
            c.line_a(5.0, 5.0, 9.0, 9.0, -2.0, 0xFFFFFF, 1.0);
            c.polyline(&[(-10.0, -10.0), (500.0, 12.0), (20.0, 1e7), (f32::NAN, 0.0)], 2.0, 0xFFFFFF, 0.5);
            c.polyline(&[(1.0, 1.0)], 2.0, 0xFFFFFF, 1.0);
            c.polyline(&[], 2.0, 0xFFFFFF, 1.0);
            c.fill_poly(&[(-100.0, -100.0), (200.0, -50.0), (150.0, 300.0)], 0x0000FF, 0.7);
            c.fill_poly(&[(1.0, 1.0), (f32::NAN, 2.0), (5.0, 5.0)], 0x0000FF, 1.0);
            c.fill_poly(&[(1.0, 1.0), (2.0, 2.0)], 0x0000FF, 1.0);
            c.fill_poly(&[(40.0, 30.0), (50.0, 30.0), (45.0, 40.0)], 0x0000FF, 1.0);
            c.fill_under(&[(0.0, 5.0)], 20.0, 0xFFFFFF, 1.0);
            c.fill_under(&[(-5.0, 5.0), (60.0, -9.0)], 20.0, 0xFFFFFF, 1.0);
            c.rect_f(-3.5, -3.5, 100.0, 100.0, 0xFFFFFF, 0.5);
            c.rect_f(f32::NAN, 0.0, 1.0, 1.0, 0xFFFFFF, 1.0);
            c.circle_a(-5.0, -5.0, 3.0, 0xFFFFFF, 1.0);
        }
        assert_eq!(a.px, b.px, "the same drawing twice gives the same picture");
    }

    #[test]
    fn a_translucent_polyline_is_blended_once_so_joints_are_not_darker() {
        let mut one = black(60, 20);
        one.line_a(5.0, 10.0, 55.0, 10.0, 3.0, 0xFFFFFF, 0.5);
        let mut many = black(60, 20);
        let pts: Vec<(f32, f32)> = (0..=10).map(|i| (5.0 + i as f32 * 5.0, 10.0)).collect();
        many.polyline(&pts, 3.0, 0xFFFFFF, 0.5);
        for x in 6..54 {
            for y in 6..14 {
                assert!((lum(&one, x, y) - lum(&many, x, y)).abs() < 0.01, "pixel {x},{y}");
            }
        }
        // drawn as separate translucent segments the joints would double up; the polyline does not
        let mut seg = black(60, 20);
        for w in pts.windows(2) {
            seg.line_a(w[0].0, w[0].1, w[1].0, w[1].1, 3.0, 0xFFFFFF, 0.5);
        }
        assert!(lum(&seg, 10, 10) > lum(&many, 10, 10) + 0.1, "the old way doubled up at a joint");
    }

    #[test]
    fn a_polygon_covers_exactly_its_area_with_grey_edges() {
        // an aligned rectangle: whole pixels, no grey
        let mut c = black(40, 30);
        c.fill_poly(&[(5.0, 5.0), (25.0, 5.0), (25.0, 15.0), (5.0, 15.0)], 0xFFFFFF, 1.0);
        assert!((total(&c) - 200.0).abs() < 0.5, "{}", total(&c));
        assert!(lum(&c, 5, 5) > 0.99 && lum(&c, 24, 14) > 0.99 && lum(&c, 4, 5) < 0.01 && lum(&c, 25, 5) < 0.01);
        // a half-pixel offset gives half-grey edges
        let mut h = black(40, 30);
        h.fill_poly(&[(5.5, 5.5), (25.5, 5.5), (25.5, 15.5), (5.5, 15.5)], 0xFFFFFF, 1.0);
        assert!((lum(&h, 5, 10) - 0.5).abs() < 0.02 && (lum(&h, 10, 5) - 0.5).abs() < 0.02 && (lum(&h, 5, 5) - 0.25).abs() < 0.02);
        assert!((total(&h) - 200.0).abs() < 0.5);
        // a triangle: the area is right to within a hair and its hypotenuse is made of every grey
        let mut t = black(40, 40);
        t.fill_poly(&[(2.0, 2.0), (34.0, 4.0), (6.0, 30.0)], 0xFFFFFF, 1.0);
        let area = 0.5 * ((34.0f32 - 2.0) * (30.0 - 2.0) - (6.0 - 2.0) * (4.0 - 2.0)).abs();
        assert!((total(&t) - area).abs() < area * 0.01, "{} vs {area}", total(&t));
        let greys = (0..40).flat_map(|y| (0..40).map(move |x| (x, y))).filter(|&(x, y)| (0.1..0.9).contains(&lum(&t, x, y))).count();
        assert!(greys > 40, "{greys}");
        // winding does not matter, and a clip box really clips
        let mut r = black(40, 40);
        r.fill_poly(&[(6.0, 30.0), (34.0, 4.0), (2.0, 2.0)], 0xFFFFFF, 1.0);
        assert_eq!(r.px, t.px);
        let mut k = black(40, 40);
        k.fill_poly_clip(&[(2.0, 2.0), (34.0, 4.0), (6.0, 30.0)], 0xFFFFFF, 1.0, (10, 10, 10, 10));
        assert!(total(&k) > 20.0 && (0..40).all(|y| (0..40).all(|x| (10..20).contains(&x) && (10..20).contains(&y) || lum(&k, x, y) == 0.0)));
    }

    #[test]
    fn fill_under_a_curve_has_the_area_of_the_curve() {
        let pts: Vec<(f32, f32)> = (0..=50).map(|i| (5.0 + i as f32, 20.0 - 8.0 * ((i as f32) / 50.0 * std::f32::consts::PI).sin())).collect();
        let mut c = black(60, 30);
        c.fill_under(&pts, 25.0, 0xFFFFFF, 1.0);
        let mut want = 0.0;
        for w in pts.windows(2) {
            want += 25.0 - (w[0].1 + w[1].1) / 2.0;
        }
        assert!((total(&c) - want).abs() < want * 0.005, "{} vs {want}", total(&c));
        // the top edge is smooth: a row of the curve's flank shows more than one grey level
        let mut greys = std::collections::BTreeSet::new();
        for y in 10..22 {
            greys.insert((lum(&c, 12, y) * 16.0) as i32);
        }
        assert!(greys.len() >= 3, "{greys:?}");
    }

    #[test]
    fn rect_f_gives_a_cut_pixel_its_share() {
        let mut c = black(10, 10);
        c.rect_f(2.5, 2.25, 3.0, 4.5, 0xFFFFFF, 1.0);
        assert!((lum(&c, 2, 3) - 0.5).abs() < 0.01, "left edge half");
        assert!((lum(&c, 3, 2) - 0.75).abs() < 0.01, "top edge three quarters");
        assert!(lum(&c, 4, 4) > 0.99);
        assert!((total(&c) - 13.5).abs() < 0.1);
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
