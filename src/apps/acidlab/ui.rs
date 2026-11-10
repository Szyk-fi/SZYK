//! ACID LAB's self-drawn 800x480 picture and its touch zones: BASS 1, BASS 2 and DRUMS (step grids with the
//! pattern chooser, the step editor, knobs and pattern tools), MIX (four strips), FX (delay, drive, compressor,
//! limiter) and SONG (the section list). Everything runs on the UI thread; `paint` rebuilds the touch zones and the
//! list of focusable items as it draws, so what is drawn and what answers a touch cannot drift apart.

use super::drums::{NV, VOICE_NAMES, VOICE_SHORT};
use super::engine::*;
use super::params::*;
use super::pattern::*;
use crate::apps::pedalboard::canvas::*;
use std::f32::consts::PI;
use std::sync::atomic::Ordering::Relaxed;

pub const PW: usize = 800;
pub const PH: usize = 480;

pub mod col {
    pub const BG0: u32 = 0x0B0C10;
    pub const BG1: u32 = 0x14161D;
    pub const PANEL: u32 = 0x1B1E27;
    pub const PANEL_HI: u32 = 0x2A2F3D;
    pub const EDGE: u32 = 0x3E4558;
    pub const INK: u32 = 0xEEF0F6;
    pub const DIM: u32 = 0x8F96AB;
    pub const ACID: u32 = 0xC8F23A;
    pub const ACID_DK: u32 = 0x5F7A14;
    pub const ORANGE: u32 = 0xFF8C2E;
    pub const MAGENTA: u32 = 0xFF4A94;
    pub const CYAN: u32 = 0x40E0EA;
    pub const RED: u32 = 0xFF4D4D;
}
use col::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Bass1,
    Bass2,
    Drums,
    Mix,
    Fx,
    Song,
}
impl View {
    pub const ALL: [View; 6] = [View::Bass1, View::Bass2, View::Drums, View::Mix, View::Fx, View::Song];
    pub fn name(self) -> &'static str {
        match self {
            View::Bass1 => "BASS 1",
            View::Bass2 => "BASS 2",
            View::Drums => "DRUMS",
            View::Mix => "MIX",
            View::Fx => "FX",
            View::Song => "SONG",
        }
    }
    pub fn next(self) -> View {
        View::ALL[(View::ALL.iter().position(|v| *v == self).unwrap() + 1) % 6]
    }
    pub fn color(self) -> u32 {
        match self {
            View::Bass1 => ACID,
            View::Bass2 => CYAN,
            View::Drums => ORANGE,
            View::Mix => INK,
            View::Fx => MAGENTA,
            View::Song => ACID,
        }
    }
    /// 0, 1 or 2 for the three pattern parts; None for the other views.
    pub fn part(self) -> Option<usize> {
        match self {
            View::Bass1 => Some(0),
            View::Bass2 => Some(1),
            View::Drums => Some(2),
            _ => None,
        }
    }
}

/// Something the D-pad and the knobs can sit on.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    Param(usize),
    /// the note of the selected step
    Note,
    Route(usize),
    SongField,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Op {
    NoteDown,
    NoteUp,
    OctDown,
    OctUp,
    Accent,
    Slide,
    Tie,
    Rest,
    VoiceDown,
    VoiceUp,
    StepOn,
    Flam,
    Audition,
    Copy,
    Paste,
    Clear,
    ShiftLeft,
    ShiftRight,
    Random,
    Mutate,
    Undo,
    XposeDown,
    XposeUp,
    LenDown,
    LenUp,
    Page,
    Rec,
    SongAdd,
    SongInsert,
    SongDelete,
    SongDup,
    SongPlayFrom,
    SongLoop,
    SongLoopA,
    SongLoopB,
    FieldDown,
    FieldUp,
    ScrollUp,
    ScrollDown,
}

/// What a touch zone does.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    Tab(View),
    Play,
    TempoStep(i32),
    TempoDrag,
    Mode,
    Presets,
    Bank(usize),
    Slot(usize),
    Cell(usize),
    DrumCell(usize, usize),
    DrumVoice(usize),
    Dial(usize),
    Fader(usize),
    Pick(usize, usize),
    Toggle(usize),
    Op(Op),
    Route(usize),
    SongCell(usize, usize),
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Rect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x, y, w, h }
    }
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
    pub routes: [String; 3],
    pub can_undo: bool,
    pub has_clip: bool,
    pub secs: f32,
    pub status: &'a str,
}

pub struct Ui {
    pub view: View,
    /// selected step of each part
    pub cursor: [usize; 3],
    pub page: usize,
    pub voice: usize,
    pub focus: usize,
    pub items: Vec<Act>,
    pub zones: Vec<Zone>,
    pub song_row: usize,
    pub song_field: usize,
    pub song_scroll: usize,
    pub rec: bool,
    pub flash: f32,
}

const SONG_ROWS: usize = 8;

impl Ui {
    pub fn new() -> Ui {
        Ui { view: View::Bass1, cursor: [0; 3], page: 0, voice: 0, focus: 0, items: Vec::new(), zones: Vec::new(), song_row: 0, song_field: 0, song_scroll: 0, rec: false, flash: 0.0 }
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<Zone> {
        self.zones.iter().rev().find(|z| z.r.has(x, y)).copied()
    }

    fn zone(&mut self, r: Rect, hit: Hit) {
        self.zones.push(Zone { r, hit });
    }
    fn reg(&mut self, act: Act) -> bool {
        self.items.push(act);
        self.items.len() - 1 == self.focus
    }

    // ---- widgets
    fn panel(c: &mut Canvas, r: Rect, accent: u32) {
        c.rrect(r.x, r.y, r.w, r.h, 8.0, PANEL);
        c.rrect_line(r.x, r.y, r.w, r.h, 8.0, 1.5, mix(EDGE, accent, 0.18));
    }

    fn button(&mut self, c: &mut Canvas, r: Rect, text: &str, on: bool, color: u32, hit: Hit) {
        if on {
            c.gradient(r.x, r.y, r.w, r.h, 7.0, color, mix(color, 0x000000, 0.45));
        } else {
            c.rrect(r.x, r.y, r.w, r.h, 7.0, PANEL_HI);
            c.rrect_line(r.x, r.y, r.w, r.h, 7.0, 1.2, EDGE);
        }
        let tc = if on { BG0 } else { INK };
        let f = if text.chars().count() as i32 * Fnt::M.cw() + 8 <= r.w { Fnt::M } else { Fnt::S };
        c.text(text, r.x + r.w / 2, r.y + (r.h - f.ch()) / 2, f, 1, tc, 0);
        self.zone(r, hit);
    }

    /// A vector knob: track, value arc, cap and pointer, with the label under it and the value below that.
    fn knob(&mut self, c: &mut Canvas, cell: Rect, p: usize, sh: &Shared, color: u32, r: f32) {
        let norm = sh.n(p);
        let cx = (cell.x + cell.w / 2) as f32;
        let cy = cell.y as f32 + r + 6.0;
        let focused = self.reg(Act::Param(p));
        if focused {
            c.rrect_line(cell.x, cell.y, cell.w, cell.h, 8.0, 2.0, CYAN);
        }
        let (a0, a1) = (-0.75 * PI, 0.75 * PI);
        c.circle(cx, cy, r + 4.0, BG1);
        c.arc(cx, cy, r, 4.0, a0, a1, EDGE);
        if norm > 0.01 {
            c.arc(cx, cy, r, 4.0, a0, a0 + (a1 - a0) * norm, color);
        }
        c.circle(cx, cy, r - 6.0, PANEL_HI);
        c.circle(cx - 2.0, cy - 3.0, r - 10.0, mix(PANEL_HI, INK, 0.07));
        let a = a0 + (a1 - a0) * norm;
        c.line(cx + a.sin() * (r * 0.25), cy - a.cos() * (r * 0.25), cx + a.sin() * (r - 7.0), cy - a.cos() * (r - 7.0), 2.6, INK);
        let ly = cy as i32 + r as i32 + 6;
        let short = short_label(p);
        c.text(&short.to_uppercase(), cx as i32, ly, Fnt::S, 1, if focused { INK } else { DIM }, 0);
        c.text(&show(p, norm), cx as i32, ly + 13, Fnt::S, 1, color, 0);
        self.zone(cell, Hit::Dial(p));
    }

    fn header(&mut self, c: &mut Canvas, f: &Frame) {
        let sh = f.sh;
        let playing = sh.clock.running();
        self.button(c, Rect::new(8, 4, 88, 38), if playing { "STOP" } else { "PLAY" }, playing, ACID, Hit::Play);
        self.button(c, Rect::new(102, 4, 38, 38), "-", false, ACID, Hit::TempoStep(-1));
        let tb = Rect::new(144, 4, 104, 38);
        c.rrect(tb.x, tb.y, tb.w, tb.h, 7.0, BG1);
        c.rrect_line(tb.x, tb.y, tb.w, tb.h, 7.0, 1.2, EDGE);
        c.text(&format!("{:.1}", sh.tempo()), tb.x + tb.w / 2, tb.y + 5, Fnt::L, 1, ACID, 0);
        c.text("BPM", tb.x + tb.w / 2, tb.y + 27, Fnt::S, 1, DIM, 0);
        self.zone(tb, Hit::TempoDrag);
        self.button(c, Rect::new(252, 4, 38, 38), "+", false, ACID, Hit::TempoStep(1));
        self.button(c, Rect::new(298, 4, 104, 38), if sh.is_song() { "SONG" } else { "PATTERN" }, sh.is_song(), MAGENTA, Hit::Mode);
        self.button(c, Rect::new(408, 4, 66, 38), "PRESETS", false, ORANGE, Hit::Presets);
        // title and the master meter
        c.text("ACID LAB", 484, 6, Fnt::L, 1, ACID, -1);
        let pk = sh.out_peak.get().clamp(0.0, 1.0);
        let mx = 642;
        c.text("OUT", mx, 4, Fnt::S, 1, DIM, -1);
        c.rrect(mx, 18, 148, 8, 3.0, BG1);
        let w = (pk * 148.0) as i32;
        if w > 2 {
            c.rrect(mx, 18, w, 8, 3.0, if pk > 0.95 { RED } else { ACID });
        }
        let gr = (sh.gr_db.get() / 12.0).clamp(0.0, 1.0);
        c.text("GR", mx, 30, Fnt::S, 1, DIM, -1);
        c.rrect(mx + 18, 32, 130, 6, 3.0, BG1);
        if gr > 0.02 {
            c.rrect(mx + 18, 32, (gr * 130.0) as i32, 6, 3.0, MAGENTA);
        }
        // tabs
        let tw = 784 / 6;
        for (i, v) in View::ALL.iter().enumerate() {
            let r = Rect::new(8 + i as i32 * tw, 48, tw - 4, 34);
            self.button(c, r, v.name(), self.view == *v, v.color(), Hit::Tab(*v));
        }
    }

    fn pattern_row(&mut self, c: &mut Canvas, f: &Frame, part: usize, color: u32) {
        let sh = f.sh;
        let cur = sh.cur_pat(part);
        let y = 88;
        c.text("PAT", 8, y + 4, Fnt::S, 1, DIM, -1);
        c.text(&pat_name(cur), 8, y + 17, Fnt::M, 1, color, -1);
        for i in 0..N_BANK {
            let r = Rect::new(46 + i as i32 * 36, y, 34, 34);
            let used = (0..N_SLOT).any(|s| !sh.pats.is_empty(part, i * N_SLOT + s));
            self.button(c, r, &((b'A' + i as u8) as char).to_string(), cur / N_SLOT == i, color, Hit::Bank(i));
            if used && cur / N_SLOT != i {
                c.circle((r.x + r.w - 6) as f32, (r.y + 6) as f32, 2.5, color);
            }
        }
        for i in 0..N_SLOT {
            let r = Rect::new(344 + i as i32 * 36, y, 34, 34);
            let pi = (cur / N_SLOT) * N_SLOT + i;
            let used = !sh.pats.is_empty(part, pi);
            self.button(c, r, &(i + 1).to_string(), cur % N_SLOT == i, color, Hit::Slot(i));
            if used && cur % N_SLOT != i {
                c.circle((r.x + r.w - 6) as f32, (r.y + 6) as f32, 2.5, color);
            }
        }
        if part < 2 {
            self.button(c, Rect::new(640, y, 80, 34), WAVES[sh.pick(bass_p(part, B_WAVE)).min(1)], false, color, Hit::Toggle(bass_p(part, B_WAVE)));
        }
        c.text(&format!("LEN {}", sh.pats.len(part, cur)), 728, y + 11, Fnt::M, 1, INK, -1);
    }

    fn tools(&mut self, c: &mut Canvas, f: &Frame, part: usize, color: u32, y1: i32, y2: i32) {
        let sh = f.sh;
        let cur = sh.cur_pat(part);
        let tool = |s: &mut Ui, c: &mut Canvas, i: i32, y: i32, t: &str, on: bool, op: Op| {
            s.button(c, Rect::new(8 + i * 98, y, 94, 34), t, on, color, Hit::Op(op));
        };
        tool(self, c, 0, y1, "COPY", false, Op::Copy);
        tool(self, c, 1, y1, if f.has_clip { "PASTE" } else { "PASTE -" }, false, Op::Paste);
        tool(self, c, 2, y1, "CLEAR", false, Op::Clear);
        tool(self, c, 3, y1, "SHIFT <", false, Op::ShiftLeft);
        tool(self, c, 4, y1, "SHIFT >", false, Op::ShiftRight);
        tool(self, c, 5, y1, "RANDOM", false, Op::Random);
        tool(self, c, 6, y1, "MUTATE", false, Op::Mutate);
        tool(self, c, 7, y1, if f.can_undo { "UNDO" } else { "UNDO -" }, false, Op::Undo);
        let n = sh.pats.len(part, cur);
        tool(self, c, 0, y2, "LEN -", false, Op::LenDown);
        tool(self, c, 1, y2, "LEN +", false, Op::LenUp);
        tool(self, c, 2, y2, if n > 16 { if self.page == 0 { "PAGE 1/2" } else { "PAGE 2/2" } } else { "PAGE 1/1" }, n > 16, Op::Page);
        if part < 2 {
            tool(self, c, 3, y2, "XPOSE -", false, Op::XposeDown);
            tool(self, c, 4, y2, "XPOSE +", false, Op::XposeUp);
            c.text(&format!("{:+}", sh.pats.xpose(part, cur)), 8 + 4 * 98 + 47, y2 + 36, Fnt::S, 1, color, 0);
        }
        tool(self, c, 5, y2, "REC", self.rec, Op::Rec);
        c.text(f.status, 8 + 6 * 98, y2 + 8, Fnt::M, 1, if f.status.is_empty() { DIM } else { INK }, -1);
    }

    // ---- the three pattern views
    fn bass_view(&mut self, c: &mut Canvas, f: &Frame, b: usize) {
        let sh = f.sh;
        let color = View::ALL[b].color();
        let cur = sh.cur_pat(b);
        let len = sh.pats.len(b, cur);
        self.pattern_row(c, f, b, color);
        // the step grid
        let playing_here = sh.clock.running() && sh.play_pat[b].load(Relaxed) as usize == cur;
        let head = sh.step[b].load(Relaxed);
        let (gx, gy, cw, chh) = (16, 128, 48, 78);
        let sel = self.cursor[b].min(len.saturating_sub(1)).min(MAX_STEPS - 1);
        for col_i in 0..PAGE {
            let s = self.page * PAGE + col_i;
            let r = Rect::new(gx + col_i as i32 * cw, gy, cw - 2, chh);
            let in_len = s < len;
            let st = sh.pats.bass(b, cur, s);
            let base = if !in_len { BG1 } else if col_i % 4 < 2 { PANEL } else { mix(PANEL, PANEL_HI, 0.6) };
            c.rrect(r.x, r.y, r.w, r.h, 6.0, base);
            if in_len && st.kind == Kind::Note {
                c.rrect(r.x, r.y + 18, r.w, 34, 4.0, mix(base, color, 0.55));
            } else if in_len && st.kind == Kind::Tie {
                c.rrect(r.x, r.y + 28, r.w, 14, 4.0, mix(base, color, 0.3));
            }
            c.text(&format!("{}", s + 1), r.x + r.w / 2, r.y + 3, Fnt::S, 1, if in_len { DIM } else { EDGE }, 0);
            if in_len {
                match st.kind {
                    Kind::Note => {
                        c.text(&note_name(st.note), r.x + r.w / 2, r.y + 27, Fnt::M, 1, BG0, 0);
                        // pitch bar
                        let h = ((st.note.saturating_sub(NOTE_LO)) as f32 / (NOTE_HI - NOTE_LO) as f32 * 14.0) as i32 + 2;
                        c.rect(r.x + 4, r.y + r.h - 6 - h, 4, h, color);
                    }
                    Kind::Tie => c.text("TIE", r.x + r.w / 2, r.y + 30, Fnt::S, 1, INK, 0),
                    Kind::Rest => c.text("-", r.x + r.w / 2, r.y + 27, Fnt::M, 1, EDGE, 0),
                }
                if st.kind == Kind::Note {
                    if st.accent {
                        c.circle((r.x + r.w - 10) as f32, (r.y + r.h - 14) as f32, 5.0, RED);
                        c.text("A", r.x + r.w - 10, r.y + r.h - 20, Fnt::S, 1, INK, 0);
                    }
                    if st.slide {
                        let (x0, y0) = (r.x as f32 + 14.0, (r.y + r.h - 14) as f32);
                        c.line(x0, y0, x0 + 12.0, y0, 2.4, CYAN);
                        c.line(x0 + 7.0, y0 - 5.0, x0 + 12.0, y0, 2.4, CYAN);
                        c.line(x0 + 7.0, y0 + 5.0, x0 + 12.0, y0, 2.4, CYAN);
                    }
                }
            }
            if in_len && playing_here && head == s as u32 {
                c.rrect(r.x, r.y, r.w, 5, 2.0, ACID);
                c.rrect_line(r.x, r.y, r.w, r.h, 6.0, 2.0, ACID);
            }
            if s == sel {
                c.rrect_line(r.x - 1, r.y - 1, r.w + 2, r.h + 2, 7.0, 2.5, CYAN);
            }
            if in_len {
                self.zone(r, Hit::Cell(s));
            }
        }
        // the step editor
        let ops = [("NOTE -", Op::NoteDown), ("NOTE +", Op::NoteUp), ("OCT -", Op::OctDown), ("OCT +", Op::OctUp), ("ACCENT", Op::Accent), ("SLIDE", Op::Slide), ("TIE", Op::Tie), ("REST", Op::Rest)];
        let st = sh.pats.bass(b, cur, sel);
        for (i, (t, op)) in ops.iter().enumerate() {
            let on = match op {
                Op::Accent => st.kind == Kind::Note && st.accent,
                Op::Slide => st.kind == Kind::Note && st.slide,
                Op::Tie => st.kind == Kind::Tie,
                Op::Rest => st.kind == Kind::Rest,
                _ => false,
            };
            self.button(c, Rect::new(16 + i as i32 * 96, 212, 92, 36), t, on, color, Hit::Op(*op));
        }
        self.items.clear();
        let _ = self.reg(Act::Note);
        // the knobs
        let kn = [B_CUT, B_RES, B_ENV, B_DEC, B_ACC, B_DIST, B_TUNE, B_SLIDE, B_LEVEL];
        for (i, off) in kn.iter().enumerate() {
            let cell = Rect::new(8 + i as i32 * 87, 254, 85, 100);
            self.knob(c, cell, bass_p(b, *off), sh, color, 24.0);
        }
        self.tools(c, f, b, color, 360, 398);
    }

    fn drums_view(&mut self, c: &mut Canvas, f: &Frame) {
        let sh = f.sh;
        let color = ORANGE;
        let cur = sh.cur_pat(2);
        let len = sh.pats.len(2, cur);
        self.pattern_row(c, f, 2, color);
        let playing_here = sh.clock.running() && sh.play_pat[2].load(Relaxed) as usize == cur;
        let head = sh.step[2].load(Relaxed);
        let (gx, gy, cw, rh) = (96, 126, 43, 15);
        let sel = self.cursor[2].min(len.saturating_sub(1));
        for v in 0..NV {
            let y = gy + v as i32 * rh;
            let on_row = v == self.voice;
            let lr = Rect::new(8, y, 86, rh - 1);
            c.rect(lr.x, lr.y, lr.w, lr.h, if on_row { mix(PANEL_HI, color, 0.4) } else { PANEL });
            c.text(VOICE_NAMES[v], lr.x + 4, lr.y, Fnt::M, 1, if on_row { INK } else { DIM }, -1);
            self.zone(lr, Hit::DrumVoice(v));
            for col_i in 0..PAGE {
                let s = self.page * PAGE + col_i;
                let r = Rect::new(gx + col_i as i32 * cw, y, cw - 2, rh - 1);
                let in_len = s < len;
                let h = sh.pats.hit(cur, s, v);
                let base = if !in_len { BG1 } else if col_i % 4 < 2 { PANEL } else { mix(PANEL, PANEL_HI, 0.7) };
                c.rect(r.x, r.y, r.w, r.h, base);
                if h.on && in_len {
                    c.rect(r.x + 1, r.y + 1, r.w - 2, r.h - 2, if h.accent { RED } else { color });
                    if h.flam {
                        c.rect(r.x + 1, r.y + 1, 6, r.h - 2, INK);
                    }
                }
                if in_len && playing_here && head == s as u32 {
                    c.rect_a(r.x, r.y, r.w, r.h, ACID, 0.25);
                }
                if in_len && s == sel && v == self.voice {
                    c.rrect_line(r.x - 1, r.y - 1, r.w + 2, r.h + 2, 2.0, 2.0, CYAN);
                }
                if in_len {
                    self.zone(r, Hit::DrumCell(v, s));
                }
            }
        }
        // step editor
        let y = gy + NV as i32 * rh + 4;
        let hit = sh.pats.hit(cur, sel, self.voice);
        self.button(c, Rect::new(8, y, 40, 34), "<", false, color, Hit::Op(Op::VoiceDown));
        c.rrect(52, y, 120, 34, 7.0, BG1);
        c.text(VOICE_NAMES[self.voice], 112, y + 9, Fnt::M, 1, color, 0);
        self.button(c, Rect::new(176, y, 40, 34), ">", false, color, Hit::Op(Op::VoiceUp));
        self.button(c, Rect::new(224, y, 100, 34), "STEP", hit.on, color, Hit::Op(Op::StepOn));
        self.button(c, Rect::new(330, y, 100, 34), "ACCENT", hit.on && hit.accent, color, Hit::Op(Op::Accent));
        self.button(c, Rect::new(436, y, 100, 34), "FLAM", hit.on && hit.flam, color, Hit::Op(Op::Flam));
        self.button(c, Rect::new(542, y, 100, 34), "HEAR", false, color, Hit::Op(Op::Audition));
        self.button(c, Rect::new(648, y, 70, 34), super::drums::KIT_NAMES[sh.kit()], false, color, Hit::Toggle(G_KIT));
        c.text(&format!("{} {}", VOICE_SHORT[self.voice], sel + 1), 726, y + 9, Fnt::M, 1, DIM, -1);
        self.items.clear();
        let v = self.voice;
        let kn = [voice_p(v, V_TUNE), voice_p(v, V_DECAY), voice_p(v, V_LEVEL), G_DACC, D_LEVEL, D_SEND1];
        for (i, p) in kn.iter().enumerate() {
            let cell = Rect::new(8 + i as i32 * 130, y + 38, 126, 64);
            // a short row of knobs: label to the right of a small dial
            self.knob_row(c, cell, *p, sh, color);
        }
        self.tools(c, f, 2, color, 398, 436);
    }

    /// A small knob with its label and value beside it (for crowded rows).
    fn knob_row(&mut self, c: &mut Canvas, cell: Rect, p: usize, sh: &Shared, color: u32) {
        let norm = sh.n(p);
        let (cx, cy, r) = ((cell.x + 24) as f32, (cell.y + 22) as f32, 17.0);
        let focused = self.reg(Act::Param(p));
        if focused {
            c.rrect_line(cell.x, cell.y, cell.w, 46, 8.0, 2.0, CYAN);
        }
        let (a0, a1) = (-0.75 * PI, 0.75 * PI);
        c.circle(cx, cy, r + 3.0, BG1);
        c.arc(cx, cy, r, 3.5, a0, a1, EDGE);
        if norm > 0.01 {
            c.arc(cx, cy, r, 3.5, a0, a0 + (a1 - a0) * norm, color);
        }
        c.circle(cx, cy, r - 5.0, PANEL_HI);
        let a = a0 + (a1 - a0) * norm;
        c.line(cx + a.sin() * 3.0, cy - a.cos() * 3.0, cx + a.sin() * (r - 5.0), cy - a.cos() * (r - 5.0), 2.2, INK);
        let l = short_label(p);
        c.text(&l.to_uppercase(), cell.x + 48, cell.y + 6, Fnt::S, 1, if focused { INK } else { DIM }, -1);
        c.text(&show(p, norm), cell.x + 48, cell.y + 22, Fnt::M, 1, color, -1);
        self.zone(Rect::new(cell.x, cell.y, cell.w, 46), Hit::Dial(p));
    }

    // ---- mix
    fn mix_view(&mut self, c: &mut Canvas, f: &Frame) {
        let sh = f.sh;
        self.items.clear();
        let names = ["BASS 1", "BASS 2", "DRUMS"];
        let cols = [ACID, CYAN, ORANGE];
        for p in 0..3 {
            let x = 8 + p as i32 * 196;
            let r = Rect::new(x, 88, 192, 296);
            Self::panel(c, r, cols[p]);
            c.text(names[p], x + 10, 94, Fnt::M, 1, cols[p], -1);
            let (lvl, pan, s1, s2, mute, solo) = if p < 2 {
                (bass_p(p, B_LEVEL), Some(bass_p(p, B_PAN)), bass_p(p, B_SEND1), bass_p(p, B_SEND2), bass_p(p, B_MUTE), bass_p(p, B_SOLO))
            } else {
                (D_LEVEL, None, D_SEND1, D_SEND2, D_MUTE, D_SOLO)
            };
            // fader
            let fr = Rect::new(x + 14, 116, 44, 200);
            self.fader(c, fr, lvl, sh, cols[p]);
            // meter
            let m = sh.meter[p].get().clamp(0.0, 1.0);
            c.rrect(x + 66, 116, 10, 200, 3.0, BG1);
            let mh = (m * 200.0) as i32;
            if mh > 2 {
                c.rrect(x + 66, 116 + 200 - mh, 10, mh, 3.0, if m > 0.9 { RED } else { cols[p] });
            }
            c.text(&show(lvl, sh.n(lvl)), x + 36, 322, Fnt::S, 1, cols[p], 0);
            // pan and sends
            if let Some(pp) = pan {
                self.knob_row(c, Rect::new(x + 84, 116, 104, 46), pp, sh, cols[p]);
            } else {
                c.text("KIT", x + 88, 124, Fnt::S, 1, DIM, -1);
                self.button(c, Rect::new(x + 88, 136, 96, 26), super::drums::KIT_NAMES[sh.kit()], false, cols[p], Hit::Toggle(G_KIT));
            }
            self.knob_row(c, Rect::new(x + 84, 172, 104, 46), s1, sh, cols[p]);
            self.knob_row(c, Rect::new(x + 84, 228, 104, 46), s2, sh, cols[p]);
            self.button(c, Rect::new(x + 84, 280, 50, 34), "MUTE", sh.on(mute), RED, Hit::Toggle(mute));
            self.button(c, Rect::new(x + 138, 280, 50, 34), "SOLO", sh.on(solo), ACID, Hit::Toggle(solo));
            // where its notes go
            let rr = Rect::new(x + 8, 342, 176, 36);
            let foc = self.reg(Act::Route(p));
            c.rrect(rr.x, rr.y, rr.w, rr.h, 7.0, BG1);
            c.rrect_line(rr.x, rr.y, rr.w, rr.h, 7.0, if foc { 2.0 } else { 1.0 }, if foc { CYAN } else { EDGE });
            c.text("PLAYS", rr.x + 6, rr.y + 3, Fnt::S, 1, DIM, -1);
            let lab: String = f.routes[p].chars().take(20).collect();
            c.text(&lab, rr.x + 6, rr.y + 17, Fnt::S, 1, INK, -1);
            self.zone(rr, Hit::Route(p));
        }
        // master
        let x = 8 + 3 * 196;
        let r = Rect::new(x, 88, 196 - 4, 296);
        Self::panel(c, r, INK);
        c.text("MASTER", x + 10, 94, Fnt::M, 1, INK, -1);
        self.fader(c, Rect::new(x + 14, 116, 44, 200), G_MASTER, sh, INK);
        let pk = sh.out_peak.get().clamp(0.0, 1.0);
        c.rrect(x + 66, 116, 10, 200, 3.0, BG1);
        let mh = (pk * 200.0) as i32;
        if mh > 2 {
            c.rrect(x + 66, 116 + 200 - mh, 10, mh, 3.0, if pk > 0.95 { RED } else { INK });
        }
        c.text(&show(G_MASTER, sh.n(G_MASTER)), x + 36, 322, Fnt::S, 1, INK, 0);
        c.text("GAIN RED", x + 88, 120, Fnt::S, 1, DIM, -1);
        let gr = (sh.gr_db.get() / 12.0).clamp(0.0, 1.0);
        c.rrect(x + 88, 136, 96, 10, 4.0, BG1);
        if gr > 0.02 {
            c.rrect(x + 88, 136, (gr * 96.0) as i32, 10, 4.0, MAGENTA);
        }
        c.text(&format!("{:.1} dB", sh.gr_db.get()), x + 88, 150, Fnt::S, 1, MAGENTA, -1);
        self.knob_row(c, Rect::new(x + 84, 172, 104, 46), G_GATE, sh, INK);
        self.knob_row(c, Rect::new(x + 84, 228, 104, 46), G_SWING, sh, INK);
        c.text(&format!("{:.0} BPM", sh.tempo()), x + 90, 290, Fnt::M, 1, ACID, -1);
        c.text(f.status, 8, 396, Fnt::M, 1, INK, -1);
    }

    fn fader(&mut self, c: &mut Canvas, r: Rect, p: usize, sh: &Shared, color: u32) {
        let focused = self.reg(Act::Param(p));
        let n = sh.n(p);
        c.rrect(r.x + r.w / 2 - 3, r.y, 6, r.h, 3.0, BG1);
        let ky = r.y + r.h - 14 - ((r.h - 28) as f32 * n) as i32;
        c.rrect(r.x + r.w / 2 - 3, ky, 6, r.y + r.h - ky, 3.0, mix(color, BG0, 0.4));
        c.gradient(r.x + 2, ky - 10, r.w - 4, 28, 6.0, mix(color, INK, 0.2), mix(color, BG0, 0.55));
        c.line((r.x + 6) as f32, (ky + 4) as f32, (r.x + r.w - 6) as f32, (ky + 4) as f32, 2.0, BG0);
        if focused {
            c.rrect_line(r.x - 3, r.y - 3, r.w + 6, r.h + 6, 8.0, 2.0, CYAN);
        }
        self.zone(r, Hit::Fader(p));
    }

    // ---- fx
    fn fx_view(&mut self, c: &mut Canvas, f: &Frame) {
        let sh = f.sh;
        self.items.clear();
        let panel = |c: &mut Canvas, r: Rect, t: &str, col: u32| {
            Self::panel(c, r, col);
            c.text(t, r.x + 10, r.y + 6, Fnt::M, 1, col, -1);
        };
        panel(c, Rect::new(8, 88, 480, 150), "DELAY  (tempo synced)", CYAN);
        let cur = sh.pick(F_DLY_TIME);
        for i in 0..8 {
            let r = Rect::new(18 + i as i32 * 57, 112, 54, 32);
            self.button(c, r, DLY_DIVS[i], cur == i, CYAN, Hit::Pick(F_DLY_TIME, i));
        }
        let _ = self.reg(Act::Param(F_DLY_TIME));
        for (i, p) in [F_DLY_FB, F_DLY_TONE, F_DLY_WIDTH, F_DLY_RET].iter().enumerate() {
            self.knob(c, Rect::new(16 + i as i32 * 118, 148, 110, 88), *p, sh, CYAN, 20.0);
        }
        panel(c, Rect::new(496, 88, 296, 150), "DRIVE BUS", MAGENTA);
        for (i, p) in [F_DRV_AMT, F_DRV_TONE, F_DRV_RET].iter().enumerate() {
            self.knob(c, Rect::new(504 + i as i32 * 94, 120, 90, 114), *p, sh, MAGENTA, 24.0);
        }
        panel(c, Rect::new(8, 246, 480, 150), "COMPRESSOR  (kick key)", ORANGE);
        for (i, p) in [F_CMP_THR, F_CMP_RATIO, F_CMP_SC, F_CMP_MAKEUP].iter().enumerate() {
            self.knob(c, Rect::new(16 + i as i32 * 118, 276, 110, 114), *p, sh, ORANGE, 24.0);
        }
        panel(c, Rect::new(496, 246, 296, 150), "LIMITER", ACID);
        self.knob(c, Rect::new(504, 276, 90, 114), F_LIM_CEIL, sh, ACID, 24.0);
        let lim = (1.0 - sh.out_peak.get()).clamp(0.0, 1.0);
        c.text("HEADROOM", 612, 284, Fnt::S, 1, DIM, -1);
        c.rrect(612, 300, 170, 12, 4.0, BG1);
        c.rrect(612, 300, (((1.0 - lim) * 170.0) as i32).max(2), 12, 4.0, if lim < 0.05 { RED } else { ACID });
        c.text(&format!("GR {:.1} dB", sh.gr_db.get()), 612, 322, Fnt::S, 1, MAGENTA, -1);
        c.text(f.status, 8, 404, Fnt::M, 1, INK, -1);
    }

    // ---- song
    fn song_view(&mut self, c: &mut Canvas, f: &Frame) {
        let sh = f.sh;
        self.items.clear();
        let n = sh.song.len();
        let playing_sec = sh.sec.load(Relaxed);
        let (la, lb) = sh.song.loop_range();
        let looping = sh.song.looping();
        Self::panel(c, Rect::new(8, 88, 560, 340), ACID);
        let heads = [("#", 48), ("BASS 1", 100), ("BASS 2", 100), ("DRUMS", 100), ("REPS", 90), ("TEMPO", 110)];
        let mut x = 14;
        for (t, w) in heads {
            c.text(t, x + w / 2, 96, Fnt::S, 1, DIM, 0);
            x += w;
        }
        if n == 0 {
            c.text("EMPTY SONG - PRESS ADD", 288, 250, Fnt::M, 1, DIM, 0);
        }
        for row in 0..SONG_ROWS {
            let i = self.song_scroll + row;
            if i >= n {
                break;
            }
            let s = sh.song.get(i);
            let y = 112 + row as i32 * 38;
            let is_play = playing_sec == i as u32 && sh.clock.running();
            let in_loop = looping && i >= la && i <= lb;
            c.rrect(12, y, 552, 36, 6.0, if is_play { mix(PANEL_HI, ACID, 0.35) } else if in_loop { mix(PANEL_HI, MAGENTA, 0.18) } else { PANEL_HI });
            let vals = [format!("{}", i + 1), pat_name(s.pats[0] as usize), pat_name(s.pats[1] as usize), pat_name(s.pats[2] as usize), format!("x{}", s.reps), if s.tempo == 0 { "-".to_string() } else { format!("{}", s.tempo) }];
            let mut x = 14;
            for (fi, (_, w)) in heads.iter().enumerate() {
                let r = Rect::new(x, y + 2, *w - 4, 32);
                let selected = i == self.song_row && fi > 0 && fi - 1 == self.song_field.min(4);
                if selected {
                    c.rrect_line(r.x, r.y, r.w, r.h, 6.0, 2.5, CYAN);
                }
                let colr = match fi {
                    1 => ACID,
                    2 => CYAN,
                    3 => ORANGE,
                    _ => INK,
                };
                c.text(&vals[fi], r.x + r.w / 2, r.y + 8, Fnt::M, 1, if is_play && fi == 0 { BG0 } else { colr }, 0);
                if fi > 0 {
                    self.zone(r, Hit::SongCell(i, fi - 1));
                } else {
                    self.zone(r, Hit::SongCell(i, 5));
                }
                x += w;
            }
            if is_play {
                c.text(">", 20, y + 10, Fnt::M, 1, BG0, -1);
            }
            if in_loop && i == la {
                c.text("L", 548, y + 10, Fnt::M, 1, MAGENTA, -1);
            }
            if in_loop && i == lb && lb != la {
                c.text("E", 548, y + 10, Fnt::M, 1, MAGENTA, -1);
            }
        }
        // controls
        let bx = 576;
        let ops = [("ADD", Op::SongAdd), ("INSERT", Op::SongInsert), ("DELETE", Op::SongDelete), ("DUPLICATE", Op::SongDup)];
        for (i, (t, op)) in ops.iter().enumerate() {
            self.button(c, Rect::new(bx + (i as i32 % 2) * 110, 88 + (i as i32 / 2) * 40, 104, 36), t, false, ACID, Hit::Op(*op));
        }
        self.button(c, Rect::new(bx, 172, 104, 40), "FIELD -", false, CYAN, Hit::Op(Op::FieldDown));
        self.button(c, Rect::new(bx + 110, 172, 104, 40), "FIELD +", false, CYAN, Hit::Op(Op::FieldUp));
        self.button(c, Rect::new(bx, 218, 214, 40), "PLAY FROM HERE", false, ACID, Hit::Op(Op::SongPlayFrom));
        self.button(c, Rect::new(bx, 264, 104, 36), "LOOP", looping, MAGENTA, Hit::Op(Op::SongLoop));
        self.button(c, Rect::new(bx + 110, 264, 50, 36), "A", false, MAGENTA, Hit::Op(Op::SongLoopA));
        self.button(c, Rect::new(bx + 164, 264, 50, 36), "B", false, MAGENTA, Hit::Op(Op::SongLoopB));
        self.button(c, Rect::new(bx, 306, 104, 36), "UP", false, INK, Hit::Op(Op::ScrollUp));
        self.button(c, Rect::new(bx + 110, 306, 104, 36), "DOWN", false, INK, Hit::Op(Op::ScrollDown));
        self.button(c, Rect::new(bx, 348, 214, 36), if sh.is_song() { "SONG MODE ON" } else { "SONG MODE OFF" }, sh.is_song(), MAGENTA, Hit::Mode);
        let fields = ["BASS 1", "BASS 2", "DRUMS", "REPS", "TEMPO"];
        let _ = self.reg(Act::SongField);
        c.text(&format!("SECTION {}/{}   FIELD {}", if n == 0 { 0 } else { self.song_row + 1 }, n, fields[self.song_field.min(4)]), 8, 436, Fnt::M, 1, DIM, -1);
        if sh.is_song() && sh.clock.running() && playing_sec != NONE {
            c.text(&format!("PLAYING {} REPEAT {}", playing_sec + 1, sh.rep.load(Relaxed) + 1), 400, 436, Fnt::M, 1, ACID, -1);
        }
        c.text(f.status, 8, 456, Fnt::M, 1, INK, -1);
    }

    pub fn paint(&mut self, c: &mut Canvas, f: &Frame) {
        self.zones.clear();
        let saved_focus_items = self.items.len();
        let _ = saved_focus_items;
        c.gradient(0, 0, PW as i32, PH as i32, 0.0, BG1, BG0);
        self.items.clear();
        self.header(c, f);
        match self.view {
            View::Bass1 => self.bass_view(c, f, 0),
            View::Bass2 => self.bass_view(c, f, 1),
            View::Drums => self.drums_view(c, f),
            View::Mix => self.mix_view(c, f),
            View::Fx => self.fx_view(c, f),
            View::Song => self.song_view(c, f),
        }
        if self.focus >= self.items.len() {
            self.focus = self.items.len().saturating_sub(1);
        }
    }
}

/// The label a knob shows: the part prefix dropped ("B1 Cutoff" -> "Cutoff").
pub fn short_label(p: usize) -> String {
    let l = &defs()[p].label;
    for pre in ["B1 ", "B2 ", "Drums ", "Drum ", "Dly ", "Drv ", "Cmp ", "Limit "] {
        if let Some(r) = l.strip_prefix(pre) {
            return r.to_string();
        }
    }
    if let Some((a, b)) = l.split_once(' ') {
        if VOICE_SHORT.contains(&a) {
            return b.to_string();
        }
    }
    l.clone()
}
