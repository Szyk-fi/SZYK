//! Scribble: the app for the platter, the small motorised disc where the joystick was (`crate::platter`).
//!
//! One screen, a rail of modes down the left, the platter in the middle. In every mode the two top rows of pads
//! are the eight tiles, the third row the four words, the bottom row the segmented control; the platter's disc on
//! the screen carries a dot that turns with the real one, and a finger on it turns the real platter (the motor
//! takes it where the finger goes), so everything can be done by touch alone.
//!
//! The modes are in `modes/` (one file each: what the screen thread does and what the audio thread plays), the
//! shared sounds in `sounds.rs`, the audio thread's frame in `engine.rs`, the screen's furniture in `ui.rs`.
//! docs/SCRIBBLE.md says what each mode does and what it cannot do; docs/PLATTER.md is the platter itself.
//!
//! Where there is no platter under the app (a host that runs none, the tests) it steps a stand-in of its own, the
//! same model the simulator runs, so the app behaves the same everywhere.

#![allow(dead_code)]

pub mod bank;
pub mod engine;
pub mod model;
pub mod modes;
pub mod shared;
pub mod slide;
pub mod sounds;
pub mod ui;

#[cfg(test)]
pub(crate) mod tests;

use crate::app::music_scales::ROOT_NAMES;
use crate::app::{App, Input, Param, RowShape, ScreenExtra, SlintExtra};
use crate::apps::pedalboard::canvas::Canvas;
use crate::audio::AudioProcessor;
use crate::apps::voice_kit::{self, SourceReader};
use crate::audio_bus::{AudioBus, NO_SOURCE};
use crate::clock::{Clock, Transport, TransportMode, TRANSPORT_ITEMS};
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::note_bus::{NoteBus, NoteOut, NoteRoute};
use crate::platter::{Motor, Port, Reading, Sim};
use crate::ui_kit::{self as kit, H, W};
use crate::util::AtomicF32;
use engine::Engine;
use model::*;
use modes::{Cx, Mode, Panel};
use shared::Shared;
use sounds::Sound;
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};
use ui::*;

pub const NAME: &str = "Scribble";
pub const ID: &str = "scribble";
pub const ROUTE_NAME: &str = "Scribble Step";
pub const STATUS_FRAMES: u32 = 90;
/// The torque the motor may use to take the platter where a finger on the screen's disc goes, mN m.
const FINGER_TORQUE: f32 = 6.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Row {
    /// What STEP's notes play: Scribble's own voice, or an instrument.
    Plays,
    /// A setting of that instrument, listed under Plays.
    Inst(usize),
    /// The sound on the platter.
    Sound,
    /// What REEL hears: a source of the audio bus.
    Source,
    P(usize),
}

/// The sounds that can go on the platter: the built-in ones, then the player's own files.
pub struct Library {
    files: Vec<PathBuf>,
    pub index: usize,
    pub current: Arc<Sound>,
    /// Every sound given to the audio thread that it may still be reading (see `Shared::put_sound`).
    kept: Vec<Arc<Sound>>,
}

impl Library {
    pub fn new(dir: Option<PathBuf>) -> Library {
        let files = dir.map(|d| sounds::scan(&d)).unwrap_or_default();
        Library { files, index: 0, current: Arc::clone(&sounds::builtins()[0]), kept: Vec::new() }
    }
    pub fn count(&self) -> usize {
        sounds::builtins().len() + self.files.len()
    }
    pub fn name_of(&self, i: usize) -> String {
        let b = sounds::builtins();
        if i < b.len() {
            b[i].name.clone()
        } else {
            self.files.get(i - b.len()).and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().to_uppercase()).unwrap_or_default()
        }
    }
    /// Puts sound `i` on the platter. A file that cannot be read leaves the sound as it was and says why.
    pub fn pick(&mut self, i: usize, sh: &Shared) -> Result<(), String> {
        let b = sounds::builtins();
        let i = i % self.count().max(1);
        let s = if i < b.len() { Arc::clone(&b[i]) } else { Arc::new(sounds::load(&self.files[i - b.len()])?) };
        self.kept.push(Arc::clone(&self.current));
        self.current = s;
        self.index = i;
        sh.put_sound(&self.current);
        Ok(())
    }
    pub fn pick_by_name(&mut self, name: &str, sh: &Shared) -> bool {
        match (0..self.count()).find(|i| self.name_of(*i).eq_ignore_ascii_case(name)) {
            Some(i) => self.pick(i, sh).is_ok(),
            None => false,
        }
    }
    /// Lets go of the sounds the audio thread has finished with.
    pub fn tidy(&mut self, sh: &Shared) {
        if !self.kept.is_empty() && sh.sound_ack.load(Relaxed) == sh.sound_gen.load(Relaxed) {
            self.kept.clear();
        }
    }
}

pub struct Wiring {
    pub sh: Arc<Shared>,
    pub transport: Arc<Transport>,
    pub mix_level: Arc<AtomicF32>,
    pub ext_mix_level: Arc<AtomicF32>,
    pub bus_mix: Arc<Mutex<Vec<f32>>>,
    pub device: Arc<Port>,
    pub own: Arc<Port>,
    pub reader: SourceReader,
    pub out: NoteOut,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Grab {
    None,
    Tile(usize),
    Disc,
    Other,
}

pub struct ScribbleApp {
    pub sh: Arc<Shared>,
    wiring: Option<Wiring>,
    pub transport: Arc<Transport>,
    pub modes: Vec<Box<dyn Mode>>,
    pub lib: Library,
    pub route: NoteRoute,
    /// The route's audio-thread end, where the app was built without audio wiring (the tests take it).
    pub note_out: Option<NoteOut>,
    bus: Option<Arc<AudioBus>>,
    modbus: Option<Arc<ModBus>>,
    /// Scribble's own AudioBus source (REEL must not listen to it).
    own_src: usize,
    /// What REEL hears.
    pub listen: usize,
    /// The device's platter, and the app's own stand-in for where there is none.
    device: Arc<Port>,
    pub own: Arc<Port>,
    pub sim: Sim,
    pub reading: Reading,
    pub motor: Motor,
    /// A finger turning the disc on the screen: the pointer's last angle and the angle the platter is taken to.
    finger: Option<(f64, f64)>,
    grab: Grab,
    down: bool,
    prev_grid: [bool; 16],
    pub rail_page: usize,
    mode_seen: i32,
    pub focus: usize,
    pub menu: bool,
    pub status: String,
    status_age: u32,
    armed: bool,
    preset_request: bool,
    last_select: u32,
    /// Ticked this frame (the app is on screen); `background_tick` keeps the stand-in turning when it is not.
    ticked: bool,
    pub frames: u32,
    /// The slide (`slide.rs`): the app as one long slide. `None` shows the older single screen (its own tests).
    pub slide: Option<slide::SlideState>,
}

/// Where the player's own sounds are read from. The tests read none (`samples/` is not in git).
fn samples_dir() -> Option<PathBuf> {
    if cfg!(test) {
        None
    } else {
        Some(PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/samples")))
    }
}

impl ScribbleApp {
    pub fn new(modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>, notes: Option<Arc<NoteBus>>, clock: Arc<Clock>) -> ScribbleApp {
        let (route, out) = NoteRoute::new(notes, ROUTE_NAME, ID, true);
        let (mix_level, ext_mix_level) = mixer.register(NAME, &modbus);
        let bus_mix = bus.register(NAME);
        bus_mix.lock().unwrap().reserve(16_384);
        let transport = Arc::new(Transport::new(clock));
        let sh = Arc::new(Shared::new());
        let (device, own) = (Port::shared(), Arc::new(Port::new()));
        let own_src = bus.index_of(NAME).unwrap_or(NO_SOURCE);
        let wiring = Wiring { sh: Arc::clone(&sh), transport: Arc::clone(&transport), mix_level, ext_mix_level, bus_mix, device: Arc::clone(&device), own: Arc::clone(&own), reader: SourceReader::new(Arc::clone(&bus)), out };
        let mut app = ScribbleApp::build(sh, transport, Some(wiring), route, device, own, samples_dir());
        // DIAL's eight wheels are sources on the mod bus from the start, so other apps can be given them
        for w in 0..modes::dial::WHEELS {
            modbus.declare_source(ID, &modes::dial::source_name(w));
        }
        app.bus = Some(bus);
        app.modbus = Some(modbus);
        app.own_src = own_src;
        app.slide = Some(slide::SlideState::new());
        app
    }

    /// An app with no audio wiring and no device platter (the tests build their own engine on its link).
    pub fn bare(clock: Arc<Clock>) -> ScribbleApp {
        let (route, out) = NoteRoute::new(None, ROUTE_NAME, ID, true);
        let mut app = ScribbleApp::build(Arc::new(Shared::new()), Arc::new(Transport::new(clock)), None, route, Arc::new(Port::new()), Arc::new(Port::new()), None);
        app.note_out = Some(out);
        app
    }

    fn build(sh: Arc<Shared>, transport: Arc<Transport>, wiring: Option<Wiring>, route: NoteRoute, device: Arc<Port>, own: Arc<Port>, dir: Option<PathBuf>) -> ScribbleApp {
        let lib = Library::new(dir);
        sh.put_sound(&lib.current);
        let sim = Sim::new();
        own.publish(sim.reading());
        ScribbleApp {
            sh,
            wiring,
            transport,
            modes: modes::all(),
            lib,
            route,
            note_out: None,
            bus: None,
            modbus: None,
            own_src: NO_SOURCE,
            listen: NO_SOURCE,
            device,
            own,
            sim,
            reading: Reading::default(),
            motor: Motor::OFF,
            finger: None,
            grab: Grab::None,
            down: false,
            prev_grid: [false; 16],
            rail_page: 0,
            mode_seen: -1,
            focus: 0,
            menu: false,
            status: String::new(),
            status_age: 0,
            armed: true,
            preset_request: false,
            last_select: 1000,
            ticked: false,
            frames: 0,
            slide: None,
        }
    }

    pub fn say(&mut self, s: impl Into<String>) {
        self.status = s.into();
        self.status_age = 0;
    }

    pub fn mode(&self) -> usize {
        self.sh.mode() as usize
    }

    pub fn set_mode(&mut self, m: usize) {
        self.sh.t.set(P_MODE, m.min(MODES - 1) as i32);
        self.rail_page = rail_page_of(MODES, self.mode());
    }

    /// Runs `f` on the mode on screen with what a mode is told, then does what the mode asked for.
    fn with_mode<R>(&mut self, shift: bool, f: impl FnOnce(&mut dyn Mode, &mut Cx) -> R) -> R {
        let sh = Arc::clone(&self.sh);
        let sound = Arc::clone(&self.lib.current);
        let source = self.source_name();
        let (beat, plays) = (self.transport.snap().beat, self.route.label());
        let mb = self.modbus.clone();
        let mut cx = Cx { sh: &sh, sound: &sound, shift, running: self.transport.running(), bpm: self.transport.bpm(), frames: self.frames, angle: self.reading.angle, say: None, sound_step: 0, source: &source, source_step: 0, beat, plays: &plays, route_step: 0, modbus: mb.as_deref() };
        let m = self.mode();
        let out = f(self.modes[m].as_mut(), &mut cx);
        let (say, step, src_step, route_step) = (cx.say.take(), cx.sound_step, cx.source_step, cx.route_step);
        if route_step != 0 {
            self.route.step(route_step.signum());
        }
        if step != 0 {
            self.step_sound(step);
        }
        if src_step != 0 {
            self.step_source(src_step);
        }
        if let Some(s) = say {
            self.say(s);
        }
        out
    }

    fn cx_view<R>(&self, f: impl FnOnce(&dyn Mode, &Cx) -> R) -> R {
        let source = self.source_name();
        let (beat, plays) = (self.transport.snap().beat, self.route.label());
        let mb = self.modbus.clone();
        let cx = Cx { sh: &self.sh, sound: &self.lib.current, shift: false, running: self.transport.running(), bpm: self.transport.bpm(), frames: self.frames, angle: self.reading.angle, say: None, sound_step: 0, source: &source, source_step: 0, beat, plays: &plays, route_step: 0, modbus: mb.as_deref() };
        f(self.modes[self.mode()].as_ref(), &cx)
    }

    /// What the disc says now: the large word, whether it is a numeral, the small line and its colour.
    pub fn cx_disc(&self) -> (String, bool, String, u32) {
        let r = self.reading;
        self.cx_view(|m, cx| m.disc(cx, &r))
    }

    pub fn panel(&self) -> Panel {
        let r = self.reading;
        self.cx_view(|m, cx| m.panel(cx, &r))
    }

    pub fn step_sound(&mut self, d: i32) {
        let n = self.lib.count() as i32;
        let i = (self.lib.index as i32 + d.signum()).rem_euclid(n.max(1)) as usize;
        match self.lib.pick(i, &self.sh) {
            Ok(()) => {
                // the cue points belong to the sound that was there
                for k in 0..4 {
                    self.sh.cues[k].set(if k == 0 { 0.0 } else { -1.0 });
                }
                for k in 0..8 {
                    self.sh.spots[k].set(-1.0);
                }
            }
            Err(e) => self.say(format!("CANNOT READ {}: {e}", self.lib.name_of(i))),
        }
    }

    /// The name of what REEL hears ("" for nothing).
    pub fn source_name(&self) -> String {
        match (&self.bus, self.listen) {
            (Some(bus), i) if i != NO_SOURCE => bus.source_name(i),
            _ => String::new(),
        }
    }

    pub fn step_source(&mut self, d: i32) {
        if let Some(bus) = &self.bus {
            self.listen = voice_kit::step_source(bus, self.listen, d, &[self.own_src]);
            self.sh.listen.store(self.listen, Relaxed);
        } else {
            self.say("NO AUDIO BUS HERE: NOTHING TO HEAR");
        }
    }

    pub fn toggle_play(&mut self) {
        self.transport.toggle();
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

    // ------------------------------------------------------------------ the rows

    pub fn label(&self, r: Row) -> String {
        match r {
            Row::Plays => "Plays".to_string(),
            Row::Inst(i) => format!("  {}", self.route.settings().get(i).map_or(String::new(), |s| s.label.clone())),
            Row::Sound => "Sound".to_string(),
            Row::Source => "Reel hears".to_string(),
            Row::P(i) => DEFS[i].label.to_string(),
        }
    }

    pub fn show(&self, i: usize) -> String {
        let v = self.sh.get(i);
        let pick = |names: &[&str]| names[(v.max(0) as usize).min(names.len() - 1)].to_string();
        match i {
            P_MODE => pick(&MODE_NAMES),
            P_ROOT => ROOT_NAMES[v.rem_euclid(12) as usize].to_string(),
            P_SCALE => pick(&SCALE_SHORT),
            P_TEMPO => format!("{v} BPM"),
            P_SYNC => TRANSPORT_ITEMS[(v.max(0) as usize).min(1)].to_string(),
            P_TORQUE => format!("{:.2} mN m", torque_of(v)),
            S_SPEED => pick(&SPEEDS),
            S_PITCH => format!("{:+.1}%", v as f32 / 10.0),
            S_CURVE => pick(&CURVES),
            S_FADE | R_FALL => format!("{v} MS"),
            R_CATCH => pick(&modes::reel::CATCH),
            R_RATE => format!("+{v}%"),
            C_MOTOR => pick(&modes::crank::MOTORS),
            C_TUNE => pick(&modes::crank::TUNE_NAMES),
            B_BODY => pick(&modes::bow::BODIES),
            B_GRIP => pick(&modes::bow::GRIPS),
            B_OCT => format!("{v:+}"),
            G_MOTOR => pick(&modes::grain::MOTORS),
            G_SIZE => format!("{v} MS"),
            G_DENS => format!("{v} A SECOND"),
            G_PITCH => format!("{v:+} SEMITONES"),
            ST_LEN => pick(&modes::step::LENGTHS),
            ST_OCT => format!("{v:+}"),
            D_FEEL => pick(&modes::dial::FEELS),
            D_TURN => modes::dial::TURNS[v.clamp(0, 3) as usize].0.to_string(),
            D_STEPS => format!("{v} STEPS"),
            J_LOOP => pick(&modes::juggle::LOOPS),
            J_QUANT => pick(&modes::juggle::QUANT),
            F_TURN => pick(&modes::flip::TURNS),
            F_RELEASE => format!("{v} MS"),
            RO_RATE => pick(&modes::roll::RATES),
            RO_BEND => format!("{v} SEMITONES"),
            RO_LATCH => pick(&modes::roll::PADS),
            RI_BARS => format!("{} BAR{}", pick(&modes::riser::BARS), if v == 0 { "" } else { "S" }),
            RI_TURNS => format!("{v} TURN{}", if v == 1 { "" } else { "S" }),
            RI_LETGO => pick(&modes::riser::LET_GO),
            PH_SRC => pick(&modes::phase::SOURCES),
            PH_LEN => format!("{v} STEPS"),
            PH_SPEED => pick(&modes::phase::SPEEDS),
            PH_DRIFT => if v == 0 { "OFF".to_string() } else { format!("{v} STEPS A MINUTE") },
            PH_PAN => pick(&modes::phase::PANS),
            PH_OCT => format!("{v:+}"),
            _ => format!("{v}%"),
        }
    }

    pub fn value(&self, r: Row) -> String {
        match r {
            Row::Plays => self.route.label(),
            Row::Inst(i) => self.route.settings().get(i).map_or(String::new(), |s| s.value.clone()),
            Row::Sound => self.lib.current.name.clone(),
            Row::Source => {
                let n = self.source_name();
                if n.is_empty() {
                    "NONE".to_string()
                } else {
                    n
                }
            }
            Row::P(i) => self.show(i),
        }
    }

    pub fn frac(&self, r: Row) -> f32 {
        match r {
            Row::Sound => self.lib.index as f32 / (self.lib.count().max(2) - 1) as f32,
            Row::Source | Row::Plays | Row::Inst(_) => 0.0,
            Row::P(i) => self.sh.t.norm(i),
        }
    }

    pub fn adjust(&mut self, r: Row, d: i32, coarse: bool) {
        if d == 0 {
            return;
        }
        match r {
            Row::Plays => self.route.step(d.signum()),
            Row::Inst(i) => self.route.adjust(i, d.signum()),
            Row::Sound => self.step_sound(d),
            Row::Source => self.step_source(d),
            Row::P(i) => {
                let n = if coarse && matches!(i, P_TEMPO | S_PITCH) { 5 } else { d.abs().min(8) };
                for _ in 0..n {
                    self.sh.t.nudge(i, d);
                }
                if i == P_MODE {
                    self.rail_page = rail_page_of(MODES, self.mode());
                    self.focus = 0;
                }
            }
        }
    }

    pub fn reset(&mut self, r: Row) {
        match r {
            Row::Sound => {
                if self.lib.index != 0 {
                    self.lib.index = 1;
                    self.step_sound(-1);
                }
            }
            Row::Plays => self.route.reset(),
            Row::Inst(_) => {}
            Row::Source => {
                self.listen = NO_SOURCE;
                self.sh.listen.store(NO_SOURCE, Relaxed);
            }
            Row::P(i) => self.sh.t.reset(i),
        }
    }

    /// The rows as the list view sees them: what STEP plays first (with that instrument's own settings under it),
    /// the sound, what REEL hears, then every setting of every finished mode.
    pub fn list(&self) -> Vec<Row> {
        let mut v = vec![Row::Plays];
        v.extend((0..self.route.settings().len()).map(Row::Inst));
        v.extend([Row::Sound, Row::Source]);
        v.extend((0..NP).map(Row::P));
        v
    }

    /// The settings sheet: the mode, the sound, the settings every mode shares, then those of the mode on screen.
    pub fn sheet(&self) -> Vec<Row> {
        let m = self.mode() as i32;
        let mut v = vec![Row::P(P_MODE), if m == M_REEL || m == M_RISER { Row::Source } else if m == M_STEP || m == M_ROLL { Row::Plays } else { Row::Sound }];
        v.extend((1..NP).filter(|i| mode_of(*i).is_none()).map(Row::P));
        v.extend((0..NP).filter(|i| mode_of(*i) == Some(m)).map(Row::P));
        v
    }

    pub fn pages(&self) -> usize {
        self.sheet().len().div_ceil(kit::ROWS_PER_PAGE).max(1)
    }
    pub fn page(&self) -> usize {
        (self.focus / kit::ROWS_PER_PAGE).min(self.pages() - 1)
    }
    pub fn row(&self) -> Row {
        let s = self.sheet();
        s[self.focus.min(s.len() - 1)]
    }
    fn page_rows(&self) -> Vec<Row> {
        let all = self.sheet();
        let a = self.page() * kit::ROWS_PER_PAGE;
        all[a..(a + kit::ROWS_PER_PAGE).min(all.len())].to_vec()
    }
    /// A sheet row's caption: a mode's row loses the mode's name (the title says which mode).
    fn sheet_label(&self, r: Row) -> String {
        match r {
            Row::P(i) if mode_of(i).is_some() => DEFS[i].label.split_once(' ').map_or(DEFS[i].label, |p| p.1).to_string(),
            _ => self.label(r),
        }
    }

    // ------------------------------------------------------------------ pads and touch

    /// One of the eight tiles goes down or comes up (a pad or a finger).
    pub fn tile(&mut self, k: usize, down: bool, shift: bool) {
        if down && !self.armed {
            return;
        }
        self.sh.press(k, down);
        self.with_mode(shift, |m, cx| m.pad(cx, k, down));
    }

    /// The sixteen pads: the two top rows are the tiles, the third row the four words, the bottom row the segments.
    pub fn pads(&mut self, grid: &[bool; 16], shift: bool) {
        for pad in 0..16 {
            let (down, was) = (grid[pad], self.prev_grid[pad]);
            if down == was {
                continue;
            }
            match pad {
                0..=7 => self.tile(pad, down, shift),
                8..=11 if down && self.armed => self.with_mode(shift, |m, cx| m.word(cx, pad - 8)),
                12..=15 if down && self.armed => {
                    let segs = self.panel().seg.len();
                    if pad - 12 < segs {
                        self.with_mode(shift, |m, cx| m.seg(cx, pad - 12));
                    }
                }
                _ => {}
            }
        }
        self.prev_grid = *grid;
    }

    fn pointer_angle(x: f32, y: f32) -> Option<f64> {
        let (dx, dy) = ((x - modes::CX) as f64, (y - modes::CY) as f64);
        // too near the middle the angle means nothing
        (dx.hypot(dy) >= 10.0).then(|| dx.atan2(-dy))
    }

    pub fn pointer(&mut self, x: f32, y: f32) {
        if x < 0.0 || y < 0.0 {
            if let Grab::Tile(k) = self.grab {
                self.tile(k, false, false);
            }
            self.down = false;
            self.grab = Grab::None;
            self.finger = None;
            return;
        }
        let first = !self.down;
        self.down = true;
        if !first {
            if self.grab == Grab::Disc {
                if let (Some((last, target)), Some(a)) = (self.finger, Self::pointer_angle(x, y)) {
                    let turn = std::f64::consts::TAU;
                    let d = (a - last + turn / 2.0).rem_euclid(turn) - turn / 2.0;
                    self.finger = Some((a, target + d));
                }
            }
            return;
        }
        let rows = self.page_rows().len();
        let segs = self.panel().seg.len();
        let Some(hit) = hits(self.menu, rows, MODES, segs).into_iter().find(|h| h.contains(x, y)) else {
            self.grab = Grab::Other;
            return;
        };
        self.grab = Grab::Other;
        match hit.id {
            HitId::Play => self.toggle_play(),
            HitId::Menu => self.menu = true,
            HitId::Rail(s) => match rail_mode(MODES, self.rail_page, s) {
                Some(m) => self.set_mode(m),
                None => self.rail_page = (self.rail_page + 1) % rail_pages(MODES),
            },
            HitId::Tile(k) => {
                if self.armed {
                    self.tile(k, true, false);
                    self.grab = Grab::Tile(k);
                }
            }
            HitId::Seg(k) => self.with_mode(false, |m, cx| m.seg(cx, k)),
            HitId::Word(k) => self.with_mode(false, |m, cx| m.word(cx, k)),
            HitId::FootPrev => self.with_mode(false, |m, cx| m.foot(cx, -1)),
            HitId::FootNext => self.with_mode(false, |m, cx| m.foot(cx, 1)),
            HitId::Disc => {
                if self.armed {
                    let a = Self::pointer_angle(x, y).unwrap_or(0.0);
                    self.finger = Some((a, self.reading.angle));
                    self.grab = Grab::Disc;
                }
            }
            HitId::Row(i) => {
                let g = self.page() * kit::ROWS_PER_PAGE + i;
                if self.focus == g {
                    let (rx, _, rw, _) = row_rect(i);
                    let r = self.row();
                    self.adjust(r, if x < (rx + rw / 2) as f32 { -1 } else { 1 }, false);
                } else {
                    self.focus = g.min(self.sheet().len() - 1);
                }
            }
            HitId::Page => self.focus = ((self.page() + 1) % self.pages()) * kit::ROWS_PER_PAGE,
            HitId::SheetPresets => self.preset_request = true,
            HitId::Close => self.menu = false,
        }
    }

    // ------------------------------------------------------------------ the frame

    /// The platter this tick: the device's when there is one, the app's own stand-in when there is none.
    fn read_platter(&mut self, input: &Input) {
        if input.platter.present {
            self.reading = input.platter;
            return;
        }
        let dev = self.device.reading();
        if dev.present {
            self.reading = dev;
            return;
        }
        self.sim.set_motor(self.motor);
        self.sim.advance(TICK_S);
        self.reading = self.sim.reading();
        self.own.publish(self.reading);
    }

    fn handle(&mut self, input: &Input) {
        self.armed = !input.performance_off;
        self.sh.armed.store(self.armed, Relaxed);
        self.read_platter(input);
        let m = self.mode() as i32;
        if m != self.mode_seen {
            if self.mode_seen >= 0 {
                let old = self.mode_seen as usize;
                let sh = Arc::clone(&self.sh);
                let sound = Arc::clone(&self.lib.current);
                let source = String::new();
                let (beat, plays) = (0.0, String::new());
                let mb = self.modbus.clone();
                let mut cx = Cx { sh: &sh, sound: &sound, shift: false, running: false, bpm: 0.0, frames: self.frames, angle: self.reading.angle, say: None, sound_step: 0, source: &source, source_step: 0, beat, plays: &plays, route_step: 0, modbus: mb.as_deref() };
                self.modes[old.min(MODES - 1)].leave(&mut cx);
            }
            self.mode_seen = m;
            self.with_mode(false, |md, cx| md.enter(cx));
        }
        let shift = input.shoulders[0];
        self.pads(&input.grid, shift);
        let hands = if self.armed { [input.hands[0].clamp(0.0, 1.0), input.hands[1].clamp(0.0, 1.0)] } else { [0.0; 2] };
        for h in 0..2 {
            self.sh.hands[h].set(hands[h]);
        }
        if input.shoulder_press[1] {
            self.menu = !self.menu;
        }
        if self.menu {
            let n = self.sheet().len();
            if input.navigation_steps != 0 {
                self.focus = (self.focus as i32 + input.navigation_steps.signum()).rem_euclid(n as i32) as usize;
            }
            self.focus = self.focus.min(n - 1);
            let r = self.row();
            if input.nav_select {
                if self.last_select < 40 {
                    let keep = self.sh.get(P_MODE);
                    for i in 0..NP {
                        self.sh.t.reset(i);
                    }
                    self.sh.t.set(P_MODE, keep);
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
            // the two scroll buttons (up and down): the mode; left and right: the stepped choice
            if input.navigation_steps != 0 {
                let next = (self.mode() as i32 + input.navigation_steps.signum()).rem_euclid(MODES as i32) as usize;
                self.set_mode(next);
            }
            if input.dial2() != 0 {
                let d = input.dial2().signum();
                self.with_mode(shift, |m, cx| m.foot(cx, d));
            }
            if input.dial1() != 0 {
                self.adjust(Row::P(P_TEMPO), input.dial1().signum(), false);
                self.say(format!("TEMPO: {}", self.show(P_TEMPO)));
            }
            if input.nav_select {
                self.toggle_play();
            }
        }
        self.last_select = self.last_select.saturating_add(1);
        let r = self.reading;
        let mut motor = self.with_mode(shift, |m, cx| m.frame(cx, &r, hands));
        if let Some((_, target)) = self.finger {
            // a finger on the screen's disc: the motor takes the platter where the finger goes
            motor.hold = Some(target);
            motor.torque = motor.torque.max(FINGER_TORQUE);
        }
        self.motor = motor.sane();
        self.sh.touched.store(self.armed && (r.touched || self.finger.is_some()), Relaxed);
        self.lib.tidy(&self.sh);
        let (sh, mb) = (Arc::clone(&self.sh), self.modbus.clone());
        for m in self.modes.iter_mut() {
            m.always(&sh, mb.as_deref());
        }
    }

    pub fn paint(&mut self) -> Vec<u8> {
        let mut c = Canvas::new(W as usize, H as usize);
        c.fill(kit::BG);
        if self.menu {
            let rows: Vec<(String, String, f32)> = self.page_rows().into_iter().map(|r| (self.sheet_label(r), self.value(r), self.frac(r))).collect();
            let rows: Vec<kit::SheetRow> = rows.iter().map(|r| kit::SheetRow { label: &r.0, value: &r.1, frac: r.2 }).collect();
            let page = format!("PAGE {}/{}", self.page() + 1, self.pages());
            kit::sheet(&mut c, &kit::Sheet { sub: "SCRIBBLE  \u{b7}", name: MODE_NAMES[self.mode()], accent: accent(), rows: &rows, focus: self.focus - self.page() * kit::ROWS_PER_PAGE, page: self.page(), pages: self.pages(), status: &self.status, words: [&page, "PRESETS", "", "CLOSE"] });
            return c.px;
        }
        let r = self.reading;
        let panel = self.panel();
        let (big, numeral, small, rgb) = self.cx_view(|m, cx| {
            m.art(&mut c, cx, &r);
            m.disc(cx, &r)
        });
        modes::draw_disc(&mut c, r.angle, &big, numeral, &small, rgb);
        paint_chrome(&mut c, &View { mode: self.mode(), rail_page: self.rail_page, panel: &panel, running: self.transport.running(), status: &self.status, armed: self.armed });
        c.px
    }

    pub fn lights(&self) -> [crate::led_output::PadColor; 16] {
        use crate::led_output::PadColor;
        let p = self.panel();
        let mut out = [PadColor::Off; 16];
        for k in 0..8 {
            out[k] = if p.tiles[k].on {
                PadColor::Green
            } else if p.tiles[k].dot.is_some() {
                PadColor::Blue
            } else {
                PadColor::Off
            };
        }
        for k in 0..4 {
            if p.words_on[k] {
                out[8 + k] = PadColor::Yellow;
            }
        }
        if let Some(k) = p.seg_on {
            out[12 + k.min(3)] = PadColor::Yellow;
        }
        out
    }

    /// Lets go of everything held: touches, pads, hands, the finger on the disc.
    fn let_go(&mut self) {
        if let Grab::Tile(k) = self.grab {
            self.tile(k, false, false);
        }
        for pad in 0..8 {
            if self.prev_grid[pad] {
                self.tile(pad, false, false);
            }
        }
        self.grab = Grab::None;
        self.down = false;
        self.finger = None;
        self.prev_grid = [false; 16];
        self.sh.lift_all();
    }

    fn extras(&self) -> Vec<Param> {
        let mut v = vec![Param { label: "Sound".into(), value: self.lib.current.name.clone(), norm: None }, Param { label: "Reel hears".into(), value: self.source_name(), norm: None }, Param { label: "Step plays".into(), value: self.route.label(), norm: None }];
        for m in self.modes.iter() {
            v.extend(m.extras(&self.sh));
        }
        v
    }
}

impl App for ScribbleApp {
    fn instance_params(&self) -> Vec<Param> {
        let mut v = self.sh.t.params(&[], |i| self.show(i));
        v.extend(self.extras());
        v
    }
    fn restore_params(&mut self, saved: &[Param]) {
        self.sh.t.restore(saved);
        self.apply_sync();
        if let Some(name) = saved.iter().find(|s| s.norm.is_none() && s.label == "Sound").map(|s| s.value.clone()) {
            if !name.eq_ignore_ascii_case(&self.lib.current.name) && !self.lib.pick_by_name(&name, &self.sh) {
                self.say(format!("SOUND {name} IS NOT HERE: KEPT {}", self.lib.current.name));
            }
        }
        if let Some(name) = saved.iter().find(|s| s.norm.is_none() && s.label == "Reel hears").map(|s| s.value.clone()) {
            self.listen = match &self.bus {
                Some(bus) if !name.is_empty() => bus.index_of(&name).filter(|i| *i != self.own_src).unwrap_or(NO_SOURCE),
                _ => NO_SOURCE,
            };
            self.sh.listen.store(self.listen, Relaxed);
        }
        if let Some(name) = saved.iter().find(|s| s.norm.is_none() && s.label == "Step plays") {
            self.route.set_by_label(&name.value);
        }
        let sh = Arc::clone(&self.sh);
        for m in self.modes.iter_mut() {
            m.restore(&sh, saved);
        }
        self.rail_page = rail_page_of(MODES, self.mode());
        self.focus = 0;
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
    fn platter(&self) -> Option<Motor> {
        Some(self.motor)
    }
    fn on_exit(&mut self) {
        self.let_go();
        self.menu = false;
    }
    fn on_performance_blur(&mut self) {
        self.let_go();
    }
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
        if port != 0 {
            return false;
        }
        self.listen = source.filter(|s| *s != self.own_src).unwrap_or(NO_SOURCE);
        self.sh.listen.store(self.listen, Relaxed);
        // a cable into Reel In is for REEL, the one mode that hears another app: it comes on screen, so the cable
        // is heard to do something (in any other mode the source would go on sounding as if nothing was patched)
        if self.listen != NO_SOURCE {
            self.set_mode(M_REEL as usize);
        }
        true
    }
    fn audio_input_source(&self, port: usize) -> Option<Option<usize>> {
        (port == 0).then(|| crate::audio_bus::source_opt(self.listen))
    }
    fn wants_fullscreen(&self) -> bool {
        self.slide.is_some()
    }
    fn wide(&self) -> Option<&'static crate::ui_kit::pan::WideSpec> {
        self.slide.as_ref().map(|_| slide::wide_for(self.slide_count()))
    }
    fn wide_modal(&self) -> bool {
        self.slide.is_some()
    }
    /// The slide draws its own position bar, and the platter is never the shell's to pan with: it is the instrument.
    fn wide_own_bar(&self) -> bool {
        self.slide.is_some()
    }
    fn paint_window(&mut self, _view_x: i32, _w: i32, _h: i32) -> Vec<u8> {
        self.slide_paint()
    }
    fn slint_pointer_wide(&mut self, x: f32, y: f32, _view_x: f32) -> bool {
        if self.slide.is_some() {
            self.slide_pointer(x, y)
        } else {
            self.pointer(x, y);
            true
        }
    }
    fn hint(&self) -> String {
        if self.slide.is_some() {
            return "PLATTER PLAYS \u{B7} TOP PADS TILES \u{B7} ROW 3 WORDS \u{B7} ROW 4 CHOICE \u{B7} R1 NEXT SECTION \u{B7} ON A SECTION OF ROWS: \u{2191}\u{2193} ROW, K2 VALUE".into();
        }
        if self.menu {
            "\u{2191}\u{2193} ROW \u{B7} \u{25C0}\u{25B6} VALUE \u{B7} SELECT RESETS \u{B7} R1 CLOSES".into()
        } else {
            "PLATTER PLAYS \u{B7} TOP PADS TILES \u{B7} ROW 3 WORDS \u{B7} ROW 4 CHOICE \u{B7} \u{2191}\u{2193} MODE \u{B7} SELECT PLAY \u{B7} R1 MENU".into()
        }
    }
    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        self.pointer(x, y);
    }
    fn slint_extra(&mut self) -> SlintExtra {
        let px = self.paint();
        SlintExtra::Screen(ScreenExtra { frame_rgba: px, width: W as u32, height: H as u32 })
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
                Row::Sound => RowShape::Plain,
                Row::Source => match &self.bus {
                    Some(bus) => voice_kit::source_shape(bus, self.listen, &[self.own_src]),
                    None => RowShape::Plain,
                },
                Row::Plays | Row::Inst(_) => RowShape::from_text(&self.value(*r), false),
            })
            .collect();
        crate::app::place_route_shapes(&mut shapes, &self.slint_rows(), &self.route.labelled_shapes());
        shapes
    }
    fn slint_selected(&self) -> usize {
        let r = self.row();
        self.list().iter().position(|x| *x == r).unwrap_or(0)
    }
    fn adjust_setting(&mut self, index: usize, delta: i32) {
        if let Some(r) = self.list().get(index).copied() {
            if let Some(g) = self.sheet().iter().position(|x| *x == r) {
                self.focus = g;
            }
            self.adjust(r, delta, delta.abs() > 1);
        }
    }
    /// A double tap on a row of the list: the row goes back to its default exactly (the play view's keys are the
    /// mode's own, so the shell's way of stepping a row back with them does not apply here).
    fn reset_row(&mut self, row: usize) -> bool {
        match self.list().get(row).copied() {
            Some(r) => {
                self.reset(r);
                if r == Row::P(P_MODE) {
                    self.rail_page = rail_page_of(MODES, self.mode());
                }
                true
            }
            None => false,
        }
    }
    fn grid_led_overlay(&self) -> [crate::led_output::PadColor; 16] {
        self.lights()
    }
    fn tick(&mut self, input: &Input) {
        self.frames = self.frames.wrapping_add(1);
        self.ticked = true;
        if !self.status.is_empty() {
            self.status_age += 1;
            if self.status_age > STATUS_FRAMES {
                self.status.clear();
            }
        }
        self.apply_sync();
        if self.slide.is_some() {
            let i2 = self.slide_tick(input);
            self.handle(&i2);
        } else {
            self.handle(input);
        }
    }
    /// Left running in the background with no device platter under it, the stand-in keeps turning as it was asked.
    fn background_tick(&mut self) {
        if !std::mem::take(&mut self.ticked) && self.transport.running() && !self.device.present() {
            self.sim.set_motor(self.motor);
            self.sim.advance(TICK_S);
            self.own.publish(self.sim.reading());
        }
    }
    fn draw(&mut self, fb: &mut FrameBuffer) {
        use embedded_graphics::mono_font::MonoTextStyle;
        use embedded_graphics::pixelcolor::Rgb565;
        use embedded_graphics::prelude::*;
        use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
        use embedded_graphics::text::Text;
        Rectangle::new(Point::new(0, 0), Size::new(WIDTH as u32, HEIGHT as u32)).into_styled(PrimitiveStyle::with_fill(Rgb565::new(0, 0, 0))).draw(fb).ok();
        let ink = Rgb565::new(28, 21, 5);
        Text::new(NAME, Point::new(16, 30), MonoTextStyle::new(&crate::spleen_fonts::SPLEEN_16X32, ink)).draw(fb).ok();
        let line = format!("{}  {:.1} RPM  {}", MODE_NAMES[self.mode()], self.reading.rpm(), if self.transport.running() { "RUNNING" } else { "STOPPED" });
        Text::new(&line, Point::new(16, 60), MonoTextStyle::new(&crate::spleen_fonts::SPLEEN_6X12, ink)).draw(fb).ok();
    }
    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        self.wiring.take().map(|w| Box::new(ScribbleProcessor::new(w)) as Box<dyn AudioProcessor>)
    }
}

pub struct ScribbleProcessor {
    w: Wiring,
    eng: Box<Engine>,
    l: Box<[f32]>,
    r: Box<[f32]>,
}

impl ScribbleProcessor {
    pub fn new(w: Wiring) -> ScribbleProcessor {
        ScribbleProcessor { w, eng: Engine::new(48_000.0), l: vec![0.0; engine::CHUNK].into_boxed_slice(), r: vec![0.0; engine::CHUNK].into_boxed_slice() }
    }
}

impl AudioProcessor for ScribbleProcessor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        let ch = channels.max(1);
        let frames = buffer.len() / ch;
        if frames == 0 || !sample_rate.is_finite() || sample_rate < 1000.0 {
            return;
        }
        self.eng.set_rate(sample_rate);
        let snap = self.w.transport.snap();
        let master = (self.w.mix_level.get() + self.w.ext_mix_level.get()).clamp(0.0, 2.0);
        let dev = self.w.device.reading();
        self.eng.begin(&self.w.sh, if dev.present { dev } else { self.w.own.reading() });
        // REEL and RISER are the modes that hear another app, and only while one is the mode on screen is that app's sound
        // taken (reading it is what takes it out of the Mixer, see docs/AUDIO_PATHS.md)
        let src: &[f32] = if matches!(self.w.sh.mode(), M_REEL | M_RISER) { self.w.reader.read(self.w.sh.listen.load(Relaxed)) } else { &[] };
        let mut done = 0;
        while done < frames {
            let n = (frames - done).min(engine::CHUNK);
            let sub = crate::clock::Snap { beat: snap.beat_at(done, sample_rate), ..snap };
            self.eng.run(&self.w.sh, &sub, src.get(done..).unwrap_or(&[]), &mut self.w.out, &mut self.l[..n], &mut self.r[..n]);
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
    Box::new(ScribbleApp::new(ctx.get(), ctx.get(), ctx.get(), ctx.try_get(), Clock::shared()))
}
