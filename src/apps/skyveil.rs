//! SKYVEIL: a drone that fades in and out and fluctuates like the northern lights.
//!
//! An instrument. Nothing sounds until you start it: the first pad (or a note, the Trig jack, or PLAY / F3) raises the
//! sky from a faint whisper over about six seconds; leaving the app or STOP fades it out. Pads set the root (the lowest
//! pad is the root setting, the others climb a minor pentatonic up to three octaves) and the drone glides to it over
//! 2.5 s instead of jumping; a routed note sets the root the same way.
//!
//! The sound (`skyveil/engine.rs`) is 61 sine oscillators: 32 curtain columns whose loudness is a travelling field of
//! light across the sky, a purple low edge, a steady red arc, ray flares that rise in pitch and flicker, a sub and a
//! shimmer. ACTIVITY (0 to 9, like Kp) turns the whole sky from a quiet arc to a full breakup; NIGHT can play a whole
//! night by itself. What each form of aurora means for the sound is in `docs/SKYVEIL.md`.
//!
//! Controls: pads root; D-pad up and down pick a setting, left and right change it, SELECT puts it back; L1 with D-pad
//! left and right moves ACTIVITY from anywhere; a stick click is a breakup; the left depth sensor adds activity, the
//! right one tilts the colour towards the high partials and a quick move towards the sensor throws a ray. R1 opens the menu.
//!
//! Presets: 20 factory presets (`assets/presets/skyveil.json`, written by `tools/gen_skyveil.py`) through the shared
//! preset system (docs/PRESETS.md): the shell's preset sheet lists them (the generic backend drives `instance_params` /
//! `restore_params`) and the last row, PRESET, steps through them with D-pad left and right (SELECT: the first one).
//! A preset sets every other row at once; the engine glides the slow dials, the stereo places and the pitches to the
//! new values, so loading never steps.
//!
//! Audio thread: no locks, no allocation (the engine is all fixed arrays), every sample finite and inside +-1.

#[path = "skyveil/engine.rs"]
pub mod engine;

use super::szyk_kit::{draw_menu, fill, polyline, scene, show_percent, small, szyk_host_methods, title, Audio, Host, ParamDef, PAD_SCALE};
use crate::app::{App, Input, SlintExtra};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::presets::bank::{Bank, GPreset};
use embedded_graphics::pixelcolor::Rgb565;
use engine::{Sky, NCOL, NPATCH, NRAY};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};

pub const NAME: &str = "Skyveil";
pub const ID: &str = "skyveil";

pub const P_ACTIVITY: usize = 0;
pub const P_DRIFT: usize = 1;
pub const P_PULSE: usize = 2;
pub const P_COLOUR: usize = 3;
pub const P_WIDTH: usize = 4;
pub const P_SKY: usize = 5;
pub const P_SCALE: usize = 6;
pub const P_ROOT: usize = 7;
pub const P_SECOND: usize = 8;
pub const P_NIGHT: usize = 9;
pub const P_SEED: usize = 10;
pub const P_LEVEL: usize = 11;
/// The last row: which of the 20 factory presets the sky was set from (see `presets`).
pub const P_PRESET: usize = 12;
/// How many factory presets there are (`assets/presets/skyveil.json`, the same bank the preset sheet lists).
pub const N_PRESETS: usize = 20;

/// The factory bank, read once from the same JSON the shell's preset sheet uses (`crate::presets`). The first preset is
/// the app's own opening sky: its values are the defaults of `DEFS` (a test holds the two together).
pub fn presets() -> &'static [GPreset] {
    static BANK: OnceLock<Vec<GPreset>> = OnceLock::new();
    BANK.get_or_init(|| Bank::for_app("skyveil").map(|b| b.presets).unwrap_or_default())
}

fn preset_name(i: usize) -> String {
    presets().get(i).map_or_else(|| "-".to_string(), |p| p.name.to_uppercase())
}

fn show_colour(v: f32) -> String {
    if v.abs() < 1.0 {
        "GREEN".into()
    } else if v < 0.0 {
        format!("PURPLE {:.0}%", -v)
    } else {
        format!("RED {:.0}%", v)
    }
}

static DEFS: [ParamDef; 13] = [
    ParamDef { label: "Activity", lo: 0.0, hi: 9.0, default: 2.5, step: 0.5, show: |v| format!("Kp {v:.1}") },
    ParamDef { label: "Drift", lo: 0.0, hi: 100.0, default: 40.0, step: 5.0, show: show_percent },
    ParamDef { label: "Pulse", lo: 0.0, hi: 100.0, default: 50.0, step: 5.0, show: show_percent },
    ParamDef { label: "Colour", lo: -100.0, hi: 100.0, default: 0.0, step: 10.0, show: show_colour },
    ParamDef { label: "Width", lo: 0.0, hi: 100.0, default: 70.0, step: 5.0, show: show_percent },
    ParamDef { label: "Sky", lo: 0.0, hi: 2.0, default: 1.0, step: 1.0, show: |v| engine::SKY_NAMES[(v as usize).min(2)].to_uppercase() },
    ParamDef { label: "Scale", lo: 0.0, hi: 7.0, default: 2.0, step: 1.0, show: |v| engine::SCALES[(v as usize).min(7)].to_uppercase() },
    ParamDef { label: "Root", lo: 24.0, hi: 60.0, default: 45.0, step: 1.0, show: super::szyk_kit::show_root },
    ParamDef { label: "Second", lo: 0.0, hi: 6.0, default: 0.0, step: 1.0, show: |v| engine::SECOND_NAMES[(v as usize).min(6)].to_uppercase() },
    ParamDef { label: "Night", lo: 0.0, hi: 5.0, default: 0.0, step: 1.0, show: |v| engine::NIGHT_NAMES[(v as usize).min(5)].to_uppercase() },
    ParamDef { label: "Seed", lo: 1.0, hi: 99.0, default: 7.0, step: 1.0, show: |v| format!("{v:.0}") },
    ParamDef { label: "Level", lo: 0.0, hi: 150.0, default: 100.0, step: 5.0, show: show_percent },
    // Last, so that every other row keeps its place. Stepping it loads a whole sound (`SkyveilApp::tick`); the other rows then glide there.
    ParamDef { label: "Preset", lo: 0.0, hi: (N_PRESETS - 1) as f32, default: 0.0, step: 1.0, show: |v| preset_name(v as usize) },
];

// What the audio thread publishes in `host.scope` (all real state of the sound).
const S_COL: usize = 0; // ..32: each column's loudness
const S_PUR: usize = 32;
const S_RED: usize = 33;
const S_RAY: usize = 34; // ..52: x, strength, flicker of each of six rays
const S_PATCH: usize = 52; // ..64: centre, width, brightness of each of four patches
const S_K: usize = 64;
const S_B: usize = 65;
const S_PW: usize = 66;
const S_U: usize = 67;
const S_PHASE: usize = 68;
const S_FADE: usize = 69;
const S_ROOT: usize = 70;
const S_ON: usize = 71;
const S_LEVEL: usize = 72;
const S_LEN: usize = 74;

const BG: Rgb565 = Rgb565::new(0, 3, 4);
const TITLE: Rgb565 = Rgb565::new(14, 56, 20);
const DIM: Rgb565 = Rgb565::new(6, 28, 12);

/// What the screen thread tells the audio thread besides the settings.
struct Shared {
    /// The drone is wanted: a pad, PLAY and a note raise it; STOP, PLAY again and leaving drop it.
    on: AtomicBool,
    /// Pads that went down since the audio thread last looked (a tap shorter than a block is not lost).
    pads: AtomicU32,
}

pub struct SkyveilApp {
    host: Host,
    shared: Arc<Shared>,
    prev_pads: u32,
    /// The preset whose values the other rows were last set from: a different `Preset` row loads the new one.
    applied: usize,
}

impl SkyveilApp {
    pub fn new(modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>) -> Self {
        Self {
            host: Host::new(NAME, &DEFS, &[P_ACTIVITY, P_COLOUR], S_LEN, &modbus, &mixer, &bus),
            shared: Arc::new(Shared { on: AtomicBool::new(false), pads: AtomicU32::new(0) }),
            prev_pads: 0,
            applied: 0,
        }
    }

    /// Set every row from factory preset `idx` (all but the `Preset` row itself). The sound glides there: the engine
    /// smooths the slow dials, the stereo places and the pitches, so nothing steps.
    pub fn load_preset(&mut self, idx: usize) -> bool {
        let Some(p) = presets().get(idx) else { return false };
        let saved: Vec<crate::app::Param> = p.values.iter().filter(|(l, _)| l != "Preset").map(|(l, n)| crate::app::Param { label: l.clone(), value: String::new(), norm: Some(*n) }).collect();
        self.host.params.restore(&saved);
        self.host.params.set(P_PRESET, idx as f32);
        self.applied = idx;
        true
    }

    /// True when a row has been moved since the preset was loaded (the panel marks the name with a star).
    pub fn edited(&self) -> bool {
        let Some(p) = presets().get(self.host.params.get(P_PRESET) as usize) else { return true };
        p.values.iter().filter(|(l, _)| l != "Preset").any(|(l, n)| self.host.params.index(l).map_or(true, |i| (self.host.params.norm(i) - n).abs() > 1.0e-3))
    }

    /// The pixel screen and the tests set a look in one go.
    pub fn set_look(&mut self, activity: f32, colour: f32, night: f32) {
        self.host.params.set(P_ACTIVITY, activity);
        self.host.params.set(P_COLOUR, colour);
        self.host.params.set(P_NIGHT, night);
    }

    pub fn params(&self) -> &Arc<super::szyk_kit::Params> {
        &self.host.params
    }

    fn panel(&mut self) -> crate::app::SzykExtra {
        let sc = &self.host.scope;
        let on = sc[S_ON].get() > 0.5;
        let fade = sc[S_FADE].get().clamp(0.0, 1.0);
        let vis = fade.sqrt();
        let (k, b, pw) = (sc[S_K].get(), sc[S_B].get(), sc[S_PW].get());
        let kn = (k / 9.0).clamp(0.0, 1.0);
        let (purple, red) = (sc[S_PUR].get(), sc[S_RED].get());
        let form = engine::form(k, b, pw);
        // One quad per column: green, purple edge, red top, height. Then the rays, the patches and four more numbers.
        let mut values: Vec<f32> = Vec::with_capacity(NCOL * 4 + NRAY * 4 + NPATCH * 3 + 4);
        let mut strip = Vec::with_capacity(NCOL);
        for c in 0..NCOL {
            let a = sc[S_COL + c].get().clamp(0.0, 1.0);
            let g = (a.powf(0.6) * 1.2).clamp(0.0, 1.0) * vis;
            let p = (purple * (0.35 + 0.65 * g) * vis * 0.9).clamp(0.0, 1.0);
            let r = (red * (0.25 + 0.75 * g) * (0.4 + 0.6 * kn) * vis).clamp(0.0, 1.0);
            let h = (0.28 + 0.62 * g * (0.5 + 0.5 * kn)).clamp(0.0, 1.0);
            values.extend([g, p, r, h]);
            strip.push(a.sqrt());
        }
        for r in 0..NRAY {
            let o = S_RAY + 3 * r;
            values.extend([sc[o].get(), sc[o + 1].get(), sc[o + 2].get(), 0.0]);
        }
        for p in 0..NPATCH {
            let o = S_PATCH + 3 * p;
            values.extend([sc[o].get(), sc[o + 1].get(), sc[o + 2].get() * vis]);
        }
        values.extend([kn, b, vis, pw]);
        // The horizon: low hills in the panel's units (520 x 352), the same every time.
        let hills = polyline((0..=52).map(|i| {
            let x = i as f32 * 10.0;
            let y = 246.0 - 7.0 * (x * 0.021).sin().abs() - 5.0 * (x * 0.057 + 1.3).sin().abs() - 3.0 * (x * 0.13).sin().abs();
            (x, y)
        }));
        let level = sc[S_LEVEL].get().min(1.0);
        let root = sc[S_ROOT].get().round() as i32;
        let set = crate::song_key::pad_root(self.host.params.get(P_ROOT) as u8) as i32;
        let mut pads = [0.0f32; 16];
        for (pad, lit) in pads.iter_mut().enumerate() {
            *lit = if set + PAD_SCALE[crate::pad_order::rank(pad)] as i32 == root { 1.0 } else { 0.0 };
        }
        let u = sc[S_U].get();
        let phase = sc[S_PHASE].get();
        let night = if u >= 0.0 && phase >= 0.0 {
            let secs = [60.0f32, 180.0, 600.0, 1800.0][(self.host.params.get(P_NIGHT) as usize).clamp(1, 4) - 1];
            let left = ((1.0 - u) * secs).max(0.0);
            format!("{}   {}:{:02} LEFT", engine::PHASE_NAMES[(phase as usize).min(4)], left as u32 / 60, left as u32 % 60)
        } else {
            String::new()
        };
        let facts = format!("Kp {:.1}   \u{B7}   {}   \u{B7}   {}", k, super::szyk_kit::note_name(root.clamp(0, 127) as u8), engine::SCALES[(self.host.params.get(P_SCALE) as usize).min(7)].to_uppercase());
        let prompt = if !on && fade < 0.02 { "PRESS A PAD TO RAISE THE SKY".to_string() } else if !on { "FADING OUT".to_string() } else if fade < 0.98 { format!("FADING IN {:.0}%", fade * 100.0) } else { night };
        let status = if on { "SOUNDING" } else if fade > 0.02 { "FADING OUT" } else { "SILENT" };
        let mut extra = scene(
            21,
            "SKYVEIL",
            "AURORA DRONE \u{B7} 61 PARTIALS",
            status,
            on,
            level,
            (0..4).map(|i| self.host.params.dial(i, false)).collect(),
            [hills, String::new(), String::new(), polyline(strip.iter().enumerate().map(|(i, a)| (i as f32 * 520.0 / (NCOL as f32 - 1.0), 48.0 - 44.0 * a)))],
            pads,
            values,
            "SKY FIELD \u{B7} LIGHT ACROSS THE COLUMNS",
            "PADS root   UP then LEFT / RIGHT preset   STICK CLICK breakup   L1+D-PAD activity   HANDS sky   R1 menu",
        );
        // The preset: its place in the ladder and name (a star when a row has been moved since), and its one line.
        let at = (self.host.params.get(P_PRESET) as usize).min(N_PRESETS - 1);
        let line = format!("PRESET {}/{}   {}{}", at + 1, N_PRESETS, preset_name(at), if self.edited() { " *" } else { "" });
        let about = presets().get(at).map_or_else(String::new, |p| p.purpose.clone());
        extra.labels.extend([form.to_string(), facts, prompt, line, about]);
        extra
    }
}

impl App for SkyveilApp {
    szyk_host_methods!(own_restore);

    // Restored settings are a whole sound (a saved patch, a sheet preset, a user preset), not a preset step: whatever
    // `Preset` row they carry is taken as already loaded, so the values are not overwritten by the bank's.
    fn restore_params(&mut self, saved: &[crate::app::Param]) {
        self.host.params.restore(saved);
        self.applied = (self.host.params.get(P_PRESET) as usize).min(N_PRESETS - 1);
    }

    fn running(&self) -> Option<bool> {
        Some(self.shared.on.load(Ordering::Relaxed))
    }
    fn toggle_running(&mut self) {
        let now = self.shared.on.load(Ordering::Relaxed);
        self.shared.on.store(!now, Ordering::Relaxed);
    }
    // Leaving the app lets the sky fade out; it does not keep playing on its own.
    fn self_running(&self) -> bool {
        false
    }
    fn silence(&mut self) {
        self.shared.on.store(false, Ordering::Relaxed);
    }
    fn on_exit(&mut self) {
        self.shared.on.store(false, Ordering::Relaxed);
    }
    fn tick(&mut self, input: &Input) {
        // A pad that went down starts the sky (if it is not up) and names the root; the audio thread reads the mask.
        let mask = input.grid.iter().enumerate().fold(0u32, |m, (i, d)| m | ((*d as u32) << i));
        let fresh = if self.host.menu { 0 } else { mask & !self.prev_pads };
        self.prev_pads = mask;
        if fresh != 0 {
            self.shared.pads.fetch_or(fresh, Ordering::Relaxed);
            self.shared.on.store(true, Ordering::Relaxed);
        }
        // L1 with D-pad left and right is the second dial: ACTIVITY from anywhere.
        let mut inp = input.clone();
        if input.shoulders[0] {
            let lr = if input.nav_x != 0 { input.nav_x } else { input.knob2 };
            let d = lr + input.knob1;
            if d != 0 {
                self.host.params.nudge(P_ACTIVITY, d);
            }
            inp.nav_x = 0;
            inp.knob1 = 0;
            inp.knob2 = 0;
        }
        // SELECT on the Preset row sends the sky back to the first preset, even when the row is already there.
        let select_first = (input.knob1_press || input.knob2_press) && self.host.row == P_PRESET;
        self.host.tick(&inp, [P_ACTIVITY, P_ACTIVITY]);
        // LEFT / RIGHT (or a drag, a tap, a patch) moved the Preset row: load that preset; the engine glides there.
        let want = (self.host.params.get(P_PRESET) as usize).min(N_PRESETS - 1);
        if select_first || want != self.applied {
            self.load_preset(want);
        }
    }

    fn slint_extra(&mut self) -> SlintExtra {
        if self.host.menu {
            return SlintExtra::None;
        }
        let panel = self.panel();
        SlintExtra::Szyk(self.host.dress(panel))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        if self.host.menu {
            return draw_menu(fb, NAME, &self.host.params.rows(), self.host.row, BG, TITLE, DIM);
        }
        fill(fb, 0, 0, WIDTH as u32, HEIGHT as u32, BG);
        title(fb, NAME, TITLE);
        let sc = &self.host.scope;
        small(fb, &format!("{}   Kp {:.1}", engine::form(sc[S_K].get(), sc[S_B].get(), sc[S_PW].get()), sc[S_K].get()), 20, 56, DIM);
        for c in 0..NCOL {
            let a = sc[S_COL + c].get().clamp(0.0, 1.0).sqrt();
            let h = (a * 200.0) as u32;
            let x = 24 + c as i32 * 19;
            fill(fb, x, 80, 16, 200, Rgb565::new(0, 2, 3));
            fill(fb, x, 280 - h as i32, 16, h, super::szyk_kit::shade(Rgb565::new(1, 14, 6), TITLE, a));
        }
        small(fb, "Pad: root and start   Stick click: breakup   L1 + left / right: activity   R1: menu", 20, 328, DIM);
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        Some(Box::new(SkyProcessor {
            audio: self.host.audio(),
            sky: Sky::new(48_000.0, DEFS[P_SEED].default as u32),
            shared: Arc::clone(&self.shared),
            rate: 48_000.0,
            root: DEFS[P_ROOT].default,
            last_root_param: f32::NAN,
        }))
    }
}

struct SkyProcessor {
    audio: Audio,
    sky: Sky,
    shared: Arc<Shared>,
    rate: f32,
    root: f32,
    last_root_param: f32,
}

impl AudioProcessor for SkyProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        if sample_rate.is_finite() && sample_rate >= 8000.0 && sample_rate != self.rate {
            self.sky.set_rate(sample_rate);
            self.rate = sample_rate;
        }
        let p = Arc::clone(&self.audio.params);
        let c = self.audio.controls((P_ACTIVITY, Some(0)), (P_COLOUR, Some(1)));
        // The root: the Root setting (when it is moved), a pad, or a routed note, whichever came last.
        let set_root = crate::song_key::pad_root(p.get(P_ROOT) as u8);
        let rp = p.get(P_ROOT);
        if rp != self.last_root_param {
            self.last_root_param = rp;
            self.root = set_root as f32;
        }
        let mut note = None;
        self.audio.key_edges(set_root, |n, v| {
            if v > 0 {
                note = Some(n);
            }
        });
        if let Some(n) = note {
            self.root = n as f32;
            self.shared.on.store(true, Ordering::Relaxed);
        }
        let pads = self.shared.pads.swap(0, Ordering::Relaxed);
        if pads != 0 {
            let rank = (0..16usize).filter(|i| pads >> i & 1 == 1).map(crate::pad_order::rank).max().unwrap_or(0);
            self.root = (set_root as f32 + PAD_SCALE[rank] as f32).min(84.0);
        }
        let want = self.shared.on.load(Ordering::Relaxed);
        if want && !self.sky.is_on() {
            self.sky.start();
        } else if !want && self.sky.is_on() {
            self.sky.stop();
        }
        let seed = p.get(P_SEED) as u32;
        self.sky.reseed(seed);
        if c.r1 {
            self.sky.breakup();
        }
        let d = &mut self.sky.d;
        d.activity = (c.joy_x * 0.5 + 0.5) * 9.0;
        d.colour = c.joy_y;
        d.drift = p.norm(P_DRIFT);
        d.pulse = p.norm(P_PULSE);
        d.width = p.norm(P_WIDTH);
        d.sky = p.get(P_SKY) as u8;
        d.scale = p.get(P_SCALE) as u8;
        d.second = p.get(P_SECOND) as u8;
        d.night = p.get(P_NIGHT) as u8;
        d.level = p.get(P_LEVEL) / 100.0;
        d.root = self.root + self.audio.transpose();
        d.hands = c.hands;
        self.sky.render(buffer, channels);

        let s = &self.audio.scope;
        let v = &self.sky.view;
        for i in 0..NCOL {
            s[S_COL + i].set(v.col[i]);
        }
        s[S_PUR].set(v.purple);
        s[S_RED].set(v.red);
        for r in 0..NRAY {
            for j in 0..3 {
                s[S_RAY + 3 * r + j].set(v.ray[r][j]);
            }
        }
        for q in 0..NPATCH {
            for j in 0..3 {
                s[S_PATCH + 3 * q + j].set(v.patch[q][j]);
            }
        }
        s[S_K].set(v.k);
        s[S_B].set(v.b);
        s[S_PW].set(v.patch_w);
        s[S_U].set(v.u);
        s[S_PHASE].set(v.phase.map_or(-1.0, |p| p.index() as f32));
        s[S_FADE].set(v.fade);
        s[S_ROOT].set(v.root);
        s[S_ON].set(if v.on { 1.0 } else { 0.0 });
        self.audio.finish(buffer, channels, S_LEVEL);
    }
}

// `ctx` by that exact name: build.rs finds an app by this signature's text.
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(SkyveilApp::new(ctx.get(), ctx.get(), ctx.get()))
}

#[cfg(test)]
#[path = "skyveil/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "skyveil/preset_tests.rs"]
mod preset_tests;
