//! DREAD's self-drawn 800x480 picture, made for a 5 inch finger-operated touch screen (about 186 ppi, so 48 px is
//! 6.5 mm). Strictly monochrome chrome (black, white, greys): chamfered tiles, scanline glass, etched labels, focus by
//! inversion. The only colour is the neon visualiser (`viz.rs`).
//!
//! Every screen has the same skeleton, top to bottom:
//!   * the page tabs (PLAY, SOUND, TONE, MOVE, SPACE, VIZ), 50 px tall;
//!   * the PRESET BAR: previous, the preset name (tap for the browser), favourite star, next, level meter;
//!   * the card chips: a page is split into a few cards (at most eight big tiles each) and a chip row picks one;
//!   * the card itself, and under it the FOCUS DOCK: tap a tile to select it (inverted), then edit it with the big
//!     fader strip, the big - / + buttons (FINE or COARSE steps), or by dragging the tile itself; a double tap resets.
//! Two screens replace the skeleton: the full-screen visualiser and the full-screen preset browser.
//!
//! Tiles are read from `params::defs()`, so the screen can never drift from the control list; a test proves every
//! control is reachable. All geometry is on the 8 px grid and every hit zone is at least 48 px in both directions.
#![allow(dead_code)]

use super::browse::Browse;
use super::dsp::*;
use super::engine::*;
use super::params::*;
use super::viz::{self, Viz};
use crate::apps::pedalboard::canvas::*;
use std::sync::atomic::{AtomicI32, Ordering::Relaxed};

pub const W: i32 = 800;
pub const H: i32 = 480;
pub const GAP: i32 = 8;

pub const BLACK: u32 = 0x000000;
pub const WHITE: u32 = 0xFFFFFF;
pub const INK: u32 = 0xF0F0F0;
/// secondary text: 8:1 on the tile fill
pub const DIM: u32 = 0xA8A8A8;
pub const LINE: u32 = 0x505050;
pub const FAINT: u32 = 0x1E1E1E;
pub const CELL: u32 = 0x0F0F0F;
pub const PANEL: u32 = 0x070707;
pub const TRACK: u32 = 0x2E2E2E;

/// The smallest hit zone edge, in pixels.
pub const MIN_HIT: i32 = 48;
/// Type sizes: tile titles are 20 px (strong), chips 16 px, values 24 px, the preset name 32 px, plot captions 12 px.
pub const TITLE_PX: i32 = 20;
/// Width of one character of a tile title, in pixels.
pub const TITLE_CW: i32 = 10;
/// The brighter colour of a tile title at rest, and on a focused (inverted) tile: 12:1 and 17:1.
pub const TITLE_INK: u32 = 0xDCDCDC;
pub const TITLE_INK_FOCUS: u32 = 0x101010;
pub const F_CAP: Fnt = Fnt::S;
pub const F_LABEL: Fnt = Fnt::M;
pub const F_VALUE: Fnt = Fnt::L;
pub const F_NAME: Fnt = Fnt::XL;

// ---- the skeleton
pub const TAB_Y: i32 = 2;
pub const TAB_H: i32 = 50;
pub const BAR_Y: i32 = 60;
pub const BAR_H: i32 = 52;
pub const CHIP_Y: i32 = 120;
pub const CHIP_H: i32 = 48;
pub const BODY_Y: i32 = 176;
pub const BODY_DOCK: Rect = Rect::new(8, 176, 784, 216);
pub const BODY_FULL: Rect = Rect::new(8, 176, 784, 296);
pub const PREV: Rect = Rect::new(8, BAR_Y, 64, BAR_H);
pub const NAME: Rect = Rect::new(80, BAR_Y, 536, BAR_H);
pub const STAR_R: Rect = Rect::new(624, BAR_Y, 64, BAR_H);
pub const NEXT: Rect = Rect::new(696, BAR_Y, 64, BAR_H);
pub const METER: Rect = Rect::new(768, BAR_Y + 2, 24, BAR_H - 4);
/// The full-screen visualiser's window and the browser's list.
pub const VIZ_WIN: Rect = Rect::new(8, 68, 784, 404);
pub const LIST: Rect = Rect::new(8, 116, 620, 356);
pub const ROW_PITCH: i32 = 72;
pub const ROW_H: i32 = 64;

static MIN_FONT: AtomicI32 = AtomicI32::new(i32::MAX);
/// The smallest glyph height (px) any text so far was drawn with; tests assert it stays at 12 or more.
pub fn min_font_seen() -> i32 {
    MIN_FONT.load(Relaxed)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Play,
    Sound,
    Tone,
    Move,
    Space,
    Viz,
    Browse,
}
/// The six tabs.
pub const PAGES: [Page; 6] = [Page::Play, Page::Sound, Page::Tone, Page::Move, Page::Space, Page::Viz];
/// Every screen, the tabs and the preset browser.
pub const ALL_PAGES: [Page; 7] = [Page::Play, Page::Sound, Page::Tone, Page::Move, Page::Space, Page::Viz, Page::Browse];
impl Page {
    pub fn name(self) -> &'static str {
        match self {
            Page::Play => "PLAY",
            Page::Sound => "SOUND",
            Page::Tone => "TONE",
            Page::Move => "MOVE",
            Page::Space => "SPACE",
            Page::Viz => "VIZ",
            Page::Browse => "PRESETS",
        }
    }
    pub fn index(self) -> usize {
        PAGES.iter().position(|p| *p == self).unwrap_or(0)
    }
    /// The card chips of the page.
    pub fn subs(self) -> &'static [&'static str] {
        match self {
            Page::Play => &["PERFORM", "VOICE", "KEYS", "ARP", "SOURCES", "EFFECTS"],
            Page::Sound => &["OSC A", "A WARP", "OSC B", "B WARP", "SUB/NOISE", "CHOIR", "METAL"],
            Page::Tone => &["FILTER", "FILTER 2", "DRIVE"],
            Page::Move => &["AMP ENV", "ENV 2", "ENV 3", "LFO 1", "LFO 2/EVO", "MAT 1-3", "MAT 4-6", "MAT 7-9", "MAT 10-12"],
            Page::Space => &["ENS+FRZ", "DELAY", "HALL", "ABYSS", "OUTPUT"],
            Page::Viz | Page::Browse => &[],
        }
    }
    /// Does this card show the focus dock?
    pub fn has_dock(self, sub: usize) -> bool {
        match self {
            Page::Play => !matches!(sub, 0 | 4 | 5),
            Page::Viz | Page::Browse => false,
            _ => true,
        }
    }
}
/// Every card as (page, sub), in the order R1 walks them.
pub fn cards() -> Vec<(Page, usize)> {
    let mut v = Vec::new();
    for p in [Page::Play, Page::Sound, Page::Tone, Page::Move, Page::Space] {
        for s in 0..p.subs().len() {
            v.push((p, s));
        }
    }
    v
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
    pub fn min_side(&self) -> i32 {
        self.w.min(self.h)
    }
    pub fn apart(&self, o: &Rect) -> bool {
        self.x + self.w <= o.x || o.x + o.w <= self.x || self.y + self.h <= o.y || o.y + o.h <= self.y
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extra {
    Env(usize),
    FilterResp,
    Transfer,
    Lfo(usize),
    Formant,
    NoiseSlope,
    SubWave,
    MetalComb,
    Limiter,
    UnisonFan(usize),
    Viz,
}

/// Buttons that are not a parameter tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Btn {
    Arp,
    Cat,
    /// a signal chain block (0..14): tap mutes it or brings it back
    Chain(usize),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DockPart {
    Minus,
    Plus,
    Strip,
    Fine,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BBtn {
    Back,
    PgUp,
    PgDn,
    Random,
    Init,
    Sheet,
    /// the persistent AUDITION switch: on = a loaded preset plays a short chord
    Audition,
}

pub struct Cell {
    pub p: usize,
    pub r: Rect,
    /// a tall fader (drag up and down)
    pub vert: bool,
    /// a tap steps a choice straight away (no dock on this card)
    pub quick: bool,
    /// a caption in place of the control's own label ("" = its label)
    pub cap: &'static str,
}
pub struct Dock {
    pub info: Rect,
    pub minus: Rect,
    pub strip: Rect,
    pub plus: Rect,
    pub fine: Rect,
}
pub fn dock() -> Dock {
    Dock { info: Rect::new(8, 400, 168, 72), minus: Rect::new(184, 400, 72, 72), strip: Rect::new(264, 400, 368, 72), plus: Rect::new(640, 400, 72, 72), fine: Rect::new(720, 400, 72, 72) }
}
#[derive(Default)]
pub struct Layout {
    pub cells: Vec<Cell>,
    pub extras: Vec<(Extra, Rect)>,
    pub buttons: Vec<(Btn, Rect)>,
    pub dock: Option<Dock>,
    pub pads: Option<Rect>,
}

enum It {
    C(usize),
    CS(usize, i32),
    X(Extra, i32),
}
fn c(p: P) -> It {
    It::C(ix(p))
}
fn cu(i: usize) -> It {
    It::C(i)
}

/// Lays rows of items into `area`: each row has its own column count, an item spans one or more columns.
fn rows(l: &mut Layout, area: Rect, rs: &[(i32, Vec<It>)]) {
    let n = rs.len() as i32;
    let rh = (area.h - (n - 1) * GAP) / n;
    for (ri, (cols, items)) in rs.iter().enumerate() {
        let cw = (area.w - (cols - 1) * GAP) / cols;
        let y = area.y + ri as i32 * (rh + GAP);
        let mut col = 0;
        for it in items {
            let span = match it {
                It::CS(_, s) | It::X(_, s) => *s,
                _ => 1,
            };
            let r = Rect::new(area.x + col * (cw + GAP), y, span * cw + (span - 1) * GAP, rh);
            match it {
                It::C(p) | It::CS(p, _) => l.cells.push(Cell { p: *p, r, vert: false, quick: false, cap: "" }),
                It::X(e, _) => l.extras.push((*e, r)),
            }
            col += span;
        }
    }
}

/// The three tiles of matrix row `r` (source, target, amount); the number plate and the arrows are drawn between.
pub fn mrow(r: i32) -> [Rect; 3] {
    let y = BODY_Y + r * (64 + GAP);
    [Rect::new(56, y, 228, 64), Rect::new(308, y, 228, 64), Rect::new(560, y, 232, 64)]
}

/// The blocks of the signal chain pages: name, the controls that mute it (empty = always on).
pub const CHAIN: [(&str, &[P]); 14] = [
    ("OSC", &[P::ALevel, P::BLevel]),
    ("SUB", &[P::SubLevel]),
    ("NOISE", &[P::NoiseLevel]),
    ("CHOIR", &[P::ChoirLevel]),
    ("METAL", &[P::MetalLevel]),
    ("FILTER", &[]),
    ("FILTER 2", &[P::F2Mode]),
    ("GRIT", &[P::GritMix]),
    ("DRIVE", &[P::Drive, P::Fold]),
    ("IMPACT", &[P::Impact]),
    ("ENSEMBLE", &[P::EnsMix]),
    ("DELAY", &[P::DlyMix]),
    ("HALL", &[P::HallMix]),
    ("ABYSS", &[P::AbyssMix]),
];

pub fn chain_active(sh: &Shared, i: usize) -> bool {
    let ps = CHAIN[i].1;
    if ps.is_empty() {
        return true;
    }
    ps.iter().any(|p| sh.n(ix(*p)) > 0.01)
}

pub fn pad_rect(r: Rect, pad: usize) -> Rect {
    let (row, col) = ((pad / 4) as i32, (pad % 4) as i32);
    Rect::new(r.x + col * 56, r.y + row * 56, 48, 48)
}

pub fn build(page: Page, sub: usize) -> Layout {
    let mut l = Layout::default();
    if page.has_dock(sub) {
        l.dock = Some(dock());
    }
    let b = BODY_DOCK;
    let sub = sub.min(page.subs().len().saturating_sub(1));
    match (page, sub) {
        (Page::Play, 0) => {
            for (i, p) in MACROS.iter().enumerate() {
                l.cells.push(Cell { p: ix(*p), r: Rect::new(8 + i as i32 * 80, BODY_Y, 72, BODY_FULL.h), vert: true, quick: false, cap: "" });
            }
            l.cells.push(Cell { p: ix(P::Mode), r: Rect::new(408, BODY_Y, 188, 64), vert: false, quick: true, cap: "MODE" });
            l.buttons.push((Btn::Arp, Rect::new(604, BODY_Y, 188, 64)));
            l.buttons.push((Btn::Cat, Rect::new(408, BODY_Y + 72, 384, 64)));
            l.extras.push((Extra::Viz, Rect::new(408, BODY_Y + 144, 384, 152)));
        }
        (Page::Play, 1) => rows(&mut l, b, &[(3, vec![c(P::Level), c(P::Mode), c(P::Voices)]), (3, vec![c(P::Glide), c(P::Transpose), c(P::Drift)])]),
        (Page::Play, 2) => {
            rows(&mut l, Rect::new(8, BODY_Y, 552, 216), &[(1, vec![c(P::Scale)]), (2, vec![c(P::Root), c(P::Octave)])]);
            l.pads = Some(Rect::new(576, BODY_Y, 216, 216));
        }
        (Page::Play, 3) => rows(&mut l, b, &[(3, vec![c(P::ArpRate), c(P::ArpDir), c(P::ArpOct)]), (3, vec![c(P::ArpGate), c(P::ArpPattern), c(P::ArpSwing)])]),
        (Page::Play, s) => {
            // the two signal chain pages: seven big blocks each
            let (from, to) = if s == 4 { (0, 7) } else { (7, 14) };
            let cw = (784 - 3 * GAP) / 4;
            for (k, i) in (from..to).enumerate() {
                let (rw, cl) = ((k / 4) as i32, (k % 4) as i32);
                l.buttons.push((Btn::Chain(i), Rect::new(8 + cl * (cw + GAP), BODY_Y + rw * (116 + GAP), cw, 116)));
            }
        }
        (Page::Sound, 0) => rows(&mut l, b, &[(4, vec![c(P::AWave), c(P::ALevel), c(P::AOct), c(P::AVoices)]), (4, vec![c(P::ADetune), c(P::ASpread), It::X(Extra::UnisonFan(0), 2)])]),
        (Page::Sound, 1) => rows(&mut l, b, &[(2, vec![c(P::ATable), c(P::APw)]), (2, vec![c(P::AFm), c(P::AFmRatio)])]),
        (Page::Sound, 2) => rows(&mut l, b, &[(4, vec![c(P::BWave), c(P::BLevel), c(P::BOct), c(P::BTune)]), (4, vec![c(P::BVoices), c(P::BDetune), c(P::BSpread), It::X(Extra::UnisonFan(1), 1)])]),
        (Page::Sound, 3) => rows(&mut l, b, &[(2, vec![c(P::BTable), c(P::BPw)]), (2, vec![c(P::BFm), c(P::BFmRatio)])]),
        (Page::Sound, 4) => rows(&mut l, b, &[(4, vec![c(P::SubLevel), c(P::SubOct), c(P::NoiseLevel), c(P::NoiseColor)]), (2, vec![It::X(Extra::SubWave, 1), It::X(Extra::NoiseSlope, 1)])]),
        (Page::Sound, 5) => rows(&mut l, b, &[(3, vec![c(P::ChoirLevel), c(P::Vowel), c(P::ChoirShift)]), (1, vec![It::X(Extra::Formant, 1)])]),
        (Page::Sound, _) => rows(&mut l, b, &[(4, vec![c(P::MetalLevel), c(P::MetalDecay), c(P::MetalTone), c(P::MetalOct)]), (1, vec![It::X(Extra::MetalComb, 1)])]),
        (Page::Tone, 0) => rows(&mut l, b, &[(4, vec![c(P::FiltMode), c(P::Cutoff), c(P::Reso), c(P::FiltDrive)]), (4, vec![c(P::FiltEnv), c(P::KeyTrack), It::X(Extra::FilterResp, 2)])]),
        (Page::Tone, 1) => rows(&mut l, b, &[(2, vec![c(P::F2Mode), c(P::F2Freq)]), (2, vec![c(P::F2Res), c(P::F2Mix)])]),
        (Page::Tone, _) => rows(&mut l, b, &[(4, vec![c(P::Drive), c(P::Fold), c(P::Impact), c(P::GritMix)]), (4, vec![c(P::GritBits), c(P::GritRate), It::X(Extra::Transfer, 2)])]),
        (Page::Move, s @ 0..=2) => {
            let base = [P::AmpA, P::FltA, P::ModA][s] as usize;
            rows(&mut l, b, &[(1, vec![It::X(Extra::Env(s), 1)]), (4, (0..4).map(|i| cu(base + i)).collect())]);
        }
        (Page::Move, 3) => rows(&mut l, b, &[(1, vec![It::X(Extra::Lfo(0), 1)]), (3, vec![c(P::Lfo1Rate), c(P::Lfo1Shape), c(P::Lfo1Sync)])]),
        (Page::Move, 4) => rows(&mut l, b, &[(2, vec![It::X(Extra::Lfo(1), 1), It::X(Extra::Lfo(2), 1)]), (3, vec![c(P::Lfo2Rate), c(P::Lfo2Shape), c(P::EvolveRate)])]),
        (Page::Move, s) => {
            for r in 0..3 {
                let slot = (s - 5) * 3 + r;
                let rs = mrow(r as i32);
                for (k, cap) in ["SOURCE", "TARGET", "AMOUNT"].iter().enumerate() {
                    l.cells.push(Cell { p: mx(slot, k), r: rs[k], vert: false, quick: false, cap });
                }
            }
        }
        (Page::Space, 0) => rows(&mut l, b, &[(3, vec![c(P::EnsMix), c(P::EnsDepth), c(P::EnsRate)]), (2, vec![c(P::SpecFreeze), c(P::SpecMix)])]),
        (Page::Space, 1) => rows(&mut l, b, &[(3, vec![c(P::DlyMix), c(P::DlyTime), c(P::DlyFdbk)]), (2, vec![c(P::DlyTone), c(P::DlySpread)])]),
        (Page::Space, 2) => rows(&mut l, b, &[(3, vec![c(P::HallMix), c(P::HallDecay), c(P::HallSize)]), (3, vec![c(P::HallDamp), c(P::HallPre), c(P::HallFreeze)])]),
        (Page::Space, 3) => rows(&mut l, b, &[(3, vec![c(P::AbyssMix), c(P::AbyssDecay), c(P::AbyssShimmer)]), (2, vec![c(P::AbyssPitch), c(P::AbyssFreeze)])]),
        (Page::Space, _) => rows(&mut l, b, &[(2, vec![c(P::Width), c(P::Ceiling)]), (1, vec![It::X(Extra::Limiter, 1)])]),
        (Page::Viz, _) | (Page::Browse, _) => {}
    }
    l
}

// ------------------------------------------------------------------ drawing helpers

pub fn tx(c: &mut Canvas, s: &str, x: i32, y: i32, f: Fnt, col: u32) {
    MIN_FONT.fetch_min(f.ch(), Relaxed);
    c.text(s, x, y, f, 1, col, -1);
}
pub fn txr(c: &mut Canvas, s: &str, x: i32, y: i32, f: Fnt, col: u32) {
    MIN_FONT.fetch_min(f.ch(), Relaxed);
    c.text(s, x, y, f, 1, col, 1);
}
pub fn txc(c: &mut Canvas, s: &str, x: i32, y: i32, f: Fnt, col: u32) {
    MIN_FONT.fetch_min(f.ch(), Relaxed);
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

/// Signed distance (px, negative inside) from `(px, py)` to the polygon `v` (any simple polygon).
fn sd_poly(v: &[(f32, f32)], px: f32, py: f32) -> f32 {
    let n = v.len();
    let mut d = (px - v[0].0).powi(2) + (py - v[0].1).powi(2);
    let mut s = 1.0f32;
    let mut j = n - 1;
    for i in 0..n {
        let (ex, ey) = (v[j].0 - v[i].0, v[j].1 - v[i].1);
        let (wx, wy) = (px - v[i].0, py - v[i].1);
        let t = ((wx * ex + wy * ey) / (ex * ex + ey * ey)).clamp(0.0, 1.0);
        d = d.min((wx - ex * t).powi(2) + (wy - ey * t).powi(2));
        let c = [py >= v[i].1, py < v[j].1, ex * wy > ey * wx];
        if c.iter().all(|b| *b) || c.iter().all(|b| !*b) {
            s = -s;
        }
        j = i;
    }
    s * d.sqrt()
}

/// The favourite star, one routine for the bar, the browser rows and the FAVS chip: a five-point star (inner radius
/// 0.382 of the outer, the pentagram ratio) with softly rounded corners, anti-aliased from a signed distance field, so
/// it stays crisp at any size and at 2x. Off: a clean outline of `col` on `bg`. On: filled with `col`, the ten facets
/// of a bevelled star lit alternately (the shaded halves mix `col` toward `bg`) and a hairline inner rim that picks out
/// the bevel. Only greys are ever mixed, so the picture stays monochrome. `r` is the outer radius.
pub fn draw_star(c: &mut Canvas, cx: f32, cy: f32, r: f32, on: bool, col: u32, bg: u32) {
    use std::f32::consts::PI;
    let round = (r * 0.07).max(0.6);
    let (ro, ri) = ((r - round * 1.6).max(1.0), (r - round * 1.6).max(1.0) * 0.381_966);
    // the visual centre of a star sits a tenth of its radius below the centre of its circle
    let cy = cy + r * 0.1;
    let v: Vec<(f32, f32)> = (0..10)
        .map(|k| {
            let a = -PI / 2.0 + k as f32 * PI / 5.0;
            let rr = if k % 2 == 0 { ro } else { ri };
            (cx + rr * a.cos(), cy + rr * a.sin())
        })
        .collect();
    let stroke = (r * 0.115).max(1.5);
    let shade = mix(col, bg, 0.20);
    let rim = mix(col, bg, 0.38);
    let (x0, x1, y0, y1) = ((cx - r - 2.0).floor() as i32, (cx + r + 2.0).ceil() as i32, (cy - r - 2.0).floor() as i32, (cy + r + 2.0).ceil() as i32);
    for y in y0..y1 {
        for x in x0..x1 {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let d = sd_poly(&v, fx, fy) - round;
            if d > 1.0 {
                continue;
            }
            let cover = (0.5 - d).clamp(0.0, 1.0);
            if !on {
                // a ring of constant width centred on the edge, pulled inside so the outline stays within `r`
                let ring = (0.5 - ((d + stroke * 0.5).abs() - stroke * 0.5)).clamp(0.0, 1.0);
                c.put(x, y, col, ring);
                continue;
            }
            // which half of which point: the sign of the angle from the nearest tip direction
            let a = (fy - cy).atan2(fx - cx) + PI / 2.0;
            let sector = (a / (2.0 * PI / 5.0)).rem_euclid(5.0);
            let left = sector.fract() >= 0.5;
            let mut px = if left { col } else { shade };
            // the rim: a hairline just inside the edge
            let inner = (0.5 - ((d + stroke * 1.15).abs() - 0.4)).clamp(0.0, 1.0) * 0.7;
            if inner > 0.0 {
                px = mix(px, rim, inner);
            }
            c.put(x, y, px, cover);
        }
    }
}

/// Glyph coverage for the 20 px strong title type: the bundled 12x24 face, emboldened by a pixel and area-averaged down
/// to 10x20 (so the strokes keep their weight and the edges are smooth). Built once; ASCII 32..=126.
fn title_glyphs() -> &'static Vec<[u8; (TITLE_CW * TITLE_PX) as usize]> {
    static G: std::sync::OnceLock<Vec<[u8; (TITLE_CW * TITLE_PX) as usize]>> = std::sync::OnceLock::new();
    G.get_or_init(|| {
        let (sw, sh) = (Fnt::L.cw(), Fnt::L.ch());
        (32u8..=126)
            .map(|ch| {
                let mut g = Canvas::new(sw as usize, sh as usize);
                g.fill(0);
                g.text(&(ch as char).to_string(), 0, 0, Fnt::L, 1, 0xFFFFFF, -1);
                let on = |x: i32, y: i32| -> f32 {
                    if x < 0 || y < 0 || x >= sw || y >= sh {
                        return 0.0;
                    }
                    if g.get(x, y) & 0xFF > 127 || (x > 0 && g.get(x - 1, y) & 0xFF > 127) { 1.0 } else { 0.0 }
                };
                let mut out = [0u8; (TITLE_CW * TITLE_PX) as usize];
                let (kx, ky) = (sw as f32 / TITLE_CW as f32, sh as f32 / TITLE_PX as f32);
                for oy in 0..TITLE_PX {
                    for ox in 0..TITLE_CW {
                        let (mut acc, mut wsum) = (0.0f32, 0.0f32);
                        let (xa, xb, ya, yb) = (ox as f32 * kx, (ox + 1) as f32 * kx, oy as f32 * ky, (oy + 1) as f32 * ky);
                        for sy in ya.floor() as i32..yb.ceil() as i32 {
                            for sx in xa.floor() as i32..xb.ceil() as i32 {
                                let w = ((sx as f32 + 1.0).min(xb) - (sx as f32).max(xa)).max(0.0) * ((sy as f32 + 1.0).min(yb) - (sy as f32).max(ya)).max(0.0);
                                acc += w * on(sx, sy);
                                wsum += w;
                            }
                        }
                        out[(oy * TITLE_CW + ox) as usize] = ((acc / wsum.max(1e-3) * 1.12).min(1.0) * 255.0) as u8;
                    }
                }
                out
            })
            .collect()
    })
}

/// Tile title text: 20 px, strong, smooth. `align`: -1 left, 0 centre of `x`.
pub fn tx_title(c: &mut Canvas, s: &str, x: i32, y: i32, col: u32, align: i8) {
    MIN_FONT.fetch_min(TITLE_PX, Relaxed);
    let g = title_glyphs();
    let n = s.chars().count() as i32;
    let x0 = if align == 0 { x - n * TITLE_CW / 2 } else { x };
    for (i, ch) in s.chars().enumerate() {
        let code = ch as u32;
        let Some(cell) = (32..=126).contains(&code).then(|| &g[(code - 32) as usize]) else { continue };
        for gy in 0..TITLE_PX {
            for gx in 0..TITLE_CW {
                let a = cell[(gy * TITLE_CW + gx) as usize];
                if a > 0 {
                    c.put(x0 + i as i32 * TITLE_CW + gx, y + gy, col, a as f32 / 255.0);
                }
            }
        }
    }
}

/// A solid triangle pointing left (`dir` -1) or right (1), `h` px tall, centred on (cx, cy).
fn tri(c: &mut Canvas, cx: i32, cy: i32, h: i32, dir: i32, col: u32) {
    let half = h / 2;
    for i in 0..h {
        let span = ((half - (i - half).abs()).max(1)) * 2 * 2 / 3 + 1;
        let x = if dir < 0 { cx + half - span } else { cx - half };
        c.rect(x, cy - half + i, span, 1, col);
    }
}
/// A bold chevron (a > pointing right when `dir` is 1) for the matrix rows.
fn chevron(c: &mut Canvas, cx: i32, cy: i32, dir: i32, col: u32) {
    for i in 0..8 {
        let x = if dir > 0 { cx - 4 + i } else { cx + 1 - i };
        c.rect(x, cy - 8 + i, 3, 1, col);
        c.rect(x, cy + 7 - i, 3, 1, col);
    }
}

/// A tiny pixel glyph for a page tab.
fn icon(c: &mut Canvas, p: Page, x: i32, y: i32, col: u32) {
    match p {
        Page::Sound => {
            for (i, h) in [4, 8, 6, 9, 5].iter().enumerate() {
                c.rect(x + i as i32 * 2, y + 10 - h, 1, *h, col);
            }
        }
        Page::Tone => {
            for i in 0..10 {
                let v = if i < 4 { 2 } else { (i - 3) * 2 };
                c.rect(x + i, y + v.min(9), 1, 1, col);
            }
            c.rect(x, y + 10, 10, 1, col);
        }
        Page::Move => {
            for i in 0..10 {
                let yy = 5.0 - (i as f32 * 0.63).sin() * 4.0;
                c.rect(x + i, y + yy as i32, 1, 1, col);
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
        Page::Browse => {
            for i in 0..3 {
                c.rect(x, y + i * 4, 10, 2, col);
            }
        }
    }
}

fn clip(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// The caption of a tile: the control's label, with the matrix slots read "SOURCE 1".
fn label_of(i: usize) -> String {
    let d = &defs()[i];
    d.label.strip_prefix("M").and_then(|s| s.split_once(' ')).filter(|(a, _)| a.chars().all(|c| c.is_ascii_digit())).map(|(a, b)| format!("{b} {a}")).unwrap_or_else(|| d.label.to_string()).to_uppercase()
}

fn bar_of(c: &mut Canvas, kind: Kind, n: f32, x: i32, y: i32, w: i32, th: i32, bar: u32, track: u32) {
    match kind {
        Kind::Pick(l) => {
            let k = l.len() as i32;
            let cur = (n * (k - 1) as f32).round() as i32;
            let seg = ((w - (k - 1) * 2) / k).max(2);
            for s in 0..k {
                c.rect(x + s * (seg + 2), y, seg, th, if s == cur { bar } else { track });
            }
        }
        Kind::Bi | Kind::Semi(_) => {
            c.rect(x, y, w, th, track);
            let mid = x + w / 2;
            let px = x + (n * w as f32) as i32;
            c.rect(mid.min(px), y, (px - mid).abs().max(1), th, bar);
            c.rect(mid, y - 2, 2, th + 4, bar);
        }
        _ => {
            c.rect(x, y, w, th, track);
            c.rect(x, y, ((n * w as f32) as i32).max(2), th, bar);
        }
    }
}

fn title_ink(focus: bool) -> u32 {
    if focus {
        TITLE_INK_FOCUS
    } else {
        TITLE_INK
    }
}

fn tile_colours(focus: bool) -> (u32, u32, u32, u32, u32) {
    if focus {
        (WHITE, BLACK, 0x303030, BLACK, 0xA0A0A0)
    } else {
        (CELL, INK, DIM, INK, TRACK)
    }
}

/// One parameter tile: title (20 px strong, bright), value (24 px), a bar. Short tiles pack the three tighter.
fn draw_tile(c: &mut Canvas, cell: &Cell, n: f32, focus: bool) {
    let (r, i) = (cell.r, cell.p);
    let d = &defs()[i];
    let (bg, fg, dim, bar, track) = tile_colours(focus);
    chamfer_fill(c, r.x, r.y, r.w, r.h, 6, bg);
    if !focus {
        chamfer(c, r.x, r.y, r.w, r.h, 6, 0x2E2E2E);
    }
    let name = if cell.cap.is_empty() { label_of(i) } else { cell.cap.to_string() };
    let compact = r.h < 80;
    let (ly, vy, by, th) = if compact { (r.y + 3, r.y + 26, r.y + r.h - 8, 4) } else { (r.y + 10, r.y + r.h / 2 - 4, r.y + r.h - 20, 8) };
    let _ = dim;
    tx_title(c, &clip(&name, ((r.w - 20) / TITLE_CW).max(1) as usize), r.x + 10, ly, title_ink(focus), -1);
    tx(c, &clip(&show(i, n), ((r.w - 20) / 12).max(1) as usize), r.x + 10, vy, F_VALUE, fg);
    bar_of(c, d.kind, n, r.x + 10, by, r.w - 20, th, bar, track);
}

/// A tall fader tile (the macros): caption, value, a vertical track with a thumb.
fn draw_vfader(c: &mut Canvas, cell: &Cell, n: f32, focus: bool) {
    let (r, i) = (cell.r, cell.p);
    let (bg, fg, dim, bar, track) = tile_colours(focus);
    chamfer_fill(c, r.x, r.y, r.w, r.h, 6, bg);
    if !focus {
        chamfer(c, r.x, r.y, r.w, r.h, 6, 0x2E2E2E);
    }
    let name = if cell.cap.is_empty() { label_of(i) } else { cell.cap.to_string() };
    tx_title(c, &clip(&name, ((r.w - 8) / TITLE_CW) as usize), r.x + r.w / 2, r.y + 6, title_ink(focus), 0);
    txc(c, &show(i, n), r.x + r.w / 2, r.y + 34, F_VALUE, fg);
    let (tx0, ty, tw, th) = (r.x + r.w / 2 - 12, r.y + 68, 24, r.h - 68 - 14);
    c.rect(tx0, ty, tw, th, track);
    let fill = ((n * th as f32) as i32).max(2);
    c.rect(tx0, ty + th - fill, tw, fill, bar);
    c.rect(r.x + 8, ty + th - fill - 4, r.w - 16, 8, if focus { BLACK } else { WHITE });
    for k in 0..=4 {
        c.rect(r.x + 8, ty + k * (th - 1) / 4, 6, 1, dim);
        c.rect(r.x + r.w - 14, ty + k * (th - 1) / 4, 6, 1, dim);
    }
}

pub fn note_name(n: u8) -> String {
    format!("{}{}", NOTE_NAMES[(n % 12) as usize], n as i32 / 12 - 1)
}
pub fn pad_note(sh: &Shared, pad: usize) -> u8 {
    let scale = sh.pick(ix(P::Scale)).min(SCALE_STEPS.len() - 1);
    let steps = SCALE_STEPS[scale];
    let root = sh.pick(ix(P::Root)) as i32;
    let oct = sh.pick(ix(P::Octave)) as i32;
    // bottom-left is the lowest; rows climb, so each row is a run of the scale
    let d = crate::pad_order::rank(pad) as i32;
    let n = steps.len() as i32;
    (root + 12 * oct + 12 + steps[(d % n) as usize] + 12 * (d / n)).clamp(0, 127) as u8
}

// ------------------------------------------------------------------ the Ui

pub struct Frame<'a> {
    pub sh: &'a Shared,
    pub status: &'a str,
    pub secs: f32,
    pub bpm: f32,
    pub pads: [bool; 16],
    pub sr: f32,
    pub br: &'a Browse,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Tab(Page),
    Sub(usize),
    Cell(usize),
    Prev,
    Next,
    Name,
    Fav,
    Btn(Btn),
    Dock(DockPart),
    VizWindow,
    VizMode(usize),
    Back,
    Pad(usize),
    /// a category chip of the browser (0 = ALL, 1 = FAVOURITES, 2.. = the bank's categories)
    BChip(usize),
    /// a row of the browser's list (position in the filtered list)
    BRow(usize),
    BStar(usize),
    BBtn(BBtn),
    None,
}

/// What the screen asks the app to do (the app owns the preset bank and the notes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmd {
    /// previous (-1) or next (+1) preset in the chosen category
    Step(i32),
    /// load preset number `i` of the bank
    Load(usize),
    /// toggle the favourite star of preset `i`
    Fav(usize),
    /// toggle the favourite star of the preset on the panel
    FavCur,
    /// flip the AUDITION setting
    Audition,
    /// step the category selector
    CatStep(i32),
    CatSet(usize),
    Init,
    Random,
    /// open the shell's own preset sheet (user presets, save)
    Sheet,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Tgt {
    Cell(usize),
    Strip,
    List,
}
struct Drag {
    tgt: Tgt,
    sx: f32,
    sy: f32,
    start: f32,
    moved: bool,
    size: f32,
    vert: bool,
    tap_step: bool,
    tap: Hit,
    last: f32,
}

pub struct Ui {
    pub page: Page,
    pub back: Page,
    pub sub: usize,
    pub subs: [usize; 6],
    pub focus: usize,
    pub viz_mode: usize,
    pub layout: Layout,
    pub viz: Viz,
    drag: Option<Drag>,
    pub pad_touch: Option<usize>,
    pub preset_req: bool,
    pub cmds: Vec<Cmd>,
    /// FINE (true) or COARSE (false) steps for the dock buttons and strip
    pub fine: bool,
    /// the time of the last painted frame, for the double tap
    pub now: f32,
    last_tap: Option<(Tgt, f32)>,
    /// the mode the arp toggle goes back to
    pub prev_mode: usize,
    chain_saved: [[f32; 2]; 14],
    // the browser
    pub blist: Vec<usize>,
    pub bcur: Option<usize>,
    pub scroll: f32,
    pub scroll_to: Option<f32>,
    vel: f32,
    lcan: Canvas,
    hist: [[f32; 96]; 4],
    hist_n: u32,
    resp: Vec<f32>,
    resp_key: [f32; 5],
}

const DOUBLE_TAP: f32 = 0.5;

impl Ui {
    pub fn new() -> Ui {
        Ui {
            page: Page::Play,
            back: Page::Play,
            sub: 0,
            subs: [0; 6],
            focus: 0,
            viz_mode: 0,
            layout: build(Page::Play, 0),
            viz: Viz::new(),
            drag: None,
            pad_touch: None,
            preset_req: false,
            cmds: Vec::new(),
            fine: false,
            now: 0.0,
            last_tap: None,
            prev_mode: 0,
            chain_saved: [[0.0; 2]; 14],
            blist: Vec::new(),
            bcur: None,
            scroll: 0.0,
            scroll_to: None,
            vel: 0.0,
            lcan: Canvas::new(LIST.w as usize, LIST.h as usize),
            hist: [[0.0; 96]; 4],
            hist_n: 0,
            resp: vec![0.0; 72],
            resp_key: [-1.0; 5],
        }
    }

    pub fn is_overlay(&self) -> bool {
        matches!(self.page, Page::Viz | Page::Browse)
    }

    pub fn goto(&mut self, p: Page) {
        if matches!(p, Page::Viz | Page::Browse) && !self.is_overlay() {
            self.back = self.page;
        }
        self.page = p;
        self.sub = if p.index() < 6 && !matches!(p, Page::Browse) { self.subs[p.index()].min(p.subs().len().saturating_sub(1)) } else { 0 };
        self.layout = build(p, self.sub);
        self.focus = 0;
        self.drag = None;
        self.last_tap = None;
    }
    pub fn goto_sub(&mut self, p: Page, s: usize) {
        if p.index() < 6 && !matches!(p, Page::Browse) {
            self.subs[p.index()] = s.min(p.subs().len().saturating_sub(1));
        }
        self.goto(p);
    }
    /// Leaves the visualiser or the browser for the page it came from.
    pub fn close_overlay(&mut self) {
        let b = if matches!(self.back, Page::Viz | Page::Browse) { Page::Play } else { self.back };
        self.goto(b);
    }
    pub fn open_browser(&mut self) {
        if self.page != Page::Browse {
            self.goto(Page::Browse);
            self.show_current();
        }
    }
    /// K1 / the page keys: the next tab (the visualiser is not part of the walk).
    pub fn next_page(&mut self, d: i32) {
        let cur = if self.is_overlay() { self.back } else { self.page };
        let order = [Page::Play, Page::Sound, Page::Tone, Page::Move, Page::Space];
        let i = order.iter().position(|p| *p == cur).unwrap_or(0) as i32;
        self.goto(order[(i + d).rem_euclid(order.len() as i32) as usize]);
    }
    /// R1: the next card, walking the chips of a page and then on to the next page.
    pub fn next_card(&mut self, d: i32) {
        let all = cards();
        let cur = if self.is_overlay() { self.back } else { self.page };
        let at = all.iter().position(|(p, s)| *p == cur && *s == self.subs[cur.index()]).unwrap_or(0) as i32;
        let (p, s) = all[(at + d).rem_euclid(all.len() as i32) as usize];
        self.goto_sub(p, s);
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

    // ---------------------------------------------------------------- the browser's geometry

    pub fn max_scroll(&self) -> f32 {
        ((self.blist.len() as i32 * ROW_PITCH - GAP - LIST.h).max(0)) as f32
    }
    /// Scrolls so the preset on the panel sits in the middle of the list.
    pub fn show_current(&mut self) {
        let pos = self.bcur.and_then(|c| self.blist.iter().position(|i| *i == c));
        self.scroll = pos.map(|p| (p as i32 * ROW_PITCH - (LIST.h - ROW_H) / 2) as f32).unwrap_or(0.0).clamp(0.0, self.max_scroll());
        self.scroll_to = None;
        self.vel = 0.0;
    }
    pub fn page_scroll(&mut self, d: i32) {
        let t = self.scroll_to.unwrap_or(self.scroll) + d as f32 * (LIST.h - ROW_PITCH) as f32;
        self.scroll_to = Some(t.clamp(0.0, self.max_scroll()));
        self.vel = 0.0;
    }
    pub fn browser_chips() -> Vec<Rect> {
        let cw = (784 - 5 * GAP) / 6;
        (0..12).map(|k| Rect::new(8 + (k % 6) * (cw + GAP), 4 + (k / 6) * 56, cw, 48)).collect()
    }
    pub fn browser_buttons() -> Vec<(BBtn, Rect)> {
        // PAGE UP and PAGE DOWN share a row, so six rows of 52 px hold seven buttons
        let row = |k: i32| 116 + k * 60;
        vec![
            (BBtn::Back, Rect::new(636, row(0), 156, 52)),
            (BBtn::PgUp, Rect::new(636, row(1), 74, 52)),
            (BBtn::PgDn, Rect::new(718, row(1), 74, 52)),
            (BBtn::Random, Rect::new(636, row(2), 156, 52)),
            (BBtn::Init, Rect::new(636, row(3), 156, 52)),
            (BBtn::Sheet, Rect::new(636, row(4), 156, 52)),
            (BBtn::Audition, Rect::new(636, row(5), 156, 52)),
        ]
    }
    /// The visible part of row `k` of the list on the screen, and its star zone.
    fn row_rect(&self, k: usize) -> Option<(Rect, Rect)> {
        let y = LIST.y + k as i32 * ROW_PITCH - self.scroll.round() as i32;
        let (y0, y1) = (y.max(LIST.y), (y + ROW_H).min(LIST.y + LIST.h));
        if y1 <= y0 {
            return None;
        }
        Some((Rect::new(LIST.x, y0, LIST.w - 60, y1 - y0), Rect::new(LIST.x + LIST.w - 60, y0, 60, y1 - y0)))
    }

    // ---------------------------------------------------------------- hit zones: the single list the touch and the tests read

    pub fn zones(&self) -> Vec<(Hit, Rect)> {
        let mut z: Vec<(Hit, Rect)> = Vec::new();
        match self.page {
            Page::Viz => {
                z.push((Hit::Back, Rect::new(8, 8, 96, 52)));
                for m in 0..viz::MODES.len() {
                    z.push((Hit::VizMode(m), Rect::new(112 + m as i32 * 136, 8, 128, 52)));
                }
                z.push((Hit::VizWindow, VIZ_WIN));
            }
            Page::Browse => {
                for (k, r) in Self::browser_chips().into_iter().enumerate() {
                    z.push((Hit::BChip(k), r));
                }
                for (b, r) in Self::browser_buttons() {
                    z.push((Hit::BBtn(b), r));
                }
                for k in 0..self.blist.len() {
                    if let Some((r, s)) = self.row_rect(k) {
                        z.push((Hit::BRow(k), r));
                        z.push((Hit::BStar(k), s));
                    }
                }
            }
            _ => {
                for (k, p) in PAGES.iter().enumerate() {
                    z.push((Hit::Tab(*p), Rect::new(8 + k as i32 * 130, TAB_Y, 122, TAB_H)));
                }
                z.push((Hit::Prev, PREV));
                z.push((Hit::Name, NAME));
                z.push((Hit::Fav, STAR_R));
                z.push((Hit::Next, NEXT));
                let n = self.page.subs().len() as i32;
                if n > 0 {
                    let w = ((784 - (n - 1) * GAP) / n).min(176);
                    for i in 0..n {
                        z.push((Hit::Sub(i as usize), Rect::new(8 + i * (w + GAP), CHIP_Y, w, CHIP_H)));
                    }
                }
                if let Some(r) = self.layout.pads {
                    for pad in 0..16 {
                        z.push((Hit::Pad(pad), pad_rect(r, pad)));
                    }
                }
                for (i, cell) in self.layout.cells.iter().enumerate() {
                    z.push((Hit::Cell(i), cell.r));
                }
                for (b, r) in &self.layout.buttons {
                    z.push((Hit::Btn(*b), *r));
                }
                if let Some(d) = &self.layout.dock {
                    z.push((Hit::Dock(DockPart::Minus), d.minus));
                    z.push((Hit::Dock(DockPart::Strip), d.strip));
                    z.push((Hit::Dock(DockPart::Plus), d.plus));
                    z.push((Hit::Dock(DockPart::Fine), d.fine));
                }
                for (e, r) in &self.layout.extras {
                    if *e == Extra::Viz {
                        z.push((Hit::VizWindow, *r));
                    }
                }
            }
        }
        z
    }

    pub fn hit(&self, x: f32, y: f32) -> Hit {
        for (h, r) in self.zones() {
            if r.has(x, y) {
                return h;
            }
        }
        if self.page == Page::Viz {
            return Hit::VizMode(usize::MAX);
        }
        Hit::None
    }

    // ---------------------------------------------------------------- touch

    fn double_tap(&mut self, t: Tgt) -> bool {
        let dbl = matches!(self.last_tap, Some((lt, at)) if lt == t && self.now - at < DOUBLE_TAP && self.now >= at);
        self.last_tap = if dbl { None } else { Some((t, self.now)) };
        dbl
    }

    /// Sets the focused control from a position on the strip or a drag.
    fn set_pick(sh: &Shared, p: usize, k: usize) {
        sh.set(p, pick_norm(p, k.min(steps(p) - 1)));
    }

    pub fn down(&mut self, sh: &Shared, x: f32, y: f32) {
        let h = self.hit(x, y);
        match h {
            Hit::Tab(p) => self.goto(p),
            Hit::Sub(s) => self.goto_sub(self.page, s),
            Hit::Prev => self.cmds.push(Cmd::Step(-1)),
            Hit::Next => self.cmds.push(Cmd::Step(1)),
            Hit::Fav => self.cmds.push(Cmd::FavCur),
            Hit::Name => self.open_browser(),
            Hit::Cell(i) => {
                let was = self.focus == i;
                self.focus = i;
                let (p, cvert, quick, cw, chh) = {
                    let cell = &self.layout.cells[i];
                    (cell.p, cell.vert, cell.quick, cell.r.w, cell.r.h)
                };
                if self.double_tap(Tgt::Cell(i)) {
                    sh.set(p, defs()[p].def);
                    return;
                }
                let (size, vert) = if cvert { (chh as f32 - 100.0, true) } else { (cw as f32 * 1.3, false) };
                self.drag = Some(Drag { tgt: Tgt::Cell(i), sx: x, sy: y, start: sh.n(p), moved: false, size, vert, tap_step: is_pick(p) && (quick || was), tap: h, last: y });
            }
            Hit::Btn(Btn::Arp) => self.toggle_arp(sh),
            Hit::Btn(Btn::Cat) => self.cmds.push(Cmd::CatStep(1)),
            Hit::Btn(Btn::Chain(i)) => self.toggle_chain(sh, i),
            Hit::Dock(DockPart::Minus) => self.bump(sh, -1),
            Hit::Dock(DockPart::Plus) => self.bump(sh, 1),
            Hit::Dock(DockPart::Fine) => self.fine = !self.fine,
            Hit::Dock(DockPart::Strip) => {
                let Some(p) = self.focused_param() else { return };
                if self.double_tap(Tgt::Strip) {
                    sh.set(p, defs()[p].def);
                    return;
                }
                let strip = self.layout.dock.as_ref().map(|d| d.strip).unwrap_or(Rect::new(264, 400, 368, 72));
                if is_pick(p) {
                    let k = steps(p);
                    Self::set_pick(sh, p, (((x - strip.x as f32) / strip.w as f32) * k as f32).max(0.0) as usize);
                }
                self.drag = Some(Drag { tgt: Tgt::Strip, sx: x, sy: y, start: sh.n(p), moved: false, size: strip.w as f32, vert: false, tap_step: false, tap: h, last: y });
            }
            Hit::VizWindow => {
                if self.page == Page::Viz {
                    self.viz_mode = (self.viz_mode + 1) % viz::MODES.len();
                } else {
                    self.goto(Page::Viz);
                }
            }
            Hit::Back => self.close_overlay(),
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
            Hit::BChip(k) => self.cmds.push(Cmd::CatSet(k)),
            Hit::BRow(_) | Hit::BStar(_) => {
                self.vel = 0.0;
                self.scroll_to = None;
                self.drag = Some(Drag { tgt: Tgt::List, sx: x, sy: y, start: self.scroll, moved: false, size: 0.0, vert: true, tap_step: false, tap: h, last: y });
            }
            Hit::BBtn(b) => match b {
                BBtn::Back => self.close_overlay(),
                BBtn::PgUp => self.page_scroll(-1),
                BBtn::PgDn => self.page_scroll(1),
                BBtn::Random => self.cmds.push(Cmd::Random),
                BBtn::Init => self.cmds.push(Cmd::Init),
                BBtn::Sheet => self.cmds.push(Cmd::Sheet),
                BBtn::Audition => self.cmds.push(Cmd::Audition),
            },
            Hit::None => {}
        }
    }

    pub fn moved(&mut self, sh: &Shared, x: f32, y: f32) {
        let fine = self.fine;
        let Some(d) = self.drag.as_mut() else { return };
        let (dx, dy) = (x - d.sx, y - d.sy);
        if dx.abs() > 6.0 || dy.abs() > 6.0 {
            d.moved = true;
        }
        if !d.moved {
            return;
        }
        match d.tgt {
            Tgt::List => {
                let max = ((self.blist.len() as i32 * ROW_PITCH - GAP - LIST.h).max(0)) as f32;
                self.scroll = (d.start - dy).clamp(0.0, max);
                self.vel = d.last - y;
                d.last = y;
            }
            Tgt::Strip => {
                let Some(p) = self.layout.cells.get(self.focus).map(|c| c.p) else { return };
                if is_pick(p) {
                    let strip = self.layout.dock.as_ref().map(|d| d.strip).unwrap_or(Rect::new(264, 400, 368, 72));
                    Self::set_pick(sh, p, (((x - strip.x as f32) / strip.w as f32) * steps(p) as f32).max(0.0) as usize);
                } else {
                    let k = if fine { 0.2 } else { 1.0 };
                    sh.set(p, (d.start + dx / d.size * k).clamp(0.0, 1.0));
                }
            }
            Tgt::Cell(i) => {
                let Some(p) = self.layout.cells.get(i).map(|c| c.p) else { return };
                if is_pick(p) {
                    let k = steps(p) as i32;
                    let start = (d.start * (k - 1) as f32).round() as i32;
                    let to = (start + (dx / 40.0) as i32).clamp(0, k - 1);
                    sh.set(p, pick_norm(p, to as usize));
                } else {
                    let delta = if d.vert { -dy } else { dx };
                    let k = if fine { 0.25 } else { 1.0 };
                    sh.set(p, (d.start + delta / d.size * k).clamp(0.0, 1.0));
                }
            }
        }
    }

    pub fn up(&mut self, sh: &Shared) {
        if let Some(d) = self.drag.take() {
            match d.tgt {
                Tgt::List => {
                    if !d.moved {
                        match d.tap {
                            Hit::BRow(k) => {
                                if let Some(i) = self.blist.get(k) {
                                    self.cmds.push(Cmd::Load(*i));
                                }
                            }
                            Hit::BStar(k) => {
                                if let Some(i) = self.blist.get(k) {
                                    self.cmds.push(Cmd::Fav(*i));
                                }
                            }
                            _ => {}
                        }
                    }
                }
                Tgt::Cell(i) => {
                    // a tap on a choice steps it on (a tap that only selected a tile does not)
                    if !d.moved && d.tap_step {
                        if let Some(p) = self.layout.cells.get(i).map(|c| c.p) {
                            let k = steps(p);
                            sh.set(p, pick_norm(p, (value(p, sh.n(p)) as usize + 1) % k));
                        }
                    }
                }
                Tgt::Strip => {}
            }
        }
        if let Some(p) = self.pad_touch.take() {
            sh.note_off(pad_note(sh, p));
        }
    }

    /// The dock's - and +.
    pub fn bump(&mut self, sh: &Shared, dir: i32) {
        let Some(p) = self.focused_param() else { return };
        if is_pick(p) {
            let k = steps(p) as i32;
            Self::set_pick(sh, p, (sh.pick(p) as i32 + dir).clamp(0, k - 1) as usize);
        } else {
            let step = if self.fine { 0.01 } else { 0.05 };
            sh.set(p, (sh.n(p) + dir as f32 * step).clamp(0.0, 1.0));
        }
    }

    /// The ARP key: the arpeggiator mode on, and back to the mode it replaced.
    pub fn toggle_arp(&mut self, sh: &Shared) {
        let m = ix(P::Mode);
        let arp = 4usize;
        let cur = sh.pick(m);
        if cur == arp {
            Self::set_pick(sh, m, self.prev_mode);
        } else {
            self.prev_mode = cur;
            Self::set_pick(sh, m, arp);
        }
    }

    /// Moves the picture's clocks on by one frame: the visualiser and the histories of the modulation pictures.
    pub(super) fn advance(&mut self, f: &Frame) {
        let sh = f.sh;
        self.now = f.secs;
        self.viz.update(sh, 1.0 / 60.0, f.sr);
        if (f.secs * 60.0) as u32 % 2 == 0 {
            self.hist_n = self.hist_n.wrapping_add(1);
            for (k, m) in [1usize, 2, 3, 0].iter().enumerate() {
                self.hist[k].copy_within(1.., 0);
                self.hist[k][95] = sh.mods[*m].get();
            }
        }
    }

    /// Mutes block `i` of the signal chain, or brings back what it had.
    pub fn toggle_chain(&mut self, sh: &Shared, i: usize) {
        let ps = CHAIN[i].1;
        if ps.is_empty() {
            self.goto_sub(Page::Tone, 0);
            return;
        }
        if chain_active(sh, i) {
            for (k, p) in ps.iter().enumerate() {
                self.chain_saved[i][k.min(1)] = sh.n(ix(*p));
                sh.set(ix(*p), 0.0);
            }
        } else {
            for (k, p) in ps.iter().enumerate() {
                let v = self.chain_saved[i][k.min(1)];
                let d = defs()[ix(*p)].def;
                sh.set(ix(*p), if v > 0.01 { v } else if d > 0.01 { d } else if matches!(defs()[ix(*p)].kind, Kind::Pick(_)) { 1.0 } else { 0.7 });
            }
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
        self.advance(f);
        c.fill(BLACK);
        match self.page {
            Page::Viz => return self.paint_viz_page(c, f),
            Page::Browse => return self.paint_browser(c, f),
            _ => {}
        }
        self.paint_tabs(c);
        self.paint_bar(c, f);
        self.paint_chips(c);
        let layout = std::mem::take(&mut self.layout);
        for (i, cell) in layout.cells.iter().enumerate() {
            let p = cell.p;
            if cell.vert {
                draw_vfader(c, cell, sh.n(p), i == self.focus);
            } else {
                draw_tile(c, cell, sh.n(p), i == self.focus);
            }
        }
        for (e, r) in layout.extras.iter() {
            self.paint_extra(c, *e, *r, f);
        }
        for (b, r) in layout.buttons.iter() {
            self.paint_button(c, *b, *r, f);
        }
        if self.page == Page::Move && self.sub >= 5 {
            for r in 0..3 {
                let rs = mrow(r);
                let slot = (self.sub - 5) * 3 + r as usize;
                txc(c, &format!("{}", slot + 1), 28, rs[0].y + 20, F_VALUE, DIM);
                chevron(c, 296, rs[0].y + 32, 1, DIM);
                chevron(c, 548, rs[0].y + 32, 1, DIM);
            }
        }
        if let Some(r) = layout.pads {
            for pad in 0..16 {
                let pr = pad_rect(r, pad);
                let on = f.pads[pad] || self.pad_touch == Some(pad);
                let note = pad_note(sh, pad);
                if on {
                    chamfer_fill(c, pr.x, pr.y, pr.w, pr.h, 5, WHITE);
                } else {
                    chamfer_fill(c, pr.x, pr.y, pr.w, pr.h, 5, CELL);
                    chamfer(c, pr.x, pr.y, pr.w, pr.h, 5, LINE);
                }
                txc(c, &note_name(note), pr.x + pr.w / 2, pr.y + pr.h / 2 - 8, F_LABEL, if on { BLACK } else { INK });
                if note % 12 == sh.pick(ix(P::Root)) as u8 {
                    c.rect(pr.x + 8, pr.y + pr.h - 7, pr.w - 16, 2, if on { BLACK } else { DIM });
                }
            }
        }
        if layout.dock.is_some() {
            self.paint_dock(c, &layout, f);
        }
        if self.page == Page::Play && self.sub >= 4 {
            tx(c, "TAP A BLOCK TO MUTE IT OR BRING IT BACK", 8, 440, F_LABEL, DIM);
        }
        self.layout = layout;
    }

    fn paint_tabs(&mut self, c: &mut Canvas) {
        let cur = if self.is_overlay() { self.back } else { self.page };
        for (k, p) in PAGES.iter().enumerate() {
            let r = Rect::new(8 + k as i32 * 130, TAB_Y, 122, TAB_H);
            let on = *p == cur && !(*p == Page::Viz);
            if on {
                chamfer_fill(c, r.x, r.y, r.w, r.h, 8, WHITE);
            } else {
                chamfer(c, r.x, r.y, r.w, r.h, 8, LINE);
            }
            let w = p.name().len() as i32 * 8;
            let x0 = r.x + (r.w - (w + 12 + 10)) / 2;
            icon(c, *p, x0, r.y + 20, if on { BLACK } else { DIM });
            tx(c, p.name(), x0 + 22, r.y + 17, F_LABEL, if on { BLACK } else { INK });
        }
    }

    /// The preset bar: previous, the name, the star, next and the level meter. The same on every page.
    fn paint_bar(&mut self, c: &mut Canvas, f: &Frame) {
        let br = f.br;
        for (r, dir) in [(PREV, -1), (NEXT, 1)] {
            chamfer_fill(c, r.x, r.y, r.w, r.h, 8, CELL);
            chamfer(c, r.x, r.y, r.w, r.h, 8, LINE);
            tri(c, r.x + r.w / 2, r.y + r.h / 2, 24, dir, INK);
        }
        // the name plate: the preset in 32 px type, its category, a dot when the sound was changed since it loaded
        chamfer_fill(c, NAME.x, NAME.y, NAME.w, NAME.h, 8, CELL);
        chamfer(c, NAME.x, NAME.y, NAME.w, NAME.h, 8, WHITE);
        let name = br.name();
        tx(c, &clip(&name, 24), NAME.x + 30, NAME.y + 10, F_NAME, WHITE);
        if br.edited() {
            c.rect(NAME.x + 12, NAME.y + 22, 10, 10, WHITE);
        }
        txr(c, &br.category_of_current().to_uppercase(), NAME.x + NAME.w - 12, NAME.y + 18, F_LABEL, DIM);
        let fav = br.current_is_fav();
        chamfer_fill(c, STAR_R.x, STAR_R.y, STAR_R.w, STAR_R.h, 8, if fav { WHITE } else { CELL });
        chamfer(c, STAR_R.x, STAR_R.y, STAR_R.w, STAR_R.h, 8, LINE);
        draw_star(c, (STAR_R.x + STAR_R.w / 2) as f32, (STAR_R.y + STAR_R.h / 2) as f32, 18.0, fav, if fav { BLACK } else { 0xA0A0A0 }, if fav { WHITE } else { CELL });
        // the level meter, seven segments
        let db = 20.0 * f.sh.peak.get().max(1e-4).log10();
        let lit = (((db + 48.0) / 48.0).clamp(0.0, 1.0) * 7.0).round() as i32;
        for s in 0..7 {
            let y = METER.y + METER.h - 6 - s * 6;
            c.rect(METER.x + 6, y, 12, 4, if s < lit { if s >= 6 { WHITE } else { INK } } else { TRACK });
        }
        c.rect(0, 56, W, 1, FAINT);
    }

    fn paint_chips(&mut self, c: &mut Canvas) {
        let subs = self.page.subs();
        let n = subs.len() as i32;
        if n == 0 {
            return;
        }
        let w = ((784 - (n - 1) * GAP) / n).min(176);
        for (i, name) in subs.iter().enumerate() {
            let r = Rect::new(8 + i as i32 * (w + GAP), CHIP_Y, w, CHIP_H);
            let on = i == self.sub;
            if on {
                chamfer_fill(c, r.x, r.y, r.w, r.h, 7, WHITE);
            } else {
                chamfer(c, r.x, r.y, r.w, r.h, 7, LINE);
            }
            txc(c, name, r.x + r.w / 2, r.y + (r.h - 16) / 2, F_LABEL, if on { BLACK } else { INK });
        }
    }

    fn paint_button(&mut self, c: &mut Canvas, b: Btn, r: Rect, f: &Frame) {
        let sh = f.sh;
        match b {
            Btn::Arp => {
                let on = sh.pick(ix(P::Mode)) == 4;
                let (bg, fg, dim, _, _) = tile_colours(on);
                chamfer_fill(c, r.x, r.y, r.w, r.h, 6, bg);
                if !on {
                    chamfer(c, r.x, r.y, r.w, r.h, 6, 0x2E2E2E);
                }
                let _ = dim;
                tx_title(c, "ARPEGGIATOR", r.x + 10, r.y + 3, title_ink(on), -1);
                tx(c, if on { "ON" } else { "OFF" }, r.x + 10, r.y + 28, F_VALUE, fg);
            }
            Btn::Cat => {
                chamfer_fill(c, r.x, r.y, r.w, r.h, 6, CELL);
                chamfer(c, r.x, r.y, r.w, r.h, 6, 0x2E2E2E);
                tx_title(c, "CATEGORY", r.x + 10, r.y + 3, title_ink(false), -1);
                txr(c, &f.br.position(), r.x + r.w - 10, r.y + 5, F_LABEL, DIM);
                tx(c, &clip(&f.br.cat_label().to_uppercase(), 28), r.x + 10, r.y + 28, F_VALUE, INK);
            }
            Btn::Chain(i) => {
                let on = chain_active(sh, i);
                let (bg, fg, dim, _, _) = tile_colours(on);
                chamfer_fill(c, r.x, r.y, r.w, r.h, 8, bg);
                if !on {
                    chamfer(c, r.x, r.y, r.w, r.h, 8, LINE);
                }
                tx_title(c, CHAIN[i].0, r.x + 12, r.y + 10, title_ink(on), -1);
                let always = CHAIN[i].1.is_empty();
                tx(c, if always { "ALWAYS" } else if on { "ON" } else { "MUTED" }, r.x + 12, r.y + r.h - 40, F_VALUE, if on { fg } else { dim });
            }
        }
    }

    /// The focus dock: what is selected and the big controls for it.
    fn paint_dock(&mut self, c: &mut Canvas, layout: &Layout, f: &Frame) {
        let (Some(d), Some(p)) = (&layout.dock, layout.cells.get(self.focus).map(|c| c.p)) else { return };
        let sh = f.sh;
        let n = sh.n(p);
        let kind = defs()[p].kind;
        c.rect(0, 394, W, 1, FAINT);
        // info
        let lab = if f.status.is_empty() { label_of(p) } else { f.status.to_uppercase() };
        tx(c, &clip(&lab, 21), d.info.x + 4, d.info.y + 8, F_LABEL, if f.status.is_empty() { DIM } else { INK });
        tx(c, &clip(&show(p, n), 14), d.info.x + 4, d.info.y + 34, F_VALUE, WHITE);
        // - and +
        for (r, plus) in [(d.minus, false), (d.plus, true)] {
            chamfer_fill(c, r.x, r.y, r.w, r.h, 8, CELL);
            chamfer(c, r.x, r.y, r.w, r.h, 8, LINE);
            c.rect(r.x + 22, r.y + r.h / 2 - 3, 28, 6, WHITE);
            if plus {
                c.rect(r.x + r.w / 2 - 3, r.y + 22, 6, 28, WHITE);
            }
        }
        // FINE / COARSE
        chamfer_fill(c, d.fine.x, d.fine.y, d.fine.w, d.fine.h, 8, if self.fine { WHITE } else { CELL });
        chamfer(c, d.fine.x, d.fine.y, d.fine.w, d.fine.h, 8, LINE);
        txc(c, if self.fine { "FINE" } else { "COARSE" }, d.fine.x + d.fine.w / 2, d.fine.y + 28, F_LABEL, if self.fine { BLACK } else { INK });
        // the strip
        let s = d.strip;
        chamfer_fill(c, s.x, s.y, s.w, s.h, 8, CELL);
        chamfer(c, s.x, s.y, s.w, s.h, 8, WHITE);
        let (ix0, iw) = (s.x + 8, s.w - 16);
        match kind {
            Kind::Pick(l) => {
                let k = l.len() as i32;
                let cur = (n * (k - 1) as f32).round() as i32;
                let seg = ((iw - (k - 1) * 2) / k).max(2);
                for i in 0..k {
                    let r = Rect::new(ix0 + i * (seg + 2), s.y + 8, seg, s.h - 16);
                    if i == cur {
                        c.rect(r.x, r.y, r.w, r.h, WHITE);
                    } else {
                        c.rect(r.x, r.y, r.w, r.h, 0x1A1A1A);
                    }
                    if k <= 6 {
                        txc(c, l[i as usize], r.x + r.w / 2, r.y + (r.h - 16) / 2, F_LABEL, if i == cur { BLACK } else { INK });
                    }
                }
            }
            _ => {
                let (iy, ih) = (s.y + 8, s.h - 16);
                c.rect(ix0, iy, iw, ih, 0x1A1A1A);
                let px = ix0 + (n * iw as f32) as i32;
                if matches!(kind, Kind::Bi | Kind::Semi(_)) {
                    let mid = ix0 + iw / 2;
                    c.rect(mid.min(px), iy, (px - mid).abs().max(1), ih, 0x555555);
                    c.rect(mid, iy, 2, ih, 0x888888);
                } else {
                    c.rect(ix0, iy, (px - ix0).max(1), ih, 0x555555);
                }
                for k in 1..10 {
                    c.rect(ix0 + k * iw / 10, iy + ih - 8, 1, 8, 0x888888);
                }
                c.rect((px - 5).clamp(ix0, ix0 + iw - 10), iy, 10, ih, WHITE);
            }
        }
    }

    fn paint_viz_window(&mut self, c: &mut Canvas, r: Rect) {
        chamfer_fill(c, r.x, r.y, r.w, r.h, 9, 0x030303);
        let (ix, iy, iw, ih) = (r.x + 4, r.y + 4, r.w - 8, r.h - 8);
        self.viz.draw(c, ix, iy, iw, ih, self.viz_mode);
        scanlines(c, ix, iy, iw, ih, 0.78);
        chamfer(c, r.x, r.y, r.w, r.h, 9, 0x6A6A6A);
        corner_ticks(c, r, 0x777777);
        let label = format!("{}  TAP TO EXPAND", viz::MODES[self.viz_mode]);
        c.rect(r.x + 10, r.y + 8, label.chars().count() as i32 * 8 + 8, 20, 0x000000);
        tx(c, &label, r.x + 14, r.y + 10, F_LABEL, 0xD0D0D0);
    }

    fn paint_viz_page(&mut self, c: &mut Canvas, f: &Frame) {
        let sh = f.sh;
        chamfer_fill(c, 8, 8, 96, 52, 8, WHITE);
        tx(c, "< BACK", 18, 26, F_LABEL, BLACK);
        for (m, name) in viz::MODES.iter().enumerate() {
            let r = Rect::new(112 + m as i32 * 136, 8, 128, 52);
            if m == self.viz_mode {
                chamfer_fill(c, r.x, r.y, r.w, r.h, 8, WHITE);
            } else {
                chamfer(c, r.x, r.y, r.w, r.h, 8, LINE);
            }
            txc(c, name, r.x + r.w / 2, r.y + 18, F_LABEL, if m == self.viz_mode { BLACK } else { INK });
        }
        let win = VIZ_WIN;
        chamfer_fill(c, win.x, win.y, win.w, win.h, 14, 0x030303);
        self.viz.draw(c, win.x + 6, win.y + 6, win.w - 12, win.h - 12, self.viz_mode);
        scanlines(c, win.x + 6, win.y + 6, win.w - 12, win.h - 12, 0.8);
        chamfer(c, win.x, win.y, win.w, win.h, 14, 0x7A7A7A);
        corner_ticks(c, win, 0x888888);
        let db = 20.0 * sh.peak.get().max(1e-4).log10();
        let info = format!("{}  V{:02}  PEAK {:5.1}DB  GR {:4.1}DB", f.br.name(), sh.voices.load(std::sync::atomic::Ordering::Relaxed), db, -20.0 * sh.reduction.get().max(1e-3).log10());
        c.rect(win.x + 14, win.y + 10, info.chars().count() as i32 * 8 + 8, 22, 0x000000);
        tx(c, &info, win.x + 18, win.y + 13, F_LABEL, 0xD0D0D0);
    }

    /// The preset browser: category chips, a big scrolling list, page buttons, INIT, RANDOM.
    fn paint_browser(&mut self, c: &mut Canvas, f: &Frame) {
        let br = f.br;
        // momentum and the page buttons' glide
        let max = self.max_scroll();
        if self.drag.is_none() {
            if let Some(t) = self.scroll_to {
                self.scroll += (t - self.scroll) * 0.35;
                if (t - self.scroll).abs() < 0.6 {
                    self.scroll = t;
                    self.scroll_to = None;
                }
            } else if self.vel.abs() > 0.3 {
                self.scroll += self.vel;
                self.vel *= 0.93;
            } else {
                self.vel = 0.0;
            }
        }
        self.scroll = self.scroll.clamp(0.0, max);
        // chips
        let sel = br.cat;
        for (k, r) in Self::browser_chips().into_iter().enumerate() {
            let on = k == sel;
            if on {
                chamfer_fill(c, r.x, r.y, r.w, r.h, 7, WHITE);
            } else {
                chamfer(c, r.x, r.y, r.w, r.h, 7, LINE);
            }
            let col = if on { BLACK } else { INK };
            if k == 1 {
                draw_star(c, (r.x + 22) as f32, (r.y + r.h / 2) as f32, 11.0, on, col, if on { WHITE } else { BLACK });
                tx(c, "FAVS", r.x + 40, r.y + 16, F_LABEL, col);
            } else {
                txc(c, &br.chip_label(k).to_uppercase(), r.x + r.w / 2, r.y + 16, F_LABEL, col);
            }
        }
        // the list, drawn into its own canvas so a half-visible row is cut cleanly at the edges
        let mut lc = std::mem::replace(&mut self.lcan, Canvas::new(1, 1));
        lc.fill(BLACK);
        let first = (self.scroll as i32 / ROW_PITCH).max(0) as usize;
        for k in first..self.blist.len() {
            let y = k as i32 * ROW_PITCH - self.scroll.round() as i32;
            if y >= LIST.h {
                break;
            }
            let idx = self.blist[k];
            let cur = br.anchor() == Some(idx);
            let r = Rect::new(0, y, LIST.w, ROW_H);
            let (bg, fg, dim) = if cur { (WHITE, BLACK, 0x303030) } else { (CELL, INK, DIM) };
            chamfer_fill(&mut lc, r.x, r.y, r.w, r.h, 8, bg);
            if !cur {
                chamfer(&mut lc, r.x, r.y, r.w, r.h, 8, 0x2E2E2E);
            }
            tx(&mut lc, &clip(br.preset_name(idx), 24), 16, y + 6, F_VALUE, fg);
            let mut cat = br.preset_category(idx).to_uppercase();
            if cur && br.edited() {
                cat.push_str("  CHANGED");
            }
            tx(&mut lc, &cat, 16, y + 38, F_LABEL, dim);
            let (bright, level) = br.hint(idx);
            for (k2, (lab, v)) in [("BRT", bright), ("LVL", level)].iter().enumerate() {
                let yy = y + 12 + k2 as i32 * 22;
                tx(&mut lc, lab, 400, yy - 2, F_CAP, dim);
                lc.rect(436, yy + 2, 100, 6, if cur { 0xA0A0A0 } else { TRACK });
                lc.rect(436, yy + 2, ((v * 100.0) as i32).max(2), 6, fg);
            }
            let fav = br.is_fav(idx);
            draw_star(&mut lc, (LIST.w - 30) as f32, (y + ROW_H / 2) as f32, 15.0, fav, if fav { fg } else if cur { 0x6A6A6A } else { 0x8A8A8A }, bg);
        }
        if self.blist.is_empty() {
            txc(&mut lc, "NO PRESETS HERE YET", LIST.w / 2, LIST.h / 2 - 12, F_VALUE, DIM);
        }
        // blit the list
        for yy in 0..lc.h {
            for xx in 0..lc.w {
                let i = ((yy * lc.w + xx) * 4) as usize;
                let j = (((LIST.y + yy) * c.w + LIST.x + xx) * 4) as usize;
                c.px[j..j + 4].copy_from_slice(&lc.px[i..i + 4]);
            }
        }
        self.lcan = lc;
        // a thin scroll thumb
        if max > 0.0 {
            let th = (LIST.h as f32 * LIST.h as f32 / (LIST.h as f32 + max)).max(24.0);
            let ty = LIST.y as f32 + (LIST.h as f32 - th) * self.scroll / max;
            c.rect(LIST.x + LIST.w - 5, ty as i32, 3, th as i32, 0x6A6A6A);
        }
        // the buttons
        for (b, r) in Self::browser_buttons() {
            let (label, sub) = match b {
                BBtn::Back => ("< BACK", ""),
                BBtn::PgUp => ("PG UP", ""),
                BBtn::PgDn => ("PG DN", ""),
                BBtn::Random => ("RANDOM", ""),
                BBtn::Init => ("INIT", ""),
                BBtn::Sheet => ("USER/SAVE", ""),
                BBtn::Audition => (if f.br.audition() { "AUDITION ON" } else { "AUDITION OFF" }, ""),
            };
            let _ = sub;
            let strong = b == BBtn::Back || (b == BBtn::Audition && f.br.audition());
            chamfer_fill(c, r.x, r.y, r.w, r.h, 8, if strong { WHITE } else { CELL });
            chamfer(c, r.x, r.y, r.w, r.h, 8, LINE);
            txc(c, label, r.x + r.w / 2, r.y + 16, F_LABEL, if strong { BLACK } else { INK });
        }
        // the count
        let _ = f;
    }

    pub(super) fn paint_extra(&mut self, c: &mut Canvas, e: Extra, r: Rect, f: &Frame) {
        let sh = f.sh;
        match e {
            Extra::Viz => self.paint_viz_window(c, r),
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
            Extra::Limiter => draw_limiter(c, r, sh),
            Extra::UnisonFan(b) => draw_fan(c, r, sh, b == 1),
        }
    }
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

pub(super) fn shape(x: f32, drive: f32, fold: f32) -> f32 {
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
pub(super) fn filter_response(sh: &Shared, sr: f32) -> Vec<f32> {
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

fn draw_fan(c: &mut Canvas, r: Rect, sh: &Shared, b: bool) {
    plate(c, r);
    let n = sh.pick(ix(if b { P::BVoices } else { P::AVoices })) + 1;
    let det = value(ix(if b { P::BDetune } else { P::ADetune }), sh.n(ix(if b { P::BDetune } else { P::ADetune })));
    let spread = sh.n(ix(if b { P::BSpread } else { P::ASpread }));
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
