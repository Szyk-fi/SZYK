//! What the UI thread and the audio thread both see. Everything here is a
//! fixed-size array of atomics made once at construction: the audio thread
//! reads patterns, settings and effect slots with plain loads (no locks, no
//! allocation) and the UI thread writes them. A pattern is pushed note by
//! note, so for one block a note may play with its old and new halves mixed;
//! the next block is whole again.

use super::model::*;
use crate::note_bus::NoteInbox;
use crate::util::AtomicF32;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicI64, AtomicU32, AtomicU64, AtomicU8};

pub const REC_RING: usize = 256;

pub struct TrackShared {
    pub kind: AtomicI32,
    pub mode: AtomicI32,
    pub ls: AtomicI32,
    pub le: AtomicI32,
    pub mute: AtomicBool,
    pub transpose: AtomicI32,
    pub follow: AtomicBool,
    pub chord: AtomicI32,
    pub mod_a: AtomicI32,
    pub mod_b: AtomicI32,
    pub cur: AtomicI32,
    /// How the Pattern CV input is read: 0 the range 0..1 spread over the 16 patterns, 1 V/Oct (a semitone is a pattern).
    pub patmap: AtomicI32,
    /// Pattern the UI queued (-1 none); the engine takes it.
    pub req: AtomicI32,
    // Reported by the engine for the screen.
    pub pos: AtomicI32,
    pub queued: AtomicI32,
    pub hits: AtomicU32,
    pub loops: AtomicU32,
    pub fx: [AtomicU32; SLOTS],
    pub level: AtomicF32,
}

impl TrackShared {
    fn new() -> Self {
        TrackShared {
            kind: AtomicI32::new(0),
            mode: AtomicI32::new(0),
            ls: AtomicI32::new(0),
            le: AtomicI32::new(0),
            mute: AtomicBool::new(false),
            transpose: AtomicI32::new(0),
            follow: AtomicBool::new(true),
            chord: AtomicI32::new(0),
            mod_a: AtomicI32::new(0),
            mod_b: AtomicI32::new(0),
            cur: AtomicI32::new(0),
            patmap: AtomicI32::new(0),
            req: AtomicI32::new(-1),
            pos: AtomicI32::new(0),
            queued: AtomicI32::new(-1),
            hits: AtomicU32::new(0),
            loops: AtomicU32::new(0),
            fx: std::array::from_fn(|_| AtomicU32::new(0)),
            level: AtomicF32::new(0.0),
        }
    }
}

pub struct Shared {
    pub tr: Vec<TrackShared>,
    notes: Vec<AtomicU64>,
    plen: Vec<AtomicI32>,
    phi: Vec<AtomicI32>,
    auto: Vec<AtomicU8>,
    pub root: AtomicI32,
    pub scale: AtomicI32,
    pub launch_q: AtomicI32,
    /// A held FILL (pad, input or the UI button).
    pub fill: AtomicBool,
    pub seed: AtomicU32,
    pub leader: AtomicI32,
    pub section_req: AtomicI32,
    sections: Vec<AtomicU8>,
    song: Vec<AtomicU32>,
    pub song_len: AtomicI32,
    pub song_on: AtomicBool,
    pub song_pos: AtomicI32,
    pub section_now: AtomicI32,
    lfo: [AtomicU32; LFOS],
    matrix: Vec<AtomicU32>,
    pub metro: AtomicBool,
    pub count_in: AtomicI32,
    pub rec_track: AtomicI32,
    /// 0 overdub, 1 replace.
    pub rec_mode: AtomicI32,
    pub punch_in: AtomicI32,
    pub punch_out: AtomicI32,
    pub live_track: AtomicI32,
    pub reset_req: AtomicBool,
    /// Notes the pads of this app play (read by the engine like a notes-in port).
    pub live: NoteInbox,
    rec: Vec<AtomicU64>,
    pub rec_head: AtomicU32,
    // Reported by the engine.
    pub playing: AtomicBool,
    pub tick: AtomicI64,
    pub step_total: AtomicU32,
    pub bar_total: AtomicU32,
    pub lfo_val: [AtomicF32; LFOS],
    pub in_total: AtomicU32,
    pub dropped: AtomicU32,
}

impl Shared {
    pub fn new() -> Shared {
        let n = TRACKS * PATS;
        Shared {
            tr: (0..TRACKS).map(|_| TrackShared::new()).collect(),
            notes: (0..n * CAP * 2).map(|_| AtomicU64::new(0)).collect(),
            plen: (0..n).map(|_| AtomicI32::new(16)).collect(),
            phi: (0..n).map(|_| AtomicI32::new(0)).collect(),
            auto: (0..n * LANES * MAX_STEPS).map(|_| AtomicU8::new(NONE8)).collect(),
            root: AtomicI32::new(0),
            scale: AtomicI32::new(0),
            launch_q: AtomicI32::new(2),
            fill: AtomicBool::new(false),
            seed: AtomicU32::new(0x9E37_79B9),
            leader: AtomicI32::new(-1),
            section_req: AtomicI32::new(-1),
            sections: (0..SECTIONS * TRACKS).map(|_| AtomicU8::new(NONE8)).collect(),
            song: (0..SONG_MAX).map(|_| AtomicU32::new(0)).collect(),
            song_len: AtomicI32::new(0),
            song_on: AtomicBool::new(false),
            song_pos: AtomicI32::new(0),
            section_now: AtomicI32::new(-1),
            lfo: std::array::from_fn(|_| AtomicU32::new(0)),
            matrix: (0..MATRIX).map(|_| AtomicU32::new(0xFF00)).collect(),
            metro: AtomicBool::new(false),
            count_in: AtomicI32::new(0),
            rec_track: AtomicI32::new(-1),
            rec_mode: AtomicI32::new(0),
            punch_in: AtomicI32::new(0),
            punch_out: AtomicI32::new(0),
            live_track: AtomicI32::new(0),
            reset_req: AtomicBool::new(false),
            live: NoteInbox::default(),
            rec: (0..REC_RING * 2).map(|_| AtomicU64::new(0)).collect(),
            rec_head: AtomicU32::new(0),
            playing: AtomicBool::new(false),
            tick: AtomicI64::new(0),
            step_total: AtomicU32::new(0),
            bar_total: AtomicU32::new(0),
            lfo_val: std::array::from_fn(|_| AtomicF32::new(0.0)),
            in_total: AtomicU32::new(0),
            dropped: AtomicU32::new(0),
        }
    }

    fn pi(t: usize, p: usize) -> usize {
        t.min(TRACKS - 1) * PATS + p.min(PATS - 1)
    }

    // ------------------------------------------------------------ patterns

    pub fn plen(&self, t: usize, p: usize) -> i64 {
        self.plen[Self::pi(t, p)].load(Relaxed).clamp(1, MAX_STEPS as i32) as i64
    }

    pub fn phi(&self, t: usize, p: usize) -> usize {
        (self.phi[Self::pi(t, p)].load(Relaxed).max(0) as usize).min(CAP)
    }

    pub fn note(&self, t: usize, p: usize, i: usize) -> Option<Note> {
        let at = (Self::pi(t, p) * CAP + i) * 2;
        Note::unpack(self.notes[at].load(Relaxed), self.notes[at + 1].load(Relaxed))
    }

    pub fn note_count(&self, t: usize, p: usize) -> usize {
        (0..self.phi(t, p)).filter(|i| self.note(t, p, *i).is_some()).count()
    }

    /// Writes a pattern (notes, length and automation) to the audio side.
    pub fn write_pat(&self, t: usize, p: usize, pd: &PatData) {
        let pi = Self::pi(t, p);
        let base = pi * CAP * 2;
        let n = pd.notes.len().min(CAP);
        for (i, note) in pd.notes.iter().take(n).enumerate() {
            let (a, b) = note.pack();
            self.notes[base + i * 2 + 1].store(b, Relaxed);
            self.notes[base + i * 2].store(a, Relaxed);
        }
        for i in n..self.phi(t, p).max(n) {
            self.notes[base + i * 2].store(0, Relaxed);
            self.notes[base + i * 2 + 1].store(0, Relaxed);
        }
        self.phi[pi].store(n as i32, Relaxed);
        self.plen[pi].store(pd.len as i32, Relaxed);
        for (l, lane) in pd.auto.iter().enumerate() {
            let ab = (pi * LANES + l) * MAX_STEPS;
            for s in 0..MAX_STEPS {
                self.auto[ab + s].store(lane.get(s).copied().unwrap_or(NONE8), Relaxed);
            }
        }
    }

    pub fn auto(&self, t: usize, p: usize, lane: usize, step: usize) -> u8 {
        self.auto[(Self::pi(t, p) * LANES + lane.min(LANES - 1)) * MAX_STEPS + step.min(MAX_STEPS - 1)].load(Relaxed)
    }

    pub fn set_auto(&self, t: usize, p: usize, lane: usize, step: usize, v: u8) {
        self.auto[(Self::pi(t, p) * LANES + lane.min(LANES - 1)) * MAX_STEPS + step.min(MAX_STEPS - 1)].store(v, Relaxed);
    }

    // -------------------------------------------------------------- tracks

    pub fn write_cfg(&self, t: usize, c: &TrackCfg) {
        let s = &self.tr[t.min(TRACKS - 1)];
        s.kind.store(c.kind.id() as i32, Relaxed);
        s.mode.store(c.mode.id() as i32, Relaxed);
        s.ls.store(c.ls as i32, Relaxed);
        s.le.store(c.le as i32, Relaxed);
        s.mute.store(c.mute, Relaxed);
        s.transpose.store(c.transpose as i32, Relaxed);
        s.follow.store(c.follow_trsp, Relaxed);
        s.chord.store(c.chord as i32, Relaxed);
        s.mod_a.store(c.mod_a as i32, Relaxed);
        s.mod_b.store(c.mod_b as i32, Relaxed);
        s.cur.store(c.cur as i32, Relaxed);
    }

    pub fn kind(&self, t: usize) -> Kind {
        Kind::from_id(self.tr[t].kind.load(Relaxed).clamp(0, 5) as u8)
    }

    pub fn mode(&self, t: usize) -> RunMode {
        RunMode::from_id(self.tr[t].mode.load(Relaxed).clamp(0, 3) as u8)
    }

    pub fn write_fx(&self, t: usize, s: usize, sl: &Slot) {
        let v = (sl.kind.min(63) as u32) | ((sl.on as u32) << 6) | ((sl.p[0].min(127) as u32) << 7) | ((sl.p[1].min(127) as u32) << 14) | ((sl.p[2].min(127) as u32) << 21);
        self.tr[t.min(TRACKS - 1)].fx[s.min(SLOTS - 1)].store(v, Relaxed);
    }

    pub fn fx(&self, t: usize, s: usize) -> Slot {
        let v = self.tr[t].fx[s].load(Relaxed);
        Slot { kind: (v & 63) as u8, on: v & 64 != 0, p: [((v >> 7) & 127) as u8, ((v >> 14) & 127) as u8, ((v >> 21) & 127) as u8] }
    }

    // ------------------------------------------------------ sections, song

    pub fn set_section(&self, s: usize, t: usize, pat: u8) {
        self.sections[s.min(SECTIONS - 1) * TRACKS + t.min(TRACKS - 1)].store(pat, Relaxed);
    }

    pub fn section(&self, s: usize, t: usize) -> u8 {
        self.sections[s.min(SECTIONS - 1) * TRACKS + t.min(TRACKS - 1)].load(Relaxed)
    }

    pub fn set_song(&self, steps: &[SongStep]) {
        for (i, a) in self.song.iter().enumerate() {
            let v = steps.get(i).map_or(0, |s| (s.section as u32) | ((s.bars.max(1) as u32) << 8));
            a.store(v, Relaxed);
        }
        self.song_len.store(steps.len().min(SONG_MAX) as i32, Relaxed);
    }

    pub fn song_step(&self, i: usize) -> SongStep {
        let v = self.song[i.min(SONG_MAX - 1)].load(Relaxed);
        SongStep { section: (v & 0xff) as u8, bars: ((v >> 8) & 0xff).max(1) as u8 }
    }

    // ------------------------------------------------------ modulation

    pub fn set_lfo(&self, i: usize, l: &Lfo) {
        self.lfo[i.min(LFOS - 1)].store(l.shape as u32 | ((l.rate as u32) << 8) | ((l.depth as u32) << 16), Relaxed);
    }

    pub fn lfo(&self, i: usize) -> Lfo {
        let v = self.lfo[i.min(LFOS - 1)].load(Relaxed);
        Lfo { shape: (v & 0xff) as u8, rate: ((v >> 8) & 0xff) as u8, depth: ((v >> 16) & 0xff) as u8 }
    }

    pub fn set_matrix(&self, i: usize, m: &MatrixRow) {
        self.matrix[i.min(MATRIX - 1)].store(m.lfo as u32 | ((m.track as u32) << 8) | ((m.dest as u32) << 16) | (((m.amount as u8) as u32) << 24), Relaxed);
    }

    pub fn matrix(&self, i: usize) -> MatrixRow {
        let v = self.matrix[i.min(MATRIX - 1)].load(Relaxed);
        MatrixRow { lfo: (v & 0xff) as u8, track: ((v >> 8) & 0xff) as u8, dest: ((v >> 16) & 0xff) as u8, amount: ((v >> 24) & 0xff) as u8 as i8 }
    }

    // ------------------------------------------------------- recording

    /// The engine hands a finished note (key, velocity, start tick in the
    /// pattern, length) to the UI thread.
    pub fn push_rec(&self, track: usize, n: &Note) {
        let h = self.rec_head.load(Relaxed) as usize;
        let at = (h % REC_RING) * 2;
        let (a, b) = n.pack();
        self.rec[at + 1].store(b | ((track as u64) << 40), Relaxed);
        self.rec[at].store(a, Relaxed);
        self.rec_head.store(h.wrapping_add(1) as u32, Relaxed);
    }

    /// Drains what was recorded since `tail`, oldest first.
    pub fn pop_rec(&self, tail: &mut u32, out: &mut Vec<(usize, Note)>) {
        let head = self.rec_head.load(Relaxed);
        let behind = head.wrapping_sub(*tail) as usize;
        if behind > REC_RING {
            *tail = head.wrapping_sub(REC_RING as u32);
        }
        while *tail != head {
            let at = (*tail as usize % REC_RING) * 2;
            let (a, b) = (self.rec[at].load(Relaxed), self.rec[at + 1].load(Relaxed));
            let track = ((b >> 40) & 0xff) as usize;
            if let Some(n) = Note::unpack(a, b & 0xff_ffff_ffff) {
                out.push((track.min(TRACKS - 1), n));
            }
            *tail = tail.wrapping_add(1);
        }
    }

    /// Pushes everything of a project to the audio side.
    pub fn write_project(&self, p: &Project) {
        for (t, td) in p.tracks.iter().enumerate() {
            self.write_cfg(t, &td.cfg);
            for (s, sl) in td.fx.iter().enumerate() {
                self.write_fx(t, s, sl);
            }
            for (pi, pd) in td.pats.iter().enumerate() {
                self.write_pat(t, pi, pd);
            }
        }
        self.root.store(p.root as i32, Relaxed);
        self.scale.store(p.scale as i32, Relaxed);
        self.launch_q.store(p.launch_q as i32, Relaxed);
        self.leader.store(if p.leader == NONE8 { -1 } else { p.leader as i32 }, Relaxed);
        for (s, row) in p.sections.iter().enumerate() {
            for (t, v) in row.iter().enumerate() {
                self.set_section(s, t, *v);
            }
        }
        self.set_song(&p.song);
        for (i, l) in p.lfos.iter().enumerate() {
            self.set_lfo(i, l);
        }
        for (i, m) in p.matrix.iter().enumerate() {
            self.set_matrix(i, m);
        }
    }
}

impl Default for Shared {
    fn default() -> Self {
        Self::new()
    }
}
