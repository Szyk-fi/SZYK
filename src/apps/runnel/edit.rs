//! Block editing on the project's data: copy, clear, paste and transpose. Pure functions of a `Project`, so each can be
//! tested without a screen. The app wraps each call in one undo step.

use super::model::*;

/// A copied block: `rows` rows of `tracks` tracks, row by row.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Clip {
    pub rows: usize,
    pub tracks: usize,
    pub cells: Vec<Step>,
}

impl Clip {
    pub fn at(&self, r: usize, t: usize) -> Step {
        self.cells[r * self.tracks + t]
    }
}

pub fn copy(p: &Project, pat: usize, b: Block) -> Clip {
    let mut cells = Vec::with_capacity(b.rows() * b.tracks());
    for r in b.r0..=b.r1 {
        for t in b.t0..=b.t1 {
            cells.push(p.step(pat, r, t));
        }
    }
    Clip { rows: b.rows(), tracks: b.tracks(), cells }
}

pub fn clear(p: &mut Project, pat: usize, b: Block) {
    for r in b.r0..=b.r1 {
        for t in b.t0..=b.t1 {
            *p.step_mut(pat, r, t) = Step::default();
        }
    }
}

/// Writes a clip with its top-left corner at (`row`, `track`). What falls beyond the pattern's length or the last track is
/// dropped. With `merge` only the clip's filled cells are written (the rest of the target stays); otherwise every cell
/// of the clip replaces what was there. Returns how many cells were written.
pub fn paste(p: &mut Project, pat: usize, row: usize, track: usize, c: &Clip, merge: bool) -> usize {
    let len = p.pattern(pat).len();
    let mut n = 0;
    for r in 0..c.rows {
        for t in 0..c.tracks {
            let (rr, tt) = (row + r, track + t);
            if rr >= len || tt >= TRACKS {
                continue;
            }
            let s = c.at(r, t);
            if merge && s.is_empty() {
                continue;
            }
            *p.step_mut(pat, rr, tt) = s;
            n += 1;
        }
    }
    n
}

/// Moves every pitched note of a block by `d` semitones, kept inside 1..=127. Note-offs and empty notes stay.
pub fn transpose(p: &mut Project, pat: usize, b: Block, d: i32) {
    for r in b.r0..=b.r1 {
        for t in b.t0..=b.t1 {
            let s = p.step_mut(pat, r, t);
            if s.note >= 1 && s.note < NOTE_OFF {
                s.note = (s.note as i32 + d).clamp(1, 127) as u8;
            }
        }
    }
}
