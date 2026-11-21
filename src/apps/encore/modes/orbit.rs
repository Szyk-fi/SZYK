//! ORBIT: flick balls onto the surface. They fly in straight lines, bounce off the four edges, and every bounce
//! plays a note of the key: where across the surface the ball hits is the pitch (the same columns as GLIDE), how
//! fast it hits is the loudness. Gravity pulls them down: the left hand's height over its sensor, or the GRAVITY
//! strip at the right edge (the **Orbit gravity** row). With gravity a ball loses a little at every bounce on the
//! floor and is taken away when it comes to rest. CLEAR removes them all.
//!
//! The physics is a fixed step, one per screen frame, with no random numbers: the same flicks give the same notes.
//! At most `BALLS` balls; one more replaces the oldest. It runs on the screen thread and holds its notes the way a
//! pad does, so nothing here is on the audio thread and what the balls play is remembered and kept like pad notes.
//! Because it runs with the screen, the balls stop when the app is left.

use super::glide::{columns, note_at};
use super::{Ctx, Play, Surface, Touch, AH, AW, AX, AY};
use crate::apps::encore::model::{degree_semis, note_name, HIT_NAMES, P_GRAV};
use crate::apps::encore::ui::{word, DIM, INK, LINE, LINE2};
use crate::apps::pedalboard::canvas::Canvas;
use crate::app::music_scales;
use crate::ui_kit::{halo, text, Face};

pub const BALLS: usize = 8;
/// The field the balls live in, from the surface's top-left corner.
pub const FX: f32 = 0.0;
pub const FY: f32 = 54.0;
pub const FW: f32 = (AW - 56) as f32;
pub const FH: f32 = (AH - 54 - 24) as f32;
/// The GRAVITY strip and the CLEAR word: (x, y, w, h).
pub const GRAV: (i32, i32, i32, i32) = (AW - 48, 54, 48, AH - 54 - 24);
pub const CLEAR: (i32, i32, i32, i32) = (AW - 160, 2, 100, 48);
const R: f32 = 6.0;
/// The fastest a ball moves, in pixels a frame.
pub const VMAX: f32 = 14.0;
/// Full gravity, in pixels a frame a frame.
pub const GMAX: f32 = 0.5;
/// What a ball keeps of its speed on the floor when there is gravity.
const KEEPS: f32 = 0.9;
/// Frames a bounce's note is held.
pub const RING: u8 = 7;

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Ball {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub alive: bool,
    /// Frames since its last bounce (for the flash).
    hit: u8,
}

pub struct Orbit {
    pub balls: [Ball; BALLS],
    next: usize,
    /// Notes ringing: note, frames left, velocity, and a frame of silence first (a note struck while it rings).
    ring: [(u8, u8, u8, bool); BALLS],
    /// The finger: where it is, and where it was on the three frames before.
    drag: Option<[(f32, f32); 4]>,
    grav_touch: bool,
    set: Option<i32>,
    /// The gravity in use, 0..1 (for the picture).
    pub gravity: f32,
}

fn inside(r: (i32, i32, i32, i32), x: f32, y: f32) -> bool {
    x >= r.0 as f32 && x < (r.0 + r.2) as f32 && y >= r.1 as f32 && y < (r.1 + r.3) as f32
}

/// The gravity a touch at height `y` on the strip gives: 0 at the top, 100 at the bottom.
pub fn grav_at(y: f32) -> i32 {
    (((y - GRAV.1 as f32 - 8.0) / (GRAV.3 as f32 - 16.0)).clamp(0.0, 1.0) * 20.0).round() as i32 * 5
}

impl Orbit {
    pub fn new() -> Orbit {
        Orbit { balls: [Ball::default(); BALLS], next: 0, ring: [(0, 0, 0, false); BALLS], drag: None, grav_touch: false, set: None, gravity: 0.0 }
    }
    pub fn count(&self) -> usize {
        self.balls.iter().filter(|b| b.alive).count()
    }
    /// Throws a ball from (x, y) of the field at (vx, vy) pixels a frame.
    pub fn throw(&mut self, x: f32, y: f32, vx: f32, vy: f32) {
        let sp = (vx * vx + vy * vy).sqrt();
        let k = if sp > VMAX { VMAX / sp } else { 1.0 };
        let slot = self.balls.iter().position(|b| !b.alive).unwrap_or(self.next % BALLS);
        self.next = (slot + 1) % BALLS;
        self.balls[slot] = Ball { x: x.clamp(R, FW - R), y: y.clamp(R, FH - R), vx: vx * k, vy: vy * k, alive: true, hit: 255 };
    }
    pub fn clear(&mut self) {
        self.balls = [Ball::default(); BALLS];
        self.ring = [(0, 0, 0, false); BALLS];
    }
    fn strike(&mut self, note: u8, speed: f32) {
        let vel = (28.0 + speed / VMAX * 99.0).clamp(1.0, 127.0) as u8;
        let i = self.ring.iter().position(|r| r.1 > 0 && r.0 == note).or(self.ring.iter().position(|r| r.1 == 0)).unwrap_or(0);
        self.ring[i] = (note, RING, vel, self.ring[i].1 > 0 && self.ring[i].0 == note);
    }
    /// One step of the physics. Returns nothing; the bounces are in `ring`.
    fn step(&mut self, cx: &Ctx, g: f32) {
        for i in 0..BALLS {
            let mut b = self.balls[i];
            if !b.alive {
                continue;
            }
            b.hit = b.hit.saturating_add(1);
            b.vy += g;
            b.x += b.vx;
            b.y += b.vy;
            let mut bounce: Option<f32> = None;
            if b.x < R {
                b.x = 2.0 * R - b.x;
                bounce = Some(b.vx.abs());
                b.vx = b.vx.abs();
            } else if b.x > FW - R {
                b.x = 2.0 * (FW - R) - b.x;
                bounce = Some(b.vx.abs());
                b.vx = -b.vx.abs();
            }
            if b.y < R {
                b.y = 2.0 * R - b.y;
                bounce = Some(bounce.unwrap_or(0.0).max(b.vy.abs()));
                b.vy = b.vy.abs();
            } else if b.y > FH - R {
                b.y = 2.0 * (FH - R) - b.y;
                let sp = b.vy.abs();
                bounce = Some(bounce.unwrap_or(0.0).max(sp));
                b.vy = -sp * if g > 0.0 { KEEPS } else { 1.0 };
                // with gravity, a ball that can no longer leave the floor has come to rest and is taken away
                if g > 0.0 && sp < g * 4.0 + 0.6 {
                    b.alive = false;
                }
            }
            b.x = b.x.clamp(R, FW - R);
            b.y = b.y.clamp(R, FH - R);
            let sp = (b.vx * b.vx + b.vy * b.vy).sqrt();
            if sp > VMAX {
                b.vx *= VMAX / sp;
                b.vy *= VMAX / sp;
            }
            if let Some(speed) = bounce {
                if b.alive && speed > 0.05 {
                    b.hit = 0;
                    self.strike(note_at_field(cx, b.x), speed);
                }
            }
            self.balls[i] = b;
        }
    }
}

/// The note a bounce at `x` pixels across the field plays: GLIDE's columns over the field's width.
pub fn note_at_field(cx: &Ctx, x: f32) -> u8 {
    note_at(cx, (x / FW).clamp(0.0, 0.9999) * AW as f32)
}

impl Surface for Orbit {
    fn touch(&mut self, t: Touch, _cx: &Ctx) {
        match t {
            Touch::Down(x, y) => {
                if inside(CLEAR, x, y) {
                    self.clear();
                } else if inside(GRAV, x, y) {
                    self.grav_touch = true;
                    self.set = Some(grav_at(y));
                } else if x < FW && y >= FY && y < FY + FH {
                    self.drag = Some([(x, y - FY); 4]);
                }
            }
            Touch::Move(x, y) => {
                if self.grav_touch {
                    self.set = Some(grav_at(y));
                } else if let Some(d) = self.drag.as_mut() {
                    d[0] = (x.clamp(0.0, FW), (y - FY).clamp(0.0, FH));
                }
            }
            Touch::Up => {
                if let Some(d) = self.drag.take() {
                    // the flick: where the finger went over its last three frames
                    self.throw(d[0].0, d[0].1, (d[0].0 - d[3].0) / 3.0, (d[0].1 - d[3].1) / 3.0);
                }
                self.grav_touch = false;
            }
        }
    }
    fn tick(&mut self, cx: &Ctx, out: &mut Play) {
        if let Some(d) = self.drag.as_mut() {
            d[3] = d[2];
            d[2] = d[1];
            d[1] = d[0];
        }
        // the left hand over its sensor is the gravity; with no hand there, the row is
        out.own_hands = true;
        self.gravity = cx.sensors[0].unwrap_or(cx.gravity).clamp(0.0, 1.0);
        if let Some(v) = self.set.take() {
            out.set = Some((P_GRAV, v));
        }
        self.step(cx, self.gravity * GMAX);
        for r in self.ring.iter_mut() {
            if r.1 > 0 {
                if r.3 {
                    r.3 = false;
                } else {
                    out.notes[r.0 as usize] = out.notes[r.0 as usize].max(r.2);
                }
                r.1 -= 1;
            }
        }
    }
    fn paint(&self, c: &mut Canvas, cx: &Ctx) {
        let light = cx.light();
        let (fx, fy) = (AX as f32 + FX, AY as f32 + FY);
        let n = self.count();
        let w = text(c, "BALLS", AX + 4, AY + 31, Face::R14, DIM, -1, 2.5);
        text(c, &format!("{n} / {BALLS}"), AX + 4 + w + 12, AY + 31, Face::M14, INK, -1, 1.5);
        word(c, "CLEAR", AX + CLEAR.0 + CLEAR.2 / 2, AY + 31, false, n > 0, light);
        // the field: its four edges, and the pitch columns under it
        c.rect_a(fx as i32, fy as i32, FW as i32, FH as i32, INK, 0.03);
        for (x, y, w, h) in [(0, 0, FW as i32, 1), (0, FH as i32 - 1, FW as i32, 1), (0, 0, 1, FH as i32), (FW as i32 - 1, 0, 1, FH as i32)] {
            c.rect(fx as i32 + x, fy as i32 + y, w, h, LINE2);
        }
        let cols = columns(cx);
        let cw = FW / cols as f32;
        let per = music_scales::intervals(cx.scale).len();
        for i in 0..cols {
            let x = fx + i as f32 * cw;
            if i > 0 {
                c.rect(x as i32, (fy + FH) as i32 - 5, 1, 5, LINE2);
            }
            let tonic = !cx.hits && i % per == 0;
            if tonic || cx.hits && cw >= 30.0 {
                let name = if cx.hits { HIT_NAMES[i].chars().take(4).collect() } else { note_name(cx.tonic + degree_semis(cx.scale, i as i32)) };
                text(c, &name, (x + cw / 2.0) as i32, AY + AH - 5, Face::M14, DIM, 0, 1.0);
            }
        }
        for b in self.balls.iter().filter(|b| b.alive) {
            let (px, py) = (fx + b.x, fy + b.y);
            if b.hit < 8 {
                let k = 1.0 - b.hit as f32 / 8.0;
                halo(c, px, py, &[(20.0, 0.10 * k), (14.0, 0.16 * k)], 0.0, light);
            }
            // a short tail the way it came
            c.line(px, py, px - b.vx * 2.5, py - b.vy * 2.5, 2.0, LINE2);
            c.circle(px, py, R, if b.hit < 4 { INK } else { light });
        }
        if let Some(d) = &self.drag {
            c.ring(fx + d[0].0, fy + d[0].1, R + 3.0, 1.5, INK);
        } else if n == 0 {
            text(c, "FLICK TO THROW A BALL", (fx + FW / 2.0) as i32, (fy + FH / 2.0) as i32 - 4, Face::R14, DIM, 0, 2.0);
            text(c, "EVERY BOUNCE IS A NOTE", (fx + FW / 2.0) as i32, (fy + FH / 2.0) as i32 + 18, Face::R14, DIM, 0, 2.0);
        }
        // GRAVITY: a rule down the strip that fills from the top, a dot at the value
        let gx = AX + GRAV.0 + GRAV.2 / 2;
        let (g0, g1) = (AY + GRAV.1 + 8, AY + GRAV.1 + GRAV.3 - 8);
        c.rect(gx, g0, 1, g1 - g0, LINE);
        let gy = g0 + ((g1 - g0) as f32 * self.gravity) as i32;
        c.rect(gx - 1, g0, 2, gy - g0, light);
        c.circle(gx as f32, gy as f32, 6.0, INK);
        text(c, "GRAVITY", AX + AW, AY + 31, Face::R14, DIM, 1, 1.5);
        text(c, &format!("{:.0}", self.gravity * 100.0), gx, AY + AH - 5, Face::M14, INK, 0, 1.0);
    }
    fn let_go(&mut self) {
        self.clear();
        self.drag = None;
        self.grav_touch = false;
        self.set = None;
    }
}
