//! ORRERY on the SNAP: what the keys do. The SNAP has no stick and no shoulders, so the soft keys carry the gestures.
//! Nothing here ran on the SNAP: it is drawn and tested in the simulator only.
//!
//! | Key | Does | Presses |
//! |---|---|---|
//! | pad | an empty orrery starts a kick on that groove and plays; otherwise toggles that step of the ring | 1 |
//! | SHIFT + pad | steps that step round: hit, accent, ghost note, hit | 2 |
//! | F1 | next ring | 1 |
//! | F2 | add a ring (the next in the plan) | 1 |
//! | F3 | HOLD: freeze everything that moves by itself (one press, on and off) | 1 |
//! | F4 | next row | 1 |
//! | SHIFT + F1 / F2 / F3 / F4 | lock the ring / drop it / evolve on or off / undo the last edit | 2 |
//! | `-` `+` | change the row | 1 |
//! | SHIFT + `-` `+` | tempo | 2 |
//! | HOME + `-` `+` | volume | 2 |
//! | PLAY | start / stop | 1 |
//! | REC | keep the music in the scene the SCENE row points at | 1 |
//! | SHIFT + REC | new seed for evolve | 2 |
//! | SHIFT + PLAY | silence everything | 2 |

use super::*;
use crate::snap_input::{Action, Keys, Layout, Mapper, SnapApp};

pub const ROVE: Layout = Layout { name: "ROVE", w: 800.0, h: 480.0, tracks_shown: 1, row_h: 48.0, touch: true };
pub const SNAP: Layout = Layout { name: "SNAP", w: 320.0, h: 240.0, tracks_shown: 1, row_h: 20.0, touch: false };

/// The four soft keys, and with SHIFT held.
pub const KEYS: [[&str; 4]; 2] = [["RING", "ADD", "HOLD", "ROW"], ["LOCK", "DROP", "EVOLVE", "UNDO"]];

#[derive(Clone, Copy, Default)]
pub struct SnapState {
    pub map: Mapper,
    pub shift: bool,
}

impl SnapApp for OrreryApp {
    fn snap_tick(&mut self, keys: &Keys) {
        self.snap.shift = keys.shift;
        let out = self.snap.map.feed(keys);
        for a in out.as_slice() {
            self.snap_action(*a);
        }
    }
}

impl OrreryApp {
    pub fn snap_action(&mut self, a: Action) {
        match a {
            Action::Pad { pad, shift } => self.press_pad(pad as usize, shift),
            Action::Soft { key, shift, repeat } => {
                if repeat {
                    return;
                }
                if shift {
                    match key {
                        0 => self.toggle_lock(),
                        1 => self.drop_ring(),
                        2 => self.toggle_evolve(),
                        _ => self.undo(),
                    }
                } else {
                    match key {
                        0 => self.select_ring((self.ring + 1) % RINGS),
                        1 => self.add_ring(),
                        2 => self.toggle_hold(),
                        _ => self.focus = (self.focus + 1) % ROWS.len(),
                    }
                }
            }
            Action::Value { d, shift } => {
                if shift {
                    self.adjust(Row::Tempo, d, false);
                } else {
                    let r = self.row();
                    self.adjust(r, d, false);
                }
            }
            Action::Play => self.toggle_running(),
            Action::Rec => self.capture(),
            Action::Mute => self.silence(),
            Action::Act => self.reseed(),
            Action::NextView => self.select_ring((self.ring + 1) % RINGS),
            Action::PrevView => self.select_ring((self.ring + RINGS - 1) % RINGS),
            Action::OpenDeck => {}
            Action::Volume(d) => self.adjust(Row::Volume, d, false),
        }
    }
}
