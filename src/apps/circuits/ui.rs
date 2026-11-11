//! The Circuits screen: an 800x480 self-drawn canvas for the 5 inch touch display. Layout is data (`build`), so the
//! tests can assert every zone. Five pages: PATCH (the blocks and the cables between them, collections), BLOCK (one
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
use crate::apps::pedalboard::canvas::{Canvas, Fnt};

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
}
pub const PAGES: [Page; 5] = [Page::Patch, Page::Block, Page::Play, Page::Env, Page::Wear];
impl Page {
    pub fn name(self) -> &'static str {
        match self {
            Page::Patch => "PATCH",
            Page::Block => "BLOCK",
            Page::Play => "PLAY",
            Page::Env => "ENV",
            Page::Wear => "WEAR",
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
    Pad(usize),
    /// a block box on the PATCH page
    Block(usize),
    /// an input jack row of the selected block
    InJack(usize),
    CollPrev,
    CollNext,
    KindPrev,
    KindNext,
    Add,
    Del,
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

const DOCK_ENV: i32 = 284;
const DOCK_BLOCK: i32 = 312;
const STRIP_PLAY: i32 = 352;
/// The controls the PLAY page shows, in the order of the tiles and of the D-pad.
pub const PLAY_CELLS: [usize; 10] = [P_LEVEL, P_PIN, P_PIN + 1, P_PIN + 2, P_PIN + 3, P_PIN + 4, P_PIN + 5, P_PIN + 6, P_PIN + 7, P_COLL];
pub const ENV_CELLS: [usize; 6] = [P_AGE, P_TEMP, P_WARM, P_SERIAL, P_CHAOS, P_QUALITY];

/// Every touch zone a page can have, in drawing order (the PATCH and BLOCK pages show only as many blocks, jacks and
/// knobs as the patch has; `Ui::zones` filters).
pub fn build(page: Page) -> Vec<(Hit, Rect)> {
    let mut z: Vec<(Hit, Rect)> = Vec::new();
    for (i, p) in PAGES.iter().enumerate() {
        z.push((Hit::Tab(*p), Rect::new(8 + i as i32 * 120, 8, 112, 52)));
    }
    let dock = |z: &mut Vec<(Hit, Rect)>, y: i32, extra: &[(Hit, Rect)]| {
        z.push((Hit::Strip, Rect::new(8, y, 784, 56)));
        z.push((Hit::Minus, Rect::new(8, y + 64, 96, 56)));
        z.push((Hit::Plus, Rect::new(112, y + 64, 96, 56)));
        z.push((Hit::Fine, Rect::new(216, y + 64, 136, 56)));
        z.extend_from_slice(extra);
    };
    match page {
        Page::Patch => {
            for b in 0..MAX_BLOCKS {
                z.push((Hit::Block(b), Rect::new(8 + (b as i32 % 8) * 99, 72 + (b as i32 / 8) * 64, 91, 56)));
            }
            for j in 0..MAXI {
                z.push((Hit::InJack(j), Rect::new(8 + j as i32 * 198, 288, 190, 48)));
            }
            z.push((Hit::CollPrev, Rect::new(8, 344, 64, 56)));
            z.push((Hit::CollNext, Rect::new(80, 344, 64, 56)));
            z.push((Hit::KindPrev, Rect::new(160, 344, 64, 56)));
            z.push((Hit::KindNext, Rect::new(232, 344, 64, 56)));
            z.push((Hit::Add, Rect::new(304, 344, 240, 56)));
            z.push((Hit::Del, Rect::new(552, 344, 140, 56)));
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
        Page::Env => {
            for (k, p) in ENV_CELLS.iter().enumerate() {
                z.push((Hit::Cell(*p), Rect::new(8 + (k as i32 % 3) * 256, 72 + (k as i32 / 3) * 104, 248, 96)));
            }
            dock(&mut z, DOCK_ENV, &[(Hit::Cold, Rect::new(360, DOCK_ENV + 64, 200, 56)), (Hit::Service, Rect::new(568, DOCK_ENV + 64, 224, 56))]);
        }
    }
    z
}

pub struct Frame<'a> {
    pub sh: &'a Shared,
}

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
    pub kind_pick: usize,
    /// the WEAR page: which block (the supply is one past the last) and which of its parts
    pub wear_block: usize,
    pub part_sel: usize,
    pub status: String,
    unit: Option<(u32, usize, Kind, Box<dyn BlockImpl>)>,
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
            kind_pick: 1,
            wear_block: 0,
            part_sel: 0,
            status: String::new(),
            unit: None,
        }
    }

    pub fn zones(&self) -> Vec<(Hit, Rect)> {
        let n = self.patch.nodes.len();
        let nin = spec(self.patch.nodes[self.sel.min(n - 1)].kind).ins.len();
        let nk = self.sel_knobs();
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
            spec(self.patch.nodes[self.wear_block].kind).parts.len().min(PART_SLOTS)
        }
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
        self.knob_sel = self.knob_sel.min(self.sel_knobs().saturating_sub(1));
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
                let u = make(self.patch.nodes[b].kind, serial, (b as u32) << 8);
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

    pub fn add_block(&mut self, sh: &Shared) {
        if self.patch.nodes.len() >= MAX_BLOCKS {
            self.status = "PATCH IS FULL".into();
            return;
        }
        self.pull_knobs(sh);
        let i = self.patch.add(KINDS[self.kind_pick % KINDS.len()]);
        self.select(i);
        self.dirty = true;
    }

    pub fn delete_block(&mut self, sh: &Shared) {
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
        match self.hit(x, y) {
            Some(Hit::Tab(p)) => self.goto(p),
            Some(Hit::Cell(p)) => self.focus = p,
            Some(Hit::Knob(k)) => self.knob_sel = k,
            Some(Hit::Strip) => self.strip_set(sh, x),
            Some(Hit::Minus) => self.turn(sh, -1, false),
            Some(Hit::Plus) => self.turn(sh, 1, false),
            Some(Hit::Fine) => self.fine = !self.fine,
            Some(Hit::Cold) => Ui::cold_start(sh),
            Some(Hit::Service) => Ui::service(sh),
            Some(Hit::Block(b)) => {
                if self.armed.is_some() {
                    self.wire_from(sh, b);
                } else {
                    self.select(b);
                }
            }
            Some(Hit::InJack(j)) => self.jack_tapped(sh, j),
            Some(Hit::CollPrev) => Ui::nudge(sh, P_COLL, -1, false),
            Some(Hit::CollNext) => Ui::nudge(sh, P_COLL, 1, false),
            Some(Hit::KindPrev) => self.kind_pick = (self.kind_pick + KINDS.len() - 1) % KINDS.len(),
            Some(Hit::KindNext) => self.kind_pick = (self.kind_pick + 1) % KINDS.len(),
            Some(Hit::Add) => self.add_block(sh),
            Some(Hit::Del) => self.delete_block(sh),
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
        if self.hit(x, y) == Some(Hit::Strip) {
            self.strip_set(sh, x);
        }
    }

    pub fn up(&mut self, sh: &Shared) {
        if let Some(k) = self.pad_down.take() {
            sh.note_off(PAD_NOTES[k]);
        }
    }

    // ---- painting ----

    fn text(c: &mut Canvas, s: &str, x: i32, y: i32, size: Size, col: u32, align: i8) {
        c.text(s, x, y, size.font(), 1, col, align);
    }

    fn panel(c: &mut Canvas, r: Rect, fill: u32, edge: u32) {
        c.rrect(r.x, r.y, r.w, r.h, 3.0, edge);
        c.rrect(r.x + 2, r.y + 2, r.w - 4, r.h - 4, 2.0, fill);
    }

    fn bar(c: &mut Canvas, x: i32, y: i32, w: i32, n: f32, col: u32) {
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

    fn button(c: &mut Canvas, r: Rect, label: &str, lit: bool) {
        Ui::panel(c, r, if lit { GREEN } else { PANEL }, if lit { GREEN } else { EDGE });
        Ui::text(c, label, r.x + r.w / 2, r.y + r.h / 2 - Size::Body.px() / 2, Size::Body, if lit { BG } else { INK }, 0);
    }

    /// A small arrow button with a word under the arrow saying what it steps.
    fn arrow(c: &mut Canvas, r: Rect, arrow: &str, what: &str) {
        Ui::panel(c, r, PANEL, EDGE);
        Ui::text(c, arrow, r.x + r.w / 2, r.y + 6, Size::Body, INK, 0);
        Ui::text(c, what, r.x + r.w / 2, r.y + 34, Size::Label, DIM, 0);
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
                None => (s.name.to_string(), 0.0, "NO KNOBS".into()),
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
                Hit::Service => Ui::button(c, *r, "SERVICE (TRIM)", false),
                Hit::PrevBlock => Ui::button(c, *r, "< BLOCK", false),
                Hit::NextBlock => Ui::button(c, *r, "BLOCK >", false),
                _ => {}
            }
        }
    }

    /// The error in `err_unit` of the first oscillator at C6 (pure function of its parts), if the patch has one.
    pub fn osc_error(&self, sh: &Shared) -> Option<f32> {
        let (b, n) = self.patch.nodes.iter().enumerate().find(|(_, n)| matches!(n.kind, Kind::CoreSaw | Kind::CorePulse | Kind::Sine))?;
        let u = make(n.kind, sh.serial_eff.load(std::sync::atomic::Ordering::Relaxed), (b as u32) << 8);
        let (env, th) = (sh.env_now(), sh.rises());
        let knob: [f32; MAXK] = std::array::from_fn(|k| sh.knob_n(b, k));
        Some(u.metric(&Upd { env: &env, th: &th, rail: Rail::NOMINAL, sr: 48_000.0 }, &knob))
    }

    pub fn paint(&mut self, c: &mut Canvas, f: &Frame) {
        let sh = f.sh;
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
        match self.page {
            Page::Patch => self.paint_patch(c, sh, &zs),
            Page::Block => self.paint_block(c, sh, &zs),
            Page::Play => self.paint_play(c, sh, &zs),
            Page::Env => self.paint_env(c, sh, &zs),
            Page::Wear => self.paint_wear(c, sh, &zs),
        }
        // the always-on readout line
        let age = sh.age_eff.get();
        let line = format!(
            "UNIT {:04}   AGE {:.0} YR   {:.0} C   PAIR +{:.1} K   VOICES {}   {}   CPU {:.0}%",
            sh.serial_eff.load(std::sync::atomic::Ordering::Relaxed),
            age_years(age),
            sh.temp_eff.get(),
            sh.rise[0].get(),
            sh.voices.load(std::sync::atomic::Ordering::Relaxed),
            QUALITY[(sh.q_eff.load(std::sync::atomic::Ordering::Relaxed) as usize).min(2)],
            sh.load.get() * 100.0 * CPU_BUDGET
        );
        Ui::text(c, &line, 12, H - 30, Size::Label, DIM, -1);
    }

    fn paint_patch(&mut self, c: &mut Canvas, sh: &Shared, zs: &[(Hit, Rect)]) {
        let boxes: Vec<(usize, Rect)> = zs.iter().filter_map(|(h, r)| if let Hit::Block(b) = h { Some((*b, *r)) } else { None }).collect();
        let at = |b: usize| boxes.iter().find(|(i, _)| *i == b).map(|(_, r)| r.centre());
        // cables first, so the boxes sit on top: patched ones bright, the normalled ones dim
        for cb in self.patch.normals() {
            if let (Some(a), Some(b)) = (at(cb.from), at(cb.to)) {
                c.line(a.0, a.1, b.0, b.1, 1.0, EDGE);
            }
        }
        for cb in &self.patch.cables {
            if let (Some(a), Some(b)) = (at(cb.from), at(cb.to)) {
                c.line(a.0, a.1, b.0, b.1, 3.0, TEAL);
            }
        }
        for (b, r) in &boxes {
            let on = *b == self.sel;
            let lit = self.armed.is_some() && !on;
            Ui::panel(c, *r, if on { PANEL_HI } else { PANEL }, if on { GREEN } else if lit { AMBER } else { EDGE });
            Ui::text(c, spec(self.patch.nodes[*b].kind).name, r.x + r.w / 2, r.y + 8, Size::Label, INK, 0);
            Ui::text(c, &format!("#{}", b + 1), r.x + r.w / 2, r.y + 30, Size::Label, DIM, 0);
        }
        let s = spec(self.patch.nodes[self.sel].kind);
        let info = format!("#{} {}   {} IN   {} OUT   {} PARTS   COST {:.1}", self.sel + 1, s.name, s.ins.len(), s.outs.len(), s.parts.len(), s.cost);
        Ui::text(c, &info, 12, 264, Size::Label, INK, -1);
        let all: Vec<Cable> = self.patch.cables.iter().copied().chain(self.patch.normals()).collect();
        for (h, r) in zs {
            match h {
                Hit::InJack(j) => {
                    let on = self.armed == Some(*j);
                    Ui::panel(c, *r, if on { PANEL_HI } else { PANEL }, if on { AMBER } else { EDGE });
                    Ui::text(c, s.ins[*j].name, r.x + 10, r.y + 6, Size::Label, INK, -1);
                    let patched = self.patch.cables.iter().find(|cb| cb.to == self.sel && cb.inp == *j);
                    let txt = if let Some(cb) = patched {
                        format!("<{}", jack_text(self.patch.nodes[cb.from].kind, cb.out))
                    } else if let Some(cb) = all.iter().find(|cb| cb.to == self.sel && cb.inp == *j) {
                        format!("({})", jack_text(self.patch.nodes[cb.from].kind, cb.out))
                    } else {
                        "NOT PATCHED".to_string()
                    };
                    Ui::text(c, &txt, r.x + 10, r.y + 26, Size::Label, DIM, -1);
                }
                Hit::CollPrev => Ui::arrow(c, *r, "<", "COLL"),
                Hit::CollNext => Ui::arrow(c, *r, ">", "COLL"),
                Hit::KindPrev => Ui::arrow(c, *r, "<", "TYPE"),
                Hit::KindNext => Ui::arrow(c, *r, ">", "TYPE"),
                Hit::Add => {
                    let name = spec(KINDS[self.kind_pick % KINDS.len()]).name;
                    Ui::panel(c, *r, PANEL, EDGE);
                    Ui::text(c, &format!("ADD {name}"), r.x + r.w / 2, r.y + 16, Size::Body, INK, 0);
                }
                Hit::Del => Ui::button(c, *r, "DELETE", false),
                _ => {}
            }
        }
        let ci = sh.pick(P_COLL).min(collections::count() - 1);
        Ui::text(c, &format!("COLLECTION {}: {}", collections::NAMES[ci], collections::LESSONS[ci]), 12, 408, Size::Label, INK, -1);
        let hint = if self.armed.is_some() { "TAP A BLOCK TO PATCH IT IN, THE JACK AGAIN TO PULL THE CABLE OUT" } else { "TAP A JACK, THEN A BLOCK. THE DIM CABLES ARE NORMALLED FROM KEYS" };
        Ui::text(c, if self.status.is_empty() { hint } else { &self.status }, 12, 428, Size::Label, if self.status.is_empty() { DIM } else { AMBER }, -1);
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
        let serial = sh.serial_eff.load(std::sync::atomic::Ordering::Relaxed);
        let (b, kind) = (self.sel, self.patch.nodes[self.sel].kind);
        if !matches!(&self.unit, Some((sr, bb, k, _)) if *sr == serial && *bb == b && *k == kind) {
            self.unit = Some((serial, b, kind, make(kind, serial, (b as u32) << 8)));
        }
        let u = &self.unit.as_ref().expect("unit built above").3;
        let (env, th) = (sh.env_now(), sh.rises());
        let knob: [f32; MAXK] = std::array::from_fn(|k| sh.knob_n(b, k));
        let upd = Upd { env: &env, th: &th, rail: Rail::NOMINAL, sr: 48_000.0 };
        Ui::text(c, &format!("#{} {}: PARTS", b + 1, s.name), 404, 72, Size::Label, INK, -1);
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
                Ui::text(c, s.parts.get(*i).copied().unwrap_or("PART"), 404, y, Size::Label, INK, -1);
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
        let (names, mut parts): (Vec<&str>, Vec<super::model::Part>) = if supply {
            (vec!["RESERVOIR"], vec![make_supply(env.serial).reservoir])
        } else {
            let k = self.patch.nodes[self.wear_block].kind;
            let u = make(k, env.serial, (self.wear_block as u32) << 8);
            (spec(k).parts.to_vec(), (0..u.part_count().min(PART_SLOTS)).map(|i| u.part(i)).collect())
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
                    Ui::text(c, names.get(*i).copied().unwrap_or("PART"), r.x + 12, r.y + 4, Size::Label, INK, -1);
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
        let l = match self.osc_error(sh) {
            Some(e) => format!("OSC 1 ERROR AT C6 {:+.1} C   SERVICES {}", e, sh.service_count.load(std::sync::atomic::Ordering::Relaxed)),
            None => "NO OSCILLATOR IN THIS PATCH".to_string(),
        };
        Ui::text(c, &l, 12, H - 54, Size::Label, INK, -1);
    }
}
