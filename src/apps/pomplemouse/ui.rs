//! The picture and touch zones of POMPLEMOUSE. Every page is drawn on the software canvas at 800x480; the zones are built in
//! the same pass as the drawing so what you see is what you touch.

use super::engine::Shared;
use super::m_boom::{LANES, LANE_NAMES, LANE_NAMES_SNAP};
use super::params::*;
use super::seq::{unpack_step, Step};
use super::skin::*;
use crate::apps::pedalboard::canvas::*;
use std::f32::consts::{PI, TAU};
use std::sync::atomic::Ordering;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Models,
    Panel,
    Arp,
    Seq,
    Fx,
    Scenes,
}

impl View {
    pub const ALL: [View; 6] = [View::Models, View::Panel, View::Arp, View::Seq, View::Fx, View::Scenes];
    pub fn label(self) -> &'static str {
        match self {
            View::Models => "MODELS",
            View::Panel => "PANEL",
            View::Arp => "ARP",
            View::Seq => "SEQ",
            View::Fx => "FX",
            View::Scenes => "SCENES",
        }
    }
    pub fn next(self) -> View {
        Self::ALL[(Self::ALL.iter().position(|v| *v == self).unwrap_or(0) + 1) % 6]
    }
    pub fn prev(self) -> View {
        Self::ALL[(Self::ALL.iter().position(|v| *v == self).unwrap_or(0) + 5) % 6]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StepOp {
    NoteDn,
    NoteUp,
    OctDn,
    OctUp,
    On,
    Accent,
    Slide,
    Tie,
    Ratchet,
    Clear,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hit {
    Tab(View),
    Play,
    Presets,
    Tempo(i32),
    Edit(usize),
    Model(usize),
    Knob(usize),
    Sub(usize),
    Step(usize),
    Lane(usize, usize),
    AccCell(usize),
    Op(StepOp),
    Scene(usize),
    Store,
    Panic,
}

#[derive(Clone, Copy, Debug)]
pub struct Zone {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub hit: Hit,
}

pub struct Frame<'a> {
    pub sh: &'a Shared,
    pub v: &'a [f32],
    pub secs: f32,
    pub bpm: f32,
    pub running: bool,
    pub used: [bool; SCENES],
    pub names: [String; SCENES],
    pub morph: Option<(usize, f32)>,
    pub armed: bool,
    pub status: &'a str,
    pub preset: &'a str,
}

impl Frame<'_> {
    pub fn models(&self) -> [usize; 2] {
        [pick_of(N_MODELS, self.v[G_MODEL_A]), pick_of(N_MODELS, self.v[G_MODEL_B])]
    }
    fn engine(&self) -> [usize; 2] {
        let m = self.models();
        let e = |l: usize| {
            if m[l] == 8 {
                let p = panel(l, super::m_pocket::ENGINE);
                real_k(kind_of(p, m), self.v[p]) as usize
            } else {
                0
            }
        };
        [e(0), e(1)]
    }
}

pub struct Ui {
    pub view: View,
    pub edit: usize,
    pub sub: [usize; 6],
    pub sel: usize,
    pub focus: usize,
    pub zones: Vec<Zone>,
    pub items: Vec<Hit>,
    hist: Vec<u8>,
    last_arp: u8,
    bg: Canvas,
}

impl Ui {
    pub fn new() -> Ui {
        Ui { view: View::Models, edit: 0, sub: [0; 6], sel: 0, focus: 0, zones: Vec::new(), items: Vec::new(), hist: Vec::new(), last_arp: 0, bg: backdrop() }
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<Zone> {
        self.zones.iter().rev().find(|z| x >= z.x as f32 && y >= z.y as f32 && x < (z.x + z.w) as f32 && y < (z.y + z.h) as f32).copied()
    }

    fn zone(&mut self, x: i32, y: i32, w: i32, h: i32, hit: Hit) {
        self.zones.push(Zone { x, y, w, h, hit });
        if !matches!(hit, Hit::Tab(_) | Hit::Play | Hit::Presets | Hit::Tempo(_) | Hit::Lane(..) | Hit::AccCell(_) | Hit::Panic) {
            self.items.push(hit);
        }
    }

    fn focused(&self, hit: Hit) -> bool {
        self.items.get(self.focus.min(self.items.len().saturating_sub(1))) == Some(&hit)
    }

    pub fn paint(&mut self, c: &mut Canvas, f: &Frame) {
        c.px.copy_from_slice(&self.bg.px);
        let (prev_items, prev_focus) = (self.items.len(), self.focus);
        let keep = self.items.get(self.focus).copied();
        self.zones.clear();
        self.items.clear();
        let _ = (prev_items, prev_focus);
        // the focused item is looked up by its identity from the previous frame
        let want = keep;
        self.top_bar(c, f);
        match self.view {
            View::Models => self.models_page(c, f),
            View::Panel => self.panel_page(c, f),
            View::Arp => self.arp_page(c, f),
            View::Seq => self.seq_page(c, f),
            View::Fx => self.fx_page(c, f),
            View::Scenes => self.scenes_page(c, f),
        }
        self.footer(c, f);
        if let Some(w) = want {
            if let Some(i) = self.items.iter().position(|h| *h == w) {
                self.focus = i;
            }
        }
        self.focus = self.focus.min(self.items.len().saturating_sub(1));
        // a focus ring over the focused control
        if let Some(h) = self.items.get(self.focus).copied() {
            if let Some(z) = self.zones.iter().find(|z| z.hit == h) {
                c.rrect_line(z.x - 1, z.y - 1, z.w + 2, z.h + 2, 8.0, 2.0, WHITE);
            }
        }
        scanlines(c);
    }

    // ---------------------------------------------------------------- chrome

    fn top_bar(&mut self, c: &mut Canvas, f: &Frame) {
        chrome(c, "POMPLEMOUSE", 12, 6, Fnt::L, 1, -1);
        fruit(c, 154.0, 24.0, 9.0, CORAL);
        let mut x = 176;
        for v in View::ALL {
            let on = v == self.view;
            let w = 74;
            c.rrect_a(x, 6, w, 36, 10.0, if on { CORAL } else { PLUM_DEEP }, if on { 0.95 } else { 0.7 });
            c.rrect_line(x, 6, w, 36, 10.0, 1.2, if on { GOLD } else { 0x6B2F63 });
            c.text(v.label(), x + w / 2, 16, Fnt::M, 1, if on { PLUM_DEEP } else { CREAM }, 0);
            self.zone(x, 6, w, 36, Hit::Tab(v));
            x += w + 4;
        }
        // presets chip and play
        c.rrect_a(x + 2, 6, 56, 36, 10.0, PLUM_DEEP, 0.8);
        c.rrect_line(x + 2, 6, 56, 36, 10.0, 1.2, TEAL);
        c.text("BANK", x + 30, 16, Fnt::M, 1, TEAL, 0);
        self.zone(x + 2, 6, 56, 36, Hit::Presets);
        let px = x + 62;
        c.rrect_a(px, 6, 790 - px, 36, 10.0, if f.running { PINK } else { PLUM_DEEP }, 0.95);
        c.rrect_line(px, 6, 790 - px, 36, 10.0, 1.2, PINK);
        let (cx, cy) = (px + (790 - px) / 2, 24);
        if f.running {
            c.rrect(cx - 7, cy - 8, 14, 16, 2.0, CREAM);
        } else {
            for i in 0..16 {
                c.rect(cx - 6, cy - 8 + i, 15 - (i - 8).abs() * 2 - 1, 1, CREAM);
            }
        }
        self.zone(px, 6, 790 - px, 36, Hit::Play);
    }

    fn footer(&mut self, c: &mut Canvas, f: &Frame) {
        let y = 444;
        c.rect_a(0, y, 800, 36, PLUM_DEEP, 0.75);
        let m = f.models();
        let msg = if !f.status.is_empty() {
            f.status.to_string()
        } else if f.v[G_LAYERS] > 0.0 {
            format!("A {}  +  B {}", MODELS[m[0]].short, MODELS[m[1]].short)
        } else {
            format!("{}  {}", MODELS[m[0]].name, if f.preset.is_empty() { "" } else { f.preset })
        };
        c.text(&fit(&msg, 44), 12, y + 10, Fnt::M, 1, if f.status.is_empty() { DIM } else { GOLD }, -1);
        // voices and level
        let voices = f.sh.voices.load(Ordering::Relaxed);
        c.text(&format!("{voices}V"), 400, y + 12, Fnt::S, 1, DIM, -1);
        let pk = f.sh.peak[0].get().max(f.sh.peak[1].get()).min(1.0);
        c.rrect(430, y + 13, 120, 10, 4.0, 0x12051A);
        let w = (118.0 * pk.sqrt()) as i32;
        if w > 2 {
            c.rrect(431, y + 14, w, 8, 3.0, if pk > 0.9 { PINK } else { ORANGE });
        }
        // tempo
        c.rrect_a(576, y + 4, 40, 30, 8.0, PLUM, 0.9);
        c.text("-", 596, y + 10, Fnt::M, 1, CREAM, 0);
        self.zone(574, y, 44, 36, Hit::Tempo(-1));
        c.text(&format!("{:.1} BPM", f.bpm), 682, y + 10, Fnt::M, 1, CREAM, 0);
        c.rrect_a(748, y + 4, 40, 30, 8.0, PLUM, 0.9);
        c.text("+", 768, y + 10, Fnt::M, 1, CREAM, 0);
        self.zone(746, y, 44, 36, Hit::Tempo(1));
    }

    // ---------------------------------------------------------------- widgets

    /// A knob with its name and value. Stepped controls draw detent ticks.
    fn cell(&mut self, c: &mut Canvas, f: &Frame, p: usize, x: i32, y: i32, w: i32, h: i32) {
        let m = f.models();
        let kind = kind_of(p, m);
        let label = label_of(p, m, f.engine());
        let label = match label.split_once(' ') {
            Some((t, rest)) if p >= PANEL_A && (t == "A" || t == "B") => rest.to_string(),
            _ => label,
        };
        let n = f.v[p];
        let hit = Hit::Knob(p);
        let foc = self.focused(hit);
        c.rrect_a(x, y, w, h - 4, 10.0, PLUM_DEEP, 0.62);
        c.rrect_line(x, y, w, h - 4, 10.0, 1.0, if foc { WHITE } else { 0x5A2160 });
        let r = ((h as f32 - 4.0) / 2.0 - 11.0).clamp(10.0, 21.0);
        let cx = x as f32 + r + 14.0;
        let cy = y as f32 + (h - 4) as f32 / 2.0;
        let col = if p >= PANEL_A { if p >= PANEL_B { TEAL } else { ORANGE } } else { PINK };
        knob(c, cx, cy, r, n, steps_k(kind), col, foc);
        let tx = (cx + r + 12.0) as i32;
        let room = ((x + w - tx - 4) / 6).max(4) as usize;
        c.text(&fit(&label, room), tx, y + (h - 4) / 2 - 17, Fnt::S, 1, DIM, -1);
        let vroom = ((x + w - tx - 4) / 8).max(3) as usize;
        let val = show_k(kind, n);
        let val = if val.chars().count() > vroom { short_k(kind, n) } else { val };
        c.text(&fit(&val, vroom), tx, y + (h - 4) / 2 + 1, Fnt::M, 1, CREAM, -1);
        self.zone(x, y, w, h - 4, hit);
    }

    fn grid(&mut self, c: &mut Canvas, f: &Frame, ps: &[usize], x: i32, y: i32, cols: usize, cw: i32, ch: i32, gap: i32) {
        for (i, p) in ps.iter().enumerate() {
            let (col, row) = ((i % cols) as i32, (i / cols) as i32);
            self.cell(c, f, *p, x + col * (cw + gap), y + row * ch, cw, ch);
        }
    }

    /// A small label-over-value chip for a control, tapped to step it.
    fn chip(&mut self, c: &mut Canvas, f: &Frame, p: usize, x: i32, y: i32, w: i32) {
        let m = f.models();
        let kind = kind_of(p, m);
        let foc = self.focused(Hit::Knob(p));
        let label = label_of(p, m, [0, 0]);
        let short = label.replace("Seq ", "").replace("Arp ", "");
        let on = matches!(kind, PKind::Pick(l) if l.len() == 2) && f.v[p] > 0.5;
        c.rrect_a(x, y, w, 36, 9.0, if on { CORAL } else { PLUM_DEEP }, if on { 0.9 } else { 0.7 });
        c.rrect_line(x, y, w, 36, 9.0, 1.2, if foc { WHITE } else if on { GOLD } else { 0x6B2F63 });
        c.text(&fit(&short.to_uppercase(), (w / 6 - 1) as usize), x + 7, y + 3, Fnt::S, 1, if on { PLUM_DEEP } else { DIM }, -1);
        c.text(&fit(&short_k(kind, f.v[p]), (w / 8 - 1).max(2) as usize), x + 7, y + 17, Fnt::M, 1, if on { PLUM_DEEP } else { CREAM }, -1);
        self.zone(x, y, w, 36, Hit::Knob(p));
    }

    fn sub_chip(&mut self, c: &mut Canvas, labels: &[&str], x: i32, y: i32, w: i32) {
        let cur = self.sub[self.view_ix()];
        for (i, l) in labels.iter().enumerate() {
            let xx = x + i as i32 * (w + 4);
            let on = i == cur;
            c.rrect_a(xx, y, w, 36, 9.0, if on { PINK } else { PLUM_DEEP }, if on { 0.95 } else { 0.7 });
            c.rrect_line(xx, y, w, 36, 9.0, 1.2, if on { GOLD } else { 0x6B2F63 });
            c.text(l, xx + w / 2, y + 10, Fnt::M, 1, if on { PLUM_DEEP } else { CREAM }, 0);
            self.zone(xx, y, w, 36, Hit::Sub(i));
        }
    }

    /// Follows the arpeggiator's note for the staircase picture (the wide canvas has no paint pass of its own to do it).
    pub(super) fn track_arp(&mut self, note: u8) {
        if note != self.last_arp || self.hist.is_empty() {
            self.last_arp = note;
            self.hist.push(note);
            if self.hist.len() > 48 {
                self.hist.remove(0);
            }
        }
    }

    pub(super) fn history(&self) -> &[u8] {
        &self.hist
    }

    fn view_ix(&self) -> usize {
        View::ALL.iter().position(|v| *v == self.view).unwrap_or(0)
    }

    fn edit_chips(&mut self, c: &mut Canvas, f: &Frame, x: i32, y: i32, w: i32) {
        let m = f.models();
        for l in 0..2 {
            let xx = x + l as i32 * (w + 4);
            let on = self.edit == l;
            let live = l == 0 || f.v[G_LAYERS] > 0.0;
            let col = if l == 0 { ORANGE } else { TEAL };
            c.rrect_a(xx, y, w, 36, 9.0, if on { col } else { PLUM_DEEP }, if on { 0.95 } else { 0.7 });
            c.rrect_line(xx, y, w, 36, 9.0, 1.2, if on { WHITE } else { col });
            let name = if live { MODELS[m[l]].name } else { "LAYER OFF" };
            c.text(&format!("{} {}", if l == 0 { "A" } else { "B" }, name), xx + 10, y + 10, Fnt::M, 1, if on { PLUM_DEEP } else { CREAM }, -1);
            self.zone(xx, y, w, 36, Hit::Edit(l));
        }
    }

    // ---------------------------------------------------------------- pages

    fn models_page(&mut self, c: &mut Canvas, f: &Frame) {
        self.edit_chips(c, f, 12, 50, 188);
        self.chip(c, f, G_LAYERS, 408, 50, 90);
        self.chip(c, f, G_SPLIT, 502, 50, 90);
        self.chip(c, f, G_OCT, 596, 50, 90);
        self.chip(c, f, G_MASTER, 690, 50, 98);
        let m = f.models();
        for i in 0..N_MODELS {
            let (col, row) = ((i % 4) as i32, (i / 4) as i32);
            let (x, y) = (12 + col * 195, 94 + row * 94);
            let (w, h) = (189, 88);
            let layer_a = m[0] == i;
            let layer_b = m[1] == i && f.v[G_LAYERS] > 0.0;
            let edit_on = m[self.edit] == i;
            plate(c, x, y, w, h, 12.0, if edit_on { GOLD } else { CORAL });
            if edit_on {
                c.rrect_a(x, y, w, h, 12.0, if self.edit == 0 { ORANGE } else { TEAL }, 0.16);
                c.rrect_line(x, y, w, h, 12.0, 2.0, if self.edit == 0 { ORANGE } else { TEAL });
            }
            well(c, x + 8, y + 10, 56, 68, 10.0);
            picto(c, i, (x + 36) as f32, (y + 44) as f32, 38.0, if edit_on { GOLD } else { PINK }, f.secs);
            c.text(MODELS[i].short, x + 72, y + 8, Fnt::M, 1, CREAM, -1);
            let tag = MODELS[i].tag;
            let (l1, l2) = split_tag(tag, 17);
            c.text(&l1, x + 72, y + 30, Fnt::S, 1, DIM, -1);
            c.text(&l2, x + 72, y + 44, Fnt::S, 1, DIM, -1);
            let vs = if MODELS[i].arch == Arch::Drum { "DRUMS".to_string() } else if MODELS[i].voices == 1 { "MONO".into() } else { format!("{} VOICES", MODELS[i].voices) };
            c.text(&vs, x + 72, y + 64, Fnt::S, 1, GOLD, -1);
            if layer_a {
                c.circle(x as f32 + w as f32 - 14.0, y as f32 + 14.0, 9.0, ORANGE);
                c.text("A", x + w - 14, y + 8, Fnt::S, 1, PLUM_DEEP, 0);
            }
            if layer_b {
                c.circle(x as f32 + w as f32 - 34.0, y as f32 + 14.0, 9.0, TEAL);
                c.text("B", x + w - 34, y + 8, Fnt::S, 1, PLUM_DEEP, 0);
            }
            self.zone(x, y, w, h, Hit::Model(i));
        }
        self.grid(c, f, &[G_LEVEL_A, G_LEVEL_B, G_PAN_A, G_PAN_B], 12, 376, 4, 189, 66, 6);
    }

    fn panel_page(&mut self, c: &mut Canvas, f: &Frame) {
        let l = self.edit;
        let m = f.models();
        self.edit_chips(c, f, 12, 50, 188);
        let name = if f.preset.is_empty() { MODELS[m[l]].tag } else { f.preset };
        c.text(&fit(name, 34), 408, 61, Fnt::M, 1, DIM, -1);
        plate(c, 12, 92, 776, 98, 12.0, CORAL);
        well(c, 20, 98, 760, 86, 10.0);
        self.hero(c, f, l, 24, 100, 752, 82);
        let n = MODELS[m[l]].spec.len().min(NP);
        let ps: Vec<usize> = (0..n).map(|s| panel(l, s)).collect();
        self.grid(c, f, &ps, 12, 196, 5, 151, 61, 5);
    }

    fn arp_page(&mut self, c: &mut Canvas, f: &Frame) {
        plate(c, 12, 50, 776, 84, 12.0, CORAL);
        well(c, 20, 56, 760, 72, 10.0);
        // two octaves of keys, held notes lit, the arp note ringing
        let base = 48;
        let kw = 760.0 / 25.0;
        let an = f.sh.arp_note.load(Ordering::Relaxed) as i32;
        for i in 0..25 {
            let n = base + i;
            let blk = matches!(n % 12, 1 | 3 | 6 | 8 | 10);
            if blk {
                continue;
            }
            let x = (20.0 + i as f32 * kw) as i32;
            let held = f.sh.key_vel[n as usize].load(Ordering::Relaxed) > 0;
            let sound = an == n && f.v[A_MODE] > 0.0;
            c.rrect(x + 1, 62, kw as i32 - 1, 60, 3.0, if sound { GOLD } else if held { ORANGE } else { CREAM });
        }
        for i in 0..25 {
            let n = base + i;
            if !matches!(n % 12, 1 | 3 | 6 | 8 | 10) {
                continue;
            }
            let x = (20.0 + i as f32 * kw) as i32;
            let held = f.sh.key_vel[n as usize].load(Ordering::Relaxed) > 0;
            let sound = an == n && f.v[A_MODE] > 0.0;
            c.rrect(x + 1, 62, kw as i32 - 2, 36, 3.0, if sound { GOLD } else if held { CORAL } else { PLUM_DEEP });
        }
        // the history of what the arpeggiator played, as a staircase
        if f.sh.arp_note.load(Ordering::Relaxed) != self.last_arp || self.hist.is_empty() {
            self.last_arp = f.sh.arp_note.load(Ordering::Relaxed);
            self.hist.push(self.last_arp);
            if self.hist.len() > 48 {
                self.hist.remove(0);
            }
        }
        self.grid(c, f, &[A_MODE, A_RATE, A_OCT, A_GATE, A_SWING, A_LATCH, G_OCT], 12, 140, 4, 191, 72, 6);
        plate(c, 12, 288, 776, 150, 12.0, PINK);
        well(c, 20, 294, 760, 138, 10.0);
        let (lo, hi) = self.hist.iter().fold((127u8, 0u8), |a, n| (a.0.min(*n), a.1.max(*n)));
        let span = (hi.saturating_sub(lo)).max(12) as f32;
        for g in 0..5 {
            c.rect_a(24, 300 + g * 33, 752, 1, PLUM_HI, 0.5);
        }
        let n = self.hist.len();
        for (i, note) in self.hist.iter().enumerate() {
            let x = 30.0 + i as f32 * (740.0 / 48.0);
            let y = 422.0 - (*note as f32 - lo as f32) / span * 114.0;
            let age = 1.0 - (n - 1 - i) as f32 / 48.0;
            let col = mix(PLUM_HI, if i + 1 == n { GOLD } else { PINK }, age);
            c.circle_a(x, y, 5.0 + age * 3.0, col, 0.35);
            c.circle(x, y, 2.5 + age * 2.0, col);
            if i > 0 {
                let px = 30.0 + (i - 1) as f32 * (740.0 / 48.0);
                let py = 422.0 - (self.hist[i - 1] as f32 - lo as f32) / span * 114.0;
                c.line(px, py, x, y, 1.5, mix(PLUM_HI, ORANGE, age));
            }
        }
        if f.v[A_MODE] == 0.0 {
            c.text("ARP OFF: PICK A MODE, THEN HOLD KEYS", 400, 360, Fnt::M, 1, DIM, 0);
        }
    }

    fn seq_page(&mut self, c: &mut Canvas, f: &Frame) {
        let sub = self.sub[3];
        self.sub_chip(c, &["NOTES", "DRUMS"], 12, 50, 62);
        let mut x = 12 + 2 * 66 + 6;
        for p in [S_ON, S_RATE, S_LEN, S_SWING, S_TARGET, S_TRANS, S_GATE] {
            self.chip(c, f, p, x, 50, 78);
            x += 82;
        }
        let len = real(S_LEN, f.v[S_LEN]) as usize;
        let cur = f.sh.step.load(Ordering::Relaxed);
        let running = f.v[S_ON] > 0.5 && f.running;
        if sub == 0 {
            let steps: Vec<Step> = (0..16).map(|i| unpack_step(f.v[PAT_NOTE + i], f.v[PAT_FLAG + i])).collect();
            for (i, s) in steps.iter().enumerate() {
                let x = 12 + i as i32 * 49;
                let live = i < len;
                let playing = running && cur == i as i32;
                let sel = self.sel == i;
                c.rrect_a(x, 94, 46, 100, 9.0, if s.on && live { CORAL } else { PLUM_DEEP }, if live { 0.9 } else { 0.35 });
                if playing {
                    c.rrect_a(x, 94, 46, 100, 9.0, WHITE, 0.35);
                }
                c.rrect_line(x, 94, 46, 100, 9.0, if sel { 2.5 } else { 1.0 }, if sel { WHITE } else { 0x6B2F63 });
                let ink = if s.on && live { PLUM_DEEP } else { DIM };
                c.text(&format!("{}", i + 1), x + 23, 98, Fnt::S, 1, ink, 0);
                c.text(&note_name(s.note), x + 23, 118, Fnt::M, 1, ink, 0);
                let flags = [("A", s.accent), ("S", s.slide), ("T", s.tie)];
                for (k, (t, on)) in flags.iter().enumerate() {
                    let fx = x + 5 + k as i32 * 14;
                    c.rrect_a(fx, 142, 13, 16, 3.0, if *on { PLUM_DEEP } else { BLACK }, if *on { 0.9 } else { 0.25 });
                    c.text(t, fx + 6, 143, Fnt::S, 1, if *on { GOLD } else { 0x8A5A86 }, 0);
                }
                if s.ratchet > 1 {
                    c.text(&format!("x{}", s.ratchet), x + 23, 164, Fnt::S, 1, ink, 0);
                }
                self.zone(x, 94, 46, 100, Hit::Step(i));
            }
            // the editor for the selected step
            plate(c, 12, 200, 776, 56, 12.0, GOLD);
            let ops: [(&str, StepOp); 10] = [("NOTE-", StepOp::NoteDn), ("NOTE+", StepOp::NoteUp), ("OCT-", StepOp::OctDn), ("OCT+", StepOp::OctUp), ("ON", StepOp::On), ("ACC", StepOp::Accent), ("SLIDE", StepOp::Slide), ("TIE", StepOp::Tie), ("RATCH", StepOp::Ratchet), ("CLEAR", StepOp::Clear)];
            let s = steps[self.sel.min(15)];
            for (k, (t, op)) in ops.iter().enumerate() {
                let x = 20 + k as i32 * 76;
                let on = match op {
                    StepOp::On => s.on,
                    StepOp::Accent => s.accent,
                    StepOp::Slide => s.slide,
                    StepOp::Tie => s.tie,
                    StepOp::Ratchet => s.ratchet > 1,
                    _ => false,
                };
                c.rrect_a(x, 208, 72, 40, 9.0, if on { ORANGE } else { PLUM }, 0.95);
                c.rrect_line(x, 208, 72, 40, 9.0, 1.0, if on { GOLD } else { 0x6B2F63 });
                c.text(t, x + 36, 220, Fnt::M, 1, if on { PLUM_DEEP } else { CREAM }, 0);
                self.zone(x, 208, 72, 40, Hit::Op(*op));
            }
            // a piano-roll of the whole pattern
            plate(c, 12, 262, 776, 176, 12.0, PINK);
            well(c, 20, 268, 760, 164, 10.0);
            let (lo, hi) = steps.iter().take(len).filter(|s| s.on).fold((127u8, 0u8), |a, s| (a.0.min(s.note), a.1.max(s.note)));
            let (lo, hi) = if hi < lo { (36, 60) } else { (lo.saturating_sub(2), hi + 2) };
            let span = (hi - lo).max(12) as f32;
            for g in 0..=6 {
                c.rect_a(24, 274 + g * 26, 752, 1, PLUM_HI, 0.45);
            }
            for i in 0..len {
                let x = 24 + i as i32 * 47;
                if running && cur == i as i32 {
                    c.rect_a(x, 270, 45, 160, GOLD, 0.15);
                }
                let s = steps[i];
                if s.on {
                    let y = 420.0 - (s.note as f32 - lo as f32) / span * 136.0;
                    let wv = if s.tie { 56 } else { 40 };
                    c.rrect_a(x + 2, y as i32 - 5, wv, 11, 5.0, if s.accent { GOLD } else { CORAL }, 0.95);
                    if s.slide {
                        c.line(x as f32 + 2.0, y, x as f32 - 8.0, y + 10.0, 2.0, TEAL);
                    }
                }
            }
        } else {
            let names = if f.models()[0] == 10 || (f.v[G_LAYERS] > 0.0 && f.models()[1] == 10) { LANE_NAMES_SNAP } else { LANE_NAMES };
            let acc = real_k(PKind::Bits(65535), f.v[DR_ACC]) as u32;
            for l in 0..LANES {
                let y = 90 + l as i32 * 39;
                c.text(names[l], 12, y + 11, Fnt::S, 1, DIM, -1);
                let mask = real_k(PKind::Bits(65535), f.v[DR_LANE + l]) as u32;
                for s in 0..16 {
                    let x = 62 + s as i32 * 45;
                    let on = mask >> s & 1 != 0;
                    let live = s < len;
                    let playing = running && cur == s as i32;
                    c.rrect_a(x, y, 42, 36, 7.0, if on { if l == 0 { PINK } else { CORAL } } else if s / 4 % 2 == 0 { PLUM } else { PLUM_DEEP }, if live { 0.92 } else { 0.35 });
                    if playing {
                        c.rrect_a(x, y, 42, 36, 7.0, WHITE, 0.3);
                    }
                    self.zone(x, y, 42, 36, Hit::Lane(l, s));
                }
            }
            c.text("ACCENT", 12, 90 + 8 * 39 + 11, Fnt::S, 1, GOLD, -1);
            for s in 0..16 {
                let x = 62 + s as i32 * 45;
                let y = 90 + 8 * 39;
                let on = acc >> s & 1 != 0;
                c.rrect_a(x, y, 42, 36, 7.0, if on { GOLD } else { PLUM_DEEP }, if s < len { 0.9 } else { 0.35 });
                c.text(&format!("{}", s + 1), x + 21, y + 11, Fnt::S, 1, if on { PLUM_DEEP } else { DIM }, 0);
                self.zone(x, y, 42, 36, Hit::AccCell(s));
            }
        }
    }

    fn fx_page(&mut self, c: &mut Canvas, f: &Frame) {
        self.sub_chip(c, &["TAPE ECHO", "SPACE", "MASTER"], 12, 50, 120);
        let sub = self.sub[4];
        plate(c, 12, 94, 380, 342, 12.0, if sub == 0 { ORANGE } else { CORAL });
        well(c, 20, 100, 364, 330, 10.0);
        match sub {
            0 => {
                self.reels(c, f, 24, 104, 356, 330);
                self.grid(c, f, &[T_MIX, T_SYNC, T_TIME, T_FB, T_TONE, T_WOW, T_DRIVE, T_HEADS], 398, 94, 2, 195, 85, 4);
            }
            1 => {
                self.space_hero(c, f, 24, 104, 356, 330);
                self.grid(c, f, &[M_TYPE, M_RATE, M_DEPTH, M_MIX, M_FB, R_MIX, R_SIZE, R_DAMP], 398, 94, 2, 195, 85, 4);
            }
            _ => {
                self.master_hero(c, f, 24, 104, 356, 330);
                self.grid(c, f, &[P_SRC, P_DEPTH, P_REL, P_DIV, P_CURVE, F_SWEEP, F_RES, L_DRIVE, G_MASTER, V_IN], 398, 94, 2, 195, 68, 4);
            }
        }
    }

    fn scenes_page(&mut self, c: &mut Canvas, f: &Frame) {
        let cur = pick_of(SCENES, f.v[SC_CUR]);
        for i in 0..SCENES {
            let (col, row) = ((i % 4) as i32, (i / 4) as i32);
            let (x, y, w, h) = (12 + col * 195, 54 + row * 134, 189, 128);
            let on = cur == i;
            plate(c, x, y, w, h, 14.0, if on { GOLD } else { CORAL });
            if on {
                c.rrect_a(x, y, w, h, 14.0, ORANGE, 0.22);
                c.rrect_line(x, y, w, h, 14.0, 2.5, GOLD);
            }
            if let Some((to, t)) = f.morph {
                if to == i {
                    c.rrect_a(x, y, w, h, 14.0, PINK, 0.20 + 0.2 * (f.secs * 6.0).sin().abs());
                    c.rrect(x + 10, y + h - 14, ((w - 20) as f32 * t) as i32, 6, 3.0, PINK);
                }
            }
            fruit(c, (x + 34) as f32, (y + 38) as f32, 22.0, if f.used[i] { if on { GOLD } else { CORAL } } else { 0x6B2F63 });
            c.text(&format!("{}", i + 1), x + 34, y + 28, Fnt::L, 1, if f.used[i] { PLUM_DEEP } else { CREAM }, 0);
            c.text(if f.used[i] { "SCENE" } else { "EMPTY" }, x + 70, y + 14, Fnt::S, 1, DIM, -1);
            if f.used[i] {
                let (a, b) = split_tag(&f.names[i], 15);
                c.text(&a, x + 70, y + 34, Fnt::S, 1, CREAM, -1);
                c.text(&b, x + 70, y + 50, Fnt::S, 1, CREAM, -1);
            }
            if on {
                c.text("PLAYING", x + 12, y + h - 30, Fnt::S, 1, GOLD, -1);
            }
            self.zone(x, y, w, h, Hit::Scene(i));
        }
        let y = 328;
        c.rrect_a(12, y, 150, 56, 12.0, if f.armed { PINK } else { PLUM_DEEP }, 0.95);
        c.rrect_line(12, y, 150, 56, 12.0, 1.5, if f.armed { WHITE } else { PINK });
        c.text(if f.armed { "TAP A SCENE" } else { "STORE" }, 87, y + 20, Fnt::M, 1, if f.armed { PLUM_DEEP } else { CREAM }, 0);
        self.zone(12, y, 150, 56, Hit::Store);
        self.chip(c, f, SC_MORPH, 170, y, 150);
        c.text("TAP A SCENE TO RECALL IT; THE MORPH TIME SETS HOW LONG", 330, y + 4, Fnt::S, 1, DIM, -1);
        c.text("THE SOUND TAKES TO GET THERE. MODELS AND CHOICES SWITCH", 330, y + 20, Fnt::S, 1, DIM, -1);
        c.text("HALF WAY; DIALS GLIDE. STORE KEEPS EVERYTHING.", 330, y + 36, Fnt::S, 1, DIM, -1);
    }

    // ---------------------------------------------------------------- hero pictures

    fn scope(&self, c: &mut Canvas, f: &Frame, x: i32, y: i32, w: i32, h: i32, col: u32) {
        let mut px = 0.0;
        let mut py = 0.0;
        let n = 128;
        for i in 0..n {
            let s = f.sh.scope_at(i * 2).clamp(-1.0, 1.0);
            let xx = x as f32 + i as f32 / (n - 1) as f32 * w as f32;
            let yy = y as f32 + h as f32 / 2.0 - s * h as f32 * 0.46;
            if i > 0 {
                c.line(px, py, xx, yy, 4.0, mix(PLUM, col, 0.25));
                c.line(px, py, xx, yy, 1.8, col);
            }
            px = xx;
            py = yy;
        }
    }

    fn hero(&self, c: &mut Canvas, f: &Frame, l: usize, x: i32, y: i32, w: i32, h: i32) {
        let m = f.models()[l];
        let info = &MODELS[m];
        let col = if l == 0 { ORANGE } else { TEAL };
        match info.hero {
            Hero::Curve | Hero::Scope | Hero::Motion => {
                if info.hero == Hero::Curve {
                    let fc = f.sh.cut[l].get().clamp(30.0, 18000.0);
                    let q = f.v[panel(l, info.reso)];
                    let mut prev = None;
                    for i in 0..w {
                        let fr = 20.0 * (1000.0f32).powf(i as f32 / w as f32);
                        let r = fr / fc;
                        let peak = 1.0 + q * 6.0 * (-(r.ln()).powi(2) * 18.0).exp();
                        let mag = peak / (1.0 + r.powi(4)).sqrt();
                        let yy = (y + h) as f32 - (mag.max(0.001).log10() * 20.0 + 30.0) / 42.0 * h as f32;
                        let yy = yy.clamp(y as f32, (y + h) as f32);
                        c.rect_a(x + i, yy as i32, 1, y + h - yy as i32, col, 0.16);
                        if let Some(p) = prev {
                            c.line(x as f32 + i as f32 - 1.0, p, x as f32 + i as f32, yy, 2.0, col);
                        }
                        prev = Some(yy);
                    }
                }
                self.scope(c, f, x, y, w, h, if info.hero == Hero::Curve { CREAM } else { col });
                if info.hero == Hero::Motion {
                    let a = f.sh.aux[l].get().clamp(0.0, 1.0);
                    c.circle_a(x as f32 + a * w as f32, (y + h / 2) as f32, 10.0, GOLD, 0.5);
                    c.circle((x as f32) + a * w as f32, (y + h / 2) as f32, 4.0, CREAM);
                }
            }
            Hero::Keys => {
                for i in 0..36 {
                    let n = 48 + i;
                    let blk = matches!(n % 12, 1 | 3 | 6 | 8 | 10);
                    if blk {
                        continue;
                    }
                    let held = f.sh.key_vel[n as usize].load(Ordering::Relaxed) > 0;
                    c.rrect(x + i * w / 36, y + 4, w / 36 - 1, h - 8, 3.0, if held { col } else { CREAM });
                }
                for i in 0..36 {
                    let n = 48 + i;
                    if matches!(n % 12, 1 | 3 | 6 | 8 | 10) {
                        let held = f.sh.key_vel[n as usize].load(Ordering::Relaxed) > 0;
                        c.rrect(x + i * w / 36 + 2, y + 4, w / 36 - 3, h / 2, 3.0, if held { PINK } else { PLUM_DEEP });
                    }
                }
            }
            Hero::Formant => {
                let a = f.sh.aux[l].get().clamp(0.0, 1.0);
                for i in 0..28 {
                    let fr = i as f32 / 27.0;
                    let g = (-((fr - 0.18 - a * 0.1) * 9.0).powi(2)).exp() + 0.8 * (-((fr - 0.5 - a * 0.2) * 8.0).powi(2)).exp() + 0.5 * (-((fr - 0.8) * 9.0).powi(2)).exp();
                    let bh = (g.min(1.2) * h as f32 * 0.8).max(3.0);
                    c.rrect_a(x + i * w / 28 + 1, (y + h) - bh as i32 - 2, w / 28 - 3, bh as i32, 3.0, mix(col, PINK, fr), 0.9);
                }
                self.scope(c, f, x, y, w, h, CREAM);
            }
            Hero::Engine => {
                let e = f.engine()[l];
                for (i, n) in ["FM", "STRING", "DRUM", "SAMPLE"].iter().enumerate() {
                    let xx = x + i as i32 * w / 4;
                    c.rrect_a(xx + 2, y + 4, w / 4 - 6, 22, 8.0, if i == e { col } else { PLUM }, 0.9);
                    c.text(n, xx + w / 8, y + 8, Fnt::S, 1, if i == e { PLUM_DEEP } else { DIM }, 0);
                }
                self.scope(c, f, x, y + 28, w, h - 28, CREAM);
            }
            Hero::Drums => {
                let k = f.sh.aux[l].get().clamp(0.0, 1.0);
                for i in 0..LANES {
                    let cx = x as f32 + (i as f32 + 0.5) * w as f32 / 8.0;
                    let cy = (y + h / 2) as f32;
                    let rr = 22.0 + if i == 0 { k * 8.0 } else { 0.0 };
                    c.circle_a(cx, cy, rr + 6.0, col, 0.15 + if i == 0 { k * 0.4 } else { 0.0 });
                    c.ring(cx, cy, rr, 3.0, col);
                    c.text(LANE_NAMES[i], cx as i32, y + h - 16, Fnt::S, 1, DIM, 0);
                }
                self.scope(c, f, x, y, w, h - 20, CREAM);
            }
        }
    }

    /// The two reels of the tape echo: they turn at the speed the echo is running, the loop between them wobbles with
    /// the wow, the heads light with the echo level and the loop glows with feedback.
    fn reels(&self, c: &mut Canvas, f: &Frame, x: i32, y: i32, w: i32, h: i32) {
        let ang = f.sh.reel.get();
        let lvl = f.sh.echo_level.get().clamp(0.0, 1.0);
        let fb = real(T_FB, f.v[T_FB]);
        let wow = f.v[T_WOW];
        let mix_amt = f.v[T_MIX];
        let (lx, rx, cy) = ((x + 86) as f32, (x + w - 86) as f32, (y + 100) as f32);
        for (k, cx) in [lx, rx].iter().enumerate() {
            let pack = 52.0 - k as f32 * 6.0 + (if k == 0 { 4.0 } else { 0.0 });
            c.circle_a(*cx, cy, pack + 10.0, ORANGE, 0.08 + lvl * 0.4);
            c.circle(*cx, cy, pack, 0x2A0F2E);
            c.ring(*cx, cy, pack, 3.0, 0x6B2F63);
            c.circle(*cx, cy, 22.0, PLUM_HI);
            let dir = if k == 0 { 1.0 } else { 1.0 };
            for s in 0..3 {
                let a = ang * dir + s as f32 * TAU / 3.0;
                c.line(*cx, cy, cx + a.cos() * 20.0, cy + a.sin() * 20.0, 5.0, CREAM);
            }
            c.circle(*cx, cy, 6.0, 0x12051A);
        }
        // the tape runs under both reels and across the heads
        let hy = cy + 118.0;
        let wob = |t: f32| (f.secs * 9.0 + t * 7.0).sin() * wow * 6.0;
        let pts = [(lx - 44.0, cy + 6.0), (lx - 36.0, hy - 30.0 + wob(0.0)), (lx + 20.0, hy + wob(0.2)), (rx - 20.0, hy + wob(0.8)), (rx + 36.0, hy - 30.0 + wob(1.0)), (rx + 44.0, cy + 6.0)];
        for i in 0..pts.len() - 1 {
            c.line(pts[i].0, pts[i].1, pts[i + 1].0, pts[i + 1].1, 5.0, mix(0x5A2B2A, ORANGE, (lvl * 0.6 + fb * 0.3).min(1.0)));
        }
        // three heads on the way
        let heads = [1u32, 2, 4, 3, 5, 6, 7][pick_of(7, f.v[T_HEADS])];
        for hd in 0..3 {
            let hx = lx + 60.0 + hd as f32 * ((rx - lx - 120.0) / 2.0);
            let on = heads >> hd & 1 != 0;
            c.rrect((hx - 14.0) as i32, (hy - 24.0 + wob(0.5)) as i32, 28, 22, 5.0, if on { mix(GOLD, WHITE, lvl) } else { 0x4A2050 });
            c.text(&format!("{}", hd + 1), hx as i32, (hy - 20.0) as i32, Fnt::S, 1, if on { PLUM_DEEP } else { DIM }, 0);
        }
        c.text("TAPE LOOP", x + w / 2, y + 8, Fnt::S, 1, DIM, 0);
        let (tw, tx) = (w - 40, x + 20);
        c.rrect(tx, y + h - 36, tw, 12, 6.0, 0x2A0F2E);
        c.rrect(tx, y + h - 36, (tw as f32 * (mix_amt * 0.7 + lvl * 0.3).min(1.0)) as i32, 12, 6.0, mix(CORAL, PINK, fb));
        c.text("MIX / REPEATS", x + w / 2, y + h - 20, Fnt::S, 1, DIM, 0);
    }

    fn space_hero(&self, c: &mut Canvas, f: &Frame, x: i32, y: i32, w: i32, h: i32) {
        let t = f.secs;
        let kind = pick_of(4, f.v[M_TYPE]);
        let depth = f.v[M_DEPTH];
        let rate = real(M_RATE, f.v[M_RATE]);
        let mut prev = (0.0, 0.0);
        for i in 0..=w / 3 {
            let u = i as f32 / (w / 3) as f32;
            let xx = x as f32 + u * w as f32;
            let yy = (y + 60) as f32 + ((u * 4.0 + t * rate).sin() * depth * 36.0) * if kind == 0 { 0.0 } else { 1.0 };
            if i > 0 {
                c.line(prev.0, prev.1, xx, yy, 3.0, PINK);
            }
            prev = (xx, yy);
        }
        c.text(&["MODULATION OFF", "CHORUS", "FLANGER", "PHASER"][kind], x + w / 2, y + 6, Fnt::S, 1, DIM, 0);
        // the room
        let size = f.v[R_SIZE];
        let mixv = f.v[R_MIX];
        for k in 0..6 {
            let r = 24.0 + k as f32 * (14.0 + size * 22.0) + ((t * 0.6 + k as f32 * 0.5).sin() * 3.0);
            c.ring((x + w / 2) as f32, (y + 230) as f32, r, 2.5, mix(PLUM_HI, TEAL, mixv * (1.0 - k as f32 / 7.0)));
        }
        c.text("ROOM", x + w / 2, y + h - 18, Fnt::S, 1, DIM, 0);
    }

    fn master_hero(&self, c: &mut Canvas, f: &Frame, x: i32, y: i32, w: i32, h: i32) {
        // the pump: the gain curve, with the live duck as a bar
        let depth = real(P_DEPTH, f.v[P_DEPTH]);
        let rel = real(P_REL, f.v[P_REL]);
        let curve = real(P_CURVE, f.v[P_CURVE]);
        let mut prev = None;
        for i in 0..(w - 20) {
            let u = i as f32 / (w - 20) as f32;
            let e = (1.0 - u * (0.35 / rel.max(0.05)).min(8.0)).clamp(0.0, 1.0).powf(1.0 + curve * 2.0);
            let g = 1.0 - depth * e;
            let yy = (y + 150) as f32 - g * 100.0;
            if let Some(p) = prev {
                c.line((x + 10 + i) as f32 - 1.0, p, (x + 10 + i) as f32, yy, 3.0, PINK);
            }
            prev = Some(yy);
        }
        c.text("PUMP CURVE", x + w / 2, y + 6, Fnt::S, 1, DIM, 0);
        let duck = f.sh.duck.get().clamp(0.0, 1.0);
        c.rrect(x + 10, y + 170, w - 20, 12, 6.0, 0x2A0F2E);
        c.rrect(x + 10, y + 170, ((w - 20) as f32 * duck) as i32, 12, 6.0, ORANGE);
        // the sweep filter
        let sw = real(F_SWEEP, f.v[F_SWEEP]);
        c.text("MASTER SWEEP", x + w / 2, y + 200, Fnt::S, 1, DIM, 0);
        let mut prev = None;
        for i in 0..(w - 20) {
            let u = i as f32 / (w - 20) as f32;
            let fc = 0.5 + sw * 0.5;
            let g = if sw < 0.0 { 1.0 / (1.0 + ((0.2 - sw * 0.2) / u.max(0.01)).powi(4)) } else { 1.0 / (1.0 + ((u.max(0.01)) / fc.max(0.05)).powi(4)) };
            let yy = (y + 300) as f32 - g * 70.0;
            if let Some(p) = prev {
                c.line((x + 10 + i) as f32 - 1.0, p, (x + 10 + i) as f32, yy, 3.0, TEAL);
            }
            prev = Some(yy);
        }
        let _ = (h, PI);
        let red = f.sh.lim_red.get().clamp(0.0, 1.0);
        c.text(&format!("LIMITER {:.0}%", red * 100.0), x + w / 2, y + h - 18, Fnt::S, 1, if red > 0.05 { GOLD } else { DIM }, 0);
    }
}

/// `s` cut to `n` characters.
pub fn fit(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        s.chars().take(n.saturating_sub(1)).collect::<String>() + "."
    }
}

/// Splits `s` over two lines of at most `n` characters at a space.
pub fn split_tag(s: &str, n: usize) -> (String, String) {
    if s.chars().count() <= n {
        return (s.to_string(), String::new());
    }
    let mut a = String::new();
    let mut rest = String::new();
    for w in s.split(' ') {
        if rest.is_empty() && a.chars().count() + w.chars().count() < n {
            if !a.is_empty() {
                a.push(' ');
            }
            a.push_str(w);
        } else {
            if !rest.is_empty() {
                rest.push(' ');
            }
            rest.push_str(w);
        }
    }
    (a, fit(&rest, n))
}
