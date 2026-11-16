//! Weave on the SNAP: what the keys do. The screens are in `snap_views.rs`; the engine, the data and the files are the
//! Rove's, untouched. Nothing here ran on the SNAP: it is drawn and tested in the simulator only.
//!
//! The pads are the sixteen steps. F1 to F4 are named on screen and SHIFT shows the second row of names. `-` and `+`
//! change the row that has the focus; SHIFT with them is the tempo. See docs/WEAVE.md for the whole table.
//!
//! | Key | GRID | SHARE |
//! |---|---|---|
//! | pad | TAP: switch the step. SHAPE: pick the step (switched on). RULES, WIRE: switch the step | type a character 0 to F |
//! | SHIFT + pad | TAP: the track is that many steps long (1 to 16). SHAPE: switch the step. RULES, WIRE: pick the step | type a character G to Z |
//! | F1 / SHIFT + F1 | next layer / undo | save the slot / delete a character |
//! | F2 / SHIFT + F2 | next track / redo | load the slot / clear what was typed |
//! | F3 / SHIFT + F3 | next row / previous row | export a WAV / surprise me |
//! | F4 / SHIFT + F4 | SHARE / mutate | back to the grid / mutate |
//! | `-` `+` | change the row | pick the slot |
//! | SHIFT + `-` `+` | tempo | tempo |
//! | PLAY / SHIFT + PLAY | play and stop / mute the track | the same |
//! | REC / SHIFT + REC | RULES, WIRE: add one. SHIFT: surprise me | load the typed code. SHIFT: surprise me |
//! | HOME tap / SHIFT + HOME | next layer / previous layer | back to the grid |

use super::ui::*;
use super::WeaveApp;
use crate::snap_input::{Action, Keys, Mapper, SnapApp};

/// What the SNAP layout remembers beyond the project.
#[derive(Clone, Copy, Default)]
pub struct SnapState {
    pub map: Mapper,
    /// SHIFT is held (the screen shows the second labels and the pad legend).
    pub shift: bool,
}

impl SnapApp for WeaveApp {
    fn snap_tick(&mut self, keys: &Keys) {
        self.snap.shift = keys.shift;
        let out = self.snap.map.feed(keys);
        for a in out.as_slice() {
            self.snap_action(*a);
        }
    }
}

/// The names of the four soft keys on the GRID, and with SHIFT held.
pub const GRID_KEYS: [[&str; 4]; 2] = [["LAYER", "TRACK", "ROW", "SHARE"], ["UNDO", "REDO", "ROW UP", "MUTATE"]];
/// The names of the four soft keys on SHARE, and with SHIFT held.
pub const SHARE_KEYS: [[&str; 4]; 2] = [["SAVE", "LOAD", "WAV", "BACK"], ["DELETE", "CLEAR", "SURPRISE", "MUTATE"]];

impl WeaveApp {
    pub fn snap_action(&mut self, a: Action) {
        let share = self.view == View::Share;
        match a {
            Action::Pad { pad, shift } => {
                let pad = pad as usize;
                if share {
                    self.type_symbol((pad + if shift { 16 } else { 0 }) as u8);
                } else if shift {
                    match self.layer {
                        Layer::Tap => {
                            // SHIFT + pad N: the track is N steps long
                            self.gesture();
                            let t = self.track;
                            self.edit_len(t, pad + 1);
                        }
                        Layer::Shape => {
                            self.gesture();
                            self.toggle_step(self.page * 16 + pad);
                        }
                        _ => {
                            let s = self.page * 16 + pad;
                            if s < self.tr().len as usize {
                                self.cur = s;
                            }
                        }
                    }
                } else {
                    self.pad_step(pad);
                }
            }
            Action::Soft { key, shift, repeat } => {
                if repeat {
                    return;
                }
                self.gesture();
                match (share, key, shift) {
                    (false, 0, false) => {
                        let l = self.layer.step(1);
                        self.set_layer(l);
                    }
                    (false, 0, true) => self.press(Id::Undo),
                    (false, 1, false) => self.select_track((self.track + 1) % TRACKS),
                    (false, 1, true) => self.press(Id::Redo),
                    (false, 2, false) => self.focus_step(1),
                    (false, 2, true) => self.focus_step(-1),
                    (false, 3, false) => self.view = View::Share,
                    (_, 3, true) => self.mutate(),
                    (true, 0, false) => self.save_slot(),
                    (true, 0, true) => {
                        self.typed.pop();
                    }
                    (true, 1, false) => self.load_slot(),
                    (true, 1, true) => self.typed.clear(),
                    (true, 2, false) => self.start_export(),
                    (true, 2, true) => self.surprise(),
                    (true, 3, false) => self.view = View::Grid,
                    _ => {}
                }
            }
            Action::Value { d, shift } => {
                self.gesture();
                if shift {
                    self.adjust(F::Tempo, d, false);
                } else if share {
                    self.slot = (self.slot as i32 + d).clamp(1, super::SLOTS as i32) as usize;
                } else {
                    let f = self.focused();
                    self.adjust(f, d, false);
                }
            }
            Action::Play => self.press(Id::Play),
            Action::Mute => {
                self.gesture();
                self.toggle_mute(self.track);
            }
            Action::Rec => {
                self.gesture();
                if share {
                    self.load_code();
                } else {
                    match self.layer {
                        Layer::Rules => self.add_rule(),
                        Layer::Wire => self.add_wire(),
                        _ => self.say("RULES AND WIRES ADD WITH REC"),
                    }
                }
            }
            Action::Act => {
                self.gesture();
                self.surprise();
            }
            Action::NextView => {
                if share {
                    self.view = View::Grid;
                } else {
                    let l = self.layer.step(1);
                    self.set_layer(l);
                }
            }
            Action::PrevView => {
                if share {
                    self.view = View::Grid;
                } else {
                    let l = self.layer.step(-1);
                    self.set_layer(l);
                }
            }
            Action::OpenDeck | Action::Volume(_) => {}
        }
    }

    /// Sets a track's length to `n` steps (1 to 32).
    pub fn edit_len(&mut self, t: usize, n: usize) {
        let n = n.clamp(1, super::MAXLEN) as u8;
        self.edit(|p| p.tracks[t].len = n);
        self.select_track(t);
        self.say(format!("{} IS {} STEPS LONG", TRACK_NAMES[t], n));
    }
}

use super::model::{TRACKS, TRACK_NAMES};
