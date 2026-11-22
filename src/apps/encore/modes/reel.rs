//! REEL: the lane's kept loop as a reel of tape. A finger on the reel stops it, and the pitch falls as a tape's
//! does (over the **Reel fall** time). Dragging round the reel scrubs the loop by hand: once round is one bar,
//! clockwise is forward. A quick flick backward (anticlockwise) as the finger lifts sets the reel running in
//! reverse until it is touched again. Lifting the finger any other way lets the loop go: it is back where it would
//! have been, in time, as if nothing had happened.
//!
//! What this is, plainly: the loops are notes and hand lines, not sound, so there is no tape. The engine moves the
//! loop's *position* (`Head::Stop`, `Scrub`, `Reverse`, see `engine.rs`): scrubbing plays each note the position
//! passes as a short note; reverse plays the notes in reverse order, each for its own length. The pitch fall is a
//! bend of the lane's own synth voice. It does nothing to the kit (drum hits have no pitch to bend; they ring out),
//! and nothing to another app's sound: an instrument played through "Plays" gets the scrubbed and reversed notes,
//! and on a stop its notes are held until the fall time is over and then let go, with no fall.
//!
//! While a lane is in REEL the catch remembers what its loop plays, so KEEP keeps what the hand did to it.

use super::{Ctx, Head, Play, Surface, Touch, AH, AW, AX, AY};
use crate::apps::encore::model::BAR_TICKS;
use crate::apps::encore::ui::{DIM, INK, LINE2, TICK};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::{steps, text, Face};
use std::f32::consts::{PI, TAU};

/// The reel's middle and radius, from the surface's top-left corner.
pub const CX: f32 = AW as f32 / 2.0;
pub const CY: f32 = 148.0;
pub const REEL_R: f32 = 112.0;
/// Turning this far (in turns) makes a touch a scrub and not a stop.
pub const SCRUB_AFTER: f32 = 0.012;
/// Lifting while turning backward faster than this (turns a frame) is a flick: reverse.
pub const FLICK: f32 = 0.012;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State {
    Free,
    Stop,
    Scrub,
    Reverse,
}

pub struct Reel {
    pub state: State,
    /// Where the hand has put the loop, in ticks (it may run past either end; the engine wraps it).
    target: f32,
    last_turn: f32,
    /// How far the finger has turned since it came down, and how fast it turns now (turns a frame, smoothed).
    turned: f32,
    speed: f32,
    moved: bool,
    down: bool,
}

/// The angle of (x, y) round the reel, in turns clockwise from the top.
pub fn turn_at(x: f32, y: f32) -> f32 {
    ((x - CX).atan2(-(y - CY)) / TAU).rem_euclid(1.0)
}

/// The shorter way from turn `a` to turn `b`, -0.5..0.5.
fn delta(a: f32, b: f32) -> f32 {
    (b - a + 0.5).rem_euclid(1.0) - 0.5
}

impl Reel {
    pub fn new() -> Reel {
        Reel { state: State::Free, target: 0.0, last_turn: 0.0, turned: 0.0, speed: 0.0, moved: false, down: false }
    }
}

impl Surface for Reel {
    fn touch(&mut self, t: Touch, cx: &Ctx) {
        if cx.bars == 0 {
            self.state = State::Free;
            self.down = false;
            return;
        }
        let ticks = cx.bars as f32 * BAR_TICKS as f32;
        match t {
            Touch::Down(x, y) => {
                // a finger on the tape stops it where it is (and ends a reverse)
                self.down = true;
                self.state = State::Stop;
                self.target = cx.pos.max(0.0) * ticks;
                self.last_turn = turn_at(x, y);
                self.turned = 0.0;
                self.speed = 0.0;
                self.moved = false;
            }
            Touch::Move(x, y) => {
                if !self.down {
                    return;
                }
                let now = turn_at(x, y);
                // near the middle the angle is all noise: only a finger out on the reel turns it
                let r = ((x - CX).powi(2) + (y - CY).powi(2)).sqrt();
                let d = if r > 18.0 { delta(self.last_turn, now) } else { 0.0 };
                self.last_turn = now;
                self.turned += d;
                self.speed += (d - self.speed) * 0.5;
                self.moved = true;
                if self.state == State::Stop && self.turned.abs() > SCRUB_AFTER {
                    self.state = State::Scrub;
                }
                if self.state == State::Scrub {
                    self.target = (self.target + d * BAR_TICKS as f32).rem_euclid(ticks);
                }
            }
            Touch::Up => {
                if self.down {
                    self.state = if self.state == State::Scrub && self.speed < -FLICK { State::Reverse } else { State::Free };
                }
                self.down = false;
            }
        }
    }
    fn tick(&mut self, cx: &Ctx, out: &mut Play) {
        if cx.bars == 0 {
            self.state = State::Free;
        }
        // a finger that has stopped turning is not flicking
        if self.down && !self.moved {
            self.speed *= 0.5;
        }
        self.moved = false;
        out.head = match self.state {
            State::Free => Head::Free,
            State::Stop => Head::Stop,
            State::Scrub => Head::Scrub { to: self.target as u16 },
            State::Reverse => Head::Reverse,
        };
    }
    fn paint(&self, c: &mut Canvas, cx: &Ctx) {
        let light = cx.light();
        if cx.bars == 0 {
            text(c, "NO LOOP ON THIS LANE YET", AX + AW / 2, AY + AH / 2 - 14, Face::C24, INK, 0, 3.0);
            text(c, "PLAY SOMETHING AND KEEP IT, THEN TURN IT", AX + AW / 2, AY + AH / 2 + 14, Face::R14, DIM, 0, 1.5);
            return;
        }
        let (ox, oy) = (AX as f32 + CX, AY as f32 + CY);
        // the tape: the loop's sixteen slices round the reel, lit where a note starts
        let lit: Vec<f32> = cx.slices.iter().map(|v| if *v > 0 { 0.5 + 0.5 * *v as f32 / 127.0 } else { 0.0 }).collect();
        steps(c, ox, oy, REEL_R, 9.0, &lit, light, 3.0);
        c.ring(ox, oy, REEL_R - 16.0, 1.0, LINE2);
        c.ring(ox, oy, 26.0, 1.5, TICK);
        // three spokes that turn with the loop: once round for every bar
        let turns = if cx.pos >= 0.0 { cx.pos * cx.bars as f32 } else { 0.0 };
        for k in 0..3 {
            let a = (turns + k as f32 / 3.0) * TAU;
            c.line(ox + 26.0 * a.sin(), oy - 26.0 * a.cos(), ox + (REEL_R - 16.0) * a.sin(), oy - (REEL_R - 16.0) * a.cos(), 1.5, TICK);
        }
        // the head: where in the loop the reel is
        if cx.pos >= 0.0 {
            let a = cx.pos * TAU;
            c.line(ox + (REEL_R - 12.0) * a.sin(), oy - (REEL_R - 12.0) * a.cos(), ox + (REEL_R + 12.0) * a.sin(), oy - (REEL_R + 12.0) * a.cos(), 2.0, INK);
        }
        let (words, on) = match self.state {
            State::Free => (if cx.pos >= 0.0 { "PLAYING  \u{b7}  HOLD TO STOP" } else { "THE BAND IS STOPPED" }, false),
            State::Stop => ("STOPPED BY HAND", true),
            State::Scrub => ("SCRUB", true),
            State::Reverse => ("REVERSE  \u{b7}  TOUCH TO END", true),
        };
        text(c, words, AX + AW / 2, AY + 282, Face::M14, if on { light } else { INK }, 0, 2.0);
        text(c, "TURN TO SCRUB  \u{b7}  FLICK BACK: REVERSE", AX + AW / 2, AY + AH - 6, Face::R14, DIM, 0, 1.0);
        let _ = PI;
    }
    fn let_go(&mut self) {
        *self = Reel::new();
    }
}
