//! The BENCH page (PARTS mode, milestone M6): a board seen two ways. SCHEMATIC draws it as symbols and wires, laid
//! out from the netlist (`schem.rs`): tap a symbol to select its part, drag to pan. LIST shows the same parts as rows.
//! Either way one field of the selected part is in focus at a time (a pin's node, the value, a pot's position, the
//! part's own wear) and - / + change it. The panel on the right is the bench's own instrument: the board runs there
//! against a test signal, and the scope shows its first probe. WRAP turns the board into a block of the patch,
//! under the name NAME gives it.
//!
//! The layout is data (`build`, `build_tray`, `schem::layout`), so the tests assert it. Everything here runs on the
//! UI thread; the audio thread only ever sees a board after WRAP, through the normal compile-and-hand-over.
use super::discrete::{self as d, starters, Board, Comp, El, Netlist, ELS};
use super::model::{Env, Wear};
use super::patch_view::{draw_glyph, Glyph};
use super::schem::{self, BOX, Schem};
use super::ui::*;
use crate::apps::pedalboard::canvas::{mix, Canvas};

/// Part rows on screen at once in the LIST view.
pub const BENCH_ROWS: usize = 4;
/// The steps of ZOOM (FIT is the scale under them that shows the whole board).
pub const ZOOMS: [f32; 5] = [0.35, 0.5, 0.75, 1.0, 1.5];
/// The window the schematic (or the list) is seen through.
pub const BENCH_VIEW: Rect = Rect::new(8, 68, 480, 232);
/// The instrument panel on the right, and the scope inside it.
pub const BENCH_SIDE: Rect = Rect::new(496, 68, 296, 232);
pub const BENCH_SCOPE: Rect = Rect::new(506, 138, 276, 124);
const BAR1: i32 = 308;
const BAR2: i32 = 364;
const BAR_H: i32 = 48;
/// Where the one line of status under the bars is drawn, and how wide it may be (the complexity bar is right of it).
pub const BENCH_STATUS_Y: i32 = 422;
pub const BENCH_STATUS_W: i32 = 616;
/// The solder mask the board sits on.
pub const MASK: u32 = 0x0F2A1C;
pub const MASK_HI: u32 = 0x17402B;
pub const COPPER: u32 = 0x8A6A3A;
/// The bench's test signals (what goes into IN A; GATE is high except in the last one, where it opens mid-way).
pub const SIGNALS: [&str; 4] = ["SINE 220", "SINE 2K", "SQUARE 110", "GATE STEP"];
/// Samples the bench runs per picture, and how many of them (the last ones) the scope shows.
pub const BENCH_RUN: usize = 960;
pub const BENCH_SHOW: usize = 480;
/// A wrapped block's name: this many characters from this alphabet.
pub const NAME_LEN: usize = 10;
pub const NAME_CHARS: &str = " ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-";

/// The BENCH page's zones without the tabs, in the LIST view: four part rows and two bars.
pub fn build() -> Vec<(Hit, Rect)> {
    let mut z = Vec::new();
    for i in 0..BENCH_ROWS {
        z.push((Hit::BPart(i), Rect::new(8, 68 + i as i32 * 56, 480, 48)));
    }
    z.extend(bars());
    z
}
/// The same in the SCHEMATIC view: the schematic's window is one zone (a tap picks the symbol under it, a drag pans).
pub fn build_schem() -> Vec<(Hit, Rect)> {
    let mut z = vec![(Hit::BSchem, BENCH_VIEW)];
    z.extend(bars());
    z
}
fn bars() -> Vec<(Hit, Rect)> {
    vec![
        (Hit::BUp, Rect::new(8, BAR1, 56, BAR_H)),
        (Hit::BDown, Rect::new(72, BAR1, 56, BAR_H)),
        (Hit::BAdd, Rect::new(136, BAR1, 96, BAR_H)),
        (Hit::BDel, Rect::new(240, BAR1, 120, BAR_H)),
        (Hit::BField, Rect::new(368, BAR1, 216, BAR_H)),
        (Hit::BMinus, Rect::new(592, BAR1, 72, BAR_H)),
        (Hit::BPlus, Rect::new(672, BAR1, 72, BAR_H)),
        (Hit::BStarterPrev, Rect::new(8, BAR2, 80, BAR_H)),
        (Hit::BStarterNext, Rect::new(96, BAR2, 80, BAR_H)),
        (Hit::BSignal, Rect::new(184, BAR2, 136, BAR_H)),
        (Hit::BName, Rect::new(328, BAR2, 80, BAR_H)),
        (Hit::BView, Rect::new(416, BAR2, 88, BAR_H)),
        (Hit::BWrap, Rect::new(512, BAR2, 80, BAR_H)),
        (Hit::BFit, Rect::new(600, BAR2, 64, BAR_H)),
        (Hit::BZoomOut, Rect::new(672, BAR2, 56, BAR_H)),
        (Hit::BZoomIn, Rect::new(736, BAR2, 56, BAR_H)),
    ]
}
/// The parts tray: every kind of part as a tile, over the board.
pub fn build_tray() -> Vec<(Hit, Rect)> {
    let mut z: Vec<(Hit, Rect)> = (0..ELS.len()).map(|i| (Hit::BPick(i), Rect::new(8 + (i as i32 % 6) * 132, 68 + (i as i32 / 6) * 66, 124, 58))).collect();
    z.push((Hit::BPickCancel, Rect::new(656, BAR1, 136, BAR_H)));
    z
}

/// A value with an engineering suffix, as the rows show it: 4.7K, 10N, 500UA.
pub fn value_text(c: &Comp) -> String {
    let (_, _, hi, unit) = c.el.value();
    if hi <= 0.0 {
        return String::new();
    }
    let short = |x: f32| if x >= 100.0 { format!("{x:.0}") } else if x >= 10.0 { format!("{x:.1}").trim_end_matches(".0").to_string() } else { format!("{x:.2}").trim_end_matches('0').trim_end_matches('.').to_string() };
    let v = c.value;
    let body = match unit {
        "OHM" if v >= 1e6 => format!("{}MEG", short(v / 1e6)),
        "OHM" if v >= 1e3 => format!("{}K", short(v / 1e3)),
        "OHM" => short(v),
        "F" if v >= 1e-6 => format!("{}U", short(v * 1e6)),
        "F" if v >= 1e-9 => format!("{}N", short(v * 1e9)),
        "F" => format!("{}P", short(v * 1e12)),
        "A" if v >= 1e-3 => format!("{}MA", short(v * 1e3)),
        "A" => format!("{}UA", short(v * 1e6)),
        _ => format!("{}V", short(v)),
    };
    if c.el == El::Pot {
        format!("{body} @{:.0}%", c.pos * 100.0)
    } else {
        body
    }
}

/// The picture of a kind of part on a tile or a row (the PATCH page's glyph set is reused).
pub fn part_glyph(el: El) -> Glyph {
    match el {
        El::R => Glyph::Noise,
        El::Pot => Glyph::Fold,
        El::CFilm | El::CCeramic | El::CElectro => Glyph::Echo,
        El::DSi | El::DSchottky | El::DGe | El::DLed | El::DZener => Glyph::Amp,
        El::Npn | El::Pnp | El::Jfet => Glyph::Cross,
        El::Ota | El::OpAmp | El::Comparator => Glyph::Chip,
        El::Switch => Glyph::Steps,
        El::Probe => Glyph::Out,
    }
}

/// The colour of a part on the schematic for its wear: teal when new, amber when worn out (the wear is also a
/// number on the part's row and in its WEAR field, so colour is not the only carrier).
pub fn wear_tint(wear: f32) -> u32 {
    mix(TEAL, AMBER, wear.clamp(0.0, 1.0))
}

pub struct Bench {
    pub net: Netlist,
    pub sel: usize,
    /// the field of the selected part that - / + change: a pin, then the value, then (a pot) its position, then its wear
    pub field: usize,
    pub scroll: usize,
    pub adding: bool,
    /// the tile of the tray the hardware keys point at
    pub tray_sel: usize,
    pub confirm_del: bool,
    pub starter: usize,
    pub signal: usize,
    /// a wear of its own for each part of the board (`None`: it follows AGE)
    pub wear: Vec<Option<f32>>,
    pub msg: String,
    /// SCHEMATIC (true) or LIST
    pub schematic: bool,
    /// how far the schematic is panned, in its own pixels
    pub pan: (i32, i32),
    /// the schematic's scale; `None` is FIT: the whole board in the window (never larger than life)
    pub zoom: Option<f32>,
    drag: Option<(f32, f32)>,
    /// the part a finger holds: a drag moves it to another lane instead of panning
    grab: Option<usize>,
    /// where each part stands in the stack of lanes, by hand (empty: the board's order)
    pub lane_key: Vec<f32>,
    /// NAME is on: - / + change a letter of the board's name, FIELD steps to the next letter
    pub naming: bool,
    pub name_at: usize,
    view: Option<Board>,
    stale: bool,
    /// why the board did not compile when the bench last tried, in words
    broken: Option<String>,
    /// what the scope shows: the first probe over the last `BENCH_SHOW` samples, and its peak
    pub trace: Vec<f32>,
    pub peak: f32,
}

impl Default for Bench {
    fn default() -> Self {
        Bench::new()
    }
}

impl Bench {
    pub fn new() -> Bench {
        let net = starters::build(0);
        Bench {
            wear: vec![None; net.comps.len()],
            net,
            sel: 0,
            field: 0,
            scroll: 0,
            adding: false,
            tray_sel: 0,
            confirm_del: false,
            starter: 0,
            signal: 0,
            msg: String::new(),
            schematic: true,
            pan: (0, 0),
            zoom: None,
            drag: None,
            grab: None,
            lane_key: Vec::new(),
            naming: false,
            name_at: 0,
            view: None,
            stale: true,
            broken: None,
            trace: Vec::with_capacity(BENCH_SHOW),
            peak: 0.0,
        }
    }
    pub fn load_starter(&mut self, i: usize) {
        self.starter = i % starters::NAMES.len();
        self.zoom = None;
        self.net = starters::build(self.starter);
        self.lane_key.clear();
        self.wear = vec![None; self.net.comps.len()];
        (self.sel, self.field, self.scroll, self.stale, self.adding, self.confirm_del, self.naming, self.pan) = (0, 0, 0, true, false, false, false, (0, 0));
        self.msg = format!("{}: {}", starters::NAMES[self.starter], starters::LESSONS[self.starter]).to_uppercase();
    }
    pub fn zones(&self) -> Vec<(Hit, Rect)> {
        if self.adding {
            build_tray()
        } else if self.schematic {
            build_schem()
        } else {
            build().into_iter().filter(|(h, _)| !matches!(h, Hit::BPart(i) if self.scroll + i >= self.net.comps.len())).collect()
        }
    }
    fn part(&self) -> Option<&Comp> {
        self.net.comps.get(self.sel)
    }
    /// The board's schematic.
    pub fn schem(&self) -> Schem {
        schem::layout_keyed(&self.net, &self.lane_key)
    }
    /// How many fields the selected part has: its pins, its value if it has one, a pot's position, its wear.
    pub fn fields(&self) -> usize {
        self.part().map_or(0, |c| c.el.pins().len() + (c.el.value().2 > 0.0) as usize + (c.el == El::Pot) as usize + (c.el != El::Probe) as usize)
    }
    /// What the field in focus is and holds, e.g. `PIN A ON N1`, `VALUE 10K`, `TURN 50%`, `WEAR AGE`; with NAME on,
    /// the board's name and the letter in focus.
    pub fn field_text(&self) -> String {
        if self.naming {
            return format!("NAME {} ({})", self.name_padded().replace(' ', "_"), self.name_at + 1);
        }
        let Some(c) = self.part() else { return "NO PART".into() };
        let pins = c.el.pins();
        let has_value = c.el.value().2 > 0.0;
        let mut k = self.field;
        if k < pins.len() {
            return format!("PIN {} ON {}", pins[k], d::node_name(c.n[k]));
        }
        k -= pins.len();
        if has_value && k == 0 {
            return format!("VALUE {}", value_text(&Comp { el: if c.el == El::Pot { El::R } else { c.el }, ..*c }));
        }
        k -= has_value as usize;
        if c.el == El::Pot && k == 0 {
            return format!("TURN {:.0}%", c.pos * 100.0);
        }
        match self.wear[self.sel] {
            Some(w) => format!("WEAR {:.0}%", w * 100.0),
            None => "WEAR AGE".to_string(),
        }
    }
    fn name_padded(&self) -> String {
        let mut s: String = self.net.name.chars().filter(|c| NAME_CHARS.contains(*c)).take(NAME_LEN).collect();
        while s.chars().count() < NAME_LEN {
            s.push(' ');
        }
        s
    }
    /// The name a wrapped block of this board carries on its card.
    pub fn name(&self) -> String {
        self.net.name.trim().to_string()
    }
    pub fn select(&mut self, i: usize) {
        if self.net.comps.is_empty() {
            (self.sel, self.scroll, self.field) = (0, 0, 0);
            return;
        }
        self.sel = i.min(self.net.comps.len() - 1);
        self.field = self.field.min(self.fields().saturating_sub(1));
        self.confirm_del = false;
        // the list follows the selection
        if self.sel < self.scroll {
            self.scroll = self.sel;
        } else if self.sel >= self.scroll + BENCH_ROWS {
            self.scroll = self.sel + 1 - BENCH_ROWS;
        }
        self.scroll = self.scroll.min(self.net.comps.len().saturating_sub(BENCH_ROWS));
        self.reveal();
    }
    /// The scale that shows the whole sheet in the window, never larger than life.
    pub fn fit_scale(sch: &Schem) -> f32 {
        ((BENCH_VIEW.w - 6) as f32 / sch.w.max(1) as f32).min((BENCH_VIEW.h - 6) as f32 / sch.h.max(1) as f32).min(1.0)
    }
    /// The scale the schematic is drawn at now.
    pub fn scale(&self, sch: &Schem) -> f32 {
        self.zoom.unwrap_or_else(|| Bench::fit_scale(sch))
    }
    /// ZOOM + / -: the next step up or down; a step that would be at or under FIT is FIT.
    pub fn zoom_step(&mut self, by: i32) {
        let sch = self.schem();
        let (fit, now) = (Bench::fit_scale(&sch), self.scale(&sch));
        let next = if by > 0 { ZOOMS.iter().copied().find(|z| *z > now + 0.01) } else { ZOOMS.iter().rev().copied().find(|z| *z < now - 0.01) };
        self.zoom = match next {
            Some(z) if z > fit + 0.01 => Some(z),
            Some(_) => None,
            None if by < 0 => None,
            None => self.zoom,
        };
        self.reveal();
    }
    /// Where the sheet's corner is on the screen: the window's corner less the pan, and a sheet smaller than the
    /// window sits in its middle.
    fn origin(&self, sch: &Schem) -> (f32, f32) {
        let k = self.scale(sch);
        let v = BENCH_VIEW;
        let mid = |room: i32, size: i32| ((room as f32 - size as f32 * k) * 0.5).max(0.0);
        (v.x as f32 + mid(v.w, sch.w) - self.pan.0 as f32, v.y as f32 + mid(v.h, sch.h) - self.pan.1 as f32)
    }
    /// The box of a part's symbol on the screen, at the scale and pan of now.
    pub fn sym_screen(&self, comp: usize) -> Option<(f32, f32, f32, f32)> {
        let sch = self.schem();
        let (k, o) = (self.scale(&sch), self.origin(&sch));
        sch.sym(comp).map(|s| {
            let r = s.rect();
            (o.0 + r.x as f32 * k, o.1 + r.y as f32 * k, r.w as f32 * k, r.h as f32 * k)
        })
    }
    /// Pans the schematic as little as needed for the selected part's symbol to be in the window, clear of its edge.
    pub fn reveal(&mut self) {
        let sch = self.schem();
        let k = self.scale(&sch);
        if let Some(s) = sch.sym(self.sel) {
            let (r, m) = (s.rect(), 12.0);
            let (x0, y0, x1, y1) = (r.x as f32 * k - m, r.y as f32 * k - m, (r.x + r.w) as f32 * k + m, (r.y + r.h) as f32 * k + m);
            self.pan.0 = self.pan.0.min(x0.floor() as i32).max(x1.ceil() as i32 - BENCH_VIEW.w);
            self.pan.1 = self.pan.1.min(y0.floor() as i32).max(y1.ceil() as i32 - BENCH_VIEW.h);
        }
        self.clamp_pan(&sch);
    }
    fn clamp_pan(&mut self, sch: &Schem) {
        let k = self.scale(sch);
        self.pan.0 = self.pan.0.clamp(0, ((sch.w as f32 * k).ceil() as i32 - BENCH_VIEW.w).max(0));
        self.pan.1 = self.pan.1.clamp(0, ((sch.h as f32 * k).ceil() as i32 - BENCH_VIEW.h).max(0));
    }
    /// A finger down on the schematic: the nearest symbol within a finger's reach (24 px on the screen at least, so a
    /// small symbol is still a 48 px target) is selected, and a drag from here pans.
    pub fn schem_down(&mut self, x: f32, y: f32) {
        let sch = self.schem();
        self.clamp_pan(&sch);
        let (k, o) = (self.scale(&sch), self.origin(&sch));
        let reach = (BOX as f32 * 0.5 * k).max(24.0);
        let far = |s: &schem::Sym| (o.0 + s.cx as f32 * k - x).abs().max((o.1 + s.cy as f32 * k - y).abs());
        let near = sch.syms.iter().filter(|s| far(s) <= reach).min_by(|a, b| far(a).total_cmp(&far(b))).map(|s| s.comp);
        self.grab = None;
        if let Some(c) = near {
            // a finger that lands on the part already chosen takes hold of it (if it has a lane to be moved in)
            if c == self.sel && sch.lanes.iter().any(|l| l.0 == c) && self.net.comps.len() > 1 {
                self.grab = Some(c);
            }
            self.select(c);
        }
        self.drag = Some((x, y));
    }
    /// Returns true while a drag on the schematic is going on (the move was used).
    pub fn schem_move(&mut self, x: f32, y: f32) -> bool {
        let Some((fx, fy)) = self.drag else { return false };
        if let Some(c) = self.grab {
            self.carry(c, y);
            self.drag = Some((x, y));
            return true;
        }
        self.pan.0 -= (x - fx) as i32;
        self.pan.1 -= (y - fy) as i32;
        self.drag = Some((x, y));
        let sch = self.schem();
        self.clamp_pan(&sch);
        true
    }
    /// Puts part `c` in the lane under the finger at screen height `y`: the other parts keep their order.
    fn carry(&mut self, c: usize, y: f32) {
        let sch = self.schem();
        let (k, o) = (self.scale(&sch), self.origin(&sch));
        let at = (y - o.1) / k;
        let mut order: Vec<usize> = sch.lanes.iter().map(|l| l.0).filter(|p| *p != c).collect();
        let slot = sch.lanes.iter().filter(|l| l.0 != c && ((l.1 + l.2) / 2) as f32 <= at).count();
        order.insert(slot.min(order.len()), c);
        if self.lane_key.len() != self.net.comps.len() {
            self.lane_key = (0..self.net.comps.len()).map(|i| i as f32).collect();
        }
        for (rank, p) in order.iter().enumerate() {
            self.lane_key[*p] = rank as f32;
        }
        self.reveal();
    }
    pub fn schem_up(&mut self) {
        self.drag = None;
        self.grab = None;
    }
    /// True while a finger holds a part to move it.
    pub fn holding(&self) -> bool {
        self.grab.is_some()
    }
    pub fn move_sel(&mut self, by: i32) {
        let n = self.net.comps.len() as i32;
        if n > 0 {
            self.select((self.sel as i32 + by).rem_euclid(n) as usize);
        }
    }
    /// The hardware keys in the tray: the tile pointed at.
    pub fn tray_move(&mut self, by: i32) {
        self.tray_sel = (self.tray_sel as i32 + by).rem_euclid(ELS.len() as i32) as usize;
    }
    pub fn next_field(&mut self) {
        if self.naming {
            self.name_at = (self.name_at + 1) % NAME_LEN;
        } else if self.fields() > 0 {
            self.field = (self.field + 1) % self.fields();
        }
    }
    /// - / + (and K2): the node of the pin in focus, the value, the pot's position or the part's wear; with NAME
    /// on, the letter in focus. `age` is the global AGE in force (where a part's own wear starts from).
    pub fn step_field(&mut self, by: i32, fine: bool, age: f32) {
        if self.naming {
            let mut name: Vec<char> = self.name_padded().chars().collect();
            let abc: Vec<char> = NAME_CHARS.chars().collect();
            let at = abc.iter().position(|c| *c == name[self.name_at]).unwrap_or(0) as i32;
            name[self.name_at] = abc[(at + by).rem_euclid(abc.len() as i32) as usize];
            self.net.name = name.into_iter().collect::<String>().trim_end().to_string();
            return;
        }
        let top = self.net.top_node();
        let Some(c) = self.net.comps.get_mut(self.sel) else { return };
        let pins = c.el.pins().len();
        let (_, lo, hi, _) = c.el.value();
        let mut k = self.field;
        self.msg.clear();
        self.stale = true;
        if k < pins {
            // one node past the highest in use can always be reached: that is how a new node is made
            let limit = (top as i32 + 2).min(d::MAX_NODES as i32);
            c.n[k] = (c.n[k] as i32 + by).rem_euclid(limit) as u8;
            self.reveal();
            return;
        }
        k -= pins;
        if hi > 0.0 && k == 0 {
            c.value = (c.value * 10f32.powf(by as f32 / if fine { 24.0 } else { 6.0 })).clamp(lo, hi);
            return;
        }
        k -= (hi > 0.0) as usize;
        if c.el == El::Pot && k == 0 {
            c.pos = (c.pos + by as f32 * if fine { 0.01 } else { 0.05 }).clamp(0.0, 1.0);
            return;
        }
        if c.el != El::Probe {
            // the part's own wear; below zero it follows AGE again
            let next = self.wear[self.sel].unwrap_or(age) + by as f32 * if fine { 0.01 } else { 0.1 };
            self.wear[self.sel] = if next < -1e-6 { None } else { Some(next.clamp(0.0, 1.0)) };
        }
    }
    pub fn add(&mut self, el: El) {
        self.adding = false;
        self.naming = false;
        if self.net.comps.len() >= d::MAX_PARTS {
            self.msg = format!("THE BOARD IS FULL: {} PARTS", d::MAX_PARTS);
            return;
        }
        // a new part arrives with its first pin on a new node and the rest on ground; a probe goes on the last node
        let top = self.net.top_node();
        let fresh = if (top as usize) + 1 < d::MAX_NODES { top + 1 } else { d::GND };
        let c = if el == El::Probe { Comp::new(el, &[top.max(d::FIRST_FREE)]) } else { Comp::new(el, &[fresh]) };
        self.net.add(c);
        if self.lane_key.len() + 1 == self.net.comps.len() && !self.lane_key.is_empty() {
            let last = self.lane_key.iter().copied().fold(0.0f32, f32::max);
            self.lane_key.push(last + 1.0);
        } else {
            self.lane_key.clear();
        }
        self.wear.push(None);
        self.field = 0;
        self.stale = true;
        self.msg.clear();
        self.select(self.net.comps.len() - 1);
    }
    /// DELETE: the first call asks, the second removes the selected part.
    pub fn delete(&mut self) {
        if self.net.comps.is_empty() {
            return;
        }
        if !self.confirm_del {
            self.confirm_del = true;
            return;
        }
        if self.lane_key.len() == self.net.comps.len() {
            self.lane_key.remove(self.sel);
        } else {
            self.lane_key.clear();
        }
        self.net.comps.remove(self.sel);
        self.wear.remove(self.sel);
        self.confirm_del = false;
        self.stale = true;
        self.select(self.sel.saturating_sub(usize::from(self.sel >= self.net.comps.len())));
        let sch = self.schem();
        self.clamp_pan(&sch);
    }
    /// What the test signal puts on IN A, IN B and GATE at sample `n` of a run.
    pub fn signal_at(&self, n: usize) -> [f32; 3] {
        let t = n as f32 / 48_000.0;
        let s = |hz: f32| 5.0 * (std::f32::consts::TAU * hz * t).sin();
        match self.signal % SIGNALS.len() {
            0 => [s(220.0), 0.0, 10.0],
            1 => [s(2000.0), 0.0, 10.0],
            2 => [if (110.0 * t).fract() < 0.5 { 5.0 } else { -5.0 }, 0.0, 10.0],
            _ => [s(220.0), 0.0, if n >= BENCH_RUN - BENCH_SHOW / 2 { 10.0 } else { 0.0 }],
        }
    }
    /// The first fault that stops the board, in words; `None` when it runs.
    pub fn fault(&self) -> Option<String> {
        self.net.faults().first().map(|f| f.words(&self.net)).or_else(|| self.broken.clone().filter(|_| !self.stale))
    }
    /// Runs the board against the test signal for one picture's worth of samples (UI thread).
    pub fn simulate(&mut self, env: &Env, rise_k: f32) {
        if self.stale {
            self.stale = false;
            (self.view, self.broken) = match Board::compile(&self.net, env.serial, 0) {
                Ok(b) => (Some(b), None),
                Err(f) => (None, Some(f.words(&self.net))),
            };
        }
        self.trace.clear();
        self.peak = 0.0;
        let Some(mut b) = self.view.take() else { return };
        for i in 0..b.part_count() {
            let w = self.wear.get(b.part_comp(i)).copied().flatten();
            b.part_mut(i).wear = w.map_or(Wear::Inherit, Wear::Local);
        }
        if b.refresh(env, rise_k, 1.0, 48_000.0) {
            for n in 0..BENCH_RUN {
                let y = b.step(self.signal_at(n));
                if n >= BENCH_RUN - BENCH_SHOW {
                    self.trace.push(y[0]);
                    self.peak = self.peak.max(y[0].abs());
                }
            }
        }
        self.view = Some(b);
    }
    /// The voltage across the selected part in the bench's own run, if the board runs.
    pub fn across(&self) -> Option<f32> {
        self.view.as_ref().filter(|_| self.sel < self.net.comps.len()).map(|b| b.across(self.sel))
    }
    /// The wear in force of part `k` of the board at global AGE `age`: its own, or what AGE gives its kind.
    pub fn wear_of(&self, k: usize, age: f32) -> f32 {
        if let Some(w) = self.wear.get(k).copied().flatten() {
            return w;
        }
        let Some(b) = self.view.as_ref() else { return age };
        (0..b.part_count()).find(|i| b.part_comp(*i) == k).map_or(0.0, |i| super::model::Part { wear: Wear::Inherit, ..b.part(i) }.wear_eff(age))
    }

    fn paint_tray(&self, c: &mut Canvas, zs: &[(Hit, Rect)]) {
        c.rrect(4, 64, 792, 198, 4.0, BENCH);
        for (h, r) in zs {
            match h {
                Hit::BPick(i) => {
                    let (el, on) = (ELS[*i], *i == self.tray_sel);
                    Ui::panel(c, *r, if on { PANEL_HI } else { PANEL }, if on { GREEN } else { EDGE });
                    draw_glyph(c, part_glyph(el), r.x + 10, r.y + 9, TEAL);
                    Ui::text(c, el.name(), r.x + 36, r.y + 8, Size::Label, INK, -1);
                    Ui::text(c, &format!("{} PINS", el.pins().len()), r.x + 10, r.y + 32, Size::Label, DIM, -1);
                }
                Hit::BPickCancel => Ui::button(c, *r, "CANCEL", false),
                _ => {}
            }
        }
        Ui::text(c, "PICK THE PART TO ADD. IT ARRIVES ON A NEW NODE", 12, BENCH_STATUS_Y, Size::Label, DIM, -1);
    }

    /// The schematic, through its window: rails, wires, junctions, symbols tinted by wear, names.
    pub(super) fn paint_schem(&mut self, c: &mut Canvas, age: f32) {
        let v = BENCH_VIEW;
        c.rrect(v.x - 4, v.y - 4, v.w + 8, v.h + 8, 4.0, MASK);
        let sch = self.schem();
        self.clamp_pan(&sch);
        let (k, o) = (self.scale(&sch), self.origin(&sch));
        let words = k >= schem::TEXT_SCALE;
        let line_w = if k < 0.6 { 1.5 } else { 2.0 };
        let p = |q: (i32, i32)| (o.0 + q.0 as f32 * k, o.1 + q.1 as f32 * k);
        let inside = |x: i32, y: i32, w: i32, h: i32| x >= v.x && y >= v.y && x + w <= v.x + v.w && y + h <= v.y + v.h;
        for (y, node) in [(sch.rail_top, d::VPOS), (sch.rail_gnd, d::GND)] {
            schem::line_in(c, v, p((0, y)), p((sch.w, y)), line_w, COPPER);
            let at = p((4, y));
            let (tx, ty) = (at.0 as i32, at.1 as i32 + 3);
            let name = schem::rail_name(node);
            if words && inside(tx, ty, 8 * name.len() as i32, 16) {
                Ui::text(c, name, tx, ty, Size::Label, COPPER, -1);
            }
        }
        for w in &sch.wires {
            schem::line_in(c, v, p(w.a), p(w.b), line_w, if w.node <= d::VNEG { COPPER } else { DIM });
        }
        for dot in &sch.dots {
            let (x, y) = p(*dot);
            if inside(x as i32 - 4, y as i32 - 4, 8, 8) {
                c.circle(x, y, (3.5 * k).max(2.0), DIM);
            }
        }
        for t in &sch.tags {
            schem::draw_tag(c, v, t, p(t.at), k, COPPER);
        }
        // Under TEXT_SCALE the words are drawn only where they do not lie on a word already placed (16 px type, never
        // smaller); at or over it they all fit.
        let mut placed: Vec<(i32, i32, i32, i32)> = Vec::new();
        let mut room = |placed: &mut Vec<(i32, i32, i32, i32)>, x: i32, y: i32, w: i32| {
            let hit = placed.iter().any(|q| x < q.0 + q.2 + 2 && q.0 < x + w + 2 && y < q.1 + q.3 + 2 && q.1 < y + 16 + 2);
            if !hit {
                placed.push((x, y, w, 16));
            }
            !hit
        };
        for (node, x, y) in &sch.labels {
            let name = d::node_name(*node);
            // (the words keep their size: a label's right end stays where the layout put it)
            let right = p((x + 8 * name.len() as i32, *y));
            let (tx, ty) = (right.0 as i32 - 8 * name.len() as i32, right.1 as i32);
            let w = 8 * name.len() as i32;
            if inside(tx, ty, w, 16) && (words || room(&mut placed, tx, ty, w)) {
                Ui::text(c, &name, tx, ty, Size::Label, INK, -1);
            }
        }
        let mut probe = 0;
        for s in &sch.syms {
            if s.el == El::Probe {
                probe += 1;
            }
            let on = s.comp == self.sel;
            let col = if s.el == El::Probe { INK } else { wear_tint(self.wear_of(s.comp, age)) };
            if on {
                let r = s.rect();
                let (a, b) = (p((r.x - 3, r.y - 3)), p((r.x + r.w + 3, r.y + r.h + 3)));
                for (q, w) in [((a.0, a.1), (b.0, a.1)), ((b.0, a.1), (b.0, b.1)), ((b.0, b.1), (a.0, b.1)), ((a.0, b.1), (a.0, a.1))] {
                    schem::line_in(c, v, q, w, 2.0, GREEN);
                }
            }
            schem::draw_symbol(c, v, s.el, p((s.cx, s.cy)), k, s.turn, col, probe);
        }
        for (i, x, y) in &sch.names {
            let name = self.net.label(*i);
            let at = p((*x, *y));
            let (tx, ty) = (at.0 as i32, at.1 as i32);
            // (under TEXT_SCALE the selected part always keeps its name, the others where there is room)
            let w = 8 * name.len() as i32;
            if inside(tx, ty, w, 16) && (words || *i == self.sel || room(&mut placed, tx, ty, w)) {
                Ui::text(c, &name, tx, ty, Size::Label, if *i == self.sel { GREEN } else { DIM }, -1);
            }
        }
        if self.net.comps.is_empty() {
            Ui::text(c, "A BARE BOARD. TAP ADD", v.x + 16, v.y + 60, Size::Label, INK, -1);
        }
        // an arrowhead on each edge the sheet goes on behind: drag to see the rest
        let (mx, my) = (((sch.w as f32 * k).ceil() as i32 - v.w).max(0), ((sch.h as f32 * k).ceil() as i32 - v.h).max(0));
        let (cx, cy) = (v.x + v.w / 2, v.y + v.h / 2);
        let heads = [
            (self.pan.1 > 0, [(cx - 9, v.y + 12), (cx, v.y + 4), (cx + 9, v.y + 12)]),
            (self.pan.1 < my, [(cx - 9, v.y + v.h - 12), (cx, v.y + v.h - 4), (cx + 9, v.y + v.h - 12)]),
            (self.pan.0 > 0, [(v.x + 12, cy - 9), (v.x + 4, cy), (v.x + 12, cy + 9)]),
            (self.pan.0 < mx, [(v.x + v.w - 12, cy - 9), (v.x + v.w - 4, cy), (v.x + v.w - 12, cy + 9)]),
        ];
        for (_, h) in heads.iter().filter(|h| h.0) {
            let f = |q: (i32, i32)| (q.0 as f32, q.1 as f32);
            schem::line_in(c, v, f(h[0]), f(h[1]), 3.0, INK);
            schem::line_in(c, v, f(h[1]), f(h[2]), 3.0, INK);
        }
        // the scale, when it is not life size
        if k < 0.995 || k > 1.005 {
            let t = format!("{:.0}%", k * 100.0);
            Ui::text(c, &t, v.x + v.w - 6, v.y + 4, Size::Label, DIM, 1);
        }
    }
    fn paint_list(&self, c: &mut Canvas, zs: &[(Hit, Rect)]) {
        c.rrect(4, 64, 488, 224, 4.0, MASK);
        for (h, r) in zs {
            let Hit::BPart(i) = h else { continue };
            let k = self.scroll + i;
            let comp = self.net.comps[k];
            let on = k == self.sel;
            Ui::panel(c, *r, if on { MASK_HI } else { MASK }, if on { GREEN } else { COPPER });
            draw_glyph(c, part_glyph(comp.el), r.x + 12, r.y + 9, if on { GREEN } else { TEAL });
            Ui::text(c, &format!("{} {}", self.net.label(k), comp.el.name()), r.x + 44, r.y + 5, Size::Label, INK, -1);
            Ui::text(c, &value_text(&comp), r.x + r.w - 12, r.y + 5, Size::Label, INK, 1);
            Ui::text(c, &pins_text(&comp), r.x + 44, r.y + 26, Size::Label, DIM, -1);
            if comp.el != El::Probe {
                let w = self.wear[k];
                Ui::text(c, &w.map_or("AGE".to_string(), |w| format!("W {:.0}%", w * 100.0)), r.x + r.w - 12, r.y + 26, Size::Label, if w.is_some() { AMBER } else { DIM }, 1);
            }
        }
        if self.net.comps.is_empty() {
            Ui::text(c, "A BARE BOARD. TAP ADD", 24, 84, Size::Label, INK, -1);
        }
    }

    pub fn paint(&mut self, c: &mut Canvas, env: &Env, rise_k: f32, zs: &[(Hit, Rect)]) {
        if self.adding {
            self.paint_tray(c, zs);
            return;
        }
        self.simulate(env, rise_k);
        if self.schematic {
            self.paint_schem(c, env.age);
        } else {
            self.paint_list(c, zs);
        }
        for (h, r) in zs {
            match h {
                Hit::BUp => Ui::arrow(c, *r, "<", "PART", true),
                Hit::BDown => Ui::arrow(c, *r, ">", "PART", true),
                Hit::BAdd => Ui::button(c, *r, "ADD", false),
                Hit::BDel => {
                    if self.confirm_del {
                        Ui::panel(c, *r, PANEL_HI, AMBER);
                        Ui::text(c, "SURE?", r.x + r.w / 2, r.y + r.h / 2 - Size::Body.px() / 2, Size::Body, AMBER, 0);
                    } else {
                        Ui::button(c, *r, "DELETE", false)
                    }
                }
                Hit::BField => {
                    Ui::panel(c, *r, PANEL_HI, GREEN);
                    Ui::text(c, if self.naming { "LETTER (TAP FOR THE NEXT)" } else { "FIELD (TAP FOR THE NEXT)" }, r.x + 10, r.y + 5, Size::Label, DIM, -1);
                    Ui::text(c, &self.field_text(), r.x + 10, r.y + 26, Size::Label, INK, -1);
                }
                Hit::BMinus => Ui::button(c, *r, "-", false),
                Hit::BPlus => Ui::button(c, *r, "+", false),
                Hit::BStarterPrev => Ui::arrow(c, *r, "<", "BOARD", true),
                Hit::BStarterNext => Ui::arrow(c, *r, ">", "BOARD", true),
                Hit::BFit => Ui::button(c, *r, "FIT", self.schematic && self.zoom.is_none()),
                Hit::BZoomOut => Ui::arrow(c, *r, "-", "ZOOM", self.schematic),
                Hit::BZoomIn => Ui::arrow(c, *r, "+", "ZOOM", self.schematic),
                Hit::BSignal => {
                    Ui::panel(c, *r, PANEL, EDGE);
                    Ui::text(c, "TEST SIGNAL", r.x + 10, r.y + 5, Size::Label, DIM, -1);
                    Ui::text(c, SIGNALS[self.signal % SIGNALS.len()], r.x + 10, r.y + 26, Size::Label, INK, -1);
                }
                Hit::BName => Ui::button(c, *r, "NAME", self.naming),
                Hit::BView => Ui::button(c, *r, if self.schematic { "LIST" } else { "DRAWN" }, false),
                Hit::BWrap => Ui::button(c, *r, "WRAP", false),
                _ => {}
            }
        }
        if !self.net.comps.is_empty() {
            Ui::text(c, &format!("{}", self.sel + 1), 770, BAR1 + 6, Size::Label, DIM, 0);
            Ui::text(c, &format!("OF {}", self.net.comps.len()), 770, BAR1 + 26, Size::Label, DIM, 0);
        }
        // the instrument: what the selected part is doing, and the first probe on the scope
        let s = BENCH_SIDE;
        Ui::panel(c, s, BENCH, EDGE);
        let head = self.part().map_or("NO PART".to_string(), |p| format!("{} {} {}", self.net.label(self.sel), p.el.name(), value_text(p)));
        Ui::text(c, &head, s.x + 10, s.y + 6, Size::Label, INK, -1);
        Ui::text(c, &self.field_text(), s.x + 10, s.y + 26, Size::Label, GREEN, -1);
        let live = match self.across() {
            Some(v) => format!("ACROSS IT {v:+.3} V"),
            None => "NOT RUNNING".to_string(),
        };
        Ui::text(c, &live, s.x + 10, s.y + 46, Size::Label, DIM, -1);
        let r = BENCH_SCOPE;
        c.rect(r.x, r.y, r.w, r.h, 0x08120C);
        c.rect(r.x, r.y + r.h / 2, r.w, 1, EDGE);
        let span = self.peak.max(0.1);
        let at = |i: usize, v: f32| (r.x as f32 + i as f32 * (r.w - 1) as f32 / (BENCH_SHOW - 1) as f32, (r.y + r.h / 2) as f32 - v / span * (r.h as f32 * 0.5 - 4.0));
        for i in 1..self.trace.len() {
            let (a, b) = (at(i - 1, self.trace[i - 1]), at(i, self.trace[i]));
            c.line(a.0, a.1, b.0, b.1, 2.0, GREEN);
        }
        let foot = if self.net.comps.iter().any(|p| p.el == El::Probe) { format!("OUT 1 PEAK {:.2} V  10 MS", self.peak) } else { "NO PROBE ON THE BOARD".to_string() };
        Ui::text(c, &foot, s.x + 10, s.y + s.h - 24, Size::Label, DIM, -1);
        // one line: what is wrong, or that it runs and how full the board is
        let (line, col) = match (self.fault(), self.msg.is_empty()) {
            (Some(f), _) => (f, AMBER),
            (None, false) => (self.msg.clone(), INK),
            (None, true) => (format!("RUNS: {} PARTS, {} OF {} THAT BEND", self.net.comps.len(), self.net.nonlinear(), d::MAX_NL), DIM),
        };
        Ui::text(c, &line, 12, BENCH_STATUS_Y, Size::Label, col, -1);
        let full = self.net.complexity();
        Ui::text(c, &format!("{:.0}%", full * 100.0), 784, BENCH_STATUS_Y, Size::Label, if full > 1.0 { AMBER } else { DIM }, 1);
        Ui::bar(c, 640, BENCH_STATUS_Y + 5, 96, full, if full > 1.0 { AMBER } else { GREEN });
    }
}

/// The pins of a part and the node each is on, as the rows show them: `A:IN A B:N1`.
pub fn pins_text(c: &Comp) -> String {
    c.el.pins().iter().enumerate().map(|(i, p)| format!("{p}:{}", d::node_name(c.n[i]))).collect::<Vec<_>>().join(" ")
}
