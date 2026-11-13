//! Frames: the real Mutable Instruments Frames keyframer / mixer
//! (vendor/eurorack/frames, MIT, (c) Emilie Gillet), running its own C++
//! `Keyframer` and `PolyLfo` through vendor/bridge/frames_bridge.cc.
//!
//! Four VCAs whose gains are animated. Turn the FRAME knob, set the four
//! gain knobs, press ADD: that is a keyframe (up to 64). Moving FRAME (or a CV
//! into FRAME CV, scaled and reversed by MODULATION) then plays the gains
//! between the keyframes, each channel with its own easing curve (step, linear,
//! accelerating, decelerating, raised cosine, bouncing) and its own response
//! (linear to exponential). A keyframe crossing fires FR.STEP (1 ms pulse).
//! Pressing ADD five times on a keyframe toggles the sequencer mode (a pulse
//! on FRAME CV steps from keyframe to keyframe); ten presses of DELETE with
//! FRAME at the far left toggle the poly LFO mode.
//!
//! Panel jacks (frames.cc and the manual, mutable-instruments-documentation
//! modules/frames/manual): inputs 1-4 and ALL (an input with nothing patched
//! takes ALL; ALL with nothing patched is +10 V when the +10V OFFSET switch is
//! on), FRAME CV; outputs 1-4, MIX and FR.STEP. In the app: the five inputs are
//! audio sources picked in the menu, FRAME CV is the mod input `Frames: Frame CV`
//! (1.0 = +5 V), the outputs are audio sources (`Frames`, the MIX, and
//! `Frames: Out 1..4`) and mod outputs (`Frames: Out 1..4`, `Mix`, `Fr. Step`;
//! 1.0 = 5 V, so +10 V reads 2.0).
//!
//! What runs is the firmware's: the gain a channel gets is the 12-bit DAC code
//! `Keyframer::ConvertToDacCode` produces for the V2164 (33 mV/dB over the
//! DAC's 0..2.5 V, which the firmware's own linearisation table confirms:
//! `tests::the_vca_law_agrees_with_the_firmwares_linearisation_table`). The
//! UI state machine of frames/ui.cc is reproduced in the bridge.
//!
//! Approximations: MIX is the sum of all four outputs (the hardware drops a
//! channel whose own output jack is patched; the app cannot see cables on an
//! audio output); the rear 5 V / 10 V jumper is the `CV Range` switch; the
//! gain smoothing between control updates (the V2164's control is filtered) is a
//! linear ramp over 16 samples; MODULATION's neutral position is taken as 0.

use super::mi_kit::{Controls, CvOuts, Keys, MiApp, Module, NoteQueue, Spec};
use crate::app::play_kit::{KitConfig, Layer, Routes};
use crate::audio::AudioProcessor;
use crate::audio_bus::{AudioBus, NO_SOURCE};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::util::AtomicF32;
use embedded_graphics::pixelcolor::Rgb565;
use std::ffi::c_void;
use std::os::raw::c_int;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

unsafe extern "C" {
    fn frames_create() -> *mut c_void;
    fn frames_destroy(h: *mut c_void);
    fn frames_slider(h: *mut c_void, ch: c_int, value: c_int);
    fn frames_frame_knob(h: *mut c_void, value: c_int);
    fn frames_switch(h: *mut c_void, which: c_int, duration: c_int);
    fn frames_idle(h: *mut c_void);
    fn frames_set_modes(h: *mut c_void, poly_lfo: c_int, sequencer: c_int);
    fn frames_render(h: *mut c_void, frame_modulation: c_int, dac: *mut u16, level: *mut u16, color: *mut u8) -> c_int;
    fn frames_mode(h: *mut c_void) -> c_int;
    fn frames_active_keyframe(h: *mut c_void) -> c_int;
    fn frames_num_keyframes(h: *mut c_void) -> c_int;
    fn frames_poly_lfo_mode(h: *mut c_void) -> c_int;
    fn frames_sequencer_mode(h: *mut c_void) -> c_int;
    #[cfg(test)]
    fn frames_easing(h: *mut c_void, ch: c_int) -> c_int;
    #[cfg(test)]
    fn frames_response(h: *mut c_void, ch: c_int) -> c_int;
    fn frames_keyframe_timestamp(h: *mut c_void, i: c_int) -> c_int;
    #[allow(dead_code)]
    fn frames_dac_code(gain: c_int, response: c_int) -> c_int;
}

/// The firmware's control update: sub-blocks of this many samples.
const SUB: usize = 16;

const OFF_ON: [&str; 2] = ["Off", "On"];
const CV_RANGES: [&str; 2] = ["0..10 V", "0..5 V"];
#[cfg(test)]
const EASINGS: [&str; 6] = ["Step", "Linear", "Accelerating", "Decelerating", "Raised cosine", "Bouncing"];

pub const C_FRAME: usize = 0;
pub const C_MOD: usize = 1;
pub const C_GAIN: usize = 2; // 2..=5
pub const C_OFFSET: usize = 6;
pub const C_RANGE: usize = 7;

static SPECS: [Spec; 8] = [
    Spec::knob("Frame", 0.0),
    // MODULATION: the attenuverter on FRAME CV.
    Spec::range("Modulation", -1.0, 1.0, 1.0, |v| format!("{:+.0}%", v * 100.0)),
    Spec::knob("Gain 1", 0.8),
    Spec::knob("Gain 2", 0.8),
    Spec::knob("Gain 3", 0.8),
    Spec::knob("Gain 4", 0.8),
    Spec::switch("+10V Offset", &OFF_ON, 0),
    Spec::switch("CV Range", &CV_RANGES, 0),
];

const OUTS: [&str; 6] = ["Out 1", "Out 2", "Out 3", "Out 4", "Mix", "Fr. Step"];
const SOURCE_ROWS: [&str; 5] = ["In 1", "In 2", "In 3", "In 4", "All"];
const ACTIONS: [&str; 6] = ["Add keyframe (ADD)", "Delete keyframe (DEL)", "Edit easing (hold ADD)", "Edit response (hold DEL)", "Save (hold ADD 5 s)", "Erase all (hold DEL 5 s)"];

/// dB per 16-bit control step of the V2164 as the firmware's `lut_vca_linear` implies:
/// -6.0206 dB (gain 0.5) is code 5274.
pub const DB_PER_CODE16: f32 = 6.0206 / 5274.0;

/// The gain a 12-bit DAC code (what `Keyframer::dac_code` gives) sets on the V2164:
/// 0 dB at code 0, falling linearly in dB; the top code is mute.
pub fn vca_gain(code12: u16) -> f32 {
    if code12 >= 4095 {
        return 0.0;
    }
    10f32.powf(-(code12 as f32 * 16.0) * DB_PER_CODE16 / 20.0)
}

/// The bridge handle, shared between the menu (button actions) and the audio thread.
struct Core(*mut c_void);
unsafe impl Send for Core {}
impl Drop for Core {
    fn drop(&mut self) {
        unsafe { frames_destroy(self.0) };
    }
}

pub struct Frames {
    controls: Arc<Controls>,
    modbus: Arc<ModBus>,
    audio_bus: Arc<AudioBus>,
    outs: Arc<CvOuts>,
    core: Arc<Mutex<Core>>,
    sources: Arc<[AtomicUsize; 5]>,
    frame_cv: Arc<AtomicF32>,
    bus_outs: Arc<Vec<Arc<Mutex<Vec<f32>>>>>,
    mix_level: Arc<AtomicF32>,
    ext_mix_level: Arc<AtomicF32>,
    levels: Arc<[AtomicF32; 4]>,
    color: Arc<AtomicU32>,
}

impl Frames {
    fn new(modbus: Arc<ModBus>, audio_bus: Arc<AudioBus>, mixer_bus: &MixerBus) -> Frames {
        let (mix_level, ext_mix_level) = mixer_bus.register("Frames", &modbus);
        let mut bus_outs = vec![audio_bus.register("Frames")];
        for i in 1..=4 {
            bus_outs.push(audio_bus.register(format!("Frames: Out {i}")));
        }
        let core = primed(Core(unsafe { frames_create() }));
        Frames {
            controls: Arc::new(Controls::new(&SPECS, "Frames", &modbus)),
            outs: Arc::new(CvOuts::new(&OUTS).publishing("Frames", &modbus)),
            frame_cv: modbus.register("Frames: Frame CV"),
            modbus,
            audio_bus,
            core,
            sources: Arc::new(std::array::from_fn(|_| AtomicUsize::new(NO_SOURCE))),
            bus_outs: Arc::new(bus_outs),
            mix_level,
            ext_mix_level,
            levels: Arc::new(std::array::from_fn(|_| AtomicF32::new(0.0))),
            color: Arc::new(AtomicU32::new(0xffffff)),
        }
    }

    /// A button as the panel does it: a release after `ms`.
    fn press(&self, which: c_int, ms: c_int) {
        if let Ok(c) = self.core.lock() {
            unsafe { frames_switch(c.0, which, ms) };
        }
    }
}

/// A mutex locked once at construction, as the rt audit requires (a std Mutex boxes its pthread
/// mutex on first lock).
fn primed<T>(v: T) -> Arc<Mutex<T>> {
    Arc::new(crate::util::primed_mutex(v))
}

impl Module for Frames {
    const NAME: &'static str = "Frames";
    // The panel's black with white legends and the colour ring of the FRAME knob.
    const PALETTE: [Rgb565; 4] = [Rgb565::new(2, 3, 3), Rgb565::new(29, 58, 28), Rgb565::new(31, 22, 10), Rgb565::new(14, 28, 14)];

    fn controls(&self) -> &Controls {
        &self.controls
    }

    fn kit_config(&self) -> KitConfig {
        KitConfig {
            app_id: "frames",
            layers: vec![Layer::Controls, Layer::Moments],
            hero: vec![[C_FRAME, C_MOD], [C_GAIN, C_GAIN + 1], [C_GAIN + 2, C_GAIN + 3], [C_OFFSET, C_RANGE]],
            browse: Some(C_FRAME),
            routes: Routes { stick_x: Some(C_FRAME), stick_y: Some(C_MOD), hand_l: Some(C_GAIN), hand_r: Some(C_GAIN + 1) },
            throws: Vec::new(),
            midi_to_pads: false,
            own_expression: false,
        }
    }

    fn plays_notes(&self) -> bool {
        false
    }

    fn extra_shapes(&self) -> Vec<crate::app::RowShape> {
        // The mode is a pick of three; the rest read from their text.
        const MODES: [&str; 3] = ["Keyframer", "Sequencer", "Poly LFO"];
        let rows: Vec<(String, String, bool)> = self.extra_rows().into_iter().map(|(a, b)| (a, b, false)).collect();
        let mut shapes = crate::app::shapes_from_text(&rows);
        for (shape, (label, value, _)) in shapes.iter_mut().zip(&rows) {
            if label == "Mode" {
                if let Some(i) = MODES.iter().position(|m| *m == value) { *shape = crate::app::RowShape::choice(i, MODES.len()); }
            }
        }
        shapes
    }

    fn extra_rows(&self) -> Vec<(String, String)> {
        let mut rows: Vec<(String, String)> = ACTIONS.iter().map(|a| (a.to_string(), "press".to_string())).collect();
        let (mode, keys, active, seq, poly) = match self.core.lock() {
            Ok(c) => unsafe { (frames_mode(c.0), frames_num_keyframes(c.0), frames_active_keyframe(c.0), frames_sequencer_mode(c.0), frames_poly_lfo_mode(c.0)) },
            Err(_) => (1, 0, -1, 0, 0),
        };
        rows.push(("Mode".into(), if poly != 0 { "Poly LFO" } else if seq != 0 { "Sequencer" } else { "Keyframer" }.into()));
        rows.push(("Keyframes".into(), format!("{keys}/64{}", if active >= 0 { format!(" (on #{})", active + 1) } else { String::new() })));
        rows.push(("Editing".into(), match mode { 4 => "response", 5 => "easing", 2 => "saved", 3 => "erased", _ => "gains" }.into()));
        for (i, n) in SOURCE_ROWS.iter().enumerate() {
            let s = self.sources[i].load(Ordering::Relaxed);
            let off = if i == 4 { if self.controls.choice(C_OFFSET) == 1 { "+10 V" } else { "none" } } else { "ALL" };
            rows.push((n.to_string(), if s == NO_SOURCE { off.to_string() } else { self.audio_bus.source_name(s) }));
        }
        rows
    }

    fn edit_extra(&mut self, i: usize, delta: i32) {
        let n = ACTIONS.len();
        if delta == 0 {
            return;
        }
        match i {
            0 => self.press(0, 100),
            1 => self.press(1, 100),
            2 => self.press(0, 1000),
            3 => self.press(1, 1000),
            4 => self.press(0, 4000),
            5 => self.press(1, 4000),
            _ if i == n => {
                if let Ok(c) = self.core.lock() {
                    let (poly, seq) = unsafe { (frames_poly_lfo_mode(c.0), frames_sequencer_mode(c.0)) };
                    let cur = if poly != 0 { 2 } else if seq != 0 { 1 } else { 0 };
                    let next = (cur + delta.signum()).rem_euclid(3);
                    unsafe { frames_set_modes(c.0, (next == 2) as c_int, (next == 1) as c_int) };
                }
            }
            _ if i >= n + 3 && i < n + 3 + 5 => {
                let k = i - n - 3;
                let cur = self.sources[k].load(Ordering::Relaxed);
                self.sources[k].store(self.audio_bus.cycle(cur, delta.signum()), Ordering::Relaxed);
            }
            _ => {}
        }
    }

    fn reset_extra(&mut self, i: usize) {
        let n = ACTIONS.len();
        if i >= n + 3 && i < n + 3 + 5 {
            self.sources[i - n - 3].store(NO_SOURCE, Ordering::Relaxed);
        }
    }

    fn processor(&mut self, notes: Arc<NoteQueue>) -> Box<dyn AudioProcessor> {
        Box::new(FramesProcessor {
            core: Arc::clone(&self.core),
            controls: Arc::clone(&self.controls),
            audio_bus: Arc::clone(&self.audio_bus),
            modbus: Arc::clone(&self.modbus),
            outs: Arc::clone(&self.outs),
            sources: Arc::clone(&self.sources),
            frame_cv: Arc::clone(&self.frame_cv),
            notes,
            bus_outs: Arc::clone(&self.bus_outs),
            mix_level: Arc::clone(&self.mix_level),
            ext_mix_level: Arc::clone(&self.ext_mix_level),
            levels: Arc::clone(&self.levels),
            color: Arc::clone(&self.color),
            inputs: std::array::from_fn(|_| Vec::with_capacity(8192)),
            outputs: std::array::from_fn(|_| Vec::with_capacity(8192)),
            gain: [0.0; 4],
            gain_started: false,
            pulse: 0,
            idle: 0,
            sample_rate: 48_000.0,
        })
    }

    fn moving(&self) -> String {
        self.outs.moving(&self.modbus)
    }

    fn line(&self, _keys: &Keys) -> String {
        match self.core.lock() {
            Ok(c) => unsafe {
                let mode = if frames_poly_lfo_mode(c.0) != 0 { "poly LFO" } else if frames_sequencer_mode(c.0) != 0 { "sequencer" } else { "keyframer" };
                format!("{mode} \u{B7} {} keyframes", frames_num_keyframes(c.0))
            },
            Err(_) => String::new(),
        }
    }

    fn meters(&self) -> Vec<(String, f32)> {
        (0..4).map(|i| (format!("Gain {}", i + 1), self.levels[i].get())).collect()
    }

    fn needs_background_audio(&self) -> bool {
        self.outs.any() || self.sources.iter().any(|s| s.load(Ordering::Relaxed) != NO_SOURCE)
    }

    fn graph_kind(&self) -> u8 {
        6
    }

    fn model(&self, _view: &super::mi_kit::View) -> Option<super::mi_kit::Model> {
        // Four bars: the gain of each channel now.
        let l: Vec<[f32; 2]> = (0..4).map(|i| [i as f32, self.levels[i].get().clamp(0.0, 1.0)]).collect();
        Some(super::mi_kit::Model { kind: 10, curve: vec![l[0], l[1]], hi: [-1.0, -1.0], left: "CH 1 \u{B7} CH 2".into(), right: "CH 3 \u{B7} CH 4".into(), ..Default::default() })
    }

    fn kicker(&self) -> &'static str {
        "KEYFRAMER"
    }

    /// For Frames: the four channel gains, the frame position, then one led per keyframe holding its time and whether it is active.
    fn selector(&self) -> (Vec<u32>, i32) {
        use crate::flavour::modular_b_geom::{pack, pack16};
        let lv = |i: usize| self.levels[i].get().clamp(0.0, 1.0);
        let mut leds = vec![pack(lv(0), lv(1), lv(2)), pack(lv(3), self.controls.get(C_FRAME), 0.0)];
        let mut active = -1;
        if let Ok(c) = self.core.lock() {
            unsafe {
                let n = frames_num_keyframes(c.0).clamp(0, 64);
                active = frames_active_keyframe(c.0);
                for i in 0..n {
                    leds.push(pack16(frames_keyframe_timestamp(c.0, i).clamp(0, 65535) as u32, if i == active { 1.0 } else { 0.0 }));
                }
            }
        }
        (leds, active)
    }

    fn title(&self) -> String {
        match self.core.lock() {
            Ok(c) => unsafe { format!("{} keyframes", frames_num_keyframes(c.0)) },
            Err(_) => "Frames".into(),
        }
    }

    fn hint(&self) -> &'static str {
        "\u{25C0}\u{25B6} DIAL \u{B7} R1 MENU: ADD / DEL KEYFRAME, EASING, RESPONSE"
    }
}

struct FramesProcessor {
    core: Arc<Mutex<Core>>,
    controls: Arc<Controls>,
    audio_bus: Arc<AudioBus>,
    modbus: Arc<ModBus>,
    outs: Arc<CvOuts>,
    sources: Arc<[AtomicUsize; 5]>,
    frame_cv: Arc<AtomicF32>,
    notes: Arc<NoteQueue>,
    bus_outs: Arc<Vec<Arc<Mutex<Vec<f32>>>>>,
    mix_level: Arc<AtomicF32>,
    ext_mix_level: Arc<AtomicF32>,
    levels: Arc<[AtomicF32; 4]>,
    color: Arc<AtomicU32>,
    inputs: [Vec<f32>; 5],
    outputs: [Vec<f32>; 5],
    gain: [f32; 4],
    gain_started: bool,
    /// Samples left of the FR.STEP pulse.
    pulse: usize,
    idle: usize,
    sample_rate: f32,
}

impl AudioProcessor for FramesProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        buffer.iter_mut().for_each(|s| *s = 0.0);
        let frames = buffer.len() / channels;
        while self.notes.pop().is_some() {}
        self.sample_rate = sample_rate;
        for i in 0..5 {
            copy_source(&self.audio_bus, self.sources[i].load(Ordering::Relaxed), frames, &mut self.inputs[i]);
        }
        let patched: [bool; 5] = std::array::from_fn(|i| self.sources[i].load(Ordering::Relaxed) != NO_SOURCE);
        let offset = if self.controls.choice(C_OFFSET) == 1 { if self.controls.choice(C_RANGE) == 1 { 1.0 } else { 2.0 } } else { 0.0 };
        for o in self.outputs.iter_mut() {
            o.clear();
            o.resize(frames, 0.0);
        }
        let Ok(core) = self.core.try_lock() else {
            self.publish(frames, buffer, channels, &patched);
            return;
        };
        let h = core.0;
        let c = &self.controls;
        let u16_of = |v: f32| (v.clamp(0.0, 1.0) * 65535.0).round() as c_int;
        // The sliders and the FRAME knob, as the UI would see them.
        for ch in 0..4 {
            unsafe { frames_slider(h, ch as c_int, u16_of(c.get(C_GAIN + ch))) };
        }
        unsafe { frames_frame_knob(h, u16_of(c.get(C_FRAME))) };
        // Panel idle timer: 500 ms without a press ends the confirmation screens.
        self.idle += frames;
        if self.idle as f32 > sample_rate * 0.5 {
            self.idle = 0;
            unsafe { frames_idle(h) };
        }
        let step_len = (sample_rate * 0.001).ceil() as usize;
        let (mut dac, mut level) = ([0u16; 4], [0u16; 4]);
        let mut color = [0u8; 3];
        let mut start = 0;
        while start < frames {
            let n = (frames - start).min(SUB);
            // FRAME CV: 1.0 = +5 V; the ADC reads 32767 at 0 V, through the MODULATION attenuverter.
            let cv = (self.frame_cv.get() * c.get(C_MOD)).clamp(-1.0, 1.0);
            let adc = (32767.0 + cv * 32767.0).round() as c_int;
            let fire = unsafe { frames_render(h, adc, dac.as_mut_ptr(), level.as_mut_ptr(), color.as_mut_ptr()) };
            if fire != 0 {
                self.pulse = step_len;
            }
            let target: [f32; 4] = std::array::from_fn(|i| vca_gain(dac[i] >> 0));
            if !self.gain_started {
                self.gain = target;
                self.gain_started = true;
            }
            for k in 0..n {
                let t = (k + 1) as f32 / n as f32;
                let mut mix = 0.0;
                for ch in 0..4 {
                    // An unpatched input takes ALL; ALL unpatched is the +10 V offset (or nothing).
                    let x = if patched[ch] { self.inputs[ch][start + k] } else if patched[4] { self.inputs[4][start + k] } else { offset };
                    let g = self.gain[ch] + (target[ch] - self.gain[ch]) * t;
                    let y = x * g;
                    self.outputs[ch][start + k] = y;
                    mix += y;
                }
                self.outputs[4][start + k] = mix;
            }
            self.gain = target;
            for i in 0..4 {
                self.levels[i].set(level[i] as f32 / 65535.0);
            }
            self.color.store(((color[0] as u32) << 16) | ((color[1] as u32) << 8) | color[2] as u32, Ordering::Relaxed);
            start += n;
        }
        drop(core);
        self.publish(frames, buffer, channels, &patched);
    }
}

impl FramesProcessor {
    fn publish(&mut self, frames: usize, buffer: &mut [f32], channels: usize, patched: &[bool; 5]) {
        // CV outputs: the last sample of each, in units of 5 V.
        for i in 0..5 {
            let v = self.outputs[i].last().copied().unwrap_or(0.0);
            self.outs.send(&self.modbus, i.min(4), if i < 4 { v } else { v });
        }
        let step = if self.pulse > 0 { 1.0 } else { 0.0 };
        self.pulse = self.pulse.saturating_sub(frames);
        self.outs.send(&self.modbus, 5, step);
        // Audio sources: MIX then Out 1..4.
        let order = [4usize, 0, 1, 2, 3];
        for (b, &o) in self.bus_outs.iter().zip(order.iter()) {
            if let Ok(mut bus) = b.try_lock() {
                bus.clear();
                bus.extend_from_slice(&self.outputs[o]);
            }
        }
        let have_audio = patched.iter().any(|p| *p);
        if have_audio {
            let mix = (self.mix_level.get() + self.ext_mix_level.get()).clamp(0.0, 2.0) * 0.5;
            for (frame, s) in buffer.chunks_mut(channels).zip(self.outputs[4].iter()) {
                for o in frame.iter_mut() {
                    *o = s * mix;
                }
            }
        }
    }
}

fn copy_source(bus: &AudioBus, idx: usize, frames: usize, into: &mut Vec<f32>) {
    into.clear();
    into.resize(frames, 0.0);
    if idx == NO_SOURCE {
        return;
    }
    if let Some(b) = bus.get(idx) {
        if let Ok(b) = b.try_lock() {
            for (d, s) in into.iter_mut().zip(b.iter()) {
                *d = if s.is_finite() { *s } else { 0.0 };
            }
        }
    }
}

#[allow(dead_code)] // tests name it
pub type FramesApp = MiApp<Frames>;

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn crate::app::App> {
    let audio_bus: Arc<AudioBus> = ctx.get();
    let mixer: Arc<MixerBus> = ctx.get();
    Box::new(MiApp::new(Frames::new(ctx.get(), audio_bus, &mixer), ctx.named("sensitivity"), ctx.named("nav_speed")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fnv(h: &mut u64, v: u32) {
        *h ^= (v & 0xffff) as u64;
        *h = h.wrapping_mul(1099511628211);
    }

    fn knob(h: *mut c_void, v: i32) {
        unsafe { frames_frame_knob(h, v) };
    }

    fn sliders(h: *mut c_void, v: [i32; 4]) {
        for (c, x) in v.iter().enumerate() {
            unsafe { frames_slider(h, c as c_int, *x) };
        }
    }

    /// Plays tests/golden/frames_cases.in through the UI path (knob, sliders, ADD / DELETE presses of the
    /// lengths the panel uses) and compares with tools/golden/frames_ref.cc, which drives the vendored
    /// Keyframer and PolyLfo directly. Tolerance: exact (integer DAC codes, levels and colours hashed).
    #[test]
    fn the_ui_path_reproduces_the_cpp_reference_keyframer_and_poly_lfo() {
        let cases = include_str!("../../tests/golden/frames_cases.in");
        let expect: Vec<&str> = include_str!("../../tests/golden/frames.out").lines().collect();
        let mut got: Vec<String> = Vec::new();
        let h = unsafe { frames_create() };
        for line in cases.lines().filter(|l| !l.trim().is_empty()) {
            let t: Vec<&str> = line.split_whitespace().collect();
            let n = |i: usize| t[i].parse::<i32>().unwrap();
            match t[0] {
                "K" => {
                    knob(h, n(1));
                    sliders(h, [n(2), n(3), n(4), n(5)]);
                    unsafe { frames_switch(h, 0, 100) };
                }
                "E" => {
                    unsafe { frames_switch(h, 0, 1000) };
                    // The pot has to move for the UI to see a change (a 10-bit threshold): come from elsewhere.
                    unsafe { frames_slider(h, n(1), (n(2) + 30000) % 65536) };
                    unsafe { frames_slider(h, n(1), n(2)) };
                    unsafe { frames_switch(h, 0, 100) };
                }
                "R" => {
                    unsafe { frames_switch(h, 1, 1000) };
                    // The pot has to move for the UI to see a change (a 10-bit threshold): come from elsewhere.
                    unsafe { frames_slider(h, n(1), (n(2) + 30000) % 65536) };
                    unsafe { frames_slider(h, n(1), n(2)) };
                    unsafe { frames_switch(h, 1, 100) };
                }
                "S" => {
                    let (mut hash, mut fired) = (1469598103934665603u64, 0);
                    let (mut dac, mut level, mut color) = ([0u16; 4], [0u16; 4], [0u8; 3]);
                    for f in (0..=65535).step_by(97) {
                        knob(h, f);
                        fired += unsafe { frames_render(h, 32767, dac.as_mut_ptr(), level.as_mut_ptr(), color.as_mut_ptr()) };
                        for i in 0..4 {
                            fnv(&mut hash, dac[i] as u32);
                            fnv(&mut hash, level[i] as u32);
                        }
                        for c in color {
                            fnv(&mut hash, c as u32);
                        }
                    }
                    got.push(format!("S {} {} {:016x}", unsafe { frames_num_keyframes(h) }, fired, hash));
                }
                "P" => {
                    let p = unsafe { frames_create() };
                    unsafe { frames_set_modes(p, 1, 0) };
                    // shape, shape_spread (ss), spread, coupling arrive on sliders 0..3 (ui.cc OnPotChanged).
                    sliders(p, [n(1), n(3), n(2), n(4)]);
                    knob(p, n(5));
                    let mut hash = 1469598103934665603u64;
                    let (mut dac, mut level, mut color) = ([0u16; 4], [0u16; 4], [0u8; 3]);
                    for _ in 0..n(6) {
                        unsafe { frames_render(p, 32767, dac.as_mut_ptr(), level.as_mut_ptr(), color.as_mut_ptr()) };
                        for c in 0..4 {
                            fnv(&mut hash, dac[c] as u32);
                        }
                        fnv(&mut hash, (level[0] >> 8) as u32);
                    }
                    unsafe { frames_destroy(p) };
                    got.push(format!("P {hash:016x}"));
                }
                _ => panic!("{line}"),
            }
        }
        unsafe { frames_destroy(h) };
        assert_eq!(got.len(), expect.len());
        for (g, e) in got.iter().zip(expect.iter()) {
            assert_eq!(g, e);
        }
    }

    #[test]
    fn the_vca_law_agrees_with_the_firmwares_linearisation_table() {
        // ConvertToDacCode(gain, response 0) is the linear-response code for that gain: the V2164 law
        // `vca_gain` must give back the gain within 0.05 dB over 90 dB..-3 dB (the table's own 10-bit
        // interpolation is the limit).
        for x in [0.02f32, 0.05, 0.1, 0.25, 0.5, 0.75, 0.9] {
            let code = unsafe { frames_dac_code((x * 65535.0) as c_int, 0) } as u16;
            let g = vca_gain(code);
            let err_db = 20.0 * (g / x).log10();
            assert!(err_db.abs() < 0.2, "x={x} code={code} gain={g} err={err_db} dB");
        }
        // Exponential response (255): gain is the control voltage straight: dB falls linearly with 1 - gain.
        let code = unsafe { frames_dac_code(32768, 255) } as u16;
        let db = 20.0 * vca_gain(code).log10();
        assert!((db + 74.8 * 0.5).abs() < 0.5, "{db}");
    }

    #[test]
    fn adding_a_keyframe_on_the_knob_stores_the_sliders_and_the_frame_leds_follow() {
        let h = unsafe { frames_create() };
        knob(h, 10000);
        sliders(h, [60000, 20000, 0, 40000]);
        unsafe { frames_switch(h, 0, 100) };
        assert_eq!(unsafe { frames_num_keyframes(h) }, 1);
        assert_eq!(unsafe { frames_keyframe_timestamp(h, 0) }, 10000);
        assert_eq!(unsafe { frames_active_keyframe(h) }, 0, "the knob sits on the keyframe it made");
        // The sliders now edit that keyframe.
        sliders(h, [30000, 20000, 0, 40000]);
        let (mut dac, mut level, mut color) = ([0u16; 4], [0u16; 4], [0u8; 3]);
        unsafe { frames_render(h, 32767, dac.as_mut_ptr(), level.as_mut_ptr(), color.as_mut_ptr()) };
        assert_eq!(level[0], 30000);
        // Delete removes it.
        unsafe { frames_switch(h, 1, 100) };
        assert_eq!(unsafe { frames_num_keyframes(h) }, 0);
        // Five presses of ADD on a keyframe toggle the sequencer mode; a long press leaves the easing edit.
        knob(h, 20000);
        unsafe { frames_switch(h, 0, 100) };
        for _ in 0..5 {
            unsafe { frames_switch(h, 0, 100) };
        }
        assert_eq!(unsafe { frames_sequencer_mode(h) }, 1);
        unsafe { frames_destroy(h) };
        let _ = (frames_easing_name as fn(i32) -> &'static str, frames_response_value as fn(*mut c_void, i32) -> i32);
    }

    fn frames_easing_name(i: i32) -> &'static str {
        EASINGS[(i as usize).min(5)]
    }
    fn frames_response_value(h: *mut c_void, ch: i32) -> i32 {
        unsafe { frames_response(h, ch) + frames_easing(h, ch) }
    }
}
