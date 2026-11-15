//! EMCEE's self-drawn 800x480 picture and its touch zones: FLOW (the syllable grid with a playhead and the flow
//! knobs), STYLE (sixteen pills with a thumbnail of each rhythm), VOICE (voice type, stack, tract and pitch controls
//! with a live vowel chart) and OUT (every signal output as a live trace, plus levels and routing).
//!
//! Everything here runs on the UI thread. `paint` also rebuilds the list of focusable items (for the D-pad and the
//! knobs) and the touch zones, so what is drawn and what answers a touch cannot drift apart.

use super::engine::*;
use super::flow::*;
use super::voice::{VOICE_ABOUT, VOWELS};
use crate::apps::pedalboard::canvas::*;
use std::f32::consts::PI;

pub const PW: usize = 800;
pub const PH: usize = 480;
pub const MIN_TOUCH: i32 = 36;
pub const SCOPE_N: usize = 150;

pub mod col {
    pub const BG0: u32 = 0x0D0916;
    pub const BG1: u32 = 0x1A1030;
    pub const PANEL: u32 = 0x1B1428;
    pub const PANEL_HI: u32 = 0x2A2040;
    pub const EDGE: u32 = 0x45386A;
    pub const INK: u32 = 0xF4EEFF;
    pub const DIM: u32 = 0xA99FC4;
    pub const PINK: u32 = 0xFF4F9A;
    pub const PINK_DK: u32 = 0x8A2A58;
    pub const AMBER: u32 = 0xFFB347;
    pub const CYAN: u32 = 0x4FE3D7;
    pub const LIME: u32 = 0xA6F25B;
    pub const RED: u32 = 0xFF5A4F;
}
use col::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Flow,
    Style,
    Voice,
    Out,
}
impl View {
    pub const ALL: [View; 4] = [View::Flow, View::Style, View::Voice, View::Out];
    pub fn name(self) -> &'static str {
        match self {
            View::Flow => "FLOW",
            View::Style => "STYLE",
            View::Voice => "VOICE",
            View::Out => "OUT",
        }
    }
    pub fn next(self) -> View {
        View::ALL[(View::ALL.iter().position(|v| *v == self).unwrap() + 1) % 4]
    }
}

/// Something the D-pad can sit on.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    Param(usize),
    Mutate,
    Regen,
    Route,
}

/// What a touch zone does.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    Tab(View),
    Focus(Act),
    /// Set a pick control to item k.
    Pick(usize, usize),
    /// Press and drag vertically to turn a dial.
    Dial(usize),
    /// Press along a horizontal slider (x0, width).
    Slide(usize, i32, i32),
    Step(usize, i32),
    RouteStep(i32),
    Mutate,
    Regen,
    Toggle(usize),
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Rect {
    pub fn has(&self, px: f32, py: f32) -> bool {
        px >= self.x as f32 && py >= self.y as f32 && px < (self.x + self.w) as f32 && py < (self.y + self.h) as f32
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Zone {
    pub r: Rect,
    pub hit: Hit,
}

/// Everything a picture needs from the app, read-only.
pub struct Frame<'a> {
    pub sh: &'a Shared,
    pub pat: &'a Pattern,
    pub route: String,
    /// Latest value of each output (gates: the peak since the last frame).
    pub out: [f32; N_OUT],
    pub secs: f32,
}

pub struct Ui {
    pub view: View,
    pub cursor: usize,
    pub items: Vec<Act>,
    pub zones: Vec<Zone>,
    thumbs: [[u8; 32]; N_STYLES],
    scope: [[f32; SCOPE_N]; N_OUT],
    scope_pos: usize,
    /// Syllable count seen last time, for the flash on the status chip.
    flash: f32,
    last_fired: u32,
}

impl Ui {
    pub fn new() -> Ui {
        let mut thumbs = [[0u8; 32]; N_STYLES];
        let mut p = Box::new(Pattern::new());
        for (s, t) in thumbs.iter_mut().enumerate() {
            let mut gp = GenParams::default_for(s);
            gp.seed = 3;
            gp.bars = 2;
            generate(&gp, &mut p);
            for syl in p.list().iter().filter(|x| !x.has(F_ADLIB)) {
                let k = (syl.tick as usize / 6).min(31);
                t[k] = t[k].max(if syl.accent { 2 } else { 1 });
            }
        }
        Ui { view: View::Flow, cursor: 0, items: Vec::new(), zones: Vec::new(), thumbs, scope: [[0.0; SCOPE_N]; N_OUT], scope_pos: 0, flash: 0.0, last_fired: 0 }
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<Zone> {
        self.zones.iter().rev().find(|z| z.r.has(x, y)).copied()
    }

    pub fn push_scope(&mut self, out: &[f32; N_OUT]) {
        for i in 0..N_OUT {
            self.scope[i][self.scope_pos] = out[i];
        }
        self.scope_pos = (self.scope_pos + 1) % SCOPE_N;
    }

    fn reg(&mut self, act: Act, r: Rect) -> bool {
        self.items.push(act);
        let _ = r;
        self.items.len() - 1 == self.cursor
    }
    fn zone(&mut self, r: Rect, hit: Hit) {
        self.zones.push(Zone { r, hit });
    }

    // ---- small widgets ----
    fn panel(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32) {
        c.rrect(x, y, w, h, 10.0, PANEL);
        c.rrect_line(x, y, w, h, 10.0, 1.5, EDGE);
    }

    fn focus_ring(c: &mut Canvas, r: Rect) {
        c.rrect_line(r.x - 2, r.y - 2, r.w + 4, r.h + 4, 11.0, 2.5, CYAN);
    }

    #[allow(clippy::too_many_arguments)]
    fn dial(&mut self, c: &mut Canvas, p: usize, cell: Rect, sh: &Shared, color: u32) {
        let norm = sh.n(p);
        let cx = (cell.x + cell.w / 2) as f32;
        let cy = (cell.y + 36) as f32;
        let r = 26.0;
        let focused = self.reg(Act::Param(p), cell);
        if focused {
            Self::focus_ring(c, cell);
        }
        let (a0, a1) = (-0.75 * PI, 0.75 * PI);
        c.circle(cx, cy, r + 5.0, PANEL_HI);
        c.arc(cx, cy, r, 5.0, a0, a1, EDGE);
        if norm > 0.01 {
            c.arc(cx, cy, r, 5.0, a0, a0 + (a1 - a0) * norm, color);
        }
        c.circle(cx, cy, r - 7.0, PANEL);
        let a = a0 + (a1 - a0) * norm;
        c.line(cx + a.sin() * 5.0, cy - a.cos() * 5.0, cx + a.sin() * (r - 9.0), cy - a.cos() * (r - 9.0), 3.0, INK);
        c.text(DEFS[p].label, cx as i32, cell.y + 70, Fnt::M, 1, if focused { INK } else { DIM }, 0);
        c.text(&show(p, norm), cx as i32, cell.y + 86, Fnt::M, 1, color, 0);
        self.zone(cell, Hit::Dial(p));
    }

    fn pill(&mut self, c: &mut Canvas, r: Rect, text: &str, on: bool, color: u32, hit: Hit) {
        if on {
            c.gradient(r.x, r.y, r.w, r.h, 8.0, color, mix(color, 0x000000, 0.45));
        } else {
            c.rrect(r.x, r.y, r.w, r.h, 8.0, PANEL_HI);
        }
        c.rrect_line(r.x, r.y, r.w, r.h, 8.0, 1.5, if on { mix(color, 0xFFFFFF, 0.3) } else { EDGE });
        c.text(text, r.x + r.w / 2, r.y + (r.h - 16) / 2, Fnt::M, 1, if on { 0x140A1E } else { INK }, 0);
        self.zone(r, hit);
    }

    fn stepper(&mut self, c: &mut Canvas, p: usize, r: Rect, sh: &Shared, color: u32) {
        let focused = self.reg(Act::Param(p), r);
        Self::panel(c, r.x, r.y, r.w, r.h);
        if focused {
            Self::focus_ring(c, r);
        }
        c.text("<", r.x + 18, r.y + (r.h - 24) / 2, Fnt::L, 1, DIM, 0);
        c.text(">", r.x + r.w - 18, r.y + (r.h - 24) / 2, Fnt::L, 1, DIM, 0);
        c.text(&show(p, sh.n(p)), r.x + r.w / 2, r.y + (r.h - 16) / 2 - 7, Fnt::M, 1, color, 0);
        c.text(DEFS[p].label, r.x + r.w / 2, r.y + r.h - 16, Fnt::S, 1, DIM, 0);
        self.zone(Rect { x: r.x, y: r.y, w: r.w / 2, h: r.h }, Hit::Step(p, -1));
        self.zone(Rect { x: r.x + r.w / 2, y: r.y, w: r.w - r.w / 2, h: r.h }, Hit::Step(p, 1));
    }

    fn seg(&mut self, c: &mut Canvas, p: usize, r: Rect, sh: &Shared, color: u32) {
        let Kind::Pick(list) = DEFS[p].kind else { return };
        let focused = self.reg(Act::Param(p), r);
        if focused {
            Self::focus_ring(c, r);
        }
        let cur = sh.pick(p);
        let w = r.w / list.len() as i32;
        for (i, name) in list.iter().enumerate() {
            let rr = Rect { x: r.x + i as i32 * w, y: r.y, w: w - 4, h: r.h };
            self.pill(c, rr, name, i == cur, color, Hit::Pick(p, i));
        }
    }

    fn button(&mut self, c: &mut Canvas, act: Act, r: Rect, text: &str, sub: &str, color: u32, hit: Hit) {
        let focused = self.reg(act, r);
        c.gradient(r.x, r.y, r.w, r.h, 10.0, mix(color, 0x000000, 0.25), mix(color, 0x000000, 0.6));
        c.rrect_line(r.x, r.y, r.w, r.h, 10.0, 2.0, color);
        if focused {
            Self::focus_ring(c, r);
        }
        c.text(text, r.x + r.w / 2, r.y + 6, Fnt::L, 1, INK, 0);
        c.text(sub, r.x + r.w / 2, r.y + r.h - 16, Fnt::S, 1, mix(color, 0xFFFFFF, 0.5), 0);
        self.zone(r, hit);
    }

    // ---- the whole picture ----
    pub fn paint(&mut self, c: &mut Canvas, f: &Frame) {
        self.items.clear();
        self.zones.clear();
        let fired = f.sh.fired.load(std::sync::atomic::Ordering::Relaxed);
        if fired != self.last_fired {
            self.flash = 1.0;
            self.last_fired = fired;
        }
        self.flash *= 0.8;
        c.gradient(0, 0, PW as i32, PH as i32, 0.0, BG1, BG0);
        self.header(c, f);
        match self.view {
            View::Flow => self.flow_view(c, f),
            View::Style => self.style_view(c, f),
            View::Voice => self.voice_view(c, f),
            View::Out => self.out_view(c, f),
        }
        if !self.items.is_empty() {
            self.cursor = self.cursor.min(self.items.len() - 1);
        }
        self.footer(c);
    }

    fn header(&mut self, c: &mut Canvas, f: &Frame) {
        c.rect(0, 0, PW as i32, 42, PANEL);
        c.rect(0, 42, PW as i32, 2, EDGE);
        // the mark: a capsule microphone
        c.rrect(19, 6, 12, 19, 6.0, PINK);
        c.arc(25.0, 17.0, 10.0, 2.5, 0.55 * PI, 1.45 * PI, PINK);
        c.line(25.0, 27.0, 25.0, 33.0, 2.5, PINK);
        c.line(18.0, 33.0, 32.0, 33.0, 2.5, PINK);
        c.text("EMCEE", 44, 9, Fnt::L, 1, INK, -1);
        for (i, v) in View::ALL.iter().enumerate() {
            let r = Rect { x: 150 + i as i32 * 124, y: 3, w: 118, h: 38 };
            let on = *v == self.view;
            self.pill(c, r, v.name(), on, PINK, Hit::Tab(*v));
        }
        let (txt, colr) = match f.sh.state.load(std::sync::atomic::Ordering::Relaxed) {
            1 => (format!("CLOCK {:.0} BPM", f.sh.bpm.get()), LIME),
            2 => (format!("FREE {:.0} BPM", f.sh.bpm.get()), AMBER),
            _ => ("WAITING FOR CLOCK".to_string(), DIM),
        };
        let lamp = mix(colr, 0xFFFFFF, self.flash.clamp(0.0, 1.0));
        c.circle(660.0 + 0.0, 22.0, 5.0, lamp);
        c.text(&txt, 790, 13, Fnt::M, 1, colr, 1);
    }

    fn footer(&mut self, c: &mut Canvas) {
        c.rect(0, 452, PW as i32, 28, PANEL);
        let hint = match self.view {
            View::Flow => "PADS STYLE  UP/DOWN ROW  LEFT/RIGHT VALUE  L1+LEFT/RIGHT COARSE  SELECT MUTATE  R1 VIEW",
            View::Style => "PADS 1-16 PICK A STYLE   DPAD MOVES   R1 NEXT VIEW",
            View::Voice => "UP/DOWN ROW  LEFT/RIGHT VALUE  L1+LEFT/RIGHT COARSE  L1+SELECT RESET  R1 VIEW",
            View::Out => "UP/DOWN ROW  LEFT/RIGHT VALUE  ROUTE SENDS NOTES TO ANY INSTRUMENT   R1 NEXT VIEW",
        };
        c.text(hint, 400, 459, Fnt::S, 1, DIM, 0);
    }

    // ---------------- FLOW ----------------
    fn flow_view(&mut self, c: &mut Canvas, f: &Frame) {
        let sh = f.sh;
        let st = &STYLES[sh.style()];
        // style banner
        let r = Rect { x: 16, y: 52, w: 330, h: 44 };
        self.stepper_wide(c, P_STYLE, r, sh);
        c.text(st.tag, 362, 56, Fnt::M, 1, INK, -1);
        c.text(&format!("sits at about {} BPM   {} syllables a bar   {} bars", st.bpm, syllables_per_bar(f.pat).round() as u32, f.pat.bars), 362, 78, Fnt::S, 1, DIM, -1);
        // the grid
        Self::panel(c, 16, 104, 768, 170);
        self.flow_grid(c, 24, 110, 752, 158, f);
        // knobs
        let dials = [(P_DENSITY, PINK), (P_SWING, AMBER), (P_POCKET, AMBER), (P_ACCENT, PINK), (P_VARIATION, CYAN), (P_BREATH, CYAN), (P_ADLIB, LIME)];
        let cw = 768 / 7;
        for (i, (p, col)) in dials.iter().enumerate() {
            let cell = Rect { x: 16 + i as i32 * cw, y: 280, w: cw - 4, h: 98 };
            self.dial(c, *p, cell, sh, *col);
        }
        // seed, length, mutate, regen
        self.stepper(c, P_SEED, Rect { x: 16, y: 388, w: 190, h: 54 }, sh, AMBER);
        self.seg(c, P_LENGTH, Rect { x: 218, y: 392, w: 240, h: 46 }, sh, PINK);
        self.button(c, Act::Mutate, Rect { x: 470, y: 388, w: 150, h: 54 }, "MUTATE", "re-roll a third", CYAN, Hit::Mutate);
        self.button(c, Act::Regen, Rect { x: 632, y: 388, w: 152, h: 54 }, "REGEN", "new seed", AMBER, Hit::Regen);
    }

    fn stepper_wide(&mut self, c: &mut Canvas, p: usize, r: Rect, sh: &Shared) {
        let focused = self.reg(Act::Param(p), r);
        Self::panel(c, r.x, r.y, r.w, r.h);
        if focused {
            Self::focus_ring(c, r);
        }
        c.text("<", r.x + 18, r.y + 10, Fnt::L, 1, DIM, 0);
        c.text(">", r.x + r.w - 18, r.y + 10, Fnt::L, 1, DIM, 0);
        c.text(&show(p, sh.n(p)), r.x + r.w / 2, r.y + 6, Fnt::L, 1, PINK, 0);
        c.text(DEFS[p].label, r.x + r.w / 2, r.y + r.h - 14, Fnt::S, 1, DIM, 0);
        self.zone(Rect { x: r.x, y: r.y, w: r.w / 3, h: r.h }, Hit::Step(p, -1));
        self.zone(Rect { x: r.x + 2 * r.w / 3, y: r.y, w: r.w - 2 * r.w / 3, h: r.h }, Hit::Step(p, 1));
    }

    fn flow_grid(&mut self, c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, f: &Frame) {
        let pat = f.pat;
        let bars = pat.bars.max(1);
        let per_row = bars.min(4);
        let rows = (bars + per_row - 1) / per_row;
        let gap = 6;
        let bw = (w - gap * (per_row as i32 - 1)) / per_row as i32;
        let rh = (h - gap * (rows as i32 - 1)) / rows as i32;
        let head = f.sh.head.get();
        let running = f.sh.state.load(std::sync::atomic::Ordering::Relaxed) != 0;
        let cell = |bar: usize| -> (i32, i32) { (x + (bar % per_row) as i32 * (bw + gap), y + (bar / per_row) as i32 * (rh + gap)) };
        for bar in 0..bars {
            let (bx, by) = cell(bar);
            c.rrect(bx, by, bw, rh, 6.0, 0x120C20);
            for q in 0..16 {
                let lx = bx + q * bw / 16;
                let strong = q % 4 == 0;
                c.rect_a(lx, by + 2, 1, rh - 4, if strong { EDGE } else { PANEL_HI }, if strong { 0.9 } else { 0.6 });
            }
            c.text(&format!("{}", bar + 1), bx + 4, by + 2, Fnt::S, 1, EDGE, -1);
        }
        let mid = |by: i32| by as f32 + rh as f32 * 0.5;
        let k = (rh as f32 * 0.5 - 8.0) / 14.0;
        let now_syl = pat.list().iter().position(|s| running && head >= s.start() && head < s.start() + s.len as f32);
        for (i, s) in pat.list().iter().enumerate() {
            let t = s.start();
            let bar = (t as u32 / BAR) as usize;
            if bar >= bars {
                continue;
            }
            let (bx, by) = cell(bar);
            let tx = (t - (bar as u32 * BAR) as f32) / BAR as f32;
            let sx = bx + (tx * bw as f32) as i32;
            let sw = ((s.len as f32 / BAR as f32) * bw as f32 - 1.0).max(3.0) as i32;
            let sw = sw.min(bx + bw - sx - 1).max(2);
            let cy = mid(by) - (s.pitch as f32).clamp(-14.0, 14.0) * k;
            let hh = if s.accent { 12 } else { 8 };
            let colr = if s.has(F_ADLIB) {
                CYAN
            } else if s.accent {
                AMBER
            } else {
                mix(PINK_DK, PINK, s.vel as f32 / 127.0)
            };
            let on = now_syl == Some(i);
            if on {
                c.rrect_a(sx - 3, cy as i32 - hh / 2 - 3, sw + 6, hh + 6, 5.0, 0xFFFFFF, 0.35);
            }
            c.rrect(sx, cy as i32 - hh / 2, sw, hh, 3.0, if on { mix(colr, 0xFFFFFF, 0.5) } else { colr });
            if s.has(F_BREATH) {
                c.circle((sx - 5) as f32, cy - 1.0, 2.6, CYAN);
            }
            if s.has(F_PHRASE) {
                c.rect(sx, by + 14, 2, 6, INK);
            }
        }
        if running {
            let bar = ((head / BAR as f32) as usize).min(bars - 1);
            let (bx, by) = cell(bar);
            let hx = bx + (((head - (bar as u32 * BAR) as f32) / BAR as f32) * bw as f32) as i32;
            c.rect_a(hx - 3, by, 7, rh, PINK, 0.18);
            c.rect(hx, by, 2, rh, PINK);
        }
    }

    // ---------------- STYLE ----------------
    fn style_view(&mut self, c: &mut Canvas, f: &Frame) {
        let sh = f.sh;
        let cur = sh.style();
        let focused = self.reg(Act::Param(P_STYLE), Rect::default());
        let (pw, ph, gx, gy) = (186, 76, 6, 6);
        for i in 0..N_STYLES {
            let r = Rect { x: 16 + (i as i32 % 4) * (pw + gx), y: 52 + (i as i32 / 4) * (ph + gy), w: pw, h: ph };
            let on = i == cur;
            if on {
                c.gradient(r.x, r.y, r.w, r.h, 9.0, PINK, PINK_DK);
                c.rrect_line(r.x, r.y, r.w, r.h, 9.0, 2.0, mix(PINK, 0xFFFFFF, 0.5));
            } else {
                c.rrect(r.x, r.y, r.w, r.h, 9.0, PANEL_HI);
                c.rrect_line(r.x, r.y, r.w, r.h, 9.0, 1.5, EDGE);
            }
            if on && focused {
                Self::focus_ring(c, r);
            }
            c.text(STYLES[i].name, r.x + 8, r.y + 6, Fnt::M, 1, if on { INK } else { 0xE4DAFF }, -1);
            c.text(&format!("{}", i + 1), r.x + r.w - 8, r.y + 6, Fnt::S, 1, if on { INK } else { DIM }, 1);
            let tag: String = STYLES[i].tag.chars().take(30).collect();
            c.text(&tag, r.x + 8, r.y + 26, Fnt::S, 1, if on { 0xFFD7E8 } else { DIM }, -1);
            // thumbnail: two bars of where the syllables fall
            let tw = r.w - 16;
            for k in 0..32usize {
                let v = self.thumbs[i][k];
                let x = r.x + 8 + (k as i32 * tw) / 32;
                let base = r.y + r.h - 10;
                c.rect_a(x, base, (tw / 32 - 1).max(1), 2, if on { 0xFFFFFF } else { EDGE }, 0.5);
                if v > 0 {
                    let h = if v == 2 { 18 } else { 11 };
                    c.rect(x, base - h, (tw / 32 - 1).max(2), h, if on { INK } else if v == 2 { AMBER } else { PINK });
                }
            }
            self.zone(r, Hit::Pick(P_STYLE, i));
        }
        let st = &STYLES[cur];
        Self::panel(c, 16, 392, 768, 52);
        c.text(st.name, 28, 398, Fnt::M, 1, PINK, -1);
        c.text(&format!("~{} BPM", st.bpm), 772, 398, Fnt::M, 1, DIM, 1);
        let about = st.about;
        let (a, b) = about.split_at(split_at_space(about, 88));
        c.text(a, 28, 416, Fnt::S, 1, INK, -1);
        c.text(b.trim_start(), 28, 430, Fnt::S, 1, INK, -1);
    }

    // ---------------- VOICE ----------------
    fn voice_view(&mut self, c: &mut Canvas, f: &Frame) {
        let sh = f.sh;
        // voice type
        let cur = sh.pick(P_VOICE);
        let focused = self.reg(Act::Param(P_VOICE), Rect::default());
        for i in 0..4 {
            let r = Rect { x: 16 + i as i32 * 110, y: 52, w: 104, h: 44 };
            self.pill(c, r, VOICE_NAMES_UI[i], i == cur, PINK, Hit::Pick(P_VOICE, i));
            if i == cur && focused {
                Self::focus_ring(c, r);
            }
        }
        c.text(VOICE_ABOUT[cur], 16, 102, Fnt::S, 1, DIM, -1);
        // stack
        let cs = sh.pick(P_STACK);
        let focused = self.reg(Act::Param(P_STACK), Rect::default());
        for i in 0..3 {
            let r = Rect { x: 16 + i as i32 * 148, y: 118, w: 142, h: 38 };
            self.pill(c, r, STACKS[i], i == cs, CYAN, Hit::Pick(P_STACK, i));
            if i == cs && focused {
                Self::focus_ring(c, r);
            }
        }
        // dials
        let dials = [(P_SIZE, PINK), (P_MELODY, AMBER), (P_GLIDE, AMBER), (P_GRIT, RED), (P_BRIGHT, CYAN)];
        for (i, (p, col)) in dials.iter().enumerate() {
            self.dial(c, *p, Rect { x: 16 + i as i32 * 88, y: 164, w: 84, h: 98 }, sh, *col);
        }
        self.stepper(c, P_KEY, Rect { x: 16, y: 274, w: 216, h: 54 }, sh, LIME);
        self.stepper(c, P_SCALE, Rect { x: 240, y: 274, w: 200, h: 54 }, sh, LIME);
        c.text("MELODY pulls the contour toward the scale; GLIDE sets how fast", 16, 340, Fnt::S, 1, DIM, -1);
        c.text("the voice slides there (short = hard-tuned, long = a slur).", 16, 354, Fnt::S, 1, DIM, -1);
        c.text("This voice babbles vowels and consonants. It never says words.", 16, 376, Fnt::S, 1, DIM, -1);
        // vowel chart (F2 across, reversed; F1 down)
        let (cx, cy, cw, ch) = (462, 52, 322, 280);
        Self::panel(c, cx, cy, cw, ch);
        c.text("VOWEL CHART", cx + 10, cy + 6, Fnt::S, 1, DIM, -1);
        let fs = super::voice::VoiceParams { vtype: cur as u8, size: sh.n(P_SIZE), ..super::voice::VoiceParams::plain() }.fscale();
        let to = |f1: f32, f2: f32| -> (f32, f32) {
            let x = cx as f32 + 24.0 + (1.0 - ((f2 / fs) - 700.0) / 1800.0).clamp(0.0, 1.0) * (cw as f32 - 48.0);
            let y = cy as f32 + 30.0 + (((f1 / fs) - 220.0) / 560.0).clamp(0.0, 1.0) * (ch as f32 - 56.0);
            (x, y)
        };
        let names = ["ah", "eh", "ee", "oh", "oo", "ae", "uh", "er", "ih", "aw"];
        for (i, v) in VOWELS.iter().enumerate() {
            let (x, y) = to(v[0] * fs, v[1] * fs);
            c.circle(x, y, 4.0, EDGE);
            c.text(names[i], x as i32 + 7, y as i32 - 6, Fnt::S, 1, DIM, -1);
        }
        let live = f.sh.voicing.get();
        let (x, y) = to(f.sh.f1.get(), f.sh.f2.get());
        c.circle_a(x, y, 11.0, PINK, 0.25 + 0.5 * live.clamp(0.0, 1.0));
        c.circle(x, y, 5.0, mix(PINK_DK, PINK, live.clamp(0.0, 1.0)));
        // output meter
        let pk = f.sh.out_peak.get().clamp(0.0, 1.0);
        c.rrect(cx, cy + ch + 10, cw, 14, 5.0, 0x120C20);
        c.rrect(cx, cy + ch + 10, ((cw as f32 * pk) as i32).max(6), 14, 5.0, if pk > 0.95 { RED } else { LIME });
        c.text("VOICE LEVEL", cx, cy + ch + 28, Fnt::S, 1, DIM, -1);
    }

    // ---------------- OUT ----------------
    fn out_view(&mut self, c: &mut Canvas, f: &Frame) {
        let sh = f.sh;
        Self::panel(c, 16, 52, 768, 310);
        for i in 0..N_OUT {
            let y = 58 + i as i32 * 30;
            let name = OUT_NAMES[i].trim_start_matches("Emcee: ");
            let gate = OUT_IS_GATE[i];
            c.text(name, 28, y + 6, Fnt::M, 1, INK, -1);
            c.text(if gate { "GATE" } else { "CV" }, 160, y + 8, Fnt::S, 1, if gate { PINK } else { CYAN }, -1);
            // trace
            let (tx, tw, th) = (204, 300, 22);
            c.rrect(tx, y + 1, tw, th, 4.0, 0x120C20);
            for k in 0..SCOPE_N {
                let idx = (self.scope_pos + k) % SCOPE_N;
                let v = self.scope[i][idx].clamp(0.0, 1.0);
                if v > 0.01 {
                    let x = tx + 2 + (k as i32 * (tw - 4)) / SCOPE_N as i32;
                    let hgt = ((th - 4) as f32 * v) as i32 + 1;
                    c.rect(x, y + th - 1 - hgt, ((tw - 4) / SCOPE_N as i32).max(2), hgt, if gate { PINK } else { CYAN });
                }
            }
            let v = f.out[i];
            c.circle(520.0, y as f32 + 12.0, 6.0, mix(PANEL_HI, if gate { PINK } else { CYAN }, v.clamp(0.0, 1.0)));
            c.text(OUT_ABOUT[i], 536, y + 8, Fnt::S, 1, DIM, -1);
        }
        // controls
        let r = Rect { x: 16, y: 370, w: 250, h: 40 };
        let focused = self.reg(Act::Param(P_LEVEL), r);
        Self::panel(c, r.x, r.y, r.w, r.h);
        if focused {
            Self::focus_ring(c, r);
        }
        let n = sh.n(P_LEVEL);
        c.text("LEVEL", r.x + 10, r.y + 6, Fnt::S, 1, DIM, -1);
        c.text(&show(P_LEVEL, n), r.x + r.w - 10, r.y + 6, Fnt::S, 1, LIME, 1);
        c.rrect(r.x + 10, r.y + 24, r.w - 20, 10, 5.0, 0x120C20);
        c.rrect(r.x + 10, r.y + 24, (((r.w - 20) as f32 * n) as i32).max(8), 10, 5.0, LIME);
        self.zone(r, Hit::Slide(P_LEVEL, r.x + 10, r.w - 20));
        self.toggle(c, P_SPEAK, Rect { x: 276, y: 370, w: 120, h: 40 }, sh, "VOICE");
        self.toggle(c, P_SYNC, Rect { x: 404, y: 370, w: 140, h: 40 }, sh, "SYNC");
        self.seg(c, P_NOTES, Rect { x: 552, y: 370, w: 232, h: 40 }, sh, AMBER);
        // route
        let r = Rect { x: 16, y: 414, w: 520, h: 36 };
        let focused = self.reg(Act::Route, r);
        if focused {
            Self::focus_ring(c, r);
        }
        Self::panel(c, r.x, r.y, r.w, r.h);
        c.text("NOTES TO", r.x + 10, r.y + 12, Fnt::S, 1, DIM, -1);
        c.text(&f.route, r.x + 90, r.y + 10, Fnt::M, 1, AMBER, -1);
        c.text("<   >", r.x + r.w - 10, r.y + 10, Fnt::M, 1, DIM, 1);
        self.zone(Rect { x: r.x, y: r.y, w: r.w / 2, h: r.h }, Hit::RouteStep(-1));
        self.zone(Rect { x: r.x + r.w / 2, y: r.y, w: r.w / 2, h: r.h }, Hit::RouteStep(1));
        c.text("MOD IN: Density Grit Transpose Reseed", 548, 428, Fnt::S, 1, DIM, -1);
    }

    fn toggle(&mut self, c: &mut Canvas, p: usize, r: Rect, sh: &Shared, label: &str) {
        let focused = self.reg(Act::Param(p), r);
        let on = sh.pick(p) == 1;
        c.rrect(r.x, r.y, r.w, r.h, 8.0, if on { PINK_DK } else { PANEL_HI });
        c.rrect_line(r.x, r.y, r.w, r.h, 8.0, 1.5, if on { PINK } else { EDGE });
        if focused {
            Self::focus_ring(c, r);
        }
        c.text(label, r.x + r.w / 2, r.y + 5, Fnt::S, 1, DIM, 0);
        c.text(&show(p, sh.n(p)), r.x + r.w / 2, r.y + 21, Fnt::M, 1, INK, 0);
        self.zone(r, Hit::Toggle(p));
    }
}

const VOICE_NAMES_UI: [&str; 4] = super::voice::VOICE_NAMES;

fn split_at_space(s: &str, max: usize) -> usize {
    if s.len() <= max {
        return s.len();
    }
    s[..max].rfind(' ').unwrap_or(max)
}
