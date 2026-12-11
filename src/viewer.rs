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

/// How many 4K outputs the SoC drives besides the built-in 1080p panel (the panel is a separate,
/// third display: `display::PANEL_*`). Each output has its own mode and its own frame.
pub const OUTPUTS: usize = 2;

/// What an extra output shows.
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

/// The two 4K outputs together: one mode and one frame each, rendered from the active app.
pub struct ViewerSet {
    pub modes: [ViewerMode; OUTPUTS],
    frames: [ViewerFrame; OUTPUTS],
}

impl ViewerSet {
    pub fn new() -> Self {
        Self { modes: [ViewerMode::Off; OUTPUTS], frames: [ViewerFrame::new(), ViewerFrame::new()] }
    }

    /// Draws every output that is on and says which ones are live (an output that is off keeps its old pixels).
    /// `Follow` asks the app for its design for that output (`App::viewer_draw_output`) and mirrors the
    /// panel's screen when the app has none, so every app works on both outputs without doing anything.
    pub fn render(&mut self, app: &mut dyn crate::app::App, screen: &FrameBuffer) -> [bool; OUTPUTS] {
        let mut live = [false; OUTPUTS];
        for i in 0..OUTPUTS {
            let frame = &mut self.frames[i];
            live[i] = match self.modes[i] {
                ViewerMode::Off => false,
                ViewerMode::Mirror => { frame.mirror(screen); true }
                ViewerMode::Follow => {
                    if !app.viewer_draw_output(i, frame) { frame.mirror(screen); }
                    true
                }
            };
        }
        live
    }

    pub fn frame_mut(&mut self, output: usize) -> &mut ViewerFrame {
        &mut self.frames[output]
    }
}

impl Default for ViewerSet {
    fn default() -> Self {
        Self::new()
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

    struct Plain;
    impl crate::app::App for Plain {
        fn tick(&mut self, _: &crate::app::Input) {}
        fn draw(&mut self, _: &mut FrameBuffer) {}
    }

    #[test]
    fn two_outputs_are_independent() {
        let mut set = ViewerSet::new();
        let fb = FrameBuffer::new();
        assert_eq!(set.render(&mut Plain, &fb), [false, false]);
        set.modes = [ViewerMode::Follow, ViewerMode::Off];
        assert_eq!(set.render(&mut Plain, &fb), [true, false]);
        set.modes = [ViewerMode::Mirror, ViewerMode::Follow];
        assert_eq!(set.render(&mut Plain, &fb), [true, true]);
        assert_eq!(OUTPUTS, 2);
    }
}
