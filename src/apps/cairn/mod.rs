//! Cairn: a studio for beginners. Make a loop in one tap, stack it into a song, mix it, export it.
//!
//! Six tracks (BEAT, PERC, BASS, CHORD, LEAD, PLUCK), six scenes, one row of song blocks. Everything melodic is stored
//! as scale degrees of the key chosen on SETUP, so a wrong note is impossible; IDEA writes a new part for a track in
//! the key and the feel; REC with the keys plays a part in over the loop (snapped to the sixteenth, adding to what is
//! there); BUILD A SONG turns the loop into intro, verse, chorus, break and outro with fills, a riser and a drop; MIX has
//! faders and three macros (space, grit, sweep); EXPORT renders the song to a WAV on the card.
//!
//! The sound is reused: the Analog Drums voices (BEAT, PERC), the Acid Lab bass (BASS), a small poly built from Acid
//! Lab's oscillator and ladder filter (CHORD, LEAD, PLUCK), the shared room. The clock is the app's own transport (the
//! same `Transport` the drum machines use), so tempo and Follow work as everywhere. See docs/CAIRN.md.
//!
//! Screen: one list of cells in the shared DAW panel (`ui.rs`, `views.rs`); Rust decides what a touch means.

#![allow(dead_code)]

pub mod engine;
pub mod files;
pub mod ideas;
pub mod model;
pub mod snap;
mod snap_views;
pub mod ui;
mod views;

#[cfg(test)]
pub(crate) mod tests;
#[cfg(test)]
mod snap_tests;

use crate::app::{App, DawExtra, Input, RowShape, SlintExtra};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::clock::{Clock, Snap, Transport};
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::led_output::PadColor;
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::spleen_fonts::{SPLEEN_16X32, SPLEEN_6X12};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use embedded_graphics::text::Text;
use engine::*;
use ideas::*;
use model::*;
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};
use ui::*;

pub const NAME: &str = "Cairn";
pub const ID: &str = "cairn";
const MAX_UNDO: usize = 64;

const BG: Rgb565 = Rgb565::new(2, 4, 4);
const INKC: Rgb565 = Rgb565::new(28, 56, 28);
const DIM: Rgb565 = Rgb565::new(12, 24, 16);

/// Where exports are written: the SD card's `exports` folder.
pub fn export_dir() -> PathBuf {
    crate::apps::sd_browser::sd_root().join("exports")
}

/// The short tips of the coach: the view they belong to, and the words. Each shows once, for a few seconds.
pub const TIPS: [(View, &str); 10] = [
    (View::Loop, "TAP PLAY. YOU ALREADY HAVE A LOOP."),
    (View::Loop, "TAP A SQUARE TO ADD OR TAKE AWAY A NOTE."),
    (View::Loop, "IDEA MAKES A NEW PART IN YOUR KEY. TAP IT AGAIN FOR ANOTHER."),
    (View::Loop, "HIT REC, THEN PLAY THE KEYS: IT SNAPS TO THE BEAT."),
    (View::Loop, "TAP THE SELECTED TRACK AGAIN TO MUTE IT."),
    (View::Song, "BUILD A SONG TURNS THIS LOOP INTO A WHOLE SONG."),
    (View::Song, "TAP A BLOCK, THEN MOVE IT, REPEAT IT OR COPY IT."),
    (View::Mix, "DRAG A FADER. SPACE, GRIT AND SWEEP CHANGE THE WHOLE MIX."),
    (View::Setup, "PICK A KEY AND A FEEL. NOTHING YOU PLAY CAN BE WRONG."),
    (View::File, "START FROM A STARTER. SAVE A SLOT. EXPORT A WAV."),
];
const TIP_TICKS: u32 = 420;

#[derive(Clone, Copy, Debug)]
struct Drag {
    id: Id,
    r: R,
}

/// What the audio thread is given.
pub struct Wiring {
    pub sh: Arc<Shared>,
    pub clock: Arc<Transport>,
    pub mix_level: Arc<crate::util::AtomicF32>,
    pub ext_mix_level: Arc<crate::util::AtomicF32>,
    pub bus_mix: Arc<Mutex<Vec<f32>>>,
}

pub struct CairnApp {
    pub p: Project,
    pub sh: Arc<Shared>,
    pub transport: Arc<Transport>,
    wiring: Option<Wiring>,
    undo: Vec<Project>,
    redo: Vec<Project>,
    gest: bool,
    pub view: View,
    pub track: usize,
    pub page: usize,
    pub row_off: [i32; TRACKS],
    pub rec: bool,
    rec_snapped: bool,
    pub sel_block: usize,
    blk_page: usize,
    pub slot: usize,
    pub slot_names: [Option<String>; files::SLOTS],
    dir: PathBuf,
    pub export_dir: PathBuf,
    export_job: Arc<Mutex<Option<Result<files::Exported, String>>>>,
    exporting: bool,
    pub last_export: String,
    pub status: String,
    status_age: u32,
    pub coach_on: bool,
    coach_seen: u32,
    coach_now: Option<(usize, u32)>,
    played: bool,
    pub widgets: Vec<Wid>,
    drag: Option<Drag>,
    /// Which screen the panel is drawn for: ROVE (800x480, touch) or SNAP (320x240, keys only, never run on the device).
    pub layout: Layout,
    /// What the SNAP layout remembers (see `snap.rs`).
    pub snap: snap::SnapState,
    down: bool,
    paint: Option<bool>,
    last_cell: Option<(u8, u8)>,
    cur_lane: usize,
    key_flash: [u8; 8],
    pad_flash: [u8; 4],
    prev_pads: [bool; 16],
    prev_midi: [bool; 128],
    dirty: bool,
    since_save: u32,
    clear_armed: u32,
    new_armed: u32,
    frames: u32,
}

impl CairnApp {
    pub fn new(clock: Arc<Clock>, modbus: Arc<ModBus>, audio_bus: Arc<AudioBus>, mixer_bus: Arc<MixerBus>) -> CairnApp {
        let sh = Arc::new(Shared::new());
        let (mix_level, ext_mix_level) = mixer_bus.register(NAME, &modbus);
        let bus_mix = audio_bus.register(NAME);
        bus_mix.lock().unwrap().reserve(16_384);
        let transport = Arc::new(Transport::new(clock));
        let wiring = Wiring { sh: Arc::clone(&sh), clock: Arc::clone(&transport), mix_level, ext_mix_level, bus_mix };
        // A fresh project is never empty: the first starter, already a loop, so one tap on PLAY is music.
        let mut p = Project::default();
        apply_starter(&mut p, 0);
        let mut app = CairnApp {
            p,
            sh,
            transport,
            wiring: Some(wiring),
            undo: Vec::new(),
            redo: Vec::new(),
            gest: false,
            view: View::Loop,
            track: 0,
            page: 0,
            row_off: [0; TRACKS],
            rec: false,
            rec_snapped: false,
            sel_block: 0,
            blk_page: 0,
            slot: 1,
            slot_names: Default::default(),
            dir: files::dir_for(&crate::util::instance::save_key(ID)),
            export_dir: export_dir(),
            export_job: Arc::new(Mutex::new(None)),
            exporting: false,
            last_export: String::new(),
            status: String::new(),
            status_age: 0,
            coach_on: true,
            coach_seen: 0,
            coach_now: None,
            played: false,
            widgets: Vec::new(),
            drag: None,
            layout: ROVE,
            snap: snap::SnapState::default(),
            down: false,
            paint: None,
            last_cell: None,
            cur_lane: 0,
            key_flash: [0; 8],
            pad_flash: [0; 4],
            prev_pads: [false; 16],
            prev_midi: [false; 128],
            dirty: false,
            since_save: 0,
            clear_armed: 0,
            new_armed: 0,
            frames: 0,
        };
        app.row_off = [0; TRACKS];
        for t in 0..TRACKS {
            app.fit_window(t);
        }
        app.sync();
        app.transport.set_bpm(app.p.bpm);
        app.refresh_slots();
        app
    }

    // ------------------------------------------------------------------ state

    pub fn say(&mut self, s: impl Into<String>) {
        self.status = s.into();
        self.status_age = 0;
    }

    /// Publishes the project to the audio thread.
    pub fn sync(&mut self) {
        self.sh.publish(&self.p);
    }

    fn mark(&mut self) {
        self.dirty = true;
    }

    /// One undo step per gesture: the first edit of a gesture keeps the project as it was.
    fn edit(&mut self, f: impl FnOnce(&mut Project)) {
        if !self.gest {
            self.undo.push(self.p.clone());
            if self.undo.len() > MAX_UNDO {
                self.undo.remove(0);
            }
            self.redo.clear();
            self.gest = true;
        }
        f(&mut self.p);
        self.sync();
        self.mark();
    }

    /// A new gesture starts: the next edit makes a new undo step.
    fn gesture(&mut self) {
        self.gest = false;
    }

    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo.pop() else { return false };
        self.redo.push(std::mem::replace(&mut self.p, prev));
        self.after_swap();
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else { return false };
        self.undo.push(std::mem::replace(&mut self.p, next));
        self.after_swap();
        true
    }

    fn after_swap(&mut self) {
        self.p.sanitise();
        self.sel_block = self.sel_block.min(self.p.blocks.len().saturating_sub(1));
        self.page = self.page.min(self.p.bars as usize - 1);
        self.transport.set_bpm(self.p.bpm);
        self.sync();
        self.mark();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Puts the four visible rows (and the keys) where this track's notes are.
    pub fn fit_window(&mut self, t: usize) {
        if is_drum(t) {
            return;
        }
        let clip = self.p.clip(self.p.scene as usize, t);
        let degs: Vec<i32> = clip.cells.iter().take(self.p.steps()).flat_map(|c| c.degrees()).collect();
        // the four-row window that holds the most notes (the lowest of equals, so a bass line shows its root)
        self.row_off[t] = match (degs.iter().min(), degs.iter().max()) {
            (Some(lo), Some(hi)) => (*lo - 3..=*hi)
                .max_by_key(|off| (degs.iter().filter(|d| **d >= *off && **d < *off + 4).count(), -*off))
                .unwrap_or(0)
                .max(DEG_MIN),
            _ => 0,
        };
    }

    fn default_len(track: usize) -> u8 {
        [1, 1, 2, 4, 1, 1][track.min(TRACKS - 1)]
    }

    fn refresh_slots(&mut self) {
        for s in 0..files::SLOTS {
            self.slot_names[s] = files::slot_name(&self.dir, s);
        }
    }

    // ------------------------------------------------------------------ doing things

    pub fn play_toggle(&mut self) {
        self.transport.toggle();
        self.played = true;
    }

    pub fn set_tempo(&mut self, bpm: f32) {
        self.p.bpm = bpm.clamp(40.0, 220.0);
        self.transport.set_bpm(self.p.bpm);
        self.mark();
    }

    /// A new idea for the selected track, in the key and the feel. A stopped transport starts so it is heard.
    pub fn new_idea(&mut self) {
        let t = self.track;
        let scene = self.p.scene as usize;
        self.edit(|p| {
            let n = p.seed;
            p.seed = p.seed.wrapping_add(1);
            let ctx = Ctx::of(p);
            *p.clip_mut(scene, t) = idea(t, &ctx, n);
        });
        self.fit_window(t);
        if !self.running() {
            self.transport.start();
        }
        self.say(format!("NEW {} IDEA", TRACK_NAMES[t]));
    }

    pub fn clear_track(&mut self) {
        let (t, scene) = (self.track, self.p.scene as usize);
        if self.p.clip(scene, t).is_empty() {
            self.say(format!("{} IS ALREADY EMPTY", TRACK_NAMES[t]));
        } else {
            self.edit(|p| *p.clip_mut(scene, t) = Clip::default());
            self.say(format!("{} CLEARED. UNDO BRINGS IT BACK", TRACK_NAMES[t]));
        }
    }

    fn select_track(&mut self, t: usize) {
        self.track = t.min(TRACKS - 1);
        self.fit_window(self.track);
        self.cur_lane = self.cur_lane.min(LANES - 1);
    }

    /// Adds, removes or paints one grid cell. `paint` is the state a drag paints; `None` toggles. Returns the state set.
    pub fn press_cell(&mut self, row: usize, col: usize, paint: Option<bool>) -> Option<bool> {
        let (t, scene) = (self.track, self.p.scene as usize);
        let step = self.page * views::PAGE + col;
        if step >= self.p.steps() {
            return None;
        }
        if is_drum(t) {
            let on_now = self.p.clip(scene, t).cells[step].lanes() >> row & 1 == 1;
            let want = paint.unwrap_or(!on_now);
            if want != on_now {
                self.edit(|p| {
                    p.clip_mut(scene, t).cells[step].toggle_lane(row, 95);
                });
            }
            if want && !on_now {
                self.sh.hit(t, row as u8, 100);
            }
            Some(want)
        } else {
            let deg = self.row_degree(row);
            let covered = views::covering(self.p.clip(scene, t), step, deg);
            let want = paint.unwrap_or(covered.is_none());
            if want && covered.is_none() {
                let len = Self::default_len(t);
                self.edit(|p| {
                    p.clip_mut(scene, t).cells[step].add_degree(deg, len);
                });
                self.sh.hit(t, (deg + DEG_BIAS + 1) as u8, 100);
            } else if !want {
                if let Some(s) = covered {
                    self.edit(|p| p.clip_mut(scene, t).cells[s].remove_degree(deg));
                }
            }
            Some(want)
        }
    }

    /// Plays key `i` of the melodic row now, and into the loop when recording.
    pub fn play_key(&mut self, i: usize) {
        let t = self.track;
        if is_drum(t) {
            return;
        }
        let deg = (self.row_off[t] + i as i32).min(DEG_MAX);
        self.sh.hit(t, (deg + DEG_BIAS + 1).clamp(1, 255) as u8, 100);
        self.key_flash[i.min(7)] = 8;
        if self.rec && self.running() {
            self.record_at_now(t, deg, 0);
        }
    }

    /// Plays drum lane `lane` now, and into the loop when recording.
    pub fn play_pad(&mut self, lane: usize) {
        let t = self.track;
        if !is_drum(t) {
            return;
        }
        self.sh.hit(t, lane as u8, 105);
        self.pad_flash[lane.min(3)] = 8;
        if self.rec && self.running() {
            self.record_at_now(t, 0, lane);
        }
    }

    /// The step number nearest the wall-clock beat: the quantised place a played note lands on.
    pub fn quantise(beat: f64) -> u64 {
        (beat * 4.0).round().max(0.0) as u64
    }

    fn record_at_now(&mut self, track: usize, deg: i32, lane: usize) {
        let beat = self.transport.active().beat_now();
        self.record_at(track, deg, lane, Self::quantise(beat));
    }

    /// Writes a played note at transport step `abs` (snapped to the sixteenth). Overdub: what is there stays.
    /// One undo step per take.
    pub fn record_at(&mut self, track: usize, deg: i32, lane: usize, abs: u64) {
        let loc = locate(&self.sh, abs);
        if !self.rec_snapped {
            self.undo.push(self.p.clone());
            if self.undo.len() > MAX_UNDO {
                self.undo.remove(0);
            }
            self.redo.clear();
            self.rec_snapped = true;
        }
        let len = Self::default_len(track);
        let cell = &mut self.p.clip_mut(loc.scene, track).cells[loc.pos];
        if is_drum(track) {
            if cell.lanes() >> lane & 1 == 0 {
                cell.toggle_lane(lane, 100);
            }
        } else {
            cell.add_degree(deg, len);
        }
        self.sh.set_cell(loc.scene, track, loc.pos, *cell);
        self.mark();
    }

    /// A MIDI note snapped to the key: the degree of this track's scale nearest to it.
    pub fn degree_for_midi(&self, track: usize, midi: i32) -> i32 {
        let mut best = (i32::MAX, 0);
        for d in DEG_MIN..=DEG_MAX {
            let dist = (midi_of(track, self.p.root, self.p.scale, d) - midi).abs();
            if dist < best.0 {
                best = (dist, d);
            }
        }
        best.1
    }

    pub fn toggle_rec(&mut self) {
        self.rec = !self.rec;
        self.rec_snapped = false;
        if self.rec {
            if !self.running() {
                self.transport.start();
            }
            self.say("RECORDING: PLAY THE KEYS. THEY SNAP TO THE BEAT");
        } else {
            self.say("RECORD OFF");
        }
    }

    pub fn press(&mut self, id: Id) {
        self.gesture();
        match id {
            Id::Play => self.play_toggle(),
            Id::Rec => self.toggle_rec(),
            Id::Undo => {
                if self.undo() {
                    self.say("UNDONE");
                }
            }
            Id::Redo => {
                if self.redo() {
                    self.say("DONE AGAIN");
                }
            }
            Id::TempoDown => self.set_tempo(self.p.bpm - 1.0),
            Id::TempoUp => self.set_tempo(self.p.bpm + 1.0),
            Id::Tab(v) => self.set_view(v),
            Id::Track(i) => {
                let i = i as usize;
                if i == self.track {
                    self.edit(|p| p.mute[i] = !p.mute[i]);
                    let m = self.p.mute[i];
                    self.say(format!("{} {}", TRACK_NAMES[i], if m { "MUTED" } else { "BACK ON" }));
                } else {
                    self.select_track(i);
                }
            }
            Id::Idea => self.new_idea(),
            Id::Bar => self.page = (self.page + 1) % self.p.bars as usize,
            Id::Up => self.row_off[self.track] = (self.row_off[self.track] + 1).min(DEG_MAX - 8),
            Id::Down => self.row_off[self.track] = (self.row_off[self.track] - 1).max(DEG_MIN),
            Id::OctUp => self.row_off[self.track] = (self.row_off[self.track] + scale_len(self.p.scale)).min(DEG_MAX - 8),
            Id::OctDown => self.row_off[self.track] = (self.row_off[self.track] - scale_len(self.p.scale)).max(DEG_MIN),
            Id::Clear => self.clear_track(),
            Id::Sound => {
                let t = self.track;
                if is_drum(t) {
                    self.edit(|p| p.kit = (p.kit + 1) % 6);
                    self.say(format!("DRUM KIT: {}", crate::apps::analog_drums::kits::Kit::from_index(self.p.kit as usize).name().to_uppercase()));
                    self.sh.hit(t, 0, 105);
                } else {
                    self.edit(|p| p.sounds[t] = (p.sounds[t] + 1) % SOUND_COUNT as u8);
                    self.say(format!("{} SOUND: {}", TRACK_NAMES[t], sound_name(t, self.p.sounds[t])));
                    let deg = self.row_off[t];
                    self.sh.hit(t, (deg + DEG_BIAS + 1) as u8, 100);
                }
            }
            Id::Cell(r, c) => {
                self.press_cell(r as usize, c as usize, None);
            }
            Id::Key(i) => self.play_key(i as usize),
            Id::Pad(l) => self.play_pad(l as usize),
            Id::Build => {
                self.edit(|p| {
                    build_song(p);
                });
                self.sel_block = 0;
                self.blk_page = 0;
                self.say("SONG BUILT. PRESS PLAY. TAP A BLOCK TO CHANGE IT");
                if !self.running() {
                    self.transport.start();
                }
            }
            Id::SongMode => {
                let to = !self.p.song_mode;
                if to && self.p.blocks.is_empty() {
                    self.say("BUILD A SONG FIRST, OR ADD BLOCKS");
                } else {
                    self.edit(|p| p.song_mode = to);
                    self.say(if to { "PLAYING THE SONG" } else { "PLAYING THE LOOP" });
                }
            }
            Id::Scene(s) => {
                self.edit(|p| p.scene = s);
                for t in 0..TRACKS {
                    self.fit_window(t);
                }
                self.say(format!("EDITING SCENE {}. LOOP SHOWS IT", SCENE_LETTERS[s as usize]));
            }
            Id::Tile(i) => self.sel_block = i as usize,
            Id::PagePrev => self.blk_page = self.blk_page.saturating_sub(1),
            Id::PageNext => self.blk_page += 1,
            Id::AddBlock => {
                let scene = self.p.scene;
                self.edit(|p| p.blocks.push(Block::new(scene, 2)));
                self.sel_block = self.p.blocks.len() - 1;
                self.blk_page = self.sel_block / 6;
            }
            Id::MoveL | Id::MoveR => {
                let i = self.sel_block;
                let j = if id == Id::MoveL { i.wrapping_sub(1) } else { i + 1 };
                if i < self.p.blocks.len() && j < self.p.blocks.len() {
                    self.edit(|p| p.blocks.swap(i, j));
                    self.sel_block = j;
                    self.blk_page = j / 6;
                }
            }
            Id::RepDown | Id::RepUp => {
                let i = self.sel_block;
                if i < self.p.blocks.len() {
                    let d = if id == Id::RepUp { 1i32 } else { -1 };
                    self.edit(|p| p.blocks[i].repeats = (p.blocks[i].repeats as i32 + d).clamp(1, 8) as u8);
                }
            }
            Id::Dup => {
                let i = self.sel_block;
                if i < self.p.blocks.len() && self.p.blocks.len() < MAX_BLOCKS {
                    self.edit(|p| {
                        let b = p.blocks[i];
                        p.blocks.insert(i + 1, b);
                    });
                    self.sel_block = i + 1;
                    self.blk_page = (i + 1) / 6;
                } else if i < self.p.blocks.len() {
                    self.say("THE SONG IS FULL");
                }
            }
            Id::Del => {
                let i = self.sel_block;
                if i < self.p.blocks.len() {
                    self.edit(|p| {
                        p.blocks.remove(i);
                        if p.blocks.is_empty() {
                            p.song_mode = false;
                        }
                    });
                    self.sel_block = self.sel_block.min(self.p.blocks.len().saturating_sub(1));
                    self.blk_page = self.sel_block / 6;
                    self.say("BLOCK DELETED. UNDO BRINGS IT BACK");
                }
            }
            Id::BlockScene => {
                let i = self.sel_block;
                if i < self.p.blocks.len() {
                    self.edit(|p| p.blocks[i].scene = (p.blocks[i].scene + 1) % SCENES as u8);
                }
            }
            Id::BlockLabel => {
                let i = self.sel_block;
                if i < self.p.blocks.len() {
                    self.edit(|p| p.blocks[i].label = (p.blocks[i].label + 1) % LABELS.len() as u8);
                }
            }
            Id::Fill => {
                let i = self.sel_block;
                if i < self.p.blocks.len() {
                    self.edit(|p| p.blocks[i].fill = !p.blocks[i].fill);
                }
            }
            Id::Riser => {
                let i = self.sel_block;
                if i < self.p.blocks.len() {
                    self.edit(|p| p.blocks[i].riser = !p.blocks[i].riser);
                }
            }
            Id::Who(t) => {
                let scene = if self.sel_block < self.p.blocks.len() { self.p.blocks[self.sel_block].scene as usize } else { self.p.scene as usize };
                self.edit(|p| p.scene_mutes[scene] ^= 1 << t);
            }
            Id::Mute(t) => self.edit(|p| p.mute[t as usize] = !p.mute[t as usize]),
            Id::Solo(t) => self.edit(|p| p.solo[t as usize] = !p.solo[t as usize]),
            Id::Fader(_) | Id::Macro(_) => {}
            Id::Root(r) => self.edit(|p| p.root = r),
            Id::ScaleSel(s) => self.edit(|p| p.scale = s),
            Id::StyleSel(s) => {
                self.edit(|p| p.style = s);
                self.say(format!("FEEL: {}. IDEA MAKES PARTS IN THIS FEEL", STYLES[s as usize % 6]));
            }
            Id::BarsSel(b) => {
                self.edit(|p| p.bars = b);
                self.page = self.page.min(b as usize - 1);
                self.say(format!("THE LOOP IS {} BAR{} LONG", b, if b > 1 { "S" } else { "" }));
            }
            Id::Surprise => {
                self.edit(|p| surprise(p));
                for t in 0..TRACKS {
                    self.fit_window(t);
                }
                self.transport.set_bpm(self.p.bpm);
                if !self.running() {
                    self.transport.start();
                }
                self.say(format!("SURPRISE: {}", self.p.key_name()));
            }
            Id::Starter(i) => self.load_starter(i as usize),
            Id::Slot(s) => self.slot = s as usize,
            Id::Save => self.save_slot(),
            Id::Load => self.load_slot(),
            Id::Export => self.start_export(),
            Id::New => {
                if self.new_armed > 0 {
                    self.new_armed = 0;
                    self.load_starter(0);
                } else {
                    self.new_armed = 180;
                    self.say("TAP NEW AGAIN TO START OVER. UNDO BRINGS BACK THE LAST PROJECT");
                }
            }
        }
    }

    pub fn set_view(&mut self, v: View) {
        self.view = v;
        self.drag = None;
        self.coach_now = None;
        if v == View::File {
            self.refresh_slots();
        }
    }

    pub fn load_starter(&mut self, i: usize) {
        self.edit(|p| apply_starter(p, i));
        self.page = 0;
        self.sel_block = 0;
        for t in 0..TRACKS {
            self.fit_window(t);
        }
        self.transport.set_bpm(self.p.bpm);
        self.say(format!("{}: {}", self.p.name.to_uppercase(), STARTERS[i % STARTERS.len()].blurb.to_uppercase()));
    }

    pub fn save_slot(&mut self) {
        let slot = self.slot;
        match files::save_to(&self.dir, slot, &self.p) {
            Ok(()) => {
                self.say(format!("SAVED TO {}", if slot == 0 { "AUTO".to_string() } else { format!("SLOT {slot}") }));
                self.dirty = false;
                self.refresh_slots();
            }
            Err(e) => self.say(format!("SAVE FAILED: {}", e.to_uppercase())),
        }
    }

    pub fn load_slot(&mut self) {
        match files::load_from(&self.dir, self.slot) {
            Ok(p) => {
                self.edit(|q| *q = p);
                self.page = 0;
                self.sel_block = 0;
                for t in 0..TRACKS {
                    self.fit_window(t);
                }
                self.transport.set_bpm(self.p.bpm);
                self.say(format!("LOADED {}", self.p.name.to_uppercase()));
            }
            Err(e) => self.say(e),
        }
    }

    /// Renders the project on a worker thread (the audio thread is never involved) and writes the WAV.
    pub fn start_export(&mut self) {
        if self.exporting {
            self.say("STILL EXPORTING");
            return;
        }
        self.exporting = true;
        self.say("EXPORTING. THIS TAKES A MOMENT");
        let p = self.p.clone();
        let dir = self.export_dir.clone();
        let job = Arc::clone(&self.export_job);
        std::thread::spawn(move || {
            let r = files::export_wav(&p, &dir);
            *job.lock().unwrap() = Some(r);
        });
    }

    fn poll_export(&mut self) {
        if !self.exporting {
            return;
        }
        let done = self.export_job.try_lock().ok().and_then(|mut j| j.take());
        if let Some(r) = done {
            self.exporting = false;
            match r {
                Ok(x) => {
                    self.last_export = format!("{} {}:{:02}", x.path.display().to_string().to_uppercase(), x.seconds as u32 / 60, x.seconds as u32 % 60);
                    self.say(format!("EXPORTED {}:{:02}", x.seconds as u32 / 60, x.seconds as u32 % 60));
                }
                Err(e) => self.say(format!("EXPORT FAILED: {}", e.to_uppercase())),
            }
        }
    }

    // ------------------------------------------------------------------ touch

    fn drag_to(&mut self, d: Drag, y: f32) {
        let v = (1.0 - (y - d.r.1) / d.r.3).clamp(0.0, 1.0);
        match d.id {
            Id::Fader(t) => {
                let t = t as usize;
                // a fader snaps to its ends so full and silent are easy to hit
                let v = if v > 0.97 { 1.0 } else if v < 0.03 { 0.0 } else { v };
                self.edit(|p| p.level[t] = v);
            }
            Id::Macro(m) => {
                let m = m as usize;
                let v = if m == 2 && (v - 0.5).abs() < 0.03 { 0.5 } else { v };
                self.edit(|p| p.macros[m] = v);
            }
            _ => {}
        }
    }

    /// Touch and mouse, in the panel's 784 x 360 units; (-1, -1) is a release.
    pub fn pointer(&mut self, x: f32, y: f32) {
        if self.widgets.is_empty() {
            self.extra();
        }
        if x < 0.0 {
            self.drag = None;
            self.down = false;
            self.paint = None;
            self.last_cell = None;
            self.gesture();
            return;
        }
        let first = !self.down;
        self.down = true;
        if let Some(d) = self.drag {
            self.drag_to(d, y);
            return;
        }
        let Some(w) = self.widgets.iter().rev().find(|w| inside(w.r, x, y)).copied() else { return };
        if first {
            if w.id.draggable() {
                let d = Drag { id: w.id, r: w.r };
                self.drag = Some(d);
                self.gesture();
                self.drag_to(d, y);
            } else if let Id::Cell(r, c) = w.id {
                self.gesture();
                self.last_cell = Some((r, c));
                self.paint = self.press_cell(r as usize, c as usize, None);
            } else {
                self.press(w.id);
            }
        } else if let Id::Cell(r, c) = w.id {
            if self.last_cell != Some((r, c)) {
                self.last_cell = Some((r, c));
                if let Some(p) = self.paint {
                    self.press_cell(r as usize, c as usize, Some(p));
                }
            }
        }
    }

    // ------------------------------------------------------------------ hardware

    fn handle(&mut self, input: &Input) {
        if self.layout.is_snap() {
            // the SNAP has its own keys: the pads, F1 to F4, - and +, SHIFT, HOME, PLAY and REC (snap.rs)
            crate::snap_input::SnapApp::snap_tick(self, &crate::snap_input::Keys::from_input(input));
            self.midi_in(input);
            return;
        }
        if input.shoulder_press[1] {
            let d = if input.shoulders[0] { -1 } else { 1 };
            self.set_view(self.view.step(d));
        }
        if input.dial1() != 0 {
            self.set_tempo(self.p.bpm + input.dial1() as f32);
        }
        if input.nav_x != 0 && !input.shoulders[0] {
            let t = (self.track as i32 + input.nav_x.signum()).rem_euclid(TRACKS as i32) as usize;
            self.select_track(t);
        }
        if input.navigation_steps != 0 {
            if is_drum(self.track) {
                self.cur_lane = (self.cur_lane as i32 + input.navigation_steps.signum()).clamp(0, LANES as i32 - 1) as usize;
            } else {
                let d = -input.navigation_steps.signum();
                self.row_off[self.track] = (self.row_off[self.track] + d).clamp(DEG_MIN, DEG_MAX - 8);
            }
        }
        if input.knob1_press || input.nav_select {
            self.press(Id::Play);
        }
        if input.knob2_press {
            self.press(Id::Idea);
        }
        for i in 0..16 {
            if input.grid[i] && !self.prev_pads[i] {
                self.gesture();
                self.pad(i);
            }
        }
        self.prev_pads = input.grid;
        self.midi_in(input);
    }

    /// A MIDI keyboard plays the selected track, snapped to the key.
    fn midi_in(&mut self, input: &Input) {
        for n in 0..128 {
            let down = input.midi_keys.0[n] > 0;
            if down && !self.prev_midi[n] {
                if is_drum(self.track) {
                    self.play_pad(n % LANES);
                } else {
                    let deg = self.degree_for_midi(self.track, n as i32);
                    self.sh.hit(self.track, (deg + DEG_BIAS + 1) as u8, input.midi_keys.0[n]);
                    if self.rec && self.running() {
                        self.record_at_now(self.track, deg, 0);
                    }
                }
            }
            self.prev_midi[n] = down;
        }
    }

    /// Pad `i` of the 4 x 4 grid: on a drum track it writes the step of that number on the lane under the cursor;
    /// on a melodic track it plays the degree.
    fn pad(&mut self, i: usize) {
        if self.view != View::Loop {
            return;
        }
        if is_drum(self.track) {
            let (t, scene, step, lane) = (self.track, self.p.scene as usize, self.page * 16 + i, self.cur_lane);
            if step < self.p.steps() {
                self.edit(|p| {
                    p.clip_mut(scene, t).cells[step].toggle_lane(lane, 95);
                });
                if self.p.clip(scene, t).cells[step].lanes() >> lane & 1 == 1 {
                    self.sh.hit(t, lane as u8, 100);
                }
            }
        } else {
            // Bottom-left is the lowest key and top-right the highest (`pad_order`).
            self.play_key(crate::pad_order::rank(i) % 8);
        }
    }

    fn lights(&self) -> [PadColor; 16] {
        let mut out = [PadColor::Off; 16];
        let (t, scene) = (self.track, self.p.scene as usize);
        let head = self.sh.pos.load(Relaxed);
        for i in 0..16 {
            if is_drum(t) {
                let step = self.page * 16 + i;
                let on = step < self.p.steps() && self.p.clip(scene, t).cells[step].lanes() >> self.cur_lane & 1 == 1;
                out[i] = if self.running() && head >= 0 && head as usize == step { PadColor::Yellow } else if on { PadColor::Green } else { PadColor::Off };
            } else {
                out[i] = if (self.row_off[t] + (crate::pad_order::rank(i) % 8) as i32).rem_euclid(scale_len(self.p.scale)) == 0 { PadColor::Blue } else { PadColor::Off };
            }
        }
        out
    }

    // ------------------------------------------------------------------ coach

    pub fn coach_text(&self) -> Option<String> {
        if !self.coach_on {
            return None;
        }
        self.coach_now.map(|(i, _)| TIPS[i].1.to_string())
    }

    fn coach_tick(&mut self) {
        if !self.coach_on {
            self.coach_now = None;
            return;
        }
        if let Some((i, age)) = self.coach_now {
            if age >= TIP_TICKS {
                self.coach_seen |= 1 << i;
                self.coach_now = None;
            } else {
                self.coach_now = Some((i, age + 1));
            }
            return;
        }
        if self.frames < 90 || !self.status.is_empty() {
            return;
        }
        // the first tip of this view that has not been shown and still makes sense
        for (i, (v, _)) in TIPS.iter().enumerate() {
            let skip = (i == 0 && self.played) || (i == 3 && self.rec) || (i == 1 && !self.played);
            if *v == self.view && self.coach_seen >> i & 1 == 0 && !skip {
                self.coach_now = Some((i, 0));
                return;
            }
        }
    }
}

/// SURPRISE ME: a new key, scale, feel and tempo, and fresh ideas for every track of the scene.
pub fn surprise(p: &mut Project) {
    let mut r = Rng::new(p.seed ^ 0x5EED_1234);
    p.seed = p.seed.wrapping_add(1);
    p.root = r.range(0, 11) as u8;
    p.scale = r.range(0, 5) as u8;
    p.style = r.range(0, 5) as u8;
    p.prog = r.range(0, PROGS as i32 - 1) as u8;
    p.bpm = [84.0, 92.0, 100.0, 108.0, 116.0, 124.0][r.range(0, 5) as usize];
    let ctx = Ctx::of(p);
    let scene = p.scene as usize;
    for t in 0..TRACKS {
        if t != 1 || r.chance(0.5) {
            *p.clip_mut(scene, t) = idea(t, &ctx, p.seed);
        }
    }
}

impl App for CairnApp {
    fn instance_params(&self) -> Vec<crate::app::Param> {
        let p = |label: &str, value: String, norm: f32| crate::app::Param { label: label.to_string(), value, norm: Some(norm) };
        vec![
            p("Key", ROOT_NAMES[self.p.root as usize].to_string(), self.p.root as f32 / 11.0),
            p("Scale", SCALES[self.p.scale as usize].0.to_string(), self.p.scale as f32 / 5.0),
            p("Feel", STYLES[self.p.style as usize].to_string(), self.p.style as f32 / 5.0),
            p("Tempo", format!("{:.0} BPM", self.p.bpm), (self.p.bpm - 40.0) / 180.0),
        ]
    }
    fn restore_params(&mut self, saved: &[crate::app::Param]) {
        for s in saved {
            let Some(n) = s.norm.filter(|n| n.is_finite()).map(|n| n.clamp(0.0, 1.0)) else { continue };
            match s.label.as_str() {
                "Key" => self.p.root = (n * 11.0).round() as u8,
                "Scale" => self.p.scale = (n * 5.0).round() as u8,
                "Feel" => self.p.style = (n * 5.0).round() as u8,
                "Tempo" => self.set_tempo(40.0 + n * 180.0),
                _ => {}
            }
        }
        self.sync();
    }
    fn play_surface(&self) -> bool {
        true
    }
    fn owns_shoulders(&self) -> bool {
        true
    }
    fn hint(&self) -> String {
        "PADS PLAY \u{B7} \u{25C0}\u{25B6} TRACK \u{B7} L1+D-PAD TEMPO \u{B7} R1 NEXT SCREEN".to_string()
    }
    fn needs_background_audio(&self) -> bool {
        self.running() || self.sh.meters[TRACKS].get() > 0.002
    }
    fn on_enter(&mut self) {
        self.coach_now = None;
    }
    fn on_exit(&mut self) {
        self.drag = None;
        self.down = false;
        self.prev_pads = [false; 16];
        self.prev_midi = [false; 128];
        self.rec = false;
        self.snap.map.reset();
        if self.dirty {
            let _ = files::save_to(&self.dir, 0, &self.p);
            self.dirty = false;
        }
    }
    fn grid_led_overlay(&self) -> [PadColor; 16] {
        if self.layout.is_snap() { self.snap_lights() } else { self.lights() }
    }
    fn running(&self) -> Option<bool> {
        Some(self.transport.running())
    }
    fn transport_action(&self) -> Option<&'static str> {
        Some(if self.transport.running() { "STOP" } else { "PLAY" })
    }
    fn toggle_running(&mut self) {
        self.play_toggle();
    }
    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        self.pointer(x, y);
    }
    fn slint_extra(&mut self) -> SlintExtra {
        SlintExtra::Daw(self.extra())
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        let t = self.track;
        let row = |a: &str, b: String| (a.to_string(), b, false);
        vec![
            row("Key", ROOT_NAMES[self.p.root as usize].to_string()),
            row("Scale", SCALES[self.p.scale as usize].0.to_string()),
            row("Feel", STYLES[self.p.style as usize].to_string()),
            row("Tempo", format!("{:.0} BPM", self.p.bpm)),
            row("Loop length", format!("{} bars", self.p.bars)),
            row("Plays", if self.p.song_mode { "Song".into() } else { "Loop".into() }),
            row("Track", TRACK_LONG[t].to_string()),
            row("Track level", format!("{:.0}%", self.p.level[t] * 100.0)),
            row("Space", format!("{:.0}%", self.p.macros[0] * 100.0)),
            row("Grit", format!("{:.0}%", self.p.macros[1] * 100.0)),
            row("Sweep", format!("{:+.0}%", (self.p.macros[2] - 0.5) * 200.0)),
            row("Volume", format!("{:.0}%", self.p.macros[3] * 100.0)),
            row("Coach", if self.coach_on { "On".into() } else { "Off".into() }),
        ]
    }
    fn slint_row_shapes(&self) -> Vec<RowShape> {
        vec![
            RowShape::choice(self.p.root as usize, 12),
            RowShape::choice(self.p.scale as usize, 6),
            RowShape::choice(self.p.style as usize, 6),
            RowShape::slider(self.p.bpm, 40.0, 220.0),
            RowShape::choice([1, 2, 4].iter().position(|b| *b == self.p.bars).unwrap_or(1), 3),
            RowShape::choice(self.p.song_mode as usize, 2),
            RowShape::choice(self.track, TRACKS),
            RowShape::Slider(self.p.level[self.track].clamp(0.0, 1.0)),
            RowShape::Slider(self.p.macros[0].clamp(0.0, 1.0)),
            RowShape::Slider(self.p.macros[1].clamp(0.0, 1.0)),
            RowShape::Slider(self.p.macros[2].clamp(0.0, 1.0)),
            RowShape::Slider(self.p.macros[3].clamp(0.0, 1.0)),
            RowShape::choice(self.coach_on as usize, 2),
        ]
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        let d = delta.signum();
        let t = self.track;
        self.gesture();
        match index {
            0 => self.edit(|p| p.root = (p.root as i32 + d).rem_euclid(12) as u8),
            1 => self.edit(|p| p.scale = (p.scale as i32 + d).rem_euclid(6) as u8),
            2 => self.edit(|p| p.style = (p.style as i32 + d).rem_euclid(6) as u8),
            3 => self.set_tempo(self.p.bpm + delta as f32),
            4 => {
                let order = [1u8, 2, 4];
                let i = (order.iter().position(|b| *b == self.p.bars).unwrap_or(1) as i32 + d).rem_euclid(3) as usize;
                self.edit(|p| p.bars = order[i]);
                self.page = self.page.min(self.p.bars as usize - 1);
            }
            5 => {
                if self.p.blocks.is_empty() {
                    self.say("BUILD A SONG FIRST");
                } else {
                    self.edit(|p| p.song_mode = !p.song_mode)
                }
            }
            6 => self.select_track((t as i32 + d).rem_euclid(TRACKS as i32) as usize),
            7 => self.edit(|p| p.level[t] = (p.level[t] + d as f32 * 0.05).clamp(0.0, 1.0)),
            8..=11 => {
                let m = index - 8;
                self.edit(|p| p.macros[m] = (p.macros[m] + d as f32 * 0.05).clamp(0.0, 1.0));
            }
            12 => self.coach_on = !self.coach_on,
            _ => {}
        }
    }
    fn tick(&mut self, input: &Input) {
        self.frames = self.frames.wrapping_add(1);
        if !self.status.is_empty() {
            self.status_age += 1;
            if self.status_age > 240 {
                self.status.clear();
            }
        }
        self.clear_armed = self.clear_armed.saturating_sub(1);
        self.new_armed = self.new_armed.saturating_sub(1);
        for f in self.key_flash.iter_mut() {
            *f = f.saturating_sub(1);
        }
        for f in self.pad_flash.iter_mut() {
            *f = f.saturating_sub(1);
        }
        self.handle(input);
        self.poll_export();
        self.coach_tick();
        // A project that has changed is kept as the AUTO slot every few seconds, so a pulled plug costs seconds.
        if self.dirty {
            self.since_save += 1;
            if self.since_save > 900 {
                self.since_save = 0;
                if files::save_to(&self.dir, 0, &self.p).is_ok() {
                    self.dirty = false;
                }
            }
        }
    }
    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        self.wiring.take().map(|w| Box::new(CairnProcessor::new(w)) as Box<dyn AudioProcessor>)
    }
    fn draw(&mut self, fb: &mut FrameBuffer) {
        Rectangle::new(Point::new(0, 0), Size::new(WIDTH as u32, HEIGHT as u32)).into_styled(PrimitiveStyle::with_fill(BG)).draw(fb).ok();
        Text::new(NAME, Point::new(16, 30), MonoTextStyle::new(&SPLEEN_16X32, INKC)).draw(fb).ok();
        let ink = MonoTextStyle::new(&SPLEEN_6X12, INKC);
        let dim = MonoTextStyle::new(&SPLEEN_6X12, DIM);
        let lines = [
            format!("{}   Track {}   {}   {}", self.view.name(), TRACK_LONG[self.track], self.p.key_name(), STYLES[self.p.style as usize % 6]),
            format!("Tempo {:.0}   {}   Scene {}   {}", self.p.bpm, if self.running() { "playing" } else { "stopped" }, SCENE_LETTERS[self.p.scene as usize % SCENES], if self.p.song_mode { "song" } else { "loop" }),
        ];
        for (i, l) in lines.iter().enumerate() {
            Text::new(l, Point::new(16, 60 + i as i32 * 16), ink).draw(fb).ok();
        }
        Text::new(&self.hint(), Point::new(16, 340), dim).draw(fb).ok();
    }
}

pub struct CairnProcessor {
    w: Wiring,
    eng: Engine,
    l: [f32; MAXB],
    r: [f32; MAXB],
    mono: [f32; MAXB],
}

impl CairnProcessor {
    pub fn new(w: Wiring) -> CairnProcessor {
        CairnProcessor { w, eng: Engine::new(48_000.0), l: [0.0; MAXB], r: [0.0; MAXB], mono: [0.0; MAXB] }
    }
}

impl AudioProcessor for CairnProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        let ch = channels.max(1);
        let frames = buffer.len() / ch;
        if frames == 0 {
            return;
        }
        let snap = self.w.clock.snap();
        let master = (self.w.mix_level.get() + self.w.ext_mix_level.get()).clamp(0.0, 2.0);
        let mut done = 0;
        while done < frames {
            let n = (frames - done).min(MAXB);
            let sub = Snap { beat: snap.beat_at(done, sample_rate), ..snap };
            self.eng.render(&self.w.sh, &sub, sample_rate, &mut self.l[..n], &mut self.r[..n]);
            for i in 0..n {
                let at = (done + i) * ch;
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
        self.w.clock.end_block(frames, sample_rate);
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(CairnApp::new(Clock::shared(), ctx.get(), ctx.get(), ctx.get()))
}
