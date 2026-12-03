//! The controls: the dials and pads, the hands, the platter, the pointer.

use super::frame::setting_name;
use super::ui::*;
use super::*;
use crate::platter::{rpm_to_rads, Haptic};
use std::f32::consts::TAU;

pub const SPACE_COUNT: usize = 17;

fn curve(h: usize, x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    if h == 0 {
        x.powf(1.3)
    } else {
        x.powf(0.6)
    }
}
pub fn hand_curve(h: usize, x: f32) -> f32 {
    curve(h, x)
}

impl FathomApp {
    /// The hands: the sensors' closeness through a curve and a lag; when a hand leaves its part goes back over a few seconds.
    pub(super) fn hands(&mut self, input: &Input) {
        for h in 0..2 {
            let raw = if self.armed { input.hands[h].clamp(0.0, 1.0) } else { 0.0 };
            self.hand_raw[h] = raw;
            let present = raw > 0.04;
            let target = if present { curve(h, raw) } else { 0.0 };
            let tau = if present {
                self.hand_gone[h] = 0.0;
                (self.sh.get(G_SLEW) as f32 / 1000.0).max(0.01)
            } else {
                self.hand_gone[h] += TICK_S;
                (self.sh.get(G_RETURN) as f32 * 0.5 / 3.0).max(0.05)
            };
            self.hand_lag[h] += (target - self.hand_lag[h]) * (1.0 - (-TICK_S / tau).exp());
            if self.hand_lag[h] < 1e-4 {
                self.hand_lag[h] = 0.0;
            }
            let out = self.latched.map_or(self.hand_lag[h], |l| l[h]);
            self.sh.hands[h].set(out);
        }
    }

    fn latch_hands(&mut self) {
        if self.latched.is_some() {
            self.latched = None;
            self.say("HANDS UNLATCHED");
        } else {
            self.latched = Some(self.hand_lag);
            self.say("HANDS LATCHED");
        }
    }

    // ------------------------------------------------------------------ the platter

    fn read_platter(&mut self, input: &Input) {
        if input.platter.present {
            self.reading = input.platter;
            return;
        }
        let dev = self.device.reading();
        if dev.present {
            self.reading = dev;
            return;
        }
        self.sim.set_motor(self.motor);
        self.sim.advance(TICK_S as f64);
        self.reading = self.sim.reading();
        self.own.publish(self.reading);
    }

    /// The tape speed and the motor for this frame, from the platter's mode.
    fn platter_step(&mut self) {
        let base = self.base_speed();
        let w_nom = rpm_to_rads(NORMAL_RPM) as f32;
        let touched = self.reading.touched && self.armed;
        let vel = self.reading.velocity;
        let mode = self.sh.get(G_PLATTER);
        let mut hold = false;
        let speed;
        if touched && !self.was_touched {
            self.touch_frames = 0;
        }
        if touched {
            self.touch_frames += 1;
        }
        let tap = !touched && self.was_touched && self.touch_frames < 9;
        match mode {
            0 => {
                // RIDE: the motor holds the speed; a hand on the platter nudges the tape with it
                speed = if touched { (vel / w_nom).clamp(-2.0, 2.0) } else { base };
                self.motor = Motor { rpm: (NORMAL_RPM * base).clamp(1.0, 300.0), torque: if touched { 0.5 } else { 3.0 }, ..Motor::OFF };
            }
            1 => {
                // DRAG: a touch slows the tape like a finger on a reel; on letting go the motor brings it back in about a second
                let want = if touched { (vel.abs() / (w_nom * base.max(0.01))).clamp(0.0, 1.0) } else { 1.0 };
                let k = if touched { 1.0 - (-TICK_S / 0.08).exp() } else { 1.0 - (-TICK_S / 0.4).exp() };
                self.drag_mult += (want - self.drag_mult) * k;
                speed = base * self.drag_mult;
                self.motor = Motor { rpm: (NORMAL_RPM * base).clamp(1.0, 300.0), torque: if touched { 0.4 } else { 3.0 }, drag: if touched { 0.3 } else { 0.0 }, ..Motor::OFF };
            }
            2 => {
                // SCRUB: the platter's turning is the tape's moving (a turn is G_SCRUB seconds of tape)
                let turns_per_s = vel / TAU;
                speed = (turns_per_s * self.sh.get(G_SCRUB) as f32).clamp(-2.0, 2.0);
                self.motor = Motor { torque: 0.3, drag: 0.25, haptic: Haptic::Free, ..Motor::OFF };
            }
            _ => {
                // HOLD: a tap on the platter stops the tape and the voices freeze into a short loop; another tap lets go
                if tap {
                    self.hold_latch = !self.hold_latch;
                }
                hold = self.hold_latch || touched;
                speed = base;
                self.motor = Motor { rpm: (NORMAL_RPM * base).clamp(1.0, 300.0), torque: if touched { 0.3 } else { 3.0 }, ..Motor::OFF };
            }
        }
        if mode != 3 {
            self.hold_latch = false;
        }
        self.was_touched = touched;
        self.sh.speed.set(if speed.is_finite() { speed } else { base });
        self.sh.hold.store(hold && self.armed, Relaxed);
        self.hist_acc += 1;
        if self.hist_acc >= 30 {
            self.hist_acc = 0;
            self.speed_hist.remove(0);
            self.speed_hist.push(self.sh.out.speed.get());
        }
    }

    // ------------------------------------------------------------------ the pads

    pub(super) fn pads(&mut self, grid: &[bool; 16], pressure: &[f32; 16]) {
        for p in 0..16 {
            let now = grid[p];
            let was = self.prev_grid[p];
            if now {
                self.pad_held[p] = if was { self.pad_held[p] + 1 } else { 0 };
            }
            if now && !was {
                self.pad_done[p] = false;
                self.pad_press(p, pressure[p]);
            }
            if now && self.pad_held[p] >= HOLD_FRAMES && !self.pad_done[p] {
                self.pad_done[p] = true;
                self.pad_hold(p);
            }
            if !now && was && !self.pad_done[p] {
                self.pad_tap(p);
            }
            self.prev_grid[p] = now;
        }
    }

    fn pad_press(&mut self, p: usize, pressure: f32) {
        if self.screen == S_SCENE {
            return;
        }
        if p < 8 {
            // a cell of the selected voice: on, with the pad's pressure as its chance, or off
            let i = vp(self.sel_voice, V_PROB + p);
            if self.sh.get(i) > 0 {
                self.sh.t.set(i, 0);
                self.say(format!("V{} CELL {}: OFF", self.sel_voice + 1, p + 1));
            } else {
                let chance = ((pressure.clamp(0.05, 1.0) * 100.0 / 5.0).round() as i32 * 5).clamp(5, 100);
                self.sh.t.set(i, chance);
                self.say(format!("V{} CELL {}: {chance}%", self.sel_voice + 1, p + 1));
            }
            self.sync_dirty(false);
            self.pad_done[p] = true;
        } else if p == 15 {
            self.latch_hands();
            self.pad_done[p] = true;
        }
    }

    /// A pad released before it counted as held.
    fn pad_tap(&mut self, p: usize) {
        if self.screen == S_SCENE {
            let name = self.slots[p].name.clone();
            self.load_slot(p);
            self.say(format!("SCENE {}: {name}", p + 1));
            return;
        }
        match p {
            8..=13 => {
                let v = p - 8;
                if v < self.nv() {
                    self.sh.cue[v].fetch_add(1, Relaxed);
                    self.say(format!("VOICE {} CUED", v + 1));
                }
            }
            14 => {
                self.sh.fire_event(Ev::Hit);
                self.say("HIT");
            }
            _ => {}
        }
    }

    fn pad_hold(&mut self, p: usize) {
        if self.screen == S_SCENE {
            let k = self.sh.get(G_SCENE) as usize;
            let mut s = self.scene.clone();
            if p != k {
                s.name = format!("{} {}", s.name.trim_end_matches(|c: char| c.is_ascii_digit() || c == ' '), p + 1);
            }
            self.slots[p] = s;
            self.say(format!("SAVED TO PAD {}", p + 1));
            return;
        }
        match p {
            8..=13 => {
                let v = p - 8;
                if v < NV {
                    let m = !self.sh.mute[v].load(Relaxed);
                    self.sh.mute[v].store(m, Relaxed);
                    self.say(format!("VOICE {} {}", v + 1, if m { "MUTED" } else { "BACK" }));
                }
            }
            14 => {
                self.sh.fire_event(Ev::Breath);
                self.say("BREATH");
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------------ the dials

    fn weather_step(&mut self, d: i32) {
        if self.sh.get(G_RUNS) != 0 {
            self.nudge_w = (self.nudge_w + d as f32 * 0.02).clamp(-0.6, 0.6);
            self.sh.nudge[0].set(self.nudge_w);
        } else {
            self.sh.t.nudge(G_WEATHER, d * 2);
        }
        self.say(format!("WEATHER {:.2}", self.sh.out.weather.get()));
    }

    fn scene_rows_step(&mut self, down: i32) {
        self.scene_row = (self.scene_row as i32 + down).rem_euclid(SCENE_ROWS as i32) as usize;
        self.sel_node = None;
        self.sel_ev = None;
    }

    fn dial1(&mut self, d: i32) {
        let coarse = d.abs() > 1;
        match self.screen {
            S_LOOPS if self.preset_focus => self.step_preset(d),
            S_LOOPS => {
                let i = vp(self.sel_voice, VPARAMS[self.vparam % VPARAMS.len()]);
                self.adjust(i, d, coarse);
                self.say(format!("{}: {}", setting_name(i), self.show(i)));
            }
            S_SCENE => match self.scene_row {
                0 => {
                    let k = (self.sh.get(G_SCENE) + d.signum()).rem_euclid(SLOTS as i32) as usize;
                    self.load_slot(k);
                    self.say(format!("SCENE {}", self.scene.name));
                }
                1 => self.adjust(G_LEN, d, coarse),
                r @ 2..=5 => {
                    let l = r - 2;
                    let n = self.scene.lanes[l].len();
                    if n == 0 {
                        return;
                    }
                    let k = self.sel_node.filter(|k| *k < n).unwrap_or_else(|| {
                        let now = self.sh.out.scene_frac.get();
                        (0..n).min_by(|a, b| (self.scene.lanes[l][*a].0 - now).abs().total_cmp(&(self.scene.lanes[l][*b].0 - now).abs())).unwrap_or(0)
                    });
                    self.sel_node = Some(k);
                    let v = &mut self.scene.lanes[l][k].1;
                    *v = (*v + d as f32 * 0.02).clamp(0.0, 1.0);
                    self.put_scene();
                    self.say(format!("{} NODE {}: {:.2}", LANE_NAMES[l], k + 1, self.scene.lanes[l][k].1));
                }
                _ => {
                    let step = d.signum();
                    if let Some(e) = self.sel_ev.filter(|e| *e < self.scene.events.len()) {
                        let k = (self.scene.events[e].1 as i32 + step).rem_euclid(EVENT_NAMES.len() as i32) as u8;
                        self.scene.events[e].1 = Ev::from_u8(k);
                        self.put_scene();
                        self.say(format!("EVENT: {}", self.scene.events[e].1.name()));
                    } else {
                        let k = (self.ev_kind as i32 + step).rem_euclid(EVENT_NAMES.len() as i32) as u8;
                        self.ev_kind = Ev::from_u8(k);
                        self.say(format!("NEXT EVENT TO ADD: {}", self.ev_kind.name()));
                    }
                }
            },
            S_SPACE => {
                let i = SPACE_ITEMS[self.space_focus % SPACE_ITEMS.len()];
                self.adjust(i, d, coarse);
                self.say(format!("{}: {}", setting_name(i), self.show(i)));
            }
            _ => {
                self.adjust(G_SPEED, d, false);
                self.say(format!("TAPE SPEED {}", self.show(G_SPEED)));
            }
        }
    }

    fn knob_press(&mut self) {
        match self.screen {
            S_LOOPS => {
                self.preset_focus = false;
                self.vparam = (self.vparam + 1) % VPARAMS.len();
                self.say(format!("EDITING {}", setting_name(vp(self.sel_voice, VPARAMS[self.vparam])).to_uppercase()));
            }
            S_SCENE => {
                if self.scene_row >= 2 && self.scene_row <= 5 {
                    let n = self.scene.lanes[self.scene_row - 2].len().max(1);
                    self.sel_node = Some(self.sel_node.map_or(0, |k| (k + 1) % n));
                } else if self.scene_row == 6 {
                    let n = self.scene.events.len();
                    self.sel_ev = if n == 0 { None } else { Some(self.sel_ev.map_or(0, |k| (k + 1) % n)) };
                }
            }
            S_SPACE => {
                let v = 1 - self.sh.get(G_FREEZE);
                self.sh.t.set(G_FREEZE, v);
                self.say(if v != 0 { "TAIL FROZEN" } else { "TAIL FREE" });
            }
            _ => {
                let v = 1 - self.sh.get(G_PITCH);
                self.sh.t.set(G_PITCH, v);
                self.say(PITCH_NAMES[v as usize]);
            }
        }
    }

    /// Everything the frame does besides reading the controls.
    pub(super) fn upkeep(&mut self) {
        // the weather nudge made on the dial fades away over about forty seconds
        if self.nudge_w != 0.0 {
            self.nudge_w *= (-TICK_S / 40.0).exp();
            if self.nudge_w.abs() < 0.002 {
                self.nudge_w = 0.0;
            }
            self.sh.nudge[0].set(self.nudge_w);
        }
        self.sel_voice = self.sel_voice.min(self.nv().max(1) - 1);
        self.sync_dirty(false);
        if self.sh.get(G_RUNS) != 0 && self.sh.get(G_LEN) > 0 {
            // the slot's scene follows what the screen holds
        }
    }

    pub(super) fn background(&mut self) {
        if self.slide.is_some() {
            self.slide_speed();
        } else {
            self.read_platter(&Input::default());
            self.platter_step();
        }
        self.upkeep();
    }

    pub(super) fn handle(&mut self, input: &Input) {
        self.armed = !input.performance_off;
        self.read_platter(input);
        self.hands(input);
        self.platter_step();
        let grid = if self.armed { input.grid } else { [false; 16] };
        self.pads(&grid, &input.pad_pressure);
        if input.shoulder_press[1] {
            self.menu = !self.menu;
        }
        if self.menu {
            let n = self.sheet().len();
            if input.navigation_steps != 0 {
                self.focus = (self.focus as i32 + input.navigation_steps.signum()).rem_euclid(n as i32) as usize;
            }
            self.focus = self.focus.min(n - 1);
            let r = self.row();
            if input.nav_select {
                self.reset(r);
                self.say("BACK TO ITS DEFAULT");
            }
            if input.dial1() != 0 {
                self.adjust(r, input.dial1(), true);
            }
            if input.dial2() != 0 {
                self.adjust(r, input.dial2(), false);
            }
        } else {
            // Down is +1 (the shell's rule): down the list, to the next screen; Up raises a value.
            let down = input.navigation_steps.signum();
            if down != 0 && input.shoulders[0] {
                self.screen = (self.screen as i32 + down).rem_euclid(4) as usize;
            } else if down != 0 {
                match self.screen {
                    S_LOOPS => {
                        let n = self.nv().max(1) as i32;
                        self.sel_voice = (self.sel_voice as i32 + down).rem_euclid(n) as usize;
                    }
                    S_SCENE => self.scene_rows_step(down),
                    S_SPACE => self.space_focus = (self.space_focus as i32 + down).rem_euclid(SPACE_COUNT as i32) as usize,
                    _ => {
                        let m = (self.sh.get(G_PLATTER) - down).rem_euclid(4);
                        self.sh.t.set(G_PLATTER, m);
                        self.say(PLATTER_NAMES[m as usize]);
                    }
                }
            }
            if input.dial1() != 0 && !input.shoulders[0] {
                self.dial1(input.dial1());
            } else if input.dial1() != 0 {
                self.dial1(input.dial1().signum() * 2);
            }
            if input.dial2() != 0 {
                self.weather_step(input.dial2());
            }
            if input.knob1_press {
                self.knob_press();
            }
            if input.knob2_press {
                self.sh.fire_event(Ev::Hit);
                self.say("HIT");
            }
            if input.nav_select {
                self.toggle_play();
            }
        }
        self.upkeep();
    }

    // ------------------------------------------------------------------ the pointer

    pub fn pointer(&mut self, x: f32, y: f32) {
        if x < 0.0 || y < 0.0 {
            self.release();
            return;
        }
        if !self.down {
            self.down = true;
            self.down_frames = 0;
            self.moved = false;
            self.press_at = (x, y);
            self.press(x, y);
        } else {
            self.down_frames += 1;
            if (x - self.press_at.0).abs() + (y - self.press_at.1).abs() > 10.0 {
                self.moved = true;
            }
            self.drag(x, y);
        }
    }

    fn release(&mut self) {
        match self.grab {
            Grab::Voice(v) => {
                if !self.moved {
                    self.sel_voice = v;
                    self.say(format!("VOICE {} SELECTED", v + 1));
                }
            }
            Grab::Node(l, k) => {
                if !self.moved && self.down_frames >= HOLD_FRAMES {
                    let n = self.scene.lanes[l].len();
                    if k > 0 && k + 1 < n {
                        self.scene.lanes[l].remove(k);
                        self.sel_node = None;
                        self.say("NODE REMOVED");
                    }
                }
                self.put_scene();
            }
            Grab::Event(e) => {
                if !self.moved && self.down_frames >= HOLD_FRAMES && e < self.scene.events.len() {
                    self.scene.events.remove(e);
                    self.sel_ev = None;
                    self.say("EVENT REMOVED");
                } else if !self.moved && e < self.scene.events.len() && self.scene.events[e].1 == Ev::Mode {
                    let a = (self.scene.events[e].2 as usize + 1) % 16;
                    self.scene.events[e].2 = a as u8;
                    self.say(format!("MODE: {}", crate::app::music_scales::SCALE_TYPES[a].0.to_uppercase()));
                }
                self.put_scene();
            }
            _ => {}
        }
        self.grab = Grab::None;
        self.down = false;
    }

    fn press(&mut self, x: f32, y: f32) {
        self.grab = Grab::Other;
        let (xi, yi) = (x as i32, y as i32);
        // the sheet covers the whole picture, its own words along the bottom
        if self.menu {
            return self.press_sheet(xi, yi);
        }
        // the screens along the bottom
        for i in 0..4 {
            if inside(tab_rect(i), xi, yi) {
                self.screen = i;
                return;
            }
        }
        if inside(play_rect(), xi, yi) {
            self.toggle_play();
            return;
        }
        if inside(menu_rect(), xi, yi) {
            self.menu = true;
            return;
        }
        match self.screen {
            S_LOOPS => self.press_loops(xi, yi),
            S_SCENE => self.press_scene(x, y),
            S_SPACE => self.press_space(x, y),
            _ => self.press_platter(x, y),
        }
    }

    fn press_sheet(&mut self, x: i32, y: i32) {
        if y >= kit::SHEET_Y {
            let w = (0..4).find(|k| x >= kit::SHEET_X[*k] && x < kit::SHEET_X[*k] + kit::SHEET_W);
            match w {
                Some(0) => self.focus = self.page_start((self.page() + 1) % self.pages()),
                Some(1) => self.preset_request = true,
                Some(3) => self.menu = false,
                _ => {}
            }
            return;
        }
        let rows = self.groups()[self.page()].1.len();
        for i in 0..rows.min(kit::ROWS_PER_PAGE) {
            let (rx, ry, rw, rh) = kit::sheet_row(i);
            if inside((rx, ry, rw, rh), x, y) {
                let g = self.page_start(self.page()) + i;
                if self.focus == g {
                    let r = self.row();
                    self.adjust(r, if x < rx + rw / 2 { -1 } else { 1 }, false);
                } else {
                    self.focus = g;
                }
                return;
            }
        }
    }

    fn press_loops(&mut self, x: i32, y: i32) {
        // the bottom strip: PRESET, the page key, five of the chosen voice's settings
        let r = preset_rect();
        if inside(r, x, y) {
            if self.preset_focus {
                self.step_preset(if x < r.0 + r.2 / 2 { -1 } else { 1 });
            } else {
                self.preset_focus = true;
                self.say(format!("PRESET {}: TURN THE DIAL", self.preset_name().to_uppercase()));
            }
            return;
        }
        if inside(vpage_rect(), x, y) {
            self.preset_focus = false;
            self.vparam = (self.vparam % VPARAMS.len() + 5) % VPARAMS.len();
            self.say(format!("VOICE {} SETTINGS {}/2", self.sel_voice + 1, self.vparam / 5 + 1));
            return;
        }
        for k in 0..5 {
            let r = vparam_rect(k);
            if inside(r, x, y) {
                let p = (self.vparam % VPARAMS.len()) / 5 * 5 + k;
                let i = vp(self.sel_voice, VPARAMS[p]);
                if !self.preset_focus && p == self.vparam % VPARAMS.len() {
                    self.adjust(i, if x < r.0 + r.2 / 2 { -1 } else { 1 }, false);
                } else {
                    self.preset_focus = false;
                    self.vparam = p;
                }
                self.say(format!("{}: {}", setting_name(i), self.show(i)));
                return;
            }
        }
        let nv = self.nv();
        for v in 0..nv {
            if inside(voice_rect(v), x, y) {
                self.grab = Grab::Voice(v);
                // a touch on the name of the voice already chosen turns it off and on
                if v == self.sel_voice && x < LANE_X0 {
                    let m = !self.sh.mute[v].load(Relaxed);
                    self.sh.mute[v].store(m, Relaxed);
                    self.say(format!("VOICE {} {}", v + 1, if m { "MUTED" } else { "BACK" }));
                }
                return;
            }
        }
        if nv < NV && inside(voice_rect(nv), x, y) {
            let i = vp(nv, V_ON);
            self.sh.t.set(i, 1);
            self.sh.t.set(G_VOICES, nv as i32 + 1);
            self.sel_voice = nv;
            self.sync_dirty(false);
            self.say(format!("VOICE {} ADDED", nv + 1));
            return;
        }
        if inside(weather_rect(), x, y) {
            self.grab = Grab::Slide(G_WEATHER);
            self.drag(x as f32, y as f32);
            return;
        }
        if inside(rec_rect(), x, y) {
            self.toggle_take();
            return;
        }
        if inside(hands_rect(), x, y) {
            self.latch_hands();
            return;
        }
        if inside(horizon_rect(), x, y) {
            let h = self.horizon();
            self.say(h.note.to_uppercase());
        }
    }

    fn press_scene(&mut self, x: f32, y: f32) {
        let (xi, yi) = (x as i32, y as i32);
        let cur = self.sh.get(G_SCENE) as usize;
        let page = cur / 4;
        for k in 0..4 {
            if inside(chip_rect(k), xi, yi) {
                self.scene_row = 0;
                if page * 4 + k == cur {
                    self.say(format!("SCENE {}", self.scene.name));
                } else {
                    self.load_slot(page * 4 + k);
                    self.say(format!("SCENE {}", self.scene.name));
                }
                return;
            }
        }
        if inside(new_rect(), xi, yi) {
            let free = (0..SLOTS).map(|k| (cur + 1 + k) % SLOTS).find(|k| self.slots[*k].name.starts_with("NEW"));
            match free {
                Some(k) => {
                    self.slots[k] = Scene::flat(&format!("NEW {}", k + 1));
                    self.load_slot(k);
                    self.say("A NEW FLAT SCENE");
                }
                None => self.say("EVERY SLOT HAS A SCENE: HOLD A PAD TO SAVE OVER ONE"),
            }
            return;
        }
        if inside(page_rect(), xi, yi) {
            let next = ((page + 1) % 4) * 4;
            self.load_slot(next);
            self.say(format!("SCENE {}", self.scene.name));
            return;
        }
        if inside(length_rect(), xi, yi) {
            self.scene_row = 1;
            let v = self.sh.get(G_LEN);
            self.sh.t.set(G_LEN, if v >= 60 { 10 } else { v + 5 });
            return;
        }
        // the time scale: a touch there moves the piece's clock
        if yi >= 338 && yi < 372 && xi >= GRAPH_X && xi <= GRAPH_X + GRAPH_W {
            let frac = ((x - GRAPH_X as f32) / GRAPH_W as f32).clamp(0.0, 1.0);
            let secs = frac * self.sh.get(G_LEN) as f32 * 60.0;
            self.sh.seek.set(secs);
            self.sh.seek_gen.fetch_add(1, Relaxed);
            self.say(format!("JUMP TO {}", clock_text(secs)));
            return;
        }
        if inside(events_rect(), xi, yi) {
            self.scene_row = 6;
            self.sel_node = None;
            let t = ((x - GRAPH_X as f32) / GRAPH_W as f32).clamp(0.0, 1.0);
            let near = (0..self.scene.events.len()).min_by(|a, b| (self.scene.events[*a].0 - t).abs().total_cmp(&(self.scene.events[*b].0 - t).abs()));
            if let Some(e) = near.filter(|e| ((self.scene.events[*e].0 - t).abs() * GRAPH_W as f32) < 34.0) {
                self.sel_ev = Some(e);
                self.grab = Grab::Event(e);
            } else if self.scene.events.len() < EVENTS {
                let kind = self.ev_kind;
                self.scene.events.push((t, kind, 0));
                self.scene.sanitise();
                let e = self.scene.events.iter().position(|ev| (ev.0 - t).abs() < 1e-4).unwrap_or(0);
                self.sel_ev = Some(e);
                self.grab = Grab::Event(e);
                self.put_scene();
                self.say(format!("ADDED {}", kind.name()));
            }
            return;
        }
        for l in 0..LANES {
            if inside(lane_rect(l), xi, yi) {
                self.scene_row = 2 + l;
                self.sel_ev = None;
                let t = ((x - GRAPH_X as f32) / GRAPH_W as f32).clamp(0.0, 1.0);
                let (ly, lh) = (lane_rect(l).1 as f32, lane_rect(l).3 as f32);
                let v = (1.0 - (y - ly - 6.0) / (lh - 12.0)).clamp(0.0, 1.0);
                let nodes = &self.scene.lanes[l];
                let near = (0..nodes.len()).min_by(|a, b| {
                    let da = ((nodes[*a].0 - t) * GRAPH_W as f32).powi(2) + ((nodes[*a].1 - v) * (lh - 12.0)).powi(2);
                    let db = ((nodes[*b].0 - t) * GRAPH_W as f32).powi(2) + ((nodes[*b].1 - v) * (lh - 12.0)).powi(2);
                    da.total_cmp(&db)
                });
                let hit = near.filter(|k| (((nodes[*k].0 - t) * GRAPH_W as f32).powi(2) + ((nodes[*k].1 - v) * (lh - 12.0)).powi(2)).sqrt() < 26.0);
                if let Some(k) = hit {
                    self.sel_node = Some(k);
                    self.grab = Grab::Node(l, k);
                } else if nodes.len() < NODES {
                    self.scene.lanes[l].push((t, v));
                    self.scene.sanitise();
                    let k = self.scene.lanes[l].iter().position(|n| (n.0 - t).abs() < 1e-4).unwrap_or(0);
                    self.sel_node = Some(k);
                    self.grab = Grab::Node(l, k);
                    self.put_scene();
                    self.say(format!("{} NODE ADDED", LANE_NAMES[l]));
                }
                return;
            }
            if inside(lane_label_rect(l), xi, yi) {
                self.scene_row = 2 + l;
                self.sel_node = None;
                return;
            }
        }
    }

    fn press_space(&mut self, x: f32, y: f32) {
        let (xi, yi) = (x as i32, y as i32);
        for k in 0..8 {
            if inside(space_tile(k), xi, yi) {
                self.space_focus = k;
                if SPACE_ITEMS[k] == G_FREEZE {
                    let v = 1 - self.sh.get(G_FREEZE);
                    self.sh.t.set(G_FREEZE, v);
                    self.say(if v != 0 { "TAIL FROZEN" } else { "TAIL FREE" });
                } else {
                    self.grab = Grab::Slide(SPACE_ITEMS[k]);
                    self.drag(x, y);
                }
                return;
            }
        }
        for e in 0..3 {
            if inside(echo_rect(e), xi, yi) {
                let fb = x < (echo_rect(e).0 + 56) as f32;
                let item = if fb { 9 + e * 2 } else { 8 + e * 2 };
                self.space_focus = item;
                self.grab = Grab::Slide(SPACE_ITEMS[item]);
                self.drag(x, y);
                return;
            }
        }
        for k in 0..4 {
            if inside(tail_rect(k), xi, yi) {
                self.space_focus = 14;
                self.sh.t.set(G_TAIL, k as i32);
                self.say(format!("TAIL: {}", TAIL_NAMES[k]));
                return;
            }
        }
        if inside(hand_panel(0), xi, yi) {
            self.space_focus = 15;
        } else if inside(hand_panel(1), xi, yi) {
            self.space_focus = 16;
        }
    }

    fn press_platter(&mut self, x: f32, y: f32) {
        let (xi, yi) = (x as i32, y as i32);
        for k in 0..4 {
            if inside(mode_rect(k), xi, yi) {
                self.sh.t.set(G_PLATTER, k as i32);
                self.say(PLATTER_NAMES[k]);
                return;
            }
        }
        if inside(speed_rect(), xi, yi) {
            self.grab = Grab::Speed;
            self.drag(x, y);
            return;
        }
        for k in 0..2 {
            if inside(pitch_rect(k), xi, yi) {
                self.sh.t.set(G_PITCH, k as i32);
                self.say(PITCH_NAMES[k]);
                return;
            }
        }
    }

    fn drag(&mut self, x: f32, y: f32) {
        match self.grab {
            Grab::Slide(i) => {
                let frac = match i {
                    G_WEATHER => (x - weather_rect().0 as f32 - 8.0) / (weather_rect().2 as f32 - 16.0),
                    _ => {
                        let r = self.slide_rect(i);
                        (x - (r.0 + 12) as f32) / (r.2 - 24).max(1) as f32
                    }
                }
                .clamp(0.0, 1.0);
                if i == G_WEATHER {
                    if self.sh.get(G_RUNS) != 0 {
                        self.nudge_w = (self.nudge_w + frac - self.sh.out.weather.get()).clamp(-0.6, 0.6);
                        self.sh.nudge[0].set(self.nudge_w);
                    } else {
                        self.sh.t.set(G_WEATHER, (frac * 100.0).round() as i32);
                    }
                } else {
                    self.sh.t.set_norm(i, frac);
                    self.after_change(i);
                }
            }
            Grab::Speed => {
                let r = speed_rect();
                let (x0, x1) = (r.0 as f32 + SPEED_PAD, (r.0 + r.2) as f32 - SPEED_PAD);
                let u = ((x - x0) / (x1 - x0)).clamp(0.0, 1.0);
                let mut s = 2f32.powf(u * 3.0 - 2.0);
                // soft detents at x0.5, x1 and x2
                for d in [0.5f32, 1.0, 2.0] {
                    if (s / d - 1.0).abs() < 0.04 {
                        s = d;
                    }
                }
                self.sh.t.set(G_SPEED, ((s * 100.0 / 5.0).round() as i32 * 5).clamp(25, 200));
            }
            Grab::Node(l, k) => {
                let n = self.scene.lanes[l].len();
                if k >= n {
                    return;
                }
                let (ly, lh) = (lane_rect(l).1 as f32, lane_rect(l).3 as f32);
                let v = (1.0 - (y - ly - 6.0) / (lh - 12.0)).clamp(0.0, 1.0);
                let t = ((x - GRAPH_X as f32) / GRAPH_W as f32).clamp(0.0, 1.0);
                let lo = if k == 0 { 0.0 } else { self.scene.lanes[l][k - 1].0 + 0.004 };
                let hi = if k + 1 == n { 1.0 } else { self.scene.lanes[l][k + 1].0 - 0.004 };
                let t = if k == 0 { 0.0 } else if k + 1 == n { 1.0 } else { t.clamp(lo.min(hi), hi.max(lo)) };
                self.scene.lanes[l][k] = (t, v);
                self.put_scene();
            }
            Grab::Event(e) => {
                if e < self.scene.events.len() {
                    let t = ((x - GRAPH_X as f32) / GRAPH_W as f32).clamp(0.0, 1.0);
                    self.scene.events[e].0 = t;
                    self.put_scene();
                }
            }
            _ => {}
        }
    }

    fn slide_rect(&self, i: usize) -> (i32, i32, i32, i32) {
        if let Some(k) = SPACE_ITEMS.iter().position(|s| *s == i) {
            if k < 8 {
                return space_tile(k);
            }
            if (8..14).contains(&k) {
                return echo_rect((k - 8) / 2);
            }
        }
        (0, 0, 100, 40)
    }
}

pub fn inside(r: (i32, i32, i32, i32), x: i32, y: i32) -> bool {
    x >= r.0 && y >= r.1 && x < r.0 + r.2 && y < r.1 + r.3
}
