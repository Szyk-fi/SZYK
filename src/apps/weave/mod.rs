//! Weave: one grid, four depths. Easy to start (tap a square, hear music), deep when you want it (shape a step, bend the
//! pattern with rules, wire it to your hands), and the whole pattern fits in a short text code you can share.
//!
//! TAP: sixteen squares are sixteen steps of the chosen track, locked to the key. SHAPE: hold a step for ratchet, chance,
//! a condition, a nudge and a note. RULES: up to four non-destructive transforms a track (Euclid, reverse, mirror, shift,
//! skip, mutate, density), each bypassable. WIRE: depth sensors, the wheel, an LFO, two jacks or a track's own loudness
//! move a value. Every track has its own length (1 to 32), so lengths that do not divide each other drift and realign.
//! SHARE shows the code, loads one typed in, keeps eight slots and exports a WAV. See docs/WEAVE.md.
//!
//! The sound is reused (Analog Drums voices, the Acid Lab bass, Cairn's poly); the clock is the app's own `Transport`.
//! Screen: one list of cells in the shared DAW panel (`ui.rs`, `views.rs`); Rust decides what a touch means.

#![allow(dead_code)]

pub mod engine;
pub mod files;
pub mod model;
pub mod rules;
pub mod seed;
/// The slide (house rules, no mockup): `create()` sets it, so the older tests stay on the panel.
pub mod slide;
pub mod snap;
mod snap_views;
pub mod ui;
mod views;

#[cfg(test)]
mod engine_tests;
#[cfg(test)]
mod snap_tests;
#[cfg(test)]
pub(crate) mod tests;

use crate::app::{App, DawExtra, Input, RowShape, SlintExtra};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::clock::{Clock, Snap, Transport};
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::led_output::PadColor;
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::spleen_fonts::{SPLEEN_16X32, SPLEEN_6X12};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use embedded_graphics::text::Text;
use engine::*;
use model::*;
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};
use ui::*;

pub const NAME: &str = "Weave";
pub const ID: &str = "weave";
pub const MAX_UNDO: usize = 32;
/// How many loops an export renders.
pub const EXPORT_LOOPS: usize = 2;
/// The longest code the typing buffer takes.
pub const MAX_TYPED: usize = 400;
/// Ticks a finger rests on a step before it is a hold (the step is selected and SHAPE opens).
pub const HOLD_TICKS: u32 = 28;

const BG: Rgb565 = Rgb565::new(2, 4, 4);
const INKC: Rgb565 = Rgb565::new(28, 56, 28);
const DIM: Rgb565 = Rgb565::new(12, 24, 16);

/// Where exports are written: the SD card's `exports` folder.
pub fn export_dir() -> PathBuf {
    crate::apps::sd_browser::sd_root().join("exports")
}

/// What the audio thread is given.
pub struct Wiring {
    pub sh: Arc<Shared>,
    pub clock: Arc<Transport>,
    pub mix_level: Arc<crate::util::AtomicF32>,
    pub ext_mix_level: Arc<crate::util::AtomicF32>,
    pub bus_mix: Arc<Mutex<Vec<f32>>>,
    pub jack: [Arc<crate::util::AtomicF32>; 2],
}

pub struct WeaveApp {
    pub p: Project,
    pub sh: Arc<Shared>,
    pub transport: Arc<Transport>,
    wiring: Option<Wiring>,
    undo: Vec<Project>,
    redo: Vec<Project>,
    gest: bool,
    pub layer: Layer,
    pub view: View,
    pub track: usize,
    /// The step the SHAPE layer edits (0 to 31).
    pub cur: usize,
    /// 0 or 1: which sixteen steps of a long track the grid shows.
    pub page: usize,
    /// The row of the field list that has the focus.
    pub focus: usize,
    pub rule_sel: usize,
    pub wire_sel: usize,
    /// The number the pattern was made from (SURPRISE ME), while it is still exactly that pattern.
    pub origin: Option<u32>,
    /// The code of the pattern as it is now.
    pub code: String,
    /// What has been typed on the SHARE view.
    pub typed: String,
    surprises: u32,
    mutations: u32,
    pub slot: usize,
    pub slot_names: [Option<String>; SLOTS],
    dir: PathBuf,
    pub export_dir: PathBuf,
    export_job: Arc<Mutex<Option<Result<files::Exported, String>>>>,
    exporting: bool,
    pub last_export: String,
    pub status: String,
    status_age: u32,
    pub widgets: Vec<Wid>,
    /// Which screen the panel is drawn for: ROVE (touch) or SNAP (keys only, never run on the device).
    pub layout: Layout,
    pub snap: snap::SnapState,
    down: bool,
    down_step: Option<u8>,
    hold_ticks: u32,
    consumed: bool,
    paint: Option<bool>,
    last_step: Option<u8>,
    last_row: Option<(F, u32)>,
    prev_pads: [bool; 16],
    pub(crate) pad_flash: [u8; 16],
    dirty: bool,
    since_save: u32,
    frames: u32,
    /// The slide (`slide.rs`); `None`: the DAW panel.
    pub slide: Option<crate::ui_kit::slide_kit::Slide>,
    key_down: bool,
    slide_down: bool,
}

impl WeaveApp {
    pub fn new(clock: Arc<Clock>, modbus: Arc<ModBus>, audio_bus: Arc<AudioBus>, mixer_bus: Arc<MixerBus>) -> WeaveApp {
        let sh = Arc::new(Shared::new());
        let (mix_level, ext_mix_level) = mixer_bus.register(NAME, &modbus);
        let bus_mix = audio_bus.register(NAME);
        bus_mix.lock().unwrap().reserve(16_384);
        let jack = [modbus.register("Weave: Mod A"), modbus.register("Weave: Mod B")];
        let transport = Arc::new(Transport::new(clock));
        let wiring = Wiring { sh: Arc::clone(&sh), clock: Arc::clone(&transport), mix_level, ext_mix_level, bus_mix, jack };
        let mut app = WeaveApp {
            p: Project::default(),
            sh,
            transport,
            wiring: Some(wiring),
            undo: Vec::new(),
            redo: Vec::new(),
            gest: false,
            layer: Layer::Tap,
            view: View::Grid,
            track: 0,
            cur: 0,
            page: 0,
            focus: 0,
            rule_sel: 0,
            wire_sel: 0,
            origin: None,
            code: String::new(),
            typed: String::new(),
            surprises: 0,
            mutations: 0,
            slot: 1,
            slot_names: Default::default(),
            dir: files::dir_for(&crate::util::instance::save_key(ID)),
            export_dir: export_dir(),
            export_job: Arc::new(Mutex::new(None)),
            exporting: false,
            last_export: String::new(),
            status: String::new(),
            status_age: 0,
            widgets: Vec::new(),
            layout: ROVE,
            snap: snap::SnapState::default(),
            down: false,
            down_step: None,
            hold_ticks: 0,
            consumed: false,
            paint: None,
            last_step: None,
            last_row: None,
            prev_pads: [false; 16],
            pad_flash: [0; 16],
            dirty: false,
            since_save: 0,
            frames: 0,
            slide: None,
            key_down: false,
            slide_down: false,
        };
        app.sync();
        app.refresh_slots();
        app
    }

    // ------------------------------------------------------------------ state

    pub fn say(&mut self, s: impl Into<String>) {
        self.status = s.into();
        self.status_age = 0;
    }

    /// Publishes the project to the audio thread, and keeps the tempo and the code in step with it.
    pub fn sync(&mut self) {
        self.p.sanitise();
        self.sh.publish(&self.p);
        self.transport.set_bpm(self.p.bpm as f32);
        self.code = match self.origin {
            Some(s) if self.p.canonical() == seed::generate(s).canonical() => seed::encode_generated(s),
            _ => {
                self.origin = None;
                seed::encode(&self.p)
            }
        };
    }

    fn mark(&mut self) {
        self.dirty = true;
    }

    /// One undo step per gesture: the first edit of a gesture keeps the project as it was.
    fn edit(&mut self, f: impl FnOnce(&mut Project)) {
        if !self.gest {
            self.undo.push(self.p.clone());
            if self.undo.len() > MAX_UNDO {
                self.undo.remove(0);
            }
            self.redo.clear();
            self.gest = true;
        }
        f(&mut self.p);
        self.sync();
        self.mark();
    }

    /// A new gesture starts: the next edit makes a new undo step.
    pub fn gesture(&mut self) {
        self.gest = false;
    }

    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo.pop() else { return false };
        self.redo.push(std::mem::replace(&mut self.p, prev));
        self.after_swap();
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else { return false };
        self.undo.push(std::mem::replace(&mut self.p, next));
        self.after_swap();
        true
    }

    fn after_swap(&mut self) {
        self.sync();
        self.fit();
        self.mark();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn undo_depth(&self) -> usize {
        self.undo.len()
    }

    /// Keeps every cursor inside what exists.
    fn fit(&mut self) {
        let len = self.tr().len as usize;
        self.cur = self.cur.min(len - 1);
        if len <= 16 {
            self.page = 0;
        }
        self.rule_sel = self.rule_sel.min(self.tr().rules.len().saturating_sub(1));
        self.wire_sel = self.wire_sel.min(self.p.wires.len().saturating_sub(1));
        self.focus = self.focus.min(fields_of(self.layer).len() - 1);
    }

    pub fn tr(&self) -> &Track {
        &self.p.tracks[self.track.min(TRACKS - 1)]
    }

    pub fn cur_step(&self) -> Step {
        self.tr().steps[self.cur.min(MAXLEN - 1)]
    }

    fn refresh_slots(&mut self) {
        for s in 0..SLOTS {
            self.slot_names[s] = files::slot_summary(&self.dir, s + 1);
        }
    }

    // ------------------------------------------------------------------ doing things

    pub fn play_toggle(&mut self) {
        self.transport.toggle();
    }

    pub fn set_layer(&mut self, l: Layer) {
        self.layer = l;
        self.view = View::Grid;
        self.focus = 0;
        self.fit();
    }

    pub fn select_track(&mut self, t: usize) {
        self.track = t.min(TRACKS - 1);
        self.fit();
    }

    /// Turns a track's mute on or off.
    pub fn toggle_mute(&mut self, t: usize) {
        self.edit(|p| p.tracks[t].mute = !p.tracks[t].mute);
        let m = self.p.tracks[t].mute;
        self.say(format!("{} {}", TRACK_NAMES[t], if m { "MUTED" } else { "ON" }));
    }

    /// Switches step `i` (0 to 31) of the selected track on or off. Switching on is heard at once.
    pub fn toggle_step(&mut self, i: usize) -> Option<bool> {
        let t = self.track;
        if i >= self.tr().len as usize {
            return None;
        }
        self.cur = i;
        self.edit(|p| {
            let s = &mut p.tracks[t].steps[i];
            s.on = !s.on;
        });
        self.after_step_edit(i)
    }

    /// Makes step `i` on (true) or off (false), for painting across the grid.
    pub fn set_step(&mut self, i: usize, on: bool) {
        let t = self.track;
        if i >= self.tr().len as usize || self.tr().steps[i].on == on {
            return;
        }
        self.cur = i;
        self.edit(|p| p.tracks[t].steps[i].on = on);
        self.after_step_edit(i);
    }

    fn after_step_edit(&mut self, i: usize) -> Option<bool> {
        let s = self.p.tracks[self.track].steps[i];
        if s.on {
            self.sh.audition(self.track, s.deg as i32);
        }
        Some(s.on)
    }

    /// A pad (or a touch) on the grid: step `i` of the page shown.
    pub fn pad_step(&mut self, i: usize) {
        let step = self.page * 16 + i;
        if step >= self.tr().len as usize {
            return;
        }
        self.gesture();
        self.pad_flash[i.min(15)] = 8;
        if self.layer == Layer::Shape {
            // SHAPE: pick the step (a step that is off is switched on, so it can be shaped at once)
            self.cur = step;
            if !self.tr().steps[step].on {
                self.toggle_step(step);
            }
        } else {
            self.toggle_step(step);
        }
    }

    pub fn page_toggle(&mut self) {
        if self.tr().len > 16 {
            self.page ^= 1;
        } else {
            self.page = 0;
        }
    }

    /// SURPRISE ME: a whole new pattern from the next number of the series (the same number always makes the same one).
    pub fn surprise(&mut self) {
        self.surprises = self.surprises.wrapping_add(1);
        let s = self.surprises.wrapping_mul(0x9E37_79B1) ^ 0x00C0_FFEE;
        let q = seed::generate(s);
        self.gesture();
        self.edit(|p| *p = q);
        self.origin = Some(s);
        self.sync();
        self.fit();
        self.say("A NEW PATTERN. SURPRISE AGAIN, OR MAKE IT YOURS");
    }

    /// MUTATE: nudges the pattern you have (a little, and the same every time for the same count).
    pub fn mutate(&mut self) {
        self.mutations = self.mutations.wrapping_add(1);
        let q = seed::mutate(&self.p, self.mutations);
        self.gesture();
        self.edit(|p| *p = q);
        self.fit();
        self.say("NUDGED. UNDO IF YOU LIKE IT LESS");
    }

    /// Loads the code that was typed. A bad code says why and changes nothing.
    pub fn load_code(&mut self) {
        let text: String = self.typed.chars().filter(|c| *c != '-' && !c.is_whitespace()).collect();
        match seed::decode_with_origin(&text) {
            Ok((q, origin)) => {
                self.gesture();
                self.edit(|p| *p = q);
                self.origin = origin;
                self.sync();
                self.fit();
                self.typed.clear();
                self.say("CODE LOADED");
            }
            Err(e) => self.say(e.say()),
        }
    }

    pub fn type_symbol(&mut self, v: u8) {
        if self.typed.chars().count() < MAX_TYPED {
            self.typed.push(seed::symbol(v & 31));
        }
    }

    pub fn save_slot(&mut self) {
        let slot = self.slot;
        match files::save_to(&self.dir, slot, &self.p) {
            Ok(()) => {
                self.say(format!("SAVED TO SLOT {slot}"));
                self.dirty = false;
                self.refresh_slots();
            }
            Err(e) => self.say(format!("SAVE FAILED: {}", e.to_uppercase())),
        }
    }

    pub fn load_slot(&mut self) {
        match files::load_from(&self.dir, self.slot) {
            Ok(q) => {
                self.gesture();
                self.edit(|p| *p = q);
                self.origin = None;
                self.sync();
                self.fit();
                self.say(format!("LOADED SLOT {}", self.slot));
            }
            Err(e) => self.say(e),
        }
    }

    /// Renders the pattern on a worker thread (the audio thread is never involved) and writes the WAV.
    pub fn start_export(&mut self) {
        if self.exporting {
            self.say("STILL EXPORTING");
            return;
        }
        self.exporting = true;
        self.say("EXPORTING. THIS TAKES A MOMENT");
        let p = self.p.clone();
        let dir = self.export_dir.clone();
        let job = Arc::clone(&self.export_job);
        std::thread::spawn(move || {
            let r = std::fs::create_dir_all(&dir).map_err(|e| e.to_string()).and_then(|_| files::export_wav(&p, &dir, EXPORT_LOOPS));
            *job.lock().unwrap() = Some(r);
        });
    }

    fn poll_export(&mut self) {
        if !self.exporting {
            return;
        }
        let done = self.export_job.try_lock().ok().and_then(|mut j| j.take());
        if let Some(r) = done {
            self.exporting = false;
            match r {
                Ok(x) => {
                    self.last_export = format!("{} {}:{:02}", x.path.display().to_string().to_uppercase(), x.seconds as u32 / 60, x.seconds as u32 % 60);
                    self.say(format!("EXPORTED {}:{:02}", x.seconds as u32 / 60, x.seconds as u32 % 60));
                }
                Err(e) => self.say(format!("EXPORT FAILED: {}", e.to_uppercase())),
            }
        }
    }

    pub fn is_exporting(&self) -> bool {
        self.exporting
    }

    // ------------------------------------------------------------------ the rows

    pub fn fields(&self) -> &'static [F] {
        fields_of(self.layer)
    }

    pub fn focused(&self) -> F {
        let f = self.fields();
        f[self.focus.min(f.len() - 1)]
    }

    pub fn focus_on(&mut self, f: F) {
        if let Some(i) = self.fields().iter().position(|x| *x == f) {
            self.focus = i;
        }
    }

    /// Up (-1) / Down (+1) on the field grid (three to a row, drawn top to bottom): one row up or down in the same column,
    /// wrapping to the other end of that column.
    pub fn focus_vertical(&mut self, d: i32) {
        let n = self.fields().len() as i32;
        let focus = (self.focus as i32).min(n - 1).max(0);
        let col = focus % 3;
        let in_column = (n - 1 - col) / 3 + 1;
        let row = (focus / 3 + d.signum()).rem_euclid(in_column);
        self.focus = (row * 3 + col) as usize;
    }

    pub fn focus_step(&mut self, d: i32) {
        let n = self.fields().len() as i32;
        self.focus = (self.focus as i32 + d.signum()).rem_euclid(n) as usize;
    }

    pub fn label(&self, f: F) -> &'static str {
        match f {
            F::Tempo => "TEMPO",
            F::Swing => "SWING",
            F::Key => "KEY",
            F::Scale => "SCALE",
            F::Len => "LENGTH",
            F::Level => "LEVEL",
            F::Pan => "PAN",
            F::Sound => "SOUND",
            F::Mute => "MUTE",
            F::Solo => "SOLO",
            F::Note => "NOTE",
            F::Ratchet => "RATCHET",
            F::Chance => "CHANCE",
            F::Cond => "WHEN",
            F::Nudge => "NUDGE",
            F::RuleSlot => "RULE",
            F::RuleKind => "KIND",
            F::RuleA => "AMOUNT",
            F::RuleB => "EXTRA",
            F::RuleOn => "ACTIVE",
            F::RuleAdd => "ADD A RULE",
            F::RuleDel => "REMOVE RULE",
            F::WireSlot => "WIRE",
            F::WireSrc => "FROM",
            F::WireDst => "TO",
            F::WireAmt => "AMOUNT",
            F::LfoRate => "LFO RATE",
            F::WireAdd => "ADD A WIRE",
            F::WireDel => "REMOVE WIRE",
        }
    }

    pub fn rule(&self) -> Option<Rule> {
        self.tr().rules.get(self.rule_sel).copied()
    }

    pub fn wire(&self) -> Option<Wire> {
        self.p.wires.get(self.wire_sel).copied()
    }

    /// The words a row shows.
    pub fn value(&self, f: F) -> String {
        let t = self.tr();
        let s = self.cur_step();
        let onoff = |b: bool| if b { "ON".to_string() } else { "OFF".to_string() };
        match f {
            F::Tempo => format!("{} BPM", self.p.bpm),
            F::Swing => format!("{}%", self.p.swing),
            F::Key => ROOT_NAMES[self.p.root as usize % 12].to_string(),
            F::Scale => SCALES[(self.p.scale as usize).min(SCALES.len() - 1)].0.to_uppercase(),
            F::Len => format!("{} STEPS", t.len),
            F::Level => format!("{}%", t.level),
            F::Pan => match t.pan {
                0 => "CENTRE".to_string(),
                n if n < 0 => format!("L{}", -n),
                n => format!("R{n}"),
            },
            F::Sound => sound_name(self.track, t.sound).to_string(),
            F::Mute => onoff(t.mute),
            F::Solo => onoff(t.solo),
            F::Note => {
                if is_drum(self.track) { "-".to_string() } else { format!("{:+}", s.deg) }
            }
            F::Ratchet => format!("{}x", s.ratchet),
            F::Chance => format!("{}%", s.chance),
            F::Cond => s.cond.label(),
            F::Nudge => format!("{:+}%", s.nudge),
            F::RuleSlot => format!("{} OF {}", if t.rules.is_empty() { 0 } else { self.rule_sel + 1 }, t.rules.len()),
            F::RuleKind => self.rule().map_or("-".to_string(), |r| r.kind.name().to_string()),
            F::RuleA => self.rule().map_or("-".to_string(), |r| if r.kind.a_range().0 == r.kind.a_range().1 { "-".to_string() } else { format!("{}", r.a) }),
            F::RuleB => self.rule().map_or("-".to_string(), |r| if r.kind.b_range().0 == r.kind.b_range().1 { "-".to_string() } else { format!("{}", r.b) }),
            F::RuleOn => self.rule().map_or("-".to_string(), |r| onoff(r.active)),
            F::RuleAdd | F::RuleDel | F::WireAdd | F::WireDel => String::new(),
            F::WireSlot => format!("{} OF {}", if self.p.wires.is_empty() { 0 } else { self.wire_sel + 1 }, self.p.wires.len()),
            F::WireSrc => self.wire().map_or("-".to_string(), |w| src_name(w.src)),
            F::WireDst => self.wire().map_or("-".to_string(), |w| Dst::from_code(w.dst).name()),
            F::WireAmt => self.wire().map_or("-".to_string(), |w| format!("{:+}%", w.amt)),
            F::LfoRate => LFO_RATES[(self.p.lfo as usize).min(LFO_RATES.len() - 1)].to_string(),
        }
    }

    /// Changes a row by one step (`coarse`: a bigger one). Action rows are done instead.
    pub fn adjust(&mut self, f: F, d: i32, coarse: bool) {
        let d = d.signum();
        if d == 0 {
            return;
        }
        let (t, cur) = (self.track, self.cur);
        let big = if coarse { 4 } else { 1 };
        self.gesture();
        match f {
            F::Tempo => {
                let v = (self.p.bpm as i32 + d * if coarse { 5 } else { 1 }).clamp(40, 220) as u8;
                self.edit(|p| p.bpm = v);
            }
            F::Swing => {
                let i = SWINGS.iter().position(|s| *s >= self.p.swing).unwrap_or(0) as i32;
                let v = SWINGS[(i + d).clamp(0, SWINGS.len() as i32 - 1) as usize];
                self.edit(|p| p.swing = v);
            }
            F::Key => self.edit(|p| p.root = (p.root as i32 + d).rem_euclid(12) as u8),
            F::Scale => self.edit(|p| p.scale = (p.scale as i32 + d).rem_euclid(SCALES.len() as i32) as u8),
            F::Len => {
                self.edit(|p| p.tracks[t].len = (p.tracks[t].len as i32 + d * big).clamp(1, MAXLEN as i32) as u8);
                self.fit();
            }
            F::Level => self.edit(|p| p.tracks[t].level = (p.tracks[t].level as i32 + d * 5 * big.min(2)).clamp(0, 100) as u8),
            F::Pan => self.edit(|p| p.tracks[t].pan = (p.tracks[t].pan as i32 + d * big.min(2)).clamp(-8, 8) as i8),
            F::Sound => self.edit(|p| p.tracks[t].sound = (p.tracks[t].sound as i32 + d).rem_euclid(SOUND_COUNT as i32) as u8),
            F::Mute => self.toggle_mute(t),
            F::Solo => {
                self.edit(|p| p.tracks[t].solo = !p.tracks[t].solo);
                let s = self.p.tracks[t].solo;
                self.say(format!("{} {}", TRACK_NAMES[t], if s { "SOLO" } else { "NOT SOLO" }));
            }
            F::Note => {
                if !is_drum(t) {
                    self.edit(|p| {
                        let s = &mut p.tracks[t].steps[cur];
                        s.deg = (s.deg as i32 + d * big).clamp(-DEG_LIMIT, DEG_LIMIT) as i8;
                    });
                    let s = self.cur_step();
                    if s.on {
                        self.sh.audition(t, s.deg as i32);
                    }
                }
            }
            F::Ratchet => self.edit(|p| {
                let s = &mut p.tracks[t].steps[cur];
                s.ratchet = (s.ratchet as i32 + d).clamp(1, 4) as u8;
            }),
            F::Chance => self.edit(|p| {
                let s = &mut p.tracks[t].steps[cur];
                s.chance = (s.chance as i32 + d * 5 * big.min(5)).clamp(0, 100) as u8;
            }),
            F::Cond => self.edit(|p| {
                let s = &mut p.tracks[t].steps[cur];
                s.cond = s.cond.stepped(d);
            }),
            F::Nudge => self.edit(|p| {
                let s = &mut p.tracks[t].steps[cur];
                s.nudge = (s.nudge as i32 + d * 5).clamp(-50, 50) as i8;
            }),
            F::RuleSlot => {
                let n = self.tr().rules.len();
                if n > 0 {
                    self.rule_sel = (self.rule_sel as i32 + d).rem_euclid(n as i32) as usize;
                }
            }
            F::RuleKind => {
                let i = self.rule_sel;
                if self.rule().is_some() {
                    self.edit(|p| {
                        let r = &mut p.tracks[t].rules[i];
                        let k = RULE_KINDS[(r.kind.code() as i32 + d).rem_euclid(RULE_KINDS.len() as i32) as usize];
                        let on = r.active;
                        *r = Rule::new(k);
                        r.active = on;
                    });
                }
            }
            F::RuleA => {
                let i = self.rule_sel;
                if let Some(r) = self.rule() {
                    let (lo, hi, _) = r.kind.a_range();
                    if lo != hi {
                        self.edit(|p| {
                            let r = &mut p.tracks[t].rules[i];
                            r.a = (r.a as i32 + d * if coarse { 4 } else { 1 }).clamp(lo, hi) as i8;
                        });
                    }
                }
            }
            F::RuleB => {
                let i = self.rule_sel;
                if let Some(r) = self.rule() {
                    let (lo, hi) = r.kind.b_range();
                    if lo != hi {
                        self.edit(|p| {
                            let r = &mut p.tracks[t].rules[i];
                            r.b = (r.b as i32 + d * if coarse { 8 } else { 1 }).clamp(lo, hi) as u8;
                        });
                    }
                }
            }
            F::RuleOn => {
                let i = self.rule_sel;
                if self.rule().is_some() {
                    self.edit(|p| p.tracks[t].rules[i].active = !p.tracks[t].rules[i].active);
                }
            }
            F::RuleAdd => self.add_rule(),
            F::RuleDel => self.remove_rule(),
            F::WireSlot => {
                let n = self.p.wires.len();
                if n > 0 {
                    self.wire_sel = (self.wire_sel as i32 + d).rem_euclid(n as i32) as usize;
                }
            }
            F::WireSrc => self.edit_wire(|w| w.src = (w.src as i32 + d).rem_euclid(SRC_COUNT as i32) as u8),
            F::WireDst => self.edit_wire(|w| w.dst = (w.dst as i32 + d).rem_euclid(DST_COUNT as i32) as u8),
            F::WireAmt => self.edit_wire(|w| w.amt = (w.amt as i32 + d * 5 * big.min(2)).clamp(-100, 100) as i8),
            F::LfoRate => self.edit(|p| p.lfo = (p.lfo as i32 + d).clamp(0, LFO_RATES.len() as i32 - 1) as u8),
            F::WireAdd => self.add_wire(),
            F::WireDel => self.remove_wire(),
        }
    }

    fn edit_wire(&mut self, f: impl FnOnce(&mut Wire)) {
        let i = self.wire_sel;
        if i < self.p.wires.len() {
            self.edit(|p| f(&mut p.wires[i]));
        }
    }

    /// Back to the row's own value (SELECT, or a second tap).
    pub fn reset(&mut self, f: F) {
        let (t, cur) = (self.track, self.cur);
        let tr0 = Track::default();
        self.gesture();
        match f {
            F::Tempo => self.edit(|p| p.bpm = 100),
            F::Swing => self.edit(|p| p.swing = 0),
            F::Key => self.edit(|p| p.root = 9),
            F::Scale => self.edit(|p| p.scale = 1),
            F::Len => {
                self.edit(|p| p.tracks[t].len = tr0.len);
                self.fit();
            }
            F::Level => self.edit(|p| p.tracks[t].level = tr0.level),
            F::Pan => self.edit(|p| p.tracks[t].pan = 0),
            F::Sound => self.edit(|p| p.tracks[t].sound = 0),
            F::Mute => self.edit(|p| p.tracks[t].mute = false),
            F::Solo => self.edit(|p| p.tracks[t].solo = false),
            F::Note => self.edit(|p| p.tracks[t].steps[cur].deg = 0),
            F::Ratchet => self.edit(|p| p.tracks[t].steps[cur].ratchet = 1),
            F::Chance => self.edit(|p| p.tracks[t].steps[cur].chance = 100),
            F::Cond => self.edit(|p| p.tracks[t].steps[cur].cond = Cond::Always),
            F::Nudge => self.edit(|p| p.tracks[t].steps[cur].nudge = 0),
            F::RuleA => {
                let i = self.rule_sel;
                if let Some(r) = self.rule() {
                    let d = r.kind.a_range().2 as i8;
                    self.edit(|p| p.tracks[t].rules[i].a = d);
                }
            }
            F::RuleB => {
                let i = self.rule_sel;
                if self.rule().is_some() {
                    self.edit(|p| p.tracks[t].rules[i].b = 0);
                }
            }
            F::RuleOn => {
                let i = self.rule_sel;
                if self.rule().is_some() {
                    self.edit(|p| p.tracks[t].rules[i].active = true);
                }
            }
            F::WireAmt => self.edit_wire(|w| w.amt = 50),
            F::LfoRate => self.edit(|p| p.lfo = 2),
            _ => {}
        }
    }

    pub fn add_rule(&mut self) {
        let t = self.track;
        if self.tr().rules.len() >= MAX_RULES {
            self.say("FOUR RULES IS THE MOST");
            return;
        }
        self.gesture();
        self.edit(|p| p.tracks[t].rules.push(Rule::new(RuleKind::Euclid)));
        self.rule_sel = self.tr().rules.len() - 1;
        self.say("RULE ADDED. THE STEPS BELOW ARE KEPT");
    }

    pub fn remove_rule(&mut self) {
        let (t, i) = (self.track, self.rule_sel);
        if i >= self.tr().rules.len() {
            return;
        }
        self.gesture();
        self.edit(|p| {
            p.tracks[t].rules.remove(i);
        });
        self.fit();
    }

    pub fn add_wire(&mut self) {
        if self.p.wires.len() >= MAX_WIRES {
            self.say("FOUR WIRES IS THE MOST");
            return;
        }
        self.gesture();
        // a new wire starts as the left hand moving this track's level, so it does something at once
        let mut w = Wire::new();
        w.dst = Dst::Level(self.track.min(TRACKS - 1)).code();
        self.edit(|p| p.wires.push(w));
        self.wire_sel = self.p.wires.len() - 1;
        self.say("WIRE ADDED");
    }

    pub fn remove_wire(&mut self) {
        let i = self.wire_sel;
        if i >= self.p.wires.len() {
            return;
        }
        self.gesture();
        self.edit(|p| {
            p.wires.remove(i);
        });
        self.fit();
    }

    // ------------------------------------------------------------------ presses

    pub fn press(&mut self, id: Id) {
        match id {
            Id::Play => self.play_toggle(),
            Id::Undo => {
                if !self.undo() {
                    self.say("NOTHING TO UNDO");
                }
            }
            Id::Redo => {
                if !self.redo() {
                    self.say("NOTHING TO REDO");
                }
            }
            Id::LayerTab(l) => self.set_layer(l),
            Id::ShareTab => self.view = View::Share,
            Id::GridTab => self.view = View::Grid,
            Id::Track(t) => {
                let t = t as usize;
                if t == self.track {
                    self.toggle_mute(t);
                } else {
                    self.select_track(t);
                }
            }
            Id::Step(i) => self.pad_step(i as usize),
            Id::Page => self.page_toggle(),
            Id::Row(f) => {
                self.focus_on(f);
                let twice = matches!(self.last_row, Some((g, at)) if g == f && self.frames.wrapping_sub(at) < 40);
                self.last_row = Some((f, self.frames));
                if f.is_action() {
                    self.adjust(f, 1, false);
                } else if twice {
                    self.reset(f);
                    self.say("BACK TO ITS DEFAULT");
                }
            }
            Id::Dec(f) => {
                self.focus_on(f);
                self.adjust(f, -1, false);
            }
            Id::Inc(f) => {
                self.focus_on(f);
                self.adjust(f, 1, false);
            }
            Id::Surprise => self.surprise(),
            Id::Mutate => self.mutate(),
            Id::Slot(n) => self.slot = (n as usize + 1).clamp(1, SLOTS),
            Id::Save => self.save_slot(),
            Id::Load => self.load_slot(),
            Id::Export => self.start_export(),
            Id::Sym(v) => self.type_symbol(v),
            Id::Back => {
                self.typed.pop();
            }
            Id::ClearCode => self.typed.clear(),
            Id::LoadCode => self.load_code(),
        }
    }

    // ------------------------------------------------------------------ touch

    /// Touch and mouse, in the panel's units; (-1, -1) is a release.
    pub fn pointer(&mut self, x: f32, y: f32) {
        if self.widgets.is_empty() {
            self.extra();
        }
        if x < 0.0 {
            // a short press that was neither a hold nor a paint is a tap: it switches the step
            if let Some(i) = self.down_step.take() {
                if !self.consumed {
                    self.press(Id::Step(i));
                }
            }
            self.down = false;
            self.paint = None;
            self.last_step = None;
            self.consumed = false;
            self.hold_ticks = 0;
            self.gesture();
            return;
        }
        let first = !self.down;
        self.down = true;
        let Some(w) = self.widgets.iter().rev().find(|w| inside(w.r, x, y)).copied() else { return };
        if first {
            self.gesture();
            if let Id::Step(i) = w.id {
                self.down_step = Some(i);
                self.hold_ticks = 0;
                self.consumed = false;
                self.last_step = Some(i);
            } else {
                self.press(w.id);
            }
        } else if let (Id::Step(i), Some(from)) = (w.id, self.down_step) {
            // a finger that slides onto another square paints: the first square decides on or off
            if self.last_step != Some(i) {
                self.last_step = Some(i);
                if self.paint.is_none() {
                    let a = self.page * 16 + from as usize;
                    let on = !self.tr().steps.get(a).map_or(false, |s| s.on);
                    self.paint = Some(on);
                    self.consumed = true;
                    self.set_step(a, on);
                }
                if let Some(on) = self.paint {
                    self.set_step(self.page * 16 + i as usize, on);
                }
            }
        }
    }

    // ------------------------------------------------------------------ hardware

    fn handle(&mut self, input: &Input) {
        if self.layout.is_snap() {
            // the SNAP has its own keys: the pads, F1 to F4, - and +, SHIFT, HOME, PLAY and REC (snap.rs)
            crate::snap_input::SnapApp::snap_tick(self, &crate::snap_input::Keys::from_input(input));
            return;
        }
        let l1 = input.shoulders[0];
        if input.shoulder_press[1] {
            let l = self.layer.step(if l1 { -1 } else { 1 });
            self.set_layer(l);
        }
        if input.knob1_press {
            self.press(Id::Play);
        }
        if input.knob2_press {
            self.select_track((self.track + 1) % TRACKS);
        }
        if input.navigation_steps != 0 && self.view == View::Grid {
            self.focus_vertical(input.navigation_steps.signum());
        }
        let f = self.focused();
        if input.nav_select && self.view == View::Grid {
            if f.is_action() {
                self.adjust(f, 1, false);
            } else {
                self.reset(f);
                self.say("BACK TO ITS DEFAULT");
            }
        }
        if self.view == View::Grid {
            if input.dial1() != 0 {
                self.adjust(f, input.dial1(), true);
            }
            if input.dial2() != 0 {
                self.adjust(f, input.dial2(), false);
            }
        }
        for i in 0..16 {
            if input.grid[i] && !self.prev_pads[i] && self.view == View::Grid {
                // L1 + a pad always switches the step, whatever layer is open
                if l1 && self.layer == Layer::Shape {
                    self.gesture();
                    self.toggle_step(self.page * 16 + i);
                } else {
                    self.pad_step(i);
                }
            }
        }
        self.prev_pads = input.grid;
    }

    pub fn lights(&self) -> [PadColor; 16] {
        let mut out = [PadColor::Off; 16];
        let t = self.track;
        let len = self.tr().len as usize;
        let head = self.sh.gstep.load(Relaxed);
        let head = if head >= 0 && self.transport.running() { Some(head as usize % len) } else { None };
        for i in 0..16 {
            let step = self.page * 16 + i;
            if step >= len {
                continue;
            }
            let on = self.p.tracks[t].steps[step].on;
            out[i] = if head == Some(step) { PadColor::Yellow } else if on { PadColor::Green } else { PadColor::Off };
        }
        out
    }
}

impl WeaveApp {
    fn slide_with<R>(&mut self, f: impl FnOnce(&mut dyn crate::app::play_kit::PlayHost) -> R) -> R {
        f(&mut slide::Host(self))
    }

    /// Points the slide's theme file at another folder (tests).
    #[cfg(test)]
    pub fn set_slide_dir(&mut self, dir: std::path::PathBuf) {
        if let Some(s) = self.slide.as_mut() {
            s.set_dir(dir);
        }
    }

    /// A finger landing on HOME's own keys (a track, a step, play, the page). True when one took it.
    fn home_key(&mut self, x: f32, y: f32) -> bool {
        let Some(s) = self.slide.as_ref() else { return false };
        if s.scroll.abs() > 0.5 {
            return false;
        }
        match slide::key_at(x, y) {
            Some(slide::Key::Track(t)) => self.select_track(t),
            Some(slide::Key::Step(i)) => {
                let st = self.page * 16 + i;
                if st < self.tr().len as usize {
                    self.cur = st;
                    self.toggle_step(st);
                }
            }
            Some(slide::Key::Play) => self.play_toggle(),
            Some(slide::Key::Page) => self.page_toggle(),
            None => return false,
        }
        true
    }
}

impl App for WeaveApp {
    fn wants_fullscreen(&self) -> bool {
        self.slide.is_some()
    }
    fn wide(&self) -> Option<&'static crate::ui_kit::pan::WideSpec> {
        self.slide.as_ref().map(|s| s.spec.wide)
    }
    fn wide_modal(&self) -> bool {
        self.slide.is_some()
    }
    fn platter(&self) -> Option<crate::platter::Motor> {
        self.slide.as_ref().map(|s| s.motor)
    }
    fn paint_window(&mut self, _view_x: i32, _w: i32, _h: i32) -> Vec<u8> {
        let live = slide::live(self);
        match self.slide.take() {
            Some(s) => {
                let out = self.slide_with(|h| s.paint(&*h, live));
                self.slide = Some(s);
                out
            }
            None => Vec::new(),
        }
    }
    /// HOME's own keys answer first (the finger stays theirs until it lifts); everything else is the slide's.
    fn slint_pointer_wide(&mut self, x: f32, y: f32, _view_x: f32) -> bool {
        if self.slide.is_none() {
            return false;
        }
        let lift = x < 0.0 || y < 0.0;
        if self.key_down {
            if lift {
                self.key_down = false;
            }
            return true;
        }
        if !lift && !self.slide_down && self.home_key(x, y) {
            self.key_down = true;
            return true;
        }
        self.slide_down = !lift;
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
            return (0..slide::NUM).map(|i| crate::app::Setting { label: self.slide_label(i), value: self.slide_value(i) }).collect();
        }
        self.slint_rows().into_iter().map(|(label, value, _)| crate::app::Setting { label, value }).collect()
    }
    fn instance_params(&self) -> Vec<crate::app::Param> {
        let p = |label: &str, value: String, norm: f32| crate::app::Param { label: label.to_string(), value, norm: Some(norm) };
        vec![
            p("Key", ROOT_NAMES[self.p.root as usize % 12].to_string(), self.p.root as f32 / 11.0),
            p("Scale", SCALES[self.p.scale as usize % SCALES.len()].0.to_string(), self.p.scale as f32 / (SCALES.len() - 1) as f32),
            p("Tempo", format!("{} BPM", self.p.bpm), (self.p.bpm as f32 - 40.0) / 180.0),
            p("Swing", format!("{}%", self.p.swing), self.p.swing as f32 / 40.0),
        ]
    }
    fn restore_params(&mut self, saved: &[crate::app::Param]) {
        for s in saved {
            let Some(n) = s.norm.filter(|n| n.is_finite()).map(|n| n.clamp(0.0, 1.0)) else { continue };
            match s.label.as_str() {
                "Key" => self.p.root = (n * 11.0).round() as u8,
                "Scale" => self.p.scale = (n * (SCALES.len() - 1) as f32).round() as u8,
                "Tempo" => self.p.bpm = (40.0 + n * 180.0).round() as u8,
                "Swing" => self.p.swing = SWINGS[((n * 4.0).round() as usize).min(4)],
                _ => {}
            }
        }
        self.sync();
    }
    fn play_surface(&self) -> bool {
        true
    }
    fn owns_shoulders(&self) -> bool {
        true
    }
    fn hint(&self) -> String {
        "PADS TOGGLE STEPS \u{B7} UP/DOWN PICK \u{B7} LEFT/RIGHT CHANGE \u{B7} R1 NEXT LAYER".to_string()
    }
    fn needs_background_audio(&self) -> bool {
        self.running() == Some(true) || self.sh.meters[TRACKS].get() > 0.002
    }
    fn on_enter(&mut self) {}
    fn on_exit(&mut self) {
        self.down = false;
        self.down_step = None;
        self.prev_pads = [false; 16];
        self.snap.map.reset();
        if self.dirty {
            let _ = files::save_to(&self.dir, 0, &self.p);
            self.dirty = false;
        }
    }
    fn grid_led_overlay(&self) -> [PadColor; 16] {
        self.lights()
    }
    fn running(&self) -> Option<bool> {
        Some(self.transport.running())
    }
    fn transport_action(&self) -> Option<&'static str> {
        Some(if self.transport.running() { "STOP" } else { "PLAY" })
    }
    fn toggle_running(&mut self) {
        self.play_toggle();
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
        SlintExtra::Daw(self.extra())
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        let row = |a: &str, b: String| (a.to_string(), b, false);
        vec![
            row("Key", self.value(F::Key)),
            row("Scale", self.value(F::Scale)),
            row("Tempo", self.value(F::Tempo)),
            row("Swing", self.value(F::Swing)),
            row("Track", TRACK_LONG[self.track].to_string()),
            row("Track length", self.value(F::Len)),
            row("Track level", self.value(F::Level)),
            row("Track pan", self.value(F::Pan)),
            row("Track sound", self.value(F::Sound)),
        ]
    }
    fn slint_row_shapes(&self) -> Vec<RowShape> {
        let t = self.tr();
        vec![
            RowShape::choice(self.p.root as usize, 12),
            RowShape::choice(self.p.scale as usize, SCALES.len()),
            RowShape::slider(self.p.bpm as f32, 40.0, 220.0),
            RowShape::choice(SWINGS.iter().position(|s| *s >= self.p.swing).unwrap_or(0), SWINGS.len()),
            RowShape::choice(self.track, TRACKS),
            RowShape::slider(t.len as f32, 1.0, MAXLEN as f32),
            RowShape::Slider((t.level as f32 / 100.0).clamp(0.0, 1.0)),
            RowShape::slider(t.pan as f32, -8.0, 8.0),
            RowShape::choice(t.sound as usize, SOUND_COUNT),
        ]
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        if self.slide.is_some() {
            // the slide's settings are its controls, in its own order
            if index < slide::NUM {
                crate::app::play_kit::PlayHost::kit_edit(&mut slide::Host(self), index, delta);
            }
            return;
        }
        let d = delta.signum();
        let f = [F::Key, F::Scale, F::Tempo, F::Swing, F::Len, F::Len, F::Level, F::Pan, F::Sound];
        match index {
            4 => self.select_track((self.track as i32 + d).rem_euclid(TRACKS as i32) as usize),
            i if i < f.len() => self.adjust(f[i], delta, delta.abs() > 1),
            _ => {}
        }
    }
    fn tick(&mut self, input: &Input) {
        // The slide takes the platter, R1, K1, K2 and the D-pad; the rest (pads, hands, saves) runs as on the panel.
        let stripped;
        let input = if let Some(mut s) = self.slide.take() {
            self.slide_with(|h| s.tick(h, input));
            self.slide = Some(s);
            stripped = crate::ui_kit::slide_kit::Slide::strip(input);
            &stripped
        } else {
            input
        };
        self.frames = self.frames.wrapping_add(1);
        if !self.status.is_empty() {
            self.status_age += 1;
            if self.status_age > 240 {
                self.status.clear();
            }
        }
        for f in self.pad_flash.iter_mut() {
            *f = f.saturating_sub(1);
        }
        // the player's hands and the wheel reach the wires
        let quiet = input.performance_off;
        self.sh.hand[0].set(if quiet { 0.0 } else { input.hands[0].clamp(0.0, 1.0) });
        self.sh.hand[1].set(if quiet { 0.0 } else { input.hands[1].clamp(0.0, 1.0) });
        self.sh.wheel.set(input.mod_wheel.clamp(0.0, 1.0));
        // a finger that rests on a step holds it: the step is picked and SHAPE opens
        if let Some(i) = self.down_step {
            if !self.consumed {
                self.hold_ticks += 1;
                if self.hold_ticks >= HOLD_TICKS {
                    self.consumed = true;
                    let step = self.page * 16 + i as usize;
                    if step < self.tr().len as usize {
                        self.cur = step;
                        self.set_layer(Layer::Shape);
                        self.say("HELD: THIS STEP IS YOURS TO SHAPE");
                    }
                }
            }
        }
        self.handle(input);
        self.poll_export();
        // A pattern that has changed is kept as the AUTO slot every few seconds, so a pulled plug costs seconds.
        if self.dirty {
            self.since_save += 1;
            if self.since_save > 900 {
                self.since_save = 0;
                if files::save_to(&self.dir, 0, &self.p).is_ok() {
                    self.dirty = false;
                }
            }
        }
    }
    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        self.wiring.take().map(|w| Box::new(WeaveProcessor::new(w)) as Box<dyn AudioProcessor>)
    }
    fn draw(&mut self, fb: &mut FrameBuffer) {
        Rectangle::new(Point::new(0, 0), Size::new(WIDTH as u32, HEIGHT as u32)).into_styled(PrimitiveStyle::with_fill(BG)).draw(fb).ok();
        Text::new(NAME, Point::new(16, 30), MonoTextStyle::new(&SPLEEN_16X32, INKC)).draw(fb).ok();
        let ink = MonoTextStyle::new(&SPLEEN_6X12, INKC);
        let dim = MonoTextStyle::new(&SPLEEN_6X12, DIM);
        let lines = [
            format!("{}   Track {}   {}", self.layer.name(), TRACK_LONG[self.track], self.p.key_name()),
            format!("Tempo {}   {}   {} hits", self.p.bpm, if self.transport.running() { "playing" } else { "stopped" }, self.p.hits()),
        ];
        for (i, l) in lines.iter().enumerate() {
            Text::new(l, Point::new(16, 60 + i as i32 * 16), ink).draw(fb).ok();
        }
        Text::new(&self.hint(), Point::new(16, 340), dim).draw(fb).ok();
    }
}

pub struct WeaveProcessor {
    w: Wiring,
    eng: Engine,
    l: [f32; MAXB],
    r: [f32; MAXB],
    mono: [f32; MAXB],
}

impl WeaveProcessor {
    pub fn new(w: Wiring) -> WeaveProcessor {
        WeaveProcessor { w, eng: Engine::new(48_000.0), l: [0.0; MAXB], r: [0.0; MAXB], mono: [0.0; MAXB] }
    }
}

impl AudioProcessor for WeaveProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        let ch = channels.max(1);
        let frames = buffer.len() / ch;
        if frames == 0 {
            return;
        }
        let snap = self.w.clock.snap();
        let master = (self.w.mix_level.get() + self.w.ext_mix_level.get()).clamp(0.0, 2.0);
        self.w.sh.jack[0].set(self.w.jack[0].get().clamp(0.0, 1.0));
        self.w.sh.jack[1].set(self.w.jack[1].get().clamp(0.0, 1.0));
        let mut done = 0;
        while done < frames {
            let n = (frames - done).min(MAXB);
            let sub = Snap { beat: snap.beat_at(done, sample_rate), ..snap };
            self.eng.render(&self.w.sh, &sub, sample_rate, &mut self.l[..n], &mut self.r[..n]);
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
        self.w.clock.end_block(frames, sample_rate);
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    let mut app = WeaveApp::new(Clock::shared(), ctx.get(), ctx.get(), ctx.get());
    app.slide = Some(crate::ui_kit::slide_kit::Slide::new(&slide::SPEC));
    Box::new(app)
}

/// A fresh app with its slide up, for the slide's tests.
#[cfg(test)]
pub fn slide_test_app() -> WeaveApp {
    let mut app = WeaveApp::new(Clock::shared(), Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()));
    app.slide = Some(crate::ui_kit::slide_kit::Slide::new(&slide::SPEC));
    app
}
