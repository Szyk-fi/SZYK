//! Arc Knobs: the arc's rings as knobs for any app.
//!
//! After knobs and quadknobs by MonsieurBon (monome community), which made
//! an arc into MIDI CC knobs and paged them to double or quadruple them.
//! Here each ring is a knob from 0 to 1 sent to any app's mod input (the
//! menu routes each one), in four banks, so an arc 4 is sixteen knobs. A
//! whole turn of a ring sweeps a knob end to end (fine control), pushing a
//! ring moves to the next bank. A knob is drawn as a 300-degree sweep like a
//! real one, with the bank shown as a dot at the bottom of every ring.
//!
//! It plays the shared arc (arc_kit.rs): the Arc app on screen, or a real
//! arc. Pick "Knobs" in the Arc app (SELECT) if another app holds the arc.

use crate::{
    app::play_kit::{KitConfig, Layer, PlayHost, PlayKit, Routes},
    app::{App, Input, SlintExtra},
    display::{FrameBuffer, HEIGHT, WIDTH},
    modbus::{ModBus, Patch},
    paramlist::ParamList,
    spleen_fonts::{SPLEEN_6X12, SPLEEN_8X16},
    util::AtomicF32,
};
use super::arc_kit::{self, ArcHub, Rings, LEDS, MAX_ENCODERS};
use super::kids_kit::{self, Size2};
use super::monome_menu::{self as mm, Act, Hit, Pal};
use embedded_graphics::{mono_font::MonoTextStyle, pixelcolor::Rgb565, prelude::*, primitives::{PrimitiveStyle, Rectangle}, text::Text};
use std::sync::Arc;

const APP_NAME: &str = "Knobs";
pub const BANKS: usize = 4;
const KNOBS: usize = BANKS * MAX_ENCODERS;
/// Steps for a knob's whole range (one turn of a real arc).
const STEPS_FULL: f32 = 1024.0;
/// The sweep: LEDs from about seven o'clock round to five o'clock.
const SWEEP_START: usize = 40;
const SWEEP_LEN: usize = 49;

const BG: Rgb565 = Rgb565::new(2, 5, 4);
const INK: Rgb565 = Rgb565::new(24, 48, 22);
const DIM: Rgb565 = Rgb565::new(10, 20, 10);
const ACCENT: Rgb565 = Rgb565::new(31, 40, 6);
const BAR: Rgb565 = Rgb565::new(8, 40, 26);

const C_BANK: usize = 0;
const C_ROUTES: usize = 1;
const N_CONTROLS: usize = C_ROUTES + KNOBS;

fn knob_name(k: usize) -> String {
    format!("Knob {}{}", k % MAX_ENCODERS + 1, (b'A' + (k / MAX_ENCODERS) as u8) as char)
}

/// One ring drawn as a knob at `v` (0..1), with the bank's dot.
pub fn ring_for(v: f32, bank: usize) -> [u8; LEDS] {
    let mut r = [0u8; LEDS];
    let lit = (v.clamp(0.0, 1.0) * (SWEEP_LEN - 1) as f32).round() as usize;
    for k in 0..SWEEP_LEN {
        r[(SWEEP_START + k) % LEDS] = if k < lit { 5 } else if k == lit { 15 } else { 1 };
    }
    // The bank: one of four dots in the gap at the bottom.
    r[30 + bank.min(BANKS - 1)] = 9;
    r
}

pub struct ArcKnobsApp {
    a: Arc<ArcHub>,
    mods: Arc<ModBus>,
    kit: PlayKit,
    list: ParamList,
    nav: Arc<AtomicF32>,
    values: [f32; KNOBS],
    /// 0 = not routed, else mod input index + 1.
    routes: [usize; KNOBS],
    bank: usize,
    /// The knob the menu's knobs turn when the arc isn't there.
    sel: usize,
    shown: Option<Rings>,
    /// A finger is down on the menu (one tap acts once, however many pointer events it sends).
    menu_down: bool,
}

fn kit_config() -> KitConfig {
    KitConfig {
        app_id: "arc_knobs",
        layers: vec![Layer::Native(0, "KNOBS")],
        hero: Vec::new(),
        browse: None,
        routes: Routes { stick_x: None, stick_y: None, hand_l: None, hand_r: None },
        throws: Vec::new(),
        midi_to_pads: false,
        own_expression: true,
    }
}

impl ArcKnobsApp {
    pub fn new(a: Arc<ArcHub>, mods: Arc<ModBus>, nav: Arc<AtomicF32>) -> Self {
        a.register(APP_NAME);
        Self { a, mods, kit: PlayKit::new(kit_config(), !cfg!(test)), list: ParamList::new(), nav, values: [0.5; KNOBS], routes: [0; KNOBS], bank: 0, sel: 0, shown: None, menu_down: false }
    }

    fn knob(&self, ring: usize) -> usize {
        self.bank * MAX_ENCODERS + ring
    }

    /// Turns from the arc, the rings drawn back, the values sent on.
    fn frame(&mut self) {
        if self.a.focus().as_deref() == Some(APP_NAME) {
            for e in self.a.events(APP_NAME) {
                match e {
                    arc_kit::Event::Delta { n, d } => {
                        let k = self.knob(n);
                        self.values[k] = (self.values[k] + d as f32 / STEPS_FULL).clamp(0.0, 1.0);
                    }
                    arc_kit::Event::Key { down: true, .. } => self.bank = (self.bank + 1) % BANKS,
                    _ => {}
                }
            }
            let rings: Rings = std::array::from_fn(|n| ring_for(self.values[self.knob(n)], self.bank));
            // Shown every frame: focus may have come back with the rings dark.
            self.a.show(APP_NAME, &rings);
            self.shown = Some(rings);
        }
        for k in 0..KNOBS {
            if self.routes[k] > 0 {
                if let Some(h) = self.mods.get(self.routes[k] - 1) {
                    h.set(self.values[k]);
                }
            }
        }
    }

    fn text(&self, i: usize) -> (String, String) {
        match i {
            C_BANK => ("Bank".into(), ((b'A' + self.bank as u8) as char).to_string()),
            // One row per knob so every routing reads at a glance.
            _ => (knob_name(i - C_ROUTES), Patch::label(&self.mods, self.routes[i - C_ROUTES])),
        }
    }

    /// Steps a knob's route through None and then every mod input, app by app.
    fn step_route(&self, route: usize, d: i32) -> usize {
        let apps = self.mods.apps();
        let all: Vec<usize> = apps.iter().flat_map(|(_, v)| v.iter().map(|i| i + 1)).collect();
        let at = if route == 0 { 0 } else { all.iter().position(|r| *r == route).map_or(0, |p| p + 1) };
        let next = (at as i32 + d.signum()).rem_euclid(all.len() as i32 + 1) as usize;
        if next == 0 { 0 } else { all[next - 1] }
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
            C_BANK => self.bank = (self.bank as i32 + d).rem_euclid(BANKS as i32) as usize,
            _ => {
                let k = i - C_ROUTES;
                self.routes[k] = self.step_route(self.routes[k], d);
            }
        }
    }
}

// ---- the menu: the sixteen knob cells with their routes, bank chips, a detail bar (frame pixels, 640 x 360) ----

const MENU: Pal = Pal {
    bg: BG,
    plate: Rgb565::new(4, 9, 8),
    plate_hi: Rgb565::new(6, 14, 12),
    edge: Rgb565::new(9, 22, 18),
    ink: INK,
    dim: Rgb565::new(17, 36, 26),
    accent: ACCENT,
    lit: BAR,
};

/// The cell of knob `k`: four banks down, four rings across, the same grid as the play view.
fn cell_rect(k: usize) -> (i32, i32, i32, i32) {
    (64 + (k % MAX_ENCODERS) as i32 * 143, 44 + (k / MAX_ENCODERS) as i32 * 55, 139, 51)
}

/// The chip of bank `b`, to the left of its row of knobs.
fn chip_rect(b: usize) -> (i32, i32, i32, i32) {
    (12, 44 + b as i32 * 55, 46, 51)
}

const DETAIL: (i32, i32, i32, i32) = (12, 270, 616, 46);
/// Previous, next and clear, on the detail bar.
const DETAIL_BUTTONS: [(i32, i32, i32, i32); 3] = [(440, 276, 56, 34), (500, 276, 56, 34), (560, 276, 68, 34)];

impl ArcKnobsApp {
    /// Every touch zone of the menu, from the same rectangles the drawing uses. The detail bar's buttons act on
    /// the selected row, so they come last and sit on top.
    fn menu_hits(&self) -> Vec<Hit> {
        let mut h = Vec::new();
        for b in 0..BANKS {
            let (x, y, w, t) = chip_rect(b);
            h.push(Hit::new(x, y, w, t, C_BANK, Act::Preset(b)));
        }
        for k in 0..KNOBS {
            let (x, y, w, t) = cell_rect(k);
            h.push(Hit::new(x, y, w, t, C_ROUTES + k, Act::Select));
        }
        let row = self.list.selected.min(N_CONTROLS - 1);
        for (z, act) in DETAIL_BUTTONS.iter().zip([Act::Step(-1), Act::Step(1), Act::Reset]) {
            h.push(Hit::new(z.0, z.1, z.2, z.3, row, act));
        }
        h
    }

    /// A tap on the menu, in frame pixels: selects the row under it and does what the zone says.
    fn menu_tap(&mut self, x: f32, y: f32) {
        let Some(h) = mm::hit_at(&self.menu_hits(), x, y) else { return };
        self.list.selected = h.row;
        match h.act {
            Act::Select => {}
            Act::Step(d) => self.control(h.row, d),
            Act::Reset => self.kit_reset(h.row),
            Act::Preset(b) => self.bank = b.min(BANKS - 1),
        }
    }

    /// The short name of knob `k` as the cells print it: ring and bank, "2B".
    fn short_name(k: usize) -> String {
        format!("{}{}", k % MAX_ENCODERS + 1, (b'A' + (k / MAX_ENCODERS) as u8) as char)
    }

    fn draw_menu(&mut self, f: &mut FrameBuffer) {
        let p = &MENU;
        kids_kit::text(f, "ARC KNOBS", 12, 4, Size2::Large, p.ink, -1);
        kids_kit::text(f, "ROUTE EACH KNOB TO AN APP", 166, 10, Size2::Medium, p.dim, -1);
        kids_kit::text(f, "R1: THE KNOBS", 628, 10, Size2::Medium, p.dim, 1);
        let sel = self.list.selected.min(N_CONTROLS - 1);

        // Bank chips: the live bank lit.
        for b in 0..BANKS {
            let (x, y, w, h) = chip_rect(b);
            let live = b == self.bank;
            mm::cell(f, x, y, w, h, 6, if live { p.lit } else { p.plate }, if live { kids_kit::blend(p.lit, p.bg, 0.35) } else { p.edge });
            kids_kit::text(f, &((b'A' + b as u8) as char).to_string(), x + w / 2, y + 9, Size2::Large, if live { p.bg } else { p.ink }, 0);
        }

        // The knobs: a face lit to the value, the name, the value and where it is routed.
        for k in 0..KNOBS {
            let (x, y, w, h) = cell_rect(k);
            let live = k / MAX_ENCODERS == self.bank;
            let v = self.values[k];
            mm::cell(f, x, y, w, h, 6, if live { p.plate_hi } else { p.plate }, p.edge);
            let (kx, ky, kr) = (x + 26, y + 26, 17);
            kids_kit::circle(f, kx, ky, kr + 3, if live { p.bg } else { Rgb565::new(3, 7, 6) });
            let at = |deg: f32, rad: f32| {
                let a = deg.to_radians();
                ((kx as f32 + a.sin() * rad).round() as i32, (ky as f32 - a.cos() * rad).round() as i32)
            };
            for i in 0..=24 {
                let t = i as f32 / 24.0;
                let (x0, y0) = at(-135.0 + t * 270.0, kr as f32 - 4.0);
                let (x1, y1) = at(-135.0 + t * 270.0, kr as f32);
                let lit = v > 0.0 && t <= v + 0.001;
                kids_kit::line(f, x0, y0, x1, y1, 2, if lit { p.lit } else { Rgb565::new(7, 15, 12) });
            }
            let (px, py) = at(-135.0 + v * 270.0, kr as f32 - 6.0);
            kids_kit::line(f, kx, ky, px, py, 2, if k + C_ROUTES == sel { p.accent } else { p.ink });
            kids_kit::text(f, &Self::short_name(k), x + 50, y + 4, Size2::Medium, if k + C_ROUTES == sel { p.accent } else { p.ink }, -1);
            kids_kit::text(f, &format!("{:.0}%", v * 100.0), x + w - 6, y + 8, Size2::Small, p.ink, 1);
            let routed = self.routes[k] != 0;
            let to = if routed { Patch::label(&self.mods, self.routes[k]) } else { "NOT ROUTED".to_string() };
            kids_kit::text(f, &mm::fit(&to, w - 54, Size2::Small), x + 50, y + 30, Size2::Small, if routed { p.accent } else { p.dim }, -1);
        }

        // The detail bar: the selected row in full, and the buttons that act on it.
        let (dx, dy, dw, dh) = DETAIL;
        mm::cell(f, dx, dy, dw, dh, 8, p.plate, p.edge);
        let (name, value) = self.text(sel);
        if sel == C_BANK {
            kids_kit::text(f, &format!("BANK {value}"), dx + 12, dy + 15, Size2::Medium, p.accent, -1);
            let b = self.bank;
            kids_kit::text(f, &mm::fit(&format!("THE RINGS TURN KNOBS 1{0}-4{0}", (b'A' + b as u8) as char), 320, Size2::Medium), dx + 96, dy + 15, Size2::Medium, p.ink, -1);
        } else {
            kids_kit::text(f, &name.to_uppercase(), dx + 12, dy + 15, Size2::Medium, p.accent, -1);
            let to = if value == "None" { "NOT ROUTED".to_string() } else { value };
            kids_kit::text(f, &mm::fit(&to, 316, Size2::Medium), dx + 96, dy + 15, Size2::Medium, p.ink, -1);
        }
        for (i, &(bx, by, bw, bh)) in DETAIL_BUTTONS.iter().enumerate() {
            mm::cell(f, bx, by, bw, bh, 5, p.plate_hi, p.edge);
            let label = match i {
                0 => "<",
                1 => ">",
                _ => if sel == C_BANK { "FIRST" } else { "CLEAR" },
            };
            kids_kit::text(f, label, bx + bw / 2, by + 9, Size2::Medium, p.ink, 0);
        }

        // Focus on the selected cell (or on the bank chips), then the keys.
        if sel == C_BANK {
            let (x, y, w, h) = chip_rect(self.bank);
            mm::focus(f, x, y, w, h, 6, p.accent);
        } else {
            let (x, y, w, h) = cell_rect(sel - C_ROUTES);
            mm::focus(f, x, y, w, h, 6, p.accent);
        }
        kids_kit::text(f, "UP/DOWN: KNOB   LEFT/RIGHT: ROUTE   PRESS KNOB: CLEAR   R1: BACK TO THE KNOBS", 12, 326, Size2::Small, p.dim, -1);
        kids_kit::text(f, "THE ARC TURNS THE LIVE BANK'S FOUR KNOBS   PUSH A RING: NEXT BANK", 12, 342, Size2::Small, p.dim, -1);
    }
}

impl PlayHost for ArcKnobsApp {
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
            C_BANK => self.bank = 0,
            _ => self.routes[i - C_ROUTES] = 0,
        }
    }
    fn kit_set_norm(&mut self, _i: usize, _v: f32) {}
    fn kit_line(&self) -> String {
        format!("bank {}", (b'A' + self.bank as u8) as char)
    }
    fn kit_pad_label(&self, _layer: u8, pad: usize) -> String {
        if pad < KNOBS { knob_name(pad) } else { String::new() }
    }
}

impl App for ArcKnobsApp {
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
    fn needs_background_audio(&self) -> bool {
        // Keeps sending while it holds the arc or feeds an app.
        self.a.focus().as_deref() == Some(APP_NAME) || self.routes.iter().any(|&r| r > 0)
    }
    fn background_tick(&mut self) {
        self.frame();
    }
    fn tick(&mut self, input: &Input) {
        let mut play = std::mem::take(&mut self.kit);
        let step = play.tick(self, input);
        self.kit = play;
        if step.menu {
            let i = &step.input;
            self.list.navigate_input(i, N_CONTROLS, self.nav.get() as i32);
            let sel = self.list.selected.min(N_CONTROLS - 1);
            self.kit_edit(sel, i.knob2);
            if i.knob2_press {
                self.kit_reset(sel);
            }
            return;
        }
        if step.native.is_none() {
            return;
        }
        // Without an arc: a pad picks a knob, the knobs turn it.
        for pad in 0..16 {
            if step.input.grid[pad] {
                self.sel = pad;
                self.bank = pad / MAX_ENCODERS;
            }
        }
        let d = input.knob1 * 16 + input.knob2 * 2 + input.navigation_steps * -16;
        if d != 0 {
            self.values[self.sel] = (self.values[self.sel] + d as f32 / STEPS_FULL).clamp(0.0, 1.0);
        }
        if input.knob1_press {
            self.a.set_focus(APP_NAME);
        }
    }
    /// A click or touch on the screen, in frame pixels; negative when it lets go. Only the menu uses it.
    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        if !self.kit.menu || x < 0.0 || y < 0.0 {
            self.menu_down = false;
        } else if !self.menu_down {
            self.menu_down = true;
            self.menu_tap(x, y);
        }
    }
    fn draw(&mut self, f: &mut FrameBuffer) {
        f.clear(BG).ok();
        if self.kit.menu {
            self.draw_menu(f);
            return;
        }
        let title = MonoTextStyle::new(&SPLEEN_8X16, INK);
        let small = MonoTextStyle::new(&SPLEEN_6X12, DIM);
        Text::new("ARC KNOBS", Point::new(8, 18), title).draw(f).ok();
        let holds = if self.a.focus().as_deref() == Some(APP_NAME) { "arc: these knobs".to_string() } else { format!("arc: {} (SELECT takes it)", self.a.focus().unwrap_or_else(|| "nobody".into())) };
        Text::new(&holds, Point::new(200, 18), title).draw(f).ok();
        // Four banks of four, the live bank bright.
        let (x0, y0, cw, ch) = (16, 40, (WIDTH as i32 - 32) / 4, 68);
        for b in 0..BANKS {
            for n in 0..MAX_ENCODERS {
                let k = b * MAX_ENCODERS + n;
                let (x, y) = (x0 + n as i32 * cw, y0 + b as i32 * ch);
                let live = b == self.bank;
                let ink = if live { INK } else { DIM };
                let name = MonoTextStyle::new(&SPLEEN_8X16, if k == self.sel { ACCENT } else { ink });
                // A knob face: a 270-degree ring that fills with the value, a pointer, and the name beside it.
                let (kx, ky, kr) = (x + 22, y + 28, 20);
                kids_kit::circle(f, kx, ky, kr + 3, if live { Rgb565::new(5, 10, 6) } else { Rgb565::new(3, 6, 4) });
                let at = |deg: f32, rad: f32| {
                    let a = deg.to_radians();
                    ((kx as f32 + a.sin() * rad) as i32, (ky as f32 - a.cos() * rad) as i32)
                };
                for i in 0..=26 {
                    let t = i as f32 / 26.0;
                    let deg = -135.0 + t * 270.0;
                    let (x0, y0) = at(deg, kr as f32 - 4.0);
                    let (x1, y1) = at(deg, kr as f32);
                    let lit = t <= self.values[k] + 0.001 && self.values[k] > 0.0;
                    kids_kit::line(f, x0, y0, x1, y1, 2, if lit { if live { BAR } else { DIM } } else { Rgb565::new(7, 14, 8) });
                }
                let (px, py) = at(-135.0 + self.values[k] * 270.0, kr as f32 - 7.0);
                kids_kit::line(f, kx, ky, px, py, 2, if k == self.sel { ACCENT } else { ink });
                if k == self.sel {
                    kids_kit::ring(f, kx, ky, kr + 4, 2, ACCENT);
                }
                Text::new(&knob_name(k), Point::new(x + 52, y + 18), name).draw(f).ok();
                Text::new(&format!("{:>3.0}%", self.values[k] * 100.0), Point::new(x + 52, y + 34), MonoTextStyle::new(&SPLEEN_6X12, ink)).draw(f).ok();
                let to = if self.routes[k] == 0 { "not routed".to_string() } else { Patch::label(&self.mods, self.routes[k]) };
                Text::new(&to.chars().take(16).collect::<String>(), Point::new(x + 52, y + 50), MonoTextStyle::new(&SPLEEN_6X12, ink)).draw(f).ok();
            }
        }
        Text::new("turn a ring: its knob   push: next bank   pads + knobs: without an arc   R1: routes", Point::new(8, 354), small).draw(f).ok();
    }
    fn slint_extra(&mut self) -> SlintExtra {
        let mut fb = FrameBuffer::new();
        self.draw(&mut fb);
        kids_kit::screen_extra(&fb)
    }
    fn slint_row_shapes(&self) -> Vec<crate::app::RowShape> {
        let rows = self.slint_rows();
        let mut shapes = crate::app::play_kit::shapes_of(self, &rows);
        crate::app::place_picks(&mut shapes, &rows, &[crate::app::Range::pick("Bank", &["A", "B", "C", "D"])]);
        shapes
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        self.rows()
    }
    fn slint_selected(&self) -> usize {
        self.list.selected
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(ArcKnobsApp::new(arc_kit::arc(), ctx.get(), ctx.named("nav_speed")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_taps_pick_banks_and_knobs_and_the_detail_bar_steps_the_route() {
        let a = Arc::new(ArcHub::new());
        let mods = Arc::new(ModBus::new());
        let _cutoff = mods.register("Synth: Cutoff");
        let mut app = ArcKnobsApp::new(Arc::clone(&a), Arc::clone(&mods), Arc::new(AtomicF32::new(3.0)));
        app.kit.menu = true;
        let tap = |app: &mut ArcKnobsApp, r: (i32, i32, i32, i32)| {
            let (x, y) = ((r.0 + r.2 / 2) as f32, (r.1 + r.3 / 2) as f32);
            app.slint_pointer_pick(x, y);
            app.slint_pointer_pick(x + 1.0, y);
            app.slint_pointer_pick(-1.0, -1.0);
        };
        tap(&mut app, chip_rect(2));
        assert_eq!((app.bank, app.list.selected), (2, C_BANK));
        tap(&mut app, cell_rect(5));
        assert_eq!(app.list.selected, C_ROUTES + 5);
        assert_eq!(app.routes[5], 0);
        tap(&mut app, DETAIL_BUTTONS[1]);
        assert_ne!(app.routes[5], 0, "[>] routes the knob, once");
        let first = app.routes[5];
        tap(&mut app, DETAIL_BUTTONS[2]);
        assert_eq!(app.routes[5], 0, "[clear]");
        tap(&mut app, DETAIL_BUTTONS[0]);
        assert_ne!(app.routes[5], 0, "[<] wraps to the last input");
        assert_eq!(first, app.routes[5], "one input registered: next and previous meet");
        // A tap with the menu closed does nothing.
        app.kit.menu = false;
        tap(&mut app, chip_rect(0));
        assert_eq!(app.bank, 2);
    }

    #[test]
    fn every_menu_row_has_a_cell_and_every_zone_is_a_finger_wide() {
        let a = Arc::new(ArcHub::new());
        let app = ArcKnobsApp::new(Arc::clone(&a), Arc::new(ModBus::new()), Arc::new(AtomicF32::new(3.0)));
        let hits = app.menu_hits();
        for row in 0..N_CONTROLS {
            assert!(hits.iter().any(|z| z.row == row), "row {row}");
        }
        for k in 0..KNOBS {
            let (x, y, w, h) = cell_rect(k);
            assert!(x >= 0 && y >= 0 && x + w <= WIDTH as i32 && y + h <= HEIGHT as i32);
        }
        for z in &hits {
            assert!(z.w >= 29 && z.h >= 29, "{z:?}");
        }
    }

    #[test]
    fn the_menu_text_reads_at_4_5_to_1_and_draws_cells() {
        for (name, fg, bg) in MENU.text_pairs() {
            let c = mm::contrast(fg, bg);
            assert!(c >= 4.5, "{name}: {c:.2}");
        }
        let a = Arc::new(ArcHub::new());
        let mut app = ArcKnobsApp::new(Arc::clone(&a), Arc::new(ModBus::new()), Arc::new(AtomicF32::new(3.0)));
        app.kit.menu = true;
        let mut fb = FrameBuffer::new();
        app.draw(&mut fb);
        let differs = fb.buffer().iter().filter(|p| **p != fb.buffer()[0]).count();
        assert!(differs > 8000, "{differs}");
        assert!(matches!(app.slint_extra(), SlintExtra::Screen(_)));
    }

    #[test]
    fn rings_turn_knobs_that_feed_mod_inputs_in_four_banks() {
        let a = Arc::new(ArcHub::new());
        let mods = Arc::new(ModBus::new());
        let cutoff = mods.register("Synth: Cutoff");
        let res = mods.register("Synth: Res");
        let mut app = ArcKnobsApp::new(Arc::clone(&a), Arc::clone(&mods), Arc::new(AtomicF32::new(3.0)));
        // Knob 1A to the cutoff, knob 2B to the resonance.
        app.control(C_ROUTES, 1);
        app.control(C_ROUTES + 5, 1);
        app.control(C_ROUTES + 5, 1);
        assert_eq!(app.text(C_ROUTES + 5).1, "Synth > Res");
        a.turn(0, -256);
        app.frame();
        assert!((cutoff.get() - 0.25).abs() < 1e-3, "{}", cutoff.get());
        // Push: bank B, where ring 2 is knob 2B.
        a.key(3, true);
        a.key(3, false);
        app.frame();
        a.turn(1, 512);
        app.frame();
        assert!((res.get() - 1.0).abs() < 1e-3);
        assert!((cutoff.get() - 0.25).abs() < 1e-3, "bank A's knob stays");
        let s = a.snapshot();
        assert_eq!((s.leds[1][31], s.leds[1][30]), (9, 0), "the bank's dot");
        assert_eq!(s.leds[1][(SWEEP_START + SWEEP_LEN - 1) % LEDS], 15, "a full knob");
        assert!(app.needs_background_audio());
    }
}
