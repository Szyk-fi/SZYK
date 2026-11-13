//! The modulation sheet.
use super::*;

/// Hold a Rove dial: the sheet that says what moves it. The mover is a CV
/// Tools lane aimed at the dial's ModBus input ("App: Param"), made or
/// found when the sheet opens; every edit here is the lane's own setting.
pub(crate) struct ModSheet {
    pub(crate) open: bool,
    pub(crate) app: usize,
    pub(crate) app_name: String,
    pub(crate) dial: usize,
    pub(crate) label: String,
    pub(crate) target: Option<usize>,
    pub(crate) lane: Option<usize>,
    pub(crate) spec: app::CvLaneSpec,
    pub(crate) sel: usize,
    pub(crate) pending: Vec<ModEvent>,
    /// Every CV Tools lane aimed at the dial (several sources stack on one dial) and which one the sheet edits;
    /// `cur == lanes.len()` is a source not made yet.
    pub(crate) lanes: Vec<(usize, app::CvLaneSpec)>,
    pub(crate) cur: usize,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum ModEvent { Held(usize), Row(usize), Edit(usize, i32), Remove, Close, Next }

/// A dial whose app has no mod-bus input of its own, moved from outside: the shell turns the app's own dial, at control rate, so that it reads its resting value plus what the lane puts on the bus. Only for values that state their own scale (a percent, 0..1, on/off).
pub(crate) struct GenMod { pub(crate) app: usize, pub(crate) label: String, pub(crate) target: usize, pub(crate) base: f32, pub(crate) prev_v: f32, pub(crate) gain: f32, pub(crate) last: Option<(f32, i32)>, pub(crate) primed: bool  }

pub(crate) fn run_generic_mods(gens: &mut Vec<GenMod>, apps: &mut [(String, Box<dyn app::App>)], modbus: &modbus::ModBus) {
    for g in gens.iter_mut() {
        let settings = apps[g.app].1.instrument_settings();
        let Some(idx) = settings.iter().position(|s| s.label == g.label) else { continue };
        let Some(cur) = value_norm(&settings[idx].value) else { continue };
        let v = modbus.peek(g.target).unwrap_or(0.0);
        if !g.primed { g.base = cur; g.primed = true; }
        // Learn what one step is worth from the last nudge.
        if let Some((before, steps)) = g.last.take() {
            let moved = cur - before;
            if steps != 0 && moved.abs() > 1e-4 { g.gain = (moved / steps as f32).abs().clamp(1e-3, 0.5); }
        }
        // Somebody turned the dial themselves: that is the new resting value.
        let expected = (g.base + g.prev_v).clamp(0.0, 1.0);
        if (cur - expected).abs() > 0.03 { g.base = (cur - g.prev_v).clamp(0.0, 1.0); }
        g.prev_v = v;
        let desired = (g.base + v).clamp(0.0, 1.0);
        let diff = desired - cur;
        if diff.abs() < 0.012 { continue; }
        let steps = ((diff / g.gain).round() as i32).clamp(-8, 8);
        let steps = if steps == 0 { if diff > 0.0 { 1 } else { -1 } } else { steps };
        apps[g.app].1.adjust_setting(idx, steps);
        g.last = Some((cur, steps));
    }
}

pub(crate) const MOD_SHAPES: [&str; 13] = ["Ramp Up", "Ramp Down", "Hump", "Square", "Triangle", "Sine", "Euclid", "S&H", "Smooth Random", "Curve", "Envelope", "Follower", "Manual"];
pub(crate) const MOD_CLOCKS: [&str; 9] = ["/8", "/4", "/2", "x1", "x2", "x3", "x4", "x8", "x16"];

impl ModSheet {
    pub(crate) fn new() -> Self {
        Self { open: false, app: 0, app_name: String::new(), dial: 0, label: String::new(), target: None, lane: None, spec: app::CvLaneSpec { shape: "Sine".into(), clock: "x1".into(), target: 0, level: 0.3, follow: None, from: None, invert: false }, sel: 0, pending: Vec::new(), lanes: Vec::new(), cur: 0 }
    }

    /// Makes lane number `cur` of `lanes` the one the sheet edits (a source not made yet when `cur` is past the end).
    pub(crate) fn pick_lane(&mut self, target: usize) {
        match self.lanes.get(self.cur) {
            Some((lane, spec)) => { self.lane = Some(*lane); self.spec = spec.clone(); }
            None => {
                self.lane = None;
                self.spec = app::CvLaneSpec { shape: "Sine".into(), clock: "x1".into(), target, level: 0.3, follow: None, from: None, invert: false };
            }
        }
    }

    /// The ModBus input a dial of `app` is, by its label ("Rings: Position").
    pub(crate) fn target_of(modbus: &modbus::ModBus, app: &str, label: &str) -> Option<usize> {
        let want = format!("{app}: {label}").to_lowercase();
        modbus.names().iter().position(|n| n.to_lowercase() == want)
    }

    pub(crate) fn rows(&self, modbus: &modbus::ModBus) -> (Vec<String>, Vec<String>) {
        let (from, out_label, out) = match self.spec.from {
            Some(src) => {
                let full = modbus.source_label(src);
                let (app, name) = modbus::split_name(&full);
                (app.to_string(), "Output".to_string(), name.to_string())
            }
            None => ("Own shape".to_string(), "Shape".to_string(), self.spec.shape.clone()),
        };
        (
            vec!["From".into(), out_label, "Depth".into(), "Direction".into()],
            vec![from, out, format!("{:.0}%", self.spec.level * 100.0), if self.spec.invert { "inverted".into() } else { "as drawn".into() }],
        )
    }

    /// Steps row `row` by `delta`.
    pub(crate) fn edit(&mut self, row: usize, delta: i32, modbus: &modbus::ModBus) {
        match row {
            0 => {
                // Own shape, then every app that publishes modulation outputs.
                let apps = modbus.source_apps();
                let cur = self.spec.from.and_then(|s| apps.iter().position(|(_, v)| v.contains(&s))).map_or(0, |i| i + 1) as i32;
                let next = (cur + delta.signum()).rem_euclid(apps.len() as i32 + 1) as usize;
                if next == 0 {
                    self.spec.from = None;
                    self.spec.shape = "Sine".into();
                } else {
                    self.spec.from = apps[next - 1].1.first().copied();
                    self.spec.shape = "From app".into();
                }
            }
            1 => {
                if let Some(src) = self.spec.from {
                    // The next output of the same app.
                    let apps = modbus.source_apps();
                    if let Some((_, outs)) = apps.iter().find(|(_, v)| v.contains(&src)) {
                        let i = outs.iter().position(|o| *o == src).unwrap_or(0) as i32;
                        self.spec.from = Some(outs[(i + delta.signum()).rem_euclid(outs.len() as i32) as usize]);
                    }
                } else {
                    let i = MOD_SHAPES.iter().position(|s| *s == self.spec.shape).unwrap_or(0) as i32;
                    self.spec.shape = MOD_SHAPES[(i + delta.signum()).rem_euclid(MOD_SHAPES.len() as i32) as usize].into();
                }
            }
            2 => self.spec.level = (self.spec.level + delta as f32 * 0.05).clamp(0.0, 1.0),
            _ => self.spec.invert = delta > 0,
        }
    }
}

/// Once a frame for the Rove app on screen: the sheet's events, and the
/// dials' modulation rings from the lanes aimed at them.
pub(crate) fn mod_sheet_frame(ui: &LiveHomeScreen, m: &mut ModSheet, app_name: &str, app_idx: usize, dials: &[(String, f32)], apps: &mut [(String, Box<dyn app::App>)], modbus: &modbus::ModBus, gens: &mut Vec<GenMod>) {
    let cv = apps.iter().position(|(n, _)| n == rig::CV_TOOLS);
    let events = std::mem::take(&mut m.pending);
    for e in events {
        match e {
            ModEvent::Held(i) => {
                let Some((label, _)) = dials.get(i) else { continue };
                m.open = true; m.app = app_idx; m.app_name = app_name.into(); m.dial = i; m.label = label.clone(); m.sel = 2;
                m.target = ModSheet::target_of(modbus, app_name, label);
                // No input of its own: if the dial states its scale, give it one the shell drives.
                if m.target.is_none() {
                    let scaled = apps[app_idx].1.instrument_settings().iter().any(|st| st.label == *label && value_norm(&st.value).is_some());
                    if scaled {
                        modbus.register(format!("{app_name}: {label}"));
                        m.target = ModSheet::target_of(modbus, app_name, label);
                        if let Some(t) = m.target { gens.push(GenMod { app: app_idx, label: label.clone(), target: t, base: 0.0, prev_v: 0.0, gain: 0.01, last: None, primed: false }); }
                    }
                }
                m.lane = None;
                m.lanes.clear();
                m.cur = 0;
                if let (Some(t), Some(c)) = (m.target, cv) {
                    m.lanes = apps[c].1.cv_lanes_for(t);
                    for (_, spec) in &m.lanes { if let Some(src) = spec.from { modbus.bind(src, t); } }
                    m.pick_lane(t);
                }
            }
            ModEvent::Next => {
                // The next source stacked on this dial; after the last, a new one (while there is room), then the first.
                if let Some(t) = m.target {
                    let n = m.lanes.len();
                    let room = n > 0 && n < modbus::MAX_STACK;
                    m.cur = if m.cur + 1 < n { m.cur + 1 } else if room && m.cur + 1 == n { n } else { 0 };
                    m.pick_lane(t);
                    m.sel = 2;
                }
            }
            ModEvent::Row(i) => m.sel = i.min(3),
            ModEvent::Edit(i, d) => {
                if !m.open { continue; }
                m.sel = i.min(3);
                m.edit(i, d, modbus);
                if let (Some(t), Some(c)) = (m.target, cv) {
                    m.spec.target = t;
                    if m.lane.is_none() {
                        apps[c].1.on_enter(); apps[c].1.on_exit();
                        m.lane = apps[c].1.free_cv_lane();
                    }
                    if let Some(lane) = m.lane { apps[c].1.set_cv_lane(lane, &m.spec); }
                    // Tell the source apps what they are moving now (every source stacked on the dial, not just this one).
                    m.lanes = apps[c].1.cv_lanes_for(t);
                    if let Some(lane) = m.lane { m.cur = m.lanes.iter().position(|(l, _)| *l == lane).unwrap_or(m.cur); }
                    modbus.unbind_target(t);
                    for (_, spec) in &m.lanes { if let Some(src) = spec.from { modbus.bind(src, t); } }
                }
            }
            ModEvent::Remove => {
                // Lets go of the source on screen; the others stacked on the dial stay.
                if let (Some(lane), Some(c)) = (m.lane, cv) { apps[c].1.clear_cv_lane(lane); }
                if let (Some(t), Some(c)) = (m.target, cv) {
                    modbus.unbind_target(t);
                    m.lanes = apps[c].1.cv_lanes_for(t);
                    for (_, spec) in &m.lanes { if let Some(src) = spec.from { modbus.bind(src, t); } }
                    m.cur = m.cur.min(m.lanes.len().saturating_sub(1));
                    m.pick_lane(t);
                    if m.lanes.is_empty() { m.open = false; }
                } else {
                    m.lane = None;
                    m.open = false;
                }
            }
            ModEvent::Close => m.open = false,
        }
    }
    // The sheet.
    ui.set_mod_open(m.open);
    if m.open {
        let which = if m.lanes.len() > 1 || (m.lanes.len() == 1 && m.cur >= m.lanes.len()) { if m.cur >= m.lanes.len() { format!(" \u{B7} NEW SOURCE") } else { format!(" \u{B7} SOURCE {} OF {}", m.cur + 1, m.lanes.len()) } } else { String::new() };
        ui.set_mod_title(format!("MOVE {} OF {}{which}", m.label.to_uppercase(), m.app_name.to_uppercase()).into());
        let n = m.lanes.len();
        let next_label: String = if n == 0 { String::new() } else if m.cur + 1 < n { format!("NEXT SOURCE {}/{}", m.cur + 2, n) } else if m.cur + 1 == n && n < modbus::MAX_STACK { "+ SOURCE".to_string() } else { "FIRST SOURCE".to_string() };
        ui.set_mod_next_label(next_label.as_str().into());
        ui.set_mod_note(if m.target.is_none() { "This dial's value has no scale to move (a name or a unit value), so nothing outside the app can move it.".into() } else if m.lane.is_none() { "Pick a source app with From (Marbles, Tides, Turing...), then which of its outputs. Tap DONE to leave it alone.".into() } else { (if m.spec.from.is_some() { format!("Fed live by {}. Depth sets how far it moves the dial.", modbus.source_label(m.spec.from.unwrap_or(0))) } else { format!("CV Tools lane {} moves it with its own shape; choose From to use another app instead.", m.lane.unwrap_or(0) + 1) }).into() });
        let (rows, values) = m.rows(modbus);
        let strings = |v: Vec<String>| -> slint::ModelRc<slint::SharedString> { Rc::new(slint::VecModel::from(v.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())).into() };
        let rows = if m.target.is_some() { rows } else { Vec::new() };
        if changed("mod_rows", &rows) { ui.set_mod_rows(strings(rows)); }
        if changed("mod_values", &values) { ui.set_mod_values(strings(values)); }
        ui.set_mod_sel(m.sel as i32);
    }
    // The rings.
    let names = modbus.names();
    let mut depth = Vec::with_capacity(dials.len());
    let mut now = Vec::with_capacity(dials.len());
    for (label, norm) in dials {
        let want = format!("{app_name}: {label}").to_lowercase();
        let t = names.iter().position(|n| n.to_lowercase() == want);
        // Several sources can stack on one dial: the ring shows how far they can move it together.
        let lanes = t.and_then(|t| cv.map(|c| apps[c].1.cv_lanes_for(t))).unwrap_or_default();
        depth.push(lanes.iter().map(|(_, s)| s.level).sum::<f32>().clamp(0.0, 1.0));
        now.push(t.and_then(|t| modbus.peek(t)).map(|v| (norm + v).clamp(0.0, 1.0)).unwrap_or(*norm));
    }
    set_model!(ui, get_rove_dial_mod, set_rove_dial_mod, depth);
    set_model!(ui, get_rove_dial_mod_now, set_rove_dial_mod_now, now);
}

// ----------------------------------------------------------------------------- the preset sheet (src/presets)

