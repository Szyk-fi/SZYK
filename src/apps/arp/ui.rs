//! ARP's screen: a 640x360 picture the Rove screen shows (and the embedded screen draws), and the touch
//! editor over it. Layout, top to bottom: a header, the lane tabs, the step grid (16 steps a page), a row of
//! notes and the HOLD / CLEAR buttons, and a two octave keyboard that plays the arpeggiator.
use super::engine::{Kind, MAX_STEPS};
use super::Arp;
use crate::apps::kids_kit::{self as kit, Size2};
use crate::display::FrameBuffer;
use embedded_graphics::pixelcolor::Rgb565;

pub const W: i32 = 640;
pub const H: i32 = 360;
pub const TABS: [&str; 7] = ["STEP", "VEL", "GATE", "RATCH", "PROB", "PITCH", "PICK"];
pub const TAB_Y: i32 = 24;
pub const TAB_H: i32 = 34;
pub const TAB_W: i32 = 56;
pub const GRID_Y: i32 = 62;
pub const GRID_H: i32 = 170;
pub const COL_W: i32 = 40;
pub const INFO_Y: i32 = 236;
pub const INFO_H: i32 = 24;
pub const KEY_Y: i32 = 264;
pub const KEY_H: i32 = 96;
pub const KEY_W: i32 = 42;
pub const KEY_X: i32 = 5;
pub const FIRST_KEY: u8 = 48;
const HEAD: i32 = 16;
const FOOT: i32 = 12;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    Tab(usize),
    PagePrev,
    PageNext,
    LenDec,
    LenInc,
    LenPreset,
    Col(usize),
    Key(u8),
    Hold,
    Clear,
    None,
}

pub const WHITE_KEYS: [u8; 15] = [48, 50, 52, 53, 55, 57, 59, 60, 62, 64, 65, 67, 69, 71, 72];

fn in_rect(x: i32, y: i32, rx: i32, ry: i32, rw: i32, rh: i32) -> bool {
    x >= rx && x < rx + rw && y >= ry && y < ry + rh
}

/// The black key (note) whose rectangle is at `(x, y)`, if any.
fn black_at(x: i32, y: i32) -> Option<u8> {
    for (i, w) in WHITE_KEYS.iter().enumerate() {
        if i + 1 < WHITE_KEYS.len() && ![4u8, 11].contains(&(w % 12)) && !matches!(w % 12, 4 | 11) {
            let bx = KEY_X + (i as i32 + 1) * KEY_W - 13;
            if in_rect(x, y, bx, KEY_Y, 26, 58) {
                return Some(w + 1);
            }
        }
    }
    None
}

pub fn hit(x: i32, y: i32) -> Hit {
    if in_rect(x, y, 0, TAB_Y, TAB_W * 7, TAB_H) {
        return Hit::Tab((x / TAB_W) as usize);
    }
    if in_rect(x, y, 400, TAB_Y, 36, TAB_H) {
        return Hit::PagePrev;
    }
    if in_rect(x, y, 478, TAB_Y, 36, TAB_H) {
        return Hit::PageNext;
    }
    if in_rect(x, y, 520, TAB_Y, 30, TAB_H) {
        return Hit::LenDec;
    }
    if in_rect(x, y, 550, TAB_Y, 60, TAB_H) {
        return Hit::LenPreset;
    }
    if in_rect(x, y, 610, TAB_Y, 30, TAB_H) {
        return Hit::LenInc;
    }
    if in_rect(x, y, 0, GRID_Y, COL_W * 16, GRID_H) {
        return Hit::Col((x / COL_W) as usize);
    }
    if in_rect(x, y, 500, INFO_Y, 70, INFO_H) {
        return Hit::Hold;
    }
    if in_rect(x, y, 572, INFO_Y, 68, INFO_H) {
        return Hit::Clear;
    }
    if y >= KEY_Y && y < KEY_Y + KEY_H {
        if let Some(n) = black_at(x, y) {
            return Hit::Key(n);
        }
        let i = (x - KEY_X) / KEY_W;
        if (0..15).contains(&i) && x >= KEY_X {
            return Hit::Key(WHITE_KEYS[i as usize]);
        }
    }
    Hit::None
}

/// A point inside `h`, for tests and for anything that wants to press a control by name.
pub fn center(h: Hit) -> (i32, i32) {
    match h {
        Hit::Tab(i) => (i as i32 * TAB_W + TAB_W / 2, TAB_Y + TAB_H / 2),
        Hit::PagePrev => (418, TAB_Y + TAB_H / 2),
        Hit::PageNext => (496, TAB_Y + TAB_H / 2),
        Hit::LenDec => (535, TAB_Y + TAB_H / 2),
        Hit::LenPreset => (580, TAB_Y + TAB_H / 2),
        Hit::LenInc => (625, TAB_Y + TAB_H / 2),
        Hit::Col(c) => (c as i32 * COL_W + COL_W / 2, GRID_Y + GRID_H / 2),
        Hit::Key(n) => match WHITE_KEYS.iter().position(|k| *k == n) {
            Some(i) => (KEY_X + i as i32 * KEY_W + KEY_W / 2, KEY_Y + KEY_H - 14),
            None => {
                let i = WHITE_KEYS.iter().position(|k| *k + 1 == n).unwrap_or(0) as i32;
                (KEY_X + (i + 1) * KEY_W, KEY_Y + 20)
            }
        },
        Hit::Hold => (535, INFO_Y + INFO_H / 2),
        Hit::Clear => (606, INFO_Y + INFO_H / 2),
        Hit::None => (0, 0),
    }
}

/// The y in the grid for a value `frac` (0 = bottom, 1 = top) of the bar zone.
fn body() -> (i32, i32) {
    (GRID_Y + HEAD, GRID_H - HEAD - FOOT - 2)
}

/// What a press at `y` means as 0..1 up the bar zone.
pub fn frac_at(y: i32) -> f32 {
    let (top, h) = body();
    (1.0 - (y - top) as f32 / h as f32).clamp(0.0, 1.0)
}

fn note_text(n: u8) -> String {
    format!("{}{}", kit::note_name(n as i32 % 12), n as i32 / 12 - 1)
}

impl Arp {
    pub(super) fn paint(&self, fb: &mut FrameBuffer) {
        let bg = kit::rgb(12, 16, 24);
        let panel = kit::rgb(27, 33, 46);
        let dim = kit::rgb(122, 138, 164);
        let ink = kit::rgb(236, 241, 250);
        let amber = kit::rgb(255, 178, 66);
        let teal = kit::rgb(84, 206, 192);
        kit::clear(fb, bg);
        let cfg = self.s.cfg();
        let playing = self.s.busy.load(std::sync::atomic::Ordering::Relaxed);
        // The shell lays the clock mode and the target over the top of this picture, so it stays clear.
        // tabs
        for (i, t) in TABS.iter().enumerate() {
            let on = i == self.tab;
            let c = if i >= 5 { teal } else { amber };
            kit::round_rect(fb, i as i32 * TAB_W + 1, TAB_Y, TAB_W - 2, TAB_H, 5, if on { kit::blend(panel, c, 0.85) } else { panel });
            kit::text(fb, t, i as i32 * TAB_W + TAB_W / 2, TAB_Y + 9, Size2::Medium, if on { bg } else { dim }, 0);
        }
        let len = self.lane_len();
        let pages = len.div_ceil(16).max(1);
        let btn = |fb: &mut FrameBuffer, x: i32, w: i32, s: &str, on: bool| {
            kit::round_rect(fb, x, TAB_Y, w, TAB_H, 5, panel);
            kit::text(fb, s, x + w / 2, TAB_Y + 9, Size2::Medium, if on { ink } else { dim }, 0);
        };
        btn(fb, 400, 36, "<", self.page > 0);
        kit::text(fb, &format!("{}/{}", self.page + 1, pages), 457, TAB_Y + 9, Size2::Medium, ink, 0);
        btn(fb, 478, 36, ">", self.page + 1 < pages);
        btn(fb, 520, 30, "-", true);
        kit::round_rect(fb, 550, TAB_Y, 60, TAB_H, 5, panel);
        kit::text(fb, &format!("{}{}", if self.tab >= 5 { "P" } else { "R" }, len), 580, TAB_Y + 9, Size2::Medium, if self.tab >= 5 { teal } else { amber }, 0);
        btn(fb, 610, 30, "+", true);
        // grid
        let l = &self.lanes;
        let cur = if self.tab >= 5 { self.s.cur_p.load(std::sync::atomic::Ordering::Relaxed) } else { self.s.cur_r.load(std::sync::atomic::Ordering::Relaxed) };
        let (btop, bh) = body();
        for c in 0..16usize {
            let idx = self.page * 16 + c;
            let x0 = c as i32 * COL_W + 2;
            let w = COL_W - 4;
            let inside = idx < len && idx < MAX_STEPS;
            kit::round_rect(fb, x0, GRID_Y, w, GRID_H, 4, if inside { panel } else { kit::rgb(18, 22, 31) });
            if !inside {
                continue;
            }
            let r = l.r[idx];
            let p = l.p[idx];
            let lit = |v: f32, c: Rgb565| kit::blend(kit::rgb(60, 56, 52), c, 0.35 + 0.65 * v);
            match self.tab {
                0 => {
                    match r.kind {
                        Kind::On => {
                            let col = lit(r.vel as f32 / 127.0, amber);
                            kit::round_rect(fb, x0 + 2, btop, w - 4, bh, 4, col);
                            if r.tie {
                                kit::rect(fb, x0 + w - 2, btop + bh / 2 - 6, 6, 12, col);
                            }
                            let tag = if r.ratchet > 1 { format!("x{}", r.ratchet) } else if r.prob < 100 { format!("{}%", r.prob) } else { String::new() };
                            kit::text(fb, &tag, x0 + w / 2, btop + bh - 18, Size2::Medium, bg, 0);
                        }
                        Kind::Rest => {
                            kit::outline(fb, x0 + 2, btop, w - 4, bh, 4, 1, kit::rgb(70, 82, 104));
                            kit::circle(fb, x0 + w / 2, btop + bh / 2, 3, kit::rgb(70, 82, 104));
                        }
                        Kind::Skip => {
                            kit::line(fb, x0 + 6, btop + 6, x0 + w - 6, btop + bh - 6, 2, kit::rgb(150, 70, 80));
                            kit::line(fb, x0 + w - 6, btop + 6, x0 + 6, btop + bh - 6, 2, kit::rgb(150, 70, 80));
                        }
                    }
                    kit::text(fb, if r.kind == Kind::On { "" } else if r.kind == Kind::Rest { "REST" } else { "SKIP" }, x0 + w / 2, GRID_Y + 2, Size2::Small, dim, 0);
                }
                1..=4 => {
                    let (v, frac, text) = match self.tab {
                        1 => (r.vel as f32, r.vel as f32 / 127.0, format!("{}", r.vel)),
                        2 => (r.gate as f32, r.gate as f32 / 100.0, format!("{}", r.gate)),
                        3 => (r.ratchet as f32, r.ratchet as f32 / 8.0, format!("{}", r.ratchet)),
                        _ => (r.prob as f32, r.prob as f32 / 100.0, format!("{}", r.prob)),
                    };
                    let _ = v;
                    let on = r.kind == Kind::On;
                    let hgt = (frac * bh as f32) as i32;
                    kit::round_rect(fb, x0 + 3, btop + bh - hgt, w - 6, hgt, 3, if on { amber } else { kit::rgb(96, 84, 70) });
                    kit::text(fb, &text, x0 + w / 2, GRID_Y + 1, Size2::Medium, if on { ink } else { dim }, 0);
                }
                _ => {
                    let mid = btop + bh / 2;
                    kit::rect(fb, x0 + 2, mid, w - 4, 1, kit::rgb(60, 72, 94));
                    if self.tab == 5 {
                        let semi = p.semi as i32;
                        let hgt = (semi.abs().min(12) * (bh / 2) / 12).max(if semi != 0 { 2 } else { 0 });
                        if semi >= 0 {
                            kit::round_rect(fb, x0 + 3, mid - hgt, w - 6, hgt, 3, teal);
                        } else {
                            kit::round_rect(fb, x0 + 3, mid, w - 6, hgt, 3, kit::blend(teal, bg, 0.35));
                        }
                        kit::text(fb, &format!("{:+}", semi), x0 + w / 2, GRID_Y + 1, Size2::Medium, ink, 0);
                    } else {
                        let hgt = p.pick as i32 * bh / 8;
                        kit::round_rect(fb, x0 + 3, btop + bh - hgt, w - 6, hgt, 3, teal);
                        kit::text(fb, &if p.pick == 0 { "-".to_string() } else { p.pick.to_string() }, x0 + w / 2, GRID_Y + 1, Size2::Medium, ink, 0);
                    }
                }
            }
            kit::text(fb, &format!("{}", idx + 1), x0 + w / 2, GRID_Y + GRID_H - FOOT, Size2::Small, dim, 0);
            if playing && idx == cur {
                kit::outline(fb, x0, GRID_Y, w, GRID_H, 4, 2, ink);
            }
        }
        // notes and buttons
        let held: Vec<String> = (0..self.shown.n as usize).map(|i| note_text(self.shown.notes[i])).collect();
        let now = self.s.cur_note.load(std::sync::atomic::Ordering::Relaxed);
        let line = if held.is_empty() { "PLAY KEYS OR PADS".to_string() } else { format!("HELD {}", held.join(" ")) };
        let line: String = line.chars().take(44).collect();
        kit::text(fb, &line, 6, INFO_Y + 4, Size2::Medium, if held.is_empty() { dim } else { ink }, -1);
        if playing && now < 128 && !held.is_empty() {
            kit::text(fb, &format!("NOW {}", note_text(now as u8)), 490, INFO_Y + 4, Size2::Medium, amber, 1);
        }
        kit::round_rect(fb, 500, INFO_Y, 70, INFO_H, 5, if self.hold { amber } else { panel });
        kit::text(fb, "HOLD", 535, INFO_Y + 4, Size2::Medium, if self.hold { bg } else { dim }, 0);
        kit::round_rect(fb, 572, INFO_Y, 68, INFO_H, 5, panel);
        kit::text(fb, "CLEAR", 606, INFO_Y + 4, Size2::Medium, dim, 0);
        // keyboard
        let down = |n: u8| (0..self.shown.n as usize).any(|i| self.shown.notes[i] == n);
        for (i, n) in WHITE_KEYS.iter().enumerate() {
            let col = if playing && *n == now as u8 { amber } else if down(*n) { kit::blend(ink, teal, 0.8) } else { kit::rgb(222, 226, 234) };
            kit::rect(fb, KEY_X + i as i32 * KEY_W, KEY_Y, KEY_W - 1, KEY_H, col);
        }
        for (i, n) in WHITE_KEYS.iter().enumerate() {
            if i + 1 < WHITE_KEYS.len() && !matches!(n % 12, 4 | 11) {
                let b = n + 1;
                let col = if playing && b == now as u8 { amber } else if down(b) { teal } else { kit::rgb(26, 28, 36) };
                kit::rect(fb, KEY_X + (i as i32 + 1) * KEY_W - 13, KEY_Y, 26, 58, col);
            }
        }
        kit::text(fb, "C3", KEY_X + 2, KEY_Y + KEY_H - 16, Size2::Small, kit::rgb(90, 96, 110), -1);
        kit::text(fb, "C4", KEY_X + 7 * KEY_W + 2, KEY_Y + KEY_H - 16, Size2::Small, kit::rgb(90, 96, 110), -1);
        let _ = H;
        let _ = W;
    }
}
