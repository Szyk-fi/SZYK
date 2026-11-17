//! Dexed's picture and its touch map, in one place so they cannot drift apart.
//!
//! `build` turns what the app knows (`Model`) and where the player is (`State`) into a list of widgets: a rectangle,
//! what it looks like and what a touch on it does. `paint` draws that list into an RGBA canvas (720 x 432) and the
//! app hit-tests the same list, so a button is where it is drawn. Every touch target is at least 48 px each way and no
//! text is smaller than the 8 x 16 font. Lights are soft: nothing here has a hard glow edge.

use super::algo;
use super::voice::*;
use crate::apps::pedalboard::canvas::{mix, Canvas, Fnt};

pub const W: i32 = 720;
pub const H: i32 = 432;
const HEAD_H: i32 = 48;
const TAB_Y: i32 = 48;
const TOP: i32 = 100;
const ROW: i32 = 48;
const STEP: i32 = 52;
const MARGIN: i32 = 12;

pub const BG: u32 = 0x050B0C;
pub const PANEL: u32 = 0x0F1D1F;
pub const PANEL_HI: u32 = 0x18292C;
pub const EDGE: u32 = 0x2A4A4C;
pub const INK: u32 = 0xE8F2EA;
pub const DIM: u32 = 0x8FAA9F;
pub const AMBER: u32 = 0xFFB347;
pub const CYAN: u32 = 0x62E6E0;
pub const ROSE: u32 = 0xFF7A6A;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Page {
    Sound,
    Algo,
    Level,
    Pitch,
    Scale,
    Env,
    Lfo,
    Peg,
    Bank,
}

impl Page {
    pub const ALL: [Page; 9] = [Page::Sound, Page::Algo, Page::Level, Page::Pitch, Page::Scale, Page::Env, Page::Lfo, Page::Peg, Page::Bank];
    pub fn label(self) -> &'static str {
        match self {
            Page::Sound => "SOUND",
            Page::Algo => "ALGO",
            Page::Level => "LEVEL",
            Page::Pitch => "PITCH",
            Page::Scale => "SCALE",
            Page::Env => "ENV",
            Page::Lfo => "LFO",
            Page::Peg => "PEG",
            Page::Bank => "BANK",
        }
    }
    /// The four pages that belong to one operator (with the operator rail on the left).
    pub fn is_op(self) -> bool {
        matches!(self, Page::Level | Page::Pitch | Page::Scale | Page::Env)
    }
}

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
    Tab(Page),
    /// Pick an operator (and open its LEVEL page from anywhere that is not an operator page).
    Op(usize),
    OpOn(usize),
    Toggle(Field),
    AlgStep(i32),
    AlgGrid,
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
    Cool,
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
    Meter { v: f32 },
    Toast { s: String },
}

#[derive(Clone, PartialEq, Debug)]
pub struct W {
    pub r: Rect,
    pub kind: Kind,
    pub act: Option<Act>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kb {
    Search,
    Name,
}

/// Where the player is. Touch state (an envelope being dragged) lives in the app.
#[derive(Clone, Debug)]
pub struct State {
    pub page: Page,
    pub op: usize,
    pub grid: bool,
    pub bank_top: usize,
    pub voice_top: usize,
    pub browse_bank: usize,
    pub search: String,
    pub fav_only: bool,
    pub kb: Option<Kb>,
    pub name_buf: String,
}

impl Default for State {
    fn default() -> Self {
        State { page: Page::Sound, op: 0, grid: false, bank_top: 0, voice_top: 0, browse_bank: 0, search: String::new(), fav_only: false, kb: None, name_buf: String::new() }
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
    /// name, voices, is the user's own bank
    pub banks: Vec<(String, usize, bool)>,
    pub loaded: Option<(usize, usize)>,
    /// the browse bank's voices that pass the filter: (index in the bank, name, favourite)
    pub list: Vec<(usize, String, bool)>,
    pub heard: bool,
    pub status: &'a str,
}

// ------------------------------------------------------------------------------------------------ the widgets

fn btn(ws: &mut Vec<W>, r: Rect, label: &str, act: Act, on: bool, tone: Tone) {
    ws.push(W { r, kind: Kind::Btn { label: label.to_string(), right: String::new(), on, tone, left: false }, act: Some(act) });
}

fn slider(ws: &mut Vec<W>, r: Rect, m: &Model, f: Field, label: Option<&str>) {
    let max = f.max().max(1) as f32;
    ws.push(W { r, kind: Kind::Slider { tgt: Tgt::F(f), label: label.unwrap_or(f.label()).to_string(), value: m.v.show(f), frac: m.v.get(f) as f32 / max }, act: None });
}

fn macro_slider(ws: &mut Vec<W>, r: Rect, m: &Model, i: usize) {
    let x = m.macros[i];
    ws.push(W { r, kind: Kind::Slider { tgt: Tgt::Macro(i), label: MACRO_NAMES[i].to_uppercase(), value: format!("{:+.0}%", (x - 0.5) * 200.0), frac: x }, act: None });
}

fn text(ws: &mut Vec<W>, r: Rect, s: &str, tone: Tone, big: bool) {
    ws.push(W { r, kind: Kind::Text { s: s.to_string(), tone, big }, act: None });
}

/// The main diagram's region on the ALGO page, and where each operator's node sits in it.
pub const DIAGRAM: Rect = Rect::new(MARGIN, TOP, 460, 324);
pub const NODE: i32 = 48;

pub fn node_centres(alg: usize, region: Rect, node: i32) -> [(f32, f32); 6] {
    let l = algo::layout(alg);
    let sx = if node >= 40 { 76.0 } else { (region.w as f32 - node as f32 - 4.0) / (l.cols - 1.0).max(1.0) }.min(if node >= 40 { 76.0 } else { node as f32 * 1.7 });
    let pad = node as f32 / 2.0 + if node >= 40 { 18.0 } else { 6.0 };
    let sy = if l.rows > 1 { ((region.h as f32 - 2.0 * pad) / (l.rows as f32 - 1.0)).min(if node >= 40 { 92.0 } else { node as f32 * 1.7 }) } else { 0.0 };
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
        build_keyboard(&mut ws, m, s, kb);
        if !m.status.is_empty() {
            ws.push(W { r: Rect::new(60, 396, 600, 32), kind: Kind::Toast { s: m.status.to_string() }, act: None });
        }
        return ws;
    }
    // the header: previous, the voice (opens the bank), next, A/B, store, hear
    btn(&mut ws, Rect::new(4, 0, 52, HEAD_H), "<", Act::Prev, false, Tone::Plain);
    let mut name = format!("{} {}{}", m.position, m.v.name(), if m.dirty { "*" } else { "" });
    name.truncate(20);
    ws.push(W { r: Rect::new(60, 0, 272, HEAD_H), kind: Kind::Btn { label: name, right: String::new(), on: s.page == Page::Bank, tone: Tone::Plain, left: true }, act: Some(Act::Tab(Page::Bank)) });
    btn(&mut ws, Rect::new(336, 0, 52, HEAD_H), ">", Act::Next, false, Tone::Plain);
    ws.push(W { r: Rect::new(394, 0, 100, HEAD_H), kind: Kind::Btn { label: if m.compare { "B ORIG".into() } else { "A EDIT".into() }, right: String::new(), on: m.compare, tone: Tone::Cool, left: false }, act: Some(Act::Compare) });
    btn(&mut ws, Rect::new(500, 0, 100, HEAD_H), "STORE", Act::Store, false, Tone::Plain);
    btn(&mut ws, Rect::new(606, 0, 110, HEAD_H), "HEAR", Act::Hear, !m.heard, Tone::Accent);
    // the tabs
    for (i, p) in Page::ALL.iter().enumerate() {
        btn(&mut ws, Rect::new(i as i32 * 80, TAB_Y, 80, 48), p.label(), Act::Tab(*p), s.page == *p, Tone::Plain);
    }
    match s.page {
        Page::Sound => build_sound(&mut ws, m, s),
        Page::Algo => build_algo(&mut ws, m, s),
        Page::Level | Page::Pitch | Page::Scale | Page::Env => build_op(&mut ws, m, s),
        Page::Lfo => build_lfo(&mut ws, m),
        Page::Peg => build_peg(&mut ws, m),
        Page::Bank => build_bank(&mut ws, m, s),
    }
    if !m.status.is_empty() {
        ws.push(W { r: Rect::new(60, 396, 600, 32), kind: Kind::Toast { s: m.status.to_string() }, act: None });
    }
    ws
}

fn build_sound(ws: &mut Vec<W>, m: &Model, _s: &State) {
    let alg = m.v.algorithm();
    ws.push(W { r: Rect::new(MARGIN, TOP, 296, 172), kind: Kind::Thumb { alg, on: true }, act: Some(Act::Tab(Page::Algo)) });
    for op in 0..6 {
        ws.push(W { r: Rect::new(MARGIN + op as i32 * 50, TOP + 180, 48, 48), kind: Kind::Node { op, on: m.op_on[op], level: m.v.get(Field::Op(op as u8, OpF::Out)) as f32 / 99.0 }, act: Some(Act::OpOn(op)) });
    }
    let a = &algo::all()[alg];
    text(ws, Rect::new(MARGIN, TOP + 236, 296, 20), &format!("ALGORITHM {} - {} HEARD", alg + 1, a.n_carriers()), Tone::Plain, false);
    text(ws, Rect::new(MARGIN, TOP + 260, 296, 20), &format!("FEEDBACK {} - {} VOICES", m.v.get(Field::G(GlobF::Feedback)), m.sounding), Tone::Quiet, false);
    for i in 0..N_MACROS {
        macro_slider(ws, Rect::new(324, TOP + i as i32 * STEP, 384, ROW), m, i);
    }
    ws.push(W { r: Rect::new(324, TOP + 5 * STEP + 4, 384, 16), kind: Kind::Meter { v: m.peak }, act: None });
    if !m.heard {
        text(ws, Rect::new(MARGIN, TOP + 290, 296, 36), "TAP HEAR, OR PLAY A PAD", Tone::Accent, false);
    }
}

fn build_algo(ws: &mut Vec<W>, m: &Model, s: &State) {
    let alg = m.v.algorithm();
    if s.grid {
        for i in 0..32 {
            let (cx, cy) = (i % 8, i / 8);
            ws.push(W { r: Rect::new(MARGIN + cx as i32 * 87, TOP + cy as i32 * 80, 85, 78), kind: Kind::Thumb { alg: i, on: i == alg }, act: Some(Act::AlgPick(i)) });
        }
        return;
    }
    ws.push(W { r: DIAGRAM, kind: Kind::Diagram { alg }, act: None });
    let c = node_centres(alg, DIAGRAM, NODE);
    for op in 0..6 {
        ws.push(W { r: Rect::new(c[op].0 as i32 - NODE / 2, c[op].1 as i32 - NODE / 2, NODE, NODE), kind: Kind::Node { op, on: m.op_on[op], level: m.v.get(Field::Op(op as u8, OpF::Out)) as f32 / 99.0 }, act: Some(Act::Op(op)) });
    }
    let x = 484;
    btn(ws, Rect::new(x, TOP, 64, ROW), "<", Act::AlgStep(-1), false, Tone::Plain);
    text(ws, Rect::new(x + 64, TOP, 96, ROW), &format!("ALG {:02}", alg + 1), Tone::Accent, true);
    btn(ws, Rect::new(x + 160, TOP, 64, ROW), ">", Act::AlgStep(1), false, Tone::Plain);
    btn(ws, Rect::new(x, TOP + STEP, 224, ROW), "ALL 32", Act::AlgGrid, false, Tone::Cool);
    slider(ws, Rect::new(x, TOP + 2 * STEP, 224, ROW), m, Field::G(GlobF::Feedback), None);
    btn(ws, Rect::new(x, TOP + 3 * STEP, 224, ROW), &format!("KEY SYNC {}", m.v.show(Field::G(GlobF::OscSync))), Act::Toggle(Field::G(GlobF::OscSync)), m.v.get(Field::G(GlobF::OscSync)) == 1, Tone::Plain);
    slider(ws, Rect::new(x, TOP + 4 * STEP, 224, ROW), m, Field::G(GlobF::Transpose), None);
    text(ws, Rect::new(x, TOP + 5 * STEP + 6, 224, 40), "TAP AN OPERATOR TO EDIT IT", Tone::Quiet, false);
}

const RAIL_W: i32 = 104;
const OPX: i32 = MARGIN + RAIL_W + 8;
const OPW: i32 = W - OPX - MARGIN;

fn build_op(ws: &mut Vec<W>, m: &Model, s: &State) {
    for op in 0..6 {
        let y = TOP + op as i32 * STEP;
        btn(ws, Rect::new(MARGIN, y, 56, ROW), &format!("OP{}", op + 1), Act::Op(op), s.op == op, if algo::all()[m.v.algorithm()].is_carrier(op) { Tone::Accent } else { Tone::Cool });
        btn(ws, Rect::new(MARGIN + 58, y, 48, ROW), if m.op_on[op] { "ON" } else { "OFF" }, Act::OpOn(op), m.op_on[op], Tone::Plain);
    }
    let o = s.op as u8;
    let row = |i: i32| Rect::new(OPX, TOP + i * STEP, OPW, ROW);
    match s.page {
        Page::Level => {
            for (i, f) in [OpF::Out, OpF::Velocity, OpF::AmpMod, OpF::RateScale].iter().enumerate() {
                slider(ws, row(i as i32), m, Field::Op(o, *f), None);
            }
            text(ws, Rect::new(OPX, TOP + 4 * STEP + 8, OPW, 40), "OUT LEVEL IS HOW LOUD THE OPERATOR IS, OR HOW HARD IT BENDS THE ONE IT FEEDS", Tone::Quiet, false);
        }
        Page::Pitch => {
            let f = Field::Op(o, OpF::Mode);
            btn(ws, row(0), &format!("MODE  {}", m.v.show(f)), Act::Toggle(f), m.v.get(f) == 1, Tone::Plain);
            slider(ws, row(1), m, Field::Op(o, OpF::Coarse), None);
            slider(ws, row(2), m, Field::Op(o, OpF::Fine), Some("FINE"));
            slider(ws, row(3), m, Field::Op(o, OpF::Detune), None);
            text(ws, Rect::new(OPX, TOP + 4 * STEP + 8, OPW, 24), &format!("SOUNDS AT {}", m.v.freq_text(s.op)), Tone::Accent, false);
        }
        Page::Scale => {
            for (i, f) in [OpF::Break, OpF::LDepth, OpF::RDepth, OpF::LCurve, OpF::RCurve].iter().enumerate() {
                slider(ws, row(i as i32), m, Field::Op(o, *f), None);
            }
        }
        _ => {
            let r = Rect::new(OPX, TOP, OPW, 172);
            ws.push(W { r, kind: Kind::Env { peg: false }, act: None });
            env_sliders(ws, m, OPX, OPW, false, o);
        }
    }
}

fn env_sliders(ws: &mut Vec<W>, m: &Model, x: i32, w: i32, peg: bool, op: u8) {
    let cw = (w - 3 * 4) / 4;
    for i in 0..8usize {
        let (col, rowi) = (i % 4, i / 4);
        let f = match (peg, rowi) {
            (false, 0) => Field::Op(op, OpF::Rate(col as u8)),
            (false, _) => Field::Op(op, OpF::Level(col as u8)),
            (true, 0) => Field::G(GlobF::PegRate(col as u8)),
            (true, _) => Field::G(GlobF::PegLevel(col as u8)),
        };
        let label = format!("{}{}", if rowi == 0 { "R" } else { "L" }, col + 1);
        slider(ws, Rect::new(x + col as i32 * (cw + 4), TOP + 176 + rowi as i32 * STEP, cw, ROW), m, f, Some(&label));
    }
}

fn build_lfo(ws: &mut Vec<W>, m: &Model) {
    let (c1, c2) = (MARGIN, MARGIN + 350);
    let w = 346;
    let g = |f: GlobF| Field::G(f);
    slider(ws, Rect::new(c1, TOP, w, ROW), m, g(GlobF::LfoSpeed), None);
    slider(ws, Rect::new(c1, TOP + STEP, w, ROW), m, g(GlobF::LfoDelay), None);
    slider(ws, Rect::new(c1, TOP + 2 * STEP, w, ROW), m, g(GlobF::LfoPitch), None);
    slider(ws, Rect::new(c1, TOP + 3 * STEP, w, ROW), m, g(GlobF::LfoAmp), None);
    slider(ws, Rect::new(c2, TOP, w, ROW), m, g(GlobF::LfoWave), None);
    slider(ws, Rect::new(c2, TOP + STEP, w, ROW), m, g(GlobF::PitchSens), None);
    let ks = g(GlobF::LfoSync);
    btn(ws, Rect::new(c2, TOP + 2 * STEP, w, ROW), &format!("LFO KEY SYNC  {}", m.v.show(ks)), Act::Toggle(ks), m.v.get(ks) == 1, Tone::Plain);
    ws.push(W { r: Rect::new(c2, TOP + 3 * STEP, w, ROW), kind: Kind::Wave { wave: m.v.get(g(GlobF::LfoWave)) }, act: None });
    text(ws, Rect::new(c1, TOP + 4 * STEP + 8, 696, 24), "PITCH DEPTH NEEDS A PITCH SENS ABOVE 0. THE MOD WHEEL ADDS TO BOTH DEPTHS", Tone::Quiet, false);
}

fn build_peg(ws: &mut Vec<W>, m: &Model) {
    ws.push(W { r: Rect::new(MARGIN, TOP, 696, 172), kind: Kind::Env { peg: true }, act: None });
    env_sliders(ws, m, MARGIN, 696, true, 0);
}

fn build_bank(ws: &mut Vec<W>, m: &Model, s: &State) {
    // banks
    let rows = 5;
    for i in 0..rows {
        let bi = s.bank_top + i;
        let Some((name, n, user)) = m.banks.get(bi) else { break };
        let mut label = name.clone();
        label.truncate(21);
        ws.push(W {
            r: Rect::new(MARGIN, TOP + i as i32 * STEP, 196, ROW),
            kind: Kind::Btn { label, right: String::new(), on: s.browse_bank == bi, tone: if *user { Tone::Accent } else { Tone::Plain }, left: true },
            act: Some(Act::Bank(bi)),
        });
        let _ = n;
    }
    btn(ws, Rect::new(MARGIN, TOP + 5 * STEP, 96, ROW), "^", Act::BankScroll(-1), false, Tone::Plain);
    btn(ws, Rect::new(MARGIN + 100, TOP + 5 * STEP, 96, ROW), "v", Act::BankScroll(1), false, Tone::Plain);
    // voices of the browse bank
    let x = 216;
    let w = 296;
    btn(ws, Rect::new(x, TOP, w - 100, ROW), &if s.search.is_empty() { "SEARCH".to_string() } else { format!("\"{}\"", s.search) }, Act::Search, !s.search.is_empty(), Tone::Cool);
    btn(ws, Rect::new(x + w - 96, TOP, 96, ROW), "FAVS", Act::FavOnly, s.fav_only, Tone::Accent);
    for i in 0..5 {
        let Some((idx, name, fav)) = m.list.get(s.voice_top + i) else { break };
        let here = m.loaded == Some((s.browse_bank, *idx));
        let y = TOP + STEP + i as i32 * STEP;
        ws.push(W { r: Rect::new(x, y, w - 52, ROW), kind: Kind::Btn { label: format!("{:02} {}", idx + 1, name), right: String::new(), on: here, tone: Tone::Plain, left: true }, act: Some(Act::Voice(*idx)) });
        ws.push(W { r: Rect::new(x + w - 48, y, 48, ROW), kind: Kind::Btn { label: if *fav { "*".into() } else { "+".into() }, right: String::new(), on: *fav, tone: Tone::Accent, left: false }, act: Some(Act::Fav(*idx)) });
    }
    if m.list.is_empty() {
        text(ws, Rect::new(x, TOP + STEP + 8, w, 40), if s.fav_only { "NO FAVOURITES HERE YET" } else { "NOTHING MATCHES" }, Tone::Quiet, false);
    }
    // actions
    let x = 528;
    btn(ws, Rect::new(x, TOP, 90, ROW), "^", Act::VoiceScroll(-1), false, Tone::Plain);
    btn(ws, Rect::new(x + 94, TOP, 90, ROW), "v", Act::VoiceScroll(1), false, Tone::Plain);
    btn(ws, Rect::new(x, TOP + STEP, 90, ROW), "STORE", Act::Store, false, Tone::Accent);
    btn(ws, Rect::new(x + 94, TOP + STEP, 90, ROW), "RECALL", Act::Recall, false, Tone::Plain);
    btn(ws, Rect::new(x, TOP + 2 * STEP, 184, ROW), "EXPORT BANK", Act::ExportBank, false, Tone::Plain);
    btn(ws, Rect::new(x, TOP + 3 * STEP, 184, ROW), "EXPORT VOICE", Act::ExportVoice, false, Tone::Plain);
    btn(ws, Rect::new(x, TOP + 4 * STEP, 90, ROW), "IMPORT", Act::Import, false, Tone::Plain);
    btn(ws, Rect::new(x + 94, TOP + 4 * STEP, 90, ROW), "NAME", Act::Rename, false, Tone::Plain);
    btn(ws, Rect::new(x, TOP + 5 * STEP, 184, ROW), "INIT VOICE", Act::Init, false, Tone::Quiet);
}

const KEYS: [&str; 4] = ["1234567890", "QWERTYUIOP", "ASDFGHJKL-", "ZXCVBNM.'&"];

fn build_keyboard(ws: &mut Vec<W>, m: &Model, s: &State, kb: Kb) {
    let (title, buf) = match kb {
        Kb::Search => ("SEARCH", &s.search),
        Kb::Name => ("NAME", &s.name_buf),
    };
    text(ws, Rect::new(MARGIN, 6, 696, 36), &format!("{title}: {buf}_"), Tone::Accent, true);
    for (r, row) in KEYS.iter().enumerate() {
        for (i, ch) in row.chars().enumerate() {
            ws.push(W { r: Rect::new(10 + i as i32 * 70, 56 + r as i32 * STEP, 68, ROW), kind: Kind::Btn { label: ch.to_string(), right: String::new(), on: false, tone: Tone::Plain, left: false }, act: Some(Act::Key(ch)) });
        }
    }
    let y = 56 + 4 * STEP;
    btn(ws, Rect::new(10, y, 138, ROW), "CANCEL", Act::KeyCancel, false, Tone::Quiet);
    btn(ws, Rect::new(152, y, 138, ROW), "DEL", Act::KeyBack, false, Tone::Plain);
    btn(ws, Rect::new(294, y, 208, ROW), "SPACE", Act::KeySpace, false, Tone::Plain);
    btn(ws, Rect::new(506, y, 204, ROW), "DONE", Act::KeyDone, true, Tone::Accent);
    let _ = m;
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

fn glow(c: &mut Canvas, cx: f32, cy: f32, r: f32, rgb: u32, a: f32) {
    let (x0, x1) = (((cx - r).floor() as i32).max(0), ((cx + r).ceil() as i32).min(c.w - 1));
    let (y0, y1) = (((cy - r).floor() as i32).max(0), ((cy + r).ceil() as i32).min(c.h - 1));
    let inv = 1.0 / (r * r);
    for y in y0..=y1 {
        for x in x0..=x1 {
            let q = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)) * inv;
            if q < 1.0 {
                let k = (1.0 - q) * (1.0 - q) * a;
                c.put(x, y, rgb, k);
            }
        }
    }
}

fn tone_rgb(t: Tone) -> u32 {
    match t {
        Tone::Plain => INK,
        Tone::Accent => AMBER,
        Tone::Cool => CYAN,
        Tone::Quiet => DIM,
    }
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
fn draw_wires(c: &mut Canvas, alg: usize, cs: &[(f32, f32); 6], half: f32, t: f32, head: f32, on: &[bool; 6]) {
    let a = &algo::all()[alg];
    for op in 0..6 {
        for tg in a.targets(op) {
            let live = on[op] && on[tg];
            let rgb = if live { CYAN } else { EDGE };
            let (x0, y0, x1, y1) = (cs[op].0, cs[op].1 + half, cs[tg].0, cs[tg].1 - half - 1.0);
            arrow(c, x0, y0, x1, y1, t, rgb, head);
        }
        if a.is_carrier(op) {
            let rgb = if on[op] { AMBER } else { EDGE };
            c.line(cs[op].0, cs[op].1 + half, cs[op].0, cs[op].1 + half + head * 1.6, t, rgb);
        }
    }
    let (f, to) = (a.fb_from, a.fb_to);
    let rgb = if on[f] && on[to] { ROSE } else { EDGE };
    if f == to {
        c.ring(cs[f].0 + half, cs[f].1 - half, half * 0.45, t, rgb);
    } else {
        let side = cs[f].0.max(cs[to].0) + half + half * 0.7;
        c.line(cs[f].0 + half, cs[f].1, side, cs[f].1, t, rgb);
        c.line(side, cs[f].1, side, cs[to].1, t, rgb);
        arrow(c, side, cs[to].1, cs[to].0 + half, cs[to].1, t, rgb, head);
    }
}

fn button(c: &mut Canvas, r: Rect, label: &str, right: &str, on: bool, tone: Tone, left: bool) {
    let rgb = tone_rgb(tone);
    let fill = if on { mix(PANEL_HI, rgb, 0.22) } else { PANEL };
    if on {
        glow(c, r.x as f32 + r.w as f32 / 2.0, r.y as f32 + r.h as f32 / 2.0, r.w as f32 * 0.7, rgb, 0.10);
    }
    c.rrect(r.x, r.y, r.w, r.h, 8.0, fill);
    c.rrect_line(r.x, r.y, r.w, r.h, 8.0, 1.2, if on { rgb } else { EDGE });
    let ty = r.y + (r.h - Fnt::M.ch()) / 2;
    let ink = if on || tone == Tone::Accent { rgb } else if tone == Tone::Quiet { DIM } else { INK };
    if left {
        c.text(label, r.x + 10, ty, Fnt::M, 1, ink, -1);
    } else {
        c.text(label, r.x + r.w / 2, ty, Fnt::M, 1, ink, 0);
    }
    if !right.is_empty() {
        c.text(right, r.x + r.w - 10, ty, Fnt::M, 1, DIM, 1);
    }
}

fn draw_node(c: &mut Canvas, r: Rect, op: usize, on: bool, level: f32, carrier: bool, selected: bool) {
    let rgb = if carrier { AMBER } else { CYAN };
    let (cx, cy) = r.center();
    if on {
        glow(c, cx, cy, r.w as f32 * 0.9, rgb, 0.10 + 0.22 * level);
    }
    c.rrect(r.x, r.y, r.w, r.h, 10.0, if on { mix(PANEL, rgb, 0.16) } else { PANEL });
    c.rrect_line(r.x, r.y, r.w, r.h, 10.0, if selected { 2.4 } else { 1.4 }, if on { rgb } else { EDGE });
    c.text(&format!("{}", op + 1), r.x + r.w / 2, r.y + 8, Fnt::L, 1, if on { INK } else { DIM }, 0);
    // the operator's own output level, as a short bar along the bottom
    let bw = ((r.w - 16) as f32 * level.clamp(0.0, 1.0)) as i32;
    c.rect(r.x + 8, r.y + r.h - 9, r.w - 16, 3, EDGE);
    c.rect(r.x + 8, r.y + r.h - 9, bw, 3, if on { rgb } else { DIM });
}

fn draw_thumb(c: &mut Canvas, r: Rect, alg: usize, on: bool, number: bool) {
    c.rrect(r.x, r.y, r.w, r.h, 8.0, if on { mix(PANEL_HI, AMBER, 0.14) } else { PANEL });
    c.rrect_line(r.x, r.y, r.w, r.h, 8.0, 1.2, if on { AMBER } else { EDGE });
    let region = if number { Rect::new(r.x + 4, r.y + 20, r.w - 8, r.h - 24) } else { Rect::new(r.x + 8, r.y + 8, r.w - 16, r.h - 16) };
    let node = if number { 11 } else { 20 };
    let cs = node_centres(alg, region, node);
    let all_on = [true; 6];
    draw_wires(c, alg, &cs, node as f32 / 2.0, 1.2, 4.0, &all_on);
    let a = &algo::all()[alg];
    for op in 0..6 {
        let rgb = if a.is_carrier(op) { AMBER } else { CYAN };
        c.rrect(cs[op].0 as i32 - node / 2, cs[op].1 as i32 - node / 2, node, node, 3.0, rgb);
    }
    if number {
        c.text(&format!("{}", alg + 1), r.x + 8, r.y + 4, Fnt::M, 1, if on { AMBER } else { INK }, -1);
    }
}

fn draw_env(c: &mut Canvas, r: Rect, rates: [u8; 4], levels: [u8; 4], peg: bool, held: Option<usize>) {
    c.rrect(r.x, r.y, r.w, r.h, 10.0, PANEL);
    c.rrect_line(r.x, r.y, r.w, r.h, 10.0, 1.2, EDGE);
    let g = EnvGeo::new(r);
    // guides: top, bottom, and the centre for the pitch EG
    c.line(g.x0 - 10.0, g.bot, r.x as f32 + r.w as f32 - 12.0, g.bot, 1.0, EDGE);
    c.line(g.x0 - 10.0, g.top, r.x as f32 + r.w as f32 - 12.0, g.top, 1.0, mix(PANEL, EDGE, 0.5));
    if peg {
        let y = g.y_of(50);
        c.line(g.x0 - 10.0, y, r.x as f32 + r.w as f32 - 12.0, y, 1.0, EDGE);
        c.text("0", r.x + 4, y as i32 - 8, Fnt::M, 1, DIM, -1);
    }
    let pts = g.points(rates, levels);
    // the sustain stretch is drawn lighter, as it lasts as long as the key is held
    for i in 0..4 {
        let sus = i == 3;
        let rgb = if sus { mix(AMBER, PANEL, 0.35) } else { AMBER };
        for (w, a) in [(7.0, 0.07), (4.0, 0.14)] {
            let _ = a;
            c.line(pts[i].0, pts[i].1, pts[i + 1].0, pts[i + 1].1, w, mix(PANEL, rgb, 0.22));
        }
        c.line(pts[i].0, pts[i].1, pts[i + 1].0, pts[i + 1].1, 2.2, rgb);
    }
    c.line(pts[3].0, g.top, pts[3].0, g.bot, 1.0, mix(PANEL, DIM, 0.4));
    c.text("KEY", pts[3].0 as i32 + 3, g.top as i32 - 6, Fnt::M, 1, DIM, -1);
    for (i, p) in pts.iter().enumerate() {
        let hot = held == Some(i);
        glow(c, p.0, p.1, if hot { 34.0 } else { 24.0 }, CYAN, if hot { 0.5 } else { 0.28 });
        c.circle(p.0, p.1, 8.0, if hot { INK } else { CYAN });
        c.circle(p.0, p.1, 4.0, PANEL);
        if i > 0 && i < 4 {
            c.text(&format!("{i}"), p.0 as i32 - 4, p.1 as i32 - 32, Fnt::M, 1, INK, -1);
        }
    }
}

fn draw_wave(c: &mut Canvas, r: Rect, wave: u8) {
    c.rrect(r.x, r.y, r.w, r.h, 8.0, PANEL);
    c.rrect_line(r.x, r.y, r.w, r.h, 8.0, 1.0, EDGE);
    let (x0, x1, mid, amp) = (r.x as f32 + 14.0, (r.x + r.w) as f32 - 14.0, r.y as f32 + r.h as f32 / 2.0, r.h as f32 / 2.0 - 8.0);
    let n = 80;
    let mut last = None;
    for i in 0..=n {
        let t = i as f32 / n as f32 * 2.0;
        let ph = t.fract();
        let y = match wave {
            0 => 1.0 - 4.0 * (ph - 0.5).abs() * 1.0 + 0.0,
            1 => 1.0 - 2.0 * ph,
            2 => 2.0 * ph - 1.0,
            3 => if ph < 0.5 { 1.0 } else { -1.0 },
            4 => (ph * std::f32::consts::TAU).sin(),
            _ => [0.6, -0.3, 0.9, -0.8, 0.1, -0.5, 0.4, -0.9][((t * 4.0) as usize) % 8],
        };
        let p = (x0 + (x1 - x0) * i as f32 / n as f32, mid - y * amp);
        if let Some(q) = last {
            let q: (f32, f32) = q;
            c.line(q.0, q.1, p.0, p.1, 2.0, AMBER);
        }
        last = Some(p);
    }
}

/// Draws the whole picture. `held` is the envelope handle being dragged, if any.
pub fn paint(c: &mut Canvas, m: &Model, s: &State, ws: &[W], held: Option<usize>) {
    c.fill(BG);
    // a quiet wash of the DX7's green behind the header
    c.gradient(0, 0, W, 100, 0.0, mix(BG, 0x0E2A28, 0.8), BG);
    for w in ws {
        let r = w.r;
        match &w.kind {
            Kind::Btn { label, right, on, tone, left } => button(c, r, label, right, *on, *tone, *left),
            Kind::Slider { label, value, frac, tgt } => {
                c.rrect(r.x, r.y, r.w, r.h, 8.0, PANEL);
                let fw = ((r.w as f32 * frac.clamp(0.0, 1.0)) as i32).max(if *frac > 0.0 { 12 } else { 0 });
                let col = if matches!(tgt, Tgt::Macro(_)) { AMBER } else { CYAN };
                if fw > 0 {
                    c.rrect_a(r.x, r.y, fw.min(r.w), r.h, 8.0, col, 0.30);
                    glow(c, r.x as f32 + fw as f32, r.y as f32 + r.h as f32 / 2.0, 22.0, col, 0.18);
                }
                c.rrect_line(r.x, r.y, r.w, r.h, 8.0, 1.0, EDGE);
                let ty = r.y + (r.h - Fnt::M.ch()) / 2;
                c.text(label, r.x + 10, ty, Fnt::M, 1, INK, -1);
                c.text(value, r.x + r.w - 10, ty, Fnt::M, 1, col, 1);
            }
            Kind::Env { peg } => {
                let (rt, lv) = env_values(m.v, *peg, s.op);
                draw_env(c, r, rt, lv, *peg, held);
            }
            Kind::Diagram { alg } => {
                let cs = node_centres(*alg, r, NODE);
                draw_wires(c, *alg, &cs, NODE as f32 / 2.0, 2.0, 8.0, &m.op_on);
            }
            Kind::Node { op, on, level } => draw_node(c, r, *op, *on, *level, algo::all()[m.v.algorithm()].is_carrier(*op), s.page.is_op() && s.op == *op || (s.page == Page::Algo && s.op == *op)),
            Kind::Thumb { alg, on } => draw_thumb(c, r, *alg, *on, s.page == Page::Algo),
            Kind::Text { s: t, tone, big } => {
                let rgb = tone_rgb(*tone);
                if *big {
                    c.text(t, r.x + if *tone == Tone::Accent && r.w < 120 { r.w / 2 } else { 0 }, r.y + (r.h - Fnt::L.ch()) / 2, Fnt::L, 1, rgb, if r.w < 120 { 0 } else { -1 });
                } else {
                    // two lines at most, cut at word breaks
                    let per = (r.w / Fnt::M.cw()).max(1) as usize;
                    let mut line = String::new();
                    let mut y = r.y;
                    for word in t.split_whitespace() {
                        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > per {
                            c.text(&line, r.x, y, Fnt::M, 1, rgb, -1);
                            y += 18;
                            line.clear();
                        }
                        if !line.is_empty() {
                            line.push(' ');
                        }
                        line.push_str(word);
                    }
                    c.text(&line, r.x, y, Fnt::M, 1, rgb, -1);
                }
            }
            Kind::Wave { wave } => draw_wave(c, r, *wave),
            Kind::Meter { v } => {
                c.rrect(r.x, r.y, r.w, r.h, 6.0, PANEL);
                let w = (r.w as f32 * v.clamp(0.0, 1.0).sqrt()) as i32;
                if w > 4 {
                    c.rrect_a(r.x, r.y, w, r.h, 6.0, AMBER, 0.7);
                }
            }
            Kind::Toast { s: t } => {
                c.rrect_a(r.x, r.y, r.w, r.h, 12.0, 0x000000, 0.82);
                c.rrect_line(r.x, r.y, r.w, r.h, 12.0, 1.0, AMBER);
                c.text(t, r.x + r.w / 2, r.y + (r.h - Fnt::M.ch()) / 2, Fnt::M, 1, INK, 0);
            }
        }
    }
    // the tab bar's line under the header
    if s.kb.is_none() {
        c.line(0.0, (TAB_Y + 48) as f32 + 1.0, W as f32, (TAB_Y + 48) as f32 + 1.0, 1.0, EDGE);
    }
}
