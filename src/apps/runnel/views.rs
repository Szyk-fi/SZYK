//! Runnel's screens, each built as a list of cells and widgets (see `ui.rs`). Nothing here changes the project: it only
//! reads the app's state and the audio thread's published position.

use super::files;
use super::model::*;
use super::songs::*;
use super::ui::*;
use super::RunnelApp;
use crate::app::DawExtra;
use std::sync::atomic::Ordering::Relaxed;

/// Rows of the pattern grid on screen at once.
pub const ROWS_SHOWN: usize = 11;
pub const ROW_NUM_W: f32 = 30.0;
pub const COL_W: f32 = 94.0;
pub const STRIP_Y: f32 = 50.0;
pub const HEAD_Y: f32 = 70.0;
pub const GRID_Y: f32 = 90.0;
pub const ROW_H: f32 = 18.0;
pub const BAR_Y: f32 = 290.0;
pub const INFO_Y: f32 = 342.0;
/// Where each field of a step starts inside a track's column, and how wide its cell is.
const FIELD_X: [f32; FIELDS] = [0.0, 27.0, 38.0, 57.0, 68.0];
const FIELD_W: [f32; FIELDS] = [32.0, 15.0, 23.0, 15.0, 23.0];
/// The fields of the strip above the grid.
pub const HEAD_COUNT: usize = 8;
pub const HEAD_W: f32 = 98.0;

impl RunnelApp {
    pub fn running(&self) -> bool {
        self.transport.running()
    }

    /// The row the audio thread played last in the pattern being edited, if it is playing.
    pub fn playhead(&self) -> Option<usize> {
        let r = self.sh.pos_row.load(Relaxed);
        let pat = self.sh.pos_pat.load(Relaxed);
        (self.running() && r >= 0 && pat == self.p.pat as i32).then_some(r as usize)
    }

    pub fn frame(&mut self) -> Frame {
        let mut f = Frame::default();
        self.top_bar(&mut f);
        match self.view {
            View::Pattern => {
                self.pattern_view(&mut f);
                self.edit_bar(&mut f);
                self.soft_bar(&mut f);
            }
            View::Sound => self.sound_view(&mut f),
            View::Song => self.song_view(&mut f),
            View::Mix => self.mix_view(&mut f),
            View::File => self.file_view(&mut f),
        }
        if self.shift {
            self.legend_overlay(&mut f);
        }
        self.info_line(&mut f);
        f
    }

    pub fn extra(&mut self) -> DawExtra {
        if self.layout.w < 400.0 {
            let f = self.compact_frame();
            self.widgets = f.widgets;
            return DawExtra { cells: f.cells, w: self.layout.w, h: self.layout.h };
        }
        let f = self.frame();
        self.widgets = f.widgets;
        DawExtra { cells: f.cells, w: W, h: H }
    }

    fn top_bar(&self, f: &mut Frame) {
        let playing = self.running();
        f.button(Id::Play, (0.0, 0.0, 96.0, 48.0), if playing { "STOP" } else { "PLAY" }, playing, None);
        f.button(Id::Rec, (98.0, 0.0, 64.0, 48.0), "REC", self.rec, Some(REC_RED));
        if self.undo.is_empty() { f.ghost((164.0, 0.0, 56.0, 48.0), "UNDO") } else { f.button(Id::Undo, (164.0, 0.0, 56.0, 48.0), "UNDO", false, None) }
        if self.redo.is_empty() { f.ghost((222.0, 0.0, 56.0, 48.0), "REDO") } else { f.button(Id::Redo, (222.0, 0.0, 56.0, 48.0), "REDO", false, None) }
        f.button(Id::TempoDown, (280.0, 0.0, 48.0, 48.0), "-", false, None);
        f.text((330.0, 0.0, 66.0, 48.0), &format!("{:.0} BPM", self.p.bpm), TEXT, ink(1.0), 1);
        f.button(Id::TempoUp, (398.0, 0.0, 48.0, 48.0), "+", false, None);
        for (i, v) in VIEWS.iter().enumerate() {
            f.button(Id::Tab(*v), (448.0 + i as f32 * 67.0, 0.0, 66.0, 48.0), v.name(), *v == self.view, None);
        }
    }

    /// The row of 48-unit buttons under the grid: the value keys, SHIFT and the cell tools.
    fn edit_bar(&self, f: &mut Frame) {
        f.button(Id::Minus, (372.0, BAR_Y, 52.0, 48.0), "-", false, None);
        f.button(Id::Plus, (426.0, BAR_Y, 52.0, 48.0), "+", false, None);
        f.button(Id::Shift, (480.0, BAR_Y, 68.0, 48.0), "SHIFT", self.shift, None);
        f.button(Id::ClearCell, (550.0, BAR_Y, 58.0, 48.0), "CLEAR", false, None);
        f.button(Id::NoteOff, (610.0, BAR_Y, 48.0, 48.0), "OFF", false, None);
        f.button(Id::RowUp, (660.0, BAR_Y, 60.0, 48.0), "UP", false, None);
        f.button(Id::RowDown, (722.0, BAR_Y, 60.0, 48.0), "DN", false, None);
    }

    /// F1 to F4 as buttons: what the four soft keys do now. SHIFT changes COPY to CUT and PASTE to MIX-IN.
    fn soft_bar(&self, f: &mut Frame) {
        let labels = ["VIEW", "BLOCK", if self.shift { "CUT" } else { "COPY" }, if self.shift { "MIX-IN" } else { "PASTE" }];
        for (i, l) in labels.iter().enumerate() {
            let on = i == 1 && self.anchor.is_some();
            f.button(Id::Soft(i as u8), (i as f32 * 92.0, BAR_Y, 90.0, 48.0), &format!("F{} {}", i + 1, l), on, None);
        }
    }

    /// While SHIFT is held the pads change meaning: this is the map of them, and each cell can be tapped.
    fn legend_overlay(&self, f: &mut Frame) {
        f.rect((150.0, HEAD_Y, 484.0, 230.0), paper(0.94), accent(0.9), 6.0);
        f.text((150.0, HEAD_Y + 2.0, 484.0, 20.0), "SHIFT: THE PADS ARE COMMANDS", TEXT, accent(1.0), 1);
        for i in 0..16 {
            let (r, c) = (i / 4, i % 4);
            let rect = (154.0 + c as f32 * 120.0, HEAD_Y + 24.0 + r as f32 * 50.0, 118.0, 48.0);
            let label = Self::LEGEND[i];
            if label.is_empty() {
                f.ghost(rect, "");
            } else {
                f.button(Id::Legend(i as u8), rect, label, false, None);
            }
        }
    }

    /// The line under everything: what just happened, or the cursor's cell in plain words.
    fn info_line(&self, f: &mut Frame) {
        let (text, hot) = if !self.status.is_empty() { (self.status.clone(), true) } else { (self.inspector(), false) };
        f.text((0.0, INFO_Y, 640.0, 18.0), &text, TEXT, if hot { accent(1.0) } else { ink(0.8) }, 0);
        let pos = if self.running() && self.sh.pos_row.load(Relaxed) >= 0 {
            format!("PAT {:02X} ROW {:02X}", self.sh.pos_pat.load(Relaxed).max(0), self.sh.pos_row.load(Relaxed))
        } else {
            self.p.key_name()
        };
        f.text((640.0, INFO_Y, 144.0, 18.0), &pos, TEXT, ink(0.8), 2);
    }

    /// The step under the cursor in words.
    pub fn inspector(&self) -> String {
        let c = &self.cur;
        match self.view {
            View::Song => return "SONG: THE ORDER THE PATTERNS PLAY IN. - AND + CHANGE WHICH PATTERN THE ENTRY IS".to_string(),
            View::Mix => return "MIX: - AND + MOVE THE FADER, UP AND DOWN PAN THE TRACK, SHIFT AND A PAD MUTES OR SOLOS".to_string(),
            View::File => return "FILE: LEFT AND RIGHT PICK, + DOES IT. EXPORT WRITES A WAV TO THE SD EXPORTS FOLDER".to_string(),
            _ => {}
        }
        if self.view == View::Sound {
            return [
                "KIND: WHAT PLAYS HERE. DRUMS, BASS, KEYS, LEAD OR PLUCK",
                "PATCH: WHICH SOUND OF THE KIND. + AND - PLAY IT AS YOU CHANGE",
                "VOLUME OF THIS SLOT, 0 TO 64",
                "TUNE IN SEMITONES, -12 TO +12",
            ][self.snd.1.min(3)]
            .to_string();
        }
        if let Some(h) = c.head {
            return head_help(h).to_string();
        }
        let s = self.p.step(self.p.pat as usize, c.row, c.track);
        let head = format!("TRACK {} ROW {:02X}", c.track + 1, c.row);
        match c.field {
            F_NOTE => {
                if s.note == 0 {
                    format!("{head}: EMPTY. + PUTS A NOTE HERE, PADS PLAY ONE")
                } else if s.note == NOTE_OFF {
                    format!("{head}: NOTE OFF ENDS THE NOTE ABOVE")
                } else {
                    format!("{head}: {} IS DEGREE {} OF {}", note_name(s.note), degree_name(s.note, self.p.root, self.p.scale), self.p.key_name())
                }
            }
            F_INST => {
                if s.inst == 0 {
                    format!("{head}: NO INSTRUMENT SET, THE LAST ONE KEEPS PLAYING")
                } else {
                    format!("{head}: SLOT {} IS {} {}", s.inst, KIND_NAMES[self.p.instrument(c.track, s.inst).kind as usize], self.p.instrument(c.track, s.inst).name(self.p.kit))
                }
            }
            F_VOL => {
                if s.vol == 0 { format!("{head}: VOLUME BLANK, THE INSTRUMENT'S OWN") } else { format!("{head}: VOLUME {} OF {VOL_MAX}", s.vol) }
            }
            _ => {
                if s.fx == FX_NONE { format!("{head}: NO EFFECT. + CHOOSES ONE: SLIDE, ARPEGGIO, RETRIGGER, CHANCE, CUT, DELAY") } else { fx_explain(s.fx, s.param) }
            }
        }
    }

    // ------------------------------------------------------------------ PATTERN

    fn pattern_view(&self, f: &mut Frame) {
        let pat = self.p.pat as usize;
        let len = self.p.cur_len();
        // the strip of song-wide and pattern-wide settings
        let heads = self.head_texts();
        for (i, (label, val)) in heads.iter().enumerate() {
            let r = (i as f32 * HEAD_W, STRIP_Y, HEAD_W - 2.0, 20.0);
            let on = self.cur.head == Some(i);
            f.rect(r, if on { accent(0.95) } else { ink(0.06) }, if on { accent(1.0) } else { ink(0.2) }, 3.0);
            f.text(r, &format!("{label} {val}"), TEXT, if on { paper(1.0) } else { ink(0.92) }, 1);
        }
        // the track headers
        let solo = self.p.solo.iter().any(|s| *s);
        for t in 0..TRACKS {
            let x0 = ROW_NUM_W + t as f32 * COL_W;
            let audible = !self.p.mute[t] && (!solo || self.p.solo[t]);
            let kind = KIND_NAMES[self.p.inst[t][0].kind as usize];
            let mark = if self.p.mute[t] { "-" } else if self.p.solo[t] { "*" } else { "" };
            let sel = self.cur.head.is_none() && t == self.cur.track;
            if sel {
                f.rect((x0, HEAD_Y, COL_W - 2.0, 20.0), rgb(TRACK_RGB[t], 0.28), rgb(TRACK_RGB[t], 1.0), 3.0);
            }
            f.text((x0, HEAD_Y, COL_W - 2.0, 20.0), &format!("{mark}{} {kind}", t + 1), TEXT, rgb(TRACK_RGB[t], if audible { 1.0 } else { 0.4 }), 0);
        }
        // the grid: one big touch zone, then the strip fields on top of it
        f.widgets.push(Wid { r: (0.0, HEAD_Y, W, ROWS_SHOWN as f32 * ROW_H + (GRID_Y - HEAD_Y)), id: Id::Grid });
        for i in 0..HEAD_COUNT {
            f.widgets.push(Wid { r: (i as f32 * HEAD_W, STRIP_Y, HEAD_W - 2.0, 20.0), id: Id::Head(i as u8) });
        }
        let head = self.playhead();
        for i in 0..ROWS_SHOWN {
            let row = self.top_row + i;
            let y = GRID_Y + i as f32 * ROW_H;
            if row >= len {
                f.rect((0.0, y, W, ROW_H - 1.0), ink(0.015), NOPAINT, 0.0);
                continue;
            }
            if row % 16 == 0 {
                f.rect((0.0, y, W, ROW_H - 1.0), ink(0.09), NOPAINT, 0.0);
            } else if row % 4 == 0 {
                f.rect((0.0, y, W, ROW_H - 1.0), ink(0.05), NOPAINT, 0.0);
            }
            if self.cur.head.is_none() && row == self.cur.row {
                f.rect((0.0, y, W, ROW_H - 1.0), accent(0.1), accent(0.5), 0.0);
            }
            if head == Some(row) {
                f.rect((0.0, y, W, ROW_H - 1.0), accent(0.22), NOPAINT, 0.0);
            }
            f.text((0.0, y, ROW_NUM_W, ROW_H), &format!("{row:02X}"), TEXT, ink(if row % 4 == 0 { 0.9 } else { 0.45 }), 1);
        }
        // the selected block
        if let Some(b) = self.selection() {
            let (r0, r1) = (b.r0.max(self.top_row), b.r1.min(self.top_row + ROWS_SHOWN - 1));
            if r0 <= r1 {
                let x = ROW_NUM_W + b.t0 as f32 * COL_W;
                f.rect((x, GRID_Y + (r0 - self.top_row) as f32 * ROW_H, (b.t1 - b.t0 + 1) as f32 * COL_W - 2.0, (r1 - r0 + 1) as f32 * ROW_H - 1.0), accent(0.2), accent(0.9), 2.0);
            }
        }
        for t in 0..TRACKS {
            let x0 = ROW_NUM_W + t as f32 * COL_W;
            let audible = !self.p.mute[t] && (!solo || self.p.solo[t]);
            let dim = if audible { 1.0 } else { 0.4 };
            for i in 0..ROWS_SHOWN {
                let row = self.top_row + i;
                if row >= len {
                    break;
                }
                let y = GRID_Y + i as f32 * ROW_H;
                let s = self.p.step(pat, row, t);
                for fld in 0..FIELDS {
                    let at_cursor = self.cur.head.is_none() && self.cur.track == t && self.cur.row == row && self.cur.field == fld;
                    let text = self.field_text(&s, fld);
                    if text.is_empty() {
                        continue;
                    }
                    let cell = (x0 + FIELD_X[fld], y, FIELD_W[fld], ROW_H - 1.0);
                    let colour = match fld {
                        F_NOTE => ink(if s.note == 0 { 0.3 } else { 1.0 * dim }),
                        F_INST => rgb(TRACK_RGB[t], dim),
                        F_VOL => ink(0.7 * dim),
                        _ => accent(dim),
                    };
                    if at_cursor {
                        f.rect(cell, accent(0.95), accent(1.0), 2.0);
                        f.text(cell, &text, TEXT, paper(1.0), 0);
                    } else {
                        f.text(cell, &text, TEXT, colour, 0);
                    }
                }
                // the cursor on an empty field is still seen
                if self.cur.head.is_none() && self.cur.track == t && self.cur.row == row {
                    let fld = self.cur.field;
                    if self.field_text(&s, fld).is_empty() {
                        f.rect((x0 + FIELD_X[fld], y, FIELD_W[fld], ROW_H - 1.0), accent(0.95), accent(1.0), 2.0);
                    }
                }
            }
            if t > 0 {
                f.rect((x0 - 2.0, GRID_Y, 1.0, ROWS_SHOWN as f32 * ROW_H), ink(0.12), NOPAINT, 0.0);
            }
        }
    }

    /// What a field of a step shows (empty for a field that is not set, except the note, which shows dots).
    pub fn field_text(&self, s: &Step, fld: usize) -> String {
        match fld {
            F_NOTE => if s.note == 0 { "\u{b7}\u{b7}\u{b7}".to_string() } else { self.p.label(s.note) },
            F_INST => if s.inst == 0 { String::new() } else { s.inst.to_string() },
            F_VOL => if s.vol == 0 { String::new() } else { format!("{:02}", s.vol) },
            F_CMD => if s.fx == 0 { String::new() } else { FX_LETTER[(s.fx as usize).min(6)].to_string() },
            _ => if s.fx == 0 { String::new() } else { format!("{:02X}", s.param) },
        }
    }

    /// The strip above the grid: (label, value) for each of its eight fields.
    pub fn head_texts(&self) -> [(&'static str, String); HEAD_COUNT] {
        [
            ("PAT", format!("{:02X}", self.p.pat)),
            ("LEN", self.p.cur_len().to_string()),
            ("BPM", format!("{:.0}", self.p.bpm)),
            ("SWG", format!("{:.0}", self.p.swing * 100.0)),
            ("STEP", self.p.edit_step.to_string()),
            ("OCT", self.p.octave.to_string()),
            ("PADS", if self.p.pads_in_key { "KEY".into() } else { "ALL".into() }),
            ("SHOW", if self.p.degrees { "DEG".into() } else { "NOTE".into() }),
        ]
    }
}

pub fn head_help(h: usize) -> &'static str {
    [
        "PATTERN: WHICH PATTERN YOU EDIT AND LOOP. - AND + CHANGE IT",
        "LENGTH: 16, 32 OR 64 ROWS. A LONGER PATTERN KEEPS ITS NOTES, A SHORTER ONE HIDES THEM",
        "TEMPO IN BEATS PER MINUTE. FOUR ROWS ARE ONE BEAT",
        "SWING: HOW LATE THE OFF-BEAT ROWS FALL, IN PERCENT OF A ROW",
        "EDIT STEP: ROWS THE CURSOR MOVES DOWN AFTER A NOTE IS ENTERED",
        "PAD OCTAVE: THE OCTAVE OF THE FIRST PAD",
        "PADS: KEY PLAYS ONLY THE NOTES OF THE SONG'S KEY, ALL PLAYS EVERY SEMITONE",
        "SHOW: NOTES AS NAMES (C-5) OR AS DEGREES OF THE KEY (1-5)",
    ][h.min(HEAD_COUNT - 1)]
}

/// Cuts a label to `n` characters so it stays inside its button.
pub fn fit(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

impl RunnelApp {
    /// SOUND: the eight instrument slots of the cursor's track, and the four settings of the chosen slot.
    pub(super) fn sound_view(&self, f: &mut Frame) {
        let t = self.cur.track;
        for i in 0..TRACKS {
            let kind = KIND_NAMES[self.p.inst[i][0].kind as usize];
            f.button(Id::TrackPick(i as u8), (i as f32 * 98.0, STRIP_Y, 96.0, 48.0), &format!("{} {}", i + 1, fit(kind, 6)), i == t, Some(TRACK_RGB[i]));
        }
        for s in 0..SLOTS {
            let ins = self.p.inst[t][s];
            let label = if ins.kind == KIND_EMPTY { format!("{} EMPTY", s + 1) } else { fit(&format!("{} {}", s + 1, ins.name(self.p.kit)), 21) };
            let (x, y) = ((s % 4) as f32 * 196.0, 102.0 + (s / 4) as f32 * 50.0);
            f.button(Id::SlotRow(s as u8), (x, y, 194.0, 48.0), &label, self.snd.0 == s, Some(TRACK_RGB[t]));
        }
        let ins = self.p.inst[t][self.snd.0];
        let vals = [
            format!("KIND {}", KIND_NAMES[ins.kind as usize]),
            format!("PATCH {}", ins.patch + 1),
            format!("VOLUME {}", ins.vol),
            format!("TUNE {:+}", ins.tune),
        ];
        for (i, v) in vals.iter().enumerate() {
            f.button(Id::SlotField(i as u8), (i as f32 * 196.0, 206.0, 194.0, 48.0), v, self.snd.1 == i, None);
        }
        f.button(Id::Minus, (0.0, BAR_Y - 24.0, 100.0, 48.0), "-", false, None);
        f.button(Id::Plus, (102.0, BAR_Y - 24.0, 100.0, 48.0), "+", false, None);
        f.button(Id::Audition, (204.0, BAR_Y - 24.0, 150.0, 48.0), "HEAR IT", false, None);
        f.button(Id::Shift, (356.0, BAR_Y - 24.0, 100.0, 48.0), "SHIFT", self.shift, None);
        f.text((460.0, BAR_Y - 24.0, 324.0, 48.0), "PADS PLAY THE SLOT", TEXT, ink(0.6), 0);
    }
}

impl RunnelApp {
    /// SONG: the order list, big enough to tap, and the tools beside it.
    pub(super) fn song_view(&self, f: &mut Frame) {
        let top = self.ord.saturating_sub(3);
        for i in 0..4 {
            let at = top + i;
            if at >= self.p.order.len() {
                f.ghost((0.0, STRIP_Y + i as f32 * 50.0, 380.0, 48.0), "");
                continue;
            }
            let pat = self.p.order[at] as usize;
            let pt = self.p.pattern(pat);
            let label = format!("{:02} PAT {:02X} {:>2}R {:>3} NOTES", at + 1, pat, pt.len(), pt.count());
            f.button(Id::OrderRow(i as u8), (0.0, STRIP_Y + i as f32 * 50.0, 380.0, 48.0), &label, at == self.ord, None);
        }
        let b = |f: &mut Frame, id: Id, x: f32, y: f32, w: f32, l: &str, on: bool| f.button(id, (x, y, w, 48.0), l, on, None);
        b(f, Id::OrderAdd, 392.0, STRIP_Y, 190.0, "F2 ADD", false);
        b(f, Id::OrderDel, 590.0, STRIP_Y, 190.0, "F3 DELETE", false);
        b(f, Id::OrderUp, 392.0, STRIP_Y + 50.0, 190.0, "MOVE UP", false);
        b(f, Id::OrderDown, 590.0, STRIP_Y + 50.0, 190.0, "MOVE DOWN", false);
        b(f, Id::PatNew, 392.0, STRIP_Y + 100.0, 190.0, "F4 NEW PAT", false);
        b(f, Id::PatCopy, 590.0, STRIP_Y + 100.0, 190.0, "COPY PAT", false);
        b(f, Id::PlayMode, 392.0, STRIP_Y + 150.0, 388.0, if self.p.song_mode { "PLAYS: THE WHOLE SONG" } else { "PLAYS: ONE PATTERN" }, self.p.song_mode);
        b(f, Id::Minus, 392.0, STRIP_Y + 200.0, 100.0, "-", false);
        b(f, Id::Plus, 494.0, STRIP_Y + 200.0, 100.0, "+", false);
        b(f, Id::Shift, 596.0, STRIP_Y + 200.0, 100.0, "SHIFT", self.shift);
        b(f, Id::Soft(0), 698.0, STRIP_Y + 200.0, 82.0, "F1 VIEW", false);
        let secs = self.p.song_seconds();
        f.text((0.0, STRIP_Y + 252.0, 780.0, 20.0), &format!("SONG: {} ENTRIES, {} ROWS, {}:{:02} AT {:.0} BPM", self.p.order.len(), self.p.song_rows(), secs as u32 / 60, secs as u32 % 60, self.p.bpm), TEXT, ink(0.8), 0);
    }

    /// MIX: a fader, a meter, MUTE and SOLO for each track, then the shared room and the master.
    pub(super) fn mix_view(&self, f: &mut Frame) {
        let solo = self.p.solo.iter().any(|s| *s);
        for t in 0..TRACKS {
            let x = t as f32 * 98.0;
            let sel = self.mix_sel == t;
            let fader = (x, STRIP_Y, 96.0, 100.0);
            f.rect(fader, ink(0.06), if sel { accent(1.0) } else { ink(0.25) }, 4.0);
            let lv = self.p.level[t];
            f.rect((x + 2.0, STRIP_Y + 100.0 * (1.0 - lv), 70.0, 100.0 * lv), rgb(TRACK_RGB[t], 0.45), NOPAINT, 2.0);
            let m = self.sh.meters[t].get().clamp(0.0, 1.0);
            f.rect((x + 76.0, STRIP_Y + 100.0 * (1.0 - m), 16.0, 100.0 * m), rgb(TRACK_RGB[t], 0.95), NOPAINT, 2.0);
            f.text((x, STRIP_Y, 74.0, 20.0), &format!("{} {:.0}", t + 1, lv * 100.0), TEXT, ink(1.0), 1);
            let pan = self.p.pan[t];
            let pt = if pan < 0.4 { "PAN L" } else if pan > 0.6 { "PAN R" } else { "PAN C" };
            f.text((x, STRIP_Y + 78.0, 74.0, 20.0), pt, TEXT, ink(0.8), 1);
            f.widgets.push(Wid { r: fader, id: Id::Fader(t as u8) });
            f.button(Id::Mute(t as u8), (x, STRIP_Y + 104.0, 96.0, 48.0), if self.p.mute[t] { "MUTED" } else { "MUTE" }, self.p.mute[t], None);
            let audible = !self.p.mute[t] && (!solo || self.p.solo[t]);
            f.button(Id::Solo(t as u8), (x, STRIP_Y + 154.0, 96.0, 48.0), if self.p.solo[t] { "SOLO ON" } else if audible { "SOLO" } else { "OFF" }, self.p.solo[t], None);
        }
        let slider = |f: &mut Frame, id: Id, x: f32, label: &str, v: f32, sel: bool| {
            let r = (x, STRIP_Y + 208.0, 386.0, 48.0);
            f.rect(r, ink(0.06), if sel { accent(1.0) } else { ink(0.25) }, 4.0);
            f.rect((r.0 + 2.0, r.1 + 2.0, (r.2 - 4.0) * v, r.3 - 4.0), accent(0.35), NOPAINT, 3.0);
            f.text(r, &format!("{label} {:.0}", v * 100.0), TEXT, ink(1.0), 1);
            f.widgets.push(Wid { r, id });
        };
        slider(f, Id::SpaceFader, 0.0, "SPACE (ROOM)", self.p.space, self.mix_sel == 8);
        slider(f, Id::MasterFader, 394.0, "MASTER", self.p.master, self.mix_sel == 9);
    }

    /// FILE: starter songs, five save slots, SAVE, LOAD, EXPORT and NEW.
    pub(super) fn file_view(&self, f: &mut Frame) {
        let sel = self.file_sel;
        f.text((0.0, STRIP_Y - 2.0, 784.0, 18.0), "STARTER SONGS", TEXT, ink(0.7), 0);
        for i in 0..4 {
            f.button(Id::Starter(i as u8), (i as f32 * 196.0, STRIP_Y + 18.0, 194.0, 48.0), &fit(STARTERS[i].name, 22), sel == i, None);
        }
        f.text((0.0, STRIP_Y + 72.0, 784.0, 18.0), "SAVE SLOTS (CHOOSE ONE, THEN SAVE OR LOAD)", TEXT, ink(0.7), 0);
        for i in 0..files::SLOTS {
            let name = self.slot_names[i].as_deref().map(|n| fit(n, 12)).unwrap_or_else(|| "EMPTY".to_string());
            f.button(Id::Slot(i as u8 + 1), (i as f32 * 157.0, STRIP_Y + 92.0, 155.0, 48.0), &format!("{} {}", i + 1, name), self.slot == i + 1, Some(if sel == 4 + i { 0xFFFFFF } else { TRACK_RGB[i] }));
        }
        let acts = [("SAVE", Id::Save), ("LOAD", Id::Load), ("EXPORT WAV", Id::Export), ("NEW SONG", Id::New)];
        for (i, (l, id)) in acts.iter().enumerate() {
            f.button(*id, (i as f32 * 196.0, STRIP_Y + 148.0, 194.0, 48.0), l, sel == 9 + i, None);
        }
        f.button(Id::Plus, (0.0, STRIP_Y + 204.0, 194.0, 48.0), "DO IT", false, None);
        f.button(Id::Soft(0), (196.0, STRIP_Y + 204.0, 194.0, 48.0), "F1 NEXT VIEW", false, None);
        let on = match sel {
            0..=3 => format!("CURSOR: STARTER {}. {}", STARTERS[sel].name.to_uppercase(), STARTERS[sel].blurb.to_uppercase()),
            4..=8 => format!("CURSOR: SLOT {}", sel - 3),
            9 => format!("CURSOR: SAVE TO SLOT {}", self.slot),
            10 => format!("CURSOR: LOAD SLOT {}", self.slot),
            11 => format!("CURSOR: EXPORT {:.0} S TO A WAV", self.p.song_seconds() + 2.5),
            _ => "CURSOR: START A NEW EMPTY SONG".to_string(),
        };
        f.text((0.0, STRIP_Y + 256.0, 784.0, 18.0), &fit(&on, 92), TEXT, ink(0.9), 0);
        if !self.last_export.is_empty() {
            f.text((0.0, STRIP_Y + 274.0, 784.0, 18.0), &fit(&format!("LAST EXPORT: {}", self.last_export.to_uppercase()), 92), TEXT, ink(0.7), 0);
        }
    }
}

/// Tracks side by side on the 320 x 240 layout.
pub const COMPACT_TRACKS: usize = 3;
const COMPACT_ROWS: usize = 10;
const COMPACT_COL_W: f32 = 98.0;
const COMPACT_X0: f32 = 26.0;
const COMPACT_Y0: f32 = 38.0;
const COMPACT_ROW_H: f32 = 16.0;

impl RunnelApp {
    /// The pattern grid for the pocket device's 320 x 240 screen. There is no touch there, so there are no widgets: the
    /// four soft keys are named in a line of text and the D-pad, -/+ and SHIFT do the rest. This is a layout only: it has
    /// been drawn in the simulator and never run on the device.
    pub fn compact_frame(&self) -> Frame {
        let mut f = Frame::default();
        if self.view != View::Pattern {
            f.text((0.0, 100.0, 320.0, 18.0), &format!("{} HAS NO 320x240", self.view.name()), TEXT, ink(0.8), 1);
            f.text((0.0, 120.0, 320.0, 18.0), "LAYOUT YET: F1 GOES BACK", TEXT, ink(0.8), 1);
            return f;
        }
        let pat = self.p.pat as usize;
        let len = self.p.cur_len();
        let head = format!("{} {:.0} BPM PAT {:02X} {}", if self.running() { "PLAY" } else { "STOP" }, self.p.bpm, pat, if self.rec { "REC" } else { "" });
        f.text((0.0, 0.0, 320.0, 18.0), &head, TEXT, if self.rec { rgb(REC_RED, 1.0) } else { ink(1.0) }, 0);
        let first = (self.cur.track / COMPACT_TRACKS * COMPACT_TRACKS).min(TRACKS - COMPACT_TRACKS);
        let top = self.cur.row.saturating_sub(COMPACT_ROWS / 2).min(len.saturating_sub(COMPACT_ROWS));
        let solo = self.p.solo.iter().any(|s| *s);
        for c in 0..COMPACT_TRACKS {
            let t = first + c;
            let x0 = COMPACT_X0 + c as f32 * COMPACT_COL_W;
            let audible = !self.p.mute[t] && (!solo || self.p.solo[t]);
            let mark = if self.p.mute[t] { "-" } else if self.p.solo[t] { "*" } else { "" };
            let sel = t == self.cur.track;
            if sel {
                f.rect((x0, 20.0, COMPACT_COL_W - 2.0, 18.0), rgb(TRACK_RGB[t], 0.28), rgb(TRACK_RGB[t], 1.0), 3.0);
            }
            f.text((x0, 20.0, COMPACT_COL_W - 2.0, 18.0), &format!("{mark}{} {}", t + 1, KIND_NAMES[self.p.inst[t][0].kind as usize]), TEXT, rgb(TRACK_RGB[t], if audible { 1.0 } else { 0.4 }), 0);
        }
        let head_row = self.playhead();
        for i in 0..COMPACT_ROWS {
            let row = top + i;
            if row >= len {
                break;
            }
            let y = COMPACT_Y0 + i as f32 * COMPACT_ROW_H;
            if row % 4 == 0 {
                f.rect((0.0, y, 320.0, COMPACT_ROW_H - 1.0), ink(0.06), NOPAINT, 0.0);
            }
            if row == self.cur.row {
                f.rect((0.0, y, 320.0, COMPACT_ROW_H - 1.0), accent(0.1), accent(0.5), 0.0);
            }
            if head_row == Some(row) {
                f.rect((0.0, y, 320.0, COMPACT_ROW_H - 1.0), accent(0.22), NOPAINT, 0.0);
            }
            f.text((0.0, y, 24.0, COMPACT_ROW_H), &format!("{row:02X}"), TEXT, ink(if row % 4 == 0 { 0.9 } else { 0.5 }), 1);
            for c in 0..COMPACT_TRACKS {
                let t = first + c;
                let x0 = COMPACT_X0 + c as f32 * COMPACT_COL_W;
                let s = self.p.step(pat, row, t);
                for fld in 0..FIELDS {
                    let at_cursor = self.cur.head.is_none() && self.cur.track == t && self.cur.row == row && self.cur.field == fld;
                    let text = self.field_text(&s, fld);
                    let cell = (x0 + FIELD_X[fld], y, FIELD_W[fld], COMPACT_ROW_H - 1.0);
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
        let softs = if self.shift { "F1 VIEW F2 BLOCK F3 CUT F4 MIX" } else { "F1 VIEW F2 BLOCK F3 COPY F4 PASTE" };
        f.text((0.0, 200.0, 320.0, 18.0), softs, TEXT, ink(0.6), 0);
        let info = if !self.status.is_empty() { self.status.clone() } else { self.inspector() };
        f.text((0.0, 220.0, 320.0, 18.0), &fit(&info, 38), TEXT, if self.status.is_empty() { ink(0.85) } else { accent(1.0) }, 0);
        f
    }
}
