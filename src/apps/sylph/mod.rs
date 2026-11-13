//! SYLPH: a singing synthesizer. Type or pick syllables, give them notes, and the app sings them in a synthetic
//! voice made entirely by its own vocal-tract model (see `engine.rs`): no recorded voice, no voicebank. It sings
//! phrases from its library by itself, locked to the project clock, and it can be played live from the pads, a MIDI
//! keyboard, or any other app's notes over the note bus.
//!
//! Pads: SING plays notes (each pad a note of the scale) on the chosen syllable; SYL picks the syllable
//! (16 per page, the Syllable dial turns the page). Mode: Mono (one legato voice), Poly (4 voices), Lyric (poly, and
//! each new note takes the next syllable of the phrase, so the phrase's words are sung at your pitches).
mod engine;
mod phonemes;
mod songs;
#[cfg(test)]
mod preset_tests;
#[cfg(test)]
mod tests;

use crate::app::play_kit::{KitConfig, Layer, PlayHost, PlayKit, Routes, Throw};
use crate::app::{App, Input};
use crate::audio::AudioProcessor;
use crate::clock::Clock;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::note_bus::{NoteBus, NoteInbox, NoteInboxRef, NoteView};
use crate::paramlist::ParamList;
use crate::spleen_fonts::{SPLEEN_16X32, SPLEEN_6X12, SPLEEN_8X16};
use crate::util::AtomicF32;
use embedded_graphics::mono_font::{MonoFont, MonoTextStyle};
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{Circle, PrimitiveStyle, Rectangle};
use embedded_graphics::text::Text;
use engine::{Engine, Params, TYPES};
use phonemes::{parse, syllable_names, Syl};
use songs::Phrase;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::Arc;

pub(crate) const NCTL: usize = 16;
const LABELS: [&str; NCTL] = [
    "Voice", "Gender", "Breath", "Tension", "Vib Depth", "Vib Rate", "Vib Delay", "Glide", "Bright", "Consonant", "Choir", "Snap", "Mode", "Phrase", "Syllable", "Key",
];
const C_VOICE: usize = 0;
const C_MODE: usize = 12;
const C_PHRASE: usize = 13;
const C_SYL: usize = 14;
const C_KEY: usize = 15;
const MODES: [&str; 3] = ["Mono", "Poly", "Lyric"];
const KEY_RANGE: i32 = 12;
/// The pad scale (major), in semitones above the base note, over 16 pads.
const SCALE: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
const BASE_NOTE: i32 = 60;

fn pad_note(rank: usize) -> i32 {
    BASE_NOTE + 12 * (rank / 7) as i32 + SCALE[rank % 7]
}

fn note_name(n: i32) -> String {
    const N: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    format!("{}{}", N[n.rem_euclid(12) as usize], n.div_euclid(12) - 1)
}

/// Everything the UI thread and the audio thread share.
pub(crate) struct Shared {
    pub ctl: [AtomicF32; NCTL],
    /// What the voice shows: first two formants, level, phoneme, pitch (as MIDI note), peak out.
    pub f1: AtomicF32,
    pub f2: AtomicF32,
    pub level: AtomicF32,
    pub phoneme: AtomicU32,
    pub pitch: AtomicF32,
    pub peak: AtomicF32,
    /// Index of the phrase note last sung (usize::MAX = none), and the playhead in beats.
    pub cur: AtomicUsize,
    pub beat: AtomicF32,
}

fn defaults(syl_default: usize, syl_n: usize) -> [f32; NCTL] {
    let mut d = [0.5, 0.5, 0.2, 0.5, 0.4, 0.4, 0.3, 0.1, 0.5, 0.35, 0.0, 0.0, 0.5, 0.0, 0.0, 0.5];
    d[C_SYL] = syl_default as f32 / (syl_n.max(2) - 1) as f32;
    d[C_VOICE] = 0.0;
    d
}

pub struct SylphApp {
    shared: Arc<Shared>,
    live: Arc<NoteInbox>,
    inbox: Option<Arc<NoteInboxRef>>,
    clock: Arc<Clock>,
    nav_speed: Arc<AtomicF32>,
    jacks: crate::modbus::ModuleJacks,
    kit: PlayKit,
    list: ParamList,
    phrases: Arc<Vec<Phrase>>,
    syls: Arc<Vec<(String, Syl)>>,
    defaults: [f32; NCTL],
    pads: [bool; 16],
    keys_prev: [u8; 128],
    layer: u8,
    trail: Vec<(f32, f32)>,
    frame: u32,
}

fn kit_config() -> KitConfig {
    KitConfig {
        app_id: "sylph",
        layers: vec![Layer::Native(0, "SING"), Layer::Native(1, "SYL"), Layer::Throws, Layer::Controls, Layer::Moments],
        hero: vec![[0, 1], [2, 3], [4, 5], [6, 7], [8, 9], [10, 11]],
        browse: Some(C_PHRASE),
        routes: Routes { stick_x: Some(1), stick_y: Some(3), hand_l: Some(4), hand_r: Some(8) },
        throws: vec![
            Throw { control: 10, to: 1.0, label: "CHOIR" },
            Throw { control: 11, to: 1.0, label: "SNAP" },
            Throw { control: 2, to: 1.0, label: "WHISPER" },
            Throw { control: 4, to: 1.0, label: "VIBRATO" },
            Throw { control: 1, to: 1.0, label: "CHIPMUNK" },
            Throw { control: 1, to: 0.0, label: "GIANT" },
        ],
        midi_to_pads: false,
        own_expression: false,
    }
}

impl SylphApp {
    pub fn new(bus: Option<Arc<NoteBus>>, clock: Arc<Clock>, nav_speed: Arc<AtomicF32>, modbus: Arc<crate::modbus::ModBus>) -> Self {
        let names = syllable_names();
        let syls: Vec<(String, Syl)> = names.iter().map(|(n, l)| (n.clone(), parse(n, *l))).collect();
        let la = syls.iter().position(|(n, _)| n == "la").unwrap_or(0);
        let d = defaults(la, syls.len());
        let shared = Arc::new(Shared {
            ctl: std::array::from_fn(|i| AtomicF32::new(d[i])),
            f1: AtomicF32::new(500.0),
            f2: AtomicF32::new(1500.0),
            level: AtomicF32::new(0.0),
            phoneme: AtomicU32::new(0),
            pitch: AtomicF32::new(60.0),
            peak: AtomicF32::new(0.0),
            cur: AtomicUsize::new(usize::MAX),
            beat: AtomicF32::new(0.0),
        });
        let inbox = bus.and_then(|b| b.register_instrument("sylph", "SYLPH"));
        SylphApp {
            shared,
            live: Arc::new(NoteInbox::default()),
            inbox,
            clock,
            nav_speed,
            jacks: crate::modbus::ModuleJacks::register(&modbus, "SYLPH", crate::modbus::jack::ALL),
            kit: PlayKit::new(kit_config(), !cfg!(test)),
            list: ParamList::new(),
            phrases: Arc::new(songs::library()),
            syls: Arc::new(syls),
            defaults: d,
            pads: [false; 16],
            keys_prev: [0; 128],
            layer: 0,
            trail: Vec::new(),
            frame: 0,
        }
    }

    fn steps(&self, i: usize) -> usize {
        match i {
            C_VOICE => TYPES.len(),
            C_MODE => MODES.len(),
            C_PHRASE => self.phrases.len() + 1,
            C_SYL => self.syls.len(),
            C_KEY => (KEY_RANGE * 2 + 1) as usize,
            _ => 0,
        }
    }

    fn norm(&self, i: usize) -> f32 {
        self.shared.ctl[i].get().clamp(0.0, 1.0)
    }

    fn step_of(&self, i: usize) -> usize {
        let n = self.steps(i);
        (self.norm(i) * (n.max(1) - 1) as f32).round() as usize
    }

    pub(crate) fn set_ctl(&self, i: usize, v: f32) {
        let v = v.clamp(0.0, 1.0);
        let n = self.steps(i);
        let v = if n > 1 { (v * (n - 1) as f32).round() / (n - 1) as f32 } else { v };
        self.shared.ctl[i].set(v);
    }

    fn syl_index(&self) -> usize {
        self.step_of(C_SYL).min(self.syls.len() - 1)
    }

    fn value_text(&self, i: usize) -> String {
        let n = self.norm(i);
        match i {
            C_VOICE => TYPES[self.step_of(i)].name.into(),
            C_MODE => MODES[self.step_of(i)].into(),
            C_PHRASE => match self.step_of(i) {
                0 => "Off".into(),
                k => self.phrases[k - 1].name.into(),
            },
            C_SYL => self.syls[self.syl_index()].0.clone(),
            C_KEY => format!("{:+} st", self.step_of(i) as i32 - KEY_RANGE),
            1 => format!("{:+.0}", (n - 0.5) * 200.0),
            5 => format!("{:.1} Hz", 3.5 + n * 5.0),
            6 => format!("{:.2} s", n * 0.8),
            7 => format!("{:.0} ms", glide_s(n) * 1000.0),
            9 => format!("{:.0}%", (0.5 + n * 1.5) * 100.0),
            _ => format!("{:.0}%", n * 100.0),
        }
    }

    #[cfg(test)]
    pub(crate) fn params(&self) -> Params {
        params_from(&|i| self.shared.ctl[i].get())
    }

    fn syl_page_label(&self, rank: usize) -> String {
        let idx = (self.syl_index() / 16) * 16 + rank;
        self.syls.get(idx).map(|(n, _)| n.clone()).unwrap_or_default()
    }

    fn visible_rows(&self) -> Vec<(String, String)> {
        (0..NCTL).map(|i| (LABELS[i].to_string(), self.value_text(i))).collect()
    }
}

pub(crate) fn glide_s(n: f32) -> f32 {
    0.005 + n * n * 0.4
}

pub(crate) fn params_from(get: &dyn Fn(usize) -> f32) -> Params {
    let g = |i: usize| get(i).clamp(0.0, 1.0);
    Params {
        vtype: (g(C_VOICE) * (TYPES.len() - 1) as f32).round() as usize,
        gender: g(1),
        breath: g(2),
        tension: g(3),
        vib_depth: g(4),
        vib_rate: 3.5 + g(5) * 5.0,
        vib_delay: g(6) * 0.8,
        glide: glide_s(g(7)),
        bright: g(8),
        consonant: 0.5 + g(9) * 1.5,
        choir: g(10),
        snap: g(11),
        mono: g(C_MODE) < 0.25,
        transpose: 0,
    }
}

impl PlayHost for SylphApp {
    fn kit_pads_play(&self, _layer: u8) -> bool {
        true
    }
    fn kit_control_count(&self) -> usize {
        NCTL
    }
    fn kit_label(&self, i: usize) -> String {
        LABELS[i % NCTL].into()
    }
    fn kit_value(&self, i: usize) -> String {
        self.value_text(i % NCTL)
    }
    fn kit_norm(&self, i: usize) -> Option<f32> {
        Some(self.norm(i % NCTL))
    }
    fn kit_stepped(&self, i: usize) -> bool {
        self.steps(i % NCTL) > 0
    }
    fn kit_steps(&self, i: usize) -> usize {
        let n = self.steps(i % NCTL);
        if (2..=24).contains(&n) { n } else { 0 }
    }
    fn kit_edit(&mut self, i: usize, delta: i32) {
        let i = i % NCTL;
        let n = self.steps(i);
        if n > 1 {
            let k = (self.step_of(i) as i32 + delta).clamp(0, n as i32 - 1);
            self.set_ctl(i, k as f32 / (n - 1) as f32);
        } else {
            self.set_ctl(i, self.norm(i) + delta as f32 * 0.02);
        }
    }
    fn kit_reset(&mut self, i: usize) {
        let i = i % NCTL;
        self.set_ctl(i, self.defaults[i]);
    }
    fn kit_set_norm(&mut self, i: usize, v: f32) {
        self.set_ctl(i % NCTL, v);
    }
    fn kit_line(&self) -> String {
        let p = self.shared.cur.load(Ordering::Relaxed);
        let ph = self.step_of(C_PHRASE);
        if ph > 0 {
            let name = self.phrases[ph - 1].name;
            match self.phrases[ph - 1].notes.get(p) {
                Some(n) => format!("{name}: {}", n.text),
                None => name.to_string(),
            }
        } else {
            format!("{} {}", TYPES[self.step_of(C_VOICE)].name, self.syls[self.syl_index()].0)
        }
    }
    fn kit_pad_label(&self, layer: u8, pad: usize) -> String {
        let rank = crate::app::play_kit::pad_rank(pad);
        if layer == 1 { self.syl_page_label(rank) } else { note_name(pad_note(rank)) }
    }
    fn kit_pad_color(&self, layer: u8, pad: usize, held: bool) -> crate::led_output::PadColor {
        use crate::led_output::PadColor;
        let rank = crate::app::play_kit::pad_rank(pad);
        if held {
            PadColor::Green
        } else if layer == 1 {
            if (self.syl_index() / 16) * 16 + rank == self.syl_index() { PadColor::Blue } else { PadColor::Off }
        } else if rank % 7 == 0 {
            PadColor::Blue
        } else {
            PadColor::Off
        }
    }
}

impl App for SylphApp {
    fn supports_pad_lock(&self) -> bool {
        true
    }
    fn play_surface(&self) -> bool {
        true
    }
    fn instrument_settings(&self) -> Vec<crate::app::Setting> {
        crate::app::play_kit::settings_of(self)
    }
    fn setting_shapes(&self) -> Vec<crate::app::RowShape> {
        crate::app::play_kit::setting_shapes_of(self)
    }
    fn instance_params(&self) -> Vec<crate::app::Param> {
        crate::app::play_kit::params_of(self)
    }
    fn restore_params(&mut self, saved: &[crate::app::Param]) {
        crate::app::play_kit::restore_in(self, saved)
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        crate::app::play_kit::adjust_in(self, index, delta)
    }
    fn play_column(&self) -> Option<crate::app::PlayColumn> {
        (!self.kit.menu).then(|| self.kit.column(self))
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
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        self.visible_rows().into_iter().enumerate().map(|(i, (a, b))| (a, b, i == self.list.selected)).collect()
    }
    fn slint_row_shapes(&self) -> Vec<crate::app::RowShape> {
        crate::app::play_kit::shapes_of(self, &self.slint_rows())
    }
    fn slint_selected(&self) -> usize {
        self.list.selected
    }

    fn slint_extra(&mut self) -> crate::app::SlintExtra {
        let sh = &self.shared;
        let ph = self.step_of(C_PHRASE);
        let cur = sh.cur.load(Ordering::Relaxed);
        let (mut lyrics, mut cur_i) = (Vec::new(), -1i32);
        let (mut nx, mut ny, mut nw) = (Vec::new(), Vec::new(), Vec::new());
        let mut cur_note = -1;
        if ph > 0 {
            let phrase = &self.phrases[ph - 1];
            let n = phrase.notes.len();
            let show = 9usize.min(n);
            let first = if cur == usize::MAX { 0 } else { cur.saturating_sub(show / 2).min(n - show) };
            for i in first..first + show {
                lyrics.push(phrase.notes[i].text.clone());
            }
            if cur != usize::MAX {
                cur_i = cur as i32 - first as i32;
                cur_note = cur as i32;
            }
            let lo = phrase.notes.iter().map(|n| n.midi).min().unwrap_or(60);
            let hi = phrase.notes.iter().map(|n| n.midi).max().unwrap_or(72).max(lo + 5);
            for note in &phrase.notes {
                nx.push(note.start / phrase.beats);
                nw.push(note.len / phrase.beats);
                ny.push(1.0 - (note.midi - lo) as f32 / (hi - lo) as f32);
            }
        } else {
            let idx = self.syl_index();
            let first = idx.saturating_sub(4).min(self.syls.len().saturating_sub(9));
            for i in first..(first + 9).min(self.syls.len()) {
                lyrics.push(self.syls[i].0.clone());
            }
            cur_i = (idx - first) as i32;
        }
        let ph_name = phonemes::PHS.get(sh.phoneme.load(Ordering::Relaxed) as usize).map(|p| p.sym).unwrap_or("-");
        crate::app::SlintExtra::Sylph(crate::app::SylphExtra {
            title: format!("{} / {}", TYPES[self.step_of(C_VOICE)].name, if ph > 0 { self.phrases[ph - 1].name } else { "play" }),
            lyrics,
            cur: cur_i,
            note_x: nx,
            note_y: ny,
            note_w: nw,
            cur_note,
            playhead: if ph > 0 { sh.beat.get() / self.phrases[ph - 1].beats } else { 0.0 },
            f1: ((sh.f1.get() - 200.0) / 800.0).clamp(0.0, 1.0),
            f2: ((sh.f2.get() - 700.0) / 2300.0).clamp(0.0, 1.0),
            level: sh.level.get().clamp(0.0, 1.0),
            phoneme: ph_name.to_string(),
            pitch: note_name(sh.pitch.get().round() as i32),
            line: self.kit_line(),
        })
    }

    fn silence(&mut self) {
        self.live.clear();
        self.pads = [false; 16];
    }

    fn tick(&mut self, input: &Input) {
        let mut play = std::mem::take(&mut self.kit);
        let step = play.tick(self, input);
        self.kit = play;
        let input = &step.input;
        if step.menu {
            let n = NCTL;
            self.list.navigate_input(input, n, self.nav_speed.get() as i32);
            let sel = self.list.selected.min(n - 1);
            if input.knob2 != 0 {
                self.kit_edit(sel, input.knob2);
            }
            if input.knob2_press {
                self.kit_reset(sel);
            }
        }
        // Pads: the native layer plays notes (SING) or picks the syllable (SYL).
        let layer = step.native;
        let mut want = [false; 16];
        if layer.is_some() && !step.menu {
            want = input.grid;
        }
        let which = layer.unwrap_or(self.layer);
        if layer.is_some() {
            self.layer = which;
        }
        for pad in 0..16 {
            if want[pad] == self.pads[pad] {
                continue;
            }
            let rank = crate::app::play_kit::pad_rank(pad);
            if self.layer == 1 {
                if want[pad] {
                    let idx = ((self.syl_index() / 16) * 16 + rank).min(self.syls.len() - 1);
                    self.set_ctl(C_SYL, idx as f32 / (self.syls.len() - 1) as f32);
                    self.live.note_on(BASE_NOTE as u8, 100);
                } else {
                    self.live.note_off(BASE_NOTE as u8);
                }
            } else {
                let n = pad_note(rank).clamp(0, 127) as u8;
                if want[pad] {
                    let vel = (input.pad_pressure[pad].clamp(0.0, 1.0) * 60.0) as u8 + 64;
                    self.live.note_on(n, vel);
                } else {
                    self.live.note_off(n);
                }
            }
            self.pads[pad] = want[pad];
        }
        // A MIDI keyboard sings its own pitches.
        for n in 0..128 {
            let v = input.midi_keys.0[n];
            if v != self.keys_prev[n] {
                if v > 0 {
                    self.live.note_on(n as u8, v);
                } else {
                    self.live.note_off(n as u8);
                }
                self.keys_prev[n] = v;
            }
        }
        // Pitch bend and the mod wheel: bend scoops the Glide, the wheel opens the vibrato.
        if input.mod_wheel > 0.0 {
            let d = self.norm(4).max(input.mod_wheel.clamp(0.0, 1.0));
            self.shared.ctl[4].set(d);
        }
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        Some(Box::new(SylphProcessor::new(Arc::clone(&self.shared), Arc::clone(&self.live), self.inbox.take(), Arc::clone(&self.clock), Arc::clone(&self.phrases), Arc::clone(&self.syls), self.jacks.clone())))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        self.frame = self.frame.wrapping_add(1);
        let (f1, f2) = (self.shared.f1.get().clamp(200.0, 1000.0), self.shared.f2.get().clamp(700.0, 3000.0));
        let dx = 12.0 + 190.0 - 8.0 - ((f2 - 700.0) / 2300.0) * 174.0;
        let dy = 246.0 + 8.0 + ((f1 - 200.0) / 800.0) * 88.0;
        if self.shared.level.get() > 0.05 {
            self.trail.push((dx, dy));
            if self.trail.len() > 24 {
                self.trail.remove(0);
            }
        } else if !self.trail.is_empty() {
            self.trail.remove(0);
        }
        draw_screen(self, fb);
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Audio

pub(crate) struct SylphProcessor {
    shared: Arc<Shared>,
    live: Arc<NoteInbox>,
    inbox: Option<Arc<NoteInboxRef>>,
    clock: Arc<Clock>,
    phrases: Arc<Vec<Phrase>>,
    syls: Arc<Vec<(String, Syl)>>,
    jacks: crate::modbus::ModuleJacks,
    eng: Engine,
    sr: f32,
    live_view: NoteView,
    bus_view: NoteView,
    live_strikes: [u8; 128],
    bus_strikes: [u8; 128],
    live_keys: [u8; 128],
    bus_keys: [u8; 128],
    phrase: usize,
    pb: f64,
    epoch: u64,
    lyric_i: usize,
    cl: Vec<f32>,
    cr: Vec<f32>,
    pos: usize,
    lfo: [f32; 3],
    sl: [f32; 32],
    sr_buf: [f32; 32],
}

const CH_LEN: usize = 4096;

impl SylphProcessor {
    pub(crate) fn new(shared: Arc<Shared>, live: Arc<NoteInbox>, inbox: Option<Arc<NoteInboxRef>>, clock: Arc<Clock>, phrases: Arc<Vec<Phrase>>, syls: Arc<Vec<(String, Syl)>>, jacks: crate::modbus::ModuleJacks) -> Self {
        SylphProcessor {
            jacks,
            shared,
            live,
            inbox,
            clock,
            phrases,
            syls,
            eng: Engine::new(48_000.0),
            sr: 48_000.0,
            live_view: NoteView::default(),
            bus_view: NoteView::default(),
            live_strikes: [0; 128],
            bus_strikes: [0; 128],
            live_keys: [0; 128],
            bus_keys: [0; 128],
            phrase: 0,
            pb: 0.0,
            epoch: 0,
            lyric_i: 0,
            cl: vec![0.0; CH_LEN],
            cr: vec![0.0; CH_LEN],
            pos: 0,
            lfo: [0.0, 1.3, 2.9],
            sl: [0.0; 32],
            sr_buf: [0.0; 32],
        }
    }

    fn current_syl(&self, p: &Params) -> Syl {
        let idx = (self.shared.ctl[C_SYL].get() * (self.syls.len() - 1) as f32).round() as usize;
        let _ = p;
        self.syls[idx.min(self.syls.len() - 1)].1.clone()
    }

    fn live_notes(&mut self, p: &Params, mode: usize) {
        self.live.poll(&mut self.live_view);
        if let Some(ib) = self.inbox.clone() {
            ib.poll(&mut self.bus_view);
        }
        for src in 0..2 {
            for n in 0..128usize {
                let (view, strikes, keys) = if src == 0 { (&self.live_view, &mut self.live_strikes, &mut self.live_keys) } else { (&self.bus_view, &mut self.bus_strikes, &mut self.bus_keys) };
                let (vk, vs) = (view.keys[n], view.strikes[n]);
                let struck = vs != strikes[n];
                let was = keys[n];
                strikes[n] = vs;
                keys[n] = vk;
                if struck && vk > 0 {
                    let vel = vk as f32 / 127.0;
                    let ph = (self.shared.ctl[C_PHRASE].get() * self.phrases.len() as f32).round() as usize;
                    let syl = if mode == 2 && ph > 0 {
                        let notes = &self.phrases[ph - 1].notes;
                        let k = self.lyric_i % notes.len().max(1);
                        self.lyric_i += 1;
                        self.shared.cur.store(k, Ordering::Relaxed);
                        notes[k].syl.clone()
                    } else {
                        self.current_syl(p)
                    };
                    self.eng.note_on(n as i32, vel, &syl, None, 0, p);
                } else if vk == 0 && was > 0 {
                    self.eng.note_off(n as i32);
                }
            }
        }
    }
}

impl AudioProcessor for SylphProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        if (sample_rate - self.sr).abs() > 1.0 {
            self.sr = sample_rate;
            self.eng.set_sample_rate(sample_rate);
        }
        let ch = channels.max(1);
        let frames = buffer.len() / ch;
        let mut p = params_from(&|i| self.shared.ctl[i].get());
        let semis = self.jacks.semitones();
        p.transpose = semis.round() as i32;
        let mode = (self.shared.ctl[C_MODE].get() * 2.0).round() as usize;
        let ph = (self.shared.ctl[C_PHRASE].get() * self.phrases.len() as f32).round() as usize;
        let key = (self.shared.ctl[C_KEY].get() * (KEY_RANGE * 2) as f32).round() as i32 - KEY_RANGE;
        if ph != self.phrase {
            self.phrase = ph;
            self.pb = 0.0;
            self.lyric_i = 0;
            self.eng.all_off();
            self.shared.cur.store(usize::MAX, Ordering::Relaxed);
        }
        self.live_notes(&p, mode);
        if self.jacks.poll_trig() {
            let syl = self.current_syl(&p);
            self.eng.note_on(60, 0.9, &syl, Some(0.35), 0, &p);
        }
        let snap = self.clock.snap();
        let bpm = snap.bpm.clamp(30.0, 300.0) as f64;
        let bps = bpm / 60.0 / self.sr as f64;
        if ph > 0 && snap.running {
            if snap.epoch != self.epoch {
                self.epoch = snap.epoch;
            }
            self.pb = snap.beat;
        }
        let mut done = 0;
        while done < frames {
            let n = 32.min(frames - done);
            if ph > 0 {
                let phrase = &self.phrases[ph - 1];
                let len = phrase.beats as f64;
                let b0 = self.pb.rem_euclid(len);
                let b1 = b0 + n as f64 * bps;
                for (k, note) in phrase.notes.iter().enumerate() {
                    let s = note.start as f64;
                    if (s >= b0 && s < b1) || (b1 > len && s + len >= b0 && s + len < b1) {
                        let secs = (note.len as f64 / bps / self.sr as f64) as f32 * 0.92;
                        self.eng.note_on(note.midi + key + p.transpose, 0.85, &note.syl, Some(secs.max(0.05)), note.flags, &p);
                        self.shared.cur.store(k, Ordering::Relaxed);
                    }
                }
                self.pb += n as f64 * bps;
            }
            self.sl[..n].fill(0.0);
            self.sr_buf[..n].fill(0.0);
            self.eng.render(&mut self.sl[..n], &mut self.sr_buf[..n], &p);
            for i in 0..n {
                let (mut l, mut r) = (self.sl[i], self.sr_buf[i]);
                if p.choir > 0.01 {
                    self.cl[self.pos] = l;
                    self.cr[self.pos] = r;
                    let (mut wl, mut wr) = (0.0, 0.0);
                    for k in 0..3 {
                        self.lfo[k] = (self.lfo[k] + [0.31, 0.43, 0.57][k] * std::f32::consts::TAU / self.sr) % std::f32::consts::TAU;
                        let d = ([0.015, 0.022, 0.029][k] + 0.0015 * self.lfo[k].sin()) * self.sr;
                        let rp = (self.pos as f32 + CH_LEN as f32 - d) % CH_LEN as f32;
                        let i0 = rp as usize % CH_LEN;
                        let fr = rp.fract();
                        let i1 = (i0 + 1) % CH_LEN;
                        let a = self.cl[i0] * (1.0 - fr) + self.cl[i1] * fr;
                        let b = self.cr[i0] * (1.0 - fr) + self.cr[i1] * fr;
                        if k == 1 {
                            wl += b;
                            wr += a;
                        } else {
                            wl += a;
                            wr += b;
                        }
                    }
                    l += wl * p.choir * 0.4;
                    r += wr * p.choir * 0.4;
                    self.pos = (self.pos + 1) % CH_LEN;
                }
                let (l, r) = (l.tanh(), r.tanh());
                let o = (done + i) * ch;
                if ch == 1 {
                    buffer[o] = 0.5 * (l + r);
                } else {
                    buffer[o] = l;
                    buffer[o + 1] = r;
                    for c in 2..ch {
                        buffer[o + c] = 0.0;
                    }
                }
            }
            done += n;
        }
        self.jacks.apply_level(buffer, ch);
        let peak = buffer.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        self.shared.peak.set(peak);
        self.shared.f1.set(self.eng.viz_f1);
        self.shared.f2.set(self.eng.viz_f2);
        self.shared.level.set(self.eng.viz_env);
        self.shared.phoneme.store(self.eng.viz_ph as u32, Ordering::Relaxed);
        self.shared.pitch.set(self.eng.viz_note);
        self.shared.beat.set(if ph > 0 { (self.pb.rem_euclid(self.phrases[ph - 1].beats as f64)) as f32 } else { 0.0 });
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Screen

fn rgb(r: u8, g: u8, b: u8) -> Rgb565 {
    Rgb565::new(r >> 3, g >> 2, b >> 3)
}

fn mixc(a: (u8, u8, u8), b: (u8, u8, u8), t: f32) -> Rgb565 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t.clamp(0.0, 1.0)) as u8;
    rgb(m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}

const BG: (u8, u8, u8) = (14, 10, 30);
const PANEL: (u8, u8, u8) = (26, 20, 52);
const INK: (u8, u8, u8) = (236, 228, 255);
const DIM: (u8, u8, u8) = (130, 118, 176);
const WARM: (u8, u8, u8) = (255, 150, 96);
const COOL: (u8, u8, u8) = (150, 170, 255);

fn fill(fb: &mut FrameBuffer, x: i32, y: i32, w: i32, h: i32, c: Rgb565) {
    if w > 0 && h > 0 {
        Rectangle::new(Point::new(x, y), Size::new(w as u32, h as u32)).into_styled(PrimitiveStyle::with_fill(c)).draw(fb).ok();
    }
}

fn text(fb: &mut FrameBuffer, s: &str, x: i32, y: i32, font: &MonoFont<'_>, c: Rgb565) {
    Text::new(s, Point::new(x, y + font.baseline as i32), MonoTextStyle::new(font, c)).draw(fb).ok();
}

fn text_w(s: &str, font: &MonoFont<'_>) -> i32 {
    s.chars().count() as i32 * font.character_size.width as i32
}

fn clipped(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

fn draw_screen(app: &SylphApp, fb: &mut FrameBuffer) {
    let (w, h) = (WIDTH as i32, HEIGHT as i32);
    fill(fb, 0, 0, w, h, rgb(BG.0, BG.1, BG.2));
    let sh = &app.shared;
    let level = sh.level.get().clamp(0.0, 1.0);
    // Header.
    fill(fb, 0, 0, w, 38, rgb(PANEL.0, PANEL.1, PANEL.2));
    text(fb, "SYLPH", 12, 3, &SPLEEN_16X32, mixc(WARM, INK, 0.25 + 0.4 * level));
    let vt = TYPES[app.step_of(C_VOICE)].name;
    let tag = format!("{} / {}", vt, MODES[app.step_of(C_MODE)]);
    text(fb, &tag, w - 12 - text_w(&tag, &SPLEEN_8X16), 4, &SPLEEN_8X16, rgb(COOL.0, COOL.1, COOL.2));
    let key = app.step_of(C_KEY) as i32 - KEY_RANGE;
    let sub = format!("key {:+}  {} bpm", key, app.clock.bpm().round());
    text(fb, &sub, w - 12 - text_w(&sub, &SPLEEN_6X12), 22, &SPLEEN_6X12, rgb(DIM.0, DIM.1, DIM.2));
    if app.kit.menu {
        let rows = app.visible_rows();
        let sel = app.list.selected.min(rows.len() - 1);
        let first = sel.saturating_sub(7).min(rows.len().saturating_sub(10));
        for (k, (name, val)) in rows.iter().enumerate().skip(first).take(10) {
            let y = 46 + (k - first) as i32 * 30;
            let on = k == sel;
            if on {
                fill(fb, 10, y - 2, w - 20, 28, rgb(PANEL.0, PANEL.1, PANEL.2));
            }
            text(fb, name, 20, y + 4, &SPLEEN_8X16, if on { rgb(WARM.0, WARM.1, WARM.2) } else { rgb(INK.0, INK.1, INK.2) });
            text(fb, &clipped(val, 26), 220, y + 4, &SPLEEN_8X16, rgb(COOL.0, COOL.1, COOL.2));
            if let Some(v) = app.kit_norm(k) {
                fill(fb, 460, y + 9, 150, 6, rgb(40, 32, 80));
                fill(fb, 460, y + 9, (150.0 * v) as i32, 6, rgb(WARM.0, WARM.1, WARM.2));
            }
        }
        text(fb, "R1 back to play", 12, h - 18, &SPLEEN_6X12, rgb(DIM.0, DIM.1, DIM.2));
        return;
    }
    let ph = app.step_of(C_PHRASE);
    let cur = sh.cur.load(Ordering::Relaxed);
    // Lyric line.
    if ph > 0 {
        let phrase = &app.phrases[ph - 1];
        let n = phrase.notes.len();
        let show = 9usize.min(n);
        let first = if cur == usize::MAX { 0 } else { cur.saturating_sub(show / 2).min(n - show) };
        let cell = (w - 24) / show as i32;
        for k in 0..show {
            let i = first + k;
            let t = &phrase.notes[i].text;
            let x = 12 + k as i32 * cell;
            let lit = i == cur;
            if lit {
                fill(fb, x, 44, cell - 4, 32, rgb(WARM.0, WARM.1, WARM.2));
            } else {
                fill(fb, x, 44, cell - 4, 32, rgb(PANEL.0, PANEL.1, PANEL.2));
            }
            let s = clipped(t, (cell as usize - 6) / 8);
            let tx = x + (cell - 4 - text_w(&s, &SPLEEN_8X16)) / 2;
            text(fb, &s, tx, 52, &SPLEEN_8X16, if lit { rgb(BG.0, BG.1, BG.2) } else { rgb(INK.0, INK.1, INK.2) });
        }
        // Piano roll.
        let (ry, rh) = (86, 150);
        fill(fb, 12, ry, w - 24, rh, rgb(PANEL.0, PANEL.1, PANEL.2));
        let lo = phrase.notes.iter().map(|n| n.midi).min().unwrap_or(60) - 1;
        let hi = phrase.notes.iter().map(|n| n.midi).max().unwrap_or(72) + 1;
        let span = (hi - lo).max(6) as f32;
        let nh = ((rh as f32 / span) as i32 - 1).clamp(4, 16);
        for b in 0..(phrase.beats as i32) {
            let x = 12 + (b as f32 / phrase.beats * (w - 24) as f32) as i32;
            fill(fb, x, ry, 1, rh, if b % 4 == 0 { rgb(70, 58, 120) } else { rgb(40, 32, 80) });
        }
        for (i, note) in phrase.notes.iter().enumerate() {
            let x = 12 + (note.start / phrase.beats * (w - 24) as f32) as i32;
            let nw = ((note.len / phrase.beats * (w - 24) as f32) as i32 - 2).max(4);
            let y = ry + rh - 4 - ((note.midi - lo) as f32 / span * (rh - 8) as f32) as i32 - nh / 2;
            let c = if i == cur { rgb(WARM.0, WARM.1, WARM.2) } else { mixc(COOL, BG, 0.35) };
            fill(fb, x, y, nw, nh, c);
        }
        let px = 12 + (sh.beat.get() / phrase.beats * (w - 24) as f32) as i32;
        fill(fb, px, ry, 2, rh, rgb(INK.0, INK.1, INK.2));
    } else {
        let syl = &app.syls[app.syl_index()].0;
        fill(fb, 12, 44, w - 24, 82, rgb(PANEL.0, PANEL.1, PANEL.2));
        text(fb, "play syllable", 24, 52, &SPLEEN_6X12, rgb(DIM.0, DIM.1, DIM.2));
        text(fb, syl, 24, 72, &SPLEEN_16X32, rgb(WARM.0, WARM.1, WARM.2));
        // The syllable page as a grid.
        for k in 0..16usize {
            let idx = (app.syl_index() / 16) * 16 + k;
            if let Some((name, _)) = app.syls.get(idx) {
                let x = 12 + (k % 8) as i32 * 77;
                let y = 134 + (k / 8) as i32 * 46;
                let on = idx == app.syl_index();
                fill(fb, x, y, 73, 42, if on { rgb(WARM.0, WARM.1, WARM.2) } else { rgb(PANEL.0, PANEL.1, PANEL.2) });
                let s = clipped(name, 8);
                text(fb, &s, x + (73 - text_w(&s, &SPLEEN_8X16)) / 2, y + 13, &SPLEEN_8X16, if on { rgb(BG.0, BG.1, BG.2) } else { rgb(INK.0, INK.1, INK.2) });
            }
        }
        text(fb, "Phrase: Off. Pads sing; the Phrase dial picks a line to sing by itself.", 12, 232, &SPLEEN_6X12, rgb(DIM.0, DIM.1, DIM.2));
    }
    // Vocal tract chart: the first two formants, with a trail.
    let (vx, vy, vw, vh) = (12, 246, 190, 104);
    fill(fb, vx, vy, vw, vh, rgb(PANEL.0, PANEL.1, PANEL.2));
    text(fb, "F2", vx + vw - 18, vy + vh - 14, &SPLEEN_6X12, rgb(DIM.0, DIM.1, DIM.2));
    text(fb, "F1", vx + 4, vy + 3, &SPLEEN_6X12, rgb(DIM.0, DIM.1, DIM.2));
    let f1 = sh.f1.get().clamp(200.0, 1000.0);
    let f2 = sh.f2.get().clamp(700.0, 3000.0);
    let dx = vx + vw - 8 - (((f2 - 700.0) / 2300.0) * (vw - 16) as f32) as i32;
    let dy = vy + 8 + (((f1 - 200.0) / 800.0) * (vh - 16) as f32) as i32;
    for (k, (tx, ty)) in app.trail.iter().enumerate() {
        let c = mixc(PANEL, WARM, k as f32 / app.trail.len().max(1) as f32 * 0.5);
        fill(fb, *tx as i32 - 1, *ty as i32 - 1, 3, 3, c);
    }
    Circle::new(Point::new(dx - 5, dy - 5), 10).into_styled(PrimitiveStyle::with_fill(mixc(DIM, WARM, level))).draw(fb).ok();
    // Level and readouts.
    let ph_name = phonemes::PHS.get(sh.phoneme.load(Ordering::Relaxed) as usize).map(|p| p.sym).unwrap_or("-");
    let info = format!("{}  {}", ph_name, note_name(sh.pitch.get().round() as i32));
    text(fb, &info, 214, 250, &SPLEEN_16X32, rgb(INK.0, INK.1, INK.2));
    fill(fb, 214, 292, 410, 8, rgb(40, 32, 80));
    fill(fb, 214, 292, (410.0 * level) as i32, 8, mixc(COOL, WARM, level));
    let read = format!("gender {}  breath {}  tension {}", app.value_text(1), app.value_text(2), app.value_text(3));
    text(fb, &read, 214, 308, &SPLEEN_6X12, rgb(DIM.0, DIM.1, DIM.2));
    let read2 = format!("vibrato {} @ {}  glide {}", app.value_text(4), app.value_text(5), app.value_text(7));
    text(fb, &read2, 214, 322, &SPLEEN_6X12, rgb(DIM.0, DIM.1, DIM.2));
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn crate::app::App> {
    Box::new(SylphApp::new(ctx.try_get(), Clock::shared(), ctx.named("nav_speed"), ctx.get()))
}
