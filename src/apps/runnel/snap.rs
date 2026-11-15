//! Runnel on the SNAP: what the keys do. There is no D-pad, no stick and no touch, so the cursor is moved by the four soft
//! keys and by SHIFT chords, and the pads keep playing notes. The screens are in `snap_views.rs`; the engine, the project
//! data and the files are the Rove's, untouched. Nothing here ran on the SNAP: simulator and tests only.
//!
//! PATTERN: F1 UP, F2 DOWN, F3 LEFT, F4 RIGHT (held: they repeat); `-` / `+` change the value under the cursor;
//! SHIFT + `-` / `+` move a whole track; SHIFT + pad jumps to a row (the pad grid is a map of the pattern, top left the
//! first row, bottom right the last sixteenth of it); SHIFT + F1 to F4 are BLOCK, COPY, PASTE, UNDO; SHIFT + REC
//! (ACT) opens a map of sixteen commands and the next pad runs one. Pads play notes, and with REC armed they write them.
//! Every other view uses the same keys for its own jobs: its soft keys are named on screen. docs/RUNNEL.md has the tables
//! and the measured number of key presses for the usual edits.

use super::model::*;
use super::ui::*;
use super::{RunnelApp, FILE_ITEMS};
use crate::snap_input::{fit, Action, Keys, Mapper, SnapApp};

/// Columns of the MIX view: eight tracks, then SPACE and MASTER.
pub const MIX_COLS: usize = TRACKS + 2;
/// Sixteen commands the ACT map offers in PATTERN, by pad (grid order).
pub const ACT_MAP: [&str; 16] = ["NOTE OFF", "CLEAR", "INSERT", "DELETE", "REDO", "CUT", "MIX-IN", "SOLO", "NOTE -1", "NOTE +1", "TEMPO -", "TEMPO +", "PAT -", "PAT +", "LEN", "STEP"];

/// What the SNAP layout remembers beyond the project.
#[derive(Clone, Copy, Default)]
pub struct SnapState {
    pub map: Mapper,
    /// SHIFT is held (the screen shows the second labels and the jump map).
    pub shift: bool,
    /// The ACT map is open: the next pad runs a command.
    pub act: bool,
    /// The first of the three tracks on screen.
    pub first_track: usize,
}

impl SnapApp for RunnelApp {
    fn snap_tick(&mut self, keys: &Keys) {
        self.snap.shift = keys.shift;
        let out = self.snap.map.feed(keys);
        for a in out.as_slice() {
            self.snap_action(*a);
        }
    }
}

impl RunnelApp {
    pub fn snap_undo(&mut self) {
        if self.undo() {
            self.say("UNDONE");
        } else {
            self.say("NOTHING TO UNDO");
        }
    }

    pub fn snap_redo(&mut self) {
        if self.redo() {
            self.say("DONE AGAIN");
        } else {
            self.say("NOTHING TO REDO");
        }
    }

    /// Keeps the three tracks on screen around the cursor's track.
    fn snap_follow(&mut self) {
        let shown = SNAP.tracks_shown;
        let t = self.cur.track.min(TRACKS - 1);
        if t < self.snap.first_track {
            self.snap.first_track = t;
        }
        if t >= self.snap.first_track + shown {
            self.snap.first_track = t + 1 - shown;
        }
        self.snap.first_track = self.snap.first_track.min(TRACKS - shown);
    }

    fn snap_tempo(&mut self, d: i32) {
        self.set_tempo(self.p.bpm + d as f32);
        self.say(format!("TEMPO {:.0} BPM", self.p.bpm));
    }

    fn snap_volume(&mut self, d: i32) {
        self.edit(|p| p.master = (p.master + d as f32 * 0.05).clamp(0.0, 1.0));
        self.say(format!("VOLUME {:.0}", self.p.master * 100.0));
    }

    fn snap_pan(&mut self, d: i32) {
        let t = self.mix_sel;
        if t < TRACKS {
            self.gesture();
            self.edit(|p| p.pan[t] = ((p.pan[t] * 10.0).round() / 10.0 + d as f32 * 0.1).clamp(0.0, 1.0));
            let pan = self.p.pan[t];
            self.say(format!("TRACK {} PAN {}", t + 1, if pan < 0.4 { "LEFT" } else if pan > 0.6 { "RIGHT" } else { "CENTRE" }));
        }
    }

    fn snap_mute_target(&self) -> usize {
        if self.view == View::Mix && self.mix_sel < TRACKS { self.mix_sel } else { self.cur.track }
    }

    /// One action from the keys. Every action is its own undo step.
    pub fn snap_action(&mut self, a: Action) {
        self.gesture();
        if self.snap.act {
            // the ACT map is open: a pad runs a command, any other key closes it and does its own job
            self.snap.act = false;
            if let Action::Pad { pad, .. } = a {
                self.snap_command(pad as usize);
                self.snap_follow();
                return;
            }
        }
        match a {
            Action::Play => self.play_toggle(),
            Action::Rec => self.toggle_rec(),
            Action::Mute => {
                let t = self.snap_mute_target();
                self.toggle_mute(t);
            }
            Action::Act => self.snap_act(),
            Action::NextView | Action::PrevView => {
                let v = self.view.step(if a == Action::NextView { 1 } else { -1 });
                self.set_view(v);
                self.say(v.name());
            }
            Action::OpenDeck => {}
            Action::Volume(d) => self.snap_volume(d),
            Action::Value { d, shift: true } => self.snap_shift_value(d),
            Action::Value { d, shift: false } => self.snap_value(d),
            Action::Soft { key, shift, repeat } => self.snap_soft(key as usize, shift, repeat),
            Action::Pad { pad, shift: false } => self.pad(pad as usize),
            Action::Pad { pad, shift: true } => self.snap_jump(pad as usize),
        }
        self.snap_follow();
    }

    /// SHIFT + REC: the PATTERN's command map, or the main job of another view.
    fn snap_act(&mut self) {
        match self.view {
            View::Pattern => {
                self.snap.act = true;
                self.say("PICK A COMMAND WITH A PAD");
            }
            View::Song => self.pat_copy(),
            View::Sound => self.audition(),
            View::Mix => {
                let t = self.snap_mute_target();
                self.toggle_solo(t);
            }
            View::File => self.file_do(),
        }
    }

    fn snap_value(&mut self, d: i32) {
        match self.view {
            View::File => {
                self.edit_key = None;
                self.file_sel = (self.file_sel as i32 + d).clamp(0, FILE_ITEMS as i32 - 1) as usize;
            }
            _ => self.change(d, false),
        }
    }

    fn snap_shift_value(&mut self, d: i32) {
        match self.view {
            View::Pattern => self.move_track(d),
            View::Song => self.song_pick((self.ord as i32 + d).clamp(0, self.p.order.len() as i32 - 1) as usize),
            View::Sound | View::Mix => self.change(d, true),
            View::File => self.snap_value(d),
        }
    }

    // ------------------------------------------------------------------ soft keys

    fn snap_soft(&mut self, key: usize, shift: bool, repeat: bool) {
        let nav = !shift && (self.view == View::Pattern || (self.view == View::Mix && key < 2));
        if repeat && !nav {
            return;
        }
        match (self.view, shift, key) {
            (View::Pattern, false, 0) => self.move_row(-1),
            (View::Pattern, false, 1) => self.move_row(1),
            (View::Pattern, false, 2) => self.move_field(-1),
            (View::Pattern, false, 3) => self.move_field(1),
            (View::Pattern, true, 0) => self.block_toggle(),
            (View::Pattern, true, 1) => self.copy_block(false),
            (View::Pattern, true, 2) => self.paste_block(false),
            (_, true, 3) => self.snap_undo(),
            (View::Song, false, 0) => self.order_add(),
            (View::Song, false, 1) => self.order_del(),
            (View::Song, false, 2) => self.pat_new(),
            (View::Song, false, 3) => self.play_mode(),
            (View::Song, true, 0) => self.order_move(-1),
            (View::Song, true, 1) => self.order_move(1),
            (View::Sound, false, 0) => self.snd.0 = (self.snd.0 + 1) % SLOTS,
            (View::Sound, false, 1) => self.snd.1 = (self.snd.1 + 1) % 4,
            (View::Sound, false, 2) => self.audition(),
            (View::Sound, false, 3) => self.cur.track = (self.cur.track + 1) % TRACKS,
            (View::Sound, true, 0) => self.snd.0 = (self.snd.0 + SLOTS - 1) % SLOTS,
            (View::Sound, true, 1) => self.snd.1 = (self.snd.1 + 3) % 4,
            (View::Mix, false, 0) => self.snap_mix_to((self.mix_sel + MIX_COLS - 1) % MIX_COLS),
            (View::Mix, false, 1) => self.snap_mix_to((self.mix_sel + 1) % MIX_COLS),
            (View::Mix, false, 2) => {
                let t = self.snap_mute_target();
                self.toggle_mute(t);
            }
            (View::Mix, false, 3) => {
                let t = self.snap_mute_target();
                self.toggle_solo(t);
            }
            (View::Mix, true, 0) => self.snap_pan(-1),
            (View::Mix, true, 1) => self.snap_pan(1),
            (View::File, false, 0) => self.file_do(),
            (View::File, false, 1) => self.press(Id::Save),
            (View::File, false, 2) => self.press(Id::Load),
            (View::File, false, 3) => self.press(Id::Export),
            (View::File, true, 0) => self.press(Id::New),
            (View::Song | View::Sound | View::Mix | View::File, true, 2) => self.snap_redo(),
            _ => {}
        }
    }

    fn snap_mix_to(&mut self, c: usize) {
        self.mix_sel = c.min(MIX_COLS - 1);
        if self.mix_sel < TRACKS {
            self.cur.track = self.mix_sel;
        }
    }

    // ------------------------------------------------------------------ pads

    /// SHIFT + pad: go to the thing the pad stands for (a row of the pattern, an entry, a slot, a column, an item).
    pub fn snap_jump(&mut self, pad: usize) {
        let pad = pad.min(15);
        match self.view {
            View::Pattern => {
                let len = self.p.cur_len();
                let row = (pad * (len / 16).max(1)).min(len - 1);
                self.cur.head = None;
                self.cur.row = row;
                self.edit_key = None;
                self.follow();
            }
            View::Song => self.song_pick(pad.min(self.p.order.len() - 1)),
            View::Sound => {
                if pad < SLOTS {
                    self.snd.0 = pad;
                } else if pad < SLOTS + 4 {
                    self.snd.1 = pad - SLOTS;
                }
            }
            View::Mix => {
                if pad < MIX_COLS {
                    self.snap_mix_to(pad);
                }
            }
            View::File => {
                if pad < FILE_ITEMS {
                    self.file_sel = pad;
                }
            }
        }
    }

    /// The command the ACT map has on pad `pad` (PATTERN).
    fn snap_command(&mut self, pad: usize) {
        let t = self.cur.track;
        match pad {
            0 => self.note_off(),
            1 => self.clear_cell(),
            2 => self.insert_row(),
            3 => self.delete_row(),
            4 => self.snap_redo(),
            5 => self.copy_block(true),
            6 => self.paste_block(true),
            7 => self.toggle_solo(t),
            8 => self.transpose(-1),
            9 => self.transpose(1),
            10 => self.snap_tempo(-1),
            11 => self.snap_tempo(1),
            12 => self.snap_pat(-1),
            13 => self.snap_pat(1),
            14 => {
                let pat = self.p.pat as usize;
                let at = LENGTHS.iter().position(|l| *l as usize == self.p.cur_len()).unwrap_or(1);
                let n = LENGTHS[(at + 1) % LENGTHS.len()];
                self.edit(|p| p.pattern_mut(pat).len = n);
                self.cur.row = self.cur.row.min(self.p.cur_len() - 1);
                self.follow();
                self.say(format!("PATTERN IS {n} ROWS"));
            }
            _ => {
                let n = (self.p.edit_step + 1) % 9;
                self.edit(|p| p.edit_step = n);
                self.say(format!("A NOTE MOVES THE CURSOR {n} ROW{}", if n == 1 { "" } else { "S" }));
            }
        }
    }

    fn snap_pat(&mut self, d: i32) {
        self.edit(|p| p.pat = (p.pat as i32 + d).rem_euclid(PATTERNS as i32) as u8);
        self.cur.row = self.cur.row.min(self.p.cur_len() - 1);
        self.follow();
        self.say(format!("PATTERN {:02X}", self.p.pat));
    }

    // ------------------------------------------------------------------ what the screen says

    /// The names of the four soft keys: plain, or with SHIFT. An empty one is not used in this view.
    pub fn snap_fkeys(&self, shift: bool) -> [String; 4] {
        let s = |a: &str, b: &str, c: &str, d: &str| [a.to_string(), b.to_string(), c.to_string(), d.to_string()];
        match (self.view, shift) {
            (View::Pattern, false) => s("UP", "DOWN", "LEFT", "RIGHT"),
            (View::Pattern, true) => s(if self.anchor.is_some() { "BLOCK OFF" } else { "BLOCK" }, "COPY", "PASTE", "UNDO"),
            (View::Song, false) => s("ADD", "DELETE", "NEW PAT", if self.p.song_mode { "PLAY ONE" } else { "PLAY ALL" }),
            (View::Song, true) => s("MOVE UP", "MOVE DOWN", "REDO", "UNDO"),
            (View::Sound, false) => s("SLOT", "FIELD", "HEAR IT", "TRACK"),
            (View::Sound, true) => s("SLOT -", "FIELD -", "REDO", "UNDO"),
            (View::Mix, false) => s("PREV", "NEXT", "MUTE", "SOLO"),
            (View::Mix, true) => s("PAN -", "PAN +", "REDO", "UNDO"),
            (View::File, false) => s("DO IT", "SAVE", "LOAD", "EXPORT"),
            (View::File, true) => s("NEW", "", "REDO", "UNDO"),
        }
    }

    /// The labels the pads have while SHIFT is held (and the map of the ACT key), by pad (grid order).
    pub fn snap_legend(&self) -> [String; 16] {
        let mut l: [String; 16] = Default::default();
        match self.view {
            View::Pattern => {
                let len = self.p.cur_len();
                for i in 0..16 {
                    l[i] = format!("{:02X}", (i * (len / 16).max(1)).min(len - 1));
                }
            }
            View::Song => {
                for i in 0..16 {
                    l[i] = format!("GO {:02}", i + 1);
                }
            }
            View::Sound => {
                for i in 0..SLOTS {
                    l[i] = format!("SLOT {}", i + 1);
                }
                for (i, n) in ["KIND", "PATCH", "VOLUME", "TUNE"].iter().enumerate() {
                    l[SLOTS + i] = n.to_string();
                }
            }
            View::Mix => {
                for t in 0..TRACKS {
                    l[t] = format!("TRACK {}", t + 1);
                }
                l[TRACKS] = "SPACE".to_string();
                l[TRACKS + 1] = "MASTER".to_string();
            }
            View::File => {
                for (i, n) in ["STARTER 1", "STARTER 2", "STARTER 3", "STARTER 4", "SLOT 1", "SLOT 2", "SLOT 3", "SLOT 4", "SLOT 5", "SAVE", "LOAD", "EXPORT", "NEW"].iter().enumerate() {
                    l[i] = n.to_string();
                }
            }
        }
        l
    }

    /// The ACT map's labels, by pad.
    pub fn snap_act_map(&self) -> [String; 16] {
        let mut l: [String; 16] = Default::default();
        for i in 0..16 {
            l[i] = ACT_MAP[i].to_string();
        }
        l[14] = format!("LEN {}", self.p.cur_len());
        l[15] = format!("STEP {}", self.p.edit_step);
        l[4] = "REDO".to_string();
        l[0] = fit(ACT_MAP[0], 9);
        l
    }
}
