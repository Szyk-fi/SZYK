//! The ASSIGN sheet.
use super::*;

#[derive(Clone, Copy, Debug)]
pub(crate) enum AsgEv { Open, Close, Src(usize), Slot(usize), PickOpen(usize), Pick(usize), Amount(usize, i32), Step(usize, i32), Curve(usize), Mode(usize), Learn(usize), Remove(usize), Btn(i32), Meter(f32, bool), Cancel }

impl AsgEv {
    /// Events that ask the app's router for something (at most one is handed over per frame).
    pub(crate) fn is_cmd(self) -> bool {
        matches!(self, AsgEv::Pick(_) | AsgEv::Amount(..) | AsgEv::Step(..) | AsgEv::Curve(_) | AsgEv::Mode(_) | AsgEv::Learn(_) | AsgEv::Remove(_) | AsgEv::Cancel | AsgEv::Btn(1..=3))
    }
}

pub(crate) struct AssignUi {
    pub(crate) open: bool,
    pub(crate) app: Option<usize>,
    pub(crate) src: usize,
    pub(crate) slot: usize,
    /// 0 = source list, 1 = target cards, 2 = picker (the hardware cursor).
    pub(crate) focus: u8,
    pub(crate) picker: Option<usize>,
    pub(crate) pick_sel: usize,
    pub(crate) pending: Vec<AsgEv>,
    /// Sources the player is driving by dragging the sheet's meter (the simulator has no stick of its own there).
    pub(crate) sim: [Option<f32>; 8],
    pub(crate) click_pulse: bool,
    pub(crate) reopen: bool,
    pub(crate) view: Option<app::assign::AssignView>,
    pub(crate) available: bool,
    pub(crate) notice: Option<String>,
}

impl AssignUi {
    pub(crate) fn new() -> Self {
        Self { open: false, app: None, src: 0, slot: 0, focus: 0, picker: None, pick_sel: 0, pending: Vec::new(), sim: [None; 8], click_pulse: false, reopen: false, view: None, available: false, notice: None }
    }
    pub(crate) fn reset(&mut self) {
        let pending_open = std::mem::take(&mut self.open);
        let _ = pending_open;
        self.picker = None; self.reopen = false; self.sim = [None; 8]; self.view = None; self.available = false;
        self.pending.clear(); self.focus = 0; self.src = 0; self.slot = 0; self.click_pulse = false;
    }
}

/// Before the app ticks: the sheet's events and the hardware keys become one command on `input`.
pub(crate) fn assign_pre(au: &mut AssignUi, input: &mut Input, idx: usize, l1_raw: bool) {
    use app::assign::Cmd;
    if au.app != Some(idx) { au.reset(); au.app = Some(idx); }
    let learning = au.view.as_ref().is_some_and(|v| v.learning.is_some());
    // The hardware gesture: hold L1 and click the stick.
    if !au.open && !learning && l1_raw && input.stick_click && au.available {
        au.pending.push(AsgEv::Open);
        input.stick_click = false;
    }
    // While Learn waits, R1 gives up (the other keys keep working the app).
    if learning && input.shoulder_press[1] { au.pending.push(AsgEv::Cancel); input.shoulder_press[1] = false; }
    if au.open {
        let (rows, n_slots) = au.view.as_ref().map_or((1, 0), |v| {
            let s = &v.sources[au.src.min(v.sources.len().saturating_sub(1))];
            (s.slots.len() + s.can_add as usize, s.slots.len())
        });
        let steps = input.navigation_steps.signum();
        let turn = if input.nav_x != 0 { input.nav_x.signum() } else { input.knob2.signum() };
        let l1 = l1_raw || input.shoulders[0];
        let n_targets = au.view.as_ref().map_or(0, |v| v.targets.len());
        match au.focus {
            0 => {
                let dsrc = if steps != 0 { steps } else { input.knob1.signum() };
                if dsrc != 0 { au.pending.push(AsgEv::Src((au.src as i32 + dsrc).rem_euclid(app::assign::N_SOURCES as i32) as usize)); }
                if input.nav_x > 0 || input.knob2_press || input.knob2 > 0 { au.pending.push(AsgEv::Slot(0)); }
                if input.knob1_press || input.shoulder_press[1] { au.pending.push(AsgEv::Close); }
            }
            1 => {
                if steps != 0 { au.slot = (au.slot as i32 + steps).clamp(0, rows.saturating_sub(1) as i32) as usize; }
                if input.knob1 != 0 { au.pending.push(AsgEv::Src((au.src as i32 + input.knob1.signum()).rem_euclid(app::assign::N_SOURCES as i32) as usize)); }
                if turn != 0 && au.slot < n_slots {
                    if l1 { au.pending.push(AsgEv::Curve(au.slot)); } else { au.pending.push(AsgEv::Step(au.slot, 5 * turn)); }
                }
                if input.knob2_press {
                    if l1 && au.slot < n_slots { au.pending.push(AsgEv::Mode(au.slot)); } else { au.pending.push(AsgEv::PickOpen(au.slot)); }
                }
                if input.knob1_press { au.pending.push(AsgEv::Learn(au.slot)); }
                if input.shoulder_press[1] { au.focus = 0; }
            }
            _ => {
                let d = if steps != 0 { steps } else { turn };
                if d != 0 && n_targets > 0 { au.pick_sel = (au.pick_sel as i32 + d).clamp(0, n_targets as i32 - 1) as usize; }
                if input.knob2_press { au.pending.push(AsgEv::Pick(au.pick_sel)); }
                if input.knob1_press || input.shoulder_press[1] { au.pending.push(AsgEv::Btn(4)); }
            }
        }
        // The sheet used the keys; the app does not also see them.
        input.navigation_steps = 0; input.nav_x = 0; input.knob1 = 0; input.knob2 = 0; input.knob1_press = false; input.knob2_press = false;
        input.shoulder_press = [false, false]; input.shoulders = [false, false];
    }
    let (src, slot_of_view) = (au.src as u8, au.slot);
    let _ = slot_of_view;
    let mut cmd: Option<Cmd> = None;
    let mut rest = Vec::new();
    for e in std::mem::take(&mut au.pending) {
        if cmd.is_some() && e.is_cmd() { rest.push(e); continue; }
        match e {
            AsgEv::Open => {
                if au.available { au.open = true; au.focus = 0; au.picker = None; au.slot = 0; }
                else { au.notice = Some("ASSIGN: this app reads the stick itself, nothing to route".into()); }
            }
            AsgEv::Close => { au.open = false; au.picker = None; au.sim = [None; 8]; }
            AsgEv::Src(i) => { au.src = i.min(app::assign::N_SOURCES - 1); au.slot = 0; au.picker = None; au.focus = au.focus.min(1); }
            AsgEv::Slot(i) => { au.slot = i; au.focus = 1; au.picker = None; }
            AsgEv::PickOpen(i) => {
                au.slot = i; au.picker = Some(i); au.focus = 2;
                au.pick_sel = au.view.as_ref().and_then(|v| {
                    let l = &v.sources[au.src.min(v.sources.len() - 1)].slots.get(i)?.label;
                    v.targets.iter().position(|t| &t.label == l)
                }).unwrap_or(0);
            }
            AsgEv::Pick(c) => {
                if let Some(s) = au.picker.take() { au.focus = 1; cmd = Some(Cmd::Target { src, slot: s as u8, control: c as u16 }); }
            }
            AsgEv::Amount(s, p) => cmd = Some(Cmd::Amount { src, slot: s as u8, pct: p.clamp(-100, 100) as i16 }),
            AsgEv::Step(s, d) => cmd = Some(Cmd::AmountStep { src, slot: s as u8, delta: d as i16 }),
            AsgEv::Curve(s) => cmd = Some(Cmd::CycleCurve { src, slot: s as u8 }),
            AsgEv::Mode(s) => cmd = Some(Cmd::ToggleMode { src, slot: s as u8 }),
            AsgEv::Learn(s) => cmd = Some(Cmd::Learn { src, slot: s as u8 }),
            AsgEv::Remove(s) => cmd = Some(Cmd::Remove { src, slot: s as u8 }),
            AsgEv::Cancel => cmd = Some(Cmd::CancelLearn),
            AsgEv::Btn(n) => match n {
                0 => { au.open = false; au.picker = None; au.sim = [None; 8]; }
                1 => cmd = Some(Cmd::ClearSource { src }),
                2 => cmd = Some(Cmd::ResetDefaults),
                3 => cmd = Some(Cmd::ClearAll),
                4 => { au.picker = None; au.focus = 1; }
                _ => {}
            },
            AsgEv::Meter(f, down) => {
                let s = au.src;
                if down {
                    let bipolar = app::assign::Source::from_index(s).is_some_and(|x| x.bipolar());
                    au.sim[s] = Some(if bipolar { f * 2.0 - 1.0 } else { f });
                    if s == app::assign::Source::StickClick.index() { au.click_pulse = true; }
                } else {
                    au.sim[s] = None;
                }
            }
        }
    }
    au.pending = rest;
    input.assign = cmd;
    input.assign_open = au.open;
    if au.open {
        use app::assign::Source as S;
        if let Some(v) = au.sim[S::StickX.index()] { input.stick[0] = v; }
        if let Some(v) = au.sim[S::StickY.index()] { input.stick[1] = v; }
        if let Some(v) = au.sim[S::HandL.index()] { input.hands[0] = v; }
        if let Some(v) = au.sim[S::HandR.index()] { input.hands[1] = v; }
        if let Some(v) = au.sim[S::ModWheel.index()] { input.mod_wheel = v; }
        if let Some(v) = au.sim[S::Aftertouch.index()] { input.aftertouch = v; }
        if std::mem::take(&mut au.click_pulse) { input.stick_click = true; }
    }
}

/// The hint line while the sheet is up (the shell draws it over the app's own).
pub(crate) fn assign_hint(au: &AssignUi, learning: bool) -> Option<&'static str> {
    if learning { return Some("TURN OR TOUCH A PARAMETER \u{B7} R1 CANCEL"); }
    if !au.open { return None; }
    Some(match au.focus {
        0 => "\u{25B2}\u{25BC} SOURCE \u{B7} \u{25B6} TARGETS \u{B7} R1 CLOSE",
        1 => "\u{25B2}\u{25BC} TARGET \u{B7} \u{25C0}\u{25B6} AMOUNT \u{B7} SELECT PICK \u{B7} ENC1 LEARN \u{B7} R1 BACK",
        _ => "\u{25B2}\u{25BC} PARAMETER \u{B7} SELECT CHOOSE \u{B7} R1 CANCEL",
    })
}

/// After the app ticked: read its view back into the sheet.
pub(crate) fn assign_post(ui: &LiveHomeScreen, au: &mut AssignUi, a: &mut dyn app::App, name: &str) {
    let view = a.assign_view();
    au.available = a.assign_available() || view.is_some();
    let learning = view.as_ref().and_then(|v| v.learning);
    if let Some((s, sl)) = learning {
        if au.open { au.open = false; au.reopen = true; }
        au.src = s; au.slot = sl;
        let who = app::assign::Source::from_index(s).map_or("", |x| x.name()).to_uppercase();
        ui.set_assign_learn_text(format!("LEARN  {who}:  TURN OR TOUCH A PARAMETER IN THE APP").into());
    } else if au.reopen {
        au.reopen = false; au.open = true; au.picker = None; au.focus = 1;
    }
    if !au.available { au.open = false; }
    ui.set_assign_avail(au.available);
    ui.set_assign_glow(au.open);
    ui.set_assign_learning(learning.is_some());
    ui.set_assign_open(au.open);
    au.view = view;
    if !au.open { return; }
    let Some(v) = au.view.as_ref() else { return };
    if v.sources.is_empty() { return; }
    au.src = au.src.min(v.sources.len() - 1);
    let sv = &v.sources[au.src];
    au.slot = au.slot.min(sv.slots.len() + sv.can_add as usize).min(2);
    ui.set_assign_title(format!("ASSIGN \u{B7} {}", name.to_uppercase()).into());
    ui.set_assign_status(v.status.clone().into());
    ui.set_assign_default(v.is_default);
    ui.set_assign_spring_only(v.spring_only);
    ui.set_assign_focus(au.focus as i32);
    set_model!(ui, get_assign_src_names, set_assign_src_names, v.sources.iter().map(|s| slint::SharedString::from(s.name.to_uppercase())).collect::<Vec<_>>());
    set_model!(ui, get_assign_src_sums, set_assign_src_sums, v.sources.iter().map(|s| {
        let t = match s.slots.first() {
            None => if s.note.is_empty() { "not assigned".to_string() } else { s.note.clone() },
            Some(f) => format!("{} {:+}%{}", f.label, f.pct, if s.slots.len() > 1 { format!(" +{}", s.slots.len() - 1) } else { String::new() }),
        };
        slint::SharedString::from(t)
    }).collect::<Vec<_>>());
    set_model!(ui, get_assign_src_pos, set_assign_src_pos, v.sources.iter().map(|s| s.position.clamp(0.0, 1.0)).collect::<Vec<_>>());
    set_model!(ui, get_assign_src_bi, set_assign_src_bi, v.sources.iter().map(|s| s.bipolar).collect::<Vec<_>>());
    ui.set_assign_sel_src(au.src as i32);
    ui.set_assign_src_live(if sv.bipolar { format!("{:+.2}", sv.position * 2.0 - 1.0) } else { format!("{:.0}%", sv.position * 100.0) }.into());
    ui.set_assign_src_help(if sv.slots.is_empty() { sv.note.clone() } else { String::new() }.into());
    set_model!(ui, get_assign_slot_targets, set_assign_slot_targets, sv.slots.iter().map(|s| slint::SharedString::from(s.label.as_str())).collect::<Vec<_>>());
    set_model!(ui, get_assign_slot_values, set_assign_slot_values, sv.slots.iter().map(|s| slint::SharedString::from(s.value.as_str())).collect::<Vec<_>>());
    set_model!(ui, get_assign_slot_norms, set_assign_slot_norms, sv.slots.iter().map(|s| s.norm).collect::<Vec<_>>());
    set_model!(ui, get_assign_slot_amounts, set_assign_slot_amounts, sv.slots.iter().map(|s| s.pct).collect::<Vec<_>>());
    set_model!(ui, get_assign_slot_curves, set_assign_slot_curves, sv.slots.iter().map(|s| slint::SharedString::from(s.curve.to_uppercase())).collect::<Vec<_>>());
    set_model!(ui, get_assign_slot_modes, set_assign_slot_modes, sv.slots.iter().map(|s| slint::SharedString::from(s.mode.to_uppercase())).collect::<Vec<_>>());
    set_model!(ui, get_assign_slot_stale, set_assign_slot_stale, sv.slots.iter().map(|s| s.stale).collect::<Vec<_>>());
    ui.set_assign_sel_slot(au.slot as i32);
    ui.set_assign_can_add(sv.can_add);
    ui.set_assign_picker_open(au.picker.is_some());
    if let Some(slot) = au.picker {
        let who = sv.name.to_uppercase();
        ui.set_assign_pick_title(format!("PICK THE PARAMETER {who} MOVES  (TARGET {})", slot + 1).into());
        set_model!(ui, get_assign_pick_names, set_assign_pick_names, v.targets.iter().map(|t| slint::SharedString::from(t.label.as_str())).collect::<Vec<_>>());
        set_model!(ui, get_assign_pick_values, set_assign_pick_values, v.targets.iter().map(|t| slint::SharedString::from(t.value.as_str())).collect::<Vec<_>>());
        set_model!(ui, get_assign_pick_norms, set_assign_pick_norms, v.targets.iter().map(|t| t.norm).collect::<Vec<_>>());
        set_model!(ui, get_assign_pick_ok, set_assign_pick_ok, v.targets.iter().map(|t| t.pushable).collect::<Vec<_>>());
        let cur = sv.slots.get(slot).and_then(|s| v.targets.iter().position(|t| t.label == s.label)).map_or(-1, |p| p as i32);
        ui.set_assign_pick_cur(cur);
        au.pick_sel = au.pick_sel.min(v.targets.len().saturating_sub(1));
        ui.set_assign_pick_sel(au.pick_sel as i32);
    }
}

/// Leaving every app (Home): the sheet goes with it.
pub(crate) fn assign_home(ui: &LiveHomeScreen, au: &mut AssignUi) {
    if au.app.is_some() || au.open { au.reset(); au.app = None; }
    ui.set_assign_open(false); ui.set_assign_learning(false); ui.set_assign_avail(false); ui.set_assign_glow(false);
}

