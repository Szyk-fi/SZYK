//! POMPLEMOUSE: one instrument that is a whole rack of French-touch sound makers. Twelve voice models (a three-oscillator
//! ladder bass, a chorus polysynth, a pad poly, a screaming dual-filter lead, a sub-heavy step bass, a duophonic cat, a
//! digital-oscillator keyboard with motion, a vocoder/formant voice, a pocket FM/string/drum/sample box, two analog drum
//! machines and a modelled piano), two of which can play at once (stack or split), a shared arpeggiator and 16-step
//! pattern sequencer, a tape echo, chorus/flanger/phaser, reverb, a tempo-synced "pump" ducker, a master filter sweep, a
//! limiter and eight scenes you can morph between.
//!
//! The models are inspired by the sound of the instruments in French 79's setup; every oscillator, filter, table, picture
//! and word here is original. See docs/POMPLEMOUSE.md for what each model approximates and what it does not.

pub mod dsp;
pub mod engine;
pub mod fx;
pub mod m_boom;
pub mod m_chorus;
pub mod m_cube;
pub mod m_duo;
pub mod m_keys;
pub mod m_ladder;
pub mod m_pad;
pub mod m_piano;
pub mod m_pocket;
pub mod m_scream;
pub mod m_voco;
pub mod model;
pub mod params;
pub mod scenes;
pub mod seq;
pub mod skin;
pub mod ui;
#[cfg(test)]
mod preset_tests;
#[cfg(test)]
mod tests;

use crate::app::{App, Input, Param, RowShape, ScreenExtra, SlintExtra};
use crate::apps::pedalboard::canvas::Canvas;
use crate::audio::AudioProcessor;
use crate::audio_bus::{AudioBus, NO_SOURCE};
use crate::clock::{Clock, Transport, TransportMode};
use crate::display::FrameBuffer;
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use engine::*;
use params::*;
use scenes::*;
use seq::*;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use ui::{Frame, Hit, StepOp, Ui, View, Zone};

pub const ID: &str = "pomplemouse";
pub const NAME: &str = "Pomplemouse";

struct Touch {
    zone: Zone,
    sy: f32,
    v0: f32,
    moved: bool,
}

struct Morph {
    from: Vec<f32>,
    to: Vec<f32>,
    t: f32,
    bars: f32,
    idx: usize,
}

pub struct PomplemouseApp {
    pub(crate) sh: Arc<Shared>,
    modbus: Arc<ModBus>,
    bus: Arc<AudioBus>,
    src: [usize; 5],
    taken: bool,
    pub(crate) ui: Ui,
    canvas: Canvas,
    pub(crate) scenes: Scenes,
    morph: Option<Morph>,
    armed: bool,
    status: String,
    status_age: f32,
    secs: f32,
    touch: Option<Touch>,
    prev_pad: [bool; 16],
    pad_note: [u8; 16],
    aud: Option<(u8, u32)>,
    save_dir: std::path::PathBuf,
    preset_req: bool,
    values: Vec<f32>,
}

fn save_dir() -> std::path::PathBuf {
    let root = std::env::var_os("PORTAMAX_SAVES_DIR").map(std::path::PathBuf::from).unwrap_or_else(|| std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/saves")));
    root.join(crate::util::instance::save_key(ID))
}

impl PomplemouseApp {
    pub fn new(modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>, clock: Arc<Clock>) -> Self {
        Self::with_dir(modbus, mixer, bus, clock, save_dir())
    }

    pub fn with_dir(modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>, clock: Arc<Clock>, dir: std::path::PathBuf) -> Self {
        let out = bus.register(NAME);
        let gain = mixer.register(NAME, &modbus);
        let transport = Arc::new(Transport::new(clock));
        let sh = Arc::new(Shared::new(&modbus, NAME, out, gain, transport));
        let src = OUT_NAMES.map(|n| modbus.declare_source(ID, n).expect("mod bus has room for Pomplemouse"));
        let mut app = PomplemouseApp {
            sh,
            modbus,
            bus,
            src,
            taken: false,
            ui: Ui::new(),
            canvas: Canvas::new(skin::PW, skin::PH),
            scenes: Scenes::new(),
            morph: None,
            armed: false,
            status: String::new(),
            status_age: 0.0,
            secs: 0.0,
            touch: None,
            prev_pad: [false; 16],
            pad_note: [0; 16],
            aud: None,
            save_dir: dir,
            preset_req: false,
            values: vec![0.0; N_PARAMS],
        };
        if let Ok(text) = std::fs::read_to_string(app.save_dir.join("scenes.json")) {
            app.scenes.from_json(&text);
        }
        app
    }

    pub fn shared(&self) -> Arc<Shared> {
        Arc::clone(&self.sh)
    }

    fn say(&mut self, s: impl Into<String>) {
        self.status = s.into();
        self.status_age = 0.0;
    }

    fn models(&self) -> [usize; 2] {
        self.sh.models()
    }

    /// The kind of control `p` as it stands.
    fn kind(&self, p: usize) -> PKind {
        kind_of(p, self.models())
    }

    fn save_scenes(&self) {
        let _ = std::fs::create_dir_all(&self.save_dir);
        let _ = std::fs::write(self.save_dir.join("scenes.json"), self.scenes.to_json());
    }

    // ---- scenes

    pub fn store_scene(&mut self, i: usize) {
        let snap = self.sh.snapshot();
        self.scenes.store(i, &snap);
        self.sh.set(SC_CUR, pick_norm(SCENES, i));
        self.save_scenes();
        self.say(format!("STORED SCENE {}", i + 1));
    }

    pub fn recall_scene(&mut self, i: usize) {
        let Some(sc) = self.scenes.get(i) else {
            self.say(format!("SCENE {} IS EMPTY", i + 1));
            return;
        };
        let bars = MORPH_BARS[pick_of(MORPH_T.len(), self.sh.n(SC_MORPH))];
        let to = sc.vals.clone();
        self.sh.set(SC_CUR, pick_norm(SCENES, i));
        if bars <= 0.0 {
            self.morph = None;
            self.apply(&to);
        } else {
            self.morph = Some(Morph { from: self.sh.snapshot(), to, t: 0.0, bars: bars as f32, idx: i });
        }
    }

    fn apply(&mut self, v: &[f32]) {
        for (i, x) in v.iter().enumerate().take(N_PARAMS) {
            if in_scene(i) {
                self.sh.vals[i].set(x.clamp(0.0, 1.0));
            }
        }
    }

    fn step_morph(&mut self, dt: f32) {
        let bpm = self.sh.transport.bpm();
        let Some(m) = self.morph.as_mut() else { return };
        m.t += morph_step(dt, bpm, m.bars);
        let t = m.t.min(1.0);
        let mut out = vec![0.0; N_PARAMS];
        blend(&m.from, &m.to, t, &mut out);
        let done = m.t >= 1.0;
        if done {
            out.copy_from_slice(&m.to);
        }
        if done {
            self.morph = None;
        }
        self.apply(&out);
    }

    /// Advances a morph by `secs` (for tests).
    pub fn morph_for(&mut self, secs: f32) {
        self.step_morph(secs);
    }

    // ---- editing

    fn reset_panel(&mut self, layer: usize) {
        let m = self.models()[layer];
        for s in 0..NP {
            self.sh.set(panel(layer, s), panel_default(m, s));
        }
    }

    pub fn pick_model(&mut self, layer: usize, model: usize) {
        let g = if layer == 0 { G_MODEL_A } else { G_MODEL_B };
        self.sh.set(g, pick_norm(N_MODELS, model));
        self.reset_panel(layer);
        if layer == 1 && self.sh.n(G_LAYERS) == 0.0 {
            self.sh.set(G_LAYERS, pick_norm(LAYER_MODES.len(), 1));
        }
    }

    fn audition(&mut self, note: u8) {
        self.aud = Some((note, 24));
    }

    fn audition_model(&mut self) {
        let m = self.models()[self.ui.edit];
        self.audition(if MODELS[m].arch == Arch::Drum { m_boom::LANE_NOTES[0] } else { 48 });
    }

    fn tap_param(&mut self, p: usize) {
        let kind = self.kind(p);
        let st = steps_k(kind);
        if st > 0 && st <= 12 {
            let cur = match kind {
                PKind::Pick(l) => pick_of(l.len(), self.sh.n(p)),
                _ => (real_k(kind, self.sh.n(p)) as i32 - lo_of(kind)) as usize,
            };
            let nx = (cur + 1) % st;
            self.sh.set(p, nx as f32 / (st - 1).max(1) as f32);
        }
    }

    fn nudge(&mut self, p: usize, d: i32, coarse: bool) {
        let kind = self.kind(p);
        let st = steps_k(kind);
        if st > 0 && st <= 40 {
            let cur = (self.sh.n(p) * (st - 1) as f32).round() as i32;
            let nx = (cur + d.signum()).clamp(0, st as i32 - 1);
            self.sh.set(p, nx as f32 / (st - 1).max(1) as f32);
        } else {
            self.sh.set(p, self.sh.n(p) + d as f32 * if coarse { 0.1 } else { 0.02 });
        }
    }

    fn step_value(&self, s: usize) -> Step {
        unpack_step(self.sh.n(PAT_NOTE + s), self.sh.n(PAT_FLAG + s))
    }

    fn put_step(&mut self, s: usize, st: Step) {
        self.sh.set(PAT_NOTE + s, norm_of(PKind::Note(0, 127), st.note as f32));
        self.sh.set(PAT_FLAG + s, pack_flags(&st));
    }

    fn step_op(&mut self, op: StepOp) {
        let s = self.ui.sel.min(15);
        let mut st = self.step_value(s);
        match op {
            StepOp::NoteDn => st.note = st.note.saturating_sub(1),
            StepOp::NoteUp => st.note = (st.note + 1).min(127),
            StepOp::OctDn => st.note = st.note.saturating_sub(12),
            StepOp::OctUp => st.note = (st.note + 12).min(127),
            StepOp::On => st.on = !st.on,
            StepOp::Accent => {
                st.accent = !st.accent;
                st.on = true;
            }
            StepOp::Slide => {
                st.slide = !st.slide;
                st.on = true;
            }
            StepOp::Tie => {
                st.tie = !st.tie;
                st.on = true;
            }
            StepOp::Ratchet => {
                st.ratchet = st.ratchet % 4 + 1;
                st.on = true;
            }
            StepOp::Clear => {
                st = Step { note: 36, on: false, accent: false, slide: false, tie: false, ratchet: 1 };
            }
        }
        if matches!(op, StepOp::NoteDn | StepOp::NoteUp | StepOp::OctDn | StepOp::OctUp) {
            st.on = true;
        }
        self.put_step(s, st);
        if st.on && !matches!(op, StepOp::Clear) {
            self.audition(st.note);
        }
    }

    fn toggle_bits(&mut self, p: usize, bit: usize) {
        let m = real_k(PKind::Bits(65535), self.sh.n(p)) as u32 ^ (1 << bit);
        self.sh.set(p, m as f32 / 65535.0);
    }

    fn do_hit(&mut self, z: Zone) -> Touch {
        let mut t = Touch { zone: z, sy: 0.0, v0: 0.0, moved: false };
        match z.hit {
            Hit::Tab(v) => {
                self.ui.view = v;
                self.ui.focus = 0;
            }
            Hit::Play => self.sh.transport.toggle(),
            Hit::Presets => self.preset_req = true,
            Hit::Tempo(d) => self.sh.transport.set_bpm((self.sh.transport.bpm() + d as f32).round().clamp(30.0, 300.0)),
            Hit::Edit(l) => {
                self.ui.edit = l;
                if l == 1 && self.sh.n(G_LAYERS) == 0.0 {
                    self.sh.set(G_LAYERS, pick_norm(LAYER_MODES.len(), 1));
                }
            }
            Hit::Model(i) => {
                self.pick_model(self.ui.edit, i);
                self.audition_model();
            }
            Hit::Knob(p) => {
                t.v0 = self.sh.n(p);
            }
            Hit::Sub(i) => {
                let ix = self.ui.sub_ix();
                self.ui.sub[ix] = i;
            }
            Hit::Step(i) => {
                if self.ui.sel == i {
                    self.step_op(StepOp::On);
                } else {
                    self.ui.sel = i;
                    let st = self.step_value(i);
                    if st.on {
                        self.audition(st.note);
                    }
                }
            }
            Hit::Lane(l, s) => {
                self.toggle_bits(DR_LANE + l, s);
                if real_k(PKind::Bits(65535), self.sh.n(DR_LANE + l)) as u32 >> s & 1 != 0 {
                    self.audition(m_boom::LANE_NOTES[l]);
                }
            }
            Hit::AccCell(s) => self.toggle_bits(DR_ACC, s),
            Hit::Op(op) => self.step_op(op),
            Hit::Scene(i) => {
                if self.armed {
                    self.store_scene(i);
                    self.armed = false;
                } else {
                    self.recall_scene(i);
                }
            }
            Hit::Store => self.armed = !self.armed,
            Hit::Panic => self.sh.flush.store(true, Ordering::Relaxed),
        }
        t
    }

    fn touch_down(&mut self, x: f32, y: f32) {
        let Some(z) = self.ui.hit(x, y) else {
            self.touch = None;
            return;
        };
        let mut t = self.do_hit(z);
        t.sy = y;
        self.touch = Some(t);
    }

    fn touch_move(&mut self, _x: f32, y: f32) {
        let Some(t) = self.touch.as_mut() else { return };
        if let Hit::Knob(p) = t.zone.hit {
            if (t.sy - y).abs() > 6.0 || t.moved {
                t.moved = true;
                let v = (t.v0 + (t.sy - y) / 170.0).clamp(0.0, 1.0);
                let st = steps_k(kind_of(p, self.sh.models()));
                self.sh.set(p, if st > 0 && st <= 40 { (v * (st - 1) as f32).round() / (st - 1).max(1) as f32 } else { v });
            }
        }
    }

    fn touch_up(&mut self) {
        if let Some(t) = self.touch.take() {
            if let Hit::Knob(p) = t.zone.hit {
                if !t.moved {
                    self.tap_param(p);
                }
            }
        }
    }

    fn pad_note_for(&self, k: usize) -> u8 {
        let m = self.models();
        let drums = |l: usize| MODELS[m[l]].arch == Arch::Drum;
        let only_drums = if self.sh.n(G_LAYERS) == 0.0 { drums(0) } else { drums(0) && drums(1) };
        if only_drums {
            m_boom::LANE_NOTES[k % 8]
        } else {
            (48 + k as i32).min(127) as u8
        }
    }

    // ---- menu rows

    /// (label, shown value, param index) of the settings list.
    fn menu(&self) -> Vec<(String, String, Option<usize>)> {
        let m = self.models();
        let eng = [0, 0];
        let mut v: Vec<(String, String, Option<usize>)> = vec![
            (crate::clock::TRANSPORT_LABEL.to_string(), self.sh.transport.mode().label().to_string(), None),
            ("Tempo".to_string(), format!("{:.1}", self.sh.transport.bpm()), None),
        ];
        for p in 0..PAT_NOTE {
            v.push((defs()[p].label.clone(), show(p, self.sh.n(p), m), Some(p)));
        }
        for l in 0..2 {
            for s in 0..MODELS[m[l]].spec.len().min(NP) {
                let p = panel(l, s);
                v.push((label_of(p, m, eng), show(p, self.sh.n(p), m), Some(p)));
            }
        }
        v
    }

    fn paint(&mut self) {
        self.sh.snapshot_into(&mut self.values);
        let mut used = [false; SCENES];
        let mut names: [String; SCENES] = Default::default();
        for i in 0..SCENES {
            if let Some(s) = self.scenes.get(i) {
                used[i] = true;
                let a = pick_of(N_MODELS, s.vals[G_MODEL_A]);
                let b = pick_of(N_MODELS, s.vals[G_MODEL_B]);
                names[i] = if pick_of(LAYER_MODES.len(), s.vals[G_LAYERS]) == 0 { MODELS[a].name.to_string() } else { format!("{} + {}", MODELS[a].short, MODELS[b].short) };
            }
        }
        let frame = Frame {
            sh: &self.sh,
            v: &self.values,
            secs: self.secs,
            bpm: self.sh.transport.bpm(),
            running: self.sh.transport.running(),
            used,
            names,
            morph: self.morph.as_ref().map(|m| (m.idx, m.t.min(1.0))),
            armed: self.armed,
            status: &self.status,
            preset: "",
        };
        self.ui.paint(&mut self.canvas, &frame);
    }
}

fn lo_of(kind: PKind) -> i32 {
    match kind {
        PKind::Note(lo, _) => lo as i32,
        PKind::Whole(lo, _) => lo,
        _ => 0,
    }
}

impl Shared {
    pub fn snapshot_into(&self, out: &mut Vec<f32>) {
        out.clear();
        out.extend(self.vals.iter().map(|v| v.get()));
    }
}

impl App for PomplemouseApp {
    fn instance_params(&self) -> Vec<Param> {
        let m = self.models();
        let mut v: Vec<Param> = (0..N_PARAMS).map(|i| Param { label: defs()[i].label.clone(), value: show(i, self.sh.n(i), m), norm: Some(self.sh.n(i)) }).collect();
        v.push(Param { label: crate::clock::TRANSPORT_LABEL.into(), value: self.sh.transport.mode().label().into(), norm: Some(self.sh.transport.mode().norm()) });
        v
    }
    fn restore_params(&mut self, saved: &[Param]) {
        if let Some(n) = saved.iter().find(|p| p.label == crate::clock::TRANSPORT_LABEL).and_then(|p| p.norm) {
            self.sh.transport.set_mode(TransportMode::from_norm(n));
        }
        for p in saved {
            if let (Some(i), Some(n)) = (defs().iter().position(|d| d.label == p.label), p.norm) {
                if in_scene(i) || i == SC_MORPH {
                    self.sh.set(i, n);
                }
            }
        }
        self.morph = None;
    }
    fn take_preset_request(&mut self) -> bool {
        std::mem::take(&mut self.preset_req)
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        self.menu().into_iter().map(|(l, v, _)| (l, v, false)).collect()
    }
    fn slint_row_shapes(&self) -> Vec<RowShape> {
        let m = self.models();
        self.menu()
            .into_iter()
            .map(|(label, _, p)| match p {
                None if label == "Tempo" => RowShape::Slider(((self.sh.transport.bpm() - 30.0) / 270.0).clamp(0.0, 1.0)),
                None => RowShape::choice(self.sh.transport.mode().index(), 2),
                Some(p) => match kind_of(p, m) {
                    PKind::Pick(l) => RowShape::choice(pick_of(l.len(), self.sh.n(p)), l.len()),
                    _ => RowShape::Slider(self.sh.n(p)),
                },
            })
            .collect()
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        let menu = self.menu();
        match menu.get(index) {
            Some((_, _, None)) if index == 0 => {
                let mode = self.sh.transport.mode().stepped(delta);
                self.sh.transport.set_mode(mode);
            }
            Some((_, _, None)) => self.sh.transport.set_bpm((self.sh.transport.bpm() + delta as f32).clamp(30.0, 300.0)),
            Some((_, _, Some(p))) => {
                let p = *p;
                self.nudge(p, delta, false);
                if p >= PANEL_A && false {
                    self.reset_panel(0);
                }
            }
            None => {}
        }
    }
    fn hint(&self) -> String {
        "PADS PLAY - K2 VALUE - K1 COARSE - DPAD FOCUS - R1 NEXT PAGE - L1 SUSTAIN".to_string()
    }
    fn play_surface(&self) -> bool {
        true
    }
    fn wants_fullscreen(&self) -> bool {
        true
    }
    fn needs_background_audio(&self) -> bool {
        self.sh.transport.running() || self.sh.peak[0].get().max(self.sh.peak[1].get()) > 0.001 || self.sh.voices.load(Ordering::Relaxed) > 0 || self.sh.audio_in.load(Ordering::Relaxed) != NO_SOURCE || self.sh.n(A_MODE) > 0.0 && self.sh.key_vel.iter().any(|k| k.load(Ordering::Relaxed) > 0)
    }
    fn running(&self) -> Option<bool> {
        Some(self.sh.transport.running())
    }
    fn transport_action(&self) -> Option<&'static str> {
        Some(if self.sh.transport.running() { "STOP" } else { "PLAY" })
    }
    fn toggle_running(&mut self) {
        self.sh.transport.toggle();
    }
    fn set_audio_input(&mut self, port: usize, source: Option<usize>) -> bool {
        if port != 0 {
            return false;
        }
        self.sh.audio_in.store(source.unwrap_or(NO_SOURCE), Ordering::Relaxed);
        true
    }
    fn silence(&mut self) {
        self.sh.flush.store(true, Ordering::Relaxed);
        for k in self.sh.key_vel.iter() {
            k.store(0, Ordering::Relaxed);
        }
        self.aud = None;
    }
    fn tick(&mut self, input: &Input) {
        let dt = 1.0 / 60.0;
        self.secs += dt;
        self.status_age += dt;
        if self.status_age > 3.5 {
            self.status.clear();
        }
        self.step_morph(dt);
        // keys: pads, the MIDI keyboard and an audition note
        let sh = Arc::clone(&self.sh);
        let mut vel = input.midi_keys.0;
        for k in 0..16 {
            let down = input.grid[k];
            if down && !self.prev_pad[k] {
                self.pad_note[k] = self.pad_note_for(k);
            }
            if down {
                let p = input.pad_pressure[k];
                let v = if p > 0.0 { (40.0 + p * 87.0) as u8 } else { 100 };
                let n = self.pad_note[k] as usize;
                vel[n] = vel[n].max(v.min(127));
            }
            self.prev_pad[k] = down;
        }
        if let Some((n, t)) = self.aud {
            vel[n as usize] = vel[n as usize].max(100);
            self.aud = if t > 1 { Some((n, t - 1)) } else { None };
        }
        for k in 0..128 {
            sh.key_vel[k].store(vel[k], Ordering::Relaxed);
        }
        sh.pedal.store(input.shoulders[0], Ordering::Relaxed);
        let bend = if input.pitch_bend.abs() > 0.001 { input.pitch_bend } else { input.stick[0] };
        sh.bend.set(bend.clamp(-1.0, 1.0));
        sh.wheel.set(input.mod_wheel.max(input.stick[1].max(0.0)).clamp(0.0, 1.0));
        // navigation and editing
        if input.shoulder_press[1] {
            self.ui.view = self.ui.view.next();
            self.ui.focus = 0;
        }
        if input.knob1_press {
            self.sh.transport.toggle();
        }
        if input.stick_click {
            self.ui.edit = 1 - self.ui.edit;
        }
        if input.navigation_steps != 0 {
            let n = self.ui.items.len().max(1) as i32;
            self.ui.focus = (self.ui.focus as i32 + input.navigation_steps.signum()).rem_euclid(n) as usize;
        }
        let focus = self.ui.items.get(self.ui.focus).copied();
        let delta = input.knob2 + input.knob1 * 5;
        if delta != 0 {
            match focus {
                Some(Hit::Knob(p)) => self.nudge(p, delta, input.knob1 != 0),
                Some(Hit::Edit(_)) => self.ui.edit = 1 - self.ui.edit,
                Some(Hit::Sub(i)) => {
                    let ix = self.ui.sub_ix();
                    let top = if self.ui.view == View::Seq { 1 } else { 2 };
                    self.ui.sub[ix] = (if delta > 0 { i + 1 } else { i.saturating_sub(1) }).min(top);
                }
                Some(Hit::Step(i)) => {
                    self.ui.sel = i;
                    self.step_op(if delta > 0 { StepOp::NoteUp } else { StepOp::NoteDn });
                }
                Some(Hit::Model(i)) => {
                    let n = (i as i32 + delta.signum()).rem_euclid(N_MODELS as i32) as usize;
                    self.pick_model(self.ui.edit, n);
                    self.audition_model();
                }
                Some(Hit::Scene(i)) => {
                    let n = (i as i32 + delta.signum()).rem_euclid(SCENES as i32) as usize;
                    if let Some(k) = self.ui.items.iter().position(|h| *h == Hit::Scene(n)) {
                        self.ui.focus = k;
                    }
                }
                _ => {}
            }
        }
        if input.knob2_press {
            match focus {
                Some(Hit::Knob(p)) => {
                    let d = if p >= PANEL_A {
                        let l = if p >= PANEL_B { 1 } else { 0 };
                        panel_default(self.models()[l], p - if l == 1 { PANEL_B } else { PANEL_A })
                    } else {
                        defs()[p].def
                    };
                    self.sh.set(p, d);
                }
                Some(h) => {
                    if let Some(z) = self.ui.zones.iter().find(|z| z.hit == h).copied() {
                        let _ = self.do_hit(z);
                    }
                }
                None => {}
            }
        }
    }
    fn draw(&mut self, fb: &mut FrameBuffer) {
        use crate::display::{HEIGHT, WIDTH};
        use embedded_graphics::pixelcolor::Rgb565;
        use embedded_graphics::prelude::*;
        self.paint();
        let c = &self.canvas;
        let px = (0..HEIGHT as i32).flat_map(|y| (0..WIDTH as i32).map(move |x| (x, y))).map(|(x, y)| {
            let (sx, sy) = (x * skin::PW as i32 / WIDTH as i32, y * skin::PH as i32 / HEIGHT as i32);
            let i = ((sy * c.w + sx) * 4) as usize;
            Pixel(Point::new(x, y), Rgb565::new(c.px[i] >> 3, c.px[i + 1] >> 2, c.px[i + 2] >> 3))
        });
        let _ = fb.draw_iter(px);
    }
    fn slint_extra(&mut self) -> SlintExtra {
        self.paint();
        SlintExtra::Screen(ScreenExtra { frame_rgba: self.canvas.px.clone(), width: skin::PW as u32, height: skin::PH as u32 })
    }
    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        if x < 0.0 || y < 0.0 {
            self.touch_up();
        } else if self.touch.is_none() {
            self.touch_down(x, y);
        } else {
            self.touch_move(x, y);
        }
    }
    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        if self.taken {
            return None;
        }
        self.taken = true;
        let w = Wiring { modbus: Arc::clone(&self.modbus), bus: Arc::clone(&self.bus), src: self.src };
        Some(Box::new(Processor::new(Arc::clone(&self.sh), w)))
    }
}

impl ui::Ui {
    pub fn sub_ix(&self) -> usize {
        View::ALL.iter().position(|v| *v == self.view).unwrap_or(0)
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(PomplemouseApp::new(ctx.get(), ctx.get(), ctx.get(), Clock::shared()))
}
