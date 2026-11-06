//! Stages: the real Mutable Instruments Stages segment generator
//! (vendor/eurorack/stages, MIT, (c) Emilie Gillet), running its own C++
//! through vendor/bridge/stages_bridge.cc.
//!
//! Stages is six segment channels. Each has a *type* (ramp, step, hold or
//! alt), a *loop* flag, a slider and a pot, and what a slider and pot mean
//! depends on the type -- that is the module's whole idea, and this keeps
//! it: the panel here is the real one, 1-6 segments in a group with
//! type, loop, slider and pot each. One segment is a single function (LFO,
//! oscillator, decay envelope, pulse and gate generators, sample and hold,
//! portamento, delay); more are a multi-segment envelope; a ramp followed
//! only by steps is the step sequencer.
//!
//! The PRESET switch loads a sensible group (an ADSR, an LFO...) onto the
//! panel; every setting stays editable afterwards, and PRESET Custom leaves
//! them alone. The pads are the gate input: a held pad is gate high, so
//! envelopes fire and sustain as on the module, and F3 starts and stops
//! it. The group's value and phase can be patched to any app's modulation
//! input, and the oscillator presets are audio.

use super::mi_kit::{CvOuts, Controls, Keys, MiApp, Module, NoteQueue, RateBridge, Spec};
use crate::app::play_kit::{KitConfig, Layer, Routes};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::util::AtomicF32;
use embedded_graphics::pixelcolor::Rgb565;
use std::ffi::c_void;
use std::os::raw::c_int;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

unsafe extern "C" {
    fn stages_block_size() -> c_int;
    fn stages_sample_rate() -> f32;
    fn stages_create() -> *mut c_void;
    fn stages_destroy(h: *mut c_void);
    fn stages_configure(h: *mut c_void, has_trigger: c_int, types: *const c_int, loops: *const c_int, n: c_int);
    fn stages_set_segment(h: *mut c_void, index: c_int, primary: f32, secondary: f32);
    fn stages_process(h: *mut c_void, gate: c_int, value: *mut f32, phase: *mut f32, segment: *mut c_int, n: c_int) -> c_int;
    // qiemem's alternate firmware (vendor/bridge/qstages_bridge.cc).
    fn qstages_sample_rate() -> f32;
    #[cfg(test)]
    fn qstages_seed(seed: u32);
    fn qstages_create(advanced: c_int) -> *mut c_void;
    fn qstages_destroy(h: *mut c_void);
    fn qstages_set_mode(h: *mut c_void, advanced: c_int);
    fn qstages_configure(h: *mut c_void, has_trigger: c_int, types: *const c_int, loops: *const c_int, bipolar: *const c_int, range: *const c_int, scale: *const c_int, reset: *const c_int, n: c_int);
    fn qstages_set_segment(h: *mut c_void, index: c_int, slider: f32, pot: f32, cv: f32);
    fn qstages_process(h: *mut c_void, gate: c_int, value: *mut f32, phase: *mut f32, segment: *mut c_int, n: c_int) -> c_int;
}

/// The firmwares this module can run: the stock one and qiemem's multi-mode firmware (MIT).
pub const FIRMWARES: [&str; 2] = ["Stock", "qiemem"];
const QMODES: [&str; 2] = ["Segment Gen", "Advanced"];
const RANGES: [&str; 4] = ["Default", "Slow LFO/Fast Env", "Fast LFO/Slow Env", "Audio"];
const POLARITY: [&str; 2] = ["Unipolar", "Bipolar"];
const SCALES: [&str; 4] = ["Off", "Semitones", "Ionian", "Pentatonic"];
const RESETS: [&str; 2] = ["Clock", "Reset"];
/// Ticks of the 31.25 kHz engine clock a firmware switch takes to cross-fade (1536 frames at 48 kHz).
const FADE_TICKS: f32 = 1000.0;

const MAX_SEGMENTS: usize = 6;
const TYPES: [&str; 4] = ["Ramp", "Step", "Hold", "Alt/Rnd"];
const LOOPS: [&str; 2] = ["Off", "On"];
const SEGMENT_COUNTS: [&str; 6] = ["1", "2", "3", "4", "5", "6"];
const TRIGGER: [&str; 2] = ["Off", "On"];

/// A loadable group: what the module's buttons and sliders would be set to.
struct Preset {
    name: &'static str,
    trigger: bool,
    /// Per segment: (type 0-3, loop, slider, pot).
    segments: &'static [(u8, bool, f32, f32)],
    /// What the sliders and pots mean in this group, for the status line.
    help: &'static str,
}

const RAMP: u8 = 0;
const STEP: u8 = 1;
const HOLD: u8 = 2;
const ALT: u8 = 3;

/// "Custom" is index 0 and changes nothing.
const PRESETS: [Preset; 15] = [
    Preset { name: "Custom", trigger: true, segments: &[], help: "edit any slider, pot, type or loop" },
    Preset {
        name: "ADSR",
        trigger: true,
        // Attack (time, peak level), decay (time, shape), sustain hold (level), release (time, shape).
        segments: &[(RAMP, false, 0.15, 1.0), (RAMP, false, 0.3, 0.5), (HOLD, true, 0.6, 0.5), (RAMP, false, 0.35, 0.5)],
        help: "S1 attack time/peak  S2 decay time/shape  S3 sustain level  S4 release time/shape",
    },
    Preset {
        name: "AR",
        trigger: true,
        segments: &[(RAMP, false, 0.15, 0.5), (HOLD, true, 1.0, 0.5), (RAMP, false, 0.35, 0.5)],
        help: "S1 attack time/shape  S3 release time/shape",
    },
    Preset { name: "Decay", trigger: true, segments: &[(RAMP, false, 0.45, 0.4)], help: "slider time, pot shape; fires on the gate" },
    Preset { name: "Free LFO", trigger: false, segments: &[(RAMP, true, 0.5, 0.5)], help: "slider rate, pot shape" },
    Preset { name: "Tap LFO", trigger: true, segments: &[(RAMP, true, 0.5, 0.5)], help: "tap the gate; slider/pot shape and multiply" },
    Preset { name: "Oscillator", trigger: false, segments: &[(ALT, true, 0.5, 0.5)], help: "slider pitch, pot shape (audio)" },
    Preset { name: "PLL Osc", trigger: true, segments: &[(ALT, true, 0.5, 0.5)], help: "locks to the gate's rate (audio)" },
    Preset { name: "Pulse", trigger: true, segments: &[(HOLD, false, 1.0, 0.4)], help: "slider level, pot length" },
    Preset { name: "Gates", trigger: true, segments: &[(HOLD, true, 1.0, 0.4)], help: "slider level, pot length; repeats while gated" },
    Preset { name: "Sample & Hold", trigger: true, segments: &[(STEP, false, 0.5, 0.0)], help: "slider level; holds on each gate" },
    Preset { name: "Portamento", trigger: false, segments: &[(STEP, false, 0.5, 0.4)], help: "slider level, pot glide time" },
    Preset { name: "Delay", trigger: false, segments: &[(HOLD, false, 0.5, 0.4)], help: "pot delay time" },
    Preset {
        name: "Sequencer",
        trigger: true,
        // A leading ramp is the direction/clock function; the steps follow.
        segments: &[(RAMP, false, 0.5, 0.5), (STEP, false, 0.2, 0.0), (STEP, false, 0.5, 0.0), (STEP, false, 0.35, 0.0), (STEP, false, 0.8, 0.0)],
        help: "each gate steps S2..S5; their sliders are the levels",
    },
    Preset {
        name: "Two-step",
        trigger: true,
        segments: &[(HOLD, false, 0.2, 0.3), (HOLD, false, 0.9, 0.5)],
        help: "S1 level and time, then S2 level and time",
    },
];

const C_PRESET: usize = 0;
const C_SEGMENTS: usize = 1;
const C_TRIGGER: usize = 2;
/// Segment `i`'s controls start here: type, loop, slider, pot.
const fn seg(i: usize) -> usize {
    3 + i * 4
}
/// qiemem's own controls (they do nothing on the stock firmware): firmware, mode, then per segment range, polarity,
/// quantiser scale, reset-on-gate and the segment's CV input.
const C_FIRMWARE: usize = 27;
const C_QMODE: usize = 28;
const fn qseg(i: usize) -> usize {
    29 + i * 5
}

macro_rules! segment_specs {
    ($($n:literal),*) => {
        [
            Spec::switch("Preset", &PRESET_NAMES_STATIC, 1).fixed(),
            Spec::switch("Segments", &SEGMENT_COUNTS, 3).fixed(),
            Spec::switch("Gate trigger", &TRIGGER, 1),
            $(
                Spec::switch(concat!("S", $n, " Type"), &TYPES, 0),
                Spec::switch(concat!("S", $n, " Loop"), &LOOPS, 0),
                Spec::knob(concat!("S", $n, " Slider"), 0.5),
                Spec::knob(concat!("S", $n, " Pot"), 0.5),
            )*
            Spec::switch("Firmware", &FIRMWARES, 0).fixed(),
            Spec::switch("qiemem Mode", &QMODES, 0).fixed(),
            $(
                Spec::switch(concat!("S", $n, " Range"), &RANGES, 0).fixed(),
                Spec::switch(concat!("S", $n, " Polarity"), &POLARITY, 0).fixed(),
                Spec::switch(concat!("S", $n, " Scale"), &SCALES, 0).fixed(),
                Spec::switch(concat!("S", $n, " Reset"), &RESETS, 0).fixed(),
                Spec::knob(concat!("S", $n, " CV"), 0.5),
            )*
        ]
    };
}

const PRESET_NAMES_STATIC: [&str; 15] = [
    "Custom", "ADSR", "AR", "Decay", "Free LFO", "Tap LFO", "Oscillator", "PLL Osc", "Pulse", "Gates", "Sample & Hold", "Portamento", "Delay",
    "Sequencer", "Two-step",
];

static SPECS: [Spec; 59] = segment_specs!("1", "2", "3", "4", "5", "6");

const OUTS: [&str; 2] = ["Value", "Phase"];

pub struct Stages {
    controls: Arc<Controls>,
    modbus: Arc<ModBus>,
    outs: Arc<CvOuts>,
    running: Arc<AtomicBool>,
    bus_out: Arc<Mutex<Vec<f32>>>,
    mix_level: Arc<AtomicF32>,
    ext_mix_level: Arc<AtomicF32>,
    value: Arc<AtomicF32>,
    gate: Arc<AtomicBool>,
    /// The preset last applied, so a change is applied once.
    applied: AtomicUsize,
    active_segment: Arc<AtomicUsize>,
    /// The gate input as a jack: a rising CV starts the envelope, a falling one releases it.
    trig: crate::modbus::GateJack,
}

impl Stages {
    fn new(modbus: Arc<ModBus>, audio_bus: &AudioBus, mixer_bus: &MixerBus) -> Stages {
        debug_assert!(PRESET_NAMES_STATIC.iter().zip(PRESETS.iter()).all(|(a, p)| *a == p.name));
        let (mix_level, ext_mix_level) = mixer_bus.register("Stages", &modbus);
        let trig = crate::modbus::GateJack::register(&modbus, "Stages: Trig");
        let s = Stages {
            controls: Arc::new(Controls::new(&SPECS, "Stages", &modbus)),
            outs: Arc::new(CvOuts::new(&OUTS).publishing("Stages", &modbus)),
            modbus,
            running: Arc::new(AtomicBool::new(false)),
            bus_out: audio_bus.register("Stages"),
            mix_level,
            ext_mix_level,
            value: Arc::new(AtomicF32::new(0.0)),
            gate: Arc::new(AtomicBool::new(false)),
            applied: AtomicUsize::new(usize::MAX),
            active_segment: Arc::new(AtomicUsize::new(0)),
            trig,
        };
        s.apply_preset(s.controls.choice(C_PRESET));
        s
    }

    /// Writes a preset's group onto the panel.
    fn apply_preset(&self, index: usize) {
        self.applied.store(index, Ordering::Relaxed);
        let p = &PRESETS[index.min(PRESETS.len() - 1)];
        if p.segments.is_empty() {
            return;
        }
        let c = &self.controls;
        c.set(C_SEGMENTS, (p.segments.len() - 1) as f32);
        c.set(C_TRIGGER, p.trigger as u8 as f32);
        for i in 0..MAX_SEGMENTS {
            let (t, l, s, q) = p.segments.get(i).copied().unwrap_or((RAMP, false, 0.5, 0.5));
            c.set(seg(i), t as f32);
            c.set(seg(i) + 1, l as u8 as f32);
            c.set(seg(i) + 2, s);
            c.set(seg(i) + 3, q);
        }
    }
}

impl Module for Stages {
    /// The board's picture: the chain of segments as a line over time (levels
    /// from the sliders, lengths from the pots), the playing one in the accent.
    fn model(&self, _view: &crate::apps::mi_kit::View) -> Option<crate::apps::mi_kit::Model> {
        let c = &self.controls;
        let n = c.choice(C_SEGMENTS).min(5) + 1;
        let mut widths = Vec::new();
        let mut levels = Vec::new();
        let mut kinds = Vec::new();
        for i in 0..n {
            let ty = c.choice(seg(i)).min(3);
            let (slider, pot) = (c.get(seg(i) + 2).clamp(0.0, 1.0), c.get(seg(i) + 3).clamp(0.0, 1.0));
            kinds.push(ty);
            levels.push(slider);
            widths.push(match ty { 0 | 3 => 0.3 + pot, 1 => 0.25, _ => 0.2 + pot * 0.8 });
        }
        let total: f32 = widths.iter().sum();
        let mut curve = vec![[0.0, 0.0]];
        let mut x = 0.0f32;
        let mut spans = Vec::new();
        let mut prev = 0.0f32;
        for i in 0..n {
            let x1 = x + widths[i] / total;
            match kinds[i] {
                0 | 3 => curve.push([x1, levels[i]]),
                _ => { curve.push([x, levels[i]]); curve.push([x1, levels[i]]); }
            }
            spans.push((x, x1));
            prev = levels[i];
            x = x1;
        }
        let _ = prev;
        let running = self.running.load(Ordering::Relaxed);
        let active = self.active_segment.load(Ordering::Relaxed).min(n - 1);
        let hi = if running { [spans[active].0, spans[active].1] } else { [-1.0, -1.0] };
        Some(crate::apps::mi_kit::Model {
            kind: 8,
            curve,
            hi,
            left: format!("{n} SEGMENT{}", if n == 1 { "" } else { "S" }),
            right: if running { format!("PLAYING {}", active + 1) } else { "STOPPED".into() },
            ..Default::default()
        })
    }
    fn graph_kind(&self) -> u8 {
        5
    }
    const NAME: &'static str = "Stages";
    // Warm grey faceplate with an amber trace.
    const PALETTE: [Rgb565; 4] = [Rgb565::new(4, 7, 6), Rgb565::new(28, 54, 26), Rgb565::new(31, 40, 6), Rgb565::new(15, 28, 14)];

    fn controls(&self) -> &Controls {
        &self.controls
    }

    fn kit_config(&self) -> KitConfig {
        KitConfig {
            app_id: "stages",
            layers: vec![Layer::Native(0, "GATE"), Layer::Controls, Layer::Moments],
            hero: vec![[seg(0) + 2, seg(0) + 3], [seg(1) + 2, seg(1) + 3], [seg(2) + 2, seg(2) + 3], [C_PRESET, C_SEGMENTS]],
            browse: Some(C_PRESET),
            routes: Routes { stick_x: Some(seg(0) + 2), stick_y: Some(seg(0) + 3), hand_l: Some(seg(1) + 2), hand_r: Some(seg(1) + 3) },
            throws: Vec::new(),
            midi_to_pads: false,
            own_expression: false,
        }
    }

    fn plays_notes(&self) -> bool {
        true
    }

    fn update(&mut self, keys: &Keys) {
        self.gate.store(!keys.held().is_empty(), Ordering::Relaxed);
        let preset = self.controls.choice(C_PRESET);
        if preset != self.applied.load(Ordering::Relaxed) {
            self.apply_preset(preset);
        }
    }

    fn processor(&mut self, _notes: Arc<NoteQueue>) -> Box<dyn AudioProcessor> {
        let block = unsafe { stages_block_size() } as usize;
        Box::new(StagesProcessor {
            handle: unsafe { stages_create() },
            handle_q: unsafe { qstages_create(0) },
            active: 0,
            from: 0,
            fade: 1.0,
            q_configured: None,
            controls: Arc::clone(&self.controls),
            modbus: Arc::clone(&self.modbus),
            outs: Arc::clone(&self.outs),
            running: Arc::clone(&self.running),
            gate: Arc::clone(&self.gate),
            bus_out: Arc::clone(&self.bus_out),
            mix_level: Arc::clone(&self.mix_level),
            ext_mix_level: Arc::clone(&self.ext_mix_level),
            value: Arc::clone(&self.value),
            active_segment: Arc::clone(&self.active_segment),
            trig: self.trig.clone(),
            bridge: RateBridge::new(unsafe { stages_sample_rate() }, block),
            configured: None,
            phase: 0.0,
            stereo: Vec::new(),
        })
    }

    fn moving(&self) -> String {
        self.outs.moving(&self.modbus)
    }

    fn line(&self, _keys: &Keys) -> String {
        if !self.running.load(Ordering::Relaxed) {
            return "stopped (F3 runs)".into();
        }
        let p = &PRESETS[self.controls.choice(C_PRESET).min(PRESETS.len() - 1)];
        format!("{}: {}", p.name, p.help)
    }

    fn meters(&self) -> Vec<(String, f32)> {
        vec![("value".into(), self.value.get().clamp(0.0, 1.0)), ("segment".into(), self.active_segment.load(Ordering::Relaxed) as f32 / 6.0)]
    }

    fn needs_background_audio(&self) -> bool {
        self.running.load(Ordering::Relaxed) && self.outs.any()
    }

    fn running(&self) -> Option<bool> {
        Some(self.running.load(Ordering::Relaxed))
    }

    fn toggle_running(&mut self) {
        self.running.fetch_xor(true, Ordering::Relaxed);
    }

    fn title(&self) -> String {
        PRESETS[self.controls.choice(C_PRESET).min(PRESETS.len() - 1)].name.to_string()
    }

    fn graph_history(&self) -> bool {
        true
    }

    fn hint(&self) -> &'static str {
        "PADS GATE \u{B7} \u{25C0}\u{25B6} DIAL \u{B7} \u{2191}\u{2193} PRESET \u{B7} R1 MENU"
    }
}

/// What the panel asks of qiemem's generator: a change is sent once.
#[derive(Clone, Copy, PartialEq)]
struct QConfig {
    advanced: bool,
    trig: bool,
    n: usize,
    types: [c_int; MAX_SEGMENTS],
    loops: [c_int; MAX_SEGMENTS],
    bipolar: [c_int; MAX_SEGMENTS],
    range: [c_int; MAX_SEGMENTS],
    scale: [c_int; MAX_SEGMENTS],
    reset: [c_int; MAX_SEGMENTS],
}

struct StagesProcessor {
    handle: *mut c_void,
    /// qiemem's generator, always alive (no allocation on a switch); 0 stock, 1 qiemem is the engine heard (`active`),
    /// `from` the one fading out while `fade` runs 0 to 1.
    handle_q: *mut c_void,
    active: usize,
    from: usize,
    fade: f32,
    q_configured: Option<QConfig>,
    controls: Arc<Controls>,
    modbus: Arc<ModBus>,
    outs: Arc<CvOuts>,
    running: Arc<AtomicBool>,
    gate: Arc<AtomicBool>,
    bus_out: Arc<Mutex<Vec<f32>>>,
    mix_level: Arc<AtomicF32>,
    ext_mix_level: Arc<AtomicF32>,
    value: Arc<AtomicF32>,
    active_segment: Arc<AtomicUsize>,
    trig: crate::modbus::GateJack,
    bridge: RateBridge,
    /// The group configuration last sent to the generator.
    configured: Option<(bool, usize, [c_int; MAX_SEGMENTS], [c_int; MAX_SEGMENTS])>,
    phase: f32,
    stereo: Vec<[f32; 2]>,
}

// The handle is only ever touched from the audio thread.
unsafe impl Send for StagesProcessor {}

impl Drop for StagesProcessor {
    fn drop(&mut self) {
        unsafe { stages_destroy(self.handle) };
        unsafe { qstages_destroy(self.handle_q) };
    }
}

impl StagesProcessor {
    /// Sends the panel's group to the generator when its shape changed.
    fn configure(&mut self) -> bool {
        let c = &self.controls;
        let n = (c.choice(C_SEGMENTS) + 1).min(MAX_SEGMENTS);
        let trig = c.choice(C_TRIGGER) != 0;
        let (mut types, mut loops) = ([0 as c_int; MAX_SEGMENTS], [0 as c_int; MAX_SEGMENTS]);
        for i in 0..MAX_SEGMENTS {
            types[i] = c.choice(seg(i)) as c_int;
            loops[i] = c.choice(seg(i) + 1) as c_int;
        }
        let now = (trig, n, types, loops);
        if self.configured.as_ref() != Some(&now) {
            unsafe { stages_configure(self.handle, trig as c_int, types.as_ptr(), loops.as_ptr(), n as c_int) };
            self.configured = Some(now);
        }
        // Audio rate if a single alt segment: the oscillator presets.
        n == 1 && types[0] == ALT as c_int
    }
}

impl StagesProcessor {
    /// Sends the panel's group to qiemem's generator when it changed; returns (audio rate single segment, bipolar).
    fn configure_q(&mut self) -> (bool, bool) {
        let c = &self.controls;
        let advanced = c.choice(C_QMODE) != 0;
        let n = (c.choice(C_SEGMENTS) + 1).min(MAX_SEGMENTS);
        let mut q = QConfig {
            advanced,
            trig: c.choice(C_TRIGGER) != 0,
            n,
            types: [0; MAX_SEGMENTS],
            loops: [0; MAX_SEGMENTS],
            bipolar: [0; MAX_SEGMENTS],
            range: [0; MAX_SEGMENTS],
            scale: [0; MAX_SEGMENTS],
            reset: [0; MAX_SEGMENTS],
        };
        for i in 0..MAX_SEGMENTS {
            let ty = c.choice(seg(i)) as c_int;
            q.types[i] = ty;
            q.loops[i] = c.choice(seg(i) + 1) as c_int;
            q.bipolar[i] = c.choice(qseg(i) + 1) as c_int;
            q.range[i] = c.choice(qseg(i)) as c_int;
            q.scale[i] = c.choice(qseg(i) + 2) as c_int;
            q.reset[i] = c.choice(qseg(i) + 3) as c_int;
            if ty == ALT as c_int && !advanced {
                // The stock "Alt" segment (the oscillators) is a looping audio-rate ramp in this firmware; its fourth type is the
                // Random segment of the advanced mode only.
                q.types[i] = RAMP as c_int;
                q.loops[i] = 1;
                q.range[i] = 3;
            }
        }
        if self.q_configured.as_ref() != Some(&q) {
            if self.q_configured.map(|o| o.advanced) != Some(advanced) {
                unsafe { qstages_set_mode(self.handle_q, advanced as c_int) };
            }
            unsafe { qstages_configure(self.handle_q, q.trig as c_int, q.types.as_ptr(), q.loops.as_ptr(), q.bipolar.as_ptr(), q.range.as_ptr(), q.scale.as_ptr(), q.reset.as_ptr(), n as c_int) };
            self.q_configured = Some(q);
        }
        let audio = n == 1 && q.types[0] == RAMP as c_int && q.loops[0] != 0 && q.range[0] == 3;
        (audio, q.bipolar[0] != 0)
    }
}

impl AudioProcessor for StagesProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        buffer.iter_mut().for_each(|s| *s = 0.0);
        let frames = buffer.len() / channels;
        if !self.running.load(Ordering::Relaxed) {
            if let Ok(mut bus) = self.bus_out.try_lock() {
                bus.clear();
                bus.resize(frames, 0.0);
            }
            return;
        }
        let firmware = self.controls.choice(C_FIRMWARE).min(FIRMWARES.len() - 1);
        if firmware != self.active {
            self.from = self.active;
            self.active = firmware;
            self.fade = 0.0;
        }
        let audio_stock = self.configure();
        let (audio_q, bipolar_q) = self.configure_q();
        let n = (self.controls.choice(C_SEGMENTS) + 1).min(MAX_SEGMENTS);
        for i in 0..n {
            let (slider, pot) = (self.controls.get(seg(i) + 2), self.controls.get(seg(i) + 3));
            unsafe { stages_set_segment(self.handle, i as c_int, slider, pot) };
            let cv = (self.controls.get(qseg(i) + 4) - 0.5) * 2.0;
            unsafe { qstages_set_segment(self.handle_q, i as c_int, slider, pot, cv) };
        }
        self.stereo.clear();
        self.stereo.resize(frames, [0.0; 2]);
        self.trig.poll();
        let gate = (self.gate.load(Ordering::Relaxed) || self.trig.gate()) as c_int;
        let handles = [self.handle, self.handle_q];
        let (active, from) = (self.active, self.from);
        let mut fade = self.fade;
        // Audio-rate output: a unipolar oscillator swings around the middle of 0..1; qiemem's bipolar one already does.
        let convert = |e: usize, v: f32| -> f32 {
            let audio = if e == 0 { audio_stock } else { audio_q };
            if !audio { v } else if e == 1 && bipolar_q { v } else { (v - 0.5) * 2.0 }
        };
        let audio = if fade < 1.0 { audio_stock || audio_q } else if active == 0 { audio_stock } else { audio_q };
        let (mut last_value, mut last_phase, mut last_segment) = (self.value.get(), self.phase, 0usize);
        self.bridge.process(&[], &mut self.stereo, sample_rate, |_, o| {
            let k = o.len().min(8);
            let mut value = [[0.0f32; 8]; 2];
            let mut phase = [[0.0f32; 8]; 2];
            let mut segment = [[0 as c_int; 8]; 2];
            let run = |e: usize, value: &mut [f32; 8], phase: &mut [f32; 8], segment: &mut [c_int; 8]| unsafe {
                if e == 0 {
                    stages_process(handles[0], gate, value.as_mut_ptr(), phase.as_mut_ptr(), segment.as_mut_ptr(), k as c_int);
                } else {
                    qstages_process(handles[1], gate, value.as_mut_ptr(), phase.as_mut_ptr(), segment.as_mut_ptr(), k as c_int);
                }
            };
            run(active, &mut value[active], &mut phase[active], &mut segment[active]);
            if fade < 1.0 && from != active {
                run(from, &mut value[from], &mut phase[from], &mut segment[from]);
            }
            for i in 0..k {
                let (v, raw) = if fade < 1.0 && from != active {
                    fade = (fade + 1.0 / FADE_TICKS).min(1.0);
                    // Equal power on what is heard, a plain blend on the control value and phase.
                    let (g_new, g_old) = ((fade * std::f32::consts::FRAC_PI_2).sin(), (fade * std::f32::consts::FRAC_PI_2).cos());
                    (convert(active, value[active][i]) * g_new + convert(from, value[from][i]) * g_old, value[active][i] * fade + value[from][i] * (1.0 - fade))
                } else {
                    fade = 1.0;
                    (convert(active, value[active][i]), value[active][i])
                };
                o[i] = [v, v];
                value[active][i] = raw;
            }
            last_value = value[active][k - 1];
            last_phase = phase[active][k - 1];
            last_segment = segment[active][k - 1].max(0) as usize;
        });
        self.fade = fade;
        self.value.set(last_value);
        self.phase = last_phase;
        self.active_segment.store(last_segment, Ordering::Relaxed);
        self.outs.send(&self.modbus, 0, last_value);
        self.outs.send(&self.modbus, 1, last_phase);

        if let Ok(mut bus) = self.bus_out.try_lock() {
            bus.clear();
            bus.extend(self.stereo.iter().map(|s| if audio { s[0] } else { 0.0 }));
        }
        if audio {
            let mix = (self.mix_level.get() + self.ext_mix_level.get()).clamp(0.0, 2.0) * 0.5;
            for (frame, s) in buffer.chunks_mut(channels).zip(self.stereo.iter()) {
                frame.fill(s[0] * mix);
            }
        }
    }
}

#[allow(dead_code)] // tests name it
pub type StagesApp = MiApp<Stages>;

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn crate::app::App> {
    let audio_bus: Arc<AudioBus> = ctx.get();
    let mixer: Arc<MixerBus> = ctx.get();
    Box::new(MiApp::new(Stages::new(ctx.get(), &audio_bus, &mixer), ctx.named("sensitivity"), ctx.named("nav_speed")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{App, Input};

    fn app() -> (StagesApp, Arc<ModBus>) {
        let modbus = Arc::new(ModBus::new());
        (MiApp::new(Stages::new(Arc::clone(&modbus), &AudioBus::new(), &MixerBus::new()), Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(1.0))), modbus)
    }

    /// Runs `seconds` of audio with the gate held for the first `hold` seconds
    /// and returns the generator's value after each 256-frame block.
    fn trace(a: &mut StagesApp, target: &Arc<AtomicF32>, seconds: f32, hold: f32) -> Vec<f32> {
        let mut p = a.audio_processor().unwrap();
        let mut out = Vec::new();
        let mut buf = vec![0.0f32; 256 * 2];
        let blocks = (seconds * 48_000.0 / 256.0) as usize;
        for b in 0..blocks {
            let t = b as f32 * 256.0 / 48_000.0;
            let pad = (t < hold).then_some(12);
            a.tick(&Input { grid: std::array::from_fn(|i| Some(i) == pad), ..Default::default() });
            p.process(&mut buf, 2, 48_000.0);
            out.push(target.get());
        }
        out
    }

    fn patch_value_to_probe(a: &mut StagesApp, modbus: &ModBus) {
        let mut guard = 0;
        while a.m.outs.app_label(modbus, 0) != "Probe" && guard < 20 {
            a.m.outs.step_app(modbus, 0, 1);
            guard += 1;
        }
    }

    fn set_preset(a: &mut StagesApp, name: &str) {
        let i = PRESETS.iter().position(|p| p.name == name).unwrap();
        a.m.controls.set(C_PRESET, i as f32);
        a.tick(&Input::default());
    }

    #[test]
    fn it_opens_stopped_and_silent() {
        let (mut a, _) = app();
        assert_eq!(a.running(), Some(false));
        let mut p = a.audio_processor().unwrap();
        let mut buf = vec![0.0f32; 1024];
        p.process(&mut buf, 2, 48_000.0);
        assert!(buf.iter().all(|s| *s == 0.0));
    }

    #[test]
    fn an_adsr_rises_holds_at_its_sustain_and_releases_when_the_gate_falls() {
        let (mut a, modbus) = app();
        // Probe: In has to exist before patching to it.
        let probe = modbus.register("Probe: In");
        set_preset(&mut a, "ADSR");
        patch_value_to_probe(&mut a, &modbus);
        a.toggle_running();
        let v = trace(&mut a, &probe, 6.0, 3.0);
        let peak = v.iter().cloned().fold(0.0f32, f32::max);
        let at = |s: f32| v[(s * 48_000.0 / 256.0) as usize];
        assert!(peak > 0.9, "the attack reaches the peak ({peak})");
        assert!((at(2.9) - 0.6).abs() < 0.08, "sustains at the S3 level, got {}", at(2.9));
        assert!(at(5.9) < 0.05, "released to zero, got {}", at(5.9));
    }

    #[test]
    fn a_free_lfo_runs_with_no_gate_and_swings() {
        let (mut a, modbus) = app();
        let probe = modbus.register("Probe: In");
        set_preset(&mut a, "Free LFO");
        a.m.controls.set(seg(0) + 2, 0.9); // fast
        patch_value_to_probe(&mut a, &modbus);
        a.toggle_running();
        let v = trace(&mut a, &probe, 3.0, 0.0);
        let (lo, hi) = v.iter().fold((f32::MAX, f32::MIN), |(l, h), x| (l.min(*x), h.max(*x)));
        assert!(hi - lo > 0.5, "swings: {lo}..{hi}");
    }

    #[test]
    fn a_pulse_generator_fires_on_the_gate_and_ends_by_itself() {
        let (mut a, modbus) = app();
        let probe = modbus.register("Probe: In");
        set_preset(&mut a, "Pulse");
        a.m.controls.set(seg(0) + 3, 0.2); // a short pulse
        patch_value_to_probe(&mut a, &modbus);
        a.toggle_running();
        let v = trace(&mut a, &probe, 5.0, 4.0);
        let early = v[..40].iter().cloned().fold(0.0f32, f32::max);
        assert!(early > 0.8, "fires when the gate rises ({early})");
        assert!(v[v.len() - 5] < 0.05, "back low although the gate is still held ({})", v[v.len() - 5]);
    }

    #[test]
    fn the_oscillator_preset_is_audio() {
        let (mut a, _) = app();
        set_preset(&mut a, "Oscillator");
        a.m.controls.set(seg(0) + 2, 0.6);
        a.toggle_running();
        let mut p = a.audio_processor().unwrap();
        let mut buf = vec![0.0f32; 4800 * 2];
        p.process(&mut buf, 2, 48_000.0);
        p.process(&mut buf, 2, 48_000.0);
        let rms = (buf.iter().map(|v| v * v).sum::<f32>() / buf.len() as f32).sqrt();
        assert!(rms > 0.05 && buf.iter().all(|v| v.is_finite() && v.abs() < 2.0), "audio comes out ({rms})");
    }

    #[test]
    fn every_preset_runs_without_blowing_up() {
        for p in PRESETS.iter().skip(1) {
            let (mut a, modbus) = app();
            let probe = modbus.register("Probe: In");
            set_preset(&mut a, p.name);
            patch_value_to_probe(&mut a, &modbus);
            a.toggle_running();
            let v = trace(&mut a, &probe, 2.0, 1.0);
            let bad = v.iter().position(|x| !(x.is_finite() && x.abs() < 4.0));
            assert!(bad.is_none(), "{}: finite and bounded, but block {:?} read {:?}", p.name, bad, bad.map(|i| v[i]));
        }
    }

    #[test]
    fn its_sliders_are_mod_inputs() {
        let (_a, modbus) = app();
        for name in ["Stages: S1 Slider", "Stages: S6 Pot", "Mixer: Stages Level"] {
            assert!(modbus.index_of(name).is_some(), "{name}");
        }
    }
}

#[cfg(test)]
mod jack_tests {
    use super::*;
    use crate::app::App;

    #[test]
    fn trig_is_a_gate_input_that_runs_the_adsr() {
        let modbus = Arc::new(ModBus::new());
        let mut a: StagesApp = MiApp::new(Stages::new(Arc::clone(&modbus), &AudioBus::new(), &MixerBus::new()), Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(1.0)));
        a.toggle_running();
        let mut p = a.audio_processor().unwrap();
        let mut buf = vec![0.0f32; 256 * 2];
        let mut peak = |p: &mut Box<dyn AudioProcessor>, blocks: usize| {
            let mut m = 0.0f32;
            for _ in 0..blocks {
                p.process(&mut buf, 2, 48_000.0);
                m = m.max(a.m.value.get());
            }
            m
        };
        assert!(peak(&mut p, 40) < 0.01, "idle with no gate");
        modbus.cv_write("Stages: Trig", 1.0);
        let rose = peak(&mut p, 400);
        assert!(rose > 0.9, "a high Trig attacks the envelope ({rose})");
        modbus.cv_write("Stages: Trig", 0.0);
        peak(&mut p, 600);
        assert!(a.m.value.get() < 0.05, "and falling releases it ({})", a.m.value.get());
    }
}

#[cfg(test)]
mod qiemem_tests {
    use super::*;
    use crate::app::{App, Input};

    fn app() -> (StagesApp, Arc<ModBus>) {
        let modbus = Arc::new(ModBus::new());
        (MiApp::new(Stages::new(Arc::clone(&modbus), &AudioBus::new(), &MixerBus::new()), Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(1.0))), modbus)
    }

    fn run(a: &mut StagesApp, blocks: usize, hold: usize) -> Vec<f32> {
        let mut p = a.audio_processor().unwrap();
        let mut buf = vec![0.0f32; 256 * 2];
        let mut out = Vec::new();
        for b in 0..blocks {
            a.tick(&Input { grid: std::array::from_fn(|i| i == 12 && b < hold), ..Default::default() });
            p.process(&mut buf, 2, 48_000.0);
            out.push(a.m.value.get());
        }
        out
    }

    #[test]
    fn the_firmware_choice_lists_stock_and_qiemem_and_is_saved() {
        assert_eq!(FIRMWARES, ["Stock", "qiemem"]);
        let (mut a, _) = app();
        let rows = a.slint_rows();
        assert!(rows.iter().any(|(l, v, g)| !g && l == "Firmware" && v == "Stock"));
        a.m.controls.set(C_FIRMWARE, 1.0);
        let params = a.instance_params();
        let (mut b, _) = app();
        b.restore_params(&params);
        assert_eq!(b.m.controls.choice(C_FIRMWARE), 1);
    }

    #[test]
    fn a_bipolar_lfo_swings_through_zero_only_on_qiemem() {
        let (mut a, _) = app();
        a.m.controls.set(C_PRESET, 4.0); // Free LFO
        a.tick(&Input::default());
        a.m.controls.set(seg(0) + 2, 0.8);
        a.m.controls.set(C_FIRMWARE, 1.0);
        a.m.controls.set(qseg(0) + 1, 1.0); // Bipolar
        a.toggle_running();
        let v = run(&mut a, 600, 0);
        let lo = v[200..].iter().cloned().fold(f32::MAX, f32::min);
        let hi = v[200..].iter().cloned().fold(f32::MIN, f32::max);
        assert!(lo < -0.3 && hi > 0.3, "bipolar swing {lo}..{hi}");
        let (mut s, _) = app();
        s.m.controls.set(C_PRESET, 4.0);
        s.tick(&Input::default());
        s.m.controls.set(seg(0) + 2, 0.8);
        s.m.controls.set(qseg(0) + 1, 1.0); // ignored by the stock firmware
        s.toggle_running();
        let v = run(&mut s, 600, 0);
        assert!(v[200..].iter().all(|x| *x >= -0.01), "stock stays unipolar");
    }

    #[test]
    fn the_random_segment_exists_only_in_advanced_mode() {
        let rnd = |mode: f32| {
            let (mut a, _) = app();
            a.m.controls.set(C_FIRMWARE, 1.0);
            a.m.controls.set(C_QMODE, mode);
            a.m.controls.set(C_SEGMENTS, 0.0);
            a.m.controls.set(C_TRIGGER, 0.0);
            a.m.controls.set(seg(0), 3.0);
            a.m.controls.set(seg(0) + 1, 1.0);
            a.m.controls.set(seg(0) + 2, 1.0);
            a.toggle_running();
            run(&mut a, 1500, 0)
        };
        let span = |v: &[f32]| v.iter().cloned().fold(f32::MIN, f32::max) - v.iter().cloned().fold(f32::MAX, f32::min);
        let adv = rnd(1.0);
        assert!(span(&adv[100..]) > 0.05, "a random LFO wanders in the advanced mode ({:?})", &adv[100..110]);
        let basic = rnd(0.0);
        assert!(basic.iter().all(|v| v.is_finite()) && span(&basic[300..]) > 0.5, "the basic mode's fourth type is the audio-rate oscillator, which swings fast");
    }

    #[test]
    fn switching_firmware_crossfades_and_never_jumps() {
        let (mut a, _) = app();
        a.m.controls.set(C_PRESET, 6.0); // Oscillator (audio)
        a.tick(&Input::default());
        a.m.controls.set(seg(0) + 2, 0.6);
        a.toggle_running();
        let mut p = a.audio_processor().unwrap();
        let mut buf = vec![0.0f32; 256 * 2];
        for _ in 0..20 { p.process(&mut buf, 2, 48_000.0); }
        a.m.controls.set(C_FIRMWARE, 1.0);
        let mut worst = 0.0f32;
        let mut last = buf[buf.len() - 2];
        for _ in 0..30 {
            p.process(&mut buf, 2, 48_000.0);
            for f in buf.chunks(2) {
                worst = worst.max((f[0] - last).abs());
                last = f[0];
                assert!(f[0].is_finite());
            }
        }
        assert!(worst < 1.0, "no step larger than one full swing: {worst}");
    }

    /// The golden test: tools/golden/qstages_ref.cc drives qstages::SegmentGenerator the way the firmware does, with no bridge.
    /// The bridge (and its slider/CV pre-processing, which is the identity in these cases) must agree on every sample.
    #[test]
    fn qiemem_matches_the_cpp_reference_sample_for_sample() {
        let text = include_str!("../../tests/golden/qstages.out");
        let mut n = 0;
        for l in text.lines().filter(|l| !l.trim().is_empty()) {
            let (a, b) = l.split_once('|').unwrap();
            let a: Vec<i64> = a.split_whitespace().map(|x| x.parse().unwrap()).collect();
            let mut b = b.split_whitespace();
            let (mn_w, mx_w) = (b.next().unwrap().parse::<i32>().unwrap(), b.next().unwrap().parse::<i32>().unwrap());
            let hash_w = u64::from_str_radix(b.next().unwrap(), 16).unwrap();
            let (advanced, trig, count) = (a[0], a[1], a[2] as usize);
            let seg_of = |i: usize, k: usize| a[3 + i * 9 + k];
            let tail = 3 + count * 9;
            let (period, width, blocks) = (a[tail], a[tail + 1], a[tail + 2]);
            let (mut types, mut loops, mut bip, mut range, mut scale, mut reset) = ([0 as c_int; 8], [0 as c_int; 8], [0 as c_int; 8], [0 as c_int; 8], [0 as c_int; 8], [0 as c_int; 8]);
            for i in 0..count {
                types[i] = seg_of(i, 0) as c_int;
                loops[i] = seg_of(i, 1) as c_int;
                bip[i] = seg_of(i, 2) as c_int;
                range[i] = seg_of(i, 3) as c_int;
                scale[i] = seg_of(i, 4) as c_int;
                reset[i] = seg_of(i, 5) as c_int;
            }
            unsafe { qstages_seed(1) };
            let h = unsafe { qstages_create(advanced as c_int) };
            unsafe { qstages_configure(h, trig as c_int, types.as_ptr(), loops.as_ptr(), bip.as_ptr(), range.as_ptr(), scale.as_ptr(), reset.as_ptr(), count as c_int) };
            for i in 0..count {
                unsafe { qstages_set_segment(h, i as c_int, seg_of(i, 6) as f32 / 1000.0, seg_of(i, 7) as f32 / 1000.0, seg_of(i, 8) as f32 / 1000.0) };
            }
            let (mut hash, mut mn, mut mx) = (1469598103934665603u64, f32::MAX, f32::MIN);
            for blk in 0..blocks {
                let mut value = [0.0f32; 8];
                let (mut phase, mut segment) = ([0.0f32; 8], [0 as c_int; 8]);
                // The reference feeds the gate sample by sample from one running counter; the bridge takes one gate level per block.
                // These cases use a period and width that are multiples of 8, so every block sees a constant gate.
                let gate = (blk * 8) % period.max(1) < width && period > 0;
                unsafe { qstages_process(h, gate as c_int, value.as_mut_ptr(), phase.as_mut_ptr(), segment.as_mut_ptr(), 8) };
                for v in value {
                    for byte in v.to_bits().to_le_bytes() {
                        hash ^= byte as u64;
                        hash = hash.wrapping_mul(1099511628211);
                    }
                    mn = mn.min(v);
                    mx = mx.max(v);
                }
            }
            unsafe { qstages_destroy(h) };
            assert_eq!(((mn * 10000.0).round() as i32, (mx * 10000.0).round() as i32, hash), (mn_w, mx_w, hash_w), "case {a:?}");
            n += 1;
        }
        assert_eq!(n, 14);
    }
}
