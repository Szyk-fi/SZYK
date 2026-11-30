//! Tides: the real Mutable Instruments Tides (2018) tidal modulator
//! (vendor/eurorack/tides2, MIT, (c) Emilie Gillet), running its own C++
//! poly slope generator through vendor/bridge/tides_bridge.cc.
//!
//! Tides makes four related slopes at once: envelopes (AD, AR) or a
//! looping LFO/oscillator, shaped by SHAPE, SLOPE and SMOOTHNESS, with
//! SHIFT spreading the four outputs apart -- as gates, amplitudes,
//! phases, or frequency ratios depending on the output mode. Slow and
//! medium ranges are modulation; the audio range is an oscillator.
//!
//! The pads are its V/OCT and TRIG inputs: a pad opens the gate (firing
//! the AD/AR envelopes) and transposes it from C3, so in the audio range
//! they play it as a voice. Each output can be patched to any app's
//! modulation input (looping slopes swing both ways around the knob,
//! envelopes push one way), and output 1 is its audio in the audio
//! range. F3 starts and stops it; it opens stopped.

use super::mi_kit::{semitones, CvOuts, Controls, Keys, MiApp, Module, NoteQueue, Spec};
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
    fn tides_max_block() -> c_int;
    fn tides_create() -> *mut c_void;
    fn tides_destroy(h: *mut c_void);
    #[allow(clippy::too_many_arguments)]
    fn tides_render(
        h: *mut c_void,
        ramp_mode: c_int,
        output_mode: c_int,
        range: c_int,
        frequency: f32,
        slope: f32,
        shape: f32,
        smoothness: f32,
        shift: f32,
        gate: c_int,
        out: *mut f32,
        n: c_int,
    );
}

const RAMP_MODES: [&str; 3] = ["AD", "Looping", "AR"];
const OUTPUT_MODES: [&str; 4] = ["Gates", "Amplitudes", "Phases", "Ratios"];
const RANGES: [&str; 3] = ["Slow", "Medium", "Audio"];
/// Each range's root frequency, as tides2/tides.cc's kRoot.
const ROOT_HZ: [f32; 3] = [0.125, 2.0, 130.81];

const C_FREQUENCY: usize = 0;
const C_SHAPE: usize = 1;
const C_SLOPE: usize = 2;
const C_SMOOTHNESS: usize = 3;
const C_SHIFT: usize = 4;
const C_RAMP: usize = 5;
const C_OUTPUT: usize = 6;
const C_RANGE: usize = 7;

static SPECS: [Spec; 8] = [
    // The FREQUENCY knob's own span (tides2/cv_reader.cc: 96 * pot - 48).
    Spec::range("Frequency", -48.0, 48.0, 0.0, semitones),
    Spec::knob("Shape", 0.5),
    Spec::knob("Slope", 0.5),
    Spec::knob("Smoothness", 0.5),
    Spec::knob("Shift", 0.6),
    Spec::switch("Ramp", &RAMP_MODES, 1),
    Spec::switch("Outputs", &OUTPUT_MODES, 2),
    Spec::switch("Range", &RANGES, 1),
];

/// A fresh app for the slide's tests.
#[cfg(test)]
pub fn slide_test_app() -> TidesApp {
    let modbus = Arc::new(ModBus::new());
    MiApp::new(Tides::new(modbus, &AudioBus::new(), &MixerBus::new()), Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(1.0)))
}

/// The name of control `i` (the slide's tests check their indices against it).
#[cfg(test)]
pub fn control_name(i: usize) -> &'static str {
    SPECS[i].name
}

const OUTS: [&str; 4] = ["Out 1", "Out 2", "Out 3", "Out 4"];

pub struct Tides {
    controls: Arc<Controls>,
    modbus: Arc<ModBus>,
    outs: Arc<CvOuts>,
    running: Arc<AtomicBool>,
    bus_out: Arc<Mutex<Vec<f32>>>,
    mix_level: Arc<AtomicF32>,
    ext_mix_level: Arc<AtomicF32>,
    levels: Arc<[AtomicF32; 4]>,
    /// V/Oct (its frequency), Trig (its gate) and Level (the audio range's amplitude).
    jacks: crate::modbus::ModuleJacks,
}

impl Tides {
    fn new(modbus: Arc<ModBus>, audio_bus: &AudioBus, mixer_bus: &MixerBus) -> Tides {
        let (mix_level, ext_mix_level) = mixer_bus.register("Tides", &modbus);
        let modbus_for_jacks = Arc::clone(&modbus);
        Tides {
            controls: Arc::new(Controls::new(&SPECS, "Tides", &modbus)),
            outs: Arc::new(CvOuts::new(&OUTS).publishing("Tides", &modbus)),
            modbus,
            running: Arc::new(AtomicBool::new(false)),
            bus_out: audio_bus.register("Tides"),
            mix_level,
            ext_mix_level,
            levels: Arc::new(std::array::from_fn(|_| AtomicF32::new(0.0))),
            jacks: crate::modbus::ModuleJacks::register(&modbus_for_jacks, "Tides", crate::modbus::jack::ALL),
        }
    }
}

impl Module for Tides {
    /// The board's picture: one ramp-and-fall shape, two cycles, drawn from
    /// SLOPE (where the peak sits), SHAPE (how it curves) and SMOOTHNESS.
    fn model(&self, _view: &crate::apps::mi_kit::View) -> Option<crate::apps::mi_kit::Model> {
        let c = &self.controls;
        let p = c.get(C_SLOPE).clamp(0.03, 0.97);
        let shape = c.get(C_SHAPE).clamp(0.0, 1.0);
        let (k1, k2) = (0.35 + shape * 0.6, 2.2 - shape * 0.6);
        const N: usize = 240;
        let raw: Vec<f32> = (0..N)
            .map(|i| {
                let u = i as f32 / (N - 1) as f32 * 2.0;
                let t = if u >= 2.0 { 0.0 } else { u % 1.0 };
                if t < p { (t / p).powf(k1) } else { (1.0 - (t - p) / (1.0 - p)).powf(k2) }
            })
            .collect();
        // SMOOTHNESS rounds the corners (a moving average).
        let w = (c.get(C_SMOOTHNESS) * 14.0) as usize;
        let curve = (0..N)
            .map(|i| {
                let (a, b) = (i.saturating_sub(w), (i + w).min(N - 1));
                let y = raw[a..=b].iter().sum::<f32>() / (b - a + 1) as f32;
                [i as f32 / (N - 1) as f32, y]
            })
            .collect();
        Some(crate::apps::mi_kit::Model { kind: 9, curve, hi: [-1.0, -1.0], left: format!("RATE {}", c.text(C_FREQUENCY).to_uppercase()), right: "2 CYCLES".into(), ..Default::default() })
    }
    fn graph_kind(&self) -> u8 {
        4
    }
    fn selector(&self) -> (Vec<u32>, i32) {
        (vec![0x2ee66b,0xffa21f,0xff4a3a], self.controls.choice(C_RAMP).min(2) as i32)
    }
    const NAME: &'static str = "Tides";
    // Sea blue and foam.
    const PALETTE: [Rgb565; 4] = [Rgb565::new(1, 6, 9), Rgb565::new(24, 58, 30), Rgb565::new(6, 46, 28), Rgb565::new(8, 26, 18)];

    fn controls(&self) -> &Controls {
        &self.controls
    }

    fn slide(&self) -> Option<&'static crate::ui_kit::slide_kit::SlideSpec> {
        Some(&super::tides_slide::SPEC)
    }

    fn kit_config(&self) -> KitConfig {
        KitConfig {
            app_id: "tides",
            layers: vec![Layer::Native(0, "KEYS"), Layer::Controls, Layer::Moments],
            hero: vec![[C_FREQUENCY, C_SHAPE], [C_SLOPE, C_SMOOTHNESS], [C_SHIFT, C_RAMP], [C_OUTPUT, C_RANGE]],
            browse: Some(C_RAMP),
            routes: Routes { stick_x: Some(C_SHAPE), stick_y: Some(C_SLOPE), hand_l: Some(C_SMOOTHNESS), hand_r: Some(C_SHIFT) },
            throws: Vec::new(),
            midi_to_pads: false,
            own_expression: false,
        }
    }

    fn processor(&mut self, notes: Arc<NoteQueue>) -> Box<dyn AudioProcessor> {
        Box::new(TidesProcessor {
            handle: unsafe { tides_create() },
            controls: Arc::clone(&self.controls),
            modbus: Arc::clone(&self.modbus),
            outs: Arc::clone(&self.outs),
            notes,
            running: Arc::clone(&self.running),
            bus_out: Arc::clone(&self.bus_out),
            mix_level: Arc::clone(&self.mix_level),
            ext_mix_level: Arc::clone(&self.ext_mix_level),
            levels: Arc::clone(&self.levels),
            jacks: self.jacks.clone(),
            held: Vec::with_capacity(16),
            note: 48,
            block: (unsafe { tides_max_block() } as usize).min(64),
            mono: Vec::new(),
        })
    }

    fn moving(&self) -> String {
        self.outs.moving(&self.modbus)
    }

    fn line(&self, keys: &Keys) -> String {
        if !self.running.load(Ordering::Relaxed) {
            return "stopped (F3 runs)".into();
        }
        match keys.held().last() {
            Some(&n) => crate::util::note_name(n as i32),
            None => "running".into(),
        }
    }

    fn meters(&self) -> Vec<(String, f32)> {
        OUTS.iter().zip(self.levels.iter()).map(|(n, v)| (n.to_string(), v.get())).collect()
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
        format!("{} · {}", RAMP_MODES[self.controls.choice(C_RAMP).min(2)], RANGES[self.controls.choice(C_RANGE).min(2)])
    }

    fn graph_history(&self) -> bool {
        true
    }

    fn hint(&self) -> &'static str {
        "PADS TRIG + PITCH \u{B7} \u{25C0}\u{25B6} DIAL \u{B7} \u{2191}\u{2193} RAMP MODE \u{B7} R1 MENU"
    }
}

struct TidesProcessor {
    handle: *mut c_void,
    controls: Arc<Controls>,
    modbus: Arc<ModBus>,
    outs: Arc<CvOuts>,
    notes: Arc<NoteQueue>,
    running: Arc<AtomicBool>,
    bus_out: Arc<Mutex<Vec<f32>>>,
    mix_level: Arc<AtomicF32>,
    ext_mix_level: Arc<AtomicF32>,
    levels: Arc<[AtomicF32; 4]>,
    jacks: crate::modbus::ModuleJacks,
    held: Vec<u8>,
    note: u8,
    block: usize,
    mono: Vec<f32>,
}

// The handle is only ever touched from the audio thread.
unsafe impl Send for TidesProcessor {}

impl Drop for TidesProcessor {
    fn drop(&mut self) {
        unsafe { tides_destroy(self.handle) };
    }
}

impl AudioProcessor for TidesProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        buffer.iter_mut().for_each(|s| *s = 0.0);
        let frames = buffer.len() / channels;
        while let Some(e) = self.notes.pop() {
            self.held.retain(|&n| n != e.note);
            if e.velocity > 0 && self.held.len() < 16 {
                self.held.push(e.note);
            }
        }
        if let Some(&n) = self.held.last() {
            self.note = n;
        }
        if !self.running.load(Ordering::Relaxed) {
            if let Ok(mut bus) = self.bus_out.try_lock() {
                bus.clear();
                bus.resize(frames, 0.0);
            }
            return;
        }

        let c = &self.controls;
        let ramp = c.choice(C_RAMP) as c_int;
        let output = c.choice(C_OUTPUT) as c_int;
        let range = c.choice(C_RANGE).min(2);
        // V/OCT from the pads: the held note transposes from C3.
        self.jacks.poll_trig();
        let transpose = c.get(C_FREQUENCY) + (self.note as f32 - 48.0) + self.jacks.semitones();
        let frequency = ROOT_HZ[range] * 2f32.powf(transpose / 12.0) / sample_rate;
        let gate = !self.held.is_empty() || self.jacks.gate();
        let looping = ramp == 1;

        self.mono.clear();
        self.mono.resize(frames, 0.0);
        let mut out = [0.0f32; 64 * 4];
        let mut last = [0.0f32; 4];
        let mut done = 0;
        while done < frames {
            let n = (frames - done).min(self.block);
            unsafe {
                tides_render(self.handle, ramp, output, (range == 2) as c_int, frequency, c.get(C_SLOPE), c.get(C_SHAPE), c.get(C_SMOOTHNESS), c.get(C_SHIFT), gate as c_int, out.as_mut_ptr(), n as c_int);
            }
            for k in 0..n {
                // The firmware's DACs swing +-5 V when looping, 0..8 V
                // otherwise (PolySlopeGenerator::Scale).
                self.mono[done + k] = if looping { out[k * 4] / 5.0 } else { out[k * 4] / 8.0 };
            }
            last.copy_from_slice(&out[(n - 1) * 4..n * 4]);
            done += n;
        }

        for i in 0..4 {
            let v = if looping { last[i] / 10.0 } else { last[i] / 8.0 };
            self.levels[i].set(if looping { v * 2.0 } else { v });
            self.outs.send(&self.modbus, i, v);
        }

        let audio = range == 2;
        self.jacks.apply_level(&mut self.mono, 1);
        if let Ok(mut bus) = self.bus_out.try_lock() {
            bus.clear();
            bus.extend(self.mono.iter().map(|s| if audio { *s } else { 0.0 }));
        }
        if audio {
            let mix = (self.mix_level.get() + self.ext_mix_level.get()).clamp(0.0, 2.0) * 0.5;
            for (frame, s) in buffer.chunks_mut(channels).zip(self.mono.iter()) {
                for o in frame.iter_mut() {
                    *o = s * mix;
                }
            }
        }
    }
}

#[allow(dead_code)] // tests name it
pub type TidesApp = MiApp<Tides>;

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn crate::app::App> {
    let audio_bus: Arc<AudioBus> = ctx.get();
    let mixer: Arc<MixerBus> = ctx.get();
    Box::new(MiApp::new(Tides::new(ctx.get(), &audio_bus, &mixer), ctx.named("sensitivity"), ctx.named("nav_speed")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{App, Input};

    fn app() -> (TidesApp, Arc<ModBus>) {
        let modbus = Arc::new(ModBus::new());
        (MiApp::new(Tides::new(Arc::clone(&modbus), &AudioBus::new(), &MixerBus::new()), Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(1.0))), modbus)
    }

    #[test]
    fn it_opens_stopped_and_silent() {
        let (mut a, _) = app();
        assert_eq!(a.running(), Some(false));
        a.m.controls.set(C_RANGE, 2.0);
        let mut p = a.audio_processor().unwrap();
        let mut buf = vec![0.0f32; 1024];
        p.process(&mut buf, 2, 48_000.0);
        assert!(buf.iter().all(|s| *s == 0.0));
    }

    #[test]
    fn the_lfo_sweeps_a_patched_input_both_ways() {
        let (mut a, modbus) = app();
        let target = modbus.register("Voltage: Filter Cutoff");
        for _ in 0..4 {
            if a.m.outs.app_label(&modbus, 0) != "Voltage" {
                a.m.outs.step_app(&modbus, 0, 1);
            }
        }
        a.m.controls.set(C_FREQUENCY, 24.0); // 8 Hz in the medium range
        a.toggle_running();
        let mut p = a.audio_processor().unwrap();
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        let mut buf = vec![0.0f32; 256 * 2];
        for _ in 0..200 {
            p.process(&mut buf, 2, 48_000.0);
            lo = lo.min(target.get());
            hi = hi.max(target.get());
        }
        assert!(lo < -0.2 && hi > 0.2, "swings around the knob: {lo}..{hi}");
    }

    #[test]
    fn in_the_audio_range_a_pad_plays_its_pitch() {
        let (mut a, _) = app();
        a.m.controls.set(C_RANGE, 2.0);
        a.toggle_running();
        let mut p = a.audio_processor().unwrap();
        // The pad an octave up from the bottom-left (rank 12 = C4).
        let pad = crate::app::play_kit::rank_pad(12);
        a.tick(&Input { grid: std::array::from_fn(|i| i == pad), ..Default::default() });
        let mut buf = vec![0.0f32; 4800 * 2];
        p.process(&mut buf, 2, 48_000.0);
        p.process(&mut buf, 2, 48_000.0);
        let crossings = buf.chunks(2).collect::<Vec<_>>().windows(2).filter(|w| w[0][0] < 0.0 && w[1][0] >= 0.0).count();
        // C4 is 261.6 Hz: about 26 cycles in 0.1 s.
        assert!((23..=29).contains(&crossings), "{crossings} cycles");
    }
}

#[cfg(test)]
mod jack_tests {
    use super::*;
    use crate::app::{App, Input};
    use crate::modbus::jack_test_util::{fundamental, render, rms};

    fn audio() -> (TidesApp, Arc<ModBus>) {
        let modbus = Arc::new(ModBus::new());
        let mut a = MiApp::new(Tides::new(Arc::clone(&modbus), &AudioBus::new(), &MixerBus::new()), Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(1.0)));
        a.m.controls.set(C_RANGE, 2.0);
        a.toggle_running();
        (a, modbus)
    }

    #[test]
    fn v_oct_tunes_the_oscillator_and_level_is_its_vca() {
        let pitch_with = |volts: f32| {
            let (mut a, bus) = audio();
            let mut p = a.audio_processor().unwrap();
            bus.cv_write("Tides: V/Oct", volts);
            render(&mut p, 10);
            fundamental(&render(&mut p, 40))
        };
        let (base, up) = (pitch_with(0.0), pitch_with(0.2));
        assert!((up / base - 2.0).abs() < 0.1, "+1 V is an octave: {base} -> {up}");
        let (mut a, bus) = audio();
        let mut p = a.audio_processor().unwrap();
        let open = rms(&render(&mut p, 20));
        bus.cv_write("Tides: Level", 0.0);
        let shut = rms(&render(&mut p, 20)[6000..]);
        assert!(open > 0.01 && shut < open * 0.02, "Level 0 closes it ({shut} vs {open})");
    }

    #[test]
    fn trig_is_a_gate_exactly_like_a_pad() {
        // The slow AD envelope's first output over time, with the gate from nothing, a pad, or the Trig jack.
        let trace = |how: u8| {
            let (mut a, bus) = audio();
            a.m.controls.set(C_RANGE, 0.0);
            a.m.controls.set(C_RAMP, 0.0);
            let probe = bus.register("Probe: In");
            for _ in 0..4 {
                if a.m.outs.app_label(&bus, 0) != "Probe" {
                    a.m.outs.step_app(&bus, 0, 1);
                }
            }
            let mut p = a.audio_processor().unwrap();
            let mut out = Vec::new();
            for b in 0..120 {
                if b == 10 {
                    match how {
                        1 => a.tick(&Input { grid: std::array::from_fn(|i| i == crate::app::play_kit::rank_pad(0)), ..Default::default() }),
                        2 => bus.cv_write("Tides: Trig", 1.0),
                        _ => {}
                    }
                }
                render(&mut p, 1);
                out.push(probe.get());
            }
            out
        };
        let (none, pad, jack) = (trace(0), trace(1), trace(2));
        let apart = |x: &[f32], y: &[f32]| x.iter().zip(y.iter()).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
        assert!(apart(&none, &pad) > 0.05, "a gate changes the envelope ({})", apart(&none, &pad));
        let diff = pad.iter().zip(jack.iter()).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
        assert!(diff < 0.02, "the Trig jack fires the same envelope as the pad (max difference {diff})");
    }
}
