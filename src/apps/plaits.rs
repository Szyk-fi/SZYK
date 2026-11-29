//! The real Mutable Instruments Plaits voice (see src/plaits_ffi.rs and
//! vendor/eurorack), not a simplified approximation. Verified against
//! vendor/eurorack/plaits/dsp/voice.cc's Voice::Render: Harmonics/Timbre/
//! Morph really are 0..1 -- but Note is clamped to -119..120 semitones
//! (~20 octaves). Harmonics/Timbre/Morph also mean something different
//! per engine -- ENGINE_PARAM_NAMES labels them per engine from Mutable's
//! own descriptions; treat engines 0-7 (the newer "engine2" bank) as
//! lower-confidence than 8-23 (widely documented).
//!
//! Firmware: the Plaits app runs the stock Plaits or Plaits Palette (Lyle Mills / Rubato Audio's
//! fork, MIT; vendor/alt/palette). The engine table is the active firmware's (`engine_table`):
//! names, count and the Harmonics/Timbre/Morph labels all follow it. Palette keeps the sixteen
//! original engines at indices 8-23, so switching keeps the engine; indices 0-7 differ (see
//! `PALETTE_ENGINE_NAMES`). A switch cross-fades (plaits_ffi.rs); `Stock` is the default and the
//! other apps that host Plaits voices (`ENGINE_NAMES`, `engine_param_names`) stay on it.
//!
//! Layout: settings grouped into collapsible dropdowns on the left, a
//! hidable/resizable piano-roll strip along the bottom, and a
//! context-sensitive visualizer panel on the right. That panel shows a
//! live mini spectrum of Plaits' own output by default, but switches to
//! a live view of whatever you're currently navigating: the ADSR shape
//! (with a moving dot tracking the actual envelope stage/level) while
//! anywhere inside the Envelope group, or a scrolling waveform of
//! whatever modulator you're looking at while inside the Modulators
//! group -- the same modulator kinds Off/Harmonics/Timbre/Morph/Decay
//! can be routed to. Modulators run and are visible in the panel even
//! while their target is "Off", so you can preview one before wiring it.
//!
//! Control surface, no F-buttons:
//!   - knob1: move the selection up/down the (flattened) list of group
//!     headers, and for expanded groups, their children -- modulator
//!     slots are their own sub-group (a "subfolder" per modulator), each
//!     expanding further into that modulator's Target/Rate/Depth.
//!   - knob1 press: toggle expand/collapse on a group or modulator-slot
//!     header; no-op on a leaf row.
//!   - knob2: edit the selected leaf row's value; no-op on a header.
//!   - knob2 press: reset the selected leaf row to a sensible default.
//!   - grid: 16 notes (mono: last-pressed wins; poly: each held key is
//!     its own voice).
//!   - F1-F4: not handled here -- they're global OS-level quick-nav now
//!     (Settings/Apps, always visible; see os.rs), consumed before this
//!     app ever sees them. The piano roll's "sits above the 4 app
//!     buttons" framing is literally true now that bar exists.
//!
//! Voice mode: Mono (single voice, optionally a chord) or Poly (up to 16
//! simultaneous voices, one per held grid key; chord mode is ignored in
//! Poly to avoid a 16x4-voice explosion).
//!
//! Chord mode (Mono only): a grid key triggers a full chord -- root plus
//! the selected chord type's intervals -- through extra voice instances,
//! separate from Plaits' own built-in "Chord" engine (index 14).
//!
//! Modulation: 9 assignable slots, each independently targeting
//! Off/Harmonics/Timbre/Morph/Decay, or another modulator's own Rate --
//! letting one modulator speed up or slow down another (or itself, for
//! a self-FM/chaos patch). Rate targets shift the target's rate by up
//! to +/-RATE_MOD_OCTAVES octaves at full depth, using that target's
//! *previous* audio block's output so the result doesn't depend on
//! which slot happens to run first within a block --
//!   - LFO 1-4: sine wave at an adjustable rate.
//!   - S&H: freshly randomized value, held at an adjustable rate.
//!   - Follower: tracks the gate (smoothed) -- not true audio amplitude,
//!     which isn't exposed by the FFI bridge.
//!   - Ramp: a sawtooth wave at an adjustable rate.
//!   - Drift: a slow, smooth random walk -- rate controls how fast it
//!     wanders.
//!   - Sequencer: an 8-step repeating pattern of random values, stepped
//!     through at an adjustable rate.
//! Each has its own live visualizer in the right-hand panel (see
//! `draw_mod_panel`) -- the ADSR gets one too (`draw_adsr_panel`).

use super::plaits_layout::LayoutWatcher;
use super::plaits_play::{self as play, ExprSettings, KeySrc, Moment, PlaitsAssign, Surfaces, Target, Voices};
use crate::app::play_kit::{KitConfig, Layer, PlayHost, PlayKit, Routes};
use crate::app::{App, Input};
use crate::arpeggiator::{Arpeggiator, PATTERN_NAMES as ARP_PATTERN_NAMES};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::paramlist::ParamList;
use crate::plaits_ffi::{PlaitsParams, PlaitsVoice};
use crate::util::{accelerate, note_name, AtomicF32};
use crate::spleen_fonts::{SPLEEN_16X32, SPLEEN_6X12, SPLEEN_8X16};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{Circle, Line, PrimitiveStyle, Rectangle};
use embedded_graphics::text::Text;
use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};
use std::collections::VecDeque;
use std::f32::consts::TAU;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

pub const NUM_ENGINES: u32 = 24;
const BASE_NOTE: i32 = 48; // roughly C3 in Plaits' MIDI-note-like units
const NOTE_MIN: i32 = -119;
const NOTE_MAX: i32 = 120;
/// Default low-pass-gate colour (Plaits' `lpg_colour`): 0 = pure VCA,
/// 1 = mostly filter. Now a real control (`Params::colour`).
const LPG_COLOUR: f32 = 0.5;
const MAX_CHORD_VOICES: usize = 3; // supports up to 4-note chords (root + 3)
const NUM_MOD_SLOTS: usize = 9;
const SEQ_STEPS: usize = 8;
const MOD_HISTORY_LEN: usize = 150;
const ANALYZER_FFT_SIZE: usize = 256;
const ANALYZER_BARS: usize = 24;
const MIN_DB: f32 = -50.0;
const MAX_DB: f32 = 0.0;
const MIN_ROLL_HEIGHT: i32 = 20;
const MAX_ROLL_HEIGHT: i32 = 140;
/// Pitch classes that are "black keys" on a standard keyboard, for the
/// piano roll's coloring (0=C, 1=C#, ...).
const BLACK_KEYS: [bool; 12] = [
    false, true, false, true, false, false, true, false, true, false, true, false,
];

pub const ENGINE_NAMES: [&str; NUM_ENGINES as usize] = [
    "VA VCF", "Phase Dist", "6-OP FM A", "6-OP FM B", "6-OP FM C", "Wave Terrain",
    "String Machine", "Chiptune", "Virtual Analog", "Waveshaper", "FM", "Grain",
    "Additive", "Wavetable", "Chord", "Speech", "Swarm", "Noise", "Particle",
    "String", "Modal", "Bass Drum", "Snare Drum", "Hi-Hat",
];

/// [Harmonics, Timbre, Morph] labels for engine `i` (other apps that
/// host Plaits voices, like Trio, label their knobs with these).
pub fn engine_param_names(i: usize) -> [&'static str; 3] {
    ENGINE_PARAM_NAMES[i % ENGINE_PARAM_NAMES.len()]
}

/// [Harmonics, Timbre, Morph] labels per engine, same order as ENGINE_NAMES.
const ENGINE_PARAM_NAMES: [[&str; 3]; NUM_ENGINES as usize] = [
    ["Detune", "Cutoff", "Resonance"],
    ["Mod Shape", "PD Amount", "Asymmetry"],
    ["Patch", "Index", "Mod"],
    ["Patch", "Index", "Mod"],
    ["Patch", "Index", "Mod"],
    ["Path Shape", "Eccentricity", "Center"],
    ["Chord", "Ensemble", "Filter"],
    ["Waveform", "Arp Pattern", "Envelope"],
    ["Detune", "Pulse W/Sync", "Tri->Saw"],
    ["Waveform", "Fold Amount", "Asymmetry"],
    ["Ratio", "Index", "Feedback"],
    ["Formant", "Density", "Shape"],
    ["Partial Count", "Tilt", "Organ/Formant"],
    ["Bank", "Row", "Column"],
    ["Chord Type", "Voicing", "Wave/Timbre"],
    ["Phoneme/Word", "Species", "Prosody/Speed"],
    ["Swarm Size", "Detune", "Sync"],
    ["Filter Type", "Cutoff", "Resonance"],
    ["Density", "Filter Freq", "Spread"],
    ["Inharmonicity", "Brightness", "Position"],
    ["Inharmonicity", "Brightness", "Position"],
    ["Tone/Overdrive", "Attack/Punch", "Decay"],
    ["Tone Balance", "Snappy/Noise", "Decay"],
    ["Noise Type", "Tone/Metallic", "Decay"],
];

/// The firmwares the Plaits app can run: the stock Plaits and Plaits Palette (manifest `firmware`, in this order).
pub const FIRMWARES: [&str; 2] = ["Stock", "Palette"];

/// Plaits Palette's default recipe (vendor/alt/palette/pplaits/dsp/engine_config.h): indices 0-7 are the "amber" bank, 8-23 the
/// sixteen original engines in their original order. Names follow the Palette catalogue (alt_firmwares/plaits_lab_catalog).
pub const PALETTE_ENGINE_NAMES: [&str; 24] = [
    "VA VCF", "Phase Dist", "Glisson", "GENDY", "Scanned", "Pulsar", "String Machine", "Chiptune",
    "Virtual Analog", "Waveshaper", "FM", "Grain", "Additive", "Wavetable", "Chord", "Speech", "Swarm", "Noise",
    "Particle", "String", "Modal", "Bass Drum", "Snare Drum", "Hi-Hat",
];

/// [Harmonics, Timbre, Morph] labels per Palette engine, from the Palette manual (catalog.json `manuals`): the three panel knobs.
/// The fourth "macro" of the module stays at its centre (stock) value in the sim.
const PALETTE_PARAM_NAMES: [[&str; 3]; 24] = [
    ["Filter Mode", "Cutoff", "Waveform"],
    ["Mod Ratio", "PD Amount", "Asymmetry"],
    ["Scatter", "Grains", "Direction"],
    ["Breakpoints", "Amp Walk", "Dur Walk"],
    ["Structure", "Scan Path", "Wavefold"],
    ["Formant", "Pulse Width", "Clusters"],
    ["Chord", "Filter/Chorus", "Registration"],
    ["Chord/Pattern", "Arp/Inversion", "Width/Sync"],
    ["Detune", "Pulse W/Sync", "Tri->Saw"],
    ["Waveform", "Fold Amount", "Asymmetry"],
    ["Ratio", "Index", "Feedback"],
    ["Formant Ratio", "Formant Freq", "Width/Shape"],
    ["Bumps", "Prominent", "Bump Shape"],
    ["Bank", "Row", "Column"],
    ["Chord", "Inversion", "Waveform"],
    ["Model/Bank", "Species", "Phoneme/Word"],
    ["Pitch Spread", "Density", "Duration"],
    ["Filter Type", "Clock Freq", "Resonance"],
    ["Freq Spread", "Density", "Filter Type"],
    ["Dispersion", "Brightness", "Damping"],
    ["Structure", "Brightness", "Damping"],
    ["Attack/Drive", "Brightness", "Decay"],
    ["Shell/Noise", "Mode Balance", "Decay"],
    ["Metal/Noise", "HP Cutoff", "Decay"],
];

/// One firmware's engines: what the app lists, counts and labels. Every place that used to read the 24 stock engines reads this.
pub struct EngineTable {
    pub names: &'static [&'static str],
    pub params: &'static [[&'static str; 3]],
}

impl EngineTable {
    pub fn len(&self) -> usize {
        self.names.len()
    }
}

static STOCK_TABLE: EngineTable = EngineTable { names: &ENGINE_NAMES, params: &ENGINE_PARAM_NAMES };
static PALETTE_TABLE: EngineTable = EngineTable { names: &PALETTE_ENGINE_NAMES, params: &PALETTE_PARAM_NAMES };

/// The engine table of firmware `firmware` (an index of `FIRMWARES`; anything past the end reads as the last).
pub fn engine_table(firmware: usize) -> &'static EngineTable {
    if firmware == 0 { &STOCK_TABLE } else { &PALETTE_TABLE }
}

/// The engines in banks of 8, echoing the real Plaits hardware's
/// column of 8 LEDs that changes color to page through banks -- yellow,
/// green, and red, each covering 8 consecutive engine indices.
const NUM_BANKS: usize = 3;
const BANK_SIZE: usize = 8;
const BANK_NAMES: [&str; NUM_BANKS] = ["Bank 1 (1-8)", "Bank 2 (9-16)", "Bank 3 (17-24)"];
/// The firmware's `BankToColor`: bank 1 yellow, bank 2 green, bank 3 red (engine_leds.rs holds the screen colours).
const BANK_COLORS: [Rgb565; NUM_BANKS] = [
    Rgb565::new(31, 48, 2),  // yellow -- Bank 1
    Rgb565::new(0, 50, 4),   // green -- Bank 2
    Rgb565::new(27, 3, 3),   // red -- Bank 3
];

/// Chord types: name + extra intervals beyond the root (root is always 0).
const CHORD_TYPES: [(&str, &[i32]); 7] = [
    ("Major", &[4, 7]),
    ("Minor", &[3, 7]),
    ("Maj7", &[4, 7, 11]),
    ("Min7", &[3, 7, 10]),
    ("Dim", &[3, 6]),
    ("Sus4", &[5, 7]),
    ("Sus2", &[2, 7]),
];

pub use crate::app::music_scales::{ROOT_NAMES, SCALE_TYPES};

const ANALYZER_TYPE_NAMES: [&str; 4] = ["Spectrum", "Oscilloscope", "Level Meter", "Pitch Detect"];
/// Sentinel for "no pitch confidently detected" in `Params.detected_note`.
const NO_PITCH: i32 = i32::MIN;

const NUM_FIXED_TARGETS: u32 = 5; // Off, Harmonics, Timbre, Morph, Decay
/// Every modulator's own Rate is also selectable as a target -- one
/// modulator can speed up or slow down another (or, self-targeted,
/// itself -- a deliberate self-FM/chaos patch, not a bug). Off through
/// Decay are the low target values; a target at or past
/// NUM_FIXED_TARGETS addresses `Rate` on slot `target - NUM_FIXED_TARGETS`.
const TARGET_COUNT: u32 = NUM_FIXED_TARGETS + NUM_MOD_SLOTS as u32;
const MOD_SLOT_NAMES: [&str; NUM_MOD_SLOTS] =
    ["LFO 1", "LFO 2", "LFO 3", "LFO 4", "S&H", "Follower", "Ramp", "Drift", "Sequencer"];
/// How far a fully-deep rate-modulation can swing the target's rate, in
/// octaves either way -- rates span a ~400x range (0.05-20 Hz), so this
/// is multiplicative, not a flat +/- Hz offset.
const RATE_MOD_OCTAVES: f32 = 3.0;

fn target_name(target: u32) -> String {
    match target {
        0 => "Off".to_string(),
        1 => "Harmonics".to_string(),
        2 => "Timbre".to_string(),
        3 => "Morph".to_string(),
        4 => "Decay".to_string(),
        t => match rate_target_slot(t) {
            Some(slot) => format!("{} Rate", MOD_SLOT_NAMES[slot]),
            None => "Off".to_string(),
        },
    }
}

#[derive(Clone, Copy)]
enum ModKind {
    Lfo,
    SampleHold,
    EnvFollower,
    Ramp,
    Drift,
    Sequencer,
}
const MOD_SLOT_KINDS: [ModKind; NUM_MOD_SLOTS] = [
    ModKind::Lfo, ModKind::Lfo, ModKind::Lfo, ModKind::Lfo,
    ModKind::SampleHold, ModKind::EnvFollower, ModKind::Ramp, ModKind::Drift, ModKind::Sequencer,
];

/// Off/Harmonics/Timbre/Morph/Decay targets only -- see `rate_target_slot`
/// for the "another modulator's Rate" targets.
fn target_slot(target: u32) -> Option<usize> {
    match target {
        1 => Some(0),
        2 => Some(1),
        3 => Some(2),
        4 => Some(3),
        _ => None,
    }
}

/// If `target` addresses a modulator's Rate, the slot index it targets.
fn rate_target_slot(target: u32) -> Option<usize> {
    if (NUM_FIXED_TARGETS..TARGET_COUNT).contains(&target) {
        Some((target - NUM_FIXED_TARGETS) as usize)
    } else {
        None
    }
}

fn bump(value: &AtomicF32, delta: i32, sensitivity: f32) {
    let next = (value.get() + accelerate(delta) * sensitivity * 0.05).clamp(0.0, 1.0);
    value.set(next);
}

/// Every *editable* row (always a leaf inside some group, or inside a
/// modulator sub-group).
#[derive(Clone, Copy, PartialEq, Debug)]
enum Selection {
    Engine,
    Harmonics,
    Timbre,
    Morph,
    Decay,
    Octave,
    VoiceMode,
    /// How a held note behaves: Synth sustains while the key is down (Plaits' low-pass
    /// gate held open, the Attack/Sustain/Release envelope shaping it); Pluck is the
    /// module's own behaviour, every note a strike that rings and dies by itself.
    EnvMode,
    ChordMode,
    ChordType,
    /// What reaches the output: Mix lets every voice sound (the previous key's release tail rings under the next
    /// key, as a polyphonic synth does), Solo lets only the newest key's voice speak.
    OutputMode,
    Attack,
    Sustain,
    Release,
    ModTarget(usize),
    ModRate(usize),
    ModDepth(usize),
    RollVisible,
    RollHeight,
    RootNote,
    ScaleType,
    AnalyzerType,
    ArpOn,
    ArpPattern,
    ArpRate,
    // --- play surface (see plaits_play.rs) ---
    Colour,
    StickX,
    StickY,
    HandL,
    HandR,
    Theremin,
    HandRange,
    BendRange,
    VelColour,
    ModWheel,
    Aftertouch,
    AudioIn,
    ChordSize,
    /// Stock Plaits or Plaits Palette; the engine table follows it.
    Firmware,
}

const NUM_GROUPS: usize = 8;
const ENGINE_GROUP: usize = 0;
const ENVELOPE_GROUP: usize = 1;
const MOD_GROUP: usize = 3;
const ANALYZER_GROUP: usize = 5;
#[allow(dead_code)] // not used by the main binary
const ARP_GROUP: usize = 6;

fn group_name(g: usize) -> &'static str {
    match g {
        0 => "Engine",
        1 => "Envelope",
        2 => "Voice",
        3 => "Modulators",
        4 => "Piano Roll",
        5 => "Analyzer",
        6 => "Arp",
        _ => "Play Surface",
    }
}

/// Leaves for every group except Modulators, whose children are the
/// per-slot sub-groups built directly in `visible_rows` instead.
fn group_leaves(g: usize) -> Vec<Selection> {
    match g {
        0 => vec![Selection::Engine, Selection::Harmonics, Selection::Timbre, Selection::Morph, Selection::Colour, Selection::Firmware],
        1 => vec![
            Selection::Attack,
            Selection::Decay,
            Selection::Sustain,
            Selection::Release,
            Selection::Octave,
        ],
        2 => vec![Selection::VoiceMode, Selection::EnvMode, Selection::ChordMode, Selection::ChordType, Selection::OutputMode],
        4 => vec![Selection::RollVisible, Selection::RollHeight, Selection::RootNote, Selection::ScaleType],
        5 => vec![Selection::AnalyzerType],
        6 => vec![Selection::ArpOn, Selection::ArpPattern, Selection::ArpRate],
        7 => vec![
            Selection::StickX,
            Selection::StickY,
            Selection::HandL,
            Selection::HandR,
            Selection::Theremin,
            Selection::HandRange,
            Selection::BendRange,
            Selection::VelColour,
            Selection::ModWheel,
            Selection::Aftertouch,
            Selection::AudioIn,
            Selection::ChordSize,
        ],
        _ => Vec::new(),
    }
}

#[derive(Clone, Copy)]
enum Row {
    Group(usize),
    /// A modulator's own sub-group header (its "subfolder") -- expands
    /// into that slot's Target/Rate/Depth leaves.
    ModSlot(usize),
    Leaf(Selection),
}

/// What the right-hand panel currently shows, driven entirely by where
/// the selection is -- no separate control for it. `Analyzer` covers all
/// 4 analyzer types (see ANALYZER_TYPE_NAMES) -- which one is just a
/// setting, not a separate PanelMode, so it's both the always-available
/// default panel and what the Analyzer group itself previews.
enum PanelMode {
    Analyzer,
    Adsr,
    Mod(usize),
    Engine,
    Key,
}

struct Params {
    engine: AtomicU32,
    /// Index into `FIRMWARES`: which firmware's engine table `engine` is an index of.
    firmware: AtomicU32,
    harmonics: AtomicF32,
    timbre: AtomicF32,
    morph: AtomicF32,
    decay: AtomicF32,
    attack: AtomicF32,
    sustain: AtomicF32,
    release: AtomicF32,
    octave: AtomicI32,
    poly_mode: AtomicBool,
    /// 0 = Synth (sustains), 1 = Pluck (the module's strike-and-decay).
    env_mode: AtomicU32,
    chord_mode: AtomicBool,
    chord_type: AtomicU32,
    /// Output: false = MIX (every voice sounds, the default), true = SOLO (only the newest key's voice).
    out_solo: AtomicBool,
    /// SOLO's voice: the slot of the newest key (kept after release so its tail rings out); `u32::MAX` = no
    /// restriction (the Chords layer plays several voices on purpose).
    solo_slot: AtomicU32,
    mod_target: [AtomicU32; NUM_MOD_SLOTS],
    mod_rate: [AtomicF32; NUM_MOD_SLOTS],
    mod_depth: [AtomicF32; NUM_MOD_SLOTS],
    /// Current output value of each modulator (pre-depth), for the
    /// panel's numeric readout.
    mod_value: [AtomicF32; NUM_MOD_SLOTS],
    /// Recent output history of each modulator, for the panel's
    /// scrolling waveform -- updated once per audio block regardless of
    /// whether that slot's target is "Off".
    mod_history: [Mutex<VecDeque<f32>>; NUM_MOD_SLOTS],
    /// Live outer-ADSR level/stage (see AdsrState), for the Envelope
    /// panel's moving dot. In Poly mode this mirrors voice 0 only -- a
    /// deliberate simplification, since 16 independent envelopes can't
    /// all be shown at once.
    env_level: AtomicF32,
    env_stage: AtomicU32,
    roll_visible: AtomicBool,
    roll_height: AtomicI32,
    /// Which key the 16 pads are constrained to -- see `note_for` and
    /// SCALE_TYPES. `root_note` is a pitch class (0=C..11=B).
    root_note: AtomicU32,
    scale_type: AtomicU32,
    note: AtomicF32,
    gate: AtomicBool,
    held: Mutex<[bool; 16]>,
    /// Which of ANALYZER_TYPE_NAMES the right panel shows by default
    /// (and what the Analyzer group's own leaf previews).
    analyzer_type: AtomicU32,
    /// Fixed-size (not `Vec`) so publishing any of these from the audio
    /// thread every block never allocates.
    spectrum: Mutex<[f32; ANALYZER_BARS]>,
    waveform: Mutex<[f32; ANALYZER_FFT_SIZE]>,
    peak_db: AtomicF32,
    rms_db: AtomicF32,
    detected_note: AtomicI32,
    /// External modulation inputs -- see modbus.rs. Added into the same
    /// `offsets[]` computation as the 9 internal modulators, on top of
    /// the base knob value; a source app (Pam's) writes into these,
    /// and they're live regardless of whether Plaits' own screen is
    /// the one on screen, since every app's processor always runs now.
    ext_harmonics: Arc<AtomicF32>,
    ext_timbre: Arc<AtomicF32>,
    ext_morph: Arc<AtomicF32>,
    ext_decay: Arc<AtomicF32>,
    ext_colour: Arc<AtomicF32>,
    ext_engine: Arc<AtomicF32>,
    /// FM: pitch modulation, +-1 = +-12 semitones, added to the note.
    ext_fm: Arc<AtomicF32>,
    /// The module's V/Oct, Trig and Level jacks (see `modbus::ModuleJacks`).
    jacks: crate::modbus::ModuleJacks,
    /// This app's rendered mono output, republished every block for
    /// another app (Clouds) to tap -- see audio_bus.rs.
    bus_out: Arc<Mutex<Vec<f32>>>,
    /// This app's channel fader in the Mixer app, plus its own
    /// modulation input -- see mixer_bus.rs. Multiplied into the
    /// final output right before it's written to the device buffer.
    mix_level: Arc<AtomicF32>,
    ext_mix_level: Arc<AtomicF32>,
    /// Real, sample-block-stepped arpeggiator -- see arpeggiator.rs.
    /// Stepped once per audio block inside `PlaitsProcessor::process`
    /// (the real-time thread), not `tick` -- see there for how its
    /// output overrides the note/gate that would otherwise play.
    arp: Arpeggiator,
    // --- play surface (see plaits_play.rs) ---
    /// Low-pass gate colour knob, 0..1.
    colour: AtomicF32,
    /// Expression offsets on top of the knobs: Harmonics, Timbre, Morph,
    /// Decay, Colour, Pitch (semitones). Written by `tick`, smoothed by
    /// the audio thread.
    perf: [AtomicF32; 6],
    /// Mono voice level from velocity, 0..1.
    level: AtomicF32,
    /// Render from the 16 voice slots below instead of the pads (Poly,
    /// the Chords layer, or a MIDI keyboard playing several notes).
    slot_mode: AtomicBool,
    /// (note, velocity 0..1, gate) per voice -- see `play::Voices`.
    slots: Mutex<[(f32, f32, bool); 16]>,
}

impl Params {
    fn new(default_roll_height: i32, modbus: &ModBus, audio_bus: &AudioBus, mixer_bus: &MixerBus) -> Self {
        let (mix_level, ext_mix_level) = mixer_bus.register("Plaits", modbus);
        Self {
            engine: AtomicU32::new(8), // start on "Virtual Analog"
            firmware: AtomicU32::new(0),
            harmonics: AtomicF32::new(0.5),
            timbre: AtomicF32::new(0.5),
            morph: AtomicF32::new(0.5),
            decay: AtomicF32::new(0.5),
            attack: AtomicF32::new(0.0),
            sustain: AtomicF32::new(1.0),
            release: AtomicF32::new(0.3),
            octave: AtomicI32::new(0),
            // Polyphonic and sustaining by default, like a normal synth; Mono and Pluck
            // are the module's own way and one row away.
            poly_mode: AtomicBool::new(true),
            env_mode: AtomicU32::new(0),
            chord_mode: AtomicBool::new(false),
            chord_type: AtomicU32::new(0),
            out_solo: AtomicBool::new(false),
            solo_slot: AtomicU32::new(u32::MAX),
            mod_target: std::array::from_fn(|_| AtomicU32::new(0)),
            mod_rate: std::array::from_fn(|_| AtomicF32::new(1.0)),
            mod_depth: std::array::from_fn(|_| AtomicF32::new(0.0)),
            mod_value: std::array::from_fn(|_| AtomicF32::new(0.0)),
            mod_history: std::array::from_fn(|_| crate::util::primed_mutex(VecDeque::with_capacity(MOD_HISTORY_LEN))),
            env_level: AtomicF32::new(0.0),
            env_stage: AtomicU32::new(0),
            roll_visible: AtomicBool::new(true),
            roll_height: AtomicI32::new(default_roll_height),
            root_note: AtomicU32::new(0),
            // Minor pentatonic: out of the box the pads can't play a
            // wrong note (index 7 in SCALE_TYPES).
            scale_type: AtomicU32::new(7),
            note: AtomicF32::new(BASE_NOTE as f32),
            gate: AtomicBool::new(false),
            held: crate::util::primed_mutex([false; 16]),
            analyzer_type: AtomicU32::new(1), // Oscilloscope ("scope") -- the default view
            spectrum: crate::util::primed_mutex([MIN_DB; ANALYZER_BARS]),
            waveform: crate::util::primed_mutex([0.0; ANALYZER_FFT_SIZE]),
            peak_db: AtomicF32::new(MIN_DB),
            rms_db: AtomicF32::new(MIN_DB),
            detected_note: AtomicI32::new(NO_PITCH),
            ext_harmonics: modbus.register("Plaits: Harmonics"),
            ext_timbre: modbus.register("Plaits: Timbre"),
            ext_morph: modbus.register("Plaits: Morph"),
            ext_decay: modbus.register("Plaits: Decay"),
            ext_colour: modbus.register("Plaits: LPG Colour"),
            ext_engine: modbus.register("Plaits: Model"),
            ext_fm: modbus.register("Plaits: FM"),
            jacks: crate::modbus::ModuleJacks::register(modbus, "Plaits", crate::modbus::jack::ALL),
            bus_out: audio_bus.register("Plaits"),
            mix_level,
            ext_mix_level,
            arp: Arpeggiator::new(),
            colour: AtomicF32::new(LPG_COLOUR),
            perf: std::array::from_fn(|_| AtomicF32::new(0.0)),
            level: AtomicF32::new(1.0),
            slot_mode: AtomicBool::new(false),
            slots: crate::util::primed_mutex([(BASE_NOTE as f32, 1.0, false); 16]),
        }
    }

    /// The active firmware's engine table.
    fn table(&self) -> &'static EngineTable {
        engine_table(self.firmware.load(Ordering::Relaxed) as usize)
    }

    /// The engine index in range for the active table.
    fn engine_index(&self) -> usize {
        self.engine.load(Ordering::Relaxed) as usize % self.table().len()
    }

    /// `rank` is 0=lowest..15=highest, NOT the physical pad index -- see
    /// `pad_rank` for the physical-index -> rank conversion. Wraps
    /// through the selected scale's degrees rather than raw chromatic
    /// semitones -- see SCALE_TYPES; Chromatic (the default) makes this
    /// identical to the old fully-chromatic behavior.
    fn note_for(&self, rank: i32) -> i32 {
        let octave = self.octave.load(Ordering::Relaxed);
        let root = self.root_note.load(Ordering::Relaxed) as i32;
        let scale_idx = self.scale_type.load(Ordering::Relaxed) as usize % SCALE_TYPES.len();
        let intervals = SCALE_TYPES[scale_idx].1;
        let len = intervals.len() as i32;
        let degree = rank.rem_euclid(len);
        let octave_offset = rank.div_euclid(len);
        let semitone = intervals[degree as usize];
        (BASE_NOTE + root + (octave + octave_offset) * 12 + semitone).clamp(NOTE_MIN, NOTE_MAX)
    }
}

/// `input.grid`/`held` are row-major with row 0 on top (see app.rs) --
/// physical pad 0 is top-left, pad 15 is bottom-right. Musically we want
/// the opposite vertical sense (lowest note bottom-left, highest
/// top-right), so this flips the row while keeping the column, mapping
/// a physical pad index to its pitch rank (0=lowest..15=highest). The
/// flip is its own inverse, so the same function converts rank back to
/// physical index too.
fn pad_rank(index: i32) -> i32 {
    crate::pad_order::rank(index as usize) as i32
}

pub struct PlaitsApp {
    params: Arc<Params>,
    sensitivity: Arc<AtomicF32>,
    nav_speed: Arc<AtomicF32>,
    layout: LayoutWatcher,
    list: ParamList,
    expanded: [bool; NUM_GROUPS],
    mod_expanded: [bool; NUM_MOD_SLOTS],
    current_index: Option<usize>,
    /// The note that was newest last frame, to notice a new key while another is held.
    last_newest: Option<u64>,
    // --- play surface ---
    audio_bus: Arc<AudioBus>,
    /// The shared play view (play_kit.rs): menu toggle, pad layers,
    /// knobs, moments.
    kit: PlayKit,
    expr: ExprSettings,
    /// The ASSIGN sheet's state for Plaits (its edits go into `expr`).
    asg: PlaitsAssign,
    asg_ready: bool,
    voices: Voices,
    /// A stick click kept the sound; the stick is ignored until centred.
    stick_kept: bool,
    audio_env: f32,
    /// The chord a Chords pad is sounding right now ("G7"), for the big label.
    chord_now: Option<String>,
    /// the wide "Chart" picture (plaits_wide.rs): on in the shell, off for the old list picture the tests use
    wide_on: bool,
    w: wide::Wide,
}

// --- Plaits' own palette: warm cream and ink, not a device-wide
// theme -- the real Mutable Instruments panel look (a light body,
// dark screen-printed text), for the sim's flagship voice. Light-on-
// dark's usual "bright = lit" convention inverts here since the
// ground is light: PLAITS_ACCENT is a deep, saturated teal rather
// than a bright neon, so it still reads as bold against cream instead
// of washing out. `BANK_COLORS` (real per-engine-bank hues) are left
// untouched -- they're already this app's own distinct identity. ---

const PLAITS_BG: Rgb565 = Rgb565::new(23, 46, 22);
const PLAITS_TITLE: Rgb565 = Rgb565::new(3, 5, 2);
const PLAITS_ACCENT: Rgb565 = Rgb565::new(4, 22, 10);
const PLAITS_DIM: Rgb565 = Rgb565::new(9, 17, 7);
/// Frame/axis outlines -- a light-medium warm grey line, distinct
/// enough from `PLAITS_BG` to read as a thin outline on cream.
const PLAITS_OUTLINE: Rgb565 = Rgb565::new(22, 42, 19);
/// A dot/state that's off/inactive -- barely darker than the
/// background, same "nearly invisible" intent the old dark-on-black
/// version had, just inverted for a light ground.
const PLAITS_FAINT: Rgb565 = Rgb565::new(25, 50, 22);
/// A middle brightness step between `PLAITS_FAINT` and `PLAITS_ACCENT`
/// -- used where a 3-step (off/mid/lit) ramp existed before.
const PLAITS_MID: Rgb565 = Rgb565::new(13, 35, 15);

#[allow(dead_code)] // not used by the main binary
impl PlaitsApp {
    pub fn new(sensitivity: Arc<AtomicF32>, nav_speed: Arc<AtomicF32>, modbus: Arc<ModBus>, audio_bus: Arc<AudioBus>, mixer_bus: Arc<MixerBus>) -> Self {
        let layout = LayoutWatcher::new();
        Self {
            params: Arc::new(Params::new(layout.get().default_roll_height, &modbus, &audio_bus, &mixer_bus)),
            sensitivity,
            nav_speed,
            layout,
            list: ParamList::new(),
            expanded: [true; NUM_GROUPS],
            mod_expanded: [true; NUM_MOD_SLOTS],
            current_index: None,
            last_newest: None,
            audio_bus,
            kit: PlayKit::new(kit_config(), !cfg!(test)),
            expr: ExprSettings::default(),
            asg: PlaitsAssign::default(),
            asg_ready: false,
            voices: Voices::default(),
            stick_kept: false,
            audio_env: 0.0,
            chord_now: None,
            wide_on: false,
            w: wide::Wide::new(false, None),
        }
    }

    /// Flat `(name, value, is_group)` rows -- the same data `draw()`
    /// builds for its own `ParamList`, just without handing out the
    /// private `Row`/`Selection` types themselves. `pub(crate)` (not
    /// fully private) specifically so an alternate *renderer* for
    /// this same real app/state -- e.g. a Slint screen driving the
    /// real `PlaitsApp` instead of `embedded_graphics` -- can read it
    /// without needing its own reimplementation of this list's
    /// structure. See `attic/examples/slint_plaits_live.rs`.
    pub(crate) fn display_rows(&self) -> Vec<(String, String, bool)> {
        self.visible_rows()
            .iter()
            .map(|row| match row {
                Row::Group(g) => {
                    let arrow = if self.expanded[*g] { "v" } else { ">" };
                    (format!("{arrow} {}", group_name(*g)), self.group_summary(*g), true)
                }
                Row::Leaf(sel) => (self.leaf_name(*sel), self.leaf_value(*sel), false),
                Row::ModSlot(slot) => {
                    let arrow = if self.mod_expanded[*slot] { "v" } else { ">" };
                    (format!("{arrow} Mod {}", slot + 1), self.mod_slot_summary(*slot), true)
                }
            })
            .collect()
    }

    /// Which row `display_rows` should show as selected.
    pub(crate) fn selected_row(&self) -> usize {
        self.list.selected
    }

    /// `display_rows`, windowed to at most `visible` rows around the
    /// current selection -- same sticky scrolling `ParamList::draw`
    /// already does for the real firmware's on-screen list (see
    /// `ParamList::centered_scroll_window`), just handed back as data instead
    /// of drawn. Returns `(window, selected_index_in_window,
    /// has_more_above, has_more_below)`.
    pub(crate) fn windowed_rows(&mut self, visible: usize) -> (Vec<(String, String, bool)>, usize, bool, bool) {
        let rows = self.display_rows();
        if rows.is_empty() || visible == 0 {
            return (rows, 0, false, false);
        }
        let (start, end) = self.list.centered_scroll_window(visible, rows.len());
        let window = rows[start..end].to_vec();
        (window, self.list.selected - start, start > 0, end < rows.len())
    }

    /// The current engine's display name (see `ENGINE_NAMES`).
    pub(crate) fn engine_name(&self) -> &'static str {
        self.params.table().names[self.params.engine_index()]
    }

    /// Whether a note is actually sounding right now (mono voice
    /// gated on) -- real, not a guess: the same `current_index` the
    /// audio processor itself reads.
    pub(crate) fn is_sounding(&self) -> bool {
        self.current_index.is_some()
    }

    /// The current engine's index within its bank (0..BANK_SIZE) and
    /// its bank index (0..NUM_BANKS) -- same split `draw_engine_panel`
    /// uses for the real firmware's bank/LED display.
    pub(crate) fn engine_bank_and_led(&self) -> (usize, usize) {
        let engine = self.params.engine_index();
        (engine / BANK_SIZE, engine % BANK_SIZE)
    }

    /// The real FFT spectrum bars of Plaits' own output, normalized to
    /// 0..1 -- same source `draw_spectrum_panel` reads (`Params.
    /// spectrum`, filled by the audio thread), just handed back as
    /// plain floats instead of drawn directly.
    pub(crate) fn spectrum_levels(&self) -> Vec<f32> {
        self.params
            .spectrum
            .lock()
            .unwrap()
            .iter()
            .map(|db| ((db - MIN_DB) / (MAX_DB - MIN_DB)).clamp(0.0, 1.0))
            .collect()
    }

    /// Which of `ANALYZER_TYPE_NAMES` the right panel should currently
    /// show (0=Spectrum, 1=Oscilloscope, 2=Level Meter, 3=Pitch
    /// Detect) plus its display name -- same selector
    /// `draw_current_analyzer` reads (`Params.analyzer_type`).
    pub(crate) fn analyzer_kind(&self) -> (u32, &'static str) {
        let idx = self.params.analyzer_type.load(Ordering::Relaxed) % ANALYZER_TYPE_NAMES.len() as u32;
        (idx, ANALYZER_TYPE_NAMES[idx as usize])
    }

    /// Real time-domain waveform, normalized -1..1 -- same source
    /// `draw_oscilloscope_panel` reads (`Params.waveform`).
    pub(crate) fn waveform_samples(&self) -> Vec<f32> {
        self.params.waveform.lock().unwrap().iter().map(|v| v.clamp(-1.0, 1.0)).collect()
    }

    /// Real peak/RMS level in dB, normalized to 0..1 (same MIN_DB/
    /// MAX_DB range `draw_level_panel` uses) -- `(peak, rms)`.
    pub(crate) fn level_meters(&self) -> (f32, f32) {
        let norm = |db: f32| ((db - MIN_DB) / (MAX_DB - MIN_DB)).clamp(0.0, 1.0);
        (norm(self.params.peak_db.get()), norm(self.params.rms_db.get()))
    }

    /// The autocorrelation-detected note name, or "--" if nothing is
    /// confidently detected -- same source `draw_pitch_panel` reads.
    pub(crate) fn detected_note_name(&self) -> String {
        let note = self.params.detected_note.load(Ordering::Relaxed);
        if note == NO_PITCH { "--".to_string() } else { note_name(note) }
    }

    fn visible_rows(&self) -> Vec<Row> {
        self.rows_with_groups(&self.expanded, &self.mod_expanded)
    }
    fn rows_with_groups(&self, expanded: &[bool], mod_expanded: &[bool]) -> Vec<Row> {
        let mut rows = Vec::new();
        for g in 0..NUM_GROUPS {
            rows.push(Row::Group(g));
            if !expanded[g] {
                continue;
            }
            if g == MOD_GROUP {
                for slot in 0..NUM_MOD_SLOTS {
                    rows.push(Row::ModSlot(slot));
                    if mod_expanded[slot] {
                        rows.push(Row::Leaf(Selection::ModTarget(slot)));
                        rows.push(Row::Leaf(Selection::ModRate(slot)));
                        rows.push(Row::Leaf(Selection::ModDepth(slot)));
                    }
                }
            } else {
                for sel in group_leaves(g) {
                    rows.push(Row::Leaf(sel));
                }
            }
        }
        rows
    }
    fn controller_entries(&self) -> Vec<(usize, Selection)> {
        let mut group = 0;
        self.rows_with_groups(
            &vec![true; self.expanded.len()],
            &vec![true; self.mod_expanded.len()],
        )
        .into_iter()
        .filter_map(|r| match r {
            Row::Group(g) => {
                group = g;
                None
            }
            Row::Leaf(sel) => Some((group, sel)),
            _ => None,
        })
        .collect()
    }

    /// What the right-hand panel should show for the current selection.
    fn panel_mode(&self, rows: &[Row]) -> PanelMode {
        match rows.get(self.list.selected) {
            Some(Row::Group(g)) if *g == ENGINE_GROUP => PanelMode::Engine,
            Some(Row::Leaf(Selection::Engine | Selection::Harmonics | Selection::Timbre | Selection::Morph | Selection::Firmware)) => {
                PanelMode::Engine
            }
            Some(Row::Group(g)) if *g == ENVELOPE_GROUP => PanelMode::Adsr,
            Some(Row::Leaf(Selection::Attack | Selection::Decay | Selection::Sustain | Selection::Release)) => {
                PanelMode::Adsr
            }
            Some(Row::ModSlot(slot)) => PanelMode::Mod(*slot),
            Some(Row::Leaf(Selection::ModTarget(slot) | Selection::ModRate(slot) | Selection::ModDepth(slot))) => {
                PanelMode::Mod(*slot)
            }
            Some(Row::Leaf(Selection::RootNote | Selection::ScaleType)) => PanelMode::Key,
            Some(Row::Group(g)) if *g == ANALYZER_GROUP => PanelMode::Analyzer,
            _ => PanelMode::Analyzer,
        }
    }

    fn leaf_value(&self, sel: Selection) -> String {
        match sel {
            Selection::Engine => self.engine_name().to_string(),
            Selection::Firmware => FIRMWARES[self.params.firmware.load(Ordering::Relaxed) as usize % FIRMWARES.len()].to_string(),
            Selection::Harmonics => format!("{:.2}", self.params.harmonics.get()),
            Selection::Timbre => format!("{:.2}", self.params.timbre.get()),
            Selection::Morph => format!("{:.2}", self.params.morph.get()),
            Selection::Decay => format!("{:.2}", self.params.decay.get()),
            Selection::Attack => format!("{:.2}", self.params.attack.get()),
            Selection::Sustain => format!("{:.2}", self.params.sustain.get()),
            Selection::Release => format!("{:.2}", self.params.release.get()),
            Selection::Octave => format!("{:+}", self.params.octave.load(Ordering::Relaxed)),
            Selection::VoiceMode => {
                if self.params.poly_mode.load(Ordering::Relaxed) { "Poly".into() } else { "Mono".into() }
            }
            Selection::EnvMode => if self.params.env_mode.load(Ordering::Relaxed) == 0 { "Synth".into() } else { "Pluck".into() },
            Selection::ChordMode => {
                if self.params.poly_mode.load(Ordering::Relaxed) {
                    "n/a (Poly)".into()
                } else if self.params.chord_mode.load(Ordering::Relaxed) {
                    "ON".into()
                } else {
                    "off".into()
                }
            }
            Selection::ChordType => {
                CHORD_TYPES[self.params.chord_type.load(Ordering::Relaxed) as usize % CHORD_TYPES.len()].0.to_string()
            }
            Selection::OutputMode => if self.params.out_solo.load(Ordering::Relaxed) { "Solo".into() } else { "Mix".into() },
            Selection::ModTarget(slot) => target_name(self.params.mod_target[slot].load(Ordering::Relaxed)),
            Selection::ModRate(slot) => format!("{:.2} Hz", self.params.mod_rate[slot].get()),
            Selection::ModDepth(slot) => format!("{:.2}", self.params.mod_depth[slot].get()),
            Selection::RollVisible => {
                if self.params.roll_visible.load(Ordering::Relaxed) { "shown".into() } else { "hidden".into() }
            }
            Selection::RollHeight => format!("{}px", self.params.roll_height.load(Ordering::Relaxed)),
            Selection::RootNote => ROOT_NAMES[self.params.root_note.load(Ordering::Relaxed) as usize % 12].to_string(),
            Selection::ScaleType => {
                SCALE_TYPES[self.params.scale_type.load(Ordering::Relaxed) as usize % SCALE_TYPES.len()].0.to_string()
            }
            Selection::AnalyzerType => {
                let idx = self.params.analyzer_type.load(Ordering::Relaxed) as usize % ANALYZER_TYPE_NAMES.len();
                ANALYZER_TYPE_NAMES[idx].to_string()
            }
            Selection::ArpOn => {
                if self.params.arp.enabled.load(Ordering::Relaxed) { "On".into() } else { "Off".into() }
            }
            Selection::ArpPattern => {
                let idx = self.params.arp.pattern.load(Ordering::Relaxed) as usize % ARP_PATTERN_NAMES.len();
                ARP_PATTERN_NAMES[idx].to_string()
            }
            Selection::ArpRate => format!("{:.1} Hz", self.params.arp.rate_hz.get()),
            Selection::Colour => format!("{:.2}", self.params.colour.get()),
            Selection::StickX => self.expr.stick_x.name().into(),
            Selection::StickY => self.expr.stick_y.name().into(),
            Selection::HandL => self.expr.hand_l.name().into(),
            Selection::HandR => self.expr.hand_r.name().into(),
            Selection::Theremin => if self.expr.theremin { "On".into() } else { "Off".into() },
            Selection::HandRange => format!("{} st", self.expr.hand_range),
            Selection::BendRange => format!("{} st", self.expr.bend_range),
            Selection::VelColour => if self.expr.vel_colour { "On".into() } else { "Off".into() },
            Selection::ModWheel => self.expr.mod_wheel.name().into(),
            Selection::Aftertouch => self.expr.aftertouch.name().into(),
            Selection::AudioIn => self.expr.audio_in.name().into(),
            Selection::ChordSize => if self.expr.sevenths { "7ths".into() } else { "Triads".into() },
        }
    }

    fn leaf_name(&self, sel: Selection) -> String {
        match sel {
            Selection::Engine => "Engine".into(),
            Selection::Firmware => "Firmware".into(),
            Selection::Harmonics | Selection::Timbre | Selection::Morph => {
                let names = self.params.table().params[self.params.engine_index()];
                match sel {
                    Selection::Harmonics => names[0].into(),
                    Selection::Timbre => names[1].into(),
                    _ => names[2].into(),
                }
            }
            Selection::Decay => "Decay".into(),
            Selection::Attack => "Attack".into(),
            Selection::Sustain => "Sustain".into(),
            Selection::Release => "Release".into(),
            Selection::Octave => "Octave".into(),
            Selection::VoiceMode => "Voice Mode".into(),
            Selection::EnvMode => "Envelope".into(),
            Selection::ChordMode => "Chord Mode".into(),
            Selection::ChordType => "Chord Type".into(),
            Selection::OutputMode => "Output".into(),
            Selection::ModTarget(slot) => format!("{} Target", MOD_SLOT_NAMES[slot]),
            Selection::ModRate(slot) => format!("{} Rate", MOD_SLOT_NAMES[slot]),
            Selection::ModDepth(slot) => format!("{} Depth", MOD_SLOT_NAMES[slot]),
            Selection::RollVisible => "Show".into(),
            Selection::RollHeight => "Height".into(),
            Selection::RootNote => "Root note".into(),
            Selection::ScaleType => "Main scale".into(),
            Selection::AnalyzerType => "Type".into(),
            Selection::ArpOn => "On/Off".into(),
            Selection::ArpPattern => "Pattern".into(),
            Selection::ArpRate => "Rate".into(),
            Selection::Colour => "LPG Colour".into(),
            Selection::StickX => "Stick X ->".into(),
            Selection::StickY => "Stick Y ->".into(),
            Selection::HandL => "Left hand ->".into(),
            Selection::HandR => "Right hand ->".into(),
            Selection::Theremin => "Hand plays (theremin)".into(),
            Selection::HandRange => "Hand range".into(),
            Selection::BendRange => "Bend range".into(),
            Selection::VelColour => "Velocity -> Colour".into(),
            Selection::ModWheel => "Mod wheel ->".into(),
            Selection::Aftertouch => "Aftertouch ->".into(),
            Selection::AudioIn => "Audio in ->".into(),
            Selection::ChordSize => "Chord pads".into(),
        }
    }

    fn group_summary(&self, g: usize) -> String {
        match g {
            0 => self.leaf_value(Selection::Engine),
            1 => format!("Decay {:.2}", self.params.decay.get()),
            2 => self.leaf_value(Selection::VoiceMode),
            3 => {
                let active = (0..NUM_MOD_SLOTS)
                    .filter(|&s| self.params.mod_target[s].load(Ordering::Relaxed) != 0)
                    .count();
                format!("{active} active")
            }
            6 => self.leaf_value(Selection::ArpOn),
            7 => format!("hands {} / {}", self.expr.hand_l.name(), self.expr.hand_r.name()),
            _ => self.leaf_value(Selection::RollVisible),
        }
    }

    fn mod_slot_summary(&self, slot: usize) -> String {
        let t = self.params.mod_target[slot].load(Ordering::Relaxed);
        if t == 0 { "off".into() } else { format!("-> {}", target_name(t)) }
    }

    /// Chooses the firmware and keeps the engine in range of its table (the processor cross-fades to it).
    fn set_firmware(&mut self, firmware: u32) {
        let firmware = firmware.min(FIRMWARES.len() as u32 - 1);
        self.params.firmware.store(firmware, Ordering::Relaxed);
        let len = engine_table(firmware as usize).len() as u32;
        let engine = self.params.engine.load(Ordering::Relaxed);
        if engine >= len {
            self.params.engine.store(len - 1, Ordering::Relaxed);
        }
    }

    fn edit(&mut self, sel: Selection, delta: i32) {
        if delta == 0 {
            return;
        }
        let sensitivity = self.sensitivity.get();
        let step = delta.signum();
        match sel {
            Selection::Engine => {
                let cur = self.params.engine.load(Ordering::Relaxed) as i32;
                let next = (cur + step).rem_euclid(self.params.table().len() as i32);
                self.params.engine.store(next as u32, Ordering::Relaxed);
            }
            Selection::Firmware => {
                let cur = self.params.firmware.load(Ordering::Relaxed) as i32;
                self.set_firmware((cur + step).rem_euclid(FIRMWARES.len() as i32) as u32);
            }
            Selection::Harmonics => bump(&self.params.harmonics, delta, sensitivity),
            Selection::Timbre => bump(&self.params.timbre, delta, sensitivity),
            Selection::Morph => bump(&self.params.morph, delta, sensitivity),
            Selection::Decay => bump(&self.params.decay, delta, sensitivity),
            Selection::Attack => bump(&self.params.attack, delta, sensitivity),
            Selection::Sustain => bump(&self.params.sustain, delta, sensitivity),
            Selection::Release => bump(&self.params.release, delta, sensitivity),
            Selection::Octave => {
                let cur = self.params.octave.load(Ordering::Relaxed);
                // -4..=4, the range the Octave dial and moments use.
                self.params.octave.store((cur + step).clamp(-4, 4), Ordering::Relaxed);
            }
            Selection::VoiceMode => self.params.poly_mode.store(delta > 0, Ordering::Relaxed),
            Selection::EnvMode => self.params.env_mode.store((delta < 0) as u32, Ordering::Relaxed),
            Selection::ChordMode => self.params.chord_mode.store(delta > 0, Ordering::Relaxed),
            Selection::OutputMode => self.params.out_solo.store(delta > 0, Ordering::Relaxed),
            Selection::ChordType => {
                let cur = self.params.chord_type.load(Ordering::Relaxed) as i32;
                let next = (cur + step).rem_euclid(CHORD_TYPES.len() as i32);
                self.params.chord_type.store(next as u32, Ordering::Relaxed);
            }
            Selection::ModTarget(slot) => {
                let cur = self.params.mod_target[slot].load(Ordering::Relaxed) as i32;
                let next = (cur + step).rem_euclid(TARGET_COUNT as i32);
                self.params.mod_target[slot].store(next as u32, Ordering::Relaxed);
            }
            Selection::ModRate(slot) => {
                let cur = self.params.mod_rate[slot].get();
                let next = (cur + accelerate(delta) * sensitivity * 0.2).clamp(0.05, 20.0);
                self.params.mod_rate[slot].set(next);
            }
            Selection::ModDepth(slot) => bump(&self.params.mod_depth[slot], delta, sensitivity),
            Selection::RollVisible => {
                self.params.roll_visible.store(delta > 0, Ordering::Relaxed);
            }
            Selection::RollHeight => {
                let cur = self.params.roll_height.load(Ordering::Relaxed);
                let next = (cur + step * 5).clamp(MIN_ROLL_HEIGHT, MAX_ROLL_HEIGHT);
                self.params.roll_height.store(next, Ordering::Relaxed);
            }
            Selection::RootNote => {
                let cur = self.params.root_note.load(Ordering::Relaxed) as i32;
                let next = (cur + step).rem_euclid(12);
                self.params.root_note.store(next as u32, Ordering::Relaxed);
            }
            Selection::ScaleType => {
                let cur = self.params.scale_type.load(Ordering::Relaxed) as i32;
                let next = (cur + step).rem_euclid(SCALE_TYPES.len() as i32);
                self.params.scale_type.store(next as u32, Ordering::Relaxed);
            }
            Selection::AnalyzerType => {
                let cur = self.params.analyzer_type.load(Ordering::Relaxed) as i32;
                let next = (cur + step).rem_euclid(ANALYZER_TYPE_NAMES.len() as i32);
                self.params.analyzer_type.store(next as u32, Ordering::Relaxed);
            }
            Selection::ArpOn => self.params.arp.enabled.store(delta > 0, Ordering::Relaxed),
            Selection::ArpPattern => {
                let cur = self.params.arp.pattern.load(Ordering::Relaxed) as i32;
                let next = (cur + step).rem_euclid(ARP_PATTERN_NAMES.len() as i32);
                self.params.arp.pattern.store(next as u32, Ordering::Relaxed);
            }
            Selection::ArpRate => {
                let cur = self.params.arp.rate_hz.get();
                let next = (cur + accelerate(delta) * sensitivity * 0.2).clamp(0.5, 30.0);
                self.params.arp.rate_hz.set(next);
            }
            Selection::Colour => bump(&self.params.colour, delta, sensitivity),
            Selection::StickX => self.expr.stick_x = self.expr.stick_x.cycle(step),
            Selection::StickY => self.expr.stick_y = self.expr.stick_y.cycle(step),
            Selection::HandL => self.expr.hand_l = self.expr.hand_l.cycle(step),
            Selection::HandR => self.expr.hand_r = self.expr.hand_r.cycle(step),
            Selection::Theremin => self.expr.theremin = delta > 0,
            Selection::HandRange => self.expr.hand_range = (self.expr.hand_range + step).clamp(1, 36),
            Selection::BendRange => self.expr.bend_range = (self.expr.bend_range + step).clamp(0, 24),
            Selection::VelColour => self.expr.vel_colour = delta > 0,
            Selection::ModWheel => self.expr.mod_wheel = self.expr.mod_wheel.cycle(step),
            Selection::Aftertouch => self.expr.aftertouch = self.expr.aftertouch.cycle(step),
            Selection::AudioIn => self.expr.audio_in = self.expr.audio_in.cycle(step),
            Selection::ChordSize => self.expr.sevenths = delta > 0,
        }
    }

    fn reset(&mut self, sel: Selection) {
        match sel {
            Selection::Harmonics => self.params.harmonics.set(0.5),
            Selection::Timbre => self.params.timbre.set(0.5),
            Selection::Morph => self.params.morph.set(0.5),
            Selection::Decay => self.params.decay.set(0.5),
            Selection::Attack => self.params.attack.set(0.0),
            Selection::Sustain => self.params.sustain.set(1.0),
            Selection::Release => self.params.release.set(0.3),
            Selection::Octave => self.params.octave.store(0, Ordering::Relaxed),
            Selection::VoiceMode => self.params.poly_mode.store(true, Ordering::Relaxed),
            Selection::EnvMode => self.params.env_mode.store(0, Ordering::Relaxed),
            Selection::ChordMode => self.params.chord_mode.store(false, Ordering::Relaxed),
            Selection::OutputMode => self.params.out_solo.store(false, Ordering::Relaxed),
            Selection::ChordType => self.params.chord_type.store(0, Ordering::Relaxed),
            Selection::ModTarget(slot) => self.params.mod_target[slot].store(0, Ordering::Relaxed),
            Selection::ModRate(slot) => self.params.mod_rate[slot].set(1.0),
            Selection::ModDepth(slot) => self.params.mod_depth[slot].set(0.0),
            Selection::RollVisible => self.params.roll_visible.store(true, Ordering::Relaxed),
            Selection::RollHeight => {
                self.params.roll_height.store(self.layout.get().default_roll_height, Ordering::Relaxed)
            }
            Selection::RootNote => self.params.root_note.store(0, Ordering::Relaxed),
            Selection::ScaleType => self.params.scale_type.store(7, Ordering::Relaxed),
            Selection::AnalyzerType => self.params.analyzer_type.store(1, Ordering::Relaxed), // Oscilloscope
            Selection::ArpOn => self.params.arp.enabled.store(false, Ordering::Relaxed),
            Selection::ArpPattern => self.params.arp.pattern.store(0, Ordering::Relaxed), // Up
            Selection::ArpRate => self.params.arp.rate_hz.set(8.0),
            Selection::Engine => {} // no sensible single "default" engine to reset to
            Selection::Firmware => self.set_firmware(0),
            Selection::Colour => self.params.colour.set(LPG_COLOUR),
            Selection::StickX => self.expr.stick_x = ExprSettings::default().stick_x,
            Selection::StickY => self.expr.stick_y = ExprSettings::default().stick_y,
            Selection::HandL => self.expr.hand_l = ExprSettings::default().hand_l,
            Selection::HandR => self.expr.hand_r = ExprSettings::default().hand_r,
            Selection::Theremin => self.expr.theremin = true,
            Selection::HandRange => self.expr.hand_range = 12,
            Selection::BendRange => self.expr.bend_range = 2,
            Selection::VelColour => self.expr.vel_colour = true,
            Selection::ModWheel => self.expr.mod_wheel = ExprSettings::default().mod_wheel,
            Selection::Aftertouch => self.expr.aftertouch = ExprSettings::default().aftertouch,
            Selection::AudioIn => self.expr.audio_in = Target::Off,
            Selection::ChordSize => self.expr.sevenths = false,
        }
    }

    /// The 24 engines as 3 banks of 8, echoing the real Plaits module's
    /// LED indicator that changes color per bank -- a legend swatch
    /// per bank up top (the active one lit, the others dim), then the
    /// 8 LEDs in a single row centered below the legend (only the
    /// current engine's LED lit, in its bank's color), and the engine
    /// name right under that. Whatever vertical space is left below
    /// all of that is real estate this static indicator was never
    /// using, so it's handed to a live view of the current analyzer
    /// (`draw_current_analyzer`) -- picking an engine while still
    /// seeing the spectrum/scope/levels react to it, rather than
    /// having to leave this panel to check.
    fn draw_engine_panel(&self, fb: &mut FrameBuffer, x: i32, y: i32, w: i32, h: i32, dim: MonoTextStyle<Rgb565>) {
        let table = self.params.table();
        let engine = self.params.engine_index();
        let bank = (engine / BANK_SIZE).min(NUM_BANKS - 1);
        let led_index = engine % BANK_SIZE;

        let legend_row_h = 14;
        for (i, name) in BANK_NAMES.iter().enumerate() {
            let sy = y + i as i32 * legend_row_h;
            let active = i == bank;
            let color = if active { BANK_COLORS[i] } else { PLAITS_FAINT };
            let text_style = if active { MonoTextStyle::new(&SPLEEN_6X12, BANK_COLORS[i]) } else { dim };
            Circle::new(Point::new(x, sy), 8).into_styled(PrimitiveStyle::with_fill(color)).draw(fb).ok();
            Text::new(name, Point::new(x + 14, sy + 8), text_style).draw(fb).ok();
        }

        // 8 LEDs in a horizontal row, centered under the legend --
        // compact on purpose, so most of the panel's height is left
        // for the analyzer below rather than a tall, mostly-empty
        // column.
        let led_d = 14i32;
        let led_gap = 10i32;
        let row_w = BANK_SIZE as i32 * led_d + (BANK_SIZE as i32 - 1) * led_gap;
        let row_x = x + (w - row_w) / 2;
        let leds_y = y + BANK_NAMES.len() as i32 * legend_row_h + 14;
        for i in 0..BANK_SIZE {
            let lx = row_x + i as i32 * (led_d + led_gap);
            let lit = i == led_index;
            let color = if lit { BANK_COLORS[bank] } else { PLAITS_FAINT };
            Circle::new(Point::new(lx, leds_y), led_d as u32).into_styled(PrimitiveStyle::with_fill(color)).draw(fb).ok();
        }

        let name_y = leds_y + led_d + 16;
        let name_text = format!("{} ({}/{})", table.names[engine], engine + 1, table.len());
        let name_w = name_text.len() as i32 * 6; // SPLEEN_6X12's advance width
        Text::new(&name_text, Point::new(x + (w - name_w) / 2, name_y), dim).draw(fb).ok();

        let analyzer_y = name_y + 14;
        let analyzer_h = (y + h - analyzer_y).max(0);
        if analyzer_h > 20 {
            self.draw_current_analyzer(fb, x, analyzer_y, w, analyzer_h, dim);
        }
    }

    /// The classic ADSR trapezoid, dimly drawn in full, with the segment
    /// matching the live stage picked out in accent and a dot riding at
    /// the actual live level -- see Params::env_level/env_stage.
    fn draw_adsr_panel(&self, fb: &mut FrameBuffer, x: i32, y: i32, w: i32, h: i32, dim: MonoTextStyle<Rgb565>) {
        let a = adsr_time(self.params.attack.get(), 1.0);
        let d = adsr_time(self.params.decay.get(), 2.0);
        let s = self.params.sustain.get().clamp(0.0, 1.0);
        let r = adsr_time(self.params.release.get(), 2.0);
        // Sustain has no real "duration" -- give it a representative
        // slice of the plot just so the shape reads as ADSR, not ADR.
        let sustain_visual = (a + d + r) * 0.4;
        let total = (a + d + sustain_visual + r).max(0.001);

        let plot_h = (h - 16).max(10);
        let base_y = y + plot_h;
        let aw = (a / total * w as f32) as i32;
        let dw = (d / total * w as f32) as i32;
        let sw = (sustain_visual / total * w as f32) as i32;
        let rw = ((r / total * w as f32) as i32).max(1);

        let p0 = Point::new(x, base_y);
        let p1 = Point::new(x + aw, y);
        let p2 = Point::new(x + aw + dw, y + ((1.0 - s) * plot_h as f32) as i32);
        let p3 = Point::new(x + aw + dw + sw, p2.y);
        let p4 = Point::new((x + aw + dw + sw + rw).min(x + w), base_y);

        let dim_line = PrimitiveStyle::with_stroke(PLAITS_OUTLINE, 1);
        let accent_line = PrimitiveStyle::with_stroke(PLAITS_ACCENT, 2);

        let segs = [
            (p0, p1, AdsrStage::Attack),
            (p1, p2, AdsrStage::Decay),
            (p2, p3, AdsrStage::Sustain),
            (p3, p4, AdsrStage::Release),
        ];
        let live_stage = adsr_stage_from_code(self.params.env_stage.load(Ordering::Relaxed));
        for (from, to, stage) in segs {
            let style = if stage == live_stage { accent_line } else { dim_line };
            Line::new(from, to).into_styled(style).draw(fb).ok();
        }

        if live_stage != AdsrStage::Idle {
            if let Some((seg_from, seg_to, _)) = segs.iter().find(|(_, _, st)| *st == live_stage) {
                let mid_x = (seg_from.x + seg_to.x) / 2;
                let level = self.params.env_level.get().clamp(0.0, 1.0);
                let dot_y = base_y - (level * plot_h as f32) as i32;
                Circle::new(Point::new(mid_x - 3, dot_y - 3), 6)
                    .into_styled(PrimitiveStyle::with_fill(PLAITS_ACCENT))
                    .draw(fb)
                    .ok();
            }
        }

        Text::new(&format!("A {a:.2}s  D {d:.2}s  S {s:.2}  R {r:.2}s"), Point::new(x, y + h - 4), dim)
            .draw(fb)
            .ok();
    }

    /// A scrolling waveform of one modulator's recent output, plus its
    /// current target and live value -- works the same for every
    /// modulator kind, LFO/S&H/Follower/Ramp/Drift/Sequencer alike.
    fn draw_mod_panel(
        &self,
        fb: &mut FrameBuffer,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        slot: usize,
        dim: MonoTextStyle<Rgb565>,
    ) {
        let target = self.params.mod_target[slot].load(Ordering::Relaxed);
        let value = self.params.mod_value[slot].get();
        Text::new(&format!("-> {}   {:.2}", target_name(target), value), Point::new(x, y + h - 4), dim)
            .draw(fb)
            .ok();

        let plot_h = (h - 16).max(10);
        let mid_y = y + plot_h / 2;
        Line::new(Point::new(x, mid_y), Point::new(x + w, mid_y))
            .into_styled(PrimitiveStyle::with_stroke(PLAITS_OUTLINE, 1))
            .draw(fb)
            .ok();

        let history = self.params.mod_history[slot].lock().unwrap();
        if history.len() >= 2 {
            let step = w as f32 / (history.len() - 1) as f32;
            let style = PrimitiveStyle::with_stroke(PLAITS_ACCENT, 1);
            for i in 0..history.len() - 1 {
                let v0 = history[i].clamp(-1.0, 1.0);
                let v1 = history[i + 1].clamp(-1.0, 1.0);
                let p0 = Point::new(x + (i as f32 * step) as i32, mid_y - (v0 * plot_h as f32 / 2.0) as i32);
                let p1 = Point::new(x + ((i + 1) as f32 * step) as i32, mid_y - (v1 * plot_h as f32 / 2.0) as i32);
                Line::new(p0, p1).into_styled(style).draw(fb).ok();
            }
        }
    }

    /// Dispatches to whichever of the 4 analyzer views `AnalyzerType`
    /// currently selects -- shared by the Analyzer panel itself and
    /// `draw_engine_panel`'s bottom half (see its doc comment).
    fn draw_current_analyzer(&self, fb: &mut FrameBuffer, x: i32, y: i32, w: i32, h: i32, dim: MonoTextStyle<Rgb565>) {
        let analyzer_idx = self.params.analyzer_type.load(Ordering::Relaxed) as usize % ANALYZER_TYPE_NAMES.len();
        match analyzer_idx {
            0 => self.draw_spectrum_panel(fb, x, y, w, h),
            1 => self.draw_oscilloscope_panel(fb, x, y, w, h),
            2 => self.draw_level_panel(fb, x, y, w, h, dim),
            _ => self.draw_pitch_panel(fb, x, y, w, h, dim),
        }
    }

    /// FFT magnitude bars of Plaits' own output -- the original/default
    /// analyzer view.
    fn draw_spectrum_panel(&self, fb: &mut FrameBuffer, x: i32, y: i32, w: i32, h: i32) {
        let bars = *self.params.spectrum.lock().unwrap();
        let bar_w = (w / ANALYZER_BARS as i32).max(1);
        for (i, db) in bars.iter().enumerate() {
            let t = ((db - MIN_DB) / (MAX_DB - MIN_DB)).clamp(0.0, 1.0);
            let bh = (t * h as f32) as u32;
            if bh == 0 {
                continue;
            }
            let bx = x + i as i32 * bar_w;
            let by = y + h - bh as i32;
            Rectangle::new(Point::new(bx, by), Size::new((bar_w - 1).max(1) as u32, bh))
                .into_styled(PrimitiveStyle::with_fill(PLAITS_ACCENT))
                .draw(fb)
                .ok();
        }
    }

    /// A scrolling time-domain waveform of Plaits' own output, straight
    /// off `Params.waveform` (the same raw samples the spectrum's FFT
    /// runs on, just not frequency-transformed).
    fn draw_oscilloscope_panel(&self, fb: &mut FrameBuffer, x: i32, y: i32, w: i32, h: i32) {
        let mid_y = y + h / 2;
        Line::new(Point::new(x, mid_y), Point::new(x + w, mid_y))
            .into_styled(PrimitiveStyle::with_stroke(PLAITS_OUTLINE, 1))
            .draw(fb)
            .ok();

        let wf = self.params.waveform.lock().unwrap();
        let step = w as f32 / (wf.len() - 1) as f32;
        let style = PrimitiveStyle::with_stroke(PLAITS_ACCENT, 1);
        for i in 0..wf.len() - 1 {
            let v0 = wf[i].clamp(-1.0, 1.0);
            let v1 = wf[i + 1].clamp(-1.0, 1.0);
            let p0 = Point::new(x + (i as f32 * step) as i32, mid_y - (v0 * h as f32 / 2.0) as i32);
            let p1 = Point::new(x + ((i + 1) as f32 * step) as i32, mid_y - (v1 * h as f32 / 2.0) as i32);
            Line::new(p0, p1).into_styled(style).draw(fb).ok();
        }
    }

    /// Peak and RMS level meters, updated every block (not gated on the
    /// FFT window filling) so it reacts as fast as possible.
    fn draw_level_panel(&self, fb: &mut FrameBuffer, x: i32, y: i32, w: i32, _h: i32, dim: MonoTextStyle<Rgb565>) {
        let peak = self.params.peak_db.get();
        let rms = self.params.rms_db.get();
        let bar_h = 24;
        let gap = 16;

        for (i, (label, db)) in [("Peak", peak), ("RMS", rms)].into_iter().enumerate() {
            let by = y + i as i32 * (bar_h + gap);
            let t = ((db - MIN_DB) / (MAX_DB - MIN_DB)).clamp(0.0, 1.0);
            let filled = (t * w as f32) as u32;
            Rectangle::new(Point::new(x, by), Size::new(w as u32, bar_h as u32))
                .into_styled(PrimitiveStyle::with_stroke(PLAITS_OUTLINE, 1))
                .draw(fb)
                .ok();
            if filled > 0 {
                Rectangle::new(Point::new(x, by), Size::new(filled.min(w as u32), bar_h as u32))
                    .into_styled(PrimitiveStyle::with_fill(PLAITS_ACCENT))
                    .draw(fb)
                    .ok();
            }
            Text::new(&format!("{label}: {db:.1} dB"), Point::new(x, by + bar_h + 12), dim).draw(fb).ok();
        }
    }

    /// The autocorrelation-detected fundamental, as a note name -- the
    /// same technique the old standalone Analyzer app used, just fed by
    /// Plaits' real output instead of a demo signal.
    fn draw_pitch_panel(&self, fb: &mut FrameBuffer, x: i32, y: i32, w: i32, h: i32, dim: MonoTextStyle<Rgb565>) {
        let note = self.params.detected_note.load(Ordering::Relaxed);
        let big = MonoTextStyle::new(&SPLEEN_16X32, PLAITS_ACCENT);
        let text = if note == NO_PITCH { "--".to_string() } else { note_name(note) };
        Text::new(&text, Point::new(x + w / 2 - 24, y + h / 2), big).draw(fb).ok();
        Text::new("(autocorrelation)", Point::new(x, y + h - 4), dim).draw(fb).ok();
    }

    /// A pitch-class wheel (C at top, clockwise) -- the root lit
    /// brightest, other scale members dimmer-lit, non-members outline
    /// only. Answers "which keys will be selected for that key/scale"
    /// before you commit to it.
    fn draw_key_panel(&self, fb: &mut FrameBuffer, x: i32, y: i32, w: i32, h: i32, dim: MonoTextStyle<Rgb565>) {
        let root = self.params.root_note.load(Ordering::Relaxed) as i32;
        let scale_idx = self.params.scale_type.load(Ordering::Relaxed) as usize % SCALE_TYPES.len();
        let (scale_name, intervals) = SCALE_TYPES[scale_idx];
        let members: Vec<i32> = intervals.iter().map(|iv| (root + iv).rem_euclid(12)).collect();

        let label_h = 16;
        let cx = x + w / 2;
        let cy = y + (h - label_h) / 2;
        let radius = ((w.min(h - label_h)) / 2 - 14).max(20) as f32;

        for pc in 0..12i32 {
            let angle = (pc as f32 * 30.0 - 90.0).to_radians();
            let px = cx + (radius * angle.cos()) as i32;
            let py = cy + (radius * angle.sin()) as i32;
            let is_root = pc == root;
            let is_member = members.contains(&pc);
            let (color, d) = if is_root {
                (PLAITS_ACCENT, 12)
            } else if is_member {
                (PLAITS_MID, 9)
            } else {
                (PLAITS_FAINT, 6)
            };
            Circle::new(Point::new(px - d / 2, py - d / 2), d as u32)
                .into_styled(PrimitiveStyle::with_fill(color))
                .draw(fb)
                .ok();
            let lx = px + if angle.cos() >= 0.0 { d / 2 + 2 } else { -d - 8 };
            Text::new(ROOT_NAMES[pc as usize], Point::new(lx, py + 4), dim).draw(fb).ok();
        }

        Text::new(&format!("{} {}", ROOT_NAMES[root as usize], scale_name), Point::new(x, y + h - 4), dim)
            .draw(fb)
            .ok();
    }
}

/// Play-surface behaviour (see plaits_play.rs for the pure pieces).
/// Plaits' own pad layers (see play_kit.rs for the shared ones).
const LAYER_NOTES: u8 = 0;
const LAYER_CHORDS: u8 = 1;
/// Indexes into `PlaitsApp::control_sel`.
const C_ENGINE: usize = 8;
/// The firmware choice: the last control, so the 16 pads of the Controls layer and the knob pages are as they were.
const C_FIRMWARE: usize = 16;
/// The Output (MIX / SOLO) choice, after the firmware: reached from the knob pages, the settings list and the menu.
const C_OUTPUT: usize = 17;
const N_CONTROLS: usize = 18;

fn kit_config() -> KitConfig {
    KitConfig {
        app_id: "plaits",
        layers: vec![Layer::Native(LAYER_NOTES, "NOTES"), Layer::Native(LAYER_CHORDS, "CHORDS"), Layer::Controls, Layer::Moments],
        hero: play::HERO_PAGES.to_vec(),
        browse: Some(C_ENGINE),
        // Shown only: Plaits renders its expression in the DSP (`perf`),
        // so the kit doesn't push these controls itself.
        routes: Routes { stick_x: Some(1), stick_y: Some(2), hand_l: Some(0), hand_r: None },
        throws: Vec::new(),
        midi_to_pads: false,
        own_expression: true,
    }
}

impl PlaitsApp {
    /// The Selection a Controls-layer / hero control edits.
    fn control_sel(c: usize) -> Selection {
        const SELS: [Selection; N_CONTROLS] = [
            Selection::Harmonics,
            Selection::Timbre,
            Selection::Morph,
            Selection::Decay,
            Selection::Attack,
            Selection::Sustain,
            Selection::Release,
            Selection::Colour,
            Selection::Engine,
            Selection::Octave,
            Selection::RootNote,
            Selection::ScaleType,
            Selection::VoiceMode,
            Selection::ArpOn,
            Selection::ArpRate,
            Selection::ArpPattern,
            Selection::Firmware,
            Selection::OutputMode,
        ];
        SELS[c % N_CONTROLS]
    }

    /// A control's on-screen label: the engine's own name for
    /// Harmonics/Timbre/Morph (what they really do on this engine).
    fn control_label(&self, c: usize) -> String {
        match c {
            0..=2 | C_FIRMWARE | C_OUTPUT => self.leaf_name(Self::control_sel(c)),
            _ => play::CONTROL_NAMES[c].to_string(),
        }
    }

    /// The atomic behind a continuous control.
    fn knob(&self, c: usize) -> Option<&AtomicF32> {
        let p = &self.params;
        Some(match c {
            0 => &p.harmonics,
            1 => &p.timbre,
            2 => &p.morph,
            3 => &p.decay,
            4 => &p.attack,
            5 => &p.sustain,
            6 => &p.release,
            7 => &p.colour,
            _ => return None,
        })
    }

    fn snapshot(&self) -> Moment {
        let p = &self.params;
        Moment {
            engine: p.engine.load(Ordering::Relaxed),
            firmware: Some(p.firmware.load(Ordering::Relaxed)),
            harmonics: p.harmonics.get(),
            timbre: p.timbre.get(),
            morph: p.morph.get(),
            decay: p.decay.get(),
            attack: p.attack.get(),
            sustain: p.sustain.get(),
            release: p.release.get(),
            colour: p.colour.get(),
            octave: p.octave.load(Ordering::Relaxed),
            root: Some(p.root_note.load(Ordering::Relaxed)),
            scale: Some(p.scale_type.load(Ordering::Relaxed)),
            poly: Some(p.poly_mode.load(Ordering::Relaxed)),
            arp_on: Some(p.arp.enabled.load(Ordering::Relaxed)),
            arp_rate: Some(p.arp.rate_hz.get()),
            arp_pattern: Some(p.arp.pattern.load(Ordering::Relaxed)),
            sevenths: Some(self.expr.sevenths),
        }
    }

    fn recall(&mut self, m: Moment) {
        let p = &self.params;
        // A moment saved on one firmware recalls on it (older moments carry none and keep the current one).
        if let Some(f) = m.firmware {
            p.firmware.store(f.min(FIRMWARES.len() as u32 - 1), Ordering::Relaxed);
        }
        p.engine.store(m.engine % p.table().len() as u32, Ordering::Relaxed);
        p.harmonics.set(m.harmonics);
        p.timbre.set(m.timbre);
        p.morph.set(m.morph);
        p.decay.set(m.decay);
        p.attack.set(m.attack);
        p.sustain.set(m.sustain);
        p.release.set(m.release);
        p.colour.set(m.colour);
        p.octave.store(m.octave, Ordering::Relaxed);
        if let Some(x) = m.root { p.root_note.store(x % 12, Ordering::Relaxed); }
        if let Some(x) = m.scale { p.scale_type.store(x % SCALE_TYPES.len() as u32, Ordering::Relaxed); }
        if let Some(x) = m.poly { p.poly_mode.store(x, Ordering::Relaxed); }
        if let Some(x) = m.arp_on { p.arp.enabled.store(x, Ordering::Relaxed); }
        if let Some(x) = m.arp_rate { p.arp.rate_hz.set(x); }
        if let Some(x) = m.arp_pattern { p.arp.pattern.store(x % ARP_PATTERN_NAMES.len() as u32, Ordering::Relaxed); }
        if let Some(x) = m.sevenths { self.expr.sevenths = x; }
    }

    /// Pads (Notes / Chords layers), MIDI keyboard and the theremin hand
    /// into the voice allocator; expression into the audio thread's offsets.
    fn play_notes(&mut self, input: &Input, native: Option<u8>) {
        let p = Arc::clone(&self.params);
        let mut wanted: Vec<(KeySrc, f32, f32)> = Vec::new();
        let mut arp_held = [false; 16];
        let octave = p.octave.load(Ordering::Relaxed);
        let root = p.root_note.load(Ordering::Relaxed) as i32;
        let scale = p.scale_type.load(Ordering::Relaxed) as usize;

        self.chord_now = None;
        // the wide picture's NOTE key and HOME's picture press one pad of their own
        let touch_pad = self.w_touch_pad();
        for i in 0..16 {
            if !(input.grid[i] || (native.is_some() && touch_pad == Some(i))) {
                continue;
            }
            let rank = pad_rank(i as i32);
            match native {
                Some(LAYER_NOTES) => {
                    wanted.push((KeySrc::Pad(i as u8, 0), p.note_for(rank) as f32, 1.0));
                    arp_held[i] = true;
                }
                Some(LAYER_CHORDS) => {
                    let notes = play::chord_notes(rank, scale, root, BASE_NOTE + octave * 12, self.expr.sevenths);
                    self.chord_now = Some(Self::chord_symbol(&notes));
                    for (j, n) in notes.into_iter().enumerate() {
                        wanted.push((KeySrc::Pad(i as u8, j as u8), n.clamp(NOTE_MIN, NOTE_MAX) as f32, 1.0));
                    }
                }
                _ => {}
            }
        }
        if let (Some(i), None) = (touch_pad, native) {
            wanted.push((KeySrc::Pad(i as u8, 0), p.note_for(pad_rank(i as i32)) as f32, 1.0));
            arp_held[i] = true;
        }
        *p.held.lock().unwrap() = arp_held;

        for (k, &v) in input.midi_keys.0.iter().enumerate() {
            if v > 0 {
                wanted.push((KeySrc::Midi(k as u8), k as f32, v as f32 / 127.0));
            }
        }

        // The right hand as a theremin: plays by itself when nothing else
        // is held, its height setting continuous (unquantised) pitch.
        let hand_r = input.hands[1];
        let hand_playing = self.expr.theremin && self.expr.hand_r == Target::Pitch && hand_r > play::HAND_FLOOR && wanted.is_empty();
        if hand_playing {
            let base = (BASE_NOTE + root + octave * 12) as f32;
            wanted.push((KeySrc::Hand, base + hand_r * self.expr.hand_range as f32, 1.0));
        }
        self.voices.sync(&wanted);

        // Mono stays mono for a MIDI keyboard too (newest note wins, like
        // the real module); only Poly or a chord pad needs several voices.
        let slot_mode = p.poly_mode.load(Ordering::Relaxed) || native == Some(LAYER_CHORDS);
        p.slot_mode.store(slot_mode, Ordering::Relaxed);
        {
            let mut slots = p.slots.lock().unwrap();
            for (dst, src) in slots.iter_mut().zip(self.voices.slots.iter()) {
                *dst = (src.note, src.vel, src.gate);
            }
        }
        // SOLO's voice is the newest key's slot; it stays after release so that note's tail rings out, and a new key
        // moves it (the old tail is then muted). The Chords layer plays several voices on purpose: no restriction.
        if native == Some(LAYER_CHORDS) {
            p.solo_slot.store(u32::MAX, Ordering::Relaxed);
        } else if let Some(i) = self.voices.newest_index() {
            p.solo_slot.store(i as u32, Ordering::Relaxed);
        }
        let newest = self.voices.newest().copied();
        match newest {
            Some(v) => {
                p.note.set(v.note);
                // A new key while another is still down drops the gate for a frame, so
                // Plaits sees a fresh trigger: strike engines (strings, modal, drums)
                // only sound a new note on a rising edge, and a pitch change alone
                // would be silent once the first strike had died away.
                let fresh = self.last_newest.is_some_and(|age| age != v.age);
                self.last_newest = Some(v.age);
                p.gate.store(!fresh, Ordering::Relaxed);
                p.level.set(0.35 + 0.65 * v.vel);
                self.current_index = Some(0);
            }
            None => {
                p.gate.store(false, Ordering::Relaxed);
                self.last_newest = None;
                self.current_index = None;
            }
        }

        // Stick click keeps the bent sound: fold the offset into the knobs,
        // then ignore the stick until it springs back to centre (so letting
        // go doesn't push the sound the other way).
        if input.stick_click && !self.stick_kept {
            let kept = play::perf(&self.expr, &Surfaces { stick: input.stick, ..Default::default() }, [0.0; 2], false);
            for i in 0..4 {
                if let Some(k) = self.knob(i) {
                    k.set((k.get() + kept.offsets[i]).clamp(0.0, 1.0));
                }
            }
            p.colour.set((p.colour.get() + kept.offsets[4]).clamp(0.0, 1.0));
            self.stick_kept = true;
            self.kit.flash("Kept the stick's sound");
        }
        if input.stick[0].abs() < 0.08 && input.stick[1].abs() < 0.08 {
            self.stick_kept = false;
        }
        let stick = if self.stick_kept { [0.0; 2] } else { input.stick };

        // Audio-in envelope follower (only reads the input when routed).
        if self.expr.audio_in != Target::Off {
            if let Some(buf) = self.audio_bus.index_of("Hardware input").and_then(|i| self.audio_bus.get(i)) {
                let level = buf.lock().map(|b| (b.iter().map(|x| x * x).sum::<f32>() / b.len().max(1) as f32).sqrt()).unwrap_or(0.0);
                let target = (level * 4.0).min(1.0);
                self.audio_env += (target - self.audio_env) * if target > self.audio_env { 0.5 } else { 0.08 };
            }
        } else {
            self.audio_env = 0.0;
        }

        let surfaces = Surfaces {
            stick,
            hands: input.hands,
            pitch_bend: input.pitch_bend,
            mod_wheel: input.mod_wheel,
            aftertouch: input.aftertouch,
            audio_env: self.audio_env,
            velocity: newest.map_or(1.0, |v| v.vel),
        };
        let perf = play::perf(&self.expr, &surfaces, [0.0; 2], hand_playing);
        for (dst, v) in p.perf.iter().zip(perf.offsets) {
            dst.set(v);
        }
    }

    /// "Am", "G7", "Bdim": the root's name (no octave) plus the quality of
    /// the notes themselves.
    fn chord_symbol(notes: &[i32]) -> String {
        let name = note_name(notes[0]);
        let pc = name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '-');
        format!("{}{}", pc, play::chord_quality(notes))
    }

    /// The Chords layer's big label: the chord under the fingers, else the
    /// key the pads are in.
    fn chord_title(&self) -> String {
        if let Some(c) = &self.chord_now {
            return c.clone();
        }
        let p = &self.params;
        let scale = SCALE_TYPES[p.scale_type.load(Ordering::Relaxed) as usize % SCALE_TYPES.len()].0;
        format!("{} {}", ROOT_NAMES[p.root_note.load(Ordering::Relaxed) as usize % 12], scale)
    }

    /// Notes actually sounding: in Mono only the newest held note plays.
    fn sounding_names(&self, max: usize) -> Vec<String> {
        if self.params.slot_mode.load(Ordering::Relaxed) {
            self.voices.slots.iter().filter(|s| s.gate).take(max).map(|s| note_name(s.note.round() as i32)).collect()
        } else {
            self.voices.newest().map(|s| note_name(s.note.round() as i32)).into_iter().collect()
        }
    }
}

impl PlayHost for PlaitsApp {
    fn kit_control_count(&self) -> usize {
        N_CONTROLS
    }
    fn kit_label(&self, i: usize) -> String {
        self.control_label(i)
    }
    fn kit_value(&self, i: usize) -> String {
        self.leaf_value(Self::control_sel(i))
    }
    fn kit_norm(&self, i: usize) -> Option<f32> {
        let p = &self.params;
        let frac = |v: u32, n: usize| v as f32 / (n.max(2) - 1) as f32;
        if let Some(k) = self.knob(i) {
            return Some(k.get());
        }
        Some(match i {
            C_ENGINE => frac(p.engine.load(Ordering::Relaxed), p.table().len()),
            C_FIRMWARE => frac(p.firmware.load(Ordering::Relaxed), FIRMWARES.len()),
            C_OUTPUT => p.out_solo.load(Ordering::Relaxed) as u32 as f32,
            9 => (p.octave.load(Ordering::Relaxed) + 4) as f32 / 8.0,
            10 => frac(p.root_note.load(Ordering::Relaxed), 12),
            11 => frac(p.scale_type.load(Ordering::Relaxed), SCALE_TYPES.len()),
            12 => p.poly_mode.load(Ordering::Relaxed) as u32 as f32,
            13 => p.arp.enabled.load(Ordering::Relaxed) as u32 as f32,
            14 => (p.arp.rate_hz.get() - 0.5) / 29.5,
            15 => frac(p.arp.pattern.load(Ordering::Relaxed), ARP_PATTERN_NAMES.len()),
            _ => return None,
        })
    }
    fn kit_stepped(&self, i: usize) -> bool {
        i >= C_ENGINE && i != 14
    }
    fn kit_steps(&self, i: usize) -> usize {
        match i {
            C_ENGINE => self.params.table().len(),
            C_FIRMWARE => FIRMWARES.len(),
            C_OUTPUT => 2,
            9 => 9, // octave -4..=4
            10 => 12,
            11 => SCALE_TYPES.len(),
            12 | 13 => 2,
            15 => ARP_PATTERN_NAMES.len(),
            _ => 0,
        }
    }
    fn kit_edit(&mut self, i: usize, delta: i32) {
        self.edit(Self::control_sel(i), delta);
    }
    fn kit_reset(&mut self, i: usize) {
        self.reset(Self::control_sel(i));
    }
    fn kit_set_norm(&mut self, i: usize, v: f32) {
        let p = &self.params;
        let v = v.clamp(0.0, 1.0);
        let pick = |n: usize| (v * (n.max(2) - 1) as f32).round() as u32;
        if let Some(k) = self.knob(i) {
            k.set(v);
            return;
        }
        match i {
            C_ENGINE => p.engine.store(pick(p.table().len()), Ordering::Relaxed),
            C_FIRMWARE => {
                let firmware = pick(FIRMWARES.len());
                self.set_firmware(firmware);
            }
            C_OUTPUT => p.out_solo.store(v >= 0.5, Ordering::Relaxed),
            9 => p.octave.store((v * 8.0).round() as i32 - 4, Ordering::Relaxed),
            10 => p.root_note.store(pick(12), Ordering::Relaxed),
            11 => p.scale_type.store(pick(SCALE_TYPES.len()), Ordering::Relaxed),
            12 => p.poly_mode.store(v >= 0.5, Ordering::Relaxed),
            13 => p.arp.enabled.store(v >= 0.5, Ordering::Relaxed),
            14 => p.arp.rate_hz.set(0.5 + v * 29.5),
            15 => p.arp.pattern.store(pick(ARP_PATTERN_NAMES.len()), Ordering::Relaxed),
            _ => {}
        }
    }
    /// The same moment format the first play view wrote, so saved
    /// moments carry over.
    fn kit_snapshot(&self) -> serde_json::Value {
        self.snapshot().to_json()
    }
    fn kit_recall(&mut self, v: &serde_json::Value) {
        if let Some(m) = Moment::from_json(v) {
            self.recall(m);
        }
    }
    fn kit_line(&self) -> String {
        let s = self.sounding_names(4);
        let line = if s.is_empty() { "-".to_string() } else { s.join(" ") };
        let pitch = self.params.perf[5].get();
        if pitch.abs() > 0.05 { format!("{line} {pitch:+.1}st") } else { line }
    }
    /// On Chords the D-pad's left/right steps the key's root, and (after
    /// SELECT) its scale -- the chord changes without leaving play.
    fn kit_layer_dials(&self, layer: u8) -> Option<[usize; 2]> {
        (layer == LAYER_CHORDS).then_some([10, 11])
    }
    fn kit_pad_label(&self, layer: u8, pad: usize) -> String {
        let p = &self.params;
        let rank = pad_rank(pad as i32);
        if layer == LAYER_CHORDS {
            let octave = p.octave.load(Ordering::Relaxed);
            let n = play::chord_notes(rank, p.scale_type.load(Ordering::Relaxed) as usize, p.root_note.load(Ordering::Relaxed) as i32, BASE_NOTE + octave * 12, self.expr.sevenths);
            Self::chord_symbol(&n)
        } else {
            note_name(p.note_for(rank))
        }
    }
    fn kit_pad_color(&self, layer: u8, pad: usize, held: bool) -> crate::led_output::PadColor {
        use crate::led_output::PadColor;
        let p = &self.params;
        if held {
            return PadColor::Green;
        }
        if layer == LAYER_CHORDS {
            return PadColor::Yellow;
        }
        let root = p.root_note.load(Ordering::Relaxed) as i32;
        if (p.note_for(pad_rank(pad as i32)) - root).rem_euclid(12) == 0 { PadColor::Blue } else { PadColor::Off }
    }
}

impl App for PlaitsApp {
    fn controller_settings(&self) -> Option<Vec<crate::app::Setting>> {
        Some(
            self.controller_entries()
                .into_iter()
                .map(|(g, sel)| {
                    let group: String = match sel {
                        Selection::ModTarget(slot)
                        | Selection::ModRate(slot)
                        | Selection::ModDepth(slot) => format!("Modulator {}", slot + 1),
                        _ => group_name(g).to_string(),
                    };
                    crate::app::Setting {
                        label: format!("{group} / {}", self.leaf_name(sel)),
                        value: self.leaf_value(sel),
                    }
                })
                .collect(),
        )
    }
    fn controller_adjust(&mut self, index: usize, delta: i32) {
        if let Some((_, sel)) = self.controller_entries().get(index).copied() {
            self.edit(sel, delta);
        }
    }
    fn controller_select(&mut self, index: usize) {
        if let Some((group, sel)) = self.controller_entries().get(index).copied() {
            self.expanded[group] = true;
            self.mod_expanded.fill(true);
            self.list.selected = self
                .visible_rows()
                .iter()
                .position(|r| matches!(r,Row::Leaf(s) if *s==sel))
                .unwrap_or(self.list.selected);
        }
    }

    fn instrument_settings(&self) -> Vec<crate::app::Setting> {
        crate::app::play_kit::settings_of(self)
    }
    fn instance_params(&self) -> Vec<crate::app::Param> {
        crate::app::play_kit::params_of(self)
    }
    fn restore_params(&mut self, saved: &[crate::app::Param]) {
        crate::app::play_kit::restore_in(self, saved)
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        crate::app::play_kit::adjust_in(self, index, delta)
    }
    fn supports_pad_lock(&self) -> bool { true }
    fn play_surface(&self) -> bool { true }
    /// F2 cycles what the 16 pads are: notes, chords, controls, moments.
    fn grid_mode_label(&self) -> Option<&'static str> {
        Some(self.kit.layer_label())
    }
    fn toggle_grid_mode(&mut self) {
        self.kit.next_layer();
    }
    fn play_column(&self) -> Option<crate::app::PlayColumn> {
        if self.kit.menu {
            return None;
        }
        let mut col = self.kit.column(self);
        // Plaits routes expression in its own DSP; show what it really does.
        col.stick_label = format!("{} / {}", self.expr.stick_x.name(), self.expr.stick_y.name());
        col.hand_labels = [self.expr.hand_l.name().to_string(), if self.expr.theremin && self.expr.hand_r == Target::Pitch { "Theremin".into() } else { self.expr.hand_r.name().to_string() }];
        if self.asg.open || self.asg.learning() {
            let values: [String; 6] = std::array::from_fn(|i| match play::SHEET_TARGETS[i].1 {
                Some(c) => self.kit_value(c),
                None => format!("{} st range", self.expr.hand_range),
            });
            let norms: [f32; 6] = std::array::from_fn(|i| play::SHEET_TARGETS[i].1.and_then(|c| self.kit_norm(c)).unwrap_or(0.5));
            col.assign = Some(Box::new(self.asg.view(&self.expr, &values, &norms)));
        }
        Some(col)
    }
    fn assign_own(&self) -> bool {
        true
    }
    /// F3 runs the arpeggiator -- Plaits has no transport of its own.
    fn running(&self) -> Option<bool> {
        Some(self.params.arp.enabled.load(Ordering::Relaxed))
    }
    fn transport_action(&self) -> Option<&'static str> {
        Some(if self.params.arp.enabled.load(Ordering::Relaxed) { "ARP OFF" } else { "ARP" })
    }
    fn toggle_running(&mut self) {
        let on = !self.params.arp.enabled.load(Ordering::Relaxed);
        self.params.arp.enabled.store(on, Ordering::Relaxed);
        self.kit.flash(if on { "Arp on: hold Notes pads" } else { "Arp off" });
    }
    fn grid_led_overlay(&self) -> [crate::led_output::PadColor; 16] {
        self.kit.led_overlay(self)
    }

    fn slint_row_shapes(&self) -> Vec<crate::app::RowShape> {
        crate::app::play_kit::shapes_of_ranged(self, &self.slint_rows(), ROW_RANGES)
    }
    fn setting_shapes(&self) -> Vec<crate::app::RowShape> {
        let rows: Vec<(String, String, bool)> = self.instrument_settings().into_iter().map(|x| (x.label, x.value, false)).collect();
        crate::app::play_kit::shapes_of_ranged(self, &rows, ROW_RANGES)
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        self.display_rows()
    }
    fn slint_scale_info(&self) -> Option<crate::app::music_scales::ScaleInfo> {
        match self.visible_rows().get(self.list.selected) { Some(Row::Leaf(Selection::ScaleType | Selection::RootNote)) => Some(crate::app::music_scales::ScaleInfo::new(self.params.scale_type.load(Ordering::Relaxed) as usize,self.params.root_note.load(Ordering::Relaxed) as i32)), _ => None }
    }
    fn slint_selected(&self) -> usize {
        self.selected_row()
    }
    fn slint_windowed_rows(&mut self, visible: usize) -> (Vec<(String, String, bool)>, usize, bool, bool) {
        self.windowed_rows(visible)
    }

    fn slint_extra(&mut self) -> crate::app::SlintExtra {
        if self.wide_on {
            return match crate::ui_kit::pan::rest_picture(self, 0) {
                Some(e) => crate::app::SlintExtra::Screen(e),
                None => crate::app::SlintExtra::None,
            };
        }
        // Playing: the Rove instrument screen. The menu keeps its own panel.
        if let Some(col) = self.play_column() {
            let (bank, led) = self.engine_bank_and_led();
            let (peak, _rms) = self.level_meters();
            let chords = col.layer == "CHORDS";
            let (kicker, title) = if chords {
                let size = if self.expr.sevenths { "7THS" } else { "TRIADS" };
                (format!("CHORDS \u{B7} {} \u{B7} {}", size, self.engine_name().to_uppercase()), self.chord_title())
            } else {
                (format!("MACRO OSCILLATOR \u{B7} BANK {}", bank + 1), self.engine_name().to_string())
            };
            // Eight engine LEDs, coloured by bank as on the module (engine_leds.rs: yellow, green, red).
            let (engine_leds, engine_lit) = super::engine_leds::plaits_leds(bank * BANK_SIZE + led);
            return crate::app::SlintExtra::Rove(crate::app::RoveExtra {
                graph: 0,
                leds: engine_leds,
                led_active: engine_lit,
                action: "PRESETS".into(),
                grains: Vec::new(),
                curve: Vec::new(),
                curve_hi: [-1.0, -1.0],
                extras: Vec::new(),
                kicker,
                title,
                layer: col.layer,
                trace: crate::app::resample_trace(&self.waveform_samples(), 240),
                tag_left: format!("ENGINE {} / {}", bank * BANK_SIZE + led + 1, self.params.table().len()),
                tag_right: "SCOPE".into(),
                dials: col.dials,
                footer: format!("PITCH {}", self.detected_note_name()),
                level: peak,
                level_text: format!("{:.1} dB", self.params.peak_db.get()),
            ..Default::default()
        });
        }
        // The R1 menu is for functionality only: no visualiser beside it.
        crate::app::SlintExtra::None
    }

    /// Leaving the app lets go of every held note, peek and half-made
    /// moment, so nothing keeps sounding or fires on return.
    fn wide(&self) -> Option<&'static crate::ui_kit::pan::WideSpec> {
        self.wide_on.then_some(&wide::SPEC)
    }
    fn paint_window(&mut self, view_x: i32, _w: i32, _h: i32) -> Vec<u8> {
        self.paint_wide(view_x)
    }
    fn slint_pointer_wide(&mut self, x: f32, y: f32, view_x: f32) -> bool {
        self.pointer_wide(x, y, view_x)
    }
    /// The slide draws its own bar and keeps the platter, so the shell adds no strips or slider and does not pan.
    fn wide_modal(&self) -> bool {
        self.wide_on
    }
    /// The platter turns the lit control (`plaits_wide.rs`); the motor feels the notches of a choice.
    fn platter(&self) -> Option<crate::platter::Motor> {
        self.wide_on.then_some(self.w.motor)
    }
    fn hint(&self) -> String {
        if self.wide_on {
            return "PLATTER TURNS THE LIT VALUE (L1 FINE) - R1 NEXT SCREEN - K1 SCREENS - D-PAD WALKS THE CONTROLS - DOUBLE TAP RESETS".to_string();
        }
        String::new()
    }

    fn on_exit(&mut self) {
        self.w.touch = false;
        let mut kit = std::mem::take(&mut self.kit);
        kit.release_all(self);
        self.kit = kit;
        self.play_notes(&Input::default(), None);
    }

    fn tick(&mut self, input: &Input) {
        let wide_input;
        let input = if self.wide_on {
            wide_input = self.w_tick(input);
            &wide_input
        } else {
            input
        };
        self.layout.poll();
        if !self.asg_ready {
            self.asg_ready = true;
            self.asg = PlaitsAssign::new(!cfg!(test), &mut self.expr);
        }
        let mut kit = std::mem::take(&mut self.kit);
        let step = kit.tick(self, input);
        self.kit = kit;
        // ASSIGN: the sheet's edits and learn go straight into the expression settings (`play::perf` renders them).
        {
            let knobs: [f32; 5] = std::array::from_fn(|i| self.knob(play::SHEET_TARGETS[i].1.unwrap_or(0)).map_or(0.5, |k| k.get()));
            let touched = self.kit.touched().and_then(|c| play::SHEET_TARGETS.iter().position(|t| t.1 == Some(c)));
            self.asg.tick(&mut self.expr, input, knobs, touched);
            if let Some(msg) = self.asg.take_status() {
                self.kit.flash(msg);
            }
        }
        let input = &step.input;
        if step.menu {
            let rows = self.visible_rows();
            self.list.navigate_input(input, rows.len(), self.nav_speed.get() as i32);
            let current = rows.get(self.list.selected).copied();
            if input.knob1_press {
                match current {
                    Some(Row::Group(g)) => self.expanded[g] = true,
                    Some(Row::ModSlot(slot)) => self.mod_expanded[slot] = !self.mod_expanded[slot],
                    _ => {}
                }
            }
            if let Some(Row::Leaf(sel)) = current {
                self.edit(sel, input.knob2);
                if input.knob2_press {
                    self.reset(sel);
                }
            }
        }
        // Notes keep sounding in the menu too: it's for deep edits, not a
        // place where the instrument stops being an instrument.
        self.play_notes(input, step.native);
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        let mut planner = FftPlanner::new();
        let fft = planner.plan_fft_forward(ANALYZER_FFT_SIZE);
        let scratch_len = fft.get_inplace_scratch_len();
        Some(Box::new(PlaitsProcessor {
            params: Arc::clone(&self.params),
            // Every voice carries both firmwares, made now: a switch on the audio thread allocates nothing.
            voice: PlaitsVoice::with_palette(),
            chord_voices: std::array::from_fn(|_| PlaitsVoice::with_palette()),
            poly_voices: std::array::from_fn(|_| PlaitsVoice::with_palette()),
            mod_runtime: std::array::from_fn(|i| ModRuntime::new(i as u32)),
            mono_adsr: AdsrState::default(),
            poly_adsr: [AdsrState::default(); 16],
            poly_norm: 1.0,
            solo_gain: [1.0; 16],
            solo_arp: 0,
            fft,
            history: VecDeque::with_capacity(ANALYZER_FFT_SIZE + 16),
            fft_scratch: vec![Complex::new(0.0, 0.0); scratch_len],
            slots_cache: [(BASE_NOTE as f32, 1.0, false); 16],
            held_cache: [false; 16],
            fft_buf: [Complex::new(0.0, 0.0); ANALYZER_FFT_SIZE],
            // Sized for any block a device asks for, so the audio thread never grows them.
            mono_buf: Vec::with_capacity(8192),
            scratch_buf: Vec::with_capacity(8192),
            extra_buf: Vec::with_capacity(8192),
            perf_smooth: [0.0; 6],
            level_smooth: 1.0,
            jacks: self.params.jacks.clone(),
        }))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        Rectangle::new(Point::new(0, 0), Size::new(WIDTH as u32, HEIGHT as u32))
            .into_styled(PrimitiveStyle::with_fill(PLAITS_BG))
            .draw(fb)
            .ok();

        let title = MonoTextStyle::new(&SPLEEN_16X32, PLAITS_TITLE);
        Text::new("Plaits", Point::new(16, 30), title).draw(fb).ok();

        let accent = MonoTextStyle::new(&SPLEEN_8X16, PLAITS_ACCENT);
        let small_dim = MonoTextStyle::new(&SPLEEN_6X12, PLAITS_DIM);

        if self.current_index.is_some() {
            Text::new(
                &format!("Playing: {}", note_name(self.params.note.get().round() as i32)),
                Point::new(360, 24),
                accent,
            )
            .draw(fb)
            .ok();
        }

        // The roll/content area's bottom edge stops well above the
        // hint line at y=337 (a real gap, not just "less than 340") --
        // it used to end flush at 340, which put the roll strip's
        // bottom ~10px directly under the hint text's ascent, so the
        // hint was rendering right on top of the roll every time it
        // was visible (caught by actually rendering and looking, not
        // by any test -- nothing here measures cross-app text/roll
        // collisions the way the list-vs-panel overlap tests do).
        const ROLL_BOTTOM: i32 = 322;
        // The play column's pad map already shows what's held, so the
        // roll only appears with the menu.
        let roll_visible = self.kit.menu && self.params.roll_visible.load(Ordering::Relaxed);
        let roll_height = self.params.roll_height.load(Ordering::Relaxed);
        let content_bottom = ROLL_BOTTOM - if roll_visible { roll_height + 10 } else { 0 };

        // --- Left: the dropdown menu ---
        let rows = self.visible_rows();
        let display_rows: Vec<(String, String)> = rows
            .iter()
            .map(|row| match row {
                Row::Group(g) => {
                    let arrow = if self.expanded[*g] { "v" } else { ">" };
                    (format!("{arrow} {}", group_name(*g)), self.group_summary(*g))
                }
                Row::ModSlot(slot) => {
                    let arrow = if self.mod_expanded[*slot] { "v" } else { ">" };
                    (format!("  {arrow} {}", MOD_SLOT_NAMES[*slot]), self.mod_slot_summary(*slot))
                }
                Row::Leaf(sel) => {
                    let indent = if matches!(sel, Selection::ModTarget(_) | Selection::ModRate(_) | Selection::ModDepth(_)) {
                        "        "
                    } else {
                        "    "
                    };
                    (format!("{indent}{}", self.leaf_name(*sel)), self.leaf_value(*sel))
                }
            })
            .collect();
        let layout = self.layout.get();
        const MENU_ROW_H: i32 = 24; // taller row to fit ParamList's SPLEEN_8X16 -- see paramlist.rs
        let visible_menu_rows = (((content_bottom - layout.menu_y) / MENU_ROW_H).max(1)) as usize;
        if self.kit.menu {
            self.list.draw_themed(fb, layout.menu_x, layout.menu_y, MENU_ROW_H, visible_menu_rows, &display_rows, PLAITS_BG, PLAITS_DIM, PLAITS_ACCENT);
        } else if let Some(col) = self.play_column() {
            let pal = crate::app::play_kit::draw::Palette { bg: PLAITS_BG, ink: PLAITS_TITLE, accent: PLAITS_ACCENT, dim: PLAITS_DIM, faint: PLAITS_FAINT };
            crate::app::play_kit::draw::column(fb, &col, layout.menu_x, layout.menu_y - 6, layout.panel_x - layout.menu_x - 16, content_bottom - layout.menu_y + 6, pal);
        }

        // --- Right: context-sensitive visualizer -- Plaits' output
        // spectrum by default, or a live view of the ADSR/modulator
        // currently under the cursor (see panel_mode).
        let panel_x = layout.panel_x;
        let panel_y = layout.panel_y;
        let panel_w = layout.panel_w;
        let panel_h = (content_bottom - panel_y).max(20);
        let panel_mode = self.panel_mode(&rows);
        let analyzer_idx = self.params.analyzer_type.load(Ordering::Relaxed) as usize % ANALYZER_TYPE_NAMES.len();
        let panel_title = match panel_mode {
            PanelMode::Analyzer => ANALYZER_TYPE_NAMES[analyzer_idx].to_string(),
            PanelMode::Adsr => "Envelope".to_string(),
            PanelMode::Mod(slot) => MOD_SLOT_NAMES[slot].to_string(),
            PanelMode::Engine => "Model".to_string(),
            PanelMode::Key => "Key".to_string(),
        };
        Text::new(&panel_title, Point::new(panel_x, panel_y - 4), small_dim).draw(fb).ok();
        match panel_mode {
            PanelMode::Analyzer => self.draw_current_analyzer(fb, panel_x, panel_y, panel_w, panel_h, small_dim),
            PanelMode::Adsr => self.draw_adsr_panel(fb, panel_x, panel_y, panel_w, panel_h, small_dim),
            PanelMode::Mod(slot) => self.draw_mod_panel(fb, panel_x, panel_y, panel_w, panel_h, slot, small_dim),
            PanelMode::Engine => self.draw_engine_panel(fb, panel_x, panel_y, panel_w, panel_h, small_dim),
            PanelMode::Key => self.draw_key_panel(fb, panel_x, panel_y, panel_w, panel_h, small_dim),
        }

        // --- Bottom: piano roll, hidable and resizable (both settings
        // live under the "Piano Roll" dropdown group above) ---
        if roll_visible {
            let roll_y = ROLL_BOTTOM - roll_height;
            let held = *self.params.held.lock().unwrap();
            let key_w = 640 / 16;
            for i in 0..16 {
                let note = self.params.note_for(i);
                let is_black = BLACK_KEYS[note.rem_euclid(12) as usize];
                // The strip is drawn in ascending-pitch (rank) order, but
                // `held` is indexed by physical pad -- pad_rank converts.
                let on = held[pad_rank(i) as usize];
                let fill = if on {
                    PLAITS_ACCENT
                } else if is_black {
                    PLAITS_FAINT
                } else {
                    PLAITS_MID
                };
                Rectangle::new(Point::new(i * key_w, roll_y), Size::new((key_w - 1) as u32, roll_height as u32))
                    .into_styled(PrimitiveStyle::with_fill(fill))
                    .draw(fb)
                    .ok();
            }
        }

        let hint = if !self.kit.menu {
            "◀▶ DIAL · L1: PEEK CONTROLS · R1 MENU · STICK-CLICK: KEEP".to_string()
        } else { match rows.get(self.list.selected) {
            Some(Row::Group(_)) | Some(Row::ModSlot(_)) => "up/down: browse   SELECT: expand/collapse".to_string(),
            Some(Row::Leaf(sel)) => format!("left/right: change {}   hold SELECT: reset", self.leaf_name(*sel)),
            None => String::new(),
        } };
        Text::new(&hint, Point::new(16, 337), small_dim).draw(fb).ok();
    }
}

/// Deterministic xorshift32 step, factored out of ModRuntime so it can
/// also seed a modulator's initial state (e.g. Sequencer's pattern)
/// before `Self` exists to call a method on.
fn next_rand_from(rng: &mut u32) -> f32 {
    *rng ^= *rng << 13;
    *rng ^= *rng >> 17;
    *rng ^= *rng << 5;
    (*rng as f32 / u32::MAX as f32) * 2.0 - 1.0
}

struct ModRuntime {
    phase: f32,
    sh_value: f32,
    sh_timer: f32,
    follower: f32,
    drift: f32,
    seq_pattern: [f32; SEQ_STEPS],
    seq_step: usize,
    seq_timer: f32,
    rng: u32,
}

impl ModRuntime {
    fn new(seed: u32) -> Self {
        let mut rng = 0x9E3779B9 ^ (seed.wrapping_mul(0x85EBCA6B) | 1);
        let mut seq_pattern = [0.0; SEQ_STEPS];
        for v in seq_pattern.iter_mut() {
            *v = next_rand_from(&mut rng);
        }
        Self {
            phase: 0.0,
            sh_value: 0.0,
            sh_timer: 0.0,
            follower: 0.0,
            drift: 0.0,
            seq_pattern,
            seq_step: 0,
            seq_timer: 0.0,
            rng,
        }
    }

    fn next_rand(&mut self) -> f32 {
        next_rand_from(&mut self.rng)
    }
}

#[derive(Default, Clone, Copy, PartialEq)]
enum AdsrStage {
    #[default]
    Idle,
    Attack,
    Decay,
    Sustain,
    Release,
}

fn adsr_stage_code(stage: AdsrStage) -> u32 {
    match stage {
        AdsrStage::Idle => 0,
        AdsrStage::Attack => 1,
        AdsrStage::Decay => 2,
        AdsrStage::Sustain => 3,
        AdsrStage::Release => 4,
    }
}

fn adsr_stage_from_code(code: u32) -> AdsrStage {
    match code {
        1 => AdsrStage::Attack,
        2 => AdsrStage::Decay,
        3 => AdsrStage::Sustain,
        4 => AdsrStage::Release,
        _ => AdsrStage::Idle,
    }
}

/// A standard block-rate ADSR, applied as an outer amplitude envelope on
/// top of whatever Plaits' own internal envelope/LPG already does --
/// this is a separate stage, not a replacement for it. One instance
/// drives the mono/chord voices together (they share one gate); Poly
/// mode gives each of the 16 voices its own, since they gate
/// independently.
#[derive(Default, Clone, Copy)]
struct AdsrState {
    stage: AdsrStage,
    level: f32,
    prev_gate: bool,
}

impl AdsrState {
    /// `attack`/`decay`/`release` in seconds, `sustain` a 0..1 level.
    fn step(&mut self, gate: bool, attack: f32, decay: f32, sustain: f32, release: f32, dt: f32) -> f32 {
        if gate && !self.prev_gate {
            self.stage = AdsrStage::Attack;
        } else if !gate && self.prev_gate {
            self.stage = AdsrStage::Release;
        }
        self.prev_gate = gate;

        match self.stage {
            AdsrStage::Idle => self.level = 0.0,
            AdsrStage::Attack => {
                self.level = (self.level + dt / attack.max(0.001)).min(1.0);
                if self.level >= 1.0 {
                    self.stage = AdsrStage::Decay;
                }
            }
            AdsrStage::Decay => {
                self.level = (self.level - dt * (1.0 - sustain) / decay.max(0.001)).max(sustain);
                if self.level <= sustain {
                    self.stage = AdsrStage::Sustain;
                }
            }
            AdsrStage::Sustain => self.level = sustain,
            AdsrStage::Release => {
                self.level = (self.level - dt / release.max(0.001)).max(0.0);
                if self.level <= 0.0 {
                    self.stage = AdsrStage::Idle;
                }
            }
        }
        self.level
    }
}

/// Maps a 0..1 knob value to a musically useful time range.
fn adsr_time(knob_value: f32, max_seconds: f32) -> f32 {
    0.001 + knob_value * max_seconds
}

struct PlaitsProcessor {
    params: Arc<Params>,
    voice: PlaitsVoice,
    chord_voices: [PlaitsVoice; MAX_CHORD_VOICES],
    poly_voices: [PlaitsVoice; 16],
    mod_runtime: [ModRuntime; NUM_MOD_SLOTS],
    mono_adsr: AdsrState,
    poly_adsr: [AdsrState; 16],
    /// Smoothed 1/sqrt(voices sounding): keeps a chord as loud as a single note
    /// without the level jumping as keys come and go.
    poly_norm: f32,
    /// Output SOLO: each poly voice's gain (1 = sounding, 0 = muted), slewed in a few ms so a new key never clicks the
    /// old tail off. All 1.0 in MIX, where nothing touches the signal.
    solo_gain: [f32; 16],
    /// SOLO with the arp: the pad of the step that last played.
    solo_arp: usize,
    fft: Arc<dyn Fft<f32>>,
    history: VecDeque<f32>,
    // Reused block-to-block instead of being allocated fresh every call
    // -- a `vec![...]` (or `.collect()`) inside the audio callback is a
    // classic source of the jitter/glitches heard once enough of these
    // piled up (9 modulators, poly voices, chord voices, FFT analysis,
    // all added incrementally without revisiting this).
    fft_buf: [Complex<f32>; ANALYZER_FFT_SIZE],
    mono_buf: Vec<f32>,
    scratch_buf: Vec<f32>,
    /// The FFT's scratch space (`process_with_scratch`; `process` allocates one every call).
    fft_scratch: Vec<Complex<f32>>,
    /// The last slots / held keys read, kept when the UI holds the lock for that block.
    slots_cache: [(f32, f32, bool); 16],
    held_cache: [bool; 16],
    extra_buf: Vec<f32>,
    /// Block-smoothed copies of `Params::perf`/`level` -- `tick` writes
    /// them at frame rate (~60 Hz), and stepping a timbre or level that
    /// coarsely is audible as zipper noise.
    perf_smooth: [f32; 6],
    level_smooth: f32,
    /// V/Oct, Trig and Level (this thread's copy: it holds the gate and gain state).
    jacks: crate::modbus::ModuleJacks,
}

/// Time constant for the expression smoothing above: short enough that
/// a stick flick still feels immediate, long enough to hide 60 Hz steps.
const PERF_SMOOTH_S: f32 = 0.015;

impl PlaitsProcessor {
    /// Everything here needs the FFT window full, hence the early
    /// return -- spectrum, oscilloscope snapshot, and pitch detection
    /// all read from the same ANALYZER_FFT_SIZE-sample window. Peak/RMS
    /// (see `process`) don't wait on this since they only need the
    /// current block.
    fn analyze(&mut self, sample_rate: f32) {
        if self.history.len() < ANALYZER_FFT_SIZE {
            return;
        }
        for (i, s) in self.history.iter().enumerate() {
            let w = 0.5 - 0.5 * (TAU * i as f32 / (ANALYZER_FFT_SIZE - 1) as f32).cos();
            self.fft_buf[i] = Complex::new(*s * w, 0.0);
        }
        self.fft.process_with_scratch(&mut self.fft_buf, &mut self.fft_scratch);

        let bins_per_bar = (ANALYZER_FFT_SIZE / 2) / ANALYZER_BARS;
        if let Ok(mut bars) = self.params.spectrum.try_lock() {
        for (bar, group) in bars.iter_mut().zip(self.fft_buf[..ANALYZER_FFT_SIZE / 2].chunks(bins_per_bar.max(1))) {
            let mag = group.iter().map(|c| c.norm()).fold(0.0f32, f32::max);
            *bar = (20.0 * (mag / ANALYZER_FFT_SIZE as f32 + 1e-9).log10()).clamp(MIN_DB, MAX_DB);
        }
        }

        if let Ok(mut wf) = self.params.waveform.try_lock() {
            for (i, s) in self.history.iter().enumerate() {
                wf[i] = *s;
            }
        }

        // Autocorrelation pitch detection over the same window --
        // `make_contiguous` rearranges the VecDeque's existing storage
        // in place rather than collecting a fresh Vec, so this stays
        // allocation-free on the audio thread.
        let samples = self.history.make_contiguous();
        let energy: f32 = samples.iter().map(|s| s * s).sum();
        let min_lag = (sample_rate / 2000.0).max(2.0) as usize;
        let max_lag = ((sample_rate / 40.0) as usize).min(samples.len() - 1);
        let mut best_lag = 0;
        let mut best_corr = 0.0f32;
        if max_lag > min_lag {
            for lag in min_lag..max_lag {
                let mut corr = 0.0;
                for i in 0..(samples.len() - lag) {
                    corr += samples[i] * samples[i + lag];
                }
                if corr > best_corr {
                    best_corr = corr;
                    best_lag = lag;
                }
            }
        }
        if best_lag > 0 && energy > 1e-6 && best_corr / energy > 0.35 {
            let freq = sample_rate / best_lag as f32;
            let note = (12.0 * (freq / 440.0).log2() + 69.0).round() as i32;
            self.params.detected_note.store(note, Ordering::Relaxed);
        } else {
            self.params.detected_note.store(NO_PITCH, Ordering::Relaxed);
        }
    }
}

impl AudioProcessor for PlaitsProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        // The engine CV: a full 0..1 sweeps every engine, as the module's own engine input does.
        // The firmware is the one the menu chose; the engine table is its own (a Palette index is a Palette engine).
        let firmware = self.params.firmware.load(Ordering::Relaxed) as usize;
        let engines = engine_table(firmware).len() as i32;
        let engine = (self.params.engine.load(Ordering::Relaxed) as i32 + (self.params.ext_engine.get() * (engines as f32 - 1.0)).round() as i32).rem_euclid(engines);
        let harmonics_base = self.params.harmonics.get();
        let timbre_base = self.params.timbre.get();
        let morph_base = self.params.morph.get();
        let decay_base = self.params.decay.get();
        let poly = self.params.poly_mode.load(Ordering::Relaxed);
        let chord_mode = self.params.chord_mode.load(Ordering::Relaxed);
        let chord_type = self.params.chord_type.load(Ordering::Relaxed) as usize % CHORD_TYPES.len();

        let frames = buffer.len() / channels;
        let frames_f = frames as f32;
        let slot_mode = self.params.slot_mode.load(Ordering::Relaxed);
        if let Ok(g) = self.params.slots.try_lock() {
            self.slots_cache = *g;
        }
        let mut slots = self.slots_cache;
        // The Trig jack gates the voice like a held key: in the slot modes (chords, poly) it takes
        // the first slot when no key is down, playing the last note.
        self.jacks.poll_trig();
        if self.jacks.gate() && !slots.iter().any(|s| s.2) {
            slots[0] = (if self.jacks.voct_patched() { 60.0 } else { self.params.note.get() }, 1.0, true);
        }

        let k = 1.0 - (-frames_f / sample_rate / PERF_SMOOTH_S).exp();
        for (sm, target) in self.perf_smooth.iter_mut().zip(self.params.perf.iter()) {
            *sm += (target.get() - *sm) * k;
        }
        self.level_smooth += (self.params.level.get() - self.level_smooth) * k;
        let [perf_h, perf_t, perf_m, perf_d, perf_colour, perf_pitch] = self.perf_smooth;
        let lpg_colour = (self.params.colour.get() + perf_colour + self.params.ext_colour.get()).clamp(0.0, 1.0);

        // Real arpeggiator step -- sample-block-accurate (this is the
        // real-time thread), so it's stepped here rather than in
        // `tick`. Held pads are converted to pitch-rank order first
        // (see `pad_rank`) so Up/Down walk ascending/descending pitch,
        // not raw physical pad index.
        if let Ok(g) = self.params.held.try_lock() {
            self.held_cache = *g;
        }
        let held_raw = self.held_cache;
        let held_by_rank: [bool; 16] = std::array::from_fn(|r| held_raw[pad_rank(r as i32) as usize]);
        let arp_rank = self.params.arp.step(&held_by_rank, frames_f / sample_rate);

        // Mono: when the arp is on and something is held, it overrides
        // the last-pressed-wins note/gate `tick` already set; disabled
        // (or nothing held), behavior is unchanged.
        let (note, trigger) = if let Some(r) = arp_rank {
            (self.params.note_for(r as i32) as f32, true)
        } else {
            (self.params.note.get(), self.params.gate.load(Ordering::Relaxed))
        };
        // The Trig jack gates the mono voice alongside the keys; V/Oct and FM move its pitch.
        let keyed = trigger;
        let trigger = trigger || self.jacks.gate();
        // With a V/Oct cable and no key down, the Trig voice plays middle C + the CV (what a
        // Pads or keyboard CV means), not the last stored note + the CV.
        let note = if !keyed && self.jacks.gate() && self.jacks.voct_patched() { 60.0 } else { note };
        let jack_pitch = self.jacks.semitones() + self.params.ext_fm.get() * 12.0;
        // Poly: when the arp is on, only the current step's pad gates
        // -- a chord's worth of held pads becomes a rolling arpeggio
        // instead of all sounding at once; disabled, every held pad
        // still gates simultaneously (unchanged chord behavior).
        let effective_held: [bool; 16] = match arp_rank {
            Some(r) => {
                let idx = pad_rank(r as i32) as usize;
                std::array::from_fn(|i| i == idx)
            }
            None => held_raw,
        };

        let mut offsets = [0.0f32; 4]; // harmonics, timbre, morph, decay
        // Poly with the arp running walks the held pads; otherwise the
        // voice slots (pads, chords, MIDI, the hand) are what's playing.
        let arp_poly = poly && arp_rank.is_some();
        let use_slots = (poly || slot_mode) && !arp_poly;
        let any_gate = if arp_poly {
            effective_held.iter().any(|h| *h)
        } else if use_slots {
            slots.iter().any(|v| v.2)
        } else {
            trigger
        };
        // A modulator's target can be another modulator's Rate (see
        // rate_target_slot/target_name) -- snapshot every slot's output
        // from *last* block before this block overwrites any of them, so
        // the rate-modulation pass below uses a consistent set of values
        // regardless of which slot in the main loop runs first.
        let prev_values: [f32; NUM_MOD_SLOTS] = std::array::from_fn(|i| self.params.mod_value[i].get());
        let mut rate_octaves = [0.0f32; NUM_MOD_SLOTS];
        for j in 0..NUM_MOD_SLOTS {
            let target = self.params.mod_target[j].load(Ordering::Relaxed);
            if let Some(k) = rate_target_slot(target) {
                let depth = self.params.mod_depth[j].get();
                rate_octaves[k] += depth * prev_values[j] * RATE_MOD_OCTAVES;
            }
        }

        // Every modulator runs (and records history for its panel) even
        // when its target is "Off", so you can preview one before
        // wiring it up.
        for slot in 0..NUM_MOD_SLOTS {
            let base_rate = self.params.mod_rate[slot].get().max(0.01);
            // Rate modulation is multiplicative (octaves), not a flat Hz
            // offset -- rates span a ~400x range, so a fixed +/- offset
            // would be meaningless at the low end and huge at the high
            // end. Self-targeting (a slot modulating its own Rate) is
            // allowed on purpose -- a self-FM/chaos patch, not a bug.
            let rate = (base_rate * rate_octaves[slot].exp2()).clamp(0.05, 20.0);
            let depth = self.params.mod_depth[slot].get();
            let rt = &mut self.mod_runtime[slot];
            let value = match MOD_SLOT_KINDS[slot] {
                ModKind::Lfo => {
                    rt.phase = (rt.phase + rate * frames_f / sample_rate).fract();
                    (rt.phase * TAU).sin()
                }
                ModKind::Ramp => {
                    rt.phase = (rt.phase + rate * frames_f / sample_rate).fract();
                    rt.phase * 2.0 - 1.0
                }
                ModKind::SampleHold => {
                    rt.sh_timer -= frames_f / sample_rate;
                    if rt.sh_timer <= 0.0 {
                        rt.sh_value = rt.next_rand();
                        rt.sh_timer = 1.0 / rate;
                    }
                    rt.sh_value
                }
                ModKind::Sequencer => {
                    rt.seq_timer -= frames_f / sample_rate;
                    if rt.seq_timer <= 0.0 {
                        rt.seq_step = (rt.seq_step + 1) % SEQ_STEPS;
                        rt.seq_timer = 1.0 / rate;
                    }
                    rt.seq_pattern[rt.seq_step]
                }
                ModKind::EnvFollower => {
                    let target_level = if any_gate { 1.0 } else { 0.0 };
                    let coef = 1.0 - (-frames_f / sample_rate / (1.0 / rate)).exp();
                    rt.follower += (target_level - rt.follower) * coef;
                    rt.follower
                }
                ModKind::Drift => {
                    rt.drift += rt.next_rand() * rate * (frames_f / sample_rate) * 0.5;
                    rt.drift = rt.drift.clamp(-1.0, 1.0);
                    rt.drift
                }
            };

            self.params.mod_value[slot].set(value);
            if let Ok(mut hist) = self.params.mod_history[slot].try_lock() {
                if hist.len() >= MOD_HISTORY_LEN {
                    hist.pop_front();
                }
                hist.push_back(value);
            }

            let target = self.params.mod_target[slot].load(Ordering::Relaxed);
            if let Some(t) = target_slot(target) {
                offsets[t] += depth * value;
            }
        }
        // External modulation (see modbus.rs) stacks on top of the 9
        // internal modulators the same way -- just another offset.
        // Play-surface expression (stick, hands, MIDI wheels...) is one
        // more offset on top, like a CV patched into the real module.
        let harmonics = (harmonics_base + offsets[0] + self.params.ext_harmonics.get() + perf_h).clamp(0.0, 1.0);
        let timbre = (timbre_base + offsets[1] + self.params.ext_timbre.get() + perf_t).clamp(0.0, 1.0);
        let morph = (morph_base + offsets[2] + self.params.ext_morph.get() + perf_m).clamp(0.0, 1.0);
        let decay = (decay_base + offsets[3] + self.params.ext_decay.get() + perf_d).clamp(0.0, 1.0);

        // Outer ADSR (see AdsrState) -- block-rate, applied on top of
        // whatever Plaits' own internal envelope already did.
        let attack_s = adsr_time(self.params.attack.get(), 1.0);
        let decay_s = adsr_time(decay, 2.0);
        let sustain_level = self.params.sustain.get();
        let release_s = adsr_time(self.params.release.get(), 2.0);
        let dt = frames_f / sample_rate;

        // Synth mode holds each voice's low-pass gate open while its note (or its
        // release tail) is alive; 0.48 is the level that gives the engines the same
        // strike strength they get when unpatched (Plaits' compressed level 0.8).
        let synth = self.params.env_mode.load(Ordering::Relaxed) == 0;
        let held = |alive: bool| if synth { Some(if alive { 0.48 } else { 0.0 }) } else { None };
        // A change of firmware starts an equal-power cross-fade in every voice (plaits_ffi.rs); a voice already fading waits for it.
        self.voice.set_firmware(firmware);
        for v in self.chord_voices.iter_mut().chain(self.poly_voices.iter_mut()) {
            v.set_firmware(firmware);
        }
        let make_params = |note: f32, gate: bool| PlaitsParams {
            engine,
            note: (note + perf_pitch + jack_pitch).clamp(NOTE_MIN as f32, NOTE_MAX as f32),
            harmonics,
            timbre,
            morph,
            decay,
            lpg_colour,
            trigger: gate,
        };

        // Reused block-to-block (see the PlaitsProcessor field comments)
        // instead of a fresh `vec![0.0; frames]` every call -- `resize`
        // is a no-op once capacity settles, since `frames` is constant
        // for a given device stream.
        self.mono_buf.clear();
        self.mono_buf.resize(frames, 0.0);

        if arp_poly || use_slots {
            self.scratch_buf.clear();
            self.scratch_buf.resize(frames, 0.0);
            let mut active = 0u32;
            // Output SOLO: the one voice that may speak (the newest key's slot, or the arp's current pad).
            let solo = self.params.out_solo.load(Ordering::Relaxed);
            if let Some(r) = arp_rank.filter(|_| arp_poly) {
                self.solo_arp = pad_rank(r as i32) as usize;
            }
            let solo_slot = self.params.solo_slot.load(Ordering::Relaxed);
            let solo_arp = self.solo_arp;
            let solo_keep = |i: usize| if arp_poly { i == solo_arp } else { solo_slot == u32::MAX || i == solo_slot as usize };
            let solo_step = dt / 0.008;
            for (i, voice) in self.poly_voices.iter_mut().enumerate() {
                let (poly_note, gate, gain) = if arp_poly {
                    (self.params.note_for(pad_rank(i as i32)) as f32, effective_held[i], 1.0)
                } else {
                    // Velocity scales level but never to silence: a soft
                    // key should still be heard (same curve as mono).
                    let (n, vel, g) = slots[i];
                    (n, g, 0.35 + 0.65 * vel)
                };
                let keep = !solo || solo_keep(i);
                if gate && keep {
                    active += 1;
                }
                voice.held_level = held(gate || self.poly_adsr[i].stage != AdsrStage::Idle);
                voice.render(&mut self.scratch_buf, sample_rate, &make_params(poly_note, gate));
                let env = self.poly_adsr[i].step(gate, attack_s, decay_s, sustain_level, release_s, dt) * gain;
                let g0 = self.solo_gain[i];
                if g0 == 1.0 && keep {
                    // MIX (and SOLO's own voice): the signal exactly as it always was.
                    for (m, s) in self.mono_buf.iter_mut().zip(self.scratch_buf.iter()) {
                        *m += *s * env;
                    }
                } else {
                    // A voice SOLO is silencing (or bringing back): a short linear slew across the block.
                    let g1 = if keep { (g0 + solo_step).min(1.0) } else { (g0 - solo_step).max(0.0) };
                    self.solo_gain[i] = g1;
                    let n = self.scratch_buf.len().max(1) as f32;
                    for (k, (m, s)) in self.mono_buf.iter_mut().zip(self.scratch_buf.iter()).enumerate() {
                        *m += *s * env * (g0 + (g1 - g0) * (k + 1) as f32 / n);
                    }
                }
            }
            let target = 1.0 / (active.max(1) as f32).sqrt();
            let k = 1.0 - (-dt / 0.06).exp();
            self.poly_norm += (target - self.poly_norm) * k;
            for m in self.mono_buf.iter_mut() {
                *m *= self.poly_norm;
            }
            // Poly mode has 16 independent envelopes -- the panel can
            // only show one, so voice 0 stands in as a representative.
            self.params.env_level.set(self.poly_adsr[0].level);
            self.params.env_stage.store(adsr_stage_code(self.poly_adsr[0].stage), Ordering::Relaxed);
        } else {
            let mono_alive = trigger || self.mono_adsr.stage != AdsrStage::Idle;
            self.voice.held_level = held(mono_alive);
            self.voice.render(&mut self.mono_buf, sample_rate, &make_params(note, trigger));

            if chord_mode && !self.params.out_solo.load(Ordering::Relaxed) {
                let intervals = CHORD_TYPES[chord_type].1;
                self.extra_buf.clear();
                self.extra_buf.resize(frames, 0.0);
                let mut voice_count = 1;
                for (voice, interval) in self.chord_voices.iter_mut().zip(intervals) {
                    voice.held_level = held(mono_alive);
                    voice.render(&mut self.extra_buf, sample_rate, &make_params(note + *interval as f32, trigger));
                    for (m, e) in self.mono_buf.iter_mut().zip(self.extra_buf.iter()) {
                        *m += *e;
                    }
                    voice_count += 1;
                }
                for m in self.mono_buf.iter_mut() {
                    *m /= voice_count as f32;
                }
            }

            // Chord voices share the root's gate, so one envelope
            // instance covers the whole mixed chord correctly.
            let env = self.mono_adsr.step(trigger, attack_s, decay_s, sustain_level, release_s, dt);
            self.params.env_level.set(env);
            self.params.env_stage.store(adsr_stage_code(self.mono_adsr.stage), Ordering::Relaxed);
            let gain = env * self.level_smooth;
            for m in self.mono_buf.iter_mut() {
                *m *= gain;
            }
        }

        // Level jack: amplitude CV for an envelope or LFO (unpatched = full), before the bus tap.
        self.jacks.apply_level(&mut self.mono_buf, 1);

        let mut peak = 0.0f32;
        let mut sum_sq = 0.0f32;
        for s in &self.mono_buf {
            peak = peak.max(s.abs());
            sum_sq += s * s;
            self.history.push_back(*s);
            if self.history.len() > ANALYZER_FFT_SIZE {
                self.history.pop_front();
            }
        }
        let rms = (sum_sq / self.mono_buf.len().max(1) as f32).sqrt();
        self.params.peak_db.set((20.0 * (peak + 1e-9).log10()).clamp(MIN_DB, MAX_DB));
        self.params.rms_db.set((20.0 * (rms + 1e-9).log10()).clamp(MIN_DB, MAX_DB));
        self.analyze(sample_rate);

        if let Ok(mut bus_out) = self.params.bus_out.try_lock() {
            bus_out.clear();
            bus_out.extend_from_slice(&self.mono_buf);
        }

        // The Mixer app's channel fader for this app -- applied only
        // to what reaches the device, not to `bus_out` above, so
        // another app tapping this one via audio_bus.rs hears the
        // pre-fader signal regardless of where the Mixer fader sits.
        let mix_level = (self.params.mix_level.get() + self.params.ext_mix_level.get()).clamp(0.0, 2.0);
        for (frame, sample) in buffer.chunks_mut(channels).zip(self.mono_buf.iter()) {
            for out in frame.iter_mut() {
                *out = *sample * mix_level;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> PlaitsApp {
        PlaitsApp::new(
            Arc::new(AtomicF32::new(0.1)),
            Arc::new(AtomicF32::new(1.0)),
            Arc::new(ModBus::new()),
            Arc::new(AudioBus::new()),
            Arc::new(MixerBus::new()),
        )
    }

    /// Renders `blocks` x 512 frames and returns the last block's peak.
    fn render(p: &mut Box<dyn AudioProcessor>, blocks: usize) -> f32 {
        let mut buf = vec![0.0f32; 512];
        let mut peak = 0.0f32;
        for _ in 0..blocks {
            p.process(&mut buf, 1, 48_000.0);
            peak = buf.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        }
        peak
    }

    /// Physical pad for pitch rank 0 (bottom-left).
    const LOWEST_PAD: usize = 12;

    fn pad(i: usize) -> Input {
        Input { grid: std::array::from_fn(|k| k == i), ..Default::default() }
    }

    #[test]
    fn opens_on_the_play_view_and_a_pad_plays_then_releases() {
        let mut a = app();
        let mut proc = a.audio_processor().unwrap();
        assert!(a.play_column().is_some(), "play view must be the default");
        a.tick(&pad(LOWEST_PAD));
        assert_eq!(a.params.note.get(), a.params.note_for(0) as f32);
        assert!(render(&mut proc, 20) > 0.01, "a held pad must sound");
        a.tick(&Input::default());
        assert!(render(&mut proc, 400) < 0.001, "releasing must decay to silence");
    }

    fn pads(list: &[usize]) -> Input {
        Input { grid: std::array::from_fn(|k| list.contains(&k)), ..Default::default() }
    }

    /// A held note sustains like a normal synth's; Pluck is the module's own strike
    /// that dies away by itself even with the key down.
    #[test]
    fn synth_mode_sustains_a_held_note_and_pluck_mode_lets_it_die() {
        let level_after_hold = |env_mode: u32| {
            let mut a = app();
            let mut proc = a.audio_processor().unwrap();
            a.params.env_mode.store(env_mode, Ordering::Relaxed);
            a.tick(&pad(LOWEST_PAD));
            render(&mut proc, 400) // four seconds later, key still down
        };
        let synth = level_after_hold(0);
        let pluck = level_after_hold(1);
        assert!(synth > 0.05, "a held note keeps sounding in Synth mode: {synth}");
        assert!(pluck < synth * 0.3, "Pluck lets it ring out: {pluck} vs {synth}");
    }

    /// A chord is about as loud as a single note, and it is steady.
    #[test]
    fn a_chord_is_not_much_louder_than_one_note() {
        let peak_of = |keys: &[usize]| {
            let mut a = app();
            let mut proc = a.audio_processor().unwrap();
            a.tick(&pads(keys));
            render(&mut proc, 30);
            let mut worst = 0.0f32;
            for _ in 0..20 {
                worst = worst.max(render(&mut proc, 5));
            }
            worst
        };
        let one = peak_of(&[LOWEST_PAD]);
        let four = peak_of(&[LOWEST_PAD, LOWEST_PAD + 1, LOWEST_PAD + 2, LOWEST_PAD + 3]);
        assert!(one > 0.05 && four > 0.05);
        assert!(four < one * 2.2, "four notes aren't four times louder: {one} -> {four}");
    }

    /// In Mono a second key pressed while the first is down must sound: Plaits only
    /// strikes on a rising trigger, so the gate is dropped for a frame.
    #[test]
    fn a_new_key_over_a_held_one_sounds_in_mono_pluck() {
        let mut a = app();
        let mut proc = a.audio_processor().unwrap();
        a.params.poly_mode.store(false, Ordering::Relaxed);
        a.params.env_mode.store(1, Ordering::Relaxed);
        a.tick(&pad(LOWEST_PAD));
        render(&mut proc, 400); // the first strike has died away
        a.tick(&pads(&[LOWEST_PAD, LOWEST_PAD + 2]));
        let dip = render(&mut proc, 3);
        let _ = dip;
        a.tick(&pads(&[LOWEST_PAD, LOWEST_PAD + 2]));
        assert!(render(&mut proc, 20) > 0.01, "the new note is struck");
    }

    #[test]
    fn r1_toggles_the_menu_and_notes_keep_playing_there() {
        let mut a = app();
        let mut proc = a.audio_processor().unwrap();
        a.tick(&Input { shoulder_press: [false, true], ..Default::default() });
        assert!(a.play_column().is_none(), "R1 shows the menu");
        a.tick(&pad(LOWEST_PAD));
        assert!(render(&mut proc, 20) > 0.01, "the menu must not mute the pads");
        a.tick(&Input { shoulder_press: [false, true], ..Default::default() });
        assert!(a.play_column().is_some());
    }

    #[test]
    fn f2_cycles_layers_and_a_chord_pad_sounds_three_voices() {
        let mut a = app();
        let mut proc = a.audio_processor().unwrap();
        assert_eq!(a.grid_mode_label(), Some("NOTES"));
        a.toggle_grid_mode();
        assert_eq!(a.grid_mode_label(), Some("CHORDS"));
        a.tick(&pad(LOWEST_PAD));
        assert_eq!(a.voices.sounding(), 3, "a triad on the pad");
        assert!(a.params.slot_mode.load(Ordering::Relaxed), "chords render polyphonically even in Mono");
        let gated = a.params.slots.lock().unwrap().iter().filter(|s| s.2).count();
        assert_eq!(gated, 3);
        assert!(render(&mut proc, 20) > 0.01);
        for _ in 0..3 {
            a.toggle_grid_mode();
        }
        assert_eq!(a.grid_mode_label(), Some("NOTES"), "four layers then back round");
    }

    #[test]
    fn l1_held_turns_the_pads_into_controls_without_playing() {
        let mut a = app();
        let mut i = pad(1); // top row: rank 13
        i.shoulders = [true, false];
        a.tick(&i);
        assert_eq!(a.voices.sounding(), 0, "L1 peek must not play notes");
        assert_eq!(a.kit.focused, pad_rank(1) as usize);
        a.tick(&Input::default());
        assert_eq!(a.grid_mode_label(), Some("NOTES"), "letting go of L1 returns to the real layer");
    }

    #[test]
    fn midi_keys_play_their_own_pitch_with_velocity() {
        let mut a = app();
        let mut proc = a.audio_processor().unwrap();
        let mut keys = crate::app::MidiKeys::default();
        keys.0[67] = 40;
        a.tick(&Input { midi_keys: keys, ..Default::default() });
        assert_eq!(a.params.note.get(), 67.0, "MIDI note numbers map 1:1 onto Plaits' note units");
        let soft = a.params.level.get();
        assert!((soft - (0.35 + 0.65 * 40.0 / 127.0)).abs() < 1e-4);
        let soft_peak = render(&mut proc, 30);
        keys.0[67] = 127;
        a.tick(&Input::default());
        render(&mut proc, 300);
        a.tick(&Input { midi_keys: keys, ..Default::default() });
        let loud_peak = render(&mut proc, 30);
        assert!(loud_peak > soft_peak, "harder keys must be louder ({soft_peak} vs {loud_peak})");
    }

    #[test]
    fn the_right_hand_is_a_theremin() {
        let mut a = app();
        let mut proc = a.audio_processor().unwrap();
        a.tick(&Input { hands: [0.0, 0.5], ..Default::default() });
        assert_eq!(a.voices.sounding(), 1, "the hand plays on its own");
        let base = (BASE_NOTE + a.params.root_note.load(Ordering::Relaxed) as i32) as f32;
        assert!((a.params.note.get() - (base + 6.0)).abs() < 1e-4, "half height = half the 12-semitone range");
        assert!(render(&mut proc, 20) > 0.01);
        a.tick(&Input { hands: [0.0, 0.75], ..Default::default() });
        assert!((a.params.note.get() - (base + 9.0)).abs() < 1e-4, "continuous, unquantised pitch");
        a.tick(&Input::default());
        assert_eq!(a.voices.sounding(), 0);
    }

    #[test]
    fn the_stick_bends_the_sound_the_audio_thread_renders() {
        let mut held = app();
        let mut bent = app();
        let mut p1 = held.audio_processor().unwrap();
        let mut p2 = bent.audio_processor().unwrap();
        held.tick(&pad(LOWEST_PAD));
        bent.tick(&Input { stick: [1.0, 0.0], ..pad(LOWEST_PAD) });
        assert!((bent.params.perf[1].get() - 0.5).abs() < 1e-4, "full right = +0.5 Timbre");
        assert_eq!(bent.params.timbre.get(), 0.5, "expression never overwrites the knob");
        let (mut b1, mut b2) = (vec![0.0f32; 512], vec![0.0f32; 512]);
        for _ in 0..30 {
            p1.process(&mut b1, 1, 48_000.0);
            p2.process(&mut b2, 1, 48_000.0);
        }
        let diff: f32 = b1.iter().zip(&b2).map(|(x, y)| (x - y).abs()).sum();
        assert!(diff > 1.0, "the bend must reach the real engine (diff {diff})");

        // A click keeps the bent sound: folded into the knob, offset gone.
        bent.tick(&Input { stick: [1.0, 0.0], stick_click: true, ..pad(LOWEST_PAD) });
        assert!((bent.params.timbre.get() - 1.0).abs() < 1e-4);
        assert!(bent.params.perf[1].get().abs() < 1e-4);
    }

    #[test]
    fn moments_hold_to_store_and_tap_to_recall() {
        let mut a = app();
        for _ in 0..3 {
            a.toggle_grid_mode();
        }
        assert_eq!(a.grid_mode_label(), Some("MOMENTS"));
        a.params.timbre.set(0.9);
        a.params.engine.store(13, Ordering::Relaxed);
        a.tick(&pad(LOWEST_PAD));
        std::thread::sleep(std::time::Duration::from_secs_f32(crate::app::play_kit::STORE_HOLD_S + 0.05));
        a.tick(&pad(LOWEST_PAD));
        a.tick(&Input::default());
        assert!(a.kit.moment(0).is_some(), "holding stores");
        assert_eq!(a.voices.sounding(), 0, "the Moments layer never plays notes");

        a.params.timbre.set(0.1);
        a.params.engine.store(2, Ordering::Relaxed);
        a.tick(&pad(LOWEST_PAD));
        a.tick(&Input::default());
        assert_eq!(a.params.timbre.get(), 0.9, "a tap recalls");
        assert_eq!(a.params.engine.load(Ordering::Relaxed), 13);
    }

    /// Both screens draw without panicking while things are sounding;
    /// PORTAMAX_DUMP_FB=dir also writes them out as PNGs to look at.
    #[test]
    fn both_views_draw() {
        let mut a = app();
        let mut proc = a.audio_processor().unwrap();
        let mut keys = crate::app::MidiKeys::default();
        keys.0[64] = 100;
        a.tick(&Input { stick: [0.4, -0.3], hands: [0.6, 0.0], midi_keys: keys, ..pad(LOWEST_PAD) });
        render(&mut proc, 10);
        for (name, menu) in [("plaits-play", false), ("plaits-menu", true)] {
            a.kit.menu = menu;
            let mut fb = FrameBuffer::new();
            a.draw(&mut fb);
            assert!(fb.buffer().iter().any(|&p| p != fb.buffer()[0]), "{name} must draw something");
            if let Ok(dir) = std::env::var("PORTAMAX_DUMP_FB") {
                let file = std::fs::File::create(format!("{dir}/{name}.png")).unwrap();
                let mut enc = png::Encoder::new(std::io::BufWriter::new(file), WIDTH as u32, HEIGHT as u32);
                enc.set_color(png::ColorType::Rgb);
                let rgb: Vec<u8> = fb.buffer().iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
                enc.write_header().unwrap().write_image_data(&rgb).unwrap();
            }
        }
    }

    /// Goes to layer `label` with F2.
    fn go_to_layer(a: &mut PlaitsApp, label: &str) {
        for _ in 0..4 {
            if a.grid_mode_label() == Some(label) {
                return;
            }
            a.toggle_grid_mode();
        }
        panic!("no layer {label}");
    }

    /// Holds a Moments pad long enough to store, then lets go.
    fn store_moment(a: &mut PlaitsApp, pad_index: usize) {
        a.tick(&pad(pad_index));
        std::thread::sleep(std::time::Duration::from_secs_f32(crate::app::play_kit::STORE_HOLD_S + 0.05));
        a.tick(&pad(pad_index));
        a.tick(&Input::default());
    }

    fn all_norms(a: &PlaitsApp) -> Vec<Option<f32>> {
        (0..16).map(|i| a.kit_norm(i)).collect()
    }

    #[test]
    fn a_recalled_moment_restores_every_control_exactly() {
        let mut a = app();
        // A sound unlike the defaults on all sixteen controls (plus 7ths).
        let first: [f32; 16] = [0.9, 0.2, 0.7, 0.35, 0.6, 0.15, 0.8, 0.45, 0.6, 0.75, 0.4, 0.3, 1.0, 1.0, 0.6, 0.5];
        for (i, v) in first.iter().enumerate() {
            a.kit_set_norm(i, *v);
        }
        a.expr.sevenths = true;
        let before = all_norms(&a);
        go_to_layer(&mut a, "MOMENTS");
        store_moment(&mut a, LOWEST_PAD + 1);
        assert!(a.kit.moment(1).is_some());
        // Wreck every control, then recall.
        for i in 0..16 {
            a.kit_set_norm(i, 1.0 - first[i]);
        }
        a.expr.sevenths = false;
        assert_ne!(all_norms(&a), before);
        a.tick(&pad(LOWEST_PAD + 1));
        a.tick(&Input::default());
        assert_eq!(all_norms(&a), before, "every control is back where it was stored");
        assert!(a.expr.sevenths, "and so is the chord size");
        // The on-screen values follow the recall (they are read from the same state).
        assert_eq!(a.kit_value(10), a.leaf_value(Selection::RootNote));
    }

    #[test]
    fn moments_are_kept_in_plaits_own_folder_and_survive_a_restart() {
        assert_eq!(kit_config().app_id, "plaits");
        let dir = std::env::temp_dir().join(format!("portamax-moments-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::env::set_var("PORTAMAX_SAVES_DIR", &dir);
        let mut a = app();
        a.kit = PlayKit::new(kit_config(), true);
        a.params.timbre.set(0.77);
        go_to_layer(&mut a, "MOMENTS");
        store_moment(&mut a, LOWEST_PAD);
        assert!(dir.join("plaits").join("moments.json").exists(), "saved under this app's folder");
        let mut b = app();
        b.kit = PlayKit::new(kit_config(), true);
        std::env::remove_var("PORTAMAX_SAVES_DIR");
        std::fs::remove_dir_all(&dir).ok();
        go_to_layer(&mut b, "MOMENTS");
        b.params.timbre.set(0.1);
        b.tick(&pad(LOWEST_PAD));
        b.tick(&Input::default());
        assert!((b.params.timbre.get() - 0.77).abs() < 1e-4, "recalled after a restart");
    }

    #[test]
    fn a_pad_still_down_from_the_layer_before_does_not_fire_a_moment() {
        let mut a = app();
        go_to_layer(&mut a, "MOMENTS");
        a.params.engine.store(13, Ordering::Relaxed);
        store_moment(&mut a, LOWEST_PAD);
        a.params.engine.store(2, Ordering::Relaxed);
        go_to_layer(&mut a, "CONTROLS");
        a.tick(&pad(LOWEST_PAD)); // held on Controls
        go_to_layer(&mut a, "MOMENTS"); // F2 with the pad still down
        a.tick(&pad(LOWEST_PAD));
        a.tick(&Input::default()); // let go
        assert_eq!(a.params.engine.load(Ordering::Relaxed), 2, "letting go of a pad that began elsewhere recalls nothing");
    }

    /// The intervals a chord symbol suffix promises.
    fn quality_intervals(q: &str) -> Vec<i32> {
        match q {
            "" => vec![0, 4, 7],
            "m" => vec![0, 3, 7],
            "dim" => vec![0, 3, 6],
            "aug" => vec![0, 4, 8],
            "7" => vec![0, 4, 7, 10],
            "maj7" => vec![0, 4, 7, 11],
            "m7" => vec![0, 3, 7, 10],
            "mMaj7" => vec![0, 3, 7, 11],
            "m7b5" => vec![0, 3, 6, 10],
            "dim7" => vec![0, 3, 6, 9],
            "augM7" => vec![0, 4, 8, 11],
            "aug7" => vec![0, 4, 8, 10],
            other => panic!("unknown quality {other:?}"),
        }
    }

    #[test]
    fn every_chord_pad_plays_the_chord_it_is_labelled() {
        let mut a = app();
        go_to_layer(&mut a, "CHORDS");
        let mut checked = 0;
        for sevenths in [false, true] {
            a.expr.sevenths = sevenths;
            for scale in 0..SCALE_TYPES.len() as u32 {
                for root in [0u32, 5, 9, 11] {
                    a.params.scale_type.store(scale, Ordering::Relaxed);
                    a.params.root_note.store(root, Ordering::Relaxed);
                    for pad_index in 0..16 {
                        a.tick(&pad(pad_index));
                        let label = a.kit_pad_label(LAYER_CHORDS, pad_index);
                        let mut notes: Vec<i32> = a.voices.slots.iter().filter(|v| v.gate).map(|v| v.note.round() as i32).collect();
                        notes.sort();
                        // pitch-class names are sharps ("C#"), so the root is one or two chars
                        let split = if label.chars().nth(1) == Some('#') { 2 } else { 1 };
                        let (name, quality) = label.split_at(split);
                        let want = quality_intervals(quality);
                        let got: Vec<i32> = notes.iter().map(|n| n - notes[0]).collect();
                        let root_pc = ROOT_NAMES.iter().position(|r| *r == name).unwrap_or_else(|| panic!("root {name:?} in {label}"));
                        assert_eq!(got, want, "pad {pad_index} labelled {label} (scale {scale}, root {root}, 7ths {sevenths}) plays {notes:?}");
                        assert_eq!(notes[0].rem_euclid(12) as usize, root_pc, "pad {pad_index} labelled {label} sounds the wrong root");
                        checked += 1;
                        a.tick(&Input::default());
                        assert_eq!(a.voices.sounding(), 0, "chord pad released");
                    }
                }
            }
        }
        assert!(checked > 500);
    }

    #[test]
    fn switching_layer_or_leaving_releases_every_note() {
        let mut a = app();
        let mut proc = a.audio_processor().unwrap();
        // Notes held, F2 to Chords: the held pad now plays its chord, F2 on to Controls: silence.
        a.tick(&pad(LOWEST_PAD));
        assert_eq!(a.voices.sounding(), 1);
        a.toggle_grid_mode();
        a.tick(&pad(LOWEST_PAD));
        assert_eq!(a.voices.sounding(), 3);
        a.toggle_grid_mode();
        a.tick(&pad(LOWEST_PAD));
        assert_eq!(a.voices.sounding(), 0, "a kit layer never plays notes");
        assert!(!a.params.gate.load(Ordering::Relaxed));
        assert!(a.params.slots.lock().unwrap().iter().all(|s| !s.2), "no gated voice left for the audio thread");
        assert!(a.params.held.lock().unwrap().iter().all(|h| !h));
        assert!(render(&mut proc, 400) < 0.001);
        // Leaving the app with a chord held lets go as well.
        go_to_layer(&mut a, "CHORDS");
        a.tick(&pad(LOWEST_PAD + 2));
        assert_eq!(a.voices.sounding(), 3);
        a.on_exit();
        assert_eq!(a.voices.sounding(), 0);
        assert!(a.params.slots.lock().unwrap().iter().all(|s| !s.2));
        assert!(render(&mut proc, 400) < 0.001, "nothing hangs after leaving");
    }

    #[test]
    fn dpad_steps_the_chord_root_and_quality_without_leaving_play() {
        let mut a = app();
        let step = |a: &mut PlaitsApp, d: i32| a.tick(&Input { nav_x: d, knob2: d, ..Default::default() });
        // On Notes the D-pad still turns the hero dial, never the key.
        let root0 = a.params.root_note.load(Ordering::Relaxed);
        let harm0 = a.params.harmonics.get();
        step(&mut a, 1);
        assert_eq!(a.params.root_note.load(Ordering::Relaxed), root0);
        assert_ne!(a.params.harmonics.get(), harm0);

        go_to_layer(&mut a, "CHORDS");
        a.params.root_note.store(0, Ordering::Relaxed);
        a.params.scale_type.store(1, Ordering::Relaxed); // major
        let harm = a.params.harmonics.get();
        a.tick(&Input::default());
        let col = a.play_column().unwrap();
        assert_eq!(col.dials.len(), 2);
        assert_eq!(col.dials[0].label, "Root");
        assert_eq!(col.dials[1].label, "Scale");
        assert_eq!(a.kit_pad_label(LAYER_CHORDS, LOWEST_PAD), "C");
        step(&mut a, 1);
        assert_eq!(a.params.root_note.load(Ordering::Relaxed), 1, "right = next root");
        assert_eq!(a.kit_pad_label(LAYER_CHORDS, LOWEST_PAD), "C#", "the pad is relabelled at once");
        step(&mut a, -1);
        step(&mut a, -1);
        assert_eq!(a.params.root_note.load(Ordering::Relaxed), 11, "wraps round");
        assert_eq!(a.params.harmonics.get(), harm, "the sound is untouched");
        // SELECT swaps to the quality (scale).
        a.tick(&Input { knob1_press: true, ..Default::default() });
        step(&mut a, 1);
        assert_eq!(a.params.scale_type.load(Ordering::Relaxed), 2);
        assert_eq!(a.params.root_note.load(Ordering::Relaxed), 11);
        // The label names the chord under the fingers, else the key.
        let title = |a: &mut PlaitsApp| match a.slint_extra() {
            crate::app::SlintExtra::Rove(r) => r.title,
            _ => panic!("play view is the Rove screen"),
        };
        a.params.root_note.store(9, Ordering::Relaxed);
        a.params.scale_type.store(1, Ordering::Relaxed);
        a.tick(&Input::default());
        assert!(title(&mut a).starts_with("A "), "the key when nothing is held: {}", title(&mut a));
        a.tick(&pad(LOWEST_PAD));
        assert_eq!(title(&mut a), "A");
        a.tick(&pad(LOWEST_PAD + 1)); // second degree of A major: B minor
        assert_eq!(title(&mut a), "Bm");
        // Still in play, still on the Chords layer.
        assert_eq!(a.grid_mode_label(), Some("CHORDS"));
        assert!(a.play_column().is_some());
    }

    #[test]
    fn octave_stays_in_the_range_the_dial_and_moments_use() {
        let mut a = app();
        for _ in 0..10 {
            a.edit(Selection::Octave, 1);
        }
        assert_eq!(a.params.octave.load(Ordering::Relaxed), 4);
        assert_eq!(a.kit_norm(9), Some(1.0));
        for _ in 0..20 {
            a.edit(Selection::Octave, -1);
        }
        assert_eq!(a.kit_norm(9), Some(0.0));
    }

    #[test]
    fn f3_runs_the_arpeggiator() {
        let mut a = app();
        assert_eq!(a.running(), Some(false));
        a.toggle_running();
        assert_eq!(a.running(), Some(true));
        assert_eq!(a.transport_action(), Some("ARP OFF"));
    }

    // --- the Palette firmware ---

    fn rows_of(a: &PlaitsApp) -> Vec<(String, String, bool)> {
        a.slint_rows()
    }

    #[test]
    fn firmware_is_a_choice_row_that_starts_on_stock() {
        let a = app();
        let rows = rows_of(&a);
        let shapes = a.slint_row_shapes();
        let at = rows.iter().position(|(l, _, g)| !g && l == "Firmware").expect("a Firmware row in the Engine group");
        assert_eq!(rows[at].1, "Stock");
        assert_eq!(shapes[at], crate::app::RowShape::Choice(0, 2));
        assert_eq!(FIRMWARES, ["Stock", "Palette"]);
        let idx = a.instrument_settings().iter().position(|s| s.label == "Firmware").expect("a Firmware setting for the launcher and node view");
        assert_eq!(a.setting_shapes()[idx], crate::app::RowShape::Choice(0, 2));
    }

    #[test]
    fn the_engine_table_follows_the_firmware() {
        let mut a = app();
        a.params.engine.store(2, Ordering::Relaxed);
        assert_eq!(a.engine_name(), "6-OP FM A");
        assert_eq!(a.leaf_name(Selection::Harmonics), "Patch");
        a.edit(Selection::Firmware, 1);
        assert_eq!(a.params.firmware.load(Ordering::Relaxed), 1);
        assert_eq!(a.leaf_value(Selection::Firmware), "Palette");
        assert_eq!(a.engine_name(), "Glisson", "the same slot is another engine");
        assert_eq!(
            [Selection::Harmonics, Selection::Timbre, Selection::Morph].map(|s| a.leaf_name(s)),
            ["Scatter", "Grains", "Direction"],
            "the knobs are labelled for the Palette engine"
        );
        assert!(rows_of(&a).iter().any(|(l, v, _)| l == "Scatter" && v == "0.50"), "the menu shows the Palette labels");
        // Browsing steps through the Palette's own list and wraps at its length.
        a.params.engine.store(23, Ordering::Relaxed);
        a.edit(Selection::Engine, 1);
        assert_eq!(a.params.engine.load(Ordering::Relaxed), 0);
        assert_eq!(a.engine_name(), "VA VCF");
        // The play view's title, counter and LEDs read the table too.
        match a.slint_extra() {
            crate::app::SlintExtra::Rove(r) => {
                assert_eq!(r.title, "VA VCF");
                assert_eq!(r.tag_left, "ENGINE 1 / 24");
            }
            _ => panic!("the play view is the Rove screen"),
        }
        a.edit(Selection::Firmware, 1);
        assert_eq!(a.params.firmware.load(Ordering::Relaxed), 0, "the choice wraps back to Stock");
        assert_eq!(a.engine_name(), "VA VCF");
        // Everything the other apps read stays the stock table.
        assert_eq!(ENGINE_NAMES.len(), 24);
        assert_eq!(engine_param_names(2), ["Patch", "Index", "Mod"]);
        // Reset puts the firmware back on Stock.
        a.edit(Selection::Firmware, 1);
        a.reset(Selection::Firmware);
        assert_eq!(a.params.firmware.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn firmware_is_saved_with_the_instance_and_the_moments() {
        let mut a = app();
        a.edit(Selection::Firmware, 1);
        a.params.engine.store(4, Ordering::Relaxed);
        let saved = a.instance_params();
        assert!(saved.iter().any(|p| p.label == "Firmware" && p.norm == Some(1.0)), "the firmware is a saved parameter");
        let mut b = app();
        b.restore_params(&saved);
        assert_eq!(b.params.firmware.load(Ordering::Relaxed), 1, "a copy comes back on Palette");
        assert_eq!(b.engine_name(), "Scanned");
        // A moment remembers the firmware its engine index is on.
        let m = a.snapshot();
        assert_eq!(m.firmware, Some(1));
        a.edit(Selection::Firmware, 1);
        assert_eq!(a.engine_name(), "6-OP FM C");
        a.recall(m);
        assert_eq!(a.params.firmware.load(Ordering::Relaxed), 1);
        assert_eq!(a.engine_name(), "Scanned");
        // An older moment (no firmware) leaves the current one alone.
        let mut old = m;
        old.firmware = None;
        a.edit(Selection::Firmware, 1);
        a.recall(old);
        assert_eq!(a.params.firmware.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn the_firmware_dial_is_the_seventeenth_control_and_the_pads_are_untouched() {
        let mut a = app();
        assert_eq!(a.kit_control_count(), 18);
        assert_eq!(a.kit_label(16), "Firmware");
        assert_eq!(a.kit_value(16), "Stock");
        assert!(a.kit_stepped(16));
        assert_eq!(a.kit_steps(16), 2);
        a.kit_set_norm(16, 1.0);
        assert_eq!(a.kit_value(16), "Palette");
        a.kit_edit(16, 1);
        assert_eq!(a.kit_value(16), "Stock");
        // The first sixteen controls are what they were.
        assert_eq!(a.kit_label(8), "Engine");
        assert_eq!(a.kit_label(15), "Arp Pattern");
        assert_eq!(a.kit_norm(16), Some(0.0));
    }

    #[test]
    fn a_held_note_sounds_on_palette_and_the_switch_never_drops_out() {
        let mut a = app();
        a.params.engine.store(4, Ordering::Relaxed); // 6-OP FM C on Stock, Scanned on Palette
        let mut proc = a.audio_processor().unwrap();
        a.tick(&pad(LOWEST_PAD));
        assert!(render(&mut proc, 40) > 0.01, "stock sounds");
        let mut buf = vec![0.0f32; 512];
        let mut last = 0.0f32;
        let mut base_step = 0.0f32;
        for _ in 0..20 {
            proc.process(&mut buf, 1, 48_000.0);
            for s in &buf {
                base_step = base_step.max((s - last).abs());
                last = *s;
            }
        }
        a.edit(Selection::Firmware, 1);
        let mut peak = 0.0f32;
        let mut biggest_step = 0.0f32;
        for _ in 0..80 {
            proc.process(&mut buf, 1, 48_000.0);
            assert!(buf.iter().all(|s| s.is_finite()));
            peak = peak.max(buf.iter().fold(0.0f32, |m, s| m.max(s.abs())));
            for s in &buf {
                biggest_step = biggest_step.max((s - last).abs());
                last = *s;
            }
        }
        assert!(peak > 0.01, "palette sounds ({peak})");
        assert!(biggest_step < 3.0 * base_step + 0.2, "the switch does not click (biggest step {biggest_step}, the stock sound's own {base_step})");
        // The Palette engine is not the stock one: a different engine table entry, a different waveform.
        let wave = |fw: u32| {
            let mut a = app();
            a.params.engine.store(2, Ordering::Relaxed);
            a.set_firmware(fw);
            let mut proc = a.audio_processor().unwrap();
            a.tick(&pad(LOWEST_PAD));
            let _ = render(&mut proc, 60);
            let mut buf = vec![0.0f32; 512];
            proc.process(&mut buf, 1, 48_000.0);
            buf
        };
        let (s, p) = (wave(0), wave(1));
        let diff = s.iter().zip(p.iter()).map(|(x, y)| (x - y).abs()).sum::<f32>() / s.len() as f32;
        assert!(diff > 0.005, "Glisson is not 6-OP FM A (mean difference {diff})");
    }

    #[test]
    fn engine_reads_are_modulo_the_active_table() {
        let mut a = app();
        a.edit(Selection::Firmware, 1);
        assert_eq!(a.params.table().len(), 24);
        a.params.engine.store(30, Ordering::Relaxed); // out of range for any table: always read modulo the table
        assert_eq!(a.engine_name(), PALETTE_ENGINE_NAMES[30 % 24]);
        assert_eq!(a.engine_bank_and_led(), (0, 6));
    }
}

/// Builds the app from the shared services (see `AppContext` and
/// registry.rs) -- the one entry point the app registry needs, so this
/// file can be dropped in or removed without editing anything else.
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn crate::app::App> {
    let mut a = PlaitsApp::new(ctx.named("sensitivity"), ctx.named("nav_speed"), ctx.get(), ctx.get(), ctx.get());
    // The registry-wide menu audits (defaults, walks) drive the old menu rows, which the wide picture replaces;
    // the wide tests build their own app with `set_wide`.
    if !cfg!(test) {
        a.set_wide(true, Some(PlaitsApp::w_dir()));
    }
    Box::new(a)
}

#[cfg(test)]
mod jack_tests {
    use super::*;
    use crate::modbus::jack_test_util::{fundamental, render, rms};

    fn rig() -> (PlaitsApp, Arc<ModBus>) {
        let modbus = Arc::new(ModBus::new());
        let a = PlaitsApp::new(Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(1.0)), Arc::clone(&modbus), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()));
        (a, modbus)
    }
    fn pad(on: bool) -> Input {
        Input { grid: std::array::from_fn(|i| on && i == 12), ..Default::default() }
    }

    #[test]
    fn trig_gates_the_voice_and_level_is_its_amplitude() {
        let (mut a, bus) = rig();
        let mut p = a.audio_processor().unwrap();
        assert!(rms(&render(&mut p, 10)) < 1e-4, "silent with no key and no gate");
        bus.cv_write("Plaits: Trig", 1.0);
        let gated = rms(&render(&mut p, 40)[8000..]);
        assert!(gated > 0.01, "a high Trig plays the voice ({gated})");
        bus.cv_write("Plaits: Trig", 0.0);
        assert!(rms(&render(&mut p, 400)[100_000..]) < gated * 0.05, "and falling releases it");

        let level_with = |l: f32| {
            let (mut a, bus) = rig();
            let mut p = a.audio_processor().unwrap();
            bus.cv_write("Plaits: Level", l);
            a.tick(&pad(true));
            rms(&render(&mut p, 40)[8000..])
        };
        let (full, half, shut) = (level_with(1.0), level_with(0.5), level_with(0.0));
        assert!(full > 0.01 && (half / full - 0.5).abs() < 0.08 && shut < full * 0.01, "Level scales the voice: {full} / {half} / {shut}");
    }

    #[test]
    fn trig_with_a_v_oct_cable_plays_middle_c_plus_the_cv_not_the_stored_note() {
        // What a key at middle C sounds like.
        let reference = {
            let (mut a, _bus) = rig();
            let mut p = a.audio_processor().unwrap();
            let mut keys = [0u8; 128];
            keys[60] = 100;
            a.tick(&Input { midi_keys: crate::app::MidiKeys(keys), ..Default::default() });
            render(&mut p, 20);
            fundamental(&render(&mut p, 40))
        };
        // Another note was played last (a pad), then released; now only Trig + V/Oct 0.0 (Pads' V/Oct at middle C).
        let (mut a, bus) = rig();
        let mut p = a.audio_processor().unwrap();
        let high_pad = |on: bool| Input { grid: std::array::from_fn(|i| on && i == 3), ..Default::default() };
        a.tick(&high_pad(true));
        render(&mut p, 10);
        a.tick(&high_pad(false));
        render(&mut p, 400);
        bus.cv_write("Plaits: V/Oct", 0.0);
        bus.cv_write("Plaits: Trig", 1.0);
        render(&mut p, 20);
        let trig = fundamental(&render(&mut p, 40));
        assert!((trig / reference - 1.0).abs() < 0.04, "Trig + V/Oct 0 is middle C ({reference} Hz), not the stored pad note: {trig} Hz");
    }

    #[test]
    fn v_oct_and_fm_move_the_pitch_and_model_changes_the_engine() {
        let pitch_with = |input: &str, v: f32| {
            let (mut a, bus) = rig();
            let mut p = a.audio_processor().unwrap();
            if !input.is_empty() {
                bus.cv_write(input, v);
            }
            a.tick(&pad(true));
            render(&mut p, 20);
            fundamental(&render(&mut p, 40))
        };
        let base = pitch_with("", 0.0);
        let volt = pitch_with("Plaits: V/Oct", 0.2);
        let fm = pitch_with("Plaits: FM", 1.0);
        assert!((volt / base - 2.0).abs() < 0.12, "+1 V is an octave: {base} -> {volt}");
        assert!((fm / base - 2.0).abs() < 0.12, "FM at full is +12 semitones: {base} -> {fm}");
        let wave_with = |model: f32| {
            let (mut a, bus) = rig();
            let mut p = a.audio_processor().unwrap();
            bus.cv_write("Plaits: Model", model);
            a.tick(&pad(true));
            render(&mut p, 20);
            render(&mut p, 4)
        };
        let (m0, m1) = (wave_with(0.0), wave_with(0.5));
        let diff = m0.iter().zip(m1.iter()).map(|(a, b)| (a - b).abs()).sum::<f32>() / m0.len() as f32;
        assert!(diff > 0.02, "a different Model is a different voice (mean difference {diff})");
    }
}

/// The real range of each numeric row of this app's menu (what its edit code clamps to), for the row bars.
const CHORD_NAMES: [&str; 7] = ["Major", "Minor", "Maj7", "Min7", "Dim", "Sus4", "Sus2"];
const TARGET_NAMES: [&str; 7] = ["Off", "Harmonics", "Timbre", "Morph", "Decay", "Colour", "Pitch"];
const ROW_RANGES: &[crate::app::Range] = &[
    // Named picks: the app states each list (the same arrays its edit code steps through).
    crate::app::Range::pick("Voice Mode", &["Mono", "Poly"]),
    crate::app::Range::pick("Envelope", &["Synth", "Pluck"]),
    crate::app::Range::pick("Output", &["Mix", "Solo"]),
    crate::app::Range::pick("Chord Type", &CHORD_NAMES),
    crate::app::Range::pick("Root note", &ROOT_NAMES),
    crate::app::Range::pick("Type", &ANALYZER_TYPE_NAMES),
    crate::app::Range::pick("Pattern", &crate::arpeggiator::PATTERN_NAMES),
    // "n/a (Poly)" is not one of the two, so it stays a plain row.
    crate::app::Range::pick("Chord Mode", &["off", "ON"]),
    crate::app::Range::pick("Show", &["hidden", "shown"]),
    crate::app::Range::pick("Chord pads", &["Triads", "7ths"]),
    crate::app::Range::pick("Stick X ->", &TARGET_NAMES),
    crate::app::Range::pick("Stick Y ->", &TARGET_NAMES),
    crate::app::Range::pick("Left hand ->", &TARGET_NAMES),
    crate::app::Range::pick("Right hand ->", &TARGET_NAMES),
    crate::app::Range::pick("Mod wheel ->", &TARGET_NAMES),
    crate::app::Range::pick("Aftertouch ->", &TARGET_NAMES),
    crate::app::Range::pick("Audio in ->", &TARGET_NAMES),
    crate::app::Range::new("LFO 1 Rate", 0.05, 20.0, 0.0),
    crate::app::Range::new("LFO 2 Rate", 0.05, 20.0, 0.0),
    crate::app::Range::new("LFO 3 Rate", 0.05, 20.0, 0.0),
    crate::app::Range::new("LFO 4 Rate", 0.05, 20.0, 0.0),
    crate::app::Range::new("S&H Rate", 0.05, 20.0, 0.0),
    crate::app::Range::new("Follower Rate", 0.05, 20.0, 0.0),
    crate::app::Range::new("Ramp Rate", 0.05, 20.0, 0.0),
    crate::app::Range::new("Drift Rate", 0.05, 20.0, 0.0),
    crate::app::Range::new("Sequencer Rate", 0.05, 20.0, 0.0),
    crate::app::Range::new("Height", 20.0, 140.0, 5.0),
    crate::app::Range::new("Rate", 0.5, 30.0, 0.0),
    crate::app::Range::new("Hand range", 1.0, 36.0, 1.0),
    crate::app::Range::new("Bend range", 0.0, 24.0, 1.0),
];

#[cfg(test)]
#[path = "plaits_mix_tests.rs"]
mod mix_tests;

#[cfg(test)]
#[path = "plaits_wide_tests.rs"]
mod wide_tests;

#[path = "plaits_wide.rs"]
mod wide;
#[path = "plaits_wide_draw.rs"]
mod wide_draw;
