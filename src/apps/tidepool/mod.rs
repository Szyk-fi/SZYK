//! Tidepool: a game that is really music-making. A pool seen from above; each of the sixteen pads wakes a creature that
//! plays a short key-locked pattern, the stick is a current that pushes them about, two that touch sync, a synced pair
//! that stays together for a bar merges into one richer creature, and the levels (SHALLOWS to DEEP SONG) open as you
//! make real musical events. Nothing is ever wrong and nothing can be lost. See docs/TIDEPOOL.md.
//!
//! The simulation runs on the audio thread (`engine.rs`, the rules in `model.rs`); this file is the app around it: the
//! rows, the pads, the stick, the saved progress and the picture (`ui.rs`, painted into an RGBA canvas).

#![allow(dead_code)]

pub mod engine;
pub mod files;
pub mod model;
pub mod snap; // snap
pub mod ui;

#[cfg(test)]
mod engine_tests;
#[cfg(test)]
mod model_tests;
#[cfg(test)]
mod snap_tests; // snap
#[cfg(test)]
pub(crate) mod tests;

use crate::app::{App, Input, Param, RowShape, ScreenExtra, SlintExtra};
use crate::apps::pedalboard::canvas::Canvas;
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::led_output::PadColor;
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use engine::*;
use model::*;
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};
use ui::*;

pub const NAME: &str = "Tidepool";
pub const ID: &str = "tidepool";
pub const MAXB: usize = 256;
/// Frames a banner stays up (at about 60 a second).
pub const BANNER_FRAMES: u32 = 360;
/// Ripples kept at once.
pub const MAX_RIPPLES: usize = 48;
/// Frames between saves of progress that has changed.
pub const SAVE_EVERY: u32 = 600;

/// The rows of the list, top to bottom.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Row {
    Key,
    Scale,
    Tempo,
    Mood,
    Level,
    Mode,
    Species,
    Volume,
}
pub const ROWS: [Row; 8] = [Row::Key, Row::Scale, Row::Tempo, Row::Mood, Row::Level, Row::Mode, Row::Species, Row::Volume];
pub const KEY_NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];

pub const DEFAULT_BPM: u32 = 100;
pub const DEFAULT_MOOD: f32 = 0.5;
pub const DEFAULT_VOLUME: f32 = 0.8;

/// What the audio thread is given.
pub struct Wiring {
    pub sh: Arc<Shared>,
    pub mix_level: Arc<crate::util::AtomicF32>,
    pub ext_mix_level: Arc<crate::util::AtomicF32>,
    pub bus_mix: Arc<Mutex<Vec<f32>>>,
    pub jack: [Arc<crate::util::AtomicF32>; 2],
}

pub struct TidepoolApp {
    pub sh: Arc<Shared>,
    wiring: Option<Wiring>,
    pub focus: usize,
    pub view: View,
    pub ripples: Vec<Ripple>,
    tail: u32,
    pub time: f32,
    pub banner: Option<(String, String)>,
    banner_age: u32,
    pub seen_unlocked: u8,
    dir: PathBuf,
    saved: Progress,
    since_save: u32,
    prev_pads: [bool; 16],
    pad_flash: [u8; 16],
    pub status: String,
    status_age: u32,
    pub chart_open: bool,
    /// A PLAY has been asked for and the pool has not shown a creature yet (frames left).
    starting: u32,
    pub layout: crate::snap_input::Layout, // snap
    pub snap: snap::SnapState, // snap
    last_select: u32,
    frames: u32,
}

impl TidepoolApp {
    pub fn new(modbus: Arc<ModBus>, audio_bus: Arc<AudioBus>, mixer_bus: Arc<MixerBus>) -> TidepoolApp {
        let sh = Arc::new(Shared::new());
        let (mix_level, ext_mix_level) = mixer_bus.register(NAME, &modbus);
        let bus_mix = audio_bus.register(NAME);
        bus_mix.lock().unwrap().reserve(16_384);
        let jack = [modbus.register("Tidepool: Current X"), modbus.register("Tidepool: Current Y")];
        let wiring = Wiring { sh: Arc::clone(&sh), mix_level, ext_mix_level, bus_mix, jack };
        let dir = files::dir_for(&crate::util::instance::save_key(ID));
        TidepoolApp::build(sh, Some(wiring), dir)
    }

    /// An app with no audio wiring, saving under `dir` (the tests).
    pub fn bare(dir: PathBuf) -> TidepoolApp {
        TidepoolApp::build(Arc::new(Shared::new()), None, dir)
    }

    fn build(sh: Arc<Shared>, wiring: Option<Wiring>, dir: PathBuf) -> TidepoolApp {
        let saved = files::load_from(&dir).unwrap_or_else(Progress::new);
        sh.store_progress(&saved);
        sh.on.store(true, Relaxed);
        Shared::set_f(&sh.mood, DEFAULT_MOOD);
        Shared::set_f(&sh.volume, DEFAULT_VOLUME);
        sh.bpm.store(DEFAULT_BPM, Relaxed);
        let view = sh.view();
        TidepoolApp {
            sh,
            wiring,
            focus: 0,
            view,
            ripples: Vec::new(),
            tail: 0,
            time: 0.0,
            banner: None,
            banner_age: 0,
            seen_unlocked: saved.unlocked.max(1),
            dir,
            saved,
            since_save: 0,
            prev_pads: [false; 16],
            pad_flash: [0; 16],
            status: String::new(),
            status_age: 0,
            chart_open: false,
            starting: 0,
            layout: snap::ROVE, // snap
            snap: snap::SnapState::default(), // snap
            last_select: 1000,
            frames: 0,
        }
    }

    pub fn say(&mut self, s: impl Into<String>) {
        self.status = s.into();
        self.status_age = 0;
    }

    pub fn unlocked(&self) -> u8 {
        self.view.progress.unlocked.clamp(1, MAX_LEVEL)
    }
    pub fn free(&self) -> bool {
        self.sh.free.load(Relaxed)
    }

    // ------------------------------------------------------------------ the rows

    pub fn label(&self, r: Row) -> &'static str {
        match r {
            Row::Key => "KEY",
            Row::Scale => "SCALE",
            Row::Tempo => "TEMPO",
            Row::Mood => "MOOD",
            Row::Level => "LEVEL",
            Row::Mode => "MODE",
            Row::Species => "SPECIES",
            Row::Volume => "VOLUME",
        }
    }

    pub fn value(&self, r: Row) -> String {
        let sh = &self.sh;
        match r {
            Row::Key => KEY_NAMES[(sh.key.load(Relaxed) % 12) as usize].to_string(),
            Row::Scale => scale_name(sh.scale.load(Relaxed) as usize).to_string(),
            Row::Tempo => format!("{} BPM", sh.bpm.load(Relaxed)),
            Row::Mood => format!("{}%", (Shared::get_f(&sh.mood) * 100.0).round() as i32),
            Row::Level => {
                if self.free() {
                    "ALL".to_string()
                } else {
                    match sh.level_row.load(Relaxed) {
                        0 => format!("AUTO {}", self.unlocked()),
                        n => format!("{} {}", n, LEVEL_NAMES[(n as usize).clamp(1, 6) - 1]),
                    }
                }
            }
            Row::Mode => if self.free() { "FREE PLAY" } else { "LEVELS" }.to_string(),
            Row::Species => match sh.species.load(Relaxed) {
                0 => "MIXED".to_string(),
                n => SPECIES[(n as usize - 1).min(7)].name().to_string(),
            },
            Row::Volume => format!("{}%", (sh.volume() * 100.0).round() as i32),
        }
    }

    /// Where the value sits on its range, 0 to 1.
    pub fn frac(&self, r: Row) -> f32 {
        let sh = &self.sh;
        match r {
            Row::Key => (sh.key.load(Relaxed) % 12) as f32 / 11.0,
            Row::Scale => sh.scale.load(Relaxed).min(7) as f32 / 7.0,
            Row::Tempo => (sh.bpm.load(Relaxed) as f32 - 40.0) / 180.0,
            Row::Mood => Shared::get_f(&sh.mood),
            Row::Level => {
                if self.free() {
                    1.0
                } else {
                    sh.level_row.load(Relaxed) as f32 / 6.0
                }
            }
            Row::Mode => self.free() as u8 as f32,
            Row::Species => sh.species.load(Relaxed) as f32 / 8.0,
            Row::Volume => sh.volume().clamp(0.0, 1.0),
        }
    }

    /// Changes a row by `d` steps (`coarse` for the larger step).
    pub fn adjust(&mut self, r: Row, d: i32, coarse: bool) {
        if d == 0 {
            return;
        }
        let d = d.clamp(-8, 8);
        let sh = Arc::clone(&self.sh);
        match r {
            Row::Key => sh.key.store((sh.key.load(Relaxed) as i32 + d * if coarse { 7 } else { 1 }).rem_euclid(12) as u32, Relaxed),
            Row::Scale => sh.scale.store((sh.scale.load(Relaxed) as i32 + d).rem_euclid(8) as u32, Relaxed),
            Row::Tempo => sh.bpm.store((sh.bpm.load(Relaxed) as i32 + d * if coarse { 10 } else { 2 }).clamp(40, 220) as u32, Relaxed),
            Row::Mood => Shared::set_f(&sh.mood, (Shared::get_f(&sh.mood) + d as f32 * if coarse { 0.2 } else { 0.05 }).clamp(0.0, 1.0)),
            Row::Level => {
                if self.free() {
                    self.say("FREE PLAY HAS EVERY LEVEL ON");
                } else {
                    let top = self.unlocked() as i32;
                    let n = (sh.level_row.load(Relaxed) as i32 + d.signum()).clamp(0, top);
                    sh.level_row.store(n as u32, Relaxed);
                }
            }
            Row::Mode => {
                let on = !self.free();
                sh.free.store(on, Relaxed);
                self.say(if on { "FREE PLAY: EVERYTHING IS OPEN" } else { "LEVELS: BACK TO WHERE YOU WERE" });
            }
            Row::Species => sh.species.store((sh.species.load(Relaxed) as i32 + d.signum()).rem_euclid(9) as u32, Relaxed),
            Row::Volume => Shared::set_f(&sh.volume, (sh.volume() + d as f32 * if coarse { 0.2 } else { 0.05 }).clamp(0.0, 1.0)),
        }
    }

    pub fn reset(&mut self, r: Row) {
        let sh = &self.sh;
        match r {
            Row::Key => sh.key.store(0, Relaxed),
            Row::Scale => sh.scale.store(0, Relaxed),
            Row::Tempo => sh.bpm.store(DEFAULT_BPM, Relaxed),
            Row::Mood => Shared::set_f(&sh.mood, DEFAULT_MOOD),
            Row::Level => sh.level_row.store(0, Relaxed),
            Row::Mode => sh.free.store(false, Relaxed),
            Row::Species => sh.species.store(0, Relaxed),
            Row::Volume => Shared::set_f(&sh.volume, DEFAULT_VOLUME),
        }
    }

    pub fn row(&self) -> Row {
        ROWS[self.focus.min(ROWS.len() - 1)]
    }

    pub fn texts(&self) -> Vec<RowText> {
        ROWS.iter().map(|&r| RowText { label: self.label(r).to_string(), value: self.value(r), frac: self.frac(r) }).collect()
    }

    // ------------------------------------------------------------------ the pool

    /// A pad (0 to 15) is pressed: a creature wakes there (or answers if it is already awake).
    pub fn press_pad(&mut self, pad: usize) {
        if pad < SLOTS {
            self.sh.wake.fetch_or(1 << pad, Relaxed);
            self.pad_flash[pad] = 8;
        }
    }
    pub fn sleep_pad(&self, pad: usize) {
        if pad < SLOTS {
            self.sh.sleep.fetch_or(1 << pad, Relaxed);
        }
    }
    /// Calls the next predator (level 3 and up).
    pub fn summon(&mut self) {
        if self.sh.controls(self.unlocked()).level >= 3 {
            self.sh.summon.fetch_add(1, Relaxed);
        } else {
            self.say("PREDATORS COME AT THE TIDE LEVEL");
        }
    }
    /// Everything quiet at once.
    pub fn calm(&mut self) {
        self.sh.calm.fetch_add(1, Relaxed);
    }

    /// The level in force, from what the screen last saw.
    pub fn level_now(&self) -> u8 {
        if self.free() {
            MAX_LEVEL
        } else {
            match self.sh.level_row.load(Relaxed) as u8 {
                0 => self.unlocked(),
                n => n.min(self.unlocked()),
            }
        }
    }

    /// The line that says what to do next.
    pub fn hint_line(&self) -> String {
        let v = &self.view;
        let lvl = self.level_now();
        if v.awake == 0 {
            return "PRESS A PAD TO WAKE A CREATURE".to_string();
        }
        let bonded = v.c.iter().any(|c| c.alive && c.bond != 0);
        let merged = v.c.iter().any(|c| c.alive && c.size > 0);
        if v.awake == 1 && !merged {
            return "PRESS ANOTHER PAD, THEN PUSH THEM TOGETHER".to_string();
        }
        if !bonded && !merged {
            return "PUSH THE STICK TO DRIFT TWO CREATURES TOGETHER".to_string();
        }
        if bonded && !merged {
            return "KEEP THEM TOGETHER FOR A BAR TO MERGE".to_string();
        }
        if lvl == 3 && !v.pred.iter().any(|p| p.active) {
            return "R1 CALLS A PREDATOR; STEER IT WITH THE STICK".to_string();
        }
        if lvl >= 5 {
            return "THE POOL KEEPS WHAT YOU PLAY. STICK CLICK CALMS IT".to_string();
        }
        "MERGE AGAIN, OR TRY A NEW PAD".to_string()
    }

    // ------------------------------------------------------------------ progress and the picture

    fn track_progress(&mut self) {
        let p = self.view.progress;
        if p.unlocked > self.seen_unlocked {
            self.seen_unlocked = p.unlocked;
            let l = p.unlocked.clamp(1, MAX_LEVEL) as usize;
            self.banner = Some((format!("LEVEL {} - {}", l, LEVEL_NAMES[l - 1]), LEVEL_NEWS[l - 1].to_string()));
            self.banner_age = 0;
        }
        if p != self.saved {
            self.since_save += 1;
            if p.unlocked != self.saved.unlocked || self.since_save > SAVE_EVERY {
                self.save();
            }
        }
    }

    pub fn save(&mut self) {
        let p = self.view.progress;
        if files::save_to(&self.dir, &p).is_ok() {
            self.saved = p;
        }
        self.since_save = 0;
    }

    fn feed_ripples(&mut self) {
        let mut fresh: Vec<(usize, f32)> = Vec::new();
        self.sh.new_events(&mut self.tail, |e| {
            if fresh.len() < 32 {
                fresh.push((e.slot, e.vel));
            }
        });
        for (slot, vel) in fresh {
            let c = self.view.c[slot.min(SLOTS - 1)];
            if !c.alive {
                continue;
            }
            if self.ripples.len() >= MAX_RIPPLES {
                self.ripples.remove(0);
            }
            self.ripples.push(Ripple { x: c.x, y: c.y, age: 0.0, rgb: SPECIES_RGB[c.species.index()], amp: vel.clamp(0.2, 1.0) });
        }
        for r in self.ripples.iter_mut() {
            r.age += 1.0 / 60.0;
        }
        self.ripples.retain(|r| r.age < 1.5);
    }

    pub fn paint(&mut self) -> Vec<u8> {
        let on_snap = self.layout.is_snap(); // snap
        let (cw, ch) = if on_snap { (SNAP_W, SNAP_H) } else { (W, H) }; // snap
        let mut c = Canvas::new(cw as usize, ch as usize);
        let rows = self.texts();
        let hint = if self.status.is_empty() { self.hint_line() } else { self.status.clone() };
        let banner = self.banner.as_ref().map(|(a, b)| {
            let t = self.banner_age as f32 / BANNER_FRAMES as f32;
            let fade = (((1.0 - t) * 4.0).min(1.0) * (t * 12.0).min(1.0)).clamp(0.0, 1.0);
            (a.as_str(), b.as_str(), fade)
        });
        let sc = Scene {
            view: &self.view,
            ripples: &self.ripples,
            time: self.time,
            rows: &rows,
            focus: self.focus,
            hint: &hint,
            banner,
            free: self.free(),
            shift: self.snap.shift, // snap
            chart_open: self.chart_open,
            level_row: self.sh.level_row.load(Relaxed) as u8,
            keys: snap::KEYS, // snap
        };
        if on_snap {
            paint_snap(&mut c, &sc); // snap
        } else {
            paint_rove(&mut c, &sc);
        }
        c.px
    }

    pub fn pointer(&mut self, x: f32, y: f32) {
        if x < 0.0 || y < 0.0 {
            return;
        }
        for h in hits() {
            if h.contains(x, y) {
                match h.id {
                    HitId::Row(i) => {
                        if self.focus == i {
                            // a tap on the right half steps up, on the left half steps down
                            let mid = h.x + h.w / 2.0;
                            self.adjust(ROWS[i], if x >= mid { 1 } else { -1 }, false);
                        } else {
                            self.focus = i;
                        }
                    }
                    HitId::Pool => {
                        let s = POOL.2 as f32;
                        let pad = pad_at((x - POOL.0 as f32) / s, (y - POOL.1 as f32) / s);
                        self.press_pad(pad);
                    }
                }
                return;
            }
        }
    }

    fn handle(&mut self, input: &Input) {
        if self.layout.is_snap() {
            // snap: the SNAP has its own keys (snap.rs)
            crate::snap_input::SnapApp::snap_tick(self, &crate::snap_input::Keys::from_input(input)); // snap
            return; // snap
        } // snap
        let l1 = input.shoulders[0];
        // the stick is the current
        let (sx, sy) = (input.stick[0], input.stick[1]);
        Shared::set_f(&self.sh.stick[0], if sx.abs() < 0.04 { 0.0 } else { sx });
        Shared::set_f(&self.sh.stick[1], if sy.abs() < 0.04 { 0.0 } else { sy });
        if input.navigation_steps != 0 {
            let n = ROWS.len() as i32;
            self.focus = (self.focus as i32 + input.navigation_steps.signum()).rem_euclid(n) as usize;
        }
        let r = self.row();
        if input.nav_select {
            // SELECT resets the row; a second SELECT soon after puts every row back
            if self.last_select < 40 {
                for &q in ROWS.iter() {
                    self.reset(q);
                }
                self.say("EVERYTHING BACK TO ITS DEFAULT");
            } else {
                self.reset(r);
                self.say("BACK TO ITS DEFAULT");
            }
            self.last_select = 0;
        }
        self.last_select = self.last_select.saturating_add(1);
        if input.dial1() != 0 {
            self.adjust(r, input.dial1(), true);
        }
        if input.dial2() != 0 {
            self.adjust(r, input.dial2(), false);
        }
        if input.shoulder_press[1] {
            self.summon();
        }
        if input.stick_click {
            self.calm();
            self.say("THE POOL IS CALM");
        }
        for i in 0..16 {
            if input.grid[i] && !self.prev_pads[i] {
                if l1 {
                    self.sleep_pad(i);
                } else {
                    self.press_pad(i);
                }
            }
        }
        self.prev_pads = input.grid;
    }

    pub fn lights(&self) -> [PadColor; 16] {
        let mut out = [PadColor::Off; 16];
        for i in 0..16 {
            let c = &self.view.c[i];
            out[i] = if self.pad_flash[i] > 0 {
                PadColor::Red
            } else if c.alive {
                if c.size > 0 {
                    PadColor::Yellow
                } else if c.glow > 0.5 {
                    PadColor::Green
                } else {
                    PadColor::Blue
                }
            } else {
                PadColor::Off
            };
        }
        out
    }
}

impl App for TidepoolApp {
    fn instance_params(&self) -> Vec<Param> {
        let p = |label: &str, value: String, norm: f32| Param { label: label.to_string(), value, norm: Some(norm) };
        vec![
            p("Key", self.value(Row::Key), self.frac(Row::Key)),
            p("Scale", self.value(Row::Scale), self.frac(Row::Scale)),
            p("Tempo", self.value(Row::Tempo), self.frac(Row::Tempo)),
            p("Mood", self.value(Row::Mood), self.frac(Row::Mood)),
        ]
    }
    fn restore_params(&mut self, saved: &[Param]) {
        for s in saved {
            let Some(n) = s.norm.filter(|n| n.is_finite()).map(|n| n.clamp(0.0, 1.0)) else { continue };
            match s.label.as_str() {
                "Key" => self.sh.key.store((n * 11.0).round() as u32, Relaxed),
                "Scale" => self.sh.scale.store((n * 7.0).round() as u32, Relaxed),
                "Tempo" => self.sh.bpm.store((40.0 + n * 180.0).round() as u32, Relaxed),
                "Mood" => Shared::set_f(&self.sh.mood, n),
                _ => {}
            }
        }
    }
    fn play_surface(&self) -> bool {
        true
    }
    fn owns_shoulders(&self) -> bool {
        true
    }
    fn hint(&self) -> String {
        "PADS WAKE CREATURES \u{B7} THE STICK IS THE CURRENT \u{B7} R1 CALLS A PREDATOR \u{B7} L1 + PAD SENDS ONE TO SLEEP".to_string()
    }
    /// A pool with creatures in it keeps playing when the player leaves the app (like the other generative apps).
    fn needs_background_audio(&self) -> bool {
        self.view.awake > 0 || self.view.ringing
    }
    /// It plays by itself once a creature is awake (or a PLAY has just woken the first pair).
    fn self_running(&self) -> bool {
        self.view.awake > 0 || self.view.ringing || self.starting > 0
    }
    fn running(&self) -> Option<bool> {
        Some(self.view.awake > 0 || self.starting > 0)
    }
    fn transport_action(&self) -> Option<&'static str> {
        Some(if self.view.awake > 0 || self.starting > 0 { "STOP" } else { "PLAY" })
    }
    /// PLAY wakes a first pair of neighbours (so there is something to push together); STOP calms the pool.
    fn toggle_running(&mut self) {
        if self.view.awake > 0 || self.starting > 0 {
            self.starting = 0;
            self.calm();
        } else {
            self.starting = 30;
            self.press_pad(5);
            self.press_pad(6);
        }
    }
    fn silence(&mut self) {
        self.starting = 0;
        self.calm();
    }
    fn on_enter(&mut self) {}
    fn on_exit(&mut self) {
        self.prev_pads = [false; 16];
        self.snap.map.reset(); // snap
        self.snap.gust = [0.0; 2]; // snap
        Shared::set_f(&self.sh.stick[0], 0.0);
        Shared::set_f(&self.sh.stick[1], 0.0);
        self.save();
    }
    fn grid_led_overlay(&self) -> [PadColor; 16] {
        self.lights()
    }
    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        self.pointer(x, y);
    }
    fn slint_extra(&mut self) -> SlintExtra {
        let px = self.paint();
        let (w, h) = if self.layout.is_snap() { (SNAP_W, SNAP_H) } else { (W, H) }; // snap
        SlintExtra::Screen(ScreenExtra { frame_rgba: px, width: w as u32, height: h as u32 })
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        ROWS.iter().map(|&r| (self.label(r).to_string(), self.value(r), false)).collect()
    }
    fn slint_row_shapes(&self) -> Vec<RowShape> {
        let sh = &self.sh;
        vec![
            RowShape::choice(sh.key.load(Relaxed) as usize % 12, 12),
            RowShape::choice(sh.scale.load(Relaxed) as usize % 8, 8),
            RowShape::slider(sh.bpm.load(Relaxed) as f32, 40.0, 220.0),
            RowShape::Slider(Shared::get_f(&sh.mood).clamp(0.0, 1.0)),
            RowShape::choice(sh.level_row.load(Relaxed) as usize % 7, 7),
            RowShape::choice(self.free() as usize, 2),
            RowShape::choice(sh.species.load(Relaxed) as usize % 9, 9),
            RowShape::Slider(sh.volume().clamp(0.0, 1.0)),
        ]
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        if let Some(&r) = ROWS.get(index) {
            self.focus = index;
            self.adjust(r, delta, delta.abs() > 1);
        }
    }
    fn tick(&mut self, input: &Input) {
        self.frames = self.frames.wrapping_add(1);
        self.time += 1.0 / 60.0;
        if !self.status.is_empty() {
            self.status_age += 1;
            if self.status_age > 180 {
                self.status.clear();
            }
        }
        if self.banner.is_some() {
            self.banner_age += 1;
            if self.banner_age >= BANNER_FRAMES {
                self.banner = None;
            }
        }
        for f in self.pad_flash.iter_mut() {
            *f = f.saturating_sub(1);
        }
        self.starting = self.starting.saturating_sub(1);
        self.handle(input);
        self.view = self.sh.view();
        if self.view.awake > 0 {
            self.starting = 0;
        }
        self.feed_ripples();
        self.track_progress();
    }
    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        self.wiring.take().map(|w| Box::new(TidepoolProcessor::new(w)) as Box<dyn AudioProcessor>)
    }
    fn draw(&mut self, fb: &mut FrameBuffer) {
        use embedded_graphics::mono_font::MonoTextStyle;
        use embedded_graphics::pixelcolor::Rgb565;
        use embedded_graphics::prelude::*;
        use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
        use embedded_graphics::text::Text;
        let ink = Rgb565::new(28, 56, 28);
        Rectangle::new(Point::new(0, 0), Size::new(WIDTH as u32, HEIGHT as u32)).into_styled(PrimitiveStyle::with_fill(Rgb565::new(0, 2, 3))).draw(fb).ok();
        Text::new(NAME, Point::new(16, 30), MonoTextStyle::new(&crate::spleen_fonts::SPLEEN_16X32, ink)).draw(fb).ok();
        let line = format!("{}   {} creatures", self.value(Row::Level), self.view.awake);
        Text::new(&line, Point::new(16, 60), MonoTextStyle::new(&crate::spleen_fonts::SPLEEN_6X12, ink)).draw(fb).ok();
        Text::new(&self.hint_line(), Point::new(16, 340), MonoTextStyle::new(&crate::spleen_fonts::SPLEEN_6X12, Rgb565::new(12, 24, 16))).draw(fb).ok();
    }
}

pub struct TidepoolProcessor {
    w: Wiring,
    eng: Box<Engine>,
    l: [f32; MAXB],
    r: [f32; MAXB],
    mono: [f32; MAXB],
    rate: f32,
}

impl TidepoolProcessor {
    pub fn new(w: Wiring) -> TidepoolProcessor {
        TidepoolProcessor { w, eng: Engine::new(48_000.0, 0x7D3F_91A5), l: [0.0; MAXB], r: [0.0; MAXB], mono: [0.0; MAXB], rate: 48_000.0 }
    }
}

impl AudioProcessor for TidepoolProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        let ch = channels.max(1);
        let frames = buffer.len() / ch;
        if frames == 0 {
            return;
        }
        if (sample_rate - self.rate).abs() > 1.0 && sample_rate > 8000.0 {
            self.rate = sample_rate;
            self.eng.set_rate(sample_rate);
        }
        let master = (self.w.mix_level.get() + self.w.ext_mix_level.get()).clamp(0.0, 2.0);
        Shared::set_f(&self.w.sh.jack[0], self.w.jack[0].get().clamp(-1.0, 1.0));
        Shared::set_f(&self.w.sh.jack[1], self.w.jack[1].get().clamp(-1.0, 1.0));
        let mut done = 0;
        while done < frames {
            let n = (frames - done).min(MAXB);
            self.eng.run_block(&self.w.sh, &mut self.l[..n], &mut self.r[..n]);
            for i in 0..n {
                let at = (done + i) * ch;
                if ch == 1 {
                    buffer[at] += (self.l[i] + self.r[i]) * 0.5 * master;
                } else {
                    buffer[at] += self.l[i] * master;
                    buffer[at + 1] += self.r[i] * master;
                }
                self.mono[i] = (self.l[i] + self.r[i]) * 0.5;
            }
            if let Ok(mut b) = self.w.bus_mix.try_lock() {
                if done == 0 {
                    b.clear();
                }
                b.extend_from_slice(&self.mono[..n]);
            }
            done += n;
        }
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(TidepoolApp::new(ctx.get(), ctx.get(), ctx.get()))
}
