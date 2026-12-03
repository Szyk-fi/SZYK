//! Grid: the on-screen monome grid.
//!
//! Shows the shared grid (`grid_kit`) full screen, every key at its LED
//! level, and plays it: a mouse click (or touch) on a key presses it, and the
//! 16 pads press a 4 x 4 window of keys that the D-pad moves around the grid
//! a window at a time. Whatever app holds the grid (Kria, for now) gets the
//! presses and draws the LEDs, here and on a real monome grid at once.
//!
//! The menu (R1) sets the size: 8 x 16 by default (a grid 128), presets for
//! every monome size and beyond, or any rows 1-64 x columns 1-128. With
//! Follow hardware on, plugging in a grid sets the size to match. It also
//! picks which app plays the grid (SELECT does that too), and where on a big
//! grid the hardware's window sits.

use crate::{
    app::play_kit::{KitConfig, Layer, PlayHost, PlayKit, Routes},
    app::{App, Input, SlintExtra},
    display::{FrameBuffer, HEIGHT, WIDTH},
    led_output::PadColor,
    paramlist::ParamList,
    spleen_fonts::{SPLEEN_6X12, SPLEEN_8X16},
    util::AtomicF32,
};
use super::grid_kit::{self, Grid, Snapshot};
use super::kids_kit::{self, Size2};
use super::monome_menu::{self as mm, Act, Hit, Pal};
use embedded_graphics::{mono_font::MonoTextStyle, pixelcolor::Rgb565, prelude::*, primitives::{PrimitiveStyle, Rectangle}, text::Text};
use std::sync::Arc;

#[cfg(test)]
const APP_NAME: &str = "Grid";
const PAGE: u8 = 0;

// Own palette: graphite case, warm-white varibright keys.
const BG: Rgb565 = Rgb565::new(2, 4, 2);
const KEY_OFF: Rgb565 = Rgb565::new(5, 10, 5);
const KEY_FULL: Rgb565 = Rgb565::new(31, 60, 24);
const INK: Rgb565 = Rgb565::new(22, 44, 20);
const DIM: Rgb565 = Rgb565::new(11, 22, 10);
const PADS: Rgb565 = Rgb565::new(8, 46, 31);
const HARDWARE: Rgb565 = Rgb565::new(31, 34, 4);
const HELD: Rgb565 = Rgb565::new(10, 52, 31);

/// Size presets, rows x columns: monome's 64, 128, 256 and 512, then
/// doubling up to the largest grid this supports.
pub const SIZES: [(usize, usize); 8] = [(8, 8), (8, 16), (16, 16), (16, 32), (32, 32), (32, 64), (64, 64), (64, 128)];

const C_SIZE: usize = 0;
const C_ROWS: usize = 1;
const C_COLS: usize = 2;
const C_FOLLOW: usize = 3;
const C_PLAYS: usize = 4;
const C_HARDWARE: usize = 5;
const C_HW_X: usize = 6;
const C_HW_Y: usize = 7;
const C_PADS_X: usize = 8;
const C_PADS_Y: usize = 9;
const N_CONTROLS: usize = 10;

/// Grid area on screen: below the title line, above the hint line.
const TOP: i32 = 26;
/// Two footer lines: what the app holding the grid says, then the controls.
const BOTTOM: i32 = HEIGHT as i32 - 34;
const SIDE: i32 = 8;

/// Where the grid sits on screen: top-left corner and key pitch in pixels.
fn layout(rows: usize, cols: usize) -> (i32, i32, i32) {
    let (w, h) = (WIDTH as i32 - 2 * SIDE, BOTTOM - TOP);
    let cell = (w / cols.max(1) as i32).min(h / rows.max(1) as i32).max(1);
    let x0 = SIDE + (w - cell * cols as i32) / 2;
    let y0 = TOP + (h - cell * rows as i32) / 2;
    (x0, y0, cell)
}

/// A varibright level as a colour: unlit keys still show, like the
/// silicone of a real grid. The square root spreads the low levels apart
/// (an LED's 2 vs 4 looks far more different than a linear fade shows).
fn level_color(l: u8) -> Rgb565 {
    let t = (l.min(15) as f32 / 15.0).sqrt();
    let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
    Rgb565::new(mix(KEY_OFF.r(), KEY_FULL.r()), mix(KEY_OFF.g(), KEY_FULL.g()), mix(KEY_OFF.b(), KEY_FULL.b()))
}

fn outline(f: &mut FrameBuffer, x: i32, y: i32, w: i32, h: i32, c: Rgb565) {
    Rectangle::new(Point::new(x - 2, y - 2), Size::new((w + 3).max(1) as u32, (h + 3).max(1) as u32))
        .into_styled(PrimitiveStyle::with_stroke(c, 1))
        .draw(f)
        .ok();
}

pub struct GridApp {
    g: Arc<Grid>,
    kit: PlayKit,
    list: ParamList,
    nav: Arc<AtomicF32>,
    /// Top-left key of the pads' 4 x 4 window.
    win: (usize, usize),
    pads_down: [bool; 16],
    /// The key under the pointer while it's pressed.
    pointer: Option<(usize, usize)>,
    /// A finger is down on the menu (one tap acts once, however many pointer events it sends).
    menu_down: bool,
    /// The slide (`slide_kit`, the "Hål" look in `grid_slide.rs`); `None` gives the old full screen and menu.
    slide: Option<crate::ui_kit::slide_kit::Slide>,
    /// A finger on HOME's plate: it presses keys until it lifts (the slide never sees it).
    key_down: bool,
    /// A finger the slide took: it stays the slide's until it lifts.
    slide_down: bool,
}

fn kit_config() -> KitConfig {
    KitConfig {
        app_id: "grid",
        layers: vec![Layer::Native(PAGE, "GRID")],
        hero: Vec::new(),
        browse: None,
        routes: Routes { stick_x: None, stick_y: None, hand_l: None, hand_r: None },
        throws: Vec::new(),
        midi_to_pads: false,
        own_expression: true,
    }
}

fn onoff(b: bool) -> String {
    if b { "On" } else { "Off" }.into()
}

impl GridApp {
    pub fn new(g: Arc<Grid>, nav: Arc<AtomicF32>) -> Self {
        Self {
            g,
            kit: PlayKit::new(kit_config(), !cfg!(test)),
            list: ParamList::new(),
            nav,
            win: (0, 0),
            pads_down: [false; 16],
            pointer: None,
            menu_down: false,
            slide: Some(crate::ui_kit::slide_kit::Slide::new(&super::grid_slide::SPEC)),
            key_down: false,
            slide_down: false,
        }
    }

    /// What the slide's pictures read besides the settings: the size, the two windows, the hardware's size, every
    /// LED (curve) and every held key (lanes[0]); the status is what the app holding the grid says about it.
    fn slide_live(&self) -> crate::ui_kit::slide_kit::Live {
        let s = self.g.snapshot();
        let (hr, hc) = s.device.as_ref().map(|d| (d.rows, d.cols)).unwrap_or((0, 0));
        let meters = vec![
            ("Rows".to_string(), s.rows as f32),
            ("Cols".to_string(), s.cols as f32),
            ("PadX".to_string(), self.win.0 as f32),
            ("PadY".to_string(), self.win.1 as f32),
            ("HwX".to_string(), s.offset.0 as f32),
            ("HwY".to_string(), s.offset.1 as f32),
            ("HwRows".to_string(), hr as f32),
            ("HwCols".to_string(), hc as f32),
        ];
        let curve = s.leds.iter().map(|l| *l as f32).collect();
        let held = s.held.iter().map(|h| if *h { 1.0 } else { 0.0 }).collect();
        crate::ui_kit::slide_kit::Live { meters, curve, lanes: vec![held], status: s.hint.clone().unwrap_or_default(), ..Default::default() }
    }

    fn slide_with<R>(&mut self, f: impl FnOnce(&mut dyn PlayHost) -> R) -> R {
        f(self)
    }

    /// Points the slide's theme file at another folder (tests).
    #[cfg(test)]
    pub fn set_slide_dir(&mut self, dir: std::path::PathBuf) {
        if let Some(s) = self.slide.as_mut() {
            s.set_dir(dir);
        }
    }

    /// A finger on HOME's plate (window pixels): presses the key under it, the one before let go. False when the
    /// view is not at HOME or the point is off the keys.
    fn plate_key(&mut self, x: f32, y: f32) -> bool {
        let Some(s) = self.slide.as_ref() else { return false };
        if s.scroll.abs() > 0.5 {
            return false;
        }
        let (rows, cols) = self.g.size();
        let Some(key) = super::grid_slide::key_at(rows, cols, x, y) else { return false };
        if self.pointer != Some(key) {
            if let Some((kx, ky)) = self.pointer.take() {
                self.g.press(kx, ky, false);
            }
            self.g.press(key.0, key.1, true);
            self.pointer = Some(key);
        }
        true
    }

    /// One frame with the slide up: the pads press their window, SELECT hands the grid on; the knobs, shoulders and
    /// D-pad are the slide's.
    fn tick_slide(&mut self, input: &Input) {
        use crate::ui_kit::slide_kit::Slide;
        self.kit.menu = false;
        let stripped = Slide::strip(input);
        let mut play = std::mem::take(&mut self.kit);
        let step = play.tick(self, &stripped);
        self.kit = play;
        self.kit.menu = false;
        self.clamp_window();
        for pad in 0..16 {
            let down = step.native.is_some() && step.input.grid[pad];
            if down != self.pads_down[pad] {
                let (x, y) = self.pad_key(pad);
                self.g.press(x, y, down);
                self.pads_down[pad] = down;
            }
        }
        if input.knob1_press {
            self.cycle_focus(1);
        }
        if let Some(mut s) = self.slide.take() {
            s.tick(self, input);
            self.slide = Some(s);
        }
    }

    /// Setting `i` on 0..1 for the slide, and how many steps it has.
    fn norm_of(&self, i: usize) -> (f32, usize) {
        let (rows, cols) = self.g.size();
        let (ox, oy) = self.g.offset();
        let frac = |v: usize, n: usize| if n < 2 { 0.0 } else { v.min(n - 1) as f32 / (n - 1) as f32 };
        match i {
            C_SIZE => {
                let k = SIZES.iter().position(|&s| s == (rows, cols)).unwrap_or_else(|| SIZES.iter().rposition(|&(r, c)| r * c <= rows * cols).unwrap_or(0));
                (frac(k, SIZES.len()), SIZES.len())
            }
            C_ROWS => (frac(rows - 1, grid_kit::MAX_ROWS), grid_kit::MAX_ROWS),
            C_COLS => (frac(cols - 1, grid_kit::MAX_COLS), grid_kit::MAX_COLS),
            C_FOLLOW => (if self.g.follows_device() { 1.0 } else { 0.0 }, 2),
            C_PLAYS => {
                let c = self.g.clients();
                let k = self.g.focus().and_then(|f| c.iter().position(|x| *x == f)).unwrap_or(0);
                (frac(k, c.len()), c.len())
            }
            C_HARDWARE => (if self.g.device().is_some() { 1.0 } else { 0.0 }, 2),
            C_HW_X => (frac(ox, cols), cols),
            C_HW_Y => (frac(oy, rows), rows),
            C_PADS_X => (frac(self.win.0, cols.saturating_sub(3).max(1)), cols.saturating_sub(3).max(1)),
            C_PADS_Y => (frac(self.win.1, rows.saturating_sub(3).max(1)), rows.saturating_sub(3).max(1)),
            _ => (0.0, 0),
        }
    }

    /// Puts setting `i` at `v` (0..1) for the slide.
    fn set_norm(&mut self, i: usize, v: f32) {
        let v = v.clamp(0.0, 1.0);
        let (rows, cols) = self.g.size();
        let (ox, oy) = self.g.offset();
        let at = |n: usize| (v * (n.max(1) - 1) as f32).round() as usize;
        match i {
            C_SIZE => {
                let (r, c) = SIZES[at(SIZES.len())];
                if (r, c) != (rows, cols) {
                    self.set_size(r, c);
                }
            }
            C_ROWS => {
                let r = at(grid_kit::MAX_ROWS) + 1;
                if r != rows {
                    self.set_size(r, cols);
                }
            }
            C_COLS => {
                let c = at(grid_kit::MAX_COLS) + 1;
                if c != cols {
                    self.set_size(rows, c);
                }
            }
            C_FOLLOW => {
                let on = v >= 0.5;
                if on != self.g.follows_device() {
                    self.release_pads();
                    self.g.set_follow(on);
                    self.clamp_window();
                }
            }
            C_PLAYS => {
                let c = self.g.clients();
                if c.len() >= 2 {
                    let k = at(c.len());
                    if self.g.focus().as_deref() != Some(c[k].as_str()) {
                        self.release_pads();
                        self.g.set_focus(&c[k]);
                    }
                }
            }
            C_HW_X => self.g.set_offset(at(cols), oy),
            C_HW_Y => self.g.set_offset(ox, at(rows)),
            C_PADS_X | C_PADS_Y => {
                let to = if i == C_PADS_X { (at(cols.saturating_sub(3).max(1)), self.win.1) } else { (self.win.0, at(rows.saturating_sub(3).max(1))) };
                if to != self.win {
                    self.release_pads();
                    self.win = to;
                    self.clamp_window();
                }
            }
            _ => {}
        }
    }

    /// Keeps the pads' window on the grid.
    fn clamp_window(&mut self) {
        let (rows, cols) = self.g.size();
        self.win = (self.win.0.min(cols.saturating_sub(4)), self.win.1.min(rows.saturating_sub(4)));
    }

    fn move_window(&mut self, dx: i32, dy: i32) {
        self.win = ((self.win.0 as i32 + dx).max(0) as usize, (self.win.1 as i32 + dy).max(0) as usize);
        self.clamp_window();
    }

    fn set_size(&mut self, rows: usize, cols: usize) {
        self.release_pads();
        self.g.set_size(rows, cols);
        self.clamp_window();
    }

    /// The next app (or previous, for -1) that can play the grid.
    fn cycle_focus(&mut self, d: i32) {
        let clients = self.g.clients();
        if clients.is_empty() {
            return;
        }
        self.release_pads();
        let cur = self.g.focus().and_then(|f| clients.iter().position(|c| *c == f)).unwrap_or(0);
        let n = clients.len() as i32;
        let next = ((cur as i32 + d) % n + n) % n;
        self.g.set_focus(&clients[next as usize]);
    }

    /// Lets go of whatever the pads and pointer hold, so nothing sticks
    /// down when the window moves or the grid changes under them.
    fn release_pads(&mut self) {
        for pad in 0..16 {
            if self.pads_down[pad] {
                let (x, y) = self.pad_key(pad);
                self.g.press(x, y, false);
            }
        }
        self.pads_down = [false; 16];
        if let Some((x, y)) = self.pointer.take() {
            self.g.press(x, y, false);
        }
    }

    /// Pads count row-major from the top-left, like grid keys.
    fn pad_key(&self, pad: usize) -> (usize, usize) {
        (self.win.0 + pad % 4, self.win.1 + pad / 4)
    }

    fn text(&self, i: usize) -> (String, String) {
        let (rows, cols) = self.g.size();
        let (ox, oy) = self.g.offset();
        let dev = self.g.device();
        match i {
            C_SIZE => ("Size".into(), format!("{rows} x {cols}{}", match SIZES.iter().position(|&s| s == (rows, cols)) {
                Some(_) => "",
                None => " (custom)",
            })),
            C_ROWS => ("Rows".into(), rows.to_string()),
            C_COLS => ("Columns".into(), cols.to_string()),
            C_FOLLOW => ("Follow hardware".into(), onoff(self.g.follows_device())),
            C_PLAYS => ("Plays".into(), self.g.focus().unwrap_or_else(|| "nothing yet".into())),
            C_HARDWARE => ("Hardware".into(), match &dev {
                Some(d) => format!("{} {} ({} x {})", d.kind, d.id, d.rows, d.cols),
                None => "none: plug in a grid".into(),
            }),
            C_HW_X => ("Hardware column".into(), (ox + 1).to_string()),
            C_HW_Y => ("Hardware row".into(), (oy + 1).to_string()),
            C_PADS_X => ("Pads column".into(), (self.win.0 + 1).to_string()),
            C_PADS_Y => ("Pads row".into(), (self.win.1 + 1).to_string()),
            _ => (String::new(), String::new()),
        }
    }

    fn rows(&self) -> Vec<(String, String, bool)> {
        (0..N_CONTROLS).map(|i| {
            let (a, b) = self.text(i);
            (a, b, false)
        }).collect()
    }

    fn control(&mut self, i: usize, d: i32) {
        if d == 0 {
            return;
        }
        let (rows, cols) = self.g.size();
        let (ox, oy) = self.g.offset();
        let step = |v: usize, max: usize| (v as i32 + d).clamp(1, max as i32) as usize;
        match i {
            C_SIZE => {
                // From the current size to the next preset up or down by area.
                let area = rows * cols;
                let last = SIZES.len() - 1;
                let next = match SIZES.iter().position(|&s| s == (rows, cols)) {
                    Some(k) => (k as i32 + d.signum()).clamp(0, last as i32) as usize,
                    None if d > 0 => SIZES.iter().position(|&(r, c)| r * c > area).unwrap_or(last),
                    None => SIZES.iter().rposition(|&(r, c)| r * c < area).unwrap_or(0),
                };
                let (r, c) = SIZES[next];
                self.set_size(r, c);
            }
            C_ROWS => self.set_size(step(rows, grid_kit::MAX_ROWS), cols),
            C_COLS => self.set_size(rows, step(cols, grid_kit::MAX_COLS)),
            C_FOLLOW => {
                self.release_pads();
                self.g.set_follow(d > 0);
                self.clamp_window();
            }
            C_PLAYS => self.cycle_focus(d.signum()),
            C_HW_X => self.g.set_offset((ox as i32 + d).max(0) as usize, oy),
            C_HW_Y => self.g.set_offset(ox, (oy as i32 + d).max(0) as usize),
            C_PADS_X => {
                self.release_pads();
                self.move_window(d, 0);
            }
            C_PADS_Y => {
                self.release_pads();
                self.move_window(0, d);
            }
            _ => {}
        }
    }

    fn draw_grid(&self, f: &mut FrameBuffer, s: &Snapshot) {
        let (x0, y0, cell) = layout(s.rows, s.cols);
        self.draw_grid_at(f, s, x0, y0, cell, true);
    }

    /// The keys with their top-left corner at (x0, y0) and `cell` pixels to a key; the plate under them when asked.
    fn draw_grid_at(&self, f: &mut FrameBuffer, s: &Snapshot, x0: i32, y0: i32, cell: i32, with_plate: bool) {
        // A gap between keys while they're big enough to have one.
        let gap = if cell >= 16 { cell / 8 } else if cell >= 4 { 1 } else { 0 };
        let key = (cell - gap).max(1) as u32;
        // The anodised plate the keys sit in, with four screws.
        let (pw, ph) = (cell * s.cols as i32, cell * s.rows as i32);
        if with_plate && cell >= 8 {
            let plate = Rgb565::new(4, 8, 4);
            kids_kit::round_rect(f, x0 - 10, y0 - 8, pw + 20, ph + 16, 10, plate);
            kids_kit::outline(f, x0 - 10, y0 - 8, pw + 20, ph + 16, 10, 1, DIM);
            for (sx, sy) in [(x0 - 5, y0 - 4), (x0 + pw + 4, y0 - 4), (x0 - 5, y0 + ph + 3), (x0 + pw + 4, y0 + ph + 3)] {
                kids_kit::circle(f, sx, sy, 2, DIM);
            }
        }
        for y in 0..s.rows {
            for x in 0..s.cols {
                let i = y * s.cols + x;
                let c = if s.held[i] && s.leds[i] == 0 { HELD } else { level_color(s.leds[i]) };
                let r = Rectangle::new(Point::new(x0 + x as i32 * cell, y0 + y as i32 * cell), Size::new(key, key));
                if cell >= 10 {
                    // Silicone keys: soft squares, a lit one glows into its neighbours.
                    if s.leds[i] >= 8 {
                        kids_kit::round_rect(f, x0 + x as i32 * cell - 1, y0 + y as i32 * cell - 1, key as i32 + 2, key as i32 + 2, (cell / 5) as u32 + 1, kids_kit::blend(KEY_OFF, KEY_FULL, 0.22));
                    }
                    kids_kit::round_rect(f, x0 + x as i32 * cell, y0 + y as i32 * cell, key as i32, key as i32, (cell / 6) as u32 + 1, c);
                } else {
                    f.fill_solid(&r, c).ok();
                }
                // A held key that's also lit gets a ring, so the press shows.
                if s.held[i] && s.leds[i] != 0 && cell >= 6 {
                    r.into_styled(PrimitiveStyle::with_stroke(HELD, 1)).draw(f).ok();
                }
            }
        }
        if let Some(d) = &s.device {
            let (ox, oy) = s.offset;
            let (w, h) = (d.cols.min(s.cols - ox), d.rows.min(s.rows - oy));
            outline(f, x0 + ox as i32 * cell, y0 + oy as i32 * cell, w as i32 * cell, h as i32 * cell, HARDWARE);
        }
        let (w, h) = (4.min(s.cols), 4.min(s.rows));
        outline(f, x0 + self.win.0 as i32 * cell, y0 + self.win.1 as i32 * cell, w as i32 * cell, h as i32 * cell, PADS);
    }
}

// ---- the menu: a live plate of keys, size tiles, steppers (frame pixels, 640 x 360) ----

const MENU: Pal = Pal {
    bg: BG,
    plate: Rgb565::new(4, 8, 4),
    plate_hi: Rgb565::new(7, 14, 7),
    edge: Rgb565::new(11, 22, 10),
    ink: INK,
    dim: Rgb565::new(17, 34, 16),
    accent: PADS,
    lit: KEY_FULL,
};

/// The size tile for preset `k`: two rows of four.
fn tile_rect(k: usize) -> (i32, i32, i32, i32) {
    (324 + (k % 4) as i32 * 77, 60 + (k / 4) as i32 * 44, 71, 38)
}

/// Where a menu row's cell sits. Size is the whole block of tiles.
fn cell_rect(row: usize) -> (i32, i32, i32, i32) {
    match row {
        C_SIZE => (320, 41, 312, 103),
        C_ROWS => (324, 148, 149, 36),
        C_COLS => (479, 148, 149, 36),
        C_FOLLOW => (324, 190, 149, 38),
        C_PLAYS => (479, 190, 149, 38),
        C_HARDWARE => (12, 238, 616, 34),
        C_HW_X => (12, 280, 149, 36),
        C_HW_Y => (167, 280, 149, 36),
        C_PADS_X => (322, 280, 149, 36),
        _ => (477, 280, 149, 36),
    }
}

const STEPPERS: [usize; 6] = [C_ROWS, C_COLS, C_HW_X, C_HW_Y, C_PADS_X, C_PADS_Y];

impl GridApp {
    /// Every touch zone of the menu, from the same rectangles the drawing uses.
    fn menu_hits(&self) -> Vec<Hit> {
        let mut h = Vec::new();
        for k in 0..SIZES.len() {
            let (x, y, w, t) = tile_rect(k);
            h.push(Hit::new(x, y, w, t, C_SIZE, Act::Preset(k)));
        }
        for row in STEPPERS {
            let (x, y, w, t) = cell_rect(row);
            h.push(Hit::new(x, y, w, t, row, Act::Select));
            h.push(Hit::new(x, y, 30, t, row, Act::Step(-1)));
            h.push(Hit::new(x + w - 30, y, 30, t, row, Act::Step(1)));
        }
        let (x, y, w, t) = cell_rect(C_FOLLOW);
        h.push(Hit::new(x, y, w, t, C_FOLLOW, Act::Step(if self.g.follows_device() { -1 } else { 1 })));
        let (x, y, w, t) = cell_rect(C_PLAYS);
        h.push(Hit::new(x, y, w, t, C_PLAYS, Act::Select));
        h.push(Hit::new(x, y, 30, t, C_PLAYS, Act::Step(-1)));
        h.push(Hit::new(x + w - 30, y, 30, t, C_PLAYS, Act::Step(1)));
        let (x, y, w, t) = cell_rect(C_HARDWARE);
        h.push(Hit::new(x, y, w, t, C_HARDWARE, Act::Select));
        h
    }

    /// A tap on the menu, in frame pixels: selects the row under it and does what the zone says.
    fn menu_tap(&mut self, x: f32, y: f32) {
        let Some(h) = mm::hit_at(&self.menu_hits(), x, y) else { return };
        self.list.selected = h.row;
        match h.act {
            Act::Select => {}
            Act::Reset => self.kit_reset(h.row),
            Act::Step(d) => self.control(h.row, d),
            Act::Preset(k) => {
                let (r, c) = SIZES[k];
                self.set_size(r, c);
            }
        }
    }

    fn draw_stepper(&self, f: &mut FrameBuffer, row: usize) {
        let p = &MENU;
        let (x, y, w, h) = cell_rect(row);
        let (label, value) = self.text(row);
        mm::cell(f, x, y, w, h, 5, p.plate, p.edge);
        mm::step_button(f, x + 3, y + 3, 25, h - 6, false, p);
        mm::step_button(f, x + w - 28, y + 3, 25, h - 6, true, p);
        kids_kit::text(f, &label.to_uppercase().replace("HARDWARE", "HW"), x + w / 2, y + 3, Size2::Small, p.dim, 0);
        kids_kit::text(f, &mm::fit(&value, w - 64, Size2::Medium), x + w / 2, y + 17, Size2::Medium, p.ink, 0);
    }

    fn draw_menu(&mut self, f: &mut FrameBuffer) {
        let p = &MENU;
        let s = self.g.snapshot();
        let (rows, cols) = (s.rows, s.cols);
        kids_kit::text(f, "GRID", 12, 4, Size2::Large, p.ink, -1);
        kids_kit::text(f, "SIZE, HARDWARE AND PADS", 92, 10, Size2::Medium, p.dim, -1);
        kids_kit::text(f, "R1: THE KEYS", 628, 10, Size2::Medium, p.dim, 1);

        // The live plate: the real keys at their real LED levels, the blue pads window, the hardware's window.
        mm::cell(f, 12, 44, 300, 184, 8, p.plate, p.edge);
        for (sx, sy) in [(18, 50), (306, 50), (18, 222), (306, 222)] {
            mm::screw(f, sx, sy, p.edge);
        }
        kids_kit::text(f, &format!("LIVE KEYS  {rows} x {cols}  ({} KEYS)", rows * cols), 28, 49, Size2::Small, p.dim, -1);
        let (aw, ah) = (276, 150);
        let cell = (aw / cols as i32).min(ah / rows as i32).max(1);
        let (x0, y0) = (24 + (aw - cell * cols as i32) / 2, 66 + (ah - cell * rows as i32) / 2);
        self.draw_grid_at(f, &s, x0, y0, cell, false);

        // Size: the presets as tiles, each with the shape of its grid, the current one lit.
        let cur = SIZES.iter().position(|&z| z == (rows, cols));
        let custom = if cur.is_none() { "  CUSTOM" } else { "" };
        kids_kit::text(f, &format!("SIZE  {rows} x {cols}{custom}"), 324, 45, Size2::Small, p.dim, -1);
        for (k, &(r, c)) in SIZES.iter().enumerate() {
            let (x, y, w, h) = tile_rect(k);
            let on = cur == Some(k);
            mm::cell(f, x, y, w, h, 5, if on { p.lit } else { p.plate_hi }, if on { kids_kit::blend(p.lit, p.bg, 0.35) } else { p.edge });
            let sc = (34.0 / c as f32).min(14.0 / r as f32);
            let (gw, gh) = (((c as f32 * sc).round() as i32).max(2), ((r as f32 * sc).round() as i32).max(2));
            let (gx, gy) = (x + (w - gw) / 2, y + 3 + (14 - gh) / 2);
            kids_kit::round_rect(f, gx, gy, gw, gh, 1, if on { p.bg } else { kids_kit::blend(p.plate, p.lit, 0.4) });
            kids_kit::text(f, &format!("{r}x{c}"), x + w / 2, y + 22, Size2::Small, if on { p.bg } else { p.ink }, 0);
        }

        for row in STEPPERS {
            self.draw_stepper(f, row);
        }

        // Follow hardware: a key, lit when on.
        let (x, y, w, h) = cell_rect(C_FOLLOW);
        let on = self.g.follows_device();
        mm::cell(f, x, y, w, h, 6, if on { p.lit } else { p.plate_hi }, if on { kids_kit::blend(p.lit, p.bg, 0.35) } else { p.edge });
        kids_kit::text(f, "FOLLOW HARDWARE", x + w / 2, y + 4, Size2::Small, if on { p.bg } else { p.ink }, 0);
        kids_kit::text(f, if on { "ON" } else { "OFF" }, x + w / 2, y + 19, Size2::Medium, if on { p.bg } else { p.ink }, 0);

        // Plays: which app holds the grid, with arrows to hand it on.
        let (x, y, w, h) = cell_rect(C_PLAYS);
        mm::cell(f, x, y, w, h, 6, p.plate, p.edge);
        for (bx, glyph) in [(x + 3, "<"), (x + w - 28, ">")] {
            mm::cell(f, bx, y + 3, 25, h - 6, 4, p.plate_hi, p.edge);
            kids_kit::text(f, glyph, bx + 12, y + 11, Size2::Medium, p.ink, 0);
        }
        kids_kit::text(f, "PLAYS", x + w / 2, y + 4, Size2::Small, p.dim, 0);
        kids_kit::text(f, &mm::fit(&self.text(C_PLAYS).1, w - 56, Size2::Medium), x + w / 2, y + 19, Size2::Medium, p.ink, 0);

        // Hardware: a lamp and what is plugged in.
        let (x, y, w, h) = cell_rect(C_HARDWARE);
        mm::cell(f, x, y, w, h, 6, p.plate, p.edge);
        kids_kit::circle(f, x + 18, y + h / 2, 6, if s.device.is_some() { HARDWARE } else { p.edge });
        kids_kit::text(f, "HARDWARE", x + 34, y + 3, Size2::Small, p.dim, -1);
        kids_kit::text(f, &mm::fit(&self.text(C_HARDWARE).1, w - 50, Size2::Medium), x + 34, y + 16, Size2::Medium, p.ink, -1);

        // The selected row, then the keys.
        let sel = self.list.selected.min(N_CONTROLS - 1);
        let (rx, ry, rw, rh) = cell_rect(sel);
        mm::focus(f, rx, ry, rw, rh, 6, p.accent);
        let (name, value) = self.text(sel);
        kids_kit::text(f, &mm::fit(&format!("{name}: {value}"), 616, Size2::Medium), 12, 324, Size2::Medium, p.ink, -1);
        kids_kit::text(f, "UP/DOWN: ROW   LEFT/RIGHT: VALUE   L1+SELECT: RESET   R1: BACK TO THE KEYS", 12, 343, Size2::Small, p.dim, -1);
    }
}

impl PlayHost for GridApp {
    fn kit_control_count(&self) -> usize {
        N_CONTROLS
    }
    fn kit_label(&self, i: usize) -> String {
        self.text(i).0
    }
    fn kit_value(&self, i: usize) -> String {
        self.text(i).1
    }
    /// Where a setting sits on its range (the slide's sliders and knobs; the old menu has its own shapes).
    fn kit_norm(&self, i: usize) -> Option<f32> {
        if self.slide.is_none() || i >= N_CONTROLS {
            return None;
        }
        Some(self.norm_of(i).0)
    }
    fn kit_stepped(&self, _i: usize) -> bool {
        true
    }
    fn kit_steps(&self, i: usize) -> usize {
        self.norm_of(i).1
    }
    fn kit_pads_play(&self, _layer: u8) -> bool {
        false
    }
    fn kit_edit(&mut self, i: usize, delta: i32) {
        self.control(i, delta);
    }
    fn kit_reset(&mut self, i: usize) {
        match i {
            C_SIZE | C_ROWS | C_COLS => self.set_size(grid_kit::DEFAULT_ROWS, grid_kit::DEFAULT_COLS),
            C_HW_X | C_HW_Y => self.g.set_offset(0, 0),
            C_PLAYS => {
                self.release_pads();
                self.g.clear_focus();
            }
            C_PADS_X | C_PADS_Y => {
                self.release_pads();
                self.win = (0, 0);
            }
            _ => {}
        }
    }
    fn kit_set_norm(&mut self, i: usize, v: f32) {
        self.set_norm(i, v);
    }
    fn kit_line(&self) -> String {
        let (rows, cols) = self.g.size();
        format!("{rows} x {cols} -> {}", self.g.focus().unwrap_or_else(|| "nothing".into()))
    }
    fn kit_pad_label(&self, _layer: u8, pad: usize) -> String {
        let (x, y) = self.pad_key(pad);
        format!("{},{}", x + 1, y + 1)
    }
    /// The LED under each pad, in the four colours a pad has.
    fn kit_pad_color(&self, _layer: u8, pad: usize, held: bool) -> PadColor {
        if held {
            return PadColor::Red;
        }
        let s = self.g.snapshot();
        let (x, y) = self.pad_key(pad);
        if x >= s.cols || y >= s.rows {
            return PadColor::Off;
        }
        match s.leds[y * s.cols + x] {
            0 => PadColor::Off,
            1..=5 => PadColor::Blue,
            6..=10 => PadColor::Green,
            _ => PadColor::Yellow,
        }
    }
}

impl App for GridApp {
    fn reset_row(&mut self, row: usize) -> bool {
        if self.slide.is_none() {
            return false;
        }
        let Some(label) = self.slint_rows().get(row).map(|r| r.0.trim().to_string()) else { return false };
        match (0..PlayHost::kit_control_count(self)).find(|&i| PlayHost::kit_label(self, i) == label) {
            Some(i) => {
                PlayHost::kit_reset(self, i);
                true
            }
            None => false,
        }
    }
    fn play_surface(&self) -> bool {
        true
    }
    fn wants_fullscreen(&self) -> bool {
        true
    }
    fn wide(&self) -> Option<&'static crate::ui_kit::pan::WideSpec> {
        self.slide.as_ref().map(|s| s.spec.wide)
    }
    fn wide_modal(&self) -> bool {
        self.slide.is_some()
    }
    fn platter(&self) -> Option<crate::platter::Motor> {
        self.slide.as_ref().map(|s| s.motor)
    }
    fn paint_window(&mut self, _view_x: i32, _w: i32, _h: i32) -> Vec<u8> {
        let live = self.slide_live();
        match self.slide.take() {
            Some(s) => {
                let out = self.slide_with(|h| s.paint(&*h, live));
                self.slide = Some(s);
                out
            }
            None => Vec::new(),
        }
    }
    /// A finger on HOME's plate presses keys (sliding across them presses each in turn) until it lifts; everything
    /// else is the slide's.
    fn slint_pointer_wide(&mut self, x: f32, y: f32, _view_x: f32) -> bool {
        if self.slide.is_none() {
            return false;
        }
        let lift = x < 0.0 || y < 0.0;
        if self.key_down {
            if lift {
                self.key_down = false;
                if let Some((kx, ky)) = self.pointer.take() {
                    self.g.press(kx, ky, false);
                }
            } else {
                self.plate_key(x, y);
            }
            return true;
        }
        if !lift && !self.slide_down && self.plate_key(x, y) {
            self.key_down = true;
            return true;
        }
        self.slide_down = !lift;
        match self.slide.take() {
            Some(mut s) => {
                let r = self.slide_with(|h| s.pointer(h, x, y));
                self.slide = Some(s);
                r
            }
            None => false,
        }
    }
    fn owns_shoulders(&self) -> bool {
        self.slide.is_some()
    }
    fn grid_mode_label(&self) -> Option<&'static str> {
        Some(self.kit.layer_label())
    }
    fn toggle_grid_mode(&mut self) {
        self.kit.next_layer();
    }
    fn grid_led_overlay(&self) -> [PadColor; 16] {
        self.kit.led_overlay(self)
    }
    fn on_exit(&mut self) {
        self.release_pads();
    }
    fn tick(&mut self, input: &Input) {
        if self.slide.is_some() {
            self.tick_slide(input);
            return;
        }
        let mut play = std::mem::take(&mut self.kit);
        let step = play.tick(self, input);
        self.kit = play;
        // The hardware may have resized the grid since last frame.
        self.clamp_window();
        if step.menu {
            let i = &step.input;
            self.list.navigate_input(i, N_CONTROLS, self.nav.get() as i32);
            let sel = self.list.selected.min(N_CONTROLS - 1);
            self.kit_edit(sel, i.knob2);
            if i.knob2_press {
                self.kit_reset(sel);
            }
            self.release_pads();
            return;
        }
        if step.native.is_none() {
            self.release_pads();
            return;
        }
        // The D-pad moves the pads' window a whole window at a time.
        if input.nav_x != 0 || input.navigation_steps != 0 {
            self.release_pads();
            self.move_window(input.nav_x * 4, input.navigation_steps * 4);
        }
        for pad in 0..16 {
            let down = step.input.grid[pad];
            if down != self.pads_down[pad] {
                let (x, y) = self.pad_key(pad);
                self.g.press(x, y, down);
                self.pads_down[pad] = down;
            }
        }
        if input.knob1_press {
            self.cycle_focus(1);
        }
    }
    /// A click or touch on the screen, in screen pixels; negative when it
    /// lets go. Sliding across keys presses each in turn.
    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        let up = |a: &mut Self| {
            if let Some((kx, ky)) = a.pointer.take() {
                a.g.press(kx, ky, false);
            }
        };
        if self.kit.menu {
            up(self);
            if x < 0.0 || y < 0.0 {
                self.menu_down = false;
            } else if !self.menu_down {
                self.menu_down = true;
                self.menu_tap(x, y);
            }
            return;
        }
        self.menu_down = false;
        if x < 0.0 || y < 0.0 {
            up(self);
            return;
        }
        let (rows, cols) = self.g.size();
        let (x0, y0, cell) = layout(rows, cols);
        let (kx, ky) = (((x - x0 as f32) / cell as f32).floor(), ((y - y0 as f32) / cell as f32).floor());
        if kx < 0.0 || ky < 0.0 || kx >= cols as f32 || ky >= rows as f32 {
            up(self);
            return;
        }
        let key = (kx as usize, ky as usize);
        if self.pointer != Some(key) {
            up(self);
            self.g.press(key.0, key.1, true);
            self.pointer = Some(key);
        }
    }
    fn draw(&mut self, f: &mut FrameBuffer) {
        f.clear(BG).ok();
        if self.kit.menu {
            self.draw_menu(f);
            return;
        }
        let s = self.g.snapshot();
        let title = MonoTextStyle::new(&SPLEEN_8X16, INK);
        let small = MonoTextStyle::new(&SPLEEN_6X12, DIM);
        Text::new(&format!("GRID {} x {}", s.rows, s.cols), Point::new(SIDE, 18), title).draw(f).ok();
        let plays = format!("plays: {}", s.focus.as_deref().unwrap_or("nothing yet"));
        Text::new(&plays, Point::new(200, 18), title).draw(f).ok();
        // What the app holding the grid says about its use of it (for
        // Teletype: which keys do what, or that the scene draws its own).
        if let Some(h) = &s.hint {
            Text::new(&h.chars().take(100).collect::<String>(), Point::new(SIDE, HEIGHT as i32 - 20), MonoTextStyle::new(&SPLEEN_6X12, INK)).draw(f).ok();
        }
        let hw = match &s.device {
            Some(d) => format!("{} ({} x {})", d.kind, d.rows, d.cols),
            None => "no hardware".into(),
        };
        let hw_x = WIDTH as i32 - SIDE - 8 * hw.chars().count() as i32;
        Text::new(&hw, Point::new(hw_x, 18), MonoTextStyle::new(&SPLEEN_8X16, if s.device.is_some() { HARDWARE } else { DIM })).draw(f).ok();
        self.draw_grid(f, &s);
        Text::new("pads: the blue window   D-pad: move it   SELECT: next app   R1: size", Point::new(SIDE, HEIGHT as i32 - 6), small).draw(f).ok();
    }
    fn slint_extra(&mut self) -> SlintExtra {
        if self.slide.is_some() {
            return match crate::ui_kit::pan::rest_picture(self, 0) {
                Some(e) => SlintExtra::Screen(e),
                None => SlintExtra::None,
            };
        }
        let mut fb = FrameBuffer::new();
        self.draw(&mut fb);
        kids_kit::screen_extra(&fb)
    }
    fn slint_row_shapes(&self) -> Vec<crate::app::RowShape> {
        use crate::app::Range;
        // Ranges that depend on the grid as it is now: the hardware's window sits anywhere on it, the pads' window is four wide.
        let (rows, cols) = self.g.size();
        let ranges = [
            Range::new("Rows", 1.0, grid_kit::MAX_ROWS as f32, 1.0),
            Range::new("Columns", 1.0, grid_kit::MAX_COLS as f32, 1.0),
            Range::new("Hardware column", 1.0, cols as f32, 1.0),
            Range::new("Hardware row", 1.0, rows as f32, 1.0),
            Range::new("Pads column", 1.0, cols.saturating_sub(3).max(1) as f32, 1.0),
            Range::new("Pads row", 1.0, rows.saturating_sub(3).max(1) as f32, 1.0),
        ];
        crate::app::play_kit::shapes_of_ranged(self, &self.slint_rows(), &ranges)
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        self.rows()
    }
    fn slint_selected(&self) -> usize {
        self.list.selected
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(GridApp::new(grid_kit::grid(), ctx.named("nav_speed")))
}

/// A fresh app with its slide up on a grid of its own (one client, "Seq"), for the slide's tests.
#[cfg(test)]
pub fn slide_test_app() -> (GridApp, Arc<Grid>) {
    let g = Arc::new(Grid::new());
    g.register("Seq");
    (GridApp::new(Arc::clone(&g), Arc::new(AtomicF32::new(3.0))), g)
}

/// The name of setting `i` (the slide's tests check their indices against it).
#[cfg(test)]
pub fn control_name(i: usize, a: &GridApp) -> String {
    a.text(i).0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::grid_kit::{Key, Leds};

    fn app() -> (GridApp, Arc<Grid>) {
        let g = Arc::new(Grid::new());
        g.register("Seq");
        let mut a = GridApp::new(Arc::clone(&g), Arc::new(AtomicF32::new(3.0)));
        a.slide = None; // these tests drive the old full screen and menu; the slide has its own tests
        (a, g)
    }

    /// The screen pixel at the middle of key (x, y).
    fn key_center(g: &Grid, x: usize, y: usize) -> (f32, f32) {
        let (rows, cols) = g.size();
        let (x0, y0, cell) = layout(rows, cols);
        ((x0 + x as i32 * cell + cell / 2) as f32, (y0 + y as i32 * cell + cell / 2) as f32)
    }

    #[test]
    fn a_click_on_the_screen_presses_that_key_and_letting_go_releases_it() {
        let (mut a, g) = app();
        let (px, py) = key_center(&g, 13, 6);
        a.slint_pointer_pick(px, py);
        a.slint_pointer_pick(px + 1.0, py); // same key: no second press
        a.slint_pointer_pick(-1.0, -1.0);
        assert_eq!(g.keys("Seq"), vec![Key { x: 13, y: 6, down: true }, Key { x: 13, y: 6, down: false }]);
        // Clicks between the grid and the screen edge press nothing.
        a.slint_pointer_pick(1.0, 1.0);
        assert!(g.keys("Seq").is_empty());
    }

    #[test]
    fn the_pads_press_a_window_the_dpad_moves_a_window_at_a_time() {
        let (mut a, g) = app();
        a.tick(&Input { nav_x: 1, navigation_steps: 1, ..Default::default() });
        assert_eq!(a.win, (4, 4));
        a.tick(&Input { nav_x: 9, ..Default::default() });
        assert_eq!(a.win, (12, 4), "kept on the 16 x 8 grid");
        // Pad 6 is the second row's second pad.
        a.tick(&Input { grid: std::array::from_fn(|i| i == 5), ..Default::default() });
        a.tick(&Input::default());
        assert_eq!(g.keys("Seq"), vec![Key { x: 13, y: 5, down: true }, Key { x: 13, y: 5, down: false }]);
    }

    #[test]
    fn the_size_steps_through_presets_up_to_64_by_128_or_any_size_by_hand() {
        let (mut a, g) = app();
        assert_eq!(g.size(), (8, 16));
        a.control(C_SIZE, 1);
        assert_eq!(g.size(), (16, 16));
        for _ in 0..10 {
            a.control(C_SIZE, 1);
        }
        assert_eq!(g.size(), (64, 128));
        a.control(C_ROWS, -3);
        assert_eq!(g.size(), (61, 128));
        assert!(a.text(C_SIZE).1.contains("custom"));
        a.control(C_SIZE, -1);
        assert_eq!(g.size(), (64, 64), "the next preset down by size");
        a.kit_reset(C_SIZE);
        assert_eq!(g.size(), (8, 16));
    }

    #[test]
    fn menu_taps_pick_a_size_tile_and_step_a_row_once_per_touch() {
        let (mut a, g) = app();
        a.kit.menu = true;
        let (x, y, w, h) = tile_rect(2);
        let tap = |a: &mut GridApp, x: i32, y: i32| {
            a.slint_pointer_pick(x as f32, y as f32);
            a.slint_pointer_pick(x as f32 + 1.0, y as f32); // the same touch moving: no second action
            a.slint_pointer_pick(-1.0, -1.0);
        };
        tap(&mut a, x + w / 2, y + h / 2);
        assert_eq!(g.size(), SIZES[2]);
        assert_eq!(a.list.selected, C_SIZE);
        let (x, y, w, h) = cell_rect(C_COLS);
        tap(&mut a, x + w - 10, y + h / 2);
        assert_eq!(g.size(), (16, 17), "+ on Columns");
        assert_eq!(a.list.selected, C_COLS);
        tap(&mut a, x + 10, y + h / 2);
        assert_eq!(g.size(), (16, 16), "- on Columns");
        let (x, y, w, h) = cell_rect(C_FOLLOW);
        assert!(g.follows_device());
        tap(&mut a, x + w / 2, y + h / 2);
        assert!(!g.follows_device(), "the key toggles Follow hardware");
        tap(&mut a, 1, 1); // outside every cell: nothing changes
        assert_eq!(a.list.selected, C_FOLLOW);
    }

    #[test]
    fn every_menu_row_has_a_cell_and_a_zone_of_at_least_29_pixels() {
        let (a, _) = app();
        let hits = a.menu_hits();
        for row in 0..N_CONTROLS {
            let (x, y, w, h) = cell_rect(row);
            assert!(w >= 29 && h >= 29, "row {row}: {w} x {h}");
            assert!(hits.iter().any(|z| z.row == row), "row {row} has a touch zone");
            assert!(x >= 0 && y >= 0 && x + w <= WIDTH as i32 && y + h <= HEIGHT as i32, "row {row} is on the frame");
        }
        for z in &hits {
            assert!(z.w >= 29 && z.h >= 29, "zone {z:?} is a finger wide");
        }
    }

    #[test]
    fn the_menu_text_reads_at_4_5_to_1() {
        for (name, fg, bg) in MENU.text_pairs() {
            let c = mm::contrast(fg, bg);
            assert!(c >= 4.5, "{name}: {c:.2}");
        }
        // The lit size tile and the lit Follow key carry dark text.
        assert!(mm::contrast(BG, KEY_FULL) >= 4.5);
    }

    #[test]
    fn the_menu_draws_a_lit_tile_for_the_current_size_and_the_live_keys() {
        let (mut a, g) = app();
        a.kit.menu = true;
        let mut l = Leds::new(8, 16);
        l.set(0, 0, 15);
        g.show("Seq", &l);
        let mut fb = FrameBuffer::new();
        a.draw(&mut fb);
        let px = |x: i32, y: i32| fb.buffer()[(y as usize) * WIDTH + x as usize];
        let wide = |c: Rgb565| (((c.r() as u32) << 3) << 16) | (((c.g() as u32) << 2) << 8) | ((c.b() as u32) << 3);
        let (tx, ty, _, _) = tile_rect(1); // 8 x 16 is the current size
        assert_eq!(px(tx + 3, ty + 20), wide(KEY_FULL), "the current size's tile is lit");
        let (ox, oy, _, _) = tile_rect(0);
        assert_ne!(px(ox + 3, oy + 20), wide(KEY_FULL));
        assert!(matches!(a.slint_extra(), SlintExtra::Screen(_)));
    }

    #[test]
    fn select_hands_the_grid_to_the_next_app() {
        let (mut a, g) = app();
        g.register("Teletype");
        a.tick(&Input { knob1_press: true, ..Default::default() });
        assert_eq!(g.focus().as_deref(), Some("Teletype"));
        a.control(C_PLAYS, 1);
        assert_eq!(g.focus().as_deref(), Some("Seq"));
    }

    #[test]
    fn lit_keys_draw_brighter_at_every_size() {
        let (mut a, g) = app();
        for (rows, cols) in [(8, 16), (64, 128), (1, 1), (37, 101)] {
            g.set_size(rows, cols);
            let mut l = Leds::new(rows, cols);
            l.set(0, 0, 15);
            g.show("Seq", &l);
            let mut fb = FrameBuffer::new();
            a.draw(&mut fb);
            let (x0, y0, cell) = layout(rows, cols);
            let px = |x: i32, y: i32| fb.buffer()[(y as usize) * WIDTH + x as usize];
            let lit = px(x0 + cell / 2 - (cell > 1) as i32, y0 + cell / 2 - (cell > 1) as i32);
            assert_ne!(lit, px(2, HEIGHT as i32 / 2), "{rows} x {cols}: the lit key shows");
            if cols > 1 {
                assert_ne!(lit, px(x0 + cell + cell / 2 - (cell > 1) as i32, y0 + cell / 2 - (cell > 1) as i32), "{rows} x {cols}: brighter than an unlit key");
            }
        }
        assert!(matches!(a.slint_extra(), SlintExtra::Screen(_)));
    }
}
