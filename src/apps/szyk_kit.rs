//! Shared parts of the four original ROVE synths: Membrane, Murmur, Bent
//! and Graft. Not an app itself (no `create`), the same way `mi_kit.rs` and
//! `voice_kit.rs` aren't.
//!
//! What lives here and why:
//! - `math`: the handful of real-time helpers all four engines use. They
//!   are deliberately the same functions as the engines' `no_std` build
//!   (which gets `expf`/`powf` from the `libm` crate), so the DSP in this
//!   simulator and on the STM32N6 is one piece of code, not two that drift.
//!   The `libm` module below is only a shim mapping those names onto `std`.
//! - `Controls` / `RoveSynth`: the one small interface every engine speaks,
//!   so an app wrapper is "read the surface, hand it to the engine".
//! - `Surface`: the lock-free bridge for pads, stick and shoulders from
//!   `tick` (UI thread) to `process` (audio thread). Atomics only.
//! - `Params`, `Host` and `Audio`: what makes each of the four a full ROVE instrument without four copies of
//!   the plumbing. `Host` is the UI-thread half (the settings as menu rows and dials, R1 = menu, the knobs,
//!   saved parameters); `Audio` is its audio-thread half (routed notes, the V/Oct, Trig and Level jacks every
//!   voice has, modulation inputs, the app's audio-bus output and its mixer fader). Both hold the same atomics and nothing else is shared.
//! - A few drawing helpers so the four pixel screens don't each repeat them.
//! - The `*_extra` builders: each app's real state turned into the plain data its Slint panel draws
//!   (`SzykExtra`, shown by examples/slint_common/flavour_glass_<app>.slint). Pictures with many points are
//!   handed over as path strings in the panel's own 520 x 352 units, the way a Rove screen's trace is.

use crate::app::{Input, Param, RowShape, SzykDial, SzykExtra};
use crate::audio_bus::{AudioBus, BUS_FRAMES};
use crate::mixer_bus::MixerBus;
use crate::modbus::{jack, ModBus, ModuleJacks};
use crate::display::FrameBuffer;
use crate::spleen_fonts::{SPLEEN_16X32, SPLEEN_6X12};
use crate::util::AtomicF32;
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{Line, PrimitiveStyle, Rectangle};
use embedded_graphics::text::Text;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};

/// `std` stand-ins for the `libm` functions the engines call on hardware.
pub mod libm {
    #[inline] pub fn expf(x: f32) -> f32 { x.exp() }
    #[inline] pub fn powf(x: f32, y: f32) -> f32 { x.powf(y) }
    #[inline] pub fn sqrtf(x: f32) -> f32 { x.sqrt() }
    #[inline] pub fn floorf(x: f32) -> f32 { x.floor() }
    #[inline] pub fn sinf(x: f32) -> f32 { x.sin() }
    #[inline] pub fn cosf(x: f32) -> f32 { x.cos() }
    #[inline] pub fn logf(x: f32) -> f32 { x.ln() }
}

pub mod math {
    use super::libm;

    pub const TAU: f32 = 6.283_185_5;

    /// sin(2*pi*p) for p in [0,1). A parabola with one correction term:
    /// worst-case error about 0.1 % of full scale, i.e. harmonics near
    /// -60 dB. Good enough for additive partials and LFOs, and far cheaper
    /// than `sinf` on a Cortex-M55; not a substitute for a true sine where
    /// purity matters.
    #[inline]
    pub fn sin01(p: f32) -> f32 {
        // Any phase is taken round the circle: callers add a quarter turn for a cosine and must not have to
        // remember to wrap it (several did not, and got a wrong value for a quarter of every cycle).
        let p = p - libm::floorf(p);
        let t = 2.0 * p - 1.0;
        let y = 4.0 * t * (1.0 - fabs(t));
        -(0.225 * (y * fabs(y) - y) + y)
    }

    #[inline]
    pub fn fabs(x: f32) -> f32 { if x < 0.0 { -x } else { x } }

    #[inline]
    pub fn clamp(x: f32, lo: f32, hi: f32) -> f32 { if x < lo { lo } else if x > hi { hi } else { x } }

    /// Soft saturator: the Pade approximant of tanh, clamped so the output
    /// can never leave -1..1 (float rounding at the |x| = 3 edge otherwise
    /// gives 1.0000001).
    #[inline]
    pub fn sat(x: f32) -> f32 {
        let x = clamp(x, -3.0, 3.0);
        clamp(x * (27.0 + x * x) / (27.0 + 9.0 * x * x), -1.0, 1.0)
    }

    #[inline]
    pub fn pow2(x: f32) -> f32 { libm::powf(2.0, x) }

    #[inline]
    pub fn mtof(note: f32) -> f32 { 440.0 * pow2((note - 69.0) / 12.0) }

    #[inline]
    pub fn wrap01(p: f32) -> f32 { p - libm::floorf(p) }

    /// xorshift32: a noise source with no state beyond one word.
    #[derive(Clone, Copy)]
    pub struct Rng(pub u32);

    impl Rng {
        #[inline]
        pub fn next_u32(&mut self) -> u32 {
            let mut x = self.0;
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            self.0 = x;
            x
        }
        /// Uniform in [-1, 1).
        #[inline]
        pub fn bipolar(&mut self) -> f32 { (self.next_u32() >> 8) as f32 * (2.0 / 16_777_216.0) - 1.0 }
    }
}

/// What an engine is told about the control surface each block.
#[derive(Clone, Copy, Default)]
pub struct Controls {
    /// Pad pressure 0..1, row-major, pad 0 top-left.
    pub pads: [f32; 16],
    pub joy_x: f32,
    pub joy_y: f32,
    pub l1: bool,
    /// The two depth sensors (left, right): 0 = no hand, rising to 1 as a hand comes closer. 0 when the
    /// performance is disarmed.
    pub hands: [f32; 2],
    /// The engine's second action (flatten, freeze, clear). On the ROVE it is a click of the stick, because R1
    /// opens the menu in every app; the engines keep the name they were written with.
    pub r1: bool,
}

pub trait RoveSynth {
    fn note_on(&mut self, note: u8, vel: f32);
    fn note_off(&mut self, note: u8);
    fn set_controls(&mut self, c: &Controls);
    /// Interleaved; `out.len()` is a multiple of `channels`.
    fn render(&mut self, out: &mut [f32], channels: usize);
}

/// Semitone offsets for pads used as keys: two and a half octaves of minor
/// pentatonic, so any combination of pads is consonant and a first-time
/// player can't hit a wrong note.
pub const PAD_SCALE: [u8; 16] = [0, 3, 5, 7, 10, 12, 15, 17, 19, 22, 24, 27, 29, 31, 34, 36];

/// A pad that reports "down" but no pressure (the computer keyboard, a
/// plain button) still has to mean something to engines that scale by
/// pressure, so it counts as a firm press.
const DIGITAL_PRESS: f32 = 0.7;

pub struct Surface {
    pads: [AtomicF32; 16],
    stick: [AtomicF32; 2],
    hands: [AtomicF32; 2],
    l1: AtomicBool,
    /// Stick clicks so far. A click lasts one UI frame, which an audio block can miss or see twice; a count
    /// that the audio thread compares with the last one it saw can do neither.
    clicks: AtomicU32,
}

impl Surface {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            pads: std::array::from_fn(|_| AtomicF32::new(0.0)),
            stick: [AtomicF32::new(0.0), AtomicF32::new(0.0)],
            hands: [AtomicF32::new(0.0), AtomicF32::new(0.0)],
            l1: AtomicBool::new(false),
            clicks: AtomicU32::new(0),
        })
    }

    /// UI thread: copy this frame's surface state for the audio thread.
    pub fn read(&self, input: &Input) {
        for i in 0..16 {
            let p = if input.grid[i] { input.pad_pressure[i].clamp(0.0, 1.0).max(DIGITAL_PRESS) } else { 0.0 };
            self.pads[i].set(p);
        }
        self.stick[0].set(input.stick[0].clamp(-1.0, 1.0));
        self.stick[1].set(input.stick[1].clamp(-1.0, 1.0));
        for h in 0..2 {
            self.hands[h].set(if input.performance_off { 0.0 } else { input.hands[h].clamp(0.0, 1.0) });
        }
        self.l1.store(input.shoulders[0], Ordering::Relaxed);
        if input.stick_click {
            self.clicks.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Either thread: the pads, the raw stick and L1 (each value is one atomic). `r1` is left false: the audio
    /// half fills it in from the click count (`Audio::controls`).
    pub fn controls(&self) -> Controls {
        Controls {
            pads: std::array::from_fn(|i| self.pads[i].get()),
            joy_x: self.stick[0].get(),
            joy_y: self.stick[1].get(),
            l1: self.l1.load(Ordering::Relaxed),
            hands: [self.hands[0].get(), self.hands[1].get()],
            r1: false,
        }
    }
}

/// One setting of an app: a menu row, a dial on its panel, a saved parameter and (for some) a modulation input.
pub struct ParamDef {
    /// The row's label, and the name the shell finds the dial's setting by.
    pub label: &'static str,
    pub lo: f32,
    pub hi: f32,
    pub default: f32,
    /// One knob click.
    pub step: f32,
    pub show: fn(f32) -> String,
}

pub fn show_percent(v: f32) -> String {
    format!("{v:.0}%")
}

pub fn show_note(v: f32) -> String {
    note_name(v as u8)
}

/// A pad instrument's Root as it sounds: moved into the song key while that is on.
pub fn show_root(v: f32) -> String {
    note_name(crate::song_key::pad_root(v as u8))
}

/// An app's settings, in the units they are shown in. One atomic each, shared by both threads.
pub struct Params {
    defs: &'static [ParamDef],
    v: Vec<AtomicF32>,
}

impl Params {
    pub fn new(defs: &'static [ParamDef]) -> Arc<Self> {
        Arc::new(Self { defs, v: defs.iter().map(|d| AtomicF32::new(d.default)).collect() })
    }
    pub fn len(&self) -> usize {
        self.defs.len()
    }
    pub fn get(&self, i: usize) -> f32 {
        self.v[i].get()
    }
    pub fn set(&self, i: usize, value: f32) {
        let d = &self.defs[i];
        // Snapped to the step so a dragged dial lands on the same values the knob does.
        let steps = ((value - d.lo) / d.step).round();
        self.v[i].set((d.lo + steps * d.step).clamp(d.lo, d.hi));
    }
    pub fn nudge(&self, i: usize, clicks: i32) {
        self.set(i, self.get(i) + clicks as f32 * self.defs[i].step);
    }
    pub fn reset(&self, i: usize) {
        self.set(i, self.defs[i].default);
    }
    /// Where the setting sits on its own range, 0..1.
    pub fn norm(&self, i: usize) -> f32 {
        let d = &self.defs[i];
        ((self.get(i) - d.lo) / (d.hi - d.lo)).clamp(0.0, 1.0)
    }
    pub fn text(&self, i: usize) -> String {
        (self.defs[i].show)(self.get(i))
    }
    pub fn index(&self, label: &str) -> Option<usize> {
        self.defs.iter().position(|d| d.label == label)
    }
    pub fn rows(&self) -> Vec<(String, String, bool)> {
        (0..self.len()).map(|i| (self.defs[i].label.to_string(), self.text(i), false)).collect()
    }
    pub fn shapes(&self) -> Vec<RowShape> {
        (0..self.len()).map(|i| RowShape::slider(self.get(i), self.defs[i].lo, self.defs[i].hi)).collect()
    }
    pub fn save(&self) -> Vec<Param> {
        (0..self.len()).map(|i| Param { label: self.defs[i].label.to_string(), value: self.text(i), norm: Some(self.norm(i)) }).collect()
    }
    pub fn restore(&self, saved: &[Param]) {
        for p in saved {
            if let (Some(i), Some(n)) = (self.index(&p.label), p.norm) {
                let d = &self.defs[i];
                self.set(i, d.lo + n.clamp(0.0, 1.0) * (d.hi - d.lo));
            }
        }
    }
    /// The dial card for setting `i` on the app's panel; `lit` marks the one the stick is on.
    pub fn dial(&self, i: usize, lit: bool) -> SzykDial {
        SzykDial { label: self.defs[i].label.to_uppercase(), setting: self.defs[i].label.to_string(), value: self.text(i), unit: String::new(), norm: self.norm(i), lit }
    }
}

/// A dial card that only shows a reading (it names no setting, so a drag does nothing).
pub fn readout(label: &str, value: String, norm: f32) -> SzykDial {
    SzykDial { label: label.into(), setting: String::new(), value, unit: String::new(), norm: norm.clamp(0.0, 1.0), lit: false }
}

/// Which two settings the knobs turn on the play screen, as on every play view here: knob 1 and knob 2 turn the
/// lit pair, a press of knob 1 goes to the next pair, a press of knob 2 puts the pair back to its defaults, and a
/// tap on a card brings the knobs to it. The pairs go through every setting: first the app's own two
/// (`play_knobs`), then the rest in menu order; with an odd number the last pair shares one with the pair before.
pub struct Knobs {
    first: [usize; 2],
    /// Where the lit pair starts in `order`.
    start: usize,
    /// The first card's place in `order`, and how many setting cards the panel has: the cards only move when
    /// the pair would otherwise be off the panel, so a card stays under the finger between two taps.
    from: std::cell::Cell<usize>,
    room: std::cell::Cell<usize>,
}

impl Default for Knobs {
    fn default() -> Self {
        Self { first: [0, 1], start: 0, from: std::cell::Cell::new(0), room: std::cell::Cell::new(4) }
    }
}

impl Knobs {
    /// Every setting, the app's two first.
    fn order(&self, n: usize) -> Vec<usize> {
        let mut order: Vec<usize> = Vec::with_capacity(n);
        for i in self.first.iter().copied().chain(0..n) {
            if i < n && !order.contains(&i) {
                order.push(i);
            }
        }
        order
    }

    /// The settings the knobs turn now (one only, if the app has a single setting).
    pub fn active(&self, n: usize) -> Vec<usize> {
        self.order(n).iter().skip(self.start.min(n.saturating_sub(2))).take(2).copied().collect()
    }

    /// Bring the cards' window over the pair, moving it as little as possible.
    fn frame(&self, n: usize) {
        let room = self.room.get().clamp(1, n.max(1));
        let start = self.start.min(n.saturating_sub(2));
        let mut from = self.from.get();
        if start < from {
            from = start;
        }
        if start + 2 > from + room {
            from = start + 2 - room.max(2).min(start + 2);
        }
        self.from.set(from.min(n.saturating_sub(room)));
    }

    /// The play screen's knobs for this frame.
    pub fn tick(&mut self, params: &Params, input: &Input, play_knobs: [usize; 2]) {
        self.first = play_knobs;
        let n = params.len();
        if input.knob1_press {
            self.start = if self.start + 2 >= n { 0 } else { (self.start + 2).min(n.saturating_sub(2)) };
        }
        let active = self.active(n);
        for (k, turn) in [input.knob1, input.knob2].into_iter().enumerate() {
            if let (Some(i), true) = (active.get(k), turn != 0) {
                params.nudge(*i, turn);
            }
        }
        if input.knob2_press {
            active.iter().for_each(|i| params.reset(*i));
        }
        self.frame(n);
    }

    /// A tap on the card of the setting called `label`: the knobs go to it (with the setting after it, or the
    /// one before when that keeps the cards where they are). False if there is no such setting.
    pub fn focus(&mut self, params: &Params, label: &str) -> bool {
        let Some(setting) = params.index(label) else { return false };
        let n = params.len();
        let at = self.order(n).iter().position(|i| *i == setting).unwrap_or(0);
        if !self.active(n).contains(&setting) {
            let fits_after = at + 1 < n && at + 1 < self.from.get() + self.room.get();
            self.start = if fits_after || at == 0 { at } else { at - 1 };
        }
        self.frame(n);
        true
    }

    /// The panel's cards, four in all: the settings around the lit pair (marked KNOB 1 and KNOB 2), then the
    /// app's readings (the cards in `given` that name no setting).
    pub fn cards(&self, params: &Params, given: Vec<SzykDial>) -> Vec<SzykDial> {
        let readings: Vec<SzykDial> = given.into_iter().filter(|d| d.setting.is_empty()).take(2).collect();
        let n = params.len();
        let order = self.order(n);
        let active = self.active(n);
        let room = (4 - readings.len()).min(n);
        self.room.set(room);
        self.frame(n);
        let from = self.from.get();
        let mut cards: Vec<SzykDial> = order[from..from + room]
            .iter()
            .map(|i| {
                let knob = active.iter().position(|a| a == i);
                let mut card = params.dial(*i, knob.is_some());
                if let Some(k) = knob {
                    card.unit = format!("KNOB {}", k + 1);
                }
                card
            })
            .collect();
        cards.extend(readings);
        cards
    }
}

/// The UI-thread half of an app (see the module notes).
pub struct Host {
    pub surface: Arc<Surface>,
    pub params: Arc<Params>,
    /// Published by the audio thread for the screens; each app says what its slots hold.
    pub scope: Arc<Vec<AtomicF32>>,
    /// The notes routed to the app (a MIDI keyboard, a sequencer, another app), as `Input::midi_keys` has them.
    keys: Arc<Vec<AtomicU8>>,
    /// The app's audio-bus output, its mixer channel (fader, fader modulation) and its modulation inputs.
    pub bus_out: Arc<Mutex<Vec<f32>>>,
    pub gain: (Arc<AtomicF32>, Arc<AtomicF32>),
    pub cvs: Vec<Arc<AtomicF32>>,
    /// The standard voice jacks (V/Oct, Trig, Level); the audio half works from a clone.
    jacks: ModuleJacks,
    /// The menu (the settings as rows) is showing in place of the play screen. R1 toggles it.
    pub menu: bool,
    pub row: usize,
    pub knobs: Knobs,
}

impl Host {
    /// `cv_params`: which settings also get a modulation input, named "<name>: <label>".
    pub fn new(name: &str, defs: &'static [ParamDef], cv_params: &[usize], scope_len: usize, modbus: &ModBus, mixer: &MixerBus, bus: &AudioBus) -> Self {
        let bus_out = bus.register(name);
        let gain = mixer.register(name, modbus);
        let jacks = ModuleJacks::register(modbus, name, jack::ALL);
        let cvs = cv_params.iter().map(|i| modbus.register(format!("{name}: {}", defs[*i].label))).collect();
        Self {
            surface: Surface::new(),
            params: Params::new(defs),
            scope: scope(scope_len),
            keys: Arc::new((0..128).map(|_| AtomicU8::new(0)).collect()),
            bus_out,
            gain,
            cvs,
            jacks,
            menu: false,
            row: 0, knobs: Knobs::default()
        }
    }

    /// Once per frame. On the play screen knob 1 and knob 2 turn the two settings in `play_knobs` (a press puts
    /// that one back to its default); in the menu the D-pad picks a row and knob 2 turns it, as in every other app.
    pub fn tick(&mut self, input: &Input, play_knobs: [usize; 2]) {
        if input.shoulder_press[1] {
            self.menu = !self.menu;
        }
        self.surface.read(input);
        for (slot, v) in self.keys.iter().zip(input.midi_keys.0.iter()) {
            slot.store(*v, Ordering::Relaxed);
        }
        if self.menu {
            if input.navigation_steps != 0 {
                self.row = (self.row as i32 + input.navigation_steps).clamp(0, self.params.len() as i32 - 1) as usize;
            }
            if input.knob2 != 0 {
                self.params.nudge(self.row, input.knob2);
            }
            if input.knob2_press {
                self.params.reset(self.row);
            }
        } else {
            self.knobs.tick(&self.params, input, play_knobs);
        }
    }

    /// A tap on a card: see `Knobs::focus`.
    pub fn focus(&mut self, label: &str) -> bool {
        self.knobs.focus(&self.params, label)
    }

    /// The panel as the app built it, with its setting cards replaced by the knobs' (`Knobs::cards`).
    pub fn dress(&self, mut panel: SzykExtra) -> SzykExtra {
        panel.dials = self.knobs.cards(&self.params, std::mem::take(&mut panel.dials));
        panel
    }

    pub fn reset_label(&self, label: &str) -> bool {
        self.params.index(label).map(|i| self.params.reset(i)).is_some()
    }

    pub fn reset_row(&self, row: usize) -> bool {
        if row < self.params.len() {
            self.params.reset(row);
        }
        row < self.params.len()
    }

    /// The audio-thread half. Its scratch is sized here so `process` never allocates.
    pub fn audio(&self) -> Audio {
        Audio {
            surface: Arc::clone(&self.surface),
            params: Arc::clone(&self.params),
            scope: Arc::clone(&self.scope),
            keys: Arc::clone(&self.keys),
            bus_out: Arc::clone(&self.bus_out),
            gain: (Arc::clone(&self.gain.0), Arc::clone(&self.gain.1)),
            cvs: self.cvs.iter().map(Arc::clone).collect(),
            jacks: self.jacks.clone(),
            pre: Vec::with_capacity(BUS_FRAMES),
            held: [0; 128],
            clicks_seen: self.surface.clicks.load(Ordering::Relaxed),
        }
    }
}

/// The audio-thread half of an app (see the module notes). Atomics and its own scratch only: no locks beyond
/// the bus output's `try_lock`, no allocation.
pub struct Audio {
    surface: Arc<Surface>,
    pub params: Arc<Params>,
    pub scope: Arc<Vec<AtomicF32>>,
    keys: Arc<Vec<AtomicU8>>,
    bus_out: Arc<Mutex<Vec<f32>>>,
    gain: (Arc<AtomicF32>, Arc<AtomicF32>),
    cvs: Vec<Arc<AtomicF32>>,
    jacks: ModuleJacks,
    pre: Vec<f32>,
    held: [u8; 128],
    clicks_seen: u32,
}

impl Audio {
    /// Where a setting effectively is this block, 0..1: the setting itself, pushed up to half its range either
    /// way by a stick axis (it returns exactly to the setting when the stick is let go), plus its modulation
    /// input (additive, the convention everywhere on the ModBus).
    pub fn effective(&self, param: usize, stick: f32, cv: Option<usize>) -> f32 {
        let cv = cv.and_then(|i| self.cvs.get(i)).map_or(0.0, |c| c.get());
        let cv = if cv.is_finite() { cv } else { 0.0 };
        (self.params.norm(param) + 0.5 * stick + cv).clamp(0.0, 1.0)
    }

    /// This block's surface. `x` and `y` are (setting, its modulation input): the engine's stick axes are given
    /// the effective position of those two settings, as -1..1. `r1` is true for the one block after a stick click.
    pub fn controls(&mut self, x: (usize, Option<usize>), y: (usize, Option<usize>)) -> Controls {
        let mut c = self.surface.controls();
        c.joy_x = self.effective(x.0, c.joy_x, x.1) * 2.0 - 1.0;
        c.joy_y = self.effective(y.0, c.joy_y, y.1) * 2.0 - 1.0;
        let clicks = self.surface.clicks.load(Ordering::Relaxed);
        c.r1 = clicks != self.clicks_seen;
        self.clicks_seen = clicks;
        c
    }

    /// Calls `f(note, velocity)` for every note that started (velocity 1..127) or ended (0) since the last
    /// block: the routed notes, and the Trig jack, which holds one note while its gate is high, "like a note
    /// held" (modbus.rs). That note is `trig_note`, or middle C when V/Oct is patched too (the CV is then the
    /// whole pitch, as for every Trig-and-V/Oct voice here). Call once per block, before `held`.
    pub fn key_edges(&mut self, trig_note: u8, mut f: impl FnMut(u8, u8)) {
        self.jacks.poll_trig();
        let trig = self.jacks.gate().then(|| if self.jacks.voct_patched() { 60 } else { trig_note.min(127) as usize });
        for n in 0..128 {
            let v = if trig == Some(n) { 127 } else { self.keys[n].load(Ordering::Relaxed) };
            if (v != 0) != (self.held[n] != 0) {
                f(n as u8, v);
            }
            self.held[n] = v;
        }
    }

    /// Semitones the V/Oct jack adds to whatever is playing (0 unpatched).
    pub fn transpose(&self) -> f32 {
        self.jacks.semitones()
    }

    /// The notes held right now (after `key_edges`), by note number.
    pub fn held(&self) -> &[u8; 128] {
        &self.held
    }

    pub fn lowest_held(&self) -> Option<u8> {
        self.held.iter().position(|v| *v != 0).map(|n| n as u8)
    }

    /// After the engine has rendered into `buffer`: apply the Level jack (the voice's own VCA), publish the
    /// sound to the app's audio-bus output before the fader (so an effect reading it is not turned down with the
    /// direct sound, like every other source), apply the mixer channel's fader and its modulation, and leave
    /// the output peak in `scope[level_slot]`.
    pub fn finish(&mut self, buffer: &mut [f32], channels: usize, level_slot: usize) {
        self.jacks.apply_level(buffer, channels);
        self.pre.clear();
        for frame in buffer.chunks(channels.max(1)).take(BUS_FRAMES) {
            self.pre.push(frame.iter().sum::<f32>() / frame.len() as f32);
        }
        super::voice_kit::publish(&self.bus_out, &self.pre);
        let gain = (self.gain.0.get() + self.gain.1.get()).clamp(0.0, 1.0);
        for s in buffer.iter_mut() {
            *s *= gain;
        }
        publish_level(&self.scope[level_slot], buffer);
    }
}

/// One step of a last-note-priority monophonic voice. `down` is every note held now (from any source), `prev`
/// what was held last block, `cur` the note sounding. A note that started this block wins; when the sounding
/// note is let go the highest note still held takes over. Returns (note to release, note to start).
pub fn mono_step(cur: &mut Option<u8>, prev: &mut [bool; 128], down: &[bool; 128]) -> (Option<u8>, Option<u8>) {
    let newest = (0..128).rev().find(|n| down[*n] && !prev[*n]).map(|n| n as u8);
    *prev = *down;
    let want = match (newest, *cur) {
        (Some(n), _) => Some(n),
        (None, Some(c)) if down[c as usize] => Some(c),
        _ => (0..128).rev().find(|n| down[*n]).map(|n| n as u8),
    };
    if want == *cur {
        return (None, None);
    }
    let off = cur.take();
    *cur = want;
    (if want.is_none() { off } else { None }, want)
}

/// A row of numbers the audio thread publishes for the screen to draw.
pub fn scope(n: usize) -> Arc<Vec<AtomicF32>> {
    Arc::new((0..n).map(|_| AtomicF32::new(0.0)).collect())
}

pub fn fill(fb: &mut FrameBuffer, x: i32, y: i32, w: u32, h: u32, c: Rgb565) {
    Rectangle::new(Point::new(x, y), Size::new(w, h)).into_styled(PrimitiveStyle::with_fill(c)).draw(fb).ok();
}

pub fn line(fb: &mut FrameBuffer, a: (i32, i32), b: (i32, i32), c: Rgb565, width: u32) {
    Line::new(Point::new(a.0, a.1), Point::new(b.0, b.1)).into_styled(PrimitiveStyle::with_stroke(c, width)).draw(fb).ok();
}

pub fn title(fb: &mut FrameBuffer, s: &str, c: Rgb565) {
    Text::new(s, Point::new(20, 34), MonoTextStyle::new(&SPLEEN_16X32, c)).draw(fb).ok();
}

pub fn small(fb: &mut FrameBuffer, s: &str, x: i32, y: i32, c: Rgb565) {
    Text::new(s, Point::new(x, y), MonoTextStyle::new(&SPLEEN_6X12, c)).draw(fb).ok();
}

/// The settings as a plain list, for the pixel screen while the menu is open.
pub fn draw_menu(fb: &mut FrameBuffer, name: &str, rows: &[(String, String, bool)], selected: usize, bg: Rgb565, ink: Rgb565, dim: Rgb565) {
    fill(fb, 0, 0, crate::display::WIDTH as u32, crate::display::HEIGHT as u32, bg);
    title(fb, name, ink);
    for (i, (label, value, _)) in rows.iter().enumerate().take(9) {
        let y = 74 + i as i32 * 28;
        if i == selected {
            fill(fb, 14, y - 16, 612, 24, shade(bg, ink, 0.18));
        }
        small(fb, label, 24, y, if i == selected { ink } else { dim });
        small(fb, value, 330, y, ink);
    }
    small(fb, "Up / down: row   Knob 2: change (press: default)   R1: back to the play screen", 20, 344, dim);
}

/// Blend two colours, `t` 0..1.
pub fn shade(lo: Rgb565, hi: Rgb565, t: f32) -> Rgb565 {
    let t = t.clamp(0.0, 1.0);
    let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
    Rgb565::new(mix(lo.r(), hi.r()), mix(lo.g(), hi.g()), mix(lo.b(), hi.b()))
}

/// Block peak into a slot the screen reads, falling slowly so a meter is readable between blocks.
pub fn publish_level(slot: &AtomicF32, buffer: &[f32]) {
    let peak = buffer.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    slot.set(peak.max(slot.get() * 0.85));
}

pub fn note_name(n: u8) -> String {
    format!("{}{}", ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"][n as usize % 12], n as i32 / 12 - 1)
}

#[allow(clippy::too_many_arguments)]
fn frame(kind: u8, title: &str, kicker: &str, status: &str, on: bool, level: f32, dials: Vec<SzykDial>, paths: Vec<String>, pads: [f32; 16], values: Vec<f32>, labels: Vec<String>, hint: String) -> SzykExtra {
    let level_text = if level > 0.0001 { format!("{:.0} dB", 20.0 * level.log10()) } else { "-inf".into() };
    // An empty path string is not a valid path; "M 0 0" draws nothing.
    let paths = paths.into_iter().map(|p| if p.is_empty() { "M 0 0".to_string() } else { p }).collect();
    SzykExtra { kind, title: title.into(), kicker: kicker.into(), status: status.into(), status_on: on, level: level.clamp(0.0, 1.0), level_text, dials, paths, pads: pads.to_vec(), values, labels, hint, menu: true }
}

pub fn polyline(points: impl Iterator<Item = (f32, f32)>) -> String {
    points.enumerate().map(|(i, (x, y))| format!("{} {x:.1} {y:.1} ", if i == 0 { "M" } else { "L" })).collect()
}

/// A small stereo room: four delay lines feeding each other through a lossless mix, a little duller each lap
/// (a feedback delay network). Build it off the audio thread (it allocates once, for any rate up to 192 kHz);
/// `set_rate` and everything after allocate nothing.
pub struct Room {
    lines: [Vec<f32>; 4],
    len: [usize; 4],
    gain: [f32; 4],
    at: usize,
}

const ROOM_MS: [f32; 4] = [31.7, 37.9, 43.3, 47.1];
const ROOM_MAX: usize = 9_600;

impl Room {
    pub fn new(sr: f32) -> Self {
        let mut r = Self { lines: std::array::from_fn(|_| vec![0.0; ROOM_MAX]), len: [1; 4], gain: [0.0; 4], at: 0 };
        r.set_rate(sr);
        r
    }

    pub fn set_rate(&mut self, sr: f32) {
        for (l, ms) in self.len.iter_mut().zip(ROOM_MS) {
            *l = ((ms * 0.001 * sr) as usize).clamp(8, ROOM_MAX - 1);
        }
        self.clear();
    }

    pub fn clear(&mut self) {
        for line in self.lines.iter_mut() {
            line.iter_mut().for_each(|v| *v = 0.0);
        }
    }

    /// How long the tail takes to fall by 60 dB, in seconds.
    pub fn set_tail(&mut self, seconds: f32) {
        for k in 0..4 {
            self.gain[k] = libm::powf(10.0, -3.0 * ROOM_MS[k] * 0.001 / seconds.max(0.05));
        }
    }

    /// One sample in (left, right), the room's sound out. Add it to the dry sound yourself.
    #[inline]
    pub fn step(&mut self, l: f32, r: f32) -> (f32, f32) {
        let read: [f32; 4] = std::array::from_fn(|k| self.lines[k][(self.at + ROOM_MAX - self.len[k]) % ROOM_MAX]);
        let (a, b, c, d) = (read[0] + read[1], read[0] - read[1], read[2] + read[3], read[2] - read[3]);
        let mixed = [(a + c) * 0.5, (b + d) * 0.5, (a - c) * 0.5, (b - d) * 0.5];
        for k in 0..4 {
            let v = (if k % 2 == 0 { l } else { r }) * 0.5 + mixed[k] * self.gain[k];
            self.lines[k][self.at] = if v.is_finite() { v } else { 0.0 };
        }
        self.at = (self.at + 1) % ROOM_MAX;
        (read[0] + read[2], read[1] + read[3])
    }
}

/// The panel of Plate, Throat, Flock, Kepler and Strange (kinds 4..8): one picture made of layers, described at the
/// top of flavour_glass_scene.slint. `paths` = [dim lines, main lines, second-colour lines, strip (520 x 52)],
/// `values` = one quad per mark (x, y, radius, style: 0 ring, 1 dot, 2 second-colour dot), `strip` the strip's caption.
#[allow(clippy::too_many_arguments)]
pub fn scene(kind: u8, title: &str, kicker: &str, status: &str, on: bool, level: f32, dials: Vec<SzykDial>, paths: [String; 4], pads: [f32; 16], marks: Vec<f32>, strip: &str, hint: &str) -> SzykExtra {
    frame(kind, title, kicker, status, on, level, dials, paths.into(), pads, marks, vec![strip.into()], hint.into())
}

/// The last `out.len()` points of a block, one every `step` frames (first channel): what a strip draws.
pub fn capture(scope: &[AtomicF32], buffer: &[f32], channels: usize, step: usize) {
    let frames = buffer.len() / channels.max(1);
    let n = scope.len();
    for (i, slot) in scope.iter().enumerate() {
        let f = frames as isize - ((n - i) * step) as isize;
        slot.set(if f >= 0 { buffer[f as usize * channels.max(1)] } else { 0.0 });
    }
}

/// A strip path (520 x 52) from samples, scaled to its own peak.
pub fn strip_wave(samples: &[f32]) -> String {
    let peak = samples.iter().fold(0.0f32, |m, v| m.max(v.abs())).max(0.02);
    let n = samples.len().max(2) as f32 - 1.0;
    polyline(samples.iter().enumerate().map(|(i, v)| (i as f32 * 520.0 / n, 26.0 - v / peak * 22.0)))
}

/// Surface point (column, row, height) in panel units: an oblique projection, columns to the right, rows towards the viewer.
fn iso(c: f32, r: f32, h: f32) -> (f32, f32) {
    (260.0 + (c - r) * 29.0, 78.0 + (c + r) * 11.5 - h * 60.0)
}

/// Membrane. `surface` and `table` are the engine's 64 heights and its current 64-point wavetable.
#[allow(clippy::too_many_arguments)]
pub fn membrane_extra(surface: &[f32], table: &[f32], pads: [f32; 16], params: &Params, voices: usize, level: f32) -> SzykExtra {
    // The rim is fixed at height 0 one step outside the masses, so every line starts and ends on it.
    let h = |c: i32, r: i32| if (0..8).contains(&c) && (0..8).contains(&r) { surface.get((r * 8 + c) as usize).copied().unwrap_or(0.0) } else { 0.0 };
    let rows: String = (0..8).map(|r| polyline((-1..9).map(|c| iso(c as f32, r as f32, h(c, r))))).collect();
    let cols: String = (0..8).map(|c| polyline((-1..9).map(|r| iso(c as f32, r as f32, h(c, r))))).collect();
    let peak = table.iter().fold(0.0f32, |m, v| m.max(v.abs())).max(0.05);
    let wave = polyline(table.iter().enumerate().map(|(i, v)| (i as f32 * 520.0 / 63.0, 26.0 - v / peak * 22.0)));
    let mut pins = Vec::new();
    for p in 0..16 {
        if pads[p] > 0.02 {
            let (x, y) = iso((p % 4) as f32 * 2.0 + 0.5, (p / 4) as f32 * 2.0 + 0.5, pads[p]);
            pins.extend([x, y, pads[p]]);
        }
    }
    let energy = (surface.iter().map(|v| v * v).sum::<f32>() / surface.len().max(1) as f32).sqrt().min(1.0);
    frame(0, "MEMBRANE", "SCANNED SYNTHESIS \u{B7} 64 MASSES", if voices > 0 { "SOUNDING" } else { "AT REST" }, voices > 0, level,
        vec![params.dial(0, false), params.dial(1, true), params.dial(2, false), readout("ENERGY", format!("{:.0}%", energy * 100.0), energy)],
        vec![rows, cols, wave], pads, pins, vec!["SCAN \u{B7} THE SURFACE AS A WAVE".into()],
        "PADS play + pin   STICK stiffness / damping   L1 freeze   STICK CLICK flatten   R1 menu".into())
}

/// Murmur. `levels` is one amplitude per partial, lowest first.
pub fn murmur_extra(levels: &[f32], pads: [f32; 16], params: &Params, root: u8, frozen: bool, sounding: bool, level: f32) -> SzykExtra {
    let stretch = params.get(2);
    let n = levels.len().max(1);
    let (cx, cy, r0) = (260.0f32, 176.0f32, 84.0f32);
    // Partial 0 at twelve o'clock, running clockwise.
    let at = |k: f32, r: f32| { let a = (k / n as f32 - 0.25) * std::f32::consts::TAU; (cx + r * a.cos(), cy + r * a.sin()) };
    let spoke = |k: usize, a: f32, b: f32| { let (p, q) = (at(k as f32 + 0.5, a), at(k as f32 + 0.5, b)); format!("M {:.1} {:.1} L {:.1} {:.1} ", p.0, p.1, q.0, q.1) };
    let guide: String = (0..n).map(|k| spoke(k, r0, r0 + 5.0)).collect();
    let peak = levels.iter().fold(0.0f32, |m, v| m.max(*v)).max(1e-4);
    // sqrt of the level: the quiet upper partials are most of the ring and would otherwise be invisible.
    let lit: String = (0..levels.len()).filter(|k| levels[*k] > peak * 0.01).map(|k| spoke(k, r0, r0 + 6.0 + 66.0 * (levels[k] / peak).sqrt())).collect();
    let mut arcs = String::new();
    for b in 0..16 {
        if pads[b] > 0.02 {
            let (p, q) = (at((b as f32 + 0.08) * n as f32 / 16.0, 166.0), at((b as f32 + 0.92) * n as f32 / 16.0, 166.0));
            arcs += &format!("M {:.1} {:.1} A 166 166 0 0 1 {:.1} {:.1} ", p.0, p.1, q.0, q.1);
        }
    }
    let total: f32 = levels.iter().sum::<f32>().max(1e-6);
    let mass = levels.iter().enumerate().map(|(k, v)| k as f32 * v).sum::<f32>() / total;
    let (p, q) = (at(mass + 0.5, 156.0), at(mass + 0.5, 172.0));
    let marker = if sounding { format!("M {:.1} {:.1} L {:.1} {:.1}", p.0, p.1, q.0, q.1) } else { String::new() };
    let kind = if (stretch - 1.0).abs() < 0.02 { "HARMONIC" } else if stretch > 1.0 { "STRETCHED" } else { "COMPRESSED" };
    frame(1, "MURMUR", "ADDITIVE \u{B7} ONE PARTIAL PER JACK", if sounding { "SOUNDING" } else { "SILENT" }, sounding, level,
        vec![params.dial(0, false), params.dial(1, false), params.dial(2, true), params.dial(3, false)],
        vec![guide, lit, arcs, marker], pads, Vec::new(), vec![note_name(root), format!("{n} PARTIALS"), format!("{kind} \u{B7} k^{stretch:.2}{}", if frozen { " \u{B7} DRIFT FROZEN" } else { "" })],
        "HOLD PADS sound those bands   STICK stretch / cloud   L1 narrow   STICK CLICK freeze   R1 menu".into())
}

pub struct BentView<'a> {
    pub names: &'a [&'a str; 16],
    pub nodes: &'a [f32],
    pub pads: [f32; 16],
    pub latched: Vec<(usize, usize)>,
    /// The step sounding now, or -1 when stopped.
    pub step: i32,
    pub pattern: &'a [(u8, bool, bool); 16],
    pub params: &'a Params,
    pub level: f32,
}

pub fn bent_extra(v: BentView) -> SzykExtra {
    // A wire lands on the point's solder dot (the left of its chip), not on its name.
    let dot = |i: usize| (35.0 + (i % 4) as f32 * 122.0, 38.0 + (i / 4) as f32 * 56.0);
    // A wire hangs: both ends leave downwards, and the slack grows with the distance.
    let wire = |a: usize, b: usize| {
        let (p, q) = (dot(a), dot(b));
        let sag = 18.0 + 0.18 * ((p.0 - q.0).abs() + (p.1 - q.1).abs());
        format!("M {:.1} {:.1} C {:.1} {:.1} {:.1} {:.1} {:.1} {:.1} ", p.0, p.1, p.0, p.1 + sag, q.0, q.1 + sag, q.0, q.1)
    };
    // Live shorts chain the held pads in pad order: the same pairing the engine uses.
    let mut live = String::new();
    let mut prev: Option<usize> = None;
    for i in 0..16 {
        if v.pads[i] > 0.05 {
            if let Some(a) = prev {
                live += &wire(a, i);
            }
            prev = Some(i);
        }
    }
    let latched: String = v.latched.iter().filter(|(a, b)| *a < 16 && *b < 16).map(|(a, b)| wire(*a, *b)).collect();
    let mut values: Vec<f32> = (0..16).map(|i| v.nodes.get(i).copied().unwrap_or(0.0).abs().min(1.0)).collect();
    values.push(v.step as f32);
    values.extend(v.pattern.iter().map(|s| (s.0 as f32 / 12.0).min(1.0)));
    values.extend(v.pattern.iter().map(|s| (s.1 as u8 + 2 * s.2 as u8) as f32));
    let running = v.step >= 0;
    frame(2, "BENT", "ACID VOICE \u{B7} 16 SOLDER POINTS", if running { "RUNNING" } else { "STOPPED" }, running, v.level,
        vec![v.params.dial(0, false), v.params.dial(1, false), v.params.dial(2, true), v.params.dial(3, false)],
        vec![live, latched], v.pads, values, v.names.iter().map(|s| s.to_string()).collect(),
        format!("HOLD TWO PADS short them   L1 latch ({}/8)   STICK CLICK clear   STICK cutoff / resonance   R1 menu", v.latched.len()))
}

/// Graft. `spectrum` is what is being rendered; `a` and `b` are the two profiles' own spectra at the same pitch.
#[allow(clippy::too_many_arguments)]
pub fn graft_extra(spectrum: &[f32], a: &[f32], b: &[f32], params: &Params, morph: f32, note: Option<u8>, level: f32) -> SzykExtra {
    let h = |g: f32| g.clamp(0.0, 1.0).sqrt(); // sqrt: the weak upper harmonics carry the character
    let outline = |p: &[f32]| polyline(p.iter().enumerate().map(|(i, g)| (26.5 + i as f32 * 15.0, 270.0 - 230.0 * h(*g))));
    let mut values: Vec<f32> = (0..32).map(|i| h(spectrum.get(i).copied().unwrap_or(0.0))).collect();
    values.push(morph.clamp(0.0, 1.0));
    frame(3, "GRAFT", "SPECTRAL MORPH \u{B7} 32 HARMONICS + NOISE", if note.is_some() { "SOUNDING" } else { "SILENT" }, note.is_some(), level,
        vec![params.dial(0, false), params.dial(1, true), params.dial(2, false), readout("LEVEL", format!("{:.0}%", level * 100.0), level)],
        vec![outline(a), outline(b)], [0.0; 16], values, vec![note.map(note_name).unwrap_or_else(|| "\u{2014}".into()), "A \u{B7} BOWED".into(), "REED \u{B7} B".into()],
        "PADS notes   STICK \u{2190}\u{2192} morph   STICK \u{2191} vibrato   L1 hold level   R1 menu".into())
}

/// The UI half of a tool that has settings and a panel but no voice of its own (the CV tools): `Host` without the
/// mixer channel, the audio output, the notes and the voice jacks. An app keeps it in a field named `host`, so
/// `szyk_host_methods!` serves it too.
pub struct Deck {
    pub params: Arc<Params>,
    pub scope: Arc<Vec<AtomicF32>>,
    pub menu: bool,
    pub row: usize,
    pub knobs: Knobs,
}

impl Deck {
    pub fn new(defs: &'static [ParamDef], scope_len: usize) -> Self {
        Self { params: Params::new(defs), scope: scope(scope_len), menu: false, row: 0, knobs: Knobs::default() }
    }

    /// As `Host::tick`: R1 opens the menu; on the panel knob 1 and knob 2 turn the two settings in `play_knobs`.
    pub fn tick(&mut self, input: &Input, play_knobs: [usize; 2]) {
        if input.shoulder_press[1] {
            self.menu = !self.menu;
        }
        if self.menu {
            if input.navigation_steps != 0 {
                self.row = (self.row as i32 + input.navigation_steps).clamp(0, self.params.len() as i32 - 1) as usize;
            }
            if input.knob2 != 0 {
                self.params.nudge(self.row, input.knob2);
            }
            if input.knob2_press {
                self.params.reset(self.row);
            }
        } else {
            self.knobs.tick(&self.params, input, play_knobs);
        }
    }

    /// A tap on a card: see `Knobs::focus`.
    pub fn focus(&mut self, label: &str) -> bool {
        self.knobs.focus(&self.params, label)
    }

    /// The panel as the app built it, with its setting cards replaced by the knobs' (`Knobs::cards`).
    pub fn dress(&self, mut panel: SzykExtra) -> SzykExtra {
        panel.dials = self.knobs.cards(&self.params, std::mem::take(&mut panel.dials));
        panel
    }

    pub fn reset_label(&self, label: &str) -> bool {
        self.params.index(label).map(|i| self.params.reset(i)).is_some()
    }

    pub fn reset_row(&self, row: usize) -> bool {
        if row < self.params.len() {
            self.params.reset(row);
        }
        row < self.params.len()
    }
}

/// A rolling trace for a panel: the audio thread writes one value a block, the screen reads the last `len`
/// oldest first. `slots` is `len + 1` long: the last one is the write position.
pub fn trace_push(slots: &[AtomicF32], value: f32) {
    let n = slots.len() - 1;
    let at = (slots[n].get() as usize + 1) % n;
    slots[at].set(value);
    slots[n].set(at as f32);
}

pub fn trace_read(slots: &[AtomicF32]) -> Vec<f32> {
    let n = slots.len() - 1;
    let at = slots[n].get() as usize;
    (1..=n).map(|i| slots[(at + i) % n].get()).collect()
}

/// The `App` methods that are the same for all four apps: the settings as rows, dials and saved parameters come
/// straight from the app's `Host` (a field named `host`). Used inside each `impl App for ...`.
macro_rules! szyk_host_methods {
    () => {
        fn slint_rows(&self) -> Vec<(String, String, bool)> {
            self.host.params.rows()
        }
        fn slint_selected(&self) -> usize {
            self.host.row
        }
        // Every row is a number on its own range, so the bar's fill is its true place, not a guess from the text.
        fn slint_row_shapes(&self) -> Vec<crate::app::RowShape> {
            self.host.params.shapes()
        }
        fn adjust_setting(&mut self, index: usize, delta: i32) {
            if index < self.host.params.len() {
                self.host.params.nudge(index, delta);
            }
        }
        fn reset_setting(&mut self, label: &str) -> bool {
            self.host.reset_label(label)
        }
        fn reset_row(&mut self, row: usize) -> bool {
            self.host.reset_row(row)
        }
        fn focus_setting(&mut self, label: &str) -> bool {
            self.host.focus(label)
        }
        fn instance_params(&self) -> Vec<crate::app::Param> {
            self.host.params.save()
        }
        fn restore_params(&mut self, saved: &[crate::app::Param]) {
            self.host.params.restore(saved);
        }
        fn play_surface(&self) -> bool {
            true
        }
        // L1 is the app's own (freeze, narrow, latch, hold); without this the shell blanks it.
        fn owns_shoulders(&self) -> bool {
            true
        }
    };
}
pub(crate) use szyk_host_methods;

#[cfg(test)]
mod tests {
    use super::*;

    fn pct(v: f32) -> String {
        format!("{v:.0}%")
    }
    static FIVE: [ParamDef; 5] = [
        ParamDef { label: "Root", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: pct },
        ParamDef { label: "Tone", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: pct },
        ParamDef { label: "Decay", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: pct },
        ParamDef { label: "Drift", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: pct },
        ParamDef { label: "Space", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: pct },
    ];

    #[test]
    fn the_knobs_turn_the_lit_pair_and_a_press_of_knob_1_goes_through_every_setting() {
        let mut deck = Deck::new(&FIVE, 1);
        let names = |deck: &Deck, given: Vec<SzykDial>| deck.knobs.cards(&deck.params, given).iter().map(|d| format!("{}{}{}", d.label, if d.lit { "*" } else { "" }, d.unit)).collect::<Vec<_>>();
        let press = Input { knob1_press: true, ..Default::default() };
        // The app's own two first (Decay and Root here), then the rest in menu order.
        deck.tick(&Input::default(), [2, 0]);
        assert_eq!(names(&deck, Vec::new()), ["DECAY*KNOB 1", "ROOT*KNOB 2", "TONE", "DRIFT"]);
        deck.tick(&Input { knob1: 3, knob2: -2, ..Default::default() }, [2, 0]);
        assert_eq!((deck.params.get(2), deck.params.get(0)), (56.0, 46.0), "knob 1 turns the first lit card, knob 2 the second");
        // Knob 1 pressed: the next pair, and the knobs turn it. The cards stay where they are.
        deck.tick(&press, [2, 0]);
        assert_eq!(names(&deck, Vec::new()), ["DECAY", "ROOT", "TONE*KNOB 1", "DRIFT*KNOB 2"]);
        deck.tick(&Input { knob1: 1, knob2: 1, ..Default::default() }, [2, 0]);
        assert_eq!((deck.params.get(1), deck.params.get(3), deck.params.get(2)), (52.0, 52.0, 56.0));
        // Five settings: the third pair is the last two (it shares Drift with the pair before); then round again.
        deck.tick(&press, [2, 0]);
        assert_eq!(names(&deck, Vec::new()), ["ROOT", "TONE", "DRIFT*KNOB 1", "SPACE*KNOB 2"]);
        deck.tick(&press, [2, 0]);
        assert_eq!(names(&deck, Vec::new()), ["DECAY*KNOB 1", "ROOT*KNOB 2", "TONE", "DRIFT"]);
        // Every setting is reached by pressing knob 1 and nothing else.
        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..3 {
            seen.extend(deck.knobs.active(5));
            deck.tick(&press, [2, 0]);
        }
        assert_eq!(seen.len(), 5);
        // A tap on a card brings the knobs to it, and no card moves from under the finger.
        let before = names(&deck, Vec::new());
        assert!(deck.focus("Drift") && !deck.focus("Nothing"));
        assert_eq!(names(&deck, Vec::new()), ["DECAY", "ROOT", "TONE*KNOB 1", "DRIFT*KNOB 2"], "the last card: it pairs with the one before");
        assert!(deck.focus("Root"));
        assert_eq!(names(&deck, Vec::new()), ["DECAY", "ROOT*KNOB 1", "TONE*KNOB 2", "DRIFT"]);
        assert!(deck.focus("Tone"));
        assert_eq!(names(&deck, Vec::new()), ["DECAY", "ROOT*KNOB 1", "TONE*KNOB 2", "DRIFT"], "already under a knob: nothing changes");
        assert!(deck.focus("Decay"));
        assert_eq!(names(&deck, Vec::new()), before);
        // With a reading on the panel there are three setting cards; the reading keeps the last place.
        let out = || vec![readout("OUT", "1".into(), 0.5)];
        assert_eq!(names(&deck, out()), ["DECAY*KNOB 1", "ROOT*KNOB 2", "TONE", "OUT"]);
        assert!(deck.focus("Tone"));
        assert_eq!(names(&deck, out()), ["DECAY", "ROOT*KNOB 1", "TONE*KNOB 2", "OUT"]);
        deck.tick(&press, [2, 0]);
        assert_eq!(names(&deck, out()), ["TONE", "DRIFT*KNOB 1", "SPACE*KNOB 2", "OUT"]);
        // Knob 2 pressed: the pair goes back to its defaults; the others stay.
        deck.tick(&Input { knob1: 2, knob2: 2, ..Default::default() }, [2, 0]);
        deck.tick(&Input { knob2_press: true, ..Default::default() }, [2, 0]);
        assert_eq!((deck.params.get(3), deck.params.get(4), deck.params.get(1)), (50.0, 50.0, 52.0));
        // In the menu the knobs do not touch the pair.
        deck.tick(&Input { shoulder_press: [false, true], ..Default::default() }, [2, 0]);
        deck.tick(&Input { knob1: 5, knob1_press: true, ..Default::default() }, [2, 0]);
        assert_eq!((deck.params.get(3), names(&deck, out())[1].as_str()), (50.0, "DRIFT*KNOB 1"));
        // One setting, two settings: nothing breaks.
        static ONE: [ParamDef; 1] = [ParamDef { label: "Only", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: pct }];
        let mut one = Deck::new(&ONE, 1);
        one.tick(&Input { knob1: 1, knob2: 1, knob1_press: true, knob2_press: false, ..Default::default() }, [0, 1]);
        assert_eq!((one.params.get(0), names(&one, Vec::new())), (52.0, vec!["ONLY*KNOB 1".to_string()]));
        assert!(one.focus("Only"));
    }
}
