//! MONSOON: rain you can play, from a mist to a storm, that never comes round the same way twice.
//!
//! Every raindrop is a note: a short tuned strike on one of 16 surfaces (the pads). The top row is the high surface,
//! the bottom row the low one; across a row the four surfaces are the four notes of the chord. Rain is those strikes
//! arriving at random, a few a second in a drizzle and dozens in a storm.
//!
//! A storm is bigger, not louder: as the rain thickens each drop gets shorter and quieter, the room (a small
//! stereo reverb) gets larger and a low band of wind comes up underneath and ducks under the drops. Lightning moves
//! the chord, and thunder follows it.
//!
//! The weather moves by itself: three slow cycles (about seven, three and one minute) whose timing drifts at
//! random, so it does not repeat. The strip under the picture is the barometer: the last three minutes, and the
//! minute to come as the cycles stand now (the drift makes that a forecast, not a promise). The weather starts
//! from the time of day the app was opened; it is not saved between sessions.
//!
//! What is new in this version (see docs/MONSOON.md):
//! - Thunder is a family of tuned events, picked by the Thunder row: a distant roll, a roll, a deep rumble, a crack,
//!   a crack with a roll after it, and a rumble that lands on the beat. Each is built on the pitch of the chord the
//!   lightning moved to (a sine and its fifth under rolling noise), so it sits in the key. A routed note below C2
//!   is a thunder clap at that pitch. The screen flashes at the strike and glows again when the thunder arrives.
//! - The Groove row adds a rhythm layer: drips laid on a step grid that follows the project tempo, on three
//!   lanes (puddles as the kick, wood or tin in the middle, glass as the hat), with Swing on the off steps, Lock
//!   deciding how exactly they keep time, and quiet ghost drips between them. Groove 0 is the original three eaves.
//! - Tuning picks the chord set the lightning moves through, Surface the material of the four rows (rain, chimes,
//!   metal, wood, sub, music box, frozen, tins).
//! - 20 factory kits (`assets/presets/monsoon.json`, made by `tools/gen_monsoon.py`) through the shared preset
//!   system: the F2 sheet lists them and the last row, PRESET, steps through them. A kit sets every other row; the
//!   engine glides the room, the wind and the loudness so a switch does not click. Each kit has a loudness trim
//!   (`KIT_TRIM`) measured offline so the 20 sit at about the same level.
//!
//! As a ROVE app:
//! - Pads: hold one to put a bucket under that surface: it drips there in time, as loud as the pressure.
//!   Columns set the rate (a beat, a half, three quarters, two thirds), rows halve or double it.
//! - Settings: Root, Weather (where the weather sits, calm to storm), Change (how fast it moves; 0 stops it),
//!   Wind (which side the rain leans to), Lock (the drips' timing, loose to exact), Space (the room), Tuning,
//!   Surface, Groove, Swing, Thunder, and Preset (the 20 kits: D-pad up from Weather wraps round to it, left and
//!   right step, SELECT is the first kit). Opens with Weather selected. The stick pushes Weather (X) and Wind (Y).
//! - L1: hold the weather where it is. Stick click: lightning now.
//! - START (the transport button) lets it rain; stopped, only your buckets and notes sound and the weather waits.
//! - Routed notes and the Trig jack: each note is one drop at that pitch (low notes are puddles, then wood, tin,
//!   glass); a note below C2 is a thunder clap. V/Oct moves the root.
//! - R1 opens the menu. Notes, mixer channel, audio bus, jacks and modulation come from `szyk_kit`.
//!
//! Audio thread: no locks, no allocation (every buffer is a fixed array or built before the stream starts), no
//! panics, every sample finite and inside +-1.

use super::szyk_kit::{draw_menu, fill, note_name, polyline, scene, show_percent, small, szyk_host_methods, title, Audio, Host, ParamDef, RoveSynth};
use crate::app::{App, Input, SlintExtra};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::clock::Clock;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::presets::bank::{Bank, GPreset};
use embedded_graphics::pixelcolor::Rgb565;
use std::sync::{Arc, OnceLock};

const NAME: &str = "Monsoon";
const RIPPLES: usize = 28;
const FORECAST: usize = 16;
const HISTORY: usize = 120;

pub const P_ROOT: usize = 0;
pub const P_WEATHER: usize = 1;
pub const P_CHANGE: usize = 2;
pub const P_WIND: usize = 3;
pub const P_LOCK: usize = 4;
pub const P_SPACE: usize = 5;
pub const P_TUNING: usize = 6;
pub const P_SURFACE: usize = 7;
pub const P_GROOVE: usize = 8;
pub const P_SWING: usize = 9;
pub const P_THUNDER: usize = 10;
/// The last row: which of the 20 factory kits the sound was set from (see `presets`).
pub const P_PRESET: usize = 11;
/// How many factory kits there are (`assets/presets/monsoon.json`, the same bank the preset sheet lists).
pub const N_PRESETS: usize = 20;

pub const TUNINGS: [&str; 8] = ["Sevenths", "Major", "Pentatonic", "Whole tone", "Open", "Dorian", "Strange", "Low fifths"];
pub const SURFACES: [&str; 8] = ["Rain", "Chimes", "Metal", "Wood", "Sub", "Music box", "Frozen", "Tins"];
pub const GROOVES: [&str; 8] = ["Eaves", "Four", "Off-beat", "Broken", "Triplet", "Poly", "Sparse", "Dense"];
pub const THUNDERS: [&str; 7] = ["Off", "Distant", "Roll", "Rumble", "Crack", "Storm", "On beat"];

fn pick(names: &'static [&'static str], v: f32) -> String {
    names[(v.round().max(0.0) as usize).min(names.len() - 1)].to_uppercase()
}

static DEFS: [ParamDef; 12] = [
    ParamDef { label: "Root", lo: 24.0, hi: 60.0, default: 45.0, step: 1.0, show: super::szyk_kit::show_root },
    ParamDef { label: "Weather", lo: 0.0, hi: 100.0, default: 40.0, step: 2.0, show: show_percent },
    ParamDef { label: "Change", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: show_percent },
    ParamDef { label: "Wind", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: show_percent },
    ParamDef { label: "Lock", lo: 0.0, hi: 100.0, default: 70.0, step: 2.0, show: show_percent },
    ParamDef { label: "Space", lo: 0.0, hi: 100.0, default: 60.0, step: 2.0, show: show_percent },
    ParamDef { label: "Tuning", lo: 0.0, hi: 7.0, default: 0.0, step: 1.0, show: |v| pick(&TUNINGS, v) },
    ParamDef { label: "Surface", lo: 0.0, hi: 7.0, default: 0.0, step: 1.0, show: |v| pick(&SURFACES, v) },
    ParamDef { label: "Groove", lo: 0.0, hi: 7.0, default: 0.0, step: 1.0, show: |v| pick(&GROOVES, v) },
    ParamDef { label: "Swing", lo: 0.0, hi: 100.0, default: 0.0, step: 5.0, show: show_percent },
    ParamDef { label: "Thunder", lo: 0.0, hi: 6.0, default: 2.0, step: 1.0, show: |v| pick(&THUNDERS, v) },
    // Last, so that every other row keeps its place. Stepping it loads a whole kit (`MonsoonApp::tick`).
    ParamDef { label: "Preset", lo: 0.0, hi: (N_PRESETS - 1) as f32, default: 0.0, step: 1.0, show: |v| preset_name(v as usize) },
];

/// The factory bank, read once from the same JSON the shell's preset sheet uses (`crate::presets`). The first kit is
/// the app's own opening sound: its values are the defaults of `DEFS` (a test holds the two together).
pub fn presets() -> &'static [GPreset] {
    static BANK: OnceLock<Vec<GPreset>> = OnceLock::new();
    BANK.get_or_init(|| Bank::for_app("monsoon").map(|b| b.presets).unwrap_or_default())
}

fn preset_name(i: usize) -> String {
    presets().get(i).map_or_else(|| "-".to_string(), |p| p.name.to_uppercase())
}

/// The trim of each kit, as a gain on the whole output (the loudness of the 20 kits, measured offline, set equal: the
/// table is printed by `calibrate_trims` in `monsoon/preset_tests.rs`). Kit 0, the opening sound, is 1.
pub const KIT_TRIM: [f32; N_PRESETS] = [1.000, 1.395, 0.899, 1.399, 0.761, 1.877, 0.461, 0.208, 0.948, 1.467, 1.327, 0.937, 1.614, 0.480, 1.594, 1.218, 1.135, 0.450, 1.260, 0.247];

// `host.scope`: per ripple x, y, age in seconds, strength; then:
const S_FORECAST: usize = RIPPLES * 4; // ..+FORECAST: the rain to come, four seconds apart
const S_RAIN: usize = S_FORECAST + FORECAST; // how hard it is raining now, 0..1
const S_WIND: usize = S_RAIN + 1; // the wind's lean, -1..1
const S_CHORD: usize = S_RAIN + 2;
const S_FLASH: usize = S_RAIN + 3;
const S_ROOT: usize = S_RAIN + 4;
const S_RUN: usize = S_RAIN + 5;
const S_LEVEL: usize = S_RAIN + 6;
const S_BOOM: usize = S_RAIN + 7; // how loud the thunder is now, 0..1
const S_STEP: usize = S_RAIN + 8; // the groove's step, 0..15, or -1 when there is no groove
const S_LEN: usize = S_RAIN + 9;

const BG: Rgb565 = Rgb565::new(1, 3, 5);
const TITLE: Rgb565 = Rgb565::new(19, 54, 31);
const DIM: Rgb565 = Rgb565::new(10, 26, 17);

/// The chord sets the lightning moves through, one per Tuning: (semitones above the root, the four notes above that,
/// name). The four surfaces of a row are the four notes of the chord.
pub const CHORD_SETS: [[(u8, [u8; 4], &str); 6]; 8] = [
    // Sevenths (the original six).
    [(0, [0, 3, 7, 10], "m7"), (8, [0, 4, 7, 11], "maj7"), (3, [0, 4, 7, 11], "maj7"), (5, [0, 3, 7, 10], "m7"), (7, [0, 3, 7, 10], "m7"), (10, [0, 4, 7, 10], "7")],
    // Major.
    [(0, [0, 4, 7, 11], "maj7"), (5, [0, 4, 7, 11], "maj7"), (7, [0, 4, 7, 10], "7"), (9, [0, 3, 7, 10], "m7"), (2, [0, 3, 7, 10], "m7"), (4, [0, 3, 7, 10], "m7")],
    // Pentatonic: every chord is four of the five notes of one minor pentatonic scale.
    [(0, [0, 3, 7, 10], "pent"), (0, [0, 5, 7, 10], "pent"), (0, [3, 5, 7, 10], "pent"), (0, [0, 3, 5, 7], "pent"), (0, [0, 3, 5, 10], "pent"), (0, [5, 7, 10, 3], "pent")],
    // Whole tone.
    [(0, [0, 2, 4, 6], "wt"), (2, [0, 2, 4, 6], "wt"), (4, [0, 2, 4, 6], "wt"), (6, [0, 2, 4, 6], "wt"), (8, [0, 2, 4, 6], "wt"), (10, [0, 2, 4, 6], "wt")],
    // Open: suspended fourths and seconds.
    [(0, [0, 2, 7, 9], "sus"), (5, [0, 2, 7, 9], "sus"), (7, [0, 2, 7, 9], "sus"), (10, [0, 2, 7, 9], "sus"), (3, [0, 2, 7, 9], "sus"), (2, [0, 2, 7, 9], "sus")],
    // Dorian.
    [(0, [0, 3, 7, 10], "m7"), (5, [0, 4, 7, 10], "7"), (10, [0, 4, 7, 11], "maj7"), (2, [0, 3, 7, 10], "m7"), (7, [0, 3, 7, 10], "m7"), (3, [0, 4, 7, 11], "maj7")],
    // Strange: diminished, augmented and tritone shapes.
    [(0, [0, 3, 6, 9], "dim"), (1, [0, 4, 6, 10], "alt"), (6, [0, 1, 6, 7], "tri"), (3, [0, 3, 6, 10], "hd"), (8, [0, 4, 8, 10], "aug"), (11, [0, 2, 6, 7], "lyd")],
    // Low fifths.
    [(0, [0, 7, 0, 7], "5"), (7, [0, 7, 0, 7], "5"), (5, [0, 7, 0, 7], "5"), (10, [0, 7, 0, 7], "5"), (3, [0, 7, 0, 7], "5"), (8, [0, 7, 0, 7], "5")],
];

pub struct MonsoonApp {
    host: Host,
    clock: Arc<Clock>,
    /// Raining by itself (the transport button). Off when opened: nothing here sounds until asked to.
    running: Arc<std::sync::atomic::AtomicBool>,
    seed: u32,
    /// How hard it rained, one point every second and a half, newest last. UI thread only.
    history: Vec<f32>,
    ticks: u32,
    /// The kit whose values the other rows were last set from: a different `Preset` row loads the new one.
    applied: usize,
    /// The slide (`slide_kit`, the "Stänk" look in `monsoon_slide.rs`).
    slide: Option<crate::ui_kit::slide_kit::Slide>,
    /// How wet each of the 16 surfaces is, 0..1: fresh drops wet it, it dries by itself (the slide's slabs). UI thread.
    wet: [f32; 16],
}

impl MonsoonApp {
    /// What the slide's pictures read besides the settings (see `monsoon_slide.rs`).
    fn slide_live(&self) -> crate::ui_kit::slide_kit::Live {
        let scope = &self.host.scope;
        let tuning = (self.host.params.get(P_TUNING) as usize).min(7);
        let chord = CHORD_SETS[tuning][(scope[S_CHORD].get() as usize).min(5)];
        let root = note_name(((scope[S_ROOT].get() as u8).saturating_add(chord.0)) % 12 + 12);
        let status = format!("CHORD {}{}", root.trim_end_matches(|c: char| c.is_ascii_digit() || c == '-'), chord.2);
        let lanes = vec![self.wet.to_vec(), self.history.clone(), (0..FORECAST).map(|i| scope[S_FORECAST + i].get()).collect(), self.host.surface.controls().pads.to_vec()];
        let meters = vec![("Rain".into(), scope[S_RAIN].get()), ("Flash".into(), scope[S_FLASH].get()), ("Boom".into(), scope[S_BOOM].get()), ("Step".into(), scope[S_STEP].get()), ("Level".into(), scope[S_LEVEL].get())];
        crate::ui_kit::slide_kit::Live { meters, lanes, status, running: Some(self.running.load(std::sync::atomic::Ordering::Relaxed)), ..Default::default() }
    }

    fn slide_with<R>(&mut self, f: impl FnOnce(&mut dyn crate::app::play_kit::PlayHost) -> R) -> R {
        f(&mut crate::ui_kit::slide_kit::ParamsHost(&self.host.params))
    }

    /// Points the slide's theme file at another folder (tests).
    #[cfg(test)]
    pub fn set_slide_dir(&mut self, dir: std::path::PathBuf) {
        if let Some(s) = self.slide.as_mut() {
            s.set_dir(dir);
        }
    }

    /// Turns the slide off (the older tests drive the menu and its panel).
    #[cfg(test)]
    pub fn without_slide(mut self) -> Self {
        self.slide = None;
        self
    }

    /// The slabs: each ringing drop wets the surface it fell on, more the fresher and harder it is; all dry slowly.
    fn soak(&mut self) {
        for w in self.wet.iter_mut() {
            *w *= 0.996;
        }
        for r in 0..RIPPLES {
            let (x, y, age, strength) = (self.host.scope[r * 4].get(), self.host.scope[r * 4 + 1].get(), self.host.scope[r * 4 + 2].get(), self.host.scope[r * 4 + 3].get());
            if strength > 0.0 && age < 0.9 {
                let i = ((y.clamp(0.0, 0.999) * 4.0) as usize) * 4 + (x.clamp(0.0, 0.999) * 4.0) as usize;
                self.wet[i] = (self.wet[i] + 0.004 * strength * (1.0 - age)).min(1.0);
            }
        }
    }

    pub fn new(clock: Arc<Clock>, modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>) -> Self {
        // The weather starts somewhere different each time: from the clock on the wall.
        let seed = if cfg!(test) { 0x5eed_1235 } else { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u32).unwrap_or(1) | 1 }; // a fixed seed in tests: two runs must be comparable
        Self::seeded(clock, modbus, mixer, bus, seed)
    }

    pub fn seeded(clock: Arc<Clock>, modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>, seed: u32) -> Self {
        Self { host: Host::new(NAME, &DEFS, &[P_WEATHER, P_WIND], S_LEN, &modbus, &mixer, &bus), clock, running: Arc::new(std::sync::atomic::AtomicBool::new(false)), seed, history: Vec::with_capacity(HISTORY + 1), ticks: 0, applied: 0, slide: Some(crate::ui_kit::slide_kit::Slide::new(&super::monsoon_slide::SPEC)), wet: [0.0; 16] }
    }

    pub fn params(&self) -> &Arc<super::szyk_kit::Params> {
        &self.host.params
    }

    /// Set every row from factory kit `idx` (all but the `Preset` row itself). The engine glides the room, the wind and
    /// the loudness, and only new drops use the new surfaces, so nothing steps.
    pub fn load_preset(&mut self, idx: usize) -> bool {
        let Some(p) = presets().get(idx) else { return false };
        let saved: Vec<crate::app::Param> = p.values.iter().filter(|(l, _)| l != "Preset").map(|(l, n)| crate::app::Param { label: l.clone(), value: String::new(), norm: Some(*n) }).collect();
        self.host.params.restore(&saved);
        self.host.params.set(P_PRESET, idx as f32);
        self.applied = idx;
        true
    }

    /// True when a row has been moved since the kit was loaded (the panel marks the name with a star).
    pub fn edited(&self) -> bool {
        let Some(p) = presets().get(self.host.params.get(P_PRESET) as usize) else { return true };
        p.values.iter().filter(|(l, _)| l != "Preset").any(|(l, n)| self.host.params.index(l).map_or(true, |i| (self.host.params.norm(i) - n).abs() > 1.0e-3))
    }
}

/// The 4 x 4 surfaces on the panel: the unit square, 250 units a side.
fn place(x: f32, y: f32) -> (f32, f32) {
    (135.0 + x * 250.0, 6.0 + y * 250.0)
}

fn weather_name(rain: f32) -> &'static str {
    match rain {
        r if r < 0.15 => "MIST",
        r if r < 0.4 => "DRIZZLE",
        r if r < 0.65 => "RAIN",
        r if r < 0.85 => "DOWNPOUR",
        _ => "STORM",
    }
}

impl App for MonsoonApp {
    szyk_host_methods!(own_restore);

    crate::slide_app_hooks!();

    // Restored settings are a whole sound (a saved patch, a sheet kit, a user preset), not a kit step: whatever `Preset`
    // row they carry is taken as already loaded, so the values are not overwritten by the bank's.
    fn restore_params(&mut self, saved: &[crate::app::Param]) {
        self.host.params.restore(saved);
        self.applied = (self.host.params.get(P_PRESET) as usize).min(N_PRESETS - 1);
    }

    fn running(&self) -> Option<bool> {
        Some(self.running.load(std::sync::atomic::Ordering::Relaxed))
    }

    fn toggle_running(&mut self) {
        self.running.fetch_xor(true, std::sync::atomic::Ordering::Relaxed);
    }

    fn tick(&mut self, input: &Input) {
        // SELECT on the Preset row sends the sound back to the first kit, even when the row is already there.
        let select_first = (input.knob1_press || input.knob2_press) && self.host.row == P_PRESET && self.slide.is_none();
        if let Some(mut s) = self.slide.take() {
            self.host.tick_slide(input, [P_ROOT, P_WEATHER], &mut s);
            self.slide = Some(s);
        } else {
            self.host.tick(input, [P_ROOT, P_WEATHER]);
        }
        self.soak();
        let want = (self.host.params.get(P_PRESET) as usize).min(N_PRESETS - 1);
        if select_first || want != self.applied {
            self.load_preset(want);
        }
        if self.ticks % 90 == 0 {
            self.history.push(self.host.scope[S_RAIN].get());
            if self.history.len() > HISTORY {
                self.history.remove(0);
            }
        }
        self.ticks = self.ticks.wrapping_add(1);
    }

    fn slint_extra(&mut self) -> SlintExtra {
        if self.slide.is_some() {
            return match crate::ui_kit::pan::rest_picture(self, 0) {
                Some(e) => SlintExtra::Screen(e),
                None => SlintExtra::None,
            };
        }
        if self.host.menu {
            return SlintExtra::None;
        }
        let pads = self.host.surface.controls().pads;
        let scope = &self.host.scope;
        let (rain, wind) = (scope[S_RAIN].get(), scope[S_WIND].get());
        // The 16 surfaces: the outline and the lines between them.
        let mut ground = String::from("M 135 6 L 385 6 L 385 256 L 135 256 Z ");
        for i in 1..4 {
            let t = i as f32 * 62.5;
            ground.push_str(&format!("M {:.1} 6 L {:.1} 256 M 135 {:.1} L 385 {:.1} ", 135.0 + t, 135.0 + t, 6.0 + t, 6.0 + t));
        }
        // The rain in the air: streaks beside the field, more of them the harder it rains, leaning with the wind.
        // Where each one is drawn comes from the frame count, so they fall; how many and how slanted is the engine's.
        let mut streaks = String::new();
        let count = (rain * 46.0) as u32 + 2;
        for i in 0..count {
            let h = i.wrapping_mul(2_654_435_761).wrapping_add(self.ticks.wrapping_mul(7 + i % 5)) % 10_000;
            let side = if i % 2 == 0 { 20.0 } else { 398.0 };
            let x = side + (h % 100) as f32;
            let y = ((h / 100 + self.ticks * (3 + i % 3)) % 240) as f32 + 6.0;
            let len = 5.0 + 9.0 * rain;
            streaks.push_str(&format!("M {x:.1} {y:.1} l {:.1} {len:.1} ", wind * len * 0.8));
        }
        // Every drop that is still ringing: a ring that widens as it fades. Held pads: a bucket. Marks of style 5 and 7
        // are soft glows (a radial falloff to nothing, no edge): the lightning, and the thunder arriving.
        let mut marks = Vec::new();
        let flash = scope[S_FLASH].get();
        if flash > 0.04 {
            marks.extend([260.0, 120.0, 80.0 + 260.0 * flash, 5.0]);
        }
        let boom = scope[S_BOOM].get();
        if boom > 0.03 {
            marks.extend([260.0, 250.0, 70.0 + 190.0 * boom.min(1.0), 7.0]);
        }
        for r in 0..RIPPLES {
            let (x, y, age, strength) = (scope[r * 4].get(), scope[r * 4 + 1].get(), scope[r * 4 + 2].get(), scope[r * 4 + 3].get());
            if strength > 0.0 && age < 0.9 {
                let (px, py) = place(x, y);
                marks.extend([px, py, 2.0 + age * (10.0 + 26.0 * strength), 4.0]);
            }
        }
        for (i, p) in pads.iter().enumerate() {
            if *p > 0.02 {
                let (x, y) = place((i % 4) as f32 * 0.25 + 0.125, (i / 4) as f32 * 0.25 + 0.125);
                marks.extend([x, y, 9.0 + 9.0 * p, 0.0]);
            }
        }
        // The groove's 16 steps under the field: a dot each, the present step a small soft glow.
        let step = scope[S_STEP].get();
        if step >= 0.0 {
            for i in 0..16 {
                marks.extend([135.0 + i as f32 * 250.0 / 15.0, 268.0, 1.6, 1.0]);
            }
            marks.extend([135.0 + step.clamp(0.0, 15.0) * 250.0 / 15.0, 268.0, 12.0, 7.0]);
        }
        // The barometer: what it did (left three quarters) and what the cycles say comes next (the last quarter).
        let past = polyline(self.history.iter().enumerate().map(|(i, v)| (390.0 - (self.history.len() - 1 - i) as f32 * 390.0 / (HISTORY - 1) as f32, 50.0 - v * 46.0)));
        let next = polyline((0..FORECAST).map(|i| (396.0 + i as f32 * 124.0 / (FORECAST - 1) as f32, 50.0 - scope[S_FORECAST + i].get() * 46.0)));
        let tuning = (self.host.params.get(P_TUNING) as usize).min(7);
        let chord = CHORD_SETS[tuning][(scope[S_CHORD].get() as usize).min(5)];
        let root = note_name(((scope[S_ROOT].get() as u8).saturating_add(chord.0)) % 12 + 12);
        let chord_name = format!("{}{}", root.trim_end_matches(|c: char| c.is_ascii_digit() || c == '-'), chord.2);
        let mut extra = self.host.dress(scene(
            9,
            "MONSOON",
            &format!("16 SURFACES \u{B7} CHORD {chord_name}"),
            if scope[S_RUN].get() > 0.5 { weather_name(rain) } else { "STOPPED" },
            scope[S_RUN].get() > 0.5,
            scope[S_LEVEL].get(),
            vec![self.host.params.dial(P_WEATHER, true), self.host.params.dial(P_CHANGE, false), self.host.params.dial(P_LOCK, false), self.host.params.dial(P_SPACE, false)],
            [ground, streaks, String::new(), format!("{past}M 393 4 L 393 50 {next}")],
            pads,
            marks,
            "BAROMETER \u{B7} 3 MIN BACK \u{B7} 1 MIN AHEAD",
            "START rain   PADS drip in time   UP then LEFT / RIGHT kit   STICK weather / wind   L1 hold   CLICK lightning",
        ));
        // The kit: its place in the list and name (a star once a row has been moved), its one line, and the settings
        // the four cards may not show.
        let at = (self.host.params.get(P_PRESET) as usize).min(N_PRESETS - 1);
        let p = &self.host.params;
        extra.labels.extend([
            format!("KIT {}/{}", at + 1, N_PRESETS),
            format!("{}{}", preset_name(at), if self.edited() { " *" } else { "" }),
            presets().get(at).map_or_else(String::new, |k| k.purpose.clone()),
            format!("TUNING {}\nSURFACE {}\nGROOVE {}\nTHUNDER {}", p.text(P_TUNING), p.text(P_SURFACE), p.text(P_GROOVE), p.text(P_THUNDER)),
        ]);
        SlintExtra::Szyk(extra)
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        Some(Box::new(MonsoonProcessor { audio: self.host.audio(), engine: engine::Monsoon::new(48_000.0, self.seed), clock: Arc::clone(&self.clock), running: Arc::clone(&self.running), rate: 48_000.0 }))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        if self.host.menu {
            return draw_menu(fb, NAME, &self.host.params.rows(), self.host.row, BG, TITLE, DIM);
        }
        fill(fb, 0, 0, WIDTH as u32, HEIGHT as u32, BG);
        title(fb, NAME, TITLE);
        let rain = self.host.scope[S_RAIN].get();
        small(fb, &format!("{}   Root {}   Weather {}", weather_name(rain), self.host.params.text(P_ROOT), self.host.params.text(P_WEATHER)), 20, 56, DIM);
        for r in 0..RIPPLES {
            if self.host.scope[r * 4 + 3].get() > 0.0 && self.host.scope[r * 4 + 2].get() < 0.6 {
                fill(fb, 200 + (self.host.scope[r * 4].get() * 240.0) as i32, 76 + (self.host.scope[r * 4 + 1].get() * 240.0) as i32, 5, 5, TITLE);
            }
        }
        small(fb, "Pads: a bucket there, dripping in time.  Stick: weather / wind", 20, 328, DIM);
        small(fb, "START: rain   L1: hold the weather   Stick click: lightning   R1: menu", 20, 344, DIM);
    }
}

struct MonsoonProcessor {
    audio: Audio,
    engine: engine::Monsoon,
    clock: Arc<Clock>,
    running: Arc<std::sync::atomic::AtomicBool>,
    rate: f32,
}

impl AudioProcessor for MonsoonProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        if self.rate != sample_rate {
            self.engine.set_rate(sample_rate); // the room's buffers were sized for any rate when the engine was built
            self.rate = sample_rate;
        }
        let c = self.audio.controls((P_WEATHER, Some(0)), (P_WIND, Some(1)));
        let root = crate::song_key::pad_root(self.audio.params.get(P_ROOT) as u8);
        let transpose = self.audio.transpose();
        let engine = &mut self.engine;
        // A routed note, or the Trig jack going high, is one drop at that pitch.
        self.audio.key_edges(root, |note, vel| if vel > 0 { engine.play(note as f32 + transpose, vel as f32 / 127.0) });
        let p = &self.audio.params;
        let root = root as f32 + transpose;
        self.engine.set(root, p.norm(P_CHANGE), p.norm(P_LOCK), p.norm(P_SPACE), self.clock.bpm());
        let kit = (p.get(P_PRESET) as usize).min(N_PRESETS - 1);
        self.engine.set_kit(p.get(P_TUNING) as usize, p.get(P_SURFACE) as usize, p.get(P_GROOVE) as usize, p.norm(P_SWING), p.get(P_THUNDER) as usize, KIT_TRIM[kit]);
        self.engine.run(self.running.load(std::sync::atomic::Ordering::Relaxed));
        self.engine.set_controls(&c);
        self.engine.render(buffer, channels);
        let scope = &self.audio.scope;
        self.engine.publish(&scope[..S_RAIN]);
        scope[S_RAIN].set(self.engine.rain());
        scope[S_WIND].set(c.joy_y);
        scope[S_CHORD].set(self.engine.chord() as f32);
        scope[S_FLASH].set(self.engine.flash());
        scope[S_BOOM].set(self.engine.boom());
        scope[S_STEP].set(self.engine.step());
        scope[S_ROOT].set(root.clamp(0.0, 127.0));
        scope[S_RUN].set(if self.running.load(std::sync::atomic::Ordering::Relaxed) { 1.0 } else { 0.0 });
        self.audio.finish(buffer, channels, S_LEVEL);
    }
}

#[path = "monsoon/engine.rs"]
mod engine;

// `ctx` by that exact name: build.rs finds an app by this signature's text.
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(MonsoonApp::new(Clock::shared(), ctx.get(), ctx.get(), ctx.get()))
}

#[cfg(test)]
#[path = "monsoon/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "monsoon/preset_tests.rs"]
mod preset_tests;

/// A fresh app for the slide's tests.
#[cfg(test)]
pub fn slide_test_app() -> MonsoonApp {
    MonsoonApp::seeded(Arc::new(Clock::new()), Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), 0x5eed_1235)
}

/// The name of setting `i` (the slide's tests check their indices against it).
#[cfg(test)]
pub fn control_name(i: usize) -> &'static str {
    DEFS[i].label
}

/// The text of setting `i` (the slide's tests).
#[cfg(test)]
pub fn control_text(i: usize, app: &MonsoonApp) -> String {
    app.host.params.text(i)
}
