//! Rings: the real Mutable Instruments Rings resonator (vendor/eurorack/
//! rings, MIT, (c) Emilie Gillet), running its own C++ DSP through
//! vendor/bridge/rings_bridge.cc.
//!
//! Rings is a resonator: modal bodies, sympathetic and inharmonic strings,
//! a two-operator FM voice, and the hidden "Disastrous Peace" string
//! synth. Each note strums it -- with its own internal exciter, or with
//! another app's audio when one is picked as the Exciter input, the way
//! patching a drum into the module's IN works. Up to four voices ring at
//! once; each new note goes to the next voice, as on the module.
//!
//! The panel maps one to one: STRUCTURE, BRIGHTNESS, DAMPING, POSITION,
//! the resonator model, polyphony, and FM (the FREQUENCY attenuverter's
//! job). The pads play chromatically from C3; any keyboard or app on the
//! note bus plays it too.

use super::mi_kit::{octaves, semitones, Controls, MiApp, Module, NoteQueue, RateBridge, Spec};
use crate::app::play_kit::{KitConfig, Layer, Routes};
use crate::audio::AudioProcessor;
use crate::audio_bus::{AudioBus, NO_SOURCE};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::util::AtomicF32;
use embedded_graphics::pixelcolor::Rgb565;
use std::ffi::c_void;
use std::os::raw::c_int;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

unsafe extern "C" {
    fn rings_block_size() -> c_int;
    fn rings_create() -> *mut c_void;
    fn rings_destroy(h: *mut c_void);
    #[allow(clippy::too_many_arguments)]
    fn rings_render(
        h: *mut c_void,
        model: c_int,
        fx: c_int,
        polyphony: c_int,
        structure: f32,
        brightness: f32,
        damping: f32,
        position: f32,
        note: f32,
        fm: f32,
        strum: c_int,
        internal_exciter: c_int,
        input: *const f32,
        out: *mut f32,
        aux: *mut f32,
        n: c_int,
    );
}

unsafe extern "C" {
    // Mini-Elements, Lyle Mills' alternate firmware (vendor/bridge/rings_mini_bridge.cc).
    fn mrings_block_size() -> c_int;
    fn mrings_create() -> *mut c_void;
    fn mrings_destroy(h: *mut c_void);
    #[allow(dead_code)] // the golden test seeds the firmware's generator
    fn mrings_seed(seed: u32);
    fn mrings_sample_rate() -> f32;
    #[allow(clippy::too_many_arguments)]
    fn mrings_render(
        h: *mut c_void,
        model: c_int,
        fx: c_int,
        polyphony: c_int,
        structure: f32,
        brightness: f32,
        damping: f32,
        position: f32,
        note: f32,
        fm: f32,
        strum: c_int,
        strum_gate: c_int,
        internal_exciter: c_int,
        mode: c_int,
        waveform_exciter: c_int,
        hold: c_int,
        chord_table: c_int,
        timbre: f32,
        input: *const f32,
        out: *mut f32,
        aux: *mut f32,
        n: c_int,
    );
}

/// The firmwares this module can run: the stock one and Lyle Mills' Mini-Elements (MIT).
pub const FIRMWARES: [&str; 2] = ["Stock", "Mini-Elements"];
/// Mini-Elements' overall modes (the firmware's own menu page 1; its fifth, the easter egg, is the Model row's Dis. Peace).
const MINI_MODES: [&str; 4] = ["Rings", "Rings + Waveform", "Mini-Elements", "Mini-Elem. + Exciter"];
/// The waveform (in Rings + Waveform) or the exciter (in the Mini-Elements modes): the firmware's menu page 2.
const MINI_WAVES: [&str; 3] = ["Square / Bow", "Impulse / Blow", "Saw / Strike"];
/// The chord table of the quantised and easter-egg models (menu page 4): Bryan's own, Jon Butler's, Joe McMullen's.
const MINI_TABLES: [&str; 3] = ["Classic", "Jon", "Joe"];
/// Frames (at the device rate) a firmware switch takes to cross-fade.
const FADE_FRAMES: f32 = 1536.0;

/// Rings' fixed rate (rings/dsp/dsp.h).
const RINGS_RATE: f32 = 48_000.0;

const MODELS: [&str; 7] = ["Modal", "Sympathetic", "String", "FM Voice", "Symp. Quant", "String+Verb", "Dis. Peace"];
const POLY: [&str; 3] = ["1", "2", "4"];
const FX: [&str; 6] = ["Formant", "Chorus", "Reverb", "Formant 2", "Ensemble", "Reverb 2"];

const C_STRUCTURE: usize = 0;
const C_BRIGHTNESS: usize = 1;
const C_DAMPING: usize = 2;
const C_POSITION: usize = 3;
const C_MODEL: usize = 4;
const C_POLY: usize = 5;
const C_OCTAVE: usize = 6;
const C_FM: usize = 7;
const C_FX: usize = 8;
const C_FIRMWARE: usize = 9;
const C_MINI_MODE: usize = 10;
const C_MINI_WAVE: usize = 11;
const C_MINI_HOLD: usize = 12;
const C_MINI_TABLE: usize = 13;
const C_MINI_TIMBRE: usize = 14;

static SPECS: [Spec; 15] = [
    Spec::knob("Structure", 0.3),
    Spec::knob("Brightness", 0.5),
    Spec::knob("Damping", 0.6),
    Spec::knob("Position", 0.4),
    Spec::switch("Model", &MODELS, 0),
    Spec::switch("Polyphony", &POLY, 2),
    Spec { modulated: false, ..Spec::range("Octave", -3.0, 3.0, 0.0, octaves) },
    Spec::range("FM", -12.0, 12.0, 0.0, semitones),
    Spec::switch("Peace FX", &FX, 1),
    // Firmware choice and Mini-Elements' own settings (they do nothing on Stock); saved with the patch.
    Spec::switch("Firmware", &FIRMWARES, 0).fixed(),
    Spec::switch("Mini Mode", &MINI_MODES, 2).fixed(),
    Spec::switch("Mini Exciter", &MINI_WAVES, 2).fixed(),
    Spec::switch("Mini Hold", &["Off", "On"], 0).fixed(),
    Spec::switch("Chord Table", &MINI_TABLES, 0).fixed(),
    Spec::knob("Mini Timbre", 0.5),
];

pub struct Rings {
    controls: Arc<Controls>,
    audio_bus: Arc<AudioBus>,
    /// The Exciter input: an audio-bus index, or NO_SOURCE for the
    /// internal exciter.
    source: Arc<AtomicUsize>,
    bus_out: Arc<Mutex<Vec<f32>>>,
    mix_level: Arc<AtomicF32>,
    ext_mix_level: Arc<AtomicF32>,
    level: Arc<AtomicF32>,
    /// V/Oct, Trig (the strum) and Level.
    jacks: crate::modbus::ModuleJacks,
}

impl Rings {
    fn new(modbus: &ModBus, audio_bus: Arc<AudioBus>, mixer_bus: &MixerBus) -> Rings {
        let (mix_level, ext_mix_level) = mixer_bus.register("Rings", modbus);
        Rings {
            controls: Arc::new(Controls::new(&SPECS, "Rings", modbus)),
            bus_out: audio_bus.register("Rings"),
            audio_bus,
            source: Arc::new(AtomicUsize::new(NO_SOURCE)),
            mix_level,
            ext_mix_level,
            level: Arc::new(AtomicF32::new(0.0)),
            jacks: crate::modbus::ModuleJacks::register(modbus, "Rings", crate::modbus::jack::ALL),
        }
    }
}

impl Module for Rings {
    fn graph_kind(&self) -> u8 {
        13
    }
    /// The board's three rings: each one is a third of the resonator's own
    /// spectrum (low, mid, high), so a bright strike lights the outer ring
    /// and a damped body only the inner one. The exciter position sits on
    /// the horizontal, the ringing voices as dots below.
    fn model(&self, view: &super::mi_kit::View) -> Option<super::mi_kit::Model> {
        let spectrum = view.scope.spectrum(30, 48_000.0);
        let band = |a: usize, b: usize| spectrum[a..b].iter().fold(0.0f32, |m, v| m.max(*v));
        let bands = [band(0, 10), band(10, 20), band(20, 30)];
        let c = &self.controls;
        let poly = c.choice(C_POLY) as f32;
        let hz = view.hz().unwrap_or(0.0);
        Some(super::mi_kit::Model {
            kind: 13,
            curve: bands.iter().map(|b| [0.0, *b]).collect(),
            hi: [c.get(C_POSITION), poly],
            left: match view.note() { Some(n) => format!("{} \u{B7} {hz:.1} HZ", crate::util::note_name(n as i32 + self.octave() * 12)), None => "RESONATOR".into() },
            right: format!("{} VOICES \u{B7} STRUCTURE {:.2}", poly as i32, c.get(C_STRUCTURE)),
            extras: Vec::new(),
            trace: None,
        })
    }
    fn selector(&self) -> (Vec<u32>, i32) {
        super::engine_leds::rings_leds(self.controls.choice(C_MODEL))
    }
    const NAME: &'static str = "Rings";
    // Brass and ivory, after the module's faceplate.
    const PALETTE: [Rgb565; 4] = [Rgb565::new(4, 6, 3), Rgb565::new(30, 56, 22), Rgb565::new(28, 44, 6), Rgb565::new(17, 30, 12)];

    fn controls(&self) -> &Controls {
        &self.controls
    }

    fn kit_config(&self) -> KitConfig {
        KitConfig {
            app_id: "rings",
            layers: vec![Layer::Native(0, "KEYS"), Layer::Controls, Layer::Moments],
            hero: vec![[C_STRUCTURE, C_BRIGHTNESS], [C_DAMPING, C_POSITION], [C_MODEL, C_POLY], [C_OCTAVE, C_FM]],
            browse: Some(C_MODEL),
            // Stick: brightness and position, the two you play most;
            // hands: damping and structure.
            routes: Routes { stick_x: Some(C_BRIGHTNESS), stick_y: Some(C_POSITION), hand_l: Some(C_DAMPING), hand_r: Some(C_STRUCTURE) },
            throws: Vec::new(),
            midi_to_pads: false,
            own_expression: false,
        }
    }

    fn octave(&self) -> i32 {
        self.controls.raw(C_OCTAVE).round() as i32
    }

    fn extra_rows(&self) -> Vec<(String, String)> {
        vec![("Exciter".into(), match self.source.load(Ordering::Relaxed) {
            NO_SOURCE => "internal".into(),
            i => self.audio_bus.source_name(i),
        })]
    }

    /// The external input (a cable, or the Test Tone from the Patch map) is the same pick as the menu row.
    fn set_audio_input(&mut self, port: usize, source: Option<usize>) -> bool {
        if port != 0 { return false; }
        self.source.store(source.unwrap_or(NO_SOURCE), Ordering::Relaxed);
        true
    }
    fn audio_input_source(&self, port: usize) -> Option<Option<usize>> {
        (port == 0).then(|| crate::audio_bus::source_opt(self.source.load(Ordering::Relaxed)))
    }

    fn edit_extra(&mut self, _i: usize, delta: i32) {
        let cur = self.source.load(Ordering::Relaxed);
        self.source.store(self.audio_bus.cycle(cur, delta.signum()), Ordering::Relaxed);
    }

    fn reset_extra(&mut self, _i: usize) {
        self.source.store(NO_SOURCE, Ordering::Relaxed);
    }

    fn processor(&mut self, notes: Arc<NoteQueue>) -> Box<dyn AudioProcessor> {
        let block = unsafe { rings_block_size() } as usize;
        Box::new(RingsProcessor {
            handle: unsafe { rings_create() },
            handle_m: unsafe { mrings_create() },
            bridge_m: RateBridge::new(unsafe { mrings_sample_rate() }, unsafe { mrings_block_size() } as usize),
            stereo_m: Vec::with_capacity(8192),
            work_a: Vec::with_capacity(16),
            work_b: Vec::with_capacity(16),
            held: 0,
            active: 0,
            from: 0,
            fade: 1.0,
            controls: Arc::clone(&self.controls),
            notes,
            audio_bus: Arc::clone(&self.audio_bus),
            source: Arc::clone(&self.source),
            bus_out: Arc::clone(&self.bus_out),
            mix_level: Arc::clone(&self.mix_level),
            ext_mix_level: Arc::clone(&self.ext_mix_level),
            level: Arc::clone(&self.level),
            bridge: RateBridge::new(RINGS_RATE, block),
            jacks: self.jacks.clone(),
            note: 48.0,
            pending: Vec::with_capacity(16),
            input: Vec::new(),
            stereo: Vec::new(),
        })
    }

    fn meters(&self) -> Vec<(String, f32)> {
        let c = &self.controls;
        vec![
            ("structure".into(), c.get(C_STRUCTURE)),
            ("brightness".into(), c.get(C_BRIGHTNESS)),
            ("damping".into(), c.get(C_DAMPING)),
            ("position".into(), c.get(C_POSITION)),
            ("output".into(), self.level.get().sqrt().min(1.0)),
        ]
    }

    fn title(&self) -> String {
        MODELS[self.controls.choice(C_MODEL).min(MODELS.len() - 1)].to_string()
    }

    fn hint(&self) -> &'static str {
        "PADS STRUM \u{B7} \u{25C0}\u{25B6} DIAL \u{B7} \u{2191}\u{2193} MODEL \u{B7} R1 MENU"
    }

    fn slide(&self) -> Option<&'static crate::ui_kit::slide_kit::SlideSpec> {
        Some(&super::rings_slide::SPEC)
    }
}

/// A fresh app for the slide's tests.
#[cfg(test)]
pub fn slide_test_app() -> RingsApp {
    let modbus = ModBus::new();
    MiApp::new(Rings::new(&modbus, Arc::new(AudioBus::new()), &MixerBus::new()), Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(1.0)))
}

/// The name of control `i` (the slide's tests check their indices against it).
#[cfg(test)]
pub fn control_name(i: usize) -> &'static str {
    SPECS[i].name
}

struct RingsProcessor {
    handle: *mut c_void,
    /// Mini-Elements, built with the processor so a switch never starts an engine on the audio thread (it runs at its own
    /// 32 kHz, hence its own rate bridge and output buffer).
    handle_m: *mut c_void,
    bridge_m: RateBridge,
    stereo_m: Vec<[f32; 2]>,
    /// Per-engine copies of the notes waiting for a block (each engine strums them at its own pace).
    work_a: Vec<u8>,
    work_b: Vec<u8>,
    /// Keys held (the strum gate of the Mini-Elements modes).
    held: i32,
    /// 0 stock, 1 Mini-Elements: the engine heard now; `from` is the one fading out and `fade` runs 0 to 1.
    active: usize,
    from: usize,
    fade: f32,
    controls: Arc<Controls>,
    notes: Arc<NoteQueue>,
    audio_bus: Arc<AudioBus>,
    source: Arc<AtomicUsize>,
    bus_out: Arc<Mutex<Vec<f32>>>,
    mix_level: Arc<AtomicF32>,
    ext_mix_level: Arc<AtomicF32>,
    level: Arc<AtomicF32>,
    bridge: RateBridge,
    jacks: crate::modbus::ModuleJacks,
    note: f32,
    /// Note-ons waiting for a block of their own: Rings takes one strum
    /// per block, so a chord is strummed over a few half-milliseconds.
    pending: Vec<u8>,
    input: Vec<f32>,
    stereo: Vec<[f32; 2]>,
}

// The handle is only ever touched from the audio thread.
unsafe impl Send for RingsProcessor {}

impl Drop for RingsProcessor {
    fn drop(&mut self) {
        unsafe { rings_destroy(self.handle) };
        unsafe { mrings_destroy(self.handle_m) };
    }
}

impl AudioProcessor for RingsProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        let frames = buffer.len() / channels;
        while let Some(e) = self.notes.pop() {
            if e.velocity > 0 && self.pending.len() < 16 {
                self.pending.push(e.note);
            }
            self.held = if e.velocity > 0 { self.held + 1 } else { (self.held - 1).max(0) };
        }
        // A rising Trig is a strum, like a note-on.
        if self.jacks.poll_trig() && self.pending.len() < 16 {
            self.pending.push(self.note as u8);
        }
        let semis = self.jacks.semitones();
        self.input.clear();
        self.input.resize(frames, 0.0);
        let source = self.source.load(Ordering::Relaxed);
        let external = source != NO_SOURCE;
        if external {
            if let Some(src) = self.audio_bus.get(source) {
                if let Ok(src) = src.try_lock() {
                    for (d, s) in self.input.iter_mut().zip(src.iter()) {
                        *d = *s;
                    }
                }
            }
        }
        self.stereo.clear();
        self.stereo.resize(frames, [0.0; 2]);

        let c = &self.controls;
        let firmware = c.choice(C_FIRMWARE).min(FIRMWARES.len() - 1);
        if firmware != self.active {
            self.from = self.active;
            self.active = firmware;
            self.fade = 0.0;
        }
        let fading = self.fade < 1.0 && self.from != self.active;
        let run = [self.active == 0 || (fading && self.from == 0), self.active == 1 || (fading && self.from == 1)];
        let model = c.choice(C_MODEL) as c_int;
        let fx = c.choice(C_FX) as c_int;
        let poly = [1, 2, 4][c.choice(C_POLY).min(2)];
        let (structure, brightness, damping, position, fm) = (c.get(C_STRUCTURE), c.get(C_BRIGHTNESS), c.get(C_DAMPING), c.get(C_POSITION), c.get(C_FM));
        let (mode, wave, hold, table, timbre) = (c.choice(C_MINI_MODE).min(3) as c_int, c.choice(C_MINI_WAVE).min(2) as c_int, c.choice(C_MINI_HOLD).min(1) as c_int, c.choice(C_MINI_TABLE).min(2) as c_int, c.get(C_MINI_TIMBRE));
        let gate = (self.held > 0 || self.jacks.gate()) as c_int;
        // Each engine strums its own copy of the waiting notes; the master list keeps what the engine heard now has left.
        self.work_a.clear();
        self.work_a.extend_from_slice(&self.pending);
        self.work_b.clear();
        self.work_b.extend_from_slice(&self.pending);
        let (mut note_a, mut note_b) = (self.note, self.note);

        if run[0] {
            let handle = self.handle;
            let block = unsafe { rings_block_size() as usize }.min(64);
            let pending = &mut self.work_a;
            let note = &mut note_a;
            self.bridge.process(&self.input, &mut self.stereo, sample_rate, |inp, o| {
                let mut strum = 0;
                if !pending.is_empty() {
                    *note = pending.remove(0) as f32;
                    strum = 1;
                }
                let mut l = [0.0f32; 64];
                let mut r = [0.0f32; 64];
                unsafe {
                    rings_render(handle, model, fx, poly, structure, brightness, damping, position, *note + semis, fm, strum, (!external) as c_int, inp.as_ptr(), l.as_mut_ptr(), r.as_mut_ptr(), block as c_int);
                }
                for k in 0..block {
                    o[k] = [l[k], r[k]];
                }
            });
        }
        if run[1] {
            self.stereo_m.clear();
            self.stereo_m.resize(frames, [0.0; 2]);
            let handle = self.handle_m;
            let block = unsafe { mrings_block_size() as usize }.min(64);
            let pending = &mut self.work_b;
            let note = &mut note_b;
            self.bridge_m.process(&self.input, &mut self.stereo_m, sample_rate, |inp, o| {
                let mut strum = 0;
                if !pending.is_empty() {
                    *note = pending.remove(0) as f32;
                    strum = 1;
                }
                let mut l = [0.0f32; 64];
                let mut r = [0.0f32; 64];
                unsafe {
                    mrings_render(handle, model, fx, poly, structure, brightness, damping, position, *note + semis, fm, strum, gate, (!external) as c_int, mode, wave, hold, table, timbre, inp.as_ptr(), l.as_mut_ptr(), r.as_mut_ptr(), block as c_int);
                }
                for k in 0..block {
                    o[k] = [l[k], r[k]];
                }
            });
        }
        // The engine heard now decides what is left to strum; an engine that did not run strums nothing (a note struck
        // while it was silent is not carried over to it).
        let (left, note_now) = if self.active == 1 { (&self.work_b, note_b) } else { (&self.work_a, note_a) };
        self.pending.clear();
        self.pending.extend_from_slice(left);
        self.note = note_now;
        if fading {
            // Equal-power cross-fade between the two engines' blocks.
            let (g_old_from, g_new_to) = (self.from, self.active);
            for k in 0..frames {
                let f = (self.fade + k as f32 / FADE_FRAMES).min(1.0);
                let (gn, go) = ((f * std::f32::consts::FRAC_PI_2).sin(), (f * std::f32::consts::FRAC_PI_2).cos());
                let pick = |e: usize, i: usize| if e == 0 { self.stereo[i] } else { self.stereo_m[i] };
                let (a, b) = (pick(g_old_from, k), pick(g_new_to, k));
                self.stereo[k] = [a[0] * go + b[0] * gn, a[1] * go + b[1] * gn];
            }
            self.fade = (self.fade + frames as f32 / FADE_FRAMES).min(1.0);
        } else if self.active == 1 {
            // Mini-Elements alone: its buffer is the output.
            for k in 0..frames {
                self.stereo[k] = self.stereo_m[k];
            }
        }

        self.jacks.apply_level_stereo(&mut self.stereo);
        let mix = (self.mix_level.get() + self.ext_mix_level.get()).clamp(0.0, 2.0);
        let mut energy = 0.0;
        if let Ok(mut bus) = self.bus_out.try_lock() {
            bus.clear();
            bus.extend(self.stereo.iter().map(|f| (f[0] + f[1]) * 0.5));
        }
        for (frame, s) in buffer.chunks_mut(channels).zip(self.stereo.iter()) {
            energy += s[0] * s[0];
            match frame {
                [a, b, ..] => {
                    *a = s[0] * mix;
                    *b = s[1] * mix;
                }
                [a] => *a = (s[0] + s[1]) * 0.5 * mix,
                [] => {}
            }
        }
        self.level.set(energy / frames.max(1) as f32);
    }
}

#[allow(dead_code)] // tests name it
pub type RingsApp = MiApp<Rings>;

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn crate::app::App> {
    let modbus: Arc<ModBus> = ctx.get();
    let mixer: Arc<MixerBus> = ctx.get();
    Box::new(MiApp::new(Rings::new(&modbus, ctx.get(), &mixer), ctx.named("sensitivity"), ctx.named("nav_speed")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{App, Input};

    fn app() -> RingsApp {
        let modbus = ModBus::new();
        MiApp::new(Rings::new(&modbus, Arc::new(AudioBus::new()), &MixerBus::new()), Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(1.0)))
    }

    fn render(p: &mut Box<dyn AudioProcessor>, blocks: usize) -> (f32, f32) {
        let mut buf = vec![0.0f32; 512 * 2];
        let (mut energy, mut peak) = (0.0, 0.0f32);
        for _ in 0..blocks {
            p.process(&mut buf, 2, 48_000.0);
            for v in &buf {
                assert!(v.is_finite());
                energy += v * v;
                peak = peak.max(v.abs());
            }
        }
        (energy, peak)
    }

    #[test]
    fn a_pad_strums_every_model_and_it_rings_out() {
        for model in 0..MODELS.len() {
            let mut a = app();
            a.m.controls.set(C_MODEL, model as f32);
            let mut p = a.audio_processor().unwrap();
            let (silence, _) = render(&mut p, 5);
            assert!(silence < 1e-6, "{}: quiet before a note ({silence})", MODELS[model]);
            a.tick(&Input { grid: std::array::from_fn(|i| i == 12), ..Default::default() });
            let (energy, peak) = render(&mut p, 40);
            assert!(energy > 0.05, "{}: a pad strums it ({energy})", MODELS[model]);
            assert!(peak < 4.0, "{}: bounded ({peak})", MODELS[model]);
        }
    }

    #[test]
    fn notes_from_a_keyboard_play_at_their_pitch() {
        let mut a = app();
        let mut p = a.audio_processor().unwrap();
        let mut input = Input::default();
        input.midi_keys.0[69] = 100;
        a.tick(&input);
        render(&mut p, 2);
        let tap = p.as_ref() as *const dyn AudioProcessor as *const crate::apps::mi_kit::ScopeTap; // the scope wraps the processor
        let rp = unsafe { (*tap).inner.as_ref() as *const dyn AudioProcessor as *const RingsProcessor };
        assert_eq!(unsafe { (*rp).note }, 69.0);
    }

    // ---- Mini-Elements ---------------------------------------------------------------------------------

    fn strum_and_render(a: &mut RingsApp, blocks: usize) -> Vec<f32> {
        let mut p = a.audio_processor().unwrap();
        let mut buf = vec![0.0f32; 512 * 2];
        for _ in 0..5 { p.process(&mut buf, 2, 48_000.0); }
        a.tick(&Input { grid: std::array::from_fn(|i| i == 12), ..Default::default() });
        let mut all = Vec::new();
        for _ in 0..blocks {
            p.process(&mut buf, 2, 48_000.0);
            assert!(buf.iter().all(|v| v.is_finite()));
            all.extend(buf.chunks(2).map(|f| f[0] + f[1]));
        }
        all
    }

    #[test]
    fn mini_elements_strums_its_own_exciter_in_every_mode_and_differs_from_stock() {
        let stock = {
            let mut a = app();
            strum_and_render(&mut a, 40)
        };
        let rms = |x: &[f32]| (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt();
        for mode in 0..MINI_MODES.len() {
            for wave in 0..MINI_WAVES.len() {
                let mut a = app();
                a.m.controls.set(C_FIRMWARE, 1.0);
                a.m.controls.set(C_MINI_MODE, mode as f32);
                a.m.controls.set(C_MINI_WAVE, wave as f32);
                let out = strum_and_render(&mut a, 40);
                assert!(rms(&out) > 0.003, "{} / {}: a strum sounds ({})", MINI_MODES[mode], MINI_WAVES[wave], rms(&out));
                assert!(out.iter().all(|v| v.abs() < 4.0), "{} / {}: bounded", MINI_MODES[mode], MINI_WAVES[wave]);
                if mode == 2 {
                    let diff = stock.iter().zip(&out).map(|(x, y)| (x - y) * (x - y)).sum::<f32>() / stock.len() as f32;
                    assert!(diff > 1e-6, "Mini-Elements ({}) is not the stock sound", MINI_WAVES[wave]);
                }
            }
        }
    }

    #[test]
    fn mini_elements_timbre_changes_the_exciter() {
        let play = |timbre: f32| {
            let mut a = app();
            a.m.controls.set(C_FIRMWARE, 1.0);
            a.m.controls.set(C_MINI_MODE, 2.0);
            a.m.controls.set(C_MINI_TIMBRE, timbre);
            strum_and_render(&mut a, 30)
        };
        let (lo, hi) = (play(0.05), play(0.95));
        let diff = lo.iter().zip(&hi).map(|(x, y)| (x - y) * (x - y)).sum::<f32>() / lo.len() as f32;
        assert!(diff > 1e-7, "Timbre moves the sound ({diff})");
    }

    #[test]
    fn switching_firmware_crossfades_and_never_jumps() {
        let mut a = app();
        let mut p = a.audio_processor().unwrap();
        let mut buf = vec![0.0f32; 512 * 2];
        for _ in 0..5 { p.process(&mut buf, 2, 48_000.0); }
        a.tick(&Input { grid: std::array::from_fn(|i| i == 12), ..Default::default() });
        let mut all: Vec<f32> = Vec::new();
        for b in 0..30 {
            if b == 8 { a.m.controls.set(C_FIRMWARE, 1.0); }
            if b == 20 { a.m.controls.set(C_FIRMWARE, 0.0); }
            p.process(&mut buf, 2, 48_000.0);
            all.extend(buf.chunks(2).map(|f| f[0] + f[1]));
        }
        assert!(all.iter().all(|v| v.is_finite()));
        // A cross-fade moves the sound over ~1500 frames: no sample-to-sample step bigger than the signal itself allows.
        let peak = all.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let worst = all.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
        assert!(worst < peak * 0.8 + 0.05, "no click at the switch (step {worst}, peak {peak})");
    }

    #[test]
    fn the_firmware_rows_are_choices_and_are_saved_with_the_patch() {
        let mut a = app();
        let rows = a.slint_rows();
        assert!(rows.iter().any(|(l, v, g)| !g && l == "Firmware" && v == "Stock"));
        let idx = a.instrument_settings().iter().position(|s| s.label == "Firmware").expect("a Firmware setting for the launcher and node view");
        a.adjust_setting(idx, 1);
        assert_eq!(a.instrument_settings()[idx].value, "Mini-Elements");
        let mi = a.instrument_settings().iter().position(|s| s.label == "Mini Mode").unwrap();
        a.adjust_setting(mi, 1);
        let saved = a.instance_params();
        let mut copy = app();
        copy.restore_params(&saved);
        let value = |app: &RingsApp, label: &str| app.instrument_settings().iter().find(|s| s.label == label).map(|s| s.value.clone());
        assert_eq!(value(&copy, "Firmware").as_deref(), Some("Mini-Elements"));
        assert_eq!(value(&copy, "Mini Mode"), value(&a, "Mini Mode"));
    }

    /// The golden test: `model fx poly structure brightness damping position note fm mode wave hold table timbre period width
    /// blocks | min max hash` lines from tools/golden/rings_mini_ref.cc, an independent program that drives mrings::Part and
    /// StringSynthPart as the firmware's rings.cc does. The bridge, given the same patch and gate, must agree on every sample
    /// of both outputs.
    #[test]
    fn mini_elements_matches_the_cpp_reference_sample_for_sample() {
        let text = include_str!("../../tests/golden/rings_mini.out");
        let mut n = 0;
        for l in text.lines().filter(|l| !l.trim().is_empty()) {
            let (a, b) = l.split_once('|').unwrap();
            let a: Vec<i64> = a.split_whitespace().map(|x| x.parse().unwrap()).collect();
            let mut b = b.split_whitespace();
            let (mn_w, mx_w) = (b.next().unwrap().parse::<i32>().unwrap(), b.next().unwrap().parse::<i32>().unwrap());
            let hash_w = u64::from_str_radix(b.next().unwrap(), 16).unwrap();
            let [model, fx, poly, st, br, da, po, note, fm, mode, wave, hold, table, timbre, period, width, blocks] = a[..] else { panic!("case {a:?}") };
            unsafe { mrings_seed(1) };
            let h = unsafe { mrings_create() };
            let block = unsafe { mrings_block_size() } as usize;
            let (mut hash, mut mn, mut mx) = (1469598103934665603u64, 32767i32, -32768i32);
            let zeros = vec![0.0f32; block];
            for blk in 0..blocks {
                let t = blk * block as i64;
                let (strum, gate) = ((t % period == 0) as c_int, (t % period < width) as c_int);
                let (mut out, mut aux) = (vec![0.0f32; block], vec![0.0f32; block]);
                unsafe {
                    mrings_render(h, model as c_int, fx as c_int, poly as c_int, st as f32 / 1000.0, br as f32 / 1000.0, da as f32 / 1000.0, po as f32 / 1000.0, note as f32 / 100.0, fm as f32 / 1000.0, strum, gate, 1, mode as c_int, wave as c_int, hold as c_int, table as c_int, timbre as f32 / 1000.0, zeros.as_ptr(), out.as_mut_ptr(), aux.as_mut_ptr(), block as c_int)
                };
                for k in 0..block {
                    for v in [out[k], aux[k]] {
                        let s = (v * 32768.0).round_ties_even().clamp(-32768.0, 32767.0) as i16;
                        hash ^= s as u16 as u64;
                        hash = hash.wrapping_mul(1099511628211);
                        mn = mn.min(s as i32);
                        mx = mx.max(s as i32);
                    }
                }
            }
            unsafe { mrings_destroy(h) };
            assert_eq!((mn, mx, hash), (mn_w, mx_w, hash_w), "case {a:?}");
            n += 1;
        }
        assert_eq!(n, 13);
    }

    #[test]
    fn its_knobs_are_mod_inputs() {
        let modbus = ModBus::new();
        let _r = Rings::new(&modbus, Arc::new(AudioBus::new()), &MixerBus::new());
        for name in ["Rings: Structure", "Rings: Brightness", "Rings: Damping", "Rings: Position", "Rings: FM", "Rings: Mini Timbre", "Mixer: Rings Level"] {
            assert!(modbus.index_of(name).is_some(), "{name}");
        }
    }
}

#[cfg(test)]
mod jack_tests {
    use super::*;
    use crate::app::{App, Input};
    use crate::modbus::jack_test_util::{fundamental, render, rms};

    fn rig() -> (RingsApp, Arc<ModBus>) {
        let modbus = Arc::new(ModBus::new());
        let a = MiApp::new(Rings::new(&modbus, Arc::new(AudioBus::new()), &MixerBus::new()), Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(1.0)));
        (a, modbus)
    }

    #[test]
    fn trig_strums_it_level_shuts_it_and_v_oct_retunes_the_strum() {
        let (mut a, bus) = rig();
        let mut p = a.audio_processor().unwrap();
        assert!(rms(&render(&mut p, 5)) < 1e-4);
        bus.cv_write("Rings: Trig", 1.0);
        let strummed = rms(&render(&mut p, 30));
        assert!(strummed > 0.003, "a rising Trig strums it ({strummed})");

        let (mut a, bus) = rig();
        let mut p = a.audio_processor().unwrap();
        bus.cv_write("Rings: Level", 0.0);
        bus.cv_write("Rings: Trig", 1.0);
        a.tick(&Input::default());
        let shut = rms(&render(&mut p, 30)[6000..]);
        assert!(shut < strummed * 0.02, "Level 0 closes it ({shut} vs {strummed})");

        let pitch_with = |volts: f32| {
            let (mut a, bus) = rig();
            a.m.controls.set(C_POLY, 0.0);
            let mut p = a.audio_processor().unwrap();
            bus.cv_write("Rings: V/Oct", volts);
            a.tick(&Input { grid: std::array::from_fn(|i| i == 12), ..Default::default() });
            render(&mut p, 6);
            fundamental(&render(&mut p, 40))
        };
        let (base, up) = (pitch_with(0.0), pitch_with(0.2));
        assert!((up / base - 2.0).abs() < 0.15, "+1 V is an octave: {base} -> {up}");
    }
}

#[cfg(test)]
#[path = "rings_preset_tests.rs"]
mod preset_tests;
