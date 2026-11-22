//! The link between the screen thread and the audio thread: atomics only (and one slot for the sound that the audio
//! thread only ever tries). Nothing here is waited for on the audio thread.

use super::model::*;
use crate::apps::scribble::sounds::Sound;
use crate::apps::voice_kit::Table;
use crate::util::AtomicF32;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

/// Cells of the fader table: a chain of four patterns of four bars.
pub const MAX_SEQ_CELLS: usize = CHAIN * MAX_CELLS;
/// The count-in before a recording, beats.
pub const COUNT_IN: f64 = 4.0;

pub struct Out {
    pub peak: AtomicF32,
    /// Where the platter's sound is being read, 0..1 of its length, and how fast (1 = its own pitch).
    pub pos: AtomicF32,
    pub rate: AtomicF32,
    /// The fader as it is applied now.
    pub fader: AtomicF32,
    /// The beat at the end of the last block the audio thread rendered (the bits of an f64), and how many blocks
    /// there have been.
    pub beat_end: AtomicU64,
    pub blocks: AtomicU32,
    /// The platter angle the sound was read at in the last block's last sample (the bits of an f64).
    pub angle: AtomicU64,
    /// REC: passes the audio thread has completed (the first is pass 1), and the cell it wrote last.
    pub rec_passes: AtomicU32,
    pub rec_cell: AtomicU32,
}

pub struct Shared {
    pub t: Table<NP>,
    pub armed: AtomicBool,
    pub panic: AtomicU32,
    pub hands: [AtomicF32; 2],
    pub touched: AtomicBool,
    /// The fader is held (L1, or a finger on the screen's fader button).
    pub hold: AtomicBool,
    /// The sound for the platter, waiting for the audio thread.
    pub sound: Mutex<Option<Arc<Sound>>>,
    pub sound_gen: AtomicU32,
    pub sound_ack: AtomicU32,
    /// The platter angle that is position 0 (the bits of an f64).
    pub zero: AtomicU64,
    /// REC is engaged (the transport is running a count-in and then recording passes).
    pub rec: AtomicBool,
    /// The count-in of the recording that is going on, beats (the setting is read when REC starts).
    pub cin: AtomicF32,
    /// The length of what is played, beats, and how many cells its fader table holds.
    pub seq_len: AtomicF32,
    pub seq_cells: AtomicU32,
    /// The fader for the take being played and the next one (bank `loop & 1`), a level for each cell and one more.
    pub ftab: [Box<[AtomicU32]>; 2],
    /// REC: the position, fader and flags of the pass being written (bank `pass & 1`).
    pub rpos: [Box<[AtomicU32]>; 2],
    pub rfad: [Box<[AtomicU32]>; 2],
    pub rflag: [Box<[AtomicU8]>; 2],
    pub out: Out,
}

fn bank32(n: usize) -> Box<[AtomicU32]> {
    (0..n).map(|_| AtomicU32::new(0)).collect()
}
fn bank8(n: usize) -> Box<[AtomicU8]> {
    (0..n).map(|_| AtomicU8::new(0)).collect()
}

impl Shared {
    pub fn new() -> Shared {
        Shared {
            t: Table::new(&DEFS),
            armed: AtomicBool::new(true),
            panic: AtomicU32::new(0),
            hands: std::array::from_fn(|_| AtomicF32::new(0.0)),
            touched: AtomicBool::new(false),
            hold: AtomicBool::new(false),
            sound: Mutex::new(None),
            sound_gen: AtomicU32::new(0),
            sound_ack: AtomicU32::new(0),
            zero: AtomicU64::new(0f64.to_bits()),
            rec: AtomicBool::new(false),
            cin: AtomicF32::new(COUNT_IN as f32),
            seq_len: AtomicF32::new(BEATS_PER_BAR * 2.0),
            seq_cells: AtomicU32::new(0),
            ftab: std::array::from_fn(|_| bank32(MAX_SEQ_CELLS + 1)),
            rpos: std::array::from_fn(|_| bank32(MAX_CELLS)),
            rfad: std::array::from_fn(|_| bank32(MAX_CELLS)),
            rflag: std::array::from_fn(|_| bank8(MAX_CELLS)),
            out: Out { peak: AtomicF32::new(0.0), pos: AtomicF32::new(0.0), rate: AtomicF32::new(0.0), fader: AtomicF32::new(1.0), beat_end: AtomicU64::new(0f64.to_bits()), blocks: AtomicU32::new(0), angle: AtomicU64::new(0f64.to_bits()), rec_passes: AtomicU32::new(0), rec_cell: AtomicU32::new(0) },
        }
    }
    pub fn get(&self, i: usize) -> i32 {
        self.t.get(i)
    }
    pub fn mode(&self) -> i32 {
        self.t.get(P_MODE).clamp(0, MODES as i32 - 1)
    }
    /// The count-in of the recording going on, beats.
    pub fn count_in(&self) -> f64 {
        self.cin.get() as f64
    }
    pub fn zero(&self) -> f64 {
        f64::from_bits(self.zero.load(Relaxed))
    }
    pub fn set_zero(&self, a: f64) {
        self.zero.store(a.to_bits(), Relaxed);
    }
    pub fn beat_end(&self) -> f64 {
        f64::from_bits(self.out.beat_end.load(Relaxed))
    }
    /// Puts the fader of one take into bank `bank`: `levels` one for each cell and one more.
    pub fn put_fader(&self, bank: usize, levels: &[f32]) {
        for (c, v) in levels.iter().take(MAX_SEQ_CELLS + 1).enumerate() {
            self.ftab[bank & 1][c].store(v.to_bits(), Relaxed);
        }
    }
    pub fn put_sound(&self, s: &Arc<Sound>) {
        if let Ok(mut g) = self.sound.lock() {
            *g = Some(Arc::clone(s));
            self.sound_gen.fetch_add(1, Relaxed);
        }
    }
    pub fn lift_all(&self) {
        self.hold.store(false, Relaxed);
        self.touched.store(false, Relaxed);
        for h in self.hands.iter() {
            h.set(0.0);
        }
    }
}
