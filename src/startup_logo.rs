//! Startup-sequence logos -- pre-thresholded 1bpp bitmaps, same
//! reasoning as `spleen_fonts.rs`: real firmware blits a fixed
//! pre-rendered bitmap, not a rasterized SVG, so the conversion from
//! the source vector artwork (SZYK: `assets/brand/szyk-logo.svg`; ROVE:
//! `assets/svg_src/rove_logo.svg`; both via `assets/svg_src/make_logos.py`)
//! happens once, here, not at runtime.

use crate::display::FrameBuffer;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::Pixel;

/// A single pre-converted 1bpp bitmap logo.
pub struct Logo {
    pub width: i32,
    pub height: i32,
    bytes_per_row: i32,
    bits: &'static [u8],
}

impl Logo {
    /// Draws the logo with its top-left corner at `(x, y)` in
    /// `color`; unlit pixels are left untouched (the caller's own
    /// background shows through), same "transparent everywhere else"
    /// behavior text glyphs already have.
    pub fn draw(&self, fb: &mut FrameBuffer, x: i32, y: i32, color: Rgb565) {
        let mut pixels = Vec::new();
        for row in 0..self.height {
            for col in 0..self.width {
                let byte_i = (row * self.bytes_per_row + col / 8) as usize;
                let bit_i = 7 - (col % 8);
                let lit = self.bits.get(byte_i).map(|b| (b >> bit_i) & 1 != 0).unwrap_or(false);
                if lit {
                    pixels.push(Pixel(Point::new(x + col, y + row), color));
                }
            }
        }
        fb.draw_iter(pixels).ok();
    }

    /// Draws itself centered on the real screen.
    pub fn draw_centered(&self, fb: &mut FrameBuffer, color: Rgb565) {
        let x = (crate::display::WIDTH as i32 - self.width) / 2;
        let y = (crate::display::HEIGHT as i32 - self.height) / 2;
        self.draw(fb, x, y, color);
    }
}

/// The parent brand, shown first in the boot sequence (see os.rs). Rasterised from the owner's artwork,
/// `assets/brand/szyk-logo.svg` (viewBox 432.7 x 100.22, so 600 x 139), by `assets/svg_src/make_logos.py`.
pub const SZYK: Logo = Logo {
    width: 600,
    height: 139,
    bytes_per_row: (600 + 7) / 8,
    bits: include_bytes!("../assets/raw/szyk_logo.raw"),
};

/// The product/device name, shown second in the boot sequence.
pub const ROVE: Logo = Logo {
    width: 600,
    height: 141,
    bytes_per_row: (600 + 7) / 8,
    bits: include_bytes!("../assets/raw/rove_logo.raw"),
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display;

    /// Each logo's declared `width`/`height` must actually match its
    /// embedded raw file's real size -- if someone reruns a
    /// `convert_*.py` script at a different target size and forgets
    /// to update the matching `Logo` here, every row would read from
    /// the wrong offset (the classic "stride mismatch" bug: the image
    /// wouldn't just be cropped, it'd visibly skew/tear diagonally),
    /// not just fail to compile.
    #[test]
    fn logo_dimensions_match_their_embedded_raw_files() {
        for (name, logo) in [("SZYK", &SZYK), ("ROVE", &ROVE)] {
            assert_eq!(
                logo.bits.len(),
                (logo.bytes_per_row * logo.height) as usize,
                "{name}'s width/height don't match its .raw file's actual size -- re-check them against the convert script's last output"
            );
        }
    }

    /// Drawing must actually paint something (not silently no-op),
    /// centered on the real screen size it's meant for, and must not
    /// panic when partially or fully off-screen (dragging/testing at
    /// an odd position shouldn't be able to crash the boot screen).
    #[test]
    fn each_logo_draws_something_when_centered_and_does_not_panic_off_screen() {
        for logo in [&SZYK, &ROVE] {
            let mut fb = FrameBuffer::new();
            logo.draw_centered(&mut fb, Rgb565::WHITE);
            let lit = fb.buffer().iter().filter(|&&p| p != 0).count();
            assert!(lit > 500, "expected the centered logo to paint a substantial number of pixels, got {lit}");

            let mut fb2 = FrameBuffer::new();
            logo.draw(&mut fb2, -200, -200, Rgb565::WHITE); // mostly off the top-left
            logo.draw(&mut fb2, display::WIDTH as i32 - 50, display::HEIGHT as i32 - 50, Rgb565::WHITE); // mostly off the bottom-right
        }
    }

    /// The SZYK artwork lives in one file, `assets/brand/szyk-logo.svg`; the Slint constant (`szyk_logo.slint`, used by
    /// the boot screen's vector Path) and the site copies must carry exactly its path data and viewBox, and the boot
    /// bitmap must have its aspect ratio.
    #[test]
    fn szyk_logo_is_one_artwork_everywhere() {
        fn path_d(svg: &str) -> String {
            let i = svg.find(" d=\"").expect("a path") + 4;
            svg[i..i + svg[i..].find('"').unwrap()].to_string()
        }
        let brand = include_str!("../assets/brand/szyk-logo.svg");
        let d = path_d(brand);
        assert!(brand.contains("viewBox=\"0 0 432.7 100.22\""), "the brand file's viewBox");
        let slint = include_str!("../examples/slint_common/szyk_logo.slint");
        assert!(slint.contains(&format!("commands: \"{d}\";")), "szyk_logo.slint must hold the brand file's path data");
        assert!(slint.contains("view-width: 432.7;") && slint.contains("view-height: 100.22;"));
        for site in [
            include_str!("../site/assets/szyk-logo-light.svg"),
            include_str!("../site/assets/szyk-logo-dark.svg"),
            include_str!("../site/assets/szyk-console-wordmark-light.svg"),
            include_str!("../site/assets/szyk-console-wordmark-dark.svg"),
        ] {
            assert_eq!(path_d(site), d, "a site copy of the SZYK logo has other path data");
            assert!(site.contains("viewBox=\"0 0 432.7 100.22\""));
        }
        let ratio = SZYK.width as f64 / SZYK.height as f64;
        assert!((ratio - 432.7 / 100.22).abs() < 0.03, "boot bitmap aspect {ratio}");
        // The bitmap must actually hold the wordmark: a good share of lit pixels.
        let lit: u32 = SZYK.bits.iter().map(|b| b.count_ones()).sum();
        let share = lit as f64 / (SZYK.width * SZYK.height) as f64;
        assert!(share > 0.4 && share < 0.75, "lit share {share}");
    }
}
