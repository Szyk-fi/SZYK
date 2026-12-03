//! CV Tools: the device's control-voltage workbench. It makes CV (eight
//! lanes), shapes it, combines it, and sends it to any modulation input in
//! the build, which includes the 32 outputs of CV Out, the box that drives
//! the expander. So this app is where the expander's signals come from, and
//! it works just as well for modulating any app on the device.
//!
//! Per lane: a shared clock with a multiply/divide per lane, Ramp/Hump/
//! Square/Euclidean/S&H shapes, width, phase, slew, level, offset, invert,
//! scale quantizer, swing and human timing, and the logic between lanes
//! (Mix, Mask, AND, OR, XOR, NOT, Add, Sub). Also:
//!
//! * up to 320 lanes, one per expander jack (20 modules of 16), and a From
//!   jack source so an input jack can feed a lane (`set_jack_in`);
//! * more sources: Triangle, Sine, Smooth Random, a drawn 16-point Curve
//!   (sculpt your own), an AD Envelope, and a Follower that turns another
//!   app's audio into CV through the shared audio bus (so any instrument
//!   or effect on the device can drive CV);
//! * a second target per lane with its own amount (an attenuverter);
//! * Polarity (bipolar, positive or negative), because CV Out and many
//!   inputs only take 0..1;
//! * Sleep/Wake per lane, a Sync trigger, and a master level over all lanes;
//! * Logic can combine a lane with any other lane, not just a neighbour.
//!
//! The lanes run in the audio processor and write straight into the
//! ModBus, so they keep running whichever app is
//! on screen. Nothing here allocates or blocks on the audio thread: the
//! history is a pre-sized ring behind a `try_lock`.

use crate::app::play_kit::{self as kit, KitConfig, Knob, Layer, PlayHost, PlayKit, Routes, Throw};
use crate::app::{App, Input};
use crate::apps::cv_math::{euclidean_pattern, quantize, shape_value, MAX_EUCLID_STEPS};
use crate::apps::plaits::{ROOT_NAMES, SCALE_TYPES};
use crate::audio::AudioProcessor;
use crate::audio_bus::{AudioBus, NO_SOURCE};
use crate::display::{aa, FrameBuffer, HEIGHT, WIDTH};
use crate::modbus::{ModBus, ModCable, Patch};
use crate::paramlist::ParamList;
use crate::spleen_fonts::{SPLEEN_16X32, SPLEEN_6X12};
use crate::util::{accelerate, AtomicF32};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{Line, PrimitiveStyle, Rectangle};
use embedded_graphics::text::Text;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::Arc;

/// The slide (look "Patchbay"): `create()` sets it, so the older tests stay on the panel.
#[path = "cv_tools_slide.rs"]
pub mod slide;

/// Lanes start at sixteen; add as many as you need, up to this many. Every
/// lane is allocated up front so adding one never allocates on the audio
/// thread -- `Params::count` is how many are in use.
pub const MAX_LANES: usize = 320;
pub const DEFAULT_LANES: usize = 16;
const CURVE_PTS: usize = 16;
const HISTORY: usize = 150;
const MIN_BPM: f32 = 20.0;
const MAX_BPM: f32 = 300.0;
const DEFAULT_BPM: f32 = 120.0;
const MAX_SWING: f32 = 0.6;

const SOURCE_NAMES: [&str; 15] = [
    "Ramp Up", "Ramp Down", "Hump", "Square", "Triangle", "Sine", "Euclid", "S&H", "Smooth Random", "Curve", "Envelope", "Follower", "Manual", "From app", "From jack",
];
/// Expander jacks: 20 modules of 16, one lane each.
pub const JACKS_PER_MODULE: usize = 16;
pub const MODULES: usize = MAX_LANES / JACKS_PER_MODULE;
const S_HUMP: u32 = 2;
const S_SQUARE: u32 = 3;
const S_TRIANGLE: u32 = 4;
const S_SINE: u32 = 5;
const S_EUCLID: u32 = 6;
const S_SH: u32 = 7;
const S_SMOOTH: u32 = 8;
const S_CURVE: u32 = 9;
const S_ENVELOPE: u32 = 10;
const S_FOLLOWER: u32 = 11;
const S_MANUAL: u32 = 12;
/// Another app's published modulation output (Marbles X1, Tides, Turing...).
const S_FROM: u32 = 13;
/// An expander input jack (what the jack's driver last wrote with `set_jack_in`, -1..1).
const S_JACK: u32 = 14;

/// (label, multiplier of the master clock's quarter-note rate).
const CLOCK_MODS: [(&str, f32); 9] =
    [("/8", 0.125), ("/4", 0.25), ("/2", 0.5), ("x1", 1.0), ("x2", 2.0), ("x3", 3.0), ("x4", 4.0), ("x8", 8.0), ("x16", 16.0)];
const LOGIC_NAMES: [&str; 12] = ["Off", "Mix", "Mask", "AND", "OR", "XOR", "NOT", "Add", "Sub", "Mul", "Min", "Max"];
const POLARITY_NAMES: [&str; 3] = ["Bipolar", "Positive", "Negative"];
const CURVE_FILLS: [&str; 6] = ["Ramp", "Hump", "Stairs", "Random", "Flat", "Invert"];

/// Sources whose natural range is 0..1 rather than -1..1.
fn is_unipolar(source: u32) -> bool {
    matches!(source, S_ENVELOPE | S_FOLLOWER)
}

fn bump(value: &AtomicF32, delta: i32, sensitivity: f32, min: f32, max: f32) {
    let next = (value.get() + accelerate(delta) * sensitivity * (max - min) * 0.05).clamp(min, max);
    value.set(next);
}

/// An expander jack's name: module (1..20) and jack (1..16).
fn jack_name(j: usize) -> String {
    let j = j % MAX_LANES;
    format!("M{} J{}", j / JACKS_PER_MODULE + 1, j % JACKS_PER_MODULE + 1)
}

fn clock_mod_norm(idx: usize) -> f32 {
    idx as f32 / (CLOCK_MODS.len() - 1) as f32
}

fn source_norm(idx: u32) -> f32 {
    idx as f32 / (SOURCE_NAMES.len() - 1) as f32
}

/// How two lanes combine. `a` is this lane, `b` the lane it is combined
/// with; the gate operations treat anything above zero as high.
fn combine(op: u32, a: f32, b: f32) -> f32 {
    let hi = |x: f32| x > 0.0;
    let gate = |t: bool| if t { 1.0 } else { -1.0 };
    match op {
        1 => (a + b) * 0.5,
        2 => if hi(b) { a } else { 0.0 },
        3 => gate(hi(a) && hi(b)),
        4 => gate(hi(a) || hi(b)),
        5 => gate(hi(a) != hi(b)),
        6 => gate(!hi(b)),
        7 => (a + b).clamp(-1.0, 1.0),
        8 => (a - b).clamp(-1.0, 1.0),
        9 => a * b,
        10 => a.min(b),
        11 => a.max(b),
        _ => a,
    }
}

/// Seconds for a 0..1 time knob: 1 ms to about 4 s, exponential.
fn time_of(knob: f32) -> f32 {
    0.001 * 4000f32.powf(knob.clamp(0.0, 1.0))
}

#[derive(Clone, Copy, PartialEq)]
enum Selection {
    Bpm,
    Master,
    Lanes,
    Awake(usize),
    Source(usize),
    Target(usize),
    TargetInput(usize),
    Target2(usize),
    Target2Input(usize),
    Amount2(usize),
    ClockMod(usize),
    Width(usize),
    Phase(usize),
    EuclidSteps(usize),
    EuclidPulses(usize),
    EuclidRotation(usize),
    CurvePoint(usize),
    CurveValue(usize),
    CurveFill(usize),
    Attack(usize),
    Release(usize),
    Follow(usize),
    From(usize),
    Jack(usize),
    FollowGain(usize),
    Slew(usize),
    Level(usize),
    Offset(usize),
    Invert(usize),
    Polarity(usize),
    QuantizerOn(usize),
    QuantizerScale(usize),
    QuantizerRoot(usize),
    Swing(usize),
    Human(usize),
    Logic(usize),
    LogicWith(usize),
    Sync(usize),
}

#[derive(Clone, Copy)]
enum Row {
    Group(usize),
    Leaf(Selection),
}

struct Lane {
    awake: AtomicBool,
    source: AtomicU32,
    target: AtomicUsize, // 0 = none, else modbus index + 1
    target2: AtomicUsize,
    amount2: AtomicF32,
    clock_mod: AtomicUsize,
    width: AtomicF32,
    phase: AtomicF32,
    euclid_steps: AtomicU32,
    euclid_pulses: AtomicU32,
    euclid_rotation: AtomicU32,
    curve: [AtomicF32; CURVE_PTS],
    curve_at: AtomicUsize,
    attack: AtomicF32,
    release: AtomicF32,
    follow: AtomicUsize, // audio bus index, or NO_SOURCE
    from: AtomicUsize,   // ModBus source index, or NO_SOURCE
    jack: AtomicUsize,   // expander input jack, 0..MAX_LANES
    follow_gain: AtomicF32,
    slew: AtomicF32,
    level: AtomicF32,
    offset: AtomicF32,
    invert: AtomicBool,
    polarity: AtomicU32,
    quantizer_on: AtomicBool,
    quantizer_scale: AtomicU32,
    quantizer_root: AtomicU32,
    swing: AtomicF32,
    human: AtomicF32,
    logic: AtomicU32,
    logic_with: AtomicUsize,
    sync: AtomicBool,
    /// Live output, for the screen.
    monitor: AtomicF32,
    /// The last `HISTORY` outputs, a lock-free ring: the audio thread writes
    /// one entry per block and bumps `head`; the screen reads behind it. No
    /// mutex, so no dropped points when the screen is reading.
    history: [AtomicU32; HISTORY],
    head: AtomicUsize,
}

impl Lane {
    fn new(index: usize) -> Self {
        Self {
            awake: AtomicBool::new(true),
            source: AtomicU32::new(0),
            target: AtomicUsize::new(0),
            target2: AtomicUsize::new(0),
            amount2: AtomicF32::new(1.0),
            clock_mod: AtomicUsize::new(3), // x1
            width: AtomicF32::new(0.5),
            phase: AtomicF32::new(0.0),
            euclid_steps: AtomicU32::new(16),
            euclid_pulses: AtomicU32::new(4),
            euclid_rotation: AtomicU32::new(0),
            curve: std::array::from_fn(|i| AtomicF32::new(i as f32 / (CURVE_PTS - 1) as f32)),
            curve_at: AtomicUsize::new(0),
            attack: AtomicF32::new(0.1),
            release: AtomicF32::new(0.5),
            follow: AtomicUsize::new(NO_SOURCE),
            from: AtomicUsize::new(NO_SOURCE),
            jack: AtomicUsize::new(index),
            follow_gain: AtomicF32::new(0.5),
            slew: AtomicF32::new(0.0),
            level: AtomicF32::new(1.0),
            offset: AtomicF32::new(0.0),
            invert: AtomicBool::new(false),
            polarity: AtomicU32::new(0),
            quantizer_on: AtomicBool::new(false),
            quantizer_scale: AtomicU32::new(0),
            quantizer_root: AtomicU32::new(0),
            swing: AtomicF32::new(0.0),
            human: AtomicF32::new(0.0),
            logic: AtomicU32::new(0),
            logic_with: AtomicUsize::new(if index == 0 { 1 } else { index - 1 }),
            sync: AtomicBool::new(false),
            monitor: AtomicF32::new(0.0),
            history: std::array::from_fn(|_| AtomicU32::new(0)),
            head: AtomicUsize::new(0),
        }
    }
}

struct Params {
    running: AtomicBool,
    bpm: AtomicF32,
    master: AtomicF32,
    lanes: Vec<Lane>,
    /// How many lanes are in use (1..=MAX_LANES).
    count: AtomicUsize,
    /// What each expander input jack reads (-1..1), written by the jack's driver, read by a From jack lane.
    jack_in: Vec<AtomicF32>,
}

impl Params {
    fn new() -> Self {
        Self {
            running: AtomicBool::new(true),
            bpm: AtomicF32::new(DEFAULT_BPM),
            master: AtomicF32::new(1.0),
            lanes: (0..MAX_LANES).map(Lane::new).collect(),
            count: AtomicUsize::new(DEFAULT_LANES),
            jack_in: (0..MAX_LANES).map(|_| AtomicF32::new(0.0)).collect(),
        }
    }
}

pub struct CvToolsApp {
    params: Arc<Params>,
    sensitivity: Arc<AtomicF32>,
    nav_speed: Arc<AtomicF32>,
    modbus: Arc<ModBus>,
    audio_bus: Arc<AudioBus>,
    list: ParamList,
    expanded: Vec<bool>,
    last_lane: usize,
    kit: PlayKit,
    /// The slide (`cv_tools_slide.rs`); `None`: the play panel and its menu.
    slide: Option<crate::ui_kit::slide_kit::Slide>,
    /// A finger that landed on HOME's own keys, and one that landed on the slide (held until it lifts).
    key_down: bool,
    slide_down: bool,
}

// The play view's controls, most important first.
const C_BPM: usize = 0;
const C_LEVEL: usize = 1;
const C_OFFSET: usize = 2;
const C_SLEW: usize = 3;
const C_WIDTH: usize = 4;
const C_PHASE: usize = 5;
const C_SWING: usize = 6;
const C_HUMAN: usize = 7;
const C_LANE: usize = 8;
const C_SOURCE: usize = 9;
const C_CLOCK_MOD: usize = 10;
const C_INVERT: usize = 11;
const C_QUANT: usize = 12;
const C_ATTACK: usize = 13;
const C_RELEASE: usize = 14;
const C_AWAKE: usize = 15;
const C_SYNC: usize = 16;
const C_MASTER: usize = 17;
const C_LANES: usize = 18;
const NUM_CONTROLS: usize = 19;

fn kit_config() -> KitConfig {
    KitConfig {
        app_id: "cv_tools",
        layers: vec![Layer::Throws, Layer::Controls, Layer::Moments],
        hero: vec![
            [C_BPM, C_LEVEL],
            [C_OFFSET, C_SLEW],
            [C_WIDTH, C_PHASE],
            [C_ATTACK, C_RELEASE],
            [C_SWING, C_HUMAN],
            [C_MASTER, C_CLOCK_MOD],
        ],
        // D-pad up/down picks the lane the knobs shape.
        browse: Some(C_LANE),
        routes: Routes { stick_x: Some(C_WIDTH), stick_y: Some(C_OFFSET), hand_l: Some(C_SLEW), hand_r: Some(C_BPM) },
        throws: vec![
            Throw { control: C_CLOCK_MOD, to: clock_mod_norm(6), label: "x4" },
            Throw { control: C_CLOCK_MOD, to: clock_mod_norm(8), label: "x16" },
            Throw { control: C_CLOCK_MOD, to: clock_mod_norm(2), label: "/2" },
            Throw { control: C_SOURCE, to: source_norm(S_SH), label: "S&H" },
            Throw { control: C_INVERT, to: 1.0, label: "INVERT" },
            Throw { control: C_QUANT, to: 1.0, label: "QUANT" },
            Throw { control: C_SYNC, to: 1.0, label: "SYNC" },
            Throw { control: C_LEVEL, to: 0.0, label: "MUTE" },
        ],
        midi_to_pads: true,
        own_expression: false,
    }
}

const BG: Rgb565 = Rgb565::new(2, 6, 3);
const TITLE: Rgb565 = Rgb565::new(29, 58, 27);
const ACCENT: Rgb565 = Rgb565::new(31, 43, 4);
const DIM: Rgb565 = Rgb565::new(15, 27, 11);
const MIDLINE: Rgb565 = Rgb565::new(5, 10, 4);

impl CvToolsApp {
    pub fn new(sensitivity: Arc<AtomicF32>, nav_speed: Arc<AtomicF32>, modbus: Arc<ModBus>, audio_bus: Arc<AudioBus>) -> Self {
        Self {
            params: Arc::new(Params::new()),
            sensitivity,
            nav_speed,
            modbus,
            audio_bus,
            list: ParamList::new(),
            expanded: vec![true; MAX_LANES + 1],
            last_lane: 0,
            kit: PlayKit::new(kit_config(), !cfg!(test)),
            slide: None,
            key_down: false,
            slide_down: false,
        }
    }

    /// What expander input jack `j` reads now (-1..1); a lane on From jack follows it.
    pub fn set_jack_in(&self, j: usize, v: f32) {
        if let Some(a) = self.params.jack_in.get(j) {
            a.set(v.clamp(-1.0, 1.0));
        }
    }

    /// What the slide's pictures read besides the controls.
    fn slide_live(&self) -> crate::ui_kit::slide_kit::Live {
        let c = self.last_lane;
        let ln = self.lane(c);
        let n = self.num_lanes();
        let meters = vec![
            ("LANE".to_string(), c as f32),
            ("COUNT".to_string(), n as f32),
            ("ESTEPS".to_string(), ln.euclid_steps.load(Ordering::Relaxed) as f32),
            ("EPULSES".to_string(), ln.euclid_pulses.load(Ordering::Relaxed) as f32),
            ("EROT".to_string(), ln.euclid_rotation.load(Ordering::Relaxed) as f32),
        ];
        // every jack: its lane's value, -9 asleep, NaN not in use
        let curve = (0..MAX_LANES)
            .map(|i| {
                if i >= n {
                    f32::NAN
                } else if !self.lane(i).awake.load(Ordering::Relaxed) {
                    -9.0
                } else {
                    self.lane(i).monitor.get()
                }
            })
            .collect();
        let lanes = self.shown_lanes().into_iter().filter(|&i| i != c).take(6).map(|i| self.history(i)).collect();
        crate::ui_kit::slide_kit::Live { meters, curve, lanes, trace: self.history(c), status: self.route_text(c), running: Some(self.params.running.load(Ordering::Relaxed)) }
    }

    fn slide_with<R>(&mut self, f: impl FnOnce(&mut dyn PlayHost) -> R) -> R {
        f(self)
    }

    /// Points the slide's theme file at another folder (tests).
    #[cfg(test)]
    pub fn set_slide_dir(&mut self, dir: std::path::PathBuf) {
        if let Some(s) = self.slide.as_mut() {
            s.set_dir(dir);
        }
    }

    /// A finger landing on HOME's own keys (a jack picks its lane, the arrows page the modules). True when one took it.
    fn home_key(&mut self, x: f32, y: f32) -> bool {
        let Some(s) = self.slide.as_ref() else { return false };
        if s.scroll.abs() > 0.5 {
            return false;
        }
        let n = self.num_lanes();
        let (m, j) = (self.last_lane / JACKS_PER_MODULE, self.last_lane % JACKS_PER_MODULE);
        match slide::key_at(x, y) {
            Some(slide::Key::Jack(k)) => {
                let i = m * JACKS_PER_MODULE + k;
                // A jack past the lanes in use brings the count up to it, so every jack of the module can be picked.
                if i >= n {
                    self.params.count.store(i + 1, Ordering::Relaxed);
                }
                self.last_lane = i;
            }
            Some(slide::Key::Prev) | Some(slide::Key::Next) => {
                let mods = n.div_ceil(JACKS_PER_MODULE);
                let d = if matches!(slide::key_at(x, y), Some(slide::Key::Next)) { 1 } else { mods - 1 };
                let to = (m + d) % mods;
                self.last_lane = (to * JACKS_PER_MODULE + j).min(n - 1);
            }
            None => return false,
        }
        true
    }

    fn num_lanes(&self) -> usize {
        self.params.count.load(Ordering::Relaxed).clamp(1, MAX_LANES)
    }

    fn group_name(&self, g: usize) -> String {
        if g == 0 { "Global".into() } else { format!("Lane {g}") }
    }

    fn lane(&self, c: usize) -> &Lane {
        &self.params.lanes[c]
    }

    fn source_of(&self, c: usize) -> u32 {
        self.lane(c).source.load(Ordering::Relaxed) % SOURCE_NAMES.len() as u32
    }

    /// The rows a lane shows, which depend on its source: only the controls
    /// that do something for it.
    fn group_leaves(&self, g: usize) -> Vec<Selection> {
        if g == 0 {
            return vec![Selection::Bpm, Selection::Master, Selection::Lanes];
        }
        let c = g - 1;
        let ln = self.lane(c);
        let source = self.source_of(c);
        let mut leaves = vec![Selection::Source(c), Selection::Awake(c)];
        match source {
            S_EUCLID => leaves.extend([Selection::EuclidSteps(c), Selection::EuclidPulses(c), Selection::EuclidRotation(c)]),
            S_CURVE => leaves.extend([Selection::CurvePoint(c), Selection::CurveValue(c), Selection::CurveFill(c), Selection::Phase(c)]),
            S_ENVELOPE => leaves.extend([Selection::Attack(c), Selection::Release(c), Selection::Sync(c)]),
            S_FOLLOWER => leaves.extend([Selection::Follow(c), Selection::FollowGain(c), Selection::Attack(c), Selection::Release(c)]),
            S_FROM => leaves.push(Selection::From(c)),
            S_JACK => leaves.push(Selection::Jack(c)),
            S_HUMP | S_SQUARE => leaves.extend([Selection::Width(c), Selection::Phase(c), Selection::Sync(c)]),
            S_SH | S_SMOOTH | S_MANUAL => {}
            _ => leaves.extend([Selection::Phase(c), Selection::Sync(c)]),
        }
        leaves.push(Selection::Target(c));
        leaves.push(Selection::TargetInput(c));
        leaves.push(Selection::Target2(c));
        if ln.target2.load(Ordering::Relaxed) > 0 {
            leaves.push(Selection::Target2Input(c));
            leaves.push(Selection::Amount2(c));
        }
        if !matches!(source, S_FOLLOWER | S_MANUAL | S_FROM | S_JACK) {
            leaves.push(Selection::ClockMod(c));
            leaves.push(Selection::Swing(c));
            leaves.push(Selection::Human(c));
        }
        leaves.extend([Selection::Slew(c), Selection::Level(c), Selection::Offset(c), Selection::Invert(c), Selection::Polarity(c), Selection::QuantizerOn(c)]);
        if ln.quantizer_on.load(Ordering::Relaxed) {
            leaves.push(Selection::QuantizerScale(c));
            leaves.push(Selection::QuantizerRoot(c));
        }
        leaves.push(Selection::Logic(c));
        if ln.logic.load(Ordering::Relaxed) != 0 {
            leaves.push(Selection::LogicWith(c));
        }
        leaves
    }

    /// A lane is active when it is awake and sends somewhere (a target or a second target).
    fn lane_active(&self, c: usize) -> bool {
        let ln = self.lane(c);
        ln.awake.load(Ordering::Relaxed) && (ln.target.load(Ordering::Relaxed) > 0 || ln.target2.load(Ordering::Relaxed) > 0)
    }

    /// The lanes the screens show: the active ones, plus the chosen lane (so one that is not routed yet can be set up).
    /// The lane picker still steps through all of them.
    fn shown_lanes(&self) -> Vec<usize> {
        (0..self.num_lanes()).filter(|&c| c == self.last_lane || self.lane_active(c)).collect()
    }

    fn visible_rows(&self) -> Vec<Row> {
        self.rows_with_groups(&self.expanded, true)
    }

    /// `only_shown`: leave out the lanes that are neither active nor chosen (the screen); the controller map lists
    /// every lane at a fixed place.
    fn rows_with_groups(&self, expanded: &[bool], only_shown: bool) -> Vec<Row> {
        let mut rows = Vec::new();
        let shown = self.shown_lanes();
        for g in 0..=self.num_lanes() {
            if only_shown && g > 0 && !shown.contains(&(g - 1)) {
                continue;
            }
            rows.push(Row::Group(g));
            if expanded[g] {
                rows.extend(self.group_leaves(g).into_iter().map(Row::Leaf));
            }
        }
        rows
    }

    fn controller_entries(&self) -> Vec<(usize, Selection)> {
        let mut group = 0;
        self.rows_with_groups(&vec![true; MAX_LANES + 1], false)
            .into_iter()
            .filter_map(|r| match r {
                Row::Group(g) => {
                    group = g;
                    None
                }
                Row::Leaf(sel) => Some((group, sel)),
            })
            .collect()
    }

    fn selection_lane(sel: Selection) -> Option<usize> {
        use Selection::*;
        match sel {
            Bpm | Master | Lanes => None,
            Awake(c) | Source(c) | Target(c) | TargetInput(c) | Target2(c) | Target2Input(c) | Amount2(c) | ClockMod(c) | Width(c) | Phase(c)
            | EuclidSteps(c) | EuclidPulses(c) | EuclidRotation(c) | CurvePoint(c) | CurveValue(c) | CurveFill(c) | Attack(c) | Release(c)
            | Follow(c) | From(c) | Jack(c) | FollowGain(c) | Slew(c) | Level(c) | Offset(c) | Invert(c) | Polarity(c) | QuantizerOn(c) | QuantizerScale(c)
            | QuantizerRoot(c) | Swing(c) | Human(c) | Logic(c) | LogicWith(c) | Sync(c) => Some(c),
        }
    }

    fn current_lane(&self, rows: &[Row]) -> usize {
        if !self.kit.menu {
            return self.last_lane;
        }
        match rows.get(self.list.selected) {
            Some(Row::Group(g)) if *g >= 1 => *g - 1,
            Some(Row::Leaf(sel)) => Self::selection_lane(*sel).unwrap_or(self.last_lane),
            _ => self.last_lane,
        }
    }

    fn target_name(&self, idx: usize) -> String {
        Patch::label(&self.modbus, idx)
    }

    fn leaf_name(&self, sel: Selection) -> String {
        use Selection::*;
        match sel {
            Bpm => "BPM",
            Master => "Master",
            Lanes => "Lanes",
            Awake(_) => "Awake",
            Source(_) => "Source",
            Target(_) => "Target App",
            TargetInput(_) => "Target Input",
            Target2(_) => "Also To App",
            Target2Input(_) => "Also To Input",
            Amount2(_) => "Also Amount",
            ClockMod(_) => "Clock Mod",
            Width(_) => "Width",
            Phase(_) => "Phase",
            EuclidSteps(_) => "Steps",
            EuclidPulses(_) => "Pulses",
            EuclidRotation(_) => "Rotation",
            CurvePoint(_) => "Curve Point",
            CurveValue(_) => "Point Value",
            CurveFill(_) => "Curve Preset",
            Attack(_) => "Attack",
            Release(_) => "Release",
            Follow(_) => "Follow Audio",
            From(_) => "From App Output",
            Jack(_) => "From Jack",
            FollowGain(_) => "Follow Gain",
            Slew(_) => "Slew",
            Level(_) => "Level",
            Offset(_) => "Offset",
            Invert(_) => "Invert",
            Polarity(_) => "Polarity",
            QuantizerOn(_) => "Quantizer",
            QuantizerScale(_) => "Main scale",
            QuantizerRoot(_) => "Root note",
            Swing(_) => "Swing",
            Human(_) => "Human",
            Logic(_) => "Logic",
            LogicWith(_) => "Logic With",
            Sync(_) => "Sync",
        }
        .into()
    }

    fn leaf_value(&self, sel: Selection) -> String {
        use Selection::*;
        let onoff = |b: bool| if b { "on".to_string() } else { "off".to_string() };
        match sel {
            Bpm => format!("{:.0}", self.params.bpm.get()),
            Master => format!("{:.2}", self.params.master.get()),
            Lanes => format!("{}", self.num_lanes()),
            Awake(c) => if self.lane(c).awake.load(Ordering::Relaxed) { "awake".into() } else { "asleep".into() },
            Source(c) => SOURCE_NAMES[self.source_of(c) as usize].to_string(),
            Target(c) => Patch::app_label(&self.modbus, self.lane(c).target.load(Ordering::Relaxed)),
            TargetInput(c) => Patch::input_label(&self.modbus, self.lane(c).target.load(Ordering::Relaxed)),
            Target2(c) => Patch::app_label(&self.modbus, self.lane(c).target2.load(Ordering::Relaxed)),
            Target2Input(c) => Patch::input_label(&self.modbus, self.lane(c).target2.load(Ordering::Relaxed)),
            Amount2(c) => format!("{:+.2}", self.lane(c).amount2.get()),
            ClockMod(c) => CLOCK_MODS[self.lane(c).clock_mod.load(Ordering::Relaxed) % CLOCK_MODS.len()].0.to_string(),
            Width(c) => format!("{:.2}", self.lane(c).width.get()),
            Phase(c) => format!("{:.2}", self.lane(c).phase.get()),
            EuclidSteps(c) => self.lane(c).euclid_steps.load(Ordering::Relaxed).to_string(),
            EuclidPulses(c) => self.lane(c).euclid_pulses.load(Ordering::Relaxed).to_string(),
            EuclidRotation(c) => self.lane(c).euclid_rotation.load(Ordering::Relaxed).to_string(),
            CurvePoint(c) => format!("{} / {}", self.lane(c).curve_at.load(Ordering::Relaxed) % CURVE_PTS + 1, CURVE_PTS),
            CurveValue(c) => {
                let ln = self.lane(c);
                format!("{:.2}", ln.curve[ln.curve_at.load(Ordering::Relaxed) % CURVE_PTS].get())
            }
            CurveFill(_) => "turn to apply".into(),
            Attack(c) => format!("{:.0} ms", time_of(self.lane(c).attack.get()) * 1000.0),
            Release(c) => format!("{:.0} ms", time_of(self.lane(c).release.get()) * 1000.0),
            Follow(c) => self.audio_bus.source_name(self.lane(c).follow.load(Ordering::Relaxed)),
            From(c) => {
                let f = self.lane(c).from.load(Ordering::Relaxed);
                if f == NO_SOURCE || !self.modbus.is_source_live(f) { "None".to_string() } else { self.modbus.source_label(f) }
            }
            Jack(c) => jack_name(self.lane(c).jack.load(Ordering::Relaxed)),
            FollowGain(c) => format!("{:.2}", self.lane(c).follow_gain.get()),
            Slew(c) => format!("{:.2}", self.lane(c).slew.get()),
            Level(c) => format!("{:.2}", self.lane(c).level.get()),
            Offset(c) => format!("{:+.2}", self.lane(c).offset.get()),
            Invert(c) => onoff(self.lane(c).invert.load(Ordering::Relaxed)),
            Polarity(c) => POLARITY_NAMES[self.lane(c).polarity.load(Ordering::Relaxed) as usize % 3].to_string(),
            QuantizerOn(c) => onoff(self.lane(c).quantizer_on.load(Ordering::Relaxed)),
            QuantizerScale(c) => SCALE_TYPES[self.lane(c).quantizer_scale.load(Ordering::Relaxed) as usize % SCALE_TYPES.len()].0.to_string(),
            QuantizerRoot(c) => ROOT_NAMES[self.lane(c).quantizer_root.load(Ordering::Relaxed) as usize % 12].to_string(),
            Swing(c) => format!("{:.2}", self.lane(c).swing.get()),
            Human(c) => format!("{:.2}", self.lane(c).human.get()),
            Logic(c) => LOGIC_NAMES[self.lane(c).logic.load(Ordering::Relaxed) as usize % LOGIC_NAMES.len()].to_string(),
            LogicWith(c) => format!("Lane {}", self.lane(c).logic_with.load(Ordering::Relaxed) % self.num_lanes() + 1),
            Sync(c) => if self.lane(c).sync.load(Ordering::Relaxed) { "held".into() } else { "tap +".into() },
        }
    }

    fn group_summary(&self, g: usize) -> String {
        if g == 0 {
            return format!("{:.0} BPM", self.params.bpm.get());
        }
        let c = g - 1;
        format!("{} -> {}", SOURCE_NAMES[self.source_of(c) as usize], self.target_name(self.lane(c).target.load(Ordering::Relaxed)))
    }

    fn edit(&mut self, sel: Selection, delta: i32) {
        use Selection::*;
        if delta == 0 {
            return;
        }
        let sens = self.sensitivity.get();
        let step = delta.signum();
        let p = Arc::clone(&self.params);
        let lane = |c: usize| &p.lanes[c];
        match sel {
            Bpm => p.bpm.set((p.bpm.get() + accelerate(delta) * sens * 2.0).clamp(MIN_BPM, MAX_BPM)),
            Master => bump(&p.master, delta, sens, 0.0, 1.0),
            Lanes => self.set_lane_count(self.num_lanes() as i32 + step),
            Awake(c) => lane(c).awake.store(delta > 0, Ordering::Relaxed),
            Source(c) => {
                let next = (lane(c).source.load(Ordering::Relaxed) as i32 + step).rem_euclid(SOURCE_NAMES.len() as i32);
                lane(c).source.store(next as u32, Ordering::Relaxed);
            }
            Target(c) => lane(c).target.store(Patch::step_app(&self.modbus, lane(c).target.load(Ordering::Relaxed), step), Ordering::Relaxed),
            TargetInput(c) => lane(c).target.store(Patch::step_input(&self.modbus, lane(c).target.load(Ordering::Relaxed), step), Ordering::Relaxed),
            Target2(c) => lane(c).target2.store(Patch::step_app(&self.modbus, lane(c).target2.load(Ordering::Relaxed), step), Ordering::Relaxed),
            Target2Input(c) => lane(c).target2.store(Patch::step_input(&self.modbus, lane(c).target2.load(Ordering::Relaxed), step), Ordering::Relaxed),
            Amount2(c) => bump(&lane(c).amount2, delta, sens, -1.0, 1.0),
            ClockMod(c) => {
                let next = (lane(c).clock_mod.load(Ordering::Relaxed) as i32 + step).rem_euclid(CLOCK_MODS.len() as i32);
                lane(c).clock_mod.store(next as usize, Ordering::Relaxed);
            }
            Width(c) => bump(&lane(c).width, delta, sens, 0.0, 1.0),
            Phase(c) => bump(&lane(c).phase, delta, sens, 0.0, 1.0),
            EuclidSteps(c) => {
                let next = (lane(c).euclid_steps.load(Ordering::Relaxed) as i32 + step).clamp(1, MAX_EUCLID_STEPS as i32);
                lane(c).euclid_steps.store(next as u32, Ordering::Relaxed);
            }
            EuclidPulses(c) => {
                let steps = lane(c).euclid_steps.load(Ordering::Relaxed) as i32;
                let next = (lane(c).euclid_pulses.load(Ordering::Relaxed) as i32 + step).clamp(0, steps);
                lane(c).euclid_pulses.store(next as u32, Ordering::Relaxed);
            }
            EuclidRotation(c) => {
                let steps = lane(c).euclid_steps.load(Ordering::Relaxed).max(1) as i32;
                let next = (lane(c).euclid_rotation.load(Ordering::Relaxed) as i32 + step).rem_euclid(steps);
                lane(c).euclid_rotation.store(next as u32, Ordering::Relaxed);
            }
            CurvePoint(c) => {
                let next = (lane(c).curve_at.load(Ordering::Relaxed) as i32 + step).rem_euclid(CURVE_PTS as i32);
                lane(c).curve_at.store(next as usize, Ordering::Relaxed);
            }
            CurveValue(c) => {
                let at = lane(c).curve_at.load(Ordering::Relaxed) % CURVE_PTS;
                bump(&lane(c).curve[at], delta, sens, 0.0, 1.0);
            }
            CurveFill(c) => {
                // Turn right to apply the next preset, left the previous one.
                let ln = lane(c);
                let preset = (ln.curve_at.load(Ordering::Relaxed) as i32).rem_euclid(CURVE_FILLS.len() as i32) as usize;
                self.fill_curve(c, if step > 0 { preset } else { (preset + CURVE_FILLS.len() - 1) % CURVE_FILLS.len() });
            }
            Attack(c) => bump(&lane(c).attack, delta, sens, 0.0, 1.0),
            Release(c) => bump(&lane(c).release, delta, sens, 0.0, 1.0),
            Follow(c) => {
                let next = self.audio_bus.cycle(lane(c).follow.load(Ordering::Relaxed), step);
                lane(c).follow.store(next, Ordering::Relaxed);
            }
            From(c) => {
                let next = self.modbus.cycle_source(lane(c).from.load(Ordering::Relaxed), step);
                lane(c).from.store(next, Ordering::Relaxed);
            }
            Jack(c) => {
                let next = (lane(c).jack.load(Ordering::Relaxed) as i32 + step).rem_euclid(MAX_LANES as i32);
                lane(c).jack.store(next as usize, Ordering::Relaxed);
            }
            FollowGain(c) => bump(&lane(c).follow_gain, delta, sens, 0.0, 1.0),
            Slew(c) => bump(&lane(c).slew, delta, sens, 0.0, 1.0),
            Level(c) => bump(&lane(c).level, delta, sens, 0.0, 1.0),
            Offset(c) => bump(&lane(c).offset, delta, sens, -1.0, 1.0),
            Invert(c) => lane(c).invert.store(delta > 0, Ordering::Relaxed),
            Polarity(c) => {
                let next = (lane(c).polarity.load(Ordering::Relaxed) as i32 + step).rem_euclid(3);
                lane(c).polarity.store(next as u32, Ordering::Relaxed);
            }
            QuantizerOn(c) => lane(c).quantizer_on.store(delta > 0, Ordering::Relaxed),
            QuantizerScale(c) => {
                let next = (lane(c).quantizer_scale.load(Ordering::Relaxed) as i32 + step).rem_euclid(SCALE_TYPES.len() as i32);
                lane(c).quantizer_scale.store(next as u32, Ordering::Relaxed);
            }
            QuantizerRoot(c) => {
                let next = (lane(c).quantizer_root.load(Ordering::Relaxed) as i32 + step).rem_euclid(12);
                lane(c).quantizer_root.store(next as u32, Ordering::Relaxed);
            }
            Swing(c) => bump(&lane(c).swing, delta, sens, 0.0, MAX_SWING),
            Human(c) => bump(&lane(c).human, delta, sens, 0.0, 1.0),
            Logic(c) => {
                let next = (lane(c).logic.load(Ordering::Relaxed) as i32 + step).rem_euclid(LOGIC_NAMES.len() as i32);
                lane(c).logic.store(next as u32, Ordering::Relaxed);
            }
            LogicWith(c) => {
                let mut next = lane(c).logic_with.load(Ordering::Relaxed) as i32;
                let n = self.num_lanes() as i32;
                for _ in 0..n {
                    next = (next + step).rem_euclid(n);
                    if next as usize != c {
                        break;
                    }
                }
                lane(c).logic_with.store(next as usize, Ordering::Relaxed);
            }
            Sync(c) => lane(c).sync.store(delta > 0, Ordering::Relaxed),
        }
    }

    fn reset(&mut self, sel: Selection) {
        use Selection::*;
        let p = Arc::clone(&self.params);
        let lane = |c: usize| &p.lanes[c];
        match sel {
            Bpm => p.bpm.set(DEFAULT_BPM),
            Master => p.master.set(1.0),
            Lanes => self.set_lane_count(DEFAULT_LANES as i32),
            Awake(c) => lane(c).awake.store(true, Ordering::Relaxed),
            Target(c) => lane(c).target.store(0, Ordering::Relaxed),
            TargetInput(c) => lane(c).target.store(Patch::first_input(&self.modbus, lane(c).target.load(Ordering::Relaxed)), Ordering::Relaxed),
            Target2(c) => lane(c).target2.store(0, Ordering::Relaxed),
            Target2Input(c) => lane(c).target2.store(Patch::first_input(&self.modbus, lane(c).target2.load(Ordering::Relaxed)), Ordering::Relaxed),
            Amount2(c) => lane(c).amount2.set(1.0),
            ClockMod(c) => lane(c).clock_mod.store(3, Ordering::Relaxed),
            Width(c) => lane(c).width.set(0.5),
            Phase(c) => lane(c).phase.set(0.0),
            EuclidSteps(c) => lane(c).euclid_steps.store(16, Ordering::Relaxed),
            EuclidPulses(c) => lane(c).euclid_pulses.store(4, Ordering::Relaxed),
            EuclidRotation(c) => lane(c).euclid_rotation.store(0, Ordering::Relaxed),
            CurveValue(c) => {
                let at = lane(c).curve_at.load(Ordering::Relaxed) % CURVE_PTS;
                lane(c).curve[at].set(0.5);
            }
            CurveFill(c) => self.fill_curve(c, 4),
            Attack(c) => lane(c).attack.set(0.1),
            Release(c) => lane(c).release.set(0.5),
            Follow(c) => lane(c).follow.store(NO_SOURCE, Ordering::Relaxed),
            From(c) => lane(c).from.store(NO_SOURCE, Ordering::Relaxed),
            Jack(c) => lane(c).jack.store(c, Ordering::Relaxed),
            FollowGain(c) => lane(c).follow_gain.set(0.5),
            Slew(c) => lane(c).slew.set(0.0),
            Level(c) => lane(c).level.set(1.0),
            Offset(c) => lane(c).offset.set(0.0),
            Invert(c) => lane(c).invert.store(false, Ordering::Relaxed),
            Polarity(c) => lane(c).polarity.store(0, Ordering::Relaxed),
            QuantizerOn(c) => lane(c).quantizer_on.store(false, Ordering::Relaxed),
            QuantizerScale(c) => lane(c).quantizer_scale.store(0, Ordering::Relaxed),
            QuantizerRoot(c) => lane(c).quantizer_root.store(0, Ordering::Relaxed),
            Swing(c) => lane(c).swing.set(0.0),
            Human(c) => lane(c).human.set(0.0),
            Logic(c) => lane(c).logic.store(0, Ordering::Relaxed),
            Sync(c) => lane(c).sync.store(false, Ordering::Relaxed),
            Source(_) | CurvePoint(_) | LogicWith(_) => {}
        }
    }

    /// Writes a preset shape into a lane's 16 curve points.
    /// Adds or removes lanes at the end. A removed lane keeps its settings
    /// (adding it back brings it back as it was) but writes nothing.
    fn set_lane_count(&mut self, n: i32) {
        let n = (n.max(1) as usize).min(MAX_LANES);
        self.params.count.store(n, Ordering::Relaxed);
        if self.last_lane >= n {
            self.last_lane = n - 1;
        }
    }

    fn fill_curve(&self, c: usize, preset: usize) {
        let ln = self.lane(c);
        let mut rng = 0x1234_5678u32 ^ (c as u32).wrapping_mul(0x9E37_79B9);
        for i in 0..CURVE_PTS {
            let t = i as f32 / (CURVE_PTS - 1) as f32;
            let v = match preset {
                0 => t,
                1 => 1.0 - (t * 2.0 - 1.0).abs(),
                2 => (i / 4) as f32 / 3.0,
                3 => {
                    rng ^= rng << 13;
                    rng ^= rng >> 17;
                    rng ^= rng << 5;
                    rng as f32 / u32::MAX as f32
                }
                4 => 0.5,
                _ => 1.0 - ln.curve[i].get(),
            };
            ln.curve[i].set(v.clamp(0.0, 1.0));
        }
    }

    /// The menu row behind a play-view control; `None` for the lane picker,
    /// which the menu does by cursor position.
    fn kit_selection(&self, i: usize) -> Option<Selection> {
        let c = self.last_lane;
        Some(match i {
            C_BPM => Selection::Bpm,
            C_MASTER => Selection::Master,
            C_LEVEL => Selection::Level(c),
            C_OFFSET => Selection::Offset(c),
            C_SLEW => Selection::Slew(c),
            C_WIDTH => Selection::Width(c),
            C_PHASE => Selection::Phase(c),
            C_SWING => Selection::Swing(c),
            C_HUMAN => Selection::Human(c),
            C_SOURCE => Selection::Source(c),
            C_CLOCK_MOD => Selection::ClockMod(c),
            C_INVERT => Selection::Invert(c),
            C_QUANT => Selection::QuantizerOn(c),
            C_ATTACK => Selection::Attack(c),
            C_RELEASE => Selection::Release(c),
            C_AWAKE => Selection::Awake(c),
            C_SYNC => Selection::Sync(c),
            _ => return None,
        })
    }

    fn knob(&self, i: usize) -> Knob<'_> {
        let p = &self.params;
        let ln = &p.lanes[self.last_lane];
        match i {
            C_BPM => Knob::F(&p.bpm, MIN_BPM, MAX_BPM),
            C_MASTER => Knob::F(&p.master, 0.0, 1.0),
            C_LEVEL => Knob::F(&ln.level, 0.0, 1.0),
            C_OFFSET => Knob::F(&ln.offset, -1.0, 1.0),
            C_SLEW => Knob::F(&ln.slew, 0.0, 1.0),
            C_WIDTH => Knob::F(&ln.width, 0.0, 1.0),
            C_PHASE => Knob::F(&ln.phase, 0.0, 1.0),
            C_SWING => Knob::F(&ln.swing, 0.0, MAX_SWING),
            C_HUMAN => Knob::F(&ln.human, 0.0, 1.0),
            C_SOURCE => Knob::U(&ln.source, SOURCE_NAMES.len() as u32),
            C_INVERT => Knob::B(&ln.invert),
            C_QUANT => Knob::B(&ln.quantizer_on),
            C_ATTACK => Knob::F(&ln.attack, 0.0, 1.0),
            C_RELEASE => Knob::F(&ln.release, 0.0, 1.0),
            C_AWAKE => Knob::B(&ln.awake),
            C_SYNC => Knob::B(&ln.sync),
            _ => Knob::None,
        }
    }

    /// The last `HISTORY` outputs of one lane, oldest first.
    fn history(&self, c: usize) -> Vec<f32> {
        let ln = self.lane(c);
        let head = ln.head.load(Ordering::Acquire);
        let n = head.min(HISTORY);
        (0..n).map(|i| f32::from_bits(ln.history[(head - n + i) % HISTORY].load(Ordering::Relaxed))).collect()
    }

    /// Where a lane is routed, for the screen's footer.
    fn route_text(&self, c: usize) -> String {
        let ln = self.lane(c);
        let a = ln.target.load(Ordering::Relaxed);
        let b = ln.target2.load(Ordering::Relaxed);
        match (a, b) {
            (0, 0) => "NOT ROUTED".into(),
            (_, 0) => format!("TO {}", self.target_name(a).to_uppercase()),
            (0, _) => format!("TO {}", self.target_name(b).to_uppercase()),
            _ => format!("TO {} + {}", self.target_name(a).to_uppercase(), self.target_name(b).to_uppercase()),
        }
    }
}

impl PlayHost for CvToolsApp {
    fn kit_control_count(&self) -> usize {
        NUM_CONTROLS
    }
    fn kit_label(&self, i: usize) -> String {
        match i {
            C_BPM => "Clock".into(),
            C_LANE => "Lane".into(),
            C_LANES => "Lanes".into(),
            _ => self.kit_selection(i).map(|s| self.leaf_name(s)).unwrap_or_default(),
        }
    }
    fn kit_value(&self, i: usize) -> String {
        if i == C_LANE {
            let c = self.last_lane;
            return format!("{} {}", c + 1, self.leaf_value(Selection::Source(c)));
        }
        if i == C_LANES {
            return format!("{} (+/- adds)", self.num_lanes());
        }
        self.kit_selection(i).map(|s| self.leaf_value(s)).unwrap_or_default()
    }
    fn kit_norm(&self, i: usize) -> Option<f32> {
        match i {
            C_LANE | C_LANES => None,
            C_CLOCK_MOD => Some(clock_mod_norm(self.lane(self.last_lane).clock_mod.load(Ordering::Relaxed) % CLOCK_MODS.len())),
            _ => self.knob(i).norm(),
        }
    }
    fn kit_stepped(&self, i: usize) -> bool {
        matches!(i, C_LANE | C_CLOCK_MOD | C_LANES) || self.knob(i).stepped()
    }
    fn kit_edit(&mut self, i: usize, delta: i32) {
        if i == C_LANE {
            if delta != 0 {
                self.last_lane = (self.last_lane as i32 + delta.signum()).rem_euclid(self.num_lanes() as i32) as usize;
            }
            return;
        }
        if i == C_LANES {
            if delta != 0 {
                self.set_lane_count(self.num_lanes() as i32 + delta.signum());
            }
            return;
        }
        if let Some(sel) = self.kit_selection(i) {
            self.edit(sel, delta);
        }
    }
    fn kit_reset(&mut self, i: usize) {
        if let Some(sel) = self.kit_selection(i) {
            self.reset(sel);
        }
    }
    fn kit_set_norm(&mut self, i: usize, v: f32) {
        let v = v.clamp(0.0, 1.0);
        match i {
            C_LANE | C_LANES => {}
            C_CLOCK_MOD => {
                let idx = (v * (CLOCK_MODS.len() - 1) as f32).round() as usize;
                self.lane(self.last_lane).clock_mod.store(idx.min(CLOCK_MODS.len() - 1), Ordering::Relaxed);
            }
            _ => self.knob(i).set(v),
        }
    }
    fn kit_line(&self) -> String {
        let c = self.last_lane;
        if !self.params.running.load(Ordering::Relaxed) {
            return format!("Lane {} stopped", c + 1);
        }
        format!("Lane {} {:+.2} {}", c + 1, self.lane(c).monitor.get(), self.route_text(c))
    }
}

impl App for CvToolsApp {
    fn wants_fullscreen(&self) -> bool {
        self.slide.is_some()
    }
    fn wide(&self) -> Option<&'static crate::ui_kit::pan::WideSpec> {
        self.slide.as_ref().map(|s| s.spec.wide)
    }
    fn wide_modal(&self) -> bool {
        self.slide.is_some()
    }
    fn platter(&self) -> Option<crate::platter::Motor> {
        self.slide.as_ref().map(|s| s.motor)
    }
    fn paint_window(&mut self, _view_x: i32, _w: i32, _h: i32) -> Vec<u8> {
        let live = self.slide_live();
        match self.slide.take() {
            Some(s) => {
                let out = self.slide_with(|h| s.paint(&*h, live));
                self.slide = Some(s);
                out
            }
            None => Vec::new(),
        }
    }
    /// HOME's own keys answer first (the finger stays theirs until it lifts); everything else is the slide's.
    fn slint_pointer_wide(&mut self, x: f32, y: f32, _view_x: f32) -> bool {
        if self.slide.is_none() {
            return false;
        }
        let lift = x < 0.0 || y < 0.0;
        if self.key_down {
            if lift {
                self.key_down = false;
            }
            return true;
        }
        if !lift && !self.slide_down && self.home_key(x, y) {
            self.key_down = true;
            return true;
        }
        self.slide_down = !lift;
        match self.slide.take() {
            Some(mut s) => {
                let r = self.slide_with(|h| s.pointer(h, x, y));
                self.slide = Some(s);
                r
            }
            None => false,
        }
    }
    fn controller_settings(&self) -> Option<Vec<crate::app::Setting>> {
        Some(
            self.controller_entries()
                .into_iter()
                .map(|(g, sel)| crate::app::Setting { label: format!("{} / {}", self.group_name(g), self.leaf_name(sel)), value: self.leaf_value(sel) })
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
            self.list.selected = self.visible_rows().iter().position(|r| matches!(r, Row::Leaf(s) if *s == sel)).unwrap_or(self.list.selected);
        }
    }

    fn play_surface(&self) -> bool {
        true
    }
    /// A Rig's "move a dial": lane `lane` becomes `spec`, awake and routed;
    /// the lane count grows to reach it.
    fn set_cv_lane(&mut self, lane: usize, spec: &crate::app::CvLaneSpec) -> bool {
        if lane >= MAX_LANES { return false; }
        let Some(shape) = SOURCE_NAMES.iter().position(|n| n.eq_ignore_ascii_case(&spec.shape)) else { return false; };
        let clock = CLOCK_MODS.iter().position(|(n, _)| *n == spec.clock).unwrap_or(3);
        if lane >= self.num_lanes() {
            self.set_lane_count(lane as i32 + 1);
        }
        let ln = self.lane(lane);
        ln.source.store(shape as u32, Ordering::Relaxed);
        ln.clock_mod.store(clock, Ordering::Relaxed);
        ln.target.store(spec.target + 1, Ordering::Relaxed);
        ln.level.set(spec.level.clamp(0.0, 1.0));
        ln.follow.store(spec.follow.unwrap_or(NO_SOURCE), Ordering::Relaxed);
        ln.from.store(spec.from.unwrap_or(NO_SOURCE), Ordering::Relaxed);
        ln.invert.store(spec.invert, Ordering::Relaxed);
        ln.awake.store(true, Ordering::Relaxed);
        self.params.running.store(true, Ordering::Relaxed);
        true
    }
    fn cv_lane_for(&self, target: usize) -> Option<(usize, crate::app::CvLaneSpec)> {
        self.cv_lanes_for(target).into_iter().next()
    }
    fn cv_lanes_for(&self, target: usize) -> Vec<(usize, crate::app::CvLaneSpec)> {
        (0..self.num_lanes()).filter(|&c| {
            let ln = self.lane(c);
            ln.awake.load(Ordering::Relaxed) && ln.target.load(Ordering::Relaxed) == target + 1
        }).map(|c| {
            let ln = self.lane(c);
            let follow = ln.follow.load(Ordering::Relaxed);
            let from = ln.from.load(Ordering::Relaxed);
            (c, crate::app::CvLaneSpec {
                shape: SOURCE_NAMES[ln.source.load(Ordering::Relaxed) as usize % SOURCE_NAMES.len()].into(),
                clock: CLOCK_MODS[ln.clock_mod.load(Ordering::Relaxed) % CLOCK_MODS.len()].0.into(),
                target,
                level: ln.level.get(),
                follow: (follow != NO_SOURCE).then_some(follow),
                from: (from != NO_SOURCE).then_some(from),
                invert: ln.invert.load(Ordering::Relaxed),
            })
        }).collect()
    }
    fn clear_cv_lane(&mut self, lane: usize) -> bool {
        if lane >= self.num_lanes() { return false; }
        let ln = self.lane(lane);
        ln.target.store(0, Ordering::Relaxed);
        ln.target2.store(0, Ordering::Relaxed);
        ln.awake.store(false, Ordering::Relaxed);
        true
    }
    fn free_cv_lane(&self) -> Option<usize> {
        let n = self.num_lanes();
        (0..n).find(|&c| { let ln = self.lane(c); !ln.awake.load(Ordering::Relaxed) || ln.target.load(Ordering::Relaxed) == 0 }).or((n < MAX_LANES).then_some(n))
    }
    fn instrument_settings(&self) -> Vec<crate::app::Setting> {
        kit::settings_of(self)
    }
    fn instance_params(&self) -> Vec<crate::app::Param> {
        kit::params_of(self)
    }
    fn restore_params(&mut self, saved: &[crate::app::Param]) {
        kit::restore_in(self, saved)
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        kit::adjust_in(self, index, delta)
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
        Some(self.params.running.load(Ordering::Relaxed))
    }
    fn toggle_running(&mut self) {
        let was = self.params.running.load(Ordering::Relaxed);
        self.params.running.store(!was, Ordering::Relaxed);
    }

    fn slint_row_shapes(&self) -> Vec<crate::app::RowShape> {
        crate::app::play_kit::shapes_of_ranged(self, &self.slint_rows(), ROW_RANGES)
    }
    fn setting_shapes(&self) -> Vec<crate::app::RowShape> {
        let rows: Vec<(String, String, bool)> = self.instrument_settings().into_iter().map(|x| (x.label, x.value, false)).collect();
        crate::app::play_kit::shapes_of_ranged(self, &rows, ROW_RANGES)
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        self.visible_rows()
            .iter()
            .map(|row| match row {
                Row::Group(g) => (self.group_name(*g), self.group_summary(*g), true),
                Row::Leaf(sel) => (self.leaf_name(*sel), self.leaf_value(*sel), false),
            })
            .collect()
    }
    fn slint_selected(&self) -> usize {
        self.list.selected
    }
    fn slint_scale_info(&self) -> Option<crate::app::music_scales::ScaleInfo> {
        match self.visible_rows().get(self.list.selected) {
            Some(Row::Leaf(Selection::QuantizerScale(c) | Selection::QuantizerRoot(c))) => {
                let ln = self.lane(*c);
                Some(crate::app::music_scales::ScaleInfo::new(ln.quantizer_scale.load(Ordering::Relaxed) as usize, ln.quantizer_root.load(Ordering::Relaxed) as i32))
            }
            _ => None,
        }
    }

    fn slint_extra(&mut self) -> crate::app::SlintExtra {
        if self.slide.is_some() {
            return match crate::ui_kit::pan::rest_picture(self, 0) {
                Some(e) => crate::app::SlintExtra::Screen(e),
                None => crate::app::SlintExtra::None,
            };
        }
        // Playing: the Rove screen, every lane at its true level on a fixed
        // scale, the chosen one bright. The menu is for functionality only.
        if self.kit.menu {
            return crate::app::SlintExtra::None;
        }
        let col = self.kit.column(self);
        let c = self.last_lane;
        let ln = self.lane(c);
        let source = self.source_of(c);
        let at = ln.curve_at.load(Ordering::Relaxed) % CURVE_PTS;
        let (curve, curve_hi) = if source == S_CURVE {
            let pts = (0..CURVE_PTS).map(|i| [i as f32 / (CURVE_PTS - 1) as f32, ln.curve[i].get()]).collect();
            (pts, [at as f32 / (CURVE_PTS - 1) as f32; 2])
        } else {
            (Vec::new(), [-1.0, -1.0])
        };
        let value = ln.monitor.get();
        // Only the active lanes (and the chosen one) get a chip and a trace; sixteen chips at most, around the chosen one.
        let shown = self.shown_lanes();
        let at = shown.iter().position(|&i| i == c).unwrap_or(0);
        let first = if shown.len() > 16 { at.saturating_sub(15).min(shown.len() - 16) } else { 0 };
        let chips: Vec<usize> = shown.iter().copied().skip(first).take(16).collect();
        crate::app::SlintExtra::Rove(crate::app::RoveExtra {
            graph: 11,
            curve,
            curve_hi,
            extras: shown.iter().copied().filter(|&i| i != c && self.lane(i).awake.load(Ordering::Relaxed)).map(|i| self.history(i)).collect(),
            leds: vec![0xDADADA; chips.len()],
            led_active: chips.iter().position(|&i| i == c).map_or(-1, |p| p as i32),
            led_labels: chips.iter().map(|i| format!("L{}", i + 1)).collect(),
            grains: Vec::new(),
            kicker: "CV SOURCE".into(),
            title: format!("Lane {} · {}", c + 1, SOURCE_NAMES[source as usize]),
            layer: col.layer,
            trace: self.history(c),
            tag_left: format!("LANE {}", c + 1),
            tag_right: if self.params.running.load(Ordering::Relaxed) { "ACTIVE LANES, TRUE LEVEL".into() } else { "STOPPED".into() },
            dials: col.dials,
            footer: self.route_text(c),
            level: value.abs().clamp(0.0, 1.0),
            level_text: format!("{value:+.2}"),
            picture_height: 300,
            picture_width: 520,
            split: true,
            ..Default::default()
        })
    }

    fn tick(&mut self, input: &Input) {
        if let Some(mut s) = self.slide.take() {
            s.tick(self, input);
            self.slide = Some(s);
            return;
        }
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
        if let Some(Row::Leaf(sel)) = current {
            self.edit(sel, input.knob2);
            if input.knob2_press {
                self.reset(sel);
            }
        }
        self.last_lane = self.current_lane(&rows);
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        Some(Box::new(CvProcessor {
            params: Arc::clone(&self.params),
            modbus: Arc::clone(&self.modbus),
            audio_bus: Arc::clone(&self.audio_bus),
            runtimes: (0..MAX_LANES).map(|i| LaneRuntime::new(i as u32)).collect(),
            cables: (0..MAX_LANES).map(|_| [None, None]).collect(),
        }))
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        Rectangle::new(Point::new(0, 0), Size::new(WIDTH as u32, HEIGHT as u32)).into_styled(PrimitiveStyle::with_fill(BG)).draw(fb).ok();
        Text::new("CV Tools", Point::new(16, 30), MonoTextStyle::new(&SPLEEN_16X32, TITLE)).draw(fb).ok();
        let accent = MonoTextStyle::new(&SPLEEN_6X12, ACCENT);
        let dim = MonoTextStyle::new(&SPLEEN_6X12, DIM);
        let rows = self.visible_rows();
        let display: Vec<(String, String)> = rows
            .iter()
            .map(|row| match row {
                Row::Group(g) => (format!("v {}", self.group_name(*g)), self.group_summary(*g)),
                Row::Leaf(sel) => (format!("    {}", self.leaf_name(*sel)), self.leaf_value(*sel)),
            })
            .collect();
        if self.kit.menu {
            self.list.draw_themed(fb, 16, 44, 24, 10, &display, BG, DIM, ACCENT);
        } else if let Some(col) = self.play_column() {
            let pal = kit::draw::Palette { bg: BG, ink: TITLE, accent: ACCENT, dim: DIM, faint: MIDLINE };
            kit::draw::column(fb, &col, 16, 40, 370, 285, pal);
        }

        // Right: the chosen lane, scrolling.
        let c = self.current_lane(&rows);
        let (x, y, w, h) = (400, 44, 220, 250);
        Text::new(&format!("Lane {} monitor", c + 1), Point::new(x, y - 4), accent).draw(fb).ok();
        let mid = y + h / 2;
        Line::new(Point::new(x, mid), Point::new(x + w, mid)).into_styled(PrimitiveStyle::with_stroke(MIDLINE, 1)).draw(fb).ok();
        let hist = self.history(c);
        if hist.len() >= 2 {
            let step = w as f32 / (hist.len() - 1) as f32;
            let pts: Vec<(f32, f32)> = (0..hist.len()).map(|i| (x as f32 + i as f32 * step + 0.5, mid as f32 + 0.5 - hist[i].clamp(-1.0, 1.0) * h as f32 / 2.0)).collect();
            aa::polyline(fb, &pts, 1.2, ACCENT);
        }
        Text::new(&format!("value: {:+.2}   {}", self.lane(c).monitor.get(), self.route_text(c)), Point::new(x, y + h + 12), dim).draw(fb).ok();
        let hint = match rows.get(self.list.selected) {
            _ if !self.kit.menu => "◀▶ DIAL · ▲▼ LANE · R1 MENU".to_string(),
            Some(Row::Group(_)) => "up/down: browse".to_string(),
            Some(Row::Leaf(sel)) => format!("left/right: change {}   hold SELECT: reset", self.leaf_name(*sel)),
            None => String::new(),
        };
        Text::new(&hint, Point::new(16, 337), dim).draw(fb).ok();
    }
}

// --- The processor ---------------------------------------------------------

struct LaneRuntime {
    phase: f32,
    euclid_step: usize,
    cycle: u32,
    sh_value: f32,
    sh_prev: f32,
    slew_state: f32,
    env: f32,
    env_rising: bool,
    follow_env: f32,
    sync_prev: bool,
    rng: u32,
}

impl LaneRuntime {
    fn new(seed: u32) -> Self {
        Self {
            phase: 0.0,
            euclid_step: 0,
            cycle: 0,
            sh_value: 0.0,
            sh_prev: 0.0,
            slew_state: 0.0,
            env: 0.0,
            env_rising: false,
            follow_env: 0.0,
            sync_prev: false,
            rng: 0x9E37_79B9 ^ (seed.wrapping_mul(0x85EB_CA6B) | 1),
        }
    }

    fn rand(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

struct CvProcessor {
    params: Arc<Params>,
    modbus: Arc<ModBus>,
    audio_bus: Arc<AudioBus>,
    runtimes: Vec<LaneRuntime>,
    /// Each lane's cables onto its two targets (preallocated, one pair per
    /// lane). A lane adds its share to an input instead of overwriting it, so
    /// lanes aimed at the same input stack and the input reads their sum.
    cables: Vec<[Option<(usize, ModCable)>; 2]>,
}

impl CvProcessor {
    /// Lane `lane`'s share of its `slot`th target (`target` is the bus index
    /// + 1, 0 = none). A changed target moves the cable; none lets go of it.
    fn write(&mut self, lane: usize, slot: usize, target: usize, value: f32) {
        let cell = &mut self.cables[lane][slot];
        if target == 0 {
            *cell = None;
            return;
        }
        if cell.as_ref().map(|c| c.0) != Some(target) {
            *cell = self.modbus.cable(target - 1).map(|c| (target, c));
        }
        if let Some((_, cable)) = cell {
            cable.set(value);
        }
    }

    /// Peak of the audio bus source `index` over this block, 0 if it is not
    /// there or is being written right now (never waits on the audio thread).
    fn audio_peak(&self, index: usize) -> f32 {
        if index == NO_SOURCE {
            return 0.0;
        }
        let Some(buffer) = self.audio_bus.get(index) else { return 0.0 };
        let Ok(samples) = buffer.try_lock() else { return 0.0 };
        samples.iter().fold(0.0f32, |m, v| m.max(v.abs()))
    }
}

impl AudioProcessor for CvProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        // CV Tools makes no sound; it writes into modulation inputs.
        for out in buffer.iter_mut() {
            *out = 0.0;
        }
        let count = self.params.count.load(Ordering::Relaxed).clamp(1, MAX_LANES);
        if !self.params.running.load(Ordering::Relaxed) {
            for c in 0..count {
                let ln = &self.params.lanes[c];
                ln.monitor.set(0.0);
                let (t1, t2) = (ln.target.load(Ordering::Relaxed), ln.target2.load(Ordering::Relaxed));
                self.write(c, 0, t1, 0.0);
                self.write(c, 1, t2, 0.0);
            }
            return;
        }

        let dt = (buffer.len() / channels.max(1)) as f32 / sample_rate;
        let base_hz = self.params.bpm.get().max(1.0) / 60.0;
        let master = self.params.master.get();
        let mut raw = [0.0f32; MAX_LANES];

        // Pass 1: every lane's own value, before any logic between lanes, so
        // combining never depends on the order lanes are computed in.
        for c in 0..count {
            let ln = &self.params.lanes[c];
            if !ln.awake.load(Ordering::Relaxed) {
                continue; // asleep: held at zero, and not advancing
            }
            let source = ln.source.load(Ordering::Relaxed) % SOURCE_NAMES.len() as u32;
            let follow = ln.follow.load(Ordering::Relaxed);
            let peak = if source == S_FOLLOWER { self.audio_peak(follow) } else { 0.0 };
            let rt = &mut self.runtimes[c];

            let clock_mod = CLOCK_MODS[ln.clock_mod.load(Ordering::Relaxed) % CLOCK_MODS.len()].1;
            let swing = ln.swing.get().clamp(0.0, MAX_SWING);
            let human = ln.human.get().clamp(0.0, 1.0);
            // Swing alternates the rate each cycle so a pair keeps its length.
            let swing_mult = if rt.cycle % 2 == 1 { 1.0 + swing } else { 1.0 - swing };
            let rate_hz = (base_hz * clock_mod * swing_mult).max(0.001);

            let sync = ln.sync.load(Ordering::Relaxed);
            let synced = sync && !rt.sync_prev;
            rt.sync_prev = sync;
            let prev_phase = rt.phase;
            rt.phase = (rt.phase + rate_hz * dt).fract();
            let wrapped = rt.phase < prev_phase || synced;
            if synced {
                rt.phase = 0.0;
                rt.euclid_step = 0;
            }
            if wrapped {
                rt.cycle = rt.cycle.wrapping_add(1);
                if human > 0.0 && !synced {
                    rt.phase = (rt.phase + rt.rand() * human * 0.05).rem_euclid(1.0);
                }
                match source {
                    S_EUCLID => {
                        let steps = ln.euclid_steps.load(Ordering::Relaxed).max(1) as usize;
                        rt.euclid_step = (rt.euclid_step + 1) % steps;
                    }
                    S_SH => rt.sh_value = rt.rand(),
                    S_SMOOTH => {
                        rt.sh_prev = rt.sh_value;
                        rt.sh_value = rt.rand();
                    }
                    S_ENVELOPE => rt.env_rising = true,
                    _ => {}
                }
            }

            let shifted = (rt.phase + ln.phase.get()).rem_euclid(1.0);
            let width = ln.width.get();
            let mut value = match source {
                S_TRIANGLE => if shifted < 0.5 { shifted * 4.0 - 1.0 } else { 3.0 - shifted * 4.0 },
                S_SINE => (shifted * std::f32::consts::TAU).sin(),
                S_EUCLID => {
                    let steps = ln.euclid_steps.load(Ordering::Relaxed).max(1) as usize;
                    let mut pattern = [false; MAX_EUCLID_STEPS];
                    euclidean_pattern(steps, ln.euclid_pulses.load(Ordering::Relaxed) as usize, ln.euclid_rotation.load(Ordering::Relaxed) as usize, &mut pattern);
                    if pattern[rt.euclid_step % steps] { 1.0 } else { -1.0 }
                }
                S_SH => rt.sh_value,
                S_SMOOTH => {
                    let t = 0.5 - 0.5 * (shifted * std::f32::consts::PI).cos();
                    rt.sh_prev + (rt.sh_value - rt.sh_prev) * t
                }
                S_CURVE => {
                    let pos = shifted * CURVE_PTS as f32;
                    let i = (pos as usize).min(CURVE_PTS - 1);
                    let frac = pos - i as f32;
                    let a = ln.curve[i].get();
                    let b = ln.curve[(i + 1) % CURVE_PTS].get();
                    (a + (b - a) * frac) * 2.0 - 1.0
                }
                S_ENVELOPE => {
                    if rt.env_rising {
                        rt.env += dt / time_of(ln.attack.get());
                        if rt.env >= 1.0 {
                            rt.env = 1.0;
                            rt.env_rising = false;
                        }
                    } else {
                        rt.env *= (-dt / (time_of(ln.release.get()) * 0.25)).exp();
                    }
                    rt.env
                }
                S_FOLLOWER => {
                    let target = (peak * (1.0 + ln.follow_gain.get() * 15.0)).clamp(0.0, 1.0);
                    let time = if target > rt.follow_env { time_of(ln.attack.get()) } else { time_of(ln.release.get()) };
                    rt.follow_env += (target - rt.follow_env) * (1.0 - (-dt / time).exp());
                    rt.follow_env
                }
                S_MANUAL => 1.0,
                S_FROM => {
                    let f = ln.from.load(Ordering::Relaxed);
                    if f == NO_SOURCE { 0.0 } else { self.modbus.read_source(f) }
                }
                S_JACK => self.params.jack_in[ln.jack.load(Ordering::Relaxed) % MAX_LANES].get().clamp(-1.0, 1.0),
                s => shape_value(s, shifted, width),
            };
            if ln.invert.load(Ordering::Relaxed) {
                value = if is_unipolar(source) { 1.0 - value } else { -value };
            }
            let slew_coef = 1.0 - (-dt / (0.001 + ln.slew.get() * 0.3)).exp();
            rt.slew_state += (value - rt.slew_state) * slew_coef;
            let mut out = (rt.slew_state * ln.level.get() + ln.offset.get()).clamp(-1.0, 1.0);
            if ln.quantizer_on.load(Ordering::Relaxed) {
                out = quantize(out, ln.quantizer_scale.load(Ordering::Relaxed) as usize, ln.quantizer_root.load(Ordering::Relaxed));
            }
            raw[c] = out;
        }

        // Pass 2: logic between lanes, polarity, master, and out.
        for c in 0..count {
            let ln = &self.params.lanes[c];
            let awake = ln.awake.load(Ordering::Relaxed);
            let mut value = 0.0;
            if awake {
                value = raw[c];
                let op = ln.logic.load(Ordering::Relaxed);
                if op != 0 {
                    value = combine(op, value, raw[ln.logic_with.load(Ordering::Relaxed) % count]);
                }
                let unipolar = is_unipolar(ln.source.load(Ordering::Relaxed) % SOURCE_NAMES.len() as u32);
                let to_positive = if unipolar { value } else { value * 0.5 + 0.5 };
                value = match ln.polarity.load(Ordering::Relaxed) % 3 {
                    1 => to_positive,
                    2 => -to_positive,
                    _ => value,
                };
                value = (value * master).clamp(-1.0, 1.0);
            }
            ln.monitor.set(value);
            let head = ln.head.load(Ordering::Relaxed);
            ln.history[head % HISTORY].store(value.to_bits(), Ordering::Relaxed);
            ln.head.store(head.wrapping_add(1), Ordering::Release);
            let (t1, t2, a2) = (ln.target.load(Ordering::Relaxed), ln.target2.load(Ordering::Relaxed), ln.amount2.get());
            self.write(c, 0, t1, value);
            self.write(c, 1, t2, (value * a2).clamp(-1.0, 1.0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app_with(bus: Arc<ModBus>, audio: Arc<AudioBus>) -> CvToolsApp {
        CvToolsApp::new(Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(1.0)), bus, audio)
    }

    thread_local! {
        /// The app's one running processor: lanes hold their cables on the dials
        /// for as long as it lives, like the audio thread's copy does.
        static RUNNING: std::cell::RefCell<std::collections::HashMap<usize, Box<dyn AudioProcessor>>> = Default::default();
    }

    fn run(app: &mut CvToolsApp, blocks: usize) {
        let key = app as *const CvToolsApp as usize;
        let mut p = RUNNING.with(|r| r.borrow_mut().remove(&key)).unwrap_or_else(|| app.audio_processor().unwrap());
        let mut out = [0.0f32; 1024];
        for _ in 0..blocks {
            p.process(&mut out, 2, 48_000.0);
        }
        RUNNING.with(|r| r.borrow_mut().insert(key, p));
    }

    fn routed() -> (CvToolsApp, Arc<crate::util::AtomicF32>) {
        let bus = Arc::new(ModBus::new());
        let target = bus.register("test: in");
        let app = app_with(bus, Arc::new(AudioBus::new()));
        app.lane(0).target.store(1, Ordering::Relaxed);
        (app, target)
    }

    #[test]
    fn a_lane_writes_its_cv_into_the_target_it_is_routed_to() {
        let (mut app, target) = routed();
        run(&mut app, 8);
        assert_ne!(target.get(), 0.0);
        assert!(app.lane(0).monitor.get().abs() <= 1.0);
    }

    #[test]
    fn a_sculpted_curve_is_what_the_lane_plays() {
        let (mut app, target) = routed();
        app.lane(0).source.store(S_CURVE, Ordering::Relaxed);
        for p in &app.lane(0).curve {
            p.set(1.0);
        }
        run(&mut app, 4);
        assert!((target.get() - 1.0).abs() < 1e-3, "all points high is a steady +1, got {}", target.get());
        app.fill_curve(0, 4);
        run(&mut app, 4);
        assert!(target.get().abs() < 1e-3, "flat 0.5 is centred");
    }

    #[test]
    fn polarity_positive_keeps_a_bipolar_lane_inside_zero_to_one() {
        let (mut app, target) = routed();
        app.lane(0).polarity.store(1, Ordering::Relaxed);
        let mut p = app.audio_processor().unwrap();
        let mut out = [0.0f32; 1024];
        for _ in 0..400 {
            p.process(&mut out, 2, 48_000.0);
            assert!((0.0..=1.0).contains(&target.get()), "{}", target.get());
        }
    }

    #[test]
    fn a_sleeping_lane_sends_zero_and_wakes_again() {
        let (mut app, target) = routed();
        run(&mut app, 4);
        app.lane(0).awake.store(false, Ordering::Relaxed);
        run(&mut app, 2);
        assert_eq!(target.get(), 0.0);
        app.lane(0).awake.store(true, Ordering::Relaxed);
        run(&mut app, 8);
        assert_ne!(target.get(), 0.0);
    }

    #[test]
    fn logic_between_lanes_gates_and_masks() {
        assert_eq!(combine(3, 0.5, 0.5), 1.0);
        assert_eq!(combine(3, 0.5, -0.5), -1.0);
        assert_eq!(combine(4, -0.5, 0.5), 1.0);
        assert_eq!(combine(5, 0.5, 0.5), -1.0);
        assert_eq!(combine(6, 0.0, -1.0), 1.0);
        assert_eq!(combine(2, 0.7, 1.0), 0.7);
        assert_eq!(combine(2, 0.7, -1.0), 0.0);
        assert_eq!(combine(8, 0.25, 0.5), -0.25);
        assert_eq!(combine(0, 0.3, 0.9), 0.3);
    }

    #[test]
    fn a_lane_can_combine_with_another_lane() {
        let (mut app, target) = routed();
        // Lane 1 is a fixed +1, lane 0 mixes with it: the result sits above lane 0's own value.
        app.lane(1).source.store(S_MANUAL, Ordering::Relaxed);
        app.lane(0).source.store(S_MANUAL, Ordering::Relaxed);
        app.lane(0).offset.set(-1.0);
        app.lane(0).level.set(0.0);
        app.lane(0).logic.store(7, Ordering::Relaxed); // Add
        app.lane(0).logic_with.store(1, Ordering::Relaxed);
        app.lane(1).level.set(0.0);
        app.lane(1).offset.set(0.5);
        run(&mut app, 4);
        assert!((target.get() + 0.5).abs() < 1e-3, "-1 + 0.5 = -0.5, got {}", target.get());
    }

    #[test]
    fn a_follower_turns_another_apps_audio_into_cv() {
        let bus = Arc::new(ModBus::new());
        let target = bus.register("test: in");
        let audio = Arc::new(AudioBus::new());
        let src = audio.register("Test Synth");
        let mut app = app_with(bus, Arc::clone(&audio));
        app.lane(0).target.store(1, Ordering::Relaxed);
        app.lane(0).source.store(S_FOLLOWER, Ordering::Relaxed);
        app.lane(0).follow.store(audio.index_of("Test Synth").unwrap(), Ordering::Relaxed);
        app.lane(0).attack.set(0.0);
        app.lane(0).release.set(0.0);
        run(&mut app, 4);
        assert!(target.get() < 0.01, "silence follows to zero");
        *src.lock().unwrap() = vec![0.5; 512];
        run(&mut app, 8);
        assert!(target.get() > 0.5, "a loud source raises the CV, got {}", target.get());
        *src.lock().unwrap() = vec![0.0; 512];
        run(&mut app, 40);
        assert!(target.get() < 0.05, "and it falls when the source stops");
    }

    #[test]
    fn a_lane_fed_from_another_apps_output_moves_its_target() {
        let bus = Arc::new(ModBus::new());
        let target = bus.register("Plaits: Pulse W");
        let src = bus.declare_source("Marbles", "Marbles: X1").unwrap();
        let mut app = app_with(Arc::clone(&bus), Arc::new(AudioBus::new()));
        let spec = crate::app::CvLaneSpec { shape: "From app".into(), clock: "x1".into(), target: bus.index_of("Plaits: Pulse W").unwrap(), level: 1.0, follow: None, from: Some(src), invert: false };
        assert!(app.set_cv_lane(0, &spec));
        app.lane(0).slew.set(0.0);
        bus.set_source(src, 0.6);
        run(&mut app, 8);
        assert!((target.get() - 0.6).abs() < 0.05, "the source's value reaches the dial, got {}", target.get());
        bus.set_source(src, -0.4);
        run(&mut app, 8);
        assert!((target.get() + 0.4).abs() < 0.05, "and follows it, got {}", target.get());
        assert_eq!(app.cv_lane_for(bus.index_of("Plaits: Pulse W").unwrap()).unwrap().1.from, Some(src));
    }

    #[test]
    fn two_lanes_into_one_dial_add_up_and_letting_go_of_one_restores_the_other() {
        let bus = Arc::new(ModBus::new());
        let target = bus.register("Plaits: Pulse W");
        let t = bus.index_of("Plaits: Pulse W").unwrap();
        let a = bus.declare_source("Marbles", "Marbles: X1").unwrap();
        let b = bus.declare_source("Marbles", "Marbles: Y").unwrap();
        let mut app = app_with(Arc::clone(&bus), Arc::new(AudioBus::new()));
        let spec = |from: usize, level: f32, invert: bool| crate::app::CvLaneSpec { shape: "From app".into(), clock: "x1".into(), target: t, level, follow: None, from: Some(from), invert };
        assert!(app.set_cv_lane(0, &spec(a, 1.0, false)));
        app.lane(0).slew.set(0.0);
        bus.set_source(a, 0.3);
        bus.set_source(b, 0.2);
        run(&mut app, 8);
        assert!((target.get() - 0.3).abs() < 0.02, "one source alone, got {}", target.get());
        assert!(app.set_cv_lane(1, &spec(b, 0.5, false)));
        app.lane(1).slew.set(0.0);
        run(&mut app, 8);
        assert!((target.get() - (0.3 + 0.2 * 0.5)).abs() < 0.02, "two sources are summed (depth applies to each), got {}", target.get());
        assert!(app.set_cv_lane(1, &spec(b, 0.5, true)));
        run(&mut app, 8);
        assert!((target.get() - (0.3 - 0.2 * 0.5)).abs() < 0.02, "an inverted source subtracts, got {}", target.get());
        assert!(app.clear_cv_lane(1));
        run(&mut app, 8);
        assert!((target.get() - 0.3).abs() < 0.02, "taking one away restores the other alone, got {}", target.get());
    }

    #[test]
    fn a_follower_with_no_source_is_silent_not_a_guess() {
        let (mut app, target) = routed();
        app.lane(0).source.store(S_FOLLOWER, Ordering::Relaxed);
        run(&mut app, 8);
        assert!(target.get().abs() < 1e-3);
    }

    #[test]
    fn the_envelope_fires_on_the_clock_and_on_sync() {
        let (mut app, target) = routed();
        app.lane(0).source.store(S_ENVELOPE, Ordering::Relaxed);
        app.lane(0).attack.set(0.0);
        app.lane(0).release.set(0.3);
        app.params.bpm.set(MAX_BPM);
        app.lane(0).clock_mod.store(0, Ordering::Relaxed);
        run(&mut app, 2);
        app.lane(0).sync.store(true, Ordering::Relaxed);
        run(&mut app, 1);
        assert!(target.get() > 0.2, "sync fires it, got {}", target.get());
    }

    #[test]
    fn a_second_target_gets_its_own_amount() {
        let bus = Arc::new(ModBus::new());
        let a = bus.register("test: a");
        let b = bus.register("test: b");
        let mut app = app_with(bus, Arc::new(AudioBus::new()));
        app.lane(0).source.store(S_MANUAL, Ordering::Relaxed);
        app.lane(0).level.set(0.0);
        app.lane(0).offset.set(0.8);
        app.lane(0).target.store(1, Ordering::Relaxed);
        app.lane(0).target2.store(2, Ordering::Relaxed);
        app.lane(0).amount2.set(-0.5);
        run(&mut app, 2);
        assert!((a.get() - 0.8).abs() < 1e-3);
        assert!((b.get() + 0.4).abs() < 1e-3, "attenuverted, got {}", b.get());
    }

    #[test]
    fn every_menu_row_edits_and_resets_without_panicking() {
        let mut app = app_with(Arc::new(ModBus::new()), Arc::new(AudioBus::new()));
        for source in 0..SOURCE_NAMES.len() as u32 {
            for c in 0..app.num_lanes() {
                app.lane(c).source.store(source, Ordering::Relaxed);
                app.lane(c).quantizer_on.store(true, Ordering::Relaxed);
                app.lane(c).logic.store(3, Ordering::Relaxed);
                app.lane(c).target2.store(1, Ordering::Relaxed);
            }
            for (_, sel) in app.controller_entries() {
                for d in [1, -1, 5, -5] {
                    app.edit(sel, d);
                }
                app.reset(sel);
                let _ = (app.leaf_name(sel), app.leaf_value(sel));
            }
            let _ = app.slint_rows();
        }
    }

    /// What the lane limit costs: the lanes run every block whether or not anything is patched into them.
    #[test]
    fn many_lanes_cost_is_measured() {
        let time = |lanes: usize| {
            let mut app = app_with(Arc::new(ModBus::new()), Arc::new(AudioBus::new()));
            while app.num_lanes() < lanes {
                app.edit(Selection::Lanes, 1);
            }
            let mut p = app.audio_processor().unwrap();
            let mut buf = vec![0.0f32; 512];
            for _ in 0..50 {
                p.process(&mut buf, 2, 48_000.0);
            }
            let t = std::time::Instant::now();
            for _ in 0..400 {
                p.process(&mut buf, 2, 48_000.0);
            }
            t.elapsed().as_secs_f64() / 400.0 / (256.0 / 48_000.0) * 100.0
        };
        let (a, b) = (time(DEFAULT_LANES), time(MAX_LANES));
        eprintln!("CV TOOLS: {DEFAULT_LANES} lanes {a:.2}% of real time, {MAX_LANES} lanes {b:.2}%");
        assert!(b < 30.0, "{MAX_LANES} lanes cost {b:.1}% of real time");
    }

    #[test]
    fn lanes_start_at_sixteen_and_grow_without_losing_a_lane_s_settings() {
        let mut app = app_with(Arc::new(ModBus::new()), Arc::new(AudioBus::new()));
        assert_eq!(app.num_lanes(), DEFAULT_LANES);
        app.lane(15).level.set(0.25);
        app.edit(Selection::Lanes, 1);
        assert_eq!(app.num_lanes(), 17);
        assert_eq!(app.rows_with_groups(&app.expanded, false).iter().filter(|r| matches!(r, Row::Group(_))).count(), 18, "Global plus one group per lane");
        assert_eq!(app.visible_rows().iter().filter(|r| matches!(r, Row::Group(_))).count(), 2, "the screen lists Global and the chosen lane only");
        for _ in 0..MAX_LANES + 36 {
            app.edit(Selection::Lanes, 1);
        }
        assert_eq!(app.num_lanes(), MAX_LANES);
        app.last_lane = MAX_LANES - 1;
        for _ in 0..MAX_LANES - 4 {
            app.edit(Selection::Lanes, -1);
        }
        assert_eq!(app.num_lanes(), 4);
        assert_eq!(app.last_lane, 3, "the chosen lane follows the last one in");
        app.reset(Selection::Lanes);
        assert_eq!(app.num_lanes(), DEFAULT_LANES);
        assert_eq!(app.lane(15).level.get(), 0.25, "a lane that left and came back is as it was");
        run(&mut app, 4);
        assert!(app.lane(16).monitor.get() == 0.0, "a lane past the count writes nothing");
    }

    #[test]
    fn a_rig_can_set_a_lane_by_name_and_it_writes_its_target() {
        let bus = Arc::new(ModBus::new());
        let target = bus.register("Rings: Position");
        let mut app = app_with(Arc::clone(&bus), Arc::new(AudioBus::new()));
        let spec = crate::app::CvLaneSpec { shape: "Sine".into(), clock: "/2".into(), target: bus.index_of("Rings: Position").unwrap(), level: 0.3, follow: None, from: None, invert: false };
        assert!(app.set_cv_lane(20, &spec), "a lane past the count is reached by growing");
        assert_eq!(app.num_lanes(), 21);
        assert_eq!(app.lane(20).source.load(Ordering::Relaxed), S_SINE);
        assert_eq!(app.lane(20).clock_mod.load(Ordering::Relaxed), 2);
        run(&mut app, 40);
        assert!(target.get().abs() > 0.0 && target.get().abs() <= 0.3 + 1e-4, "the lane moves Rings' position within its depth: {}", target.get());
        assert!(!app.set_cv_lane(0, &crate::app::CvLaneSpec { shape: "Nope".into(), ..spec }), "an unknown shape is refused");
    }

    #[test]
    fn a_held_dial_finds_its_lane_and_can_let_it_go() {
        let bus = Arc::new(ModBus::new());
        let _t = bus.register("Rings: Position");
        let mut app = app_with(Arc::clone(&bus), Arc::new(AudioBus::new()));
        let target = bus.index_of("Rings: Position").unwrap();
        assert!(app.cv_lane_for(target).is_none());
        let free = app.free_cv_lane().unwrap();
        let spec = crate::app::CvLaneSpec { shape: "Triangle".into(), clock: "x2".into(), target, level: 0.4, follow: None, from: None, invert: false };
        assert!(app.set_cv_lane(free, &spec));
        let (lane, found) = app.cv_lane_for(target).unwrap();
        assert_eq!(lane, free);
        assert_eq!(found, spec);
        assert!(app.clear_cv_lane(lane));
        assert!(app.cv_lane_for(target).is_none());
        assert_eq!(app.free_cv_lane(), Some(lane), "a cleared lane is free again");
    }

    #[test]
    fn the_history_ring_keeps_the_last_outputs_in_order_without_a_lock() {
        let mut app = app_with(Arc::new(ModBus::new()), Arc::new(AudioBus::new()));
        run(&mut app, HISTORY + 20);
        let h = app.history(0);
        assert_eq!(h.len(), HISTORY);
        let ln = app.lane(0);
        assert_eq!(ln.head.load(Ordering::Relaxed), HISTORY + 20);
        assert_eq!(h[HISTORY - 1], ln.monitor.get(), "the newest point is the live value");
    }

    #[test]
    fn the_rove_screen_shows_only_the_active_lanes_on_a_fixed_scale() {
        let mut app = app_with(Arc::new(ModBus::new()), Arc::new(AudioBus::new()));
        run(&mut app, 3);
        // Nothing is routed: just the chosen lane.
        match app.slint_extra() {
            crate::app::SlintExtra::Rove(r) => {
                assert_eq!(r.graph, 11);
                assert_eq!(r.extras.len(), 0);
                assert_eq!(r.leds.len(), 1);
                assert_eq!(r.led_labels, vec!["L1".to_string()]);
                assert_eq!(r.led_active, 0);
                assert_eq!(r.dials.len(), 4);
            }
            _ => panic!("the play view is the Rove screen"),
        }
        // Lanes 3 and 5 send somewhere: they join, under their own numbers.
        app.lane(2).target.store(1, Ordering::Relaxed);
        app.lane(4).target2.store(1, Ordering::Relaxed);
        run(&mut app, 3);
        match app.slint_extra() {
            crate::app::SlintExtra::Rove(r) => {
                assert_eq!(r.led_labels, vec!["L1".to_string(), "L3".to_string(), "L5".to_string()]);
                assert_eq!(r.extras.len(), 2);
                assert_eq!(r.led_active, 0);
            }
            _ => panic!("the play view is the Rove screen"),
        }
        // A sleeping lane is not active; the picker still reaches every lane and the chosen one is always shown.
        app.lane(2).awake.store(false, Ordering::Relaxed);
        app.last_lane = 6;
        match app.slint_extra() {
            crate::app::SlintExtra::Rove(r) => {
                assert_eq!(r.led_labels, vec!["L5".to_string(), "L7".to_string()]);
                assert_eq!(r.led_active, 1);
            }
            _ => panic!("the play view is the Rove screen"),
        }
        // The menu lists the same lanes; the controller map keeps all of them.
        let groups = |a: &CvToolsApp| a.visible_rows().iter().filter(|r| matches!(r, Row::Group(g) if *g > 0)).count();
        assert_eq!(groups(&app), 2);
        assert_eq!(app.controller_entries().iter().map(|e| e.0).max(), Some(DEFAULT_LANES));
    }

    #[test]
    fn d_pad_picks_the_lane_the_knobs_shape() {
        let mut app = app_with(Arc::new(ModBus::new()), Arc::new(AudioBus::new()));
        app.tick(&Input { navigation_steps: -1, ..Default::default() });
        assert_eq!(app.last_lane, 1);
        app.tick(&Input { knob2: -3, ..Default::default() });
        assert!(app.lane(1).level.get() < 1.0);
        assert_eq!(app.lane(0).level.get(), 1.0);
    }

    #[test]
    fn stopping_the_clock_silences_every_route() {
        let (mut app, target) = routed();
        run(&mut app, 4);
        assert_ne!(target.get(), 0.0, "the lane is moving the dial");
        app.toggle_running();
        run(&mut app, 1);
        assert_eq!(target.get(), 0.0);
        assert_eq!(app.transport_action(), Some("PLAY"));
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn crate::app::App> {
    let mut app = CvToolsApp::new(ctx.named("sensitivity"), ctx.named("nav_speed"), ctx.get(), ctx.get());
    app.slide = Some(crate::ui_kit::slide_kit::Slide::new(&slide::SPEC));
    Box::new(app)
}

/// A fresh app with its slide up, for the slide's tests.
#[cfg(test)]
pub fn slide_test_app() -> CvToolsApp {
    let mut app = CvToolsApp::new(Arc::new(AtomicF32::new(1.0)), Arc::new(AtomicF32::new(1.0)), Arc::new(ModBus::new()), Arc::new(AudioBus::new()));
    app.slide = Some(crate::ui_kit::slide_kit::Slide::new(&slide::SPEC));
    app
}

/// The real range of each numeric row of this app's menu (what its edit code clamps to), for the row bars.
const ROW_RANGES: &[crate::app::Range] = &[
    crate::app::Range::new("BPM", 20.0, 300.0, 0.0),
    crate::app::Range::new("Lanes", 1.0, 320.0, 0.0),
    crate::app::Range::pick("Polarity", &POLARITY_NAMES),
    crate::app::Range::pick("Clock Mod", &["/8", "/4", "/2", "x1", "x2", "x3", "x4", "x8", "x16"]),
];
