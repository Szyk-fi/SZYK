//! Etch: scratch patterns for the platter. Draw one, record one with your hands, or take one from the library; the
//! motor then performs it, turning the platter along the curve while the fader lane opens and shuts the sound.
//!
//! Two lanes over one to four bars: the platter's position (nodes joined by smooth or straight segments) and the
//! fader (gates). Four modes on a rail: DRAW, REC, PLAY and EDIT. HUMANISE (timing, drift, push, fader lag, ghosts, a
//! tired hand) is applied when a pattern is played, never to the pattern. docs/ETCH.md says what each does, how the
//! motor and the audio stay on the curve, and what was not checked.
//!
//! One clock: the transport's beat. The playhead on the screen, the fader table the audio thread reads, and the angle
//! the motor is asked for are all functions of that beat (`pos_abs`), so they cannot drift apart. The audio follows
//! the platter's real angle, so when the motor cannot keep up the sound is where the platter really is, and the screen
//! says so.

#![allow(dead_code)]

mod control;
pub mod edit;
pub mod engine;
mod frame;
pub mod humanise;
pub mod library;
pub mod model;
pub mod record;
pub mod shared;
pub mod ui;

pub use frame::EtchProcessor;

#[cfg(test)]
pub(crate) mod tests;

use crate::app::{App, Input, Param, RowShape, ScreenExtra, SlintExtra};
use crate::apps::pedalboard::canvas::Canvas;
use crate::apps::scribble::sounds::{self, Sound};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::clock::{Clock, Transport, TransportMode, TRANSPORT_ITEMS};
use crate::display::{FrameBuffer, HEIGHT, WIDTH};
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::platter::{Motor, Port, Reading, Sim};
use crate::ui_kit::{self as kit, H, W};
use crate::util::AtomicF32;
use edit::{Clip, History};
use engine::Engine;
use humanise::Humanise;
use model::*;
use shared::Shared;
use std::f64::consts::TAU;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};
use ui::*;

pub const NAME: &str = "Etch";
pub const ID: &str = "etch";
pub const STATUS_FRAMES: u32 = 90;
/// The screen is ticked this often; an app with no platter under it steps its own stand-in by this much a tick.
pub const TICK_S: f64 = 1.0 / 30.0;
/// A pad held this many frames saves the pattern into its slot (0.6 s); a shorter touch recalls.
pub const SAVE_FRAMES: u32 = 18;
/// The motor is flagged as not keeping up when the platter is further than this from where the curve says (radians,
/// 6 degrees), or when the curve asks for more torque than the limit.
pub const LAG_FLAG_RAD: f64 = 6.0 * std::f64::consts::PI / 180.0;
/// How long a flag stays up once it is raised, frames.
pub const LAG_HOLD_FRAMES: u32 = 12;
/// The torque the motor is given to stay out of the way while the platter is free (a slipmat) and its drag.
const FREE_TORQUE: f32 = 0.25;
const FREE_DRAG: f32 = 0.3;

// ---------------------------------------------------------------------------------------------- the tools

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Snap,
    Seg,
    Level,
    Fade,
    Delete,
    Clear,
    Undo,
    Redo,
    FaderHold,
    Overdub,
    Click,
    Simplify,
    Takes,
    Human,
    EachTake,
    NewTake,
    Torque,
    Chain,
    Swing,
    SlotPrev,
    SlotNext,
    Quant,
    Stretch,
    Squash,
    Reverse,
    Copy,
    Paste,
    More,
    Up,
    Down,
    Double,
    Halve,
    ChainAdd,
    Save,
}

/// The eight tools of a mode (EDIT has two pages).
pub fn tools_of(mode: i32, page: usize) -> [Tool; 8] {
    use Tool::*;
    match mode {
        M_DRAW => [Snap, Seg, Level, Fade, Delete, Clear, Undo, Redo],
        M_REC => [FaderHold, Overdub, Click, Simplify, Takes, Undo, Redo, Clear],
        M_PLAY => [Human, EachTake, NewTake, Torque, Chain, Swing, SlotPrev, SlotNext],
        _ => {
            if page % 2 == 0 {
                [Quant, Stretch, Squash, Reverse, Copy, Paste, Undo, More]
            } else {
                [Up, Down, Double, Halve, ChainAdd, Save, Redo, More]
            }
        }
    }
}

pub const TORQUES: [i32; 4] = [25, 50, 75, 100];
pub const LEVELS: [f32; 3] = [1.0, 0.66, 0.33];
pub const RAMPS: [f32; 4] = [0.0, 0.05, 0.12, 0.25];
pub const SWINGS: [u8; 5] = [0, 10, 20, 30, 40];
/// One step of UP and DOWN, turns.
pub const TRANSPOSE: f32 = 0.125;
pub const STRETCH: f32 = 1.5;

// ---------------------------------------------------------------------------------------------- what is played

/// One pattern of what is being played, as this take has it.
pub struct Part {
    pub start: f32,
    pub pat: Pattern,
    pub r: Rendered,
}

/// What is played from the start of a loop to its end: one pattern, or the four of a chain one after the other.
pub struct Seq {
    pub parts: Vec<Part>,
    pub total: f32,
    cum: Vec<f32>,
    /// How far the position has gone by the end of the loop, turns (what the next loop begins with added).
    pub shift: f32,
}

impl Seq {
    pub fn build(pats: &[Pattern], h: &Humanise, take: u32) -> Seq {
        let total: f32 = pats.iter().map(|p| p.len()).sum();
        let total_bars = (total / BEATS_PER_BAR).max(1.0);
        let mut parts = Vec::with_capacity(pats.len());
        let mut start = 0.0;
        for p in pats {
            let age = take as f32 * total_bars + start / BEATS_PER_BAR;
            parts.push(Part { start, r: humanise::apply(p, h, take, age), pat: p.clone() });
            start += p.len();
        }
        let mut cum = vec![0.0f32; parts.len()];
        for k in 1..parts.len() {
            cum[k] = cum[k - 1] + parts[k - 1].r.pos(parts[k - 1].pat.len()) - parts[k].r.pos(0.0);
        }
        let shift = parts.last().map_or(0.0, |l| cum[parts.len() - 1] + l.r.pos(l.pat.len())) - parts.first().map_or(0.0, |f| f.r.pos(0.0));
        Seq { parts, total, cum, shift }
    }
    pub fn part_index(&self, phase: f32) -> usize {
        self.parts.iter().rposition(|p| p.start <= phase + 1e-6).unwrap_or(0)
    }
    /// The position (turns) at `phase` beats into the loop: continuous from one pattern to the next.
    pub fn pos(&self, phase: f32) -> f32 {
        let k = self.part_index(phase);
        self.cum[k] + self.parts[k].r.pos(phase - self.parts[k].start)
    }
    pub fn fader(&self, phase: f32) -> f32 {
        let k = self.part_index(phase);
        self.parts[k].r.fader(phase - self.parts[k].start)
    }
    pub fn cells(&self) -> usize {
        ((self.total * RES as f32).round() as usize).min(shared::MAX_SEQ_CELLS)
    }
    /// The fader for every cell of the loop and one more (the table the audio thread reads).
    pub fn levels(&self) -> Vec<f32> {
        let n = self.cells();
        let mut v: Vec<f32> = (0..n).map(|c| self.fader(c as f32 / RES as f32)).collect();
        v.push(v.last().copied().unwrap_or(0.0));
        v
    }
}

/// The play state: the loop being played and the next, and how far the position has gone round in the loops before.
pub struct Play {
    pub cur: Seq,
    pub next: Seq,
    pub loop_idx: i64,
    pub acc: f32,
    pub built: BuiltFor,
}

#[derive(Clone, PartialEq, Debug)]
pub struct BuiltFor {
    pub gen: u64,
    pub h: Humanise,
    pub chain: Vec<Pattern>,
}

/// What the motor is doing against the curve.
#[derive(Clone, Copy, Default, Debug)]
pub struct Lag {
    /// Up now: the motor is not keeping up.
    pub flag: bool,
    pub held: u32,
    /// The platter's angle less the curve's, radians, now and at its worst since play began.
    pub err: f64,
    pub max_err: f64,
    /// The torque the curve asks for now, mN m.
    pub demand: f32,
    pub frames_flagged: u32,
}

// ---------------------------------------------------------------------------------------------- the sounds

/// The sounds that can go on the platter: Scribble's built-in ones.
pub struct Sounds {
    pub index: usize,
    pub current: Arc<Sound>,
    kept: Vec<Arc<Sound>>,
}

impl Sounds {
    pub fn new() -> Sounds {
        Sounds { index: 0, current: Arc::clone(&sounds::builtins()[0]), kept: Vec::new() }
    }
    pub fn count(&self) -> usize {
        sounds::builtins().len()
    }
    pub fn name_of(&self, i: usize) -> String {
        sounds::builtins()[i % self.count()].name.clone()
    }
    pub fn pick(&mut self, i: usize, sh: &Shared) {
        let i = i % self.count();
        self.kept.push(Arc::clone(&self.current));
        self.current = Arc::clone(&sounds::builtins()[i]);
        self.index = i;
        sh.put_sound(&self.current);
    }
    pub fn pick_by_name(&mut self, name: &str, sh: &Shared) -> bool {
        match (0..self.count()).find(|i| self.name_of(*i).eq_ignore_ascii_case(name.trim())) {
            Some(i) => {
                if i != self.index {
                    self.pick(i, sh);
                }
                true
            }
            None => false,
        }
    }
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
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Grab {
    None,
    /// A node of the position lane is being dragged.
    Node(usize),
    /// A gate: moved (with the beat offset of the grab), or an edge pulled (left, right).
    Gate(usize, GateDrag),
    Range(f32),
    Tool(usize),
    Hum(usize),
    /// A press in the library list: where it came from, the scroll then, and whether it has become a scroll.
    Lib(f32, usize, bool, usize),
    Other,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum GateDrag {
    Move(f32),
    Left,
    Right,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Row {
    Sound,
    P(usize),
}

pub struct EtchApp {
    pub sh: Arc<Shared>,
    wiring: Option<Wiring>,
    pub transport: Arc<Transport>,
    pub sounds: Sounds,
    device: Arc<Port>,
    pub own: Arc<Port>,
    pub sim: Sim,
    pub reading: Reading,
    pub motor: Motor,
    // the pattern
    pub pat: Pattern,
    pub slots: [Option<Pattern>; SLOTS],
    pub slot: usize,
    pub chain: [u8; CHAIN],
    pub hist: History,
    pub clip: Option<Clip>,
    pub sel: Option<(f32, f32)>,
    pub sel_node: Option<usize>,
    pub sel_gate: Option<usize>,
    pub edit_page: usize,
    /// Counts every change of the pattern (what is built for playing is rebuilt when it moves).
    pub gen: u64,
    // the library
    pub lib_cat: usize,
    pub lib_scroll: usize,
    pub lib_sel: Option<usize>,
    lib_loaded: Option<Pattern>,
    // playing and recording
    pub play: Option<Play>,
    pub ghost: Option<Rendered>,
    ghost_for: Option<(u64, Humanise)>,
    pub lag: Lag,
    pub rec: bool,
    rec_merged: u32,
    pub rec_session: u32,
    was_running: bool,
    epoch_seen: u64,
    // the screen
    grab: Grab,
    down: bool,
    frame_lock: Option<Frame>,
    touch_hold: bool,
    prev_grid: [bool; 16],
    pad_held: [u32; 16],
    pad_saved: [bool; 16],
    pub menu: bool,
    pub focus: usize,
    pub status: String,
    status_age: u32,
    armed: bool,
    preset_request: bool,
    ticked: bool,
    pub frames: u32,
}

impl EtchApp {
    pub fn new(modbus: Arc<ModBus>, mixer: Arc<MixerBus>, bus: Arc<AudioBus>, clock: Arc<Clock>) -> EtchApp {
        let (mix_level, ext_mix_level) = mixer.register(NAME, &modbus);
        let bus_mix = bus.register(NAME);
        bus_mix.lock().unwrap().reserve(16_384);
        let transport = Arc::new(Transport::new(clock));
        let sh = Arc::new(Shared::new());
        let (device, own) = (Port::shared(), Arc::new(Port::new()));
        let wiring = Wiring { sh: Arc::clone(&sh), transport: Arc::clone(&transport), mix_level, ext_mix_level, bus_mix, device: Arc::clone(&device), own: Arc::clone(&own) };
        EtchApp::build(sh, transport, Some(wiring), device, own)
    }

    /// An app with no audio wiring and no device platter (the tests build their own engine on its link).
    pub fn bare(clock: Arc<Clock>) -> EtchApp {
        EtchApp::build(Arc::new(Shared::new()), Arc::new(Transport::new(clock)), None, Arc::new(Port::new()), Arc::new(Port::new()))
    }

    fn build(sh: Arc<Shared>, transport: Arc<Transport>, wiring: Option<Wiring>, device: Arc<Port>, own: Arc<Port>) -> EtchApp {
        let sounds = Sounds::new();
        sh.put_sound(&sounds.current);
        let sim = Sim::new();
        own.publish(sim.reading());
        let mut pat = library::all()[0].pattern.clone();
        pat.name = "BABY".into();
        let mut app = EtchApp {
            sh,
            wiring,
            transport,
            sounds,
            device,
            own,
            sim,
            reading: Reading::default(),
            motor: Motor::OFF,
            pat,
            slots: std::array::from_fn(|_| None),
            slot: 0,
            chain: [NO_SLOT; CHAIN],
            hist: History::default(),
            clip: None,
            sel: None,
            sel_node: None,
            sel_gate: None,
            edit_page: 0,
            gen: 1,
            lib_cat: 0,
            lib_scroll: 0,
            lib_sel: Some(0),
            lib_loaded: None,
            play: None,
            ghost: None,
            ghost_for: None,
            lag: Lag::default(),
            rec: false,
            rec_merged: 0,
            rec_session: 0,
            was_running: false,
            epoch_seen: 0,
            grab: Grab::None,
            down: false,
            frame_lock: None,
            touch_hold: false,
            prev_grid: [false; 16],
            pad_held: [0; 16],
            pad_saved: [false; 16],
            menu: false,
            focus: 0,
            status: String::new(),
            status_age: 0,
            armed: true,
            preset_request: false,
            ticked: false,
            frames: 0,
        };
        app.lib_loaded = Some(app.pat.clone());
        app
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
        self.edit_page = 0;
    }
    fn touched_pattern(&mut self) {
        self.gen += 1;
        if let Some(n) = self.sel_node {
            if n >= self.pat.nodes.len() {
                self.sel_node = None;
            }
        }
        if let Some(g) = self.sel_gate {
            if g >= self.pat.gates.len() {
                self.sel_gate = None;
            }
        }
    }
    /// Puts a whole pattern in place of the one being worked on (what it was can be got back with UNDO).
    fn replace(&mut self, p: Pattern) {
        self.hist.push(&self.pat);
        self.pat = p;
        self.sel_node = None;
        self.sel_gate = None;
        self.touched_pattern();
    }
    pub fn humanise(&self) -> Humanise {
        Humanise::read(&self.sh.t)
    }

    // ------------------------------------------------------------------ the transport and the platter

    pub fn toggle_play(&mut self) {
        if self.transport.running() {
            self.stop_all();
        } else {
            self.rec = false;
            self.sh.rec.store(false, Relaxed);
            self.prepare_play();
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
        // the pattern says the tempo it is played at
        let bpm = if follow { self.transport.bpm().round() as i32 } else { self.sh.get(P_TEMPO) };
        self.pat.bpm = bpm.clamp(40, 220) as u16;
    }

    /// What is played: the chain's patterns when the chain is on and has any, else the one being worked on.
    fn playing_patterns(&self) -> Vec<Pattern> {
        if self.sh.get(P_CHAIN) != 0 && !self.rec {
            let v: Vec<Pattern> = self.chain.iter().filter(|s| **s != NO_SLOT).filter_map(|s| self.slots[*s as usize % SLOTS].clone()).collect();
            if !v.is_empty() {
                return v;
            }
        }
        vec![self.pat.clone()]
    }

    fn build_for(&self) -> BuiltFor {
        BuiltFor { gen: self.gen, h: self.humanise(), chain: if self.sh.get(P_CHAIN) != 0 { self.playing_patterns() } else { Vec::new() } }
    }

    /// Builds what will be played from the start, and puts the platter's zero where it is now so that nothing moves
    /// when the first beat comes.
    pub fn prepare_play(&mut self) {
        let pats = self.playing_patterns();
        let h = self.humanise();
        let cur = Seq::build(&pats, &h, 0);
        let next = Seq::build(&pats, &h, 1);
        self.sh.set_zero(self.reading.angle - cur.pos(0.0) as f64 * TAU);
        self.publish_seq(&cur, 0, &next);
        self.play = Some(Play { cur, next, loop_idx: 0, acc: 0.0, built: self.build_for() });
        self.lag = Lag::default();
    }

    fn publish_seq(&self, cur: &Seq, loop_idx: i64, next: &Seq) {
        self.sh.seq_len.set(cur.total);
        self.sh.seq_cells.store(cur.cells() as u32, Relaxed);
        self.sh.put_fader((loop_idx & 1) as usize, &cur.levels());
        self.sh.put_fader(((loop_idx + 1) & 1) as usize, &next.levels());
    }

    /// The position (turns) at beat `b` of the transport, as the motor is asked for it: the loops before it have
    /// carried the position on by their shifts.
    pub fn pos_abs(&self, b: f64) -> f32 {
        let Some(pl) = &self.play else { return 0.0 };
        let total = pl.cur.total as f64;
        let l = (b / total).floor() as i64;
        let phase = (b - l as f64 * total) as f32;
        if l <= pl.loop_idx {
            pl.acc - pl.cur.shift * (pl.loop_idx - l) as f32 + pl.cur.pos(phase)
        } else {
            pl.acc + pl.cur.shift * (l - pl.loop_idx) as f32 + pl.next.pos(phase)
        }
    }

    /// Keeps the loop being played, the next one and the fader table in step with the beat and with the pattern.
    fn maintain_play(&mut self, b: f64) {
        let built = self.build_for();
        let Some(pl) = self.play.as_mut() else { return };
        let total = pl.cur.total as f64;
        let l = (b / total).floor() as i64;
        let changed = pl.built != built;
        if l == pl.loop_idx && !changed {
            return;
        }
        let h = built.h;
        let pats = if built.chain.is_empty() { vec![self.pat.clone()] } else { built.chain.clone() };
        if l > pl.loop_idx && !changed {
            pl.acc += pl.cur.shift * (l - pl.loop_idx) as f32;
            if l == pl.loop_idx + 1 {
                // the loop that was next is now this one, and the one after it is made
                let after = Seq::build(&pats, &h, (l + 1) as u32);
                pl.cur = std::mem::replace(&mut pl.next, after);
            } else {
                pl.cur = Seq::build(&pats, &h, l as u32);
                pl.next = Seq::build(&pats, &h, (l + 1) as u32);
            }
        } else {
            pl.cur = Seq::build(&pats, &h, l.max(0) as u32);
            pl.next = Seq::build(&pats, &h, (l + 1).max(0) as u32);
        }
        pl.loop_idx = l;
        pl.built = built;
        let (cur, next) = (&pl.cur, &pl.next);
        self.sh.seq_len.set(cur.total);
        self.sh.seq_cells.store(cur.cells() as u32, Relaxed);
        self.sh.put_fader((l & 1) as usize, &cur.levels());
        self.sh.put_fader(((l + 1) & 1) as usize, &next.levels());
    }

    fn stop_all(&mut self) {
        if self.rec {
            self.finish_rec();
        }
        self.transport.stop();
        self.rec = false;
        self.sh.rec.store(false, Relaxed);
        self.play = None;
    }

    // ------------------------------------------------------------------ recording

    pub fn toggle_rec(&mut self) {
        if self.rec {
            self.stop_all();
            return;
        }
        if self.transport.running() {
            self.transport.stop();
        }
        self.hist.push(&self.pat);
        self.rec = true;
        self.rec_merged = 0;
        self.rec_session += 1;
        self.sh.rec.store(true, Relaxed);
        self.sh.out.rec_passes.store(0, Relaxed);
        self.sh.out.rec_cell.store(0, Relaxed);
        self.sh.set_zero(self.reading.angle);
        self.sh.seq_len.set(self.pat.len());
        self.sh.seq_cells.store(self.pat.cells() as u32, Relaxed);
        self.play = None;
        self.set_mode(M_REC as usize);
        self.transport.start();
        self.say("COUNT-IN: ONE BAR");
    }

    /// Takes what the audio thread wrote in pass `pass` and puts it in the pattern.
    fn merge_pass(&mut self, pass: u32) {
        let b = (pass & 1) as usize;
        let n = self.pat.cells().min(MAX_CELLS);
        let pos: Vec<f32> = (0..n).map(|c| f32::from_bits(self.sh.rpos[b][c].load(Relaxed))).collect();
        let fad: Vec<f32> = (0..n).map(|c| f32::from_bits(self.sh.rfad[b][c].load(Relaxed))).collect();
        let flags: Vec<u8> = (0..n).map(|c| self.sh.rflag[b][c].load(Relaxed)).collect();
        let take = record::Take { pos: &pos, fad: &fad, flags: &flags };
        let merged = record::merge(&self.pat, &take, self.sh.get(P_OVERDUB) != 0, self.sh.get(P_SIMPLIFY) as usize);
        self.pat = merged;
        self.sel_node = None;
        self.sel_gate = None;
        self.touched_pattern();
    }

    /// The passes the audio thread has finished are merged; REC stops by itself after the passes asked for.
    fn poll_rec(&mut self) {
        if !self.rec {
            return;
        }
        let done = self.sh.out.rec_passes.load(Relaxed);
        while self.rec_merged < done {
            self.merge_pass(self.rec_merged);
            self.rec_merged += 1;
            self.say(format!("PASS {} KEPT: {} NODES, {} GATES", self.rec_merged, self.pat.nodes.len(), self.pat.gates.len()));
        }
        let want = match self.sh.get(P_TAKES) {
            0 => 1,
            1 => 2,
            _ => u32::MAX,
        };
        if self.rec_merged >= want {
            self.stop_all();
        }
    }

    /// REC stops: what was recorded of the pass in progress is kept if it is at least a beat long.
    fn finish_rec(&mut self) {
        if !self.rec {
            return;
        }
        self.poll_rec_merge_only();
        let cell = self.sh.out.rec_cell.load(Relaxed) as usize;
        let recording = self.transport.snap().beat >= shared::COUNT_IN;
        if recording && cell >= RES {
            self.merge_pass(self.rec_merged);
            self.rec_merged += 1;
            self.say(format!("TAKE KEPT: {} NODES, {} GATES", self.pat.nodes.len(), self.pat.gates.len()));
        }
        self.rec = false;
        self.sh.rec.store(false, Relaxed);
    }

    fn poll_rec_merge_only(&mut self) {
        let done = self.sh.out.rec_passes.load(Relaxed);
        while self.rec_merged < done {
            self.merge_pass(self.rec_merged);
            self.rec_merged += 1;
        }
    }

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
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    Box::new(EtchApp::new(ctx.get(), ctx.get(), ctx.get(), Clock::shared()))
}
