//! DREAD's self-drawn 800x480 picture. Strictly monochrome chrome (black, white, greys): thin lines, chamfered
//! corners, pixel type from the bundled Spleen fonts, scanline glass, tiny etched labels. Focus is shown by inversion.
//! The only colour is the neon visualiser (`viz.rs`), in a framed window on three pages and full screen on its own.
//!
//! Every page is a list of sections holding cells; a cell is one parameter (label, value, bar). Cells are 38 px tall or
//! more and are read from `params::defs()`, so the screen can never drift from the control list.
#![allow(dead_code)]

use super::dsp::*;
use super::engine::*;
use super::params::*;
use super::viz::{self, Viz};
use crate::apps::pedalboard::canvas::*;

pub const W: i32 = 800;
pub const H: i32 = 480;

pub const BLACK: u32 = 0x000000;
pub const WHITE: u32 = 0xFFFFFF;
pub const INK: u32 = 0xF0F0F0;
/// secondary text: 5.7:1 on the cell fill
pub const DIM: u32 = 0x8C8C8C;
pub const LINE: u32 = 0x444444;
pub const FAINT: u32 = 0x1E1E1E;
pub const CELL: u32 = 0x0F0F0F;
pub const PANEL: u32 = 0x070707;
pub const TRACK: u32 = 0x2C2C2C;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Mass,
    Layers,
    Shape,
    Motion,
    Matrix,
    Space,
    Play,
    Viz,
}
pub const PAGES: [Page; 8] = [Page::Mass, Page::Layers, Page::Shape, Page::Motion, Page::Matrix, Page::Space, Page::Play, Page::Viz];
impl Page {
    pub fn name(self) -> &'static str {
        match self {
            Page::Mass => "MASS",
            Page::Layers => "LAYERS",
            Page::Shape => "SHAPE",
            Page::Motion => "MOTION",
            Page::Matrix => "MATRIX",
            Page::Space => "SPACE",
            Page::Play => "PLAY",
            Page::Viz => "VIZ",
        }
    }
    pub fn index(self) -> usize {
        PAGES.iter().position(|p| *p == self).unwrap_or(0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
    pub fn has(&self, px: f32, py: f32) -> bool {
        px >= self.x as f32 && py >= self.y as f32 && px < (self.x + self.w) as f32 && py < (self.y + self.h) as f32
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extra {
    Env(usize),
    FilterResp,
    Transfer,
    Sources,
    Pads,
    Lfo(usize),
    Formant,
    NoiseSlope,
    SubWave,
    MetalComb,
    Chain,
    MacroInfo,
    Limiter,
    UnisonFan,
    Viz,
    VizStrip,
}

pub struct Sect {
    pub title: &'static str,
    pub r: Rect,
}
pub struct Cell {
    pub p: usize,
    pub r: Rect,
}
#[derive(Default)]
pub struct Layout {
    pub sects: Vec<Sect>,
    pub cells: Vec<Cell>,
    pub extras: Vec<(Extra, Rect)>,
}

fn grid(l: &mut Layout, ps: &[P], x: i32, y: i32, cols: i32, cw: i32, ch: i32, gx: i32, gy: i32) {
    let rows = (ps.len() as i32 + cols - 1) / cols;
    for (k, p) in ps.iter().enumerate() {
        let k = k as i32;
        l.cells.push(Cell { p: *p as usize, r: Rect::new(x + (k / rows) * (cw + gx), y + (k % rows) * (ch + gy), cw, ch) });
    }
}
fn sect(l: &mut Layout, t: &'static str, x: i32, y: i32, w: i32, h: i32) {
    l.sects.push(Sect { title: t, r: Rect::new(x, y, w, h) });
}
fn ex(l: &mut Layout, e: Extra, x: i32, y: i32, w: i32, h: i32) {
    l.extras.push((e, Rect::new(x, y, w, h)));
}

pub fn build(page: Page) -> Layout {
    let mut l = Layout::default();
    let (ch, gx, gy) = (38, 4, 3);
    match page {
        Page::Mass => {
            sect(&mut l, "OSC A", 8, 48, 240, 274);
            grid(&mut l, &[P::AWave, P::ALevel, P::AVoices, P::ADetune, P::ASpread, P::ATable, P::APw, P::AFm, P::AFmRatio, P::AOct], 14, 70, 2, 111, ch, gx, gy);
            ex(&mut l, Extra::UnisonFan, 14, 280, 228, 38);
            sect(&mut l, "OSC B", 256, 48, 240, 274);
            grid(&mut l, &[P::BWave, P::BLevel, P::BVoices, P::BDetune, P::BSpread, P::BTable, P::BPw, P::BFm, P::BFmRatio, P::BOct, P::BTune], 262, 70, 2, 111, ch, gx, gy);
            sect(&mut l, "MACROS", 8, 328, 488, 66);
            grid(&mut l, &[P::MMass, P::MDark, P::MMotion, P::MHeat, P::MDepth], 14, 350, 5, 91, ch, 4, 0);
            sect(&mut l, "SIGNAL", 8, 400, 488, 44);
            ex(&mut l, Extra::Chain, 14, 418, 476, 22);
            ex(&mut l, Extra::Viz, 504, 48, 288, 202);
            sect(&mut l, "VOICE", 504, 256, 288, 188);
            grid(&mut l, &[P::Level, P::Mode, P::Voices, P::Glide, P::Transpose, P::Drift], 510, 278, 2, 134, ch, 4, 3);
        }
        Page::Layers => {
            sect(&mut l, "SUB", 8, 48, 392, 150);
            grid(&mut l, &[P::SubLevel, P::SubOct], 14, 70, 2, 126, ch, 4, 0);
            ex(&mut l, Extra::SubWave, 14, 114, 380, 78);
            sect(&mut l, "NOISE", 408, 48, 384, 150);
            grid(&mut l, &[P::NoiseLevel, P::NoiseColor], 414, 70, 2, 126, ch, 4, 0);
            ex(&mut l, Extra::NoiseSlope, 414, 114, 372, 78);
            sect(&mut l, "CHOIR", 8, 206, 392, 150);
            grid(&mut l, &[P::ChoirLevel, P::Vowel, P::ChoirShift], 14, 228, 3, 124, ch, 4, 0);
            ex(&mut l, Extra::Formant, 14, 272, 380, 78);
            sect(&mut l, "METAL", 408, 206, 384, 150);
            grid(&mut l, &[P::MetalLevel, P::MetalDecay, P::MetalTone, P::MetalOct], 414, 228, 4, 91, ch, 4, 0);
            ex(&mut l, Extra::MetalComb, 414, 272, 372, 78);
            ex(&mut l, Extra::VizStrip, 8, 364, 784, 80);
        }
        Page::Shape => {
            sect(&mut l, "FILTER", 8, 48, 392, 222);
            grid(&mut l, &[P::FiltMode, P::Cutoff, P::Reso, P::FiltEnv, P::KeyTrack, P::FiltDrive], 14, 70, 3, 124, ch, 4, 3);
            ex(&mut l, Extra::FilterResp, 14, 156, 380, 108);
            sect(&mut l, "FILTER 2", 408, 48, 384, 110);
            grid(&mut l, &[P::F2Mode, P::F2Freq, P::F2Res, P::F2Mix], 414, 70, 2, 186, ch, 4, 3);
            sect(&mut l, "DISTORT", 408, 164, 384, 206);
            grid(&mut l, &[P::Drive, P::Fold, P::GritBits, P::GritRate, P::GritMix, P::Impact], 414, 186, 3, 122, ch, 4, 3);
            ex(&mut l, Extra::Transfer, 414, 272, 372, 92);
            ex(&mut l, Extra::Viz, 8, 276, 392, 168);
            ex(&mut l, Extra::Chain, 408, 376, 384, 68);
        }
        Page::Motion => {
            for (k, (t, e, base)) in [("AMP ENV", 0usize, P::AmpA), ("ENV 2  FILTER", 1, P::FltA), ("ENV 3  MOD", 2, P::ModA)].into_iter().enumerate() {
                let y = 48 + k as i32 * 130;
                sect(&mut l, t, 8, y, 392, 124);
                ex(&mut l, Extra::Env(e), 14, y + 22, 380, 54);
                let b = base as usize;
                for i in 0..4 {
                    l.cells.push(Cell { p: b + i, r: Rect::new(14 + i as i32 * 95, y + 80, 91, ch) });
                }
            }
            sect(&mut l, "LFO 1", 408, 48, 384, 130);
            grid(&mut l, &[P::Lfo1Rate, P::Lfo1Shape, P::Lfo1Sync], 414, 70, 3, 122, ch, 4, 0);
            ex(&mut l, Extra::Lfo(0), 414, 114, 372, 58);
            sect(&mut l, "LFO 2", 408, 184, 384, 110);
            grid(&mut l, &[P::Lfo2Rate, P::Lfo2Shape], 414, 206, 2, 122, ch, 4, 0);
            ex(&mut l, Extra::Lfo(1), 414, 248, 372, 40);
            sect(&mut l, "EVOLVE", 408, 300, 384, 144);
            grid(&mut l, &[P::EvolveRate], 414, 322, 1, 122, ch, 4, 0);
            ex(&mut l, Extra::Lfo(2), 414, 364, 372, 74);
        }
        Page::Matrix => {
            for half in 0..2 {
                let (sx, sw) = if half == 0 { (8, 392) } else { (408, 384) };
                sect(&mut l, if half == 0 { "ROUTES 1-6" } else { "ROUTES 7-12" }, sx, 48, sw, 278);
                let cw = (sw - 12 - 8) / 3;
                for r in 0..6 {
                    let slot = half * 6 + r;
                    for k in 0..3 {
                        l.cells.push(Cell { p: mx(slot, k), r: Rect::new(sx + 6 + k as i32 * (cw + 4), 70 + r as i32 * 41, cw, ch) });
                    }
                }
            }
            ex(&mut l, Extra::Sources, 8, 334, 784, 110);
        }
        Page::Space => {
            sect(&mut l, "ENSEMBLE", 8, 48, 256, 106);
            grid(&mut l, &[P::EnsMix, P::EnsDepth, P::EnsRate], 14, 70, 2, 118, ch, 4, 3);
            sect(&mut l, "MULTITAP DELAY", 8, 160, 256, 150);
            grid(&mut l, &[P::DlyMix, P::DlyTime, P::DlyFdbk, P::DlyTone, P::DlySpread], 14, 182, 2, 118, ch, 4, 3);
            ex(&mut l, Extra::Viz, 8, 316, 256, 128);
            sect(&mut l, "HALL", 270, 48, 256, 152);
            grid(&mut l, &[P::HallMix, P::HallDecay, P::HallSize, P::HallDamp, P::HallPre, P::HallFreeze], 276, 70, 2, 118, ch, 4, 3);
            sect(&mut l, "ABYSS", 270, 206, 256, 152);
            grid(&mut l, &[P::AbyssMix, P::AbyssDecay, P::AbyssShimmer, P::AbyssPitch, P::AbyssFreeze], 276, 228, 2, 118, ch, 4, 3);
            ex(&mut l, Extra::Chain, 270, 364, 256, 80);
            sect(&mut l, "SPECTRAL FREEZE", 532, 48, 260, 106);
            grid(&mut l, &[P::SpecFreeze, P::SpecMix], 538, 70, 2, 122, ch, 4, 0);
            sect(&mut l, "OUTPUT", 532, 160, 260, 150);
            grid(&mut l, &[P::Width, P::Ceiling], 538, 182, 2, 122, ch, 4, 0);
            ex(&mut l, Extra::Limiter, 538, 226, 248, 78);
            ex(&mut l, Extra::VizStrip, 532, 316, 260, 128);
        }
        Page::Play => {
            sect(&mut l, "MACROS", 8, 48, 784, 112);
            for (i, p) in MACROS.iter().enumerate() {
                l.cells.push(Cell { p: *p as usize, r: Rect::new(14 + i as i32 * 155, 70, 149, 48) });
            }
            ex(&mut l, Extra::MacroInfo, 14, 122, 772, 34);
            sect(&mut l, "PLAY", 8, 166, 300, 152);
            grid(&mut l, &[P::Mode, P::Voices, P::Glide, P::Transpose, P::Drift, P::Level], 14, 188, 2, 140, ch, 4, 3);
            sect(&mut l, "KEYS", 8, 324, 300, 120);
            grid(&mut l, &[P::Scale, P::Root, P::Octave], 14, 346, 3, 92, ch, 4, 0);
            sect(&mut l, "ARP", 314, 166, 226, 152);
            grid(&mut l, &[P::ArpRate, P::ArpDir, P::ArpOct, P::ArpGate, P::ArpPattern, P::ArpSwing], 320, 188, 2, 106, ch, 4, 3);
            ex(&mut l, Extra::Viz, 314, 324, 226, 120);
            sect(&mut l, "PADS", 546, 166, 246, 278);
            ex(&mut l, Extra::Pads, 552, 190, 240, 240);
        }
        Page::Viz => {}
    }
    l
}

// ------------------------------------------------------------------ drawing helpers

pub fn tx(c: &mut Canvas, s: &str, x: i32, y: i32, f: Fnt, col: u32) {
    c.text(s, x, y, f, 1, col, -1);
}
pub fn txr(c: &mut Canvas, s: &str, x: i32, y: i32, f: Fnt, col: u32) {
    c.text(s, x, y, f, 1, col, 1);
}
pub fn txc(c: &mut Canvas, s: &str, x: i32, y: i32, f: Fnt, col: u32) {
    c.text(s, x, y, f, 1, col, 0);
}

/// Filled rectangle with the top-left and bottom-right corners cut at 45 degrees.
pub fn chamfer_fill(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, cut: i32, col: u32) {
    for r in 0..h {
        let li = if r < cut { cut - r } else { 0 };
        let ri = if r >= h - cut { r - (h - cut) + 1 } else { 0 };
        if w - li - ri > 0 {
            c.rect(x + li, y + r, w - li - ri, 1, col);
        }
    }
}

/// One-pixel outline of the same shape.
pub fn chamfer(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, cut: i32, col: u32) {
    c.rect(x + cut, y, w - cut, 1, col);
    c.rect(x, y + cut, 1, h - cut, col);
    c.rect(x, y + h - 1, w - cut, 1, col);
    c.rect(x + w - 1, y, 1, h - cut, col);
    for i in 0..=cut {
        c.rect(x + i, y + cut - i, 1, 1, col);
        c.rect(x + w - 1 - i, y + h - 1 - cut + i, 1, 1, col);
    }
}

/// Darkens every other row: the scanline glass.
pub fn scanlines(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, k: f32) {
    let mut yy = y + 1;
    while yy < y + h {
        for xx in x.max(0)..(x + w).min(c.w) {
            if yy >= 0 && yy < c.h {
                let i = ((yy * c.w + xx) * 4) as usize;
                for ch in 0..3 {
                    c.px[i + ch] = (c.px[i + ch] as f32 * k) as u8;
                }
            }
        }
        yy += 2;
    }
}

fn corner_ticks(c: &mut Canvas, r: Rect, col: u32) {
    for (x, y, sx, sy) in [(r.x + 3, r.y + 3, 1, 1), (r.x + r.w - 4, r.y + 3, -1, 1), (r.x + 3, r.y + r.h - 4, 1, -1), (r.x + r.w - 4, r.y + r.h - 4, -1, -1)] {
        c.rect(x, y, 5 * sx.max(0) + 1, 1, col);
        c.rect(x - 4 * (-sx).max(0), y, if sx < 0 { 5 } else { 0 }, 1, col);
        c.rect(x, y, 1, 5 * sy.max(0) + 1, col);
        c.rect(x, y - 4 * (-sy).max(0), 1, if sy < 0 { 5 } else { 0 }, col);
    }
}

/// A tiny pixel glyph for a page tab.
fn icon(c: &mut Canvas, p: Page, x: i32, y: i32, col: u32) {
    match p {
        Page::Mass => {
            for (i, h) in [4, 8, 6, 9, 5].iter().enumerate() {
                c.rect(x + i as i32 * 2, y + 10 - h, 1, *h, col);
            }
        }
        Page::Layers => {
            for i in 0..3 {
                c.rect(x + i, y + i * 4, 9 - i, 2, col);
            }
        }
        Page::Shape => {
            for i in 0..10 {
                let v = if i < 4 { 2 } else { (i - 3) * 2 };
                c.rect(x + i, y + v.min(9), 1, 1, col);
            }
            c.rect(x, y + 10, 10, 1, col);
        }
        Page::Motion => {
            for i in 0..10 {
                let yy = 5.0 - (i as f32 * 0.63).sin() * 4.0;
                c.rect(x + i, y + yy as i32, 1, 1, col);
            }
        }
        Page::Matrix => {
            for a in 0..3 {
                for b in 0..3 {
                    c.rect(x + a * 4, y + b * 4, 2, 2, col);
                }
            }
        }
        Page::Space => {
            c.ring(x as f32 + 5.0, y as f32 + 5.0, 4.5, 1.0, col);
            c.ring(x as f32 + 5.0, y as f32 + 5.0, 2.0, 1.0, col);
        }
        Page::Play => {
            for i in 0..9 {
                c.rect(x + 2, y + i, (9 - (i - 4).abs() * 2).max(1) / 1, 1, col);
            }
        }
        Page::Viz => {
            for i in 0..6 {
                c.rect(x + i, y + 5 - i, 1, 1, col);
                c.rect(x + i, y + 5 + i, 1, 1, col);
                c.rect(x + 11 - i, y + 5 - i, 1, 1, col);
                c.rect(x + 11 - i, y + 5 + i, 1, 1, col);
            }
            c.rect(x + 5, y + 4, 2, 2, col);
        }
    }
}

fn section(c: &mut Canvas, s: &Sect) {
    let r = s.r;
    chamfer(c, r.x, r.y, r.w, r.h, 8, LINE);
    // title tab cut into the top edge
    let tw = s.title.chars().count() as i32 * 6 + 12;
    c.rect(r.x + 12, r.y, tw, 1, BLACK);
    tx(c, s.title, r.x + 17, r.y - 5, Fnt::S, DIM);
    // etched serial marks at the right end of the title line
    for k in 0..4 {
        c.rect(r.x + r.w - 20 + k * 4, r.y + 4, 2, 2, FAINT);
    }
}

fn clip(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

fn draw_cell(c: &mut Canvas, r: Rect, i: usize, n: f32, focus: bool) {
    let d = &defs()[i];
    let (bg, fg, dim, bar, track) = if focus { (WHITE, BLACK, 0x2A2A2A, BLACK, 0xA0A0A0) } else { (CELL, INK, DIM, INK, TRACK) };
    chamfer_fill(c, r.x, r.y, r.w, r.h, 5, bg);
    if !focus {
        chamfer(c, r.x, r.y, r.w, r.h, 5, 0x2A2A2A);
    }
    let name = d.label.strip_prefix("M").and_then(|s| s.split_once(' ')).filter(|(a, _)| a.chars().all(|c| c.is_ascii_digit())).map(|(a, b)| format!("{b} {a}")).unwrap_or_else(|| d.label.to_string());
    tx(c, &clip(&name.to_uppercase(), ((r.w - 10) / 6).max(1) as usize), r.x + 6, r.y + 3, Fnt::S, dim);
    let val = show(i, n);
    tx(c, &clip(&val, ((r.w - 10) / 8).max(1) as usize), r.x + 6, r.y + 16, Fnt::M, fg);
    let (bx, by, bw) = (r.x + 6, r.y + r.h - 5, r.w - 12);
    match d.kind {
        Kind::Pick(l) => {
            let k = l.len() as i32;
            let cur = (n * (k - 1) as f32).round() as i32;
            let seg = ((bw - (k - 1)) / k).max(2);
            for s in 0..k {
                c.rect(bx + s * (seg + 1), by, seg, 2, if s == cur { bar } else { track });
            }
        }
        Kind::Bi | Kind::Semi(_) => {
            c.rect(bx, by, bw, 2, track);
            let mid = bx + bw / 2;
            let x = bx + (n * bw as f32) as i32;
            c.rect(mid.min(x), by, (x - mid).abs().max(1), 2, bar);
            c.rect(mid, by - 1, 1, 4, bar);
        }
        _ => {
            c.rect(bx, by, bw, 2, track);
            c.rect(bx, by, ((n * bw as f32) as i32).max(1), 2, bar);
        }
    }
}

pub fn pad_note(sh: &Shared, pad: usize) -> u8 {
    let scale = sh.pick(ix(P::Scale)).min(SCALE_STEPS.len() - 1);
    let steps = SCALE_STEPS[scale];
    let root = sh.pick(ix(P::Root)) as i32;
    let oct = sh.pick(ix(P::Octave)) as i32;
    // bottom-left is the lowest; rows climb, so each row is a run of the scale
    let (row, col) = (pad / 4, pad % 4);
    let d = ((3 - row) * 4 + col) as i32;
    let n = steps.len() as i32;
    (root + 12 * oct + 12 + steps[(d % n) as usize] + 12 * (d / n)).clamp(0, 127) as u8
}

pub fn note_name(n: u8) -> String {
    format!("{}{}", NOTE_NAMES[(n % 12) as usize], n as i32 / 12 - 1)
}

// ------------------------------------------------------------------ the Ui

pub struct Frame<'a> {
    pub sh: &'a Shared,
    pub status: &'a str,
    pub secs: f32,
    pub bpm: f32,
    pub pads: [bool; 16],
    pub sr: f32,
}

#[derive(Clone, Copy, Debug)]
pub enum Hit {
    Tab(Page),
    Cell(usize),
    VizWindow,
    VizMode(usize),
    Back,
    Brand,
    Pad(usize),
    None,
}

struct Drag {
    cell: usize,
    sx: f32,
    start: f32,
    moved: bool,
    w: f32,
}

pub struct Ui {
    pub page: Page,
    pub back: Page,
    pub focus: usize,
    pub viz_mode: usize,
    pub layout: Layout,
    pub viz: Viz,
    drag: Option<Drag>,
    pub pad_touch: Option<usize>,
    pub preset_req: bool,
    hist: [[f32; 96]; 4],
    hist_n: u32,
    resp: Vec<f32>,
    resp_key: [f32; 5],
}

impl Ui {
    pub fn new() -> Ui {
        Ui { page: Page::Mass, back: Page::Mass, focus: 0, viz_mode: 0, layout: build(Page::Mass), viz: Viz::new(), drag: None, pad_touch: None, preset_req: false, hist: [[0.0; 96]; 4], hist_n: 0, resp: vec![0.0; 72], resp_key: [-1.0; 5] }
    }

    pub fn goto(&mut self, p: Page) {
        if p == Page::Viz && self.page != Page::Viz {
            self.back = self.page;
        }
        self.page = p;
        self.layout = build(p);
        self.focus = 0;
        self.drag = None;
    }
    pub fn next_page(&mut self, d: i32) {
        let cur = if self.page == Page::Viz { self.back.index() } else { self.page.index() };
        let n = (PAGES.len() - 1) as i32;
        let i = (cur as i32 + d).rem_euclid(n) as usize;
        self.page = PAGES[i];
        self.goto(PAGES[i]);
    }
    pub fn focused_param(&self) -> Option<usize> {
        self.layout.cells.get(self.focus).map(|c| c.p)
    }
    pub fn move_focus(&mut self, d: i32) {
        let n = self.layout.cells.len() as i32;
        if n > 0 {
            self.focus = (self.focus as i32 + d).clamp(0, n - 1) as usize;
        }
    }

    pub fn hit(&self, x: f32, y: f32) -> Hit {
        if self.page == Page::Viz {
            if Rect::new(8, 6, 96, 36).has(x, y) {
                return Hit::Back;
            }
            for m in 0..5 {
                if Rect::new(116 + m * 112, 6, 108, 36).has(x, y) {
                    return Hit::VizMode(m as usize);
                }
            }
            return Hit::VizMode(usize::MAX);
        }
        if Rect::new(6, 3, 124, 36).has(x, y) {
            return Hit::Brand;
        }
        for (k, p) in PAGES.iter().enumerate() {
            if Rect::new(136 + k as i32 * 82, 3, 78, 36).has(x, y) {
                return Hit::Tab(*p);
            }
        }
        if self.page == Page::Play {
            if let Some((_, r)) = self.layout.extras.iter().find(|(e, _)| *e == Extra::Pads) {
                for pad in 0..16 {
                    if pad_rect(*r, pad).has(x, y) {
                        return Hit::Pad(pad);
                    }
                }
            }
        }
        for (i, cell) in self.layout.cells.iter().enumerate() {
            if cell.r.has(x, y) {
                return Hit::Cell(i);
            }
        }
        for (e, r) in self.layout.extras.iter() {
            if matches!(e, Extra::Viz | Extra::VizStrip) && r.has(x, y) {
                return Hit::VizWindow;
            }
        }
        Hit::None
    }

    pub fn down(&mut self, sh: &Shared, x: f32, y: f32) {
        match self.hit(x, y) {
            Hit::Tab(p) => self.goto(p),
            Hit::Cell(i) => {
                self.focus = i;
                let p = self.layout.cells[i].p;
                self.drag = Some(Drag { cell: i, sx: x, start: sh.n(p), moved: false, w: self.layout.cells[i].r.w as f32 });
            }
            Hit::Brand => self.preset_req = true,
            Hit::VizWindow => self.goto(Page::Viz),
            Hit::Back => {
                let b = self.back;
                self.goto(b);
            }
            Hit::VizMode(m) => {
                if m == usize::MAX {
                    self.viz_mode = (self.viz_mode + 1) % viz::MODES.len();
                } else {
                    self.viz_mode = m;
                }
            }
            Hit::Pad(p) => {
                self.pad_touch = Some(p);
                sh.note_on(pad_note(sh, p), 100);
            }
            Hit::None => {}
        }
    }

    pub fn moved(&mut self, sh: &Shared, x: f32, _y: f32) {
        let Some(d) = self.drag.as_mut() else { return };
        let p = self.layout.cells[d.cell].p;
        let dx = x - d.sx;
        if dx.abs() > 4.0 {
            d.moved = true;
        }
        if !d.moved {
            return;
        }
        if is_pick(p) {
            let k = steps(p) as i32;
            let start = (d.start * (k - 1) as f32).round() as i32;
            let to = (start + (dx / 26.0) as i32).clamp(0, k - 1);
            sh.set(p, pick_norm(p, to as usize));
        } else {
            sh.set(p, (d.start + dx / (d.w * 1.3)).clamp(0.0, 1.0));
        }
    }

    pub fn up(&mut self, sh: &Shared) {
        if let Some(d) = self.drag.take() {
            let p = self.layout.cells[d.cell].p;
            // a tap on a choice steps it on; a tap on a continuous control only focuses it
            if !d.moved && is_pick(p) {
                let k = steps(p);
                let cur = value(p, sh.n(p)) as usize;
                sh.set(p, pick_norm(p, (cur + 1) % k));
            }
        }
        if let Some(p) = self.pad_touch.take() {
            sh.note_off(pad_note(sh, p));
        }
    }

    /// Knob 2 / D-pad left and right on the focused cell. `coarse` is L1.
    pub fn turn(&mut self, sh: &Shared, steps_: i32, coarse: bool) {
        let Some(p) = self.focused_param() else { return };
        Self::nudge(sh, p, steps_, coarse);
    }
    /// Steps parameter `p` by `steps_` clicks (ASSIGN and the instrument list use it too).
    pub fn nudge(sh: &Shared, p: usize, steps_: i32, coarse: bool) {
        if is_pick(p) {
            let k = steps(p) as i32;
            let cur = value(p, sh.n(p)) as i32;
            sh.set(p, pick_norm(p, (cur + steps_.signum()).clamp(0, k - 1) as usize));
        } else {
            let step = if coarse { 0.05 } else { 0.01 };
            sh.set(p, (sh.n(p) + steps_ as f32 * step).clamp(0.0, 1.0));
        }
    }
    pub fn reset_focus(&mut self, sh: &Shared) {
        if let Some(p) = self.focused_param() {
            sh.set(p, defs()[p].def);
        }
    }

    // ---------------------------------------------------------------- paint

    pub fn paint(&mut self, c: &mut Canvas, f: &Frame) {
        let sh = f.sh;
        self.viz.update(sh, 1.0 / 60.0, f.sr);
        if (f.secs * 60.0) as u32 % 2 == 0 {
            self.hist_n = self.hist_n.wrapping_add(1);
            for (k, m) in [1usize, 2, 3, 0].iter().enumerate() {
                self.hist[k].copy_within(1.., 0);
                self.hist[k][95] = sh.mods[*m].get();
            }
        }
        c.fill(BLACK);
        if self.page == Page::Viz {
            self.paint_viz_page(c, f);
            return;
        }
        self.paint_header(c, f);
        // the work area
        let layout = std::mem::take(&mut self.layout);
        for s in layout.sects.iter() {
            section(c, s);
        }
        for (i, cell) in layout.cells.iter().enumerate() {
            let p = cell.p;
            draw_cell(c, cell.r, p, sh.n(p), i == self.focus);
        }
        for (e, r) in layout.extras.iter() {
            self.paint_extra(c, *e, *r, f);
        }
        self.layout = layout;
        self.paint_footer(c, f);
    }

    fn paint_header(&mut self, c: &mut Canvas, f: &Frame) {
        // brand plate: an inverted slab with a slanted end
        chamfer_fill(c, 6, 3, 124, 36, 9, WHITE);
        c.text("DREAD", 12, 5, Fnt::L, 1, BLACK, -1);
        c.rect(12, 28, 106, 1, 0x9A9A9A);
        c.text("PRESETS", 12, 26, Fnt::S, 1, BLACK, -1);
        for i in 0..4 {
            c.rect(104 + i, 28 + i, 1, 1, BLACK);
            c.rect(104 + i, 34 - i, 1, 1, BLACK);
        }
        let cur = if self.page == Page::Viz { self.back } else { self.page };
        for (k, p) in PAGES.iter().enumerate() {
            let r = Rect::new(136 + k as i32 * 82, 3, 78, 36);
            let on = *p == cur;
            if on {
                chamfer_fill(c, r.x, r.y, r.w, r.h, 7, WHITE);
            } else {
                chamfer(c, r.x, r.y, r.w, r.h, 7, LINE);
            }
            let col = if on { BLACK } else { DIM };
            icon(c, *p, r.x + 8, r.y + 12, col);
            tx(c, p.name(), r.x + 24, r.y + 10, Fnt::M, if on { BLACK } else { INK });
            let _ = f;
        }
        c.rect(0, 43, W, 1, FAINT);
    }

    fn paint_footer(&mut self, c: &mut Canvas, f: &Frame) {
        let sh = f.sh;
        c.rect(0, 446, W, 1, LINE);
        for k in 0..6 {
            // a row of etched chevrons at the left
            let x = 8 + k * 9;
            for i in 0..4 {
                c.rect(x + i, 454 + i, 1, 1, TRACK);
                c.rect(x + i, 461 - i, 1, 1, TRACK);
            }
        }
        let line = match self.focused_param() {
            Some(p) if f.status.is_empty() => format!("{}  {}", defs()[p].label.to_uppercase(), show(p, sh.n(p))),
            _ => f.status.to_uppercase(),
        };
        tx(c, &clip(&line, 44), 70, 452, Fnt::M, INK);
        let db = 20.0 * sh.peak.get().max(1e-4).log10();
        let right = format!("V{:02}  {:3.0}BPM  {:5.1}DB", sh.voices.load(std::sync::atomic::Ordering::Relaxed), f.bpm, db);
        txr(c, &right, W - 10, 452, Fnt::M, DIM);
        tx(c, "K1 PAGE  K2 VALUE  K2 CLICK RESET  R1 NEXT  STICK CLICK VIZ", 70, 468, Fnt::S, 0x6E6E6E);
    }

    fn paint_viz_window(&mut self, c: &mut Canvas, r: Rect, strip: bool) {
        chamfer_fill(c, r.x, r.y, r.w, r.h, 9, 0x030303);
        let (ix, iy, iw, ih) = (r.x + 4, r.y + 4, r.w - 8, r.h - 8);
        self.viz.draw(c, ix, iy, iw, ih, if strip { 0 } else { self.viz_mode });
        scanlines(c, ix, iy, iw, ih, 0.78);
        chamfer(c, r.x, r.y, r.w, r.h, 9, 0x6A6A6A);
        corner_ticks(c, r, 0x777777);
        if !strip {
            let label = format!("{}  TAP TO EXPAND", viz::MODES[self.viz_mode]);
            c.rect(r.x + 10, r.y + 6, label.chars().count() as i32 * 6 + 6, 14, 0x000000);
            tx(c, &label, r.x + 13, r.y + 7, Fnt::S, 0xC8C8C8);
        }
    }

    fn paint_viz_page(&mut self, c: &mut Canvas, f: &Frame) {
        let sh = f.sh;
        chamfer(c, 2, 2, W - 4, H - 4, 14, LINE);
        // back chip and mode chips: the full-screen view's only controls
        chamfer_fill(c, 8, 6, 96, 36, 7, WHITE);
        tx(c, "< BACK", 22, 16, Fnt::M, BLACK);
        for (m, name) in viz::MODES.iter().enumerate() {
            let r = Rect::new(116 + m as i32 * 112, 6, 108, 36);
            if m == self.viz_mode {
                chamfer_fill(c, r.x, r.y, r.w, r.h, 7, WHITE);
            } else {
                chamfer(c, r.x, r.y, r.w, r.h, 7, LINE);
            }
            txc(c, name, r.x + r.w / 2, r.y + 10, Fnt::M, if m == self.viz_mode { BLACK } else { INK });
        }
        let win = Rect::new(8, 50, W - 16, H - 50 - 34);
        chamfer_fill(c, win.x, win.y, win.w, win.h, 14, 0x030303);
        self.viz.draw(c, win.x + 6, win.y + 6, win.w - 12, win.h - 12, self.viz_mode);
        scanlines(c, win.x + 6, win.y + 6, win.w - 12, win.h - 12, 0.8);
        chamfer(c, win.x, win.y, win.w, win.h, 14, 0x7A7A7A);
        corner_ticks(c, win, 0x888888);
        let db = 20.0 * sh.peak.get().max(1e-4).log10();
        let info = format!("V{:02}  PEAK {:5.1}DB  GR {:4.1}DB", sh.voices.load(std::sync::atomic::Ordering::Relaxed), db, -20.0 * sh.reduction.get().max(1e-3).log10());
        c.rect(win.x + 14, win.y + 10, info.len() as i32 * 8 + 8, 20, 0x000000);
        tx(c, &info, win.x + 18, win.y + 12, Fnt::M, 0xD0D0D0);
        tx(c, "TAP: NEXT VIEW   K1: VIEW   R1 OR STICK CLICK: BACK", 12, 456, Fnt::M, DIM);
        txr(c, "DREAD", W - 12, 456, Fnt::M, DIM);
    }

    fn paint_extra(&mut self, c: &mut Canvas, e: Extra, r: Rect, f: &Frame) {
        let sh = f.sh;
        match e {
            Extra::Viz => self.paint_viz_window(c, r, false),
            Extra::VizStrip => self.paint_viz_window(c, r, true),
            Extra::Env(k) => {
                let base = [P::AmpA, P::FltA, P::ModA][k] as usize;
                draw_env(c, r, sh.n(base), sh.n(base + 1), sh.n(base + 2), sh.n(base + 3));
            }
            Extra::FilterResp => {
                let key = [sh.n(ix(P::Cutoff)), sh.n(ix(P::Reso)), sh.n(ix(P::FiltMode)), sh.n(ix(P::FiltDrive)), f.sr];
                if key != self.resp_key {
                    self.resp_key = key;
                    self.resp = filter_response(sh, f.sr);
                }
                draw_response(c, r, &self.resp, sh.n(ix(P::Cutoff)));
            }
            Extra::Transfer => draw_transfer(c, r, sh.n(ix(P::Drive)), sh.n(ix(P::Fold))),
            Extra::Sources => draw_sources(c, r, sh),
            Extra::Pads => {
                for pad in 0..16 {
                    let pr = pad_rect(r, pad);
                    let on = f.pads[pad] || self.pad_touch == Some(pad);
                    let note = pad_note(sh, pad);
                    if on {
                        chamfer_fill(c, pr.x, pr.y, pr.w, pr.h, 6, WHITE);
                    } else {
                        chamfer_fill(c, pr.x, pr.y, pr.w, pr.h, 6, CELL);
                        chamfer(c, pr.x, pr.y, pr.w, pr.h, 6, LINE);
                    }
                    txc(c, &note_name(note), pr.x + pr.w / 2, pr.y + pr.h / 2 - 8, Fnt::M, if on { BLACK } else { INK });
                    if note % 12 == sh.pick(ix(P::Root)) as u8 {
                        c.rect(pr.x + 6, pr.y + pr.h - 7, pr.w - 12, 2, if on { BLACK } else { DIM });
                    }
                }
            }
            Extra::Lfo(k) => {
                let (shape_p, hist) = match k {
                    0 => (Some(P::Lfo1Shape), &self.hist[0]),
                    1 => (Some(P::Lfo2Shape), &self.hist[1]),
                    _ => (None, &self.hist[2]),
                };
                draw_lfo(c, r, shape_p.map(|p| sh.pick(ix(p))), hist);
            }
            Extra::Formant => draw_formant(c, r, sh.n(ix(P::Vowel)), sh.n(ix(P::ChoirShift)), sh.n(ix(P::ChoirLevel))),
            Extra::NoiseSlope => draw_noise(c, r, sh.n(ix(P::NoiseColor))),
            Extra::SubWave => draw_sub(c, r, sh.n(ix(P::SubOct))),
            Extra::MetalComb => draw_comb(c, r, sh.n(ix(P::MetalDecay))),
            Extra::Chain => draw_chain(c, r, sh),
            Extra::MacroInfo => {
                let k = self.focus.min(self.layout.cells.len().saturating_sub(1));
                let m = self.layout.cells.get(k).and_then(|c| MACROS.iter().position(|p| *p as usize == c.p)).unwrap_or(0);
                let list: Vec<String> = macro_map(m).iter().take(7).map(|(p, a)| format!("{}{}", defs()[*p as usize].label.to_uppercase(), if *a < 0.0 { "-" } else { "+" })).collect();
                tx(c, &format!("{} MOVES:", MACRO_NAMES[m]), r.x, r.y + 2, Fnt::S, INK);
                tx(c, &clip(&list.join("  "), 120), r.x, r.y + 18, Fnt::S, DIM);
            }
            Extra::Limiter => draw_limiter(c, r, sh),
            Extra::UnisonFan => draw_fan(c, r, sh),
        }
    }
}

pub fn pad_rect(r: Rect, pad: usize) -> Rect {
    let (row, col) = ((pad / 4) as i32, (pad % 4) as i32);
    Rect::new(r.x + col * 60, r.y + row * 60, 56, 56)
}

// ------------------------------------------------------------------ the drawn widgets (every curve is the real function of the controls)

fn plate(c: &mut Canvas, r: Rect) {
    c.rect(r.x, r.y, r.w, r.h, 0x050505);
    chamfer(c, r.x, r.y, r.w, r.h, 4, 0x2E2E2E);
}

fn poly(c: &mut Canvas, pts: &[(f32, f32)], col: u32) {
    for w in pts.windows(2) {
        c.line(w[0].0, w[0].1, w[1].0, w[1].1, 1.0, col);
    }
}

fn shape(x: f32, drive: f32, fold: f32) -> f32 {
    let dg = 1.0 + drive * 9.0;
    let s = (x * dg).tanh() / (1.0 + drive * 1.2);
    let fg = 1.0 + fold * 5.0;
    let fo = (s * fg * 0.5 * std::f32::consts::PI).sin() / fg.sqrt().max(1.0);
    s + (fo - s) * fold.min(1.0)
}

pub fn draw_env(c: &mut Canvas, r: Rect, a: f32, d: f32, s: f32, rl: f32) {
    plate(c, r);
    // the drawing shares one time axis whose widths follow the time knobs; the curve is the engine's own shape
    let (wa, wd, wh, wr) = (0.08 + a * 0.9, 0.08 + d * 0.9, 0.5, 0.08 + rl * 0.9);
    let total = wa + wd + wh + wr;
    let (x0, y0, w, h) = (r.x as f32 + 3.0, r.y as f32 + 3.0, r.w as f32 - 6.0, r.h as f32 - 12.0);
    let level = |t: f32| -> f32 {
        if t < wa {
            t / wa
        } else if t < wa + wd {
            s + (1.0 - s) * (-4.6 * (t - wa) / wd).exp()
        } else if t < wa + wd + wh {
            s
        } else {
            s * (-6.9 * (t - wa - wd - wh) / wr).exp()
        }
    };
    let mut pts = Vec::with_capacity(r.w as usize);
    for px in 0..(w as i32) {
        let t = px as f32 / w * total;
        pts.push((x0 + px as f32, y0 + h - level(t) * h));
    }
    for (i, p) in pts.iter().enumerate().step_by(3) {
        c.rect(p.0 as i32, p.1 as i32 + 1, 1, (y0 + h - p.1) as i32, 0x1C1C1C);
        let _ = i;
    }
    poly(c, &pts, INK);
    for (k, t) in [wa, wa + wd, wa + wd + wh].iter().enumerate() {
        let x = (x0 + t / total * w) as i32;
        for y in (r.y + 3..r.y + r.h - 10).step_by(4) {
            c.rect(x, y, 1, 2, 0x3A3A3A);
        }
        let _ = k;
    }
    for (i, (lab, t)) in [("A", 0.0), ("D", wa), ("S", wa + wd), ("R", wa + wd + wh)].iter().enumerate() {
        tx(c, lab, (x0 + t / total * w) as i32 + 3, r.y + r.h - 12, Fnt::S, DIM);
        let _ = i;
    }
}

/// Magnitude response of the real ladder at the panel settings, measured with sine bursts (no modulation).
fn filter_response(sh: &Shared, sr: f32) -> Vec<f32> {
    let cut = value(ix(P::Cutoff), sh.n(ix(P::Cutoff)));
    let coef = LadderCoef::new(cut, sh.n(ix(P::Reso)), sh.n(ix(P::FiltDrive)), sr);
    let mode = sh.pick(ix(P::FiltMode));
    let mut out = Vec::with_capacity(72);
    for i in 0..72 {
        let f = 30.0 * (600.0f32).powf(i as f32 / 71.0);
        let mut lad = Ladder::default();
        let (mut acc, mut cnt) = (0.0f32, 0);
        let n = ((sr / f) * 6.0).max(900.0) as usize;
        for k in 0..n {
            let x = (std::f32::consts::TAU * f * k as f32 / sr).sin() * 0.1;
            let y = lad.tick(x, &coef, mode);
            if k > n / 2 {
                acc += y * y;
                cnt += 1;
            }
        }
        let g = (acc / cnt.max(1) as f32).sqrt() / (0.1 / 2f32.sqrt());
        out.push(20.0 * g.max(1e-4).log10());
    }
    out
}

fn draw_response(c: &mut Canvas, r: Rect, db: &[f32], cut_n: f32) {
    plate(c, r);
    let (x0, y0, w, h) = (r.x as f32 + 3.0, r.y as f32 + 3.0, r.w as f32 - 6.0, r.h as f32 - 16.0);
    for k in [100.0f32, 1000.0, 10000.0] {
        let x = x0 + (k / 30.0).ln() / 600f32.ln() * w;
        c.rect(x as i32, r.y + 3, 1, r.h - 14, 0x1E1E1E);
        let s = if k >= 1000.0 { format!("{}K", k as i32 / 1000) } else { format!("{}", k as i32) };
        tx(c, &s, x as i32 + 2, r.y + r.h - 12, Fnt::S, 0x6E6E6E);
    }
    let map = |d: f32| y0 + h - ((d + 40.0) / 56.0).clamp(0.0, 1.0) * h;
    c.rect(r.x + 3, map(0.0) as i32, r.w - 6, 1, 0x2A2A2A);
    let pts: Vec<(f32, f32)> = db.iter().enumerate().map(|(i, d)| (x0 + i as f32 / (db.len() - 1) as f32 * w, map(*d))).collect();
    for p in pts.iter().step_by(2) {
        c.rect(p.0 as i32, p.1 as i32 + 1, 1, (y0 + h - p.1).max(0.0) as i32, 0x1C1C1C);
    }
    poly(c, &pts, INK);
    let cx = x0 + cut_n * w;
    for y in (r.y + 3..r.y + r.h - 12).step_by(4) {
        c.rect(cx as i32, y, 1, 2, 0x8A8A8A);
    }
}

fn draw_transfer(c: &mut Canvas, r: Rect, drive: f32, fold: f32) {
    plate(c, r);
    let (cx, cy) = (r.x as f32 + r.w as f32 * 0.5, r.y as f32 + r.h as f32 * 0.5);
    c.rect(r.x + 3, cy as i32, r.w - 6, 1, 0x2A2A2A);
    c.rect(cx as i32, r.y + 3, 1, r.h - 6, 0x2A2A2A);
    let pts: Vec<(f32, f32)> = (0..r.w - 6)
        .map(|i| {
            let x = (i as f32 / (r.w - 7) as f32 * 2.0 - 1.0) * 1.6;
            (r.x as f32 + 3.0 + i as f32, cy - shape(x, drive, fold).clamp(-1.4, 1.4) / 1.4 * (r.h as f32 * 0.46))
        })
        .collect();
    poly(c, &pts, INK);
    tx(c, "TRANSFER", r.x + 6, r.y + 3, Fnt::S, 0x6E6E6E);
}

fn draw_sources(c: &mut Canvas, r: Rect, sh: &Shared) {
    plate(c, r);
    tx(c, "LIVE SOURCES", r.x + 8, r.y + 4, Fnt::S, DIM);
    let items: [(&str, f32, bool); 11] = [
        ("ENV", sh.mods[0].get(), false),
        ("LFO1", sh.mods[1].get(), true),
        ("LFO2", sh.mods[2].get(), true),
        ("EVOLVE", sh.mods[3].get(), true),
        ("WHEEL", sh.expr[X_WHEEL].get(), false),
        ("AFTER", sh.expr[X_AT].get(), false),
        ("STICKX", sh.expr[X_STICKX].get(), true),
        ("STICKY", sh.expr[X_STICKY].get(), true),
        ("HAND L", sh.expr[X_HANDL].get(), false),
        ("HAND R", sh.expr[X_HANDR].get(), false),
        ("PRESS", sh.expr[X_PRESS].get(), false),
    ];
    let cw = (r.w - 16) / items.len() as i32;
    for (i, (name, v, bi)) in items.iter().enumerate() {
        let x = r.x + 8 + i as i32 * cw;
        let (by, bh) = (r.y + 22, r.h - 44);
        c.rect(x + cw / 2 - 5, by, 10, bh, 0x161616);
        let n = if *bi { (v + 1.0) * 0.5 } else { *v }.clamp(0.0, 1.0);
        let top = by + bh - (n * bh as f32) as i32;
        if *bi {
            let mid = by + bh / 2;
            c.rect(x + cw / 2 - 5, top.min(mid), 10, (top - mid).abs().max(1), INK);
            c.rect(x + cw / 2 - 7, mid, 14, 1, DIM);
        } else {
            c.rect(x + cw / 2 - 5, top, 10, by + bh - top, INK);
        }
        txc(c, name, x + cw / 2, r.y + r.h - 16, Fnt::S, DIM);
    }
}

fn draw_lfo(c: &mut Canvas, r: Rect, shape: Option<usize>, hist: &[f32; 96]) {
    plate(c, r);
    let (x0, y0, h) = (r.x as f32 + 4.0, r.y as f32 + 4.0, r.h as f32 - 8.0);
    let mid = y0 + h / 2.0;
    c.rect(r.x + 3, mid as i32, r.w - 6, 1, 0x222222);
    let mut sx = x0;
    if let Some(sh) = shape {
        let wv = 90.0;
        let pts: Vec<(f32, f32)> = (0..90)
            .map(|i| {
                let p = i as f32 / 89.0;
                let v = match sh {
                    0 => (std::f32::consts::TAU * p).sin(),
                    1 => 4.0 * (p - 0.5).abs() - 1.0,
                    2 => 2.0 * p - 1.0,
                    3 => {
                        if p < 0.5 {
                            1.0
                        } else {
                            -1.0
                        }
                    }
                    4 => [0.6, -0.3, 0.9, -0.8, 0.2][((p * 5.0) as usize).min(4)],
                    _ => (std::f32::consts::TAU * p).sin() * 0.7 + (std::f32::consts::TAU * p * 2.0).sin() * 0.3,
                };
                (x0 + i as f32 / 89.0 * wv, mid - v * h * 0.42)
            })
            .collect();
        poly(c, &pts, DIM);
        sx = x0 + wv + 8.0;
        c.rect(sx as i32 - 4, r.y + 4, 1, r.h - 8, 0x2A2A2A);
    }
    let w = r.x as f32 + r.w as f32 - 4.0 - sx;
    let pts: Vec<(f32, f32)> = hist.iter().enumerate().map(|(i, v)| (sx + i as f32 / 95.0 * w, mid - v.clamp(-1.0, 1.0) * h * 0.42)).collect();
    poly(c, &pts, INK);
}

fn draw_formant(c: &mut Canvas, r: Rect, vowel: f32, shift: f32, level: f32) {
    plate(c, r);
    let sh = (((shift * 2.0 - 1.0) * 0.4).exp2()).clamp(0.5, 2.0);
    let fr = vowel_freqs(vowel, sh);
    let (x0, y0, w, h) = (r.x as f32 + 3.0, r.y as f32 + 3.0, r.w as f32 - 6.0, r.h as f32 - 16.0);
    let fx = |f: f32| x0 + ((f / 100.0).ln() / 60f32.ln()).clamp(0.0, 1.0) * w;
    for k in [200.0f32, 500.0, 1000.0, 2000.0, 5000.0] {
        c.rect(fx(k) as i32, r.y + 3, 1, r.h - 14, 0x1C1C1C);
        let s = if k >= 1000.0 { format!("{}K", k as i32 / 1000) } else { format!("{}", k as i32) };
        tx(c, &s, fx(k) as i32 + 2, r.y + r.h - 12, Fnt::S, 0x6E6E6E);
    }
    let mut pts = Vec::new();
    for i in 0..(w as i32) {
        let f = 100.0 * (60f32).powf(i as f32 / w);
        let mut m = 0.0f32;
        for k in 0..3 {
            let (x, q) = (f / fr[k], FORMANT_Q[k]);
            // the analog band-pass magnitude the filter is built from
            let b = (x / q) / (((1.0 - x * x).powi(2) + (x / q).powi(2)).sqrt());
            m += b * FORMANT_GAIN[k];
        }
        pts.push((x0 + i as f32, y0 + h - (m * 0.55).min(1.0) * h * (0.35 + 0.65 * level.max(0.15))));
    }
    poly(c, &pts, INK);
    for k in 0..3 {
        let x = fx(fr[k]) as i32;
        for y in (r.y + 4..r.y + r.h - 12).step_by(4) {
            c.rect(x, y, 1, 2, 0x8A8A8A);
        }
    }
}

fn draw_noise(c: &mut Canvas, r: Rect, colour: f32) {
    plate(c, r);
    let cc = colour * 3.0;
    // dB per octave of the four noises: brown -6, pink -3, white 0, blue +3
    let slope = if cc < 1.0 { -6.0 + 3.0 * cc } else if cc < 2.0 { -3.0 + 3.0 * (cc - 1.0) } else { 3.0 * (cc - 2.0) };
    let (x0, w, mid, h) = (r.x as f32 + 4.0, r.w as f32 - 8.0, r.y as f32 + r.h as f32 * 0.5, r.h as f32);
    c.rect(r.x + 3, mid as i32, r.w - 6, 1, 0x222222);
    let pts: Vec<(f32, f32)> = (0..(w as i32)).map(|i| (x0 + i as f32, mid - (slope * (i as f32 / w - 0.5) * 9.0) / 9.0 * h * 0.045 * 9.0 / 3.0)).collect();
    poly(c, &pts, INK);
    tx(c, &format!("{:+.1} DB/OCT", slope), r.x + 6, r.y + 3, Fnt::S, DIM);
}

fn draw_sub(c: &mut Canvas, r: Rect, oct: f32) {
    plate(c, r);
    let (x0, w, mid, h) = (r.x as f32 + 4.0, r.w as f32 - 8.0, r.y as f32 + r.h as f32 * 0.5, r.h as f32);
    c.rect(r.x + 3, mid as i32, r.w - 6, 1, 0x222222);
    let pts: Vec<(f32, f32)> = (0..(w as i32))
        .map(|i| {
            let p = i as f32 / w;
            let v = (1.0 - oct) * (std::f32::consts::TAU * p * 2.0).sin() + oct * (std::f32::consts::TAU * p).sin();
            (x0 + i as f32, mid - v * h * 0.4)
        })
        .collect();
    poly(c, &pts, INK);
}

fn draw_comb(c: &mut Canvas, r: Rect, decay: f32) {
    plate(c, r);
    let fb = 0.8 + 0.1995 * decay;
    let (x0, w, y0, h) = (r.x as f32 + 4.0, r.w as f32 - 8.0, r.y as f32 + 4.0, r.h as f32 - 8.0);
    let pts: Vec<(f32, f32)> = (0..(w as i32))
        .map(|i| {
            let ph = i as f32 / w * 12.0 * std::f32::consts::TAU; // twelve harmonics of the resonator
            let mag = 1.0 / ((1.0 - fb * ph.cos()).powi(2) + (fb * ph.sin()).powi(2)).sqrt();
            let db = 20.0 * mag.log10();
            (x0 + i as f32, y0 + h - ((db + 6.0) / 54.0).clamp(0.0, 1.0) * h)
        })
        .collect();
    poly(c, &pts, INK);
    tx(c, "RESONATOR COMB", r.x + 6, r.y + 3, Fnt::S, DIM);
}

fn draw_fan(c: &mut Canvas, r: Rect, sh: &Shared) {
    plate(c, r);
    let n = sh.pick(ix(P::AVoices)) + 1;
    let det = value(ix(P::ADetune), sh.n(ix(P::ADetune)));
    let spread = sh.n(ix(P::ASpread));
    let mid = r.x as f32 + r.w as f32 * 0.5;
    c.rect(mid as i32, r.y + 2, 1, r.h - 4, 0x2A2A2A);
    for k in 0..n {
        let t = if n == 1 { 0.0 } else { 2.0 * k as f32 / (n - 1) as f32 - 1.0 };
        let x = mid + t * (det / 100.0).min(1.0) * (r.w as f32 * 0.45);
        let hgt = 6.0 + (1.0 - (t * spread).abs()) * (r.h as f32 - 12.0);
        c.rect(x as i32, (r.y as f32 + r.h as f32 * 0.5 - hgt * 0.5) as i32, 2, hgt as i32, INK);
    }
    tx(c, &format!("{}x  {:.1}CT", n, det), r.x + 4, r.y + r.h - 12, Fnt::S, DIM);
}

fn draw_chain(c: &mut Canvas, r: Rect, sh: &Shared) {
    let on = |p: P| sh.n(ix(p)) > 0.01;
    let blocks: [(&str, bool); 14] = [
        ("OSC", on(P::ALevel) || on(P::BLevel)),
        ("SUB", on(P::SubLevel)),
        ("NOI", on(P::NoiseLevel)),
        ("CHR", on(P::ChoirLevel)),
        ("MTL", on(P::MetalLevel)),
        ("FLT", true),
        ("F2", sh.pick(ix(P::F2Mode)) != 0),
        ("GRT", on(P::GritMix)),
        ("DRV", on(P::Drive) || on(P::Fold)),
        ("IMP", on(P::Impact)),
        ("ENS", on(P::EnsMix)),
        ("DLY", on(P::DlyMix)),
        ("HAL", on(P::HallMix)),
        ("ABY", on(P::AbyssMix)),
    ];
    let cols = ((r.w + 2) / 32).max(1).min(14) as usize;
    let rows = (blocks.len() + cols - 1) / cols;
    let bw = (r.w - (cols as i32 - 1) * 2) / cols as i32;
    let bh = ((r.h - (rows as i32 - 1) * 2) / rows as i32).min(22);
    for (i, (name, active)) in blocks.iter().enumerate() {
        let (cx, cy) = (i % cols, i / cols);
        let b = Rect::new(r.x + cx as i32 * (bw + 2), r.y + cy as i32 * (bh + 2), bw, bh);
        if *active {
            chamfer_fill(c, b.x, b.y, b.w, b.h, 3, INK);
            txc(c, name, b.x + b.w / 2, b.y + (b.h - 12) / 2, Fnt::S, BLACK);
        } else {
            chamfer(c, b.x, b.y, b.w, b.h, 3, 0x333333);
            txc(c, name, b.x + b.w / 2, b.y + (b.h - 12) / 2, Fnt::S, 0x707070);
        }
    }
}

fn draw_limiter(c: &mut Canvas, r: Rect, sh: &Shared) {
    plate(c, r);
    let ceil = value(ix(P::Ceiling), sh.n(ix(P::Ceiling)));
    let pk = 20.0 * sh.peak.get().max(1e-4).log10();
    let gr = -20.0 * sh.reduction.get().max(1e-3).log10();
    let m = |db: f32| ((db + 48.0) / 48.0).clamp(0.0, 1.0);
    let bw = r.w - 16;
    tx(c, "OUT", r.x + 8, r.y + 6, Fnt::S, DIM);
    c.rect(r.x + 8, r.y + 20, bw, 8, 0x1C1C1C);
    let n = (bw as f32 * m(pk)) as i32;
    for s in 0..(n / 4) {
        c.rect(r.x + 8 + s * 4, r.y + 20, 3, 8, INK);
    }
    c.rect(r.x + 8 + (bw as f32 * m(ceil)) as i32, r.y + 16, 2, 16, WHITE);
    tx(c, "LIMIT GAIN REDUCTION", r.x + 8, r.y + 40, Fnt::S, DIM);
    c.rect(r.x + 8, r.y + 54, bw, 8, 0x1C1C1C);
    let g = ((gr / 12.0).clamp(0.0, 1.0) * bw as f32) as i32;
    c.rect(r.x + 8, r.y + 54, g, 8, INK);
    txr(c, &format!("{:.1} DB", gr), r.x + r.w - 8, r.y + 40, Fnt::S, INK);
    txr(c, &format!("{:.1} DB", pk), r.x + r.w - 8, r.y + 6, Fnt::S, INK);
}
