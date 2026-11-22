//! What a touch, a pad or a dial does: the tools, the graph and fader lane, the sliders, the library and the slots.

use super::*;

const NODE_HIT: f32 = 14.0;
const EDGE_PX: f32 = 10.0;

impl EtchApp {
    // ------------------------------------------------------------------ the tools

    pub fn tools(&self) -> Vec<ToolCell> {
        if self.adjust_open && !self.menu {
            return adjust::PAGE_NAMES.iter().enumerate().map(|(k, n)| ToolCell { cap: n.to_string(), val: String::new(), on: k == self.adj_page, usable: true }).collect();
        }
        tools_of(self.sh.mode(), self.edit_page).iter().map(|t| self.tool_cell(*t)).collect()
    }

    fn on_off(v: bool) -> String {
        if v { "ON" } else { "OFF" }.to_string()
    }

    pub fn tool_cell(&self, t: Tool) -> ToolCell {
        use Tool::*;
        let g = |i: usize| self.sh.get(i);
        let plain = |s: &str, usable: bool| ToolCell { cap: s.to_string(), val: String::new(), on: false, usable };
        let kv = |c: &str, v: String, on: bool| ToolCell { cap: c.to_string(), val: v, on, usable: true };
        let node = self.sel_node.and_then(|i| self.pat.nodes.get(i));
        let gate = self.sel_gate.and_then(|i| self.pat.gates.get(i));
        match t {
            Snap => kv("SNAP", if g(P_GRID) > 0 { format!("{}/64", g(P_GRID)) } else { SNAPS[g(P_SNAP).clamp(0, 4) as usize].to_string() }, false),
            Seg => kv("SHAPE", node.map_or("-".into(), |n| if n.smooth { "SMOOTH".into() } else { "LINEAR".into() }), false),
            Level => kv("LEVEL", gate.map_or("-".into(), |g| format!("{:.0}%", g.level * 100.0)), false),
            Fade => kv("FADE", gate.map_or("-".into(), |g| ["OFF", "SHORT", "MID", "LONG"][ramp_index(g.attack)].to_string()), false),
            Delete => plain("DELETE", self.sel_node.is_some_and(|i| i > 0 && i + 1 < self.pat.nodes.len()) || self.sel_gate.is_some()),
            Clear => plain("CLEAR", true),
            Undo => plain("UNDO", self.hist.can_undo()),
            Redo => plain("REDO", self.hist.can_redo()),
            FaderHold => kv("FADER", "HOLD".into(), self.sh.hold.load(Relaxed)),
            Overdub => kv("DUB", Self::on_off(g(P_OVERDUB) != 0), g(P_OVERDUB) != 0),
            Click => kv("CLICK", Self::on_off(g(P_CLICK) != 0), g(P_CLICK) != 0),
            Simplify => kv("REDUCE", SIMPLIFY[g(P_SIMPLIFY).clamp(0, 3) as usize].to_string(), false),
            Takes => kv("TAKES", ["ONE", "TWO", "LOOP"][g(P_TAKES).clamp(0, 2) as usize].to_string(), false),
            Human => kv("HUMAN", Self::on_off(g(H_ON) != 0), g(H_ON) != 0),
            EachTake => kv("REPEAT", if g(H_EACH) != 0 { "NEW" } else { "SAME" }.to_string(), g(H_EACH) != 0),
            NewTake => plain("RE-ROLL", true),
            Torque => kv("TORQUE", format!("{}%", g(P_TORQUE)), false),
            Chain => kv("CHAIN", Self::on_off(g(P_CHAIN) != 0), g(P_CHAIN) != 0),
            Swing => kv("SWING", format!("{}%", self.pat.swing), false),
            SlotPrev => plain("SLOT -", true),
            SlotNext => plain("SLOT +", true),
            Quant => plain("QUANT", true),
            Stretch => plain("STRETCH", true),
            Squash => plain("SQUASH", true),
            Reverse => plain("REVERSE", true),
            Copy => plain("COPY", true),
            Paste => plain("PASTE", self.clip.is_some()),
            More => kv("PAGE", format!("{}/2", self.edit_page % 2 + 1), false),
            Up => plain("UP", true),
            Down => plain("DOWN", true),
            Double => plain("DOUBLE", self.pat.bars < MAX_BARS),
            Halve => plain("HALVE", self.pat.bars > MIN_BARS),
            ChainAdd => plain("CHAIN +", true),
            Save => plain("SAVE", true),
        }
    }

    /// The range the tools of EDIT act on: the one chosen on the graph, else the whole pattern.
    pub fn range(&self) -> (f32, f32) {
        self.sel.filter(|r| r.1 - r.0 >= MIN_GAP).unwrap_or((0.0, self.pat.len()))
    }
    /// The snap grid in beats: the custom one when it is set, else the SNAP setting's (0: off).
    pub fn grid(&self) -> f32 {
        match self.sh.get(P_GRID) {
            0 => SNAP_BEATS[self.sh.get(P_SNAP).clamp(0, 4) as usize],
            n => n as f32 / 64.0,
        }
    }
    /// How much STRETCH lengthens a range (SQUASH shortens it by the same factor).
    pub fn stretch_factor(&self) -> f32 {
        self.sh.get(P_STRETCH) as f32 / 100.0
    }
    /// One step of UP and DOWN, turns.
    pub fn shift_step(&self) -> f32 {
        self.sh.get(P_SHIFT) as f32 / 64.0
    }

    pub fn tool(&mut self, t: Tool) {
        use Tool::*;
        let r = self.range();
        match t {
            Snap => self.sh.t.nudge(P_SNAP, 1),
            Seg => match self.sel_node {
                Some(i) if i + 1 < self.pat.nodes.len() => {
                    self.push_hist();
                    self.pat.nodes[i].smooth = !self.pat.nodes[i].smooth;
                    self.mark_edited();
                    self.touched_pattern();
                }
                _ => self.say("TOUCH A NODE FIRST"),
            },
            Level => match self.sel_gate {
                Some(i) if i < self.pat.gates.len() => {
                    self.push_hist();
                    let now = self.pat.gates[i].level;
                    let k = LEVELS.iter().position(|l| (l - now).abs() < 0.02).map_or(0, |k| (k + 1) % LEVELS.len());
                    self.pat.gates[i].level = LEVELS[k];
                    self.mark_edited();
                    self.touched_pattern();
                }
                _ => self.say("TOUCH A GATE FIRST"),
            },
            Fade => match self.sel_gate {
                Some(i) if i < self.pat.gates.len() => {
                    self.push_hist();
                    let k = (ramp_index(self.pat.gates[i].attack) + 1) % RAMPS.len();
                    let half = (self.pat.gates[i].t1 - self.pat.gates[i].t0) / 2.0;
                    self.pat.gates[i].attack = RAMPS[k].min(half);
                    self.pat.gates[i].release = RAMPS[k].min(half);
                    self.mark_edited();
                    self.touched_pattern();
                }
                _ => self.say("TOUCH A GATE FIRST"),
            },
            Delete => {
                if let Some(i) = self.sel_gate.filter(|i| *i < self.pat.gates.len()) {
                    self.push_hist();
                    self.pat.gates.remove(i);
                    self.mark_edited();
                    self.sel_gate = None;
                    self.touched_pattern();
                } else if let Some(i) = self.sel_node.filter(|i| *i > 0 && *i + 1 < self.pat.nodes.len()) {
                    self.push_hist();
                    self.pat.nodes.remove(i);
                    self.mark_edited();
                    self.sel_node = None;
                    self.touched_pattern();
                } else {
                    self.say("TOUCH A NODE OR A GATE FIRST");
                }
            }
            Clear => {
                let mut p = Pattern::blank(self.pat.bars);
                (p.name, p.sound, p.bpm, p.swing) = (self.pat.name.clone(), self.pat.sound.clone(), self.pat.bpm, self.pat.swing);
                self.replace(p);
                self.tech = None;
                self.say("CLEARED: UNDO BRINGS IT BACK");
            }
            Undo => self.undo(),
            Redo => self.redo(),
            FaderHold => {}
            Overdub => self.sh.t.nudge(P_OVERDUB, 1),
            Click => self.sh.t.nudge(P_CLICK, 1),
            Simplify => self.sh.t.nudge(P_SIMPLIFY, 1),
            Takes => self.sh.t.nudge(P_TAKES, 1),
            Human => self.sh.t.nudge(H_ON, 1),
            EachTake => self.sh.t.nudge(H_EACH, 1),
            NewTake => {
                let s = self.sh.get(H_SEED) % 999 + 1;
                self.sh.t.set(H_SEED, s);
                self.say(format!("NEW TAKE: SEED {s}"));
            }
            Torque => {
                let now = self.sh.get(P_TORQUE);
                let k = TORQUES.iter().position(|v| *v == now).map_or(0, |k| (k + 1) % TORQUES.len());
                self.sh.t.set(P_TORQUE, TORQUES[k]);
            }
            Chain => self.sh.t.nudge(P_CHAIN, 1),
            Swing => {
                let k = SWINGS.iter().position(|v| *v == self.pat.swing).map_or(0, |k| (k + 1) % SWINGS.len());
                self.push_hist();
                self.pat.swing = SWINGS[k];
                self.touched_pattern();
            }
            SlotPrev => self.recall((self.slot + SLOTS - 1) % SLOTS),
            SlotNext => self.recall((self.slot + 1) % SLOTS),
            Quant => {
                let grid = if self.grid() > 0.0 { self.grid() } else { 0.25 };
                let p = edit::quantise_by(&self.pat, r, grid, self.sh.get(P_QSTR) as f32 / 100.0);
                self.replace(p);
                self.say(format!("QUANTISED TO {}", if self.grid() > 0.0 { SNAPS[self.sh.get(P_SNAP) as usize] } else { "1/16" }));
            }
            Stretch => {
                let p = edit::stretch(&self.pat, r, self.stretch_factor());
                self.replace(p);
            }
            Squash => {
                let p = edit::stretch(&self.pat, r, 1.0 / self.stretch_factor());
                self.replace(p);
            }
            Reverse => {
                let p = edit::reverse(&self.pat, r);
                self.replace(p);
            }
            Copy => {
                let c = edit::copy(&self.pat, r);
                self.say(format!("COPIED {:.2} BEATS", c.len));
                self.clip = Some(c);
            }
            Paste => match self.clip.clone() {
                Some(c) => {
                    let p = edit::paste(&self.pat, &c, r.0);
                    self.replace(p);
                }
                None => self.say("NOTHING COPIED"),
            },
            More => self.edit_page = (self.edit_page + 1) % 2,
            Up => {
                let p = edit::transpose(&self.pat, r, self.shift_step());
                self.replace(p);
            }
            Down => {
                let p = edit::transpose(&self.pat, r, -self.shift_step());
                self.replace(p);
            }
            Double => match edit::double(&self.pat) {
                Some(p) => self.replace(p),
                None => self.say("ALREADY FOUR BARS"),
            },
            Halve => match edit::halve(&self.pat) {
                Some(p) => self.replace(p),
                None => self.say("ALREADY ONE BAR"),
            },
            ChainAdd => {
                if self.slots[self.slot].is_none() {
                    self.slots[self.slot] = Some(self.pat.clone());
                    self.slot_tech[self.slot] = self.tech.clone();
                }
                let at = self.chain.iter().position(|s| *s == NO_SLOT).unwrap_or_else(|| {
                    self.chain = [NO_SLOT; CHAIN];
                    0
                });
                self.chain[at] = self.slot as u8;
                self.gen += 1;
                self.say(format!("CHAIN {}: SLOT {}", at + 1, self.slot + 1));
            }
            Save => self.save_slot(self.slot),
        }
    }

    fn snap_now(&self) -> Snap {
        Snap { pat: self.pat.clone(), tech: self.tech.clone() }
    }
    pub fn undo(&mut self) {
        match self.hist.undo_snap(self.snap_now()) {
            Some(s) => {
                (self.pat, self.tech) = (s.pat, s.tech);
                self.sel_node = None;
                self.sel_gate = None;
                self.edit_fld = None;
                self.touched_pattern();
            }
            None => self.say("NOTHING TO UNDO"),
        }
    }
    pub fn redo(&mut self) {
        match self.hist.redo_snap(self.snap_now()) {
            Some(s) => {
                (self.pat, self.tech) = (s.pat, s.tech);
                self.sel_node = None;
                self.sel_gate = None;
                self.edit_fld = None;
                self.touched_pattern();
            }
            None => self.say("NOTHING TO REDO"),
        }
    }

    // ------------------------------------------------------------------ slots and the library

    /// A pattern that has just come in sets the tempo and the sound it is made for.
    fn adopt(&mut self) {
        if !self.transport.follows() {
            self.sh.t.set(P_TEMPO, self.pat.bpm as i32);
        }
        let name = self.pat.sound.clone();
        if !name.is_empty() {
            self.sounds.pick_by_name(&name, &self.sh);
        }
    }

    pub fn recall(&mut self, slot: usize) {
        let slot = slot % SLOTS;
        self.slot = slot;
        match self.slots[slot].clone() {
            Some(p) => {
                self.replace(p);
                // a pattern that was saved with its technique comes back with it (as it was saved: parametric or edited)
                self.tech = self.slot_tech[slot].clone();
                self.adopt();
                self.say(format!("SLOT {}: {}", slot + 1, self.pat.name));
            }
            None => self.say(format!("SLOT {} IS EMPTY: HOLD ITS PAD TO SAVE HERE", slot + 1)),
        }
    }

    pub fn save_slot(&mut self, slot: usize) {
        let slot = slot % SLOTS;
        self.slots[slot] = Some(self.pat.clone());
        self.slot_tech[slot] = self.tech.clone();
        self.slot = slot;
        self.gen += 1;
        self.say(format!("SAVED IN SLOT {}", slot + 1));
    }

    /// The sixteen pads are the sixteen slots: a touch recalls, a hold of 0.6 s saves.
    pub fn pads(&mut self, grid: &[bool; 16]) {
        for p in 0..16 {
            let (down, was) = (grid[p], self.prev_grid[p]);
            if down && !was {
                self.pad_held[p] = 1;
                self.pad_saved[p] = false;
            } else if down && was {
                self.pad_held[p] += 1;
                if self.pad_held[p] == SAVE_FRAMES && self.armed {
                    self.save_slot(p);
                    self.pad_saved[p] = true;
                }
            } else if !down && was {
                if !self.pad_saved[p] && self.pad_held[p] < SAVE_FRAMES && self.armed {
                    self.recall(p);
                }
                self.pad_held[p] = 0;
            }
        }
        self.prev_grid = *grid;
    }

    pub fn lib_list(&self) -> Vec<usize> {
        library::of_category(self.lib_cat)
    }

    pub fn lib_tab(&mut self, cat: usize) {
        self.lib_cat = cat.min(2);
        self.lib_scroll = 0;
        self.lib_sel = self.lib_list().first().copied();
    }

    /// Loads library pattern `idx` in place of the one being worked on. Browsing with the dial does not fill the undo
    /// list with patterns that were only passed through.
    pub fn load_library(&mut self, idx: usize, browse: bool) {
        let Some(e) = library::all().get(idx) else { return };
        if !browse || self.lib_loaded.as_ref() != Some(&self.pat) {
            self.push_hist();
        }
        self.pat = e.pattern.clone();
        self.tech = Some(library::fresh(idx));
        self.lib_loaded = Some(self.pat.clone());
        self.lib_sel = Some(idx);
        self.sel_node = None;
        self.sel_gate = None;
        self.sel = None;
        self.touched_pattern();
        self.adopt();
        // the saving hint only where it is true: not when this very pattern is already in the slot
        let saved = self.slots[self.slot].as_ref() == Some(&self.pat);
        self.say(if saved { format!("{} LOADED", e.name) } else { format!("{} LOADED: HOLD A PAD TO SAVE", e.name) });
    }

    /// The dial: the next or previous pattern of the category, loaded.
    pub fn lib_step(&mut self, d: i32) {
        let list = self.lib_list();
        if list.is_empty() {
            return;
        }
        let at = self.lib_sel.and_then(|s| list.iter().position(|x| *x == s)).unwrap_or(0) as i32;
        let n = (at + d.signum()).clamp(0, list.len() as i32 - 1) as usize;
        if self.lib_scroll > n {
            self.lib_scroll = n;
        } else if n >= self.lib_scroll + LIB_ROWS {
            self.lib_scroll = n + 1 - LIB_ROWS;
        }
        self.load_library(list[n], true);
    }

    // ------------------------------------------------------------------ touch

    fn rows_on_page(&self) -> usize {
        self.page_rows().len()
    }

    /// What a finger can land on now.
    pub fn hit_list(&self, rows: usize) -> Vec<Hit> {
        if self.adjust_open && !self.menu {
            hits_ex(false, rows, Some(&self.adj_kinds()))
        } else {
            hits(self.menu, rows)
        }
    }

    pub fn current_frame(&self) -> Frame {
        self.frame_lock.unwrap_or_else(|| self.frame_of(&self.pat))
    }


    pub fn pointer(&mut self, x: f32, y: f32) {
        if x < 0.0 || y < 0.0 {
            self.release();
            return;
        }

        let first = !self.down;
        self.down = true;
        if first {
            self.press(x, y);
        } else {
            self.drag(x, y);
        }
    }

    fn release(&mut self) {
        match self.grab {
            Grab::Tool(k) => {
                if tools_of(self.sh.mode(), self.edit_page)[k] == Tool::FaderHold {
                    self.touch_hold = false;
                    self.sh.hold.store(false, Relaxed);
                }
            }
            Grab::Lib(_, _, moved, row) => {
                if !moved {
                    self.tap_row(row);
                }
            }
            Grab::Range(_) => {
                if self.sel.is_some_and(|r| r.1 - r.0 < MIN_GAP) {
                    self.sel = None;
                }
            }
            Grab::Slide(..) => {}
            Grab::Node(_) | Grab::Gate(..) => {
                let keep = (self.sel_node.map(|i| self.pat.nodes.get(i).copied()), self.sel_gate.map(|i| self.pat.gates.get(i).copied()));
                self.pat.sanitise();
                // sanitising can drop or move what was dragged: the selection follows by value
                self.sel_node = keep.0.flatten().and_then(|n| self.pat.nodes.iter().position(|m| (m.t - n.t).abs() < 1e-3));
                self.sel_gate = keep.1.flatten().and_then(|g| self.pat.gates.iter().position(|m| (m.t0 - g.t0).abs() < 1e-3));
                self.touched_pattern();
            }
            _ => {}
        }
        self.grab = Grab::None;
        self.down = false;
        self.frame_lock = None;
        self.adj_hold = None;
        self.edit_fld = None;
    }

    fn tap_row(&mut self, row: usize) {
        let list = self.lib_list();
        let Some(idx) = list.get(self.lib_scroll + row).copied() else { return };
        if self.lib_sel == Some(idx) {
            self.load_library(idx, false);
        } else {
            self.lib_sel = Some(idx);
            self.say(format!("{}: TAP AGAIN TO LOAD", library::all()[idx].name));
        }
    }

    fn press(&mut self, x: f32, y: f32) {
        let rows = self.rows_on_page();
        let Some(hit) = self.hit_list(rows).into_iter().find(|h| h.contains(x, y)) else {
            self.grab = Grab::Other;
            return;
        };
        self.grab = Grab::Other;
        // whatever the last thing said is not about this
        if !self.menu {
            self.status.clear();
        }
        match hit.id {
            HitId::Rec => self.toggle_rec(),
            HitId::Play => self.toggle_play(),
            HitId::Menu => self.menu = true,
            HitId::Rail(m) => self.set_mode(m),
            HitId::Adjust => {
                self.adjust_open = !self.adjust_open;
                self.adj_hold = None;
                self.frame_lock = None;
                self.edit_fld = None;
            }
            HitId::AdjTab(k) => self.adj_select_page(k),
            HitId::AdjMinus(sl) => self.adj_press_step(sl, -1),
            HitId::AdjPlus(sl) => self.adj_press_step(sl, 1),
            HitId::AdjMid(sl) => {
                self.grab = Grab::Slide(sl, x, 0);
                self.adj_focus_slot(sl);
            }
            HitId::AdjTile(sl) => self.adj_press_tile(sl),
            HitId::Tool(k) => {
                let t = tools_of(self.sh.mode(), self.edit_page)[k];
                self.grab = Grab::Tool(k);
                if t == Tool::FaderHold {
                    self.touch_hold = true;
                    self.sh.hold.store(self.armed, Relaxed);
                } else {
                    self.tool(t);
                }
            }
            HitId::Graph => self.graph_press(x, y),
            HitId::Fader => self.fader_press(x, y),
            HitId::Hum(k) => {
                self.grab = Grab::Hum(k);
                self.hum_set(k, x);
            }
            HitId::Tab(k) => self.lib_tab(k),
            HitId::Row(r) => self.grab = Grab::Lib(y, self.lib_scroll, false, r),
            HitId::SheetRow(i) => {
                let g = self.page_start(self.page()) + i;
                if self.focus == g {
                    let (rx, _, rw, _) = kit::sheet_row(i);
                    let r = self.row();
                    self.adjust(r, if x < (rx + rw / 2) as f32 { -1 } else { 1 }, false);
                } else {
                    self.focus = g.min(self.sheet().len() - 1);
                }
            }
            HitId::Page => self.focus = self.page_start((self.page() + 1) % self.pages()),
            HitId::SheetPresets => self.preset_request = true,
            HitId::Close => self.menu = false,
        }
    }

    fn hum_set(&mut self, k: usize, x: f32) {
        let (bx, bw) = ((HUM_X + k as i32 * HUM_W + 6) as f32, (HUM_W - 14) as f32);
        self.sh.t.set_norm(HUM_SETTINGS[k], ((x - bx) / bw).clamp(0.0, 1.0));
    }

    fn drag(&mut self, x: f32, y: f32) {
        let f = self.current_frame();
        let grid = self.grid();
        match self.grab {
            Grab::Hum(k) => self.hum_set(k, x),
            Grab::Slide(sl, x0, done) => {
                let steps = ((x - x0) / adjust::DRAG_PX).trunc() as i32;
                if steps != done {
                    self.adj_drag_steps(sl, steps - done);
                    self.grab = Grab::Slide(sl, x0, steps);
                }
            }
            Grab::Lib(y0, s0, _, row) => {
                let total = self.lib_list().len();
                let dy = y - y0;
                if dy.abs() > 10.0 || matches!(self.grab, Grab::Lib(_, _, true, _)) {
                    let max = total.saturating_sub(LIB_ROWS) as i32;
                    self.lib_scroll = (s0 as i32 - (dy / ROW_H as f32).round() as i32).clamp(0, max) as usize;
                    self.grab = Grab::Lib(y0, s0, true, row);
                }
            }
            Grab::Node(i) if i < self.pat.nodes.len() => {
                let n = self.pat.nodes.len();
                let mut t = if grid > 0.0 { edit::snap(f.t(x), grid, f.len) } else { f.t(x) };
                let mut p = f.p(y);
                if grid > 0.0 {
                    p = (p * 64.0).round() / 64.0;
                }
                if i == 0 {
                    t = 0.0;
                } else if i + 1 == n {
                    t = f.len;
                } else {
                    t = t.clamp(self.pat.nodes[i - 1].t + MIN_GAP, self.pat.nodes[i + 1].t - MIN_GAP);
                }
                if (self.pat.nodes[i].t - t).abs() > 1e-6 || (self.pat.nodes[i].p - p.clamp(POS_MIN, POS_MAX)).abs() > 1e-6 {
                    self.mark_edited();
                }
                self.pat.nodes[i].t = t;
                self.pat.nodes[i].p = p.clamp(POS_MIN, POS_MAX);
                self.gen += 1;
            }
            Grab::Gate(i, how) if i < self.pat.gates.len() => {
                let t = f.t(x);
                let snap = |v: f32| if grid > 0.0 { edit::snap(v, grid, f.len) } else { v };
                let lo = if i > 0 { self.pat.gates[i - 1].t1 } else { 0.0 };
                let hi = self.pat.gates.get(i + 1).map_or(f.len, |g| g.t0);
                let g = self.pat.gates[i];
                let (t0, t1) = match how {
                    GateDrag::Move(off) => {
                        let w = g.t1 - g.t0;
                        let a = snap(t - off).clamp(lo, (hi - w).max(lo));
                        (a, a + w)
                    }
                    GateDrag::Left => (snap(t).clamp(lo, g.t1 - MIN_GATE), g.t1),
                    GateDrag::Right => (g.t0, snap(t).clamp(g.t0 + MIN_GATE, hi)),
                };
                if (self.pat.gates[i].t0 - t0).abs() > 1e-6 || (self.pat.gates[i].t1 - t1).abs() > 1e-6 {
                    self.mark_edited();
                }
                self.pat.gates[i].t0 = t0;
                self.pat.gates[i].t1 = t1;
                let half = (t1 - t0) / 2.0;
                self.pat.gates[i].attack = self.pat.gates[i].attack.min(half);
                self.pat.gates[i].release = self.pat.gates[i].release.min(half);
                self.gen += 1;
            }
            Grab::Range(a) => {
                let t = if grid > 0.0 { edit::snap(f.t(x), grid, f.len) } else { f.t(x) };
                self.sel = Some((a.min(t), a.max(t)));
            }
            _ => {}
        }
    }

    fn graph_press(&mut self, x: f32, y: f32) {
        let f = self.frame_of(&self.pat);
        let grid = self.grid();
        match self.sh.mode() {
            M_DRAW => {
                self.frame_lock = Some(f);
                let near = self.pat.nodes.iter().enumerate().map(|(i, n)| (i, (f.x(n.t) - x).hypot(f.y(n.p) - y))).filter(|(_, d)| *d <= NODE_HIT).min_by(|a, b| a.1.total_cmp(&b.1));
                self.sel_gate = None;
                if let Some((i, _)) = near {
                    self.push_hist();
                    self.sel_node = Some(i);
                    self.grab = Grab::Node(i);
                    return;
                }
                if self.pat.nodes.len() >= MAX_NODES {
                    self.say("THE POSITION LANE IS FULL");
                    return;
                }
                let t = if grid > 0.0 { edit::snap(f.t(x), grid, f.len) } else { f.t(x) };
                let mut p = f.p(y);
                if grid > 0.0 {
                    p = (p * 64.0).round() / 64.0;
                }
                if self.pat.nodes.iter().any(|n| (n.t - t).abs() < MIN_GAP) {
                    // on top of a node: take that one
                    if let Some(i) = self.pat.nodes.iter().position(|n| (n.t - t).abs() < MIN_GAP) {
                        self.push_hist();
                        self.sel_node = Some(i);
                        self.grab = Grab::Node(i);
                    }
                    return;
                }
                self.push_hist();
                let i = self.pat.nodes.iter().position(|n| n.t > t).unwrap_or(self.pat.nodes.len());
                let smooth = if i > 0 { self.pat.nodes[i - 1].smooth } else { true };
                self.pat.nodes.insert(i, Node { t, p: p.clamp(POS_MIN, POS_MAX), smooth });
                self.mark_edited();
                self.sel_node = Some(i);
                self.grab = Grab::Node(i);
                self.gen += 1;
            }
            M_EDIT => {
                let t = if grid > 0.0 { edit::snap(f.t(x), grid, f.len) } else { f.t(x) };
                self.sel = Some((t, t));
                self.grab = Grab::Range(t);
            }
            _ => {}
        }
    }

    fn fader_press(&mut self, x: f32, _y: f32) {
        if self.sh.mode() != M_DRAW {
            return;
        }
        let f = self.frame_of(&self.pat);
        self.frame_lock = Some(f);
        let t = f.t(x);
        let e = EDGE_PX / (FW as f32 - 12.0) * f.len;
        self.sel_node = None;
        if let Some(i) = self.pat.gates.iter().position(|g| t >= g.t0 - e && t <= g.t1 + e) {
            let g = self.pat.gates[i];
            self.push_hist();
            self.sel_gate = Some(i);
            let how = if (t - g.t0).abs() <= e && (t - g.t0).abs() <= (g.t1 - t).abs() {
                GateDrag::Left
            } else if (t - g.t1).abs() <= e {
                GateDrag::Right
            } else {
                GateDrag::Move(t - g.t0)
            };
            self.grab = Grab::Gate(i, how);
            return;
        }
        let grid = self.grid();
        let t0 = if grid > 0.0 { (t / grid).floor() * grid } else { t };
        let next = self.pat.gates.iter().find(|g| g.t0 >= t0).map_or(f.len, |g| g.t0);
        let t1 = (t0 + if grid > 0.0 { grid.max(0.25) } else { 0.25 }).min(next);
        if self.pat.gates.len() >= MAX_GATES {
            self.say("THE FADER LANE IS FULL");
            return;
        }
        if t1 - t0 < MIN_GATE {
            return;
        }
        self.push_hist();
        let i = self.pat.gates.iter().position(|g| g.t0 > t0).unwrap_or(self.pat.gates.len());
        self.pat.gates.insert(i, Gate::open(t0, t1));
        self.mark_edited();
        self.sel_gate = Some(i);
        self.grab = Grab::Gate(i, GateDrag::Right);
        self.gen += 1;
    }
}

pub fn ramp_index(r: f32) -> usize {
    RAMPS.iter().enumerate().min_by(|a, b| (a.1 - r).abs().total_cmp(&(b.1 - r).abs())).map_or(0, |(i, _)| i)
}
