//! What a pedal is: its controls (knobs, switches and the hidden dip-switch layer), its look and its DSP
//! constructor. The engine maps every control's 0..1 position to a real value with the control's own
//! `Unit` before the DSP sees it, so the face text and the sound can never disagree.

use super::capture::NamSlot;
use std::sync::Arc;

pub const MAXP: usize = 16;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cat { Drive, Dynamics, Modulation, Delay, Reverb, Pitch, Filter, LoFi, Looper, Utility, Amp }
impl Cat {
    pub const ALL: [Cat; 11] = [Cat::Drive, Cat::Amp, Cat::Dynamics, Cat::Modulation, Cat::Delay, Cat::Reverb, Cat::Pitch, Cat::Filter, Cat::LoFi, Cat::Looper, Cat::Utility];
    pub fn name(self) -> &'static str {
        match self {
            Cat::Drive => "DRIVE", Cat::Dynamics => "DYNAMICS", Cat::Modulation => "MODULATION", Cat::Delay => "DELAY",
            Cat::Reverb => "REVERB", Cat::Pitch => "PITCH", Cat::Filter => "FILTER", Cat::LoFi => "LO-FI", Cat::Looper => "LOOPER", Cat::Utility => "UTILITY", Cat::Amp => "AMP & CAB",
        }
    }
}

/// How a 0..1 knob position becomes a number, and how that number is written.
#[derive(Clone, Copy)]
pub struct Unit { pub lo: f32, pub hi: f32, pub log: bool, pub suffix: &'static str, pub dp: u8 }
impl Unit {
    pub const fn pct() -> Unit { Unit { lo: 0.0, hi: 1.0, log: false, suffix: "%", dp: 100 } }
    pub const fn lin(lo: f32, hi: f32, suffix: &'static str, dp: u8) -> Unit { Unit { lo, hi, log: false, suffix, dp } }
    pub const fn log(lo: f32, hi: f32, suffix: &'static str) -> Unit { Unit { lo, hi, log: true, suffix, dp: 0 } }
    pub const fn db(lo: f32, hi: f32) -> Unit { Unit { lo, hi, log: false, suffix: " dB", dp: 1 } }
    pub fn real(&self, n: f32) -> f32 {
        let n = n.clamp(0.0, 1.0);
        if self.log { self.lo * (self.hi / self.lo).powf(n) } else { self.lo + (self.hi - self.lo) * n }
    }
    pub fn text(&self, n: f32) -> String {
        let v = self.real(n);
        if self.dp == 100 { return format!("{:.0}%", v * 100.0); }
        if self.suffix.trim() == "Hz" && v >= 1000.0 { return format!("{:.1} kHz", v / 1000.0); }
        format!("{:.*}{}", self.dp as usize, v, self.suffix)
    }
}

#[derive(Clone, Copy)]
pub enum Kind {
    Knob(Unit),
    /// A toggle with 2 or 3 (or more, as a stepped selector) named positions; the DSP reads the index.
    Sw(&'static [&'static str]),
}
#[derive(Clone, Copy)]
pub struct Ctl { pub name: &'static str, pub kind: Kind, pub def: f32, pub hidden: bool }
impl Ctl {
    pub fn is_switch(&self) -> bool { matches!(self.kind, Kind::Sw(_)) }
    pub fn steps(&self) -> usize { if let Kind::Sw(l) = self.kind { l.len() } else { 0 } }
    /// Real value the DSP sees: units for knobs, the position index for switches.
    pub fn real(&self, n: f32) -> f32 {
        match self.kind { Kind::Knob(u) => u.real(n), Kind::Sw(l) => (n.clamp(0.0, 1.0) * (l.len() - 1) as f32).round() }
    }
    pub fn text(&self, n: f32) -> String {
        match self.kind { Kind::Knob(u) => u.text(n), Kind::Sw(l) => l[(self.real(n) as usize).min(l.len() - 1)].to_string() }
    }
    /// Snap a position to its nearest step (switches only).
    pub fn snap(&self, n: f32) -> f32 {
        match self.kind { Kind::Sw(l) => (n.clamp(0.0, 1.0) * (l.len() - 1) as f32).round() / (l.len() - 1) as f32, _ => n.clamp(0.0, 1.0) }
    }
}
pub const fn knob(name: &'static str, def: f32, u: Unit) -> Ctl { Ctl { name, kind: Kind::Knob(u), def, hidden: false } }
pub const fn hknob(name: &'static str, def: f32, u: Unit) -> Ctl { Ctl { name, kind: Kind::Knob(u), def, hidden: true } }
/// A face toggle; `def` is the index of the starting position.
pub const fn sw(name: &'static str, labels: &'static [&'static str], def: usize) -> Ctl {
    Ctl { name, kind: Kind::Sw(labels), def: def as f32 / (labels.len() - 1) as f32, hidden: false }
}
/// A dip switch: hidden on the face, shown in Edit.
pub const fn dip(name: &'static str, on: bool) -> Ctl {
    Ctl { name, kind: Kind::Sw(&["OFF", "ON"]), def: if on { 1.0 } else { 0.0 }, hidden: true }
}
/// A hidden multi-position selector.
pub const fn hsw(name: &'static str, labels: &'static [&'static str], def: usize) -> Ctl {
    Ctl { name, kind: Kind::Sw(labels), def: def as f32 / (labels.len() - 1) as f32, hidden: true }
}

/// The enclosure drawn around a pedal (the UI picks a layout per style).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Case { Wide, Compact, Slab, Tall, Rack, Boutique, Round }

#[derive(Clone, Copy)]
pub struct Look {
    pub body: u32, pub trim: u32, pub knob: u32, pub mark: u32,
    /// Legend text colour on `body`.
    pub ink: u32, pub led: u32, pub case: Case,
}

/// Per-block context from the engine.
#[derive(Clone, Copy)]
pub struct Ctx {
    pub sr: f32,
    pub bpm: f32,
    /// The player has tapped a tempo (so synced controls follow `bpm`).
    pub tapped: bool,
    /// The pedal's second footswitch (HOLD, FREEZE, ...) is latched on.
    pub aux: bool,
    /// 0..1 phase of the board-wide tap clock (one cycle per beat).
    pub beat: f32,
    /// Block length in samples (the engine hands blocks of at most 32).
    pub n: usize,
    /// Board output mode: 0 mono (one channel, no right instances), 1 stereo, 2 ping / spread (stereo, delays ping-pong).
    pub mode: u8,
}

pub trait Pedal: Send {
    /// Mono, in place. `v` holds each control's real value.
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx);
    /// A reset to silence (type change, big jumps).
    fn reset(&mut self) {}
    /// Called once, on the UI thread, on the instance that serves the right channel: offset LFO phases, reseed noise,
    /// allocate what a delay needs. The left instance is the pedal exactly as it was in mono.
    fn set_right(&mut self, _sr: f32) {}
    /// True when the right instance sounds different from the left one (so the board must run both in stereo).
    fn wide(&self) -> bool { false }
    /// Capture pedals only: the slot's capture (shared by both channel instances), which channel this instance serves,
    /// and the id of the pair of instances it belongs to. Called on the UI thread, right after the pedal is built.
    fn attach_capture(&mut self, _slot: Arc<NamSlot>, _ch: usize, _owner: u32) {}
}

pub struct PedalDef {
    pub id: &'static str,
    pub name: &'static str,
    pub cat: Cat,
    pub ctls: &'static [Ctl],
    /// Tails keep ringing after bypass (delay, reverb).
    pub trails: bool,
    /// Label of the second footswitch, if the pedal has one.
    pub aux: Option<&'static str>,
    /// The slot-level RAMP time knob is drawn on the face (Chase-Bliss-style pedals); otherwise it lives in Edit.
    pub ramp_face: bool,
    pub look: Look,
    /// One line for the browser and the manual.
    pub blurb: &'static str,
    pub make: fn(f32) -> Box<dyn Pedal>,
}
impl PedalDef {
    pub fn defaults(&self) -> [f32; MAXP] {
        let mut a = [0.0; MAXP];
        for (i, c) in self.ctls.iter().enumerate() { a[i] = c.def; }
        a
    }
    pub fn face(&self) -> impl Iterator<Item = (usize, &Ctl)> { self.ctls.iter().enumerate().filter(|(_, c)| !c.hidden) }
    pub fn hidden(&self) -> impl Iterator<Item = (usize, &Ctl)> { self.ctls.iter().enumerate().filter(|(_, c)| c.hidden) }
    pub fn real_all(&self, n: &[f32; MAXP]) -> [f32; MAXP] {
        let mut a = [0.0; MAXP];
        for (i, c) in self.ctls.iter().enumerate() { a[i] = c.real(n[i]); }
        a
    }
}

/// A pedal definition with the common defaults (no tails, no second footswitch, RAMP in Edit).
pub const fn pdef(id: &'static str, name: &'static str, cat: Cat, ctls: &'static [Ctl], look: Look, make: fn(f32) -> Box<dyn Pedal>, blurb: &'static str) -> PedalDef {
    PedalDef { id, name, cat, ctls, trails: false, aux: None, ramp_face: false, look, blurb, make }
}

pub const fn look(body: u32, trim: u32, knob: u32, mark: u32, ink: u32, led: u32, case: Case) -> Look { Look { body, trim, knob, mark, ink, led, case } }

/// Every pedal, in browser order.
pub fn all() -> &'static [&'static PedalDef] {
    use super::*;
    static ALL: std::sync::OnceLock<Vec<&'static PedalDef>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        let mut v: Vec<&'static PedalDef> = Vec::new();
        v.extend(drive::DEFS.iter());
        v.extend(dynamics::DEFS.iter());
        v.extend(modfx::DEFS.iter());
        v.extend(delay::DEFS.iter());
        v.extend(reverb::DEFS.iter());
        v.extend(pitch::DEFS.iter());
        v.extend(filter::DEFS.iter());
        v.extend(lofi::DEFS.iter());
        v.extend(looper::DEFS.iter());
        v.extend(time_fx::DELAY_DEFS.iter());
        v.extend(time_fx_verbs::DEFS.iter());
        v.extend(tone_fx::DEFS.iter());
        v.extend(tone_fx2::DEFS.iter());

        v.extend(amps::DEFS.iter());
        v.extend(fuzz::DEFS.iter());
        v.extend(dynamics_more::DEFS.iter());
        v.extend(eq::DEFS.iter());
        v.extend(capture::DEFS.iter());
        v
    })
}
pub fn by_id(id: &str) -> Option<usize> { all().iter().position(|d| d.id == id) }
