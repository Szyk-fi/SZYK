//! CHOP: the lane's kept loop in sixteen slices. Touch a slice and the loop jumps there; hold it and that slice is
//! repeated (a stutter); let go and the loop is back where it would have been, in time. REPEAT (the row under the
//! slices, or the stick left and right) is how much of the slice is repeated: all of it, a half, a quarter, an eighth.
//!
//! The loops are notes and hand lines, not sound, so what jumps and repeats is the loop's position: the engine plays
//! the notes of the slice again (`Head::Repeat`, see `engine.rs`). While a lane is in CHOP the catch remembers what
//! its loop plays, chops included, so KEEP makes the chopped bars the lane's loop.
//!
//! With no kept loop on the lane there is nothing to chop, and the surface says so.

use super::{Ctx, Head, Play, Surface, Touch, AH, AW, AX, AY};
use crate::apps::encore::model::{BAR_TICKS, P_CHOP};
use crate::apps::encore::ui::{DIM, INK, LINE2, TICK, TILE};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::{segments, text, tile, Face};

pub const SLICES: usize = 16;
/// The slices: four rows of four, in reading order. Each is 86 x 54.
pub const SL_Y: i32 = 44;
pub const SL_W: i32 = AW / 4;
pub const SL_H: i32 = 54;
/// The REPEAT row: four segments, each 86 x 48.
pub const REP: (i32, i32, i32, i32) = (0, SL_Y + 4 * SL_H + 6, AW, 48);
pub const REP_NAMES: [&str; 4] = ["1", "1/2", "1/4", "1/8"];

pub struct Chop {
    /// The slice under the finger.
    pub held: Option<usize>,
    stick_was: i32,
    set: Option<i32>,
}

/// The rectangle of slice `k` from the surface's top-left corner.
pub fn slice_rect(k: usize) -> (i32, i32, i32, i32) {
    ((k % 4) as i32 * SL_W, SL_Y + (k / 4) as i32 * SL_H, SL_W, SL_H)
}

/// The slice at (x, y), if any.
pub fn slice_at(x: f32, y: f32) -> Option<usize> {
    (0..SLICES).find(|k| {
        let r = slice_rect(*k);
        x >= r.0 as f32 && x < (r.0 + r.2) as f32 && y >= r.1 as f32 && y < (r.1 + r.3) as f32
    })
}

/// Where slice `k` starts and how long the repeat is, in ticks, for a loop of `bars` bars and REPEAT choice `rep`.
pub fn repeat_of(bars: u8, k: usize, rep: usize) -> (u16, u16) {
    let slice = bars as i64 * BAR_TICKS / SLICES as i64;
    ((k as i64 * slice) as u16, (slice >> rep.min(3)).max(6) as u16)
}

impl Chop {
    pub fn new() -> Chop {
        Chop { held: None, stick_was: 0, set: None }
    }
}

impl Surface for Chop {
    fn touch(&mut self, t: Touch, cx: &Ctx) {
        match t {
            Touch::Down(x, y) => {
                if y >= REP.1 as f32 && y < (REP.1 + REP.3) as f32 {
                    self.set = Some(((x / AW as f32 * 4.0) as i32).clamp(0, 3));
                } else if cx.bars > 0 {
                    self.held = slice_at(x, y);
                }
            }
            // a finger sliding over the slices chops from one to the next
            Touch::Move(x, y) => {
                if self.held.is_some() {
                    if let Some(k) = slice_at(x, y) {
                        self.held = Some(k);
                    }
                }
            }
            Touch::Up => self.held = None,
        }
    }
    fn tick(&mut self, cx: &Ctx, out: &mut Play) {
        // the stick steps REPEAT: right is shorter, left is longer; it has to come back to the middle between steps
        let dir = if cx.stick[0] > 0.6 {
            1
        } else if cx.stick[0] < -0.6 {
            -1
        } else if cx.stick[0].abs() < 0.3 {
            0
        } else {
            self.stick_was
        };
        if dir != self.stick_was && dir != 0 {
            self.set = Some((cx.rep as i32 + dir).clamp(0, 3));
        }
        self.stick_was = dir;
        out.own_stick = true;
        if let Some(v) = self.set.take() {
            out.set = Some((P_CHOP, v));
        }
        if cx.bars == 0 {
            self.held = None;
        }
        if let Some(k) = self.held {
            let (from, len) = repeat_of(cx.bars, k, cx.rep);
            out.head = Head::Repeat { from, len };
        }
    }
    fn paint(&self, c: &mut Canvas, cx: &Ctx) {
        let light = cx.light();
        if cx.bars == 0 {
            text(c, "NO LOOP ON THIS LANE YET", AX + AW / 2, AY + AH / 2 - 14, Face::C24, INK, 0, 3.0);
            text(c, "PLAY SOMETHING AND KEEP IT, THEN CHOP IT", AX + AW / 2, AY + AH / 2 + 14, Face::R14, DIM, 0, 1.5);
            return;
        }
        let w = text(c, "SLICES", AX + 4, AY + 28, Face::R14, DIM, -1, 2.5);
        text(c, &format!("{} BAR{}", cx.bars, if cx.bars == 1 { "" } else { "S" }), AX + 4 + w + 12, AY + 28, Face::M14, INK, -1, 1.5);
        let words = if cx.pos < 0.0 {
            "THE BAND IS STOPPED"
        } else if self.held.is_some() {
            "REPEATING"
        } else {
            "TOUCH: JUMP  \u{b7}  HOLD: REPEAT"
        };
        text(c, words, AX + AW, AY + 28, Face::R14, if self.held.is_some() && cx.pos >= 0.0 { light } else { DIM }, 1, 1.5);
        let at = if cx.pos >= 0.0 { Some(((cx.pos * SLICES as f32) as usize).min(SLICES - 1)) } else { None };
        for k in 0..SLICES {
            let (x, y, sw, sh) = slice_rect(k);
            let (x, y) = (AX + x, AY + y);
            let on = self.held == Some(k);
            tile(c, x + 2, y + 2, sw - 4, sh - 4, 8.0, if on { light } else { TILE });
            text(c, &format!("{}", k + 1), x + 11, y + 21, Face::M14, if on { 0x000000 } else { DIM }, -1, 0.5);
            // what the slice holds: a bar as long as its loudest note is loud, nothing when it is empty
            let v = cx.slices[k];
            if v > 0 {
                let bw = ((sw - 22) as f32 * (0.35 + 0.65 * v as f32 / 127.0)) as i32;
                c.rect_a(x + 11, y + sh - 17, bw, 4, if on { 0x000000 } else { light }, if on { 1.0 } else { 0.85 });
            } else {
                c.rect(x + 11, y + sh - 16, sw - 22, 1, if on { 0x000000 } else { LINE2 });
            }
            if at == Some(k) && !on {
                c.rrect_line(x + 2, y + 2, sw - 4, sh - 4, 8.0, 1.5, INK);
            }
        }
        let (rx, ry, rw, rh) = REP;
        segments(c, &["REPEAT 1", "1/2", "1/4", "1/8"], AX + rx, AY + ry, rw, rh, Some(cx.rep.min(3)), Face::M14);
        let _ = TICK;
    }
    fn let_go(&mut self) {
        self.held = None;
        self.set = None;
        self.stick_was = 0;
    }
}
