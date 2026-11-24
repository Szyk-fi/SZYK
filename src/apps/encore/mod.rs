//! Encore: a live jam instrument for a band of four lanes. You never stop playing to work the machine.
//!
//! * **Catch.** The app always remembers the last eight bars of what was played on the lane in your hands: the notes
//!   and the movements of the two hands. There is no record button. KEEP 1 / 2 / 4 / 8 keeps that many bars of what
//!   was just played as that lane's loop, cut on bar lines; the timing is pulled toward the grid by an amount, the
//!   notes are moved into the key, and the join is continuous.
//! * **Grab.** The top row of pads is the four lanes. Hold one and that lane is in your hands: the eight play pads,
//!   both depth sensors and the stick act on it. Let go and it keeps doing what it was doing. A tap mutes it.
//! * **The mix.** Each lane has a tone filter, a level, a pan and sends to a shared echo and reverb; the bass ducks
//!   under the kick; a limiter sits on the app's output.
//!
//! A lane plays its own simple voice, or any installed instrument: "Plays" sends the lane's notes over the note bus,
//! and the lane takes that instrument's sound back from the audio bus (Encore is registered as a processor, so the
//! instrument is then heard only through its lane). See docs/ENCORE.md for exactly what works with other apps.
//!
//! The engine is in `engine.rs` (audio thread), the catch in `catch.rs`, the voices in `voices.rs`, the effects in
//! `fx.rs`, the screen in `ui.rs` (its type and shapes in `crate::ui_kit`, shared with Chipset and Phrase), the SNAP
//! layout in `snap.rs`.

#![allow(dead_code)]

pub mod bands;
pub mod catch;
pub mod engine;
pub mod fx;
pub mod model;
pub mod modes;
pub mod shared;
pub mod snap;
pub mod ui;
pub mod voices;

#[cfg(test)]
mod engine_tests;
#[cfg(test)]
pub(crate) mod tests;

use crate::app::music_scales::ROOT_NAMES;
use crate::app::{App, Input, Param, RowShape, ScreenExtra, SlintExtra};
use crate::apps::pedalboard::canvas::Canvas;
use crate::apps::voice_kit::{self, SourceReader};
use crate::audio::AudioProcessor;
use crate::audio_bus::{AudioBus, NO_SOURCE};
use crate::clock::{Clock, Transport, TransportMode, TRANSPORT_ITEMS};
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::note_bus::{NoteBus, NoteOut, NoteRoute};
use crate::util::AtomicF32;
use engine::Engine;
use model::*;
use modes::{Ctx, Head, Play, Surfaces, Touch, MODE_NAMES, M_AIR, M_FLUX, M_GLIDE, M_PADS};
use shared::*;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};
use ui::*;

pub const NAME: &str = "Encore";
pub const ID: &str = "encore";
pub const ROUTE_NAMES: [&str; LANES] = ["Encore Lane 1", "Encore Lane 2", "Encore Lane 3", "Encore Lane 4"];
pub const STATUS_FRAMES: u32 = 180;
/// A lane pad let go within this many frames, with nothing played while it was down, is a tap: it mutes the lane.
pub const TAP_FRAMES: u32 = 18;
/// Frames a keep's flash lasts.
const FLASH_FRAMES: f32 = 40.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Row {
    P(usize),
    /// What the menu lane plays: its own voice, or an instrument.
    Plays,
    /// A setting of the instrument the menu lane plays, listed under Plays in the list view.
    Inst(usize),
    /// The sound the menu lane takes in: AUTO (the instrument it plays) or a source.
    Hears,
    /// The input of the instrument a hand set to APP INPUT moves.
    AppIn,
}

/// The settings sheet's four pages (12, 12, 12 and 6 rows) for menu lane `l`.
pub fn sheet(l: usize) -> Vec<Row> {
    let p = |k: usize| Row::P(lp(l, k));
    vec![
        Row::P(P_LANE), Row::Plays, p(L_MODE), p(L_VOICE), p(L_PADS), p(L_OCT), p(L_LEVEL), p(L_PAN), p(L_TONE), p(L_SPACE), p(L_ECHO), p(L_DUCK),
        Row::Hears, p(L_HANDL), p(L_HANDR), Row::AppIn, Row::P(P_PULL), Row::P(P_GRID), Row::P(P_SNAP), Row::P(P_MODE), Row::P(P_JOIN), Row::P(P_CLICK), Row::P(P_BAND), Row::P(P_ROOT),
        Row::P(P_SCALE), Row::P(P_TEMPO), Row::P(P_SYNC), Row::P(P_DUCKREL), Row::P(P_REVSIZE), Row::P(P_REVLVL), Row::P(P_ECHOTIME), Row::P(P_ECHOFB), Row::P(P_ECHOLVL), Row::P(P_CEIL), Row::P(P_MASTER), Row::P(P_GLIDE),
        Row::P(P_FLUX), Row::P(P_CHOP), Row::P(P_GRAV), Row::P(P_VIBRATO), Row::P(P_VOICING), Row::P(P_FALL),
    ]
}
pub const SHEET_ROWS: usize = 42;
pub const PAGES: usize = 4;

pub struct Wiring {
    pub sh: Arc<Shared>,
    pub transport: Arc<Transport>,
    pub mix_level: Arc<AtomicF32>,
    pub ext_mix_level: Arc<AtomicF32>,
    pub bus_mix: Arc<Mutex<Vec<f32>>>,
    pub modbus: Arc<ModBus>,
    pub outs: [NoteOut; LANES],
    pub readers: [SourceReader; LANES],
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Grab {
    None,
    Pad(usize),
    Hand(usize),
    Surface,
    Other,
}

pub struct EncoreApp {
    pub sh: Arc<Shared>,
    wiring: Option<Wiring>,
    routes: Vec<NoteRoute>,
    pub transport: Arc<Transport>,
    modbus: Option<Arc<ModBus>>,
    bus: Option<Arc<AudioBus>>,
    notes: Option<Arc<NoteBus>>,
    /// Encore's own AudioBus source (a lane must not listen to it).
    own_src: usize,
    /// What each lane listens to: `NO_SOURCE` = AUTO (the instrument it plays).
    pub listen: [usize; LANES],
    /// The ModBus input each lane's APP INPUT hand moves, by name ("" = none).
    pub appin: [String; LANES],
    pub layout: crate::snap_input::Layout,
    pub snap: snap::SnapState,
    /// The lane the play pads and KEEP act on.
    pub current: usize,
    /// The lane whose pad is held.
    pub held: Option<usize>,
    /// The touch latch: `current` stays in the player's hands with no pad held.
    pub latched: bool,
    lane_age: [u32; LANES],
    lane_used: [bool; LANES],
    lane_before: [usize; LANES],
    prev_grid: [bool; 16],
    pad_hold: [Option<(usize, u8, u8)>; 16],
    touch_hold: Option<(usize, u8)>,
    touch_pad: Option<usize>,
    touch_hand: [Option<f32>; HANDS],
    midi_hold: [Option<u8>; 128],
    /// Each lane's play-mode surfaces (a lane remembers its own).
    pub surfaces: Vec<Surfaces>,
    pad_held: [bool; 8],
    pad_hit: [bool; 8],
    /// What each lane's surface holds this frame.
    mode_notes: [[u8; 128]; LANES],
    mode_hands: [Option<f32>; HANDS],
    mode_seen: [i32; LANES],
    /// The current lane's mode uses the sensors / the stick itself this frame.
    own_hands: bool,
    own_stick: bool,
    /// The depth sensors and the stick as last read, for the surfaces.
    sensors: [Option<f32>; HANDS],
    stick: [f32; 2],
    /// Each lane's loop-position gesture as last sent, and its number.
    head_was: [(u8, u16); LANES],
    head_seq: [u32; LANES],
    /// Each lane's loop as the surfaces see it: its revision, its bars, its sixteen slices.
    slices: [(u32, u8, [u8; 16]); LANES],
    grab: Grab,
    down: bool,
    pub bracket: u8,
    keep_seq: u32,
    keep_open: bool,
    keep_lane: usize,
    /// The catch-full count when the open keep was asked, and per lane the loop (its revision) a full catch cut short.
    full_seen: u32,
    full_mark: [Option<u32>; LANES],
    flash: f32,
    key_seen: (i32, i32),
    pub focus: usize,
    pub menu: bool,
    pub status: String,
    status_age: u32,
    armed: bool,
    preset_request: bool,
    last_select: u32,
    pub frames: u32,
}

impl EncoreApp {
    pub fn new(modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>, notes: Option<Arc<NoteBus>>, clock: Arc<Clock>) -> EncoreApp {
        let (mix_level, ext_mix_level) = mixer.register(NAME, &modbus);
        let bus_mix = bus.register(NAME);
        bus_mix.lock().unwrap().reserve(16_384);
        let own_src = bus.index_of(NAME).unwrap_or(NO_SOURCE);
        let (routes, outs): (Vec<_>, Vec<_>) = (0..LANES).map(|i| NoteRoute::new(notes.clone(), ROUTE_NAMES[i], ID, true)).unzip();
        let outs: [NoteOut; LANES] = match outs.try_into() {
            Ok(a) => a,
            Err(_) => unreachable!("four routes"),
        };
        let transport = Arc::new(Transport::new(clock));
        let sh = Arc::new(Shared::new());
        let readers = std::array::from_fn(|_| SourceReader::new(Arc::clone(&bus)));
        let wiring = Wiring { sh: Arc::clone(&sh), transport: Arc::clone(&transport), mix_level, ext_mix_level, bus_mix, modbus: Arc::clone(&modbus), outs, readers };
        let mut app = EncoreApp::build(sh, transport, Some(wiring), routes);
        app.modbus = Some(modbus);
        app.bus = Some(bus);
        app.notes = notes;
        app.own_src = own_src;
        app
    }

    /// An app with no audio wiring (the tests build their own engine on its link and clock).
    pub fn bare(clock: Arc<Clock>) -> EncoreApp {
        let routes: Vec<NoteRoute> = (0..LANES).map(|i| NoteRoute::new(None, ROUTE_NAMES[i], ID, true).0).collect();
        EncoreApp::build(Arc::new(Shared::new()), Arc::new(Transport::new(clock)), None, routes)
    }

    fn build(sh: Arc<Shared>, transport: Arc<Transport>, wiring: Option<Wiring>, routes: Vec<NoteRoute>) -> EncoreApp {
        let mut app = EncoreApp {
            key_seen: (sh.get(P_ROOT), sh.get(P_SCALE)),
            // the lead lane is the one left empty for the player
            current: LANES - 1,
            sh,
            wiring,
            routes,
            transport,
            modbus: None,
            bus: None,
            notes: None,
            own_src: NO_SOURCE,
            listen: [NO_SOURCE; LANES],
            appin: std::array::from_fn(|_| String::new()),
            layout: snap::ROVE,
            snap: snap::SnapState::default(),
            held: None,
            latched: false,
            lane_age: [0; LANES],
            lane_used: [false; LANES],
            lane_before: [0; LANES],
            prev_grid: [false; 16],
            pad_hold: [None; 16],
            touch_hold: None,
            touch_pad: None,
            touch_hand: [None; HANDS],
            midi_hold: [None; 128],
            surfaces: (0..LANES).map(|_| Surfaces::new()).collect(),
            pad_held: [false; 8],
            pad_hit: [false; 8],
            mode_notes: [[0; 128]; LANES],
            mode_hands: [None; HANDS],
            mode_seen: [0; LANES],
            own_hands: false,
            own_stick: false,
            sensors: [None; HANDS],
            stick: [0.0; 2],
            head_was: [(0, 0); LANES],
            head_seq: [0; LANES],
            slices: [(u32::MAX, 0, [0; 16]); LANES],
            grab: Grab::None,
            down: false,
            bracket: 2,
            keep_seq: 0,
            keep_open: false,
            keep_lane: 0,
            full_seen: 0,
            full_mark: [None; LANES],
            flash: 0.0,
            focus: 0,
            menu: false,
            status: String::new(),
            status_age: 0,
            armed: true,
            preset_request: false,
            last_select: 1000,
            frames: 0,
        };
        app.load_band();
        app
    }

    pub fn say(&mut self, s: impl Into<String>) {
        self.status = s.into();
        self.status_age = 0;
    }

    // ------------------------------------------------------------------ the lanes

    pub fn menu_lane(&self) -> usize {
        self.sh.get(P_LANE).clamp(0, 3) as usize
    }

    /// A lane's name on screen: the instrument it plays, or its own voice.
    pub fn lane_name(&self, l: usize) -> String {
        if self.routes[l].external() {
            self.routes[l].label().to_uppercase()
        } else {
            VOICES[self.sh.lane(l, L_VOICE).clamp(0, 4) as usize].to_string()
        }
    }

    /// Lane `l`'s play mode (the SNAP has PADS only).
    pub fn mode(&self, l: usize) -> i32 {
        if self.layout.is_snap() {
            M_PADS
        } else {
            self.sh.lane(l, L_MODE).clamp(0, MODE_NAMES.len() as i32 - 1)
        }
    }

    /// What lane `l`'s surface is told. The pads, the sensors and the stick are the current lane's alone.
    pub fn ctx(&self, l: usize) -> Ctx {
        let cur = l == self.current;
        let held = cur && self.in_hands().is_some();
        Ctx {
            tonic: lane_tonic(self.sh.lane(l, L_VOICE), self.sh.lane(l, L_OCT), self.sh.get(P_ROOT)),
            scale: self.sh.get(P_SCALE) as usize,
            hits: self.is_hits(l),
            rgb: LANE_RGB[l],
            pad_held: if cur { self.pad_held } else { [false; 8] },
            pad_hit: if cur { self.pad_hit } else { [false; 8] },
            in_hands: self.in_hands().is_some(),
            pair: self.sh.get(P_FLUX).clamp(0, 3) as usize,
            sensors: if held { self.sensors } else { [None; HANDS] },
            stick: if cur { self.stick } else { [0.0; 2] },
            now: self.sh.out.tick.load(Relaxed),
            grid: GRIDS[self.sh.get(P_GRID).clamp(0, 4) as usize].1,
            bars: self.slices[l].1,
            pos: self.sh.out.pos[l].get(),
            slices: self.slices[l].2,
            rep: self.sh.get(P_CHOP).clamp(0, 3) as usize,
            gravity: self.sh.get(P_GRAV) as f32 / 100.0,
            voicing: self.sh.get(P_VOICING).clamp(0, 2) as usize,
            vibrato: self.sh.get(P_VIBRATO) as f32 / 100.0,
        }
    }

    /// Each lane's loop as sixteen slices, read again only when the loop has changed.
    fn refresh_slices(&mut self) {
        for l in 0..LANES {
            let rev = self.sh.loops[l].rev.load(Relaxed);
            if rev == self.slices[l].0 {
                continue;
            }
            let lp = self.sh.loops[l].load();
            let mut s = [0u8; 16];
            if !lp.is_empty() {
                for n in lp.notes() {
                    let k = ((n.at as i64 * 16 / lp.ticks()) as usize).min(15);
                    s[k] = s[k].max(n.vel.max(1));
                }
            }
            self.slices[l] = (rev, lp.bars, s);
        }
    }

    pub fn next_mode(&mut self, d: i32) {
        let l = self.current;
        self.sh.t.nudge(lp(l, L_MODE), d);
        self.say(format!("{} MODE: {}", self.lane_name(l), MODE_NAMES[self.mode(l) as usize]));
    }

    /// One frame of every lane's surface: the notes each holds, what it asks of its lane's loop, and (the current
    /// lane's only) the two control values, the pitch bend and the rows it sets.
    fn run_surface(&mut self) {
        self.mode_notes = [[0; 128]; LANES];
        self.mode_hands = [None; HANDS];
        self.own_hands = false;
        self.own_stick = false;
        self.refresh_slices();
        let mut band = false;
        let mut clocked = false;
        for l in 0..LANES {
            let m = self.mode(l);
            if m != self.mode_seen[l] {
                self.surfaces[l].let_go();
                self.mode_seen[l] = m;
            }
            self.sh.glide[l].set(if m == M_GLIDE || m == M_AIR { self.sh.get(P_GLIDE) as f32 / 100.0 * 0.4 } else { 0.0 });
            let mut play = Play::new();
            if m != M_PADS && self.armed {
                let cx = self.ctx(l);
                self.surfaces[l].get(m).tick(&cx, &mut play);
            }
            self.mode_notes[l] = play.notes;
            clocked |= play.clocked;
            self.sh.lane_bend[l].set(play.bend);
            // the loop's position: a new gesture gets a new number, so the audio thread starts it afresh
            let g = play.head.gesture();
            if g != self.head_was[l] {
                self.head_was[l] = g;
                self.head_seq[l] = self.head_seq[l].wrapping_add(1) & 0xFFFF;
            }
            self.sh.head[l].store(play.head.pack(self.head_seq[l]), Relaxed);
            if l != self.current {
                continue;
            }
            self.own_hands = play.own_hands;
            self.own_stick = play.own_stick;
            if play.next_pair {
                self.sh.t.nudge(P_FLUX, 1);
            }
            if let Some((row, v)) = play.set {
                if row < NP {
                    self.sh.t.set(row, v.clamp(DEFS[row].min, DEFS[row].max));
                }
            }
            if m == M_FLUX && self.in_hands().is_none() {
                // no lane in your hands: the effect is on the whole band
                if let [Some(x), Some(y)] = play.hands {
                    band = true;
                    self.sh.band_xy[0].set(x);
                    self.sh.band_xy[1].set(y);
                }
            } else {
                self.mode_hands = play.hands;
            }
        }
        self.sh.band_flux.store(band, Relaxed);
        self.sh.clocked.store(clocked, Relaxed);
        self.sh.touchless.store(self.layout.is_snap(), Relaxed);
    }

    pub fn is_hits(&self, l: usize) -> bool {
        self.sh.lane(l, L_PADS) == 1
    }

    /// The note play pad `k` (0 lowest .. 7) plays on lane `l`: a scale step up from the lane's tonic, or a drum hit.
    pub fn pad_note(&self, l: usize, k: usize) -> u8 {
        if self.is_hits(l) {
            return HIT_NOTES[k % 8];
        }
        let tonic = lane_tonic(self.sh.lane(l, L_VOICE), self.sh.lane(l, L_OCT), self.sh.get(P_ROOT));
        (tonic + degree_semis(self.sh.get(P_SCALE) as usize, k as i32)).clamp(0, 127) as u8
    }

    pub fn pad_name(&self, l: usize, k: usize) -> String {
        if self.is_hits(l) {
            HIT_NAMES[k % 8].to_string()
        } else {
            note_name(self.pad_note(l, k) as i32)
        }
    }

    /// The lane in the player's hands: the one whose pad is held, or the touch-latched one.
    pub fn in_hands(&self) -> Option<usize> {
        self.held.or(self.latched.then_some(self.current))
    }

    /// Lane `l`'s loop is one a full catch cut short (more than 128 notes in the loop, or notes the history of 256
    /// had already lost).
    pub fn catch_full(&self, l: usize) -> bool {
        self.full_mark[l] == Some(self.sh.loops[l].rev.load(Relaxed))
    }

    pub fn toggle_mute(&mut self, l: usize) {
        let m = !self.sh.mute[l].load(Relaxed);
        self.sh.mute[l].store(m, Relaxed);
        self.say(format!("{} {}", self.lane_name(l), if m { "MUTED" } else { "BACK IN" }));
    }

    /// Keeps the last `bars` bars of the current lane. The audio thread answers (`poll_keep`).
    pub fn keep(&mut self, bars: u8) {
        self.bracket = bars;
        self.keep_lane = self.current;
        self.full_seen = self.sh.out.full.load(Relaxed);
        self.keep_seq = self.sh.ask_keep(self.current, bars);
        self.keep_open = true;
    }

    pub fn undo(&mut self) {
        if self.sh.out.undo_depth.load(Relaxed) == 0 {
            self.say("NOTHING TO UNDO");
        } else {
            self.sh.undo.fetch_add(1, Relaxed);
            self.say("LAST KEEP UNDONE");
        }
    }

    pub fn clear_lane(&mut self, l: usize) {
        if self.sh.loops[l].bars() == 0 {
            self.say(format!("{} IS EMPTY", self.lane_name(l)));
        } else {
            self.sh.ask_clear(l);
            self.say(format!("{} CLEARED: UNDO BRINGS IT BACK", self.lane_name(l)));
        }
    }

    fn poll_keep(&mut self) {
        if self.flash > 0.0 {
            self.flash = (self.flash - 1.0 / FLASH_FRAMES).max(0.0);
        }
        if !self.keep_open {
            return;
        }
        let r = self.sh.out.keep_result.load(Relaxed);
        if r >> 16 != self.keep_seq {
            if self.sh.out.waiting.load(Relaxed) != 0 && self.status != "KEEPING AT THE BAR LINE" {
                self.say("KEEPING AT THE BAR LINE");
            }
            return;
        }
        self.keep_open = false;
        let name = self.lane_name(self.keep_lane);
        let bars = self.bracket;
        let s = if bars == 1 { "" } else { "S" };
        if r & 0x8000 != 0 {
            self.flash = 1.0;
            // the catch was full: notes were left out. The words stay while this loop is the lane's loop.
            let full = self.sh.out.full.load(Relaxed) != self.full_seen;
            self.full_mark[self.keep_lane] = full.then(|| self.sh.loops[self.keep_lane].rev.load(Relaxed));
            self.say(format!("KEPT {bars} BAR{s} ON {name}: {} NOTES", r & 0x7FFF));
            if !self.transport.running() {
                // the loop starts where the player is, not from its top
                self.sh.keep_start.store(true, Relaxed);
                self.transport.start();
            }
        } else {
            self.say(format!("NOTHING WAS PLAYED ON {name} IN THE LAST {bars} BAR{s}"));
        }
    }

    pub fn toggle_play(&mut self) {
        if self.transport.running() {
            self.transport.stop();
        } else {
            self.sh.keep_start.store(false, Relaxed);
            self.transport.start();
        }
    }

    fn apply_sync(&mut self) {
        let follow = self.sh.get(P_SYNC) != 0;
        if follow != self.transport.follows() {
            self.transport.set_mode(if follow { TransportMode::Follow } else { TransportMode::Own });
        }
        if !follow {
            let b = self.sh.get(P_TEMPO) as f32;
            if (self.transport.bpm() - b).abs() > 0.01 {
                self.transport.set_bpm(b);
            }
        }
    }

    /// Loads the starter band the Starter band row names into lanes 1 to 3 and empties lane 4.
    pub fn load_band(&mut self) {
        let band = self.sh.get(P_BAND).max(0) as usize;
        let (root, scale) = (self.sh.get(P_ROOT), self.sh.get(P_SCALE) as usize);
        for l in 0..LANES {
            let tonic = lane_tonic(self.sh.lane(l, L_VOICE), self.sh.lane(l, L_OCT), root);
            let lp = bands::render(band, l, self.is_hits(l), tonic, scale);
            self.sh.put_loop(l, &lp);
            self.sh.mute[l].store(false, Relaxed);
        }
        self.key_seen = (root, scale as i32);
    }

    /// The key or the scale changed: every SCALE lane's loop moves with it.
    fn rekey(&mut self) {
        let now = (self.sh.get(P_ROOT), self.sh.get(P_SCALE));
        if now == self.key_seen {
            return;
        }
        for l in 0..LANES {
            if self.is_hits(l) {
                continue;
            }
            let mut lp = self.sh.loops[l].load();
            if !lp.is_empty() {
                rekey(&mut lp, self.key_seen.0, now.0, now.1 as usize);
                self.sh.put_loop(l, &lp);
            }
        }
        self.key_seen = now;
    }

    // ------------------------------------------------------------------ what a lane hears and moves

    /// The AudioBus source lane `l` takes in: the one chosen, or (AUTO) the first output of the instrument it plays.
    pub fn hears(&self, l: usize) -> usize {
        if self.listen[l] != NO_SOURCE {
            return self.listen[l];
        }
        let (Some(notes), Some(bus)) = (&self.notes, &self.bus) else { return NO_SOURCE };
        if !self.routes[l].external() {
            return NO_SOURCE;
        }
        let slot = self.routes[l].route();
        let Some((_, _, owner)) = notes.instruments().into_iter().find(|(i, _, _)| *i == slot) else { return NO_SOURCE };
        bus.owned_indices(&owner).into_iter().find(|i| *i != self.own_src).unwrap_or(NO_SOURCE)
    }

    fn hears_label(&self, l: usize) -> String {
        let Some(bus) = &self.bus else { return "AUTO".to_string() };
        if self.listen[l] != NO_SOURCE {
            return bus.source_name(self.listen[l]);
        }
        match self.hears(l) {
            NO_SOURCE => "AUTO".to_string(),
            i => format!("AUTO: {}", bus.source_name(i)),
        }
    }

    /// The inputs APP INPUT can move for lane `l`: those of the instrument it plays; if it has none (or the lane plays
    /// its own voice), every input except the Mixer's and Encore's own.
    fn appin_choices(&self, l: usize) -> Vec<String> {
        let Some(mb) = &self.modbus else { return Vec::new() };
        let names: Vec<String> = mb.names().into_iter().filter(|n| !n.is_empty() && !n.starts_with("Mixer: ") && !n.starts_with("Encore")).collect();
        let prefix = format!("{}: ", self.routes[l].label());
        let own: Vec<String> = names.iter().filter(|n| n.starts_with(&prefix)).cloned().collect();
        if own.is_empty() {
            names
        } else {
            own
        }
    }

    fn step_appin(&mut self, l: usize, d: i32) {
        let mut list = vec![String::new()];
        list.extend(self.appin_choices(l));
        let at = list.iter().position(|n| *n == self.appin[l]).unwrap_or(0) as i32;
        self.appin[l] = list[(at + d.signum()).rem_euclid(list.len() as i32) as usize].clone();
    }

    /// Tells the audio thread what each lane hears and moves (cheap lookups; every eighth frame is enough).
    fn publish_wiring(&mut self) {
        for l in 0..LANES {
            self.sh.listen[l].store(self.hears(l), Relaxed);
            let idx = match (&self.modbus, self.appin[l].is_empty()) {
                (Some(mb), false) => mb.index_of(&self.appin[l]).map_or(0, |i| i + 1),
                _ => 0,
            };
            self.sh.appin[l].store(idx, Relaxed);
        }
    }

    // ------------------------------------------------------------------ the rows

    pub fn label(&self, r: Row) -> String {
        match r {
            Row::P(i) => DEFS[i].label.to_string(),
            Row::Plays => "Plays".to_string(),
            Row::Inst(i) => format!("  {}", self.routes[self.menu_lane()].settings().get(i).map_or(String::new(), |s| s.label.clone())),
            Row::Hears => "Hears".to_string(),
            Row::AppIn => "App input".to_string(),
        }
    }

    pub fn show(&self, i: usize) -> String {
        let v = self.sh.get(i);
        let pick = |names: &[&str]| names[(v.max(0) as usize).min(names.len() - 1)].to_string();
        if i < LANES * LP {
            return match i % LP {
                L_VOICE => pick(&VOICES),
                L_PADS => pick(&PADS),
                L_OCT => format!("{v:+}"),
                L_PAN => match v {
                    0 => "CENTRE".to_string(),
                    v if v < 0 => format!("LEFT {}", -v),
                    v => format!("RIGHT {v}"),
                },
                L_HANDL | L_HANDR => pick(&TARGETS),
                L_MODE => pick(&MODE_NAMES),
                _ => format!("{v}%"),
            };
        }
        match i {
            P_LANE => format!("{} {}", v + 1, self.lane_name(v.clamp(0, 3) as usize)),
            P_BAND => bands::BANDS[(v.max(0) as usize).min(bands::BANDS.len() - 1)].name.to_string(),
            P_ROOT => ROOT_NAMES[v.rem_euclid(12) as usize].to_string(),
            P_SCALE => pick(&SCALE_SHORT),
            P_TEMPO => format!("{v} BPM"),
            P_SYNC => TRANSPORT_ITEMS[(v.max(0) as usize).min(1)].to_string(),
            P_GRID => GRIDS[v.clamp(0, 4) as usize].0.to_string(),
            P_SNAP | P_CLICK => pick(&ONOFF),
            P_MODE => pick(&MODES),
            P_JOIN => pick(&JOINS),
            P_DUCKREL => format!("{v} MS"),
            P_ECHOTIME => ECHO_TIMES[v.clamp(0, 3) as usize].0.to_string(),
            P_FLUX => fx::FLUX_PAIRS[v.clamp(0, 3) as usize].0.to_string(),
            P_CHOP => pick(&modes::chop::REP_NAMES),
            P_VOICING => pick(&modes::wheel::VOICINGS),
            P_FALL => format!("{v} MS"),
            P_CEIL => format!("{v} DB"),
            _ => format!("{v}%"),
        }
    }

    pub fn value(&self, r: Row) -> String {
        let l = self.menu_lane();
        match r {
            Row::P(i) => self.show(i),
            Row::Plays => self.routes[l].label(),
            Row::Inst(i) => self.routes[l].settings().get(i).map_or(String::new(), |s| s.value.clone()),
            Row::Hears => self.hears_label(l),
            Row::AppIn => {
                if self.appin[l].is_empty() {
                    "NONE".to_string()
                } else {
                    self.appin[l].clone()
                }
            }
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
        let l = self.menu_lane();
        match r {
            Row::P(i) => {
                let n = if coarse && i == P_TEMPO { 5 } else { d.abs().min(8) };
                for _ in 0..n {
                    self.sh.t.nudge(i, d);
                }
                match i {
                    P_BAND => {
                        self.load_band();
                        self.say(format!("BAND: {}", self.show(P_BAND)));
                    }
                    P_ROOT | P_SCALE => self.rekey(),
                    P_LANE => {
                        self.current = self.menu_lane();
                    }
                    _ => {}
                }
            }
            Row::Plays => self.routes[l].step(d.signum()),
            Row::Inst(i) => self.routes[l].adjust(i, d.signum()),
            Row::Hears => {
                if let Some(bus) = &self.bus {
                    self.listen[l] = voice_kit::step_source(bus, self.listen[l], d, &[self.own_src]);
                }
            }
            Row::AppIn => self.step_appin(l, d),
        }
    }

    pub fn reset(&mut self, r: Row) {
        let l = self.menu_lane();
        match r {
            Row::P(i) => {
                self.sh.t.reset(i);
                match i {
                    P_BAND => self.load_band(),
                    P_ROOT | P_SCALE => self.rekey(),
                    _ => {}
                }
            }
            Row::Plays => self.routes[l].reset(),
            Row::Hears => self.listen[l] = NO_SOURCE,
            Row::AppIn => self.appin[l].clear(),
            Row::Inst(_) => {}
        }
    }

    /// The rows as the list view sees them: Plays first with the instrument's own settings under it, what the lane
    /// hears and moves, then every setting.
    pub fn list(&self) -> Vec<Row> {
        let mut v = vec![Row::Plays];
        v.extend((0..self.routes[self.menu_lane()].settings().len()).map(Row::Inst));
        v.push(Row::Hears);
        v.push(Row::AppIn);
        v.extend((0..NP).map(Row::P));
        v
    }

    pub fn row(&self) -> Row {
        sheet(self.menu_lane())[self.focus.min(SHEET_ROWS - 1)]
    }

    pub fn page(&self) -> usize {
        (self.focus / 12).min(PAGES - 1)
    }

    fn page_rows(&self) -> Vec<Row> {
        let all = sheet(self.menu_lane());
        let a = self.page() * 12;
        all[a..(a + 12).min(all.len())].to_vec()
    }

    /// A sheet row's label: a lane row loses its "Lane N" (the title says which lane).
    fn sheet_label(&self, r: Row) -> String {
        match r {
            Row::P(i) if i < LANES * LP => DEFS[i].label.splitn(3, ' ').nth(2).unwrap_or("").to_string(),
            _ => self.label(r),
        }
    }

    // ------------------------------------------------------------------ pads

    /// The sixteen pads: the top row is the lanes (hold: in your hands; tap: mute; with `clear`: empty the lane), the
    /// two middle rows are the eight play pads, the bottom row is KEEP 1 / 2 / 4 / 8.
    pub fn pads(&mut self, grid: &[bool; 16], pressure: &[f32; 16], clear: bool) {
        for l in 0..LANES {
            let (down, was) = (grid[l], self.prev_grid[l]);
            if down && !was {
                if clear {
                    self.clear_lane(l);
                    self.lane_used[l] = true;
                } else {
                    self.lane_before[l] = self.current;
                    self.lane_used[l] = false;
                    self.held = Some(l);
                    self.current = l;
                }
                self.lane_age[l] = 0;
            }
            if down {
                self.lane_age[l] = self.lane_age[l].saturating_add(1);
            }
            if !down && was {
                if self.held == Some(l) {
                    self.held = (0..LANES).find(|o| *o != l && grid[*o]);
                    if let Some(o) = self.held {
                        self.current = o;
                    }
                }
                if !self.lane_used[l] && self.lane_age[l] <= TAP_FRAMES {
                    // a tap: the lane is muted (or comes back), and the lane that was current stays current
                    self.toggle_mute(l);
                    if self.held.is_none() {
                        self.current = self.lane_before[l];
                    }
                }
            }
        }
        let mut used = false;
        let m = self.mode(self.current);
        let own = self.surfaces[self.current].get(m).takes_pads();
        for pad in 4..12 {
            let k = crate::pad_order::rank(pad) - 4;
            self.pad_hit[k] = grid[pad] && !self.prev_grid[pad] && self.armed;
            self.pad_held[k] = grid[pad] && self.armed;
            if own {
                // the mode's own pads (STRUM: the chord)
                used |= self.pad_hit[k];
                self.pad_hold[pad] = None;
                continue;
            }
            if grid[pad] && !self.prev_grid[pad] && self.armed {
                let l = self.current;
                let v = (35.0 + 92.0 * pressure[pad].clamp(0.0, 1.0)).round() as u8;
                self.pad_hold[pad] = Some((l, self.pad_note(l, k), v.max(1)));
                used = true;
            }
            if !grid[pad] {
                self.pad_hold[pad] = None;
            }
        }
        for k in 0..4 {
            if grid[12 + k] && !self.prev_grid[12 + k] {
                self.keep(KEEP_BARS[k]);
                used = true;
            }
        }
        if used {
            if let Some(l) = self.held {
                self.lane_used[l] = true;
            }
        }
        self.prev_grid = *grid;
    }

    /// Writes the held notes of every lane for the audio thread.
    fn publish_keys(&mut self, midi: &[u8; 128]) {
        let mut want = [[0u8; 128]; LANES];
        if self.armed {
            for h in self.pad_hold.iter().flatten() {
                want[h.0][h.1 as usize] = want[h.0][h.1 as usize].max(h.2);
            }
            if let Some((l, n)) = self.touch_hold {
                want[l][n as usize] = want[l][n as usize].max(100);
            }
            for l in 0..LANES {
                for n in 0..128 {
                    want[l][n] = want[l][n].max(self.mode_notes[l][n]);
                }
            }
            for n in 0..128 {
                if midi[n] > 0 {
                    let l = *self.midi_hold[n].get_or_insert(self.current as u8) as usize;
                    want[l][n] = want[l][n].max(midi[n]);
                } else {
                    self.midi_hold[n] = None;
                }
            }
        }
        let mut new_note = false;
        for l in 0..LANES {
            for n in 0..128 {
                if want[l][n] > 0 && self.sh.keys[l][n].load(Relaxed) == 0 {
                    new_note = true;
                }
                self.sh.keys[l][n].store(want[l][n], Relaxed);
            }
        }
        // FIRST NOTE: the band comes in with the first note played
        if new_note && self.sh.get(P_JOIN) == 1 && !self.transport.running() && (0..LANES).any(|l| self.sh.loops[l].bars() > 0) {
            self.toggle_play();
        }
    }

    fn publish_hands(&mut self, hands: [f32; HANDS], stick: [f32; 2]) {
        let lane = if self.armed { self.in_hands() } else { None };
        self.sh.hand_lane.store(lane.map_or(-1, |l| l as i32), Relaxed);
        let mut any = false;
        for h in 0..HANDS {
            // (a mode that reads the sensors itself keeps them from the lane's two controls)
            let v = self.touch_hand[h].or(self.mode_hands[h]).or((hands[h] > 0.02 && !self.own_hands).then_some(hands[h]));
            self.sh.hand_on[h].store(v.is_some(), Relaxed);
            if let Some(v) = v {
                self.sh.hand[h].set(v.clamp(0.0, 1.0));
                any = true;
            }
        }
        let stick = if self.own_stick { [0.0; 2] } else { stick };
        let dead = |v: f32| if v.abs() < 0.06 { 0.0 } else { v };
        self.sh.bend.set(dead(stick[0]));
        self.sh.throw.set(dead(stick[1]).max(0.0));
        if any || dead(stick[0]) != 0.0 || dead(stick[1]) > 0.0 {
            if let Some(l) = self.held {
                self.lane_used[l] = true;
            }
        }
    }

    // ------------------------------------------------------------------ touch

    pub fn pointer(&mut self, x: f32, y: f32) {
        if x < 0.0 || y < 0.0 {
            if self.grab == Grab::Surface {
                let (l, m) = (self.current, self.mode(self.current));
                let cx = self.ctx(l);
                self.surfaces[l].get(m).touch(Touch::Up, &cx);
            }
            self.down = false;
            self.grab = Grab::None;
            self.touch_hold = None;
            self.touch_pad = None;
            self.touch_hand = [None; HANDS];
            return;
        }
        let first = !self.down;
        self.down = true;
        if !first {
            match self.grab {
                Grab::Hand(h) => self.touch_hand[h] = Some(hand_value(y)),
                Grab::Surface => {
                    let (l, m) = (self.current, self.mode(self.current));
                    let cx = self.ctx(l);
                    self.surfaces[l].get(m).touch(Touch::Move(x - modes::AX as f32, y - modes::AY as f32), &cx);
                }
                Grab::Pad(_) => {
                    // a finger sliding over the pads plays them
                    let hit = hits(false, 0, true).into_iter().find(|h| h.contains(x, y)).map(|h| h.id);
                    if let Some(HitId::Pad(k)) = hit {
                        if self.touch_pad != Some(k) && self.armed {
                            self.touch_pad = Some(k);
                            self.touch_hold = Some((self.current, self.pad_note(self.current, k)));
                            self.grab = Grab::Pad(k);
                        }
                    }
                }
                _ => {}
            }
            return;
        }
        let rows = self.page_rows().len();
        let pads_mode = self.mode(self.current) == M_PADS;
        let Some(hit) = hits(self.menu, rows, pads_mode).into_iter().find(|h| h.contains(x, y)) else {
            self.grab = Grab::Other;
            return;
        };
        self.grab = Grab::Other;
        match hit.id {
            HitId::Play => self.toggle_play(),
            HitId::Menu => {
                self.menu = true;
                self.sh.t.set(P_LANE, self.current as i32);
            }
            HitId::Ring(l) => {
                // a touch on a ring takes that lane into your hands and keeps it there; a touch on the held one lets go
                if self.latched && self.current == l {
                    self.latched = false;
                } else {
                    self.current = l;
                    self.latched = true;
                }
            }
            HitId::Big | HitId::Hold => self.latched = !self.latched,
            HitId::Hand(h) => {
                if self.in_hands().is_none() {
                    self.latched = true;
                }
                self.touch_hand[h] = Some(hand_value(y));
                self.grab = Grab::Hand(h);
            }
            HitId::Pad(k) => {
                if self.armed {
                    self.touch_pad = Some(k);
                    self.touch_hold = Some((self.current, self.pad_note(self.current, k)));
                    self.grab = Grab::Pad(k);
                }
            }
            HitId::ModePrev => self.next_mode(-1),
            HitId::ModeNext => self.next_mode(1),
            HitId::Surface => {
                let (l, m) = (self.current, self.mode(self.current));
                // a touch on a surface takes the lane into your hands (FLUX does not: untaken, it plays the band)
                if m != M_FLUX && self.in_hands().is_none() {
                    self.latched = true;
                }
                let cx = self.ctx(l);
                self.surfaces[l].get(m).touch(Touch::Down(x - modes::AX as f32, y - modes::AY as f32), &cx);
                self.grab = Grab::Surface;
            }
            HitId::Keep(k) => self.keep(KEEP_BARS[k]),
            HitId::Mute => self.toggle_mute(self.current),
            HitId::Undo => self.undo(),
            HitId::Clear => self.clear_lane(self.current),
            HitId::Row(i) => {
                let g = self.page() * 12 + i;
                if self.focus == g {
                    let (rx, _, rw, _) = row_rect(i);
                    let r = self.row();
                    self.adjust(r, if x < (rx + rw / 2) as f32 { -1 } else { 1 }, false);
                } else {
                    self.focus = g.min(SHEET_ROWS - 1);
                }
            }
            HitId::Page => self.focus = ((self.page() + 1) % PAGES) * 12,
            HitId::SheetPresets => self.preset_request = true,
            HitId::LaneNext => {
                self.adjust(Row::P(P_LANE), 1, false);
            }
            HitId::Close => self.menu = false,
        }
    }

    // ------------------------------------------------------------------ the frame

    fn handle(&mut self, input: &Input) {
        self.armed = !input.performance_off;
        self.sh.armed.store(self.armed, Relaxed);
        if !self.armed {
            self.touch_hold = None;
            self.pad_hold = [None; 16];
        }
        let strike: [f32; 16] = std::array::from_fn(|k| input.pad_strike(k));
        self.pads(&input.grid, &strike, input.shoulders[0]);
        self.sensors = std::array::from_fn(|h| (input.hands[h] > 0.02).then_some(input.hands[h].clamp(0.0, 1.0)));
        self.stick = input.stick;
        self.run_surface();
        self.publish_keys(&input.midi_keys.0);
        self.publish_hands(input.hands, input.stick);
        if input.stick_click {
            self.undo();
        }
        if input.shoulder_press[1] {
            self.menu = !self.menu;
            // the sheet opens on the lane the pads play
            self.sh.t.set(P_LANE, self.current as i32);
        }
        if self.menu {
            if input.navigation_steps != 0 {
                self.focus = (self.focus as i32 + input.navigation_steps.signum()).rem_euclid(SHEET_ROWS as i32) as usize;
            }
            let r = self.row();
            if input.nav_select {
                if self.last_select < 40 {
                    for i in 0..NP {
                        if i != P_LANE {
                            self.sh.t.reset(i);
                        }
                    }
                    self.load_band();
                    self.say("EVERYTHING BACK TO ITS DEFAULT");
                } else {
                    self.reset(r);
                    self.say("BACK TO ITS DEFAULT");
                }
                self.last_select = 0;
            }
            if input.dial1() != 0 {
                self.adjust(r, input.dial1(), true);
            }
            if input.dial2() != 0 {
                self.adjust(r, input.dial2(), false);
            }
        } else {
            if input.dial2() != 0 {
                self.current = (self.current as i32 + input.dial2().signum()).rem_euclid(LANES as i32) as usize;
            }
            if input.dial1() != 0 {
                self.adjust(Row::P(P_TEMPO), input.dial1().signum(), false);
                self.say(format!("TEMPO: {}", self.show(P_TEMPO)));
            }
            // the two scroll buttons (up and down): the play mode of the current lane
            if input.navigation_steps != 0 {
                self.next_mode(input.navigation_steps.signum());
            }
            if input.nav_select {
                self.toggle_play();
            }
        }
        self.last_select = self.last_select.saturating_add(1);
    }

    pub fn view(&self) -> View<'_> {
        let lanes: [LaneView; LANES] = std::array::from_fn(|l| LaneView {
            name: self.lane_name(l),
            lp: self.sh.loops[l].load(),
            pos: self.sh.out.pos[l].get(),
            level: self.sh.out.level[l].get(),
            muted: self.sh.mute[l].load(Relaxed),
            hits: self.is_hits(l),
            plays: if self.routes[l].external() { self.routes[l].label() } else { format!("OWN {}", VOICES[self.sh.lane(l, L_VOICE).clamp(0, 4) as usize]) },
            targets: [TARGETS[self.sh.lane(l, L_HANDL).clamp(0, 4) as usize], TARGETS[self.sh.lane(l, L_HANDR).clamp(0, 4) as usize]],
            ctl: [self.sh.out.ctl[l][0].get(), self.sh.out.ctl[l][1].get()],
        });
        let cur = self.current;
        let mut pad_down = [false; 8];
        for (pad, h) in self.pad_hold.iter().enumerate() {
            if h.is_some() && (4..12).contains(&pad) {
                pad_down[crate::pad_order::rank(pad) - 4] = true;
            }
        }
        if let Some(k) = self.touch_pad {
            pad_down[k % 8] = true;
        }
        View {
            lanes,
            current: cur,
            in_hands: self.in_hands().is_some(),
            latched: self.latched,
            bpm: self.transport.bpm(),
            key: format!("{} {}", ROOT_NAMES[self.sh.get(P_ROOT).rem_euclid(12) as usize], SCALE_SHORT[self.sh.get(P_SCALE).clamp(0, 15) as usize]),
            running: self.transport.running(),
            bracket: self.bracket,
            waiting: self.sh.out.waiting.load(Relaxed) != 0,
            flash: self.flash,
            now: self.sh.out.tick.load(Relaxed),
            hist: &self.sh.hist,
            status: self.status.clone(),
            undo: self.sh.out.undo_depth.load(Relaxed),
            pad_names: std::array::from_fn(|k| self.pad_name(cur, k)),
            pad_down,
            limit: self.sh.out.limit.get(),
            duck: self.sh.out.duck.get(),
            armed: self.armed,
            full: self.catch_full(cur),
            mode: MODE_NAMES[self.mode(cur) as usize],
            pads_mode: self.mode(cur) == M_PADS,
        }
    }

    pub fn paint(&mut self) -> Vec<u8> {
        if self.layout.is_snap() {
            return self.paint_snap();
        }
        let mut c = Canvas::new(W as usize, H as usize);
        c.fill(BG);
        if self.menu {
            let rows: Vec<RowText> = self.page_rows().into_iter().map(|r| RowText { label: self.sheet_label(r), value: self.value(r), frac: self.frac(r) }).collect();
            let l = self.menu_lane();
            paint_menu(&mut c, l, &self.lane_name(l), &rows, self.focus - self.page() * 12, self.page(), PAGES, &self.status);
        } else {
            let v = self.view();
            paint_main(&mut c, &v);
            let (l, m) = (self.current, self.mode(self.current));
            if m != M_PADS {
                let cx = self.ctx(l);
                self.surfaces[l].get(m).paint(&mut c, &cx);
            }
        }
        c.px
    }

    pub fn lights(&self) -> [crate::led_output::PadColor; 16] {
        use crate::led_output::PadColor;
        let mut out = [PadColor::Off; 16];
        for l in 0..LANES {
            out[l] = if self.sh.mute[l].load(Relaxed) {
                PadColor::Red
            } else if self.in_hands() == Some(l) {
                PadColor::Green
            } else if self.sh.loops[l].bars() > 0 {
                PadColor::Blue
            } else {
                PadColor::Off
            };
        }
        for pad in 4..12 {
            if self.pad_hold[pad].is_some() {
                out[pad] = PadColor::Green;
            }
        }
        for k in 0..4 {
            if KEEP_BARS[k] == self.bracket {
                out[12 + k] = PadColor::Yellow;
            }
        }
        out
    }

    /// Lets go of everything held: touches, pads, keys, hands.
    fn let_go(&mut self) {
        self.grab = Grab::None;
        self.down = false;
        self.touch_hold = None;
        self.touch_pad = None;
        self.touch_hand = [None; HANDS];
        self.pad_hold = [None; 16];
        self.midi_hold = [None; 128];
        for s in self.surfaces.iter_mut() {
            s.let_go();
        }
        self.mode_notes = [[0; 128]; LANES];
        self.mode_hands = [None; HANDS];
        self.sensors = [None; HANDS];
        self.stick = [0.0; 2];
        for l in 0..LANES {
            self.head_was[l] = (0, 0);
            self.sh.head[l].store(Head::Free.pack(self.head_seq[l]), Relaxed);
            self.sh.lane_bend[l].set(0.0);
        }
        self.sh.clocked.store(false, Relaxed);
        self.sh.band_flux.store(false, Relaxed);
        self.held = None;
        self.latched = false;
        self.prev_grid = [false; 16];
        self.sh.lift_all();
        self.sh.hand_lane.store(-1, Relaxed);
        self.sh.bend.set(0.0);
        self.sh.throw.set(0.0);
    }

    fn extras(&self) -> Vec<Param> {
        let mut v = Vec::new();
        for l in 0..LANES {
            let n = l + 1;
            v.push(Param { label: format!("Lane {n} loop"), value: self.sh.loops[l].load().to_text(), norm: None });
            v.push(Param { label: format!("Lane {n} plays"), value: self.routes[l].label(), norm: None });
            let hears = match (&self.bus, self.listen[l]) {
                (Some(bus), i) if i != NO_SOURCE => bus.source_name(i),
                _ => "AUTO".to_string(),
            };
            v.push(Param { label: format!("Lane {n} hears"), value: hears, norm: None });
            v.push(Param { label: format!("Lane {n} app input"), value: self.appin[l].clone(), norm: None });
        }
        v
    }

    /// True when the saved state carried the lanes' loops (a saved patch does; a factory preset names a band instead).
    fn restore_extras(&mut self, saved: &[Param]) -> bool {
        let mut loops = false;
        for l in 0..LANES {
            let n = l + 1;
            let find = |what: &str| saved.iter().find(|s| s.norm.is_none() && s.label == format!("Lane {n} {what}")).map(|s| s.value.clone());
            if let Some(lp) = find("loop").and_then(|t| Loop::from_text(&t)) {
                self.sh.put_loop(l, &lp);
                loops = true;
            }
            if let Some(name) = find("plays") {
                self.routes[l].set_by_label(&name);
            }
            if let Some(name) = find("hears") {
                self.listen[l] = match &self.bus {
                    Some(bus) if name != "AUTO" => bus.index_of(&name).filter(|i| *i != self.own_src).unwrap_or(NO_SOURCE),
                    _ => NO_SOURCE,
                };
            }
            if let Some(name) = find("app input") {
                self.appin[l] = name;
            }
        }
        loops
    }
}

impl App for EncoreApp {
    fn instance_params(&self) -> Vec<Param> {
        let mut v = self.sh.t.params(&[P_LANE], |i| self.show(i));
        v.extend(self.extras());
        v
    }
    fn restore_params(&mut self, saved: &[Param]) {
        let keep = self.sh.get(P_LANE);
        self.sh.t.restore(saved);
        self.sh.t.set(P_LANE, keep);
        self.apply_sync();
        // a saved patch carries its loops; a factory preset names a starter band
        if !self.restore_extras(saved) {
            self.load_band();
        }
        self.key_seen = (self.sh.get(P_ROOT), self.sh.get(P_SCALE));
        self.publish_wiring();
        self.sh.lift_all();
    }
    fn take_preset_request(&mut self) -> bool {
        std::mem::take(&mut self.preset_request)
    }
    fn play_surface(&self) -> bool {
        true
    }
    fn supports_pad_lock(&self) -> bool {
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
    /// A running band keeps playing when the player leaves the app, like the other self-running apps.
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
        self.let_go();
        self.sh.panic.fetch_add(1, Relaxed);
    }
    fn set_audio_input(&mut self, port: usize, source: Option<usize>) -> bool {
        if port >= LANES {
            return false;
        }
        self.listen[port] = source.filter(|s| *s != self.own_src).unwrap_or(NO_SOURCE);
        self.publish_wiring();
        true
    }
    fn audio_input_source(&self, port: usize) -> Option<Option<usize>> {
        (port < LANES).then(|| crate::audio_bus::source_opt(self.hears(port)))
    }
    fn hint(&self) -> String {
        if self.layout.is_snap() {
            return self.snap_hint();
        }
        if self.menu {
            "\u{2191}\u{2193} ROW \u{B7} \u{25C0}\u{25B6} VALUE \u{B7} SELECT RESETS \u{B7} R1 CLOSES".into()
        } else {
            "TOP PADS LANES \u{B7} MIDDLE PLAY \u{B7} BOTTOM KEEP \u{B7} \u{2191}\u{2193} MODE \u{B7} CLICK UNDO \u{B7} SELECT PLAY \u{B7} R1 MENU".into()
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
                    if d.max - d.min < 2 || is_choice(*i) {
                        self.sh.t.choice(*i)
                    } else {
                        self.sh.t.slider(*i)
                    }
                }
                _ => RowShape::from_text(&self.value(*r), false),
            })
            .collect();
        crate::app::place_route_shapes(&mut shapes, &self.slint_rows(), &self.routes[self.menu_lane()].labelled_shapes());
        shapes
    }
    fn slint_selected(&self) -> usize {
        let r = self.row();
        self.list().iter().position(|x| *x == r).unwrap_or(0)
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        if let Some(r) = self.list().get(index).copied() {
            if let Some(g) = sheet(self.menu_lane()).iter().position(|x| *x == r) {
                self.focus = g;
            }
            self.adjust(r, delta, delta.abs() > 1);
        }
    }
    fn grid_led_overlay(&self) -> [crate::led_output::PadColor; 16] {
        self.lights()
    }
    fn tick(&mut self, input: &Input) {
        self.frames = self.frames.wrapping_add(1);
        if !self.status.is_empty() {
            self.status_age += 1;
            if self.status_age > STATUS_FRAMES {
                self.status.clear();
            }
        }
        self.apply_sync();
        if self.layout.is_snap() {
            crate::snap_input::SnapApp::snap_tick(self, &crate::snap_input::Keys::from_input(input));
        } else {
            self.handle(input);
        }
        self.poll_keep();
        if self.frames % 8 == 1 {
            self.publish_wiring();
        }
    }
    fn draw(&mut self, fb: &mut FrameBuffer) {
        use embedded_graphics::mono_font::MonoTextStyle;
        use embedded_graphics::pixelcolor::Rgb565;
        use embedded_graphics::prelude::*;
        use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
        use embedded_graphics::text::Text;
        Rectangle::new(Point::new(0, 0), Size::new(WIDTH as u32, HEIGHT as u32)).into_styled(PrimitiveStyle::with_fill(Rgb565::new(0, 0, 0))).draw(fb).ok();
        let ink = Rgb565::new(15, 63, 22);
        Text::new(NAME, Point::new(16, 30), MonoTextStyle::new(&crate::spleen_fonts::SPLEEN_16X32, ink)).draw(fb).ok();
        let line = format!("{}  {} BPM  {}", self.lane_name(self.current), self.transport.bpm().round(), if self.transport.running() { "PLAYING" } else { "STOPPED" });
        Text::new(&line, Point::new(16, 60), MonoTextStyle::new(&crate::spleen_fonts::SPLEEN_6X12, ink)).draw(fb).ok();
    }
    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        self.wiring.take().map(|w| Box::new(EncoreProcessor::new(w)) as Box<dyn AudioProcessor>)
    }
}

/// Frames rendered per call of the engine (a callback longer than this is rendered in parts).
const CHUNK: usize = 2048;

pub struct EncoreProcessor {
    w: Wiring,
    eng: Box<Engine>,
    l: Box<[f32]>,
    r: Box<[f32]>,
}

impl EncoreProcessor {
    pub fn new(w: Wiring) -> EncoreProcessor {
        EncoreProcessor { w, eng: Engine::new(48_000.0), l: vec![0.0; CHUNK].into_boxed_slice(), r: vec![0.0; CHUNK].into_boxed_slice() }
    }
}

impl AudioProcessor for EncoreProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        let ch = channels.max(1);
        let frames = buffer.len() / ch;
        if frames == 0 || !sample_rate.is_finite() || sample_rate < 1000.0 {
            return;
        }
        self.eng.set_rate(sample_rate);
        let snap = self.w.transport.snap();
        let master = (self.w.mix_level.get() + self.w.ext_mix_level.get()).clamp(0.0, 2.0);
        // what each lane hears: this callback's block of the instrument it plays (reading it is what takes that
        // instrument's own sound out of the Mixer, see docs/AUDIO_PATHS.md)
        let src: [usize; LANES] = std::array::from_fn(|i| self.w.sh.listen[i].load(Relaxed));
        let [r0, r1, r2, r3] = &mut self.w.readers;
        let ext: [&[f32]; LANES] = [r0.read(src[0]), r1.read(src[1]), r2.read(src[2]), r3.read(src[3])];
        let mut done = 0;
        while done < frames {
            let n = (frames - done).min(CHUNK);
            let sub = crate::clock::Snap { beat: snap.beat_at(done, sample_rate), ..snap };
            let part: [&[f32]; LANES] = std::array::from_fn(|i| ext[i].get(done..).unwrap_or(&[]));
            self.eng.run(&self.w.sh, &sub, &mut self.w.outs, Some(&self.w.modbus), part, &mut self.l[..n], &mut self.r[..n]);
            for i in 0..n {
                let at = (done + i) * ch;
                // the bus tap is taken before the Mixer fader, so a processor reading it does not follow the fader
                if ch == 1 {
                    buffer[at] += (self.l[i] + self.r[i]) * 0.5 * master;
                } else {
                    buffer[at] += self.l[i] * master;
                    buffer[at + 1] += self.r[i] * master;
                }
                self.l[i] = (self.l[i] + self.r[i]) * 0.5;
            }
            if let Ok(mut b) = self.w.bus_mix.try_lock() {
                if done == 0 {
                    b.clear();
                }
                b.extend_from_slice(&self.l[..n]);
            }
            done += n;
        }
        self.w.transport.end_block(frames, sample_rate);
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(EncoreApp::new(ctx.get(), ctx.get(), ctx.get(), ctx.try_get(), Clock::shared()))
}
