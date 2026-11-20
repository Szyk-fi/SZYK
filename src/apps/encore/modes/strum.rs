//! STRUM: six strings across the screen, tuned to a chord of the key. The play pads pick the chord (pad 1 the chord
//! on the tonic, pad 2 the one on the second step, up to pad 7; pad 8 is the tonic chord an octave up). A swipe
//! across the strings strums them, and the faster the swipe the louder; a single touch plucks the nearest string.
//! A string rings for about two thirds of a second (the lane's voice decides how it fades). On a HITS lane the six
//! strings are the first six hits.
//!
//! The chord is built in thirds of the scale (root, third, fifth, then the same an octave up), so it is always made
//! of notes of the key; in a five-note scale "a third" is two scale steps, which is not always a third.

use super::{Ctx, Play, Surface, Touch, AH, AW, AX, AY};
use crate::apps::encore::model::{degree_semis, note_name, HIT_NAMES, HIT_NOTES};
use crate::apps::encore::draw::{text, Face};
use crate::apps::encore::ui::{DIM, INK, TICK};
use crate::apps::pedalboard::canvas::Canvas;

pub const STRINGS: usize = 6;
/// Frames a plucked string is held.
pub const RING: u8 = 40;
const TOP: f32 = 64.0;
const GAP: f32 = 38.0;

pub struct Strum {
    /// The chord: a scale degree, 0..7.
    pub chord: usize,
    ring: [u8; STRINGS],
    vel: [u8; STRINGS],
    /// One frame of silence before a string that is still ringing is struck again, so it is a new note.
    gap: [bool; STRINGS],
    last: Option<(f32, f32)>,
}

/// The y of string `i` (0 = the lowest note, at the bottom) from the surface's top.
pub fn string_y(i: usize) -> f32 {
    TOP + (STRINGS - 1 - i) as f32 * GAP
}

/// The note of string `i` for chord `chord`.
pub fn string_note(cx: &Ctx, chord: usize, i: usize) -> u8 {
    if cx.hits {
        return HIT_NOTES[i % 8];
    }
    let (base, up) = if chord >= 7 { (0, 12) } else { (chord as i32, 0) };
    let deg = base + [0, 2, 4][i % 3];
    let oct = (i / 3) as i32 * 12;
    (cx.tonic + up + oct + degree_semis(cx.scale, deg)).clamp(0, 127) as u8
}

impl Strum {
    pub fn new() -> Strum {
        Strum { chord: 0, ring: [0; STRINGS], vel: [0; STRINGS], gap: [false; STRINGS], last: None }
    }
    fn pluck(&mut self, i: usize, vel: u8) {
        self.gap[i] = self.ring[i] > 0;
        self.ring[i] = RING;
        self.vel[i] = vel.clamp(20, 127);
    }
    pub fn ringing(&self, i: usize) -> bool {
        self.ring[i] > 0
    }
}

impl Surface for Strum {
    fn touch(&mut self, t: Touch, _cx: &Ctx) {
        match t {
            Touch::Down(x, y) => {
                // a single touch plucks the nearest string
                let i = (0..STRINGS).min_by(|a, b| (string_y(*a) - y).abs().total_cmp(&(string_y(*b) - y).abs())).unwrap_or(0);
                if (string_y(i) - y).abs() <= GAP / 2.0 {
                    self.pluck(i, 96);
                }
                self.last = Some((x, y));
            }
            Touch::Move(x, y) => {
                if let Some((_, ly)) = self.last {
                    // every string between the last place and this one is struck; the distance moved in one frame
                    // is the speed, and the speed is the loudness
                    let vel = (40.0 + (y - ly).abs() * 2.2).min(127.0) as u8;
                    for i in 0..STRINGS {
                        let sy = string_y(i);
                        if (ly < sy && y >= sy) || (ly > sy && y <= sy) {
                            self.pluck(i, vel);
                        }
                    }
                }
                self.last = Some((x, y));
            }
            Touch::Up => self.last = None,
        }
    }
    fn tick(&mut self, cx: &Ctx, out: &mut Play) {
        for k in 0..8 {
            if cx.pad_hit[k] {
                self.chord = k;
            }
        }
        for i in 0..STRINGS {
            if self.ring[i] > 0 {
                if self.gap[i] {
                    self.gap[i] = false;
                } else {
                    let n = string_note(cx, self.chord, i) as usize;
                    out.notes[n] = out.notes[n].max(self.vel[i]);
                }
                self.ring[i] -= 1;
            }
        }
    }
    fn paint(&self, c: &mut Canvas, cx: &Ctx) {
        let light = cx.light();
        let names = ["I", "II", "III", "IV", "V", "VI", "VII", "I UP"];
        if cx.hits {
            text(c, "HITS", AX + 4, AY + 36, Face::C24, INK, -1, 3.0);
        } else {
            let w = text(c, &format!("CHORD {}", names[self.chord.min(7)]), AX + 4, AY + 36, Face::C24, INK, -1, 3.0);
            text(c, &note_name(string_note(cx, self.chord, 0) as i32), AX + 4 + w + 14, AY + 36, Face::M14, DIM, -1, 1.0);
        }
        text(c, "PADS PICK THE CHORD", AX + AW, AY + 33, Face::R14, DIM, 1, 2.0);
        text(c, "SWIPE TO STRUM  \u{b7}  TOUCH TO PLUCK", AX + AW / 2, AY + AH - 5, Face::R14, DIM, 0, 2.0);
        for i in 0..STRINGS {
            let y = (AY as f32 + string_y(i)) as i32;
            let k = self.ring[i] as f32 / RING as f32;
            c.rect(AX + 48, y, AW - 48, 1, TICK);
            if self.ring[i] > 0 {
                c.rect_a(AX + 48, y - 1, AW - 48, 3, light, 0.35 + 0.65 * k);
            }
            let name = if cx.hits { HIT_NAMES[i % 8].chars().take(4).collect() } else { note_name(string_note(cx, self.chord, i) as i32) };
            text(c, &name, AX + 4, y + 5, Face::M14, if self.ring[i] > 0 { INK } else { DIM }, -1, 1.0);
        }
    }
    fn let_go(&mut self) {
        self.ring = [0; STRINGS];
        self.gap = [false; STRINGS];
        self.last = None;
    }
    fn takes_pads(&self) -> bool {
        true
    }
}
