//! GLIDE: hold and drag to sing. Left to right is pitch, two octaves of the key from the lane's tonic (always a note
//! of the scale); up and down is the left-hand control (TONE unless the lane's Left hand row says otherwise). Moving
//! to another note is played legato: the new note goes down before the old one comes up, and the lane's own voice
//! then slides to it over the Glide time (an instrument played through "Plays" slides only if it has its own glide).
//! A trail follows the finger. On a HITS lane the eight hits lie across the width.

use super::{Ctx, Play, Surface, Touch, AH, AW, AX, AY};
use crate::app::music_scales;
use crate::apps::encore::model::{degree_semis, note_name, HIT_NAMES, HIT_NOTES};
use crate::apps::encore::draw::{arrow, halo, text, Face};
use crate::apps::encore::ui::{DIM, INK};
use crate::apps::pedalboard::canvas::Canvas;

pub const TRAIL: usize = 28;

pub struct Glide {
    pub at: Option<(f32, f32)>,
    note: Option<u8>,
    /// The note just left, held one more tick so the two overlap.
    leaving: Option<u8>,
    trail: [(f32, f32, u8); TRAIL],
    head: usize,
}

/// How many columns the width has: two octaves of the scale and the tonic above, or the eight hits.
pub fn columns(cx: &Ctx) -> usize {
    if cx.hits {
        8
    } else {
        music_scales::intervals(cx.scale).len() * 2 + 1
    }
}

/// The note at `x` pixels from the surface's left edge.
pub fn note_at(cx: &Ctx, x: f32) -> u8 {
    let n = columns(cx);
    let col = ((x / AW as f32 * n as f32) as usize).min(n - 1);
    if cx.hits {
        HIT_NOTES[col]
    } else {
        (cx.tonic + degree_semis(cx.scale, col as i32)).clamp(0, 127) as u8
    }
}

/// The control value at `y` pixels from the surface's top edge: 1 at the top.
pub fn value_at(y: f32) -> f32 {
    (1.0 - (y - 24.0) / (AH as f32 - 48.0)).clamp(0.0, 1.0)
}

impl Glide {
    pub fn new() -> Glide {
        Glide { at: None, note: None, leaving: None, trail: [(0.0, 0.0, 0); TRAIL], head: 0 }
    }
    pub fn note(&self) -> Option<u8> {
        self.note
    }
}

impl Surface for Glide {
    fn touch(&mut self, t: Touch, cx: &Ctx) {
        match t {
            Touch::Down(x, y) | Touch::Move(x, y) => {
                let (x, y) = (x.clamp(0.0, AW as f32 - 1.0), y.clamp(0.0, AH as f32 - 1.0));
                self.at = Some((x, y));
                let n = note_at(cx, x);
                if self.note != Some(n) {
                    self.leaving = self.note;
                    self.note = Some(n);
                }
                self.trail[self.head] = (x, y, 255);
                self.head = (self.head + 1) % TRAIL;
            }
            Touch::Up => {
                self.at = None;
                self.note = None;
                self.leaving = None;
            }
        }
    }
    fn tick(&mut self, _cx: &Ctx, out: &mut Play) {
        if let Some(n) = self.note {
            out.notes[n as usize] = 100;
        }
        if let Some(n) = self.leaving.take() {
            out.notes[n as usize] = 100;
        }
        if let Some((_, y)) = self.at {
            out.hands[0] = Some(value_at(y));
        }
        for p in self.trail.iter_mut() {
            p.2 = p.2.saturating_sub(9);
        }
    }
    fn paint(&self, c: &mut Canvas, cx: &Ctx) {
        let light = cx.light();
        let n = columns(cx);
        let cw = AW as f32 / n as f32;
        let over = self.at.map(|(px, _)| ((px / cw) as usize).min(n - 1));
        for i in 0..n {
            let x = AX as f32 + i as f32 * cw;
            let tonic = !cx.hits && i % music_scales::intervals(cx.scale).len() == 0;
            let on = over == Some(i);
            let (x0, x1) = (x.round() as i32 + 1, (x + cw).round() as i32 - 1);
            c.rect_a(x0, AY, x1 - x0, AH - 24, if on { light } else { INK }, if on { 0.16 } else if tonic { 0.07 } else { 0.03 });
            // every column is named where there is room, else the tonics and the one under the finger (a tonic
            // right beside the finger gives way to it)
            let beside = over.is_some_and(|o| o != i && o.abs_diff(i) < 2);
            if cw >= 40.0 || on || (tonic && !beside) {
                let name = if cx.hits { HIT_NAMES[i].chars().take(4).collect() } else { note_name(cx.tonic + degree_semis(cx.scale, i as i32)) };
                text(c, &name, (x + cw / 2.0) as i32, AY + AH - 5, Face::M14, if on { INK } else { DIM }, 0, 1.0);
            }
        }
        for (x, y, a) in self.trail.iter() {
            if *a > 0 {
                let k = *a as f32 / 255.0;
                c.circle_a(AX as f32 + x, AY as f32 + y, 2.0 + 7.0 * k, light, 0.08 + 0.5 * k);
            }
        }
        let w = text(c, "TONE", AX + 8, AY + 20, Face::R14, DIM, -1, 2.0);
        arrow(c, (AX + 8 + w + 11) as f32, AY as f32 + 15.0, true, DIM);
        if let Some((x, y)) = self.at {
            let (px, py) = (AX as f32 + x, AY as f32 + y);
            halo(c, px, py, &[(30.0, 0.08), (21.0, 0.12), (14.0, 0.2)], 0.0, light);
            c.circle(px, py, 7.0, INK);
        } else {
            text(c, "HOLD AND DRAG  \u{b7}  ACROSS IS PITCH", AX + AW / 2, AY + (AH - 24) / 2 + 5, Face::R14, DIM, 0, 2.0);
        }
    }
    fn let_go(&mut self) {
        self.touch(Touch::Up, &Ctx { tonic: 60, scale: 0, hits: false, rgb: 0, pad_held: [false; 8], pad_hit: [false; 8], in_hands: false, pair: 0 });
    }
}
