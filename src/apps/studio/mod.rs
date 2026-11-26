//! Studio: a small Ableton Live for the handheld. Clips in a session grid
//! (tracks x scenes) launched on the beat, note and audio tracks, a mixer with
//! two effect returns, an arrangement that records what you perform, clip
//! editors, automation, undo, projects on the SD card, and offline export.
//! See docs/STUDIO.md for the concepts, the data model and the controls.
//!
//! The pieces: `model` (the project, plain data), `engine` (the audio-thread
//! half, lock-free), `ctl` (the UI-thread controller), `persist` (files and
//! offline render), `ui`/`views` (the screen as data), and this file (the
//! `App`: input mapping and the audio processor).

#[allow(dead_code)]
pub mod ctl;
#[doc(hidden)]
pub mod device;
#[allow(dead_code)]
pub mod chain;
pub mod engine;
pub mod insert;
pub mod modsrc;
#[allow(dead_code)]
pub mod fx;
#[allow(dead_code)]
pub mod model;
#[allow(dead_code)]
pub mod persist;
#[allow(dead_code)]
pub mod queue;
#[allow(dead_code)]
pub mod ui;
#[allow(dead_code)]
pub mod views;
pub mod wide;

use crate::app::{App, DawExtra, Input, SlintExtra};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::clock::Clock;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::led_output::PadColor;
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::note_bus::NoteBus;
use crate::spleen_fonts::{SPLEEN_16X32, SPLEEN_6X12};
use crate::studio_link::StudioLink;
use crate::util::AtomicF32;
use ctl::Studio;
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use embedded_graphics::text::Text;
use engine::*;
use model::*;
use std::sync::{Arc, Mutex};
use ui::*;

const BG: Rgb565 = Rgb565::new(0, 0, 0);
const INK: Rgb565 = Rgb565::new(31, 63, 31);
const ACCENT: Rgb565 = Rgb565::new(31, 54, 17);
const DIM: Rgb565 = Rgb565::new(14, 28, 14);

/// Biggest block the processor hands the mono bus output (frames).
const MONO_MAX: usize = 8192;

/// L1 + SELECT. The device's D-pad centre and the keyboard's Enter arrive as `nav_select`;
/// a gamepad (the controller map's SELECT with L1 held) and the Reset binding arrive as
/// `knob2_press`, so all three count.
fn reset_gesture(input: &Input) -> bool {
    (input.shoulders[0] && input.nav_select) || input.knob2_press
}

pub struct StudioApp {
    st: Studio,
    ui: Ui,
    wave: views::WaveCache,
    link: Arc<StudioLink>,
    engine: Option<Engine>,
    bus_out: Arc<Mutex<Vec<f32>>>,
    mix_level: Arc<AtomicF32>,
    ext_mix_level: Arc<AtomicF32>,
    prev_pads: [bool; 16],
    prev_keys: [u8; 128],
    held_pads: [u8; 16],
    entered: bool,
    wide: wide::WideUi,
}

impl StudioApp {
    pub fn new(clock: Arc<Clock>, notes: Arc<NoteBus>, modbus: Arc<ModBus>, bus: Arc<AudioBus>, mixer_bus: Arc<MixerBus>, link: Arc<StudioLink>) -> Self {
        let (mix_level, ext_mix_level) = mixer_bus.register("Studio", &modbus);
        let bus_out = bus.register("Studio");
        bus_out.lock().unwrap().reserve(MONO_MAX);
        let elink = Link::new();
        let (mut st, outs) = Studio::new(Arc::clone(&elink), clock, notes, bus, Some(modbus));
        st.link_armed = Some(Arc::clone(&link));
        if !cfg!(test) {
            st.autosave = Some(persist::autosave_dir());
        }
        let engine = Engine::with_inboxes(elink, outs, st.notes.inboxes());
        Self { st, ui: Ui::new(), wave: views::WaveCache::default(), link, engine: Some(engine), bus_out, mix_level, ext_mix_level, prev_pads: [false; 16], wide: wide::WideUi::new(), prev_keys: [0; 128], held_pads: [0; 16], entered: false }
    }

    /// The Mixer (or anything else) armed apps by name: give each an audio track.
    fn follow_link(&mut self) {
        let armed = self.link.armed();
        for t in 0..TRACKS {
            let tr = &self.st.p.tracks[t];
            if tr.kind != TrackKind::Audio {
                continue;
            }
            if let Some(name) = tr.input.clone() {
                let want = armed.iter().any(|n| *n == name);
                if tr.arm != want {
                    self.st.set_arm(t, want);
                }
            }
        }
        for name in armed {
            if self.st.p.tracks.iter().any(|t| t.kind == TrackKind::Audio && t.input.as_deref() == Some(name.as_str())) {
                continue;
            }
            let free = (0..TRACKS).find(|&t| {
                let tr = &self.st.p.tracks[t];
                tr.kind == TrackKind::Audio && tr.input.is_none() && !tr.has_clips()
            });
            let free = free.or_else(|| {
                (0..TRACKS).find(|&t| {
                    let tr = &self.st.p.tracks[t];
                    tr.kind == TrackKind::Midi && tr.input.is_none() && !tr.has_clips() && !tr.arm
                })
            });
            if let Some(t) = free {
                if self.st.p.tracks[t].kind != TrackKind::Audio {
                    self.st.set_kind(t, TrackKind::Audio);
                }
                self.st.p.tracks[t].input = Some(name.clone());
                self.st.dirty = true;
                self.st.sync_inputs(t);
                self.st.set_arm(t, true);
                self.st.status = format!("Track {} records {name}", t + 1);
            }
        }
    }

    pub fn studio(&self) -> &Studio {
        &self.st
    }

    pub fn studio_mut(&mut self) -> &mut Studio {
        &mut self.st
    }

    pub fn ui_state(&self) -> &Ui {
        &self.ui
    }

    #[cfg(test)]
    pub fn cycle_layer_for_test(&mut self) {
        let n = self.layers().len() as u8;
        self.ui.layer = (self.ui.layer + 1) % n;
    }

    #[cfg(test)]
    pub fn layer_name_for_test(&self) -> &'static str {
        let l = self.layers();
        l[self.ui.layer as usize % l.len()]
    }

    #[cfg(test)]
    pub fn press_pad_for_test(&mut self, i: usize) {
        self.pad_press(i);
    }

    pub fn ui_and_studio(&mut self) -> (&mut Ui, &mut Studio) {
        (&mut self.ui, &mut self.st)
    }

    /// Tells the Mixer app whether the Studio is playing and recording (its light).
    fn publish_transport(&self) {
        let recording = self.st.arr_rec || (0..TRACKS).any(|t| (0..SCENES).any(|s| matches!(self.st.state(t, s), RECORDING | REC_QUEUED)));
        self.link.set_transport(self.st.clock.running(), recording);
    }

    /// The current frame: rebuilds the hot areas the pointer will hit next.
    pub fn frame(&mut self) -> DawExtra {
        let b = views::build(&self.st, &self.ui, &mut self.wave);
        self.ui.hot = b.hot;
        DawExtra { cells: b.cells, w: VW, h: VH }
    }

    /// A pointer event in panel units; `(-1, -1)` on release.
    pub fn pointer(&mut self, x: f32, y: f32) {
        if self.ui.hot.is_empty() {
            self.frame();
        }
        self.ui.pointer(&mut self.st, x, y);
    }

    fn layers(&self) -> &'static [&'static str] {
        match self.ui.view {
            View::Session => &["CLIPS", "SCENES", "PLAY", "SETUP"],
            View::Clip if self.selected_midi() => &["STEPS", "PLAY", "DEVICE", "AUTO", "PARAMS"],
            View::Clip => &["EDIT", "AUTO"],
            View::Mixer => &["ARM", "MUTE", "SOLO", "MON"],
            View::Arrange => &["EDIT"],
            View::File => &["FILES"],
        }
    }

    fn selected_midi(&self) -> bool {
        self.st.p.clip(self.st.sel.0, self.st.sel.1).is_some_and(|c| c.is_midi())
    }

    // ------------------------------------------------------------------ input

    fn pad_press(&mut self, i: usize) {
        let (row, col) = (i / 4, i % 4);
        let layer = self.ui.layer as usize % self.layers().len();
        match self.ui.view {
            View::Session => match layer {
                0 => {
                    let (t, s) = (self.ui.win.0 + col, self.ui.win.1 + row);
                    self.ui.act(&mut self.st, A::Slot(t as u8, s as u8));
                }
                1 => {
                    let a = match i {
                        0..=3 => A::Scene((self.ui.win.1 + i) as u8),
                        4..=7 => A::StopTrack((self.ui.win.0 + i - 4) as u8),
                        8 => A::Play,
                        9 => A::StopAll,
                        10 => A::Rec,
                        11 => A::Ovr,
                        12 => A::Page(0, -1),
                        13 => A::Page(0, 1),
                        14 => A::Page(-1, 0),
                        _ => A::Page(1, 0),
                    };
                    self.ui.act(&mut self.st, a);
                }
                2 => self.play_pad(i, 48),
                _ => {
                    // SETUP: the project's settings on the pads.
                    let a = [A::Sig(-1), A::Sig(1), A::SigUnit, A::CountIn, A::Swing(-1), A::Swing(1), A::Metro, A::Quant, A::Color(-1), A::Color(1), A::RecBars(-1), A::RecBars(1), A::Punch, A::PunchIn(1), A::PunchOut(1), A::Undo][i];
                    self.ui.act(&mut self.st, a);
                }
            },
            View::Clip => match self.ui.clip_page(self.selected_midi()) {
                ClipPage::Device => {
                    let top = self.ui.dev_top as u8;
                    let a = [A::DevSel(top), A::DevSel(top + 1), A::DevSel(top + 2), A::DevSel(top + 3), A::DevDial(-1), A::DevDial(1), A::DevStep(-1), A::DevStep(1), A::DevFollow, A::AutoRec, A::DevTop(-1), A::DevTop(1), A::ClipGo, A::ClipDup, A::Undo, A::Redo][i];
                    self.ui.act(&mut self.st, a);
                }
                ClipPage::Auto => {
                    let a = [A::AutoRec, A::AutoParam(-1), A::AutoParam(1), A::AutoClear, A::LanePreset(0), A::LanePreset(1), A::LanePreset(2), A::LanePreset(3), A::LanePreset(4), A::LanePreset(5), A::LaneSnap(1), A::LaneZoom(-1), A::LaneZoom(1), A::LaneAdd, A::LaneCurve, A::LaneDel][i];
                    self.ui.act(&mut self.st, a);
                }
                ClipPage::Edit => {
                    if self.selected_midi() {
                        if layer == 4 {
                            let a = [A::ClipLen(-1), A::ClipLen(1), A::NoteLen(-1), A::NoteLen(1), A::Vel(-1), A::Vel(1), A::Transpose(-12), A::Transpose(-1), A::Transpose(1), A::Transpose(12), A::Quantize, A::Double, A::Halve, A::Looping, A::Punch, A::ClipGo][i];
                            self.ui.act(&mut self.st, a);
                        } else if layer == 1 {
                            self.play_pad(i, self.ui.cur_pitch.saturating_sub(6).max(12));
                        } else {
                            let (t, s) = self.st.sel;
                            let beat = self.ui.roll_beat + i as f64 * 0.25;
                            let (key, len, vel) = (self.ui.cur_pitch, self.ui.note_len, self.ui.vel);
                            self.st.edit_clip(t, s, |c| c.as_midi_mut().is_some_and(|m| beat < m.len && m.toggle(beat, key, len.min(m.len - beat), vel)));
                        }
                    } else {
                        let a = [A::Trim(0), A::Trim(1), A::Trim(2), A::Trim(3), A::Gain(-1), A::Gain(1), A::Reverse, A::Warp, A::ClipLen(-1), A::ClipLen(1), A::Looping, A::ClipQ(1), A::ClipGo, A::ClipDup, A::ExpClip, A::ClipDel][i];
                        self.ui.act(&mut self.st, a);
                    }
                }
            },
            View::Mixer => {
                if i < 8 {
                    self.ui.act(&mut self.st, A::Sel(i as u8));
                } else {
                    let t = (i - 8) as u8;
                    let a = [A::Arm(t), A::Mute(t), A::Solo(t), A::Mon(t)][layer.min(3)];
                    self.ui.act(&mut self.st, a);
                }
            }
            View::Arrange => {
                if i == 4 {
                    // Pad 5 sets the loop region from the cursor.
                    let (a0, b0) = (self.ui.arr_cursor, self.st.p.loop_b.max(self.ui.arr_cursor + self.st.p.bar()));
                    self.st.set_loop_region(a0, b0);
                    return;
                }
                let a = [A::ArrRec, A::ArrPlay, A::ArrLoop, A::ArrHome, A::ArrSplit, A::ArrIns, A::ArrDup, A::ArrDel, A::ArrNudge(-1), A::ArrNudge(1), A::ArrZoom(-1), A::ArrZoom(1), A::ArrScroll(-1), A::ArrScroll(1), A::Undo, A::Redo][i];
                self.ui.act(&mut self.st, a);
            }
            View::File => {
                let a = [A::FileSave, A::FileSaveNew, A::FileLoad, A::FileNew, A::ExpMix, A::ExpStems, A::ExpClip, A::ExpMidi, A::Undo, A::Redo];
                if let Some(a) = a.get(i) {
                    self.ui.act(&mut self.st, *a);
                }
            }
        }
    }

    fn play_pad(&mut self, i: usize, base: u8) {
        let key = (base as usize + crate::pad_order::rank(i)).min(127) as u8;
        self.held_pads[i] = key;
        self.st.live_note(key, 100);
    }

    fn pad_release(&mut self, i: usize) {
        let k = std::mem::take(&mut self.held_pads[i]);
        if k != 0 {
            self.st.live_note(k, 0);
        }
    }

    fn dpad(&mut self, input: &Input) {
        let dy = input.navigation_steps;
        let dx = input.nav_x;
        if dy == 0 && dx == 0 {
            return;
        }
        if input.shoulders[0] {
            // L1 + arrows: the tempo dial and the launch grid.
            if dx != 0 {
                self.st.set_bpm(self.st.p.bpm + dx as f64);
            }
            if dy != 0 {
                self.st.step_quant(-dy.signum());
            }
            return;
        }
        match self.ui.view {
            View::Session => {
                let (t, s) = self.st.sel;
                self.st.sel = ((t as i32 + dx).clamp(0, TRACKS as i32 - 1) as usize, (s as i32 + dy).clamp(0, SCENES as i32 - 1) as usize);
                self.ui.follow_selection(&self.st);
            }
            View::Clip if self.ui.clip_page(self.selected_midi()) == ClipPage::Device => self.ui.dev_nav(&mut self.st, dx, dy),
            View::Clip if self.ui.clip_page(self.selected_midi()) == ClipPage::Auto => self.ui.lane_nudge(&mut self.st, dx, dy),
            View::Clip => {
                if self.selected_midi() {
                    let p = (self.ui.cur_pitch as i32 - dy).clamp(0, 127) as u8;
                    self.ui.cur_pitch = p;
                    if p > self.ui.top_pitch {
                        self.ui.top_pitch = p;
                    } else if p + (ROLL_ROWS as u8) <= self.ui.top_pitch {
                        self.ui.top_pitch = p + ROLL_ROWS as u8 - 1;
                    }
                    if dx != 0 {
                        self.ui.act(&mut self.st, A::RollBeat(dx.signum() as i8));
                    }
                } else {
                    if dy != 0 {
                        self.ui.act(&mut self.st, A::Gain(-dy.signum() as i8));
                    }
                    if dx != 0 {
                        self.ui.act(&mut self.st, A::Trim(if dx > 0 { 3 } else { 2 }));
                    }
                }
            }
            View::Mixer => {
                self.ui.mix_focus = (self.ui.mix_focus as i32 + dy).clamp(0, 3) as usize;
                // Level is on the STRIPS page, pan and the sends on SENDS: show the page the focus is on.
                self.ui.mix_page = if self.ui.mix_focus == 0 { 0 } else { 1 };
                if dx != 0 {
                    self.mix_adjust(dx as f32 * 0.04);
                }
            }
            View::Arrange => {
                let bar = self.st.p.bar();
                self.ui.arr_cursor = (self.ui.arr_cursor + dx as f64 * bar).max(0.0);
                let span = (ARR_W / self.ui.arr_ppb) as f64;
                if self.ui.arr_cursor < self.ui.arr_scroll {
                    self.ui.arr_scroll = self.ui.arr_cursor;
                } else if self.ui.arr_cursor > self.ui.arr_scroll + span - bar {
                    self.ui.arr_scroll = self.ui.arr_cursor - span + bar * 2.0;
                }
                let t = (self.st.sel.0 as i32 + dy).clamp(0, TRACKS as i32 - 1) as usize;
                self.st.sel.0 = t;
                // Only five of the eight lanes show at a time: scroll to the one the D-pad reached.
                self.ui.keep_track_in_view(t);
                self.ui.arr_sel = self.st.p.arr_at(t, self.ui.arr_cursor + 1e-6).map(|i| (t, i));
            }
            View::File => {
                let n = self.ui.projects.len();
                if n > 0 {
                    self.ui.file_sel = (self.ui.file_sel as i32 + dy).clamp(0, n as i32 - 1) as usize;
                    if self.ui.file_sel < self.ui.file_top {
                        self.ui.file_top = self.ui.file_sel;
                    } else if self.ui.file_sel >= self.ui.file_top + 7 {
                        self.ui.file_top = self.ui.file_sel - 6;
                    }
                }
            }
        }
    }

    /// Moves the focused mixer control of the selected track.
    fn mix_adjust(&mut self, d: f32) {
        let t = self.st.sel.0;
        let tr = &self.st.p.tracks[t];
        match self.ui.mix_focus {
            0 => self.st.set_vol(t, tr.vol + d * 1.25),
            1 => self.st.set_pan(t, tr.pan + d * 2.0),
            2 => self.st.set_send(t, 0, tr.send_a + d),
            _ => self.st.set_send(t, 1, tr.send_b + d),
        }
    }

    fn centre(&mut self) {
        match self.ui.view {
            View::Session => {
                let (t, s) = self.st.sel;
                self.ui.act(&mut self.st, A::Slot(t as u8, s as u8));
            }
            View::Clip => self.ui.act(&mut self.st, A::ClipGo),
            View::Mixer => {
                let t = self.st.sel.0 as u8;
                self.ui.act(&mut self.st, A::Arm(t));
            }
            View::Arrange => {
                if self.st.clock.running() {
                    self.st.stop();
                } else {
                    self.st.arr_play();
                }
            }
            View::File => self.ui.act(&mut self.st, A::FileLoad),
        }
    }

    /// L1 + SELECT: put the focused thing back to its default, or panic.
    fn reset(&mut self) {
        let t = self.st.sel.0;
        match self.ui.view {
            View::Mixer => match self.ui.mix_focus {
                0 => self.st.set_vol(t, 0.85),
                1 => self.st.set_pan(t, 0.0),
                2 => self.st.set_send(t, 0, 0.0),
                _ => self.st.set_send(t, 1, 0.0),
            },
            View::Clip => {
                self.ui.note_len = 0.25;
                self.ui.vel = 100;
            }
            _ => {
                self.st.stop_all();
                self.st.live_off();
                self.st.status = "Everything stopped".into();
            }
        }
    }

    fn handle(&mut self, input: &Input) {
        if self.ui.kb.is_some() {
            // The name keyboard owns the D-pad, SELECT and the pads until it closes.
            let cancel = reset_gesture(input);
            let press = input.knob1_press && !cancel;
            self.ui.kb_input(&mut self.st, input.nav_x, input.navigation_steps, press, cancel);
            for i in 0..16 {
                if !input.grid[i] && self.prev_pads[i] {
                    self.pad_release(i);
                }
            }
            self.prev_pads = input.grid;
            return;
        }
        if input.shoulder_press[1] {
            let d = if input.shoulders[0] { -1 } else { 1 };
            if !self.wide.on && d > 0 && self.ui.view == View::File {
                // past the last classic view: back to the wide canvas
                self.wide.on = true;
                self.wide.focus = Some(wide::P_LOOPS);
            } else if self.wide.on {
                // the wide canvas has no views to step through
            } else {
                let v = self.ui.view.step(d);
                self.ui.set_view(&mut self.st, v);
            }
        }
        if reset_gesture(input) {
            self.reset();
        } else if self.wide.on {
            self.wide_keys(input);
        } else if input.knob1_press {
            self.centre();
        }
        if !self.wide.on {
            self.dpad(input);
        }
        for i in 0..16 {
            let down = input.grid[i];
            if down && !self.prev_pads[i] {
                self.pad_press(i);
            } else if !down && self.prev_pads[i] {
                self.pad_release(i);
            }
        }
        self.prev_pads = input.grid;
        // A MIDI keyboard plays the armed (else selected) note track's instrument and records into it.
        for k in 0..128 {
            let v = input.midi_keys.0[k];
            if v != self.prev_keys[k] {
                self.st.live_note(k as u8, v);
            }
        }
        self.prev_keys = input.midi_keys.0;
        // The stick and the depth sensors are the dials: recorded into the clip when AUTO is on.
        if self.st.auto_rec {
            let (t, s) = self.st.sel;
            let id = self.st.auto_id.clone();
            let moved = input.hands.iter().any(|h| *h > 0.0) || input.stick != [0.0, 0.0];
            let val = match id.param {
                AutoParam::Mod(0) => Some(input.hands[0]),
                AutoParam::Mod(1) => Some(input.hands[1]),
                AutoParam::Mod(2) => Some((input.stick[0] + 1.0) * 0.5),
                AutoParam::Mod(_) => Some((input.stick[1] + 1.0) * 0.5),
                // An instrument's dial follows the first hand, else the stick's side-to-side.
                AutoParam::Dev => Some(if input.hands[0] > 0.0 { input.hands[0] } else { (input.stick[0] + 1.0) * 0.5 }),
                _ => None,
            };
            if let (Some(v), true) = (val, moved) {
                if id.param == AutoParam::Dev {
                    self.st.set_dial(t, s, &id.dev, v);
                } else {
                    self.st.record_lane(t, id.clone(), v);
                }
            }
            if input.stick[1].abs() > 0.2 {
                let tr = &self.st.p.tracks[t];
                match id.param {
                    AutoParam::Vol => self.st.set_vol(t, tr.vol + input.stick[1] * 0.02),
                    AutoParam::Pan => self.st.set_pan(t, tr.pan + input.stick[1] * 0.04),
                    AutoParam::SendA => self.st.set_send(t, 0, tr.send_a + input.stick[1] * 0.02),
                    AutoParam::SendB => self.st.set_send(t, 1, tr.send_b + input.stick[1] * 0.02),
                    _ => {}
                }
            }
        }
    }

    fn view_hint(&self) -> String {
        if self.ui.kb.is_some() {
            return "\u{2191}\u{2193}\u{25C0}\u{25B6} KEY \u{B7} SELECT TYPE \u{B7} L1+SELECT CANCEL".into();
        }
        match self.ui.view {
            View::Session => "\u{2191}\u{2193}\u{25C0}\u{25B6} CLIP \u{B7} SELECT LAUNCH \u{B7} R1 VIEW \u{B7} L1+\u{25C0}\u{25B6} TEMPO".into(),
            View::Clip => match self.ui.clip_page(self.selected_midi()) {
                ClipPage::Device => "\u{2191}\u{2193} DIAL \u{B7} \u{25C0}\u{25B6} VALUE \u{B7} PADS PICK \u{B7} SELECT LAUNCH \u{B7} R1 VIEW".into(),
                ClipPage::Auto => "\u{25C0}\u{25B6} POINT TIME \u{B7} \u{2191}\u{2193} VALUE \u{B7} PADS SHAPE \u{B7} SELECT LAUNCH \u{B7} R1 VIEW".into(),
                ClipPage::Edit if self.selected_midi() => "\u{2191}\u{2193} PITCH \u{B7} \u{25C0}\u{25B6} PAGE \u{B7} PADS ARE STEPS \u{B7} SELECT LAUNCH \u{B7} R1 VIEW".into(),
                ClipPage::Edit => "\u{2191}\u{2193} GAIN \u{B7} \u{25C0}\u{25B6} TRIM END \u{B7} PADS EDIT \u{B7} SELECT LAUNCH \u{B7} R1 VIEW".into(),
            },
            View::Mixer => "\u{2191}\u{2193} CONTROL \u{B7} \u{25C0}\u{25B6} VALUE \u{B7} PADS PICK TRACK \u{B7} SELECT ARM \u{B7} R1 VIEW".into(),
            View::Arrange => "\u{25C0}\u{25B6} CURSOR \u{B7} \u{2191}\u{2193} TRACK \u{B7} SELECT PLAY \u{B7} PADS EDIT \u{B7} R1 VIEW".into(),
            View::File => "\u{2191}\u{2193} PROJECT \u{B7} SELECT LOAD \u{B7} PADS SAVE AND EXPORT \u{B7} R1 VIEW".into(),
        }
    }

    fn lights(&self) -> [PadColor; 16] {
        let mut out = [PadColor::Off; 16];
        let layer = self.ui.layer as usize % self.layers().len();
        match (self.ui.view, layer) {
            (View::Session, 0) => {
                for i in 0..16 {
                    let (t, s) = (self.ui.win.0 + i % 4, self.ui.win.1 + i / 4);
                    out[i] = match self.st.state(t, s) {
                        PLAYING | STOP_QUEUED => PadColor::Green,
                        QUEUED => PadColor::Yellow,
                        RECORDING | REC_QUEUED => PadColor::Red,
                        STOPPED => PadColor::Blue,
                        _ => PadColor::Off,
                    };
                }
            }
            (View::Session, 1) => {
                for i in 0..4 {
                    out[i] = PadColor::Yellow;
                    out[4 + i] = PadColor::Blue;
                }
                out[8] = if self.st.clock.running() { PadColor::Green } else { PadColor::Off };
                out[9] = PadColor::Red;
                out[10] = if self.st.arr_rec { PadColor::Red } else { PadColor::Off };
            }
            (View::Session, 3) => out = [PadColor::Blue; 16],
            (View::Clip, 0) if self.selected_midi() => {
                if let Some(m) = self.st.p.clip(self.st.sel.0, self.st.sel.1).and_then(|c| c.as_midi()) {
                    for i in 0..16 {
                        if m.note_at(self.ui.roll_beat + i as f64 * 0.25, self.ui.cur_pitch).is_some() {
                            out[i] = PadColor::Green;
                        }
                    }
                }
            }
            (View::Clip, _) => match self.ui.clip_page(self.selected_midi()) {
                ClipPage::Device => {
                    for k in 0..4 {
                        out[k] = if self.ui.dev_top + k == self.ui.dev_sel { PadColor::Yellow } else { PadColor::Blue };
                    }
                    out[8] = if self.st.p.clip(self.st.sel.0, self.st.sel.1).is_some_and(|c| c.device.is_some()) { PadColor::Green } else { PadColor::Off };
                    out[9] = if self.st.auto_rec { PadColor::Red } else { PadColor::Off };
                }
                ClipPage::Auto => {
                    out[0] = if self.st.auto_rec { PadColor::Red } else { PadColor::Off };
                    for k in 4..10 {
                        out[k] = PadColor::Blue;
                    }
                    for k in 10..16 {
                        out[k] = PadColor::Yellow;
                    }
                }
                ClipPage::Edit => {}
            },
            (View::Mixer, l) => {
                for t in 0..TRACKS {
                    out[t] = if t == self.st.sel.0 { PadColor::Yellow } else { PadColor::Blue };
                    let tr = &self.st.p.tracks[t];
                    out[8 + t] = match l {
                        0 if tr.arm => PadColor::Red,
                        1 if tr.mute => PadColor::Yellow,
                        2 if tr.solo => PadColor::Blue,
                        3 if tr.monitor => PadColor::Green,
                        _ => PadColor::Off,
                    };
                }
            }
            _ => {}
        }
        out
    }
}

impl App for StudioApp {
    fn needs_background_audio(&self) -> bool {
        self.st.busy()
    }

    /// A hardware knob bank (or the Controls page) edits the selected track's mix and the transport.
    fn controller_settings(&self) -> Option<Vec<crate::app::Setting>> {
        let t = self.st.sel.0;
        let tr = &self.st.p.tracks[t];
        let clip = self.st.p.clip(self.st.sel.0, self.st.sel.1);
        let row = |l: &str, v: String| crate::app::Setting { label: l.into(), value: v };
        Some(vec![
            row("Track", format!("{} {}", t + 1, tr.name)),
            row("Volume", format!("{:.0}%", tr.vol / 1.25 * 100.0)),
            row("Pan", format!("{:+.0}", tr.pan * 100.0)),
            row("Send A", format!("{:.0}%", tr.send_a * 100.0)),
            row("Send B", format!("{:.0}%", tr.send_b * 100.0)),
            row("Tempo", format!("{:.1}", self.st.p.bpm)),
            row("Master", format!("{:.0}%", self.st.p.master / 1.25 * 100.0)),
            row("Quantize", self.st.p.quant.label().to_string()),
            row("Swing", if self.st.p.swing <= 50 { "off".to_string() } else { format!("{}%", self.st.p.swing) }),
            row("Reverb return", format!("{:.0}%", self.st.p.reverb_level * 100.0)),
            row("Reverb size", format!("{:.0}%", self.st.p.reverb_size * 100.0)),
            row("Delay return", format!("{:.0}%", self.st.p.delay_level * 100.0)),
            row("Delay time", format!("{} beat", self.st.p.delay_beats)),
            row("Delay feedback", format!("{:.0}%", self.st.p.delay_fb * 100.0)),
            row("Metronome", if self.st.p.metronome { "on" } else { "off" }.to_string()),
            row("Count-in", if self.st.p.count_in { "on" } else { "off" }.to_string()),
            row("Record length", if self.st.p.rec_bars == 0 { "free".to_string() } else { format!("{} bars", self.st.p.rec_bars) }),
            row("Arrangement loop", if self.st.p.loop_on { "on" } else { "off" }.to_string()),
            row("Beats per bar", self.st.p.sig_label()),
            row("Beat unit", format!("x/{}", self.st.p.beat_unit)),
            row("Track colour", format!("{}", tr.color + 1)),
            row("Clip length", clip.map(|c| format!("{:.0} bars", c.len_beats() / self.st.p.bar())).unwrap_or_else(|| "no clip".into())),
            row("Note length", ["1/16", "1/8", "1/4", "1/2", "1 bar"][NOTE_LENS.iter().position(|v| *v == self.ui.note_len).unwrap_or(0)].to_string()),
            row("Velocity", format!("{}", self.ui.vel)),
            row("Clip gain", clip.and_then(|c| c.as_audio()).map(|a| format!("{:+.0} dB", 20.0 * a.gain.max(1e-4).log10())).unwrap_or_else(|| "audio clip".into())),
            row("Trim start", clip.and_then(|c| c.as_audio()).map(|a| format!("{:.2} beats", a.start_b)).unwrap_or_else(|| "audio clip".into())),
            row("Trim end", clip.and_then(|c| c.as_audio()).map(|a| format!("{:.2} beats", a.end_b)).unwrap_or_else(|| "audio clip".into())),
            row("Transpose clip", if clip.is_some_and(|c| c.is_midi()) { "turn: semitones".to_string() } else { "note clip".to_string() }),
            row("Punch", if self.st.p.punch_on { "on" } else { "off" }.to_string()),
            row("Punch in", format!("beat {:.0}", self.st.p.punch_in)),
            row("Punch out", format!("beat {:.0}", self.st.p.punch_out)),
            row("Track name", format!("{}  (turn to rename)", tr.name)),
            row("Track kind", if tr.kind == crate::apps::studio::model::TrackKind::Midi { "notes" } else { "audio" }.to_string()),
            row(if tr.kind == crate::apps::studio::model::TrackKind::Audio { "Records from" } else { "Records notes from" },
                if tr.kind == crate::apps::studio::model::TrackKind::Audio { tr.input.clone() } else { tr.rec_from.clone() }.unwrap_or_else(|| "pick source".into())),
            row("Plays into", if tr.kind == crate::apps::studio::model::TrackKind::Midi { self.st.instrument_label(t) } else { "audio track".into() }),
            row("Reverse clip", clip.and_then(|c| c.as_audio()).map(|a| if a.reverse { "on" } else { "off" }.to_string()).unwrap_or_else(|| "audio clip".into())),
            row("Warp clip", clip.and_then(|c| c.as_audio()).map(|a| if a.warp { "on" } else { "off" }.to_string()).unwrap_or_else(|| "audio clip".into())),
            row("Clip quantise", clip.map(|c| c.quant.map(|q| q.label().to_string()).unwrap_or_else(|| "follow project".into())).unwrap_or_else(|| "no clip".into())),
        ].into_iter().chain(self.wide.pan.rows().into_iter().map(|(l, v)| crate::app::Setting { label: l.to_string(), value: v })).collect())
    }

    fn controller_adjust(&mut self, index: usize, delta: i32) {
        // the last four rows are the pan settings (CONTROL_CONTRACT 4.6)
        let own = self.controller_settings().map_or(0, |v| v.len()).saturating_sub(crate::ui_kit::pan::PAN_ROWS);
        if index >= own {
            self.wide.pan.adjust(index - own, delta);
            return;
        }
        let t = self.st.sel.0;
        let d = delta as f32 * 0.01;
        let tr = &self.st.p.tracks[t];
        match index {
            0 => {
                self.st.sel.0 = (t as i32 + delta.signum()).clamp(0, TRACKS as i32 - 1) as usize;
                self.ui.follow_selection(&self.st);
            }
            1 => self.st.set_vol(t, tr.vol + d * 1.25),
            2 => self.st.set_pan(t, tr.pan + d * 2.0),
            3 => self.st.set_send(t, 0, tr.send_a + d),
            4 => self.st.set_send(t, 1, tr.send_b + d),
            5 => self.st.set_bpm(self.st.p.bpm + delta as f64 * 0.5),
            6 => self.st.set_master(self.st.p.master + d * 1.25),
            7 => self.st.step_quant(delta.signum()),
            8 => self.st.set_swing(self.st.p.swing as i32 + delta.signum()),
            9 => self.st.set_fx(0, self.st.p.reverb_level + d),
            10 => self.st.set_fx(1, self.st.p.reverb_size + d),
            11 => self.st.set_fx(2, self.st.p.delay_level + d),
            12 => self.st.set_fx(3, ui::delay_fraction(self.st.p.delay_beats + delta.signum() as f64 * 0.25) ),
            13 => self.st.set_fx(4, self.st.p.delay_fb / 0.95 + d),
            14 => self.st.toggle_metronome(),
            15 => self.st.toggle_count_in(),
            16 => self.st.step_rec_bars(delta.signum()),
            17 => self.st.toggle_loop(),
            n => {
                let s = delta.signum() as i8;
                let a = match n {
                    18 => A::Sig(s),
                    19 => A::SigUnit,
                    20 => A::Color(s),
                    21 => A::ClipLen(s),
                    22 => A::NoteLen(s),
                    23 => A::Vel(s),
                    24 => A::Gain(s),
                    25 => A::Trim(if s > 0 { 1 } else { 0 }),
                    26 => A::Trim(if s > 0 { 3 } else { 2 }),
                    27 => A::Transpose(s),
                    28 => A::Punch,
                    29 => A::PunchIn(s),
                    30 => A::PunchOut(s),
                    31 => A::Rename,
                    32 => A::KindToggle,
                    33 => A::InputStep(s),
                    34 => A::InstStep(s),
                    35 => A::Reverse,
                    36 => A::Warp,
                    _ => A::ClipQ(s),
                };
                self.ui.act(&mut self.st, a);
            }
        }
    }

    fn controller_select(&mut self, index: usize) {
        let own = self.controller_settings().map_or(0, |v| v.len()).saturating_sub(crate::ui_kit::pan::PAN_ROWS);
        if index >= own {
            self.wide.pan.reset(index - own);
            return;
        }
        if (1..=4).contains(&index) {
            self.ui.mix_focus = index - 1;
            self.ui.mix_page = if self.ui.mix_focus == 0 { 0 } else { 1 };
        }
    }

    fn play_surface(&self) -> bool {
        true
    }

    fn owns_shoulders(&self) -> bool {
        true
    }

    fn hint(&self) -> String {
        if self.wide.on {
            self.wide_hint()
        } else {
            self.view_hint()
        }
    }

    fn on_enter(&mut self) {
        self.entered = true;
        self.st.follow_live_route();
        // The Projects app asked for a project: open it.
        if let Some(name) = take_requested_project() {
            self.st.load_project(&name);
        }
        self.ui.projects = self.st.project_list();
    }

    fn on_exit(&mut self) {
        self.entered = false;
        self.st.live_off();
        self.held_pads = [0; 16];
        self.ui.pointer(&mut self.st, -1.0, -1.0);
    }

    fn on_performance_blur(&mut self) {
        self.st.live_off();
        self.held_pads = [0; 16];
    }

    fn grid_mode_label(&self) -> Option<&'static str> {
        let l = self.layers();
        Some(l[self.ui.layer as usize % l.len()])
    }

    fn toggle_grid_mode(&mut self) {
        let n = self.layers().len() as u8;
        self.ui.layer = (self.ui.layer + 1) % n;
    }

    fn grid_led_overlay(&self) -> [PadColor; 16] {
        self.lights()
    }

    fn running(&self) -> Option<bool> {
        Some(self.st.clock.running())
    }

    fn transport_action(&self) -> Option<&'static str> {
        Some(if self.st.clock.running() { "STOP" } else { "PLAY" })
    }

    fn toggle_running(&mut self) {
        self.st.toggle_play();
    }

    fn background_tick(&mut self) {
        self.st.pump();
        self.follow_link();
        self.publish_transport();
    }

    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        self.pointer(x, y);
    }

    fn slint_extra(&mut self) -> SlintExtra {
        if self.wide.on {
            // The rest picture: the canvas at rest on a panel with the shell's edge strips and slider drawn on it.
            if let Some(f) = self.wide.focus.take() {
                self.wide.at = f;
            }
            let at = self.wide.at;
            return match crate::ui_kit::pan::rest_picture(self, at) {
                Some(e) => SlintExtra::Screen(e),
                None => SlintExtra::None,
            };
        }
        SlintExtra::Daw(self.frame())
    }

    fn wide(&self) -> Option<&'static crate::ui_kit::pan::WideSpec> {
        self.wide.on.then_some(&wide::SPEC)
    }
    fn paint_window(&mut self, view_x: i32, _w: i32, _h: i32) -> Vec<u8> {
        self.paint_at(view_x)
    }
    fn slint_pointer_wide(&mut self, x: f32, y: f32, view_x: f32) -> bool {
        self.pointer_at(x, y, view_x)
    }
    fn focus_panel(&mut self) -> Option<usize> {
        self.wide.focus.take()
    }
    fn take_panel_hop(&mut self) -> i32 {
        std::mem::take(&mut self.wide.hop)
    }
    fn wide_modal(&self) -> bool {
        self.wide.sheet != wide::Sheet::None
    }
    fn pan_settings(&self) -> crate::ui_kit::pan::PanSettings {
        self.wide.pan
    }

    fn tick(&mut self, input: &Input) {
        self.st.pump();
        self.follow_link();
        self.ui.tick(&mut self.st);
        self.handle(input);
        self.wide_tick();
        self.publish_transport();
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        let eng = self.engine.take()?;
        Some(Box::new(StudioProcessor {
            eng,
            clock: Arc::clone(&self.st.clock),
            bus_out: Arc::clone(&self.bus_out),
            mix_level: Arc::clone(&self.mix_level),
            ext_mix_level: Arc::clone(&self.ext_mix_level),
            mono: vec![0.0; MONO_MAX],
        }))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        Rectangle::new(Point::new(0, 0), Size::new(WIDTH as u32, HEIGHT as u32)).into_styled(PrimitiveStyle::with_fill(BG)).draw(fb).ok();
        Text::new("Studio", Point::new(16, 30), MonoTextStyle::new(&SPLEEN_16X32, INK)).draw(fb).ok();
        let dim = MonoTextStyle::new(&SPLEEN_6X12, DIM);
        let ink = MonoTextStyle::new(&SPLEEN_6X12, ACCENT);
        Text::new(&format!("{}  {:.1} BPM  {}", self.ui.view.label(), self.st.p.bpm, if self.st.clock.running() { "PLAYING" } else { "STOPPED" }), Point::new(16, 52), ink).draw(fb).ok();
        for t in 0..TRACKS {
            let y = 70 + t as i32 * 28;
            let c = if t == self.st.sel.0 { ACCENT } else { DIM };
            Text::new(&format!("T{} {}", t + 1, self.st.p.tracks[t].name), Point::new(16, y + 12), MonoTextStyle::new(&SPLEEN_6X12, c)).draw(fb).ok();
            for s in 0..8 {
                let x = 150 + s as i32 * 40;
                let fill = match self.st.state(t, s) {
                    PLAYING | STOP_QUEUED => ACCENT,
                    RECORDING | REC_QUEUED => Rgb565::new(31, 10, 6),
                    QUEUED => Rgb565::new(20, 40, 10),
                    STOPPED => DIM,
                    _ => Rgb565::new(3, 6, 3),
                };
                Rectangle::new(Point::new(x, y), Size::new(36, 20)).into_styled(PrimitiveStyle::with_fill(fill)).draw(fb).ok();
            }
        }
        Text::new(&self.st.status, Point::new(16, 337), dim).draw(fb).ok();
    }
}

struct StudioProcessor {
    eng: Engine,
    clock: Arc<Clock>,
    bus_out: Arc<Mutex<Vec<f32>>>,
    mix_level: Arc<AtomicF32>,
    ext_mix_level: Arc<AtomicF32>,
    mono: Vec<f32>,
}

impl AudioProcessor for StudioProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        let ch = channels.max(1);
        let frames = buffer.len() / ch;
        let snap0 = self.clock.snap();
        let mix = (self.mix_level.get() + self.ext_mix_level.get()).clamp(0.0, 2.0);
        let mut done = 0;
        while done < frames {
            let n = (frames - done).min(MAXB);
            let mut snap = snap0;
            if snap.running {
                snap.beat += done as f64 * snap.beats_per_sample(sample_rate);
            }
            self.eng.block(&snap, sample_rate, n);
            for k in 0..n {
                let (l, r) = (self.eng.out_l[k] * mix, self.eng.out_r[k] * mix);
                let at = (done + k) * ch;
                buffer[at] += l;
                if ch > 1 {
                    buffer[at + 1] += r;
                }
                if done + k < self.mono.len() {
                    self.mono[done + k] = (l + r) * 0.5;
                }
            }
            done += n;
        }
        if let Ok(mut out) = self.bus_out.try_lock() {
            out.clear();
            out.extend_from_slice(&self.mono[..frames.min(self.mono.len())]);
        }
    }
}

/// The Projects app asks Studio to open a project: the name waits here until Studio is entered.
#[cfg(not(test))]
static REQUESTED_PROJECT: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
/// In tests every test has its own slot (each runs on its own thread): a request made by a Projects test must not be
/// taken by a Studio that another test enters at the same moment (it loaded the wrong project and moved its routes).
#[cfg(test)]
thread_local! {
    static REQUESTED_PROJECT: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// Asks Studio to load the project `name` (a folder `name.studio` on the card) the next time it is entered.
pub fn request_project(name: &str) {
    #[cfg(not(test))]
    {
        *REQUESTED_PROJECT.lock().unwrap_or_else(|e| e.into_inner()) = Some(name.to_string());
    }
    #[cfg(test)]
    REQUESTED_PROJECT.with(|r| *r.borrow_mut() = Some(name.to_string()));
}

/// Takes the pending project request, if any (Studio does this when it is entered).
pub fn take_requested_project() -> Option<String> {
    #[cfg(not(test))]
    {
        REQUESTED_PROJECT.lock().unwrap_or_else(|e| e.into_inner()).take()
    }
    #[cfg(test)]
    REQUESTED_PROJECT.with(|r| r.borrow_mut().take())
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn crate::app::App> {
    Box::new(StudioApp::new(Clock::shared(), ctx.get(), ctx.get(), ctx.get(), ctx.get(), ctx.get()))
}

#[cfg(test)]
pub(crate) mod tests;

#[cfg(test)]
mod audit_tests;

#[cfg(test)]
mod wide_tests;
