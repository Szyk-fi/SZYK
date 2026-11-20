//! Encore's screen: the strip of the last eight bars with the KEEP bracket, the four lane rings, the big ring of the
//! lane in the player's hands, the two hand bars, the eight play pads, KEEP 1 / 2 / 4 / 8 and the settings sheet.
//!
//! The picture is 720 x 432 (it maps 1:1 under the shell's bottom bar). Text is the 8 x 16 font or larger (nothing
//! under 14 px), every touch target is 48 px each way or more, the background is black and nothing is a gradient
//! fill: glows are layered translucent discs.

use super::model::*;
use super::shared::{History, HCTL, HN};
use crate::apps::pedalboard::canvas::{mix, Canvas, Fnt};
pub use crate::apps::vantage::ui::{glow, label, pill, row_rect, soft_arc, soft_line, soft_ring, RowText, ROWS_PER_PAGE};
use std::f32::consts::TAU;

pub const W: i32 = 720;
pub const H: i32 = 432;
pub const BG: u32 = 0x000000;
pub const INK: u32 = 0xF2EEE6;
pub const DIM: u32 = 0x8E897E;
pub const ACCENT: u32 = 0x7CFFB2;
pub const WARN: u32 = 0xFFB454;
pub const LANE_RGB: [u32; LANES] = [0xFF6B5A, 0x5AB8FF, 0xB58CFF, 0xFFD23F];

// the strip
pub const SX: i32 = 8;
pub const SY: i32 = 54;
pub const SW: i32 = 704;
pub const SH: i32 = 50;
// the rings
pub const RING_X: i32 = 44;
pub const RING_Y0: i32 = 148;
pub const RING_STEP: i32 = 72;
pub const RING_R: f32 = 30.0;
pub const BIG_X: f32 = 297.0;
pub const BIG_Y: f32 = 262.0;
pub const BIG_R: f32 = 100.0;
// the hand bars
pub const HAND_X: [i32; HANDS] = [96, 450];
pub const HAND_Y: i32 = 118;
pub const HAND_W: i32 = 48;
pub const HAND_H: i32 = 268;
// the pad panel
pub const PX0: i32 = 508;
pub const PSTEP: i32 = 52;
pub const PCELL: i32 = 48;
pub const PAD_Y: [i32; 2] = [114, 166];
pub const KEEP_Y: i32 = 226;
pub const ACT_Y: i32 = 286;
pub const MODE_Y: i32 = 340;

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
    /// The MODE chip: the next play mode of the current lane.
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

/// The touch targets on screen. `menu`: the settings sheet is open (`rows`: how many rows this page has).
pub fn hits(menu: bool, rows: usize, pads_mode: bool) -> Vec<Hit> {
    let mut v = Vec::new();
    let h = |x: i32, y: i32, w: i32, hh: i32, id: HitId| Hit { x: x as f32, y: y as f32, w: w as f32, h: hh as f32, id };
    if menu {
        for i in 0..rows.min(ROWS_PER_PAGE) {
            let (x, y, w, hh) = row_rect(i);
            v.push(h(x, y, w, hh, HitId::Row(i)));
        }
        v.push(h(8, 372, 148, 52, HitId::Page));
        v.push(h(164, 372, 148, 52, HitId::SheetPresets));
        v.push(h(320, 372, 148, 52, HitId::LaneNext));
        v.push(h(564, 372, 148, 52, HitId::Close));
        return v;
    }
    v.push(h(556, 2, 76, 48, HitId::Play));
    v.push(h(640, 2, 72, 48, HitId::Menu));
    for i in 0..LANES {
        v.push(h(4, RING_Y0 + i as i32 * RING_STEP - 34, 80, 68, HitId::Ring(i)));
    }
    if pads_mode {
        for i in 0..HANDS {
            v.push(h(HAND_X[i], HAND_Y, HAND_W, HAND_H, HitId::Hand(i)));
        }
        v.push(h(160, 140, 274, 244, HitId::Big));
    } else {
        use crate::apps::encore::modes::{AH, AW, AX, AY};
        v.push(h(AX, AY, AW, AH, HitId::Surface));
    }
    v.push(h(PX0, MODE_Y, 204, PCELL, HitId::Mode));
    for k in 0..8 {
        let (x, y) = pad_cell(k);
        v.push(h(x, y, PCELL, PCELL, HitId::Pad(k)));
    }
    for k in 0..4 {
        v.push(h(PX0 + k as i32 * PSTEP, KEEP_Y, PCELL, PCELL, HitId::Keep(k)));
    }
    v.push(h(PX0, ACT_Y, PCELL, PCELL, HitId::Mute));
    v.push(h(PX0 + PSTEP, ACT_Y, PCELL, PCELL, HitId::Undo));
    v.push(h(PX0 + 2 * PSTEP, ACT_Y, PCELL, PCELL, HitId::Clear));
    v.push(h(PX0 + 3 * PSTEP, ACT_Y, PCELL, PCELL, HitId::Hold));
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

/// Where a strip is drawn: x, y, width, height.
pub type Strip = (i32, i32, i32, i32);
pub const STRIP: Strip = (SX, SY, SW, SH);

fn strip_x(g: Strip, now: i64, tick: i64) -> f32 {
    let (sx, _, sw, _) = g;
    (sx + sw) as f32 - (now - tick) as f32 * sw as f32 / (MAX_BARS as i64 * BAR_TICKS) as f32
}

/// The last eight bars: bar lines, what was played (one colour per lane), the hands, and the KEEP bracket.
pub fn paint_strip(c: &mut Canvas, v: &View, g: Strip) {
    let (sx, sy, sw, sh) = g;
    c.rrect_a(sx, sy, sw, sh, 6.0, 0x14141A, 1.0);
    let first_bar = (v.now - MAX_BARS as i64 * BAR_TICKS).div_euclid(BAR_TICKS);
    let mut bar = first_bar;
    while bar * BAR_TICKS <= v.now {
        let x = strip_x(g, v.now, bar * BAR_TICKS);
        if x >= sx as f32 {
            c.rect_a(x as i32, sy, 1, sh, INK, 0.30);
            for beat in 1..4 {
                let bx = strip_x(g, v.now, bar * BAR_TICKS + beat * TPB);
                if bx < (sx + sw) as f32 && bx >= sx as f32 {
                    c.rect_a(bx as i32, sy + sh - 8, 1, 8, INK, 0.14);
                }
            }
        }
        bar += 1;
    }
    // the hands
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
                let y = sy as f32 + 3.0 + (sh as f32 - 7.0) * (1.0 - vals[h] as f32 / 254.0);
                c.rect_a(x as i32, y as i32, 2, 2, mix(LANE_RGB[lane as usize], 0xFFFFFF, if h == 0 { 0.0 } else { 0.5 }), 0.55);
            }
        }
    }
    // the notes
    for slot in 0..HN {
        let Some(n) = v.hist.get(slot) else { continue };
        let off = n.on + n.len.unwrap_or(v.now - n.on);
        let (x0, x1) = (strip_x(g, v.now, n.on), strip_x(g, v.now, off).min((sx + sw) as f32));
        if x1 < sx as f32 + 1.0 || n.lane as usize >= LANES {
            continue;
        }
        let x0 = x0.max(sx as f32);
        let y = sy as f32 + 4.0 + (sh as f32 - 10.0) * (1.0 - ((n.note as f32 - 28.0) / 68.0).clamp(0.0, 1.0));
        c.rect_a(x0 as i32, y as i32, ((x1 - x0) as i32).max(3), 3, LANE_RGB[n.lane as usize], 0.55 + 0.45 * n.vel as f32 / 127.0);
    }
    // the bracket: the bars a KEEP takes now
    let phase = v.now.rem_euclid(BAR_TICKS);
    let end = if v.waiting || phase >= BAR_TICKS - TPB { v.now - phase + BAR_TICKS } else { v.now - phase };
    let (x0, x1) = (strip_x(g, v.now, end - v.bracket as i64 * BAR_TICKS).max(sx as f32), strip_x(g, v.now, end).min((sx + sw) as f32 - 1.0));
    let col = if v.waiting { WARN } else { ACCENT };
    let a = 0.75 + 0.25 * v.flash;
    c.rect_a(x0 as i32, sy - 3, (x1 - x0) as i32 + 1, 2 + (v.flash * 2.0) as i32, col, a);
    c.rect_a(x0 as i32, sy - 3, 2, sh + 6, col, a);
    c.rect_a(x1 as i32, sy - 3, 2, sh + 6, col, a);
    c.rect_a(x0 as i32, sy + sh + 1, (x1 - x0) as i32 + 1, 2, col, a);
    if v.flash > 0.0 {
        c.rect_a(x0 as i32, sy, (x1 - x0) as i32, sh, col, 0.20 * v.flash);
    }
    let words = format!("{} BAR{}", v.bracket, if v.bracket == 1 { "" } else { "S" });
    // the words sit inside the bracket, at its left end (a one-bar bracket is 88 px wide, the words 40 to 48)
    label(c, &words, x0 as i32 + 6, sy + 2, Fnt::M, col, -1);
}

/// One lane as a ring: the loop going round (start at the top, clockwise), its notes as arcs (higher notes further
/// out, louder ones brighter), the kept hand lines inside and outside, and the playhead.
pub fn paint_ring(c: &mut Canvas, cx: f32, cy: f32, r: f32, rgb: u32, lv: &LaneView, big: bool, lit: bool) {
    let band = if big { 15.0 } else { 6.0 };
    let dimmed = lv.muted;
    let col = if dimmed { mix(rgb, 0x555555, 0.7) } else { rgb };
    glow(c, cx, cy, r * 0.95, col, 0.04 + 0.30 * lv.level.clamp(0.0, 1.0));
    if lv.lp.is_empty() {
        // an empty lane: a dotted ring
        let dots = if big { 48 } else { 20 };
        for k in 0..dots {
            let a = k as f32 / dots as f32 * TAU;
            soft_arc(c, cx, cy, r, a, a + TAU / dots as f32 * 0.4, if big { 2.0 } else { 1.5 }, col, 0.45);
        }
    } else {
        soft_ring(c, cx, cy, r, if big { 2.0 } else { 1.5 }, col, 0.30);
        let ticks = lv.lp.ticks() as f32;
        let (lo, hi) = lv.lp.notes().iter().fold((127u8, 0u8), |(lo, hi), n| (lo.min(n.note), hi.max(n.note)));
        let span = (hi.saturating_sub(lo)).max(1) as f32;
        for n in lv.lp.notes() {
            let a0 = n.at as f32 / ticks * TAU;
            let a1 = (a0 + (n.len as f32 / ticks * TAU)).max(a0 + if big { 0.035 } else { 0.09 });
            let off = if hi == lo { 0.0 } else { ((n.note - lo) as f32 / span - 0.5) * 2.0 * band };
            soft_arc(c, cx, cy, r + off, a0, a1, if big { 4.0 } else { 2.5 }, col, 0.45 + 0.55 * n.vel as f32 / 127.0);
        }
        // bar marks
        for b in 0..lv.lp.bars {
            let a = b as f32 / lv.lp.bars as f32 * TAU;
            let (s, co) = (a.sin(), a.cos());
            let (r0, r1) = (r - band - if big { 10.0 } else { 4.0 }, r - band - if big { 4.0 } else { 1.0 });
            soft_line(c, cx + r0 * s, cy - r0 * co, cx + r1 * s, cy - r1 * co, 1.5, INK, 0.5);
        }
        if big {
            let pts = lv.lp.points();
            for h in 0..HANDS {
                let base = if h == 0 { r - band - 30.0 } else { r + band + 6.0 };
                let mut i = 0;
                while i < pts {
                    let v = lv.lp.ctl[h][i];
                    if v != CTL_NONE {
                        let a = i as f32 / pts as f32 * TAU;
                        let rr = base + v as f32 / 254.0 * 10.0;
                        c.circle_a(cx + rr * a.sin(), cy - rr * a.cos(), 1.4, mix(col, 0xFFFFFF, 0.4), 0.8);
                    }
                    i += 2;
                }
            }
        }
        if lv.pos >= 0.0 {
            let a = lv.pos * TAU;
            let (s, co) = (a.sin(), a.cos());
            let (r0, r1) = (r - band - if big { 8.0 } else { 3.0 }, r + band + if big { 8.0 } else { 3.0 });
            soft_line(c, cx + r0 * s, cy - r0 * co, cx + r1 * s, cy - r1 * co, if big { 3.0 } else { 2.0 }, 0xFFFFFF, 0.95);
            glow(c, cx + r * s, cy - r * co, if big { 14.0 } else { 8.0 }, col, 0.5);
        }
    }
    if lit {
        soft_ring(c, cx, cy, r + band + if big { 22.0 } else { 5.0 }, 1.5, 0xFFFFFF, if big { 0.35 } else { 0.8 });
    }
}

fn fit(s: &str, chars: usize) -> String {
    s.chars().take(chars).collect::<String>().to_uppercase()
}

pub fn paint_main(c: &mut Canvas, v: &View) {
    // the top bar
    c.text("ENCORE", 10, 14, Fnt::L, 1, INK, -1);
    label(c, &format!("{:.0} BPM  {}", v.bpm, v.key), 104, 20, Fnt::M, DIM, -1);
    let mut x = 320;
    for (words, col, on) in [("DUCK", LANE_RGB[1], v.duck > 0.05), ("LIMIT", WARN, v.limit < 0.98), ("DISARMED", 0xFF6B7A, !v.armed)] {
        if on {
            label(c, words, x, 20, Fnt::M, col, -1);
        }
        x += 8 * (words.len() as i32 + 1);
    }
    pill(c, 556, 4, 76, 44, if v.running { WARN } else { ACCENT }, 1.0, v.running);
    label(c, if v.running { "STOP" } else { "PLAY" }, 556 + 38, 4 + 14, Fnt::M, INK, 0);
    pill(c, 640, 4, 72, 44, INK, 1.0, false);
    label(c, "MENU", 640 + 36, 4 + 14, Fnt::M, INK, 0);
    paint_strip(c, v, STRIP);
    // the four lanes
    for i in 0..LANES {
        let lv = &v.lanes[i];
        let cy = (RING_Y0 + i as i32 * RING_STEP) as f32;
        paint_ring(c, RING_X as f32, cy, RING_R, LANE_RGB[i], lv, false, i == v.current);
        let words = if lv.muted { "MUTE".to_string() } else { fit(&lv.name, 5) };
        label(c, &words, RING_X, cy as i32 - 8, Fnt::M, if lv.muted { DIM } else { INK }, 0);
    }
    let cur = &v.lanes[v.current];
    let rgb = LANE_RGB[v.current];
    if v.pads_mode {
        paint_centre(c, v);
    }
    paint_panel(c, v);
}

/// PADS mode's centre: the two hand bars and the big ring of the lane in the player's hands.
pub fn paint_centre(c: &mut Canvas, v: &View) {
    let cur = &v.lanes[v.current];
    let rgb = LANE_RGB[v.current];
    // the hand bars: what each hand moves on this lane, and where it is
    for h in 0..HANDS {
        let (x, y) = (HAND_X[h], HAND_Y);
        c.rrect_a(x + 14, y + 22, HAND_W - 28, HAND_H - 44, 8.0, rgb, 0.10);
        label(c, if h == 0 { "LEFT" } else { "RIGHT" }, x + HAND_W / 2, y + 2, Fnt::M, DIM, 0);
        label(c, &fit(cur.targets[h], 6), x + HAND_W / 2, y + HAND_H - 18, Fnt::M, if v.in_hands { INK } else { DIM }, 0);
        if cur.ctl[h] >= 0.0 {
            let span = (HAND_H - 60) as f32;
            let fy = y as f32 + 30.0 + span * (1.0 - cur.ctl[h].clamp(0.0, 1.0));
            c.rrect_a(x + 14, fy as i32, HAND_W - 28, ((y + HAND_H - 30) as f32 - fy) as i32 + 8, 8.0, rgb, 0.55);
            glow(c, (x + HAND_W / 2) as f32, fy, 16.0, rgb, 0.5);
        }
    }
    // the lane in the player's hands
    paint_ring(c, BIG_X, BIG_Y, BIG_R, rgb, cur, true, v.in_hands);
    label(c, &fit(&cur.name, 8), BIG_X as i32, BIG_Y as i32 - 34, Fnt::L, INK, 0);
    let line2 = if cur.lp.is_empty() { "EMPTY".to_string() } else { format!("{} BAR{} {} N", cur.lp.bars, if cur.lp.bars == 1 { "" } else { "S" }, cur.lp.n) };
    label(c, &line2, BIG_X as i32, BIG_Y as i32 - 4, Fnt::M, DIM, 0);
    let line3 = if cur.muted {
        "MUTED"
    } else if v.latched {
        "HELD BY TOUCH"
    } else if v.in_hands {
        "IN YOUR HANDS"
    } else {
        ""
    };
    label(c, line3, BIG_X as i32, BIG_Y as i32 + 18, Fnt::M, if cur.muted { WARN } else { rgb }, 0);
}

/// The right-hand panel: the play pads, KEEP, the lane's buttons and the MODE chip.
fn paint_panel(c: &mut Canvas, v: &View) {
    let cur = &v.lanes[v.current];
    let rgb = LANE_RGB[v.current];
    // the play pads
    for k in 0..8 {
        let (x, y) = pad_cell(k);
        let on = v.pad_down[k];
        c.rrect_a(x, y, PCELL, PCELL, 8.0, rgb, if on { 0.85 } else { 0.16 });
        c.rrect_line(x, y, PCELL, PCELL, 8.0, 1.2, mix(0x000000, rgb, 0.7));
        label(c, &fit(&v.pad_names[k], 5), x + PCELL / 2, y + 16, Fnt::M, if on { 0x000000 } else { INK }, 0);
    }
    for k in 0..4 {
        let x = PX0 + k as i32 * PSTEP;
        let on = v.bracket == KEEP_BARS[k];
        c.rrect_a(x, KEEP_Y, PCELL, PCELL, 8.0, ACCENT, if on { 0.30 + 0.5 * v.flash } else { 0.10 });
        c.rrect_line(x, KEEP_Y, PCELL, PCELL, 8.0, 1.2, mix(0x000000, ACCENT, if on { 0.9 } else { 0.4 }));
        label(c, "KEEP", x + PCELL / 2, KEEP_Y + 6, Fnt::M, DIM, 0);
        label(c, &KEEP_BARS[k].to_string(), x + PCELL / 2, KEEP_Y + 24, Fnt::M, INK, 0);
    }
    let acts: [(&str, u32, bool); 4] = [("MUTE", WARN, cur.muted), ("UNDO", INK, false), ("CLEAR", 0xFF6B7A, false), ("HOLD", rgb, v.latched)];
    for (k, (name, col, on)) in acts.iter().enumerate() {
        let x = PX0 + k as i32 * PSTEP;
        c.rrect_a(x, ACT_Y, PCELL, PCELL, 8.0, *col, if *on { 0.45 } else { 0.10 });
        c.rrect_line(x, ACT_Y, PCELL, PCELL, 8.0, 1.2, mix(0x000000, *col, 0.5));
        let dim = *name == "UNDO" && v.undo == 0;
        label(c, name, x + PCELL / 2, ACT_Y + 16, Fnt::M, if dim { DIM } else { INK }, 0);
    }
    pill(c, PX0, MODE_Y, 204, PCELL - 4, rgb, 1.0, !v.pads_mode);
    label(c, &format!("MODE: {}", v.mode), PX0 + 102, MODE_Y + 14, Fnt::M, INK, 0);
    // the status line
    if !v.status.is_empty() {
        label(c, &v.status, W / 2, 404, Fnt::M, ACCENT, 0);
    }
}

/// The settings sheet: twelve rows a page, the lane the first page edits in its title.
pub fn paint_menu(c: &mut Canvas, title: &str, rows: &[RowText], focus: usize, page: usize, pages: usize, rgb: u32) {
    c.fill(BG);
    label(c, title, 360, 16, Fnt::L, INK, 0);
    for (i, row) in rows.iter().enumerate().take(ROWS_PER_PAGE) {
        let (x, y, w, h) = row_rect(i);
        let on = i == focus;
        if on {
            c.rrect_a(x, y + 2, w, h - 4, 12.0, rgb, 0.14);
            glow(c, (x + 14) as f32, (y + h / 2) as f32, 28.0, rgb, 0.30);
        }
        c.text(&fit(&row.label, 20), x + 22, y + 7, Fnt::M, 1, if on { INK } else { DIM }, -1);
        c.text(&fit(&row.value, 20), x + w - 16, y + 7, Fnt::M, 1, if on { INK } else { mix(DIM, INK, 0.55) }, 1);
        let (bx, bw) = (x + 22, w - 38);
        c.rrect_a(bx, y + h - 15, bw, 4, 2.0, 0x2A2A30, 0.9);
        let fw = (bw as f32 * row.frac.clamp(0.0, 1.0)) as i32;
        if fw > 3 {
            c.rrect_a(bx, y + h - 15, fw, 4, 2.0, rgb, if on { 0.95 } else { 0.55 });
        }
    }
    for (x, name, on) in [(8, format!("PAGE {}/{}", page + 1, pages), false), (164, "PRESETS".to_string(), false), (320, "NEXT LANE".to_string(), false), (564, "CLOSE".to_string(), true)] {
        pill(c, x, 374, 148, 48, if on { ACCENT } else { rgb }, 1.0, on);
        label(c, &name, x + 74, 374 + 16, Fnt::M, INK, 0);
    }
}
