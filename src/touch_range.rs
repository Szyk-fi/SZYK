//! One rule for every touch-adjustable control (knobs, dials, sliders, bars, faders, menu rows).
//!
//! Playability rule (USER_MANUAL "Touch controls"):
//!
//! * **Knob / dial / vertical fader.** A drag of `KNOB_TRAVEL_PX` (120 px, or half the panel's height when that is less)
//!   moves the value across its WHOLE range, mapped linearly, whatever the parameter's number of steps. The drag is
//!   relative: the value starts where it was and follows the finger (up or right raises it), nothing jumps on touch.
//!   A tiny drag moves it proportionally (1 px = 1/120 of the range).
//! * **Horizontal slider / bar / menu row bar.** The bar's full width is the full range. Touching the bar sets the value
//!   at the touch point (absolute) and dragging follows the finger 1:1.
//! * **A short pick (toggle, choice).** The row's width is split into one segment per item: the touched segment is
//!   the item, and a drag follows. A drag across a knob-like choice sweeps all items over `KNOB_TRAVEL_PX`.
//! * Double tap to default (`defaults.rs`), long-press (hold) and the hardware encoders are unchanged. Hit targets stay
//!   36 px or more.
//!
//! The Slint side reports a dial drag in whole pixels (`TouchRange` in `touch_range.slint`); the shell turns pixels into
//! a target position here and moves the app's own control there (`DialDrag`), so each app's clamping and side effects
//! stay real. Framebuffer apps call `knob_value` / `bar_value` / `choice_index` directly.

use crate::paramlist::SlideCtl;
use std::time::{Duration, Instant};

/// Screen travel of a full-range knob drag.
pub const KNOB_TRAVEL_PX: f32 = 120.0;
/// No control's hit target (or full-range travel) is smaller than this.
pub const MIN_TARGET_PX: f32 = 36.0;
/// A pause this long between two pieces of a drag starts a new drag (the value under the finger is the new start).
pub const DRAG_GAP: Duration = Duration::from_millis(400);

/// Travel of a full sweep on a panel `panel_h` px high: 120 px or half the panel, whichever is smaller (never under 36).
pub fn knob_travel(panel_h: f32) -> f32 {
    if !panel_h.is_finite() || panel_h <= 0.0 { return KNOB_TRAVEL_PX; }
    KNOB_TRAVEL_PX.min(panel_h * 0.5).max(MIN_TARGET_PX)
}

/// A knob that was at `v0` (0..1) when grabbed, dragged `drag_px` up (negative = down) over a `travel` px sweep.
pub fn knob_value(v0: f32, drag_px: f32, travel: f32) -> f32 {
    if !drag_px.is_finite() || travel <= 0.0 { return v0.clamp(0.0, 1.0); }
    (v0 + drag_px / travel).clamp(0.0, 1.0)
}

/// `knob_value` on the standard travel.
pub fn knob(v0: f32, drag_px: f32) -> f32 { knob_value(v0, drag_px, KNOB_TRAVEL_PX) }

/// A bar from `left` and `width` px wide, touched at `x`: where the value is (0 at the left edge, 1 at the right).
pub fn bar_value(x: f32, left: f32, width: f32) -> f32 {
    if width <= 1.0 || !x.is_finite() { return 0.0; }
    ((x - left) / width).clamp(0.0, 1.0)
}

/// Item (0-based) of `count` equal segments at fraction `frac` of the track.
pub fn choice_index(frac: f32, count: usize) -> usize {
    if count < 2 { return 0; }
    ((frac.clamp(0.0, 1.0) * count as f32).floor() as usize).min(count - 1)
}

/// Clicks to turn a pick from item `from` to the item under fraction `frac` of the track.
pub fn choice_steps(from: usize, frac: f32, count: usize) -> i32 {
    choice_index(frac, count) as i32 - from as i32
}

/// A dial being dragged, by the pixels the finger has moved since it went down.
///
/// `drag` is called with each piece of the drag (up or right is positive). The first piece (or one after a pause of
/// `DRAG_GAP`, or on another dial) reads where the dial is and starts from there; every piece then aims at
/// `start + total / travel` and nudges the app's own control (`step`, a signed number of its own clicks) until `read`
/// (the dial's position, 0..1) is within half a step of it.
#[derive(Default)]
pub struct DialDrag {
    key: Option<(usize, i32)>,
    start: f32,
    px: f32,
    at: Option<Instant>,
    ctl: Option<SlideCtl>,
}

impl DialDrag {
    /// Most nudges one piece of a drag makes.
    const ROUNDS: usize = 24;

    /// Forget the drag (a double tap resets the dial; the next piece starts fresh).
    pub fn clear(&mut self) { self.key = None; self.ctl = None; self.at = None; }

    /// The target position after this piece, or `None` when the dial cannot be read.
    pub fn drag(&mut self, key: (usize, i32), delta_px: i32, now: Instant, travel: f32,
                read: &mut dyn FnMut() -> Option<f32>, step: &mut dyn FnMut(i32)) -> Option<f32> {
        let fresh = self.key != Some(key) || self.at.map_or(true, |t| now.saturating_duration_since(t) > DRAG_GAP);
        if fresh {
            self.start = read()?;
            self.px = 0.0;
            self.ctl = Some(SlideCtl::new(self.start));
            self.key = Some(key);
        }
        self.at = Some(now);
        self.px += delta_px as f32;
        let target = knob_value(self.start, self.px, travel);
        let ctl = self.ctl.get_or_insert_with(|| SlideCtl::new(target));
        ctl.retarget(target);
        for _ in 0..Self::ROUNDS {
            let Some(cur) = read() else { break };
            match ctl.step(cur) {
                Some(n) if n != 0 => step(n),
                _ => break,
            }
        }
        Some(target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn travel_is_120_or_half_the_panel() {
        assert_eq!(knob_travel(480.0), 120.0);
        assert_eq!(knob_travel(200.0), 100.0);
        assert_eq!(knob_travel(40.0), MIN_TARGET_PX);
        assert_eq!(knob_travel(f32::NAN), 120.0);
    }

    #[test]
    fn one_travel_sweeps_the_whole_range_and_a_little_drag_moves_a_little() {
        assert_eq!(knob(0.0, 120.0), 1.0);
        assert_eq!(knob(1.0, -120.0), 0.0);
        assert!((knob(0.5, 6.0) - 0.55).abs() < 1e-6);
        assert_eq!(knob(0.5, 1000.0), 1.0);
        assert!((knob_value(0.0, 50.0, 100.0) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn a_bar_is_absolute() {
        assert_eq!(bar_value(100.0, 100.0, 400.0), 0.0);
        assert_eq!(bar_value(500.0, 100.0, 400.0), 1.0);
        assert!((bar_value(300.0, 100.0, 400.0) - 0.5).abs() < 1e-6);
        assert_eq!(bar_value(50.0, 100.0, 400.0), 0.0);
    }

    #[test]
    fn a_pick_spreads_its_items_over_the_whole_track() {
        for count in 2..=24usize {
            assert_eq!(choice_index(0.0, count), 0);
            assert_eq!(choice_index(1.0, count), count - 1);
            let seen: std::collections::BTreeSet<usize> = (0..=1000).map(|k| choice_index(k as f32 / 1000.0, count)).collect();
            assert_eq!(seen.len(), count, "every item of {count} can be reached");
        }
        assert_eq!(choice_steps(1, 1.0, 4), 2);
        assert_eq!(choice_steps(3, 0.0, 4), -3);
    }

    /// A stand-in app control with `n` clicks over its range (so a click is 1/(n-1)).
    struct Fake { clicks: i32, at: i32 }
    impl Fake {
        fn pos(&self) -> f32 { self.at as f32 / (self.clicks - 1) as f32 }
        fn nudge(&mut self, n: i32) { self.at = (self.at + n).clamp(0, self.clicks - 1); }
    }

    fn sweep(clicks: i32, from: i32, px: i32, pieces: i32) -> (f32, f32) {
        let fake = std::cell::RefCell::new(Fake { clicks, at: from });
        let mut dd = DialDrag::default();
        let t0 = Instant::now();
        let mut last = 0.0;
        for k in 0..pieces {
            let part = px / pieces + if k == pieces - 1 { px % pieces } else { 0 };
            let mut read = || Some(fake.borrow().pos());
            let mut step = |n: i32| fake.borrow_mut().nudge(n);
            last = dd.drag((1, 0), part, t0 + Duration::from_millis(16 * k as u64), KNOB_TRAVEL_PX, &mut read, &mut step).unwrap();
        }
        let p = fake.borrow().pos();
        (p, last)
    }

    #[test]
    fn a_full_travel_drag_goes_min_to_max_and_back_whatever_the_step_count() {
        for clicks in [2, 3, 5, 8, 12, 24, 100, 128, 1000] {
            let (up, _) = sweep(clicks, 0, 120, 12);
            assert!(up > 0.97, "{clicks} clicks: up {up}");
            let (down, _) = sweep(clicks, clicks - 1, -120, 12);
            assert!(down < 0.03, "{clicks} clicks: down {down}");
            let (one, _) = sweep(clicks, 0, 120, 1);
            assert!(one > 0.97, "{clicks} clicks, one piece: {one}");
        }
    }

    #[test]
    fn a_small_drag_moves_proportionally() {
        let (p, t) = sweep(101, 50, 12, 3);
        assert!((t - 0.6).abs() < 1e-5);
        assert!((p - 0.6).abs() < 0.02, "{p}");
    }

    #[test]
    fn a_pause_starts_a_new_drag_from_where_the_dial_is() {
        let fake = std::cell::RefCell::new(Fake { clicks: 101, at: 0 });
        let mut dd = DialDrag::default();
        let t0 = Instant::now();
        let mut read = || Some(fake.borrow().pos());
        let mut step = |n: i32| fake.borrow_mut().nudge(n);
        dd.drag((1, 0), 60, t0, KNOB_TRAVEL_PX, &mut read, &mut step);
        let mid = fake.borrow().pos();
        assert!((mid - 0.5).abs() < 0.02);
        dd.drag((1, 0), 60, t0 + Duration::from_millis(900), KNOB_TRAVEL_PX, &mut read, &mut step);
        assert!(fake.borrow().pos() > 0.97, "the second drag adds 60 px more");
        dd.drag((2, 0), -30, t0 + Duration::from_millis(910), KNOB_TRAVEL_PX, &mut read, &mut step);
        assert!(fake.borrow().pos() < 0.8, "another dial starts fresh from where it reads");
    }
}
