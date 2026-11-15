//! Runnel: a tracker for the Rove. Eight tracks run down the screen as columns, each row is a sixteenth note, and
//! every cell holds a note, an instrument slot, a volume and one effect command. Patterns of 16, 32 or 64 rows are
//! chained in a song order and played by the project clock.
//!
//! Everything is reachable without touch: the cursor moves with the D-pad (left and right through the fields, up and
//! down through the rows), `-` and `+` (the first knob) change the value under it, SHIFT (L1) turns the pads into a
//! legend of commands, and the four soft keys F1 to F4 are labelled on screen. Touch is an addition at 800x480.
//!
//! The sound is reused: the Analog Drums voices (DRUMS), the Acid Lab bass (BASS), Cairn's six-voice poly (KEYS, LEAD,
//! PLUCK), the shared room and limiter. Samples are not played: the sampler's engine is not reusable in a few lines.
//! See docs/RUNNEL.md.
//!
//! The project is plain data in `model.rs`, the audio is in `engine.rs`, the files in `files.rs`, the screens in
//! `views.rs` and `ui.rs`. A 320 x 240 layout can be added beside the 800 x 480 one without touching the first three.

#![allow(dead_code)]

pub mod edit;
pub mod engine;
pub mod files;
pub mod model;
pub mod snap;
mod snap_views;
pub mod songs;
pub mod ui;
mod views;

#[cfg(test)]
pub(crate) mod tests;
#[cfg(test)]
mod snap_tests;

use crate::app::{App, DawExtra, Input, RowShape, SlintExtra};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::clock::{Clock, Snap, Transport};
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::led_output::PadColor;
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::spleen_fonts::{SPLEEN_16X32, SPLEEN_6X12};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use embedded_graphics::text::Text;
use engine::*;
use model::*;
use songs::*;
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};
use ui::*;
use views::{HEAD_COUNT, ROWS_SHOWN};

pub const NAME: &str = "Runnel";
pub const ID: &str = "runnel";
/// Things the FILE view's cursor can be on: 4 starters, 5 slots, SAVE, LOAD, EXPORT, NEW.
pub const FILE_ITEMS: usize = 13;
const MAX_UNDO: usize = 64;

const BG: Rgb565 = Rgb565::new(2, 4, 4);
const INKC: Rgb565 = Rgb565::new(28, 56, 28);
const DIM: Rgb565 = Rgb565::new(12, 24, 16);

/// Where exports are written: the SD card's `exports` folder.
pub fn export_dir() -> PathBuf {
    crate::apps::sd_browser::sd_root().join("exports")
}

/// The place the cursor is: a row, a track and a field of it, or one of the strip fields above the grid.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Cursor {
    pub row: usize,
    pub track: usize,
    pub field: usize,
    pub head: Option<usize>,
}

/// What the audio thread is given.
pub struct Wiring {
    pub sh: Arc<Shared>,
    pub clock: Arc<Transport>,
    pub mix_level: Arc<crate::util::AtomicF32>,
    pub ext_mix_level: Arc<crate::util::AtomicF32>,
    pub bus_mix: Arc<Mutex<Vec<f32>>>,
}

pub struct RunnelApp {
    pub p: Project,
    pub sh: Arc<Shared>,
    pub transport: Arc<Transport>,
    wiring: Option<Wiring>,
    pub(crate) undo: Vec<Project>,
    pub(crate) redo: Vec<Project>,
    gest: bool,
    pub view: View,
    pub cur: Cursor,
    pub top_row: usize,
    /// The anchor of a block selection, and whether moving the cursor is stretching it.
    pub anchor: Option<(usize, usize)>,
    pub stretching: bool,
    pub rec: bool,
    pub shift: bool,
    shift_touch: bool,
    /// The last note entered on each track: what + puts on an empty note field.
    pub last_note: [u8; TRACKS],
    /// The field a run of knob turns is editing, so the run is one undo step.
    edit_key: Option<(usize, usize, usize, usize)>,
    /// The copied block.
    pub clip: Option<edit::Clip>,
    /// The SOUND view's cursor: the instrument slot and the field of it.
    pub snd: (usize, usize),
    /// The SONG view's cursor (an order entry), the MIX view's (a track, then space, then master) and the FILE view's.
    pub ord: usize,
    /// Which screen the panel is drawn for: ROVE (800x480, touch) or SNAP (320x240, keys only; never run on the device).
    pub layout: Layout,
    /// What the SNAP layout remembers (see `snap.rs`).
    pub snap: snap::SnapState,
    pub mix_sel: usize,
    pub file_sel: usize,
    drag: Option<Id>,
    pub slot: usize,
    pub slot_names: [Option<String>; files::SLOTS],
    dir: PathBuf,
    pub export_dir: PathBuf,
    export_job: Arc<Mutex<Option<Result<files::Exported, String>>>>,
    exporting: bool,
    pub last_export: String,
    pub status: String,
    status_age: u32,
    pub widgets: Vec<Wid>,
    down: bool,
    prev_pads: [bool; 16],
    prev_midi: [bool; 128],
    dirty: bool,
    since_save: u32,
    frames: u32,
}

impl RunnelApp {
    pub fn new(clock: Arc<Clock>, modbus: Arc<ModBus>, audio_bus: Arc<AudioBus>, mixer_bus: Arc<MixerBus>) -> RunnelApp {
        let sh = Arc::new(Shared::new());
        let (mix_level, ext_mix_level) = mixer_bus.register(NAME, &modbus);
        let bus_mix = audio_bus.register(NAME);
        bus_mix.lock().unwrap().reserve(16_384);
        let transport = Arc::new(Transport::new(clock));
        let wiring = Wiring { sh: Arc::clone(&sh), clock: Arc::clone(&transport), mix_level, ext_mix_level, bus_mix };
        // A fresh project is never empty: the first starter, already a song, so one tap on PLAY is music.
        let mut p = Project::default();
        apply_starter(&mut p, 0);
        let mut app = RunnelApp {
            p,
            sh,
            transport,
            wiring: Some(wiring),
            undo: Vec::new(),
            redo: Vec::new(),
            gest: false,
            view: View::Pattern,
            cur: Cursor::default(),
            top_row: 0,
            anchor: None,
            stretching: false,
            rec: false,
            shift: false,
            shift_touch: false,
            last_note: [60; TRACKS],
            edit_key: None,
            clip: None,
            snd: (0, 0),
            ord: 0,
            layout: ROVE,
            snap: snap::SnapState::default(),
            mix_sel: 0,
            file_sel: 0,
            drag: None,
            slot: 1,
            slot_names: Default::default(),
            dir: files::dir_for(&crate::util::instance::save_key(ID)),
            export_dir: export_dir(),
            export_job: Arc::new(Mutex::new(None)),
            exporting: false,
            last_export: String::new(),
            status: String::new(),
            status_age: 0,
            widgets: Vec::new(),
            down: false,
            prev_pads: [false; 16],
            prev_midi: [false; 128],
            dirty: false,
            since_save: 0,
            frames: 0,
        };
        app.sync();
        app.transport.set_bpm(app.p.bpm);
        for t in 0..TRACKS {
            app.last_note[t] = key_note(app.p.root, app.p.scale, app.p.octave, 0);
        }
        app
    }

    // ------------------------------------------------------------------ state

    /// Opens the project this copy of the app was last using (its AUTO slot), if there is one.
    pub fn restore_auto(&mut self) {
        if let Ok(p) = files::load_from(&self.dir, 0) {
            self.p = p;
            self.after_swap();
            self.dirty = false;
        }
        self.refresh_slots();
    }

    pub fn say(&mut self, s: impl Into<String>) {
        self.status = s.into();
        self.status_age = 0;
    }

    /// Publishes the project to the audio thread.
    pub fn sync(&mut self) {
        self.sh.publish(&self.p);
    }

    fn mark(&mut self) {
        self.dirty = true;
    }

    /// One undo step per gesture: the first edit of a gesture keeps the project as it was.
    pub(crate) fn edit(&mut self, f: impl FnOnce(&mut Project)) {
        if !self.gest {
            self.undo.push(self.p.clone());
            if self.undo.len() > MAX_UNDO {
                self.undo.remove(0);
            }
            self.redo.clear();
            self.gest = true;
        }
        f(&mut self.p);
        self.sync();
        self.mark();
    }

    /// A new gesture starts: the next edit makes a new undo step.
    pub(crate) fn gesture(&mut self) {
        self.gest = false;
    }

    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo.pop() else { return false };
        self.redo.push(std::mem::replace(&mut self.p, prev));
        self.after_swap();
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else { return false };
        self.undo.push(std::mem::replace(&mut self.p, next));
        self.after_swap();
        true
    }

    fn after_swap(&mut self) {
        self.p.sanitise();
        self.edit_key = None;
        self.ord = self.ord.min(self.p.order.len().saturating_sub(1));
        self.cur.row = self.cur.row.min(self.p.cur_len() - 1);
        self.follow();
        self.transport.set_bpm(self.p.bpm);
        self.sync();
        self.mark();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// The selected block, if there is one: from the anchor to the cursor.
    pub fn selection(&self) -> Option<Block> {
        let a = self.anchor?;
        if self.cur.head.is_some() {
            return None;
        }
        Some(Block::between(a, (self.cur.row, self.cur.track)))
    }

    // ------------------------------------------------------------------ cursor

    /// Moves the cursor one field left or right; past the last field it goes to the next track.
    pub fn move_field(&mut self, d: i32) {
        self.edit_key = None;
        if let Some(h) = self.cur.head {
            self.cur.head = Some((h as i32 + d).rem_euclid(HEAD_COUNT as i32) as usize);
            return;
        }
        let g = (self.cur.track * FIELDS + self.cur.field) as i32;
        let n = (TRACKS * FIELDS) as i32;
        let g = (g + d).rem_euclid(n) as usize;
        self.cur.track = g / FIELDS;
        self.cur.field = g % FIELDS;
    }

    /// Moves the cursor a whole track left or right (SHIFT with left and right), keeping the field.
    pub fn move_track(&mut self, d: i32) {
        self.edit_key = None;
        if self.cur.head.is_none() {
            self.cur.track = (self.cur.track as i32 + d).rem_euclid(TRACKS as i32) as usize;
        }
    }

    /// Moves the cursor up or down `d` rows. Up from the first row steps into the strip, down from the strip returns.
    pub fn move_row(&mut self, d: i32) {
        self.edit_key = None;
        let len = self.p.cur_len() as i32;
        if self.cur.head.is_some() {
            if d > 0 {
                self.cur.head = None;
                self.cur.row = 0;
            }
        } else if d < 0 && self.cur.row == 0 {
            self.cur.head = Some(0);
        } else {
            self.cur.row = (self.cur.row as i32 + d).clamp(0, len - 1) as usize;
        }
        self.follow();
    }

    /// Scrolls the grid so the cursor row is on screen.
    pub fn follow(&mut self) {
        let len = self.p.cur_len();
        if self.cur.row >= len {
            self.cur.row = len - 1;
        }
        if self.cur.row < self.top_row {
            self.top_row = self.cur.row;
        }
        if self.cur.row >= self.top_row + ROWS_SHOWN {
            self.top_row = self.cur.row + 1 - ROWS_SHOWN;
        }
        self.top_row = self.top_row.min(len.saturating_sub(ROWS_SHOWN));
    }

    // ------------------------------------------------------------------ editing

    /// The instrument slot in force at a row of a track: the last slot set at or above it, or 1.
    pub fn slot_at(&self, pat: usize, row: usize, track: usize) -> u8 {
        for r in (0..=row.min(MAX_ROWS - 1)).rev() {
            let s = self.p.step(pat, r, track);
            if s.inst > 0 {
                return s.inst;
            }
        }
        1
    }

    /// The note pad `i` plays: the notes of the key from the root in the pad octave, or every semitone.
    pub fn pad_note(&self, i: usize) -> u8 {
        // Bottom-left is the lowest note and top-right the highest (`pad_order`).
        let i = crate::pad_order::rank(i);
        if self.p.pads_in_key {
            key_note(self.p.root, self.p.scale, self.p.octave, i as i32)
        } else {
            (self.p.octave as usize * 12 + i).clamp(1, 127) as u8
        }
    }

    /// Changes the value under the cursor by `d` steps (a bigger step with `coarse`): the work of - and +.
    pub fn change(&mut self, d: i32, coarse: bool) {
        match self.view {
            View::Sound => self.change_sound(d, coarse),
            View::Song => self.change_song(d, coarse),
            View::Mix => self.change_mix(d, coarse),
            View::File => {
                if d > 0 {
                    self.file_do();
                }
            }
            View::Pattern => self.change_pattern(d, coarse),
        }
    }

    /// The instrument slot a pad plays: the one being edited in SOUND, else the one in force at the cursor.
    pub fn cur_slot(&self) -> u8 {
        if self.view == View::Sound { self.snd.0 as u8 + 1 } else { self.slot_at(self.p.pat as usize, self.cur.row, self.cur.track) }
    }

    fn change_pattern(&mut self, d: i32, coarse: bool) {
        if d == 0 {
            return;
        }
        if let Some(h) = self.cur.head {
            self.change_head(h, d, coarse);
            return;
        }
        if self.cur.field == F_NOTE && self.selection().is_some() {
            self.transpose(d * if coarse { 12 } else { 1 });
            return;
        }
        let Cursor { row, track: t, field: f, .. } = self.cur;
        let pat = self.p.pat as usize;
        let key = (pat, row, t, f);
        if self.edit_key != Some(key) {
            self.gesture();
            self.edit_key = Some(key);
        }
        let s = self.p.step(pat, row, t);
        let last = self.last_note[t].clamp(1, 127);
        let mut new = s;
        let mut heard = None;
        match f {
            F_NOTE => {
                new.note = match (s.note, d > 0) {
                    (0, true) => last,
                    (0, false) => 0,
                    (NOTE_OFF, false) => last,
                    (NOTE_OFF, true) => NOTE_OFF,
                    (n, _) => {
                        let v = n as i32 + d * if coarse { 12 } else { 1 };
                        if v < 1 { 0 } else { v.min(127) as u8 }
                    }
                };
                if new.note >= 1 && new.note < NOTE_OFF {
                    self.last_note[t] = new.note;
                    heard = Some(new.note);
                }
            }
            F_INST => new.inst = (s.inst as i32 + d * if coarse { 4 } else { 1 }).clamp(0, SLOTS as i32) as u8,
            F_VOL => new.vol = (s.vol as i32 + d * if coarse { 8 } else { 1 }).clamp(0, VOL_MAX as i32) as u8,
            F_CMD => {
                let c = (s.fx as i32 + d.signum()).rem_euclid(FX_COUNT as i32) as u8;
                new.fx = c;
                new.param = FX_DEFAULT[c as usize];
            }
            _ => {
                if s.fx != FX_NONE {
                    new.param = (s.param as i32 + d * if coarse { 16 } else { 1 }).clamp(0, 255) as u8;
                }
            }
        }
        if new != s {
            self.edit(|p| *p.step_mut(pat, row, t) = new);
        }
        if let Some(n) = heard {
            let slot = if new.inst > 0 { new.inst } else { self.slot_at(pat, row, t) };
            self.sh.hit(t, slot, n, 100);
        }
    }

    /// `-` and `+` on a field of the strip above the grid.
    fn change_head(&mut self, h: usize, d: i32, coarse: bool) {
        self.gesture();
        self.edit_key = None;
        let pat = self.p.pat as usize;
        match h {
            0 => {
                self.edit(|p| p.pat = (p.pat as i32 + d.signum()).rem_euclid(PATTERNS as i32) as u8);
                self.cur.row = self.cur.row.min(self.p.cur_len() - 1);
                self.follow();
            }
            1 => {
                let i = LENGTHS.iter().position(|l| *l as usize == self.p.cur_len()).unwrap_or(1) as i32;
                let n = (i + d.signum()).clamp(0, LENGTHS.len() as i32 - 1) as usize;
                self.edit(|p| p.pattern_mut(pat).len = LENGTHS[n]);
                self.cur.row = self.cur.row.min(self.p.cur_len() - 1);
                self.follow();
            }
            2 => self.set_tempo(self.p.bpm + d as f32 * if coarse { 10.0 } else { 1.0 }),
            3 => self.edit(|p| p.swing = ((p.swing * 50.0).round() / 50.0 + d.signum() as f32 * 0.02).clamp(0.0, 0.4)),
            4 => self.edit(|p| p.edit_step = (p.edit_step as i32 + d.signum()).clamp(0, 8) as u8),
            5 => self.edit(|p| p.octave = (p.octave as i32 + d.signum()).clamp(1, 8) as u8),
            6 => self.edit(|p| p.pads_in_key = !p.pads_in_key),
            _ => self.edit(|p| p.degrees = !p.degrees),
        }
    }

    /// Writes a played note into a step (one undo step for a whole take).
    fn write_step(&mut self, pat: usize, row: usize, t: usize, note: u8, slot: Option<u8>, vol: Option<u8>) {
        self.edit(|p| {
            let s = p.step_mut(pat, row, t);
            s.note = note;
            if let Some(sl) = slot {
                s.inst = sl;
            }
            if let Some(v) = vol {
                s.vol = v;
            }
        });
    }

    /// The step number nearest the wall-clock beat: the quantised row a played note lands on.
    pub fn quantise(beat: f64) -> u64 {
        (beat * 4.0).round().max(0.0) as u64
    }

    /// Writes a played note where the song is at step `abs` (snapped to the row), whatever pattern that is.
    pub fn record_at(&mut self, t: usize, note: u8, slot: Option<u8>, vol: Option<u8>, abs: u64) {
        let loc = locate(&self.sh, abs);
        self.write_step(loc.pat, loc.row, t, note, slot, vol);
    }

    /// With REC armed: while playing, a note is written at the playhead (snapped to the nearest row); while stopped it is
    /// written at the cursor, and the cursor moves down by the edit step.
    fn record(&mut self, t: usize, note: u8, slot: Option<u8>, vol: Option<u8>) {
        if self.running() {
            let beat = self.transport.active().beat_now();
            self.record_at(t, note, slot, vol, Self::quantise(beat));
        } else {
            let (pat, row) = (self.p.pat as usize, self.cur.row);
            self.write_step(pat, row, t, note, slot, vol);
            if self.cur.head.is_none() {
                self.move_row(self.p.edit_step as i32);
            }
        }
    }

    /// Pad `i`: it plays at once and, with REC armed, writes. On a drum instrument the pads are the eight slots (the
    /// upper two rows of pads are the same eight at full volume); on anything else they are notes.
    pub fn pad(&mut self, i: usize) {
        let t = self.cur.track;
        let slot = self.cur_slot();
        if self.p.instrument(t, slot).kind == KIND_DRUM {
            let s = (i % 8) as u8 + 1;
            let accent = i >= 8;
            self.sh.hit(t, s, 60, if accent { 120 } else { 100 });
            if self.rec {
                self.record(t, 60, Some(s), if accent { Some(VOL_MAX) } else { None });
            }
        } else {
            self.play_note(self.pad_note(i), 100);
        }
    }

    /// A pitched note from a pad or a MIDI keyboard, on the cursor's track.
    pub fn play_note(&mut self, n: u8, vel: u8) {
        let t = self.cur.track;
        let slot = self.cur_slot();
        self.last_note[t] = n;
        self.sh.hit(t, slot, n, vel);
        if self.rec {
            self.record(t, n, None, None);
        }
    }

    pub fn clear_cell(&mut self) {
        if self.cur.head.is_some() {
            return;
        }
        let (pat, row, t) = (self.p.pat as usize, self.cur.row, self.cur.track);
        if self.p.step(pat, row, t).is_empty() {
            self.say("THAT CELL IS ALREADY EMPTY");
        } else {
            self.edit(|p| *p.step_mut(pat, row, t) = Step::default());
            self.say("CELL CLEARED. UNDO BRINGS IT BACK");
        }
    }

    pub fn note_off(&mut self) {
        if self.cur.head.is_some() {
            return;
        }
        let (pat, row, t) = (self.p.pat as usize, self.cur.row, self.cur.track);
        self.edit(|p| p.step_mut(pat, row, t).note = NOTE_OFF);
        self.say("NOTE OFF: IT ENDS THE NOTE ABOVE");
    }

    /// Opens an empty row at the cursor in every track; the last row of the pattern falls off.
    pub fn insert_row(&mut self) {
        if self.cur.head.is_some() {
            return;
        }
        let (pat, row) = (self.p.pat as usize, self.cur.row);
        self.edit(|p| {
            let len = p.pattern(pat).len();
            let rows = &mut p.pattern_mut(pat).rows;
            rows[row..len].rotate_right(1);
            rows[row] = [Step::default(); TRACKS];
        });
        self.say("ROW INSERTED");
    }

    /// Removes the cursor's row from every track; the rows below move up.
    pub fn delete_row(&mut self) {
        if self.cur.head.is_some() {
            return;
        }
        let (pat, row) = (self.p.pat as usize, self.cur.row);
        self.edit(|p| {
            let len = p.pattern(pat).len();
            let rows = &mut p.pattern_mut(pat).rows;
            rows[row..len].rotate_left(1);
            rows[len - 1] = [Step::default(); TRACKS];
        });
        self.say("ROW DELETED");
    }

    pub fn toggle_mute(&mut self, t: usize) {
        self.edit(|p| p.mute[t] = !p.mute[t]);
        let m = self.p.mute[t];
        self.say(format!("TRACK {} {}", t + 1, if m { "MUTED" } else { "BACK ON" }));
    }

    pub fn toggle_solo(&mut self, t: usize) {
        self.edit(|p| p.solo[t] = !p.solo[t]);
        let s = self.p.solo[t];
        self.say(format!("TRACK {} {}", t + 1, if s { "SOLO" } else { "OUT OF SOLO" }));
    }

    // ------------------------------------------------------------------ blocks

    /// The selected block, or the one cell under the cursor.
    fn block_or_cell(&self) -> Block {
        self.selection().unwrap_or(Block { r0: self.cur.row, r1: self.cur.row, t0: self.cur.track, t1: self.cur.track })
    }

    pub fn block_toggle(&mut self) {
        if self.anchor.is_some() {
            self.anchor = None;
            self.say("BLOCK OFF");
        } else if self.cur.head.is_none() {
            self.anchor = Some((self.cur.row, self.cur.track));
            self.say("BLOCK: MOVE THE CURSOR TO STRETCH IT, THEN COPY");
        }
    }

    /// Copies the block (or the cell); with `cut` it is cleared as well.
    pub fn copy_block(&mut self, cut: bool) {
        if self.cur.head.is_some() {
            return;
        }
        let (pat, b) = (self.p.pat as usize, self.block_or_cell());
        self.clip = Some(edit::copy(&self.p, pat, b));
        if cut {
            self.edit(|p| edit::clear(p, pat, b));
        }
        self.anchor = None;
        self.say(format!("{} {} ROWS x {} TRACKS", if cut { "CUT" } else { "COPIED" }, b.rows(), b.tracks()));
    }

    /// Pastes the copied block with its corner at the cursor; `merge` keeps what is under the empty cells of the clip.
    pub fn paste_block(&mut self, merge: bool) {
        if self.cur.head.is_some() {
            return;
        }
        let Some(c) = self.clip.clone() else {
            self.say("NOTHING COPIED YET: F2 BLOCK, MOVE, F3 COPY");
            return;
        };
        let (pat, row, t) = (self.p.pat as usize, self.cur.row, self.cur.track);
        self.edit(|p| {
            edit::paste(p, pat, row, t, &c, merge);
        });
        self.anchor = None;
        self.say(if merge { "MIXED IN. UNDO TAKES IT BACK" } else { "PASTED. UNDO TAKES IT BACK" });
    }

    /// Moves the notes of the block (or the cell) by `d` semitones.
    pub fn transpose(&mut self, d: i32) {
        if self.cur.head.is_some() {
            return;
        }
        let (pat, b) = (self.p.pat as usize, self.block_or_cell());
        self.gesture();
        self.edit(|p| edit::transpose(p, pat, b, d));
        self.say(format!("NOTES {}{} SEMITONES", if d > 0 { "+" } else { "" }, d));
    }

    // ------------------------------------------------------------------ the sound view

    pub fn change_sound(&mut self, d: i32, coarse: bool) {
        if d == 0 {
            return;
        }
        let (slot, f) = self.snd;
        let t = self.cur.track;
        let key = (usize::MAX, slot, t, f);
        if self.edit_key != Some(key) {
            self.gesture();
            self.edit_key = Some(key);
        }
        let mut i = self.p.inst[t][slot];
        match f {
            0 => {
                let k = (i.kind as i32 + d.signum()).rem_euclid(KIND_COUNT as i32) as u8;
                i = Instrument::new(k, 0);
            }
            1 => i.patch = (i.patch as i32 + d * if coarse { 4 } else { 1 }).clamp(0, patch_count(i.kind) as i32 - 1) as u8,
            2 => i.vol = (i.vol as i32 + d * if coarse { 8 } else { 1 }).clamp(0, VOL_MAX as i32) as u8,
            _ => i.tune = (i.tune as i32 + d * if coarse { 12 } else { 1 }).clamp(-12, 12) as i8,
        }
        let i = i.clamped();
        if i != self.p.inst[t][slot] {
            self.edit(|p| p.inst[t][slot] = i);
            self.audition();
        }
    }

    /// Plays the slot being edited on the cursor's track.
    pub fn audition(&mut self) {
        let n = key_note(self.p.root, self.p.scale, self.p.octave, 0);
        self.sh.hit(self.cur.track, self.snd.0 as u8 + 1, n, 100);
    }

    pub fn nav_x(&mut self, d: i32) {
        self.edit_key = None;
        match (self.view, self.shift) {
            (View::Mix, _) => {
                self.mix_sel = (self.mix_sel as i32 + d).rem_euclid(TRACKS as i32 + 2) as usize;
                if self.mix_sel < TRACKS {
                    self.cur.track = self.mix_sel;
                }
            }
            (View::File, _) => self.file_sel = (self.file_sel as i32 + d).rem_euclid(FILE_ITEMS as i32) as usize,
            (View::Song, _) => {}
            (View::Sound, true) => self.cur.track = (self.cur.track as i32 + d).rem_euclid(TRACKS as i32) as usize,
            (View::Sound, false) => self.snd.1 = (self.snd.1 as i32 + d).rem_euclid(4) as usize,
            (_, true) => self.move_track(d),
            (_, false) => self.move_field(d),
        }
    }

    pub fn nav_y(&mut self, d: i32) {
        self.edit_key = None;
        match self.view {
            View::Sound => self.snd.0 = (self.snd.0 as i32 + d).rem_euclid(SLOTS as i32) as usize,
            View::Song => self.song_pick((self.ord as i32 + d).clamp(0, self.p.order.len() as i32 - 1) as usize),
            View::Mix => {
                if self.mix_sel < TRACKS {
                    let t = self.mix_sel;
                    self.edit_key = Some((usize::MAX - 1, 0, t, 0));
                    self.edit(|p| p.pan[t] = ((p.pan[t] * 10.0).round() / 10.0 + d as f32 * 0.1).clamp(0.0, 1.0));
                }
            }
            View::File => self.file_sel = (self.file_sel as i32 + d * 4).rem_euclid(FILE_ITEMS as i32) as usize,
            View::Pattern => self.move_row(if self.shift { d * 16 } else { d }),
        }
    }

    // ------------------------------------------------------------------ song

    fn song_top(&self) -> usize {
        self.ord.saturating_sub(3)
    }

    /// Puts the SONG cursor on an order entry and the pattern editor on that entry's pattern.
    pub fn song_pick(&mut self, i: usize) {
        self.edit_key = None;
        self.ord = i.min(self.p.order.len() - 1);
        let pat = self.p.order[self.ord];
        if pat != self.p.pat {
            self.edit(|p| p.pat = pat);
            self.cur.row = self.cur.row.min(self.p.cur_len() - 1);
            self.follow();
        }
    }

    pub fn change_song(&mut self, d: i32, coarse: bool) {
        let i = self.ord.min(self.p.order.len() - 1);
        self.edit_key = None;
        self.gesture();
        let new = (self.p.order[i] as i32 + d * if coarse { 4 } else { 1 }).rem_euclid(PATTERNS as i32) as u8;
        self.edit(|p| {
            p.order[i] = new;
            p.pat = new;
        });
        self.cur.row = self.cur.row.min(self.p.cur_len() - 1);
        self.follow();
    }

    pub fn order_add(&mut self) {
        self.gesture();
        if self.p.order.len() >= MAX_ORDER {
            self.say("THE SONG IS FULL: 64 PATTERNS");
            return;
        }
        let at = (self.ord + 1).min(self.p.order.len());
        let pat = self.p.order[self.ord.min(self.p.order.len() - 1)];
        self.edit(|p| p.order.insert(at, pat));
        self.ord = at;
        self.say("ADDED: - AND + CHOOSE ITS PATTERN");
    }

    pub fn order_del(&mut self) {
        self.gesture();
        if self.p.order.len() <= 1 {
            self.say("A SONG NEEDS AT LEAST ONE PATTERN");
            return;
        }
        let at = self.ord.min(self.p.order.len() - 1);
        self.edit(|p| {
            p.order.remove(at);
        });
        self.ord = at.min(self.p.order.len() - 1);
        self.say("REMOVED FROM THE SONG: THE PATTERN ITSELF IS KEPT");
    }

    pub fn order_move(&mut self, d: i32) {
        self.gesture();
        let at = self.ord.min(self.p.order.len() - 1);
        let to = at as i32 + d;
        if to < 0 || to >= self.p.order.len() as i32 {
            return;
        }
        self.edit(|p| p.order.swap(at, to as usize));
        self.ord = to as usize;
    }

    /// The first pattern that holds nothing and is not in the song, if any.
    fn free_pattern(&self) -> Option<usize> {
        (0..PATTERNS).find(|i| self.p.pattern(*i).is_empty() && !self.p.order.contains(&(*i as u8)))
    }

    /// A new empty pattern, put in the song after the cursor and opened for editing.
    pub fn pat_new(&mut self) {
        self.gesture();
        let Some(n) = self.free_pattern() else {
            self.say("EVERY PATTERN IS IN USE");
            return;
        };
        if self.p.order.len() >= MAX_ORDER {
            self.say("THE SONG IS FULL: 64 PATTERNS");
            return;
        }
        let at = (self.ord + 1).min(self.p.order.len());
        self.edit(|p| {
            p.order.insert(at, n as u8);
            p.pat = n as u8;
        });
        self.ord = at;
        self.say(format!("NEW EMPTY PATTERN {n:02X} ADDED TO THE SONG"));
    }

    /// A copy of the edited pattern in a free slot, put in the song after the cursor.
    pub fn pat_copy(&mut self) {
        self.gesture();
        let Some(n) = self.free_pattern() else {
            self.say("EVERY PATTERN IS IN USE");
            return;
        };
        if self.p.order.len() >= MAX_ORDER {
            self.say("THE SONG IS FULL: 64 PATTERNS");
            return;
        }
        let (at, src) = ((self.ord + 1).min(self.p.order.len()), self.p.pat as usize);
        self.edit(|p| {
            p.patterns[n] = p.patterns[src].clone();
            p.order.insert(at, n as u8);
            p.pat = n as u8;
        });
        self.ord = at;
        self.say(format!("PATTERN {src:02X} COPIED TO {n:02X}, IN THE SONG NEXT"));
    }

    pub fn play_mode(&mut self) {
        self.gesture();
        self.edit(|p| p.song_mode = !p.song_mode);
        let s = self.p.song_mode;
        self.say(if s { "PLAY NOW RUNS THE WHOLE SONG" } else { "PLAY NOW LOOPS THE EDITED PATTERN" });
    }

    // ------------------------------------------------------------------ mix

    pub fn change_mix(&mut self, d: i32, coarse: bool) {
        let step = if coarse { 0.1 } else { 0.02 } * d as f32;
        let sel = self.mix_sel;
        let key = (usize::MAX - 2, 0, sel, 0);
        if self.edit_key != Some(key) {
            self.gesture();
            self.edit_key = Some(key);
        }
        match sel {
            0..=7 => self.edit(|p| p.level[sel] = (p.level[sel] + step).clamp(0.0, 1.0)),
            8 => self.edit(|p| p.space = (p.space + step).clamp(0.0, 1.0)),
            _ => self.edit(|p| p.master = (p.master + step).clamp(0.0, 1.0)),
        }
    }

    /// A finger dragging a fader (vertical for a track, sideways for space and master).
    fn drag_to(&mut self, w: Wid, x: f32, y: f32) {
        let v = match w.id {
            Id::Fader(_) => 1.0 - (y - w.r.1) / w.r.3,
            _ => (x - w.r.0) / w.r.2,
        }
        .clamp(0.0, 1.0);
        let v = (v * 50.0).round() / 50.0;
        match w.id {
            Id::Fader(t) => {
                let t = (t as usize).min(TRACKS - 1);
                self.mix_sel = t;
                self.cur.track = t;
                self.edit(|p| p.level[t] = v);
            }
            Id::SpaceFader => {
                self.mix_sel = 8;
                self.edit(|p| p.space = v);
            }
            _ => {
                self.mix_sel = 9;
                self.edit(|p| p.master = v);
            }
        }
    }

    // ------------------------------------------------------------------ files

    pub fn refresh_slots(&mut self) {
        for i in 0..files::SLOTS {
            self.slot_names[i] = files::slot_name(&self.dir, i + 1);
        }
    }

    /// Does what the FILE view's cursor is on: a starter, a slot to choose, SAVE, LOAD, EXPORT or NEW.
    pub fn file_do(&mut self) {
        self.gesture();
        let s = self.file_sel.min(FILE_ITEMS - 1);
        match s {
            0..=3 => {
                self.edit(|p| apply_starter(p, s));
                self.after_swap();
                self.say(format!("STARTER: {}. PLAY MAKES MUSIC, UNDO GOES BACK", STARTERS[s].name.to_uppercase()));
            }
            4..=8 => {
                self.slot = s - 3;
                self.say(format!("SLOT {} CHOSEN", self.slot));
            }
            9 => match files::save_to(&self.dir, self.slot, &self.p) {
                Ok(()) => {
                    self.refresh_slots();
                    self.say(format!("SAVED TO SLOT {}", self.slot));
                }
                Err(e) => self.say(format!("NOT SAVED: {}", e.to_uppercase())),
            },
            10 => match files::load_from(&self.dir, self.slot) {
                Ok(q) => {
                    self.edit(|p| *p = q);
                    self.after_swap();
                    self.say(format!("LOADED SLOT {}. UNDO GOES BACK", self.slot));
                }
                Err(e) => self.say(e),
            },
            11 => self.start_export(),
            _ => {
                self.edit(|p| apply_starter(p, 3));
                self.after_swap();
                self.say("A NEW EMPTY SONG. UNDO BRINGS THE OLD ONE BACK");
            }
        }
    }

    /// Renders the whole song to a WAV on a worker thread: the audio thread is not touched.
    pub fn start_export(&mut self) {
        if self.exporting {
            self.say("STILL RENDERING THE LAST EXPORT");
            return;
        }
        self.exporting = true;
        let (p, dir, job) = (self.p.clone(), self.export_dir.clone(), Arc::clone(&self.export_job));
        std::thread::spawn(move || {
            let r = files::export_wav(&p, &dir);
            if let Ok(mut j) = job.lock() {
                *j = Some(r);
            }
        });
        self.say("RENDERING THE SONG TO A WAV...");
    }

    /// Checks on the export worker.
    pub fn poll_export(&mut self) {
        if !self.exporting {
            return;
        }
        let done = self.export_job.try_lock().ok().and_then(|mut j| j.take());
        match done {
            Some(Ok(e)) => {
                self.exporting = false;
                let name = e.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                self.last_export = format!("{name}  {:.1} S", e.seconds);
                self.say(format!("EXPORTED {} TO {}", name.to_uppercase(), self.export_dir.display().to_string().to_uppercase()));
            }
            Some(Err(e)) => {
                self.exporting = false;
                self.say(format!("EXPORT FAILED: {}", e.to_uppercase()));
            }
            None => {}
        }
    }

    pub fn toggle_rec(&mut self) {
        self.gesture();
        self.rec = !self.rec;
        if self.rec {
            self.say(if self.running() { "RECORDING: PADS WRITE AT THE PLAYHEAD, SNAPPED TO THE ROW" } else { "REC ARMED: A PAD WRITES A NOTE AT THE CURSOR" });
        } else {
            self.say("REC OFF");
        }
    }

    /// What the sixteen pads do while SHIFT is held, by pad number (row-major). Empty: nothing yet.
    pub const LEGEND: [&'static str; 16] = ["NOTE -1", "NOTE +1", "CUT", "MIX-IN", "UNDO", "REDO", "NOTE OFF", "CLEAR CELL", "NEXT VIEW", "BLOCK", "COPY", "PASTE", "INSERT ROW", "DELETE ROW", "MUTE TRACK", "SOLO TRACK"];

    pub fn legend(&mut self, i: usize) {
        self.gesture();
        let t = self.cur.track;
        if self.view == View::Song {
            match i {
                0 => return self.order_move(-1),
                1 => return self.order_move(1),
                2 => return self.pat_copy(),
                3 => return self.play_mode(),
                9 => return self.order_add(),
                10 => return self.order_del(),
                11 => return self.pat_new(),
                _ => {}
            }
        }
        match i {
            0 => self.transpose(-1),
            1 => self.transpose(1),
            2 => self.copy_block(true),
            3 => self.paste_block(true),
            8 => self.press(Id::Soft(0)),
            9 => self.block_toggle(),
            10 => self.copy_block(false),
            11 => self.paste_block(false),
            4 => {
                if self.undo() {
                    self.say("UNDONE");
                }
            }
            5 => {
                if self.redo() {
                    self.say("DONE AGAIN");
                }
            }
            6 => self.note_off(),
            7 => self.clear_cell(),
            12 => self.insert_row(),
            13 => self.delete_row(),
            14 => self.toggle_mute(t),
            15 => self.toggle_solo(t),
            _ => {}
        }
        self.shift_touch = false;
    }

    // ------------------------------------------------------------------ doing things

    pub fn play_toggle(&mut self) {
        self.transport.toggle();
    }

    pub fn set_tempo(&mut self, bpm: f32) {
        self.p.bpm = bpm.clamp(40.0, 220.0);
        self.transport.set_bpm(self.p.bpm);
        self.mark();
    }

    pub fn set_view(&mut self, v: View) {
        self.view = v;
    }

    pub fn press(&mut self, id: Id) {
        self.gesture();
        match id {
            Id::Play => self.play_toggle(),
            Id::TempoDown => self.set_tempo(self.p.bpm - 1.0),
            Id::TempoUp => self.set_tempo(self.p.bpm + 1.0),
            Id::Tab(v) => self.set_view(v),
            Id::Rec => self.toggle_rec(),
            Id::Undo => {
                if self.undo() {
                    self.say("UNDONE");
                }
            }
            Id::Redo => {
                if self.redo() {
                    self.say("DONE AGAIN");
                }
            }
            Id::Minus => self.change(-1, self.shift),
            Id::Plus => self.change(1, self.shift),
            Id::Shift => {
                self.shift_touch = !self.shift_touch;
                self.shift = self.shift_touch;
            }
            Id::ClearCell => self.clear_cell(),
            Id::NoteOff => self.note_off(),
            Id::RowUp => self.move_row(if self.shift { -16 } else { -1 }),
            Id::RowDown => self.move_row(if self.shift { 16 } else { 1 }),
            Id::Legend(i) => self.legend(i as usize),
            Id::Soft(0) => {
                let v = self.view.step(1);
                self.set_view(v);
            }
            Id::Soft(i) if self.view == View::Song => match i {
                1 => self.order_add(),
                2 => self.order_del(),
                _ => self.pat_new(),
            },
            Id::Soft(1) => self.block_toggle(),
            Id::Soft(2) => self.copy_block(self.shift),
            Id::Soft(3) => self.paste_block(self.shift),
            Id::OrderRow(i) => self.song_pick(self.song_top() + i as usize),
            Id::OrderAdd => self.order_add(),
            Id::OrderDel => self.order_del(),
            Id::OrderUp => self.order_move(-1),
            Id::OrderDown => self.order_move(1),
            Id::PatNew => self.pat_new(),
            Id::PatCopy => self.pat_copy(),
            Id::PlayMode => self.play_mode(),
            Id::Mute(t) => self.toggle_mute(t as usize),
            Id::Solo(t) => self.toggle_solo(t as usize),
            Id::Starter(i) => {
                self.file_sel = i as usize;
                self.file_do();
            }
            Id::Slot(i) => {
                self.file_sel = 4 + i as usize - 1;
                self.file_do();
            }
            Id::Save => {
                self.file_sel = 9;
                self.file_do();
            }
            Id::Load => {
                self.file_sel = 10;
                self.file_do();
            }
            Id::Export => {
                self.file_sel = 11;
                self.file_do();
            }
            Id::New => {
                self.file_sel = 12;
                self.file_do();
            }
            Id::TrackPick(t) => self.cur.track = (t as usize).min(TRACKS - 1),
            Id::SlotRow(s) => self.snd.0 = (s as usize).min(SLOTS - 1),
            Id::SlotField(f) => self.snd.1 = (f as usize).min(3),
            Id::Audition => self.audition(),
            _ => {}
        }
    }

    /// Touch and mouse, in the panel's 784 x 360 units; (-1, -1) is a release.
    pub fn pointer(&mut self, x: f32, y: f32) {
        if self.widgets.is_empty() {
            self.extra();
        }
        if x < 0.0 {
            self.down = false;
            self.drag = None;
            self.gesture();
            return;
        }
        let first = !self.down;
        self.down = true;
        if !first {
            if let Some(id) = self.drag {
                if let Some(w) = self.widgets.iter().find(|w| w.id == id).copied() {
                    self.drag_to(w, x, y);
                }
            }
            return;
        }
        let Some(w) = self.widgets.iter().rev().find(|w| inside(w.r, x, y)).copied() else { return };
        match w.id {
            Id::Grid => self.tap_grid(x, y),
            Id::Head(i) => self.cur.head = Some(i as usize),
            id if id.draggable() => {
                self.drag = Some(id);
                self.drag_to(w, x, y);
            }
            id => self.press(id),
        }
    }

    /// A tap in the grid: the cursor goes to the field under the finger.
    fn tap_grid(&mut self, x: f32, y: f32) {
        self.edit_key = None;
        let len = self.p.cur_len();
        let t = ((x - views::ROW_NUM_W) / views::COL_W).floor().clamp(0.0, TRACKS as f32 - 1.0) as usize;
        let inside_col = (x - views::ROW_NUM_W - t as f32 * views::COL_W).max(0.0);
        let field = [(27.0, 0), (38.0, 1), (57.0, 2), (68.0, 3), (f32::MAX, 4)].iter().find(|(edge, _)| inside_col < *edge).map(|(_, f)| *f).unwrap_or(0);
        self.cur.head = None;
        self.cur.track = t;
        if y >= views::GRID_Y {
            let r = ((y - views::GRID_Y) / views::ROW_H).floor().max(0.0) as usize + self.top_row;
            self.cur.row = r.min(len - 1);
            self.cur.field = field;
        } else {
            self.cur.field = F_NOTE;
        }
        self.follow();
    }

    // ------------------------------------------------------------------ hardware

    fn handle(&mut self, input: &Input) {
        if self.layout.is_snap() {
            // the SNAP has its own keys: the pads, F1 to F4, - and +, SHIFT, HOME, PLAY and REC (snap.rs)
            crate::snap_input::SnapApp::snap_tick(self, &crate::snap_input::Keys::from_input(input));
            self.midi_in(input);
            return;
        }
        self.shift = input.shoulders[0] || self.shift_touch;
        // knob2 also carries the D-pad's left and right: what is left over is the real knob
        let knob2 = input.knob2 - input.nav_x;
        if knob2 != 0 {
            self.set_tempo(self.p.bpm + knob2 as f32 * if self.shift { 10.0 } else { 1.0 });
        }
        if input.nav_x != 0 {
            self.nav_x(input.nav_x.signum());
        }
        // the D-pad's up and down: the controller's steps, or the keyboard's arrows (which the shell also raises for knob1)
        let dy = if input.navigation_steps != 0 { input.navigation_steps.signum() } else if input.knob1 == 0 { input.nav_down as i32 - input.nav_up as i32 } else { 0 };
        if dy != 0 {
            self.nav_y(dy);
        }
        if input.knob1 != 0 {
            self.change(input.knob1.clamp(-8, 8), self.shift);
        }
        if input.knob1_press || input.nav_select {
            self.press(Id::Play);
        }
        if input.knob2_press {
            self.toggle_rec();
        }
        for i in 0..16 {
            if input.grid[i] && !self.prev_pads[i] {
                if self.shift { self.legend(i) } else { self.pad(i) }
            }
        }
        self.prev_pads = input.grid;
        self.midi_in(input);
    }

    /// A MIDI keyboard plays the cursor's track.
    fn midi_in(&mut self, input: &Input) {
        for n in 1..128usize {
            let down = input.midi_keys.0[n] > 0;
            if down && !self.prev_midi[n] {
                self.play_note(n as u8, input.midi_keys.0[n]);
            }
            self.prev_midi[n] = down;
        }
    }

    fn lights(&self) -> [PadColor; 16] {
        [PadColor::Off; 16]
    }
}

impl App for RunnelApp {
    fn instance_params(&self) -> Vec<crate::app::Param> {
        let p = |label: &str, value: String, norm: f32| crate::app::Param { label: label.to_string(), value, norm: Some(norm) };
        vec![
            p("Key", ROOT_NAMES[self.p.root as usize].to_string(), self.p.root as f32 / 11.0),
            p("Scale", SCALES[self.p.scale as usize].0.to_string(), self.p.scale as f32 / 5.0),
            p("Tempo", format!("{:.0} BPM", self.p.bpm), (self.p.bpm - 40.0) / 180.0),
        ]
    }
    fn restore_params(&mut self, saved: &[crate::app::Param]) {
        for s in saved {
            let Some(n) = s.norm.filter(|n| n.is_finite()).map(|n| n.clamp(0.0, 1.0)) else { continue };
            match s.label.as_str() {
                "Key" => self.p.root = (n * 11.0).round() as u8,
                "Scale" => self.p.scale = (n * 5.0).round() as u8,
                "Tempo" => self.set_tempo(40.0 + n * 180.0),
                _ => {}
            }
        }
        self.sync();
    }
    fn play_surface(&self) -> bool {
        true
    }
    fn owns_shoulders(&self) -> bool {
        true
    }
    fn hint(&self) -> String {
        "D-PAD CURSOR \u{B7} TAP - + EDITS \u{B7} L1 SHIFT \u{B7} PADS PLAY".to_string()
    }
    fn needs_background_audio(&self) -> bool {
        self.running() || self.sh.meters[TRACKS].get() > 0.002
    }
    fn on_exit(&mut self) {
        self.down = false;
        self.prev_pads = [false; 16];
        self.prev_midi = [false; 128];
        self.rec = false;
        self.snap.map.reset();
        self.snap.act = false;
        if self.dirty {
            let _ = files::save_to(&self.dir, 0, &self.p);
            self.dirty = false;
        }
    }
    fn grid_led_overlay(&self) -> [PadColor; 16] {
        self.lights()
    }
    fn running(&self) -> Option<bool> {
        Some(self.transport.running())
    }
    fn transport_action(&self) -> Option<&'static str> {
        Some(if self.transport.running() { "STOP" } else { "PLAY" })
    }
    fn toggle_running(&mut self) {
        self.play_toggle();
    }
    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        self.pointer(x, y);
    }
    fn slint_extra(&mut self) -> SlintExtra {
        SlintExtra::Daw(self.extra())
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        let row = |a: &str, b: String| (a.to_string(), b, false);
        vec![
            row("Key", ROOT_NAMES[self.p.root as usize].to_string()),
            row("Scale", SCALES[self.p.scale as usize].0.to_string()),
            row("Tempo", format!("{:.0} BPM", self.p.bpm)),
            row("Swing", format!("{:.0}%", self.p.swing * 100.0)),
            row("Plays", if self.p.song_mode { "Song".into() } else { "Pattern".into() }),
            row("Pattern", format!("{:02X}", self.p.pat)),
            row("Space", format!("{:.0}%", self.p.space * 100.0)),
            row("Volume", format!("{:.0}%", self.p.master * 100.0)),
        ]
    }
    fn slint_row_shapes(&self) -> Vec<RowShape> {
        vec![
            RowShape::choice(self.p.root as usize, 12),
            RowShape::choice(self.p.scale as usize, SCALES.len()),
            RowShape::slider(self.p.bpm, 40.0, 220.0),
            RowShape::Slider((self.p.swing * 2.5).clamp(0.0, 1.0)),
            RowShape::choice(self.p.song_mode as usize, 2),
            RowShape::choice(self.p.pat as usize, PATTERNS),
            RowShape::Slider(self.p.space.clamp(0.0, 1.0)),
            RowShape::Slider(self.p.master.clamp(0.0, 1.0)),
        ]
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        let d = delta.signum();
        self.gesture();
        match index {
            0 => self.edit(|p| p.root = (p.root as i32 + d).rem_euclid(12) as u8),
            1 => self.edit(|p| p.scale = (p.scale as i32 + d).rem_euclid(SCALES.len() as i32) as u8),
            2 => self.set_tempo(self.p.bpm + delta as f32),
            3 => self.edit(|p| p.swing = (p.swing + d as f32 * 0.025).clamp(0.0, 0.4)),
            4 => self.edit(|p| p.song_mode = !p.song_mode),
            5 => {
                self.edit(|p| p.pat = (p.pat as i32 + d).rem_euclid(PATTERNS as i32) as u8);
                self.follow();
            }
            6 => self.edit(|p| p.space = (p.space + d as f32 * 0.05).clamp(0.0, 1.0)),
            7 => self.edit(|p| p.master = (p.master + d as f32 * 0.05).clamp(0.0, 1.0)),
            _ => {}
        }
    }
    fn tick(&mut self, input: &Input) {
        self.frames = self.frames.wrapping_add(1);
        if !self.status.is_empty() {
            self.status_age += 1;
            if self.status_age > 240 {
                self.status.clear();
            }
        }
        self.handle(input);
        self.poll_export();
        // A project that has changed is kept as the AUTO slot every few seconds, so a pulled plug costs seconds.
        if self.dirty {
            self.since_save += 1;
            if self.since_save > 900 {
                self.since_save = 0;
                if files::save_to(&self.dir, 0, &self.p).is_ok() {
                    self.dirty = false;
                }
            }
        }
    }
    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        self.wiring.take().map(|w| Box::new(RunnelProcessor::new(w)) as Box<dyn AudioProcessor>)
    }
    fn draw(&mut self, fb: &mut FrameBuffer) {
        Rectangle::new(Point::new(0, 0), Size::new(WIDTH as u32, HEIGHT as u32)).into_styled(PrimitiveStyle::with_fill(BG)).draw(fb).ok();
        Text::new(NAME, Point::new(16, 30), MonoTextStyle::new(&SPLEEN_16X32, INKC)).draw(fb).ok();
        let ink = MonoTextStyle::new(&SPLEEN_6X12, INKC);
        let dim = MonoTextStyle::new(&SPLEEN_6X12, DIM);
        let lines = [
            format!("{}   Pattern {:02X}   {}", self.view.name(), self.p.pat, self.p.key_name()),
            format!("Tempo {:.0}   {}   {}", self.p.bpm, if self.running() { "playing" } else { "stopped" }, if self.p.song_mode { "song" } else { "pattern" }),
        ];
        for (i, l) in lines.iter().enumerate() {
            Text::new(l, Point::new(16, 60 + i as i32 * 16), ink).draw(fb).ok();
        }
        Text::new(&self.hint(), Point::new(16, 340), dim).draw(fb).ok();
    }
}

pub struct RunnelProcessor {
    w: Wiring,
    eng: Engine,
    l: [f32; MAXB],
    r: [f32; MAXB],
    mono: [f32; MAXB],
}

impl RunnelProcessor {
    pub fn new(w: Wiring) -> RunnelProcessor {
        RunnelProcessor { w, eng: Engine::new(48_000.0), l: [0.0; MAXB], r: [0.0; MAXB], mono: [0.0; MAXB] }
    }
}

impl AudioProcessor for RunnelProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        let ch = channels.max(1);
        let frames = buffer.len() / ch;
        if frames == 0 {
            return;
        }
        let snap = self.w.clock.snap();
        let master = (self.w.mix_level.get() + self.w.ext_mix_level.get()).clamp(0.0, 2.0);
        let mut done = 0;
        while done < frames {
            let n = (frames - done).min(MAXB);
            let sub = Snap { beat: snap.beat_at(done, sample_rate), ..snap };
            self.eng.render(&self.w.sh, &sub, sample_rate, &mut self.l[..n], &mut self.r[..n]);
            for i in 0..n {
                let at = (done + i) * ch;
                if ch == 1 {
                    buffer[at] += (self.l[i] + self.r[i]) * 0.5 * master;
                } else {
                    buffer[at] += self.l[i] * master;
                    buffer[at + 1] += self.r[i] * master;
                }
                self.mono[i] = (self.l[i] + self.r[i]) * 0.5;
            }
            if let Ok(mut b) = self.w.bus_mix.try_lock() {
                if done == 0 {
                    b.clear();
                }
                b.extend_from_slice(&self.mono[..n]);
            }
            done += n;
        }
        self.w.clock.end_block(frames, sample_rate);
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    let mut a = RunnelApp::new(Clock::shared(), ctx.get(), ctx.get(), ctx.get());
    a.restore_auto();
    Box::new(a)
}
