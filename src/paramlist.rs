//! A small, reusable scrollable settings list: one control moves the
//! selection, another edits the selected item's value. Built for
//! Plaits once its parameter count grew past what fits as individual
//! on-screen fields; any app with more than a handful of adjustable
//! values can reuse this instead of hand-rolling navigation.

use crate::display::FrameBuffer;
use crate::spleen_fonts::SPLEEN_8X16;
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{CornerRadii, PrimitiveStyle, Rectangle, RoundedRectangle};
use embedded_graphics::text::Text;

/// This list's one shared accent -- every app's menu goes through
/// here, so this is the single place to change to shift the whole
/// device's palette at once, rather than each app tuning its own
/// green. Picked to match the UI mockup worked out separately.
pub const ACCENT: Rgb565 = Rgb565::new(11, 59, 15);
/// The selected row's highlight chip -- a dark, muted tint of
/// `ACCENT` rather than true alpha blending (Rgb565 has no alpha to
/// blend with), approximating the mockup's translucent highlight
/// over a near-black screen. Shared with the launcher's own selected-
/// row highlight (see `os.rs`'s `draw_launcher`) so the very first
/// screen someone sees matches every app's menu instead of using its
/// own leftover placeholder style.
pub const SELECTED_CHIP_BG: Rgb565 = Rgb565::new(3, 11, 3);

pub struct ParamList {
    pub selected: usize,
    /// Accumulates raw ticks between actual moves -- see `navigate`.
    accum: i32,
}

impl ParamList {
    pub fn new() -> Self {
        Self {
            selected: 0,
            accum: 0,
        }
    }

    /// Moves the selection by one row once `ticks_per_step` raw ticks
    /// have accumulated in the same direction -- deliberately a discrete
    /// step per some number of detents, not a scaled analog sweep (a
    /// magnitude-scaled version of this is what caused Engine/Chord Type
    /// to "fly" wildly from a single burst of MIDI ticks). `ticks_per_step`
    /// is the adjustable "list nav speed": 1 = a step per tick (fastest),
    /// higher = more deliberate/slower.
    pub fn navigate(&mut self, delta: i32, len: usize, ticks_per_step: i32) {
        if len == 0 || delta == 0 {
            return;
        }
        let ticks_per_step = ticks_per_step.max(1);
        // A direction reversal shouldn't require unwinding a stale
        // accumulation from the other direction first.
        if (delta > 0 && self.accum < 0) || (delta < 0 && self.accum > 0) {
            self.accum = 0;
        }
        self.accum += delta.signum();
        if self.accum.abs() >= ticks_per_step {
            if self.accum > 0 {
                self.selected = (self.selected + 1) % len;
            } else {
                self.selected = (self.selected + len - 1) % len;
            }
            self.accum = 0;
        }
    }

    /// Applies encoder ticks and discrete button steps through separate paths.
    pub fn navigate_input(&mut self, input: &crate::app::Input, len: usize, ticks_per_step: i32) {
        if let Some(row) = input.controller_row {
            self.selected = row.min(len.saturating_sub(1));
            self.accum = 0;
        } else {
            self.navigate(input.knob1, len, ticks_per_step);
            self.navigate_steps(input.navigation_steps, len);
        }
    }

    /// A button action always moves a complete row, even at slow encoder settings.
    pub fn navigate_steps(&mut self, steps: i32, len: usize) {
        if len == 0 || steps == 0 { return; }
        self.accum = 0;
        self.selected = (self.selected as i64 + steps as i64).rem_euclid(len as i64) as usize;
    }

    /// Clamps `selected` to `len` and returns the `visible`-row window
    /// around it, keeping the selection centered instead of only
    /// nudging just enough to keep it on screen -- pins to the top
    /// while near the start of the list (nothing to center yet),
    /// keeps the selection mid-window while scrolling through the
    /// middle (so upcoming rows stay visible below it), and pins to
    /// the bottom near the end (so the last real rows fill the window
    /// instead of leaving blank space). Every app's menu uses this,
    /// same as the home/launcher list. A pure computed window (no
    /// stored scroll position), so any caller can call it as often as
    /// it likes without the two staying in sync.
    pub fn centered_scroll_window(&self, visible: usize, len: usize) -> (usize, usize) {
        if len == 0 || visible == 0 {
            return (0, 0);
        }
        if len <= visible {
            return (0, len);
        }
        let selected = self.selected.min(len - 1);
        let half = visible / 2;
        let start = if selected <= half {
            0
        } else if selected >= len - (visible - half) {
            len - visible
        } else {
            selected - half
        };
        (start, start + visible)
    }

    /// Draws `rows` (name, value) starting at (x, y), `row_h` apart,
    /// showing at most `visible` at once and scrolling to keep the
    /// selection on screen. Uses this shared list's one device-wide
    /// palette -- see `draw_themed` for an app that wants its own.
    pub fn draw(
        &mut self,
        fb: &mut FrameBuffer,
        x: i32,
        y: i32,
        row_h: i32,
        visible: usize,
        rows: &[(String, String)],
    ) {
        self.draw_themed(fb, x, y, row_h, visible, rows, ACCENT, Rgb565::new(18, 36, 18), SELECTED_CHIP_BG);
    }

    /// Same as `draw`, but with the accent/dim/selected-chip colors
    /// passed in instead of this module's shared device-wide default
    /// -- lets one app (e.g. Anemone's own botanical palette) have a
    /// visually distinct menu that still matches its own on-screen
    /// personality, without changing every other app's list.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_themed(
        &mut self,
        fb: &mut FrameBuffer,
        x: i32,
        y: i32,
        row_h: i32,
        visible: usize,
        rows: &[(String, String)],
        accent_color: Rgb565,
        dim_color: Rgb565,
        chip_bg: Rgb565,
    ) {
        if rows.is_empty() {
            return;
        }
        if self.selected >= rows.len() {
            self.selected = rows.len() - 1;
        }
        let (start, end) = self.centered_scroll_window(visible, rows.len());

        let accent = MonoTextStyle::new(&SPLEEN_8X16, accent_color);
        let dim = MonoTextStyle::new(&SPLEEN_8X16, dim_color);

        for (row_i, idx) in (start..end).enumerate() {
            let (name, value) = &rows[idx];
            let yy = y + row_i as i32 * row_h;
            let marker = if idx == self.selected { ">" } else { " " };
            let text = format!("{marker} {name}: {value}");

            if idx == self.selected {
                // A snug highlight chip behind just this row's text
                // (sized from the font's own fixed advance, not a
                // fixed guess), rather than only recoloring the text
                // -- matches the selected-row treatment in the UI
                // mockup this palette was pulled from.
                let text_w = text.chars().count() as u32 * SPLEEN_8X16.character_size.width;
                let chip = Rectangle::new(Point::new(x - 3, yy - 13), Size::new(text_w + 6, 19));
                RoundedRectangle::new(chip, CornerRadii::new(Size::new(3, 3)))
                    .into_styled(PrimitiveStyle::with_fill(chip_bg))
                    .draw(fb)
                    .ok();
            }

            let style = if idx == self.selected { accent } else { dim };
            Text::new(&text, Point::new(x, yy), style).draw(fb).ok();
        }

        if start > 0 {
            Text::new("^ more", Point::new(x, y - row_h), dim).draw(fb).ok();
        }
        if end < rows.len() {
            let yy = y + visible as i32 * row_h;
            Text::new("v more", Point::new(x, yy), dim).draw(fb).ok();
        }
    }
}

/// A touch on a settings row, as the shell hands it to the app: `row` is the row's place in the WHOLE
/// list (not in the window on screen: a window re-centres as the selection moves, so an index into it goes
/// stale between the finger's first move and the next frame, which made a drag jump to a neighbour).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowTouch {
    pub row: i32,
    /// Value clicks (a drag), 0 for a tap, `TOUCH_SELECT` for a move of the selection only (scroll rail, page).
    pub delta: i32,
    /// A tap on a row that was on screen: select it and press it.
    pub activate: bool,
}

pub const TOUCH_SELECT: i32 = i32::MIN;

impl RowTouch {
    /// The touch on screen row `shown` of a window that starts at list row `top`.
    pub fn on_screen(top: i32, shown: i32, delta: i32) -> Self {
        RowTouch { row: top + shown, delta, activate: delta == 0 && shown >= 0 }
    }
    /// Select list row `row` and nothing else.
    pub fn select(row: i32) -> Self {
        RowTouch { row, delta: TOUCH_SELECT, activate: false }
    }
    /// Two touches before one frame ran become one: clicks on the same row add up, and two taps are one
    /// press (the old single slot dropped all but the last, and a drag lost its clicks).
    pub fn merge(prev: Option<RowTouch>, new: RowTouch) -> RowTouch {
        match prev {
            Some(p) if p.row == new.row && p.delta != TOUCH_SELECT && new.delta != TOUCH_SELECT => {
                RowTouch { row: new.row, delta: p.delta.saturating_add(new.delta), activate: p.activate || new.activate }
            }
            _ => new,
        }
    }
    /// Navigation steps from the app's selected list row to this one.
    pub fn steps_from(&self, selected: usize) -> i32 {
        self.row - selected as i32
    }
}

/// A slider being dragged on a row whose value the app changes only in its own steps: the shell nudges the
/// app (`adjust_setting` / the knob) until the fraction it reads (`RowShape`) equals where the finger is.
/// Shared by the full-width menu and the node view's page, so both behave alike.
///
/// It never jumps: the first nudge is ONE step (that measures what a step is worth: a 0.5% step and a 25%
/// step both start the same way), later nudges are sized from the measured step, and it stops within half
/// a step of the finger instead of hunting across it.
#[derive(Clone, Debug, PartialEq)]
pub struct SlideCtl {
    pub target: f32,
    gain: f32,
    last: Option<(f32, i32)>,
    stall: u32,
}

impl SlideCtl {
    pub fn new(target: f32) -> Self {
        SlideCtl { target: target.clamp(0.0, 1.0), gain: 0.02, last: None, stall: 0 }
    }
    /// The finger moved: aim at the new fraction (what was learnt about the step is kept).
    pub fn retarget(&mut self, target: f32) {
        self.target = if target.is_finite() { target.clamp(0.0, 1.0) } else { self.target };
        self.stall = 0;
    }
    /// The fraction the app reads now is `cur`: how many steps to apply (a signed count), or `None` when the
    /// value is where the finger is, or the app does not follow.
    pub fn step(&mut self, cur: f32) -> Option<i32> {
        if let Some((before, steps)) = self.last {
            let moved = cur - before;
            if steps != 0 && moved.abs() > 1e-4 {
                self.gain = (moved / steps as f32).abs().clamp(1e-4, 0.5);
                self.stall = 0;
            } else {
                self.stall += 1;
            }
        }
        let diff = self.target - cur;
        if diff.abs() < 0.006 || self.stall >= 4 {
            return None;
        }
        let sign = if diff > 0.0 { 1 } else { -1 };
        let steps = if self.last.is_none() {
            sign
        } else {
            // Within half a step the value is as close as the app can get.
            if diff.abs() < self.gain * 0.5 { return None; }
            ((diff / self.gain).round() as i32).clamp(-60, 60)
        };
        let steps = if steps == 0 { sign } else { steps };
        self.last = Some((cur, steps));
        Some(steps)
    }
}

/// Where a relative slider drag puts the value: it started at `v0` under a finger at `x0` and the finger is at
/// `x` on a track `track` pixels long. Every pixel counts from the press (no dead zone is subtracted, so the first
/// pixels of a drag are not lost), and nothing moves until the finger does (no jump on touch).
pub fn drag_value(v0: f32, x0: f32, x: f32, track: f32) -> f32 {
    if track <= 1.0 || !x.is_finite() { return v0.clamp(0.0, 1.0); }
    (v0 + (x - x0) / track).clamp(0.0, 1.0)
}

#[cfg(test)]
mod slide_tests {
    use super::*;

    /// An app whose setting moves `per_step` of its range for each click and keeps `n` positions.
    struct Fake { pos: i32, n: i32 }
    impl Fake {
        fn frac(&self) -> f32 { self.pos as f32 / (self.n - 1) as f32 }
        fn click(&mut self, steps: i32) { self.pos = (self.pos + steps).clamp(0, self.n - 1); }
    }

    fn run(app: &mut Fake, ctl: &mut SlideCtl, frames: usize) -> Vec<f32> {
        let mut seen = vec![app.frac()];
        for _ in 0..frames {
            match ctl.step(app.frac()) { Some(s) => app.click(s), None => break }
            seen.push(app.frac());
        }
        seen
    }

    #[test]
    fn the_first_nudge_is_one_step_whatever_a_step_is_worth() {
        for n in [5, 21, 101, 1001] {
            let mut app = Fake { pos: (n - 1) / 2, n };
            let start = app.frac();
            let mut ctl = SlideCtl::new(start + 0.2);
            let first = ctl.step(app.frac()).unwrap();
            assert_eq!(first, 1, "the first nudge measures one step ({n} positions)");
            app.click(first);
            assert!((app.frac() - start).abs() <= 1.0 / (n - 1) as f32 + 1e-6, "one click moved one position");
        }
    }

    #[test]
    fn it_lands_on_the_finger_without_running_past_it() {
        for n in [5, 11, 101, 1001] {
            for target in [0.0f32, 0.13, 0.5, 0.77, 1.0] {
                let mut app = Fake { pos: (n - 1) / 2, n };
                let mut ctl = SlideCtl::new(target);
                let seen = run(&mut app, &mut ctl, 400);
                let half_step = 0.5 / (n - 1) as f32;
                assert!((app.frac() - target).abs() <= half_step.max(0.006) + 1e-4, "{n} positions, target {target}: ended at {}", app.frac());
                // Monotone toward the target: it may stop short or on it but never crosses and comes back more than a step.
                let from = seen[0];
                let overshoot = seen.iter().map(|v| if target >= from { (v - target).max(0.0) } else { (target - v).max(0.0) }).fold(0.0f32, f32::max);
                assert!(overshoot <= 1.5 / (n - 1) as f32 + 0.01, "{n} positions, target {target}: overshot by {overshoot}");
            }
        }
    }

    #[test]
    fn an_app_that_does_not_follow_gives_up() {
        let mut ctl = SlideCtl::new(0.9);
        let mut n = 0;
        while ctl.step(0.3).is_some() { n += 1; assert!(n < 20, "it keeps pushing an app that does not move"); }
    }

    #[test]
    fn retargeting_keeps_what_it_learnt() {
        let mut app = Fake { pos: 0, n: 101 };
        let mut ctl = SlideCtl::new(0.3);
        run(&mut app, &mut ctl, 100);
        ctl.retarget(0.6);
        let before = app.pos;
        let s = ctl.step(app.frac()).unwrap();
        assert!(s > 5, "the second target is reached in big strides, not one click at a time ({s})");
        app.click(s);
        assert!(app.pos > before);
    }

    #[test]
    fn a_drag_is_relative_to_the_press() {
        // Touching the track at the far end does not move the value.
        assert_eq!(drag_value(0.25, 300.0, 300.0, 400.0), 0.25);
        // Every pixel counts from the press.
        assert!((drag_value(0.25, 300.0, 340.0, 400.0) - 0.35).abs() < 1e-6);
        assert!((drag_value(0.25, 300.0, 260.0, 400.0) - 0.15).abs() < 1e-6);
        // The ends hold.
        assert_eq!(drag_value(0.9, 0.0, 1000.0, 400.0), 1.0);
        assert_eq!(drag_value(0.1, 0.0, -1000.0, 400.0), 0.0);
        // A broken track or position cannot throw the value.
        assert_eq!(drag_value(0.4, 0.0, f32::NAN, 400.0), 0.4);
        assert_eq!(drag_value(0.4, 0.0, 10.0, 0.0), 0.4);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The selected row's highlight chip must actually draw something
    /// (not silently no-op) and must not panic for the edge cases most
    /// likely to break a "size the chip from the text" calculation: an
    /// empty-ish row, the very first row (chip_y going slightly
    /// negative), and a very long row.
    #[test]
    fn selected_row_chip_draws_without_panicking() {
        let mut list = ParamList::new();
        let mut fb = FrameBuffer::new();
        let rows = vec![
            ("A".to_string(), String::new()),
            ("A Reasonably Long Parameter Name".to_string(), "a fairly long value string too".to_string()),
        ];
        list.draw(&mut fb, 16, 44, 20, 2, &rows); // selected defaults to row 0
        let lit = fb.buffer().iter().filter(|&&p| p != 0).count();
        assert!(lit > 0, "expected the chip + row text to draw something, got a blank frame");

        list.selected = 1;
        let mut fb2 = FrameBuffer::new();
        list.draw(&mut fb2, 16, 44, 20, 2, &rows); // must not panic on the long row
    }

    fn lit_y_bounds(fb: &FrameBuffer) -> (i32, i32) {
        let mut min_y = i32::MAX;
        let mut max_y = i32::MIN;
        for (i, &p) in fb.buffer().iter().enumerate() {
            if p != 0 {
                let py = (i / crate::display::WIDTH) as i32;
                min_y = min_y.min(py);
                max_y = max_y.max(py);
            }
        }
        (min_y, max_y)
    }

    /// At `SPLEEN_8X16` (the "slightly larger" text every app's menu
    /// now uses), a row's text must not grow tall enough to spill
    /// into the row below it at the row height every app switched to
    /// (24px -- see the `list.draw(fb, 16, 44, 24, 10, ...)` call
    /// sites this font bump required across the whole app).
    #[test]
    fn taller_font_rows_do_not_vertically_collide_at_the_common_row_height() {
        let style = MonoTextStyle::new(&SPLEEN_8X16, Rgb565::new(18, 36, 18));
        let row_h = 24;
        let y0 = 44;

        let mut fb0 = FrameBuffer::new();
        Text::new("> Long Parameter Name: a fairly long value", Point::new(16, y0), style).draw(&mut fb0).ok();
        let (_, row0_bottom) = lit_y_bounds(&fb0);

        let mut fb1 = FrameBuffer::new();
        Text::new("    Another Row: 12.34", Point::new(16, y0 + row_h), style).draw(&mut fb1).ok();
        let (row1_top, _) = lit_y_bounds(&fb1);

        assert!(row0_bottom < row1_top, "row 0's text (bottom={row0_bottom}) would overlap row 1's text (top={row1_top}) at row_h={row_h}");
    }

    /// Settings uses a tighter row height (19px, for its longer,
    /// 12-visible-row list) than the 24px every other app's menu
    /// uses -- must not collide either.
    #[test]
    fn taller_font_rows_do_not_collide_at_settings_tighter_row_height() {
        let style = MonoTextStyle::new(&SPLEEN_8X16, Rgb565::new(18, 36, 18));
        let row_h = 19;
        let y0 = 55;

        let mut fb0 = FrameBuffer::new();
        Text::new("> Long Parameter Name: a fairly long value", Point::new(20, y0), style).draw(&mut fb0).ok();
        let (_, row0_bottom) = lit_y_bounds(&fb0);

        let mut fb1 = FrameBuffer::new();
        Text::new("    Another Row: 12.34", Point::new(20, y0 + row_h), style).draw(&mut fb1).ok();
        let (row1_top, _) = lit_y_bounds(&fb1);

        assert!(row0_bottom < row1_top, "row 0's text (bottom={row0_bottom}) would overlap row 1's text (top={row1_top}) at row_h={row_h}");
    }
}

#[cfg(test)]
mod discrete_navigation_tests {
    use super::ParamList;
    use crate::app::Input;

    #[test]
    fn button_steps_bypass_encoder_sensitivity_and_clear_partial_ticks() {
        for speed in [1, 3, 8] {
            let mut list = ParamList::new();
            for _ in 1..speed { list.navigate(1, 10, speed); }
            list.navigate_input(&Input { navigation_steps: 1, ..Default::default() }, 10, speed);
            assert_eq!(list.selected, 1);
            for _ in 1..speed { list.navigate(1, 10, speed); }
            assert_eq!(list.selected, 1, "a partial encoder turn must not leak across a button step");
            list.navigate(1, 10, speed);
            assert_eq!(list.selected, 2, "encoder threshold is unchanged");
            list.navigate_input(&Input { navigation_steps: -1, ..Default::default() }, 10, speed);
            assert_eq!(list.selected, 1);
        }
    }

    #[test]
    fn launcher_steps_wrap_and_preserve_batched_taps() {
        let mut list = ParamList::new();
        list.navigate_steps(-1, 5);
        assert_eq!(list.selected, 4);
        list.navigate_steps(3, 5);
        assert_eq!(list.selected, 2);
        list.navigate_steps(1, 0);
        assert_eq!(list.selected, 2);
    }
    #[test]
    fn controller_target_wins_over_simultaneous_navigation() {
        let mut list = ParamList::new();
        list.selected = 3;
        list.navigate_input(&crate::app::Input {
            controller_row: Some(12), knob1: -90, navigation_steps: 6,
            ..Default::default()
        }, 18, 1);
        assert_eq!(list.selected, 12);
        list.navigate_input(&crate::app::Input { navigation_steps: 1, ..Default::default() }, 18, 1);
        assert_eq!(list.selected, 13);
    }
}

#[cfg(test)]
mod row_touch_tests {
    use super::*;

    /// The window re-centres around the selection (`centered_scroll_window`): a finger dragging row 7
    /// of a 20-row list must keep editing list row 7, not whatever the shifted window shows at that spot.
    #[test]
    fn a_drag_keeps_its_row_while_the_window_moves() {
        let mut list = ParamList::new();
        list.selected = 2;
        let (top0, _) = list.centered_scroll_window(5, 20);
        let shown = 3 + 0; // finger lands on the fourth shown row
        let first = RowTouch::on_screen(top0 as i32, shown, 1);
        assert_eq!(first.row, top0 as i32 + 3);
        // the app moves its selection to the touched row; the window follows it
        list.selected = first.row as usize;
        let (top1, _) = list.centered_scroll_window(5, 20);
        assert_ne!(top0, top1, "the window really moved under the finger");
        // the next move event of the same drag still names the row the screen showed when it began
        let second = RowTouch::on_screen(top0 as i32, shown, 1);
        assert_eq!(second.row, first.row);
        assert_eq!(second.steps_from(list.selected), 0, "no selection jump to a neighbour");
    }

    #[test]
    fn clicks_in_one_frame_add_up_and_taps_collapse() {
        let a = RowTouch::on_screen(0, 4, 1);
        let b = RowTouch::on_screen(0, 4, 2);
        assert_eq!(RowTouch::merge(Some(a), b).delta, 3, "no drag click is lost");
        let t1 = RowTouch::on_screen(0, 4, 0);
        let t2 = RowTouch::on_screen(0, 4, 0);
        let m = RowTouch::merge(Some(t1), t2);
        assert!(m.activate && m.delta == 0, "a double tap inside one frame presses once");
        let other = RowTouch::on_screen(0, 5, 0);
        assert_eq!(RowTouch::merge(Some(t1), other).row, 5, "a different row wins");
        let rail = RowTouch::select(9);
        assert_eq!(RowTouch::merge(Some(a), rail), rail);
        assert_eq!(RowTouch::merge(Some(rail), a), a);
    }

    #[test]
    fn the_up_arrow_row_selects_the_row_above_without_pressing() {
        let up = RowTouch::on_screen(6, -1, 0);
        assert_eq!(up.row, 5);
        assert!(!up.activate);
        assert_eq!(up.steps_from(8), -3);
    }
}
