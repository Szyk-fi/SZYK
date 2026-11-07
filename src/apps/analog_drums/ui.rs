//! The drum machine's screen as data: a list of rectangles in a 784 x 360
//! space (drawn by the shared `DawPanel`, like the Studio's) and the list of
//! widgets that sit on them. The same widget list answers the pointer (touch,
//! mouse) and the D-pad (spatial navigation), so every control that can be
//! tapped can also be reached with the arrows and SELECT.

use crate::app::{DawCell, Paint};

pub const W: f32 = 784.0;
pub const H: f32 = 360.0;

pub type R = (f32, f32, f32, f32);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Seq,
    Sound,
    /// The original machine's panel: every knob of the kit's classic machine on one screen.
    Machine,
    /// The acid bass line: knobs, sixteen steps, keys.
    Acid,
    Pattern,
    Kit,
    Locks,
}

pub const VIEWS: [View; 7] = [View::Seq, View::Sound, View::Machine, View::Acid, View::Pattern, View::Kit, View::Locks];

impl View {
    pub fn name(self) -> &'static str {
        match self {
            View::Seq => "SEQ",
            View::Sound => "SOUND",
            View::Machine => "PANEL",
            View::Acid => "ACID",
            View::Pattern => "PATT",
            View::Kit => "KIT",
            View::Locks => "LOCKS",
        }
    }
    pub fn step(self, d: i32) -> View {
        let i = VIEWS.iter().position(|v| *v == self).unwrap_or(0) as i32;
        VIEWS[(i + d).rem_euclid(VIEWS.len() as i32) as usize]
    }
}

/// What a widget is. Dials and sliders are the ones the arrows adjust.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Id {
    Tab(View),
    Play,
    Rec,
    TempoDown,
    TempoUp,
    // sequence
    Step(u8, u8),
    Row(u8),
    VoiceWin,
    Page(u8),
    StepType,
    // sound
    Voice(u8),
    Dial(u8),
    Pan,
    Mute,
    Solo,
    Audition,
    ResetVoice,
    // pattern
    Pat(u8),
    Copy,
    Paste,
    Clear,
    LenDown,
    LenUp,
    SongOn,
    SongAdd,
    SongDel,
    SongClear,
    SongSlot(u8),
    // locks: a step of the selected voice, a locked value (tune, decay, level, chance), clear, step rate
    LStep(u8),
    Lock(u8),
    LockClear,
    Rate,
    // kit
    KitSel(u8),
    Global(u8),
    WriteMode,
    Slot(u8),
    Save,
    Load,
    // the original-machine panel: a knob of the kit's table; FILL
    MKnob(u8),
    Fill,
    // the acid bass: a knob (param index), a selector (wave, sweep, delay time), a step, a piano key,
    // octave down / up, accent, slide, tie, gate on/off, an operation, mute
    AKnob(u8),
    ASel(u8),
    AStep(u8),
    AKey(u8),
    AOct(u8),
    AAcc,
    ASlide,
    ATie,
    AGate,
    AOp(u8),
    AMute,
}

impl Id {
    /// The arrows adjust these left/right instead of moving the focus.
    pub fn adjustable(self) -> bool {
        matches!(self, Id::Dial(_) | Id::Pan | Id::Global(_) | Id::Lock(_) | Id::MKnob(_) | Id::AKnob(_) | Id::ASel(_))
    }
    /// A drag on these changes a value.
    pub fn draggable(self) -> bool {
        self.adjustable() && !matches!(self, Id::ASel(_))
    }
    /// Knobs are dragged up and down from where they were (the sliders follow the finger's position).
    pub fn is_knob(self) -> bool {
        matches!(self, Id::MKnob(_) | Id::AKnob(_)) || false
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

pub fn ink(a: f32) -> Paint {
    Paint { k: 1, rgb: 0, a }
}
pub fn accent(a: f32) -> Paint {
    Paint { k: 2, rgb: 0, a }
}
pub fn paper(a: f32) -> Paint {
    Paint { k: 3, rgb: 0, a }
}
pub const NOPAINT: Paint = Paint { k: 0, rgb: 0, a: 0.0 };
pub fn rgb(c: u32, a: f32) -> Paint {
    Paint { k: 4, rgb: c, a }
}

/// One colour per voice, in the order of the sixteen voices.
pub const VOICE_RGB: [u32; 16] = [
    0xE8574A, 0xF0A03C, 0xE6C84A, 0xD9D24F, 0xA8D65A, 0x6FD18A, 0x4DCCB4, 0x4DB8E0, 0x5C93E8, 0x7A7CE8, 0x9C74E6, 0xBE6FD9, 0xDC6FBC, 0xE56F94, 0xC98A6A, 0xA39A8A,
];

/// Widgets and cells for one frame.
#[derive(Default)]
pub struct Frame {
    pub cells: Vec<DawCell>,
    pub widgets: Vec<Wid>,
}

impl Frame {
    pub fn rect(&mut self, r: R, fill: Paint, line: Paint, radius: f32) {
        self.cells.push(DawCell { x: r.0, y: r.1, w: r.2, h: r.3, fill, line, text: String::new(), ink: NOPAINT, size: 0.0, align: 0, radius });
    }
    pub fn text(&mut self, r: R, s: &str, size: f32, ink: Paint, align: u8) {
        self.cells.push(DawCell { x: r.0, y: r.1, w: r.2, h: r.3, fill: NOPAINT, line: NOPAINT, text: s.to_string(), ink, size, align, radius: 0.0 });
    }
    /// A tappable rectangle with a label.
    pub fn button(&mut self, id: Id, r: R, label: &str, on: bool, focus: bool) {
        self.button_c(id, r, label, on, focus, None);
    }
    pub fn button_c(&mut self, id: Id, r: R, label: &str, on: bool, focus: bool, color: Option<u32>) {
        let (fill, line, ink) = match (on, color) {
            (true, Some(c)) => (rgb(c, 0.85), rgb(c, 1.0), paper(1.0)),
            (true, None) => (accent(1.0), accent(1.0), paper(1.0)),
            (false, Some(c)) => (rgb(c, 0.14), rgb(c, 0.6), ink(0.95)),
            (false, None) => (ink(0.07), ink(0.35), ink(0.95)),
        };
        self.cells.push(DawCell { x: r.0, y: r.1, w: r.2, h: r.3, fill, line, text: label.to_string(), ink, size: 12.0, align: 1, radius: 3.0 });
        if focus {
            self.rect((r.0 - 2.0, r.1 - 2.0, r.2 + 4.0, r.3 + 4.0), NOPAINT, accent(1.0), 5.0);
        }
        self.widgets.push(Wid { r, id });
    }
    /// A rotary knob drawn from rectangles: a dotted 270 degree scale that lights up to the value, a
    /// round cap with a pointer line, the name and the value beside it. The whole cell `r` is the widget.
    pub fn knob(&mut self, id: Id, r: R, top: &str, label: &str, value: &str, norm: f32, focus: bool, color: u32) {
        let d = 30.0;
        let n = norm.clamp(0.0, 1.0);
        let (cx, cy) = (r.0 + 8.0 + d * 0.5, r.1 + r.3 * 0.5);
        self.rect(r, ink(0.045), ink(0.16), 4.0);
        for k in 0..9 {
            let t = k as f32 / 8.0;
            let a = (-135.0 + 270.0 * t).to_radians();
            let (px, py) = (cx + a.sin() * (d * 0.5 + 4.5), cy - a.cos() * (d * 0.5 + 4.5));
            let lit = t <= n + 0.001;
            self.rect((px - 1.6, py - 1.6, 3.2, 3.2), if lit { rgb(color, 1.0) } else { ink(0.28) }, NOPAINT, 1.6);
        }
        self.rect((cx - d * 0.5, cy - d * 0.5, d, d), rgb(0x0F0C0A, 1.0), ink(0.55), d * 0.5);
        self.rect((cx - d * 0.5 + 3.0, cy - d * 0.5 + 3.0, d - 6.0, d - 6.0), rgb(0x3A342D, 1.0), NOPAINT, d * 0.5);
        let a = (-135.0 + 270.0 * n).to_radians();
        for (i, rad) in [3.5f32, 7.0, 10.5].iter().enumerate() {
            let s = 4.2 - i as f32 * 0.7;
            self.rect((cx + a.sin() * rad - s * 0.5, cy - a.cos() * rad - s * 0.5, s, s), rgb(if i == 2 { color } else { 0xF1EADF }, 1.0), NOPAINT, s * 0.5);
        }
        let tx = r.0 + 46.0;
        let w = r.0 + r.2 - tx;
        if top.is_empty() {
            self.text((tx, r.1 + 8.0, w, 16.0), label, 9.0, ink(0.95), 0);
            self.text((tx, r.1 + 25.0, w, 16.0), value, 10.0, rgb(color, 1.0), 0);
        } else {
            self.text((tx, r.1 + 3.0, w, 14.0), top, 9.0, rgb(color, 1.0), 0);
            self.text((tx, r.1 + 16.0, w, 14.0), label, 9.0, ink(0.95), 0);
            self.text((tx, r.1 + 30.0, w, 16.0), value, 10.0, ink(0.85), 0);
        }
        if focus {
            self.rect((r.0 - 1.5, r.1 - 1.5, r.2 + 3.0, r.3 + 3.0), NOPAINT, accent(1.0), 5.0);
        }
        self.widgets.push(Wid { r, id });
    }
    /// A vertical slider tile: label on top, value below, a fill bar.
    pub fn tile(&mut self, id: Id, r: R, label: &str, value: &str, norm: f32, focus: bool, color: Option<u32>) {
        self.rect(r, ink(0.06), ink(0.35), 4.0);
        let n = norm.clamp(0.0, 1.0);
        let bar = (r.0 + r.2 * 0.5 - 14.0, r.1 + 40.0, 28.0, r.3 - 50.0);
        self.rect(bar, ink(0.10), ink(0.3), 3.0);
        let fh = bar.3 * n;
        match color {
            Some(c) => self.rect((bar.0, bar.1 + bar.3 - fh, bar.2, fh), rgb(c, 0.9), NOPAINT, 3.0),
            None => self.rect((bar.0, bar.1 + bar.3 - fh, bar.2, fh), accent(0.95), NOPAINT, 3.0),
        }
        self.text((r.0, r.1 + 2.0, r.2, 18.0), label, 11.0, ink(0.9), 1);
        self.text((r.0, r.1 + 20.0, r.2, 18.0), value, 12.0, accent(1.0), 1);
        if focus {
            self.rect((r.0 - 2.0, r.1 - 2.0, r.2 + 4.0, r.3 + 4.0), NOPAINT, accent(1.0), 6.0);
        }
        self.widgets.push(Wid { r, id });
    }
}

/// The widget the arrow `dir` (dx, dy) reaches from `cur`: the nearest one
/// in that direction, preferring the straighter line.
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
