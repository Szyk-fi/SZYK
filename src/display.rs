//! The ROVE panel is a 7" 1080p AMOLED, used landscape as 1920x1080 (native
//! 1080x1920). Existing app raster artwork uses a 640x360 logical canvas,
//! which is exactly 1/3 of the panel: a clean 3x nearest-neighbour fit, no bars.
//! Keeping that coordinate contract preserves games, instruments and embedded
//! artwork without distorting circles, changing hit tests or cropping controls.
//! Slint panels lay out at native panel size independently of this raster path.

use embedded_graphics::pixelcolor::{Rgb565, RgbColor};
use embedded_graphics::prelude::*;
use embedded_graphics::Pixel;
use minifb::{Window, WindowOptions};

pub const PANEL_WIDTH: usize = 1920;
pub const PANEL_HEIGHT: usize = 1080;
/// Logical raster canvas; do not confuse with the physical panel dimensions.
pub const WIDTH: usize = 640;
pub const HEIGHT: usize = 360;

pub struct FrameBuffer {
    pixels: Vec<u32>,
    panel: Vec<u32>,
}

impl FrameBuffer {
    pub fn new() -> Self {
        Self {
            pixels: vec![0; WIDTH * HEIGHT],
            panel: vec![0; PANEL_WIDTH * PANEL_HEIGHT],
        }
    }

    /// Uniform nearest-neighbour fit, with a persistent output allocation.
    pub fn panel_buffer(&mut self) -> &[u32] {
        const FIT_HEIGHT: usize = HEIGHT * PANEL_WIDTH / WIDTH;
        const TOP: usize = (PANEL_HEIGHT - FIT_HEIGHT) / 2;
        self.panel.fill(0);
        for y in 0..FIT_HEIGHT {
            for x in 0..PANEL_WIDTH {
                self.panel[(y + TOP) * PANEL_WIDTH + x] =
                    self.pixels[(y * WIDTH / PANEL_WIDTH) * WIDTH + x * WIDTH / PANEL_WIDTH];
            }
        }
        &self.panel
    }

    /// The panel image `panel_buffer` last produced, without redoing the fit.
    #[allow(dead_code)] // only the main binary streams it (remote play)
    pub fn presented_panel(&self) -> &[u32] {
        &self.panel
    }

    pub fn buffer(&self) -> &[u32] {
        &self.pixels
    }
}

impl OriginDimensions for FrameBuffer {
    fn size(&self) -> Size {
        Size::new(WIDTH as u32, HEIGHT as u32)
    }
}

impl DrawTarget for FrameBuffer {
    type Color = Rgb565;
    type Error = core::convert::Infallible;

    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Pixel<Self::Color>>,
    {
        for Pixel(point, color) in pixels {
            if point.x < 0 || point.y < 0 {
                continue;
            }
            let (x, y) = (point.x as usize, point.y as usize);
            if x >= WIDTH || y >= HEIGHT {
                continue;
            }
            // Widen Rgb565's 5/6/5 bits into minifb's 0x00RRGGBB buffer.
            let r = (color.r() as u32) << 3;
            let g = (color.g() as u32) << 2;
            let b = (color.b() as u32) << 3;
            self.pixels[y * WIDTH + x] = (r << 16) | (g << 8) | b;
        }
        Ok(())
    }
}

/// A frame that soft-edged shapes can be blended into (the Kids kit's lines, discs, rings and rounded rectangles).
/// Only the colour of a pixel is changed, so a pixel covered in full is exactly what the hard-edged drawing gave.
pub trait Soft: DrawTarget<Color = Rgb565> {
    /// Blends `c` over the pixel at (x, y) by `a` (0..1); a pixel off the frame is ignored.
    fn soft(&mut self, x: i32, y: i32, c: Rgb565, a: f32);
}

impl Soft for FrameBuffer {
    fn soft(&mut self, x: i32, y: i32, c: Rgb565, a: f32) {
        if x < 0 || y < 0 || x as usize >= WIDTH || y as usize >= HEIGHT || a <= 0.0 {
            return;
        }
        // The same 5/6/5 widening `draw_iter` uses, so a fully covered pixel equals a plainly drawn one.
        let (r, g, b) = ((c.r() as u32) << 3, (c.g() as u32) << 2, (c.b() as u32) << 3);
        let old = &mut self.pixels[y as usize * WIDTH + x as usize];
        if a >= 0.999 {
            *old = (r << 16) | (g << 8) | b;
            return;
        }
        let mix = |o: u32, n: u32| (o as f32 + (n as f32 - o as f32) * a).round().clamp(0.0, 255.0) as u32;
        let (or, og, ob) = ((*old >> 16) & 255, (*old >> 8) & 255, *old & 255);
        *old = (mix(or, r) << 16) | (mix(og, g) << 8) | mix(ob, b);
    }
}

/// Anti-aliased shapes for the framebuffer apps: every edge is blended by how much of the pixel the shape covers.
/// Coordinates are continuous (pixel `i` spans `i..i+1`); a hard-edged `Line` from pixel (a, b) is a line from
/// (a + 0.5, b + 0.5) here.
pub mod aa {
    use super::Soft;
    use crate::raster;
    use embedded_graphics::pixelcolor::Rgb565;

    /// A line `w` thick with round ends.
    pub fn line<D: Soft>(fb: &mut D, x0: f32, y0: f32, x1: f32, y1: f32, w: f32, c: Rgb565) {
        if ![x0, y0, x1, y1, w].iter().all(|v| v.is_finite()) || w <= 0.0 {
            return;
        }
        let pad = w * 0.5 + 1.0;
        let (ya, yb) = (((y0.min(y1) - pad).floor().max(0.0)) as i32, ((y0.max(y1) + pad).ceil().min(super::HEIGHT as f32)) as i32);
        for y in ya..yb {
            let Some((xa, xb)) = raster::row_span(x0, y0, x1, y1, y as f32 + 0.5, pad) else { continue };
            for x in (xa.floor().max(0.0) as i32)..(xb.ceil().min(super::WIDTH as f32) as i32) {
                let v = raster::line_cover(x0, y0, x1, y1, w, x as f32 + 0.5, y as f32 + 0.5);
                if v > 0.0 {
                    fb.soft(x, y, c, v);
                }
            }
        }
    }

    /// A connected line through `pts`, blended once per pixel (no darker dots at the joints of a coloured trace).
    pub fn polyline<D: Soft>(fb: &mut D, pts: &[(f32, f32)], w: f32, c: Rgb565) {
        if w <= 0.0 || !w.is_finite() {
            return;
        }
        let pts: Vec<(f32, f32)> = pts.iter().copied().filter(|p| p.0.is_finite() && p.1.is_finite()).collect();
        if pts.len() < 2 {
            return;
        }
        let pad = w * 0.5 + 1.0;
        let (mut lo, mut hi) = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
        for p in &pts {
            lo = (lo.0.min(p.0), lo.1.min(p.1));
            hi = (hi.0.max(p.0), hi.1.max(p.1));
        }
        let xa = ((lo.0 - pad).floor().max(0.0)) as i32;
        let xb = ((hi.0 + pad).ceil().min(super::WIDTH as f32)) as i32;
        let ya = ((lo.1 - pad).floor().max(0.0)) as i32;
        let yb = ((hi.1 + pad).ceil().min(super::HEIGHT as f32)) as i32;
        if xb <= xa || yb <= ya {
            return;
        }
        let bw = (xb - xa) as usize;
        let mut cov = vec![0.0f32; bw * (yb - ya) as usize];
        for s in pts.windows(2) {
            let (x0, y0, x1, y1) = (s[0].0, s[0].1, s[1].0, s[1].1);
            let ra = ((y0.min(y1) - pad).floor().max(ya as f32)) as i32;
            let rb = ((y0.max(y1) + pad).ceil().min(yb as f32)) as i32;
            for y in ra..rb {
                let Some((sa, sb)) = raster::row_span(x0, y0, x1, y1, y as f32 + 0.5, pad) else { continue };
                for x in (sa.floor().max(xa as f32) as i32)..(sb.ceil().min(xb as f32) as i32) {
                    let v = raster::line_cover(x0, y0, x1, y1, w, x as f32 + 0.5, y as f32 + 0.5);
                    let i = (y - ya) as usize * bw + (x - xa) as usize;
                    if v > cov[i] {
                        cov[i] = v;
                    }
                }
            }
        }
        for y in ya..yb {
            for x in xa..xb {
                let v = cov[(y - ya) as usize * bw + (x - xa) as usize];
                if v > 0.0 {
                    fb.soft(x, y, c, v);
                }
            }
        }
    }

    /// A filled disc.
    pub fn disc<D: Soft>(fb: &mut D, cx: f32, cy: f32, r: f32, c: Rgb565) {
        ring_band(fb, cx, cy, r, None, c);
    }

    /// A circle outline `w` thick, centred on radius `r`.
    pub fn ring<D: Soft>(fb: &mut D, cx: f32, cy: f32, r: f32, w: f32, c: Rgb565) {
        ring_band(fb, cx, cy, r, Some(w), c);
    }

    fn ring_band<D: Soft>(fb: &mut D, cx: f32, cy: f32, r: f32, w: Option<f32>, c: Rgb565) {
        if ![cx, cy, r].iter().all(|v| v.is_finite()) || r <= 0.0 {
            return;
        }
        let reach = r + w.unwrap_or(0.0) * 0.5 + 1.0;
        let (ya, yb) = (((cy - reach).floor().max(0.0)) as i32, ((cy + reach).ceil().min(super::HEIGHT as f32)) as i32);
        let (xa, xb) = (((cx - reach).floor().max(0.0)) as i32, ((cx + reach).ceil().min(super::WIDTH as f32)) as i32);
        for y in ya..yb {
            for x in xa..xb {
                let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt() - r;
                let v = match w {
                    None => 0.5 - d,
                    Some(w) => 0.5 - (d.abs() - w * 0.5),
                };
                if v > 0.0 {
                    fb.soft(x, y, c, v.min(1.0));
                }
            }
        }
    }

    /// A filled polygon with exact edge coverage.
    pub fn poly<D: Soft>(fb: &mut D, pts: &[(f32, f32)], c: Rgb565) {
        if pts.len() < 3 || pts.iter().any(|p| !p.0.is_finite() || !p.1.is_finite()) {
            return;
        }
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for p in pts {
            x0 = x0.min(p.0);
            y0 = y0.min(p.1);
            x1 = x1.max(p.0);
            y1 = y1.max(p.1);
        }
        let (bx0, by0) = ((x0.floor().max(0.0)) as i32, (y0.floor().max(0.0)) as i32);
        let (bx1, by1) = ((x1.ceil().min(super::WIDTH as f32)) as i32, (y1.ceil().min(super::HEIGHT as f32)) as i32);
        let Some(cv) = raster::poly_cover(pts, (bx0, by0, bx1 - bx0, by1 - by0)) else { return };
        for row in 0..cv.h {
            for col in 0..cv.w {
                let v = cv.v[row * cv.w + col];
                if v > 0.004 {
                    fb.soft(cv.x + col as i32, cv.y + row as i32, c, v);
                }
            }
        }
    }

    /// A filled rounded rectangle at whole-pixel edges: the straight sides stay crisp, only the corners are soft.
    pub fn rrect<D: Soft>(fb: &mut D, x: i32, y: i32, w: i32, h: i32, r: f32, c: Rgb565) {
        if w <= 0 || h <= 0 {
            return;
        }
        let r = r.min(w as f32 / 2.0).min(h as f32 / 2.0).max(0.0);
        let (cx, cy) = (x as f32 + w as f32 / 2.0, y as f32 + h as f32 / 2.0);
        let k = r.ceil() as i32;
        for yy in y..y + h {
            let edge_row = yy < y + k || yy >= y + h - k;
            for xx in x..x + w {
                if !edge_row || (xx >= x + k && xx < x + w - k) {
                    fb.soft(xx, yy, c, 1.0);
                } else {
                    let d = raster::sd_rrect(xx as f32 + 0.5 - cx, yy as f32 + 0.5 - cy, w as f32 / 2.0, h as f32 / 2.0, r);
                    let v = 0.5 - d;
                    if v > 0.0 {
                        fb.soft(xx, yy, c, v.min(1.0));
                    }
                }
            }
        }
    }

    /// A rounded rectangle's outline `t` thick, its centre line `inset` inside the box edge (`t / 2` puts the whole
    /// stroke inside the box, on whole pixels when the box is).
    #[allow(clippy::too_many_arguments)]
    pub fn rrect_line<D: Soft>(fb: &mut D, x: i32, y: i32, w: i32, h: i32, r: f32, t: f32, c: Rgb565, inset: f32) {
        if w <= 0 || h <= 0 || t <= 0.0 {
            return;
        }
        let (hw, hh) = (w as f32 / 2.0 - inset, h as f32 / 2.0 - inset);
        let r = (r - inset).max(0.0).min(hw).min(hh);
        let (cx, cy) = (x as f32 + w as f32 / 2.0, y as f32 + h as f32 / 2.0);
        let reach = (t * 0.5 + 1.0).ceil() as i32;
        for yy in (y - reach)..(y + h + reach) {
            for xx in (x - reach)..(x + w + reach) {
                // far from every side: nothing of the stroke can be here
                let near = (xx - x).min(x + w - 1 - xx).min(yy - y).min(y + h - 1 - yy);
                if near > t.ceil() as i32 + r.ceil() as i32 + 2 {
                    continue;
                }
                let d = raster::sd_rrect(xx as f32 + 0.5 - cx, yy as f32 + 0.5 - cy, hw, hh, r);
                let v = 0.5 - (d.abs() - t * 0.5);
                if v > 0.0 {
                    fb.soft(xx, yy, c, v.min(1.0));
                }
            }
        }
    }
}

pub fn open_window() -> Window {
    let mut window = Window::new(
        "ROVE OS (sim) \u{2014} 800x480 landscape",
        PANEL_WIDTH,
        PANEL_HEIGHT,
        WindowOptions { resize: true, scale_mode: minifb::ScaleMode::AspectRatioStretch, ..WindowOptions::default() },
    )
    .expect("failed to open simulator window");
    // Without this, update_with_buffer spins as fast as the OS will let it —
    // pins a core for no reason since this is just a UI, not the audio path.
    window.set_target_fps(60);
    window
}

#[cfg(test)]
mod panel_tests {
    use super::*;
    #[test]
    fn panel_is_an_exact_3x_of_the_canvas_with_no_bars() {
        let mut fb = FrameBuffer::new();
        fb.pixels.fill(0x123456);
        fb.pixels[0] = 0xff0000;
        fb.pixels[WIDTH * HEIGHT - 1] = 0x00ff00;
        let panel = fb.panel_buffer();
        assert_eq!((PANEL_WIDTH, PANEL_HEIGHT), (WIDTH * 3, HEIGHT * 3));
        assert_eq!(panel.len(), PANEL_WIDTH * PANEL_HEIGHT);
        assert_eq!(panel[0], 0xff0000);
        assert_eq!(panel[2 * PANEL_WIDTH + 2], 0xff0000, "one canvas pixel is a 3x3 block");
        assert_eq!(panel[3], 0x123456);
        assert_eq!(panel[PANEL_WIDTH * PANEL_HEIGHT - 1], 0x00ff00);
        assert!(panel.iter().all(|p| *p != 0), "no black bars: the 16:9 canvas fills the 16:9 panel");
    }

    fn lum(fb: &FrameBuffer, x: usize, y: usize) -> f32 {
        (fb.buffer()[y * WIDTH + x] & 255) as f32 / 248.0
    }
    fn total(fb: &FrameBuffer) -> f32 {
        (0..HEIGHT).flat_map(|y| (0..WIDTH).map(move |x| (x, y))).map(|(x, y)| lum(fb, x, y)).sum()
    }
    const WHITE: Rgb565 = Rgb565::new(31, 63, 31);

    #[test]
    fn a_soft_pixel_blends_and_full_coverage_equals_a_hard_draw() {
        let mut fb = FrameBuffer::new();
        fb.soft(5, 5, WHITE, 1.0);
        let mut hard = FrameBuffer::new();
        hard.draw_iter(core::iter::once(Pixel(Point::new(5, 5), WHITE))).ok();
        assert_eq!(fb.buffer()[5 * WIDTH + 5], hard.buffer()[5 * WIDTH + 5], "a covered pixel is the colour a plain draw gives");
        fb.soft(6, 5, WHITE, 0.5);
        let half = lum(&fb, 6, 5);
        assert!((half - 0.5).abs() < 0.02, "{half}");
        // off the frame, negative, empty: nothing happens
        for (x, y) in [(-1, 0), (0, -1), (WIDTH as i32, 0), (0, HEIGHT as i32), (i32::MIN, i32::MAX)] {
            fb.soft(x, y, WHITE, 1.0);
        }
        fb.soft(7, 7, WHITE, 0.0);
        assert_eq!(lum(&fb, 7, 7), 0.0);
    }

    #[test]
    fn aa_lines_discs_and_polygons_have_soft_edges_and_the_right_size() {
        let mut fb = FrameBuffer::new();
        aa::line(&mut fb, 10.5, 10.5, 110.5, 60.5, 1.5, WHITE);
        let greys = (0..HEIGHT).flat_map(|y| (0..WIDTH).map(move |x| (x, y))).filter(|&(x, y)| (0.1..0.9).contains(&lum(&fb, x, y))).count();
        assert!(greys > 100, "a diagonal is made of intermediate pixels ({greys})");
        // a flat line on pixel centres is crisp
        let mut f = FrameBuffer::new();
        aa::line(&mut f, 10.5, 20.5, 50.5, 20.5, 1.0, WHITE);
        assert!(lum(&f, 30, 20) > 0.99 && lum(&f, 30, 19) < 0.01 && lum(&f, 30, 21) < 0.01);
        // a disc has the area of a circle and a soft rim
        let mut d = FrameBuffer::new();
        aa::disc(&mut d, 100.0, 100.0, 10.0, WHITE);
        let a = std::f32::consts::PI * 100.0;
        assert!((total(&d) - a).abs() < a * 0.02, "{} vs {a}", total(&d));
        assert!(lum(&d, 100, 100) > 0.99 && lum(&d, 100, 120) < 0.01);
        // a ring is a band
        let mut r = FrameBuffer::new();
        aa::ring(&mut r, 100.0, 100.0, 10.0, 2.0, WHITE);
        let band = 2.0 * std::f32::consts::PI * 10.0 * 2.0;
        assert!((total(&r) - band).abs() < band * 0.05, "{} vs {band}", total(&r));
        assert!(lum(&r, 100, 100) < 0.01);
        // a polygon covers its area; a rounded rectangle keeps straight sides on whole pixels
        let mut t = FrameBuffer::new();
        aa::poly(&mut t, &[(20.0, 20.0), (60.0, 25.0), (30.0, 70.0)], WHITE);
        let area = 0.5 * ((60.0f32 - 20.0) * (70.0 - 20.0) - (30.0 - 20.0) * (25.0 - 20.0)).abs();
        assert!((total(&t) - area).abs() < area * 0.01, "{} vs {area}", total(&t));
        let mut q = FrameBuffer::new();
        aa::rrect(&mut q, 30, 30, 60, 40, 10.0, WHITE);
        assert!(lum(&q, 60, 30) > 0.99 && lum(&q, 30, 50) > 0.99 && lum(&q, 29, 50) < 0.01, "straight sides are crisp");
        assert!(lum(&q, 30, 30) < 0.2, "the corner is cut");
        let rim = (0..HEIGHT).flat_map(|y| (0..WIDTH).map(move |x| (x, y))).filter(|&(x, y)| (0.1..0.9).contains(&lum(&q, x, y))).count();
        assert!(rim > 8, "the corners have intermediate pixels ({rim})");
        // an outline sits inside its box
        let mut o = FrameBuffer::new();
        aa::rrect_line(&mut o, 30, 30, 60, 40, 8.0, 2.0, WHITE, 1.0);
        assert!(lum(&o, 60, 30) > 0.99 && lum(&o, 60, 31) > 0.99 && lum(&o, 60, 29) < 0.01 && lum(&o, 60, 32) < 0.01 && lum(&o, 60, 50) < 0.01);
    }

    #[test]
    fn a_polyline_blends_once_per_pixel_so_a_trace_of_short_segments_is_even_and_matches_one_long_line() {
        // a flat 1.4 wide trace made of 1 px segments: every column has the same pixels (no beading at the joints)
        let mut fb = FrameBuffer::new();
        let pts: Vec<(f32, f32)> = (0..60).map(|i| (10.5 + i as f32, 20.5)).collect();
        aa::polyline(&mut fb, &pts, 1.4, WHITE);
        let col = |x: usize| (lum(&fb, x, 19), lum(&fb, x, 20), lum(&fb, x, 21));
        for x in 15..60 {
            assert_eq!(col(x), col(30), "column {x} differs from column 30: the joints are blended twice");
        }
        // it equals one long line with the same width
        let mut one = FrameBuffer::new();
        aa::line(&mut one, 10.5, 20.5, 69.5, 20.5, 1.4, WHITE);
        for x in 15..60 {
            assert!((lum(&fb, x, 19) - lum(&one, x, 19)).abs() < 0.02 && (lum(&fb, x, 20) - lum(&one, x, 20)).abs() < 0.02);
        }
        // fewer than two points, NaN points and an empty slice draw nothing and never panic
        let mut e = FrameBuffer::new();
        aa::polyline(&mut e, &[], 1.4, WHITE);
        aa::polyline(&mut e, &[(5.0, 5.0)], 1.4, WHITE);
        aa::polyline(&mut e, &[(f32::NAN, 1.0), (2.0, f32::INFINITY)], 1.4, WHITE);
        aa::polyline(&mut e, &[(-900.0, -900.0), (9000.0, 9000.0)], 2.0, WHITE);
        assert_eq!(total(&e) > 0.0, true, "a line far off the frame still crosses it");
    }

    #[test]
    fn aa_shapes_off_the_frame_or_with_bad_numbers_do_nothing_and_never_panic() {
        let mut a = FrameBuffer::new();
        let mut b = FrameBuffer::new();
        for fb in [&mut a, &mut b] {
            aa::line(fb, -500.0, -500.0, 5000.0, 4000.0, 3.0, WHITE);
            aa::line(fb, f32::NAN, 0.0, 1.0, 1.0, 1.0, WHITE);
            aa::line(fb, 0.0, 0.0, 1.0, 1.0, -1.0, WHITE);
            aa::disc(fb, -50.0, -50.0, 10.0, WHITE);
            aa::disc(fb, 1e9, 0.0, 10.0, WHITE);
            aa::disc(fb, 0.0, 0.0, f32::INFINITY, WHITE);
            aa::ring(fb, 5.0, 5.0, -3.0, 1.0, WHITE);
            aa::poly(fb, &[(-100.0, -100.0), (1000.0, -50.0), (500.0, 900.0)], WHITE);
            aa::poly(fb, &[(1.0, 1.0), (f32::NAN, 1.0), (3.0, 3.0)], WHITE);
            aa::poly(fb, &[(1.0, 1.0)], WHITE);
            aa::rrect(fb, -10, -10, 5, 5, 3.0, WHITE);
            aa::rrect(fb, 0, 0, -5, 5, 3.0, WHITE);
            aa::rrect_line(fb, 630, 350, 100, 100, 5.0, 3.0, WHITE, 1.5);
        }
        assert_eq!(a.buffer(), b.buffer(), "deterministic");
    }
}
