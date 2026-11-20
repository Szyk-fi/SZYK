//! Encore's screen: the timeline of the last eight bars with the KEEP bracket, the rail of four lane rings, the big
//! ring of the lane in the player's hands with the two hand arcs, the eight play pads, KEEP 1 / 2 / 4 / 8, the lane's
//! four words (MUTE, UNDO, CLEAR, HOLD), the MODE row and the settings sheet.
//!
//! The picture is 800 x 432 (the whole width, 1:1, above the shell's bottom bar). The look: a black background, warm
//! ink, flat dark tiles and hairlines; Barlow for labels and Barlow Condensed for the wordmark, the lane names, the
//! numerals and the mode name, in three sizes (14, 24, 46), capitals letter-spaced. Each lane has its colour on the
//! rail and on the timeline, and only the lane in the player's hands lights the rest of the screen with it; with no
//! lane held the screen is ink alone. No gradients, shadows or blur: the one glow is three flat translucent discs.
//! Every touch target is 48 px each way or more.

use super::draw::{arc, chevron, clip, halo, steps, text, width, Face};
use super::model::*;
use super::modes::MODE_NAMES;
use super::shared::{History, HCTL, HN};
use crate::apps::pedalboard::canvas::{mix, Canvas};
pub use crate::apps::vantage::ui::{RowText, ROWS_PER_PAGE};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, TAU};

pub const W: i32 = 800;
pub const H: i32 = 432;
pub const BG: u32 = 0x000000;
pub const INK: u32 = 0xEDE8DF;
pub const DIM: u32 = 0x8A857C;
/// A word that cannot be used now.
pub const OFF: u32 = 0x5A564F;
pub const TILE: u32 = 0x131313;
pub const LINE: u32 = 0x1E1E1E;
pub const LINE2: u32 = 0x2A2A2A;
pub const TICK: u32 = 0x4A4740;
/// The notes on the pads: a step under full ink.
pub const SOFT: u32 = 0xCFCAC0;
pub const LANE_RGB: [u32; LANES] = [0xE8705F, 0x4FB6D9, 0xA58BE8, 0xE9B44C];

/// Where a timeline is drawn, and where its lanes' dashes sit in it (`first`: the first lane's row from the top,
/// `row`: the step from lane to lane). The KEEP words have the rows above `first` to themselves.
#[derive(Clone, Copy)]
pub struct Strip {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub first: i32,
    pub row: i32,
}
pub const STRIP: Strip = Strip { x: 24, y: 56, w: 752, h: 40, first: 15, row: 5 };
// the rail
pub const RING_X: i32 = 58;
pub const RING_Y0: i32 = 150;
pub const RING_STEP: i32 = 74;
pub const RING_R: f32 = 25.0;
// the big ring and the hand arcs round it
pub const BIG_X: f32 = 292.0;
pub const BIG_Y: f32 = 268.0;
pub const BIG_R: f32 = 110.0;
pub const HAND_R: f32 = 146.0;
/// The two hands' touch zones: a column over each arc.
pub const HAND_X: [i32; HANDS] = [122, 398];
pub const HAND_Y: i32 = 150;
pub const HAND_W: i32 = 64;
pub const HAND_H: i32 = 236;
// the panel
pub const PX0: i32 = 480;
pub const PSTEP: i32 = 76;
pub const PAD_W: i32 = 68;
pub const PAD_H: i32 = 58;
pub const PAD_Y: [i32; 2] = [104, 170];
/// KEEP and the four words share one step: four segments across the panel.
pub const SEG: i32 = 74;
pub const KEEP_Y: i32 = 260;
pub const KEEP_H: i32 = 50;
pub const ACT_Y: i32 = 319;
pub const ACT_H: i32 = 49;
pub const MODE_Y: i32 = 372;
pub const MODE_H: i32 = 56;
// the top bar
pub const PLAY: (i32, i32, i32, i32) = (662, 0, 56, 48);
pub const MENU: (i32, i32, i32, i32) = (722, 0, 78, 48);
// the settings sheet
const COL_X: [i32; 2] = [24, 424];
const COL_W: i32 = 352;
const ROW_Y0: i32 = 56;
pub const ROW_H: i32 = 48;
pub const SHEET_Y: i32 = 376;
pub const SHEET_H: i32 = 52;
pub const SHEET_PAGE: i32 = 24;
pub const SHEET_PRESETS: i32 = 174;
pub const SHEET_LANE: i32 = 324;
pub const SHEET_CLOSE: i32 = 626;
pub const SHEET_W: i32 = 150;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HitId {
    Play,
    Menu,
    Ring(usize),
    Big,
    Hand(usize),
    /// A play pad, 0 (lowest) to 7.
    Pad(usize),
    Keep(usize),
    Mute,
    Undo,
    Clear,
    Hold,
    /// The MODE row: the next play mode of the current lane.
    Mode,
    /// The play mode's own surface (every mode but PADS).
    Surface,
    // the settings sheet
    Row(usize),
    Page,
    SheetPresets,
    LaneNext,
    Close,
}

#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub id: HitId,
}
impl Hit {
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
}

/// Where play pad `k` (0 lowest .. 7) is drawn: the low four in the lower row, as on the pad grid.
pub fn pad_cell(k: usize) -> (i32, i32) {
    (PX0 + (k % 4) as i32 * PSTEP, PAD_Y[if k < 4 { 1 } else { 0 }])
}

/// The rectangle of sheet row `i` on its page (0..12), column-major: six down the left, six down the right.
pub fn row_rect(i: usize) -> (i32, i32, i32, i32) {
    let (col, r) = (i / 6, i % 6);
    (COL_X[col.min(1)], ROW_Y0 + r as i32 * ROW_H, COL_W, ROW_H)
}

/// The value a touch at height `y` on a hand arc gives: 0 at the arc's lower end, 1 at its upper end.
pub fn hand_value(y: f32) -> f32 {
    let s = ((BIG_Y - y) / HAND_R).clamp(-1.0, 1.0);
    (s.asin() / FRAC_PI_2 + 0.5).clamp(0.0, 1.0)
}

/// The touch targets on screen. `menu`: the settings sheet is open (`rows`: how many rows this page has).
pub fn hits(menu: bool, rows: usize, pads_mode: bool) -> Vec<Hit> {
    let mut v = Vec::new();
    let h = |x: i32, y: i32, w: i32, hh: i32, id: HitId| Hit { x: x as f32, y: y as f32, w: w as f32, h: hh as f32, id };
    if menu {
        for i in 0..rows.min(ROWS_PER_PAGE) {
            let (x, y, w, hh) = row_rect(i);
            v.push(h(x, y, w, hh, HitId::Row(i)));
        }
        v.push(h(SHEET_PAGE, SHEET_Y, SHEET_W, SHEET_H, HitId::Page));
        v.push(h(SHEET_PRESETS, SHEET_Y, SHEET_W, SHEET_H, HitId::SheetPresets));
        v.push(h(SHEET_LANE, SHEET_Y, SHEET_W, SHEET_H, HitId::LaneNext));
        v.push(h(SHEET_CLOSE, SHEET_Y, SHEET_W, SHEET_H, HitId::Close));
        return v;
    }
    v.push(h(PLAY.0, PLAY.1, PLAY.2, PLAY.3, HitId::Play));
    v.push(h(MENU.0, MENU.1, MENU.2, MENU.3, HitId::Menu));
    for i in 0..LANES {
        v.push(h(RING_X - 42, RING_Y0 + i as i32 * RING_STEP - RING_STEP / 2, 84, RING_STEP, HitId::Ring(i)));
    }
    if pads_mode {
        for i in 0..HANDS {
            v.push(h(HAND_X[i], HAND_Y, HAND_W, HAND_H, HitId::Hand(i)));
        }
        v.push(h(HAND_X[0] + HAND_W, HAND_Y, HAND_X[1] - HAND_X[0] - HAND_W, HAND_H, HitId::Big));
    } else {
        use crate::apps::encore::modes::{AH, AW, AX, AY};
        v.push(h(AX, AY, AW, AH, HitId::Surface));
    }
    v.push(h(PX0, MODE_Y, 4 * SEG, MODE_H, HitId::Mode));
    for k in 0..8 {
        let (x, y) = pad_cell(k);
        v.push(h(x, y, PAD_W, PAD_H, HitId::Pad(k)));
    }
    for k in 0..4 {
        v.push(h(PX0 + k as i32 * SEG, KEEP_Y, SEG, KEEP_H, HitId::Keep(k)));
    }
    for (k, id) in [HitId::Mute, HitId::Undo, HitId::Clear, HitId::Hold].into_iter().enumerate() {
        v.push(h(PX0 + k as i32 * SEG, ACT_Y, SEG, ACT_H, id));
    }
    v
}

/// What the screen shows of one lane.
pub struct LaneView {
    pub name: String,
    pub lp: Loop,
    /// 0..1 round the loop, or negative when it is not playing.
    pub pos: f32,
    pub level: f32,
    pub muted: bool,
    pub hits: bool,
    /// What the lane plays ("OWN KIT", or an instrument's name).
    pub plays: String,
    pub targets: [&'static str; HANDS],
    /// The two controls as applied now (negative: at rest).
    pub ctl: [f32; HANDS],
}

pub struct View<'a> {
    pub lanes: [LaneView; LANES],
    pub current: usize,
    /// A lane is in the player's hands (a held lane pad, or the touch latch).
    pub in_hands: bool,
    pub latched: bool,
    pub bpm: f32,
    pub key: String,
    pub running: bool,
    /// The KEEP length the bracket shows, in bars.
    pub bracket: u8,
    pub waiting: bool,
    /// 1 right after a keep, falling to 0.
    pub flash: f32,
    pub now: i64,
    pub hist: &'a History,
    pub status: String,
    pub undo: u32,
    pub pad_names: [String; 8],
    pub pad_down: [bool; 8],
    pub limit: f32,
    pub duck: f32,
    pub armed: bool,
    /// The current lane's play mode.
    pub mode: &'static str,
    pub pads_mode: bool,
}

impl View<'_> {
    /// The colour that lights the screen: the held lane's, or ink when no lane is in the player's hands.
    pub fn light(&self) -> u32 {
        if self.in_hands {
            LANE_RGB[self.current]
        } else {
            INK
        }
    }
}

fn strip_x(g: &Strip, now: i64, tick: i64) -> f32 {
    (g.x + g.w) as f32 - (now - tick) as f32 * g.w as f32 / (MAX_BARS as i64 * BAR_TICKS) as f32
}

pub fn bars_words(n: u8) -> String {
    format!("{} BAR{}", n, if n == 1 { "" } else { "S" })
}

/// The last eight bars on one hairline rule with a tick at every bar: what was played as fine dashes, a row and a
/// colour per lane; the hands as fainter marks behind them; and the KEEP bracket, a pair of ink brackets over a
/// faint ink fill with its words inside at the top left (beside it when it is too narrow for them).
pub fn paint_strip(c: &mut Canvas, v: &View, g: &Strip) {
    let (sx, sy, sw, sh) = (g.x, g.y, g.w, g.h);
    // the bracket: the bars a KEEP takes now
    let phase = v.now.rem_euclid(BAR_TICKS);
    let end = if v.waiting || phase >= BAR_TICKS - TPB { v.now - phase + BAR_TICKS } else { v.now - phase };
    let x0 = strip_x(g, v.now, end - v.bracket as i64 * BAR_TICKS).max(sx as f32) as i32;
    let x1 = strip_x(g, v.now, end).min((sx + sw) as f32) as i32;
    c.rect_a(x0, sy, x1 - x0, sh, INK, 0.07 + 0.25 * v.flash);
    // bar and beat ticks on the rule, short enough to stay under the dashes
    let tick = sh / 8 + 1;
    let mut bar = (v.now - MAX_BARS as i64 * BAR_TICKS).div_euclid(BAR_TICKS);
    while bar * BAR_TICKS <= v.now {
        let x = strip_x(g, v.now, bar * BAR_TICKS);
        if x >= sx as f32 {
            c.rect(x as i32, sy + sh - tick, 1, tick, TICK);
        }
        for beat in 1..4 {
            let bx = strip_x(g, v.now, bar * BAR_TICKS + beat * TPB);
            if bx < (sx + sw) as f32 && bx >= sx as f32 {
                c.rect(bx as i32, sy + sh - 3, 1, 3, LINE2);
            }
        }
        bar += 1;
    }
    c.rect(sx, sy + sh, sw, 1, LINE2);
    // the hands
    let (top, span) = ((sy + g.first) as f32, (LANES as i32 * g.row - 2) as f32);
    let now_idx = v.now.div_euclid(CTL_TICKS);
    for k in 0..(HCTL as i64).min(MAX_BARS as i64 * CTL_PER_BAR as i64) {
        let idx = now_idx - k;
        let (lane, vals) = v.hist.ctl_at(idx);
        if lane as usize >= LANES {
            continue;
        }
        let x = strip_x(g, v.now, idx * CTL_TICKS);
        if x < sx as f32 + 1.0 {
            continue;
        }
        for h in 0..HANDS {
            if vals[h] != CTL_NONE {
                let y = top + span * (1.0 - vals[h] as f32 / 254.0);
                c.put(x as i32, y as i32, mix(LANE_RGB[lane as usize], INK, if h == 0 { 0.0 } else { 0.5 }), 0.45);
            }
        }
    }
    // the notes
    for slot in 0..HN {
        let Some(n) = v.hist.get(slot) else { continue };
        let off = n.on + n.len.unwrap_or(v.now - n.on);
        let (n0, n1) = (strip_x(g, v.now, n.on), strip_x(g, v.now, off).min((sx + sw) as f32));
        if n1 < sx as f32 + 1.0 || n.lane as usize >= LANES {
            continue;
        }
        let n0 = n0.max(sx as f32);
        let y = sy + g.first + n.lane as i32 * g.row;
        let a = (0.6 + 0.4 * n.vel as f32 / 127.0) * if (n0 as i32) >= x0 && (n0 as i32) < x1 { 1.0 } else { 0.5 };
        c.rect_a(n0 as i32, y, ((n1 - n0) as i32 - 1).max(3), 3, LANE_RGB[n.lane as usize], a);
    }
    // the bracket pair (dimmer while a KEEP waits for the bar line)
    let a = if v.waiting { 0.55 } else { 1.0 };
    for (x, d) in [(x0, 1), (x1 - 1, -1)] {
        c.rect_a(x, sy, 1, sh + 1, INK, a);
        c.rect_a(x + d, sy, 1, sh + 1, INK, a * 0.5);
        let sx0 = if d > 0 { x } else { x - 7 };
        for (yy, dy) in [(sy, 1), (sy + sh, -1)] {
            c.rect_a(sx0, yy, 8, 1, INK, a);
            c.rect_a(sx0, yy + dy, 8, 1, INK, a * 0.5);
        }
    }
    let bars = bars_words(v.bracket);
    let keep = format!("KEEP {bars}");
    let long = if v.waiting { format!("{keep}  \u{b7}  WAITING") } else { keep.clone() };
    let short = if v.waiting { "WAITING".to_string() } else { bars.clone() };
    let room = x1 - x0 - 22;
    let (face, track) = (Face::M14, 2.0);
    let inside = [&long, &keep, &short].into_iter().find(|s| width(s, face, track) <= room).cloned();
    if let Some(words) = inside {
        text(c, &words, x0 + 12, sy + 12, face, INK, -1, track);
    } else {
        // too narrow for any words: they go beside it, on the rows the dashes leave free
        let words = if x0 - 8 - width(&long, face, track) >= sx { long } else { short };
        text(c, &words, x0 - 8, sy + 12, face, INK, 1, track);
    }
}

/// Which of `n` steps round the loop have a note starting in them, as opacities (0: none).
fn pattern(lp: &Loop, n: usize, k: f32) -> Vec<f32> {
    let mut lit = vec![0.0f32; n];
    if !lp.is_empty() {
        let ticks = lp.ticks() as f32;
        for note in lp.notes() {
            let i = ((note.at as f32 / ticks * n as f32) as usize).min(n - 1);
            lit[i] = lit[i].max((0.55 + 0.45 * note.vel as f32 / 127.0) * k);
        }
    }
    lit
}

/// The white playhead: a short line across the ring at `pos` (0..1 round it).
fn playhead(c: &mut Canvas, cx: f32, cy: f32, r: f32, reach: f32, pos: f32) {
    let a = pos * TAU;
    let (s, co) = (a.sin(), a.cos());
    c.line(cx + (r - reach) * s, cy - (r - reach) * co, cx + (r + reach) * s, cy - (r + reach) * co, 2.0, INK);
}

/// What an outer circle says about a small ring: nothing, the current lane, or the lane in the player's hands.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    None,
    Current,
    Held,
}

/// One lane on the rail: a small ring of sixteen steps in the lane's colour with its name inside. The held lane
/// has a white circle round it, the current one a grey one, and a muted lane is dimmed.
pub fn paint_ring(c: &mut Canvas, cx: f32, cy: f32, rgb: u32, lv: &LaneView, mark: Mark) {
    match mark {
        Mark::Held => c.ring(cx, cy, RING_R + 8.0, 1.5, INK),
        Mark::Current => c.ring(cx, cy, RING_R + 8.0, 1.5, TICK),
        Mark::None => {}
    }
    steps(c, cx, cy, RING_R, 4.0, &pattern(&lv.lp, 16, if lv.muted { 0.45 } else { 1.0 }), rgb, 2.0);
    if lv.pos >= 0.0 && mark != Mark::Held && !lv.lp.is_empty() {
        playhead(c, cx, cy, RING_R, 5.6, lv.pos);
    }
    let name: String = lv.name.chars().take(5).collect::<String>().to_uppercase();
    text(c, &name, cx as i32, cy as i32 + 5, Face::C14, if lv.muted { DIM } else { INK }, 0, 1.5);
}

/// A flat tile.
pub fn tile(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, r: f32, rgb: u32) {
    c.rrect_a(x, y, w, h, r, rgb, 1.0);
}

/// A word in a row of plain words: lit with a 2 px underline when it is on, grey when it cannot be used.
pub fn word(c: &mut Canvas, s: &str, cx: i32, y: i32, on: bool, usable: bool, light: u32) {
    let col = if !usable {
        OFF
    } else if on {
        light
    } else {
        INK
    };
    text(c, s, cx, y, Face::M14, col, 0, 2.0);
    if on {
        c.rect(cx - 15, y + 9, 30, 2, light);
    }
}

pub fn paint_main(c: &mut Canvas, v: &View) {
    // the top bar: the wordmark, then the tempo and key (or what just happened), the transport and MENU
    let x = 24 + text(c, "ENCORE", 24, 31, Face::C24, INK, -1, 7.0) + 22;
    if !v.status.is_empty() {
        text(c, &clip(&v.status.to_uppercase(), Face::M14, 1.5, 640 - x), x, 30, Face::M14, INK, -1, 1.5);
    } else {
        text(c, &format!("{:.0} BPM  \u{b7}  {}", v.bpm, v.key.to_uppercase()), x, 30, Face::R14, DIM, -1, 1.5);
        let mut fx = 640;
        for (words, on) in [("DISARMED", !v.armed), ("LIMIT", v.limit < 0.98), ("DUCK", v.duck > 0.05)] {
            if on {
                fx -= text(c, words, fx, 30, Face::R14, DIM, 1, 2.0) + 18;
            }
        }
    }
    c.ring(690.0, 24.0, 17.0, 1.5, INK);
    if v.running {
        c.rect(684, 18, 12, 12, INK);
    } else {
        for dy in -7i32..=7 {
            c.rect(686, 24 + dy, 12 - dy.abs() * 12 / 7, 1, INK);
        }
    }
    text(c, "MENU", 776, 29, Face::M14, INK, 1, 2.5);
    paint_strip(c, v, &STRIP);
    // the rail
    for i in 0..LANES {
        let mark = match (i == v.current, v.in_hands) {
            (true, true) => Mark::Held,
            (true, false) => Mark::Current,
            _ => Mark::None,
        };
        paint_ring(c, RING_X as f32, (RING_Y0 + i as i32 * RING_STEP) as f32, LANE_RGB[i], &v.lanes[i], mark);
    }
    if v.pads_mode {
        paint_centre(c, v);
    }
    paint_panel(c, v);
}

/// PADS mode's centre: the big ring of the current lane, its name inside, and the two hand arcs outside it. In the
/// player's hands it is in the lane's colour over the glow; otherwise it is ink, and calm.
pub fn paint_centre(c: &mut Canvas, v: &View) {
    let cur = &v.lanes[v.current];
    let light = v.light();
    let (cx, cy) = (BIG_X, BIG_Y);
    if v.in_hands {
        halo(c, cx, cy, &[(150.0, 0.035), (128.0, 0.04), (104.0, 0.045)], 96.0, light);
    }
    let n = if cur.lp.is_empty() { 32 } else { (cur.lp.bars as usize * 16).clamp(16, 64) };
    let k = if cur.muted {
        0.45
    } else if v.in_hands {
        1.0
    } else {
        0.8
    };
    steps(c, cx, cy, BIG_R, 10.0, &pattern(&cur.lp, n, k), light, if n > 32 { 2.0 } else { 3.0 });
    if cur.pos >= 0.0 && !cur.lp.is_empty() {
        playhead(c, cx, cy, BIG_R, 14.0, cur.pos);
    }
    // the hands: each arc fills from its lower end, with a white dot at the value
    for h in 0..HANDS {
        let (lo, hi) = if h == 0 { (5.0 * FRAC_PI_4, 7.0 * FRAC_PI_4) } else { (FRAC_PI_4, 3.0 * FRAC_PI_4) };
        arc(c, cx, cy, HAND_R, 3.0, lo, hi, if cur.lp.has_ctl(h) { TICK } else { 0x2C2C2C }, 1.0);
        let words = cur.targets[h];
        let (tx, align) = if h == 0 { (150, -1) } else { (434, 1) };
        if cur.ctl[h] >= 0.0 {
            let val = cur.ctl[h].clamp(0.0, 1.0);
            let at = if h == 0 { lo + (hi - lo) * val } else { hi - (hi - lo) * val };
            if h == 0 {
                arc(c, cx, cy, HAND_R, 3.0, lo, at, light, 1.0);
            } else {
                arc(c, cx, cy, HAND_R, 3.0, at, hi, light, 1.0);
            }
            c.circle(cx + HAND_R * at.sin(), cy - HAND_R * at.cos(), 6.0, INK);
            let num = format!("{:.0}", val * 100.0);
            if h == 0 {
                let w = text(c, words, tx, 424, Face::R14, DIM, -1, 2.0);
                text(c, &num, tx + w + 7, 424, Face::M14, INK, -1, 2.0);
            } else {
                let w = text(c, &num, tx, 424, Face::M14, INK, 1, 2.0);
                text(c, words, tx - w - 7, 424, Face::R14, DIM, 1, 2.0);
            }
        } else {
            text(c, words, tx, 424, Face::R14, DIM, align, 2.0);
        }
    }
    // inside the ring
    let line = if cur.muted {
        "MUTED"
    } else if v.latched {
        "HELD BY TOUCH"
    } else if v.in_hands {
        "IN YOUR HANDS"
    } else {
        ""
    };
    text(c, line, cx as i32, cy as i32 - 46, Face::M14, if cur.muted { DIM } else { light }, 0, 3.0);
    let name = cur.name.to_uppercase();
    let ink = if cur.muted { DIM } else { INK };
    if width(&name, Face::C46, 6.0) <= 176 {
        text(c, &name, cx as i32, cy as i32 + 8, Face::C46, ink, 0, 6.0);
    } else {
        text(c, &clip(&name, Face::C24, 4.0, 176), cx as i32, cy as i32 + 2, Face::C24, ink, 0, 4.0);
    }
    let line2 = if cur.lp.is_empty() { "EMPTY".to_string() } else { format!("{}  \u{b7}  {} NOTE{}", bars_words(cur.lp.bars), cur.lp.n, if cur.lp.n == 1 { "" } else { "S" }) };
    text(c, &line2, cx as i32, cy as i32 + 34, Face::R14, DIM, 0, 1.5);
}

/// The right-hand panel: the play pads, KEEP, the lane's four words and the MODE row.
fn paint_panel(c: &mut Canvas, v: &View) {
    let cur = &v.lanes[v.current];
    let light = v.light();
    // the play pads: flat tiles, the note at the bottom left, a dot on the root notes, filled when pressed
    let letters = |s: &str| s.trim_end_matches(|ch: char| ch.is_ascii_digit() || ch == '-').to_string();
    for k in 0..8 {
        let (x, y) = pad_cell(k);
        let on = v.pad_down[k];
        tile(c, x, y, PAD_W, PAD_H, 10.0, if on { light } else { TILE });
        text(c, &clip(&v.pad_names[k].to_uppercase(), Face::S14, 0.5, PAD_W - 18), x + 11, y + 46, Face::S14, if on { 0x000000 } else { SOFT }, -1, 0.5);
        if !cur.hits && letters(&v.pad_names[k]) == letters(&v.pad_names[0]) {
            c.circle(x as f32 + PAD_W as f32 - 13.0, y as f32 + 13.0, 3.0, if on { 0x000000 } else { light });
        }
    }
    // KEEP: one segmented control
    text(c, "KEEP", PX0, 251, Face::R14, DIM, -1, 2.5);
    text(c, "BARS", PX0 + 4 * SEG, 251, Face::R14, DIM, 1, 2.5);
    tile(c, PX0, KEEP_Y, 4 * SEG, KEEP_H, 12.0, TILE);
    for k in 0..4 {
        let x = PX0 + k as i32 * SEG;
        let on = v.bracket == KEEP_BARS[k];
        if on {
            tile(c, x + 3, KEEP_Y + 3, SEG - 6, KEEP_H - 6, 9.0, INK);
        }
        text(c, &KEEP_BARS[k].to_string(), x + SEG / 2, KEEP_Y + 33, Face::C24, if on { 0x000000 } else { INK }, 0, 0.0);
    }
    // the lane's four words between two hairlines
    c.rect(PX0, ACT_Y - 1, 4 * SEG, 1, LINE);
    c.rect(PX0, ACT_Y + ACT_H, 4 * SEG, 1, LINE);
    let acts: [(&str, bool, bool); 4] = [("MUTE", cur.muted, true), ("UNDO", false, v.undo > 0), ("CLEAR", false, true), ("HOLD", v.latched, true)];
    for (k, (name, on, usable)) in acts.iter().enumerate() {
        let x = PX0 + k as i32 * SEG;
        word(c, name, x + SEG / 2, ACT_Y + 28, *on, *usable, light);
        if k > 0 {
            c.rect(x, ACT_Y + 11, 1, 24, LINE2);
        }
    }
    // MODE: the caption, the name between two chevrons, a dot for every mode
    text(c, "MODE", PX0, 403, Face::R14, DIM, -1, 2.5);
    text(c, v.mode, 640, 406, Face::C24, INK, 0, 4.0);
    chevron(c, 578.0, 398.0, -1.0, INK);
    chevron(c, 702.0, 398.0, 1.0, INK);
    let at = MODE_NAMES.iter().position(|m| *m == v.mode).unwrap_or(0);
    for i in 0..MODE_NAMES.len() {
        let x = (PX0 + 4 * SEG - 3) as f32 - (MODE_NAMES.len() - 1 - i) as f32 * 11.0;
        c.circle(x, 398.0, if i == at { 3.5 } else { 2.5 }, if i == at { light } else { TICK });
    }
}

/// The settings sheet: twelve rows a page in two columns, each a caption, its value and a hairline that fills with
/// the value; the row in focus is lit in the colour of the lane the sheet edits. Four plain words along the bottom.
pub fn paint_menu(c: &mut Canvas, lane: usize, lane_name: &str, rows: &[RowText], focus: usize, page: usize, pages: usize, status: &str) {
    c.fill(BG);
    let rgb = LANE_RGB[lane.min(LANES - 1)];
    let x = 24 + text(c, "SETTINGS", 24, 31, Face::C24, INK, -1, 5.0) + 22;
    let x = x + text(c, &format!("LANE {}  \u{b7}", lane + 1), x, 30, Face::R14, DIM, -1, 1.5) + 8;
    text(c, &lane_name.to_uppercase(), x, 30, Face::M14, rgb, -1, 1.5);
    for i in 0..pages {
        let px = 776.0 - 3.5 - (pages - 1 - i) as f32 * 11.0;
        c.circle(px, 24.0, if i == page { 3.5 } else { 2.5 }, if i == page { INK } else { TICK });
    }
    c.rect(24, 48, 752, 1, LINE);
    for (i, row) in rows.iter().enumerate().take(ROWS_PER_PAGE) {
        let (x, y, w, _) = row_rect(i);
        let on = i == focus;
        if on {
            c.circle(x as f32 - 10.0, y as f32 + 17.5, 3.0, rgb);
        }
        let lw = text(c, &clip(&row.label.to_uppercase(), Face::R14, 1.5, w / 2), x, y + 22, Face::R14, if on { INK } else { DIM }, -1, 1.5);
        text(c, &clip(&row.value.to_uppercase(), Face::M14, 1.0, w - lw - 16), x + w, y + 22, Face::M14, if on { rgb } else { SOFT }, 1, 1.0);
        c.rect(x, y + 34, w, 1, LINE2);
        let fw = (w as f32 * row.frac.clamp(0.0, 1.0)) as i32;
        if fw > 0 {
            c.rect(x, y + 33, fw, 2, if on { rgb } else { DIM });
        }
    }
    if !status.is_empty() {
        text(c, &clip(&status.to_uppercase(), Face::M14, 1.5, 720), W / 2, 364, Face::M14, INK, 0, 1.5);
    }
    c.rect(24, SHEET_Y, 752, 1, LINE);
    let words = [(SHEET_PAGE, format!("PAGE {}/{}", page + 1, pages)), (SHEET_PRESETS, "PRESETS".to_string()), (SHEET_LANE, "NEXT LANE".to_string()), (SHEET_CLOSE, "CLOSE".to_string())];
    for (k, (x, name)) in words.iter().enumerate() {
        text(c, name, x + SHEET_W / 2, SHEET_Y + 32, Face::M14, INK, 0, 2.0);
        if k > 0 {
            c.rect(*x, SHEET_Y + 15, 1, 24, LINE2);
        }
    }
}
