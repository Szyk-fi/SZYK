//! Weave's screen as data: a list of rectangles in the shared DAW panel (784 x 360 units on the Rove, 320 x 240 pixels on
//! the SNAP) and the list of things a finger can hit. Every touch target is at least 46 x 46 units; no text is below 14.

use crate::app::{DawCell, Paint};

pub use crate::snap_input::Layout;

/// The 800x480 screen's panel (784 x 360, touch).
pub const ROVE: Layout = Layout { name: "ROVE 800x480", w: 784.0, h: 360.0, tracks_shown: 6, row_h: 46.0, touch: true };
/// The SNAP's 320 x 240 screen (no touch). Never run on the device; `snap_views.rs` draws it.
pub const SNAP: Layout = Layout { name: "SNAP 320x240", w: 320.0, h: 240.0, tracks_shown: 6, row_h: 22.0, touch: false };
pub const W: f32 = ROVE.w;
pub const H: f32 = ROVE.h;
pub type R = (f32, f32, f32, f32);

/// The four layers of one grid: the same pattern at four depths.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layer {
    Tap,
    Shape,
    Rules,
    Wire,
}
pub const LAYERS: [Layer; 4] = [Layer::Tap, Layer::Shape, Layer::Rules, Layer::Wire];

impl Layer {
    pub fn name(self) -> &'static str {
        match self {
            Layer::Tap => "TAP",
            Layer::Shape => "SHAPE",
            Layer::Rules => "RULES",
            Layer::Wire => "WIRE",
        }
    }
    pub fn index(self) -> usize {
        LAYERS.iter().position(|l| *l == self).unwrap_or(0)
    }
    pub fn step(self, d: i32) -> Layer {
        LAYERS[(self.index() as i32 + d).rem_euclid(LAYERS.len() as i32) as usize]
    }
    /// One line that says what the layer is for.
    pub fn about(self) -> &'static str {
        match self {
            Layer::Tap => "TAP A SQUARE: A NOTE. NOTHING IS WRONG.",
            Layer::Shape => "PICK A STEP, THEN GIVE IT CHARACTER.",
            Layer::Rules => "RULES BEND THE PATTERN. NOTHING IS LOST.",
            Layer::Wire => "LET YOUR HANDS AND LFO MOVE THINGS.",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Grid,
    Share,
}

/// Every value a row of the screen can show.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum F {
    // TAP
    Tempo,
    Swing,
    Key,
    Scale,
    Len,
    Level,
    Pan,
    Sound,
    Mute,
    Solo,
    // SHAPE
    Note,
    Ratchet,
    Chance,
    Cond,
    Nudge,
    // RULES
    RuleSlot,
    RuleKind,
    RuleA,
    RuleB,
    RuleOn,
    RuleAdd,
    RuleDel,
    // WIRE
    WireSlot,
    WireSrc,
    WireDst,
    WireAmt,
    LfoRate,
    WireAdd,
    WireDel,
}

impl F {
    /// An action row has no value: it is pressed.
    pub fn is_action(self) -> bool {
        matches!(self, F::RuleAdd | F::RuleDel | F::WireAdd | F::WireDel)
    }
}

pub const TAP_FIELDS: [F; 10] = [F::Tempo, F::Swing, F::Key, F::Scale, F::Len, F::Level, F::Pan, F::Sound, F::Mute, F::Solo];
pub const SHAPE_FIELDS: [F; 5] = [F::Note, F::Ratchet, F::Chance, F::Cond, F::Nudge];
pub const RULE_FIELDS: [F; 7] = [F::RuleSlot, F::RuleKind, F::RuleA, F::RuleB, F::RuleOn, F::RuleAdd, F::RuleDel];
pub const WIRE_FIELDS: [F; 7] = [F::WireSlot, F::WireSrc, F::WireDst, F::WireAmt, F::LfoRate, F::WireAdd, F::WireDel];

pub fn fields_of(l: Layer) -> &'static [F] {
    match l {
        Layer::Tap => &TAP_FIELDS,
        Layer::Shape => &SHAPE_FIELDS,
        Layer::Rules => &RULE_FIELDS,
        Layer::Wire => &WIRE_FIELDS,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Id {
    Play,
    Undo,
    Redo,
    LayerTab(Layer),
    ShareTab,
    GridTab,
    Track(u8),
    /// A step of the grid (0 to 15 of the page shown).
    Step(u8),
    Page,
    /// A row's label: focus it.
    Row(F),
    Dec(F),
    Inc(F),
    Surprise,
    Mutate,
    Slot(u8),
    Save,
    Load,
    Export,
    /// A character of the code keyboard (its value, 0 to 31).
    Sym(u8),
    Back,
    ClearCode,
    LoadCode,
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

/// The smallest text on any screen.
pub const TEXT: f32 = 14.0;

#[derive(Default)]
pub struct Frame {
    pub cells: Vec<DawCell>,
    pub widgets: Vec<Wid>,
}

impl Frame {
    pub fn rect(&mut self, r: R, fill: Paint, line: Paint, radius: f32) {
        self.cells.push(DawCell { x: r.0, y: r.1, w: r.2, h: r.3, fill, line, text: String::new(), ink: NOPAINT, size: 0.0, align: 0, radius });
    }
    /// Text; `align` 0 left, 1 centre, 2 right.
    pub fn text(&mut self, r: R, s: &str, size: f32, ink: Paint, align: u8) {
        self.cells.push(DawCell { x: r.0, y: r.1, w: r.2, h: r.3, fill: NOPAINT, line: NOPAINT, text: s.to_string(), ink, size: size.max(TEXT), align, radius: 0.0 });
    }
    fn paints(on: bool, color: Option<u32>) -> (Paint, Paint, Paint) {
        match (on, color) {
            (true, Some(c)) => (rgb(c, 0.92), rgb(c, 1.0), paper(1.0)),
            (true, None) => (accent(1.0), accent(1.0), paper(1.0)),
            (false, Some(c)) => (rgb(c, 0.16), rgb(c, 0.7), ink(0.95)),
            (false, None) => (ink(0.08), ink(0.4), ink(0.95)),
        }
    }
    /// A tappable rectangle with a label. `color` is a track colour; with none the button is plain ink / accent.
    pub fn button(&mut self, id: Id, r: R, label: &str, on: bool, color: Option<u32>) {
        let (fill, line, text) = Frame::paints(on, color);
        self.cells.push(DawCell { x: r.0, y: r.1, w: r.2, h: r.3, fill, line, text: label.to_string(), ink: text, size: TEXT, align: 1, radius: 4.0 });
        self.widgets.push(Wid { r, id });
    }
    /// A labelled rectangle that is not a touch target (the SNAP has no touch).
    pub fn chip(&mut self, r: R, label: &str, on: bool, color: Option<u32>) {
        let (fill, line, text) = Frame::paints(on, color);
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
