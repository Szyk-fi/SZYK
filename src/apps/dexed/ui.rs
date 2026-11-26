//! Dexed's picture and its touch map, in one place so they cannot drift apart.
//!
//! The picture is a wide canvas of five panels, 704 px each with a 16 px gap (`SPEC`): OPERATORS, ENVELOPES, ALGORITHM,
//! LFO + PEG and VOICE (the bank browser opens as a sheet over the VOICE panel). `build` turns what the app knows
//! (`Model`) and where the player is (`State`) into a list of widgets in canvas coordinates (plus the header and the
//! keyboard, which are `fixed` to the window); `paint` draws the 800 x 432 window of that list at `view_x`, and the app
//! hit-tests the same list, so a button is where it is drawn. The edge strips and the slider are the shell's
//! (`ui_kit::pan`). Plain flat tiles on black, one accent, Barlow 14 px and up, every touch target 48 px or more.

#[allow(unused_imports)]
use crate::ui_kit::wide_kit::{accent, fill};

use super::algo;
use super::voice::*;
use crate::apps::pedalboard::canvas::{mix, Canvas};
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::{self, text as draw_text, Face};

pub const W: i32 = 800;
pub const H: i32 = 432;
/// The first row of a panel (below the header), a row's height and the pitch of rows.
pub const TOP: i32 = 52;
pub const ROW: i32 = 48;
pub const STEP: i32 = 52;
pub const PANEL_W: i32 = 704;
pub const GAP: i32 = 16;
pub const MARGIN: i32 = 48;

pub const P_OPS: usize = 0;
pub const P_ENV: usize = 1;
pub const P_ALG: usize = 2;
pub const P_LFO: usize = 3;
pub const P_VOICE: usize = 4;
pub const PANELS: [Panel; 5] = [
    Panel { name: "OPERATORS", width: PANEL_W },
    Panel { name: "ENVELOPES", width: PANEL_W },
    Panel { name: "ALGORITHM", width: PANEL_W },
    Panel { name: "LFO + PEG", width: PANEL_W },
    Panel { name: "VOICE", width: PANEL_W },
];
pub static SPEC: WideSpec = WideSpec { panels: &PANELS, gap: GAP, margin: MARGIN };

/// The canvas x where panel `p` starts.
pub fn px(p: usize) -> i32 {
    p as i32 * (PANEL_W + GAP)
}

pub const BG: u32 = ui_kit::BG;
pub const TILE: u32 = ui_kit::TILE;
pub const LINE: u32 = ui_kit::LINE2;
pub const INK: u32 = ui_kit::INK;
pub const DIM: u32 = ui_kit::DIM;
pub const WHITE: u32 = 0xFFFFFF;
/// The dark red of a slider's fill and of the selected thing.

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x, y, w, h }
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x as f32 && x < (self.x + self.w) as f32 && y >= self.y as f32 && y < (self.y + self.h) as f32
    }
    pub fn center(&self) -> (f32, f32) {
        (self.x as f32 + self.w as f32 / 2.0, self.y as f32 + self.h as f32 / 2.0)
    }
}

/// What a slider sets.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tgt {
    F(Field),
    Macro(usize),
}

/// What a touch does.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    Prev,
    Next,
    Compare,
    Store,
    Hear,
    /// Open the bank browser (a sheet over the VOICE panel) and bring that panel in view.
    OpenBank,
    CloseBank,
    /// Pick an operator (its row is lit, the ENVELOPES panel shows it).
    Op(usize),
    /// Pick an operator and bring the ENVELOPES panel in view.
    EditOp(usize),
    /// What the ENVELOPES panel edits: 0 to 5 an operator, 6 the pitch envelope.
    EnvTarget(usize),
    OpOn(usize),
    Toggle(Field),
    AlgStep(i32),
    AlgGrid,
    AlgBack,
    AlgPick(usize),
    Bank(usize),
    Voice(usize),
    Fav(usize),
    FavOnly,
    Search,
    Key(char),
    KeyBack,
    KeySpace,
    KeyDone,
    KeyCancel,
    BankScroll(i32),
    VoiceScroll(i32),
    Recall,
    ExportBank,
    ExportVoice,
    Import,
    Rename,
    Init,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Plain,
    Accent,
    Quiet,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Kind {
    Btn { label: String, right: String, on: bool, tone: Tone, left: bool },
    Slider { tgt: Tgt, label: String, value: String, frac: f32 },
    /// The draggable envelope: the operator's EG or the pitch EG.
    Env { peg: bool },
    /// The wires of the algorithm, painted behind its operator nodes.
    Diagram { alg: usize },
    Node { op: usize, on: bool, level: f32 },
    Thumb { alg: usize, on: bool },
    Text { s: String, tone: Tone, big: bool },
    Wave { wave: u8 },
    /// The level of the output and how many voices sound.
    Meter { v: f32, voices: usize },
    Toast { s: String },
    /// An operator's name on its row: carriers in the accent.
    Chip { op: usize, carrier: bool, selected: bool },
    /// An operator's envelope, small, on its row.
    MiniEg { op: usize, carrier: bool, selected: bool },
    /// The operators' output levels and the output waveform.
    Scope,
}

#[derive(Clone, PartialEq, Debug)]
pub struct W {
    pub r: Rect,
    pub kind: Kind,
    pub act: Option<Act>,
    /// In window pixels (the header, the keyboard, the toast), not canvas pixels: the pan does not move it.
    pub fixed: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kb {
    Search,
    Name,
}

/// Where the player is. Touch state (an envelope being dragged) lives in the app.
#[derive(Clone, Debug)]
pub struct State {
    /// What the ENVELOPES panel edits (and which operator row is lit): 0 to 5 an operator, 6 the pitch envelope.
    pub sel: usize,
    pub grid: bool,
    /// The bank browser is open over the VOICE panel.
    pub bank: bool,
    pub bank_top: usize,
    pub voice_top: usize,
    pub browse_bank: usize,
    pub search: String,
    pub fav_only: bool,
    pub kb: Option<Kb>,
    pub name_buf: String,
}

impl State {
    /// The operator the state points at (the pitch envelope reads as the last one for the operator-only controls).
    pub fn op(&self) -> usize {
        self.sel.min(5)
    }
    pub fn peg(&self) -> bool {
        self.sel >= 6
    }
}

impl Default for State {
    fn default() -> Self {
        State { sel: 0, grid: false, bank: false, bank_top: 0, voice_top: 0, browse_bank: 0, search: String::new(), fav_only: false, kb: None, name_buf: String::new() }
    }
}

/// What the picture shows of the app.
pub struct Model<'a> {
    /// The voice on show: the edit buffer, or the stored voice while comparing.
    pub v: &'a Dx7Voice,
    pub position: String,
    pub dirty: bool,
    pub compare: bool,
    pub op_on: [bool; 6],
    pub macros: [f32; N_MACROS],
    pub peak: f32,
    pub sounding: usize,
    /// The output as the audio thread wrote it (at most 240 samples across the last block): silence is a flat line.
    pub wave: Vec<f32>,
    /// name, voices, is the user's own bank
    pub banks: Vec<(String, usize, bool)>,
    pub loaded: Option<(usize, usize)>,
    /// the browse bank's voices that pass the filter: (index in the bank, name, favourite)
    pub list: Vec<(usize, String, bool)>,
    pub heard: bool,
    pub status: &'a str,
}

// ------------------------------------------------------------------------------------------------ the widgets

fn push(ws: &mut Vec<W>, r: Rect, kind: Kind, act: Option<Act>) {
    ws.push(W { r, kind, act, fixed: false });
}

fn fixed(ws: &mut Vec<W>, r: Rect, kind: Kind, act: Option<Act>) {
    ws.push(W { r, kind, act, fixed: true });
}

fn btn(ws: &mut Vec<W>, r: Rect, label: &str, act: Act, on: bool, tone: Tone) {
    push(ws, r, Kind::Btn { label: label.to_string(), right: String::new(), on, tone, left: false }, Some(act));
}

fn slider(ws: &mut Vec<W>, r: Rect, m: &Model, f: Field, label: Option<&str>) {
    slider_v(ws, r, m, f, label, None);
}

fn slider_v(ws: &mut Vec<W>, r: Rect, m: &Model, f: Field, label: Option<&str>, value: Option<String>) {
    let max = f.max().max(1) as f32;
    push(ws, r, Kind::Slider { tgt: Tgt::F(f), label: label.unwrap_or(f.label()).to_string(), value: value.unwrap_or_else(|| m.v.show(f)), frac: m.v.get(f) as f32 / max }, None);
}

fn macro_slider(ws: &mut Vec<W>, r: Rect, m: &Model, i: usize) {
    let x = m.macros[i];
    push(ws, r, Kind::Slider { tgt: Tgt::Macro(i), label: MACRO_NAMES[i].to_uppercase(), value: format!("{:+.0}%", (x - 0.5) * 200.0), frac: x }, None);
}

fn text(ws: &mut Vec<W>, r: Rect, s: &str, tone: Tone, big: bool) {
    push(ws, r, Kind::Text { s: s.to_string(), tone, big }, None);
}

fn carrier(m: &Model, op: usize) -> bool {
    algo::all()[m.v.algorithm()].is_carrier(op)
}

/// The main diagram's region on the ALGORITHM panel, and where each operator's node sits in it.
pub fn diagram_rect() -> Rect {
    Rect::new(px(P_ALG), TOP, 472, 264)
}
pub const NODE: i32 = 48;

pub fn node_centres(alg: usize, region: Rect, node: i32) -> [(f32, f32); 6] {
    let l = algo::layout(alg);
    let big = node >= 40;
    let sx = if big { 84.0 } else { (region.w as f32 - node as f32 - 4.0) / (l.cols - 1.0).max(1.0) }.min(if big { 84.0 } else { node as f32 * 1.7 });
    let pad = node as f32 / 2.0 + if big { 14.0 } else { 6.0 };
    let sy = if l.rows > 1 { ((region.h as f32 - 2.0 * pad) / (l.rows as f32 - 1.0)).min(if big { 92.0 } else { node as f32 * 1.7 }) } else { 0.0 };
    let (cx, cy) = region.center();
    let top = cy - sy * (l.rows as f32 - 1.0) / 2.0;
    let mut out = [(0.0, 0.0); 6];
    for op in 0..6 {
        out[op] = (cx + (l.at[op].x - (l.cols - 1.0) / 2.0) * sx, top + l.at[op].row as f32 * sy);
    }
    out
}

pub fn build(m: &Model, s: &State) -> Vec<W> {
    let mut ws = Vec::new();
    if let Some(kb) = s.kb {
        build_keyboard(&mut ws, s, kb);
        toast(&mut ws, m);
        return ws;
    }
    // the header: previous, the voice (opens the bank), next, A/B, store, hear
    let hb = |ws: &mut Vec<W>, r: Rect, label: &str, act: Act, on: bool, tone: Tone| fixed(ws, r, Kind::Btn { label: label.to_string(), right: String::new(), on, tone, left: false }, Some(act));
    hb(&mut ws, Rect::new(4, 0, 52, ROW), "<", Act::Prev, false, Tone::Plain);
    let mut name = format!("{} {}{}", m.position, m.v.name().to_uppercase(), if m.dirty { "*" } else { "" });
    name.truncate(22);
    fixed(&mut ws, Rect::new(60, 0, 300, ROW), Kind::Btn { label: name, right: String::new(), on: s.bank, tone: Tone::Plain, left: true }, Some(if s.bank { Act::CloseBank } else { Act::OpenBank }));
    hb(&mut ws, Rect::new(364, 0, 52, ROW), ">", Act::Next, false, Tone::Plain);
    hb(&mut ws, Rect::new(420, 0, 120, ROW), if m.compare { "B ORIG" } else { "A EDIT" }, Act::Compare, m.compare, Tone::Plain);
    hb(&mut ws, Rect::new(544, 0, 112, ROW), "STORE", Act::Store, false, Tone::Plain);
    hb(&mut ws, Rect::new(660, 0, 136, ROW), "HEAR", Act::Hear, false, Tone::Accent);
    build_ops(&mut ws, m, s);
    build_env(&mut ws, m, s);
    build_alg(&mut ws, m, s);
    build_lfo(&mut ws, m);
    if s.bank {
        build_bank(&mut ws, m, s);
    } else {
        build_voice(&mut ws, m);
    }
    toast(&mut ws, m);
    ws
}

fn toast(ws: &mut Vec<W>, m: &Model) {
    if !m.status.is_empty() {
        fixed(ws, Rect::new(60, 334, 680, 32), Kind::Toast { s: m.status.to_string() }, None);
    }
}

/// Panel 1: the six operators at once: name, on, output level, mode, coarse, fine, detune, and a small envelope.
fn build_ops(ws: &mut Vec<W>, m: &Model, s: &State) {
    let bx = px(P_OPS);
    for op in 0..6usize {
        let y = TOP + op as i32 * STEP;
        let o = op as u8;
        push(ws, Rect::new(bx, y, 52, ROW), Kind::Chip { op, carrier: carrier(m, op), selected: s.sel == op }, Some(Act::Op(op)));
        btn(ws, Rect::new(bx + 56, y, 48, ROW), if m.op_on[op] { "ON" } else { "OFF" }, Act::OpOn(op), false, if m.op_on[op] { Tone::Plain } else { Tone::Quiet });
        slider_v(ws, Rect::new(bx + 108, y, 128, ROW), m, Field::Op(o, OpF::Out), Some("OUT"), None);
        let mode = Field::Op(o, OpF::Mode);
        btn(ws, Rect::new(bx + 240, y, 60, ROW), &m.v.show(mode), Act::Toggle(mode), m.v.get(mode) == 1, Tone::Plain);
        slider_v(ws, Rect::new(bx + 304, y, 88, ROW), m, Field::Op(o, OpF::Coarse), Some("CRS"), None);
        slider_v(ws, Rect::new(bx + 396, y, 76, ROW), m, Field::Op(o, OpF::Fine), Some("FINE"), Some(m.v.get(Field::Op(o, OpF::Fine)).to_string()));
        slider_v(ws, Rect::new(bx + 476, y, 76, ROW), m, Field::Op(o, OpF::Detune), Some("DET"), None);
        push(ws, Rect::new(bx + 556, y, 148, ROW), Kind::MiniEg { op, carrier: carrier(m, op), selected: s.sel == op }, Some(Act::EditOp(op)));
    }
}

/// Panel 2: one envelope big (an operator's or the pitch EG), its eight values, and the operator's scaling and sensitivity.
fn build_env(ws: &mut Vec<W>, m: &Model, s: &State) {
    let bx = px(P_ENV);
    for i in 0..7usize {
        let label = if i < 6 { format!("OP{}", i + 1) } else { "PEG".to_string() };
        btn(ws, Rect::new(bx + i as i32 * 100, TOP, 96, ROW), &label, Act::EnvTarget(i), s.sel == i, Tone::Plain);
    }
    push(ws, Rect::new(bx, TOP + STEP, 440, 108), Kind::Env { peg: s.peg() }, None);
    env_sliders(ws, m, bx, 440, TOP + STEP + 112, s.peg(), s.op() as u8, 107);
    if s.peg() {
        text(ws, Rect::new(bx + 448, TOP + STEP, 256, 108), "PITCH EG. LEVEL 50 IS THE NOTE'S OWN PITCH, ABOVE IT BENDS UP", Tone::Quiet, false);
    } else {
        let o = s.op() as u8;
        let right = |i: i32| Rect::new(bx + 448, TOP + STEP + i * STEP, 256, ROW);
        slider(ws, right(0), m, Field::Op(o, OpF::Break), None);
        slider(ws, right(1), m, Field::Op(o, OpF::LDepth), None);
        slider(ws, right(2), m, Field::Op(o, OpF::RDepth), None);
        slider(ws, right(3), m, Field::Op(o, OpF::LCurve), None);
        slider(ws, right(4), m, Field::Op(o, OpF::RCurve), None);
        let y = TOP + STEP + 112 + 2 * STEP;
        slider(ws, Rect::new(bx, y, 144, ROW), m, Field::Op(o, OpF::Velocity), Some("VELOCITY"));
        slider(ws, Rect::new(bx + 148, y, 144, ROW), m, Field::Op(o, OpF::AmpMod), Some("AMP MOD"));
        slider(ws, Rect::new(bx + 296, y, 144, ROW), m, Field::Op(o, OpF::RateScale), Some("RATE SC"));
    }
}

/// The eight rate / level sliders of an envelope in four columns of width `cw` (two rows from `y0`).
fn env_sliders(ws: &mut Vec<W>, m: &Model, x: i32, w: i32, y0: i32, peg: bool, op: u8, cw: i32) {
    let gap = (w - 4 * cw) / 3;
    for i in 0..8usize {
        let (col, rowi) = (i % 4, i / 4);
        let f = match (peg, rowi) {
            (false, 0) => Field::Op(op, OpF::Rate(col as u8)),
            (false, _) => Field::Op(op, OpF::Level(col as u8)),
            (true, 0) => Field::G(GlobF::PegRate(col as u8)),
            (true, _) => Field::G(GlobF::PegLevel(col as u8)),
        };
        let label = format!("{}{}", if rowi == 0 { "R" } else { "L" }, col + 1);
        slider(ws, Rect::new(x + col as i32 * (cw + gap), y0 + rowi as i32 * STEP, cw, ROW), m, f, Some(&label));
    }
}

/// Panel 3: the algorithm drawn, the steppers, feedback, key sync, transpose, and the output scope.
fn build_alg(ws: &mut Vec<W>, m: &Model, s: &State) {
    let bx = px(P_ALG);
    let alg = m.v.algorithm();
    if s.grid {
        for i in 0..32 {
            let (cx, cy) = (i % 8, i / 8);
            push(ws, Rect::new(bx + cx as i32 * 88, TOP + cy as i32 * 64, 84, 60), Kind::Thumb { alg: i, on: i == alg }, Some(Act::AlgPick(i)));
        }
        btn(ws, Rect::new(bx, TOP + 4 * 64 + 4, PANEL_W, ROW), "BACK", Act::AlgBack, false, Tone::Plain);
        return;
    }
    let region = diagram_rect();
    push(ws, region, Kind::Diagram { alg }, None);
    let c = node_centres(alg, region, NODE);
    for op in 0..6 {
        push(ws, Rect::new(c[op].0 as i32 - NODE / 2, c[op].1 as i32 - NODE / 2, NODE, NODE), Kind::Node { op, on: m.op_on[op], level: m.v.get(Field::Op(op as u8, OpF::Out)) as f32 / 99.0 }, Some(Act::EditOp(op)));
    }
    let x = bx + 484;
    btn(ws, Rect::new(x, TOP, 64, ROW), "<", Act::AlgStep(-1), false, Tone::Plain);
    text(ws, Rect::new(x + 64, TOP, 92, ROW), &format!("ALG {:02}", alg + 1), Tone::Plain, true);
    btn(ws, Rect::new(x + 156, TOP, 64, ROW), ">", Act::AlgStep(1), false, Tone::Plain);
    btn(ws, Rect::new(x, TOP + STEP, 220, ROW), "ALL 32", Act::AlgGrid, false, Tone::Plain);
    slider(ws, Rect::new(x, TOP + 2 * STEP, 220, ROW), m, Field::G(GlobF::Feedback), None);
    let ks = Field::G(GlobF::OscSync);
    btn(ws, Rect::new(x, TOP + 3 * STEP, 220, ROW), &format!("KEY SYNC  {}", m.v.show(ks)), Act::Toggle(ks), m.v.get(ks) == 1, Tone::Plain);
    slider(ws, Rect::new(x, TOP + 4 * STEP, 220, ROW), m, Field::G(GlobF::Transpose), None);
    push(ws, Rect::new(bx, TOP + 272, PANEL_W, ROW), Kind::Scope, None);
}

/// Panel 4: the LFO on the left, the pitch envelope on the right.
fn build_lfo(ws: &mut Vec<W>, m: &Model) {
    let bx = px(P_LFO);
    let g = |f: GlobF| Field::G(f);
    let (c1, c2, w) = (bx, bx + 175, 171);
    slider(ws, Rect::new(c1, TOP, w, ROW), m, g(GlobF::LfoSpeed), Some("SPEED"));
    slider(ws, Rect::new(c2, TOP, w, ROW), m, g(GlobF::LfoDelay), Some("DELAY"));
    slider(ws, Rect::new(c1, TOP + STEP, w, ROW), m, g(GlobF::LfoPitch), None);
    slider(ws, Rect::new(c2, TOP + STEP, w, ROW), m, g(GlobF::LfoAmp), None);
    slider(ws, Rect::new(c1, TOP + 2 * STEP, w, ROW), m, g(GlobF::LfoWave), Some("WAVE"));
    slider(ws, Rect::new(c2, TOP + 2 * STEP, w, ROW), m, g(GlobF::PitchSens), None);
    let ks = g(GlobF::LfoSync);
    btn(ws, Rect::new(bx, TOP + 3 * STEP, 346, ROW), &format!("LFO KEY SYNC  {}", m.v.show(ks)), Act::Toggle(ks), m.v.get(ks) == 1, Tone::Plain);
    push(ws, Rect::new(bx, TOP + 4 * STEP, 346, 112), Kind::Wave { wave: m.v.get(g(GlobF::LfoWave)) }, None);
    // the pitch envelope
    let rx = bx + 358;
    push(ws, Rect::new(rx, TOP, 346, 160), Kind::Env { peg: true }, None);
    env_sliders(ws, m, rx, 346, TOP + 164, true, 0, 83);
    text(ws, Rect::new(rx, TOP + 164 + 2 * STEP + 4, 346, 40), "PITCH DEPTH NEEDS PITCH SENS ABOVE 0. THE MOD WHEEL ADDS TO BOTH DEPTHS", Tone::Quiet, false);
}

/// Panel 5: the five macros, the operator switches, the level, and the way into the banks.
fn build_voice(ws: &mut Vec<W>, m: &Model) {
    let bx = px(P_VOICE);
    for i in 0..N_MACROS {
        macro_slider(ws, Rect::new(bx, TOP + i as i32 * STEP, 346, ROW), m, i);
    }
    if !m.heard {
        text(ws, Rect::new(bx, TOP + 5 * STEP + 4, 346, 40), "TAP HEAR, OR PLAY A PAD", Tone::Accent, false);
    } else {
        text(ws, Rect::new(bx, TOP + 5 * STEP + 4, 346, 40), "MACROS MOVE MANY VALUES AT ONCE. THE MIDDLE IS THE VOICE AS STORED", Tone::Quiet, false);
    }
    let rx = bx + 358;
    for op in 0..6usize {
        let (col, row) = (op % 3, op / 3);
        btn(ws, Rect::new(rx + col as i32 * 117, TOP + row as i32 * STEP, 112, ROW), &format!("OP{} {}", op + 1, if m.op_on[op] { "ON" } else { "OFF" }), Act::OpOn(op), false, if m.op_on[op] { Tone::Plain } else { Tone::Quiet });
    }
    push(ws, Rect::new(rx, TOP + 2 * STEP, 346, ROW), Kind::Meter { v: m.peak, voices: m.sounding }, None);
    btn(ws, Rect::new(rx, TOP + 3 * STEP, 346, ROW), "BANKS AND VOICES", Act::OpenBank, false, Tone::Accent);
    btn(ws, Rect::new(rx, TOP + 4 * STEP, 170, ROW), "RECALL", Act::Recall, false, Tone::Plain);
    btn(ws, Rect::new(rx + 176, TOP + 4 * STEP, 170, ROW), "INIT VOICE", Act::Init, false, Tone::Quiet);
    btn(ws, Rect::new(rx, TOP + 5 * STEP, 170, ROW), "NAME", Act::Rename, false, Tone::Plain);
    btn(ws, Rect::new(rx + 176, TOP + 5 * STEP, 170, ROW), "STORE", Act::Store, false, Tone::Plain);
}

/// The bank browser: a full-height sheet over the VOICE panel.
fn build_bank(ws: &mut Vec<W>, m: &Model, s: &State) {
    let bx = px(P_VOICE);
    let rows = 5;
    for i in 0..rows {
        let bi = s.bank_top + i;
        let Some((name, _n, user)) = m.banks.get(bi) else { break };
        let mut label = name.to_uppercase();
        label.truncate(21);
        push(ws, Rect::new(bx, TOP + i as i32 * STEP, 196, ROW), Kind::Btn { label, right: String::new(), on: s.browse_bank == bi, tone: if *user { Tone::Accent } else { Tone::Plain }, left: true }, Some(Act::Bank(bi)));
    }
    btn(ws, Rect::new(bx, TOP + 5 * STEP, 96, ROW), "^", Act::BankScroll(-1), false, Tone::Plain);
    btn(ws, Rect::new(bx + 100, TOP + 5 * STEP, 96, ROW), "v", Act::BankScroll(1), false, Tone::Plain);
    // voices of the browse bank
    let (x, w) = (bx + 208, 304);
    btn(ws, Rect::new(x, TOP, w - 100, ROW), &if s.search.is_empty() { "SEARCH".to_string() } else { format!("\"{}\"", s.search.to_uppercase()) }, Act::Search, !s.search.is_empty(), Tone::Plain);
    btn(ws, Rect::new(x + w - 96, TOP, 96, ROW), "FAVS", Act::FavOnly, s.fav_only, Tone::Plain);
    for i in 0..5 {
        let Some((idx, name, fav)) = m.list.get(s.voice_top + i) else { break };
        let here = m.loaded == Some((s.browse_bank, *idx));
        let y = TOP + STEP + i as i32 * STEP;
        push(ws, Rect::new(x, y, w - 52, ROW), Kind::Btn { label: format!("{:02} {}", idx + 1, name.to_uppercase()), right: String::new(), on: here, tone: Tone::Plain, left: true }, Some(Act::Voice(*idx)));
        push(ws, Rect::new(x + w - 48, y, 48, ROW), Kind::Btn { label: if *fav { "*".into() } else { "+".into() }, right: String::new(), on: *fav, tone: Tone::Plain, left: false }, Some(Act::Fav(*idx)));
    }
    if m.list.is_empty() {
        text(ws, Rect::new(x, TOP + STEP + 8, w, 40), if s.fav_only { "NO FAVOURITES HERE YET" } else { "NOTHING MATCHES" }, Tone::Quiet, false);
    }
    // actions
    let x = bx + 520;
    btn(ws, Rect::new(x, TOP, 90, ROW), "^", Act::VoiceScroll(-1), false, Tone::Plain);
    btn(ws, Rect::new(x + 94, TOP, 90, ROW), "v", Act::VoiceScroll(1), false, Tone::Plain);
    btn(ws, Rect::new(x, TOP + STEP, 90, ROW), "STORE", Act::Store, false, Tone::Accent);
    btn(ws, Rect::new(x + 94, TOP + STEP, 90, ROW), "RECALL", Act::Recall, false, Tone::Plain);
    btn(ws, Rect::new(x, TOP + 2 * STEP, 184, ROW), "EXPORT BANK", Act::ExportBank, false, Tone::Plain);
    btn(ws, Rect::new(x, TOP + 3 * STEP, 184, ROW), "EXPORT VOICE", Act::ExportVoice, false, Tone::Plain);
    btn(ws, Rect::new(x, TOP + 4 * STEP, 90, ROW), "IMPORT", Act::Import, false, Tone::Plain);
    btn(ws, Rect::new(x + 94, TOP + 4 * STEP, 90, ROW), "NAME", Act::Rename, false, Tone::Plain);
    btn(ws, Rect::new(x, TOP + 5 * STEP, 184, ROW), "BACK", Act::CloseBank, false, Tone::Plain);
}

const KEYS: [&str; 4] = ["1234567890", "QWERTYUIOP", "ASDFGHJKL-", "ZXCVBNM.'&"];

fn build_keyboard(ws: &mut Vec<W>, s: &State, kb: Kb) {
    let (title, buf) = match kb {
        Kb::Search => ("SEARCH", &s.search),
        Kb::Name => ("NAME", &s.name_buf),
    };
    fixed(ws, Rect::new(50, 6, 700, 40), Kind::Text { s: format!("{title}: {}_", buf.to_uppercase()), tone: Tone::Accent, big: true }, None);
    for (r, row) in KEYS.iter().enumerate() {
        for (i, ch) in row.chars().enumerate() {
            fixed(ws, Rect::new(50 + i as i32 * 70, 56 + r as i32 * STEP, 68, ROW), Kind::Btn { label: ch.to_string(), right: String::new(), on: false, tone: Tone::Plain, left: false }, Some(Act::Key(ch)));
        }
    }
    let y = 56 + 4 * STEP;
    let kbtn = |ws: &mut Vec<W>, r: Rect, label: &str, act: Act, on: bool, tone: Tone| fixed(ws, r, Kind::Btn { label: label.to_string(), right: String::new(), on, tone, left: false }, Some(act));
    kbtn(ws, Rect::new(50, y, 138, ROW), "CANCEL", Act::KeyCancel, false, Tone::Quiet);
    kbtn(ws, Rect::new(192, y, 138, ROW), "DEL", Act::KeyBack, false, Tone::Plain);
    kbtn(ws, Rect::new(334, y, 208, ROW), "SPACE", Act::KeySpace, false, Tone::Plain);
    kbtn(ws, Rect::new(546, y, 204, ROW), "DONE", Act::KeyDone, true, Tone::Accent);
}

// ------------------------------------------------------------------------------------------------ the envelope graph

/// Where the five points of an envelope sit in its rectangle: the starting level (level 4), the three stages and the
/// release back to level 4. A fast rate is a short stretch, a slow one a long stretch.
pub struct EnvGeo {
    pub x0: f32,
    pub x_min: f32,
    pub x_max: f32,
    pub gap: f32,
    pub top: f32,
    pub bot: f32,
}

impl EnvGeo {
    pub fn new(r: Rect) -> EnvGeo {
        let (x0, x1) = (r.x as f32 + 22.0, r.x as f32 + r.w as f32 - 22.0);
        let gap = 40.0;
        EnvGeo { x0, x_min: 6.0, x_max: ((x1 - x0 - gap) / 4.0).max(10.0), gap, top: r.y as f32 + 18.0, bot: r.y as f32 + r.h as f32 - 20.0 }
    }
    /// The same for a small tile on an operator's row.
    pub fn small(r: Rect) -> EnvGeo {
        let (x0, x1) = (r.x as f32 + 10.0, r.x as f32 + r.w as f32 - 10.0);
        let gap = 14.0;
        EnvGeo { x0, x_min: 4.0, x_max: ((x1 - x0 - gap) / 4.0).max(6.0), gap, top: r.y as f32 + 8.0, bot: r.y as f32 + r.h as f32 - 8.0 }
    }
    fn seg(&self, rate: u8) -> f32 {
        self.x_min + (99.0 - rate.min(99) as f32) / 99.0 * (self.x_max - self.x_min)
    }
    pub fn y_of(&self, level: u8) -> f32 {
        self.bot - level.min(99) as f32 / 99.0 * (self.bot - self.top)
    }
    pub fn level_at(&self, y: f32) -> u8 {
        (((self.bot - y) / (self.bot - self.top)).clamp(0.0, 1.0) * 99.0).round() as u8
    }
    pub fn points(&self, rates: [u8; 4], levels: [u8; 4]) -> [(f32, f32); 5] {
        let p1 = self.x0 + self.seg(rates[0]);
        let p2 = p1 + self.seg(rates[1]);
        let p3 = p2 + self.seg(rates[2]);
        let p4 = p3 + self.gap + self.seg(rates[3]);
        [(self.x0, self.y_of(levels[3])), (p1, self.y_of(levels[0])), (p2, self.y_of(levels[1])), (p3, self.y_of(levels[2])), (p4, self.y_of(levels[3]))]
    }
    /// The rate that puts point `pt` (1 to 4) at screen x, given where the point before it is.
    pub fn rate_at(&self, prev_x: f32, pt: usize, x: f32) -> u8 {
        let from = prev_x + if pt == 4 { self.gap } else { 0.0 };
        let t = ((x - from - self.x_min) / (self.x_max - self.x_min)).clamp(0.0, 1.0);
        (99.0 - t * 99.0).round() as u8
    }
}

/// The envelope's values from a voice.
pub fn env_values(v: &Dx7Voice, peg: bool, op: usize) -> ([u8; 4], [u8; 4]) {
    let mut r = [0u8; 4];
    let mut l = [0u8; 4];
    for i in 0..4u8 {
        let (fr, fl) = if peg { (Field::G(GlobF::PegRate(i)), Field::G(GlobF::PegLevel(i))) } else { (Field::Op(op as u8, OpF::Rate(i)), Field::Op(op as u8, OpF::Level(i))) };
        r[i as usize] = v.get(fr);
        l[i as usize] = v.get(fl);
    }
    (r, l)
}

/// Which handle a touch at (x, y) takes: 0 to 4 (0 is the starting level), the nearest within reach.
pub fn env_handle_at(r: Rect, rates: [u8; 4], levels: [u8; 4], x: f32, y: f32) -> Option<usize> {
    let pts = EnvGeo::new(r).points(rates, levels);
    let mut best: Option<(usize, f32)> = None;
    for (i, p) in pts.iter().enumerate() {
        let d = ((p.0 - x).powi(2) + (p.1 - y).powi(2)).sqrt();
        if d <= 40.0 && best.map_or(true, |b| d < b.1) {
            best = Some((i, d));
        }
    }
    best.map(|b| b.0)
}

// ------------------------------------------------------------------------------------------------ painting

fn tile(c: &mut Canvas, r: Rect, rgb: u32) {
    ui_kit::tile(c, r.x, r.y, r.w, r.h, 8.0, rgb);
}

/// Text on a tile: centred (`align` 0), left (-1) or right (1), vertically centred.
fn label(c: &mut Canvas, r: Rect, s: &str, face: Face, rgb: u32, align: i8) {
    let max = r.w - 16;
    let s = ui_kit::clip(s, face, 1.0, max);
    let x = match align {
        0 => r.x + r.w / 2,
        a if a > 0 => r.x + r.w - 10,
        _ => r.x + 10,
    };
    draw_text(c, &s, x, r.y + r.h / 2 + 5, face, rgb, align, 1.0);
}

fn arrow(c: &mut Canvas, x0: f32, y0: f32, x1: f32, y1: f32, t: f32, rgb: u32, head: f32) {
    c.line(x0, y0, x1, y1, t, rgb);
    let (dx, dy) = (x1 - x0, y1 - y0);
    let l = (dx * dx + dy * dy).sqrt().max(1.0);
    let (ux, uy) = (dx / l, dy / l);
    for s in [-1.0f32, 1.0] {
        c.line(x1, y1, x1 - ux * head - uy * head * 0.55 * s, y1 - uy * head + ux * head * 0.55 * s, t, rgb);
    }
}

/// The wires of an algorithm, and its feedback loop, between operator centres.
fn draw_wires(c: &mut Canvas, alg: usize, cs: &[(f32, f32); 6], half: f32, t: f32, head: f32, on: &[bool; 6], loud: bool) {
    let a = &algo::all()[alg];
    for op in 0..6 {
        for tg in a.targets(op) {
            let live = on[op] && on[tg];
            let (x0, y0, x1, y1) = (cs[op].0, cs[op].1 + half, cs[tg].0, cs[tg].1 - half - 1.0);
            arrow(c, x0, y0, x1, y1, t, if live { DIM } else { LINE }, head);
        }
        if a.is_carrier(op) {
            c.line(cs[op].0, cs[op].1 + half, cs[op].0, cs[op].1 + half + head * 1.6, t, if on[op] { DIM } else { LINE });
        }
    }
    let (f, to) = (a.fb_from, a.fb_to);
    let rgb = if on[f] && on[to] { DIM } else { LINE };
    if f == to {
        c.ring(cs[f].0 + half, cs[f].1 - half, half * 0.45, t, rgb);
        if loud {
            draw_text(c, &format!("FB {}", f + 1), (cs[f].0 + half * 2.0) as i32 + 6, (cs[f].1 - half) as i32 - 6, Face::M14, DIM, -1, 1.0);
        }
    } else {
        let side = cs[f].0.max(cs[to].0) + half + half * 0.7;
        c.line(cs[f].0 + half, cs[f].1, side, cs[f].1, t, rgb);
        c.line(side, cs[f].1, side, cs[to].1, t, rgb);
        arrow(c, side, cs[to].1, cs[to].0 + half, cs[to].1, t, rgb, head);
        if loud {
            draw_text(c, &format!("FB {}", f + 1), side as i32 + 6, ((cs[f].1 + cs[to].1) / 2.0) as i32 + 5, Face::M14, DIM, -1, 1.0);
        }
    }
}

fn button(c: &mut Canvas, r: Rect, lab: &str, right: &str, on: bool, tone: Tone, left: bool) {
    let hot = on || tone == Tone::Accent;
    tile(c, r, if hot { accent() } else { TILE });
    let ink = if hot { WHITE } else if tone == Tone::Quiet { DIM } else { INK };
    label(c, r, lab, Face::M14, ink, if left { -1 } else { 0 });
    if !right.is_empty() {
        label(c, r, right, Face::M14, if hot { WHITE } else { DIM }, 1);
    }
}

fn draw_node(c: &mut Canvas, r: Rect, op: usize, on: bool, level: f32, carrier: bool, selected: bool) {
    tile(c, r, if !on { LINE } else if carrier { accent() } else { TILE });
    if selected {
        c.rrect_line(r.x, r.y, r.w, r.h, 8.0, 2.0, INK);
    }
    draw_text(c, &format!("{}", op + 1), r.x + r.w / 2, r.y + 31, Face::C24, if !on { DIM } else if carrier { WHITE } else { INK }, 0, 0.0);
    // the operator's own output level, as a short bar along the bottom
    let bw = ((r.w - 20) as f32 * level.clamp(0.0, 1.0)) as i32;
    c.rect(r.x + 10, r.y + r.h - 7, bw, 2, if carrier { WHITE } else { DIM });
}

fn draw_thumb(c: &mut Canvas, r: Rect, alg: usize, on: bool) {
    tile(c, r, if on { fill() } else { TILE });
    if on {
        c.rrect_line(r.x, r.y, r.w, r.h, 8.0, 2.0, accent());
    }
    let region = Rect::new(r.x + 22, r.y + 6, r.w - 28, r.h - 12);
    let node = 11;
    let cs = node_centres(alg, region, node);
    draw_wires(c, alg, &cs, node as f32 / 2.0, 1.0, 3.0, &[true; 6], false);
    let a = &algo::all()[alg];
    for op in 0..6 {
        c.rrect(cs[op].0 as i32 - node / 2, cs[op].1 as i32 - node / 2, node, node, 2.0, if a.is_carrier(op) { accent() } else { DIM });
    }
    draw_text(c, &format!("{}", alg + 1), r.x + 5, r.y + 19, Face::M14, if on { WHITE } else { INK }, -1, 0.0);
}

fn draw_env(c: &mut Canvas, r: Rect, rates: [u8; 4], levels: [u8; 4], peg: bool, held: Option<usize>, name: &str) {
    tile(c, r, TILE);
    let g = EnvGeo::new(r);
    let right = r.x as f32 + r.w as f32 - 12.0;
    c.rect(g.x0 as i32 - 10, g.bot as i32, (right - g.x0) as i32 + 10, 1, LINE);
    c.rect(g.x0 as i32 - 10, g.top as i32, (right - g.x0) as i32 + 10, 1, LINE);
    if peg {
        c.rect(g.x0 as i32 - 10, g.y_of(50) as i32, (right - g.x0) as i32 + 10, 1, LINE);
    }
    let pts = g.points(rates, levels);
    // the area under the curve: flat, translucent
    for i in 0..4 {
        let (a, b) = (pts[i], pts[i + 1]);
        let n = ((b.0 - a.0).abs() as i32).max(1);
        for k in 0..n {
            let t = k as f32 / n as f32;
            let (x, y) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            c.rect_a(x as i32, y as i32, 1, (g.bot - y).max(0.0) as i32, accent(), 0.28);
        }
    }
    for i in 0..4 {
        // the sustain stretch is drawn lighter, as it lasts as long as the key is held
        let rgb = if i == 3 { mix(TILE, accent(), 0.6) } else { accent() };
        c.line(pts[i].0, pts[i].1, pts[i + 1].0, pts[i + 1].1, 2.2, rgb);
    }
    c.rect(pts[3].0 as i32, g.top as i32, 1, (g.bot - g.top) as i32, LINE);
    // the key-up marker sits under the line and the graph's name in the corner, so neither meets a handle's number
    draw_text(c, "KEY", pts[3].0 as i32 + 14, g.bot as i32 + 15, Face::M14, DIM, -1, 1.0);
    draw_text(c, name, r.x + r.w - 12, r.y + r.h - 5, Face::M14, DIM, 1, 1.5);
    for (i, p) in pts.iter().enumerate() {
        let hot = held == Some(i);
        c.circle(p.0, p.1, 9.0, if hot { WHITE } else { INK });
        c.circle(p.0, p.1, 5.0, accent());
        if i > 0 && i < 4 {
            // above the handle, or below it when it sits at the top of the graph
            let ly = if p.1 - 16.0 < r.y as f32 + 16.0 { p.1 + 27.0 } else { p.1 - 16.0 };
            draw_text(c, &format!("{i}"), p.0 as i32, ly as i32, Face::M14, INK, 0, 0.0);
        }
    }
}

fn draw_mini_eg(c: &mut Canvas, r: Rect, rates: [u8; 4], levels: [u8; 4], carrier: bool, selected: bool, on: bool) {
    tile(c, r, TILE);
    if selected {
        c.rrect_line(r.x, r.y, r.w, r.h, 8.0, 2.0, INK);
    }
    let pts = EnvGeo::small(r).points(rates, levels);
    let rgb = if !on { LINE } else if carrier { accent() } else { DIM };
    ui_kit::trace(c, &pts, 1.8, rgb);
}

fn draw_wave(c: &mut Canvas, r: Rect, wave: u8) {
    tile(c, r, TILE);
    let (x0, x1, mid, amp) = (r.x as f32 + 14.0, (r.x + r.w) as f32 - 14.0, r.y as f32 + r.h as f32 / 2.0, r.h as f32 / 2.0 - 12.0);
    let n = 80;
    let mut last: Option<(f32, f32)> = None;
    for i in 0..=n {
        let t = i as f32 / n as f32 * 2.0;
        let ph = t.fract();
        let y = match wave {
            0 => 1.0 - 4.0 * (ph - 0.5).abs(),
            1 => 1.0 - 2.0 * ph,
            2 => 2.0 * ph - 1.0,
            3 => if ph < 0.5 { 1.0 } else { -1.0 },
            4 => (ph * std::f32::consts::TAU).sin(),
            _ => [0.6, -0.3, 0.9, -0.8, 0.1, -0.5, 0.4, -0.9][((t * 4.0) as usize) % 8],
        };
        let p = (x0 + (x1 - x0) * i as f32 / n as f32, mid - y * amp);
        if let Some(q) = last {
            c.line(q.0, q.1, p.0, p.1, 2.0, accent());
        }
        last = Some(p);
    }
}

/// The six operators' output levels (from the voice, dim while switched off) beside the real output waveform.
fn draw_scope(c: &mut Canvas, r: Rect, m: &Model) {
    tile(c, r, TILE);
    let a = &algo::all()[m.v.algorithm()];
    for op in 0..6usize {
        let lv = m.v.get(Field::Op(op as u8, OpF::Out)) as f32 / 99.0;
        let x = r.x + 12 + op as i32 * 18;
        let h = ((r.h - 12) as f32 * lv) as i32;
        c.rect(x, r.y + 6, 10, r.h - 12, LINE);
        c.rect(x, r.y + r.h - 6 - h, 10, h, if !m.op_on[op] { DIM } else if a.is_carrier(op) { accent() } else { INK });
    }
    let (x0, x1) = (r.x + 132, r.x + r.w - 112);
    c.rect(x0, r.y + r.h / 2, x1 - x0, 1, LINE);
    let n = m.wave.len();
    let mid = r.y as f32 + r.h as f32 / 2.0;
    let mut last: Option<(f32, f32)> = None;
    for (i, v) in m.wave.iter().enumerate() {
        let p = (x0 as f32 + (x1 - x0) as f32 * i as f32 / n.max(2).saturating_sub(1).max(1) as f32, mid - v.clamp(-1.0, 1.0) * (r.h as f32 / 2.0 - 5.0));
        if let Some(q) = last {
            c.line(q.0, q.1, p.0, p.1, 1.5, accent());
        }
        last = Some(p);
    }
    draw_text(c, &format!("{} VOICES", m.sounding), r.x + r.w - 10, r.y + r.h / 2 + 5, Face::M14, DIM, 1, 1.0);
}

/// Draws the 800 x 432 window of the picture at `view_x`: the canvas widgets shifted left by `view_x`, the fixed ones
/// where they are. `held` is the envelope handle being dragged, if any.
pub fn paint(c: &mut Canvas, m: &Model, s: &State, ws: &[W], held: Option<usize>, view_x: i32) {
    c.fill(BG);
    for w in ws {
        let r = if w.fixed { w.r } else { Rect::new(w.r.x - view_x, w.r.y, w.r.w, w.r.h) };
        if r.x >= W || r.x + r.w <= 0 {
            continue;
        }
        match &w.kind {
            Kind::Btn { label, right, on, tone, left } => button(c, r, label, right, *on, *tone, *left),
            Kind::Slider { label: lab, value, frac, .. } => {
                tile(c, r, TILE);
                let fw = ((r.w as f32 * frac.clamp(0.0, 1.0)) as i32).max(if *frac > 0.0 { 10 } else { 0 });
                if fw > 0 {
                    ui_kit::tile(c, r.x, r.y, fw.min(r.w), r.h, 8.0, fill());
                    c.rect(r.x + 3, r.y + r.h - 3, (fw.min(r.w) - 6).max(0), 3, accent());
                }
                let vw = ui_kit::width(value, Face::S14, 1.0);
                label_in(c, r, lab, value, vw);
            }
            Kind::Env { peg } => {
                let (rt, lv) = env_values(m.v, *peg, s.op());
                let name = if *peg { "PITCH EG".to_string() } else { format!("EG OP{}", s.op() + 1) };
                draw_env(c, r, rt, lv, *peg, held, &name);
            }
            Kind::Diagram { alg } => {
                let cs = node_centres(*alg, r, NODE);
                draw_wires(c, *alg, &cs, NODE as f32 / 2.0, 2.0, 8.0, &m.op_on, true);
            }
            Kind::Node { op, on, level } => draw_node(c, r, *op, *on, *level, carrier(m, *op), s.sel == *op),
            Kind::Thumb { alg, on } => draw_thumb(c, r, *alg, *on),
            Kind::Text { s: t, tone, big } => {
                let rgb = match tone {
                    Tone::Plain => INK,
                    Tone::Accent => accent(),
                    Tone::Quiet => DIM,
                };
                if *big {
                    let centre = r.w < 120 || (*tone == Tone::Plain && r.w < 130);
                    draw_text(c, t, if centre { r.x + r.w / 2 } else { r.x }, r.y + r.h / 2 + 8, Face::C24, rgb, if centre { 0 } else { -1 }, 1.0);
                } else {
                    // lines at most `per` characters wide, cut at word breaks
                    let per = (r.w / 9).max(1) as usize;
                    let mut line = String::new();
                    let mut y = r.y + 14;
                    for word in t.split_whitespace() {
                        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > per {
                            draw_text(c, &line, r.x, y, Face::M14, rgb, -1, 1.0);
                            y += 18;
                            line.clear();
                        }
                        if !line.is_empty() {
                            line.push(' ');
                        }
                        line.push_str(word);
                    }
                    draw_text(c, &line, r.x, y, Face::M14, rgb, -1, 1.0);
                }
            }
            Kind::Wave { wave } => draw_wave(c, r, *wave),
            Kind::Meter { v, voices } => {
                tile(c, r, TILE);
                let w = ((r.w - 20) as f32 * v.clamp(0.0, 1.0).sqrt()) as i32;
                c.rect(r.x + 10, r.y + r.h - 10, r.w - 20, 1, LINE);
                if w > 0 {
                    c.rect(r.x + 10, r.y + r.h - 11, w, 3, accent());
                }
                draw_text(c, "LEVEL", r.x + 10, r.y + 22, Face::M14, DIM, -1, 1.5);
                draw_text(c, &format!("{voices} VOICES"), r.x + r.w - 10, r.y + 22, Face::M14, INK, 1, 1.0);
            }
            Kind::Toast { s: t } => {
                ui_kit::tile(c, r.x, r.y, r.w, r.h, 10.0, 0x2A2A2A);
                draw_text(c, &ui_kit::clip(&t.to_uppercase(), Face::M14, 1.0, r.w - 20), r.x + r.w / 2, r.y + r.h / 2 + 5, Face::M14, INK, 0, 1.0);
            }
            Kind::Chip { op, carrier: car, selected } => {
                tile(c, r, if *car { accent() } else { TILE });
                if *selected {
                    c.rrect_line(r.x, r.y, r.w, r.h, 8.0, 2.0, INK);
                }
                label(c, r, &format!("OP{}", op + 1), Face::S14, if *car { WHITE } else { INK }, 0);
            }
            Kind::MiniEg { op, carrier: car, selected } => {
                let (rt, lv) = env_values(m.v, false, *op);
                draw_mini_eg(c, r, rt, lv, *car, *selected, m.op_on[*op]);
            }
            Kind::Scope => draw_scope(c, Rect::new(r.x, r.y, r.w, r.h), m),
        }
    }
}

/// A slider's label on the left and its value on the right, the value never covering the label.
fn label_in(c: &mut Canvas, r: Rect, lab: &str, value: &str, vw: i32) {
    let room = (r.w - 20 - vw - 8).max(0);
    let l = ui_kit::clip(lab, Face::M14, 1.0, room);
    draw_text(c, &l, r.x + 10, r.y + r.h / 2 + 5, Face::M14, INK, -1, 1.0);
    draw_text(c, value, r.x + r.w - 10, r.y + r.h / 2 + 5, Face::S14, WHITE, 1, 1.0);
}
