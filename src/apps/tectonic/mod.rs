//! TECTONIC: a bass synth whose sound never sits still. Slow geological movement under a playable bass.
//!
//! A note is a stack of real oscillators (a band-limited morphing wavetable with a phase-modulation layer, three
//! PolyBLEP saws spread in pitch and across the stereo field, a sine sub an octave down) through a stereo
//! zero-delay-feedback Moog-style ladder, an optional formant growl and an asymmetric drive. Under it eight "plates"
//! (three smooth random walks, three LFOs, the two outputs of a Lorenz attractor; periods from 8 s to two and a half
//! minutes, none in a whole-number ratio) move the wavetable, the cutoff, the resonance, the detune, the drive, the
//! sub, the width and the growl's vowel. Pressure builds tension while it sounds; a quake (a stick click, the hero
//! touched, the "Tectonic: Quake" input, or by itself when Fault is Auto) lets it go as a sudden opening, a burst of
//! drive and a pitch dive that decay. The weight stage keeps the low end mono below a Linkwitz-Riley crossover,
//! puts the width only above it and limits the output below full scale.
//!
//! The pads are a bass keyboard in the chosen scale (`pad_order::rank`: bottom-left lowest); routed notes play it too.
//! A 16-step pattern, an arpeggio or a drone can play it on its own (START / F3). On the slide's HOME the platter
//! scrubs the evolution clock. docs/TECTONIC.md has every control, what was measured and what was not.

pub mod dsp;
pub mod engine;
pub mod plates;
pub mod seq;
mod slide;
#[cfg(test)]
mod tests;

use crate::app::{App, Input, SlintExtra};
use crate::apps::szyk_kit::{fill, show_percent, small, szyk_host_methods, title, Audio, Host, ParamDef};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::clock::Clock;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::util::AtomicF32;
use embedded_graphics::pixelcolor::Rgb565;
use engine::{Engine, Settings};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

pub const NAME: &str = "Tectonic";

// The settings, in menu order. The first five are HOME's macros and have modulation inputs.
pub const P_PRESSURE: usize = 0;
pub const P_DRIFT: usize = 1;
pub const P_CUTOFF: usize = 2;
pub const P_DRIVE: usize = 3;
pub const P_WEIGHT: usize = 4;
pub const P_WAVE: usize = 5;
pub const P_BLEND: usize = 6;
pub const P_DETUNE: usize = 7;
pub const P_FM: usize = 8;
pub const P_RATIO: usize = 9;
pub const P_RESO: usize = 10;
pub const P_ENV: usize = 11;
pub const P_DECAY: usize = 12;
pub const P_SLOPE: usize = 13;
pub const P_TOUCH: usize = 14;
pub const P_RATE: usize = 15;
pub const P_CHAOS: usize = 16;
pub const P_RESTART: usize = 17;
pub const P_SEED: usize = 18;
pub const P_FAULT: usize = 19;
/// The six "moves" (how far the plates push a destination): wave, cutoff, reso, spread, drive, sub.
pub const P_MV_WAVE: usize = 20;
pub const P_MV_SUB: usize = 25;
pub const P_ROOT: usize = 26;
pub const P_SCALE: usize = 27;
pub const P_VOICES: usize = 28;
pub const P_GLIDE: usize = 29;
pub const P_ATTACK: usize = 30;
pub const P_RELEASE: usize = 31;
pub const P_MODE: usize = 32;
pub const P_PATTERN: usize = 33;
pub const P_DENSITY: usize = 34;
pub const P_SLIDES: usize = 35;
pub const P_ACCENTS: usize = 36;
pub const P_STEP: usize = 37;
pub const P_MONO: usize = 38;
pub const P_WIDTH: usize = 39;
pub const P_MV_WIDTH: usize = 40;
pub const P_GROWL: usize = 41;
pub const P_LEVEL: usize = 42;
pub const P_PRESET: usize = 43;
pub const NP: usize = 44;

pub const SCALES: [(&str, &[i32]); 6] = [
    ("Minor pent", &[0, 3, 5, 7, 10]),
    ("Minor", &[0, 2, 3, 5, 7, 8, 10]),
    ("Dorian", &[0, 2, 3, 5, 7, 9, 10]),
    ("Phrygian", &[0, 1, 3, 5, 7, 8, 10]),
    ("Major", &[0, 2, 4, 5, 7, 9, 11]),
    ("Chromatic", &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]),
];
pub const RATIOS: [f32; 5] = [0.5, 1.0, 1.5, 2.0, 3.0];
pub const MODES: [&str; 4] = ["Off", "Drone", "Pulse", "Arp"];

fn pick(names: &[&str], v: f32) -> String {
    names[(v.round().max(0.0) as usize).min(names.len() - 1)].to_string()
}
/// The cutoff setting (0..100) in Hz: 30 Hz to 8 kHz, exponential.
pub fn cutoff_hz(v: f32) -> f32 {
    30.0 * 2f32.powf(v / 100.0 * 8.06)
}
fn show_hz(v: f32) -> String {
    let hz = cutoff_hz(v);
    if hz >= 1000.0 {
        format!("{:.1}k", hz / 1000.0)
    } else {
        format!("{hz:.0} Hz")
    }
}
fn show_ms(v: f32) -> String {
    if v >= 1000.0 {
        format!("{:.1} s", v / 1000.0)
    } else {
        format!("{v:.0} ms")
    }
}

pub static DEFS: [ParamDef; NP] = [
    ParamDef { label: "Pressure", lo: 0.0, hi: 100.0, default: 30.0, step: 2.0, show: show_percent },
    ParamDef { label: "Drift", lo: 0.0, hi: 100.0, default: 60.0, step: 2.0, show: show_percent },
    ParamDef { label: "Cutoff", lo: 0.0, hi: 100.0, default: 35.0, step: 1.0, show: show_hz },
    ParamDef { label: "Drive", lo: 0.0, hi: 100.0, default: 35.0, step: 2.0, show: show_percent },
    ParamDef { label: "Weight", lo: 0.0, hi: 100.0, default: 60.0, step: 2.0, show: show_percent },
    ParamDef { label: "Wave", lo: 0.0, hi: 100.0, default: 30.0, step: 1.0, show: |v| pick(&dsp::FRAME_NAMES, v / 100.0 * 7.0) },
    ParamDef { label: "Blend", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: show_percent },
    ParamDef { label: "Detune", lo: 0.0, hi: 50.0, default: 12.0, step: 1.0, show: |v| format!("{v:.0} ct") },
    ParamDef { label: "FM", lo: 0.0, hi: 100.0, default: 0.0, step: 2.0, show: show_percent },
    ParamDef { label: "Ratio", lo: 0.0, hi: 4.0, default: 1.0, step: 1.0, show: |v| format!("x{}", RATIOS[(v.round().max(0.0) as usize).min(4)]) },
    ParamDef { label: "Reso", lo: 0.0, hi: 100.0, default: 35.0, step: 2.0, show: show_percent },
    ParamDef { label: "Env", lo: 0.0, hi: 100.0, default: 40.0, step: 2.0, show: show_percent },
    ParamDef { label: "Decay", lo: 10.0, hi: 2000.0, default: 400.0, step: 10.0, show: show_ms },
    ParamDef { label: "Slope", lo: 0.0, hi: 1.0, default: 0.0, step: 1.0, show: |v| pick(&["24 dB", "12 dB"], v) },
    ParamDef { label: "Touch", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: show_percent },
    ParamDef { label: "Rate", lo: 25.0, hi: 400.0, default: 100.0, step: 5.0, show: |v| format!("x{:.2}", v / 100.0) },
    ParamDef { label: "Chaos", lo: 0.0, hi: 100.0, default: 40.0, step: 2.0, show: show_percent },
    ParamDef { label: "Restart", lo: 0.0, hi: 1.0, default: 0.0, step: 1.0, show: |v| pick(&["Global", "Per note"], v) },
    ParamDef { label: "Seed", lo: 1.0, hi: 64.0, default: 1.0, step: 1.0, show: |v| format!("#{v:.0}") },
    ParamDef { label: "Fault", lo: 0.0, hi: 1.0, default: 1.0, step: 1.0, show: |v| pick(&["Off", "Auto"], v) },
    ParamDef { label: "Wave mv", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: show_percent },
    ParamDef { label: "Cutoff mv", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: show_percent },
    ParamDef { label: "Reso mv", lo: 0.0, hi: 100.0, default: 30.0, step: 2.0, show: show_percent },
    ParamDef { label: "Spread mv", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: show_percent },
    ParamDef { label: "Drive mv", lo: 0.0, hi: 100.0, default: 40.0, step: 2.0, show: show_percent },
    ParamDef { label: "Sub mv", lo: 0.0, hi: 100.0, default: 30.0, step: 2.0, show: show_percent },
    ParamDef { label: "Root", lo: 24.0, hi: 48.0, default: 33.0, step: 1.0, show: crate::apps::szyk_kit::show_root },
    ParamDef { label: "Scale", lo: 0.0, hi: 5.0, default: 0.0, step: 1.0, show: |v| SCALES[(v.round().max(0.0) as usize).min(5)].0.to_string() },
    ParamDef { label: "Voices", lo: 1.0, hi: 3.0, default: 1.0, step: 1.0, show: |v| if v < 1.5 { "Mono".into() } else { format!("Para {v:.0}") } },
    ParamDef { label: "Glide", lo: 0.0, hi: 1000.0, default: 60.0, step: 10.0, show: show_ms },
    ParamDef { label: "Attack", lo: 1.0, hi: 2000.0, default: 8.0, step: 1.0, show: show_ms },
    ParamDef { label: "Release", lo: 5.0, hi: 4000.0, default: 300.0, step: 5.0, show: show_ms },
    ParamDef { label: "Mode", lo: 0.0, hi: 3.0, default: 0.0, step: 1.0, show: |v| pick(&MODES, v) },
    ParamDef { label: "Pattern", lo: 0.0, hi: 15.0, default: 0.0, step: 1.0, show: |v| format!("P{:.0}", v + 1.0) },
    ParamDef { label: "Density", lo: 0.0, hi: 100.0, default: 70.0, step: 2.0, show: show_percent },
    ParamDef { label: "Slides", lo: 0.0, hi: 100.0, default: 30.0, step: 2.0, show: show_percent },
    ParamDef { label: "Accents", lo: 0.0, hi: 100.0, default: 30.0, step: 2.0, show: show_percent },
    ParamDef { label: "Step", lo: 0.0, hi: 4.0, default: 1.0, step: 1.0, show: |v| pick(&seq::DIV_NAMES, v) },
    ParamDef { label: "Mono below", lo: 40.0, hi: 250.0, default: 120.0, step: 5.0, show: |v| format!("{v:.0} Hz") },
    ParamDef { label: "Width", lo: 0.0, hi: 100.0, default: 60.0, step: 2.0, show: show_percent },
    ParamDef { label: "Width mv", lo: 0.0, hi: 100.0, default: 40.0, step: 2.0, show: show_percent },
    ParamDef { label: "Growl", lo: 0.0, hi: 100.0, default: 0.0, step: 2.0, show: show_percent },
    ParamDef { label: "Level", lo: 0.0, hi: 100.0, default: 80.0, step: 2.0, show: show_percent },
    ParamDef { label: "Preset", lo: 0.0, hi: (N_PRESETS - 1) as f32, default: 0.0, step: 1.0, show: |v| PRESETS[(v.round().max(0.0) as usize).min(N_PRESETS - 1)].0.to_uppercase() },
];

pub const N_PRESETS: usize = 10;
/// The factory sounds: a name and the settings it changes from the defaults (display units). The first is the
/// opening sound, the defaults themselves.
pub static PRESETS: [(&str, &[(usize, f32)]); N_PRESETS] = [
    ("Continental", &[]),
    ("Subduction", &[(P_MODE, 1.0), (P_CUTOFF, 25.0), (P_RESO, 55.0), (P_DRIFT, 80.0), (P_RATE, 50.0), (P_WAVE, 60.0), (P_BLEND, 30.0), (P_WEIGHT, 80.0), (P_PRESSURE, 50.0), (P_ATTACK, 800.0), (P_RELEASE, 1500.0)]),
    ("Magma", &[(P_DRIVE, 70.0), (P_CUTOFF, 45.0), (P_RESO, 30.0), (P_GROWL, 40.0), (P_WAVE, 70.0), (P_FM, 25.0), (P_RATIO, 3.0), (P_CHAOS, 70.0)]),
    ("Fault Line", &[(P_PRESSURE, 85.0), (P_FAULT, 1.0), (P_DRIFT, 70.0), (P_CHAOS, 60.0), (P_DRIVE, 50.0), (P_ENV, 60.0)]),
    ("Bedrock", &[(P_BLEND, 10.0), (P_WAVE, 0.0), (P_WEIGHT, 90.0), (P_DETUNE, 3.0), (P_CUTOFF, 30.0), (P_DRIFT, 30.0), (P_WIDTH, 30.0), (P_DRIVE, 20.0)]),
    ("Pangaea", &[(P_VOICES, 3.0), (P_ATTACK, 400.0), (P_RELEASE, 2500.0), (P_DETUNE, 25.0), (P_WIDTH, 85.0), (P_DRIFT, 70.0), (P_RATE, 40.0), (P_CUTOFF, 40.0)]),
    ("Aftershock", &[(P_MODE, 2.0), (P_PATTERN, 4.0), (P_DENSITY, 70.0), (P_SLIDES, 40.0), (P_ACCENTS, 50.0), (P_ENV, 70.0), (P_DECAY, 250.0), (P_RESO, 60.0), (P_CUTOFF, 25.0)]),
    ("Tremor", &[(P_MODE, 2.0), (P_PATTERN, 10.0), (P_DENSITY, 90.0), (P_ACCENTS, 20.0), (P_SLIDES, 10.0), (P_DECAY, 120.0), (P_CUTOFF, 30.0), (P_DRIVE, 50.0), (P_STEP, 2.0)]),
    ("Abyssal", &[(P_ROOT, 28.0), (P_CUTOFF, 18.0), (P_RESO, 20.0), (P_WEIGHT, 100.0), (P_DRIFT, 50.0), (P_RATE, 25.0), (P_GROWL, 25.0), (P_MODE, 1.0), (P_ATTACK, 1500.0), (P_RELEASE, 3000.0)]),
    ("Rift Arp", &[(P_MODE, 3.0), (P_DENSITY, 85.0), (P_GLIDE, 30.0), (P_WAVE, 45.0), (P_BLEND, 70.0), (P_CUTOFF, 40.0), (P_ENV, 50.0)]),
];

// `host.scope` slots: what the audio thread publishes for the screens.
pub const S_PLATES: usize = 0;
pub const S_DESTS: usize = S_PLATES + plates::N;
pub const S_TENSION: usize = S_DESTS + plates::ND;
pub const S_QUAKE: usize = S_TENSION + 1;
pub const S_TIME: usize = S_TENSION + 2;
pub const S_CUT: usize = S_TENSION + 3;
pub const S_NOTE: usize = S_TENSION + 4;
pub const S_STEP: usize = S_TENSION + 5;
pub const S_GATE: usize = S_TENSION + 6;
pub const S_LEVEL: usize = S_TENSION + 7;
pub const S_LEN: usize = S_TENSION + 8;

/// One second of history every this many frames, for HOME's strata.
const HIST_EVERY: u32 = 10;
pub const HISTORY: usize = 360;

const BG: Rgb565 = Rgb565::new(2, 3, 2);
const TITLE: Rgb565 = Rgb565::new(28, 26, 6);
const DIM: Rgb565 = Rgb565::new(16, 30, 13);

pub struct TectonicApp {
    host: Host,
    clock: Arc<Clock>,
    running: Arc<AtomicBool>,
    /// Quakes asked for from the UI side (the hero touched); the audio thread acts on a changed count.
    quake_req: Arc<AtomicU32>,
    /// The "Tectonic: Quake" input: a rising edge past 0.5 is a quake.
    quake_in: Arc<AtomicF32>,
    /// The platter's scrub so far, seconds of evolution (the audio thread applies what changed since it last looked).
    scrub: Arc<AtomicF32>,
    last_angle: Option<f64>,
    pointer_down: bool,
    applied: usize,
    slide: Option<crate::ui_kit::slide_kit::Slide>,
    /// HOME's strata: the last minute of (cutoff, wave, drive, sub moves, tension), one entry per `HIST_EVERY` frames.
    pub history: Vec<[f32; 5]>,
    ticks: u32,
}

impl TectonicApp {
    pub fn new(clock: Arc<Clock>, modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>) -> Self {
        // the tables are built here, on the UI thread, never first on the audio thread
        let _ = dsp::tables();
        plates::warm();
        let host = Host::new(NAME, &DEFS, &[P_PRESSURE, P_DRIFT, P_CUTOFF, P_DRIVE, P_WEIGHT], S_LEN, &modbus, &mixer, &bus);
        let quake_in = modbus.register("Tectonic: Quake");
        TectonicApp {
            host,
            clock,
            running: Arc::new(AtomicBool::new(false)),
            quake_req: Arc::new(AtomicU32::new(0)),
            quake_in,
            scrub: Arc::new(AtomicF32::new(0.0)),
            last_angle: None,
            pointer_down: false,
            applied: 0,
            slide: Some(crate::ui_kit::slide_kit::Slide::new(&slide::SPEC)),
            history: Vec::with_capacity(HISTORY + 1),
            ticks: 0,
        }
    }

    pub fn params(&self) -> &Arc<crate::apps::szyk_kit::Params> {
        &self.host.params
    }

    pub fn scope(&self, i: usize) -> f32 {
        self.host.scope.get(i).map_or(0.0, |s| s.get())
    }

    /// Asks for a quake (the audio thread lets the tension go on its next block).
    pub fn quake(&self) {
        self.quake_req.fetch_add(1, Relaxed);
    }

    /// Every setting back to its default, then preset `i`'s own values.
    pub fn load_preset(&mut self, i: usize) {
        let i = i.min(N_PRESETS - 1);
        let p = &self.host.params;
        for k in 0..NP {
            if k != P_PRESET {
                p.reset(k);
            }
        }
        for &(k, v) in PRESETS[i].1 {
            p.set(k, v);
        }
        p.set(P_PRESET, i as f32);
        self.applied = i;
    }

    /// The platter on HOME turns the evolution clock: a whole turn is 30 seconds of movement, either way.
    fn platter_scrub(&mut self, input: &Input) -> Input {
        let home = self.slide.as_ref().map_or(false, |s| s.screen() == 0);
        let r = &input.platter;
        if !home || !r.present {
            self.last_angle = None;
            return input.clone();
        }
        if let Some(a) = self.last_angle {
            let d = (r.angle - a) / std::f64::consts::TAU * 30.0;
            if d.is_finite() && d != 0.0 {
                self.scrub.set(self.scrub.get() + d as f32);
            }
        }
        self.last_angle = Some(r.angle);
        let mut i = input.clone();
        i.platter.present = false;
        i
    }

    fn slide_live(&self) -> crate::ui_kit::slide_kit::Live {
        let sc = |i: usize| self.scope(i);
        let mut lanes: Vec<Vec<f32>> = (0..5).map(|k| self.history.iter().map(|h| h[k]).collect()).collect();
        lanes.push((0..plates::N).map(|k| sc(S_PLATES + k)).collect());
        lanes.push((0..plates::ND).map(|k| sc(S_DESTS + k)).collect());
        lanes.push(vec![sc(S_TENSION), sc(S_QUAKE), sc(S_TIME), sc(S_CUT), sc(S_NOTE), sc(S_STEP), sc(S_GATE), sc(S_LEVEL)]);
        // the pattern as it stands: gate, degree, slide, accent per step
        let p = &self.host.params;
        let scale_len = SCALES[(p.get(P_SCALE) as usize).min(5)].1.len();
        let mut pat = Vec::with_capacity(64);
        for i in 0..seq::STEPS {
            let s = seq::step(p.get(P_PATTERN) as u32, i, p.norm(P_DENSITY), p.norm(P_SLIDES), p.norm(P_ACCENTS), scale_len);
            pat.extend([s.gate as u8 as f32, s.degree as f32, s.slide as u8 as f32, s.accent as u8 as f32]);
        }
        lanes.push(pat);
        let status = if sc(S_QUAKE) > 0.3 { "QUAKE".to_string() } else { String::new() };
        crate::ui_kit::slide_kit::Live { meters: vec![("Peak".into(), sc(S_LEVEL))], lanes, status, running: Some(self.running.load(Relaxed)), ..Default::default() }
    }

    fn slide_with<R>(&mut self, f: impl FnOnce(&mut dyn crate::app::play_kit::PlayHost) -> R) -> R {
        f(&mut crate::ui_kit::slide_kit::ParamsHost(&self.host.params))
    }

    #[cfg(test)]
    pub fn set_slide_dir(&mut self, dir: std::path::PathBuf) {
        if let Some(s) = self.slide.as_mut() {
            s.set_dir(dir);
        }
    }

    #[cfg(test)]
    pub fn slide_mut(&mut self) -> Option<&mut crate::ui_kit::slide_kit::Slide> {
        self.slide.as_mut()
    }
}

impl App for TectonicApp {
    szyk_host_methods!(own_restore);

    fn restore_params(&mut self, saved: &[crate::app::Param]) {
        self.host.params.restore(saved);
        self.applied = (self.host.params.get(P_PRESET) as usize).min(N_PRESETS - 1);
    }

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
        let live = self.slide_live();
        match self.slide.take() {
            Some(s) => {
                let out = self.slide_with(|h| s.paint(&*h, live));
                self.slide = Some(s);
                out
            }
            None => Vec::new(),
        }
    }
    /// The slide's finger, plus one thing of Tectonic's own: a touch on HOME's picture is a quake.
    fn slint_pointer_wide(&mut self, x: f32, y: f32, _view_x: f32) -> bool {
        match self.slide.take() {
            Some(mut s) => {
                let at_home = s.screen() == 0 && (s.scroll - s.target).abs() < 1.0 && s.scroll < 1.0;
                let hero = crate::ui_kit::slide_kit::HERO;
                if at_home && x >= 0.0 && y >= 0.0 && hero.contains(x, y) && !self.pointer_down {
                    self.quake();
                }
                self.pointer_down = x >= 0.0 && y >= 0.0;
                let r = self.slide_with(|h| s.pointer(h, x, y));
                self.slide = Some(s);
                r
            }
            None => false,
        }
    }

    fn running(&self) -> Option<bool> {
        Some(self.running.load(Relaxed))
    }

    fn toggle_running(&mut self) {
        self.running.fetch_xor(true, Relaxed);
    }

    fn tick(&mut self, input: &Input) {
        if input.nav_select && self.slide.is_some() {
            self.toggle_running();
        }
        let input = self.platter_scrub(input);
        if let Some(mut s) = self.slide.take() {
            self.host.tick_slide(&input, [P_CUTOFF, P_PRESSURE], &mut s);
            self.slide = Some(s);
        } else {
            self.host.tick(&input, [P_CUTOFF, P_PRESSURE]);
        }
        let want = (self.host.params.get(P_PRESET) as usize).min(N_PRESETS - 1);
        if want != self.applied {
            self.load_preset(want);
        }
        if self.ticks % HIST_EVERY == 0 {
            let d = |k: usize| self.scope(S_DESTS + k);
            self.history.push([d(plates::D_CUTOFF), d(plates::D_WAVE), d(plates::D_DRIVE), d(plates::D_SUB), self.scope(S_TENSION)]);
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
        SlintExtra::None
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        Some(Box::new(TectonicProcessor {
            audio: self.host.audio(),
            engine: Engine::new(48_000.0),
            clock: Arc::clone(&self.clock),
            running: Arc::clone(&self.running),
            quake_req: Arc::clone(&self.quake_req),
            quake_seen: self.quake_req.load(Relaxed),
            quake_in: Arc::clone(&self.quake_in),
            quake_high: false,
            scrub: Arc::clone(&self.scrub),
            scrub_seen: self.scrub.get(),
            order: [0; ORDER],
            n_order: 0,
            pads_prev: [false; 16],
            rate: 48_000.0,
        }))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        fill(fb, 0, 0, WIDTH as u32, HEIGHT as u32, BG);
        title(fb, NAME, TITLE);
        let p = &self.host.params;
        small(fb, &format!("Cutoff {}   Drift {}   Pressure {}", p.text(P_CUTOFF), p.text(P_DRIFT), p.text(P_PRESSURE)), 20, 56, DIM);
        small(fb, &format!("Tension {:.0}%   Mode {}   Preset {}", self.scope(S_TENSION) * 100.0, p.text(P_MODE), p.text(P_PRESET)), 20, 72, DIM);
        small(fb, "Pads: bass keys in the scale.  Stick click: quake.  START: drone / pattern", 20, 344, DIM);
    }
}

/// Held keys kept in press order: routed notes are 0..127, pads 128..143.
const ORDER: usize = 32;

struct TectonicProcessor {
    audio: Audio,
    engine: Engine,
    clock: Arc<Clock>,
    running: Arc<AtomicBool>,
    quake_req: Arc<AtomicU32>,
    quake_seen: u32,
    quake_in: Arc<AtomicF32>,
    quake_high: bool,
    scrub: Arc<AtomicF32>,
    scrub_seen: f32,
    order: [u16; ORDER],
    n_order: usize,
    pads_prev: [bool; 16],
    rate: f32,
}

impl TectonicProcessor {
    fn press(&mut self, id: u16) {
        self.release(id);
        if self.n_order == ORDER {
            self.order.copy_within(1.., 0);
            self.n_order -= 1;
        }
        self.order[self.n_order] = id;
        self.n_order += 1;
    }
    fn release(&mut self, id: u16) {
        if let Some(i) = self.order[..self.n_order].iter().position(|x| *x == id) {
            self.order.copy_within(i + 1..self.n_order, i);
            self.n_order -= 1;
        }
    }
}

/// The settings as the engine wants them, from the shared params and this block's effective macros.
fn settings(p: &crate::apps::szyk_kit::Params, audio: &Audio, cut: f32, drive: f32) -> Settings {
    let n = |i: usize| p.norm(i);
    let mut moves = [0.0; plates::ND];
    for k in 0..6 {
        moves[k] = n(P_MV_WAVE + k);
    }
    moves[plates::D_WIDTH] = n(P_MV_WIDTH);
    moves[plates::D_VOWEL] = 0.6;
    Settings {
        pressure: audio.effective(P_PRESSURE, 0.0, Some(0)),
        drift: audio.effective(P_DRIFT, 0.0, Some(1)),
        cutoff: cut,
        drive,
        weight: audio.effective(P_WEIGHT, 0.0, Some(4)),
        wave: n(P_WAVE),
        blend: n(P_BLEND),
        detune: p.get(P_DETUNE),
        fm: n(P_FM),
        ratio: RATIOS[(p.get(P_RATIO) as usize).min(4)],
        reso: n(P_RESO),
        env: n(P_ENV),
        decay_ms: p.get(P_DECAY),
        slope24: p.get(P_SLOPE) < 0.5,
        touch: n(P_TOUCH),
        rate: p.get(P_RATE) / 100.0,
        chaos: n(P_CHAOS),
        per_note: p.get(P_RESTART) > 0.5,
        seed: p.get(P_SEED) as u32,
        auto_quake: p.get(P_FAULT) > 0.5,
        moves,
        root: 0.0,
        voices: p.get(P_VOICES) as usize,
        glide_ms: p.get(P_GLIDE),
        attack_ms: p.get(P_ATTACK),
        release_ms: p.get(P_RELEASE),
        mode: p.get(P_MODE) as usize,
        pattern: p.get(P_PATTERN) as u32,
        density: n(P_DENSITY),
        slides: n(P_SLIDES),
        accents: n(P_ACCENTS),
        div: seq::DIVS[(p.get(P_STEP) as usize).min(4)],
        bpm: 120.0,
        mono_hz: p.get(P_MONO),
        width: n(P_WIDTH),
        growl: n(P_GROWL),
        level: n(P_LEVEL),
        press: 0.0,
        running: false,
    }
}

impl AudioProcessor for TectonicProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        if self.rate != sample_rate {
            self.engine.set_rate(sample_rate);
            self.rate = sample_rate;
        }
        // the stick pushes cutoff (x) and drive (y), on top of their settings and modulation inputs
        let c = self.audio.controls((P_CUTOFF, Some(2)), (P_DRIVE, Some(3)));
        let p = Arc::clone(&self.audio.params);
        let root = crate::song_key::pad_root(p.get(P_ROOT) as u8) as f32;
        let transpose = self.audio.transpose();
        let scale = SCALES[(p.get(P_SCALE) as usize).min(5)].1;
        // routed notes and the Trig jack
        let mut edges = [(0u8, 0u8); 16];
        let mut ne = 0;
        self.audio.key_edges(root as u8, |note, vel| {
            if ne < edges.len() {
                edges[ne] = (note, vel);
                ne += 1;
            }
        });
        for &(note, vel) in &edges[..ne] {
            if vel > 0 {
                self.press(note as u16);
            } else {
                self.release(note as u16);
            }
        }
        // the pads: a bass keyboard, bottom-left lowest
        let mut press = 0.0f32;
        for i in 0..16 {
            let down = c.pads[i] > 0.0;
            if down != self.pads_prev[i] {
                if down {
                    self.press(128 + i as u16);
                } else {
                    self.release(128 + i as u16);
                }
            }
            self.pads_prev[i] = down;
            press = press.max(c.pads[i]);
        }
        let mut held = [0.0f32; ORDER];
        for (k, id) in self.order[..self.n_order].iter().enumerate() {
            held[k] = if *id >= 128 { root + engine::degree(scale, crate::pad_order::rank(*id as usize - 128) as i32) } else { *id as f32 } + transpose;
        }
        self.engine.notes(&held[..self.n_order]);
        // quakes: the stick click, the hero, the input's rising edge
        let req = self.quake_req.load(Relaxed);
        let qin = self.quake_in.get();
        let high = qin.is_finite() && qin > 0.5;
        if c.r1 || req != self.quake_seen || (high && !self.quake_high) {
            self.engine.quake_now();
        }
        self.quake_seen = req;
        self.quake_high = high;
        let total = self.scrub.get();
        if total != self.scrub_seen {
            self.engine.scrub((total - self.scrub_seen) as f64);
            self.scrub_seen = total;
        }
        let mut s = settings(&p, &self.audio, (c.joy_x + 1.0) * 0.5, (c.joy_y + 1.0) * 0.5);
        s.root = root + transpose;
        s.bpm = self.clock.bpm();
        s.press = ((press - 0.5) * 2.0).clamp(0.0, 1.0);
        s.running = self.running.load(Relaxed);
        self.engine.render(buffer, channels, &s, scale);
        let sc = &self.audio.scope;
        for k in 0..plates::N {
            sc[S_PLATES + k].set(self.engine.plates[k]);
        }
        for k in 0..plates::ND {
            sc[S_DESTS + k].set(self.engine.dests[k]);
        }
        sc[S_TENSION].set(self.engine.tension);
        sc[S_QUAKE].set(self.engine.quake);
        sc[S_TIME].set(self.engine.t as f32);
        sc[S_CUT].set(self.engine.cutoff_hz);
        sc[S_NOTE].set(self.engine.note().unwrap_or(-1.0));
        sc[S_STEP].set(if s.running && (s.mode == engine::MODE_PULSE || s.mode == engine::MODE_ARP) { self.engine.step as f32 } else { -1.0 });
        sc[S_GATE].set(if self.engine.sounding() { 1.0 } else { 0.0 });
        self.audio.finish(buffer, channels, S_LEVEL);
    }
}

// `ctx` by that exact name: build.rs finds an app by this signature's text.
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(TectonicApp::new(Clock::shared(), ctx.get(), ctx.get(), ctx.get()))
}
