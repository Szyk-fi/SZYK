//! Controller: map any game controller (a PS5 DualSense, an Xbox pad, a
//! generic USB gamepad) onto ROVE's controls.
//!
//! Two maps, switched on the first row: **Navigate** (home screen and
//! apps without a play view) and **Play** (while an app's play view is up
//! -- the joystick, depth sensors and shoulders live here). Every action
//! is a row showing what it's bound to:
//!
//! - knob 2 press (or turn right) on an action: **learn** -- press the
//!   button, or push the stick / trigger, you want for it. Learning frees
//!   that input from anything else it did in this map, so what you press
//!   is always what you get. Knob 2 press again cancels.
//! - knob 2 turn left: clear the action.
//! - "Reset this map" restores the defaults (the shipped DualSense layout).
//!
//! Changes save to the SD card immediately (`saves/controller_map.json`).
//! The right-hand panel shows the controller live, so you can see what
//! the backend reads before mapping it.

use crate::app::{App, Input};
use crate::controller_map::{self, detect, Action, Context, Snapshot, AXIS_NAMES, BUTTON_NAMES};
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::paramlist::ParamList;
use crate::spleen_fonts::{SPLEEN_16X32, SPLEEN_6X12};
use crate::util::AtomicF32;
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use embedded_graphics::text::Text;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Instant;

/// Learning gives up after this long without an input.
const LEARN_TIMEOUT_S: f32 = 10.0;

// Controller's own palette: graphite with a signal-green accent.
const BG: Rgb565 = Rgb565::new(2, 5, 3);
const INK: Rgb565 = Rgb565::new(27, 58, 28);
const ACCENT: Rgb565 = Rgb565::new(12, 60, 14);
const DIM: Rgb565 = Rgb565::new(12, 26, 13);
const FAINT: Rgb565 = Rgb565::new(4, 10, 5);

#[derive(Clone, Copy, PartialEq, Debug)]
enum Row {
    Map,
    /// Opens the device diagram (the Controls page).
    Layout,
    Action(Action),
    Reset,
}

/// A touch on the Controls page reaches the app as `Input::board_touch`
/// `(control, CTL_TOUCH, 0)`; the Slint front end sends the same tag.
pub const CTL_TOUCH: i32 = 0x434C;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Page {
    List,
    Layout,
}

/// A place on the diagram: a real control, or one of the two page buttons.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Spot {
    Control,
    ToList,
    ToggleMap,
}

/// One cell of the device diagram. Positions are in grid units (GRID_W x GRID_H).
struct Ctl {
    /// What the hardware calls it (used when it does several things).
    hw: &'static str,
    actions: Vec<Action>,
    spot: Spot,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

const GRID_W: f32 = 24.0;
const GRID_H: f32 = 8.0;

fn ctl(hw: &'static str, actions: Vec<Action>, x: f32, y: f32, w: f32, h: f32) -> Ctl {
    Ctl { hw, actions, spot: Spot::Control, x, y, w, h }
}

/// The device, as drawn: F1-F4 over the 4x4 pads, D-pad and L1 / hand sensor on the left, R1, hand sensor and joystick on the right, HOME below.
fn controls() -> Vec<Ctl> {
    let mut v = Vec::new();
    for i in 0..4u8 {
        v.push(ctl("F", vec![Action::F(i)], 8.0 + 2.0 * i as f32, 0.0, 2.0, 1.0));
    }
    for i in 0..16u8 {
        v.push(ctl("PAD", vec![Action::Pad(i)], 8.0 + 2.0 * (i % 4) as f32, 1.0 + 1.4 * (i / 4) as f32, 2.0, 1.3));
    }
    v.push(ctl("HAND L", vec![Action::HandL], 0.0, 0.0, 6.0, 1.0));
    v.push(ctl("L1", vec![Action::L1], 0.0, 1.2, 3.0, 1.0));
    v.push(ctl("UP", vec![Action::NavUp], 2.0, 3.0, 2.0, 1.0));
    v.push(ctl("LEFT", vec![Action::ValueDown], 0.0, 4.2, 2.0, 1.0));
    v.push(ctl("CENTRE", vec![Action::Select], 2.0, 4.2, 2.0, 1.0));
    v.push(ctl("RIGHT", vec![Action::ValueUp], 4.0, 4.2, 2.0, 1.0));
    v.push(ctl("DOWN", vec![Action::NavDown], 2.0, 5.4, 2.0, 1.0));
    v.push(ctl("HAND R", vec![Action::HandR], 18.0, 0.0, 6.0, 1.0));
    v.push(ctl("R1", vec![Action::R1], 21.0, 1.2, 3.0, 1.0));
    v.push(ctl("JOYSTICK", vec![Action::StickX, Action::StickY, Action::StickClick], 19.0, 3.5, 4.0, 2.4));
    v.push(ctl("HOME", vec![Action::Home], 10.0, 7.0, 4.0, 1.0));
    v.push(Ctl { hw: "LIST", actions: vec![], spot: Spot::ToList, x: 0.0, y: 7.0, w: 5.0, h: 1.0 });
    v.push(Ctl { hw: "MAP", actions: vec![], spot: Spot::ToggleMap, x: 19.0, y: 7.0, w: 5.0, h: 1.0 });
    v
}

/// The controls only the Play map uses; the Navigate list hides them.
fn in_context(ctx: Context, a: Action) -> bool {
    ctx == Context::Play || !matches!(a, Action::L1 | Action::R1 | Action::StickX | Action::StickY | Action::StickClick | Action::HandL | Action::HandR)
}

/// An action's name without its parenthetical: "Up (row / browse)" -> "Up".
fn short(a: Action) -> String {
    a.name().split(" (").next().unwrap_or_default().to_string()
}

/// The nearest cell in a direction (the D-pad on the diagram).
fn step(cells: &[Ctl], from: usize, dx: i32, dy: i32) -> usize {
    let c = |i: usize| (cells[i].x + cells[i].w / 2.0, cells[i].y + cells[i].h / 2.0);
    let (fx, fy) = c(from);
    let (sx, sy) = (dx.signum() as f32, dy.signum() as f32);
    let mut best: Option<(usize, f32)> = None;
    for i in (0..cells.len()).filter(|i| *i != from) {
        let (x, y) = c(i);
        let (along, across) = if sx != 0.0 { ((x - fx) * sx, (y - fy).abs()) } else { ((y - fy) * sy, (x - fx).abs()) };
        if along > 0.4 {
            let cost = along + 2.0 * across;
            if best.map_or(true, |b| cost < b.1) {
                best = Some((i, cost));
            }
        }
    }
    best.map_or(from, |b| b.0)
}

struct Learning {
    action: Action,
    rest: Snapshot,
    since: Instant,
}

pub struct ControllerSetupApp {
    nav_speed: Arc<AtomicF32>,
    list: ParamList,
    ctx: Context,
    learning: Option<Learning>,
    status: String,
    page: Page,
    /// Selected cell on the Controls page, and which of its actions learn mode binds next.
    sel: usize,
    sub: usize,
}

impl ControllerSetupApp {
    pub fn new(nav_speed: Arc<AtomicF32>) -> Self {
        Self { nav_speed, list: ParamList::new(), ctx: Context::Navigate, learning: None, status: String::new(), page: Page::List, sel: 0, sub: 0 }
    }

    fn rows(&self) -> Vec<Row> {
        let mut v = vec![Row::Map, Row::Layout];
        v.extend(Action::all().into_iter().filter(|a| in_context(self.ctx, *a)).map(Row::Action));
        v.push(Row::Reset);
        v
    }

    fn bound(&self, a: Action) -> String {
        let pad = controller_map::shared();
        let els = pad.map.lock().map(|m| m.elements_for(self.ctx, a)).unwrap_or_default();
        if els.is_empty() { "-".into() } else { els.iter().map(|e| e.name()).collect::<Vec<_>>().join(", ") }
    }

    /// The gamepad elements bound to any of these actions in this map ("-" when none).
    fn bound_of(&self, actions: &[Action]) -> String {
        let pad = controller_map::shared();
        let mut names: Vec<String> = Vec::new();
        for a in actions {
            for e in pad.map.lock().map(|m| m.elements_for(self.ctx, *a)).unwrap_or_default() {
                if !names.contains(&e.name()) {
                    names.push(e.name());
                }
            }
        }
        if names.is_empty() { "-".into() } else { names.join(", ") }
    }

    /// The actions of a cell that exist in the current map.
    fn live_actions(&self, c: &Ctl) -> Vec<Action> {
        c.actions.iter().copied().filter(|a| in_context(self.ctx, *a)).collect()
    }

    /// The Controls page: every control labelled by what it does in this map
    /// (from `Action::name` and the live bindings, no text kept here).
    fn controls_view(&self) -> crate::app::ControlsView {
        use crate::app::{ControlCellView, ControlsView};
        let cells = controls();
        let sel = self.sel.min(cells.len() - 1);
        let learning = self.learning.as_ref().map(|l| l.action);
        let view: Vec<ControlCellView> = cells
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let avail = self.live_actions(c);
                let (label, bound, dim) = match c.spot {
                    Spot::ToList => ("< LIST".to_string(), String::new(), false),
                    Spot::ToggleMap => (format!("MAP: {}", self.ctx.name().to_uppercase()), String::new(), false),
                    Spot::Control => {
                        let label = if c.actions.len() > 1 { c.hw.to_string() } else { short(c.actions[0]) };
                        if avail.is_empty() {
                            (label, "play map".to_string(), true)
                        } else if learning.is_some_and(|l| avail.contains(&l)) {
                            (label, "press now".to_string(), false)
                        } else {
                            (label, self.bound_of(&avail), false)
                        }
                    }
                };
                ControlCellView { label, bound, x: c.x / GRID_W, y: c.y / GRID_H, w: c.w / GRID_W, h: c.h / GRID_H, sel: i == sel, dim }
            })
            .collect();
        let c = &cells[sel];
        let avail = self.live_actions(c);
        let detail = match c.spot {
            Spot::ToList => "Back to the list of every action".to_string(),
            Spot::ToggleMap => format!("Showing the {} map. Select to switch to {}.", self.ctx.name(), if self.ctx == Context::Navigate { "Play" } else { "Navigate" }),
            Spot::Control => {
                let names = c.actions.iter().map(|a| a.name()).collect::<Vec<_>>().join(" | ");
                if avail.is_empty() {
                    format!("{names}: Play map only. Switch MAP to bind it.")
                } else {
                    let target = avail[self.sub % avail.len()];
                    let connected = controller_map::shared().connected.load(Ordering::Relaxed);
                    format!("{names} = {}. Select learns {}{}", self.bound_of(&avail), short(target), if connected { "" } else { " (no controller connected)" })
                }
            }
        };
        let free: Vec<String> = Action::all().into_iter().filter(|a| in_context(self.ctx, *a) && controller_map::shared().map.lock().map(|m| m.elements_for(self.ctx, *a).is_empty()).unwrap_or(true)).map(short).collect();
        let mut unbound = if free.is_empty() { "Every action has a button.".to_string() } else { format!("Unbound ({}): {}", free.len(), free.join(", ")) };
        if unbound.chars().count() > 110 {
            unbound = unbound.chars().take(107).collect::<String>() + "...";
        }
        ControlsView { cells: view, detail, unbound, legend: format!("{} map  -  {}", self.ctx.name(), Action::Select.name()) }
    }

    fn open_list(&mut self) {
        self.page = Page::List;
        self.list.selected = 1;
    }

    fn toggle_map(&mut self) {
        self.ctx = if self.ctx == Context::Navigate { Context::Play } else { Context::Navigate };
        self.sub = 0;
    }

    /// The Controls page: D-pad moves between controls, select learns the one
    /// under the cursor (the same learn flow as the list), a tap selects, a second tap learns.
    fn tick_layout(&mut self, input: &Input) {
        let cells = controls();
        self.sel = self.sel.min(cells.len() - 1);
        let mut activate = input.knob1_press;
        if let Some((i, tag, _)) = input.board_touch {
            if tag == CTL_TOUCH && i >= 0 && (i as usize) < cells.len() {
                let i = i as usize;
                activate = i == self.sel || cells[i].spot != Spot::Control;
                self.sel = i;
                self.sub = 0;
            }
        }
        let dx = if input.nav_x != 0 { input.nav_x } else { input.knob2 };
        let dy = if input.navigation_steps != 0 { input.navigation_steps } else { input.knob1 };
        if dx != 0 || dy != 0 {
            self.sel = step(&cells, step(&cells, self.sel, dx, 0), 0, dy);
            self.sub = 0;
        }
        if input.knob2_press {
            self.open_list();
            return;
        }
        if !activate {
            return;
        }
        match cells[self.sel].spot {
            Spot::ToList => self.open_list(),
            Spot::ToggleMap => self.toggle_map(),
            Spot::Control => {
                let avail = self.live_actions(&cells[self.sel]);
                if avail.is_empty() {
                    self.status = "That control is only in the Play map".into();
                } else {
                    self.start_learning(avail[self.sub % avail.len()]);
                }
            }
        }
    }

    /// The device diagram on the framebuffer (the Slint front end draws its own).
    fn draw_layout(&self, fb: &mut FrameBuffer) {
        let v = self.controls_view();
        let (ax, ay, aw, ah) = (16, 44, WIDTH as i32 - 32, HEIGHT as i32 - 44 - 60);
        let fit = |t: &str, px: i32| -> String { t.chars().take((px / 6).max(0) as usize).collect() };
        for c in &v.cells {
            let (x, y, w, h) = (ax + (c.x * aw as f32) as i32 + 1, ay + (c.y * ah as f32) as i32 + 1, (c.w * aw as f32) as i32 - 2, (c.h * ah as f32) as i32 - 2);
            let style = if c.sel { PrimitiveStyle::with_fill(ACCENT) } else { PrimitiveStyle::with_stroke(if c.dim { FAINT } else { DIM }, 1) };
            Rectangle::new(Point::new(x, y), Size::new(w.max(1) as u32, h.max(1) as u32)).into_styled(style).draw(fb).ok();
            let ink = if c.sel { MonoTextStyle::new(&SPLEEN_6X12, BG) } else if c.dim { MonoTextStyle::new(&SPLEEN_6X12, DIM) } else { MonoTextStyle::new(&SPLEEN_6X12, INK) };
            Text::new(&fit(&c.label, w - 4), Point::new(x + 3, y + 11), ink).draw(fb).ok();
            if h >= 26 && !c.bound.is_empty() {
                Text::new(&fit(&c.bound, w - 4), Point::new(x + 3, y + 23), ink).draw(fb).ok();
            }
        }
        let small = MonoTextStyle::new(&SPLEEN_6X12, INK);
        let dim = MonoTextStyle::new(&SPLEEN_6X12, DIM);
        let max = WIDTH as i32 - 32;
        Text::new(&fit(&v.detail, max), Point::new(16, ay + ah + 14), small).draw(fb).ok();
        Text::new(&fit(&v.unbound, max), Point::new(16, ay + ah + 28), dim).draw(fb).ok();
        Text::new(&fit(&if self.status.is_empty() { v.legend } else { self.status.clone() }, max), Point::new(16, ay + ah + 42), dim).draw(fb).ok();
    }

    fn display_rows(&self) -> Vec<(String, String, bool)> {
        self.rows()
            .into_iter()
            .map(|r| match r {
                Row::Map => ("Map".into(), format!("{}  (D-pad left / right)", self.ctx.name()), true),
                Row::Action(a) => {
                    let learning = self.learning.as_ref().is_some_and(|l| l.action == a);
                    (a.name(), if learning { "press / move now...".into() } else { self.bound(a) }, false)
                }
                Row::Layout => ("Controls layout".into(), "select".into(), true),
                Row::Reset => ("Reset this map".into(), "L1 + SELECT".into(), false),
            })
            .collect()
    }

    fn save(&mut self) {
        if let Err(e) = controller_map::shared().save() {
            self.status = format!("Couldn't save: {e}");
        }
    }

    fn start_learning(&mut self, action: Action) {
        let pad = controller_map::shared();
        if !pad.connected.load(Ordering::Relaxed) {
            self.status = "No controller connected".into();
            return;
        }
        let rest = pad.raw.lock().map(|r| *r).unwrap_or_default();
        pad.learning.store(true, Ordering::Relaxed);
        self.learning = Some(Learning { action, rest, since: Instant::now() });
        self.status = format!("{}: press a button or move a stick", action.name());
    }

    fn stop_learning(&mut self) {
        controller_map::shared().learning.store(false, Ordering::Relaxed);
        self.learning = None;
    }

    fn poll_learning(&mut self) {
        let Some(l) = &self.learning else { return };
        let pad = controller_map::shared();
        let now = pad.raw.lock().map(|r| *r).unwrap_or_default();
        if let Some(el) = detect(&l.rest, &now, l.action) {
            let action = l.action;
            if let Ok(mut m) = pad.map.lock() {
                m.learn(self.ctx, action, el);
            }
            self.stop_learning();
            self.save();
            self.sub += 1;
            self.status = format!("{} -> {}", action.name(), el.name());
        } else if l.since.elapsed().as_secs_f32() > LEARN_TIMEOUT_S {
            self.stop_learning();
            self.status = "Learn timed out".into();
        }
    }

    fn live(&self) -> (String, bool, Snapshot) {
        let pad = controller_map::shared();
        let connected = pad.connected.load(Ordering::Relaxed);
        let name = if connected { pad.name.lock().map(|n| n.clone()).unwrap_or_default() } else { "No controller connected".into() };
        (name, connected, pad.raw.lock().map(|r| *r).unwrap_or_default())
    }
}

impl App for ControllerSetupApp {
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        self.display_rows()
    }
    fn slint_selected(&self) -> usize {
        self.list.selected
    }
    fn slint_windowed_rows(&mut self, visible: usize) -> (Vec<(String, String, bool)>, usize, bool, bool) {
        let rows = self.display_rows();
        if rows.is_empty() || visible == 0 {
            return (rows, 0, false, false);
        }
        let (start, end) = self.list.centered_scroll_window(visible, rows.len());
        (rows[start..end].to_vec(), self.list.selected - start, start > 0, end < rows.len())
    }

    fn slint_extra(&mut self) -> crate::app::SlintExtra {
        let (name, connected, raw) = self.live();
        crate::app::SlintExtra::Controller(crate::app::ControllerExtra {
            name,
            connected,
            map: self.ctx.name().to_string(),
            learning: self.learning.as_ref().map(|l| l.action.name()).unwrap_or_default(),
            buttons: raw.buttons.to_vec(),
            axes: raw.axes.to_vec(),
            status: self.status.clone(),
            controls: (self.page == Page::Layout).then(|| self.controls_view()),
        })
    }

    /// Opens on the device diagram: the quickest way to see what every control does.
    fn on_enter(&mut self) {
        self.page = Page::Layout;
        self.sel = controls().iter().position(|c| c.actions == [Action::Select]).unwrap_or(0);
        self.sub = 0;
    }

    fn hint(&self) -> String {
        match self.page {
            Page::Layout => "\u{2191}\u{2193}\u{25C0}\u{25B6} MOVE \u{B7} SELECT LEARN \u{B7} L1 + SELECT LIST".into(),
            Page::List => crate::app::hints::LIST.into(),
        }
    }

    fn on_exit(&mut self) {
        // Never leave the controller deaf because the screen was left mid-learn.
        self.stop_learning();
    }

    fn tick(&mut self, input: &Input) {
        self.poll_learning();
        if self.learning.is_none() && self.page == Page::Layout {
            self.tick_layout(input);
            return;
        }
        let rows = self.rows();
        if self.learning.is_some() {
            if input.knob2_press || (self.page == Page::Layout && input.knob1_press) {
                self.stop_learning();
                self.status = "Cancelled".into();
            }
            return;
        }
        self.list.navigate_input(input, rows.len(), self.nav_speed.get() as i32);
        let Some(&row) = rows.get(self.list.selected) else { return };
        match row {
            Row::Map => {
                if input.knob2 != 0 || input.knob2_press {
                    self.ctx = if self.ctx == Context::Navigate { Context::Play } else { Context::Navigate };
                    self.list.selected = 0;
                }
            }
            Row::Layout => {
                if input.knob1_press || input.knob2_press || input.knob2 > 0 {
                    self.page = Page::Layout;
                }
            }
            Row::Action(a) => {
                if input.knob2_press || input.knob2 > 0 {
                    self.start_learning(a);
                } else if input.knob2 < 0 {
                    if let Ok(mut m) = controller_map::shared().map.lock() {
                        m.clear(self.ctx, a);
                    }
                    self.save();
                    self.status = format!("{} cleared", a.name());
                }
            }
            Row::Reset => {
                if input.knob2_press {
                    if let Ok(mut m) = controller_map::shared().map.lock() {
                        m.reset(self.ctx);
                    }
                    self.save();
                    self.status = format!("{} map reset to defaults", self.ctx.name());
                }
            }
        }
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        Rectangle::new(Point::new(0, 0), Size::new(WIDTH as u32, HEIGHT as u32)).into_styled(PrimitiveStyle::with_fill(BG)).draw(fb).ok();
        Text::new("Controller", Point::new(16, 30), MonoTextStyle::new(&SPLEEN_16X32, INK)).draw(fb).ok();
        if self.page == Page::Layout {
            self.draw_layout(fb);
            return;
        }
        let rows: Vec<(String, String)> = self.display_rows().into_iter().map(|(a, b, _)| (a, b)).collect();
        self.list.draw_themed(fb, 16, 44, 24, 11, &rows, BG, DIM, ACCENT);

        let (name, connected, raw) = self.live();
        let small = MonoTextStyle::new(&SPLEEN_6X12, INK);
        let dim = MonoTextStyle::new(&SPLEEN_6X12, DIM);
        let (px, py) = (400, 44);
        Text::new(&name, Point::new(px, py), if connected { small } else { dim }).draw(fb).ok();
        for (i, label) in BUTTON_NAMES.iter().enumerate() {
            let x = px + (i as i32 % 2) * 112;
            let y = py + 10 + (i as i32 / 2) * 14;
            let fill = if raw.buttons[i] { ACCENT } else { FAINT };
            Rectangle::new(Point::new(x, y), Size::new(8, 8)).into_styled(PrimitiveStyle::with_fill(fill)).draw(fb).ok();
            let short: String = label.chars().take(16).collect();
            Text::new(&short, Point::new(x + 12, y + 8), if raw.buttons[i] { small } else { dim }).draw(fb).ok();
        }
        for (i, label) in AXIS_NAMES.iter().enumerate() {
            let y = py + 142 + i as i32 * 14;
            let v = raw.axes[i];
            Text::new(label, Point::new(px, y + 8), dim).draw(fb).ok();
            Rectangle::new(Point::new(px + 90, y + 2), Size::new(120, 6)).into_styled(PrimitiveStyle::with_fill(FAINT)).draw(fb).ok();
            let (x0, w) = if i >= 4 { (px + 90, (v.clamp(0.0, 1.0) * 120.0) as i32) } else if v >= 0.0 { (px + 150, (v.min(1.0) * 60.0) as i32) } else { (px + 150 + (v.max(-1.0) * 60.0) as i32, (-v.max(-1.0) * 60.0) as i32) };
            Rectangle::new(Point::new(x0, y + 2), Size::new(w.max(1) as u32, 6)).into_styled(PrimitiveStyle::with_fill(ACCENT)).draw(fb).ok();
        }
        let hint = if self.learning.is_some() { self.status.clone() } else if !self.status.is_empty() { self.status.clone() } else { "L1+SELECT: learn   D-pad left: clear".into() };
        Text::new(&hint, Point::new(16, 337), small).draw(fb).ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pad state is one process-wide singleton; tests that touch it take turns.
    static PAD_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    fn lock() -> std::sync::MutexGuard<'static, ()> {
        PAD_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn app() -> ControllerSetupApp {
        ControllerSetupApp::new(Arc::new(AtomicF32::new(1.0)))
    }

    #[test]
    fn learning_binds_what_the_controller_does_and_cancels_cleanly() {
        let _g = lock();
        let pad = controller_map::shared();
        let mut a = app();
        // Rows: Map, Controls layout, then the first action (D-pad up).
        a.list.selected = 2;
        pad.connected.store(true, Ordering::Relaxed);
        *pad.raw.lock().unwrap() = Snapshot::default();
        a.tick(&Input { knob2_press: true, ..Default::default() });
        assert!(a.learning.is_some() && pad.learning.load(Ordering::Relaxed), "learning mutes the map");
        let mut s = Snapshot::default();
        s.buttons[controller_map::b::L3 as usize] = true;
        *pad.raw.lock().unwrap() = s;
        a.tick(&Input::default());
        assert!(a.learning.is_none() && !pad.learning.load(Ordering::Relaxed));
        assert_eq!(pad.map.lock().unwrap().elements_for(Context::Navigate, Action::NavUp), vec![controller_map::Element::Button(controller_map::b::L3)]);

        *pad.raw.lock().unwrap() = Snapshot::default();
        a.tick(&Input { knob2_press: true, ..Default::default() });
        a.tick(&Input { knob2_press: true, ..Default::default() });
        assert!(a.learning.is_none() && !pad.learning.load(Ordering::Relaxed), "second press cancels");
        a.tick(&Input { knob2: -1, ..Default::default() });
        assert!(pad.map.lock().unwrap().elements_for(Context::Navigate, Action::NavUp).is_empty(), "turn left clears");
        pad.map.lock().unwrap().reset(Context::Navigate);
        pad.connected.store(false, Ordering::Relaxed);
    }

    fn key(dx: i32, dy: i32) -> Input {
        Input { nav_x: dx, knob2: dx, navigation_steps: dy, ..Default::default() }
    }

    fn cell_for(a: &ControllerSetupApp, label: &str) -> crate::app::ControlCellView {
        a.controls_view().cells.into_iter().find(|c| c.label == label).unwrap_or_else(|| panic!("no cell {label}"))
    }

    #[test]
    fn the_diagram_names_each_control_from_the_live_map_and_the_context() {
        let _g = lock();
        let mut a = app();
        a.on_enter();
        assert_eq!(a.page, Page::Layout, "the app opens on the diagram");
        let v = a.controls_view();
        assert_eq!(v.cells.iter().filter(|c| c.label.starts_with("Pad ")).count(), 16, "all 16 pads are drawn");
        for f in ["F1", "F2", "F3", "F4", "Home", "Up", "Down", "Left", "Right", "Select"] {
            assert!(v.cells.iter().any(|c| c.label == f), "{f} is on the diagram");
        }
        // The default Navigate map has no joystick, hands or shoulders.
        for c in v.cells.iter().filter(|c| ["L1", "R1", "JOYSTICK", "HAND L", "HAND R"].contains(&c.label.as_str())) {
            assert!(c.dim && c.bound == "play map", "{} is dimmed in the Navigate map", c.label);
        }
        let pad = controller_map::shared();
        let touchpad = pad.map.lock().unwrap().elements_for(Context::Navigate, Action::Select);
        assert_eq!(cell_for(&a, "Select").bound, touchpad.iter().map(|e| e.name()).collect::<Vec<_>>().join(", "), "the cell shows the live binding");
        assert!(a.controls_view().detail.contains("Reset (L1 + tap)"), "reset is shown as L1 + the centre click: {}", a.controls_view().detail);
        // Switching to the Play map brings the instrument controls back.
        a.toggle_map();
        let play = a.controls_view();
        assert!(play.cells.iter().all(|c| !c.dim), "every control is live in the Play map");
        assert!(play.cells.iter().find(|c| c.label == "JOYSTICK").unwrap().bound.contains("Right stick"));
        assert!(play.legend.starts_with("Play map"));
    }

    #[test]
    fn unbound_actions_are_listed_so_they_can_be_assigned() {
        let _g = lock();
        let mut a = app();
        let pad = controller_map::shared();
        pad.map.lock().unwrap().reset(Context::Navigate);
        let before = a.controls_view().unbound;
        pad.map.lock().unwrap().clear(Context::Navigate, Action::Home);
        let after = a.controls_view().unbound;
        assert!(after.contains("Home") && after.starts_with("Unbound"), "{after}");
        assert_ne!(before, after);
        assert_eq!(cell_for(&a, "Home").bound, "-");
        pad.map.lock().unwrap().reset(Context::Navigate);
        a.page = Page::Layout;
    }

    #[test]
    fn the_dpad_walks_the_diagram_and_select_learns_the_control_under_it() {
        let _g = lock();
        let pad = controller_map::shared();
        let mut a = app();
        a.on_enter();
        let at = |a: &ControllerSetupApp| a.controls_view().cells.iter().position(|c| c.sel).unwrap();
        let centre = at(&a);
        a.tick(&key(1, 0));
        assert!(cell_for(&a, "Right").sel, "right of the centre is Right");
        a.tick(&key(-1, 0));
        a.tick(&key(0, -1));
        assert!(cell_for(&a, "Up").sel, "above the centre is Up");
        a.tick(&key(0, 1));
        assert_eq!(at(&a), centre);
        // Learn: select on a live control starts the same learn flow as the list.
        pad.connected.store(true, Ordering::Relaxed);
        *pad.raw.lock().unwrap() = Snapshot::default();
        a.tick(&key(0, -1));
        a.tick(&Input { knob1_press: true, ..Default::default() });
        assert_eq!(a.learning.as_ref().map(|l| l.action), Some(Action::NavUp));
        assert_eq!(cell_for(&a, "Up").bound, "press now");
        let mut s = Snapshot::default();
        s.buttons[controller_map::b::L3 as usize] = true;
        *pad.raw.lock().unwrap() = s;
        a.tick(&Input::default());
        assert!(a.learning.is_none());
        assert_eq!(cell_for(&a, "Up").bound, controller_map::Element::Button(controller_map::b::L3).name());
        // A dimmed control cannot be learned from the Navigate map.
        *pad.raw.lock().unwrap() = Snapshot::default();
        a.sel = controls().iter().position(|c| c.hw == "L1").unwrap();
        a.tick(&Input { knob1_press: true, ..Default::default() });
        assert!(a.learning.is_none() && a.status.contains("Play"), "{}", a.status);
        // L1 + select goes back to the list; touching the LIST button does too.
        a.tick(&Input { knob2_press: true, ..Default::default() });
        assert_eq!(a.page, Page::List);
        a.page = Page::Layout;
        let list = controls().iter().position(|c| c.spot == Spot::ToList).unwrap();
        a.tick(&Input { board_touch: Some((list as i32, CTL_TOUCH, 0)), ..Default::default() });
        assert_eq!(a.page, Page::List, "one tap on LIST");
        pad.map.lock().unwrap().reset(Context::Navigate);
        pad.connected.store(false, Ordering::Relaxed);
    }

    #[test]
    fn a_tap_selects_a_control_and_a_second_tap_learns_it() {
        let _g = lock();
        let pad = controller_map::shared();
        let mut a = app();
        a.on_enter();
        pad.connected.store(true, Ordering::Relaxed);
        *pad.raw.lock().unwrap() = Snapshot::default();
        let home = controls().iter().position(|c| c.actions == [Action::Home]).unwrap() as i32;
        a.tick(&Input { board_touch: Some((home, CTL_TOUCH, 0)), ..Default::default() });
        assert!(cell_for(&a, "Home").sel && a.learning.is_none(), "the first tap only selects");
        a.tick(&Input { board_touch: Some((home, CTL_TOUCH, 0)), ..Default::default() });
        assert_eq!(a.learning.as_ref().map(|l| l.action), Some(Action::Home), "the second tap starts learning");
        a.tick(&Input { knob2_press: true, ..Default::default() });
        assert!(a.learning.is_none());
        let map = controls().iter().position(|c| c.spot == Spot::ToggleMap).unwrap() as i32;
        a.tick(&Input { board_touch: Some((map, CTL_TOUCH, 0)), ..Default::default() });
        assert_eq!(a.ctx, Context::Play, "the MAP button switches maps on one tap");
        pad.connected.store(false, Ordering::Relaxed);
    }

    #[test]
    fn the_diagram_and_its_hint_keep_the_control_contract() {
        let _g = lock();
        let mut a = app();
        a.on_enter();
        assert!(crate::contract::hint_problems(&a.hint()).is_empty(), "{:?}", crate::contract::hint_problems(&a.hint()));
        a.open_list();
        assert!(crate::contract::hint_problems(&a.hint()).is_empty());
        // Every cell is inside the diagram and no two controls overlap.
        let c = controls();
        for (i, x) in c.iter().enumerate() {
            assert!(x.x >= 0.0 && x.y >= 0.0 && x.x + x.w <= GRID_W && x.y + x.h <= GRID_H, "{} is off the diagram", x.hw);
            for y in &c[i + 1..] {
                let apart = x.x + x.w <= y.x + 0.01 || y.x + y.w <= x.x + 0.01 || x.y + x.h <= y.y + 0.01 || y.y + y.h <= x.y + 0.01;
                assert!(apart, "{} overlaps {}", x.hw, y.hw);
            }
        }
        // Every action the list offers has a place on the diagram, so nothing is unassignable.
        for act in Action::all().into_iter().filter(|a| *a != Action::Reset) {
            assert!(c.iter().any(|x| x.actions.contains(&act)), "{act:?} has no control on the diagram");
        }
    }

    #[test]
    fn the_play_map_lists_the_instrument_controls() {
        let _g = lock();
        let mut a = app();
        let nav = a.rows().len();
        a.tick(&Input { knob2: 1, ..Default::default() });
        assert_eq!(a.ctx, Context::Play);
        assert!(a.rows().len() > nav, "joystick, hands and shoulders appear");
        let rows = a.display_rows();
        assert!(rows.iter().any(|r| r.0 == "Joystick X" && r.1.contains("Right stick")), "the right stick is the joystick");
        let hand = rows.iter().find(|r| r.0 == "Left hand sensor").expect("the hand sensor is still listed, so it can be learned");
        assert!(!hand.1.contains("L2"), "but L2 is unbound by default now: {}", hand.1);
    }
}

/// Builds the app from the shared services (see `AppContext` and
/// registry.rs) -- the one entry point the app registry needs, so this
/// file can be dropped in or removed without editing anything else.
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn crate::app::App> {
    Box::new(ControllerSetupApp::new(ctx.named("nav_speed")))
}
