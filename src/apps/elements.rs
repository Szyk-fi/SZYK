//! Elements: the real Mutable Instruments Elements modal voice
//! (vendor/eurorack/elements, MIT, (c) Emilie Gillet), running its own C++
//! DSP through vendor/bridge/elements_bridge.cc.
//!
//! Elements is a whole physical-modelling voice: three exciters -- a bow,
//! a breath (blow) and a mallet (strike) -- feeding a resonator (modal
//! body, string, or a set of sympathetic strings) and a reverb. The
//! panel is the module's: the exciter levels and timbres, the envelope
//! CONTOUR, GEOMETRY, BRIGHTNESS, DAMPING, POSITION and SPACE (whose top
//! end freezes the reverb). The fourth model is the module's hidden
//! "Ominous" drone voice.
//!
//! The pads play it chromatically from C3; the gate stays open while any
//! note is held (bowed and blown sounds sustain), the newest held note
//! sounds, and a new note re-strikes. Another app's audio can excite the
//! resonator through the Input row, as with the module's STRIKE input.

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
    fn elements_block_size() -> c_int;
    fn elements_create(seed: u32) -> *mut c_void;
    fn elements_destroy(h: *mut c_void);
    #[allow(clippy::too_many_arguments)]
    fn elements_render(
        h: *mut c_void,
        panel: *const f32,
        model: c_int,
        gate: c_int,
        note: f32,
        modulation: f32,
        strength: f32,
        blow_in: *const f32,
        strike_in: *const f32,
        main_out: *mut f32,
        aux_out: *mut f32,
        n: c_int,
    );
}

/// Elements' fixed rate (elements/dsp/dsp.h).
const ELEMENTS_RATE: f32 = 32_000.0;
/// The panel controls the bridge takes, in elements::Patch order.
const PANEL: usize = 14;

const MODELS: [&str; 4] = ["Modal", "String", "Strings", "Ominous"];

const C_CONTOUR: usize = 0;
const C_BOW: usize = 1;
const C_BLOW: usize = 3;
const C_STRIKE: usize = 6;
const C_MALLET: usize = 7;
const C_GEOMETRY: usize = 9;
const C_BRIGHTNESS: usize = 10;
const C_DAMPING: usize = 11;
const C_POSITION: usize = 12;
const C_SPACE: usize = 13;
const C_MODEL: usize = 14;
const C_OCTAVE: usize = 15;
const C_FM: usize = 16;

fn space(v: f32) -> String {
    // Part::Process freezes the reverb from 1.75 up (elements/dsp/part.cc).
    if v >= 1.75 { "freeze".into() } else { format!("{:.0}%", v / 2.0 * 100.0) }
}

/// Defaults are Part::Init's (elements/dsp/part.cc), so it opens as the
/// module does: a struck modal body.
static SPECS: [Spec; 17] = [
    Spec::knob("Contour", 1.0),
    Spec::knob("Bow", 0.0),
    Spec::knob("Bow Timbre", 0.5),
    Spec::knob("Blow", 0.0),
    Spec::knob("Flow", 0.5),
    Spec::knob("Blow Timbre", 0.5),
    Spec::knob("Strike", 0.8),
    Spec::knob("Mallet", 0.5),
    Spec::knob("Strike Timbre", 0.5),
    Spec::knob("Geometry", 0.2),
    Spec::knob("Brightness", 0.5),
    Spec::knob("Damping", 0.25),
    Spec::knob("Position", 0.3),
    Spec::range("Space", 0.0, 2.0, 0.5, space),
    Spec::switch("Model", &MODELS, 0),
    Spec { modulated: false, ..Spec::range("Octave", -3.0, 3.0, 0.0, octaves) },
    Spec::range("FM", -12.0, 12.0, 0.0, semitones),
];

pub struct Elements {
    controls: Arc<Controls>,
    audio_bus: Arc<AudioBus>,
    source: Arc<AtomicUsize>,
    bus_out: Arc<Mutex<Vec<f32>>>,
    mix_level: Arc<AtomicF32>,
    ext_mix_level: Arc<AtomicF32>,
    level: Arc<AtomicF32>,
    /// V/Oct, Trig (the gate: strikes, and holds the bow/blow open) and Level.
    jacks: crate::modbus::ModuleJacks,
}

impl Elements {
    fn new(modbus: &ModBus, audio_bus: Arc<AudioBus>, mixer_bus: &MixerBus) -> Elements {
        let (mix_level, ext_mix_level) = mixer_bus.register("Elements", modbus);
        Elements {
            controls: Arc::new(Controls::new(&SPECS, "Elements", modbus)),
            bus_out: audio_bus.register("Elements"),
            audio_bus,
            source: Arc::new(AtomicUsize::new(NO_SOURCE)),
            mix_level,
            ext_mix_level,
            level: Arc::new(AtomicF32::new(0.0)),
            jacks: crate::modbus::ModuleJacks::register(modbus, "Elements", crate::modbus::jack::ALL),
        }
    }
}

impl Module for Elements {
    fn graph_kind(&self) -> u8 {
        14
    }
    /// The board's picture: the first three modes of the string as standing
    /// waves, each as strong as that harmonic is in the output right now,
    /// their sum bold, and the pick at POSITION.
    fn model(&self, view: &super::mi_kit::View) -> Option<super::mi_kit::Model> {
        let c = &self.controls;
        let octave = self.octave();
        let note = view.note().map(|n| n as i32 + octave * 12).unwrap_or(40);
        let hz = 440.0 * 2f32.powf((note as f32 - 69.0) / 12.0);
        let raw: Vec<f32> = (1..=3).map(|k| view.scope.magnitude_at(hz * k as f32, 48_000.0)).collect();
        let top = raw.iter().fold(0.0f32, |m, v| m.max(*v));
        let modes: Vec<[f32; 2]> = raw.iter().enumerate().map(|(k, a)| [k as f32 + 1.0, if top > 1e-4 { (a / top).sqrt() } else { 0.0 }]).collect();
        Some(super::mi_kit::Model {
            kind: 14,
            curve: modes,
            hi: [c.get(C_POSITION), -1.0],
            left: format!("{} \u{B7} {hz:.1} HZ", crate::util::note_name(note)),
            right: "MODES 1 \u{B7} 2 \u{B7} 3".into(),
            extras: Vec::new(),
            trace: None,
        })
    }
    const NAME: &'static str = "Elements";
    // Deep blue and pale gold.
    const PALETTE: [Rgb565; 4] = [Rgb565::new(2, 4, 8), Rgb565::new(28, 56, 26), Rgb565::new(30, 46, 8), Rgb565::new(12, 24, 18)];

    fn controls(&self) -> &Controls {
        &self.controls
    }

    fn kit_config(&self) -> KitConfig {
        KitConfig {
            app_id: "elements",
            layers: vec![Layer::Native(0, "KEYS"), Layer::Controls, Layer::Moments],
            hero: vec![[C_GEOMETRY, C_BRIGHTNESS], [C_DAMPING, C_POSITION], [C_STRIKE, C_BOW], [C_BLOW, C_SPACE], [C_MALLET, C_CONTOUR]],
            browse: Some(C_MODEL),
            // Stick: brightness and position; hands: bow and breath, so
            // a hand in the beam bows or blows the held note.
            routes: Routes { stick_x: Some(C_BRIGHTNESS), stick_y: Some(C_POSITION), hand_l: Some(C_BOW), hand_r: Some(C_BLOW) },
            throws: Vec::new(),
            midi_to_pads: false,
            own_expression: false,
        }
    }

    fn octave(&self) -> i32 {
        self.controls.raw(C_OCTAVE).round() as i32
    }

    fn extra_rows(&self) -> Vec<(String, String)> {
        vec![("Input".into(), match self.source.load(Ordering::Relaxed) {
            NO_SOURCE => "none".into(),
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
        let seed = if cfg!(test) { 0x5eed_1235 } else { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(1) }; // a fixed seed in tests: two runs must be comparable
        Box::new(ElementsProcessor {
            handle: unsafe { elements_create(seed) },
            controls: Arc::clone(&self.controls),
            notes,
            audio_bus: Arc::clone(&self.audio_bus),
            source: Arc::clone(&self.source),
            bus_out: Arc::clone(&self.bus_out),
            mix_level: Arc::clone(&self.mix_level),
            ext_mix_level: Arc::clone(&self.ext_mix_level),
            level: Arc::clone(&self.level),
            bridge: RateBridge::new(ELEMENTS_RATE, unsafe { elements_block_size() } as usize),
            jacks: self.jacks.clone(),
            held: Vec::with_capacity(16),
            note: 48.0,
            strength: 0.8,
            retrigger: false,
            input: Vec::new(),
            stereo: Vec::new(),
        })
    }

    fn meters(&self) -> Vec<(String, f32)> {
        let c = &self.controls;
        vec![
            ("bow".into(), c.get(C_BOW)),
            ("blow".into(), c.get(C_BLOW)),
            ("strike".into(), c.get(C_STRIKE)),
            ("geometry".into(), c.get(C_GEOMETRY)),
            ("damping".into(), c.get(C_DAMPING)),
            ("output".into(), self.level.get().sqrt().min(1.0)),
        ]
    }

    fn title(&self) -> String {
        MODELS[self.controls.choice(C_MODEL).min(MODELS.len() - 1)].to_string()
    }

    fn hint(&self) -> &'static str {
        "PADS PLAY (HOLD TO BOW/BLOW) \u{B7} \u{25C0}\u{25B6} DIAL \u{B7} \u{2191}\u{2193} MODEL \u{B7} R1 MENU"
    }

    fn slide(&self) -> Option<&'static crate::ui_kit::slide_kit::SlideSpec> {
        Some(&super::elements_slide::SPEC)
    }
}

/// A fresh app for the slide's tests.
#[cfg(test)]
pub fn slide_test_app() -> ElementsApp {
    let modbus = ModBus::new();
    MiApp::new(Elements::new(&modbus, Arc::new(AudioBus::new()), &MixerBus::new()), Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(1.0)))
}

/// The name of control `i` (the slide's tests check their indices against it).
#[cfg(test)]
pub fn control_name(i: usize) -> &'static str {
    SPECS[i].name
}

/// The output trim: the module's mixdown peaks near full scale at its defaults; this brings that to about -3 dBFS.
const TRIM: f32 = 0.708;

struct ElementsProcessor {
    handle: *mut c_void,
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
    /// Held notes, oldest first: the newest one sounds.
    held: Vec<u8>,
    note: f32,
    strength: f32,
    /// A new note while the gate is already open: close it for one block
    /// so the exciters' envelope starts again, as a fresh gate would.
    retrigger: bool,
    input: Vec<f32>,
    stereo: Vec<[f32; 2]>,
}

// The handle is only ever touched from the audio thread.
unsafe impl Send for ElementsProcessor {}

impl Drop for ElementsProcessor {
    fn drop(&mut self) {
        unsafe { elements_destroy(self.handle) };
    }
}

impl AudioProcessor for ElementsProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        let frames = buffer.len() / channels;
        while let Some(e) = self.notes.pop() {
            let was_open = !self.held.is_empty();
            self.held.retain(|&n| n != e.note);
            if e.velocity > 0 && self.held.len() < 16 {
                self.held.push(e.note);
                self.strength = e.velocity as f32 / 127.0;
                self.retrigger |= was_open;
            }
        }
        if let Some(&n) = self.held.last() {
            self.note = n as f32;
        }

        self.input.clear();
        self.input.resize(frames, 0.0);
        let source = self.source.load(Ordering::Relaxed);
        if source != NO_SOURCE {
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
        let panel: [f32; PANEL] = std::array::from_fn(|i| c.get(i));
        let model = c.choice(C_MODEL) as c_int;
        let fm = c.get(C_FM);
        let handle = self.handle;
        let block = (unsafe { elements_block_size() } as usize).min(64);
        // The Trig jack is a gate too: a rising edge over a held note re-strikes it.
        let edge = self.jacks.poll_trig();
        let gate_open = !self.held.is_empty() || self.jacks.gate();
        self.retrigger |= edge && !self.held.is_empty();
        let (note, strength) = (self.note + self.jacks.semitones(), self.strength);
        let retrigger = &mut self.retrigger;
        let silence = [0.0f32; 64];
        self.bridge.process(&self.input, &mut self.stereo, sample_rate, |inp, o| {
            let gate = gate_open && !*retrigger;
            *retrigger = false;
            let mut main = [0.0f32; 64];
            let mut aux = [0.0f32; 64];
            unsafe {
                elements_render(handle, panel.as_ptr(), model, gate as c_int, note, fm, strength, silence.as_ptr(), inp.as_ptr(), main.as_mut_ptr(), aux.as_mut_ptr(), block as c_int);
            }
            // The firmware sends `aux` to the left jack and `main` to the
            // right (elements/dsp/part.cc's mixdown).
            for k in 0..block {
                o[k] = [aux[k] * TRIM, main[k] * TRIM];
            }
        });

        self.jacks.apply_level_stereo(&mut self.stereo);
        let mix = (self.mix_level.get() + self.ext_mix_level.get()).clamp(0.0, 2.0);
        if let Ok(mut bus) = self.bus_out.try_lock() {
            bus.clear();
            bus.extend(self.stereo.iter().map(|f| (f[0] + f[1]) * 0.5));
        }
        let mut energy = 0.0;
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
pub type ElementsApp = MiApp<Elements>;

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn crate::app::App> {
    let modbus: Arc<ModBus> = ctx.get();
    let mixer: Arc<MixerBus> = ctx.get();
    Box::new(MiApp::new(Elements::new(&modbus, ctx.get(), &mixer), ctx.named("sensitivity"), ctx.named("nav_speed")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{App, Input};

    fn app() -> ElementsApp {
        let modbus = ModBus::new();
        MiApp::new(Elements::new(&modbus, Arc::new(AudioBus::new()), &MixerBus::new()), Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(1.0)))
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

    fn hold(a: &mut ElementsApp, pad: usize, down: bool) {
        a.tick(&Input { grid: std::array::from_fn(|i| i == pad && down), ..Default::default() });
    }

    #[test]
    fn a_struck_note_rings_on_every_model() {
        for model in 0..MODELS.len() {
            let mut a = app();
            a.m.controls.set(C_MODEL, model as f32);
            let mut p = a.audio_processor().unwrap();
            hold(&mut a, 12, true);
            let (energy, peak) = render(&mut p, 40);
            assert!(energy > 0.05, "{}: sounds ({energy})", MODELS[model]);
            assert!(peak < 2.0, "{}: bounded ({peak})", MODELS[model]);
        }
    }

    #[test]
    fn a_bowed_note_sustains_while_held_and_stops_after() {
        let mut a = app();
        a.m.controls.set(C_STRIKE, 0.0);
        a.m.controls.set(C_BOW, 1.0);
        a.m.controls.set(C_SPACE, 0.0);
        let mut p = a.audio_processor().unwrap();
        hold(&mut a, 12, true);
        render(&mut p, 40);
        let (late, _) = render(&mut p, 20);
        assert!(late > 0.01, "the bow keeps it sounding ({late})");
        hold(&mut a, 12, false);
        render(&mut p, 200);
        let (after, _) = render(&mut p, 20);
        assert!(after < late * 0.05, "and lets go when released ({after} vs {late})");
    }

    #[test]
    fn its_knobs_are_mod_inputs() {
        let modbus = ModBus::new();
        let _e = Elements::new(&modbus, Arc::new(AudioBus::new()), &MixerBus::new());
        let c = Controls::new(&SPECS, "Elements", &ModBus::new());
        for name in c.mod_input_names("Elements") {
            assert!(modbus.index_of(&name).is_some(), "{name}");
        }
        assert!(modbus.index_of("Mixer: Elements Level").is_some());
    }
}

#[cfg(test)]
mod jack_tests {
    use super::*;
    use crate::app::{App, Input};
    use crate::modbus::jack_test_util::{fundamental, render, rms};

    fn rig() -> (ElementsApp, Arc<ModBus>) {
        let modbus = Arc::new(ModBus::new());
        let a = MiApp::new(Elements::new(&modbus, Arc::new(AudioBus::new()), &MixerBus::new()), Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(1.0)));
        (a, modbus)
    }

    #[test]
    fn trig_is_the_gate_level_is_the_vca_and_v_oct_tunes_the_resonator() {
        let (mut a, bus) = rig();
        let mut p = a.audio_processor().unwrap();
        assert!(rms(&render(&mut p, 5)) < 1e-4, "quiet with no gate");
        bus.cv_write("Elements: Trig", 1.0);
        let struck = rms(&render(&mut p, 30));
        assert!(struck > 0.003, "a rising Trig strikes it ({struck})");

        let (mut a, bus) = rig();
        let mut p = a.audio_processor().unwrap();
        bus.cv_write("Elements: Level", 0.0);
        bus.cv_write("Elements: Trig", 1.0);
        a.tick(&Input::default());
        let shut = rms(&render(&mut p, 30)[6000..]);
        assert!(shut < struck * 0.02, "Level 0 closes it ({shut} vs {struck})");

        let pitch_with = |volts: f32| {
            let (mut a, bus) = rig();
            let mut p = a.audio_processor().unwrap();
            bus.cv_write("Elements: V/Oct", volts);
            a.tick(&Input { grid: std::array::from_fn(|i| i == 12), ..Default::default() });
            render(&mut p, 6);
            fundamental(&render(&mut p, 40))
        };
        let (base, up) = (pitch_with(0.0), pitch_with(0.2));
        assert!((up / base - 2.0).abs() < 0.2, "+1 V is an octave: {base} -> {up}");
    }
}

#[cfg(test)]
#[path = "elements_preset_tests.rs"]
mod preset_tests;
