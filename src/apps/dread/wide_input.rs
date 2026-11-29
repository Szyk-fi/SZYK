//! The touch, the knobs and the platter of DREAD's wide picture (`wide.rs` draws it and says where everything is).
//!
//! The finger works as the mock does: a press on the bottom bar travels the slide (above the names it takes the
//! thumb, on a name it jumps there); a press on a slab sets the lit value and a drag up or down moves it relative to
//! where it stood (a choice steps on a tap); on HOME a drag across the monolith plays the sixteen scale degrees, up is
//! harder, and a tap changes the view; a press on nothing drags the slide. A double tap on a slider puts it back to
//! its default. The hardware does what it did before: R1 the next screen, K1 click the presets, K1 the screens (L1 +
//! K1 the presets), the D-pad walks the controls of the screen and K2 turns the one it stands on.

use super::params::*;
use super::ui::{Cmd, Frame, Ui, CHAIN};
use super::wide::*;
use super::wide_draw::pal;
use super::DreadApp;
use crate::app::Input;
use crate::platter::{Haptic, Motor, Reading};
use crate::apps::podcast::ride::{Target, FINE, TORQUE_LIMIT};

/// a double tap is two taps this close together (seconds)
const DOUBLE_TAP: f32 = 0.45;
/// a notch of a choice control under the platter: this much of a turn (radians)
const NOTCH: f64 = std::f64::consts::TAU / 12.0;

/// The note of scale degree `d` (0 to 15) from the root: what the monolith plays.
pub fn degree_note(sh: &super::engine::Shared, d: usize) -> u8 {
    let steps = SCALE_STEPS[sh.pick(ix(P::Scale)).min(SCALE_STEPS.len() - 1)];
    let n = steps.len();
    let (root, oct) = (sh.pick(ix(P::Root)) as i32, sh.pick(ix(P::Octave)) as i32);
    (root + 12 * oct + 12 + steps[d % n] + 12 * (d / n) as i32).clamp(0, 127) as u8
}

/// The degree under a finger at x on HOME: sixteen columns of 47 px.
pub fn degree_at(x: f32) -> usize {
    (((x - 24.0) / 47.0).floor().max(0.0) as usize).min(15)
}

/// The velocity of a press at height y of the hero: up is harder.
pub fn velocity_at(y: f32) -> u8 {
    let up = 1.0 - ((y - 58.0) / 196.0).clamp(0.0, 1.0);
    (50.0 + up * 77.0) as u8
}

fn bar_scroll(x: f32) -> f32 {
    ((x - SW / 2.0 - 3.0) / (794.0 - SW) * MAX_SCROLL).clamp(0.0, MAX_SCROLL)
}

impl DreadApp {
    pub(crate) fn zoning(&self) -> Zoning {
        let start = self.bscroll.min(self.ui.blist.len().saturating_sub(1)) / PRESETS_PER_PAGE * PRESETS_PER_PAGE;
        Zoning { chips: self.browse.n_chips(), list_len: self.ui.blist.len(), page_start: start }
    }

    /// The zones of the screen the view is on (or heading for), in the screen's coordinates.
    pub(crate) fn wide_zones(&self, sc: usize) -> Vec<(crate::ui_kit::wide_kit::Rect, Hit)> {
        zones(sc, &self.zoning())
    }

    pub(crate) fn paint_wide(&mut self, _view_x: i32) -> Vec<u8> {
        self.browse.refresh(&self.sh);
        self.sync_ui();
        let f = Frame { sh: &self.sh, status: &self.status, secs: self.secs, bpm: self.clock.bpm(), pads: self.pad_held, sr: 48_000.0, br: &self.browse };
        self.ui.advance(&f);
        self.w.update_resp(&self.sh, 48_000.0);
        let cx = Cx { p: pal(self.w.dark), sh: &self.sh, br: &self.browse, viz: &self.ui.viz, blist: &self.ui.blist, bscroll: self.bscroll, status: &self.status, secs: self.secs, w: &self.w };
        draw_all(&cx)
    }

    /// A finger in window pixels; `(-1, -1)` is the lift. Always true: the whole window answers.
    pub(crate) fn pointer_wide(&mut self, x: f32, y: f32, _view_x: f32) -> bool {
        self.sync_ui();
        if x < 0.0 || y < 0.0 {
            self.w_up();
        } else if !self.w.down {
            self.w.down = true;
            self.w_down(x, y);
        } else {
            self.w_move(x, y);
        }
        true
    }

    /// Sets a control from a position 0..1; a choice goes to its nearest place.
    fn w_set(&mut self, p: usize, v: f32) {
        let v = v.clamp(0.0, 1.0);
        let v = if is_pick(p) { pick_norm(p, (v * (steps(p) - 1) as f32).round() as usize) } else { v };
        self.sh.set(p, v);
    }

    fn w_step_pick(&mut self, p: usize, d: i32) {
        let k = steps(p) as i32;
        let cur = self.sh.pick(p) as i32;
        self.sh.set(p, pick_norm(p, (cur + d).rem_euclid(k) as usize));
    }

    /// True when this is the second tap of a double tap on `p` (and then puts the control back to its default).
    fn w_double(&mut self, p: usize) -> bool {
        if let Some((lp, at)) = self.w.last_tap {
            if lp == p && self.secs >= at && self.secs - at < DOUBLE_TAP {
                self.w.last_tap = None;
                self.sh.set(p, defs()[p].def);
                self.say(format!("{} RESET", name_of(p)));
                return true;
            }
        }
        false
    }

    fn w_down(&mut self, x: f32, y: f32) {
        if y >= BAR_HIT as f32 {
            if y >= NAMES_HIT as f32 {
                let k = ((x - 4.0) / SW).floor().clamp(0.0, (N - 1) as f32) as usize;
                self.w.goto(k);
                self.w.drag = None;
            } else {
                let s = bar_scroll(x);
                self.w.scroll = s;
                self.w.target = s;
                self.w.drag = Some(Drag::Bar);
            }
            return;
        }
        let scroll = self.w.scroll;
        if y < HEADER_H as f32 {
            self.header_down(x, y);
            return;
        }
        let sc = (((x + scroll) / W as f32).floor().max(0.0) as usize).min(N - 1);
        let lx = x + scroll - (sc * W as usize) as f32;
        for (r, h) in self.wide_zones(sc) {
            if r.contains(lx, y) {
                self.hit_down(h, lx, y, x);
                return;
            }
        }
        self.w.drag = Some(Drag::Nav { x, s: scroll });
    }

    fn header_down(&mut self, x: f32, y: f32) {
        use crate::ui_kit::wide_kit::Rect;
        let pr = (1.0 - self.w.scroll / 300.0).clamp(0.0, 1.0);
        let hit = |r: Rect| r.contains(x, y);
        if hit(THEME_RECT) {
            self.w.dark = !self.w.dark;
            self.browse.set_dark(self.w.dark);
        } else if pr > 0.5 && hit(PREV_RECT) {
            self.exec(Cmd::Step(-1));
        } else if pr > 0.5 && hit(NEXT_RECT) {
            self.exec(Cmd::Step(1));
        } else if pr > 0.5 && hit(FAV_RECT) {
            self.exec(Cmd::FavCur);
        } else if x < 330.0 && y >= 30.0 {
            self.sync_ui();
            self.wide_show();
            self.w.goto(S_PRESETS);
        } else {
            self.w.drag = Some(Drag::Nav { x, s: self.w.scroll });
        }
    }

    fn hit_down(&mut self, h: Hit, lx: f32, y: f32, x: f32) {
        match h {
            Hit::Hero => {
                let (d, vel) = (degree_at(lx), velocity_at(y));
                let note = degree_note(&self.sh, d);
                self.sh.note_on(note, vel);
                self.w.hero_note = Some(note);
                self.w.drag = Some(Drag::Hero { x, y, note, moved: false });
            }
            Hit::Macro(p) => {
                self.w.lit = p;
                if !self.w_double(p) {
                    self.w.drag = Some(Drag::Val { p, x, y, v: self.sh.n(p), h: 340.0, across: true, moved: false });
                }
            }
            Hit::Slab(p, hh) => {
                self.w.lit = p;
                if hh > 0.0 && !self.w_double(p) {
                    self.w.drag = Some(Drag::Val { p, x, y, v: self.sh.n(p), h: hh, across: false, moved: false });
                }
            }
            Hit::Cat(k) => self.exec(Cmd::CatSet(k)),
            Hit::Preset(pos) => {
                if let Some(&i) = self.ui.blist.get(pos) {
                    self.exec(Cmd::Load(i));
                }
            }
            Hit::PgUp => self.bscroll = self.bscroll.saturating_sub(PRESETS_PER_PAGE) / PRESETS_PER_PAGE * PRESETS_PER_PAGE,
            Hit::PgDn => {
                let last = self.ui.blist.len().saturating_sub(1) / PRESETS_PER_PAGE * PRESETS_PER_PAGE;
                self.bscroll = ((self.bscroll / PRESETS_PER_PAGE + 1) * PRESETS_PER_PAGE).min(last);
            }
            Hit::Random => self.exec(Cmd::Random),
            Hit::Init => self.exec(Cmd::Init),
            Hit::FavCur => self.exec(Cmd::FavCur),
            Hit::Audition => self.exec(Cmd::Audition),
            Hit::Save => self.exec(Cmd::Sheet),
            Hit::Src(s, _) | Hit::Dst(s, _) => {
                let (field, left) = (if matches!(h, Hit::Src(..)) { 0 } else { 1 }, 0.0);
                let _ = left;
                let col = if field == 0 { 56.0 } else { 292.0 };
                let d = if lx < col + 100.0 { -1 } else { 1 };
                self.w.lit = mx(s, 2);
                self.w_step_pick(mx(s, field), d);
            }
            Hit::Amt(s) => {
                let p = mx(s, 2);
                self.w.lit = p;
                if !self.w_double(p) {
                    self.w.drag = Some(Drag::Slot { p, x, v: self.sh.n(p) });
                }
            }
            Hit::Chain(k) => {
                if CHAIN[k].1.is_empty() {
                    self.w.goto(S_FILTER);
                } else {
                    self.ui.toggle_chain(&self.sh, k);
                }
            }
            Hit::Theme | Hit::Prev | Hit::Next | Hit::FavBar | Hit::Name => {}
        }
    }

    fn w_move(&mut self, x: f32, y: f32) {
        let Some(d) = self.w.drag else { return };
        match d {
            Drag::Bar => {
                let s = bar_scroll(x);
                self.w.scroll = s;
                self.w.target = s;
            }
            Drag::Nav { x: x0, s } => {
                let v = (s - (x - x0)).clamp(0.0, MAX_SCROLL);
                self.w.scroll = v;
                self.w.target = v;
            }
            Drag::Hero { x: x0, y: y0, note, moved } => {
                let moved = moved || (x - x0).abs() > 8.0 || (y - y0).abs() > 8.0;
                let n = degree_note(&self.sh, degree_at(x + self.w.scroll));
                let mut now = note;
                if n != note {
                    self.sh.note_off(note);
                    self.sh.note_on(n, velocity_at(y));
                    self.w.hero_note = Some(n);
                    now = n;
                }
                self.w.drag = Some(Drag::Hero { x: x0, y: y0, note: now, moved });
            }
            Drag::Val { p, x: x0, y: y0, v, h, across, moved } => {
                let delta = if across { (x - x0) / h } else { (y0 - y) / h };
                self.w_set(p, v + delta);
                let moved = moved || (x - x0).abs() > 5.0 || (y - y0).abs() > 5.0;
                self.w.drag = Some(Drag::Val { p, x: x0, y: y0, v, h, across, moved });
            }
            Drag::Slot { p, x: x0, v } => self.sh.set(p, (v + (x - x0) / 216.0).clamp(0.0, 1.0)),
        }
    }

    fn w_up(&mut self) {
        match self.w.drag.take() {
            Some(Drag::Hero { moved, note, .. }) => {
                if !moved {
                    self.w.view = (self.w.view + 1) % VIEWS.len();
                }
                self.sh.note_off(note);
                self.w.hero_note = None;
            }
            Some(Drag::Bar) | Some(Drag::Nav { .. }) => {
                self.w.target = (self.w.scroll / W as f32).round() * W as f32;
            }
            Some(Drag::Val { p, moved, .. }) => {
                if !moved {
                    if is_pick(p) {
                        self.w_step_pick(p, 1);
                    }
                    self.w.last_tap = Some((p, self.secs));
                }
            }
            Some(Drag::Slot { p, v, .. }) => {
                if (self.sh.n(p) - v).abs() < 1e-4 {
                    self.w.last_tap = Some((p, self.secs));
                }
            }
            None => {}
        }
        self.w.down = false;
    }

    /// Scrolls the preset list to the page the preset on the bar is on.
    pub(crate) fn wide_show(&mut self) {
        let pos = self.ui.bcur.and_then(|c| self.ui.blist.iter().position(|i| *i == c));
        self.bscroll = pos.map(|p| p / PRESETS_PER_PAGE * PRESETS_PER_PAGE).unwrap_or(0);
    }

    /// The platter turns the lit control, relative: a choice a notch every twelfth of a turn, the rest by how far it
    /// turns (half the range a turn, a fifth of that with L1), with the engine's slew; the motor feels the notches.
    pub(crate) fn ride_platter(&mut self, r: &Reading, fine: bool) {
        let p = self.w.lit;
        if !r.present {
            self.w.motor = Motor::OFF;
            self.w.pick_anchor = None;
            return;
        }
        if is_pick(p) {
            if r.touched {
                if let Some(a) = self.w.pick_anchor {
                    self.w.pick_acc += (r.angle - a) * if fine { FINE as f64 } else { 1.0 };
                }
                self.w.pick_anchor = Some(r.angle);
                while self.w.pick_acc >= NOTCH {
                    Ui::nudge(&self.sh, p, 1, false);
                    self.w.pick_acc -= NOTCH;
                }
                while self.w.pick_acc <= -NOTCH {
                    Ui::nudge(&self.sh, p, -1, false);
                    self.w.pick_acc += NOTCH;
                }
            } else {
                self.w.pick_anchor = None;
                self.w.pick_acc = 0.0;
            }
            self.w.motor = Motor::feel(Haptic::Detents { count: 12, strength: 1.5 }, TORQUE_LIMIT);
        } else {
            let t = Target { id: p, min: 0.0, max: 1.0, per_turn: 0.5, detent: None };
            let cur = self.sh.n(p);
            if let Some(v) = self.w.ride.step(r, &t, cur, fine, 1.0 / 60.0) {
                self.sh.set(p, v);
            }
            self.w.motor = self.w.ride.motor(r, &t, fine);
        }
    }

    /// One frame of the hardware: the platter, the buttons, the knobs and the D-pad.
    pub(crate) fn tick_wide(&mut self, input: &Input) {
        self.core.tick();
        self.w.glide();
        let sc = self.w.screen();
        let on_presets = sc == S_PRESETS;
        if !on_presets {
            self.last_panel = sc;
        }
        self.ride_platter(&input.platter, input.shoulders[0]);
        if input.shoulder_press[1] {
            self.w.goto((sc + 1) % N);
        }
        if input.stick_click {
            if sc == S_HOME {
                self.w.view = (self.w.view + 1) % VIEWS.len();
            } else {
                self.w.goto(S_HOME);
            }
        }
        // one press of K1 brings the preset browser in from any screen, and takes you back
        if input.knob1_press {
            if on_presets {
                self.w.goto(self.last_panel);
            } else {
                self.sync_ui();
                self.wide_show();
                self.w.goto(S_PRESETS);
            }
        }
        if input.knob1 != 0 {
            let d = input.knob1.signum();
            if on_presets || input.shoulders[0] {
                self.exec(Cmd::Step(d));
            } else {
                self.w.goto((sc as i32 + d).clamp(0, N as i32 - 1) as usize);
            }
        }
        if on_presets {
            if input.knob2 != 0 {
                self.exec(Cmd::CatStep(input.knob2.signum()));
            }
            if input.navigation_steps != 0 {
                self.exec(Cmd::Step(input.navigation_steps.signum()));
            }
            if input.knob2_press {
                self.exec(Cmd::FavCur);
            }
            return;
        }
        if input.navigation_steps != 0 {
            // the D-pad walks the controls of the screen and goes on to the next screen when it runs off the end
            let list = lit_list(sc);
            let d = input.navigation_steps.signum();
            match list.iter().position(|p| *p == self.w.lit) {
                None => {
                    if let Some(&p) = if d > 0 { list.first() } else { list.last() } {
                        self.w.lit = p;
                    }
                }
                Some(at) => {
                    let f = at as i32 + d;
                    if f < 0 || f >= list.len() as i32 {
                        let next = (sc as i32 + d).clamp(0, N as i32 - 1) as usize;
                        self.w.goto(next);
                        let l = lit_list(next);
                        if let Some(&p) = if d > 0 { l.first() } else { l.last() } {
                            self.w.lit = p;
                        }
                    } else {
                        self.w.lit = list[f as usize];
                    }
                }
            }
        }
        if input.knob2 != 0 {
            Ui::nudge(&self.sh, self.w.lit, input.knob2, input.shoulders[0]);
        }
        if input.knob2_press {
            self.sh.set(self.w.lit, defs()[self.w.lit].def);
            self.say(format!("{} RESET", name_of(self.w.lit)));
        }
    }
}
