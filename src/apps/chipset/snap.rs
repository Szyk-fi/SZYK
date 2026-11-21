//! CHIPSET on the SNAP (320 x 240, no touch): sixteen pads play the scale (or the drum kit), the soft keys pick the voice,
//! the key mode and the look, `-` and `+` change the row the screen names. Nothing here ran on the SNAP: it is drawn and
//! tested in the simulator only.
//!
//! The wave and macro editors draw with a finger, so they are not on the SNAP: pick a voice (or a preset with SHIFT + F3)
//! and play. The picture shows three views, HOME steps through them: STRIP, PADS and SPECTRUM. It is drawn in the
//! same plain look as the Rove's picture (`crate::ui_kit`), at the SNAP's size.
//!
//! | Key | Does | Presses |
//! |---|---|---|
//! | pad | plays the note shown in the PADS view (scale from the Low note, or the drum kit) | 1 |
//! | F1 / SHIFT + F1 | next row / previous row (the row `-` and `+` change) | 1 / 2 |
//! | F2 / SHIFT + F2 | key mode (POLY, ARP, DRUMS) / voicing (3, 4, 8 channels) | 1 / 2 |
//! | F3 / SHIFT + F3 | next voice / the preset list | 1 / 2 |
//! | F4 / SHIFT + F4 | look (off, lines, CRT) / colour theme | 1 / 2 |
//! | `-` `+` | change the row | 1 |
//! | PLAY | anti-alias CLEAN / RAW | 1 |
//! | REC | tuning EXACT / REGISTER | 1 |
//! | SHIFT + PLAY | silence everything | 2 |
//! | HOME tap (SHIFT + HOME) | next (previous) view | 1 (2) |

use super::*;
use crate::snap_input::{Action, Keys, Layout, Mapper, SnapApp};
use crate::ui_kit::snap_keys;

pub const ROVE: Layout = Layout { name: "ROVE", w: 800.0, h: 480.0, tracks_shown: 1, row_h: 48.0, touch: true };
pub const SNAP: Layout = Layout { name: "SNAP", w: 320.0, h: 240.0, tracks_shown: 1, row_h: 20.0, touch: false };
pub const SNAP_W: i32 = 320;
pub const SNAP_H: i32 = 240;

pub const KEYS: [[&str; 4]; 2] = [["ROW", "KEYS", "VOICE", "LOOK"], ["PREV ROW", "VOICING", "PRESETS", "THEME"]];
pub const VIEWS_SNAP: [&str; 3] = ["STRIP", "PADS", "SPECTRUM"];

/// The rows `-` and `+` change on the SNAP.
pub const SNAP_ROWS: [usize; 12] = [P_VOICE, P_SCALE, P_ROOT, P_LOW, P_CHORD, P_GLIDE, P_DECAY, P_VIB, P_BITS, P_COLOUR, P_ECHO, P_SPACE];

#[derive(Clone, Copy, Default)]
pub struct SnapState {
    pub map: Mapper,
    pub shift: bool,
    pub row: usize,
    pub view: usize,
}

impl SnapApp for ChipsetApp {
    fn snap_tick(&mut self, keys: &Keys) {
        self.snap.shift = keys.shift;
        // the held pads are the held notes
        let mut want = [0u8; 128];
        for pad in 0..16 {
            if keys.pads[pad] && self.armed {
                let n = self.pad_note_of(pad).clamp(0, 127) as usize;
                want[n] = 100;
            }
        }
        for n in 0..128 {
            self.sh.keys[n].store(want[n], Relaxed);
        }
        self.sh.pressure.set(0.0);
        self.sh.bend.set(0.0);
        self.sh.modw.set(0.0);
        let out = self.snap.map.feed(keys);
        for a in out.as_slice() {
            self.snap_action(*a);
        }
    }
}

impl ChipsetApp {
    pub fn snap_row(&self) -> usize {
        SNAP_ROWS[self.snap.row % SNAP_ROWS.len()]
    }

    pub fn snap_action(&mut self, a: Action) {
        match a {
            Action::Pad { .. } => {} // held pads are read in `snap_tick`
            Action::Soft { key, shift, repeat } => {
                if repeat {
                    return;
                }
                match (shift, key) {
                    (false, 0) => self.snap.row = (self.snap.row + 1) % SNAP_ROWS.len(),
                    (true, 0) => self.snap.row = (self.snap.row + SNAP_ROWS.len() - 1) % SNAP_ROWS.len(),
                    (false, 1) => self.adjust(Row::P(P_KEYS), 1, false),
                    (true, 1) => self.adjust(Row::P(P_VOICING), 1, false),
                    (false, 2) => self.adjust(Row::P(P_VOICE), 1, false),
                    (true, 2) => self.preset_request = true,
                    (false, _) => self.adjust(Row::P(P_CRT), 1, false),
                    (true, _) => self.adjust(Row::P(P_THEME), 1, false),
                }
            }
            Action::Value { d, .. } => {
                let r = Row::P(self.snap_row());
                self.adjust(r, d, false);
            }
            Action::Play => self.adjust(Row::P(P_ALIAS), 1, false),
            Action::Rec => self.adjust(Row::P(P_TUNING), 1, false),
            Action::Mute => self.let_go(),
            Action::Act => {}
            Action::NextView => self.snap.view = (self.snap.view + 1) % 3,
            Action::PrevView => self.snap.view = (self.snap.view + 2) % 3,
            Action::OpenDeck => {}
            Action::Volume(_) => {}
        }
    }

    /// The 320 x 240 picture: the Rove's type, colours and shapes at the SNAP's size.
    pub fn paint_snap(&mut self) -> Vec<u8> {
        let mut c = Canvas::new(SNAP_W as usize, SNAP_H as usize);
        c.fill(BG);
        let th = self.theme();
        let x = 8 + text(&mut c, "CHIPSET", 8, 16, Face::C14, INK, -1, 4.0) + 12;
        let vw = text(&mut c, VIEWS_SNAP[self.snap.view % 3], SNAP_W - 8, 16, Face::M14, INK, 1, 1.5);
        let name = format!("{}  \u{b7}  {}", self.show(P_KEYS), self.show(P_VOICING));
        text(&mut c, &clip(&name, Face::R14, 1.0, SNAP_W - 20 - vw - x), x, 16, Face::R14, DIM, -1, 1.0);
        match self.snap.view % 3 {
            0 => self.snap_strip(&mut c, &th),
            1 => self.snap_pads(&mut c, &th),
            _ => self.snap_spectrum(&mut c, &th),
        }
        // the row `-` and `+` change (or what just happened), then the four keys as plain words
        if self.status.is_empty() {
            let r = self.snap_row();
            let w = text(&mut c, &clip(&DEFS[r].label.to_uppercase(), Face::R14, 1.5, 150), 8, 210, Face::R14, DIM, -1, 1.5);
            text(&mut c, &clip(&self.show(r), Face::M14, 1.0, 290 - w), 8 + w + 10, 210, Face::M14, INK, -1, 1.0);
        } else {
            text(&mut c, &clip(&self.status.to_uppercase(), Face::M14, 1.0, 304), 8, 210, Face::M14, INK, -1, 1.0);
        }
        snap_keys(&mut c, &KEYS[if self.snap.shift { 1 } else { 0 }], self.snap.shift);
        c.px
    }

    /// One row a channel: its kind, and its shape on a hairline when it sounds.
    fn snap_strip(&self, c: &mut Canvas, th: &Theme) {
        let n = self.live.nch.clamp(1, MAX_CH);
        let (cols, rows) = if n > 4 { (2, 4) } else { (1, n) };
        let cw = 304 / cols as i32;
        let ch = 168 / rows as i32;
        let mut pts = [(0.0f32, 0.0f32); SCOPE_N];
        for i in 0..n {
            let l = &self.live.chans[i];
            let (cx, cy) = (8 + (i / rows) as i32 * (cw + 4), 26 + (i % rows) as i32 * ch);
            if i % rows > 0 {
                c.rect(cx, cy, cw - 4, 1, LINE);
            }
            let tag = ["PULSE", "TRI", "WAVE", "NOISE"][(l.kind as usize).min(3)];
            let mid = cy + ch / 2;
            text(c, tag, cx, mid + 5, Face::C14, if l.on { INK } else { OFF }, -1, 1.5);
            let (sx, sw) = (cx + 46, cw - 46 - 6);
            c.rect(sx, mid, sw, 1, LINE2);
            if l.on {
                let amp = (ch / 2 - 4) as f32 * (0.2 + 0.8 * l.vol as f32 / 15.0);
                for (k, p) in pts.iter_mut().enumerate() {
                    *p = (sx as f32 + k as f32 * (sw as f32 - 1.0) / (SCOPE_N as f32 - 1.0), mid as f32 + 0.5 - l.scope[k] * amp);
                }
                trace(c, &pts, 1.2, th.accent);
            }
        }
    }

    /// What each pad plays: sixteen flat tiles, filled while held, with a dot on the root notes.
    fn snap_pads(&self, c: &mut Canvas, th: &Theme) {
        let drums = self.sh.get(P_KEYS) == 2;
        let root = self.sh.get(P_ROOT);
        for pad in 0..16 {
            let (x, y) = (7 + (pad % 4) as i32 * 78, 24 + (pad / 4) as i32 * 43);
            let n = self.pad_note_of(pad);
            let on = self.sh.keys[n.clamp(0, 127) as usize].load(Relaxed) > 0;
            tile(c, x, y, 72, 39, 8.0, if on { th.accent } else { TILE });
            let name = if drums { drums::KIT_NAMES[crate::pad_order::rank(pad) % 16].to_string() } else { note_name(n) };
            text(c, &clip(&name, Face::S14, 0.5, 56), x + 8, y + 29, Face::S14, if on { 0x000000 } else { SOFT }, -1, 0.5);
            if !drums && (n - root).rem_euclid(12) == 0 {
                c.circle(x as f32 + 61.0, y as f32 + 11.0, 2.5, if on { 0x000000 } else { th.accent });
            }
        }
    }

    /// The output's forty-eight bands as thin lines on a rule.
    fn snap_spectrum(&self, c: &mut Canvas, th: &Theme) {
        let base = 190;
        c.rect(8, base, 304, 1, LINE2);
        for i in 0..BANDS {
            let h = (self.vis.spec[i] * 150.0) as i32;
            if h > 1 {
                c.rect_a(12 + i as i32 * 6, base - h, 2, h, th.accent, 0.45 + 0.55 * self.vis.spec[i]);
            }
        }
    }
}
