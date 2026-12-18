//! BUSKER: a one-person show in one app, for a guitarist on the street.
//!
//! Plug in (the device's audio input, the built-in test guitar, or any app's output picked on the Source row) and
//! play through a chain of the Pedalboard's own pedals (gate, compressor, amp, cabinet, modulation, delay, reverb)
//! with three scenes and a tuner that is always listening. Build the song with four loop tracks (the first loop sets
//! the tempo, the rest land on bar lines, overdub, undo, half, double, a level and a mute each) and a drummer playing
//! one of eight grooves at a strength set per song part, with a fill into every part change. SHADOW is the band that
//! follows you: it hears your chords and plays their roots on a bass, it hears how hard you play and the drums open
//! up or settle, and when you stop it stops, coming back in on your next strum. A setlist of eight songs, five parts
//! each, is driven by ONE footswitch: record, play, overdub, next part. GIG SAFE puts a limiter on the mix and hunts
//! feedback with notch filters; the set clock counts the set. Everything goes out mixed as "Busker".
//!
//! docs/BUSKER.md says what each part does, what it does not, every control and its range, and what was measured.

pub mod analysis;
pub mod dials;
pub mod drums;
pub mod engine;
pub mod fx;
pub mod looper;
pub mod rackui;
pub mod safe;
pub mod settings;
pub mod shadow;
pub mod shared;
pub mod slide;
#[cfg(test)]
mod tests;

use crate::app::play_kit::PlayHost;
use crate::app::{App, Input, Param, SlintExtra};
use crate::audio::AudioProcessor;
use crate::audio_bus::{AudioBus, NO_SOURCE};
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::spleen_fonts::{SPLEEN_16X32, SPLEEN_6X12};
use crate::ui_kit::slide_kit::{Live, Slide};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use embedded_graphics::text::Text;
use engine::{Wiring, TEST_INPUT};
use settings::*;
use shared::*;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;

pub const NAME: &str = "Busker";
pub const ID: &str = "busker";
/// Frames a pad is held to count as a hold (0.6 s at 60 frames a second).
pub const HOLD_FRAMES: u32 = 36;
/// The second stomp within this many frames is a double tap (stop / start).
pub const DOUBLE_FRAMES: u64 = 27;
const FPS: f32 = 60.0;

const BG: Rgb565 = Rgb565::new(2, 3, 2);
const INK: Rgb565 = Rgb565::new(30, 56, 22);
const DIM: Rgb565 = Rgb565::new(14, 28, 12);

/// One song part's arrangement.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PartCfg {
    pub scene: u8,
    /// 0 off, 1 soft, 2 mid, 3 full.
    pub drums: u8,
    /// Which loop tracks play (bits).
    pub loops: u8,
    /// 0: the part records nothing (its stomp ends the song); 1..4: the track its takes go to.
    pub rec: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Song {
    pub tempo: f32,
    pub style: u8,
    pub kit: u8,
    pub shadow: u8,
    pub bstyle: u8,
    pub parts: [PartCfg; NPART],
}

/// The arrangement every song starts with: the intro builds track 1, the verse adds 2, the chorus 3 (and the
/// drums at full), the bridge drops to track 4 alone, the outro brings back 1 and 3 and its stomp ends the song.
pub const DEFAULT_PARTS: [PartCfg; NPART] = [
    PartCfg { scene: 0, drums: 1, loops: 0b0001, rec: 1 },
    PartCfg { scene: 0, drums: 2, loops: 0b0011, rec: 2 },
    PartCfg { scene: 1, drums: 3, loops: 0b0111, rec: 3 },
    PartCfg { scene: 2, drums: 2, loops: 0b1000, rec: 4 },
    PartCfg { scene: 0, drums: 1, loops: 0b0101, rec: 0 },
];

impl Song {
    pub fn new(k: usize) -> Song {
        // eight songs with different grooves and tempos, so a fresh setlist already has some variety
        const T: [f32; NSONG] = [96.0, 120.0, 88.0, 132.0, 76.0, 104.0, 140.0, 112.0];
        Song { tempo: T[k % NSONG], style: (k % STYLES.len()) as u8, kit: 5, shadow: 3, bstyle: (k % 4) as u8, parts: DEFAULT_PARTS }
    }

    pub fn to_text(&self) -> String {
        let mut s = format!("{} {} {} {} {}", self.tempo, self.style, self.kit, self.shadow, self.bstyle);
        for p in &self.parts {
            s.push_str(&format!(" {} {} {} {}", p.scene, p.drums, p.loops, p.rec));
        }
        s
    }

    pub fn from_text(t: &str) -> Option<Song> {
        let v: Vec<f32> = t.split_whitespace().map(|x| x.parse::<f32>()).collect::<Result<_, _>>().ok()?;
        if v.len() != 5 + 4 * NPART {
            return None;
        }
        let u = |x: f32, hi: u8| (x.max(0.0) as u8).min(hi);
        let mut s = Song { tempo: v[0].clamp(60.0, 180.0), style: u(v[1], 7), kit: u(v[2], 5), shadow: u(v[3], 3), bstyle: u(v[4], 3), parts: DEFAULT_PARTS };
        for (k, p) in s.parts.iter_mut().enumerate() {
            let b = 5 + 4 * k;
            *p = PartCfg { scene: u(v[b], 2), drums: u(v[b + 1], 3), loops: u(v[b + 2], 15), rec: u(v[b + 3], 4) };
        }
        Some(s)
    }
}

/// The three scenes every setlist starts with: A clean (gate, compressor, clean amp, room), B crunch with a tape
/// echo and a spring, C a warm amp with chorus, a clean delay and a hall.
fn default_scenes() -> [[f32; NSCENE_CTLS]; NSCENE] {
    let order: Vec<usize> = scene_ctls().collect();
    let mut out = [[0.0; NSCENE_CTLS]; NSCENE];
    let types: [[usize; NSTAGE]; NSCENE] = [[1, 1, 1, 1, 0, 0, 1], [1, 1, 3, 2, 0, 2, 2], [1, 1, 2, 1, 1, 1, 4]];
    for (k, sc) in out.iter_mut().enumerate() {
        for (j, c) in order.iter().enumerate() {
            sc[j] = DEFS[*c].def;
        }
        for s in 0..NSTAGE {
            let t = types[k][s];
            let j = order.iter().position(|c| *c == STAGE_T[s]).unwrap_or(0);
            sc[j] = t as f32;
            if let Some(def) = stage_def(s, t) {
                let fk = face_knobs(def, STAGES[s].knobs);
                for (n, ctl) in STAGE_K[s].iter().enumerate() {
                    if *ctl != usize::MAX && fk[n] != usize::MAX {
                        if let Some(j) = order.iter().position(|c| c == ctl) {
                            sc[j] = def.ctls[fk[n]].def;
                        }
                    }
                }
            }
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum InputSel {
    Auto,
    Test,
    Bus(usize),
}

pub struct BuskerApp {
    pub sh: Arc<Shared>,
    wiring: Option<Wiring>,
    /// The apps loaded around the built-in show (see `crate::rack`). None without an audio bus.
    pub rack: Option<crate::rack::Rack>,
    /// What the Perform screen has selected and whether its app picker is open.
    pub rack_ui: rackui::RackUi,
    /// Where the apps in the rack publish their dials (the note bus), if the host has one.
    pub notes: Option<Arc<crate::note_bus::NoteBus>>,
    /// The rack each scene A/B/C brings back (None: never edited, the rack stays as it is).
    pub rack_scenes: [Option<crate::rack::RackState>; NSCENE],
    /// Each scene's dial places for the apps in the rack, and the dials being walked back to them now.
    pub dial_scenes: [dials::SceneDials; NSCENE],
    chases: Vec<(String, Vec<dials::Chase>, u32)>,
    dial_tick: u32,
    bus: Option<Arc<AudioBus>>,
    own: usize,
    input_sel: InputSel,
    slide: Option<Slide>,
    pub songs: Vec<Song>,
    pub scenes: [[f32; NSCENE_CTLS]; NSCENE],
    pub cur_scene: usize,
    sent: [usize; NSTAGE],
    pub frames: u64,
    /// The frame the set started on (the first stomp), and how many songs have been finished since.
    pub set_start: Option<u64>,
    pub songs_done: u32,
    prev: [bool; 16],
    held: [u32; 16],
    hold_done: [bool; 16],
    last_stomp: Option<u64>,
    taps: Vec<u64>,
    pub tuner: Option<crate::apps::amp_neural::tuner::Pitch>,
    pub status: String,
    status_age: u32,
    said_seen: u32,
    part_seen: u8,
}

impl BuskerApp {
    pub fn new(modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>) -> BuskerApp {
        let mix = mixer.register(NAME, &modbus);
        let out = bus.register(NAME);
        let own = bus.index_of(NAME).unwrap_or(NO_SOURCE);
        let sh = Arc::new(Shared::new());
        let w = Wiring { sh: Arc::clone(&sh), bus: Some(Arc::clone(&bus)), bus_out: Some(out), mix: Some(mix), rack: None };
        let mut a = BuskerApp::build(sh, Some(w), Some(bus), own);
        a.slide = Some(Slide::new(&slide::SPEC));
        a.apply_input();
        a
    }

    /// No bus, no mixer: the audio processor reads nothing (tests feed it through `sh.source` and a bus of their own
    /// via `with_bus`).
    pub fn bare() -> BuskerApp {
        let sh = Arc::new(Shared::new());
        let w = Wiring { sh: Arc::clone(&sh), bus: None, bus_out: None, mix: None, rack: None };
        BuskerApp::build(sh, Some(w), None, NO_SOURCE)
    }

    /// No mixer, but an audio bus to listen to (the tests publish their own input on it).
    pub fn on_bus(bus: Arc<AudioBus>) -> BuskerApp {
        let sh = Arc::new(Shared::new());
        let w = Wiring { sh: Arc::clone(&sh), bus: Some(Arc::clone(&bus)), bus_out: None, mix: None, rack: None };
        BuskerApp::build(sh, Some(w), Some(bus), NO_SOURCE)
    }

    fn build(sh: Arc<Shared>, mut wiring: Option<Wiring>, bus: Option<Arc<AudioBus>>, own: usize) -> BuskerApp {
        // The rack exists only with a bus to listen on; the bare engine (no bus) has no slots.
        let rack = bus.as_ref().map(|b| crate::rack::Rack::new(Arc::clone(b)));
        if let (Some(w), Some(r)) = (wiring.as_mut(), rack.as_ref()) {
            w.rack = Some(r.mixer());
        }
        let mut a = BuskerApp {
            sh,
            wiring,
            rack,
            rack_ui: rackui::RackUi::default(),
            notes: None,
            rack_scenes: std::array::from_fn(|_| None),
            dial_scenes: std::array::from_fn(|_| dials::SceneDials::default()),
            chases: Vec::new(),
            dial_tick: 0,
            bus,
            own,
            input_sel: InputSel::Auto,
            slide: None,
            songs: (0..NSONG).map(Song::new).collect(),
            scenes: default_scenes(),
            cur_scene: 0,
            sent: [usize::MAX; NSTAGE],
            frames: 0,
            set_start: None,
            songs_done: 0,
            prev: [false; 16],
            held: [0; 16],
            hold_done: [false; 16],
            last_stomp: None,
            taps: Vec::new(),
            tuner: None,
            status: String::new(),
            status_age: 0,
            said_seen: 0,
            part_seen: 0,
        };
        a.load_song(0);
        a.recall_scene(0);
        a.send_stages();
        a
    }

    /// The apps a rack slot could take now: live bus outputs other than Busker's own and the hardware input.
    pub fn rack_candidates(&self) -> Vec<String> {
        let Some(b) = &self.bus else { return Vec::new() };
        (0..b.len()).filter(|i| *i != self.own && b.is_live(*i)).map(|i| b.source_name(i)).filter(|n| n != "Hardware input").collect()
    }

    /// A touch on the Perform screen (see `rackui`). A refusal is said on the status line.
    pub fn rack_touch(&mut self, code: i32, value: f32) {
        let cands = self.rack_candidates();
        let Some(rack) = self.rack.as_mut() else { return };
        if let Some(why) = self.rack_ui.command(rack, &cands, code, value) {
            self.say(why);
        }
    }

    /// The first note-bus instrument slot of the app in the selected rack slot: where its dials are published.
    fn dial_slot(&self) -> Option<usize> {
        let (app, _) = self.rack.as_ref()?.app(self.rack_ui.selected)?;
        self.notes.as_ref()?.slots_of(app).into_iter().next()
    }

    /// Every dial the selected app publishes: (label, value, place on its range 0..1). Asking keeps the app built and
    /// publishing (see `NoteBus::instrument_settings`), so this is only called while the Focus screen is up.
    fn rack_dials(&self) -> Vec<(String, String, f32)> {
        let (Some(n), Some(slot)) = (self.notes.as_ref(), self.dial_slot()) else { return Vec::new() };
        let rows = n.instrument_settings(slot);
        let shapes = n.instrument_shapes(slot);
        rows.into_iter()
            .enumerate()
            .map(|(i, r)| {
                let pos = match shapes.get(i) {
                    Some(crate::app::RowShape::Slider(p)) => *p,
                    Some(crate::app::RowShape::Toggle(on)) => *on as u8 as f32,
                    Some(crate::app::RowShape::Choice(k, c)) => *k as f32 / (*c).max(2).saturating_sub(1) as f32,
                    _ => 0.0,
                };
                (r.label, r.value, pos.clamp(0.0, 1.0))
            })
            .collect()
    }

    /// The Route page's rows: Busker's own input first, then the note outputs of the apps in the rack, each with
    /// where it plays now. Returns (what, where now, note-source index) with the index None for the input row.
    fn route_rows(&self) -> Vec<(String, String, Option<usize>)> {
        let mut rows = vec![("Busker input".to_string(), self.input_label(), None)];
        let (Some(n), Some(rack)) = (self.notes.as_ref(), self.rack.as_ref()) else { return rows };
        let apps: Vec<&str> = (0..crate::rack::MAX_SLOTS).filter_map(|s| rack.app(s).map(|a| a.0)).collect();
        for (i, (name, owner, route)) in n.sources().into_iter().enumerate() {
            if apps.contains(&owner.as_str()) && rows.len() < rackui::ROUTES {
                rows.push((format!("{name} notes"), n.route_name(route.load(Relaxed)), Some(i)));
            }
        }
        rows
    }

    /// The RACK page's rows, one per slot (empty text for an empty slot): app, then role and where it is heard.
    fn rack_rows(&self) -> Vec<(String, String)> {
        let Some(r) = self.rack.as_ref() else { return Vec::new() };
        (0..crate::rack::MAX_SLOTS)
            .map(|s| match r.app(s) {
                Some((app, role)) => (format!("{}  {}", s + 1, app), format!("{} \u{b7} {}", role.label(), crate::rack::dest_label(r.dest(s)))),
                None => (String::new(), String::new()),
            })
            .collect()
    }

    /// The MIDI page's rows: every MIDI output port and which note outputs play it now.
    fn midi_rows(&self) -> Vec<(String, String)> {
        let Some(n) = self.notes.as_ref() else { return Vec::new() };
        let sources = n.sources();
        n.instruments()
            .into_iter()
            .filter(|(_, name, _)| name.starts_with("MIDI Out"))
            .take(rackui::ROUTES)
            .map(|(idx, name, _)| {
                let by: Vec<String> = sources.iter().filter(|(_, _, route)| route.load(Relaxed) == idx).map(|(s, _, _)| s.clone()).collect();
                (name, if by.is_empty() { "not played".to_string() } else { format!("played by {}", by.join(", ")) })
            })
            .collect()
    }

    /// The SET page's rows: the eight songs, the one loaded marked.
    fn song_rows(&self) -> Vec<(String, String)> {
        let now = self.song();
        self.songs
            .iter()
            .enumerate()
            .map(|(k, s)| {
                let label = format!("{}SONG {}", if k == now { "\u{25b6} " } else { "" }, k + 1);
                (label, format!("{:.0} BPM \u{b7} {} \u{b7} bass {}", s.tempo, STYLES[(s.style as usize).min(STYLES.len() - 1)], BSTYLES[(s.bstyle as usize).min(BSTYLES.len() - 1)]))
            })
            .collect()
    }

    /// What the Perform screen draws.
    pub fn rack_view(&self) -> Option<rackui::RackView> {
        let dials = if self.rack_ui.focus { self.rack_dials() } else { Vec::new() };
        let route: Vec<(String, String)> = match self.rack_ui.tab {
            2 => self.route_rows().into_iter().map(|r| (r.0, r.1)).collect(),
            4 => self.song_rows(),
            1 => self.rack_rows(),
            3 => self.midi_rows(),
            _ => Vec::new(),
        };
        self.rack.as_ref().map(|r| self.rack_ui.view(r, &self.rack_candidates(), &dials, &route))
    }

    pub fn with_slide(mut self) -> Self {
        self.slide = Some(Slide::new(&slide::SPEC));
        self
    }

    pub fn say(&mut self, s: impl Into<String>) {
        self.status = s.into();
        self.status_age = 0;
    }

    // ------------------------------------------------------------------------------------------ input

    fn input_options(&self) -> Vec<InputSel> {
        let mut v = vec![InputSel::Auto, InputSel::Test];
        if let Some(b) = &self.bus {
            v.extend((0..b.len()).filter(|i| *i != self.own && b.is_live(*i)).map(InputSel::Bus));
        }
        v
    }

    fn apply_input(&mut self) {
        let src = match self.input_sel {
            InputSel::Auto => match &self.bus {
                Some(b) => {
                    let h = crate::apps::voice_kit::hardware_input(b);
                    if h == self.own { NO_SOURCE } else { h }
                }
                None => NO_SOURCE,
            },
            InputSel::Test => TEST_INPUT,
            InputSel::Bus(s) => s,
        };
        self.sh.source.store(src, Relaxed);
    }

    pub fn input_label(&self) -> String {
        match self.input_sel {
            InputSel::Auto => {
                if self.sh.source.load(Relaxed) == NO_SOURCE { "AUTO: NO INPUT".into() } else { "AUTO: AUDIO IN".into() }
            }
            InputSel::Test => "TEST GUITAR".into(),
            InputSel::Bus(s) => self.bus.as_ref().map_or("NONE".into(), |b| b.source_name(s).to_uppercase()),
        }
    }

    /// Picks the built-in test guitar (or a bus source) as the input. Tests and the preview use it.
    pub fn set_test_input(&mut self) {
        self.input_sel = InputSel::Test;
        self.apply_input();
    }

    pub fn set_bus_input(&mut self, bus: Arc<AudioBus>, idx: usize) {
        self.bus = Some(bus);
        self.input_sel = InputSel::Bus(idx);
        self.apply_input();
    }

    // ------------------------------------------------------------------------------------------ songs, parts, scenes

    pub fn song(&self) -> usize {
        self.sh.geti(C_SONG).min(NSONG - 1)
    }

    /// Loads song `k`'s tempo, groove, kit, Shadow and bass figure into the settings and its parts into the engine.
    pub fn load_song(&mut self, k: usize) {
        let k = k.min(NSONG - 1);
        self.sh.set(C_SONG, k as f32);
        let s = self.songs[k].clone();
        if !self.sh.st.locked.load(Relaxed) {
            self.sh.set(C_TEMPO, s.tempo);
        }
        self.sh.set(C_STYLE, s.style as f32);
        self.sh.set(C_KIT, s.kit as f32);
        self.sh.set(C_SHADOW, s.shadow as f32);
        self.sh.set(C_BSTYLE, s.bstyle as f32);
        self.push_parts();
    }

    fn push_parts(&self) {
        let s = &self.songs[self.song()];
        for (k, p) in s.parts.iter().enumerate() {
            self.sh.part_drums[k].store(p.drums, Relaxed);
            self.sh.part_mask[k].store(p.loops, Relaxed);
            self.sh.part_rec[k].store(p.rec, Relaxed);
        }
    }

    fn sel_part(&self) -> usize {
        self.sh.geti(C_PART).min(NPART - 1)
    }

    pub fn recall_scene(&mut self, k: usize) {
        let k = k.min(NSCENE - 1);
        self.cur_scene = k;
        self.sh.set(C_SCENE, k as f32);
        for (j, c) in scene_ctls().enumerate() {
            self.sh.v[c].set(self.scenes[k][j]);
        }
        self.send_stages();
        // A scene that has its own rack brings it back; one never edited leaves the rack as it is.
        if let (Some(st), Some(rack)) = (self.rack_scenes[k].clone(), self.rack.as_mut()) {
            let missing = rack.apply(&st);
            if !missing.is_empty() {
                self.say(format!("MISSING: {}", missing.join(", ").to_uppercase()));
            }
        }
        self.start_dial_chases(k);
    }

    /// Queues the walk of every rack app's dials back to the places scene `k` stored for them.
    fn start_dial_chases(&mut self, k: usize) {
        self.chases.clear();
        let Some(rack) = self.rack.as_ref() else { return };
        for s in 0..crate::rack::MAX_SLOTS {
            if let Some((app, _)) = rack.app(s) {
                if let Some(places) = self.dial_scenes[k].get(app) {
                    // the tolerance is filled in from the published shape once the app has published
                    let c = places.iter().map(|p| dials::Chase::new(*p, 0.0)).collect();
                    self.chases.push((app.to_string(), c, 0));
                }
            }
        }
    }

    /// Each tick: remembers the dials the Focus screen shows in the scene in use, and clicks any dial that is
    /// being walked back to its stored place one step closer.
    fn dial_upkeep(&mut self) {
        let Some(n) = self.notes.clone() else { return };
        self.dial_tick = self.dial_tick.wrapping_add(1);
        let mut chases = std::mem::take(&mut self.chases);
        chases.retain_mut(|(app, list, age)| {
            *age += 1;
            let Some(slot) = n.slots_of(app).into_iter().next() else { return false };
            let rows = n.instrument_settings(slot);
            let shapes = n.instrument_shapes(slot);
            if rows.is_empty() || shapes.len() < list.len() {
                return *age < 240;
            }
            for (i, c) in list.iter_mut().enumerate() {
                let (pos, tol) = place_of(shapes.get(i));
                let Some(pos) = pos else { c.done = true; continue };
                if c.tol == 0.0 {
                    c.tol = tol;
                }
                let d = c.step(pos);
                if d != 0 {
                    n.adjust_instrument_setting(slot, i, d);
                }
            }
            !list.iter().all(|c| c.done) && *age < 1200
        });
        self.chases = chases;
        // While Focus shows an app's dials (and nothing is being walked), keep what they say in the scene.
        if self.rack_ui.focus && self.chases.is_empty() && self.dial_tick % 8 == 0 {
            if let (Some(slot), Some((app, _))) = (self.dial_slot(), self.rack.as_ref().and_then(|r| r.app(self.rack_ui.selected))) {
                let places: Vec<f32> = n.instrument_shapes(slot).iter().map(|sh| place_of(Some(sh)).0.unwrap_or(dials::NONE)).collect();
                let app = app.to_string();
                self.dial_scenes[self.cur_scene].put(&app, places);
            }
        }
    }

    /// Keeps the rack as it is now in the scene in use (called after every rack edit).
    fn keep_rack_in_scene(&mut self) {
        if let Some(r) = self.rack.as_ref() {
            self.rack_scenes[self.cur_scene] = Some(r.state());
        }
    }

    /// Hands every stage whose pedal changed a newly built one.
    fn send_stages(&mut self) {
        let sr = self.sh.rate.get();
        for s in 0..NSTAGE {
            let t = self.sh.geti(STAGE_T[s]);
            if t != self.sent[s] {
                let msg = fx::build(s, t, sr);
                if let Ok(mut b) = self.sh.inbox[s].lock() {
                    *b = Some(msg);
                }
                self.sent[s] = t;
            }
            // what the audio thread handed back is dropped here, never there
            if let Ok(mut r) = self.sh.retired[s].try_lock() {
                r.take();
            }
        }
    }

    /// The live scene follows every edit.
    fn keep_scene(&mut self) {
        let k = self.cur_scene;
        for (j, c) in scene_ctls().enumerate() {
            self.scenes[k][j] = self.sh.get(c);
        }
    }

    // ------------------------------------------------------------------------------------------ the footswitch and pads

    fn push(&self, c: Cmd) {
        self.sh.cmds.push(c);
    }

    /// The one footswitch (pad 6 or SELECT).
    pub fn stomp(&mut self) {
        if self.set_start.is_none() {
            self.set_start = Some(self.frames);
        }
        if self.sh.st.ended.load(Relaxed) {
            // the song is over: this stomp starts the next one
            self.songs_done += 1;
            let next = (self.song() + 1) % NSONG;
            self.load_song(next);
            self.push(Cmd::NewSong);
            self.push(Cmd::Stomp);
            self.last_stomp = Some(self.frames);
            self.say(format!("SONG {}", next + 1));
            return;
        }
        if let Some(t) = self.last_stomp {
            if self.frames.saturating_sub(t) <= DOUBLE_FRAMES {
                self.push(Cmd::StopStart { revert: true });
                self.last_stomp = None;
                return;
            }
        }
        self.push(Cmd::Stomp);
        self.last_stomp = Some(self.frames);
    }

    fn tap(&mut self) {
        let f = self.frames;
        self.taps.retain(|t| f.saturating_sub(*t) < (2.0 * FPS) as u64);
        self.taps.push(f);
        if self.taps.len() < 2 {
            return;
        }
        if self.sh.st.locked.load(Relaxed) {
            self.say("THE LOOPS HOLD THE TEMPO");
            return;
        }
        let span = (self.taps[self.taps.len() - 1] - self.taps[0]) as f32 / (self.taps.len() - 1) as f32;
        if span > 0.0 {
            let bpm = 60.0 * FPS / span;
            self.set_ctl(C_TEMPO, bpm);
            self.say(format!("TEMPO {:.0}", self.sh.get(C_TEMPO)));
        }
    }

    fn pads(&mut self, grid: &[bool; 16]) {
        for i in 0..16 {
            let down = grid[i] && !self.prev[i];
            let up = !grid[i] && self.prev[i];
            if grid[i] {
                self.held[i] += 1;
            }
            if down {
                self.held[i] = 0;
                self.hold_done[i] = false;
                match i {
                    0..=4 => {
                        self.push(Cmd::Part(i as u8));
                        self.say(format!("{} AT THE BAR", PARTS[i]));
                    }
                    5 => self.stomp(),
                    7 => self.tap(),
                    12..=14 => {
                        self.recall_scene(i - 12);
                        self.say(format!("SCENE {}", SCENES[i - 12]));
                    }
                    15 => {
                        self.push(Cmd::Fill);
                        self.say("FILL");
                    }
                    _ => {}
                }
            }
            if grid[i] && self.held[i] >= HOLD_FRAMES && !self.hold_done[i] {
                self.hold_done[i] = true;
                match i {
                    6 => {
                        let t = self.sh.st.armed.load(Relaxed);
                        if (t as usize) < TRACKS {
                            self.push(Cmd::Clear(t));
                            self.say(format!("TRACK {} CLEARED", t + 1));
                        }
                    }
                    7 => {
                        self.set_start = None;
                        self.songs_done = 0;
                        self.say("SET CLOCK RESET");
                    }
                    8..=11 => {
                        let t = (i - 8) as u8;
                        self.push(Cmd::Arm(t));
                        self.sh.set(C_TRACK, t as f32);
                        self.say(format!("NEXT TAKE ON TRACK {}", t + 1));
                    }
                    _ => {}
                }
            }
            if up && !self.hold_done[i] {
                match i {
                    6 => self.push(Cmd::Undo(255)),
                    8..=11 => self.push(Cmd::Mute((i - 8) as u8)),
                    _ => {}
                }
            }
            self.prev[i] = grid[i];
        }
    }

    /// Everything that is not the pads: the tuner, the engine's news, the part's scene, the pedals.
    fn upkeep(&mut self) {
        self.frames += 1;
        self.status_age += 1;
        if self.status_age > 180 {
            self.status.clear();
        }
        let ser = self.sh.st.said_serial.load(Relaxed);
        if ser != self.said_seen {
            self.said_seen = ser;
            let k = self.sh.st.said.load(Relaxed) as usize;
            if let Some(s) = SAID.get(k) {
                if !s.is_empty() {
                    self.say(*s);
                }
            }
        }
        let part = self.sh.st.part.load(Relaxed);
        if part != self.part_seen {
            self.part_seen = part;
            let sc = self.songs[self.song()].parts[(part as usize).min(NPART - 1)].scene as usize;
            if sc != self.cur_scene {
                self.recall_scene(sc);
            }
        }
        if self.sh.st.running.load(Relaxed) && self.set_start.is_none() {
            self.set_start = Some(self.frames);
        }
        if self.frames % 4 == 0 {
            let x = self.sh.tuner_tail(crate::apps::amp_neural::tuner::NEEDED);
            self.tuner = crate::apps::amp_neural::tuner::detect(&x, self.sh.rate.get(), self.sh.get(C_REF)).filter(|p| p.clarity > 0.8);
        }
        self.send_stages();
        self.keep_scene();
    }

    pub fn set_secs(&self) -> f32 {
        self.set_start.map_or(0.0, |s| self.frames.saturating_sub(s) as f32 / FPS)
    }

    // ------------------------------------------------------------------------------------------ the settings

    pub fn track_bars(&self, t: usize) -> f32 {
        let bar = self.sh.st.bar.load(Relaxed).max(1) as f32;
        self.sh.st.track_len[t].load(Relaxed) as f32 / bar
    }

    /// Sets a setting with everything that follows from it.
    pub fn set_ctl(&mut self, i: usize, v: f32) {
        if i >= N {
            return;
        }
        let d = &DEFS[i];
        match i {
            C_SOURCE => {
                let opts = self.input_options();
                let k = (v.round().max(0.0) as usize).min(opts.len() - 1);
                self.input_sel = opts[k];
                self.apply_input();
            }
            C_TLEVEL => {
                let t = self.sh.geti(C_TRACK).min(TRACKS - 1);
                self.sh.st.track_level[t].set((v / 100.0).clamp(0.0, 1.0));
            }
            C_BARS => {
                let t = self.sh.geti(C_TRACK).min(TRACKS - 1) as u8;
                let now = self.track_bars(t as usize).max(1.0).log2().round();
                if v > now + 0.5 {
                    self.push(Cmd::Double(t));
                } else if v < now - 0.5 {
                    self.push(Cmd::Half(t));
                }
            }
            C_TEMPO if self.sh.st.locked.load(Relaxed) => self.say("THE LOOPS HOLD THE TEMPO"),
            C_SCENE => self.recall_scene(clamp_to(i, v) as usize),
            C_SONG => self.load_song(clamp_to(i, v) as usize),
            C_PSCENE | C_PDRUMS | C_PLOOPS | C_PREC => {
                let x = clamp_to(i, v) as u8;
                let (song, part) = (self.song(), self.sel_part());
                let p = &mut self.songs[song].parts[part];
                match i {
                    C_PSCENE => p.scene = x,
                    C_PDRUMS => p.drums = x,
                    C_PLOOPS => p.loops = x,
                    _ => p.rec = x,
                }
                self.push_parts();
            }
            C_NOTCHES => {
                if v < 0.5 || clamp_to(i, v) < self.notch_count() as f32 {
                    self.push(Cmd::ClearNotches);
                    self.say("NOTCHES CLEARED");
                }
            }
            _ => {
                let old = self.sh.get(i);
                self.sh.set(i, v);
                let new = self.sh.get(i);
                if let Show::Stage(s) = d.show {
                    if old != new {
                        // a new pedal: its knobs start where the pedal's own defaults are
                        if let Some(def) = stage_def(s, new as usize) {
                            let fk = face_knobs(def, STAGES[s].knobs);
                            for (n, ctl) in STAGE_K[s].iter().enumerate() {
                                if *ctl != usize::MAX && fk[n] != usize::MAX {
                                    self.sh.v[*ctl].set(def.ctls[fk[n]].def);
                                }
                            }
                        }
                        self.send_stages();
                    }
                }
                let song = self.song();
                let x = self.sh.get(i);
                match i {
                    C_TEMPO => self.songs[song].tempo = x,
                    C_STYLE => self.songs[song].style = x as u8,
                    C_KIT => self.songs[song].kit = x as u8,
                    C_SHADOW => self.songs[song].shadow = x as u8,
                    C_BSTYLE => self.songs[song].bstyle = x as u8,
                    _ => {}
                }
                // the scene in use keeps every change at once (a save made before the next frame has it too)
                if scene_ctls().any(|c| c == i) {
                    self.keep_scene();
                }
            }
        }
    }

    pub fn notch_count(&self) -> usize {
        self.sh.st.notch_hz.iter().filter(|h| h.get() > 0.0).count()
    }

    /// The value a setting stands at, in its own units (own settings computed).
    pub fn ctl_value(&self, i: usize) -> f32 {
        match i {
            C_SOURCE => {
                let opts = self.input_options();
                opts.iter().position(|o| *o == self.input_sel).unwrap_or(0) as f32
            }
            C_TLEVEL => self.sh.st.track_level[self.sh.geti(C_TRACK).min(TRACKS - 1)].get() * 100.0,
            C_BARS => self.track_bars(self.sh.geti(C_TRACK).min(TRACKS - 1)).max(1.0).log2().round().clamp(0.0, 4.0),
            C_PSCENE | C_PDRUMS | C_PLOOPS | C_PREC => {
                let p = self.songs[self.song()].parts[self.sel_part()];
                (match i {
                    C_PSCENE => p.scene,
                    C_PDRUMS => p.drums,
                    C_PLOOPS => p.loops,
                    _ => p.rec,
                }) as f32
            }
            C_NOTCHES => self.notch_count() as f32,
            _ => self.sh.get(i),
        }
    }

    fn range(&self, i: usize) -> (f32, f32) {
        let d = &DEFS[i];
        if i == C_SOURCE {
            (0.0, (self.input_options().len() - 1) as f32)
        } else {
            (d.lo, d.hi)
        }
    }

    pub fn label(&self, i: usize) -> String {
        let Some(d) = DEFS.get(i) else { return String::new() };
        if let Show::Knob(s, k) = d.show {
            if let Some(def) = stage_def(s, self.sh.geti(STAGE_T[s])) {
                let fk = face_knobs(def, STAGES[s].knobs);
                if fk[k] != usize::MAX {
                    let n = def.ctls[fk[k]].name.to_lowercase();
                    let mut c = n.chars();
                    let cap = c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default();
                    return format!("{} {}", STAGES[s].name, cap);
                }
            }
        }
        d.label.to_string()
    }

    pub fn value(&self, i: usize) -> String {
        let Some(d) = DEFS.get(i) else { return String::new() };
        let v = self.ctl_value(i);
        match (i, d.show) {
            (C_SOURCE, _) => self.input_label(),
            (C_TRACK, _) => format!("{}", v as usize + 1),
            (C_TLEVEL, _) => pct(v),
            (C_BARS, _) => {
                let t = self.sh.geti(C_TRACK).min(TRACKS - 1);
                if self.sh.st.track_len[t].load(Relaxed) == 0 || self.sh.st.bar.load(Relaxed) == 0 {
                    "-".into()
                } else {
                    format!("{:.0} BAR{}", self.track_bars(t), if self.track_bars(t) >= 1.5 { "S" } else { "" })
                }
            }
            (C_SONG, _) => format!("SONG {}", v as usize + 1),
            (C_PART, _) => PARTS[(v as usize).min(NPART - 1)].to_string(),
            (C_PSCENE, _) => SCENES[(v as usize).min(2)].to_string(),
            (C_PDRUMS, _) => LEVELS[(v as usize).min(3)].to_string(),
            (C_PLOOPS, _) => mask_text(v as u8),
            (C_PREC, _) => if v < 0.5 { "ENDS SONG".into() } else { format!("TRACK {}", v as usize) },
            (C_NOTCHES, _) => if v < 0.5 { "NONE".into() } else { format!("{} SET", v as usize) },
            (C_TEMPO, _) => format!("{:.0} BPM", v),
            (_, Show::Pct) => pct(v),
            (_, Show::Db) => format!("{v:+.1} dB"),
            (_, Show::Hz) => format!("{v:.0} Hz"),
            (_, Show::Bpm) => format!("{v:.0} BPM"),
            (_, Show::Beats) => format!("{v:.0} BEAT{}", if v > 1.5 { "S" } else { "" }),
            (_, Show::Pick(names)) => names[(v.round().max(0.0) as usize).min(names.len() - 1)].to_string(),
            (_, Show::Stage(s)) => stage_def(s, v as usize).map_or("OFF".into(), |def| def.name.to_uppercase()),
            (_, Show::Knob(s, k)) => match stage_def(s, self.sh.geti(STAGE_T[s])) {
                Some(def) => {
                    let fk = face_knobs(def, STAGES[s].knobs);
                    if fk[k] != usize::MAX { def.ctls[fk[k]].text(v) } else { "-".into() }
                }
                None => "-".into(),
            },
            _ => format!("{v:.0}"),
        }
    }

    pub fn norm(&self, i: usize) -> f32 {
        let (lo, hi) = self.range(i);
        if hi <= lo {
            return 0.0;
        }
        ((self.ctl_value(i) - lo) / (hi - lo)).clamp(0.0, 1.0)
    }

    pub fn stepped(&self, i: usize) -> bool {
        let d = &DEFS[i];
        let (lo, hi) = self.range(i);
        matches!(d.show, Show::Pick(_) | Show::Stage(_) | Show::Own) || (hi - lo) / d.step <= 12.0
    }

    pub fn steps(&self, i: usize) -> usize {
        let (lo, hi) = self.range(i);
        ((hi - lo) / DEFS[i].step).round() as usize + 1
    }

    pub fn edit(&mut self, i: usize, delta: i32) {
        if i >= N || delta == 0 {
            return;
        }
        let v = self.ctl_value(i);
        let (lo, hi) = self.range(i);
        self.set_ctl(i, (v + delta as f32 * DEFS[i].step).clamp(lo, hi));
    }

    pub fn reset(&mut self, i: usize) {
        if i >= N {
            return;
        }
        match i {
            C_SOURCE => {
                self.input_sel = InputSel::Auto;
                self.apply_input();
            }
            C_BARS => {}
            _ => self.set_ctl(i, DEFS[i].def),
        }
    }

    pub fn set_norm(&mut self, i: usize, n: f32) {
        if i >= N {
            return;
        }
        let n = if n.is_finite() { n.clamp(0.0, 1.0) } else { 0.0 };
        let (lo, hi) = self.range(i);
        self.set_ctl(i, lo + n * (hi - lo));
    }

    // ------------------------------------------------------------------------------------------ the slide

    fn slide_live(&self) -> Live {
        slide::live(self)
    }

    fn slide_with<R>(&mut self, f: impl FnOnce(&mut dyn PlayHost) -> R) -> R {
        f(self)
    }

    #[cfg(test)]
    pub fn set_slide_dir(&mut self, dir: std::path::PathBuf) {
        if let Some(s) = self.slide.as_mut() {
            s.set_dir(dir);
        }
    }

    pub fn running_now(&self) -> bool {
        self.sh.st.running.load(Relaxed)
    }
}

impl PlayHost for BuskerApp {
    fn kit_pads_play(&self, _layer: u8) -> bool {
        false
    }
    fn kit_control_count(&self) -> usize {
        N
    }
    fn kit_label(&self, i: usize) -> String {
        self.label(i)
    }
    fn kit_value(&self, i: usize) -> String {
        self.value(i)
    }
    fn kit_norm(&self, i: usize) -> Option<f32> {
        (i < N).then(|| self.norm(i))
    }
    fn kit_stepped(&self, i: usize) -> bool {
        i < N && self.stepped(i)
    }
    fn kit_steps(&self, i: usize) -> usize {
        if i < N && self.stepped(i) { self.steps(i) } else { 0 }
    }
    fn kit_edit(&mut self, i: usize, delta: i32) {
        self.edit(i, delta);
    }
    fn kit_reset(&mut self, i: usize) {
        self.reset(i);
    }
    fn kit_set_norm(&mut self, i: usize, v: f32) {
        self.set_norm(i, v);
    }
}

impl App for BuskerApp {
    crate::slide_app_hooks!();

    fn tick(&mut self, input: &Input) {
        self.rack_ui.out_channels = self.sh.st.out_channels.load(Relaxed) as usize;
        let stripped = if self.slide.is_some() { Slide::strip(input) } else { input.clone() };
        self.pads(&stripped.grid);
        if stripped.nav_select {
            self.stomp();
        }
        if self.slide.is_none() {
            if stripped.navigation_steps != 0 {
                let r = (self.sh.geti(C_TRACK) as i32 + stripped.navigation_steps.signum()).rem_euclid(TRACKS as i32);
                self.sh.set(C_TRACK, r as f32);
            }
        }
        self.upkeep();
        self.dial_upkeep();
        if let Some(mut s) = self.slide.take() {
            s.tick(self, input);
            self.slide = Some(s);
        }
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        Rectangle::new(Point::new(0, 0), Size::new(WIDTH as u32, HEIGHT as u32)).into_styled(PrimitiveStyle::with_fill(BG)).draw(fb).ok();
        Text::new(NAME, Point::new(16, 30), MonoTextStyle::new(&SPLEEN_16X32, INK)).draw(fb).ok();
        let ink = MonoTextStyle::new(&SPLEEN_6X12, INK);
        let dim = MonoTextStyle::new(&SPLEEN_6X12, DIM);
        let st = &self.sh.st;
        let s = self.set_secs() as u64;
        let lines = [
            format!("Set {:02}:{:02}:{:02}  Song {}/{}  Part {}", s / 3600, s / 60 % 60, s % 60, self.song() + 1, NSONG, PARTS[(st.part.load(Relaxed) as usize).min(4)]),
            format!("Chord {}  Shadow {}  Band {}", chord_name(st.chord.load(Relaxed)), SHADOWS[self.sh.geti(C_SHADOW).min(3)], if st.band_on.load(Relaxed) { "playing" } else { "waiting" }),
            (0..TRACKS).map(|t| format!("T{} {}", t + 1, T_NAMES[(st.track_state[t].load(Relaxed) as usize).min(4)])).collect::<Vec<_>>().join("  "),
            format!("Tempo {:.0}  Scene {}  Input {}", self.sh.get(C_TEMPO), SCENES[self.cur_scene], self.input_label()),
            self.status.clone(),
        ];
        for (i, l) in lines.iter().enumerate() {
            Text::new(l, Point::new(16, 60 + i as i32 * 16), ink).draw(fb).ok();
        }
        Text::new("Pads 1-5 parts, 6 STOMP, 7 undo, 8 tap, 9-12 tracks, 13-15 scenes, 16 fill", Point::new(16, 340), dim).draw(fb).ok();
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        self.wiring.take().map(|w| Box::new(engine::Proc { e: engine::Engine::new(w) }) as Box<dyn AudioProcessor>)
    }

    fn play_surface(&self) -> bool {
        true
    }
    fn owns_shoulders(&self) -> bool {
        true
    }
    fn needs_background_audio(&self) -> bool {
        // a busker's show keeps playing while the screen shows something else
        true
    }
    fn running(&self) -> Option<bool> {
        Some(self.running_now())
    }
    fn transport_action(&self) -> Option<&'static str> {
        Some(if self.running_now() { "STOP" } else { "PLAY" })
    }
    fn toggle_running(&mut self) {
        self.push(Cmd::StopStart { revert: false });
    }
    fn silence(&mut self) {
        self.sh.panic.fetch_add(1, Relaxed);
    }
    fn hint(&self) -> String {
        if self.slide.is_some() {
            return format!("{} - PAD 6 OR SELECT IS THE STOMP", crate::ui_kit::slide_kit::HINT);
        }
        "PAD 6 OR SELECT STOMPS \u{b7} PADS 1-5 PARTS \u{b7} 9-12 TRACKS \u{b7} 13-15 SCENES".into()
    }
    fn instrument_settings(&self) -> Vec<crate::app::Setting> {
        (0..N).map(|i| crate::app::Setting { label: self.label(i), value: self.value(i) }).collect()
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        (0..N).map(|i| (self.label(i), self.value(i), false)).collect()
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        self.edit(index, delta);
    }
    fn reset_row(&mut self, row: usize) -> bool {
        if row < N {
            self.reset(row);
            true
        } else {
            false
        }
    }
    fn take_open_request(&mut self) -> Option<String> { self.rack_ui.open_request.take() }
    fn slint_panel(&self) -> Option<(Vec<String>, Vec<f32>, Vec<String>)> {
        let v = self.rack_view()?;
        let st = &self.sh.st;
        let s = self.set_secs() as u64;
        let part = (st.part.load(Relaxed) as usize).min(4);
        let mut text = v.text;
        text.push(format!("S{} {} {:.0} \u{b7} {:02}:{:02}", self.song() + 1, PARTS[part], self.sh.get(C_TEMPO), s / 60 % 60, s % 60));
        // Fixed offsets, so every list is padded to its full length: 8 dials (label, value), then 8 route rows.
        let mut dials = v.dials;
        dials.resize(rackui::DIALS, (String::new(), String::new(), 0.0));
        let mut route = v.route;
        route.resize(rackui::ROUTES, (String::new(), String::new()));
        text.extend(dials.iter().flat_map(|d| [d.0.clone(), d.1.clone()]));
        text.extend(route.iter().flat_map(|d| [d.0.clone(), d.1.clone()]));
        let mut num = v.num;
        num.extend([part as f32, self.cur_scene as f32, v.focus as u8 as f32, v.page as f32, v.pages as f32]);
        num.extend(dials.iter().map(|d| d.2));
        num.push(v.tab as f32);
        Some((text, num, v.picker))
    }
    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        if !x.is_finite() {
            return;
        }
        let (code, v) = (x as i32, if y.is_finite() { y } else { 0.0 });
        // The footswitch row of the Perform screen does what the same pads do.
        match code {
            rackui::STOMP => self.stomp(),
            rackui::FILL => self.push(Cmd::Fill),
            c if (rackui::PART..rackui::PART + 5).contains(&c) => {
                let i = (c - rackui::PART) as usize;
                self.push(Cmd::Part(i as u8));
                self.say(format!("{} AT THE BAR", PARTS[i]));
            }
            c if (rackui::SCENE..rackui::SCENE + NSCENE as i32).contains(&c) => {
                let i = (c - rackui::SCENE) as usize;
                self.recall_scene(i);
                self.say(format!("SCENE {}", SCENES[i]));
            }
            c if (rackui::DIAL..rackui::DIAL + rackui::DIALS as i32).contains(&c) => {
                let idx = self.rack_ui.page * rackui::DIALS + (c - rackui::DIAL) as usize;
                if let (Some(n), Some(slot)) = (self.notes.as_ref(), self.dial_slot()) {
                    n.adjust_instrument_setting(slot, idx, v as i32);
                }
            }
            c if (rackui::ROUTE..rackui::ROUTE + rackui::ROUTES as i32).contains(&c) => {
                match self.route_rows().get((c - rackui::ROUTE) as usize) {
                    Some((_, _, None)) => self.edit(C_SOURCE, 1),
                    Some((_, _, Some(i))) => {
                        if let Some(n) = self.notes.as_ref() {
                            n.step_source(*i, 1);
                        }
                    }
                    None => {}
                }
            }
            c if (rackui::SONG..rackui::SONG + NSONG as i32).contains(&c) => {
                let k = (c - rackui::SONG) as usize;
                self.set_ctl(C_SONG, k as f32);
                self.say(format!("SONG {}", k + 1));
            }
            rackui::PAGE => {
                let pages = self.rack_dials().len().div_ceil(rackui::DIALS).max(1);
                self.rack_ui.page = (self.rack_ui.page as i32 + if v < 0.0 { -1 } else { 1 }).clamp(0, pages as i32 - 1) as usize;
            }
            _ => self.rack_touch(code, v),
        }
        // mute, solo, level, clear, picker and pick change the rack; selecting and the footswitch row do not
        if (rackui::MUTE..rackui::STOMP).contains(&code) || (rackui::ROLE..rackui::ROLE + 8).contains(&code) {
            self.keep_rack_in_scene();
        }
    }
    fn slint_extra(&mut self) -> SlintExtra {
        if self.slide.is_some() {
            return match crate::ui_kit::pan::rest_picture(self, 0) {
                Some(e) => SlintExtra::Screen(e),
                None => SlintExtra::None,
            };
        }
        SlintExtra::None
    }
    fn audio_input_source(&self, port: usize) -> Option<Option<usize>> {
        (port == 0).then(|| if let InputSel::Bus(s) = self.input_sel { Some(s) } else { None })
    }
    fn set_audio_input(&mut self, port: usize, source: Option<usize>) -> bool {
        if port != 0 {
            return false;
        }
        self.input_sel = match source {
            Some(s) if s != self.own => InputSel::Bus(s),
            _ => InputSel::Auto,
        };
        self.apply_input();
        true
    }
    fn on_exit(&mut self) {
        self.prev = [false; 16];
    }
    fn instance_params(&self) -> Vec<Param> {
        let mut v: Vec<Param> = (0..N)
            .filter(|i| !matches!(DEFS[*i].show, Show::Own) || matches!(*i, C_TRACK | C_SONG | C_PART))
            .map(|i| Param { label: DEFS[i].label.to_string(), value: self.value(i), norm: Some(((self.sh.get(i) - DEFS[i].lo) / (DEFS[i].hi - DEFS[i].lo).max(1e-6)).clamp(0.0, 1.0)) })
            .collect();
        for (k, s) in self.songs.iter().enumerate() {
            v.push(Param { label: format!("Busker song {}", k + 1), value: s.to_text(), norm: None });
        }
        for (k, sc) in self.scenes.iter().enumerate() {
            v.push(Param { label: format!("Busker scene {}", SCENES[k]), value: sc.iter().map(|x| format!("{x}")).collect::<Vec<_>>().join(" "), norm: None });
        }
        for (k, d) in self.dial_scenes.iter().enumerate() {
            if !d.0.is_empty() {
                if let Ok(json) = serde_json::to_string(d) {
                    v.push(Param { label: format!("Busker dials scene {}", SCENES[k]), value: json, norm: None });
                }
            }
        }
        for (k, st) in self.rack_scenes.iter().enumerate() {
            if let Some(json) = st.as_ref().and_then(|s| serde_json::to_string(s).ok()) {
                v.push(Param { label: format!("Busker rack scene {}", SCENES[k]), value: json, norm: None });
            }
        }
        v
    }
    fn restore_params(&mut self, saved: &[Param]) {
        for p in saved {
            if let (Some(i), Some(n)) = (DEFS.iter().position(|d| d.label == p.label), p.norm) {
                self.sh.set(i, DEFS[i].lo + n.clamp(0.0, 1.0) * (DEFS[i].hi - DEFS[i].lo));
            }
            if let Some(k) = p.label.strip_prefix("Busker song ").and_then(|k| k.parse::<usize>().ok()) {
                if let (Some(s), true) = (Song::from_text(&p.value), (1..=NSONG).contains(&k)) {
                    self.songs[k - 1] = s;
                }
            }
            if let Some(k) = p.label.strip_prefix("Busker dials scene ").and_then(|k| SCENES.iter().position(|s| *s == k)) {
                self.dial_scenes[k] = serde_json::from_str(&p.value).unwrap_or_default();
            }
            if let Some(k) = p.label.strip_prefix("Busker rack scene ").and_then(|k| SCENES.iter().position(|s| *s == k)) {
                self.rack_scenes[k] = serde_json::from_str(&p.value).ok();
            }
            if let Some(k) = p.label.strip_prefix("Busker scene ").and_then(|k| SCENES.iter().position(|s| *s == k)) {
                let v: Vec<f32> = p.value.split_whitespace().filter_map(|x| x.parse().ok()).collect();
                if v.len() == NSCENE_CTLS {
                    for (j, c) in scene_ctls().enumerate() {
                        self.scenes[k][j] = clamp_to(c, v[j]);
                    }
                }
            }
        }
        self.push_parts();
        let sc = self.sh.geti(C_SCENE);
        self.recall_scene(sc);
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    let mut a = BuskerApp::new(ctx.get(), ctx.get(), ctx.get());
    a.notes = ctx.try_get::<crate::note_bus::NoteBus>();
    Box::new(a)
}

/// An app with its slide up and no bus or mixer, for the slide's tests.
#[cfg(test)]
pub fn slide_test_app() -> BuskerApp {
    BuskerApp::bare().with_slide()
}

/// Where a published row sits on its own range (None for a name or readout) and how close counts as there.
fn place_of(shape: Option<&crate::app::RowShape>) -> (Option<f32>, f32) {
    use crate::app::RowShape::*;
    match shape {
        Some(Slider(p)) => (Some(*p), 0.02),
        Some(Toggle(on)) => (Some(*on as u8 as f32), 0.5),
        Some(Choice(k, c)) => (Some(*k as f32 / (*c).max(2).saturating_sub(1) as f32), 0.5 / (*c).max(2).saturating_sub(1) as f32),
        _ => (None, 0.0),
    }
}
