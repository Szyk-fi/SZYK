//! Dexed's picture and its touch map, in one place so they cannot drift apart.
//!
//! One long slide of ten screens, 800 px each, no gap (`SPEC`): HOME, VOICES, ALGORITHM, LEVEL, RATIO, DETUNE,
//! ENVELOPE, PITCH EG, VOICE and PERFORM. `build` turns what the app knows (`Model`) and where the player is (`State`)
//! into a list of widgets in canvas coordinates (the header, the keyboard and the toast are `fixed` to the window);
//! `paint` draws the 800 x 432 window of that list at `view_x`, and the app hit-tests the same list, so a control is
//! where it is drawn. The bottom bar is the shell's strip (y 376 and below, `ui_kit::pan` hit-tests it and pans) but
//! drawn here in the paper look: position only (a thumb and the ten section names) with one readout line above it that
//! names what the platter turns. Flat paper, ink, hairlines and the three primaries (red carriers, blue modulators,
//! yellow selection); light and dark palettes; Barlow 14 px and up.

use super::algo;
use super::voice::*;
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::{self, text as draw_text, Face};

pub const W: i32 = 800;
pub const H: i32 = 432;
pub const SCREENS: usize = 10;
/// The header (fixed): y 0 to HDR, with a 2 px rule at its foot.
pub const HDR: i32 = 70;
/// The first row of a screen's content, and where the shell's slider strip (touch) begins.
pub const TOP: i32 = 78;
pub const BAR_Y: i32 = 376;

pub const S_HOME: usize = 0;
pub const S_VOICES: usize = 1;
pub const S_ALG: usize = 2;
pub const S_LEVEL: usize = 3;
pub const S_RATIO: usize = 4;
pub const S_DETUNE: usize = 5;
pub const S_ENV: usize = 6;
pub const S_PEG: usize = 7;
pub const S_VOICE: usize = 8;
pub const S_PERFORM: usize = 9;
pub const NAMES: [&str; SCREENS] = ["HOME", "VOICES", "ALGORITHM", "LEVEL", "RATIO", "DETUNE", "ENVELOPE", "PITCH EG", "VOICE", "PERFORM"];
pub const PANELS: [Panel; SCREENS] = [
    Panel { name: "HOME", width: W },
    Panel { name: "VOICES", width: W },
    Panel { name: "ALGORITHM", width: W },
    Panel { name: "LEVEL", width: W },
    Panel { name: "RATIO", width: W },
    Panel { name: "DETUNE", width: W },
    Panel { name: "ENVELOPE", width: W },
    Panel { name: "PITCH EG", width: W },
    Panel { name: "VOICE", width: W },
    Panel { name: "PERFORM", width: W },
];
pub static SPEC: WideSpec = WideSpec { panels: &PANELS, gap: 0, margin: 0 };

/// The canvas x where screen `s` starts.
pub fn sx(s: usize) -> i32 {
    s as i32 * W
}

// ------------------------------------------------------------------------------------------------ the palettes

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pal {
    pub paper: u32,
    pub paper2: u32,
    pub ink: u32,
    pub dim: u32,
    pub hair: u32,
    pub red: u32,
    pub blue: u32,
    pub yel: u32,
}

pub const LIGHT: Pal = Pal { paper: 0xece7dc, paper2: 0xddd6c6, ink: 0x1c1a17, dim: 0x6f695e, hair: 0xc4bcab, red: 0xc62f1a, blue: 0x1f48a3, yel: 0xe6b422 };
pub const DARK: Pal = Pal { paper: 0x17150f, paper2: 0x26231c, ink: 0xefe9dc, dim: 0xa29b8b, hair: 0x3b372e, red: 0xd9452e, blue: 0x6f93f0, yel: 0xe6b422 };
pub const WHITE: u32 = 0xFFFFFF;

pub fn pal(dark: bool) -> Pal {
    if dark {
        DARK
    } else {
        LIGHT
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

// ------------------------------------------------------------------------------------------------ what a touch means

/// What a drag sets: a voice parameter, or one of the app's own controls (the kit's control index, `mod.rs`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tgt {
    F(Field),
    K(usize),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    Prev,
    Next,
    BankPrev,
    BankNext,
    Compare,
    Store,
    Hear,
    Recall,
    Init,
    Random,
    Mutate,
    Rename,
    Theme,
    Goto(usize),
    SelOp(usize),
    /// Cycle the operator the SCALE page edits.
    OpStep,
    /// A page of a screen (the chips on its left).
    Page(usize, usize),
    Cat(usize),
    CatScroll(i32),
    /// A voice of the preset sheet (an index into `PresetSource::entries`).
    Cell(usize),
    CellScroll(i32),
    AlgPick(usize),
    /// An operator's on/off switch.
    OpOn(usize),
    /// Tap a switch column: flips the voice parameter or the app control.
    Flip(Tgt),
    OpenSheet,
    CloseSheet,
    Bank(usize),
    Voice(usize),
    Fav(usize),
    FavOnly,
    Search,
    ExportBank,
    ExportVoice,
    Import,
    BankScroll(i32),
    VoiceScroll(i32),
    Key(char),
    KeyBack,
    KeySpace,
    KeyDone,
    KeyCancel,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Plain,
    Accent,
    Quiet,
}

/// One vertical pipe with its value under it (the screens of six operators and the VOICE and PERFORM screens).
#[derive(Clone, PartialEq, Debug)]
pub struct Col {
    pub tgt: Tgt,
    pub cx: i32,
    pub name: String,
    pub txt: String,
    /// 0 to 1.
    pub v: f32,
    /// Fills from the middle (bend, detune, the macros).
    pub bip: bool,
    pub blue: bool,
    /// The yellow tab under the pipe: this is the operator the other screens edit.
    pub sel: bool,
    /// The platter is on it (a thick rule under the value).
    pub lit: bool,
    /// A switch: a tap flips it, the pipe is full or empty.
    pub sw: bool,
    /// The width of the touch column (the pitch to the next one).
    pub w: i32,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Kind {
    Btn { label: String, on: bool, tone: Tone, left: bool },
    Col(Col),
    /// The playable spectrum on HOME.
    Hero,
    /// One of the four macros on HOME's strip.
    Macro { tgt: Tgt, label: String, txt: String, v: f32, bip: bool, lit: bool, blue: bool },
    Card { alg: usize, on: bool },
    Cat { label: String, on: bool },
    Cell { name: String, sub: String, on: bool },
    EgCard { op: usize, sel: bool },
    EgBig,
    Title { s: String },
    Text { s: String, tone: Tone, big: bool },
    Wave { wave: u8 },
    Toast { s: String },
    HdrName,
    HdrWire,
    HdrSpec,
    Moon,
    /// Paper over the screen (the banks sheet hides what is under it).
    Cover,
    Caption { s: String },
}

#[derive(Clone, PartialEq, Debug)]
pub struct Wd {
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

/// Where the player is. Touch state (a pipe being dragged) lives in the app.
#[derive(Clone, Debug)]
pub struct State {
    /// The operator the ENVELOPE screen's SCALE page and the header wiring point at.
    pub sel: usize,
    /// The page of each screen (the chips on its left).
    pub page: [usize; SCREENS],
    pub cat: usize,
    pub cat_top: usize,
    pub cell_top: usize,
    /// The banks sheet is open over VOICES.
    pub sheet: bool,
    pub bank_top: usize,
    pub voice_top: usize,
    pub browse_bank: usize,
    pub search: String,
    pub fav_only: bool,
    pub kb: Option<Kb>,
    pub name_buf: String,
    /// What the platter turns.
    pub lit: Tgt,
}

impl Default for State {
    fn default() -> Self {
        State { sel: 0, page: [0; SCREENS], cat: 0, cat_top: 0, cell_top: 0, sheet: false, bank_top: 0, voice_top: 0, browse_bank: 0, search: String::new(), fav_only: false, kb: None, name_buf: String::new(), lit: Tgt::F(Field::Op(0, OpF::Out)) }
    }
}

/// One entry of the VOICES screen's grid.
#[derive(Clone, PartialEq, Debug)]
pub struct CellInfo {
    /// The index in the preset sheet (what `Act::Cell` carries).
    pub idx: usize,
    pub name: String,
    pub sub: String,
    pub on: bool,
}

/// What the picture shows of the app.
pub struct Model<'a> {
    pub v: &'a Dx7Voice,
    pub dark: bool,
    pub position: String,
    pub bank_name: String,
    pub slot: String,
    pub dirty: bool,
    pub compare: bool,
    pub op_on: [bool; 6],
    /// Every control of the app by control index (`mod.rs`): its text and its 0 to 1 position.
    pub k: Vec<(String, f32)>,
    pub layer: String,
    pub peak: f32,
    pub sounding: usize,
    /// The output as the audio thread wrote it (at most 240 samples across the last block).
    pub wave: Vec<f32>,
    /// name, voices, is the user's own bank
    pub banks: Vec<(String, usize, bool)>,
    pub loaded: Option<(usize, usize)>,
    /// the browse bank's voices that pass the filter: (index in the bank, name, favourite)
    pub list: Vec<(usize, String, bool)>,
    pub cats: Vec<String>,
    pub cells: Vec<CellInfo>,
    pub heard: bool,
    pub status: &'a str,
    /// What the platter turns, for the readout: name, text.
    pub lit_name: String,
    pub lit_txt: String,
}

// ------------------------------------------------------------------------------------------------ the widgets

fn push(ws: &mut Vec<Wd>, r: Rect, kind: Kind, act: Option<Act>) {
    ws.push(Wd { r, kind, act, fixed: false });
}

fn fixed(ws: &mut Vec<Wd>, r: Rect, kind: Kind, act: Option<Act>) {
    ws.push(Wd { r, kind, act, fixed: true });
}

fn btn(ws: &mut Vec<Wd>, r: Rect, label: &str, act: Act, on: bool, tone: Tone) {
    push(ws, r, Kind::Btn { label: label.to_string(), on, tone, left: false }, Some(act));
}

fn text(ws: &mut Vec<Wd>, r: Rect, s: &str, tone: Tone) {
    push(ws, r, Kind::Text { s: s.to_string(), tone, big: false }, None);
}

pub fn carrier(v: &Dx7Voice, op: usize) -> bool {
    algo::all()[v.algorithm()].is_carrier(op)
}

/// Column centres: six operators, or `n` columns across the right of a screen.
pub fn col_cx(i: usize, n: usize) -> i32 {
    match n {
        0..=6 => 210 + i as i32 * 100,
        _ => 196 + i as i32 * 76,
    }
}

pub const CY0: i32 = 84;
pub const CH: i32 = 206;
pub const COL_HALF: i32 = 28;

fn lit_is(s: &State, t: Tgt) -> bool {
    s.lit == t
}

fn field_col(m: &Model, s: &State, f: Field, cx: i32, name: &str, blue: bool, bip: bool) -> Col {
    Col { tgt: Tgt::F(f), cx, name: name.to_string(), txt: m.v.show(f), v: m.v.get(f) as f32 / f.max().max(1) as f32, bip, blue, sel: false, lit: lit_is(s, Tgt::F(f)), sw: f.max() == 1, w: 100 }
}

fn ctl_col(m: &Model, s: &State, k: usize, cx: i32, name: &str, bip: bool, sw: bool) -> Col {
    let (txt, v) = m.k.get(k).cloned().unwrap_or_default();
    Col { tgt: Tgt::K(k), cx, name: name.to_string(), txt, v, bip, blue: false, sel: false, lit: lit_is(s, Tgt::K(k)), sw, w: 100 }
}

fn push_col(ws: &mut Vec<Wd>, c: Col) {
    let r = Rect::new(c.cx - c.w / 2, TOP - 2, c.w, BAR_Y - TOP - 4);
    push(ws, r, Kind::Col(c), None);
}

/// The title, the red rule and the short text on the left of a screen.
fn left_block(ws: &mut Vec<Wd>, s: usize, title: &str, body: &str) {
    let x = sx(s) + 24;
    push(ws, Rect::new(x, TOP, 130, 40), Kind::Title { s: title.to_string() }, None);
    text(ws, Rect::new(x, TOP + 48, 126, 100), body, Tone::Quiet);
}

fn chips(ws: &mut Vec<Wd>, s: &State, screen: usize, y0: i32, names: &[&str]) {
    for (i, n) in names.iter().enumerate() {
        btn(ws, Rect::new(sx(screen) + 24, y0 + i as i32 * 36, 126, 32), n, Act::Page(screen, i), s.page[screen] == i, Tone::Plain);
    }
}

pub fn build(m: &Model, s: &State) -> Vec<Wd> {
    let mut ws = Vec::new();
    if let Some(kb) = s.kb {
        build_keyboard(&mut ws, s, kb);
        toast(&mut ws, m);
        return ws;
    }
    build_header(&mut ws, m);
    build_home(&mut ws, m, s);
    if s.sheet {
        build_sheet(&mut ws, m, s);
    } else {
        build_voices(&mut ws, m, s);
    }
    build_alg(&mut ws, m);
    build_level(&mut ws, m, s);
    build_ratio(&mut ws, m, s);
    build_detune(&mut ws, m, s);
    build_env(&mut ws, m, s);
    build_peg(&mut ws, m, s);
    build_voice(&mut ws, m, s);
    build_perform(&mut ws, m, s);
    toast(&mut ws, m);
    ws
}

fn toast(ws: &mut Vec<Wd>, m: &Model) {
    if !m.status.is_empty() {
        fixed(ws, Rect::new(60, 336, 680, 32), Kind::Toast { s: m.status.to_string() }, None);
    }
}

fn build_header(ws: &mut Vec<Wd>, m: &Model) {
    // the voice's name opens the VOICES screen
    fixed(ws, Rect::new(0, 0, 290, HDR - 2), Kind::HdrName, Some(Act::Goto(S_VOICES)));
    fixed(ws, Rect::new(300, 0, 290, HDR - 2), Kind::HdrSpec, None);
    fixed(ws, Rect::new(596, 0, 44, 44), Kind::Moon, Some(Act::Theme));
    fixed(ws, Rect::new(640, 0, 160, HDR - 2), Kind::HdrWire, None);
    let _ = m;
}

/// The header's controls on HOME: voice and bank, previous and next (drawn and hit-tested only while HOME is in view).
pub fn home_header_buttons() -> [(Rect, Act); 4] {
    [
        (Rect::new(300, 4, 40, 30), Act::Prev),
        (Rect::new(448, 4, 40, 30), Act::Next),
        (Rect::new(300, 36, 40, 30), Act::BankPrev),
        (Rect::new(448, 36, 40, 30), Act::BankNext),
    ]
}

/// Where each operator of the header's wiring sits (window pixels).
pub fn header_wire_area() -> Rect {
    Rect::new(646, 4, 138, 52)
}
pub const HDR_NODE: i32 = 14;

fn build_home(ws: &mut Vec<Wd>, m: &Model, s: &State) {
    push(ws, Rect::new(0, TOP - 4, W, 218), Kind::Hero, None);
    push(ws, Rect::new(24, TOP + 6, 560, 20), Kind::Caption { s: "SPECTRUM  DRAG ACROSS TO PLAY, UP TO PRESS".into() }, None);
    use super::{C_BEND, C_LEVEL, C_MOD, C_PRESSURE};
    let macros = [(C_LEVEL, "LEVEL"), (C_BEND, "BEND"), (C_MOD, "MOD"), (C_PRESSURE, "PRESSURE")];
    for (i, (k, name)) in macros.iter().enumerate() {
        let (txt, v) = m.k.get(*k).cloned().unwrap_or_default();
        push(ws, Rect::new(24 + i as i32 * 190, 304, 176, 68), Kind::Macro { tgt: Tgt::K(*k), label: name.to_string(), txt, v, bip: *k == C_BEND, lit: lit_is(s, Tgt::K(*k)), blue: i % 2 == 1 }, None);
    }
}

/// The VOICES screen: categories, the voices of the chosen one, and the buttons.
fn build_voices(ws: &mut Vec<Wd>, m: &Model, s: &State) {
    let x0 = sx(S_VOICES);
    push(ws, Rect::new(x0 + 24, TOP + 2, 168, 20), Kind::Caption { s: "CATEGORY".into() }, None);
    for (k, c) in m.cats.iter().enumerate().skip(s.cat_top).take(10) {
        let row = (k - s.cat_top) as i32;
        push(ws, Rect::new(x0 + 24, TOP + 22 + row * 25, 168, 24), Kind::Cat { label: c.to_uppercase(), on: k == s.cat }, Some(Act::Cat(k)));
    }
    push(ws, Rect::new(x0 + 212, TOP + 2, 400, 20), Kind::Caption { s: format!("{} VOICES", m.cells.len()) }, None);
    for (k, c) in m.cells.iter().enumerate().skip(s.cell_top).take(16) {
        let (col, row) = (((k - s.cell_top) % 4) as i32, ((k - s.cell_top) / 4) as i32);
        push(ws, Rect::new(x0 + 204 + col * 144, TOP + 22 + row * 46, 136, 42), Kind::Cell { name: c.name.clone(), sub: c.sub.clone(), on: c.on }, Some(Act::Cell(c.idx)));
    }
    if m.cells.len() > 16 {
        btn(ws, Rect::new(x0 + 668, TOP - 2, 52, 24), "^", Act::CellScroll(-1), false, Tone::Plain);
        btn(ws, Rect::new(x0 + 724, TOP - 2, 52, 24), "v", Act::CellScroll(1), false, Tone::Plain);
    }
    let a = [("INIT", Act::Init), ("RANDOM", Act::Random), ("MUTATE", Act::Mutate), ("BANKS", Act::OpenSheet)];
    for (i, (l, act)) in a.iter().enumerate() {
        btn(ws, Rect::new(x0 + 204 + i as i32 * 148, 296, 140, 32), l, *act, false, Tone::Plain);
    }
    let b = [(if m.compare { "B ORIG" } else { "A EDIT" }, Act::Compare), ("HEAR", Act::Hear), ("STORE", Act::Store), ("RECALL", Act::Recall), ("NAME", Act::Rename)];
    for (i, (l, act)) in b.iter().enumerate() {
        let on = *act == Act::Compare && m.compare;
        btn(ws, Rect::new(x0 + 204 + i as i32 * 116, 334, 110, 32), l, *act, on, if *act == Act::Hear { Tone::Accent } else { Tone::Plain });
    }
    push(ws, Rect::new(x0 + 24, 352, 168, 20), Kind::Caption { s: format!("{} BANKS", m.banks.len()) }, None);
}

/// The banks sheet, over the VOICES screen: every bank on disk, the voices of one, search, favourites, files.
fn build_sheet(ws: &mut Vec<Wd>, m: &Model, s: &State) {
    let x0 = sx(S_VOICES);
    push(ws, Rect::new(x0, TOP - 2, W, BAR_Y - TOP), Kind::Cover, None);
    for i in 0..5 {
        let bi = s.bank_top + i;
        let Some((name, n, user)) = m.banks.get(bi) else { break };
        let mut label = format!("{} {}", name.to_uppercase(), n);
        label.truncate(24);
        push(ws, Rect::new(x0 + 24, TOP + 6 + i as i32 * 44, 220, 40), Kind::Btn { label, on: s.browse_bank == bi, tone: if *user { Tone::Accent } else { Tone::Plain }, left: true }, Some(Act::Bank(bi)));
    }
    btn(ws, Rect::new(x0 + 24, TOP + 232, 106, 40), "^", Act::BankScroll(-1), false, Tone::Plain);
    btn(ws, Rect::new(x0 + 138, TOP + 232, 106, 40), "v", Act::BankScroll(1), false, Tone::Plain);
    let (x, w) = (x0 + 262, 300);
    btn(ws, Rect::new(x, TOP + 6, w - 104, 40), &if s.search.is_empty() { "SEARCH".to_string() } else { format!("\"{}\"", s.search.to_uppercase()) }, Act::Search, !s.search.is_empty(), Tone::Plain);
    btn(ws, Rect::new(x + w - 100, TOP + 6, 100, 40), "FAVS", Act::FavOnly, s.fav_only, Tone::Plain);
    for i in 0..5 {
        let Some((idx, name, fav)) = m.list.get(s.voice_top + i) else { break };
        let here = m.loaded == Some((s.browse_bank, *idx));
        let y = TOP + 50 + i as i32 * 44;
        push(ws, Rect::new(x, y, w - 48, 40), Kind::Btn { label: format!("{:02} {}", idx + 1, name.to_uppercase()), on: here, tone: Tone::Plain, left: true }, Some(Act::Voice(*idx)));
        push(ws, Rect::new(x + w - 44, y, 44, 40), Kind::Btn { label: if *fav { "*".into() } else { "+".into() }, on: *fav, tone: Tone::Plain, left: false }, Some(Act::Fav(*idx)));
    }
    if m.list.is_empty() {
        text(ws, Rect::new(x, TOP + 56, w, 40), if s.fav_only { "NO FAVOURITES HERE YET" } else { "NOTHING MATCHES" }, Tone::Quiet);
    }
    let x = x0 + 584;
    btn(ws, Rect::new(x, TOP + 6, 94, 40), "^", Act::VoiceScroll(-1), false, Tone::Plain);
    btn(ws, Rect::new(x + 98, TOP + 6, 94, 40), "v", Act::VoiceScroll(1), false, Tone::Plain);
    btn(ws, Rect::new(x, TOP + 50, 94, 40), "STORE", Act::Store, false, Tone::Accent);
    btn(ws, Rect::new(x + 98, TOP + 50, 94, 40), "RECALL", Act::Recall, false, Tone::Plain);
    btn(ws, Rect::new(x, TOP + 94, 192, 40), "EXPORT BANK", Act::ExportBank, false, Tone::Plain);
    btn(ws, Rect::new(x, TOP + 138, 192, 40), "EXPORT VOICE", Act::ExportVoice, false, Tone::Plain);
    btn(ws, Rect::new(x, TOP + 182, 94, 40), "IMPORT", Act::Import, false, Tone::Plain);
    btn(ws, Rect::new(x + 98, TOP + 182, 94, 40), "NAME", Act::Rename, false, Tone::Plain);
    btn(ws, Rect::new(x, TOP + 232, 192, 40), "BACK", Act::CloseSheet, false, Tone::Plain);
}

/// The grid of all 32 algorithm cards.
pub const CARD_W: i32 = 88;
pub const CARD_H: i32 = 54;

pub fn card_rect(i: usize) -> Rect {
    Rect::new(sx(S_ALG) + 24 + (i % 8) as i32 * 94, TOP + (i / 8) as i32 * 58, CARD_W, CARD_H)
}

fn build_alg(ws: &mut Vec<Wd>, m: &Model) {
    let alg = m.v.algorithm();
    for i in 0..32 {
        push(ws, card_rect(i), Kind::Card { alg: i, on: i == alg }, Some(Act::AlgPick(i)));
    }
    let a = &algo::all()[alg];
    let carriers = (0..6).filter(|&o| a.is_carrier(o)).map(|o| (o + 1).to_string()).collect::<Vec<_>>().join(" ");
    let x0 = sx(S_ALG) + 24;
    push(ws, Rect::new(x0, 314, 200, 56), Kind::Text { s: format!("ALGORITHM {}", alg + 1), tone: Tone::Plain, big: true }, None);
    text(ws, Rect::new(x0 + 214, 318, 560, 52), &format!("CARRIERS (RED) {}. MODULATORS (BLUE) FEED THE OPERATOR BELOW THEM. THE RING IS FEEDBACK FROM OP {}.", carriers, a.fb_from + 1), Tone::Quiet);
}

fn six_cols(ws: &mut Vec<Wd>, m: &Model, s: &State, f: impl Fn(u8) -> Field) {
    for op in 0..6usize {
        let car = carrier(m.v, op);
        let mut c = field_col(m, s, f(op as u8), col_cx(op, 6), &format!("OP {}", op + 1), !car, false);
        c.sel = s.sel == op;
        push_col_at(ws, S_LEVEL, c);
    }
}

fn push_col_at(ws: &mut Vec<Wd>, screen: usize, mut c: Col) {
    c.cx += sx(screen);
    push_col(ws, c);
}

fn build_level(ws: &mut Vec<Wd>, m: &Model, s: &State) {
    left_block(ws, S_LEVEL, "LEVEL", "How loud each operator is. For a modulator it is the depth.");
    chips(ws, s, S_LEVEL, 226, &["OUT LEVEL", "VELOCITY", "AMP MOD", "MUTE"]);
    match s.page[S_LEVEL] {
        0 => six_cols(ws, m, s, |o| Field::Op(o, OpF::Out)),
        1 => six_cols(ws, m, s, |o| Field::Op(o, OpF::Velocity)),
        2 => six_cols(ws, m, s, |o| Field::Op(o, OpF::AmpMod)),
        _ => {
            for op in 0..6usize {
                let car = carrier(m.v, op);
                let c = Col { tgt: Tgt::F(Field::Op(op as u8, OpF::Out)), cx: col_cx(op, 6), name: format!("OP {}", op + 1), txt: if m.op_on[op] { "ON".into() } else { "OFF".into() }, v: m.op_on[op] as u8 as f32, bip: false, blue: !car, sel: s.sel == op, lit: false, sw: true, w: 100 };
                // a mute switch is its own action, not a voice field
                let mut c = c;
                c.cx += sx(S_LEVEL);
                let r = Rect::new(c.cx - 50, TOP - 2, 100, BAR_Y - TOP - 4);
                push(ws, r, Kind::Col(c), Some(Act::OpOn(op)));
            }
        }
    }
}

fn build_ratio(ws: &mut Vec<Wd>, m: &Model, s: &State) {
    left_block(ws, S_RATIO, "RATIO", "Pitch against the note. FIXED ignores the key.");
    chips(ws, s, S_RATIO, 226, &["COARSE", "FINE", "MODE"]);
    for op in 0..6usize {
        let car = carrier(m.v, op);
        let (f, name) = match s.page[S_RATIO] {
            0 => (Field::Op(op as u8, OpF::Coarse), format!("OP {}", op + 1)),
            1 => (Field::Op(op as u8, OpF::Fine), format!("OP {}", op + 1)),
            _ => (Field::Op(op as u8, OpF::Mode), format!("OP {}", op + 1)),
        };
        let mut c = field_col(m, s, f, col_cx(op, 6), &name, !car, false);
        c.sel = s.sel == op;
        if s.page[S_RATIO] == 1 {
            c.txt = m.v.freq_text(op);
        }
        if s.page[S_RATIO] == 0 && m.v.get(Field::Op(op as u8, OpF::Mode)) == 1 {
            c.txt = m.v.freq_text(op);
        }
        push_col_at(ws, S_RATIO, c);
    }
}

fn build_detune(ws: &mut Vec<Wd>, m: &Model, s: &State) {
    left_block(ws, S_DETUNE, "DETUNE", "A few steps off the ratio. Two close carriers beat.");
    for op in 0..6usize {
        let car = carrier(m.v, op);
        let mut c = field_col(m, s, Field::Op(op as u8, OpF::Detune), col_cx(op, 6), &format!("OP {}", op + 1), !car, true);
        c.sel = s.sel == op;
        push_col_at(ws, S_DETUNE, c);
    }
}

pub fn eg_card_rect(i: usize) -> Rect {
    Rect::new(sx(S_ENV) + 24 + (i % 3) as i32 * 258, TOP + (i / 3) as i32 * 108, 242, 100)
}

fn build_env(ws: &mut Vec<Wd>, m: &Model, s: &State) {
    let x0 = sx(S_ENV);
    if s.page[S_ENV] == 0 {
        for op in 0..6usize {
            push(ws, eg_card_rect(op), Kind::EgCard { op, sel: s.sel == op }, None);
        }
        let (rt, lv) = env_values(m.v, false, s.sel);
        let y = 318;
        push(ws, Rect::new(x0 + 24, y - 24, 110, 40), Kind::Text { s: format!("OP {}", s.sel + 1), tone: Tone::Plain, big: true }, None);
        text(ws, Rect::new(x0 + 24, y + 4, 110, 24), "TAP A CARD", Tone::Quiet);
        for j in 0..4 {
            let x = x0 + 150 + j as i32 * 158;
            push(ws, Rect::new(x, y - 22, 150, 28), Kind::Text { s: format!("R{} {:>2}", j + 1, rt[j]), tone: Tone::Plain, big: true }, None);
            push(ws, Rect::new(x, y + 8, 150, 28), Kind::Text { s: format!("L{} {:>2}", j + 1, lv[j]), tone: Tone::Plain, big: true }, None);
        }
        // the tabs sit in the top left corner of the strip: small, so the cards keep the screen
        btn(ws, Rect::new(x0 + 24, 342, 60, 30), "EG", Act::Page(S_ENV, 0), true, Tone::Plain);
        btn(ws, Rect::new(x0 + 88, 342, 78, 30), "SCALE", Act::Page(S_ENV, 1), false, Tone::Plain);
    } else {
        left_block(ws, S_ENV, "SCALING", "How the keyboard changes the level and the speed of one operator.");
        btn(ws, Rect::new(x0 + 24, 226, 126, 32), "EG", Act::Page(S_ENV, 0), false, Tone::Plain);
        btn(ws, Rect::new(x0 + 24, 262, 126, 32), "SCALE", Act::Page(S_ENV, 1), true, Tone::Plain);
        btn(ws, Rect::new(x0 + 24, 298, 126, 32), &format!("OP {}  NEXT", s.sel + 1), Act::OpStep, false, Tone::Accent);
        let o = s.sel as u8;
        let fl = [(OpF::Break, "BREAK"), (OpF::LDepth, "L DEPTH"), (OpF::RDepth, "R DEPTH"), (OpF::LCurve, "L CURVE"), (OpF::RCurve, "R CURVE"), (OpF::RateScale, "RATE SC")];
        for (i, (f, name)) in fl.iter().enumerate() {
            let mut c = field_col(m, s, Field::Op(o, *f), col_cx(i, 6), name, !carrier(m.v, s.sel), false);
            c.sel = false;
            push_col_at(ws, S_ENV, c);
        }
    }
}

pub const PEG_RECT: Rect = Rect::new(S_PEG as i32 * W + 200, TOP, 576, 216);

fn build_peg(ws: &mut Vec<Wd>, m: &Model, _s: &State) {
    left_block(ws, S_PEG, "PITCH EG", "Bends the whole voice's pitch. 50 is the note's own.");
    push(ws, PEG_RECT, Kind::EgBig, None);
    let (rt, lv) = env_values(m.v, true, 0);
    let x0 = sx(S_PEG);
    for j in 0..4 {
        let x = x0 + 24 + j as i32 * 190;
        push(ws, Rect::new(x, 304, 180, 28), Kind::Text { s: format!("R{} {:>2}", j + 1, rt[j]), tone: Tone::Plain, big: true }, None);
        push(ws, Rect::new(x, 336, 180, 28), Kind::Text { s: format!("L{} {:+}", j + 1, lv[j] as i32 - 50), tone: Tone::Plain, big: true }, None);
    }
}

fn build_voice(ws: &mut Vec<Wd>, m: &Model, s: &State) {
    let x0 = sx(S_VOICE);
    left_block(ws, S_VOICE, "VOICE", "LFO and feedback.");
    push(ws, Rect::new(x0 + 24, TOP + 84, 116, 52), Kind::Wave { wave: m.v.get(Field::G(GlobF::LfoWave)) }, None);
    for (i, (f, name)) in [(GlobF::LfoSync, "LFO SYNC"), (GlobF::OscSync, "KEY SYNC")].iter().enumerate() {
        let on = m.v.get(Field::G(*f)) == 1;
        btn(ws, Rect::new(x0 + 24, TOP + 148 + i as i32 * 44, 116, 36), &format!("{} {}", name, if on { "ON" } else { "OFF" }), Act::Flip(Tgt::F(Field::G(*f))), on, Tone::Plain);
    }
    let g = |f: GlobF| Field::G(f);
    let cols: [(Field, &str, bool); 8] = [
        (g(GlobF::Feedback), "FEEDBK", false),
        (g(GlobF::Transpose), "TRANSPOSE", true),
        (g(GlobF::LfoSpeed), "LFO SPD", false),
        (g(GlobF::LfoDelay), "LFO DLY", false),
        (g(GlobF::LfoPitch), "PITCH MOD", true),
        (g(GlobF::LfoAmp), "AMP MOD", true),
        (g(GlobF::PitchSens), "P SENS", true),
        (g(GlobF::LfoWave), "LFO WAVE", false),
    ];
    for (i, (f, name, blue)) in cols.iter().enumerate() {
        let mut c = field_col(m, s, *f, col_cx(i, 8), name, *blue, *f == g(GlobF::Transpose));
        c.w = 76;
        if *f == g(GlobF::LfoWave) {
            c.txt = SHORT_WAVES[m.v.get(*f) as usize % 6].to_string();
        }
        if *f == g(GlobF::Feedback) {
            c.name = format!("FB OP{}", algo::all()[m.v.algorithm()].fb_from + 1);
        }
        push_col_at(ws, S_VOICE, c);
    }
}

pub const SHORT_WAVES: [&str; 6] = ["TRI", "SAW-", "SAW+", "SQR", "SINE", "S&H"];

fn build_perform(ws: &mut Vec<Wd>, m: &Model, s: &State) {
    use super::{C_BENDRANGE, C_BRIGHT, C_LAYER, C_LOCK, C_OCTAVE, C_SUSTAIN, C_TOUCH};
    left_block(ws, S_PERFORM, "PERFORM", "How the pads and wheels play. Tap a switch to flip it.");
    chips(ws, s, S_PERFORM, 226, &["PLAY", "MACROS"]);
    if s.page[S_PERFORM] == 0 {
        let items: [(usize, &str, bool, bool); 6] = [(C_OCTAVE, "OCTAVE", false, false), (C_BENDRANGE, "BEND RANGE", false, false), (C_SUSTAIN, "SUSTAIN", false, true), (C_LOCK, "PAD LOCK", false, true), (C_LAYER, "GRID LAYER", false, false), (C_TOUCH, "TOUCH", false, false)];
        for (i, (k, name, bip, sw)) in items.iter().enumerate() {
            let mut c = ctl_col(m, s, *k, col_cx(i, 6), name, *bip, *sw);
            c.blue = i % 2 == 1;
            push_col_at(ws, S_PERFORM, c);
        }
    } else {
        for i in 0..N_MACROS {
            let mut c = ctl_col(m, s, C_BRIGHT + i, col_cx(i, 6), &MACRO_NAMES[i].to_uppercase(), true, false);
            c.blue = i % 2 == 1;
            push_col_at(ws, S_PERFORM, c);
        }
    }
}

const KEYS: [&str; 4] = ["1234567890", "QWERTYUIOP", "ASDFGHJKL-", "ZXCVBNM.'&"];

fn build_keyboard(ws: &mut Vec<Wd>, s: &State, kb: Kb) {
    let (title, buf) = match kb {
        Kb::Search => ("SEARCH", &s.search),
        Kb::Name => ("NAME", &s.name_buf),
    };
    fixed(ws, Rect::new(50, 6, 700, 40), Kind::Text { s: format!("{title}: {}_", buf.to_uppercase()), tone: Tone::Accent, big: true }, None);
    for (r, row) in KEYS.iter().enumerate() {
        for (i, ch) in row.chars().enumerate() {
            fixed(ws, Rect::new(50 + i as i32 * 70, 56 + r as i32 * 52, 68, 48), Kind::Btn { label: ch.to_string(), on: false, tone: Tone::Plain, left: false }, Some(Act::Key(ch)));
        }
    }
    let y = 56 + 4 * 52;
    let mut k = |r: Rect, label: &str, act: Act, on: bool, tone: Tone| fixed(ws, r, Kind::Btn { label: label.to_string(), on, tone, left: false }, Some(act));
    k(Rect::new(50, y, 138, 48), "CANCEL", Act::KeyCancel, false, Tone::Quiet);
    k(Rect::new(192, y, 138, 48), "DEL", Act::KeyBack, false, Tone::Plain);
    k(Rect::new(334, y, 208, 48), "SPACE", Act::KeySpace, false, Tone::Plain);
    k(Rect::new(546, y, 204, 48), "DONE", Act::KeyDone, true, Tone::Accent);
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
    /// The big graph (the pitch EG).
    pub fn new(r: Rect) -> EnvGeo {
        let (x0, x1) = (r.x as f32 + 22.0, r.x as f32 + r.w as f32 - 22.0);
        let gap = 40.0;
        EnvGeo { x0, x_min: 6.0, x_max: ((x1 - x0 - gap) / 4.0).max(10.0), gap, top: r.y as f32 + 18.0, bot: r.y as f32 + r.h as f32 - 22.0 }
    }
    /// A card of one operator's envelope.
    pub fn card(r: Rect) -> EnvGeo {
        let (x0, x1) = (r.x as f32 + 14.0, r.x as f32 + r.w as f32 - 14.0);
        let gap = 18.0;
        EnvGeo { x0, x_min: 5.0, x_max: ((x1 - x0 - gap) / 4.0).max(8.0), gap, top: r.y as f32 + 12.0, bot: r.y as f32 + r.h as f32 - 28.0 }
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

/// Which handle (1 to 4) a touch at (x, y) takes: the nearest within reach.
pub fn env_handle_at(geo: &EnvGeo, rates: [u8; 4], levels: [u8; 4], x: f32, y: f32, reach: f32) -> Option<usize> {
    let pts = geo.points(rates, levels);
    let mut best: Option<(usize, f32)> = None;
    for (i, p) in pts.iter().enumerate().skip(1) {
        let d = ((p.0 - x).powi(2) + (p.1 - y).powi(2)).sqrt();
        if d <= reach && best.map_or(true, |b| d < b.1) {
            best = Some((i, d));
        }
    }
    best.map(|b| b.0)
}

// ------------------------------------------------------------------------------------------------ the spectrum

pub const NB: usize = 28;

/// J_n(x), the Bessel function of the first kind, by its series (enough terms for the indices an operator reaches).
pub fn bessel(n: i32, x: f32) -> f32 {
    let n = n.unsigned_abs() as i32;
    let mut f = 1.0f32;
    for k in 2..=n {
        f *= k as f32;
    }
    let mut t = (x / 2.0).powi(n) / f;
    let mut s = 0.0;
    let mut sg = 1.0;
    for k in 0..24 {
        s += sg * t;
        t = t * (x / 2.0) * (x / 2.0) / ((k + 1) as f32 * (k + 1 + n) as f32);
        sg = -sg;
    }
    s
}

/// An operator's frequency as a ratio of the played note.
pub fn ratio_of(v: &Dx7Voice, op: usize) -> f32 {
    let (c, f) = (v.get(Field::Op(op as u8, OpF::Coarse)), v.get(Field::Op(op as u8, OpF::Fine)));
    if v.get(Field::Op(op as u8, OpF::Mode)) == 0 {
        (if c == 0 { 0.5 } else { c as f32 }) * (1.0 + f as f32 / 100.0)
    } else {
        // a fixed frequency against middle C (261.6 Hz)
        10f32.powi((c & 3) as i32) * (1.0 + f as f32 * 8.772 / 99.0) / 261.6
    }
}

/// An output level as an amplitude: the DX7 steps are 0.75 dB, so eight of them halve it.
pub fn amp_of(level: u8) -> f32 {
    if level == 0 {
        0.0
    } else {
        2f32.powf((level as f32 - 99.0) / 8.0)
    }
}

/// The 28 half-harmonic bins of the voice's spectrum: (amplitude, share of it that is a carrier's own partial). Each
/// carrier is a line at its ratio; the modulators that feed it spread it into sidebands by the Bessel functions of
/// their index. The real voice, estimated: the engine does the sound.
pub fn spectrum(v: &Dx7Voice, op_on: &[bool; 6]) -> [(f32, f32); NB] {
    let mut bins = [(0.0f32, 0.0f32); NB];
    let a = &algo::all()[v.algorithm()];
    for op in 0..6usize {
        if !a.is_carrier(op) || !op_on[op] {
            continue;
        }
        let fc = ratio_of(v, op);
        let amp = amp_of(v.get(Field::Op(op as u8, OpF::Out)));
        if amp <= 0.0 {
            continue;
        }
        let srcs: Vec<usize> = a.sources(op).filter(|&m| op_on[m] && v.get(Field::Op(m as u8, OpF::Out)) > 0).collect();
        let mut add = |f: f32, w: f32, own: bool| {
            let b = (f * 2.0).round();
            if b >= 0.0 && (b as usize) < NB {
                bins[b as usize].0 += w;
                if own {
                    bins[b as usize].1 += w;
                }
            }
        };
        if srcs.is_empty() {
            add(fc, amp, true);
        } else {
            for m in &srcs {
                let fm = ratio_of(v, *m);
                let beta = 12.6 * amp_of(v.get(Field::Op(*m as u8, OpF::Out)));
                for n in -4..=4 {
                    add((fc + n as f32 * fm).abs(), amp * bessel(n, beta).abs() / srcs.len() as f32, n == 0);
                }
            }
        }
    }
    bins
}

// ------------------------------------------------------------------------------------------------ painting

fn frame(c: &mut Canvas, r: Rect, t: i32, rgb: u32) {
    c.rect(r.x, r.y, r.w, t, rgb);
    c.rect(r.x, r.y + r.h - t, r.w, t, rgb);
    c.rect(r.x, r.y, t, r.h, rgb);
    c.rect(r.x + r.w - t, r.y, t, r.h, rgb);
}

fn tri(c: &mut Canvas, cx: i32, cy: i32, dir: i32, rgb: u32) {
    for k in 0..7 {
        let x = cx - dir * (3 - k);
        c.rect(x, cy - k.min(6 - k), 1, 2 * k.min(6 - k) + 1, rgb);
    }
}

fn button(c: &mut Canvas, p: &Pal, r: Rect, lab: &str, on: bool, tone: Tone, left: bool) {
    let hot = on || tone == Tone::Accent;
    c.rect(r.x, r.y, r.w, r.h, if on { p.ink } else { p.paper });
    frame(c, r, 2, if tone == Tone::Quiet && !on { p.dim } else { p.ink });
    let ink = if on { p.paper } else if tone == Tone::Quiet { p.dim } else { p.ink };
    let s = ui_kit::clip(lab, Face::S14, 1.0, r.w - 14);
    let (x, al) = if left { (r.x + 8, -1) } else { (r.x + r.w / 2, 0) };
    if tone == Tone::Accent && !on {
        c.rect(r.x + 2, r.y + r.h - 6, r.w - 4, 4, p.red);
    }
    let _ = hot;
    draw_text(c, &s, x, r.y + r.h / 2 + 5, Face::S14, ink, al, 1.0);
}

/// A wired algorithm: the lines, the nodes (red carriers, blue modulators) and the feedback. `area` is where the
/// operators may sit, `node` the side of a node. Returns the node centres.
pub fn draw_alg_centres(alg: usize, area: Rect, node: i32) -> [(f32, f32); 6] {
    let l = algo::layout(alg);
    let sxs = ((area.w as f32 - node as f32) / (l.cols - 1.0).max(1.0)).min(node as f32 * 2.4);
    let sys = if l.rows > 1 { ((area.h as f32 - node as f32) / (l.rows as f32 - 1.0)).min(node as f32 * 2.2) } else { 0.0 };
    let (cx, cy) = (area.x as f32 + area.w as f32 / 2.0, area.y as f32 + area.h as f32 / 2.0);
    let mut cs = [(0.0f32, 0.0f32); 6];
    for op in 0..6 {
        cs[op] = (cx + (l.at[op].x - (l.cols - 1.0) / 2.0) * sxs, cy + (l.at[op].row as f32 - (l.rows as f32 - 1.0) / 2.0) * sys);
    }
    cs
}

pub fn draw_alg(c: &mut Canvas, p: &Pal, alg: usize, area: Rect, node: i32, numbers: bool, sel: Option<usize>, on: &[bool; 6]) -> [(f32, f32); 6] {
    let a = &algo::all()[alg.min(31)];
    let half = node as f32 / 2.0;
    let cs = draw_alg_centres(alg, area, node);
    let t = if node >= 14 { 2.0 } else { 1.2 };
    for op in 0..6 {
        for tg in a.targets(op) {
            c.line(cs[op].0, cs[op].1, cs[tg].0, cs[tg].1, t, p.ink);
        }
    }
    let (f, to) = (a.fb_from, a.fb_to);
    if f != to {
        let side = cs[f].0.max(cs[to].0) + half + 3.0;
        c.line(cs[f].0 + half, cs[f].1, side, cs[f].1, t, p.ink);
        c.line(side, cs[f].1, side, cs[to].1, t, p.ink);
        c.line(side, cs[to].1, cs[to].0 + half, cs[to].1, t, p.ink);
    }
    for op in 0..6 {
        let car = a.is_carrier(op);
        let col = if !on[op] { p.hair } else if car { p.red } else { p.blue };
        let r = Rect::new((cs[op].0 - half) as i32, (cs[op].1 - half) as i32, node, node);
        c.rect(r.x, r.y, r.w, r.h, col);
        if sel == Some(op) {
            frame(c, Rect::new(r.x - 2, r.y - 2, r.w + 4, r.h + 4), 2, p.yel);
        }
        if op == f && f == to {
            c.ring(cs[op].0, cs[op].1, half * 1.5, 1.3, p.ink);
        }
        if numbers {
            draw_text(c, &format!("{}", op + 1), cs[op].0 as i32, cs[op].1 as i32 + 5, Face::S14, WHITE, 0, 0.0);
        }
    }
    cs
}

fn draw_col(c: &mut Canvas, p: &Pal, k: &Col, view_x: i32, base: i32) {
    let _ = base;
    let cx = k.cx - view_x;
    let (x, y0, h) = (cx - COL_HALF, CY0, CH);
    c.rect(x, y0, COL_HALF * 2, h, p.paper2);
    frame(c, Rect::new(x, y0, COL_HALF * 2, h), 2, p.ink);
    let col = if k.blue { p.blue } else { p.red };
    let v = k.v.clamp(0.0, 1.0);
    if k.bip {
        let mid = y0 + h / 2;
        let vy = y0 + ((1.0 - v) * h as f32) as i32;
        c.rect(x + 2, mid.min(vy), COL_HALF * 2 - 4, (vy - mid).abs(), col);
    } else {
        let fh = ((h as f32 * v) as i32 - 2).max(0);
        c.rect(x + 2, y0 + h - 2 - fh, COL_HALF * 2 - 4, fh, col);
    }
    c.rect(x + 10, y0 + 14, 36, 9, p.paper);
    let hy = y0 + ((1.0 - v) * h as f32) as i32;
    c.rect(x - 8, hy - 3, COL_HALF * 2 + 16, 6, p.ink);
    if k.sel {
        c.rect(x - 8, y0 + h + 6, COL_HALF * 2 + 16, 5, p.yel);
    }
    draw_text(c, &k.txt, cx, 330, Face::C24, p.ink, 0, 0.0);
    draw_text(c, &ui_kit::clip(&k.name, Face::M14, 1.0, 96), cx, 350, Face::M14, if k.lit { p.ink } else { p.dim }, 0, 1.0);
    if k.lit {
        c.rect(cx - 34, 356, 68, 4, p.ink);
    } else {
        c.rect(cx - 34, 357, 68, 1, p.hair);
    }
}

/// The envelope polyline's height at the continuous x (a vertical step takes the later segment's start).
fn eg_edge_y(pts: &[(f32, f32); 5], xf: f32) -> f32 {
    for i in 0..4 {
        let (a, b) = (pts[i], pts[i + 1]);
        if xf < b.0 && b.0 > a.0 {
            return a.1 + (b.1 - a.1) * ((xf - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
        }
    }
    pts[4].1
}

/// Fills the area under the polyline anti-aliased: each pixel column is sampled 4 times across its width and the
/// row the edge passes through gets the exact fractional coverage (a blend of the fill and what is under it).
fn eg_fill(c: &mut Canvas, pts: &[(f32, f32); 5], bot: i32, col: u32) {
    const SS: usize = 4;
    let (xa, xb) = (pts[0].0.floor() as i32, pts[4].0.ceil() as i32);
    for x in xa..xb {
        let mut ys = [0.0f32; SS];
        for (k, y) in ys.iter_mut().enumerate() {
            let xf = (x as f32 + (k as f32 + 0.5) / SS as f32).clamp(pts[0].0, pts[4].0);
            *y = eg_edge_y(pts, xf).min(bot as f32);
        }
        let ymin = ys.iter().cloned().fold(f32::MAX, f32::min).floor() as i32;
        for y in ymin..bot.max(ymin + 1) {
            let cov = ys.iter().map(|e| (y as f32 + 1.0 - e).clamp(0.0, 1.0)).sum::<f32>() / SS as f32;
            c.put(x, y, col, cov);
        }
    }
}

pub(super) fn draw_eg(c: &mut Canvas, p: &Pal, geo: &EnvGeo, rates: [u8; 4], levels: [u8; 4], col: u32, handle: f32, rect: Rect) {
    let pts = geo.points(rates, levels);
    let bot = geo.bot as i32;
    c.rect(rect.x, bot, rect.w, 1, p.hair);
    eg_fill(c, &pts, bot, col);
    // the contour: a 2 px line in a darker mix of the fill, so the envelope reads as a line and not only a fill
    let edge = crate::apps::pedalboard::canvas::mix(col, p.ink, 0.45);
    for i in 0..4 {
        c.line(pts[i].0, pts[i].1, pts[i + 1].0, pts[i + 1].1, 2.0, edge);
    }
    // the key-up mark
    c.rect(pts[3].0 as i32, geo.top as i32, 1, (geo.bot - geo.top) as i32, p.hair);
    for q in &pts[1..] {
        c.circle(q.0, q.1, handle, p.ink);
        c.circle(q.0, q.1, handle * 0.4, p.paper);
    }
}

fn spectrum_pipes(c: &mut Canvas, p: &Pal, bins: &[(f32, f32); NB], x0: i32, x1: i32, yb: i32, hmax: i32, mouth: bool) {
    let w = (x1 - x0) as f32 / NB as f32;
    for (i, b) in bins.iter().enumerate() {
        let h = ((b.0.min(1.4).powf(0.62) * hmax as f32 * 0.95) as i32).clamp(2, hmax);
        let car = b.0 > 0.02 && b.1 > b.0 * 0.5;
        let col = if car { p.red } else { p.ink };
        let x = x0 + (i as f32 * w + w * 0.12) as i32;
        let pw = (w * 0.76) as i32;
        c.rect(x, yb - h, pw, h, col);
        if mouth && h > 34 {
            c.rect(x + (pw as f32 * 0.14) as i32, yb - h + 11, (pw as f32 * 0.72) as i32, 7, p.paper);
        }
        if mouth && i % 2 == 0 {
            draw_text(c, &format!("x{}", i / 2), x + pw / 2, yb + 17, Face::R14, p.dim, 0, 0.0);
        }
    }
}

/// The readout line and the position bar along the bottom (the shell's slider strip, drawn in the paper look).
pub fn paint_bar(c: &mut Canvas, p: &Pal, m: &Model, view_x: i32) {
    c.rect(0, BAR_Y, W, H - BAR_Y, p.paper);
    c.rect(0, BAR_Y, W, 2, p.ink);
    draw_text(c, &format!("PLATTER  {}  {}", m.lit_name, m.lit_txt), 24, BAR_Y + 17, Face::M14, p.dim, -1, 2.0);
    let (track_x, track_w) = (8, 784);
    let (thumb_w, labels) = bar_geometry(view_x);
    // each name's box is centred on the name the shell's tap test aims at (nearest label), one label-step wide
    let box_w = (track_w - thumb_w) / (SCREENS as i32 - 1) - 4;
    for i in 0..SCREENS {
        let cx = track_x + labels[i];
        c.rect(cx - box_w / 2, BAR_Y + 24, box_w, 20, p.paper2);
        let near = ((view_x - sx(i)).abs()) < W / 2;
        draw_text(c, NAMES[i], cx, BAR_Y + 24 + 15, Face::M14, if near { p.ink } else { p.dim }, 0, 0.0);
    }
    let span = (sx(SCREENS - 1)).max(1) as f32;
    let tx = track_x + ((view_x as f32 / span).clamp(0.0, 1.0) * (track_w - thumb_w) as f32).round() as i32;
    // the thumb is a frame, so the names stay readable under it
    c.rect(tx, BAR_Y + 22, thumb_w, 2, p.ink);
    c.rect(tx, BAR_Y + 44, thumb_w, 2, p.ink);
    c.rect(tx, BAR_Y + 22, 2, 24, p.ink);
    c.rect(tx + thumb_w - 2, BAR_Y + 22, 2, 24, p.ink);
}

/// The thumb's width and the x of each section name from the track's left end: the shell's own geometry for a
/// ten-screen canvas (so a tap on a name lands on that screen).
pub fn bar_geometry(_view_x: i32) -> (i32, [i32; SCREENS]) {
    let track_w = 784;
    let tw = ((W as f32 / SPEC.canvas_w() as f32) * track_w as f32).round() as i32;
    let tw = tw.clamp(8, track_w);
    let mut l = [0; SCREENS];
    for i in 0..SCREENS {
        let f = i as f32 / (SCREENS - 1) as f32;
        l[i] = (tw as f32 / 2.0 + f * (track_w - tw) as f32).round() as i32;
    }
    (tw, l)
}

/// Draws the 800 x 432 window of the picture at `view_x`: the canvas widgets shifted left by `view_x`, the fixed ones
/// where they are. `held` is the envelope handle being dragged, if any.
pub fn paint(c: &mut Canvas, m: &Model, s: &State, ws: &[Wd], view_x: i32) {
    let p = pal(m.dark);
    c.fill(p.paper);
    let bins = spectrum(m.v, &m.op_on);
    let home_hdr = view_x < 300;
    for w in ws {
        let r = if w.fixed { w.r } else { Rect::new(w.r.x - view_x, w.r.y, w.r.w, w.r.h) };
        if r.x >= W || r.x + r.w <= 0 {
            continue;
        }
        match &w.kind {
            Kind::Btn { label, on, tone, left } => button(c, &p, r, label, *on, *tone, *left),
            Kind::Col(k) => draw_col(c, &p, k, view_x, 0),
            Kind::Hero => {
                spectrum_pipes(c, &p, &bins, 24, 776, 282, 170, true);
                c.rect(24, 282, 752, 3, p.ink);
            }
            Kind::Macro { label, txt, v, bip, lit, blue, .. } => {
                draw_text(c, label, r.x, r.y + 14, Face::M14, if *lit { p.ink } else { p.dim }, -1, 2.0);
                draw_text(c, txt, r.x, r.y + 44, Face::C24, p.ink, -1, 0.0);
                let col = if *blue { p.blue } else { p.red };
                c.rect(r.x, r.y + 58, 170, 2, p.hair);
                if *bip {
                    c.rect(r.x + 85, r.y + 56, 1, 6, p.ink);
                    let x = (r.x as f32 + 170.0 * v) as i32;
                    c.rect(x.min(r.x + 85), r.y + 55, (x - (r.x + 85)).abs(), 8, col);
                } else {
                    c.rect(r.x, r.y + 55, (170.0 * v) as i32, 8, col);
                }
            }
            Kind::Card { alg, on } => {
                c.rect(r.x, r.y, r.w, r.h, if *on { p.paper2 } else { p.paper });
                frame(c, r, if *on { 3 } else { 1 }, p.ink);
                draw_alg(c, &p, *alg, Rect::new(r.x + 14, r.y + 6, r.w - 24, r.h - 18), 8, false, None, &[true; 6]);
                draw_text(c, &format!("{}", alg + 1), r.x + 5, r.y + r.h - 3, Face::S14, if *on { p.ink } else { p.dim }, -1, 0.0);
            }
            Kind::Cat { label, on } => {
                c.rect(r.x, r.y, r.w, r.h, if *on { p.ink } else { p.paper });
                frame(c, r, 1, p.ink);
                draw_text(c, &ui_kit::clip(label, Face::S14, 1.0, r.w - 14), r.x + 9, r.y + 17, Face::S14, if *on { p.paper } else { p.ink }, -1, 1.0);
            }
            Kind::Cell { name, sub, on } => {
                c.rect(r.x, r.y, r.w, r.h, if *on { p.red } else { p.paper2 });
                if !*on {
                    frame(c, r, 1, p.hair);
                }
                draw_text(c, &ui_kit::clip(name, Face::S14, 0.0, r.w - 16), r.x + 9, r.y + 18, Face::S14, if *on { WHITE } else { p.ink }, -1, 0.0);
                draw_text(c, &ui_kit::clip(sub, Face::R14, 1.0, r.w - 16), r.x + 9, r.y + 36, Face::R14, if *on { WHITE } else { p.dim }, -1, 1.0);
            }
            Kind::EgCard { op, sel } => {
                c.rect(r.x, r.y, r.w, r.h, p.paper);
                frame(c, r, if *sel { 3 } else { 1 }, if *sel { p.yel } else { p.hair });
                let (rt, lv) = env_values(m.v, false, *op);
                let car = carrier(m.v, *op);
                let g = EnvGeo::card(Rect::new(r.x, r.y, r.w, r.h));
                draw_eg(c, &p, &g, rt, lv, if !m.op_on[*op] { p.hair } else if car { p.red } else { p.blue }, 6.0, r);
                draw_text(c, &format!("OP {} {}", op + 1, if car { "CAR" } else { "MOD" }), r.x + 10, r.y + r.h - 8, Face::S14, p.ink, -1, 1.0);
            }
            Kind::EgBig => {
                c.rect(r.x, r.y, r.w, r.h, p.paper);
                frame(c, r, 1, p.hair);
                let g = EnvGeo::new(Rect::new(r.x, r.y, r.w, r.h));
                c.rect(r.x, g.y_of(50) as i32, r.w, 1, p.hair);
                let (rt, lv) = env_values(m.v, true, 0);
                draw_eg(c, &p, &g, rt, lv, p.blue, 8.0, r);
                draw_text(c, "HIGH", r.x + 8, r.y + 14, Face::R14, p.dim, -1, 1.0);
                draw_text(c, "LOW", r.x + 8, r.y + r.h - 6, Face::R14, p.dim, -1, 1.0);
            }
            Kind::Title { s: t } => {
                draw_text(c, t, r.x, r.y + 26, Face::C24, p.ink, -1, 2.0);
                c.rect(r.x, r.y + 34, 50, 5, p.red);
            }
            Kind::Text { s: t, tone, big } => {
                let rgb = match tone {
                    Tone::Plain => p.ink,
                    Tone::Accent => p.red,
                    Tone::Quiet => p.dim,
                };
                if *big {
                    draw_text(c, t, r.x, r.y + r.h / 2 + 8, Face::C24, rgb, -1, 1.0);
                } else {
                    let per = ((r.w as f32 / 6.9) as usize).max(1);
                    let mut line = String::new();
                    let mut y = r.y + 14;
                    for word in t.split_whitespace() {
                        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > per {
                            draw_text(c, &line, r.x, y, Face::R14, rgb, -1, 0.0);
                            y += 18;
                            line.clear();
                        }
                        if !line.is_empty() {
                            line.push(' ');
                        }
                        line.push_str(word);
                    }
                    if !line.is_empty() {
                        draw_text(c, &line, r.x, y, Face::R14, rgb, -1, 0.0);
                    }
                }
            }
            Kind::Wave { wave } => draw_wave(c, &p, r, *wave),
            Kind::Toast { s: t } => {
                c.rect(r.x, r.y, r.w, r.h, p.ink);
                draw_text(c, &ui_kit::clip(&t.to_uppercase(), Face::M14, 1.0, r.w - 20), r.x + r.w / 2, r.y + r.h / 2 + 5, Face::M14, p.paper, 0, 1.0);
            }
            Kind::Caption { s: t } => {
                draw_text(c, t, r.x, r.y + 14, Face::R14, p.dim, -1, 2.0);
            }
            Kind::Cover => c.rect(r.x, r.y, r.w, r.h, p.paper),
            Kind::HdrName => {
                c.rect(0, 0, W, HDR, p.paper);
                c.rect(0, HDR - 2, W, 2, p.ink);
                draw_text(c, "DEXED  DX7  32 ALGORITHMS", 24, 18, Face::R14, p.dim, -1, 2.0);
                let mut name = m.v.name().to_uppercase();
                if m.dirty {
                    name.push('*');
                }
                draw_text(c, &ui_kit::clip(&name, Face::C24, 0.0, 250), 24, 46, Face::C24, p.ink, -1, 0.0);
                draw_text(c, &ui_kit::clip(&format!("{} {}", m.bank_name.to_uppercase(), m.slot), Face::R14, 1.0, 270), 24, 64, Face::R14, p.dim, -1, 1.0);
            }
            Kind::HdrSpec => {
                if home_hdr {
                    for (b, a) in home_header_buttons() {
                        c.rect(b.x, b.y, b.w, b.h, p.paper);
                        frame(c, b, 2, p.ink);
                        tri(c, b.x + b.w / 2, b.y + b.h / 2, if a == Act::Prev || a == Act::BankPrev { -1 } else { 1 }, p.ink);
                    }
                    for (y, t) in [(4, "VOICE"), (36, "BANK")] {
                        c.rect(344, y, 100, 30, p.paper2);
                        draw_text(c, t, 394, y + 20, Face::S14, p.ink, 0, 2.0);
                    }
                } else {
                    spectrum_pipes(c, &p, &bins, 300, 586, 60, 50, false);
                    c.rect(300, 60, 286, 2, p.ink);
                }
            }
            Kind::Moon => {
                c.ring(618.0, 16.0, 9.0, 2.0, p.ink);
                for dy in -8..=8i32 {
                    let w = (((81 - dy * dy).max(0)) as f32).sqrt() as i32;
                    c.rect(618, 16 + dy, w, 1, p.ink);
                }
                draw_text(c, if m.dark { "LIGHT" } else { "DARK" }, 618, 42, Face::R14, p.dim, 0, 1.0);
            }
            Kind::HdrWire => {
                let sel = Some(s.sel);
                draw_alg(c, &p, m.v.algorithm(), header_wire_area(), HDR_NODE, true, sel, &[true; 6]);
                draw_text(c, &format!("ALG {}", m.v.algorithm() + 1), 710, 66, Face::S14, p.dim, 0, 1.0);
            }
        }
    }
    if s.kb.is_none() {
        paint_bar(c, &p, m, view_x);
    }
}

fn draw_wave(c: &mut Canvas, p: &Pal, r: Rect, wave: u8) {
    c.rect(r.x, r.y, r.w, r.h, p.paper);
    frame(c, r, 1, p.hair);
    let (x0, x1, mid, amp) = (r.x as f32 + 6.0, (r.x + r.w) as f32 - 6.0, r.y as f32 + r.h as f32 / 2.0, r.h as f32 / 2.0 - 6.0);
    let n = 60;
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
        let q = (x0 + (x1 - x0) * i as f32 / n as f32, mid - y * amp);
        if let Some(l) = last {
            c.line(l.0, l.1, q.0, q.1, 1.6, p.red);
        }
        last = Some(q);
    }
}

/// The geometry of the operator cards' envelopes and of the pitch EG's, for the touch map.
pub fn card_geo(op: usize) -> EnvGeo {
    EnvGeo::card(eg_card_rect(op))
}
pub fn peg_geo() -> EnvGeo {
    EnvGeo::new(PEG_RECT)
}
