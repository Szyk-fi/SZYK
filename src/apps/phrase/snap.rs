//! PHRASE on the SNAP: what the keys do. The SNAP has 16 pads, `-` and `+`, four soft keys, HOME, SHIFT, PLAY and REC, no touch and
//! no stick, so the soft keys and the pads carry what the Rove does by touch. The picture is the pattern as one compact piano roll
//! (all lanes, the whole loop), the lane and the row in focus, and the soft-key labels. Nothing here ran on the SNAP: it is drawn and
//! tested in the simulator only.
//!
//! | Key | Does | Presses |
//! |---|---|---|
//! | pads 1 to 4 (top row) | pick lane LEAD, BASS, CHORDS, DRUMS | 1 |
//! | SHIFT + pads 1 to 4 | lock or free that lane | 2 |
//! | pads 5 to 8 | length 1 NOTE, 1 BAR, 4 BARS, 16 BARS (and makes a new pattern) | 1 |
//! | SHIFT + pads 5 to 8 | length 1 BEAT, 2 BARS, 8 BARS, 12 BARS | 2 |
//! | pads 9 to 12 | style AMBIENT, HOUSE, TECHNO, DNB (and makes a new pattern) | 1 |
//! | SHIFT + pads 9 to 12 | style HIPHOP, TRAP, FUNK, DUB | 2 |
//! | pads 13 to 16 | mutate, reroll this lane, reverse, rotate right | 1 |
//! | F1 / F2 / F3 / F4 | generate / undo / A and B / next row | 1 |
//! | SHIFT + F1 / F2 / F3 / F4 | redo / freeze the bar / morph A to B / save the MIDI file | 2 |
//! | `-` `+` | change the row | 1 |
//! | SHIFT + `-` `+` | tempo | 2 |
//! | HOME + `-` `+` | the level of the picked lane | 2 |
//! | PLAY, SHIFT + PLAY | start or stop, silence | 1, 2 |
//! | REC | save the MIDI file | 1 |
//! | SHIFT + REC | a new seed and a new pattern | 2 |
//! | HOME (tap) | next lane | 1 |

use super::*;
use crate::ui_kit::snap_keys;
use crate::snap_input::{Action, Keys, Layout, Mapper, SnapApp};

pub const ROVE: Layout = Layout { name: "ROVE", w: 800.0, h: 480.0, tracks_shown: 1, row_h: 48.0, touch: true };
pub const SNAP: Layout = Layout { name: "SNAP", w: 320.0, h: 240.0, tracks_shown: 1, row_h: 20.0, touch: false };
pub const SNAP_W: i32 = 320;
pub const SNAP_H: i32 = 240;

/// The four soft keys, and with SHIFT held.
pub const KEYS: [[&str; 4]; 2] = [["GENERATE", "UNDO", "A / B", "ROW"], ["REDO", "FREEZE", "MORPH", "MIDI"]];
/// How many of the sheet's rows the ROW key walks (the settings and Plays, not the actions).
pub const WALK_ROWS: usize = 48;
const LENS: [[i32; 4]; 2] = [[0, 3, 6, 10], [1, 4, 8, 9]];
const STYLES_PAD: [[i32; 4]; 2] = [[0, 1, 2, 3], [4, 5, 6, 7]];

#[derive(Clone, Copy, Default)]
pub struct SnapState {
    pub map: Mapper,
    pub shift: bool,
}

impl SnapApp for PhraseApp {
    fn snap_tick(&mut self, keys: &Keys) {
        self.snap.shift = keys.shift;
        let out = self.snap.map.feed(keys);
        for a in out.as_slice() {
            self.snap_action(*a);
        }
    }
}

impl PhraseApp {
    pub fn snap_action(&mut self, a: Action) {
        match a {
            Action::Pad { pad, shift } => {
                let p = pad as usize;
                let s = shift as usize;
                match p {
                    0..=3 => {
                        if shift {
                            self.sh.t.set(P_LANE, p as i32);
                            self.act(Act::Lock);
                        } else {
                            self.sh.t.set(P_LANE, p as i32);
                            self.say(LANE_NAMES[p]);
                        }
                    }
                    4..=7 => {
                        self.sh.t.set(P_LEN, LENS[s][p - 4]);
                        self.generate(false, true);
                        self.say(LEN_NAMES[LENS[s][p - 4] as usize]);
                    }
                    8..=11 => {
                        let st = STYLES_PAD[s][p - 8];
                        self.sh.t.set(P_STYLE, st);
                        for (k, v) in style_values(st as usize) {
                            self.sh.t.set(k, v);
                        }
                        self.generate(true, true);
                        self.say(STYLES[st as usize]);
                    }
                    12 => self.act(Act::Mutate),
                    13 => self.act(Act::Reroll),
                    14 => self.act(Act::Reverse),
                    _ => self.act(Act::RotR),
                }
            }
            Action::Soft { key, shift, repeat } => {
                if repeat && key != 3 {
                    return;
                }
                if shift {
                    match key {
                        0 => self.redo(),
                        1 => self.act(Act::Freeze),
                        2 => self.act(Act::Morph),
                        _ => self.export(),
                    }
                } else {
                    match key {
                        0 => self.act(Act::Generate),
                        1 => self.undo(),
                        2 => self.toggle_ab(),
                        _ => self.focus = (self.focus + 1) % WALK_ROWS,
                    }
                }
            }
            Action::Value { d, shift } => {
                if shift {
                    self.adjust(Row::P(P_BPM), d, false);
                } else {
                    let r = ROWS[self.focus.min(WALK_ROWS - 1)];
                    self.adjust(r, d, false);
                }
            }
            Action::Play => self.toggle_play(),
            Action::Rec => self.export(),
            Action::Mute => self.silence(),
            Action::Act => self.act(Act::Generate),
            Action::NextView => {
                let l = (self.lane() + 1) % 4;
                self.sh.t.set(P_LANE, l as i32);
            }
            Action::PrevView => {
                let l = (self.lane() + 3) % 4;
                self.sh.t.set(P_LANE, l as i32);
            }
            Action::OpenDeck => {}
            Action::Volume(d) => {
                let l = self.lane();
                self.adjust(Row::P(P_LV0 + l), d, false);
            }
        }
    }

    pub fn snap_hint(&self) -> String {
        if !self.status.is_empty() {
            return self.status.clone();
        }
        if self.is_empty() {
            "PRESS F1 TO MAKE ONE".to_string()
        } else if self.dirty {
            "CHANGED: F1 MAKES IT".to_string()
        } else {
            "PADS 1-4 PICK THE LANE".to_string()
        }
    }

    /// The 320 x 240 picture: the Rove's type, colours and shapes at the SNAP's size.
    pub fn paint_snap(&self) -> Vec<u8> {
        let mut c = Canvas::new(SNAP_W as usize, SNAP_H as usize);
        c.fill(BG);
        let p = &self.pat;
        let len = p.len.max(1) as f32;
        let running = self.transport.running();
        // the top line: the wordmark, the style and the length, the transport
        let x = 8 + text(&mut c, "PHRASE", 8, 16, Face::C14, INK, -1, 4.0) + 12;
        let tw = text(&mut c, if running { "PLAYING" } else { "STOPPED" }, SNAP_W - 8, 16, Face::M14, if running { INK } else { DIM }, 1, 1.5);
        let title = format!("{}  \u{b7}  {}", STYLES[self.sh.get(P_STYLE) as usize % 12], LEN_NAMES[self.sh.get(P_LEN) as usize % 11]);
        text(&mut c, &clip(&title, Face::R14, 1.0, SNAP_W - 20 - tw - x), x, 16, Face::R14, DIM, -1, 1.0);
        // the whole loop as a roll on a hairline, a tick at every bar
        let (rx, ry, rw, rh) = (8, 26, 304, 118);
        c.rect(rx, ry + rh, rw, 1, LINE2);
        let nb = (len / p.bar.max(1) as f32).ceil() as i32;
        for k in 0..=nb.min(16) {
            let x = rx as f32 + (k as f32 * p.bar as f32 / len).min(1.0) * (rw - 1) as f32;
            c.rect(x as i32, ry + rh - 4, 1, 4, TICK);
            if k > 0 && k < nb {
                c.rect(x as i32, ry, 1, rh - 4, LINE);
            }
        }
        let (lo, hi) = views::pitch_range(p);
        let lane_on = [self.sh.get(P_ON0) != 0, self.sh.get(P_ON1) != 0, self.sh.get(P_ON2) != 0, self.sh.get(P_ON3) != 0];
        let drum_h = 20;
        for n in &p.notes {
            if !lane_on[(n.lane & 3) as usize] {
                continue;
            }
            let x = rx as f32 + n.t as f32 / len * rw as f32;
            let w = (n.d as f32 / len * rw as f32).max(2.0) as i32;
            let a = (0.4 + 0.6 * n.v as f32 / 127.0) * if n.lane as usize == self.lane() { 1.0 } else { 0.5 };
            if n.lane == 3 {
                let row = match n.p {
                    35 | 36 => 0,
                    37..=40 => 1,
                    42 | 44 | 46 => 2,
                    _ => 3,
                };
                c.rect_a(x as i32, ry + rh - drum_h - 4 + row * 5, w, 3, views::lane_rgb(n.lane), a);
            } else {
                let y = ry as f32 + (rh - drum_h - 12) as f32 * (1.0 - n.p.saturating_sub(lo) as f32 / (hi - lo).max(1) as f32);
                c.rect_a(x as i32, y as i32, w, 3, views::lane_rgb(n.lane), a);
            }
        }
        if self.sh.out.running.load(Relaxed) {
            let x = rx as f32 + self.sh.out.pos.get() / len * rw as f32;
            c.rect(x as i32, ry, 2, rh, accent());
        }
        if p.notes.is_empty() {
            text(&mut c, "NOTHING YET", SNAP_W / 2, ry + rh / 2 + 5, Face::M14, DIM, 0, 3.0);
        }
        // the lane in hand, then the row `-` and `+` change with its hairline, then what to do next
        let lane = self.lane();
        c.circle(13.0, 160.0, 4.0, views::lane_rgb(lane as u8));
        let w = text(&mut c, LANE_NAMES[lane], 24, 168, Face::C24, INK, -1, 3.0);
        let lock = if self.layers.lock[lane] { "LOCKED  \u{b7}  " } else { "" };
        text(&mut c, &format!("{lock}{} BPM", self.sh.get(P_BPM)), 24 + w + 12, 167, Face::R14, DIM, -1, 1.5);
        let r = ROWS[self.focus.min(WALK_ROWS - 1)];
        let w = text(&mut c, &clip(&self.label(r).to_uppercase(), Face::R14, 1.5, 150), 8, 189, Face::R14, DIM, -1, 1.5);
        text(&mut c, &clip(&self.value(r).to_uppercase(), Face::M14, 1.0, 290 - w), SNAP_W - 8, 189, Face::M14, INK, 1, 1.0);
        crate::ui_kit::meter(&mut c, 8, 194, 304, self.frac(r), accent());
        text(&mut c, &clip(&self.snap_hint().to_uppercase(), Face::R14, 1.0, 304), 8, 212, Face::R14, DIM, -1, 1.0);
        snap_keys(&mut c, &KEYS[self.snap.shift as usize], self.snap.shift);
        c.px
    }
}
