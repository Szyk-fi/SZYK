//! Shared parts for the Mutable Instruments module apps (Rings, Elements,
//! Marbles, Tides). Each of those wraps the module's real C++ DSP through
//! a bridge in `vendor/bridge`; what they have in common on the Rust side
//! lives here:
//! - `Controls`: a module's panel as a table of knobs and switches, shared
//!   with the audio thread, with modulation inputs on the mod bus and
//!   everything the play view (`PlayHost`) needs.
//! - `RateBridge`: runs a fixed-rate engine (Rings at 48 kHz, Elements and
//!   Marbles at 32 kHz) at the device's rate.
//! - `Keys`: pads and MIDI keys as note events, for the voices.
//! - `CvOuts`: a module's CV outputs patched to other apps' mod inputs.
//!
//! Not an app itself (no `create`), so the registry skips it.

use crate::app::Input;
use crate::modbus::ModBus;
use crate::util::{accelerate, AtomicF32};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// One knob or switch on a module's panel.
pub struct Spec {
    pub name: &'static str,
    /// Empty for a knob; the positions of a switch otherwise.
    pub choices: &'static [&'static str],
    pub min: f32,
    pub max: f32,
    pub default: f32,
    /// How a knob's value reads; `None` shows 0..1 knobs as a percentage.
    pub fmt: Option<fn(f32) -> String>,
    /// Registers "<App>: <name>" on the mod bus.
    pub modulated: bool,
    /// The CV law of the mod-bus input: false adds (the knob plus CV x range, the default), true multiplies
    /// (the knob x (1 + CV)), as a VCA's gain does. A scaling knob must also be declared `"scale"` in the
    /// manifest's `port_kinds` so the Patch page draws the same law (a test checks both agree).
    pub scale: bool,
}

impl Spec {
    pub const fn knob(name: &'static str, default: f32) -> Spec {
        Spec { name, choices: &[], min: 0.0, max: 1.0, default, fmt: None, modulated: true, scale: false }
    }
    pub const fn range(name: &'static str, min: f32, max: f32, default: f32, fmt: fn(f32) -> String) -> Spec {
        Spec { name, choices: &[], min, max, default, fmt: Some(fmt), modulated: true, scale: false }
    }
    pub const fn switch(name: &'static str, choices: &'static [&'static str], default: usize) -> Spec {
        Spec { name, choices, min: 0.0, max: (choices.len() - 1) as f32, default: default as f32, fmt: None, modulated: true, scale: false }
    }
    /// Takes the mod-bus input away (a preset loader is not a panel control).
    /// The CV multiplies the knob (x (1 + CV)) instead of adding to it.
    pub const fn scaled(mut self) -> Spec { self.scale = true; self }
    pub const fn fixed(mut self) -> Spec { self.modulated = false; self }
    pub fn is_switch(&self) -> bool {
        !self.choices.is_empty()
    }
}

/// A module's panel: one value per `Spec`, plus a mod-bus input for each
/// modulated knob. Shared with the audio thread through an `Arc`.
pub struct Controls {
    pub specs: &'static [Spec],
    values: Vec<AtomicF32>,
    ext: Vec<Option<Arc<AtomicF32>>>,
}

impl Controls {
    pub fn new(specs: &'static [Spec], app: &str, modbus: &ModBus) -> Controls {
        Controls {
            specs,
            values: specs.iter().map(|s| AtomicF32::new(s.default)).collect(),
            ext: specs.iter().map(|s| s.modulated.then(|| modbus.register(format!("{app}: {}", s.name)))).collect(),
        }
    }

    pub fn len(&self) -> usize {
        self.specs.len()
    }

    /// The knob's own setting, without modulation.
    pub fn raw(&self, i: usize) -> f32 {
        self.values[i].get()
    }

    /// The value the DSP uses: the knob plus its mod-bus input (a full
    /// 0..1 of modulation sweeps the whole range), clamped.
    pub fn get(&self, i: usize) -> f32 {
        let s = &self.specs[i];
        let ext = self.ext[i].as_ref().map_or(0.0, |e| e.get());
        if s.scale {
            return (self.values[i].get() * (1.0 + ext)).clamp(s.min, s.max);
        }
        (self.values[i].get() + ext * (s.max - s.min)).clamp(s.min, s.max)
    }

    /// A switch's position as the DSP sees it: the switch's own setting plus
    /// its mod-bus input (a full 0..1 sweeps every position).
    pub fn choice(&self, i: usize) -> usize {
        let s = &self.specs[i];
        let ext = self.ext[i].as_ref().map_or(0.0, |e| e.get());
        (self.values[i].get() + ext * (s.max - s.min)).clamp(s.min, s.max).round().max(0.0) as usize
    }

    /// A switch's own setting, without modulation (what the screen shows and
    /// the next click steps from).
    pub fn raw_choice(&self, i: usize) -> usize {
        self.values[i].get().round().max(0.0) as usize
    }

    pub fn set(&self, i: usize, v: f32) {
        let s = &self.specs[i];
        self.values[i].set(v.clamp(s.min, s.max));
    }

    pub fn text(&self, i: usize) -> String {
        let s = &self.specs[i];
        if s.is_switch() {
            return s.choices.get(self.raw_choice(i)).copied().unwrap_or("?").to_string();
        }
        match s.fmt {
            Some(f) => f(self.raw(i)),
            None => format!("{:.0}%", self.raw(i) * 100.0),
        }
    }

    pub fn norm(&self, i: usize) -> f32 {
        let s = &self.specs[i];
        if s.max > s.min { (self.raw(i) - s.min) / (s.max - s.min) } else { 0.0 }
    }

    pub fn set_norm(&self, i: usize, v: f32) {
        let s = &self.specs[i];
        let x = s.min + v.clamp(0.0, 1.0) * (s.max - s.min);
        self.set(i, if s.is_switch() { x.round() } else { x });
    }

    /// One step of the D-pad or an encoder: switches move one position
    /// (wrapping), knobs by `sensitivity` of their range per detent.
    pub fn edit(&self, i: usize, delta: i32, sensitivity: f32) {
        if delta == 0 {
            return;
        }
        let s = &self.specs[i];
        if s.is_switch() {
            let n = s.choices.len() as i32;
            self.set(i, (self.raw_choice(i) as i32 + delta.signum()).rem_euclid(n) as f32);
        } else {
            self.set(i, self.raw(i) + accelerate(delta) * sensitivity * (s.max - s.min) * 0.05);
        }
    }

    pub fn reset(&self, i: usize) {
        self.set(i, self.specs[i].default);
    }

    /// The mod-bus input names this panel registers, for the manifest test.
    #[allow(dead_code)]
    pub fn mod_input_names(&self, app: &str) -> Vec<String> {
        self.specs.iter().filter(|s| s.modulated).map(|s| format!("{app}: {}", s.name)).collect()
    }
}

/// Runs an engine with a fixed sample rate and block size at the device's
/// rate: engine blocks are rendered on demand and read back with linear
/// interpolation, and the mono input is resampled to the engine's rate
/// on the way in. Allocates only in `new`.
pub struct RateBridge {
    engine_rate: f32,
    block: usize,
    /// Engine frames rendered but not yet consumed.
    rendered: Vec<[f32; 2]>,
    next_frame: usize,
    prev: [f32; 2],
    next: [f32; 2],
    frac: f32,
    /// Device-rate input history, read at `in_pos`.
    input: VecDeque<f32>,
    in_pos: f32,
    engine_in: Vec<f32>,
    primed: bool,
}

impl RateBridge {
    pub fn new(engine_rate: f32, block: usize) -> RateBridge {
        RateBridge {
            engine_rate,
            block,
            rendered: vec![[0.0; 2]; block],
            next_frame: block,
            prev: [0.0; 2],
            next: [0.0; 2],
            frac: 0.0,
            input: VecDeque::with_capacity(8192),
            in_pos: 0.0,
            engine_in: vec![0.0; block],
            primed: false,
        }
    }

    /// How many device samples the input path is delayed by.
    fn latency(block: usize, in_step: f32) -> usize {
        (block as f32 * in_step).ceil() as usize + 2
    }

    /// Fills `out` (stereo frames at `device_rate`) from `render`, which
    /// receives one engine block of input and fills one block of output.
    /// `input` is mono at the device rate, as long as `out`.
    pub fn process(&mut self, input: &[f32], out: &mut [[f32; 2]], device_rate: f32, mut render: impl FnMut(&[f32], &mut [[f32; 2]])) {
        let step = self.engine_rate / device_rate;
        let in_step = device_rate / self.engine_rate;
        if !self.primed {
            // Blocks are rendered as soon as the first of their frames is
            // needed, so a block's input reaches up to one block into the
            // future. Delaying the input by that much means it has always
            // arrived by the time it's read.
            self.primed = true;
            for _ in 0..Self::latency(self.block, in_step) {
                self.input.push_back(0.0);
            }
        }
        for (j, o) in out.iter_mut().enumerate() {
            if self.input.len() < self.input.capacity() {
                self.input.push_back(input.get(j).copied().unwrap_or(0.0));
            }
            self.frac += step;
            while self.frac >= 1.0 {
                self.frac -= 1.0;
                if self.next_frame >= self.block {
                    for k in 0..self.block {
                        let i0 = self.in_pos.floor() as usize;
                        let f = self.in_pos - i0 as f32;
                        let a = self.input.get(i0).or(self.input.back()).copied().unwrap_or(0.0);
                        let b = self.input.get(i0 + 1).copied().unwrap_or(a);
                        self.engine_in[k] = a + (b - a) * f;
                        self.in_pos += in_step;
                    }
                    // Drop input already read, keeping one sample for
                    // interpolation.
                    while self.in_pos >= 1.0 && self.input.len() > 1 {
                        self.input.pop_front();
                        self.in_pos -= 1.0;
                    }
                    render(&self.engine_in, &mut self.rendered);
                    self.next_frame = 0;
                }
                self.prev = self.next;
                self.next = self.rendered[self.next_frame];
                self.next_frame += 1;
            }
            for c in 0..2 {
                o[c] = self.prev[c] + (self.next[c] - self.prev[c]) * self.frac;
            }
        }
    }
}

/// A note event from the pads or a keyboard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoteEvent {
    pub note: u8,
    /// 0 for a release.
    pub velocity: u8,
}

/// Note events on their way from the UI thread to the audio thread. The
/// audio side only ever `try_lock`s, so a busy UI never stalls it.
pub struct NoteQueue(Mutex<VecDeque<NoteEvent>>);

impl Default for NoteQueue {
    /// Primed and sized here: the audio side `try_lock`s it, and a first lock or a first push would allocate.
    fn default() -> Self {
        Self(crate::util::primed_mutex(VecDeque::with_capacity(96)))
    }
}

impl NoteQueue {
    pub fn pop(&self) -> Option<NoteEvent> {
        self.0.try_lock().ok()?.pop_front()
    }
    pub fn push(&self, events: &[NoteEvent]) {
        if let Ok(mut q) = self.0.lock() {
            q.extend(events.iter().copied());
            while q.len() > 64 {
                q.pop_front();
            }
        }
    }
}

/// Turns the pads and the MIDI keys (which include notes other apps send
/// over the note bus) into note-on/off events and the set of held notes.
#[derive(Default)]
pub struct Keys {
    pub queue: Arc<NoteQueue>,
    prev_pads: [bool; 16],
    prev_midi: Vec<u8>,
    /// Held notes, oldest first.
    held: Vec<u8>,
    last: Option<u8>,
}

impl Keys {
    /// `pad_note` gives each physical pad's note.
    pub fn update(&mut self, input: &Input, pads_play: bool, pad_note: impl Fn(usize) -> u8) {
        let mut events = Vec::new();
        for i in 0..16 {
            let now = pads_play && input.grid[i];
            if now != self.prev_pads[i] {
                events.push(NoteEvent { note: pad_note(i), velocity: if now { 100 } else { 0 } });
            }
            self.prev_pads[i] = now;
        }
        self.prev_midi.resize(128, 0);
        for k in 0..128 {
            let v = input.midi_keys.0[k];
            if (v > 0) != (self.prev_midi[k] > 0) {
                events.push(NoteEvent { note: k as u8, velocity: v });
            }
            self.prev_midi[k] = v;
        }
        if events.is_empty() {
            return;
        }
        for e in &events {
            self.held.retain(|&n| n != e.note);
            if e.velocity > 0 {
                self.held.push(e.note);
                self.last = Some(e.note);
            }
        }
        self.queue.push(&events);
    }

    #[allow(dead_code)]
    pub fn pop(&self) -> Option<NoteEvent> {
        self.queue.pop()
    }

    /// The most recent note played, held or not.
    pub fn last_note(&self) -> Option<u8> {
        self.last
    }
    pub fn held(&self) -> &[u8] {
        &self.held
    }
}

/// A module's CV outputs, each patchable to any app's mod input (the same
/// App / Input rows as Turing Machine's outputs).
pub struct CvOuts {
    #[allow(dead_code)]
    pub names: &'static [&'static str],
    /// 0 = not patched, else mod-bus index + 1.
    targets: Vec<AtomicUsize>,
    /// Each output's place on the bus's source list, once the module has
    /// published them: any dial can be moved by one (see `ModBus::declare_source`).
    sources: Vec<usize>,
}

impl CvOuts {
    pub fn new(names: &'static [&'static str]) -> CvOuts {
        CvOuts { names, targets: names.iter().map(|_| AtomicUsize::new(0)).collect(), sources: Vec::new() }
    }

    /// Publishes every output as a modulation source named "App: Output", so
    /// a dial's mod sheet can pick it whether or not it is patched here.
    pub fn publishing(mut self, app: &str, bus: &ModBus) -> CvOuts {
        self.sources = self.names.iter().filter_map(|n| bus.declare_source("", &format!("{app}: {n}"))).collect();
        self
    }

    /// What the outputs are moving, for the module's own screen; empty if nothing.
    pub fn moving(&self, bus: &ModBus) -> String {
        let patched: Vec<usize> = (0..self.names.len()).map(|i| self.target(i)).collect();
        bus.moving_text(self.names, &self.sources, &patched)
    }

    pub fn target(&self, i: usize) -> usize {
        self.targets[i].load(Ordering::Relaxed)
    }

    pub fn any(&self) -> bool {
        self.targets.iter().any(|t| t.load(Ordering::Relaxed) > 0)
    }

    pub fn app_label(&self, bus: &ModBus, i: usize) -> String {
        crate::modbus::Patch::app_label(bus, self.target(i))
    }

    pub fn input_label(&self, bus: &ModBus, i: usize) -> String {
        crate::modbus::Patch::input_label(bus, self.target(i))
    }

    pub fn step_app(&self, bus: &ModBus, i: usize, d: i32) {
        self.targets[i].store(crate::modbus::Patch::step_app(bus, self.target(i), d), Ordering::Relaxed);
    }

    pub fn step_input(&self, bus: &ModBus, i: usize, d: i32) {
        self.targets[i].store(crate::modbus::Patch::step_input(bus, self.target(i), d), Ordering::Relaxed);
    }

    pub fn clear(&self, i: usize) {
        self.targets[i].store(0, Ordering::Relaxed);
    }

    /// Writes output `i`'s value (0..1 or -1..1) into its patched input.
    pub fn send(&self, bus: &ModBus, i: usize, value: f32) {
        if let Some(s) = self.sources.get(i) {
            bus.set_source(*s, value);
        }
        let t = self.target(i);
        if t > 0 {
            if let Some(h) = bus.get(t - 1) {
                h.set(value);
            }
        }
    }
}

/// The note a physical pad plays: chromatic from C3, bottom-left up,
/// shifted by octaves.
pub fn pad_note(pad: usize, octave: i32) -> u8 {
    (48 + crate::app::play_kit::pad_rank(pad) as i32 + octave * 12).clamp(0, 127) as u8
}

pub fn semitones(v: f32) -> String {
    format!("{v:+.0} st")
}

pub fn octaves(v: f32) -> String {
    format!("{:+}", v.round() as i32)
}

// ------------------------------------------------------------ app shell

use crate::app::play_kit::{self as kit, KitConfig, PlayHost, PlayKit};
use crate::app::App;
use crate::audio::AudioProcessor;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::paramlist::ParamList;
use crate::spleen_fonts::{SPLEEN_16X32, SPLEEN_6X12};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use embedded_graphics::text::Text;

/// A module's own output, kept for the screen: the last few thousand samples
/// (for a scope) and a two-second history of block means (for envelopes and
/// LFOs). Written by the audio thread through atomics, read by the UI; no
/// locks, no allocation after `new`.
pub struct Scope {
    ring: Vec<AtomicU32>,
    pos: AtomicUsize,
    hist: Vec<AtomicU32>,
    hpos: AtomicUsize,
    peak: AtomicU32,
}

const SCOPE_RING: usize = 4096;
const SCOPE_HIST: usize = 240;
/// Samples per history point: about 8 ms, so the history spans about 2 s.
pub const SCOPE_BLOCK: usize = 400;

impl Scope {
    pub fn new() -> Scope {
        let zeros = |n: usize| (0..n).map(|_| AtomicU32::new(0)).collect::<Vec<_>>();
        Scope { ring: zeros(SCOPE_RING), pos: AtomicUsize::new(0), hist: zeros(SCOPE_HIST), hpos: AtomicUsize::new(0), peak: AtomicU32::new(0) }
    }

    fn push(&self, s: f32) {
        let p = self.pos.load(Ordering::Relaxed);
        self.ring[p % SCOPE_RING].store(s.to_bits(), Ordering::Relaxed);
        self.pos.store(p.wrapping_add(1), Ordering::Release);
    }

    fn push_hist(&self, v: f32) {
        let p = self.hpos.load(Ordering::Relaxed);
        self.hist[p % SCOPE_HIST].store(v.to_bits(), Ordering::Relaxed);
        self.hpos.store(p.wrapping_add(1), Ordering::Release);
    }

    /// Output peak, 0..1, falling away when the sound stops.
    pub fn peak(&self) -> f32 {
        f32::from_bits(self.peak.load(Ordering::Relaxed))
    }

    /// `n` points of the trace, -1..1. History mode is the last ~2 s of block
    /// means; otherwise a steady window of the waveform, started at a rising
    /// zero crossing so a held note stands still.
    pub fn trace(&self, history: bool, n: usize) -> Vec<f32> {
        if history {
            let end = self.hpos.load(Ordering::Acquire);
            let take = SCOPE_HIST.min(n);
            return (0..take)
                .map(|i| f32::from_bits(self.hist[(end + SCOPE_HIST - take + i) % SCOPE_HIST].load(Ordering::Relaxed)).clamp(-1.0, 1.0))
                .collect();
        }
        let end = self.pos.load(Ordering::Acquire);
        let at = |i: usize| f32::from_bits(self.ring[(end + SCOPE_RING - SCOPE_RING / 2 + i) % SCOPE_RING].load(Ordering::Relaxed));
        // Look for a rising crossing in the first part of the older half.
        let window = n * 3;
        let mut start = 0;
        for i in 1..(SCOPE_RING / 2 - window).max(2) {
            if at(i - 1) <= 0.0 && at(i) > 0.0 {
                start = i;
                break;
            }
        }
        (0..n).map(|i| at(start + i * 3).clamp(-1.0, 1.0)).collect()
    }

    /// The last 1024 samples, oldest first.
    fn recent(&self) -> Vec<f32> {
        let end = self.pos.load(Ordering::Acquire);
        (0..SPECTRUM_WINDOW).map(|i| f32::from_bits(self.ring[(end + SCOPE_RING - SPECTRUM_WINDOW + i) % SCOPE_RING].load(Ordering::Relaxed))).collect()
    }

    /// Magnitude (0..1) of the output at `hz`, over the last 1024 samples:
    /// Goertzel on a Hann window.
    pub fn magnitude_at(&self, hz: f32, sample_rate: f32) -> f32 {
        let x = self.recent();
        Self::goertzel(&x, hz, sample_rate)
    }

    fn goertzel(x: &[f32], hz: f32, sample_rate: f32) -> f32 {
        let n = x.len();
        let w = std::f32::consts::TAU * hz / sample_rate;
        let coeff = 2.0 * w.cos();
        let (mut s1, mut s2) = (0.0f32, 0.0f32);
        for (i, v) in x.iter().enumerate() {
            let hann = 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos();
            let s0 = v * hann + coeff * s1 - s2;
            s2 = s1;
            s1 = s0;
        }
        let power = s1 * s1 + s2 * s2 - coeff * s1 * s2;
        (power.max(0.0).sqrt() / n as f32 * 4.0).min(1.0)
    }

    /// `bins` magnitudes (0..1) of the output, log-spaced from 40 Hz to 12 kHz,
    /// over the last 1024 samples. Real, and cheap enough for every frame.
    pub fn spectrum(&self, bins: usize, sample_rate: f32) -> Vec<f32> {
        let x = self.recent();
        if x.iter().all(|v| v.abs() < 1e-5) {
            return vec![0.0; bins];
        }
        let mags: Vec<f32> = (0..bins)
            .map(|k| {
                let f = 40.0 * (300.0f32).powf(k as f32 / (bins.max(2) - 1) as f32);
                Self::goertzel(&x, f, sample_rate)
            })
            .collect();
        // Relative to the strongest bin, so a quiet note still shows its shape.
        let top = mags.iter().fold(1e-4f32, |m, v| m.max(*v));
        mags.iter().map(|m| (m / top).sqrt()).collect()
    }

    /// One period of the output at `hz`, `n` points, -1..1, started at a
    /// rising zero crossing so the shape stands still while a note is held.
    pub fn cycle(&self, hz: f32, sample_rate: f32, n: usize) -> Vec<f32> {
        let period = (sample_rate / hz.max(1.0)).clamp(2.0, (SCOPE_RING / 2) as f32);
        let end = self.pos.load(Ordering::Acquire);
        let at = |i: usize| f32::from_bits(self.ring[(end + SCOPE_RING - SCOPE_RING / 2 + i) % SCOPE_RING].load(Ordering::Relaxed));
        let mut start = 0;
        for i in 1..(SCOPE_RING / 2 - period as usize - 2).max(2) {
            if at(i - 1) <= 0.0 && at(i) > 0.0 {
                start = i;
                break;
            }
        }
        let raw: Vec<f32> = (0..n)
            .map(|k| {
                let t = start as f32 + k as f32 * period / n as f32;
                let (i, f) = (t as usize, t.fract());
                at(i) * (1.0 - f) + at(i + 1) * f
            })
            .collect();
        // Shown at full height whatever the level; silence stays flat.
        let peak = raw.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let gain = if peak > 1e-3 { 0.92 / peak } else { 0.0 };
        raw.iter().map(|v| (v * gain).clamp(-1.0, 1.0)).collect()
    }
}

const SPECTRUM_WINDOW: usize = 1024;

/// A two-second history of several outputs at once (a module's CV lanes),
/// written by the audio thread one point per block, read by the screen.
pub struct Lanes {
    data: Vec<AtomicU32>,
    pos: AtomicUsize,
    lanes: usize,
}

pub const LANE_LEN: usize = 240;

impl Lanes {
    pub fn new(lanes: usize) -> Lanes {
        Lanes { data: (0..lanes * LANE_LEN).map(|_| AtomicU32::new(0)).collect(), pos: AtomicUsize::new(0), lanes }
    }

    /// Records one point of every lane (`values.len()` should be `lanes`).
    pub fn push(&self, values: &[f32]) {
        let p = self.pos.load(Ordering::Relaxed) % LANE_LEN;
        for (l, v) in values.iter().enumerate().take(self.lanes) {
            self.data[l * LANE_LEN + p].store(v.to_bits(), Ordering::Relaxed);
        }
        self.pos.store(self.pos.load(Ordering::Relaxed).wrapping_add(1), Ordering::Release);
    }

    /// Lane `l`, oldest first.
    pub fn lane(&self, l: usize) -> Vec<f32> {
        let end = self.pos.load(Ordering::Acquire);
        (0..LANE_LEN).map(|i| f32::from_bits(self.data[l * LANE_LEN + (end + i) % LANE_LEN].load(Ordering::Relaxed))).collect()
    }

    pub fn all(&self) -> Vec<Vec<f32>> {
        (0..self.lanes).map(|l| self.lane(l)).collect()
    }
}

/// What a module's `model` can look at besides its own settings: the
/// output scope and the keys being played.
pub struct View<'a> {
    pub scope: &'a Scope,
    pub keys: &'a Keys,
}

impl View<'_> {
    /// The note being played (the newest held one, else the last played).
    pub fn note(&self) -> Option<u8> {
        self.keys.held().last().copied().or(self.keys.last_note())
    }
    pub fn hz(&self) -> Option<f32> {
        self.note().map(|n| 440.0 * 2f32.powf((n as f32 - 69.0) / 12.0))
    }
}

/// What `Module::model` returns: 8 line, 9 filled line, 10 level bars (the
/// curve's y values), with the x range `hi` picked out in the accent.
#[derive(Default)]
pub struct Model {
    pub kind: u8,
    pub curve: Vec<[f32; 2]>,
    pub hi: [f32; 2],
    pub left: String,
    pub right: String,
    /// Secondary data for the picture (other lanes, a spectrum).
    pub extras: Vec<Vec<f32>>,
    /// Replaces the scope trace when the picture is not of the scope.
    pub trace: Option<Vec<f32>>,
}

/// Wraps a module's processor and feeds its output to a `Scope`.
pub(crate) struct ScopeTap {
    pub(crate) inner: Box<dyn AudioProcessor>,
    scope: Arc<Scope>,
    acc: f32,
    count: usize,
}

impl AudioProcessor for ScopeTap {
    fn is_active(&self) -> bool {
        self.inner.is_active()
    }
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        self.inner.process(buffer, channels, sample_rate);
        let ch = channels.max(1);
        let mut peak = 0.0f32;
        for frame in buffer.chunks_exact(ch) {
            let s = frame[0];
            peak = peak.max(s.abs());
            self.scope.push(s);
            self.acc += s;
            self.count += 1;
            if self.count == SCOPE_BLOCK {
                self.scope.push_hist(self.acc / SCOPE_BLOCK as f32);
                self.acc = 0.0;
                self.count = 0;
            }
        }
        let held = f32::from_bits(self.scope.peak.load(Ordering::Relaxed)) * 0.9;
        self.scope.peak.store(held.max(peak).to_bits(), Ordering::Relaxed);
    }
}

/// What a module app supplies; `MiApp` does the rest (play view, menu,
/// screen, pads as keys).
pub trait Module: 'static {
    const NAME: &'static str;
    /// Background, title ink, accent, dim -- every app has its own.
    const PALETTE: [Rgb565; 4];
    fn controls(&self) -> &Controls;
    fn kit_config(&self) -> KitConfig;
    /// Whether the KEYS layer exists (the pads play notes).
    fn plays_notes(&self) -> bool {
        true
    }
    /// Octave shift for the pads, if the panel has one.
    fn octave(&self) -> i32 {
        0
    }
    /// Menu rows after the panel's controls: (name, value).
    fn extra_rows(&self) -> Vec<(String, String)> {
        Vec::new()
    }
    /// How each of `extra_rows` is drawn (same order). Default: what the value's text says about itself; a
    /// module whose extra rows carry a range (the settings listed under a note source's Plays row) answers
    /// with it.
    fn extra_shapes(&self) -> Vec<crate::app::RowShape> {
        crate::app::shapes_from_text(&self.extra_rows().into_iter().map(|(a, b)| (a, b, false)).collect::<Vec<_>>())
    }
    fn edit_extra(&mut self, _i: usize, _delta: i32) {}
    /// A cable (or the default test tone) into audio input `port`; false = this module takes no audio.
    fn set_audio_input(&mut self, _port: usize, _source: Option<usize>) -> bool {
        false
    }
    /// What audio input `port` hears now (see `App::audio_input_source`).
    fn audio_input_source(&self, _port: usize) -> Option<Option<usize>> {
        None
    }
    fn reset_extra(&mut self, _i: usize) {}
    /// Whether the extra rows lead the menu (a note source's Plays row and
    /// the instrument's settings under it belong at the top).
    fn extras_first(&self) -> bool {
        false
    }
    /// Once per frame, after the keys have been read.
    fn update(&mut self, _keys: &Keys) {}
    fn processor(&mut self, notes: Arc<NoteQueue>) -> Box<dyn AudioProcessor>;
    /// What this module's outputs are moving right now ("X1 \u{2192} Plaits: Pulse W"),
    /// empty when it moves nothing or is not a modulation source.
    fn moving(&self) -> String {
        String::new()
    }
    /// The play view's status line.
    fn line(&self, keys: &Keys) -> String {
        keys.held().iter().rev().take(4).map(|&n| crate::util::note_name(n as i32)).collect::<Vec<_>>().join(" ")
    }
    /// Bars for the right-hand panel: (label, 0..1 or -1..1).
    fn meters(&self) -> Vec<(String, f32)> {
        Vec::new()
    }
    fn background(&mut self) {}
    fn needs_background_audio(&self) -> bool {
        false
    }
    fn running(&self) -> Option<bool> {
        None
    }
    fn toggle_running(&mut self) {}
    fn hint(&self) -> &'static str {
        "\u{25C0}\u{25B6} DIAL \u{B7} R1 MENU"
    }
    /// Whether the screen's graph shows the last two seconds (an envelope or
    /// LFO output) instead of a scope of the waveform.
    fn graph_history(&self) -> bool {
        false
    }
    /// A picture drawn from the module's settings instead of its output
    /// (an envelope's shape, a segment chain, a pair of level bars).
    fn model(&self, _view: &View) -> Option<Model> {
        None
    }
    /// Which picture the screen draws (see `RoveExtra::graph`): 0 scope.
    fn graph_kind(&self) -> u8 {
        0
    }
    /// The module's coloured selector LEDs (rgb) and which one is lit.
    fn selector(&self) -> (Vec<u32>, i32) {
        (Vec::new(), -1)
    }
    /// The small-capitals line over the title: what kind of module this is.
    fn kicker(&self) -> &'static str {
        match Self::NAME {
            "Rings" => "RESONATOR",
            "Braids" => "MACRO OSCILLATOR",
            "Elements" => "PHYSICAL MODELING",
            "Stages" => "SEGMENT GENERATOR",
            "Tides" => "FUNCTION GENERATOR",
            "Peaks" => "TWO FUNCTION PROCESSORS",
            "Marbles" => "RANDOM SAMPLER",
            "Streams" => "DYNAMICS GATE",
            _ => "MUTABLE INSTRUMENTS",
        }
    }
    /// The panel's headline: the model, mode or what's playing.
    #[allow(dead_code)] // Slint GUI only
    fn title(&self) -> String {
        Self::NAME.to_string()
    }
    /// The module's slide (the shared `slide_kit` look), if it has one: its pages, pictures and presets.
    fn slide(&self) -> Option<&'static crate::ui_kit::slide_kit::SlideSpec> {
        None
    }
}

pub struct MiApp<M: Module> {
    pub m: M,
    pub kit: PlayKit,
    pub keys: Keys,
    list: ParamList,
    sensitivity: Arc<AtomicF32>,
    nav_speed: Arc<AtomicF32>,
    scope: Arc<Scope>,
    /// The slide (`slide_kit`), for a module that has one.
    slide: Option<crate::ui_kit::slide_kit::Slide>,
    /// A finger on a slider of an extra row (where it was last, what it has moved since a step).
    slide_acc: (f32, f32),
}

/// The slide's view of a module: its controls, then its extra rows (the audio inputs and the like), which a
/// slider steps through (K2, the D-pad, the platter, or a finger dragged far enough).
struct SlideHost<'a, M: Module>(&'a mut MiApp<M>);

impl<M: Module> PlayHost for SlideHost<'_, M> {
    fn kit_control_count(&self) -> usize {
        self.0.m.controls().len() + self.0.m.extra_rows().len()
    }
    fn kit_label(&self, i: usize) -> String {
        let n = self.0.m.controls().len();
        if i < n { self.0.kit_label(i) } else { self.0.m.extra_rows().get(i - n).map(|r| r.0.clone()).unwrap_or_default() }
    }
    fn kit_value(&self, i: usize) -> String {
        let n = self.0.m.controls().len();
        if i < n { self.0.kit_value(i) } else { self.0.m.extra_rows().get(i - n).map(|r| r.1.clone()).unwrap_or_default() }
    }
    fn kit_norm(&self, i: usize) -> Option<f32> {
        if i < self.0.m.controls().len() { self.0.kit_norm(i) } else { None }
    }
    fn kit_stepped(&self, i: usize) -> bool {
        i >= self.0.m.controls().len() || self.0.kit_stepped(i)
    }
    fn kit_steps(&self, i: usize) -> usize {
        if i < self.0.m.controls().len() { self.0.kit_steps(i) } else { 0 }
    }
    fn kit_edit(&mut self, i: usize, delta: i32) {
        let n = self.0.m.controls().len();
        if i < n { self.0.kit_edit(i, delta) } else { self.0.m.edit_extra(i - n, delta) }
    }
    fn kit_reset(&mut self, i: usize) {
        let n = self.0.m.controls().len();
        if i < n { self.0.kit_reset(i) } else { self.0.m.reset_extra(i - n) }
    }
    fn kit_set_norm(&mut self, i: usize, v: f32) {
        let n = self.0.m.controls().len();
        if i < n {
            return self.0.kit_set_norm(i, v);
        }
        // a finger dragged along an extra row steps it
        let (last, acc) = self.0.slide_acc;
        // a new touch (the finger landed far from the last one) steps once, up from the top half, down from the bottom
        if (v - last).abs() > 0.5 {
            self.0.slide_acc = (v, 0.0);
            self.0.m.edit_extra(i - n, if v > 0.5 { 1 } else { -1 });
            return;
        }
        let acc = acc + (v - last);
        self.0.slide_acc = (v, acc);
        if acc.abs() >= 0.15 {
            self.0.m.edit_extra(i - n, if acc > 0.0 { 1 } else { -1 });
            self.0.slide_acc = (v, 0.0);
        }
    }
}

impl<M: Module> MiApp<M> {
    pub fn new(m: M, sensitivity: Arc<AtomicF32>, nav_speed: Arc<AtomicF32>) -> Self {
        let kit = PlayKit::new(m.kit_config(), !cfg!(test));
        let slide = m.slide().map(crate::ui_kit::slide_kit::Slide::new);
        MiApp { m, kit, keys: Keys::default(), list: ParamList::new(), sensitivity, nav_speed, scope: Arc::new(Scope::new()), slide, slide_acc: (0.0, 0.0) }
    }

    /// Points the slide's theme file at another folder (tests).
    #[allow(dead_code)]
    pub fn set_slide_dir(&mut self, dir: std::path::PathBuf) {
        if let Some(s) = self.slide.as_mut() {
            s.set_dir(dir);
        }
    }

    /// One frame with the slide up: the play kit and the keys as ever, with the knobs and D-pad left to the slide.
    fn tick_slide(&mut self, input: &Input) {
        use crate::ui_kit::slide_kit::Slide;
        self.kit.menu = false;
        let stripped = Slide::strip(input);
        let mut play = std::mem::take(&mut self.kit);
        let step = play.tick(self, &stripped);
        self.kit = play;
        let octave = self.m.octave();
        let pads_play = self.m.plays_notes() && step.native.is_some();
        let mut keyed = step.input;
        keyed.midi_keys = input.midi_keys;
        self.keys.update(&keyed, pads_play, |p| pad_note(p, octave));
        self.m.update(&self.keys);
        if let Some(mut s) = self.slide.take() {
            s.tick(&mut SlideHost(self), input);
            self.slide = Some(s);
        }
    }

    /// What the slide's pictures read besides the controls.
    fn slide_live(&self) -> crate::ui_kit::slide_kit::Live {
        let model = self.m.model(&View { scope: &self.scope, keys: &self.keys });
        let (lanes, curve, trace) = match model {
            Some(m) => (m.extras, m.curve.iter().map(|p| p[1]).collect(), m.trace.unwrap_or_default()),
            None => (Vec::new(), Vec::new(), Vec::new()),
        };
        let trace = if trace.is_empty() { self.scope.trace(self.m.graph_history(), 240) } else { trace };
        crate::ui_kit::slide_kit::Live { meters: self.m.meters(), lanes, curve, trace, status: self.kit.status().to_string(), running: self.m.running() }
    }

    fn rows(&self) -> Vec<(String, String)> {
        let c = self.m.controls();
        let controls = (0..c.len()).map(|i| (c.specs[i].name.to_string(), c.text(i)));
        let extra = self.m.extra_rows();
        if self.m.extras_first() {
            extra.into_iter().chain(controls).collect()
        } else {
            controls.chain(extra).collect()
        }
    }

    /// Menu row `i` as `Ok(control)` or `Err(extra row)`.
    fn locate(&self, i: usize) -> Result<usize, usize> {
        let n = self.m.controls().len();
        if self.m.extras_first() {
            let k = self.m.extra_rows().len();
            if i < k { Err(i) } else { Ok(i - k) }
        } else if i < n {
            Ok(i)
        } else {
            Err(i - n)
        }
    }

    fn edit_row(&mut self, i: usize, delta: i32) {
        match self.locate(i) {
            Ok(c) => self.m.controls().edit(c, delta, self.sensitivity.get()),
            Err(e) => self.m.edit_extra(e, delta),
        }
    }

    fn reset_row(&mut self, i: usize) {
        match self.locate(i) {
            Ok(c) => self.m.controls().reset(c),
            Err(e) => self.m.reset_extra(e),
        }
    }
}

impl<M: Module> PlayHost for MiApp<M> {
    fn kit_control_count(&self) -> usize {
        self.m.controls().len()
    }
    fn kit_label(&self, i: usize) -> String {
        self.m.controls().specs[i].name.to_string()
    }
    fn kit_value(&self, i: usize) -> String {
        self.m.controls().text(i)
    }
    fn kit_norm(&self, i: usize) -> Option<f32> {
        Some(self.m.controls().norm(i))
    }
    fn kit_stepped(&self, i: usize) -> bool {
        self.m.controls().specs[i].is_switch()
    }
    fn kit_steps(&self, i: usize) -> usize {
        self.m.controls().specs[i].choices.len()
    }
    fn kit_edit(&mut self, i: usize, delta: i32) {
        self.m.controls().edit(i, delta, self.sensitivity.get());
    }
    fn kit_reset(&mut self, i: usize) {
        self.m.controls().reset(i);
    }
    fn kit_set_norm(&mut self, i: usize, v: f32) {
        self.m.controls().set_norm(i, v);
    }
    fn kit_line(&self) -> String {
        self.m.line(&self.keys)
    }
    fn kit_pad_label(&self, _layer: u8, pad: usize) -> String {
        crate::util::note_name(pad_note(pad, self.m.octave()) as i32)
    }
    fn kit_pad_color(&self, _layer: u8, pad: usize, held: bool) -> crate::led_output::PadColor {
        use crate::led_output::PadColor;
        if held {
            PadColor::Green
        } else if pad_note(pad, self.m.octave()) % 12 == 0 {
            PadColor::Blue
        } else {
            PadColor::Off
        }
    }
}

impl<M: Module> App for MiApp<M> {
    fn set_audio_input(&mut self, port: usize, source: Option<usize>) -> bool {
        self.m.set_audio_input(port, source)
    }
    fn audio_input_source(&self, port: usize) -> Option<Option<usize>> {
        self.m.audio_input_source(port)
    }
    fn instrument_settings(&self) -> Vec<crate::app::Setting> {
        crate::app::play_kit::settings_of(self)
    }
    fn setting_shapes(&self) -> Vec<crate::app::RowShape> {
        crate::app::play_kit::setting_shapes_of(self)
    }
    fn instance_params(&self) -> Vec<crate::app::Param> {
        crate::app::play_kit::params_of(self)
    }
    fn restore_params(&mut self, saved: &[crate::app::Param]) {
        crate::app::play_kit::restore_in(self, saved)
    }
    fn controller_settings(&self) -> Option<Vec<crate::app::Setting>> { Some(self.instrument_settings()) }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        crate::app::play_kit::adjust_in(self, index, delta)
    }
    fn supports_pad_lock(&self) -> bool {
        true
    }
    fn play_surface(&self) -> bool {
        true
    }
    fn play_column(&self) -> Option<crate::app::PlayColumn> {
        (!self.kit.menu).then(|| self.kit.column(self))
    }
    fn grid_mode_label(&self) -> Option<&'static str> {
        Some(self.kit.layer_label())
    }
    fn toggle_grid_mode(&mut self) {
        self.kit.next_layer();
    }
    fn grid_led_overlay(&self) -> [crate::led_output::PadColor; 16] {
        self.kit.led_overlay(self)
    }
    fn running(&self) -> Option<bool> {
        self.m.running()
    }
    fn toggle_running(&mut self) {
        self.m.toggle_running();
    }
    fn needs_background_audio(&self) -> bool {
        self.m.needs_background_audio()
    }
    fn background_tick(&mut self) {
        self.m.background();
    }

    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        self.rows().into_iter().map(|(a, b)| (a, b, false)).collect()
    }
    fn slint_row_shapes(&self) -> Vec<crate::app::RowShape> {
        use crate::app::RowShape;
        // A knob is where it sits between its own min and max; a switch is its position among its choices.
        let c = self.m.controls();
        let controls = (0..c.len()).map(|i| {
            let s = &c.specs[i];
            if s.is_switch() { RowShape::choice(c.raw_choice(i), s.choices.len()) } else { RowShape::Slider(c.norm(i).clamp(0.0, 1.0)) }
        });
        let extra: Vec<RowShape> = self.m.extra_shapes();
        if self.m.extras_first() { extra.into_iter().chain(controls).collect() } else { controls.chain(extra).collect() }
    }
    fn slint_selected(&self) -> usize {
        self.list.selected
    }
    fn slint_windowed_rows(&mut self, visible: usize) -> (Vec<(String, String, bool)>, usize, bool, bool) {
        let rows = self.slint_rows();
        if rows.is_empty() || visible == 0 {
            return (rows, 0, false, false);
        }
        let (start, end) = self.list.centered_scroll_window(visible, rows.len());
        (rows[start..end].to_vec(), self.list.selected - start, start > 0, end < rows.len())
    }

    fn wants_fullscreen(&self) -> bool {
        self.slide.is_some()
    }
    fn wide(&self) -> Option<&'static crate::ui_kit::pan::WideSpec> {
        self.slide.as_ref().map(|s| s.spec.wide)
    }
    fn paint_window(&mut self, _view_x: i32, _w: i32, _h: i32) -> Vec<u8> {
        let live = self.slide_live();
        match self.slide.take() {
            Some(s) => {
                let out = s.paint(&SlideHost(self), live);
                self.slide = Some(s);
                out
            }
            None => Vec::new(),
        }
    }
    fn slint_pointer_wide(&mut self, x: f32, y: f32, _view_x: f32) -> bool {
        match self.slide.take() {
            Some(mut s) => {
                let r = s.pointer(&mut SlideHost(self), x, y);
                self.slide = Some(s);
                r
            }
            None => false,
        }
    }
    fn wide_modal(&self) -> bool {
        self.slide.is_some()
    }
    /// A double tap on a menu row: with the slide up the knobs are the slide's, so the row is put back exactly
    /// (the shell checks that it landed on the starting value, else it steps).
    fn reset_row(&mut self, row: usize) -> bool {
        if self.slide.is_none() {
            return false;
        }
        MiApp::<M>::reset_row(self, row);
        true
    }
    fn platter(&self) -> Option<crate::platter::Motor> {
        self.slide.as_ref().map(|s| s.motor)
    }

    fn slint_extra(&mut self) -> crate::app::SlintExtra {
        if self.slide.is_some() {
            return match crate::ui_kit::pan::rest_picture(self, 0) {
                Some(e) => crate::app::SlintExtra::Screen(e),
                None => crate::app::SlintExtra::None,
            };
        }
        // Playing: the Rove instrument screen. The menu keeps its list.
        if !self.kit.menu {
            let col = self.kit.column(self);
            let history = self.m.graph_history();
            let peak = self.scope.peak().clamp(0.0, 1.0);
            let db = if peak > 0.0001 { 20.0 * peak.log10() } else { -60.0 };
            let (leds, led_active) = self.m.selector();
            let model = self.m.model(&View { scope: &self.scope, keys: &self.keys });
            let trace = match model.as_ref().and_then(|m| m.trace.clone()) {
                Some(t) => t,
                None => self.scope.trace(history, 240),
            };
            return crate::app::SlintExtra::Rove(crate::app::RoveExtra {
                graph: model.as_ref().map(|m| m.kind).unwrap_or_else(|| self.m.graph_kind()),
                curve: model.as_ref().map(|m| m.curve.clone()).unwrap_or_default(),
                curve_hi: model.as_ref().map(|m| m.hi).unwrap_or([-1.0, -1.0]),
                extras: model.as_ref().map(|m| m.extras.clone()).unwrap_or_default(),
                leds,
                led_active,
                action: if matches!(M::NAME, "Rings" | "Elements" | "Braids") { "PRESETS".into() } else { String::new() },
                grains: Vec::new(),
                kicker: self.m.kicker().to_string(),
                title: self.m.title(),
                layer: col.layer,
                trace,
                tag_left: model.as_ref().map(|m| m.left.clone()).unwrap_or_else(|| "OUTPUT".into()),
                tag_right: model.as_ref().map(|m| m.right.clone()).unwrap_or_else(|| if history { "LAST 2 S" } else { "SCOPE" }.into()),
                dials: col.dials,
                footer: { let moving = self.m.moving(); if moving.is_empty() { self.m.line(&self.keys) } else { moving } },
                level: ((db + 48.0) / 48.0).clamp(0.0, 1.0),
                level_text: format!("{db:.1} dB"),
            ..Default::default()
        });
        }
        // The R1 menu is for functionality only: no visualiser beside it.
        crate::app::SlintExtra::None
    }

    fn tick(&mut self, input: &Input) {
        if self.slide.is_some() {
            self.tick_slide(input);
            return;
        }
        let mut play = std::mem::take(&mut self.kit);
        let step = play.tick(self, input);
        self.kit = play;
        let octave = self.m.octave();
        let pads_play = self.m.plays_notes() && step.native.is_some();
        // Notes from a keyboard or the note bus play at their own pitch,
        // whatever the pads are doing.
        let mut keyed = step.input;
        keyed.midi_keys = input.midi_keys;
        self.keys.update(&keyed, pads_play, |p| pad_note(p, octave));
        self.m.update(&self.keys);

        if step.menu {
            let input = &step.input;
            let n = self.rows().len();
            self.list.navigate_input(input, n, self.nav_speed.get() as i32);
            let sel = self.list.selected.min(n.saturating_sub(1));
            self.edit_row(sel, input.knob2);
            if input.knob2_press {
                self.reset_row(sel);
            }
        }
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        let inner = self.m.processor(Arc::clone(&self.keys.queue));
        Some(Box::new(ScopeTap { inner, scope: Arc::clone(&self.scope), acc: 0.0, count: 0 }))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        let [bg, ink, accent, dim] = M::PALETTE;
        Rectangle::new(Point::new(0, 0), Size::new(WIDTH as u32, HEIGHT as u32)).into_styled(PrimitiveStyle::with_fill(bg)).draw(fb).ok();
        Text::new(M::NAME, Point::new(16, 30), MonoTextStyle::new(&SPLEEN_16X32, ink)).draw(fb).ok();
        let small = MonoTextStyle::new(&SPLEEN_6X12, dim);
        if self.kit.menu {
            let rows = self.rows();
            self.list.draw_themed(fb, 16, 44, 24, 10, &rows, bg, dim, accent);
        } else if let Some(col) = self.play_column() {
            let pal = kit::draw::Palette { bg, ink, accent, dim, faint: dim };
            kit::draw::column(fb, &col, 16, 40, 350, 280, pal);
        }
        // Right: the module's outputs as bars.
        let meters = self.m.meters();
        let ink_style = MonoTextStyle::new(&SPLEEN_6X12, ink);
        for (k, (label, v)) in meters.iter().enumerate().take(12) {
            let y = 60 + k as i32 * 22;
            Text::new(label, Point::new(390, y + 9), ink_style).draw(fb).ok();
            Rectangle::new(Point::new(470, y), Size::new(150, 10)).into_styled(PrimitiveStyle::with_stroke(dim, 1)).draw(fb).ok();
            let v = v.clamp(-1.0, 1.0);
            let (x0, w) = if v >= 0.0 { (470, (v * 150.0) as i32) } else { (470 + 75 + (v * 75.0) as i32, (-v * 75.0) as i32) };
            if w > 0 {
                Rectangle::new(Point::new(x0, y + 1), Size::new(w as u32, 8)).into_styled(PrimitiveStyle::with_fill(accent)).draw(fb).ok();
            }
        }
        let hint = if self.kit.menu { "U/D: browse   L/R: change   L1+SELECT: reset   R1: play" } else { self.m.hint() };
        Text::new(hint, Point::new(16, 337), small).draw(fb).ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static SPECS: [Spec; 2] = [Spec::knob("Tone", 0.5), Spec::switch("Mode", &["A", "B", "C"], 1)];

    static SCALED: [Spec; 1] = [Spec::knob("Gain", 0.5).scaled()];

    #[test]
    fn a_scaled_knob_multiplies_its_cv_and_a_plain_one_adds() {
        let bus = ModBus::new();
        let c = Controls::new(&SCALED, "Amp", &bus);
        let idx = bus.index_of("Amp: Gain").unwrap();
        bus.get(idx).unwrap().set(0.5);
        assert!((c.get(0) - 0.75).abs() < 1e-6, "0.5 x (1 + 0.5)");
        bus.get(idx).unwrap().set(-1.0);
        assert!(c.get(0).abs() < 1e-6, "-1 closes it");
        c.set(0, 0.0);
        bus.get(idx).unwrap().set(1.0);
        assert!(c.get(0).abs() < 1e-6, "a knob at zero stays at zero: a VCA with its gain down is shut");
        assert!((c.raw(0)).abs() < 1e-6);
    }

    #[test]
    fn controls_edit_wrap_and_modulate() {
        let bus = ModBus::new();
        let c = Controls::new(&SPECS, "Test", &bus);
        assert_eq!(c.text(0), "50%");
        assert_eq!(c.text(1), "B");
        c.edit(1, 1, 0.1);
        c.edit(1, 1, 0.1);
        assert_eq!(c.text(1), "A", "switches wrap");
        let idx = bus.index_of("Test: Tone").expect("knobs are mod inputs");
        bus.get(idx).unwrap().set(0.25);
        assert!((c.get(0) - 0.75).abs() < 1e-6, "modulation adds to the knob");
        assert!((c.raw(0) - 0.5).abs() < 1e-6, "without moving it");
        let m = bus.index_of("Test: Mode").expect("switches are mod inputs too");
        bus.get(m).unwrap().set(1.0);
        assert_eq!(c.choice(1), 2, "a full sweep reaches the last position");
        assert_eq!(c.raw_choice(1), 0, "and the switch itself has not moved");
    }

    #[test]
    fn the_rate_bridge_keeps_time_and_passes_input() {
        // A 32 kHz "engine" that echoes its input and counts blocks.
        let mut b = RateBridge::new(32_000.0, 16);
        let mut blocks = 0;
        let input: Vec<f32> = (0..4800).map(|i| (i as f32 * 0.01).sin()).collect();
        let mut out = vec![[0.0f32; 2]; 4800];
        b.process(&input, &mut out, 48_000.0, |inp, o| {
            blocks += 1;
            for (k, x) in inp.iter().enumerate() {
                o[k] = [*x, *x];
            }
        });
        // 0.1 s at 32 kHz is 3200 engine samples: 200 blocks.
        assert!((199..=201).contains(&blocks), "{blocks}");
        // The echo is the input, one engine block late.
        let lat = RateBridge::latency(16, 1.5);
        let err: f32 = (100..4700).map(|i| (out[i][0] - input[i - lat]).abs()).fold(0.0, f32::max);
        assert!(err < 0.05, "input survives the round trip: {err}");
    }

    #[test]
    fn the_scope_tap_records_the_output_and_its_peak() {
        struct Sine(f32);
        impl AudioProcessor for Sine {
            fn process(&mut self, buffer: &mut [f32], channels: usize, _sr: f32) {
                for f in buffer.chunks_exact_mut(channels) {
                    self.0 += 0.05;
                    f.fill(self.0.sin() * 0.5);
                }
            }
        }
        let scope = Arc::new(Scope::new());
        let mut tap = ScopeTap { inner: Box::new(Sine(0.0)), scope: Arc::clone(&scope), acc: 0.0, count: 0 };
        let mut buf = vec![0.0f32; 2 * 4096];
        tap.process(&mut buf, 2, 48_000.0);
        assert!(scope.peak() > 0.45 && scope.peak() <= 0.5, "peak {}", scope.peak());
        let wave = scope.trace(false, 240);
        assert_eq!(wave.len(), 240);
        assert!(wave.iter().any(|v| *v > 0.3) && wave.iter().any(|v| *v < -0.3), "a full cycle shows");
        let hist = scope.trace(true, 240);
        assert_eq!(hist.len(), 240);
        for _ in 0..20 {
            tap.process(&mut vec![0.0f32; 2 * 512], 2, 48_000.0);
        }
        assert!(scope.peak() < 0.5, "the peak falls away");
    }

    #[test]
    fn keys_track_pads_and_midi() {
        let mut k = Keys::default();
        let mut input = Input::default();
        input.grid[12] = true;
        k.update(&input, true, |p| pad_note(p, 0));
        assert_eq!(k.pop(), Some(NoteEvent { note: 48, velocity: 100 }), "bottom-left pad is C3");
        input.midi_keys.0[64] = 90;
        k.update(&input, true, |p| pad_note(p, 0));
        assert_eq!(k.pop(), Some(NoteEvent { note: 64, velocity: 90 }));
        assert_eq!(k.held(), &[48, 64]);
        input.grid[12] = false;
        k.update(&input, true, |p| pad_note(p, 0));
        assert_eq!(k.pop(), Some(NoteEvent { note: 48, velocity: 0 }));
        assert_eq!(k.held(), &[64]);
    }
}

#[cfg(test)]
mod scope_tests {
    use super::*;

    #[test]
    fn one_cycle_and_the_spectrum_come_from_the_output() {
        let scope = Scope::new();
        let hz = 220.0;
        for i in 0..SCOPE_RING {
            let t = i as f32 / 48_000.0;
            scope.push(0.05 * (std::f32::consts::TAU * hz * t).sin());
        }
        let cycle = scope.cycle(hz, 48_000.0, 100);
        assert!(cycle[0].abs() < 0.1, "starts at the zero crossing, got {}", cycle[0]);
        assert!(cycle[25] > 0.8, "a quarter in, the sine is at its top: {}", cycle[25]);
        assert!(cycle[75] < -0.8, "three quarters in, its bottom: {}", cycle[75]);
        let spec = scope.spectrum(40, 48_000.0);
        let top = spec.iter().enumerate().max_by(|a, b| a.1.partial_cmp(b.1).unwrap()).unwrap().0;
        let f = 40.0 * 300f32.powf(top as f32 / 39.0);
        assert!((f / hz).ln().abs() < 0.2, "the strongest bin is near 220 Hz, got {f:.0}");
        let silent = Scope::new();
        assert!(silent.cycle(hz, 48_000.0, 10).iter().all(|v| *v == 0.0));
        assert!(silent.spectrum(8, 48_000.0).iter().all(|v| *v == 0.0));
    }

    #[test]
    fn lanes_keep_the_last_points_of_every_output_in_order() {
        let lanes = Lanes::new(2);
        for i in 0..(LANE_LEN + 5) {
            lanes.push(&[i as f32, -(i as f32)]);
        }
        let a = lanes.lane(0);
        assert_eq!(a.len(), LANE_LEN);
        assert_eq!(a[0], 5.0);
        assert_eq!(*a.last().unwrap(), (LANE_LEN + 4) as f32);
        assert_eq!(lanes.lane(1)[0], -5.0);
    }
}

#[cfg(test)]
mod dial_drag_tests {
    #[test]
    fn dragging_a_rove_dial_changes_the_setting_it_names() {
        let ctx = crate::registry::manifest_contract_tests::test_context(std::sync::Arc::new(crate::modbus::ModBus::new()));
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps"));
        let manifests: Vec<_> = crate::manifest::discover(dir).into_iter().filter(|m| ["rings", "plaits", "nebula", "chordsmith"].contains(&m.id.as_str())).collect();
        let registry = crate::registry::Registry::new(ctx);
        let mut apps = registry.build(&manifests);
        for (name, app) in apps.iter_mut() {
            app.on_enter();
            app.tick(&Default::default());
            let dials = match app.slint_extra() {
                crate::app::SlintExtra::Rove(r) => r.dials,
                other => { let _ = other; app.play_column().map(|c| c.dials).unwrap_or_default() }
            };
            assert!(!dials.is_empty(), "{name}: has dials");
            for (i, d) in dials.iter().enumerate() {
                let settings = app.instrument_settings();
                let idx = settings.iter().position(|s| s.label == d.label).unwrap_or_else(|| panic!("{name}: dial {:?} is not a setting; settings {:?}", d.label, settings.iter().map(|s| &s.label).collect::<Vec<_>>()));
                let before = settings[idx].value.clone();
                app.adjust_setting(idx, 8);
                app.tick(&Default::default());
                let after = app.instrument_settings()[idx].value.clone();
                if before == after { app.adjust_setting(idx, -8); app.tick(&Default::default()); }
                let after2 = app.instrument_settings()[idx].value.clone();
                assert!(before != after || before != after2, "{name}: dial {i} {:?} did not move from {before:?}", d.label);
            }
        }
    }
}
