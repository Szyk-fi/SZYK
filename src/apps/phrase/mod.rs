//! Phrase: a pattern generator for any instrument, from one note to sixteen bars.
//!
//! What it is. Phrase makes note patterns with real algorithms (Euclidean rhythms, probability fields, Markov chains of scale
//! degrees, cellular automata and Life, L-systems, melodic contours, motifs with development, polyrhythm), over a chord
//! progression, in a scale, in any of twelve meters and seven step resolutions. Everything is deterministic from a seed: the same
//! settings give the same pattern on every machine, and the settings are the pattern's shareable code. A pattern has four lanes
//! (lead, bass, chords, drums). Each lane plays on its own note output (to any instrument on the note bus, or to a MIDI out
//! route) or on Phrase's own small voices, so the app is never silent for want of another instrument.
//!
//! The screen thread makes patterns (`gens.rs`, `ops.rs`), the audio thread plays them against the shared transport
//! (`engine.rs`), and six views draw them (`views.rs`): TERRAIN, SPIRAL, STARS, LAB, FALL, HEAT. See docs/PHRASE.md.

#![allow(dead_code)]

pub mod engine;
pub mod gens;
pub mod model;
pub mod slide;
pub mod ops;
pub mod snap;
pub mod theory;
pub mod ui;
pub mod views;

#[cfg(test)]
pub(crate) mod tests;

use crate::app::{App, Input, Param, RowShape, ScreenExtra, SlintExtra};
use crate::apps::pedalboard::canvas::Canvas;
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::clock::{Clock, Snap, Transport, TransportMode};
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::note_bus::{NoteBus, NoteOut, NoteRoute};
use crate::util::AtomicF32;
use engine::*;
use gens::{generate, mono_lanes, Layers};
use model::*;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};
use ui::*;

pub const NAME: &str = "Phrase";
pub const ID: &str = "phrase";
pub const STATUS_FRAMES: u32 = 170;
pub const TICK_S: f32 = 1.0 / 60.0;
pub const LANE_ROUTE_NAMES: [&str; 4] = ["Phrase Lead", "Phrase Bass", "Phrase Chords", "Phrase Drums"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    Generate,
    Reroll,
    Lock,
    Freeze,
    Mutate,
    RotL,
    RotR,
    Reverse,
    Double,
    Halve,
    Copy,
    Paste,
    Morph,
    Teach,
    ClearLane,
    ClearAll,
    Export,
    Silence,
}

impl Act {
    pub fn label(self) -> &'static str {
        match self {
            Act::Generate => "Generate new",
            Act::Reroll => "Reroll this lane",
            Act::Lock => "Lock this lane",
            Act::Freeze => "Freeze this bar",
            Act::Mutate => "Mutate",
            Act::RotL => "Rotate left",
            Act::RotR => "Rotate right",
            Act::Reverse => "Reverse",
            Act::Double => "Double the length",
            Act::Halve => "Halve the length",
            Act::Copy => "Copy this bar",
            Act::Paste => "Paste into this bar",
            Act::Morph => "Morph A to B",
            Act::Teach => "Teach Markov",
            Act::ClearLane => "Clear this lane",
            Act::ClearAll => "Clear all",
            Act::Export => "Save MIDI file",
            Act::Silence => "Silence",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Row {
    P(usize),
    Plays,
    Inst(usize),
    Act(Act),
}

use Row::{Act as A, P};

/// The sheet's rows, in pages of at most twelve.
pub const PAGES: [(usize, usize); 6] = [(0, 12), (12, 12), (24, 12), (36, 12), (48, 12), (60, 6)];
pub const PAGE_TITLES: [&str; 6] = ["PATTERN", "FEEL", "ENGINES", "LANES", "EDIT", "MORE"];
pub const ROWS: [Row; 66] = [
    P(P_STYLE),
    P(P_LEN),
    P(P_METER),
    P(P_RES),
    P(P_SEED),
    P(P_SCALE),
    P(P_ROOT),
    P(P_KEY),
    P(P_OCT),
    P(P_RANGE),
    P(P_BPM),
    P(P_SYNC),
    P(P_DENS),
    P(P_SURP),
    P(P_REP),
    P(P_TENS),
    P(P_INTENT),
    P(P_HUMAN),
    P(P_SWING),
    P(P_GATE),
    P(P_DYN),
    P(P_RATCH),
    P(P_FILL),
    P(P_PHRASE),
    P(P_LEAD),
    P(P_CONTOUR),
    P(P_MARK),
    P(P_LEAP),
    P(P_ROT),
    P(P_RULE),
    P(P_POLY),
    P(P_PROG),
    P(P_HARM),
    P(P_BASS),
    P(P_COMP),
    P(P_KIT),
    P(P_ON0),
    P(P_ON1),
    P(P_ON2),
    P(P_ON3),
    P(P_LV0),
    P(P_LV1),
    P(P_LV2),
    P(P_LV3),
    P(P_LANE),
    Row::Plays,
    P(P_VIEW),
    P(P_MODE),
    A(Act::Generate),
    A(Act::Reroll),
    A(Act::Lock),
    A(Act::Freeze),
    A(Act::Mutate),
    A(Act::RotL),
    A(Act::RotR),
    A(Act::Reverse),
    A(Act::Double),
    A(Act::Halve),
    A(Act::Copy),
    A(Act::Paste),
    A(Act::Morph),
    A(Act::Teach),
    A(Act::ClearLane),
    A(Act::ClearAll),
    A(Act::Export),
    A(Act::Silence),
];

pub fn page_of(row: usize) -> usize {
    PAGES.iter().position(|(a, n)| row >= *a && row < a + n).unwrap_or(0)
}

/// What the audio thread is given.
pub struct Wiring {
    pub sh: Arc<Shared>,
    pub transport: Arc<Transport>,
    pub mix_level: Arc<AtomicF32>,
    pub ext_mix_level: Arc<AtomicF32>,
    pub bus_mix: Arc<Mutex<Vec<f32>>>,
    pub modbus: Arc<ModBus>,
    pub src: [usize; 7],
    pub cv: [Arc<AtomicF32>; 2],
    pub outs: [NoteOut; 4],
}

pub const SRC_NAMES: [&str; 7] = ["Lead V/Oct", "Lead Gate", "Bass V/Oct", "Bass Gate", "Chords Gate", "Drums Trig", "Bar Trig"];

pub struct PhraseApp {
    pub sh: Arc<Shared>,
    wiring: Option<Wiring>,
    routes: Vec<NoteRoute>,
    pub transport: Arc<Transport>,
    pub layout: crate::snap_input::Layout,
    pub snap: snap::SnapState,
    pub pat: Pattern,
    pub info: gens::GenInfo,
    pub layers: Layers,
    hist: ops::History,
    pub ab: [Option<ops::Snap>; 2],
    pub side: usize,
    pub taught: Vec<u8>,
    clip: Vec<Note>,
    pub frozen: u16,
    pub bar_sel: u32,
    /// The settings the pattern on screen was made from.
    pub made: Spec,
    pub dirty: bool,
    pub focus: usize,
    pub menu: bool,
    pub status: String,
    status_age: u32,
    down: bool,
    grab: Option<HitId>,
    press: (f32, f32),
    last_ptr: (f32, f32),
    moved: f32,
    press_t: f32,
    long_done: bool,
    pub scroll: f32,
    pub zoom: f32,
    pub cursor: Option<(usize, u32, u8)>,
    pub t: f32,
    preset_request: bool,
    prev_pads: [bool; 16],
    pub frames: u32,
    /// How long the last generation took, in milliseconds.
    pub gen_ms: f32,
    /// A pattern is on screen that the screen thread did not generate this session (nothing: kept for tests).
    pub exported: Option<std::path::PathBuf>,
    /// The slide (`slide.rs`): the app as one long slide. `None` shows the older screen with its sheet (its own tests).
    pub slide: Option<slide::PhSlide>,
}

impl PhraseApp {
    pub fn new(modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>, notes: Option<Arc<NoteBus>>, clock: Arc<Clock>) -> PhraseApp {
        let (mix_level, ext_mix_level) = mixer.register(NAME, &modbus);
        let bus_mix = bus.register(NAME);
        bus_mix.lock().unwrap().reserve(16_384);
        let cv = [modbus.register("Phrase: Thin"), modbus.register("Phrase: Swing")];
        let src = std::array::from_fn(|i| modbus.declare_source(ID, &format!("{NAME}: {}", SRC_NAMES[i])).unwrap_or(usize::MAX));
        let (routes, outs): (Vec<_>, Vec<_>) = (0..4).map(|i| NoteRoute::new(notes.clone(), LANE_ROUTE_NAMES[i], ID, true)).unzip();
        let outs: [NoteOut; 4] = match outs.try_into() {
            Ok(a) => a,
            Err(_) => unreachable!("four routes"),
        };
        let transport = Arc::new(Transport::new(clock));
        let sh = Arc::new(Shared::new());
        let wiring = Wiring { sh: Arc::clone(&sh), transport: Arc::clone(&transport), mix_level, ext_mix_level, bus_mix, modbus, src, cv, outs };
        PhraseApp::build(sh, transport, Some(wiring), routes)
    }

    /// An app with no audio wiring (the tests build their own engine on its link and clock).
    pub fn bare(clock: Arc<Clock>) -> PhraseApp {
        let routes: Vec<NoteRoute> = (0..4).map(|i| NoteRoute::new(None, LANE_ROUTE_NAMES[i], ID, true).0).collect();
        PhraseApp::build(Arc::new(Shared::new()), Arc::new(Transport::new(clock)), None, routes)
    }

    fn build(sh: Arc<Shared>, transport: Arc<Transport>, wiring: Option<Wiring>, routes: Vec<NoteRoute>) -> PhraseApp {
        let made = Spec::from_table(&sh.t);
        PhraseApp {
            sh,
            wiring,
            routes,
            transport,
            layout: snap::ROVE,
            snap: snap::SnapState::default(),
            pat: Pattern::empty(&made.grid()),
            info: gens::GenInfo::default(),
            layers: Layers::default(),
            hist: ops::History::default(),
            ab: [None, None],
            side: 0,
            taught: Vec::new(),
            clip: Vec::new(),
            frozen: 0,
            bar_sel: 0,
            made,
            dirty: false,
            focus: 0,
            menu: false,
            status: String::new(),
            status_age: 0,
            down: false,
            grab: None,
            press: (0.0, 0.0),
            last_ptr: (0.0, 0.0),
            moved: 0.0,
            press_t: 0.0,
            long_done: false,
            scroll: 0.0,
            zoom: 1.0,
            cursor: None,
            t: 0.0,
            preset_request: false,
            prev_pads: [false; 16],
            frames: 0,
            gen_ms: 0.0,
            exported: None,
            slide: None,
        }
    }

    /// The slide is what is on screen (never on the small SNAP layout).
    pub fn sliding(&self) -> bool {
        self.slide.is_some() && !self.layout.is_snap()
    }

    pub fn say(&mut self, s: impl Into<String>) {
        self.status = s.into();
        self.status_age = 0;
    }

    // ------------------------------------------------------------------ settings

    pub fn lane(&self) -> usize {
        (self.sh.get(P_LANE).max(0) as usize).min(3)
    }
    pub fn view(&self) -> usize {
        self.sh.get(P_VIEW).clamp(0, 5) as usize
    }
    pub fn quick(&self) -> bool {
        self.sh.get(P_MODE) == 0
    }
    /// The QUICK panel is shown under the three pictures that do not need the height.
    pub fn quick_panel(&self) -> bool {
        self.quick() && self.view() < 3
    }
    pub fn spec(&self) -> Spec {
        Spec::from_table(&self.sh.t).with_song_key(crate::song_key::follow())
    }
    pub fn is_empty(&self) -> bool {
        self.pat.notes.is_empty()
    }

    pub fn label(&self, r: Row) -> String {
        match r {
            Row::P(i) => DEFS[i].label.to_string(),
            Row::Plays => "Plays".to_string(),
            Row::Inst(i) => format!("  {}", self.routes[self.lane()].settings().get(i).map_or(String::new(), |s| s.label.clone())),
            Row::Act(a) => a.label().to_string(),
        }
    }

    pub fn show(&self, i: usize) -> String {
        let v = self.sh.get(i);
        let pick = |names: &[&str]| names[(v.max(0) as usize).min(names.len() - 1)].to_string();
        let onoff = |v: i32| if v != 0 { "ON" } else { "OFF" }.to_string();
        match i {
            P_STYLE => pick(&STYLES),
            P_LEN => pick(&LEN_NAMES),
            P_METER => pick(&METER_NAMES),
            P_RES => RES[(v.max(0) as usize).min(RES.len() - 1)].0.to_string(),
            P_SCALE => crate::app::music_scales::SCALE_TYPES[(v.max(0) as usize) % 16].0.to_uppercase(),
            P_ROOT => crate::app::music_scales::ROOT_NAMES[v.rem_euclid(12) as usize].to_string(),
            P_KEY => if v != 0 { "FOLLOW SONG" } else { "OWN" }.to_string(),
            P_OCT => format!("OCT {v}"),
            P_RANGE => format!("{v} OCT"),
            P_BPM => if self.transport.follows() { format!("{} FOLLOW", self.transport.bpm().round() as i32) } else { format!("{v} BPM") },
            P_SYNC => crate::clock::TRANSPORT_ITEMS[(v != 0) as usize].to_string(),
            P_DENS | P_SURP | P_REP | P_HUMAN | P_SWING | P_DYN | P_RATCH | P_INTENT | P_GATE | P_LV0 | P_LV1 | P_LV2 | P_LV3 => format!("{}%", v * 10),
            P_TENS => pick(&TENSIONS),
            P_FILL | P_ON0 | P_ON1 | P_ON2 | P_ON3 => onoff(v),
            P_PHRASE => pick(&PHRASES),
            P_LEAD => pick(&LEADS),
            P_CONTOUR => pick(&CONTOURS),
            P_MARK => pick(&MARKS),
            P_ROT => format!("TURN {v}"),
            P_RULE => theory::rule_name(v as usize),
            P_POLY => POLYS[(v.max(0) as usize).min(7)].iter().map(|n| n.to_string()).collect::<Vec<_>>().join(":"),
            P_PROG => {
                if v <= 0 {
                    "RANDOM".to_string()
                } else {
                    PROGS[((v - 1) as usize).min(PROGS.len() - 1)].0.to_string()
                }
            }
            P_HARM => pick(&HARMS),
            P_BASS => pick(&BASSES),
            P_COMP => pick(&COMPS),
            P_KIT => KITS[(v.max(0) as usize).min(KITS.len() - 1)].name.to_string(),
            P_LANE => pick(&LANE_NAMES),
            P_VIEW => pick(&VIEWS),
            P_MODE => if v == 0 { "QUICK" } else { "ADVANCED" }.to_string(),
            _ => v.to_string(),
        }
    }

    pub fn value(&self, r: Row) -> String {
        match r {
            Row::P(i) => self.show(i),
            Row::Plays => self.routes[self.lane()].label(),
            Row::Inst(i) => self.routes[self.lane()].settings().get(i).map_or(String::new(), |s| s.value.clone()),
            Row::Act(a) => match a {
                Act::Lock => if self.layers.lock[self.lane()] { "LOCKED" } else { "FREE" }.to_string(),
                Act::Freeze => if self.frozen & (1 << self.bar_sel.min(15)) != 0 { format!("BAR {} FROZEN", self.bar_sel + 1) } else { format!("BAR {}", self.bar_sel + 1) },
                Act::Copy | Act::Paste => format!("BAR {}", self.bar_sel + 1),
                Act::Morph => if self.ab[0].is_some() && self.ab[1].is_some() { "READY" } else { "NEEDS A AND B" }.to_string(),
                Act::ClearLane => LANE_NAMES[self.lane()].to_string(),
                Act::Export => "TAP".to_string(),
                _ => "TAP".to_string(),
            },
        }
    }

    pub fn frac(&self, r: Row) -> f32 {
        match r {
            Row::P(i) => self.sh.t.norm(i),
            _ => 0.0,
        }
    }

    pub fn adjust(&mut self, r: Row, d: i32, coarse: bool) {
        if d == 0 {
            return;
        }
        let n = d.abs().min(8);
        match r {
            Row::P(i) => {
                for _ in 0..n {
                    if coarse && i == P_SEED {
                        self.sh.t.set(i, self.sh.get(i) + 10 * d.signum());
                    } else {
                        self.sh.t.nudge(i, d);
                    }
                }
                if !matches!(i, P_VIEW | P_MODE | P_LANE | P_SYNC | P_BPM | P_ON0 | P_ON1 | P_ON2 | P_ON3 | P_LV0 | P_LV1 | P_LV2 | P_LV3) {
                    self.dirty = true;
                }
            }
            Row::Plays => {
                let l = self.lane();
                self.routes[l].step(d.signum());
            }
            Row::Inst(i) => {
                let l = self.lane();
                self.routes[l].adjust(i, d.signum());
            }
            Row::Act(a) => self.act(a),
        }
    }

    pub fn reset(&mut self, r: Row) {
        match r {
            Row::P(i) => {
                self.sh.t.reset(i);
                self.dirty = true;
            }
            Row::Plays => {
                let l = self.lane();
                self.routes[l].reset();
            }
            _ => {}
        }
    }

    /// Which of the played instrument's own settings picks its sound (its engine, model, preset, patch...), so the
    /// slide can put it right beside "Plays". None when the lane plays nothing, its own voices, or an instrument that
    /// published no such setting.
    pub fn engine_row(&self) -> Option<usize> {
        const WORDS: [&str; 9] = ["engine", "preset", "model", "patch", "program", "sound", "algo", "voice", "kit"];
        let s = self.routes[self.lane()].settings();
        WORDS.iter().find_map(|w| s.iter().position(|x| x.label.to_lowercase().contains(w)))
    }

    pub fn list(&self) -> Vec<Row> {
        let mut v = vec![Row::Plays];
        v.extend((0..self.routes[self.lane()].settings().len()).map(Row::Inst));
        v.extend(ROWS.iter().copied().filter(|r| *r != Row::Plays));
        v
    }

    pub fn row(&self) -> Row {
        ROWS[self.focus.min(ROWS.len() - 1)]
    }

    pub fn page(&self) -> usize {
        page_of(self.focus)
    }

    fn page_texts(&self) -> Vec<RowText> {
        let (a, n) = PAGES[self.page()];
        ROWS[a..a + n].iter().map(|&r| RowText { label: self.label(r), value: self.value(r), frac: self.frac(r) }).collect()
    }

    // ------------------------------------------------------------------ making and editing patterns

    fn publish(&mut self) {
        self.sh.publish(&self.pat, self.sh.get(P_SEED) as u32);
    }

    fn snapshot(&self) -> ops::Snap {
        ops::Snap { pat: self.pat.clone(), spec: self.made.clone(), layers: self.layers.clone() }
    }

    fn push_history(&mut self) {
        if !self.is_empty() {
            let s = self.snapshot();
            self.hist.push(s);
        }
    }

    fn restore(&mut self, s: ops::Snap) {
        for i in 0..NP {
            if !matches!(i, P_VIEW | P_MODE | P_LANE | P_SYNC | P_BPM) {
                self.sh.t.set(i, s.spec.v[i]);
            }
        }
        self.pat = s.pat;
        self.layers = s.layers.clone();
        self.made = s.spec.clone();
        let plain = Layers { lock: [false; 4], salt: s.layers.salt };
        self.info = generate(&s.spec, &plain, &Pattern::default(), &self.taught).1;
        self.dirty = false;
        self.publish();
    }

    pub fn undo(&mut self) {
        let cur = self.snapshot();
        if let Some(s) = self.hist.undo(cur) {
            self.restore(s);
            self.say("UNDONE");
        } else {
            self.say("NOTHING TO UNDO");
        }
    }

    pub fn redo(&mut self) {
        let cur = self.snapshot();
        if let Some(s) = self.hist.redo(cur) {
            self.restore(s);
            self.say("REDONE");
        } else {
            self.say("NOTHING TO REDO");
        }
    }

    /// A/B compare: stores what is on screen on this side and shows the other. B starts as a copy of A.
    pub fn toggle_ab(&mut self) {
        if self.is_empty() {
            self.say("MAKE A PATTERN FIRST");
            return;
        }
        let cur = self.snapshot();
        self.ab[self.side] = Some(cur);
        self.side = 1 - self.side;
        match self.ab[self.side].clone() {
            Some(s) => {
                self.restore(s);
                self.say(if self.side == 0 { "A" } else { "B" });
            }
            None => self.say(if self.side == 0 { "A" } else { "B IS A COPY OF A: CHANGE IT, THEN COMPARE" }),
        }
    }

    pub fn start_if_stopped(&mut self) {
        if !self.transport.running() && !self.transport.follows() {
            self.transport.start();
        }
    }

    /// Makes a new pattern. `bump`: a new seed first (a second press gives a different pattern). `start`: start the transport.
    pub fn generate(&mut self, bump: bool, start: bool) {
        if bump && !self.is_empty() {
            let s = self.sh.get(P_SEED);
            self.sh.t.set(P_SEED, (s + 1) % 10_000);
        }
        let spec = self.spec();
        self.push_history();
        let t0 = std::time::Instant::now();
        let (mut p, info) = generate(&spec, &self.layers, &self.pat, &self.taught);
        if self.frozen != 0 {
            ops::freeze_bars(&self.pat, &mut p, self.frozen);
        }
        self.gen_ms = t0.elapsed().as_secs_f32() * 1000.0;
        self.pat = p;
        self.info = info;
        self.made = spec;
        self.dirty = false;
        self.scroll = 0.0;
        self.bar_sel = self.bar_sel.min(self.pat.bars().saturating_sub(1));
        self.publish();
        if start {
            self.start_if_stopped();
        }
    }

    fn reroll_lane(&mut self) {
        let lane = self.lane();
        if self.is_empty() {
            self.generate(false, true);
            return;
        }
        let spec = self.spec();
        self.push_history();
        let mut l = self.layers.clone();
        l.salt[lane] += 1;
        let mut held = l.clone();
        for i in 0..4 {
            held.lock[i] = i != lane;
        }
        let (p, info) = generate(&spec, &held, &self.pat, &self.taught);
        self.layers.salt[lane] = l.salt[lane];
        self.pat = p;
        self.info = info;
        self.made = spec;
        self.publish();
        self.say(format!("{} REROLLED", LANE_NAMES[lane]));
    }

    fn edit(&mut self, f: impl FnOnce(&mut Pattern) -> bool) -> bool {
        if self.is_empty() {
            self.say("MAKE A PATTERN FIRST");
            return false;
        }
        self.push_history();
        let mut p = self.pat.clone();
        let ok = f(&mut p);
        if ok && p.validate().is_ok() {
            self.pat = p;
            self.publish();
            true
        } else {
            self.hist_pop();
            false
        }
    }

    fn hist_pop(&mut self) {
        let cur = self.snapshot();
        let _ = self.hist.undo(cur);
    }

    pub fn act(&mut self, a: Act) {
        let lane = self.lane();
        match a {
            Act::Generate => {
                self.generate(true, true);
                self.say(format!("SEED {}", self.sh.get(P_SEED)));
            }
            Act::Reroll => self.reroll_lane(),
            Act::Lock => {
                self.layers.lock[lane] = !self.layers.lock[lane];
                let on = self.layers.lock[lane];
                self.say(format!("{} {}", LANE_NAMES[lane], if on { "LOCKED: GENERATE LEAVES IT ALONE" } else { "FREE" }));
            }
            Act::Freeze => {
                let b = self.bar_sel.min(15);
                self.frozen ^= 1 << b;
                let on = self.frozen & (1 << b) != 0;
                self.say(format!("BAR {} {}", b + 1, if on { "FROZEN: GENERATE KEEPS IT" } else { "FREE" }));
            }
            Act::Mutate => {
                let seed = self.sh.get(P_SEED) as u64 * 7919 + self.pat.notes.len() as u64;
                let lad = Ladder::new(self.sh.get(P_SCALE) as usize, self.sh.get(P_ROOT));
                let mut n = 0;
                if self.edit(|p| {
                    n = ops::mutate(p, seed, 0.25, &lad);
                    n > 0
                }) {
                    self.say(format!("MUTATED {n} NOTES"));
                }
            }
            Act::RotL => {
                if self.edit(|p| {
                    ops::rotate(p, -1);
                    true
                }) {
                    self.say("ROTATED LEFT ONE STEP");
                }
            }
            Act::RotR => {
                if self.edit(|p| {
                    ops::rotate(p, 1);
                    true
                }) {
                    self.say("ROTATED RIGHT ONE STEP");
                }
            }
            Act::Reverse => {
                if self.edit(|p| {
                    ops::reverse(p);
                    true
                }) {
                    self.say("REVERSED");
                }
            }
            Act::Double => {
                if self.edit(ops::double) {
                    self.say("TWICE AS LONG");
                } else {
                    self.say("TOO LONG TO DOUBLE");
                }
            }
            Act::Halve => {
                if self.edit(ops::halve) {
                    self.say("HALF AS LONG");
                } else {
                    self.say("TOO SHORT TO HALVE");
                }
            }
            Act::Copy => {
                self.clip = ops::copy_bar(&self.pat, self.bar_sel);
                let n = self.clip.len();
                self.say(format!("COPIED BAR {}: {n} NOTES", self.bar_sel + 1));
            }
            Act::Paste => {
                let (clip, b) = (self.clip.clone(), self.bar_sel);
                if clip.is_empty() {
                    self.say("COPY A BAR FIRST");
                } else if self.edit(|p| {
                    ops::paste_bar(p, b, &clip);
                    true
                }) {
                    self.say(format!("PASTED INTO BAR {}", b + 1));
                }
            }
            Act::Morph => {
                if let (Some(a), Some(b)) = (self.ab[0].clone(), self.ab[1].clone()) {
                    let bars = a.pat.bars().max(1);
                    let repeats = (16 / bars).clamp(2, 8);
                    let m = ops::morph(&a.pat, &b.pat, repeats, self.sh.get(P_SEED) as u64, mono_lanes(&self.made));
                    if m.validate().is_ok() && !m.notes.is_empty() {
                        self.push_history();
                        self.pat = m;
                        self.publish();
                        self.say("MORPHED FROM A TO B");
                    } else {
                        self.say("THOSE TWO WILL NOT MORPH");
                    }
                } else {
                    self.say("STORE A AND B FIRST: THE A/B BUTTON");
                }
            }
            Act::Teach => {
                let mut v: Vec<u8> = self.pat.lane_notes(0).iter().map(|n| n.p).collect();
                v.truncate(256);
                let n = v.len();
                self.taught = v;
                if n >= 3 {
                    self.sh.t.set(P_MARK, 1);
                    self.say(format!("LEARNED FROM {n} NOTES: MARKOV SOURCE IS TAUGHT"));
                } else {
                    self.say("NEEDS A LEAD OF THREE NOTES OR MORE");
                }
            }
            Act::ClearLane => {
                if self.edit(|p| {
                    p.clear_lane(lane);
                    true
                }) {
                    self.say(format!("{} CLEARED", LANE_NAMES[lane]));
                }
            }
            Act::ClearAll => {
                if self.edit(|p| {
                    p.notes.clear();
                    true
                }) {
                    self.say("ALL CLEARED");
                }
            }
            Act::Export => self.export(),
            Act::Silence => self.silence(),
        }
    }

    /// Writes the pattern as a standard MIDI file into the app's save folder.
    pub fn export(&mut self) {
        if self.is_empty() {
            self.say("NOTHING TO SAVE");
            return;
        }
        let spec = self.made.clone();
        let (n, d) = METERS[spec.v[P_METER] as usize % METERS.len()];
        let bytes = ops::midi_file(&self.pat, spec.v[P_BPM] as u32, (n, d), spec.v[P_SWING], &format!("Phrase {}", spec.v[P_SEED]));
        let dir = crate::util::saves_dir().join(crate::util::instance::save_key("phrase"));
        let name = format!("phrase-{}-{}-{}.mid", STYLES[spec.v[P_STYLE] as usize % 12].to_lowercase(), spec.v[P_SEED], LEN_NAMES[spec.v[P_LEN] as usize % 11].replace(' ', "").to_lowercase());
        match std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(dir.join(&name), &bytes)) {
            Ok(()) => {
                self.exported = Some(dir.join(&name));
                self.say(format!("SAVED {name}"));
            }
            Err(e) => self.say(format!("COULD NOT SAVE: {e}")),
        }
    }

    // ------------------------------------------------------------------ transport

    pub fn toggle_play(&mut self) {
        if self.transport.running() {
            self.transport.stop();
        } else if self.is_empty() {
            self.generate(false, true);
        } else if !self.transport.follows() {
            self.transport.start();
        }
    }

    fn apply_sync(&mut self) {
        let follow = self.sh.get(P_SYNC) != 0;
        if follow != self.transport.follows() {
            self.transport.set_mode(if follow { TransportMode::Follow } else { TransportMode::Own });
        }
        if !follow {
            let b = self.sh.get(P_BPM) as f32;
            if (self.transport.bpm() - b).abs() > 0.01 {
                self.transport.set_bpm(b);
            }
        }
    }

    // ------------------------------------------------------------------ touch

    /// The part of the picture that scrolls: where the terrain's left edge is and how many ticks it shows.
    pub fn window(&self) -> (f32, f32) {
        let len = self.pat.len.max(1) as f32;
        // a loop shorter than a bar is shown inside a bar, so a single note is a note and not the whole screen
        let bar_full = len.max(bar_ticks(self.made.v[P_METER] as usize) as f32).max(self.pat.bar as f32);
        // very short loops (a note, a beat) are shown a few times their length, so the loop is big enough to see
        let full = if len < bar_full { (len * 4.0).max(self.pat.step as f32 * 8.0).min(bar_full) } else { bar_full };
        let min_span = (self.pat.step as f32 * 4.0).min(full);
        let span = (full / self.zoom).clamp(min_span, full);
        let max_scroll = (full - span).max(0.0);
        let scroll = if self.sh.out.running.load(Relaxed) && self.zoom > 1.01 { (self.sh.out.pos.get() - span * 0.35).clamp(0.0, max_scroll) } else { self.scroll.clamp(0.0, max_scroll) };
        (scroll, span)
    }

    fn tap_terrain(&mut self, x: f32, y: f32, long: bool) {
        if self.view() != 0 {
            return;
        }
        let r = plot_rect(self.quick_panel());
        self.tap_terrain_at(r, x, y, long);
    }

    /// A tap (or a hold) on a terrain drawn in `(px, py, pw, ph)`.
    pub(crate) fn tap_terrain_at(&mut self, (px, py, pw, ph): (i32, i32, i32, i32), x: f32, y: f32, long: bool) {
        if self.is_empty() {
            return;
        }
        let (lx, ly) = (x - px as f32, y - py as f32);
        let g = views::terrain_geo(&self.pat, ph);
        let (scroll, span) = self.window();
        // the roll ends where the names' gutter starts; a tap on the names does nothing
        let rw = pw - g.gutter;
        if lx >= rw as f32 {
            return;
        }
        let time = scroll + lx / rw as f32 * span;
        let (step, len) = (self.pat.step.max(1), self.pat.len);
        if time < 0.0 || time >= len as f32 {
            return;
        }
        let t = (time / step as f32).floor() as u32 * step;
        self.bar_sel = (t / self.pat.bar.max(1)).min(self.pat.bars().saturating_sub(1));
        let (lane, pitch) = if g.drum_h > 0 && ly >= g.drum_y as f32 {
            let row = (((ly - g.drum_y as f32) / (g.drum_h as f32 / 4.0)) as usize).min(3);
            (3usize, [36u8, 38, 42, 45][row])
        } else if ly >= g.top as f32 && ly < (g.top + g.roll_h) as f32 {
            let rows = (g.hi - g.lo + 1) as f32;
            let row_h = g.roll_h as f32 / rows;
            let p = g.lo as f32 + ((g.top + g.roll_h) as f32 - ly) / row_h;
            let lane = self.lane().min(2);
            let lad = Ladder::new(self.sh.get(P_SCALE) as usize, self.sh.get(P_ROOT));
            let m = if lane == 1 || lane == 0 || lane == 2 { lad.snap(p.floor() as i32) } else { p.floor() as i32 };
            (lane, m.clamp(0, 127) as u8)
        } else {
            return;
        };
        self.cursor = Some((lane, t, pitch));
        if long {
            if let Some(i) = ops::note_at(&self.pat, lane, t, pitch as i32) {
                self.push_history();
                let n = &mut self.pat.notes[i];
                n.prob = match n.prob {
                    100 => 75,
                    75 => 50,
                    50 => 25,
                    _ => 100,
                };
                let pr = n.prob;
                self.publish();
                self.say(format!("CHANCE TO PLAY {pr}%"));
            }
            return;
        }
        let vel = 96;
        self.push_history();
        let mut p = self.pat.clone();
        let added = ops::toggle_note(&mut p, lane, t, pitch as i32, step, vel);
        self.pat = p;
        self.publish();
        self.say(if added { "NOTE ADDED" } else { "NOTE REMOVED" });
    }

    fn slider(&mut self, i: usize, x: f32) {
        let v = slider_value(i, x);
        let p = if i == 0 { P_DENS } else { P_SURP };
        if self.sh.get(p) != v {
            self.sh.t.set(p, v);
            if !self.is_empty() {
                self.generate(false, false);
            } else {
                self.dirty = true;
            }
        }
    }

    fn hit(&mut self, id: HitId, x: f32, y: f32) {
        match id {
            HitId::Tab(i) => self.sh.t.set(P_VIEW, i as i32),
            HitId::Mode => {
                let m = if self.quick() { 1 } else { 0 };
                self.sh.t.set(P_MODE, m);
            }
            HitId::Menu => self.menu = true,
            HitId::Play => self.toggle_play(),
            HitId::Gen => self.act(Act::Generate),
            HitId::Undo => self.undo(),
            HitId::Redo => self.redo(),
            HitId::Ab => self.toggle_ab(),
            HitId::Lane(i) => {
                if self.lane() == i {
                    self.act(Act::Lock);
                } else {
                    self.sh.t.set(P_LANE, i as i32);
                }
            }
            HitId::Style(i) => {
                self.sh.t.set(P_STYLE, i as i32);
                for (k, v) in style_values(i) {
                    self.sh.t.set(k, v);
                }
                self.generate(true, true);
                self.say(STYLES[i]);
            }
            HitId::Len(i) => {
                self.sh.t.set(P_LEN, QUICK_LENS[i] as i32);
                self.generate(false, true);
                self.say(QUICK_LEN_NAMES[i]);
            }
            HitId::Slider(i) => {
                self.grab = Some(HitId::Slider(i));
                self.slider(i, x);
            }
            HitId::Plot => {
                self.grab = Some(HitId::Plot);
            }
            HitId::Row(i) => {
                let (a, _) = PAGES[self.page()];
                let g = a + i;
                if self.focus == g {
                    let (rx, _, rw, _) = row_rect(i);
                    let mid = (rx + rw / 2) as f32;
                    self.adjust(ROWS[g], if x >= mid { 1 } else { -1 }, false);
                } else {
                    self.focus = g;
                }
            }
            HitId::Page => {
                let next = (self.page() + 1) % PAGES.len();
                self.focus = PAGES[next].0;
            }
            HitId::Presets => self.preset_request = true,
            HitId::Export => self.export(),
            HitId::Close => self.menu = false,
        }
        let _ = y;
    }

    pub fn pointer(&mut self, x: f32, y: f32) {
        if x < 0.0 || y < 0.0 {
            if self.down {
                if self.grab == Some(HitId::Plot) && self.moved < 10.0 && !self.long_done {
                    let (px, py) = self.press;
                    self.tap_terrain(px, py, false);
                }
            }
            self.down = false;
            self.grab = None;
            return;
        }
        if !self.down {
            self.down = true;
            self.press = (x, y);
            self.last_ptr = (x, y);
            self.moved = 0.0;
            self.press_t = self.t;
            self.long_done = false;
            let hs = hits(self.quick_panel(), self.menu, PAGES[self.page()].1);
            if let Some(h) = hs.iter().find(|h| h.contains(x, y)) {
                self.hit(h.id, x, y);
            }
            return;
        }
        let (dx, dy) = (x - self.last_ptr.0, y - self.last_ptr.1);
        self.moved += dx.abs() + dy.abs();
        self.last_ptr = (x, y);
        match self.grab {
            Some(HitId::Slider(i)) => self.slider(i, x),
            Some(HitId::Plot) if self.moved >= 10.0 && self.view() == 0 => {
                let (_, span) = self.window();
                if dx.abs() >= dy.abs() {
                    self.scroll -= dx / (PW - views::TERRAIN_GUTTER) as f32 * span;
                } else {
                    self.zoom = (self.zoom * (1.0 + dy * 0.01)).clamp(1.0, 16.0);
                }
                let (s, _) = self.window();
                self.scroll = s;
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------------ keys, pads and dials

    fn handle(&mut self, input: &Input) {
        let armed = !input.performance_off;
        if !armed {
            self.grab = None;
        }
        // a held press that has not moved is a long press
        if self.down && self.grab == Some(HitId::Plot) && !self.long_done && self.moved < 10.0 && self.t - self.press_t > 0.55 {
            self.long_done = true;
            let (px, py) = self.press;
            self.tap_terrain(px, py, true);
        }
        if armed {
            let pads = input.grid;
            for i in 0..16 {
                if pads[i] && !self.prev_pads[i] {
                    self.pad(i);
                }
            }
            self.prev_pads = pads;
        } else {
            self.prev_pads = [false; 16];
        }
        if input.shoulder_press[1] {
            self.menu = !self.menu;
        }
        if input.shoulder_press[0] && armed {
            self.act(Act::Generate);
        }
        if input.stick_click && armed {
            self.toggle_play();
        }
        if self.menu {
            if input.navigation_steps != 0 {
                let n = ROWS.len() as i32;
                self.focus = (self.focus as i32 + input.navigation_steps.signum()).rem_euclid(n) as usize;
            }
            let r = self.row();
            if input.nav_select {
                match r {
                    Row::Act(a) => self.act(a),
                    _ => self.reset(r),
                }
            }
            if input.dial1() != 0 {
                self.adjust(r, input.dial1(), true);
            }
            if input.dial2() != 0 {
                self.adjust(r, input.dial2(), false);
            }
        } else {
            if input.dial2() != 0 {
                let v = (self.view() as i32 + input.dial2().signum()).rem_euclid(6);
                self.sh.t.set(P_VIEW, v);
            }
            if input.dial1() != 0 {
                let v = (self.sh.get(P_DENS) + input.dial1().signum()).clamp(0, 10);
                self.sh.t.set(P_DENS, v);
                if !self.is_empty() {
                    self.generate(false, false);
                }
            }
            if input.navigation_steps != 0 {
                let (_, span) = self.window();
                self.scroll -= input.navigation_steps.signum() as f32 * span * 0.25;
                let (s, _) = self.window();
                self.scroll = s;
            }
            if input.nav_select && armed {
                self.toggle_play();
            }
        }
    }

    /// The sixteen pads: lanes, transport, the edits and the views, for a player with no touch screen.
    fn pad(&mut self, i: usize) {
        match i {
            0..=3 => {
                if self.lane() == i {
                    self.act(Act::Lock);
                } else {
                    self.sh.t.set(P_LANE, i as i32);
                    self.say(LANE_NAMES[i]);
                }
            }
            4 => self.toggle_play(),
            5 => self.act(Act::Generate),
            6 => self.undo(),
            7 => self.redo(),
            8 => self.toggle_ab(),
            9 => self.act(Act::Mutate),
            10 => self.act(Act::Reroll),
            11 => self.act(Act::Freeze),
            12 => {
                let v = (self.view() as i32 + 5).rem_euclid(6);
                self.sh.t.set(P_VIEW, v);
            }
            13 => {
                let v = (self.view() as i32 + 1).rem_euclid(6);
                self.sh.t.set(P_VIEW, v);
            }
            14 => self.menu = !self.menu,
            _ => {
                let m = if self.quick() { 1 } else { 0 };
                self.sh.t.set(P_MODE, m);
            }
        }
    }

    // ------------------------------------------------------------------ pictures

    pub fn paint(&mut self) -> Vec<u8> {
        if self.layout.is_snap() {
            return self.paint_snap();
        }
        let mut c = Canvas::new(W as usize, H as usize);
        c.fill(BG);
        let qp = self.quick_panel();
        if self.menu {
            let rows = self.page_texts();
            let (a, _) = PAGES[self.page()];
            let hint = if self.status.is_empty() { String::new() } else { self.status.clone() };
            paint_menu(&mut c, PAGE_TITLES[self.page()], &rows, self.focus - a, self.page(), PAGES.len(), &hint);
            return c.px;
        }
        let (px, py, pw, ph) = plot_rect(qp);
        let (scroll, span) = self.window();
        let lane_on = [self.sh.get(P_ON0) != 0, self.sh.get(P_ON1) != 0, self.sh.get(P_ON2) != 0, self.sh.get(P_ON3) != 0];
        let vd = views::VD {
            pat: &self.pat,
            info: &self.info,
            spec: &self.made,
            pos: self.sh.out.pos.get(),
            running: self.sh.out.running.load(Relaxed),
            t: self.t,
            scroll,
            span,
            lane: self.lane(),
            lane_on,
            cursor: self.cursor,
        };
        let mut sub = Canvas::new(pw as usize, ph as usize);
        views::paint(&mut sub, self.view(), &vd);
        add_layer(&mut c, &sub, px, py);
        if qp {
            paint_quick(&mut c, &STYLES, self.sh.get(P_STYLE) as usize, self.sh.get(P_LEN) as usize, self.sh.get(P_DENS), self.sh.get(P_SURP));
        }
        let status = if !self.status.is_empty() {
            self.status.clone()
        } else if self.dirty && !self.is_empty() {
            "SETTINGS CHANGED: PRESS GENERATE".to_string()
        } else {
            String::new()
        };
        let info = format!("{}  \u{b7}  {}  \u{b7}  {} BPM", self.show(P_STYLE), self.show(P_LEN), self.transport.bpm().round() as i32);
        paint_bars(
            &mut c,
            &Bars {
                view: self.view(),
                names: &VIEWS,
                quick: self.quick(),
                playing: self.transport.running(),
                info: &info,
                status: &status,
                can_undo: self.hist.depth().0 > 0,
                can_redo: self.hist.depth().1 > 0,
                b_side: self.side == 1,
                lane: self.lane(),
                lock: self.layers.lock,
                on: lane_on,
            },
        );
        c.px
    }

    fn let_go(&mut self) {
        self.grab = None;
        self.down = false;
        self.cursor = None;
    }
}

impl App for PhraseApp {
    fn instance_params(&self) -> Vec<Param> {
        self.sh.t.params(&[P_VIEW, P_MODE, P_LANE], |i| self.show(i))
    }
    fn restore_params(&mut self, saved: &[Param]) {
        let keep = (self.sh.get(P_VIEW), self.sh.get(P_MODE), self.sh.get(P_LANE));
        self.sh.t.restore(saved);
        self.sh.t.set(P_VIEW, keep.0);
        self.sh.t.set(P_MODE, keep.1);
        self.sh.t.set(P_LANE, keep.2);
        self.layers = Layers::default();
        self.generate(false, false);
    }
    fn take_preset_request(&mut self) -> bool {
        std::mem::take(&mut self.preset_request)
    }
    fn play_surface(&self) -> bool {
        true
    }
    fn owns_shoulders(&self) -> bool {
        true
    }
    fn on_exit(&mut self) {
        self.snap.map.reset();
        self.let_go();
        self.menu = false;
    }
    fn on_performance_blur(&mut self) {
        self.let_go();
    }
    /// A running Phrase keeps playing when the player leaves the app, like the other generative apps.
    fn needs_background_audio(&self) -> bool {
        self.transport.running()
    }
    fn running(&self) -> Option<bool> {
        Some(self.transport.running())
    }
    fn transport_action(&self) -> Option<&'static str> {
        Some(if self.transport.running() { "STOP" } else { "PLAY" })
    }
    fn toggle_running(&mut self) {
        self.toggle_play();
    }
    fn silence(&mut self) {
        self.transport.stop();
        self.sh.stop_all();
        self.let_go();
    }
    /// A double tap on a row of the list: a setting goes back to its default exactly. (The shell's other way, stepping
    /// it back with the keys, does not reach a row on the slide, where the keys turn the lit setting.)
    fn reset_row(&mut self, row: usize) -> bool {
        match self.list().get(row).copied() {
            Some(r @ (Row::P(_) | Row::Plays)) => {
                self.reset(r);
                true
            }
            _ => false,
        }
    }
    fn wants_fullscreen(&self) -> bool {
        self.sliding()
    }
    fn wide(&self) -> Option<&'static crate::ui_kit::pan::WideSpec> {
        self.sliding().then(|| slide::wide_for(self.slide_count()))
    }
    fn wide_modal(&self) -> bool {
        self.sliding()
    }
    fn wide_own_bar(&self) -> bool {
        self.sliding()
    }
    /// The slide's platter turns the lit setting; the older screen leaves the platter alone.
    fn platter(&self) -> Option<crate::platter::Motor> {
        if self.sliding() {
            self.slide.as_ref().map(|s| s.motor)
        } else {
            None
        }
    }
    fn paint_window(&mut self, _view_x: i32, _w: i32, _h: i32) -> Vec<u8> {
        self.slide_paint()
    }
    fn slint_pointer_wide(&mut self, x: f32, y: f32, _view_x: f32) -> bool {
        if self.sliding() {
            self.slide_pointer(x, y)
        } else {
            self.pointer(x, y);
            true
        }
    }
    fn hint(&self) -> String {
        if self.sliding() {
            return "PLATTER, K2 AND THE D-PAD TURN THE LIT SETTING (L1 FINE) - R1 NEXT SECTION - L1 GENERATE - PADS AS BEFORE".into();
        }
        if self.layout.is_snap() {
            return self.snap_hint();
        }
        if self.menu {
            "\u{2191}\u{2193} ROW \u{B7} \u{25C0}\u{25B6} VALUE \u{B7} SELECT RUNS OR RESETS \u{B7} R1 CLOSES".into()
        } else {
            "L1 GENERATE \u{B7} SELECT PLAY \u{B7} \u{25C0}\u{25B6} VIEW \u{B7} PADS 1-4 LANES \u{B7} R1 SETTINGS".into()
        }
    }
    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        self.pointer(x, y);
    }
    fn slint_extra(&mut self) -> SlintExtra {
        let px = self.paint();
        let (w, h) = if self.layout.is_snap() { (snap::SNAP_W, snap::SNAP_H) } else { (W, H) };
        SlintExtra::Screen(ScreenExtra { frame_rgba: px, width: w as u32, height: h as u32 })
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        self.list().into_iter().map(|r| (self.label(r), self.value(r), false)).collect()
    }
    fn slint_row_shapes(&self) -> Vec<RowShape> {
        let mut shapes: Vec<RowShape> = self
            .list()
            .iter()
            .map(|r| match r {
                Row::P(i) => {
                    let d = &DEFS[*i];
                    if d.max - d.min < 2
                        || matches!(*i, P_STYLE | P_LEN | P_METER | P_RES | P_SCALE | P_ROOT | P_TENS | P_PHRASE | P_LEAD | P_CONTOUR | P_MARK | P_RULE | P_POLY | P_PROG | P_HARM | P_BASS | P_COMP | P_KIT | P_LANE | P_VIEW | P_MODE)
                    {
                        self.sh.t.choice(*i)
                    } else {
                        self.sh.t.slider(*i)
                    }
                }
                _ => RowShape::from_text(&self.value(*r), false),
            })
            .collect();
        let l = self.lane();
        crate::app::place_route_shapes(&mut shapes, &self.slint_rows(), &self.routes[l].labelled_shapes());
        shapes
    }
    fn slint_selected(&self) -> usize {
        let r = ROWS[self.focus.min(ROWS.len() - 1)];
        self.list().iter().position(|x| *x == r).unwrap_or(0)
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        if let Some(r) = self.list().get(index).copied() {
            if let Some(g) = ROWS.iter().position(|x| *x == r) {
                self.focus = g;
            }
            self.adjust(r, delta, delta.abs() > 1);
        }
    }
    fn tick(&mut self, input: &Input) {
        self.frames = self.frames.wrapping_add(1);
        self.t += TICK_S;
        if !self.status.is_empty() {
            self.status_age += 1;
            if self.status_age > STATUS_FRAMES {
                self.status.clear();
            }
        }
        self.apply_sync();
        if self.layout.is_snap() {
            crate::snap_input::SnapApp::snap_tick(self, &crate::snap_input::Keys::from_input(input));
            return;
        }
        if self.sliding() {
            let i2 = self.slide_tick(input);
            self.handle(&i2);
            return;
        }
        self.handle(input);
    }
    fn draw(&mut self, fb: &mut FrameBuffer) {
        use embedded_graphics::mono_font::MonoTextStyle;
        use embedded_graphics::pixelcolor::Rgb565;
        use embedded_graphics::prelude::*;
        use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
        use embedded_graphics::text::Text;
        Rectangle::new(Point::new(0, 0), Size::new(WIDTH as u32, HEIGHT as u32)).into_styled(PrimitiveStyle::with_fill(Rgb565::new(0, 0, 0))).draw(fb).ok();
        let ink = Rgb565::new(31, 44, 10);
        Text::new(NAME, Point::new(16, 30), MonoTextStyle::new(&crate::spleen_fonts::SPLEEN_16X32, ink)).draw(fb).ok();
        let line = format!("{}  {}  {}", STYLES[self.sh.get(P_STYLE) as usize % 12], LEN_NAMES[self.sh.get(P_LEN) as usize % 11], VIEWS[self.view()]);
        Text::new(&line, Point::new(16, 60), MonoTextStyle::new(&crate::spleen_fonts::SPLEEN_6X12, ink)).draw(fb).ok();
    }
    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        self.wiring.take().map(|w| Box::new(PhraseProcessor::new(w)) as Box<dyn AudioProcessor>)
    }
}

pub struct PhraseProcessor {
    w: Wiring,
    eng: Box<Engine>,
    l: [f32; MAXB],
    r: [f32; MAXB],
    mono: [f32; MAXB],
}

impl PhraseProcessor {
    pub fn new(w: Wiring) -> PhraseProcessor {
        PhraseProcessor { w, eng: Engine::new(48_000.0), l: [0.0; MAXB], r: [0.0; MAXB], mono: [0.0; MAXB] }
    }
}

impl AudioProcessor for PhraseProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        let ch = channels.max(1);
        let frames = buffer.len() / ch;
        if frames == 0 || !sample_rate.is_finite() || sample_rate < 1000.0 {
            return;
        }
        self.eng.set_rate(sample_rate);
        let snap = self.w.transport.snap();
        let master = (self.w.mix_level.get() + self.w.ext_mix_level.get()).clamp(0.0, 2.0);
        self.w.sh.cv[0].set(self.w.cv[0].get().clamp(-1.0, 1.0));
        self.w.sh.cv[1].set(self.w.cv[1].get().clamp(-1.0, 1.0));
        let internal: [bool; 4] = std::array::from_fn(|i| self.w.outs[i].internal());
        let mut done = 0;
        while done < frames {
            let n = (frames - done).min(MAXB);
            let sub = Snap { beat: snap.beat_at(done, sample_rate), ..snap };
            self.l[..n].fill(0.0);
            self.r[..n].fill(0.0);
            self.eng.run(&self.w.sh, &sub, &mut self.w.outs, internal, 1.0, &mut self.l[..n], &mut self.r[..n]);
            for i in 0..n {
                let at = (done + i) * ch;
                // the bus tap is taken before the Mixer fader, so a processor reading it does not follow the fader
                if ch == 1 {
                    buffer[at] += (self.l[i] + self.r[i]) * 0.5 * master;
                } else {
                    buffer[at] += self.l[i] * master;
                    buffer[at + 1] += self.r[i] * master;
                }
                self.mono[i] = (self.l[i] + self.r[i]) * 0.5;
            }
            if let Ok(mut b) = self.w.bus_mix.try_lock() {
                if done == 0 {
                    b.clear();
                }
                b.extend_from_slice(&self.mono[..n]);
            }
            done += n;
        }
        let e = &self.eng;
        let on = |b: bool| if b { 1.0 } else { 0.0 };
        let voct = |l: usize| ((e.last_pitch[l] as f32 - 60.0) / crate::modbus::VOCT_SEMITONES_PER_UNIT).clamp(-1.0, 1.0);
        let out = [voct(0), on(e.gates[0] > 0 || e.trig[0] > 0), voct(1), on(e.gates[1] > 0), on(e.gates[2] > 0), on(e.trig[3] > 0), on(e.bar_trig > 0)];
        for (s, v) in self.w.src.iter().zip(out) {
            if *s != usize::MAX {
                self.w.modbus.set_source(*s, v);
            }
        }
        self.w.transport.end_block(frames, sample_rate);
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    let mut a = PhraseApp::new(ctx.get(), ctx.get(), ctx.get(), ctx.try_get(), Clock::shared());
    a.slide = Some(slide::PhSlide::new());
    Box::new(a)
}
