//! Ledger: a tracker. Inspired by the idea of Polyend's Tracker (a
//! hardware tracker with a performance mode); the format, effects and
//! layout here are ROVE's own. The sound is eight real Plaits voices
//! (plaits_ffi.rs), one per track, each with its own engine -- the drum
//! engines make the kit, the rest the music.
//!
//! A pattern is up to 64 rows (sixteenths) by 8 tracks. Each cell has a
//! note (or OFF), a volume (00-99) and one effect with a value:
//! - T/M/H/D: Timbre, Morph, Harmonics or Decay for this note (00-99)
//! - R: retrigger the note n times within the row
//! - P: play the row with this % chance
//! - N: nudge the note late by n/8 of a row
//! 16 patterns; the next one queues and takes over when the current one
//! ends.
//!
//! Two faces:
//! - Play view (PERFORM pads): pads 1-8 mute tracks; pads 9-16 are held
//!   performance moves -- loop the last beat, half beat or row, reverse,
//!   octave up/down, half speed, dark. Knobs edit the focused track's
//!   sound, tempo and swing.
//! - The editor (R1): knob 1 moves down the rows, knob 1 press steps
//!   across the fields and tracks, knob 2 changes the field, knob 2 press
//!   clears it (a note field cycles empty -> OFF). Pads enter notes on
//!   the focused track at the cursor (chromatic from the edit octave),
//!   then the cursor moves down by Step Add.
//!
//! Patterns and track sounds are saved to `saves/ledger/project.json`.

use crate::{
    app::play_kit::{self as kit, KitConfig, Knob, Layer, PlayHost, PlayKit, Routes},
    app::{App, Input},
    audio::AudioProcessor,
    audio_bus::AudioBus,
    clock::TransportMode,
    display::FrameBuffer,
    led_output::PadColor,
    mixer_bus::MixerBus,
    modbus::ModBus,
    plaits_ffi::{PlaitsParams, PlaitsVoice},
    spleen_fonts::{SPLEEN_6X12, SPLEEN_8X16},
    util::AtomicF32,
};
use embedded_graphics::{
    mono_font::MonoTextStyle,
    pixelcolor::Rgb565,
    prelude::*,
    primitives::{PrimitiveStyle, Rectangle},
    text::Text,
};
use std::sync::{
    atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering},
    Arc, Mutex,
};

const APP_NAME: &str = "Ledger";
pub const TRACKS: usize = 8;
/// Tracks the grid panel shows side by side.
const VISIBLE_TRACKS: usize = 3;
pub const ROWS: usize = 64;
pub const PATTERNS: usize = 16;

// Own palette: green-screen ledger paper.
const BG: Rgb565 = Rgb565::new(1, 5, 2);
const INK: Rgb565 = Rgb565::new(14, 56, 16);
const ACCENT: Rgb565 = Rgb565::new(31, 50, 10);
const DIM: Rgb565 = Rgb565::new(5, 26, 8);
const FAINT: Rgb565 = Rgb565::new(2, 10, 3);
const CURSOR: Rgb565 = Rgb565::new(8, 30, 10);

pub const FX: [(&str, &str); 8] = [("-", "none"), ("T", "Timbre"), ("M", "Morph"), ("H", "Harmonics"), ("D", "Decay"), ("R", "Retrigger"), ("P", "Chance"), ("N", "Nudge")];
/// T, M, H, D are 1..=4 in that order; a lock goes to `locks[fx - FX_T]`.
const FX_T: u8 = 1;
const FX_D: u8 = 4;
const FX_R: u8 = 5;
const FX_P: u8 = 6;
const FX_N: u8 = 7;

/// A note field: 0 = empty, 1..=128 = MIDI note + 1, 255 = note off.
const NOTE_EMPTY: u8 = 0;
const NOTE_OFF: u8 = 255;

/// One cell, packed: note | vol+1 (0 = empty) | fx | fx value.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cell {
    pub note: u8,
    /// 0 = empty, 1..=100 = volume 0..99.
    pub vol: u8,
    pub fx: u8,
    pub val: u8,
}

impl Cell {
    fn pack(self) -> u32 {
        (self.note as u32) | (self.vol as u32) << 8 | (self.fx as u32) << 16 | (self.val as u32) << 24
    }
    fn unpack(x: u32) -> Self {
        Self { note: x as u8, vol: (x >> 8) as u8, fx: (x >> 16) as u8, val: (x >> 24) as u8 }
    }
    fn is_empty(self) -> bool {
        self == Cell::default()
    }
    fn note_text(self) -> String {
        match self.note {
            NOTE_EMPTY => "---".into(),
            NOTE_OFF => "OFF".into(),
            n => {
                let m = n - 1;
                let names = ["C-", "C#", "D-", "D#", "E-", "F-", "F#", "G-", "G#", "A-", "A#", "B-"];
                format!("{}{}", names[m as usize % 12], (m as i32 / 12 - 1).clamp(0, 9))
            }
        }
    }
    fn text(self) -> String {
        let vol = if self.vol == 0 { "--".to_string() } else { format!("{:02}", self.vol - 1) };
        let fx = if self.fx == 0 { "---".to_string() } else { format!("{}{:02}", FX[self.fx as usize % FX.len()].0, self.val) };
        format!("{} {} {}", self.note_text(), vol, fx)
    }
}

struct TrackShared {
    engine: AtomicU32,
    harmonics: AtomicF32,
    timbre: AtomicF32,
    morph: AtomicF32,
    decay: AtomicF32,
    level: AtomicF32,
    muted: AtomicBool,
    /// Telemetry: struck this row.
    lit: AtomicBool,
}

impl TrackShared {
    fn new(engine: u32, decay: f32) -> Self {
        Self {
            engine: AtomicU32::new(engine),
            harmonics: AtomicF32::new(0.5),
            timbre: AtomicF32::new(0.5),
            morph: AtomicF32::new(0.5),
            decay: AtomicF32::new(decay),
            level: AtomicF32::new(0.7),
            muted: AtomicBool::new(false),
            lit: AtomicBool::new(false),
        }
    }
}

/// Performance moves (pads 9-16 on PERFORM), held.
pub const MOVES: [&str; 8] = ["LOOP 4", "LOOP 2", "LOOP 1", "REVERSE", "OCT+", "OCT-", "HALF", "DARK"];

struct Shared {
    cells: Vec<AtomicU32>,
    tracks: [TrackShared; TRACKS],
    bpm: AtomicF32,
    swing: AtomicF32,
    length: [AtomicUsize; PATTERNS],
    pattern: AtomicUsize,
    queued: AtomicUsize,
    running: AtomicBool,
    moves: [AtomicBool; 8],
    // telemetry
    row: AtomicUsize,
    playing_pattern: AtomicUsize,
    mix_level: Arc<AtomicF32>,
    ext_mix_level: Arc<AtomicF32>,
    output: Arc<Mutex<Vec<f32>>>,
    dirty: AtomicU32,
    /// Audition requests from the editor: track << 8 | note, or u32::MAX.
    audition: AtomicU32,
    /// The device transport, and whether Ledger follows it (on the
    /// device it does: Session, Skins, the Looper and Ledger share one
    /// tempo and one play button -- see clock.rs).
    clock: Arc<crate::clock::Clock>,
    follow: AtomicBool,
}

impl Shared {
    fn idx(p: usize, row: usize, t: usize) -> usize {
        (p % PATTERNS) * ROWS * TRACKS + (row % ROWS) * TRACKS + t % TRACKS
    }
    fn cell(&self, p: usize, row: usize, t: usize) -> Cell {
        Cell::unpack(self.cells[Self::idx(p, row, t)].load(Ordering::Relaxed))
    }
    fn set_cell(&self, p: usize, row: usize, t: usize, c: Cell) {
        self.cells[Self::idx(p, row, t)].store(c.pack(), Ordering::Relaxed);
        self.dirty.fetch_add(1, Ordering::Relaxed);
    }
    fn len(&self, p: usize) -> usize {
        self.length[p % PATTERNS].load(Ordering::Relaxed).clamp(1, ROWS)
    }
    fn following(&self) -> bool {
        self.follow.load(Ordering::Relaxed)
    }
    fn mode(&self) -> TransportMode {
        if self.following() { TransportMode::Follow } else { TransportMode::Own }
    }
    fn is_running(&self) -> bool {
        if self.following() {
            self.clock.running()
        } else {
            self.running.load(Ordering::Relaxed)
        }
    }
    fn set_running(&self, on: bool) {
        if self.following() {
            match (on, self.clock.running()) {
                (true, false) => self.clock.start(),
                (false, true) => self.clock.stop(),
                _ => {}
            }
        } else {
            self.running.store(on, Ordering::Relaxed);
        }
    }
}

// ------------------------------------------------------------ controls

const CONTROLS: [&str; 18] = ["Plays", "Timbre", "Morph", "Track", "Engine", "Tempo", "Swing", "Harmonics", "Decay", "Level", "Pattern", "Length", "Edit Octave", "Step Add", "Run", "Next Pattern", "Clear Pattern", "Transport"];
const C_PLAYS: usize = 0;
const C_TIMBRE: usize = 1;
const C_MORPH: usize = 2;
const C_TRACK: usize = 3;
const C_ENGINE: usize = 4;
const C_TEMPO: usize = 5;
const C_SWING: usize = 6;
const C_HARM: usize = 7;
const C_DECAY: usize = 8;
const C_LEVEL: usize = 9;
const C_PATTERN: usize = 10;
const C_LENGTH: usize = 11;
const C_OCTAVE: usize = 12;
const C_STEP: usize = 13;
const C_RUN: usize = 14;
const C_NEXT: usize = 15;
const C_CLEAR: usize = 16;
const C_TRANSPORT: usize = 17;

fn kit_config() -> KitConfig {
    KitConfig {
        app_id: "ledger",
        layers: vec![Layer::Native(0, "PERFORM"), Layer::Controls, Layer::Moments],
        hero: vec![[C_TIMBRE, C_MORPH], [C_TRACK, C_ENGINE], [C_TEMPO, C_SWING], [C_HARM, C_DECAY]],
        browse: Some(C_TRACK),
        routes: Routes { stick_x: Some(C_TIMBRE), stick_y: Some(C_MORPH), hand_l: Some(C_HARM), hand_r: Some(C_DECAY) },
        throws: Vec::new(),
        midi_to_pads: false,
        own_expression: false,
    }
}

/// Editor fields per track: note, volume, effect type, effect value.
const FIELDS: usize = 4;

pub struct LedgerApp {
    p: Arc<Shared>,
    sensitivity: Arc<AtomicF32>,
    kit: PlayKit,
    // editor
    cur_row: usize,
    cur_track: usize,
    cur_field: usize,
    edit_octave: usize,
    step_add: usize,
    prev_grid: [bool; 16],
    save_path: Option<std::path::PathBuf>,
    saved: u32,
    seen: u32,
    quiet: u32,
    /// Per track: where its notes go (its own Plaits voice by default, or
    /// another app -- set from Portal's Notes page); the sending ends go to
    /// the audio thread with the processor.
    track_routes: Vec<crate::note_bus::NoteRoute>,
    track_outs: Vec<crate::note_bus::NoteOut>,
    /// `V/Oct Out`, `Gate Out`, `Trig Out` over all eight tracks (declared by `create`).
    cv_plan: Option<crate::note_bus::NoteCvPlan>,
    /// The tempo last seen, to tell which side changed it.
    last_bpm: f32,
}

impl LedgerApp {
    pub fn new(sensitivity: Arc<AtomicF32>, _nav: Arc<AtomicF32>, mods: Arc<ModBus>, bus: Arc<AudioBus>, mixer: Arc<MixerBus>) -> Self {
        let output = bus.register(APP_NAME);
        let (mix_level, ext_mix_level) = mixer.register(APP_NAME, &mods);
        // Bass drum, snare, hi-hat, a VA bass, string chords, FM lead,
        // wavetable, modal (indices into plaits::ENGINE_NAMES).
        let engines = [21, 22, 23, 8, 6, 10, 13, 20];
        let decays = [0.5, 0.45, 0.25, 0.4, 0.75, 0.5, 0.6, 0.7];
        let p = Arc::new(Shared {
            cells: (0..PATTERNS * ROWS * TRACKS).map(|_| AtomicU32::new(0)).collect(),
            tracks: std::array::from_fn(|i| TrackShared::new(engines[i], decays[i])),
            bpm: AtomicF32::new(118.0),
            swing: AtomicF32::new(0.0),
            length: std::array::from_fn(|_| AtomicUsize::new(16)),
            pattern: AtomicUsize::new(0),
            queued: AtomicUsize::new(0),
            running: AtomicBool::new(false),
            moves: std::array::from_fn(|_| AtomicBool::new(false)),
            row: AtomicUsize::new(0),
            playing_pattern: AtomicUsize::new(0),
            mix_level,
            ext_mix_level,
            output,
            dirty: AtomicU32::new(0),
            audition: AtomicU32::new(u32::MAX),
            clock: crate::clock::Clock::shared(),
            follow: AtomicBool::new(false),
        });
        let mut app = Self {
            p,
            sensitivity,
            kit: PlayKit::new(kit_config(), !cfg!(test)),
            cur_row: 0,
            cur_track: 0,
            cur_field: 0,
            edit_octave: 4,
            step_add: 1,
            prev_grid: [false; 16],
            save_path: (!cfg!(test)).then(|| std::path::PathBuf::from(format!("{}/saves/{}/project.json", env!("CARGO_MANIFEST_DIR"), crate::util::instance::save_key("ledger")))),
            saved: 0,
            seen: 0,
            quiet: 0,
            track_routes: Vec::new(),
            track_outs: Vec::new(),
            cv_plan: None,
            last_bpm: 118.0,
        };
        if !app.load() {
            app.demo();
        }
        app.saved = app.p.dirty.load(Ordering::Relaxed);
        app
    }

    /// Lets each track play another app (see note_bus.rs).
    pub fn with_notes(mut self, bus: Option<Arc<crate::note_bus::NoteBus>>) -> Self {
        let (routes, outs): (Vec<_>, Vec<_>) = (0..TRACKS).map(|t| crate::note_bus::NoteRoute::new(bus.clone(), &format!("Ledger T{}", t + 1), "ledger", true)).unzip();
        self.track_routes = routes;
        self.track_outs = outs;
        self
    }

    /// A first pattern, so it plays something the first time (original).
    fn demo(&self) {
        let p = &self.p;
        let n = |m: u8| Cell { note: m + 1, vol: 0, fx: 0, val: 0 };
        for r in [0, 4, 8, 10, 12] {
            p.set_cell(0, r, 0, n(36));
        }
        for r in [4, 12] {
            p.set_cell(0, r, 1, n(50));
        }
        p.set_cell(0, 15, 1, Cell { note: 51, vol: 41, fx: FX_P, val: 50 });
        for r in (0..16).step_by(2) {
            p.set_cell(0, r, 2, Cell { note: 85, vol: if r % 4 == 0 { 80 } else { 45 }, fx: 0, val: 0 });
        }
        p.set_cell(0, 14, 2, Cell { note: 85, vol: 60, fx: FX_R, val: 3 });
        let bass = [(0, 33), (3, 33), (6, 45), (8, 31), (11, 31), (14, 43)];
        for (r, m) in bass {
            p.set_cell(0, r, 3, n(m));
        }
        p.set_cell(0, 0, 4, Cell { note: 58, vol: 50, fx: FX_T, val: 30 });
        p.set_cell(0, 8, 4, Cell { note: 56, vol: 50, fx: FX_T, val: 60 });
    }

    fn pattern(&self) -> usize {
        self.p.pattern.load(Ordering::Relaxed) % PATTERNS
    }

    fn track(&self) -> &TrackShared {
        &self.p.tracks[self.cur_track % TRACKS]
    }

    fn engine_name(i: u32) -> &'static str {
        crate::apps::plaits::ENGINE_NAMES[i as usize % crate::apps::plaits::ENGINE_NAMES.len()]
    }

    fn value(&self, c: usize) -> String {
        let t = self.track();
        let pct = |a: &AtomicF32| format!("{:.0}%", a.get() * 100.0);
        match c {
            C_PLAYS => self.track_routes.get(self.cur_track).map_or_else(|| "Own sound".to_string(), |r| r.label()),
            C_TIMBRE => pct(&t.timbre),
            C_MORPH => pct(&t.morph),
            C_HARM => pct(&t.harmonics),
            C_DECAY => pct(&t.decay),
            C_LEVEL => pct(&t.level),
            C_TRACK => format!("{} · {}", self.cur_track + 1, self.track_sound(self.cur_track)),
            C_ENGINE => self.track_sound(self.cur_track),
            C_TEMPO => format!("{:.0} BPM", self.p.bpm.get()),
            C_SWING => format!("{:.0}%", self.p.swing.get() * 100.0),
            C_PATTERN => format!("{:02}", self.pattern() + 1),
            C_LENGTH => format!("{} rows", self.p.len(self.pattern())),
            C_OCTAVE => format!("{}", self.edit_octave),
            C_STEP => format!("{}", self.step_add),
            C_RUN => (if self.p.is_running() { "playing" } else { "stopped" }).into(),
            C_NEXT => format!("{:02}", self.p.queued.load(Ordering::Relaxed) % PATTERNS + 1),
            C_TRANSPORT => self.p.mode().label().into(),
            _ => "press to clear".into(),
        }
    }

    /// What a track plays: its Plaits engine, or "→ App" when routed.
    fn track_sound(&self, track: usize) -> String {
        match self.track_routes.get(track) {
            Some(r) if r.route() != crate::note_bus::INTERNAL => format!("→ {}", r.label()),
            _ => Self::engine_name(self.p.tracks[track % TRACKS].engine.load(Ordering::Relaxed)).into(),
        }
    }

    fn label(&self, c: usize) -> String {
        let names = crate::apps::plaits::engine_param_names(self.track().engine.load(Ordering::Relaxed) as usize);
        match c {
            C_HARM => names[0].into(),
            C_TIMBRE => names[1].into(),
            C_MORPH => names[2].into(),
            _ => CONTROLS[c].into(),
        }
    }

    fn edit(&mut self, c: usize, d: i32) {
        if d == 0 {
            return;
        }
        let sens = self.sensitivity.get().max(0.01) * 10.0;
        let p = Arc::clone(&self.p);
        let t = &p.tracks[self.cur_track % TRACKS];
        let nudge = |a: &AtomicF32| a.set((a.get() + d as f32 * 0.01 * sens).clamp(0.0, 1.0));
        match c {
            C_PLAYS => {
                if let Some(r) = self.track_routes.get(self.cur_track) {
                    r.step(d.signum());
                }
            }
            C_TIMBRE => nudge(&t.timbre),
            C_MORPH => nudge(&t.morph),
            C_HARM => nudge(&t.harmonics),
            C_DECAY => nudge(&t.decay),
            C_LEVEL => nudge(&t.level),
            C_TRACK => self.cur_track = (self.cur_track as i32 + d.signum()).rem_euclid(TRACKS as i32) as usize,
            C_ENGINE => t.engine.store((t.engine.load(Ordering::Relaxed) as i32 + d.signum()).rem_euclid(crate::apps::plaits::ENGINE_NAMES.len() as i32) as u32, Ordering::Relaxed),
            C_TEMPO => p.bpm.set((p.bpm.get() + d as f32).clamp(40.0, 240.0)),
            C_SWING => p.swing.set((p.swing.get() + d as f32 * 0.01 * sens).clamp(0.0, 0.75)),
            C_PATTERN => {
                let n = (self.pattern() as i32 + d.signum()).rem_euclid(PATTERNS as i32) as usize;
                p.pattern.store(n, Ordering::Relaxed);
                p.queued.store(n, Ordering::Relaxed);
                self.cur_row = self.cur_row.min(p.len(n) - 1);
            }
            C_LENGTH => {
                let pat = self.pattern();
                let l = (p.len(pat) as i32 + d.signum() * if p.len(pat) >= 16 { 4 } else { 1 }).clamp(1, ROWS as i32) as usize;
                p.length[pat].store(l, Ordering::Relaxed);
                p.dirty.fetch_add(1, Ordering::Relaxed);
                self.cur_row = self.cur_row.min(l - 1);
            }
            C_OCTAVE => self.edit_octave = (self.edit_octave as i32 + d.signum()).clamp(0, 8) as usize,
            C_STEP => self.step_add = (self.step_add as i32 + d.signum()).clamp(0, 16) as usize,
            C_RUN => self.set_running(d > 0),
            C_TRANSPORT => self.set_mode(self.p.mode().stepped(d)),
            C_NEXT => p.queued.store((p.queued.load(Ordering::Relaxed) as i32 + d.signum()).rem_euclid(PATTERNS as i32) as usize, Ordering::Relaxed),
            _ => {}
        }
    }

    fn set_running(&self, on: bool) {
        self.p.set_running(on);
    }

    /// Own: this pattern plays only when it is started here, on its own tempo. Follow: it joins the device
    /// transport (and takes its tempo). Either way the device clock is left as it is by the switch itself.
    fn set_mode(&mut self, mode: TransportMode) {
        if mode == self.p.mode() {
            return;
        }
        match mode {
            TransportMode::Follow => {
                self.p.running.store(false, Ordering::Relaxed);
                self.p.follow.store(true, Ordering::Relaxed);
                self.p.bpm.set(self.p.clock.bpm().clamp(40.0, 240.0));
                self.last_bpm = self.p.bpm.get();
            }
            TransportMode::Own => {
                // the tempo it had on the device stays; the pattern stops
                self.p.follow.store(false, Ordering::Relaxed);
                self.p.running.store(false, Ordering::Relaxed);
            }
        }
    }

    /// Sits on `clock` as its device transport but stays Own (the default): for tests with several apps
    /// on one transport.
    #[cfg(test)]
    pub fn on_device(self, clock: Arc<crate::clock::Clock>) -> Self {
        let mut s = self;
        let p = Arc::get_mut(&mut s.p).map(|p| p.clock = clock);
        assert!(p.is_some(), "set the clock before anything else holds Ledger's state");
        s
    }

    /// Follows the device clock (see `Shared::follow`), on `clock`.
    pub fn following(self, clock: Arc<crate::clock::Clock>) -> Self {
        // the device has one tempo: take it, don't impose ours
        self.p.bpm.set(clock.bpm().clamp(40.0, 240.0));
        let mut s = self;
        let p = Arc::get_mut(&mut s.p).map(|p| {
            p.clock = Arc::clone(&clock);
            p.follow.store(true, Ordering::Relaxed);
        });
        assert!(p.is_some(), "set the clock before anything else holds Ledger's state");
        s.last_bpm = s.p.bpm.get();
        s
    }

    fn clear_pattern(&self) {
        let pat = self.pattern();
        for r in 0..ROWS {
            for t in 0..TRACKS {
                self.p.set_cell(pat, r, t, Cell::default());
            }
        }
    }

    fn knob(&self, c: usize) -> Knob<'_> {
        let t = self.track();
        match c {
            C_TIMBRE => Knob::F(&t.timbre, 0.0, 1.0),
            C_MORPH => Knob::F(&t.morph, 0.0, 1.0),
            C_HARM => Knob::F(&t.harmonics, 0.0, 1.0),
            C_DECAY => Knob::F(&t.decay, 0.0, 1.0),
            C_LEVEL => Knob::F(&t.level, 0.0, 1.0),
            C_ENGINE => Knob::U(&t.engine, crate::apps::plaits::ENGINE_NAMES.len() as u32),
            C_TEMPO => Knob::F(&self.p.bpm, 40.0, 240.0),
            C_SWING => Knob::F(&self.p.swing, 0.0, 0.75),
            C_RUN => Knob::B(&self.p.running),
            _ => Knob::None,
        }
    }

    // ------------------------------------------------------- editor

    fn cell_at_cursor(&self) -> Cell {
        self.p.cell(self.pattern(), self.cur_row, self.cur_track)
    }

    fn edit_field(&mut self, d: i32) {
        if d == 0 {
            return;
        }
        let mut c = self.cell_at_cursor();
        match self.cur_field {
            0 => {
                c.note = match c.note {
                    NOTE_EMPTY | NOTE_OFF => (self.edit_octave as i32 * 12 + 12 + 1).clamp(1, 128) as u8,
                    n => (n as i32 + d).clamp(1, 128) as u8,
                };
                self.audition(c.note);
            }
            1 => c.vol = if c.vol == 0 { 80 } else { (c.vol as i32 + d).clamp(1, 100) as u8 },
            2 => {
                c.fx = (c.fx as i32 + d.signum()).rem_euclid(FX.len() as i32) as u8;
                if c.fx == FX_R && c.val == 0 {
                    c.val = 2;
                }
            }
            _ => {
                if c.fx == 0 {
                    c.fx = FX_T;
                }
                c.val = (c.val as i32 + d).clamp(0, 99) as u8;
            }
        }
        self.p.set_cell(self.pattern(), self.cur_row, self.cur_track, c);
    }

    fn clear_field(&mut self) {
        let mut c = self.cell_at_cursor();
        match self.cur_field {
            0 => c.note = if c.note == NOTE_EMPTY { NOTE_OFF } else { NOTE_EMPTY },
            1 => c.vol = 0,
            _ => {
                c.fx = 0;
                c.val = 0;
            }
        }
        self.p.set_cell(self.pattern(), self.cur_row, self.cur_track, c);
    }

    fn audition(&self, note: u8) {
        if (1..=128).contains(&note) {
            self.p.audition.store(((self.cur_track as u32) << 8) | (note as u32 - 1), Ordering::Relaxed);
        }
    }

    /// A pad pressed in the editor: write that note here, step down.
    fn enter_note(&mut self, pad: usize) {
        // chromatic, bottom-left = C of the edit octave
        let pos = (3 - pad / 4) * 4 + pad % 4;
        let note = (self.edit_octave * 12 + 12 + pos).min(127) as u8;
        let mut c = self.cell_at_cursor();
        c.note = note + 1;
        self.p.set_cell(self.pattern(), self.cur_row, self.cur_track, c);
        self.audition(note + 1);
        let len = self.p.len(self.pattern());
        self.cur_row = (self.cur_row + self.step_add) % len;
    }

    fn editor_tick(&mut self, input: &Input) {
        let len = self.p.len(self.pattern());
        let rows = input.knob1 + input.navigation_steps + if input.nav_down { 1 } else { 0 } - if input.nav_up { 1 } else { 0 };
        if rows != 0 {
            self.cur_row = (self.cur_row as i32 + rows).rem_euclid(len as i32) as usize;
        }
        if input.knob1_press {
            self.cur_field += 1;
            if self.cur_field >= FIELDS {
                self.cur_field = 0;
                self.cur_track = (self.cur_track + 1) % TRACKS;
            }
        }
        self.edit_field(input.knob2);
        if input.knob2_press {
            self.clear_field();
        }
        for i in 0..16 {
            if input.grid[i] && !self.prev_grid[i] {
                self.enter_note(i);
            }
        }
        self.prev_grid = input.grid;
    }

    fn perform_pads(&mut self, grid: &[bool; 16]) {
        for i in 0..16 {
            let (now, was) = (grid[i], self.prev_grid[i]);
            if i < TRACKS {
                if now && !was {
                    self.p.tracks[i].muted.fetch_xor(true, Ordering::Relaxed);
                }
            } else {
                self.p.moves[i - TRACKS].store(now, Ordering::Relaxed);
            }
        }
        self.prev_grid = *grid;
    }

    /// The visible window of pattern rows, as text: (row number, cells).
    pub fn pattern_lines(&self, first_track: usize, tracks: usize, rows: usize) -> Vec<(usize, String)> {
        let pat = self.pattern();
        let len = self.p.len(pat);
        let top = self.cur_row.saturating_sub(rows / 2).min(len.saturating_sub(rows));
        (top..(top + rows).min(len))
            .map(|r| {
                let cells: Vec<String> = (first_track..(first_track + tracks).min(TRACKS)).map(|t| self.p.cell(pat, r, t).text()).collect();
                (r, cells.join(" | "))
            })
            .collect()
    }

    /// The panel shows three tracks at the device's 12px type size.
    fn first_visible_track(&self) -> usize {
        ((self.cur_track / VISIBLE_TRACKS) * VISIBLE_TRACKS).min(TRACKS - VISIBLE_TRACKS)
    }

    // --------------------------------------------------------- save

    fn autosave(&mut self) {
        let Some(path) = self.save_path.clone() else { return };
        let dirty = self.p.dirty.load(Ordering::Relaxed);
        if dirty == self.saved {
            return;
        }
        if dirty != self.seen {
            self.seen = dirty;
            self.quiet = 0;
            return;
        }
        self.quiet += 1;
        if self.quiet < 30 {
            return;
        }
        self.saved = dirty;
        let mut patterns = Vec::new();
        for pat in 0..PATTERNS {
            let mut cells = Vec::new();
            for r in 0..ROWS {
                for t in 0..TRACKS {
                    let c = self.p.cell(pat, r, t);
                    if !c.is_empty() {
                        cells.push(serde_json::json!([r, t, c.note, c.vol, c.fx, c.val]));
                    }
                }
            }
            patterns.push(serde_json::json!({ "length": self.p.len(pat), "cells": cells }));
        }
        let tracks: Vec<serde_json::Value> = self
            .p
            .tracks
            .iter()
            .map(|t| {
                serde_json::json!({
                    "engine": Self::engine_name(t.engine.load(Ordering::Relaxed)),
                    "harmonics": t.harmonics.get(), "timbre": t.timbre.get(), "morph": t.morph.get(),
                    "decay": t.decay.get(), "level": t.level.get(),
                })
            })
            .collect();
        let doc = serde_json::json!({ "tempo": self.p.bpm.get(), "swing": self.p.swing.get(), "tracks": tracks, "patterns": patterns });
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = std::fs::write(&path, serde_json::to_string(&doc).unwrap_or_default()) {
            eprintln!("Ledger: couldn't save: {e}");
        }
    }

    /// Loads the saved project; false if there isn't one.
    fn load(&mut self) -> bool {
        let Some(path) = &self.save_path else { return false };
        let Ok(text) = std::fs::read_to_string(path) else { return false };
        let Ok(doc) = serde_json::from_str::<serde_json::Value>(&text) else { return false };
        let p = &self.p;
        if let Some(b) = doc["tempo"].as_f64() {
            p.bpm.set((b as f32).clamp(40.0, 240.0));
        }
        if let Some(s) = doc["swing"].as_f64() {
            p.swing.set((s as f32).clamp(0.0, 0.75));
        }
        for (t, v) in p.tracks.iter().zip(doc["tracks"].as_array().into_iter().flatten()) {
            if let Some(i) = crate::apps::plaits::ENGINE_NAMES.iter().position(|e| Some(*e) == v["engine"].as_str()) {
                t.engine.store(i as u32, Ordering::Relaxed);
            }
            for (a, k) in [(&t.harmonics, "harmonics"), (&t.timbre, "timbre"), (&t.morph, "morph"), (&t.decay, "decay"), (&t.level, "level")] {
                if let Some(x) = v[k].as_f64() {
                    a.set((x as f32).clamp(0.0, 1.0));
                }
            }
        }
        for (pi, pv) in doc["patterns"].as_array().into_iter().flatten().enumerate().take(PATTERNS) {
            if let Some(l) = pv["length"].as_u64() {
                p.length[pi].store((l as usize).clamp(1, ROWS), Ordering::Relaxed);
            }
            for c in pv["cells"].as_array().into_iter().flatten() {
                let f = |i: usize| c[i].as_u64().unwrap_or(0) as usize;
                let cell = Cell { note: f(2) as u8, vol: (f(3) as u8).min(100), fx: (f(4) as u8) % FX.len() as u8, val: (f(5) as u8).min(99) };
                p.set_cell(pi, f(0), f(1), cell);
            }
        }
        true
    }
}

impl PlayHost for LedgerApp {
    fn kit_control_count(&self) -> usize {
        CONTROLS.len()
    }
    fn kit_label(&self, i: usize) -> String {
        self.label(i % CONTROLS.len())
    }
    fn kit_value(&self, i: usize) -> String {
        self.value(i % CONTROLS.len())
    }
    fn kit_norm(&self, i: usize) -> Option<f32> {
        let u = |v: usize, n: usize| v.min(n - 1) as f32 / (n - 1).max(1) as f32;
        Some(match i {
            C_TRACK => u(self.cur_track, TRACKS),
            C_PATTERN => u(self.pattern(), PATTERNS),
            C_LENGTH => u(self.p.len(self.pattern()) - 1, ROWS),
            C_OCTAVE => u(self.edit_octave, 9),
            C_STEP => u(self.step_add, 17),
            C_NEXT => u(self.p.queued.load(Ordering::Relaxed), PATTERNS),
            C_CLEAR => 0.0,
            C_TRANSPORT => self.p.mode().norm(),
            _ => return self.knob(i).norm(),
        })
    }
    fn kit_stepped(&self, i: usize) -> bool {
        matches!(i, C_PLAYS | C_TRACK | C_ENGINE | C_PATTERN | C_LENGTH | C_OCTAVE | C_STEP | C_RUN | C_NEXT | C_CLEAR | C_TRANSPORT)
    }
    fn kit_steps(&self, i: usize) -> usize {
        if i == C_TRANSPORT { 2 } else { 0 }
    }
    fn kit_edit(&mut self, i: usize, delta: i32) {
        self.edit(i, delta);
    }
    /// Knob 2 press resets; on Clear Pattern it clears.
    fn kit_reset(&mut self, i: usize) {
        let t = self.track();
        match i {
            C_PLAYS => {
                if let Some(r) = self.track_routes.get(self.cur_track) {
                    r.reset();
                }
            }
            C_TIMBRE | C_MORPH | C_HARM => self.knob(i).set(0.5),
            C_DECAY => t.decay.set(0.5),
            C_LEVEL => t.level.set(0.7),
            C_TEMPO => self.p.bpm.set(118.0),
            C_SWING => self.p.swing.set(0.0),
            C_TRANSPORT => self.set_mode(TransportMode::Own),
            C_CLEAR => self.clear_pattern(),
            _ => {}
        }
    }
    fn kit_set_norm(&mut self, i: usize, v: f32) {
        let pick = |n: usize| (v.clamp(0.0, 1.0) * (n - 1) as f32).round() as usize;
        match i {
            C_TRACK => self.cur_track = pick(TRACKS),
            C_PATTERN => {
                let n = pick(PATTERNS);
                self.p.pattern.store(n, Ordering::Relaxed);
                self.p.queued.store(n, Ordering::Relaxed);
            }
            C_LENGTH => self.p.length[self.pattern()].store(pick(ROWS) + 1, Ordering::Relaxed),
            C_OCTAVE => self.edit_octave = pick(9),
            C_STEP => self.step_add = pick(17),
            C_NEXT => self.p.queued.store(pick(PATTERNS), Ordering::Relaxed),
            C_TRANSPORT => self.set_mode(TransportMode::from_norm(v)),
            C_CLEAR => {}
            _ => self.knob(i).set(v),
        }
    }
    fn kit_pad_label(&self, _layer: u8, pad: usize) -> String {
        if pad < TRACKS {
            format!("{} {}", pad + 1, &Self::engine_name(self.p.tracks[pad].engine.load(Ordering::Relaxed)).chars().take(6).collect::<String>())
        } else {
            MOVES[pad - TRACKS].into()
        }
    }
    fn kit_pad_color(&self, _layer: u8, pad: usize, _held: bool) -> PadColor {
        if pad < TRACKS {
            let t = &self.p.tracks[pad];
            if t.muted.load(Ordering::Relaxed) {
                PadColor::Red
            } else if t.lit.load(Ordering::Relaxed) {
                PadColor::Yellow
            } else {
                PadColor::Green
            }
        } else if self.p.moves[pad - TRACKS].load(Ordering::Relaxed) {
            PadColor::Yellow
        } else {
            PadColor::Blue
        }
    }
    fn kit_line(&self) -> String {
        let moves: Vec<&str> = MOVES.iter().enumerate().filter(|(i, _)| self.p.moves[*i].load(Ordering::Relaxed)).map(|(_, m)| *m).collect();
        format!(
            "P{:02} row {:02}/{}  {}",
            self.p.playing_pattern.load(Ordering::Relaxed) + 1,
            self.p.row.load(Ordering::Relaxed),
            self.p.len(self.p.playing_pattern.load(Ordering::Relaxed)),
            if moves.is_empty() { String::new() } else { moves.join(" ") }
        )
    }
}

impl App for LedgerApp {
    fn play_surface(&self) -> bool {
        true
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
    fn play_column(&self) -> Option<crate::app::PlayColumn> {
        (!self.kit.menu).then(|| self.kit.column(self))
    }
    fn grid_mode_label(&self) -> Option<&'static str> {
        Some(self.kit.layer_label())
    }
    fn toggle_grid_mode(&mut self) {
        self.kit.next_layer();
    }
    fn grid_led_overlay(&self) -> [PadColor; 16] {
        self.kit.led_overlay(self)
    }
    fn tick(&mut self, input: &Input) {
        // One device tempo: a change here goes to the clock, a change
        // anywhere else shows here.
        if self.p.following() {
            let mine = self.p.bpm.get();
            if (mine - self.last_bpm).abs() > 1e-3 {
                self.p.clock.set_bpm(mine);
            } else {
                self.p.bpm.set(self.p.clock.bpm().clamp(40.0, 240.0));
            }
            self.last_bpm = self.p.bpm.get();
        }
        let was_menu = self.kit.menu;
        let mut play = std::mem::take(&mut self.kit);
        let step = play.tick(self, input);
        self.kit = play;
        if self.kit.menu != was_menu {
            // leaving or entering the editor lets go of held moves
            for m in &self.p.moves {
                m.store(false, Ordering::Relaxed);
            }
            self.prev_grid = input.grid;
        } else if self.kit.menu {
            self.editor_tick(&step.input);
        } else if step.native.is_some() {
            self.perform_pads(&step.input.grid);
        } else {
            self.prev_grid = [false; 16];
            for m in &self.p.moves {
                m.store(false, Ordering::Relaxed);
            }
        }
        self.autosave();
    }
    fn on_exit(&mut self) {
        for m in &self.p.moves {
            m.store(false, Ordering::Relaxed);
        }
        self.prev_grid = [false; 16];
    }
    fn draw(&mut self, f: &mut FrameBuffer) {
        f.clear(BG).ok();
        let small = MonoTextStyle::new(&SPLEEN_6X12, INK);
        let dim = MonoTextStyle::new(&SPLEEN_6X12, DIM);
        if !self.kit.menu {
            if let Some(col) = self.play_column() {
                let pal = kit::draw::Palette { bg: BG, ink: INK, accent: ACCENT, dim: DIM, faint: FAINT };
                kit::draw::column(f, &col, 16, 40, 350, 285, pal);
            }
            // a mini view of the playing rows
            let first = 0;
            let lines = self.pattern_lines(first, 2, 16);
            let playing = self.p.row.load(Ordering::Relaxed);
            for (i, (r, text)) in lines.iter().enumerate() {
                let style = if *r == playing && self.p.is_running() { MonoTextStyle::new(&SPLEEN_6X12, ACCENT) } else { dim };
                Text::new(&format!("{r:02} {text}"), Point::new(380, 52 + i as i32 * 16), style).draw(f).ok();
            }
            Text::new("pads 1-8 mute, 9-16 moves   R1: edit", Point::new(16, 340), dim).draw(f).ok();
            return;
        }
        // the editor: 4 tracks across, rows down
        let first = self.first_visible_track();
        let title = MonoTextStyle::new(&SPLEEN_8X16, ACCENT);
        Text::new(&format!("{APP_NAME}  P{:02}  oct {}  step {}", self.pattern() + 1, self.edit_octave, self.step_add), Point::new(16, 30), title).draw(f).ok();
        for t in first..(first + 4).min(TRACKS) {
            let x = 52 + (t - first) as i32 * 144;
            let tr = &self.p.tracks[t];
            let style = if t == self.cur_track { small } else { dim };
            let name = format!("{} {}{}", t + 1, Self::engine_name(tr.engine.load(Ordering::Relaxed)), if tr.muted.load(Ordering::Relaxed) { " (m)" } else { "" });
            Text::new(&name, Point::new(x, 50), style).draw(f).ok();
        }
        let lines = self.pattern_lines(first, 4, 17);
        let playing = self.p.row.load(Ordering::Relaxed);
        let running = self.p.is_running() && self.p.playing_pattern.load(Ordering::Relaxed) == self.pattern();
        for (i, (r, text)) in lines.iter().enumerate() {
            let y = 68 + i as i32 * 15;
            if *r == self.cur_row {
                Rectangle::new(Point::new(14, y - 11), Size::new(612, 14)).into_styled(PrimitiveStyle::with_fill(FAINT)).draw(f).ok();
                // the field under the cursor
                let fx = 52 + (self.cur_track - first) as i32 * 144 + [0, 4, 7, 7][self.cur_field] * 6;
                let w = [3, 2, 1, 3][self.cur_field] as u32 * 6;
                let fx = if self.cur_field == 3 { fx + 6 } else { fx };
                let w = if self.cur_field == 3 { 12 } else { w };
                Rectangle::new(Point::new(fx - 1, y - 11), Size::new(w + 2, 14)).into_styled(PrimitiveStyle::with_fill(CURSOR)).draw(f).ok();
            }
            let beat = r % 4 == 0;
            let style = if running && *r == playing { MonoTextStyle::new(&SPLEEN_6X12, ACCENT) } else if beat { small } else { dim };
            Text::new(&format!("{r:02}"), Point::new(16, y), style).draw(f).ok();
            for (k, cell) in text.split(" | ").enumerate() {
                Text::new(cell, Point::new(52 + k as i32 * 144, y), style).draw(f).ok();
            }
        }
        let fxhelp = match self.cur_field {
            2 | 3 => format!("FX {}: {}", FX[self.cell_at_cursor().fx as usize % FX.len()].0, FX[self.cell_at_cursor().fx as usize % FX.len()].1),
            _ => "pads: notes  up/down: rows (SELECT: field)  left/right: value (L1+SELECT: clear)".into(),
        };
        Text::new(&fxhelp, Point::new(16, 340), dim).draw(f).ok();
    }
    /// The editor's list: every row of the pattern for the focused track
    /// (the grid panel shows four tracks across); the cursor is the
    /// selection.
    fn slint_row_shapes(&self) -> Vec<crate::app::RowShape> {
        crate::app::play_kit::shapes_of(self, &self.slint_rows())
    }
    fn setting_shapes(&self) -> Vec<crate::app::RowShape> {
        let rows: Vec<(String, String, bool)> = self.instrument_settings().into_iter().map(|x| (x.label, x.value, false)).collect();
        crate::app::play_kit::shapes_of(self, &rows)
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        if !self.kit.menu {
            return CONTROLS.iter().enumerate().map(|(i, _)| (self.label(i), self.value(i), false)).collect();
        }
        let pat = self.pattern();
        (0..self.p.len(pat)).map(|r| (format!("{r:02}{}", if r % 4 == 0 { " ·" } else { "" }), self.p.cell(pat, r, self.cur_track).text(), false)).collect()
    }
    fn slint_selected(&self) -> usize {
        if self.kit.menu { self.cur_row } else { 0 }
    }
    fn slint_extra(&mut self) -> crate::app::SlintExtra {
        let first = self.first_visible_track();
        let pat = self.pattern();
        let playing = self.p.row.load(Ordering::Relaxed);
        let running = self.p.is_running() && self.p.playing_pattern.load(Ordering::Relaxed) == pat;
        // Playing: the Rove screen. The pattern as a grid -- rows across,
        // the eight tracks down, a hit where a cell has a note, the row
        // playing in the accent; the output faint behind. The tracker
        // (the editor) is the menu.
        if !self.kit.menu {
            let len = self.p.len(pat).max(1);
            let extras: Vec<Vec<f32>> = (0..TRACKS)
                .map(|t| (0..len).map(|r| { let c = self.p.cell(pat, r, t); if c.vol > 0 { c.vol as f32 / 100.0 } else { 0.0 } }).collect())
                .collect();
            let leds: Vec<u32> = (0..TRACKS).map(|t| if self.p.tracks[t].muted.load(Ordering::Relaxed) { 0x55_5555 } else { 0xDA_DADA }).collect();
            let wave: Vec<f32> = self.p.output.lock().map(|data| {
                let stride = (data.len() / 200).max(1);
                data.iter().step_by(stride).take(200).map(|v| v.clamp(-1., 1.)).collect()
            }).unwrap_or_default();
            let col = self.kit.column(self);
            let t = self.cur_track.min(TRACKS - 1);
            return crate::app::SlintExtra::Rove(crate::app::RoveExtra {
                graph: 54,
                extras,
                curve_hi: [if running { playing as f32 } else { -1.0 }, len as f32],
                trace: wave,
                leds,
                led_active: t as i32,
                kicker: "TRACKER".into(),
                title: format!("Pattern {:02} \u{B7} {} rows", pat + 1, len),
                layer: col.layer,
                tag_left: format!("TRACK {} \u{B7} {}", t + 1, Self::engine_name(self.p.tracks[t].engine.load(Ordering::Relaxed)).to_uppercase()),
                tag_right: format!("{:.0} BPM{}", self.p.bpm.get(), if running { " \u{B7} PLAYING" } else { " \u{B7} STOPPED" }),
                dials: col.dials,
                footer: self.kit_line(),
                ..Default::default()
            });
        }
        // columns: row number, then note / vol / fx per visible track
        let mut cells: Vec<String> = vec![String::new()];
        for t in first..first + VISIBLE_TRACKS {
            let tr = &self.p.tracks[t];
            let name: String = Self::engine_name(tr.engine.load(Ordering::Relaxed)).chars().take(9).collect();
            cells.push(format!("{}{} {}", t + 1, if tr.muted.load(Ordering::Relaxed) { "m" } else { "" }, name));
            cells.push(String::new());
            cells.push(String::new());
        }
        let len = self.p.len(pat);
        // rows that fit the panel above its footer (see GridPanel)
        let window = 10;
        let focus_row = if self.kit.menu { self.cur_row } else { playing };
        let top = focus_row.saturating_sub(window / 2).min(len.saturating_sub(window));
        let mut highlight = -1;
        for (i, r) in (top..(top + window).min(len)).enumerate() {
            let mark = if running && r == playing { "▶" } else if r % 4 == 0 { "·" } else { "" };
            cells.push(format!("{r:02}{mark}"));
            for t in first..first + VISIBLE_TRACKS {
                let c = self.p.cell(pat, r, t);
                let text = c.text();
                let mut parts = text.split(' ');
                for _ in 0..3 {
                    cells.push(parts.next().unwrap_or("").to_string());
                }
            }
            if r == focus_row {
                highlight = (i + 1) as i32;
            }
        }
        let mut col_x = vec![0.0f32];
        for t in 0..VISIBLE_TRACKS {
            let x = 30.0 + t as f32 * 88.0;
            col_x.extend([x, x + 28.0, x + 50.0]);
        }
        crate::app::SlintExtra::Grid(crate::app::GridExtra {
            caption: format!("TRACKER / PATTERN {:02} / {:.0} BPM", self.pattern() + 1, self.p.bpm.get()),
            title: if self.kit.menu { format!("Track {} · {}", self.cur_track + 1, ["note", "volume", "effect", "effect value"][self.cur_field]) } else { self.kit_line() },
            cells,
            col_x,
            highlight,
            footer: if self.kit.menu {
                "U/D rows · SELECT field · L/R value · L1+SELECT clear\npads enter notes · T M H D R P N effects".into()
            } else {
                "pads 1-8 mute  9-16: LOOP4 LOOP2 LOOP1 REV OCT+ OCT- HALF DARK".into()
            },
            meter: -1.0,
        })
    }
    fn running(&self) -> Option<bool> {
        Some(self.p.is_running())
    }
    fn toggle_running(&mut self) {
        let on = !self.p.is_running();
        self.set_running(on);
    }
    fn needs_background_audio(&self) -> bool {
        self.p.is_running()
    }
    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        let mut p = Processor::new(Arc::clone(&self.p));
        p.notes = std::mem::take(&mut self.track_outs);
        p.cv = self.cv_plan.as_ref().and_then(|plan| plan.follow(p.notes.iter().map(|n| n.tap_handle()).collect()));
        Some(Box::new(p))
    }
}

// ------------------------------------------------------------------ DSP

/// What a track does at a sample offset within the block.
#[derive(Clone, Copy)]
enum Ev {
    GateOff,
    On { note: u8 },
    Off,
}

struct TrackDsp {
    voice: PlaitsVoice,
    note: u8,
    gate: bool,
    vol: f32,
    /// This note's parameter locks (NaN = track setting).
    locks: [f32; 4],
    /// Pending events: (samples from now, event).
    pending: [(i64, Option<Ev>); 12],
    /// Seconds since the note ended (render stops after the tail).
    idle: f32,
    /// The note held on another app, when the track is routed there.
    ext_note: Option<u8>,
}

impl TrackDsp {
    fn new() -> Self {
        Self { voice: PlaitsVoice::new(), note: 60, gate: false, vol: 1.0, locks: [f32::NAN; 4], pending: [(0, None); 12], idle: 10.0, ext_note: None }
    }
    fn schedule(&mut self, at: i64, e: Ev) {
        if let Some(slot) = self.pending.iter_mut().find(|p| p.1.is_none()) {
            *slot = (at, Some(e));
        }
    }
}

const RETRIG_GAP: i64 = 48;
const TAIL_S: f32 = 5.0;

struct Processor {
    p: Arc<Shared>,
    tracks: Vec<TrackDsp>,
    /// Samples until the next row.
    until_row: f64,
    /// Row index the next row tick will play (pattern position).
    next_row: usize,
    /// Rows played in total (for swing parity and loop moves).
    ticks: u64,
    was_running: bool,
    /// The transport mode last block: a switch re-syncs to the other clock's epochs.
    was_follow: bool,
    rng: u32,
    buf: Vec<f32>,
    mix: Vec<f32>,
    loop_anchor: Option<usize>,
    /// Per track note outputs (see `LedgerApp::with_notes`).
    notes: Vec<crate::note_bus::NoteOut>,
    /// Follows `notes` for the CV outputs.
    cv: Option<crate::note_bus::NoteCv>,
    /// Following the clock: the beat the next row falls on, and the
    /// transport start it belongs to.
    next_beat: f64,
    epoch: u64,
}

impl Processor {
    fn new(p: Arc<Shared>) -> Self {
        Self { p, tracks: (0..TRACKS).map(|_| TrackDsp::new()).collect(), until_row: 0.0, next_row: 0, ticks: 0, was_running: false, was_follow: false, rng: 0x1234_abcd, buf: vec![0.0; 4096], mix: vec![0.0; 4096], loop_anchor: None, notes: Vec::new(), cv: None, next_beat: 0.0, epoch: u64::MAX }
    }

    fn rand100(&mut self) -> u32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        self.rng % 100
    }

    /// Plays row `row` of pattern `pat` into the tracks' event queues.
    fn play_row(&mut self, pat: usize, row: usize, row_samples: f64) {
        let transpose = if self.p.moves[4].load(Ordering::Relaxed) { 12 } else { 0 } - if self.p.moves[5].load(Ordering::Relaxed) { 12 } else { 0 };
        self.p.row.store(row, Ordering::Relaxed);
        self.p.playing_pattern.store(pat, Ordering::Relaxed);
        for t in 0..TRACKS {
            let c = self.p.cell(pat, row, t);
            self.p.tracks[t].lit.store(false, Ordering::Relaxed);
            if c.note == NOTE_EMPTY {
                continue;
            }
            if c.fx == FX_P && self.rand100() >= c.val as u32 {
                continue;
            }
            let delay = if c.fx == FX_N { (row_samples * c.val.min(7) as f64 / 8.0) as i64 } else { 0 };
            let tr = &mut self.tracks[t];
            if c.note == NOTE_OFF {
                tr.schedule(delay, Ev::Off);
                continue;
            }
            if self.p.tracks[t].muted.load(Ordering::Relaxed) {
                continue;
            }
            self.p.tracks[t].lit.store(true, Ordering::Relaxed);
            let note = ((c.note - 1) as i32 + transpose).clamp(0, 127) as u8;
            tr.vol = if c.vol == 0 { 1.0 } else { (c.vol - 1) as f32 / 99.0 };
            tr.locks = [f32::NAN; 4];
            if (FX_T..=FX_D).contains(&c.fx) {
                tr.locks[(c.fx - FX_T) as usize] = c.val as f32 / 99.0;
            }
            let hits = if c.fx == FX_R { (c.val as i64).clamp(1, 8) } else { 1 };
            let spacing = row_samples as i64 / hits;
            for h in 0..hits {
                let at = delay + h * spacing;
                tr.schedule(at, Ev::GateOff);
                tr.schedule(at + RETRIG_GAP, Ev::On { note });
            }
        }
    }

    /// The row after `row`, given the held performance moves.
    fn advance(&mut self, row: usize, len: usize) -> usize {
        let m = |i: usize| self.p.moves[i].load(Ordering::Relaxed);
        let span = if m(0) { Some(4) } else if m(1) { Some(2) } else if m(2) { Some(1) } else { None };
        if let Some(span) = span {
            let anchor = *self.loop_anchor.get_or_insert(row - row % span);
            let next = row + 1;
            return if next >= anchor + span || next >= len { anchor } else { next };
        }
        self.loop_anchor = None;
        if m(3) {
            (row + len - 1) % len
        } else {
            row + 1
        }
    }
}

impl AudioProcessor for Processor {
    fn process(&mut self, out: &mut [f32], channels: usize, rate: f32) {
        if channels == 0 || rate < 1000.0 {
            return;
        }
        let frames = out.len() / channels;
        if frames > self.mix.len() {
            return;
        }
        let follow = self.p.following();
        if follow != self.was_follow {
            // the other transport has its own beat and epochs: join it from the next row
            self.was_follow = follow;
            self.epoch = u64::MAX;
        }
        let snap = self.p.clock.snap();
        let half = self.p.moves[6].load(Ordering::Relaxed);
        let rows_per_beat = if half { 2.0 } else { 4.0 };
        let running = if follow { snap.running } else { self.p.running.load(Ordering::Relaxed) };
        if follow && running && snap.epoch != self.epoch {
            // a (re)start of the device transport counts as a start
            self.was_running = false;
        }
        if running && !self.was_running {
            self.next_row = 0;
            self.until_row = 0.0;
            self.ticks = 0;
            self.loop_anchor = None;
            let q = self.p.pattern.load(Ordering::Relaxed);
            self.p.playing_pattern.store(q, Ordering::Relaxed);
            if follow {
                self.epoch = snap.epoch;
                // the first row on the grid from here: row 0 from the top,
                // or wherever the song is if Ledger joins it mid-way
                let k = (snap.beat * rows_per_beat - 1e-9).ceil().max(0.0);
                self.next_beat = k / rows_per_beat;
                self.ticks = k as u64;
                self.next_row = (k as usize) % self.p.len(q);
            }
        }
        if !running && self.was_running {
            for t in self.tracks.iter_mut() {
                t.schedule(0, Ev::Off);
            }
            for t in &self.p.tracks {
                t.lit.store(false, Ordering::Relaxed);
            }
        }
        self.was_running = running;
        // editor audition
        let a = self.p.audition.swap(u32::MAX, Ordering::Relaxed);
        if a != u32::MAX {
            let tr = &mut self.tracks[(a >> 8) as usize % TRACKS];
            tr.vol = 0.9;
            tr.locks = [f32::NAN; 4];
            tr.schedule(0, Ev::GateOff);
            tr.schedule(RETRIG_GAP, Ev::On { note: (a & 0x7f) as u8 });
        }
        let base_bpm = if follow { snap.bpm.clamp(1.0, 1000.0) } else { self.p.bpm.get().clamp(40.0, 240.0) } as f64;
        let bpm = base_bpm * if half { 0.5 } else { 1.0 };
        let row_samples = rate as f64 * 60.0 / bpm / 4.0;
        let beats_per_sample = base_bpm / 60.0 / rate as f64;
        let swing = self.p.swing.get().clamp(0.0, 0.75) as f64;
        let dark = self.p.moves[7].load(Ordering::Relaxed);
        let level = (self.p.mix_level.get() + self.p.ext_mix_level.get()).clamp(0.0, 2.0);
        self.mix[..frames].fill(0.0);
        if !running {
            for (o, tr) in self.notes.iter_mut().zip(self.tracks.iter_mut()) {
                if let Some(n) = tr.ext_note.take() {
                    o.note_off(n);
                }
            }
        }

        let mut done = 0usize;
        while done < frames {
            if follow && running {
                // Sample-locked to the device clock: the next row is due
                // when the clock's beat reaches it.
                self.until_row = (self.next_beat - snap.beat) / beats_per_sample - done as f64;
            }
            // fire rows that are due now
            if running && self.until_row <= 0.0 {
                let mut pat = self.p.playing_pattern.load(Ordering::Relaxed) % PATTERNS;
                let mut len = self.p.len(pat);
                if self.next_row >= len {
                    // pattern end: the queued pattern takes over
                    pat = self.p.queued.load(Ordering::Relaxed) % PATTERNS;
                    self.p.pattern.store(pat, Ordering::Relaxed);
                    len = self.p.len(pat);
                    self.next_row = 0;
                }
                let row = self.next_row;
                // swing: odd rows late, even rows early by the same amount
                let this_len = row_samples * if self.ticks % 2 == 0 { 1.0 + swing * 0.5 } else { 1.0 - swing * 0.5 };
                self.play_row(pat, row, this_len);
                if follow {
                    // the same swing, in beats
                    let sw = if self.ticks % 2 == 0 { 1.0 + swing * 0.5 } else { 1.0 - swing * 0.5 };
                    self.next_beat += sw / rows_per_beat;
                }
                self.ticks += 1;
                self.until_row += this_len;
                self.next_row = self.advance(row, len);
            }
            // render up to the next event
            let mut chunk = frames - done;
            if running {
                chunk = chunk.min(self.until_row.ceil().max(1.0) as usize);
            }
            for tr in &self.tracks {
                for (at, e) in tr.pending.iter() {
                    if e.is_some() && *at > 0 {
                        chunk = chunk.min(*at as usize);
                    }
                }
            }
            let chunk = chunk.max(1);
            // apply events due now
            for (ti, tr) in self.tracks.iter_mut().enumerate() {
                let out = self.notes.get_mut(ti);
                let external = out.as_ref().is_some_and(|o| !o.internal());
                let mut out = out;
                for slot in tr.pending.iter_mut() {
                    if let (at, Some(e)) = *slot {
                        if at <= 0 {
                            // a note ending on another app
                            if matches!(e, Ev::GateOff | Ev::Off | Ev::On { .. }) {
                                if let (Some(n), Some(o)) = (tr.ext_note.take(), out.as_deref_mut()) {
                                    o.note_off(n);
                                }
                            }
                            match e {
                                Ev::GateOff => tr.gate = false,
                                Ev::On { note } if external => {
                                    if let Some(o) = out.as_deref_mut() {
                                        o.note_on(note, (tr.vol * 110.0).clamp(1.0, 127.0) as u8);
                                        tr.ext_note = Some(note);
                                    }
                                    tr.gate = false;
                                }
                                Ev::On { note } => {
                                    tr.note = note;
                                    tr.gate = true;
                                    tr.idle = 0.0;
                                    // Its own Plaits voice plays it; the CV outputs follow it all the same.
                                    if let Some(o) = out.as_deref_mut() {
                                        o.mirror_on(note, (tr.vol * 110.0).clamp(1.0, 127.0) as u8);
                                        tr.ext_note = Some(note);
                                    }
                                }
                                Ev::Off => tr.gate = false,
                            }
                            *slot = (0, None);
                        }
                    }
                }
            }
            let dt = chunk as f32 / rate;
            for (ti, tr) in self.tracks.iter_mut().enumerate() {
                if !tr.gate {
                    tr.idle += dt;
                }
                if !tr.gate && tr.idle > TAIL_S {
                    continue;
                }
                let s = &self.p.tracks[ti];
                let lock = |i: usize, v: f32| if tr.locks[i].is_nan() { v } else { tr.locks[i] };
                let timbre = lock(0, s.timbre.get()) * if dark { 0.3 } else { 1.0 };
                let params = PlaitsParams {
                    engine: s.engine.load(Ordering::Relaxed) as i32,
                    note: tr.note as f32,
                    harmonics: lock(2, s.harmonics.get()),
                    timbre,
                    morph: lock(1, s.morph.get()) * if dark { 0.5 } else { 1.0 },
                    decay: lock(3, s.decay.get()),
                    lpg_colour: if dark { 0.1 } else { 0.5 },
                    trigger: tr.gate,
                };
                tr.voice.render(&mut self.buf[..chunk], rate, &params);
                let g = s.level.get() * tr.vol * 0.4;
                for (m, x) in self.mix[done..done + chunk].iter_mut().zip(&self.buf[..chunk]) {
                    *m += x * g;
                }
            }
            for tr in self.tracks.iter_mut() {
                for slot in tr.pending.iter_mut() {
                    if slot.1.is_some() {
                        slot.0 -= chunk as i64;
                    }
                }
            }
            if running {
                self.until_row -= chunk as f64;
            }
            done += chunk;
        }
        if let Some(cv) = self.cv.as_mut() {
            cv.process(frames, rate);
        }
        for (frame, m) in out.chunks_mut(channels).zip(&self.mix[..frames]) {
            let y = (m * level).tanh();
            for c in frame.iter_mut() {
                *c += y;
            }
        }
        if let Ok(mut b) = self.p.output.try_lock() {
            b.clear();
            // The raw block: the Mixer fader at unity, so a cable into an effect never follows it.
            b.extend(self.mix[..frames].iter().map(|m| m.tanh()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> LedgerApp {
        LedgerApp::new(Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(3.0)), Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()))
    }

    fn render(p: &mut Box<dyn AudioProcessor>, blocks: usize) -> Vec<f32> {
        let mut all = Vec::new();
        for _ in 0..blocks {
            let mut out = vec![0.0f32; 512];
            p.process(&mut out, 2, 48_000.0);
            assert!(out.iter().all(|v| v.is_finite()));
            all.extend(out.iter().step_by(2));
        }
        all
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    /// The audio bus carries the raw output: its level does not follow the Mixer fader, the app's own output does.
    #[test]
    fn the_audio_bus_block_does_not_follow_the_mixer_fader() {
        let mut peaks = vec![];
        for f in [1.0f32, 0.25, 0.0] {
            let mut a = app();
            let mut p = a.audio_processor().unwrap();
            a.p.mix_level.set(f);
            a.toggle_running();
            let (mut tap, mut own) = (0.0f32, 0.0f32);
            for _ in 0..300 {
                let out = render(&mut p, 1);
                own = own.max(out.iter().fold(0.0f32, |m, v| m.max(v.abs())));
                tap = tap.max(a.p.output.lock().unwrap().iter().fold(0.0f32, |m, v| m.max(v.abs())));
            }
            peaks.push((tap, own));
        }
        assert!(peaks[0].0 > 0.05 && peaks[0].1 > 0.05, "it sounds: {peaks:?}");
        // (The demo pattern's hits land differently from run to run - the shared clock is live - so peaks differ by up to ~30%; a fader of 0.25 would be 75% off and 0.0 would be 100% off, hence the 50% bound.)
        assert!((peaks[1].0 - peaks[0].0).abs() < 0.5 * peaks[0].0 && (peaks[2].0 - peaks[0].0).abs() < 0.5 * peaks[0].0, "the bus block at any fader: {peaks:?}");
        assert!(peaks[1].1 < peaks[0].1 * 0.9 && peaks[2].1 < 1e-6, "the app's own output still follows the fader: {peaks:?}");
    }

    #[test]
    fn cells_pack_and_print_like_a_tracker() {
        let c = Cell { note: 61, vol: 65, fx: FX_R, val: 3 };
        assert_eq!(Cell::unpack(c.pack()), c);
        assert_eq!(c.text(), "C-4 64 R03");
        assert_eq!(Cell { note: NOTE_OFF, ..Default::default() }.text(), "OFF -- ---");
    }

    #[test]
    fn the_demo_pattern_plays_in_time_and_stops_quietly() {
        let mut a = app();
        let mut p = a.audio_processor().unwrap();
        assert!(rms(&render(&mut p, 20)) < 1e-4, "stopped: silent");
        a.toggle_running();
        let mut rows = std::collections::BTreeSet::new();
        let mut x = Vec::new();
        for _ in 0..400 {
            x.extend(render(&mut p, 1));
            rows.insert(a.p.row.load(Ordering::Relaxed));
        }
        assert!(rms(&x) > 0.01, "the demo pattern sounds ({})", rms(&x));
        assert_eq!(rows.len(), 16, "all 16 rows played in ~2 s at 118 BPM: {rows:?}");
        a.toggle_running();
        render(&mut p, 5);
        let tail = render(&mut p, 1200);
        assert!(rms(&tail[tail.len() - 4800..]) < 0.005, "and decays after stop");
    }

    #[test]
    fn its_notes_are_also_v_oct_gate_and_trig_cables() {
        let modbus = Arc::new(ModBus::new());
        let bus = Arc::new(crate::note_bus::NoteBus::new());
        let mut a = LedgerApp::new(Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(3.0)), Arc::clone(&modbus), Arc::new(AudioBus::new()), Arc::new(MixerBus::new())).with_notes(Some(bus));
        a.cv_plan = Some(crate::note_bus::NoteCvPlan::declare(&modbus, "ledger", APP_NAME));
        let (voct, gate, trig) = (modbus.source_index("Ledger: V/Oct Out").unwrap(), modbus.source_index("Ledger: Gate Out").unwrap(), modbus.source_index("Ledger: Trig Out").unwrap());
        let mut p = a.audio_processor().unwrap();
        a.toggle_running();
        let (mut g, mut t, mut moved) = (0.0f32, 0.0f32, false);
        for _ in 0..400 {
            render(&mut p, 1);
            g = g.max(modbus.peek_source(gate));
            t = t.max(modbus.take_source_peak(trig));
            moved |= modbus.peek_source(voct) != 0.0;
        }
        assert!(g > 0.5 && t > 0.5, "the demo pattern raised Gate Out ({g}) and Trig Out ({t})");
        assert!(moved, "V/Oct Out follows the notes it plays");
    }

    #[test]
    fn rows_land_on_the_beat_grid() {
        let mut a = app();
        a.clear_pattern();
        a.p.bpm.set(120.0); // a row = 125 ms = 6000 samples
        a.p.set_cell(0, 0, 0, Cell { note: 37, ..Default::default() });
        a.p.set_cell(0, 8, 0, Cell { note: 37, ..Default::default() });
        let mut p = a.audio_processor().unwrap();
        a.toggle_running();
        let x = render(&mut p, 200); // 1.07 s
        let onset = |from: usize| (from..x.len()).find(|&i| x[i].abs() > 0.02).unwrap_or(usize::MAX);
        let first = onset(0);
        let second = onset(first + 24_000);
        assert!(first < 600, "first hit at the start ({first})");
        assert!((second as i64 - first as i64 - 48_000).abs() < 900, "row 8 lands 1 s later ({})", second - first);
    }

    #[test]
    fn mute_and_the_loop_move() {
        let mut a = app();
        let mut p = a.audio_processor().unwrap();
        a.toggle_running();
        let pad = |i: usize| Input { grid: std::array::from_fn(|k| k == i), ..Default::default() };
        a.tick(&pad(0));
        a.tick(&Input::default());
        assert!(a.p.tracks[0].muted.load(Ordering::Relaxed), "pad 1 mutes track 1");
        a.tick(&pad(10)); // LOOP 1
        render(&mut p, 100);
        let r1 = a.p.row.load(Ordering::Relaxed);
        render(&mut p, 100);
        assert_eq!(a.p.row.load(Ordering::Relaxed), r1, "LOOP 1 holds the row");
        a.tick(&Input::default());
        render(&mut p, 100);
        assert_ne!(a.p.row.load(Ordering::Relaxed), r1, "letting go moves on");
    }

    #[test]
    fn the_editor_enters_notes_and_effects() {
        let mut a = app();
        a.clear_pattern();
        a.kit.menu = true;
        // pad bottom-left = C of edit octave 4 -> C-4 (MIDI 60)
        a.tick(&Input { grid: std::array::from_fn(|k| k == 12), ..Default::default() });
        assert_eq!(a.p.cell(0, 0, 0).note, 61);
        assert_eq!(a.cur_row, 1, "cursor steps down");
        a.tick(&Input::default());
        a.tick(&Input { knob1: -1, ..Default::default() });
        a.tick(&Input { knob1_press: true, ..Default::default() }); // -> vol
        a.tick(&Input { knob1_press: true, ..Default::default() }); // -> fx
        a.tick(&Input { knob2: 5, ..Default::default() });
        assert_eq!(a.p.cell(0, 0, 0).fx, FX_T, "fx type steps one at a time, however fast the knob");
        for _ in 0..4 {
            a.tick(&Input { knob2: 1, ..Default::default() });
        }
        assert_eq!(a.p.cell(0, 0, 0).fx, FX_R);
        a.tick(&Input { knob1_press: true, ..Default::default() }); // -> value
        a.tick(&Input { knob2: 2, ..Default::default() });
        assert_eq!(a.p.cell(0, 0, 0).val, 4);
        assert_eq!(a.p.cell(0, 0, 0).text(), "C-4 -- R04");
        a.tick(&Input { knob1_press: true, ..Default::default() }); // -> next track's note
        assert_eq!((a.cur_track, a.cur_field), (1, 0));
        a.tick(&Input { knob2_press: true, ..Default::default() });
        assert_eq!(a.p.cell(0, 0, 1).note, NOTE_OFF, "clearing an empty note writes OFF");
    }

    #[test]
    fn by_default_the_pattern_is_not_dragged_along_by_the_device_transport() {
        let mut a = app();
        assert_eq!(a.p.mode(), TransportMode::Own);
        assert_eq!(a.value(C_TRANSPORT), "Own");
        let clock = Arc::clone(&a.p.clock);
        let mut p = a.audio_processor().unwrap();
        // Studio / Loom / Tempo / another app presses play on the device
        clock.start();
        let mut buf = vec![0.0f32; 2 * 512];
        for _ in 0..40 {
            p.process(&mut buf, 2, 48_000.0);
            clock.end_block(512, 48_000.0);
        }
        assert!(clock.snap().running);
        assert!(!a.p.is_running() && rms(&buf.iter().step_by(2).copied().collect::<Vec<_>>()) < 1e-4, "Ledger stayed silent");
        // starting it here neither starts nor stops the device transport
        clock.stop();
        clock.end_block(512, 48_000.0);
        a.toggle_running();
        assert!(a.p.is_running() && !clock.running(), "its own play does not start the device clock");
        let sound = render(&mut p, 30);
        assert!(rms(&sound) > 1e-4, "the demo pattern plays on its own");
        clock.start();
        clock.end_block(512, 48_000.0);
        clock.stop();
        clock.end_block(512, 48_000.0);
        assert!(a.p.is_running(), "the device stopping does not stop it");
        a.toggle_running();
        assert!(!a.p.is_running());
    }

    #[test]
    fn the_transport_row_is_a_two_segment_pick_that_saves_and_restores() {
        let mut a = app();
        let i = (0..a.kit_control_count()).find(|&i| a.kit_label(i) == "Transport").expect("a Transport row");
        let shapes = crate::app::play_kit::setting_shapes_of(&a);
        assert_eq!(shapes[i], crate::app::RowShape::choice(0, 2), "Own is segment 1 of 2");
        a.kit_edit(i, 1);
        assert_eq!(a.p.mode(), TransportMode::Follow);
        assert_eq!(crate::app::play_kit::setting_shapes_of(&a)[i], crate::app::RowShape::choice(1, 2));
        let saved = a.instance_params();
        assert_eq!(saved.iter().find(|p| p.label == "Transport").map(|p| (p.value.as_str(), p.norm)), Some(("Follow", Some(1.0))));
        let mut copy = app();
        copy.restore_params(&saved);
        assert_eq!(copy.p.mode(), TransportMode::Follow, "a copy / a reopened patch box comes back as saved");
        copy.kit_edit(i, -1);
        assert_eq!(copy.p.mode(), TransportMode::Own);
        let mut fresh = app();
        fresh.restore_params(&copy.instance_params());
        assert_eq!(fresh.p.mode(), TransportMode::Own);
    }

    #[test]
    fn set_to_follow_it_joins_the_transport_and_starts_it_from_its_own_play() {
        let mut a = app();
        let clock = Arc::clone(&a.p.clock);
        clock.set_bpm(120.0);
        let i = (0..a.kit_control_count()).find(|&i| a.kit_label(i) == "Transport").unwrap();
        a.kit_edit(i, 1);
        assert_eq!(a.p.bpm.get(), 120.0, "took the device tempo");
        let mut p = a.audio_processor().unwrap();
        clock.start();
        let mut buf = vec![0.0f32; 2 * 512];
        for _ in 0..30 {
            p.process(&mut buf, 2, 48_000.0);
            clock.end_block(512, 48_000.0);
        }
        assert!(a.p.is_running(), "a Follow Ledger plays when the device plays");
        a.toggle_running();
        clock.end_block(512, 48_000.0);
        assert!(!clock.snap().running, "and its play button is the device's");
    }

    #[test]
    fn following_the_device_clock_its_rows_land_on_the_clocks_sixteenths() {
        let clock = Arc::new(crate::clock::Clock::new());
        clock.set_bpm(120.0); // a row = 6000 samples
        let mut a = app().following(Arc::clone(&clock));
        assert_eq!(a.p.bpm.get(), 120.0, "took the device's tempo");
        let mut p = a.audio_processor().unwrap();
        a.toggle_running();
        assert!(clock.running(), "its play button is the device's");
        let mut buf = vec![0.0f32; 2 * 200];
        let mut changes = Vec::new();
        let mut last = usize::MAX;
        let mut t = 0usize;
        for _ in 0..1200 {
            p.process(&mut buf, 2, 48_000.0);
            clock.end_block(200, 48_000.0);
            let r = a.p.row.load(Ordering::Relaxed);
            if r != last {
                changes.push((r, t));
                last = r;
            }
            t += 200;
        }
        // the clock started after the first block: rows every 6000 samples from 200
        assert!(changes.len() >= 30, "{changes:?}");
        for (k, (row, at)) in changes.iter().enumerate().skip(1).take(30) {
            assert_eq!(*row, k % 16);
            // seen at the end of the block the row fell in
            let due = 200 + k * 6000;
            assert!(*at <= due && due < *at + 200, "row {row} seen at {at}, due {due}");
        }
        // a tempo change on the device shows in Ledger
        clock.set_bpm(90.0);
        a.tick(&Input::default());
        assert_eq!(a.p.bpm.get(), 90.0);
        a.toggle_running();
        p.process(&mut buf, 2, 48_000.0);
        clock.end_block(200, 48_000.0);
        assert!(!clock.snap().running);
    }
}

/// Builds the app from the shared services (see `AppContext` and
/// registry.rs) -- the one entry point the app registry needs, so this
/// file can be dropped in or removed without editing anything else.
pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn crate::app::App> {
    let modbus: Arc<ModBus> = ctx.get();
    let plan = crate::note_bus::NoteCvPlan::declare(&modbus, "ledger", APP_NAME);
    let mut app = LedgerApp::new(ctx.named("sensitivity"), ctx.named("nav_speed"), ctx.get(), ctx.get(), ctx.get()).with_notes(ctx.try_get());
    // Own by default (the Transport row): the pattern plays only when it is started here. It starts on the
    // device tempo.
    app.p.bpm.set(crate::clock::Clock::shared().bpm().clamp(40.0, 240.0));
    app.last_bpm = app.p.bpm.get();
    app.cv_plan = Some(plan);
    Box::new(app)
}
