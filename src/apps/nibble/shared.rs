//! The link between the screen thread and the audio thread: atomics only, so neither ever waits for the other.
//!
//! * the settings (`Table`), the held notes (one velocity byte per MIDI note) and the performance controls;
//! * the EDIT buffer: the macro lines and the 32-step wavetable the audio thread plays. Picking a voice copies that
//!   voice into it; editing on screen changes it in place, and the player hears it at once;
//! * what the audio thread tells the screen (`Out`): per channel its note, volume, duty, a snapshot of its own output
//!   wave, and a mono tap for the spectrum. Every one of these comes from the running engine.

use super::macros::*;
use super::model::*;
use super::voices;
use crate::apps::voice_kit::Table;
use crate::util::AtomicF32;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicI8, AtomicU32, AtomicU8, Ordering::Relaxed};

/// Points in one channel's wave snapshot, and in the mono tap the spectrum reads.
pub const SCOPE_N: usize = 96;
pub const MONO_N: usize = 1024;

pub struct MacroAtoms {
    pub len: AtomicU8,
    pub loop_at: AtomicU8,
    pub rel_at: AtomicU8,
    pub v: [AtomicI8; MLEN],
}

impl MacroAtoms {
    fn new() -> MacroAtoms {
        MacroAtoms { len: AtomicU8::new(0), loop_at: AtomicU8::new(NONE), rel_at: AtomicU8::new(NONE), v: std::array::from_fn(|_| AtomicI8::new(0)) }
    }
    pub fn store(&self, m: &Macro) {
        for i in 0..MLEN {
            self.v[i].store(m.v[i], Relaxed);
        }
        self.loop_at.store(m.loop_at, Relaxed);
        self.rel_at.store(m.rel_at, Relaxed);
        self.len.store(m.len, Relaxed);
    }
    pub fn load(&self, kind: usize) -> Macro {
        let mut m = Macro::EMPTY;
        m.len = self.len.load(Relaxed);
        m.loop_at = self.loop_at.load(Relaxed);
        m.rel_at = self.rel_at.load(Relaxed);
        for i in 0..MLEN {
            m.v[i] = self.v[i].load(Relaxed);
        }
        m.sanitise(kind);
        m
    }
}

/// The voice being played and edited.
pub struct Edit {
    pub wave: [AtomicU8; 32],
    pub mac: [[MacroAtoms; MACROS]; INSTRS],
    /// The lead channels' two generators and the bass channel's, as `Kind` indices.
    pub kinds: [AtomicU8; 3],
    pub trim: AtomicF32,
    /// Counts changes, for the screen's own caches.
    pub rev: AtomicU32,
}

pub fn kind_index(k: Kind) -> u8 {
    match k {
        Kind::Pulse => 0,
        Kind::Tri => 1,
        Kind::Wave => 2,
        Kind::Noise => 3,
    }
}
pub fn kind_from(i: u8) -> Kind {
    match i {
        1 => Kind::Tri,
        2 => Kind::Wave,
        3 => Kind::Noise,
        _ => Kind::Pulse,
    }
}

impl Edit {
    pub fn new() -> Edit {
        let e = Edit {
            wave: std::array::from_fn(|_| AtomicU8::new(8)),
            mac: std::array::from_fn(|_| std::array::from_fn(|_| MacroAtoms::new())),
            kinds: std::array::from_fn(|_| AtomicU8::new(0)),
            trim: AtomicF32::new(1.0),
            rev: AtomicU32::new(0),
        };
        e.load_voice(0, 0);
        e
    }

    /// Copies factory voice `i` in. `wave` (an index of `WAVE_NAMES`; 0 = the voice's own) overrides its wavetable.
    pub fn load_voice(&self, i: i32, wave: i32) {
        let vd = voices::voice(i);
        for (n, ins) in vd.instr.iter().enumerate() {
            for k in 0..MACROS {
                self.mac[n][k].store(&ins.m[k]);
            }
        }
        self.kinds[0].store(kind_index(vd.lead[0]), Relaxed);
        self.kinds[1].store(kind_index(vd.lead[1]), Relaxed);
        self.kinds[2].store(kind_index(vd.bass), Relaxed);
        self.trim.set(vd.trim);
        let w = if wave > 0 { wave as usize } else { vd.wave as usize };
        self.set_wave(&wave_preset(w));
        self.rev.fetch_add(1, Relaxed);
    }

    pub fn set_wave(&self, w: &[u8; 32]) {
        for i in 0..32 {
            self.wave[i].store(w[i].min(15), Relaxed);
        }
        self.rev.fetch_add(1, Relaxed);
    }
    pub fn wave_table(&self) -> [u8; 32] {
        std::array::from_fn(|i| self.wave[i].load(Relaxed).min(15))
    }
    pub fn macro_of(&self, instr: usize, k: usize) -> Macro {
        self.mac[instr.min(INSTRS - 1)][k.min(MACROS - 1)].load(k)
    }
    pub fn put_macro(&self, instr: usize, k: usize, m: &Macro) {
        let mut m = *m;
        m.sanitise(k);
        self.mac[instr.min(INSTRS - 1)][k.min(MACROS - 1)].store(&m);
        self.rev.fetch_add(1, Relaxed);
    }
    /// Sets one step. A step past the current end lengthens the line to it (the new steps repeat the one before).
    pub fn set_step(&self, instr: usize, k: usize, step: usize, value: i8) {
        if step >= MLEN {
            return;
        }
        let mut m = self.macro_of(instr, k);
        if step >= m.len as usize {
            let fill = if m.len > 0 { m.v[m.len as usize - 1] } else { default_of(k) };
            for s in m.len as usize..step {
                m.v[s] = fill;
            }
            m.len = step as u8 + 1;
        }
        m.v[step] = value;
        self.put_macro(instr, k, &m);
    }
}

/// What an empty line means.
pub fn default_of(k: usize) -> i8 {
    match k {
        M_VOL => 15,
        M_DUTY => 2,
        _ => 0,
    }
}

pub struct ChanOut {
    pub kind: AtomicU8,
    pub role: AtomicU8,
    pub on: AtomicBool,
    pub gate: AtomicBool,
    pub note: AtomicI32,
    pub vol: AtomicU8,
    pub duty: AtomicU8,
    pub freq: AtomicF32,
    pub pan: AtomicF32,
    pub short: AtomicBool,
    pub strike: AtomicU32,
    pub macpos: [AtomicU8; MACROS],
    pub scope: [AtomicF32; SCOPE_N],
}

impl ChanOut {
    fn new() -> ChanOut {
        ChanOut {
            kind: AtomicU8::new(0),
            role: AtomicU8::new(0),
            on: AtomicBool::new(false),
            gate: AtomicBool::new(false),
            note: AtomicI32::new(-1),
            vol: AtomicU8::new(0),
            duty: AtomicU8::new(2),
            freq: AtomicF32::new(0.0),
            pan: AtomicF32::new(0.0),
            short: AtomicBool::new(false),
            strike: AtomicU32::new(0),
            macpos: std::array::from_fn(|_| AtomicU8::new(0)),
            scope: std::array::from_fn(|_| AtomicF32::new(0.0)),
        }
    }
}

pub struct Out {
    pub chans: [ChanOut; MAX_CH],
    pub nch: AtomicU8,
    pub mono: [AtomicF32; MONO_N],
    pub level: AtomicF32,
    pub peak: AtomicF32,
    /// Drum hits: how many, and the kind of the last (an index of `KIT`).
    pub drum_hits: AtomicU32,
    pub drum_last: AtomicU8,
    /// Bumps each time the mono tap is refreshed.
    pub tap_seq: AtomicU32,
    /// The semitone pitch of the first sounding channel and whether any channel is sounding (for CV out).
    pub voct: AtomicF32,
    pub gate: AtomicBool,
}

pub struct Shared {
    pub t: Table<NP>,
    pub edit: Edit,
    /// Held notes: velocity 1 to 127 (0 = up), written by the screen thread from the pads, the keys and routed notes.
    pub keys: [AtomicU8; 128],
    /// The Trig jack's note (0 = low), added to `keys`.
    pub jack_vel: AtomicU8,
    /// Pad pressure or channel aftertouch, 0..1.
    pub pressure: AtomicF32,
    /// Stick x and MIDI bend (-1..1), the stick's y and the mod wheel (0..1).
    pub bend: AtomicF32,
    pub modw: AtomicF32,
    /// Semitones added by the V/Oct jack.
    pub transpose: AtomicF32,
    /// False while MIDI is disarmed.
    pub armed: AtomicBool,
    /// Counts STOP / PANIC presses: every note lets go at once.
    pub panic: AtomicU32,
    /// The Space and Crush modulation inputs (-1..1).
    pub cv: [AtomicF32; 2],
    pub out: Out,
}

impl Shared {
    pub fn new() -> Shared {
        Shared {
            t: Table::new(&DEFS),
            edit: Edit::new(),
            keys: std::array::from_fn(|_| AtomicU8::new(0)),
            jack_vel: AtomicU8::new(0),
            pressure: AtomicF32::new(0.0),
            bend: AtomicF32::new(0.0),
            modw: AtomicF32::new(0.0),
            transpose: AtomicF32::new(0.0),
            armed: AtomicBool::new(true),
            panic: AtomicU32::new(0),
            cv: [AtomicF32::new(0.0), AtomicF32::new(0.0)],
            out: Out {
                chans: std::array::from_fn(|_| ChanOut::new()),
                nch: AtomicU8::new(0),
                mono: std::array::from_fn(|_| AtomicF32::new(0.0)),
                level: AtomicF32::new(0.0),
                peak: AtomicF32::new(0.0),
                drum_hits: AtomicU32::new(0),
                drum_last: AtomicU8::new(0),
                tap_seq: AtomicU32::new(0),
                voct: AtomicF32::new(0.0),
                gate: AtomicBool::new(false),
            },
        }
    }

    pub fn get(&self, i: usize) -> i32 {
        self.t.get(i)
    }

    /// Holds note `n` (the screen thread's side).
    pub fn press(&self, n: u8, vel: u8) {
        self.keys[(n as usize).min(127)].store(vel.clamp(1, 127), Relaxed);
    }
    pub fn lift(&self, n: u8) {
        self.keys[(n as usize).min(127)].store(0, Relaxed);
    }
    pub fn lift_all(&self) {
        for k in &self.keys {
            k.store(0, Relaxed);
        }
        self.jack_vel.store(0, Relaxed);
        self.pressure.set(0.0);
    }
    /// Loads the voice the settings name (and the wave preset over it), the way picking a voice does.
    pub fn load_voice(&self) {
        self.edit.load_voice(self.get(P_VOICE), self.get(P_WAVE));
    }
}

impl Default for Shared {
    fn default() -> Self {
        Shared::new()
    }
}
