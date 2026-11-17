//! Anemone on the SNAP: what the keys do. The SNAP has no touch, stick or D-pad, so the pads pick the shape and the
//! trigger dots, the soft keys walk the rows and pages, and `-` `+` change the picked row.
//! Nothing here ran on the SNAP: it is drawn and tested in the simulator only.
//!
//! | Key | Does |
//! |---|---|
//! | pads 1 to 8 (top two rows) | pick that shape; pick the shape already picked and it starts or stops |
//! | pads 9 to 16 (bottom two rows) | switch trigger dot 1 to 8 of the picked shape on or off (a dot past the count is added) |
//! | SHIFT + pad 1 to 8 | randomize that shape |
//! | SHIFT + pad 9 to 16 | step that trigger dot's octave (-2 to +2, then round) |
//! | F1 / F2 / F3 / F4 | next row / next page / RUN or STOP the picked shape / ring the temple bell |
//! | SHIFT + F1 / F2 / F3 / F4 | next shape / next pattern / STOP ALL (and end the bell) / restart the orbit |
//! | `-` `+` | change the picked row |
//! | SHIFT + `-` `+` | tempo |
//! | HOME + `-` `+` | volume |
//! | PLAY / REC | RUN or STOP the picked shape / randomize it |
//! | SHIFT + PLAY / SHIFT + REC | STOP ALL / restart the orbit |
//! | HOME tap / SHIFT + HOME | next / previous page |

use super::*;
use crate::snap_input::{Action, Keys, Layout, Mapper, SnapApp};

pub const ROVE: Layout = Layout { name: "ROVE", w: 800.0, h: 480.0, tracks_shown: 1, row_h: 48.0, touch: true };
pub const SNAP: Layout = Layout { name: "SNAP", w: 320.0, h: 240.0, tracks_shown: 1, row_h: 20.0, touch: false };

/// The names of the four soft keys, and with SHIFT held.
pub const KEYS: [[&str; 4]; 2] = [["ROW", "PAGE", "RUN", "BELL"], ["SHAPE", "PATTERN", "STOP ALL", "RESTART"]];

/// What the SNAP layout remembers.
#[derive(Clone, Copy, Default)]
pub struct SnapState {
    pub map: Mapper,
    /// SHIFT is held (the screen shows the second names).
    pub shift: bool,
}

impl SnapApp for BloomApp {
    fn snap_tick(&mut self, keys: &Keys) {
        if !keys.is_idle() {
            self.greet();
        }
        self.snap.shift = keys.shift;
        let out = self.snap.map.feed(keys);
        for a in out.as_slice() {
            self.snap_action(*a);
        }
    }
}

impl BloomApp {
    fn snap_pad(&mut self, pad: usize, shift: bool) {
        if pad < NUM_SHAPES {
            if shift {
                self.randomize(pad);
                self.say(format!("SHAPE {} RANDOMIZED", pad + 1));
            } else if pad == self.focus_shape() {
                self.toggle_running();
            } else {
                self.set_focus_shape(pad);
            }
            return;
        }
        let (s, o) = (self.focus_shape(), pad - NUM_SHAPES);
        let sp = &self.params.shapes[s];
        if shift {
            let cur = sp.outer_octave[o].load(Ordering::Relaxed);
            sp.outer_octave[o].store(if cur >= MAX_OUTER_OCTAVE { MIN_OUTER_OCTAVE } else { cur + 1 }, Ordering::Relaxed);
        } else if o >= sp.outer.load(Ordering::Relaxed) {
            // a trigger dot past the count: grow the ring to it, and switch it on
            sp.outer.store(o + 1, Ordering::Relaxed);
            sp.outer_active[o].store(true, Ordering::Relaxed);
            self.reset_dot_phases(s);
        } else {
            let on = sp.outer_active[o].load(Ordering::Relaxed);
            sp.outer_active[o].store(!on, Ordering::Relaxed);
        }
    }

    pub fn snap_action(&mut self, a: Action) {
        match a {
            Action::Pad { pad, shift } => self.snap_pad((pad as usize).min(15), shift),
            Action::Soft { key, shift, repeat } => {
                if repeat {
                    return;
                }
                let s = self.focus_shape();
                match (shift, key) {
                    (false, 0) => self.face_next_row(),
                    (false, 1) => self.face_turn_page(1),
                    (false, 2) => self.toggle_running(),
                    (false, _) => self.ring_bell(),
                    (true, 0) => self.set_focus_shape((s + 1) % NUM_SHAPES),
                    (true, 1) => self.edit(Selection::Pattern(s), 1),
                    (true, 2) => self.hush(),
                    (true, _) => self.reset(Selection::Retrigger(s)),
                }
            }
            Action::Value { d, shift } => {
                if shift {
                    self.face_step(FaceRow::Sel(Selection::MasterBpm), d);
                } else {
                    let r = self.face_row();
                    self.face_step(r, d);
                }
            }
            Action::Play => self.toggle_running(),
            Action::Rec => {
                let s = self.focus_shape();
                self.randomize(s);
            }
            Action::Mute => self.hush(),
            Action::Act => {
                let s = self.focus_shape();
                self.reset(Selection::Retrigger(s));
            }
            Action::NextView => self.face_turn_page(1),
            Action::PrevView => self.face_turn_page(-1),
            Action::OpenDeck => {}
            Action::Volume(d) => {
                let v = (self.params.mix_level.get() + 0.05 * d.signum() as f32).clamp(0.0, 1.5);
                self.params.mix_level.set(v);
            }
        }
    }
}
