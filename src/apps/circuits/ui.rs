//! The Circuits screen: an 800x480 self-drawn canvas for the 5 inch touch display. Layout is data (`build`), so the
//! tests can assert every zone. Six pages (the sixth, BENCH, is PARTS mode and lives in `bench.rs`); the first five: PATCH (the blocks and the cables between them, collections), BLOCK (one
//! block: its knobs and its parts sorted by how much error each is responsible for), PLAY (the eight role controls,
//! pads and the level), ENV (AGE, TEMP, WARM-UP, SERIAL, CHAOS, QUALITY, COLD START, SERVICE) and WEAR (the parts of
//! one block, or of the supply, each with its own wear: WEAR - / +, NEW, REPLACE, REDRAW, or back to AGE).
//! Rules: every touch zone at least 48 px and 8 px apart, no glyph under 12 px, text contrast at least 7:1, colour is
//! never the only carrier (bars also carry numbers).
//!
//! Hardware map: K1 turns the page; the D-pad walks the blocks (PATCH), the knobs (BLOCK) or the controls (PLAY, ENV);
//! K2 turns the value (PATCH: the collection) and a click resets it; L1 held makes K2 fine; R1 is COLD START and
//! L1+R1 is SERVICE.
use super::blocks::*;
use super::collections;
use super::engine::*;
use super::graph::*;
use super::model::age_years;
use super::params::*;
use super::blocks::Kind;
use super::model::Wear;
use super::discrete::{starters as bench_starters, El, ELS};
use super::patch_view as pv;
use crate::apps::pedalboard::canvas::{text_w, Canvas, Fnt};
use std::sync::atomic::Ordering::Relaxed;

pub const W: i32 = 800;
pub const H: i32 = 480;
pub const MIN_ZONE: i32 = 48;
pub const MIN_GAP: i32 = 8;

pub const BG: u32 = 0x0E1011;
pub const PANEL: u32 = 0x1F2326;
pub const PANEL_HI: u32 = 0x2E343A;
pub const EDGE: u32 = 0x454B50;
pub const INK: u32 = 0xE6E8E9;
pub const DIM: u32 = 0xC8CED2;
pub const GREEN: u32 = 0x4CE16B;
pub const AMBER: u32 = 0xFFB020;
pub const TEAL: u32 = 0x4FD1C5;
/// The board the PATCH cards sit on, and the dots of its grid.
pub const BENCH: u32 = 0x14181A;
pub const GRID: u32 = 0x262B2E;

/// The three type sizes: label 16 px, body 24 px, title 32 px.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Size {
    Label,
    Body,
    Title,
}
impl Size {
    pub fn font(self) -> Fnt {
        match self {
            Size::Label => Fnt::M,
            Size::Body => Fnt::L,
            Size::Title => Fnt::XL,
        }
    }
    pub fn px(self) -> i32 {
        self.font().ch()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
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
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x as f32 && py >= self.y as f32 && px < (self.x + self.w) as f32 && py < (self.y + self.h) as f32
    }
    /// The gap between two rectangles (negative when they overlap).
    pub fn gap(&self, o: &Rect) -> i32 {
        let dx = (o.x - (self.x + self.w)).max(self.x - (o.x + o.w));
        let dy = (o.y - (self.y + self.h)).max(self.y - (o.y + o.h));
        dx.max(dy)
    }
    fn centre(&self) -> (f32, f32) {
        (self.x as f32 + self.w as f32 / 2.0, self.y as f32 + self.h as f32 / 2.0)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Patch,
    Block,
    Play,
    Env,
    Wear,
    Bench,
}
pub const PAGES: [Page; 6] = [Page::Patch, Page::Block, Page::Play, Page::Env, Page::Wear, Page::Bench];
impl Page {
    pub fn name(self) -> &'static str {
        match self {
            Page::Patch => "PATCH",
            Page::Block => "BLOCK",
            Page::Play => "PLAY",
            Page::Env => "ENV",
            Page::Wear => "WEAR",
            Page::Bench => "BENCH",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hit {
    Tab(Page),
    /// a control tile (parameter index)
    Cell(usize),
    Strip,
    Minus,
    Plus,
    Fine,
    Cold,
    Service,
    /// the DRAMA toggle and SAFE RESET of the ENV page
    Drama,
    SafeReset,
    Pad(usize),
    /// a block box on the PATCH page
    Block(usize),
    /// an input jack row of the selected block
    InJack(usize),
    CollPrev,
    CollNext,
    /// scroll the PATCH canvas by one column
    ScrollPrev,
    ScrollNext,
    /// open the sheet of block kinds
    Add,
    /// DELETE: the first tap asks, the second removes the block
    Del,
    /// a kind tile on the ADD sheet (its place on the sheet's page)
    Pick(usize),
    PickPrev,
    PickNext,
    PickCancel,
    /// the BENCH page: a part row, the part before / after, the tray, DELETE, the field in focus and its - / +,
    /// the starter boards, the part's own wear, the test signal, WRAP
    BPart(usize),
    BUp,
    BDown,
    BAdd,
    BDel,
    BField,
    BMinus,
    BPlus,
    BStarterPrev,
    BStarterNext,
    BSignal,
    BWrap,
    /// the schematic's window (a tap picks a symbol, a drag pans), NAME, and the switch between the two views
    BSchem,
    BName,
    BView,
    /// the schematic's scale: the whole board in the window, one step smaller, one step larger
    BFit,
    BZoomOut,
    BZoomIn,
    BPick(usize),
    BPickCancel,
    /// a knob tile on the BLOCK page
    Knob(usize),
    PrevBlock,
    NextBlock,
    /// a part row on the WEAR page
    Part(usize),
    WearDown,
    WearUp,
    PartNew,
    PartReplace,
    PartRedraw,
    PartAge,
}

pub const PAD_NOTES: [u8; 16] = [48, 50, 52, 53, 55, 57, 59, 60, 62, 64, 65, 67, 69, 71, 72, 74];

pub fn note_name(n: u8) -> String {
    const N: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    format!("{}{}", N[(n % 12) as usize], n as i32 / 12 - 1)
}

const DOCK_ENV: i32 = 216;
/// The wear map and the drift scope under the ENV dock.
pub const ENV_MAP: Rect = Rect::new(8, 344, 388, 100);
pub const ENV_SCOPE: Rect = Rect::new(404, 344, 388, 100);
/// Points the drift scope keeps (one every half second of audio: two minutes).
pub const DRIFT_POINTS: usize = 240;
pub const DRIFT_STEP_S: f32 = 0.5;
const DOCK_BLOCK: i32 = 312;
const STRIP_PLAY: i32 = 352;
/// The controls the PLAY page shows, in the order of the tiles and of the D-pad.
pub const PLAY_CELLS: [usize; 10] = [P_LEVEL, P_PIN, P_PIN + 1, P_PIN + 2, P_PIN + 3, P_PIN + 4, P_PIN + 5, P_PIN + 6, P_PIN + 7, P_COLL];
pub const ENV_CELLS: [usize; 6] = [P_AGE, P_TEMP, P_WARM, P_SERIAL, P_CHAOS, P_QUALITY];

/// The tab of page `i`: five tabs are 112 px wide, six are 98, so the app's name still fits on the right.
pub fn tab_rect(i: usize) -> Rect {
    if PAGES.len() <= 5 {
        Rect::new(8 + i as i32 * 120, 8, 112, 52)
    } else {
        Rect::new(8 + i as i32 * 106, 8, 98, 52)
    }
}
fn tabs() -> Vec<(Hit, Rect)> {
    PAGES.iter().enumerate().map(|(i, p)| (Hit::Tab(*p), tab_rect(i))).collect()
}

/// The bar under the PATCH canvas and the row under it.
pub const PATCH_BAR_Y: i32 = pv::CANVAS.y + pv::CANVAS.h + 8;
pub const PATCH_ROW_Y: i32 = PATCH_BAR_Y + 56 + 8;
/// Kind tiles on one page of the ADD sheet (six columns, four rows, over the canvas).
pub const PICKS: usize = 24;

/// The ADD sheet of the PATCH page: the block kinds as tiles over the canvas, and its own bar.
pub fn build_sheet() -> Vec<(Hit, Rect)> {
    let mut z = tabs();
    for i in 0..PICKS {
        z.push((Hit::Pick(i), Rect::new(8 + (i as i32 % 6) * 132, pv::CANVAS.y + (i as i32 / 6) * 66, 124, 58)));
    }
    z.push((Hit::PickPrev, Rect::new(8, PATCH_BAR_Y, 136, 56)));
    z.push((Hit::PickNext, Rect::new(152, PATCH_BAR_Y, 136, 56)));
    z.push((Hit::PickCancel, Rect::new(656, PATCH_BAR_Y, 136, 56)));
    z
}

/// Every touch zone a page can have, in drawing order (the PATCH and BLOCK pages show only as many blocks, jacks and
/// knobs as the patch has; `Ui::zones` filters, and puts each block of the patch on its place of the canvas).
pub fn build(page: Page) -> Vec<(Hit, Rect)> {
    let mut z = tabs();
    let dock = |z: &mut Vec<(Hit, Rect)>, y: i32, extra: &[(Hit, Rect)]| {
        z.push((Hit::Strip, Rect::new(8, y, 784, 56)));
        z.push((Hit::Minus, Rect::new(8, y + 64, 96, 56)));
        z.push((Hit::Plus, Rect::new(112, y + 64, 96, 56)));
        z.push((Hit::Fine, Rect::new(216, y + 64, 136, 56)));
        z.extend_from_slice(extra);
    };
    match page {
        Page::Patch => {
            // the eighteen card places of the canvas (here `Block(i)` is the place, in `Ui::zones` it is the block on it)
            for s in 0..pv::COLS * pv::ROWS {
                z.push((Hit::Block(s), pv::card_at((s / pv::ROWS, s % pv::ROWS), 0)));
            }
            for j in 0..MAXI {
                z.push((Hit::InJack(j), Rect::new(8 + j as i32 * 108, PATCH_BAR_Y, 100, 56)));
            }
            z.push((Hit::Add, Rect::new(440, PATCH_BAR_Y, 96, 56)));
            z.push((Hit::Del, Rect::new(544, PATCH_BAR_Y, 120, 56)));
            z.push((Hit::ScrollPrev, Rect::new(672, PATCH_BAR_Y, 56, 56)));
            z.push((Hit::ScrollNext, Rect::new(736, PATCH_BAR_Y, 56, 56)));
            z.push((Hit::CollPrev, Rect::new(8, PATCH_ROW_Y, 56, 48)));
            z.push((Hit::CollNext, Rect::new(736, PATCH_ROW_Y, 56, 48)));
        }
        Page::Block => {
            for k in 0..MAXK {
                z.push((Hit::Knob(k), Rect::new(8 + (k as i32 % 2) * 196, 72 + (k as i32 / 2) * 80, 188, 72)));
            }
            dock(&mut z, DOCK_BLOCK, &[(Hit::PrevBlock, Rect::new(360, DOCK_BLOCK + 64, 100, 56)), (Hit::NextBlock, Rect::new(468, DOCK_BLOCK + 64, 100, 56))]);
        }
        Page::Play => {
            for (k, p) in PLAY_CELLS.iter().enumerate() {
                z.push((Hit::Cell(*p), Rect::new(8 + (k as i32 % 5) * 160, 72 + (k as i32 / 5) * 72, 152, 64)));
            }
            for k in 0..16 {
                z.push((Hit::Pad(k), Rect::new(8 + (k as i32 % 8) * 99, 224 + (k as i32 / 8) * 64, 91, 56)));
            }
            z.push((Hit::Strip, Rect::new(8, STRIP_PLAY, 784, 56)));
        }
        Page::Wear => {
            for i in 0..PART_SLOTS {
                z.push((Hit::Part(i), Rect::new(8 + (i as i32 % 2) * 396, 104 + (i as i32 / 2) * 56, 388, 48)));
            }
            z.push((Hit::WearDown, Rect::new(8, 328, 96, 56)));
            z.push((Hit::WearUp, Rect::new(112, 328, 96, 56)));
            z.push((Hit::PartNew, Rect::new(216, 328, 112, 56)));
            z.push((Hit::PartReplace, Rect::new(336, 328, 152, 56)));
            z.push((Hit::PartRedraw, Rect::new(496, 328, 136, 56)));
            z.push((Hit::PartAge, Rect::new(640, 328, 152, 56)));
            z.push((Hit::PrevBlock, Rect::new(8, 392, 160, 48)));
            z.push((Hit::NextBlock, Rect::new(176, 392, 160, 48)));
        }
        Page::Bench => z.extend(super::bench::build()),
        Page::Env => {
            for (k, p) in ENV_CELLS.iter().enumerate() {
                z.push((Hit::Cell(*p), Rect::new(8 + (k as i32 % 3) * 256, 72 + (k as i32 / 3) * 72, 248, 64)));
            }
            dock(
                &mut z,
                DOCK_ENV,
                &[
                    (Hit::Cold, Rect::new(320, DOCK_ENV + 64, 112, 56)),
                    (Hit::Service, Rect::new(440, DOCK_ENV + 64, 112, 56)),
                    (Hit::Drama, Rect::new(560, DOCK_ENV + 64, 112, 56)),
                    (Hit::SafeReset, Rect::new(680, DOCK_ENV + 64, 112, 56)),
                ],
            );
            // (the four buttons share the row, so FINE is narrower here)
            if let Some(f) = z.iter_mut().find(|(h, _)| *h == Hit::Fine) {
                f.1 = Rect::new(216, DOCK_ENV + 64, 96, 56);
            }
        }
    }
    z
}

pub struct Frame<'a> {
    pub sh: &'a Shared,
}

/// What a block card (and the wear map) shows about a block's condition.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Health {
    /// how many parts the block has (none: an ideal block)
    pub parts: usize,
    /// the wear of its most worn part, 0..1
    pub wear: f32,
    /// its error now, in the block's own unit (`Spec::err_unit`)
    pub err: f32,
}

/// The lines under the PATCH canvas, by what the page is doing (kept as data so a test can check they fit).
pub const HINT_IDLE: &str = "TAP A BLOCK, THEN ONE OF ITS JACKS BELOW, THEN THE BLOCK THAT FEEDS IT";
pub const HINT_ARMED: &str = "NOW TAP THE BLOCK THAT FEEDS THIS JACK (AMBER). THE JACK AGAIN UNPLUGS IT";
pub const HINT_DELETE: &str = "TAP DELETE AGAIN TO REMOVE THE BLOCK AND ITS CABLES";
pub const HINT_ADD: &str = "PICK THE BLOCK TO ADD. IT ARRIVES UNWIRED";
/// The width the lines between the two collection arrows may use.
pub const PATCH_TEXT_W: i32 = 648;

pub struct Ui {
    pub page: Page,
    /// the focused parameter (PLAY, ENV)
    pub focus: usize,
    pub fine: bool,
    /// the pad under the finger, if any
    pub pad_down: Option<usize>,
    /// last note played, for the readout
    pub last_note: u8,
    /// the patch as the screen edits it; `dirty` asks the app to compile and hand it over
    pub patch: Patch,
    pub dirty: bool,
    pub sel: usize,
    pub knob_sel: usize,
    /// the input jack waiting for a source block
    pub armed: Option<usize>,
    /// the PATCH canvas: columns scrolled away on the left
    pub scroll: usize,
    /// the ADD sheet is open, on this page of kinds
    pub adding: bool,
    pub pick_page: usize,
    /// DELETE was tapped once and waits for the second tap
    pub confirm_del: bool,
    drag_x: Option<f32>,
    health: (u64, Vec<Health>),
    /// the drift scope: the first oscillator's pitch error in cents, one point per `DRIFT_STEP_S` of audio
    pub drift: Vec<f32>,
    drift_slot: u32,
    /// the BENCH page: the board being built
    pub bench: super::bench::Bench,
    /// the WEAR page: which block (the supply is one past the last) and which of its parts
    pub wear_block: usize,
    pub part_sel: usize,
    pub status: String,
}

impl Default for Ui {
    fn default() -> Self {
        Self::new()
    }
}

fn jack_text(k: Kind, out: usize) -> String {
    let s = spec(k);
    format!("{} {}", s.name, s.outs.get(out).map(|j| j.name).unwrap_or("?"))
}

impl Ui {
    pub fn new() -> Ui {
        Ui {
            page: Page::Play,
            focus: P_LEVEL,
            fine: false,
            pad_down: None,
            last_note: 60,
            patch: collections::build(0),
            dirty: false,
            sel: 0,
            knob_sel: 0,
            armed: None,
            scroll: 0,
            adding: false,
            pick_page: 0,
            confirm_del: false,
            drag_x: None,
            health: (0, Vec::new()),
            drift: Vec::with_capacity(DRIFT_POINTS + 1),
            drift_slot: u32::MAX,
            bench: super::bench::Bench::new(),
            wear_block: 0,
            part_sel: 0,
            status: String::new(),
        }
    }

    /// How many pages the ADD sheet has.
    pub fn pick_pages() -> usize {
        KINDS.len().div_ceil(PICKS)
    }

    pub fn zones(&self) -> Vec<(Hit, Rect)> {
        let n = self.patch.nodes.len();
        let nin = spec(self.patch.nodes[self.sel.min(n - 1)].kind).ins.len();
        let nk = self.sel_knobs();
        if self.page == Page::Bench {
            let mut z = tabs();
            z.extend(self.bench.zones());
            return z;
        }
        if self.page == Page::Patch && self.adding {
            let page = self.pick_page.min(Ui::pick_pages() - 1);
            return build_sheet().into_iter().filter(|(h, _)| !matches!(h, Hit::Pick(i) if page * PICKS + i >= KINDS.len())).collect();
        }
        if self.page == Page::Patch {
            // the cards sit where the layout puts them; the rest of the page is fixed
            let lay = pv::layout(&self.patch);
            let scroll = self.scroll.min(lay.max_scroll());
            let mut z = tabs();
            z.extend((0..n).filter_map(|b| pv::card_rect(lay.cell[b], scroll).map(|r| (Hit::Block(b), r))));
            z.extend(build(Page::Patch).into_iter().filter(|(h, _)| match h {
                Hit::Tab(_) | Hit::Block(_) => false,
                Hit::InJack(j) => *j < nin,
                _ => true,
            }));
            return z;
        }
        build(self.page)
            .into_iter()
            .filter(|(h, _)| match h {
                Hit::Block(b) => *b < n,
                Hit::InJack(j) => *j < nin,
                Hit::Knob(k) => *k < nk,
                Hit::Part(i) => *i < self.wear_parts(),
                _ => true,
            })
            .collect()
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        self.zones().into_iter().find(|(_, r)| r.contains(x, y)).map(|(h, _)| h)
    }

    /// How many parts the WEAR page lists: those of the block in view, or the supply's one reservoir.
    pub fn wear_parts(&self) -> usize {
        if self.wear_block >= self.patch.nodes.len() {
            1
        } else {
            self.part_names(self.wear_block).len()
        }
    }

    /// The names of the parts of block `b` that can be worn by hand: the block's own list, or a wrapped board's labels.
    pub fn part_names(&self, b: usize) -> Vec<String> {
        let n = &self.patch.nodes[b];
        match node_net(n) {
            Some(net) => (0..net.comps.len()).filter(|i| net.comps[*i].el != El::Probe).take(PART_SLOTS).map(|i| net.label(i)).collect(),
            None => spec(n.kind).parts.iter().take(PART_SLOTS).map(|s| s.to_string()).collect(),
        }
    }

    /// K2 on the BENCH page: the field in focus.
    pub fn turn_bench(&mut self, sh: &Shared, steps: i32, fine: bool) {
        self.bench.step_field(steps, fine || self.fine, sh.age_eff.get());
    }

    /// R1 on the BENCH page: open the parts tray, or add the part the tray points at; with L1 held, WRAP (or leave
    /// the tray).
    pub fn bench_r1(&mut self, sh: &Shared, l1: bool) {
        match (l1, self.bench.adding) {
            (true, true) => self.bench.adding = false,
            (true, false) => self.wrap_bench(sh),
            (false, true) => self.bench.add(ELS[self.bench.tray_sel % ELS.len()]),
            (false, false) => self.bench.adding = true,
        }
    }

    /// The name on a block's card: the block's kind, or the name its board was given on the BENCH.
    pub fn block_name(&self, b: usize) -> String {
        let n = &self.patch.nodes[b];
        match node_net(n).map(|net| net.name.trim().to_string()).filter(|s| !s.is_empty() && s.len() <= 10) {
            Some(name) => name,
            None => spec(n.kind).name.to_string(),
        }
    }

    /// WRAP: the bench's board becomes a block of the patch (the patch's one BOARD block is replaced if it has one).
    /// A board that cannot run is refused with the fault in words.
    pub fn wrap_bench(&mut self, sh: &Shared) {
        if let Some(f) = self.bench.net.faults().into_iter().find(|f| !f.runs()) {
            self.bench.msg = format!("NOT WRAPPED: {}", f.words(&self.bench.net));
            return;
        }
        if let Err(f) = super::discrete::Board::compile(&self.bench.net, sh.serial_eff.load(Relaxed), 0) {
            self.bench.msg = format!("NOT WRAPPED: {}", f.words(&self.bench.net));
            return;
        }
        self.pull_knobs(sh);
        let b = match self.patch.nodes.iter().position(|n| n.kind == Kind::Board) {
            Some(b) => b,
            None if self.patch.nodes.len() >= MAX_BLOCKS => {
                self.bench.msg = "NOT WRAPPED: THE PATCH IS FULL".into();
                return;
            }
            None => self.patch.add(Kind::Board),
        };
        // the block's four knobs are the board's first four pots, where the bench left them
        for (k, c) in self.bench.net.comps.iter().filter(|c| c.el == El::Pot).take(super::discrete::BOARD_KNOBS).enumerate() {
            self.patch.nodes[b].knob[k] = c.pos;
        }
        self.patch.nodes[b].board = Some(std::sync::Arc::new(self.bench.net.clone()));
        self.dirty = true;
        self.bench.msg = format!("WRAPPED AS BLOCK #{}: WIRE IT ON THE PATCH PAGE", b + 1);
    }

    /// The slot of the part under focus on the WEAR page, as (block index for the screen's overrides, part).
    fn wear_slot(&self) -> (usize, usize) {
        (if self.wear_block >= self.patch.nodes.len() { MAX_BLOCKS } else { self.wear_block }, self.part_sel.min(self.wear_parts().saturating_sub(1)))
    }

    fn sel_knobs(&self) -> usize {
        spec(self.patch.nodes[self.sel.min(self.patch.nodes.len() - 1)].kind).knobs.len()
    }

    pub fn goto(&mut self, p: Page) {
        self.page = p;
        self.armed = None;
        self.adding = false;
        self.confirm_del = false;
        self.drag_x = None;
        self.bench.adding = false;
        self.bench.confirm_del = false;
        if p == Page::Wear {
            self.wear_block = self.sel;
            self.part_sel = 0;
        }
        self.focus = match p {
            Page::Env if !ENV_CELLS.contains(&self.focus) => P_AGE,
            Page::Play if !PLAY_CELLS.contains(&self.focus) => P_LEVEL,
            _ => self.focus,
        };
        self.knob_sel = self.knob_sel.min(self.sel_knobs().saturating_sub(1));
    }

    pub fn next_page(&mut self, d: i32) {
        let i = PAGES.iter().position(|p| *p == self.page).unwrap_or(0) as i32;
        self.goto(PAGES[(i + d).rem_euclid(PAGES.len() as i32) as usize]);
    }

    /// The controls on the current page, in the order the D-pad walks them.
    pub fn focus_order(&self) -> Vec<usize> {
        match self.page {
            Page::Env => ENV_CELLS.to_vec(),
            Page::Play => PLAY_CELLS.to_vec(),
            _ => vec![],
        }
    }

    /// The D-pad: block to block (PATCH), knob to knob (BLOCK), control to control (PLAY, ENV).
    pub fn move_focus(&mut self, d: i32) {
        match self.page {
            Page::Patch => self.select((self.sel as i32 + d).rem_euclid(self.patch.nodes.len() as i32) as usize),
            Page::Wear => self.part_sel = (self.part_sel as i32 + d).rem_euclid(self.wear_parts().max(1) as i32) as usize,
            Page::Bench if self.bench.adding => self.bench.tray_move(d),
            Page::Bench => self.bench.move_sel(d),
            Page::Block => {
                let n = self.sel_knobs() as i32;
                if n > 0 {
                    self.knob_sel = (self.knob_sel as i32 + d).rem_euclid(n) as usize;
                }
            }
            _ => {
                let o = self.focus_order();
                let i = o.iter().position(|p| *p == self.focus).unwrap_or(0) as i32;
                self.focus = o[(i + d).rem_euclid(o.len() as i32) as usize];
            }
        }
    }

    pub fn select(&mut self, b: usize) {
        self.sel = b.min(self.patch.nodes.len() - 1);
        self.armed = None;
        self.confirm_del = false;
        self.knob_sel = self.knob_sel.min(self.sel_knobs().saturating_sub(1));
        // the canvas follows the selection
        self.scroll = pv::layout(&self.patch).reveal(self.sel, self.scroll);
    }

    /// Scrolls the PATCH canvas by `d` columns, as far as the patch goes.
    pub fn scroll_by(&mut self, d: i32) {
        let max = pv::layout(&self.patch).max_scroll() as i32;
        self.scroll = (self.scroll as i32 + d).clamp(0, max) as usize;
    }

    /// The screen's own copy of block `b` as the audio side has it: the same unit, the player's own wear and redraws.
    pub fn unit_of(&self, sh: &Shared, b: usize) -> Box<dyn BlockImpl> {
        let serial = sh.serial_eff.load(Relaxed);
        let mut u = make_node(&self.patch.nodes[b], serial, (b as u32) << 8);
        for i in 0..u.part_count().min(PART_SLOTS) {
            let generation = sh.redraw[b * PART_SLOTS + i].load(Relaxed);
            if generation != 0 {
                u.part_mut(i).redraw(serial, generation);
            }
            if let Some(w) = sh.part_wear(b, i) {
                u.part_mut(i).wear = Wear::Local(w);
            }
        }
        u
    }

    /// The health of every block now: its most worn part and its error in the block's own unit.
    pub fn health(&self, sh: &Shared) -> Vec<Health> {
        let (env, th) = (sh.env_now(), sh.rises());
        let upd = Upd { env: &env, th: &th, rail: Rail::NOMINAL, sr: 48_000.0 };
        (0..self.patch.nodes.len().min(MAX_BLOCKS))
            .map(|b| {
                let u = self.unit_of(sh, b);
                let knob: [f32; MAXK] = std::array::from_fn(|k| sh.knob_n(b, k));
                let parts = u.part_count();
                Health { parts, wear: (0..parts).map(|i| u.part(i).wear_eff(env.age)).fold(0.0, f32::max), err: u.metric(&upd, &knob) }
            })
            .collect()
    }

    /// Takes a point for the drift scope when another half second of audio has gone by (the app calls this every
    /// tick and every paint). The time base is the audio the engine has rendered, so the trace is repeatable.
    pub fn sample_drift(&mut self, sh: &Shared) {
        let slot = (sh.time_s.get() / DRIFT_STEP_S) as u32;
        // (before the engine has rendered anything there is no unit to measure)
        if slot != self.drift_slot && sh.time_s.get() > 0.0 {
            self.drift_slot = slot;
            self.drift.push(self.osc_error(sh).unwrap_or(0.0));
            if self.drift.len() > DRIFT_POINTS {
                self.drift.remove(0);
            }
        }
    }

    /// The block the wear map names: the one with the most worn part (the first of them, if several are as worn).
    pub fn worst_block(h: &[Health]) -> Option<usize> {
        (0..h.len()).filter(|b| h[*b].parts > 0).max_by(|a, b| h[*a].wear.total_cmp(&h[*b].wear).then(b.cmp(a)))
    }

    /// `health`, worked out again only when the patch, the unit, the environment or a part's wear has changed.
    fn health_cached(&mut self, sh: &Shared) -> &[Health] {
        let mut key = 0xcbf2_9ce4_8422_2325u64;
        let mut eat = |v: u32| key = (key ^ v as u64).wrapping_mul(0x0100_0000_01b3);
        for n in &self.patch.nodes {
            eat(n.kind as u32);
        }
        eat(sh.serial_eff.load(Relaxed));
        eat((sh.age_eff.get() * 1000.0) as u32);
        eat((sh.temp_eff.get() * 10.0) as i32 as u32);
        eat((sh.n(P_CHAOS) * 100.0) as u32);
        eat((sh.rise[0].get() * 10.0) as u32);
        for s in 0..WEAR_SLOTS {
            eat(sh.wear[s].get().to_bits());
            eat(sh.redraw[s].load(Relaxed));
        }
        if self.health.0 != key || self.health.1.len() != self.patch.nodes.len() {
            self.health = (key, self.health(sh));
        }
        &self.health.1
    }

    /// Changes a parameter by `steps` detents (a knob, the - / + buttons, the D-pad).
    pub fn nudge(sh: &Shared, p: usize, steps: i32, fine: bool) {
        let n = sh.n(p) + steps as f32 * nudge_step(p, fine);
        sh.set(p, n);
    }

    /// K2 / - / +: the value under focus (PATCH: the collection).
    pub fn turn(&self, sh: &Shared, steps: i32, fine: bool) {
        let fine = fine || self.fine;
        match self.page {
            Page::Patch => Ui::nudge(sh, P_COLL, steps, fine),
            // (the BENCH's field needs the screen's own state: `turn_bench`)
            Page::Bench => {}
            Page::Wear => self.wear_by(sh, steps as f32 * if fine { 0.01 } else { 0.05 }),
            Page::Block => {
                if self.sel_knobs() > 0 {
                    let n = sh.knob_n(self.sel, self.knob_sel) + steps as f32 * if fine { 0.005 } else { 0.025 };
                    self.set_knob(sh, self.sel, self.knob_sel, n);
                }
            }
            _ => Ui::nudge(sh, self.focus, steps, fine),
        }
    }

    pub fn reset_focus(&self, sh: &Shared) {
        match self.page {
            Page::Patch => sh.set(P_COLL, DEFS[P_COLL].def),
            Page::Bench => {}
            Page::Wear => {
                let (b, i) = self.wear_slot();
                sh.set_part_wear(b, i, None);
            }
            Page::Block => {
                if let Some((_, d)) = spec(self.patch.nodes[self.sel].kind).knobs.get(self.knob_sel) {
                    self.set_knob(sh, self.sel, self.knob_sel, *d);
                }
            }
            _ => sh.set(self.focus, DEFS[self.focus].def),
        }
    }

    /// The wear the part under focus has now (its own override, or what AGE gives it), 0..1.
    fn wear_now(&self, sh: &Shared) -> f32 {
        let (b, i) = self.wear_slot();
        sh.part_wear(b, i).unwrap_or_else(|| {
            let env = sh.env_now();
            let serial = env.serial;
            if b == MAX_BLOCKS {
                make_supply(serial).reservoir.wear_eff(env.age)
            } else {
                let u = make_node(&self.patch.nodes[b], serial, (b as u32) << 8);
                if i < u.part_count() {
                    u.part(i).wear_eff(env.age)
                } else {
                    0.0
                }
            }
        })
    }

    /// WEAR - / +: the part wears by its own amount from now on, whatever AGE says.
    fn wear_by(&self, sh: &Shared, d: f32) {
        let (b, i) = self.wear_slot();
        sh.set_part_wear(b, i, Some((self.wear_now(sh) + d).clamp(0.0, 1.0)));
    }

    fn set_knob(&self, sh: &Shared, b: usize, k: usize, n: f32) {
        sh.set_knob(b, k, n);
    }

    /// COLD START: the warm-up clock restarts (turning WARM-UP on if it was off, since a cold start is only audible then).
    pub fn cold_start(sh: &Shared) {
        sh.set(P_WARM, 1.0);
        sh.cold.store(1, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn service(sh: &Shared) {
        sh.trim.store(1, std::sync::atomic::Ordering::Relaxed);
    }

    /// SAFE RESET (DRAMA): every part that is failing is put at wear 0 (a recap and a re-solder), then the audio side
    /// fades the output over 50 ms, clears the failure states and restarts the voices. AGE, TEMP, SERIAL and the patch
    /// are not touched.
    pub fn safe_reset(sh: &Shared) {
        for f in &sh.failed {
            let m = f.load(Relaxed);
            if m != NO_PIN {
                sh.set_part_wear((m >> 8) as usize, (m & 255) as usize, Some(0.0));
            }
        }
        sh.drama_reset.store(1, Relaxed);
    }

    /// Takes the knob positions the audio side holds (role controls move them) back into the patch.
    pub fn pull_knobs(&mut self, sh: &Shared) {
        for (b, n) in self.patch.nodes.iter_mut().enumerate().take(MAX_BLOCKS) {
            for k in 0..MAXK {
                n.knob[k] = sh.knob_n(b, k);
            }
        }
    }

    /// Wires the source block's output into the armed jack of the selected block (tapping the same source again after
    /// arming the jack again takes its next output), replacing what was there.
    pub fn wire_from(&mut self, sh: &Shared, src: usize) {
        let Some(j) = self.armed else { return };
        self.pull_knobs(sh);
        let to = self.sel;
        let outs = spec(self.patch.nodes[src].kind).outs.len();
        if outs == 0 {
            return;
        }
        let mut out = 0;
        if let Some(ci) = self.patch.cables.iter().position(|c| c.to == to && c.inp == j) {
            let c = self.patch.cables.remove(ci);
            if c.from == src {
                out = (c.out + 1) % outs;
            }
        }
        if self.patch.cables.len() < MAX_CABLES {
            self.patch.wire(src, out, to, j);
        }
        self.armed = None;
        self.dirty = true;
    }

    fn jack_tapped(&mut self, sh: &Shared, j: usize) {
        if self.armed == Some(j) {
            // a second tap pulls the cable out
            self.pull_knobs(sh);
            let to = self.sel;
            let before = self.patch.cables.len();
            self.patch.cables.retain(|c| !(c.to == to && c.inp == j));
            if self.patch.cables.len() != before {
                self.dirty = true;
            }
            self.armed = None;
        } else {
            self.armed = Some(j);
        }
    }

    /// Adds a block of `kind` to the patch, unwired, and selects it.
    pub fn add_block(&mut self, sh: &Shared, kind: Kind) {
        self.adding = false;
        if self.patch.nodes.len() >= MAX_BLOCKS {
            self.status = "PATCH IS FULL".into();
            return;
        }
        self.pull_knobs(sh);
        let i = self.patch.add(kind);
        self.select(i);
        self.dirty = true;
    }

    /// DELETE by touch: the first tap asks, the second removes the selected block.
    fn delete_tapped(&mut self, sh: &Shared) {
        if self.confirm_del {
            self.delete_block(sh);
        } else if self.patch.nodes.len() <= 1 {
            self.status = "A PATCH NEEDS A BLOCK".into();
        } else {
            self.armed = None;
            self.confirm_del = true;
        }
    }

    pub fn delete_block(&mut self, sh: &Shared) {
        self.confirm_del = false;
        if self.patch.nodes.len() <= 1 {
            self.status = "A PATCH NEEDS A BLOCK".into();
            return;
        }
        self.pull_knobs(sh);
        let d = self.sel;
        self.patch.nodes.remove(d);
        self.patch.cables.retain(|c| c.from != d && c.to != d);
        for c in &mut self.patch.cables {
            if c.from > d {
                c.from -= 1;
            }
            if c.to > d {
                c.to -= 1;
            }
        }
        for p in self.patch.pins.iter_mut() {
            *p = match *p {
                Some((b, _)) if b == d => None,
                Some((b, k)) if b > d => Some((b - 1, k)),
                x => x,
            };
        }
        self.select(d.min(self.patch.nodes.len() - 1));
        self.dirty = true;
    }

    fn strip_set(&self, sh: &Shared, x: f32) {
        let n = ((x - 8.0 - 8.0) / (784.0 - 16.0)).clamp(0.0, 1.0);
        match self.page {
            Page::Block => {
                if self.sel_knobs() > 0 {
                    self.set_knob(sh, self.sel, self.knob_sel, n)
                }
            }
            _ => sh.set(self.focus, n),
        }
    }

    pub fn down(&mut self, sh: &Shared, x: f32, y: f32) {
        let hit = self.hit(x, y);
        // anything but a second tap on DELETE takes the question back
        if hit != Some(Hit::Del) {
            self.confirm_del = false;
        }
        if hit != Some(Hit::BDel) {
            self.bench.confirm_del = false;
        }
        match hit {
            Some(Hit::BPart(i)) => self.bench.select(self.bench.scroll + i),
            Some(Hit::BUp) => self.bench.move_sel(-1),
            Some(Hit::BDown) => self.bench.move_sel(1),
            Some(Hit::BAdd) => self.bench.adding = true,
            Some(Hit::BPick(i)) => self.bench.add(ELS[i % ELS.len()]),
            Some(Hit::BPickCancel) => self.bench.adding = false,
            Some(Hit::BDel) => self.bench.delete(),
            Some(Hit::BField) => self.bench.next_field(),
            Some(Hit::BMinus) => self.bench.step_field(-1, self.fine, sh.age_eff.get()),
            Some(Hit::BPlus) => self.bench.step_field(1, self.fine, sh.age_eff.get()),
            Some(Hit::BSchem) => self.bench.schem_down(x, y),
            Some(Hit::BName) => self.bench.naming = !self.bench.naming,
            Some(Hit::BFit) => {
                self.bench.zoom = None;
                self.bench.reveal();
            }
            Some(Hit::BZoomOut) => self.bench.zoom_step(-1),
            Some(Hit::BZoomIn) => self.bench.zoom_step(1),
            Some(Hit::BView) => {
                self.bench.schematic = !self.bench.schematic;
                self.bench.reveal();
            }
            Some(Hit::BStarterPrev) => self.bench.load_starter(self.bench.starter + bench_starters::NAMES.len() - 1),
            Some(Hit::BStarterNext) => self.bench.load_starter(self.bench.starter + 1),
            Some(Hit::BSignal) => self.bench.signal = (self.bench.signal + 1) % super::bench::SIGNALS.len(),
            Some(Hit::BWrap) => self.wrap_bench(sh),
            Some(Hit::Add) => {
                self.armed = None;
                self.adding = true;
                self.pick_page = self.pick_page.min(Ui::pick_pages() - 1);
            }
            Some(Hit::Pick(i)) => {
                if let Some(k) = KINDS.get(self.pick_page * PICKS + i) {
                    self.add_block(sh, *k);
                }
            }
            Some(Hit::PickPrev) => self.pick_page = (self.pick_page + Ui::pick_pages() - 1) % Ui::pick_pages(),
            Some(Hit::PickNext) => self.pick_page = (self.pick_page + 1) % Ui::pick_pages(),
            Some(Hit::PickCancel) => self.adding = false,
            Some(Hit::ScrollPrev) => self.scroll_by(-1),
            Some(Hit::ScrollNext) => self.scroll_by(1),
            Some(Hit::Del) => self.delete_tapped(sh),
            None if self.page == Page::Patch && !self.adding && pv::CANVAS.contains(x, y) => self.drag_x = Some(x),
            Some(Hit::Tab(p)) => self.goto(p),
            Some(Hit::Cell(p)) => self.focus = p,
            Some(Hit::Knob(k)) => self.knob_sel = k,
            Some(Hit::Strip) => self.strip_set(sh, x),
            Some(Hit::Minus) => self.turn(sh, -1, false),
            Some(Hit::Plus) => self.turn(sh, 1, false),
            Some(Hit::Fine) => self.fine = !self.fine,
            Some(Hit::Cold) => Ui::cold_start(sh),
            Some(Hit::Service) => Ui::service(sh),
            Some(Hit::Drama) => sh.set_drama(!sh.drama_on()),
            Some(Hit::SafeReset) => {
                if sh.drama_on() {
                    Ui::safe_reset(sh);
                } else {
                    self.status = "DRAMA IS OFF: NOTHING TO RESET".into();
                }
            }
            Some(Hit::Block(b)) => {
                if self.armed.is_some() && b == self.sel {
                    // the block's own card takes the question back
                    self.armed = None;
                } else if self.armed.is_some() {
                    self.wire_from(sh, b);
                } else {
                    self.select(b);
                }
            }
            Some(Hit::InJack(j)) => self.jack_tapped(sh, j),
            Some(Hit::CollPrev) => Ui::nudge(sh, P_COLL, -1, false),
            Some(Hit::CollNext) => Ui::nudge(sh, P_COLL, 1, false),
            Some(Hit::PrevBlock) | Some(Hit::NextBlock) if self.page == Page::Wear => {
                let d = if self.hit(x, y) == Some(Hit::PrevBlock) { -1 } else { 1 };
                self.wear_block = (self.wear_block as i32 + d).rem_euclid(self.patch.nodes.len() as i32 + 1) as usize;
                self.part_sel = 0;
            }
            Some(Hit::PrevBlock) => self.move_block(-1),
            Some(Hit::NextBlock) => self.move_block(1),
            Some(Hit::Part(i)) => self.part_sel = i,
            Some(Hit::WearDown) => self.wear_by(sh, -0.1),
            Some(Hit::WearUp) => self.wear_by(sh, 0.1),
            Some(Hit::PartNew) => {
                let (b, i) = self.wear_slot();
                sh.set_part_wear(b, i, Some(0.0));
            }
            Some(Hit::PartReplace) => {
                let (b, i) = self.wear_slot();
                sh.replace_part(b, i);
            }
            Some(Hit::PartRedraw) => {
                let (b, i) = self.wear_slot();
                sh.redraw_part(b, i);
            }
            Some(Hit::PartAge) => {
                let (b, i) = self.wear_slot();
                sh.set_part_wear(b, i, None);
            }
            Some(Hit::Pad(k)) => {
                self.pad_down = Some(k);
                self.last_note = PAD_NOTES[k];
                sh.note_on(PAD_NOTES[k], 100);
            }
            None => {}
        }
    }

    fn move_block(&mut self, d: i32) {
        self.select((self.sel as i32 + d).rem_euclid(self.patch.nodes.len() as i32) as usize);
    }

    pub fn moved(&mut self, sh: &Shared, x: f32, y: f32) {
        if self.page == Page::Bench && self.bench.schem_move(x, y) {
            return;
        }
        if let Some(from) = self.drag_x {
            // a finger dragged across the empty canvas pans it, one column for every half column of travel
            let step = (pv::CARD_W + pv::COL_GAP) as f32 * 0.5;
            if (x - from).abs() >= step {
                self.scroll_by(if x < from { 1 } else { -1 });
                self.drag_x = Some(x);
            }
            return;
        }
        if self.hit(x, y) == Some(Hit::Strip) {
            self.strip_set(sh, x);
        }
    }

    pub fn up(&mut self, sh: &Shared) {
        self.drag_x = None;
        self.bench.schem_up();
        if let Some(k) = self.pad_down.take() {
            sh.note_off(PAD_NOTES[k]);
        }
    }

    // ---- painting ----

    pub(super) fn text(c: &mut Canvas, s: &str, x: i32, y: i32, size: Size, col: u32, align: i8) {
        c.text(s, x, y, size.font(), 1, col, align);
    }

    pub(super) fn panel(c: &mut Canvas, r: Rect, fill: u32, edge: u32) {
        c.rrect(r.x, r.y, r.w, r.h, 3.0, edge);
        c.rrect(r.x + 2, r.y + 2, r.w - 4, r.h - 4, 2.0, fill);
    }

    pub(super) fn bar(c: &mut Canvas, x: i32, y: i32, w: i32, n: f32, col: u32) {
        c.rect(x, y, w, 6, EDGE);
        c.rect(x, y, (w as f32 * n.clamp(0.0, 1.0)) as i32, 6, col);
    }

    /// The tile of a parameter. `big` is the 96 px tile of ENV, otherwise the compact 64 px one of PLAY.
    fn tile(&self, c: &mut Canvas, sh: &Shared, r: Rect, p: usize) {
        let on = self.focus == p;
        Ui::panel(c, r, if on { PANEL_HI } else { PANEL }, if on { GREEN } else { EDGE });
        let big = r.h >= 96;
        Ui::text(c, &DEFS[p].label.to_uppercase(), r.x + 14, r.y + 8, Size::Label, DIM, -1);
        let wired = p < P_PIN || p >= P_PIN + N_PINS || sh.pin[p - P_PIN].load(std::sync::atomic::Ordering::Relaxed) != NO_PIN;
        let (txt, col) = if wired { (show(p, sh.n(p)), INK) } else { ("NOT WIRED".to_string(), DIM) };
        if big {
            Ui::text(c, &txt, r.x + 14, r.y + 34, Size::Title, col, -1);
            Ui::bar(c, r.x + 14, r.y + r.h - 18, r.w - 28, sh.n(p), TEAL);
        } else {
            Ui::text(c, &txt, r.x + 14, r.y + 28, Size::Body, col, -1);
            Ui::bar(c, r.x + 14, r.y + r.h - 12, r.w - 28, if wired { sh.n(p) } else { 0.0 }, TEAL);
        }
    }

    pub(super) fn button(c: &mut Canvas, r: Rect, label: &str, lit: bool) {
        Ui::panel(c, r, if lit { GREEN } else { PANEL }, if lit { GREEN } else { EDGE });
        Ui::text(c, label, r.x + r.w / 2, r.y + r.h / 2 - Size::Body.px() / 2, Size::Body, if lit { BG } else { INK }, 0);
    }

    /// A small arrow button with a word under the arrow saying what it steps; dim when there is nowhere to step.
    pub(super) fn arrow(c: &mut Canvas, r: Rect, arrow: &str, what: &str, live: bool) {
        Ui::panel(c, r, PANEL, EDGE);
        if what.is_empty() {
            Ui::text(c, arrow, r.x + r.w / 2, r.y + r.h / 2 - Size::Body.px() / 2, Size::Body, INK, 0);
        } else {
            // (a 56 px button has the arrow 6 px down and the word 34 px down; a lower one closes up)
            Ui::text(c, arrow, r.x + r.w / 2, r.y + 6 - (56 - r.h).max(0) / 2, Size::Body, if live { INK } else { EDGE }, 0);
            Ui::text(c, what, r.x + r.w / 2, r.y + r.h - 22, Size::Label, DIM, 0);
        }
    }

    /// The focused value as (label, normalised position, text).
    fn current(&self, sh: &Shared) -> (String, f32, String) {
        if self.page == Page::Block {
            let s = spec(self.patch.nodes[self.sel].kind);
            return match s.knobs.get(self.knob_sel) {
                Some((name, _)) => {
                    let n = sh.knob_n(self.sel, self.knob_sel);
                    (format!("{} {}", s.name, name.to_uppercase()), n, format!("{:.0}%", n * 100.0))
                }
                None => (s.name.to_string(), 0.0, "NO DIALS".into()),
            };
        }
        let p = self.focus;
        (DEFS[p].label.to_uppercase(), sh.n(p), show(p, sh.n(p)))
    }

    fn dock(&self, c: &mut Canvas, sh: &Shared, zs: &[(Hit, Rect)]) {
        for (h, r) in zs {
            match h {
                Hit::Strip => {
                    Ui::panel(c, *r, PANEL, EDGE);
                    let (l, n, t) = self.current(sh);
                    Ui::text(c, &format!("{l}  {t}"), r.x + 14, r.y + 6, Size::Body, INK, -1);
                    Ui::bar(c, r.x + 14, r.y + r.h - 16, r.w - 28, n, GREEN);
                }
                Hit::Minus => Ui::button(c, *r, "-", false),
                Hit::Plus => Ui::button(c, *r, "+", false),
                Hit::Fine => Ui::button(c, *r, if self.fine { "FINE" } else { "COARSE" }, self.fine),
                Hit::Cold => Ui::button(c, *r, "COLD START", sh.pick(P_WARM) == 1 && sh.rise[0].get() < 0.5),
                Hit::Service => Ui::button(c, *r, "SERVICE", false),
                Hit::Drama => Ui::button(c, *r, if sh.drama_on() { "DRAMA ON" } else { "DRAMA OFF" }, sh.drama_on()),
                Hit::SafeReset => Ui::button(c, *r, "SAFE RESET", sh.drama_on() && sh.failed.iter().any(|f| f.load(Relaxed) != NO_PIN)),
                Hit::PrevBlock => Ui::button(c, *r, "< BLOCK", false),
                Hit::NextBlock => Ui::button(c, *r, "BLOCK >", false),
                _ => {}
            }
        }
    }

    /// The error in `err_unit` of the first oscillator at C6 (pure function of its parts), if the patch has one.
    pub fn osc_error(&self, sh: &Shared) -> Option<f32> {
        let (b, _) = self.patch.nodes.iter().enumerate().find(|(_, n)| matches!(n.kind, Kind::CoreSaw | Kind::CorePulse | Kind::Sine | Kind::TwinCore))?;
        let u = self.unit_of(sh, b);
        let (env, th) = (sh.env_now(), sh.rises());
        let knob: [f32; MAXK] = std::array::from_fn(|k| sh.knob_n(b, k));
        Some(u.metric(&Upd { env: &env, th: &th, rail: Rail::NOMINAL, sr: 48_000.0 }, &knob))
    }

    pub fn paint(&mut self, c: &mut Canvas, f: &Frame) {
        let sh = f.sh;
        self.sample_drift(sh);
        c.fill(BG);
        self.sel = self.sel.min(self.patch.nodes.len() - 1);
        let zs = self.zones();
        for (h, r) in &zs {
            if let Hit::Tab(p) = h {
                let on = *p == self.page;
                Ui::panel(c, *r, if on { GREEN } else { PANEL }, if on { GREEN } else { EDGE });
                Ui::text(c, p.name(), r.x + r.w / 2, r.y + r.h / 2 - Size::Body.px() / 2, Size::Body, if on { BG } else { INK }, 0);
            }
        }
        Ui::text(c, "CIRCUITS", W - 12, 14, Size::Title, INK, 1);
        if sh.drama_on() {
            Ui::text(c, "DRAMA ON: PARTS MAY FAIL", W - 12, 44, Size::Label, AMBER, 1);
        }
        match self.page {
            Page::Patch => self.paint_patch(c, sh, &zs),
            Page::Block => self.paint_block(c, sh, &zs),
            Page::Play => self.paint_play(c, sh, &zs),
            Page::Env => self.paint_env(c, sh, &zs),
            Page::Wear => self.paint_wear(c, sh, &zs),
            Page::Bench => self.bench.paint(c, &sh.env_now(), sh.rise[2].get(), &zs),
        }
        // the always-on readout line (PATCH shares it with the key to the cables, so it leaves the pair's warmth out)
        let age = sh.age_eff.get();
        let pair = if self.page == Page::Patch { String::new() } else { format!("PAIR +{:.1} K   ", sh.rise[0].get()) };
        let gap = if self.page == Page::Patch { "  " } else { "   " };
        let line = format!(
            "UNIT {:04}{gap}AGE {:.0} YR{gap}{:.0} C{gap}{pair}VOICES {}{gap}{}{gap}CPU {:.0}%",
            sh.serial_eff.load(Relaxed),
            age_years(age),
            sh.temp_eff.get(),
            sh.voices.load(Relaxed),
            QUALITY[(sh.q_eff.load(Relaxed) as usize).min(2)],
            sh.load.get() * 100.0 * CPU_BUDGET
        );
        Ui::text(c, &line, 12, H - 30, Size::Label, DIM, -1);
        if self.page == Page::Patch {
            // the key: what each kind of cable looks like
            let mut x = 496;
            for (class, normalled, word) in [(Class::Audio, false, "AUDIO"), (Class::Cv, false, "CV"), (Class::Gate, false, "GATE"), (Class::Audio, true, "KEYS")] {
                let st = pv::cable_style(class, normalled);
                for s in 0..6usize {
                    if s % (st.on + st.off) < st.on {
                        c.line((x + s as i32 * 5) as f32, (H - 22) as f32, (x + s as i32 * 5 + 4) as f32, (H - 22) as f32, st.width, if normalled { DIM } else { st.colour });
                    }
                }
                Ui::text(c, word, x + 36, H - 30, Size::Label, DIM, -1);
                x += 36 + text_w(word, Size::Label.font(), 1) + 10;
            }
        }
    }

    /// The colour of a jack or a cable of this class.
    fn class_colour(class: Class) -> u32 {
        pv::cable_style(class, false).colour
    }

    /// One block card of the PATCH canvas: picture, name, number, jacks on the edges and the health of its parts.
    fn card(c: &mut Canvas, r: Rect, kind: Kind, name: &str, number: usize, h: Option<&Health>, state: (bool, bool)) {
        let (on, candidate) = state;
        Ui::panel(c, r, if on { PANEL_HI } else { PANEL }, if on { GREEN } else if candidate { AMBER } else { EDGE });
        Ui::text(c, name, r.x + 10, r.y + 6, Size::Label, INK, -1);
        pv::draw_glyph(c, pv::glyph_of(kind), r.x + 12, r.y + 31, if on { GREEN } else { TEAL });
        Ui::text(c, &format!("#{number}"), r.x + 40, r.y + 30, Size::Label, DIM, -1);
        match h {
            Some(h) if h.parts > 0 => {
                // the wear of its most worn part: a bar and a number, amber from the half-way mark
                Ui::bar(c, r.x + 12, r.y + 64, 44, h.wear, if h.wear >= 0.5 { AMBER } else { GREEN });
                Ui::text(c, &format!("{:.0}%", h.wear * 100.0), r.x + r.w - 12, r.y + 54, Size::Label, if h.wear >= 0.5 { AMBER } else { DIM }, 1);
            }
            _ => Ui::text(c, "IDEAL", r.x + r.w - 12, r.y + 54, Size::Label, DIM, 1),
        }
    }

    fn paint_patch(&mut self, c: &mut Canvas, sh: &Shared, zs: &[(Hit, Rect)]) {
        // the bench the cards sit on: a dark board with a faint grid
        c.rrect(pv::CANVAS.x - 4, pv::CANVAS.y - 4, pv::CANVAS.w + 8, pv::CANVAS.h + 8, 4.0, BENCH);
        if self.adding {
            self.paint_sheet(c, zs);
            return;
        }
        for gy in 0..pv::CANVAS.h / 26 {
            for gx in 0..pv::CANVAS.w / 26 {
                c.rect(pv::CANVAS.x + 12 + gx * 26, pv::CANVAS.y + 12 + gy * 26, 2, 2, GRID);
            }
        }
        let health: Vec<Health> = self.health_cached(sh).to_vec();
        let lay = pv::layout(&self.patch);
        let scroll = self.scroll.min(lay.max_scroll());
        self.scroll = scroll;
        let n = self.patch.nodes.len();
        let kind = |b: usize| self.patch.nodes[b].kind;
        // cables first, so the cards sit on top: the normalled ones faint, then the patched ones, the selected block's last
        let jack = |cb: &Cable| (pv::port(pv::card_at(lay.cell[cb.from], scroll), true, cb.out), pv::port(pv::card_at(lay.cell[cb.to], scroll), false, cb.inp));
        for cb in self.patch.normals() {
            let (a, b) = jack(&cb);
            pv::draw_cable(c, a, b, pv::cable_style(Class::Cv, true), false);
        }
        for pass in 0..2 {
            for (i, cb) in self.patch.cables.iter().enumerate() {
                let mine = cb.from == self.sel || cb.to == self.sel;
                if mine != (pass == 1) || cb.from >= n || cb.to >= n {
                    continue;
                }
                let (a, b) = jack(cb);
                let mut st = pv::cable_style(spec(kind(cb.from)).outs[cb.out].class, false);
                if mine {
                    st.width += 1.0;
                }
                pv::draw_cable(c, a, b, st, lay.feedback.get(i).copied().unwrap_or(false));
            }
        }
        let all: Vec<Cable> = self.patch.cables.iter().copied().chain(self.patch.normals()).collect();
        for (h, r) in zs {
            let Hit::Block(b) = h else { continue };
            let s = spec(kind(*b));
            let on = *b == self.sel;
            Ui::card(c, *r, kind(*b), &self.block_name(*b), b + 1, health.get(*b), (on, self.armed.is_some() && !s.outs.is_empty()));
            for (j, jk) in s.ins.iter().enumerate() {
                let patched = self.patch.cables.iter().any(|cb| cb.to == *b && cb.inp == j);
                let at = pv::port(*r, false, j);
                if on && self.armed == Some(j) {
                    c.ring(at.0, at.1, pv::PORT_R + 4.0, 2.0, GREEN);
                }
                pv::draw_port(c, at, jk.class, if patched { Ui::class_colour(jk.class) } else { DIM });
            }
            for (j, jk) in s.outs.iter().enumerate() {
                let used = all.iter().any(|cb| cb.from == *b && cb.out == j);
                pv::draw_port(c, pv::port(*r, true, j), jk.class, if used { Ui::class_colour(jk.class) } else { DIM });
            }
        }
        // more columns than fit: say which are in view
        if lay.cols > pv::COLS {
            let t = format!("COLUMNS {}-{} OF {}", scroll + 1, scroll + pv::COLS, lay.cols);
            let w = text_w(&t, Size::Label.font(), 1);
            c.rect(pv::CANVAS.x + pv::CANVAS.w - w - 12, pv::CANVAS.y + pv::CANVAS.h - 20, w + 12, 20, BENCH);
            Ui::text(c, &t, pv::CANVAS.x + pv::CANVAS.w - 6, pv::CANVAS.y + pv::CANVAS.h - 18, Size::Label, DIM, 1);
        }
        let s = spec(kind(self.sel));
        for (h, r) in zs {
            match h {
                Hit::InJack(j) => {
                    let on = self.armed == Some(*j);
                    Ui::panel(c, *r, if on { PANEL_HI } else { PANEL }, if on { GREEN } else { EDGE });
                    Ui::text(c, s.ins[*j].name, r.x + 10, r.y + 8, Size::Label, INK, -1);
                    pv::draw_port(c, ((r.x + r.w - 16) as f32, (r.y + 16) as f32), s.ins[*j].class, Ui::class_colour(s.ins[*j].class));
                    Ui::text(c, &self.jack_source(*j), r.x + 10, r.y + 30, Size::Label, DIM, -1);
                }
                Hit::Add => Ui::button(c, *r, "ADD", false),
                Hit::Del => {
                    if self.confirm_del {
                        Ui::panel(c, *r, PANEL_HI, AMBER);
                        Ui::text(c, "SURE?", r.x + r.w / 2, r.y + r.h / 2 - Size::Body.px() / 2, Size::Body, AMBER, 0);
                    } else {
                        Ui::button(c, *r, "DELETE", false)
                    }
                }
                Hit::ScrollPrev => Ui::arrow(c, *r, "<", "VIEW", scroll > 0),
                Hit::ScrollNext => Ui::arrow(c, *r, ">", "VIEW", scroll < lay.max_scroll()),
                Hit::CollPrev => Ui::arrow(c, *r, "<", "", true),
                Hit::CollNext => Ui::arrow(c, *r, ">", "", true),
                _ => {}
            }
        }
        if s.ins.is_empty() {
            Ui::text(c, &format!("#{} {} HAS NO INPUTS", self.sel + 1, s.name), 12, PATCH_BAR_Y + 20, Size::Label, DIM, -1);
        }
        let ci = sh.pick(P_COLL).min(collections::count() - 1);
        Ui::text(c, &Ui::collection_line(ci), 76, PATCH_ROW_Y + 4, Size::Label, INK, -1);
        let (hint, col) = if !self.status.is_empty() { (self.status.as_str(), AMBER) } else { (self.hint_line(), DIM) };
        Ui::text(c, hint, 76, PATCH_ROW_Y + 26, Size::Label, col, -1);
    }

    /// What the jack button says its jack is fed by: `#2 SAW` for a cable, `(#1 GATE)` for a normalled jack.
    pub fn jack_source(&self, j: usize) -> String {
        let name = |cb: &Cable| spec(self.patch.nodes[cb.from].kind).outs.get(cb.out).map_or("?", |o| o.name);
        if let Some(cb) = self.patch.cables.iter().find(|cb| cb.to == self.sel && cb.inp == j) {
            format!("#{} {}", cb.from + 1, name(cb))
        } else if let Some(cb) = self.patch.normals().iter().find(|cb| cb.to == self.sel && cb.inp == j) {
            format!("(#{} {})", cb.from + 1, name(cb))
        } else {
            "FREE".to_string()
        }
    }

    /// The collection's name and its one-line lesson, as the PATCH page shows them.
    pub fn collection_line(ci: usize) -> String {
        format!("{}: {}", collections::NAMES[ci], collections::LESSONS[ci])
    }

    /// The line that says what a tap will do next.
    pub fn hint_line(&self) -> &'static str {
        if self.adding {
            HINT_ADD
        } else if self.confirm_del {
            HINT_DELETE
        } else if self.armed.is_some() {
            HINT_ARMED
        } else {
            HINT_IDLE
        }
    }

    /// The ADD sheet: every kind of block as a tile with its picture, over the canvas.
    fn paint_sheet(&mut self, c: &mut Canvas, zs: &[(Hit, Rect)]) {
        let page = self.pick_page.min(Ui::pick_pages() - 1);
        for (h, r) in zs {
            match h {
                Hit::Pick(i) => {
                    let Some(k) = KINDS.get(page * PICKS + i) else { continue };
                    let s = spec(*k);
                    Ui::panel(c, *r, PANEL, EDGE);
                    pv::draw_glyph(c, pv::glyph_of(*k), r.x + 10, r.y + 9, TEAL);
                    Ui::text(c, s.name, r.x + 36, r.y + 8, Size::Label, INK, -1);
                    Ui::text(c, &format!("{} IN {} OUT", s.ins.len(), s.outs.len()), r.x + 10, r.y + 32, Size::Label, DIM, -1);
                }
                Hit::PickPrev => Ui::button(c, *r, "< MORE", false),
                Hit::PickNext => Ui::button(c, *r, "MORE >", false),
                Hit::PickCancel => Ui::button(c, *r, "CANCEL", false),
                _ => {}
            }
        }
        Ui::text(c, &format!("PAGE {} OF {}", page + 1, Ui::pick_pages()), 304, PATCH_BAR_Y + 20, Size::Label, DIM, -1);
        Ui::text(c, HINT_ADD, 76, PATCH_ROW_Y + 26, Size::Label, DIM, -1);
    }

    fn paint_block(&mut self, c: &mut Canvas, sh: &Shared, zs: &[(Hit, Rect)]) {
        let s = spec(self.patch.nodes[self.sel].kind);
        for (h, r) in zs {
            if let Hit::Knob(k) = h {
                let on = *k == self.knob_sel;
                Ui::panel(c, *r, if on { PANEL_HI } else { PANEL }, if on { GREEN } else { EDGE });
                let n = sh.knob_n(self.sel, *k);
                Ui::text(c, &s.knobs[*k].0.to_uppercase(), r.x + 14, r.y + 8, Size::Label, DIM, -1);
                Ui::text(c, &format!("{:.0}%", n * 100.0), r.x + 14, r.y + 28, Size::Body, INK, -1);
                Ui::bar(c, r.x + 14, r.y + r.h - 12, r.w - 28, n, TEAL);
            }
        }
        self.dock(c, sh, zs);
        // the parts, by how much of the block's error each is responsible for
        let b = self.sel;
        // the screen's copy carries the player's own wear and redraws, so this list agrees with the WEAR page
        let u = self.unit_of(sh, b);
        let names = self.part_names(b);
        let (env, th) = (sh.env_now(), sh.rises());
        let knob: [f32; MAXK] = std::array::from_fn(|k| sh.knob_n(b, k));
        let upd = Upd { env: &env, th: &th, rail: Rail::NOMINAL, sr: 48_000.0 };
        pv::draw_glyph(c, pv::glyph_of(s.kind), 404, 73, TEAL);
        Ui::text(c, &format!("#{} {}", b + 1, s.name), 430, 72, Size::Label, INK, -1);
        Ui::text(c, "WEAR", 600, 72, Size::Label, DIM, -1);
        if u.part_count() == 0 {
            Ui::text(c, "NO PARTS: AN IDEAL BLOCK", 404, 100, Size::Label, DIM, -1);
        } else {
            let mut rows: Vec<(usize, f32)> = contributions(u.as_ref(), &upd, &knob).into_iter().enumerate().collect();
            rows.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
            Ui::text(c, &format!("{} IF NEW", s.err_unit), 784, 72, Size::Label, DIM, 1);
            for (n, (i, err)) in rows.iter().enumerate().take(8) {
                let y = 96 + n as i32 * 24;
                let w = u.part(*i).wear_eff(env.age);
                Ui::text(c, names.get(*i).map_or("PART", String::as_str), 404, y, Size::Label, INK, -1);
                Ui::bar(c, 560, y + 5, 60, w, GREEN);
                Ui::text(c, &format!("{:.0}%", w * 100.0), 628, y, Size::Label, DIM, -1);
                Ui::text(c, &format!("{err:+.2}"), 784, y, Size::Label, INK, 1);
            }
            let total = u.metric(&upd, &knob);
            Ui::text(c, &format!("TOTAL ERROR {total:+.2} {}", s.err_unit), 404, 292, Size::Label, if total.abs() > 10.0 { AMBER } else { INK }, -1);
        }
    }

    fn paint_play(&mut self, c: &mut Canvas, sh: &Shared, zs: &[(Hit, Rect)]) {
        for (h, r) in zs {
            match h {
                Hit::Cell(p) => self.tile(c, sh, *r, *p),
                Hit::Pad(k) => {
                    let on = self.pad_down == Some(*k);
                    Ui::panel(c, *r, if on { GREEN } else { PANEL }, if on { GREEN } else { EDGE });
                    Ui::text(c, &note_name(PAD_NOTES[*k]), r.x + r.w / 2, r.y + r.h / 2 - Size::Body.px() / 2, Size::Body, if on { BG } else { INK }, 0);
                }
                _ => {}
            }
        }
        let strip: Vec<_> = zs.iter().filter(|(h, _)| matches!(h, Hit::Strip)).cloned().collect();
        self.dock(c, sh, &strip);
        let l = match self.osc_error(sh) {
            Some(e) => format!("OSC 1 ERROR AT C6 {:+.1} CENTS. THE ERROR COMES FROM THE PARTS, SEE BLOCK", e),
            None => "NO OSCILLATOR IN THIS PATCH".to_string(),
        };
        Ui::text(c, &l, 12, 420, Size::Label, DIM, -1);
    }

    fn paint_wear(&mut self, c: &mut Canvas, sh: &Shared, zs: &[(Hit, Rect)]) {
        let env = sh.env_now();
        let supply = self.wear_block >= self.patch.nodes.len();
        let (slot_b, _) = self.wear_slot();
        // the parts as the audio side has them: the screen's own copy of the block, with the same overrides applied
        let (names, mut parts): (Vec<String>, Vec<super::model::Part>) = if supply {
            (vec!["RESERVOIR".to_string()], vec![make_supply(env.serial).reservoir])
        } else {
            let u = make_node(&self.patch.nodes[self.wear_block], env.serial, (self.wear_block as u32) << 8);
            (self.part_names(self.wear_block), (0..u.part_count().min(PART_SLOTS)).map(|i| u.part(i)).collect())
        };
        for (i, p) in parts.iter_mut().enumerate() {
            if let Some(w) = sh.part_wear(slot_b, i) {
                p.wear = super::model::Wear::Local(w);
            }
        }
        let title = if supply { "SUPPLY".to_string() } else { format!("#{} {}", self.wear_block + 1, spec(self.patch.nodes[self.wear_block].kind).name) };
        Ui::text(c, &format!("{title}: TAP A PART, THEN CHANGE ITS WEAR"), 12, 76, Size::Label, INK, -1);
        for (h, r) in zs {
            match h {
                Hit::Part(i) => {
                    let on = *i == self.part_sel;
                    Ui::panel(c, *r, if on { PANEL_HI } else { PANEL }, if on { GREEN } else { EDGE });
                    let w = parts.get(*i).map_or(0.0, |p| p.wear_eff(env.age));
                    let own = sh.part_wear(slot_b, *i).is_some();
                    Ui::text(c, names.get(*i).map_or("PART", String::as_str), r.x + 12, r.y + 4, Size::Label, INK, -1);
                    Ui::text(c, &format!("{:.0}% {}", w * 100.0, if own { "OWN" } else { "AGE" }), r.x + 12, r.y + 26, Size::Label, DIM, -1);
                    Ui::bar(c, r.x + 150, r.y + 21, r.w - 170, w, if own { TEAL } else { GREEN });
                }
                Hit::WearDown => Ui::button(c, *r, "WEAR -", false),
                Hit::WearUp => Ui::button(c, *r, "WEAR +", false),
                Hit::PartNew => Ui::button(c, *r, "NEW", false),
                Hit::PartReplace => Ui::button(c, *r, "REPLACE", false),
                Hit::PartRedraw => Ui::button(c, *r, "REDRAW", false),
                Hit::PartAge => Ui::button(c, *r, "AGE", false),
                Hit::PrevBlock => Ui::button(c, *r, "< BLOCK", false),
                Hit::NextBlock => Ui::button(c, *r, "BLOCK >", false),
                _ => {}
            }
        }
        Ui::text(c, "NEW: wear 0, same part.  REPLACE: wear 0, another part from the bin.", 12, 284, Size::Label, DIM, -1);
        Ui::text(c, "REDRAW: another part, same wear.  AGE: back to the global AGE.", 12, 302, Size::Label, DIM, -1);
    }

    fn paint_env(&mut self, c: &mut Canvas, sh: &Shared, zs: &[(Hit, Rect)]) {
        for (h, r) in zs {
            if let Hit::Cell(p) = h {
                self.tile(c, sh, *r, *p);
            }
        }
        self.dock(c, sh, zs);
        // the wear map: every block of the patch as a cell that fills with the wear of its most worn part
        let health: Vec<Health> = self.health_cached(sh).to_vec();
        let m = ENV_MAP;
        Ui::panel(c, m, BENCH, EDGE);
        Ui::text(c, "WEAR MAP", m.x + 10, m.y + 6, Size::Label, DIM, -1);
        for (b, h) in health.iter().enumerate() {
            let cell = Ui::map_cell(b);
            c.rect(cell.x, cell.y, cell.w, cell.h, PANEL);
            let fill = (cell.h as f32 * h.wear) as i32;
            c.rect(cell.x, cell.y + cell.h - fill, cell.w, fill, if h.wear >= 0.5 { 0x5A3C08 } else { 0x17502A });
            Ui::text(c, &format!("{}", b + 1), cell.x + cell.w / 2, cell.y + 3, Size::Label, INK, 0);
        }
        if let Some(b) = Ui::worst_block(&health) {
            let s = spec(self.patch.nodes[b].kind);
            let t = format!("#{} {} {:.0}%", b + 1, s.name, health[b].wear * 100.0);
            Ui::text(c, &t, m.x + 100, m.y + 6, Size::Label, if health[b].wear >= 0.5 { AMBER } else { INK }, -1);
        }
        // with one row of cells there is room to say what the selected block's wear costs, in its own unit
        if health.len() <= 12 {
            if let Some(h) = health.get(self.sel) {
                let s = spec(self.patch.nodes[self.sel].kind);
                Ui::text(c, &Ui::map_line(self.sel, s, h), m.x + 10, m.y + 70, Size::Label, INK, -1);
            }
        }
        // the drift scope: the first oscillator's pitch error over the last two minutes of audio
        let r = ENV_SCOPE;
        Ui::panel(c, r, BENCH, EDGE);
        let now = self.osc_error(sh);
        let head = match now {
            Some(e) => format!("DRIFT OSC 1 {e:+.1} CENTS"),
            None => "DRIFT: NO OSCILLATOR".to_string(),
        };
        Ui::text(c, &head, r.x + 10, r.y + 6, Size::Label, DIM, -1);
        Ui::text(c, &format!("SERVICES {}", sh.service_count.load(Relaxed)), r.x + r.w - 10, r.y + 6, Size::Label, DIM, 1);
        let (top, bot) = (r.y + 28, r.y + r.h - 8);
        let mid = (top + bot) / 2;
        let span = self.drift.iter().fold(1.0f32, |m, v| m.max(v.abs()));
        c.rect(r.x + 10, mid, r.w - 20, 1, EDGE);
        Ui::text(c, &format!("+-{span:.0}"), r.x + r.w - 10, bot - 16, Size::Label, DIM, 1);
        let at = |i: usize, v: f32| ((r.x + 10) as f32 + i as f32 * (r.w - 70) as f32 / DRIFT_POINTS as f32, mid as f32 - v / span * (bot - top) as f32 * 0.5);
        for i in 1..self.drift.len() {
            let (a, b) = (at(i - 1, self.drift[i - 1]), at(i, self.drift[i]));
            c.line(a.0, a.1, b.0, b.1, 2.0, GREEN);
        }
    }

    /// What the wear map says about one block: its error now, in the block's own unit.
    pub fn map_line(b: usize, s: &Spec, h: &Health) -> String {
        if h.parts == 0 {
            format!("#{} {} HAS NO PARTS", b + 1, s.name)
        } else {
            format!("#{} {} {:+.1} {}", b + 1, s.name, h.err, s.err_unit)
        }
    }

    /// The cell of block `b` on the wear map: two rows of twelve.
    pub fn map_cell(b: usize) -> Rect {
        Rect::new(ENV_MAP.x + 10 + (b as i32 % 12) * 31, ENV_MAP.y + 30 + (b as i32 / 12) * 33, 28, 30)
    }
}
