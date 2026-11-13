//! The PATCH canvas as data: where every block card sits (six columns follow the signal from left to right, three rows,
//! more columns scroll), where its jacks are on the card's edges, how a cable runs between two jacks, and the small
//! picture each kind of block carries. `ui.rs` turns this into touch zones and paint; the tests assert it directly.
use super::blocks::*;
use super::graph::*;
use super::ui::Rect;
use crate::apps::pedalboard::canvas::Canvas;

/// The area the cards live in.
pub const CANVAS: Rect = Rect::new(8, 68, 784, 258);
pub const CARD_W: i32 = 104;
pub const CARD_H: i32 = 80;
pub const COL_GAP: i32 = 28;
pub const ROW_GAP: i32 = 9;
/// Columns and rows on screen at once.
pub const COLS: usize = 6;
pub const ROWS: usize = 3;
const X0: i32 = CANVAS.x + (CANVAS.w - (COLS as i32 * CARD_W + (COLS as i32 - 1) * COL_GAP)) / 2;
/// Jack dots: radius, the first one's distance from the card's top, and their pitch.
pub const PORT_R: f32 = 5.0;
pub const PORT_Y0: i32 = 30;
pub const PORT_PITCH: i32 = 14;

/// Where each block of a patch sits: `cell[b]` is (column, row); `cols` is how many columns the patch needs;
/// `feedback[c]` says that patched cable `c` closes a loop (it gets the one-block delay and a dot).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    pub cell: Vec<(usize, usize)>,
    pub cols: usize,
    pub feedback: Vec<bool>,
}

/// Lays a patch out along its signal flow. A block sits one column to the right of the furthest thing feeding it;
/// a block that only feeds others (an envelope, an LFO) moves right until it is next to what it drives; a column
/// holds three cards, a fuller one spills into the next.
pub fn layout(p: &Patch) -> Layout {
    let nb = p.nodes.len();
    // the compiler's own plan: which cables close a loop, and the blocks with their sources first
    let (all, back, order) = plan(p);
    let back: Vec<bool> = all.iter().zip(&back).map(|(c, b)| *b || c.from >= nb || c.to >= nb).collect();
    let mut col = vec![0usize; nb];
    for &n in &order {
        col[n] = all.iter().enumerate().filter(|(e, c)| c.to == n && !back[*e]).map(|(_, c)| col[c.from] + 1).max().unwrap_or(0);
    }
    for &n in order.iter().rev() {
        if let Some(next) = all.iter().enumerate().filter(|(e, c)| c.from == n && !back[*e]).map(|(_, c)| col[c.to]).min() {
            col[n] = col[n].max(next.saturating_sub(1));
        }
    }
    // audio blocks at the top of a column, control blocks under them; a column of more than three spills over
    let audio = |b: usize| spec(p.nodes[b].kind).outs.iter().any(|j| j.class == Class::Audio) || spec(p.nodes[b].kind).outs.is_empty();
    let mut cell = vec![(0usize, 0usize); nb];
    let mut out_col = 0;
    for c in 0..=col.iter().copied().max().unwrap_or(0) {
        let mut here: Vec<usize> = (0..nb).filter(|b| col[*b] == c).collect();
        if here.is_empty() {
            continue;
        }
        here.sort_by_key(|b| (!audio(*b), *b));
        for (i, b) in here.iter().enumerate() {
            cell[*b] = (out_col + i / ROWS, i % ROWS);
        }
        out_col += here.len().div_ceil(ROWS);
    }
    let feedback = back[..p.cables.len()].to_vec();
    Layout { cell, cols: out_col.max(1), feedback }
}

impl Layout {
    /// The furthest the canvas can scroll, in columns.
    pub fn max_scroll(&self) -> usize {
        self.cols.saturating_sub(COLS)
    }
    /// The scroll position that shows block `b`, moving as little as possible from `scroll`.
    pub fn reveal(&self, b: usize, scroll: usize) -> usize {
        let Some(&(c, _)) = self.cell.get(b) else { return scroll.min(self.max_scroll()) };
        if c < scroll {
            c
        } else if c >= scroll + COLS {
            c + 1 - COLS
        } else {
            scroll.min(self.max_scroll())
        }
    }
}

/// The card of the cell (column, row) with the canvas scrolled by `scroll` columns, whether or not it is on screen.
pub fn card_at(cell: (usize, usize), scroll: usize) -> Rect {
    Rect::new(X0 + (cell.0 as i32 - scroll as i32) * (CARD_W + COL_GAP), CANVAS.y + cell.1 as i32 * (CARD_H + ROW_GAP), CARD_W, CARD_H)
}
/// The same, only when the whole card is on screen.
pub fn card_rect(cell: (usize, usize), scroll: usize) -> Option<Rect> {
    (cell.0 >= scroll && cell.0 < scroll + COLS && cell.1 < ROWS).then(|| card_at(cell, scroll))
}
/// The centre of jack `j` on a card: inputs on the left edge, outputs on the right.
pub fn port(card: Rect, output: bool, j: usize) -> (f32, f32) {
    ((card.x + if output { card.w } else { 0 }) as f32, (card.y + PORT_Y0 + j as i32 * PORT_PITCH) as f32)
}

/// How a cable is drawn. Colour is never the only difference: audio is thick and solid, control is thinner and
/// dashed, a gate is dotted, a normalled connection is a faint dotted hairline.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct CableStyle {
    pub width: f32,
    pub colour: u32,
    /// segments drawn, then skipped, out of the 24 a cable is cut into
    pub on: usize,
    pub off: usize,
}
pub fn cable_style(class: Class, normalled: bool) -> CableStyle {
    if normalled {
        return CableStyle { width: 1.0, colour: super::ui::EDGE, on: 1, off: 1 };
    }
    match class {
        Class::Audio => CableStyle { width: 3.0, colour: super::ui::TEAL, on: 1, off: 0 },
        Class::Cv => CableStyle { width: 2.0, colour: super::ui::AMBER, on: 2, off: 1 },
        Class::Gate => CableStyle { width: 2.0, colour: super::ui::AMBER, on: 1, off: 1 },
    }
}
pub const CABLE_SEGS: usize = 24;
/// The points of a cable from an output jack to an input jack: a curve that leaves and arrives horizontally.
pub fn cable_points(a: (f32, f32), b: (f32, f32)) -> [(f32, f32); CABLE_SEGS + 1] {
    let h = if b.0 > a.0 { ((b.0 - a.0) * 0.5).max(18.0) } else { 70.0 };
    let (c1, c2) = ((a.0 + h, a.1), (b.0 - h, b.1));
    std::array::from_fn(|i| {
        let t = i as f32 / CABLE_SEGS as f32;
        let u = 1.0 - t;
        let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
        (w[0] * a.0 + w[1] * c1.0 + w[2] * c2.0 + w[3] * b.0, w[0] * a.1 + w[1] * c1.1 + w[2] * c2.1 + w[3] * b.1)
    })
}
/// Draws a cable, clipped to the canvas (a cable to a card that is scrolled away runs off the edge).
pub fn draw_cable(c: &mut Canvas, a: (f32, f32), b: (f32, f32), st: CableStyle, dot: bool) {
    let pts = cable_points(a, b);
    let (lo, hi) = (CANVAS.x as f32, (CANVAS.x + CANVAS.w) as f32);
    for i in 0..CABLE_SEGS {
        if i % (st.on + st.off) >= st.on {
            continue;
        }
        let (p, q) = (pts[i], pts[i + 1]);
        if p.0 < lo || q.0 < lo || p.0 > hi || q.0 > hi {
            continue;
        }
        c.line(p.0, p.1, q.0, q.1, st.width, st.colour);
    }
    let m = pts[CABLE_SEGS / 2];
    if dot && m.0 > lo && m.0 < hi {
        c.circle(m.0, m.1, 5.0, st.colour);
        c.circle(m.0, m.1, 2.0, super::ui::BG);
    }
}
/// A jack on a card's edge. The shape says the class: a disc is audio, a square is a control voltage, a ring is a gate.
pub fn draw_port(c: &mut Canvas, at: (f32, f32), class: Class, col: u32) {
    c.circle(at.0, at.1, PORT_R + 2.0, super::ui::BG);
    match class {
        Class::Audio => c.circle(at.0, at.1, PORT_R, col),
        Class::Cv => c.rect(at.0 as i32 - 4, at.1 as i32 - 4, 9, 9, col),
        Class::Gate => c.ring(at.0, at.1, PORT_R - 1.0, 2.0, col),
    }
}

/// The small picture on a card: what the block does, at a glance.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Glyph {
    Keys,
    Saw,
    Pulse,
    Sine,
    Noise,
    Filter,
    Amp,
    Env,
    Lfo,
    Mix,
    Out,
    Fold,
    Cross,
    Steps,
    Echo,
    Chip,
}
pub const GLYPH_W: i32 = 20;
pub const GLYPH_H: i32 = 14;
/// Draws a glyph in a 20 x 14 box whose top left corner is (x, y).
pub fn draw_glyph(c: &mut Canvas, g: Glyph, x: i32, y: i32, col: u32) {
    let (fx, fy) = (x as f32, y as f32);
    let mut poly = |pts: &[(f32, f32)]| {
        for w in pts.windows(2) {
            c.line(fx + w[0].0 * 20.0, fy + w[0].1 * 14.0, fx + w[1].0 * 20.0, fy + w[1].1 * 14.0, 1.6, col);
        }
    };
    match g {
        Glyph::Keys => {
            poly(&[(0.0, 0.1), (1.0, 0.1), (1.0, 0.9), (0.0, 0.9), (0.0, 0.1)]);
            poly(&[(0.33, 0.1), (0.33, 0.9)]);
            poly(&[(0.66, 0.1), (0.66, 0.9)]);
        }
        Glyph::Saw => poly(&[(0.0, 0.9), (0.5, 0.1), (0.5, 0.9), (1.0, 0.1), (1.0, 0.9)]),
        Glyph::Pulse => poly(&[(0.0, 0.9), (0.0, 0.1), (0.4, 0.1), (0.4, 0.9), (0.7, 0.9), (0.7, 0.1), (1.0, 0.1), (1.0, 0.9)]),
        Glyph::Sine => {
            let pts: Vec<(f32, f32)> = (0..=12).map(|i| (i as f32 / 12.0, 0.5 - 0.42 * (i as f32 / 12.0 * std::f32::consts::TAU).sin())).collect();
            poly(&pts);
        }
        Glyph::Noise => poly(&[(0.0, 0.5), (0.1, 0.1), (0.2, 0.8), (0.3, 0.3), (0.42, 0.95), (0.52, 0.05), (0.62, 0.6), (0.72, 0.25), (0.84, 0.9), (0.92, 0.4), (1.0, 0.55)]),
        Glyph::Filter => poly(&[(0.0, 0.3), (0.45, 0.3), (0.6, 0.1), (0.72, 0.3), (1.0, 0.95)]),
        Glyph::Amp => poly(&[(0.1, 0.05), (0.9, 0.5), (0.1, 0.95), (0.1, 0.05)]),
        Glyph::Env => poly(&[(0.0, 0.95), (0.2, 0.05), (0.4, 0.45), (0.7, 0.45), (1.0, 0.95)]),
        Glyph::Lfo => poly(&[(0.0, 0.5), (0.25, 0.1), (0.75, 0.9), (1.0, 0.5)]),
        Glyph::Mix => {
            poly(&[(0.0, 0.1), (0.5, 0.5), (0.0, 0.9)]);
            poly(&[(0.0, 0.5), (1.0, 0.5)]);
        }
        Glyph::Out => {
            poly(&[(0.0, 0.3), (0.3, 0.3), (0.6, 0.05), (0.6, 0.95), (0.3, 0.7), (0.0, 0.7), (0.0, 0.3)]);
            poly(&[(0.8, 0.25), (0.95, 0.5), (0.8, 0.75)]);
        }
        Glyph::Fold => poly(&[(0.0, 0.9), (0.25, 0.1), (0.4, 0.6), (0.6, 0.4), (0.75, 0.9), (1.0, 0.1)]),
        Glyph::Cross => {
            poly(&[(0.1, 0.1), (0.9, 0.9)]);
            poly(&[(0.1, 0.9), (0.9, 0.1)]);
        }
        Glyph::Steps => poly(&[(0.0, 0.9), (0.25, 0.9), (0.25, 0.6), (0.5, 0.6), (0.5, 0.35), (0.75, 0.35), (0.75, 0.1), (1.0, 0.1)]),
        Glyph::Echo => {
            poly(&[(0.1, 0.05), (0.1, 0.95)]);
            poly(&[(0.4, 0.25), (0.4, 0.95)]);
            poly(&[(0.7, 0.5), (0.7, 0.95)]);
            poly(&[(0.95, 0.7), (0.95, 0.95)]);
        }
        Glyph::Chip => {
            poly(&[(0.2, 0.15), (0.8, 0.15), (0.8, 0.85), (0.2, 0.85), (0.2, 0.15)]);
            poly(&[(0.0, 0.35), (0.2, 0.35)]);
            poly(&[(0.0, 0.65), (0.2, 0.65)]);
            poly(&[(0.8, 0.35), (1.0, 0.35)]);
            poly(&[(0.8, 0.65), (1.0, 0.65)]);
        }
    }
}

/// The picture of each kind of block.
pub fn glyph_of(k: Kind) -> Glyph {
    match k {
        Kind::Keys => Glyph::Keys,
        Kind::CoreSaw | Kind::TwinCore | Kind::DcoRamp | Kind::Subharm => Glyph::Saw,
        Kind::CorePulse | Kind::Sub | Kind::LfoSq | Kind::DivideDown | Kind::Clock | Kind::Comparator | Kind::Logic => Glyph::Pulse,
        Kind::Sine | Kind::TriCore | Kind::ThruZero => Glyph::Sine,
        Kind::Noise | Kind::Metal6 | Kind::KickT | Kind::Snare2T | Kind::HiHat | Kind::Clap4 => Glyph::Noise,
        Kind::Ladder4 | Kind::Svf | Kind::Ota2 | Kind::Diode4 | Kind::Sallen | Kind::LpGate | Kind::MultiIn | Kind::CmosSvf | Kind::PoleMix | Kind::Formant => Glyph::Filter,
        Kind::VcaOta | Kind::VcaLin | Kind::VcaExp | Kind::Attenuvert | Kind::OptoComp => Glyph::Amp,
        Kind::Adsr | Kind::Ad | Kind::Slew | Kind::FuncGen | Kind::EnvFollow | Kind::Accent => Glyph::Env,
        Kind::LfoTri | Kind::Phaser6 | Kind::RandVolt | Kind::Proximity => Glyph::Lfo,
        Kind::MixOpamp | Kind::CvMix | Kind::Crossfade | Kind::Pan => Glyph::Mix,
        Kind::Out => Glyph::Out,
        Kind::Wavefold | Kind::Drive => Glyph::Fold,
        Kind::Ring | Kind::Balanced => Glyph::Cross,
        Kind::Sh | Kind::Quantise | Kind::Seq8 | Kind::ShiftReg => Glyph::Steps,
        Kind::DelayBbd | Kind::ChorusBbd | Kind::Flange | Kind::Spring | Kind::TapeEcho | Kind::Ensemble | Kind::FreqShift => Glyph::Echo,
        Kind::NoiseLfsr | Kind::KickVco | Kind::TomT | Kind::Cowbell2 | Kind::SweepDrum => Glyph::Noise,
        Kind::ChaosReg => Glyph::Steps,
        Kind::PhaseLock => Glyph::Pulse,
        Kind::Grit12 | Kind::FixedBank | Kind::Vocoder10 | Kind::ResEq | Kind::LadderHp | Kind::HpfRes | Kind::TwinPeak => Glyph::Filter,
        Kind::Animator => Glyph::Lfo,
        Kind::Rectifier | Kind::FuzzGe | Kind::Iron => Glyph::Fold,
        Kind::SineShape => Glyph::Sine,
        Kind::Triode | Kind::SwingVca | Kind::FetLimit => Glyph::Amp,
        Kind::MixDiscrete => Glyph::Mix,
        Kind::Vibe4 | Kind::Rotary | Kind::Spread => Glyph::Filter,
        Kind::Trapezoid | Kind::Ribbon | Kind::Pressure => Glyph::Lfo,
        Kind::Quadrature => Glyph::Sine,
        Kind::GateDelay | Kind::SeqSwitch | Kind::TouchPlate => Glyph::Steps,
        Kind::ClockDiv => Glyph::Pulse,
        Kind::MinMax => Glyph::Fold,
        Kind::Board => Glyph::Chip,
    }
}
