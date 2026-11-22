//! The frame: what the app does thirty times a second (the dials and pads, the clock, the motor), the settings sheet,
//! the picture, and the `App` and audio-processor glue.

use super::*;

impl EtchApp {
    // ------------------------------------------------------------------ the settings

    pub fn label(&self, r: Row) -> String {
        match r {
            Row::Sound => "Sound".to_string(),
            Row::P(i) => DEFS[i].label.to_string(),
        }
    }

    pub fn show(&self, i: usize) -> String {
        let v = self.sh.get(i);
        let pick = |names: &[&str]| names[(v.max(0) as usize).min(names.len() - 1)].to_string();
        let onoff = || if v != 0 { "ON" } else { "OFF" }.to_string();
        match i {
            P_MODE => pick(&MODE_NAMES),
            P_LEVEL | P_CUE | H_TIMING | H_DRIFT | H_LAG | H_GHOST | H_TIRED => format!("{v}%"),
            P_TEMPO => format!("{v} BPM"),
            P_SYNC => TRANSPORT_ITEMS[(v.max(0) as usize).min(1)].to_string(),
            P_TORQUE => format!("{:.1} mN m", torque_of(v)),
            P_SNAP => pick(&SNAPS),
            P_CURVE => pick(&CURVES),
            P_FHOLD => pick(&FHOLDS),
            P_TAKES => pick(&TAKES),
            P_SIMPLIFY => pick(&SIMPLIFY),
            P_CLICK | P_OVERDUB | P_CHAIN | H_ON => onoff(),
            H_EACH => if v != 0 { "A NEW TAKE" } else { "THE SAME TAKE" }.to_string(),
            H_PUSH => format!("{v:+}%"),
            _ => format!("{v}"),
        }
    }

    pub fn value(&self, r: Row) -> String {
        match r {
            Row::Sound => self.sounds.current.name.clone(),
            Row::P(i) => self.show(i),
        }
    }

    pub fn frac(&self, r: Row) -> f32 {
        match r {
            Row::Sound => self.sounds.index as f32 / (self.sounds.count().max(2) - 1) as f32,
            Row::P(i) => self.sh.t.norm(i),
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
            Row::P(i) => {
                let n = if coarse && matches!(i, P_TEMPO | H_TIMING | H_DRIFT | H_PUSH | H_LAG | H_GHOST | H_TIRED | P_LEVEL | P_CUE) { 5 } else { d.abs().min(8) };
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
        }
    }

    pub fn list(&self) -> Vec<Row> {
        let mut v = vec![Row::Sound];
        v.extend((0..NP).map(Row::P));
        v
    }

    /// The settings sheet: the mode, the sound, then every setting.
    pub fn sheet(&self) -> Vec<Row> {
        let mut v = vec![Row::P(P_MODE), Row::Sound];
        v.extend((1..NP).map(Row::P));
        v
    }
    pub fn pages(&self) -> usize {
        self.sheet().len().div_ceil(kit::ROWS_PER_PAGE).max(1)
    }
    pub fn page(&self) -> usize {
        (self.focus / kit::ROWS_PER_PAGE).min(self.pages() - 1)
    }
    pub fn row(&self) -> Row {
        let s = self.sheet();
        s[self.focus.min(s.len() - 1)]
    }
    fn page_rows(&self) -> Vec<Row> {
        let all = self.sheet();
        let a = self.page() * kit::ROWS_PER_PAGE;
        all[a..(a + kit::ROWS_PER_PAGE).min(all.len())].to_vec()
    }
    fn sheet_label(&self, r: Row) -> String {
        match r {
            Row::P(i) if i >= H_ON && i != H_EACH => DEFS[i].label.strip_prefix("Humanise ").unwrap_or(DEFS[i].label).to_string(),
            _ => self.label(r),
        }
    }

    // ------------------------------------------------------------------ the motor

    /// What the motor is asked for this frame, from the transport's beat: the platter is taken along the curve
    /// (a held angle that is itself moving, so there is no staircase), or left free (a slipmat) when nothing plays.
    /// Also measures how far the platter is from the curve and what the curve asks of the motor.
    pub fn drive(&mut self) {
        let snap = self.transport.snap();
        let torque = torque_of(self.sh.get(P_TORQUE));
        if snap.running && !self.rec {
            if self.play.is_none() {
                self.prepare_play();
            }
            let b0 = snap.beat;
            self.maintain_play(b0);
            let spb = 60.0 / snap.bpm.max(1.0) as f64;
            let c = b0 + TICK_S / 2.0 / spb;
            let hs = 0.01;
            let hb = hs / spb;
            let zero = self.sh.zero();
            let p_c = self.pos_abs(c) as f64;
            let slope = (self.pos_abs(c + hb) as f64 - self.pos_abs((c - hb).max(0.0)) as f64) / ((c + hb) - (c - hb).max(0.0)) / spb;
            let rate = slope * TAU;
            self.motor = Motor { hold: Some(zero + p_c * TAU - rate * TICK_S / 2.0), hold_rate: rate as f32, torque, ..Motor::OFF };
            // where the platter is against where the curve says it should be, and what the curve asks of the motor
            let ideal = zero + self.pos_abs(b0) as f64 * TAU;
            self.lag.err = self.reading.angle - ideal;
            let (p0, p1, p2) = (self.pos_abs((b0 - hb).max(0.0)) as f64, self.pos_abs(b0) as f64, self.pos_abs(b0 + hb) as f64);
            let accel = (p2 - 2.0 * p1 + p0) / (hs * hs) * TAU;
            self.lag.demand = (crate::platter::INERTIA * accel.abs() * 1e3) as f32 + crate::platter::COULOMB_MNM as f32;
            let over = self.lag.err.abs() > LAG_FLAG_RAD || self.lag.demand > torque;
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
            self.lag.held = self.lag.held.saturating_sub(1);
            self.lag.flag = self.lag.held > 0;
            if !snap.running {
                self.play = None;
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
                self.focus = (self.focus as i32 - input.navigation_steps.signum()).rem_euclid(n as i32) as usize;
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
            // up and down: the mode; left and right: the library; the first knob: the tempo; select: play
            if input.navigation_steps != 0 {
                let next = (self.mode() as i32 - input.navigation_steps.signum()).rem_euclid(MODES as i32) as usize;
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
            kit::sheet(&mut c, &kit::Sheet { sub: "ETCH  \u{b7}", name: MODE_NAMES[self.mode()], accent: ACCENT, rows: &rows, focus: self.focus - self.page() * kit::ROWS_PER_PAGE, page: self.page(), pages: self.pages(), status: &self.status, words: [&page, "PRESETS", "", "CLOSE"] });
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
        let mut shown: &Pattern = &self.pat;
        let mut ghost: Option<&Rendered> = self.ghost.as_ref();
        let (mut playhead, mut actual, mut count_in, mut rec_pass) = (None, None, None, None);
        if running && self.rec {
            if b >= shared::COUNT_IN {
                let len = self.pat.len() as f64;
                playhead = Some(((b - shared::COUNT_IN) % len) as f32);
                rec_pass = Some(((b - shared::COUNT_IN) / len) as u32 + 1);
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
                shown = &part.pat;
                ghost = if h.active() { Some(&part.r) } else { None };
                playhead = Some(local);
                let ideal = part.r.pos(local);
                let err_turns = (self.lag.err / TAU) as f32;
                actual = Some((ideal, ideal + err_turns));
            }
        }
        // REC: what the hand has done so far in this pass, a sample every sixth of a beat
        const TRACE_EVERY: usize = RES / 16;
        let mut trace: Vec<(f32, f32)> = Vec::new();
        if running && self.rec && b >= shared::COUNT_IN {
            let pass = ((b - shared::COUNT_IN) / self.pat.len() as f64).floor() as i64;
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
            frame: self.frame_lock.filter(|_| self.down).unwrap_or_else(|| Frame::of(shown)),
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
        };
        ui::paint(c, &v);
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
        }
        for i in 0..SLOTS {
            self.slots[i] = find(&format!("Etch slot {}", i + 1)).and_then(|t| Pattern::from_text(&t));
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
                Row::Sound => RowShape::Plain,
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
        self.apply_sync();
        self.handle(input);
    }
    /// Left playing in the background with no device platter under it, the stand-in keeps turning as it was asked, and
    /// the curve goes on being played.
    fn background_tick(&mut self) {
        if !std::mem::take(&mut self.ticked) && self.transport.running() {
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
