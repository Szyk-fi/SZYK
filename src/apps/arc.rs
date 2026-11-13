//! Arc: the on-screen monome arc.
//!
//! Shows the shared arc (`arc_kit`) full screen, four (or two) rings of 64
//! LEDs at their levels, and plays it: drag around a ring with the mouse (or
//! a finger) to turn it, a full circle being 1024 steps like the hardware's;
//! click inside a ring to push it. Knob 1 turns the selected ring and knob 2
//! the next one (the D-pad's up/down picks which); the pads push and turn
//! rings: the top row pushes rings 1-4, the second row turns them
//! anticlockwise and the third clockwise while held. Whatever app holds the
//! arc (a norns script, for now) gets the turns and draws the rings, here and
//! on a real monome arc at once.
//!
//! The menu (R1) sets two or four encoders (or Follow hardware), which app
//! plays the arc (SELECT does that too) and how many steps a knob click or a
//! held pad turns.

use crate::{
    app::play_kit::{KitConfig, Layer, PlayHost, PlayKit, Routes},
    app::{App, Input, SlintExtra},
    display::{FrameBuffer, HEIGHT, WIDTH},
    led_output::PadColor,
    paramlist::ParamList,
    spleen_fonts::{SPLEEN_6X12, SPLEEN_8X16},
    util::AtomicF32,
};
use super::arc_kit::{self, ArcHub, Snapshot, LEDS};
use super::kids_kit::{self, Size2};
use super::monome_menu::{self as mm, Act, Hit, Pal};
use embedded_graphics::{mono_font::MonoTextStyle, pixelcolor::Rgb565, prelude::*, primitives::{Circle, PrimitiveStyle}, text::Text};
use std::f32::consts::TAU;
use std::sync::Arc;

#[cfg(test)]
const APP_NAME: &str = "Arc";
const PAGE: u8 = 0;

// Own palette: anodised aluminium, warm-white LEDs.
const BG: Rgb565 = Rgb565::new(1, 3, 4);
const LED_OFF: Rgb565 = Rgb565::new(2, 7, 10);
const LED_FULL: Rgb565 = Rgb565::new(14, 58, 31);
const INK: Rgb565 = Rgb565::new(22, 44, 20);
const DIM: Rgb565 = Rgb565::new(11, 22, 10);
const SELECTED: Rgb565 = Rgb565::new(8, 46, 31);
const HARDWARE: Rgb565 = Rgb565::new(31, 34, 4);
const HELD: Rgb565 = Rgb565::new(10, 52, 31);

/// Steps in a full turn, as a real arc counts them.
#[allow(dead_code)] // not used by the main binary
const STEPS_PER_TURN: f32 = 1024.0;

const C_ENCODERS: usize = 0;
const C_FOLLOW: usize = 1;
const C_PLAYS: usize = 2;
const C_HARDWARE: usize = 3;
const C_STEP: usize = 4;
const N_CONTROLS: usize = 5;

const TOP: i32 = 26;
const BOTTOM: i32 = HEIGHT as i32 - 20;

/// Ring `n` of `count`: centre and radius in pixels.
fn ring_at(n: usize, count: usize) -> (f32, f32, f32) {
    let count = count.max(1);
    let w = WIDTH as f32 / count as f32;
    let h = (BOTTOM - TOP) as f32;
    let r = (w.min(h) * 0.5 - 14.0).max(8.0);
    (w * (n as f32 + 0.5), TOP as f32 + h * 0.5, r)
}

/// LED `i`'s position: LED 0 at the top, going clockwise.
fn led_at(cx: f32, cy: f32, r: f32, i: usize) -> (f32, f32) {
    let a = i as f32 / LEDS as f32 * TAU;
    (cx + r * a.sin(), cy - r * a.cos())
}

fn level_color(l: u8) -> Rgb565 {
    let t = (l.min(15) as f32 / 15.0).sqrt();
    let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
    Rgb565::new(mix(LED_OFF.r(), LED_FULL.r()), mix(LED_OFF.g(), LED_FULL.g()), mix(LED_OFF.b(), LED_FULL.b()))
}

fn onoff(b: bool) -> String {
    if b { "On" } else { "Off" }.into()
}

/// What the pointer is doing.
#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(dead_code)] // not used by the main binary
enum Pointer {
    /// Turning ring `n`: the angle last seen and the part-step left over.
    Turn { n: usize, angle: f32, rest: f32 },
    /// Holding ring `n`'s push.
    Push(usize),
}

pub struct ArcApp {
    a: Arc<ArcHub>,
    kit: PlayKit,
    list: ParamList,
    nav: Arc<AtomicF32>,
    /// The ring knob 1 turns (knob 2 turns the next).
    sel: usize,
    /// Steps per knob click or held-pad frame.
    step: i32,
    pads_down: [bool; 16],
    pointer: Option<Pointer>,
    /// A finger is down on the menu (one tap acts once, however many pointer events it sends).
    menu_down: bool,
}

fn kit_config() -> KitConfig {
    KitConfig {
        app_id: "arc",
        layers: vec![Layer::Native(PAGE, "ARC")],
        hero: Vec::new(),
        browse: None,
        routes: Routes { stick_x: None, stick_y: None, hand_l: None, hand_r: None },
        throws: Vec::new(),
        midi_to_pads: false,
        own_expression: true,
    }
}

#[allow(dead_code)] // not used by the main binary
impl ArcApp {
    pub fn new(a: Arc<ArcHub>, nav: Arc<AtomicF32>) -> Self {
        Self { a, kit: PlayKit::new(kit_config(), !cfg!(test)), list: ParamList::new(), nav, sel: 0, step: 8, pads_down: [false; 16], pointer: None, menu_down: false }
    }

    /// The next app (or previous) that can play the arc.
    fn cycle_focus(&mut self, d: i32) {
        let clients = self.a.clients();
        if clients.is_empty() {
            return;
        }
        self.release();
        let cur = self.a.focus().and_then(|f| clients.iter().position(|c| *c == f)).unwrap_or(0);
        let n = clients.len() as i32;
        self.a.set_focus(&clients[(((cur as i32 + d) % n + n) % n) as usize]);
    }

    /// Lets go of every push the pads and pointer hold.
    fn release(&mut self) {
        for n in 0..arc_kit::MAX_ENCODERS {
            if self.pads_down[n] {
                self.a.key(n, false);
            }
        }
        self.pads_down = [false; 16];
        if let Some(Pointer::Push(n)) = self.pointer.take() {
            self.a.key(n, false);
        }
    }

    fn text(&self, i: usize) -> (String, String) {
        match i {
            C_ENCODERS => ("Encoders".into(), self.a.encoders().to_string()),
            C_FOLLOW => ("Follow hardware".into(), onoff(self.a.follows_device())),
            C_PLAYS => ("Plays".into(), self.a.focus().unwrap_or_else(|| "nothing yet".into())),
            C_HARDWARE => ("Hardware".into(), match self.a.device() {
                Some(d) => format!("{} {} ({} encoders)", d.kind, d.id, d.encoders),
                None => "none: plug in an arc".into(),
            }),
            C_STEP => ("Steps per click".into(), self.step.to_string()),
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
        match i {
            C_ENCODERS => {
                self.release();
                self.a.set_encoders(if d > 0 { 4 } else { 2 });
                self.sel = self.sel.min(self.a.encoders() - 1);
            }
            C_FOLLOW => {
                self.release();
                self.a.set_follow(d > 0);
                self.sel = self.sel.min(self.a.encoders() - 1);
            }
            C_PLAYS => self.cycle_focus(d.signum()),
            C_STEP => self.step = (self.step + d).clamp(1, 64),
            _ => {}
        }
    }

    /// The ring under a screen point, and where on it: the angle from the
    /// top (clockwise, radians) and whether it's inside the LEDs.
    fn hit(&self, x: f32, y: f32) -> Option<(usize, f32, bool)> {
        let count = self.a.encoders();
        for n in 0..count {
            let (cx, cy, r) = ring_at(n, count);
            let (dx, dy) = (x - cx, y - cy);
            let dist = (dx * dx + dy * dy).sqrt();
            if dist <= r + 14.0 {
                return Some((n, dx.atan2(-dy).rem_euclid(TAU), dist < r * 0.55));
            }
        }
        None
    }

    fn draw_rings(&self, f: &mut FrameBuffer, s: &Snapshot) {
        for n in 0..s.encoders {
            let (cx, cy, r) = ring_at(n, s.encoders);
            let dot = if r > 60.0 { 7 } else { 5 };
            // The anodised disc the ring is cut into, a groove under the LEDs, and the knob's collar.
            kids_kit::circle(f, cx as i32, cy as i32, r as i32 + 8, Rgb565::new(2, 5, 7));
            kids_kit::ring(f, cx as i32, cy as i32, r as i32 + 8, 1, Rgb565::new(10, 26, 30));
            kids_kit::ring(f, cx as i32, cy as i32, r as i32, 6, Rgb565::new(0, 2, 3));
            for i in 0..LEDS {
                let (x, y) = led_at(cx, cy, r, i);
                let c = level_color(s.leds[n][i]);
                kids_kit::circle(f, x as i32, y as i32, dot / 2 + 1, c);
            }
            // The knob in the middle: lit while pushed, outlined when a
            // knob turns it.
            let knob = (r * 0.5) as u32 * 2;
            let centre = Point::new(cx as i32, cy as i32);
            let fill = if s.held[n] { HELD } else { BG };
            Circle::with_center(centre, knob).into_styled(PrimitiveStyle::with_fill(fill)).draw(f).ok();
            let pair = n == self.sel || (s.encoders > 1 && n == (self.sel + 1) % s.encoders);
            Circle::with_center(centre, knob).into_styled(PrimitiveStyle::with_stroke(if pair { SELECTED } else { DIM }, 2)).draw(f).ok();
            let label = MonoTextStyle::new(&SPLEEN_8X16, if pair { SELECTED } else { DIM });
            Text::new(&(n + 1).to_string(), Point::new(cx as i32 - 4, cy as i32 + 5), label).draw(f).ok();
        }
    }
}

// ---- the menu: one gauge ring per row over the live rings (frame pixels, 640 x 360) ----

const MENU: Pal = Pal {
    bg: BG,
    plate: Rgb565::new(2, 6, 9),
    plate_hi: Rgb565::new(3, 10, 14),
    edge: Rgb565::new(6, 18, 24),
    ink: INK,
    dim: Rgb565::new(17, 36, 24),
    accent: SELECTED,
    lit: LED_FULL,
};

/// The gauge tile of menu row `row`: five across.
fn tile_rect(row: usize) -> (i32, i32, i32, i32) {
    (12 + row as i32 * 124, 44, 120, 182)
}

/// The two step buttons at the foot of a tile.
fn buttons(row: usize) -> [(i32, i32, i32, i32); 2] {
    let (x, y, w, h) = tile_rect(row);
    [(x + 6, y + h - 36, 52, 32), (x + w - 58, y + h - 36, 52, 32)]
}

impl ArcApp {
    /// Every touch zone of the menu, from the same rectangles the drawing uses.
    fn menu_hits(&self) -> Vec<Hit> {
        let mut h = Vec::new();
        for row in 0..N_CONTROLS {
            let (x, y, w, t) = tile_rect(row);
            h.push(Hit::new(x, y, w, t, row, Act::Select));
            if row != C_HARDWARE {
                let [(ax, ay, aw, ah), (bx, by, bw, bh)] = buttons(row);
                h.push(Hit::new(ax, ay, aw, ah, row, Act::Step(-1)));
                h.push(Hit::new(bx, by, bw, bh, row, Act::Step(1)));
            }
        }
        h
    }

    /// A tap on the menu, in frame pixels: selects the row under it and does what the zone says.
    fn menu_tap(&mut self, x: f32, y: f32) {
        let Some(h) = mm::hit_at(&self.menu_hits(), x, y) else { return };
        self.list.selected = h.row;
        match h.act {
            Act::Step(d) => self.control(h.row, d),
            Act::Reset => self.kit_reset(h.row),
            Act::Select | Act::Preset(_) => {}
        }
    }

    fn draw_menu(&mut self, f: &mut FrameBuffer) {
        let p = &MENU;
        let s = self.a.snapshot();
        kids_kit::text(f, "ARC", 12, 4, Size2::Large, p.ink, -1);
        kids_kit::text(f, "ENCODERS, HARDWARE AND STEPS", 76, 10, Size2::Medium, p.dim, -1);
        kids_kit::text(f, "R1: THE RINGS", 628, 10, Size2::Medium, p.dim, 1);
        let clients = self.a.clients();
        let at = s.focus.as_ref().and_then(|c| clients.iter().position(|k| k == c));

        // One gauge per row: a ring of LEDs lit to where the value sits on its own scale.
        for row in 0..N_CONTROLS {
            let (x, y, w, h) = tile_rect(row);
            let (name, value) = self.text(row);
            let (frac, center, caption) = match row {
                C_ENCODERS => (s.encoders as f32 / arc_kit::MAX_ENCODERS as f32, s.encoders.to_string(), "RINGS ON THE ARC"),
                C_FOLLOW => {
                    let on = self.a.follows_device();
                    (if on { 1.0 } else { 0.0 }, if on { "ON" } else { "OFF" }.to_string(), if on { "SIZE FROM THE ARC" } else { "SET BY HAND" })
                }
                C_PLAYS => (at.map_or(0.0, |k| (k + 1) as f32 / clients.len() as f32), clients.len().to_string(), if clients.len() == 1 { "1 APP CAN PLAY" } else { "APPS CAN PLAY" }),
                C_HARDWARE => (if s.device.is_some() { 1.0 } else { 0.0 }, if s.device.is_some() { "OK" } else { "--" }.to_string(), ""),
                _ => (self.step as f32 / 64.0, self.step.to_string(), "PER CLICK OR PAD"),
            };
            mm::cell(f, x, y, w, h, 8, p.plate, p.edge);
            kids_kit::text(f, &name.to_uppercase(), x + w / 2, y + 6, Size2::Small, p.dim, 0);
            let (cx, cy) = (x + w / 2, y + 62);
            mm::led_ring(f, cx, cy, 34.0, frac, 48, 2, p.lit, p.edge);
            kids_kit::circle(f, cx, cy, 24, p.plate_hi);
            kids_kit::ring(f, cx, cy, 24, 1, p.edge);
            if center.chars().count() <= 2 {
                kids_kit::text(f, &center, cx, cy - 16, Size2::Large, p.ink, 0);
            } else {
                kids_kit::text(f, &center, cx, cy - 8, Size2::Medium, p.ink, 0);
            }
            if row == C_HARDWARE {
                // A long name wraps onto two small lines.
                kids_kit::paragraph(f, &mm::fit(&value, 216, Size2::Small), x + 6, y + 104, w - 12, Size2::Small, p.ink);
            } else if value.eq_ignore_ascii_case(&center) {
                // The ring already says the value: the caption takes the room.
                kids_kit::text(f, caption, cx, y + 112, Size2::Small, p.ink, 0);
            } else {
                kids_kit::text(f, caption, cx, y + 98, Size2::Small, p.dim, 0);
                kids_kit::text(f, &mm::fit(&value, w - 8, Size2::Medium), cx, y + 116, Size2::Medium, p.ink, 0);
            }
            if row != C_HARDWARE {
                for (b, &(bx, by, bw, bh)) in buttons(row).iter().enumerate() {
                    if row == C_PLAYS {
                        mm::cell(f, bx, by, bw, bh, 5, p.plate_hi, p.edge);
                        kids_kit::text(f, if b == 0 { "<" } else { ">" }, bx + bw / 2, by + 8, Size2::Medium, p.ink, 0);
                    } else {
                        mm::step_button(f, bx, by, bw, bh, b == 1, p);
                    }
                }
            }
        }

        // The live arc: the rings as the arc shows them now.
        mm::cell(f, 12, 234, 616, 86, 8, p.plate, p.edge);
        kids_kit::text(f, "LIVE", 20, 262, Size2::Small, p.dim, -1);
        kids_kit::text(f, "ARC", 20, 276, Size2::Small, p.dim, -1);
        for n in 0..s.encoders {
            let cx = 12 + 616 * (2 * n as i32 + 1) / (2 * s.encoders as i32);
            let cy = 277;
            for i in 0..LEDS {
                let (x, y) = led_at(cx as f32, cy as f32, 32.0, i);
                kids_kit::circle(f, x.round() as i32, y.round() as i32, if s.leds[n][i] > 0 { 2 } else { 1 }, if s.leds[n][i] > 0 { level_color(s.leds[n][i]) } else { p.edge });
            }
            kids_kit::circle(f, cx, cy, 15, if s.held[n] { HELD } else { p.plate_hi });
            kids_kit::ring(f, cx, cy, 15, 1, p.edge);
            kids_kit::text(f, &(n + 1).to_string(), cx, cy - 8, Size2::Medium, p.ink, 0);
        }

        // The selected row, then the keys.
        let sel = self.list.selected.min(N_CONTROLS - 1);
        let (rx, ry, rw, rh) = tile_rect(sel);
        mm::focus(f, rx, ry, rw, rh, 8, p.accent);
        let (name, value) = self.text(sel);
        kids_kit::text(f, &mm::fit(&format!("{name}: {value}"), 616, Size2::Medium), 12, 324, Size2::Medium, p.ink, -1);
        kids_kit::text(f, "UP/DOWN: ROW   LEFT/RIGHT: VALUE   PRESS KNOB: RESET   R1: BACK TO THE RINGS", 12, 343, Size2::Small, p.dim, -1);
    }
}

impl PlayHost for ArcApp {
    fn kit_control_count(&self) -> usize {
        N_CONTROLS
    }
    fn kit_label(&self, i: usize) -> String {
        self.text(i).0
    }
    fn kit_value(&self, i: usize) -> String {
        self.text(i).1
    }
    fn kit_norm(&self, _i: usize) -> Option<f32> {
        None
    }
    fn kit_stepped(&self, _i: usize) -> bool {
        true
    }
    fn kit_pads_play(&self, _layer: u8) -> bool {
        false
    }
    fn kit_edit(&mut self, i: usize, delta: i32) {
        self.control(i, delta);
    }
    fn kit_reset(&mut self, i: usize) {
        match i {
            C_ENCODERS => self.control(C_ENCODERS, 1),
            C_STEP => self.step = 8,
            _ => {}
        }
    }
    fn kit_set_norm(&mut self, _i: usize, _v: f32) {}
    fn kit_line(&self) -> String {
        format!("arc {} -> {}", self.a.encoders(), self.a.focus().unwrap_or_else(|| "nothing".into()))
    }
    fn kit_pad_label(&self, _layer: u8, pad: usize) -> String {
        let n = pad % 4 + 1;
        match pad / 4 {
            0 => format!("push {n}"),
            1 => format!("{n} <"),
            2 => format!("{n} >"),
            _ => String::new(),
        }
    }
    fn kit_pad_color(&self, _layer: u8, pad: usize, held: bool) -> PadColor {
        if pad / 4 >= 3 || pad % 4 >= self.a.encoders() {
            return PadColor::Off;
        }
        if held {
            PadColor::Red
        } else if pad / 4 == 0 {
            PadColor::Yellow
        } else {
            PadColor::Blue
        }
    }
}

impl App for ArcApp {
    fn play_surface(&self) -> bool {
        true
    }
    fn wants_fullscreen(&self) -> bool {
        true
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
        self.release();
    }
    fn tick(&mut self, input: &Input) {
        let mut play = std::mem::take(&mut self.kit);
        let step = play.tick(self, input);
        self.kit = play;
        let count = self.a.encoders();
        self.sel = self.sel.min(count - 1);
        if step.menu {
            let i = &step.input;
            self.list.navigate_input(i, N_CONTROLS, self.nav.get() as i32);
            let sel = self.list.selected.min(N_CONTROLS - 1);
            self.kit_edit(sel, i.knob2);
            if i.knob2_press {
                self.kit_reset(sel);
            }
            self.release();
            return;
        }
        if step.native.is_none() {
            self.release();
            return;
        }
        if input.navigation_steps != 0 {
            self.sel = (self.sel as i32 + input.navigation_steps).rem_euclid(count as i32) as usize;
        }
        // Raw knobs: the kit would turn a dial with them.
        self.a.turn(self.sel, input.knob1 * self.step);
        if count > 1 {
            self.a.turn((self.sel + 1) % count, input.knob2 * self.step);
        }
        for pad in 0..16 {
            let down = step.input.grid[pad];
            let n = pad % 4;
            if n < count {
                match pad / 4 {
                    0 if down != self.pads_down[pad] => self.a.key(n, down),
                    1 if down => self.a.turn(n, -self.step),
                    2 if down => self.a.turn(n, self.step),
                    _ => {}
                }
            }
            self.pads_down[pad] = down;
        }
        if input.knob1_press {
            self.cycle_focus(1);
        }
    }
    /// A click or touch, in screen pixels; negative when it lets go.
    /// Dragging round a ring turns it; inside the LEDs pushes it.
    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        if self.kit.menu {
            if let Some(Pointer::Push(n)) = self.pointer.take() {
                self.a.key(n, false);
            }
            self.pointer = None;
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
            if let Some(Pointer::Push(n)) = self.pointer.take() {
                self.a.key(n, false);
            }
            self.pointer = None;
            return;
        }
        match self.pointer {
            None => match self.hit(x, y) {
                Some((n, _, true)) => {
                    self.a.key(n, true);
                    self.pointer = Some(Pointer::Push(n));
                }
                Some((n, angle, false)) => self.pointer = Some(Pointer::Turn { n, angle, rest: 0.0 }),
                None => {}
            },
            Some(Pointer::Turn { n, angle, rest }) => {
                let (cx, cy, _) = ring_at(n, self.a.encoders());
                let now = (x - cx).atan2(-(y - cy)).rem_euclid(TAU);
                // The short way round, so crossing the top isn't a whole turn.
                let mut d = now - angle;
                if d > TAU / 2.0 {
                    d -= TAU;
                } else if d < -TAU / 2.0 {
                    d += TAU;
                }
                let steps = d / TAU * STEPS_PER_TURN + rest;
                let whole = steps.trunc();
                self.a.turn(n, whole as i32);
                self.pointer = Some(Pointer::Turn { n, angle: now, rest: steps - whole });
            }
            Some(Pointer::Push(_)) => {}
        }
    }
    fn draw(&mut self, f: &mut FrameBuffer) {
        f.clear(BG).ok();
        if self.kit.menu {
            self.draw_menu(f);
            return;
        }
        let s = self.a.snapshot();
        let title = MonoTextStyle::new(&SPLEEN_8X16, INK);
        let small = MonoTextStyle::new(&SPLEEN_6X12, DIM);
        Text::new(&format!("ARC {}", s.encoders), Point::new(8, 18), title).draw(f).ok();
        let plays = format!("plays: {}", s.focus.as_deref().unwrap_or("nothing yet"));
        Text::new(&plays, Point::new(200, 18), title).draw(f).ok();
        let hw = match &s.device {
            Some(d) => format!("{} ({})", d.kind, d.id),
            None => "no hardware".into(),
        };
        let hw_x = WIDTH as i32 - 8 - 8 * hw.chars().count() as i32;
        Text::new(&hw, Point::new(hw_x, 18), MonoTextStyle::new(&SPLEEN_8X16, if s.device.is_some() { HARDWARE } else { DIM })).draw(f).ok();
        self.draw_rings(f, &s);
        Text::new("drag a ring: turn   click its middle: push   knobs: the blue pair   SELECT: next app", Point::new(8, HEIGHT as i32 - 6), small).draw(f).ok();
    }
    fn slint_extra(&mut self) -> SlintExtra {
        let mut fb = FrameBuffer::new();
        self.draw(&mut fb);
        kids_kit::screen_extra(&fb)
    }
    fn slint_row_shapes(&self) -> Vec<crate::app::RowShape> {
        crate::app::play_kit::shapes_of_ranged(self, &self.slint_rows(), ROW_RANGES)
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        self.rows()
    }
    fn slint_selected(&self) -> usize {
        self.list.selected
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(ArcApp::new(arc_kit::arc(), ctx.named("nav_speed")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::arc_kit::Event;

    fn app() -> (ArcApp, Arc<ArcHub>) {
        let a = Arc::new(ArcHub::new());
        a.register("Script");
        (ArcApp::new(Arc::clone(&a), Arc::new(AtomicF32::new(3.0))), a)
    }

    #[test]
    fn menu_taps_step_the_gauges_and_select_a_row_once_per_touch() {
        let (mut app, a) = app();
        app.kit.menu = true;
        let tap = |app: &mut ArcApp, x: i32, y: i32| {
            app.slint_pointer_pick(x as f32, y as f32);
            app.slint_pointer_pick(x as f32 + 1.0, y as f32);
            app.slint_pointer_pick(-1.0, -1.0);
        };
        let [minus, plus] = buttons(C_ENCODERS);
        tap(&mut app, minus.0 + minus.2 / 2, minus.1 + minus.3 / 2);
        assert_eq!(a.encoders(), 2);
        assert_eq!(app.list.selected, C_ENCODERS);
        tap(&mut app, plus.0 + plus.2 / 2, plus.1 + plus.3 / 2);
        assert_eq!(a.encoders(), 4);
        let [_, plus] = buttons(C_STEP);
        tap(&mut app, plus.0 + plus.2 / 2, plus.1 + plus.3 / 2);
        assert_eq!(app.step, 9, "one step, not two");
        // A tap on the Hardware tile only selects it.
        let (x, y, w, h) = tile_rect(C_HARDWARE);
        tap(&mut app, x + w / 2, y + h / 2);
        assert_eq!(app.list.selected, C_HARDWARE);
        // Follow: the [-] button turns it off.
        let [minus, _] = buttons(C_FOLLOW);
        tap(&mut app, minus.0 + minus.2 / 2, minus.1 + minus.3 / 2);
        assert!(!a.follows_device());
    }

    #[test]
    fn every_menu_row_has_a_tile_and_every_zone_is_a_finger_wide() {
        let (app, _) = app();
        let hits = app.menu_hits();
        for row in 0..N_CONTROLS {
            let (x, y, w, h) = tile_rect(row);
            assert!(hits.iter().any(|z| z.row == row), "row {row}");
            assert!(x >= 0 && y >= 0 && x + w <= WIDTH as i32 && y + h <= HEIGHT as i32);
        }
        for z in &hits {
            assert!(z.w >= 29 && z.h >= 29, "{z:?}");
        }
    }

    #[test]
    fn the_menu_text_reads_at_4_5_to_1_and_draws_the_live_rings() {
        for (name, fg, bg) in MENU.text_pairs() {
            let c = mm::contrast(fg, bg);
            assert!(c >= 4.5, "{name}: {c:.2}");
        }
        let (mut app, a) = app();
        app.kit.menu = true;
        let mut r: arc_kit::Rings = [[0; LEDS]; arc_kit::MAX_ENCODERS];
        r[0][0] = 15;
        a.show("Script", &r);
        let mut fb = FrameBuffer::new();
        app.draw(&mut fb);
        let lit = fb.buffer().iter().filter(|p| **p != fb.buffer()[0]).count();
        assert!(lit > 2000, "the menu is more than a list ({lit} pixels differ from the ground)");
        assert!(matches!(app.slint_extra(), SlintExtra::Screen(_)));
    }

    #[test]
    fn dragging_round_a_ring_turns_it_a_1024th_of_a_turn_a_step() {
        let (mut app, a) = app();
        let (cx, cy, r) = ring_at(2, 4);
        // From the top, a quarter turn clockwise in small moves, across
        // nothing but ring 3.
        for k in 0..=16 {
            let t = k as f32 / 16.0 * TAU / 4.0;
            app.slint_pointer_pick(cx + r * t.sin(), cy - r * t.cos());
        }
        app.slint_pointer_pick(-1.0, -1.0);
        let total: i32 = a.events("Script").iter().map(|e| match e {
            Event::Delta { n: 2, d } => *d,
            other => panic!("{other:?}"),
        }).sum();
        assert!((255..=256).contains(&total), "{total}");
        // Back the other way, crossing the top: the short way round.
        for t in [0.1f32, -0.1] {
            app.slint_pointer_pick(cx + r * t.sin(), cy - r * t.cos());
        }
        app.slint_pointer_pick(-1.0, -1.0);
        let back: i32 = a.events("Script").iter().map(|e| if let Event::Delta { d, .. } = e { *d } else { 0 }).sum();
        assert!((-33..=-32).contains(&back), "{back}");
    }

    #[test]
    fn clicking_a_rings_middle_pushes_it_and_letting_go_releases() {
        let (mut app, a) = app();
        let (cx, cy, _) = ring_at(0, 4);
        app.slint_pointer_pick(cx, cy);
        app.slint_pointer_pick(cx + 1.0, cy);
        app.slint_pointer_pick(-1.0, -1.0);
        assert_eq!(a.events("Script"), [Event::Key { n: 0, down: true }, Event::Key { n: 0, down: false }]);
    }

    #[test]
    fn knobs_turn_the_selected_pair_and_pads_push_and_turn() {
        let (mut app, a) = app();
        app.tick(&Input { navigation_steps: 3, ..Default::default() });
        app.tick(&Input { knob1: 1, knob2: -2, ..Default::default() });
        assert_eq!(a.events("Script"), [Event::Delta { n: 3, d: 8 }, Event::Delta { n: 0, d: -16 }], "ring 4, and ring 1 after it");
        // Pad 2 pushes ring 2, pad 7 turns ring 3 back, pad 9 ring 1 on.
        let pads = |held: &[usize]| Input { grid: std::array::from_fn(|i| held.contains(&i)), ..Default::default() };
        app.tick(&pads(&[1, 6, 8]));
        app.tick(&pads(&[1, 6, 8]));
        app.tick(&Input::default());
        assert_eq!(
            a.events("Script"),
            [Event::Key { n: 1, down: true }, Event::Delta { n: 2, d: -8 }, Event::Delta { n: 0, d: 8 }, Event::Delta { n: 2, d: -8 }, Event::Delta { n: 0, d: 8 }, Event::Key { n: 1, down: false }]
        );
    }

    #[test]
    fn rings_draw_their_levels_with_two_or_four_encoders() {
        let (mut app, a) = app();
        for n in [4, 2] {
            a.set_encoders(n);
            let mut r = [[0u8; LEDS]; arc_kit::MAX_ENCODERS];
            r[1][16] = 15;
            a.show("Script", &r);
            let mut fb = FrameBuffer::new();
            app.draw(&mut fb);
            let (cx, cy, rad) = ring_at(1, n);
            let px = |i: usize| {
                let (x, y) = led_at(cx, cy, rad, i);
                fb.buffer()[y as usize * WIDTH + x as usize]
            };
            assert_ne!(px(16), px(17), "{n} rings: the lit LED is brighter than its neighbour");
        }
        assert!(matches!(app.slint_extra(), SlintExtra::Screen(_)));
    }

    /// Writes the Arc app's screen to the folder in PORTAMAX_ARC_SHOT.
    #[test]
    #[ignore = "writes screenshots to the folder in PORTAMAX_ARC_SHOT"]
    fn screenshot() {
        let Ok(dir) = std::env::var("PORTAMAX_ARC_SHOT") else { return };
        let (mut app, a) = app();
        let mut r = [[0u8; LEDS]; arc_kit::MAX_ENCODERS];
        let step = std::f64::consts::TAU / 64.0;
        for (n, v) in [0.3f64, 0.55, 0.8, 0.15].iter().enumerate() {
            arc_kit::draw::segment(&mut r[n], 0.0, v * 63.0 * step, 6);
            r[n][(v * 63.0) as usize] = 15;
        }
        a.show("Script", &r);
        a.key(2, true);
        let mut fb = FrameBuffer::new();
        app.draw(&mut fb);
        let mut out = b"P6\n640 360\n255\n".to_vec();
        out.extend(fb.buffer().iter().flat_map(|px| [(px >> 16) as u8, (px >> 8) as u8, *px as u8]));
        std::fs::write(std::path::Path::new(&dir).join("arc.ppm"), out).unwrap();
    }
}

/// The real range of each numeric row of this app's menu (what its edit code clamps to), for the row bars.
const ROW_RANGES: &[crate::app::Range] = &[
    crate::app::Range::new("Encoders", 2.0, 4.0, 2.0),
    crate::app::Range::new("Steps per click", 1.0, 64.0, 0.0),
];
