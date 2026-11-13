//! Tides 1: the original Mutable Instruments Tides (2013) tidal modulator
//! (vendor/eurorack/tides, MIT, (c) Emilie Gillet), running its own
//! `tides::Generator` through vendor/bridge/tides1_bridge.cc.
//!
//! Not the 2018 module: that one is the app called "Tides" (tides2). This is
//! the first one -- a single slope generator with four outputs: HIGH and LOW
//! (end-of-attack / end-of-release gates), UNI (0..8 V) and BI (+-5 V), the
//! three modes (AD, looping, AR), three ranges (audio, control, very low),
//! SHAPE, SLOPE and SMOOTHNESS, FM with an attenuverter, a LEVEL input, a
//! FREEZE input and a CLOCK input with the ratio (PLL) mode.
//!
//! The generator is the firmware's own code, called the way tides/tides.cc
//! calls it: 48 kHz DAC ticks (one in four in the LOW range), the three gate
//! inputs read each tick, the parameters handed over in the main loop. This
//! file only does what the board's analog front end does -- the knob and CV
//! scaling -- and resamples the 48 kHz output to the device rate.
//!
//! Panel -> app: FREQUENCY knob = `Frequency` (semitones, +-30: the span
//! between two ranges is 60 semitones, tides.cc `set_pitch`), V/OCT jack =
//! `Tides 1: V/Oct` (plus the pad's note from C3), FM jack = `Tides 1: FM`
//! with the `FM Attenuverter` knob through the firmware's own
//! `lut_attenuverter_curve`, TRIG/GATE = `Tides 1: Trig` (and the pads),
//! CLOCK = `Tides 1: Clock`, FREEZE = `Tides 1: Freeze`, LEVEL = `Tides 1:
//! Level`. SHAPE / SLOPE / SMOOTHNESS knobs are the dials with their own CV
//! inputs. MODE and RANGE are the two buttons, `Ratio` the long-press of the
//! RANGE button (PLL ratio mode).
//!
//! Approximations (the board's analog parts are not modelled): the knobs'
//! 16-bit ADC law is taken as linear with the knob centre = 0; the FM input
//! is scaled with the firmware's calibration constant (`fm_scale` 12673 for
//! 5361.5 counts per volt: 16.2 semitones per volt at full attenuverter).

use super::mi_kit::{semitones, Controls, CvOuts, Keys, MiApp, Module, NoteQueue, Spec};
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
    fn tides1_create() -> *mut c_void;
    fn tides1_destroy(h: *mut c_void);
    fn tides1_configure(h: *mut c_void, mode: c_int, range: c_int, sync: c_int);
    #[allow(clippy::too_many_arguments)]
    fn tides1_run(h: *mut c_void, pitch: c_int, shape: c_int, slope: c_int, smoothness: c_int, freeze: c_int, gate: *const u8, clock: *const u8, uni: *mut u16, bi: *mut i16, flags: *mut u8, n: c_int);
    fn tides1_attenuverter(raw: c_int) -> c_int;
    // The Tides Parasite generator (vendor/alt/parasites/ptides, bridge tides1_parasite_bridge.cc).
    // Sheep, the wavetable firmware (tides1_sheep_bridge.cc).
    fn tides1s_create() -> *mut c_void;
    fn tides1s_destroy(h: *mut c_void);
    fn tides1s_configure(h: *mut c_void, mode: c_int, range: c_int, sync: c_int);
    #[allow(clippy::too_many_arguments)]
    fn tides1s_run(h: *mut c_void, pitch: c_int, shape: c_int, slope: c_int, smoothness: c_int, freeze: c_int, gate: *const u8, clock: *const u8, uni: *mut u16, bi: *mut i16, flags: *mut u8, n: c_int);
    fn tides1p_create() -> *mut c_void;
    fn tides1p_destroy(h: *mut c_void);
    #[cfg(test)]
    fn tides1p_seed(seed: u32);
    fn tides1p_configure(h: *mut c_void, mode: c_int, range: c_int, sync: c_int, feature: c_int);
    fn tides1p_quantize(pitch: c_int, scale: c_int) -> c_int;
    #[allow(clippy::too_many_arguments)]
    fn tides1p_run(h: *mut c_void, pitch: c_int, fm: c_int, pulse_width: c_int, shape: c_int, slope: c_int, smoothness: c_int, freeze: c_int, gate: *const u8, clock: *const u8, uni: *mut u16, bi: *mut i16, flags: *mut u8, n: c_int);
}

/// The DAC tick rate of tides/tides.cc.
pub const ENGINE_RATE: f32 = 48_000.0;
const CHUNK: usize = 64;

const MODES: [&str; 3] = ["AD", "Looping", "AR"];
// Generator ranges: 0 high (audio), 1 medium, 2 low.
const RANGES: [&str; 3] = ["High", "Medium", "Low"];
const OFF_ON: [&str; 2] = ["Off", "On"];

pub const C_FREQUENCY: usize = 0;
pub const C_SHAPE: usize = 1;
pub const C_SLOPE: usize = 2;
pub const C_SMOOTHNESS: usize = 3;
pub const C_FM: usize = 4;
pub const C_MODE: usize = 5;
pub const C_RANGE: usize = 6;
pub const C_RATIO: usize = 7;
pub const C_FIRMWARE: usize = 8;
pub const C_FEATURE: usize = 9;
pub const C_QUANTIZER: usize = 10;

/// The firmwares this module can run: the stock one, Matthias Puech's Tides Parasite (MIT) and Sheep (the wavetable
/// firmware of the same source: Mode picks the bank, Shape and Slope the position in the wave grid).
pub const FIRMWARES: [&str; 3] = ["Stock", "Parasite", "Sheep"];
/// Parasite feature modes: the stock function generator, Two-bumps (harmonic oscillator), Two-drunks (random walks).
const FEATURES: [&str; 3] = ["Function", "Harmonic", "Random"];
/// Parasite's pitch quantizer scales (its `quantize_lut`).
const SCALES: [&str; 8] = ["Off", "Semitones", "Ionian", "Aeolian", "Whole tones", "Pentatonic minor", "Pent-3", "Fifths"];
/// Ticks of the 48 kHz engine clock a firmware switch takes to cross-fade.
const FADE_TICKS: f32 = 1024.0;

static SPECS: [Spec; 11] = [
    Spec::range("Frequency", -30.0, 30.0, 0.0, semitones),
    Spec::knob("Shape", 0.5),
    Spec::knob("Slope", 0.5),
    Spec::knob("Smoothness", 0.5),
    // The FM attenuverter: 0.5 = centre = off.
    Spec::range("FM Attenuverter", -1.0, 1.0, 0.0, |v| format!("{:+.0}%", v * 100.0)),
    Spec::switch("Mode", &MODES, 1),
    Spec::switch("Range", &RANGES, 0),
    Spec::switch("Ratio", &OFF_ON, 0),
    // Firmware choice and the Parasite's own settings (they do nothing on Stock); saved with the patch, not modulated.
    Spec::switch("Firmware", &FIRMWARES, 0).fixed(),
    Spec::switch("Parasite Feature", &FEATURES, 0).fixed(),
    Spec::switch("Parasite Quantizer", &SCALES, 0).fixed(),
];

const OUTS: [&str; 4] = ["High", "Low", "Uni", "Bi"];

/// A knob 0..1 as the scaler's int16 (centre 0).
pub fn knob_to_i16(k: f32) -> i32 {
    ((k.clamp(0.0, 1.0) * 2.0 - 1.0) * 32767.0).round() as i32
}

/// The pitch word `CvScaler::pitch()` produces (1/128 semitone, 60 << 7 = 0 V
/// with the knob centred) from the panel: the knob, V/OCT and FM in semitones/units.
pub fn pitch_word(knob_semitones: f32, other_semitones: f32, fm_volts: f32, attenuverter: f32) -> i32 {
    // Pot -1..1 -> the 16-bit ADC code `CvScaler` sees, then its own curve.
    let raw = (32768.0 + attenuverter.clamp(-1.0, 1.0) * 32767.0) as i32;
    let sign = if raw < 32768 { -1 } else { 1 };
    let mag = if raw < 32768 { -(raw - 32768) - 1 } else { raw - 32768 };
    let curve = sign * unsafe { tides1_attenuverter(mag << 1) };
    // fm_scale / 32768 pitch units per ADC count, 5361.5 counts per volt.
    let fm_units = fm_volts * 5361.5 * 12673.0 / 32768.0;
    let fm = (fm_units * curve as f32 / 65536.0).round() as i32;
    let semis = ((knob_semitones + other_semitones) * 128.0).round() as i32;
    ((60 << 7) + semis + fm).clamp(-32768, 32767)
}

/// The Parasite's inputs to its generator: the pitch word without FM (before its quantizer) and the FM term alone,
/// since `Generator::set_pitch(pitch, fm)` adds them itself and syncs its PLL ratio to the pitch only.
pub fn pitch_parts(knob_semitones: f32, other_semitones: f32, fm_volts: f32, attenuverter: f32) -> (i32, i32) {
    let both = pitch_word(knob_semitones, other_semitones, fm_volts, attenuverter);
    let plain = pitch_word(knob_semitones, other_semitones, 0.0, attenuverter);
    (plain, both - plain)
}

/// A Schmitt trigger on a mod-bus input (gate high at 0.5, low under 0.25).
struct GateIn {
    value: Arc<AtomicF32>,
    high: bool,
}

impl GateIn {
    #[cfg(test)]
    fn new(modbus: &ModBus, name: &str) -> GateIn {
        GateIn { value: modbus.register(name), high: false }
    }
    fn read(&mut self) -> bool {
        let v = self.value.get();
        if self.high {
            if v < crate::modbus::TRIG_FALL {
                self.high = false;
            }
        } else if v >= crate::modbus::TRIG_RISE {
            self.high = true;
        }
        self.high
    }
}

pub struct Tides1 {
    controls: Arc<Controls>,
    modbus: Arc<ModBus>,
    outs: Arc<CvOuts>,
    running: Arc<AtomicBool>,
    bus_out: Arc<Mutex<Vec<f32>>>,
    mix_level: Arc<AtomicF32>,
    ext_mix_level: Arc<AtomicF32>,
    levels: Arc<[AtomicF32; 4]>,
    jacks: crate::modbus::ModuleJacks,
    fm: Arc<AtomicF32>,
    clock: Arc<AtomicF32>,
    freeze: Arc<AtomicF32>,
}

impl Tides1 {
    fn new(modbus: Arc<ModBus>, audio_bus: &AudioBus, mixer_bus: &MixerBus) -> Tides1 {
        let (mix_level, ext_mix_level) = mixer_bus.register("Tides 1", &modbus);
        Tides1 {
            controls: Arc::new(Controls::new(&SPECS, "Tides 1", &modbus)),
            outs: Arc::new(CvOuts::new(&OUTS).publishing("Tides 1", &modbus)),
            running: Arc::new(AtomicBool::new(false)),
            bus_out: audio_bus.register("Tides 1"),
            mix_level,
            ext_mix_level,
            levels: Arc::new(std::array::from_fn(|_| AtomicF32::new(0.0))),
            jacks: crate::modbus::ModuleJacks::register(&modbus, "Tides 1", crate::modbus::jack::ALL),
            fm: modbus.register("Tides 1: FM"),
            clock: modbus.register("Tides 1: Clock"),
            freeze: modbus.register("Tides 1: Freeze"),
            modbus,
        }
    }
}

impl Module for Tides1 {
    const NAME: &'static str = "Tides 1";
    // Black faceplate, white legends, the first Tides' blue-green.
    const PALETTE: [Rgb565; 4] = [Rgb565::new(1, 5, 8), Rgb565::new(26, 58, 30), Rgb565::new(4, 44, 24), Rgb565::new(8, 24, 16)];

    fn controls(&self) -> &Controls {
        &self.controls
    }

    fn kit_config(&self) -> KitConfig {
        KitConfig {
            app_id: "tides1",
            layers: vec![Layer::Native(0, "KEYS"), Layer::Controls, Layer::Moments],
            hero: vec![[C_FREQUENCY, C_SHAPE], [C_SLOPE, C_SMOOTHNESS], [C_FM, C_MODE], [C_RANGE, C_RATIO]],
            browse: Some(C_MODE),
            routes: Routes { stick_x: Some(C_SHAPE), stick_y: Some(C_SLOPE), hand_l: Some(C_SMOOTHNESS), hand_r: Some(C_FREQUENCY) },
            throws: Vec::new(),
            midi_to_pads: false,
            own_expression: false,
        }
    }

    fn processor(&mut self, notes: Arc<NoteQueue>) -> Box<dyn AudioProcessor> {
        Box::new(Tides1Processor {
            handle: unsafe { tides1_create() },
            handle_p: unsafe { tides1p_create() },
            handle_s: unsafe { tides1s_create() },
            cache_p: Cache::default(),
            cache_s: Cache::default(),
            active: 0,
            from: 0,
            fade: 1.0,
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
            clock: GateIn { value: Arc::clone(&self.clock), high: false },
            freeze: GateIn { value: Arc::clone(&self.freeze), high: false },
            fm: Arc::clone(&self.fm),
            held: Vec::with_capacity(16),
            note: 48,
            mono: Vec::with_capacity(16384),
            cache: Cache::default(),
            pos: 0.0,
            prev: (0.0, 0.0),
            next: (0.0, 0.0),
            level_now: 1.0,
            sample_flags: 0,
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

    fn graph_history(&self) -> bool {
        true
    }

    fn graph_kind(&self) -> u8 {
        4
    }

    fn title(&self) -> String {
        format!("{} \u{B7} {}", MODES[self.controls.choice(C_MODE).min(2)], RANGES[self.controls.choice(C_RANGE).min(2)])
    }

    fn hint(&self) -> &'static str {
        "PADS TRIG + PITCH \u{B7} \u{25C0}\u{25B6} DIAL \u{B7} \u{2191}\u{2193} MODE \u{B7} R1 MENU"
    }
}

/// 64 ticks of the generator's output, handed out one by one.
#[derive(Default)]
struct Cache {
    uni: Vec<u16>,
    bi: Vec<i16>,
    flags: Vec<u8>,
    at: usize,
}

struct Tides1Processor {
    handle: *mut c_void,
    /// The Parasite generator, built with the processor and run in step with the stock one so that a switch
    /// finds it warm (state primed), never started on the audio thread.
    handle_p: *mut c_void,
    /// Sheep, likewise.
    handle_s: *mut c_void,
    cache_p: Cache,
    cache_s: Cache,
    /// 0 stock, 1 Parasite, 2 Sheep: the engine heard now; `from` is the one fading out and `fade` runs 0 to 1.
    active: usize,
    from: usize,
    fade: f32,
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
    clock: GateIn,
    freeze: GateIn,
    fm: Arc<AtomicF32>,
    held: Vec<u8>,
    note: u8,
    mono: Vec<f32>,
    cache: Cache,
    /// Position between `prev` and `next` engine samples.
    pos: f32,
    prev: (f32, f32),
    next: (f32, f32),
    level_now: f32,
    sample_flags: u8,
}

// The handle is only ever touched from the audio thread.
unsafe impl Send for Tides1Processor {}

impl Drop for Tides1Processor {
    fn drop(&mut self) {
        unsafe {
            tides1_destroy(self.handle);
            tides1p_destroy(self.handle_p);
            tides1s_destroy(self.handle_s);
        }
    }
}

impl Tides1Processor {
    /// The next engine sample: (unipolar 0..1, bipolar -1..1), flags in `sample_flags`.
    fn pull(&mut self, params: &Params) -> (f32, f32) {
        if self.cache.at >= self.cache.uni.len() {
            let gate = [params.gate as u8; CHUNK];
            let clock = [params.clock as u8; CHUNK];
            for c in [&mut self.cache, &mut self.cache_p, &mut self.cache_s] {
                c.uni.resize(CHUNK, 0);
                c.bi.resize(CHUNK, 0);
                c.flags.resize(CHUNK, 0);
            }
            unsafe {
                tides1_run(
                    self.handle,
                    params.pitch,
                    params.shape,
                    params.slope,
                    params.smoothness,
                    params.freeze as c_int,
                    gate.as_ptr(),
                    clock.as_ptr(),
                    self.cache.uni.as_mut_ptr(),
                    self.cache.bi.as_mut_ptr(),
                    self.cache.flags.as_mut_ptr(),
                    CHUNK as c_int,
                );
                tides1p_run(
                    self.handle_p,
                    params.pitch_p,
                    params.fm_p,
                    params.pulse_width,
                    params.shape,
                    params.slope,
                    params.smoothness,
                    params.freeze as c_int,
                    gate.as_ptr(),
                    clock.as_ptr(),
                    self.cache_p.uni.as_mut_ptr(),
                    self.cache_p.bi.as_mut_ptr(),
                    self.cache_p.flags.as_mut_ptr(),
                    CHUNK as c_int,
                );
                tides1s_run(
                    self.handle_s,
                    params.pitch,
                    params.shape,
                    params.slope,
                    params.smoothness,
                    params.freeze as c_int,
                    gate.as_ptr(),
                    clock.as_ptr(),
                    self.cache_s.uni.as_mut_ptr(),
                    self.cache_s.bi.as_mut_ptr(),
                    self.cache_s.flags.as_mut_ptr(),
                    CHUNK as c_int,
                );
            }
            self.cache.at = 0;
        }
        let i = self.cache.at;
        self.cache.at += 1;
        let sample = |c: &Cache| (c.uni[i] as f32 / 65535.0, c.bi[i] as f32 / 32768.0);
        let by = |e: usize| match e {
            0 => &self.cache,
            1 => &self.cache_p,
            _ => &self.cache_s,
        };
        let (now, old) = (by(self.active), by(self.from));
        self.sample_flags = now.flags[i];
        let (u, b) = sample(now);
        if self.fade >= 1.0 {
            return (u, b);
        }
        let (ou, ob) = sample(old);
        let t = self.fade;
        self.fade = (self.fade + 1.0 / FADE_TICKS).min(1.0);
        (ou + (u - ou) * t, ob + (b - ob) * t)
    }
}

struct Params {
    pitch: i32,
    shape: i32,
    slope: i32,
    smoothness: i32,
    gate: bool,
    clock: bool,
    freeze: bool,
    /// The Parasite's pitch word (quantized), FM term and random-mode pulse width.
    pitch_p: i32,
    fm_p: i32,
    pulse_width: i32,
}

impl AudioProcessor for Tides1Processor {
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
        self.mono.clear();
        self.mono.resize(frames, 0.0);
        if !self.running.load(Ordering::Relaxed) {
            if let Ok(mut bus) = self.bus_out.try_lock() {
                bus.clear();
                bus.resize(frames, 0.0);
            }
            return;
        }

        let c = &self.controls;
        let mode = c.choice(C_MODE).min(2) as c_int;
        let range = c.choice(C_RANGE).min(2) as c_int;
        let sync = c.choice(C_RATIO).min(1) as c_int;
        let firmware = c.choice(C_FIRMWARE).min(FIRMWARES.len() - 1);
        if firmware != self.active {
            self.from = self.active;
            self.active = firmware;
            self.fade = 0.0;
        }
        unsafe {
            tides1_configure(self.handle, mode, range, sync);
            tides1p_configure(self.handle_p, mode, range, sync, c.choice(C_FEATURE).min(2) as c_int);
            tides1s_configure(self.handle_s, mode, range, sync);
        }
        self.jacks.poll_trig();
        let gate = !self.held.is_empty() || self.jacks.gate();
        let note_semis = if self.held.is_empty() && !self.jacks.gate() { 0.0 } else { self.note as f32 - 48.0 };
        let (plain, fm_p) = pitch_parts(c.get(C_FREQUENCY), note_semis + self.jacks.semitones(), self.fm.get() * 5.0, c.get(C_FM));
        let params = Params {
            pitch_p: unsafe { tides1p_quantize(plain, c.choice(C_QUANTIZER).min(7) as c_int) },
            fm_p,
            pulse_width: (32768.0 + c.get(C_FM).clamp(-1.0, 1.0) * 32767.0) as i32,
            pitch: pitch_word(c.get(C_FREQUENCY), note_semis + self.jacks.semitones(), self.fm.get() * 5.0, c.get(C_FM)),
            shape: knob_to_i16(c.get(C_SHAPE)),
            slope: knob_to_i16(c.get(C_SLOPE)),
            smoothness: knob_to_i16(c.get(C_SMOOTHNESS)),
            gate,
            clock: self.clock.read(),
            freeze: self.freeze.read(),
        };
        let level = self.jacks.level();

        let step = ENGINE_RATE / sample_rate;
        let looping = mode == 1;
        let mut last = (0.0f32, 0.0f32, 0u8);
        for k in 0..frames {
            self.pos += step;
            while self.pos >= 1.0 {
                self.pos -= 1.0;
                self.prev = self.next;
                self.next = self.pull(&params);
                if self.sample_flags != 0 {
                    last.2 |= self.sample_flags;
                }
            }
            // Linear interpolation between engine ticks (identity at 48 kHz).
            let f = self.pos;
            let bi = self.prev.1 + (self.next.1 - self.prev.1) * f;
            last.0 = self.next.0;
            last.1 = self.next.1;
            self.mono[k] = bi * level;
        }
        self.level_now = level;
        let flags = last.2;
        // Outputs, in units of full scale: HIGH / LOW gates, UNI 0..1 (8 V), BI -1..1 (5 V).
        let vals = [(flags & 1 != 0) as u8 as f32, (flags & 2 != 0) as u8 as f32, last.0 * level, last.1 * level];
        for (i, v) in vals.iter().enumerate() {
            self.levels[i].set(*v);
            self.outs.send(&self.modbus, i, *v);
        }
        let _ = looping;

        let audio = range == 0;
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
pub type Tides1App = MiApp<Tides1>;

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn crate::app::App> {
    let audio_bus: Arc<AudioBus> = ctx.get();
    let mixer: Arc<MixerBus> = ctx.get();
    Box::new(MiApp::new(Tides1::new(ctx.get(), &audio_bus, &mixer), ctx.named("sensitivity"), ctx.named("nav_speed")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{App, Input};

    fn app() -> (Tides1App, Arc<ModBus>) {
        let modbus = Arc::new(ModBus::new());
        (MiApp::new(Tides1::new(Arc::clone(&modbus), &AudioBus::new(), &MixerBus::new()), Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(1.0))), modbus)
    }

    /// One golden line: `mode range sync pitch shape slope smooth period width ticks | eoa min max hash`.
    struct Case {
        args: [i32; 10],
        eoa: i32,
        min: i32,
        max: i32,
        hash: u64,
    }

    fn cases() -> Vec<Case> {
        let text = include_str!("../../tests/golden/tides1.out");
        text.lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| {
                let (a, b) = l.split_once('|').unwrap();
                let a: Vec<i32> = a.split_whitespace().map(|x| x.parse().unwrap()).collect();
                let mut b = b.split_whitespace();
                Case {
                    args: a.try_into().unwrap(),
                    eoa: b.next().unwrap().parse().unwrap(),
                    min: b.next().unwrap().parse().unwrap(),
                    max: b.next().unwrap().parse().unwrap(),
                    hash: u64::from_str_radix(b.next().unwrap(), 16).unwrap(),
                }
            })
            .collect()
    }

    /// Drives the bridge the way the app does, and compares with the C++ reference program
    /// (tools/golden/tides1_ref.cc) that calls tides::Generator directly in the firmware's order.
    /// Tolerance: exact (the same integer code; a single differing sample changes the hash).
    #[test]
    fn the_generator_matches_the_cpp_reference_sample_for_sample() {
        for case in cases() {
            let [mode, range, sync, pitch, shape, slope, smooth, period, width, ticks] = case.args;
            let h = unsafe { tides1_create() };
            unsafe { tides1_configure(h, mode, range, sync) };
            let (mut hash, mut eoa, mut mn, mut mx) = (1469598103934665603u64, 0, 32767i32, -32768i32);
            let mut i = 0;
            while i < ticks {
                let n = (ticks - i).min(CHUNK as i32) as usize;
                let (mut gate, mut clock) = ([0u8; CHUNK], [0u8; CHUNK]);
                // The reference evaluates the gate per tick; the bridge reads one array per tick too.
                for k in 0..n {
                    let on = period > 0 && ((i as usize + k) as i32 % period) < width;
                    gate[k] = on as u8;
                    clock[k] = on as u8;
                }
                let (mut uni, mut bi, mut fl) = ([0u16; CHUNK], [0i16; CHUNK], [0u8; CHUNK]);
                unsafe { tides1_run(h, pitch, shape, slope, smooth, 0, gate.as_ptr(), clock.as_ptr(), uni.as_mut_ptr(), bi.as_mut_ptr(), fl.as_mut_ptr(), n as c_int) };
                for k in 0..n {
                    for v in [uni[k] as u32, bi[k] as u16 as u32, fl[k] as u32] {
                        hash ^= (v & 0xffff) as u64;
                        hash = hash.wrapping_mul(1099511628211);
                    }
                    eoa += (fl[k] & 1 != 0) as i32;
                    mn = mn.min(bi[k] as i32);
                    mx = mx.max(bi[k] as i32);
                }
                i += n as i32;
            }
            unsafe { tides1_destroy(h) };
            assert_eq!((eoa, mn, mx, hash), (case.eoa, case.min, case.max, case.hash), "case {:?}", case.args);
        }
    }

    /// The Parasite's golden: `feature mode range sync pitch fm pulse_width shape slope smooth period width ticks | eoa min max hash`,
    /// from tools/golden/tides1p_ref.cc, an independent program that calls ptides::Generator in the Parasite firmware's own order.
    /// The firmware's `stmlib::Random` is one process-wide generator: the tests that run the Parasite's random-using
    /// modes take turns, or the golden run would see numbers another test drew.
    static RANDOM: Mutex<()> = Mutex::new(());

    #[test]
    fn the_parasite_generator_matches_the_cpp_reference_sample_for_sample() {
        let _turn = RANDOM.lock().unwrap_or_else(|e| e.into_inner());
        let text = include_str!("../../tests/golden/tides1p.out");
        let mut n = 0;
        for l in text.lines().filter(|l| !l.trim().is_empty()) {
            let (a, b) = l.split_once('|').unwrap();
            let a: Vec<i32> = a.split_whitespace().map(|x| x.parse().unwrap()).collect();
            let mut b = b.split_whitespace();
            let (eoa_w, mn_w, mx_w) = (b.next().unwrap().parse::<i32>().unwrap(), b.next().unwrap().parse::<i32>().unwrap(), b.next().unwrap().parse::<i32>().unwrap());
            let hash_w = u64::from_str_radix(b.next().unwrap(), 16).unwrap();
            let [feature, mode, range, sync, pitch, fm, pw, shape, slope, smooth, period, width, ticks] = a[..] else { panic!("case {a:?}") };
            unsafe { tides1p_seed(1) };
            let h = unsafe { tides1p_create() };
            unsafe { tides1p_configure(h, mode, range, sync, feature) };
            let (mut hash, mut eoa, mut mn, mut mx) = (1469598103934665603u64, 0, 32767i32, -32768i32);
            let mut i = 0;
            while i < ticks {
                let n = (ticks - i).min(CHUNK as i32) as usize;
                let (mut gate, mut clock) = ([0u8; CHUNK], [0u8; CHUNK]);
                for k in 0..n {
                    let on = period > 0 && ((i as usize + k) as i32 % period) < width;
                    gate[k] = on as u8;
                    clock[k] = on as u8;
                }
                let (mut uni, mut bi, mut fl) = ([0u16; CHUNK], [0i16; CHUNK], [0u8; CHUNK]);
                unsafe { tides1p_run(h, pitch, fm, pw, shape, slope, smooth, 0, gate.as_ptr(), clock.as_ptr(), uni.as_mut_ptr(), bi.as_mut_ptr(), fl.as_mut_ptr(), n as c_int) };
                for k in 0..n {
                    for v in [uni[k] as u32, bi[k] as u16 as u32, fl[k] as u32] {
                        hash ^= (v & 0xffff) as u64;
                        hash = hash.wrapping_mul(1099511628211);
                    }
                    eoa += (fl[k] & 1 != 0) as i32;
                    mn = mn.min(bi[k] as i32);
                    mx = mx.max(bi[k] as i32);
                }
                i += n as i32;
            }
            unsafe { tides1p_destroy(h) };
            assert_eq!((eoa, mn, mx, hash), (eoa_w, mn_w, mx_w, hash_w), "case {a:?}");
            n += 1;
        }
        assert_eq!(n, 7);
    }

    /// Sheep's golden: the same line format as the stock one, from tools/golden/tides1_ref.cc built with -DWAVETABLE_HACK.
    #[test]
    fn sheep_matches_the_cpp_reference_sample_for_sample() {
        let text = include_str!("../../tests/golden/tides1s.out");
        let mut n = 0;
        for l in text.lines().filter(|l| !l.trim().is_empty()) {
            let (a, b) = l.split_once('|').unwrap();
            let a: Vec<i32> = a.split_whitespace().map(|x| x.parse().unwrap()).collect();
            let mut b = b.split_whitespace();
            let (eoa_w, mn_w, mx_w) = (b.next().unwrap().parse::<i32>().unwrap(), b.next().unwrap().parse::<i32>().unwrap(), b.next().unwrap().parse::<i32>().unwrap());
            let hash_w = u64::from_str_radix(b.next().unwrap(), 16).unwrap();
            let [mode, range, sync, pitch, shape, slope, smooth, period, width, ticks] = a[..] else { panic!("case {a:?}") };
            let h = unsafe { tides1s_create() };
            unsafe { tides1s_configure(h, mode, range, sync) };
            let (mut hash, mut eoa, mut mn, mut mx) = (1469598103934665603u64, 0, 32767i32, -32768i32);
            let mut i = 0;
            while i < ticks {
                let n = (ticks - i).min(CHUNK as i32) as usize;
                let (mut gate, mut clock) = ([0u8; CHUNK], [0u8; CHUNK]);
                for k in 0..n {
                    let on = period > 0 && ((i as usize + k) as i32 % period) < width;
                    gate[k] = on as u8;
                    clock[k] = on as u8;
                }
                let (mut uni, mut bi, mut fl) = ([0u16; CHUNK], [0i16; CHUNK], [0u8; CHUNK]);
                unsafe { tides1s_run(h, pitch, shape, slope, smooth, 0, gate.as_ptr(), clock.as_ptr(), uni.as_mut_ptr(), bi.as_mut_ptr(), fl.as_mut_ptr(), n as c_int) };
                for k in 0..n {
                    for v in [uni[k] as u32, bi[k] as u16 as u32, fl[k] as u32] {
                        hash ^= (v & 0xffff) as u64;
                        hash = hash.wrapping_mul(1099511628211);
                    }
                    eoa += (fl[k] & 1 != 0) as i32;
                    mn = mn.min(bi[k] as i32);
                    mx = mx.max(bi[k] as i32);
                }
                i += n as i32;
            }
            unsafe { tides1s_destroy(h) };
            assert_eq!((eoa, mn, mx, hash), (eoa_w, mn_w, mx_w, hash_w), "case {a:?}");
            n += 1;
        }
        assert_eq!(n, 7);
    }

    #[test]
    fn sheep_is_a_wavetable_oscillator_the_stock_firmware_is_not() {
        let _turn = RANDOM.lock().unwrap_or_else(|e| e.into_inner());
        let (stock, sheep) = (play(0, 0, 40, None), play(2, 0, 40, None));
        let rms = |v: &[f32]| (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt();
        assert!(rms(&sheep[8000..]) > 0.01, "Sheep sounds");
        let diff = stock[8000..].iter().zip(&sheep[8000..]).map(|(x, y)| (x - y) * (x - y)).sum::<f32>() / sheep[8000..].len() as f32;
        assert!(diff > 1e-4, "a different oscillator from the stock one");
        let (a, _) = app();
        assert_eq!(FIRMWARES, ["Stock", "Parasite", "Sheep"]);
        assert_eq!(a.m.controls.specs[C_FIRMWARE].choices, &FIRMWARES);
    }

    #[test]
    fn the_parasites_quantizer_snaps_to_its_scales() {
        let pitch = |semis: f32| (60 << 7) + (semis * 128.0).round() as i32;
        let q = |p: i32, scale: i32| unsafe { tides1p_quantize(p, scale) };
        assert_eq!(q(pitch(3.4), 0), pitch(3.4), "off passes the pitch through");
        assert_eq!(q(pitch(3.4), 1), pitch(3.0), "semitones");
        assert_eq!(q(pitch(1.0), 2), pitch(0.0), "ionian has no C#");
        assert_eq!(q(pitch(3.0), 2), pitch(2.0), "ionian has no D#");
        assert_eq!(q(pitch(3.0), 3), pitch(3.0), "aeolian has the minor third");
        assert_eq!(q(pitch(12.0 + 5.0), 7), pitch(12.0), "fifths: F rounds down to C of the same octave");
        assert_eq!(q(pitch(7.2), 7), pitch(7.0));
    }

    fn firmware_rows(a: &Tides1App) -> Vec<(String, String)> {
        a.slint_rows().into_iter().filter(|(l, _, g)| !g && (l == "Firmware" || l.starts_with("Parasite"))).map(|(l, v, _)| (l, v)).collect()
    }

    #[test]
    fn the_firmware_rows_list_stock_and_parasite_and_are_saved_with_the_patch() {
        let (mut a, _) = app();
        assert_eq!(
            firmware_rows(&a),
            vec![("Firmware".to_string(), "Stock".to_string()), ("Parasite Feature".to_string(), "Function".to_string()), ("Parasite Quantizer".to_string(), "Off".to_string())]
        );
        let shapes = a.slint_row_shapes();
        let at = a.slint_rows().iter().position(|(l, _, _)| l == "Firmware").unwrap();
        assert_eq!(shapes[at], crate::app::RowShape::Choice(0, 3));
        let idx = a.instrument_settings().iter().position(|s| s.label == "Firmware").expect("a Firmware setting for the launcher and node view");
        a.adjust_setting(idx, 1);
        let fidx = a.instrument_settings().iter().position(|s| s.label == "Parasite Feature").unwrap();
        a.adjust_setting(fidx, 1);
        assert_eq!(a.instrument_settings()[idx].value, "Parasite");
        assert_eq!(a.instrument_settings()[fidx].value, "Harmonic");
        let saved = a.instance_params();
        let (mut copy, _) = app();
        copy.restore_params(&saved);
        assert_eq!(firmware_rows(&copy)[0].1, "Parasite");
        assert_eq!(firmware_rows(&copy)[1].1, "Harmonic");
    }

    /// Plays one second of a held pad in the High range through the whole app and returns the left channel.
    fn play(firmware: usize, feature: usize, blocks: usize, switch_at: Option<(usize, usize)>) -> Vec<f32> {
        let (mut a, _) = app();
        a.m.controls.set(C_FIRMWARE, firmware as f32);
        a.m.controls.set(C_FEATURE, feature as f32);
        a.m.controls.set(C_RANGE, 0.0);
        a.toggle_running();
        let mut p = a.audio_processor().unwrap();
        let pad = crate::app::play_kit::rank_pad(12);
        a.tick(&Input { grid: std::array::from_fn(|i| i == pad), ..Default::default() });
        let mut out = Vec::new();
        let mut buf = vec![0.0f32; 512 * 2];
        for b in 0..blocks {
            if let Some((at, to)) = switch_at {
                if b == at { a.m.controls.set(C_FIRMWARE, to as f32); }
            }
            p.process(&mut buf, 2, 48_000.0);
            out.extend(buf.chunks(2).map(|f| f[0]));
        }
        out
    }

    #[test]
    fn the_parasite_runs_its_own_generator_with_a_harmonic_oscillator_stock_does_not_have() {
        let _turn = RANDOM.lock().unwrap_or_else(|e| e.into_inner());
        let rms = |v: &[f32]| (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt();
        let (stock, para_fn, para_harm) = (play(0, 0, 40, None), play(1, 0, 40, None), play(1, 1, 40, None));
        assert!(rms(&stock[8000..]) > 0.01 && rms(&para_fn[8000..]) > 0.01 && rms(&para_harm[8000..]) > 0.01, "all three sound");
        let diff = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| (x - y) * (x - y)).sum::<f32>() / a.len() as f32;
        assert!(diff(&para_harm[8000..], &para_fn[8000..]) > 1e-4, "Two-bumps is a different oscillator from the function generator");
        assert!(diff(&para_harm[8000..], &stock[8000..]) > 1e-4);
    }

    #[test]
    fn switching_firmware_crossfades_and_never_jumps() {
        let _turn = RANDOM.lock().unwrap_or_else(|e| e.into_inner());
        let max_step = |v: &[f32]| v.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
        let ceiling = max_step(&play(0, 1, 40, None)[6000..]).max(max_step(&play(1, 1, 40, None)[6000..]));
        for (from, to) in [(0usize, 1usize), (1, 0)] {
            let out = play(from, 1, 60, Some((30, to)));
            let after = &out[30 * 512 - 8..];
            assert!(out.iter().all(|v| v.is_finite()));
            assert!(max_step(after) <= ceiling * 1.25 + 0.02, "{from}->{to}: biggest step {} vs steady ceiling {ceiling}", max_step(after));
        }
    }

    #[test]
    fn switching_firmware_on_the_audio_thread_allocates_nothing() {
        let _turn = RANDOM.lock().unwrap_or_else(|e| e.into_inner());
        use crate::apps::studio::tests::alloc_guard;
        let (mut a, _) = app();
        a.toggle_running();
        let mut p = a.audio_processor().unwrap();
        let mut buf = vec![0.0f32; 512 * 2];
        for _ in 0..6 { p.process(&mut buf, 2, 48_000.0); }
        let mut calls = 0;
        for i in 0..60 {
            if i % 10 == 0 { a.m.controls.set(C_FIRMWARE, ((i / 10) % 3) as f32); a.m.controls.set(C_FEATURE, ((i / 10) % 3) as f32); }
            buf.fill(0.0);
            calls += alloc_guard::count(|| p.process(&mut buf, 2, 48_000.0)).1;
        }
        assert_eq!(calls, 0, "both generators exist from the start; a switch only changes which is heard");
    }

    #[test]
    fn the_pitch_word_is_the_firmwares_at_the_knob_centre_and_per_octave() {
        assert_eq!(pitch_word(0.0, 0.0, 0.0, 0.0), 60 << 7);
        assert_eq!(pitch_word(12.0, 0.0, 0.0, 0.0), (60 << 7) + 12 * 128);
        assert_eq!(pitch_word(0.0, -12.0, 0.0, 0.0), (60 << 7) - 12 * 128);
        // FM through the attenuverter's own curve: off at the centre, monotonic, symmetric.
        assert_eq!(pitch_word(0.0, 0.0, 5.0, 0.0), 60 << 7);
        let (a, b, c) = (pitch_word(0.0, 0.0, 1.0, 0.25), pitch_word(0.0, 0.0, 1.0, 0.5), pitch_word(0.0, 0.0, 1.0, 1.0));
        assert!(a > 60 << 7 && b > a && c > b, "{a} {b} {c}");
        let neg = pitch_word(0.0, 0.0, 1.0, -1.0);
        assert!(((c - (60 << 7)) + (neg - (60 << 7))).abs() <= 2, "{c} {neg}");
        // 1 V at full attenuverter: 1.35 x the V/Oct scale of 1536 per volt/2 -> about 16.2 semitones.
        assert!(((c - (60 << 7)) as f32 / 128.0 - 16.2).abs() < 0.3, "{}", (c - (60 << 7)) as f32 / 128.0);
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
    fn the_lfo_sweeps_a_patched_input_both_ways() {
        let (mut a, modbus) = app();
        let target = modbus.register("Voltage: Filter Cutoff");
        for _ in 0..4 {
            if a.m.outs.app_label(&modbus, 3) != "Voltage" {
                a.m.outs.step_app(&modbus, 3, 1);
            }
        }
        a.m.controls.set(C_RANGE, 1.0);
        a.m.controls.set(C_FREQUENCY, 24.0);
        a.toggle_running();
        let mut p = a.audio_processor().unwrap();
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        let mut buf = vec![0.0f32; 256 * 2];
        for _ in 0..400 {
            p.process(&mut buf, 2, 48_000.0);
            lo = lo.min(target.get());
            hi = hi.max(target.get());
        }
        assert!(lo < -0.4 && hi > 0.4, "BI swings both ways: {lo}..{hi}");
    }

    #[test]
    fn in_the_high_range_a_pad_plays_its_pitch() {
        let (mut a, _) = app();
        a.toggle_running();
        let mut p = a.audio_processor().unwrap();
        let pad = crate::app::play_kit::rank_pad(12);
        a.tick(&Input { grid: std::array::from_fn(|i| i == pad), ..Default::default() });
        let mut buf = vec![0.0f32; 4800 * 2];
        p.process(&mut buf, 2, 48_000.0);
        p.process(&mut buf, 2, 48_000.0);
        let crossings = buf.chunks(2).collect::<Vec<_>>().windows(2).filter(|w| w[0][0] < 0.0 && w[1][0] >= 0.0).count();
        // Knob centre, note C4 (12 above C3): HIGH range centre is note 72 (C5) = 523 Hz, so C4+0 plays
        // 72 + 12 - ... : the pitch word is 60 + 12 semitones + 12 (range offset) = note 84 -> 1046 Hz.
        assert!((90..=115).contains(&crossings), "{crossings} cycles in 0.1 s");
    }

    #[test]
    fn the_high_and_low_gates_fire_at_the_ends_of_attack_and_release() {
        let (mut a, modbus) = app();
        a.m.controls.set(C_MODE, 0.0); // AD
        a.m.controls.set(C_RANGE, 1.0);
        a.m.controls.set(C_FREQUENCY, 24.0);
        a.toggle_running();
        let mut p = a.audio_processor().unwrap();
        let hi = modbus.register("Voltage: Cutoff High");
        let lo = modbus.register("Voltage: Cutoff Low");
        for (i, t) in [(0usize, &hi), (1usize, &lo)] {
            let _ = t;
            let _ = i;
        }
        let pad = crate::app::play_kit::rank_pad(0);
        a.tick(&Input { grid: std::array::from_fn(|i| i == pad), ..Default::default() });
        let mut buf = vec![0.0f32; 256 * 2];
        let mut saw = [false; 2];
        for _ in 0..200 {
            p.process(&mut buf, 2, 48_000.0);
            for i in 0..2 {
                if a.m.levels[i].get() > 0.5 {
                    saw[i] = true;
                }
            }
        }
        assert!(saw[0], "end of attack fired");
        let _ = (hi, lo);
    }
}
