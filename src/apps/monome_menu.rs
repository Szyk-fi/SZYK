//! Shared pieces of the Grid, Arc and Arc Knobs menus (R1 on each).
//!
//! The three apps draw their play views into the 640 x 360 frame (a plate with keys, rings of LEDs, knob faces);
//! their menus used to be a plain mono list. Each menu is now laid out as cells in the same material as its play
//! view, and the cells are also what a finger hits: one list of [`Hit`]s per menu is built from the same layout
//! the drawing uses, so a tap lands on what is shown. Every menu row stays a cell (D-pad and knobs still walk the
//! rows in order; a tap selects a row and, on a stepper, steps it). Touch zones are at least 29 frame pixels,
//! 36 px on the 800 x 480 panel.

use super::kids_kit::{self as kit, Size2};
use crate::display::FrameBuffer;
use embedded_graphics::pixelcolor::{Rgb565, RgbColor};
use std::f32::consts::TAU;

/// What a tap on a cell does to the menu row it belongs to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    /// Only selects the row.
    Select,
    /// Selects the row and steps its value by this much (the same as turning the knob).
    Step(i32),
    /// Selects the row and jumps straight to preset `n` (Grid's size tiles, Arc Knobs' bank chips).
    Preset(usize),
    /// Selects the row and sets it back to its default (the same as pressing the knob).
    Reset,
}

/// A touch zone in frame pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub row: usize,
    pub act: Act,
}

impl Hit {
    pub fn new(x: i32, y: i32, w: i32, h: i32, row: usize, act: Act) -> Hit {
        Hit { x, y, w, h, row, act }
    }
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x as f32 && py >= self.y as f32 && px < (self.x + self.w) as f32 && py < (self.y + self.h) as f32
    }
}

/// The topmost zone under a point: zones pushed later sit on top of earlier ones (a stepper's buttons over its cell).
pub fn hit_at(hits: &[Hit], px: f32, py: f32) -> Option<Hit> {
    hits.iter().rev().find(|h| h.contains(px, py)).copied()
}

/// A menu's colours. `ink` and `dim` are text, drawn on `bg` and on `plate`; `lit` is the bright key or LED colour.
#[derive(Clone, Copy)]
pub struct Pal {
    pub bg: Rgb565,
    pub plate: Rgb565,
    pub plate_hi: Rgb565,
    pub edge: Rgb565,
    pub ink: Rgb565,
    pub dim: Rgb565,
    pub accent: Rgb565,
    pub lit: Rgb565,
}

impl Pal {
    /// Every (text, ground) pair this palette puts on screen, for the contrast test.
    #[cfg(test)]
    pub fn text_pairs(&self) -> Vec<(&'static str, Rgb565, Rgb565)> {
        vec![
            ("ink on bg", self.ink, self.bg),
            ("dim on bg", self.dim, self.bg),
            ("ink on plate", self.ink, self.plate),
            ("dim on plate", self.dim, self.plate),
            ("ink on plate_hi", self.ink, self.plate_hi),
            ("accent on bg", self.accent, self.bg),
            ("accent on plate", self.accent, self.plate),
            ("bg on lit", self.bg, self.lit),
        ]
    }
}

fn lin(c: u8, max: f64) -> f64 {
    let v = (c as f64 / max).clamp(0.0, 1.0);
    if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

fn luminance(c: Rgb565) -> f64 {
    0.2126 * lin(c.r(), 31.0) + 0.7152 * lin(c.g(), 63.0) + 0.0722 * lin(c.b(), 31.0)
}

/// WCAG contrast ratio of two panel colours.
pub fn contrast(a: Rgb565, b: Rgb565) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// `s` cut to fit `px` pixels at `size`, with two dots where it was cut.
pub fn fit(s: &str, px: i32, size: Size2) -> String {
    let cw = kit::text_width("W", size).max(1);
    let n = (px / cw).max(1) as usize;
    if s.chars().count() <= n {
        s.to_string()
    } else if n <= 2 {
        s.chars().take(n).collect()
    } else {
        let mut t: String = s.chars().take(n - 2).collect();
        t.push_str("..");
        t
    }
}

/// A soft cell with a one pixel rim.
pub fn cell(f: &mut FrameBuffer, x: i32, y: i32, w: i32, h: i32, r: u32, fill: Rgb565, edge: Rgb565) {
    kit::round_rect(f, x, y, w, h, r, edge);
    kit::round_rect(f, x + 1, y + 1, w - 2, h - 2, r.saturating_sub(1), fill);
}

/// The focus frame around the selected cell.
pub fn focus(f: &mut FrameBuffer, x: i32, y: i32, w: i32, h: i32, r: u32, c: Rgb565) {
    kit::outline(f, x - 2, y - 2, w + 4, h + 4, r + 2, 2, c);
}

/// A [-] or [+] button.
pub fn step_button(f: &mut FrameBuffer, x: i32, y: i32, w: i32, h: i32, plus: bool, pal: &Pal) {
    cell(f, x, y, w, h, 4, pal.plate_hi, pal.edge);
    let (cx, cy) = (x + w / 2, y + h / 2);
    kit::line(f, cx - 5, cy, cx + 5, cy, 2, pal.ink);
    if plus {
        kit::line(f, cx, cy - 5, cx, cy + 5, 2, pal.ink);
    }
}

/// A ring of `n` LED dots starting at the top and going clockwise, the first `frac` of it lit.
#[allow(clippy::too_many_arguments)]
pub fn led_ring(f: &mut FrameBuffer, cx: i32, cy: i32, r: f32, frac: f32, n: usize, dot: i32, on: Rgb565, off: Rgb565) {
    let lit = (frac.clamp(0.0, 1.0) * n as f32).round() as usize;
    for i in 0..n {
        let a = i as f32 / n as f32 * TAU;
        let (x, y) = (cx as f32 + r * a.sin(), cy as f32 - r * a.cos());
        kit::circle(f, x.round() as i32, y.round() as i32, dot, if i < lit { on } else { off });
    }
}

/// A screw head.
pub fn screw(f: &mut FrameBuffer, x: i32, y: i32, c: Rgb565) {
    kit::circle(f, x, y, 2, c);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_topmost_zone_wins_and_edges_are_half_open() {
        let hits = [Hit::new(0, 0, 100, 40, 3, Act::Select), Hit::new(0, 0, 30, 40, 3, Act::Step(-1)), Hit::new(70, 0, 30, 40, 3, Act::Step(1))];
        assert_eq!(hit_at(&hits, 10.0, 10.0).unwrap().act, Act::Step(-1));
        assert_eq!(hit_at(&hits, 50.0, 10.0).unwrap().act, Act::Select);
        assert_eq!(hit_at(&hits, 99.5, 10.0).unwrap().act, Act::Step(1));
        assert!(hit_at(&hits, 100.0, 10.0).is_none());
    }

    #[test]
    fn contrast_maths_matches_the_wcag_extremes() {
        let black = Rgb565::new(0, 0, 0);
        let white = Rgb565::new(31, 63, 31);
        assert!((contrast(black, white) - 21.0).abs() < 0.01);
        assert!((contrast(white, white) - 1.0).abs() < 0.001);
    }

    #[test]
    fn fit_cuts_with_two_dots() {
        assert_eq!(fit("abcdefghij", 48, Size2::Small), "abcdef..");
        assert_eq!(fit("abcdefghij", 36, Size2::Small), "abcd..");
        assert_eq!(fit("abc", 36, Size2::Small), "abc");
    }
}
