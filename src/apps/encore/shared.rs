//! The link between the screen thread and the audio thread: atomics only, so neither ever waits for the other.
//!
//! * the settings (`Table`), the held notes of each lane, the two hands, and the commands (keep, undo, clear);
//! * `History`: what was played in the last eight bars, written by the audio thread (it knows the beat), read by the
//!   catch (audio thread) and by the strip on screen;
//! * `LoopAtoms`: each lane's loop. The audio thread writes it when a catch or an undo changes it; the screen thread
//!   writes it when a band, a preset or a saved patch is loaded and bumps `load_rev`;
//! * `Out`: what the audio thread tells the screen. Every one of these comes from the running engine.

use super::model::*;
use crate::apps::voice_kit::Table;
use crate::util::AtomicF32;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicI64, AtomicU32, AtomicU64, AtomicU8, AtomicUsize, Ordering::Relaxed};

/// Notes the history remembers, over all four lanes. Eight bars of sixteenths on one lane is 128.
pub const HN: usize = 256;
/// Control points the history remembers: nine bars, so a keep of eight bars asked for up to a bar after its bar line
/// still finds all eight.
pub const HCTL: usize = CTLN + CTL_PER_BAR;
const HELD: u16 = 0xFFFF;
const EMPTY: u64 = u64::MAX;

/// One played note as the history keeps it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HistNote {
    /// The tick it started on (ticks since the engine started counting).
    pub on: i64,
    /// Its length in ticks; `None` while it is still held.
    pub len: Option<i64>,
    pub note: u8,
    pub vel: u8,
    pub lane: u8,
}

fn pack(on: i64, len: u16, note: u8, vel: u8, lane: u8) -> u64 {
    (on.clamp(0, 0xFFFF_FFFE) as u64) | (len as u64) << 32 | ((note & 127) as u64) << 48 | ((vel & 127) as u64) << 55 | ((lane & 3) as u64) << 62
}

pub struct History {
    notes: [AtomicU64; HN],
    head: AtomicU32,
    ctl: [[AtomicU8; HCTL]; HANDS],
    ctl_lane: [AtomicU8; HCTL],
    /// Per lane, the start of the newest note the ring has overwritten (`i64::MIN`: none): a catch whose window
    /// reaches back to it has lost notes.
    lost: [AtomicI64; LANES],
}

impl History {
    pub fn new() -> History {
        History { notes: std::array::from_fn(|_| AtomicU64::new(EMPTY)), head: AtomicU32::new(0), ctl: std::array::from_fn(|_| std::array::from_fn(|_| AtomicU8::new(CTL_NONE))), ctl_lane: std::array::from_fn(|_| AtomicU8::new(255)), lost: std::array::from_fn(|_| AtomicI64::new(i64::MIN)) }
    }

    /// The start of the newest note of `lane` that the ring has overwritten (`i64::MIN`: none).
    pub fn lost(&self, lane: u8) -> i64 {
        self.lost[(lane & 3) as usize].load(Relaxed)
    }

    /// A note went down. Returns its slot, for `close`.
    pub fn push(&self, on: i64, note: u8, vel: u8, lane: u8) -> usize {
        let slot = self.head.fetch_add(1, Relaxed) as usize % HN;
        if let Some(old) = self.get(slot) {
            let l = &self.lost[(old.lane & 3) as usize];
            l.store(l.load(Relaxed).max(old.on), Relaxed);
        }
        self.notes[slot].store(pack(on, HELD, note, vel.max(1), lane), Relaxed);
        slot
    }

    /// The note in `slot` came up at tick `off` (nothing happens if the slot has been reused since).
    pub fn close(&self, slot: usize, on: i64, note: u8, off: i64) {
        if slot >= HN {
            return;
        }
        let Some(h) = self.get(slot) else { return };
        if h.on != on.clamp(0, 0xFFFF_FFFE) || h.note != note || h.len.is_some() {
            return;
        }
        let len = (off - on).clamp(1, 0xFFFE) as u16;
        self.notes[slot].store(pack(h.on, len, h.note, h.vel, h.lane), Relaxed);
    }

    pub fn get(&self, slot: usize) -> Option<HistNote> {
        let v = self.notes[slot % HN].load(Relaxed);
        if v == EMPTY {
            return None;
        }
        let len = (v >> 32) as u16;
        Some(HistNote { on: (v & 0xFFFF_FFFF) as i64, len: (len != HELD).then_some(len as i64), note: ((v >> 48) & 127) as u8, vel: ((v >> 55) & 127) as u8, lane: ((v >> 62) & 3) as u8 })
    }

    /// The hands at control point `idx` (ticks / `CTL_TICKS`): the lane they were on (255: none) and each hand's value
    /// (`CTL_NONE`: that hand was away).
    pub fn write_ctl(&self, idx: i64, lane: u8, v: [u8; HANDS]) {
        let i = idx.rem_euclid(HCTL as i64) as usize;
        self.ctl_lane[i].store(lane, Relaxed);
        for h in 0..HANDS {
            self.ctl[h][i].store(v[h], Relaxed);
        }
    }

    pub fn ctl_at(&self, idx: i64) -> (u8, [u8; HANDS]) {
        let i = idx.rem_euclid(HCTL as i64) as usize;
        (self.ctl_lane[i].load(Relaxed), std::array::from_fn(|h| self.ctl[h][i].load(Relaxed)))
    }

    pub fn clear(&self) {
        for n in self.notes.iter() {
            n.store(EMPTY, Relaxed);
        }
        for l in self.lost.iter() {
            l.store(i64::MIN, Relaxed);
        }
        for i in 0..HCTL {
            self.ctl_lane[i].store(255, Relaxed);
            for h in 0..HANDS {
                self.ctl[h][i].store(CTL_NONE, Relaxed);
            }
        }
    }
}

/// One lane's loop as atomics.
pub struct LoopAtoms {
    pub rev: AtomicU32,
    bars: AtomicU8,
    n: AtomicU8,
    notes: [AtomicU64; MAXN],
    ctl: [[AtomicU8; CTLN]; HANDS],
}

impl LoopAtoms {
    pub fn new() -> LoopAtoms {
        LoopAtoms { rev: AtomicU32::new(0), bars: AtomicU8::new(0), n: AtomicU8::new(0), notes: std::array::from_fn(|_| AtomicU64::new(0)), ctl: std::array::from_fn(|_| std::array::from_fn(|_| AtomicU8::new(CTL_NONE))) }
    }

    pub fn store(&self, lp: &Loop) {
        // empty first, so a reader between the two never sees the new count with the old notes
        self.n.store(0, Relaxed);
        for (a, n) in self.notes.iter().zip(lp.notes.iter()).take(lp.n as usize) {
            a.store(n.at as u64 | (n.len as u64) << 16 | (n.note as u64) << 32 | (n.vel as u64) << 40, Relaxed);
        }
        for h in 0..HANDS {
            for i in 0..CTLN {
                self.ctl[h][i].store(lp.ctl[h][i], Relaxed);
            }
        }
        self.bars.store(lp.bars, Relaxed);
        self.n.store(lp.n, Relaxed);
        self.rev.fetch_add(1, Relaxed);
    }

    pub fn load(&self) -> Loop {
        let mut lp = Loop::EMPTY;
        lp.bars = self.bars.load(Relaxed);
        if !KEEP_BARS.contains(&lp.bars) {
            lp.bars = 0;
            return lp;
        }
        let ticks = lp.ticks();
        let n = (self.n.load(Relaxed) as usize).min(MAXN);
        for a in self.notes.iter().take(n) {
            let v = a.load(Relaxed);
            let note = Note { at: v as u16, len: (v >> 16) as u16, note: ((v >> 32) & 127) as u8, vel: ((v >> 40) & 127) as u8 };
            if (note.at as i64) < ticks && note.len > 0 && note.vel > 0 {
                lp.push(note);
            }
        }
        for h in 0..HANDS {
            for i in 0..CTLN {
                lp.ctl[h][i] = self.ctl[h][i].load(Relaxed);
            }
        }
        lp
    }

    pub fn bars(&self) -> u8 {
        self.bars.load(Relaxed)
    }
}

/// What the audio thread tells the screen.
pub struct Out {
    /// The tick the engine is on.
    pub tick: AtomicI64,
    pub running: AtomicBool,
    /// Each lane's place in its loop, 0..1 (-1: no loop, or stopped).
    pub pos: [AtomicF32; LANES],
    /// Each lane's level after its strip (a decaying peak).
    pub level: [AtomicF32; LANES],
    /// Each lane's two controls as they are applied now, 0..1 (-1: that hand's control is at rest).
    pub ctl: [[AtomicF32; HANDS]; LANES],
    /// The limiter's gain, 1 = not limiting.
    pub limit: AtomicF32,
    /// The duck envelope, 0..1.
    pub duck: AtomicF32,
    pub peak: AtomicF32,
    /// The last keep's answer: `seq << 16 | kept << 15 | notes`.
    pub keep_result: AtomicU32,
    /// The bar line the last keep ended on (or the waiting one will end on).
    pub keep_end: AtomicI64,
    /// A keep is waiting for the bar line: `bars`, or 0.
    pub waiting: AtomicU32,
    pub undo_depth: AtomicU32,
    /// Counts catches that hit the note limit.
    pub full: AtomicU32,
}

pub struct Shared {
    pub t: Table<NP>,
    /// The notes held live on each lane, one velocity each (0 = up).
    pub keys: [[AtomicU8; 128]; LANES],
    /// The two hands, 0..1, and whether each is over its sensor.
    pub hand: [AtomicF32; HANDS],
    pub hand_on: [AtomicBool; HANDS],
    /// The lane in the player's hands (-1: none): the hands act on it.
    pub hand_lane: AtomicI32,
    /// Stick left and right, -1..1: pitch bend of that lane's own voice.
    pub bend: AtomicF32,
    /// Stick up, 0..1: more of that lane into the echo.
    pub throw: AtomicF32,
    pub mute: [AtomicBool; LANES],
    /// `seq << 16 | lane << 8 | bars`.
    pub keep: AtomicU32,
    pub undo: AtomicU32,
    /// `seq << 8 | lane`.
    pub clear: AtomicU32,
    pub load_rev: AtomicU32,
    pub panic: AtomicU32,
    /// The next start of the transport continues the loops where they are (a keep started it) instead of from the top.
    pub keep_start: AtomicBool,
    /// The AudioBus source each lane listens to (`NO_SOURCE`: none).
    pub listen: [AtomicUsize; LANES],
    /// The ModBus input each lane's APP INPUT hand moves, plus one (0: none).
    pub appin: [AtomicUsize; LANES],
    pub armed: AtomicBool,
    /// GLIDE mode: seconds each lane's own voice takes to slide to the next note (0: no slide, every note starts anew).
    pub glide: [AtomicF32; LANES],
    /// FLUX with no lane in the player's hands: the effect is on the band's output, at these two amounts.
    pub band_flux: AtomicBool,
    pub band_xy: [AtomicF32; 2],
    /// A play mode is playing from the engine's count (DRAW): a first note out of silence does not move the count.
    pub clocked: AtomicBool,
    /// The device has no touch screen (the SNAP): every lane is played as PADS, so CHOP and REEL are not at work
    /// and the catch does not remember what a loop plays by itself.
    pub touchless: AtomicBool,
    /// What each lane's loop position is asked to do (CHOP, REEL): `modes::Head::pack`.
    pub head: [AtomicU64; LANES],
    /// Pitch bend of each lane's own voice from its play mode, in semitones (AIR's vibrato).
    pub lane_bend: [AtomicF32; LANES],
    pub hist: History,
    pub loops: [LoopAtoms; LANES],
    pub out: Out,
}

impl Shared {
    pub fn new() -> Shared {
        Shared {
            t: Table::new(&DEFS),
            keys: std::array::from_fn(|_| std::array::from_fn(|_| AtomicU8::new(0))),
            hand: std::array::from_fn(|_| AtomicF32::new(0.0)),
            hand_on: std::array::from_fn(|_| AtomicBool::new(false)),
            hand_lane: AtomicI32::new(-1),
            bend: AtomicF32::new(0.0),
            throw: AtomicF32::new(0.0),
            mute: std::array::from_fn(|_| AtomicBool::new(false)),
            keep: AtomicU32::new(0),
            undo: AtomicU32::new(0),
            clear: AtomicU32::new(0),
            load_rev: AtomicU32::new(0),
            panic: AtomicU32::new(0),
            keep_start: AtomicBool::new(false),
            listen: std::array::from_fn(|_| AtomicUsize::new(crate::audio_bus::NO_SOURCE)),
            appin: std::array::from_fn(|_| AtomicUsize::new(0)),
            armed: AtomicBool::new(true),
            glide: std::array::from_fn(|_| AtomicF32::new(0.0)),
            band_flux: AtomicBool::new(false),
            band_xy: std::array::from_fn(|_| AtomicF32::new(0.0)),
            clocked: AtomicBool::new(false),
            touchless: AtomicBool::new(false),
            head: std::array::from_fn(|_| AtomicU64::new(0)),
            lane_bend: std::array::from_fn(|_| AtomicF32::new(0.0)),
            hist: History::new(),
            loops: std::array::from_fn(|_| LoopAtoms::new()),
            out: Out {
                tick: AtomicI64::new(0),
                running: AtomicBool::new(false),
                pos: std::array::from_fn(|_| AtomicF32::new(-1.0)),
                level: std::array::from_fn(|_| AtomicF32::new(0.0)),
                ctl: std::array::from_fn(|_| std::array::from_fn(|_| AtomicF32::new(-1.0))),
                limit: AtomicF32::new(1.0),
                duck: AtomicF32::new(0.0),
                peak: AtomicF32::new(0.0),
                keep_result: AtomicU32::new(0),
                keep_end: AtomicI64::new(0),
                waiting: AtomicU32::new(0),
                undo_depth: AtomicU32::new(0),
                full: AtomicU32::new(0),
            },
        }
    }

    pub fn get(&self, i: usize) -> i32 {
        self.t.get(i)
    }
    pub fn lane(&self, lane: usize, k: usize) -> i32 {
        self.t.get(lp(lane, k))
    }
    pub fn lift_all(&self) {
        for l in self.keys.iter() {
            for k in l.iter() {
                k.store(0, Relaxed);
            }
        }
    }
    /// Asks the audio thread to keep the last `bars` bars of `lane`. Returns the request's number.
    pub fn ask_keep(&self, lane: usize, bars: u8) -> u32 {
        let seq = ((self.keep.load(Relaxed) >> 16) + 1) & 0xFFFF;
        self.keep.store(seq << 16 | (lane as u32 & 3) << 8 | bars as u32, Relaxed);
        seq
    }
    pub fn ask_clear(&self, lane: usize) {
        let seq = (self.clear.load(Relaxed) >> 8) + 1;
        self.clear.store(seq << 8 | (lane as u32 & 3), Relaxed);
    }
    /// The screen thread replaces a lane's loop (a band, a preset, a saved patch).
    pub fn put_loop(&self, lane: usize, lp: &Loop) {
        self.loops[lane].store(lp);
        self.load_rev.fetch_add(1, Relaxed);
    }
}
