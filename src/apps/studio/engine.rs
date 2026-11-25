//! The Studio's audio engine: runs on the audio thread, follows the shared
//! clock, launches clips on the beat grid, records takes, plays notes into
//! instruments and mixes everything.
//!
//! Real-time rules: `Engine::block` never locks, never allocates and never
//! frees. Everything it needs arrives through `Link::cmd` (a lock-free ring)
//! as pre-built, immutable `Arc`s or pre-sized `Box`es; everything it is done
//! with goes back through `Link::evt` so the UI thread drops it. The UI reads
//! meters, clip states and positions from the atomics in `Link`.
//!
//! Time is the clock's beat. A clip's phase is `beat + shift`, so a tempo
//! change never moves a clip against the grid, and a launch "on the bar" is
//! the first sample at or after the bar line.

use super::fx::{Delay, Reverb};
use super::insert::{InsertRt, Slot, KEY_APP, KEY_OWN, NPAR, SLOTS};
use super::modsrc::{amount, Deltas, ModCfg, Mods, RouteRt, N_BUILTIN, N_EXT};
use super::model::{lane_eval, AudioData, AutoParam, Curve, Note, MAX_NOTES, SCENES, TRACKS};
use super::queue::Spsc;
use crate::clock::Snap;
use crate::note_bus::{NoteInbox, NoteOut, NoteView, MAX_INSTRUMENTS};
use crate::util::AtomicF32;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// Most frames one `block` call renders; the processor chunks bigger buffers.
pub const MAXB: usize = 4096;
const NEVER: f64 = f64::INFINITY;
/// "At the start of the transport": a launch asked for while it was stopped.
const AT_START: f64 = -1.0;

// ---- clip slot states, as the UI sees them ----
pub const EMPTY: u8 = 0;
pub const STOPPED: u8 = 1;
pub const QUEUED: u8 = 2;
pub const PLAYING: u8 = 3;
pub const RECORDING: u8 = 4;
pub const REC_QUEUED: u8 = 5;
pub const STOP_QUEUED: u8 = 6;

pub enum Body {
    Midi { notes: Box<[Note]>, loop_start: f64 },
    Audio { data: Arc<AudioData>, start_f: f64, end_f: f64, gain: f32, reverse: bool, warp: bool },
}

/// "This clip has no instrument of its own": its notes go where the track's go.
pub const NO_ROUTE: usize = usize::MAX - 2;
/// Most instrument-dial lanes one clip plays back at a time.
pub const MAX_DEV: usize = 8;

/// One automation lane as the audio thread reads it.
pub struct LaneRt {
    pub param: AutoParam,
    pub pts: Box<[(f64, f32)]>,
    pub curves: Box<[Curve]>,
}

static SERIAL: AtomicU64 = AtomicU64::new(1);

/// A clip as the audio thread sees it: immutable, shared by `Arc`.
pub struct ClipRt {
    pub body: Body,
    pub len: f64,
    pub looping: bool,
    pub auto: Box<[LaneRt]>,
    /// The note-bus instrument slot this clip plays into instead of its track's (`NO_ROUTE` = the track's). The UI
    /// thread keeps it current when instruments come and go; the audio thread only loads it.
    pub route: AtomicUsize,
    /// Names this clip's build for the UI: the engine publishes it with the dial lanes' values.
    pub serial: u64,
}

impl ClipRt {
    /// A clip with no automation and no instrument of its own.
    pub fn plain(body: Body, len: f64, looping: bool) -> ClipRt {
        ClipRt { body, len, looping, auto: Box::new([]), route: AtomicUsize::new(NO_ROUTE), serial: SERIAL.fetch_add(1, Ordering::Relaxed) }
    }
    /// The labels of the clip's instrument-dial lanes in the order the engine publishes them (`Link::dev_val`).
    pub fn dev_labels(c: &super::model::Clip) -> Vec<String> {
        c.auto.iter().filter(|l| !l.points.is_empty() && l.param == AutoParam::Dev).take(MAX_DEV).map(|l| l.dev.clone()).collect()
    }
    pub fn from_clip(c: &super::model::Clip) -> Option<Arc<ClipRt>> {
        use super::model::ContentSer;
        let auto: Box<[LaneRt]> = c
            .auto
            .iter()
            .filter(|l| !l.points.is_empty())
            .map(|l| {
                let mut curves = l.curves.clone();
                curves.resize(l.points.len(), Curve::Linear);
                LaneRt { param: l.param, pts: l.points.clone().into_boxed_slice(), curves: curves.into_boxed_slice() }
            })
            .collect();
        let body = match &c.content {
            ContentSer::Midi(m) => Body::Midi { notes: m.notes.clone().into_boxed_slice(), loop_start: m.loop_start },
            ContentSer::Audio(a) => {
                let data = a.data.clone()?;
                let per_beat = 60.0 / a.src_bpm.max(1.0) * data.rate as f64;
                let end_f = (a.end_b * per_beat).min(data.samples.len() as f64);
                let start_f = (a.start_b * per_beat).clamp(0.0, end_f);
                if end_f - start_f < 2.0 {
                    return None;
                }
                Body::Audio { data, start_f, end_f, gain: a.gain, reverse: a.reverse, warp: a.warp }
            }
        };
        let len = c.len_beats();
        if len <= 0.0 {
            return None;
        }
        let mut rt = ClipRt::plain(body, len, c.looping);
        rt.auto = auto;
        Some(Arc::new(rt))
    }
}

/// One arrangement clip.
pub struct ArrRt {
    pub start: f64,
    pub len: f64,
    pub offset: f64,
    pub clip: Arc<ClipRt>,
}

#[derive(Clone, Copy)]
pub struct TrackRt {
    pub midi: bool,
    pub vol: f32,
    pub pan: f32,
    pub sa: f32,
    pub sb: f32,
    /// Not muted and not shut out by a solo.
    pub audible: bool,
    pub monitor: bool,
    pub arm: bool,
    /// The insert chain, before the strip.
    pub fx: [InsertRt; SLOTS],
}

impl Default for TrackRt {
    fn default() -> Self {
        TrackRt { midi: false, vol: 0.85, pan: 0.0, sa: 0.0, sb: 0.0, audible: true, monitor: false, arm: false, fx: [InsertRt::default(); SLOTS] }
    }
}

#[derive(Clone, Copy)]
pub struct Globals {
    pub bar: f64,
    pub metronome: bool,
    pub count_in: bool,
    pub master: f32,
    pub rev_size: f32,
    pub rev_level: f32,
    pub del_beats: f64,
    pub del_fb: f32,
    pub del_level: f32,
    pub loop_on: bool,
    pub loop_a: f64,
    pub loop_b: f64,
    /// Swing: how many beats the off-beat 16ths are late (0 = straight, 0.125 = 75 percent).
    pub swing: f64,
}

impl Default for Globals {
    fn default() -> Self {
        Globals { bar: 4.0, metronome: false, count_in: false, master: 0.9, rev_size: 0.6, rev_level: 1.0, del_beats: 0.75, del_fb: 0.4, del_level: 1.0, loop_on: false, loop_a: 0.0, loop_b: 16.0, swing: 0.0 }
    }
}

pub enum Cmd {
    Track(u8, TrackRt),
    Globals(Globals),
    Slot(u8, u8, Option<Arc<ClipRt>>),
    Arr(u8, Arc<[ArrRt]>),
    ArrMode(u8, bool),
    /// Launch slot `s` on the grid `q` (beats; 0 = now), or at the exact beat `at`.
    Launch { t: u8, s: u8, q: f64, at: Option<f64> },
    Stop { t: u8, q: f64 },
    StopAll,
    RecAudio { t: u8, s: u8, buf: Box<[f32]>, bars: u32, q: f64 },
    RecMidi { t: u8, s: u8, notes: Vec<Note>, bars: u32, len: f64, q: f64, overdub: bool },
    StopRec { t: u8 },
    AudioIn(u8, Option<Arc<Mutex<Vec<f32>>>>),
    MidiIn(u8, Option<Arc<NoteInbox>>),
    /// The app whose output a note track is heard through (its AudioBus buffer): what FOLLOW, ENV and a key
    /// from this track read. Only read, never mixed.
    TapIn(u8, Option<Arc<Mutex<Vec<f32>>>>),
    /// The AudioBus buffer insert `slot` of track `t` listens to when its key is an app.
    FxKey(u8, u8, Option<Arc<Mutex<Vec<f32>>>>),
    /// The built-in modulators' settings.
    Mods(ModCfg),
    /// The routes the audio thread applies.
    Routes(Arc<[RouteRt]>),
    /// All notes off, effects cleared.
    Panic,
}

pub enum Retired {
    Clip(Arc<ClipRt>),
    Arr(Arc<[ArrRt]>),
    Audio(Arc<Mutex<Vec<f32>>>),
    Inbox(Arc<NoteInbox>),
    Notes(Vec<Note>),
    Buf(Box<[f32]>),
    Routes(Arc<[RouteRt]>),
}

pub enum Evt {
    Retire(Retired),
    Started { t: u8, s: u8, beat: f64 },
    Stopped { t: u8, s: u8, beat: f64 },
    /// A finished recording. `beats` is its length on the grid.
    AudioTake { t: u8, s: u8, buf: Box<[f32]>, frames: usize, start: f64, beats: f64 },
    MidiTake { t: u8, s: u8, notes: Vec<Note>, start: f64, beats: f64, overdub: bool },
}

/// UI <-> audio: the rings and every value the UI reads.
pub struct Link {
    pub cmd: Spsc<Cmd>,
    pub evt: Spsc<Evt>,
    pub state: [[AtomicU8; SCENES]; TRACKS],
    pub playing: [AtomicI32; TRACKS],
    /// Position in the playing clip, 0..1.
    pub phase: [AtomicF32; TRACKS],
    pub peak: [AtomicF32; TRACKS],
    pub master_peak: [AtomicF32; 2],
    pub ret_peak: [AtomicF32; 2],
    /// Effective (automation-applied) volume, pan, send A, send B per track.
    pub live: [[AtomicF32; 4]; TRACKS],
    pub modv: [AtomicF32; 4],
    /// Gain reduction in dB of each insert (squeeze, gate, limit), for the FX panel's meter.
    pub gr: [[AtomicF32; SLOTS]; TRACKS],
    /// The built-in modulators' values (0..1): LFO 1, LFO 2, RANDOM, ENV, FOLLOW.
    pub mod_out: [AtomicF32; N_BUILTIN],
    /// Outside sources the routes use (0..1), written by the UI thread from the ModBus.
    pub ext: [AtomicF32; N_EXT],
    /// The offset the routes make to each track's volume, pan, send A and B right now.
    pub mod_live: [[AtomicF32; 4]; TRACKS],
    /// The playing clip's instrument-dial lanes right now, per track (0..1), and which build of the clip they
    /// belong to (`ClipRt::serial`, 0 = nothing is playing a dial lane).
    pub dev_val: [[AtomicF32; MAX_DEV]; TRACKS],
    pub dev_serial: [AtomicU64; TRACKS],
    pub rec_notes: [AtomicU32; TRACKS],
    pub counting_in: AtomicBool,
    pub lost: AtomicU32,
    /// The device's sample rate, as the audio thread last saw it.
    pub sr: AtomicU32,
    /// The beat the engine last rendered from (for tests and the playhead).
    pub beat: AtomicF32,
}

impl Link {
    pub fn new() -> Arc<Link> {
        Arc::new(Link {
            cmd: Spsc::new(512),
            evt: Spsc::new(512),
            state: std::array::from_fn(|_| std::array::from_fn(|_| AtomicU8::new(EMPTY))),
            playing: std::array::from_fn(|_| AtomicI32::new(-1)),
            phase: std::array::from_fn(|_| AtomicF32::new(0.0)),
            peak: std::array::from_fn(|_| AtomicF32::new(0.0)),
            master_peak: std::array::from_fn(|_| AtomicF32::new(0.0)),
            ret_peak: std::array::from_fn(|_| AtomicF32::new(0.0)),
            live: std::array::from_fn(|_| std::array::from_fn(|_| AtomicF32::new(0.0))),
            modv: std::array::from_fn(|_| AtomicF32::new(0.0)),
            gr: std::array::from_fn(|_| std::array::from_fn(|_| AtomicF32::new(0.0))),
            mod_out: std::array::from_fn(|_| AtomicF32::new(0.0)),
            ext: std::array::from_fn(|_| AtomicF32::new(0.0)),
            mod_live: std::array::from_fn(|_| std::array::from_fn(|_| AtomicF32::new(0.0))),
            dev_val: std::array::from_fn(|_| std::array::from_fn(|_| AtomicF32::new(0.0))),
            dev_serial: std::array::from_fn(|_| AtomicU64::new(0)),
            rec_notes: std::array::from_fn(|_| AtomicU32::new(0)),
            counting_in: AtomicBool::new(false),
            lost: AtomicU32::new(0),
            sr: AtomicU32::new(48_000),
            beat: AtomicF32::new(0.0),
        })
    }
    /// UI side: sends a command (counted as lost when the ring is full).
    pub fn send(&self, c: Cmd) -> bool {
        match self.cmd.push(c) {
            Ok(()) => true,
            Err(_) => {
                self.lost.fetch_add(1, Ordering::Relaxed);
                false
            }
        }
    }
    pub fn state_of(&self, t: usize, s: usize) -> u8 {
        self.state[t][s].load(Ordering::Relaxed)
    }
}

enum Act {
    Launch(u8),
    Stop,
    /// `over_len` > 0: an overdub of the audio clip playing in the slot (beats long).
    RecAudio { slot: u8, bars: u32, buf: Box<[f32]>, over_len: f64 },
    RecMidi { slot: u8, bars: u32, len: f64, notes: Vec<Note>, overdub: bool },
}

struct Queued {
    at: f64,
    act: Act,
}

struct Voice {
    clip: Option<Arc<ClipRt>>,
    slot: i32,
    /// phase (beats into the clip's loop) = beat + shift
    shift: f64,
    /// When this voice needs attention next (loop wrap of an arrangement
    /// segment, the end of a one-shot): a beat, or `NEVER`.
    until: f64,
    fpos: f64,
    emitted_to: f64,
}

impl Voice {
    fn none() -> Voice {
        Voice { clip: None, slot: -1, shift: 0.0, until: NEVER, fpos: 0.0, emitted_to: 0.0 }
    }
}

enum RecKind {
    Audio { buf: Box<[f32]>, n: usize },
    Midi { notes: Vec<Note>, open: [i32; 128], prev: [u8; 128], len: f64, overdub: bool },
}

struct Rec {
    kind: RecKind,
    slot: u8,
    start: f64,
    end: f64,
}

struct Ts {
    init: bool,
    p: TrackRt,
    g: [f32; 4],
    voice: Voice,
    queue: [Option<Queued>; 3],
    rec: Option<Rec>,
    audio_in: Option<Arc<Mutex<Vec<f32>>>>,
    in_buf: Box<[f32]>,
    midi_in: Option<Arc<NoteInbox>>,
    view: NoteView,
    out: NoteOut,
    /// Where a clip with an instrument of its own plays.
    over: OverOut,
    /// Sounding notes: key, the beat they end, and where they were sent (`NO_ROUTE` = the track's output).
    active: [(u8, f64, usize); 32],
    n_act: usize,
    arr: Option<Arc<[ArrRt]>>,
    arr_mode: bool,
    sig: Box<[f32]>,
    mono: Box<[f32]>,
    slots: [Option<Arc<ClipRt>>; SCENES],
    peak: f32,
    fx: [Slot; SLOTS],
    fx_live: [bool; SLOTS],
    fx_key: [Option<Arc<Mutex<Vec<f32>>>>; SLOTS],
    /// Where a note track's instrument is heard (see `Cmd::TapIn`).
    tap: Option<Arc<Mutex<Vec<f32>>>>,
    /// What the inserts have made of `sig`; `sig` itself stays raw for the keys of other tracks.
    pre: Box<[f32]>,
    key_buf: Box<[f32]>,
    /// Fire events of this track (a note-on, or a hit on an audio track), for ENV.
    trig: u32,
    hot: bool,
    /// This block's level of the track's signal (0..1), for FOLLOW.
    lvl: f32,
}

/// Notes straight into one instrument's inbox, for a clip that plays into an instrument of its own. Holds are
/// counted per key so every note-on is matched by a note-off, and a change of instrument lets go first.
struct OverOut {
    inboxes: Arc<Vec<NoteInbox>>,
    slot: usize,
    held: [u8; 128],
}

impl OverOut {
    fn new(inboxes: Arc<Vec<NoteInbox>>) -> OverOut {
        OverOut { inboxes, slot: NO_ROUTE, held: [0; 128] }
    }
    fn on(&mut self, slot: usize, key: u8, vel: u8) {
        if slot != self.slot {
            self.all_off();
            self.slot = slot;
        }
        if let Some(i) = self.inboxes.get(slot) {
            i.note_on(key, vel);
            let h = &mut self.held[key as usize & 127];
            *h = h.saturating_add(1);
        }
    }
    fn off(&mut self, key: u8) {
        let h = &mut self.held[key as usize & 127];
        if *h > 0 {
            if let Some(i) = self.inboxes.get(self.slot) {
                i.note_off(key);
            }
            *h -= 1;
        }
    }
    fn all_off(&mut self) {
        for k in 0..128 {
            while self.held[k] > 0 {
                if let Some(i) = self.inboxes.get(self.slot) {
                    i.note_off(k as u8);
                }
                self.held[k] -= 1;
            }
        }
    }
}

impl Ts {
    fn all_off(&mut self) {
        self.out.all_off();
        self.over.all_off();
    }
    fn new(out: NoteOut, inboxes: Arc<Vec<NoteInbox>>) -> Ts {
        Ts {
            over: OverOut::new(inboxes),
            p: TrackRt::default(),
            g: [0.85, 0.0, 0.0, 0.0],
            init: false,
            voice: Voice::none(),
            queue: [None, None, None],
            rec: None,
            audio_in: None,
            in_buf: vec![0.0; MAXB].into_boxed_slice(),
            midi_in: None,
            view: NoteView::default(),
            out,
            active: [(0, 0.0, NO_ROUTE); 32],
            n_act: 0,
            arr: None,
            arr_mode: false,
            sig: vec![0.0; MAXB].into_boxed_slice(),
            mono: vec![0.0; MAXB].into_boxed_slice(),
            slots: std::array::from_fn(|_| None),
            peak: 0.0,
            fx: std::array::from_fn(|_| Slot::new()),
            fx_live: [false; SLOTS],
            fx_key: std::array::from_fn(|_| None),
            tap: None,
            pre: vec![0.0; MAXB].into_boxed_slice(),
            key_buf: vec![0.0; MAXB].into_boxed_slice(),
            trig: 0,
            hot: false,
            lvl: 0.0,
        }
    }
}

pub struct Engine {
    link: Arc<Link>,
    ts: Vec<Ts>,
    g: Globals,
    rev: Reverb,
    del: Delay,
    pub out_l: Box<[f32]>,
    pub out_r: Box<[f32]>,
    ra: Box<[f32]>,
    rb: Box<[f32]>,
    last_epoch: u64,
    was_running: bool,
    click_left: usize,
    click_hz: f32,
    click_phase: f32,
    last_floor: i64,
    count_in_until: f64,
    mod_hold: [f32; 4],
    /// Every track's signal for keys and meters this block: the audio track's own, or what its instrument's app
    /// makes (the tap) for a note track.
    eff: Vec<Box<[f32]>>,
    mods: Mods,
    routes: Arc<[RouteRt]>,
    deltas: Deltas,
    peak_m: [f32; 2],
    peak_r: [f32; 2],
}

fn boundary(beat: f64, grid: f64) -> f64 {
    if grid <= 0.0 {
        beat
    } else {
        ((beat - 1e-9) / grid).ceil().max(0.0) * grid
    }
}

impl Engine {
    /// `outs` are the per-track note outputs (one per track; extra are ignored).
    pub fn new(link: Arc<Link>, outs: Vec<NoteOut>) -> Engine {
        Engine::with_inboxes(link, outs, Arc::new(Vec::new()))
    }

    /// As `new`, with the note bus's instrument inboxes, which a clip with an instrument of its own plays into.
    pub fn with_inboxes(link: Arc<Link>, outs: Vec<NoteOut>, inboxes: Arc<Vec<NoteInbox>>) -> Engine {
        let mut outs = outs.into_iter();
        let ts = (0..TRACKS).map(|_| Ts::new(outs.next().unwrap_or_else(NoteOut::detached), Arc::clone(&inboxes))).collect();
        Engine {
            link,
            ts,
            g: Globals::default(),
            rev: Reverb::new(),
            del: Delay::new(),
            out_l: vec![0.0; MAXB].into_boxed_slice(),
            out_r: vec![0.0; MAXB].into_boxed_slice(),
            ra: vec![0.0; MAXB].into_boxed_slice(),
            rb: vec![0.0; MAXB].into_boxed_slice(),
            last_epoch: u64::MAX,
            was_running: false,
            click_left: 0,
            click_hz: 1000.0,
            click_phase: 0.0,
            last_floor: -1,
            count_in_until: 0.0,
            mod_hold: [0.0; 4],
            eff: (0..TRACKS).map(|_| vec![0.0f32; MAXB].into_boxed_slice()).collect(),
            mods: Mods::new(),
            routes: Arc::from(Vec::new()),
            deltas: Deltas::default(),
            peak_m: [0.0; 2],
            peak_r: [0.0; 2],
        }
    }

    /// The finished track's mono post-fader signal for this block (the AudioBus tap).
    pub fn track_out(&self, t: usize) -> &[f32] {
        &self.ts[t].mono
    }

    fn retire(&self, r: Retired) {
        if let Err(Evt::Retire(r)) = self.link.evt.push(Evt::Retire(r)) {
            // The UI is not draining: leaking one object beats freeing it here.
            std::mem::forget(r);
            self.link.lost.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn emit(&self, e: Evt) {
        if self.link.evt.push(e).is_err() {
            self.link.lost.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn set_state(&self, t: usize, s: u8, v: u8) {
        if let Some(a) = self.link.state[t].get(s as usize) {
            a.store(v, Ordering::Relaxed);
        }
    }

    // ---------------------------------------------------------------- commands

    fn command(&mut self, c: Cmd, beat0: f64, running: bool) {
        let now_or_start = |q: f64| -> f64 { if !running { AT_START } else { boundary(beat0, q) } };
        match c {
            Cmd::Track(t, p) => {
                if let Some(ts) = self.ts.get_mut(t as usize) {
                    ts.p = p;
                    if !ts.init {
                        // The first settings are taken as they are, not faded in.
                        ts.init = true;
                        ts.g = [p.vol * if p.audible { 1.0 } else { 0.0 }, p.pan, p.sa, p.sb];
                    }
                }
            }
            Cmd::Globals(g) => self.g = g,
            Cmd::Slot(t, s, clip) => {
                let t = t as usize;
                if t >= TRACKS || s as usize >= SCENES {
                    if let Some(c) = clip {
                        self.retire(Retired::Clip(c));
                    }
                    return;
                }
                let new = clip;
                let was_empty = self.ts[t].slots[s as usize].is_none();
                let old = std::mem::replace(&mut self.ts[t].slots[s as usize], new.clone());
                if let Some(o) = old {
                    self.retire(Retired::Clip(o));
                }
                match &new {
                    None => self.set_state(t, s, EMPTY),
                    Some(n) => {
                        if was_empty {
                            self.set_state(t, s, STOPPED);
                        }
                        // A playing clip is replaced in place: same phase, new content.
                        if self.ts[t].voice.slot == s as i32 {
                            let old_v = self.ts[t].voice.clip.replace(Arc::clone(n));
                            if let Some(o) = old_v {
                                self.retire(Retired::Clip(o));
                            }
                        }
                    }
                }
                if new.is_none() && self.ts[t].voice.slot == s as i32 {
                    self.stop_voice(t, beat0);
                }
            }
            Cmd::Arr(t, arr) => {
                let t = t as usize;
                if t < TRACKS {
                    let old = self.ts[t].arr.replace(arr);
                    if let Some(o) = old {
                        self.retire(Retired::Arr(o));
                    }
                    // Re-read the lane at once.
                    if self.ts[t].arr_mode {
                        self.ts[t].voice.until = f64::NEG_INFINITY;
                    }
                } else {
                    self.retire(Retired::Arr(arr));
                }
            }
            Cmd::ArrMode(t, on) => {
                let t = t as usize;
                if t < TRACKS && self.ts[t].arr_mode != on {
                    self.ts[t].arr_mode = on;
                    self.ts[t].queue = [None, None, None];
                    self.stop_voice(t, beat0);
                    if on {
                        self.ts[t].voice.until = f64::NEG_INFINITY;
                    }
                }
            }
            Cmd::Launch { t, s, q, at } => {
                let t = t as usize;
                if t >= TRACKS || s as usize >= SCENES || self.ts[t].slots[s as usize].is_none() {
                    return;
                }
                self.ts[t].arr_mode = false;
                let when = at.unwrap_or_else(|| now_or_start(q));
                // A newer launch replaces an older one.
                if let Some(Queued { act: Act::Launch(old), .. }) = self.ts[t].queue[0].take() {
                    if self.ts[t].voice.slot == old as i32 {
                        self.set_state(t, old, PLAYING);
                    } else {
                        self.set_state(t, old, STOPPED);
                    }
                }
                self.ts[t].queue[0] = Some(Queued { at: when, act: Act::Launch(s) });
                self.set_state(t, s, QUEUED);
            }
            Cmd::Stop { t, q } => {
                let t = t as usize;
                if t >= TRACKS {
                    return;
                }
                self.ts[t].arr_mode = false;
                let when = now_or_start(q);
                if let Some(Queued { act: Act::Launch(old), .. }) = self.ts[t].queue[0].take() {
                    self.set_state(t, old, STOPPED);
                }
                if self.ts[t].voice.clip.is_none() {
                    return;
                }
                self.ts[t].queue[1] = Some(Queued { at: when, act: Act::Stop });
                let v = self.ts[t].voice.slot;
                if v >= 0 {
                    self.set_state(t, v as u8, STOP_QUEUED);
                }
            }
            Cmd::StopAll => {
                for t in 0..TRACKS {
                    self.ts[t].queue = [None, None, None];
                    self.stop_voice(t, beat0);
                    for s in 0..SCENES {
                        if self.link.state_of(t, s) != EMPTY {
                            self.set_state(t, s as u8, STOPPED);
                        }
                    }
                    self.finish_rec(t, beat0);
                }
            }
            Cmd::RecAudio { t, s, buf, bars, q } => {
                let t = t as usize;
                if t >= TRACKS || s as usize >= SCENES || self.ts[t].rec.is_some() {
                    self.retire(Retired::Buf(buf));
                    return;
                }
                let mut when = now_or_start(q);
                // An audio clip already playing in this slot is overdubbed: the take lines
                // up with the clip's own loop and runs one pass.
                let over = match self.ts[t].voice.clip.as_ref() {
                    Some(c) if running && self.ts[t].voice.slot == s as i32 && matches!(c.body, Body::Audio { .. }) => Some(c.len),
                    _ => None,
                };
                let mut over_len = 0.0;
                if let Some(len) = over {
                    let ph = beat0 + self.ts[t].voice.shift;
                    when = beat0 + (len - ph.rem_euclid(len)).rem_euclid(len);
                    over_len = len;
                } else if self.g.count_in {
                    when = if running { when + self.g.bar } else { self.g.bar };
                    self.count_in_until = when;
                    self.link.counting_in.store(true, Ordering::Relaxed);
                }
                self.ts[t].queue[2] = Some(Queued { at: when, act: Act::RecAudio { slot: s, bars, buf, over_len } });
                self.set_state(t, s, REC_QUEUED);
            }
            Cmd::RecMidi { t, s, notes, bars, len, q, overdub } => {
                let t = t as usize;
                if t >= TRACKS || s as usize >= SCENES || self.ts[t].rec.is_some() {
                    self.retire(Retired::Notes(notes));
                    return;
                }
                let mut when = now_or_start(q);
                if overdub && self.ts[t].voice.slot == s as i32 {
                    // Overdub lines up with the clip's own loop.
                    let ph = beat0 + self.ts[t].voice.shift;
                    when = beat0 + (len - ph.rem_euclid(len)).rem_euclid(len);
                } else if self.g.count_in {
                    when = if running { when + self.g.bar } else { self.g.bar };
                    self.count_in_until = when;
                    self.link.counting_in.store(true, Ordering::Relaxed);
                }
                self.ts[t].queue[2] = Some(Queued { at: when, act: Act::RecMidi { slot: s, bars, len, notes, overdub } });
                self.set_state(t, s, REC_QUEUED);
            }
            Cmd::StopRec { t } => {
                let t = t as usize;
                if t >= TRACKS {
                    return;
                }
                if let Some(Queued { act, .. }) = self.ts[t].queue[2].take() {
                    let slot = match act {
                        Act::RecAudio { slot, buf, .. } => {
                            self.retire(Retired::Buf(buf));
                            slot
                        }
                        Act::RecMidi { slot, notes, .. } => {
                            self.retire(Retired::Notes(notes));
                            slot
                        }
                        _ => return,
                    };
                    self.set_state(t, slot, if self.ts[t].slots[slot as usize].is_some() { STOPPED } else { EMPTY });
                    self.link.counting_in.store(false, Ordering::Relaxed);
                    return;
                }
                let bar = self.g.bar;
                if let Some(r) = self.ts[t].rec.as_mut() {
                    let end = match &r.kind {
                        // Audio and new MIDI takes end on the next bar line.
                        RecKind::Midi { overdub: true, len, .. } => r.start + ((beat0 - r.start) / len).ceil().max(1.0) * len,
                        _ => boundary(beat0, bar).max(r.start + bar),
                    };
                    r.end = r.end.min(end);
                }
            }
            Cmd::AudioIn(t, src) => {
                let t = t as usize;
                if t < TRACKS {
                    if let Some(old) = std::mem::replace(&mut self.ts[t].audio_in, src) {
                        self.retire(Retired::Audio(old));
                    }
                } else if let Some(s) = src {
                    self.retire(Retired::Audio(s));
                }
            }
            Cmd::MidiIn(t, src) => {
                let t = t as usize;
                if t < TRACKS {
                    if let Some(old) = std::mem::replace(&mut self.ts[t].midi_in, src) {
                        self.retire(Retired::Inbox(old));
                    }
                    self.ts[t].view = NoteView::default();
                } else if let Some(s) = src {
                    self.retire(Retired::Inbox(s));
                }
            }
            Cmd::TapIn(t, src) => {
                let t = t as usize;
                if t < TRACKS {
                    if let Some(old) = std::mem::replace(&mut self.ts[t].tap, src) {
                        self.retire(Retired::Audio(old));
                    }
                } else if let Some(s) = src {
                    self.retire(Retired::Audio(s));
                }
            }
            Cmd::FxKey(t, k, src) => {
                let (t, k) = (t as usize, k as usize);
                if t < TRACKS && k < SLOTS {
                    if let Some(old) = std::mem::replace(&mut self.ts[t].fx_key[k], src) {
                        self.retire(Retired::Audio(old));
                    }
                } else if let Some(s) = src {
                    self.retire(Retired::Audio(s));
                }
            }
            Cmd::Mods(c) => self.mods.cfg = c,
            Cmd::Routes(r) => {
                let old = std::mem::replace(&mut self.routes, r);
                self.retire(Retired::Routes(old));
            }
            Cmd::Panic => {
                for t in 0..TRACKS {
                    self.notes_off(t);
                    for s in &mut self.ts[t].fx {
                        s.reset();
                    }
                }
                self.mods.reset();
                self.rev.clear();
                self.del.clear();
            }
        }
    }

    fn notes_off(&mut self, t: usize) {
        let ts = &mut self.ts[t];
        ts.n_act = 0;
        ts.all_off();
    }

    fn stop_voice(&mut self, t: usize, beat: f64) {
        self.notes_off(t);
        let slot = self.ts[t].voice.slot;
        if let Some(c) = self.ts[t].voice.clip.take() {
            self.retire(Retired::Clip(c));
        }
        self.ts[t].voice.slot = -1;
        self.ts[t].voice.until = if self.ts[t].arr_mode { f64::NEG_INFINITY } else { NEVER };
        self.link.playing[t].store(-1, Ordering::Relaxed);
        self.link.phase[t].set(0.0);
        if slot >= 0 {
            if self.link.state_of(t, slot as usize) != EMPTY && self.link.state_of(t, slot as usize) != RECORDING {
                self.set_state(t, slot as u8, STOPPED);
            }
            self.emit(Evt::Stopped { t: t as u8, s: slot as u8, beat });
        }
    }

    // --------------------------------------------------------------- recording

    fn start_rec(&mut self, t: usize, act: Act, at: f64) {
        match act {
            Act::RecAudio { slot, bars, buf, over_len } => {
                let end = if over_len > 0.0 {
                    at + over_len
                } else if bars == 0 {
                    NEVER
                } else {
                    at + bars as f64 * self.g.bar
                };
                self.ts[t].rec = Some(Rec { kind: RecKind::Audio { buf, n: 0 }, slot, start: at, end });
                self.set_state(t, slot, RECORDING);
            }
            Act::RecMidi { slot, bars, len, notes, overdub } => {
                let end = if overdub {
                    // Overdub runs until stopped, a whole pass at a time.
                    NEVER
                } else if bars == 0 {
                    NEVER
                } else {
                    at + bars as f64 * self.g.bar
                };
                let mut notes = notes;
                notes.clear();
                // Strikes already in the view are not new notes.
                let prev = self.ts[t].view.strikes;
                self.ts[t].rec = Some(Rec { kind: RecKind::Midi { notes, open: [-1; 128], prev, len, overdub }, slot, start: at, end });
                self.link.rec_notes[t].store(0, Ordering::Relaxed);
                self.set_state(t, slot, RECORDING);
            }
            _ => {}
        }
    }

    /// Ends the track's recording and hands the take to the UI.
    fn finish_rec(&mut self, t: usize, beat: f64) {
        let Some(r) = self.ts[t].rec.take() else { return };
        // The sample grid can land a hair before the exact beat the take ends on.
        let end = if r.end.is_finite() && beat >= r.end - 1e-6 { r.end } else { r.end.min(beat) };
        let beats = (end - r.start).max(0.0);
        let slot = r.slot;
        let playing_same = self.ts[t].voice.slot == slot as i32;
        match r.kind {
            RecKind::Audio { buf, n } => {
                self.emit(Evt::AudioTake { t: t as u8, s: slot, buf, frames: n, start: r.start, beats });
            }
            RecKind::Midi { mut notes, open, overdub, .. } => {
                for (key, idx) in open.iter().enumerate() {
                    if *idx >= 0 {
                        if let Some(n) = notes.get_mut(*idx as usize) {
                            let _ = key;
                            n.len = (end - r.start - n.start).max(0.0625);
                        }
                    }
                }
                self.emit(Evt::MidiTake { t: t as u8, s: slot, notes, start: r.start, beats, overdub });
            }
        }
        if !playing_same {
            let has = self.ts[t].slots[slot as usize].is_some();
            self.set_state(t, slot, if has { STOPPED } else { EMPTY });
        } else {
            self.set_state(t, slot, PLAYING);
        }
        if !(0..TRACKS).any(|i| self.ts[i].rec.is_some() || matches!(self.ts[i].queue[2], Some(_))) {
            self.link.counting_in.store(false, Ordering::Relaxed);
        }
    }

    // ------------------------------------------------------------- voice logic

    fn launch(&mut self, t: usize, slot: u8, at: f64, beat_now: f64) {
        let Some(clip) = self.ts[t].slots[slot as usize].clone() else { return };
        let old_slot = self.ts[t].voice.slot;
        if self.ts[t].voice.clip.is_some() {
            self.stop_voice(t, beat_now);
        }
        let at = at.max(0.0);
        let ts = &mut self.ts[t];
        ts.voice.until = if clip.looping { NEVER } else { at + clip.len };
        ts.voice.clip = Some(clip);
        ts.voice.slot = slot as i32;
        ts.voice.shift = -at;
        ts.voice.fpos = 0.0;
        ts.voice.emitted_to = at;
        self.link.playing[t].store(slot as i32, Ordering::Relaxed);
        self.set_state(t, slot, PLAYING);
        let _ = old_slot;
        self.emit(Evt::Started { t: t as u8, s: slot, beat: at });
    }

    /// Looks up what the arrangement plays at `beat` and sets the voice up.
    fn arr_refresh(&mut self, t: usize, beat: f64) {
        let g = self.g;
        let ts = &mut self.ts[t];
        let Some(arr) = ts.arr.clone() else {
            ts.voice.until = NEVER;
            return;
        };
        // Arrangement time: the beat, folded into the loop region when it is on.
        let (ta, shift_t, wrap_in) = if g.loop_on && g.loop_b > g.loop_a + 1e-6 {
            if beat >= g.loop_b {
                let span = g.loop_b - g.loop_a;
                let ta = g.loop_a + (beat - g.loop_a).rem_euclid(span);
                (ta, ta - beat, g.loop_b - ta)
            } else {
                (beat, 0.0, g.loop_b - beat)
            }
        } else {
            (beat, 0.0, NEVER)
        };
        let ta_eps = ta + 1e-9;
        let found = arr.iter().find(|c| ta_eps >= c.start && ta_eps < c.start + c.len);
        let mut until = beat + wrap_in;
        match found {
            Some(c) => {
                let end = c.start + c.len;
                until = until.min(beat + (end - ta));
                let same = ts.voice.clip.as_ref().is_some_and(|v| Arc::ptr_eq(v, &c.clip));
                let shift = shift_t - c.start + c.offset;
                if !same {
                    if let Some(old) = ts.voice.clip.replace(Arc::clone(&c.clip)) {
                        let _ = self.link.evt.push(Evt::Retire(Retired::Clip(old))).map_err(|e| std::mem::forget(e));
                    }
                    ts.voice.fpos = 0.0;
                    ts.voice.emitted_to = beat;
                    ts.n_act = 0;
                    ts.all_off();
                }
                ts.voice.shift = shift;
                ts.voice.slot = -2;
                self.link.playing[t].store(-2, Ordering::Relaxed);
            }
            None => {
                if let Some(old) = ts.voice.clip.take() {
                    let _ = self.link.evt.push(Evt::Retire(Retired::Clip(old))).map_err(|e| std::mem::forget(e));
                    ts.n_act = 0;
                    ts.all_off();
                }
                ts.voice.slot = -1;
                self.link.playing[t].store(-1, Ordering::Relaxed);
                if let Some(next) = arr.iter().filter(|c| c.start > ta_eps).map(|c| c.start).fold(None, |m: Option<f64>, s| Some(m.map_or(s, |x| x.min(s)))) {
                    until = until.min(beat + (next - ta));
                }
            }
        }
        // Never ask to be woken at (or before) now.
        ts.voice.until = until.max(beat + 1e-6);
    }

    // --------------------------------------------------------------- the block

    /// Renders `frames` (<= MAXB) samples starting at the clock's `snap`.
    pub fn block(&mut self, snap: &Snap, sr: f32, frames: usize) {
        let frames = frames.min(MAXB);
        let bps = (snap.bpm.max(1.0) as f64) / 60.0 / sr.max(1.0) as f64;
        let beat0 = snap.beat;
        let running = snap.running;
        self.link.beat.set(beat0 as f32);
        self.link.sr.store(sr as u32, Ordering::Relaxed);

        // Commands first, so a launch asked for in this block can start in it.
        let mut guard = 0;
        while let Some(c) = self.link.cmd.pop() {
            self.command(c, beat0, running);
            guard += 1;
            if guard > 256 {
                break;
            }
        }

        // The transport restarted or stopped.
        if snap.epoch != self.last_epoch {
            if self.last_epoch != u64::MAX {
                for t in 0..TRACKS {
                    self.finish_rec(t, beat0);
                    let ts = &mut self.ts[t];
                    ts.voice.shift = 0.0;
                    ts.voice.fpos = 0.0;
                    ts.voice.emitted_to = 0.0;
                    if ts.arr_mode {
                        ts.voice.until = f64::NEG_INFINITY;
                    }
                    for q in ts.queue.iter_mut().flatten() {
                        if q.at > 0.0 {
                            q.at = AT_START;
                        }
                    }
                    ts.n_act = 0;
                    ts.all_off();
                }
            }
            self.last_epoch = snap.epoch;
            self.last_floor = -1;
            self.count_in_until = self.count_in_until.min(self.g.bar);
        }
        if self.was_running && !running {
            for t in 0..TRACKS {
                self.finish_rec(t, beat0);
                self.notes_off(t);
            }
            self.link.counting_in.store(false, Ordering::Relaxed);
        }
        self.was_running = running;

        for i in 0..frames {
            self.out_l[i] = 0.0;
            self.out_r[i] = 0.0;
            self.ra[i] = 0.0;
            self.rb[i] = 0.0;
        }

        for t in 0..TRACKS {
            self.pull_input(t, frames);
            if running {
                self.render_track(t, beat0, bps, frames, sr);
            } else {
                self.ts[t].sig[..frames].fill(0.0);
                if self.ts[t].p.arm && self.ts[t].p.monitor {
                    let n = frames;
                    let (sig, inb) = {
                        let ts = &mut self.ts[t];
                        (&mut ts.sig, &ts.in_buf)
                    };
                    sig[..n].copy_from_slice(&inb[..n]);
                }
            }
        }

        self.prepare_mods(snap, sr, frames, beat0, running);
        for t in 0..TRACKS {
            self.mix_track(t, beat0, bps, frames, sr);
        }

        self.finish_mix(snap, sr, frames, beat0, bps, running, snap.bpm);
    }

    /// After every track has rendered and before any is mixed: each track's signal for keys and meters, the
    /// modulators' new values, and the offsets the routes make.
    fn prepare_mods(&mut self, snap: &Snap, sr: f32, frames: usize, beat0: f64, running: bool) {
        for t in 0..TRACKS {
            let ts = &mut self.ts[t];
            let eff = &mut self.eff[t];
            let mut used_tap = false;
            if ts.p.midi {
                if let Some(src) = ts.tap.as_ref() {
                    used_tap = true;
                    match src.try_lock() {
                        Ok(b) => {
                            let n = b.len().min(frames);
                            eff[..n].copy_from_slice(&b[..n]);
                            eff[n..frames].fill(0.0);
                        }
                        Err(_) => eff[..frames].fill(0.0),
                    }
                }
            }
            if !used_tap {
                eff[..frames].copy_from_slice(&ts.sig[..frames]);
            }
            let pk = eff[..frames].iter().fold(0.0f32, |m, v| m.max(v.abs()));
            ts.lvl = if pk.is_finite() { pk.min(1.0) } else { 0.0 };
            if !ts.p.midi {
                if pk > 0.1 && !ts.hot {
                    ts.hot = true;
                    ts.trig = ts.trig.wrapping_add(1);
                } else if pk < 0.03 {
                    ts.hot = false;
                }
            }
        }
        let cfg = self.mods.cfg;
        let trig = self.ts[cfg.env.src as usize % TRACKS].trig;
        let level = self.ts[cfg.fol.src as usize % TRACKS].lvl;
        self.mods.tick(frames, sr, snap.bpm, beat0, running, trig, level);
        for k in 0..N_BUILTIN {
            self.link.mod_out[k].set(self.mods.out[k]);
        }
        let mut d = Deltas::default();
        for r in self.routes.iter() {
            let t = r.t as usize;
            if t >= TRACKS {
                continue;
            }
            let v = match r.src as usize {
                s if s < N_BUILTIN => self.mods.out[s],
                s if s - N_BUILTIN < N_EXT => self.link.ext[s - N_BUILTIN].get(),
                _ => continue,
            };
            let a = amount(r.src, v, r.depth);
            match r.dst {
                0..=3 => d.track[t][r.dst as usize] += a,
                4 => {
                    if (r.slot as usize) < SLOTS && (r.param as usize) < NPAR {
                        d.fx[t][r.slot as usize][r.param as usize] += a;
                    }
                }
                _ => {}
            }
        }
        self.deltas = d;
        for t in 0..TRACKS {
            for j in 0..4 {
                self.link.mod_live[t][j].set(d.track[t][j]);
            }
        }
    }

    fn pull_input(&mut self, t: usize, frames: usize) {
        let ts = &mut self.ts[t];
        let want = !ts.p.midi && (ts.p.arm || ts.p.monitor || ts.rec.is_some());
        if !want {
            ts.in_buf[..frames].fill(0.0);
        } else if let Some(src) = ts.audio_in.as_ref() {
            match src.try_lock() {
                Ok(b) => {
                    let n = b.len().min(frames);
                    ts.in_buf[..n].copy_from_slice(&b[..n]);
                    ts.in_buf[n..frames].fill(0.0);
                }
                Err(_) => ts.in_buf[..frames].fill(0.0),
            }
        } else {
            ts.in_buf[..frames].fill(0.0);
        }
        if ts.p.midi {
            if let Some(inbox) = ts.midi_in.as_ref() {
                if ts.p.arm || ts.rec.is_some() {
                    inbox.poll(&mut ts.view);
                }
            }
        }
    }

    fn idx_of(at: f64, beat0: f64, bps: f64, frames: usize) -> usize {
        if at <= beat0 + 1e-9 {
            0
        } else {
            let x = (at - beat0) / bps;
            if x >= frames as f64 { usize::MAX } else { x.ceil() as usize }
        }
    }

    fn render_track(&mut self, t: usize, beat0: f64, bps: f64, frames: usize, sr: f32) {
        // Arrangement lanes find their clip before anything else.
        if self.ts[t].arr_mode && self.ts[t].voice.until <= beat0 {
            self.arr_refresh(t, beat0.max(0.0));
        }
        let mut i0 = 0usize;
        let mut spins = 0;
        loop {
            spins += 1;
            let mut ev = usize::MAX;
            {
                let ts = &self.ts[t];
                for q in ts.queue.iter().flatten() {
                    ev = ev.min(Self::idx_of(q.at, beat0, bps, frames));
                }
                if ts.voice.until.is_finite() {
                    ev = ev.min(Self::idx_of(ts.voice.until, beat0, bps, frames));
                }
                if let Some(r) = ts.rec.as_ref() {
                    if r.end.is_finite() {
                        ev = ev.min(Self::idx_of(r.end, beat0, bps, frames));
                    }
                }
            }
            let ev = ev.max(i0);
            if ev >= frames || spins > 24 {
                self.render_span(t, i0, frames, beat0, bps, sr);
                break;
            }
            self.render_span(t, i0, ev, beat0, bps, sr);
            self.apply_due(t, ev, beat0, bps, frames);
            i0 = ev;
        }
        // Read-outs for the UI.
        let ts = &self.ts[t];
        if let Some(c) = ts.voice.clip.as_ref() {
            let ph = beat0 + ts.voice.shift;
            let f = if c.looping { ph.rem_euclid(c.len) } else { ph.clamp(0.0, c.len) };
            self.link.phase[t].set((f / c.len) as f32);
        }
    }

    /// Applies every event due at sample `idx`.
    fn apply_due(&mut self, t: usize, idx: usize, beat0: f64, bps: f64, frames: usize) {
        let beat_e = beat0 + idx as f64 * bps;
        // Stops, then launches, then recordings, in that order.
        for k in [1usize, 0, 2] {
            let due = self.ts[t].queue[k].as_ref().is_some_and(|q| Self::idx_of(q.at, beat0, bps, frames) <= idx);
            if !due {
                continue;
            }
            let Some(q) = self.ts[t].queue[k].take() else { continue };
            match q.act {
                Act::Stop => self.stop_voice(t, beat_e),
                Act::Launch(s) => self.launch(t, s, q.at.max(0.0), beat_e),
                a @ (Act::RecAudio { .. } | Act::RecMidi { .. }) => {
                    self.start_rec(t, a, q.at.max(0.0));
                }
            }
        }
        // A voice whose time is up: a one-shot that finished, or an arrangement boundary.
        if self.ts[t].voice.until.is_finite() && Self::idx_of(self.ts[t].voice.until, beat0, bps, frames) <= idx {
            if self.ts[t].arr_mode {
                self.arr_refresh(t, beat_e);
            } else {
                self.stop_voice(t, beat_e);
            }
        }
        // A recording that reached its end.
        let end_due = self.ts[t].rec.as_ref().is_some_and(|r| r.end.is_finite() && Self::idx_of(r.end, beat0, bps, frames) <= idx);
        if end_due {
            self.finish_rec(t, beat_e);
        }
    }

    /// Renders samples [a, b) of track `t` with the state as it is.
    fn render_span(&mut self, t: usize, a: usize, b: usize, beat0: f64, bps: f64, sr: f32) {
        if b <= a {
            return;
        }
        let beat_a = beat0 + a as f64 * bps;
        let beat_b = beat0 + b as f64 * bps;
        let swing = self.g.swing;
        // -- recording --
        {
            let ts = &mut self.ts[t];
            if let Some(r) = ts.rec.as_mut() {
                if let RecKind::Audio { buf, n } = &mut r.kind {
                    let room = buf.len() - *n;
                    let take = (b - a).min(room);
                    buf[*n..*n + take].copy_from_slice(&ts.in_buf[a..a + take]);
                    *n += take;
                    if *n >= buf.len() {
                        r.end = r.end.min(beat_b);
                    }
                }
            }
        }
        // MIDI recording is block-accurate: the input's notes are folded in once per span.
        self.record_midi(t, beat_a);

        let ts = &mut self.ts[t];
        let monitor = ts.p.arm && ts.p.monitor && !ts.p.midi;
        let Some(clip) = ts.voice.clip.clone() else {
            if monitor {
                ts.sig[a..b].copy_from_slice(&ts.in_buf[a..b]);
            } else {
                ts.sig[a..b].fill(0.0);
            }
            return;
        };
        match &clip.body {
            Body::Audio { data, start_f, end_f, gain, reverse, warp } => {
                let region = end_f - start_f;
                let native = data.rate as f64 / sr.max(1.0) as f64;
                let mut ended = false;
                let shift = ts.voice.shift;
                let mut fpos = ts.voice.fpos;
                let looping = clip.looping;
                let len = clip.len;
                let samples = &data.samples[..];
                for i in a..b {
                    let ph = beat0 + i as f64 * bps + shift;
                    if ph < 0.0 {
                        ts.sig[i] = 0.0;
                        continue;
                    }
                    if !looping && ph >= len {
                        ended = true;
                        ts.sig[i] = 0.0;
                        continue;
                    }
                    let mut pos = if *warp {
                        start_f + ph.rem_euclid(len) / len * region
                    } else {
                        fpos += native;
                        if fpos >= region {
                            fpos -= region * (fpos / region).floor();
                        }
                        start_f + fpos
                    };
                    if *reverse {
                        pos = end_f - 1.0 - (pos - start_f);
                    }
                    let i0 = pos.floor().max(0.0) as usize;
                    let fr = (pos - pos.floor()) as f32;
                    let s0 = samples.get(i0).copied().unwrap_or(0.0);
                    let s1 = samples.get(i0 + 1).copied().unwrap_or(s0);
                    ts.sig[i] = (s0 + (s1 - s0) * fr) * gain;
                }
                ts.voice.fpos = fpos;
                if monitor {
                    for i in a..b {
                        ts.sig[i] += ts.in_buf[i];
                    }
                }
                let _ = ended; // the voice's `until` ends a one-shot at its exact sample
            }
            Body::Midi { .. } => {
                ts.sig[a..b].fill(0.0);
                let from = ts.voice.emitted_to;
                Self::emit_notes(ts, &clip, from, beat_b, swing);
                ts.voice.emitted_to = beat_b.max(ts.voice.emitted_to);
            }
        }
    }

    /// Plays every note of `clip` that starts in beats [a, b), and releases the due ones.
    fn emit_notes(ts: &mut Ts, clip: &ClipRt, a: f64, b: f64, swing: f64) {
        let Body::Midi { notes, loop_start } = &clip.body else { return };
        let len = clip.len;
        let route = clip.route.load(Ordering::Relaxed);
        let over = route < MAX_INSTRUMENTS;
        let shift = ts.voice.shift;
        // Windows are [a, b) shifted down by a hair, so a note that lands within
        // float error of a block edge belongs to exactly one of the two blocks.
        let pa = (a + shift - 1e-9).max(0.0);
        let mut pb = b + shift - 1e-9;
        if !clip.looping {
            pb = pb.min(len);
        }
        if pb > pa {
            let k0 = (pa / len).floor() as i64;
            let k1 = ((pb - 1e-12) / len).floor() as i64;
            for k in k0..=k1.min(k0 + 64) {
                let base = k as f64 * len;
                let ta = (pa - base).max(0.0);
                let tb = (pb - base).min(len);
                for n in notes.iter() {
                    let rel = n.start - loop_start;
                    let rel = if swing > 0.0 && rel >= 0.0 && ((rel % 0.5) - 0.25).abs() < 0.02 { (rel + swing).min(len - 1e-6).max(rel) } else { rel };
                    if rel < 0.0 || rel >= len || rel < ta || rel >= tb {
                        continue;
                    }
                    if ts.n_act >= ts.active.len() {
                        continue;
                    }
                    let on_abs = base + rel - shift;
                    let off_abs = on_abs + n.len.min(len - rel).max(0.03125);
                    ts.trig = ts.trig.wrapping_add(1);
                    if over {
                        ts.over.on(route, n.key, n.vel);
                    } else {
                        ts.out.note_on(n.key, n.vel);
                    }
                    ts.active[ts.n_act] = (n.key, off_abs, if over { route } else { NO_ROUTE });
                    ts.n_act += 1;
                }
            }
        }
        // Release what has run its length.
        let mut i = 0;
        while i < ts.n_act {
            if ts.active[i].1 <= b + 1e-9 {
                if ts.active[i].2 == NO_ROUTE {
                    ts.out.note_off(ts.active[i].0);
                } else {
                    ts.over.off(ts.active[i].0);
                }
                ts.n_act -= 1;
                ts.active[i] = ts.active[ts.n_act];
            } else {
                i += 1;
            }
        }
    }

    fn record_midi(&mut self, t: usize, beat: f64) {
        let ts = &mut self.ts[t];
        let Some(r) = ts.rec.as_mut() else { return };
        let RecKind::Midi { notes, open, prev, len, overdub } = &mut r.kind else { return };
        if beat + 1e-9 < r.start {
            return;
        }
        let rel = beat - r.start;
        let at = if *overdub { rel.rem_euclid(*len) } else { rel };
        for k in 0..128usize {
            let held = ts.view.keys[k] != 0;
            if ts.view.strikes[k] != prev[k] {
                prev[k] = ts.view.strikes[k];
                if open[k] >= 0 {
                    if let Some(n) = notes.get_mut(open[k] as usize) {
                        n.len = (at - n.start).max(0.0625);
                    }
                    open[k] = -1;
                }
                if notes.len() < MAX_NOTES {
                    notes.push(Note { start: at, len: 0.25, key: k as u8, vel: ts.view.keys[k].max(1) });
                    open[k] = notes.len() as i32 - 1;
                    self.link.rec_notes[t].store(notes.len() as u32, Ordering::Relaxed);
                }
            }
            if !held && open[k] >= 0 {
                if let Some(n) = notes.get_mut(open[k] as usize) {
                    let mut l = at - n.start;
                    if l < 0.0 {
                        l += *len; // released after the loop wrapped
                    }
                    n.len = l.max(0.0625);
                }
                open[k] = -1;
            }
        }
    }

    /// Mixes track `t`'s rendered signal into the master and the return buses.
    fn mix_track(&mut self, t: usize, beat0: f64, bps: f64, frames: usize, sr: f32) {
        let _ = bps;
        let ts = &mut self.ts[t];
        // Automation of the playing clip, read once per block.
        let mut tgt = [ts.p.vol, ts.p.pan, ts.p.sa, ts.p.sb];
        let mut serial = 0u64;
        if let Some(c) = ts.voice.clip.as_ref() {
            let ph = beat0 + ts.voice.shift;
            let ph = if c.looping { ph.rem_euclid(c.len) } else { ph.clamp(0.0, c.len) };
            let mut k = 0;
            for l in c.auto.iter() {
                let Some(v) = lane_eval(&l.pts, &l.curves, ph) else { continue };
                match l.param {
                    AutoParam::Vol => tgt[0] = v,
                    AutoParam::Pan => tgt[1] = v,
                    AutoParam::SendA => tgt[2] = v,
                    AutoParam::SendB => tgt[3] = v,
                    AutoParam::Mod(i) => {
                        if let Some(m) = self.mod_hold.get_mut(i as usize) {
                            *m = v;
                        }
                    }
                    AutoParam::Dev => {
                        if k < MAX_DEV {
                            self.link.dev_val[t][k].set(v);
                            k += 1;
                        }
                    }
                }
            }
            if k > 0 {
                serial = c.serial;
            }
        }
        self.link.dev_serial[t].store(serial, Ordering::Relaxed);
        // The routes' offsets: on top of the automation, and the setting itself is left as it was.
        let dl = self.deltas.track[t];
        tgt[0] = (tgt[0] + dl[0]).clamp(0.0, 1.5);
        tgt[1] = (tgt[1] + dl[1]).clamp(-1.0, 1.0);
        tgt[2] = (tgt[2] + dl[2]).clamp(0.0, 1.0);
        tgt[3] = (tgt[3] + dl[3]).clamp(0.0, 1.0);
        for (i, v) in tgt.iter().enumerate() {
            self.link.live[t][i].set(*v);
        }
        // The insert chain, before the strip.
        let mut chained = false;
        for k in 0..SLOTS {
            let mut rt = ts.p.fx[k];
            if !rt.active() {
                ts.fx_live[k] = false;
                self.link.gr[t][k].set(0.0);
                continue;
            }
            if !ts.fx_live[k] {
                ts.fx[k].reset();
                ts.fx_live[k] = true;
            }
            if !chained {
                ts.pre[..frames].copy_from_slice(&ts.sig[..frames]);
                chained = true;
            }
            for j in 0..NPAR {
                rt.p[j] = (rt.p[j] + self.deltas.fx[t][k][j]).clamp(0.0, 1.0);
            }
            let mut use_app = false;
            if rt.kind.takes_key() && rt.key == KEY_APP {
                use_app = true;
                match ts.fx_key[k].as_ref().map(|a| a.try_lock()) {
                    Some(Ok(b)) => {
                        let n = b.len().min(frames);
                        ts.key_buf[..n].copy_from_slice(&b[..n]);
                        ts.key_buf[n..frames].fill(0.0);
                    }
                    _ => ts.key_buf[..frames].fill(0.0),
                }
            }
            let key: Option<&[f32]> = if !rt.kind.takes_key() || rt.key == KEY_OWN {
                None
            } else if use_app {
                Some(&ts.key_buf[..frames])
            } else if (rt.key as usize) < TRACKS {
                Some(&self.eff[rt.key as usize][..frames])
            } else {
                None
            };
            ts.fx[k].process(&rt, key, &mut ts.pre[..frames], sr);
            self.link.gr[t][k].set(ts.fx[k].gr);
        }
        let audible = if ts.p.audible { 1.0 } else { 0.0 };
        let target = [tgt[0] * audible, tgt[1], tgt[2], tgt[3]];
        let mut peak = 0.0f32;
        let k = 0.003f32;
        for i in 0..frames {
            for j in 0..4 {
                ts.g[j] += (target[j] - ts.g[j]) * k;
            }
            let x = if chained { ts.pre[i] } else { ts.sig[i] } * ts.g[0];
            ts.mono[i] = x;
            let ang = (ts.g[1].clamp(-1.0, 1.0) + 1.0) * std::f32::consts::FRAC_PI_4;
            self.out_l[i] += x * ang.cos() * std::f32::consts::SQRT_2;
            self.out_r[i] += x * ang.sin() * std::f32::consts::SQRT_2;
            self.ra[i] += x * ts.g[2];
            self.rb[i] += x * ts.g[3];
            peak = peak.max(x.abs());
        }
        ts.peak = peak.max(ts.peak * 0.9);
        self.link.peak[t].set(ts.peak);
    }


    #[allow(clippy::too_many_arguments)]
    fn finish_mix(&mut self, snap: &Snap, sr: f32, frames: usize, beat0: f64, bps: f64, running: bool, bpm: f32) {
        let g = self.g;
        let secs = (g.del_beats * 60.0 / bpm.max(1.0) as f64) as f32;
        for i in 0..frames {
            let (rl, rr) = self.rev.tick(self.ra[i], g.rev_size, sr);
            let (dl, dr) = self.del.tick(self.rb[i], secs, g.del_fb, sr);
            self.out_l[i] += rl * g.rev_level + dl * g.del_level;
            self.out_r[i] += rr * g.rev_level + dr * g.del_level;
            self.peak_r[0] = self.peak_r[0].max((rl * g.rev_level).abs());
            self.peak_r[1] = self.peak_r[1].max((dl * g.del_level).abs());
        }
        // The click: on every beat while enabled, and through a count-in.
        let counting = running && beat0 < self.count_in_until;
        if running && (g.metronome || counting) {
            for i in 0..frames {
                let b = beat0 + i as f64 * bps;
                let fl = b.floor() as i64;
                if fl != self.last_floor && b >= 0.0 {
                    self.last_floor = fl;
                    self.click_left = (sr * 0.03) as usize;
                    let accent = (fl as f64 % g.bar.max(1.0)).abs() < 0.5;
                    self.click_hz = if accent { 1500.0 } else { 1000.0 };
                    self.click_phase = 0.0;
                }
                if self.click_left > 0 {
                    let env = self.click_left as f32 / (sr * 0.03);
                    let c = (self.click_phase * std::f32::consts::TAU).sin() * 0.3 * env;
                    self.click_phase = (self.click_phase + self.click_hz / sr).fract();
                    self.click_left -= 1;
                    self.out_l[i] += c;
                    self.out_r[i] += c;
                }
            }
        } else {
            self.last_floor = (beat0.floor() as i64).max(-1);
        }
        if self.link.counting_in.load(Ordering::Relaxed) && beat0 >= self.count_in_until {
            self.link.counting_in.store(false, Ordering::Relaxed);
        }
        for i in 0..frames {
            self.out_l[i] *= g.master;
            self.out_r[i] *= g.master;
            self.peak_m[0] = self.peak_m[0].max(self.out_l[i].abs());
            self.peak_m[1] = self.peak_m[1].max(self.out_r[i].abs());
        }
        for k in 0..2 {
            self.link.master_peak[k].set(self.peak_m[k]);
            self.link.ret_peak[k].set(self.peak_r[k]);
            self.peak_m[k] *= 0.85;
            self.peak_r[k] *= 0.85;
        }
        for k in 0..4 {
            self.link.modv[k].set(self.mod_hold[k]);
        }
        let _ = snap;
    }
}

#[cfg(test)]
pub mod tests;
