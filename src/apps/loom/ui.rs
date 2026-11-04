//! Loom's screen as data. Each view is built as a list of typed items
//! (`SeqItem`: key, note, cell, slider, scroll bar ...) in a 784 x 360
//! space, drawn by the dedicated `SeqPanel`, plus a list of widgets (the
//! things that can be tapped, dragged or focused). The same widget list
//! answers the pointer (touch, mouse) and the D-pad, so everything that can be
//! touched can be reached with the arrows and SELECT.

use super::ctl::{Algo, Ctl, ALGOS, REC_MODES, REC_Q};
use super::model::*;
use crate::app::SeqItem;
use std::sync::atomic::Ordering::Relaxed;

pub const W: f32 = 784.0;
pub const H: f32 = 360.0;
pub type R = (f32, f32, f32, f32);

pub const K_PANEL: u8 = 0;
pub const K_BTN: u8 = 1;
pub const K_CELL: u8 = 2;
pub const K_NOTE: u8 = 3;
pub const K_KEY: u8 = 4;
pub const K_LABEL: u8 = 5;
pub const K_LINE: u8 = 6;
pub const K_BAR: u8 = 7;
pub const K_SLIDER: u8 = 8;
pub const K_PLAYHEAD: u8 = 9;
pub const K_SCROLL: u8 = 10;
pub const K_TAB: u8 = 11;
pub const K_LANE: u8 = 12;

pub const TRACK_RGB: [u32; 16] = [
    0xE8574A, 0xF0A03C, 0xE6C84A, 0xBFD94F, 0x7ED66A, 0x4DCC9C, 0x4DC4D8, 0x4D9DE8, 0x6C7CF0, 0x9A74E6, 0xC46FD9, 0xE06FB4, 0xD98A6A, 0xB0A48A, 0x8FB4C4, 0xC4C4C4,
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Tracks,
    Roll,
    Fx,
    Song,
    Mod,
}
pub const VIEWS: [View; 5] = [View::Tracks, View::Roll, View::Fx, View::Song, View::Mod];
impl View {
    pub fn name(self) -> &'static str {
        match self {
            View::Tracks => "TRACKS",
            View::Roll => "ROLL",
            View::Fx => "FX",
            View::Song => "SONG",
            View::Mod => "MOD",
        }
    }
    pub fn step(self, d: i32) -> View {
        let i = VIEWS.iter().position(|v| *v == self).unwrap_or(0) as i32;
        VIEWS[(i + d).rem_euclid(5) as usize]
    }
}

/// Stepper and slider targets.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum P {
    NLen,
    NVel,
    NChance,
    NCond,
    NRatch,
    NRoll,
    NUtime,
    NLock,
    NLockV,
    Grid,
    RecQ,
    RecMode,
    PunchIn,
    PunchOut,
    PlaysInto,
    PatMap,
    Root,
    Scale,
    PatSel,
    PatLen,
    Mode,
    Kind,
    LoopIn,
    LoopOut,
    Algo,
    EuK,
    EuN,
    EuR,
    Chord,
    Transp,
    Track,
    FxKind(u8),
    FxP(u8, u8),
    LfoShape(u8),
    LfoRate(u8),
    LfoDepth(u8),
    MxLfo(u8),
    MxTrack(u8),
    MxDest(u8),
    MxAmt(u8),
    SongSec(u8),
    SongBars(u8),
    ModBase(u8),
    Section,
    Slot,
    Oct,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum B {
    Save,
    Load,
    NewProj,
    Play,
    Rec,
    Tap,
    Quant,
    Undo,
    Redo,
    Metro,
    BpmDn,
    BpmUp,
    Page,
    Erase,
    ZxIn,
    ZxOut,
    ZyIn,
    ZyOut,
    Apply,
    Copy,
    Paste,
    Clear,
    Euclid,
    FxOn(u8),
    FxUp(u8),
    FxDown(u8),
    Follow,
    Leader,
    Capture,
    SecEdit,
    SongAdd,
    SongDel(u8),
    SongClear,
    SongPlay,
    SnapMode,
    ClearLane,
    AutoRec,
    Lane(u8),
    Fill,
    ScaleLock,
    UndoLayer,
    Ghost,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Id {
    Tab(View),
    Btn(B),
    Stp(P, i8),
    Slider(P),
    Cell(u8, u8),
    Mute(u8),
    Name(u8),
    Roll,
    VelLane,
    Auto,
    Ruler,
    KeyCol,
    TrackBar,
    SongBar,
    Sec(u8),
    Snap(u8),
    Fx(u8),
}

impl Id {
    pub fn adjustable(self) -> bool {
        matches!(self, Id::Stp(..) | Id::Slider(_))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Wid {
    pub r: R,
    pub id: Id,
}

pub fn inside(r: R, x: f32, y: f32) -> bool {
    x >= r.0 && y >= r.1 && x < r.0 + r.2 && y < r.1 + r.3
}

/// The widget the arrow `dir` reaches from `cur`.
pub fn nav(widgets: &[Wid], cur: Id, dir: (i32, i32)) -> Option<Id> {
    let here = widgets.iter().find(|w| w.id == cur)?;
    let (cx, cy) = (here.r.0 + here.r.2 * 0.5, here.r.1 + here.r.3 * 0.5);
    let mut best: Option<(f32, Id)> = None;
    for w in widgets {
        if w.id == cur {
            continue;
        }
        let (x, y) = (w.r.0 + w.r.2 * 0.5, w.r.1 + w.r.3 * 0.5);
        let (dx, dy) = (x - cx, y - cy);
        let (along, across) = match dir {
            (1, _) => (dx, dy.abs()),
            (-1, _) => (-dx, dy.abs()),
            (_, 1) => (dy, dx.abs()),
            _ => (-dy, dx.abs()),
        };
        if along < 4.0 {
            continue;
        }
        let score = along + 3.0 * across;
        if best.map_or(true, |(s, _)| score < s) {
            best = Some((score, w.id));
        }
    }
    best.map(|(_, id)| id)
}

#[derive(Default)]
pub struct Fr {
    pub items: Vec<SeqItem>,
    pub wids: Vec<Wid>,
    pub focus: Option<Id>,
}

impl Fr {
    #[allow(clippy::too_many_arguments)]
    pub fn item(&mut self, kind: u8, r: R, text: &str, tone: u8, v: f32, on: bool, sel: bool, rgb: u32) {
        self.items.push(SeqItem { kind, x: r.0, y: r.1, w: r.2, h: r.3, tone, text: text.to_string(), v, v2: 0.0, on, sel, rgb });
    }
    pub fn panel(&mut self, r: R, tone: u8) {
        self.item(K_PANEL, r, "", tone, 0.0, false, false, 0);
    }
    /// align 0 left, 1 centre, 2 right.
    pub fn label(&mut self, r: R, text: &str, tone: u8, align: u8) {
        self.item(K_LABEL, r, text, tone, align as f32, false, false, 0);
    }
    pub fn line(&mut self, r: R, tone: u8) {
        self.item(K_LINE, r, "", tone, 0.0, false, false, 0);
    }
    pub fn add(&mut self, id: Id, r: R) {
        self.wids.push(Wid { r, id });
    }
    fn foc(&self, id: Id) -> bool {
        self.focus == Some(id)
    }
    pub fn button(&mut self, id: Id, r: R, text: &str, on: bool, rgb: u32) {
        let f = self.foc(id);
        self.item(K_BTN, (r.0 + 1.0, r.1 + 1.0, r.2 - 2.0, r.3 - 2.0), text, 1, 0.0, on, f, rgb);
        self.add(id, r);
    }
    pub fn tab(&mut self, id: Id, r: R, text: &str, on: bool) {
        let f = self.foc(id);
        self.item(K_TAB, (r.0 + 1.0, r.1 + 1.0, r.2 - 2.0, r.3 - 2.0), text, 1, 0.0, on, f, 0);
        self.add(id, r);
    }
    /// [-] value [+], `r` is the whole 3-part widget.
    pub fn stepper(&mut self, p: P, r: R, label: &str, value: &str, enabled: bool) {
        let bw = 36.0;
        let (m, l) = ((r.0 + bw, r.1, r.2 - 2.0 * bw, r.3), Id::Stp(p, -1));
        let f = self.foc(Id::Stp(p, -1)) || self.foc(Id::Stp(p, 1));
        self.item(K_BTN, (r.0 + 1.0, r.1 + 1.0, bw - 2.0, r.3 - 2.0), "-", if enabled { 1 } else { 0 }, 0.0, false, self.foc(l), 0);
        self.item(K_BTN, (r.0 + r.2 - bw + 1.0, r.1 + 1.0, bw - 2.0, r.3 - 2.0), "+", if enabled { 1 } else { 0 }, 0.0, false, self.foc(Id::Stp(p, 1)), 0);
        self.item(K_PANEL, (m.0, m.1 + 1.0, m.2, m.3 - 2.0), "", 0, 0.0, false, f, 0);
        self.label((m.0 + 2.0, m.1 + 2.0, m.2 - 4.0, 13.0), label, 0, 1);
        self.label((m.0 + 2.0, m.1 + 15.0, m.2 - 4.0, 19.0), value, if enabled { 2 } else { 0 }, 1);
        self.add(Id::Stp(p, -1), (r.0, r.1, bw, r.3));
        self.add(Id::Stp(p, 1), (r.0 + r.2 - bw, r.1, bw, r.3));
    }
    /// A single box that steps its value on every tap (and both ways from the D-pad).
    pub fn cycler(&mut self, p: P, r: R, label: &str, value: &str) {
        let f = self.foc(Id::Stp(p, 1)) || self.foc(Id::Stp(p, -1));
        self.item(K_BTN, (r.0 + 1.0, r.1 + 1.0, r.2 - 2.0, r.3 - 2.0), "", 1, 0.0, false, f, 0);
        self.label((r.0 + 2.0, r.1 + 2.0, r.2 - 4.0, 13.0), label, 0, 1);
        self.label((r.0 + 2.0, r.1 + 15.0, r.2 - 4.0, 19.0), value, 2, 1);
        self.add(Id::Stp(p, 1), r);
    }
    /// A horizontal slider that fills with `norm`.
    pub fn slider(&mut self, p: P, r: R, label: &str, value: &str, norm: f32, rgb: u32) {
        let f = self.foc(Id::Slider(p));
        self.item(K_SLIDER, (r.0 + 1.0, r.1 + 1.0, r.2 - 2.0, r.3 - 2.0), "", 1, norm.clamp(0.0, 1.0), false, f, rgb);
        self.label((r.0 + 4.0, r.1 + 2.0, r.2 - 8.0, 13.0), label, 0, 0);
        self.label((r.0 + 4.0, r.1 + 15.0, r.2 - 8.0, 19.0), value, 2, 0);
        self.add(Id::Slider(p), r);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Drag {
    None,
    Move { idx: usize, dt: i64, dk: i32, started: bool },
    Resize { idx: usize, started: bool },
    Vel,
    Auto,
    Slider(P, R),
    Scroll(Id),
}

pub const ZOOMX: [f32; 5] = [3.0, 6.0, 12.0, 24.0, 48.0];
pub const ZOOMY: [f32; 4] = [11.0, 14.0, 20.0, 28.0];
pub const GRIDS: [(&str, i64); 5] = [("1/64", 12), ("1/32", 24), ("1/16", 48), ("1/8", 96), ("1/4", 192)];

pub const CX: f32 = 44.0;
pub const CY: f32 = 52.0;
pub const CW: f32 = 700.0;
pub const CH: f32 = 140.0;

pub struct Ui {
    pub view: View,
    pub layer: usize,
    pub focus: Id,
    pub t0: usize,
    pub sec_edit: Option<u8>,
    pub snap_store: bool,
    pub sec_sel: usize,
    pub song_sel: usize,
    pub song0: usize,
    pub page: usize,
    pub erase: bool,
    /// The roll also shows the playing patterns of the other tracks, dimmed.
    pub ghost: bool,
    pub zx: usize,
    pub zy: usize,
    pub grid: usize,
    pub left: i64,
    pub top_key: i32,
    pub sel_note: Option<usize>,
    pub cur_tick: i64,
    pub cur_key: u8,
    pub new_vel: u8,
    pub lane: usize,
    pub wids: Vec<Wid>,
    drag: Drag,
    down: bool,
    pub status: String,
    status_age: u32,
    pub algo: usize,
    pub clear_armed: u32,
    pub frames: u32,
    pub base_key: u8,
    pub chord_deg: usize,
    pub slot: usize,
    /// Scroll the roll to the notes the next time it is drawn.
    pub fit: bool,
}

impl Ui {
    pub fn new() -> Ui {
        Ui {
            view: View::Tracks,
            layer: 0,
            focus: Id::Cell(0, 0),
            t0: 0,
            sec_edit: None,
            snap_store: false,
            sec_sel: 0,
            song_sel: 0,
            song0: 0,
            page: 0,
            erase: false,
            ghost: false,
            zx: 2,
            zy: 1,
            grid: 2,
            left: 0,
            top_key: 84,
            sel_note: None,
            cur_tick: 0,
            cur_key: 60,
            new_vel: 100,
            lane: 0,
            wids: Vec::new(),
            drag: Drag::None,
            down: false,
            status: String::new(),
            status_age: 0,
            algo: 0,
            clear_armed: 0,
            frames: 0,
            base_key: 48,
            chord_deg: 0,
            slot: 1,
            fit: true,
        }
    }

    pub fn say(&mut self, s: impl Into<String>) {
        self.status = s.into();
        self.status_age = 0;
    }

    pub fn tick(&mut self) {
        self.frames = self.frames.wrapping_add(1);
        self.status_age += 1;
        if self.status_age > 300 {
            self.status.clear();
        }
        self.clear_armed = self.clear_armed.saturating_sub(1);
    }

    pub fn grid_ticks(&self) -> i64 {
        GRIDS[self.grid.min(4)].1
    }

    pub fn ppx(&self) -> f32 {
        ZOOMX[self.zx.min(4)]
    }

    fn drum(&self, c: &Ctl) -> bool {
        c.cfg(c.sel).kind == Kind::Drum
    }

    pub fn row_h(&self, c: &Ctl) -> f32 {
        if self.drum(c) {
            CH / DRUM_VOICES as f32
        } else {
            ZOOMY[self.zy.min(3)]
        }
    }

    pub fn rows(&self, c: &Ctl) -> usize {
        if self.drum(c) {
            DRUM_VOICES
        } else {
            (CH / self.row_h(c)).floor() as usize
        }
    }

    pub fn key_of_row(&self, c: &Ctl, r: usize) -> u8 {
        if self.drum(c) {
            DRUM_KEYS[DRUM_VOICES - 1 - r.min(DRUM_VOICES - 1)]
        } else {
            (self.top_key - r as i32).clamp(0, 127) as u8
        }
    }

    pub fn row_of_key(&self, c: &Ctl, k: u8) -> Option<usize> {
        if self.drum(c) {
            DRUM_KEYS.iter().position(|x| *x == k).map(|i| DRUM_VOICES - 1 - i)
        } else {
            let r = self.top_key - k as i32;
            (r >= 0 && (r as usize) < self.rows(c)).then_some(r as usize)
        }
    }

    pub fn x_of_tick(&self, tick: i64) -> f32 {
        CX + (tick - self.left) as f32 * self.ppx() / STEP as f32
    }

    pub fn tick_of_x(&self, x: f32) -> i64 {
        self.left + ((x - CX) * STEP as f32 / self.ppx()).floor() as i64
    }

    fn snap(&self, t: i64) -> i64 {
        let g = self.grid_ticks();
        (t.div_euclid(g)) * g
    }

    fn span_ticks(&self) -> i64 {
        (CW * STEP as f32 / self.ppx()) as i64
    }

    fn clamp_left(&mut self, c: &Ctl) {
        let len = c.pd(c.sel, c.edit_pat()).len_ticks();
        let max = (len - self.span_ticks() / 2).max(0);
        self.left = self.left.clamp(0, max);
    }

    pub fn set_view(&mut self, v: View) {
        if self.view != v {
            self.view = v;
            self.fit = true;
            self.drag = Drag::None;
            self.focus = match v {
                View::Tracks => Id::Cell(0, 0),
                View::Roll => Id::Roll,
                View::Fx => Id::Stp(P::FxKind(0), 1),
                View::Song => Id::Sec(0),
                View::Mod => Id::Stp(P::LfoShape(0), 1),
            };
        }
    }

    // -------------------------------------------------------- value plumbing

    fn sel_pd<'a>(&self, c: &'a Ctl) -> &'a PatData {
        c.pd(c.sel, c.edit_pat())
    }

    fn note(&self, c: &Ctl) -> Option<Note> {
        self.sel_note.and_then(|i| self.sel_pd(c).notes.get(i).copied())
    }

    pub fn p_text(&self, c: &Ctl, p: P) -> (String, bool) {
        let t = c.sel;
        let n = self.note(c);
        let nn = |f: &dyn Fn(&Note) -> String| n.as_ref().map_or(("--".to_string(), false), |x| (f(x), true));
        match p {
            P::NLen => nn(&|x| format!("{:.2} st", x.len as f32 / STEP as f32)),
            P::NVel => nn(&|x| x.vel.to_string()),
            P::NChance => nn(&|x| format!("{}%", x.chance)),
            P::NCond => nn(&|x| cond_name(x.cond)),
            P::NRatch => nn(&|x| format!("x{}", x.ratchet)),
            P::NRoll => nn(&|x| ["EVEN", "RISE", "FALL"][x.roll.min(2) as usize].to_string()),
            P::NUtime => nn(&|x| format!("{:+}", x.utime)),
            P::NLock => nn(&|x| ["OFF", "MOD A", "MOD B"][x.lock.min(2) as usize].to_string()),
            P::NLockV => nn(&|x| if x.lock == 0 { "--".into() } else { x.lockv.to_string() }),
            P::Grid => (GRIDS[self.grid].0.to_string(), true),
            P::RecQ => (REC_Q[c.rec_quant as usize].0.to_string(), true),
            P::RecMode => (REC_MODES[self.rec_mode_i(c)].to_string(), true),
            P::PunchIn => {
                let (pi, po) = (c.sh.punch_in.load(Relaxed), c.sh.punch_out.load(Relaxed));
                (if po > pi { format!("{}", pi + 1) } else { "OFF".to_string() }, true)
            }
            P::PunchOut => {
                let (pi, po) = (c.sh.punch_in.load(Relaxed), c.sh.punch_out.load(Relaxed));
                (if po > pi { format!("{po}") } else { "OFF".to_string() }, true)
            }
            P::PlaysInto => (c.plays_into(t), true),
            P::PatMap => (["RANGE 0-1", "V/OCT"][c.sh.tr[t].patmap.load(Relaxed).clamp(0, 1) as usize].to_string(), true),
            P::Root => (NOTE_NAMES[c.p.root as usize].to_string(), true),
            P::Scale => (SCALES[c.p.scale as usize].0.to_string(), true),
            P::PatSel => (format!("{}", c.edit_pat() + 1), true),
            P::PatLen => (format!("{} st", self.sel_pd(c).len), true),
            P::Mode => (c.cfg(t).mode.name().to_string(), true),
            P::Kind => (c.cfg(t).kind.name().to_string(), true),
            P::LoopIn => (format!("{}", c.cfg(t).ls + 1), true),
            P::LoopOut => (if c.cfg(t).le == 0 { "END".into() } else { c.cfg(t).le.to_string() }, true),
            P::Algo => (ALGOS[self.algo].0.to_string(), true),
            P::EuK => (c.euclid.0.to_string(), true),
            P::EuN => (c.euclid.1.to_string(), true),
            P::EuR => (c.euclid.2.to_string(), true),
            P::Chord => (CHORDS[c.cfg(t).chord as usize].0.to_string(), true),
            P::Transp => (format!("{:+}", c.cfg(t).transpose), true),
            P::Track => (format!("T{}", t + 1), true),
            P::FxKind(s) => (FX_NAMES[c.p.tracks[t].fx[s as usize].kind as usize].to_string(), true),
            P::FxP(s, i) => {
                let sl = c.p.tracks[t].fx[s as usize];
                (fx_param_text(sl.kind, i as usize, sl.p), sl.kind != 0)
            }
            P::LfoShape(i) => (LFO_SHAPES[c.p.lfos[i as usize].shape as usize % 5].to_string(), true),
            P::LfoRate(i) => (lfo_rate_name(c.p.lfos[i as usize].rate), true),
            P::LfoDepth(i) => (format!("{}%", c.p.lfos[i as usize].depth as u32 * 100 / 127), true),
            P::MxLfo(i) => (format!("LFO {}", c.p.matrix[i as usize].lfo + 1), true),
            P::MxTrack(i) => {
                let m = c.p.matrix[i as usize];
                (if m.track == NONE8 { "OFF".into() } else { format!("T{}", m.track + 1) }, true)
            }
            P::MxDest(i) => (DEST_NAMES[c.p.matrix[i as usize].dest as usize % 5].to_string(), true),
            P::MxAmt(i) => (format!("{:+}%", c.p.matrix[i as usize].amount), true),
            P::SongSec(i) => c.p.song.get(i as usize).map_or(("--".into(), false), |s| (format!("S{}", s.section + 1), true)),
            P::SongBars(i) => c.p.song.get(i as usize).map_or(("--".into(), false), |s| (format!("{} bar", s.bars), true)),
            P::ModBase(l) => (format!("{}", if l == 0 { c.cfg(t).mod_a } else { c.cfg(t).mod_b }), true),
            P::Section => (format!("{}", self.sec_sel + 1), true),
            P::Slot => (format!("{}{}", self.slot, if super::persist::exists(self.slot) { " *" } else { "" }), true),
            P::Oct => (format!("C{}", self.base_key as i32 / 12 - 1), true),
        }
    }

    fn rec_mode_i(&self, c: &Ctl) -> usize {
        c.sh.rec_mode.load(Relaxed).clamp(0, 2) as usize
    }

    pub fn p_adjust(&mut self, c: &mut Ctl, p: P, d: i32) {
        let t = c.sel;
        let ep = c.edit_pat();
        let sel = self.sel_note;
        let note = |c: &mut Ctl, f: &dyn Fn(&mut Note)| {
            if let Some(i) = sel {
                c.update_note(t, ep, i, |n| f(n));
            }
        };
        match p {
            P::NLen => note(c, &|n| n.len = (n.len as i64 + d as i64 * 12).clamp(1, 65535) as u32),
            P::NVel => note(c, &|n| n.vel = (n.vel as i32 + d * 4).clamp(1, 127) as u8),
            P::NChance => note(c, &|n| n.chance = (n.chance as i32 + d * 5).clamp(1, 100) as u8),
            P::NCond => note(c, &|n| n.cond = (n.cond as i32 + d).rem_euclid(COND_COUNT as i32) as u8),
            P::NRatch => note(c, &|n| n.ratchet = (n.ratchet as i32 + d).clamp(1, 8) as u8),
            P::NRoll => note(c, &|n| n.roll = (n.roll as i32 + d).rem_euclid(3) as u8),
            P::NUtime => note(c, &|n| n.utime = (n.utime as i32 + d * 4).clamp(-48, 47) as i8),
            P::NLock => note(c, &|n| n.lock = (n.lock as i32 + d).rem_euclid(3) as u8),
            P::NLockV => note(c, &|n| n.lockv = (n.lockv as i32 + d * 8).clamp(0, 127) as u8),
            P::Grid => self.grid = (self.grid as i32 + d).clamp(0, 4) as usize,
            P::RecQ => c.rec_quant = (c.rec_quant as i32 + d).rem_euclid(REC_Q.len() as i32) as u8,
            P::RecMode => c.sh.rec_mode.store(((self.rec_mode_i(c) as i32 + d).rem_euclid(REC_MODES.len() as i32)) as i32, Relaxed),
            P::PunchIn | P::PunchOut => {
                // Steps 1..: IN is the first step recorded, OUT the last. Either one first switches punch on around the cursor's pattern.
                let len = c.pd(t, ep).len as i32;
                let (mut pi, mut po) = (c.sh.punch_in.load(Relaxed), c.sh.punch_out.load(Relaxed));
                if po <= pi {
                    pi = 0;
                    po = len.min(16);
                } else if p == P::PunchIn {
                    pi = (pi + d).clamp(0, po - 1);
                } else {
                    po = (po + d).clamp(pi + 1, len.max(pi + 1));
                }
                c.sh.punch_in.store(pi, Relaxed);
                c.sh.punch_out.store(po, Relaxed);
            }
            P::PlaysInto => c.step_plays_into(t, d),
            P::PatMap => c.sh.tr[t].patmap.store((c.sh.tr[t].patmap.load(Relaxed) + d).rem_euclid(2), Relaxed),
            P::Root => c.set_scale((c.p.root as i32 + d).rem_euclid(12) as u8, c.p.scale),
            P::Scale => c.set_scale(c.p.root, (c.p.scale as i32 + d).rem_euclid(SCALES.len() as i32) as u8),
            P::PatSel => {
                c.ed[t] = (c.ed[t] as i32 + d).rem_euclid(PATS as i32) as u8;
                self.sel_note = None;
            }
            P::PatLen => {
                let l = c.pd(t, ep).len as i32;
                let step = if l >= 64 { 16 } else if l >= 16 { 4 } else { 1 };
                c.set_len(t, ep, (l + d * step).clamp(1, MAX_STEPS as i32) as usize);
            }
            P::Mode => c.set_mode(t, RunMode::from_id((c.cfg(t).mode.id() as i32 + d).rem_euclid(4) as u8)),
            P::Kind => c.set_kind(t, Kind::from_id((c.cfg(t).kind.id() as i32 + d).rem_euclid(KINDS.len() as i32) as u8)),
            P::LoopIn => {
                let cfg = *c.cfg(t);
                let ls = (cfg.ls as i32 + d).clamp(0, c.pd(t, ep).len as i32 - 1) as u16;
                c.set_loop(t, ls, cfg.le);
            }
            P::LoopOut => {
                let cfg = *c.cfg(t);
                let len = c.pd(t, ep).len as i32;
                let cur = if cfg.le == 0 { len } else { cfg.le as i32 };
                let le = (cur + d).clamp(cfg.ls as i32 + 1, len);
                c.set_loop(t, cfg.ls, if le >= len { 0 } else { le as u16 });
            }
            P::Algo => self.algo = (self.algo as i32 + d).rem_euclid(ALGOS.len() as i32) as usize,
            P::EuK => c.euclid.0 = (c.euclid.0 as i32 + d).clamp(0, 16) as u8,
            P::EuN => c.euclid.1 = (c.euclid.1 as i32 + d).clamp(1, 16) as u8,
            P::EuR => c.euclid.2 = (c.euclid.2 as i32 + d).rem_euclid(16) as u8,
            P::Chord => c.set_chord(t, (c.cfg(t).chord as i32 + d).rem_euclid(CHORDS.len() as i32) as usize),
            P::Transp => c.set_transpose(t, c.cfg(t).transpose as i32 + d),
            P::Track => {
                c.select_track((t as i32 + d).rem_euclid(TRACKS as i32) as usize);
                self.sel_note = None;
            }
            P::FxKind(s) => {
                let k = (c.p.tracks[t].fx[s as usize].kind as i32 + d).rem_euclid(FX_COUNT as i32) as u8;
                c.set_fx(t, s as usize, k);
            }
            P::FxP(s, i) => {
                let v = c.p.tracks[t].fx[s as usize].p[i as usize] as i32;
                c.set_fx_param(t, s as usize, i as usize, v + d * 4);
            }
            P::LfoShape(i) => {
                let mut l = c.p.lfos[i as usize];
                l.shape = (l.shape as i32 + d).rem_euclid(5) as u8;
                c.set_lfo(i as usize, l);
            }
            P::LfoRate(i) => {
                let mut l = c.p.lfos[i as usize];
                l.rate = (l.rate as i32 + d).clamp(0, 7) as u8;
                c.set_lfo(i as usize, l);
            }
            P::LfoDepth(i) => {
                let mut l = c.p.lfos[i as usize];
                l.depth = (l.depth as i32 + d * 6).clamp(0, 127) as u8;
                c.set_lfo(i as usize, l);
            }
            P::MxLfo(i) => {
                let mut m = c.p.matrix[i as usize];
                m.lfo = (m.lfo as i32 + d).rem_euclid(LFOS as i32) as u8;
                c.set_matrix(i as usize, m);
            }
            P::MxTrack(i) => {
                let mut m = c.p.matrix[i as usize];
                let cur = if m.track == NONE8 { -1 } else { m.track as i32 };
                let n = (cur + d).clamp(-1, TRACKS as i32 - 1);
                m.track = if n < 0 { NONE8 } else { n as u8 };
                c.set_matrix(i as usize, m);
            }
            P::MxDest(i) => {
                let mut m = c.p.matrix[i as usize];
                m.dest = (m.dest as i32 + d).rem_euclid(5) as u8;
                c.set_matrix(i as usize, m);
            }
            P::MxAmt(i) => {
                let mut m = c.p.matrix[i as usize];
                m.amount = (m.amount as i32 + d * 5).clamp(-100, 100) as i8;
                c.set_matrix(i as usize, m);
            }
            P::SongSec(i) => c.song_edit(i as usize, d, 0),
            P::SongBars(i) => c.song_edit(i as usize, 0, d),
            P::ModBase(l) => {
                let cur = if l == 0 { c.cfg(t).mod_a } else { c.cfg(t).mod_b } as i32;
                c.set_mod_base(t, l as usize, (cur + d * 4).clamp(0, 127) as u8);
            }
            P::Section => self.sec_sel = (self.sec_sel as i32 + d).rem_euclid(SECTIONS as i32) as usize,
            P::Slot => self.slot = (self.slot as i32 - 1 + d).rem_euclid(super::persist::SLOTS as i32) as usize + 1,
            P::Oct => self.base_key = (self.base_key as i32 + d * 12).clamp(12, 96) as u8,
        }
    }

    /// Sliders: (norm, adjust to norm).
    fn p_norm(&self, c: &Ctl, p: P) -> Option<f32> {
        let t = c.sel;
        match p {
            P::FxP(s, i) => Some(c.p.tracks[t].fx[s as usize].p[i as usize] as f32 / 127.0),
            P::LfoDepth(i) => Some(c.p.lfos[i as usize].depth as f32 / 127.0),
            P::MxAmt(i) => Some((c.p.matrix[i as usize].amount as f32 + 100.0) / 200.0),
            P::ModBase(l) => Some(if l == 0 { c.cfg(t).mod_a } else { c.cfg(t).mod_b } as f32 / 127.0),
            _ => None,
        }
    }

    fn p_set_norm(&mut self, c: &mut Ctl, p: P, v: f32) {
        let v = v.clamp(0.0, 1.0);
        let t = c.sel;
        match p {
            P::FxP(s, i) => c.set_fx_param_raw(t, s as usize, i as usize, (v * 127.0).round() as i32),
            P::LfoDepth(i) => {
                let mut l = c.p.lfos[i as usize];
                l.depth = (v * 127.0).round() as u8;
                c.set_lfo(i as usize, l);
            }
            P::MxAmt(i) => {
                let mut m = c.p.matrix[i as usize];
                m.amount = ((v * 200.0 - 100.0) / 5.0).round() as i8 * 5;
                c.set_matrix(i as usize, m);
            }
            P::ModBase(l) => c.set_mod_base(t, l as usize, (v * 127.0).round() as u8),
            _ => {}
        }
    }

    // ----------------------------------------------------------------- acts

    pub fn press(&mut self, c: &mut Ctl, id: Id) {
        let t = c.sel;
        match id {
            Id::Tab(v) => self.set_view(v),
            Id::Btn(b) => self.button(c, b),
            Id::Stp(p, d) => self.p_adjust(c, p, d as i32),
            Id::Slider(_) | Id::Roll | Id::VelLane | Id::Auto | Id::Ruler | Id::KeyCol | Id::TrackBar | Id::SongBar => {}
            Id::Cell(tt, p) => {
                c.select_track(tt as usize);
                if let Some(s) = self.sec_edit {
                    let cur = c.p.sections[s as usize][tt as usize];
                    c.set_section_entry(s as usize, tt as usize, if cur == p { NONE8 } else { p });
                    c.ed[tt as usize] = p;
                    self.say(format!("Section {}: T{} plays {}", s + 1, tt + 1, if cur == p { "nothing".to_string() } else { format!("pattern {}", p + 1) }));
                } else {
                    c.launch_pattern(tt as usize, p as usize);
                    self.sel_note = None;
                }
            }
            Id::Mute(tt) => c.toggle_mute(tt as usize),
            Id::Name(tt) => {
                if c.sel == tt as usize {
                    self.set_view(View::Roll);
                } else {
                    c.select_track(tt as usize);
                    self.sel_note = None;
                }
            }
            Id::Sec(s) => {
                self.sec_sel = s as usize;
                c.launch_section(s as usize);
                self.say(format!("Section {} queued", s + 1));
            }
            Id::Snap(i) => {
                if self.snap_store {
                    c.save_snap(i as usize);
                } else if !c.recall_snap(i as usize) {
                    self.say("Empty snapshot");
                }
            }
            Id::Fx(s) => {
                let _ = (s, t);
            }
        }
    }

    pub fn button(&mut self, c: &mut Ctl, b: B) {
        let t = c.sel;
        let ep = c.edit_pat();
        match b {
            B::Play => {
                if c.clock.running() {
                    c.clock.stop();
                    c.record(false, 0);
                } else {
                    c.clock.start();
                }
            }
            B::Rec => {
                let on = !c.recording();
                c.record(on, 4);
                self.say(if on { "Recording: play the pads" } else { "Record off" });
            }
            B::Tap => {
                if let Some(b) = c.tap_tempo() {
                    self.say(format!("Tempo {b:.1}"));
                }
            }
            B::Quant => c.set_launch_q((c.p.launch_q + 1) % (Q_END + 1)),
            B::Undo => {
                if !c.undo() {
                    self.say("Nothing to undo");
                }
                self.sel_note = None;
            }
            B::Redo => {
                if !c.redo() {
                    self.say("Nothing to redo");
                }
                self.sel_note = None;
            }
            B::Metro => {
                let m = !c.sh.metro.load(Relaxed);
                c.sh.metro.store(m, Relaxed);
            }
            B::BpmDn => c.set_bpm(c.p.bpm - 1.0),
            B::BpmUp => c.set_bpm(c.p.bpm + 1.0),
            B::Page => self.page = (self.page + 1) % 4,
            B::Ghost => self.ghost = !self.ghost,
            B::UndoLayer => {
                let ok = c.undo_layer();
                self.say(if ok { "Last looper pass taken off" } else { "No looper pass to take off" });
            }
            B::Erase => self.erase = !self.erase,
            B::ZxIn => self.zx = (self.zx + 1).min(4),
            B::ZxOut => self.zx = self.zx.saturating_sub(1),
            B::ZyIn => self.zy = (self.zy + 1).min(3),
            B::ZyOut => self.zy = self.zy.saturating_sub(1),
            B::Apply => {
                let a = ALGOS[self.algo].1;
                c.algo(t, ep, a);
                self.sel_note = None;
                self.say(format!("{} applied", ALGOS[self.algo].0));
            }
            B::Copy => c.copy_pattern(t, ep),
            B::Paste => {
                if !c.paste_pattern(t, ep) {
                    self.say("Nothing copied");
                }
                self.sel_note = None;
            }
            B::Clear => {
                if self.clear_armed > 0 {
                    c.clear_pattern(t, ep);
                    self.clear_armed = 0;
                    self.sel_note = None;
                    self.say("Pattern cleared");
                } else {
                    self.clear_armed = 240;
                    self.say("Press CLEAR again to empty the pattern");
                }
            }
            B::Euclid => {
                let (k, n, r) = c.euclid;
                let key = if self.drum(c) { 36 } else { self.cur_key };
                c.algo(t, ep, Algo::Euclid { k, n, rot: r, key });
                self.sel_note = None;
            }
            B::FxOn(s) => c.toggle_fx(t, s as usize),
            B::FxUp(s) => c.move_fx(t, s as usize, -1),
            B::FxDown(s) => c.move_fx(t, s as usize, 1),
            B::Follow => c.toggle_follow(t),
            B::Leader => {
                let on = c.p.leader as usize != t;
                c.set_leader(if on { Some(t) } else { None });
            }
            B::Capture => c.capture_section(self.sec_sel),
            B::SecEdit => {
                self.sec_edit = if self.sec_edit.is_some() { None } else { Some(self.sec_sel as u8) };
                if self.sec_edit.is_some() {
                    self.set_view(View::Tracks);
                    self.say(format!("Tap cells to set section {}", self.sec_sel + 1));
                }
            }
            B::SongAdd => c.song_add(self.sec_sel as u8, 4),
            B::SongDel(i) => c.song_del(i as usize),
            B::SongClear => {
                if self.clear_armed > 0 {
                    c.song_clear();
                    self.clear_armed = 0;
                } else {
                    self.clear_armed = 240;
                    self.say("Press CLEAR again to empty the song");
                }
            }
            B::SongPlay => {
                let on = !c.sh.song_on.load(Relaxed);
                c.song_play(on);
                if on && !c.clock.running() {
                    c.clock.start();
                }
            }
            B::SnapMode => self.snap_store = !self.snap_store,
            B::ClearLane => c.clear_auto(t, ep, self.lane),
            B::AutoRec => {
                c.auto_rec = !c.auto_rec;
                c.auto_lane = self.lane;
            }
            B::Lane(l) => {
                self.lane = l as usize;
                c.auto_lane = self.lane;
            }
            B::Fill => {
                let f = !c.sh.fill.load(Relaxed);
                c.sh.fill.store(f, Relaxed);
            }
            B::ScaleLock => c.scale_lock = !c.scale_lock,
            B::Save => {
                let r = super::persist::save_to(&super::persist::dir(), &super::persist::slot_file(self.slot), &c.p);
                self.say(match r {
                    Ok(()) => format!("Saved project {}", self.slot),
                    Err(e) => format!("Save failed: {e}"),
                });
            }
            B::Load => match super::persist::load_from(&super::persist::dir(), &super::persist::slot_file(self.slot)) {
                Ok(p) => {
                    c.load_project(p);
                    self.sel_note = None;
                    self.say(format!("Loaded project {}", self.slot));
                }
                Err(_) => self.say(format!("Project {} is empty", self.slot)),
            },
            B::NewProj => {
                if self.clear_armed > 0 {
                    c.load_project(Project::default());
                    self.sel_note = None;
                    self.clear_armed = 0;
                    self.say("New empty project");
                } else {
                    self.clear_armed = 240;
                    self.say("Press NEW again to drop this project");
                }
            }
        }
    }

    // ------------------------------------------------------------- pointer

    /// Touch and mouse in panel units; (-1, -1) is the release.
    pub fn pointer(&mut self, c: &mut Ctl, x: f32, y: f32) {
        if x < 0.0 {
            self.drag = Drag::None;
            self.down = false;
            return;
        }
        let first = !self.down;
        self.down = true;
        if !first {
            self.drag_to(c, x, y);
            return;
        }
        let hit = self.wids.iter().rev().find(|w| inside(w.r, x, y)).copied();
        let Some(w) = hit else { return };
        self.focus = w.id;
        match w.id {
            Id::Roll => self.roll_down(c, x, y),
            Id::VelLane => {
                self.drag = Drag::Vel;
                self.vel_at(c, x, y, true);
            }
            Id::Auto => {
                self.drag = Drag::Auto;
                self.auto_at(c, x, y, w.r);
            }
            Id::Slider(p) => {
                self.drag = Drag::Slider(p, w.r);
                self.p_set_norm(c, p, (x - w.r.0 - 4.0) / (w.r.2 - 8.0));
            }
            Id::Ruler | Id::KeyCol | Id::TrackBar | Id::SongBar => {
                self.drag = Drag::Scroll(w.id);
                self.scroll_to(c, w.id, x, y, w.r);
            }
            id => self.press(c, id),
        }
    }

    fn drag_to(&mut self, c: &mut Ctl, x: f32, y: f32) {
        match self.drag {
            Drag::None => {}
            Drag::Slider(p, r) => self.p_set_norm(c, p, (x - r.0 - 4.0) / (r.2 - 8.0)),
            Drag::Vel => self.vel_at(c, x, y, false),
            Drag::Auto => {
                if let Some(w) = self.wids.iter().find(|w| w.id == Id::Auto).copied() {
                    self.auto_at(c, x, y, w.r);
                }
            }
            Drag::Scroll(id) => {
                if let Some(w) = self.wids.iter().find(|w| w.id == id).copied() {
                    self.scroll_to(c, id, x, y, w.r);
                }
            }
            Drag::Move { idx, dt, dk, started } => {
                let (t, p) = (c.sel, c.edit_pat());
                let Some(mut n) = c.pd(t, p).notes.get(idx).copied() else { return };
                let tick = (self.snap(self.tick_of_x(x)) - dt).clamp(0, c.pd(t, p).len_ticks() - 1);
                let row = ((y - CY) / self.row_h(c)).floor().clamp(0.0, self.rows(c) as f32 - 1.0) as usize;
                let key = (self.key_of_row(c, row) as i32 - dk).clamp(0, 127) as u8;
                if tick as u32 != n.tick || key != n.key {
                    if !started {
                        c.snapshot_pat(t, p);
                        self.drag = Drag::Move { idx, dt, dk, started: true };
                    }
                    n.tick = tick as u32;
                    n.key = key;
                    c.set_note_raw(t, p, idx, n);
                }
            }
            Drag::Resize { idx, started } => {
                let (t, p) = (c.sel, c.edit_pat());
                let Some(mut n) = c.pd(t, p).notes.get(idx).copied() else { return };
                let end = self.snap(self.tick_of_x(x)) + self.grid_ticks();
                let len = (end - n.tick as i64).clamp(self.grid_ticks().min(12), c.pd(t, p).len_ticks() - n.tick as i64);
                if len as u32 != n.len {
                    if !started {
                        c.snapshot_pat(t, p);
                        self.drag = Drag::Resize { idx, started: true };
                    }
                    n.len = len as u32;
                    c.set_note_raw(t, p, idx, n);
                }
            }
        }
    }

    fn roll_down(&mut self, c: &mut Ctl, x: f32, y: f32) {
        let (t, p) = (c.sel, c.edit_pat());
        let row = ((y - CY) / self.row_h(c)).floor().clamp(0.0, self.rows(c) as f32 - 1.0) as usize;
        let key = self.key_of_row(c, row);
        let tick = self.tick_of_x(x);
        self.cur_key = key;
        self.cur_tick = self.snap(tick).max(0);
        let hit = c.note_at(t, p, tick.max(0) as u32, key);
        match hit {
            Some(i) if self.erase => {
                c.remove_note(t, p, i);
                self.sel_note = None;
            }
            Some(i) => {
                self.sel_note = Some(i);
                let n = c.pd(t, p).notes[i];
                let end_x = self.x_of_tick((n.tick + n.len) as i64);
                if end_x - x < 9.0 && n.len as f32 * self.ppx() / STEP as f32 > 14.0 {
                    self.drag = Drag::Resize { idx: i, started: false };
                } else {
                    self.drag = Drag::Move { idx: i, dt: self.snap(tick) - n.tick as i64, dk: key as i32 - n.key as i32, started: false };
                    self.new_vel = n.vel;
                }
            }
            None if !self.erase => {
                let g = self.grid_ticks();
                let len = if self.drum(c) { g.min(24) } else { g };
                let n = Note::new(self.snap(tick).max(0) as u32, len as u32, key, self.new_vel);
                if let Some(i) = c.add_note(t, p, n) {
                    self.sel_note = Some(i);
                    self.drag = Drag::Resize { idx: i, started: true };
                }
            }
            None => {}
        }
    }

    fn vel_at(&mut self, c: &mut Ctl, x: f32, y: f32, first: bool) {
        let (t, p) = (c.sel, c.edit_pat());
        let tick = self.tick_of_x(x).max(0);
        let r = self.vel_rect();
        let v = (1.0 - (y - r.1) / r.3).clamp(0.0, 1.0);
        let vel = (v * 126.0 + 1.0) as u8;
        let near = c
            .pd(t, p)
            .notes
            .iter()
            .enumerate()
            .filter(|(_, n)| (n.tick as i64) <= tick && tick < n.tick as i64 + n.len.max(self.grid_ticks() as u32) as i64)
            .map(|(i, _)| i)
            .next();
        if let Some(i) = near {
            if first {
                c.snapshot_pat(t, p);
            }
            let mut n = c.pd(t, p).notes[i];
            if n.vel != vel {
                n.vel = vel;
                c.set_note_raw(t, p, i, n);
            }
            self.sel_note = Some(i);
            self.new_vel = vel;
        }
    }

    fn vel_rect(&self) -> R {
        (CX, 194.0, CW, 24.0)
    }

    fn auto_rect(&self) -> R {
        (0.0, 208.0, 390.0, 100.0)
    }

    fn auto_at(&mut self, c: &mut Ctl, x: f32, y: f32, r: R) {
        let (t, p) = (c.sel, c.edit_pat());
        let len = c.pd(t, p).len as usize;
        let per = len.div_ceil(32).max(1);
        let col = (((x - r.0) / (r.2 / (len.div_ceil(per)) as f32)).floor().max(0.0) as usize).min(len.div_ceil(per) - 1);
        let v = ((1.0 - (y - r.1) / r.3).clamp(0.0, 1.0) * 127.0).round() as u8;
        for s in col * per..((col + 1) * per).min(len) {
            c.set_auto(t, p, self.lane, s, v);
        }
    }

    fn scroll_to(&mut self, c: &mut Ctl, id: Id, x: f32, y: f32, r: R) {
        match id {
            Id::Ruler => {
                let len = c.pd(c.sel, c.edit_pat()).len_ticks();
                let f = ((x - r.0) / r.2).clamp(0.0, 1.0);
                self.left = (f as f64 * len as f64) as i64 - self.span_ticks() / 2;
                self.clamp_left(c);
            }
            Id::KeyCol => {
                if !self.drum(c) {
                    let f = ((y - r.1) / r.3).clamp(0.0, 1.0);
                    self.top_key = (127.0 - f * (127.0 - self.rows(c) as f32 + 1.0)).round() as i32;
                    self.top_key = self.top_key.clamp(self.rows(c) as i32 - 1, 127);
                }
            }
            Id::TrackBar => {
                let f = ((y - r.1) / r.3).clamp(0.0, 1.0);
                self.t0 = (f * (TRACKS - 8) as f32).round() as usize;
            }
            Id::SongBar => {
                let n = c.p.song.len();
                if n > 6 {
                    let f = ((y - r.1) / r.3).clamp(0.0, 1.0);
                    self.song0 = (f * (n - 6) as f32).round() as usize;
                }
            }
            _ => {}
        }
    }

    // --------------------------------------------------------------- frame

    pub fn frame(&mut self, c: &Ctl) -> (Vec<SeqItem>, Vec<Wid>) {
        let mut f = Fr { focus: Some(self.focus), ..Fr::default() };
        self.clamp_left(c);
        self.topbar(&mut f, c);
        match self.view {
            View::Tracks => self.v_tracks(&mut f, c),
            View::Roll => self.v_roll(&mut f, c),
            View::Fx => self.v_fx(&mut f, c),
            View::Song => self.v_song(&mut f, c),
            View::Mod => self.v_mod(&mut f, c),
        }
        self.wids = f.wids.clone();
        (f.items, f.wids)
    }

    fn topbar(&self, f: &mut Fr, c: &Ctl) {
        let running = c.clock.running();
        for (i, v) in VIEWS.iter().enumerate() {
            f.tab(Id::Tab(*v), (i as f32 * 56.0, 0.0, 56.0, 36.0), v.name(), self.view == *v);
        }
        f.button(Id::Btn(B::Play), (284.0, 0.0, 52.0, 36.0), if running { "STOP" } else { "PLAY" }, running, 0);
        f.button(Id::Btn(B::Rec), (338.0, 0.0, 46.0, 36.0), "REC", c.recording(), 0xE8574A);
        f.button(Id::Btn(B::BpmDn), (386.0, 0.0, 36.0, 36.0), "-", false, 0);
        f.label((422.0, 0.0, 62.0, 36.0), &format!("{:.1}", c.clock.bpm()), 2, 1);
        f.button(Id::Btn(B::BpmUp), (484.0, 0.0, 36.0, 36.0), "+", false, 0);
        f.button(Id::Btn(B::Tap), (522.0, 0.0, 42.0, 36.0), "TAP", false, 0);
        f.button(Id::Btn(B::Quant), (566.0, 0.0, 66.0, 36.0), &format!("Q {}", Q_NAMES[c.p.launch_q as usize]), false, 0);
        f.button(Id::Btn(B::Undo), (634.0, 0.0, 42.0, 36.0), "UNDO", false, 0);
        f.button(Id::Btn(B::Redo), (678.0, 0.0, 42.0, 36.0), "REDO", false, 0);
        f.button(Id::Btn(B::Metro), (722.0, 0.0, 62.0, 36.0), "CLICK", c.sh.metro.load(Relaxed), 0);
    }

    fn v_tracks(&mut self, f: &mut Fr, c: &Ctl) {
        let sh = &c.sh;
        f.panel((0.0, 38.0, W, 22.0), 0);
        if let Some(s) = self.sec_edit {
            f.label((4.0, 40.0, 140.0, 18.0), &format!("SECTION {} EDIT", s + 1), 3, 0);
        } else {
            f.label((4.0, 40.0, 140.0, 18.0), &format!("TRACK {} \u{B7} {}", c.sel + 1, c.cfg(c.sel).kind.name()), 2, 0);
        }
        for p in 0..PATS {
            f.label((148.0 + p as f32 * 36.0, 40.0, 36.0, 18.0), &format!("{}", p + 1), 0, 1);
        }
        let first = self.t0.min(TRACKS - 8);
        for row in 0..8 {
            let t = first + row;
            let y = 60.0 + row as f32 * 36.0;
            let col = TRACK_RGB[t];
            let cfg = c.cfg(t);
            f.button(Id::Mute(t as u8), (0.0, y, 36.0, 36.0), if cfg.mute { "M" } else { "" }, cfg.mute, 0xE8C84A);
            let name = format!("{} {}\n{}st {}", t + 1, cfg.kind.name(), c.pd(t, c.playing_pat(t)).len, cfg.mode.name());
            let sel = c.sel == t;
            f.item(K_BTN, (37.0, y + 1.0, 110.0, 34.0), &name, 1, 0.0, sel, f.focus == Some(Id::Name(t as u8)), col);
            f.add(Id::Name(t as u8), (36.0, y, 112.0, 36.0));
            let playing = c.playing_pat(t);
            let queued = c.queued_pat(t);
            let running = sh.playing.load(Relaxed);
            for p in 0..PATS {
                let r = (148.0 + p as f32 * 36.0, y, 36.0, 36.0);
                let used = !c.pd(t, p).is_empty();
                let is_play = playing == p;
                let is_q = queued == Some(p);
                let secmap = self.sec_edit.is_some_and(|s| c.p.sections[s as usize][t] == p as u8);
                let v = if is_play { 1.0 } else if used { 0.45 } else { 0.0 };
                let text = if used { format!("{}", c.pd(t, p).notes.len()) } else { String::new() };
                f.item(K_CELL, (r.0 + 1.0, r.1 + 1.0, r.2 - 2.0, r.3 - 2.0), &text, if secmap { 4 } else if is_q { 3 } else { 1 }, v, is_play && running, f.focus == Some(Id::Cell(t as u8, p as u8)) || (c.ed[t] as usize == p && c.sel == t), col);
                f.add(Id::Cell(t as u8, p as u8), r);
                if is_play && running {
                    let len = c.pd(t, p).len.max(1) as f32;
                    let pos = sh.tr[t].pos.load(Relaxed).max(0) as f32;
                    f.item(K_PLAYHEAD, (r.0 + 2.0 + (r.2 - 5.0) * (pos / len).min(1.0), r.1 + 3.0, 2.0, r.3 - 6.0), "", 1, 0.0, false, false, 0);
                }
            }
            f.item(K_BAR, (728.0, y + 4.0, 8.0, 28.0), "", 2, sh.tr[t].level.get().clamp(0.0, 1.0), false, false, col);
        }
        let bar = (744.0, 60.0, 40.0, 288.0);
        f.item(K_SCROLL, (bar.0 + 14.0, bar.1, 12.0, bar.3), "", 1, first as f32 / (TRACKS - 8) as f32, false, false, 0);
        f.items.last_mut().unwrap().v2 = 8.0 / TRACKS as f32;
        f.add(Id::TrackBar, bar);
        let msg = if !self.status.is_empty() { self.status.clone() } else { format!("Edit pattern {} \u{B7} playing {} \u{B7} {} bars @ {}", c.edit_pat() + 1, c.playing_pat(c.sel) + 1, c.pd(c.sel, c.playing_pat(c.sel)).len as f32 / 16.0, Q_NAMES[c.p.launch_q as usize]) };
        f.label((4.0, 346.0, 740.0, 14.0), &msg, 0, 0);
    }

    fn v_roll(&mut self, f: &mut Fr, c: &Ctl) {
        let (t, ep) = (c.sel, c.edit_pat());
        let pd = c.pd(t, ep);
        let col = TRACK_RGB[t];
        let rows = self.rows(c);
        if self.fit {
            self.fit = false;
            if !self.drum(c) && !pd.notes.is_empty() {
                let (lo, hi) = pd.notes.iter().fold((127i32, 0i32), |(l, h), n| (l.min(n.key as i32), h.max(n.key as i32)));
                let mid = (lo + hi) / 2;
                self.top_key = (mid + rows as i32 / 2).clamp(rows as i32 - 1, 127);
                self.cur_key = pd.notes[0].key;
            }
        }
        let rh = self.row_h(c);
        // Keys and rows.
        f.panel((CX, CY, CW, CH), 0);
        for r in 0..rows {
            let k = self.key_of_row(c, r);
            let y = CY + r as f32 * rh;
            let drum = self.drum(c);
            let label = if drum { DRUM_NAMES[DRUM_KEYS.iter().position(|x| *x == k).unwrap_or(0)].to_string() } else if k % 12 == 0 || rh >= 20.0 { key_name(k) } else { String::new() };
            f.item(K_KEY, (0.0, y, CX - 2.0, rh), &label, if k % 12 == self.p_root(c) { 2 } else { 1 }, 0.0, !drum && is_black(k), false, 0);
            if !drum && in_scale(k as i32, c.p.root, c.p.scale) && c.p.scale != 0 {
                f.item(K_LINE, (CX, y, CW, rh), "", 2, 0.5, false, false, 0);
            }
            f.line((CX, y + rh - 0.5, CW, 1.0), 0);
        }
        // Grid lines per beat and bar.
        let span = self.span_ticks();
        let first = (self.left / PPQN) * PPQN;
        let mut tk = first;
        while tk < self.left + span + PPQN {
            if tk >= self.left && tk < pd.len_ticks() {
                let x = self.x_of_tick(tk);
                let bar = tk % (4 * PPQN) == 0;
                f.line((x, CY, 1.0, CH), if bar { 1 } else { 0 });
                if bar {
                    f.label((x + 2.0, CY - 14.0, 40.0, 12.0), &format!("{}", tk / (4 * PPQN) + 1), 1, 0);
                }
            }
            tk += PPQN;
        }
        // Loop range.
        let cfg = c.cfg(t);
        let end_tick = pd.len_ticks();
        let end_x = self.x_of_tick(end_tick);
        if end_x < CX + CW {
            f.item(K_PANEL, (end_x, CY, CX + CW - end_x, CH), "", 0, 0.0, false, false, 0);
        }
        if cfg.ls > 0 || cfg.le > 0 {
            let (a, b) = (self.x_of_tick(cfg.ls as i64 * STEP), self.x_of_tick((if cfg.le == 0 { pd.len } else { cfg.le }) as i64 * STEP));
            f.item(K_LANE, (a.max(CX), CY - 3.0, (b.min(CX + CW) - a.max(CX)).max(1.0), 3.0), "", 2, 1.0, false, false, 0);
        }
        // Other tracks, dimmed behind the notes of this one (not editable).
        if self.ghost {
            for u in (0..TRACKS).filter(|u| *u != t) {
                let up = c.playing_pat(u);
                let upd = c.pd(u, up);
                for n in upd.notes.iter().take(256) {
                    let Some(r) = self.row_of_key(c, n.key) else { continue };
                    let x0 = self.x_of_tick(n.tick as i64).max(CX);
                    let x1 = self.x_of_tick((n.tick + n.len) as i64).min(CX + CW);
                    if x1 <= CX || x0 >= CX + CW {
                        continue;
                    }
                    f.item(K_CELL, (x0, CY + r as f32 * rh + 2.0, (x1 - x0).max(2.0), rh - 4.0), "", 0, 0.2, false, false, TRACK_RGB[u]);
                }
            }
        }
        // Notes.
        for (i, n) in pd.notes.iter().enumerate() {
            let Some(r) = self.row_of_key(c, n.key) else { continue };
            let x0 = self.x_of_tick(n.tick as i64).max(CX);
            let x1 = self.x_of_tick((n.tick + n.len) as i64).min(CX + CW);
            if x1 <= CX || x0 >= CX + CW {
                continue;
            }
            let text = if n.ratchet > 1 { format!("x{}", n.ratchet) } else if n.chance < 100 { format!("{}%", n.chance) } else { String::new() };
            f.item(K_NOTE, (x0, CY + r as f32 * rh + 1.0, (x1 - x0).max(3.0), rh - 2.0), &text, if n.cond != 0 { 3 } else { 1 }, n.vel as f32 / 127.0, n.lock != 0, self.sel_note == Some(i), col);
        }
        // Playhead and cursor.
        if c.playing_pat(t) == ep && c.sh.playing.load(Relaxed) {
            let pos = c.sh.tr[t].pos.load(Relaxed) as i64 * STEP;
            let x = self.x_of_tick(pos);
            if x >= CX && x < CX + CW {
                f.item(K_PLAYHEAD, (x, CY, 2.0, CH), "", 1, 0.0, false, false, 0);
            }
        }
        if self.focus == Id::Roll {
            if let Some(r) = self.row_of_key(c, self.cur_key) {
                let x = self.x_of_tick(self.cur_tick);
                f.item(K_CELL, (x, CY + r as f32 * rh, (self.grid_ticks() as f32 * self.ppx() / STEP as f32).max(4.0), rh), "", 2, 0.0, false, true, 0);
            }
        }
        f.add(Id::Roll, (CX, CY, CW, CH));
        // Ruler / horizontal scroll, key column / vertical scroll.
        let ruler = (CX, 38.0, CW, 14.0);
        f.item(K_PANEL, ruler, "", 0, 0.0, false, self.focus == Id::Ruler, 0);
        let lt = pd.len_ticks() as f32;
        f.item(K_SCROLL, (ruler.0, ruler.1 + 10.0, ruler.2, 4.0), "", 1, 1.0, false, false, 0);
        let sc = f.items.last_mut().unwrap();
        sc.v = self.left as f32 / lt.max(1.0);
        sc.v2 = (self.span_ticks() as f32 / lt.max(1.0)).min(1.0);
        sc.tone = 9; // horizontal
        f.add(Id::Ruler, ruler);
        if !self.drum(c) {
            f.add(Id::KeyCol, (0.0, CY, CX, CH));
            f.item(K_SCROLL, (CX - 4.0, CY, 4.0, CH), "", 1, (127 - self.top_key) as f32 / 127.0, false, false, 0);
            f.items.last_mut().unwrap().v2 = rows as f32 / 128.0;
        }
        // Velocity lane.
        let vr = self.vel_rect();
        f.panel(vr, 0);
        for (i, n) in pd.notes.iter().enumerate() {
            let x0 = self.x_of_tick(n.tick as i64);
            if x0 >= CX && x0 < CX + CW {
                let h = vr.3 * n.vel as f32 / 127.0;
                f.item(K_LANE, (x0, vr.1 + vr.3 - h, 4.0, h), "", if self.sel_note == Some(i) { 2 } else { 1 }, 1.0, false, false, col);
            }
        }
        f.add(Id::VelLane, vr);
        // Toolbar.
        let tb = |i: usize| (744.0, 38.0 + i as f32 * 36.0, 40.0, 36.0);
        f.button(Id::Btn(B::Page), tb(0), ["NOTE", "PATT", "GEN", "REC"][self.page % 4], false, 0);
        f.button(Id::Btn(B::Erase), tb(1), "ERASE", self.erase, 0);
        f.button(Id::Btn(B::ZxIn), tb(2), "X +", false, 0);
        f.button(Id::Btn(B::ZxOut), tb(3), "X -", false, 0);
        f.button(Id::Btn(B::ZyIn), tb(4), "Y +", false, 0);
        f.button(Id::Btn(B::ZyOut), tb(5), "Y -", false, 0);
        f.button(Id::Btn(B::Ghost), tb(6), if self.ghost { "ALL" } else { "ONE" }, self.ghost, 0);
        // Parameter panel.
        let cell = |i: usize| ((i % 4) as f32 * 186.0, 220.0 + (i / 4) as f32 * 36.0, 186.0, 36.0);
        let has = self.sel_note.is_some();
        let mut st = |f: &mut Fr, i: usize, p: P, label: &str, en: bool| {
            let (v, ok) = self.p_text(c, p);
            f.stepper(p, cell(i), label, &v, ok && en);
        };
        match self.page % 4 {
            3 => {
                st(f, 0, P::RecMode, "REC MODE", true);
                st(f, 1, P::RecQ, "REC QUANT", true);
                st(f, 2, P::PunchIn, "PUNCH IN", true);
                st(f, 3, P::PunchOut, "PUNCH OUT", true);
                st(f, 4, P::PlaysInto, "PLAYS INTO", true);
                st(f, 5, P::PatMap, "PATTERN CV", true);
                f.button(Id::Btn(B::UndoLayer), cell(8), &format!("UNDO LAYER ({})", c.layers.len()), false, 0);
            }
            0 => {
                st(f, 0, P::NLen, "LENGTH", has);
                st(f, 1, P::NVel, "VELOCITY", has);
                st(f, 2, P::NChance, "CHANCE", has);
                st(f, 3, P::NCond, "CONDITION", has);
                st(f, 4, P::NRatch, "RATCHET", has);
                st(f, 5, P::NRoll, "ROLL SHAPE", has);
                st(f, 6, P::NUtime, "MICRO TIME", has);
                st(f, 7, P::NLock, "LOCK TO", has);
                st(f, 8, P::NLockV, "LOCK VALUE", has);
                st(f, 9, P::Grid, "GRID", true);
                st(f, 10, P::RecQ, "REC QUANT", true);
                st(f, 11, P::RecMode, "REC MODE", true);
            }
            1 => {
                st(f, 0, P::PatSel, "PATTERN", true);
                st(f, 1, P::PatLen, "LENGTH", true);
                st(f, 2, P::Mode, "RUN MODE", true);
                st(f, 3, P::Kind, "TRACK TYPE", true);
                st(f, 4, P::LoopIn, "LOOP IN", true);
                st(f, 5, P::LoopOut, "LOOP OUT", true);
                f.button(Id::Btn(B::Copy), cell(8), "COPY", false, 0);
                f.button(Id::Btn(B::Paste), cell(9), "PASTE", false, 0);
                f.button(Id::Btn(B::Clear), cell(10), if self.clear_armed > 0 { "SURE?" } else { "CLEAR" }, self.clear_armed > 0, 0);
                st(f, 6, P::Chord, "CHORD", true);
                st(f, 7, P::Transp, "TRANSPOSE", true);
                f.button(Id::Btn(B::Fill), cell(11), "FILL", c.sh.fill.load(Relaxed), 0);
            }
            _ => {
                st(f, 0, P::Algo, "ALGORITHM", true);
                f.button(Id::Btn(B::Apply), cell(1), "APPLY", false, 0);
                f.button(Id::Btn(B::ScaleLock), cell(2), if c.scale_lock { "SCALE LOCK ON" } else { "SCALE LOCK OFF" }, c.scale_lock, 0);
                st(f, 3, P::Track, "TRACK", true);
                st(f, 4, P::EuK, "EUCLID HITS", true);
                st(f, 5, P::EuN, "EUCLID STEPS", true);
                st(f, 6, P::EuR, "EUCLID ROTATE", true);
                f.button(Id::Btn(B::Euclid), cell(7), "EUCLID FILL", false, 0);
                st(f, 8, P::Root, "ROOT", true);
                st(f, 9, P::Scale, "SCALE", true);
                st(f, 10, P::Oct, "PAD OCTAVE", true);
            }
        }
        let line = if !self.status.is_empty() {
            self.status.clone()
        } else if let Some(n) = self.note(c) {
            format!("T{} P{} \u{B7} {} {} \u{B7} step {:.2} \u{B7} vel {} \u{B7} len {:.2}", t + 1, ep + 1, key_name(n.key), cond_name(n.cond), n.tick as f32 / STEP as f32 + 1.0, n.vel, n.len as f32 / STEP as f32)
        } else {
            format!("T{} P{} \u{B7} {} notes \u{B7} cursor {} step {:.2}", t + 1, ep + 1, pd.notes.len(), key_name(self.cur_key), self.cur_tick as f32 / STEP as f32 + 1.0)
        };
        f.label((4.0, 344.0, 740.0, 16.0), &line, 0, 0);
    }

    fn p_root(&self, c: &Ctl) -> u8 {
        c.p.root
    }

    fn v_fx(&mut self, f: &mut Fr, c: &Ctl) {
        let t = c.sel;
        f.label((4.0, 38.0, 540.0, 16.0), &format!("TRACK {} EFFECT CHAIN \u{B7} runs top to bottom, never edits the pattern", t + 1), 0, 0);
        for s in 0..SLOTS {
            let y = 56.0 + s as f32 * 48.0;
            let sl = c.p.tracks[t].fx[s];
            f.button(Id::Btn(B::FxOn(s as u8)), (0.0, y, 36.0, 44.0), if sl.kind == 0 { "--" } else if sl.on { "ON" } else { "OFF" }, sl.kind != 0 && sl.on, 0);
            f.button(Id::Btn(B::FxUp(s as u8)), (38.0, y, 36.0, 44.0), "^", false, 0);
            f.button(Id::Btn(B::FxDown(s as u8)), (76.0, y, 36.0, 44.0), "v", false, 0);
            let (name, _) = self.p_text(c, P::FxKind(s as u8));
            f.stepper(P::FxKind(s as u8), (114.0, y, 136.0, 44.0), &format!("SLOT {}", s + 1), &name, true);
            for i in 0..3 {
                let (v, ok) = self.p_text(c, P::FxP(s as u8, i));
                let lab = fx_param_name(sl.kind, i as usize);
                if sl.kind != 0 && !lab.is_empty() {
                    f.slider(P::FxP(s as u8, i), (252.0 + i as f32 * 98.0, y, 96.0, 44.0), lab, &v, sl.p[i as usize] as f32 / 127.0, TRACK_RGB[t]);
                } else {
                    let _ = ok;
                    f.panel((252.0 + i as f32 * 98.0, y + 1.0, 96.0, 42.0), 0);
                }
            }
        }
        // Track settings.
        let x = 548.0;
        let rows: [(P, &str); 7] = [(P::Track, "TRACK"), (P::Kind, "TYPE"), (P::Mode, "RUN MODE"), (P::Transp, "TRANSPOSE"), (P::LoopIn, "LOOP IN"), (P::LoopOut, "LOOP OUT"), (P::Chord, "CHORD (CHORD TRACK)")];
        for (i, (p, l)) in rows.iter().enumerate() {
            let (v, _) = self.p_text(c, *p);
            f.stepper(*p, (x, 40.0 + i as f32 * 38.0, 236.0, 36.0), l, &v, true);
        }
        let y = 40.0 + 7.0 * 38.0;
        f.button(Id::Btn(B::Follow), (x, y, 116.0, 36.0), if c.cfg(t).follow_trsp { "FOLLOWS TRSP" } else { "IGNORES TRSP" }, c.cfg(t).follow_trsp, 0);
        f.button(Id::Btn(B::Leader), (x + 120.0, y, 116.0, 36.0), if c.p.leader as usize == t { "IS LEADER" } else { "MAKE LEADER" }, c.p.leader as usize == t, 0);
        if !self.status.is_empty() {
            f.label((4.0, 346.0, 540.0, 14.0), &self.status, 0, 0);
        }
    }

    fn v_song(&mut self, f: &mut Fr, c: &Ctl) {
        f.label((4.0, 38.0, 390.0, 14.0), "SECTIONS \u{B7} tap launches (quantised) \u{B7} CAPTURE stores what plays", 0, 0);
        let cur = c.sh.section_now.load(Relaxed);
        for s in 0..SECTIONS {
            let r = ((s % 4) as f32 * 98.0, 54.0 + (s / 4) as f32 * 44.0, 98.0, 44.0);
            let used = c.p.sections[s].iter().filter(|p| **p != NONE8).count();
            let on = cur == s as i32;
            f.item(K_CELL, (r.0 + 1.0, r.1 + 1.0, r.2 - 2.0, r.3 - 2.0), &format!("S{}  {}t", s + 1, used), if self.sec_sel == s { 2 } else { 1 }, if on { 1.0 } else if used > 0 { 0.4 } else { 0.0 }, on, self.focus == Id::Sec(s as u8) || self.sec_sel == s, 0);
            f.add(Id::Sec(s as u8), r);
        }
        f.stepper(P::Section, (0.0, 232.0, 186.0, 36.0), "SELECTED", &format!("S{}", self.sec_sel + 1), true);
        f.button(Id::Btn(B::Capture), (188.0, 232.0, 102.0, 36.0), "CAPTURE", false, 0);
        f.button(Id::Btn(B::SecEdit), (292.0, 232.0, 100.0, 36.0), "EDIT CELLS", self.sec_edit.is_some(), 0);
        let (rv, _) = self.p_text(c, P::Root);
        let (sv, _) = self.p_text(c, P::Scale);
        f.stepper(P::Root, (0.0, 272.0, 186.0, 36.0), "ROOT", &rv, true);
        f.stepper(P::Scale, (188.0, 272.0, 204.0, 36.0), "SCALE", &sv, true);
        f.button(Id::Btn(B::SnapMode), (0.0, 312.0, 94.0, 36.0), if self.snap_store { "STORE" } else { "RECALL" }, self.snap_store, 0);
        for i in 0..SNAPS {
            let used = c.p.snaps[i].used;
            f.item(K_CELL, (97.0 + i as f32 * 37.0, 313.0, 35.0, 34.0), &format!("{}", i + 1), 1, if used { 0.5 } else { 0.0 }, false, self.focus == Id::Snap(i as u8), 0);
            f.add(Id::Snap(i as u8), (96.0 + i as f32 * 37.0, 312.0, 37.0, 36.0));
        }
        // Song chain.
        f.panel((398.0, 38.0, 386.0, 18.0), 0);
        let playing = c.sh.song_on.load(Relaxed);
        f.label((402.0, 40.0, 200.0, 14.0), &format!("SONG \u{B7} {} steps", c.p.song.len()), 2, 0);
        let sp = c.sh.song_pos.load(Relaxed);
        let n = c.p.song.len();
        let first = self.song0.min(n.saturating_sub(5));
        for row in 0..5 {
            let i = first + row;
            let y = 58.0 + row as f32 * 38.0;
            if i < n {
                let on = playing && sp == i as i32;
                f.item(K_PANEL, (398.0, y, 22.0, 36.0), "", if on { 2 } else { 0 }, 0.0, on, false, 0);
                f.label((398.0, y, 22.0, 36.0), &format!("{}", i + 1), if on { 2 } else { 1 }, 1);
                let (s, _) = self.p_text(c, P::SongSec(i as u8));
                let (b, _) = self.p_text(c, P::SongBars(i as u8));
                f.stepper(P::SongSec(i as u8), (422.0, y, 150.0, 36.0), "SECTION", &s, true);
                f.stepper(P::SongBars(i as u8), (574.0, y, 150.0, 36.0), "LENGTH", &b, true);
                f.button(Id::Btn(B::SongDel(i as u8)), (726.0, y, 20.0, 36.0), "x", false, 0);
            } else if i == n && n < SONG_MAX {
                f.label((424.0, y, 300.0, 36.0), "ADD STEP appends the selected section", 0, 0);
            }
        }
        f.add(Id::SongBar, (748.0, 58.0, 36.0, 188.0));
        f.item(K_SCROLL, (760.0, 58.0, 12.0, 188.0), "", 1, if n > 5 { first as f32 / (n - 5) as f32 } else { 0.0 }, false, false, 0);
        f.items.last_mut().unwrap().v2 = if n > 5 { 5.0 / n as f32 } else { 1.0 };
        f.button(Id::Btn(B::SongPlay), (398.0, 250.0, 110.0, 36.0), if playing { "SONG STOP" } else { "SONG PLAY" }, playing, 0);
        f.button(Id::Btn(B::SongAdd), (510.0, 250.0, 130.0, 36.0), "ADD STEP", false, 0);
        f.button(Id::Btn(B::SongClear), (642.0, 250.0, 142.0, 36.0), if self.clear_armed > 0 { "SURE?" } else { "CLEAR SONG" }, self.clear_armed > 0, 0);
        let (sl, _) = self.p_text(c, P::Slot);
        f.stepper(P::Slot, (398.0, 290.0, 150.0, 36.0), "PROJECT SLOT", &sl, true);
        f.button(Id::Btn(B::Save), (550.0, 290.0, 76.0, 36.0), "SAVE", false, 0);
        f.button(Id::Btn(B::Load), (628.0, 290.0, 76.0, 36.0), "LOAD", false, 0);
        f.button(Id::Btn(B::NewProj), (706.0, 290.0, 78.0, 36.0), if self.clear_armed > 0 { "SURE?" } else { "NEW" }, false, 0);
        let msg = if self.status.is_empty() { "Song steps launch their section on the bar, then run for the bars you set".to_string() } else { self.status.clone() };
        f.label((398.0, 330.0, 386.0, 28.0), &msg, 0, 0);
    }

    fn v_mod(&mut self, f: &mut Fr, c: &Ctl) {
        let t = c.sel;
        f.label((4.0, 38.0, 380.0, 14.0), "LFOS (tempo locked, also published as outputs)", 0, 0);
        for i in 0..LFOS {
            let y = 54.0 + i as f32 * 38.0;
            let (sv, _) = self.p_text(c, P::LfoShape(i as u8));
            let (rv, _) = self.p_text(c, P::LfoRate(i as u8));
            let (dv, _) = self.p_text(c, P::LfoDepth(i as u8));
            f.stepper(P::LfoShape(i as u8), (0.0, y, 126.0, 36.0), &format!("LFO {}", i + 1), &sv, true);
            f.stepper(P::LfoRate(i as u8), (128.0, y, 126.0, 36.0), "RATE", &rv, true);
            f.slider(P::LfoDepth(i as u8), (256.0, y, 104.0, 36.0), "DEPTH", &dv, c.p.lfos[i].depth as f32 / 127.0, TRACK_RGB[i]);
            let v = c.sh.lfo_val[i].get();
            f.item(K_BAR, (362.0, y + 4.0, 8.0, 28.0), "", 2, (v * 0.5 + 0.5).clamp(0.0, 1.0), false, false, TRACK_RGB[i]);
        }
        let (ma, _) = self.p_text(c, P::ModBase(0));
        let (mb, _) = self.p_text(c, P::ModBase(1));
        f.slider(P::ModBase(0), (0.0, 208.0, 194.0, 36.0), "MOD A BASE", &ma, c.cfg(t).mod_a as f32 / 127.0, TRACK_RGB[t]);
        f.slider(P::ModBase(1), (196.0, 208.0, 194.0, 36.0), "MOD B BASE", &mb, c.cfg(t).mod_b as f32 / 127.0, TRACK_RGB[t]);
        f.label((4.0, 246.0, 380.0, 12.0), &format!("AUTOMATION T{} P{} \u{B7} drag to draw", t + 1, c.edit_pat() + 1), 0, 0);
        let ar = (0.0, 260.0, 390.0, 50.0);
        f.panel(ar, 0);
        let pd = c.pd(t, c.edit_pat());
        let len = pd.len as usize;
        let per = len.div_ceil(32).max(1);
        let cols = len.div_ceil(per);
        let cw = ar.2 / cols as f32;
        for col in 0..cols {
            let v = pd.auto[self.lane].get(col * per).copied().unwrap_or(NONE8);
            if v != NONE8 {
                let h = ar.3 * v as f32 / 127.0;
                f.item(K_LANE, (ar.0 + col as f32 * cw + 1.0, ar.1 + ar.3 - h, (cw - 2.0).max(2.0), h), "", 2, 1.0, false, false, TRACK_RGB[t]);
            }
        }
        if c.sh.playing.load(Relaxed) && c.playing_pat(t) == c.edit_pat() {
            let pos = c.sh.tr[t].pos.load(Relaxed).max(0) as f32 / len.max(1) as f32;
            f.item(K_PLAYHEAD, (ar.0 + ar.2 * pos, ar.1, 2.0, ar.3), "", 1, 0.0, false, false, 0);
        }
        f.add(Id::Auto, ar);
        f.button(Id::Btn(B::Lane(0)), (0.0, 312.0, 70.0, 36.0), "LANE A", self.lane == 0, 0);
        f.button(Id::Btn(B::Lane(1)), (72.0, 312.0, 70.0, 36.0), "LANE B", self.lane == 1, 0);
        f.button(Id::Btn(B::ClearLane), (144.0, 312.0, 76.0, 36.0), "CLEAR", false, 0);
        f.button(Id::Btn(B::AutoRec), (222.0, 312.0, 168.0, 36.0), if c.auto_rec { "RECORDING: STICK / HAND" } else { "AUTO REC (STICK / HAND)" }, c.auto_rec, 0);
        // Matrix.
        f.label((398.0, 38.0, 386.0, 14.0), "MOD MATRIX (LFO to a track setting)", 0, 0);
        for i in 0..MATRIX {
            let y = 54.0 + i as f32 * 38.0;
            let (l, _) = self.p_text(c, P::MxLfo(i as u8));
            let (tr, _) = self.p_text(c, P::MxTrack(i as u8));
            let (d, _) = self.p_text(c, P::MxDest(i as u8));
            let (a, _) = self.p_text(c, P::MxAmt(i as u8));
            f.cycler(P::MxLfo(i as u8), (398.0, y, 70.0, 36.0), "SRC", &l);
            f.cycler(P::MxTrack(i as u8), (470.0, y, 70.0, 36.0), "TRACK", &tr);
            f.cycler(P::MxDest(i as u8), (542.0, y, 118.0, 36.0), "DEST", &d);
            f.slider(P::MxAmt(i as u8), (662.0, y, 122.0, 36.0), "AMT", &a, (c.p.matrix[i].amount as f32 + 100.0) / 200.0, TRACK_RGB[i]);
        }
    }
}

impl Default for Ui {
    fn default() -> Self {
        Self::new()
    }
}

pub fn fx_param_name(kind: u8, i: usize) -> &'static str {
    match (kind, i) {
        (1, 0) => "PATTERN",
        (1, 1) => "RATE",
        (1, 2) => "OCTAVES",
        (2, 0) => "REPEATS",
        (2, 1) => "SPACING",
        (2, 2) => "DECAY",
        (3, 0) => "HITS",
        (3, 1) => "STEPS",
        (3, 2) => "ROTATE",
        (4, 0) => "ODDS",
        (4, 1) => "VEL JITTER",
        (5, _) => ["DEGREE 1", "DEGREE 2", "DEGREE 3"][i],
        (6, 0) => "KEEP",
        (6, 1) => "CUT OLD",
        (7, 0) => "PITCH",
        (7, 1) => "VELOCITY",
        (7, 2) => "TIMING",
        (8, 0) => "ROUND",
        (9, 0) => "AMOUNT",
        (10, 0) => "SEMITONES",
        (10, 1) => "OCTAVES",
        (11, 0) => "SPREAD",
        (11, 1) => "DIRECTION",
        _ => "",
    }
}

pub fn fx_param_text(kind: u8, i: usize, p: [u8; 3]) -> String {
    use super::fx::{arp_rate, gaps_params, repeat_gap};
    let v = p[i.min(2)];
    match (kind, i) {
        (1, 0) => ["UP", "DOWN", "UP/DN", "RANDOM", "PLAYED"][(v as usize / 26).min(4)].into(),
        (1, 1) => format!("{} tk", arp_rate(v)),
        (1, 2) => format!("{}", v as i32 / 32 + 1),
        (2, 0) => format!("{}", v as i32 / 16 + 1),
        (2, 1) => format!("{} tk", repeat_gap(v)),
        (2, 2) => format!("{}%", 50 + v as i32 * 50 / 127),
        (3, 0) => format!("{}", gaps_params(p).0),
        (3, 1) => format!("{}", gaps_params(p).1),
        (3, 2) => format!("{}", gaps_params(p).2),
        (4, 0) => format!("{}%", v as i32 * 100 / 127),
        (4, 1) => format!("{}", v as i32 * 40 / 127),
        (5, _) => {
            let d = ((v as i32 - 64) * 14 / 127).clamp(-7, 7);
            if d == 0 {
                "OFF".into()
            } else {
                format!("{d:+}")
            }
        }
        (6, 0) => ["LAST", "LOW", "HIGH"][(v as usize / 43).min(2)].into(),
        (6, 1) => (if v >= 64 { "ON" } else { "OFF" }).into(),
        (7, 0) => format!("+-{}", v as i32 * 12 / 127),
        (7, 1) => format!("+-{}", v as i32 * 40 / 127),
        (7, 2) => format!("+-{} tk", v as i32 * 24 / 127),
        (8, 0) => (if v < 64 { "DOWN" } else { "NEAR" }).into(),
        (9, 0) => format!("{} tk", v as i32 * 24 / 127),
        (10, 0) => format!("{:+}", v as i32 * 48 / 127 - 24),
        (10, 1) => format!("{:+}", v as i32 * 5 / 128 - 2),
        (11, 0) => format!("{} tk", v as i32 / 4),
        (11, 1) => ["UP", "DOWN", "ANY"][match v {
            0..=42 => 0,
            43..=85 => 1,
            _ => 2,
        }]
        .into(),
        _ => "--".into(),
    }
}
