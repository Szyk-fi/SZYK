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

pub const HUM_NAMES: [&str; 6] = ["TIMING", "DRIFT", "PUSH", "FADER LAG", "GHOSTS", "TIRED HAND"];
pub const HUM_SETTINGS: [usize; 6] = [H_TIMING, H_DRIFT, H_PUSH, H_LAG, H_GHOST, H_TIRED];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HitId {
    Rec,
    Play,
    Menu,
    Rail(usize),
    Tool(usize),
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
    for k in 0..TOOLS {
        v.push(h(HitId::Tool(k), TOOL_X + k as i32 * TOOL_W, TOOL_Y, TOOL_W, TOOL_H));
    }
    v.push(h(HitId::Graph, GX, GY, GW, GH));
    v.push(h(HitId::Fader, FX, FY, FW, FH));
    for k in 0..6 {
        v.push(h(HitId::Hum(k), HUM_X + k as i32 * HUM_W, HUM_Y, HUM_W, HUM_H));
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
}

impl Frame {
    /// A frame for a pattern: at least -0.5..0.5 turns, wider to hold every node.
    pub fn of(p: &Pattern) -> Frame {
        let (mut lo, mut hi) = (-0.5f32, 0.5f32);
        for n in p.nodes.iter() {
            lo = lo.min(n.p - 0.125);
            hi = hi.max(n.p + 0.125);
        }
        // round out to eighths of a turn so the picture does not breathe as a node is dragged
        let r = |v: f32| (v * 8.0).round() / 8.0;
        Frame { len: p.len(), lo: r(lo), hi: r(hi).max(r(lo) + 0.5) }
    }
    pub fn x(&self, t: f32) -> f32 {
        GX as f32 + 6.0 + t / self.len * (GW as f32 - 12.0)
    }
    pub fn t(&self, x: f32) -> f32 {
        ((x - GX as f32 - 6.0) / (GW as f32 - 12.0) * self.len).clamp(0.0, self.len)
    }
    pub fn y(&self, p: f32) -> f32 {
        GY as f32 + 8.0 + (self.hi - p) / (self.hi - self.lo) * (GH as f32 - 16.0)
    }
    pub fn p(&self, y: f32) -> f32 {
        (self.hi - (y - GY as f32 - 8.0) / (GH as f32 - 16.0) * (self.hi - self.lo)).clamp(POS_MIN, POS_MAX)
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
fn curve(c: &mut Canvas, x0: i32, ys: &[f32], thick: f32, rgb: u32, alpha: f32) {
    for (i, w) in ys.windows(2).enumerate() {
        let (a, b) = (w[0].min(w[1]) - thick / 2.0, w[0].max(w[1]) + thick / 2.0);
        let x = x0 + i as i32;
        if x < GX || x >= GX + GW {
            continue;
        }
        let mut y = a.floor() as i32;
        while (y as f32) < b {
            if y >= GY && y < GY + GH {
                let cover = ((y as f32 + 1.0).min(b) - (y as f32).max(a)).clamp(0.0, 1.0);
                c.put(x, y, rgb, alpha * cover);
            }
            y += 1;
        }
    }
}

fn header(c: &mut Canvas, v: &View) {
    let x = 24 + kit::text(c, "ETCH", 24, 31, Face::C24, kit::INK, -1, 7.0) + 22;
    let room = MENU_X - 8 - x;
    if !v.armed {
        kit::text(c, &kit::clip("MIDI IS OFF: THE PADS AND HANDS ARE NOT PLAYED", Face::R14, 1.5, room), x, 30, Face::R14, kit::DIM, -1, 1.5);
    } else if !v.status.is_empty() {
        kit::text(c, &kit::clip(&v.status.to_uppercase(), Face::M14, 1.5, room), x, 30, Face::M14, kit::INK, -1, 1.5);
    } else {
        let sub = format!("{} BPM \u{b7} {} BAR{} \u{b7} {}", v.pat.bpm, v.pat.bars, if v.pat.bars == 1 { "" } else { "S" }, v.pat.name);
        kit::text(c, &kit::clip(&sub, Face::R14, 1.5, room), x, 30, Face::R14, kit::DIM, -1, 1.5);
    }
    kit::text(c, "MENU", MENU_X + MENU_W - 8, 29, Face::M14, kit::INK, 1, 2.5);
    // REC and PLAY: a flat tile each, filled red while it is what is going on
    let rec_on = v.rec && v.running;
    kit::tile(c, REC_X, 4, BTN_W - 4, 40, 10.0, if rec_on { ACCENT } else { kit::TILE });
    let ink = if rec_on { 0x000000 } else { kit::INK };
    c.circle(REC_X as f32 + 17.0, 24.0, 6.0, if rec_on { 0x000000 } else { ACCENT });
    kit::text(c, "REC", REC_X + 30, 30, Face::M14, ink, -1, 1.5);
    let play_on = v.running && !v.rec;
    kit::tile(c, PLAY_X, 4, BTN_W - 4, 40, 10.0, if play_on { ACCENT } else { kit::TILE });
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
        let col = if on { ACCENT } else { kit::INK };
        kit::text(c, MODE_NAMES[m], RAIL_X + 8, y + 33, Face::M14, col, -1, 1.5);
        if on {
            c.rect(RAIL_X + 8, y + 41, 28, 2, ACCENT);
        }
        if m + 1 < MODES {
            c.rect(RAIL_X + 8, y + RAIL_H - 1, 48, 1, kit::LINE);
        }
    }
    // the slot and the chain, below the rail (shown, not touched)
    let y = RAIL_Y + MODES as i32 * RAIL_H + 12;
    kit::text(c, "SLOT", RAIL_X + 8, y + 12, Face::R14, kit::DIM, -1, 1.5);
    kit::text(c, &format!("{:02}", v.slot + 1), RAIL_X + 8, y + 40, Face::C24, kit::INK, -1, 2.0);
    kit::text(c, "CHAIN", RAIL_X + 8, y + 72, Face::R14, if v.chain_on { kit::DIM } else { kit::OFF }, -1, 1.5);
    for k in 0..CHAIN {
        let (cx, cy) = (RAIL_X + 8 + (k as i32 % 2) * 28, y + 94 + (k as i32 / 2) * 24);
        let txt = if v.chain[k] == NO_SLOT { "-".to_string() } else { format!("{}", v.chain[k] + 1) };
        kit::text(c, &txt, cx, cy, Face::M14, if v.chain[k] == NO_SLOT || !v.chain_on { kit::OFF } else { kit::INK }, -1, 0.0);
    }
}

fn tools(c: &mut Canvas, v: &View) {
    for (k, t) in v.tools.iter().enumerate().take(TOOLS) {
        let x = TOOL_X + k as i32 * TOOL_W;
        kit::tile(c, x + 2, TOOL_Y, TOOL_W - 4, TOOL_H, 8.0, if t.on { ACCENT } else { kit::TILE });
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
    c.rect(GX, GY, GW, GH, 0x000000);
    c.rect(GX, GY, GW, 1, kit::LINE2);
    c.rect(GX, GY + GH - 1, GW, 1, kit::LINE2);
    // the beat grid: a line a beat, a brighter one at each bar, the snap grid between where it is coarse enough
    let beats = f.len as i32;
    for b in 0..=beats {
        let x = f.x(b as f32) as i32;
        c.rect(x, GY + 1, 1, GH - 2, if b % 4 == 0 { kit::TICK } else { kit::LINE2 });
        if b < beats && b % 4 == 0 {
            kit::text(c, &format!("{}", b / 4 + 1), x + 4, GY + 20, Face::R14, kit::DIM, -1, 0.0);
        }
    }
    // zero, and the whole turns
    let mut turn = f.lo.ceil();
    while turn <= f.hi {
        let y = f.y(turn) as i32;
        c.rect(GX + 1, y, GW - 2, 1, if turn == 0.0 { kit::TICK } else { kit::LINE2 });
        turn += 1.0;
    }
    if let Some((a, b)) = v.range {
        let (xa, xb) = (f.x(a) as i32, f.x(b) as i32);
        c.rect_a(xa, GY + 1, (xb - xa).max(1), GH - 2, kit::INK, 0.1);
        c.rect(xa, GY + 1, 1, GH - 2, kit::SOFT);
        c.rect(xb, GY + 1, 1, GH - 2, kit::SOFT);
    }
    let x0 = f.x(0.0) as i32;
    let cols = (f.x(f.len) as i32 - x0).max(1);
    // the ghost: the humanised curve, translucent
    if let Some(g) = v.ghost {
        let ys: Vec<f32> = (0..=cols).map(|i| f.y(g.pos(i as f32 / cols as f32 * f.len))).collect();
        curve(c, x0, &ys, 3.0, ACCENT, 0.4);
    }
    // the curve as drawn
    let r = Rendered::grid(v.pat);
    let ys: Vec<f32> = (0..=cols).map(|i| f.y(r.pos_grid(i as f32 / cols as f32 * f.len))).collect();
    curve(c, x0, &ys, 2.5, ACCENT, 1.0);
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
        curve(c, x0, &ys, 2.0, kit::INK, 1.0);
    }
    for (i, n) in v.pat.nodes.iter().enumerate() {
        let (x, y) = (f.x(n.t), f.y(n.p));
        let sel = v.sel_node == Some(i);
        c.circle(x, y, 7.0, kit::INK);
        c.circle(x, y, 5.0, if sel { ACCENT } else { 0x000000 });
        if !n.smooth && i + 1 < v.pat.nodes.len() {
            // a straight segment: a small tick under its node
            c.rect(x as i32 - 3, y as i32 + 10, 7, 1, kit::DIM);
        }
    }
    if let Some(ph) = v.playhead {
        let x = f.x(ph.clamp(0.0, f.len)) as i32;
        c.rect(x, GY + 1, 2, GH - 2, kit::INK);
        if let Some((ideal, real)) = v.actual {
            // where the platter really is, beside the curve: a ring on the playhead
            let (yi, yr) = (f.y(ideal), f.y(real).clamp(GY as f32 + 4.0, (GY + GH) as f32 - 4.0));
            c.circle(x as f32 + 1.0, yi, 3.0, ACCENT);
            c.ring(x as f32 + 1.0, yr, 7.0, 2.0, kit::INK);
            if (yr - yi).abs() > 9.0 {
                c.rect(x + 1, yi.min(yr) as i32, 1, (yr - yi).abs() as i32, kit::INK);
            }
        }
    }
    // what the graph says it is doing
    if v.lag {
        kit::tile(c, GX + 8, GY + 8, 214, 24, 6.0, ACCENT);
        kit::text(c, "MOTOR CAN'T KEEP UP", GX + 16, GY + 25, Face::M14, 0x000000, -1, 1.5);
    } else if let Some(beat) = v.count_in {
        kit::text(c, "COUNT-IN", GX + GW / 2, GY + 80, Face::R14, kit::DIM, 0, 3.0);
        kit::text(c, &format!("{beat}"), GX + GW / 2, GY + 140, Face::C46, kit::INK, 0, 0.0);
    } else if v.rec && v.running {
        kit::tile(c, GX + 8, GY + 8, 200, 24, 6.0, ACCENT);
        kit::text(c, &format!("RECORDING PASS {}", v.rec_pass.unwrap_or(1)), GX + 16, GY + 25, Face::M14, 0x000000, -1, 1.5);
    }
}

fn fader_lane(c: &mut Canvas, v: &View) {
    let f = v.frame;
    c.rect(FX, FY, FW, FH, 0x000000);
    c.rect(FX, FY, FW, 1, kit::LINE2);
    c.rect(FX, FY + FH - 1, FW, 1, kit::LINE2);
    for b in 0..=(f.len as i32) {
        let x = f.x(b as f32) as i32;
        c.rect(x, FY + 1, 1, FH - 2, if b % 4 == 0 { kit::TICK } else { kit::LINE2 });
    }
    kit::text(c, "FADER", FX + 6, FY + 14, Face::R14, kit::DIM, -1, 1.5);
    // the gates sit under the label: the lane's lower 30 px at the full level
    const GATE_H: f32 = 24.0;
    for (i, g) in v.pat.gates.iter().enumerate() {
        let (xa, xb) = (f.x(g.t0), f.x(g.t1));
        let h = 6.0 + GATE_H * g.level.clamp(0.0, 1.0);
        let (x, w) = (xa as i32, ((xb - xa) as i32).max(2));
        let sel = v.sel_gate == Some(i);
        c.rect(x, FY + FH - 4 - h as i32, w, h as i32, if sel { ACCENT } else { kit::SOFT });
        if g.attack > 0.0 || g.release > 0.0 {
            // the ramps: a notch of black over the corner where it is not fully open yet
            let (ra, rb) = ((g.attack / f.len * (FW as f32 - 12.0)) as i32, (g.release / f.len * (FW as f32 - 12.0)) as i32);
            for k in 0..ra.min(w) {
                let cut = ((1.0 - (k as f32 + 0.5) / ra as f32) * h) as i32;
                c.rect(x + k, FY + FH - 4 - h as i32, 1, cut, 0x000000);
            }
            for k in 0..rb.min(w) {
                let cut = ((1.0 - (k as f32 + 0.5) / rb as f32) * h) as i32;
                c.rect(x + w - 1 - k, FY + FH - 4 - h as i32, 1, cut, 0x000000);
            }
        }
    }
    // REC: where the fader has been so far this pass
    for (i, s) in v.trace.iter().enumerate() {
        if s.1 > 0.05 {
            let x = f.x(i as f32 * v.trace_step) as i32;
            let w = ((f.x((i + 1) as f32 * v.trace_step) as i32) - x).max(1);
            let h = 6.0 + GATE_H * s.1.clamp(0.0, 1.0);
            c.rect(x, FY + FH - 4 - h as i32, w, h as i32, kit::INK);
        }
    }
    if let Some(ph) = v.playhead {
        c.rect(f.x(ph.clamp(0.0, f.len)) as i32, FY + 1, 2, FH - 2, kit::INK);
    }
    // the fader as the audio thread applies it now
    let lvl = v.fader_live.clamp(0.0, 1.0);
    c.rect(FX + FW - 14, FY + 2, 12, FH - 4, 0x000000);
    c.rect(FX + FW - 12, FY + 6, 6, FH - 12, kit::LINE2);
    c.rect(FX + FW - 12, FY + FH - 6 - ((FH - 12) as f32 * lvl) as i32, 6, ((FH - 12) as f32 * lvl) as i32, kit::INK);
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
        let col = if v.hum_on { ACCENT } else { kit::OFF };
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
        kit::text(c, library::CATEGORIES[k], x + tw / 2, TAB_Y + 29, Face::M14, if on { ACCENT } else { kit::INK }, 0, 0.5);
        if on {
            c.rect(x + tw / 2 - 13, TAB_Y + 37, 26, 2, ACCENT);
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
            kit::tile(c, LIB_X, y + 2, LIB_W - 8, ROW_H - 4, 8.0, ACCENT);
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
    if let Some(i) = v.lib_sel {
        let e = &library::all()[i];
        for (k, line) in wrap(&e.description, Face::R14, 0.0, LIB_W - 8, 3).iter().enumerate() {
            kit::text(c, line, LIB_X + 4, DESC_Y + 14 + k as i32 * 17, Face::R14, kit::SOFT, -1, 0.0);
        }
    } else {
        kit::text(c, "TURN OR TAP TO CHOOSE", LIB_X + 4, DESC_Y + 14, Face::R14, kit::DIM, -1, 0.0);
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
    humanise(c, v);
    library_panel(c, v);
    let _ = (W, H, mix(0, 0, 0.0));
}
