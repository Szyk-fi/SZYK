//! Runnel's screen as data: a list of rectangles in a panel space (the shared DAW panel draws them), and the list of
//! things a finger can hit. Text is never below 14 units; every button is at least 48 units each way. The one big grid
//! is a single touch zone (its rows are 18 units tall, so a tap picks the row from where it lands; the 48-unit buttons
//! under it nudge the cursor exactly).
//!
//! The panel space comes from a `Layout`. `ROVE` is the 800x480 screen's panel (784 x 360). `SNAP` is the 320 x 240
//! screen of the pocket device: every view has a compact picture in `snap_views.rs` and its keys are in `snap.rs`;
//! nothing about it has been run on the device.

use crate::app::{DawCell, Paint};

pub type R = (f32, f32, f32, f32);

pub use crate::snap_input::Layout;

/// The 800x480 screen's panel (784 x 360, touch).
pub const ROVE: Layout = Layout { name: "ROVE 800x480", w: 784.0, h: 360.0, tracks_shown: 8, row_h: 18.0, touch: true };
/// The SNAP's 320 x 240 screen (no touch, no D-pad): three tracks of ten rows at a time, 14 px text. Never run on the device.
pub const SNAP: Layout = Layout { name: "SNAP 320x240", w: 320.0, h: 240.0, tracks_shown: 3, row_h: 15.0, touch: false };
pub const W: f32 = ROVE.w;
pub const H: f32 = ROVE.h;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Pattern,
    Song,
    Sound,
    Mix,
    File,
}

/// The screens that exist so far.
pub const VIEWS: [View; 5] = [View::Pattern, View::Song, View::Sound, View::Mix, View::File];

impl View {
    pub fn name(self) -> &'static str {
        match self {
            View::Pattern => "PATTERN",
            View::Song => "SONG",
            View::Sound => "SOUND",
            View::Mix => "MIX",
            View::File => "FILE",
        }
    }
    /// The label on the tab: the pattern screen is PAT so it fits its button.
    pub fn tab(self) -> &'static str {
        match self {
            View::Pattern => "PAT",
            v => v.name(),
        }
    }
    pub fn index(self) -> usize {
        VIEWS.iter().position(|v| *v == self).unwrap_or(0)
    }
    pub fn step(self, d: i32) -> View {
        VIEWS[(self.index() as i32 + d).rem_euclid(VIEWS.len() as i32) as usize]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Id {
    Play,
    Rec,
    Undo,
    Redo,
    TempoDown,
    TempoUp,
    Tab(View),
    /// The four soft keys F1 to F4.
    Soft(u8),
    Minus,
    Plus,
    /// A sticky SHIFT for touch.
    Shift,
    /// The tracker grid as one touch zone.
    Grid,
    /// A field of the strip above the grid.
    Head(u8),
    ClearCell,
    NoteOff,
    RowUp,
    RowDown,
    // song
    /// One of the sixteen commands of the SHIFT legend (the pads' second meaning).
    Legend(u8),
    OrderRow(u8),
    OrderAdd,
    OrderDel,
    OrderUp,
    OrderDown,
    PatNew,
    PatCopy,
    PlayMode,
    // sound
    SlotRow(u8),
    SlotField(u8),
    TrackPick(u8),
    Audition,
    // mix
    Fader(u8),
    Mute(u8),
    Solo(u8),
    SpaceFader,
    MasterFader,
    // file
    Starter(u8),
    Slot(u8),
    Save,
    Load,
    Export,
    New,
}

impl Id {
    pub fn draggable(self) -> bool {
        matches!(self, Id::Fader(_) | Id::SpaceFader | Id::MasterFader | Id::Grid)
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
/// The one state colour besides the tracks': the record red.
pub const REC_RED: u32 = 0xE8574A;

/// The smallest text on any screen.
pub const TEXT: f32 = 14.0;
/// The width of one character of the panel's monospace font at `TEXT` (JetBrains Mono is 0.6 em).
pub const CHAR_W: f32 = TEXT * 0.6;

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
        self.cells.push(DawCell { x: r.0, y: r.1, w: r.2, h: r.3, fill: NOPAINT, line: NOPAINT, text: s.to_string(), ink, size: size.max(TEXT), align, radius: 0.0 });
    }
    /// A tappable rectangle with a label. `color` is a track colour; with none the button is plain ink / accent.
    pub fn button(&mut self, id: Id, r: R, label: &str, on: bool, color: Option<u32>) {
        let (fill, line, text) = match (on, color) {
            (true, Some(c)) => (rgb(c, 0.92), rgb(c, 1.0), paper(1.0)),
            (true, None) => (accent(1.0), accent(1.0), paper(1.0)),
            (false, Some(c)) => (rgb(c, 0.16), rgb(c, 0.7), ink(0.95)),
            (false, None) => (ink(0.08), ink(0.4), ink(0.95)),
        };
        self.cells.push(DawCell { x: r.0, y: r.1, w: r.2, h: r.3, fill, line, text: label.to_string(), ink: text, size: TEXT, align: 1, radius: 4.0 });
        self.widgets.push(Wid { r, id });
    }
    /// A labelled rectangle that is not a touch target (the SNAP has no touch).
    pub fn chip(&mut self, r: R, label: &str, on: bool, color: Option<u32>) {
        let (fill, line, text) = match (on, color) {
            (true, Some(c)) => (rgb(c, 0.92), rgb(c, 1.0), paper(1.0)),
            (true, None) => (accent(1.0), accent(1.0), paper(1.0)),
            (false, Some(c)) => (rgb(c, 0.16), rgb(c, 0.7), ink(0.95)),
            (false, None) => (ink(0.08), ink(0.4), ink(0.95)),
        };
        self.cells.push(DawCell { x: r.0, y: r.1, w: r.2, h: r.3, fill, line, text: label.to_string(), ink: text, size: TEXT, align: 1, radius: 3.0 });
    }
    /// A button that cannot be used right now: drawn faint, and not a widget.
    pub fn ghost(&mut self, r: R, label: &str) {
        self.cells.push(DawCell { x: r.0, y: r.1, w: r.2, h: r.3, fill: ink(0.03), line: ink(0.18), text: label.to_string(), ink: ink(0.35), size: TEXT, align: 1, radius: 4.0 });
    }
    pub fn focus_ring(&mut self, r: R) {
        self.rect((r.0 - 2.0, r.1 - 2.0, r.2 + 4.0, r.3 + 4.0), NOPAINT, accent(1.0), 6.0);
    }
}
