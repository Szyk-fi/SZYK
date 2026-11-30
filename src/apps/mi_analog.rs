//! The analog Mutable Instruments modules, modelled from their published behaviour.
//!
//! Veils, Blinds, Shades, Kinks, Links, Ripples, Shelves, Blades and Ears have no firmware: they are
//! analog circuits (Veils and Blades use the V2164 quad VCA; Ripples, Shelves, Kinks and Ears are
//! discrete or op-amp designs). There is no C++ to compile and no golden to compare with, so each module
//! here is an equation-level model of what the manual and the bill of materials say it does, with a
//! measurement-style test per stated number (a CV law, a corner, a slope, a sum). Every panel jack is a
//! jack here: signal jacks are audio sources picked in the menu (1.0 = 5 V, DC-coupled, so a CV, an LFO
//! or an audio signal all work), CV jacks are mod inputs `"<App>: <jack>"` (block rate, 1.0 = 5 V), and
//! every output is an audio source `"<App>: <output>"` and a mod output of the same name. The standard
//! module jacks of the device are added where the panel has the matching input: `V/Oct` on the three
//! filters (their 1 V/oct input), `Trig` on Kinks (the S&H trigger), `Level` on all (the speaker feed).
//! `Monitor` picks which output is heard from the speaker (a simulator choice, not a panel control).
//!
//! Sources (mutable-instruments-documentation, pichenettes.github.io, CC BY-SA 3.0):
//!   Blinds: modules/blinds (+5 V normal, gain +-2, +5 V CV = gain 1, outputs sum down the chain);
//!   Kinks: modules/kinks (rectifier, max/min logic, S&H droop < 0.8 mV/s, noise sigma 1.8 V, 100 us sample);
//!   Links: modules/links (1:3 multiple, 2:2 summer, 3:1 mixer with 1/3 gain per input);
//!   Shelves: modules/shelves (20 Hz..20 kHz, +-15 dB, gain CV 3 dB/V, freq CV 1 V/oct, Q 1..10);
//!   Blades: modules/blades (8 Hz..18 kHz, 2-pole state-variable, LP-BP-HP morph, single/parallel/series,
//!     soft clip to two-stage wavefold, 0 dB at 11 o'clock, 2 V on an unpatched DRIVE CV);
//!   Ears: modules/ears (0..+40 dB, gate output +8 V, three follower and three gate presets);
//!   Veils, Shades, Ripples: the module pages were unreachable; the models rest on the module designs
//!     (V2164 33 mV/dB law shared with Frames; Ripples as the four-pole transistor-ladder family).
//!
//! What is approximate (also in docs/MI_MODULES.md): Veils' exponential span (15 dB/V over 8 V) and unity
//! maximum gain; Shades' normalled voltage (the jumper is the `Normalled to` switch, default +5 V); Ripples'
//! frequency range, the BP2 output and the saturation; Blades' fold curve and mode/routing CV scaling;
//! Shelves' section order (low shelf, P1, P2, high shelf); Kinks' S&H trigger threshold (+2 V) and the
//! direction of the droop; Ears' follower times, gate thresholds and clip level (none is published); the
//! contact microphone (the sim has no panel microphone: Ears hears its `Input` source).
//! Power draw is not modelled (the Volts of the Eurorack rule is n/a for a power-free sim).

use super::mi_kit::{Controls, CvOuts, Keys, MiApp, Module, NoteQueue, Spec};
use crate::app::play_kit::{KitConfig, Layer, Routes};
use crate::audio::AudioProcessor;
use crate::audio_bus::{AudioBus, NO_SOURCE};
use crate::mixer_bus::MixerBus;
use crate::modbus::{jack, CvJack, ModBus, ModuleJacks};
use crate::util::AtomicF32;
use embedded_graphics::pixelcolor::Rgb565;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

pub const IDS: [&str; 9] = ["veils", "blinds", "shades", "kinks", "links", "ripples", "shelves", "blades", "ears"];
const NAMES: [&str; 9] = ["Veils", "Blinds", "Shades", "Kinks", "Links", "Ripples", "Shelves", "Blades", "Ears"];
const KICKERS: [&str; 9] = ["QUAD VCA", "QUAD POLARIZER", "ATTENUVERTER MIXER", "UTILITIES", "BUFFERED MULTIPLE", "FOUR-POLE FILTER", "EQUALIZER", "DUAL FILTER", "CONTACT MIC"];

const MAXC: usize = 20; // controls
const MAXI: usize = 8; // audio inputs
const MAXO: usize = 7; // outputs
const MAXCV: usize = 9; // CV inputs
const CAP: usize = 8192;

/// Frequency range of Blades / Ripples' cutoff knob: 8 Hz to 18 kHz (Blades manual).
const F_LO: f32 = 8.0;
const OCT_SPAN: f32 = 11.135_7; // log2(18000 / 8)

fn pm(v: f32) -> String {
    format!("{:+.0}%", v * 100.0)
}
fn db(v: f32) -> String {
    format!("{v:+.1} dB")
}
fn cutoff_text(v: f32) -> String {
    let f = F_LO * (v * OCT_SPAN).exp2();
    if f >= 1000.0 { format!("{:.2} kHz", f / 1000.0) } else { format!("{f:.0} Hz") }
}
fn eq_text(v: f32) -> String {
    let f = 20.0 * 1000f32.powf(v);
    if f >= 1000.0 { format!("{:.2} kHz", f / 1000.0) } else { format!("{f:.0} Hz") }
}
fn qtext(v: f32) -> String {
    format!("{v:.1}")
}
fn response_text(v: f32) -> String {
    if v <= 0.02 { "Linear".into() } else if v >= 0.98 { "Exponential".into() } else { format!("Linear to exp {:.0}%", v * 100.0) }
}
fn mode_text(v: f32) -> String {
    if v <= 0.02 { "Low-pass".into() } else if v >= 0.98 { "High-pass".into() } else if (v - 0.5).abs() <= 0.02 { "Band-pass".into() }
    else if v < 0.5 { format!("LP to BP {:.0}%", v * 200.0) } else { format!("BP to HP {:.0}%", (v - 0.5) * 200.0) }
}
fn fold_text(v: f32) -> String {
    if v <= 0.02 { "Soft clip".into() } else if v >= 0.98 { "Wavefold".into() } else { format!("Clip to fold {:.0}%", v * 100.0) }
}
fn routing_text(v: f32) -> String {
    if v <= 0.02 { "Single".into() } else if v >= 0.98 { "Series".into() } else if (v - 0.5).abs() <= 0.02 { "Parallel".into() }
    else if v < 0.5 { format!("Single to par. {:.0}%", v * 200.0) } else { format!("Par. to series {:.0}%", (v - 0.5) * 200.0) }
}
fn gain_db_text(v: f32) -> String {
    format!("+{v:.0} dB")
}

const MON_4: [&str; 4] = ["Out 1", "Out 2", "Out 3", "Out 4"];
const MON_3: [&str; 3] = ["Out 1", "Out 2", "Out 3"];
const MON_KINKS: [&str; 7] = ["Inverted", "Half-wave", "Full-wave", "Max", "Min", "Noise", "S&H"];
const MON_LINKS: [&str; 6] = ["Multiple 1", "Multiple 2", "Multiple 3", "Sum 1", "Sum 2", "Mix"];
const MON_RIPPLES: [&str; 4] = ["LP2", "BP2", "LP3", "LP4"];
const MON_SHELVES: [&str; 7] = ["Out", "P1 LP", "P1 BP", "P1 HP", "P2 LP", "P2 BP", "P2 HP"];
const MON_BLADES: [&str; 3] = ["Main", "Out 1", "Out 2"];
const MON_EARS: [&str; 3] = ["Audio", "Envelope", "Gate"];
const NORMALLED: [&str; 2] = ["+5 V", "+10 V"];
const FOLLOW: [&str; 3] = ["Fast", "Medium", "Slow"];
const SENSE: [&str; 3] = ["High", "Medium", "Low"];
const ON_OFF: [&str; 2] = ["Off", "On"];

static SP_VEILS: [Spec; 9] = [
    Spec::knob("Gain 1", 0.8).scaled(),
    Spec::knob("Gain 2", 0.8).scaled(),
    Spec::knob("Gain 3", 0.8).scaled(),
    Spec::knob("Gain 4", 0.8).scaled(),
    Spec::range("Response 1", 0.0, 1.0, 1.0, response_text),
    Spec::range("Response 2", 0.0, 1.0, 1.0, response_text),
    Spec::range("Response 3", 0.0, 1.0, 1.0, response_text),
    Spec::range("Response 4", 0.0, 1.0, 1.0, response_text),
    Spec::switch("Monitor", &MON_4, 3),
];
static SP_BLINDS: [Spec; 9] = [
    Spec::range("Gain 1", -1.0, 1.0, 0.5, pm).scaled(),
    Spec::range("Gain 2", -1.0, 1.0, 0.5, pm).scaled(),
    Spec::range("Gain 3", -1.0, 1.0, 0.5, pm).scaled(),
    Spec::range("Gain 4", -1.0, 1.0, 0.5, pm).scaled(),
    Spec::range("Mod Amount 1", -1.0, 1.0, 0.0, pm),
    Spec::range("Mod Amount 2", -1.0, 1.0, 0.0, pm),
    Spec::range("Mod Amount 3", -1.0, 1.0, 0.0, pm),
    Spec::range("Mod Amount 4", -1.0, 1.0, 0.0, pm),
    Spec::switch("Monitor", &MON_4, 3),
];
static SP_SHADES: [Spec; 5] = [
    Spec::range("Gain 1", -1.0, 1.0, 0.5, pm).scaled(),
    Spec::range("Gain 2", -1.0, 1.0, 0.5, pm).scaled(),
    Spec::range("Gain 3", -1.0, 1.0, 0.5, pm).scaled(),
    Spec::switch("Normalled to", &NORMALLED, 0),
    Spec::switch("Monitor", &MON_3, 2),
];
static SP_KINKS: [Spec; 1] = [Spec::switch("Monitor", &MON_KINKS, 2)];
static SP_LINKS: [Spec; 1] = [Spec::switch("Monitor", &MON_LINKS, 5)];
static SP_RIPPLES: [Spec; 5] = [
    Spec::range("Frequency", 0.0, 1.0, 0.5, cutoff_text),
    Spec::knob("Resonance", 0.0),
    Spec::range("FM Amount", -1.0, 1.0, 0.0, pm),
    Spec::knob("Gain", 0.5),
    Spec::switch("Monitor", &MON_RIPPLES, 3),
];
static SP_SHELVES: [Spec; 11] = [
    Spec::range("Low Freq", 0.0, 1.0, 0.25, eq_text),
    Spec::range("Low Gain", -15.0, 15.0, 0.0, db),
    Spec::range("P1 Freq", 0.0, 1.0, 0.45, eq_text),
    Spec::range("P1 Gain", -15.0, 15.0, 0.0, db),
    Spec::range("P1 Q", 1.0, 10.0, 2.0, qtext),
    Spec::range("P2 Freq", 0.0, 1.0, 0.65, eq_text),
    Spec::range("P2 Gain", -15.0, 15.0, 0.0, db),
    Spec::range("P2 Q", 1.0, 10.0, 2.0, qtext),
    Spec::range("High Freq", 0.0, 1.0, 0.8, eq_text),
    Spec::range("High Gain", -15.0, 15.0, 0.0, db),
    Spec::switch("Monitor", &MON_SHELVES, 0),
];
static SP_BLADES: [Spec; 17] = [
    Spec::range("Frequency 1", 0.0, 1.0, 0.5, cutoff_text),
    Spec::range("Frequency 2", 0.0, 1.0, 0.5, cutoff_text),
    Spec::knob("Resonance 1", 0.2),
    Spec::knob("Resonance 2", 0.2),
    Spec::knob("Drive 1", 0.37),
    Spec::knob("Drive 2", 0.37),
    Spec::range("Mode 1", 0.0, 1.0, 0.0, mode_text),
    Spec::range("Mode 2", 0.0, 1.0, 0.0, mode_text),
    Spec::range("Response", 0.0, 1.0, 0.0, fold_text),
    Spec::range("Routing", 0.0, 1.0, 0.5, routing_text),
    Spec::switch("Cutoff Coupling", &ON_OFF, 0),
    Spec::range("Freq Att 1", -1.0, 1.0, 0.0, pm),
    Spec::range("Freq Att 2", -1.0, 1.0, 0.0, pm),
    Spec::range("Res Att 1", -1.0, 1.0, 0.0, pm),
    Spec::range("Res Att 2", -1.0, 1.0, 0.0, pm),
    Spec::range("Routing Att", -1.0, 1.0, 0.0, pm),
    Spec::switch("Monitor", &MON_BLADES, 0),
];
static SP_EARS: [Spec; 4] = [
    Spec::range("Gain", 0.0, 40.0, 20.0, gain_db_text),
    Spec::switch("Follower", &FOLLOW, 1),
    Spec::switch("Gate Sensitivity", &SENSE, 1),
    Spec::switch("Monitor", &MON_EARS, 0),
];

fn specs(k: usize) -> &'static [Spec] {
    match k {
        0 => &SP_VEILS,
        1 => &SP_BLINDS,
        2 => &SP_SHADES,
        3 => &SP_KINKS,
        4 => &SP_LINKS,
        5 => &SP_RIPPLES,
        6 => &SP_SHELVES,
        7 => &SP_BLADES,
        _ => &SP_EARS,
    }
}

/// Which control is the Monitor switch.
const MONITOR: [usize; 9] = [8, 8, 4, 0, 0, 4, 10, 16, 3];

/// Audio (signal) inputs of the panel, in the order the engines read them, and what an unpatched one is.
const INPUTS: [&[(&str, &str)]; 9] = [
    &[("In 1", "silence"), ("In 2", "silence"), ("In 3", "silence"), ("In 4", "silence")],
    &[("In 1", "normalled +5 V"), ("In 2", "normalled +5 V"), ("In 3", "normalled +5 V"), ("In 4", "normalled +5 V"), ("Mod 1", "normalled 0 V"), ("Mod 2", "normalled 0 V"), ("Mod 3", "normalled 0 V"), ("Mod 4", "normalled 0 V")],
    &[("In 1", "normalled +5 V"), ("In 2", "normalled +5 V"), ("In 3", "normalled +5 V")],
    &[("Sign In", "normalled 0 V"), ("Logic A", "normalled 0 V"), ("Logic B", "normalled 0 V"), ("S&H In", "noise"), ("S&H Trig", "none")],
    &[("Multiple In", "normalled 0 V"), ("Sum A", "normalled 0 V"), ("Sum B", "normalled 0 V"), ("Mix 1", "normalled 0 V"), ("Mix 2", "normalled 0 V"), ("Mix 3", "normalled 0 V")],
    &[("In", "silence"), ("FM", "normalled 0 V")],
    &[("In", "silence")],
    &[("In 1", "silence"), ("In 2", "filter 1")],
    &[("Input", "no microphone")],
];

/// CV jacks (block rate, 1.0 = 5 V): registered as mod inputs "<App>: <name>".
const CVS: [&[&str]; 9] = [
    &["CV 1", "CV 2", "CV 3", "CV 4"],
    &["Mod 1", "Mod 2", "Mod 3", "Mod 4"],
    &[],
    &[],
    &[],
    &["Frequency CV", "Resonance CV", "Gain CV"],
    &["Gain CV"],
    &["Freq CV 1", "Freq CV 2", "Res CV 1", "Res CV 2", "Mode CV 1", "Mode CV 2", "Drive CV 1", "Drive CV 2", "Routing CV"],
    &[],
];

const OUTS: [&[&str]; 9] = [
    &["Out 1", "Out 2", "Out 3", "Out 4"],
    &["Out 1", "Out 2", "Out 3", "Out 4"],
    &["Out 1", "Out 2", "Out 3"],
    &["Inverted", "Half-wave", "Full-wave", "Max", "Min", "Noise", "S&H"],
    &["Multiple 1", "Multiple 2", "Multiple 3", "Sum 1", "Sum 2", "Mix"],
    &["LP2", "BP2", "LP3", "LP4"],
    &["Out", "P1 LP", "P1 BP", "P1 HP", "P2 LP", "P2 BP", "P2 HP"],
    &["Out 1", "Out 2", "Main"],
    &["Audio", "Envelope", "Gate"],
];

const JACKS: [u8; 9] = [
    jack::LEVEL,
    jack::LEVEL,
    jack::LEVEL,
    jack::TRIG | jack::LEVEL,
    jack::LEVEL,
    jack::VOCT | jack::LEVEL,
    jack::VOCT | jack::LEVEL,
    jack::VOCT | jack::LEVEL,
    jack::LEVEL,
];

// ------------------------------------------------------------------------------------------------
// The engines
// ------------------------------------------------------------------------------------------------

/// One block's parameters: control values (switches as their index), CV jacks, the standard jacks.
#[derive(Clone)]
pub struct P {
    pub c: [f32; MAXC],
    pub cv: [f32; MAXCV],
    pub cv_on: [bool; MAXCV],
    pub patched: [bool; MAXI],
    pub semis: f32,
    pub trig: bool,
    pub sr: f32,
}

impl P {
    pub fn new(c: &[f32]) -> P {
        let mut p = P { c: [0.0; MAXC], cv: [0.0; MAXCV], cv_on: [false; MAXCV], patched: [false; MAXI], semis: 0.0, trig: false, sr: 48_000.0 };
        p.c[..c.len()].copy_from_slice(c);
        p
    }
}

pub struct Io {
    pub ins: [Vec<f32>; MAXI],
    pub outs: [Vec<f32>; MAXO],
}

impl Io {
    fn new() -> Io {
        Io { ins: std::array::from_fn(|_| Vec::with_capacity(CAP)), outs: std::array::from_fn(|_| Vec::with_capacity(CAP)) }
    }
    fn size(&mut self, n: usize) {
        for v in self.outs.iter_mut() {
            v.clear();
            v.resize(n, 0.0);
        }
    }
}

pub trait Engine: Send {
    /// Renders `n` frames of `io.ins` into `io.outs`.
    fn run(&mut self, io: &mut Io, n: usize, p: &P);
}

fn tpt_g(f: f32, sr: f32) -> f32 {
    (std::f32::consts::PI * f.clamp(1.0, 0.45 * sr) / sr).tan()
}

fn cutoff_hz(octaves_over_lo: f32) -> f32 {
    F_LO * octaves_over_lo.clamp(-4.0, OCT_SPAN + 3.0).exp2()
}

// ---- Veils -----------------------------------------------------------------------------------

/// The V2164 law of Frames and Veils: the control voltage sets dB linearly. Veils' CV spans 0..8 V; the
/// exponential response is 15 dB/V over those 8 V (approximate), the linear response is gain = control.
const VEILS_SPAN_V: f32 = 8.0;
const VEILS_DB_PER_V: f32 = 15.0;

pub fn veils_gain(knob: f32, cv_bus: f32, response: f32) -> f32 {
    let c = (knob + cv_bus * 5.0 / VEILS_SPAN_V).clamp(0.0, 1.0);
    let e = 10f32.powf(-(1.0 - c) * VEILS_SPAN_V * VEILS_DB_PER_V / 20.0);
    (1.0 - response) * e + response * c
}

#[derive(Default)]
struct Veils {
    prev: [f32; 4],
    primed: bool,
}

impl Engine for Veils {
    fn run(&mut self, io: &mut Io, n: usize, p: &P) {
        let g: [f32; 4] = std::array::from_fn(|c| veils_gain(p.c[c], p.cv[c], p.c[4 + c]));
        if !self.primed {
            self.prev = g;
            self.primed = true;
        }
        for i in 0..n {
            let t = (i + 1) as f32 / n as f32;
            let mut acc = 0.0;
            for c in 0..4 {
                let gain = self.prev[c] + (g[c] - self.prev[c]) * t;
                acc += io.ins[c][i] * gain;
                // An unpatched output passes its signal on: output k carries channels 1..k.
                io.outs[c][i] = acc;
            }
        }
        self.prev = g;
    }
}

// ---- Blinds ----------------------------------------------------------------------------------

/// `gain = big knob + small knob * Vmod`, limited to +-2; `Vout = Vin * gain` with an unpatched Vin at +5 V.
pub fn blinds_gain(knob: f32, amount: f32, vmod_bus: f32) -> f32 {
    (knob + amount * vmod_bus).clamp(-2.0, 2.0)
}

#[derive(Default)]
struct Blinds;

impl Engine for Blinds {
    fn run(&mut self, io: &mut Io, n: usize, p: &P) {
        for i in 0..n {
            let mut acc = 0.0;
            for c in 0..4 {
                let vin = if p.patched[c] { io.ins[c][i] } else { 1.0 };
                let vmod = io.ins[4 + c][i] + p.cv[c];
                acc += vin * blinds_gain(p.c[c], p.c[4 + c], vmod);
                io.outs[c][i] = acc;
            }
        }
    }
}

// ---- Shades ----------------------------------------------------------------------------------

#[derive(Default)]
struct Shades;

impl Engine for Shades {
    fn run(&mut self, io: &mut Io, n: usize, p: &P) {
        let norm = if p.c[3] >= 1.0 { 2.0 } else { 1.0 };
        for i in 0..n {
            let mut acc = 0.0;
            for c in 0..3 {
                let vin = if p.patched[c] { io.ins[c][i] } else { norm };
                acc += vin * p.c[c];
                io.outs[c][i] = acc;
            }
        }
    }
}

// ---- Kinks -----------------------------------------------------------------------------------

/// Noise: standard deviation 1.8 V (Kinks manual), i.e. 0.36 on the 5 V bus.
pub const KINKS_NOISE_SIGMA: f32 = 1.8 / 5.0;
/// S&H droop < 0.8 mV/s (manual); the sign of the drift is not published: toward 0 V is assumed.
const KINKS_DROOP_PER_S: f32 = 0.0008 / 5.0;
/// The comparator level of the S&H trigger is not published: +2 V is assumed.
const KINKS_TRIG_LEVEL: f32 = 2.0 / 5.0;

struct Kinks {
    held: f32,
    last_trig: bool,
    rng: u32,
}

impl Kinks {
    fn new() -> Kinks {
        Kinks { held: 0.0, last_trig: false, rng: 0x2545_F491 }
    }
    fn uniform(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        ((self.rng >> 8) as f32 + 0.5) / 16_777_216.0
    }
    fn gauss(&mut self) -> f32 {
        let (u1, u2) = (self.uniform(), self.uniform());
        (-2.0 * u1.ln()).sqrt() * (std::f32::consts::TAU * u2).cos()
    }
}

impl Engine for Kinks {
    fn run(&mut self, io: &mut Io, n: usize, p: &P) {
        let droop = KINKS_DROOP_PER_S / p.sr;
        let mut jack_trig = p.trig;
        for i in 0..n {
            let x = io.ins[0][i];
            io.outs[0][i] = -x;
            io.outs[1][i] = x.max(0.0);
            io.outs[2][i] = x.abs();
            let (a, b) = (io.ins[1][i], io.ins[2][i]);
            io.outs[3][i] = a.max(b);
            io.outs[4][i] = a.min(b);
            let noise = self.gauss() * KINKS_NOISE_SIGMA;
            io.outs[5][i] = noise;
            let t = p.patched[4] && io.ins[4][i] >= KINKS_TRIG_LEVEL;
            let fire = (t && !self.last_trig) || jack_trig;
            jack_trig = false;
            self.last_trig = t;
            if fire {
                self.held = if p.patched[3] { io.ins[3][i] } else { noise };
            } else if self.held.abs() <= droop {
                self.held = 0.0;
            } else {
                self.held -= droop * self.held.signum();
            }
            io.outs[6][i] = self.held;
        }
    }
}

// ---- Links -----------------------------------------------------------------------------------

#[derive(Default)]
struct Links;

impl Engine for Links {
    fn run(&mut self, io: &mut Io, n: usize, _p: &P) {
        for i in 0..n {
            let m = io.ins[0][i];
            for o in 0..3 {
                io.outs[o][i] = m;
            }
            let s = io.ins[1][i] + io.ins[2][i];
            io.outs[3][i] = s;
            io.outs[4][i] = s;
            io.outs[5][i] = (io.ins[3][i] + io.ins[4][i] + io.ins[5][i]) / 3.0;
        }
    }
}

// ---- Ripples ---------------------------------------------------------------------------------

/// Four one-pole sections in a zero-delay-feedback ladder (Zavalishin's TPT form), feedback gain
/// `k = 4.2 * resonance` (a linear ladder oscillates at k = 4, at the cutoff). The input stage saturates
/// (`2 tanh(u / 2)`) so the self-oscillation settles.
pub const RIPPLES_K_MAX: f32 = 4.2;

struct Ripples {
    s: [f32; 4],
}

impl Engine for Ripples {
    fn run(&mut self, io: &mut Io, n: usize, p: &P) {
        let base = p.c[0] * OCT_SPAN + p.semis / 12.0 + p.cv[0] * 5.0;
        let fm_amt = p.c[2];
        let k = (p.c[1] + p.cv[1]).clamp(0.0, 1.0) * RIPPLES_K_MAX;
        let gain = ((p.c[3] + p.cv[2]) * 2.0).clamp(0.0, 4.0);
        for i in 0..n {
            let oct = base + fm_amt * io.ins[1][i] * 5.0;
            let g = tpt_g(cutoff_hz(oct), p.sr);
            let big_g = g / (1.0 + g);
            let beta = 1.0 - big_g;
            let [s1, s2, s3, s4] = self.s;
            let g2 = big_g * big_g;
            let g4 = g2 * g2;
            let s_sum = g2 * big_g * beta * s1 + g2 * beta * s2 + big_g * beta * s3 + beta * s4;
            let x = io.ins[0][i] * gain;
            let u = (x - k * s_sum) / (1.0 + k * g4);
            let u = 2.0 * (u * 0.5).tanh();
            let y1 = big_g * u + beta * s1;
            let y2 = big_g * y1 + beta * s2;
            let y3 = big_g * y2 + beta * s3;
            let y4 = big_g * y3 + beta * s4;
            self.s = [2.0 * y1 - s1, 2.0 * y2 - s2, 2.0 * y3 - s3, 2.0 * y4 - s4];
            io.outs[0][i] = y2;
            io.outs[1][i] = 2.0 * (y1 - y2);
            io.outs[2][i] = y3;
            io.outs[3][i] = y4;
        }
    }
}

// ---- Shelves ---------------------------------------------------------------------------------

struct Svf {
    s1: f32,
    s2: f32,
}

impl Svf {
    /// (lp, bp, hp) of the TPT state-variable filter; `bp` is the integrator output, whose peak is 1/k.
    fn tick(&mut self, x: f32, g: f32, k: f32) -> (f32, f32, f32) {
        let hp = (x - (k + g) * self.s1 - self.s2) / (1.0 + g * (g + k));
        let bp = g * hp + self.s1;
        self.s1 = g * hp + bp;
        let lp = g * bp + self.s2;
        self.s2 = g * bp + lp;
        (lp, bp, hp)
    }
}

/// A one-pole low-pass in TPT form.
fn onepole_lp(state: &mut f32, x: f32, g: f32) -> f32 {
    let v = (x - *state) * g / (1.0 + g);
    let y = v + *state;
    *state = y + v;
    y
}

struct Shelves {
    low: f32,
    high: f32,
    p1: Svf,
    p2: Svf,
}

impl Engine for Shelves {
    fn run(&mut self, io: &mut Io, n: usize, p: &P) {
        let shift = p.semis / 12.0;
        let freq = |knob: f32| 20.0 * 1000f32.powf(knob) * shift.exp2();
        // Global GAIN CV: 3 dB/V on both shelves (manual); the cut/boost never exceeds +15 dB, and CV can pull it to -40 dB.
        let shelf_db = |knob: f32| (knob + 3.0 * p.cv[0] * 5.0).clamp(-40.0, 15.0);
        let gain_db = |knob: f32| knob.clamp(-15.0, 15.0);
        let lin = |d: f32| 10f32.powf(d / 20.0);
        let (g_low, g_high) = (tpt_g(freq(p.c[0]), p.sr), tpt_g(freq(p.c[8]), p.sr));
        let (gl, gh) = (lin(shelf_db(p.c[1])), lin(shelf_db(p.c[9])));
        let (g1, g2) = (tpt_g(freq(p.c[2]), p.sr), tpt_g(freq(p.c[5]), p.sr));
        let (a1, a2) = (lin(gain_db(p.c[3])), lin(gain_db(p.c[6])));
        let (k1, k2) = (1.0 / p.c[4].max(0.5), 1.0 / p.c[7].max(0.5));
        for i in 0..n {
            let x = io.ins[0][i];
            // Low shelf: DC gain gl, unity above the corner.
            let lp = onepole_lp(&mut self.low, x, g_low);
            let y = x + (gl - 1.0) * lp;
            // Two parametric sections: a peak of gain a at the centre, bandwidth 1/Q; the section's own LP, BP, HP are the jacks.
            let (l1, b1, h1) = self.p1.tick(y, g1, k1);
            let y = y + (a1 - 1.0) * k1 * b1;
            let (l2, b2, h2) = self.p2.tick(y, g2, k2);
            let y = y + (a2 - 1.0) * k2 * b2;
            // High shelf: unity below the corner, gain gh above.
            let lph = onepole_lp(&mut self.high, y, g_high);
            let y = y + (gh - 1.0) * (y - lph);
            io.outs[0][i] = y;
            io.outs[1][i] = l1;
            io.outs[2][i] = k1 * b1;
            io.outs[3][i] = h1;
            io.outs[4][i] = l2;
            io.outs[5][i] = k2 * b2;
            io.outs[6][i] = h2;
        }
    }
}

// ---- Blades ----------------------------------------------------------------------------------

/// The drive stage: gain `(d / 0.57)^2` (0 dB at 11 o'clock with the unpatched 2 V), then a morph from
/// soft clipping (tanh) to a two-stage wavefolder (sin(sin x), approximate: the circuit's fold is unpublished).
pub fn blades_drive(x: f32, drive: f32, response: f32) -> f32 {
    let g = (drive / 0.57).powi(2);
    let v = x * g;
    (1.0 - response) * v.tanh() + response * v.sin().sin()
}

struct BladesFilter {
    svf: Svf,
}

impl BladesFilter {
    fn new() -> BladesFilter {
        // A tiny state seeds the self-oscillation, as thermal noise does in the circuit.
        BladesFilter { svf: Svf { s1: 1e-4, s2: 0.0 } }
    }
    /// `res` 0..1, `mode` 0 LP .. 0.5 BP .. 1 HP.
    fn tick(&mut self, x: f32, g: f32, res: f32, mode: f32) -> f32 {
        let k = 2.0 * (1.0 - res.clamp(0.0, 1.0) * 1.08);
        let (lp, bp, hp) = self.svf.tick(x, g, k);
        // The integrator saturates: constant-amplitude self-oscillation.
        self.svf.s1 = 4.0 * (self.svf.s1 * 0.25).tanh();
        let bpn = k.clamp(0.25, 2.0) * bp;
        if mode < 0.5 { (1.0 - 2.0 * mode) * lp + 2.0 * mode * bpn } else { (2.0 - 2.0 * mode) * bpn + (2.0 * mode - 1.0) * hp }
    }
}

struct Blades {
    f1: BladesFilter,
    f2: BladesFilter,
}

impl Engine for Blades {
    fn run(&mut self, io: &mut Io, n: usize, p: &P) {
        let v = p.semis / 12.0;
        let oct1 = p.c[0] * OCT_SPAN + v + p.c[11] * p.cv[0] * 5.0;
        let oct2 = if p.c[10] >= 1.0 { oct1 + (p.c[1] - 0.5) * OCT_SPAN } else { p.c[1] * OCT_SPAN + v + p.c[12] * p.cv[1] * 5.0 };
        let (g1, g2) = (tpt_g(cutoff_hz(oct1), p.sr), tpt_g(cutoff_hz(oct2), p.sr));
        let res1 = p.c[2] + p.c[13] * p.cv[2];
        let res2 = p.c[3] + p.c[14] * p.cv[3];
        let mode1 = (p.c[6] + p.cv[4]).clamp(0.0, 1.0);
        let mode2 = (p.c[7] + p.cv[5]).clamp(0.0, 1.0);
        // DRIVE CV: an unpatched jack is a fixed 2 V; the knob offsets it.
        let dv = |on: bool, cv: f32| if on { cv * 5.0 } else { 2.0 };
        let d1 = (p.c[4] + dv(p.cv_on[6], p.cv[6]) / 10.0).clamp(0.0, 1.3);
        let d2 = (p.c[5] + dv(p.cv_on[7], p.cv[7]) / 10.0).clamp(0.0, 1.3);
        let r = (p.c[9] + p.c[15] * p.cv[8]).clamp(0.0, 1.0);
        // Unpatched filter 2 input: single (0), parallel (0.5), series (1). Patched: ROUTING only crossfades the outputs.
        let (par, ser) = if r <= 0.5 { (2.0 * r, 0.0) } else { (2.0 * (1.0 - r), 2.0 * r - 1.0) };
        for i in 0..n {
            let x1 = io.ins[0][i];
            let y1 = self.f1.tick(blades_drive(x1, d1, p.c[8]), g1, res1, mode1);
            let x2 = if p.patched[1] { io.ins[1][i] } else { x1 * par + y1 * ser };
            let y2 = self.f2.tick(blades_drive(x2, d2, p.c[8]), g2, res2, mode2);
            io.outs[0][i] = y1;
            io.outs[1][i] = y2;
            io.outs[2][i] = (1.0 - r) * y1 + r * y2;
        }
    }
}

// ---- Ears ------------------------------------------------------------------------------------

/// Follower attack / release (ms) per jumper position, and the gate threshold (bus units) per position:
/// none is published (the manual says only that three of each exist); these are assumed.
pub const EARS_FOLLOW_MS: [(f32, f32); 3] = [(1.0, 20.0), (5.0, 80.0), (10.0, 300.0)];
pub const EARS_GATE_LEVEL: [f32; 3] = [0.05, 0.1, 0.2];
/// The gate output is +8 V (manual), 1.6 on the bus; the amplifier clips at +-10 V (assumed).
pub const EARS_GATE_OUT: f32 = 8.0 / 5.0;
const EARS_CLIP: f32 = 2.0;

#[derive(Default)]
struct Ears {
    env: f32,
    gate: bool,
}

impl Engine for Ears {
    fn run(&mut self, io: &mut Io, n: usize, p: &P) {
        let amp = 10f32.powf(p.c[0] / 20.0);
        let (att, rel) = EARS_FOLLOW_MS[(p.c[1] as usize).min(2)];
        let (a_att, a_rel) = (1.0 - (-1.0 / (p.sr * att * 0.001)).exp(), 1.0 - (-1.0 / (p.sr * rel * 0.001)).exp());
        let thr = EARS_GATE_LEVEL[(p.c[2] as usize).min(2)];
        for i in 0..n {
            let y = (io.ins[0][i] * amp).clamp(-EARS_CLIP, EARS_CLIP);
            let r = y.abs();
            self.env += (r - self.env) * if r > self.env { a_att } else { a_rel };
            if self.env > thr {
                self.gate = true;
            } else if self.env < thr * 0.5 {
                self.gate = false;
            }
            io.outs[0][i] = y;
            io.outs[1][i] = self.env;
            io.outs[2][i] = if self.gate { EARS_GATE_OUT } else { 0.0 };
        }
    }
}

fn engine(k: usize) -> Box<dyn Engine> {
    match k {
        0 => Box::new(Veils::default()),
        1 => Box::new(Blinds),
        2 => Box::new(Shades),
        3 => Box::new(Kinks::new()),
        4 => Box::new(Links),
        5 => Box::new(Ripples { s: [0.0; 4] }),
        6 => Box::new(Shelves { low: 0.0, high: 0.0, p1: Svf { s1: 0.0, s2: 0.0 }, p2: Svf { s1: 0.0, s2: 0.0 } }),
        7 => Box::new(Blades { f1: BladesFilter::new(), f2: BladesFilter::new() }),
        _ => Box::new(Ears::default()),
    }
}

// ------------------------------------------------------------------------------------------------
// The app
// ------------------------------------------------------------------------------------------------

pub struct Analog<const K: usize> {
    controls: Arc<Controls>,
    modbus: Arc<ModBus>,
    audio_bus: Arc<AudioBus>,
    outs: Arc<CvOuts>,
    sources: Arc<Vec<AtomicUsize>>,
    cvs: Arc<Vec<CvJack>>,
    jacks: ModuleJacks,
    bus_outs: Arc<Vec<Arc<Mutex<Vec<f32>>>>>,
    mix_level: Arc<AtomicF32>,
    ext_mix_level: Arc<AtomicF32>,
    peaks: Arc<Vec<AtomicF32>>,
}

impl<const K: usize> Analog<K> {
    fn new(modbus: Arc<ModBus>, audio_bus: Arc<AudioBus>, mixer_bus: &MixerBus) -> Analog<K> {
        let name = NAMES[K];
        let (mix_level, ext_mix_level) = mixer_bus.register(name, &modbus);
        let mut bus_outs = vec![audio_bus.register(name)];
        for o in OUTS[K] {
            bus_outs.push(audio_bus.register(format!("{name}: {o}")));
        }
        Analog {
            controls: Arc::new(Controls::new(specs(K), name, &modbus)),
            outs: Arc::new(CvOuts::new(OUTS[K]).publishing(name, &modbus)),
            sources: Arc::new(INPUTS[K].iter().map(|_| AtomicUsize::new(NO_SOURCE)).collect()),
            cvs: Arc::new(CVS[K].iter().map(|j| CvJack::register(&modbus, &format!("{name}: {j}"))).collect()),
            jacks: ModuleJacks::register(&modbus, name, JACKS[K]),
            bus_outs: Arc::new(bus_outs),
            mix_level,
            ext_mix_level,
            peaks: Arc::new(OUTS[K].iter().map(|_| AtomicF32::new(0.0)).collect()),
            modbus,
            audio_bus,
        }
    }
}

impl<const K: usize> Module for Analog<K> {
    const NAME: &'static str = NAMES[K];
    /// Veils has a slide (`veils_slide.rs`); the other eight modules keep the play view.
    fn slide(&self) -> Option<&'static crate::ui_kit::slide_kit::SlideSpec> {
        (K == 0).then_some(&super::veils_slide::SPEC)
    }
    /// The filters and the equalizer (Ripples, Shelves, Blades) take their signal from the first jack; a cable or the
    /// default test tone goes there. The other modules are control utilities and take no audio from a cable.
    fn set_audio_input(&mut self, port: usize, source: Option<usize>) -> bool {
        if !matches!(K, 5..=7) || port != 0 { return false; }
        self.sources[0].store(source.unwrap_or(NO_SOURCE), Ordering::Relaxed);
        true
    }
    fn audio_input_source(&self, port: usize) -> Option<Option<usize>> {
        (matches!(K, 5..=7) && port == 0).then(|| crate::audio_bus::source_opt(self.sources[0].load(Ordering::Relaxed)))
    }
    // Mutable's panel: black or white with the module's red accent.
    const PALETTE: [Rgb565; 4] = [Rgb565::new(2, 3, 3), Rgb565::new(29, 58, 28), Rgb565::new(28, 14, 6), Rgb565::new(14, 28, 14)];

    fn controls(&self) -> &Controls {
        &self.controls
    }

    fn kit_config(&self) -> KitConfig {
        let n = self.controls.len();
        let at = |i: usize| i.min(n - 1);
        let mut hero: Vec<[usize; 2]> = (0..n.saturating_sub(1)).step_by(2).map(|i| [i, at(i + 1)]).collect();
        if hero.is_empty() {
            hero.push([0, 0]);
        }
        KitConfig {
            app_id: IDS[K],
            layers: vec![Layer::Controls, Layer::Moments],
            hero,
            browse: Some(0),
            routes: Routes { stick_x: Some(0), stick_y: Some(at(1)), hand_l: Some(0), hand_r: Some(at(1)) },
            throws: Vec::new(),
            midi_to_pads: false,
            own_expression: false,
        }
    }

    fn plays_notes(&self) -> bool {
        false
    }

    fn extra_rows(&self) -> Vec<(String, String)> {
        INPUTS[K]
            .iter()
            .enumerate()
            .map(|(i, (n, normal))| {
                let s = self.sources[i].load(Ordering::Relaxed);
                let shown = if s != NO_SOURCE {
                    self.audio_bus.source_name(s)
                } else if K == 2 && self.controls.choice(3) == 1 {
                    "normalled +10 V".to_string()
                } else {
                    normal.to_string()
                };
                (n.to_string(), shown)
            })
            .collect()
    }

    fn edit_extra(&mut self, i: usize, delta: i32) {
        if delta == 0 || i >= self.sources.len() {
            return;
        }
        let cur = self.sources[i].load(Ordering::Relaxed);
        self.sources[i].store(self.audio_bus.cycle(cur, delta.signum()), Ordering::Relaxed);
    }

    fn reset_extra(&mut self, i: usize) {
        if i < self.sources.len() {
            self.sources[i].store(NO_SOURCE, Ordering::Relaxed);
        }
    }

    fn processor(&mut self, notes: Arc<NoteQueue>) -> Box<dyn AudioProcessor> {
        Box::new(AnalogProcessor {
            eng: engine(K),
            monitor: MONITOR[K],
            controls: Arc::clone(&self.controls),
            audio_bus: Arc::clone(&self.audio_bus),
            modbus: Arc::clone(&self.modbus),
            outs: Arc::clone(&self.outs),
            sources: Arc::clone(&self.sources),
            cvs: Arc::clone(&self.cvs),
            jacks: self.jacks.clone(),
            notes,
            bus_outs: Arc::clone(&self.bus_outs),
            mix_level: Arc::clone(&self.mix_level),
            ext_mix_level: Arc::clone(&self.ext_mix_level),
            peaks: Arc::clone(&self.peaks),
            io: Io::new(),
            full: std::array::from_fn(|_| Vec::with_capacity(2 * CAP)),
            p: P::new(&[]),
            n_out: OUTS[K].len(),
            dc_x: 0.0,
            dc_y: 0.0,
            dc_primed: false,
        })
    }

    fn moving(&self) -> String {
        self.outs.moving(&self.modbus)
    }

    fn line(&self, _keys: &Keys) -> String {
        let m = self.controls.choice(MONITOR[K]);
        format!("hearing {}", OUTS[K].get(m).copied().unwrap_or(""))
    }

    fn meters(&self) -> Vec<(String, f32)> {
        OUTS[K].iter().zip(self.peaks.iter()).map(|(n, p)| (n.to_string(), p.get().clamp(0.0, 1.0))).collect()
    }

    fn needs_background_audio(&self) -> bool {
        self.outs.any() || self.sources.iter().any(|s| s.load(Ordering::Relaxed) != NO_SOURCE)
    }

    fn kicker(&self) -> &'static str {
        KICKERS[K]
    }

    // The pictures and lights of the modular flavours (src/flavour/modular_b.rs): built from the real controls and peaks.
    fn graph_kind(&self) -> u8 {
        flavour_b::graph_kind(K)
    }

    fn model(&self, _view: &super::mi_kit::View) -> Option<super::mi_kit::Model> {
        flavour_b::model(K, &self.controls)
    }

    fn selector(&self) -> (Vec<u32>, i32) {
        flavour_b::selector(K, &self.controls, &self.peaks)
    }

    fn hint(&self) -> &'static str {
        "\u{25C0}\u{25B6} DIAL \u{B7} R1 MENU: PICK THE INPUT SOURCES"
    }
}

struct AnalogProcessor {
    eng: Box<dyn Engine>,
    monitor: usize,
    controls: Arc<Controls>,
    audio_bus: Arc<AudioBus>,
    modbus: Arc<ModBus>,
    outs: Arc<CvOuts>,
    sources: Arc<Vec<AtomicUsize>>,
    cvs: Arc<Vec<CvJack>>,
    jacks: ModuleJacks,
    notes: Arc<NoteQueue>,
    bus_outs: Arc<Vec<Arc<Mutex<Vec<f32>>>>>,
    mix_level: Arc<AtomicF32>,
    ext_mix_level: Arc<AtomicF32>,
    peaks: Arc<Vec<AtomicF32>>,
    io: Io,
    full: [Vec<f32>; MAXO],
    p: P,
    n_out: usize,
    /// The speaker feed's DC blocker (about 4 Hz): a Blinds or Shades channel with nothing patched is a DC level
    /// by design (the +5 V normal), which must not reach the speaker. The jacks and the audio sources keep the DC.
    dc_x: f32,
    dc_y: f32,
    dc_primed: bool,
}

impl AudioProcessor for AnalogProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        buffer.iter_mut().for_each(|s| *s = 0.0);
        while self.notes.pop().is_some() {}
        let frames = buffer.len() / channels.max(1);
        let c = &self.controls;
        for i in 0..c.len().min(MAXC) {
            self.p.c[i] = if c.specs[i].is_switch() { c.choice(i) as f32 } else { c.get(i) };
        }
        for (j, cv) in self.cvs.iter().enumerate().take(MAXCV) {
            let v = cv.read();
            self.p.cv[j] = v.unwrap_or(0.0);
            self.p.cv_on[j] = v.is_some();
        }
        for (i, s) in self.sources.iter().enumerate().take(MAXI) {
            self.p.patched[i] = s.load(Ordering::Relaxed) != NO_SOURCE;
        }
        self.p.semis = self.jacks.semitones();
        self.p.trig = self.jacks.poll_trig();
        self.p.sr = sample_rate;
        for f in self.full.iter_mut() {
            f.clear();
        }
        let mut start = 0;
        while start < frames {
            let n = (frames - start).min(CAP);
            for i in 0..MAXI {
                let idx = if i < self.sources.len() { self.sources[i].load(Ordering::Relaxed) } else { NO_SOURCE };
                fill(&self.audio_bus, idx, start, n, &mut self.io.ins[i]);
            }
            self.io.size(n);
            self.eng.run(&mut self.io, n, &self.p);
            for o in 0..self.n_out {
                self.full[o].extend_from_slice(&self.io.outs[o]);
            }
            self.p.trig = false;
            start += n;
        }
        for o in 0..self.n_out {
            let last = self.full[o].last().copied().unwrap_or(0.0);
            self.outs.send(&self.modbus, o, last);
            let peak = self.full[o].iter().fold(0.0f32, |m, v| m.max(v.abs()));
            self.peaks[o].set(peak);
        }
        let pick = (self.p.c[self.monitor.min(MAXC - 1)] as usize).min(self.n_out - 1);
        if let Ok(mut b) = self.bus_outs[0].try_lock() {
            b.clear();
            b.extend_from_slice(&self.full[pick]);
        }
        for o in 0..self.n_out {
            if let Ok(mut b) = self.bus_outs[1 + o].try_lock() {
                b.clear();
                b.extend_from_slice(&self.full[o]);
            }
        }
        // The CV scales the channel level (x (1 + CV)), as a VCA does: a channel pulled to zero stays shut.
        let mix = (self.mix_level.get() * (1.0 + self.ext_mix_level.get())).clamp(0.0, 2.0) * 0.5;
        for (frame, s) in buffer.chunks_mut(channels).zip(self.full[pick].iter()) {
            if !self.dc_primed {
                self.dc_x = *s;
                self.dc_primed = true;
            }
            self.dc_y = s - self.dc_x + 0.9995 * self.dc_y;
            self.dc_x = *s;
            for o in frame.iter_mut() {
                *o = self.dc_y * mix;
            }
        }
        self.jacks.apply_level(buffer, channels);
    }
}

/// Copies frames `start..start + n` of an audio source (finite samples only) into `into`.
fn fill(bus: &AudioBus, idx: usize, start: usize, n: usize, into: &mut Vec<f32>) {
    into.clear();
    into.resize(n, 0.0);
    if idx == NO_SOURCE {
        return;
    }
    if let Some(b) = bus.get(idx) {
        if let Ok(b) = b.try_lock() {
            for (d, s) in into.iter_mut().zip(b.iter().skip(start)) {
                *d = if s.is_finite() { *s } else { 0.0 };
            }
        }
    }
}

#[allow(dead_code)] // tests name them
pub type VeilsApp = MiApp<Analog<0>>;

pub fn create(ctx: &crate::app::AppContext, id: &str) -> Box<dyn crate::app::App> {
    let audio_bus: Arc<AudioBus> = ctx.get();
    let mixer: Arc<MixerBus> = ctx.get();
    let base = id.split('~').next().unwrap_or(id);
    macro_rules! make {
        ($k:literal) => {
            Box::new(MiApp::new(Analog::<$k>::new(ctx.get(), audio_bus, &mixer), ctx.named("sensitivity"), ctx.named("nav_speed")))
        };
    }
    match IDS.iter().position(|k| *k == base).unwrap_or(0) {
        0 => make!(0),
        1 => make!(1),
        2 => make!(2),
        3 => make!(3),
        4 => make!(4),
        5 => make!(5),
        6 => make!(6),
        7 => make!(7),
        _ => make!(8),
    }
}

/// What the modular-B flavours draw for these modules. Pure reads of the controls and peaks the module already keeps.
mod flavour_b {
    use super::super::mi_kit::{Controls, Model};
    use crate::flavour::modular_b_geom as g;
    use crate::util::AtomicF32;

    const SR: f32 = 48_000.0;

    pub fn graph_kind(k: usize) -> u8 {
        match k {
            3 => g::K_SHAPES,
            8 => g::K_EAR,
            _ => 0,
        }
    }

    /// Output peaks (and, for Blinds and Ears, more) packed into the selector colours; the lit one is the monitored output.
    pub fn selector(k: usize, c: &Controls, peaks: &[AtomicF32]) -> (Vec<u32>, i32) {
        let pk = |i: usize| peaks.get(i).map_or(0.0, |p| p.get().clamp(0.0, 1.0));
        let n = |i: usize| ((c.get(i) + 1.0) * 0.5).clamp(0.0, 1.0);
        match k {
            1 => ((0..4).map(|i| g::pack(pk(i), n(i), n(4 + i))).collect(), c.choice(8) as i32),
            3 => ((0..7).map(|i| g::pack(pk(i), 0.0, 0.0)).collect(), c.choice(0) as i32),
            4 => ((0..6).map(|i| g::pack(pk(i), 0.0, 0.0)).collect(), c.choice(0) as i32),
            5 => ((0..4).map(|i| g::pack(pk(i), 0.0, 0.0)).collect(), c.choice(4) as i32),
            8 => (vec![g::pack(pk(0), pk(1), if pk(2) > 0.5 { 1.0 } else { 0.0 })], c.choice(3) as i32),
            _ => (Vec::new(), -1),
        }
    }

    pub fn model(k: usize, c: &Controls) -> Option<Model> {
        match k {
            5 => {
                let (curve, peak) = g::ripple_model(c.get(0), c.get(1), c.get(3), c.choice(4), SR);
                Some(Model { kind: g::K_RIPPLE, curve, hi: peak, left: "RESPONSE".into(), right: "OUTPUT".into(), extras: vec![vec![c.get(1)]], trace: None })
            }
            6 => {
                let p = g::EqParams { low_f: c.get(0), low_db: c.get(1), p1_f: c.get(2), p1_db: c.get(3), p1_q: c.get(4), p2_f: c.get(5), p2_db: c.get(6), p2_q: c.get(7), hi_f: c.get(8), hi_db: c.get(9) };
                let (curve, markers) = g::eq_model(&p, SR);
                Some(Model { kind: g::K_EQ, curve, hi: [-1.0, -1.0], left: "RESPONSE".into(), right: "OUTPUT".into(), extras: vec![markers], trace: None })
            }
            7 => {
                let p = g::BladesParams { f1: c.get(0), f2: c.get(1), res1: c.get(2), res2: c.get(3), mode1: c.get(6), mode2: c.get(7), routing: c.get(9), coupled: c.choice(10) == 1 };
                let (c1, c2, main, cut) = g::blades_model(&p, SR);
                Some(Model { kind: g::K_DUAL, curve: c1, hi: cut, left: "RESPONSE".into(), right: "OUTPUT".into(), extras: vec![c2, main], trace: None })
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn run(e: &mut dyn Engine, ins: &[Vec<f32>], p: &P, n: usize) -> Vec<Vec<f32>> {
        let mut io = Io::new();
        for (i, v) in ins.iter().enumerate() {
            io.ins[i] = v.clone();
        }
        for i in ins.len()..MAXI {
            io.ins[i] = vec![0.0; n];
        }
        io.size(n);
        e.run(&mut io, n, p);
        io.outs.to_vec()
    }

    fn sine(f: f32, a: f32, n: usize) -> Vec<f32> {
        (0..n).map(|i| a * (std::f32::consts::TAU * f * i as f32 / SR).sin()).collect()
    }

    fn rms(v: &[f32]) -> f32 {
        (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt()
    }

    /// Gain in dB of output `o` for a sine of `f` Hz at amplitude 0.05 (small signal), measured on the second half.
    fn response_db(mut e: Box<dyn Engine>, p: &P, f: f32, o: usize) -> f32 {
        let n = 24_000;
        let x = sine(f, 0.05, n);
        let out = run(e.as_mut(), &[x.clone()], p, n);
        20.0 * (rms(&out[o][n / 2..]) / rms(&x[n / 2..])).log10()
    }

    fn pp(k: usize, set: &[(usize, f32)]) -> P {
        let mut c: Vec<f32> = specs(k).iter().map(|s| s.default).collect();
        for (i, v) in set {
            c[*i] = *v;
        }
        let mut p = P::new(&c);
        p.patched[0] = true;
        p
    }

    fn knob_for_hz(f: f32) -> f32 {
        (f / F_LO).log2() / OCT_SPAN
    }

    // ---- Veils ----
    #[test]
    fn veils_linear_response_is_the_control_and_exponential_is_60_db_down_at_half() {
        assert!((veils_gain(0.5, 0.0, 1.0) - 0.5).abs() < 1e-6);
        let e = 20.0 * veils_gain(0.5, 0.0, 0.0).log10();
        assert!((e + 60.0).abs() < 0.01, "{e} dB at control 0.5, exponential (15 dB/V over 8 V)");
        assert!((veils_gain(1.0, 0.0, 0.0) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn veils_cv_adds_to_the_knob_and_8_volts_opens_the_channel() {
        assert!((veils_gain(0.0, 8.0 / 5.0, 1.0) - 1.0).abs() < 1e-6);
        assert!((veils_gain(0.0, 4.0 / 5.0, 1.0) - 0.5).abs() < 1e-6, "4 V is half way");
        assert_eq!(veils_gain(0.0, -1.0, 1.0), 0.0, "negative CV cannot go below mute");
    }

    #[test]
    fn veils_outputs_sum_down_the_chain() {
        let mut p = pp(0, &[(0, 1.0), (1, 0.5), (2, 0.25), (3, 1.0), (4, 1.0), (5, 1.0), (6, 1.0), (7, 1.0)]);
        p.patched[..4].copy_from_slice(&[true; 4]);
        let ins: Vec<Vec<f32>> = (1..=4).map(|c| vec![c as f32 * 0.1; 8]).collect();
        let o = run(&mut Veils::default(), &ins, &p, 8);
        let y = [0.1, 0.1, 0.075, 0.4];
        let mut acc = 0.0;
        for c in 0..4 {
            acc += y[c];
            assert!((o[c][7] - acc).abs() < 1e-5, "output {c}: {} vs {acc}", o[c][7]);
        }
    }

    // ---- Blinds ----
    #[test]
    fn blinds_noon_mutes_clockwise_amplifies_counter_clockwise_inverts_and_unpatched_is_plus_five_volts() {
        let n = 8;
        for (knob, want) in [(0.0, 0.0), (1.0, 1.0), (-1.0, -1.0), (0.5, 0.5)] {
            let mut p = pp(1, &[(0, knob)]);
            p.patched[0] = false;
            let o = run(&mut Blinds, &[vec![0.0; n]], &p, n);
            assert!((o[0][3] - want).abs() < 1e-6, "knob {knob}: +5 V * gain = {} (bus units, 1.0 = 5 V)", o[0][3]);
        }
    }

    #[test]
    fn blinds_gain_range_is_plus_minus_two_and_5v_of_cv_is_one() {
        assert_eq!(blinds_gain(1.0, 1.0, 1.0), 2.0);
        assert_eq!(blinds_gain(-1.0, 1.0, -3.0), -2.0);
        assert!((blinds_gain(0.0, 1.0, 1.0) - 1.0).abs() < 1e-6, "+5 V CV = gain of 1");
    }

    #[test]
    fn blinds_two_audio_signals_ring_modulate() {
        let n = 4800;
        let a = sine(440.0, 0.5, n);
        let b = sine(1000.0, 0.5, n);
        let mut p = pp(1, &[(0, 0.0), (4, 1.0)]);
        p.patched[0] = true;
        let o = run(&mut Blinds, &[a.clone(), vec![0.0; n], vec![0.0; n], vec![0.0; n], b.clone()], &p, n);
        for i in (0..n).step_by(97) {
            assert!((o[0][i] - a[i] * b[i]).abs() < 1e-5);
        }
    }

    // ---- Shades ----
    #[test]
    fn shades_attenuverts_each_channel_and_the_outputs_chain() {
        let mut p = pp(2, &[(0, 0.5), (1, -1.0), (2, 1.0)]);
        p.patched[..3].copy_from_slice(&[true; 3]);
        let ins: Vec<Vec<f32>> = vec![vec![0.8; 4], vec![0.5; 4], vec![0.2; 4]];
        let o = run(&mut Shades, &ins, &p, 4);
        assert!((o[0][3] - 0.4).abs() < 1e-6);
        assert!((o[1][3] - (0.4 - 0.5)).abs() < 1e-6);
        assert!((o[2][3] - (0.4 - 0.5 + 0.2)).abs() < 1e-6);
    }

    #[test]
    fn shades_unpatched_inputs_give_the_normalled_voltage() {
        let mut p = pp(2, &[(0, 1.0)]);
        p.patched = [false; MAXI];
        let o = run(&mut Shades, &[], &p, 4);
        assert!((o[0][0] - 1.0).abs() < 1e-6, "+5 V");
        p.c[3] = 1.0;
        let o = run(&mut Shades, &[], &p, 4);
        assert!((o[0][0] - 2.0).abs() < 1e-6, "+10 V on the jumper");
    }

    // ---- Kinks ----
    #[test]
    fn kinks_rectifiers_and_logic_follow_the_manual() {
        let x: Vec<f32> = (-8..8).map(|i| i as f32 * 0.1).collect();
        let a: Vec<f32> = x.clone();
        let b: Vec<f32> = x.iter().map(|v| -v * 0.5).collect();
        let mut p = pp(3, &[]);
        p.patched[..3].copy_from_slice(&[true; 3]);
        let o = run(&mut Kinks::new(), &[x.clone(), a.clone(), b.clone()], &p, x.len());
        for i in 0..x.len() {
            assert_eq!(o[0][i], -x[i]);
            assert_eq!(o[1][i], x[i].max(0.0), "half-wave clips the negative half to 0 V");
            assert_eq!(o[2][i], x[i].abs(), "full-wave inverts the negative half");
            assert_eq!(o[3][i], a[i].max(b[i]), "MAX is the analog OR");
            assert_eq!(o[4][i], a[i].min(b[i]), "MIN is the analog AND");
        }
    }

    #[test]
    fn kinks_with_one_logic_input_max_is_the_positive_half_and_min_the_negative() {
        let x: Vec<f32> = (-8..8).map(|i| i as f32 * 0.1).collect();
        let mut p = pp(3, &[]);
        p.patched = [false; MAXI];
        p.patched[1] = true;
        let o = run(&mut Kinks::new(), &[vec![0.0; 16], x.clone()], &p, 16);
        for i in 0..16 {
            assert_eq!(o[3][i], x[i].max(0.0));
            assert_eq!(o[4][i], x[i].min(0.0));
        }
    }

    #[test]
    fn kinks_noise_has_a_standard_deviation_of_1_8_volts() {
        let n = 200_000;
        let mut p = pp(3, &[]);
        p.patched = [false; MAXI];
        let o = run(&mut Kinks::new(), &[], &p, n);
        let mean = o[5].iter().sum::<f32>() / n as f32;
        let sd = rms(&o[5]);
        assert!(mean.abs() < 0.01, "mean {mean}");
        assert!((sd * 5.0 - 1.8).abs() < 0.18, "sigma {} V (manual: 1.8 V +-10 %)", sd * 5.0);
        // "More than half the time between -2 V and +2 V" (manual).
        let inside = o[5].iter().filter(|v| (**v * 5.0).abs() < 2.0).count() as f32 / n as f32;
        assert!(inside > 0.5, "{inside}");
    }

    #[test]
    fn kinks_sample_and_hold_samples_on_the_trigger_edge_and_holds_with_negligible_droop() {
        let n = 4800;
        let sig: Vec<f32> = (0..n).map(|i| (i as f32 / n as f32) - 0.5).collect();
        let mut trig = vec![0.0; n];
        for t in trig.iter_mut().take(2200).skip(2000) {
            *t = 1.0;
        }
        let mut p = pp(3, &[]);
        p.patched = [false; MAXI];
        p.patched[3] = true;
        p.patched[4] = true;
        let o = run(&mut Kinks::new(), &[vec![0.0; n], vec![0.0; n], vec![0.0; n], sig.clone(), trig], &p, n);
        assert_eq!(o[6][1999], 0.0, "nothing held before the trigger");
        assert!((o[6][2000] - sig[2000]).abs() < 1e-6, "sampled on the rising edge");
        assert!((o[6][4799] - sig[2000]).abs() < 1e-4, "held (droop under 0.8 mV/s over 58 ms is nil)");
    }

    #[test]
    fn kinks_sample_and_hold_input_is_normalled_to_the_noise() {
        let mut p = pp(3, &[]);
        p.patched = [false; MAXI];
        p.patched[4] = true;
        p.trig = false;
        let mut trig = vec![0.0; 100];
        trig[10] = 1.0;
        let o = run(&mut Kinks::new(), &[vec![0.0; 100], vec![0.0; 100], vec![0.0; 100], vec![0.0; 100], trig], &p, 100);
        assert_eq!(o[6][10], o[5][10], "the held value is the noise at the trigger");
        assert!((o[6][50] - o[5][10]).abs() < 1e-6);
    }

    // ---- Links ----
    #[test]
    fn links_multiple_summer_and_mixer() {
        let p = pp(4, &[]);
        let ins: Vec<Vec<f32>> = vec![vec![0.3; 4], vec![0.25; 4], vec![0.5; 4], vec![0.6; 4], vec![-0.3; 4], vec![0.9; 4]];
        let o = run(&mut Links, &ins, &p, 4);
        for k in 0..3 {
            assert_eq!(o[k][2], 0.3, "buffered multiple");
        }
        assert!((o[3][2] - 0.75).abs() < 1e-6 && (o[4][2] - 0.75).abs() < 1e-6, "the sum goes to both outputs");
        assert!((o[5][2] - 0.4).abs() < 1e-6, "the mixer takes a third of each input");
    }

    // ---- Ripples ----
    #[test]
    fn ripples_lp2_is_6_db_down_at_the_cutoff_and_the_slopes_are_12_18_24_db_per_octave() {
        // Low cutoff: the bilinear warp near Nyquist would steepen a slope measured at kHz.
        let fc = 200.0;
        let p = pp(5, &[(0, knob_for_hz(fc)), (1, 0.0), (3, 0.5)]);
        let e = || -> Box<dyn Engine> { engine(5) };
        let at_fc = response_db(e(), &p, fc, 0);
        assert!((at_fc + 6.02).abs() < 0.3, "two one-pole sections: -6 dB at the cutoff, got {at_fc}");
        for (o, slope) in [(0, 12.0), (2, 18.0), (3, 24.0)] {
            let a = response_db(e(), &p, 4.0 * fc, o);
            let b = response_db(e(), &p, 8.0 * fc, o);
            assert!(((a - b) - slope).abs() < 1.5, "output {o}: {} dB/oct (want {slope})", a - b);
        }
    }

    #[test]
    fn ripples_v_oct_doubles_the_cutoff_per_volt() {
        let mut p = pp(5, &[(0, knob_for_hz(100.0)), (1, 0.0)]);
        let before = response_db(engine(5), &p, 400.0, 3);
        p.semis = 12.0; // +1 V
        let after = response_db(engine(5), &p, 800.0, 3);
        assert!((before - after).abs() < 0.3, "{before} vs {after}: one octave up moves the whole response one octave up");
    }

    #[test]
    fn ripples_resonance_peaks_and_self_oscillates_at_the_cutoff() {
        let fc = 800.0;
        let mut p = pp(5, &[(0, knob_for_hz(fc)), (1, 0.8)]);
        let peak = response_db(engine(5), &p, fc * 0.85, 3);
        let flat = response_db(engine(5), &pp(5, &[(0, knob_for_hz(fc)), (1, 0.0)]), fc * 0.85, 3);
        assert!(peak > flat + 6.0, "resonance lifts the response near the cutoff ({peak} vs {flat})");
        // Self-oscillation: kick it and look at the period.
        p.c[1] = 1.0;
        let n = 48_000;
        let mut x = vec![0.0; n];
        x[0] = 1.0;
        let out = run(engine(5).as_mut(), &[x], &p, n);
        let y = &out[3][n / 2..];
        assert!(rms(y) > 0.02, "it keeps ringing: {}", rms(y));
        let crossings = y.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count() as f32;
        let f = crossings / (y.len() as f32 / SR);
        assert!((f / fc - 1.0).abs() < 0.03, "oscillates at {f} Hz for a {fc} Hz cutoff");
    }

    // ---- Shelves ----
    fn shelves_p(set: &[(usize, f32)]) -> P {
        pp(6, set)
    }

    #[test]
    fn shelves_low_and_high_shelves_reach_their_set_gain_at_the_extremes() {
        let p = shelves_p(&[(0, 0.3), (1, 12.0), (8, 0.6), (9, -9.0)]);
        let low = response_db(engine(6), &p, 20.0, 0);
        let high = response_db(engine(6), &p, 18_000.0, 0);
        assert!((low - 12.0).abs() < 0.6, "low shelf +12 dB: {low}");
        assert!((high + 9.0).abs() < 0.6, "high shelf -9 dB: {high}");
        let mid = response_db(engine(6), &p, 700.0, 0);
        assert!(mid.abs() < 4.0, "between the corners the response is nearly flat: {mid}");
    }

    #[test]
    fn shelves_parametric_section_has_its_gain_at_its_centre_and_none_far_away() {
        let f = 1000.0;
        let knob = (f / 20.0f32).ln() / 1000f32.ln();
        let p = shelves_p(&[(0, 0.0), (1, 0.0), (2, knob), (3, 10.0), (4, 4.0), (8, 1.0), (9, 0.0)]);
        let centre = response_db(engine(6), &p, f, 0);
        assert!((centre - 10.0).abs() < 0.3, "{centre}");
        assert!(response_db(engine(6), &p, 40.0, 0).abs() < 1.0);
        // Higher Q is narrower.
        let narrow = shelves_p(&[(0, 0.0), (1, 0.0), (2, knob), (3, 10.0), (4, 10.0), (8, 1.0), (9, 0.0)]);
        assert!(response_db(engine(6), &narrow, f * 1.3, 0) < response_db(engine(6), &p, f * 1.3, 0));
    }

    #[test]
    fn shelves_gain_cv_is_3_db_per_volt_on_the_shelves_and_v_oct_moves_every_section() {
        let mut p = shelves_p(&[(0, 0.5), (1, 0.0), (8, 1.0), (9, 0.0)]);
        p.cv[0] = 2.0 / 5.0; // +2 V
        p.cv_on[0] = true;
        let g = response_db(engine(6), &p, 20.0, 0);
        assert!((g - 6.0).abs() < 0.3, "+2 V * 3 dB/V = +6 dB on the low shelf, got {g}");
        p.cv[0] = 10.0 / 5.0;
        let capped = response_db(engine(6), &p, 20.0, 0);
        assert!((capped - 15.0).abs() < 0.3, "the cut/boost cannot exceed +15 dB: {capped}");
        p.cv[0] = -10.0 / 5.0;
        p.c[0] = 1.0; // a corner far above the test tone, so the whole gain shows
        let cut = response_db(engine(6), &p, 20.0, 0);
        assert!((cut + 30.0).abs() < 0.5, "negative CV pulls below -15 dB (down to -40): {cut}");
        // V/Oct: the parametric section's centre moves up one octave per volt.
        let f = 1000.0;
        let knob = (f / 20.0f32).ln() / 1000f32.ln();
        let mut q = shelves_p(&[(0, 0.0), (1, 0.0), (2, knob), (3, 10.0), (4, 4.0), (8, 1.0), (9, 0.0)]);
        q.semis = 12.0;
        let moved = response_db(engine(6), &q, 2.0 * f, 0);
        assert!((moved - 10.0).abs() < 0.4, "one volt up moves the centre to 2 kHz: {moved}");
    }

    // ---- Blades ----
    #[test]
    fn blades_drive_is_unity_at_11_oclock_and_the_response_morphs_clip_to_fold() {
        let small = 0.01;
        assert!((blades_drive(small, 0.37 + 0.2, 0.0) / small - 1.0).abs() < 0.01);
        assert!((blades_drive(small, 0.37 + 0.2, 1.0) / small - 1.0).abs() < 0.01);
        // A large signal: the clipper saturates, the folder folds back.
        let big = 3.0;
        assert!(blades_drive(big, 0.57, 0.0) > 0.99);
        assert!(blades_drive(big, 0.57, 1.0) < blades_drive(1.3, 0.57, 1.0), "past the fold the level falls");
    }

    fn blades_p(set: &[(usize, f32)]) -> P {
        let mut p = pp(7, &[(4, 0.37)]);
        for (i, v) in set {
            p.c[*i] = *v;
        }
        p
    }

    #[test]
    fn blades_filter_is_a_two_pole_state_variable_with_lp_bp_hp_morph() {
        let fc = 1000.0;
        let lp = blades_p(&[(0, knob_for_hz(200.0)), (2, 0.0), (6, 0.0), (9, 0.0)]);
        let a = response_db(engine(7), &lp, 8.0 * 200.0, 0);
        let b = response_db(engine(7), &lp, 16.0 * 200.0, 0);
        assert!(((a - b) - 12.0).abs() < 1.5, "12 dB/oct: {}", a - b);
        let hp = blades_p(&[(0, knob_for_hz(fc)), (2, 0.0), (6, 1.0), (9, 0.0)]);
        assert!(response_db(engine(7), &hp, fc / 16.0, 0) < -30.0, "high-pass blocks the low end");
        assert!(response_db(engine(7), &hp, 16.0 * fc, 0) > -2.0, "and passes the high end");
        let bp = blades_p(&[(0, knob_for_hz(fc)), (2, 0.0), (6, 0.5), (9, 0.0)]);
        let centre = response_db(engine(7), &bp, fc, 0);
        assert!(centre > response_db(engine(7), &bp, fc / 8.0, 0) + 6.0 && centre > response_db(engine(7), &bp, fc * 8.0, 0) + 6.0);
    }

    #[test]
    fn blades_series_routing_is_steeper_than_single() {
        let fc = 200.0;
        // Coupled with FREQUENCY 2 centred: filter 2 sits at filter 1's cutoff.
        let single = blades_p(&[(0, knob_for_hz(fc)), (1, 0.5), (2, 0.0), (3, 0.0), (9, 0.0), (10, 1.0)]);
        let series = blades_p(&[(0, knob_for_hz(fc)), (1, 0.5), (2, 0.0), (3, 0.0), (9, 1.0), (10, 1.0)]);
        let s1 = response_db(engine(7), &single, 8.0 * fc, 2);
        let s2 = response_db(engine(7), &series, 8.0 * fc, 2);
        assert!(s1 < -30.0, "{s1}");
        assert!(s2 < s1 - 20.0, "series {s2} dB vs single {s1} dB at 3 octaves above");
    }

    #[test]
    fn blades_self_oscillates_at_a_constant_amplitude_on_the_cutoff() {
        let fc = 600.0;
        let p = blades_p(&[(0, knob_for_hz(fc)), (2, 1.0), (6, 0.5), (9, 0.0), (10, 0.0)]);
        let n = 96_000;
        let out = run(engine(7).as_mut(), &[vec![0.0; n]], &p, n);
        let y = &out[0];
        let (r1, r2) = (rms(&y[n / 2..3 * n / 4]), rms(&y[3 * n / 4..]));
        assert!(r1 > 0.1, "it starts on its own and rings loud: {r1}");
        assert!((r2 / r1 - 1.0).abs() < 0.15, "constant amplitude: {r1} then {r2}");
        let tail = &y[n / 2..];
        let f = tail.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count() as f32 / (tail.len() as f32 / SR);
        assert!((f / fc - 1.0).abs() < 0.03, "{f} Hz for a {fc} Hz cutoff");
    }

    #[test]
    fn blades_coupling_puts_filter_2_at_filter_1s_cutoff_when_centred() {
        let fc = 1000.0;
        let mut p = blades_p(&[(0, knob_for_hz(fc)), (1, 0.5), (2, 0.0), (3, 0.0), (9, 1.0), (10, 1.0), (6, 0.0), (7, 0.0)]);
        let coupled = response_db(engine(7), &p, fc, 1);
        p.c[10] = 0.0;
        let free = response_db(engine(7), &p, fc, 1);
        assert!(coupled > free + 3.0, "coupled filter 2 sits at {fc} Hz ({coupled} dB), the free one at its own knob ({free} dB)");
    }

    // ---- Ears ----
    #[test]
    fn ears_gain_is_0_to_40_db() {
        for g in [0.0f32, 20.0, 40.0] {
            let p = pp(8, &[(0, g)]);
            let n = 64;
            let o = run(&mut Ears::default(), &[vec![0.001; n]], &p, n);
            let want = 0.001 * 10f32.powf(g / 20.0);
            assert!((o[0][n - 1] / want - 1.0).abs() < 1e-3, "{g} dB: {} vs {want}", o[0][n - 1]);
        }
    }

    #[test]
    fn ears_envelope_follows_with_the_preset_attack_and_release() {
        for (pos, (att, rel)) in EARS_FOLLOW_MS.iter().enumerate() {
            let mut p = pp(8, &[(0, 0.0)]);
            p.c[1] = pos as f32;
            let n = (SR * 1.5) as usize;
            let mut x = vec![0.5; n / 2];
            x.extend(vec![0.0; n - n / 2]);
            let o = run(&mut Ears::default(), &[x], &p, n);
            let env = &o[1];
            let t63 = env.iter().position(|v| *v >= 0.5 * 0.632).unwrap() as f32 / SR * 1000.0;
            assert!((t63 / att - 1.0).abs() < 0.1, "attack {t63} ms vs {att}");
            let peak = env[n / 2 - 1];
            let fall = env[n / 2..].iter().position(|v| *v <= peak * 0.368).unwrap() as f32 / SR * 1000.0;
            assert!((fall / rel - 1.0).abs() < 0.1, "release {fall} ms vs {rel}");
        }
    }

    #[test]
    fn ears_gate_is_8_volts_above_the_threshold_with_hysteresis() {
        for (pos, thr) in EARS_GATE_LEVEL.iter().enumerate() {
            let mut p = pp(8, &[(0, 0.0)]);
            p.c[1] = 0.0;
            p.c[2] = pos as f32;
            let n = 4800;
            let below = vec![thr * 0.8; n];
            let above = vec![thr * 1.5; n];
            let mut e = Ears::default();
            assert_eq!(run(&mut e, &[below.clone()], &p, n)[2][n - 1], 0.0, "below the threshold");
            let g = run(&mut e, &[above], &p, n)[2][n - 1];
            assert!((g * 5.0 - 8.0).abs() < 1e-4, "+8 V, got {} V", g * 5.0);
            assert_eq!(run(&mut e, &[vec![thr * 0.8; n]], &p, n)[2][n - 1], EARS_GATE_OUT, "hysteresis holds it above half the threshold");
        }
    }

    /// The manifest says which knobs scale their CV; the Spec says what the DSP does. They must agree, or the
    /// Patch page would draw a fill the sound does not follow.
    #[test]
    fn the_cv_law_the_manifest_declares_is_the_one_the_knob_obeys() {
        let manifests = crate::manifest::discover(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/apps")));
        let mut seen = 0;
        for k in 0..9 {
            let m = manifests.iter().find(|m| m.name == NAMES[k]).unwrap_or_else(|| panic!("{} has no manifest", NAMES[k]));
            for sp in specs(k).iter().filter(|s| s.modulated) {
                let port = format!("{}: {}", NAMES[k], sp.name);
                assert_eq!(m.port_kinds.get(&port).is_some_and(|v| v == "scale"), sp.scale, "{port}");
                seen += sp.scale as usize;
            }
            // The channel level multiplies for the whole family.
            assert_eq!(m.port_kinds.get(&format!("Mixer: {} Level", NAMES[k])).map(String::as_str), Some("scale"), "{}", NAMES[k]);
        }
        assert_eq!(seen, 11, "Veils 4 + Blinds 4 + Shades 3 gains");
    }

    #[test]
    fn every_module_has_consistent_tables() {
        for k in 0..9 {
            assert!(MONITOR[k] < specs(k).len(), "{}", NAMES[k]);
            assert!(specs(k)[MONITOR[k]].is_switch());
            assert_eq!(specs(k)[MONITOR[k]].choices.len(), OUTS[k].len(), "{}: one monitor choice per output", NAMES[k]);
            assert!(OUTS[k].len() <= MAXO && INPUTS[k].len() <= MAXI && CVS[k].len() <= MAXCV && specs(k).len() <= MAXC);
        }
    }
}

/// The name of Veils' control `i`, its audio inputs after its controls (the slide's tests check their indices).
#[cfg(test)]
pub fn veils_control_name(i: usize) -> &'static str {
    if i < SP_VEILS.len() { SP_VEILS[i].name } else { INPUTS[0][i - SP_VEILS.len()].0 }
}

/// A fresh Veils for the slide's tests.
#[cfg(test)]
pub fn veils_slide_test_app() -> VeilsApp {
    let bus = Arc::new(AudioBus::new());
    let _ = bus.register("fixture one");
    let _ = bus.register("fixture two");
    MiApp::new(Analog::<0>::new(Arc::new(ModBus::new()), bus, &MixerBus::new()), Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(1.0)))
}
