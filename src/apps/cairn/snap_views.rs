//! Cairn's five screens for the SNAP's 320 x 240: every one a list of cells (see `ui.rs`) with no touch zones. Always on
//! screen: PLAY / STOP, REC, the tempo and the view along the top, two lines of words under the content, and the four
//! soft-key labels along the bottom. Text is 14 px (38 characters across). Simulator only: it has never run on the device.

use super::ideas::STARTERS;
use super::model::*;
use super::snap::*;
use super::ui::*;
use super::CairnApp;
use crate::app::DawExtra;
use crate::snap_input::{fit, fkey_cell, wrap2, FKEYS, FKEY_CHARS, LINE_CHARS, W};
use std::sync::atomic::Ordering::Relaxed;

const CONTENT_Y: f32 = 22.0;
const INFO_Y: f32 = 183.0;
const INFO_H: f32 = 17.0;

impl CairnApp {
    pub fn extra(&mut self) -> DawExtra {
        if self.layout.is_snap() {
            let f = self.snap_frame();
            self.widgets = f.widgets;
            return DawExtra { cells: f.cells, w: self.layout.w, h: self.layout.h };
        }
        let f = self.frame();
        self.widgets = f.widgets;
        DawExtra { cells: f.cells, w: W_ROVE, h: H_ROVE }
    }

    /// The whole 320 x 240 screen of the view the app is on.
    pub fn snap_frame(&self) -> Frame {
        let mut f = Frame::default();
        self.snap_top(&mut f);
        match self.view {
            View::Loop => self.snap_loop(&mut f),
            View::Song => self.snap_song(&mut f),
            View::Mix => self.snap_mix(&mut f),
            View::Setup => self.snap_setup(&mut f),
            View::File => self.snap_file(&mut f),
        }
        if self.snap.shift {
            self.snap_legend_overlay(&mut f);
        }
        self.snap_info(&mut f);
        self.snap_fkey_strip(&mut f);
        f
    }

    fn snap_top(&self, f: &mut Frame) {
        let playing = self.running();
        f.chip((0.0, 0.0, 46.0, 20.0), if playing { "PLAY" } else { "STOP" }, playing, None);
        f.chip((48.0, 0.0, 40.0, 20.0), "REC", self.rec, Some(REC_RED));
        f.text((90.0, 0.0, 70.0, 20.0), &format!("{:.0} BPM", self.p.bpm), TEXT, ink(1.0), 1);
        let right = match self.view {
            View::Loop => format!("LOOP {} {}", SCENE_LETTERS[self.p.scene as usize % SCENES], TRACK_NAMES[self.track]),
            View::Song => {
                let secs = self.p.song_seconds() as u32;
                format!("SONG {} BLK {}:{:02}", self.p.blocks.len(), secs / 60, secs % 60)
            }
            v => v.name().to_string(),
        };
        f.text((160.0, 0.0, 160.0, 20.0), &fit(&right, 18), TEXT, ink(0.9), 2);
    }

    /// Two lines under the content: what just happened, or what the pads and -/+ do here.
    pub fn snap_hint(&self) -> (String, String) {
        let s = |a: &str, b: &str| (a.to_string(), b.to_string());
        match self.view {
            View::Loop if self.snap.keys_mode => {
                if self.rec {
                    s("RECORDING: PLAY THE PADS", "THEY SNAP TO THE BEAT")
                } else {
                    s("PADS PLAY NOTES IN THE KEY", "REC WRITES THEM INTO THE LOOP")
                }
            }
            View::Loop => s("PAD = STEP ON / OFF   -/+ = ROW", "SHIFT + PAD = TRACK, BAR, MORE"),
            View::Song => s("PAD = BLOCK   -/+ = REPEATS", "SHIFT + PAD = SCENE, FILL, MORE"),
            View::Mix => {
                let c = self.snap.mix_sel.min(MIX_COLS - 1);
                let (name, v) = if c < TRACKS { (TRACK_NAMES[c], self.p.level[c]) } else { (["SPACE", "GRIT", "SWEEP", "VOLUME"][c - TRACKS], self.p.macros[c - TRACKS]) };
                (format!("{} {:.0}", name, v * 100.0), "PAD PICKS   -/+ = LEVEL".to_string())
            }
            View::Setup => s("PAD = KEY   -/+ = THE ROW'S VALUE", "SHIFT + PAD = SCALE, FEEL, BARS"),
            View::File => s("-/+ PICKS   F1 OPENS IT", "F2 SAVES  F3 MAKES A WAV"),
        }
    }

    fn snap_info(&self, f: &mut Frame) {
        let (a, b, hot) = if !self.status.is_empty() {
            let (a, b) = wrap2(&self.status);
            (a, b, true)
        } else {
            let (a, b) = self.snap_hint();
            (a, b, false)
        };
        let col = if hot { accent(1.0) } else { ink(0.8) };
        f.text((0.0, INFO_Y, W, INFO_H), &a, TEXT, col, 0);
        f.text((0.0, INFO_Y + INFO_H, W, INFO_H), &b, TEXT, col, 0);
    }

    fn snap_fkey_strip(&self, f: &mut Frame) {
        let labels = self.snap_fkeys(self.snap.shift);
        for i in 0..FKEYS {
            let r = fkey_cell(i);
            if labels[i].is_empty() {
                f.ghost(r, "");
            } else {
                f.chip(r, &fit(&labels[i], FKEY_CHARS), self.snap.shift, None);
            }
        }
    }

    /// While SHIFT is held the pads change meaning: the map of them, over the content.
    fn snap_legend_overlay(&self, f: &mut Frame) {
        f.rect((0.0, CONTENT_Y, W, 158.0), paper(0.96), accent(0.9), 4.0);
        f.text((0.0, CONTENT_Y + 1.0, W, 18.0), "SHIFT + PAD", TEXT, accent(1.0), 1);
        let labels = self.snap_legend();
        for i in 0..16 {
            let (r, c) = (i / 4, i % 4);
            let rect = (3.0 + c as f32 * 79.0, 43.0 + r as f32 * 34.0, 76.0, 32.0);
            if labels[i].is_empty() {
                f.ghost(rect, "");
            } else {
                f.chip(rect, &fit(&labels[i], 9), false, None);
            }
        }
    }

    // ------------------------------------------------------------------ LOOP

    fn snap_loop(&self, f: &mut Frame) {
        let t = self.track;
        let color = TRACK_RGB[t];
        for i in 0..TRACKS {
            let r = (i as f32 * 53.0, CONTENT_Y, 51.0, 18.0);
            let muted = self.p.mute[i];
            let name = if muted { format!("-{}", TRACK_NAMES[i]) } else { TRACK_NAMES[i].to_string() };
            if i == t {
                f.chip(r, &name, true, Some(TRACK_RGB[i]));
            } else if muted {
                f.ghost(r, &name);
            } else {
                f.chip(r, &name, false, Some(TRACK_RGB[i]));
            }
        }
        let (gx, gy, cw, rh) = (46.0, 44.0, 17.0, 27.0);
        let scene = self.p.scene as usize;
        let steps = self.p.steps();
        let head = self.sh.pos.load(Relaxed);
        let head = (self.running() && head >= 0).then_some(head as usize).filter(|h| *h / 16 == self.page);
        let clip = self.p.clip(scene, t);
        let cursor = self.snap_row_from_top();
        for row in 0..4usize {
            let y = gy + row as f32 * rh;
            let label = if is_drum(t) { DRUM_LANES[t][row].to_string() } else { self.degree_name(t, self.row_degree(row)).to_string() };
            f.text((0.0, y, 44.0, rh), &label, TEXT, rgb(color, 0.95), 0);
            for col in 0..16usize {
                let step = self.page * 16 + col;
                let inset = (gx + col as f32 * cw + 1.0, y + 1.0, cw - 2.0, rh - 2.0);
                if step >= steps {
                    f.rect(inset, ink(0.015), ink(0.08), 2.0);
                    continue;
                }
                let cell = clip.cells[step];
                let group = (col / 4) % 2 == 0;
                let (on, tail, vel) = if is_drum(t) {
                    (cell.lanes() >> row & 1 == 1, false, cell.vel)
                } else {
                    let d = self.row_degree(row);
                    let start = super::views::covering(clip, step, d);
                    (cell.has_degree(d), start.map_or(false, |s| s != step), start.map_or(0, |s| clip.cells[s].vel))
                };
                let root_row = !is_drum(t) && self.row_degree(row).rem_euclid(scale_len(self.p.scale)) == 0;
                let fill = if on { rgb(color, if vel >= 100 { 1.0 } else { 0.8 }) } else if tail { rgb(color, 0.38) } else if root_row { ink(if group { 0.13 } else { 0.1 }) } else { ink(if group { 0.07 } else { 0.035 }) };
                f.rect(inset, fill, if on { rgb(color, 1.0) } else { ink(0.22) }, 2.0);
            }
        }
        if let Some(h) = head {
            f.rect((gx + (h % 16) as f32 * cw, gy, cw, 4.0 * rh), accent(0.16), accent(1.0), 2.0);
        }
        // the row the pads edit
        f.rect((0.0, gy + cursor as f32 * rh, W, rh), NOPAINT, accent(1.0), 3.0);
        let row_name = if is_drum(t) { DRUM_LANES[t][cursor].to_string() } else { self.degree_name(t, self.row_degree(cursor)).to_string() };
        let mode = if self.snap.keys_mode { "KEYS" } else { "STEPS" };
        let sname: String = if is_drum(t) { crate::apps::analog_drums::kits::Kit::from_index(self.p.kit as usize).name().chars().take(8).collect::<String>().to_uppercase() } else { super::engine::sound_name(t, self.p.sounds[t]).to_string() };
        f.text((0.0, 156.0, W, 18.0), &fit(&format!("ROW {} BAR {}/{} {} {}", row_name, self.page + 1, self.p.bars, mode, sname), LINE_CHARS), TEXT, ink(0.9), 0);
    }

    // ------------------------------------------------------------------ SONG

    fn snap_song(&self, f: &mut Frame) {
        let n = self.p.blocks.len();
        let page = self.snap.song_page;
        let playing = if self.running() && self.sh.song_mode.load(Relaxed) { self.sh.pos_block.load(Relaxed) } else { -1 };
        for pad in 0..16usize {
            let i = page * SONG_PAGE + pad;
            let (r, c) = (pad / 4, pad % 4);
            let rect = (1.0 + c as f32 * 80.0, CONTENT_Y + r as f32 * 34.0, 78.0, 32.0);
            if i < n {
                let b = self.p.blocks[i];
                let sel = i == self.sel_block;
                let col = TRACK_RGB[(b.scene as usize) % TRACKS];
                let text = format!("{} {}{}", LABELS[b.label as usize % LABELS.len()], SCENE_LETTERS[b.scene as usize % SCENES], b.repeats);
                f.chip(rect, &fit(&text, 9), sel, Some(col));
                if playing == i as i32 {
                    f.focus_ring(rect);
                }
            } else if i == n && n < MAX_BLOCKS {
                f.ghost(rect, "+ ADD");
            } else {
                f.rect(rect, ink(0.02), ink(0.08), 3.0);
            }
        }
        let line = if self.sel_block < n {
            let b = self.p.blocks[self.sel_block];
            format!("{}: {} {} x{}{}{}", self.sel_block + 1, LABELS[b.label as usize % LABELS.len()], SCENE_LETTERS[b.scene as usize % SCENES], b.repeats, if b.fill { " FILL" } else { "" }, if b.riser { " RISE" } else { "" })
        } else {
            "NO SONG YET: F1 BUILDS ONE".to_string()
        };
        let plays = if self.p.song_mode { "PLAYS SONG" } else { "PLAYS LOOP" };
        f.text((0.0, 160.0, 214.0, 18.0), &fit(&line, 25), TEXT, ink(0.9), 0);
        f.text((214.0, 160.0, 106.0, 18.0), plays, TEXT, accent(1.0), 2);
    }

    // ------------------------------------------------------------------ MIX

    fn snap_mix(&self, f: &mut Frame) {
        let solo = self.p.solo.iter().any(|s| *s);
        let heads = ["1", "2", "3", "4", "5", "6", "SP", "GR", "SW", "VO"];
        for c in 0..MIX_COLS {
            let x = c as f32 * 32.0;
            let sel = c == self.snap.mix_sel;
            let colour = if c < TRACKS { TRACK_RGB[c] } else { 0xDDDDDD };
            f.chip((x + 1.0, CONTENT_Y, 30.0, 18.0), heads[c], sel, Some(colour));
            let fr = (x + 4.0, 44.0, 24.0, 100.0);
            f.rect(fr, ink(0.06), if sel { accent(1.0) } else { ink(0.3) }, 3.0);
            let (v, audible) = if c < TRACKS { (self.p.level[c], !self.p.mute[c] && (!solo || self.p.solo[c])) } else { (self.p.macros[c - TRACKS], true) };
            f.rect((fr.0 + 1.0, fr.1 + fr.3 * (1.0 - v), fr.2 - 11.0, fr.3 * v), rgb(colour, if audible { 0.9 } else { 0.25 }), NOPAINT, 2.0);
            if c < TRACKS {
                let m = self.sh.meters[c].get().clamp(0.0, 1.0).sqrt();
                f.rect((fr.0 + fr.2 - 9.0, fr.1 + fr.3 * (1.0 - m), 8.0, fr.3 * m), ink(0.8), NOPAINT, 1.0);
            }
            let text = if c == TRACK_SWEEP_COL {
                let d = (v - 0.5) * 200.0;
                if d.abs() < 3.0 { "0".to_string() } else { format!("{:+.0}", d / 10.0) }
            } else {
                format!("{:.0}", v * 100.0)
            };
            f.text((x, 146.0, 32.0, 16.0), &fit(&text, 3), TEXT, ink(0.9), 1);
            if c < TRACKS {
                let mark = if self.p.mute[c] { "M" } else if self.p.solo[c] { "S" } else { "" };
                f.text((x, 163.0, 32.0, 18.0), mark, TEXT, if self.p.mute[c] { ink(0.6) } else { accent(1.0) }, 1);
            }
        }
    }

    // ------------------------------------------------------------------ SETUP

    fn snap_setup(&self, f: &mut Frame) {
        let rows = [
            ("KEY", ROOT_NAMES[self.p.root as usize].to_string()),
            ("SCALE", SCALES[self.p.scale as usize % SCALES.len()].0.to_string()),
            ("FEEL", STYLES[self.p.style as usize % STYLES.len()].to_string()),
            ("LOOP", format!("{} BAR{}", self.p.bars, if self.p.bars > 1 { "S" } else { "" })),
        ];
        for (i, (label, value)) in rows.iter().enumerate() {
            let y = CONTENT_Y + i as f32 * 30.0;
            let on = i == self.snap.setup_row;
            f.text((2.0, y, 70.0, 28.0), label, TEXT, if on { accent(1.0) } else { ink(0.85) }, 0);
            f.chip((76.0, y, 242.0, 28.0), value, on, None);
        }
        for i in 0..12usize {
            f.chip((i as f32 * 26.0 + 4.0, 146.0, 25.0, 20.0), ROOT_NAMES[i], self.p.root as usize == i, None);
        }
        let line = format!("{} {} {:.0} BPM", self.p.key_name(), STYLES[self.p.style as usize % STYLES.len()], self.p.bpm);
        f.text((0.0, 167.0, W, 16.0), &fit(&line, LINE_CHARS), TEXT, ink(0.9), 1);
    }

    // ------------------------------------------------------------------ FILE

    fn snap_file(&self, f: &mut Frame) {
        let rows = 7usize;
        let first = self.snap.file_sel.saturating_sub(rows / 2).min(FILE_ITEMS - rows);
        for k in 0..rows {
            let i = first + k;
            let y = CONTENT_Y + k as f32 * 20.0;
            let label = if i < STARTERS.len() {
                format!("{} {}", i + 1, STARTERS[i].name.to_uppercase())
            } else {
                let s = i - STARTERS.len();
                let mark = if s == self.slot { "*" } else { " " };
                match (&self.slot_names[s], s) {
                    (Some(n), 0) => format!("{mark}AUTO {}", fit(&n.to_uppercase(), 14)),
                    (Some(n), _) => format!("{mark}SLOT {s} {}", fit(&n.to_uppercase(), 14)),
                    (None, 0) => format!("{mark}AUTO EMPTY"),
                    (None, _) => format!("{mark}SLOT {s} EMPTY"),
                }
            };
            f.chip((0.0, y, W, 18.0), &fit(&label, LINE_CHARS - 1), i == self.snap.file_sel, None);
        }
        let song = if self.p.blocks.is_empty() { "THE LOOP x4".to_string() } else { format!("THE SONG {}:{:02}", self.p.song_seconds() as u32 / 60, self.p.song_seconds() as u32 % 60) };
        let base = self.last_export.rsplit('/').next().unwrap_or("").to_string();
        let line = if base.is_empty() { format!("{} EXPORTS {}", fit(&self.p.name.to_uppercase(), 14), song) } else { format!("LAST: {base}") };
        f.text((0.0, 164.0, W, 18.0), &fit(&line, LINE_CHARS), TEXT, ink(0.85), 0);
    }
}

/// The MIX column that is the SWEEP macro (the one with a centre).
const TRACK_SWEEP_COL: usize = TRACKS + 2;
const W_ROVE: f32 = super::ui::W;
const H_ROVE: f32 = super::ui::H;
