//! Slicer: cut a sound clip into its notes and play the pieces as an instrument.
//!
//! Load a clip from the sample library (SD card `samples/`, `samples/`, `media/`)
//! or record one from any audio source. Slicer finds the notes by itself
//! (spectral-flux and energy onsets plus a YIN pitch track, see `analysis.rs`),
//! shows each slice's pitch, and deals the slices onto the 16 pads in order or
//! from low to high pitch. You can also place them by hand, move the cut
//! points, split, merge and delete slices, and shape every slice: start and end,
//! tune, gain, reverse, one-shot / gate / loop, a four-stage envelope and a choke
//! group. Notes from a keyboard or another app play the pads, the slices in
//! order, or the selected slice re-pitched so it sounds the note you played.
//!
//! What is new here and what is reused: `chop` also slices (equal parts, at
//! transients, or hand-placed markers) and plays one sample per pad; Slicer adds
//! the pitch-aware segmentation, per-slice pitch, sort-by-pitch dealing, split /
//! merge / delete, per-slice envelopes and choke groups, the three note modes, and
//! patchable per-slice gates. It reuses `collection::decode` (the shared audio
//! decoder) and `chop::write_wav`, the `Seq` panel the Loom sequencer draws on
//! (so there is no new Slint panel), the shared mixer / note / mod buses and the
//! module jacks. See docs/SLICER.md.

// The headless binary builds every app but never opens one, so the compiler sees the screen
// and editing code as unused there; the Slint front end and the tests use all of it.
#![allow(dead_code)]

pub mod analysis;
pub mod engine;
pub mod model;
mod ui;

use crate::app::{App, Input, SeqExtra, Setting, SlintExtra};
use crate::audio::AudioProcessor;
use crate::audio_bus::{AudioBus, NO_SOURCE};
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::led_output::PadColor;
use crate::mixer_bus::MixerBus;
use crate::modbus::{jack, ModBus, ModuleJacks};
use crate::note_bus::NoteBus;
use crate::spleen_fonts::{SPLEEN_16X32, SPLEEN_6X12};
use analysis::{note_name, Found, Params, Track};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use embedded_graphics::text::Text;
use engine::{Clip, Engine, Ev, ModOut, Shared, BANK_GATES, GATES, PREVIEW};
use model::*;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::*};
use std::sync::{Arc, Mutex};

pub const NAME: &str = "Slicer";
/// Longest clip, seconds.
/// Longest clip, seconds (300 s of mono 48 kHz is 58 MB; a stereo file keeps both channels too).
pub const MAX_CLIP_SECS: usize = 300;
const BG: Rgb565 = Rgb565::new(0, 0, 0);
const INKC: Rgb565 = Rgb565::new(31, 63, 31);
const DIM: Rgb565 = Rgb565::new(14, 28, 14);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Slice,
    Pads,
    Tone,
    File,
}

impl View {
    pub const ALL: [View; 4] = [View::Slice, View::Pads, View::Tone, View::File];
    pub fn name(self) -> &'static str {
        match self {
            View::Slice => "SLICE",
            View::Pads => "PADS",
            View::Tone => "TONE",
            View::File => "FILE",
        }
    }
    pub fn step(self, d: i32) -> View {
        let i = Self::ALL.iter().position(|v| *v == self).unwrap_or(0) as i32;
        Self::ALL[(i + d).rem_euclid(4) as usize]
    }
}

/// What a pad press does in the PADS view.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MapMode {
    Play,
    Assign,
    Swap,
    Clear,
}

impl MapMode {
    pub fn name(self) -> &'static str {
        match self {
            MapMode::Play => "PLAY",
            MapMode::Assign => "ASSIGN",
            MapMode::Swap => "SWAP",
            MapMode::Clear => "CLEAR",
        }
    }
    pub fn step(self, d: i32) -> MapMode {
        const ALL: [MapMode; 4] = [MapMode::Play, MapMode::Assign, MapMode::Swap, MapMode::Clear];
        let i = ALL.iter().position(|v| *v == self).unwrap_or(0) as i32;
        ALL[(i + d).rem_euclid(4) as usize]
    }
}

/// A number the player can set, by touch (a slider or a step button) or by key.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum P {
    Sens,
    MinLen,
    Tune,
    Gain,
    Attack,
    Decay,
    Sustain,
    Release,
}

/// Keyboard focus rows, by view.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Row {
    SliceSel,
    Start,
    End,
    Cursor,
    Sens,
    MinLen,
    Zoom,
    Merge,
    Delete,
    PlayClip,
    Bank,
    PadSel,
    MapMode,
    Deal,
    ChipSel,
    AssignHere,
    ClearPad,
    ClearAll,
    ToneMode,
    Reverse,
    Tune,
    Gain,
    Attack,
    Decay,
    Sustain,
    Release,
    Choke,
    Poly,
    Notes,
    Base,
    Stereo,
    ClipSel,
    Source,
    Record,
    SetSel,
    SaveSet,
}

pub fn rows_of(v: View) -> &'static [Row] {
    use Row::*;
    match v {
        View::Slice => &[SliceSel, Start, End, Cursor, Sens, MinLen, Zoom, Merge, Delete, PlayClip],
        View::Pads => &[Bank, PadSel, MapMode, Deal, ChipSel, AssignHere, ClearPad, ClearAll],
        View::Tone => &[ToneMode, Reverse, Tune, Gain, Attack, Decay, Sustain, Release, Choke, Poly, Notes, Base, Stereo],
        View::File => &[ClipSel, Source, Record, SetSel, SaveSet],
    }
}

/// Background work: decoding and analysing never run on the UI or audio thread.
enum JobOut {
    Loaded { path: PathBuf, data: Vec<f32>, stereo: Option<(Vec<f32>, Vec<f32>)>, track: Track, found: Option<Vec<Found>>, saved: Option<Box<Saved>> },
    Analysed { clip_id: u64, found: Vec<Found>, track: Track },
    Failed(String),
}

pub struct Paths {
    /// Folders searched for clips, in order.
    pub libs: Vec<PathBuf>,
    /// Where slice sets (and recordings) are saved. `None` in tests that do not save.
    pub saves: Option<PathBuf>,
}

pub struct SlicerApp {
    pub sh: Arc<Shared>,
    engine: Option<Engine>,
    pub set: SliceSet,
    pub settings: Settings,
    pub clip: Option<Arc<Clip>>,
    pub clip_ref: Option<ClipRef>,
    pub track: Option<Arc<Track>>,
    pub sel: usize,
    /// Cursor in clip frames: where SPLIT cuts and the clip preview starts.
    pub cursor: usize,
    pub view: View,
    pub row: usize,
    pub bank: usize,
    pub pad_focus: usize,
    pub map_mode: MapMode,
    pub swap_from: Option<usize>,
    pub deal: Assign,
    pub chip_page: usize,
    pub zoom: f32,
    pub scroll: f32,
    pub library: Vec<PathBuf>,
    pub lib_sel: usize,
    pub lib_top: usize,
    pub sets: Vec<PathBuf>,
    pub set_sel: usize,
    pub source: usize,
    bus: Option<Arc<AudioBus>>,
    pub paths: Paths,
    msg: (String, u32),
    job: Arc<Mutex<Option<JobOut>>>,
    pub busy: Arc<std::sync::atomic::AtomicBool>,
    pub busy_what: &'static str,
    pad_down: [Option<usize>; 16],
    prev_pads: [bool; 16],
    prev_bank_led: usize,
    ui: ui::UiState,
    next_id: u64,
    pub dirty: bool,
}

static CLIP_IDS: AtomicU64 = AtomicU64::new(1);

impl SlicerApp {
    pub fn new(notes: Option<Arc<NoteBus>>, modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Option<Arc<AudioBus>>, paths: Paths) -> SlicerApp {
        let (mix, ext) = mixer.register(NAME, &modbus);
        let sh = Arc::new(Shared::new());
        let jacks = ModuleJacks::register(&modbus, NAME, jack::ALL);
        let out = ModOut {
            gates: (1..=GATES).filter_map(|k| modbus.declare_source("slicer", &format!("{NAME}: Gate {k}"))).collect(),
            bank_gates: (1..=BANK_GATES).filter_map(|k| modbus.declare_source("slicer", &format!("{NAME}: Bank {k} Gate"))).collect(),
            voct: modbus.declare_source("slicer", &format!("{NAME}: V/Oct Out")),
            env: modbus.declare_source("slicer", &format!("{NAME}: Env Out")),
            bus: Arc::clone(&modbus),
        };
        let inbox = notes.and_then(|n| n.register_instrument("slicer", NAME));
        let engine = Engine::new(Arc::clone(&sh), inbox, jacks, mix, ext, Some(out));
        let source = bus
            .as_ref()
            .and_then(|b| {
                let names = b.names();
                names.iter().position(|n| n == "Hardware input").or_else(|| names.iter().position(|n| n.contains("Audio In")))
            })
            .unwrap_or(NO_SOURCE);
        let mut a = SlicerApp {
            sh,
            engine: Some(engine),
            set: SliceSet::default(),
            settings: Settings::default(),
            clip: None,
            clip_ref: None,
            track: None,
            sel: 0,
            cursor: 0,
            view: View::File,
            row: 0,
            bank: 0,
            pad_focus: 0,
            map_mode: MapMode::Play,
            swap_from: None,
            deal: Assign::Order,
            chip_page: 0,
            zoom: 1.0,
            scroll: 0.0,
            library: Vec::new(),
            lib_sel: 0,
            lib_top: 0,
            sets: Vec::new(),
            set_sel: 0,
            source,
            bus,
            paths,
            msg: (String::new(), 0),
            job: Arc::new(Mutex::new(None)),
            busy: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            busy_what: "",
            pad_down: [None; 16],
            prev_pads: [false; 16],
            prev_bank_led: 0,
            ui: ui::UiState::default(),
            next_id: 0,
            dirty: false,
        };
        a.refresh_library();
        a.push();
        a
    }

    // ----- small helpers -------------------------------------------------

    pub fn flash(&mut self, m: impl Into<String>) {
        self.msg = (m.into(), 150);
    }

    pub fn message(&self) -> &str {
        if self.msg.1 > 0 { &self.msg.0 } else { "" }
    }

    pub fn clip_len(&self) -> usize {
        self.clip.as_ref().map_or(0, |c| c.data.len())
    }

    /// Makes the audio side match the model. Call after every edit.
    pub fn push(&mut self) {
        self.sh.sync(&self.set, &self.settings);
        self.sh.selected.store(self.sel, Relaxed);
        let (c, l) = (self.cursor.min(self.clip_len()), self.clip_len());
        self.sh.set_preview(c, l);
    }

    pub(crate) fn edited(&mut self) {
        self.dirty = true;
        self.sel = self.sel.min(self.set.slices.len().saturating_sub(1));
        self.push();
    }

    pub fn selected(&self) -> Option<&Slice> {
        self.set.slices.get(self.sel)
    }

    fn global_pad(&self, i: usize) -> usize {
        self.bank * BANK + i
    }

    pub fn banks(&self) -> usize {
        (self.set.slices.len().max(1).div_ceil(BANK)).max(self.set.pads.iter().rposition(|p| p.is_some()).map_or(1, |p| p / BANK + 1)).min(PADS / BANK)
    }

    pub fn secs(&self, frames: usize) -> f32 {
        frames as f32 / analysis::SR
    }

    pub fn params(&self) -> Params {
        Params { sensitivity: self.settings.sensitivity, min_len_ms: self.settings.min_len_ms }
    }

    // ----- library, files, sets ------------------------------------------

    pub fn refresh_library(&mut self) {
        let mut out = Vec::new();
        for dir in &self.paths.libs {
            let mut found = Vec::new();
            scan(dir, &mut found, 0);
            found.sort();
            out.extend(found);
        }
        let mut seen = std::collections::HashSet::new();
        out.retain(|p| seen.insert(p.canonicalize().unwrap_or_else(|_| p.clone())));
        self.library = out;
        self.lib_sel = self.lib_sel.min(self.library.len().saturating_sub(1));
        self.sets.clear();
        if let Some(d) = &self.paths.saves {
            if let Ok(rd) = std::fs::read_dir(d) {
                let mut v: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
                v.sort();
                self.sets = v;
            }
        }
        self.set_sel = self.set_sel.min(self.sets.len().saturating_sub(1));
    }

    pub fn lib_label(&self, p: &Path) -> String {
        for root in &self.paths.libs {
            if let Ok(r) = p.strip_prefix(root) {
                return r.to_string_lossy().into_owned();
            }
        }
        p.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned())
    }

    fn spawn(&mut self, what: &'static str, work: impl FnOnce() -> JobOut + Send + 'static) {
        if self.busy.swap(true, AcqRel) {
            self.flash("Busy: wait for the current job");
            return;
        }
        self.busy_what = what;
        let (slot, busy) = (Arc::clone(&self.job), Arc::clone(&self.busy));
        std::thread::spawn(move || {
            let out = work();
            *slot.lock().unwrap() = Some(out);
            busy.store(false, Release);
        });
    }

    /// Decodes `path` (and finds its notes when `detect`) on a worker thread.
    pub fn load_path(&mut self, path: &Path) {
        self.load_inner(path, true, None);
    }

    fn load_inner(&mut self, path: &Path, detect: bool, saved: Option<Box<Saved>>) {
        let (p, params) = (path.to_path_buf(), self.params());
        self.sh.send(Ev::Kill, 0, 0.0);
        self.flash(format!("Loading {}", path.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned())));
        self.spawn("LOADING", move || match read_audio_stereo(&p) {
            Ok((data, stereo)) => {
                let track = analysis::pitch_track(&data);
                let found = detect.then(|| analysis::analyse_with(&data, &params, &track));
                JobOut::Loaded { path: p, data, stereo, track, found, saved }
            }
            Err(e) => JobOut::Failed(e),
        });
    }

    /// Runs the note detector again on the loaded clip.
    pub fn detect(&mut self) {
        let Some(clip) = self.clip.clone() else {
            self.flash("Load or record a clip first");
            return;
        };
        let params = self.params();
        let known = self.track.clone();
        self.spawn("ANALYSING", move || {
            let track = match known {
                Some(t) => Track { midi: t.midi.clone(), clarity: t.clarity.clone() },
                None => analysis::pitch_track(&clip.data),
            };
            let found = analysis::analyse_with(&clip.data, &params, &track);
            JobOut::Analysed { clip_id: clip.id, found, track }
        });
    }

    /// Takes a finished job, if there is one.
    fn poll_job(&mut self) {
        let Some(out) = self.job.lock().unwrap().take() else { return };
        match out {
            JobOut::Failed(e) => self.flash(e),
            JobOut::Analysed { clip_id, found, track } => {
                if self.clip.as_ref().is_some_and(|c| c.id == clip_id) {
                    self.track = Some(Arc::new(track));
                    self.set.set_detected(&found);
                    self.sel = 0;
                    self.deal = self.set.assign;
                    let n = self.set.slices.len();
                    self.edited();
                    self.flash(if n == 0 { "No notes found: try a higher sensitivity".to_string() } else { format!("{n} slices") });
                }
            }
            JobOut::Loaded { path, data, stereo, track, found, saved } => {
                let clip = self.install_clip_st(data, stereo, Some(track));
                let name = path.file_stem().map_or("clip".to_string(), |n| n.to_string_lossy().into_owned());
                self.clip_ref = Some(ClipRef { path: self.rel_path(&path), name, frames: clip.data.len(), digest: digest(&clip.data) });
                self.set = SliceSet::default();
                self.sel = 0;
                self.cursor = 0;
                self.zoom = 1.0;
                self.scroll = 0.0;
                self.bank = 0;
                if let Some(f) = found {
                    self.set.set_detected(&f);
                    self.deal = self.set.assign;
                }
                if let Some(s) = saved {
                    if s.clip.digest != self.clip_ref.as_ref().map_or(0, |c| c.digest) {
                        self.flash("The clip has changed since this set was saved");
                    }
                    self.set = s.set.clone();
                    self.settings = s.settings.clone();
                    self.deal = self.set.assign;
                    self.set.slices.truncate(MAX_SLICES);
                    let l = clip.data.len();
                    for sl in &mut self.set.slices {
                        sl.end = sl.end.min(l);
                        sl.start = sl.start.min(sl.end);
                    }
                    self.set.pads.resize(PADS, None);
                }
                self.view = View::Slice;
                self.row = 0;
                self.edited();
                self.dirty = false;
                if self.msg.1 == 0 || self.msg.0.starts_with("Loading") {
                    let n = self.set.slices.len();
                    self.flash(format!("{n} slices"));
                }
            }
        }
    }

    fn install_clip(&mut self, data: Vec<f32>, track: Option<Track>) -> Arc<Clip> {
        self.install_clip_st(data, None, track)
    }

    fn install_clip_st(&mut self, data: Vec<f32>, stereo: Option<(Vec<f32>, Vec<f32>)>, track: Option<Track>) -> Arc<Clip> {
        self.next_id += 1;
        let id = CLIP_IDS.fetch_add(1, Relaxed) * 1000 + self.next_id;
        let clip = Arc::new(Clip { id, data, stereo });
        self.clip = Some(Arc::clone(&clip));
        self.track = track.map(Arc::new);
        self.sh.post_clip(Arc::clone(&clip));
        self.ui.invalidate();
        clip
    }

    fn rel_path(&self, p: &Path) -> String {
        if let Some(s) = &self.paths.saves {
            if let Ok(r) = p.strip_prefix(s) {
                return r.to_string_lossy().into_owned();
            }
        }
        p.to_string_lossy().into_owned()
    }

    fn resolve(&self, r: &ClipRef) -> Option<PathBuf> {
        let p = PathBuf::from(&r.path);
        let abs = if p.is_absolute() { p } else { self.paths.saves.as_ref()?.join(p) };
        if abs.exists() {
            return Some(abs);
        }
        let base = abs.file_name()?;
        self.library.iter().find(|l| l.file_name() == Some(base)).cloned()
    }

    /// Writes the slice set next to the clip it belongs to. A recording has no
    /// file yet, so its audio is saved beside the set first.
    pub fn save_set(&mut self) -> Result<PathBuf, String> {
        let dir = self.paths.saves.clone().ok_or("No folder to save in")?;
        let clip = self.clip.clone().ok_or("Nothing to save: load a clip first")?;
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let mut cr = self.clip_ref.clone().ok_or("Nothing to save")?;
        if cr.path.is_empty() {
            let wav = dir.join(format!("{}.wav", cr.name));
            crate::apps::chop::write_wav(&wav, &clip.data)?;
            cr.path = self.rel_path(&wav);
            self.clip_ref = Some(cr.clone());
        }
        let saved = Saved { version: SAVE_VERSION, clip: cr.clone(), set: self.set.clone(), settings: self.settings.clone() };
        let json = serde_json::to_string_pretty(&saved).map_err(|e| e.to_string())?;
        let path = dir.join(format!("{}.json", cr.name));
        std::fs::write(&path, json).map_err(|e| e.to_string())?;
        self.dirty = false;
        self.refresh_library();
        Ok(path)
    }

    pub fn load_set(&mut self, path: &Path) {
        let parsed: Result<Saved, String> = std::fs::read_to_string(path).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()));
        match parsed {
            Err(e) => self.flash(format!("Could not read the set: {e}")),
            Ok(s) if s.version > SAVE_VERSION => self.flash("This set is from a newer Slicer"),
            Ok(s) => match self.resolve(&s.clip) {
                Some(audio) => self.load_inner(&audio, false, Some(Box::new(s))),
                None => self.flash(format!("Clip not found: {}", s.clip.path)),
            },
        }
    }

    // ----- recording -----------------------------------------------------

    pub fn recording(&self) -> bool {
        self.sh.rec_on.load(Relaxed)
    }

    pub fn toggle_record(&mut self) {
        if self.recording() {
            self.sh.rec_on.store(false, Relaxed);
            self.flash("Recording stopped");
            return;
        }
        let src = self.bus.as_ref().and_then(|b| if self.source == NO_SOURCE { None } else { b.get(self.source) });
        let Some(src) = src else {
            self.flash("Choose an audio source to record");
            return;
        };
        *self.sh.source.lock().unwrap() = Some(src);
        self.sh.rec_len.store(0, Relaxed);
        self.sh.rec_on.store(true, Relaxed);
        self.flash("Recording: press again to stop");
    }

    pub fn step_source(&mut self, d: i32) {
        if let Some(b) = &self.bus {
            self.source = b.cycle(self.source, d);
        }
    }

    pub fn source_name(&self) -> String {
        self.bus.as_ref().map_or("none".into(), |b| b.source_name(self.source))
    }

    fn collect_recording(&mut self) {
        if let Some(data) = self.sh.take_recording() {
            if data.len() < 4800 {
                self.flash("Too short to keep");
                return;
            }
            let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            let data: Vec<f32> = data.into_iter().take(MAX_CLIP_SECS * 48_000).collect();
            let clip = self.install_clip(data, None);
            self.clip_ref = Some(ClipRef { path: String::new(), name: format!("Recording-{stamp}"), frames: clip.data.len(), digest: digest(&clip.data) });
            self.set = SliceSet::default();
            self.sel = 0;
            self.cursor = 0;
            self.zoom = 1.0;
            self.scroll = 0.0;
            self.view = View::Slice;
            self.edited();
            self.flash("Recorded: finding notes");
            self.detect();
        }
    }

    // ----- editing -------------------------------------------------------

    pub fn select(&mut self, i: usize) {
        if i < self.set.slices.len() {
            self.sel = i;
            self.sh.selected.store(i, Relaxed);
            self.bank = self.set.pads_of(i).first().map_or(self.bank, |p| p / BANK);
        }
    }

    fn repitch(&mut self, i: usize) {
        let Some(s) = self.set.slices.get(i) else { return };
        let (a, b) = (s.start, s.end);
        let track = self.track.clone();
        let r = track.and_then(|t| analysis::slice_pitch(&t, a, b)).or_else(|| self.clip.as_ref().and_then(|c| analysis::pitch_of(&c.data, a, b)));
        let s = &mut self.set.slices[i];
        match r {
            Some((m, c)) => {
                s.pitch = Some(m);
                s.clarity = c;
            }
            None => {
                s.pitch = None;
                s.clarity = 0.0;
            }
        }
    }

    fn repitch_all(&mut self) {
        for i in 0..self.set.slices.len() {
            if self.set.slices[i].pitch.is_none() {
                self.repitch(i);
            }
        }
    }

    pub fn split_here(&mut self) {
        match self.set.split(self.cursor) {
            Some(r) => {
                self.repitch(r - 1);
                self.repitch(r);
                self.repitch_all();
                self.select(r);
                self.edited();
                self.flash(format!("Split: {} slices", self.set.slices.len()));
            }
            None => self.flash("Put the cursor inside a slice, away from its edges"),
        }
    }

    pub fn merge_next(&mut self) {
        if self.set.merge(self.sel) {
            self.repitch_all();
            self.edited();
            self.flash("Merged with the next slice");
        } else {
            self.flash("No next slice to merge with");
        }
    }

    pub fn delete_slice(&mut self) {
        if self.set.delete(self.sel) {
            self.edited();
            self.flash("Slice deleted");
        }
    }

    pub fn move_edge(&mut self, i: usize, edge: Edge, to: usize) -> usize {
        let l = self.clip_len();
        let at = self.set.move_edge(i, edge, to, l);
        self.repitch_all();
        self.edited();
        at
    }

    /// Moves the selected slice's edge by `d` frames.
    pub fn nudge(&mut self, edge: Edge, d: i64) {
        let Some(s) = self.selected() else { return };
        let cur = if edge == Edge::Start { s.start } else { s.end } as i64;
        let to = (cur + d).clamp(0, self.clip_len() as i64) as usize;
        self.move_edge(self.sel, edge, to);
    }

    pub fn audition(&mut self, on: bool) {
        if on {
            if self.sel < self.set.slices.len() {
                self.sh.send(Ev::Audition, self.sel, 0.9);
            }
        } else {
            self.sh.send(Ev::AuditionOff, 0, 0.0);
        }
    }

    pub fn play_clip(&mut self, on: bool) {
        if on {
            self.push();
            self.sh.send(Ev::Audition, PREVIEW, 0.9);
        } else {
            self.sh.send(Ev::AuditionOff, 0, 0.0);
        }
    }

    pub fn deal_now(&mut self, mode: Assign) {
        self.set.auto_assign(mode);
        self.deal = mode;
        self.bank = 0;
        self.edited();
        self.flash(format!("Pads dealt by {}", mode.name()));
    }

    /// A pad (0..16 in the shown bank) was pressed with `vel`. The PADS view may
    /// treat it as an edit instead of a note.
    pub fn pad_press(&mut self, i: usize, vel: f32, held_l1: bool) {
        let g = self.global_pad(i);
        self.pad_focus = i;
        let slice = self.set.pads.get(g).copied().flatten();
        if held_l1 {
            if let Some(s) = slice {
                self.select(s);
            }
            return;
        }
        if self.view == View::Pads {
            match self.map_mode {
                MapMode::Assign => {
                    if self.sel < self.set.slices.len() {
                        self.set.assign_pad(g, self.sel);
                        self.edited();
                        self.flash(format!("Pad {} plays slice {}", g + 1, self.sel + 1));
                    }
                    return;
                }
                MapMode::Clear => {
                    self.set.clear_pad(g);
                    self.edited();
                    self.flash(format!("Pad {} cleared", g + 1));
                    return;
                }
                MapMode::Swap => {
                    match self.swap_from.take() {
                        None => {
                            self.swap_from = Some(g);
                            self.flash(format!("Swap pad {} with...", g + 1));
                        }
                        Some(a) => {
                            self.set.swap_pads(a, g);
                            self.edited();
                            self.flash(format!("Swapped pads {} and {}", a + 1, g + 1));
                        }
                    }
                    return;
                }
                MapMode::Play => {}
            }
        }
        if let Some(s) = slice {
            self.select(s);
            self.pad_down[i] = Some(g);
            self.sh.send(Ev::PadOn, g, vel);
        }
    }

    pub fn pad_release(&mut self, i: usize) {
        if let Some(g) = self.pad_down[i].take() {
            self.sh.send(Ev::PadOff, g, 0.0);
        }
    }

    pub fn release_all(&mut self) {
        for i in 0..16 {
            self.pad_release(i);
        }
        self.prev_pads = [false; 16];
        self.sh.send(Ev::AuditionOff, 0, 0.0);
        self.ui.release();
    }

    // ----- numbers -------------------------------------------------------

    pub fn p_range(&self, p: P) -> (f32, f32) {
        match p {
            P::Sens => (0.0, 1.0),
            P::MinLen => (20.0, 500.0),
            P::Tune => (-24.0, 24.0),
            P::Gain => (-24.0, 12.0),
            P::Attack => (0.0, 2000.0),
            P::Decay => (0.0, 2000.0),
            P::Sustain => (0.0, 1.0),
            P::Release => (0.0, 3000.0),
        }
    }

    pub fn p_get(&self, p: P) -> f32 {
        let t = self.selected().map(|s| &s.tone);
        match p {
            P::Sens => self.settings.sensitivity,
            P::MinLen => self.settings.min_len_ms,
            P::Tune => t.map_or(0.0, |t| t.tune),
            P::Gain => t.map_or(0.0, |t| t.gain_db),
            P::Attack => t.map_or(0.0, |t| t.attack_ms),
            P::Decay => t.map_or(0.0, |t| t.decay_ms),
            P::Sustain => t.map_or(1.0, |t| t.sustain),
            P::Release => t.map_or(0.0, |t| t.release_ms),
        }
    }

    pub fn p_text(&self, p: P) -> String {
        let v = self.p_get(p);
        match p {
            P::Sens => format!("{:.0}%", v * 100.0),
            P::MinLen | P::Attack | P::Decay | P::Release => format!("{v:.0} ms"),
            P::Tune => format!("{v:+.2} st"),
            P::Gain => format!("{v:+.1} dB"),
            P::Sustain => format!("{:.0}%", v * 100.0),
        }
    }

    /// 0..1 for a slider. Times use a square curve so short values are easy to set.
    pub fn p_norm(&self, p: P) -> f32 {
        let (lo, hi) = self.p_range(p);
        let v = self.p_get(p);
        let n = ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
        if matches!(p, P::Attack | P::Decay | P::Release) { n.sqrt() } else { n }
    }

    pub fn p_set(&mut self, p: P, v: f32) {
        let (lo, hi) = self.p_range(p);
        let v = v.clamp(lo, hi);
        match p {
            P::Sens => self.settings.sensitivity = v,
            P::MinLen => self.settings.min_len_ms = v.round(),
            _ => {
                let Some(s) = self.set.slices.get_mut(self.sel) else { return };
                match p {
                    P::Tune => s.tone.tune = if (v - v.round()).abs() < 0.04 { v.round() } else { v },
                    P::Gain => s.tone.gain_db = v,
                    P::Attack => s.tone.attack_ms = v.round(),
                    P::Decay => s.tone.decay_ms = v.round(),
                    P::Sustain => s.tone.sustain = v,
                    P::Release => s.tone.release_ms = v.round(),
                    _ => {}
                }
            }
        }
        self.edited();
    }

    pub fn p_set_norm(&mut self, p: P, n: f32) {
        let (lo, hi) = self.p_range(p);
        let n = n.clamp(0.0, 1.0);
        let n = if matches!(p, P::Attack | P::Decay | P::Release) { n * n } else { n };
        self.p_set(p, lo + n * (hi - lo));
    }

    pub fn p_step(&mut self, p: P, d: i32, fine: bool) {
        let (lo, hi) = self.p_range(p);
        let step = match p {
            P::Sens => 0.05,
            P::MinLen => 10.0,
            P::Tune => if fine { 0.1 } else { 1.0 },
            P::Gain => 1.0,
            P::Attack | P::Decay | P::Release => {
                let v = self.p_get(p);
                if v < 20.0 { 1.0 } else if v < 200.0 { 10.0 } else { 50.0 }
            }
            P::Sustain => 0.05,
        };
        let _ = (lo, hi);
        self.p_set(p, self.p_get(p) + d as f32 * step);
    }

    pub fn set_mode(&mut self, m: Mode) {
        if let Some(s) = self.set.slices.get_mut(self.sel) {
            s.tone.mode = m;
            self.edited();
        }
    }

    pub fn toggle_reverse(&mut self) {
        if let Some(s) = self.set.slices.get_mut(self.sel) {
            s.tone.reverse = !s.tone.reverse;
            self.edited();
        }
    }

    pub fn step_choke(&mut self, d: i32) {
        if let Some(s) = self.set.slices.get_mut(self.sel) {
            s.tone.choke = (s.tone.choke as i32 + d).clamp(0, 8) as u8;
            self.edited();
        }
    }

    pub fn step_poly(&mut self, d: i32) {
        self.settings.poly = (self.settings.poly as i32 + d).clamp(1, engine::VOICES as i32) as usize;
        self.edited();
    }

    pub fn toggle_stereo(&mut self) {
        self.settings.stereo = !self.settings.stereo;
        self.edited();
        self.flash(if self.settings.stereo { "A stereo clip plays in stereo" } else { "A stereo clip plays as its mono mix" });
    }

    pub fn step_base(&mut self, d: i32) {
        self.settings.base_note = (self.settings.base_note as i32 + d).clamp(0, 100) as u8;
        self.edited();
    }

    pub fn set_note_mode(&mut self, m: NoteMode) {
        self.settings.note_mode = m;
        self.edited();
    }

    pub fn set_zoom(&mut self, z: f32) {
        // Keep what is under the middle of the view where it is.
        let len = self.clip_len().max(1) as f32;
        let mid = (self.scroll * (len - len / self.zoom) + len / self.zoom / 2.0) / len;
        self.zoom = z.clamp(1.0, 512.0);
        let vl = len / self.zoom;
        self.scroll = if len - vl > 0.0 { ((mid * len - vl / 2.0) / (len - vl)).clamp(0.0, 1.0) } else { 0.0 };
        self.ui.invalidate();
    }

    pub fn set_scroll(&mut self, s: f32) {
        self.scroll = s.clamp(0.0, 1.0);
        self.ui.invalidate();
    }

    /// The part of the clip the waveform shows: (first frame, frames).
    pub fn view_range(&self) -> (usize, usize) {
        let len = self.clip_len();
        let vl = ((len as f32 / self.zoom) as usize).clamp(1, len.max(1));
        let vs = ((len - vl.min(len)) as f32 * self.scroll) as usize;
        (vs, vl)
    }

    // ----- keyboard rows -------------------------------------------------

    pub fn row_of(&self) -> Row {
        let rows = rows_of(self.view);
        rows[self.row.min(rows.len() - 1)]
    }

    pub fn row_label(r: Row) -> &'static str {
        use Row::*;
        match r {
            SliceSel => "Slice",
            Start => "Start",
            End => "End",
            Cursor => "Cursor",
            Sens => "Sensitivity",
            MinLen => "Min length",
            Zoom => "Zoom",
            Merge => "Merge next",
            Delete => "Delete slice",
            PlayClip => "Play clip",
            Bank => "Bank",
            PadSel => "Pad",
            MapMode => "Pad press",
            Deal => "Deal pads",
            ChipSel => "Slice",
            AssignHere => "Put slice on pad",
            ClearPad => "Clear pad",
            ClearAll => "Clear all pads",
            ToneMode => "Mode",
            Reverse => "Reverse",
            Tune => "Tune",
            Gain => "Gain",
            Attack => "Attack",
            Decay => "Decay",
            Sustain => "Sustain",
            Release => "Release",
            Choke => "Choke group",
            Poly => "Polyphony",
            Notes => "Notes play",
            Base => "Lowest note",
            Stereo => "Stereo clips",
            ClipSel => "Clip",
            Source => "Record from",
            Record => "Record",
            SetSel => "Set",
            SaveSet => "Save set",
        }
    }

    pub fn slice_text(&self, i: usize) -> String {
        match self.set.slices.get(i) {
            Some(s) => format!("{} {}", i + 1, s.pitch.map_or("--".to_string(), note_name)),
            None => "none".into(),
        }
    }

    pub fn row_value(&self, r: Row) -> String {
        use Row::*;
        let ss = self.selected();
        match r {
            SliceSel | ChipSel => self.slice_text(self.sel),
            Start => ss.map_or("-".into(), |s| format!("{:.3} s", self.secs(s.start))),
            End => ss.map_or("-".into(), |s| format!("{:.3} s", self.secs(s.end))),
            Cursor => format!("{:.3} s", self.secs(self.cursor)),
            Sens => self.p_text(P::Sens),
            MinLen => self.p_text(P::MinLen),
            Zoom => format!("x{:.0}", self.zoom),
            Merge | Delete | PlayClip | AssignHere | ClearPad | ClearAll | SaveSet => "SELECT".into(),
            Bank => format!("{}/{}", self.bank + 1, self.banks()),
            PadSel => format!("{}", self.global_pad(self.pad_focus) + 1),
            MapMode => self.map_mode.name().into(),
            Deal => self.deal.name().into(),
            ToneMode => ss.map_or("-".into(), |s| s.tone.mode.name().into()),
            Reverse => ss.map_or("-".into(), |s| if s.tone.reverse { "ON".into() } else { "OFF".into() }),
            Tune => self.p_text(P::Tune),
            Gain => self.p_text(P::Gain),
            Attack => self.p_text(P::Attack),
            Decay => self.p_text(P::Decay),
            Sustain => self.p_text(P::Sustain),
            Release => self.p_text(P::Release),
            Choke => ss.map_or("-".into(), |s| if s.tone.choke == 0 { "NONE".into() } else { format!("{}", s.tone.choke) }),
            Poly => format!("{}", self.settings.poly),
            Notes => self.settings.note_mode.name().into(),
            Base => format!("{}", analysis::note_short(self.settings.base_note as f32)),
            Stereo => if self.settings.stereo { "STEREO".into() } else { "MONO MIX".into() },
            ClipSel => self.library.get(self.lib_sel).map_or("none".into(), |p| {
                // The menu row has one line: the file's name without its folder and extension, its tail kept when long.
                let stem = p.file_stem().map_or_else(|| self.lib_label(p), |n| n.to_string_lossy().into_owned());
                let n = stem.chars().count();
                if n > 40 { format!("...{}", stem.chars().skip(n - 37).collect::<String>()) } else { stem }
            }),
            Source => self.source_name(),
            Record => if self.recording() { "STOP".into() } else { "START".into() },
            SetSel => self.sets.get(self.set_sel).and_then(|p| p.file_stem()).map_or("none".into(), |n| n.to_string_lossy().into_owned()),
        }
    }

    fn row_adjust(&mut self, r: Row, d: i32, fine: bool) {
        use Row::*;
        let n = self.set.slices.len() as i32;
        let frames = |_: &SlicerApp| if fine { 1i64 } else { 48 };
        match r {
            SliceSel | ChipSel => {
                if n > 0 {
                    self.select((self.sel as i32 + d).rem_euclid(n) as usize);
                }
            }
            Start => self.nudge(Edge::Start, d as i64 * frames(self)),
            End => self.nudge(Edge::End, d as i64 * frames(self)),
            Cursor => {
                let step = if fine { 1 } else { (self.view_range().1 / 200).max(1) } as i64;
                self.cursor = (self.cursor as i64 + d as i64 * step).clamp(0, self.clip_len() as i64) as usize;
                if let Some(i) = self.set.slice_at(self.cursor) {
                    self.select(i);
                }
                self.push();
            }
            Sens => self.p_step(P::Sens, d, fine),
            MinLen => self.p_step(P::MinLen, d, fine),
            Zoom => self.set_zoom(if d > 0 { self.zoom * 2.0 } else { self.zoom / 2.0 }),
            Bank => self.bank = (self.bank as i32 + d).clamp(0, self.banks() as i32 - 1) as usize,
            PadSel => self.pad_focus = (self.pad_focus as i32 + d).rem_euclid(16) as usize,
            MapMode => {
                self.map_mode = self.map_mode.step(d);
                self.swap_from = None;
            }
            Deal => self.deal = if self.deal == Assign::Order { Assign::Pitch } else { Assign::Order },
            ToneMode => {
                if let Some(s) = self.selected() {
                    self.set_mode(s.tone.mode.step(d));
                }
            }
            Reverse => self.toggle_reverse(),
            Tune => self.p_step(P::Tune, d, fine),
            Gain => self.p_step(P::Gain, d, fine),
            Attack => self.p_step(P::Attack, d, fine),
            Decay => self.p_step(P::Decay, d, fine),
            Sustain => self.p_step(P::Sustain, d, fine),
            Release => self.p_step(P::Release, d, fine),
            Choke => self.step_choke(d),
            Poly => self.step_poly(d),
            Notes => self.set_note_mode(self.settings.note_mode.step(d)),
            Base => self.step_base(d),
            Stereo => self.toggle_stereo(),
            ClipSel => {
                if !self.library.is_empty() {
                    self.lib_sel = (self.lib_sel as i32 + d).rem_euclid(self.library.len() as i32) as usize;
                }
            }
            Source => self.step_source(d),
            SetSel => {
                if !self.sets.is_empty() {
                    self.set_sel = (self.set_sel as i32 + d).rem_euclid(self.sets.len() as i32) as usize;
                }
            }
            Merge | Delete | PlayClip | AssignHere | ClearPad | ClearAll | Record | SaveSet => {}
        }
    }

    fn row_activate(&mut self, r: Row) {
        use Row::*;
        match r {
            SliceSel | Start | End | ChipSel => self.audition(true),
            Cursor => self.split_here(),
            Sens | MinLen => self.detect(),
            Zoom => {
                self.set_zoom(1.0);
                self.set_scroll(0.0);
            }
            Merge => self.merge_next(),
            Delete => self.delete_slice(),
            PlayClip => self.play_clip(true),
            Deal => self.deal_now(self.deal),
            AssignHere => {
                let g = self.global_pad(self.pad_focus);
                if self.sel < self.set.slices.len() {
                    self.set.assign_pad(g, self.sel);
                    self.edited();
                    self.flash(format!("Pad {} plays slice {}", g + 1, self.sel + 1));
                }
            }
            ClearPad => {
                let g = self.global_pad(self.pad_focus);
                self.set.clear_pad(g);
                self.edited();
            }
            ClearAll => {
                self.set.pads = vec![None; PADS];
                self.set.assign = Assign::Manual;
                self.edited();
                self.flash("All pads cleared");
            }
            Reverse => self.toggle_reverse(),
            ClipSel => {
                if let Some(p) = self.library.get(self.lib_sel).cloned() {
                    self.load_path(&p);
                } else {
                    self.flash("No audio found in samples/ or media/");
                }
            }
            Record => self.toggle_record(),
            SetSel => {
                if let Some(p) = self.sets.get(self.set_sel).cloned() {
                    self.load_set(&p);
                } else {
                    self.flash("No saved sets yet");
                }
            }
            SaveSet => match self.save_set() {
                Ok(p) => self.flash(format!("Saved {}", p.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned()))),
                Err(e) => self.flash(e),
            },
            _ => {}
        }
    }

    fn hint_for(&self) -> String {
        let l = "\u{25C0}\u{25B6}";
        let u = "\u{25B2}\u{25BC}";
        match self.view {
            View::Slice => format!("{l} VALUE \u{B7} {u} ROW \u{B7} SELECT DO \u{B7} PADS PLAY \u{B7} L1 FINE \u{B7} R1 VIEW"),
            View::Pads => format!("PAD {} \u{B7} {l} VALUE \u{B7} {u} ROW \u{B7} SELECT DO \u{B7} L1+PAD PICK \u{B7} R1 VIEW", self.map_mode.name()),
            View::Tone => format!("{l} VALUE \u{B7} {u} ROW \u{B7} L1 FINE \u{B7} PADS PLAY \u{B7} R1 VIEW"),
            View::File => format!("{l} CHOOSE \u{B7} {u} ROW \u{B7} SELECT DO \u{B7} R1 VIEW"),
        }
    }

    pub fn set_view(&mut self, v: View) {
        if v != self.view {
            self.release_all();
            self.view = v;
            self.row = 0;
            self.swap_from = None;
            if v == View::File {
                self.refresh_library();
            }
        }
    }

    // ----- frame ---------------------------------------------------------

    pub fn frame(&mut self) -> SeqExtra {
        let items = self.build();
        SeqExtra { items, w: ui::W, h: ui::H }
    }

    pub fn pointer(&mut self, x: f32, y: f32) {
        if self.ui.hot.is_empty() {
            self.build();
        }
        self.pointer_event(x, y);
    }

    fn handle(&mut self, input: &Input) {
        if input.shoulder_press[1] {
            let d = if input.shoulders[0] { -1 } else { 1 };
            self.set_view(self.view.step(d));
        }
        let fine = input.shoulders[0];
        let (dx, dy) = (input.nav_x.signum(), input.navigation_steps.signum());
        let rows = rows_of(self.view);
        if dy != 0 {
            self.row = (self.row as i32 + dy).rem_euclid(rows.len() as i32) as usize;
        }
        if dx != 0 {
            let r = self.row_of();
            self.row_adjust(r, dx, fine);
        }
        let go = input.knob1_press || input.nav_select;
        if go {
            let r = self.row_of();
            self.row_activate(r);
        }
        for i in 0..16 {
            if input.grid[i] && !self.prev_pads[i] {
                let p = input.pad_pressure[i];
                let vel = if p > 0.0 { p.clamp(0.0, 1.0) } else { 0.8 };
                self.pad_press(i, (0.4 + 0.6 * vel).min(1.0), input.shoulders[0]);
            } else if !input.grid[i] && self.prev_pads[i] {
                self.pad_release(i);
            }
        }
        self.prev_pads = input.grid;
    }

    pub fn led_overlay(&self) -> [PadColor; 16] {
        let mut out = [PadColor::Off; 16];
        for (i, o) in out.iter_mut().enumerate() {
            let g = self.global_pad(i);
            *o = match self.set.pads.get(g).copied().flatten() {
                None => PadColor::Off,
                Some(s) if self.pad_down[i].is_some() => {
                    let _ = s;
                    PadColor::Red
                }
                Some(s) if s == self.sel => PadColor::Yellow,
                Some(_) => PadColor::Blue,
            };
        }
        out
    }
}

fn scan(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 8 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')) {
            continue;
        }
        if p.is_dir() {
            scan(&p, out, depth + 1);
        } else if crate::apps::collection::decode::supported(&p) {
            out.push(p);
        }
    }
}

/// Decodes any supported file to mono at 48 kHz (a stereo file is mixed down).
pub fn read_audio(path: &Path) -> Result<Vec<f32>, String> {
    read_audio_stereo(path).map(|(mono, _)| mono)
}

/// Decodes any supported file at 48 kHz: the mono mix the slices are cut on, and the left and right
/// channels when the file really is stereo (identical channels count as mono).
pub fn read_audio_stereo(path: &Path) -> Result<(Vec<f32>, Option<(Vec<f32>, Vec<f32>)>), String> {
    let clip = crate::apps::collection::decode::load(path)?;
    let len = clip.samples.len();
    if len == 0 {
        return Err("The file has no audio".into());
    }
    let n = (len as f64 * 48_000.0 / clip.rate as f64) as usize;
    if n > MAX_CLIP_SECS * 48_000 {
        return Err(format!("Choose audio no longer than {MAX_CLIP_SECS} seconds"));
    }
    let (l, r): (Vec<f32>, Vec<f32>) = (0..len).map(|i| { let f = clip.samples.at(i); (f[0], f[1]) }).unzip();
    Ok(split_channels(&l, &r, clip.rate as f64))
}

/// Resamples two channels to 48 kHz and returns their mono mix, plus the channels when they differ.
pub fn split_channels(l: &[f32], r: &[f32], rate: f64) -> (Vec<f32>, Option<(Vec<f32>, Vec<f32>)>) {
    let same = l.iter().zip(r).all(|(a, b)| (a - b).abs() < 1e-6);
    let lo = resample_48k(l, rate);
    if same {
        return (lo, None);
    }
    let ro = resample_48k(r, rate);
    let mono = lo.iter().zip(&ro).map(|(a, b)| 0.5 * (a + b)).collect();
    (mono, Some((lo, ro)))
}

/// Band-limited resampling to 48 kHz: a Hann-windowed sinc whose cutoff is the lower of the two Nyquists,
/// so a 96 kHz or 192 kHz file does not alias and an 8 to 44.1 kHz one is not imaged.
pub fn resample_48k(x: &[f32], rate: f64) -> Vec<f32> {
    if (rate - 48_000.0).abs() < 0.5 || x.is_empty() {
        return x.to_vec();
    }
    let ratio = rate / 48_000.0;
    let n = (x.len() as f64 / ratio) as usize;
    let scale = ratio.max(1.0);
    let half = (12.0 * scale).ceil() as isize;
    let last = x.len() as isize - 1;
    (0..n)
        .map(|i| {
            let pos = i as f64 * ratio;
            let c = pos.floor() as isize;
            let mut acc = 0.0f64;
            let mut norm = 0.0f64;
            for j in (c - half + 1)..=(c + half) {
                let d = (j as f64 - pos) / scale;
                let w = 0.5 + 0.5 * (std::f64::consts::PI * (j as f64 - pos) / (half as f64 + 1.0)).cos();
                let k = if d.abs() < 1e-9 { 1.0 } else { (std::f64::consts::PI * d).sin() / (std::f64::consts::PI * d) } * w;
                acc += x[j.clamp(0, last) as usize] as f64 * k;
                norm += k;
            }
            (acc / norm.max(1e-9)) as f32
        })
        .collect()
}

impl App for SlicerApp {
    fn instance_params(&self) -> Vec<crate::app::Param> {
        let s = &self.settings;
        vec![
            crate::app::Param { label: "Sensitivity".into(), value: self.p_text(P::Sens), norm: Some(self.p_norm(P::Sens)) },
            crate::app::Param { label: "Minimum length".into(), value: self.p_text(P::MinLen), norm: Some(self.p_norm(P::MinLen)) },
            crate::app::Param { label: "Polyphony".into(), value: s.poly.to_string(), norm: Some((s.poly as f32 - 1.0) / (engine::VOICES as f32 - 1.0)) },
            crate::app::Param { label: "Lowest note".into(), value: s.base_note.to_string(), norm: Some(s.base_note as f32 / 100.0) },
        ]
    }
    fn restore_params(&mut self, saved: &[crate::app::Param]) {
        for p in saved {
            let Some(n) = p.norm.filter(|n| n.is_finite()).map(|n| n.clamp(0.0, 1.0)) else { continue };
            match p.label.as_str() {
                "Sensitivity" => {
                    let (lo, hi) = self.p_range(P::Sens);
                    self.settings.sensitivity = lo + n * (hi - lo);
                }
                "Minimum length" => {
                    let (lo, hi) = self.p_range(P::MinLen);
                    self.settings.min_len_ms = (lo + n * (hi - lo)).round();
                }
                "Polyphony" => self.settings.poly = (1.0 + n * (engine::VOICES as f32 - 1.0)).round() as usize,
                "Lowest note" => self.settings.base_note = (n * 100.0).round() as u8,
                _ => {}
            }
        }
        self.edited();
    }
    fn needs_background_audio(&self) -> bool {
        self.sh.active.load(Relaxed) > 0 || self.recording()
    }
    fn play_surface(&self) -> bool {
        true
    }
    fn owns_shoulders(&self) -> bool {
        true
    }
    fn hint(&self) -> String {
        self.hint_for()
    }
    fn on_exit(&mut self) {
        self.release_all();
    }
    fn on_performance_blur(&mut self) {
        self.release_all();
    }
    fn grid_mode_label(&self) -> Option<&'static str> {
        Some(if self.view == View::Pads { self.map_mode.name() } else { "PLAY" })
    }
    fn toggle_grid_mode(&mut self) {
        self.release_all();
        if self.view != View::Pads {
            self.set_view(View::Pads);
        }
        self.map_mode = self.map_mode.step(1);
        self.swap_from = None;
    }
    fn grid_led_overlay(&self) -> [PadColor; 16] {
        self.led_overlay()
    }
    fn running(&self) -> Option<bool> {
        None
    }
    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        self.pointer(x, y);
    }
    fn slint_extra(&mut self) -> SlintExtra {
        SlintExtra::Seq(self.frame())
    }
    fn controller_settings(&self) -> Option<Vec<Setting>> {
        Some(rows_of(self.view).iter().map(|r| Setting { label: Self::row_label(*r).into(), value: self.row_value(*r) }).collect())
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        let mut v = vec![("View".to_string(), self.view.name().to_string(), false)];
        v.extend(rows_of(self.view).iter().map(|r| (Self::row_label(*r).to_string(), self.row_value(*r), false)));
        v
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        let rows = rows_of(self.view);
        if let Some(r) = rows.get(index).copied() {
            self.row_adjust(r, delta.signum(), false);
        }
    }
    fn controller_adjust(&mut self, index: usize, delta: i32) {
        self.adjust_setting(index, delta);
    }
    fn background_tick(&mut self) {
        self.poll_job();
        self.collect_recording();
        self.sh.reap();
    }
    fn tick(&mut self, input: &Input) {
        if self.msg.1 > 0 {
            self.msg.1 -= 1;
        }
        self.background_tick();
        self.handle(input);
    }
    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        self.engine.take().map(|e| Box::new(e) as Box<dyn AudioProcessor>)
    }
    fn draw(&mut self, fb: &mut FrameBuffer) {
        Rectangle::new(Point::new(0, 0), Size::new(WIDTH as u32, HEIGHT as u32)).into_styled(PrimitiveStyle::with_fill(BG)).draw(fb).ok();
        Text::new(NAME, Point::new(16, 30), MonoTextStyle::new(&SPLEEN_16X32, INKC)).draw(fb).ok();
        let ink = MonoTextStyle::new(&SPLEEN_6X12, INKC);
        let dim = MonoTextStyle::new(&SPLEEN_6X12, DIM);
        let name = self.clip_ref.as_ref().map_or("no clip".to_string(), |c| c.name.clone());
        let lines = [
            format!("View {}   Clip {}   {} slices", self.view.name(), name, self.set.slices.len()),
            format!("Slice {}   {} voices   Notes {}", self.slice_text(self.sel), self.sh.active.load(Relaxed), self.settings.note_mode.name()),
        ];
        for (i, l) in lines.iter().enumerate() {
            Text::new(l, Point::new(16, 60 + i as i32 * 16), ink).draw(fb).ok();
        }
        Text::new(&self.hint_for(), Point::new(16, 340), dim).draw(fb).ok();
    }
}

/// A Slicer holding a synthetic five-note clip, already cut and dealt onto the pads. Used by the
/// display render (`examples/slint_common/display_preview.rs`) to show a loaded screen.
pub fn demo(notes: Option<Arc<NoteBus>>, modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Option<Arc<AudioBus>>) -> SlicerApp {
    let mut app = SlicerApp::new(notes, modbus, mixer, bus, Paths { libs: Vec::new(), saves: None });
    let sr = 48_000.0f32;
    let mut data = vec![0.0f32; (2.4 * sr) as usize];
    for (k, (midi, start)) in [(60.0f32, 0.30f32), (64.0, 0.70), (67.0, 1.10), (72.0, 1.50), (55.0, 1.90)].iter().enumerate() {
        let (a, f) = ((start * sr) as usize, 440.0 * 2f32.powf((midi - 69.0) / 12.0));
        for i in 0..(0.3 * sr) as usize {
            let t = i as f32 / sr;
            let env = (t * 200.0).min(1.0) * (-t * 4.0).exp();
            let ph = std::f32::consts::TAU * f * t;
            data[a + i] = (ph.sin() + 0.4 * (2.0 * ph).sin()) * 0.4 * env * (1.0 + 0.1 * k as f32);
        }
    }
    let track = analysis::pitch_track(&data);
    let found = analysis::analyse_with(&data, &analysis::Params { sensitivity: 0.5, min_len_ms: 60.0 }, &track);
    app.clip_ref = Some(ClipRef { path: String::new(), name: "Demo melody".into(), frames: data.len(), digest: 0 });
    app.install_clip(data, Some(track));
    app.set.set_detected(&found);
    app.edited();
    app
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let sd = crate::apps::sd_browser::sd_root().join("samples");
    let media = std::env::var_os("PORTAMAX_MEDIA_DIR").map(PathBuf::from).unwrap_or_else(|| root.join("media"));
    let paths = Paths { libs: vec![sd, root.join("samples"), media], saves: (!cfg!(test)).then(|| root.join(format!("saves/{}", crate::util::instance::save_key("slicer")))) };
    Box::new(SlicerApp::new(ctx.try_get(), ctx.get(), ctx.get(), ctx.try_get(), paths))
}

#[cfg(test)]
mod tests;
