//! Analog Drums: one drum machine that is six of them.
//!
//! Six kits modelled on the classic analog and sample-based rhythm machines
//! (neutral names on screen; the models are in docs/DRUMS.md). Sixteen voices
//! per kit, each built by real synthesis (`dsp.rs`, `kits.rs`): pinged
//! bridged-T resonators, swept VCOs, filtered noise, six-square metal banks,
//! clap bursts, a scraped guiro. No recording is played.
//!
//! The sequencer follows the device clock (the Tempo app's), is sample
//! accurate, and has 16 patterns of up to 64 steps, per-step accent, ratchet
//! and flam, a global accent lane, swing, a song chain, tap-write (record
//! while it plays, quantised) and step-write, mute and solo.
//!
//! It is modular: notes in (General MIDI / Roland drum map) play the voices;
//! every voice has Trig, Level, Tune and Decay inputs, there are Accent,
//! Accent Gate and Run inputs; every voice has a gate output and there are
//! step-clock and accent outputs; the mix and each voice are audio outputs.
//!
//! Screen: four views (R1 cycles), drawn as data and shown by the shared DAW
//! panel (`ui.rs`). Everything is reachable by touch and by the D-pad.

// The Slint shell (an example binary) reaches the screen and pointer code; the
// simulator binary does not, so some of it looks unused to this build.
#![allow(dead_code)]

pub mod bass;
pub mod dsp;
pub mod engine;
pub mod kits;
pub mod panels;
pub mod persist;
pub mod slide;
pub mod ui;

#[cfg(test)]
pub(crate) mod tests;
#[cfg(test)]
mod preset_tests;

use crate::app::{App, DawExtra, Input, SlintExtra};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::clock::{Clock, Transport, TransportMode};
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::led_output::PadColor;
use crate::mixer_bus::MixerBus;
use crate::modbus::{GateJack, ModBus};
use crate::note_bus::NoteBus;
use crate::spleen_fonts::{SPLEEN_16X32, SPLEEN_6X12};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use embedded_graphics::text::Text;
use engine::*;
use kits::{Kit, KITS, VOICES};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;
use ui::*;

pub const NAME: &str = "Analog Drums";
pub const ID: &str = "analog_drums";

const BG: Rgb565 = Rgb565::new(2, 4, 6);
const INKC: Rgb565 = Rgb565::new(28, 56, 28);
const DIM: Rgb565 = Rgb565::new(12, 24, 16);

/// What a tap or a SELECT writes into a step.
pub const TYPES: [(&str, u8); 6] = [("STEP", ST_ON), ("ACCENT", ST_ON | ST_ACC), ("RATCHET 2", ST_ON | (1 << 2)), ("RATCHET 3", ST_ON | (2 << 2)), ("RATCHET 4", ST_ON | (3 << 2)), ("FLAM", ST_ON | ST_FLAM)];
const GLOBALS: [&str; 8] = ["ACCENT", "SWING", "DRIFT", "DRIVE", "OUT FILTER", "COMP", "FLAM LEVEL", "FLAM GAP"];
const GLOBAL_DEFAULT: [f32; 8] = [0.7, 0.0, 0.25, 0.0, 1.0, 0.0, 0.5, 0.2];
/// The bass knobs that also appear in the app's settings rows.
const BASS_ROWS: [usize; 8] = [bass::P_CUTOFF, bass::P_RESO, bass::P_ENVMOD, bass::P_DECAY, bass::P_ACCENT, bass::P_OVERDRIVE, bass::P_DLYSEND, bass::P_LEVEL];
const LAYERS: [&str; 3] = ["STEPS", "PLAY", "PATTERN"];

pub fn pattern_name(i: usize) -> String {
    format!("{}{}", ['A', 'B', 'C', 'D'][(i / 4).min(3)], i % 4 + 1)
}

/// The fixed port names (the same for every kit).
pub fn short(v: usize) -> &'static str {
    kits::short(Kit::Boom8, v)
}
pub fn audio_names() -> Vec<String> {
    let mut v = vec![NAME.to_string()];
    v.extend((0..VOICES).map(|i| format!("{NAME}: {}", short(i))));
    v.push(format!("{NAME}: Bass"));
    v
}

#[derive(Clone, Copy, Debug)]
struct Drag {
    id: Id,
    r: R,
    /// A knob drag: where the finger went down and the value then (the knob follows the finger's travel).
    y0: f32,
    n0: f32,
    knob: bool,
}

/// A pattern on the clipboard: the drum steps, locks and chance, the bass line and the lengths.
#[derive(Clone)]
pub struct Clip {
    steps: Vec<u8>,
    locks: Vec<u8>,
    chance: Vec<u8>,
    bass: Vec<u16>,
    blen: usize,
    len: usize,
}

pub struct DrumApp {
    pub sh: Arc<Shared>,
    /// Own (the default): the drum machine's own run state and tempo, started here; Follow: the device transport.
    pub clock: Arc<Transport>,
    wiring: Option<Wiring>,
    run_jack: GateJack,
    run_was: bool,
    pub view: View,
    pub layer: usize,
    pub voice: usize,
    pub cur_step: usize,
    pub cur_lane: usize,
    pub step_type: usize,
    pub edit_pat: usize,
    clip: Option<Clip>,
    taps: Vec<std::time::Instant>,
    clear_armed: u32,
    pub step_write: bool,
    pub slot: usize,
    /// Where this instance keeps its banks (`saves/analog_drums`, or `analog_drums-2` for copy 2).
    bank_dir: std::path::PathBuf,
    pub status: String,
    status_age: u32,
    pub focus: Option<Id>,
    pub widgets: Vec<Wid>,
    drag: Option<Drag>,
    down: bool,
    paint: Option<bool>,
    last_cell: Option<(u8, u8)>,
    prev_pads: [bool; 16],
    pub voice_win: usize,
    frames: u32,
    /// The bass line's cursor step, the seed of the next random line, the next preset.
    pub acid_cur: usize,
    acid_seed: u32,
    preset: usize,
    bass_route: crate::note_bus::NoteRoute,
    /// The slide (`slide_kit`); `None`: the DAW panel and its menu (the registry's `create` sets it).
    slide: Option<crate::ui_kit::slide_kit::Slide>,
}

impl DrumApp {
    pub fn new(clock: Arc<Clock>, modbus: Arc<ModBus>, audio_bus: Arc<AudioBus>, mixer_bus: Arc<MixerBus>, notes: Option<Arc<NoteBus>>) -> DrumApp {
        let sh = Arc::new(Shared::new());
        let (mix_level, ext_mix_level) = mixer_bus.register(NAME, &modbus);
        let reserve = |b: Arc<std::sync::Mutex<Vec<f32>>>| {
            b.lock().unwrap().reserve(16_384);
            b
        };
        let bus_mix = reserve(audio_bus.register(NAME));
        let bus_voice: Vec<_> = (0..VOICES).map(|v| reserve(audio_bus.register(format!("{NAME}: {}", short(v))))).collect();
        let trig = (0..VOICES).map(|v| GateJack::register(&modbus, &format!("{NAME}: {} Trig", short(v)))).collect();
        let lvl_cv = (0..VOICES).map(|v| modbus.register(format!("{NAME}: {} Level", short(v)))).collect();
        let tune_cv = (0..VOICES).map(|v| modbus.register(format!("{NAME}: {} Tune", short(v)))).collect();
        let decay_cv = (0..VOICES).map(|v| modbus.register(format!("{NAME}: {} Decay", short(v)))).collect();
        let accent_cv = modbus.register(format!("{NAME}: Accent"));
        let acc_gate = GateJack::register(&modbus, &format!("{NAME}: Accent Gate"));
        let run_jack = GateJack::register(&modbus, &format!("{NAME}: Run"));
        let out_gate = (0..VOICES).map(|v| modbus.declare_source(ID, &format!("{NAME}: {} Gate", short(v))).expect("room on the mod bus")).collect();
        let out_step = modbus.declare_source(ID, &format!("{NAME}: Step Clock")).expect("room on the mod bus");
        let out_accent = modbus.declare_source(ID, &format!("{NAME}: Accent Step")).expect("room on the mod bus");
        let bass_cv: Vec<_> = bass::CV_PARAMS.iter().map(|(_, n)| modbus.register(format!("{NAME}: Bass {n}"))).collect();
        let bass_gate = modbus.declare_source(ID, &format!("{NAME}: Bass Gate")).expect("room on the mod bus");
        let bus_bass = reserve(audio_bus.register(format!("{NAME}: Bass")));
        let bass_name = format!("{NAME} Bass");
        let inbox = notes.as_ref().and_then(|b| b.register_instrument(ID, NAME));
        let bass_inbox = notes.as_ref().and_then(|b| b.register_instrument(ID, &bass_name));
        let (bass_route, bass_out) = crate::note_bus::NoteRoute::new(notes.clone(), &bass_name, ID, false);
        let clock = Arc::new(Transport::new(clock));
        let wiring = Wiring { sh: Arc::clone(&sh), clock: Arc::clone(&clock), modbus: Arc::clone(&modbus), inbox, trig, acc_gate, lvl_cv, tune_cv, decay_cv, accent_cv, out_gate, out_step, out_accent, mix_level, ext_mix_level, bus_mix, bus_voice, bass_cv, bass_gate, bus_bass, bass_inbox, bass_out };
        let mut app = DrumApp {
            sh,
            clock,
            wiring: Some(wiring),
            run_jack,
            run_was: false,
            view: View::Seq,
            layer: 0,
            voice: 0,
            cur_step: 0,
            cur_lane: 0,
            step_type: 0,
            edit_pat: 0,
            clip: None,
            taps: Vec::new(),
            clear_armed: 0,
            step_write: false,
            slot: 1,
            bank_dir: persist::dir_for(&crate::util::instance::save_key("analog_drums")),
            status: String::new(),
            status_age: 0,
            focus: None,
            widgets: Vec::new(),
            drag: None,
            down: false,
            paint: None,
            last_cell: None,
            prev_pads: [false; 16],
            voice_win: 0,
            frames: 0,
            acid_cur: 0,
            acid_seed: 0x5EED_0303,
            preset: 0,
            bass_route,
            slide: None,
        };
        app.demo_pattern();
        app
    }

    /// This app with its slide up.
    pub fn with_slide(mut self) -> Self {
        self.slide = Some(crate::ui_kit::slide_kit::Slide::new(&slide::SPEC));
        self
    }

    /// What the slide's pictures read besides the controls.
    fn slide_live(&self) -> crate::ui_kit::slide_kit::Live {
        slide::live(self)
    }

    fn slide_with<R>(&mut self, f: impl FnOnce(&mut dyn crate::app::play_kit::PlayHost) -> R) -> R {
        f(self)
    }

    /// Points the slide's theme file at another folder (tests).
    #[cfg(test)]
    pub fn set_slide_dir(&mut self, dir: std::path::PathBuf) {
        if let Some(s) = self.slide.as_mut() {
            s.set_dir(dir);
        }
    }

    /// A first beat on pattern A1 so a fresh machine has something to play.
    fn demo_pattern(&mut self) {
        let sh = &self.sh;
        for s in [0usize, 4, 8, 12] {
            sh.set_step(0, 0, s, ST_ON);
        }
        for s in [4usize, 12] {
            sh.set_step(0, 1, s, ST_ON);
        }
        for s in (0..16).step_by(2) {
            sh.set_step(0, 7, s, ST_ON);
        }
        sh.set_step(0, 8, 14, ST_ON);
        sh.set_step(0, ACCENT_LANE, 0, ST_ON);
    }

    fn say(&mut self, s: impl Into<String>) {
        self.status = s.into();
        self.status_age = 0;
    }

    pub fn bpm(&self) -> f32 {
        self.clock.bpm()
    }
    fn len(&self) -> usize {
        self.sh.plen(self.edit_pat)
    }
    fn page(&self) -> usize {
        self.cur_step / 16
    }
    fn playing_here(&self) -> bool {
        self.clock.running() && self.sh.playhead.load(Relaxed) != NONE && self.sh.play_pat.load(Relaxed) as usize == self.edit_pat
    }

    pub fn set_view(&mut self, v: View) {
        self.view = v;
        self.drag = None;
        self.focus = match v {
            View::Seq => None,
            View::Sound => Some(Id::Voice(self.voice as u8)),
            View::Pattern => Some(Id::Pat(self.edit_pat as u8)),
            View::Kit => Some(Id::KitSel(self.sh.kit.load(Relaxed))),
            View::Locks => Some(Id::LStep((self.cur_step % 16) as u8)),
            View::Machine => Some(Id::MKnob(0)),
            View::Acid => Some(Id::AStep(self.acid_cur.min(15) as u8)),
        };
    }

    pub fn select_voice(&mut self, v: usize) {
        self.voice = v.min(VOICES - 1);
        self.cur_lane = self.voice;
        self.voice_win = self.voice / 8;
    }

    // ---- values -------------------------------------------------------------

    pub fn global_get(&self, i: usize) -> f32 {
        let s = &self.sh;
        match i {
            0 => s.accent.get(),
            1 => s.swing.get() / 0.4,
            2 => s.drift.get(),
            3 => s.drive.get(),
            4 => s.filter.get(),
            5 => s.comp.get(),
            6 => s.flam_level.get(),
            _ => s.flam_gap.get(),
        }
    }
    pub fn global_set(&self, i: usize, x: f32) {
        let x = x.clamp(0.0, 1.0);
        let s = &self.sh;
        match i {
            0 => s.accent.set(x),
            1 => s.swing.set(x * 0.4),
            2 => s.drift.set(x),
            3 => s.drive.set(x),
            4 => s.filter.set(x),
            5 => s.comp.set(x),
            6 => s.flam_level.set(x),
            _ => s.flam_gap.set(x),
        }
    }
    fn global_text(&self, i: usize) -> String {
        let x = self.global_get(i);
        match i {
            1 => format!("{:.0}%", 50.0 + x * 20.0),
            4 => {
                let hz = 200.0 * 100f32.powf(x);
                if hz >= 1000.0 {
                    format!("{:.1}k", hz / 1000.0)
                } else {
                    format!("{hz:.0}")
                }
            }
            7 => format!("{:.0} ms", 8.0 + x * 80.0),
            _ => format!("{:.0}%", x * 100.0),
        }
    }
    pub fn dial_text(&self, i: usize) -> String {
        let x = self.sh.dial(self.voice, i);
        match i {
            0 => format!("{:+.1} st", (x - 0.5) * 24.0 * if self.voice < 5 { 0.6 } else { 0.5 }),
            1 => format!("x{:.2}", 3f32.powf((x - 0.5) * 2.0)),
            4 => format!("{:.0}%", x * 100.0),
            _ => format!("{:.0}%", x * 100.0),
        }
    }
    fn pan_text(&self) -> String {
        let p = self.sh.pan[self.voice].get();
        if p.abs() < 0.03 {
            "C".into()
        } else if p < 0.0 {
            format!("L{:.0}", -p * 100.0)
        } else {
            format!("R{:.0}", p * 100.0)
        }
    }

    /// The 0..1 position of a draggable widget's value.
    fn norm_of(&self, id: Id) -> f32 {
        if let Some(x) = self.extra_norm(id) {
            return x;
        }
        match id {
            Id::Dial(i) => self.sh.dial(self.voice, i as usize),
            Id::Pan => (self.sh.pan[self.voice].get() + 1.0) * 0.5,
            Id::Global(i) => self.global_get(i as usize),
            Id::Lock(k) => self.lock_norm(k as usize),
            _ => 0.0,
        }
    }
    fn set_norm(&mut self, id: Id, x: f32) {
        let x = x.clamp(0.0, 1.0);
        if self.extra_set(id, x) {
            return;
        }
        match id {
            Id::Dial(i) => self.sh.set_dial(self.voice, i as usize, x),
            Id::Pan => self.sh.pan[self.voice].set(x * 2.0 - 1.0),
            Id::Global(i) => self.global_set(i as usize, x),
            Id::Lock(k) => self.set_lock_norm(k as usize, x),
            _ => {}
        }
    }
    fn adjust(&mut self, id: Id, clicks: i32) {
        let step = match id {
            Id::Global(1) => 0.02,
            _ => 0.02,
        };
        if let Id::ASel(p) = id {
            let n = [(bass::P_WAVE, 2), (bass::P_SWEEP, 3)].iter().find(|(q, _)| *q == p as usize).map_or(5, |t| t.1);
            for _ in 0..if clicks > 0 { 1 } else { n - 1 } {
                self.press_extra(id);
            }
            return;
        }
        let x = self.norm_of(id) + clicks as f32 * step;
        self.set_norm(id, x);
        if matches!(id, Id::Dial(_)) {
            self.audition();
        } else {
            self.extra_audition(id);
        }
    }
    fn reset_value(&mut self, id: Id) {
        if self.extra_reset(id) {
            return;
        }
        match id {
            Id::Dial(i) => {
                let d = kits::defaults(self.sh.kit(), self.voice)[i as usize];
                self.sh.set_dial(self.voice, i as usize, d);
            }
            Id::Pan => self.sh.pan[self.voice].set(0.0),
            Id::Global(i) => self.global_set(i as usize, GLOBAL_DEFAULT[i as usize]),
            Id::Lock(k) => self.unlock(k as usize),
            _ => {}
        }
    }

    // ---- parameter locks and chance of the selected step -----------------------

    /// The step the LOCKS view edits: (pattern, voice, step).
    pub fn lock_target(&self) -> (usize, usize, usize) {
        (self.edit_pat, self.voice, self.cur_step.min(self.len() - 1))
    }
    /// Where a lock tile's value sits: the lock, else what the step uses today (the voice's dial / always).
    fn lock_norm(&self, k: usize) -> f32 {
        let (p, v, s) = self.lock_target();
        if k == 3 {
            return self.sh.chance(p, v, s) as f32 / 100.0;
        }
        self.sh.lock(p, v, s, k).unwrap_or_else(|| self.sh.dial(v, [0, 1, 4][k]))
    }
    fn set_lock_norm(&mut self, k: usize, x: f32) {
        let (p, v, s) = self.lock_target();
        if k == 3 {
            self.sh.set_chance(p, v, s, (x.clamp(0.0, 1.0) * 100.0).round() as u8);
        } else {
            self.sh.set_lock(p, v, s, k, Some(x.clamp(0.0, 1.0)));
        }
    }
    /// Takes one lock off (chance back to always).
    fn unlock(&mut self, k: usize) {
        let (p, v, s) = self.lock_target();
        if k == 3 {
            self.sh.set_chance(p, v, s, NO_CHANCE);
        } else {
            self.sh.set_lock(p, v, s, k, None);
        }
    }
    fn lock_text(&self, k: usize) -> String {
        let (p, v, s) = self.lock_target();
        if k == 3 {
            let c = self.sh.chance(p, v, s);
            return if c == NO_CHANCE { "ALWAYS".into() } else { format!("{c}%") };
        }
        match self.sh.lock(p, v, s, k) {
            None => "OFF".into(),
            Some(x) => match k {
                0 => format!("{:+.1} st", (x - 0.5) * 24.0 * if v < 5 { 0.6 } else { 0.5 }),
                1 => format!("x{:.2}", 3f32.powf((x - 0.5) * 2.0)),
                _ => format!("{:.0}%", x * 100.0),
            },
        }
    }

    fn audition(&mut self) {
        self.sh.hit(self.voice, 0.9, false, false);
    }

    // ---- actions ------------------------------------------------------------

    /// Writes (or clears) a step. `paint` sets the state a drag is painting.
    fn write_step(&mut self, lane: usize, s: usize, paint: Option<bool>) -> Option<bool> {
        if s >= self.len() || lane >= LANES {
            return None;
        }
        let want = if lane == ACCENT_LANE { ST_ON } else { TYPES[self.step_type].1 };
        let cur = self.sh.step(self.edit_pat, lane, s);
        let new = match paint {
            Some(true) => want,
            Some(false) => 0,
            None => {
                if cur == want {
                    0
                } else {
                    want
                }
            }
        };
        self.sh.set_step(self.edit_pat, lane, s, new);
        if new != 0 && lane < VOICES && !self.clock.running() {
            self.sh.hit(lane, 0.9, new & ST_ACC != 0, false);
        }
        Some(new != 0)
    }

    pub fn press(&mut self, id: Id) {
        if self.press_extra(id) {
            return;
        }
        match id {
            Id::Tab(v) => self.set_view(v),
            Id::Play => self.clock.toggle(),
            Id::Rec => {
                let on = !self.sh.rec.load(Relaxed);
                self.sh.rec.store(on, Relaxed);
                self.say(if on { "RECORD ON: PLAY PADS WHILE IT RUNS" } else { "RECORD OFF" });
            }
            Id::TempoDown => self.clock.set_bpm((self.bpm() - 1.0).max(crate::clock::MIN_BPM)),
            Id::TempoUp => self.clock.set_bpm((self.bpm() + 1.0).min(crate::clock::MAX_BPM)),
            Id::Step(l, s) => {
                self.cur_lane = l as usize;
                self.cur_step = s as usize;
                if (l as usize) < VOICES {
                    self.voice = l as usize;
                }
                self.focus = None;
                self.paint = self.write_step(l as usize, s as usize, None);
            }
            Id::Row(l) => {
                self.select_voice(l as usize);
                self.focus = None;
                self.audition();
            }
            Id::VoiceWin => {
                self.voice_win = 1 - self.voice_win;
                self.cur_lane = self.voice_win * 8;
                self.voice = self.cur_lane;
            }
            Id::Page(p) => self.cur_step = (p as usize * 16).min(self.len() - 1),
            Id::StepType => self.step_type = (self.step_type + 1) % TYPES.len(),
            Id::Voice(v) => {
                self.select_voice(v as usize);
                self.audition();
            }
            Id::Dial(_) | Id::Audition => self.audition(),
            Id::Pan | Id::Global(_) => {}
            Id::Mute => {
                let m = &self.sh.mute[self.voice];
                m.store(!m.load(Relaxed), Relaxed);
            }
            Id::Solo => {
                let m = &self.sh.solo[self.voice];
                m.store(!m.load(Relaxed), Relaxed);
            }
            Id::ResetVoice => {
                let d = kits::defaults(self.sh.kit(), self.voice);
                for i in 0..5 {
                    self.sh.set_dial(self.voice, i, d[i]);
                }
                self.sh.pan[self.voice].set(0.0);
                self.say("VOICE BACK TO ITS DEFAULTS");
            }
            Id::LStep(s) => {
                self.cur_step = (self.page() * 16 + s as usize).min(self.len() - 1);
                self.focus = Some(id);
            }
            Id::Lock(_) => {}
            Id::LockClear => {
                let (p, v, s) = self.lock_target();
                self.sh.clear_step_locks(p, v, s);
                self.say("LOCKS AND CHANCE OF THIS STEP CLEARED");
            }
            Id::Rate => {
                let n = (self.sh.rate.load(Relaxed) as usize + 1) % RATES.len();
                self.sh.rate.store(n as u8, Relaxed);
                self.say(format!("STEP RATE {} OF THE SHARED CLOCK", RATES[n].0));
            }
            Id::Pat(p) => self.choose_pattern(p as usize),
            Id::Copy => {
                let p = self.edit_pat;
                let sh = &self.sh;
                let steps: Vec<u8> = (0..LANES).flat_map(|l| (0..MAXSTEPS).map(move |s| (l, s))).map(|(l, s)| sh.step(p, l, s)).collect();
                let locks = (0..VOICES).flat_map(|v| (0..MAXSTEPS).flat_map(move |s| (0..LOCKS).map(move |k| (v, s, k)))).map(|(v, s, k)| sh.lock_raw(p, v, s, k)).collect();
                let chance = (0..VOICES).flat_map(|v| (0..MAXSTEPS).map(move |s| (v, s))).map(|(v, s)| sh.chance(p, v, s)).collect();
                let bass = (0..bass::BASS_STEPS).map(|s| sh.bass.step(p, s)).collect();
                self.clip = Some(Clip { steps, locks, chance, bass, blen: sh.bass.plen(p), len: sh.plen(p) });
                self.say(format!("COPIED {}", pattern_name(p)));
            }
            Id::Paste => {
                if let Some(c) = self.clip.clone() {
                    let p = self.edit_pat;
                    for (k, b) in c.steps.iter().enumerate() {
                        self.sh.set_step(p, k / MAXSTEPS, k % MAXSTEPS, *b);
                    }
                    for (i, b) in c.locks.iter().enumerate() {
                        let (v, rest) = (i / (MAXSTEPS * LOCKS), i % (MAXSTEPS * LOCKS));
                        self.sh.set_lock_raw(p, v, rest / LOCKS, rest % LOCKS, *b);
                    }
                    for (i, b) in c.chance.iter().enumerate() {
                        self.sh.set_chance(p, i / MAXSTEPS, i % MAXSTEPS, *b);
                    }
                    for (s, w) in c.bass.iter().enumerate() {
                        self.sh.bass.set_step(p, s, *w);
                    }
                    self.sh.bass.set_plen(p, c.blen);
                    self.sh.set_plen(p, c.len);
                    self.say(format!("PASTED INTO {}", pattern_name(p)));
                } else {
                    self.say("COPY A PATTERN FIRST");
                }
            }
            Id::Clear => self.clear_pattern(),
            Id::LenDown => self.set_len(self.len() as i32 - 16),
            Id::LenUp => self.set_len(self.len() as i32 + 16),
            Id::SongOn => {
                let on = !self.sh.song_on.load(Relaxed);
                let ok = self.sh.song_len.load(Relaxed) > 0;
                self.sh.song_on.store(on && ok, Relaxed);
                self.say(if on && !ok { "ADD PATTERNS TO THE SONG FIRST" } else if on { "SONG PLAYS THE CHAIN" } else { "SONG OFF: ONE PATTERN LOOPS" });
            }
            Id::SongAdd => {
                let n = self.sh.song_len.load(Relaxed) as usize;
                if n < SONG_MAX {
                    self.sh.set_song(n, self.edit_pat as u8);
                    self.sh.song_len.store(n as u8 + 1, Relaxed);
                } else {
                    self.say("THE SONG IS FULL");
                }
            }
            Id::SongDel => {
                let n = self.sh.song_len.load(Relaxed) as usize;
                if n > 0 {
                    self.sh.set_song(n - 1, 255);
                    self.sh.song_len.store(n as u8 - 1, Relaxed);
                    if n == 1 {
                        self.sh.song_on.store(false, Relaxed);
                    }
                }
            }
            Id::SongClear => {
                for i in 0..SONG_MAX {
                    self.sh.set_song(i, 255);
                }
                self.sh.song_len.store(0, Relaxed);
                self.sh.song_on.store(false, Relaxed);
            }
            Id::SongSlot(i) => {
                let p = self.sh.song(i as usize);
                if (p as usize) < PATTERNS {
                    self.edit_pat = p as usize;
                    self.cur_step = 0;
                }
            }
            Id::KitSel(k) => {
                self.sh.kit.store(k, Relaxed);
                self.say(format!("KIT: {}", Kit::from_index(k as usize).name()));
                self.audition();
            }
            Id::WriteMode => {
                self.step_write = !self.step_write;
                self.say(if self.step_write { "STEP WRITE: PLAY PADS PLACE VOICES AT THE CURSOR" } else { "TAP WRITE: PADS RECORD WHILE IT RUNS" });
            }
            Id::Slot(n) => self.slot = n as usize,
            Id::Save => {
                let mut s = persist::capture(&self.sh, self.bpm());
                s.bass_route = self.bass_route.label();
                match persist::save_to(&self.bank_dir, self.slot, &s) {
                    Ok(()) => self.say(format!("SAVED TO SLOT {}", self.slot)),
                    Err(e) => self.say(format!("SAVE FAILED: {e}")),
                }
            }
            Id::Load => match persist::load_from(&self.bank_dir, self.slot) {
                Ok(s) => {
                    let bpm = persist::apply(&self.sh, &s);
                    if bpm.is_finite() && bpm > 0.0 {
                        self.clock.set_bpm(bpm.clamp(crate::clock::MIN_BPM, crate::clock::MAX_BPM));
                    }
                    self.edit_pat = 0;
                    self.sh.play_pat.store(0, Relaxed);
                    let routed = s.bass_route.is_empty() || self.bass_route.set_by_label(&s.bass_route);
                    self.say(if routed { format!("LOADED SLOT {}", self.slot) } else { format!("LOADED SLOT {} (BASS ROUTE {} NOT FOUND)", self.slot, s.bass_route.to_uppercase()) });
                }
                Err(e) => self.say(format!("LOAD FAILED: {e}")),
            },
            _ => {}
        }
    }

    fn set_len(&mut self, n: i32) {
        let n = n.clamp(16, 64) as usize;
        self.sh.set_plen(self.edit_pat, n);
        self.cur_step = self.cur_step.min(n - 1);
    }

    fn choose_pattern(&mut self, p: usize) {
        let p = p.min(PATTERNS - 1);
        self.edit_pat = p;
        self.cur_step = self.cur_step.min(self.sh.plen(p) - 1);
        if self.clock.running() && self.sh.playhead.load(Relaxed) != NONE {
            self.sh.queued.store(p as u8, Relaxed);
            self.say(format!("{} PLAYS WHEN THE PATTERN ENDS", pattern_name(p)));
        } else {
            self.sh.play_pat.store(p as u8, Relaxed);
            self.sh.queued.store(255, Relaxed);
        }
    }

    fn clear_pattern(&mut self) {
        if self.clear_armed > 0 {
            self.sh.clear_pattern(self.edit_pat);
            self.clear_armed = 0;
            self.say(format!("{} CLEARED", pattern_name(self.edit_pat)));
        } else {
            self.clear_armed = 120;
            self.say(format!("PRESS CLEAR AGAIN TO ERASE {}", pattern_name(self.edit_pat)));
        }
    }

    // ---- input --------------------------------------------------------------

    fn pad_voice(i: usize) -> usize {
        crate::pad_order::rank(i)
    }

    fn pad_press(&mut self, i: usize, input: &Input) {
        match (self.layer, self.view) {
            (1, _) => {
                let v = Self::pad_voice(i);
                let pr = input.pad_pressure[i];
                let vel = (0.55 + 0.45 * pr).min(1.0);
                let acc = pr >= 0.9 || input.shoulders[0];
                self.voice = v;
                self.cur_lane = v;
                self.voice_win = v / 8;
                if self.step_write && !self.clock.running() {
                    let (l, s) = (v, self.cur_step);
                    let want = TYPES[self.step_type].1;
                    if s < self.len() {
                        self.sh.set_step(self.edit_pat, l, s, want);
                        self.cur_step = (s + 1) % self.len();
                    }
                    self.sh.hit(v, vel, acc, false);
                } else {
                    self.sh.hit(v, vel, acc, true);
                }
            }
            (2, _) | (_, View::Pattern) => self.choose_pattern(i),
            (_, View::Seq) => {
                let s = self.page() * 16 + i;
                let lane = self.voice;
                self.paint = None;
                self.write_step(lane, s, None);
            }
            (_, View::Acid) => self.acid_pad(i),
            (_, View::Machine) => {
                let v = Self::pad_voice(i);
                self.select_voice(v);
                self.sh.hit(v, 0.9, false, false);
            }
            (_, View::Locks) => {
                self.cur_step = (self.page() * 16 + i).min(self.len() - 1);
                self.focus = Some(Id::LStep((self.cur_step % 16) as u8));
            }
            (_, View::Sound) => {
                self.select_voice(Self::pad_voice(i));
                self.audition();
                self.focus = Some(Id::Voice(self.voice as u8));
            }
            (_, View::Kit) => {
                if i < KITS.len() {
                    self.press(Id::KitSel(i as u8));
                }
            }
        }
    }

    fn centre(&mut self) {
        match (self.view, self.focus) {
            (View::Seq, None) => {
                let (l, s) = (self.cur_lane, self.cur_step);
                self.paint = None;
                self.write_step(l, s, None);
            }
            (_, Some(id)) => self.press(id),
            _ => {}
        }
    }

    fn reset_focus(&mut self) {
        match (self.view, self.focus) {
            (View::Seq, None) => {
                let (l, s) = (self.cur_lane, self.cur_step);
                if s < self.len() {
                    self.sh.set_step(self.edit_pat, l, s, 0);
                }
            }
            (_, Some(id)) if id.adjustable() => self.reset_value(id),
            (View::Pattern, Some(Id::Pat(_))) | (_, Some(Id::Clear)) => self.clear_pattern(),
            (_, Some(Id::TempoDown)) | (_, Some(Id::TempoUp)) => self.clock.set_bpm(120.0),
            (_, Some(Id::Mute)) => self.sh.mute[self.voice].store(false, Relaxed),
            (_, Some(Id::Solo)) => self.sh.solo[self.voice].store(false, Relaxed),
            _ => {}
        }
    }

    fn header(id: Id) -> bool {
        matches!(id, Id::Tab(_) | Id::Play | Id::Rec | Id::TempoDown | Id::TempoUp)
    }

    fn dpad(&mut self, input: &Input) {
        let (dx, dy) = (input.nav_x.signum(), input.navigation_steps.signum());
        if dx == 0 && dy == 0 {
            return;
        }
        if input.shoulders[0] {
            if dx != 0 {
                self.clock.set_bpm((self.bpm() + dx as f32).clamp(crate::clock::MIN_BPM, crate::clock::MAX_BPM));
            }
            if dy != 0 && self.view == View::Seq {
                self.step_type = (self.step_type as i32 - dy).rem_euclid(TYPES.len() as i32) as usize;
            }
            return;
        }
        if self.view == View::Seq && self.focus.is_none() {
            let len = self.len() as i32;
            if dx != 0 {
                self.cur_step = (self.cur_step as i32 + dx).clamp(0, len - 1) as usize;
            }
            if dy != 0 {
                let l = self.cur_lane as i32 + dy;
                if l < 0 {
                    self.focus = Some(Id::Tab(View::Seq));
                } else {
                    self.cur_lane = l.min(LANES as i32 - 1) as usize;
                    if self.cur_lane < VOICES {
                        self.voice = self.cur_lane;
                        self.voice_win = self.voice / 8;
                    }
                }
            }
            return;
        }
        let Some(cur) = self.focus else {
            return;
        };
        if cur.adjustable() && dx != 0 {
            self.adjust(cur, dx);
        }
        let mut f = cur;
        let pool: Vec<Wid> = if self.view == View::Seq { self.widgets.iter().copied().filter(|w| Self::header(w.id)).collect() } else { self.widgets.clone() };
        if dx != 0 && !cur.adjustable() {
            if let Some(n) = nav(&pool, f, (dx, 0)) {
                f = n;
            }
        }
        if dy != 0 {
            if self.view == View::Seq && dy > 0 {
                self.focus = None;
                return;
            }
            if let Some(n) = nav(&pool, f, (0, dy)) {
                f = n;
            }
        }
        self.focus = Some(f);
        match f {
            Id::LStep(s) => self.cur_step = (self.page() * 16 + s as usize).min(self.len() - 1),
            Id::Voice(v) => self.select_voice(v as usize),
            Id::AStep(s) => self.acid_cur = s as usize,
            Id::Pat(p) if f != cur => {
                // Looking at a pattern is not choosing it: SELECT chooses.
                self.edit_pat = p as usize;
            }
            _ => {}
        }
    }

    fn handle(&mut self, input: &Input) {
        if input.shoulder_press[1] {
            let d = if input.shoulders[0] { -1 } else { 1 };
            self.set_view(self.view.step(d));
        }
        let reset = (input.shoulders[0] && input.nav_select) || input.knob2_press;
        if reset {
            self.reset_focus();
        } else if input.knob1_press {
            self.centre();
        }
        self.dpad(input);
        for i in 0..16 {
            if input.grid[i] && !self.prev_pads[i] {
                self.pad_press(i, input);
            }
        }
        self.prev_pads = input.grid;
    }

    /// Touch and mouse, in the panel's 784 x 360 units; (-1, -1) is a release.
    pub fn pointer(&mut self, x: f32, y: f32) {
        if self.widgets.is_empty() {
            self.frame();
        }
        if x < 0.0 {
            if let Some(d) = self.drag.take() {
                if matches!(d.id, Id::Dial(_)) {
                    self.audition();
                } else {
                    self.extra_audition(d.id);
                }
            }
            self.down = false;
            self.paint = None;
            self.last_cell = None;
            return;
        }
        let first = !self.down;
        self.down = true;
        if let Some(d) = self.drag {
            let v = if d.knob { crate::touch_range::knob(d.n0, d.y0 - y) } else { 1.0 - (y - (d.r.1 + 40.0)) / (d.r.3 - 50.0) };
            self.set_norm(d.id, v);
            return;
        }
        let hit = self.widgets.iter().rev().find(|w| inside(w.r, x, y)).copied();
        let Some(w) = hit else {
            return;
        };
        if first {
            if w.id.draggable() {
                self.focus = Some(w.id);
                let knob = matches!(self.view, View::Machine | View::Acid);
                self.drag = Some(Drag { id: w.id, r: w.r, y0: y, n0: self.norm_of(w.id), knob });
                if !knob {
                    let v = 1.0 - (y - (w.r.1 + 40.0)) / (w.r.3 - 50.0);
                    self.set_norm(w.id, v);
                }
            } else {
                if !matches!(w.id, Id::Step(..)) {
                    self.focus = if self.view == View::Seq && !Self::header(w.id) { None } else { Some(w.id) };
                }
                if let Id::Step(l, s) = w.id {
                    self.last_cell = Some((l, s));
                }
                self.press(w.id);
            }
        } else if let Id::Step(l, s) = w.id {
            if self.last_cell != Some((l, s)) {
                self.last_cell = Some((l, s));
                let p = self.paint;
                if p.is_some() {
                    self.write_step(l as usize, s as usize, p);
                }
            }
        }
    }

    // ---- lights -------------------------------------------------------------

    fn lights(&self) -> [PadColor; 16] {
        let mut out = [PadColor::Off; 16];
        let sh = &self.sh;
        let layer = self.layer % LAYERS.len();
        let head = sh.playhead.load(Relaxed);
        let here = self.playing_here();
        let pattern_lights = |out: &mut [PadColor; 16]| {
            for (i, o) in out.iter_mut().enumerate() {
                *o = if i == self.edit_pat {
                    PadColor::Red
                } else if i == sh.play_pat.load(Relaxed) as usize {
                    PadColor::Green
                } else if sh.queued.load(Relaxed) as usize == i {
                    PadColor::Yellow
                } else if sh.pattern_used(i) {
                    PadColor::Blue
                } else {
                    PadColor::Off
                };
            }
        };
        match (layer, self.view) {
            (1, _) => {
                for i in 0..16 {
                    let v = Self::pad_voice(i);
                    out[i] = if !sh.audible(v) {
                        PadColor::Off
                    } else if v == self.voice {
                        PadColor::Yellow
                    } else {
                        PadColor::Blue
                    };
                }
            }
            (2, _) | (_, View::Pattern) => pattern_lights(&mut out),
            (_, View::Seq) | (_, View::Locks) => {
                for i in 0..16 {
                    let s = self.page() * 16 + i;
                    let b = if s < self.len() { sh.step(self.edit_pat, self.voice, s) } else { 0 };
                    out[i] = if here && head as usize == s {
                        PadColor::Yellow
                    } else if b & ST_ACC != 0 {
                        PadColor::Red
                    } else if b & ST_ON != 0 {
                        PadColor::Green
                    } else {
                        PadColor::Off
                    };
                }
            }
            (_, View::Acid) => {
                let b = &sh.bass;
                let head = b.step_now.load(Relaxed) as usize;
                for i in 0..16 {
                    let w = if i < b.plen(self.edit_pat) { b.step(self.edit_pat, i) } else { 0 };
                    out[i] = if here && head == i {
                        PadColor::Yellow
                    } else if w & bass::S_ACC != 0 {
                        PadColor::Red
                    } else if w & bass::S_ON != 0 {
                        PadColor::Green
                    } else if w & bass::S_TIE != 0 {
                        PadColor::Blue
                    } else {
                        PadColor::Off
                    };
                }
            }
            (_, View::Sound) | (_, View::Machine) => {
                for i in 0..16 {
                    let v = Self::pad_voice(i);
                    out[i] = if v == self.voice { PadColor::Yellow } else if sh.mute[v].load(Relaxed) { PadColor::Red } else { PadColor::Blue };
                }
            }
            (_, View::Kit) => {
                for i in 0..KITS.len() {
                    out[i] = if i == sh.kit.load(Relaxed) as usize { PadColor::Green } else { PadColor::Blue };
                }
            }
        }
        out
    }

    // ---- drawing ------------------------------------------------------------

    fn focused(&self, id: Id) -> bool {
        self.focus == Some(id)
    }

    fn header_cells(&self, f: &mut Frame) {
        for (i, v) in VIEWS.iter().enumerate() {
            f.button(Id::Tab(*v), (i as f32 * 55.0, 2.0, 52.0, 28.0), v.name(), *v == self.view, self.focused(Id::Tab(*v)));
        }
        f.button(Id::TempoDown, (392.0, 2.0, 30.0, 28.0), "-", false, self.focused(Id::TempoDown));
        f.text((424.0, 2.0, 70.0, 28.0), &format!("{:.1}", self.bpm()), 14.0, accent(1.0), 1);
        f.button(Id::TempoUp, (496.0, 2.0, 30.0, 28.0), "+", false, self.focused(Id::TempoUp));
        f.button(Id::Play, (534.0, 2.0, 84.0, 28.0), if self.clock.running() { "STOP" } else { "PLAY" }, self.clock.running(), self.focused(Id::Play));
        let rec = self.sh.rec.load(Relaxed);
        f.button_c(Id::Rec, (622.0, 2.0, 56.0, 28.0), "REC", rec, self.focused(Id::Rec), Some(0xE8574A));
        f.text((684.0, 2.0, 100.0, 28.0), self.sh.kit().name(), 11.0, ink(0.8), 1);
    }

    fn build_seq(&self, f: &mut Frame) {
        let len = self.len();
        let kit = self.sh.kit();
        f.button(Id::VoiceWin, (0.0, 36.0, 86.0, 26.0), if self.voice_win == 0 { "VOICES 1-8" } else { "VOICES 9-16" }, false, false);
        for p in 0..4 {
            if p * 16 < len {
                f.button(Id::Page(p as u8), (92.0 + p as f32 * 50.0, 36.0, 46.0, 26.0), &format!("P{}", p + 1), p == self.page(), false);
            } else {
                f.rect((92.0 + p as f32 * 50.0, 36.0, 46.0, 26.0), ink(0.03), ink(0.15), 3.0);
            }
        }
        f.button(Id::StepType, (300.0, 36.0, 150.0, 26.0), &format!("TYPE {}", TYPES[self.step_type].0), self.step_type != 0, false);
        let kind = if self.playing_here() { "PLAYING" } else { "EDITING" };
        f.text((456.0, 36.0, 150.0, 26.0), &format!("{} {} LEN {}", kind, pattern_name(self.edit_pat), len), 11.0, ink(0.85), 0);
        f.text((606.0, 36.0, 178.0, 26.0), if self.step_write { "STEP WRITE" } else { "TAP WRITE" }, 11.0, accent(1.0), 2);
        let head = self.sh.playhead.load(Relaxed);
        let here = self.playing_here();
        let rows: Vec<usize> = (self.voice_win * 8..self.voice_win * 8 + 8).chain(std::iter::once(ACCENT_LANE)).collect();
        for (r, lane) in rows.iter().enumerate() {
            let y = 68.0 + r as f32 * 28.0;
            let lane = *lane;
            if lane == ACCENT_LANE {
                f.button(Id::Row(ACCENT_LANE as u8), (0.0, y, 70.0, 26.0), "ACCENT", false, false);
            } else {
                let muted = !self.sh.audible(lane);
                let mut label = kits::short(kit, lane).to_string();
                if !kits::on_original(kit, lane) {
                    label.push('*');
                }
                if muted {
                    label.push('-');
                }
                f.button_c(Id::Row(lane as u8), (0.0, y, 70.0, 26.0), &label, lane == self.voice, false, Some(VOICE_RGB[lane]));
            }
            let page = self.page();
            for col in 0..16 {
                let s = page * 16 + col;
                let x = 76.0 + col as f32 * 42.0 + (col / 4) as f32 * 4.0;
                let rr = (x, y, 40.0, 26.0);
                if s >= len {
                    f.rect(rr, ink(0.02), ink(0.1), 3.0);
                    continue;
                }
                let b = self.sh.step(self.edit_pat, lane, s);
                let color = if lane == ACCENT_LANE { 0xF2F2F2 } else { VOICE_RGB[lane] };
                if b & ST_ON != 0 {
                    let label = if b & ST_FLAM != 0 {
                        "FL".to_string()
                    } else if ratchet_of(b) > 0 {
                        format!("x{}", ratchet_of(b) + 1)
                    } else if b & ST_ACC != 0 {
                        "!".to_string()
                    } else {
                        String::new()
                    };
                    f.cells.push(crate::app::DawCell { x: rr.0, y: rr.1, w: rr.2, h: rr.3, fill: rgb(color, if b & ST_ACC != 0 { 1.0 } else { 0.7 }), line: if b & ST_ACC != 0 { ink(1.0) } else { rgb(color, 1.0) }, text: label, ink: paper(1.0), size: 11.0, align: 1, radius: 3.0 });
                } else {
                    let tint = if (s / 4) % 2 == 0 { 0.08 } else { 0.04 };
                    f.rect(rr, ink(tint), ink(0.25), 3.0);
                }
                if here && head as usize == s {
                    f.rect(rr, accent(0.22), accent(1.0), 3.0);
                }
                if self.focus.is_none() && lane == self.cur_lane && s == self.cur_step {
                    f.rect((rr.0 - 2.0, rr.1 - 2.0, rr.2 + 4.0, rr.3 + 4.0), NOPAINT, accent(1.0), 5.0);
                }
                f.widgets.push(Wid { r: rr, id: Id::Step(lane as u8, s as u8) });
            }
        }
        let b = self.sh.step(self.edit_pat, self.cur_lane, self.cur_step);
        let what = if self.cur_lane == ACCENT_LANE { "ACCENT".to_string() } else { kits::long(kit, self.cur_lane).to_uppercase() };
        let state = if b & ST_ON == 0 { "OFF" } else if b & ST_FLAM != 0 { "FLAM" } else if ratchet_of(b) > 0 { "RATCHET" } else if b & ST_ACC != 0 { "ACCENT" } else { "ON" };
        let line = if self.status.is_empty() { format!("{} STEP {} {}", what, self.cur_step + 1, state) } else { self.status.clone() };
        f.text((0.0, 326.0, 784.0, 26.0), &line, 12.0, ink(0.8), 0);
    }

    fn build_sound(&self, f: &mut Frame) {
        let kit = self.sh.kit();
        for v in 0..VOICES {
            let (c, r) = (v % 8, v / 8);
            let mut label = kits::short(kit, v).to_string();
            if !kits::on_original(kit, v) {
                label.push('*');
            }
            if !self.sh.audible(v) {
                label.push('-');
            }
            f.button_c(Id::Voice(v as u8), (c as f32 * 98.0, 36.0 + r as f32 * 30.0, 94.0, 26.0), &label, v == self.voice, self.focused(Id::Voice(v as u8)), Some(VOICE_RGB[v]));
        }
        let names = kits::labels(kit, self.voice);
        let color = Some(VOICE_RGB[self.voice]);
        for i in 0..4 {
            f.tile(Id::Dial(i as u8), (i as f32 * 131.0, 100.0, 124.0, 196.0), names[i], &self.dial_text(i), self.sh.dial(self.voice, i), self.focused(Id::Dial(i as u8)), color);
        }
        f.tile(Id::Dial(4), (4.0 * 131.0, 100.0, 124.0, 196.0), "LEVEL", &self.dial_text(4), self.sh.dial(self.voice, 4), self.focused(Id::Dial(4)), color);
        f.tile(Id::Pan, (5.0 * 131.0, 100.0, 124.0, 196.0), "PAN", &self.pan_text(), (self.sh.pan[self.voice].get() + 1.0) * 0.5, self.focused(Id::Pan), color);
        let m = self.sh.mute[self.voice].load(Relaxed);
        let s = self.sh.solo[self.voice].load(Relaxed);
        f.button(Id::Mute, (0.0, 302.0, 120.0, 28.0), "MUTE", m, self.focused(Id::Mute));
        f.button(Id::Solo, (128.0, 302.0, 120.0, 28.0), "SOLO", s, self.focused(Id::Solo));
        f.button(Id::Audition, (256.0, 302.0, 130.0, 28.0), "HIT", false, self.focused(Id::Audition));
        f.button(Id::ResetVoice, (394.0, 302.0, 150.0, 28.0), "RESET VOICE", false, self.focused(Id::ResetVoice));
        let note = if kits::on_original(kit, self.voice) { "" } else { "  * built in this kit's style" };
        f.text((552.0, 302.0, 232.0, 28.0), &format!("{}{}", kits::long(kit, self.voice), note), 10.0, ink(0.8), 0);
        let line = if self.status.is_empty() { format!("NOTE {} PLAYS THIS VOICE", kits::voice_note(self.voice)) } else { self.status.clone() };
        f.text((0.0, 334.0, 784.0, 22.0), &line, 11.0, ink(0.7), 0);
    }

    fn build_locks(&self, f: &mut Frame) {
        let kit = self.sh.kit();
        let (pat, voice, step) = self.lock_target();
        let len = self.len();
        for v in 0..VOICES {
            let (c, r) = (v % 8, v / 8);
            f.button_c(Id::Voice(v as u8), (c as f32 * 98.0, 34.0 + r as f32 * 26.0, 94.0, 24.0), kits::short(kit, v), v == voice, self.focused(Id::Voice(v as u8)), Some(VOICE_RGB[v]));
        }
        let page = self.page();
        let head = self.sh.playhead.load(Relaxed);
        let here = self.playing_here();
        for col in 0..16 {
            let s = page * 16 + col;
            let rr = (4.0 + col as f32 * 48.0, 90.0, 44.0, 44.0);
            if s >= len {
                f.rect(rr, ink(0.02), ink(0.1), 3.0);
                continue;
            }
            let on = self.sh.step(pat, voice, s) & ST_ON != 0;
            let ch = self.sh.chance(pat, voice, s);
            let locked = (0..LOCKS).any(|k| self.sh.lock_raw(pat, voice, s, k) != 0);
            let color = VOICE_RGB[voice];
            f.rect(rr, if on { rgb(color, 0.22) } else { ink(0.05) }, if s == step { accent(1.0) } else if on { rgb(color, 0.8) } else { ink(0.25) }, 3.0);
            if on {
                // the chance as a bar rising from the bottom of the step
                f.rect((rr.0 + 2.0, rr.1 + rr.3 - 2.0 - 30.0 * ch as f32 / 100.0, rr.2 - 4.0, 30.0 * ch as f32 / 100.0), rgb(color, 0.85), NOPAINT, 2.0);
            }
            let tag = if locked && ch != NO_CHANCE { "L %" } else if locked { "L" } else if ch != NO_CHANCE { "%" } else { "" };
            f.text((rr.0, rr.1 + 1.0, rr.2, 14.0), &(s + 1).to_string(), 9.0, ink(0.8), 1);
            if !tag.is_empty() {
                f.text((rr.0, rr.1 + 14.0, rr.2, 14.0), tag, 10.0, accent(1.0), 1);
            }
            if here && head as usize == s {
                f.rect(rr, accent(0.2), accent(1.0), 3.0);
            }
            if self.focused(Id::LStep(col as u8)) {
                f.rect((rr.0 - 2.0, rr.1 - 2.0, rr.2 + 4.0, rr.3 + 4.0), NOPAINT, accent(1.0), 5.0);
            }
            f.widgets.push(Wid { r: rr, id: Id::LStep(col as u8) });
        }
        for p in 0..4 {
            if p * 16 < len {
                f.button(Id::Page(p as u8), (4.0 + p as f32 * 50.0, 138.0, 46.0, 22.0), &format!("P{}", p + 1), p == page, false);
            }
        }
        let on = self.sh.step(pat, voice, step) & ST_ON != 0;
        f.text((210.0, 138.0, 574.0, 22.0), &format!("{} {} STEP {}{}", kits::long(kit, voice).to_uppercase(), pattern_name(pat), step + 1, if on { "" } else { "  (OFF: LOCKS WAIT FOR IT TO BE ON)" }), 11.0, ink(0.85), 0);
        let color = Some(VOICE_RGB[voice]);
        let names = ["TUNE", "DECAY", "LEVEL", "CHANCE"];
        for k in 0..4 {
            let locked = if k == 3 { self.sh.chance(pat, voice, step) != NO_CHANCE } else { self.sh.lock(pat, voice, step, k).is_some() };
            f.tile(Id::Lock(k as u8), (k as f32 * 131.0, 164.0, 124.0, 146.0), names[k], &self.lock_text(k), self.lock_norm(k), self.focused(Id::Lock(k as u8)), if locked { color } else { None });
        }
        f.button(Id::LockClear, (4.0 * 131.0, 164.0, 124.0, 30.0), "UNLOCK STEP", false, self.focused(Id::LockClear));
        let line = if self.status.is_empty() { "A LOCK REPLACES THE VOICE DIAL FOR THIS STEP ONLY; CHANCE IS HOW OFTEN IT FIRES".to_string() } else { self.status.clone() };
        f.text((0.0, 330.0, 784.0, 24.0), &line, 11.0, ink(0.7), 0);
    }

    fn build_pattern(&self, f: &mut Frame) {
        let sh = &self.sh;
        let playing = sh.play_pat.load(Relaxed) as usize;
        let queued = sh.queued.load(Relaxed) as usize;
        for p in 0..PATTERNS {
            let (c, r) = (p % 8, p / 8);
            let rr = (c as f32 * 98.0, 38.0 + r as f32 * 42.0, 94.0, 38.0);
            let used = sh.pattern_used(p);
            let on = p == self.edit_pat;
            let tag = if p == playing && self.clock.running() { "PLAYING" } else if p == queued { "NEXT" } else if used { "USED" } else { "" };
            f.button_c(Id::Pat(p as u8), rr, &pattern_name(p), on, self.focused(Id::Pat(p as u8)), if p == playing { Some(0x6FD18A) } else { None });
            if !tag.is_empty() {
                f.text((rr.0, rr.1 + 24.0, rr.2, 12.0), tag, 8.0, if on { paper(1.0) } else { ink(0.7) }, 1);
            }
        }
        f.button(Id::Copy, (0.0, 128.0, 94.0, 28.0), "COPY", false, self.focused(Id::Copy));
        f.button(Id::Paste, (98.0, 128.0, 94.0, 28.0), "PASTE", self.clip.is_some(), self.focused(Id::Paste));
        f.button(Id::Clear, (196.0, 128.0, 110.0, 28.0), if self.clear_armed > 0 { "CLEAR?" } else { "CLEAR" }, self.clear_armed > 0, self.focused(Id::Clear));
        f.button(Id::LenDown, (320.0, 128.0, 40.0, 28.0), "-", false, self.focused(Id::LenDown));
        f.text((362.0, 128.0, 90.0, 28.0), &format!("LEN {}", self.len()), 12.0, accent(1.0), 1);
        f.button(Id::LenUp, (454.0, 128.0, 40.0, 28.0), "+", false, self.focused(Id::LenUp));
        let fill = sh.fill.load(Relaxed);
        f.button_c(Id::Fill, (510.0, 128.0, 96.0, 28.0), if fill { "FILL ON" } else { "FILL" }, fill, self.focused(Id::Fill), Some(0xE8574A));
        f.text((614.0, 128.0, 170.0, 28.0), "COPY KEEPS BASS + LOCKS", 9.0, ink(0.7), 0);
        let on = sh.song_on.load(Relaxed);
        let n = sh.song_len.load(Relaxed) as usize;
        f.text((0.0, 166.0, 70.0, 26.0), "SONG", 12.0, ink(0.9), 0);
        f.button(Id::SongOn, (60.0, 164.0, 100.0, 28.0), if on { "SONG ON" } else { "SONG OFF" }, on, self.focused(Id::SongOn));
        f.button(Id::SongAdd, (168.0, 164.0, 120.0, 28.0), &format!("ADD {}", pattern_name(self.edit_pat)), false, self.focused(Id::SongAdd));
        f.button(Id::SongDel, (296.0, 164.0, 110.0, 28.0), "DEL LAST", false, self.focused(Id::SongDel));
        f.button(Id::SongClear, (414.0, 164.0, 110.0, 28.0), "CLEAR SONG", false, self.focused(Id::SongClear));
        f.text((540.0, 164.0, 244.0, 28.0), &format!("{n} OF {SONG_MAX} LONG"), 11.0, ink(0.7), 2);
        let pos = sh.song_pos.load(Relaxed) as usize;
        for i in 0..SONG_MAX {
            let (c, r) = (i % 8, i / 8);
            let rr = (c as f32 * 98.0, 200.0 + r as f32 * 32.0, 94.0, 28.0);
            let p = sh.song(i);
            let label = if (p as usize) < PATTERNS && i < n { format!("{}: {}", i + 1, pattern_name(p as usize)) } else { format!("{}: -", i + 1) };
            f.button_c(Id::SongSlot(i as u8), rr, &label, on && self.clock.running() && i == pos, self.focused(Id::SongSlot(i as u8)), None);
        }
        let line = if self.status.is_empty() { "A PATTERN CHANGE WAITS FOR THE END OF THE LOOP".to_string() } else { self.status.clone() };
        f.text((0.0, 332.0, 784.0, 24.0), &line, 11.0, ink(0.7), 0);
    }

    fn build_kit(&self, f: &mut Frame) {
        let cur = self.sh.kit.load(Relaxed) as usize;
        for (i, k) in KITS.iter().enumerate() {
            let rr = (i as f32 * 131.0, 38.0, 124.0, 44.0);
            f.button(Id::KitSel(i as u8), rr, k.name(), i == cur, self.focused(Id::KitSel(i as u8)));
            f.text((rr.0, rr.1 + 28.0, rr.2, 14.0), k.blurb(), 8.0, if i == cur { paper(1.0) } else { ink(0.7) }, 1);
        }
        for i in 0..GLOBALS.len() {
            f.tile(Id::Global(i as u8), (i as f32 * 98.0, 90.0, 94.0, 150.0), GLOBALS[i], &self.global_text(i), self.global_get(i), self.focused(Id::Global(i as u8)), None);
        }
        f.button(Id::WriteMode, (0.0, 248.0, 160.0, 28.0), if self.step_write { "STEP WRITE" } else { "TAP WRITE" }, self.step_write, self.focused(Id::WriteMode));
        f.button(Id::Rate, (168.0, 248.0, 150.0, 28.0), &format!("RATE {}", RATES[(self.sh.rate.load(Relaxed) as usize).min(RATES.len() - 1)].0), self.sh.rate.load(Relaxed) != 0, self.focused(Id::Rate));
        f.text((326.0, 248.0, 458.0, 28.0), if self.step_write { "PLAY PADS PLACE VOICES AT THE CURSOR, THEN IT MOVES ON" } else { "REC + PLAY PADS: HITS LAND ON THE NEAREST STEP" }, 10.0, ink(0.7), 0);
        for n in 1..=persist::SLOTS {
            let rr = ((n - 1) as f32 * 60.0, 286.0, 56.0, 28.0);
            f.button_c(Id::Slot(n as u8), rr, &n.to_string(), n == self.slot, self.focused(Id::Slot(n as u8)), if persist::path_in(&self.bank_dir, n).is_file() { Some(0x6FD18A) } else { None });
        }
        f.button(Id::Save, (500.0, 286.0, 90.0, 28.0), "SAVE", false, self.focused(Id::Save));
        f.button(Id::Load, (598.0, 286.0, 90.0, 28.0), "LOAD", false, self.focused(Id::Load));
        let line = if self.status.is_empty() { format!("BANK {} ON THE CARD: KIT, DIALS, PATTERNS, SONG, TEMPO", self.slot) } else { self.status.clone() };
        f.text((0.0, 324.0, 784.0, 28.0), &line, 11.0, ink(0.7), 0);
    }

    pub fn frame(&mut self) -> DawExtra {
        let mut f = Frame::default();
        self.header_cells(&mut f);
        match self.view {
            View::Seq => self.build_seq(&mut f),
            View::Sound => self.build_sound(&mut f),
            View::Pattern => self.build_pattern(&mut f),
            View::Kit => self.build_kit(&mut f),
            View::Locks => self.build_locks(&mut f),
            View::Machine => self.build_machine(&mut f),
            View::Acid => self.build_acid(&mut f),
        }
        self.widgets = f.widgets;
        DawExtra { cells: f.cells, w: W, h: H }
    }

    fn view_hint(&self) -> String {
        match self.view {
            View::Seq if self.focus.is_none() => "\u{25C0}\u{25B6} STEP \u{B7} \u{25B2}\u{25BC} VOICE \u{B7} SELECT TOGGLE \u{B7} L1+\u{25B2}\u{25BC} TYPE \u{B7} R1 VIEW".into(),
            View::Seq => "\u{25C0}\u{25B6} MOVE \u{B7} \u{25BC} BACK TO THE GRID \u{B7} SELECT PRESS \u{B7} R1 VIEW".into(),
            View::Sound => "\u{25B2}\u{25BC} MOVE \u{B7} \u{25C0}\u{25B6} DIAL \u{B7} SELECT HIT \u{B7} L1+SELECT RESET \u{B7} R1 VIEW".into(),
            View::Pattern => "ARROWS MOVE \u{B7} SELECT CHOOSE \u{B7} L1+SELECT CLEAR \u{B7} R1 VIEW".into(),
            View::Locks => "\u{25C0}\u{25B6} STEP OR VALUE \u{B7} \u{25B2}\u{25BC} MOVE \u{B7} L1+SELECT UNLOCK \u{B7} R1 VIEW".into(),
            View::Machine => "ARROWS MOVE \u{B7} \u{25C0}\u{25B6} DIAL \u{B7} SELECT HIT \u{B7} L1+SELECT RESET \u{B7} R1 VIEW".into(),
            View::Acid => "ARROWS MOVE \u{B7} KEYS WRITE NOTES \u{B7} SELECT TOGGLE STEP \u{B7} \u{25C0}\u{25B6} DIAL \u{B7} R1 VIEW".into(),
            View::Kit => "ARROWS MOVE \u{B7} \u{25C0}\u{25B6} DIAL \u{B7} SELECT PRESS \u{B7} L1+\u{25C0}\u{25B6} TEMPO \u{B7} R1 VIEW".into(),
        }
    }
}

impl App for DrumApp {
    /// The kit, the master section, the step rate and every voice dial / pan / mute / solo that differs
    /// from the kit's own default (at most 64 values in a patch file: patterns are not part of a copy).
    fn instance_params(&self) -> Vec<crate::app::Param> {
        let sh = &self.sh;
        let kit = sh.kit();
        let p = |label: String, value: String, norm: f32| crate::app::Param { label, value, norm: Some(norm) };
        let mut out = vec![p("Kit".into(), kit.name().into(), sh.kit.load(Relaxed) as f32 / (KITS.len() - 1) as f32), p("Step rate".into(), RATES[sh.rate.load(Relaxed) as usize % RATES.len()].0.into(), sh.rate.load(Relaxed) as f32 / (RATES.len() - 1) as f32)];
        out.push(p(crate::clock::TRANSPORT_LABEL.into(), self.clock.mode().label().into(), self.clock.mode().norm()));
        if !self.clock.follows() {
            // its own tempo is its own; a Follow box takes the device's
            out.push(p("Tempo".into(), format!("{:.1} BPM", self.bpm()), (self.bpm() - crate::clock::MIN_BPM) / (crate::clock::MAX_BPM - crate::clock::MIN_BPM)));
        }
        for (i, g) in GLOBALS.iter().enumerate() {
            out.push(p(g.to_string(), self.global_text(i), self.global_get(i)));
        }
        for i in 0..bass::NP {
            if (sh.bass.param(i) - bass::DEFAULTS[i]).abs() > 0.004 && out.len() < 64 {
                out.push(p(format!("Bass {}", bass::NAMES[i]), bass::param_text(i, sh.bass.param(i)), sh.bass.param(i)));
            }
        }
        for v in 0..VOICES {
            let d = kits::defaults(kit, v);
            for i in 0..DIALS {
                if (sh.dial(v, i) - d[i]).abs() > 0.004 && out.len() < 64 {
                    out.push(p(format!("{} dial {}", short(v), i + 1), format!("{:.0}%", sh.dial(v, i) * 100.0), sh.dial(v, i)));
                }
            }
            if sh.pan[v].get().abs() > 0.01 && out.len() < 64 {
                out.push(p(format!("{} pan", short(v)), format!("{:+.2}", sh.pan[v].get()), (sh.pan[v].get() + 1.0) * 0.5));
            }
            for (name, on) in [("mute", sh.mute[v].load(Relaxed)), ("solo", sh.solo[v].load(Relaxed))] {
                if on && out.len() < 64 {
                    out.push(p(format!("{} {name}", short(v)), "on".into(), 1.0));
                }
            }
        }
        out
    }
    fn restore_params(&mut self, saved: &[crate::app::Param]) {
        let sh = Arc::clone(&self.sh);
        // Kit first: it resets nothing but sets which defaults the dials below are compared with.
        for s in saved.iter().filter(|s| s.label == "Kit") {
            if let Some(n) = s.norm.filter(|n| n.is_finite()) {
                sh.kit.store((n.clamp(0.0, 1.0) * (KITS.len() - 1) as f32).round() as u8, Relaxed);
            }
        }
        let kit = sh.kit();
        // Transport first, then (for an Own box) its tempo.
        if let Some(n) = saved.iter().find(|s| s.label == crate::clock::TRANSPORT_LABEL).and_then(|s| s.norm).filter(|n| n.is_finite()) {
            self.clock.set_mode(TransportMode::from_norm(n));
        }
        if !self.clock.follows() {
            if let Some(n) = saved.iter().find(|s| s.label == "Tempo").and_then(|s| s.norm).filter(|n| n.is_finite()) {
                self.clock.set_bpm(crate::clock::MIN_BPM + n.clamp(0.0, 1.0) * (crate::clock::MAX_BPM - crate::clock::MIN_BPM));
            }
        }
        // Every voice back to its defaults, then the saved differences on top.
        for v in 0..VOICES {
            let d = kits::defaults(kit, v);
            for i in 0..DIALS {
                sh.set_dial(v, i, d[i]);
            }
            sh.pan[v].set(0.0);
            sh.mute[v].store(false, Relaxed);
            sh.solo[v].store(false, Relaxed);
        }
        sh.bass.reset_params();
        for s in saved {
            let Some(n) = s.norm.filter(|n| n.is_finite()).map(|n| n.clamp(0.0, 1.0)) else { continue };
            if let Some(i) = s.label.strip_prefix("Bass ").and_then(|r| bass::NAMES.iter().position(|nm| *nm == r)) {
                sh.bass.set_param(i, n);
            } else if s.label == "Step rate" {
                sh.rate.store((n * (RATES.len() - 1) as f32).round() as u8, Relaxed);
            } else if let Some(i) = GLOBALS.iter().position(|g| *g == s.label) {
                self.global_set(i, n);
            } else if let Some(v) = (0..VOICES).find(|v| s.label.starts_with(&format!("{} ", short(*v)))) {
                let rest = &s.label[short(v).len() + 1..];
                if let Some(d) = rest.strip_prefix("dial ").and_then(|d| d.parse::<usize>().ok()) {
                    sh.set_dial(v, d.saturating_sub(1), n);
                } else if rest == "pan" {
                    sh.pan[v].set(n * 2.0 - 1.0);
                } else if rest == "mute" {
                    sh.mute[v].store(n > 0.5, Relaxed);
                } else if rest == "solo" {
                    sh.solo[v].store(n > 0.5, Relaxed);
                }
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
        if self.slide.is_some() {
            return crate::ui_kit::slide_kit::HINT.into();
        }
        self.view_hint()
    }
    crate::slide_app_hooks!();
    fn instrument_settings(&self) -> Vec<crate::app::Setting> {
        if self.slide.is_some() {
            return (0..slide::N).map(|i| crate::app::Setting { label: slide::label(self, i), value: slide::value(self, i) }).collect();
        }
        self.slint_rows().into_iter().filter(|(_, _, group)| !group).map(|(label, value, _)| crate::app::Setting { label, value }).collect()
    }
    fn needs_background_audio(&self) -> bool {
        self.sh.meters.iter().any(|m| m.get() > 0.002) || self.sh.bass.meter.get() > 0.002
    }
    fn on_exit(&mut self) {
        self.drag = None;
        self.down = false;
        self.prev_pads = [false; 16];
    }
    fn grid_mode_label(&self) -> Option<&'static str> {
        Some(LAYERS[self.layer % LAYERS.len()])
    }
    fn toggle_grid_mode(&mut self) {
        self.layer = (self.layer + 1) % LAYERS.len();
    }
    fn grid_led_overlay(&self) -> [PadColor; 16] {
        self.lights()
    }
    fn running(&self) -> Option<bool> {
        Some(self.clock.running())
    }
    fn transport_action(&self) -> Option<&'static str> {
        Some(if self.clock.running() { "STOP" } else { "PLAY" })
    }
    fn toggle_running(&mut self) {
        self.clock.toggle();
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
        SlintExtra::Daw(self.frame())
    }
    fn background_tick(&mut self) {
        // A gate on Run starts the drum machine's clock (the device's when Transport = Follow); letting it fall stops it.
        let edge = self.run_jack.poll();
        let high = self.run_jack.gate();
        if edge {
            self.clock.start();
        } else if self.run_was && !high {
            self.clock.stop();
        }
        self.run_was = high;
    }
    fn tick(&mut self, input: &Input) {
        self.frames = self.frames.wrapping_add(1);
        self.status_age += 1;
        if self.status_age > 240 {
            self.status.clear();
        }
        self.clear_armed = self.clear_armed.saturating_sub(1);
        if let Some(mut s) = self.slide.take() {
            // the slide takes the knobs, shoulders and D-pad; the pads play as ever
            self.handle(&crate::ui_kit::slide_kit::Slide::strip(input));
            self.background_tick();
            s.tick(self, input);
            self.slide = Some(s);
            return;
        }
        self.handle(input);
        self.background_tick();
    }
    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        self.wiring.take().map(|w| Box::new(DrumProcessor::new(w)) as Box<dyn AudioProcessor>)
    }
    fn slint_row_shapes(&self) -> Vec<crate::app::RowShape> {
        use crate::app::RowShape as S;
        // Same order as `slint_rows`: every dial is a 0..1 knob, so the bar is the knob itself.
        let mut shapes = vec![S::Plain];
        let listed = self.bass_route.settings().len();
        let mut inst = self.bass_route.shapes();
        inst.resize(listed, S::Plain);
        shapes.extend(inst);
        shapes.extend([
            S::choice(self.sh.kit.load(Relaxed) as usize, KITS.len()),
            S::choice(self.edit_pat, PATTERNS),
            S::slider(self.bpm(), 30.0, 300.0),
            S::Slider(self.global_get(1).clamp(0.0, 1.0)),
            S::Slider(self.global_get(0).clamp(0.0, 1.0)),
            S::choice(self.voice, VOICES),
        ]);
        shapes.extend((0..5).map(|i| S::Slider(self.sh.dial(self.voice, i).clamp(0.0, 1.0))));
        shapes.push(S::choice(self.sh.rate.load(Relaxed) as usize, RATES.len()));
        shapes.push(S::choice(self.clock.mode().index(), 2));
        // the bass line's main knobs
        shapes.extend(BASS_ROWS.iter().map(|p| S::Slider(self.sh.bass.param(*p).clamp(0.0, 1.0))));
        shapes
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        let kit = self.sh.kit();
        // the bass line's note route leads the menu, with the settings of the instrument it plays right under it
        let mut rows = vec![("Bass Plays".to_string(), self.bass_route.label(), false)];
        rows.extend(self.bass_route.settings().into_iter().map(|x| (format!("  {}", x.label), x.value, false)));
        rows.extend([
            ("Kit".to_string(), kit.name().to_string(), false),
            ("Pattern".to_string(), format!("{} ({} steps)", pattern_name(self.edit_pat), self.len()), false),
            ("Tempo".to_string(), format!("{:.1} BPM", self.bpm()), false),
            ("Swing".to_string(), self.global_text(1), false),
            ("Accent".to_string(), self.global_text(0), false),
            ("Voice".to_string(), kits::long(kit, self.voice).to_string(), false),
        ]);
        let names = kits::labels(kit, self.voice);
        for i in 0..4 {
            rows.push((names[i].to_string(), self.dial_text(i), false));
        }
        rows.push(("LEVEL".to_string(), self.dial_text(4), false));
        rows.push(("Step rate".to_string(), format!("{} of the clock", RATES[(self.sh.rate.load(Relaxed) as usize).min(RATES.len() - 1)].0), false));
        rows.push((crate::clock::TRANSPORT_LABEL.to_string(), self.clock.mode().label().to_string(), false));
        for p in BASS_ROWS {
            rows.push((format!("Bass {}", bass::NAMES[p]), bass::param_text(p, self.sh.bass.param(p)), false));
        }
        rows
    }
    /// A double tap on the Swing or Accent row: stepping it by the slide's 2 % clicks can miss the default, so it is set back exactly.
    fn reset_row(&mut self, row: usize) -> bool {
        let rows = self.slint_rows();
        let Some((label, _, false)) = rows.get(row) else { return false };
        let g = match label.as_str() {
            "Accent" => 0,
            "Swing" => 1,
            _ => return false,
        };
        self.global_set(g, GLOBAL_DEFAULT[g]);
        true
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        if self.slide.is_some() {
            crate::app::play_kit::PlayHost::kit_edit(self, index, delta);
            return;
        }
        let pre = 1 + self.bass_route.settings().len();
        if index < pre {
            if index == 0 { self.bass_route.step(delta) } else { self.bass_route.adjust(index - 1, delta) }
            return;
        }
        let index = index - pre;
        let n = KITS.len() as i32;
        match index {
            0 => {
                let k = (self.sh.kit.load(Relaxed) as i32 + delta).rem_euclid(n);
                self.press(Id::KitSel(k as u8));
            }
            1 => {
                let p = (self.edit_pat as i32 + delta).rem_euclid(PATTERNS as i32);
                self.choose_pattern(p as usize);
            }
            2 => self.clock.set_bpm((self.bpm() + delta as f32).clamp(30.0, 300.0)),
            3 => self.adjust(Id::Global(1), delta),
            4 => self.adjust(Id::Global(0), delta),
            5 => self.voice = (self.voice as i32 + delta).rem_euclid(VOICES as i32) as usize,
            6..=9 => self.adjust(Id::Dial(index as u8 - 6), delta),
            10 => self.adjust(Id::Dial(4), delta),
            11 => {
                let n = (self.sh.rate.load(Relaxed) as i32 + delta).rem_euclid(RATES.len() as i32);
                self.sh.rate.store(n as u8, Relaxed);
            }
            12 => self.clock.set_mode(self.clock.mode().stepped(delta)),
            13..=20 => {
                let p = BASS_ROWS[index - 13];
                self.sh.bass.set_param(p, self.sh.bass.param(p) + delta as f32 * 0.02);
            }
            _ => {}
        }
    }
    fn draw(&mut self, fb: &mut FrameBuffer) {
        Rectangle::new(Point::new(0, 0), Size::new(WIDTH as u32, HEIGHT as u32)).into_styled(PrimitiveStyle::with_fill(BG)).draw(fb).ok();
        Text::new(NAME, Point::new(16, 30), MonoTextStyle::new(&SPLEEN_16X32, INKC)).draw(fb).ok();
        let dim = MonoTextStyle::new(&SPLEEN_6X12, DIM);
        let ink = MonoTextStyle::new(&SPLEEN_6X12, INKC);
        let kit = self.sh.kit();
        let lines = [
            format!("View {}   Kit {}   Pad layer {}", self.view.name(), kit.name(), LAYERS[self.layer % LAYERS.len()]),
            format!("Pattern {} ({} steps)   Tempo {:.1}   {}", pattern_name(self.edit_pat), self.len(), self.bpm(), if self.clock.running() { "running" } else { "stopped" }),
            format!("Voice {}   Cursor lane {} step {}   Focus {:?}", kits::long(kit, self.voice), self.cur_lane, self.cur_step + 1, self.focus),
            format!("Step type {}   {}", TYPES[self.step_type].0, if self.step_write { "step write" } else { "tap write" }),
        ];
        for (i, l) in lines.iter().enumerate() {
            Text::new(l, Point::new(16, 60 + i as i32 * 16), ink).draw(fb).ok();
        }
        Text::new(&self.view_hint(), Point::new(16, 340), dim).draw(fb).ok();
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(DrumApp::new(Clock::shared(), ctx.get(), ctx.get(), ctx.get(), ctx.try_get()).with_slide())
}

/// A fresh app with the slide up, for the slide's tests.
#[cfg(test)]
pub fn slide_test_app() -> DrumApp {
    DrumApp::new(Arc::new(Clock::new()), Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()), None).with_slide()
}
