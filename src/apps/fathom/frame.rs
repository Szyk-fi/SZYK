//! The frame: the settings (their words, pages and steps), the `App` glue and the audio processor.

use super::*;
use crate::apps::fathom::engine::{Engine, CHUNK};
use crate::app::music_scales;

/// The words of the settings.
pub fn setting_name(i: usize) -> &'static str {
    DEFS[i].label
}

impl FathomApp {
    // ------------------------------------------------------------------ the settings

    pub fn show(&self, i: usize) -> String {
        let v = self.sh.get(i);
        let pick = |names: &[&str]| names[(v.max(0) as usize).min(names.len() - 1)].to_string();
        let onoff = || if v != 0 { "ON" } else { "OFF" }.to_string();
        let f2 = || format!("{:.2}", v as f32 / 100.0);
        if i < G_COUNT {
            return match i {
                G_SCENE => self.slots[v as usize % SLOTS].name.clone(),
                G_LEN => format!("{v}:00"),
                G_END => pick(&END_NAMES),
                G_RUNS => if v != 0 { "THE LANES RUN" } else { "FIXED BY WEATHER" }.to_string(),
                G_VOICES => format!("{v}"),
                G_KEY => music_scales::ROOT_NAMES[v as usize % 12].to_string(),
                G_MODE => music_scales::SCALE_TYPES[v as usize % 16].0.to_uppercase(),
                G_HARM | G_DRIFT | G_LEVEL | G_ECROSS | G_LHAND | G_RHAND | G_LAMT | G_WSIZE | G_WDECAY | G_WTONE | G_WBED | G_WWOB | G_WDENS => format!("{v}%"),
                G_WEATHER | G_SIZE | G_DAMP | G_SHIMMER | G_RMIX | G_E1F | G_E2F | G_E3F | G_EMIX => f2(),
                G_LDRIFT => format!("{:.2}%", v as f32 / 100.0),
                G_SEED => if v == 0 { "FRESH EACH RUN".to_string() } else { format!("LOCKED {v}") },
                G_SPEED => format!("x{:.2}", v as f32 / 100.0),
                G_PLATTER => pick(&PLATTER_NAMES),
                G_PITCH => pick(&PITCH_NAMES),
                G_SCRUB => format!("{v} S A TURN"),
                G_DECAY | G_SWELL | G_LLAG => format!("{v} S"),
                G_PRE | G_SLEW => format!("{v} MS"),
                G_FREEZE => if v != 0 { "HOLD" } else { "OFF" }.to_string(),
                G_TAIL => pick(&TAIL_NAMES),
                G_E1T | G_E2T | G_E3T => format!("{:.1} S", v as f32 / 1000.0),
                G_RETURN => format!("{:.1} S", v as f32 * 0.5),
                G_TAKE => pick(&TAKE_NAMES),
                G_GRID => pick(&["1/16 S", "1 MS"]),
                _ => format!("{v}"),
            };
        }
        let k = (i - G_COUNT) % V_COUNT;
        match k {
            V_ON => onoff(),
            V_SOURCE => pick(&SOURCE_NAMES),
            V_LEN => secs_text(v),
            V_PHRASE => format!("{:.1} S", v as f32 * 0.5),
            V_OFFSET | V_LEVEL | V_AGE | V_REST => format!("{v}%"),
            V_PAN => match v {
                0 => "CENTRE".to_string(),
                v if v < 0 => format!("L {}", -v),
                v => format!("R {v}"),
            },
            V_OCT => format!("{v:+}"),
            V_PASS => pick(&PASS_NAMES),
            V_SHIFT => format!("{v} STEPS"),
            V_SAMPLE => self.sample_name(v as usize),
            k if (V_DEG..V_DEG + NCELL).contains(&k) => format!("DEGREE {}", v + 1),
            _ => format!("{v}%"),
        }
    }

    /// The name of sample `k` on the card (or AIR where the card has none).
    pub fn sample_name(&self, k: usize) -> String {
        match self.sh.sample_names.lock() {
            Ok(g) => g.get(k).map_or_else(|| "AIR".to_string(), |s| s.to_uppercase()),
            Err(_) => "AIR".to_string(),
        }
    }

    pub fn frac(&self, i: usize) -> f32 {
        self.sh.t.norm(i)
    }

    /// Steps setting `i` by `d` (a coarse step moves a bigger amount where there is one).
    pub fn adjust(&mut self, i: usize, d: i32, coarse: bool) {
        if d == 0 || i >= NP {
            return;
        }
        let k = if i >= G_COUNT { (i - G_COUNT) % V_COUNT } else { usize::MAX };
        if k == V_LEN {
            // a length moves by the grid: 1/16 s, or 1 ms in fine mode (a coarse step is eight of them)
            let grid = if self.sh.get(G_GRID) == 0 { GRID_UNITS } else { 2 };
            let cur = self.sh.get(i);
            let q = (cur as f32 / grid as f32).round() as i32;
            let n = d.signum() * if coarse { 8 } else { 1 };
            let to = ((q + n) * grid).clamp(MIN_LEN, MAX_LEN);
            self.sh.t.set(i, to);
            return;
        }
        let big = match i {
            G_LEN => 5,
            G_SIZE | G_DECAY | G_PRE | G_LEVEL | G_WEATHER | G_HARM | G_DRIFT => 5,
            G_E1T | G_E2T | G_E3T => 5,
            G_SPEED => 5,
            _ if k == V_PAN || k == V_LEVEL || k == V_OFFSET || k == V_AGE || k == V_REST => 5,
            _ => 1,
        };
        let n = if coarse && big > 1 { big } else { d.abs().min(8) };
        for _ in 0..n {
            self.sh.t.nudge(i, d);
        }
        if i == G_VOICES {
            // a voice that is brought in plays
            let nv = self.nv();
            for v in 0..nv {
                if self.sh.vget(v, V_ON) == 0 && v + 1 == nv {
                    self.sh.t.set(vp(v, V_ON), 1);
                }
            }
        }
        self.after_change(i);
    }

    /// What has to follow a setting that moved.
    pub fn after_change(&mut self, i: usize) {
        match i {
            G_SCENE => self.load_slot(self.sh.get(G_SCENE) as usize),
            G_LEN | G_RUNS | G_END => {}
            _ => {}
        }
        self.sync_dirty(false);
    }

    pub fn reset(&mut self, i: usize) {
        if i < NP {
            self.sh.t.reset(i);
            self.after_change(i);
        }
    }

    /// The settings sheet's pages: every setting once; each group belongs together, a page at most twelve rows.
    pub fn groups(&self) -> Vec<(String, Vec<usize>)> {
        let mut g: Vec<(String, Vec<usize>)> = Vec::new();
        let mut add = |name: &str, rows: Vec<usize>| {
            let pages = rows.len().div_ceil(12).max(1);
            for (p, ch) in rows.chunks(12).enumerate() {
                g.push((if pages > 1 { format!("{name} {}/{pages}", p + 1) } else { name.to_string() }, ch.to_vec()));
            }
        };
        add("SCENE", vec![G_SCENE, G_LEN, G_END, G_RUNS, G_VOICES, G_KEY, G_MODE, G_HARM, G_WEATHER, G_LEVEL, G_TAKE, G_GRID]);
        add("DRIFT AND PLATTER", vec![G_DRIFT, G_LDRIFT, G_SEED, G_SPEED, G_PLATTER, G_PITCH, G_SCRUB]);
        add("SPACE", vec![G_SIZE, G_DECAY, G_PRE, G_DAMP, G_SWELL, G_SHIMMER, G_FREEZE, G_RMIX, G_TAIL]);
        add("ECHOES", vec![G_E1T, G_E1F, G_E2T, G_E2F, G_E3T, G_E3F, G_EMIX, G_ECROSS]);
        add("HANDS AND LIGHT", vec![G_LHAND, G_RHAND, G_SLEW, G_RETURN, G_LLAG, G_LAMT]);
        add("WEATHER CURVES", vec![G_WSIZE, G_WDECAY, G_WTONE, G_WBED, G_WWOB, G_WDENS]);
        for v in 0..NV {
            add(&format!("VOICE {}", v + 1), (0..V_DEG).map(|k| vp(v, k)).collect());
            add(&format!("VOICE {} SCORE", v + 1), (V_DEG..V_COUNT).map(|k| vp(v, k)).collect());
        }
        g
    }

    pub fn sheet(&self) -> Vec<usize> {
        self.groups().into_iter().flat_map(|g| g.1).collect()
    }
    pub fn pages(&self) -> usize {
        self.groups().len()
    }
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
    pub fn row(&self) -> usize {
        let s = self.sheet();
        s[self.focus.min(s.len() - 1)]
    }

    // ------------------------------------------------------------------ the picture

    pub fn paint(&mut self) -> Vec<u8> {
        let mut c = Canvas::new(W as usize, H as usize);
        c.fill(kit::BG);
        if self.menu {
            let page = self.page();
            let groups = self.groups();
            let rows: Vec<(String, String, f32)> = groups[page].1.iter().map(|i| (setting_name(*i).to_string(), self.show(*i), self.frac(*i))).collect();
            let rows: Vec<kit::SheetRow> = rows.iter().map(|r| kit::SheetRow { label: &r.0, value: &r.1, frac: r.2 }).collect();
            let word = format!("PAGE {}/{}", page + 1, groups.len());
            kit::sheet(&mut c, &kit::Sheet { sub: "FATHOM  \u{b7}", name: &groups[page].0, accent: accent(), rows: &rows, focus: self.focus - self.page_start(page), page, pages: groups.len(), status: &self.status, words: [&word, "PRESETS", "", "CLOSE"] });
            return c.px;
        }
        self.paint_screen(&mut c);
        c.px
    }

    pub fn lights(&self) -> [crate::led_output::PadColor; 16] {
        use crate::led_output::PadColor;
        std::array::from_fn(|i| match self.screen {
            S_SCENE => {
                if i == self.sh.get(G_SCENE) as usize {
                    PadColor::Yellow
                } else {
                    PadColor::Red
                }
            }
            _ => match i {
                0..=7 => {
                    if self.sh.vget(self.sel_voice, V_PROB + i) > 0 {
                        PadColor::Red
                    } else {
                        PadColor::Off
                    }
                }
                8..=13 => {
                    if i - 8 < self.nv() && !self.sh.mute[i - 8].load(Relaxed) {
                        PadColor::Red
                    } else {
                        PadColor::Off
                    }
                }
                14 => PadColor::Red,
                _ => {
                    if self.latched.is_some() {
                        PadColor::Yellow
                    } else {
                        PadColor::Red
                    }
                }
            },
        })
    }

    fn extras(&self) -> Vec<Param> {
        let mut v = vec![Param { label: "Fathom scene".into(), value: self.scene.to_text(), norm: None }];
        for (i, s) in self.slots.iter().enumerate() {
            v.push(Param { label: format!("Fathom slot {}", i + 1), value: s.to_text(), norm: None });
        }
        v
    }

    /// Stops what is sounding and lets the controls go (the platter's hold, the hands, the pads).
    pub fn let_go(&mut self) {
        self.down = false;
        self.grab = Grab::None;
        self.prev_grid = [false; 16];
        self.pad_held = [0; 16];
        self.hold_latch = false;
        self.sh.hold.store(false, Relaxed);
        self.hand_raw = [0.0; 2];
        for h in 0..2 {
            self.sh.hands[h].set(0.0);
        }
    }

    #[cfg(test)]
    pub fn assist(&mut self) {
        if self.wiring.is_none() {
            return;
        }
        if self.scratch.is_empty() {
            self.scratch = vec![0.0; MAX_PHRASE];
        }
        let Self { sh, tape, scratch, .. } = self;
        service::pump(sh, tape, scratch, None);
    }
}

impl App for FathomApp {
    fn instance_params(&self) -> Vec<Param> {
        let mut v = self.sh.t.params(&[], |i| self.show(i));
        v.extend(self.extras());
        v
    }
    fn restore_params(&mut self, saved: &[Param]) {
        self.sh.t.restore(saved);
        let find = |what: &str| saved.iter().find(|s| s.norm.is_none() && s.label == what).map(|s| s.value.clone());
        for i in 0..SLOTS {
            if let Some(s) = find(&format!("Fathom slot {}", i + 1)).and_then(|t| Scene::from_text(&t)) {
                self.slots[i] = s;
            }
        }
        let slot = self.sh.get(G_SCENE) as usize % SLOTS;
        self.scene = self.slots[slot].clone();
        if let Some(s) = find("Fathom scene").and_then(|t| Scene::from_text(&t)) {
            self.scene = s;
        }
        self.sel_node = None;
        self.sel_ev = None;
        self.put_scene();
        self.sync_dirty(true);
        self.menu = false;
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
        match &self.slide {
            Some(s) => Some(s.motor),
            None => Some(self.motor),
        }
    }
    fn wants_fullscreen(&self) -> bool {
        self.slide.is_some()
    }
    fn wide(&self) -> Option<&'static crate::ui_kit::pan::WideSpec> {
        self.slide.as_ref().map(|s| s.spec.wide)
    }
    fn wide_modal(&self) -> bool {
        self.slide.is_some()
    }
    fn paint_window(&mut self, _view_x: i32, _w: i32, _h: i32) -> Vec<u8> {
        let live = self.slide_live();
        match self.slide.take() {
            Some(s) => {
                let out = self.slide_with(|h| s.paint(&*h, live));
                self.slide = Some(s);
                out
            }
            None => Vec::new(),
        }
    }
    fn slint_pointer_wide(&mut self, x: f32, y: f32, _view_x: f32) -> bool {
        match self.slide.take() {
            Some(mut s) => {
                let r = self.slide_with(|h| s.pointer(h, x, y));
                self.slide = Some(s);
                r
            }
            None => false,
        }
    }
    fn instrument_settings(&self) -> Vec<crate::app::Setting> {
        if self.slide.is_some() {
            return self.slide_settings();
        }
        self.slint_rows().into_iter().filter(|(_, _, group)| !group).map(|(label, value, _)| crate::app::Setting { label, value }).collect()
    }
    fn on_exit(&mut self) {
        self.let_go();
        self.menu = false;
    }
    fn on_performance_blur(&mut self) {
        self.let_go();
    }
    fn needs_background_audio(&self) -> bool {
        self.playing() || self.taking()
    }
    fn running(&self) -> Option<bool> {
        Some(self.playing())
    }
    fn transport_action(&self) -> Option<&'static str> {
        Some(if self.playing() { "STOP" } else { "PLAY" })
    }
    fn toggle_running(&mut self) {
        self.toggle_play();
    }
    fn silence(&mut self) {
        self.sh.playing.store(false, Relaxed);
        self.let_go();
        if self.taking() {
            record::stop(&self.sh.rec);
        }
        self.sh.panic.fetch_add(1, Relaxed);
    }
    fn hint(&self) -> String {
        if self.slide.is_some() {
            return format!("{} - START PLAYS - PADS 1-8 SCORE, 9-14 VOICES, 15 HIT", crate::ui_kit::slide_kit::HINT);
        }
        if self.menu {
            "\u{2191}\u{2193} ROW \u{B7} \u{25C0}\u{25B6} VALUE \u{B7} SELECT RESETS \u{B7} R1 CLOSES".into()
        } else {
            match self.screen {
                S_LOOPS => "\u{2191}\u{2193} VOICE \u{B7} DIAL 1 PRESS NEXT SETTING \u{B7} DIAL 1 VALUE \u{B7} DIAL 2 WEATHER \u{B7} PADS 1-8 SCORE, 9-14 VOICES, 15 HIT, 16 LATCH".into(),
                S_SCENE => "\u{2191}\u{2193} ROW \u{B7} DIAL 1 VALUE \u{B7} DIAL 1 PRESS NEXT NODE \u{B7} DIAL 2 WEATHER \u{B7} PADS ARE SCENES: TAP RECALLS, HOLD SAVES".into(),
                S_SPACE => "\u{2191}\u{2193} TILE \u{B7} DIAL 1 VALUE \u{B7} DIAL 2 WEATHER \u{B7} SELECT PLAYS \u{B7} R1 MENU".into(),
                _ => "DIAL 1 SPEED \u{B7} DIAL 2 WEATHER \u{B7} \u{2191}\u{2193} MODE \u{B7} DIAL 1 PRESS PITCH \u{B7} SELECT PLAYS".into(),
            }
        }
    }
    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        self.pointer(x, y);
    }
    fn slint_extra(&mut self) -> SlintExtra {
        if self.slide.is_some() {
            return match crate::ui_kit::pan::rest_picture(self, 0) {
                Some(e) => SlintExtra::Screen(e),
                None => SlintExtra::None,
            };
        }
        let px = self.paint();
        SlintExtra::Screen(ScreenExtra { frame_rgba: px, width: W as u32, height: H as u32 })
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        (0..NP).map(|i| (setting_name(i).to_string(), self.show(i), false)).collect()
    }
    fn slint_row_shapes(&self) -> Vec<RowShape> {
        (0..NP).map(|i| if is_choice(i) { self.sh.t.choice(i) } else { self.sh.t.slider(i) }).collect()
    }
    fn slint_selected(&self) -> usize {
        self.row()
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        if self.slide.is_some() {
            crate::app::play_kit::PlayHost::kit_edit(self, index, delta);
            return;
        }
        if index < NP {
            if let Some(f) = self.sheet().iter().position(|x| *x == index) {
                self.focus = f;
            }
            self.adjust(index, delta, delta.abs() > 1);
        }
    }
    fn reset_row(&mut self, row: usize) -> bool {
        if row < NP {
            self.reset(row);
            true
        } else {
            false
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
        if self.slide.is_some() {
            self.tick_slide(input);
        } else {
            self.handle(input);
        }
        #[cfg(test)]
        self.assist();
    }
    fn background_tick(&mut self) {
        if !std::mem::take(&mut self.ticked) && (self.playing() || self.taking()) {
            self.background();
        }
    }
    fn draw(&mut self, fb: &mut crate::display::FrameBuffer) {
        use embedded_graphics::mono_font::MonoTextStyle;
        use embedded_graphics::pixelcolor::Rgb565;
        use embedded_graphics::prelude::*;
        use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
        use embedded_graphics::text::Text;
        Rectangle::new(Point::new(0, 0), Size::new(crate::display::WIDTH as u32, crate::display::HEIGHT as u32)).into_styled(PrimitiveStyle::with_fill(Rgb565::new(0, 0, 0))).draw(fb).ok();
        let ink = Rgb565::new(25, 5, 0);
        Text::new(NAME, Point::new(16, 30), MonoTextStyle::new(&crate::spleen_fonts::SPLEEN_16X32, ink)).draw(fb).ok();
        let line = format!("{}  {}", SCREEN_NAMES[self.screen.min(3)], if self.playing() { "PLAYING" } else { "STOPPED" });
        Text::new(&line, Point::new(16, 60), MonoTextStyle::new(&crate::spleen_fonts::SPLEEN_6X12, ink)).draw(fb).ok();
    }
    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        self.wiring.take().map(|w| Box::new(FathomProcessor::new(w)) as Box<dyn AudioProcessor>)
    }
}

pub struct FathomProcessor {
    w: Wiring,
    eng: Box<Engine>,
    l: Box<[f32]>,
    r: Box<[f32]>,
    light: f32,
}

impl FathomProcessor {
    pub fn new(w: Wiring) -> FathomProcessor {
        let eng = Box::new(Engine::new(48_000.0, Arc::clone(&w.tape)));
        FathomProcessor { w, eng, l: vec![0.0; CHUNK].into_boxed_slice(), r: vec![0.0; CHUNK].into_boxed_slice(), light: 0.0 }
    }
}

impl AudioProcessor for FathomProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        let ch = channels.max(1);
        let frames = buffer.len() / ch;
        if frames == 0 || !sample_rate.is_finite() || sample_rate < 1000.0 {
            return;
        }
        let sh = &self.w.sh;
        // the engine is built for 48 kHz: at any other rate it stays silent and says so (docs/FATHOM.md)
        if (sample_rate - self.eng.rate()).abs() > 1.0 {
            sh.rate_bad.store(true, Relaxed);
            return;
        }
        let t0 = std::time::Instant::now();
        let dt = frames as f32 / sample_rate;
        let lag = (sh.get(G_LLAG) as f32).max(1.0);
        self.light += (self.w.light_in.get().clamp(0.0, 1.0) - self.light) * (1.0 - (-dt / lag).exp());
        sh.light.set(self.light);
        sh.weather_in.set(self.w.weather_in.get().clamp(-1.0, 1.0) * 0.5);
        let master = (self.w.mix_level.get() + self.w.ext_mix_level.get()).clamp(0.0, 2.0);
        let mut done = 0;
        while done < frames {
            let n = (frames - done).min(CHUNK);
            self.eng.run(sh, &mut self.l[..n], &mut self.r[..n]);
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
        let us = (t0.elapsed().as_micros() as u64 * 512 / frames as u64).min(u32::MAX as u64) as u32;
        let avg = sh.cpu_us.load(Relaxed);
        sh.cpu_us.store((avg as f32 * 0.9 + us as f32 * 0.1) as u32, Relaxed);
        if us > sh.cpu_worst_us.load(Relaxed) {
            sh.cpu_worst_us.store(us, Relaxed);
        }
    }
}
