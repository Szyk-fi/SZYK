//! Tidepool on the SNAP: what the keys do. The SNAP has no stick, so the current is a set of GUSTS: SHIFT + F1 to F4 blow
//! the pool left, up, down or right, and the push fades away over a second or two. Nothing here ran on the SNAP: it is
//! drawn and tested in the simulator only.
//!
//! | Key | Does |
//! |---|---|
//! | pad | wake a creature there (an awake one answers) |
//! | SHIFT + pad | send that creature to sleep |
//! | F1 | next row |
//! | F2 | call a predator (level 3 and up) |
//! | F3 | the tide chart, on and off |
//! | F4 | calm: everything sleeps |
//! | SHIFT + F1 / F2 / F3 / F4 | gust left / up / down / right |
//! | `-` `+` | change the row |
//! | SHIFT + `-` `+` | tempo |
//! | HOME + `-` `+` | volume |
//! | PLAY | calm |
//! | REC | call a predator |
//! | SHIFT + PLAY | LEVELS or FREE PLAY |
//! | HOME tap | the tide chart, on and off |

use super::*;
use crate::snap_input::{Action, Keys, Layout, Mapper, SnapApp};

pub const ROVE: Layout = Layout { name: "ROVE", w: 800.0, h: 480.0, tracks_shown: 1, row_h: 48.0, touch: true };
pub const SNAP: Layout = Layout { name: "SNAP", w: 320.0, h: 240.0, tracks_shown: 1, row_h: 20.0, touch: false };

/// The names of the four soft keys, and with SHIFT held.
pub const KEYS: [[&str; 4]; 2] = [["ROW", "PREDATOR", "CHART", "CALM"], ["GUST W", "GUST N", "GUST S", "GUST E"]];

/// How much of a gust is left after each tick (about 1.5 seconds to half).
pub const GUST_FADE: f32 = 0.985;

/// What the SNAP layout remembers.
#[derive(Clone, Copy, Default)]
pub struct SnapState {
    pub map: Mapper,
    /// SHIFT is held (the screen shows the second names).
    pub shift: bool,
    /// The push the gusts have given the current (x, y as the stick: up is +y).
    pub gust: [f32; 2],
}

impl SnapApp for TidepoolApp {
    fn snap_tick(&mut self, keys: &Keys) {
        self.snap.shift = keys.shift;
        let out = self.snap.map.feed(keys);
        for a in out.as_slice() {
            self.snap_action(*a);
        }
        // the gusts fade; the current is whatever is left
        for g in self.snap.gust.iter_mut() {
            *g *= GUST_FADE;
            if g.abs() < 0.01 {
                *g = 0.0;
            }
        }
        Shared::set_f(&self.sh.stick[0], self.snap.gust[0]);
        Shared::set_f(&self.sh.stick[1], self.snap.gust[1]);
    }
}

impl TidepoolApp {
    pub fn gust(&mut self, dx: f32, dy: f32) {
        self.snap.gust[0] = (self.snap.gust[0] + dx).clamp(-1.0, 1.0);
        self.snap.gust[1] = (self.snap.gust[1] + dy).clamp(-1.0, 1.0);
    }

    pub fn snap_action(&mut self, a: Action) {
        match a {
            Action::Pad { pad, shift } => {
                if shift {
                    self.sleep_pad(pad as usize);
                } else {
                    self.press_pad(pad as usize);
                }
            }
            Action::Soft { key, shift, repeat } => {
                if shift {
                    match key {
                        0 => self.gust(-1.0, 0.0),
                        1 => self.gust(0.0, 1.0),
                        2 => self.gust(0.0, -1.0),
                        _ => self.gust(1.0, 0.0),
                    }
                } else if !repeat {
                    match key {
                        0 => self.focus = (self.focus + 1) % ROWS.len(),
                        1 => self.summon(),
                        2 => self.chart_open = !self.chart_open,
                        _ => {
                            self.calm();
                            self.say("THE POOL IS CALM");
                        }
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
            Action::Play => {
                self.calm();
                self.say("THE POOL IS CALM");
            }
            Action::Mute => self.adjust(Row::Mode, 1, false),
            Action::Rec => self.summon(),
            Action::Act => self.adjust(Row::Mode, 1, false),
            Action::NextView | Action::PrevView => self.chart_open = !self.chart_open,
            Action::OpenDeck => {}
            Action::Volume(d) => self.adjust(Row::Volume, d, false),
        }
    }
}
