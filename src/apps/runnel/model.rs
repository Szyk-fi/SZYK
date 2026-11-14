//! Runnel's data: a project is plain data (no atomics, no locks), so it can be edited, undone, saved and tested without
//! any audio. The engine reads a copy of it through `engine::Shared`.
//!
//! The model in one paragraph. A project has 8 tracks (the columns) and up to 32 patterns. A pattern has 16, 32 or
//! 64 rows; a row holds one `Step` per track: a note, an instrument slot, a volume and one effect command with its
//! parameter. Each track owns 8 instrument slots (a step names a slot, 1 to 8). The song is an order list of pattern
//! numbers. Notes are stored as MIDI numbers (60 is C-5 on the screen), so the screen can show them as note names or as
//! degrees of the song's key without changing the data.

use crate::app::music_scales;
use serde::{Deserialize, Serialize};

pub const TRACKS: usize = 8;
pub const SLOTS: usize = 8;
pub const MAX_ROWS: usize = 64;
pub const PATTERNS: usize = 32;
pub const MAX_ORDER: usize = 64;
pub const LENGTHS: [u8; 3] = [16, 32, 64];
/// The note field: 0 is empty, 1..=127 a MIDI note, 128 a note-off.
pub const NOTE_OFF: u8 = 128;
/// Ticks in a row: the resolution of the effect commands.
pub const TICKS: u32 = 6;
/// The fields of one track in a row, in cursor order.
pub const FIELDS: usize = 5;
pub const F_NOTE: usize = 0;
pub const F_INST: usize = 1;
pub const F_VOL: usize = 2;
pub const F_CMD: usize = 3;
pub const F_PARAM: usize = 4;
pub const FIELD_NAMES: [&str; FIELDS] = ["NOTE", "INSTRUMENT", "VOLUME", "EFFECT", "EFFECT VALUE"];
pub const VOL_MAX: u8 = 64;

/// One colour per track, kept on every screen (0xRRGGBB).
pub const TRACK_RGB: [u32; TRACKS] = [0xE8734A, 0xE2B84A, 0x6CCB7A, 0x4AA8E8, 0xC77DE8, 0xE86FA0, 0x7AD3C8, 0xB8B8B8];

pub const ROOT_NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
/// A friendly name and the index into `music_scales::SCALE_TYPES`.
pub const SCALES: [(&str, usize); 6] = [("MAJOR", 1), ("MINOR", 2), ("DUSKY", 3), ("FLOATY", 9), ("EASY BRIGHT", 6), ("EASY DARK", 7)];

// ---------------------------------------------------------------- effect commands

pub const FX_NONE: u8 = 0;
pub const FX_SLIDE: u8 = 1;
pub const FX_ARP: u8 = 2;
pub const FX_RETRIG: u8 = 3;
pub const FX_CHANCE: u8 = 4;
pub const FX_CUT: u8 = 5;
pub const FX_DELAY: u8 = 6;
pub const FX_COUNT: u8 = 7;
pub const FX_NAMES: [&str; 7] = ["NONE", "SLIDE", "ARPEGGIO", "RETRIGGER", "CHANCE", "CUT", "DELAY"];
/// The one letter shown in the grid.
pub const FX_LETTER: [char; 7] = ['.', 'S', 'A', 'R', 'P', 'K', 'D'];
/// What a fresh command starts with.
pub const FX_DEFAULT: [u8; 7] = [0, 0x06, 0x37, 0x23, 0x80, 0x03, 0x03];

/// The command in plain English, for the line under the grid.
pub fn fx_explain(cmd: u8, param: u8) -> String {
    let (hi, lo) = ((param >> 4) as i32, (param & 15) as i32);
    match cmd {
        FX_SLIDE => format!("SLIDE {param:02X}: GLIDE INTO THE NOTE OVER {} TICK{} ({:.1} ROWS)", param.max(1), if param.max(1) == 1 { "" } else { "S" }, param.max(1) as f32 / TICKS as f32),
        FX_ARP => format!("ARPEGGIO {param:02X}: ROOT, +{hi}, +{lo} SEMITONES, REPEATING"),
        FX_RETRIG => format!("RETRIGGER {param:02X}: AGAIN EVERY {} TICKS, {}% QUIETER EACH TIME", retrig_interval(param), hi * 6),
        FX_CHANCE => format!("CHANCE {param:02X}: PLAYS {}% OF THE TIME", param as u32 * 100 / 255),
        FX_CUT => format!("CUT {param:02X}: STOPS THE NOTE AFTER {} TICK{}", param.max(1), if param.max(1) == 1 { "" } else { "S" }),
        FX_DELAY => format!("DELAY {param:02X}: STARTS THE NOTE {} TICK{} LATE", param.max(1), if param.max(1) == 1 { "" } else { "S" }),
        _ => "NO EFFECT".to_string(),
    }
}

/// The interval of a retrigger in ticks (the low digit, 1 to 5; 0 means 3).
pub fn retrig_interval(param: u8) -> u32 {
    match param & 15 {
        0 => 3,
        n => (n as u32).min(5),
    }
}

// ---------------------------------------------------------------- steps

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct Step {
    pub note: u8,
    /// 0 keeps the track's last instrument; 1..=8 is a slot.
    pub inst: u8,
    /// 0 means the instrument's own volume; 1..=64.
    pub vol: u8,
    pub fx: u8,
    pub param: u8,
}

impl Step {
    pub fn is_empty(&self) -> bool {
        *self == Step::default()
    }
    pub fn pack(&self) -> u64 {
        self.note as u64 | (self.inst as u64) << 8 | (self.vol as u64) << 16 | (self.fx as u64) << 24 | (self.param as u64) << 32
    }
    pub fn unpack(x: u64) -> Step {
        Step { note: x as u8, inst: (x >> 8) as u8, vol: (x >> 16) as u8, fx: (x >> 24) as u8, param: (x >> 32) as u8 }
    }
    pub fn field(&self, f: usize) -> u8 {
        [self.note, self.inst, self.vol, self.fx, self.param][f.min(FIELDS - 1)]
    }
    pub fn set_field(&mut self, f: usize, v: u8) {
        match f {
            F_NOTE => self.note = v,
            F_INST => self.inst = v,
            F_VOL => self.vol = v,
            F_CMD => self.fx = v,
            _ => self.param = v,
        }
    }
    pub fn clamped(mut self) -> Step {
        if self.note > NOTE_OFF {
            self.note = 0;
        }
        self.inst = self.inst.min(SLOTS as u8);
        self.vol = self.vol.min(VOL_MAX);
        if self.fx >= FX_COUNT {
            self.fx = 0;
            self.param = 0;
        }
        self
    }
}

pub type Row = [Step; TRACKS];

/// A pattern is stored sparsely on disk (only the steps that hold something).
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
struct PatternDisk {
    len: u8,
    steps: Vec<(u8, u8, Step)>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Pattern {
    pub len: u8,
    /// Always `MAX_ROWS` rows; only the first `len` play.
    pub rows: Vec<Row>,
}

impl Default for Pattern {
    fn default() -> Self {
        Pattern { len: 32, rows: vec![[Step::default(); TRACKS]; MAX_ROWS] }
    }
}

impl From<&Pattern> for PatternDisk {
    fn from(p: &Pattern) -> PatternDisk {
        let mut steps = Vec::new();
        for (r, row) in p.rows.iter().enumerate() {
            for (t, s) in row.iter().enumerate() {
                if !s.is_empty() {
                    steps.push((r as u8, t as u8, *s));
                }
            }
        }
        PatternDisk { len: p.len, steps }
    }
}

impl From<PatternDisk> for Pattern {
    fn from(d: PatternDisk) -> Pattern {
        let mut p = Pattern { len: d.len, ..Pattern::default() };
        for (r, t, s) in d.steps {
            if (r as usize) < MAX_ROWS && (t as usize) < TRACKS {
                p.rows[r as usize][t as usize] = s;
            }
        }
        p
    }
}

impl Serialize for Pattern {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        PatternDisk::from(self).serialize(s)
    }
}

impl<'de> Deserialize<'de> for Pattern {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Pattern, D::Error> {
        PatternDisk::deserialize(d).map(Pattern::from)
    }
}

impl Pattern {
    pub fn len(&self) -> usize {
        self.len as usize
    }
    pub fn is_empty(&self) -> bool {
        self.rows.iter().all(|r| r.iter().all(|s| s.is_empty()))
    }
    pub fn count(&self) -> usize {
        self.rows.iter().take(self.len()).flat_map(|r| r.iter()).filter(|s| !s.is_empty()).count()
    }
}

/// A rectangle of the grid: rows `r0..=r1` of tracks `t0..=t1` (always ordered).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Block {
    pub r0: usize,
    pub r1: usize,
    pub t0: usize,
    pub t1: usize,
}

impl Block {
    pub fn between(a: (usize, usize), b: (usize, usize)) -> Block {
        Block { r0: a.0.min(b.0), r1: a.0.max(b.0), t0: a.1.min(b.1), t1: a.1.max(b.1) }
    }
    pub fn rows(&self) -> usize {
        self.r1 - self.r0 + 1
    }
    pub fn tracks(&self) -> usize {
        self.t1 - self.t0 + 1
    }
}

// ---------------------------------------------------------------- instruments

pub const KIND_EMPTY: u8 = 0;
pub const KIND_DRUM: u8 = 1;
pub const KIND_BASS: u8 = 2;
pub const KIND_KEYS: u8 = 3;
pub const KIND_LEAD: u8 = 4;
pub const KIND_PLUCK: u8 = 5;
pub const KIND_COUNT: u8 = 6;
pub const KIND_NAMES: [&str; 6] = ["EMPTY", "DRUMS", "BASS", "KEYS", "LEAD", "PLUCK"];
/// How many patches a kind has: the 16 Analog Drums voices, or four sounds.
pub fn patch_count(kind: u8) -> usize {
    match kind {
        KIND_EMPTY => 1,
        KIND_DRUM => 16,
        _ => 4,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct Instrument {
    pub kind: u8,
    pub patch: u8,
    /// 0..=64.
    pub vol: u8,
    /// Semitones, -12..=12 (for drums: the tune dial).
    pub tune: i8,
}

impl Instrument {
    pub const fn new(kind: u8, patch: u8) -> Instrument {
        Instrument { kind, patch, vol: 56, tune: 0 }
    }
    pub fn pack(&self) -> u32 {
        self.kind as u32 | (self.patch as u32) << 8 | (self.vol as u32) << 16 | ((self.tune as u8) as u32) << 24
    }
    pub fn unpack(x: u32) -> Instrument {
        Instrument { kind: x as u8, patch: (x >> 8) as u8, vol: (x >> 16) as u8, tune: (x >> 24) as u8 as i8 }
    }
    pub fn clamped(mut self) -> Instrument {
        self.kind = self.kind.min(KIND_COUNT - 1);
        self.patch = self.patch.min(patch_count(self.kind) as u8 - 1);
        self.vol = self.vol.min(VOL_MAX);
        self.tune = self.tune.clamp(-12, 12);
        self
    }
    pub fn name(&self, kit: u8) -> String {
        match self.kind {
            KIND_EMPTY => "EMPTY".to_string(),
            KIND_DRUM => crate::apps::analog_drums::kits::long(crate::apps::analog_drums::kits::Kit::from_index(kit as usize % 6), self.patch as usize).to_uppercase(),
            k => crate::apps::cairn::engine::SOUND_NAMES[(k - 2) as usize][(self.patch as usize).min(3)].to_string(),
        }
    }
}

// ---------------------------------------------------------------- the project

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Project {
    pub name: String,
    pub bpm: f32,
    /// A fraction of a row the off-beat rows are late by (0 to 0.4, the clock's range).
    pub swing: f32,
    pub root: u8,
    pub scale: u8,
    pub kit: u8,
    pub patterns: Vec<Pattern>,
    pub order: Vec<u8>,
    pub inst: [[Instrument; SLOTS]; TRACKS],
    pub level: [f32; TRACKS],
    pub pan: [f32; TRACKS],
    pub mute: [bool; TRACKS],
    pub solo: [bool; TRACKS],
    /// The shared room, 0..=1.
    pub space: f32,
    pub master: f32,
    /// The pattern being edited (and looped when the song is not playing).
    pub pat: u8,
    pub song_mode: bool,
    /// Rows the cursor moves down after a note is entered.
    pub edit_step: u8,
    /// Pad octave (the octave of pad 0).
    pub octave: u8,
    /// Pads play the notes of the key (true) or every semitone.
    pub pads_in_key: bool,
    /// Show notes as degrees of the key.
    pub degrees: bool,
}

impl Default for Project {
    fn default() -> Self {
        let mut inst = [[Instrument::default(); SLOTS]; TRACKS];
        for t in 0..TRACKS {
            inst[t][0] = Instrument::new(if t < 2 { KIND_DRUM } else { KIND_KEYS }, 0);
        }
        Project {
            name: "Untitled".into(),
            bpm: 100.0,
            swing: 0.0,
            root: 0,
            scale: 1,
            kit: 3,
            patterns: (0..PATTERNS).map(|_| Pattern::default()).collect(),
            order: vec![0],
            inst,
            level: [0.8; TRACKS],
            pan: [0.5; TRACKS],
            mute: [false; TRACKS],
            solo: [false; TRACKS],
            space: 0.2,
            master: 0.8,
            pat: 0,
            song_mode: false,
            edit_step: 1,
            octave: 4,
            pads_in_key: true,
            degrees: false,
        }
    }
}

pub fn scale_index(choice: u8) -> usize {
    SCALES[(choice as usize).min(SCALES.len() - 1)].1
}
pub fn scale_intervals(choice: u8) -> &'static [i32] {
    music_scales::intervals(scale_index(choice))
}

/// The name of a note: `C-5`, `C#5` (60 is C-5), `OFF` for a note-off, `...` for none.
pub fn note_name(n: u8) -> String {
    match n {
        0 => "...".into(),
        NOTE_OFF => "===".into(),
        n => {
            let name = ROOT_NAMES[(n % 12) as usize];
            let oct = std::char::from_digit((n / 12) as u32, 16).unwrap_or('?').to_ascii_uppercase();
            if name.len() == 1 { format!("{name}-{oct}") } else { format!("{name}{oct}") }
        }
    }
}

/// A note as a degree of the key: `3-5` is the third degree in octave 5, `3#5` a semitone above it (outside the scale).
pub fn degree_name(n: u8, root: u8, scale: u8) -> String {
    match n {
        0 => return "...".into(),
        NOTE_OFF => return "===".into(),
        _ => {}
    }
    let iv = scale_intervals(scale);
    let pc = (n as i32 - root as i32).rem_euclid(12);
    let oct = std::char::from_digit((n / 12) as u32, 16).unwrap_or('?').to_ascii_uppercase();
    match iv.iter().position(|i| *i == pc) {
        Some(i) => format!("{}-{oct}", i + 1),
        None => {
            let below = iv.iter().rposition(|i| *i < pc).unwrap_or(0);
            format!("{}#{oct}", below + 1)
        }
    }
}

/// The note of degree `deg` (0 is the root) above the root in octave `oct`: what a pad plays in key.
pub fn key_note(root: u8, scale: u8, oct: u8, deg: i32) -> u8 {
    let iv = scale_intervals(scale);
    let n = iv.len() as i32;
    let semis = iv[deg.rem_euclid(n) as usize] + 12 * deg.div_euclid(n);
    (oct as i32 * 12 + root as i32 % 12 + semis).clamp(1, 127) as u8
}

impl Project {
    pub fn pattern(&self, i: usize) -> &Pattern {
        &self.patterns[i.min(PATTERNS - 1)]
    }
    pub fn pattern_mut(&mut self, i: usize) -> &mut Pattern {
        &mut self.patterns[i.min(PATTERNS - 1)]
    }
    pub fn step(&self, pat: usize, row: usize, track: usize) -> Step {
        self.pattern(pat).rows[row.min(MAX_ROWS - 1)][track.min(TRACKS - 1)]
    }
    pub fn step_mut(&mut self, pat: usize, row: usize, track: usize) -> &mut Step {
        &mut self.pattern_mut(pat).rows[row.min(MAX_ROWS - 1)][track.min(TRACKS - 1)]
    }
    pub fn cur_len(&self) -> usize {
        self.pattern(self.pat as usize).len()
    }
    /// Rows of the whole song, in order.
    pub fn song_rows(&self) -> usize {
        self.order.iter().map(|p| self.pattern(*p as usize).len()).sum()
    }
    pub fn song_seconds(&self) -> f32 {
        self.song_rows() as f32 / 4.0 * 60.0 / self.bpm.max(1.0)
    }
    /// The instrument a step plays on `track`, given the slot in force there.
    pub fn instrument(&self, track: usize, slot: u8) -> Instrument {
        self.inst[track.min(TRACKS - 1)][(slot.max(1) as usize - 1).min(SLOTS - 1)]
    }
    /// How many patterns hold anything.
    pub fn used_patterns(&self) -> usize {
        self.patterns.iter().filter(|p| !p.is_empty()).count()
    }
    pub fn key_name(&self) -> String {
        format!("{} {}", ROOT_NAMES[self.root as usize % 12], SCALES[(self.scale as usize).min(SCALES.len() - 1)].0)
    }
    pub fn label(&self, n: u8) -> String {
        if self.degrees { degree_name(n, self.root, self.scale) } else { note_name(n) }
    }

    /// Cleans up anything a file or a bug could have left out of range, so the engine never meets it.
    pub fn sanitise(&mut self) {
        self.root %= 12;
        self.scale = self.scale.min(SCALES.len() as u8 - 1);
        self.kit = self.kit.min(5);
        self.bpm = if self.bpm.is_finite() { self.bpm.clamp(40.0, 220.0) } else { 100.0 };
        self.swing = if self.swing.is_finite() { self.swing.clamp(0.0, 0.4) } else { 0.0 };
        self.patterns.truncate(PATTERNS);
        self.patterns.resize_with(PATTERNS, Pattern::default);
        for p in self.patterns.iter_mut() {
            if !LENGTHS.contains(&p.len) {
                p.len = 32;
            }
            p.rows.resize(MAX_ROWS, [Step::default(); TRACKS]);
            for r in p.rows.iter_mut() {
                for s in r.iter_mut() {
                    *s = s.clamped();
                }
            }
        }
        self.order.truncate(MAX_ORDER);
        for o in self.order.iter_mut() {
            *o = (*o).min(PATTERNS as u8 - 1);
        }
        if self.order.is_empty() {
            self.order.push(0);
        }
        for t in 0..TRACKS {
            for s in 0..SLOTS {
                self.inst[t][s] = self.inst[t][s].clamped();
            }
            self.level[t] = if self.level[t].is_finite() { self.level[t].clamp(0.0, 1.0) } else { 0.8 };
            self.pan[t] = if self.pan[t].is_finite() { self.pan[t].clamp(0.0, 1.0) } else { 0.5 };
        }
        self.space = if self.space.is_finite() { self.space.clamp(0.0, 1.0) } else { 0.2 };
        self.master = if self.master.is_finite() { self.master.clamp(0.0, 1.0) } else { 0.8 };
        self.pat = self.pat.min(PATTERNS as u8 - 1);
        self.edit_step = self.edit_step.min(8);
        self.octave = self.octave.clamp(1, 8);
        if self.name.chars().count() > 24 {
            self.name = self.name.chars().take(24).collect();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_packs_and_unpacks_exactly() {
        let s = Step { note: 60, inst: 3, vol: 40, fx: FX_ARP, param: 0x37 };
        assert_eq!(Step::unpack(s.pack()), s);
        assert_eq!(Step::unpack(Step::default().pack()), Step::default());
        let i = Instrument { kind: KIND_BASS, patch: 2, vol: 50, tune: -7 };
        assert_eq!(Instrument::unpack(i.pack()), i);
    }

    #[test]
    fn note_names_and_degrees() {
        assert_eq!(note_name(60), "C-5");
        assert_eq!(note_name(61), "C#5");
        assert_eq!(note_name(0), "...");
        assert_eq!(note_name(NOTE_OFF), "===");
        // C major: E (64) is the third degree; F# (66) is outside the key, a semitone above the fourth
        assert_eq!(degree_name(64, 0, 0), "3-5");
        assert_eq!(degree_name(66, 0, 0), "4#5");
        assert_eq!(key_note(0, 0, 5, 0), 60);
        assert_eq!(key_note(0, 0, 5, 7), 72, "a degree past the scale is the octave above");
        assert_eq!(key_note(9, 1, 4, 0), 57, "A minor, octave 4");
    }

    #[test]
    fn a_project_survives_json_and_is_small() {
        let mut p = Project::default();
        *p.step_mut(0, 4, 2) = Step { note: 48, inst: 1, vol: 0, fx: FX_SLIDE, param: 6 };
        *p.step_mut(5, 63, 7) = Step { note: NOTE_OFF, ..Step::default() };
        p.order = vec![0, 5, 5, 0];
        let json = serde_json::to_string(&p).unwrap();
        assert!(json.len() < 40_000, "a mostly empty project must save small: {} bytes", json.len());
        let back: Project = serde_json::from_str(&json).unwrap();
        assert_eq!(back, p);
    }

    #[test]
    fn sanitise_repairs_junk() {
        let mut p = Project::default();
        p.bpm = f32::NAN;
        p.root = 200;
        p.order = vec![99; 100];
        p.patterns.truncate(2);
        p.patterns[0].len = 17;
        p.patterns[0].rows[3][1] = Step { note: 200, inst: 40, vol: 200, fx: 99, param: 5 };
        p.inst[0][0] = Instrument { kind: 99, patch: 99, vol: 255, tune: 100 };
        p.sanitise();
        assert_eq!(p.bpm, 100.0);
        assert!(p.root < 12 && p.order.len() == MAX_ORDER && p.order.iter().all(|o| *o < PATTERNS as u8));
        assert_eq!(p.patterns.len(), PATTERNS);
        assert_eq!(p.patterns[0].len, 32);
        assert!(p.patterns[0].rows[3][1].note == 0 && p.patterns[0].rows[3][1].fx == 0);
        assert!(p.inst[0][0].kind < KIND_COUNT && p.inst[0][0].tune == 12);
    }

    #[test]
    fn every_fx_explains_itself_in_words() {
        for cmd in 1..FX_COUNT {
            let t = fx_explain(cmd, FX_DEFAULT[cmd as usize]);
            assert!(t.starts_with(FX_NAMES[cmd as usize]), "{t}");
            assert!(t.len() > 12);
        }
        assert_eq!(fx_explain(0, 0), "NO EFFECT");
    }
}
