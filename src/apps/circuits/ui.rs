//! The Circuits screen: an 800x480 self-drawn canvas for the 5 inch touch display. Layout is data (`build`), so the
//! tests can assert every zone. M0/M1 pages: PLAY (pads and the level), ENV (AGE, TEMP, WARM-UP, SERIAL, CHAOS,
//! QUALITY, COLD START, SERVICE) and PARTS (the oscillator's parts, sorted by how much error each is responsible for).
//! Rules: every touch zone at least 48 px and 8 px apart, no glyph under 12 px, text contrast at least 7:1, colour is
//! never the only carrier (bars also carry numbers).
use super::engine::*;
use super::model::expconv::{ExpConv, PART_NAMES};
use super::model::{age_years, Wear};
use super::params::*;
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
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Play,
    Env,
    Parts,
}
pub const PAGES: [Page; 3] = [Page::Play, Page::Env, Page::Parts];
impl Page {
    pub fn name(self) -> &'static str {
        match self {
            Page::Play => "PLAY",
            Page::Env => "ENV",
            Page::Parts => "PARTS",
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
}

pub const PAD_NOTES: [u8; 16] = [48, 50, 52, 53, 55, 57, 59, 60, 62, 64, 65, 67, 69, 71, 72, 74];

pub fn note_name(n: u8) -> String {
    const N: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    format!("{}{}", N[(n % 12) as usize], n as i32 / 12 - 1)
}

const DOCK_ENV: i32 = 284;
const DOCK_PLAY: i32 = 312;

/// Every touch zone of a page, in drawing order.
pub fn build(page: Page) -> Vec<(Hit, Rect)> {
    let mut z: Vec<(Hit, Rect)> = Vec::new();
    for (i, p) in PAGES.iter().enumerate() {
        z.push((Hit::Tab(*p), Rect::new(8 + i as i32 * 120, 8, 112, 52)));
    }
    let dock = |z: &mut Vec<(Hit, Rect)>, y: i32, full: bool| {
        z.push((Hit::Strip, Rect::new(8, y, 784, 56)));
        z.push((Hit::Minus, Rect::new(8, y + 64, 96, 56)));
        z.push((Hit::Plus, Rect::new(112, y + 64, 96, 56)));
        z.push((Hit::Fine, Rect::new(216, y + 64, 136, 56)));
        if full {
            z.push((Hit::Cold, Rect::new(360, y + 64, 200, 56)));
            z.push((Hit::Service, Rect::new(568, y + 64, 224, 56)));
        }
    };
    match page {
        Page::Env => {
            for (k, p) in [P_AGE, P_TEMP, P_WARM, P_SERIAL, P_CHAOS, P_QUALITY].iter().enumerate() {
                z.push((Hit::Cell(*p), Rect::new(8 + (k as i32 % 3) * 256, 72 + (k as i32 / 3) * 104, 248, 96)));
            }
            dock(&mut z, DOCK_ENV, true);
        }
        Page::Play => {
            z.push((Hit::Cell(P_LEVEL), Rect::new(8, 72, 248, 96)));
            for k in 0..16 {
                z.push((Hit::Pad(k), Rect::new(8 + (k as i32 % 8) * 99, 180 + (k as i32 / 8) * 64, 91, 56)));
            }
            dock(&mut z, DOCK_PLAY, false);
        }
        Page::Parts => {}
    }
    z
}

pub struct Frame<'a> {
    pub sh: &'a Shared,
    pub secs: f32,
}

pub struct Ui {
    pub page: Page,
    pub focus: usize,
    pub fine: bool,
    /// the pad under the finger, if any
    pub pad_down: Option<usize>,
    /// last note played, for the readout
    pub last_note: u8,
    conv: ExpConv,
    conv_serial: u32,
    pub preset_req: bool,
}

impl Default for Ui {
    fn default() -> Self {
        Self::new()
    }
}

impl Ui {
    pub fn new() -> Ui {
        Ui { page: Page::Play, focus: P_LEVEL, fine: false, pad_down: None, last_note: 60, conv: converter(1, 0), conv_serial: 1, preset_req: false }
    }

    pub fn zones(&self) -> Vec<(Hit, Rect)> {
        build(self.page)
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        self.zones().into_iter().find(|(_, r)| r.contains(x, y)).map(|(h, _)| h)
    }

    pub fn goto(&mut self, p: Page) {
        self.page = p;
        self.focus = match p {
            Page::Env if self.focus == P_LEVEL => P_AGE,
            Page::Play => P_LEVEL,
            _ => self.focus,
        };
    }

    pub fn next_page(&mut self, d: i32) {
        let i = PAGES.iter().position(|p| *p == self.page).unwrap_or(0) as i32;
        self.goto(PAGES[(i + d).rem_euclid(PAGES.len() as i32) as usize]);
    }

    /// The controls on the current page, in the order the D-pad walks them.
    pub fn focus_order(&self) -> Vec<usize> {
        match self.page {
            Page::Env => vec![P_AGE, P_TEMP, P_WARM, P_SERIAL, P_CHAOS, P_QUALITY],
            Page::Play => vec![P_LEVEL],
            Page::Parts => vec![],
        }
    }

    pub fn move_focus(&mut self, d: i32) {
        let o = self.focus_order();
        if o.is_empty() {
            return;
        }
        let i = o.iter().position(|p| *p == self.focus).unwrap_or(0) as i32;
        self.focus = o[(i + d).rem_euclid(o.len() as i32) as usize];
    }

    /// Changes the control by `steps` detents (a knob, the - / + buttons, the D-pad).
    pub fn nudge(sh: &Shared, p: usize, steps: i32, fine: bool) {
        let n = sh.n(p) + steps as f32 * nudge_step(p, fine);
        sh.set(p, n);
    }

    pub fn turn(&self, sh: &Shared, steps: i32, fine: bool) {
        Ui::nudge(sh, self.focus, steps, fine || self.fine);
    }

    pub fn reset_focus(&self, sh: &Shared) {
        sh.set(self.focus, DEFS[self.focus].def);
    }

    /// COLD START: the warm-up clock restarts (turning WARM-UP on if it was off, since a cold start is only audible then).
    pub fn cold_start(sh: &Shared) {
        sh.set(P_WARM, 1.0);
        sh.cold.store(1, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn service(sh: &Shared) {
        sh.trim.store(1, std::sync::atomic::Ordering::Relaxed);
    }

    fn strip_set(&self, sh: &Shared, x: f32) {
        let r = Rect::new(8, 0, 784, 0);
        let n = ((x - r.x as f32 - 8.0) / (r.w as f32 - 16.0)).clamp(0.0, 1.0);
        sh.set(self.focus, n);
    }

    pub fn down(&mut self, sh: &Shared, x: f32, y: f32) {
        match self.hit(x, y) {
            Some(Hit::Tab(p)) => self.goto(p),
            Some(Hit::Cell(p)) => self.focus = p,
            Some(Hit::Strip) => self.strip_set(sh, x),
            Some(Hit::Minus) => self.turn(sh, -1, false),
            Some(Hit::Plus) => self.turn(sh, 1, false),
            Some(Hit::Fine) => self.fine = !self.fine,
            Some(Hit::Cold) => Ui::cold_start(sh),
            Some(Hit::Service) => Ui::service(sh),
            Some(Hit::Pad(k)) => {
                self.pad_down = Some(k);
                self.last_note = PAD_NOTES[k];
                sh.note_on(PAD_NOTES[k], 100);
            }
            None => {}
        }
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

    fn tile(&self, c: &mut Canvas, sh: &Shared, r: Rect, p: usize) {
        let on = self.focus == p;
        Ui::panel(c, r, if on { PANEL_HI } else { PANEL }, if on { GREEN } else { EDGE });
        Ui::text(c, &DEFS[p].label.to_uppercase(), r.x + 14, r.y + 10, Size::Label, DIM, -1);
        Ui::text(c, &show(p, sh.n(p)), r.x + 14, r.y + 34, Size::Title, INK, -1);
        // a bar for the position, also written as the number above
        let (bx, bw) = (r.x + 14, r.w - 28);
        c.rect(bx, r.y + r.h - 18, bw, 6, EDGE);
        c.rect(bx, r.y + r.h - 18, (bw as f32 * sh.n(p)) as i32, 6, TEAL);
    }

    fn button(c: &mut Canvas, r: Rect, label: &str, lit: bool) {
        Ui::panel(c, r, if lit { GREEN } else { PANEL }, if lit { GREEN } else { EDGE });
        Ui::text(c, label, r.x + r.w / 2, r.y + r.h / 2 - Size::Body.px() / 2, Size::Body, if lit { BG } else { INK }, 0);
    }

    fn dock(&self, c: &mut Canvas, sh: &Shared, zs: &[(Hit, Rect)]) {
        for (h, r) in zs {
            match h {
                Hit::Strip => {
                    Ui::panel(c, *r, PANEL, EDGE);
                    let p = self.focus;
                    Ui::text(c, &format!("{}  {}", DEFS[p].label.to_uppercase(), show(p, sh.n(p))), r.x + 14, r.y + 6, Size::Body, INK, -1);
                    c.rect(r.x + 14, r.y + r.h - 16, r.w - 28, 6, EDGE);
                    c.rect(r.x + 14, r.y + r.h - 16, ((r.w - 28) as f32 * sh.n(p)) as i32, 6, GREEN);
                }
                Hit::Minus => Ui::button(c, *r, "-", false),
                Hit::Plus => Ui::button(c, *r, "+", false),
                Hit::Fine => Ui::button(c, *r, if self.fine { "FINE" } else { "COARSE" }, self.fine),
                Hit::Cold => Ui::button(c, *r, "COLD START", sh.pick(P_WARM) == 1 && sh.rise[0].get() < 0.5),
                Hit::Service => Ui::button(c, *r, "SERVICE (TRIM)", false),
                _ => {}
            }
        }
    }

    /// Keeps the screen's copy of the oscillator in step with the audio thread's (same serial, same trim).
    fn sync_model(&mut self, sh: &Shared) {
        let serial = sh.serial_eff.load(std::sync::atomic::Ordering::Relaxed);
        if serial != self.conv_serial {
            self.conv = converter(serial, 0);
            self.conv_serial = serial;
        }
        self.conv.trim_oct = sh.trim0.get();
    }

    /// The pitch error in cents of reference oscillator 1 at `note`.
    pub fn pitch_error(&mut self, sh: &Shared, note: u8) -> f32 {
        self.sync_model(sh);
        self.conv.error_cents((note as f32 - 60.0) / 12.0, &sh.env_now(), &sh.rises())
    }

    pub fn paint(&mut self, c: &mut Canvas, f: &Frame) {
        let sh = f.sh;
        self.sync_model(sh);
        c.fill(BG);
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
            Page::Play => self.paint_play(c, sh, &zs),
            Page::Env => self.paint_env(c, sh, &zs),
            Page::Parts => self.paint_parts(c, sh),
        }
        // the always-on readout line
        let age = sh.age_eff.get();
        let line = format!("UNIT {:04}   AGE {:.0} YR   {:.0} C   PAIR +{:.1} K   {} VOICES", sh.serial_eff.load(std::sync::atomic::Ordering::Relaxed), age_years(age), sh.temp_eff.get(), sh.rise[0].get(), sh.voices.load(std::sync::atomic::Ordering::Relaxed));
        Ui::text(c, &line, 12, H - 30, Size::Label, DIM, -1);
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
        let note = self.last_note;
        let err = self.pitch_error(sh, note);
        Ui::panel(c, Rect::new(264, 72, 528, 96), PANEL, EDGE);
        Ui::text(c, "OSCILLATOR 1 PITCH ERROR", 278, 82, Size::Label, DIM, -1);
        Ui::text(c, &format!("{}  {:+.1} CENTS", note_name(note), err), 278, 106, Size::Title, if err.abs() > 10.0 { AMBER } else { INK }, -1);
        Ui::text(c, "THE ERROR COMES FROM THE PARTS, SEE PARTS", 278, 142, Size::Label, DIM, -1);
        let dock: Vec<_> = zs.iter().filter(|(h, _)| matches!(h, Hit::Strip | Hit::Minus | Hit::Plus | Hit::Fine)).cloned().collect();
        self.dock(c, sh, &dock);
    }

    fn paint_env(&mut self, c: &mut Canvas, sh: &Shared, zs: &[(Hit, Rect)]) {
        for (h, r) in zs {
            if let Hit::Cell(p) = h {
                self.tile(c, sh, *r, *p);
            }
        }
        self.dock(c, sh, zs);
        let err = self.pitch_error(sh, 60);
        let err3 = self.pitch_error(sh, 96);
        let l = format!("OSC 1 ERROR  C4 {:+.1} C   C7 {:+.1} C   TRIM {:+.1} C", err, err3, sh.trim0.get() * 1200.0);
        Ui::text(c, &l, 12, H - 54, Size::Label, INK, -1);
    }

    fn paint_parts(&mut self, c: &mut Canvas, sh: &Shared) {
        self.sync_model(sh);
        let env = sh.env_now();
        let rises = sh.rises();
        let (low, high) = (self.conv.contributions(0.0, &env, &rises), self.conv.contributions(3.0, &env, &rises));
        let mut rows: Vec<usize> = (0..4).collect();
        rows.sort_by(|a, b| (high[*b].1.abs().max(low[*b].1.abs())).total_cmp(&high[*a].1.abs().max(low[*a].1.abs())));
        Ui::text(c, "OSCILLATOR 1: PARTS BY ERROR", 12, 72, Size::Label, DIM, -1);
        Ui::text(c, "WEAR", 424, 72, Size::Label, DIM, -1);
        Ui::text(c, "AT C4", 584, 72, Size::Label, DIM, 1);
        Ui::text(c, "AT +3 OCT", 700, 72, Size::Label, DIM, 1);
        for (n, i) in rows.iter().enumerate() {
            let y = 96 + n as i32 * 68;
            Ui::panel(c, Rect::new(8, y, 784, 60), PANEL, EDGE);
            let part = if *i < 2 { self.conv.q[*i] } else if *i == 2 { self.conv.rtc } else { self.conv.rs };
            let st = part.state(&env, if *i < 2 { if *i == 0 { rises.q1 } else { rises.q2 } } else { rises.res }, 0.0);
            let detail = if *i < 2 { format!("VBE OFFSET {:+.2} MV", st.aux[0] * 1000.0) } else { format!("{:.2} KOHM", st.value / 1000.0) };
            Ui::text(c, PART_NAMES[*i], 20, y + 6, Size::Body, INK, -1);
            Ui::text(c, &detail, 20, y + 34, Size::Label, DIM, -1);
            let w = part.wear_eff(env.age);
            c.rect(424, y + 22, 120, 8, EDGE);
            c.rect(424, y + 22, (120.0 * w) as i32, 8, if matches!(part.wear, Wear::Local(_)) { TEAL } else { GREEN });
            Ui::text(c, &format!("{:.0}%", w * 100.0), 424, y + 34, Size::Label, DIM, -1);
            Ui::text(c, &format!("{:+.1}", low[*i].1), 584, y + 18, Size::Body, INK, 1);
            Ui::text(c, &format!("{:+.1}", high[*i].1), 700, y + 18, Size::Body, INK, 1);
        }
        Ui::text(c, "CENTS THE OSCILLATOR LOSES IF ONLY THAT PART WERE NEW AND PERFECT", 12, 372, Size::Label, DIM, -1);
    }
}
