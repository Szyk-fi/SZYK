//! ACID LAB's self-drawn 800x480 picture and its touch zones: BASS 1, BASS 2 and DRUMS (a piano-roll or velocity grid with
//! the pattern chooser, the step editor, knobs and pattern tools), MIX (channel strips with meters and faders), FX (delay
//! taps, drive curve, compressor curve, limiter) and SONG (an arrangement timeline over the section list). Everything runs
//! on the UI thread; `paint` rebuilds the touch zones and the list of focusable items as it draws, so what is drawn and
//! what answers a touch cannot drift apart. The look (materials, knobs, meters) is in `skin.rs`, the logic behind the
//! live visuals in `widgets.rs`. The static art of each page (plates, engraving, scales) is drawn once and cached.

use super::drums::{NV, VOICE_NAMES, VOICE_SHORT};
use super::engine::*;
use super::params::*;
use super::pattern::*;
use super::skin::*;
use super::widgets::*;
use crate::apps::pedalboard::canvas::*;
use std::f32::consts::PI;
use std::sync::atomic::Ordering::Relaxed;

pub const PW: usize = 800;
pub const PH: usize = 480;

pub mod col {
    pub const BG0: u32 = 0x0A0B0F;
    pub const BG1: u32 = 0x12141A;
    pub const PANEL: u32 = 0x1A1D25;
    pub const PANEL_HI: u32 = 0x2B303C;
    pub const EDGE: u32 = 0x3E4558;
    pub const INK: u32 = 0xEEF0F6;
    pub const DIM: u32 = 0x9AA2B8;
    pub const ACID: u32 = 0xC8F23A;
    pub const ACID_DK: u32 = 0x5F7A14;
    pub const ORANGE: u32 = 0xFF8C2E;
    pub const MAGENTA: u32 = 0xFF4A94;
    pub const CYAN: u32 = 0x40E0EA;
    pub const RED: u32 = 0xFF4D4D;
    /// the ring that marks the selected or focused thing
    pub const FOCUS: u32 = 0xF4F6FF;
}
use col::*;

/// One identity colour per drum voice (the pad, its label chip and its row share it).
pub const VOICE_COL: [u32; NV] = [0xFF6B3D, 0xFFB02E, 0xFFD866, 0xFF5C8A, 0x5BE3C3, 0x3FB8E8, 0xB58CFF, 0x8C9EFF, 0xD7A8FF, 0x7FE0A0, 0x58C4C4, 0xFF9A6B];
/// One colour per pattern bank (A..H) for the song timeline.
pub const BANK_COL: [u32; 8] = [0xC8F23A, 0x40E0EA, 0xFF8C2E, 0xFF4A94, 0xB58CFF, 0x5BE3C3, 0xFFD866, 0x8CB4FF];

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
    fn index(self) -> usize {
        View::ALL.iter().position(|v| *v == self).unwrap_or(0)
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
    /// static art of each page, drawn once
    cache: Vec<Option<Vec<u8>>>,
    /// bar and held peak of Bass 1, Bass 2, Drums and the master output
    pub peaks: [PeakHold; 4],
    gr_hold: PeakHold,
    last_secs: f32,
    dt: f32,
    /// the filter envelope of each bass, followed from the playhead
    pub env: [EnvSim; 2],
    last_head: [u32; 2],
}

const SONG_ROWS: usize = 8;
/// geometry of the song timeline
const TL_X: i32 = 44;
const TL_W: i32 = 744;
const TL_LANE_Y: i32 = 108;
const TL_LANE_H: i32 = 20;
/// the filter display's glass
const FL_X: i32 = 14;
const FL_Y: i32 = 288;
const FL_W: i32 = 216;
const FL_H: i32 = 68;

/// x offset (0..w) of a frequency on the filter display's log axis, 30 Hz to 16 kHz.
fn filter_x(f: f32, w: i32) -> i32 {
    ((f.max(30.0) / 30.0).ln() / (16000.0f32 / 30.0).ln() * w as f32) as i32
}
/// y offset (0..h) of a level in dB on the filter display: +30 dB at the top, -36 dB at the bottom.
fn filter_y(db: f32, h: i32) -> i32 {
    (((30.0 - db) / 66.0).clamp(0.0, 1.0) * (h - 1) as f32) as i32
}
/// `filter_y` without the rounding down, for curves that are drawn anti-aliased.
fn filter_yf(db: f32, h: i32) -> f32 {
    ((30.0 - db) / 66.0).clamp(0.0, 1.0) * (h - 1) as f32
}

impl Ui {
    pub fn new() -> Ui {
        Ui {
            view: View::Bass1,
            cursor: [0; 3],
            page: 0,
            voice: 0,
            focus: 0,
            items: Vec::new(),
            zones: Vec::new(),
            song_row: 0,
            song_field: 0,
            song_scroll: 0,
            rec: false,
            flash: 0.0,
            cache: vec![None; 6],
            peaks: [PeakHold::default(); 4],
            gr_hold: PeakHold::default(),
            last_secs: 0.0,
            dt: 0.0,
            env: [EnvSim::default(); 2],
            last_head: [NONE; 2],
        }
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

    // ---------------------------------------------------------------- static art
    /// The page's static art: chassis, plates, engraving, scales. No state is read here.
    fn plates(c: &mut Canvas, view: View) {
        chassis(c);
        plate(c, 4, 2, 792, 46, 8.0, GRAPHITE, 0);
        recess(c, 6, 50, 788, 34, 7.0);
        engrave(c, "OUT", 618, 26, DIM, 1);
        match view {
            View::Bass1 | View::Bass2 | View::Drums => {
                let colr = view.color();
                if view == View::Drums {
                    recess(c, 4, 124, 792, 186, 6.0);
                    plate(c, 4, 346, 792, 50, 7.0, GRAPHITE, 0);
                } else {
                    recess(c, 6, 124, 788, 106, 6.0);
                    plate(c, 6, 268, 232, 104, 7.0, GRAPHITE, colr);
                    recess(c, FL_X, FL_Y, FL_W, FL_H, 4.0);
                    engrave(c, "FILTER RESPONSE", 16, 274, DIM, -1);
                    // log frequency grid: 100 Hz, 1 kHz, 10 kHz, and 12 dB steps
                    for (f, t) in [(100.0, "100"), (1000.0, "1K"), (10000.0, "10K")] {
                        let x = FL_X + filter_x(f, FL_W);
                        c.rect_a(x, FL_Y + 2, 1, FL_H - 4, WHITE, 0.08);
                        c.text(t, x, FL_Y + FL_H + 2, Fnt::S, 1, DIM, 0);
                    }
                    for db in [-24.0f32, -12.0, 0.0, 12.0, 24.0] {
                        c.rect_a(FL_X + 2, FL_Y + filter_y(db, FL_H), FL_W - 4, 1, WHITE, if db == 0.0 { 0.16 } else { 0.05 });
                    }
                    plate(c, 242, 268, 552, 104, 7.0, GRAPHITE, colr);
                }
            }
            View::Mix => {
                for p in 0..4 {
                    let x = 8 + p as i32 * 196;
                    let cl = [ACID, CYAN, ORANGE, INK][p];
                    plate(c, x, 88, 192, 368, 8.0, GRAPHITE, cl);
                    text_t(c, ["BASS 1", "BASS 2", "DRUMS", "MASTER"][p], x + 12, 98, Fnt::M, cl, -1, 1);
                    recess(c, x + 34, 118, 8, 264, 3.0);
                    for i in 0..=10 {
                        let ty = 130 + (236 * i) / 10;
                        let long = i % 5 == 0;
                        let len = if long { 10 } else { 6 };
                        c.rect_a(x + 28 - len, ty, len, 1, WHITE, 0.34);
                        c.rect_a(x + 48, ty, len, 1, WHITE, 0.34);
                    }
                    if p < 3 {
                        recess(c, x + 8, 416, 176, 36, 5.0);
                    }
                }
                engrave(c, "GAIN REDUCTION", 692, 120, DIM, -1);
            }
            View::Fx => {
                plate(c, 8, 88, 480, 168, 8.0, GRAPHITE, CYAN);
                plate(c, 496, 88, 296, 168, 8.0, GRAPHITE, MAGENTA);
                plate(c, 8, 262, 480, 190, 8.0, GRAPHITE, ORANGE);
                plate(c, 496, 262, 296, 190, 8.0, GRAPHITE, ACID);
                text_t(c, "DELAY", 20, 95, Fnt::M, CYAN, -1, 1);
                engrave(c, "TEMPO SYNCED", 100, 98, DIM, -1);
                text_t(c, "DRIVE BUS", 508, 95, Fnt::M, MAGENTA, -1, 1);
                text_t(c, "COMPRESSOR", 20, 269, Fnt::M, ORANGE, -1, 1);
                engrave(c, "KICK KEY", 124, 272, DIM, -1);
                text_t(c, "LIMITER", 508, 269, Fnt::M, ACID, -1, 1);
                recess(c, 18, 150, 460, 36, 4.0);
                recess(c, 506, 116, 120, 130, 4.0);
                recess(c, 18, 292, 150, 150, 4.0);
                // drive transfer axes
                c.rect_a(507, 181, 118, 1, WHITE, 0.14);
                c.rect_a(566, 117, 1, 128, WHITE, 0.14);
                // compressor grid, every 12 dB over -48..0
                for i in 1..4 {
                    c.rect_a(19, 292 + i * 37, 148, 1, WHITE, 0.07);
                    c.rect_a(18 + i * 37, 293, 1, 148, WHITE, 0.07);
                }
                engrave(c, "GAIN REDUCTION", 180, 392, DIM, -1);
                            }
            View::Song => {
                recess(c, 6, 88, 788, 92, 6.0);
                plate(c, 8, 184, 560, 266, 8.0, GRAPHITE, ACID);
                for (i, t) in ["B1", "B2", "DR"].iter().enumerate() {
                    engrave(c, t, 14, TL_LANE_Y + i as i32 * (TL_LANE_H + 2) + 4, [ACID, CYAN, ORANGE][i], -1);
                }
                let heads = [("#", 48), ("BASS 1", 100), ("BASS 2", 100), ("DRUMS", 100), ("REPS", 90), ("TEMPO", 110)];
                let mut x = 14;
                for (t, w) in heads {
                    engrave(c, t, x + w / 2, 191, DIM, 0);
                    x += w;
                }
            }
        }
    }

    // ---------------------------------------------------------------- widgets
    fn button(&mut self, c: &mut Canvas, r: Rect, text: &str, on: bool, color: u32, hit: Hit) {
        key(c, r.x, r.y, r.w, r.h, on, color);
        let tc = if on { BG0 } else { INK };
        let f = if text.chars().count() as i32 * Fnt::M.cw() + 8 <= r.w { Fnt::M } else { Fnt::S };
        c.text(text, r.x + r.w / 2, r.y + (r.h - f.ch()) / 2, f, 1, tc, 0);
        self.zone(r, hit);
    }

    /// A knob object with its label and a value window under it.
    fn knob(&mut self, c: &mut Canvas, cell: Rect, p: usize, sh: &Shared, color: u32, r: f32) {
        let norm = sh.n(p);
        let cx = (cell.x + cell.w / 2) as f32;
        let cy = cell.y as f32 + r + 12.0;
        let focused = self.reg(Act::Param(p));
        if focused {
            c.rrect_line(cell.x, cell.y, cell.w, cell.h, 7.0, 2.0, FOCUS);
        }
        knob_obj(c, cx, cy, r, norm, color, focused);
        let ly = cy as i32 + r as i32 + 8;
        c.text(&short_label(p).to_uppercase(), cx as i32, ly, Fnt::S, 1, if focused { FOCUS } else { DIM }, 0);
        lcd(c, cell.x + 3, ly + 14, cell.w - 6, 18, &show(p, norm), color);
        self.zone(cell, Hit::Dial(p));
    }

    /// A small knob with its label and value window beside it (for crowded rows).
    fn knob_row(&mut self, c: &mut Canvas, cell: Rect, p: usize, sh: &Shared, color: u32) {
        let norm = sh.n(p);
        let (cx, cy) = ((cell.x + 24) as f32, (cell.y + 23) as f32);
        let focused = self.reg(Act::Param(p));
        if focused {
            c.rrect_line(cell.x, cell.y, cell.w, 46, 7.0, 2.0, FOCUS);
        }
        knob_obj(c, cx, cy, 14.0, norm, color, focused);
        c.text(&short_label(p).to_uppercase(), cell.x + 46, cell.y + 3, Fnt::S, 1, if focused { FOCUS } else { DIM }, -1);
        lcd(c, cell.x + 46, cell.y + 19, cell.w - 50, 20, &show(p, norm), color);
        self.zone(Rect::new(cell.x, cell.y, cell.w, 46), Hit::Dial(p));
    }

    fn fader(&mut self, c: &mut Canvas, r: Rect, p: usize, sh: &Shared, color: u32) {
        let focused = self.reg(Act::Param(p));
        let n = sh.n(p);
        let cy = r.y + r.h - 14 - ((r.h - 28) as f32 * n) as i32;
        // the lit part of the slot, from the bottom to the cap
        let sx = r.x + r.w / 2 - 2;
        c.rect(sx, cy, 4, r.y + r.h - 14 - cy + 2, color);
        c.rect_a(sx - 2, cy, 8, r.y + r.h - 14 - cy + 2, color, 0.18);
        fader_cap(c, r.x + 2, cy, r.w - 4, color);
        if focused {
            c.rrect_line(r.x - 3, r.y - 3, r.w + 6, r.h + 6, 8.0, 2.0, FOCUS);
        }
        self.zone(r, Hit::Fader(p));
    }

    // ---------------------------------------------------------------- header
    fn header(&mut self, c: &mut Canvas, f: &Frame) {
        let sh = f.sh;
        let playing = sh.clock.running();
        // transport: key with a lamp
        let pr = Rect::new(8, 4, 86, 42);
        key(c, pr.x, pr.y, pr.w, pr.h, playing, ACID);
        lamp(c, (pr.x + 17) as f32, (pr.y + 21) as f32, 5.0, if playing { WHITE } else { ACID }, playing);
        c.text(if playing { "STOP" } else { "PLAY" }, pr.x + 55, pr.y + 13, Fnt::M, 1, if playing { BG0 } else { INK }, 0);
        self.zone(pr, Hit::Play);
        self.button(c, Rect::new(100, 4, 38, 42), "-", false, ACID, Hit::TempoStep(-1));
        // the tempo window
        let tb = Rect::new(142, 4, 150, 42);
        recess(c, tb.x, tb.y, tb.w, tb.h, 5.0);
        let bpm = format!("{:.1}", sh.tempo());
        c.text("888.8", tb.x + 16, tb.y + 6, Fnt::XL, 1, 0x1A2308, -1);
        c.text(&format!("{:>5}", bpm), tb.x + 16, tb.y + 6, Fnt::XL, 1, ACID, -1);
        c.text("BPM", tb.x + 108, tb.y + 7, Fnt::S, 1, DIM, -1);
        // a beat lamp pulses with the playhead
        let beat = playing && (sh.phase.get() < 0.5);
        lamp(c, (tb.x + 122) as f32, (tb.y + 28) as f32, 3.0, ACID, beat);
        self.zone(tb, Hit::TempoDrag);
        self.button(c, Rect::new(296, 4, 38, 42), "+", false, ACID, Hit::TempoStep(1));
        self.button(c, Rect::new(342, 4, 92, 42), if sh.is_song() { "SONG" } else { "PATTERN" }, sh.is_song(), MAGENTA, Hit::Mode);
        self.button(c, Rect::new(440, 4, 80, 42), "PRESETS", false, ORANGE, Hit::Presets);
        // title
        text_t(c, "ACID", 530, 9, Fnt::L, ACID, -1, 1);
        text_t(c, "LAB", 530, 27, Fnt::M, INK, -1, 5);
        // activity lamps: each part lights with its channel colour while it sounds
        let names = ["B1", "B2", "DR"];
        let cols = [ACID, CYAN, ORANGE];
        for p in 0..3 {
            let lx = 624 + p as i32 * 32;
            lamp(c, lx as f32, 11.0, 3.5, cols[p], self.peaks[p].level > 0.18);
            c.text(names[p], lx + 6, 5, Fnt::S, 1, DIM, -1);
        }
        let clk = playing;
        lamp(c, 722.0, 11.0, 3.5, ACID, clk && sh.phase.get() < 0.5);
        c.text("CK", 728, 5, Fnt::S, 1, DIM, -1);
        // output meter with peak hold, and gain reduction under it
        meter_h(c, 644, 22, 148, 8, &self.peaks[3]);
        let gr = (sh.gr_db.get() / 12.0).clamp(0.0, 1.0);
        c.text("GR", 618, 35, Fnt::S, 1, DIM, -1);
        bar_h(c, 644, 37, 148, 5, gr, self.gr_hold.peak, MAGENTA);
        // tab strip: one segmented bar, the active segment lit with its identity colour
        let tw = 131;
        for (i, v) in View::ALL.iter().enumerate() {
            let w = if i == 5 { 788 - 5 * tw } else { tw };
            let r = Rect::new(6 + i as i32 * tw, 50, w, 34);
            let on = self.view == *v;
            if on {
                c.gradient(r.x + 2, r.y + 2, r.w - 4, r.h - 4, 5.0, mix(v.color(), GRAPHITE_HI, 0.80), mix(v.color(), BLACK, 0.80));
                c.rect(r.x + 8, r.y + r.h - 5, r.w - 16, 3, v.color());
                c.rect_a(r.x + 4, r.y + r.h - 8, r.w - 8, 6, v.color(), 0.18);
            } else if i > 0 && self.view != View::ALL[i - 1] {
                c.rect_a(r.x, r.y + 8, 1, r.h - 16, WHITE, 0.08);
            }
            lamp(c, (r.x + 16) as f32, (r.y + 16) as f32, 3.0, v.color(), on);
            c.text(v.name(), r.x + r.w / 2 + 6, r.y + 8, Fnt::M, 1, if on { INK } else { DIM }, 0);
            self.zone(r, Hit::Tab(*v));
        }
    }

    fn pattern_row(&mut self, c: &mut Canvas, f: &Frame, part: usize, color: u32) {
        let sh = f.sh;
        let cur = sh.cur_pat(part);
        let y = 88;
        recess(c, 8, y, 34, 34, 4.0);
        c.text(&pat_name(cur), 25, y + 9, Fnt::M, 1, color, 0);
        for i in 0..N_BANK {
            let r = Rect::new(46 + i as i32 * 36, y, 34, 34);
            let used = (0..N_SLOT).any(|s| !sh.pats.is_empty(part, i * N_SLOT + s));
            self.button(c, r, &((b'A' + i as u8) as char).to_string(), cur / N_SLOT == i, color, Hit::Bank(i));
            if used && cur / N_SLOT != i {
                lamp(c, (r.x + r.w - 6) as f32, (r.y + 6) as f32, 2.0, color, true);
            }
        }
        for i in 0..N_SLOT {
            let r = Rect::new(344 + i as i32 * 36, y, 34, 34);
            let pi = (cur / N_SLOT) * N_SLOT + i;
            let used = !sh.pats.is_empty(part, pi);
            self.button(c, r, &(i + 1).to_string(), cur % N_SLOT == i, color, Hit::Slot(i));
            if used && cur % N_SLOT != i {
                lamp(c, (r.x + r.w - 6) as f32, (r.y + 6) as f32, 2.0, color, true);
            }
        }
        if part < 2 {
            self.button(c, Rect::new(640, y, 80, 34), WAVES[sh.pick(bass_p(part, B_WAVE)).min(1)], false, color, Hit::Toggle(bass_p(part, B_WAVE)));
        }
        lcd(c, 726, y, 66, 34, &format!("LEN {}", sh.pats.len(part, cur)), INK);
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
            c.text(&format!("{:+}", sh.pats.xpose(part, cur)), 8 + 4 * 98 - 2, y2 + 37, Fnt::S, 1, color, 1);
        }
        tool(self, c, 5, y2, "REC", self.rec, Op::Rec);
        c.text(f.status, 8 + 6 * 98, y2 + 9, Fnt::M, 1, if f.status.is_empty() { DIM } else { INK }, -1);
    }

    // ---------------------------------------------------------------- bass pages
    fn bass_view(&mut self, c: &mut Canvas, f: &Frame, b: usize) {
        let sh = f.sh;
        let color = View::ALL[b].color();
        let cur = sh.cur_pat(b);
        let len = sh.pats.len(b, cur);
        self.pattern_row(c, f, b, color);
        self.piano_roll(c, f, b, color, cur, len);
        // the step editor
        let sel = self.cursor[b].min(len.saturating_sub(1)).min(MAX_STEPS - 1);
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
            self.button(c, Rect::new(16 + i as i32 * 96, 233, 92, 32), t, on, color, Hit::Op(*op));
        }
        self.items.clear();
        let _ = self.reg(Act::Note);
        self.filter_view(c, f, b, color);
        // the knobs
        let kn = [B_CUT, B_RES, B_ENV, B_DEC, B_ACC, B_DIST, B_TUNE, B_SLIDE, B_LEVEL];
        for (i, off) in kn.iter().enumerate() {
            let cell = Rect::new(246 + i as i32 * 60, 272, 60, 98);
            self.knob(c, cell, bass_p(b, *off), sh, color, 19.0);
        }
        self.tools(c, f, b, color, 376, 414);
    }

    /// The hero of a bass page: a piano-roll of the pattern (note height bars, ties, slide links, accent glyphs, the
    /// playhead's glow).
    fn piano_roll(&mut self, c: &mut Canvas, f: &Frame, b: usize, color: u32, cur: usize, len: usize) {
        let sh = f.sh;
        let playing_here = sh.clock.running() && sh.play_pat[b].load(Relaxed) as usize == cur;
        let head = sh.step[b].load(Relaxed);
        let sel = self.cursor[b].min(len.saturating_sub(1)).min(MAX_STEPS - 1);
        let (gx, cw) = (16, 48);
        let (top, num_h, py0, ph, gy0, _gh) = (129, 12, 143, 60, 205, 19);
        let notes: Vec<u8> = (0..len).filter_map(|s| {
            let st = sh.pats.bass(b, cur, s);
            (st.kind == Kind::Note).then_some(st.note)
        }).collect();
        let (lo, span) = pitch_window(&notes);
        let rowh = ph as f32 / span as f32;
        let bh = (rowh - 1.0).max(6.0) as i32;
        let y_of = |n: u8| py0 + ph - ((n as i32 - lo + 1) as f32 * rowh) as i32;
        // piano-key shading: the black-key rows are a touch darker, octave lines a touch lighter
        for k in 0..span {
            let n = lo + k;
            let y = py0 + ph - ((k + 1) as f32 * rowh) as i32;
            let black = matches!(n.rem_euclid(12), 1 | 3 | 6 | 8 | 10);
            if black {
                c.rect_a(gx, y, PAGE as i32 * cw - 2, rowh.ceil() as i32, BLACK, 0.28);
            }
            if n.rem_euclid(12) == 0 {
                c.rect_a(gx, y + rowh.ceil() as i32 - 1, PAGE as i32 * cw - 2, 1, WHITE, 0.14);
                c.text(&format!("C{}", n / 12 - 1), gx + 1, y - 5, Fnt::S, 1, mix(DIM, BLACK, 0.2), -1);
            }
        }
        for col_i in 0..PAGE {
            let s = self.page * PAGE + col_i;
            let x = gx + col_i as i32 * cw;
            let in_len = s < len;
            let st = sh.pats.bass(b, cur, s);
            let on_head = in_len && playing_here && head == s as u32;
            if !in_len {
                c.rect_a(x, top, cw - 2, 94, BLACK, 0.55);
                continue;
            }
            if col_i % 4 < 2 {
                c.rect_a(x, top, cw - 2, 94, WHITE, 0.022);
            }
            if col_i % 4 == 0 {
                c.rect_a(x - 1, top, 1, 94, WHITE, 0.14);
            }
            c.text(&format!("{}", s + 1), x + (cw - 2) / 2, top, Fnt::S, 1, if on_head { ACID } else { DIM }, 0);
            // the pitch this column sits on (a tie continues the one before)
            let pitch_at = |s: usize| -> Option<u8> {
                (0..=s).rev().find_map(|i| {
                    let q = sh.pats.bass(b, cur, i);
                    match q.kind {
                        Kind::Note => Some(Some(q.note)),
                        Kind::Tie => None,
                        Kind::Rest => Some(None),
                    }
                }).flatten()
            };
            match st.kind {
                Kind::Note => {
                    let y = y_of(st.note);
                    // a slide links the previous pitch to this one
                    if st.slide && s > 0 {
                        if let Some(pn) = pitch_at(s - 1) {
                            let (y0, y1) = (y_of(pn) + bh / 2, y + bh / 2);
                            c.line((x - 3) as f32, y0 as f32, (x + 5) as f32, y1 as f32, 3.0, mix(color, WHITE, 0.45));
                        }
                    }
                    let lit = if st.accent { mix(color, WHITE, 0.30) } else { color };
                    let lit = if on_head { mix(lit, WHITE, 0.45) } else { lit };
                    if st.accent || on_head {
                        c.rrect_a(x - 1, y - 2, cw + 0, bh + 4, 4.0, lit, 0.28);
                    }
                    c.rrect(x + 1, y, cw - 4, bh, 2.0, mix(lit, BLACK, 0.45));
                    c.rrect(x + 1, y, cw - 4, (bh - 1).max(2), 2.0, lit);
                    c.rect_a(x + 3, y + 1, cw - 8, 1, WHITE, 0.5);
                }
                Kind::Tie => {
                    if let Some(pn) = pitch_at(s) {
                        let y = y_of(pn);
                        c.rrect(x - 2, y + 1, cw + 2, (bh - 2).max(2), 1.0, mix(color, GLASS0, 0.45));
                    }
                }
                Kind::Rest => {
                    c.rect_a(x + cw / 2 - 5, py0 + ph / 2, 8, 1, WHITE, 0.25);
                }
            }
            // the glyph lane: name, then accent and slide marks
            match st.kind {
                Kind::Note => {
                    c.text(&note_name(st.note), x + 4, gy0 + 3, Fnt::S, 1, INK, -1);
                    if st.accent {
                        lamp(c, (x + cw - 10) as f32, (gy0 + 9) as f32, 3.5, ORANGE, true);
                    }
                    if st.slide {
                        let (x0, y0) = ((x + cw - 25) as f32, (gy0 + 9) as f32);
                        c.line(x0, y0, x0 + 8.0, y0, 2.0, CYAN);
                        c.line(x0 + 4.0, y0 - 4.0, x0 + 8.0, y0, 2.0, CYAN);
                        c.line(x0 + 4.0, y0 + 4.0, x0 + 8.0, y0, 2.0, CYAN);
                    }
                }
                Kind::Tie => c.text("TIE", x + 4, gy0 + 3, Fnt::S, 1, DIM, -1),
                Kind::Rest => c.text("-", x + 4, gy0 + 3, Fnt::S, 1, mix(DIM, BLACK, 0.4), -1),
            }
            if on_head {
                c.rect_a(x, top + num_h, cw - 2, 94 - num_h, ACID, 0.12);
                c.rect(x, top, cw - 2, 3, ACID);
                c.rect(x, top + 91, cw - 2, 3, ACID);
                c.rect_a(x - 2, top, cw + 2, 8, ACID, 0.18);
            }
            if s == sel {
                c.rrect_line(x - 1, top - 1, cw, 96, 3.0, 2.0, FOCUS);
            }
            self.zone(Rect::new(x, 128, cw - 2, 96), Hit::Cell(s));
        }
    }

    /// The live filter curve: base cutoff and resonance, the envelope's reach, and where the sweep is right now.
    fn filter_view(&mut self, c: &mut Canvas, f: &Frame, b: usize, color: u32) {
        let sh = f.sh;
        let cut = sh.val(bass_p(b, B_CUT));
        let k = sh.n(bass_p(b, B_RES)) * 3.9;
        let envmod = sh.n(bass_p(b, B_ENV)) * 4.5;
        let acc = sh.n(bass_p(b, B_ACC));
        let (x0, y0, w, h) = (FL_X + 2, FL_Y + 2, FL_W - 4, FL_H - 4);
        let live_fc = self.env[b].cutoff(cut, envmod, acc).clamp(30.0, 15000.0);
        let reach_fc = (cut * envmod.exp2()).clamp(30.0, 15000.0);
        let trace = |fc: f32| -> Vec<(f32, f32)> {
            (0..w)
                .map(|i| {
                    let fr = 30.0 * (16000.0f32 / 30.0).powf(i as f32 / w as f32);
                    ((x0 + i) as f32 + 0.5, y0 as f32 + 0.5 + filter_yf(ladder_db(fr, fc, k), h))
                })
                .collect()
        };
        // the reach of the envelope (dotted) and the resting cutoff (dim), both anti-aliased
        for p in trace(reach_fc).iter().step_by(3) {
            c.circle_a(p.0, p.1, 0.9, color, 0.45);
        }
        c.polyline(&trace(cut), 1.0, color, 0.35);
        // the live curve, filled to the bottom with exact edge coverage
        let live = trace(live_fc);
        c.fill_under(&live, (y0 + h) as f32, color, 0.15);
        c.polyline(&live, 2.0, color, 1.0);
        let mx = x0 + filter_x(live_fc, w);
        c.rect_a(mx, y0, 1, h, color, 0.35);
        c.circle(mx as f32, (y0 + h - 2) as f32, 2.5, color);
        // readout
        let rd = if live_fc >= 1000.0 { format!("{:.1}kHz", live_fc / 1000.0) } else { format!("{:.0}Hz", live_fc) };
        c.text(&rd, FL_X + FL_W - 4, FL_Y + 3, Fnt::S, 1, color, 1);
    }

    // ---------------------------------------------------------------- drums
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
        // the playhead column runs behind all the rows
        for col_i in 0..PAGE {
            let s = self.page * PAGE + col_i;
            let x = gx + col_i as i32 * cw;
            if s < len && col_i % 4 < 2 {
                c.rect_a(x - 1, gy - 1, cw, NV as i32 * rh + 1, WHITE, 0.025);
            }
            if s >= len {
                c.rect_a(x - 1, gy - 1, cw, NV as i32 * rh + 1, BLACK, 0.5);
            }
            if s < len && playing_here && head == s as u32 {
                c.rect_a(x - 1, gy - 2, cw, NV as i32 * rh + 3, ACID, 0.13);
                c.rect(x - 1, gy - 3, cw, 2, ACID);
            }
        }
        for v in 0..NV {
            let y = gy + v as i32 * rh;
            let on_row = v == self.voice;
            let vc = VOICE_COL[v];
            let lr = Rect::new(8, y, 86, rh - 1);
            if on_row {
                c.rrect(lr.x, lr.y, lr.w, lr.h, 3.0, mix(GRAPHITE_HI, vc, 0.35));
            }
            c.rect(lr.x + 2, lr.y + 2, 3, lr.h - 4, vc);
            c.text(VOICE_NAMES[v], lr.x + 10, lr.y - 1, Fnt::M, 1, if on_row { INK } else { DIM }, -1);
            self.zone(lr, Hit::DrumVoice(v));
            for col_i in 0..PAGE {
                let s = self.page * PAGE + col_i;
                let r = Rect::new(gx + col_i as i32 * cw, y, cw - 2, rh - 1);
                let in_len = s < len;
                let h = sh.pats.hit(cur, s, v);
                let hot = in_len && playing_here && head == s as u32;
                if in_len {
                    // an empty cell is a dark slot; a hit is a lit pad whose brightness is its velocity
                    c.rrect(r.x, r.y, r.w, r.h, 2.0, if h.on { mix(vc, BLACK, 0.7) } else { mix(GRAPHITE, BLACK, 0.1) });
                    if !h.on {
                        c.rect_a(r.x + 2, r.y, r.w - 4, 1, WHITE, 0.07);
                    }
                    if h.on {
                        let vel = if h.accent { 1.0 } else { 0.62 };
                        let face = mix(mix(vc, BLACK, 0.55), vc, vel);
                        let face = if hot { mix(face, WHITE, 0.55) } else { face };
                        if h.accent || hot {
                            c.rrect_a(r.x - 2, r.y - 2, r.w + 4, r.h + 4, 4.0, vc, 0.22);
                        }
                        c.rrect(r.x + 1, r.y + 1, r.w - 2, r.h - 2, 2.0, face);
                        c.rect_a(r.x + 4, r.y + 1, r.w - 8, 1, WHITE, if h.accent { 0.6 } else { 0.28 });
                        if h.accent {
                            c.rect(r.x + 1, r.y + r.h - 3, r.w - 2, 2, mix(vc, WHITE, 0.4));
                        }
                        if h.flam {
                            c.rect(r.x + 3, r.y + 3, 3, r.h - 6, WHITE);
                        }
                    }
                } else {
                    c.rrect(r.x, r.y, r.w, r.h, 2.0, 0x0C0D11);
                }
                if in_len && s == sel && v == self.voice {
                    c.rrect_line(r.x - 1, r.y - 1, r.w + 2, r.h + 2, 3.0, 2.0, FOCUS);
                }
                if in_len {
                    self.zone(r, Hit::DrumCell(v, s));
                }
            }
        }
        // step editor
        let y = gy + NV as i32 * rh + 4;
        let hit = sh.pats.hit(cur, sel, self.voice);
        let vc = VOICE_COL[self.voice];
        self.button(c, Rect::new(8, y, 40, 34), "<", false, vc, Hit::Op(Op::VoiceDown));
        recess(c, 52, y, 120, 34, 5.0);
        c.rect(58, y + 8, 4, 18, vc);
        c.text(VOICE_NAMES[self.voice], 118, y + 9, Fnt::M, 1, vc, 0);
        self.button(c, Rect::new(176, y, 40, 34), ">", false, vc, Hit::Op(Op::VoiceUp));
        self.button(c, Rect::new(224, y, 100, 34), "STEP", hit.on, vc, Hit::Op(Op::StepOn));
        self.button(c, Rect::new(330, y, 100, 34), "ACCENT", hit.on && hit.accent, vc, Hit::Op(Op::Accent));
        self.button(c, Rect::new(436, y, 100, 34), "FLAM", hit.on && hit.flam, vc, Hit::Op(Op::Flam));
        self.button(c, Rect::new(542, y, 100, 34), "HEAR", false, vc, Hit::Op(Op::Audition));
        self.button(c, Rect::new(648, y, 70, 34), super::drums::KIT_NAMES[sh.kit()], false, color, Hit::Toggle(G_KIT));
        lcd(c, 724, y, 68, 34, &format!("{} {}", VOICE_SHORT[self.voice], sel + 1), vc);
        self.items.clear();
        let v = self.voice;
        let kn = [voice_p(v, V_TUNE), voice_p(v, V_DECAY), voice_p(v, V_LEVEL), G_DACC, D_LEVEL, D_SEND1];
        for (i, p) in kn.iter().enumerate() {
            let cell = Rect::new(10 + i as i32 * 130, y + 38, 126, 64);
            let cc = if i < 3 { vc } else { color };
            self.knob_row(c, cell, *p, sh, cc);
        }
        self.tools(c, f, 2, color, 398, 436);
    }

    // ---------------------------------------------------------------- mix
    fn mix_view(&mut self, c: &mut Canvas, f: &Frame) {
        let sh = f.sh;
        self.items.clear();
        let cols = [ACID, CYAN, ORANGE];
        for p in 0..3 {
            let x = 8 + p as i32 * 196;
            let (lvl, pan, s1, s2, mute, solo) = if p < 2 {
                (bass_p(p, B_LEVEL), Some(bass_p(p, B_PAN)), bass_p(p, B_SEND1), bass_p(p, B_SEND2), bass_p(p, B_MUTE), bass_p(p, B_SOLO))
            } else {
                (D_LEVEL, None, D_SEND1, D_SEND2, D_MUTE, D_SOLO)
            };
            let fr = Rect::new(x + 14, 116, 44, 264);
            self.fader(c, fr, lvl, sh, cols[p]);
            // meter in the channel's colour frame, with the held peak and its number
            meter_v(c, x + 66, 118, 12, 260, &self.peaks[p]);
            c.rect(x + 62, 118, 2, 260, mix(cols[p], BLACK, 0.3));
            lcd(c, x + 10, 388, 52, 18, &show(lvl, sh.n(lvl)), cols[p]);
            let pk = self.peaks[p].peak;
            let pdb = if pk < 0.005 { "-inf".to_string() } else { format!("{:.1}", self.peaks[p].peak_db()) };
            lcd(c, x + 66, 388, 52, 18, &pdb, zone_color(pk));
            c.text("dB", x + 122, 393, Fnt::S, 1, DIM, -1);
            if let Some(pp) = pan {
                self.knob_row(c, Rect::new(x + 84, 120, 104, 46), pp, sh, cols[p]);
            } else {
                c.text("KIT", x + 88, 124, Fnt::S, 1, DIM, -1);
                self.button(c, Rect::new(x + 88, 138, 96, 28), super::drums::KIT_NAMES[sh.kit()], false, cols[p], Hit::Toggle(G_KIT));
            }
            self.knob_row(c, Rect::new(x + 84, 184, 104, 46), s1, sh, cols[p]);
            self.knob_row(c, Rect::new(x + 84, 248, 104, 46), s2, sh, cols[p]);
            self.button(c, Rect::new(x + 84, 316, 50, 36), "MUTE", sh.on(mute), RED, Hit::Toggle(mute));
            self.button(c, Rect::new(x + 138, 316, 50, 36), "SOLO", sh.on(solo), ACID, Hit::Toggle(solo));
            // where its notes go
            let rr = Rect::new(x + 8, 416, 176, 36);
            let foc = self.reg(Act::Route(p));
            if foc {
                c.rrect_line(rr.x - 1, rr.y - 1, rr.w + 2, rr.h + 2, 6.0, 2.0, FOCUS);
            }
            c.text("PLAYS", rr.x + 8, rr.y + 4, Fnt::S, 1, DIM, -1);
            let lab: String = f.routes[p].chars().take(20).collect();
            c.text(&lab, rr.x + 8, rr.y + 18, Fnt::S, 1, INK, -1);
            self.zone(rr, Hit::Route(p));
        }
        // master
        let x = 8 + 3 * 196;
        self.fader(c, Rect::new(x + 14, 116, 44, 264), G_MASTER, sh, INK);
        meter_v(c, x + 66, 118, 12, 260, &self.peaks[3]);
        c.rect(x + 62, 118, 2, 260, mix(INK, BLACK, 0.3));
        lcd(c, x + 10, 388, 52, 18, &show(G_MASTER, sh.n(G_MASTER)), INK);
        let pk = self.peaks[3].peak;
        lcd(c, x + 66, 388, 52, 18, &if pk < 0.005 { "-inf".to_string() } else { format!("{:.1}", self.peaks[3].peak_db()) }, zone_color(pk));
        c.text("dB", x + 122, 393, Fnt::S, 1, DIM, -1);
        let gr = (sh.gr_db.get() / 12.0).clamp(0.0, 1.0);
        bar_h(c, x + 90, 138, 92, 10, gr, self.gr_hold.peak, MAGENTA);
        lcd(c, x + 88, 152, 96, 18, &format!("{:.1} dB", sh.gr_db.get()), MAGENTA);
        self.knob_row(c, Rect::new(x + 84, 188, 104, 46), G_GATE, sh, INK);
        self.knob_row(c, Rect::new(x + 84, 248, 104, 46), G_SWING, sh, INK);
        lcd(c, x + 88, 320, 96, 32, &format!("{:.0} BPM", sh.tempo()), ACID);
        c.text(f.status, 8, 462, Fnt::M, 1, INK, -1);
    }

    // ---------------------------------------------------------------- fx
    fn fx_view(&mut self, c: &mut Canvas, f: &Frame) {
        let sh = f.sh;
        self.items.clear();
        // delay: division keys and a tap picture on a beat grid
        let cur = sh.pick(F_DLY_TIME);
        for i in 0..8 {
            let r = Rect::new(18 + i as i32 * 57, 112, 54, 32);
            self.button(c, r, DLY_DIVS[i], cur == i, CYAN, Hit::Pick(F_DLY_TIME, i));
        }
        let _ = self.reg(Act::Param(F_DLY_TIME));
        {
            let (x0, y0, w, h) = (20, 152, 456, 32);
            let beats = DLY_BEATS[cur.min(7)];
            let px_beat = w as f32 / 6.0;
            for bt in 0..=6 {
                c.rect_a(x0 + (bt as f32 * px_beat) as i32, y0 + 2, 1, h - 4, WHITE, if bt % 4 == 0 { 0.22 } else { 0.08 });
            }
            c.rect(x0 + 1, y0 + 3, 3, h - 6, INK);
            let taps = delay_taps(sh.n(F_DLY_FB) * 0.88);
            for (n, a) in taps.iter().enumerate() {
                let tx = x0 + 1 + ((n as f32 + 1.0) * beats * px_beat) as i32;
                if tx > x0 + w - 3 {
                    break;
                }
                let th = ((h - 6) as f32 * a.powf(0.8)).max(2.0) as i32;
                c.rect_a(tx - 2, y0 + h - 3 - th, 7, th, CYAN, 0.16);
                c.rect(tx, y0 + h - 3 - th, 3, th, mix(CYAN, GLASS0, (n as f32 * 0.08).min(0.6)));
            }
            let ms = beats * 60000.0 / sh.tempo().max(1.0);
            c.text(&format!("{:.0} ms", ms), x0 + w - 4, y0 + 2, Fnt::S, 1, CYAN, 1);
        }
        for (i, p) in [F_DLY_FB, F_DLY_TONE, F_DLY_WIDTH, F_DLY_RET].iter().enumerate() {
            self.knob_row(c, Rect::new(16 + i as i32 * 118, 194, 112, 46), *p, sh, CYAN);
        }
        // drive: the transfer curve of the shaper at the set drive
        {
            let (x0, y0, w, h) = (507, 117, 118, 128);
            let g = 1.0 + 12.0 * sh.n(F_DRV_AMT);
            let half = h as f32 / 2.0 - 4.0;
            let at = |i: i32, v: f32| ((x0 + i) as f32 + 0.5, (y0 + h / 2) as f32 + 0.5 - v * half);
            let pts: Vec<(f32, f32)> = (0..w)
                .map(|i| at(i, drive_curve((i as f32 / (w - 1) as f32) * 2.0 - 1.0, g)))
                .collect();
            c.polyline(&pts, 2.0, MAGENTA, 1.0);
            // the straight line it would be without drive, dotted
            for i in (0..w).step_by(4) {
                let p = at(i, (i as f32 / (w - 1) as f32) * 2.0 - 1.0);
                c.circle_a(p.0, p.1, 0.8, WHITE, 0.4);
            }
            c.text(&format!("x{:.1}", g), x0 + w - 3, y0 + 3, Fnt::S, 1, MAGENTA, 1);
        }
        for (i, p) in [F_DRV_AMT, F_DRV_TONE, F_DRV_RET].iter().enumerate() {
            self.knob_row(c, Rect::new(636, 116 + i as i32 * 46, 152, 46), *p, sh, MAGENTA);
        }
        // compressor: transfer curve (input dB across, output dB up), threshold line, live point and the reduction meter
        {
            let (x0, y0, w, h) = (19, 293, 148, 148);
            let thr = sh.val(F_CMP_THR);
            let ratio = sh.val(F_CMP_RATIO);
            let mk = sh.val(F_CMP_MAKEUP);
            let to_x = |db: f32| x0 + (((db + 48.0) / 48.0).clamp(0.0, 1.0) * (w - 1) as f32) as i32;
            let to_y = |db: f32| y0 + h - 1 - (((db + 48.0) / 48.0).clamp(0.0, 1.0) * (h - 1) as f32) as i32;
            // the same two mappings without the rounding, for the anti-aliased curve
            let fx = |db: f32| x0 as f32 + 0.5 + ((db + 48.0) / 48.0).clamp(0.0, 1.0) * (w - 1) as f32;
            let fy = |db: f32| (y0 + h) as f32 - 0.5 - ((db + 48.0) / 48.0).clamp(0.0, 1.0) * (h - 1) as f32;
            for i in (0..w).step_by(4) {
                let db = -48.0 + i as f32 / (w - 1) as f32 * 48.0;
                c.circle_a(fx(db), fy(db), 0.8, WHITE, 0.35);
            }
            c.rect_a(to_x(thr), y0, 1, h, ORANGE, 0.35);
            let pts: Vec<(f32, f32)> = (0..w)
                .map(|i| {
                    let db = -48.0 + i as f32 / (w - 1) as f32 * 48.0;
                    (fx(db), fy(comp_out_db(db, thr, ratio) + mk))
                })
                .collect();
            c.polyline(&pts, 2.0, ORANGE, 1.0);
            let in_db = level_db(sh.out_peak.get());
            if in_db > -48.0 {
                let o = comp_out_db(in_db, thr, ratio) + mk;
                c.circle(to_x(in_db) as f32, to_y(o) as f32, 3.5, WHITE);
            }
            c.text("OUT", x0 + 3, y0 + 3, Fnt::S, 1, DIM, -1);
            c.text("IN", x0 + w - 4, y0 + h - 14, Fnt::S, 1, DIM, 1);
        }
        for (i, p) in [F_CMP_THR, F_CMP_RATIO, F_CMP_SC, F_CMP_MAKEUP].iter().enumerate() {
            self.knob_row(c, Rect::new(180 + (i as i32 % 2) * 152, 296 + (i as i32 / 2) * 50, 140, 46), *p, sh, ORANGE);
        }
        let gr = (sh.gr_db.get() / 12.0).clamp(0.0, 1.0);
        bar_h(c, 182, 412, 288, 14, gr, self.gr_hold.peak, ORANGE);
        for (i, t) in ["0", "3", "6", "9", "12 dB"].iter().enumerate() {
            c.text(t, 182 + i as i32 * 72 - if i == 4 { 24 } else { 0 }, 430, Fnt::S, 1, DIM, -1);
        }
        c.text(&format!("-{:.1}", sh.gr_db.get()), 470, 396, Fnt::S, 1, ORANGE, 1);
        // limiter: ceiling, output meter with its peak, and the ceiling marked on the scale
        self.knob_row(c, Rect::new(506, 290, 140, 46), F_LIM_CEIL, sh, ACID);
        meter_h(c, 508, 330, 272, 18, &self.peaks[3]);
        let ceil = sh.val(F_LIM_CEIL);
        let cx = 508 + (meter_pos(10f32.powf(ceil / 20.0)) * 271.0) as i32;
        c.rect(cx, 324, 2, 30, WHITE);
        c.text("CEIL", cx - 4, 354, Fnt::S, 1, WHITE, 1);
        for (db, t) in [(-48.0f32, "-48"), (-24.0, "-24"), (-12.0, "-12"), (-6.0, "-6"), (0.0, "0")] {
            let lx = 508 + (meter_pos(10f32.powf(db / 20.0)) * 271.0) as i32;
            c.text(t, lx, 368, Fnt::S, 1, DIM, if db == 0.0 { 1 } else if db == -48.0 { -1 } else { 0 });
        }
        let pk = self.peaks[3].peak;
        lcd(c, 508, 392, 130, 24, &format!("PEAK {}", if pk < 0.005 { "-inf".to_string() } else { format!("{:.1}", self.peaks[3].peak_db()) }), zone_color(pk));
        lcd(c, 650, 392, 130, 24, &format!("GR {:.1} dB", sh.gr_db.get()), ORANGE);
        c.text(f.status, 8, 458, Fnt::M, 1, INK, -1);
    }

    // ---------------------------------------------------------------- song
    /// Where the song timeline puts each visible section: (section index, x, width), in screen pixels.
    pub fn timeline_layout(&self, sh: &Shared) -> Vec<(usize, i32, i32)> {
        let n = sh.song.len();
        let first = self.song_scroll.min(n.saturating_sub(1));
        let steps: Vec<usize> = (first..n).map(|i| sh.song.section_steps(&sh.pats, i)).collect();
        timeline_blocks(&steps, TL_W, 24).iter().enumerate().map(|(k, (x, w))| (first + k, TL_X + x, *w)).collect()
    }

    fn song_view(&mut self, c: &mut Canvas, f: &Frame) {
        let sh = f.sh;
        self.items.clear();
        let n = sh.song.len();
        let playing_sec = sh.sec.load(Relaxed);
        let running = sh.clock.running();
        let (la, lb) = sh.song.loop_range();
        let looping = sh.song.looping();
        // ---- the arrangement timeline
        let lane_h = TL_LANE_H;
        if n == 0 {
            c.text("NO SECTIONS YET - PRESS ADD", TL_X + TL_W / 2, TL_LANE_Y + 26, Fnt::M, 1, DIM, 0);
        }
        let blocks = self.timeline_layout(sh);
        for &(i, bx, bw) in &blocks {
            let s = sh.song.get(i);
            let is_play = running && playing_sec == i as u32;
            c.text(&format!("{}", i + 1), bx + 3, 92, Fnt::S, 1, if is_play { ACID } else { DIM }, -1);
            for lane in 0..3 {
                let pat = s.pats[lane] as usize;
                let y = TL_LANE_Y + lane as i32 * (lane_h + 2);
                let bc = BANK_COL[(pat / N_SLOT) % 8];
                let empty = sh.pats.is_empty(lane, pat);
                let r = Rect::new(bx + 1, y, bw - 2, lane_h);
                c.rrect(r.x, r.y, r.w, r.h, 3.0, if empty { 0x15171D } else { mix(bc, BLACK, 0.62) });
                if !empty {
                    c.rect(r.x + 2, r.y, r.w - 4, 2, bc);
                    // a repeat mark per repetition
                } else {
                    c.rrect_line(r.x, r.y, r.w, r.h, 3.0, 1.0, mix(bc, BLACK, 0.7));
                }
                if bw >= 34 {
                    c.text(&pat_name(pat), r.x + 5, r.y + 5, Fnt::S, 1, if empty { DIM } else { INK }, -1);
                }
                for rep in 1..s.reps.max(1) as i32 {
                    let rx = r.x + r.w * rep / s.reps as i32;
                    c.rect_a(rx, r.y + 3, 1, r.h - 4, WHITE, 0.25);
                }
            }
            if is_play {
                c.rrect_line(bx, TL_LANE_Y - 2, bw, 3 * (lane_h + 2) + 2, 4.0, 2.0, ACID);
                let lens: Vec<usize> = (0..3).map(|p| sh.pats.len(p, s.pats[p] as usize)).collect();
                let len = *lens.iter().max().unwrap_or(&16);
                let longest = lens.iter().position(|l| *l == len).unwrap_or(0);
                let head = sh.step[longest].load(Relaxed);
                let prog = section_progress(sh.rep.load(Relaxed), s.reps as u32, if head == NONE { 0 } else { head }, len);
                let px = bx + 1 + ((bw - 2) as f32 * prog) as i32;
                c.rect_a(px - 3, TL_LANE_Y - 2, 7, 3 * (lane_h + 2) + 2, ACID, 0.22);
                c.rect(px, TL_LANE_Y - 4, 2, 3 * (lane_h + 2) + 6, WHITE);
            }
            if i == self.song_row {
                c.rrect_line(bx - 1, TL_LANE_Y - 3, bw + 2, 3 * (lane_h + 2) + 4, 4.0, 2.0, FOCUS);
            }
            if looping && i >= la && i <= lb {
                c.rect(bx + 1, TL_LANE_Y + 3 * (lane_h + 2) + 1, bw - 2, 3, MAGENTA);
            }
            self.zone(Rect::new(bx, TL_LANE_Y - 4, bw, 3 * (lane_h + 2) + 6), Hit::SongCell(i, 5));
        }
        // ---- the section table
        if n == 0 {
            c.text("EMPTY SONG - PRESS ADD", 288, 310, Fnt::M, 1, DIM, 0);
        }
        let heads = [("#", 48), ("BASS 1", 100), ("BASS 2", 100), ("DRUMS", 100), ("REPS", 90), ("TEMPO", 110)];
        for row in 0..SONG_ROWS {
            let i = self.song_scroll + row;
            if i >= n {
                break;
            }
            let s = sh.song.get(i);
            let y = 205 + row as i32 * 30;
            let is_play = playing_sec == i as u32 && running;
            let in_loop = looping && i >= la && i <= lb;
            let bg = if is_play { mix(GRAPHITE_HI, ACID, 0.30) } else if in_loop { mix(GRAPHITE_HI, MAGENTA, 0.16) } else { mix(GRAPHITE, BLACK, 0.35) };
            c.rrect(12, y, 552, 28, 5.0, bg);
            let vals = [format!("{}", i + 1), pat_name(s.pats[0] as usize), pat_name(s.pats[1] as usize), pat_name(s.pats[2] as usize), format!("x{}", s.reps), if s.tempo == 0 { "-".to_string() } else { format!("{}", s.tempo) }];
            let mut x = 14;
            for (fi, (_, w)) in heads.iter().enumerate() {
                let r = Rect::new(x, y + 1, *w - 4, 26);
                let selected = i == self.song_row && fi > 0 && fi - 1 == self.song_field.min(4);
                if selected {
                    c.rrect_line(r.x, r.y, r.w, r.h, 5.0, 2.0, FOCUS);
                }
                let colr = match fi {
                    1 => ACID,
                    2 => CYAN,
                    3 => ORANGE,
                    _ => INK,
                };
                c.text(&vals[fi], r.x + r.w / 2, r.y + 5, Fnt::M, 1, if is_play && fi == 0 { BG0 } else { colr }, 0);
                self.zone(r, Hit::SongCell(i, if fi > 0 { fi - 1 } else { 5 }));
                x += w;
            }
            if is_play {
                c.text(">", 18, y + 6, Fnt::M, 1, ACID, -1);
            }
            if in_loop && i == la {
                c.text("L", 548, y + 6, Fnt::M, 1, MAGENTA, -1);
            }
            if in_loop && i == lb && lb != la {
                c.text("E", 548, y + 6, Fnt::M, 1, MAGENTA, -1);
            }
        }
        // ---- controls
        let bx = 576;
        let rowy = |k: i32| 188 + k * 38;
        let ops = [("ADD", Op::SongAdd), ("INSERT", Op::SongInsert), ("DELETE", Op::SongDelete), ("DUPLICATE", Op::SongDup)];
        for (i, (t, op)) in ops.iter().enumerate() {
            self.button(c, Rect::new(bx + (i as i32 % 2) * 110, rowy(i as i32 / 2), 104, 32), t, false, ACID, Hit::Op(*op));
        }
        self.button(c, Rect::new(bx, rowy(2), 104, 32), "FIELD -", false, CYAN, Hit::Op(Op::FieldDown));
        self.button(c, Rect::new(bx + 110, rowy(2), 104, 32), "FIELD +", false, CYAN, Hit::Op(Op::FieldUp));
        self.button(c, Rect::new(bx, rowy(3), 214, 32), "PLAY FROM HERE", false, ACID, Hit::Op(Op::SongPlayFrom));
        self.button(c, Rect::new(bx, rowy(4), 104, 32), "LOOP", looping, MAGENTA, Hit::Op(Op::SongLoop));
        self.button(c, Rect::new(bx + 110, rowy(4), 50, 32), "A", false, MAGENTA, Hit::Op(Op::SongLoopA));
        self.button(c, Rect::new(bx + 164, rowy(4), 50, 32), "B", false, MAGENTA, Hit::Op(Op::SongLoopB));
        self.button(c, Rect::new(bx, rowy(5), 104, 32), "UP", false, INK, Hit::Op(Op::ScrollUp));
        self.button(c, Rect::new(bx + 110, rowy(5), 104, 32), "DOWN", false, INK, Hit::Op(Op::ScrollDown));
        self.button(c, Rect::new(bx, rowy(6), 214, 32), if sh.is_song() { "SONG MODE ON" } else { "SONG MODE OFF" }, sh.is_song(), MAGENTA, Hit::Mode);
        let fields = ["BASS 1", "BASS 2", "DRUMS", "REPS", "TEMPO"];
        let _ = self.reg(Act::SongField);
        if !f.status.is_empty() {
            c.text(f.status, 8, 458, Fnt::M, 1, INK, -1);
        } else {
            c.text(&format!("SECTION {}/{}   FIELD {}", if n == 0 { 0 } else { self.song_row + 1 }, n, fields[self.song_field.min(4)]), 8, 458, Fnt::M, 1, DIM, -1);
            if sh.is_song() && running && playing_sec != NONE {
                c.text(&format!("PLAYING {} REPEAT {}", playing_sec + 1, sh.rep.load(Relaxed) + 1), 400, 458, Fnt::M, 1, ACID, -1);
            }
        }
    }

    // ---------------------------------------------------------------- frame
    /// Follow the meters, the gain-reduction hold and the bass envelopes by the time since the last picture.
    pub(super) fn advance(&mut self, f: &Frame) {
        let sh = f.sh;
        self.dt = (f.secs - self.last_secs).clamp(0.0, 0.1);
        self.last_secs = f.secs;
        let dt = self.dt;
        for p in 0..3 {
            self.peaks[p].update(meter_pos(sh.meter[p].get()), dt);
        }
        self.peaks[3].update(meter_pos(sh.out_peak.get()), dt);
        self.gr_hold.update((sh.gr_db.get() / 12.0).clamp(0.0, 1.0), dt);
        let running = sh.clock.running();
        for b in 0..2 {
            let cur = sh.cur_pat(b);
            let head = sh.step[b].load(Relaxed);
            let here = running && sh.play_pat[b].load(Relaxed) as usize == cur;
            if here && head != NONE && head != self.last_head[b] {
                let st = sh.pats.bass(b, cur, head as usize);
                if st.kind == Kind::Note {
                    self.env[b].trigger(st.accent, st.slide);
                }
            }
            self.last_head[b] = if here { head } else { NONE };
            self.env[b].tick(dt, sh.val(bass_p(b, B_DEC)));
        }
    }

    pub fn paint(&mut self, c: &mut Canvas, f: &Frame) {
        self.zones.clear();
        self.advance(f);
        let vi = self.view.index();
        match self.cache[vi].as_ref() {
            Some(bg) if bg.len() == c.px.len() => c.px.copy_from_slice(bg),
            _ => {
                Self::plates(c, self.view);
                self.cache[vi] = Some(c.px.clone());
            }
        }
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

#[allow(dead_code)]
const _: f32 = PI;
