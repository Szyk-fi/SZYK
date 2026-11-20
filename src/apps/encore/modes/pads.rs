//! PADS, the first play mode: the eight play pads play the lane (scale notes up from the lane's tonic, or the eight
//! drum hits), on the pad grid and on screen. The screen shows the lane's big ring and the two hand bars.
//!
//! The app holds the pads' notes itself (a pad's note stays on the lane it was pressed on, even if another lane is
//! taken while it is down), so this surface has nothing to add: it exists so that PADS is a mode like the others.

use super::{Ctx, Play, Surface, Touch};
use crate::apps::encore::model::{degree_semis, HIT_NOTES};
use crate::apps::pedalboard::canvas::Canvas;

pub struct Pads;

/// The note play pad `k` (0 lowest .. 7) plays.
pub fn pad_note(cx: &Ctx, k: usize) -> u8 {
    if cx.hits {
        HIT_NOTES[k % 8]
    } else {
        (cx.tonic + degree_semis(cx.scale, k as i32)).clamp(0, 127) as u8
    }
}

impl Surface for Pads {
    fn touch(&mut self, _t: Touch, _cx: &Ctx) {}
    fn tick(&mut self, _cx: &Ctx, _out: &mut Play) {}
    fn paint(&self, _c: &mut Canvas, _cx: &Ctx) {}
    fn let_go(&mut self) {}
}
