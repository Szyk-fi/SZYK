//! Retro's picture: how a console frame (256x240 NES, 160x144 Game Boy, 512x448 SNES, 320x224 Neo Geo ...)
//! is placed on the 800x480 panel and what the pixels look like there.
//!
//! * Scale: Fit (as large as it goes, square pixels), Integer (whole-number zoom, no uneven pixels, black
//!   border), Stretch (fills the panel), 4:3 (the picture of a television).
//! * Filter: Sharp (nearest), Smooth (bilinear), Scanlines (a dark gap under every source row) and
//!   LCD grid (a thin dark line between source pixels). Scanlines and the grid only show when the zoom is
//!   large enough to have room for them, and fall back to Sharp below that.
//!
//! `compose` writes a full RGBA panel image into a caller-owned buffer (no allocation once sized).
use crate::display::FrameBuffer;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;

pub const SCALE_NAMES: [&str; 4] = ["Fit", "Integer", "Stretch", "4:3"];
pub const FILTER_NAMES: [&str; 4] = ["Sharp", "Smooth", "Scanlines", "LCD grid"];

/// The panel the game fills (the full-screen view of the Slint front end).
pub const PANEL_W: usize = 800;
pub const PANEL_H: usize = 480;

/// Where the picture goes in a `dw` x `dh` area: `(x, y, w, h)`.
pub fn dest_rect(scale: usize, sw: usize, sh: usize, dw: usize, dh: usize) -> (i32, i32, i32, i32) {
    if sw == 0 || sh == 0 || dw == 0 || dh == 0 {
        return (0, 0, 0, 0);
    }
    let (w, h) = match scale {
        2 => (dw, dh),
        3 => {
            let w = dw.min(dh * 4 / 3);
            (w, w * 3 / 4)
        }
        1 => {
            let k = (dw / sw).min(dh / sh);
            if k >= 1 {
                (sw * k, sh * k)
            } else {
                fit(sw, sh, dw, dh)
            }
        }
        _ => fit(sw, sh, dw, dh),
    };
    (((dw - w) / 2) as i32, ((dh - h) / 2) as i32, w as i32, h as i32)
}

fn fit(sw: usize, sh: usize, dw: usize, dh: usize) -> (usize, usize) {
    let s = (dw as f32 / sw as f32).min(dh as f32 / sh as f32);
    (((sw as f32 * s).round() as usize).clamp(1, dw), ((sh as f32 * s).round() as usize).clamp(1, dh))
}

/// Draws `src` (RGBA, `sw` x `sh`) into `out` (RGBA, `dw` x `dh`, resized if needed, black around the picture).
pub fn compose(src: &[u8], sw: usize, sh: usize, scale: usize, filter: usize, dw: usize, dh: usize, out: &mut Vec<u8>) {
    out.resize(dw * dh * 4, 0);
    for px in out.chunks_exact_mut(4) {
        px.copy_from_slice(&[0, 0, 0, 255]);
    }
    if sw == 0 || sh == 0 || src.len() < sw * sh * 4 {
        return;
    }
    let (x0, y0, w, h) = dest_rect(scale, sw, sh, dw, dh);
    if w <= 0 || h <= 0 {
        return;
    }
    let (w, h) = (w as usize, h as usize);
    let zoom_x = w as f32 / sw as f32;
    let zoom_y = h as f32 / sh as f32;
    // Per output column: the source column (and the position inside that source pixel).
    let cols: Vec<(usize, f32, usize, f32)> = (0..w)
        .map(|ox| {
            let u = (ox as f32 + 0.5) / zoom_x;
            let sx = (u as usize).min(sw - 1);
            let c = (u - 0.5).max(0.0);
            let lo = (c as usize).min(sw - 1);
            (sx, u - sx as f32, lo, c - lo as f32)
        })
        .collect();
    let scan = filter == 2 && zoom_y >= 2.0;
    let grid = filter == 3 && zoom_x >= 3.0 && zoom_y >= 3.0;
    let smooth = filter == 1;
    let px = |x: usize, y: usize| -> [f32; 3] {
        let i = (y * sw + x) * 4;
        [src[i] as f32, src[i + 1] as f32, src[i + 2] as f32]
    };
    for oy in 0..h {
        let v = (oy as f32 + 0.5) / zoom_y;
        let sy = (v as usize).min(sh - 1);
        let fy = v - sy as f32;
        let c = (v - 0.5).max(0.0);
        let ylo = (c as usize).min(sh - 1);
        let yfr = c - ylo as f32;
        let dst_y = y0 as usize + oy;
        if dst_y >= dh {
            break;
        }
        for (ox, &(sx, fx, xlo, xfr)) in cols.iter().enumerate() {
            let dst_x = x0 as usize + ox;
            if dst_x >= dw {
                break;
            }
            let mut rgb = if smooth {
                let xhi = (xlo + 1).min(sw - 1);
                let yhi = (ylo + 1).min(sh - 1);
                let (a, b, c2, d) = (px(xlo, ylo), px(xhi, ylo), px(xlo, yhi), px(xhi, yhi));
                let mut o = [0.0; 3];
                for k in 0..3 {
                    let top = a[k] + (b[k] - a[k]) * xfr;
                    let bottom = c2[k] + (d[k] - c2[k]) * xfr;
                    o[k] = top + (bottom - top) * yfr;
                }
                o
            } else {
                px(sx, sy)
            };
            let mut k = 1.0f32;
            if scan {
                // The lower third of every source row fades to dark.
                k = 1.0 - 0.5 * ((fy - 0.55) / 0.25).clamp(0.0, 1.0);
            }
            if grid {
                let ex = 1.0 / zoom_x;
                let ey = 1.0 / zoom_y;
                if fx < ex || fy < ey {
                    k = 0.6;
                }
            }
            if k != 1.0 {
                rgb = [rgb[0] * k, rgb[1] * k, rgb[2] * k];
            }
            let o = (dst_y * dw + dst_x) * 4;
            out[o] = rgb[0].round().clamp(0.0, 255.0) as u8;
            out[o + 1] = rgb[1].round().clamp(0.0, 255.0) as u8;
            out[o + 2] = rgb[2].round().clamp(0.0, 255.0) as u8;
            out[o + 3] = 255;
        }
    }
}

/// Puts a composed RGBA image (`w` x `h`) on the raster framebuffer at `(x, y)`.
pub fn blit_rgba(fb: &mut FrameBuffer, rgba: &[u8], w: usize, h: usize, x: i32, y: i32) {
    if rgba.len() < w * h * 4 {
        return;
    }
    let pixels = (0..h).flat_map(|row| {
        (0..w).map(move |col| {
            let i = (row * w + col) * 4;
            embedded_graphics::Pixel(Point::new(x + col as i32, y + row as i32), Rgb565::new(rgba[i] >> 3, rgba[i + 1] >> 2, rgba[i + 2] >> 3))
        })
    });
    fb.draw_iter(pixels).ok();
}

/// The mean brightness of a frame, 0..1, from a sparse sample (a cheap mod source).
pub fn luma(rgba: &[u8]) -> f32 {
    let mut sum = 0u64;
    let mut n = 0u64;
    for px in rgba.chunks_exact(4).step_by(37) {
        sum += (px[0] as u64 * 3 + px[1] as u64 * 6 + px[2] as u64) / 10;
        n += 1;
    }
    if n == 0 { 0.0 } else { sum as f32 / (n * 255) as f32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checker(w: usize, h: usize) -> Vec<u8> {
        let mut v = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let on = (x + y) % 2 == 0;
                v.extend_from_slice(&if on { [255, 255, 255, 255] } else { [0, 0, 0, 255] });
            }
        }
        v
    }

    #[test]
    fn every_scale_keeps_the_picture_inside_the_panel_and_centred() {
        for (sw, sh) in [(160, 144), (256, 240), (320, 224), (512, 448), (240, 320), (1, 1), (800, 480), (1000, 700)] {
            for scale in 0..SCALE_NAMES.len() {
                let (x, y, w, h) = dest_rect(scale, sw, sh, PANEL_W, PANEL_H);
                assert!(x >= 0 && y >= 0 && w > 0 && h > 0, "{sw}x{sh} scale {scale}");
                assert!(x + w <= PANEL_W as i32 && y + h <= PANEL_H as i32, "{sw}x{sh} scale {scale} leaves the panel: {x} {y} {w} {h}");
                assert!((x - (PANEL_W as i32 - x - w)).abs() <= 1 && (y - (PANEL_H as i32 - y - h)).abs() <= 1, "centred");
            }
        }
    }

    #[test]
    fn integer_scale_is_a_whole_number_and_stretch_fills() {
        let (_, _, w, h) = dest_rect(1, 160, 144, PANEL_W, PANEL_H);
        assert_eq!((w, h), (160 * 3, 144 * 3), "the largest whole zoom of a Game Boy screen on 800x480");
        assert_eq!(dest_rect(2, 160, 144, PANEL_W, PANEL_H), (0, 0, 800, 480));
        let (_, _, w, h) = dest_rect(3, 256, 240, PANEL_W, PANEL_H);
        assert_eq!(w * 3, h * 4, "4:3");
    }

    #[test]
    fn sharp_is_nearest_smooth_blends_and_the_border_is_black() {
        let src = checker(4, 4);
        let mut out = Vec::new();
        compose(&src, 4, 4, 0, 0, 80, 48, &mut out);
        assert_eq!(out.len(), 80 * 48 * 4);
        // Fit: 48x48 centred, 16 px black on each side; source pixel (0,0) is white.
        assert_eq!(&out[0..4], &[0, 0, 0, 255], "border");
        let o = (2 * 80 + 16 + 2) * 4;
        assert_eq!(&out[o..o + 3], &[255, 255, 255], "the first source pixel, sharp");
        let mut smooth = Vec::new();
        compose(&src, 4, 4, 0, 1, 80, 48, &mut smooth);
        let edge = (2 * 80 + 16 + 11) * 4; // between a white and a black source pixel
        assert!(smooth[edge] > 20 && smooth[edge] < 235, "bilinear blends the edge, got {}", smooth[edge]);
        assert_ne!(out, smooth);
    }

    #[test]
    fn scanlines_darken_the_gap_and_the_grid_draws_lines_and_both_fall_back_when_small() {
        let src = vec![200u8; 8 * 8 * 4];
        let mut sharp = Vec::new();
        let mut scan = Vec::new();
        let mut grid = Vec::new();
        compose(&src, 8, 8, 2, 0, 128, 128, &mut sharp);
        compose(&src, 8, 8, 2, 2, 128, 128, &mut scan);
        compose(&src, 8, 8, 2, 3, 128, 128, &mut grid);
        let lum = |v: &Vec<u8>, y: usize| v[(y * 128 + 5) * 4] as u32;
        assert_eq!(lum(&sharp, 0), lum(&sharp, 15));
        assert!(lum(&scan, 15) < lum(&scan, 2), "the bottom of a source row is darker than its top");
        let dark = (0..16).filter(|&y| lum(&grid, y) < 150).count();
        assert!(dark >= 1 && dark < 16, "a thin line, not a wash");
        // too small for the effect: same as sharp
        let mut tiny_sharp = Vec::new();
        let mut tiny_scan = Vec::new();
        compose(&src, 8, 8, 2, 0, 10, 10, &mut tiny_sharp);
        compose(&src, 8, 8, 2, 2, 10, 10, &mut tiny_scan);
        assert_eq!(tiny_sharp, tiny_scan);
    }

    #[test]
    fn bad_input_never_panics() {
        let mut out = Vec::new();
        compose(&[], 0, 0, 0, 0, 800, 480, &mut out);
        compose(&[1, 2, 3], 4, 4, 1, 1, 800, 480, &mut out);
        compose(&checker(2, 2), 2, 2, 9, 9, 3, 3, &mut out);
        assert_eq!(out.len(), 3 * 3 * 4);
        assert_eq!(luma(&[]), 0.0);
        assert!(luma(&checker(64, 64)) > 0.3);
    }
}
