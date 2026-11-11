//! The BENCH page (PARTS mode, milestone M6): a board edited as a list of parts. Each part row says what the part is,
//! its value and which node every pin is on; one field of the selected part is in focus at a time (a pin's node, the
//! value, a pot's position) and - / + change it. The panel on the right is the bench's own instrument: the board runs
//! there against a test signal, and the scope shows its first probe. WRAP turns the board into a block of the patch.
//!
//! The layout is data (`build`, `build_tray`), so the tests assert it. Everything here runs on the UI thread; the
//! audio thread only ever sees a board after WRAP, through the normal compile-and-hand-over of the patch.
use super::discrete::{self as d, starters, Board, Comp, El, Netlist, ELS};
use super::model::{Env, Wear};
use super::patch_view::{draw_glyph, Glyph};
use super::ui::*;
use crate::apps::pedalboard::canvas::Canvas;

/// Part rows on screen at once.
pub const BENCH_ROWS: usize = 4;
/// The instrument panel on the right, and the scope inside it.
pub const BENCH_SIDE: Rect = Rect::new(496, 68, 296, 216);
pub const BENCH_SCOPE: Rect = Rect::new(506, 138, 276, 108);
const BAR1: i32 = 292;
const BAR2: i32 = 356;
/// Where the one line of status under the bars is drawn, and how wide it may be (the complexity bar is right of it).
pub const BENCH_STATUS_Y: i32 = 422;
pub const BENCH_STATUS_W: i32 = 616;
/// The solder mask the part rows sit on.
pub const MASK: u32 = 0x0F2A1C;
pub const MASK_HI: u32 = 0x17402B;
pub const COPPER: u32 = 0x8A6A3A;
/// The bench's test signals (what goes into IN A; GATE is high except in the last one, where it opens mid-way).
pub const SIGNALS: [&str; 4] = ["SINE 220", "SINE 2K", "SQUARE 110", "GATE STEP"];
/// Samples the bench runs per picture, and how many of them (the last ones) the scope shows.
pub const BENCH_RUN: usize = 960;
pub const BENCH_SHOW: usize = 480;

/// The BENCH page's zones without the tabs: four part rows and two bars.
pub fn build() -> Vec<(Hit, Rect)> {
    let mut z = Vec::new();
    for i in 0..BENCH_ROWS {
        z.push((Hit::BPart(i), Rect::new(8, 68 + i as i32 * 56, 480, 48)));
    }
    z.push((Hit::BUp, Rect::new(8, BAR1, 56, 56)));
    z.push((Hit::BDown, Rect::new(72, BAR1, 56, 56)));
    z.push((Hit::BAdd, Rect::new(136, BAR1, 96, 56)));
    z.push((Hit::BDel, Rect::new(240, BAR1, 120, 56)));
    z.push((Hit::BField, Rect::new(368, BAR1, 216, 56)));
    z.push((Hit::BMinus, Rect::new(592, BAR1, 72, 56)));
    z.push((Hit::BPlus, Rect::new(672, BAR1, 72, 56)));
    z.push((Hit::BStarterPrev, Rect::new(8, BAR2, 112, 56)));
    z.push((Hit::BStarterNext, Rect::new(128, BAR2, 112, 56)));
    z.push((Hit::BWearDown, Rect::new(248, BAR2, 96, 56)));
    z.push((Hit::BWearUp, Rect::new(352, BAR2, 96, 56)));
    z.push((Hit::BSignal, Rect::new(456, BAR2, 152, 56)));
    z.push((Hit::BWrap, Rect::new(616, BAR2, 128, 56)));
    z
}
/// The parts tray: every kind of part as a tile, over the rows.
pub fn build_tray() -> Vec<(Hit, Rect)> {
    let mut z: Vec<(Hit, Rect)> = (0..ELS.len()).map(|i| (Hit::BPick(i), Rect::new(8 + (i as i32 % 6) * 132, 68 + (i as i32 / 6) * 66, 124, 58))).collect();
    z.push((Hit::BPickCancel, Rect::new(656, BAR1, 136, 56)));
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

/// The picture of a kind of part (the PATCH page's glyph set is reused).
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

pub struct Bench {
    pub net: Netlist,
    pub sel: usize,
    /// the field of the selected part that - / + change: a pin, then the value, then (a pot) its position
    pub field: usize,
    pub scroll: usize,
    pub adding: bool,
    pub confirm_del: bool,
    pub starter: usize,
    pub signal: usize,
    /// a wear of its own for each part of the board (`None`: it follows AGE)
    pub wear: Vec<Option<f32>>,
    pub msg: String,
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
        Bench { wear: vec![None; net.comps.len()], net, sel: 0, field: 0, scroll: 0, adding: false, confirm_del: false, starter: 0, signal: 0, msg: String::new(), view: None, stale: true, broken: None, trace: Vec::with_capacity(BENCH_SHOW), peak: 0.0 }
    }
    pub fn load_starter(&mut self, i: usize) {
        self.starter = i % starters::NAMES.len();
        self.net = starters::build(self.starter);
        self.wear = vec![None; self.net.comps.len()];
        (self.sel, self.field, self.scroll, self.stale, self.adding, self.confirm_del) = (0, 0, 0, true, false, false);
        self.msg = format!("{}: {}", starters::NAMES[self.starter], starters::LESSONS[self.starter]).to_uppercase();
    }
    pub fn zones(&self) -> Vec<(Hit, Rect)> {
        if self.adding {
            return build_tray();
        }
        build().into_iter().filter(|(h, _)| !matches!(h, Hit::BPart(i) if self.scroll + i >= self.net.comps.len())).collect()
    }
    fn part(&self) -> Option<&Comp> {
        self.net.comps.get(self.sel)
    }
    /// How many fields the selected part has: its pins, its value if it has one, a pot's position.
    pub fn fields(&self) -> usize {
        self.part().map_or(0, |c| c.el.pins().len() + (c.el.value().2 > 0.0) as usize + (c.el == El::Pot) as usize)
    }
    /// What the field in focus is and holds, e.g. `PIN A ON N1`, `VALUE 10K OHM`, `TURN 50%`.
    pub fn field_text(&self) -> String {
        let Some(c) = self.part() else { return "NO PART".into() };
        let pins = c.el.pins();
        if self.field < pins.len() {
            format!("PIN {} ON {}", pins[self.field], d::node_name(c.n[self.field]))
        } else if self.field == pins.len() && c.el.value().2 > 0.0 {
            format!("VALUE {}", value_text(&Comp { el: if c.el == El::Pot { El::R } else { c.el }, ..*c }))
        } else {
            format!("TURN {:.0}%", c.pos * 100.0)
        }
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
    }
    pub fn move_sel(&mut self, by: i32) {
        let n = self.net.comps.len() as i32;
        if n > 0 {
            self.select((self.sel as i32 + by).rem_euclid(n) as usize);
        }
    }
    pub fn next_field(&mut self) {
        if self.fields() > 0 {
            self.field = (self.field + 1) % self.fields();
        }
    }
    /// - / + (and K2): the node of the pin in focus, the value, or the pot's position.
    pub fn step_field(&mut self, by: i32, fine: bool) {
        let top = self.net.top_node();
        let Some(c) = self.net.comps.get_mut(self.sel) else { return };
        let pins = c.el.pins().len();
        let (_, lo, hi, _) = c.el.value();
        if self.field < pins {
            // one node past the highest in use can always be reached: that is how a new node is made
            let limit = (top as i32 + 2).min(d::MAX_NODES as i32);
            c.n[self.field] = (c.n[self.field] as i32 + by).rem_euclid(limit) as u8;
        } else if self.field == pins && hi > 0.0 {
            c.value = (c.value * 10f32.powf(by as f32 / if fine { 24.0 } else { 6.0 })).clamp(lo, hi);
        } else {
            c.pos = (c.pos + by as f32 * if fine { 0.01 } else { 0.05 }).clamp(0.0, 1.0);
        }
        self.stale = true;
        self.msg.clear();
    }
    /// WEAR - / +: the selected part gets a wear of its own; below zero it follows AGE again.
    pub fn step_wear(&mut self, by: f32, age: f32) {
        let Some(c) = self.part() else { return };
        if c.el == El::Probe {
            return;
        }
        let now = self.wear[self.sel].unwrap_or(age);
        let next = now + by;
        self.wear[self.sel] = if next < -1e-6 { None } else { Some(next.clamp(0.0, 1.0)) };
        self.stale = true;
    }
    pub fn add(&mut self, el: El) {
        self.adding = false;
        if self.net.comps.len() >= d::MAX_PARTS {
            self.msg = format!("THE BOARD IS FULL: {} PARTS", d::MAX_PARTS);
            return;
        }
        // a new part arrives with its first pin on a new node and the rest on ground; a probe goes on the last node
        let top = self.net.top_node();
        let fresh = if (top as usize) + 1 < d::MAX_NODES { top + 1 } else { d::GND };
        let c = if el == El::Probe { Comp::new(el, &[top.max(d::FIRST_FREE)]) } else { Comp::new(el, &[fresh]) };
        self.net.add(c);
        self.wear.push(None);
        self.field = 0;
        self.select(self.net.comps.len() - 1);
        self.stale = true;
        self.msg.clear();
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
        self.net.comps.remove(self.sel);
        self.wear.remove(self.sel);
        self.confirm_del = false;
        self.stale = true;
        self.select(self.sel.saturating_sub(usize::from(self.sel >= self.net.comps.len())));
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

    pub fn paint(&mut self, c: &mut Canvas, env: &Env, rise_k: f32, zs: &[(Hit, Rect)]) {
        if self.adding {
            c.rrect(4, 64, 792, 198, 4.0, BENCH);
            for (h, r) in zs {
                match h {
                    Hit::BPick(i) => {
                        let el = ELS[*i];
                        Ui::panel(c, *r, PANEL, EDGE);
                        draw_glyph(c, part_glyph(el), r.x + 10, r.y + 9, TEAL);
                        Ui::text(c, el.name(), r.x + 36, r.y + 8, Size::Label, INK, -1);
                        Ui::text(c, &format!("{} PINS", el.pins().len()), r.x + 10, r.y + 32, Size::Label, DIM, -1);
                    }
                    Hit::BPickCancel => Ui::button(c, *r, "CANCEL", false),
                    _ => {}
                }
            }
            Ui::text(c, "PICK THE PART TO ADD. IT ARRIVES ON A NEW NODE", 12, BENCH_STATUS_Y, Size::Label, DIM, -1);
            return;
        }
        self.simulate(env, rise_k);
        // the board: a strip of solder mask with a part on every row
        c.rrect(4, 64, 488, 224, 4.0, MASK);
        for (h, r) in zs {
            match h {
                Hit::BPart(i) => {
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
                    Ui::text(c, "FIELD (TAP FOR THE NEXT)", r.x + 10, r.y + 8, Size::Label, DIM, -1);
                    Ui::text(c, &self.field_text(), r.x + 10, r.y + 30, Size::Label, INK, -1);
                }
                Hit::BMinus => Ui::button(c, *r, "-", false),
                Hit::BPlus => Ui::button(c, *r, "+", false),
                Hit::BStarterPrev => Ui::button(c, *r, "< BOARD", false),
                Hit::BStarterNext => Ui::button(c, *r, "BOARD >", false),
                Hit::BWearDown => Ui::button(c, *r, "WEAR -", false),
                Hit::BWearUp => Ui::button(c, *r, "WEAR +", false),
                Hit::BSignal => {
                    Ui::panel(c, *r, PANEL, EDGE);
                    Ui::text(c, "TEST SIGNAL", r.x + 10, r.y + 8, Size::Label, DIM, -1);
                    Ui::text(c, SIGNALS[self.signal % SIGNALS.len()], r.x + 10, r.y + 30, Size::Label, INK, -1);
                }
                Hit::BWrap => Ui::button(c, *r, "WRAP", false),
                _ => {}
            }
        }
        if self.net.comps.is_empty() {
            Ui::text(c, "A BARE BOARD. TAP ADD", 24, 84, Size::Label, INK, -1);
        } else if self.net.comps.len() > BENCH_ROWS {
            Ui::text(c, &format!("{}-{}", self.scroll + 1, (self.scroll + BENCH_ROWS).min(self.net.comps.len())), 770, BAR1 + 10, Size::Label, DIM, 0);
            Ui::text(c, &format!("OF {}", self.net.comps.len()), 770, BAR1 + 30, Size::Label, DIM, 0);
        }
        // the instrument: what the selected part is doing, and the first probe on the scope
        let s = BENCH_SIDE;
        Ui::panel(c, s, BENCH, EDGE);
        let head = self.part().map_or("NO PART".to_string(), |p| format!("{} {}", self.net.label(self.sel), p.el.name()));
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
