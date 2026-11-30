//! The wide canvas: an app whose picture is wider than the 800 px screen, panned by the platter, the slider along the
//! bottom, a finger on the background, a flick or the D-pad. Docs: `docs/WIDE_CANVAS.md`.
//!
//! An app opts in with `App::wide()` (its `WideSpec`: panel names and widths) and `App::paint_window(view_x, w, h)`:
//! it paints only the 800 x 432 window, with the canvas shifted left by `view_x` (never a 3584 px image). Everything
//! else is here and shared, so every wide app pans the same way:
//!
//! * `Pan`: the offset, the snap to a panel, momentum, the finger and slider drags, the platter mapping and the
//!   motor's detents. No allocation, no locking, no clock of its own (`tick` takes `dt`), so it is deterministic.
//! * `PanSettings`: turns per panel, direction, momentum, detents (stable labels, defaults, round trip).
//! * `platter_owner`: who drives the platter this frame (a finger on the slider, then the hold modifier, then an
//!   app that uses the platter itself, then the wide app's pan).
//! * `draw_chrome`: the edge strips and the slider, drawn by this one piece of code in the house look.
//! * `WideShell`: the host side. It owns one `Pan` per wide app, turns pointer events into pans or into the app's
//!   own touches (the view offset is latched at the press), and composes the frame.

#[allow(unused_imports)]
use crate::ui_kit::wide_kit::{accent, fill};

use crate::apps::pedalboard::canvas::{mix, Canvas};
use crate::platter::{Haptic, Motor, Reading};
use crate::ui_kit::{self, Face};
use std::collections::HashMap;
use std::f64::consts::TAU;

/// The window the app paints, in pixels.
pub const VIEW_W: i32 = 800;
pub const VIEW_H: i32 = 432;
/// The content window: the strip of the picture the panels live in (below the header, above the slider).
pub const CONTENT_Y0: i32 = 52;
pub const CONTENT_Y1: i32 = 372;
/// The slider along the bottom: a track 784 px wide and a thumb 48 px tall.
pub const SLIDER_Y: i32 = 380;
pub const SLIDER_H: i32 = 48;
pub const TRACK_X: i32 = 8;
pub const TRACK_W: i32 = 784;
/// The platter-mode tile at the right end of the bar, shown only for an app that keeps the platter; the track gives up
/// this width and the gap.
pub const TOGGLE_W: i32 = 128;
pub const TOGGLE_GAP: i32 = 8;
/// A press that moves less than this many pixels is a tap, not a pan.
pub const SLOP: f32 = 8.0;
/// A finger that has not moved for this long (s) before it lifts is not flicking.
pub const STALE_S: f64 = 0.1;
/// Momentum decays with this time constant (seconds), and stops under `COAST_STOP` px/s.
pub const MOMENTUM_TAU: f32 = 0.25;
pub const COAST_STOP: f32 = 60.0;
/// A release faster than this (px/s) goes one panel further.
pub const FLICK_V: f32 = 300.0;
/// The settle spring (rad/s, critically damped).
const SETTLE_W: f32 = 16.0;
/// The detent strength and the wall strength the shell asks of the motor (mN m: estimates, never felt on a motor).
pub const DETENT_MNM: f32 = 1.5;
pub const STOP_MNM: f32 = 3.0;
pub const TORQUE_LIMIT_MNM: f32 = 4.0;

/// One panel of the canvas. The name is what the slider shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Panel {
    pub name: &'static str,
    pub width: i32,
}

/// The canvas of a wide app: its panels left to right, the gap between them and the margin that shows of the
/// neighbours when a panel rests (the gap plus a peek).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WideSpec {
    pub panels: &'static [Panel],
    pub gap: i32,
    pub margin: i32,
}

impl WideSpec {
    pub fn count(&self) -> usize {
        self.panels.len()
    }
    /// The canvas x where panel `i` starts.
    pub fn origin(&self, i: usize) -> i32 {
        self.panels.iter().take(i.min(self.count())).map(|p| p.width + self.gap).sum()
    }
    pub fn canvas_w(&self) -> i32 {
        self.origin(self.count()) - self.gap
    }
    /// The distance between two neighbouring panels' starts (the first pair's, panels are meant to be alike).
    pub fn pitch(&self) -> f32 {
        if self.count() > 1 {
            (self.origin(1) - self.origin(0)) as f32
        } else {
            1.0
        }
    }
    /// The view offset (canvas x at the window's left edge) with panel `i` centred in a window `view_w` wide.
    pub fn rest_offset(&self, i: usize, view_w: i32) -> f32 {
        let i = i.min(self.count().saturating_sub(1));
        self.origin(i) as f32 - (view_w - self.panels[i].width) as f32 / 2.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    /// Clockwise moves the content to the left, as scrolling a page does.
    Natural,
    Reversed,
}

/// The pan settings. Stable labels and defaults: `docs/WIDE_CANVAS.md`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanSettings {
    /// Panels per turn is this number, i.e. `1 / turns` turn per panel: 1 to 8 (a quarter turn per panel = 4).
    pub detents: u8,
    pub dir: Dir,
    pub momentum: bool,
    pub haptic: bool,
}

impl Default for PanSettings {
    fn default() -> Self {
        PanSettings { detents: 4, dir: Dir::Natural, momentum: true, haptic: true }
    }
}

pub const LABEL_TURNS: &str = "Pan: Turns per panel";
pub const LABEL_DIR: &str = "Pan: Direction";
pub const LABEL_MOMENTUM: &str = "Pan: Momentum";
pub const LABEL_DETENTS: &str = "Pan: Detents";
pub const PAN_ROWS: usize = 4;

impl PanSettings {
    pub fn turns_per_panel(&self) -> f32 {
        1.0 / self.detents.clamp(1, 8) as f32
    }
    fn sign(&self) -> f32 {
        if self.dir == Dir::Natural {
            1.0
        } else {
            -1.0
        }
    }
    /// The four rows (label, value) a settings page shows.
    pub fn rows(&self) -> [(&'static str, String); PAN_ROWS] {
        [
            (LABEL_TURNS, if self.detents <= 1 { "1 turn".to_string() } else { format!("1/{} turn", self.detents.clamp(1, 8)) }),
            (LABEL_DIR, if self.dir == Dir::Natural { "Natural" } else { "Reversed" }.to_string()),
            (LABEL_MOMENTUM, if self.momentum { "On" } else { "Off" }.to_string()),
            (LABEL_DETENTS, if self.haptic { "On" } else { "Off" }.to_string()),
        ]
    }
    /// Where each row sits on its own range, for the menu's bars (0..1).
    pub fn norms(&self) -> [f32; PAN_ROWS] {
        [(self.detents.clamp(1, 8) - 1) as f32 / 7.0, (self.dir == Dir::Reversed) as u8 as f32, self.momentum as u8 as f32, self.haptic as u8 as f32]
    }
    /// One step of row `i` (0 to 3); a step of 0 changes nothing.
    pub fn adjust(&mut self, i: usize, delta: i32) {
        if delta == 0 {
            return;
        }
        match i {
            0 => self.detents = (self.detents as i32 + delta.signum()).clamp(1, 8) as u8,
            1 => self.dir = if delta > 0 { Dir::Reversed } else { Dir::Natural },
            2 => self.momentum = delta > 0,
            3 => self.haptic = delta > 0,
            _ => {}
        }
    }
    pub fn reset(&mut self, i: usize) {
        let d = PanSettings::default();
        match i {
            0 => self.detents = d.detents,
            1 => self.dir = d.dir,
            2 => self.momentum = d.momentum,
            3 => self.haptic = d.haptic,
            _ => {}
        }
    }
    /// Reads rows back (as `rows` wrote them); labels it does not know are skipped, values it cannot read keep the
    /// current setting.
    pub fn from_rows(rows: &[(String, String)]) -> PanSettings {
        let mut s = PanSettings::default();
        for (l, v) in rows {
            let v = v.trim().to_lowercase();
            match l.as_str() {
                LABEL_TURNS => {
                    if v.starts_with("1 turn") {
                        s.detents = 1;
                    } else if let Some(n) = v.strip_prefix("1/").and_then(|r| r.split_whitespace().next()).and_then(|n| n.parse::<u8>().ok()) {
                        s.detents = n.clamp(1, 8);
                    }
                }
                LABEL_DIR => s.dir = if v == "reversed" { Dir::Reversed } else { Dir::Natural },
                LABEL_MOMENTUM => s.momentum = v != "off",
                LABEL_DETENTS => s.haptic = v != "off",
                _ => {}
            }
        }
        s
    }
}

/// Who drives the platter this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    /// A finger is on the slider: the platter scrubs the pan finely, whatever the app does.
    Slider,
    /// The hold modifier is down: the platter pans, the app sees no hand.
    Modifier,
    /// The player switched the platter to PAN with the tile in the bar: an app that keeps the platter gives it up
    /// until the tile is tapped again.
    Toggle,
    /// The app uses the platter itself (Scribble, Etch, FATHOM): it keeps it.
    App,
    /// A wide app that does not use the platter: the platter is its pan.
    Platter,
    /// Not a wide app: nothing here applies.
    None,
}

impl Owner {
    /// Whether the platter turns the pan.
    pub fn pans(self) -> bool {
        matches!(self, Owner::Slider | Owner::Modifier | Owner::Toggle | Owner::Platter)
    }
}

/// The priority rule, in one place: a finger on the slider, then the modifier, then an app that keeps the platter,
/// then a wide app's pan. A canvas that is not wide never takes the platter.
pub fn platter_owner(wide: bool, slider_finger: bool, modifier: bool, app_keeps_platter: bool) -> Owner {
    platter_owner_with(wide, slider_finger, modifier, false, app_keeps_platter)
}

/// The same rule with the bar's platter-mode tile: a finger on the slider, the modifier, the tile set to PAN (only an
/// app that keeps the platter has the tile), an app that keeps the platter, then the wide app's pan.
pub fn platter_owner_with(wide: bool, slider_finger: bool, modifier: bool, toggled: bool, app_keeps_platter: bool) -> Owner {
    if !wide {
        Owner::None
    } else if slider_finger {
        Owner::Slider
    } else if modifier {
        Owner::Modifier
    } else if app_keeps_platter && toggled {
        Owner::Toggle
    } else if app_keeps_platter {
        Owner::App
    } else {
        Owner::Platter
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    Rest,
    /// Free coasting after a release; `target` is the panel it will settle on.
    Coast { target: usize },
    Settle(usize),
    Dragging,
    Hand,
}

/// The pan of one wide app.
#[derive(Clone, Debug)]
pub struct Pan {
    spec: &'static WideSpec,
    view_w: i32,
    offset: f32,
    vel: f32,
    mode: Mode,
    hand: bool,
    anchor_angle: f64,
    anchor_offset: f32,
    /// 0..1, set when the player pushes against an end; the chrome flashes it.
    pulse: f32,
    /// `Some(pans)` for an app that keeps the platter: the bar shows the platter-mode tile, set to PAN when true.
    toggle: Option<bool>,
}

impl Pan {
    pub fn new(spec: &'static WideSpec, view_w: i32) -> Pan {
        Pan { spec, view_w, offset: spec.rest_offset(0, view_w), vel: 0.0, mode: Mode::Rest, hand: false, anchor_angle: 0.0, anchor_offset: 0.0, pulse: 0.0, toggle: None }
    }
    pub fn spec(&self) -> &'static WideSpec {
        self.spec
    }
    /// Canvas pixels at the window's left edge; the margin (negative) at panel 0.
    pub fn offset(&self) -> f32 {
        self.offset
    }
    pub fn velocity(&self) -> f32 {
        self.vel
    }
    pub fn mode(&self) -> Mode {
        self.mode
    }
    pub fn panel_count(&self) -> usize {
        self.spec.count()
    }
    pub fn min_offset(&self) -> f32 {
        self.spec.rest_offset(0, self.view_w)
    }
    pub fn max_offset(&self) -> f32 {
        self.spec.rest_offset(self.spec.count().saturating_sub(1), self.view_w)
    }
    pub fn pulse(&self) -> f32 {
        self.pulse
    }
    /// The panel nearest the view.
    pub fn current_panel(&self) -> usize {
        self.nearest(self.offset)
    }
    fn nearest(&self, off: f32) -> usize {
        (0..self.spec.count()).min_by(|a, b| (self.spec.rest_offset(*a, self.view_w) - off).abs().total_cmp(&(self.spec.rest_offset(*b, self.view_w) - off).abs())).unwrap_or(0)
    }
    /// The panel the view is heading for (the one it settles on), or the nearest when it is not heading anywhere.
    pub fn target_panel(&self) -> usize {
        match self.mode {
            Mode::Settle(t) | Mode::Coast { target: t } => t,
            _ => self.current_panel(),
        }
    }
    /// The first and last panel that show in the window, and how far the view has scrolled (0 at panel 0, 1 at the last).
    pub fn visible(&self) -> (usize, usize, f32) {
        let (l, r) = (self.offset, self.offset + self.view_w as f32);
        let n = self.spec.count();
        let first = (0..n).find(|i| (self.spec.origin(*i) + self.spec.panels[*i].width) as f32 > l).unwrap_or(n - 1);
        let last = (0..n).rev().find(|i| (self.spec.origin(*i) as f32) < r).unwrap_or(0);
        let span = (self.max_offset() - self.min_offset()).max(1.0);
        (first, last.max(first), ((self.offset - self.min_offset()) / span).clamp(0.0, 1.0))
    }
    /// A canvas x for a window x (the app's coordinates).
    pub fn to_canvas(&self, x: f32) -> f32 {
        x + self.offset
    }
    fn clamp(&mut self) {
        let (lo, hi) = (self.min_offset(), self.max_offset());
        if self.offset <= lo {
            self.offset = lo;
            if self.vel < 0.0 {
                self.vel = 0.0;
            }
        }
        if self.offset >= hi {
            self.offset = hi;
            if self.vel > 0.0 {
                self.vel = 0.0;
            }
        }
    }
    /// Go to panel `i` (clamped): at once, or by the settle spring.
    pub fn snap_to_panel(&mut self, i: usize, animated: bool) {
        let i = i.min(self.spec.count().saturating_sub(1));
        if animated {
            self.mode = Mode::Settle(i);
        } else {
            self.offset = self.spec.rest_offset(i, self.view_w);
            self.vel = 0.0;
            self.mode = Mode::Rest;
        }
    }
    /// One panel left (`d` < 0) or right, animated, from the panel it is heading for. False at an end (the chrome pulses).
    pub fn nudge_panel(&mut self, d: i32) -> bool {
        let t = self.target_panel() as i32;
        let n = t + d.signum();
        if n < 0 || n >= self.spec.count() as i32 {
            self.pulse = 1.0;
            return false;
        }
        self.snap_to_panel(n as usize, true);
        true
    }
    /// A finger took hold of the view: whatever was moving stops.
    pub fn grab(&mut self) {
        self.vel = 0.0;
        self.hand = false;
        self.mode = Mode::Dragging;
    }
    /// A finger moved the view by `dx` canvas pixels.
    pub fn drag(&mut self, dx: f32) {
        self.mode = Mode::Dragging;
        self.hand = false;
        let before = self.offset;
        self.offset += dx;
        self.clamp();
        if (before + dx - self.offset).abs() > 0.5 {
            self.pulse = 1.0;
        }
    }
    /// The same with the time since the last move, so a release knows how fast the finger was going (px/s).
    pub fn drag_timed(&mut self, dx: f32, dt: f32) {
        self.drag(dx);
        if dt > 1e-4 {
            let v = dx / dt;
            self.vel = 0.5 * self.vel + 0.5 * v;
        }
    }
    /// Shows the platter-mode tile (`Some`, set to PAN when true) or not (`None`).
    pub fn set_toggle(&mut self, t: Option<bool>) {
        self.toggle = t;
    }
    pub fn toggle(&self) -> Option<bool> {
        self.toggle
    }
    /// The slider track's width: the whole bar, less the platter-mode tile when there is one.
    pub fn track_w(&self) -> i32 {
        if self.toggle.is_some() {
            TRACK_W - TOGGLE_W - TOGGLE_GAP
        } else {
            TRACK_W
        }
    }
    /// The finger stopped before it lifted: no speed carries over.
    pub fn stop_velocity(&mut self) {
        self.vel = 0.0;
    }
    /// The thumb moved by a finger, with the time since the last move: the finger's speed is kept for a flick.
    pub fn set_from_thumb_timed(&mut self, thumb_left: f32, track_w: i32, dt: f32) {
        let (before, old) = (self.offset, self.vel);
        self.set_from_thumb(thumb_left, track_w);
        if dt > 1e-4 {
            self.vel = 0.5 * old + 0.5 * (self.offset - before) / dt;
        }
    }
    /// A finger on the slider's thumb: its left edge is at `thumb_left` (px from the track's left end).
    pub fn set_from_thumb(&mut self, thumb_left: f32, track_w: i32) {
        let (_, tw) = self.thumb(track_w);
        let travel = (track_w - tw).max(1) as f32;
        let frac = (thumb_left / travel).clamp(0.0, 1.0);
        self.mode = Mode::Dragging;
        self.hand = false;
        self.vel = 0.0;
        self.offset = self.min_offset() + frac * (self.max_offset() - self.min_offset());
    }
    /// The finger lifted off the background or the thumb: with `momentum` the finger's speed carries on and decays,
    /// then the view settles on a panel; without it, it settles at once on the nearest one.
    pub fn release(&mut self, momentum: bool) {
        self.hand = false;
        let v = self.vel;
        if momentum && v.abs() >= COAST_STOP {
            let from = self.nearest(self.offset);
            let mut t = self.nearest(self.offset + v * MOMENTUM_TAU);
            if v.abs() > FLICK_V {
                let n = self.spec.count();
                let next = if v > 0.0 { (0..n).find(|i| self.spec.rest_offset(*i, self.view_w) > self.offset + 1.0).unwrap_or(n - 1) } else { (0..n).rev().find(|i| self.spec.rest_offset(*i, self.view_w) < self.offset - 1.0).unwrap_or(0) };
                t = if v > 0.0 { t.max(next) } else { t.min(next) };
            }
            let _ = from;
            self.mode = Mode::Coast { target: t };
        } else {
            self.vel = 0.0;
            self.mode = Mode::Settle(self.nearest(self.offset));
        }
    }
    /// The finger left the slider: a flick carries on (with `momentum`) and settles on a panel, a slow lift settles on
    /// the nearest one.
    pub fn release_slider(&mut self, momentum: bool) {
        // a tap on a label has started the spring to that panel and the finger never moved the thumb: let it run
        if matches!(self.mode, Mode::Settle(_)) {
            return;
        }
        self.release(momentum);
    }
    /// The thumb: its left edge and width on a track `track_w` wide (the view's share of the canvas).
    pub fn thumb(&self, track_w: i32) -> (i32, i32) {
        let w = ((self.view_w as f32 / self.spec.canvas_w().max(1) as f32) * track_w as f32).round() as i32;
        let w = w.clamp(8, track_w);
        let span = (self.max_offset() - self.min_offset()).max(1.0);
        let x = ((self.offset - self.min_offset()) / span).clamp(0.0, 1.0) * (track_w - w) as f32;
        (x.round() as i32, w)
    }
    /// The x (from the track's left end) of the label of panel `i`: where the thumb's centre sits when it rests there.
    pub fn label_x(&self, i: usize, track_w: i32) -> i32 {
        let (_, tw) = self.thumb(track_w);
        let span = (self.max_offset() - self.min_offset()).max(1.0);
        let f = (self.spec.rest_offset(i, self.view_w) - self.min_offset()) / span;
        (tw as f32 / 2.0 + f * (track_w - tw) as f32).round() as i32
    }
    /// The panel whose label is nearest `x` (from the track's left end).
    pub fn panel_at_label(&self, x: f32, track_w: i32) -> usize {
        (0..self.spec.count()).min_by(|a, b| (self.label_x(*a, track_w) as f32 - x).abs().total_cmp(&(self.label_x(*b, track_w) as f32 - x).abs())).unwrap_or(0)
    }

    fn theta_at(&self, off: f32, sign: f32, spacing: f64) -> f64 {
        self.anchor_angle + sign as f64 * ((off - self.anchor_offset) / self.spec.pitch()) as f64 * spacing
    }

    /// One frame. `p` is the platter's reading, `owns` whether the platter turns the pan (see `platter_owner`).
    /// Returns the motor command when the shell is the platter's owner and the detents are on, else `None`.
    pub fn tick(&mut self, dt: f32, p: &Reading, s: &PanSettings, owns: bool) -> Option<Motor> {
        let dt = dt.clamp(0.0, 0.25);
        self.pulse = (self.pulse - dt / 0.4).max(0.0);
        let n = s.detents.clamp(1, 8);
        let spacing = TAU / n as f64;
        let sign = s.sign();
        let pitch = self.spec.pitch();
        if owns && p.present {
            if p.touched {
                if !self.hand {
                    self.hand = true;
                    self.anchor_angle = p.angle;
                    self.anchor_offset = self.offset;
                    self.vel = 0.0;
                }
                self.mode = Mode::Hand;
                let target = self.anchor_offset + sign * ((p.angle - self.anchor_angle) / spacing) as f32 * pitch;
                self.vel = sign * (p.velocity as f64 / spacing) as f32 * pitch;
                let before = target;
                self.offset = target;
                self.clamp();
                if (before - self.offset).abs() > 0.5 {
                    self.pulse = 1.0;
                    // the wall stops the platter; the view stays at the end and the hand's reference moves with it
                    self.anchor_angle = p.angle;
                    self.anchor_offset = self.offset;
                }
            } else if self.hand {
                self.hand = false;
                self.vel = sign * (p.velocity as f64 / spacing) as f32 * pitch;
                self.release(s.momentum);
            }
        } else if self.hand {
            self.hand = false;
            self.release(s.momentum);
        }
        // the animation: coast, then settle
        let mut left = dt;
        while left > 0.0 && matches!(self.mode, Mode::Coast { .. } | Mode::Settle(_)) {
            let h = left.min(0.004);
            left -= h;
            match self.mode {
                Mode::Coast { target } => {
                    let k = (-h / MOMENTUM_TAU).exp();
                    self.offset += self.vel * MOMENTUM_TAU * (1.0 - k);
                    self.vel *= k;
                    self.clamp();
                    if self.vel.abs() < COAST_STOP {
                        self.mode = Mode::Settle(target);
                    }
                }
                Mode::Settle(t) => {
                    let goal = self.spec.rest_offset(t, self.view_w);
                    let acc = SETTLE_W * SETTLE_W * (goal - self.offset) - 2.0 * SETTLE_W * self.vel;
                    self.vel += acc * h;
                    self.offset += self.vel * h;
                    self.clamp();
                    if (goal - self.offset).abs() < 0.25 && self.vel.abs() < 4.0 {
                        self.offset = goal;
                        self.vel = 0.0;
                        self.mode = Mode::Rest;
                    }
                }
                _ => {}
            }
        }
        // at rest the notch nearest the platter is panel `current`: the pan's zero follows the detent
        if owns && p.present && !p.touched && self.mode == Mode::Rest {
            self.anchor_angle = (p.angle / spacing).round() * spacing;
            self.anchor_offset = self.offset;
        }
        if !(owns && s.haptic && p.present) {
            return None;
        }
        let half = pitch * 0.5;
        let at_end = self.offset <= self.min_offset() + half || self.offset >= self.max_offset() - half;
        let haptic = if at_end {
            let (a, b) = (self.theta_at(self.min_offset(), sign, spacing), self.theta_at(self.max_offset(), sign, spacing));
            Haptic::Stops { lo: a.min(b), hi: a.max(b), strength: STOP_MNM }
        } else {
            Haptic::Detents { count: n as u16, strength: DETENT_MNM }
        };
        Some(Motor::feel(haptic, TORQUE_LIMIT_MNM))
    }
}

// ------------------------------------------------------------------------------------------------ the chrome

/// The slider's thumb and the label x's in window pixels.
pub fn slider_geometry(pan: &Pan) -> ((i32, i32), Vec<i32>) {
    let tw = pan.track_w();
    let (x, w) = pan.thumb(tw);
    ((TRACK_X + x, w), (0..pan.panel_count()).map(|i| TRACK_X + pan.label_x(i, tw)).collect())
}

/// Whether a window point is on the platter-mode tile (the bar's right end; only an app that keeps the platter has it).
pub fn on_toggle(x: f32, y: f32) -> bool {
    y >= (SLIDER_Y - 4) as f32 && y < VIEW_H as f32 && x >= (VIEW_W - TRACK_X - TOGGLE_W) as f32 && x < VIEW_W as f32
}

/// Whether a window point is on the slider's strip (a little taller than the thumb, so a thumb is easy to hit).
pub fn on_slider(x: f32, y: f32) -> bool {
    y >= (SLIDER_Y - 4) as f32 && y < VIEW_H as f32 && x >= 0.0 && x < VIEW_W as f32
}

/// Whether a window point is on a panel edge strip (x within the margin, inside the content window).
pub fn edge_strip(spec: &WideSpec, x: f32, y: f32) -> Option<i32> {
    if y < CONTENT_Y0 as f32 || y >= CONTENT_Y1 as f32 {
        return None;
    }
    if x >= 0.0 && x < spec.margin as f32 {
        Some(-1)
    } else if x >= (VIEW_W - spec.margin) as f32 && x < VIEW_W as f32 {
        Some(1)
    } else {
        None
    }
}

/// Draws the edge strips and the slider over a finished window picture. Flat tiles, one accent, nothing under 14 px.
pub fn draw_chrome(c: &mut Canvas, pan: &Pan) {
    let spec = pan.spec();
    let (lo, hi) = (pan.min_offset(), pan.max_offset());
    let m = spec.margin;
    let (more_l, more_r) = (pan.offset() > lo + 0.5, pan.offset() < hi - 0.5);
    let pulse = pan.pulse();
    // the strips: 55 % black over the neighbour's peek (flat alpha, not a gradient)
    for (x, more, dir) in [(0, more_l, -1.0f32), (VIEW_W - m, more_r, 1.0)] {
        c.rect_a(x, CONTENT_Y0, m, CONTENT_Y1 - CONTENT_Y0, 0x000000, 0.55);
        let mid = (CONTENT_Y0 + CONTENT_Y1) as f32 / 2.0;
        let cx = x as f32 + m as f32 / 2.0;
        if more {
            let tip = cx + 7.0 * dir;
            c.line(tip - 14.0 * dir, mid - 18.0, tip, mid, 3.0, accent());
            c.line(tip, mid, tip - 14.0 * dir, mid + 18.0, 3.0, accent());
        } else {
            // the end stop: a 2 px hairline on the canvas side of the strip (white-ish, brighter while it pulses)
            let hx = if dir < 0.0 { m - 6 } else { VIEW_W - m + 4 };
            let col = mix(ui_kit::LINE2, ui_kit::INK, pulse);
            c.rect(hx, CONTENT_Y0 + 8, 2, CONTENT_Y1 - CONTENT_Y0 - 16, col);
        }
    }
    // the slider
    ui_kit::tile(c, TRACK_X, SLIDER_Y, pan.track_w(), SLIDER_H, 8.0, ui_kit::TILE);
    let ((tx, tw), labels) = slider_geometry(pan);
    ui_kit::tile(c, tx, SLIDER_Y, tw, SLIDER_H, 8.0, mix(ui_kit::TILE, accent(), 0.33));
    c.rect(tx + 6, SLIDER_Y, tw - 12, 3, accent());
    c.rect(tx + 6, SLIDER_Y + SLIDER_H - 3, tw - 12, 3, accent());
    let cur = pan.current_panel();
    for (i, x) in labels.iter().enumerate() {
        let on = i == cur;
        ui_kit::text(c, spec.panels[i].name, *x, SLIDER_Y + SLIDER_H / 2 + 5, if on { Face::S14 } else { Face::M14 }, if on { ui_kit::INK } else { ui_kit::DIM }, 0, 1.5);
    }
    // the platter-mode tile: what the platter does now, always on screen (accent = it pans, flat = the app keeps it)
    if let Some(pans) = pan.toggle() {
        let (x, w) = (VIEW_W - TRACK_X - TOGGLE_W, TOGGLE_W);
        ui_kit::tile(c, x, SLIDER_Y, w, SLIDER_H, 8.0, if pans { accent() } else { ui_kit::TILE });
        ui_kit::text(c, "PLATTER", x + w / 2, SLIDER_Y + 19, Face::M14, if pans { ui_kit::INK } else { ui_kit::DIM }, 0, 1.5);
        ui_kit::text(c, if pans { "PANS VIEW" } else { "APP USES" }, x + w / 2, SLIDER_Y + 39, Face::S14, ui_kit::INK, 0, 1.0);
    }
}

// ------------------------------------------------------------------------------------------------ the shell side

#[derive(Clone, Copy, Debug, PartialEq)]
enum Gesture {
    None,
    /// A control of the app has the finger; its view offset was latched at the press.
    App { view_x: f32 },
    /// The thumb (or a tap on the track that turned into a drag): the finger's x less the grab point.
    Slider { grab: f32, last_t: f64 },
    /// A finger down on the slider strip that has not yet moved past `SLOP`: a lift here is a tap, and a tap lands
    /// exactly on the section under the finger (centred, no momentum). Past `SLOP` it becomes a `Slider` drag with
    /// `grab` (the thumb's grab point when it came down on the thumb, else the thumb's centre).
    BarTap { x0: f32, grab: f32 },
    /// A press on the platter-mode tile (it toggled on the press; the rest of the gesture is nothing).
    Toggle,
    /// A press on an edge strip: a tap pages, a drag pans.
    Strip { dir: i32, x0: f32 },
    /// A finger on the background: pans after `SLOP` px.
    Bg { x0: f32, last_x: f32, last_t: f64, moved: bool },
}

/// The host side of the wide canvas: one `Pan` per app (kept for the session, so reopening an app returns to the panel
/// it was left on), the pointer gestures, the priority rule and the finished frame. Testable without a window.
pub struct WideShell {
    pans: HashMap<String, Pan>,
    gesture: Gesture,
    modifier: bool,
    /// Per app: the platter-mode tile is set to PAN.
    pan_mode: HashMap<String, bool>,
    motor: Option<Motor>,
    owner: Owner,
}

impl Default for WideShell {
    fn default() -> Self {
        WideShell::new()
    }
}

impl WideShell {
    pub fn new() -> WideShell {
        WideShell { pans: HashMap::new(), gesture: Gesture::None, modifier: false, pan_mode: HashMap::new(), motor: None, owner: Owner::None }
    }
    /// The hold modifier (no hardware button is wired to it: `docs/WIDE_CANVAS.md` says why).
    pub fn set_modifier(&mut self, held: bool) {
        self.modifier = held;
    }
    /// The platter-mode tile of `name`: true when the platter pans the view instead of serving the app.
    pub fn platter_pans(&self, name: &str) -> bool {
        self.pan_mode.get(name).copied().unwrap_or(false)
    }
    /// Flips the platter-mode tile of `name` (the tile's tap; a host may bind a button to it too).
    pub fn toggle_platter(&mut self, name: &str) -> bool {
        let on = self.pan_mode.entry(name.to_string()).or_insert(false);
        *on = !*on;
        *on
    }
    pub fn pan_of(&mut self, app: &dyn crate::app::App, name: &str) -> Option<&mut Pan> {
        let spec = app.wide()?;
        Some(self.pans.entry(name.to_string()).or_insert_with(|| Pan::new(spec, VIEW_W)))
    }
    pub fn owner(&self) -> Owner {
        self.owner
    }
    /// The motor command of the last `step`: `Some` while the shell owns the platter and the detents are on.
    pub fn motor(&self) -> Option<Motor> {
        self.motor
    }
    /// True while a finger is on the slider.
    pub fn slider_finger(&self) -> bool {
        matches!(self.gesture, Gesture::Slider { .. })
    }

    /// One frame for the app on screen, before its `tick`: brings a panel into view when the app asks, hops on a
    /// D-pad request, applies the platter rule (the app's input reads "no hand" while the shell pans) and moves the
    /// pan. Returns the motor command for the platter, if the shell is commanding it.
    pub fn step(&mut self, app: &mut dyn crate::app::App, name: &str, input: &mut crate::app::Input, dt: f32) -> Option<Motor> {
        self.motor = None;
        let Some(spec) = app.wide() else {
            self.owner = Owner::None;
            return None;
        };
        let settings = app.pan_settings();
        let keeps = app.platter().is_some();
        let own_bar = app.wide_own_bar();
        let (modifier, slider) = (self.modifier, self.slider_finger());
        let toggled = keeps && !own_bar && self.platter_pans(name);
        let owner = platter_owner_with(true, slider, modifier, toggled, keeps);
        self.owner = owner;
        let pan = self.pans.entry(name.to_string()).or_insert_with(|| Pan::new(spec, VIEW_W));
        pan.set_toggle((keeps && !own_bar).then_some(toggled));
        if let Some(i) = app.focus_panel() {
            pan.snap_to_panel(i, true);
        }
        let hop = app.take_panel_hop();
        if hop != 0 {
            pan.nudge_panel(hop);
        }
        let reading = input.platter;
        if matches!(owner, Owner::Slider | Owner::Modifier | Owner::Toggle) {
            input.platter = Reading::default();
        }
        self.motor = pan.tick(dt, &reading, &settings, owner.pans());
        self.motor
    }

    /// The finished frame: the app's window at the pan's offset, with the edge strips and the slider on top.
    pub fn frame(&mut self, app: &mut dyn crate::app::App, name: &str) -> Option<crate::app::ScreenExtra> {
        let spec = app.wide()?;
        let modal = app.wide_modal();
        let keeps = app.platter().is_some() && !app.wide_own_bar();
        let toggled = keeps && self.pan_mode.get(name).copied().unwrap_or(false);
        let pan = self.pans.entry(name.to_string()).or_insert_with(|| Pan::new(spec, VIEW_W));
        pan.set_toggle(keeps.then_some(toggled));
        Some(compose(app, pan, modal))
    }

    /// A pointer event in window pixels (`-1, -1` is the lift), at `now` seconds. True: a wide app took it.
    pub fn pointer_at(&mut self, app: &mut dyn crate::app::App, name: &str, x: f32, y: f32, now: f64) -> bool {
        let Some(spec) = app.wide() else { return false };
        let settings = app.pan_settings();
        let modal = app.wide_modal();
        let pan = self.pans.entry(name.to_string()).or_insert_with(|| Pan::new(spec, VIEW_W));
        if x < 0.0 || y < 0.0 {
            let g = std::mem::replace(&mut self.gesture, Gesture::None);
            match g {
                Gesture::App { view_x } => {
                    app.slint_pointer_wide(-1.0, -1.0, view_x);
                }
                Gesture::Slider { last_t, .. } => {
                    // a finger that stopped before it lifted carries no speed
                    if now - last_t > STALE_S {
                        pan.stop_velocity();
                    }
                    pan.release_slider(settings.momentum);
                }
                Gesture::BarTap { x0, .. } => {
                    // a tap: the section whose name is nearest the finger, centred, by the settle spring (no flick)
                    let k = pan.panel_at_label(x0 - TRACK_X as f32, pan.track_w());
                    pan.stop_velocity();
                    pan.snap_to_panel(k, true);
                }
                Gesture::Toggle => {}
                Gesture::Strip { dir, .. } => {
                    pan.nudge_panel(dir);
                }
                Gesture::Bg { moved, last_t, .. } => {
                    app.slint_pointer_wide(-1.0, -1.0, pan.offset());
                    if moved {
                        if now - last_t > STALE_S {
                            pan.stop_velocity();
                        }
                        pan.release(settings.momentum);
                    }
                }
                Gesture::None => {}
            }
            return true;
        }
        match self.gesture {
            Gesture::None => {
                if modal {
                    self.gesture = Gesture::App { view_x: 0.0 };
                    app.slint_pointer_wide(x, y, 0.0);
                } else if pan.toggle().is_some() && on_toggle(x, y) {
                    let on = self.pan_mode.entry(name.to_string()).or_insert(false);
                    *on = !*on;
                    pan.set_toggle(Some(*on));
                    self.gesture = Gesture::Toggle;
                } else if on_slider(x, y) {
                    let ((tx, tw), _) = slider_geometry(pan);
                    if x >= tx as f32 && x < (tx + tw) as f32 {
                        // on the thumb: a drag takes the thumb where it was grabbed, a tap still picks the section
                        self.gesture = Gesture::BarTap { x0: x, grab: x - tx as f32 };
                    } else {
                        // a tap on a section goes to it at once (centred); a finger that goes on moving takes the thumb
                        let k = pan.panel_at_label(x - TRACK_X as f32, pan.track_w());
                        pan.stop_velocity();
                        pan.snap_to_panel(k, true);
                        self.gesture = Gesture::BarTap { x0: x, grab: tw as f32 / 2.0 };
                    }
                } else if let Some(dir) = edge_strip(spec, x, y) {
                    self.gesture = Gesture::Strip { dir, x0: x };
                } else {
                    let view_x = pan.offset();
                    if app.slint_pointer_wide(x, y, view_x) {
                        self.gesture = Gesture::App { view_x };
                    } else {
                        self.gesture = Gesture::Bg { x0: x, last_x: x, last_t: now, moved: false };
                    }
                }
            }
            Gesture::App { view_x } => {
                app.slint_pointer_wide(x, y, view_x);
            }
            Gesture::Slider { grab, last_t } => {
                let tw = pan.track_w();
                pan.set_from_thumb_timed(x - TRACK_X as f32 - grab, tw, (now - last_t) as f32);
                self.gesture = Gesture::Slider { grab, last_t: now };
            }
            Gesture::BarTap { x0, grab } => {
                // still a tap until the finger travels past the slop; then the thumb follows it (no speed carried in
                // from the jump, so a lift right after cannot fling the view past the section)
                if (x - x0).abs() > SLOP {
                    let tw = pan.track_w();
                    pan.set_from_thumb(x - TRACK_X as f32 - grab, tw);
                    self.gesture = Gesture::Slider { grab, last_t: now };
                }
            }
            Gesture::Toggle => {}
            Gesture::Strip { dir: _, x0 } => {
                if (x - x0).abs() > SLOP {
                    pan.grab();
                    self.gesture = Gesture::Bg { x0, last_x: x, last_t: now, moved: true };
                }
            }
            Gesture::Bg { x0, last_x, last_t, moved } => {
                if !moved {
                    if (x - x0).abs() > SLOP {
                        // past the slop: the pan starts here, so the view does not jump by the slop
                        pan.grab();
                        self.gesture = Gesture::Bg { x0, last_x: x, last_t: now, moved: true };
                    }
                } else {
                    pan.drag_timed(-(x - last_x), (now - last_t) as f32);
                    self.gesture = Gesture::Bg { x0, last_x: x, last_t: now, moved: true };
                }
            }
        }
        true
    }

    /// A pointer event with the real clock.
    pub fn pointer(&mut self, app: &mut dyn crate::app::App, name: &str, x: f32, y: f32) -> bool {
        use std::time::{SystemTime, UNIX_EPOCH};
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
        self.pointer_at(app, name, x, y, now)
    }
}

/// The app's window plus the chrome, as the shell shows it.
pub fn compose(app: &mut dyn crate::app::App, pan: &Pan, modal: bool) -> crate::app::ScreenExtra {
    let mut px = app.paint_window(pan.offset().round() as i32, VIEW_W, VIEW_H);
    let want = (VIEW_W * VIEW_H * 4) as usize;
    if px.len() != want {
        px = vec![0; want];
        for p in px.chunks_exact_mut(4) {
            p[3] = 255;
        }
    }
    let mut c = Canvas { px, w: VIEW_W, h: VIEW_H };
    if !modal && !app.wide_own_bar() {
        draw_chrome(&mut c, pan);
    }
    crate::app::ScreenExtra { frame_rgba: c.px, width: VIEW_W as u32, height: VIEW_H as u32 }
}

/// A wide app's picture at rest on panel `i` (the launcher picture, the verify pictures): the same window and chrome.
pub fn rest_picture(app: &mut dyn crate::app::App, panel: usize) -> Option<crate::app::ScreenExtra> {
    let spec = app.wide()?;
    let mut pan = Pan::new(spec, VIEW_W);
    pan.snap_to_panel(panel, false);
    let modal = app.wide_modal();
    Some(compose(app, &pan, modal))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PANELS: [Panel; 5] = [Panel { name: "ONE", width: 704 }, Panel { name: "TWO", width: 704 }, Panel { name: "THREE", width: 704 }, Panel { name: "FOUR", width: 704 }, Panel { name: "FIVE", width: 704 }];
    pub(crate) static SPEC: WideSpec = WideSpec { panels: &PANELS, gap: 16, margin: 48 };

    fn pan() -> Pan {
        Pan::new(&SPEC, VIEW_W)
    }
    fn still() -> Reading {
        Reading { present: true, ..Default::default() }
    }
    fn run(p: &mut Pan, seconds: f32) {
        for _ in 0..(seconds * 120.0) as usize {
            p.tick(1.0 / 120.0, &still(), &PanSettings::default(), false);
        }
    }

    #[test]
    fn the_canvas_is_five_panels_and_four_gaps_and_a_rest_view_shows_the_margin() {
        assert_eq!(SPEC.canvas_w(), 5 * 704 + 4 * 16);
        assert_eq!(SPEC.canvas_w(), 3584);
        assert_eq!(SPEC.pitch(), 720.0);
        assert_eq!(SPEC.rest_offset(0, 800), -48.0);
        assert_eq!(SPEC.rest_offset(4, 800), 2832.0);
        let p = pan();
        assert_eq!(p.offset(), -48.0);
        assert_eq!(p.current_panel(), 0);
        assert_eq!(p.visible().0, 0);
        assert_eq!(p.visible().1, 1, "32 px of the neighbour show at rest");
    }

    #[test]
    fn snapping_goes_to_the_panel_and_clamps() {
        let mut p = pan();
        p.snap_to_panel(2, false);
        assert_eq!(p.offset(), 2.0 * 720.0 - 48.0);
        assert_eq!((p.current_panel(), p.mode()), (2, Mode::Rest));
        p.snap_to_panel(99, false);
        assert_eq!(p.current_panel(), 4);
        p.snap_to_panel(1, true);
        assert_eq!(p.target_panel(), 1);
        run(&mut p, 1.5);
        assert_eq!((p.offset(), p.mode()), (672.0, Mode::Rest), "the spring arrives and stops exactly");
    }

    #[test]
    fn a_drag_follows_the_finger_clamps_at_both_ends_and_a_release_settles_on_the_nearest_panel() {
        let mut p = pan();
        p.drag(-500.0);
        assert_eq!(p.offset(), -48.0, "the left end holds");
        p.drag(2000.0);
        assert_eq!(p.offset(), 1952.0);
        p.drag(5000.0);
        assert_eq!(p.offset(), 2832.0, "the right end holds");
        p.drag(-2832.0 + 400.0);
        let off = p.offset();
        assert!((off - 400.0).abs() < 1e-3);
        p.release(false);
        run(&mut p, 1.5);
        assert_eq!(p.current_panel(), 1, "400 is nearer panel 1 (672) than panel 0 (-48)");
        assert_eq!(p.offset(), 672.0);
    }

    #[test]
    fn momentum_decays_with_its_time_constant_then_settles_and_a_flick_goes_one_panel_further() {
        let mut p = pan();
        p.snap_to_panel(1, false);
        p.drag_timed(0.0, 0.016);
        // a finger that was moving at 1000 px/s lets go
        p.drag(0.0);
        p.vel = 1000.0;
        p.release(true);
        assert!(matches!(p.mode(), Mode::Coast { .. }));
        let start = p.offset();
        p.tick(MOMENTUM_TAU, &still(), &PanSettings::default(), false);
        let k = (-1.0f32).exp();
        assert!((p.velocity() - 1000.0 * k).abs() < 8.0, "v after one tau is v/e: {}", p.velocity());
        assert!((p.offset() - start - 1000.0 * MOMENTUM_TAU * (1.0 - k)).abs() < 3.0, "the distance is v tau (1 - 1/e)");
        run(&mut p, 3.0);
        assert_eq!(p.mode(), Mode::Rest);
        assert_eq!(p.current_panel(), 2, "a flick from panel 1 lands on panel 2");
        // a slow release goes to the nearest panel, not further
        let mut q = pan();
        q.snap_to_panel(1, false);
        q.drag(100.0);
        q.vel = 200.0;
        q.release(true);
        run(&mut q, 3.0);
        assert_eq!(q.current_panel(), 1, "200 px/s is under the flick speed, the nearest panel wins");
        // momentum off: nothing coasts
        let mut r = pan();
        r.drag(100.0);
        r.vel = 1500.0;
        r.release(false);
        assert!(matches!(r.mode(), Mode::Settle(_)));
        assert_eq!(r.velocity(), 0.0);
        // a flick left from panel 1 goes to panel 0
        let mut l = pan();
        l.snap_to_panel(1, false);
        l.vel = -600.0;
        l.release(true);
        run(&mut l, 3.0);
        assert_eq!(l.current_panel(), 0);
    }

    #[test]
    fn a_fling_cannot_leave_the_canvas() {
        let mut p = pan();
        p.snap_to_panel(4, false);
        p.vel = 9000.0;
        p.release(true);
        run(&mut p, 3.0);
        assert_eq!((p.offset(), p.current_panel()), (2832.0, 4));
        p.vel = -90000.0;
        p.snap_to_panel(0, false);
        p.vel = -90000.0;
        p.release(true);
        run(&mut p, 3.0);
        assert_eq!(p.offset(), -48.0);
    }

    #[test]
    fn the_thumb_maps_the_offset_to_the_track_and_back_both_ways() {
        let mut p = pan();
        let (x, w) = p.thumb(784);
        assert_eq!((x, w), (0, 175), "the view's share of the canvas: 800 / 3584 of 784");
        p.snap_to_panel(4, false);
        assert_eq!(p.thumb(784), (784 - 175, 175));
        for k in 0..5 {
            p.snap_to_panel(k, false);
            let (tx, tw) = p.thumb(784);
            assert!((tx + tw / 2 - p.label_x(k, 784)).abs() <= 1, "the thumb's centre is on its panel's label");
        }
        // the inverse: put the thumb somewhere and read the offset
        for k in 0..5 {
            let left = p.label_x(k, 784) - 175 / 2;
            p.set_from_thumb(left as f32, 784);
            assert!((p.offset() - SPEC.rest_offset(k, 800)).abs() < 8.0, "panel {k}: {}", p.offset());
            assert_eq!(p.panel_at_label(p.label_x(k, 784) as f32, 784), k);
        }
        p.set_from_thumb(-50.0, 784);
        assert_eq!(p.offset(), -48.0);
        p.set_from_thumb(5000.0, 784);
        assert_eq!(p.offset(), 2832.0);
        // thumb -> offset -> thumb round trip
        for left in [0, 100, 333, 609] {
            p.set_from_thumb(left as f32, 784);
            assert!((p.thumb(784).0 - left).abs() <= 1, "{left}");
        }
    }

    #[test]
    fn the_platter_pans_one_panel_per_turn_share_and_the_direction_setting_reverses_it() {
        let s = PanSettings::default();
        assert_eq!(s.turns_per_panel(), 0.25);
        let mut p = pan();
        let mut r = Reading { present: true, touched: true, angle: 10.0, ..Default::default() };
        p.tick(0.01, &r, &s, true);
        let a0 = p.offset();
        r.angle += TAU * 0.25;
        p.tick(0.01, &r, &s, true);
        assert!((p.offset() - a0 - 720.0).abs() < 0.01, "a quarter turn clockwise moves the view one panel: {}", p.offset() - a0);
        r.angle -= TAU * 0.125;
        p.tick(0.01, &r, &s, true);
        assert!((p.offset() - a0 - 360.0).abs() < 0.01, "half a panel back");
        // reversed
        let rev = PanSettings { dir: Dir::Reversed, ..s };
        let mut q = pan();
        let mut r = Reading { present: true, touched: true, angle: 0.0, ..Default::default() };
        q.tick(0.01, &r, &rev, true);
        r.angle = TAU * 0.25;
        q.tick(0.01, &r, &rev, true);
        assert_eq!(q.offset(), -48.0, "reversed: clockwise goes the other way and the end holds");
        r.angle = -TAU * 0.25;
        q.tick(0.01, &r, &rev, true);
        assert!((q.offset() - 1392.0).abs() < 0.01, "the hand's reference moved with the wall: half a turn back is two panels ({})", q.offset());
        // not the owner: the platter does nothing
        let mut z = pan();
        let mut r = Reading { present: true, touched: true, angle: 0.0, ..Default::default() };
        z.tick(0.01, &r, &s, false);
        r.angle = 3.0;
        z.tick(0.01, &r, &s, false);
        assert_eq!(z.offset(), -48.0);
    }

    #[test]
    fn letting_go_of_the_platter_carries_its_speed_and_settles_on_a_panel() {
        let s = PanSettings::default();
        let mut p = pan();
        let mut r = Reading { present: true, touched: true, angle: 0.0, velocity: 0.0, ..Default::default() };
        p.tick(0.01, &r, &s, true);
        r.angle = TAU * 0.05;
        r.velocity = (TAU * 0.5) as f32;
        p.tick(0.01, &r, &s, true);
        r.touched = false;
        p.tick(0.01, &r, &s, true);
        assert!(matches!(p.mode(), Mode::Coast { .. } | Mode::Settle(_)), "{:?}", p.mode());
        for _ in 0..400 {
            p.tick(0.01, &Reading { present: true, angle: r.angle, ..Default::default() }, &s, true);
        }
        assert_eq!(p.mode(), Mode::Rest);
        assert_eq!(p.current_panel(), 1, "half a turn a second is 1440 px/s: a flick");
    }

    #[test]
    fn the_motor_gets_detents_inside_and_walls_at_the_ends() {
        let s = PanSettings::default();
        let mut p = pan();
        p.snap_to_panel(2, false);
        let m = p.tick(0.01, &still(), &s, true).expect("the owner commands the motor");
        assert_eq!(m.haptic, Haptic::Detents { count: 4, strength: DETENT_MNM });
        p.snap_to_panel(0, false);
        let m = p.tick(0.01, &still(), &s, true).unwrap();
        assert!(matches!(m.haptic, Haptic::Stops { .. }), "{:?}", m.haptic);
        if let Haptic::Stops { lo, hi, .. } = m.haptic {
            assert!(hi - lo > TAU * 0.99 && hi - lo < TAU * 1.01, "four panel steps of a quarter turn: one turn between the walls ({})", hi - lo);
        }
        let off = PanSettings { haptic: false, ..s };
        assert!(p.tick(0.01, &still(), &off, true).is_none(), "detents off: no motor command");
        assert!(p.tick(0.01, &still(), &s, false).is_none(), "not the owner: no motor command");
        assert!(p.tick(0.01, &Reading::default(), &s, true).is_none(), "no platter: no motor command");
    }

    #[test]
    fn nudging_pages_one_panel_and_an_end_pulses() {
        let mut p = pan();
        assert!(!p.nudge_panel(-1), "nothing left of panel 0");
        assert!(p.pulse() > 0.9);
        assert!(p.nudge_panel(1));
        assert!(p.nudge_panel(1), "a second hop starts from the panel it is heading for");
        assert_eq!(p.target_panel(), 2);
        run(&mut p, 2.0);
        assert_eq!(p.current_panel(), 2);
        p.snap_to_panel(4, false);
        assert!(!p.nudge_panel(1));
    }

    #[test]
    fn the_platter_owner_rule_has_this_priority() {
        assert_eq!(platter_owner(false, true, true, true), Owner::None, "a canvas that is not wide never takes the platter");
        assert_eq!(platter_owner(true, true, true, true), Owner::Slider);
        assert_eq!(platter_owner(true, false, true, true), Owner::Modifier);
        assert_eq!(platter_owner(true, false, false, true), Owner::App);
        assert_eq!(platter_owner(true, false, false, false), Owner::Platter);
        assert!(Owner::Slider.pans() && Owner::Modifier.pans() && Owner::Platter.pans() && !Owner::App.pans() && !Owner::None.pans());
    }

    #[test]
    fn the_settings_have_stable_labels_defaults_and_round_trip() {
        let d = PanSettings::default();
        assert_eq!((d.detents, d.dir, d.momentum, d.haptic), (4, Dir::Natural, true, true));
        let rows = d.rows();
        assert_eq!(rows[0], (LABEL_TURNS, "1/4 turn".to_string()));
        assert_eq!(rows[1], (LABEL_DIR, "Natural".to_string()));
        assert_eq!(rows[2], (LABEL_MOMENTUM, "On".to_string()));
        assert_eq!(rows[3], (LABEL_DETENTS, "On".to_string()));
        assert_eq!((LABEL_TURNS, LABEL_DIR, LABEL_MOMENTUM, LABEL_DETENTS), ("Pan: Turns per panel", "Pan: Direction", "Pan: Momentum", "Pan: Detents"));
        let mut s = d;
        s.adjust(0, 1);
        s.adjust(1, 1);
        s.adjust(2, -1);
        s.adjust(3, -1);
        assert_eq!((s.detents, s.dir, s.momentum, s.haptic), (5, Dir::Reversed, false, false));
        let saved: Vec<(String, String)> = s.rows().iter().map(|(l, v)| (l.to_string(), v.clone())).collect();
        assert_eq!(PanSettings::from_rows(&saved), s, "round trip");
        for n in 1..=8u8 {
            let t = PanSettings { detents: n, ..d };
            let back: Vec<(String, String)> = t.rows().iter().map(|(l, v)| (l.to_string(), v.clone())).collect();
            assert_eq!(PanSettings::from_rows(&back).detents, n, "{n}");
        }
        s.adjust(0, 100);
        assert_eq!(s.detents, 6, "steps are one at a time");
        for _ in 0..20 {
            s.adjust(0, 1);
        }
        assert_eq!(s.detents, 8);
        for _ in 0..20 {
            s.adjust(0, -1);
        }
        assert_eq!(s.detents, 1);
        assert_eq!(PanSettings { detents: 1, ..d }.turns_per_panel(), 1.0);
        assert_eq!(PanSettings { detents: 8, ..d }.turns_per_panel(), 0.125);
        s.reset(0);
        assert_eq!(s.detents, 4);
        assert_eq!(PanSettings::from_rows(&[]), d, "nothing saved: the defaults");
        assert_eq!(PanSettings::from_rows(&[(LABEL_TURNS.into(), "garbage".into())]), d);
    }

    #[test]
    fn the_chrome_draws_the_slider_with_a_48_px_thumb_labels_and_the_end_stop_and_chevron() {
        let mut p = pan();
        let mut c = Canvas::new(800, 432);
        c.fill(0);
        draw_chrome(&mut c, &p);
        let ((tx, tw), labels) = slider_geometry(&p);
        assert!(tw >= 48 && SLIDER_H >= 48);
        assert_eq!(labels.len(), 5);
        assert_eq!(c.get(tx + tw / 2, SLIDER_Y + 1), accent(), "the accent bar on top of the thumb");
        assert_eq!(c.get(tx + tw / 2, SLIDER_Y + SLIDER_H - 2), accent(), "and under it");
        assert_ne!(c.get(700, SLIDER_Y + 10), accent());
        // the right strip has a chevron (more to the right), the left one has the end stop
        let any = |c: &Canvas, x0: i32, x1: i32| (CONTENT_Y0..CONTENT_Y1).any(|y| (x0..x1).any(|x| c.get(x, y) == accent()));
        assert!(any(&c, 752, 800) && !any(&c, 0, 48));
        p.snap_to_panel(4, false);
        let mut c = Canvas::new(800, 432);
        c.fill(0);
        draw_chrome(&mut c, &p);
        assert!(any(&c, 0, 48) && !any(&c, 752, 800), "at the far end the chevron is on the left");
    }

    #[test]
    fn hit_areas_are_at_least_48_px() {
        assert!(SLIDER_H >= 48 && 800 - SLIDER_Y >= 48);
        assert!(SPEC.margin >= 48, "the edge strip is as wide as a touch target");
        assert_eq!(edge_strip(&SPEC, 10.0, 100.0), Some(-1));
        assert_eq!(edge_strip(&SPEC, 790.0, 100.0), Some(1));
        assert_eq!(edge_strip(&SPEC, 400.0, 100.0), None);
        assert_eq!(edge_strip(&SPEC, 10.0, 20.0), None, "the header is the app's");
        assert!(on_slider(400.0, 400.0) && !on_slider(400.0, 300.0));
    }

    // ---- the platter-mode tile, the slider's flick, the bar's finger drag

    /// A wide app that keeps the platter (what Scribble, Etch and FATHOM are when they go wide).
    struct Keeper;
    impl crate::app::App for Keeper {
        fn tick(&mut self, _: &crate::app::Input) {}
        fn draw(&mut self, _: &mut crate::display::FrameBuffer) {}
        fn wide(&self) -> Option<&'static WideSpec> {
            Some(&SPEC)
        }
        fn platter(&self) -> Option<Motor> {
            Some(Motor::OFF)
        }
    }
    /// A wide app that does not.
    struct Plain;
    impl crate::app::App for Plain {
        fn tick(&mut self, _: &crate::app::Input) {}
        fn draw(&mut self, _: &mut crate::display::FrameBuffer) {}
        /// Nothing of this app is under any finger: every press on the picture belongs to the background.
        fn slint_pointer_wide(&mut self, _x: f32, _y: f32, _view_x: f32) -> bool {
            false
        }
        fn wide(&self) -> Option<&'static WideSpec> {
            Some(&SPEC)
        }
    }
    fn turned(angle: f64) -> crate::app::Input {
        let mut i = crate::app::Input::default();
        i.platter = Reading { present: true, touched: true, angle, ..Default::default() };
        i
    }
    fn tap_at(sh: &mut WideShell, app: &mut dyn crate::app::App, x: f32, y: f32, t: f64) {
        sh.pointer_at(app, "A", x, y, t);
        sh.pointer_at(app, "A", -1.0, -1.0, t + 0.05);
    }
    const TOGGLE_X: f32 = (VIEW_W - TRACK_X - TOGGLE_W / 2) as f32;
    const BAR_Y: f32 = (SLIDER_Y + SLIDER_H / 2) as f32;

    #[test]
    fn the_owner_rule_with_the_tile_has_this_priority() {
        // finger on the slider > modifier > tile set to PAN (apps that keep the platter) > the app > the wide app's pan
        assert_eq!(platter_owner_with(true, true, true, true, true), Owner::Slider);
        assert_eq!(platter_owner_with(true, false, true, true, true), Owner::Modifier);
        assert_eq!(platter_owner_with(true, false, false, true, true), Owner::Toggle);
        assert_eq!(platter_owner_with(true, false, false, false, true), Owner::App);
        assert_eq!(platter_owner_with(true, false, false, true, false), Owner::Platter, "an app without a platter has no tile to turn");
        assert_eq!(platter_owner_with(false, false, false, true, true), Owner::None);
        assert!(Owner::Toggle.pans() && !Owner::App.pans());
    }

    #[test]
    fn an_app_that_keeps_the_platter_shows_the_tile_and_the_tile_hands_the_platter_to_the_pan_and_back() {
        let mut sh = WideShell::new();
        let mut app = Keeper;
        let mut inp = turned(0.0);
        sh.step(&mut app, "A", &mut inp, 0.033);
        assert_eq!(sh.owner(), Owner::App, "the app keeps the platter until the player says otherwise");
        assert_eq!(sh.pan_of(&app, "A").unwrap().toggle(), Some(false), "the tile is there, set to APP");
        assert!(inp.platter.touched, "the app still sees the hand");
        let off = sh.pan_of(&app, "A").unwrap().offset();
        // a tap on the tile
        tap_at(&mut sh, &mut app, TOGGLE_X, BAR_Y, 0.0);
        assert!(sh.platter_pans("A"));
        let mut inp = turned(0.0);
        sh.step(&mut app, "A", &mut inp, 0.033);
        assert_eq!(sh.owner(), Owner::Toggle);
        assert!(!inp.platter.touched, "the app sees no hand while the platter pans");
        let mut inp = turned(TAU * 0.25);
        sh.step(&mut app, "A", &mut inp, 0.033);
        assert!(sh.pan_of(&app, "A").unwrap().offset() > off + 400.0, "a quarter turn moves the view about a panel");
        assert!(sh.motor().is_some(), "the shell commands the detents while it owns the platter");
        // and back
        tap_at(&mut sh, &mut app, TOGGLE_X, BAR_Y, 1.0);
        assert!(!sh.platter_pans("A"));
        let mut inp = turned(0.5);
        sh.step(&mut app, "A", &mut inp, 0.033);
        assert_eq!(sh.owner(), Owner::App);
        assert!(inp.platter.touched && sh.motor().is_none(), "the app has its platter and its motor back");
        // the state is per app
        assert!(!sh.platter_pans("B"));
        assert!(sh.toggle_platter("B") && sh.platter_pans("B"));
    }

    #[test]
    fn the_tile_is_drawn_with_its_state_and_costs_the_track_its_width_only_for_apps_that_keep_the_platter() {
        let mut sh = WideShell::new();
        let (mut k, mut p) = (Keeper, Plain);
        sh.step(&mut k, "K", &mut crate::app::Input::default(), 0.033);
        sh.step(&mut p, "P", &mut crate::app::Input::default(), 0.033);
        assert_eq!(sh.pan_of(&p, "P").unwrap().toggle(), None, "an app that does not keep the platter has no tile");
        assert_eq!(sh.pan_of(&p, "P").unwrap().track_w(), TRACK_W);
        assert_eq!(sh.pan_of(&k, "K").unwrap().track_w(), TRACK_W - TOGGLE_W - TOGGLE_GAP);
        let px = |e: crate::app::ScreenExtra, x: i32, y: i32| {
            let i = ((y * VIEW_W + x) * 4) as usize;
            (e.frame_rgba[i], e.frame_rgba[i + 1], e.frame_rgba[i + 2])
        };
        let (tx, ty) = (VIEW_W - TRACK_X - TOGGLE_W + 4, SLIDER_Y + 4);
        let off = px(sh.frame(&mut k, "K").unwrap(), tx, ty);
        sh.toggle_platter("K");
        sh.step(&mut k, "K", &mut crate::app::Input::default(), 0.033);
        let on = px(sh.frame(&mut k, "K").unwrap(), tx, ty);
        assert_ne!(off, on, "the tile changes when the platter goes to the pan");
        assert!(on.0 > 150 && on.1 < 90, "accent while it pans: {on:?}");
        assert!(on_toggle(TOGGLE_X, BAR_Y) && !on_toggle(300.0, BAR_Y));
        assert!(TOGGLE_W >= 48 && SLIDER_H >= 48, "a touch target");
    }

    #[test]
    fn a_press_on_the_tile_does_not_pan_and_the_slider_and_labels_still_work_beside_it() {
        let mut sh = WideShell::new();
        let mut app = Keeper;
        sh.step(&mut app, "A", &mut crate::app::Input::default(), 0.033);
        // a finger that lands on the tile and wanders along the bar toggles once and moves nothing
        let off = sh.pan_of(&app, "A").unwrap().offset();
        sh.pointer_at(&mut app, "A", TOGGLE_X, BAR_Y, 0.0);
        sh.pointer_at(&mut app, "A", 300.0, BAR_Y, 0.05);
        sh.pointer_at(&mut app, "A", -1.0, -1.0, 0.1);
        assert!(sh.platter_pans("A"));
        assert_eq!(sh.pan_of(&app, "A").unwrap().offset(), off);
        // a tap on a label (the track is narrower) still goes to that panel
        let pan = sh.pan_of(&app, "A").unwrap().clone();
        let lx = TRACK_X as f32 + pan.label_x(2, pan.track_w()) as f32;
        tap_at(&mut sh, &mut app, lx, BAR_Y, 1.0);
        assert_eq!(sh.pan_of(&app, "A").unwrap().target_panel(), 2);
        assert!(sh.platter_pans("A"), "and the tile kept its state");
    }

    fn thumb_centre(sh: &mut WideShell, app: &dyn crate::app::App) -> f32 {
        let ((tx, tw), _) = slider_geometry(sh.pan_of(app, "A").unwrap());
        (tx + tw / 2) as f32
    }

    #[test]
    fn the_thumb_follows_a_finger_and_a_flick_on_it_carries_on_and_settles_on_a_panel() {
        let mut sh = WideShell::new();
        let mut app = Plain;
        sh.step(&mut app, "A", &mut crate::app::Input::default(), 0.033);
        let x0 = thumb_centre(&mut sh, &app);
        sh.pointer_at(&mut app, "A", x0, BAR_Y, 0.0);
        // drag slowly: the view follows exactly, with no flick on lift
        sh.pointer_at(&mut app, "A", x0 + 60.0, BAR_Y, 0.4);
        let slow = sh.pan_of(&app, "A").unwrap().offset();
        assert!(slow > -48.0, "the thumb moved the view");
        sh.pointer_at(&mut app, "A", x0 + 60.0, BAR_Y, 1.0);
        sh.pointer_at(&mut app, "A", -1.0, -1.0, 1.5);
        assert!(matches!(sh.pan_of(&app, "A").unwrap().mode(), Mode::Settle(_)), "a finger that stopped before it lifted settles: {:?}", sh.pan_of(&app, "A").unwrap().mode());
        for _ in 0..200 {
            sh.step(&mut app, "A", &mut crate::app::Input::default(), 0.01);
        }
        assert_eq!(sh.pan_of(&app, "A").unwrap().mode(), Mode::Rest);
        let from = sh.pan_of(&app, "A").unwrap().current_panel();
        // a flick along the bar: fast, and lifted while still moving
        let x0 = thumb_centre(&mut sh, &app);
        sh.pointer_at(&mut app, "A", x0, BAR_Y, 10.0);
        for k in 1..=4 {
            sh.pointer_at(&mut app, "A", x0 + 14.0 * k as f32, BAR_Y, 10.0 + 0.01 * k as f64);
        }
        sh.pointer_at(&mut app, "A", -1.0, -1.0, 10.05);
        assert!(matches!(sh.pan_of(&app, "A").unwrap().mode(), Mode::Coast { .. }), "a flick on the thumb coasts: {:?}", sh.pan_of(&app, "A").unwrap().mode());
        for _ in 0..400 {
            sh.step(&mut app, "A", &mut crate::app::Input::default(), 0.01);
        }
        let pan = sh.pan_of(&app, "A").unwrap();
        assert_eq!(pan.mode(), Mode::Rest);
        assert!(pan.current_panel() > from, "it went on past where the finger let go: {from} -> {}", pan.current_panel());
    }

    #[test]
    fn a_finger_on_the_bar_beside_the_thumb_takes_the_thumb_and_a_flick_on_the_background_still_flicks() {
        let mut sh = WideShell::new();
        let mut app = Plain;
        sh.step(&mut app, "A", &mut crate::app::Input::default(), 0.033);
        // pressing on the empty track and moving drags the view
        sh.pointer_at(&mut app, "A", 600.0, BAR_Y, 0.0);
        sh.pointer_at(&mut app, "A", 650.0, BAR_Y, 0.2);
        assert!(sh.pan_of(&app, "A").unwrap().offset() > 1000.0, "the thumb went to the finger: {}", sh.pan_of(&app, "A").unwrap().offset());
        sh.pointer_at(&mut app, "A", -1.0, -1.0, 1.0);
        // a hold-still before the lift on the background kills a stale flick
        let mut sh = WideShell::new();
        sh.step(&mut app, "A", &mut crate::app::Input::default(), 0.033);
        sh.pointer_at(&mut app, "A", 500.0, 200.0, 0.0);
        sh.pointer_at(&mut app, "A", 440.0, 200.0, 0.02);
        sh.pointer_at(&mut app, "A", 380.0, 200.0, 0.04);
        sh.pointer_at(&mut app, "A", -1.0, -1.0, 1.0);
        assert!(matches!(sh.pan_of(&app, "A").unwrap().mode(), Mode::Settle(_)), "a pause before the lift is not a flick");
    }
}
