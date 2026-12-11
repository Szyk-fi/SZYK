//! The second viewer: the ROVE's SoC can drive a 4K display or projector in
//! addition to the built-in 1080p panel, which turns the device into a
//! portable studio (clips, waveforms, visualisers on a wall while the small
//! screen stays the control surface).
//!
//! Apps draw to the viewer on a 1920x1080 logical canvas that is scaled 2x to
//! the 3840x2160 output, the same trick `display` uses (640x360 at 3x to the
//! panel). An app that has nothing special for the viewer just gets its
//! normal screen mirrored (`ViewerFrame::mirror`), so every app works on a
//! second display from day one; full-screen designs are added per app later
//! through `App::viewer_draw`.

use crate::display::FrameBuffer;

/// Logical canvas apps draw on.
pub const WIDTH: usize = 1920;
pub const HEIGHT: usize = 1080;
/// Physical 4K output; `OUTPUT_SCALE` x the logical canvas.
pub const OUTPUT_WIDTH: usize = 3840;
pub const OUTPUT_HEIGHT: usize = 2160;
pub const OUTPUT_SCALE: usize = OUTPUT_WIDTH / WIDTH;

/// What the second output shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ViewerMode {
    /// No second display in use.
    #[default]
    Off,
    /// The active app's own `viewer_draw`, falling back to a mirror of its screen.
    Follow,
    /// Always a mirror of the built-in panel.
    Mirror,
}

/// A 0x00RRGGBB logical-canvas frame for the viewer.
pub struct ViewerFrame {
    pixels: Vec<u32>,
    output: Vec<u32>,
}

impl ViewerFrame {
    pub fn new() -> Self {
        Self { pixels: vec![0; WIDTH * HEIGHT], output: Vec::new() }
    }

    pub fn clear(&mut self, rgb: u32) {
        self.pixels.fill(rgb);
    }

    pub fn pixels_mut(&mut self) -> &mut [u32] {
        &mut self.pixels
    }

    pub fn pixels(&self) -> &[u32] {
        &self.pixels
    }

    pub fn set(&mut self, x: usize, y: usize, rgb: u32) {
        if x < WIDTH && y < HEIGHT {
            self.pixels[y * WIDTH + x] = rgb;
        }
    }

    /// Mirror the app's 640x360 screen at 3x, the fallback for apps without a viewer design.
    pub fn mirror(&mut self, fb: &FrameBuffer) {
        let src = fb.buffer();
        let k = WIDTH / crate::display::WIDTH;
        for y in 0..HEIGHT {
            let row = &src[(y / k) * crate::display::WIDTH..][..crate::display::WIDTH];
            let out = &mut self.pixels[y * WIDTH..][..WIDTH];
            for (x, px) in out.iter_mut().enumerate() {
                *px = row[x / k];
            }
        }
    }

    /// The 3840x2160 image for the output, reusing one allocation.
    pub fn output_buffer(&mut self) -> &[u32] {
        self.output.resize(OUTPUT_WIDTH * OUTPUT_HEIGHT, 0);
        for y in 0..OUTPUT_HEIGHT {
            let row = &self.pixels[(y / OUTPUT_SCALE) * WIDTH..][..WIDTH];
            let out = &mut self.output[y * OUTPUT_WIDTH..][..OUTPUT_WIDTH];
            for (x, px) in out.iter_mut().enumerate() {
                *px = row[x / OUTPUT_SCALE];
            }
        }
        &self.output
    }
}

impl Default for ViewerFrame {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scales_are_whole_numbers() {
        assert_eq!(WIDTH % crate::display::WIDTH, 0);
        assert_eq!(HEIGHT / crate::display::HEIGHT, WIDTH / crate::display::WIDTH);
        assert_eq!(OUTPUT_WIDTH % WIDTH, 0);
        assert_eq!(OUTPUT_HEIGHT, HEIGHT * OUTPUT_SCALE);
        assert_eq!(crate::display::PANEL_WIDTH, crate::display::WIDTH * 3);
        assert_eq!(crate::display::PANEL_HEIGHT, crate::display::HEIGHT * 3);
    }

    #[test]
    fn mirror_and_output_keep_the_corners() {
        let mut fb = FrameBuffer::new();
        fb.buffer(); // blank is fine; the mirror must still be full size
        let mut v = ViewerFrame::new();
        v.clear(0x123456);
        v.mirror(&fb);
        assert_eq!(v.pixels().len(), WIDTH * HEIGHT);
        v.set(WIDTH - 1, HEIGHT - 1, 0xABCDEF);
        let out = v.output_buffer();
        assert_eq!(out.len(), OUTPUT_WIDTH * OUTPUT_HEIGHT);
        assert_eq!(out[OUTPUT_WIDTH * OUTPUT_HEIGHT - 1], 0xABCDEF);
        assert_eq!(out[0], 0);
    }
}
