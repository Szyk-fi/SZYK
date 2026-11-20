//! NIBBLE on the SNAP (320 x 240, no touch): sixteen pads play the scale (or the drum kit), the soft keys pick the voice,
//! the key mode and the look, `-` and `+` change the row the screen names. Nothing here ran on the SNAP: it is drawn and
//! tested in the simulator only.
//!
//! The wave and macro editors draw with a finger, so they are not on the SNAP: pick a voice (or a preset with SHIFT + F3)
//! and play. The picture shows four views, HOME steps through them: STRIP, PADS, SPECTRUM and SPRITE.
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
use crate::apps::pedalboard::canvas::{mix, Fnt};
use crate::snap_input::{fkey_cell, Action, Keys, Layout, Mapper, SnapApp};

pub const ROVE: Layout = Layout { name: "ROVE", w: 800.0, h: 480.0, tracks_shown: 1, row_h: 48.0, touch: true };
pub const SNAP: Layout = Layout { name: "SNAP", w: 320.0, h: 240.0, tracks_shown: 1, row_h: 20.0, touch: false };
pub const SNAP_W: i32 = 320;
pub const SNAP_H: i32 = 240;

pub const KEYS: [[&str; 4]; 2] = [["ROW", "KEYS", "VOICE", "LOOK"], ["PREV ROW", "VOICING", "PRESETS", "THEME"]];
pub const VIEWS_SNAP: [&str; 4] = ["STRIP", "PADS", "SPECTRUM", "SPRITE"];

/// The rows `-` and `+` change on the SNAP.
pub const SNAP_ROWS: [usize; 12] = [P_VOICE, P_SCALE, P_ROOT, P_LOW, P_CHORD, P_GLIDE, P_DECAY, P_VIB, P_BITS, P_COLOUR, P_ECHO, P_SPACE];

#[derive(Clone, Copy, Default)]
pub struct SnapState {
    pub map: Mapper,
    pub shift: bool,
    pub row: usize,
    pub view: usize,
}

impl SnapApp for NibbleApp {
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

impl NibbleApp {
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
            Action::NextView => self.snap.view = (self.snap.view + 1) % 4,
            Action::PrevView => self.snap.view = (self.snap.view + 3) % 4,
            Action::OpenDeck => {}
            Action::Volume(_) => {}
        }
    }

    /// The 320 x 240 picture.
    pub fn paint_snap(&mut self) -> Vec<u8> {
        let mut c = Canvas::new(SNAP_W as usize, SNAP_H as usize);
        c.fill(BG);
        let th = self.theme();
        let name = voices::voice(self.sh.get(P_VOICE)).name.to_uppercase();
        label(&mut c, &name, 6, 1, Fnt::M, th.ink, -1);
        label(&mut c, &format!("{} {}", self.show(P_KEYS), VIEWS_SNAP[self.snap.view % 4]), SNAP_W - 6, 1, Fnt::M, th.dim, 1);
        match self.snap.view % 4 {
            0 => self.snap_strip(&mut c, &th),
            1 => self.snap_pads(&mut c, &th),
            2 => self.snap_spectrum(&mut c, &th),
            _ => self.snap_sprite(&mut c, &th),
        }
        // the row the keys - and + change
        let r = self.snap_row();
        label(&mut c, &format!("{}: {}", DEFS[r].label.to_uppercase(), self.show(r)), 6, 198, Fnt::M, th.pal[4], -1);
        let set = if self.snap.shift { 1 } else { 0 };
        for i in 0..4 {
            let (x, y, w, h) = fkey_cell(i);
            c.rrect_a(x as i32 + 1, y as i32, w as i32 - 2, h as i32, 4.0, th.pal[i % 4], 0.22);
            label(&mut c, KEYS[set][i], (x + w / 2.0) as i32, y as i32 + 2, Fnt::M, th.ink, 0);
        }
        c.px
    }

    fn snap_strip(&self, c: &mut Canvas, th: &Theme) {
        let n = self.live.nch.clamp(1, MAX_CH);
        let (cols, rows) = if n > 4 { (2, 4) } else { (1, n) };
        let cw = 316 / cols as i32;
        let ch = 172 / rows as i32;
        for i in 0..n {
            let l = &self.live.chans[i];
            let (cx, cy) = (2 + (i / rows) as i32 * cw, 22 + (i % rows) as i32 * ch);
            let col = th.pal[(l.kind as usize).min(3)];
            c.rrect_a(cx, cy + 1, cw - 4, ch - 2, 6.0, th.deep, 1.0);
            let tag = ["PL", "TR", "WV", "NZ"][(l.kind as usize).min(3)];
            label(c, tag, cx + 4, cy + ch / 2 - 8, Fnt::M, if l.on { col } else { th.dim }, -1);
            let (sx, sw) = (cx + 30, cw - 30 - 10);
            let mid = (cy + ch / 2) as f32;
            let amp = (ch / 2 - 4) as f32 * if l.on { 0.2 + 0.8 * l.vol as f32 / 15.0 } else { 0.0 };
            c.rect_a(sx, mid as i32, sw, 1, col, 0.25);
            let mut prev: Option<(f32, f32)> = None;
            for k in 0..SCOPE_N {
                let px = sx as f32 + k as f32 * (sw as f32 - 1.0) / (SCOPE_N as f32 - 1.0);
                let py = mid - l.scope[k] * amp;
                if let (Some(p), true) = (prev, l.on) {
                    soft_line(c, p.0, p.1, px, py, 1.0, col, 0.95);
                }
                prev = Some((px, py));
            }
        }
    }

    fn snap_pads(&self, c: &mut Canvas, th: &Theme) {
        for pad in 0..16 {
            let (r, k) = (pad / 4, pad % 4);
            let (x, y) = (4 + k as i32 * 78, 22 + r as i32 * 44);
            let n = self.pad_note_of(pad);
            let held = self.sh.keys[n.clamp(0, 127) as usize].load(Relaxed) > 0;
            let col = th.pal[pad % 4];
            if held {
                block(c, x, y, 72, 40, col, 0.8);
            } else {
                c.rect_a(x, y, 72, 40, col, 0.14);
                c.rect_a(x, y, 72, 2, col, 0.55);
            }
            let name = if self.sh.get(P_KEYS) == 2 { drums::KIT_NAMES[crate::pad_order::rank(pad) % 16].to_string() } else { note_name(n) };
            label(c, &name, x + 36, y + 12, Fnt::M, if held { 0x000000 } else { th.ink }, 0);
        }
    }

    fn snap_spectrum(&self, c: &mut Canvas, th: &Theme) {
        let base = 190;
        for i in 0..BANDS {
            let h = (self.vis.spec[i] * 150.0) as i32;
            let x = 8 + i as i32 * 6;
            let col = th.pal[(i * 4 / BANDS).min(3)];
            if h > 1 {
                c.rect_a(x - 1, base - h - 1, 6, h + 1, col, 0.12);
                c.rect(x, base - h, 4, h, mix(0x000000, col, 0.6 + 0.4 * self.vis.spec[i]));
            }
        }
        c.rect_a(6, base, 300, 1, th.dim, 0.6);
    }

    fn snap_sprite(&self, c: &mut Canvas, th: &Theme) {
        let px = 8;
        let ground = 186;
        let loud = self.live.level.clamp(0.0, 1.0);
        let oy = ground - 13 * px - self.vis.jump_px();
        let ox = 160 - 8 * px;
        glow(c, 160.0, (oy + 6 * px) as f32, 90.0, th.pal[0], 0.10 + 0.3 * loud);
        for (r, row) in views::SPRITE.iter().enumerate() {
            for (k, ch) in row.chars().enumerate() {
                let col = match ch {
                    '#' => mix(0x000000, th.pal[0], 0.35),
                    '@' => th.pal[0],
                    'W' => th.ink,
                    'K' => 0x000000,
                    'M' => {
                        if self.vis.mouth_open() > 0.5 {
                            0x000000
                        } else {
                            th.pal[0]
                        }
                    }
                    _ => continue,
                };
                c.rect(ox + k as i32 * px, oy + r as i32 * px, px, px, col);
            }
        }
        c.rect(0, ground, SNAP_W, 10, mix(0x000000, th.pal[2], 0.25));
    }
}
