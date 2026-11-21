//! AIR: hands only, an instrument played in the air and always in key. The left hand's height over its sensor is the
//! pitch: two octaves of the key from the lane's tonic (GLIDE's notes), snapped, and the lane's own voice slides
//! from one to the next over the Glide time. The right hand's height is the loudness, and it has to be there for a
//! note to sound: take it away and the note stops. Small quick movements of the right hand are vibrato (the
//! **Air vibrato** row is how much: up to a semitone each way at 100 %).
//!
//! There is nothing to touch. The hands act on a lane that is in the player's hands (its pad held, or HOLD), like
//! every hand control; a touch anywhere on the surface holds the lane. The screen shows the two hands and the note.
//!
//! Loudness and vibrato act on the lane's own voice: the engine multiplies the lane's level by the right hand
//! (`engine.rs`, a lane in AIR) and bends its own synth. An instrument played through "Plays" gets the notes, with
//! the right hand as the note's velocity, and its level through the lane's strip; it gets no vibrato.

use super::glide::columns;
use super::{Ctx, Play, Surface, Touch, AH, AW, AX, AY};
use crate::app::music_scales;
use crate::apps::encore::model::{degree_semis, note_name, HIT_NAMES, HIT_NOTES};
use crate::apps::encore::ui::{DIM, INK, LINE2, TICK};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::{halo, text, Face};

/// The two hand columns: x of their middle line, and the top and bottom of their travel, from the surface's corner.
pub const COL_X: [i32; 2] = [52, AW - 52];
pub const COL_Y: (i32, i32) = (40, AH - 40);

pub struct Air {
    /// The row the left hand is on.
    row: Option<usize>,
    note: Option<u8>,
    leaving: Option<u8>,
    /// The right hand, smoothed: what it is doing apart from its small quick movements.
    slow: f32,
    /// The hands as last seen, for the picture.
    hands: [Option<f32>; 2],
    pub bend: f32,
}

impl Air {
    pub fn new() -> Air {
        Air { row: None, note: None, leaving: None, slow: 0.0, hands: [None; 2], bend: 0.0 }
    }
    pub fn note(&self) -> Option<u8> {
        self.note
    }
}

fn row_note(cx: &Ctx, row: usize) -> u8 {
    if cx.hits {
        HIT_NOTES[row % 8]
    } else {
        (cx.tonic + degree_semis(cx.scale, row as i32)).clamp(0, 127) as u8
    }
}

impl Surface for Air {
    fn touch(&mut self, _t: Touch, _cx: &Ctx) {}
    fn tick(&mut self, cx: &Ctx, out: &mut Play) {
        self.hands = cx.sensors;
        let rows = columns(cx);
        // the left hand picks the row; it has to move a fifth of a row past an edge to leave the row it is on
        self.row = cx.sensors[0].map(|v| {
            let at = v.clamp(0.0, 0.9999) * rows as f32;
            match self.row {
                Some(r) if at > r as f32 - 0.2 && at < r as f32 + 1.2 => r,
                _ => (at as usize).min(rows - 1),
            }
        });
        let (Some(row), Some(loud)) = (self.row, cx.sensors[1]) else {
            // one hand alone makes no sound
            self.note = None;
            self.leaving = None;
            self.bend = 0.0;
            self.slow = cx.sensors[1].unwrap_or(0.0);
            return;
        };
        let n = row_note(cx, row);
        if self.note != Some(n) {
            // legato: the old note is held one more frame, so the voice slides instead of starting again
            self.leaving = self.note;
            if self.note.is_none() {
                self.slow = loud;
            }
            self.note = Some(n);
        }
        let vel = (24.0 + 103.0 * loud.clamp(0.0, 1.0)) as u8;
        out.notes[n as usize] = vel;
        if let Some(l) = self.leaving.take() {
            out.notes[l as usize] = out.notes[l as usize].max(vel);
        }
        // vibrato: what is left of the right hand when its slow movement is taken out
        self.slow += (loud - self.slow) * 0.12;
        self.bend = ((loud - self.slow) * 30.0).clamp(-1.0, 1.0) * cx.vibrato;
        out.bend = self.bend;
    }
    fn paint(&self, c: &mut Canvas, cx: &Ctx) {
        let light = cx.light();
        let rows = columns(cx);
        let (y0, y1) = (AY + COL_Y.0, AY + COL_Y.1);
        let span = (y1 - y0) as f32;
        let per = music_scales::intervals(cx.scale).len();
        // the left column: a rung for every note of the key, the tonics longer and named
        let lx = AX + COL_X[0];
        for r in 0..=rows {
            let y = y1 - (span * r as f32 / rows as f32) as i32;
            let tonic = !cx.hits && r % per == 0;
            c.rect(lx - if tonic { 16 } else { 8 }, y, if tonic { 32 } else { 16 }, 1, if tonic { TICK } else { LINE2 });
        }
        if let Some(r) = self.row {
            let (ya, yb) = (y1 - (span * (r + 1) as f32 / rows as f32) as i32, y1 - (span * r as f32 / rows as f32) as i32);
            c.rect_a(lx - 20, ya + 1, 40, yb - ya - 1, light, if self.note.is_some() { 0.5 } else { 0.18 });
        }
        // the right column: a rule that fills with the loudness
        let rx = AX + COL_X[1];
        c.rect(rx, y0, 1, y1 - y0, LINE2);
        if let Some(v) = self.hands[1] {
            let y = y1 - (span * v.clamp(0.0, 1.0)) as i32;
            c.rect(rx - 1, y, 3, y1 - y, light);
        }
        for h in 0..2 {
            let x = AX + COL_X[h];
            match self.hands[h] {
                Some(v) => {
                    let y = y1 as f32 - span * v.clamp(0.0, 1.0);
                    halo(c, x as f32, y, &[(26.0, 0.07), (18.0, 0.11), (12.0, 0.18)], 0.0, light);
                    c.circle(x as f32, y, 7.0, INK);
                }
                None => c.ring(x as f32, y1 as f32, 7.0, 1.5, TICK),
            }
            text(c, if h == 0 { "LEFT HAND" } else { "RIGHT HAND" }, x, AY + 20, Face::R14, DIM, 0, 1.5);
            text(c, if h == 0 { "PITCH" } else { "LOUDNESS" }, x, AY + AH - 8, Face::M14, if self.hands[h].is_some() { INK } else { DIM }, 0, 2.0);
        }
        // the note, in the middle
        let mx = AX + AW / 2;
        let name = |n: u8| if cx.hits { HIT_NAMES[HIT_NOTES.iter().position(|h| *h == n).unwrap_or(0)].to_string() } else { note_name(n as i32) };
        match (self.note, self.row) {
            (Some(n), _) => {
                text(c, &name(n), mx, AY + AH / 2 + 12, Face::C46, INK, 0, 3.0);
                // the vibrato: a short rule that leans with the bend
                let d = (self.bend * 22.0) as i32;
                c.rect(mx - 24, AY + AH / 2 + 34, 48, 1, LINE2);
                c.rect(mx + d.min(0), AY + AH / 2 + 33, d.abs().max(1), 3, light);
            }
            (None, Some(r)) => {
                text(c, &name(row_note(cx, r)), mx, AY + AH / 2 + 12, Face::C46, TICK, 0, 3.0);
                text(c, "RIGHT HAND FOR SOUND", mx, AY + AH / 2 + 44, Face::R14, DIM, 0, 1.5);
            }
            _ => {
                if cx.in_hands {
                    text(c, "HANDS OVER", mx, AY + AH / 2 - 6, Face::R14, DIM, 0, 2.0);
                    text(c, "THE SENSORS", mx, AY + AH / 2 + 14, Face::R14, DIM, 0, 2.0);
                } else {
                    text(c, "TOUCH HERE TO", mx, AY + AH / 2 - 6, Face::R14, DIM, 0, 2.0);
                    text(c, "HOLD THE LANE", mx, AY + AH / 2 + 14, Face::R14, DIM, 0, 2.0);
                }
            }
        }
    }
    fn let_go(&mut self) {
        *self = Air::new();
    }
}
