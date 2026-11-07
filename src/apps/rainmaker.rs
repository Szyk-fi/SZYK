//! A clone of Intellijel/Cylonix Rainmaker: a 16-tap pitched, rhythmic
//! stereo delay. Taps another app's output (see audio_bus.rs) into a
//! shared delay line and reads it back through 16 independent taps,
//! each with its own rhythmic subdivision, granular pitch shift, 2nd-
//! order multi-mode filter, level, mute, and stereo pan -- following
//! the real module's manual (intellijel.com/downloads/manuals/cylonix-
//! rainmaker_manual_v1.09-143.pdf) as closely as this sim's
//! architecture allows:
//!
//! - 16 taps (not a smaller placeholder count), each with MUTE, LEVEL
//!   (exponential gain), PAN (true stereo, via equal-power panning --
//!   this sim's audio pipeline carries genuinely separate L/R
//!   channels, so this is real panning, not a fake indicator), PITCH
//!   SHIFT (-16..+15 semitones, via variable-rate resampling of the
//!   shared delay buffer -- the same "read a delay line back at a
//!   different rate" trick a real pitched delay tap uses), and TYPE/
//!   CUT/Q for a resonant 2nd-order multi-mode filter (a real
//!   Chamberlin state-variable filter -- None/LP/BP/HP), matching the
//!   real module's per-tap MUTE/LEVEL/PAN/CUT/Q/TYPE/PITCH SHIFT
//!   parameters.
//! - GRID + TIME: tap delay time = BEAT_TIME * (tap number) / GRID,
//!   the same relation the manual's CLOCK:TIME and TAP:GRID controls
//!   define, with GRID chosen from the real module's own set of
//!   values (1, 2, 3, 4, 6, 8, 12, 16 taps/beat).
//! - GROOVE TYPE + GROOVE AMOUNT: blends each tap's nominal (grid-
//!   even) delay time toward an algorithmic timing pattern -- Swing,
//!   Hard Swing, Accelerando, Ritardando, and a deterministic (seeded
//!   by tap number, not per-run-random) Random pattern -- the same
//!   underlying mechanism as the real module's 16 GROOVE presets
//!   (relative per-tap timing perturbation, blendable against
//!   "Straight" via GROOVE:AMT), but a smaller, self-contained set
//!   rather than a reproduction of Intellijel's proprietary pattern
//!   tables (those aren't published).
//! - FEEDBACK section: level, a selectable feedback source (any tap's
//!   raw un-filtered delay-line position, or "All" = the post-filter,
//!   post-tap-mix sum), a lowpass/highpass tone control (a real one-
//!   pole tilt filter), and its own independent pitch shifter --
//!   mirrors the manual's DELAY FEEDBACK / FEEDBACK TONE / FEEDBACK:
//!   TAP# / FEEDBACK:PITCH controls, including the documented quirk
//!   that feedback pitch-shifting has no effect when the source is
//!   "All" (the manual: "In this case there is no pitch shifting
//!   applied").
//! - A global PITCH SHIFT knob added to every tap's own pitch (the
//!   real module's front-panel PITCH SHIFT knob).
//! - Dry/Wet and output Level.
//!
//! Deliberately not implemented (real features this sim's
//! architecture has no reasonable path for, rather than faked):
//! - The real module's second, independently-clocked 64-tap Comb
//!   Resonator section and its DLY>CMB / CMB>DLY / DLY+CMB / L:DLY
//!   R:CMB routing configurations -- that's effectively a second
//!   delay engine with its own tap-density and pattern controls; this
//!   sim taps one upstream app's audio bus, not two independently
//!   patchable signal paths, so there's no natural second path to
//!   route.
//! - External clock sync, tap-tempo button averaging, and a CLK
//!   output -- TIME sets the beat directly instead; this sim has no
//!   generic external-clock-in path for apps.
//! - STACK/PILES (grouping several taps onto one identical delay time
//!   to build chords) and per-tap DETUNE (a sub-semitone offset on
//!   top of PITCH SHIFT) -- omitted as UI-surface reductions, not
//!   simulated.
//! - 1V/OCT and MOD A/B CV inputs, and preset save/load/MIDI SysEx
//!   transfer -- this sim has no per-app CV patching or preset
//!   storage system.
//! - PING-PONG feedback channel swap and REVERSE playback -- both
//!   need a second, independently-directed read pointer on the shared
//!   delay line; skipped rather than faked.
//! - Trigger-driven actions (freeze, ping/pluck, randomize, gated
//!   reverse, buffer clear, etc.) -- no generic trigger/gate input is
//!   routed to this app.

use crate::app::play_kit::{self as kit, KitConfig, Knob, Layer, PlayHost, PlayKit, Routes, Throw};
use crate::app::{App, Input};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::paramlist::ParamList;
use crate::util::{accelerate, AtomicF32};
use crate::spleen_fonts::{SPLEEN_16X32, SPLEEN_6X12};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use embedded_graphics::prelude::*;
use embedded_graphics::text::Text;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const NUM_TAPS: usize = 16;
const MAX_DELAY_SECONDS: f32 = 4.5;
/// Per-tap delay times are clamped below the buffer length so the
/// GRID*TIME formula (which can nominally exceed it for a long beat
/// time and a low GRID) can never read out of bounds.
const MAX_TAP_MS: f32 = (MAX_DELAY_SECONDS * 1000.0) - 200.0;
const MIN_BEAT_MS: f32 = 20.0;
const MAX_BEAT_MS: f32 = 1500.0;
const MIN_FILTER_HZ: f32 = 20.0;
const MAX_FILTER_HZ: f32 = 16000.0;

/// GRID values (taps per beat) offered by the real module's TAP:GRID
/// control.
const GRID_VALUES: [f32; 8] = [1.0, 2.0, 3.0, 4.0, 6.0, 8.0, 12.0, 16.0];
const GROOVE_NAMES: [&str; 6] = ["Straight", "Swing", "Hard Swing", "Accelerando", "Ritardando", "Random"];
const FILTER_TYPE_NAMES: [&str; 4] = ["None", "LP", "BP", "HP"];

/// Maps a tap's stored 0..1 filter-cutoff parameter to Hz on a log
/// scale (MIN_FILTER_HZ..MAX_FILTER_HZ) -- shared by the UI display
/// and the audio processor so they always agree on what the knob
/// means.
fn filter_hz(cutoff01: f32) -> f32 {
    MIN_FILTER_HZ * (MAX_FILTER_HZ / MIN_FILTER_HZ).powf(cutoff01.clamp(0.0, 1.0))
}

/// Real, live-computed data for a Slint "tap map" panel -- a visual
/// timeline of where the 16 taps actually land, echoing the tap-
/// timing diagram the real module's own manual shows. Every field is
/// derived from the same GRID/TIME/GROOVE + per-tap MUTE/LEVEL/PAN
/// state `RainmakerProcessor::process` actually uses (see
/// `RainmakerApp::output_visual`) -- nothing here is fabricated.
#[allow(dead_code)] // not used by the main binary
pub(crate) struct RainmakerVisual {
    /// Current GROOVE preset name (see `GROOVE_NAMES`).
    pub groove_name: String,
    /// Current GROOVE:AMT, 0..1.
    pub groove_amount: f32,
    /// Current GRID setting, formatted e.g. "4/beat".
    pub grid_label: String,
    /// How many beat cycles the full 16-tap spread covers at the
    /// current GRID/TIME (== the furthest-out tap's real delay time
    /// divided by one beat's length) -- lets the panel draw beat-
    /// boundary gridlines behind the taps.
    pub beats_spanned: f32,
    /// One entry per tap (in tap-number order, 1..16), as
    /// `(time_fraction, level, pan, muted)`:
    /// - `time_fraction`: 0..1, this tap's real GRID+GROOVE-adjusted
    ///   delay time (identical formula to `RainmakerProcessor`'s
    ///   `tap_snaps[t].delay_ms`), normalized against the furthest-
    ///   out tap (tap 16) -- so the 16 marks lay out exactly
    ///   proportional to their real relative timing, not just tap
    ///   index order.
    /// - `level`: 0..1, the tap's real LEVEL parameter.
    /// - `pan`: -1 (hard left) .. +1 (hard right), the tap's real PAN.
    /// - `muted`: the tap's real MUTE state (the panel should grey the
    ///   mark rather than hide it).
    pub taps: Vec<(f32, f32, f32, bool)>,
}

#[derive(Clone, Copy, PartialEq)]
enum TapField {
    Mute,
    Level,
    Pan,
    Pitch,
    FilterType,
    FilterCutoff,
    FilterQ,
}
const TAP_FIELDS: [TapField; 7] = [TapField::Mute, TapField::Level, TapField::Pan, TapField::Pitch, TapField::FilterType, TapField::FilterCutoff, TapField::FilterQ];

#[derive(Clone, Copy, PartialEq)]
enum Selection {
    Source,
    Grid,
    Time,
    GrooveType,
    GrooveAmount,
    Feedback,
    FeedbackTap,
    FeedbackTone,
    FeedbackPitch,
    GlobalPitch,
    DryWet,
    Level,
    Tap(usize, TapField),
}

#[derive(Clone, Copy)]
enum Row {
    /// STOP SOUND: a row after the last group that asks the runtime to stop this app (`app::request_stop`). It has no control id.
    Stop,
    Group(usize),
    Leaf(Selection),
}

const GROUP_INPUT: usize = 0;
const GROUP_TIMING: usize = 1;
const GROUP_FEEDBACK: usize = 2;
const GROUP_OUTPUT: usize = 3;
const NUM_GLOBAL_GROUPS: usize = 4;
const NUM_GROUPS: usize = NUM_GLOBAL_GROUPS + NUM_TAPS;

struct TapParams {
    mute: AtomicBool,
    level: AtomicF32,        // 0..1, exponential gain
    pan: AtomicF32,          // -1 (L) .. +1 (R)
    pitch: AtomicI32,        // -16..15 semitones
    filter_type: AtomicU32,  // 0=None,1=LP,2=BP,3=HP
    filter_cutoff: AtomicF32, // 0..1 -> MIN_FILTER_HZ..MAX_FILTER_HZ (log)
    filter_q: AtomicF32,     // 0..1
}

#[allow(dead_code)] // not used by the main binary
struct Params {
    source: AtomicUsize,
    grid: AtomicUsize,       // index into GRID_VALUES
    time: AtomicF32,         // 0..1 -> MIN_BEAT_MS..MAX_BEAT_MS
    groove_type: AtomicU32,  // index into GROOVE_NAMES
    groove_amount: AtomicF32,
    feedback: AtomicF32,
    feedback_tap: AtomicUsize, // 0..NUM_TAPS-1 = a tap, NUM_TAPS = "All"
    feedback_tone: AtomicF32,  // -1 (lowpass) .. +1 (highpass)
    feedback_pitch: AtomicI32, // -24..24 semitones
    global_pitch: AtomicI32,   // -24..24 semitones, added to every tap
    dry_wet: AtomicF32,
    level: AtomicF32,
    taps: [TapParams; NUM_TAPS],
    bus_out: Arc<Mutex<Vec<f32>>>,
    mix_level: Arc<AtomicF32>,
    ext_mix_level: Arc<AtomicF32>,
}

impl Params {
    fn new(modbus: &ModBus, audio_bus: &AudioBus, mixer_bus: &MixerBus) -> Self {
        let (mix_level, ext_mix_level) = mixer_bus.register("Rainmaker", modbus);
        Self {
            source: AtomicUsize::new(crate::audio_bus::NO_SOURCE),
            grid: AtomicUsize::new(3), // 4 taps/beat
            time: AtomicF32::new(0.3),
            groove_type: AtomicU32::new(0),
            groove_amount: AtomicF32::new(0.0),
            feedback: AtomicF32::new(0.3),
            feedback_tap: AtomicUsize::new(NUM_TAPS), // "All"
            feedback_tone: AtomicF32::new(0.0),
            feedback_pitch: AtomicI32::new(0),
            global_pitch: AtomicI32::new(0),
            dry_wet: AtomicF32::new(0.4),
            level: AtomicF32::new(0.8),
            taps: std::array::from_fn(|_| TapParams {
                mute: AtomicBool::new(false),
                level: AtomicF32::new(0.7),
                pan: AtomicF32::new(0.0),
                pitch: AtomicI32::new(0),
                filter_type: AtomicU32::new(0),
                filter_cutoff: AtomicF32::new(0.7),
                filter_q: AtomicF32::new(0.15),
            }),
            bus_out: audio_bus.register("Rainmaker"),
            mix_level,
            ext_mix_level,
        }
    }
}

pub struct RainmakerApp {
    params: Arc<Params>,
    audio_bus: Arc<AudioBus>,
    sensitivity: Arc<AtomicF32>,
    nav_speed: Arc<AtomicF32>,
    list: ParamList,
    expanded: [bool; NUM_GROUPS],
    /// The shared play view (play_kit.rs).
    kit: PlayKit,
}

/// The play view's controls, most important first. Rainmaker is a
/// rhythm instrument as much as a delay, so the beat (Time) and how
/// long it keeps raining (Feedback) take the first pair; the per-tap
/// pages stay in the menu -- 16 taps x 7 fields don't fit on 16 pads,
/// and the global controls are what you reach for while playing.
/// Source is deliberately absent: routing stays a menu job.
const CONTROLS: [(Selection, &str); 11] = [
    (Selection::Time, "Time"),
    (Selection::Feedback, "Feedback"),
    (Selection::DryWet, "Dry/Wet"),
    (Selection::GrooveAmount, "Groove Amt"),
    (Selection::FeedbackTone, "Fb Tone"),
    (Selection::Level, "Level"),
    (Selection::Grid, "Grid"),
    (Selection::GlobalPitch, "Pitch"),
    (Selection::GrooveType, "Groove"),
    (Selection::FeedbackTap, "Fb Tap"),
    (Selection::FeedbackPitch, "Fb Pitch"),
];
const C_TIME: usize = 0;
const C_FEEDBACK: usize = 1;
const C_DRY_WET: usize = 2;
const C_GROOVE_AMT: usize = 3;
const C_GRID: usize = 6;
const C_PITCH: usize = 7;

/// Global pitch is -24..+24 semitones, so an octave sits a quarter of
/// the way from centre.
const PITCH_OCT_UP: f32 = 36.0 / 48.0;
const PITCH_OCT_DOWN: f32 = 12.0 / 48.0;

fn kit_config() -> KitConfig {
    KitConfig {
        app_id: "rainmaker",
        // Rainmaker has never done anything with the pads, so there's no
        // native layer to keep: an effect opens on Throws.
        layers: vec![Layer::Throws, Layer::Controls, Layer::Moments],
        hero: vec![[C_TIME, C_FEEDBACK], [C_DRY_WET, C_GROOVE_AMT], [4, 5], [C_GRID, C_PITCH]],
        // GRID is the move that changes the rhythm outright (quarter
        // notes to triplets to 16ths), so it gets the D-pad.
        browse: Some(C_GRID),
        // Stick X sweeps the beat time: every tap's read head glides to
        // its new position (see `RainmakerProcessor`'s re-centring), so
        // pushing it is the classic tape-delay pitch warble. Stick Y
        // rides the feedback. Hands wash the echoes in, and smear the
        // rhythm with groove.
        routes: Routes { stick_x: Some(C_TIME), stick_y: Some(C_FEEDBACK), hand_l: Some(C_DRY_WET), hand_r: Some(C_GROOVE_AMT) },
        throws: vec![
            Throw { control: C_FEEDBACK, to: 1.0, label: "FB MAX" },
            Throw { control: C_DRY_WET, to: 1.0, label: "WET" },
            Throw { control: C_DRY_WET, to: 0.0, label: "DRY" },
            Throw { control: C_GRID, to: 1.0, label: "16/BEAT" },
            Throw { control: C_TIME, to: 0.0, label: "SHORT" },
            Throw { control: C_TIME, to: 1.0, label: "LONG" },
            Throw { control: C_PITCH, to: PITCH_OCT_DOWN, label: "OCT DN" },
            Throw { control: C_PITCH, to: PITCH_OCT_UP, label: "OCT UP" },
        ],
        midi_to_pads: false,
        own_expression: false,
    }
}

// --- Rainmaker's own palette: flat solid colors, not a
// device-wide theme -- Storm-slate blue-grey with a pale rain-glint accent -- the color of rain on a window at dusk. ---

const RAINMAKER_BG: Rgb565 = Rgb565::new(2, 6, 4);
const RAINMAKER_TITLE: Rgb565 = Rgb565::new(26, 57, 29);
const RAINMAKER_ACCENT: Rgb565 = Rgb565::new(14, 42, 24);
const RAINMAKER_DIM: Rgb565 = Rgb565::new(10, 26, 15);
const RAINMAKER_FAINT: Rgb565 = Rgb565::new(4, 11, 7);

#[allow(dead_code)] // not used by the main binary
impl RainmakerApp {
    pub fn new(sensitivity: Arc<AtomicF32>, nav_speed: Arc<AtomicF32>, modbus: Arc<ModBus>, audio_bus: Arc<AudioBus>, mixer_bus: Arc<MixerBus>) -> Self {
        Self {
            params: Arc::new(Params::new(&modbus, &audio_bus, &mixer_bus)),
            audio_bus,
            sensitivity,
            nav_speed,
            list: ParamList::new(),
            expanded: [true; NUM_GROUPS],
            kit: PlayKit::new(kit_config(), !cfg!(test)),
        }
    }

    fn group_leaves(&self, g: usize) -> Vec<Selection> {
        match g {
            GROUP_INPUT => vec![Selection::Source],
            GROUP_TIMING => vec![Selection::Grid, Selection::Time, Selection::GrooveType, Selection::GrooveAmount],
            GROUP_FEEDBACK => vec![Selection::Feedback, Selection::FeedbackTap, Selection::FeedbackTone, Selection::FeedbackPitch],
            GROUP_OUTPUT => vec![Selection::GlobalPitch, Selection::DryWet, Selection::Level],
            _ => {
                let t = g - NUM_GLOBAL_GROUPS;
                TAP_FIELDS.iter().map(|f| Selection::Tap(t, *f)).collect()
            }
        }
    }

    fn visible_rows(&self) -> Vec<Row> {
        self.rows_with_groups(&self.expanded)
    }
    fn rows_with_groups(&self, expanded: &[bool]) -> Vec<Row> {
        let mut rows = Vec::new();
        for g in 0..NUM_GROUPS {
            rows.push(Row::Group(g));
            if expanded[g] {
                for sel in self.group_leaves(g) {
                    rows.push(Row::Leaf(sel));
                }
            }
        }
        rows.push(Row::Stop);
        rows
    }
    fn controller_entries(&self) -> Vec<(usize, Selection)> {
        let mut group = 0;
        self.rows_with_groups(&vec![true; self.expanded.len()])
            .into_iter()
            .filter_map(|r| match r {
                Row::Group(g) => {
                    group = g;
                    None
                }
                Row::Leaf(sel) => Some((group, sel)),
                Row::Stop => None,
            })
            .collect()
    }

    fn group_name(&self, g: usize) -> String {
        match g {
            GROUP_INPUT => "Input".into(),
            GROUP_TIMING => "Timing".into(),
            GROUP_FEEDBACK => "Feedback".into(),
            GROUP_OUTPUT => "Output".into(),
            _ => format!("Tap {}", g - NUM_GLOBAL_GROUPS + 1),
        }
    }

    fn group_summary(&self, g: usize) -> String {
        match g {
            GROUP_INPUT => self.source_name(),
            GROUP_TIMING => format!(
                "{:.0}/beat, {:.0}ms, {}",
                self.grid_value(),
                self.beat_ms(),
                GROOVE_NAMES[self.params.groove_type.load(Ordering::Relaxed) as usize % GROOVE_NAMES.len()]
            ),
            GROUP_FEEDBACK => {
                let idx = self.params.feedback_tap.load(Ordering::Relaxed);
                let tap_label = if idx >= NUM_TAPS { "All".to_string() } else { format!("Tap {}", idx + 1) };
                format!("{:.0}%, {}", self.params.feedback.get() * 100.0, tap_label)
            }
            GROUP_OUTPUT => format!("{:+} st, {:.0}% wet", self.params.global_pitch.load(Ordering::Relaxed), self.params.dry_wet.get() * 100.0),
            _ => {
                let t = &self.params.taps[g - NUM_GLOBAL_GROUPS];
                if t.mute.load(Ordering::Relaxed) {
                    "muted".into()
                } else {
                    format!("{:.0}%, {:+} st", t.level.get() * 100.0, t.pitch.load(Ordering::Relaxed))
                }
            }
        }
    }

    fn beat_ms(&self) -> f32 {
        MIN_BEAT_MS + self.params.time.get().clamp(0.0, 1.0) * (MAX_BEAT_MS - MIN_BEAT_MS)
    }

    fn grid_value(&self) -> f32 {
        GRID_VALUES[self.params.grid.load(Ordering::Relaxed) % GRID_VALUES.len()]
    }

    fn source_name(&self) -> String {
        self.audio_bus.source_name(self.params.source.load(Ordering::Relaxed))
    }

    fn leaf_name(&self, sel: Selection) -> String {
        match sel {
            Selection::Source => "Source".into(),
            Selection::Grid => "Grid".into(),
            Selection::Time => "Time".into(),
            Selection::GrooveType => "Groove Type".into(),
            Selection::GrooveAmount => "Groove Amt".into(),
            Selection::Feedback => "Feedback".into(),
            Selection::FeedbackTap => "Feedback Tap#".into(),
            Selection::FeedbackTone => "Feedback Tone".into(),
            Selection::FeedbackPitch => "Feedback Pitch".into(),
            Selection::GlobalPitch => "Pitch Shift".into(),
            Selection::DryWet => "Dry/Wet".into(),
            Selection::Level => "Level".into(),
            Selection::Tap(_, field) => match field {
                TapField::Mute => "Mute".into(),
                TapField::Level => "Level".into(),
                TapField::Pan => "Pan".into(),
                TapField::Pitch => "Pitch Shift".into(),
                TapField::FilterType => "Filter Type".into(),
                TapField::FilterCutoff => "Filter Cut".into(),
                TapField::FilterQ => "Filter Q".into(),
            },
        }
    }

    fn leaf_value(&self, sel: Selection) -> String {
        match sel {
            Selection::Source => self.source_name(),
            Selection::Grid => format!("{:.0}/beat", self.grid_value()),
            Selection::Time => format!("{:.0} ms ({:.0} BPM)", self.beat_ms(), 60_000.0 / self.beat_ms()),
            Selection::GrooveType => GROOVE_NAMES[self.params.groove_type.load(Ordering::Relaxed) as usize % GROOVE_NAMES.len()].into(),
            Selection::GrooveAmount => format!("{:.0}%", self.params.groove_amount.get() * 100.0),
            Selection::Feedback => format!("{:.0}%", self.params.feedback.get() * 100.0),
            Selection::FeedbackTap => {
                let idx = self.params.feedback_tap.load(Ordering::Relaxed);
                if idx >= NUM_TAPS { "All".into() } else { format!("Tap {}", idx + 1) }
            }
            Selection::FeedbackTone => {
                let tone = self.params.feedback_tone.get();
                if tone.abs() < 0.02 {
                    "flat".into()
                } else if tone > 0.0 {
                    format!("HP {:.0}%", tone * 100.0)
                } else {
                    format!("LP {:.0}%", -tone * 100.0)
                }
            }
            Selection::FeedbackPitch => format!("{:+} st", self.params.feedback_pitch.load(Ordering::Relaxed)),
            Selection::GlobalPitch => format!("{:+} st", self.params.global_pitch.load(Ordering::Relaxed)),
            Selection::DryWet => format!("{:.0}%", self.params.dry_wet.get() * 100.0),
            Selection::Level => format!("{:.0}%", self.params.level.get() * 100.0),
            Selection::Tap(t, field) => {
                let tap = &self.params.taps[t];
                match field {
                    TapField::Mute => if tap.mute.load(Ordering::Relaxed) { "on".into() } else { "off".into() },
                    TapField::Level => format!("{:.0}%", tap.level.get() * 100.0),
                    TapField::Pan => {
                        let pan = tap.pan.get();
                        if pan.abs() < 0.02 { "C".into() } else if pan < 0.0 { format!("L{:.0}", -pan * 100.0) } else { format!("R{:.0}", pan * 100.0) }
                    }
                    TapField::Pitch => format!("{:+} st", tap.pitch.load(Ordering::Relaxed)),
                    TapField::FilterType => FILTER_TYPE_NAMES[tap.filter_type.load(Ordering::Relaxed) as usize % FILTER_TYPE_NAMES.len()].into(),
                    TapField::FilterCutoff => format!("{:.0} Hz", filter_hz(tap.filter_cutoff.get())),
                    TapField::FilterQ => format!("{:.0}%", tap.filter_q.get() * 100.0),
                }
            }
        }
    }

    fn edit(&mut self, sel: Selection, delta: i32) {
        if delta == 0 {
            return;
        }
        let sensitivity = self.sensitivity.get();
        let step = delta.signum();
        match sel {
            Selection::Source => {
                let cur = self.params.source.load(Ordering::Relaxed);
                self.params.source.store(self.audio_bus.cycle(cur, step), Ordering::Relaxed);
            }
            Selection::Grid => {
                let cur = self.params.grid.load(Ordering::Relaxed) as i32;
                self.params.grid.store((cur + step).rem_euclid(GRID_VALUES.len() as i32) as usize, Ordering::Relaxed);
            }
            Selection::Time => bump(&self.params.time, delta, sensitivity, 0.0, 1.0),
            Selection::GrooveType => {
                let cur = self.params.groove_type.load(Ordering::Relaxed) as i32;
                self.params.groove_type.store((cur + step).rem_euclid(GROOVE_NAMES.len() as i32) as u32, Ordering::Relaxed);
            }
            Selection::GrooveAmount => bump(&self.params.groove_amount, delta, sensitivity, 0.0, 1.0),
            Selection::Feedback => bump(&self.params.feedback, delta, sensitivity, 0.0, 0.95),
            Selection::FeedbackTap => {
                let cur = self.params.feedback_tap.load(Ordering::Relaxed) as i32;
                self.params.feedback_tap.store((cur + step).rem_euclid((NUM_TAPS + 1) as i32) as usize, Ordering::Relaxed);
            }
            Selection::FeedbackTone => bump(&self.params.feedback_tone, delta, sensitivity, -1.0, 1.0),
            Selection::FeedbackPitch => {
                let cur = self.params.feedback_pitch.load(Ordering::Relaxed);
                self.params.feedback_pitch.store((cur + step).clamp(-24, 24), Ordering::Relaxed);
            }
            Selection::GlobalPitch => {
                let cur = self.params.global_pitch.load(Ordering::Relaxed);
                self.params.global_pitch.store((cur + step).clamp(-24, 24), Ordering::Relaxed);
            }
            Selection::DryWet => bump(&self.params.dry_wet, delta, sensitivity, 0.0, 1.0),
            Selection::Level => bump(&self.params.level, delta, sensitivity, 0.0, 1.0),
            Selection::Tap(t, field) => {
                let tap = &self.params.taps[t];
                match field {
                    TapField::Mute => tap.mute.store(delta > 0, Ordering::Relaxed),
                    TapField::Level => bump(&tap.level, delta, sensitivity, 0.0, 1.0),
                    TapField::Pan => bump(&tap.pan, delta, sensitivity, -1.0, 1.0),
                    TapField::Pitch => {
                        let cur = tap.pitch.load(Ordering::Relaxed);
                        tap.pitch.store((cur + step).clamp(-16, 15), Ordering::Relaxed);
                    }
                    TapField::FilterType => {
                        let cur = tap.filter_type.load(Ordering::Relaxed) as i32;
                        tap.filter_type.store((cur + step).rem_euclid(FILTER_TYPE_NAMES.len() as i32) as u32, Ordering::Relaxed);
                    }
                    TapField::FilterCutoff => bump(&tap.filter_cutoff, delta, sensitivity, 0.0, 1.0),
                    TapField::FilterQ => bump(&tap.filter_q, delta, sensitivity, 0.0, 1.0),
                }
            }
        }
    }

    fn reset(&mut self, sel: Selection) {
        match sel {
            Selection::Source => self.params.source.store(crate::audio_bus::NO_SOURCE, Ordering::Relaxed),
            Selection::Grid => self.params.grid.store(3, Ordering::Relaxed),
            Selection::Time => self.params.time.set(0.3),
            Selection::GrooveType => self.params.groove_type.store(0, Ordering::Relaxed),
            Selection::GrooveAmount => self.params.groove_amount.set(0.0),
            Selection::Feedback => self.params.feedback.set(0.3),
            Selection::FeedbackTap => self.params.feedback_tap.store(NUM_TAPS, Ordering::Relaxed),
            Selection::FeedbackTone => self.params.feedback_tone.set(0.0),
            Selection::FeedbackPitch => self.params.feedback_pitch.store(0, Ordering::Relaxed),
            Selection::GlobalPitch => self.params.global_pitch.store(0, Ordering::Relaxed),
            Selection::DryWet => self.params.dry_wet.set(0.4),
            Selection::Level => self.params.level.set(0.8),
            Selection::Tap(t, field) => {
                let tap = &self.params.taps[t];
                match field {
                    TapField::Mute => tap.mute.store(false, Ordering::Relaxed),
                    TapField::Level => tap.level.set(0.7),
                    TapField::Pan => tap.pan.set(0.0),
                    TapField::Pitch => tap.pitch.store(0, Ordering::Relaxed),
                    TapField::FilterType => tap.filter_type.store(0, Ordering::Relaxed),
                    TapField::FilterCutoff => tap.filter_cutoff.set(0.7),
                    TapField::FilterQ => tap.filter_q.set(0.15),
                }
            }
        }
    }

    pub(crate) fn display_rows(&self) -> Vec<(String, String, bool)> {
        self.visible_rows()
            .iter()
            .map(|row| match row {
                Row::Group(g) => {
                    let arrow = if self.expanded[*g] { "v" } else { ">" };
                    (format!("{arrow} {}", self.group_name(*g)), self.group_summary(*g), true)
                }
                Row::Leaf(sel) => (self.leaf_name(*sel), self.leaf_value(*sel), false),
                Row::Stop => ("Stop Sound".to_string(), "Press".to_string(), false),
            })
            .collect()
    }

    pub(crate) fn selected_row(&self) -> usize {
        self.list.selected
    }

    pub(crate) fn windowed_rows(&mut self, visible: usize) -> (Vec<(String, String, bool)>, usize, bool, bool) {
        let rows = self.display_rows();
        if rows.is_empty() || visible == 0 {
            return (rows, 0, false, false);
        }
        let (start, end) = self.list.centered_scroll_window(visible, rows.len());
        let window = rows[start..end].to_vec();
        (window, self.list.selected - start, start > 0, end < rows.len())
    }

    /// The real "tap map" -- each of the 16 taps' actual GRID+GROOVE-
    /// adjusted delay time, LEVEL, PAN and MUTE state, computed
    /// on-demand from the same params (and the same delay-time
    /// formula) `RainmakerProcessor::process` uses every block. See
    /// `RainmakerVisual` for field meanings.
    pub(crate) fn output_visual(&self) -> RainmakerVisual {
        let beat_ms = self.beat_ms();
        let grid = self.grid_value();
        let groove_type = self.params.groove_type.load(Ordering::Relaxed);
        let groove_amount = self.params.groove_amount.get();

        // Same nominal_ms/groove/delay_ms formula as
        // `RainmakerProcessor::process`'s `tap_snaps` -- kept in sync
        // deliberately since both read from the same live params.
        let delay_ms: Vec<f32> = (0..NUM_TAPS)
            .map(|t| {
                let nominal_ms = beat_ms * (t as f32 + 1.0) / grid;
                let groove = groove_factor(groove_type, groove_amount, t, NUM_TAPS);
                (nominal_ms * groove).clamp(0.1, MAX_TAP_MS)
            })
            .collect();
        let max_delay_ms = delay_ms.iter().cloned().fold(0.0f32, f32::max).max(0.0001);

        let taps = (0..NUM_TAPS)
            .map(|t| {
                let tap = &self.params.taps[t];
                (delay_ms[t] / max_delay_ms, tap.level.get().clamp(0.0, 1.0), tap.pan.get().clamp(-1.0, 1.0), tap.mute.load(Ordering::Relaxed))
            })
            .collect();

        RainmakerVisual {
            groove_name: GROOVE_NAMES[groove_type as usize % GROOVE_NAMES.len()].to_string(),
            groove_amount,
            grid_label: format!("{:.0}/beat", grid),
            beats_spanned: max_delay_ms / beat_ms.max(0.0001),
            taps,
        }
    }
}

fn bump(value: &AtomicF32, delta: i32, sensitivity: f32, min: f32, max: f32) {
    let next = (value.get() + accelerate(delta) * sensitivity * 0.01).clamp(min, max);
    value.set(next);
}

impl RainmakerApp {
    /// Ranges match what `edit` clamps each control to.
    fn knob(&self, i: usize) -> Knob<'_> {
        let p = &self.params;
        match CONTROLS[i % CONTROLS.len()].0 {
            Selection::Time => Knob::F(&p.time, 0.0, 1.0),
            Selection::Feedback => Knob::F(&p.feedback, 0.0, 0.95),
            Selection::DryWet => Knob::F(&p.dry_wet, 0.0, 1.0),
            Selection::GrooveAmount => Knob::F(&p.groove_amount, 0.0, 1.0),
            Selection::FeedbackTone => Knob::F(&p.feedback_tone, -1.0, 1.0),
            Selection::Level => Knob::F(&p.level, 0.0, 1.0),
            Selection::GlobalPitch => Knob::I(&p.global_pitch, -24, 24),
            Selection::GrooveType => Knob::U(&p.groove_type, GROOVE_NAMES.len() as u32),
            Selection::FeedbackPitch => Knob::I(&p.feedback_pitch, -24, 24),
            _ => Knob::None,
        }
    }

    /// GRID and FEEDBACK:TAP# live in `AtomicUsize`s, which `Knob` has
    /// no variant for, so their position is worked out here: (atomic,
    /// number of choices).
    fn usize_choice(&self, i: usize) -> Option<(&AtomicUsize, usize)> {
        match CONTROLS[i % CONTROLS.len()].0 {
            Selection::Grid => Some((&self.params.grid, GRID_VALUES.len())),
            Selection::FeedbackTap => Some((&self.params.feedback_tap, NUM_TAPS + 1)),
            _ => None,
        }
    }
}

impl PlayHost for RainmakerApp {
    fn kit_control_count(&self) -> usize {
        CONTROLS.len()
    }
    fn kit_label(&self, i: usize) -> String {
        CONTROLS[i % CONTROLS.len()].1.to_string()
    }
    fn kit_value(&self, i: usize) -> String {
        self.leaf_value(CONTROLS[i % CONTROLS.len()].0)
    }
    fn kit_norm(&self, i: usize) -> Option<f32> {
        match self.usize_choice(i) {
            Some((a, n)) => Some((a.load(Ordering::Relaxed) % n) as f32 / (n - 1) as f32),
            None => self.knob(i).norm(),
        }
    }
    fn kit_stepped(&self, i: usize) -> bool {
        self.usize_choice(i).is_some() || self.knob(i).stepped()
    }
    fn kit_edit(&mut self, i: usize, delta: i32) {
        self.edit(CONTROLS[i % CONTROLS.len()].0, delta);
    }
    fn kit_reset(&mut self, i: usize) {
        self.reset(CONTROLS[i % CONTROLS.len()].0);
    }
    fn kit_set_norm(&mut self, i: usize, v: f32) {
        match self.usize_choice(i) {
            Some((a, n)) => a.store((v.clamp(0.0, 1.0) * (n - 1) as f32).round() as usize, Ordering::Relaxed),
            None => self.knob(i).set(v),
        }
    }
    fn kit_line(&self) -> String {
        // An effect with nothing patched in is silent whatever the knobs
        // do -- say so rather than show timings for an empty delay line.
        if self.params.source.load(Ordering::Relaxed) == crate::audio_bus::NO_SOURCE {
            "R1: pick a Source".into()
        } else {
            self.group_summary(GROUP_TIMING)
        }
    }
}

impl App for RainmakerApp {
    fn controller_settings(&self) -> Option<Vec<crate::app::Setting>> {
        Some(
            self.controller_entries()
                .into_iter()
                .map(|(g, sel)| {
                    let group: String = self.group_name(g).to_string();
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

            self.list.selected = self
                .visible_rows()
                .iter()
                .position(|r| matches!(r,Row::Leaf(s) if *s==sel))
                .unwrap_or(self.list.selected);
        }
    }

    fn needs_background_audio(&self) -> bool { self.params.source.load(Ordering::Relaxed) != crate::audio_bus::NO_SOURCE }
    fn play_surface(&self) -> bool { true }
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
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        crate::app::play_kit::adjust_in(self, index, delta)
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
    fn tick(&mut self, input: &Input) {
        // The play view takes the knobs and D-pad first; in the menu
        // they pass straight through to the list below.
        let mut play = std::mem::take(&mut self.kit);
        let step = play.tick(self, input);
        self.kit = play;
        let input = &step.input;
        let rows = self.visible_rows();
        self.list.navigate_input(input, rows.len(), self.nav_speed.get() as i32);
        let current = rows.get(self.list.selected).copied();

        if input.knob1_press {
            if let Some(Row::Group(g)) = current {
                self.expanded[g] = true; // menus scroll, they don't collapse
            }
        }
        if matches!(current, Some(Row::Stop)) && (input.knob2_press || input.knob2 != 0) {
            crate::app::request_stop();
        }
        if let Some(Row::Leaf(sel)) = current {
            self.edit(sel, input.knob2);
            if input.knob2_press {
                self.reset(sel);
            }
        }
    }

    fn slint_extra(&mut self) -> crate::app::SlintExtra {
        let v = self.output_visual();
        crate::app::SlintExtra::Rainmaker(crate::app::RainmakerExtra {
            groove_name: v.groove_name,
            groove_amount: v.groove_amount,
            grid_label: v.grid_label,
            beats_spanned: v.beats_spanned,
            taps: v.taps,
        })
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        let sample_rate = 48000.0;
        let buf_len = (MAX_DELAY_SECONDS * sample_rate) as usize;
        Some(Box::new(RainmakerProcessor {
            params: Arc::clone(&self.params),
            audio_bus: Arc::clone(&self.audio_bus),
            buffer: vec![0.0; buf_len],
            write_pos: 0,
            tap_read_pos: [0.0; NUM_TAPS],
            tap_filter_state: [(0.0, 0.0); NUM_TAPS],
            feedback_read_pos: 0.0,
            feedback_tone_state: 0.0,
        }))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        Rectangle::new(Point::new(0, 0), Size::new(WIDTH as u32, HEIGHT as u32))
            .into_styled(PrimitiveStyle::with_fill(RAINMAKER_BG))
            .draw(fb)
            .ok();

        let title = MonoTextStyle::new(&SPLEEN_16X32, RAINMAKER_TITLE);
        Text::new("Rainmaker", Point::new(16, 26), title).draw(fb).ok();
        let dim = MonoTextStyle::new(&SPLEEN_6X12, RAINMAKER_DIM);
        let rows = self.visible_rows();
        let display_rows: Vec<(String, String)> = rows
            .iter()
            .map(|row| match row {
                Row::Group(g) => {
                    let arrow = if self.expanded[*g] { "v" } else { ">" };
                    (format!("{arrow} {}", self.group_name(*g)), self.group_summary(*g))
                }
                Row::Leaf(sel) => (format!("    {}", self.leaf_name(*sel)), self.leaf_value(*sel)),
                Row::Stop => ("    Stop Sound".to_string(), "Press".to_string()),
            })
            .collect();
        if self.kit.menu {
            self.list.draw_themed(fb, 16, 56, 22, 10, &display_rows, RAINMAKER_BG, RAINMAKER_DIM, RAINMAKER_ACCENT);
        } else if let Some(col) = self.play_column() {
            let pal = kit::draw::Palette { bg: RAINMAKER_BG, ink: RAINMAKER_TITLE, accent: RAINMAKER_ACCENT, dim: RAINMAKER_DIM, faint: RAINMAKER_FAINT };
            kit::draw::column(fb, &col, 16, 40, 350, 285, pal);
            Text::new("L/R: time / feedback   U/D: grid   R1: menu", Point::new(16, 340), dim).draw(fb).ok();
        }
    }

    fn slint_row_shapes(&self) -> Vec<crate::app::RowShape> {
        crate::app::play_kit::shapes_of(self, &self.slint_rows())
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        self.display_rows()
    }
    fn slint_selected(&self) -> usize {
        self.selected_row()
    }
    fn slint_windowed_rows(&mut self, visible: usize) -> (Vec<(String, String, bool)>, usize, bool, bool) {
        self.windowed_rows(visible)
    }
}

/// A cheap, deterministic (not time-seeded) per-tap pseudo-random unit
/// value -- used by the Random groove type so the same tap number
/// always gets the same jitter within a session, rather than a value
/// that changes on its own (which would not be "randomization" so
/// much as noise).
fn tap_hash(i: usize) -> f32 {
    let mut x = (i as u32).wrapping_mul(2_654_435_761).wrapping_add(1);
    x ^= x >> 15;
    x = x.wrapping_mul(0x85eb_ca6b);
    x ^= x >> 13;
    x as f32 / u32::MAX as f32
}

/// How far a tap's nominal (grid-even) delay time is perturbed by the
/// selected groove, blended by `amount` (0 = the nominal "Straight"
/// spacing, 1 = the full pattern) -- see module doc comment.
fn groove_factor(groove_type: u32, amount: f32, tap_index: usize, num_taps: usize) -> f32 {
    let amount = amount.clamp(0.0, 1.0);
    match groove_type % 6 {
        0 => 1.0, // Straight
        1 => {
            // Swing: odd-numbered taps land late, even land slightly early.
            let base = if tap_index % 2 == 1 { 1.5 } else { 0.75 };
            1.0 + (base - 1.0) * amount
        }
        2 => {
            // Hard Swing: a more extreme version of the above.
            let base = if tap_index % 2 == 1 { 2.0 } else { 0.4 };
            1.0 + (base - 1.0) * amount
        }
        3 => {
            // Accelerando: later taps compress together.
            let t = tap_index as f32 / (num_taps.max(2) - 1) as f32;
            1.0 - t * 0.6 * amount
        }
        4 => {
            // Ritardando: later taps spread further apart.
            let t = tap_index as f32 / (num_taps.max(2) - 1) as f32;
            1.0 + t * 0.8 * amount
        }
        _ => {
            // Random: deterministic per-tap jitter.
            let r = tap_hash(tap_index) * 2.0 - 1.0;
            1.0 + r * 0.5 * amount
        }
    }
}

/// Equal-power stereo pan gains for `pan` in -1 (hard left) .. +1
/// (hard right).
fn pan_gains(pan: f32) -> (f32, f32) {
    let theta = (pan.clamp(-1.0, 1.0) + 1.0) * 0.25 * std::f32::consts::PI;
    (theta.cos(), theta.sin())
}

/// A real one-pole lowpass/highpass tilt filter -- `tone` < 0 leans
/// toward the lowpassed signal, `tone` > 0 toward the highpassed
/// signal, 0 passes flat. Matches the real module's FEEDBACK TONE
/// control.
fn tone_filter(state: &mut f32, input: f32, tone: f32) -> f32 {
    const COEFF: f32 = 0.2;
    *state += COEFF * (input - *state);
    let low = *state;
    let high = input - low;
    if tone >= 0.0 {
        input * (1.0 - tone) + high * tone
    } else {
        input * (1.0 + tone) + low * (-tone)
    }
}

/// A Chamberlin state-variable filter step -- gives lowpass,
/// bandpass, and highpass outputs simultaneously from one real 2nd-
/// order structure, matching the real module's per-tap multi-mode
/// filter.
fn svf_step(state: &mut (f32, f32), input: f32, f: f32, q: f32) -> (f32, f32, f32) {
    let (mut low, mut band) = *state;
    let high = input - low - q * band;
    band += f * high;
    low += f * band;
    *state = (low, band);
    (low, band, high)
}

struct RainmakerProcessor {
    params: Arc<Params>,
    audio_bus: Arc<AudioBus>,
    buffer: Vec<f32>,
    write_pos: usize,
    /// Each tap's own fractional read position into `buffer` --
    /// advances at a pitch-shifted rate (not locked 1:1 to the write
    /// head), the same "read a delay line back faster/slower than you
    /// wrote it" trick a real pitched delay tap uses.
    tap_read_pos: [f32; NUM_TAPS],
    /// Per-tap (lowpass, bandpass) state for `svf_step`.
    tap_filter_state: [(f32, f32); NUM_TAPS],
    /// The feedback path's own independent pitch-shifted read head
    /// (only used when the feedback source is a specific tap, not
    /// "All" -- see module doc comment).
    feedback_read_pos: f32,
    feedback_tone_state: f32,
}

impl AudioProcessor for RainmakerProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        for out in buffer.iter_mut() {
            *out = 0.0;
        }

        let source_idx = self.params.source.load(Ordering::Relaxed);
        let tapped = self.audio_bus.get(source_idx).map(|b| b.lock().unwrap().clone());
        let buf_len = self.buffer.len();

        let beat_ms = MIN_BEAT_MS + self.params.time.get().clamp(0.0, 1.0) * (MAX_BEAT_MS - MIN_BEAT_MS);
        let grid = GRID_VALUES[self.params.grid.load(Ordering::Relaxed) % GRID_VALUES.len()];
        let groove_type = self.params.groove_type.load(Ordering::Relaxed);
        let groove_amount = self.params.groove_amount.get();
        let feedback_level = self.params.feedback.get().clamp(0.0, 0.95);
        let feedback_tap_idx = self.params.feedback_tap.load(Ordering::Relaxed);
        let feedback_tone = self.params.feedback_tone.get().clamp(-1.0, 1.0);
        let feedback_pitch_rate = 2f32.powf(self.params.feedback_pitch.load(Ordering::Relaxed) as f32 / 12.0);
        let global_pitch = self.params.global_pitch.load(Ordering::Relaxed) as f32;
        let dry_wet = self.params.dry_wet.get().clamp(0.0, 1.0);
        let level = self.params.level.get().clamp(0.0, 1.0);

        // Snapshot per-tap params once per block (cheap, and avoids
        // sixteen atomic loads per sample per field).
        struct TapSnap {
            mute: bool,
            level: f32,
            pan: (f32, f32),
            pitch_rate: f32,
            delay_ms: f32,
            filter_type: u32,
            filter_f: f32,
            filter_q: f32,
        }
        let tap_snaps: Vec<TapSnap> = (0..NUM_TAPS)
            .map(|t| {
                let tap = &self.params.taps[t];
                let nominal_ms = beat_ms * (t as f32 + 1.0) / grid;
                let groove = groove_factor(groove_type, groove_amount, t, NUM_TAPS);
                let delay_ms = (nominal_ms * groove).clamp(0.1, MAX_TAP_MS);
                let semis = tap.pitch.load(Ordering::Relaxed) as f32 + global_pitch;
                let cutoff_hz = filter_hz(tap.filter_cutoff.get());
                let f = (2.0 * std::f32::consts::PI * cutoff_hz / sample_rate).sin().clamp(0.0, 1.9);
                let q = (2.0 - 1.9 * tap.filter_q.get().clamp(0.0, 1.0)).clamp(0.05, 2.0);
                TapSnap {
                    mute: tap.mute.load(Ordering::Relaxed),
                    level: tap.level.get().clamp(0.0, 1.0),
                    pan: pan_gains(tap.pan.get()),
                    pitch_rate: 2f32.powf(semis / 12.0),
                    delay_ms,
                    filter_type: tap.filter_type.load(Ordering::Relaxed),
                    filter_f: f,
                    filter_q: q,
                }
            })
            .collect();

        let frames = buffer.len() / channels.max(1);
        let mut left = vec![0.0f32; frames];
        let mut right = vec![0.0f32; frames];
        let mut mono = vec![0.0f32; frames];

        for n in 0..frames {
            let dry = tapped.as_ref().and_then(|b| b.get(n % b.len().max(1)).copied()).unwrap_or(0.0);

            let mut left_sum = 0.0f32;
            let mut right_sum = 0.0f32;
            let mut post_mix_sum = 0.0f32;
            let mut feedback_source_raw = 0.0f32;

            for (t, snap) in tap_snaps.iter().enumerate() {
                let delay_samples = snap.delay_ms * 0.001 * sample_rate;

                // Raw (un-pitched) delay-line read at this tap's exact
                // nominal position -- what the manual's numbered
                // FEEDBACK:TAP# sources reads from.
                let raw_idx = (self.write_pos as f32 - delay_samples).rem_euclid(buf_len as f32);
                let ri0 = raw_idx as usize % buf_len;
                let ri1 = (ri0 + 1) % buf_len;
                let raw_frac = raw_idx - ri0 as f32;
                let raw_value = self.buffer[ri0] * (1.0 - raw_frac) + self.buffer[ri1] * raw_frac;
                if t == feedback_tap_idx {
                    feedback_source_raw = raw_value;
                }

                // This tap's own pitch-shifted read head -- advances
                // at `pitch_rate`, gently pulled toward the position
                // it "should" be at so a knob change re-centers
                // smoothly instead of drifting forever out of sync.
                self.tap_read_pos[t] = (self.tap_read_pos[t] + snap.pitch_rate).rem_euclid(buf_len as f32);
                let mut diff = raw_idx - self.tap_read_pos[t];
                if diff > buf_len as f32 / 2.0 {
                    diff -= buf_len as f32;
                } else if diff < -(buf_len as f32) / 2.0 {
                    diff += buf_len as f32;
                }
                self.tap_read_pos[t] = (self.tap_read_pos[t] + diff * 0.001).rem_euclid(buf_len as f32);
                let idx = self.tap_read_pos[t];
                let i0 = idx as usize % buf_len;
                let i1 = (i0 + 1) % buf_len;
                let frac = idx - i0 as f32;
                let pitched_value = self.buffer[i0] * (1.0 - frac) + self.buffer[i1] * frac;

                let (low, band, high) = svf_step(&mut self.tap_filter_state[t], pitched_value, snap.filter_f, snap.filter_q);
                let filtered = match snap.filter_type % 4 {
                    1 => low,
                    2 => band,
                    3 => high,
                    _ => pitched_value,
                };

                let gain = if snap.mute { 0.0 } else { snap.level };
                let tap_out = filtered * gain;
                post_mix_sum += tap_out;
                left_sum += tap_out * snap.pan.0;
                right_sum += tap_out * snap.pan.1;
            }

            // --- Feedback path ---
            let feedback_signal = if feedback_tap_idx >= NUM_TAPS {
                // "All": post-filter, post-tap-mix output. No pitch
                // shift applied here -- documented real-module quirk.
                post_mix_sum
            } else {
                // A specific tap: the raw (un-pitched) delay-line tap,
                // through its own independent pitch shifter.
                let target = (self.write_pos as f32 - tap_snaps[feedback_tap_idx].delay_ms * 0.001 * sample_rate).rem_euclid(buf_len as f32);
                self.feedback_read_pos = (self.feedback_read_pos + feedback_pitch_rate).rem_euclid(buf_len as f32);
                let mut diff = target - self.feedback_read_pos;
                if diff > buf_len as f32 / 2.0 {
                    diff -= buf_len as f32;
                } else if diff < -(buf_len as f32) / 2.0 {
                    diff += buf_len as f32;
                }
                self.feedback_read_pos = (self.feedback_read_pos + diff * 0.001).rem_euclid(buf_len as f32);
                let fi0 = self.feedback_read_pos as usize % buf_len;
                let fi1 = (fi0 + 1) % buf_len;
                let ffrac = self.feedback_read_pos - fi0 as f32;
                let _ = feedback_source_raw; // computed above for reference/consistency
                self.buffer[fi0] * (1.0 - ffrac) + self.buffer[fi1] * ffrac
            };
            let toned = tone_filter(&mut self.feedback_tone_state, feedback_signal, feedback_tone);

            self.buffer[self.write_pos] = (dry + toned * feedback_level).clamp(-4.0, 4.0);
            self.write_pos = (self.write_pos + 1) % buf_len;

            let wet_l = left_sum;
            let wet_r = right_sum;
            let out_l = ((dry * (1.0 - dry_wet) + wet_l * dry_wet) * level).tanh();
            let out_r = ((dry * (1.0 - dry_wet) + wet_r * dry_wet) * level).tanh();
            left[n] = out_l;
            right[n] = out_r;
            mono[n] = (out_l + out_r) * 0.5;
        }

        for (n, out) in buffer.chunks_mut(channels.max(1)).enumerate() {
            if out.len() >= 2 {
                out[0] = left[n];
                out[1] = right[n];
                for ch in out.iter_mut().skip(2) {
                    *ch = mono[n];
                }
            } else if let Some(ch) = out.first_mut() {
                *ch = mono[n];
            }
        }
        *self.params.bus_out.lock().unwrap() = mono;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new_app() -> (RainmakerApp, Arc<AudioBus>) {
        let sensitivity = Arc::new(AtomicF32::new(0.1));
        let nav_speed = Arc::new(AtomicF32::new(6.0));
        let modbus = Arc::new(ModBus::new());
        let audio_bus = Arc::new(AudioBus::new());
        let mixer_bus = Arc::new(MixerBus::new());
        let app = RainmakerApp::new(sensitivity, nav_speed, modbus, Arc::clone(&audio_bus), mixer_bus);
        (app, audio_bus)
    }

    #[test]
    fn no_source_is_silence_not_a_panic() {
        let (mut app, _audio_bus) = new_app();
        let mut processor = app.audio_processor().unwrap();
        let mut buffer = vec![0.0f32; 512 * 2];
        processor.process(&mut buffer, 2, 48000.0);
        assert!(buffer.iter().all(|&s| s == 0.0));
    }

    /// A transient into the delay must reappear later out of multiple
    /// taps (a real echo), not just vanish.
    #[test]
    fn an_impulse_produces_delayed_echoes() {
        let (mut app, audio_bus) = new_app();
        let source = audio_bus.register("Source");
        app.params.source.store(1, Ordering::Relaxed); // Rainmaker registers its own bus first (index 0) -- "Source" lands at 1.
        app.params.time.set(0.1);
        app.params.dry_wet.set(1.0);
        app.params.feedback.set(0.3);
        for t in app.params.taps.iter() {
            t.level.set(1.0);
            t.pitch.store(0, Ordering::Relaxed);
        }

        let mut processor = app.audio_processor().unwrap();
        let mut buffer = vec![0.0f32; 512 * 2];

        // One block of a loud impulse, then silence.
        *source.lock().unwrap() = vec![1.0; 512];
        processor.process(&mut buffer, 2, 48000.0);
        *source.lock().unwrap() = vec![0.0; 512];

        let mut later_peak = 0.0f32;
        for _ in 0..60 {
            processor.process(&mut buffer, 2, 48000.0);
            later_peak = later_peak.max(buffer.iter().fold(0.0f32, |m, &s| m.max(s.abs())));
        }
        assert!(later_peak > 0.01, "expected the impulse to echo back out of the delay taps, got peak {later_peak}");
    }

    /// Changing GRID (taps/beat) must actually change how far apart
    /// the taps land in time -- not just be a cosmetic label.
    #[test]
    fn grid_changes_tap_spacing() {
        let (mut app, audio_bus) = new_app();
        let source = audio_bus.register("Source");
        app.params.source.store(1, Ordering::Relaxed);
        app.params.time.set(0.1); // beat_ms = 168ms, well within the test's search window at every GRID
        app.params.dry_wet.set(1.0);
        app.params.feedback.set(0.0);
        for t in app.params.taps.iter() {
            t.level.set(1.0);
        }
        // Only tap #1 audible, so its arrival time is unambiguous.
        for t in app.params.taps.iter().skip(1) {
            t.mute.store(true, Ordering::Relaxed);
        }

        let arrival = |grid_idx: usize, app: &mut RainmakerApp| -> usize {
            app.params.grid.store(grid_idx, Ordering::Relaxed);
            let mut processor = app.audio_processor().unwrap();
            let mut buffer = vec![0.0f32; 64 * 2];
            *source.lock().unwrap() = vec![1.0; 64];
            processor.process(&mut buffer, 2, 48000.0);
            *source.lock().unwrap() = vec![0.0; 64];
            for block in 0..400 {
                processor.process(&mut buffer, 2, 48000.0);
                if buffer.iter().any(|&s| s.abs() > 0.01) {
                    return block;
                }
            }
            usize::MAX
        };

        let arrival_grid1 = arrival(0, &mut app); // GRID = 1 tap/beat -> longest spacing
        let arrival_grid16 = arrival(7, &mut app); // GRID = 16 taps/beat -> shortest spacing
        assert!(arrival_grid1 < usize::MAX && arrival_grid16 < usize::MAX, "expected the echo to arrive at both grid settings");
        assert!(arrival_grid1 > arrival_grid16, "a smaller GRID should space tap #1 further out (arrived at block {arrival_grid1}) than a larger GRID (block {arrival_grid16})");
    }

    /// A muted tap must not contribute to the wet signal.
    #[test]
    fn a_muted_tap_produces_no_wet_output() {
        let (mut app, audio_bus) = new_app();
        let source = audio_bus.register("Source");
        app.params.source.store(1, Ordering::Relaxed);
        app.params.dry_wet.set(1.0); // fully wet -- only tap output should be audible
        app.params.feedback.set(0.0);
        for t in app.params.taps.iter() {
            t.mute.store(true, Ordering::Relaxed);
        }

        let mut processor = app.audio_processor().unwrap();
        let mut buffer = vec![0.0f32; 512 * 2];
        *source.lock().unwrap() = vec![0.9; 512];
        for _ in 0..40 {
            processor.process(&mut buffer, 2, 48000.0);
        }
        assert!(buffer.iter().all(|&s| s == 0.0), "expected silence with every tap muted and dry_wet fully wet");
    }

    /// Maximum feedback, all taps active, full resonance -- must never
    /// blow up.
    #[test]
    fn max_feedback_stays_bounded_and_finite() {
        let (mut app, audio_bus) = new_app();
        let source = audio_bus.register("Source");
        app.params.source.store(1, Ordering::Relaxed);
        *source.lock().unwrap() = vec![0.9; 512];
        app.params.feedback.set(0.95);
        app.params.dry_wet.set(1.0);
        app.params.level.set(1.0);
        for t in app.params.taps.iter() {
            t.level.set(1.0);
            t.filter_q.set(1.0);
        }

        let mut processor = app.audio_processor().unwrap();
        let mut buffer = vec![0.0f32; 512 * 2];
        for _ in 0..300 {
            processor.process(&mut buffer, 2, 48000.0);
        }
        assert!(buffer.iter().all(|s| s.is_finite()));
        let peak = buffer.iter().fold(0.0f32, |m, &s| m.max(s.abs()));
        assert!(peak <= 1.0001, "expected soft-clipped output, got peak {peak}");
    }

    #[test]
    fn republishes_its_output_on_the_audio_bus() {
        let (mut app, audio_bus) = new_app();
        let source = audio_bus.register("Source");
        app.params.source.store(1, Ordering::Relaxed);
        *source.lock().unwrap() = vec![0.5; 256];

        let mut processor = app.audio_processor().unwrap();
        let mut buffer = vec![0.0f32; 256 * 2];
        processor.process(&mut buffer, 2, 48000.0);
        let published = app.params.bus_out.lock().unwrap();
        assert_eq!(published.len(), 256);
    }

    /// A tap panned hard left must not leak into the right channel
    /// (real stereo panning, not a cosmetic knob).
    #[test]
    fn hard_panned_tap_stays_out_of_the_opposite_channel() {
        let (mut app, audio_bus) = new_app();
        let source = audio_bus.register("Source");
        app.params.source.store(1, Ordering::Relaxed);
        app.params.dry_wet.set(1.0);
        app.params.feedback.set(0.0);
        for (i, t) in app.params.taps.iter().enumerate() {
            if i == 0 {
                t.level.set(1.0);
                t.pan.set(-1.0); // hard left
            } else {
                t.mute.store(true, Ordering::Relaxed);
            }
        }

        let mut processor = app.audio_processor().unwrap();
        let mut buffer = vec![0.0f32; 512 * 2];
        *source.lock().unwrap() = vec![0.9; 512];
        let mut peak_l = 0.0f32;
        let mut peak_r = 0.0f32;
        for _ in 0..60 {
            processor.process(&mut buffer, 2, 48000.0);
            for frame in buffer.chunks(2) {
                peak_l = peak_l.max(frame[0].abs());
                peak_r = peak_r.max(frame[1].abs());
            }
        }
        assert!(peak_l > 0.01, "expected audible output in the left channel, got {peak_l}");
        assert!(peak_r < 0.001, "expected a hard-left-panned tap to stay out of the right channel, got {peak_r}");
    }

    /// The tap map must report 16 taps, each with the real level/pan/
    /// mute values that were set, and every time_fraction in 0..1.
    #[test]
    fn output_visual_reports_real_per_tap_state() {
        let (app, _audio_bus) = new_app();
        app.params.taps[0].level.set(0.42);
        app.params.taps[0].pan.set(-0.5);
        app.params.taps[1].mute.store(true, Ordering::Relaxed);

        let visual = app.output_visual();
        assert_eq!(visual.taps.len(), NUM_TAPS);
        let (frac0, level0, pan0, muted0) = visual.taps[0];
        assert!((level0 - 0.42).abs() < 1e-6, "expected tap 1's real level to be reflected, got {level0}");
        assert!((pan0 - (-0.5)).abs() < 1e-6, "expected tap 1's real pan to be reflected, got {pan0}");
        assert!(!muted0);
        let (_, _, _, muted1) = visual.taps[1];
        assert!(muted1, "expected tap 2's real mute state to be reflected");
        for (frac, _, _, _) in &visual.taps {
            assert!(*frac >= 0.0 && *frac <= 1.0001, "expected every tap time_fraction in 0..1, got {frac}");
        }
        // The furthest-out tap (the last one, at GRID's default with
        // no groove) always lands exactly at the normalized edge.
        assert!((visual.taps[NUM_TAPS - 1].0 - 1.0).abs() < 1e-3, "expected the furthest-out tap to normalize to time_fraction 1.0, got {}", visual.taps[NUM_TAPS - 1].0);
        let _ = frac0;
    }

    /// Changing GRID must change the tap map's relative spacing, the
    /// same real timing `grid_changes_tap_spacing` verifies at the
    /// audio level -- here checked via `output_visual` directly.
    #[test]
    fn output_visual_time_fractions_track_grid() {
        let (app, _audio_bus) = new_app();
        app.params.time.set(0.0); // shortest beat (MIN_BEAT_MS), so tap 16's delay never hits the MAX_TAP_MS clamp at either GRID below
        app.params.grid.store(0, Ordering::Relaxed); // 1 tap/beat: taps spread evenly, tap 1 = 1/16th of the way out
        let visual_grid1 = app.output_visual();
        app.params.grid.store(7, Ordering::Relaxed); // 16 taps/beat: identical relative spacing (still linear 1..16), so instead compare beats_spanned
        let visual_grid16 = app.output_visual();

        // At GRID=1, the 16-tap spread covers 16 beats; at GRID=16 it
        // covers exactly 1 beat -- a real, checkable consequence of
        // the GRID+TIME formula, not just a label change.
        assert!(visual_grid1.beats_spanned > visual_grid16.beats_spanned, "expected a smaller GRID to spread taps over more beats: grid1={}, grid16={}", visual_grid1.beats_spanned, visual_grid16.beats_spanned);
        assert!((visual_grid1.beats_spanned - 16.0).abs() < 0.01, "expected GRID=1 to span 16 beats, got {}", visual_grid1.beats_spanned);
        assert!((visual_grid16.beats_spanned - 1.0).abs() < 0.01, "expected GRID=16 to span 1 beat, got {}", visual_grid16.beats_spanned);
    }

    /// GROOVE amount must actually perturb the tap map's relative
    /// timing (not just a cosmetic label) for a groove type whose
    /// pattern isn't uniform across taps.
    #[test]
    fn output_visual_time_fractions_respond_to_groove() {
        let (app, _audio_bus) = new_app();
        app.params.groove_type.store(2, Ordering::Relaxed); // Hard Swing
        app.params.groove_amount.set(0.0);
        let straight = app.output_visual();
        app.params.groove_amount.set(1.0);
        let swung = app.output_visual();

        let differs = straight.taps.iter().zip(swung.taps.iter()).any(|(a, b)| (a.0 - b.0).abs() > 1e-4);
        assert!(differs, "expected GROOVE amount to change at least one tap's time_fraction");
    }

    fn pad(rank: usize) -> Input {
        Input { grid: std::array::from_fn(|k| k == kit::rank_pad(rank)), ..Default::default() }
    }

    #[test]
    fn opens_playable_knob1_turns_time_and_r1_opens_the_menu() {
        let (mut app, _bus) = new_app();
        assert!(app.play_column().is_some(), "play view first");
        let time = app.params.time.get();
        app.tick(&Input { knob1: 3, ..Default::default() });
        assert!(app.params.time.get() > time, "knob 1 is Time on the play view");
        app.tick(&Input { navigation_steps: -1, ..Default::default() });
        assert_eq!(app.params.grid.load(Ordering::Relaxed), 4, "D-pad up steps GRID (4/beat -> 6/beat)");
        app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
        assert!(app.play_column().is_none(), "R1 opens the full menu");
    }

    #[test]
    fn throws_push_feedback_and_grid_and_spring_back_exactly() {
        let (mut app, _bus) = new_app();
        app.tick(&pad(0));
        assert!((app.params.feedback.get() - 0.95).abs() < 1e-5, "FB MAX holds feedback at its ceiling");
        app.tick(&Input::default());
        assert!((app.params.feedback.get() - 0.3).abs() < 1e-5, "released: back to the knob's 30%");
        app.tick(&pad(3));
        assert_eq!(app.params.grid.load(Ordering::Relaxed), GRID_VALUES.len() - 1, "16/BEAT holds the densest grid");
        app.tick(&Input::default());
        assert_eq!(app.params.grid.load(Ordering::Relaxed), 3, "and puts the stepped GRID back exactly");
        app.tick(&pad(7));
        assert_eq!(app.params.global_pitch.load(Ordering::Relaxed), 12, "OCT UP");
        app.tick(&Input::default());
        assert_eq!(app.params.global_pitch.load(Ordering::Relaxed), 0);
    }
}

/// Builds the app from the shared services (see `AppContext` and
/// registry.rs) -- the one entry point the app registry needs, so this
/// file can be dropped in or removed without editing anything else.
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn crate::app::App> {
    Box::new(RainmakerApp::new(ctx.named("sensitivity"), ctx.named("nav_speed"), ctx.get(), ctx.get(), ctx.get()))
}
