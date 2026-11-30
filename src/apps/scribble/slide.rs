//! Scribble's slide, the "Ring" look: the app as it is, laid out as one long slide with no menu to dive into.
//!
//! HOME is the instrument: the twelve modes on the left, the platter with the mode's own picture in the middle at
//! its full size (a finger on it turns the real platter, as before), and on the right the mode's eight tiles, its
//! segmented control, its four words and its stepped choice. To the right of HOME come SOUND and KEY (what every
//! mode shares) and then the rows of the mode on screen, four to a section, each with the same platter beside
//! them so what is being changed is always in view and still playable.
//!
//! The platter stays the instrument here (it never turns a value); K2 and the D-pad turn the lit row, R1 goes to the
//! next section. The mode pictures are painted by the modes themselves, on their own dark ground, and carried over
//! (in the light look their lightness is turned over, the hues kept).

use super::model::*;
use super::modes::{self, ART_R, CX, CY};
use super::{Grab, Row, ScribbleApp};
use crate::app::Input;
use crate::apps::beads::ui::{txt, Bl, Pal, Pen};
use crate::apps::pedalboard::canvas::Canvas;
use crate::ui_kit::pan::{Panel, WideSpec};
use crate::ui_kit::slide_kit::{load_theme, save_theme, system_dark, BAR_HIT, BAR_RULE, BAR_W, BAR_X, H, MOON_RECT, MOON_X, MOON_Y, NAMES_HIT, NAME_Y, READOUT_Y, TRACK_Y, W};
use crate::ui_kit::wide_kit::Rect;
use crate::ui_kit::{self as kit, Face};
use std::f32::consts::PI;
use std::path::PathBuf;

const N_: Bl = Bl::Normal;
/// The middle of the platter on HOME and on a page of rows.
pub const HOME_CX: i32 = 400;
pub const PAGE_CX: i32 = 200;
pub const DISC_CY: i32 = 182;
/// The right-hand column of HOME.
const RX: i32 = 588;
const RW: i32 = 188;
/// The rows of a page.
const ROW_X: i32 = 392;
const ROW_W: i32 = 384;

static P4: [Panel; 4] = [Panel { name: "HOME", width: W }, Panel { name: "SOUND", width: W }, Panel { name: "KEY", width: W }, Panel { name: "MODE 1", width: W }];
static P5: [Panel; 5] = [Panel { name: "HOME", width: W }, Panel { name: "SOUND", width: W }, Panel { name: "KEY", width: W }, Panel { name: "MODE 1", width: W }, Panel { name: "MODE 2", width: W }];
static P6: [Panel; 6] = [Panel { name: "HOME", width: W }, Panel { name: "SOUND", width: W }, Panel { name: "KEY", width: W }, Panel { name: "MODE 1", width: W }, Panel { name: "MODE 2", width: W }, Panel { name: "MODE 3", width: W }];
static W4: WideSpec = WideSpec { panels: &P4, gap: 0, margin: 0 };
static W5: WideSpec = WideSpec { panels: &P5, gap: 0, margin: 0 };
static W6: WideSpec = WideSpec { panels: &P6, gap: 0, margin: 0 };

pub fn wide_for(count: usize) -> &'static WideSpec {
    match count {
        0..=4 => &W4,
        5 => &W5,
        _ => &W6,
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Drag {
    Bar,
    Nav { x: f32, s: f32 },
    Row { row: Row },
    Disc { cx: f32 },
}

/// What the slide remembers between frames.
pub struct SlideState {
    pub scroll: f32,
    pub target: f32,
    pub dark: bool,
    pub dir: PathBuf,
    /// The row K2 and the D-pad turn on a page of rows.
    pub lit: usize,
    drag: Option<Drag>,
    ox: f32,
}

impl SlideState {
    pub fn new() -> SlideState {
        SlideState::at(crate::util::saves_dir().join(crate::util::instance::save_key(super::ID)))
    }
    pub fn at(dir: PathBuf) -> SlideState {
        let dark = load_theme(&dir).unwrap_or_else(system_dark);
        SlideState { scroll: 0.0, target: 0.0, dark, dir, lit: 0, drag: None, ox: 0.0 }
    }
    pub fn snap(&mut self, sc: usize) {
        self.target = (sc as i32 * W) as f32;
        self.scroll = self.target;
    }
    pub fn toggle_theme(&mut self) {
        self.dark = !self.dark;
        let _ = save_theme(&self.dir, self.dark);
    }
}

impl Default for SlideState {
    fn default() -> Self {
        SlideState::new()
    }
}

pub fn pal(dark: bool) -> Pal {
    let a = accent();
    if dark {
        Pal { dark: true, bg: 0x000000, fg: 0xf1e9da, dim: 0x8a857c, hair: 0x262422, acc: a, acc2: 0x5ee0a8, card: 0x151413, card2: 0x1e1d1b, chip: 0x161514, chip_t: 0xcfcac0, on: a, on_t: 0x000000, mid: 0x8a857c, core: 0xf1e9da }
    } else {
        Pal { dark: false, bg: 0xf3eee4, fg: 0x15130f, dim: 0x6e685c, hair: 0xd9d2c2, acc: a, acc2: 0x0c8a5c, card: 0xe6dfd0, card2: 0xdcd4c2, chip: 0xe6dfd0, chip_t: 0x15130f, on: a, on_t: 0xf3eee4, mid: 0x6e685c, core: 0x15130f }
    }
}

pub fn mode_rect(m: usize) -> Rect {
    Rect::new(24 + (m as i32 % 2) * 88, 80 + (m as i32 / 2) * 36, 84, 30)
}
pub fn tile_rect(k: usize) -> Rect {
    Rect::new(RX + (k as i32 % 4) * 48, 104 + (k as i32 / 4) * 48, 44, 44)
}
pub fn seg_rect(k: usize, n: usize) -> Rect {
    let n = n.clamp(1, 4) as i32;
    let x0 = RX + k as i32 * RW / n;
    Rect::new(x0, 222, RX + (k as i32 + 1) * RW / n - x0, 34)
}
pub fn word_rect(k: usize) -> Rect {
    Rect::new(RX + k as i32 * 47, 262, 47, 36)
}
pub const PLAY_RECT: Rect = Rect::new(584, 52, 48, 46);
pub const FOOT_PREV: Rect = Rect::new(RX, 320, 44, 36);
pub const FOOT_NEXT: Rect = Rect::new(RX + RW - 44, 320, 44, 36);
pub fn row_rect(i: usize) -> Rect {
    Rect::new(ROW_X - 8, 96 + i as i32 * 64, ROW_W + 16, 62)
}

fn angle_of(dx: f32, dy: f32) -> Option<f64> {
    let (dx, dy) = (dx as f64, dy as f64);
    (dx.hypot(dy) >= 10.0).then(|| dx.atan2(-dy))
}

/// Carries the mode's picture (painted round `modes::CX, CY` on black) to `(cx, cy)` of `dst`.
fn blit(dst: &mut Canvas, art: &Canvas, cx: i32, cy: i32, p: &Pal) {
    let r = ART_R as i32;
    let bg = [(p.bg >> 16 & 255) as i32, (p.bg >> 8 & 255) as i32, (p.bg & 255) as i32];
    for dy in -r..=r {
        for dx in -r..=r {
            if dx * dx + dy * dy > r * r {
                continue;
            }
            let (sx, sy, tx, ty) = (CX as i32 + dx, CY as i32 + dy, cx + dx, cy + dy);
            if sx < 0 || sy < 0 || sx >= art.w || sy >= art.h || tx < 0 || ty < 0 || tx >= dst.w || ty >= dst.h {
                continue;
            }
            let (s, d) = (((sy * art.w + sx) * 4) as usize, ((ty * dst.w + tx) * 4) as usize);
            let mut px = [art.px[s] as i32, art.px[s + 1] as i32, art.px[s + 2] as i32];
            if !p.dark {
                let (mx, mn) = (px[0].max(px[1]).max(px[2]), px[0].min(px[1]).min(px[2]));
                let shift = 255 - (mx + mn);
                for k in 0..3 {
                    px[k] = (px[k] + shift).clamp(0, 255) * bg[k] / 255;
                }
            }
            dst.px[d] = px[0] as u8;
            dst.px[d + 1] = px[1] as u8;
            dst.px[d + 2] = px[2] as u8;
            dst.px[d + 3] = 255;
        }
    }
}

fn centred(c: &mut Canvas, s: &str, r: Rect, face: Face, col: u32) {
    txt(c, &kit::elide(s, face, 0.5, r.w - 4), r.x + r.w / 2, r.y + r.h / 2 + 5, face, col, 0, 0.5);
}

impl ScribbleApp {
    /// The sections to the right of HOME: their names and their rows (at most four each).
    pub fn slide_pages(&self) -> Vec<(String, Vec<Row>)> {
        let m = self.mode() as i32;
        let mut v = vec![("SOUND".to_string(), vec![Row::Sound, Row::P(P_LEVEL), Row::P(P_TEMPO), Row::P(P_SYNC)]), ("KEY".to_string(), vec![Row::P(P_ROOT), Row::P(P_SCALE), Row::P(P_TORQUE), Row::Source])];
        let mut rows: Vec<Row> = (0..NP).filter(|i| mode_of(*i) == Some(m)).map(Row::P).collect();
        if m == M_STEP || m == M_ROLL {
            rows.insert(0, Row::Plays);
        }
        let parts = rows.chunks(4).count();
        for (k, part) in rows.chunks(4).enumerate() {
            let name = if parts > 1 { format!("{} {}", MODE_NAMES[m as usize], k + 1) } else { MODE_NAMES[m as usize].to_string() };
            v.push((name, part.to_vec()));
        }
        v
    }

    pub fn slide_count(&self) -> usize {
        1 + self.slide_pages().len()
    }

    fn art_canvas(&self) -> Canvas {
        let mut c = Canvas::new(W as usize, H as usize);
        c.fill(kit::BG);
        let r = self.reading;
        let (big, numeral, small, rgb) = self.cx_view(|m, cx| {
            m.art(&mut c, cx, &r);
            m.disc(cx, &r)
        });
        modes::draw_disc(&mut c, r.angle, &big, numeral, &small, rgb);
        c
    }

    fn draw_home(&self, c: &mut Canvas, art: &Canvas, p: &Pal) {
        let panel = self.panel();
        c.fill(p.bg);
        blit(c, art, HOME_CX, DISC_CY, p);
        txt(c, "SCRIBBLE", 24, 42, Face::C24, p.fg, -1, 4.0);
        let (line, col) = if !self.armed {
            ("MIDI IS OFF: PADS AND HANDS ARE NOT PLAYED".to_string(), p.dim)
        } else if !self.status.is_empty() {
            (self.status.to_uppercase(), p.fg)
        } else {
            (panel.sub.clone(), p.dim)
        };
        txt(c, &kit::elide(&line, Face::R14, 0.5, 236), 24, 64, Face::R14, col, -1, 0.5);
        for m in 0..MODES {
            let r = mode_rect(m);
            let on = m == self.mode();
            Pen::new(c).rect(r.x as f32, r.y as f32, r.w as f32, r.h as f32, if on { p.on } else { p.chip }, 1.0, N_);
            centred(c, MODE_NAMES[m], r, Face::C14, if on { p.on_t } else { p.chip_t });
        }
        txt(c, &kit::elide(&panel.left, Face::R14, 0.5, 192), 24, 322, Face::R14, p.dim, -1, 0.5);
        txt(c, &kit::elide(&panel.hint, Face::R14, 0.5, 192), 24, 344, Face::R14, p.dim, -1, 0.5);

        // the transport: a ring with a square (running: stop) or a triangle (stopped: play)
        {
            let mut pen = Pen::new(c);
            pen.ring(608.0, 75.0, 17.0, 1.5, p.fg, 1.0, N_);
            if self.transport.running() {
                pen.rect(602.0, 69.0, 12.0, 12.0, p.acc, 1.0, N_);
            } else {
                pen.poly(&[(603.0, 67.0), (603.0, 83.0), (616.0, 75.0)], p.fg, 1.0);
            }
        }
        for (k, t) in panel.tiles.iter().enumerate() {
            let r = tile_rect(k);
            Pen::new(c).rect(r.x as f32, r.y as f32, r.w as f32, r.h as f32, if t.on { p.on } else { p.card }, 1.0, N_);
            centred(c, &t.text, r, Face::C14, if t.on { p.on_t } else { p.fg });
            if let Some(rgb) = t.dot {
                Pen::new(c).disc((r.x + r.w - 8) as f32, (r.y + 8) as f32, 3.0, if t.on { p.on_t } else { rgb }, 1.0, N_);
            }
        }
        txt(c, panel.seg_cap, RX, 214, Face::R14, p.dim, -1, 1.0);
        let n = panel.seg.len().clamp(1, 4);
        for (k, name) in panel.seg.iter().enumerate().take(4) {
            let r = seg_rect(k, n);
            let on = panel.seg_on == Some(k);
            {
                let mut pen = Pen::new(c);
                pen.rect(r.x as f32, r.y as f32, (r.w - 2) as f32, r.h as f32, if on { p.fg } else { p.card }, 1.0, N_);
            }
            centred(c, name, Rect::new(r.x, r.y, r.w - 2, r.h), Face::C14, if on { p.bg } else { p.fg });
        }
        for (k, name) in panel.words.iter().enumerate() {
            if name.is_empty() {
                continue;
            }
            let r = word_rect(k);
            let lit = panel.words_on[k];
            centred(c, name, Rect::new(r.x, r.y, r.w, r.h - 6), Face::C14, if lit { p.acc } else { p.fg });
            Pen::new(c).rect((r.x + 6) as f32, (r.y + r.h - 6) as f32, (r.w - 12) as f32, if lit { 3.0 } else { 1.0 }, if lit { p.acc } else { p.hair }, 1.0, N_);
        }
        txt(c, panel.foot_cap, RX, 314, Face::R14, p.dim, -1, 1.0);
        {
            let mut pen = Pen::new(c);
            for (r, dir) in [(FOOT_PREV, -1.0f32), (FOOT_NEXT, 1.0)] {
                let (cx, cy) = (r.x as f32 + r.w as f32 / 2.0, r.y as f32 + r.h as f32 / 2.0);
                pen.line(cx - 4.0 * dir, cy - 8.0, cx + 4.0 * dir, cy, 2.0, p.fg, 1.0, N_);
                pen.line(cx + 4.0 * dir, cy, cx - 4.0 * dir, cy + 8.0, 2.0, p.fg, 1.0, N_);
            }
        }
        let name = panel.foot.to_uppercase();
        let face = if kit::width(&name, Face::C24, 1.0) <= 96 { Face::C24 } else { Face::C14 };
        txt(c, &kit::elide(&name, face, 1.0, 96), RX + RW / 2, if face == Face::C24 { 346 } else { 343 }, face, p.fg, 0, 1.0);
    }

    fn draw_rows(&self, c: &mut Canvas, art: &Canvas, p: &Pal, name: &str, rows: &[Row], lit: Option<usize>) {
        c.fill(p.bg);
        blit(c, art, PAGE_CX, DISC_CY, p);
        txt(c, name, ROW_X, 42, Face::C24, p.fg, -1, 4.0);
        txt(c, &format!("SCRIBBLE \u{b7} {}", MODE_NAMES[self.mode()]), ROW_X, 64, Face::M14, p.dim, -1, 0.4);
        Pen::new(c).rect(ROW_X as f32, 88.0, ROW_W as f32, 1.0, p.hair, 1.0, N_);
        for (i, r) in rows.iter().enumerate() {
            let y0 = 96 + i as i32 * 64;
            let on = lit == Some(i);
            let stepped = !matches!(r, Row::P(_));
            txt(c, &self.sheet_label(*r).trim().to_uppercase(), ROW_X, y0 + 22, Face::M14, if on { p.acc } else { p.dim }, -1, 0.8);
            txt(c, &kit::elide(&self.value(*r).to_uppercase(), Face::C24, 0.0, 230), ROW_X + ROW_W, y0 + 26, Face::C24, p.fg, 1, 0.0);
            let f = self.frac(*r).clamp(0.0, 1.0);
            let mut pen = Pen::new(c);
            let by = (y0 + 40) as f32;
            if stepped {
                // a list with no ends to drag between: the two halves step it
                pen.rect(ROW_X as f32, by + 2.0, ROW_W as f32, 2.0, p.hair, 1.0, N_);
                for (x, dir) in [(ROW_X as f32 + 8.0, -1.0f32), ((ROW_X + ROW_W) as f32 - 8.0, 1.0)] {
                    pen.line(x - 4.0 * dir, by - 5.0, x + 4.0 * dir, by + 3.0, 2.0, p.fg, 1.0, N_);
                    pen.line(x + 4.0 * dir, by + 3.0, x - 4.0 * dir, by + 11.0, 2.0, p.fg, 1.0, N_);
                }
            } else {
                pen.rect(ROW_X as f32, by, ROW_W as f32, 6.0, p.hair, 1.0, N_);
                pen.rect(ROW_X as f32, by, ROW_W as f32 * f, 6.0, p.acc, 1.0, N_);
                pen.disc(ROW_X as f32 + ROW_W as f32 * f, by + 3.0, 7.0, p.fg, 1.0, N_);
                if on {
                    pen.ring(ROW_X as f32 + ROW_W as f32 * f, by + 3.0, 11.0, 2.0, p.acc, 1.0, N_);
                }
            }
        }
    }

    fn draw_fixed(&self, c: &mut Canvas, p: &Pal, names: &[String], scroll: f32, max_scroll: f32, lit: Option<Row>) {
        let n = names.len().max(1);
        let sw = BAR_W / n as f32;
        {
            let mut pen = Pen::new(c);
            pen.ring(MOON_X, MOON_Y, 12.0, 2.0, p.fg, 1.0, N_);
            let half: Vec<(f32, f32)> = (0..=24)
                .map(|k| {
                    let a = PI / 2.0 + k as f32 / 24.0 * PI;
                    (MOON_X + 12.0 * a.cos(), MOON_Y + 12.0 * a.sin())
                })
                .collect();
            pen.poly(&half, p.fg, 1.0);
            pen.rect(0.0, BAR_RULE as f32, 800.0, (H - BAR_RULE) as f32, p.bg, 1.0, N_);
            pen.rect(0.0, BAR_RULE as f32, 800.0, 1.0, p.hair, 1.0, N_);
            pen.rect(BAR_X, TRACK_Y as f32, BAR_W, 2.0, p.hair, 1.0, N_);
            let f = (scroll / max_scroll.max(1.0)).clamp(0.0, 1.0);
            pen.rect(BAR_X + f * (BAR_W - sw), TRACK_Y as f32 - 3.0, sw, 8.0, p.acc, 1.0, N_);
        }
        for (i, name) in names.iter().enumerate() {
            let near = (scroll - i as f32 * W as f32).abs() < W as f32 / 2.0;
            let face = if near { Face::S14 } else { Face::C14 };
            txt(c, &kit::elide(name, face, 0.6, sw as i32 - 4), (BAR_X + (i as f32 + 0.5) * sw) as i32, NAME_Y, face, if near { p.fg } else { p.dim }, 0, 0.6);
        }
        let w = txt(c, "PLATTER", 24, READOUT_Y, Face::M14, p.dim, -1, 1.0);
        let w2 = txt(c, &format!("PLAYS {}", MODE_NAMES[self.mode()]), 24 + w + 14, READOUT_Y, Face::S14, p.fg, -1, 0.5);
        if let Some(r) = lit {
            let x = 24 + w + 14 + w2 + 28;
            let w3 = txt(c, "K2", x, READOUT_Y, Face::M14, p.dim, -1, 1.0);
            txt(c, &kit::elide(&format!("{} {}", self.sheet_label(r).trim().to_uppercase(), self.value(r).to_uppercase()), Face::S14, 0.5, 776 - (x + w3 + 14)), x + w3 + 14, READOUT_Y, Face::S14, p.fg, -1, 0.5);
        } else if !self.status.is_empty() {
            txt(c, &kit::elide(&self.status.to_uppercase(), Face::M14, 0.5, 400), 776, READOUT_Y, Face::M14, p.acc, 1, 0.5);
        }
    }

    /// The whole window: the sections at the view, the moon and the bar over them.
    pub fn slide_paint(&mut self) -> Vec<u8> {
        let Some(st) = self.slide.as_ref() else { return Vec::new() };
        let (p, scroll, lit) = (pal(st.dark), st.scroll, st.lit);
        let pages = self.slide_pages();
        let n = 1 + pages.len();
        let max_scroll = ((n - 1) as i32 * W) as f32;
        let art = self.art_canvas();
        let mut out = Canvas::new(W as usize, H as usize);
        out.fill(p.bg);
        let sc = scroll.clamp(0.0, max_scroll);
        let a = (sc / W as f32).floor() as usize;
        let off = (sc - a as f32 * W as f32).round() as i32;
        let near = ((sc / W as f32).round() as usize).min(n - 1);
        for (k, s) in [a, a + 1].into_iter().enumerate() {
            if s >= n || (k == 1 && off == 0) {
                continue;
            }
            let mut page = Canvas::new(W as usize, H as usize);
            if s == 0 {
                self.draw_home(&mut page, &art, &p);
            } else {
                let rows = &pages[s - 1].1;
                self.draw_rows(&mut page, &art, &p, &pages[s - 1].0, rows, (s == near).then_some(lit.min(rows.len() - 1)));
            }
            let dx = k as i32 * W - off;
            for y in 0..H {
                let (x0, x1) = (dx.max(0), (dx + W).min(W));
                if x1 <= x0 {
                    break;
                }
                let src = ((y * W + (x0 - dx)) * 4) as usize;
                let dst = ((y * W + x0) * 4) as usize;
                let len = ((x1 - x0) * 4) as usize;
                out.px[dst..dst + len].copy_from_slice(&page.px[src..src + len]);
            }
        }
        let names: Vec<String> = std::iter::once("HOME".to_string()).chain(pages.iter().map(|p| p.0.clone())).collect();
        let lit_row = (near > 0).then(|| pages[near - 1].1[lit.min(pages[near - 1].1.len() - 1)]);
        self.draw_fixed(&mut out, &p, &names, sc, max_scroll, lit_row);
        out.px
    }

    fn slide_row_at(&mut self, row: Row, lx: f32) {
        if let Row::P(i) = row {
            self.sh.t.set_norm(i, (lx - ROW_X as f32) / ROW_W as f32);
        }
    }

    /// A finger in window pixels; `(-1, -1)` is the lift. Always true: the whole window answers.
    pub fn slide_pointer(&mut self, x: f32, y: f32) -> bool {
        let Some(mut st) = self.slide.take() else { return false };
        self.slide_pointer_in(&mut st, x, y);
        self.slide = Some(st);
        true
    }

    fn slide_pointer_in(&mut self, st: &mut SlideState, x: f32, y: f32) {
        let pages = self.slide_pages();
        let n = 1 + pages.len();
        let max_scroll = ((n - 1) as i32 * W) as f32;
        let sw = BAR_W / n as f32;
        let bar_scroll = |x: f32| ((x - BAR_X - sw / 2.0) / (BAR_W - sw) * max_scroll).clamp(0.0, max_scroll);
        if x < 0.0 || y < 0.0 {
            if let Grab::Tile(k) = self.grab {
                self.tile(k, false, false);
            }
            self.grab = Grab::None;
            self.finger = None;
            self.down = false;
            if matches!(st.drag.take(), Some(Drag::Bar) | Some(Drag::Nav { .. })) {
                st.target = (st.scroll / W as f32).round() * W as f32;
            }
            return;
        }
        if self.down {
            match st.drag {
                Some(Drag::Bar) => {
                    st.scroll = bar_scroll(x);
                    st.target = st.scroll;
                }
                Some(Drag::Nav { x: x0, s }) => {
                    st.scroll = (s - (x - x0)).clamp(0.0, max_scroll);
                    st.target = st.scroll;
                }
                Some(Drag::Row { row }) => self.slide_row_at(row, x - st.ox),
                Some(Drag::Disc { cx }) => {
                    if let (Some((last, target)), Some(a)) = (self.finger, angle_of(x - st.ox - cx, y - DISC_CY as f32)) {
                        let turn = std::f64::consts::TAU;
                        let d = (a - last + turn / 2.0).rem_euclid(turn) - turn / 2.0;
                        self.finger = Some((a, target + d));
                    }
                }
                None => {}
            }
            return;
        }
        self.down = true;
        self.grab = Grab::Other;
        st.drag = None;
        if y >= BAR_HIT as f32 {
            if y >= NAMES_HIT as f32 {
                let k = ((x - BAR_X) / sw).floor().clamp(0.0, (n - 1) as f32) as usize;
                st.target = (k as i32 * W) as f32;
            } else {
                st.scroll = bar_scroll(x);
                st.target = st.scroll;
                st.drag = Some(Drag::Bar);
            }
            return;
        }
        if MOON_RECT.contains(x, y) {
            st.toggle_theme();
            return;
        }
        let sc = (((x + st.scroll) / W as f32).floor().max(0.0) as usize).min(n - 1);
        st.ox = (sc as i32 * W) as f32 - st.scroll;
        let lx = x - st.ox;
        let dcx = (if sc == 0 { HOME_CX } else { PAGE_CX }) as f32;
        if sc == 0 {
            if let Some(m) = (0..MODES).find(|m| mode_rect(*m).contains(lx, y)) {
                self.set_mode(m);
                self.focus = 0;
                return;
            }
            if PLAY_RECT.contains(lx, y) {
                self.toggle_play();
                return;
            }
            if let Some(k) = (0..8).find(|k| tile_rect(*k).contains(lx, y)) {
                if self.armed {
                    self.tile(k, true, false);
                    self.grab = Grab::Tile(k);
                }
                return;
            }
            let segs = self.panel().seg.len().clamp(1, 4);
            if let Some(k) = (0..segs).find(|k| seg_rect(*k, segs).contains(lx, y)) {
                self.with_mode(false, |m, cx| m.seg(cx, k));
                return;
            }
            if let Some(k) = (0..4).find(|k| word_rect(*k).contains(lx, y)) {
                self.with_mode(false, |m, cx| m.word(cx, k));
                return;
            }
            if FOOT_PREV.contains(lx, y) {
                self.with_mode(false, |m, cx| m.foot(cx, -1));
                return;
            }
            if FOOT_NEXT.contains(lx, y) {
                self.with_mode(false, |m, cx| m.foot(cx, 1));
                return;
            }
        } else {
            let rows = &pages[sc - 1].1;
            if let Some(i) = (0..rows.len()).find(|i| row_rect(*i).contains(lx, y)) {
                st.lit = i;
                let r = rows[i];
                match r {
                    Row::P(_) => {
                        st.drag = Some(Drag::Row { row: r });
                        self.slide_row_at(r, lx);
                    }
                    _ => self.adjust(r, if lx < (ROW_X + ROW_W / 2) as f32 { -1 } else { 1 }, false),
                }
                return;
            }
        }
        if (lx - dcx).hypot(y - DISC_CY as f32) <= ART_R {
            if self.armed {
                let a = angle_of(lx - dcx, y - DISC_CY as f32).unwrap_or(0.0);
                self.finger = Some((a, self.reading.angle));
                self.grab = Grab::Disc;
                st.drag = Some(Drag::Disc { cx: dcx });
            }
            return;
        }
        st.drag = Some(Drag::Nav { x, s: st.scroll });
    }

    /// One frame of the slide: the view, R1, and on a page of rows the D-pad and K2. Gives back the input the app's
    /// own frame sees, with what the slide used taken out.
    pub fn slide_tick(&mut self, input: &Input) -> Input {
        let mut i2 = input.clone();
        let Some(mut st) = self.slide.take() else { return i2 };
        let pages = self.slide_pages();
        let n = 1 + pages.len();
        let max_scroll = ((n - 1) as i32 * W) as f32;
        st.target = st.target.min(max_scroll);
        st.scroll = st.scroll.min(max_scroll);
        if !matches!(st.drag, Some(Drag::Bar) | Some(Drag::Nav { .. })) {
            if (st.target - st.scroll).abs() > 0.5 {
                st.scroll += (st.target - st.scroll) * 0.22;
            } else {
                st.scroll = st.target;
            }
        }
        let sc = ((st.target / W as f32).round().max(0.0) as usize).min(n - 1);
        i2.shoulder_press[1] = false;
        if input.shoulder_press[1] {
            st.target = (((sc + 1) % n) as i32 * W) as f32;
        }
        if sc > 0 {
            let rows = &pages[sc - 1].1;
            st.lit = st.lit.min(rows.len() - 1);
            if input.navigation_steps != 0 {
                st.lit = (st.lit as i32 + input.navigation_steps.signum()).clamp(0, rows.len() as i32 - 1) as usize;
                i2.navigation_steps = 0;
            }
            let r = rows[st.lit];
            if input.nav_x != 0 {
                self.adjust(r, input.nav_x.signum(), false);
                i2.nav_x = 0;
            }
            if input.knob2 != 0 && !input.shoulders[0] {
                self.adjust(r, input.knob2, false);
                i2.knob2 = 0;
            }
            if input.knob2_press {
                self.reset(r);
                i2.knob2_press = false;
            }
        }
        self.menu = false;
        self.slide = Some(st);
        i2
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;
    use crate::clock::Clock;
    use std::sync::Arc;

    fn app(tag: &str) -> ScribbleApp {
        let mut a = ScribbleApp::bare(Arc::new(Clock::new()));
        let dir = std::env::temp_dir().join(format!("scribble-slide-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        a.slide = Some(SlideState::at(dir));
        frames(&mut a, 3);
        a
    }
    fn frames(a: &mut ScribbleApp, n: usize) {
        for _ in 0..n {
            a.tick(&Input::default());
        }
    }
    fn tap(a: &mut ScribbleApp, x: f32, y: f32) {
        a.slint_pointer_wide(x, y, 0.0);
        frames(a, 2);
        a.slint_pointer_wide(-1.0, -1.0, 0.0);
        frames(a, 2);
    }
    fn mid(r: Rect) -> (f32, f32) {
        (r.x as f32 + r.w as f32 / 2.0, r.y as f32 + r.h as f32 / 2.0)
    }
    fn differing(a: &[u8], b: &[u8]) -> usize {
        a.chunks(4).zip(b.chunks(4)).filter(|(x, y)| x != y).count()
    }
    fn save(px: &[u8], name: &str) {
        if let Ok(out) = std::env::var("SLIDE_PICS") {
            let _ = std::fs::create_dir_all(&out);
            if let Ok(f) = std::fs::File::create(std::path::Path::new(&out).join(name)) {
                let mut enc = png::Encoder::new(std::io::BufWriter::new(f), 800, 432);
                enc.set_color(png::ColorType::Rgba);
                enc.set_depth(png::BitDepth::Eight);
                if let Ok(mut w) = enc.write_header() {
                    let _ = w.write_image_data(px);
                }
            }
        }
    }

    #[test]
    fn it_is_a_slide_and_every_section_of_every_mode_paints_in_both_looks() {
        let mut a = app("paint");
        assert!(a.wide().is_some() && a.wide_modal() && a.wants_fullscreen());
        for dark in [true, false] {
            a.slide.as_mut().unwrap().dark = dark;
            for m in 0..MODES {
                a.set_mode(m);
                frames(&mut a, 2);
                let n = a.slide_count();
                assert_eq!(a.wide().unwrap().count(), n, "{}", MODE_NAMES[m]);
                let mut shots: Vec<Vec<u8>> = Vec::new();
                for sc in 0..n {
                    a.slide.as_mut().unwrap().snap(sc);
                    let px = a.paint_window(0, 800, 432);
                    assert_eq!(px.len(), 800 * 432 * 4);
                    let bg = [px[0], px[1], px[2]];
                    let ink = px.chunks(4).filter(|p| [p[0], p[1], p[2]] != bg).count();
                    assert!(ink > 3000, "{} section {sc}: {ink} marked pixels", MODE_NAMES[m]);
                    save(&px, &format!("scribble-{}-{sc}-{}.png", MODE_NAMES[m].to_lowercase(), if dark { "dark" } else { "light" }));
                    shots.push(px);
                }
                for i in 0..shots.len() {
                    for j in i + 1..shots.len() {
                        assert!(differing(&shots[i], &shots[j]) > 1500, "{} sections {i} and {j} differ", MODE_NAMES[m]);
                    }
                }
            }
        }
        // between two sections it paints too
        a.slide.as_mut().unwrap().scroll = 400.0;
        assert_eq!(a.paint_window(0, 800, 432).len(), 800 * 432 * 4);
    }

    #[test]
    fn the_sections_follow_the_mode() {
        let mut a = app("count");
        a.set_mode(M_SCRATCH as usize);
        assert_eq!(a.slide_count(), 5, "HOME, SOUND, KEY and Scratch's five rows in two sections");
        a.set_mode(M_RISER as usize);
        assert_eq!(a.slide_count(), 6, "Riser's nine rows take three sections");
        a.set_mode(M_FLIP as usize);
        assert_eq!(a.slide_count(), 4);
        // every setting of every mode is on some section, and the shared ones on SOUND and KEY
        let mut seen = vec![false; NP];
        seen[P_MODE] = true;
        for m in 0..MODES {
            a.set_mode(m);
            for (_, rows) in a.slide_pages() {
                assert!(!rows.is_empty() && rows.len() <= 4);
                for r in rows {
                    if let Row::P(i) = r {
                        seen[i] = true;
                    }
                }
            }
        }
        assert!(seen.iter().all(|s| *s), "a setting is on no section: {:?}", seen.iter().position(|s| !*s));
        // a view past the end comes back when the mode has fewer sections
        a.set_mode(M_RISER as usize);
        a.slide.as_mut().unwrap().snap(5);
        a.set_mode(M_FLIP as usize);
        frames(&mut a, 2);
        assert!(a.slide.as_ref().unwrap().scroll <= 3.0 * 800.0);
    }

    #[test]
    fn home_is_the_instrument() {
        let mut a = app("home");
        let (x, y) = mid(mode_rect(M_GRAIN as usize));
        tap(&mut a, x, y);
        assert_eq!(a.mode(), M_GRAIN as usize, "a mode chip chooses the mode");
        let (x, y) = mid(mode_rect(M_SCRATCH as usize));
        tap(&mut a, x, y);
        assert_eq!(a.mode(), M_SCRATCH as usize);
        // the segmented control is Scratch's platter speed
        let segs = a.panel().seg.len();
        let (x, y) = mid(seg_rect(1, segs));
        tap(&mut a, x, y);
        assert_eq!(a.panel().seg_on, Some(1), "the second segment is on");
        // a tile goes down and comes up with the finger
        let (x, y) = mid(tile_rect(5));
        a.slint_pointer_wide(x, y, 0.0);
        assert_eq!(a.grab, Grab::Tile(5));
        a.slint_pointer_wide(-1.0, -1.0, 0.0);
        assert_eq!(a.grab, Grab::None);
        // the transport
        let was = a.transport.running();
        let (x, y) = mid(PLAY_RECT);
        tap(&mut a, x, y);
        assert_ne!(a.transport.running(), was);
        // the stepped choice steps the sound
        let before = a.panel().foot;
        let (x, y) = mid(FOOT_NEXT);
        tap(&mut a, x, y);
        assert_ne!(a.panel().foot, before, "the chevron steps the choice");
        // a word
        let before = a.panel().words_on;
        let (x, y) = mid(word_rect(0));
        tap(&mut a, x, y);
        assert_ne!(a.panel().words_on, before, "the first word toggles");
    }

    #[test]
    fn a_finger_on_the_disc_turns_the_platter_on_home_and_beside_the_rows() {
        for (sc, cx) in [(0usize, HOME_CX), (1, PAGE_CX)] {
            let mut a = app("disc");
            a.slide.as_mut().unwrap().snap(sc);
            let start = a.reading.angle;
            a.slint_pointer_wide(cx as f32, DISC_CY as f32 - 60.0, 0.0);
            frames(&mut a, 1);
            assert!(a.motor.hold.is_some(), "section {sc}: the motor takes the platter where the finger goes");
            for k in 1..=10 {
                let ang = k as f32 * 0.12;
                a.slint_pointer_wide(cx as f32 + 60.0 * ang.sin(), DISC_CY as f32 - 60.0 * ang.cos(), 0.0);
                frames(&mut a, 2);
            }
            assert!(a.reading.angle - start > 0.3, "section {sc}: the platter followed ({} rad)", a.reading.angle - start);
            a.slint_pointer_wide(-1.0, -1.0, 0.0);
            frames(&mut a, 1);
            assert!(a.finger.is_none());
        }
    }

    #[test]
    fn a_row_follows_the_finger_and_the_hardware() {
        let mut a = app("rows");
        a.slide.as_mut().unwrap().snap(1);
        let r = row_rect(1);
        tap(&mut a, (ROW_X + ROW_W) as f32, r.y as f32 + 40.0);
        assert_eq!(a.sh.get(P_LEVEL), 100, "Level at the right end");
        tap(&mut a, ROW_X as f32, r.y as f32 + 40.0);
        assert_eq!(a.sh.get(P_LEVEL), 0);
        // the sound is a list: its two halves step it
        let s0 = a.lib.index;
        tap(&mut a, (ROW_X + ROW_W - 20) as f32, row_rect(0).y as f32 + 40.0);
        assert_ne!(a.lib.index, s0, "the right half steps the sound on");
        // the D-pad walks the rows, K2 turns the lit one, and neither reaches the mode behind
        let mode = a.mode();
        let mut i = Input::default();
        i.navigation_steps = 1;
        a.tick(&i);
        assert_eq!(a.mode(), mode, "up and down walk the rows here, not the modes");
        let lit = a.slide.as_ref().unwrap().lit;
        let row = a.slide_pages()[0].1[lit];
        let before = a.value(row);
        let mut i = Input::default();
        i.knob2 = 3;
        a.tick(&i);
        assert_ne!(a.value(row), before, "K2 turns the lit row");
        // R1 goes on, round to HOME, and never opens the old settings sheet
        let n = a.slide_count();
        for k in 0..n {
            let mut i = Input::default();
            i.shoulder_press[1] = true;
            a.tick(&i);
            frames(&mut a, 60);
            assert!(!a.menu);
            let want = (((2 + k) % n) as i32 * 800) as f32;
            assert!((a.slide.as_ref().unwrap().scroll - want).abs() < 1.0, "R1 number {k}");
        }
    }

    #[test]
    fn the_moon_swaps_the_look_and_keeps_it() {
        let mut a = app("moon");
        let was = a.paint_window(0, 800, 432);
        tap(&mut a, MOON_RECT.x as f32 + 24.0, MOON_RECT.y as f32 + 24.0);
        assert!(differing(&was, &a.paint_window(0, 800, 432)) > 20000);
        let dir = a.slide.as_ref().unwrap().dir.clone();
        assert!(load_theme(&dir).is_some(), "the choice is saved");
        // the bar: a name goes there
        let n = a.slide_count();
        tap(&mut a, BAR_X + (2.5) * BAR_W / n as f32, NAMES_HIT as f32 + 8.0);
        frames(&mut a, 90);
        assert_eq!(a.slide.as_ref().unwrap().scroll, 1600.0);
    }
}
