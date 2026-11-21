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

use crate::ui_kit::{clip, elide, text, Face};
use super::*;
use crate::snap_input::{fkey_cell, Action, Keys, Layout, Mapper, SnapApp};

pub const ROVE: Layout = Layout { name: "ROVE", w: 800.0, h: 480.0, tracks_shown: 1, row_h: 48.0, touch: true };
pub const SNAP: Layout = Layout { name: "SNAP", w: 320.0, h: 240.0, tracks_shown: 1, row_h: 20.0, touch: false };
pub const SNAP_W: i32 = 320;
pub const SNAP_H: i32 = 240;
/// The SNAP's timeline: the same as the Rove's, with the lanes' rows closer together.
pub const SNAP_STRIP: Strip = Strip { x: 8, y: 26, w: 304, h: 34, first: 14, row: 4 };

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

    /// The 320 x 240 picture: the Rove's type, colours and shapes at the SNAP's size.
    pub fn paint_snap(&mut self) -> Vec<u8> {
        let mut c = Canvas::new(SNAP_W as usize, SNAP_H as usize);
        c.fill(BG);
        let v = self.view();
        let cur = self.current;
        let light = v.light();
        let x = 8 + text(&mut c, "ENCORE", 8, 16, Face::C14, INK, -1, 4.0) + 12;
        text(&mut c, &format!("{:.0}  \u{b7}  {}", v.bpm, v.key.to_uppercase()), x, 16, Face::R14, DIM, -1, 1.0);
        text(&mut c, if v.running { "PLAYING" } else { "STOPPED" }, SNAP_W - 8, 16, Face::M14, if v.running { INK } else { DIM }, 1, 1.5);
        if self.snap.view % 2 == 0 {
            // the timeline with the KEEP bracket, the four lanes, and a line about the current one
            paint_strip(&mut c, &v, &SNAP_STRIP);
            for l in 0..LANES {
                let mark = match (l == cur, v.in_hands) {
                    (true, true) => Mark::Held,
                    (true, false) => Mark::Current,
                    _ => Mark::None,
                };
                paint_ring(&mut c, 40.0 + l as f32 * 80.0, 112.0, LANE_RGB[l], &v.lanes[l], mark);
            }
            let lv = &v.lanes[cur];
            let w = text(&mut c, &elide(&lv.name.to_uppercase(), Face::C24, 3.0, SNAP_NAME_W), 8, 178, Face::C24, if lv.muted { DIM } else { INK }, -1, 3.0);
            let words = if lv.muted {
                "MUTED".to_string()
            } else if lv.lp.is_empty() {
                "EMPTY".to_string()
            } else {
                format!("{}  \u{b7}  {} NOTE{}{}", bars_words(lv.lp.bars), lv.lp.n, if lv.lp.n == 1 { "" } else { "S" }, if v.full { "  \u{b7}  FULL" } else { "" })
            };
            text(&mut c, &clip(&words, Face::R14, 1.5, SNAP_W - 8 - (8 + w + 14)), 8 + w + 14, 177, Face::R14, DIM, -1, 1.5);
        } else {
            // what each pad does: the lanes, the eight play pads, KEEP
            let cell = |pad: usize| (7 + (pad % 4) as i32 * 78, 24 + (pad / 4) as i32 * 43);
            tile(&mut c, 7, cell(12).1, 306, 39, 9.0, TILE);
            for pad in 0..16 {
                let (r, k) = (pad / 4, pad % 4);
                let (x, y) = cell(pad);
                match r {
                    0 => {
                        let on = k == cur && v.in_hands;
                        tile(&mut c, x, y, 72, 39, 8.0, if on { LANE_RGB[k] } else { TILE });
                        let ink = if on {
                            0x000000
                        } else if v.lanes[k].muted {
                            OFF
                        } else if k == cur {
                            INK
                        } else {
                            SOFT
                        };
                        text(&mut c, &clip(&v.lanes[k].name.to_uppercase(), Face::C14, 1.5, 44), x + 8, y + 29, Face::C14, ink, -1, 1.5);
                        c.circle(x as f32 + 61.0, y as f32 + 11.0, 3.0, if on { 0x000000 } else { LANE_RGB[k] });
                    }
                    3 => {
                        let on = KEEP_BARS[k] == v.bracket;
                        if on {
                            tile(&mut c, x + 3, y + 3, 66, 33, 6.0, INK);
                        }
                        text(&mut c, "KEEP", x + 9, y + 25, Face::R14, if on { 0x000000 } else { DIM }, -1, 0.5);
                        text(&mut c, &KEEP_BARS[k].to_string(), x + 64, y + 28, Face::C24, if on { 0x000000 } else { INK }, 1, 0.0);
                    }
                    _ => {
                        let n = crate::pad_order::rank(pad) - 4;
                        let on = v.pad_down[n];
                        tile(&mut c, x, y, 72, 39, 8.0, if on { light } else { TILE });
                        text(&mut c, &clip(&v.pad_names[n].to_uppercase(), Face::S14, 0.5, 56), x + 8, y + 29, Face::S14, if on { 0x000000 } else { SOFT }, -1, 0.5);
                    }
                }
            }
        }
        // the row `-` and `+` change (or what just happened), then the four keys as plain words
        if v.status.is_empty() {
            let r = self.snap_row();
            let w = text(&mut c, &clip(&self.sheet_label(r).to_uppercase(), Face::R14, 1.5, 150), 8, 210, Face::R14, DIM, -1, 1.5);
            text(&mut c, &clip(&self.value(r).to_uppercase(), Face::M14, 1.0, 290 - w), 8 + w + 10, 210, Face::M14, INK, -1, 1.0);
        } else {
            text(&mut c, &clip(&v.status.to_uppercase(), Face::M14, 1.0, 304), 8, 210, Face::M14, INK, -1, 1.0);
        }
        c.rect(0, 219, SNAP_W, 1, LINE);
        let set = if self.snap.shift { 1 } else { 0 };
        for i in 0..4 {
            let (x, y, w, _) = fkey_cell(i);
            text(&mut c, &clip(KEYS[set][i], Face::M14, 1.0, w as i32 - 4), (x + w / 2.0) as i32, y as i32 + 15, Face::M14, if set == 1 { INK } else { SOFT }, 0, 1.0);
            if i > 0 {
                c.rect(x as i32 - 1, y as i32 + 4, 1, 12, LINE2);
            }
        }
        c.px
    }
}
