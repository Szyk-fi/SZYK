//! Liquid Light on the 4K viewer: the projector's picture, full screen, nothing else.
//!
//! The projector sends a 320x180 preview; the viewer canvas is 1920x1080 (2x to the 4K output), so
//! the picture is enlarged 6x. Nearest-neighbour would show blocks, so this interpolates bilinearly
//! (fixed point, no allocation). The fluid is soft by nature, so the interpolation costs nothing
//! visible; a sharper picture needs the projector to render at a higher preview size.
use crate::viewer::{ViewerFrame, HEIGHT, WIDTH};

/// Draws an RGB8 `src_w` x `src_h` picture across the whole canvas.
pub fn draw(frame: &mut ViewerFrame, rgb: &[u8], src_w: usize, src_h: usize) {
    if src_w < 2 || src_h < 2 || rgb.len() < src_w * src_h * 3 {
        frame.clear(0);
        return;
    }
    const FRAC: u32 = 8; // 8 fractional bits are plenty for a 6x enlargement
    let px = frame.pixels_mut();
    // Pixel centres: the output sample position maps to (x + 0.5) * src/dst - 0.5.
    let map = |o: usize, dst: usize, src: usize| -> (usize, usize, u32) {
        let pos = (((o as u64 * 2 + 1) * src as u64) << FRAC) / (dst as u64 * 2);
        let pos = pos.saturating_sub(1 << (FRAC - 1)) as u32;
        let i = (pos >> FRAC) as usize;
        (i.min(src - 1), (i + 1).min(src - 1), pos & ((1 << FRAC) - 1))
    };
    let xs: Vec<(usize, usize, u32)> = (0..WIDTH).map(|x| map(x, WIDTH, src_w)).collect();
    for y in 0..HEIGHT {
        let (y0, y1, fy) = map(y, HEIGHT, src_h);
        let (r0, r1) = (&rgb[y0 * src_w * 3..][..src_w * 3], &rgb[y1 * src_w * 3..][..src_w * 3]);
        let out = &mut px[y * WIDTH..][..WIDTH];
        for (o, &(x0, x1, fx)) in out.iter_mut().zip(&xs) {
            let mut c = 0u32;
            for ch in 0..3 {
                let top = r0[x0 * 3 + ch] as u32 * ((1 << FRAC) - fx) + r0[x1 * 3 + ch] as u32 * fx;
                let bot = r1[x0 * 3 + ch] as u32 * ((1 << FRAC) - fx) + r1[x1 * 3 + ch] as u32 * fx;
                let v = (top * ((1 << FRAC) - fy) + bot * fy) >> (2 * FRAC);
                c = (c << 8) | v.min(255);
            }
            *o = c;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solid_picture_stays_solid_and_fills_the_canvas() {
        let mut f = ViewerFrame::new();
        let src: Vec<u8> = (0..320 * 180).flat_map(|_| [200u8, 100, 50]).collect();
        draw(&mut f, &src, 320, 180);
        for &(x, y) in &[(0, 0), (WIDTH - 1, 0), (0, HEIGHT - 1), (WIDTH - 1, HEIGHT - 1), (960, 540)] {
            assert_eq!(f.pixels()[y * WIDTH + x], 0xC86432);
        }
    }

    #[test]
    fn edge_is_smooth_not_blocky() {
        // Left half black, right half white: the 6x enlargement must pass through grey.
        let src: Vec<u8> = (0..4 * 2).flat_map(|i| if i % 4 < 2 { [0u8; 3] } else { [255u8; 3] }).collect();
        let mut f = ViewerFrame::new();
        draw(&mut f, &src, 4, 2);
        let row = &f.pixels()[0..WIDTH];
        let grey = row.iter().filter(|&&p| { let g = p & 0xFF; g > 20 && g < 235 }).count();
        assert!(grey > 100, "only {grey} intermediate pixels");
        assert!(row.windows(2).all(|w| (w[1] & 0xFF) >= (w[0] & 0xFF)), "monotone across the edge");
    }

    #[test]
    fn bad_input_clears_instead_of_panicking() {
        let mut f = ViewerFrame::new();
        f.clear(0xFFFFFF);
        draw(&mut f, &[1, 2, 3], 320, 180);
        assert_eq!(f.pixels()[0], 0);
    }
}
