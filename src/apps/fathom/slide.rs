//! What the slide (`fathom_slide.rs`) needs of the app: its sliders as a `PlayHost` (each stands for a setting, the
//! selected voice's where it is a voice's), the numbers its pictures read, and the frame with the slide up.

use super::*;
use crate::app::play_kit::PlayHost;
use crate::apps::fathom_slide as fs;
use crate::apps::fathom_slide::{Map, LABELS, MAP};
use crate::ui_kit::slide_kit::{Live, Slide};

impl FathomApp {
    /// The setting slider `c` stands for (`None` for the voice picker).
    pub(super) fn setting_of(&self, c: usize) -> Option<usize> {
        match MAP.get(c)? {
            Map::G(i) => Some(*i),
            Map::V(k) => Some(vp(self.sel_voice.min(NV - 1), *k)),
            Map::Sel => None,
        }
    }

    /// What the slide's pictures read besides the settings: a lane per voice, the header, the voice's score, the scene's lanes.
    pub(super) fn slide_live(&self) -> Live {
        let o = &self.sh.out;
        let nv = self.nv();
        let mut lanes: Vec<Vec<f32>> = (0..NV)
            .map(|v| {
                let on = v < nv && self.sh.vget(v, V_ON) != 0;
                vec![o.pos[v].get(), o.phrase_a[v].get(), o.phrase_b[v].get(), o.level[v].get(), self.sh.vget(v, V_LEN) as f32, if on { 1.0 } else { 0.0 }, if self.sh.mute[v].load(Relaxed) { 1.0 } else { 0.0 }]
            })
            .collect();
        lanes.push(vec![o.scene_frac.get(), o.speed.get(), nv as f32, self.sh.get(G_SPEED) as f32, self.sh.get(G_LDRIFT) as f32, self.sel_voice as f32, o.weather.get()]);
        let sv = self.sel_voice.min(NV - 1);
        lanes.push((0..NCELL).map(|k| self.sh.vget(sv, V_DEG + k) as f32).collect());
        lanes.push((0..NCELL).map(|k| self.sh.vget(sv, V_PROB + k) as f32).collect());
        let mut curve = Vec::with_capacity(LANES * fs::CURVE_N);
        for l in 0..LANES {
            for k in 0..fs::CURVE_N {
                curve.push(self.scene.lane_at(l, k as f32 / (fs::CURVE_N - 1) as f32));
            }
        }
        Live { meters: vec![("Peak".into(), o.peak.get())], lanes, curve, running: Some(self.playing()), ..Default::default() }
    }

    pub(super) fn slide_with<R>(&mut self, f: impl FnOnce(&mut dyn PlayHost) -> R) -> R {
        f(self)
    }

    /// One frame with the slide up: the hands, the pads and START as ever, the knobs, shoulders, D-pad and platter
    /// are the slide's. The tape runs at its set speed.
    pub(super) fn tick_slide(&mut self, input: &Input) {
        self.menu = false;
        self.armed = !input.performance_off;
        let stripped = Slide::strip(input);
        self.hands(&stripped);
        let grid = if self.armed { stripped.grid } else { [false; 16] };
        self.pads(&grid, &stripped.pad_pressure);
        if input.nav_select {
            self.toggle_play();
        }
        self.slide_speed();
        self.upkeep();
        if let Some(mut s) = self.slide.take() {
            s.tick(self, input);
            self.slide = Some(s);
        }
    }

    /// The tape at the speed asked for, no hand on it (the slide's platter turns settings, not the tape).
    pub(super) fn slide_speed(&mut self) {
        let base = self.base_speed();
        self.sh.speed.set(if base.is_finite() { base } else { 1.0 });
        self.sh.hold.store(false, Relaxed);
    }

    /// Points the slide's theme file at another folder (tests).
    #[cfg(test)]
    pub fn set_slide_dir(&mut self, dir: std::path::PathBuf) {
        if let Some(s) = self.slide.as_mut() {
            s.set_dir(dir);
        }
    }

    /// What the dials of the app's panel list while the slide is up: the slide's sliders.
    pub(super) fn slide_settings(&self) -> Vec<crate::app::Setting> {
        (0..fs::N).map(|i| crate::app::Setting { label: PlayHost::kit_label(self, i), value: PlayHost::kit_value(self, i) }).collect()
    }
}

impl PlayHost for FathomApp {
    fn kit_pads_play(&self, _layer: u8) -> bool {
        false
    }
    fn kit_control_count(&self) -> usize {
        fs::N
    }
    fn kit_label(&self, i: usize) -> String {
        LABELS.get(i).map(|s| s.to_string()).unwrap_or_default()
    }
    fn kit_value(&self, i: usize) -> String {
        match (MAP.get(i), self.setting_of(i)) {
            (Some(Map::Sel), _) => format!("V{}", self.sel_voice.min(NV - 1) + 1),
            (_, Some(G_SEED)) => match self.sh.get(G_SEED) {
                0 => "FRESH".to_string(),
                v => format!("{v}"),
            },
            (_, Some(G_MODE)) => crate::app::music_scales::SCALE_TYPES[self.sh.get(G_MODE) as usize % 16].0.split(" / ").next().unwrap_or("").to_uppercase(),
            (_, Some(s)) => self.show(s),
            _ => String::new(),
        }
    }
    fn kit_norm(&self, i: usize) -> Option<f32> {
        match (MAP.get(i)?, self.setting_of(i)) {
            (Map::Sel, _) => Some(self.sel_voice.min(NV - 1) as f32 / (NV - 1) as f32),
            (_, Some(s)) => Some(self.frac(s)),
            _ => None,
        }
    }
    fn kit_stepped(&self, i: usize) -> bool {
        match self.setting_of(i) {
            None => MAP.get(i).is_some(),
            Some(s) => {
                let d = self.sh.t.def(s);
                is_choice(s) || d.max - d.min <= 6
            }
        }
    }
    fn kit_steps(&self, i: usize) -> usize {
        match self.setting_of(i) {
            None => NV,
            Some(s) if self.kit_stepped(i) => {
                let d = self.sh.t.def(s);
                ((d.max - d.min) / d.step.max(1) + 1) as usize
            }
            _ => 0,
        }
    }
    fn kit_edit(&mut self, i: usize, delta: i32) {
        match self.setting_of(i) {
            None if MAP.get(i).is_some() => self.sel_voice = (self.sel_voice as i32 + delta.signum()).rem_euclid(NV as i32) as usize,
            Some(s) => self.adjust(s, delta, false),
            None => {}
        }
    }
    fn kit_reset(&mut self, i: usize) {
        match self.setting_of(i) {
            None if MAP.get(i).is_some() => self.sel_voice = 0,
            Some(s) => self.reset(s),
            None => {}
        }
    }
    fn kit_set_norm(&mut self, i: usize, v: f32) {
        let v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
        match self.setting_of(i) {
            None if MAP.get(i).is_some() => self.sel_voice = (v * (NV - 1) as f32).round() as usize,
            Some(s) => {
                if s >= G_COUNT && (s - G_COUNT) % V_COUNT == V_LEN {
                    // a length goes to the grid, as the dial's does
                    let grid = if self.sh.get(G_GRID) == 0 { GRID_UNITS } else { 2 };
                    let raw = MIN_LEN as f32 + v * (MAX_LEN - MIN_LEN) as f32;
                    let to = ((raw / grid as f32).round() as i32 * grid).clamp(MIN_LEN, MAX_LEN);
                    self.sh.t.set(s, to);
                    self.after_change(s);
                } else {
                    self.sh.t.set_norm(s, v);
                    self.after_change(s);
                }
            }
            None => {}
        }
    }
}

/// An app with its slide up and no audio wiring or worker, for the slide's tests.
#[cfg(test)]
pub fn slide_test_app() -> FathomApp {
    let mut a = FathomApp::bare();
    a.slide = Some(Slide::new(&fs::SPEC));
    a
}
