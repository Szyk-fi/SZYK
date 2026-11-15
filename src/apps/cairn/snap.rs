//! Cairn on the SNAP: what the keys do. The screens are in `snap_views.rs`; the engine, the data and the files are the
//! Rove's, untouched. Nothing here ran on the SNAP: it is drawn and tested in the simulator only.
//!
//! The pads are the sixteen steps of the loop (and, in KEYS mode, the in-key notes you play and record). F1 to F4 are
//! named on screen, SHIFT shows the second row of names and turns the pads into a legend. `-` and `+` change the value
//! the view is about; SHIFT with them is the tempo, in every view. See docs/CAIRN.md for the table.

use super::ideas::STARTERS;
use super::model::*;
use super::ui::*;
use super::{files, CairnApp};
use crate::snap_input::{Action, Keys, Mapper, SnapApp};

/// Columns of the MIX view: six tracks, then SPACE, GRIT, SWEEP, VOLUME.
pub const MIX_COLS: usize = TRACKS + 4;
/// Things the FILE list holds: the starters, then AUTO and the save slots.
pub const FILE_ITEMS: usize = STARTERS.len() + files::SLOTS;
/// Rows of the SETUP view: KEY, SCALE, FEEL, LOOP LENGTH.
pub const SETUP_ROWS: usize = 4;
/// Blocks one page of the SONG view shows: one per pad.
pub const SONG_PAGE: usize = 16;
/// Rows of the loop grid on screen (a drum track's four lanes, or four notes of the scale).
const GRID_ROWS: i32 = 4;

/// What the SNAP layout remembers beyond the project.
#[derive(Clone, Copy, Default)]
pub struct SnapState {
    pub map: Mapper,
    /// SHIFT is held (the screen shows the second labels and the legend).
    pub shift: bool,
    /// Pads play and record notes (true) or toggle steps (false).
    pub keys_mode: bool,
    /// The note row the pads edit on a melodic track, as a scale degree.
    pub deg: i32,
    pub mix_sel: usize,
    pub setup_row: usize,
    pub file_sel: usize,
    pub song_page: usize,
}

impl SnapApp for CairnApp {
    fn snap_tick(&mut self, keys: &Keys) {
        self.snap.shift = keys.shift;
        let out = self.snap.map.feed(keys);
        for a in out.as_slice() {
            self.snap_action(*a);
        }
    }
}

impl CairnApp {
    /// The row the pads edit, counted from the top of the four on screen: a drum lane, or the cursor's degree.
    pub fn snap_row_from_top(&self) -> usize {
        let t = self.track;
        if is_drum(t) {
            self.cur_lane.min(LANES - 1)
        } else {
            let top = self.row_off[t] + (GRID_ROWS - 1);
            (top - self.snap.deg.clamp(self.row_off[t], top)) as usize
        }
    }

    /// Moves the edit row up (`d` > 0) or down; a melodic row scrolls the window with it.
    fn snap_move_row(&mut self, d: i32) {
        let t = self.track;
        if is_drum(t) {
            self.cur_lane = (self.cur_lane as i32 - d).clamp(0, GRID_ROWS - 1) as usize;
            self.say(format!("ROW {}", DRUM_LANES[t][self.cur_lane]));
        } else {
            let deg = (self.snap.deg.clamp(self.row_off[t], self.row_off[t] + GRID_ROWS - 1) + d).clamp(DEG_MIN, DEG_MAX);
            self.snap.deg = deg;
            let top = GRID_ROWS - 1;
            if deg > self.row_off[t] + top {
                self.row_off[t] = (deg - top).min(DEG_MAX - 8);
            } else if deg < self.row_off[t] {
                self.row_off[t] = deg.max(DEG_MIN);
            }
            self.say(format!("ROW {}", self.degree_name(t, deg)));
        }
    }

    /// After anything that can move a track's window: the edit row is on screen again.
    fn snap_fit_row(&mut self) {
        let t = self.track;
        if !is_drum(t) {
            self.snap.deg = self.snap.deg.clamp(self.row_off[t], self.row_off[t] + GRID_ROWS - 1);
        }
    }

    pub(crate) fn snap_select_track(&mut self, t: usize) {
        self.select_track(t);
        let t = self.track;
        if !is_drum(t) {
            // the lowest note of the window, so the first pad press lands on a note you can see
            self.snap.deg = self.row_off[t];
        }
        self.say(format!("TRACK {}", TRACK_NAMES[t]));
    }

    fn snap_mute(&mut self, t: usize) {
        self.press(Id::Mute(t as u8));
        let m = self.p.mute[t];
        self.say(format!("{} {}", TRACK_NAMES[t], if m { "MUTED" } else { "BACK ON" }));
    }

    fn snap_volume(&mut self, d: i32) {
        self.edit(|p| p.macros[3] = (p.macros[3] + d as f32 * 0.05).clamp(0.0, 1.0));
        self.say(format!("VOLUME {:.0}", self.p.macros[3] * 100.0));
    }

    fn snap_tempo(&mut self, d: i32) {
        self.set_tempo(self.p.bpm + d as f32);
        self.say(format!("TEMPO {:.0} BPM", self.p.bpm));
    }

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

    /// One action from the keys. Every action is its own undo step.
    pub fn snap_action(&mut self, a: Action) {
        self.gesture();
        match a {
            Action::Play => self.play_toggle(),
            Action::Rec => {
                self.toggle_rec();
                // recording is playing: the pads play notes while it is armed, and edit steps when it is not
                self.snap.keys_mode = self.rec;
            }
            Action::Mute => {
                let t = if self.view == View::Mix && self.snap.mix_sel < TRACKS { self.snap.mix_sel } else { self.track };
                self.snap_mute(t);
            }
            Action::Act => self.snap_act(),
            Action::NextView => self.snap_view(1),
            Action::PrevView => self.snap_view(-1),
            Action::OpenDeck => {}
            Action::Volume(d) => self.snap_volume(d),
            Action::Value { d, shift: true } => self.snap_tempo(d),
            Action::Value { d, shift: false } => self.snap_value(d),
            Action::Soft { key, shift, repeat } => self.snap_soft(key as usize, shift, repeat),
            Action::Pad { pad, shift } => self.snap_pad(pad as usize, shift),
        }
        self.sync_song_page();
    }

    fn sync_song_page(&mut self) {
        if self.sel_block < self.p.blocks.len() {
            self.snap.song_page = self.sel_block / SONG_PAGE;
        } else {
            self.snap.song_page = self.snap.song_page.min(self.p.blocks.len() / SONG_PAGE);
        }
    }

    fn snap_view(&mut self, d: i32) {
        let v = self.view.step(d);
        self.set_view(v);
        self.say(v.name());
    }

    /// SHIFT + REC: the main thing the view is for.
    fn snap_act(&mut self) {
        match self.view {
            View::Loop => self.new_idea(),
            View::Song => self.snap_build(),
            View::Mix => {
                let t = self.snap.mix_sel.min(TRACKS - 1);
                self.press(Id::Solo(t as u8));
                let s = self.p.solo[t];
                self.say(format!("{} {}", TRACK_NAMES[t], if s { "SOLO" } else { "OUT OF SOLO" }));
            }
            View::Setup => self.press(Id::Surprise),
            View::File => self.snap_file_open(),
        }
    }

    fn snap_build(&mut self) {
        self.press(Id::Build);
        self.snap.song_page = 0;
    }

    // ------------------------------------------------------------------ values

    fn snap_value(&mut self, d: i32) {
        match self.view {
            View::Loop => self.snap_move_row(d),
            View::Song => {
                if self.sel_block < self.p.blocks.len() {
                    self.press(if d > 0 { Id::RepUp } else { Id::RepDown });
                    self.say(format!("REPEATS {}", self.p.blocks[self.sel_block].repeats));
                }
            }
            View::Mix => self.snap_mix_change(d),
            View::Setup => self.snap_setup_change(d),
            View::File => {
                self.snap.file_sel = (self.snap.file_sel as i32 + d).clamp(0, FILE_ITEMS as i32 - 1) as usize;
                self.snap_file_follow();
            }
        }
    }

    fn snap_mix_change(&mut self, d: i32) {
        let c = self.snap.mix_sel.min(MIX_COLS - 1);
        let step = 0.05 * d as f32;
        if c < TRACKS {
            self.edit(|p| p.level[c] = (p.level[c] + step).clamp(0.0, 1.0));
            self.say(format!("{} LEVEL {:.0}", TRACK_NAMES[c], self.p.level[c] * 100.0));
        } else {
            let m = c - TRACKS;
            self.edit(|p| p.macros[m] = (p.macros[m] + step).clamp(0.0, 1.0));
            self.say(format!("{} {:.0}", ["SPACE", "GRIT", "SWEEP", "VOLUME"][m], self.p.macros[m] * 100.0));
        }
    }

    fn snap_setup_change(&mut self, d: i32) {
        match self.snap.setup_row {
            0 => self.edit(|p| p.root = (p.root as i32 + d).rem_euclid(12) as u8),
            1 => self.edit(|p| p.scale = (p.scale as i32 + d).rem_euclid(SCALES.len() as i32) as u8),
            2 => {
                self.edit(|p| p.style = (p.style as i32 + d).rem_euclid(STYLES.len() as i32) as u8);
                self.say(format!("FEEL: {}", STYLES[self.p.style as usize]));
            }
            _ => {
                let order = [1u8, 2, 4];
                let i = (order.iter().position(|b| *b == self.p.bars).unwrap_or(1) as i32 + d).clamp(0, 2) as usize;
                self.press(Id::BarsSel(order[i]));
            }
        }
    }

    // ------------------------------------------------------------------ soft keys

    fn snap_soft(&mut self, key: usize, shift: bool, repeat: bool) {
        // only the MIX view's PREV and NEXT make sense held down
        if repeat && !(self.view == View::Mix && key < 2 && !shift) {
            return;
        }
        match (self.view, shift, key) {
            (View::Loop, false, 0) => self.new_idea(),
            (View::Loop, false, 1) => {
                let t = (self.track + 1) % TRACKS;
                self.snap_select_track(t);
            }
            (View::Loop, false, 2) | (View::Song, true, 3) | (View::Mix, true, 0) | (View::Setup, false, 2) | (View::File, true, 0) => self.snap_undo(),
            (View::Loop, false, 3) | (View::Song, false, 0) => {
                self.snap_build();
                if self.view == View::Loop {
                    self.set_view(View::Song);
                }
            }
            (View::Loop, true, 0) => self.clear_track(),
            (View::Loop, true, 1) => self.press(Id::Sound),
            (View::Loop, true, 2) | (View::Mix, true, 1) | (View::Setup, false, 3) | (View::File, true, 1) => self.snap_redo(),
            (View::Loop, true, 3) => {
                self.snap.keys_mode = !self.snap.keys_mode;
                self.say(if self.snap.keys_mode { "PADS PLAY NOTES" } else { "PADS EDIT STEPS" });
            }
            (View::Song, false, 1) => self.press(Id::AddBlock),
            (View::Song, false, 2) => self.press(Id::Dup),
            (View::Song, false, 3) => self.press(Id::Del),
            (View::Song, true, 0) => self.press(Id::SongMode),
            (View::Song, true, 1) => self.press(Id::MoveL),
            (View::Song, true, 2) => self.press(Id::MoveR),
            (View::Mix, false, 0) => self.snap.mix_sel = (self.snap.mix_sel + MIX_COLS - 1) % MIX_COLS,
            (View::Mix, false, 1) => self.snap.mix_sel = (self.snap.mix_sel + 1) % MIX_COLS,
            (View::Mix, false, 2) => {
                let t = self.snap.mix_sel.min(TRACKS - 1);
                self.snap_mute(t);
            }
            (View::Mix, false, 3) => {
                let t = self.snap.mix_sel.min(TRACKS - 1);
                self.press(Id::Solo(t as u8));
                let s = self.p.solo[t];
                self.say(format!("{} {}", TRACK_NAMES[t], if s { "SOLO" } else { "OUT OF SOLO" }));
            }
            (View::Setup, false, 0) => self.snap.setup_row = (self.snap.setup_row + 1) % SETUP_ROWS,
            (View::Setup, false, 1) => self.press(Id::Surprise),
            (View::Setup, true, 0) => self.snap.setup_row = (self.snap.setup_row + SETUP_ROWS - 1) % SETUP_ROWS,
            (View::File, false, 0) => self.snap_file_open(),
            (View::File, false, 1) => self.save_slot(),
            (View::File, false, 2) => self.start_export(),
            (View::File, false, 3) => self.press(Id::New),
            _ => {}
        }
        self.snap_fit_row();
    }

    // ------------------------------------------------------------------ files

    fn snap_file_follow(&mut self) {
        // the cursor on a save slot makes it the slot SAVE writes to
        if self.snap.file_sel >= STARTERS.len() {
            self.slot = self.snap.file_sel - STARTERS.len();
        }
    }

    /// OPEN on a starter starts from it; on a slot it loads that slot.
    fn snap_file_open(&mut self) {
        let i = self.snap.file_sel.min(FILE_ITEMS - 1);
        if i < STARTERS.len() {
            self.load_starter(i);
        } else {
            self.slot = i - STARTERS.len();
            self.load_slot();
        }
    }

    // ------------------------------------------------------------------ pads

    fn snap_pad(&mut self, pad: usize, shift: bool) {
        let pad = pad.min(15);
        match (self.view, shift) {
            (View::Loop, false) => self.snap_loop_pad(pad),
            (View::Loop, true) => self.snap_loop_shift_pad(pad),
            (View::Song, false) => {
                let i = self.snap.song_page * SONG_PAGE + pad;
                if i < self.p.blocks.len() {
                    self.sel_block = i;
                } else if i == self.p.blocks.len() && i < MAX_BLOCKS {
                    self.press(Id::AddBlock);
                }
            }
            (View::Song, true) => self.snap_song_shift_pad(pad),
            (View::Mix, false) => {
                if pad < MIX_COLS {
                    self.snap.mix_sel = pad;
                    if pad < TRACKS {
                        self.track = pad;
                    }
                }
            }
            (View::Mix, true) => {
                if pad < TRACKS {
                    self.snap_mute(pad);
                } else if pad < 2 * TRACKS {
                    self.press(Id::Solo((pad - TRACKS) as u8));
                }
            }
            (View::Setup, false) => {
                // the pads are the twelve notes of the key, lowest at the bottom left
                let r = crate::pad_order::rank(pad);
                if r < 12 {
                    self.press(Id::Root(r as u8));
                    self.say(format!("KEY {}", ROOT_NAMES[r]));
                }
            }
            (View::Setup, true) => match pad {
                0..=5 => self.press(Id::ScaleSel(pad as u8)),
                6..=11 => self.press(Id::StyleSel((pad - 6) as u8)),
                12 => self.press(Id::BarsSel(1)),
                13 => self.press(Id::BarsSel(2)),
                14 => self.press(Id::BarsSel(4)),
                _ => self.press(Id::Surprise),
            },
            (View::File, false) => {
                if pad < STARTERS.len() {
                    self.snap.file_sel = pad;
                    self.load_starter(pad);
                }
            }
            (View::File, true) => match pad {
                0..=4 => {
                    self.snap.file_sel = STARTERS.len() + pad;
                    self.slot = pad;
                    self.say(if pad == 0 { "AUTO CHOSEN".to_string() } else { format!("SLOT {pad} CHOSEN") });
                }
                5 => self.save_slot(),
                6 => self.load_slot(),
                7 => self.start_export(),
                8 => self.press(Id::New),
                _ => {}
            },
        }
        self.snap_fit_row();
    }

    /// A pad on the LOOP view: a step of the edit row, or a note to play (and record).
    fn snap_loop_pad(&mut self, pad: usize) {
        let t = self.track;
        if self.snap.keys_mode {
            if is_drum(t) {
                self.play_pad(pad % LANES);
            } else {
                // both rows of the grid are keys: the lowest at the bottom left, the highest at the top right
                self.play_key(crate::pad_order::rank(pad));
            }
        } else {
            let from_top = self.snap_row_from_top();
            self.press_cell(from_top, pad, None);
        }
    }

    fn snap_loop_shift_pad(&mut self, pad: usize) {
        match pad {
            0..=5 => self.snap_select_track(pad),
            6 => {
                self.press(Id::Bar);
                self.say(format!("BAR {} OF {}", self.page + 1, self.p.bars));
            }
            7 => self.press(Id::Scene(((self.p.scene as usize + 1) % SCENES) as u8)),
            8 => self.snap_mute(self.track),
            9 => {
                let t = self.track;
                self.press(Id::Solo(t as u8));
                let s = self.p.solo[t];
                self.say(format!("{} {}", TRACK_NAMES[t], if s { "SOLO" } else { "OUT OF SOLO" }));
            }
            10 => self.snap_tempo(-1),
            11 => self.snap_tempo(1),
            12 => self.press(Id::Surprise),
            _ => {}
        }
    }

    fn snap_song_shift_pad(&mut self, pad: usize) {
        match pad {
            0..=5 => {
                if self.sel_block < self.p.blocks.len() {
                    let (i, s) = (self.sel_block, pad as u8);
                    self.edit(|p| p.blocks[i].scene = s);
                    self.say(format!("BLOCK {} IS SCENE {}", i + 1, SCENE_LETTERS[pad]));
                }
            }
            6 => self.press(Id::BlockLabel),
            7 => self.press(Id::Fill),
            8 => self.press(Id::Riser),
            9..=14 => self.press(Id::Who((pad - 9) as u8)),
            _ => {
                let pages = self.p.blocks.len() / SONG_PAGE + 1;
                self.snap.song_page = (self.snap.song_page + 1) % pages;
            }
        }
    }

    /// The labels the pads have while SHIFT is held, by pad (grid order).
    pub fn snap_legend(&self) -> [String; 16] {
        let mut l: [String; 16] = Default::default();
        let mut set = |i: usize, s: &str| l[i] = s.to_string();
        match self.view {
            View::Loop => {
                for t in 0..TRACKS {
                    set(t, TRACK_NAMES[t]);
                }
                for (i, s) in ["BAR", "SCENE", "MUTE", "SOLO", "TEMPO -", "TEMPO +", "SURPRISE"].iter().enumerate() {
                    set(6 + i, s);
                }
            }
            View::Song => {
                for s in 0..SCENES {
                    set(s, &format!("SCENE {}", SCENE_LETTERS[s]));
                }
                set(6, "LABEL");
                set(7, "FILL");
                set(8, "RISER");
                let scene = if self.sel_block < self.p.blocks.len() { self.p.blocks[self.sel_block].scene as usize } else { self.p.scene as usize };
                for t in 0..TRACKS {
                    let plays = self.p.scene_mutes[scene.min(SCENES - 1)] >> t & 1 == 0;
                    set(9 + t, &if plays { TRACK_NAMES[t].to_string() } else { format!("-{}", TRACK_NAMES[t]) });
                }
                set(15, "PAGE");
            }
            View::Mix => {
                for t in 0..TRACKS {
                    set(t, &format!("MUTE {}", t + 1));
                    set(TRACKS + t, &format!("SOLO {}", t + 1));
                }
            }
            View::Setup => {
                for (i, s) in ["BRIGHT", "MELLOW", "DUSKY", "FLOATY", "E.BRIGHT", "E.DARK"].iter().enumerate() {
                    set(i, s);
                }
                for (i, s) in STYLES.iter().enumerate() {
                    set(6 + i, s);
                }
                for (i, s) in ["1 BAR", "2 BARS", "4 BARS", "SURPRISE"].iter().enumerate() {
                    set(12 + i, s);
                }
            }
            View::File => {
                for (i, s) in ["AUTO", "SLOT 1", "SLOT 2", "SLOT 3", "SLOT 4", "SAVE", "LOAD", "EXPORT", "NEW"].iter().enumerate() {
                    set(i, s);
                }
            }
        }
        l
    }

    /// The names of the four soft keys: plain, or with SHIFT. An empty one is not used in this view.
    pub fn snap_fkeys(&self, shift: bool) -> [String; 4] {
        let s = |a: &str, b: &str, c: &str, d: &str| [a.to_string(), b.to_string(), c.to_string(), d.to_string()];
        match (self.view, shift) {
            (View::Loop, false) => s("IDEA", "TRACK", "UNDO", "BUILD"),
            (View::Loop, true) => s("CLEAR", "SOUND", "REDO", if self.snap.keys_mode { "STEPS" } else { "KEYS" }),
            (View::Song, false) => s("BUILD", "ADD", "COPY", "DELETE"),
            (View::Song, true) => s(if self.p.song_mode { "PLAY LOOP" } else { "PLAY SONG" }, "EARLIER", "LATER", "UNDO"),
            (View::Mix, false) => s("PREV", "NEXT", "MUTE", "SOLO"),
            (View::Mix, true) => s("UNDO", "REDO", "", ""),
            (View::Setup, false) => s("ROW", "SURPRISE", "UNDO", "REDO"),
            (View::Setup, true) => s("ROW BACK", "", "", ""),
            (View::File, false) => s("OPEN", "SAVE", "EXPORT", "NEW"),
            (View::File, true) => s("UNDO", "REDO", "", ""),
        }
    }

    /// The pads' lights on the SNAP: the steps of the edit row (with the playhead), or the root notes in KEYS mode.
    pub fn snap_lights(&self) -> [crate::led_output::PadColor; 16] {
        use crate::led_output::PadColor;
        let mut out = [PadColor::Off; 16];
        if self.view != View::Loop {
            return out;
        }
        let (t, scene) = (self.track, self.p.scene as usize);
        let head = self.sh.pos.load(std::sync::atomic::Ordering::Relaxed);
        if self.snap.keys_mode {
            return self.lights();
        }
        let from_top = self.snap_row_from_top();
        for i in 0..16 {
            let step = self.page * 16 + i;
            let on = step < self.p.steps() && {
                let c = self.p.clip(scene, t).cells[step];
                if is_drum(t) { c.lanes() >> from_top & 1 == 1 } else { c.has_degree(self.row_off[t] + (GRID_ROWS - 1) - from_top as i32) }
            };
            out[i] = if self.running() && head >= 0 && head as usize == step { PadColor::Yellow } else if on { PadColor::Green } else { PadColor::Off };
        }
        out
    }
}
