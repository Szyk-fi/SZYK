//! Loom's data: constants, the note, the effect slot, scales, conditions and
//! the project (what is saved). Plain data with no audio-thread parts; the
//! audio thread reads the packed copy in `shared.rs`.

use serde::{Deserialize, Serialize};

pub const TRACKS: usize = 16;
pub const PATS: usize = 16;
/// Ticks per quarter note (hi-res storage and playback).
pub const PPQN: i64 = 192;
/// Ticks per sixteenth note.
pub const STEP: i64 = 48;
/// Notes a pattern can hold.
pub const CAP: usize = 256;
/// Longest pattern: 32 bars of sixteenths.
pub const MAX_STEPS: usize = 512;
pub const SLOTS: usize = 6;
pub const SECTIONS: usize = 16;
pub const SONG_MAX: usize = 32;
pub const LFOS: usize = 4;
pub const MATRIX: usize = 8;
pub const SNAPS: usize = 8;
/// Automation lanes per pattern (they drive "Mod A" and "Mod B").
pub const LANES: usize = 2;
/// "no value" in an automation lane / "no pattern" in a request.
pub const NONE8: u8 = 255;
pub const DRUM_VOICES: usize = 8;
/// GM keys of the eight drum lanes: BD SD CH OH LT MT CY CP.
pub const DRUM_KEYS: [u8; DRUM_VOICES] = [36, 38, 42, 46, 41, 45, 49, 39];
pub const DRUM_NAMES: [&str; DRUM_VOICES] = ["BD", "SD", "CH", "OH", "LT", "MT", "CY", "CP"];

// ------------------------------------------------------------------ notes

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub tick: u32,
    pub len: u32,
    pub key: u8,
    pub vel: u8,
    /// Percent, 1..=100.
    #[serde(default = "d100")]
    pub chance: u8,
    /// Index into the condition table (0 = always).
    #[serde(default)]
    pub cond: u8,
    /// Hits inside the note, 1..=8.
    #[serde(default = "d1")]
    pub ratchet: u8,
    /// 0 even, 1 crescendo, 2 decrescendo.
    #[serde(default)]
    pub roll: u8,
    /// Micro timing in ticks, -48..=47.
    #[serde(default)]
    pub utime: i8,
    /// 0 none, 1 sets Mod A while the note sounds, 2 sets Mod B.
    #[serde(default)]
    pub lock: u8,
    #[serde(default)]
    pub lockv: u8,
}
fn d100() -> u8 {
    100
}
fn d1() -> u8 {
    1
}

impl Note {
    pub fn new(tick: u32, len: u32, key: u8, vel: u8) -> Note {
        Note { tick, len: len.max(1), key: key.min(127), vel: vel.clamp(1, 127), chance: 100, cond: 0, ratchet: 1, roll: 0, utime: 0, lock: 0, lockv: 0 }
    }

    /// The tick it sounds at inside a pattern of `len_ticks`.
    pub fn eff_tick(&self, len_ticks: i64) -> i64 {
        (self.tick as i64 + self.utime as i64).rem_euclid(len_ticks.max(1))
    }

    pub fn pack(&self) -> (u64, u64) {
        let w0 = (self.tick as u64 & 0xffff) | ((self.len as u64 & 0xffff) << 16) | ((self.key as u64) << 32) | ((self.vel as u64) << 40) | ((self.chance as u64) << 48) | ((self.cond as u64) << 56);
        let w1 = (self.ratchet as u64 & 0xf) | ((self.roll as u64 & 0xf) << 4) | (((self.utime as u8) as u64) << 8) | ((self.lock as u64) << 16) | ((self.lockv as u64) << 24);
        (w0, w1)
    }

    pub fn unpack(w0: u64, w1: u64) -> Option<Note> {
        let len = ((w0 >> 16) & 0xffff) as u32;
        if len == 0 {
            return None;
        }
        Some(Note {
            tick: (w0 & 0xffff) as u32,
            len,
            key: ((w0 >> 32) & 0xff) as u8,
            vel: ((w0 >> 40) & 0xff) as u8,
            chance: ((w0 >> 48) & 0xff) as u8,
            cond: ((w0 >> 56) & 0xff) as u8,
            ratchet: ((w1 & 0xf) as u8).max(1),
            roll: ((w1 >> 4) & 0xf) as u8,
            utime: ((w1 >> 8) & 0xff) as u8 as i8,
            lock: ((w1 >> 16) & 0xff) as u8,
            lockv: ((w1 >> 24) & 0xff) as u8,
        })
    }
}

// -------------------------------------------------------------- conditions

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cond {
    Always,
    /// Plays on loop `a` of every `b`.
    Ratio(u8, u8),
    Fill,
    NotFill,
    First,
    NotFirst,
    /// The previous conditional trigger of this note played.
    Prev,
    NotPrev,
}

pub const COND_COUNT: u8 = 42;

pub fn cond_of(c: u8) -> Cond {
    match c {
        0 => Cond::Always,
        1..=35 => {
            let mut i = 1u8;
            for b in 2..=8u8 {
                for a in 1..=b {
                    if i == c {
                        return Cond::Ratio(a, b);
                    }
                    i += 1;
                }
            }
            Cond::Always
        }
        36 => Cond::Fill,
        37 => Cond::NotFill,
        38 => Cond::First,
        39 => Cond::NotFirst,
        40 => Cond::Prev,
        41 => Cond::NotPrev,
        _ => Cond::Always,
    }
}

pub fn cond_index(c: Cond) -> u8 {
    (0..COND_COUNT).find(|i| cond_of(*i) == c).unwrap_or(0)
}

pub fn cond_name(c: u8) -> String {
    match cond_of(c) {
        Cond::Always => "ALWAYS".into(),
        Cond::Ratio(a, b) => format!("{a}:{b}"),
        Cond::Fill => "FILL".into(),
        Cond::NotFill => "!FILL".into(),
        Cond::First => "FIRST".into(),
        Cond::NotFirst => "!FIRST".into(),
        Cond::Prev => "PREV".into(),
        Cond::NotPrev => "!PREV".into(),
    }
}

// ------------------------------------------------------------------ scales

pub const SCALES: [(&str, u16); 12] = [
    ("Chromatic", 0b1111_1111_1111),
    ("Major", 0b1010_1011_0101),
    ("Minor", 0b0101_1010_1101),
    ("Dorian", 0b0110_1010_1101),
    ("Phrygian", 0b0101_1010_1011),
    ("Lydian", 0b1010_1101_0101),
    ("Mixolyd", 0b0110_1011_0101),
    ("HarmMin", 0b1001_1010_1101),
    ("PentMaj", 0b0010_1001_0101),
    ("PentMin", 0b0100_1010_1001),
    ("Blues", 0b0100_1110_1001),
    ("WholeTn", 0b0101_0101_0101),
];

pub const NOTE_NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];

pub fn key_name(k: u8) -> String {
    format!("{}{}", NOTE_NAMES[(k % 12) as usize], k as i32 / 12 - 1)
}

pub fn is_black(k: u8) -> bool {
    matches!(k % 12, 1 | 3 | 6 | 8 | 10)
}

pub fn in_scale(key: i32, root: u8, scale: u8) -> bool {
    let mask = SCALES[(scale as usize).min(SCALES.len() - 1)].1;
    let pc = (key - root as i32).rem_euclid(12);
    mask & (1 << pc) != 0
}

/// Nearest scale key; ties go down when `down` is set.
pub fn snap_to_scale(key: i32, root: u8, scale: u8, down: bool) -> i32 {
    if in_scale(key, root, scale) {
        return key;
    }
    for d in 1..12 {
        let (lo, hi) = (key - d, key + d);
        let (a, b) = if down { (lo, hi) } else { (hi, lo) };
        if in_scale(a, root, scale) {
            return a;
        }
        if in_scale(b, root, scale) {
            return b;
        }
    }
    key
}

/// Moves `n` scale degrees from `key` (snapping it into the scale first).
pub fn degree_shift(key: i32, root: u8, scale: u8, n: i32) -> i32 {
    let mut k = snap_to_scale(key, root, scale, true);
    let dir = n.signum();
    let mut left = n.abs();
    while left > 0 {
        k += dir;
        if !(0..=127).contains(&k) {
            return k.clamp(0, 127);
        }
        if in_scale(k, root, scale) {
            left -= 1;
        }
    }
    k
}

pub const CHORDS: [(&str, &[i32]); 10] = [
    ("MAJ", &[0, 4, 7]),
    ("MIN", &[0, 3, 7]),
    ("SUS2", &[0, 2, 7]),
    ("SUS4", &[0, 5, 7]),
    ("DOM7", &[0, 4, 7, 10]),
    ("MAJ7", &[0, 4, 7, 11]),
    ("MIN7", &[0, 3, 7, 10]),
    ("DIM", &[0, 3, 6]),
    ("AUG", &[0, 4, 8]),
    ("5TH", &[0, 7, 12]),
];

// --------------------------------------------------------------- track bits

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Kind {
    #[default]
    Poly,
    Mono,
    Drum,
    Chord,
    /// Only the V/Oct, Gate, Trig, Vel and Mod outputs move; no notes leave.
    Cv,
    /// Its notes only transpose the tracks that follow it; it sounds nothing.
    Trsp,
}
pub const KINDS: [Kind; 6] = [Kind::Poly, Kind::Mono, Kind::Drum, Kind::Chord, Kind::Cv, Kind::Trsp];
impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Poly => "POLY",
            Kind::Mono => "MONO",
            Kind::Drum => "DRUM",
            Kind::Chord => "CHORD",
            Kind::Cv => "CV",
            Kind::Trsp => "TRSP",
        }
    }
    pub fn id(self) -> u8 {
        KINDS.iter().position(|k| *k == self).unwrap_or(0) as u8
    }
    pub fn from_id(i: u8) -> Kind {
        KINDS[(i as usize).min(KINDS.len() - 1)]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum RunMode {
    #[default]
    Forward,
    Reverse,
    PingPong,
    Random,
}
pub const MODES: [RunMode; 4] = [RunMode::Forward, RunMode::Reverse, RunMode::PingPong, RunMode::Random];
impl RunMode {
    pub fn name(self) -> &'static str {
        match self {
            RunMode::Forward => "FWD",
            RunMode::Reverse => "REV",
            RunMode::PingPong => "PING",
            RunMode::Random => "RAND",
        }
    }
    pub fn id(self) -> u8 {
        MODES.iter().position(|k| *k == self).unwrap_or(0) as u8
    }
    pub fn from_id(i: u8) -> RunMode {
        MODES[(i as usize).min(3)]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackCfg {
    pub kind: Kind,
    pub mode: RunMode,
    /// Loop points in steps (`le == 0` means the pattern's end).
    pub ls: u16,
    pub le: u16,
    pub mute: bool,
    pub transpose: i8,
    pub follow_trsp: bool,
    pub chord: u8,
    /// Static levels of Mod A / Mod B (0..=127).
    pub mod_a: u8,
    pub mod_b: u8,
    pub cur: u8,
}
impl Default for TrackCfg {
    fn default() -> Self {
        TrackCfg { kind: Kind::Poly, mode: RunMode::Forward, ls: 0, le: 0, mute: false, transpose: 0, follow_trsp: true, chord: 0, mod_a: 0, mod_b: 0, cur: 0 }
    }
}

// ------------------------------------------------------------------- fx

pub const FX_NAMES: [&str; 12] = ["--", "ARPEG", "REPEAT", "GAPS", "DICE", "STACK", "SOLO", "WOBBLE", "SNAP", "LILT", "SHIFT", "RAKE"];
pub const FX_COUNT: u8 = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Slot {
    pub kind: u8,
    pub on: bool,
    pub p: [u8; 3],
}
impl Default for Slot {
    fn default() -> Self {
        Slot { kind: 0, on: true, p: [64, 64, 64] }
    }
}

/// Default parameters when a slot is first given an effect.
pub fn fx_defaults(kind: u8) -> [u8; 3] {
    match kind {
        1 => [0, 40, 0],
        2 => [32, 56, 100],
        3 => [60, 70, 0],
        4 => [90, 20, 0],
        5 => [64, 64, 64],
        6 => [0, 0, 0],
        7 => [0, 20, 0],
        8 => [0, 0, 0],
        9 => [64, 0, 0],
        10 => [64, 64, 0],
        11 => [20, 0, 0],
        _ => [64, 64, 64],
    }
}

// --------------------------------------------------------------- pattern

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PatData {
    /// Length in sixteenths, 1..=512.
    pub len: u16,
    pub notes: Vec<Note>,
    /// Automation lanes (one value per sixteenth; 255 = hold). Empty = unused.
    #[serde(default)]
    pub auto: [Vec<u8>; LANES],
}
impl Default for PatData {
    fn default() -> Self {
        PatData { len: 16, notes: Vec::new(), auto: [Vec::new(), Vec::new()] }
    }
}
impl PatData {
    pub fn len_ticks(&self) -> i64 {
        self.len as i64 * STEP
    }
    pub fn is_empty(&self) -> bool {
        self.notes.is_empty() && self.auto.iter().all(|a| a.iter().all(|v| *v == NONE8))
    }
    pub fn sort(&mut self) {
        self.notes.sort_by_key(|n| (n.tick, n.key));
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrackData {
    pub cfg: TrackCfg,
    pub fx: [Slot; SLOTS],
    pub pats: Vec<PatData>,
}
impl Default for TrackData {
    fn default() -> Self {
        TrackData { cfg: TrackCfg::default(), fx: [Slot::default(); SLOTS], pats: (0..PATS).map(|_| PatData::default()).collect() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lfo {
    /// 0 sine, 1 triangle, 2 saw, 3 square, 4 sample & hold.
    pub shape: u8,
    /// Index into `LFO_RATES` (cycles per bar).
    pub rate: u8,
    /// 0..=127.
    pub depth: u8,
}
impl Default for Lfo {
    fn default() -> Self {
        Lfo { shape: 0, rate: 3, depth: 100 }
    }
}
pub const LFO_SHAPES: [&str; 5] = ["SINE", "TRI", "SAW", "SQR", "S&H"];
/// Cycles per bar.
pub const LFO_RATES: [f32; 8] = [0.125, 0.25, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0];
pub fn lfo_rate_name(i: u8) -> String {
    let r = LFO_RATES[(i as usize).min(7)];
    if r < 1.0 {
        format!("{} BAR", (1.0 / r) as u32)
    } else {
        format!("{}/BAR", r as u32)
    }
}

pub const DEST_NAMES: [&str; 5] = ["MOD A", "MOD B", "VEL", "CHANCE", "TRANSP"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatrixRow {
    pub lfo: u8,
    /// Track index, or 255 for none (row unused).
    pub track: u8,
    pub dest: u8,
    /// -100..=100 percent.
    pub amount: i8,
}
impl Default for MatrixRow {
    fn default() -> Self {
        MatrixRow { lfo: 0, track: NONE8, dest: 0, amount: 50 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct Snapshot {
    pub used: bool,
    pub cur: Vec<u8>,
    pub mute: Vec<bool>,
    pub transpose: Vec<i8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SongStep {
    pub section: u8,
    /// Bars the section plays before the next step.
    pub bars: u8,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub version: u32,
    pub bpm: f32,
    pub root: u8,
    pub scale: u8,
    /// Launch quantisation (see `Q_NAMES`).
    pub launch_q: u8,
    pub tracks: Vec<TrackData>,
    /// Per section, the pattern each track plays (255 = leave the track alone).
    pub sections: Vec<Vec<u8>>,
    pub song: Vec<SongStep>,
    pub lfos: [Lfo; LFOS],
    pub matrix: Vec<MatrixRow>,
    pub snaps: Vec<Snapshot>,
    /// Track whose notes transpose the others (255 = none).
    pub leader: u8,
}

pub const PROJECT_VERSION: u32 = 1;
/// Launch quantisation choices: when a queued pattern or section starts.
pub const Q_NAMES: [&str; 6] = ["NOW", "BEAT", "BAR", "2 BAR", "4 BAR", "END"];
pub const Q_TICKS: [i64; 5] = [0, PPQN, PPQN * 4, PPQN * 8, PPQN * 16];
/// Index of "at the end of the track's own pattern".
pub const Q_END: u8 = 5;

impl Default for Project {
    fn default() -> Self {
        Project {
            version: PROJECT_VERSION,
            bpm: 120.0,
            root: 0,
            scale: 0,
            launch_q: 2,
            tracks: (0..TRACKS).map(|_| TrackData::default()).collect(),
            sections: (0..SECTIONS).map(|_| vec![NONE8; TRACKS]).collect(),
            song: Vec::new(),
            lfos: [Lfo::default(); LFOS],
            matrix: vec![MatrixRow::default(); MATRIX],
            snaps: (0..SNAPS).map(|_| Snapshot::default()).collect(),
            leader: NONE8,
        }
    }
}

impl Project {
    /// Repairs counts after loading an older or hand-edited file.
    pub fn normalise(&mut self) {
        self.tracks.resize_with(TRACKS, TrackData::default);
        for t in &mut self.tracks {
            t.pats.resize_with(PATS, PatData::default);
            for p in &mut t.pats {
                p.len = p.len.clamp(1, MAX_STEPS as u16);
                p.notes.truncate(CAP);
                for n in &mut p.notes {
                    n.ratchet = n.ratchet.clamp(1, 8);
                    n.chance = n.chance.clamp(1, 100);
                    n.cond = n.cond.min(COND_COUNT - 1);
                    n.key = n.key.min(127);
                    n.len = n.len.clamp(1, 65535);
                    n.tick = n.tick.min(65535);
                }
                for a in &mut p.auto {
                    if !a.is_empty() {
                        a.resize(MAX_STEPS, NONE8);
                    }
                }
            }
            t.cfg.cur = t.cfg.cur.min(PATS as u8 - 1);
            t.cfg.chord = t.cfg.chord.min(CHORDS.len() as u8 - 1);
        }
        self.sections.resize_with(SECTIONS, || vec![NONE8; TRACKS]);
        for s in &mut self.sections {
            s.resize(TRACKS, NONE8);
        }
        self.matrix.resize(MATRIX, MatrixRow::default());
        self.snaps.resize_with(SNAPS, Snapshot::default);
        self.song.truncate(SONG_MAX);
        self.bpm = self.bpm.clamp(30.0, 300.0);
        self.scale = self.scale.min(SCALES.len() as u8 - 1);
        self.launch_q = self.launch_q.min(Q_END);
    }
}

/// Euclidean hit test (k hits spread over n steps, rotated).
pub fn euclid_hit(i: i64, k: i64, n: i64, rot: i64) -> bool {
    if n <= 0 || k <= 0 {
        return false;
    }
    let j = (i + rot).rem_euclid(n);
    (j * k) % n < k
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_survive_packing() {
        let mut n = Note::new(12345, 700, 61, 99);
        n.chance = 37;
        n.cond = 17;
        n.ratchet = 5;
        n.roll = 2;
        n.utime = -17;
        n.lock = 2;
        n.lockv = 111;
        let (a, b) = n.pack();
        assert_eq!(Note::unpack(a, b), Some(n));
        assert_eq!(Note::unpack(0, 0), None, "an empty slot is not a note");
    }

    #[test]
    fn conditions_round_trip_and_name() {
        for c in 0..COND_COUNT {
            assert_eq!(cond_index(cond_of(c)), c);
        }
        assert_eq!(cond_of(1), Cond::Ratio(1, 2));
        assert_eq!(cond_of(2), Cond::Ratio(2, 2));
        assert_eq!(cond_name(3), "1:3");
        assert_eq!(cond_name(36), "FILL");
    }

    #[test]
    fn scales_snap_and_step() {
        assert_eq!(snap_to_scale(61, 0, 1, true), 60, "C# in C major snaps down to C");
        assert_eq!(snap_to_scale(61, 0, 1, false), 62, "or up to D");
        assert_eq!(degree_shift(60, 0, 1, 2), 64, "two degrees above C is E");
        assert_eq!(degree_shift(60, 0, 1, -1), 59);
        assert_eq!(degree_shift(60, 0, 0, 3), 63, "chromatic degrees are semitones");
    }

    #[test]
    fn euclid_spreads_hits() {
        let v: Vec<bool> = (0..8).map(|i| euclid_hit(i, 3, 8, 0)).collect();
        assert_eq!(v.iter().filter(|x| **x).count(), 3);
        assert_eq!(v, vec![true, false, false, true, false, false, true, false]);
    }

    #[test]
    fn project_json_round_trips_and_repairs() {
        let mut p = Project::default();
        p.tracks[3].pats[2].notes.push(Note::new(48, 48, 60, 100));
        p.tracks[3].fx[0] = Slot { kind: 1, on: true, p: [1, 2, 3] };
        let s = serde_json::to_string(&p).unwrap();
        let mut q: Project = serde_json::from_str(&s).unwrap();
        q.normalise();
        assert_eq!(p, q);
    }
}
