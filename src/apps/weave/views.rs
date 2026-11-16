//! Weave on the Rove: the whole screen as a list of cells and touch targets in the shared DAW panel (784 x 360 units).
//!
//! From the top: PLAY, UNDO, REDO, the four layers and SHARE; the six tracks; the sixteen steps; then the rows of the
//! layer that is open (three across, each a label, a value and a pair of change buttons, 46 units tall at least).

use super::model::*;
use super::rules::{effective, EMPTY};
use super::ui::*;
use super::WeaveApp;
use std::sync::atomic::Ordering::Relaxed;

const ROW_Y: f32 = 166.0;
const ROW_H: f32 = 46.0;
const COL_W: f32 = 258.0;
const COL_STEP: f32 = 262.0;

impl WeaveApp {
    pub fn frame(&self) -> Frame {
        let mut f = Frame::default();
        f.rect((0.0, 0.0, W, H), paper(1.0), NOPAINT, 0.0);
        self.top_bar(&mut f);
        match self.view {
            View::Grid => {
                self.track_strip(&mut f);
                self.step_grid(&mut f);
                self.rows(&mut f);
            }
            View::Share => self.share(&mut f),
        }
        f
    }

    fn top_bar(&self, f: &mut Frame) {
        let running = self.transport.running();
        f.button(Id::Play, (0.0, 0.0, 96.0, 46.0), if running { "STOP" } else { "PLAY" }, running, None);
        if self.can_undo() {
            f.button(Id::Undo, (100.0, 0.0, 70.0, 46.0), "UNDO", false, None);
        } else {
            f.ghost((100.0, 0.0, 70.0, 46.0), "UNDO");
        }
        if self.can_redo() {
            f.button(Id::Redo, (174.0, 0.0, 70.0, 46.0), "REDO", false, None);
        } else {
            f.ghost((174.0, 0.0, 70.0, 46.0), "REDO");
        }
        for (i, l) in LAYERS.iter().enumerate() {
            let on = self.view == View::Grid && self.layer == *l;
            f.button(Id::LayerTab(*l), (252.0 + i as f32 * 92.0, 0.0, 88.0, 46.0), l.name(), on, None);
        }
        match self.view {
            View::Grid => f.button(Id::ShareTab, (628.0, 0.0, 156.0, 46.0), "SHARE", false, None),
            View::Share => f.button(Id::GridTab, (628.0, 0.0, 156.0, 46.0), "BACK TO GRID", true, None),
        }
    }

    fn track_strip(&self, f: &mut Frame) {
        for t in 0..TRACKS {
            let tr = &self.p.tracks[t];
            let label = if tr.mute { format!("{} MUTED", TRACK_NAMES[t]) } else if tr.solo { format!("{} SOLO", TRACK_NAMES[t]) } else { format!("{} {}", TRACK_NAMES[t], tr.hits()) };
            f.button(Id::Track(t as u8), (t as f32 * 131.0, 50.0, 127.0, 46.0), &label, t == self.track, Some(TRACK_RGB[t]));
        }
    }

    fn step_grid(&self, f: &mut Frame) {
        let t = self.track;
        let tr = &self.p.tracks[t];
        let len = tr.len as usize;
        let color = TRACK_RGB[t];
        let mut eff = EMPTY;
        effective(&tr.steps, len, &tr.rules, 0, &mut eff);
        let head = self.sh.gstep.load(Relaxed);
        let head = if head >= 0 && self.transport.running() { Some(head as usize % len) } else { None };
        for i in 0..16 {
            let step = self.page * 16 + i;
            let r = (i as f32 * 46.0, 100.0, 46.0, 62.0);
            if step >= len {
                f.rect((r.0 + 1.0, r.1 + 1.0, r.2 - 2.0, r.3 - 2.0), ink(0.03), ink(0.1), 4.0);
                continue;
            }
            let s = tr.steps[step];
            let sounds = eff[step].on;
            let label = if s.on && s.has_shape() { format!("{}*", step + 1) } else { format!("{}", step + 1) };
            let (fill, line, text) = if sounds && s.on {
                (rgb(color, 0.92), rgb(color, 1.0), paper(1.0))
            } else if sounds {
                // a hit the rules made: drawn hollow, so the stored steps stay readable
                (rgb(color, 0.38), rgb(color, 0.9), ink(0.95))
            } else if s.on {
                // a stored step the rules silence
                (ink(0.1), rgb(color, 0.8), ink(0.7))
            } else {
                (ink(0.06), ink(0.35), ink(0.7))
            };
            f.cells.push(crate::app::DawCell { x: r.0 + 1.0, y: r.1 + 1.0, w: r.2 - 2.0, h: r.3 - 2.0, fill, line, text: label, ink: text, size: TEXT, align: 1, radius: 4.0 });
            f.widgets.push(Wid { r, id: Id::Step(i as u8) });
            if head == Some(step) {
                f.rect((r.0 + 4.0, r.1 + 3.0, r.2 - 8.0, 5.0), accent(1.0), NOPAINT, 2.0);
            }
            if self.layer == Layer::Shape && self.cur == step {
                f.focus_ring((r.0 + 1.0, r.1 + 1.0, r.2 - 2.0, r.3 - 2.0));
            }
        }
        if len > 16 {
            f.button(Id::Page, (738.0, 100.0, 46.0, 62.0), if self.page == 0 { "1-16" } else { "17+" }, self.page == 1, None);
        } else {
            f.ghost((738.0, 100.0, 46.0, 62.0), "1-16");
        }
    }

    fn rows(&self, f: &mut Frame) {
        let fields = self.fields();
        for (i, fl) in fields.iter().enumerate() {
            let (col, row) = (i % 3, i / 3);
            let (x, y) = (col as f32 * COL_STEP, ROW_Y + row as f32 * (ROW_H + 2.0));
            let focused = i == self.focus;
            if fl.is_action() {
                f.button(Id::Row(*fl), (x, y, COL_W, ROW_H), self.label(*fl), false, None);
            } else {
                f.rect((x, y, COL_W, ROW_H), ink(0.05), ink(0.3), 4.0);
                f.text((x + 8.0, y + 2.0, 150.0, 20.0), self.label(*fl), TEXT, ink(0.6), 0);
                f.text((x + 8.0, y + 22.0, 150.0, 22.0), &self.value(*fl), 16.0, ink(1.0), 0);
                f.widgets.push(Wid { r: (x, y, COL_W - 92.0, ROW_H), id: Id::Row(*fl) });
                f.button(Id::Dec(*fl), (x + COL_W - 92.0, y, 46.0, ROW_H), "-", false, None);
                f.button(Id::Inc(*fl), (x + COL_W - 46.0, y, 46.0, ROW_H), "+", false, None);
            }
            if focused {
                f.focus_ring((x, y, COL_W, ROW_H));
            }
        }
        // the info line: what just happened, or what the layer is for, or the stack as it is
        let n = fields.len();
        let (mut col, mut row) = (n % 3, n / 3);
        if col != 0 && row < 3 {
            col = 0;
            row += 1;
        }
        let x = col as f32 * COL_STEP;
        let y = ROW_Y + row as f32 * (ROW_H + 2.0);
        if y + ROW_H <= H + 0.5 {
            let text = self.info_line();
            f.text((x + 4.0, y, W - x - 4.0, ROW_H), &text, TEXT, ink(0.85), 0);
        }
    }

    /// The words on the line below the rows.
    pub fn info_line(&self) -> String {
        if !self.status.is_empty() {
            return self.status.clone();
        }
        match self.layer {
            Layer::Tap => self.layer.about().to_string(),
            Layer::Shape => {
                let s = self.cur_step();
                format!("STEP {}{}  {}", self.cur + 1, if s.on { "" } else { " (OFF)" }, if s.has_shape() { "HAS CHARACTER" } else { "PLAIN" })
            }
            Layer::Rules => {
                let rs: Vec<String> = self.tr().rules.iter().enumerate().map(|(i, r)| format!("{}{}", if i == self.rule_sel { ">" } else { "" }, r.describe())).collect();
                if rs.is_empty() { self.layer.about().to_string() } else { rs.join("  ") }
            }
            Layer::Wire => {
                let ws: Vec<String> = self.p.wires.iter().enumerate().map(|(i, w)| format!("{}{}", if i == self.wire_sel { ">" } else { "" }, w.describe())).collect();
                if ws.is_empty() { self.layer.about().to_string() } else { ws.join("  ") }
            }
        }
    }

    fn share(&self, f: &mut Frame) {
        f.text((0.0, 50.0, 90.0, 46.0), "CODE", 16.0, ink(0.7), 0);
        f.rect((90.0, 50.0, 694.0, 46.0), ink(0.06), ink(0.4), 4.0);
        f.text((98.0, 50.0, 680.0, 46.0), &super::seed::grouped(&self.code), 20.0, ink(1.0), 0);
        let typed = if self.typed.is_empty() { "TYPE A CODE BELOW".to_string() } else { super::seed::grouped(&self.typed) };
        f.rect((0.0, 100.0, 470.0, 46.0), ink(0.04), ink(0.3), 4.0);
        f.text((8.0, 100.0, 456.0, 46.0), &typed, 16.0, ink(if self.typed.is_empty() { 0.5 } else { 1.0 }), 0);
        f.button(Id::Back, (476.0, 100.0, 90.0, 46.0), "DELETE", false, None);
        f.button(Id::ClearCode, (570.0, 100.0, 90.0, 46.0), "CLEAR", false, None);
        f.button(Id::LoadCode, (664.0, 100.0, 120.0, 46.0), "LOAD CODE", !self.typed.is_empty(), None);
        for v in 0..32u8 {
            let (col, row) = ((v % 16) as f32, (v / 16) as f32);
            f.button(Id::Sym(v), (col * 46.0, 150.0 + row * 48.0, 46.0, 46.0), &super::seed::symbol(v).to_string(), false, None);
        }
        for s in 0..SLOTS {
            let named = self.slot_names[s].is_some();
            f.button(Id::Slot(s as u8), (s as f32 * 48.0, 250.0, 46.0, 46.0), &format!("{}{}", s + 1, if named { "*" } else { "" }), self.slot == s + 1, None);
        }
        f.button(Id::Save, (392.0, 250.0, 110.0, 46.0), "SAVE", false, None);
        if self.slot_names[self.slot - 1].is_some() {
            f.button(Id::Load, (506.0, 250.0, 110.0, 46.0), "LOAD", false, None);
        } else {
            f.ghost((506.0, 250.0, 110.0, 46.0), "LOAD");
        }
        f.button(Id::Export, (620.0, 250.0, 164.0, 46.0), if self.is_exporting() { "EXPORTING" } else { "EXPORT WAV" }, false, None);
        f.button(Id::Surprise, (0.0, 300.0, 250.0, 46.0), "SURPRISE ME", false, None);
        f.button(Id::Mutate, (254.0, 300.0, 250.0, 46.0), "MUTATE", false, None);
        let note = if !self.status.is_empty() {
            self.status.clone()
        } else if let Some(n) = &self.slot_names[self.slot - 1] {
            format!("SLOT {}: {}", self.slot, n)
        } else {
            format!("SLOT {} IS EMPTY", self.slot)
        };
        f.text((508.0, 300.0, 276.0, 46.0), &note, TEXT, ink(0.85), 0);
    }
}
