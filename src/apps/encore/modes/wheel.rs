//! WHEEL: the chords of the key round a wheel, the chord on the tonic at the top and the others clockwise (seven in
//! a seven-note scale). Touch a chord and it sounds for as long as the finger is down. How far out the finger is
//! sets the voicing, and dragging outward widens it: CLOSE near the hub (root, third, fifth), WIDE in the middle
//! (with the root an octave up), OPEN at the rim (root, fifth, octave, the third above it and the fifth above that).
//! A tap on the hub strums the last chord from its lowest note up, in the last voicing, and lets it ring.
//! The play pads pick chords too (pad 1 the tonic's chord ... pad 8 the tonic's an octave up), held while the pad is
//! down, in the voicing of the **Wheel voicing** row; they play no notes of their own in this mode.
//!
//! The chords are built in thirds of the scale, as in STRUM, so they are always notes of the key; in a five-note
//! scale "a third" is two scale steps. On a HITS lane the wheel is the eight hits and the hub strikes the last again.

use super::{Ctx, Play, Surface, Touch, AH, AW, AX, AY};
use crate::app::music_scales;
use crate::apps::encore::model::{degree_semis, note_name, HIT_NAMES, HIT_NOTES, P_VOICING};
use crate::apps::encore::ui::{DIM, INK, LINE2, TICK};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::{text, Face};
use std::f32::consts::TAU;

/// The wheel's middle and radii, from the surface's top-left corner.
pub const CX: f32 = AW as f32 / 2.0;
pub const CY: f32 = AH as f32 / 2.0;
pub const HUB_R: f32 = 36.0;
pub const RIM_R: f32 = 152.0;
/// Where CLOSE ends and where WIDE ends, as radii.
pub const BANDS: [f32; 2] = [82.0, 118.0];
pub const VOICINGS: [&str; 3] = ["CLOSE", "WIDE", "OPEN"];
/// The scale steps of each voicing above the chord's root.
const SHAPES: [&[i32]; 3] = [&[0, 2, 4], &[0, 2, 4, 7], &[0, 4, 7, 9, 11]];
pub const MAXV: usize = 5;
/// Frames a strummed note rings, and frames between one string and the next.
pub const RING: u8 = 40;
pub const STEP: u8 = 2;
const ROMAN: [&str; 8] = ["I", "II", "III", "IV", "V", "VI", "VII", "VIII"];

pub struct Wheel {
    /// The chord and voicing under the finger.
    pub held: Option<(usize, usize)>,
    /// The last chord and voicing touched (what the hub strums).
    pub chord: usize,
    pub voicing: usize,
    /// The strum: for each note of the chord, frames until it starts and frames it then rings.
    strum: [(u8, u8); MAXV],
    hub: u8,
    set: Option<i32>,
}

/// How many chords the wheel has: one for every note of the scale, at most eight; the eight hits on a HITS lane.
pub fn chords(cx: &Ctx) -> usize {
    if cx.hits {
        8
    } else {
        music_scales::intervals(cx.scale).len().clamp(3, 8)
    }
}

/// The notes of chord `k` in voicing `v`, lowest first.
pub fn chord_notes(cx: &Ctx, k: usize, v: usize) -> ([u8; MAXV], usize) {
    let mut out = [0u8; MAXV];
    if cx.hits {
        out[0] = HIT_NOTES[k % 8];
        return (out, 1);
    }
    let shape = SHAPES[v.min(2)];
    for (i, d) in shape.iter().enumerate() {
        out[i] = (cx.tonic + degree_semis(cx.scale, k as i32 + d)).clamp(0, 127) as u8;
    }
    (out, shape.len())
}

/// What is at (x, y) of the surface: the hub, or a chord and the voicing of that radius.
pub fn at(cx: &Ctx, x: f32, y: f32) -> Option<Result<(usize, usize), ()>> {
    let (dx, dy) = (x - CX, y - CY);
    let r = (dx * dx + dy * dy).sqrt();
    if r <= HUB_R {
        return Some(Err(()));
    }
    if r > RIM_R + 6.0 {
        return None;
    }
    let n = chords(cx);
    // the angle clockwise from straight up; chord 0 is centred on the top
    let a = (dx.atan2(-dy) / TAU + 0.5 / n as f32).rem_euclid(1.0);
    Some(Ok((((a * n as f32) as usize).min(n - 1), voicing_at(r))))
}

pub fn voicing_at(r: f32) -> usize {
    if r < BANDS[0] {
        0
    } else if r < BANDS[1] {
        1
    } else {
        2
    }
}

/// A flat wedge of a ring: from radius `r0` to `r1`, `half` turns either side of `turn` (clockwise from the top).
/// Its edges are smoothed by four samples a pixel.
fn wedge(c: &mut Canvas, cx: f32, cy: f32, r0: f32, r1: f32, turn: f32, half: f32, rgb: u32, alpha: f32) {
    let (x0, x1, y0, y1) = ((cx - r1) as i32 - 1, (cx + r1) as i32 + 1, (cy - r1) as i32 - 1, (cy + r1) as i32 + 1);
    for y in y0..=y1 {
        for x in x0..=x1 {
            let mut n = 0;
            for (sx, sy) in [(0.25f32, 0.25f32), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                let (dx, dy) = (x as f32 + sx - cx, y as f32 + sy - cy);
                let r = (dx * dx + dy * dy).sqrt();
                if r < r0 || r > r1 {
                    continue;
                }
                let d = (dx.atan2(-dy) / TAU - turn + 0.5).rem_euclid(1.0) - 0.5;
                n += (d.abs() <= half) as i32;
            }
            if n > 0 {
                c.put(x, y, rgb, alpha * n as f32 / 4.0);
            }
        }
    }
}

/// A point of the wheel: `turn` 0..1 clockwise from the top, at radius `r`.
pub fn point(turn: f32, r: f32) -> (f32, f32) {
    let a = turn * TAU;
    (CX + r * a.sin(), CY - r * a.cos())
}

impl Wheel {
    pub fn new() -> Wheel {
        Wheel { held: None, chord: 0, voicing: 0, strum: [(0, 0); MAXV], hub: 0, set: None }
    }
    pub fn strumming(&self) -> bool {
        self.strum.iter().any(|s| s.1 > 0)
    }
}

impl Surface for Wheel {
    fn touch(&mut self, t: Touch, cx: &Ctx) {
        match t {
            Touch::Down(x, y) => match at(cx, x, y) {
                Some(Err(())) => {
                    for (i, s) in self.strum.iter_mut().enumerate() {
                        *s = (1 + i as u8 * STEP, RING);
                    }
                    self.hub = 10;
                }
                Some(Ok((k, v))) => {
                    self.held = Some((k, v));
                    self.chord = k;
                    self.voicing = v;
                    self.set = Some(v as i32);
                    self.strum = [(0, 0); MAXV];
                }
                None => {}
            },
            Touch::Move(x, y) => {
                // the chord stays the one touched; only how far out the finger is changes, and with it the voicing
                if let Some((k, _)) = self.held {
                    let r = ((x - CX).powi(2) + (y - CY).powi(2)).sqrt();
                    let v = voicing_at(r.max(HUB_R + 1.0));
                    if self.voicing != v {
                        self.set = Some(v as i32);
                    }
                    self.held = Some((k, v));
                    self.voicing = v;
                }
            }
            Touch::Up => self.held = None,
        }
    }
    fn tick(&mut self, cx: &Ctx, out: &mut Play) {
        let n = chords(cx);
        self.chord = self.chord.min(n - 1);
        self.hub = self.hub.saturating_sub(1);
        if let Some(v) = self.set.take() {
            out.set = Some((P_VOICING, v));
        }
        let sound = |k: usize, v: usize, up: i32, out: &mut Play| {
            let (notes, len) = chord_notes(cx, k, v);
            for note in notes.iter().take(len) {
                let i = (*note as i32 + up).clamp(0, 127) as usize;
                out.notes[i] = out.notes[i].max(100);
            }
        };
        if let Some((k, v)) = self.held {
            sound(k.min(n - 1), v, 0, out);
        }
        // the play pads: a chord each, in the row's voicing
        for p in 0..8 {
            if cx.pad_hit[p] {
                self.chord = p.min(n - 1);
                self.voicing = cx.voicing.min(2);
            }
            if cx.pad_held[p] {
                if cx.hits {
                    out.notes[HIT_NOTES[p] as usize] = 100;
                } else if p >= n || p == 7 {
                    sound(0, cx.voicing.min(2), 12, out);
                } else {
                    sound(p, cx.voicing.min(2), 0, out);
                }
            }
        }
        // the strum: each note starts a little after the one below it and rings by itself
        let (notes, len) = chord_notes(cx, self.chord, self.voicing);
        for (i, s) in self.strum.iter_mut().enumerate() {
            if i >= len {
                *s = (0, 0);
                continue;
            }
            if s.0 > 0 {
                s.0 -= 1;
            } else if s.1 > 0 {
                let k = notes[i] as usize;
                out.notes[k] = out.notes[k].max(96);
                s.1 -= 1;
            }
        }
    }
    fn paint(&self, c: &mut Canvas, cx: &Ctx) {
        let light = cx.light();
        let n = chords(cx);
        let (ox, oy) = (AX as f32, AY as f32);
        // the three bands of voicing, and the spokes between the chords
        for r in [HUB_R, BANDS[0], BANDS[1], RIM_R] {
            c.ring(ox + CX, oy + CY, r, 1.0, if r == RIM_R || r == HUB_R { TICK } else { LINE2 });
        }
        for k in 0..n {
            let t = (k as f32 + 0.5) / n as f32;
            let (a, b) = (point(t, HUB_R), point(t, RIM_R));
            c.line(ox + a.0, oy + a.1, ox + b.0, oy + b.1, 1.0, LINE2);
        }
        // the chord that sounds: its wedge, filled out to the voicing's band
        let lit = self.held.or(self.strumming().then_some((self.chord, self.voicing)));
        if let Some((k, v)) = lit {
            let outer = [BANDS[0], BANDS[1], RIM_R][v.min(2)];
            wedge(c, ox + CX, oy + CY, HUB_R + 3.0, outer - 2.0, k as f32 / n as f32, 0.5 / n as f32 - 0.006, light, if self.held.is_some() { 0.5 } else { 0.3 });
        }
        for k in 0..n {
            let t = k as f32 / n as f32;
            let on = lit.is_some_and(|l| l.0 == k);
            let p = point(t, 100.0);
            let (big, small) = if cx.hits {
                (HIT_NAMES[k].chars().take(5).collect::<String>(), String::new())
            } else {
                (ROMAN[k.min(7)].to_string(), note_name(chord_notes(cx, k, 0).0[0] as i32))
            };
            if cx.hits {
                text(c, &big, (ox + p.0) as i32, (oy + p.1) as i32 + 5, Face::M14, if on { INK } else { DIM }, 0, 1.0);
            } else {
                text(c, &big, (ox + p.0) as i32, (oy + p.1) as i32 + 4, Face::C24, if on { INK } else { DIM }, 0, 1.0);
                let q = point(t, 136.0);
                text(c, &small, (ox + q.0) as i32, (oy + q.1) as i32 + 5, Face::M14, if on { INK } else { TICK }, 0, 0.5);
            }
        }
        // the hub
        if self.hub > 0 {
            c.circle_a(ox + CX, oy + CY, HUB_R - 3.0, light, 0.45);
        }
        text(c, "STRUM", (ox + CX) as i32, (oy + CY) as i32 + 5, Face::M14, INK, 0, 1.0);
        if !cx.hits {
            text(c, VOICINGS[self.voicing.min(2)], AX + 4, AY + 18, Face::M14, INK, -1, 2.0);
            text(c, "OUT IS WIDER", AX + AW, AY + 18, Face::R14, DIM, 1, 1.5);
        }
    }
    fn let_go(&mut self) {
        self.held = None;
        self.strum = [(0, 0); MAXV];
        self.hub = 0;
        self.set = None;
    }
    fn takes_pads(&self) -> bool {
        true
    }
}
