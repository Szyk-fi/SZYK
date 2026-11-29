//! Etch's screen: where everything is, where a finger can land, and how it is drawn. The type and the shapes are
//! `crate::ui_kit`'s (Barlow, nothing under 14 px, a black ground, flat tiles, hairlines); the one accent is #CC2C00.
//!
//! The picture is 800 x 432: a header; a row of eight tools for the mode; the graph (560 x 210: the position
//! curve, its humanised ghost, the nodes, the beat grid and the playhead); the fader lane (the gates); the six
//! HUMANISE sliders; the four modes on a rail at the left; and the library at the right.

use super::library;
use super::model::*;
use crate::apps::pedalboard::canvas::{mix, Canvas};
use crate::ui_kit::{self as kit, Face, H, W};

pub const RAIL_X: i32 = 4;
pub const RAIL_Y: i32 = 52;
pub const RAIL_W: i32 = 64;
pub const RAIL_H: i32 = 56;
pub const TOOL_X: i32 = 76;
pub const TOOL_Y: i32 = 52;
pub const TOOL_W: i32 = 70;
pub const TOOL_H: i32 = 48;
pub const TOOLS: usize = 8;
pub const GX: i32 = 76;
pub const GY: i32 = 104;
pub const GW: i32 = 560;
pub const GH: i32 = 210;
pub const FX: i32 = 76;
pub const FY: i32 = 318;
pub const FW: i32 = 560;
/// The plot inside the graph and the fader lane: a gutter on the left for the turn numbers, a small margin on the right.
pub const PLOT_L: f32 = 28.0;
pub const PLOT_R: f32 = 8.0;
pub const PLOT_W: f32 = GW as f32 - PLOT_L - PLOT_R;
pub const FH: i32 = 48;
pub const HUM_X: i32 = 76;
pub const HUM_Y: i32 = 372;
pub const HUM_W: i32 = 93;
pub const HUM_H: i32 = 48;
pub const LIB_X: i32 = 644;
pub const LIB_W: i32 = 152;
pub const TAB_Y: i32 = 72;
pub const TAB_H: i32 = 48;
pub const ROW_Y: i32 = 124;
pub const ROW_H: i32 = 48;
pub const LIB_ROWS: usize = 5;
pub const DESC_Y: i32 = 368;
/// The header's buttons.
pub const REC_X: i32 = 644;
pub const PLAY_X: i32 = 720;
pub const BTN_W: i32 = 72;
pub const MENU_X: i32 = 560;
pub const MENU_W: i32 = 76;

/// The adjust screen: the six slots under the compact graph and fader lane. A slot is a number with a 48 px button
/// each side, or a tile. Three to a column, two columns.
pub const ADJ_X: i32 = 76;
pub const ADJ_Y: i32 = 270;
pub const ADJ_W: i32 = 276;
pub const ADJ_H: i32 = 48;
pub const ADJ_COL: i32 = 284;
pub const ADJ_ROW: i32 = 50;
pub const ADJ_BTN: i32 = 48;
/// The ADJUST button under the rail's four modes.
pub const ADJ_BTN_Y: i32 = 280;

/// Where the graph and the fader lane sit (the adjust screen squeezes them to make room for the numbers).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Geo {
    pub gy: i32,
    pub gh: i32,
    pub fy: i32,
    pub fh: i32,
}
pub const GEO_PLAY: Geo = Geo { gy: GY, gh: GH, fy: FY, fh: FH };
pub const GEO_ADJUST: Geo = Geo { gy: 104, gh: 118, fy: 226, fh: 40 };

/// The rectangle of slot `s` (0..6) of the adjust screen.
pub fn slot_rect(s: usize) -> (i32, i32, i32, i32) {
    (ADJ_X + (s as i32 / 3) * ADJ_COL, ADJ_Y + (s as i32 % 3) * ADJ_ROW, ADJ_W, ADJ_H)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SlotKind {
    None,
    /// A number: a button each side and the value between.
    Num,
    /// A tile that does one thing, or a note.
    Tile,
}

/// One slot as it is drawn.
#[derive(Clone, Debug)]
pub struct SlotView {
    pub kind: SlotKind,
    pub label: String,
    pub value: String,
    /// Where the value sits in its range (a hairline fills to it); `None` for none.
    pub frac: Option<f32>,
    /// The bar runs both ways from the middle.
    pub centred: bool,
    /// False: shown dim (the number does nothing now).
    pub enabled: bool,
    /// A tile that is lit (a state that is on).
    pub on: bool,
    pub focus: bool,
}

pub const HUM_NAMES: [&str; 6] = ["TIMING", "DRIFT", "PUSH", "FADER LAG", "GHOSTS", "TIRED HAND"];
pub const HUM_SETTINGS: [usize; 6] = [H_TIMING, H_DRIFT, H_PUSH, H_LAG, H_GHOST, H_TIRED];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HitId {
    Rec,
    Play,
    Menu,
    Rail(usize),
    /// The ADJUST button.
    Adjust,
    Tool(usize),
    /// The adjust screen: a page tab (in the tool row), a slot's minus button, its value, its plus button, or a tile.
    AdjTab(usize),
    AdjMinus(usize),
    AdjMid(usize),
    AdjPlus(usize),
    AdjTile(usize),
    Graph,
    Fader,
    Hum(usize),
    Tab(usize),
    /// A row of the library list on screen (0..5).
    Row(usize),
    // the settings sheet
    SheetRow(usize),
    Page,
    SheetPresets,
    Close,
}

#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub id: HitId,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Hit {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x as f32 && x < (self.x + self.w) as f32 && y >= self.y as f32 && y < (self.y + self.h) as f32
    }
    pub fn centre(&self) -> (f32, f32) {
        (self.x as f32 + self.w as f32 / 2.0, self.y as f32 + self.h as f32 / 2.0)
    }
}

/// Everything a finger can land on: the play screen, or the settings sheet with `rows` rows on its page.
pub fn hits(menu: bool, rows: usize) -> Vec<Hit> {
    hits_ex(menu, rows, None)
}

/// Like `hits`; with `adj` (the kind of each of the six slots) it is the adjust screen's.
pub fn hits_ex(menu: bool, rows: usize, adj: Option<&[SlotKind; 6]>) -> Vec<Hit> {
    let h = |id, x, y, w, h| Hit { id, x, y, w, h };
    let mut v = Vec::new();
    if menu {
        for i in 0..rows.min(kit::ROWS_PER_PAGE) {
            let (x, y, w, hh) = kit::sheet_row(i);
            v.push(h(HitId::SheetRow(i), x, y, w, hh));
        }
        v.push(h(HitId::Page, kit::SHEET_X[0], kit::SHEET_Y, kit::SHEET_W, kit::SHEET_H));
        v.push(h(HitId::SheetPresets, kit::SHEET_X[1], kit::SHEET_Y, kit::SHEET_W, kit::SHEET_H));
        v.push(h(HitId::Close, kit::SHEET_X[3], kit::SHEET_Y, kit::SHEET_W, kit::SHEET_H));
        return v;
    }
    v.push(h(HitId::Rec, REC_X, 0, BTN_W, 48));
    v.push(h(HitId::Play, PLAY_X, 0, BTN_W, 48));
    v.push(h(HitId::Menu, MENU_X, 0, MENU_W, 48));
    for m in 0..MODES {
        v.push(h(HitId::Rail(m), RAIL_X, RAIL_Y + m as i32 * RAIL_H, RAIL_W, RAIL_H));
    }
    v.push(h(HitId::Adjust, RAIL_X, ADJ_BTN_Y, RAIL_W, 48));
    for k in 0..TOOLS {
        let id = if adj.is_some() { HitId::AdjTab(k) } else { HitId::Tool(k) };
        v.push(h(id, TOOL_X + k as i32 * TOOL_W, TOOL_Y, TOOL_W, TOOL_H));
    }
    let geo = if adj.is_some() { GEO_ADJUST } else { GEO_PLAY };
    v.push(h(HitId::Graph, GX, geo.gy, GW, geo.gh));
    v.push(h(HitId::Fader, FX, geo.fy, FW, geo.fh));
    match adj {
        None => {
            for k in 0..6 {
                v.push(h(HitId::Hum(k), HUM_X + k as i32 * HUM_W, HUM_Y, HUM_W, HUM_H));
            }
        }
        Some(kinds) => {
            for (s, kind) in kinds.iter().enumerate() {
                let (x, y, w, hh) = slot_rect(s);
                match kind {
                    SlotKind::None => {}
                    SlotKind::Num => {
                        v.push(h(HitId::AdjMinus(s), x, y, ADJ_BTN, hh));
                        v.push(h(HitId::AdjMid(s), x + ADJ_BTN + 4, y, w - 2 * ADJ_BTN - 8, hh));
                        v.push(h(HitId::AdjPlus(s), x + w - ADJ_BTN, y, ADJ_BTN, hh));
                    }
                    SlotKind::Tile => v.push(h(HitId::AdjTile(s), x, y, w, hh)),
                }
            }
        }
    }
    let tw = LIB_W / 3;
    for k in 0..3 {
        v.push(h(HitId::Tab(k), LIB_X + k as i32 * tw, TAB_Y, if k == 2 { LIB_W - 2 * tw } else { tw }, TAB_H));
    }
    for k in 0..LIB_ROWS {
        v.push(h(HitId::Row(k), LIB_X, ROW_Y + k as i32 * ROW_H, LIB_W, ROW_H));
    }
    v
}

// ---------------------------------------------------------------------------------------------- the mapping

/// How the graph maps beats and turns to pixels.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub len: f32,
    pub lo: f32,
    pub hi: f32,
    pub geo: Geo,
}

impl Frame {
    /// A frame for a pattern: at least -0.5..0.5 turns, wider to hold every node.
    pub fn of(p: &Pattern) -> Frame {
        Frame::of_geo(p, GEO_PLAY)
    }
    pub fn of_geo(p: &Pattern, geo: Geo) -> Frame {
        let (mut lo, mut hi) = (-0.5f32, 0.5f32);
        for n in p.nodes.iter() {
            lo = lo.min(n.p - 0.125);
            hi = hi.max(n.p + 0.125);
        }
        // round out to eighths of a turn so the picture does not breathe as a node is dragged
        let r = |v: f32| (v * 8.0).round() / 8.0;
        Frame { len: p.len(), lo: r(lo), hi: r(hi).max(r(lo) + 0.5), geo }
    }
    pub fn x(&self, t: f32) -> f32 {
        GX as f32 + PLOT_L + t / self.len * PLOT_W
    }
    pub fn t(&self, x: f32) -> f32 {
        ((x - GX as f32 - PLOT_L) / PLOT_W * self.len).clamp(0.0, self.len)
    }
    pub fn y(&self, p: f32) -> f32 {
        self.geo.gy as f32 + 8.0 + (self.hi - p) / (self.hi - self.lo) * (self.geo.gh as f32 - 16.0)
    }
    pub fn p(&self, y: f32) -> f32 {
        (self.hi - (y - self.geo.gy as f32 - 8.0) / (self.geo.gh as f32 - 16.0) * (self.hi - self.lo)).clamp(POS_MIN, POS_MAX)
    }
}

// ---------------------------------------------------------------------------------------------- what is shown

/// One of the eight tools: a caption, a value (empty for a plain action), whether it is on, whether it can be used.
#[derive(Clone, Default, Debug)]
pub struct ToolCell {
    pub cap: String,
    pub val: String,
    pub on: bool,
    pub usable: bool,
}

pub struct HumCell {
    pub value: String,
    pub frac: f32,
    /// A slider that runs both ways from the middle (PUSH).
    pub centred: bool,
}

pub struct View<'a> {
    pub mode: usize,
    pub pat: &'a Pattern,
    /// The humanised curve, drawn as a ghost.
    pub ghost: Option<&'a Rendered>,
    pub frame: Frame,
    /// The playhead in beats from the start of the pattern on screen.
    pub playhead: Option<f32>,
    /// Where the platter really is against the curve there, turns (the curve's value at the playhead and the real one).
    pub actual: Option<(f32, f32)>,
    pub sel_node: Option<usize>,
    pub sel_gate: Option<usize>,
    pub range: Option<(f32, f32)>,
    pub running: bool,
    pub rec: bool,
    /// While counting in: the beat of the bar (1 to 4).
    pub count_in: Option<u32>,
    pub rec_pass: Option<u32>,
    pub status: &'a str,
    pub tools: &'a [ToolCell],
    pub hum: &'a [HumCell],
    pub hum_on: bool,
    pub slot: usize,
    pub filled: [bool; SLOTS],
    pub chain: [u8; CHAIN],
    pub chain_on: bool,
    pub lib_cat: usize,
    pub lib_scroll: usize,
    pub lib_sel: Option<usize>,
    pub lag: bool,
    pub fader_live: f32,
    pub armed: bool,
    /// REC: what the hand has done so far in this pass, a (position in turns, fader) every `trace_step` beats from the
    /// start of the pass.
    pub trace: &'a [(f32, f32)],
    pub trace_step: f32,
    /// The adjust screen's six slots (with it the tool row shows the page tabs).
    pub adj: Option<&'a [SlotView]>,
    /// Whether the technique's numbers make the pattern (PARAMETRIC) or it was edited by hand (EDITED); `None`: none.
    pub tech_tag: Option<bool>,
    /// How far the platter is from the curve now, degrees (while playing).
    pub lag_deg: Option<f32>,
    /// A change waits for the start of the next loop.
    pub pending: bool,
    /// The library's chosen technique is the one making this pattern: its key numbers now (label, value).
    pub live: Option<Vec<(String, String)>>,
    /// What the last MERGE EDITS did, line by line (the first line says how many edits landed, the rest are the dropped ones).
    pub merge_note: Option<&'a [String]>,
}

/// A number with at most two decimals and no trailing zeros: 0.25, 1.4, 3, -1.
/// A line that fits `room` pixels: whole words and three dots, never a word cut in two.
pub fn fit_words(text: &str, face: Face, spacing: f32, room: i32) -> String {
    if kit::width(text, face, spacing) <= room {
        return text.to_string();
    }
    let mut out = String::new();
    for w in text.split(' ') {
        let next = if out.is_empty() { w.to_string() } else { format!("{out} {w}") };
        if kit::width(&format!("{next}..."), face, spacing) > room {
            break;
        }
        out = next;
    }
    if out.is_empty() {
        return kit::clip(text, face, spacing, room);
    }
    format!("{out}...")
}

pub fn plain(v: f32) -> String {
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-0" {
        "0".to_string()
    } else {
        s.to_string()
    }
}

/// `s` broken into lines of at most `w` pixels (at most `max` lines; the last is cut with its tail if the words
/// run on).
pub fn wrap(s: &str, face: Face, track: f32, w: i32, max: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in s.split_whitespace() {
        let t = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        if kit::width(&t, face, track) <= w || cur.is_empty() {
            cur = t;
        } else {
            lines.push(std::mem::take(&mut cur));
            cur = word.to_string();
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines.truncate(max.max(1));
    lines
}

/// A curve one column of pixels at a time: `ys` are the heights of consecutive columns from `x0`; each column is
/// filled between its own height and the next so a steep part has no gaps. `alpha` is how much of the colour goes on.
fn curve(c: &mut Canvas, geo: Geo, x0: i32, ys: &[f32], thick: f32, rgb: u32, alpha: f32) {
    for (i, w) in ys.windows(2).enumerate() {
        let (a, b) = (w[0].min(w[1]) - thick / 2.0, w[0].max(w[1]) + thick / 2.0);
        let x = x0 + i as i32;
        if x < GX || x >= GX + GW {
            continue;
        }
        let mut y = a.floor() as i32;
        while (y as f32) < b {
            if y >= geo.gy && y < geo.gy + geo.gh {
                let cover = ((y as f32 + 1.0).min(b) - (y as f32).max(a)).clamp(0.0, 1.0);
                c.put(x, y, rgb, alpha * cover);
            }
            y += 1;
        }
    }
}

fn header(c: &mut Canvas, v: &View) {
    let x = 24 + kit::text(c, "ETCH", 24, 31, Face::C24, kit::INK, -1, 7.0) + 22;
    // what makes the pattern (PARAMETRIC: its numbers; EDITED: by hand since) sits in the header, out of the graph's way
    let tag = v.tech_tag.map(|on| if on { ("EDITED", 74) } else { ("PARAMETRIC", 112) });
    let room = MENU_X - 8 - x - tag.map_or(0, |t| t.1 + 10);
    if let Some((txt, w)) = tag {
        let on = v.tech_tag == Some(true);
        let tx = MENU_X - 8 - w;
        kit::tile(c, tx, 12, w, 24, 6.0, if on { kit::TILE } else { accent() });
        kit::text(c, txt, tx + w / 2, 29, Face::M14, if on { kit::INK } else { 0x000000 }, 0, 1.0);
    }
    if !v.armed {
        kit::text(c, &kit::clip("MIDI IS OFF: THE PADS AND HANDS ARE NOT PLAYED", Face::R14, 1.5, room), x, 30, Face::R14, kit::DIM, -1, 1.5);
    } else if !v.status.is_empty() {
        kit::text(c, &fit_words(&v.status.to_uppercase(), Face::M14, 1.5, room), x, 30, Face::M14, kit::INK, -1, 1.5);
    } else {
        let sub = format!("{} BPM \u{b7} {} BAR{} \u{b7} {}", v.pat.bpm, v.pat.bars, if v.pat.bars == 1 { "" } else { "S" }, v.pat.name);
        kit::text(c, &kit::clip(&sub, Face::R14, 1.5, room), x, 30, Face::R14, kit::DIM, -1, 1.5);
    }
    kit::text(c, "MENU", MENU_X + MENU_W - 8, 29, Face::M14, kit::INK, 1, 2.5);
    // REC and PLAY: a flat tile each, filled red while it is what is going on
    let rec_on = v.rec && v.running;
    kit::tile(c, REC_X, 4, BTN_W - 4, 40, 10.0, if rec_on { accent() } else { kit::TILE });
    let ink = if rec_on { 0x000000 } else { kit::INK };
    c.circle(REC_X as f32 + 17.0, 24.0, 6.0, if rec_on { 0x000000 } else { accent() });
    kit::text(c, "REC", REC_X + 30, 30, Face::M14, ink, -1, 1.5);
    let play_on = v.running && !v.rec;
    kit::tile(c, PLAY_X, 4, BTN_W - 4, 40, 10.0, if play_on { accent() } else { kit::TILE });
    let ink = if play_on { 0x000000 } else { kit::INK };
    if play_on {
        c.rect(PLAY_X + 12, 18, 11, 11, ink);
        kit::text(c, "STOP", PLAY_X + 29, 30, Face::M14, ink, -1, 1.0);
    } else {
        for k in 0..10 {
            let half = 6.0 - k as f32 * 0.6;
            c.line(PLAY_X as f32 + 12.0 + k as f32, 24.0 - half, PLAY_X as f32 + 12.0 + k as f32, 24.0 + half, 1.2, ink);
        }
        kit::text(c, "PLAY", PLAY_X + 29, 30, Face::M14, ink, -1, 1.0);
    }
}

fn rail(c: &mut Canvas, v: &View) {
    for m in 0..MODES {
        let y = RAIL_Y + m as i32 * RAIL_H;
        let on = m == v.mode;
        let col = if on { accent() } else { kit::INK };
        kit::text(c, MODE_NAMES[m], RAIL_X + 8, y + 33, Face::M14, col, -1, 1.5);
        if on {
            c.rect(RAIL_X + 8, y + 41, 28, 2, accent());
        }
        if m + 1 < MODES {
            c.rect(RAIL_X + 8, y + RAIL_H - 1, 48, 1, kit::LINE);
        }
    }
    // ADJUST: the numbers of everything (lit while its screen is open)
    let open = v.adj.is_some();
    kit::tile(c, RAIL_X + 2, ADJ_BTN_Y, RAIL_W - 4, 44, 8.0, if open { accent() } else { kit::TILE });
    kit::text(c, "ADJUST", RAIL_X + RAIL_W / 2, ADJ_BTN_Y + 28, Face::C14, if open { 0x000000 } else { kit::INK }, 0, 0.5);
    // the slot and the chain, below (shown, not touched)
    let y = ADJ_BTN_Y + 48;
    kit::text(c, "SLOT", RAIL_X + 8, y + 18, Face::R14, kit::DIM, -1, 1.5);
    kit::text(c, &format!("{:02}", v.slot + 1), RAIL_X + 8, y + 40, Face::M14, kit::INK, -1, 1.0);
    kit::text(c, "CHAIN", RAIL_X + 8, y + 64, Face::R14, if v.chain_on { kit::DIM } else { kit::OFF }, -1, 1.5);
    for k in 0..CHAIN {
        let cx = RAIL_X + 8 + k as i32 * 14;
        let txt = if v.chain[k] == NO_SLOT { "-".to_string() } else { format!("{}", v.chain[k] + 1) };
        kit::text(c, &txt, cx, y + 86, Face::M14, if v.chain[k] == NO_SLOT || !v.chain_on { kit::OFF } else { kit::INK }, -1, 0.0);
    }
}

fn tools(c: &mut Canvas, v: &View) {
    for (k, t) in v.tools.iter().enumerate().take(TOOLS) {
        let x = TOOL_X + k as i32 * TOOL_W;
        kit::tile(c, x + 2, TOOL_Y, TOOL_W - 4, TOOL_H, 8.0, if t.on { accent() } else { kit::TILE });
        let (cap, val) = if t.on { (0x000000, 0x000000) } else if t.usable { (kit::DIM, kit::INK) } else { (kit::OFF, kit::OFF) };
        let w = TOOL_W - 10;
        if t.val.is_empty() {
            let face = if kit::width(&t.cap, Face::M14, 1.0) <= w { Face::M14 } else { Face::C14 };
            kit::text(c, &kit::clip(&t.cap, face, 1.0, w), x + TOOL_W / 2, TOOL_Y + 29, face, if t.on { 0x000000 } else if t.usable { kit::INK } else { kit::OFF }, 0, 1.0);
        } else {
            kit::text(c, &kit::clip(&t.cap, Face::R14, 1.0, w), x + TOOL_W / 2, TOOL_Y + 19, Face::R14, cap, 0, 1.0);
            let face = if kit::width(&t.val, Face::M14, 0.5) <= w { Face::M14 } else { Face::C14 };
            kit::text(c, &kit::clip(&t.val, face, 0.5, w), x + TOOL_W / 2, TOOL_Y + 39, face, val, 0, 0.5);
        }
    }
}

fn graph(c: &mut Canvas, v: &View) {
    let f = v.frame;
    let geo = f.geo;
    c.rect(GX, geo.gy, GW, geo.gh, 0x000000);
    c.rect(GX, geo.gy, GW, 1, kit::LINE2);
    c.rect(GX, geo.gy + geo.gh - 1, GW, 1, kit::LINE2);
    // the beat grid: a line a beat, a brighter one at each bar, the snap grid between where it is coarse enough
    let beats = f.len as i32;
    for b in 0..=beats {
        let x = f.x(b as f32) as i32;
        c.rect(x, geo.gy + 1, 1, geo.gh - 2, if b % 4 == 0 { kit::TICK } else { kit::LINE2 });
        if b < beats && b % 4 == 0 {
            kit::text(c, &format!("{}", b / 4 + 1), x + 4, geo.gy + 20, Face::R14, kit::DIM, -1, 0.0);
        }
    }
    // zero, and the whole turns, each with its number in the gutter on the left
    let mut turn = f.lo.ceil();
    while turn <= f.hi {
        let y = f.y(turn) as i32;
        c.rect(GX + 1, y, GW - 2, 1, if turn == 0.0 { kit::TICK } else { kit::LINE2 });
        if y - 7 > geo.gy && y + 7 < geo.gy + geo.gh - 16 {
            kit::text(c, &plain(turn), GX + PLOT_L as i32 - 8, y + 5, Face::R14, kit::DIM, 1, 0.0);
        }
        turn += 1.0;
    }
    // a number on every beat along the bottom (beats from the start of the pattern)
    for b in 0..=beats {
        let x = f.x(b as f32) as i32;
        kit::text(c, &format!("{b}"), x, geo.gy + geo.gh - 4, Face::R14, kit::DIM, 0, 0.0);
    }
    if let Some((a, b)) = v.range {
        let (xa, xb) = (f.x(a) as i32, f.x(b) as i32);
        c.rect_a(xa, geo.gy + 1, (xb - xa).max(1), geo.gh - 2, kit::INK, 0.1);
        c.rect(xa, geo.gy + 1, 1, geo.gh - 2, kit::SOFT);
        c.rect(xb, geo.gy + 1, 1, geo.gh - 2, kit::SOFT);
    }
    let x0 = f.x(0.0) as i32;
    let cols = (f.x(f.len) as i32 - x0).max(1);
    // the ghost: the humanised curve, translucent
    if let Some(g) = v.ghost {
        let ys: Vec<f32> = (0..=cols).map(|i| f.y(g.pos(i as f32 / cols as f32 * f.len))).collect();
        curve(c, geo, x0, &ys, 3.0, accent(), 0.4);
    }
    // the curve as drawn
    let r = Rendered::grid(v.pat);
    let ys: Vec<f32> = (0..=cols).map(|i| f.y(r.pos_grid(i as f32 / cols as f32 * f.len))).collect();
    curve(c, geo, x0, &ys, 2.5, accent(), 1.0);
    if v.trace.len() > 1 {
        let last = (v.trace.len() - 1) as f32 * v.trace_step;
        let n = ((f.x(last) - x0 as f32) as i32).max(1);
        let ys: Vec<f32> = (0..=n)
            .map(|i| {
                let k = (i as f32 / n as f32 * (v.trace.len() - 1) as f32).min((v.trace.len() - 1) as f32);
                let (a, b) = (k.floor() as usize, (k.floor() as usize + 1).min(v.trace.len() - 1));
                f.y(v.trace[a].0 + (v.trace[b].0 - v.trace[a].0) * (k - a as f32))
            })
            .collect();
        curve(c, geo, x0, &ys, 2.0, kit::INK, 1.0);
    }
    for (i, n) in v.pat.nodes.iter().enumerate() {
        let (x, y) = (f.x(n.t), f.y(n.p));
        let sel = v.sel_node == Some(i);
        c.circle(x, y, 7.0, kit::INK);
        c.circle(x, y, 5.0, if sel { accent() } else { 0x000000 });
        if !n.smooth && i + 1 < v.pat.nodes.len() {
            // a straight segment: a small tick under its node
            c.rect(x as i32 - 3, y as i32 + 10, 7, 1, kit::DIM);
        }
    }
    // the value (turns) of each turning point, once for each value: the top of a push, the foot of a spin back
    let mut said: Vec<f32> = Vec::new();
    let n = v.pat.nodes.len();
    for (i, nd) in v.pat.nodes.iter().enumerate() {
        let (prev, next) = (if i > 0 { Some(v.pat.nodes[i - 1].p) } else { None }, v.pat.nodes.get(i + 1).map(|x| x.p));
        // a turning point is also a flat top or foot of two nodes at the same value (BACKSPIN-FORWARD's 1.4 turns)
        let top = prev.map_or(true, |a| nd.p >= a - 1e-4) && next.map_or(true, |b| nd.p >= b - 1e-4) && (prev.map_or(true, |a| nd.p > a + 1e-4) || next.map_or(true, |b| nd.p > b + 1e-4));
        let foot = prev.map_or(true, |a| nd.p <= a + 1e-4) && next.map_or(true, |b| nd.p <= b + 1e-4) && (prev.map_or(true, |a| nd.p < a - 1e-4) || next.map_or(true, |b| nd.p < b - 1e-4));
        if (!top && !foot) || (i == 0 && n > 2) || (i + 1 == n && n > 2) || said.iter().any(|x| (x - nd.p).abs() < 0.005) {
            continue;
        }
        said.push(nd.p);
        let (x, y) = (f.x(nd.t), f.y(nd.p));
        let txt = plain(nd.p);
        let w = kit::width(&txt, Face::R14, 0.0);
        // a foot is labelled below it, or above it when it is too near the bottom of the graph for that
        let ly = if top || y as i32 + 22 >= geo.gy + geo.gh - 14 { y as i32 - 10 } else { y as i32 + 22 };
        if ly - 12 > geo.gy && ly < geo.gy + geo.gh - 14 {
            let lx = if x as i32 + 10 + w < GX + GW - 4 { x as i32 + 10 } else { x as i32 - 10 - w };
            kit::text(c, &txt, lx, ly, Face::R14, kit::INK, -1, 0.0);
        }
    }
    if let Some(ph) = v.playhead {
        let x = f.x(ph.clamp(0.0, f.len)) as i32;
        c.rect(x, geo.gy + 1, 2, geo.gh - 2, kit::INK);
        if let Some((ideal, real)) = v.actual {
            // where the platter really is, beside the curve: a ring round the playhead's dot. It has a black halo so it
            // reads on the white playhead even when the platter is on the curve (a small lag is a ring on the dot).
            let (yi, yr) = (f.y(ideal), f.y(real).clamp(geo.gy as f32 + 4.0, (geo.gy + geo.gh) as f32 - 4.0));
            if (yr - yi).abs() > 9.0 {
                c.rect(x + 1, yi.min(yr) as i32, 1, (yr - yi).abs() as i32, kit::INK);
            }
            c.ring(x as f32 + 1.0, yr, 9.5, 3.5, 0x000000);
            c.circle(x as f32 + 1.0, yi, 3.0, accent());
            c.ring(x as f32 + 1.0, yr, 8.0, 2.0, kit::INK);
        }
    }
    // what the graph says it is doing
    if v.lag {
        kit::tile(c, GX + 8, geo.gy + 8, 214, 24, 6.0, accent());
        kit::text(c, "MOTOR CAN'T KEEP UP", GX + 16, geo.gy + 25, Face::M14, 0x000000, -1, 1.5);
    } else if let Some(beat) = v.count_in {
        kit::text(c, "COUNT-IN", GX + GW / 2, geo.gy + geo.gh * 2 / 5, Face::R14, kit::DIM, 0, 3.0);
        kit::text(c, &format!("{beat}"), GX + GW / 2, geo.gy + geo.gh * 2 / 3, Face::C46, kit::INK, 0, 0.0);
    } else if v.rec && v.running {
        kit::tile(c, GX + 8, geo.gy + 8, 200, 24, 6.0, accent());
        kit::text(c, &format!("RECORDING PASS {}", v.rec_pass.unwrap_or(1)), GX + 16, geo.gy + 25, Face::M14, 0x000000, -1, 1.5);
    }
    // top right: how far the platter is from the curve
    if let Some(deg) = v.lag_deg {
        let t = format!("LAG {deg:.1} DEG");
        kit::text(c, &t, GX + GW - 8, geo.gy + 25, Face::R14, if v.lag { kit::INK } else { kit::DIM }, 1, 1.0);
    }
    // what a merge did: how many edits landed and every one that did not
    if let Some(lines) = v.merge_note {
        let shown = lines.len().min(5);
        let (bx, by, bw) = (GX + PLOT_L as i32 + 8, geo.gy + 36, 400);
        kit::tile(c, bx, by, bw, 8 + shown as i32 * 18, 6.0, kit::TILE);
        for (k, l) in lines.iter().take(shown).enumerate() {
            let more = k + 1 == shown && lines.len() > shown;
            let txt = if more { format!("AND {} MORE", lines.len() - shown + 1) } else { l.clone() };
            kit::text(c, &kit::clip(&txt, Face::R14, 0.5, bw - 16), bx + 8, by + 18 + k as i32 * 18, if k == 0 { Face::M14 } else { Face::R14 }, if k == 0 { kit::INK } else { accent() }, -1, 0.5);
        }
    }
    if v.pending {
        kit::text(c, "CHANGE ARRIVES AT THE NEXT LOOP", GX + GW / 2, geo.gy + geo.gh - 10, Face::R14, kit::SOFT, 0, 1.0);
    }
}

fn fader_lane(c: &mut Canvas, v: &View) {
    let f = v.frame;
    let geo = f.geo;
    c.rect(FX, geo.fy, FW, geo.fh, 0x000000);
    c.rect(FX, geo.fy, FW, 1, kit::LINE2);
    c.rect(FX, geo.fy + geo.fh - 1, FW, 1, kit::LINE2);
    for b in 0..=(f.len as i32) {
        let x = f.x(b as f32) as i32;
        c.rect(x, geo.fy + 1, 1, geo.fh - 2, if b % 4 == 0 { kit::TICK } else { kit::LINE2 });
    }
    kit::text(c, "FADER", FX + 6, geo.fy + 14, Face::R14, kit::DIM, -1, 1.5);
    // the gates sit under the label: the lane's lower 30 px at the full level
    let gate_h: f32 = (geo.fh - 24) as f32;
    for (i, g) in v.pat.gates.iter().enumerate() {
        let (xa, xb) = (f.x(g.t0), f.x(g.t1));
        let h = 6.0 + gate_h * g.level.clamp(0.0, 1.0);
        let (x, w) = (xa as i32, ((xb - xa) as i32).max(2));
        let sel = v.sel_gate == Some(i);
        c.rect(x, geo.fy + geo.fh - 4 - h as i32, w, h as i32, if sel { accent() } else { kit::SOFT });
        if g.attack > 0.0 || g.release > 0.0 {
            // the ramps: a notch of black over the corner where it is not fully open yet
            let (ra, rb) = ((g.attack / f.len * PLOT_W) as i32, (g.release / f.len * PLOT_W) as i32);
            // each ramp is a true triangle, so its slope is anti-aliased and not a stair of columns
            let top = (geo.fy + geo.fh - 4 - h as i32) as f32;
            if ra > 0 {
                let n = ra.min(w) as f32;
                let low = top + h * (1.0 - n / ra as f32);
                c.fill_poly(&[(x as f32, top), (x as f32 + n, top), (x as f32 + n, low), (x as f32, top + h)], 0x000000, 1.0);
            }
            if rb > 0 {
                let n = rb.min(w) as f32;
                let low = top + h * (1.0 - n / rb as f32);
                let r = (x + w) as f32;
                c.fill_poly(&[(r, top), (r - n, top), (r - n, low), (r, top + h)], 0x000000, 1.0);
            }
        }
    }
    // REC: where the fader has been so far this pass
    for (i, s) in v.trace.iter().enumerate() {
        if s.1 > 0.05 {
            let x = f.x(i as f32 * v.trace_step) as i32;
            let w = ((f.x((i + 1) as f32 * v.trace_step) as i32) - x).max(1);
            let h = 6.0 + gate_h * s.1.clamp(0.0, 1.0);
            c.rect(x, geo.fy + geo.fh - 4 - h as i32, w, h as i32, kit::INK);
        }
    }
    if let Some(ph) = v.playhead {
        c.rect(f.x(ph.clamp(0.0, f.len)) as i32, geo.fy + 1, 2, geo.fh - 2, kit::INK);
    }
    // the fader as the audio thread applies it now
    let lvl = v.fader_live.clamp(0.0, 1.0);
    c.rect(FX + FW - 14, geo.fy + 2, 12, geo.fh - 4, 0x000000);
    c.rect(FX + FW - 12, geo.fy + 6, 6, geo.fh - 12, kit::LINE2);
    c.rect(FX + FW - 12, geo.fy + geo.fh - 6 - ((geo.fh - 12) as f32 * lvl) as i32, 6, ((geo.fh - 12) as f32 * lvl) as i32, kit::INK);
}

fn humanise(c: &mut Canvas, v: &View) {
    for (k, name) in HUM_NAMES.iter().enumerate() {
        let x = HUM_X + k as i32 * HUM_W;
        let Some(h) = v.hum.get(k) else { continue };
        let (lab, val) = if v.hum_on { (kit::DIM, kit::INK) } else { (kit::OFF, kit::OFF) };
        kit::text(c, name, x + 6, HUM_Y + 15, Face::C14, lab, -1, 1.0);
        kit::text(c, &h.value, x + 6, HUM_Y + 32, Face::M14, val, -1, 0.5);
        let (bx, bw) = (x + 6, HUM_W - 14);
        c.rect(bx, HUM_Y + 40, bw, 1, kit::LINE2);
        let col = if v.hum_on { accent() } else { kit::OFF };
        if h.centred {
            let mid = bx + bw / 2;
            c.rect(mid, HUM_Y + 37, 1, 7, kit::TICK);
            let w = ((h.frac - 0.5).abs() * bw as f32) as i32;
            if w > 0 {
                c.rect(if h.frac >= 0.5 { mid } else { mid - w }, HUM_Y + 39, w, 3, col);
            }
        } else {
            let w = (h.frac.clamp(0.0, 1.0) * bw as f32) as i32;
            if w > 0 {
                c.rect(bx, HUM_Y + 39, w, 3, col);
            }
        }
    }
}

fn library_panel(c: &mut Canvas, v: &View) {
    kit::text(c, "LIBRARY", LIB_X + 4, 66, Face::R14, kit::DIM, -1, 2.5);
    let tw = LIB_W / 3;
    for k in 0..3 {
        let x = LIB_X + k as i32 * tw;
        let on = k as usize == v.lib_cat;
        let cx = x + if k == 2 { (LIB_W - 2 * tw) / 2 - 4 } else { tw / 2 };
        kit::text(c, library::CATEGORIES[k], cx, TAB_Y + 29, Face::C14, if on { accent() } else { kit::INK }, 0, 0.0);
        if on {
            c.rect(cx - 13, TAB_Y + 37, 26, 2, accent());
        }
    }
    c.rect(LIB_X, ROW_Y - 2, LIB_W, 1, kit::LINE);
    let list = library::of_category(v.lib_cat);
    for r in 0..LIB_ROWS {
        let Some(idx) = list.get(v.lib_scroll + r).copied() else { break };
        let e = &library::all()[idx];
        let y = ROW_Y + r as i32 * ROW_H;
        let sel = v.lib_sel == Some(idx);
        if sel {
            kit::tile(c, LIB_X, y + 2, LIB_W - 8, ROW_H - 4, 8.0, accent());
        }
        let ink = if sel { 0x000000 } else { kit::INK };
        kit::text(c, &kit::clip(e.name, Face::C14, 0.5, LIB_W - 18), LIB_X + 8, y + 22, Face::C14, ink, -1, 0.5);
        // the rating: five pips, filled up to its difficulty
        for k in 0..5u8 {
            let col = if k < e.difficulty { ink } else if sel { 0x5A1500 } else { kit::TICK };
            c.rect(LIB_X + 8 + k as i32 * 9, y + 31, 6, 6, col);
        }
        if !sel {
            c.rect(LIB_X + 8, y + ROW_H - 1, LIB_W - 24, 1, kit::LINE);
        }
    }
    // a thin scroll mark down the right
    let total = list.len().max(1);
    if total > LIB_ROWS {
        let (top, hgt) = (ROW_Y as f32, (LIB_ROWS as i32 * ROW_H) as f32);
        let bar = hgt * LIB_ROWS as f32 / total as f32;
        let at = top + (hgt - bar) * v.lib_scroll as f32 / (total - LIB_ROWS) as f32;
        c.rect(LIB_X + LIB_W - 4, ROW_Y, 1, hgt as i32, kit::LINE2);
        c.rect(LIB_X + LIB_W - 5, at as i32, 3, bar as i32, kit::DIM);
    }
    // the chosen one's description
    c.rect(LIB_X, DESC_Y - 4, LIB_W, 1, kit::LINE);
    if let (Some(live), Some(_)) = (v.live.as_ref(), v.lib_sel) {
        // the chosen technique is the one on the graph: its numbers as they are now, not the words written for its defaults
        for (k, (lab, val)) in live.iter().enumerate().take(3) {
            let y = DESC_Y + 14 + k as i32 * 17;
            let vw = kit::text(c, val, LIB_X + LIB_W - 10, y, Face::M14, kit::INK, 1, 0.0);
            kit::text(c, &kit::clip(lab, Face::R14, 0.0, LIB_W - 22 - vw), LIB_X + 4, y, Face::R14, kit::SOFT, -1, 0.0);
        }
    } else if let Some(i) = v.lib_sel {
        let e = &library::all()[i];
        for (k, line) in wrap(&e.description, Face::R14, 0.0, LIB_W - 8, 3).iter().enumerate() {
            kit::text(c, line, LIB_X + 4, DESC_Y + 14 + k as i32 * 17, Face::R14, kit::SOFT, -1, 0.0);
        }
    } else {
        kit::text(c, "TURN OR TAP TO CHOOSE", LIB_X + 4, DESC_Y + 14, Face::R14, kit::DIM, -1, 0.0);
    }
}

/// The adjust screen's six slots.
fn adjust_panel(c: &mut Canvas, slots: &[SlotView]) {
    c.rect(ADJ_X, ADJ_Y - 2, 560, 1, kit::LINE);
    for (s, sv) in slots.iter().enumerate().take(6) {
        let (x, y, w, _) = slot_rect(s);
        match sv.kind {
            SlotKind::None => {
                if !sv.label.is_empty() {
                    kit::text(c, &kit::clip(&sv.label, Face::R14, 1.0, w), x + 4, y + 28, Face::R14, kit::DIM, -1, 1.0);
                }
            }
            SlotKind::Tile => {
                let fill = if sv.on { accent() } else { kit::TILE };
                kit::tile(c, x, y, w, 44, 8.0, fill);
                let ink = if sv.on { 0x000000 } else if sv.enabled { kit::INK } else { kit::OFF };
                let face = if kit::width(&sv.label, Face::M14, 1.0) <= w - 16 { Face::M14 } else { Face::C14 };
                kit::text(c, &kit::clip(&sv.label, face, 1.0, w - 16), x + w / 2, y + 28, face, ink, 0, 1.0);
                if sv.focus {
                    c.rect(x + 8, y + 40, w - 16, 2, if sv.on { 0x000000 } else { accent() });
                }
            }
            SlotKind::Num => {
                let (lab, val) = if sv.enabled { (kit::DIM, kit::INK) } else { (kit::OFF, kit::OFF) };
                for (bx, glyph) in [(x, "-"), (x + w - ADJ_BTN, "+")] {
                    kit::tile(c, bx, y, ADJ_BTN, 44, 8.0, kit::TILE);
                    // a minus and a plus drawn as bars so they are big and clear whatever the font has
                    let (cx, cy) = (bx + ADJ_BTN / 2, y + 22);
                    let ink = if sv.enabled { kit::INK } else { kit::OFF };
                    c.rect(cx - 8, cy - 1, 16, 3, ink);
                    if glyph == "+" {
                        c.rect(cx - 1, cy - 8, 3, 16, ink);
                    }
                }
                let (mx, mw) = (x + ADJ_BTN + 8, w - 2 * ADJ_BTN - 16);
                kit::text(c, &kit::clip(&sv.label, Face::R14, 1.0, mw), mx + mw / 2, y + 17, Face::R14, if sv.focus { kit::INK } else { lab }, 0, 1.0);
                let face = if kit::width(&sv.value, Face::M14, 0.5) <= mw { Face::M14 } else { Face::C14 };
                kit::text(c, &kit::clip(&sv.value, face, 0.5, mw), mx + mw / 2, y + 36, face, if sv.focus && sv.enabled { accent() } else { val }, 0, 0.5);
                if let Some(fr) = sv.frac {
                    c.rect(mx, y + 42, mw, 1, kit::LINE2);
                    let col = if sv.enabled { if sv.focus { accent() } else { kit::DIM } } else { kit::OFF };
                    if sv.centred {
                        let mid = mx + mw / 2;
                        let wd = ((fr - 0.5).abs() * mw as f32) as i32;
                        if wd > 0 {
                            c.rect(if fr >= 0.5 { mid } else { mid - wd }, y + 41, wd, 3, col);
                        }
                    } else {
                        let wd = (fr.clamp(0.0, 1.0) * mw as f32) as i32;
                        if wd > 0 {
                            c.rect(mx, y + 41, wd, 3, col);
                        }
                    }
                }
            }
        }
    }
}

/// The whole play screen.
pub fn paint(c: &mut Canvas, v: &View) {
    c.fill(kit::BG);
    header(c, v);
    rail(c, v);
    tools(c, v);
    graph(c, v);
    fader_lane(c, v);
    match v.adj {
        Some(slots) => adjust_panel(c, slots),
        None => humanise(c, v),
    }
    library_panel(c, v);
    let _ = (W, H, mix(0, 0, 0.0));
}
