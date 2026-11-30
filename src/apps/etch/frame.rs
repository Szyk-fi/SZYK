//! The frame: what the app does thirty times a second (the dials and pads, the clock, the motor), the settings sheet,
//! the picture, and the `App` and audio-processor glue.

use super::*;

/// Whether the motor is not keeping up: the platter is further from the curve than the threshold (radians). Position
/// error only; the torque the curve asks for has no say.
pub fn lag_over(err: f64, threshold: f64) -> bool {
    err.abs() > threshold
}

impl EtchApp {
    // ------------------------------------------------------------------ the settings

    pub fn label(&self, r: Row) -> String {
        match r {
            Row::Sound => "Sound".to_string(),
            Row::P(i) => DEFS[i].label.to_string(),
            Row::TorquePreset => "Torque preset".to_string(),
            Row::InertiaPreset => "Inertia preset".to_string(),
            Row::FeelPreset => "Feel preset".to_string(),
        }
    }

    pub fn show(&self, i: usize) -> String {
        let v = self.sh.get(i);
        let pick = |names: &[&str]| names[(v.max(0) as usize).min(names.len() - 1)].to_string();
        let onoff = || if v != 0 { "ON" } else { "OFF" }.to_string();
        match i {
            P_MODE => pick(&MODE_NAMES),
            P_LEVEL | P_CUE | H_TIMING | H_DRIFT | H_LAG | H_GHOST | H_TIRED | P_CLICKLVL | P_QSTR => format!("{v}%"),
            P_TEMPO => format!("{v} BPM"),
            P_TEMPO_FINE => format!("+{:.1} BPM", v as f32 / 10.0),
            P_SYNC => TRANSPORT_ITEMS[(v.max(0) as usize).min(1)].to_string(),
            P_TORQUE => format!("{:.1} MNM", torque_for(&self.sh.t)),
            P_SNAP => pick(&SNAPS),
            P_CURVE => pick(&CURVES),
            P_FHOLD => pick(&FHOLDS),
            P_TAKES => pick(&TAKES),
            P_SIMPLIFY => pick(&SIMPLIFY),
            P_CLICK | P_OVERDUB | P_CHAIN | H_ON | M_LEAD | V_ON => onoff(),
            H_EACH => if v != 0 { "A NEW TAKE" } else { "THE SAME TAKE" }.to_string(),
            H_PUSH => format!("{v:+}%"),
            P_PITCH => format!("{v:+} ST"),
            P_GRID => if v == 0 { "OFF".to_string() } else { format!("{v}/64 BEAT") },
            P_COUNTIN => pick(&["NONE", "1 BAR", "2 BARS"]),
            P_REDUCE => if v == 0 { "USE LEVEL".to_string() } else { format!("{:.3} TURN", v as f32 / 1000.0) },
            P_STRETCH => format!("{:.2}X", v as f32 / 100.0),
            P_SHIFT => format!("{:.3} TURN", v as f32 / 64.0),
            M_LEADMS => format!("+{v} MS"),
            M_HOLDK => format!("{v} MNM/RAD"),
            M_LAGDEG => format!("{v} DEG"),
            M_INERTIA => format!("{:.1} g cm2", v as f32 / 10.0),
            M_CEIL => format!("{:.1} MNM", v as f32 / 10.0),
            V_INERTIA => format!("{v} KG CM2"),
            V_START | V_BRAKE => format!("{v} MS"),
            V_COAST => format!("{v} S"),
            P_LENGTH => format!("{v}%"),
            _ => format!("{v}"),
        }
    }

    fn preset_name(list: &[(&'static str, i32)], v: i32) -> String {
        preset_at(list, v).map_or_else(|| "CUSTOM".to_string(), |k| list[k].0.to_string())
    }

    pub fn value(&self, r: Row) -> String {
        match r {
            Row::Sound => self.sounds.current.name.clone(),
            Row::P(i) => self.show(i),
            Row::TorquePreset => Self::preset_name(&TORQUE_PRESETS, self.sh.get(M_CEIL)),
            Row::InertiaPreset => Self::preset_name(&INERTIA_PRESETS, self.sh.get(M_INERTIA)),
            Row::FeelPreset => feel_preset_at(&self.sh.t).map_or_else(|| "CUSTOM".to_string(), |k| FEEL_PRESETS[k].0.to_string()),
        }
    }

    pub fn frac(&self, r: Row) -> f32 {
        match r {
            Row::Sound => self.sounds.index as f32 / (self.sounds.count().max(2) - 1) as f32,
            Row::P(i) => self.sh.t.norm(i),
            Row::TorquePreset => preset_at(&TORQUE_PRESETS, self.sh.get(M_CEIL)).map_or(0.0, |k| k as f32 / (TORQUE_PRESETS.len() - 1) as f32),
            Row::InertiaPreset => preset_at(&INERTIA_PRESETS, self.sh.get(M_INERTIA)).map_or(0.0, |k| k as f32 / (INERTIA_PRESETS.len() - 1) as f32),
            Row::FeelPreset => feel_preset_at(&self.sh.t).map_or(0.0, |k| k as f32 / (FEEL_PRESETS.len() - 1) as f32),
        }
    }

    /// The preset after (`d` > 0) or before the one the setting holds; from a custom value, the first or the last.
    fn step_preset(&mut self, list: &[(&'static str, i32)], setting: usize, d: i32) {
        let n = list.len() as i32;
        let k = match preset_at(list, self.sh.get(setting)) {
            Some(k) => (k as i32 + d.signum()).rem_euclid(n),
            None => if d > 0 { 0 } else { n - 1 },
        };
        self.sh.t.set(setting, list[k as usize].1);
    }

    /// Sets every setting of whole-feel preset `k`.
    pub fn set_feel_preset(&mut self, k: usize) {
        let (_, v) = FEEL_PRESETS[k % FEEL_PRESETS.len()];
        for (s, x) in FEEL_SETTINGS.iter().zip(v) {
            self.sh.t.set(*s, x);
        }
    }

    pub fn adjust(&mut self, r: Row, d: i32, coarse: bool) {
        if d == 0 {
            return;
        }
        match r {
            Row::Sound => {
                let n = self.sounds.count() as i32;
                let i = (self.sounds.index as i32 + d.signum()).rem_euclid(n.max(1)) as usize;
                self.sounds.pick(i, &self.sh);
            }
            Row::TorquePreset => self.step_preset(&TORQUE_PRESETS, M_CEIL, d),
            Row::InertiaPreset => self.step_preset(&INERTIA_PRESETS, M_INERTIA, d),
            Row::FeelPreset => {
                let n = FEEL_PRESETS.len() as i32;
                let k = match feel_preset_at(&self.sh.t) {
                    Some(k) => (k as i32 + d.signum()).rem_euclid(n),
                    None => 0,
                };
                self.set_feel_preset(k as usize);
            }
            Row::P(i) => {
                let big = match i {
                    P_TEMPO | H_TIMING | H_DRIFT | H_PUSH | H_LAG | H_GHOST | H_TIRED | P_LEVEL | P_CUE | M_HOLDK | P_REDUCE | P_LENGTH => 5,
                    M_INERTIA => 20,
                    V_INERTIA | V_START | V_BRAKE => 10,
                    P_GRID => 4,
                    _ => 1,
                };
                let n = if coarse && big > 1 { big } else { d.abs().min(8) };
                for _ in 0..n {
                    self.sh.t.nudge(i, d);
                }
                if i == P_MODE {
                    self.focus = 0;
                    self.edit_page = 0;
                }
            }
        }
    }

    pub fn reset(&mut self, r: Row) {
        match r {
            Row::Sound => self.sounds.pick(0, &self.sh),
            Row::P(i) => self.sh.t.reset(i),
            Row::TorquePreset => self.sh.t.reset(M_CEIL),
            Row::InertiaPreset => self.sh.t.reset(M_INERTIA),
            Row::FeelPreset => self.set_feel_preset(0),
        }
    }

    pub fn list(&self) -> Vec<Row> {
        let mut v = vec![Row::Sound];
        v.extend((0..NP).map(Row::P));
        v.push(Row::TorquePreset);
        v.push(Row::InertiaPreset);
        v.push(Row::FeelPreset);
        v
    }

    /// The settings sheet's pages: each a group of settings that belong together, the page's name along the top.
    pub fn groups(&self) -> Vec<(&'static str, Vec<Row>)> {
        use Row::*;
        vec![
            ("TEMPO AND SOUND", vec![P(P_MODE), Sound, P(P_LEVEL), P(P_TEMPO), P(P_TEMPO_FINE), P(P_LENGTH), P(P_SYNC), P(P_CUE), P(P_PITCH), P(P_CURVE), P(P_FHOLD), P(P_CHAIN)]),
            ("GRID AND RECORD", vec![P(P_SNAP), P(P_GRID), P(P_COUNTIN), P(P_CLICK), P(P_CLICKLVL), P(P_OVERDUB), P(P_TAKES), P(P_SIMPLIFY), P(P_REDUCE), P(P_QSTR), P(P_STRETCH), P(P_SHIFT)]),
            ("HUMANISE", vec![P(H_ON), P(H_TIMING), P(H_DRIFT), P(H_PUSH), P(H_LAG), P(H_GHOST), P(H_TIRED), P(H_EACH), P(H_SEED)]),
            ("MOTOR", vec![P(P_TORQUE), TorquePreset, P(M_INERTIA), InertiaPreset, P(M_CEIL), P(M_LEAD), P(M_LEADMS), P(M_HOLDK), P(M_LAGDEG)]),
            ("PLATTER FEEL", vec![FeelPreset, P(V_ON), P(V_INERTIA), P(V_START), P(V_BRAKE), P(V_COAST)]),
        ]
    }

    /// The settings sheet: every setting once, a page after a page.
    pub fn sheet(&self) -> Vec<Row> {
        self.groups().into_iter().flat_map(|g| g.1).collect()
    }
    pub fn pages(&self) -> usize {
        self.groups().len()
    }
    /// The first row (an index of `sheet()`) of page `k`.
    pub fn page_start(&self, k: usize) -> usize {
        self.groups().iter().take(k).map(|g| g.1.len()).sum()
    }
    pub fn page(&self) -> usize {
        let mut at = 0;
        for (k, g) in self.groups().iter().enumerate() {
            at += g.1.len();
            if self.focus < at {
                return k;
            }
        }
        self.pages() - 1
    }
    pub fn row(&self) -> Row {
        let s = self.sheet();
        s[self.focus.min(s.len() - 1)]
    }
    pub fn page_rows(&self) -> Vec<Row> {
        self.groups().into_iter().nth(self.page()).map(|g| g.1).unwrap_or_default()
    }
    fn sheet_label(&self, r: Row) -> String {
        match r {
            Row::P(i) if i >= H_ON && i <= H_SEED && i != H_EACH => DEFS[i].label.strip_prefix("Humanise ").unwrap_or(DEFS[i].label).to_string(),
            _ => self.label(r),
        }
    }

    // ------------------------------------------------------------------ the motor

    /// What the motor is asked for this frame, from the transport's beat: the platter is taken along the curve
    /// (a held angle that is itself moving, so there is no staircase), or left free (a slipmat) when nothing plays.
    /// Also measures how far the platter is from the curve and what the curve asks of the motor.
    pub fn drive(&mut self) {
        let snap = self.transport.snap();
        let torque = torque_for(&self.sh.t);
        if snap.running && !self.rec {
            if self.play.is_none() {
                self.prepare_play();
            }
            let b0 = snap.beat;
            self.maintain_play(b0);
            let spb = 60.0 / snap.bpm.max(1.0) as f64;
            // the lead: with it on, the motor is told where the curve will be a little ahead and how fast it is going
            // (a feed-forward), so it is on the curve and not behind it; EXTRA aims it further ahead still
            let lead = self.sh.get(M_LEAD) != 0;
            let extra = if lead { self.sh.get(M_LEADMS) as f64 / 1000.0 } else { 0.0 };
            let c = b0 + (TICK_S / 2.0 + extra) / spb;
            let hs = 0.01;
            let hb = hs / spb;
            let zero = self.sh.zero();
            let p_c = self.pos_abs(c) as f64;
            let slope = (self.pos_abs(c + hb) as f64 - self.pos_abs((c - hb).max(0.0)) as f64) / ((c + hb) - (c - hb).max(0.0)) / spb;
            let rate = slope * TAU;
            self.motor = if lead {
                Motor { hold: Some(zero + p_c * TAU - rate * TICK_S / 2.0), hold_rate: rate as f32, torque, ..Motor::OFF }
            } else {
                // no lead: a held angle for the middle of the tick, standing still (a staircase of thirty steps a second)
                let mid = self.pos_abs(b0 + TICK_S / 2.0 / spb) as f64;
                Motor { hold: Some(zero + mid * TAU), hold_rate: 0.0, torque, ..Motor::OFF }
            };
            // where the platter is against where the curve says it should be, and what the curve asks of the motor
            let ideal = zero + self.pos_abs(b0) as f64 * TAU;
            self.lag.err = self.reading.angle - ideal;
            let (p0, p1, p2) = (self.pos_abs((b0 - hb).max(0.0)) as f64, self.pos_abs(b0) as f64, self.pos_abs(b0 + hb) as f64);
            let accel = (p2 - 2.0 * p1 + p0) / (hs * hs) * TAU;
            self.lag.demand = (model_params(&self.sh.t).inertia * accel.abs() * 1e3) as f32 + crate::platter::COULOMB_MNM as f32;
            let thr = (self.sh.get(M_LAGDEG) as f64).to_radians();
            // the flag is POSITION ERROR and nothing else: the platter is further from the curve than the threshold
            // (the torque the curve asks for is kept in `lag.demand` for the numbers, and does not raise the flag)
            let off = lag_over(self.lag.err, thr);
            if !off {
                self.lag.locked = true;
            }
            self.lag.settle = (self.lag.settle + 1).min(LAG_SETTLE_FRAMES);
            // coming to the curve at the start of play is not falling behind it
            let over = off && (self.lag.locked || self.lag.settle >= LAG_SETTLE_FRAMES);
            if over && !self.reading.touched {
                self.lag.held = LAG_HOLD_FRAMES;
                self.lag.frames_flagged += 1;
            } else {
                self.lag.held = self.lag.held.saturating_sub(1);
            }
            self.lag.flag = self.lag.held > 0;
            if !self.reading.touched {
                self.lag.max_err = self.lag.max_err.max(self.lag.err.abs());
            }
        } else {
            self.motor = Motor { torque: FREE_TORQUE, drag: FREE_DRAG, ..Motor::OFF };
            self.lag.settle = 0;
            self.lag.locked = false;
            self.lag.held = self.lag.held.saturating_sub(1);
            self.lag.flag = self.lag.held > 0;
            if !snap.running {
                self.play = None;
            }
        }
    }

    /// The platter model's numbers (the MOTOR settings) are given to the platter this app steps, and to the
    /// simulator's own platter when it is the one under the app.
    pub fn apply_model(&mut self) {
        let p = model_params(&self.sh.t);
        if self.applied_params != Some(p) {
            self.sim.set_params(p);
            self.applied_params = Some(p);
        }
        if self.device.present() {
            let b = crate::platter::Bench::shared();
            if b.params() != self.sim.params() {
                b.set_params(p);
            }
        }
    }

    fn refresh_ghost(&mut self) {
        let h = self.humanise();
        if !h.active() {
            self.ghost = None;
            self.ghost_for = None;
            return;
        }
        if self.ghost_for != Some((self.gen, h)) {
            self.ghost = Some(humanise::apply(&self.pat, &h, 0, 0.0));
            self.ghost_for = Some((self.gen, h));
        }
    }

    fn handle(&mut self, input: &Input) {
        self.armed = !input.performance_off;
        self.sh.armed.store(self.armed, Relaxed);
        self.apply_model();
        self.read_platter(input);
        self.pads(&if self.armed { input.grid } else { [false; 16] });
        // L1 is the fader (held); the left hand's sensor is a second, analogue one
        self.sh.hold.store(self.armed && (input.shoulders[0] || self.touch_hold), Relaxed);
        let hands = if self.armed { [input.hands[0].clamp(0.0, 1.0), input.hands[1].clamp(0.0, 1.0)] } else { [0.0; 2] };
        for h in 0..2 {
            self.sh.hands[h].set(hands[h]);
        }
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
        } else if self.adjust_open {
            // the adjust screen: up and down choose a number, the first dial moves it by five steps, the second by one,
            // select puts it back; the first knob is still the tempo
            self.adj_nav(input.navigation_steps, input.dial1(), input.dial2());
            if input.nav_select {
                self.adj_reset_focus();
            }
            if input.knob1 != 0 {
                self.adjust(Row::P(P_TEMPO), input.knob1.signum(), false);
                self.say(format!("TEMPO: {}", self.show(P_TEMPO)));
            }
        } else {
            // up and down: the mode; left and right: the library; the first knob: the tempo; select: play
            if input.navigation_steps != 0 {
                let next = (self.mode() as i32 + input.navigation_steps.signum()).rem_euclid(MODES as i32) as usize;
                self.set_mode(next);
            }
            if input.dial2() != 0 {
                self.lib_step(input.dial2().signum());
            }
            if input.knob1 != 0 {
                self.adjust(Row::P(P_TEMPO), input.knob1.signum(), false);
                self.say(format!("TEMPO: {}", self.show(P_TEMPO)));
            }
            if input.nav_select {
                self.toggle_play();
            }
        }
        let snap = self.transport.snap();
        if snap.running && !self.was_running {
            self.epoch_seen = snap.epoch;
        }
        self.was_running = snap.running;
        self.poll_rec();
        self.drive();
        self.adj_hold_tick();
        if let Some((f, n)) = self.adj_confirm {
            self.adj_confirm = if n > 1 { Some((f, n - 1)) } else { None };
        }
        self.refresh_ghost();
        self.sh.touched.store(self.armed && self.reading.touched, Relaxed);
        self.sounds.tidy(&self.sh);
    }

    // ------------------------------------------------------------------ the picture

    pub fn paint(&mut self) -> Vec<u8> {
        let mut c = Canvas::new(W as usize, H as usize);
        c.fill(kit::BG);
        if self.menu {
            let rows: Vec<(String, String, f32)> = self.page_rows().into_iter().map(|r| (self.sheet_label(r), self.value(r), self.frac(r))).collect();
            let rows: Vec<kit::SheetRow> = rows.iter().map(|r| kit::SheetRow { label: &r.0, value: &r.1, frac: r.2 }).collect();
            let page = format!("PAGE {}/{}", self.page() + 1, self.pages());
            let name = self.groups()[self.page()].0;
            kit::sheet(&mut c, &kit::Sheet { sub: "ETCH  \u{b7}", name, accent: accent(), rows: &rows, focus: self.focus - self.page_start(self.page()), page: self.page(), pages: self.pages(), status: &self.status, words: [&page, "PRESETS", "", "CLOSE"] });
            return c.px;
        }
        self.paint_play(&mut c);
        c.px
    }

    /// Everything on the play screen's picture that depends on what is going on, gathered and drawn.
    pub fn paint_play(&self, c: &mut Canvas) {
        let snap = self.transport.snap();
        let running = snap.running;
        let b = snap.beat;
        let cin = self.sh.count_in();
        let tools = self.tools();
        let h = self.humanise();
        let hum: Vec<HumCell> = HUM_SETTINGS
            .iter()
            .enumerate()
            .map(|(k, i)| {
                let v = self.sh.get(*i);
                HumCell { value: if k == 2 { format!("{v:+}%") } else { format!("{v}%") }, frac: self.sh.t.norm(*i), centred: k == 2 }
            })
            .collect();
        let adj_slots = if self.adjust_open && !self.menu { Some(self.adj_slots()) } else { None };
        let mut pending = false;
        let mut shown: &Pattern = &self.pat;
        let mut ghost: Option<&Rendered> = self.ghost.as_ref();
        let (mut playhead, mut actual, mut count_in, mut rec_pass) = (None, None, None, None);
        if running && self.rec {
            if b >= cin {
                let len = self.pat.len() as f64;
                playhead = Some(((b - cin) % len) as f32);
                rec_pass = Some(((b - cin) / len) as u32 + 1);
                let real = ((self.reading.angle - self.sh.zero()) / TAU) as f32;
                actual = Some((real, real));
            } else {
                count_in = Some(b.floor() as u32 + 1);
            }
            ghost = None;
        } else if running {
            if let Some(pl) = &self.play {
                let total = pl.cur.total as f64;
                let phase = (b - (b / total).floor() * total) as f32;
                let k = pl.cur.part_index(phase);
                let part = &pl.cur.parts[k];
                let local = phase - part.start;
                if pl.cur_gen != self.gen {
                    // a change made on the adjust screen is drawn at once, and played from the next loop's start
                    pending = true;
                    ghost = None;
                    playhead = Some(local);
                } else {
                    shown = &part.pat;
                    ghost = if h.active() { Some(&part.r) } else { None };
                    playhead = Some(local);
                    let ideal = part.r.pos(local);
                    let err_turns = (self.lag.err / TAU) as f32;
                    actual = Some((ideal, ideal + err_turns));
                }
            }
        }
        // REC: what the hand has done so far in this pass, a sample every sixth of a beat
        const TRACE_EVERY: usize = RES / 16;
        let mut trace: Vec<(f32, f32)> = Vec::new();
        if running && self.rec && b >= cin {
            let pass = ((b - cin) / self.pat.len() as f64).floor() as i64;
            let bank = (pass & 1) as usize;
            let upto = (self.sh.out.rec_cell.load(Relaxed) as usize).min(MAX_CELLS - 1);
            for cell in (0..=upto).step_by(TRACE_EVERY) {
                if self.sh.rflag[bank][cell].load(Relaxed) & record::FL_SEEN != 0 {
                    trace.push((f32::from_bits(self.sh.rpos[bank][cell].load(Relaxed)), f32::from_bits(self.sh.rfad[bank][cell].load(Relaxed))));
                } else {
                    break;
                }
            }
        }
        let v = View {
            mode: self.mode(),
            pat: shown,
            ghost,
            frame: self.frame_lock.filter(|_| self.down).unwrap_or_else(|| self.frame_of(shown)),
            playhead,
            actual,
            sel_node: self.sel_node.filter(|_| std::ptr::eq(shown, &self.pat)),
            sel_gate: self.sel_gate.filter(|_| std::ptr::eq(shown, &self.pat)),
            range: if self.mode() == M_EDIT as usize { self.sel.filter(|r| r.1 - r.0 >= MIN_GAP) } else { None },
            running,
            rec: self.rec,
            count_in,
            rec_pass,
            status: &self.status,
            tools: &tools,
            hum: &hum,
            hum_on: h.on,
            slot: self.slot,
            filled: std::array::from_fn(|i| self.slots[i].is_some()),
            chain: self.chain,
            chain_on: self.sh.get(P_CHAIN) != 0,
            lib_cat: self.lib_cat,
            lib_scroll: self.lib_scroll,
            lib_sel: self.lib_sel,
            lag: self.lag.flag,
            fader_live: self.sh.out.fader.get(),
            armed: self.armed,
            trace: &trace,
            trace_step: TRACE_EVERY as f32 / RES as f32,
            adj: adj_slots.as_deref(),
            tech_tag: self.tech.as_ref().map(|t| t.edited),
            lag_deg: if running && !self.rec && self.play.is_some() { Some(self.lag.err.to_degrees().abs() as f32) } else { None },
            pending,
            live: self.live_numbers(),
            merge_note: self.merge_note.as_ref().map(|m| m.0.as_slice()),
        };
        ui::paint(c, &v);
    }

    /// The key numbers of the technique the library has chosen, as they are NOW (the waiting ones while a merge is being
    /// decided), when it is the technique that makes the pattern on screen: label and value, three of them.
    pub fn live_numbers(&self) -> Option<Vec<(String, String)>> {
        let t = self.tech.as_ref()?;
        if self.lib_sel != Some(t.entry) {
            return None;
        }
        let e = library::all().get(t.entry)?;
        let vals = self.pending().map(|p| &p.vals).unwrap_or(&t.vals);
        let mut out = Vec::new();
        for i in 0..e.tech.count() {
            let Some((sp, _)) = e.tech.spec(i) else { continue };
            if sp.unit == techniques::Unit::Choice {
                continue;
            }
            let v = vals.get(i).copied().unwrap_or(sp.min);
            out.push((e.tech.label(i), techniques::short(sp, v)));
            if out.len() == 3 {
                break;
            }
        }
        Some(out)
    }

    pub fn lights(&self) -> [crate::led_output::PadColor; 16] {
        use crate::led_output::PadColor;
        std::array::from_fn(|i| {
            if self.slots[i].is_none() {
                PadColor::Off
            } else if i == self.slot {
                PadColor::Yellow
            } else {
                PadColor::Red
            }
        })
    }

    fn let_go(&mut self) {
        for p in 0..16 {
            self.pad_held[p] = 0;
        }
        self.grab = Grab::None;
        self.down = false;
        self.touch_hold = false;
        self.prev_grid = [false; 16];
        self.frame_lock = None;
        self.sh.lift_all();
    }

    fn extras(&self) -> Vec<Param> {
        let mut v = vec![Param { label: "Sound".into(), value: self.sounds.current.name.clone(), norm: None }, Param { label: "Etch pattern".into(), value: self.pat.to_text(), norm: None }, Param { label: "Etch slot".into(), value: format!("{}", self.slot + 1), norm: None }];
        for (i, s) in self.slots.iter().enumerate() {
            v.push(Param { label: format!("Etch slot {}", i + 1), value: s.as_ref().map_or(String::new(), |p| p.to_text()), norm: None });
        }
        if let Some(t) = &self.tech {
            v.push(Param { label: "Etch technique".into(), value: library::state_to_text(t), norm: None });
        }
        for (i, t) in self.slot_tech.iter().enumerate() {
            if let Some(t) = t {
                v.push(Param { label: format!("Etch slot {} technique", i + 1), value: library::state_to_text(t), norm: None });
            }
        }
        let chain: Vec<String> = self.chain.iter().map(|s| if *s == NO_SLOT { "-".to_string() } else { format!("{}", *s + 1) }).collect();
        v.push(Param { label: "Etch chain".into(), value: chain.join(" "), norm: None });
        v
    }
}

impl App for EtchApp {
    fn instance_params(&self) -> Vec<Param> {
        let mut v = self.sh.t.params(&[], |i| self.show(i));
        v.extend(self.extras());
        v
    }
    fn restore_params(&mut self, saved: &[Param]) {
        self.sh.t.restore(saved);
        self.apply_sync();
        let find = |what: &str| saved.iter().find(|s| s.norm.is_none() && s.label == what).map(|s| s.value.clone());
        if let Some(name) = find("Sound") {
            if !self.sounds.pick_by_name(&name, &self.sh) {
                self.say(format!("SOUND {name} IS NOT HERE: KEPT {}", self.sounds.current.name));
            }
        }
        if let Some(p) = find("Etch pattern").and_then(|t| Pattern::from_text(&t)) {
            self.pat = p;
            // an older patch has no technique: its pattern is a plain one
            self.tech = find("Etch technique").and_then(|t| library::state_from_text(&t));
            self.check_tech();
        }
        for i in 0..SLOTS {
            self.slots[i] = find(&format!("Etch slot {}", i + 1)).and_then(|t| Pattern::from_text(&t));
            self.slot_tech[i] = find(&format!("Etch slot {} technique", i + 1)).and_then(|t| library::state_from_text(&t));
        }
        if let Some(s) = find("Etch slot").and_then(|t| t.trim().parse::<usize>().ok()) {
            self.slot = s.clamp(1, SLOTS) - 1;
        }
        if let Some(t) = find("Etch chain") {
            let mut chain = [NO_SLOT; CHAIN];
            for (k, w) in t.split_whitespace().take(CHAIN).enumerate() {
                if let Ok(n) = w.parse::<usize>() {
                    if (1..=SLOTS).contains(&n) {
                        chain[k] = (n - 1) as u8;
                    }
                }
            }
            self.chain = chain;
        }
        self.hist.clear();
        self.adjust_open = false;
        self.adj_hold = None;
        self.sel_node = None;
        self.sel_gate = None;
        self.sel = None;
        self.lib_loaded = None;
        self.play = None;
        self.gen += 1;
        self.focus = 0;
    }
    fn take_preset_request(&mut self) -> bool {
        std::mem::take(&mut self.preset_request)
    }
    fn play_surface(&self) -> bool {
        true
    }
    fn owns_shoulders(&self) -> bool {
        true
    }
    fn platter(&self) -> Option<Motor> {
        Some(self.motor)
    }
    fn on_exit(&mut self) {
        self.let_go();
        self.menu = false;
        self.adj_hold = None;
        // Scribble and the rest get the platter model they always had, unless Etch goes on playing behind them
        if !self.transport.running() && self.device.present() {
            crate::platter::Bench::shared().set_params(crate::platter::ModelParams::default());
        }
    }
    fn on_performance_blur(&mut self) {
        self.let_go();
    }
    fn needs_background_audio(&self) -> bool {
        self.transport.running()
    }
    fn running(&self) -> Option<bool> {
        Some(self.transport.running())
    }
    fn transport_action(&self) -> Option<&'static str> {
        Some(if self.transport.running() { "STOP" } else { "PLAY" })
    }
    fn toggle_running(&mut self) {
        self.toggle_play();
    }
    fn silence(&mut self) {
        self.stop_all();
        self.let_go();
        self.sh.panic.fetch_add(1, Relaxed);
    }
    fn hint(&self) -> String {
        if self.menu {
            "\u{2191}\u{2193} ROW \u{B7} \u{25C0}\u{25B6} VALUE \u{B7} SELECT RESETS \u{B7} R1 CLOSES".into()
        } else if self.adjust_open {
            "\u{2191}\u{2193} NUMBER \u{B7} DIAL 1 BIG STEP \u{B7} DIAL 2 FINE STEP \u{B7} SELECT RESETS \u{B7} ADJUST CLOSES".into()
        } else {
            "PADS ARE SLOTS: TAP RECALLS, HOLD SAVES \u{B7} L1 FADER \u{B7} \u{2191}\u{2193} MODE \u{B7} \u{25C0}\u{25B6} LIBRARY \u{B7} SELECT PLAY \u{B7} R1 MENU".into()
        }
    }
    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        self.pointer(x, y);
    }
    fn slint_extra(&mut self) -> SlintExtra {
        let px = self.paint();
        SlintExtra::Screen(ScreenExtra { frame_rgba: px, width: W as u32, height: H as u32 })
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        self.list().into_iter().map(|r| (self.label(r), self.value(r), false)).collect()
    }
    fn slint_row_shapes(&self) -> Vec<RowShape> {
        self.list()
            .iter()
            .map(|r| match r {
                Row::P(i) => {
                    let d = &DEFS[*i];
                    if d.max - d.min < 2 || is_choice(*i) {
                        self.sh.t.choice(*i)
                    } else {
                        self.sh.t.slider(*i)
                    }
                }
                Row::Sound | Row::TorquePreset | Row::InertiaPreset | Row::FeelPreset => RowShape::Plain,
            })
            .collect()
    }
    fn slint_selected(&self) -> usize {
        let r = self.row();
        self.list().iter().position(|x| *x == r).unwrap_or(0)
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        if let Some(r) = self.list().get(index).copied() {
            if let Some(g) = self.sheet().iter().position(|x| *x == r) {
                self.focus = g;
            }
            self.adjust(r, delta, delta.abs() > 1);
        }
    }
    fn reset_row(&mut self, row: usize) -> bool {
        match self.list().get(row).copied() {
            Some(r) => {
                self.reset(r);
                true
            }
            None => false,
        }
    }
    fn grid_led_overlay(&self) -> [crate::led_output::PadColor; 16] {
        self.lights()
    }
    fn tick(&mut self, input: &Input) {
        self.frames = self.frames.wrapping_add(1);
        self.ticked = true;
        if !self.status.is_empty() {
            self.status_age += 1;
            if self.status_age > STATUS_FRAMES {
                self.status.clear();
            }
        }
        if let Some((_, age)) = self.merge_note.as_mut() {
            *age += 1;
            if *age > MERGE_NOTE_FRAMES {
                self.merge_note = None;
            }
        }
        self.apply_sync();
        self.handle(input);
    }
    /// Left playing in the background with no device platter under it, the stand-in keeps turning as it was asked, and
    /// the curve goes on being played.
    fn background_tick(&mut self) {
        if !std::mem::take(&mut self.ticked) && self.transport.running() {
            self.apply_model();
            if !self.device.present() {
                self.sim.set_motor(self.motor);
                self.sim.advance(TICK_S);
                self.reading = self.sim.reading();
                self.own.publish(self.reading);
            } else {
                self.reading = self.device.reading();
            }
            self.poll_rec();
            self.drive();
        }
    }
    fn draw(&mut self, fb: &mut FrameBuffer) {
        use embedded_graphics::mono_font::MonoTextStyle;
        use embedded_graphics::pixelcolor::Rgb565;
        use embedded_graphics::prelude::*;
        use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
        use embedded_graphics::text::Text;
        Rectangle::new(Point::new(0, 0), Size::new(WIDTH as u32, HEIGHT as u32)).into_styled(PrimitiveStyle::with_fill(Rgb565::new(0, 0, 0))).draw(fb).ok();
        let ink = Rgb565::new(25, 5, 0);
        Text::new(NAME, Point::new(16, 30), MonoTextStyle::new(&crate::spleen_fonts::SPLEEN_16X32, ink)).draw(fb).ok();
        let line = format!("{}  {} BAR  {}", MODE_NAMES[self.mode()], self.pat.bars, if self.transport.running() { "PLAYING" } else { "STOPPED" });
        Text::new(&line, Point::new(16, 60), MonoTextStyle::new(&crate::spleen_fonts::SPLEEN_6X12, ink)).draw(fb).ok();
    }
    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        self.wiring.take().map(|w| Box::new(EtchProcessor::new(w)) as Box<dyn AudioProcessor>)
    }
}

pub struct EtchProcessor {
    w: Wiring,
    eng: Box<Engine>,
    l: Box<[f32]>,
    r: Box<[f32]>,
}

impl EtchProcessor {
    pub fn new(w: Wiring) -> EtchProcessor {
        EtchProcessor { w, eng: Engine::new(48_000.0), l: vec![0.0; engine::CHUNK].into_boxed_slice(), r: vec![0.0; engine::CHUNK].into_boxed_slice() }
    }
}

impl AudioProcessor for EtchProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        let ch = channels.max(1);
        let frames = buffer.len() / ch;
        if frames == 0 || !sample_rate.is_finite() || sample_rate < 1000.0 {
            return;
        }
        self.eng.set_rate(sample_rate);
        let snap = self.w.transport.snap();
        let master = (self.w.mix_level.get() + self.w.ext_mix_level.get()).clamp(0.0, 2.0);
        let dev = self.w.device.reading();
        self.eng.begin(&self.w.sh, if dev.present { dev } else { self.w.own.reading() });
        let mut done = 0;
        while done < frames {
            let n = (frames - done).min(engine::CHUNK);
            let sub = crate::clock::Snap { beat: snap.beat_at(done, sample_rate), ..snap };
            self.eng.run(&self.w.sh, &sub, &mut self.l[..n], &mut self.r[..n]);
            for i in 0..n {
                let at = (done + i) * ch;
                if ch == 1 {
                    buffer[at] += (self.l[i] + self.r[i]) * 0.5 * master;
                } else {
                    buffer[at] += self.l[i] * master;
                    buffer[at + 1] += self.r[i] * master;
                }
                self.l[i] = (self.l[i] + self.r[i]) * 0.5;
            }
            if let Ok(mut b) = self.w.bus_mix.try_lock() {
                if done == 0 {
                    b.clear();
                }
                b.extend_from_slice(&self.l[..n]);
            }
            done += n;
        }
        self.w.transport.end_block(frames, sample_rate);
    }
}
