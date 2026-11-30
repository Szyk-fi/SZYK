//! Peaks: the real Mutable Instruments Peaks (vendor/eurorack/peaks, MIT, (c)
//! Emilie Gillet), running its own C++ through vendor/bridge/peaks_bridge.cc.
//!
//! Peaks is two identical processors, each one of twelve functions: a
//! multistage envelope, an LFO, a tap-tempo LFO, bass, snare and FM drums, a
//! hi-hat (the snare with both its tone and snappy pots all the way up, as on
//! the module), a pulse shaper, a pulse randomizer, a bouncing ball, a mini
//! sequencer and a number station. Each has four pots, shown here as the
//! module's four knobs (what each means depends on the function).
//!
//! The pads are the two gate inputs: the lower two rows fire processor A, the
//! upper two fire B, and any note from another app does the same (notes below
//! the middle fire A). The drums and the number station are audio. The
//! envelopes, LFOs and the rest are modulation: each processor's output can be
//! patched to any app's modulation input.

use super::mi_kit::{octaves, CvOuts, Controls, Keys, MiApp, Module, NoteQueue, RateBridge, Spec};
use crate::app::play_kit::{KitConfig, Layer, Routes};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::util::AtomicF32;
use embedded_graphics::pixelcolor::Rgb565;
use std::ffi::c_void;
use std::os::raw::c_int;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

unsafe extern "C" {
    fn peaks_create() -> *mut c_void;
    fn peaks_destroy(h: *mut c_void);
    fn peaks_set(h: *mut c_void, ch: c_int, function: c_int, p0: u16, p1: u16, p2: u16, p3: u16);
    fn peaks_function(h: *mut c_void, ch: c_int) -> c_int;
    fn peaks_render(h: *mut c_void, ch: c_int, gate: c_int, out: *mut i16, n: c_int);
    // Dead Man's Catch, Tim Churches' alternate firmware (vendor/bridge/peaks_dmc_bridge.cc).
    fn dmcpeaks_create() -> *mut c_void;
    fn dmcpeaks_destroy(h: *mut c_void);
    fn dmcpeaks_set(h: *mut c_void, ch: c_int, function: c_int, p0: u16, p1: u16, p2: u16, p3: u16);
    fn dmcpeaks_function(h: *mut c_void, ch: c_int) -> c_int;
    #[cfg(test)]
    fn dmcpeaks_function_count() -> c_int;
    #[cfg(test)]
    fn dmcpeaks_seed(seed: u32);
    fn dmcpeaks_render(h: *mut c_void, ch: c_int, gate: c_int, out: *mut i16, n: c_int);
}

/// Peaks' fixed rate.
const PEAKS_RATE: f32 = 48_000.0;
const BLOCK: usize = 8;

const FUNCTIONS: [&str; 12] = [
    "Envelope", "LFO", "Tap LFO", "Bass drum", "Snare drum", "Hi-hat", "FM drum", "Pulse shaper", "Pulse randomizer", "Bouncing ball", "Mini sequencer",
    "Number station",
];
/// Whether a function's output is sound (else a control voltage).
const AUDIO: [bool; 12] = [false, false, false, true, true, true, true, false, false, false, false, true];

/// The firmwares this module can run: the stock one and Tim Churches' Dead Man's Catch (MIT).
pub const FIRMWARES: [&str; 2] = ["Stock", "Dead Man's Catch"];
/// Dead Man's Catch's twenty-six functions, in the firmware's own order (peaks/processors.h).
const DMC_FUNCTIONS: [&str; 26] = [
    "Envelope", "LFO", "Tap LFO", "Bass drum", "Snare drum", "Hi-hat", "FM drum", "Pulse shaper", "Pulse randomizer", "Mini sequencer", "Number station",
    "Bytebeats", "Dual attack env", "Repeating attack env", "Looping env", "Random env", "Bouncing ball", "Random bass drum", "Random snare drum",
    "Turing machine", "Mod sequencer", "FM LFO", "Random FM LFO", "Wave-shape LFO", "Random WS LFO", "Phase-locked osc",
];
const DMC_AUDIO: [bool; 26] = [
    false, false, false, true, true, true, true, false, false, false, true, true, false, false, false, false, false, true, true, false, false, false, false, false, false, true,
];

const C_FUNC_A: usize = 0;
const C_FUNC_B: usize = 5;
const C_FIRMWARE: usize = 10;
const C_DMC_A: usize = 11;
const C_DMC_B: usize = 12;
/// Ticks (samples of the 48 kHz engine clock) a firmware switch takes to cross-fade.
const FADE_TICKS: f32 = 1536.0;

/// Function `idx` of channel `ch` under `firmware`: its name.
fn function_name(firmware: usize, idx: usize) -> &'static str {
    if firmware == 1 { DMC_FUNCTIONS[idx.min(25)] } else { FUNCTIONS[idx.min(11)] }
}

static SPECS: [Spec; 13] = [
    Spec::switch("A Function", &FUNCTIONS, 3),
    Spec::knob("A Pot 1", 0.4),
    Spec::knob("A Pot 2", 0.5),
    Spec::knob("A Pot 3", 0.5),
    Spec::knob("A Pot 4", 0.5),
    Spec::switch("B Function", &FUNCTIONS, 0),
    Spec::knob("B Pot 1", 0.4),
    Spec::knob("B Pot 2", 0.5),
    Spec::knob("B Pot 3", 0.5),
    Spec::knob("B Pot 4", 0.5),
    // Firmware choice and Dead Man's Catch's own function lists (they do nothing on Stock); saved with the patch, not modulated.
    Spec::switch("Firmware", &FIRMWARES, 0).fixed(),
    Spec::switch("A DMC Function", &DMC_FUNCTIONS, 3).fixed(),
    Spec::switch("B DMC Function", &DMC_FUNCTIONS, 0).fixed(),
];

/// A fresh app for the slide's tests.
#[cfg(test)]
pub fn slide_test_app() -> PeaksApp {
    let modbus = Arc::new(ModBus::new());
    MiApp::new(Peaks::new(modbus, &AudioBus::new(), &MixerBus::new()), Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(1.0)))
}

/// The name of control `i` (the slide's tests check their indices against it).
#[cfg(test)]
pub fn control_name(i: usize) -> &'static str {
    SPECS[i].name
}

const OUTS: [&str; 2] = ["Out A", "Out B"];

pub struct Peaks {
    controls: Arc<Controls>,
    modbus: Arc<ModBus>,
    outs: Arc<CvOuts>,
    bus_out: Arc<Mutex<Vec<f32>>>,
    mix_level: Arc<AtomicF32>,
    ext_mix_level: Arc<AtomicF32>,
    levels: Arc<[AtomicF32; 2]>,
    gates: Arc<[AtomicBool; 2]>,
    lanes: Arc<super::mi_kit::Lanes>,
    /// The module's two trigger inputs: a rising CV fires that processor, like a pad does.
    trigs: [crate::modbus::GateJack; 2],
}

impl Peaks {
    /// (firmware, function of A, function of B) as the controls say now.
    fn functions(&self) -> (usize, usize, usize) {
        let c = &self.controls;
        let fw = c.choice(C_FIRMWARE).min(1);
        if fw == 1 { (1, c.choice(C_DMC_A).min(25), c.choice(C_DMC_B).min(25)) } else { (0, c.choice(C_FUNC_A).min(11), c.choice(C_FUNC_B).min(11)) }
    }
    fn new(modbus: Arc<ModBus>, audio_bus: &AudioBus, mixer_bus: &MixerBus) -> Peaks {
        let (mix_level, ext_mix_level) = mixer_bus.register("Peaks", &modbus);
        let trigs = [crate::modbus::GateJack::register(&modbus, "Peaks: Trig A"), crate::modbus::GateJack::register(&modbus, "Peaks: Trig B")];
        Peaks {
            controls: Arc::new(Controls::new(&SPECS, "Peaks", &modbus)),
            outs: Arc::new(CvOuts::new(&OUTS).publishing("Peaks", &modbus)),
            modbus,
            bus_out: audio_bus.register("Peaks"),
            mix_level,
            ext_mix_level,
            levels: Arc::new(std::array::from_fn(|_| AtomicF32::new(0.0))),
            gates: Arc::new(std::array::from_fn(|_| AtomicBool::new(false))),
            lanes: Arc::new(super::mi_kit::Lanes::new(2)),
            trigs,
        }
    }
}

impl Module for Peaks {
    fn graph_kind(&self) -> u8 {
        16
    }
    /// Both channels over the last two seconds: A above the line, B below
    /// it, each filled, so an envelope's shape and a drum's hit read at a
    /// glance and the two never hide each other.
    fn model(&self, _view: &super::mi_kit::View) -> Option<super::mi_kit::Model> {
        Some(super::mi_kit::Model {
            kind: 16,
            curve: Vec::new(),
            hi: [-1.0, -1.0],
            left: { let (fw, a, _) = self.functions(); format!("A \u{B7} {}", function_name(fw, a).to_uppercase()) },
            right: { let (fw, _, b) = self.functions(); format!("B \u{B7} {}", function_name(fw, b).to_uppercase()) },
            extras: self.lanes.all(),
            trace: Some(Vec::new()),
        })
    }
    const NAME: &'static str = "Peaks";
    // Black faceplate, white legends, a green LED.
    const PALETTE: [Rgb565; 4] = [Rgb565::new(1, 3, 2), Rgb565::new(29, 58, 29), Rgb565::new(6, 54, 12), Rgb565::new(13, 28, 15)];

    fn controls(&self) -> &Controls {
        &self.controls
    }

    fn slide(&self) -> Option<&'static crate::ui_kit::slide_kit::SlideSpec> {
        Some(&super::peaks_slide::SPEC)
    }

    fn kit_config(&self) -> KitConfig {
        KitConfig {
            app_id: "peaks",
            layers: vec![Layer::Native(0, "GATES"), Layer::Controls, Layer::Moments],
            hero: vec![[1, 2], [3, 4], [6, 7], [8, 9], [C_FUNC_A, C_FUNC_B]],
            browse: Some(C_FUNC_A),
            routes: Routes { stick_x: Some(1), stick_y: Some(2), hand_l: Some(6), hand_r: Some(7) },
            throws: Vec::new(),
            midi_to_pads: false,
            own_expression: false,
        }
    }

    fn processor(&mut self, notes: Arc<NoteQueue>) -> Box<dyn AudioProcessor> {
        Box::new(PeaksProcessor {
            handle: unsafe { peaks_create() },
            handle_d: unsafe { dmcpeaks_create() },
            active: 0,
            from: 0,
            fade: 1.0,
            controls: Arc::clone(&self.controls),
            modbus: Arc::clone(&self.modbus),
            outs: Arc::clone(&self.outs),
            notes,
            bus_out: Arc::clone(&self.bus_out),
            mix_level: Arc::clone(&self.mix_level),
            ext_mix_level: Arc::clone(&self.ext_mix_level),
            levels: Arc::clone(&self.levels),
            gates: Arc::clone(&self.gates),
            lanes: Arc::clone(&self.lanes),
            trigs: self.trigs.clone(),
            held: Vec::with_capacity(16),
            bridge: RateBridge::new(PEAKS_RATE, BLOCK),
            stereo: Vec::new(),
            last_cv: [0.0; 2],
        })
    }

    fn update(&mut self, keys: &Keys) {
        // Held notes below the middle fire A, the rest B.
        let a = keys.held().iter().any(|&n| n < 56);
        let b = keys.held().iter().any(|&n| n >= 56);
        self.gates[0].store(a, Ordering::Relaxed);
        self.gates[1].store(b, Ordering::Relaxed);
    }

    fn moving(&self) -> String {
        self.outs.moving(&self.modbus)
    }

    fn line(&self, _keys: &Keys) -> String {
        let (fw, a, b) = self.functions();
        format!("A: {}   B: {}", function_name(fw, a), function_name(fw, b))
    }

    fn meters(&self) -> Vec<(String, f32)> {
        OUTS.iter().zip(self.levels.iter()).map(|(n, v)| (n.to_string(), v.get())).collect()
    }

    fn needs_background_audio(&self) -> bool {
        self.outs.any()
    }

    fn title(&self) -> String {
        let (fw, a, b) = self.functions();
        format!("{} / {}", function_name(fw, a), function_name(fw, b))
    }

    fn graph_history(&self) -> bool {
        true
    }

    fn hint(&self) -> &'static str {
        "PADS GATE (LOWER A, UPPER B) \u{B7} \u{25C0}\u{25B6} DIAL \u{B7} \u{2191}\u{2193} FUNCTION \u{B7} R1 MENU"
    }
}

struct PeaksProcessor {
    handle: *mut c_void,
    /// Dead Man's Catch, built with the processor and run in step with the stock engine so a switch finds it warm
    /// (its state primed), never started on the audio thread.
    handle_d: *mut c_void,
    /// 0 stock, 1 Dead Man's Catch: the engine heard now; `from` is the one fading out and `fade` runs 0 to 1.
    active: usize,
    from: usize,
    fade: f32,
    controls: Arc<Controls>,
    modbus: Arc<ModBus>,
    outs: Arc<CvOuts>,
    notes: Arc<NoteQueue>,
    bus_out: Arc<Mutex<Vec<f32>>>,
    mix_level: Arc<AtomicF32>,
    ext_mix_level: Arc<AtomicF32>,
    levels: Arc<[AtomicF32; 2]>,
    gates: Arc<[AtomicBool; 2]>,
    lanes: Arc<super::mi_kit::Lanes>,
    trigs: [crate::modbus::GateJack; 2],
    held: Vec<u8>,
    bridge: RateBridge,
    stereo: Vec<[f32; 2]>,
    last_cv: [f32; 2],
}

// The handle is only ever touched from the audio thread.
unsafe impl Send for PeaksProcessor {}

impl Drop for PeaksProcessor {
    fn drop(&mut self) {
        unsafe { peaks_destroy(self.handle) };
        unsafe { dmcpeaks_destroy(self.handle_d) };
    }
}

impl AudioProcessor for PeaksProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        buffer.iter_mut().for_each(|s| *s = 0.0);
        let frames = buffer.len() / channels;
        // The keys' gates come from `Module::update` on the UI thread; the queue is
        // drained here only so it never fills.
        while self.notes.pop().is_some() {}
        let _ = &self.held;
        let c = &self.controls;
        let u16_of = |v: f32| (v.clamp(0.0, 1.0) * 65535.0) as u16;
        let firmware = c.choice(C_FIRMWARE).min(FIRMWARES.len() - 1);
        if firmware != self.active {
            self.from = self.active;
            self.active = firmware;
            self.fade = 0.0;
        }
        let pots = [[u16_of(c.get(1)), u16_of(c.get(2)), u16_of(c.get(3)), u16_of(c.get(4))], [u16_of(c.get(6)), u16_of(c.get(7)), u16_of(c.get(8)), u16_of(c.get(9))]];
        let stock = [c.choice(C_FUNC_A).min(11), c.choice(C_FUNC_B).min(11)];
        let dmc = [c.choice(C_DMC_A).min(25), c.choice(C_DMC_B).min(25)];
        unsafe {
            for ch in 0..2usize {
                peaks_set(self.handle, ch as c_int, stock[ch] as c_int, pots[ch][0], pots[ch][1], pots[ch][2], pots[ch][3]);
                dmcpeaks_set(self.handle_d, ch as c_int, dmc[ch] as c_int, pots[ch][0], pots[ch][1], pots[ch][2], pots[ch][3]);
            }
        }
        // The snare and hi-hat trade places by their pots, as on the module. Both engines run every block (so the
        // one switched to is already warm); `running[e][ch]` is the function engine `e` is actually running.
        let running = [
            [unsafe { peaks_function(self.handle, 0) } as usize, unsafe { peaks_function(self.handle, 1) } as usize],
            [unsafe { dmcpeaks_function(self.handle_d, 0) } as usize, unsafe { dmcpeaks_function(self.handle_d, 1) } as usize],
        ];
        for t in self.trigs.iter_mut() {
            t.poll();
        }
        let gates = [self.gates[0].load(Ordering::Relaxed) || self.trigs[0].gate(), self.gates[1].load(Ordering::Relaxed) || self.trigs[1].gate()];
        let handles = [self.handle, self.handle_d];
        let (active, from) = (self.active, self.from);
        let fade = &mut self.fade;
        let last_cv = &mut self.last_cv;
        self.stereo.clear();
        self.stereo.resize(frames, [0.0; 2]);
        self.bridge.process(&[], &mut self.stereo, sample_rate, |_, o| {
            // raw[e][ch][k]: engine e's channel ch, sample k.
            let mut raw = [[[0i16; BLOCK]; 2]; 2];
            for e in 0..2usize {
                // Both engines render every block (the one not heard stays primed).
                for ch in 0..2usize {
                    unsafe {
                        if e == 0 { peaks_render(handles[0], ch as c_int, gates[ch] as c_int, raw[0][ch].as_mut_ptr(), BLOCK as c_int) } else { dmcpeaks_render(handles[1], ch as c_int, gates[ch] as c_int, raw[1][ch].as_mut_ptr(), BLOCK as c_int) }
                    }
                }
            }
            let audio_of = |e: usize, ch: usize| if e == 0 { AUDIO[running[0][ch].min(11)] } else { DMC_AUDIO[running[1][ch].min(25)] };
            let mut mix = [0.0f32; BLOCK];
            let mut cv_now = [0.0f32; 2];
            for k in 0..BLOCK {
                *fade = (*fade + 1.0 / FADE_TICKS).min(1.0);
                let (g_new, g_old) = if from == active { (1.0, 0.0) } else { ((*fade * std::f32::consts::FRAC_PI_2).sin(), (*fade * std::f32::consts::FRAC_PI_2).cos()) };
                for ch in 0..2usize {
                    let contribution = |e: usize| {
                        let v = raw[e][ch][k] as f32 / 32768.0;
                        (if audio_of(e, ch) { v * 0.5 } else { 0.0 }, if audio_of(e, ch) { 0.0 } else { v })
                    };
                    let (am, cvn) = contribution(active);
                    let (ao, cvo) = if g_old > 0.0 { contribution(from) } else { (0.0, 0.0) };
                    mix[k] += am * g_new + ao * g_old;
                    cv_now[ch] = cvn * g_new + cvo * g_old;
                }
            }
            *last_cv = cv_now;
            for (k, frame) in o.iter_mut().enumerate().take(BLOCK) {
                *frame = [mix[k], mix[k]];
            }
        });
        for ch in 0..2 {
            self.levels[ch].set(self.last_cv[ch].abs().min(1.0).max(self.stereo.last().map_or(0.0, |s| s[0].abs()).min(1.0)));
            self.outs.send(&self.modbus, ch, self.last_cv[ch]);
        }
        self.lanes.push(&[self.levels[0].get(), self.levels[1].get()]);
        let mix = (self.mix_level.get() + self.ext_mix_level.get()).clamp(0.0, 2.0);
        if let Ok(mut bus) = self.bus_out.try_lock() {
            bus.clear();
            // The raw block: the Mixer fader at unity, so a cable into an effect never follows it.
            bus.extend(self.stereo.iter().map(|f| f[0]));
        }
        for (frame, s) in buffer.chunks_mut(channels).zip(self.stereo.iter()) {
            frame.fill(s[0] * mix);
        }
    }
}

#[allow(dead_code)] // tests name it
pub type PeaksApp = MiApp<Peaks>;

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn crate::app::App> {
    let audio_bus: Arc<AudioBus> = ctx.get();
    let mixer: Arc<MixerBus> = ctx.get();
    let _ = octaves;
    Box::new(MiApp::new(Peaks::new(ctx.get(), &audio_bus, &mixer), ctx.named("sensitivity"), ctx.named("nav_speed")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{App, Input};

    fn app() -> (PeaksApp, Arc<ModBus>) {
        let modbus = Arc::new(ModBus::new());
        (MiApp::new(Peaks::new(Arc::clone(&modbus), &AudioBus::new(), &MixerBus::new()), Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(1.0))), modbus)
    }

    fn render(p: &mut Box<dyn AudioProcessor>, blocks: usize) -> Vec<f32> {
        let mut all = Vec::new();
        let mut buf = vec![0.0f32; 512 * 2];
        for _ in 0..blocks {
            p.process(&mut buf, 2, 48_000.0);
            assert!(buf.iter().all(|v| v.is_finite()));
            all.extend(buf.iter().step_by(2));
        }
        all
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    #[test]
    fn the_drums_are_silent_until_a_gate_and_then_ring_out() {
        for (func, name) in [(3, "Bass drum"), (4, "Snare drum"), (6, "FM drum")] {
            let (mut a, _) = app();
            a.m.controls.set(C_FUNC_A, func as f32);
            let mut p = a.audio_processor().unwrap();
            assert!(rms(&render(&mut p, 5)) < 1e-6, "{name}: quiet before a gate");
            // The lower rows are gate A.
            a.tick(&Input { grid: std::array::from_fn(|i| i == 12), ..Default::default() });
            let hit = render(&mut p, 12);
            assert!(rms(&hit) > 0.02, "{name}: a pad fires it ({})", rms(&hit));
            a.tick(&Input::default());
            let tail = render(&mut p, 120);
            assert!(rms(&tail[tail.len() - 4800..]) < rms(&hit) * 0.2, "{name}: it dies away");
        }
    }

    #[test]
    fn an_lfo_swings_a_patched_input_and_an_envelope_follows_its_gate() {
        let (mut a, modbus) = app();
        let probe = modbus.register("Probe: In");
        a.m.controls.set(C_FUNC_A, 1.0); // LFO
        a.m.controls.set(1, 0.9); // fast
        a.m.controls.set(C_FUNC_B, 0.0); // envelope
        a.m.controls.set(6, 0.05); // fast attack
        a.m.controls.set(7, 0.3);
        a.m.controls.set(8, 0.9); // high sustain
        a.m.controls.set(9, 0.2);
        let mut guard = 0;
        while a.m.outs.app_label(&modbus, 0) != "Probe" && guard < 20 {
            a.m.outs.step_app(&modbus, 0, 1);
            guard += 1;
        }
        let mut p = a.audio_processor().unwrap();
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        let mut buf = vec![0.0f32; 512 * 2];
        for _ in 0..200 {
            p.process(&mut buf, 2, 48_000.0);
            lo = lo.min(probe.get());
            hi = hi.max(probe.get());
        }
        assert!(hi - lo > 0.5, "the LFO swings: {lo}..{hi}");
        // Envelope B on its own output: patch B and hold the upper pad.
        let probe_b = modbus.register("Probe B: In");
        while a.m.outs.app_label(&modbus, 1) != "Probe B" && guard < 40 {
            a.m.outs.step_app(&modbus, 1, 1);
            guard += 1;
        }
        a.tick(&Input { grid: std::array::from_fn(|i| i == 0), ..Default::default() });
        for _ in 0..60 {
            p.process(&mut buf, 2, 48_000.0);
        }
        assert!(probe_b.get() > 0.3, "the envelope rises while the gate is held ({})", probe_b.get());
        a.tick(&Input::default());
        for _ in 0..200 {
            p.process(&mut buf, 2, 48_000.0);
        }
        assert!(probe_b.get() < 0.05, "and falls when it is released ({})", probe_b.get());
    }

    #[test]
    fn every_function_runs_and_stays_bounded() {
        for func in 0..FUNCTIONS.len() {
            let (mut a, _) = app();
            a.m.controls.set(C_FUNC_A, func as f32);
            a.m.controls.set(C_FUNC_B, func as f32);
            let mut p = a.audio_processor().unwrap();
            a.tick(&Input { grid: std::array::from_fn(|i| i == 12 || i == 0), ..Default::default() });
            let out = render(&mut p, 40);
            assert!(out.iter().all(|v| v.abs() <= 2.0), "{}: bounded", FUNCTIONS[func]);
        }
    }

    // ---- Dead Man's Catch ------------------------------------------------------------------------------

    #[test]
    fn dead_mans_catch_has_more_functions_and_every_one_runs_bounded_on_both_channels() {
        assert_eq!(FIRMWARES, ["Stock", "Dead Man's Catch"]);
        assert_eq!(unsafe { dmcpeaks_function_count() } as usize, DMC_FUNCTIONS.len(), "the table matches the firmware's enum");
        for func in 0..DMC_FUNCTIONS.len() {
            let (mut a, _) = app();
            a.m.controls.set(C_FIRMWARE, 1.0);
            a.m.controls.set(C_DMC_A, func as f32);
            a.m.controls.set(C_DMC_B, func as f32);
            let mut p = a.audio_processor().unwrap();
            a.tick(&Input { grid: std::array::from_fn(|i| i == 12 || i == 0), ..Default::default() });
            let out = render(&mut p, 60);
            assert!(out.iter().all(|v| v.abs() <= 2.0), "{}: bounded", DMC_FUNCTIONS[func]);
        }
    }

    #[test]
    fn the_stock_and_dead_mans_catch_engines_are_different_firmwares() {
        // A function only DMC has: the bytebeats generator is audio and silent on the stock firmware's function 11 (number station
        // is 11 there). Same gate, same pots, different sound.
        let hit = |fw: usize, func: usize| {
            let (mut a, _) = app();
            a.m.controls.set(C_FIRMWARE, fw as f32);
            a.m.controls.set(C_DMC_A, 11.0);
            a.m.controls.set(C_FUNC_A, func as f32);
            let mut p = a.audio_processor().unwrap();
            a.tick(&Input { grid: std::array::from_fn(|i| i == 12), ..Default::default() });
            render(&mut p, 80)
        };
        let dmc = hit(1, 3);
        assert!(rms(&dmc[8000..]) > 0.02, "Bytebeats sounds ({})", rms(&dmc[8000..]));
        let stock = hit(0, 3);
        assert!(rms(&stock[..4000]) > 0.02, "the stock bass drum sounds ({})", rms(&stock[..4000]));
        assert!(rms(&stock[20000..]) < rms(&stock[..4000]) * 0.5, "and dies away; Bytebeats is a free-running generator that does not");
    }

    #[test]
    fn switching_firmware_crossfades_and_never_jumps() {
        let (mut a, _) = app();
        a.m.controls.set(C_FUNC_A, 3.0);
        a.m.controls.set(C_DMC_A, 3.0);
        let mut p = a.audio_processor().unwrap();
        a.tick(&Input { grid: std::array::from_fn(|i| i == 12), ..Default::default() });
        let mut all = render(&mut p, 6);
        a.m.controls.set(C_FIRMWARE, 1.0);
        all.extend(render(&mut p, 12));
        let worst = all.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
        assert!(worst < 0.25, "no step at the switch (largest sample step {worst})");
        assert!(all.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn the_firmware_row_is_a_choice_and_is_saved_with_the_patch() {
        let (mut a, _) = app();
        let rows = a.slint_rows();
        assert!(rows.iter().any(|(l, v, g)| !g && l == "Firmware" && v == "Stock"));
        let idx = a.instrument_settings().iter().position(|s| s.label == "Firmware").expect("a Firmware setting for the launcher and node view");
        a.adjust_setting(idx, 1);
        assert_eq!(a.instrument_settings()[idx].value, "Dead Man's Catch");
        let saved = a.instance_params();
        let (mut copy, _) = app();
        copy.restore_params(&saved);
        let ci = copy.instrument_settings().iter().position(|s| s.label == "Firmware").unwrap();
        assert_eq!(copy.instrument_settings()[ci].value, "Dead Man's Catch");
    }

    /// The golden test: `channel function p0 p1 p2 p3 period width blocks | min max hash` lines from
    /// tools/golden/peaks_dmc_ref.cc, an independent program that drives dpeaks::Processors the way the firmware's
    /// peaks.cc does. The bridge, driven in the same blocks of 8 with the same gate, must agree on every sample.
    #[test]
    fn dead_mans_catch_matches_the_cpp_reference_sample_for_sample() {
        let text = include_str!("../../tests/golden/peaks_dmc.out");
        let mut n = 0;
        for l in text.lines().filter(|l| !l.trim().is_empty()) {
            let (a, b) = l.split_once('|').unwrap();
            let a: Vec<i64> = a.split_whitespace().map(|x| x.parse().unwrap()).collect();
            let mut b = b.split_whitespace();
            let (mn_w, mx_w) = (b.next().unwrap().parse::<i32>().unwrap(), b.next().unwrap().parse::<i32>().unwrap());
            let hash_w = u64::from_str_radix(b.next().unwrap(), 16).unwrap();
            let [ch, func, p0, p1, p2, p3, period, width, blocks] = a[..] else { panic!("case {a:?}") };
            unsafe { dmcpeaks_seed(1) };
            let h = unsafe { dmcpeaks_create() };
            unsafe { dmcpeaks_set(h, ch as c_int, func as c_int, p0 as u16, p1 as u16, p2 as u16, p3 as u16) };
            let (mut hash, mut mn, mut mx) = (1469598103934665603u64, 32767i32, -32768i32);
            for blk in 0..blocks {
                let gate = (blk * 8) % period < width;
                let mut out = [0i16; 8];
                unsafe { dmcpeaks_render(h, ch as c_int, gate as c_int, out.as_mut_ptr(), 8) };
                for v in out {
                    hash ^= v as u16 as u64;
                    hash = hash.wrapping_mul(1099511628211);
                    mn = mn.min(v as i32);
                    mx = mx.max(v as i32);
                }
            }
            unsafe { dmcpeaks_destroy(h) };
            assert_eq!((mn, mx, hash), (mn_w, mx_w, hash_w), "case {a:?}");
            n += 1;
        }
        assert_eq!(n, 14);
    }

    #[test]
    fn its_pots_are_mod_inputs() {
        let (_a, modbus) = app();
        for name in ["Peaks: A Pot 1", "Peaks: B Pot 4", "Mixer: Peaks Level"] {
            assert!(modbus.index_of(name).is_some(), "{name}");
        }
    }
}

#[cfg(test)]
mod jack_tests {
    use super::*;
    use crate::app::App;
    use crate::modbus::jack_test_util::{render, rms};

    #[test]
    fn each_trig_input_fires_its_own_processor() {
        for (jack, func_ctl, other) in [("Peaks: Trig A", C_FUNC_A, "Peaks: Trig B"), ("Peaks: Trig B", C_FUNC_B, "Peaks: Trig A")] {
            let modbus = Arc::new(ModBus::new());
            let mut a: PeaksApp = MiApp::new(Peaks::new(Arc::clone(&modbus), &AudioBus::new(), &MixerBus::new()), Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(1.0)));
            a.m.controls.set(func_ctl, 3.0); // bass drum
            a.m.controls.set(if func_ctl == C_FUNC_A { C_FUNC_B } else { C_FUNC_A }, 0.0); // the other one is an envelope (silent)
            let mut p = a.audio_processor().unwrap();
            assert!(rms(&render(&mut p, 5)) < 1e-6, "quiet before a gate");
            modbus.cv_write(other, 1.0);
            assert!(rms(&render(&mut p, 12)) < 1e-6, "the other input leaves it alone");
            modbus.cv_write(jack, 1.0);
            let hit = rms(&render(&mut p, 12));
            assert!(hit > 0.02, "{jack} fires it ({hit})");
        }
    }
}
