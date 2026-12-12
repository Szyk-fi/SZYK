//! What the interface and the audio thread share: the settings, a lock-free queue of commands (the stomp, the pads),
//! the pedals handed over for each effect stage, and everything the audio thread reports back for the screen.
//! Nothing here blocks the audio thread: it only ever `try_lock`s the pedal mailboxes.

use super::settings::*;
use crate::apps::pedalboard::defs::{Pedal, PedalDef};
use crate::util::AtomicF32;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, AtomicU8, AtomicUsize, Ordering::*};
use std::sync::Mutex;

/// A command from the interface. Packed in a `u32`: the kind in the low byte, an argument above it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmd {
    /// The one footswitch: record, play, overdub, next part (see `engine::Engine::stomp`).
    Stomp,
    /// Stop everything / start again. `revert`: the stomp just before was the first half of a double tap; take back
    /// what it started (an overdub or a recording) before stopping.
    StopStart { revert: bool },
    /// Go to song part `k` (at the next bar line while the band runs, with a fill).
    Part(u8),
    Undo(u8),
    Clear(u8),
    Half(u8),
    Double(u8),
    Mute(u8),
    /// Record the next take on this track instead of the part's own (255: the part decides again).
    Arm(u8),
    Fill,
    ClearNotches,
    /// Empty every loop and go to the first part, stopped: a new song.
    NewSong,
}

impl Cmd {
    pub fn pack(self) -> u32 {
        let (k, a) = match self {
            Cmd::Stomp => (1, 0),
            Cmd::StopStart { revert } => (2, revert as u8),
            Cmd::Part(p) => (3, p),
            Cmd::Undo(t) => (4, t),
            Cmd::Clear(t) => (5, t),
            Cmd::Half(t) => (6, t),
            Cmd::Double(t) => (7, t),
            Cmd::Mute(t) => (8, t),
            Cmd::Arm(t) => (9, t),
            Cmd::Fill => (10, 0),
            Cmd::ClearNotches => (11, 0),
            Cmd::NewSong => (12, 0),
        };
        k | (a as u32) << 8
    }
    pub fn unpack(x: u32) -> Option<Cmd> {
        let a = (x >> 8) as u8;
        Some(match x & 0xff {
            1 => Cmd::Stomp,
            2 => Cmd::StopStart { revert: a != 0 },
            3 => Cmd::Part(a),
            4 => Cmd::Undo(a),
            5 => Cmd::Clear(a),
            6 => Cmd::Half(a),
            7 => Cmd::Double(a),
            8 => Cmd::Mute(a),
            9 => Cmd::Arm(a),
            10 => Cmd::Fill,
            11 => Cmd::ClearNotches,
            12 => Cmd::NewSong,
            _ => return None,
        })
    }
}

const QCAP: usize = 64;

/// One writer (the interface), one reader (the audio thread), no locks: the commands keep their order.
pub struct CmdQueue {
    slots: [AtomicU32; QCAP],
    head: AtomicUsize,
    tail: AtomicUsize,
}

impl CmdQueue {
    pub fn new() -> Self {
        CmdQueue { slots: std::array::from_fn(|_| AtomicU32::new(0)), head: AtomicUsize::new(0), tail: AtomicUsize::new(0) }
    }
    /// False when the queue is full (64 commands the audio thread has not looked at: it is not running).
    pub fn push(&self, c: Cmd) -> bool {
        let h = self.head.load(Relaxed);
        if h.wrapping_sub(self.tail.load(Acquire)) >= QCAP {
            return false;
        }
        self.slots[h % QCAP].store(c.pack(), Relaxed);
        self.head.store(h.wrapping_add(1), Release);
        true
    }
    pub fn pop(&self) -> Option<Cmd> {
        let t = self.tail.load(Relaxed);
        if t == self.head.load(Acquire) {
            return None;
        }
        let x = self.slots[t % QCAP].load(Relaxed);
        self.tail.store(t.wrapping_add(1), Release);
        Cmd::unpack(x)
    }
}

/// A pedal on its way to a stage: the pedal, what it is, and which of its controls the stage's A, B and C knobs move.
pub struct StageMsg {
    pub pedal: Option<Box<dyn Pedal>>,
    pub def: Option<&'static PedalDef>,
    pub knobs: [usize; 3],
}

/// The state of a loop track, as the audio thread reports it.
pub const T_EMPTY: u8 = 0;
pub const T_ARMED: u8 = 1;
pub const T_REC: u8 = 2;
pub const T_PLAY: u8 = 3;
pub const T_DUB: u8 = 4;
pub const T_NAMES: [&str; 5] = ["EMPTY", "WAITING", "RECORDING", "PLAYING", "OVERDUB"];

pub const TUNER_RING: usize = 4096;
pub const NNOTCH: usize = 4;

/// What the audio thread reports.
pub struct Status {
    pub track_state: [AtomicU8; TRACKS],
    pub track_len: [AtomicU32; TRACKS],
    pub track_pos: [AtomicF32; TRACKS],
    pub track_layer: [AtomicBool; TRACKS],
    pub track_level: [AtomicF32; TRACKS],
    pub track_heard: [AtomicBool; TRACKS],
    pub muted: [AtomicBool; TRACKS],
    /// The track the next take goes to (255: none, the part records nothing).
    pub armed: AtomicU8,
    pub part: AtomicU8,
    /// The part asked for and waiting for the bar line (255: none).
    pub pending: AtomicU8,
    pub running: AtomicBool,
    /// Samples in a bar, once the tempo is set (0 before).
    pub bar: AtomicU32,
    /// Where the transport is in the bar, 0..1.
    pub phase: AtomicF32,
    /// Bars since the transport started.
    pub bars: AtomicU64,
    /// The loops hold the tempo (it cannot change until they are emptied).
    pub locked: AtomicBool,
    /// The song has ended (the outro's stomp): the next stomp starts the next song.
    pub ended: AtomicBool,
    pub band_on: AtomicBool,
    pub playing: AtomicBool,
    pub chord: AtomicI32,
    pub candidate: AtomicI32,
    pub chord_score: AtomicF32,
    pub chroma: [AtomicF32; 12],
    pub intensity: AtomicF32,
    pub onsets: AtomicU32,
    pub bass_note: AtomicI32,
    pub in_level: AtomicF32,
    pub out_level: AtomicF32,
    pub limiter_gr: AtomicF32,
    pub notch_hz: [AtomicF32; NNOTCH],
    pub howl_hz: AtomicF32,
    pub cpu: AtomicF32,
    /// Channels of the device block the last callback was given (how many outputs the rack can use).
    pub out_channels: AtomicU32,
    /// What the last stomp did, for the status line (a `Said` value).
    pub said: AtomicU8,
    pub said_serial: AtomicU32,
    pub drum_hits: AtomicU32,
    pub level_now: AtomicU8,
}

/// What the status line says after a stomp.
pub const SAID: [&str; 12] = ["", "RECORD AT THE BAR", "RECORDING", "PLAYING", "OVERDUB", "NEXT PART AT THE BAR", "SONG ENDS AT THE BAR", "STOPPED", "STARTED", "NOTHING TO UNDO", "UNDONE", "LOOP IS FULL"];

pub struct Shared {
    pub v: Vec<AtomicF32>,
    pub source: AtomicUsize,
    pub rate: AtomicF32,
    pub cmds: CmdQueue,
    pub part_drums: [AtomicU8; NPART],
    pub part_mask: [AtomicU8; NPART],
    /// 0: the part records nothing; 1..4: the track.
    pub part_rec: [AtomicU8; NPART],
    pub inbox: Vec<Mutex<Option<StageMsg>>>,
    pub retired: Vec<Mutex<Option<StageMsg>>>,
    pub st: Status,
    pub tuner: Vec<AtomicF32>,
    pub tuner_w: AtomicUsize,
    /// Bumped by `App::silence`: the audio thread drops every voice.
    pub panic: AtomicU32,
}

impl Shared {
    pub fn new() -> Shared {
        let f = |x: f32| AtomicF32::new(x);
        Shared {
            v: DEFS.iter().map(|d| AtomicF32::new(d.def)).collect(),
            source: AtomicUsize::new(crate::audio_bus::NO_SOURCE),
            rate: f(48_000.0),
            cmds: CmdQueue::new(),
            part_drums: std::array::from_fn(|_| AtomicU8::new(2)),
            part_mask: std::array::from_fn(|_| AtomicU8::new(1)),
            part_rec: std::array::from_fn(|_| AtomicU8::new(0)),
            inbox: (0..NSTAGE).map(|_| Mutex::new(None)).collect(),
            retired: (0..NSTAGE).map(|_| Mutex::new(None)).collect(),
            st: Status {
                track_state: std::array::from_fn(|_| AtomicU8::new(T_EMPTY)),
                track_len: std::array::from_fn(|_| AtomicU32::new(0)),
                track_pos: std::array::from_fn(|_| f(0.0)),
                track_layer: std::array::from_fn(|_| AtomicBool::new(false)),
                track_level: std::array::from_fn(|_| f(1.0)),
                track_heard: std::array::from_fn(|_| AtomicBool::new(false)),
                muted: std::array::from_fn(|_| AtomicBool::new(false)),
                armed: AtomicU8::new(0),
                part: AtomicU8::new(0),
                pending: AtomicU8::new(255),
                running: AtomicBool::new(false),
                bar: AtomicU32::new(0),
                phase: f(0.0),
                bars: AtomicU64::new(0),
                locked: AtomicBool::new(false),
                ended: AtomicBool::new(false),
                band_on: AtomicBool::new(false),
                playing: AtomicBool::new(false),
                chord: AtomicI32::new(-1),
                candidate: AtomicI32::new(-1),
                chord_score: f(0.0),
                chroma: std::array::from_fn(|_| f(0.0)),
                intensity: f(0.0),
                onsets: AtomicU32::new(0),
                bass_note: AtomicI32::new(-1),
                in_level: f(0.0),
                out_level: f(0.0),
                limiter_gr: f(1.0),
                notch_hz: std::array::from_fn(|_| f(0.0)),
                howl_hz: f(0.0),
                cpu: f(0.0),
                out_channels: AtomicU32::new(2),
                said: AtomicU8::new(0),
                said_serial: AtomicU32::new(0),
                drum_hits: AtomicU32::new(0),
                level_now: AtomicU8::new(0),
            },
            tuner: (0..TUNER_RING).map(|_| f(0.0)).collect(),
            tuner_w: AtomicUsize::new(0),
            panic: AtomicU32::new(0),
        }
    }

    pub fn get(&self, i: usize) -> f32 {
        self.v[i].get()
    }
    pub fn geti(&self, i: usize) -> usize {
        self.v[i].get().max(0.0).round() as usize
    }
    pub fn set(&self, i: usize, x: f32) {
        self.v[i].set(clamp_to(i, x));
    }
    pub fn say(&self, k: u8) {
        self.st.said.store(k, Relaxed);
        self.st.said_serial.fetch_add(1, Relaxed);
    }

    /// The newest `n` samples of the input the tuner listens to (oldest first). UI thread.
    pub fn tuner_tail(&self, n: usize) -> Vec<f32> {
        let n = n.min(TUNER_RING);
        let w = self.tuner_w.load(Acquire);
        (0..n).map(|k| self.tuner[(w + TUNER_RING - n + k) % TUNER_RING].get()).collect()
    }
}
