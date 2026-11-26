//! COLOSSUS: a model of the 1977 dual-layer, ribbon-controlled, polyphonic-aftertouch analog polysynth. Eight voices,
//! each with two independent layers (oscillator, ring modulator, high-pass and low-pass filter, VCA, two multi-stage
//! envelopes, LFO), a ribbon, panel bend, key velocity and polyphonic key pressure, and a stereo ensemble.
//!
//! * `params.rs`: every control as a 0..1 position with its unit. `dsp.rs`: oscillator, filter, envelope and ensemble
//!   building blocks. `engine.rs`: the eight voices and the audio-thread processor. `skin.rs` and `ui.rs`: the
//!   self-drawn 800x480 picture and its touch zones. See docs/COLOSSUS.md for what is modelled and what is approximated.
//!
//! The design follows a published instrument of that era; every sound, table and picture here is original.

pub mod dsp;
pub mod engine;
pub mod params;
pub mod skin;
pub mod ui;
pub mod wide;
#[cfg(test)]
mod preset_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod wide_tests;

use crate::app::play_kit::{self as kit, KitConfig, Layer, PlayHost, PlayKit, Routes, HAND_FLOOR};
use crate::app::{App, Input, Param, ScreenExtra, SlintExtra};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::display::FrameBuffer;
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use engine::*;
use params::*;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, OnceLock};
use crate::ui_kit::wide_kit::{Out, Phase, WideCore};
use ui::{along, Frame, Hit, Ui, View, Zone, PH, PW};

pub const ID: &str = "colossus";
pub const APP_NAME: &str = "Colossus";

// ---------------------------------------------------------------- the front-panel voices

pub struct VoiceDef {
    pub name: String,
    pub variants: Vec<(String, Vec<(usize, f32)>)>,
}

/// The eight one-button instruments, parsed once from assets/colossus/voices.json: for each, a few variants made of
/// (layer control offset, position) pairs. Pressing a voice key sets the layer to the variant; pressing it again goes on
/// to the next variant.
pub fn voices() -> &'static [VoiceDef] {
    static V: OnceLock<Vec<VoiceDef>> = OnceLock::new();
    V.get_or_init(|| {
        let v: serde_json::Value = serde_json::from_str(include_str!("../../../assets/colossus/voices.json")).expect("voices.json parses");
        let off_of = |name: &str| (0..LN).find(|o| defs()[*o].label.strip_prefix("I ") == Some(name));
        v["voices"]
            .as_array()
            .expect("voices array")
            .iter()
            .map(|e| VoiceDef {
                name: e["name"].as_str().unwrap_or("").to_string(),
                variants: e["variants"]
                    .as_array()
                    .map(|vs| {
                        vs.iter()
                            .map(|x| {
                                let vals = x["values"].as_object().map(|m| m.iter().filter_map(|(k, n)| Some((off_of(k)?, n.as_f64()? as f32))).collect()).unwrap_or_default();
                                (x["name"].as_str().unwrap_or("").to_string(), vals)
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
            })
            .collect()
    })
}

// ---------------------------------------------------------------- the app

struct Touch {
    zone: Zone,
    sx: f32,
    sy: f32,
    v0: f32,
}

fn kit_config() -> KitConfig {
    KitConfig {
        app_id: ID,
        layers: vec![Layer::Native(0, "KEYS"), Layer::Controls, Layer::Moments],
        hero: (0..8).map(|k| [2 * k, 2 * k + 1]).collect(),
        browse: None,
        routes: Routes::default(),
        throws: Vec::new(),
        midi_to_pads: false,
        // the stick, the hands, the mod wheel and the pressure play the synth's own bend, brilliance and vibrato
        own_expression: true,
    }
}

pub struct ColossusApp {
    pub(crate) sh: Arc<Shared>,
    modbus: Arc<ModBus>,
    src: [usize; 5],
    kit: PlayKit,
    pub(crate) ui: Ui,
    taken: bool,
    touch: Option<Touch>,
    last_tap: Option<(Hit, f32)>,
    prev_vals: Vec<f32>,
    pad_note: [Option<u8>; 16],
    pad_vel: [u8; 16],
    pad_hold: [f32; 16],
    voice: [Option<(usize, usize)>; 2],
    touch_bend: f32,
    status: String,
    status_age: f32,
    secs: f32,
    preset_req: bool,
    /// the wide canvas (true) or the old 800 x 480 picture (false, the Layout setting)
    pub(crate) wide_on: bool,
    core: WideCore,
    /// the panel the rest picture shows
    at: usize,
    wide_tap: Option<(usize, f32)>,
}

impl ColossusApp {
    pub fn new(modbus: Arc<ModBus>, bus: Arc<AudioBus>, mixer: Arc<MixerBus>) -> Self {
        Self::build(modbus, bus, mixer, true)
    }

    /// `persist`: false keeps the Moments in memory (tests, previews).
    pub fn build(modbus: Arc<ModBus>, bus: Arc<AudioBus>, mixer: Arc<MixerBus>, persist: bool) -> Self {
        let output = bus.register(APP_NAME);
        let mix = mixer.register(APP_NAME, &modbus);
        let sh = Arc::new(Shared::new(&modbus, APP_NAME, output, mix));
        let src = OUT_NAMES.map(|n| modbus.declare_source(ID, &format!("{APP_NAME}: {n}")).expect("mod bus has room for Colossus"));
        let prev_vals = (0..N_PARAMS).map(|i| sh.n(i)).collect();
        ColossusApp {
            sh,
            modbus,
            src,
            kit: PlayKit::new(kit_config(), persist),
            ui: Ui::new(),
            taken: false,
            touch: None,
            last_tap: None,
            prev_vals,
            pad_note: [None; 16],
            pad_vel: [0; 16],
            pad_hold: [0.0; 16],
            voice: [None; 2],
            touch_bend: 0.0,
            status: String::new(),
            status_age: 0.0,
            secs: 0.0,
            preset_req: false,
            wide_on: true,
            core: WideCore::new(),
            at: 0,
            wide_tap: None,
        }
    }

    pub fn shared(&self) -> Arc<Shared> {
        Arc::clone(&self.sh)
    }

    fn say(&mut self, s: impl Into<String>) {
        self.status = s.into();
        self.status_age = 0.0;
    }

    fn octave(&self) -> i32 {
        pick_of(OCTAVES.len(), self.sh.n(G_OCT)) as i32 - 2
    }

    fn set_pick(&self, p: usize, i: usize) {
        self.sh.set(p, pick_norm(steps(p), i));
    }

    /// Sets layer `q` to variant `variant` of front-panel voice `v`; the controls it does not name go to their defaults
    /// (the layer's level and pan stay), and a silent layer is brought up so the key is audible.
    pub fn set_voice(&mut self, q: usize, v: usize, variant: usize) {
        let list = voices();
        let Some(vd) = list.get(v) else { return };
        let Some((vname, vals)) = vd.variants.get(variant % vd.variants.len().max(1)) else { return };
        for off in 0..LN {
            if off == L_LEVEL || off == L_PAN {
                continue;
            }
            self.sh.set(lp(q, off), defs()[lp(q, off)].def);
        }
        for (off, n) in vals {
            self.sh.set(lp(q, *off), *n);
        }
        if self.sh.n(lp(q, L_LEVEL)) < 0.05 {
            self.sh.set(lp(q, L_LEVEL), 0.7);
        }
        self.voice[q] = Some((v, variant % vd.variants.len().max(1)));
        let who = if q == 0 { "I" } else { "II" };
        let (n, vn) = (vd.name.clone(), vname.clone());
        self.say(format!("{who}: {n} {vn}").trim().to_string());
    }

    fn press_voice(&mut self, q: usize, v: usize) {
        let variant = match self.voice[q] {
            Some((pv, pvar)) if pv == v => pvar + 1,
            _ => 0,
        };
        self.set_voice(q, v, variant);
    }

    // ---- touch
    fn do_hit(&mut self, z: Zone, x: f32, y: f32) -> Touch {
        let mut t = Touch { zone: z, sx: x, sy: y, v0: 0.0 };
        let again = self.last_tap.map(|(h, at)| h == z.hit && self.secs - at < 0.45).unwrap_or(false);
        self.last_tap = Some((z.hit, self.secs));
        let sh = Arc::clone(&self.sh);
        match z.hit {
            Hit::Fader(p) | Hit::HFader(p) => {
                if again {
                    sh.set(p, defs()[p].def);
                    self.last_tap = None;
                } else {
                    sh.set(p, zone_value(&z, x, y));
                }
            }
            Hit::Knob(p) => {
                if again {
                    sh.set(p, defs()[p].def);
                    self.last_tap = None;
                }
                t.v0 = sh.n(p);
            }
            Hit::Choice(p, i) => self.set_pick(p, i),
            Hit::Cycle(p) => {
                let n = steps(p).max(1);
                self.set_pick(p, (pick_of(n, sh.n(p)) + 1) % n);
            }
            Hit::Tab(v) => {
                self.ui.set_view(v);
                self.ui.set_page(0);
            }
            Hit::Sub(i) => self.ui.set_page(i),
            Hit::Voice(q, v) => self.press_voice(q, v),
            Hit::Ribbon => {
                sh.ribbon_x.set(along(&z, x, y));
                sh.ribbon_on.store(true, Relaxed);
            }
            Hit::Bend => self.touch_bend = along(&z, x, y) * 2.0 - 1.0,
            Hit::Presets => self.preset_req = true,
        }
        t
    }

    fn touch_move(&mut self, x: f32, y: f32) {
        let Some(t) = self.touch.as_ref() else { return };
        let (zone, sy, v0) = (t.zone, t.sy, t.v0);
        match zone.hit {
            Hit::Fader(p) | Hit::HFader(p) => self.sh.set(p, zone_value(&zone, x, y)),
            Hit::Knob(p) => self.sh.set(p, (v0 + (sy - y) / 170.0).clamp(0.0, 1.0)),
            Hit::Ribbon => self.sh.ribbon_x.set(along(&zone, x, y)),
            Hit::Bend => self.touch_bend = along(&zone, x, y) * 2.0 - 1.0,
            _ => {}
        }
    }

    fn touch_up(&mut self) {
        if let Some(t) = self.touch.take() {
            match t.zone.hit {
                Hit::Ribbon => self.sh.ribbon_on.store(false, Relaxed),
                Hit::Bend => self.touch_bend = 0.0,
                _ => {}
            }
        }
    }

    // ---- hands, pads and keys
    fn hands_and_keys(&mut self, input: &Input, kit_in: &Input, native: bool) {
        let sh = &self.sh;
        let peek = input.shoulders[0];
        let stick = if peek { [0.0, 0.0] } else { input.stick };
        let bend = (stick[0] + input.pitch_bend + self.touch_bend).clamp(-1.0, 1.0);
        sh.bend.set(bend);
        sh.wheel.set(input.mod_wheel.clamp(0.0, 1.0));
        let floor = |h: f32| if h < HAND_FLOOR { 0.0 } else { h.clamp(0.0, 1.0) };
        sh.hands[0].set(floor(input.hands[0]));
        sh.hands[1].set(floor(input.hands[1]));
        sh.push.set(stick[1].max(0.0).max(floor(input.hands[1])));
        sh.chan_at.set(input.aftertouch.clamp(0.0, 1.0));
        // pads: a strike takes its velocity from how hard the pad was first pressed; what comes after is key pressure
        let oct = self.octave();
        let mut vel = [0u8; 128];
        let mut press = [0u8; 128];
        for (k, v) in vel.iter_mut().enumerate() {
            *v = input.midi_keys.0[k];
        }
        for p in 0..16 {
            let down = native && kit_in.grid[p];
            let pr = if input.pad_strike(p) > 0.0 { input.pad_strike(p) } else { crate::app::SIM_PAD_PRESSURE };
            if down && self.pad_note[p].is_none() {
                self.pad_note[p] = Some(crate::apps::mi_kit::pad_note(p, oct));
                self.pad_vel[p] = ((0.3 + 0.93 * pr).clamp(0.25, 1.0) * 127.0) as u8;
                self.pad_hold[p] = 0.0;
            } else if !down && self.pad_note[p].is_some() {
                self.pad_note[p] = None;
            }
            if let Some(n) = self.pad_note[p] {
                let n = n as usize;
                vel[n] = vel[n].max(self.pad_vel[p]);
                // pressure beyond what the simulator reports for a plain press counts
                let at = ((pr - 0.62) / 0.38).clamp(0.0, 1.0);
                press[n] = press[n].max((at * 255.0) as u8);
            }
        }
        for n in 0..128 {
            sh.key_vel[n].store(vel[n], Relaxed);
            sh.key_press[n].store(press[n], Relaxed);
        }
    }

    fn focus(&self) -> Vec<(usize, u8)> {
        let ord = order();
        let Some(c2) = self.kit.knob2_control() else { return Vec::new() };
        if self.kit.layer() == Layer::Controls {
            return vec![(ord[c2], 2)];
        }
        match self.kit.cfg.hero.iter().find(|p| p[1] == c2) {
            Some(p) => vec![(ord[p[0]], 1), (ord[p[1]], 2)],
            None => vec![(ord[c2], 2)],
        }
    }

    fn paint(&mut self) -> Vec<u8> {
        let focus = self.focus();
        let status = if self.status_age < 2.5 { self.status.as_str() } else { "" };
        let f = Frame { sh: &self.sh, focus: &focus, voice: self.voice, secs: self.secs, status };
        self.ui.render(&f)
    }

    // ---- the wide canvas
    fn wide_ws(&self) -> Vec<crate::ui_kit::wide_kit::Wd<wide::Act>> {
        let focus = self.focus();
        let status = if self.status_age < 2.5 { self.status.as_str() } else { "" };
        wide::build(&wide::Model { sh: &self.sh, focus: &focus, voice: self.voice, status })
    }

    pub(crate) fn paint_wide(&mut self, view_x: i32) -> Vec<u8> {
        let focus = self.focus();
        let status = if self.status_age < 2.5 { self.status.as_str() } else { "" };
        let ws = wide::build(&wide::Model { sh: &self.sh, focus: &focus, voice: self.voice, status });
        let f = Frame { sh: &self.sh, focus: &focus, voice: self.voice, secs: self.secs, status };
        self.core.paint(&ws, view_x, &mut |c, r, id| wide::paint_custom(c, r, id, &f))
    }

    pub(crate) fn pointer_wide(&mut self, x: f32, y: f32, view_x: f32) -> bool {
        let ws = self.wide_ws();
        let (hit, out) = self.core.pointer_at(&ws, x, y, view_x);
        self.apply_wide(out);
        hit
    }

    fn apply_wide(&mut self, out: Out<wide::Act>) {
        let sh = Arc::clone(&self.sh);
        match out {
            Out::None => {}
            Out::Act(a) => match a {
                wide::Act::Presets => self.preset_req = true,
                wide::Act::Voice(q, v) => self.press_voice(q, v),
                wide::Act::Choice(p, i) => self.set_pick(p, i),
                wide::Act::Cycle(p) => {
                    let n = steps(p).max(1);
                    self.set_pick(p, (pick_of(n, sh.n(p)) + 1) % n);
                }
            },
            Out::Set { id, t, idx, first } => {
                let again = first && self.wide_tap.map(|(p, at)| p == id && self.secs - at < 0.45).unwrap_or(false);
                if first {
                    self.wide_tap = Some((id, self.secs));
                }
                if again {
                    sh.set(id, defs()[id].def);
                    self.wide_tap = None;
                } else {
                    let res = wide::res_of(id);
                    let v = if idx >= 0 && res > 1 { idx as f32 / (res - 1) as f32 } else { t };
                    sh.set(id, v.clamp(0.0, 1.0));
                }
            }
            Out::Touch { id, fx, phase, .. } => match id {
                wide::C_RIBBON => {
                    sh.ribbon_x.set(fx.clamp(0.0, 1.0));
                    sh.ribbon_on.store(phase != Phase::Up, Relaxed);
                }
                wide::C_BEND => self.touch_bend = if phase == Phase::Up { 0.0 } else { (fx * 2.0 - 1.0).clamp(-1.0, 1.0) },
                _ => {}
            },
        }
    }

    /// A control the hero dials moved: its panel comes into view (a finger on the screen has it there already).
    pub(crate) fn follow(&mut self, p: usize) {
        if self.wide_on && !self.core.dragging() {
            if let Some(panel) = self.panel_of(p) {
                self.core.want_panel(panel);
            }
        }
    }

    /// The panel a control's slider is on.
    fn panel_of(&self, p: usize) -> Option<usize> {
        self.wide_ws().iter().find_map(|w| match &w.kind {
            crate::ui_kit::wide_kit::Kind::Slider { id, .. } if *id == p && !w.fixed => Some(((w.r.x + 48) as f32 / 720.0).floor() as usize),
            _ => None,
        })
    }

    #[cfg(test)]
    pub(crate) fn take_focus_for_test(&mut self) -> Option<usize> {
        self.core.take_focus()
    }

    fn wide_hint(&self) -> &'static str {
        "PADS PLAY - SWIPE OR R1 FOR NEXT PANEL - HOLD A SLIDER FOR FINE - DOUBLE TAP RESETS"
    }

    fn own_rows(&self) -> usize {
        kit::settings_of(self).len()
    }

    fn layout_row(&self) -> crate::app::Setting {
        crate::app::Setting { label: "Layout".into(), value: if self.wide_on { "Wide".into() } else { "Classic".into() } }
    }

    fn held_line(&self) -> String {
        let mut v: Vec<String> = (0..128usize).filter(|n| self.sh.key_vel[*n].load(Relaxed) > 0).take(6).map(|n| note_name(n as u8)).collect();
        if v.is_empty() {
            v.push("--".into());
        }
        format!("{} voices  {}", self.sh.voices.load(Relaxed), v.join(" "))
    }

    fn hint_text(&self) -> &'static str {
        match self.ui.view {
            View::Play => "PADS PLAY - K1/K2 HERO DIALS - L1+STICK SET DIAL - R1 NEXT VIEW",
            View::Layer(_) => "PADS PLAY - D-PAD UP/DOWN PAGE - K1/K2 HERO DIALS - R1 NEXT VIEW",
            View::Global => "PADS PLAY - STICK BEND/BRILLIANCE - HANDS VIBRATO/BRILLIANCE - R1 NEXT VIEW",
        }
    }
}

// ---------------------------------------------------------------- the play kit's view of the controls

impl PlayHost for ColossusApp {
    fn kit_control_count(&self) -> usize {
        N_PARAMS
    }
    fn kit_label(&self, i: usize) -> String {
        defs()[order()[i]].label.clone()
    }
    fn kit_value(&self, i: usize) -> String {
        let p = order()[i];
        show(p, self.sh.n(p))
    }
    fn kit_norm(&self, i: usize) -> Option<f32> {
        Some(self.sh.n(order()[i]))
    }
    fn kit_stepped(&self, i: usize) -> bool {
        steps(order()[i]) > 0
    }
    fn kit_steps(&self, i: usize) -> usize {
        steps(order()[i])
    }
    fn kit_edit(&mut self, i: usize, delta: i32) {
        let p = order()[i];
        let n = self.sh.n(p);
        let s = steps(p);
        let v = if s > 1 {
            let k = (pick_idx_of(p, n) as i32 + delta.signum()).clamp(0, s as i32 - 1) as usize;
            k as f32 / (s - 1) as f32
        } else {
            n + delta as f32 * 0.02
        };
        self.sh.set(p, v);
    }
    fn kit_reset(&mut self, i: usize) {
        let p = order()[i];
        self.sh.set(p, defs()[p].def);
    }
    fn kit_set_norm(&mut self, i: usize, v: f32) {
        self.sh.set(order()[i], v);
    }
    fn kit_line(&self) -> String {
        self.held_line()
    }
    fn kit_pad_label(&self, _layer: u8, pad: usize) -> String {
        note_name(crate::apps::mi_kit::pad_note(pad, self.octave()))
    }
    fn kit_pad_color(&self, _layer: u8, pad: usize, held: bool) -> crate::led_output::PadColor {
        use crate::led_output::PadColor;
        if held {
            PadColor::Green
        } else if crate::apps::mi_kit::pad_note(pad, self.octave()) % 12 == 0 {
            PadColor::Blue
        } else {
            PadColor::Off
        }
    }
}

/// A fader's position from a touch: a vertical one runs bottom (0) to top (1).
fn zone_value(z: &Zone, x: f32, y: f32) -> f32 {
    let a = along(z, x, y);
    if matches!(z.hit, Hit::Fader(_)) { 1.0 - a } else { a }
}

/// The index a stepped control's position picks (a choice or a note).
fn pick_idx_of(p: usize, n: f32) -> usize {
    let s = steps(p);
    if s < 2 { 0 } else { (n.clamp(0.0, 1.0) * (s - 1) as f32).round() as usize }
}

impl App for ColossusApp {
    fn instrument_settings(&self) -> Vec<crate::app::Setting> {
        let mut rows = kit::settings_of(self);
        rows.push(self.layout_row());
        rows.extend(self.core.pan_rows());
        rows
    }
    fn instance_params(&self) -> Vec<Param> {
        let mut v = kit::params_of(self);
        let l = self.layout_row();
        v.push(Param { label: l.label, value: l.value, norm: None });
        v.extend(self.core.pan_params());
        v
    }
    fn restore_params(&mut self, saved: &[Param]) {
        kit::restore_in(self, saved);
        if let Some(l) = saved.iter().find(|p| p.label == "Layout") {
            self.wide_on = l.value != "Classic";
        }
        self.core.pan_restore(saved);
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        let own = self.own_rows();
        if index < own {
            kit::adjust_in(self, index, delta)
        } else if index == own {
            if delta != 0 {
                self.wide_on = !self.wide_on;
            }
        } else {
            self.core.pan_adjust(index - own - 1, delta);
        }
    }
    fn take_preset_request(&mut self) -> bool {
        std::mem::take(&mut self.preset_req)
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        (0..N_PARAMS).map(|i| (defs()[i].label.clone(), show(i, self.sh.n(i)), false)).collect()
    }
    fn slint_row_shapes(&self) -> Vec<crate::app::RowShape> {
        use crate::app::RowShape;
        (0..N_PARAMS)
            .map(|i| match defs()[i].kind {
                PKind::Pick(l) => RowShape::choice(pick_of(l.len(), self.sh.n(i)), l.len()),
                _ => RowShape::Slider(self.sh.n(i)),
            })
            .collect()
    }
    fn setting_shapes(&self) -> Vec<crate::app::RowShape> {
        let mut shapes = kit::setting_shapes_of(self);
        shapes.push(crate::app::RowShape::choice(self.wide_on as usize, 2));
        shapes.extend(self.core.pan_shapes());
        shapes
    }
    fn hint(&self) -> String {
        if self.wide_on { self.wide_hint().to_string() } else { self.hint_text().to_string() }
    }
    fn play_surface(&self) -> bool {
        true
    }
    fn wants_fullscreen(&self) -> bool {
        true
    }
    fn grid_mode_label(&self) -> Option<&'static str> {
        Some(self.kit.layer_label())
    }
    fn toggle_grid_mode(&mut self) {
        self.kit.next_layer();
    }
    fn grid_led_overlay(&self) -> [crate::led_output::PadColor; 16] {
        self.kit.led_overlay(self)
    }
    fn needs_background_audio(&self) -> bool {
        self.sh.voices.load(Relaxed) > 0 || self.sh.peak[0].get() > 0.0005 || self.sh.peak[1].get() > 0.0005
    }
    fn silence(&mut self) {
        let mut play = std::mem::take(&mut self.kit);
        play.release_all(self);
        self.kit = play;
        for n in 0..128 {
            self.sh.key_vel[n].store(0, Relaxed);
            self.sh.key_press[n].store(0, Relaxed);
        }
        self.pad_note = [None; 16];
        self.sh.ribbon_on.store(false, Relaxed);
        self.touch_bend = 0.0;
        self.sh.flush.store(true, Relaxed);
    }
    fn tick(&mut self, input: &Input) {
        self.secs += 1.0 / 60.0;
        self.status_age += 1.0 / 60.0;
        self.core.tick();
        if self.wide_on {
            // R1 and the D-pad move the canvas, the controls are all on it
            if input.shoulder_press[1] && !input.assign_open {
                self.core.next_panel(&wide::SPEC, true);
            }
            if input.navigation_steps != 0 && self.kit.knob2_control().is_none() {
                self.core.want_hop(input.navigation_steps);
            }
        } else {
            // R1 flips between the views here, not into a menu (the controls are all on the picture)
            if input.shoulder_press[1] && !input.assign_open {
                let v = self.ui.view.next();
                self.ui.set_view(v);
                self.ui.set_page(0);
                self.say(v.name());
            }
            if input.navigation_steps != 0 {
                if let View::Layer(_) = self.ui.view {
                    let p = (self.ui.page as i32 + input.navigation_steps.signum()).clamp(0, 3) as usize;
                    self.ui.set_page(p);
                }
            }
        }
        let before: Vec<f32> = (0..N_PARAMS).map(|i| self.sh.n(i)).collect();
        let mut kin = *input;
        kin.shoulder_press[1] = false;
        let mut play = std::mem::take(&mut self.kit);
        let step = play.tick(self, &kin);
        play.menu = false;
        self.kit = play;
        // a control the hero dials or the pads moved is named on screen, since it may be on another view
        let moved: Vec<usize> = (0..N_PARAMS).filter(|&i| (self.sh.n(i) - before[i]).abs() > 1e-5).collect();
        if let [p] = moved[..] {
            if self.touch.is_none() {
                let text = format!("{}  {}", defs()[p].label, show(p, self.sh.n(p)));
                self.say(text);
                self.follow(p);
            }
        }
        self.hands_and_keys(input, &step.input, step.native.is_some());
        self.prev_vals = (0..N_PARAMS).map(|i| self.sh.n(i)).collect();
    }
    fn draw(&mut self, fb: &mut FrameBuffer) {
        use crate::display::{HEIGHT, WIDTH};
        use embedded_graphics::pixelcolor::Rgb565;
        use embedded_graphics::prelude::*;
        let px = self.paint();
        let pixels = (0..HEIGHT as i32).flat_map(|y| (0..WIDTH as i32).map(move |x| (x, y))).map(|(x, y)| {
            let (sx, sy) = (x * PW as i32 / WIDTH as i32, y * PH as i32 / HEIGHT as i32);
            let i = ((sy * PW as i32 + sx) * 4) as usize;
            Pixel(Point::new(x, y), Rgb565::new(px[i] >> 3, px[i + 1] >> 2, px[i + 2] >> 3))
        });
        let _ = fb.draw_iter(pixels);
    }
    fn slint_extra(&mut self) -> SlintExtra {
        if self.wide_on {
            if let Some(f) = self.core.take_focus() {
                self.at = f;
            }
            let at = self.at;
            return match crate::ui_kit::pan::rest_picture(self, at) {
                Some(e) => SlintExtra::Screen(e),
                None => SlintExtra::None,
            };
        }
        let px = self.paint();
        SlintExtra::Screen(ScreenExtra { frame_rgba: px, width: PW as u32, height: PH as u32 })
    }
    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        if x < 0.0 || y < 0.0 {
            self.touch_up();
        } else if self.touch.is_none() {
            if let Some(z) = self.ui.hit(x, y) {
                let t = self.do_hit(z, x, y);
                self.touch = Some(t);
            }
        } else {
            self.touch_move(x, y);
        }
    }
    fn wide(&self) -> Option<&'static crate::ui_kit::pan::WideSpec> {
        self.wide_on.then_some(&wide::SPEC)
    }
    fn paint_window(&mut self, view_x: i32, _w: i32, _h: i32) -> Vec<u8> {
        self.paint_wide(view_x)
    }
    fn slint_pointer_wide(&mut self, x: f32, y: f32, view_x: f32) -> bool {
        self.pointer_wide(x, y, view_x)
    }
    fn focus_panel(&mut self) -> Option<usize> {
        self.core.take_focus()
    }
    fn take_panel_hop(&mut self) -> i32 {
        self.core.take_hop()
    }
    fn pan_settings(&self) -> crate::ui_kit::pan::PanSettings {
        self.core.pan
    }
    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        if self.taken {
            return None;
        }
        self.taken = true;
        let w = Wiring { modbus: Arc::clone(&self.modbus), src: self.src };
        Some(Box::new(Processor::new(Arc::clone(&self.sh), w)))
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(ColossusApp::new(ctx.get(), ctx.get(), ctx.get()))
}
