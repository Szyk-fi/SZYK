//! ARP: a flagship arpeggiator. Hold a chord (on the pads, a MIDI keyboard, the on-screen keys, or any app
//! that plays it through the note bus) and it plays the notes one after another, in time with the shared
//! transport (so with the Studio, MIDI clock and every sequencer), to its own voice, to any instrument app or
//! MIDI output ("Plays"), and out as V/Oct, Gate and Trig.
//!
//! * Notes in: pads, MIDI keys, the on-screen keyboard, and the note bus (ARP is an instrument, so Keyboard,
//!   Pads, Chordsmith, a Studio note track... can "Play" it). HOLD latches the chord; a new chord replaces it.
//! * 13 orders (up, down, up/down, down/up, ping-pong, random, as played, chord, converge, diverge, thumb,
//!   pinky, walk), 1 to 4 octaves, an octave shift, gate length, swing, humanize, velocity from the step or
//!   the key.
//! * A pattern of 1 to 64 steps edited by touch: per step on / rest / tie / skip, velocity, gate, ratchet
//!   and probability. A second, independent PITCH lane (its own length, 1 to 64: transposition and a chord-note
//!   pick) makes polyrhythm: 16 against 5 comes round again after 80 steps.
//! * Chord memory: one key plays a chord shape (presets, or learn your own). Scale lock: notes and the
//!   pitch lane's steps land on a scale.
//! * Patterns: 12 factory ones; save your own (one file each under saves/arp). Copies made in the patch map
//!   keep their own folder and remember the pattern they use by name.
//! * Sync: SHARED follows the shared transport and tempo (running: locked to the beat; stopped: free at the
//!   same tempo), FREE runs on ARP's own tempo.
pub(crate) mod engine;
mod pattern;
mod ui;
#[cfg(test)]
mod tests;

use self::engine::{Cfg, Engine, Kind, Lanes, NoteSet, Out, MAX_STEPS, ORDERS, RATES, VEL_MODES};
use self::pattern::{Named, Saved};
use crate::app::{App, Input, Param, PlayDial, RoveExtra, RowShape, Setting, SlintExtra};
use crate::apps::kids_kit::{Ev, Extra, Note, Sound, Tone};
const TONES: [Tone; 8] = [Tone::Pluck, Tone::Soft, Tone::Organ, Tone::Marimba, Tone::Glock, Tone::Chip, Tone::Bass, Tone::Flute];
use crate::clock::Clock;
use crate::display::FrameBuffer;
use crate::led_output::PadColor;
use crate::app::music_scales::SCALE_TYPES;
use crate::note_bus::{NoteBus, NoteCv, NoteCvPlan, NoteOut, NoteRoute, INTERNAL};
use crate::util::AtomicF32;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const NAME: &str = "ARP";
const CHORDS: [(&str, &[i32]); 12] = [
    ("Off", &[]),
    ("Major", &[0, 4, 7]),
    ("Minor", &[0, 3, 7]),
    ("Dom7", &[0, 4, 7, 10]),
    ("Maj7", &[0, 4, 7, 11]),
    ("Min7", &[0, 3, 7, 10]),
    ("Sus2", &[0, 2, 7]),
    ("Sus4", &[0, 5, 7]),
    ("Dim", &[0, 3, 6]),
    ("Aug", &[0, 4, 8]),
    ("Power", &[0, 7]),
    ("Add9", &[0, 4, 7, 14]),
];
/// The chord-memory choices: `CHORDS`, then the one you learned.
const CHORD_CHOICES: usize = CHORDS.len() + 1;
const LENGTHS: [u8; 8] = [4, 8, 12, 16, 24, 32, 48, 64];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Row {
    Arp,
    Pattern,
    Order,
    Rate,
    Octaves,
    Octave,
    Gate,
    Swing,
    Humanize,
    Velocity,
    Steps,
    PitchSteps,
    Hold,
    Chord,
    Learn,
    Scale,
    Root,
    Sync,
    Tempo,
    Restart,
    Pads,
    Plays,
    InstSetting(usize),
    Sound,
    Save,
    Delete,
    Clear,
}

const ROWS: [Row; 26] = [
    Row::Plays, Row::Arp, Row::Pattern, Row::Order, Row::Rate, Row::Octaves, Row::Octave, Row::Gate, Row::Swing, Row::Humanize, Row::Velocity,
    Row::Steps, Row::PitchSteps, Row::Hold, Row::Chord, Row::Learn, Row::Scale, Row::Root, Row::Sync, Row::Tempo, Row::Restart,
    Row::Pads, Row::Sound, Row::Save, Row::Delete, Row::Clear,
];
/// What other apps may list and set under "Plays ARP".
const LISTED: [Row; 8] = [Row::Arp, Row::Pattern, Row::Order, Row::Rate, Row::Octaves, Row::Gate, Row::Swing, Row::Hold];
const DIALS: [Row; 4] = [Row::Rate, Row::Gate, Row::Swing, Row::Order];

/// Settings the audio thread reads, one atomic each.
struct Params {
    on: AtomicBool,
    order: AtomicI32,
    rate: AtomicI32,
    octaves: AtomicI32,
    oct_shift: AtomicI32,
    gate: AtomicI32,
    swing: AtomicI32,
    human: AtomicI32,
    vel_mode: AtomicI32,
    scale: AtomicI32,
    root: AtomicI32,
    shared: AtomicBool,
    tempo: AtomicF32,
    restart: AtomicBool,
    tone: AtomicUsize,
}

struct Shared {
    p: Params,
    set: Mutex<NoteSet>,
    lanes: Mutex<(u32, Lanes)>,
    cur_r: AtomicUsize,
    cur_p: AtomicUsize,
    cur_note: AtomicUsize,
    busy: AtomicBool,
}

impl Shared {
    fn cfg(&self) -> Cfg {
        let p = &self.p;
        let g = |a: &AtomicI32| a.load(Ordering::Relaxed);
        Cfg {
            on: p.on.load(Ordering::Relaxed),
            order: g(&p.order) as u8,
            rate: g(&p.rate) as u8,
            octaves: g(&p.octaves) as u8,
            oct_shift: g(&p.oct_shift) as i8,
            gate: g(&p.gate) as u8,
            swing: g(&p.swing) as u8,
            human: g(&p.human) as u8,
            vel_mode: g(&p.vel_mode) as u8,
            scale: g(&p.scale) as u8,
            root: g(&p.root) as u8,
            shared: p.shared.load(Ordering::Relaxed),
            tempo: p.tempo.get(),
            restart_key: p.restart.load(Ordering::Relaxed),
        }
    }
}

/// The audio side: runs the engine on the sample clock and plays what it says.
struct Player {
    s: Arc<Shared>,
    notes: NoteOut,
    cv: Option<NoteCv>,
    eng: Engine,
    clock: Arc<Clock>,
    lane_gen: u32,
    fi: usize,
}

impl Extra for Player {
    fn block(&mut self, frames: usize, sr: f32) {
        self.notes.advance(frames as u32);
        if let Some(cv) = self.cv.as_mut() {
            cv.process(frames, sr);
        }
        self.eng.cfg = self.s.cfg();
        if let Ok(g) = self.s.set.try_lock() {
            if g.gen != self.eng.set.gen {
                self.eng.set = *g;
            }
        }
        if let Ok(g) = self.s.lanes.try_lock() {
            if g.0 != self.lane_gen {
                self.lane_gen = g.0;
                self.eng.lanes = g.1;
            }
        }
        self.eng.begin_block(self.clock.snap(), sr);
        self.fi = 0;
        self.s.cur_r.store(self.eng.last_r, Ordering::Relaxed);
        self.s.cur_p.store(self.eng.last_p, Ordering::Relaxed);
        self.s.cur_note.store(self.eng.last_note as usize, Ordering::Relaxed);
        self.s.busy.store(self.eng.busy() || self.eng.set.n > 0, Ordering::Relaxed);
    }

    fn poll(&mut self, out: &mut Vec<Ev>) {
        let internal = self.notes.route() == INTERNAL;
        let tone = TONES[self.s.p.tone.load(Ordering::Relaxed) % TONES.len()];
        let Player { eng, notes, fi, .. } = self;
        eng.frame(*fi, &mut |o| match o {
            Out::On(n, v) => {
                if internal {
                    out.push(Ev::Note(Note::new(tone, n as f32).vel(v as f32 / 127.0).held(n as u32)));
                    notes.mirror_on(n, v);
                } else {
                    notes.note_on(n, v);
                }
            }
            Out::Off(n) => {
                out.push(Ev::Off(n as u32));
                notes.note_off(n);
            }
        });
        *fi += 1;
    }

    fn frame(&mut self, _sr: f32) -> (f32, f32) {
        (0.0, 0.0)
    }
}

/// One finger on the picture.
#[derive(Default)]
struct Touch {
    down: bool,
    last_col: Option<usize>,
    /// What a STEP-tab drag paints.
    paint: Option<(Kind, bool)>,
    key: Option<u8>,
}

pub struct Arp {
    sound: Sound,
    s: Arc<Shared>,
    clock: Arc<Clock>,
    route: NoteRoute,
    notes: Option<NoteOut>,
    cv_plan: Option<NoteCvPlan>,
    dir: Option<PathBuf>,
    bank: Vec<Named>,
    cur: usize,
    lanes: Lanes,
    dirty: bool,
    lane_gen: u32,
    row: usize,
    menu: bool,
    tab: usize,
    page: usize,
    hold: bool,
    latched: Vec<(u8, u8)>,
    down: Vec<(u8, u8)>,
    raw: Vec<(u8, u8)>,
    chord: usize,
    learned: Vec<i32>,
    pads_steps: bool,
    prev_pads: [bool; 16],
    touch: Touch,
    set_gen: u32,
    shown: NoteSet,
    status: String,
    fb: Option<Box<FrameBuffer>>,
}

fn saves_root() -> PathBuf {
    std::env::var_os("PORTAMAX_SAVES_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/saves")))
}

fn slug(name: &str) -> String {
    name.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect()
}

impl Arp {
    pub fn with_cv(mut self, plan: NoteCvPlan) -> Arp {
        self.cv_plan = Some(plan);
        self
    }

    pub fn new(sound: Sound, notes: Option<Arc<NoteBus>>, dir: Option<PathBuf>) -> Arp {
        let owner = crate::util::instance::owner().unwrap_or_else(|| "arp".into());
        let (route, out) = NoteRoute::new(notes, NAME, &owner, true);
        let a = |v: i32| AtomicI32::new(v);
        let d = Cfg::default();
        let p = Params {
            on: AtomicBool::new(true),
            order: a(d.order as i32),
            rate: a(d.rate as i32),
            octaves: a(1),
            oct_shift: a(0),
            gate: a(d.gate as i32),
            swing: a(50),
            human: a(0),
            vel_mode: a(0),
            scale: a(0),
            root: a(0),
            shared: AtomicBool::new(true),
            tempo: AtomicF32::new(120.0),
            restart: AtomicBool::new(true),
            tone: AtomicUsize::new(2),
        };
        let lanes = Lanes::init();
        let s = Arc::new(Shared {
            p,
            set: crate::util::primed_mutex(NoteSet::empty()),
            lanes: crate::util::primed_mutex((1, lanes)),
            cur_r: AtomicUsize::new(0),
            cur_p: AtomicUsize::new(0),
            cur_note: AtomicUsize::new(0),
            busy: AtomicBool::new(false),
        });
        sound.set_reverb(0.18);
        let clock = Arc::clone(sound.clock());
        let mut arp = Arp {
            sound,
            s,
            clock,
            route,
            notes: Some(out),
            cv_plan: None,
            dir,
            bank: Vec::new(),
            cur: 0,
            lanes,
            dirty: false,
            lane_gen: 1,
            row: 0,
            menu: false,
            tab: 0,
            page: 0,
            hold: false,
            latched: Vec::new(),
            down: Vec::new(),
            raw: Vec::new(),
            chord: 0,
            learned: Vec::new(),
            pads_steps: false,
            prev_pads: [false; 16],
            touch: Touch::default(),
            set_gen: 0,
            shown: NoteSet::empty(),
            status: String::new(),
            fb: Some(Box::new(FrameBuffer::new())),
        };
        arp.reload_bank();
        arp.load_learned();
        arp
    }

    // ---- patterns -------------------------------------------------------------------------------------------

    fn reload_bank(&mut self) {
        let keep = self.bank.get(self.cur).map(|n| n.name.clone());
        let mut bank = pattern::factory();
        if let Some(dir) = self.dir.as_ref().map(|d| d.join("patterns")) {
            let mut files: Vec<PathBuf> = std::fs::read_dir(&dir).map(|r| r.flatten().map(|e| e.path()).collect()).unwrap_or_default();
            files.sort();
            for f in files.into_iter().filter(|f| f.extension().is_some_and(|e| e == "json")) {
                if let Some(saved) = std::fs::read_to_string(&f).ok().and_then(|t| serde_json::from_str::<Saved>(&t).ok()) {
                    bank.push(Named { name: saved.name.clone(), lanes: saved.lanes(), user: true });
                }
            }
        }
        self.bank = bank;
        self.cur = keep.and_then(|k| self.bank.iter().position(|n| n.name == k)).unwrap_or(0);
    }

    fn load_pattern(&mut self, i: usize) {
        if let Some(n) = self.bank.get(i) {
            self.cur = i;
            self.lanes = n.lanes;
            self.dirty = false;
            self.page = 0;
            self.push_lanes();
        }
    }

    fn push_lanes(&mut self) {
        self.lanes.sanitize();
        {
            let mut g = self.s.lanes.lock().unwrap();
            g.0 = g.0.wrapping_add(1);
            g.1 = self.lanes;
            self.lane_gen = g.0;
        }
        self.dirty = self.bank.get(self.cur).is_none_or(|n| n.lanes != self.lanes);
        let pages = self.lane_len().div_ceil(16).max(1);
        self.page = self.page.min(pages - 1);
    }

    fn save_pattern(&mut self) {
        let Some(dir) = self.dir.as_ref().map(|d| d.join("patterns")) else {
            self.status = "NOTHING TO SAVE TO".into();
            return;
        };
        let name = match self.bank.get(self.cur) {
            Some(n) if n.user => n.name.clone(),
            _ => (1..).map(|i| format!("User {i}")).find(|n| !self.bank.iter().any(|b| &b.name == n)).unwrap(),
        };
        let json = serde_json::to_string_pretty(&Saved::of(&name, &self.lanes)).unwrap_or_default();
        if std::fs::create_dir_all(&dir).is_ok() && std::fs::write(dir.join(format!("{}.json", slug(&name))), json).is_ok() {
            self.status = format!("SAVED {}", name.to_uppercase());
            self.reload_bank_select(&name);
        } else {
            self.status = "SAVE FAILED".into();
        }
    }

    fn reload_bank_select(&mut self, name: &str) {
        self.reload_bank();
        self.cur = self.bank.iter().position(|n| n.name == name).unwrap_or(0);
        self.dirty = false;
    }

    fn delete_pattern(&mut self) {
        let Some(n) = self.bank.get(self.cur).filter(|n| n.user).cloned() else {
            self.status = "FACTORY PATTERNS STAY".into();
            return;
        };
        if let Some(dir) = self.dir.as_ref().map(|d| d.join("patterns")) {
            let _ = std::fs::remove_file(dir.join(format!("{}.json", slug(&n.name))));
        }
        self.status = format!("DELETED {}", n.name.to_uppercase());
        self.cur = 0;
        self.reload_bank();
        self.load_pattern(0);
    }

    fn load_learned(&mut self) {
        if let Some(v) = self.dir.as_ref().and_then(|d| std::fs::read_to_string(d.join("chord.json")).ok()).and_then(|t| serde_json::from_str::<Vec<i32>>(&t).ok()) {
            self.learned = v.into_iter().filter(|i| (0..=48).contains(i)).take(engine::MAX_NOTES).collect();
        }
    }

    // ---- notes ----------------------------------------------------------------------------------------------

    fn intervals(&self) -> Vec<i32> {
        match self.chord {
            0 => Vec::new(),
            i if i < CHORDS.len() => CHORDS[i].1.to_vec(),
            _ => self.learned.clone(),
        }
    }

    fn learn(&mut self) {
        let mut notes: Vec<i32> = self.raw.iter().map(|(n, _)| *n as i32).collect();
        notes.sort();
        notes.dedup();
        if notes.len() < 2 {
            self.status = "HOLD A CHORD, THEN LEARN".into();
            return;
        }
        let low = notes[0];
        self.learned = notes.iter().map(|n| n - low).filter(|i| *i <= 48).collect();
        self.chord = CHORDS.len();
        if let Some(dir) = &self.dir {
            let _ = std::fs::create_dir_all(dir);
            let _ = std::fs::write(dir.join("chord.json"), serde_json::to_string(&self.learned).unwrap_or_default());
        }
        self.status = format!("LEARNED {} NOTES", self.learned.len());
        self.publish_set();
    }

    /// The chord the keys make: held keys (or the latch), spread by chord memory.
    fn make_set(&mut self) -> NoteSet {
        let raw: Vec<(u8, u8)> = if self.hold { self.latched.clone() } else { self.down.clone() };
        self.raw = raw.clone();
        let iv = self.intervals();
        let mut out: Vec<(u8, u8)> = Vec::new();
        for (n, v) in raw {
            if iv.is_empty() {
                out.push((n, v));
            } else {
                for i in &iv {
                    let m = n as i32 + i;
                    if (0..=127).contains(&m) && !out.iter().any(|(x, _)| *x as i32 == m) {
                        out.push((m as u8, v));
                    }
                }
            }
        }
        NoteSet::from_slice(&out)
    }

    fn publish_set(&mut self) {
        let mut set = self.make_set();
        if set.n == self.shown.n && set.notes == self.shown.notes && set.vel == self.shown.vel {
            return;
        }
        set.gen = self.set_gen.wrapping_add(1);
        self.set_gen = set.gen;
        self.shown = set;
        *self.s.set.lock().unwrap() = set;
    }

    fn pad_note(&self, pad: usize) -> u8 {
        let c = self.s.cfg();
        let d = (3 - pad / 4) * 4 + pad % 4;
        let scale = if c.scale > 0 { c.scale as usize - 1 } else { 0 };
        (48 + c.root as i32 + crate::app::music_scales::degree(scale, d)).clamp(0, 127) as u8
    }

    fn clear_notes(&mut self) {
        self.latched.clear();
        self.down.clear();
        self.touch.key = None;
        self.publish_set();
    }

    // ---- rows -----------------------------------------------------------------------------------------------

    fn rows(&self) -> Vec<Row> {
        let mut v = Vec::new();
        for r in ROWS {
            v.push(r);
            if r == Row::Plays {
                v.extend((0..self.route.settings().len()).map(Row::InstSetting));
            }
        }
        v
    }

    fn label(&self, r: Row) -> String {
        match r {
            Row::InstSetting(i) => format!("  {}", self.route.settings().get(i).map_or(String::new(), |x| x.label.clone())),
            Row::Arp => "Arp".into(),
            Row::Pattern => "Pattern".into(),
            Row::Order => "Order".into(),
            Row::Rate => "Rate".into(),
            Row::Octaves => "Octaves".into(),
            Row::Octave => "Octave".into(),
            Row::Gate => "Gate".into(),
            Row::Swing => "Swing".into(),
            Row::Humanize => "Humanize".into(),
            Row::Velocity => "Velocity".into(),
            Row::Steps => "Steps".into(),
            Row::PitchSteps => "Pitch steps".into(),
            Row::Hold => "Hold".into(),
            Row::Chord => "Chord memory".into(),
            Row::Learn => "Learn chord".into(),
            Row::Scale => "Scale lock".into(),
            Row::Root => "Root".into(),
            Row::Sync => "Sync".into(),
            Row::Tempo => "Tempo".into(),
            Row::Restart => "Restart".into(),
            Row::Pads => "Pads".into(),
            Row::Plays => "Plays".into(),
            Row::Sound => "Sound".into(),
            Row::Save => "Save pattern".into(),
            Row::Delete => "Delete pattern".into(),
            Row::Clear => "Clear notes".into(),
        }
    }

    fn g(&self, a: &AtomicI32) -> i32 {
        a.load(Ordering::Relaxed)
    }

    fn value(&self, r: Row) -> String {
        let p = &self.s.p;
        match r {
            Row::InstSetting(i) => self.route.settings().get(i).map_or(String::new(), |x| x.value.clone()),
            Row::Arp => if p.on.load(Ordering::Relaxed) { "On" } else { "Off" }.into(),
            Row::Pattern => format!("{}{}", self.bank.get(self.cur).map_or("?", |n| n.name.as_str()), if self.dirty { " *" } else { "" }),
            Row::Order => ORDERS[self.g(&p.order) as usize % ORDERS.len()].into(),
            Row::Rate => RATES[self.g(&p.rate) as usize % RATES.len()].0.into(),
            Row::Octaves => format!("{}", self.g(&p.octaves)),
            Row::Octave => format!("{:+}", self.g(&p.oct_shift)),
            Row::Gate => format!("{}%", self.g(&p.gate)),
            Row::Swing => format!("{}%", self.g(&p.swing)),
            Row::Humanize => format!("{}%", self.g(&p.human)),
            Row::Velocity => VEL_MODES[self.g(&p.vel_mode) as usize % 3].into(),
            Row::Steps => format!("{}", self.lanes.rlen),
            Row::PitchSteps => format!("{}", self.lanes.plen),
            Row::Hold => if self.hold { "On" } else { "Off" }.into(),
            Row::Chord => if self.chord < CHORDS.len() { CHORDS[self.chord].0.to_string() } else { format!("Learned ({})", self.learned.len()) },
            Row::Learn => if self.status.starts_with("LEARNED") || self.status.starts_with("HOLD A") { self.status.clone() } else { "press".into() },
            Row::Scale => match self.g(&p.scale) {
                0 => "Off".into(),
                s => SCALE_TYPES[(s as usize - 1) % SCALE_TYPES.len()].0.into(),
            },
            Row::Root => crate::app::music_scales::ROOT_NAMES[self.g(&p.root) as usize % 12].into(),
            Row::Sync => if p.shared.load(Ordering::Relaxed) { "Shared" } else { "Free" }.into(),
            Row::Tempo => {
                if p.shared.load(Ordering::Relaxed) { format!("{:.0} BPM", self.clock.bpm()) } else { format!("{:.0} BPM", p.tempo.get()) }
            }
            Row::Restart => if p.restart.load(Ordering::Relaxed) { "On key" } else { "Off" }.into(),
            Row::Pads => if self.pads_steps { "Steps" } else { "Play" }.into(),
            Row::Plays => self.route.label(),
            Row::Sound => TONES[p.tone.load(Ordering::Relaxed) % TONES.len()].name().into(),
            Row::Save => match self.bank.get(self.cur) {
                Some(n) if n.user => format!("press: overwrite {}", n.name),
                _ => if self.status.starts_with("SAVED") { self.status.clone() } else { "press: new pattern".into() },
            },
            Row::Delete => if self.status.starts_with("DELETED") || self.status.starts_with("FACTORY") { self.status.clone() } else { "press".into() },
            Row::Clear => "press".into(),
        }
    }

    fn shape(&self, r: Row) -> RowShape {
        let p = &self.s.p;
        let g = |a: &AtomicI32| a.load(Ordering::Relaxed);
        match r {
            Row::Arp => RowShape::Toggle(p.on.load(Ordering::Relaxed)),
            Row::Pattern => RowShape::choice(self.cur, self.bank.len()),
            Row::Order => RowShape::choice(g(&p.order) as usize, ORDERS.len()),
            Row::Rate => RowShape::choice(g(&p.rate) as usize, RATES.len()),
            Row::Octaves => RowShape::choice(g(&p.octaves) as usize - 1, 4),
            Row::Octave => RowShape::choice((g(&p.oct_shift) + 2) as usize, 5),
            Row::Gate => RowShape::slider(g(&p.gate) as f32, 5.0, 200.0),
            Row::Swing => RowShape::slider(g(&p.swing) as f32, 50.0, 75.0),
            Row::Humanize => RowShape::slider(g(&p.human) as f32, 0.0, 100.0),
            Row::Velocity => RowShape::choice(g(&p.vel_mode) as usize, 3),
            Row::Steps => RowShape::slider(self.lanes.rlen as f32, 1.0, MAX_STEPS as f32),
            Row::PitchSteps => RowShape::slider(self.lanes.plen as f32, 1.0, MAX_STEPS as f32),
            Row::Hold => RowShape::Toggle(self.hold),
            Row::Chord => RowShape::choice(self.chord, CHORD_CHOICES),
            Row::Scale => RowShape::choice(g(&p.scale) as usize, SCALE_TYPES.len() + 1),
            Row::Root => RowShape::choice(g(&p.root) as usize, 12),
            Row::Sync => RowShape::choice(usize::from(!p.shared.load(Ordering::Relaxed)), 2),
            Row::Tempo => RowShape::slider(if p.shared.load(Ordering::Relaxed) { self.clock.bpm() } else { p.tempo.get() }, 30.0, 300.0),
            Row::Restart => RowShape::Toggle(p.restart.load(Ordering::Relaxed)),
            Row::Pads => RowShape::choice(usize::from(self.pads_steps), 2),
            Row::Sound => RowShape::choice(p.tone.load(Ordering::Relaxed), TONES.len()),
            _ => RowShape::Plain,
        }
    }

    fn norm(&self, r: Row) -> f32 {
        match self.shape(r) {
            RowShape::Slider(f) => f,
            RowShape::Choice(i, n) => i as f32 / (n - 1).max(1) as f32,
            RowShape::Toggle(on) => f32::from(on),
            _ => 0.0,
        }
    }

    fn edit(&mut self, r: Row, delta: i32) {
        if delta == 0 {
            return;
        }
        let d = delta.signum();
        let p = &self.s.p;
        let bump = |a: &AtomicI32, lo: i32, hi: i32, step: i32| a.store((a.load(Ordering::Relaxed) + d * step).clamp(lo, hi), Ordering::Relaxed);
        let cycle = |a: &AtomicI32, n: i32| a.store((a.load(Ordering::Relaxed) + d).rem_euclid(n), Ordering::Relaxed);
        match r {
            Row::InstSetting(i) => self.route.adjust(i, d),
            Row::Arp => p.on.store(!p.on.load(Ordering::Relaxed), Ordering::Relaxed),
            Row::Pattern => {
                let n = self.bank.len() as i32;
                let i = (self.cur as i32 + d).rem_euclid(n.max(1)) as usize;
                self.load_pattern(i);
            }
            Row::Order => cycle(&p.order, ORDERS.len() as i32),
            Row::Rate => cycle(&p.rate, RATES.len() as i32),
            Row::Octaves => bump(&p.octaves, 1, 4, 1),
            Row::Octave => bump(&p.oct_shift, -2, 2, 1),
            Row::Gate => bump(&p.gate, 5, 200, 5),
            Row::Swing => bump(&p.swing, 50, 75, 1),
            Row::Humanize => bump(&p.human, 0, 100, 5),
            Row::Velocity => cycle(&p.vel_mode, 3),
            Row::Steps => {
                self.lanes.rlen = (self.lanes.rlen as i32 + d).clamp(1, MAX_STEPS as i32) as u8;
                self.push_lanes();
            }
            Row::PitchSteps => {
                self.lanes.plen = (self.lanes.plen as i32 + d).clamp(1, MAX_STEPS as i32) as u8;
                self.push_lanes();
            }
            Row::Hold => self.set_hold(!self.hold),
            Row::Chord => {
                self.chord = (self.chord as i32 + d).rem_euclid(CHORD_CHOICES as i32) as usize;
                self.publish_set();
            }
            Row::Learn => self.learn(),
            Row::Scale => cycle(&p.scale, SCALE_TYPES.len() as i32 + 1),
            Row::Root => cycle(&p.root, 12),
            Row::Sync => p.shared.store(!p.shared.load(Ordering::Relaxed), Ordering::Relaxed),
            Row::Tempo => {
                if p.shared.load(Ordering::Relaxed) {
                    self.clock.set_bpm(self.clock.bpm() + d as f32);
                } else {
                    p.tempo.set((p.tempo.get() + d as f32).clamp(30.0, 300.0));
                }
            }
            Row::Restart => p.restart.store(!p.restart.load(Ordering::Relaxed), Ordering::Relaxed),
            Row::Pads => self.pads_steps = !self.pads_steps,
            Row::Plays => self.route.step(d),
            Row::Sound => p.tone.store((p.tone.load(Ordering::Relaxed) as i32 + d).rem_euclid(TONES.len() as i32) as usize, Ordering::Relaxed),
            Row::Save => self.save_pattern(),
            Row::Delete => self.delete_pattern(),
            Row::Clear => self.clear_notes(),
        }
        if !matches!(r, Row::Learn | Row::Save | Row::Delete) {
            self.status.clear();
        }
    }

    fn set_hold(&mut self, on: bool) {
        self.hold = on;
        if on {
            self.latched = self.down.clone();
        } else {
            self.latched.clear();
        }
        self.publish_set();
    }

    fn lane_len(&self) -> usize {
        if self.tab >= 5 { self.lanes.plen as usize } else { self.lanes.rlen as usize }
    }

    fn set_lane_len(&mut self, n: i32) {
        let n = n.clamp(1, MAX_STEPS as i32) as u8;
        if self.tab >= 5 { self.lanes.plen = n } else { self.lanes.rlen = n }
        self.push_lanes();
    }

    // ---- the picture as a touch surface ----------------------------------------------------------------------

    /// A press or drag at a point of the 640x360 picture.
    pub(super) fn touch_at(&mut self, x: i32, y: i32) {
        let first = !self.touch.down;
        self.touch.down = true;
        let hit = ui::hit(x, y);
        match hit {
            ui::Hit::Key(n) => {
                self.touch.key = Some(n);
                return;
            }
            ui::Hit::Col(c) => self.touch_col(c, y, first),
            _ if !first => {}
            ui::Hit::Tab(i) => {
                self.tab = i.min(6);
                self.page = 0;
            }
            ui::Hit::PagePrev => self.page = self.page.saturating_sub(1),
            ui::Hit::PageNext => {
                let pages = self.lane_len().div_ceil(16).max(1);
                self.page = (self.page + 1).min(pages - 1);
            }
            ui::Hit::LenDec => self.set_lane_len(self.lane_len() as i32 - 1),
            ui::Hit::LenInc => self.set_lane_len(self.lane_len() as i32 + 1),
            ui::Hit::LenPreset => {
                let len = self.lane_len() as u8;
                let next = LENGTHS.iter().copied().find(|l| *l > len).unwrap_or(LENGTHS[0]);
                self.set_lane_len(next as i32);
            }
            ui::Hit::Hold => self.set_hold(!self.hold),
            ui::Hit::Clear => self.clear_notes(),
            _ => {}
        }
        if !matches!(hit, ui::Hit::Key(_)) {
            self.touch.key = None;
        }
    }

    fn touch_col(&mut self, c: usize, y: i32, first: bool) {
        let idx = self.page * 16 + c;
        if idx >= self.lane_len() {
            return;
        }
        let frac = ui::frac_at(y);
        // A fast drag skips columns: fill the ones between.
        let from = if first { c } else { self.touch.last_col.unwrap_or(c) };
        let (lo, hi) = (from.min(c), from.max(c));
        for col in lo..=hi {
            let i = self.page * 16 + col;
            if i >= self.lane_len() {
                continue;
            }
            match self.tab {
                0 => {
                    if first && col == c {
                        let s = self.lanes.r[i];
                        let next = match (s.kind, s.tie) {
                            (Kind::On, false) => (Kind::Rest, false),
                            (Kind::Rest, _) => (Kind::On, true),
                            (Kind::On, true) => (Kind::Skip, false),
                            (Kind::Skip, _) => (Kind::On, false),
                        };
                        self.touch.paint = Some(next);
                    }
                    if let Some((k, t)) = self.touch.paint {
                        self.lanes.r[i].kind = k;
                        self.lanes.r[i].tie = t;
                    }
                }
                1 => self.lanes.r[i].vel = (1.0 + frac * 126.0).round() as u8,
                2 => self.lanes.r[i].gate = (5.0 + frac * 95.0).round() as u8,
                3 => self.lanes.r[i].ratchet = (1.0 + frac * 7.0).round() as u8,
                4 => self.lanes.r[i].prob = (frac * 100.0).round() as u8,
                5 => self.lanes.p[i].semi = ((frac * 2.0 - 1.0) * 12.0).round() as i8,
                _ => self.lanes.p[i].pick = (frac * 8.0).round() as u8,
            }
        }
        self.touch.last_col = Some(c);
        self.push_lanes();
    }

    fn release_touch(&mut self) {
        self.touch = Touch::default();
    }

    fn update_keys(&mut self, input: &Input) {
        let mut phys = [0u8; 128];
        for (i, v) in input.midi_keys.0.iter().enumerate() {
            phys[i] = *v;
        }
        if !self.pads_steps {
            for p in 0..16 {
                if input.grid[p] {
                    let n = self.pad_note(p) as usize;
                    phys[n] = phys[n].max((60.0 + 67.0 * input.pad_pressure[p].clamp(0.0, 1.0)) as u8);
                }
            }
        }
        if let Some(k) = self.touch.key {
            phys[k as usize & 127] = phys[k as usize & 127].max(100);
        }
        let before = self.down.len();
        self.down.retain(|(n, _)| phys[*n as usize] > 0);
        let had_any = before > 0;
        for n in 0..128usize {
            if phys[n] > 0 && !self.down.iter().any(|(m, _)| *m as usize == n) {
                if self.hold && self.down.is_empty() && !had_any {
                    // The first key of a new chord replaces the latched one.
                    self.latched.clear();
                }
                self.down.push((n as u8, phys[n]));
                if self.hold && !self.latched.iter().any(|(m, _)| *m as usize == n) && self.latched.len() < engine::MAX_NOTES {
                    self.latched.push((n as u8, phys[n]));
                }
            }
        }
    }
}

impl App for Arp {
    fn play_surface(&self) -> bool {
        // Takes the MIDI keyboard while on screen.
        true
    }
    fn wants_fullscreen(&self) -> bool {
        false
    }
    fn needs_background_audio(&self) -> bool {
        self.s.busy.load(Ordering::Relaxed) || self.shown.n > 0
    }
    fn running(&self) -> Option<bool> {
        self.s.p.shared.load(Ordering::Relaxed).then(|| self.clock.running())
    }
    fn toggle_running(&mut self) {
        self.clock.toggle();
    }
    fn hint(&self) -> String {
        if self.menu {
            crate::app::hints::MENU_OF_PLAY_APP.into()
        } else {
            "\u{25B2}\u{25BC} ROW \u{B7} \u{25C0}\u{25B6} VALUE \u{B7} TOUCH STEPS TO EDIT \u{B7} R1 MENU".into()
        }
    }

    fn instance_params(&self) -> Vec<Param> {
        let mut v = Vec::new();
        for r in ROWS {
            if matches!(r, Row::Learn | Row::Save | Row::Delete | Row::Clear | Row::Plays | Row::Steps | Row::PitchSteps | Row::Hold | Row::Pads) {
                continue;
            }
            let norm = if r == Row::Pattern { None } else { Some(self.norm(r)) };
            v.push(Param { label: self.label(r), value: self.value(r).trim_end_matches(" *").to_string(), norm });
        }
        v
    }

    fn restore_params(&mut self, saved: &[Param]) {
        for s in saved {
            let Some(r) = ROWS.iter().copied().find(|r| self.label(*r) == s.label) else { continue };
            if r == Row::Pattern {
                if let Some(i) = self.bank.iter().position(|n| n.name == s.value) {
                    self.load_pattern(i);
                }
                continue;
            }
            let Some(n) = s.norm.filter(|n| n.is_finite()).map(|n| n.clamp(0.0, 1.0)) else { continue };
            let p = &self.s.p;
            let pick = |count: i32| (n * (count - 1) as f32).round() as i32;
            match r {
                Row::Arp => p.on.store(n > 0.5, Ordering::Relaxed),
                Row::Order => p.order.store(pick(ORDERS.len() as i32), Ordering::Relaxed),
                Row::Rate => p.rate.store(pick(RATES.len() as i32), Ordering::Relaxed),
                Row::Octaves => p.octaves.store(1 + pick(4), Ordering::Relaxed),
                Row::Octave => p.oct_shift.store(pick(5) - 2, Ordering::Relaxed),
                Row::Gate => p.gate.store((5.0 + n * 195.0).round() as i32, Ordering::Relaxed),
                Row::Swing => p.swing.store((50.0 + n * 25.0).round() as i32, Ordering::Relaxed),
                Row::Humanize => p.human.store((n * 100.0).round() as i32, Ordering::Relaxed),
                Row::Velocity => p.vel_mode.store(pick(3), Ordering::Relaxed),
                Row::Chord => self.chord = pick(CHORD_CHOICES as i32) as usize,
                Row::Scale => p.scale.store(pick(SCALE_TYPES.len() as i32 + 1), Ordering::Relaxed),
                Row::Root => p.root.store(pick(12), Ordering::Relaxed),
                Row::Sync => p.shared.store(n < 0.5, Ordering::Relaxed),
                Row::Tempo => p.tempo.set((30.0 + n * 270.0).round()),
                Row::Restart => p.restart.store(n > 0.5, Ordering::Relaxed),
                Row::Sound => p.tone.store(pick(TONES.len() as i32) as usize, Ordering::Relaxed),
                _ => {}
            }
        }
    }

    fn instrument_settings(&self) -> Vec<Setting> {
        LISTED.iter().map(|r| Setting { label: self.label(*r), value: self.value(*r) }).collect()
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        if let Some(r) = LISTED.get(index).copied() {
            self.edit(r, delta);
        }
    }
    fn setting_shapes(&self) -> Vec<RowShape> {
        LISTED.iter().map(|r| self.shape(*r)).collect()
    }

    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        self.rows().iter().map(|r| (self.label(*r), self.value(*r), false)).collect()
    }
    fn slint_selected(&self) -> usize {
        self.row.min(self.rows().len().saturating_sub(1))
    }
    fn slint_row_shapes(&self) -> Vec<RowShape> {
        let rows = self.rows();
        let mut shapes: Vec<RowShape> = rows.iter().map(|r| self.shape(*r)).collect();
        crate::app::place_route_shapes(&mut shapes, &self.slint_rows(), &self.route.labelled_shapes());
        shapes
    }

    fn slint_extra(&mut self) -> SlintExtra {
        if self.menu {
            return SlintExtra::None;
        }
        let focus = self.rows().get(self.row).copied();
        let dials = DIALS
            .iter()
            .map(|r| PlayDial { label: self.label(*r), value: self.value(*r), norm: self.norm(*r).clamp(0.0, 1.0), knob: if focus == Some(*r) { 2 } else { 0 } })
            .collect();
        let mut fb = self.fb.take().unwrap_or_else(|| Box::new(FrameBuffer::new()));
        self.paint(&mut fb);
        let rgba = crate::apps::kids_kit::frame_rgba(&fb);
        self.fb = Some(fb);
        let cfg = self.s.cfg();
        SlintExtra::Rove(RoveExtra {
            kicker: "ARPEGGIATOR".into(),
            title: format!("{} {}", ORDERS[cfg.order as usize % ORDERS.len()], RATES[cfg.rate as usize % RATES.len()].0),
            layer: ui::TABS[self.tab.min(6)].into(),
            tag_left: if cfg.shared { "SHARED CLOCK".into() } else { "OWN TEMPO".into() },
            tag_right: format!("PLAYS {}", self.route.label()).to_uppercase(),
            dials,
            footer: if self.status.is_empty() { format!("{} \u{B7} {}", self.value(Row::Pattern), if self.hold { "HOLD" } else { "LIVE" }) } else { self.status.clone() },
            level: self.sound.peak().clamp(0.0, 1.0),
            level_text: if self.s.busy.load(Ordering::Relaxed) { "PLAYING".into() } else { String::new() },
            screen: Some((rgba, ui::W as u32, ui::H as u32)),
            picture_width: ui::W as u16,
            picture_height: ui::H as u16,
            tall: true,
            surface: true,
            ..Default::default()
        })
    }

    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        if x < 0.0 || y < 0.0 {
            self.release_touch();
            return;
        }
        let ix = (x / 639.0 * ui::W as f32).round() as i32;
        let iy = ((y - 42.0) / 294.0 * ui::H as f32).round() as i32;
        self.touch_at(ix, iy);
    }

    fn grid_led_overlay(&self) -> [PadColor; 16] {
        std::array::from_fn(|p| {
            if self.pads_steps {
                let i = self.page * 16 + p;
                if i >= self.lanes.rlen as usize {
                    return PadColor::Off;
                }
                let s = self.lanes.r[i];
                if self.s.busy.load(Ordering::Relaxed) && self.s.cur_r.load(Ordering::Relaxed) == i {
                    return PadColor::Red;
                }
                match (s.kind, s.tie) {
                    (Kind::On, false) => PadColor::Green,
                    (Kind::On, true) => PadColor::Yellow,
                    (Kind::Skip, _) => PadColor::Blue,
                    _ => PadColor::Off,
                }
            } else if self.pad_note(p) % 12 == self.s.p.root.load(Ordering::Relaxed) as u8 % 12 {
                PadColor::Green
            } else {
                PadColor::Off
            }
        })
    }

    fn on_enter(&mut self) {
        self.menu = false;
        self.prev_pads = [false; 16];
        self.release_touch();
    }
    fn on_exit(&mut self) {
        self.prev_pads = [false; 16];
        self.release_touch();
    }

    fn tick(&mut self, input: &Input) {
        if input.shoulder_press[1] {
            self.menu = !self.menu;
        }
        if input.navigation_steps != 0 {
            self.row = (self.row as i32 + input.navigation_steps).clamp(0, self.rows().len() as i32 - 1) as usize;
        }
        if input.knob2 != 0 {
            let rows = self.rows();
            let r = rows[self.row.min(rows.len() - 1)];
            self.edit(r, input.knob2);
        }
        if input.knob1 != 0 && !self.menu {
            self.tab = (self.tab as i32 + input.knob1.signum()).rem_euclid(7) as usize;
            self.page = 0;
        }
        if self.pads_steps {
            for p in 0..16 {
                if input.grid[p] && !self.prev_pads[p] {
                    let i = self.page * 16 + p;
                    if i < self.lanes.rlen as usize {
                        let s = &mut self.lanes.r[i];
                        s.kind = if s.kind == Kind::On { Kind::Rest } else { Kind::On };
                        self.push_lanes();
                    }
                }
            }
        }
        self.prev_pads = input.grid;
        self.update_keys(input);
        self.publish_set();
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        self.paint(fb);
    }

    fn audio_processor(&mut self) -> Option<Box<dyn crate::audio::AudioProcessor>> {
        let notes = self.notes.take().unwrap_or_else(NoteOut::detached);
        let cv = self.cv_plan.as_ref().and_then(|plan| plan.follow(vec![notes.tap_handle()]));
        let mut eng = Engine::new(0x9E37_79B9 ^ (self.set_gen | 1));
        eng.cfg = self.s.cfg();
        eng.lanes = self.lanes;
        let player = Player { s: Arc::clone(&self.s), notes, cv, eng, clock: Arc::clone(&self.clock), lane_gen: 0, fi: 0 };
        Some(self.sound.processor(None, Some(Box::new(player))))
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    let modbus: Arc<crate::modbus::ModBus> = ctx.get();
    let mixer: Arc<crate::mixer_bus::MixerBus> = ctx.get();
    let bus: Arc<crate::audio_bus::AudioBus> = ctx.get();
    let plan = NoteCvPlan::declare(&modbus, "arp", NAME);
    let dir = (!cfg!(test)).then(|| saves_root().join(crate::util::instance::save_key("arp")));
    Box::new(Arp::new(Sound::new(NAME, &modbus, &mixer, &bus), ctx.try_get(), dir).with_cv(plan))
}
