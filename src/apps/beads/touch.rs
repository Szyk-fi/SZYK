//! The finger, the platter and the hardware of Beads' slide (`ui.rs` says where everything is, `draw.rs` paints it).
//!
//! The finger works as the mock does: a press on the bottom bar travels the slide (above the names it takes the thumb,
//! on a name it jumps there); a press on a slider sets it where the finger is; the cloud on HOME plays the controls
//! the stick routes point at (X Time, Y Pitch unless the player says otherwise); a throw holds while the finger is on
//! it and lets go when it lifts; SEED unlocks on a tap and locks again on a 1.5 s hold, as the module's button does;
//! a Moment recalls on a tap and stores on a hold; a press on nothing drags the slide. The half-moon swaps the theme
//! (kept in `theme.txt` beside the other saves, the system's look until the player chooses). The platter turns the
//! lit value (L1 for fine), R1 goes to the next screen, K1 turns the screens, K2 the lit value, the D-pad walks the
//! controls of the screen, and the stick, hands and pads do what they always did through the play kit.

use super::draw::draw_all;
use super::ui::*;
use super::*;
use crate::apps::podcast::ride::{Ride, Target};
use crate::app::assign::Source;
use crate::platter::{Motor, Reading};
use crate::app::play_kit::{Layer, STORE_HOLD_S};
use std::path::{Path, PathBuf};

/// One frame of the hardware, in seconds.
const DT: f32 = 1.0 / 60.0;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Drag {
    Bar,
    Nav { x: f32, s: f32 },
    Cloud,
    Slider { sel: Selection, y0: i32, h: i32 },
    Macro { sel: Selection, x0: i32 },
    Seed,
    Thr(usize),
    Mom { i: usize, t0: f32, stored: bool },
    Hand(usize),
    Buffer,
}

/// What the slide remembers between frames.
pub struct Wide {
    /// The view: canvas x of the window's left edge, and where it is going.
    pub scroll: f32,
    pub target: f32,
    pub dark: bool,
    /// The control the platter, K2 and the D-pad turn.
    pub lit: Selection,
    pub preset: usize,
    pub thr: Option<usize>,
    pub mom_on: Option<usize>,
    /// A finger standing in for a hand over a sensor.
    pub sim_hands: [Option<f32>; 2],
    pub hands_seen: [f32; 2],
    pub src_top: [usize; 2],
    pub tracker: Tracker,
    pub motor: Motor,
    ride: Ride,
    drag: Option<Drag>,
    down: bool,
    /// Canvas x of the left edge of the screen the finger came down on, minus the view then.
    ox: f32,
    pub dir: PathBuf,
}

impl Wide {
    pub fn new(dark: bool) -> Wide {
        Wide {
            scroll: 0.0,
            target: 0.0,
            dark,
            lit: Selection::Time,
            preset: 0,
            thr: None,
            mom_on: None,
            sim_hands: [None; 2],
            hands_seen: [0.0; 2],
            src_top: [0; 2],
            tracker: Tracker::default(),
            motor: Motor::OFF,
            ride: Ride::new(),
            drag: None,
            down: false,
            ox: 0.0,
            dir: crate::util::saves_dir().join(crate::util::instance::save_key("beads")),
        }
    }
    /// The screen the view is heading for.
    pub fn screen(&self) -> usize {
        ((self.target / W as f32).round().max(0.0) as usize).min(N - 1)
    }
    pub fn goto(&mut self, sc: usize) {
        self.target = sc.min(N - 1) as f32 * W as f32;
    }
    /// Jumps with no travel (the rest picture, the tests).
    #[allow(dead_code)]
    pub fn snap(&mut self, sc: usize) {
        self.goto(sc);
        self.scroll = self.target;
    }
    /// One frame of the travel: eases toward the target unless a finger is on the bar or the background.
    pub fn glide(&mut self) {
        if matches!(self.drag, Some(Drag::Bar) | Some(Drag::Nav { .. })) {
            return;
        }
        if (self.target - self.scroll).abs() > 0.5 {
            self.scroll += (self.target - self.scroll) * 0.22;
        } else {
            self.scroll = self.target;
        }
    }
}

// ------------------------------------------------------------------------------------------------ the theme

pub fn load_theme(dir: &Path) -> Option<bool> {
    match std::fs::read_to_string(dir.join("theme.txt")).ok()?.trim() {
        "dark" => Some(true),
        "light" => Some(false),
        _ => None,
    }
}

pub fn save_theme(dir: &Path, dark: bool) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let tmp = dir.join("theme.tmp");
    std::fs::write(&tmp, if dark { b"dark\n" as &[u8] } else { b"light\n" }).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, dir.join("theme.txt")).map_err(|e| e.to_string())
}

pub fn initial_dark() -> bool {
    load_theme(&crate::util::saves_dir().join(crate::util::instance::save_key("beads"))).unwrap_or_else(system_dark)
}

/// The system's appearance: dark when macOS (or `PORTAMAX_THEME=dark`) says so. Light anywhere it cannot tell.
pub fn system_dark() -> bool {
    if let Ok(v) = std::env::var("PORTAMAX_THEME") {
        return v.eq_ignore_ascii_case("dark");
    }
    #[cfg(all(target_os = "macos", not(test)))]
    {
        if let Ok(o) = std::process::Command::new("defaults").args(["read", "-g", "AppleInterfaceStyle"]).output() {
            return String::from_utf8_lossy(&o.stdout).trim().eq_ignore_ascii_case("dark");
        }
    }
    false
}

fn bar_scroll(x: f32) -> f32 {
    let sw = BAR_W / N as f32;
    ((x - BAR_X - sw / 2.0) / (BAR_W - sw) * MAX_SCROLL).clamp(0.0, MAX_SCROLL)
}

/// The source index a stick, a hand: the play kit's order (`assign::SOURCES`).
fn route_source(row: usize) -> usize {
    [Source::StickX, Source::StickY, Source::HandL, Source::HandR][row.min(3)].index()
}

impl BeadsApp {
    /// Where the saves of this app live (theme), and the theme found there. Tests point it at a scratch folder.
    pub fn set_dir(&mut self, dir: PathBuf) {
        self.w.dark = load_theme(&dir).unwrap_or_else(system_dark);
        self.w.dir = dir;
    }

    pub fn set_wide(&mut self, on: bool) {
        self.wide_on = on;
    }

    pub fn toggle_theme(&mut self) {
        self.w.dark = !self.w.dark;
        let _ = save_theme(&self.w.dir, self.w.dark);
    }

    /// The live sources a row can offer: every name on the audio bus but a freed one and Beads' own output.
    pub(crate) fn source_list(&self) -> Vec<(usize, String)> {
        self.audio_bus
            .names()
            .into_iter()
            .enumerate()
            .filter(|(i, n)| !n.is_empty() && self.audio_bus.get(*i).is_some_and(|b| !Arc::ptr_eq(&b, &self.params.bus_out)))
            .collect()
    }

    fn route_of(&self, src: Source) -> Option<usize> {
        self.kit.asg.primary(src).filter(|c| *c < TARGETS.len())
    }

    fn set_sel(&mut self, sel: Selection, v: f32) {
        let v = v.clamp(0.0, 1.0);
        match sel {
            Selection::Gain => self.params.gain.store((v * 255.0).round() as u32, Ordering::Relaxed),
            _ => {
                if let Some(p) = sel.pot() {
                    self.params.pots[p].set(v);
                }
            }
        }
    }

    fn sel_norm(&self, sel: Selection) -> f32 {
        match sel {
            Selection::Gain => self.params.gain.load(Ordering::Relaxed) as f32 / 255.0,
            _ => sel.pot().map(|p| self.params.pot(p)).unwrap_or(0.0),
        }
    }

    /// Puts a control of the kit (0 to 7: Time to Reverb) where a finger is along its axis, 0 to 1 (1 is right or up).
    fn push_control(&mut self, ctrl: usize, f: f32) {
        let Some((sel, _)) = TARGETS.get(ctrl) else { return };
        if *sel == Selection::Pitch {
            self.set_sel(*sel, pitch_norm_for(pitch_step_at(1.0 - f)));
        } else {
            self.set_sel(*sel, f);
        }
    }

    /// The cloud: X pushes what the stick's X route points at, Y what its Y route points at.
    fn cloud_at(&mut self, fx: f32, fy: f32) {
        let (rx, ry) = (self.route_of(Source::StickX), self.route_of(Source::StickY));
        if let Some(c) = rx {
            self.push_control(c, fx.clamp(0.0, 1.0));
            self.w.lit = TARGETS[c].0;
        }
        if let Some(c) = ry {
            self.push_control(c, (1.0 - fy).clamp(0.0, 1.0));
        }
    }

    /// Loads a preset of HOME.
    pub fn load_preset(&mut self, i: usize) {
        let Some((_, v)) = PRESETS.get(i) else { return };
        let mut kit = std::mem::take(&mut self.kit);
        kit.settle(self);
        self.kit = kit;
        let step = PSNAP[((v[3] * 12.0).round() as usize).min(12)];
        let pots = [
            (POT_TIME, v[0]),
            (POT_SIZE, v[1]),
            (POT_DENSITY, v[2]),
            (POT_PITCH, pitch_norm_for(step)),
            (POT_SHAPE, v[4]),
            (POT_DRY_WET, v[5]),
            (POT_FEEDBACK, v[6]),
            (POT_REVERB, v[7]),
            (POT_TIME_AMT, v[8]),
            (POT_SIZE_AMT, v[9]),
            (POT_PITCH_AMT, v[10]),
            (POT_SHAPE_AMT, v[11]),
        ];
        for (p, x) in pots {
            self.params.pots[p].set(x);
        }
        self.w.preset = i;
    }

    /// Points a stick or a hand route (row 0 to 3) at one of the eight controls.
    pub fn set_route(&mut self, row: usize, target: usize) {
        let mut kit = std::mem::take(&mut self.kit);
        kit.asg.set_target(self, route_source(row), 0, target);
        self.kit = kit;
    }

    /// Where a stick or hand route points now (0 to 7), or none.
    pub fn route(&self, row: usize) -> Option<usize> {
        self.route_of([Source::StickX, Source::StickY, Source::HandL, Source::HandR][row.min(3)])
    }

    /// A row of a source list: the first is "nothing", then up to five sources from the list's top.
    fn pick_source(&mut self, side: usize, row: usize) {
        let list = self.source_list();
        let top = self.w.src_top[side].min(list.len().saturating_sub(5));
        let idx = if row == 0 {
            crate::audio_bus::NO_SOURCE
        } else {
            match list.get(top + row - 1) {
                Some((i, _)) => *i,
                None => return,
            }
        };
        let slot = if side == 0 { &self.params.source_l } else { &self.params.source_r };
        slot.store(idx, Ordering::Relaxed);
        let pos = list.iter().position(|(i, _)| *i == idx).unwrap_or(0);
        self.w.src_top[side] = pos.saturating_sub(2);
    }

    pub fn store_moment_slot(&mut self, i: usize) {
        let mut kit = std::mem::take(&mut self.kit);
        kit.store_moment(self, i);
        self.kit = kit;
        self.w.mom_on = Some(i);
    }

    pub fn recall_moment_slot(&mut self, i: usize) -> bool {
        let mut kit = std::mem::take(&mut self.kit);
        let ok = kit.recall_moment(self, i);
        self.kit = kit;
        if ok {
            self.w.mom_on = Some(i);
        }
        ok
    }

    // ---- the picture

    pub(crate) fn paint_wide(&mut self) -> Vec<u8> {
        let v = self.view();
        let size = self.params.pot(POT_SIZE);
        let secs = self.secs;
        self.w.tracker.update(&v, size, secs);
        let sources = self.source_list();
        let moments: [Option<[f32; 8]>; 8] = std::array::from_fn(|i| {
            self.kit.moment(i).and_then(|m| m.as_array()).map(|a| std::array::from_fn(|j| a.get(THUMB[j]).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32))
        });
        let hands = [self.w.sim_hands[0].unwrap_or(self.w.hands_seen[0]), self.w.sim_hands[1].unwrap_or(self.w.hands_seen[1])];
        let m = Model {
            pal: pal(self.w.dark),
            pots: std::array::from_fn(|i| self.params.pot(i)),
            gain: self.params.gain.load(Ordering::Relaxed),
            freeze: self.params.freeze.load(Ordering::Relaxed),
            media: self.params.media(),
            seed_locked: self.seed.locked,
            seed_on: self.seed.on || self.touch_seed,
            view: &v,
            src: [self.params.source_l.load(Ordering::Relaxed), self.params.source_r.load(Ordering::Relaxed)],
            sources,
            src_top: self.w.src_top,
            routes: [self.route(0), self.route(1), self.route(2), self.route(3)],
            hands,
            thr: self.w.thr,
            moments,
            mom_on: self.w.mom_on,
            lit: self.w.lit,
            preset: self.w.preset,
            scroll: self.w.scroll,
            secs,
            status: self.kit.status(),
            tracker: &self.w.tracker,
        };
        draw_all(&m)
    }

    // ---- the finger

    /// A finger in window pixels; `(-1, -1)` is the lift. Always true: the whole window answers.
    pub(crate) fn pointer_wide(&mut self, x: f32, y: f32) -> bool {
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

    fn w_down(&mut self, x: f32, y: f32) {
        if y >= BAR_HIT as f32 {
            if y >= NAMES_HIT as f32 {
                let k = ((x - BAR_X) / (BAR_W / N as f32)).floor().clamp(0.0, (N - 1) as f32) as usize;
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
        if MOON_RECT.contains(x, y) {
            self.toggle_theme();
            return;
        }
        let scroll = self.w.scroll;
        let sc = (((x + scroll) / W as f32).floor().max(0.0) as usize).min(N - 1);
        self.w.ox = (sc * W as usize) as f32 - scroll;
        let (lx, ly) = (x - self.w.ox, y);
        for (r, h) in zones(sc) {
            if r.contains(lx, ly) {
                self.hit_down(h, lx, ly, x);
                return;
            }
        }
        self.w.drag = Some(Drag::Nav { x, s: scroll });
    }

    fn hit_down(&mut self, h: Hit, lx: f32, ly: f32, x: f32) {
        let _ = x;
        match h {
            Hit::Freeze | Hit::FreezeBtn => {
                let on = self.params.freeze.load(Ordering::Relaxed);
                self.params.freeze.store(!on, Ordering::Relaxed);
            }
            Hit::SeedChip | Hit::SeedPad => {
                self.touch_seed = true;
                self.w.drag = Some(Drag::Seed);
            }
            Hit::QualityChip => {
                let m = self.params.media.load(Ordering::Relaxed);
                self.params.media.store((m + 1) % 4, Ordering::Relaxed);
            }
            Hit::Preset(i) => self.load_preset(i),
            Hit::Cloud => {
                self.w.drag = Some(Drag::Cloud);
                self.cloud_move(lx, ly);
            }
            Hit::Macro(sel) => {
                self.w.lit = sel;
                let x0 = macro_x(MACROS.iter().position(|s| *s == sel).unwrap_or(0));
                self.w.drag = Some(Drag::Macro { sel, x0 });
                self.set_sel(sel, (lx - x0 as f32) / 140.0);
            }
            Hit::Slider(sel, y0, hh) => {
                self.w.lit = sel;
                self.w.drag = Some(Drag::Slider { sel, y0, h: hh });
                self.set_sel(sel, 1.0 - (ly - y0 as f32) / hh as f32);
            }
            Hit::Src(side, row) => self.pick_source(side, row),
            Hit::Media(i) => self.params.media.store(i as u32, Ordering::Relaxed),
            Hit::Thr(i) => {
                self.w.thr = Some(i);
                self.w.drag = Some(Drag::Thr(i));
            }
            Hit::Route(row, i) => self.set_route(row, i),
            Hit::Hand(side) => {
                self.w.drag = Some(Drag::Hand(side));
                self.w.sim_hands[side] = Some(((lx - HAND_X0) / HAND_W).clamp(0.0, 1.0));
            }
            Hit::Mom(i) => {
                self.w.mom_on = Some(i);
                self.w.drag = Some(Drag::Mom { i, t0: self.secs, stored: false });
            }
            Hit::Buffer => {
                self.w.lit = Selection::Time;
                self.w.drag = Some(Drag::Buffer);
                self.set_sel(Selection::Time, (lx - 28.0) / 744.0);
            }
        }
    }

    fn cloud_move(&mut self, lx: f32, ly: f32) {
        self.cloud_at((lx - CX0) / (CX1 - CX0), (ly - CY0) / (CY1 - CY0));
    }

    fn w_move(&mut self, x: f32, y: f32) {
        let Some(d) = self.w.drag else { return };
        let lx = x - self.w.ox;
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
            Drag::Cloud => self.cloud_move(lx, y),
            Drag::Slider { sel, y0, h } => self.set_sel(sel, 1.0 - (y - y0 as f32) / h as f32),
            Drag::Macro { sel, x0 } => self.set_sel(sel, (lx - x0 as f32) / 140.0),
            Drag::Hand(side) => self.w.sim_hands[side] = Some(((lx - HAND_X0) / HAND_W).clamp(0.0, 1.0)),
            Drag::Buffer => self.set_sel(Selection::Time, (lx - 28.0) / 744.0),
            Drag::Seed | Drag::Thr(_) | Drag::Mom { .. } => {}
        }
    }

    fn w_up(&mut self) {
        match self.w.drag.take() {
            Some(Drag::Bar) | Some(Drag::Nav { .. }) => {
                self.w.target = (self.w.scroll / W as f32).round() * W as f32;
            }
            Some(Drag::Seed) => self.touch_seed = false,
            Some(Drag::Thr(_)) => self.w.thr = None,
            Some(Drag::Hand(side)) => self.w.sim_hands[side] = None,
            Some(Drag::Mom { i, stored, .. }) => {
                if !stored {
                    self.recall_moment_slot(i);
                }
            }
            _ => {}
        }
        self.w.down = false;
    }

    // ---- the hardware

    /// The platter turns the lit control, relative (half the range a turn, a fifth of that with L1).
    pub(crate) fn ride_platter(&mut self, r: &Reading, fine: bool) {
        if !r.present {
            self.w.motor = Motor::OFF;
            return;
        }
        let sel = self.w.lit;
        let id = sel.pot().unwrap_or(100);
        let t = Target { id, min: 0.0, max: 1.0, per_turn: 0.5, detent: None };
        let cur = self.sel_norm(sel);
        if let Some(v) = self.w.ride.step(r, &t, cur, fine, DT) {
            self.set_sel(sel, v);
        }
        self.w.motor = self.w.ride.motor(r, &t, fine);
    }

    /// One frame of the slide: the view, the kit (pads, stick, hands), the finger's holds, the platter and the knobs.
    pub(crate) fn tick_wide(&mut self, input: &Input) {
        self.secs += DT;
        self.w.glide();
        let sc = self.w.screen();
        // the pads are the picture of the screen: SEED, the throws, the moments
        let layer = match sc {
            S_THROWS => Layer::Throws,
            S_MOMENTS => Layer::Moments,
            _ => Layer::Native(0, "SEED"),
        };
        self.kit.set_layer(layer);
        self.kit.menu = true;
        self.kit.touch_throws = [false; 16];
        if let Some(t) = self.w.thr {
            self.kit.touch_throws[t] = true;
        }
        // a hold on a moment stores it
        if let Some(Drag::Mom { i, t0, stored: false }) = self.w.drag {
            if self.secs - t0 >= STORE_HOLD_S {
                self.store_moment_slot(i);
                self.w.drag = Some(Drag::Mom { i, t0, stored: true });
            }
        }
        let mut i2 = input.clone();
        i2.shoulder_press = [false; 2];
        i2.shoulders = [false; 2];
        i2.knob1 = 0;
        i2.knob2 = 0;
        i2.knob1_press = false;
        i2.knob2_press = false;
        i2.navigation_steps = 0;
        i2.nav_x = 0;
        self.w.hands_seen = input.hands;
        for k in 0..2 {
            if let Some(v) = self.w.sim_hands[k] {
                i2.hands[k] = v;
            }
        }
        let mut play = std::mem::take(&mut self.kit);
        let step = play.tick(self, &i2);
        self.kit = play;
        let down = step.input.grid.iter().any(|g| *g) || self.touch_seed;
        self.seed.update(down, Duration::from_secs_f32(DT));
        self.params.seed.store(self.seed.state() as u32, Ordering::Relaxed);

        self.ride_platter(&input.platter, input.shoulders[0]);
        if input.shoulder_press[1] {
            self.w.goto((sc + 1) % N);
        }
        if input.stick_click {
            self.w.goto(S_HOME);
        }
        if input.knob1 != 0 {
            self.w.goto((sc as i32 + input.knob1.signum()).clamp(0, N as i32 - 1) as usize);
        }
        // The D-pad and K2 walk the same rows as the classic menu (so the shell, a controller and the tests meet one
        // list); the lit value follows the row, and the slide travels to the screen the row lives on.
        let rows = self.visible_rows();
        let before = self.list.selected;
        let mut walk = *input;
        walk.knob1 = 0;
        self.list.navigate_input(&walk, rows.len(), self.nav_speed.get() as i32);
        let current = rows.get(self.list.selected).copied();
        if self.list.selected != before {
            match current {
                Some(Row::Leaf(sel)) => {
                    self.w.lit = sel;
                    if !lit_list(self.w.screen()).contains(&sel) {
                        self.w.goto(screen_of(sel));
                    }
                }
                Some(Row::Group(g)) => self.w.goto([S_INPUTS, S_GRAINS, S_RANDOM, S_MIX][g.min(3)]),
                None => {}
            }
        }
        let lit = self.w.lit;
        if input.knob2 != 0 {
            self.edit(lit, input.knob2);
        }
        if input.knob2_press {
            self.reset(lit);
        }
    }
}

/// The screen a control lives on.
fn screen_of(sel: Selection) -> usize {
    match sel {
        Selection::SourceL | Selection::SourceR | Selection::Gain | Selection::Freeze => S_INPUTS,
        Selection::Quality => S_QUALITY,
        Selection::Time | Selection::Size | Selection::Shape | Selection::Pitch | Selection::Density => S_GRAINS,
        Selection::TimeAmt | Selection::SizeAmt | Selection::ShapeAmt | Selection::PitchAmt => S_RANDOM,
        Selection::Feedback | Selection::DryWet | Selection::Reverb => S_MIX,
    }
}
