//! Fine adjust: how a finger sets a value that has more steps than the slider has pixels (a 0..99 slider that is 76 px
//! wide has 0.76 px to a step, so a finger cannot land on a number). One reusable piece, no app knowledge.
//!
//! The gesture, in the order the finger does it:
//!
//! 1. **Press and drag** sets the value from the finger's place, edge to edge, as every slider does. This is the
//!    coarse part and it is unchanged.
//! 2. **Pause** (the finger stays within `STILL_PX` for `HOLD_TICKS` frames, about 0.4 s) and the slider drops into
//!    **fine**: from here the finger is relative, one step for every `PX_PER_STEP` px of travel, in either direction,
//!    from the value the slider had when it paused. Nothing jumps.
//! 3. **Lift** ends it. Pressing again starts coarse again.
//!
//! The loupe (`draw_loupe`) is drawn above the finger the whole time the finger is down, coarse or fine: the exact
//! value in large type, a ruler of the neighbouring steps that scrolls under the centre mark while the value moves,
//! and a badge that says which mode this is. A slider that is wide enough for its steps (`wants_fine` false) never
//! enters fine; it only gets the exact value above the finger.
//!
//! The D-pad and dial keep the one-step nudge (CONTROL_CONTRACT 4.2) on the focused value.

#[allow(unused_imports)]
use crate::ui_kit::wide_kit::{accent, fill};

use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::{self, Face};

/// Frames the finger must stay still before fine starts (the shell runs an app at 30 Hz: about 0.4 s).
pub const HOLD_TICKS: u32 = 12;
/// How far (px) the finger may drift and still count as still.
pub const STILL_PX: f32 = 6.0;
/// Fine: finger travel for one step. Six px is comfortable under a fingertip; 48 px is eight steps.
pub const PX_PER_STEP: f32 = 6.0;
/// A slider whose steps are further apart than this does not need fine.
pub const COARSE_OK_PX_PER_STEP: f32 = 3.0;

/// True when a track `track_px` wide with values `0..=max` is too coarse for a finger.
pub fn wants_fine(track_px: f32, max: i32) -> bool {
    max > 1 && track_px / (max as f32) < COARSE_OK_PX_PER_STEP
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Coarse,
    Fine,
}

/// One finger on one slider. Plain data (`Copy`), no clock: the host calls `tick` once per frame.
#[derive(Clone, Copy, Debug)]
pub struct Fine {
    down: bool,
    enabled: bool,
    phase: Phase,
    max: i32,
    /// Where the finger last rested (px).
    anchor: f32,
    last_x: f32,
    still: u32,
    /// The value in steps, fractional while the finger travels (fine).
    pos: f32,
}

impl Default for Fine {
    fn default() -> Self {
        Fine::idle()
    }
}

impl Fine {
    pub const fn idle() -> Fine {
        Fine { down: false, enabled: false, phase: Phase::Coarse, max: 0, anchor: 0.0, last_x: 0.0, still: 0, pos: 0.0 }
    }
    /// A finger came down on a track `track_px` wide, values `0..=max`, now at `value`, finger at `x`.
    pub fn begin(&mut self, track_px: f32, max: i32, value: i32, x: f32) {
        *self = Fine { down: true, enabled: wants_fine(track_px, max), phase: Phase::Coarse, max, anchor: x, last_x: x, still: 0, pos: value as f32 };
    }
    pub fn end(&mut self) {
        *self = Fine::idle();
    }
    pub fn down(&self) -> bool {
        self.down
    }
    pub fn enabled(&self) -> bool {
        self.enabled
    }
    pub fn phase(&self) -> Phase {
        self.phase
    }
    pub fn in_fine(&self) -> bool {
        self.down && self.phase == Phase::Fine
    }
    /// The value as the finger has it now.
    pub fn value(&self) -> i32 {
        self.pos.round() as i32
    }
    /// The exact position in steps (fractional in fine), for the loupe's ruler.
    pub fn position(&self) -> f32 {
        self.pos
    }
    /// The coarse path set the value from the finger's place: fine starts from it.
    pub fn set_value(&mut self, v: i32) {
        self.pos = v as f32;
    }
    /// The finger moved to `x`. In fine: the new value. In coarse: `None` (the caller sets the value from the finger's
    /// place and reports it with `set_value`); a move beyond `STILL_PX` restarts the pause.
    pub fn moved(&mut self, x: f32) -> Option<i32> {
        if !self.down {
            return None;
        }
        let out = if self.phase == Phase::Fine {
            self.pos = (self.pos + (x - self.last_x) / PX_PER_STEP).clamp(0.0, self.max as f32);
            Some(self.pos.round() as i32)
        } else {
            if (x - self.anchor).abs() > STILL_PX {
                self.anchor = x;
                self.still = 0;
            }
            None
        };
        self.last_x = x;
        out
    }
    /// One frame. True on the frame fine starts.
    pub fn tick(&mut self) -> bool {
        if !self.down || !self.enabled || self.phase == Phase::Fine {
            return false;
        }
        self.still += 1;
        if self.still >= HOLD_TICKS {
            self.phase = Phase::Fine;
            true
        } else {
            false
        }
    }
}

pub const LOUPE_W: i32 = 184;
pub const LOUPE_H: i32 = 84;
const GAP: i32 = 8;

/// Where the loupe goes for a slider at window `(sx, sy, sw, sh)` with the finger at `fx`: centred on the finger,
/// above the slider when there is room (so the hand never covers it), below it otherwise; kept inside the window.
pub fn loupe_rect(fx: f32, slider: (i32, i32, i32, i32), window: (i32, i32)) -> (i32, i32) {
    let (_, sy, _, sh) = slider;
    let x = (fx as i32 - LOUPE_W / 2).clamp(4, (window.0 - LOUPE_W - 4).max(4));
    let above = sy - GAP - LOUPE_H;
    let y = if above >= 4 { above } else { (sy + sh + GAP).min(window.1 - LOUPE_H - 4) };
    (x, y)
}

/// The loupe: label and mode badge, the exact value in large type, and (in fine-capable sliders) a ruler of the
/// neighbouring steps under a centre mark. `pos` is the value in steps (fractional while the finger travels).
#[allow(clippy::too_many_arguments)]
pub fn draw_loupe(c: &mut Canvas, at: (i32, i32), label: &str, value: &str, pos: f32, max: i32, ruler: bool, fine: bool) {
    let (x, y) = at;
    ui_kit::tile(c, x, y, LOUPE_W, LOUPE_H, 10.0, 0x101214);
    c.rect(x + 2, y + 2, LOUPE_W - 4, 2, if fine { accent() } else { ui_kit::LINE2 });
    ui_kit::text(c, label, x + 10, y + 22, Face::M14, ui_kit::DIM, -1, 1.5);
    if ruler {
        ui_kit::text(c, if fine { "FINE" } else { "HOLD: FINE" }, x + LOUPE_W - 10, y + 22, Face::S14, if fine { accent() } else { ui_kit::DIM }, 1, 1.5);
    }
    ui_kit::text(c, value, x + LOUPE_W / 2, y + if ruler { 50 } else { 62 }, Face::C24, ui_kit::INK, 0, 1.0);
    if ruler {
        // 8 px a step, 11 steps either side; the mark in the middle is where the value is
        let cx = (x + LOUPE_W / 2) as f32;
        let base = y + LOUPE_H - 4;
        let first = (pos - 11.0).floor() as i32;
        for v in first..=(pos + 11.0).ceil() as i32 {
            if v < 0 || v > max {
                continue;
            }
            let tx = cx + (v as f32 - pos) * 8.0;
            if tx < (x + 6) as f32 || tx > (x + LOUPE_W - 6) as f32 {
                continue;
            }
            let h = if v % 10 == 0 { 14 } else if v % 5 == 0 { 10 } else { 6 };
            c.rect(tx as i32, base - h, 1, h, if fine { ui_kit::INK } else { ui_kit::DIM });
        }
        c.rect(cx as i32 - 1, base - 18, 3, 18, accent());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(f: &mut Fine, ticks: u32) -> bool {
        (0..ticks).fold(false, |a, _| f.tick() || a)
    }

    #[test]
    fn only_a_track_with_far_more_steps_than_pixels_wants_fine() {
        assert!(wants_fine(76.0, 99), "0.77 px a step");
        assert!(wants_fine(144.0, 99), "1.45 px a step");
        assert!(!wants_fine(300.0, 99), "3 px a step is fine for a finger");
        assert!(!wants_fine(220.0, 31) && !wants_fine(100.0, 7) && !wants_fine(80.0, 1));
    }

    #[test]
    fn coarse_until_the_finger_pauses_then_relative_at_one_step_per_six_px() {
        let mut f = Fine::default();
        f.begin(76.0, 99, 50, 400.0);
        assert!(!f.in_fine() && f.enabled());
        assert_eq!(f.moved(430.0), None, "coarse: the caller sets the value from the finger's place");
        f.set_value(70);
        assert!(!run(&mut f, HOLD_TICKS - 1) && !f.in_fine(), "not yet");
        assert!(f.tick() && f.in_fine(), "the pause ends coarse");
        assert_eq!(f.value(), 70, "nothing jumps when fine starts");
        assert_eq!(f.moved(436.0), Some(71), "six px is one step");
        assert_eq!(f.moved(448.0), Some(73));
        assert_eq!(f.moved(430.0), Some(70), "and back, either way");
        assert_eq!(f.moved(433.0), Some(71), "half steps are kept, three px more rounds up");
        f.end();
        assert!(!f.down() && !f.in_fine());
    }

    #[test]
    fn moving_restarts_the_pause_and_a_step_through_the_ends_clamps() {
        let mut f = Fine::default();
        f.begin(76.0, 99, 10, 100.0);
        run(&mut f, HOLD_TICKS - 2);
        assert_eq!(f.moved(140.0), None);
        run(&mut f, HOLD_TICKS - 2);
        assert!(!f.in_fine(), "a finger that moved started the pause again");
        assert!(run(&mut f, 3));
        f.set_value(98);
        assert_eq!(f.moved(100_000.0), Some(99));
        assert_eq!(f.moved(-100_000.0), Some(0));
    }

    #[test]
    fn a_wide_enough_slider_never_enters_fine() {
        let mut f = Fine::default();
        f.begin(300.0, 99, 10, 100.0);
        assert!(!f.enabled());
        assert!(!run(&mut f, 100) && !f.in_fine());
        assert_eq!(f.moved(150.0), None);
    }

    #[test]
    fn the_loupe_sits_above_the_slider_when_it_can_and_below_when_it_cannot_and_stays_inside() {
        let (x, y) = loupe_rect(400.0, (360, 200, 88, 48), (800, 432));
        assert!(y + LOUPE_H <= 200 && x >= 4);
        assert_eq!(loupe_rect(5.0, (0, 200, 88, 48), (800, 432)).0, 4, "kept inside on the left");
        assert_eq!(loupe_rect(790.0, (700, 200, 88, 48), (800, 432)).0, 800 - LOUPE_W - 4, "and on the right");
        let (_, y) = loupe_rect(400.0, (360, 52, 88, 48), (800, 432));
        assert!(y >= 52 + 48, "no room above: below, never over the slider the finger is on");
    }

    #[test]
    fn the_loupe_draws_the_value_and_a_centre_mark() {
        let mut c = Canvas::new(800, 432);
        c.fill(0);
        draw_loupe(&mut c, (100, 100), "FINE", "37", 37.0, 99, true, true);
        let lit = |c: &Canvas, x0: i32, x1: i32| (100..184).any(|y| (x0..x1).any(|x| { let i = ((y * 800 + x) * 4) as usize; c.px[i] > 150 }));
        assert!(lit(&c, 150, 230), "the value and the centre mark are drawn");
    }
}
