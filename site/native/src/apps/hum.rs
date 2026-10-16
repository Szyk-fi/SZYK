use crate::display::FrameBuffer;use embedded_graphics::pixelcolor::Rgb565;use super::kids_kit::{self as kit,Size2};
pub fn ai_header(fb: &mut FrameBuffer, title: &str, bg: Rgb565) {
    kit::rect(fb, 0, 0, 640, 30, bg);
    kit::text(fb, title, 12, 7, Size2::Medium, kit::WHITE, -1);
    let tw = kit::text_width(title, Size2::Medium);
    kit::round_rect(fb, 22 + tw, 7, 70, 16, 8, kit::rgb(70, 60, 140));
    kit::text(fb, "AI  NPU", 57 + tw, 9, Size2::Small, kit::WHITE, 0);
    kit::text(fb, "F1: home", 630, 9, Size2::Small, kit::blend(bg, kit::WHITE, 0.6), 1);
}
