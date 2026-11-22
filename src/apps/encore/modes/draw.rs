//! DRAW: draw a line across the surface and it becomes the next bar's melody. Left to right is the bar, up and down
//! is pitch: two octaves of the key from the lane's tonic (GLIDE's notes, as rows), or the eight hits on a HITS lane.
//! When the finger lifts the line is snapped: one note for every step of the **Timing grid** it crosses, each on a
//! note of the key; neighbouring steps on the same note are one long note. It starts at the next bar line and plays
//! every bar until another line is drawn (which again takes over at the bar line after it) or CLEAR is touched.
//!
//! The bar is the engine's own count (it runs whether the band plays or not), read once a screen frame, so a drawn
//! note starts up to a frame late (about 17 ms), like a pad's. The notes are held the way a pad holds them, so they
//! are remembered and KEEP keeps them (and pulls them onto the grid). The line belongs to the screen: it stops when
//! the app is left.

use super::glide::columns;
use super::{Ctx, Play, Surface, Touch, AH, AW, AX, AY};
use crate::app::music_scales;
use crate::apps::encore::model::{degree_semis, note_name, BAR_TICKS, HIT_NAMES, HIT_NOTES};
use crate::apps::encore::ui::{word, DIM, INK, LINE, LINE2};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::{text, Face};

/// Most steps a bar has (the 1/32 grid).
pub const STEPS: usize = 32;
/// Columns the finger's line is remembered in.
const COLS: usize = 64;
/// The field: (x, y, w, h) from the surface's top-left corner. The strip to its left holds the row names.
pub const FIELD: (i32, i32, i32, i32) = (40, 52, AW - 40, AH - 52 - 8);
pub const CLEAR: (i32, i32, i32, i32) = (AW - 100, 2, 100, 48);

pub struct Draw {
    /// The line as the finger drew it: a height (0..1, 1 at the top) for every column it crossed.
    raw: [Option<f32>; COLS],
    last: Option<(f32, f32)>,
    drawing: bool,
    /// The bar that plays, and the one waiting for the bar line: a row + 1 for each step (0: no note).
    pub cur: [u8; STEPS],
    pub next: [u8; STEPS],
    pub pending: bool,
    last_phase: i64,
    last_step: usize,
}

fn inside(r: (i32, i32, i32, i32), x: f32, y: f32) -> bool {
    x >= r.0 as f32 && x < (r.0 + r.2) as f32 && y >= r.1 as f32 && y < (r.1 + r.3) as f32
}

/// How many steps a bar has on a grid of `grid` ticks.
pub fn steps_of(grid: i64) -> usize {
    ((BAR_TICKS / grid.max(1)) as usize).clamp(1, STEPS)
}

/// The note of row `row` (0 = the lowest).
pub fn row_note(cx: &Ctx, row: usize) -> u8 {
    if cx.hits {
        HIT_NOTES[row % 8]
    } else {
        (cx.tonic + degree_semis(cx.scale, row as i32)).clamp(0, 127) as u8
    }
}

impl Draw {
    pub fn new() -> Draw {
        Draw { raw: [None; COLS], last: None, drawing: false, cur: [0; STEPS], next: [0; STEPS], pending: false, last_phase: 0, last_step: usize::MAX }
    }
    fn mark(&mut self, x: f32, y: f32) {
        let (fx, fy, fw, fh) = FIELD;
        let u = ((x - fx as f32) / fw as f32).clamp(0.0, 0.9999);
        let v = (1.0 - (y - fy as f32) / fh as f32).clamp(0.0, 0.9999);
        let col = (u * COLS as f32) as usize;
        // every column between the last place and this one gets a height, so a fast finger leaves no holes
        if let Some((lu, lv)) = self.last {
            let lc = (lu * COLS as f32) as usize;
            let (a, b) = (lc.min(col), lc.max(col));
            for k in a..=b {
                let t = if col == lc { 1.0 } else { (k as f32 - lc as f32) / (col as f32 - lc as f32) };
                self.raw[k] = Some(lv + (v - lv) * t);
            }
        } else {
            self.raw[col] = Some(v);
        }
        self.last = Some((u, v));
    }
    /// Snaps the drawn line to the grid and the rows: the bar that waits for the next bar line.
    fn snap(&mut self, cx: &Ctx) {
        let (steps, rows) = (steps_of(cx.grid), columns(cx));
        self.next = [0; STEPS];
        let mut any = false;
        for s in 0..steps {
            // the step takes the line's height at its middle (or, if the line does not reach that far, the nearest
            // column of the step that it does cross)
            let (a, b) = (s * COLS / steps, ((s + 1) * COLS / steps).max(s * COLS / steps + 1).min(COLS));
            let mid = (a + b) / 2;
            let near = (a..b).filter(|k| self.raw[*k].is_some()).min_by_key(|k| k.abs_diff(mid));
            if let Some(v) = near.and_then(|k| self.raw[k]) {
                let v = &v;
                self.next[s] = ((*v * rows as f32) as usize).min(rows - 1) as u8 + 1;
                any = true;
            }
        }
        self.pending = any;
    }
    pub fn clear(&mut self) {
        self.raw = [None; COLS];
        self.cur = [0; STEPS];
        self.next = [0; STEPS];
        self.pending = false;
        self.drawing = false;
        self.last = None;
    }
    /// The notes of the bar that plays, as (step, length in steps, note): what the line became.
    pub fn melody(&self, cx: &Ctx) -> Vec<(usize, usize, u8)> {
        let steps = steps_of(cx.grid);
        let mut out: Vec<(usize, usize, u8)> = Vec::new();
        for s in 0..steps {
            if self.cur[s] == 0 {
                continue;
            }
            let joined = !cx.hits && s > 0 && self.cur[s - 1] == self.cur[s];
            match out.last_mut() {
                Some(last) if joined => last.1 += 1,
                _ => out.push((s, 1, row_note(cx, self.cur[s] as usize - 1))),
            }
        }
        out
    }
}

impl Surface for Draw {
    fn touch(&mut self, t: Touch, cx: &Ctx) {
        match t {
            Touch::Down(x, y) => {
                if inside(CLEAR, x, y) {
                    self.clear();
                } else if inside((0, FIELD.1, AW, FIELD.3), x, y) {
                    self.raw = [None; COLS];
                    self.last = None;
                    self.drawing = true;
                    self.mark(x, y);
                }
            }
            Touch::Move(x, y) => {
                if self.drawing {
                    self.mark(x, y);
                }
            }
            Touch::Up => {
                if self.drawing {
                    self.drawing = false;
                    self.last = None;
                    self.snap(cx);
                }
            }
        }
    }
    fn tick(&mut self, cx: &Ctx, out: &mut Play) {
        out.clocked = self.pending || self.cur.iter().any(|r| *r > 0);
        let phase = cx.now.rem_euclid(BAR_TICKS);
        // a bar line went by: the line that was waiting is the bar now
        if self.pending && phase < self.last_phase {
            self.cur = self.next;
            self.pending = false;
            self.last_step = usize::MAX;
        }
        self.last_phase = phase;
        let steps = steps_of(cx.grid);
        let step = ((phase * steps as i64 / BAR_TICKS) as usize).min(steps - 1);
        let row = self.cur[step];
        if row > 0 {
            // a hit is struck again on every step; a note of the key runs on while the line stays on its row
            let again = step != self.last_step && (cx.hits || self.last_step == usize::MAX || self.cur[self.last_step.min(STEPS - 1)] != row);
            if !(again && cx.hits && self.last_step != usize::MAX) {
                out.notes[row_note(cx, row as usize - 1) as usize] = 100;
            }
        }
        self.last_step = step;
    }
    fn paint(&self, c: &mut Canvas, cx: &Ctx) {
        let light = cx.light();
        let (fx, fy, fw, fh) = (AX + FIELD.0, AY + FIELD.1, FIELD.2, FIELD.3);
        let (steps, rows) = (steps_of(cx.grid), columns(cx));
        let playing = self.cur.iter().any(|r| *r > 0);
        // (short words: the row is shared with CLEAR)
        let words = if self.drawing {
            "LIFT TO SET IT"
        } else if self.pending {
            "FROM THE BAR LINE"
        } else if playing {
            "PLAYING"
        } else {
            "DRAW THE NEXT BAR"
        };
        text(c, words, AX + 4, AY + 31, Face::R14, if self.pending { light } else { DIM }, -1, 1.5);
        word(c, "CLEAR", AX + CLEAR.0 + CLEAR.2 - 30, AY + 31, false, playing || self.pending, light);
        // the rows: the tonics a little lighter and named, a hairline for each beat
        let rh = fh as f32 / rows as f32;
        let per = music_scales::intervals(cx.scale).len();
        for r in 0..rows {
            let y = fy as f32 + fh as f32 - (r + 1) as f32 * rh;
            let tonic = !cx.hits && r % per == 0;
            c.rect_a(fx, y as i32 + 1, fw, (rh as i32 - 1).max(1), INK, if tonic { 0.07 } else { 0.03 });
            if tonic || (cx.hits && rh >= 16.0) {
                let name = if cx.hits { HIT_NAMES[r].chars().take(4).collect() } else { note_name(cx.tonic + degree_semis(cx.scale, r as i32)) };
                text(c, &name, AX + FIELD.0 - 6, (y + rh / 2.0) as i32 + 5, Face::M14, DIM, 1, 0.5);
            }
        }
        for beat in 0..=4 {
            c.rect(fx + (fw - 1) * beat / 4, fy, 1, fh, if beat % 4 == 0 { LINE2 } else { LINE });
        }
        let sw = fw as f32 / steps as f32;
        let cell = |s: usize, row: u8| (fx as f32 + s as f32 * sw, fy as f32 + fh as f32 - row as f32 * rh);
        // the bar that waits: outlined; the bar that plays: filled
        if self.pending {
            for s in 0..steps {
                if self.next[s] > 0 {
                    let (x, y) = cell(s, self.next[s]);
                    c.rrect_line(x as i32 + 1, y as i32 + 2, (sw as i32 - 2).max(4), (rh as i32 - 3).max(4), 2.0, 1.0, INK);
                }
            }
        }
        let phase = cx.now.rem_euclid(BAR_TICKS);
        let at = ((phase * steps as i64 / BAR_TICKS) as usize).min(steps - 1);
        for s in 0..steps {
            if self.cur[s] > 0 {
                let (x, y) = cell(s, self.cur[s]);
                let on = s == at;
                c.rrect_a(x as i32 + 1, y as i32 + 2, (sw as i32 - 2).max(4), (rh as i32 - 3).max(4), 2.0, if on { INK } else { light }, if on { 1.0 } else if self.pending { 0.45 } else { 0.9 });
            }
        }
        if playing {
            c.rect(fx + (phase * (fw - 1) as i64 / BAR_TICKS) as i32, fy, 1, fh, INK);
        }
        if !playing && !self.pending && !self.drawing {
            text(c, "A LINE ACROSS IS A BAR", fx + fw / 2, fy + fh / 2 - 6, Face::R14, DIM, 0, 2.0);
            text(c, "UP IS HIGHER", fx + fw / 2, fy + fh / 2 + 16, Face::R14, DIM, 0, 2.0);
        }
        // the line under the finger
        let mut prev: Option<(f32, f32)> = None;
        if self.drawing {
            for k in 0..COLS {
                let Some(v) = self.raw[k] else {
                    prev = None;
                    continue;
                };
                let p = (fx as f32 + (k as f32 + 0.5) / COLS as f32 * fw as f32, fy as f32 + (1.0 - v) * fh as f32);
                if let Some(q) = prev {
                    c.line(q.0, q.1, p.0, p.1, 2.0, INK);
                }
                prev = Some(p);
            }
        }
    }
    fn let_go(&mut self) {
        self.clear();
        self.last_step = usize::MAX;
    }
}
