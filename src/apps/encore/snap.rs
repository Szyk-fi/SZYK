//! ENCORE on the SNAP (320 x 240, no touch, no depth sensors, no stick): the sixteen pads work exactly as on the Rove
//! (top row the lanes: hold = in your hands, tap = mute; middle rows the eight play pads; bottom row KEEP 1 / 2 / 4 /
//! 8). Nothing here ran on a SNAP: it is drawn and tested in the simulator only.
//!
//! What is missing, plainly: the SNAP has no depth sensors and no stick, so no hand movement can be played or kept
//! there (lines kept on a Rove, or in a saved patch, still replay), there is no pitch bend or echo throw, and there
//! is no touch latch: a lane is in your hands only while its pad is held.
//!
//! | Key | Does | Presses |
//! |---|---|---|
//! | top row pad | hold: that lane is in your hands; tap: mute it | 1 |
//! | middle pads | play the lane (scale notes or drum hits) | 1 |
//! | bottom row pad | KEEP 1 / 2 / 4 / 8 bars of what was just played | 1 |
//! | F1 / SHIFT + F1 | next row / previous row (the row `-` and `+` change) | 1 / 2 |
//! | F2 / SHIFT + F2 | mute the current lane / clear it | 1 / 2 |
//! | F3 / SHIFT + F3 | next lane / next starter band | 1 / 2 |
//! | F4 / SHIFT + F4 | the preset list / next view | 1 / 2 |
//! | `-` `+` | change the row | 1 |
//! | PLAY | start / stop the band | 1 |
//! | REC | undo the last keep | 1 |
//! | SHIFT + PLAY | silence everything | 2 |
//! | HOME tap (SHIFT + HOME) | next (previous) view | 1 (2) |

use super::*;
use crate::apps::pedalboard::canvas::Fnt;
use crate::snap_input::{fkey_cell, Action, Keys, Layout, Mapper, SnapApp};

pub const ROVE: Layout = Layout { name: "ROVE", w: 800.0, h: 480.0, tracks_shown: 1, row_h: 48.0, touch: true };
pub const SNAP: Layout = Layout { name: "SNAP", w: 320.0, h: 240.0, tracks_shown: 1, row_h: 20.0, touch: false };
pub const SNAP_W: i32 = 320;
pub const SNAP_H: i32 = 240;

pub const KEYS: [[&str; 4]; 2] = [["ROW", "MUTE", "LANE", "PRESETS"], ["PREV ROW", "CLEAR", "BAND", "VIEW"]];
pub const VIEWS_SNAP: [&str; 2] = ["RINGS", "PADS"];

#[derive(Clone, Copy, Default)]
pub struct SnapState {
    pub map: Mapper,
    pub shift: bool,
    pub row: usize,
    pub view: usize,
}

impl SnapApp for EncoreApp {
    fn snap_tick(&mut self, keys: &Keys) {
        self.snap.shift = keys.shift;
        self.armed = true;
        self.latched = false;
        let pressure = [crate::app::SIM_PAD_PRESSURE; 16];
        self.pads(&keys.pads, &pressure, false);
        self.run_surface();
        self.publish_keys(&[0; 128]);
        self.publish_hands([0.0; HANDS], [0.0; 2]);
        let out = self.snap.map.feed(keys);
        for a in out.as_slice() {
            self.snap_action(*a);
        }
    }
}

impl EncoreApp {
    /// The rows `-` and `+` change on the SNAP, for the current lane.
    pub fn snap_rows(&self) -> Vec<Row> {
        let l = self.current;
        let p = |k: usize| Row::P(lp(l, k));
        vec![Row::Plays, p(L_VOICE), p(L_PADS), p(L_OCT), p(L_LEVEL), p(L_TONE), p(L_SPACE), p(L_ECHO), p(L_DUCK), Row::P(P_TEMPO), Row::P(P_PULL), Row::P(P_GRID), Row::P(P_BAND), Row::P(P_ROOT), Row::P(P_SCALE), Row::P(P_MASTER)]
    }

    pub fn snap_row(&self) -> Row {
        let rows = self.snap_rows();
        rows[self.snap.row % rows.len()]
    }

    pub fn snap_action(&mut self, a: Action) {
        // the rows follow the current lane
        self.sh.t.set(P_LANE, self.current as i32);
        let rows = self.snap_rows().len();
        match a {
            Action::Pad { .. } => {} // held pads are read in `snap_tick`
            Action::Soft { key, shift, repeat } => {
                if repeat {
                    return;
                }
                match (shift, key) {
                    (false, 0) => self.snap.row = (self.snap.row + 1) % rows,
                    (true, 0) => self.snap.row = (self.snap.row + rows - 1) % rows,
                    (false, 1) => self.toggle_mute(self.current),
                    (true, 1) => self.clear_lane(self.current),
                    (false, 2) => self.current = (self.current + 1) % LANES,
                    (true, 2) => self.adjust(Row::P(P_BAND), 1, false),
                    (false, _) => self.preset_request = true,
                    (true, _) => self.snap.view = (self.snap.view + 1) % 2,
                }
            }
            Action::Value { d, .. } => {
                let r = self.snap_row();
                self.adjust(r, d, false);
            }
            Action::Play => self.toggle_play(),
            Action::Rec => self.undo(),
            Action::Mute => {
                self.transport.stop();
                self.let_go();
                self.sh.panic.fetch_add(1, Relaxed);
                self.say("ALL SOUND STOPPED");
            }
            Action::Act => {}
            Action::NextView => self.snap.view = (self.snap.view + 1) % 2,
            Action::PrevView => self.snap.view = (self.snap.view + 1) % 2,
            Action::OpenDeck => {}
            Action::Volume(_) => {}
        }
    }

    pub fn snap_hint(&self) -> String {
        if !self.status.is_empty() {
            return self.status.clone();
        }
        "TOP PADS LANES, BOTTOM KEEP".to_string()
    }

    /// The 320 x 240 picture.
    pub fn paint_snap(&mut self) -> Vec<u8> {
        let mut c = Canvas::new(SNAP_W as usize, SNAP_H as usize);
        c.fill(BG);
        let v = self.view();
        label(&mut c, &format!("ENCORE {:.0} {}", v.bpm, v.key), 6, 1, Fnt::M, INK, -1);
        label(&mut c, if v.running { "PLAYING" } else { "STOPPED" }, SNAP_W - 6, 1, Fnt::M, if v.running { ACCENT } else { DIM }, 1);
        let cur = self.current;
        if self.snap.view % 2 == 0 {
            // the strip of the last eight bars with the KEEP bracket, then the four lanes
            paint_strip(&mut c, &v, (4, 24, 312, 30));
            for l in 0..LANES {
                let cx = 40.0 + l as f32 * 80.0;
                paint_ring(&mut c, cx, 118.0, 26.0, LANE_RGB[l], &v.lanes[l], false, l == cur);
                let name: String = if v.lanes[l].muted { "MUTE".into() } else { v.lanes[l].name.chars().take(5).collect() };
                label(&mut c, &name, cx as i32, 110, Fnt::M, if v.lanes[l].muted { DIM } else { INK }, 0);
            }
            let lv = &v.lanes[cur];
            let words = if lv.lp.is_empty() { format!("{} EMPTY", lv.name) } else { format!("{} {} BAR{} {} N", lv.name, lv.lp.bars, if lv.lp.bars == 1 { "" } else { "S" }, lv.lp.n) };
            label(&mut c, &crate::snap_input::fit(&words, crate::snap_input::LINE_CHARS), 6, 160, Fnt::M, LANE_RGB[cur], -1);
        } else {
            // what each pad does
            for pad in 0..16 {
                let (r, k) = (pad / 4, pad % 4);
                let (x, y) = (4 + k as i32 * 78, 22 + r as i32 * 44);
                let (name, col, on) = match r {
                    0 => (v.lanes[k].name.chars().take(8).collect::<String>(), LANE_RGB[k], k == cur),
                    3 => (format!("KEEP {}", KEEP_BARS[k]), ACCENT, KEEP_BARS[k] == v.bracket),
                    _ => {
                        let n = crate::pad_order::rank(pad) - 4;
                        (v.pad_names[n].clone(), LANE_RGB[cur], v.pad_down[n])
                    }
                };
                c.rect_a(x, y, 72, 40, col, if on { 0.55 } else { 0.14 });
                c.rect_a(x, y, 72, 2, col, 0.6);
                label(&mut c, &name, x + 36, y + 12, Fnt::M, INK, 0);
            }
        }
        let status = if v.status.is_empty() {
            let r = self.snap_row();
            format!("{}: {}", self.sheet_label(r).to_uppercase(), self.value(r))
        } else {
            v.status.clone()
        };
        label(&mut c, &crate::snap_input::fit(&status, crate::snap_input::LINE_CHARS), 6, 198, Fnt::M, ACCENT, -1);
        let set = if self.snap.shift { 1 } else { 0 };
        for i in 0..4 {
            let (x, y, w, h) = fkey_cell(i);
            c.rrect_a(x as i32 + 1, y as i32, w as i32 - 2, h as i32, 4.0, LANE_RGB[i], 0.22);
            label(&mut c, KEYS[set][i], (x + w / 2.0) as i32, y as i32 + 2, Fnt::M, INK, 0);
        }
        c.px
    }
}
