//! Weave's 320 x 240 screen, drawn with the same cells as the Rove's (the shared DAW panel), and the choice between the
//! two layouts. No text under 14 px; the four soft keys are named along the bottom (and again with SHIFT held).

use super::model::*;
use super::rules::{effective, EMPTY};
use super::snap::{GRID_KEYS, SHARE_KEYS};
use super::ui::*;
use super::WeaveApp;
use crate::app::DawExtra;
use crate::snap_input::{fit, fkey_cell, wrap2, CHAR_W, FKEYS, LINE_CHARS};
use std::sync::atomic::Ordering::Relaxed;

/// Where the pad grid sits, and how big a square is.
const GX: f32 = 4.0;
const GY: f32 = 46.0;
const GC: f32 = 38.0;
/// Track names that fit a 51 px chip at 14 px.
const SHORT: [&str; TRACKS] = ["KICK", "SNR", "HAT", "BASS", "CHRD", "LEAD"];

impl WeaveApp {
    pub fn extra(&mut self) -> DawExtra {
        if self.layout.is_snap() {
            let f = self.snap_frame();
            self.widgets = f.widgets;
            return DawExtra { cells: f.cells, w: self.layout.w, h: self.layout.h };
        }
        let f = self.frame();
        self.widgets = f.widgets;
        DawExtra { cells: f.cells, w: W, h: H }
    }

    /// The whole 320 x 240 screen of the view the app is on.
    pub fn snap_frame(&self) -> Frame {
        let mut f = Frame::default();
        f.rect((0.0, 0.0, 320.0, 240.0), paper(1.0), NOPAINT, 0.0);
        match self.view {
            View::Grid => self.snap_grid(&mut f),
            View::Share => self.snap_share(&mut f),
        }
        self.snap_info(&mut f);
        self.snap_fkeys(&mut f);
        f
    }

    fn snap_head(&self, f: &mut Frame) {
        let running = self.transport.running();
        let name = match self.view {
            View::Grid => self.layer.name(),
            View::Share => "SHARE",
        };
        let line = format!("{} {} {} {}BPM", if running { ">" } else { "." }, name, self.p.key_name().to_uppercase(), self.p.bpm);
        f.text((4.0, 0.0, 312.0, 20.0), &fit(&line, 36), 14.0, ink(1.0), 0);
    }

    fn snap_grid(&self, f: &mut Frame) {
        self.snap_head(f);
        // the six tracks
        for t in 0..TRACKS {
            let tr = &self.p.tracks[t];
            let label = if tr.mute { "mute".to_string() } else { SHORT[t].to_string() };
            let r = (2.0 + t as f32 * 53.0, 22.0, 51.0, 20.0);
            if tr.mute {
                f.ghost(r, &label);
            } else {
                f.chip(r, &label, t == self.track, Some(TRACK_RGB[t]));
            }
        }
        // the sixteen squares, laid out like the pads
        let t = self.track;
        let tr = &self.p.tracks[t];
        let len = tr.len as usize;
        let mut eff = EMPTY;
        effective(&tr.steps, len, &tr.rules, 0, &mut eff);
        let head = self.sh.gstep.load(Relaxed);
        let head = if head >= 0 && self.transport.running() { Some(head as usize % len) } else { None };
        let color = TRACK_RGB[t];
        for i in 0..16 {
            let step = self.page * 16 + i;
            let r = (GX + (i % 4) as f32 * (GC + 2.0), GY + (i / 4) as f32 * (GC + 2.0), GC, GC);
            if step >= len {
                f.rect(r, ink(0.03), ink(0.1), 3.0);
                continue;
            }
            let s = tr.steps[step];
            let sounds = eff[step].on;
            let label = if self.snap.shift && self.layer == Layer::Tap { format!("{}", i + 1) } else if s.on && s.has_shape() { format!("{}*", step + 1) } else { format!("{}", step + 1) };
            let (fill, line, text) = if sounds && s.on {
                (rgb(color, 0.92), rgb(color, 1.0), paper(1.0))
            } else if sounds {
                (rgb(color, 0.38), rgb(color, 0.9), ink(0.95))
            } else if s.on {
                (ink(0.1), rgb(color, 0.8), ink(0.7))
            } else {
                (ink(0.06), ink(0.35), ink(0.7))
            };
            f.cells.push(crate::app::DawCell { x: r.0, y: r.1, w: r.2, h: r.3, fill, line, text: label, ink: text, size: TEXT, align: 1, radius: 3.0 });
            if head == Some(step) {
                f.rect((r.0 + 3.0, r.1 + 2.0, r.2 - 6.0, 4.0), accent(1.0), NOPAINT, 2.0);
            }
            if self.layer != Layer::Tap && self.cur == step {
                f.focus_ring(r);
            }
        }
        // the rows of the layer that is open, a window of seven around the focus
        let fields = self.fields();
        let n = fields.len();
        let first = if n <= 7 { 0 } else { self.focus.saturating_sub(3).min(n - 7) };
        for (k, fl) in fields.iter().enumerate().skip(first).take(7) {
            let r = (166.0, 46.0 + (k - first) as f32 * 22.0, 152.0, 21.0);
            let text = if fl.is_action() { self.label(*fl).to_string() } else { format!("{:<8}{}", fit(self.label(*fl), 7), self.value(*fl)) };
            f.chip(r, &fit(&text, 18), k == self.focus, None);
        }
    }

    fn snap_share(&self, f: &mut Frame) {
        self.snap_head(f);
        // the code, in groups, over up to five lines
        let g = super::seed::grouped(&self.code);
        let chars: Vec<char> = g.chars().collect();
        let per = 36;
        for (i, chunk) in chars.chunks(per).take(5).enumerate() {
            let s: String = chunk.iter().collect();
            f.text((4.0, 20.0 + i as f32 * 15.0, 312.0, 15.0), &s, 14.0, ink(1.0), 0);
        }
        if chars.len() > per * 5 {
            f.text((4.0, 20.0 + 4.0 * 15.0, 312.0, 15.0), "...", 14.0, accent(1.0), 2);
        }
        // what has been typed (its end)
        let typed: Vec<char> = self.typed.chars().collect();
        let tail: String = typed[typed.len().saturating_sub(LINE_CHARS - 5)..].iter().collect();
        f.rect((2.0, 96.0, 316.0, 18.0), ink(0.05), ink(0.3), 3.0);
        f.text((6.0, 96.0, 308.0, 18.0), &if self.typed.is_empty() { "TYPE A CODE WITH THE PADS".to_string() } else { format!("> {tail}") }, 14.0, ink(if self.typed.is_empty() { 0.5 } else { 1.0 }), 0);
        // the pad legend: plain and with SHIFT
        for s in 0..2 {
            for i in 0..16usize {
                let v = (i + 16 * s) as u8;
                let r = (4.0 + s as f32 * 94.0 + (i % 4) as f32 * 22.0, 116.0 + (i / 4) as f32 * 19.0, 21.0, 18.0);
                f.chip(r, &super::seed::symbol(v).to_string(), self.snap.shift == (s == 1), None);
            }
        }
        // the slots
        for s in 0..SLOTS {
            let r = (194.0 + (s % 4) as f32 * 31.0, 116.0 + (s / 4) as f32 * 19.0, 30.0, 18.0);
            f.chip(r, &format!("{}{}", s + 1, if self.slot_names[s].is_some() { "*" } else { "" }), self.slot == s + 1, None);
        }
        let note = match &self.slot_names[self.slot - 1] {
            Some(n) => fit(n, 15),
            None => "EMPTY".to_string(),
        };
        f.text((194.0, 156.0, 126.0, 18.0), &note, 14.0, ink(0.8), 0);
    }

    fn snap_info(&self, f: &mut Frame) {
        let text = if !self.status.is_empty() {
            self.status.clone()
        } else if self.snap.shift {
            match (self.view, self.layer) {
                (View::Share, _) => "SHIFT: PADS TYPE G TO Z".to_string(),
                (_, Layer::Tap) => "SHIFT + PAD: TRACK LENGTH".to_string(),
                (_, Layer::Shape) => "SHIFT + PAD: SWITCH A STEP".to_string(),
                _ => "SHIFT + PAD: PICK A STEP".to_string(),
            }
        } else if self.view == View::Share {
            "REC LOADS WHAT YOU TYPED".to_string()
        } else {
            self.info_line()
        };
        let (a, b) = wrap2(&text);
        f.text((0.0, 194.0, 320.0, 14.0), &a, 14.0, ink(0.85), 0);
        if !b.is_empty() {
            f.text((0.0, 206.0, 320.0, 14.0), &b, 14.0, ink(0.85), 0);
        }
    }

    fn snap_fkeys(&self, f: &mut Frame) {
        let names = match self.view {
            View::Grid => &GRID_KEYS,
            View::Share => &SHARE_KEYS,
        };
        let row = if self.snap.shift { 1 } else { 0 };
        for i in 0..FKEYS {
            f.chip(fkey_cell(i), &fit(names[row][i], ((80.0 - 4.0) / CHAR_W) as usize), self.snap.shift, None);
        }
    }
}
