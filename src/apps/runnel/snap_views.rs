//! Runnel's five screens for the SNAP's 320 x 240 (no touch, so no touch zones): the pattern grid shows three tracks
//! and ten rows at a time, 14 px text, and scrolls with the cursor. Always on screen: PLAY / STOP, REC, the tempo and
//! what the cursor is on, two lines of words, and the four soft-key labels. Drawn in the simulator only: it has never
//! run on the device.

use super::model::*;
use super::snap::*;
use super::songs::STARTERS;
use super::ui::*;
use super::views::{FIELD_W, FIELD_X};
use super::{RunnelApp, FILE_ITEMS};
use crate::snap_input::{fit, fkey_cell, wrap2, FKEYS, FKEY_CHARS, LINE_CHARS, W};
use std::sync::atomic::Ordering::Relaxed;

/// Rows of the pattern on screen at once.
pub const SNAP_ROWS: usize = 10;
const COL_W: f32 = 98.0;
const X0: f32 = 26.0;
const HEAD_Y: f32 = 18.0;
const GRID_Y: f32 = 34.0;
const ROW_H: f32 = 15.0;
const INFO_Y: f32 = 185.0;
const INFO_H: f32 = 17.0;

impl RunnelApp {
    /// The whole 320 x 240 screen of the view the app is on.
    pub fn snap_frame(&self) -> Frame {
        let mut f = Frame::default();
        self.snap_top(&mut f);
        match self.view {
            View::Pattern => self.snap_pattern(&mut f),
            View::Song => self.snap_song(&mut f),
            View::Sound => self.snap_sound(&mut f),
            View::Mix => self.snap_mix(&mut f),
            View::File => self.snap_file(&mut f),
        }
        if self.snap.act {
            self.snap_map_overlay(&mut f, "ACT: PICK A COMMAND", &self.snap_act_map());
        } else if self.snap.shift {
            let title = match self.view {
                View::Pattern => "SHIFT + PAD: JUMP TO ROW",
                View::Song => "SHIFT + PAD: GO TO ENTRY",
                View::Sound => "SHIFT + PAD: SLOT OR FIELD",
                View::Mix => "SHIFT + PAD: PICK A FADER",
                View::File => "SHIFT + PAD: PICK AN ITEM",
            };
            self.snap_map_overlay(&mut f, title, &self.snap_legend());
        }
        self.snap_info(&mut f);
        self.snap_fkey_strip(&mut f);
        f
    }

    fn snap_top(&self, f: &mut Frame) {
        let playing = self.running();
        f.chip((0.0, 0.0, 46.0, 18.0), if playing { "PLAY" } else { "STOP" }, playing, None);
        f.chip((48.0, 0.0, 40.0, 18.0), "REC", self.rec, Some(REC_RED));
        f.text((90.0, 0.0, 70.0, 18.0), &format!("{:.0} BPM", self.p.bpm), TEXT, ink(1.0), 1);
        let r = (162.0, 0.0, 158.0, 18.0);
        match (self.view, self.cur.head) {
            (View::Pattern, Some(h)) => {
                let (label, val) = &self.head_texts()[h];
                f.chip(r, &fit(&format!("{label} {val}"), 18), true, None);
            }
            (View::Pattern, None) => {
                let pos = if self.running() && self.sh.pos_row.load(Relaxed) >= 0 { format!("PAT {:02X} ROW {:02X}", self.sh.pos_pat.load(Relaxed).max(0), self.sh.pos_row.load(Relaxed)) } else { format!("PAT {:02X} {}", self.p.pat, self.p.key_name()) };
                f.text(r, &fit(&pos, 18), TEXT, ink(0.9), 2);
            }
            (View::Song, _) => f.text(r, &fit(&format!("SONG {} ENTRIES", self.p.order.len()), 18), TEXT, ink(0.9), 2),
            (View::Sound, _) => f.text(r, &format!("SOUND TRACK {}", self.cur.track + 1), TEXT, ink(0.9), 2),
            (v, _) => f.text(r, v.name(), TEXT, ink(0.9), 2),
        }
    }

    fn snap_info(&self, f: &mut Frame) {
        let (a, b, hot) = if !self.status.is_empty() {
            let (a, b) = wrap2(&self.status);
            (a, b, true)
        } else {
            let (a, b) = self.snap_hint();
            (a, b, false)
        };
        let col = if hot { accent(1.0) } else { ink(0.8) };
        f.text((0.0, INFO_Y, W, INFO_H), &a, TEXT, col, 0);
        f.text((0.0, INFO_Y + INFO_H, W, INFO_H), &b, TEXT, col, 0);
    }

    /// Two lines under the content: what the cursor is on, or what the keys do here.
    pub fn snap_hint(&self) -> (String, String) {
        let s = |a: &str, b: &str| (a.to_string(), b.to_string());
        match self.view {
            View::Pattern | View::Sound => wrap2(&self.inspector()),
            View::Song => s("-/+ CHANGES THE ENTRY'S PATTERN", "SHIFT + -/+ = PREVIOUS / NEXT ENTRY"),
            View::Mix => {
                let c = self.mix_sel.min(MIX_COLS - 1);
                let line = if c < TRACKS {
                    let pan = self.p.pan[c];
                    format!("TRACK {} LEVEL {:.0} PAN {}", c + 1, self.p.level[c] * 100.0, if pan < 0.4 { "L" } else if pan > 0.6 { "R" } else { "C" })
                } else if c == TRACKS {
                    format!("SPACE (ROOM) {:.0}", self.p.space * 100.0)
                } else {
                    format!("MASTER {:.0}", self.p.master * 100.0)
                };
                (line, "-/+ = LEVEL   SHIFT + PAD PICKS".to_string())
            }
            View::File => {
                let sel = self.file_sel.min(FILE_ITEMS - 1);
                let a = match sel {
                    0..=3 => format!("STARTER: {}", STARTERS[sel].name.to_uppercase()),
                    4..=8 => format!("SLOT {} (SAVE GOES HERE)", sel - 3),
                    9 => format!("SAVE TO SLOT {}", self.slot),
                    10 => format!("LOAD SLOT {}", self.slot),
                    11 => format!("EXPORT {:.0} S TO A WAV", self.p.song_seconds() + 2.5),
                    _ => "START A NEW EMPTY SONG".to_string(),
                };
                (a, "-/+ PICKS   F1 DOES IT".to_string())
            }
        }
    }

    fn snap_fkey_strip(&self, f: &mut Frame) {
        let labels = self.snap_fkeys(self.snap.shift);
        for i in 0..FKEYS {
            let r = fkey_cell(i);
            if labels[i].is_empty() {
                f.ghost(r, "");
            } else {
                f.chip(r, &fit(&labels[i], FKEY_CHARS), self.snap.shift, None);
            }
        }
    }

    /// A 4 x 4 map of what the pads do now (SHIFT held, or the ACT map open), over the content.
    fn snap_map_overlay(&self, f: &mut Frame, title: &str, labels: &[String; 16]) {
        f.rect((0.0, HEAD_Y, W, 166.0), paper(0.96), accent(0.9), 4.0);
        f.text((0.0, HEAD_Y + 1.0, W, 16.0), title, TEXT, accent(1.0), 1);
        for i in 0..16 {
            let (r, c) = (i / 4, i % 4);
            let rect = (3.0 + c as f32 * 79.0, 36.0 + r as f32 * 37.0, 76.0, 35.0);
            if labels[i].is_empty() {
                f.ghost(rect, "");
            } else {
                f.chip(rect, &fit(&labels[i], 9), false, None);
            }
        }
    }

    // ------------------------------------------------------------------ PATTERN

    fn snap_pattern(&self, f: &mut Frame) {
        let pat = self.p.pat as usize;
        let len = self.p.cur_len();
        let shown = SNAP.tracks_shown;
        let mut first = self.snap.first_track.min(TRACKS - shown);
        // the window always holds the cursor's track, even if something moved the cursor without the keys
        if self.cur.track < first {
            first = self.cur.track;
        } else if self.cur.track >= first + shown {
            first = self.cur.track + 1 - shown;
        }
        let top = self.cur.row.saturating_sub(SNAP_ROWS / 2).min(len.saturating_sub(SNAP_ROWS));
        let solo = self.p.solo.iter().any(|s| *s);
        for c in 0..SNAP.tracks_shown {
            let t = first + c;
            let x0 = X0 + c as f32 * COL_W;
            let audible = !self.p.mute[t] && (!solo || self.p.solo[t]);
            let mark = if self.p.mute[t] { "-" } else if self.p.solo[t] { "*" } else { "" };
            if t == self.cur.track && self.cur.head.is_none() {
                f.rect((x0, HEAD_Y, COL_W - 2.0, 16.0), rgb(TRACK_RGB[t], 0.28), rgb(TRACK_RGB[t], 1.0), 3.0);
            }
            f.text((x0, HEAD_Y, COL_W - 2.0, 16.0), &fit(&format!("{mark}{} {}", t + 1, KIND_NAMES[self.p.inst[t][0].kind as usize]), 11), TEXT, rgb(TRACK_RGB[t], if audible { 1.0 } else { 0.4 }), 0);
        }
        let head_row = self.playhead();
        for i in 0..SNAP_ROWS {
            let row = top + i;
            if row >= len {
                break;
            }
            let y = GRID_Y + i as f32 * ROW_H;
            if row % 4 == 0 {
                f.rect((0.0, y, W, ROW_H - 1.0), ink(0.06), NOPAINT, 0.0);
            }
            if self.cur.head.is_none() && row == self.cur.row {
                f.rect((0.0, y, W, ROW_H - 1.0), accent(0.1), accent(0.5), 0.0);
            }
            if head_row == Some(row) {
                f.rect((0.0, y, W, ROW_H - 1.0), accent(0.22), NOPAINT, 0.0);
            }
            f.text((0.0, y, 24.0, ROW_H), &format!("{row:02X}"), TEXT, ink(if row % 4 == 0 { 0.9 } else { 0.5 }), 1);
        }
        if let Some(b) = self.selection() {
            let (r0, r1) = (b.r0.max(top), b.r1.min(top + SNAP_ROWS - 1));
            let (t0, t1) = (b.t0.max(first), b.t1.min(first + SNAP.tracks_shown - 1));
            if r0 <= r1 && t0 <= t1 {
                f.rect((X0 + (t0 - first) as f32 * COL_W, GRID_Y + (r0 - top) as f32 * ROW_H, (t1 - t0 + 1) as f32 * COL_W - 2.0, (r1 - r0 + 1) as f32 * ROW_H - 1.0), accent(0.2), accent(0.9), 2.0);
            }
        }
        for i in 0..SNAP_ROWS {
            let row = top + i;
            if row >= len {
                break;
            }
            let y = GRID_Y + i as f32 * ROW_H;
            for c in 0..SNAP.tracks_shown {
                let t = first + c;
                let x0 = X0 + c as f32 * COL_W;
                let s = self.p.step(pat, row, t);
                for fld in 0..FIELDS {
                    let at_cursor = self.cur.head.is_none() && self.cur.track == t && self.cur.row == row && self.cur.field == fld;
                    let text = self.field_text(&s, fld);
                    let cell = (x0 + FIELD_X[fld], y, FIELD_W[fld], ROW_H - 1.0);
                    if at_cursor {
                        f.rect(cell, accent(0.95), accent(1.0), 2.0);
                    }
                    if !text.is_empty() {
                        let colour = if at_cursor { paper(1.0) } else if fld == F_NOTE { ink(if s.note == 0 { 0.3 } else { 1.0 }) } else if fld == F_INST { rgb(TRACK_RGB[t], 1.0) } else if fld == F_VOL { ink(0.7) } else { accent(1.0) };
                        f.text(cell, &text, TEXT, colour, 0);
                    }
                }
            }
        }
    }

    // ------------------------------------------------------------------ SONG

    fn snap_song(&self, f: &mut Frame) {
        let n = self.p.order.len();
        let shown = 8usize;
        let first = self.ord.saturating_sub(shown / 2).min(n.saturating_sub(shown));
        for k in 0..shown {
            let at = first + k;
            let y = HEAD_Y + 2.0 + k as f32 * 18.0;
            if at >= n {
                f.ghost((0.0, y, W, 17.0), "");
                continue;
            }
            let pat = self.p.order[at] as usize;
            let pt = self.p.pattern(pat);
            f.chip((0.0, y, W, 17.0), &fit(&format!("{:02} PAT {:02X} {:>2}R {:>3} NOTES", at + 1, pat, pt.len(), pt.count()), LINE_CHARS - 1), at == self.ord, None);
        }
        let secs = self.p.song_seconds() as u32;
        let line = format!("{}:{:02} {} {}", secs / 60, secs % 60, if self.p.song_mode { "WHOLE SONG" } else { "ONE PATTERN" }, if n > shown { format!("({} IN ALL)", n) } else { String::new() });
        f.text((0.0, 166.0, W, 18.0), &fit(&line, LINE_CHARS), TEXT, ink(0.9), 0);
    }

    // ------------------------------------------------------------------ SOUND

    fn snap_sound(&self, f: &mut Frame) {
        let t = self.cur.track;
        let ins_now = self.p.inst[t][self.snd.0];
        f.text((0.0, HEAD_Y, W, 18.0), &fit(&format!("TRACK {} SLOT {} {}", t + 1, self.snd.0 + 1, KIND_NAMES[ins_now.kind as usize]), LINE_CHARS), TEXT, rgb(TRACK_RGB[t], 1.0), 0);
        for s in 0..SLOTS {
            let ins = self.p.inst[t][s];
            let label = if ins.kind == KIND_EMPTY { format!("{} EMPTY", s + 1) } else { fit(&format!("{} {}", s + 1, ins.name(self.p.kit)), 19) };
            f.chip((0.0, 38.0 + s as f32 * 18.0, 168.0, 17.0), &label, self.snd.0 == s, Some(TRACK_RGB[t]));
        }
        let vals = [format!("KIND {}", KIND_NAMES[ins_now.kind as usize]), format!("PATCH {}", ins_now.patch + 1), format!("VOLUME {}", ins_now.vol), format!("TUNE {:+}", ins_now.tune)];
        for (i, v) in vals.iter().enumerate() {
            f.chip((172.0, 38.0 + i as f32 * 36.0, 148.0, 34.0), &fit(v, 17), self.snd.1 == i, None);
        }
    }

    // ------------------------------------------------------------------ MIX

    fn snap_mix(&self, f: &mut Frame) {
        let solo = self.p.solo.iter().any(|s| *s);
        let heads = ["1", "2", "3", "4", "5", "6", "7", "8", "SP", "MA"];
        for c in 0..MIX_COLS {
            let x = c as f32 * 32.0;
            let sel = c == self.mix_sel;
            let colour = if c < TRACKS { TRACK_RGB[c] } else { 0xDDDDDD };
            f.chip((x + 1.0, HEAD_Y + 2.0, 30.0, 16.0), heads[c], sel, Some(colour));
            let fr = (x + 4.0, 38.0, 24.0, 88.0);
            f.rect(fr, ink(0.06), if sel { accent(1.0) } else { ink(0.3) }, 3.0);
            let (v, audible) = match c {
                0..=7 => (self.p.level[c], !self.p.mute[c] && (!solo || self.p.solo[c])),
                8 => (self.p.space, true),
                _ => (self.p.master, true),
            };
            f.rect((fr.0 + 1.0, fr.1 + fr.3 * (1.0 - v), fr.2 - 11.0, fr.3 * v), rgb(colour, if audible { 0.9 } else { 0.25 }), NOPAINT, 2.0);
            if c < TRACKS {
                let m = self.sh.meters[c].get().clamp(0.0, 1.0);
                f.rect((fr.0 + fr.2 - 9.0, fr.1 + fr.3 * (1.0 - m), 8.0, fr.3 * m), ink(0.8), NOPAINT, 1.0);
            }
            f.text((x, 128.0, 32.0, 16.0), &fit(&format!("{:.0}", v * 100.0), 3), TEXT, ink(0.9), 1);
            if c < TRACKS {
                let mark = if self.p.mute[c] { "M" } else if self.p.solo[c] { "S" } else { "" };
                f.text((x, 145.0, 32.0, 16.0), mark, TEXT, if self.p.mute[c] { ink(0.6) } else { accent(1.0) }, 1);
                let pan = self.p.pan[c];
                f.text((x, 162.0, 32.0, 16.0), if pan < 0.4 { "L" } else if pan > 0.6 { "R" } else { "C" }, TEXT, ink(0.7), 1);
            }
        }
    }

    // ------------------------------------------------------------------ FILE

    fn snap_file(&self, f: &mut Frame) {
        let rows = 7usize;
        let sel = self.file_sel.min(FILE_ITEMS - 1);
        let first = sel.saturating_sub(rows / 2).min(FILE_ITEMS - rows);
        for k in 0..rows {
            let i = first + k;
            let label = match i {
                0..=3 => format!("{} {}", i + 1, STARTERS[i].name.to_uppercase()),
                4..=8 => {
                    let s = i - 4;
                    let name = self.slot_names[s].as_deref().map(|n| fit(&n.to_uppercase(), 16)).unwrap_or_else(|| "EMPTY".to_string());
                    format!("{}SLOT {} {}", if self.slot == s + 1 { "*" } else { " " }, s + 1, name)
                }
                9 => "SAVE".to_string(),
                10 => "LOAD".to_string(),
                11 => "EXPORT WAV".to_string(),
                _ => "NEW SONG".to_string(),
            };
            f.chip((0.0, HEAD_Y + 2.0 + k as f32 * 20.0, W, 18.0), &fit(&label, LINE_CHARS - 1), i == sel, None);
        }
        let line = if self.last_export.is_empty() { format!("{} - SLOT {}", fit(&self.p.name.to_uppercase(), 18), self.slot) } else { format!("LAST: {}", self.last_export.to_uppercase()) };
        f.text((0.0, 163.0, W, 18.0), &fit(&line, LINE_CHARS), TEXT, ink(0.85), 0);
    }
}
