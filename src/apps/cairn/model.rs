//! Cairn's data: a project is plain data (no atomics, no locks) so it can be edited, undone, saved and tested without
//! any audio. The engine reads a copy of it through `engine::Shared`.
//!
//! The model in one paragraph. A project has 6 tracks and 6 scenes (A..F). A scene holds one clip per track; a clip is
//! up to 64 steps (sixteenth notes) of `Cell`s. A drum cell is a mask of lanes; a melodic cell holds up to four notes
//! as *scale degrees*, never as pitches, so a note can not be out of key and changing the key moves everything with it.
//! The song is a row of `Block`s, each playing one scene for some repeats.

use crate::app::music_scales;
use serde::{Deserialize, Serialize};

pub const TRACKS: usize = 6;
pub const SCENES: usize = 6;
pub const MAX_STEPS: usize = 64;
pub const MAX_BLOCKS: usize = 24;
pub const LANES: usize = 4;
pub const NOTES: usize = 4;
/// A stored degree n is the byte `n + DEG_BIAS + 1` (0 is "no note").
pub const DEG_BIAS: i32 = 24;
pub const DEG_MIN: i32 = -DEG_BIAS;
pub const DEG_MAX: i32 = 60;

pub const TRACK_NAMES: [&str; TRACKS] = ["BEAT", "PERC", "BASS", "CHORD", "LEAD", "PLUCK"];
pub const TRACK_LONG: [&str; TRACKS] = ["Beat", "Percussion", "Bass", "Chords", "Lead", "Pluck"];
/// The colour each track keeps on every screen (0xRRGGBB): the only colour in the app besides state.
pub const TRACK_RGB: [u32; TRACKS] = [0xE8734A, 0xE2B84A, 0x4AA8E8, 0x6CCB7A, 0xC77DE8, 0xE86FA0];
/// The lowest note of each melodic track's degree 0 (before the key): bass C2, chords C3, lead C4, pluck C4.
pub const TRACK_BASE: [i32; TRACKS] = [0, 0, 36, 48, 60, 60];
pub const DRUM_LANES: [[&str; LANES]; 2] = [["KICK", "SNARE", "HAT", "CLAP"], ["OPEN", "TOM", "RIM", "CRASH"]];
pub fn is_drum(track: usize) -> bool {
    track < 2
}

pub const ROOT_NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
/// The friendly scales: a name a beginner can feel, and the index into `music_scales::SCALE_TYPES`.
pub const SCALES: [(&str, usize); 6] = [("BRIGHT", 1), ("MELLOW", 2), ("DUSKY", 3), ("FLOATY", 9), ("EASY BRIGHT", 6), ("EASY DARK", 7)];
pub const STYLES: [&str; 6] = ["STEADY", "BROKEN", "HALF", "BUSY", "SPARSE", "SHUFFLE"];
/// Swing per style, as a fraction of a step (the clock's own swing).
pub const STYLE_SWING: [f32; 6] = [0.0, 0.0, 0.0, 0.0, 0.0, 0.28];
pub const LABELS: [&str; 8] = ["LOOP", "INTRO", "VERSE", "CHORUS", "BREAK", "BUILD", "DROP", "OUTRO"];
pub const SCENE_LETTERS: [&str; SCENES] = ["A", "B", "C", "D", "E", "F"];
pub const SOUND_COUNT: usize = 4;
pub const PROGS: usize = 7;

/// One step of one clip. Drums: `notes[0]` is a mask of the four lanes. Melodic: up to four degrees, `len` steps long.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct Cell {
    pub notes: [u8; NOTES],
    pub len: u8,
    /// 0 means "ordinary"; 1..=127 is a velocity, 100 and up reads as an accent.
    pub vel: u8,
}

impl Cell {
    pub fn is_empty(&self) -> bool {
        self.notes == [0; NOTES]
    }
    pub fn lanes(&self) -> u8 {
        self.notes[0] & 0x0F
    }
    pub fn degrees(&self) -> impl Iterator<Item = i32> + '_ {
        self.notes.iter().filter(|n| **n != 0).map(|n| *n as i32 - 1 - DEG_BIAS)
    }
    pub fn has_degree(&self, d: i32) -> bool {
        self.degrees().any(|x| x == d)
    }
    /// Adds a degree (up to four are kept; the same degree is not added twice). Returns whether it was added.
    pub fn add_degree(&mut self, d: i32, len: u8) -> bool {
        let d = d.clamp(DEG_MIN, DEG_MAX);
        if self.has_degree(d) {
            return false;
        }
        let byte = (d + DEG_BIAS + 1) as u8;
        if let Some(slot) = self.notes.iter_mut().find(|n| **n == 0) {
            *slot = byte;
            self.len = self.len.max(len).max(1);
            if self.vel == 0 {
                self.vel = 90;
            }
            true
        } else {
            false
        }
    }
    pub fn remove_degree(&mut self, d: i32) {
        let byte = (d.clamp(DEG_MIN, DEG_MAX) + DEG_BIAS + 1) as u8;
        for n in self.notes.iter_mut() {
            if *n == byte {
                *n = 0;
            }
        }
        // keep the used slots first so the packing is canonical
        let mut used: Vec<u8> = self.notes.iter().copied().filter(|n| *n != 0).collect();
        used.resize(NOTES, 0);
        self.notes.copy_from_slice(&used);
        if self.is_empty() {
            *self = Cell::default();
        }
    }
    pub fn toggle_lane(&mut self, lane: usize, vel: u8) -> bool {
        let bit = 1u8 << lane.min(LANES - 1);
        let on = self.notes[0] & bit == 0;
        self.notes[0] ^= bit;
        if on {
            self.len = 1;
            if self.vel == 0 {
                self.vel = vel;
            }
        } else if self.notes[0] == 0 {
            *self = Cell::default();
        }
        on
    }
    pub fn pack(&self) -> u64 {
        u32::from_le_bytes(self.notes) as u64 | (self.len as u64) << 32 | (self.vel as u64) << 40
    }
    pub fn unpack(x: u64) -> Cell {
        Cell { notes: (x as u32).to_le_bytes(), len: (x >> 32) as u8, vel: (x >> 40) as u8 }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Clip {
    pub cells: Vec<Cell>,
}

impl Default for Clip {
    fn default() -> Self {
        Clip { cells: vec![Cell::default(); MAX_STEPS] }
    }
}

impl Clip {
    pub fn is_empty(&self) -> bool {
        self.cells.iter().all(|c| c.is_empty())
    }
    pub fn count(&self) -> usize {
        self.cells.iter().filter(|c| !c.is_empty()).count()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Block {
    pub scene: u8,
    pub repeats: u8,
    /// The last bar of the block ends with a drum fill.
    pub fill: bool,
    /// The last bar builds a noise riser and the last beat drops out.
    pub riser: bool,
    /// An index into `LABELS`.
    pub label: u8,
}

impl Block {
    pub fn new(scene: u8, label: u8) -> Block {
        Block { scene, repeats: 1, fill: false, riser: false, label }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Project {
    pub name: String,
    pub root: u8,
    pub scale: u8,
    pub style: u8,
    /// Loop length in bars: 1, 2 or 4.
    pub bars: u8,
    pub bpm: f32,
    pub kit: u8,
    pub clips: Vec<Clip>,
    pub scene_mutes: [u8; SCENES],
    pub sounds: [u8; TRACKS],
    pub level: [f32; TRACKS],
    pub mute: [bool; TRACKS],
    pub solo: [bool; TRACKS],
    /// SPACE, GRIT, SWEEP (0.5 is off), VOLUME.
    pub macros: [f32; 4],
    pub blocks: Vec<Block>,
    pub scene: u8,
    pub song_mode: bool,
    /// Counts the ideas asked for, so the same tap gives the next new idea and a seeded test is repeatable.
    pub seed: u32,
    /// Which chord progression the chords, the bass and the pluck follow (an index into `ideas::PROGRESSIONS`).
    #[serde(default)]
    pub prog: u8,
}

impl Default for Project {
    fn default() -> Self {
        Project {
            name: "Untitled".into(),
            root: 0,
            scale: 1,
            style: 0,
            bars: 2,
            bpm: 100.0,
            kit: 3,
            clips: (0..SCENES * TRACKS).map(|_| Clip::default()).collect(),
            scene_mutes: [0; SCENES],
            sounds: [0; TRACKS],
            level: [0.8, 0.7, 0.85, 0.7, 0.7, 0.65],
            mute: [false; TRACKS],
            solo: [false; TRACKS],
            macros: [0.25, 0.0, 0.5, 0.8],
            blocks: Vec::new(),
            scene: 0,
            song_mode: false,
            seed: 1,
            prog: 0,
        }
    }
}

pub fn scale_index(choice: u8) -> usize {
    SCALES[(choice as usize).min(SCALES.len() - 1)].1
}

/// Semitones above the key's root for a scale degree (negative degrees go below it).
pub fn degree_semitones(scale_choice: u8, deg: i32) -> i32 {
    let iv = music_scales::intervals(scale_index(scale_choice));
    let n = iv.len() as i32;
    iv[deg.rem_euclid(n) as usize] + 12 * deg.div_euclid(n)
}

/// The MIDI note of a degree on a melodic track.
pub fn midi_of(track: usize, root: u8, scale_choice: u8, deg: i32) -> i32 {
    TRACK_BASE[track.min(TRACKS - 1)] + root as i32 % 12 + degree_semitones(scale_choice, deg)
}

pub fn scale_len(scale_choice: u8) -> i32 {
    music_scales::intervals(scale_index(scale_choice)).len() as i32
}

/// Whether a MIDI note is in the key.
pub fn in_key(root: u8, scale_choice: u8, midi: i32) -> bool {
    let pc = (midi - root as i32).rem_euclid(12);
    music_scales::intervals(scale_index(scale_choice)).contains(&pc)
}

impl Project {
    pub fn steps(&self) -> usize {
        self.bars.clamp(1, 4) as usize * 16
    }
    pub fn clip(&self, scene: usize, track: usize) -> &Clip {
        &self.clips[scene.min(SCENES - 1) * TRACKS + track.min(TRACKS - 1)]
    }
    pub fn clip_mut(&mut self, scene: usize, track: usize) -> &mut Clip {
        &mut self.clips[scene.min(SCENES - 1) * TRACKS + track.min(TRACKS - 1)]
    }
    pub fn scene_used(&self, scene: usize) -> bool {
        (0..TRACKS).any(|t| !self.clip(scene, t).is_empty())
    }
    pub fn song_steps(&self) -> usize {
        self.blocks.iter().map(|b| b.repeats.max(1) as usize * self.steps()).sum()
    }
    pub fn song_seconds(&self) -> f32 {
        self.song_steps() as f32 / 4.0 * 60.0 / self.bpm.max(1.0)
    }
    pub fn swing(&self) -> f32 {
        STYLE_SWING[(self.style as usize).min(STYLES.len() - 1)]
    }
    pub fn key_name(&self) -> String {
        format!("{} {}", ROOT_NAMES[self.root as usize % 12], SCALES[(self.scale as usize).min(5)].0)
    }
    /// Every note of every clip, as MIDI numbers, for tests and checks: (scene, track, step, midi).
    pub fn all_pitches(&self) -> Vec<(usize, usize, usize, i32)> {
        let mut v = Vec::new();
        for s in 0..SCENES {
            for t in 2..TRACKS {
                for (i, c) in self.clip(s, t).cells.iter().enumerate() {
                    for d in c.degrees() {
                        v.push((s, t, i, midi_of(t, self.root, self.scale, d)));
                    }
                }
            }
        }
        v
    }
    /// Cleans up anything a file or a bug could have left out of range, so the engine never meets it.
    pub fn sanitise(&mut self) {
        self.root %= 12;
        self.scale = self.scale.min(SCALES.len() as u8 - 1);
        self.style = self.style.min(STYLES.len() as u8 - 1);
        if ![1, 2, 4].contains(&self.bars) {
            self.bars = 2;
        }
        if !self.bpm.is_finite() {
            self.bpm = 100.0;
        }
        self.bpm = self.bpm.clamp(40.0, 220.0);
        self.kit = self.kit.min(5);
        self.clips.resize_with(SCENES * TRACKS, Clip::default);
        for c in self.clips.iter_mut() {
            c.cells.resize(MAX_STEPS, Cell::default());
        }
        for s in self.sounds.iter_mut() {
            *s = (*s).min(SOUND_COUNT as u8 - 1);
        }
        for l in self.level.iter_mut() {
            *l = if l.is_finite() { l.clamp(0.0, 1.0) } else { 0.7 };
        }
        for m in self.macros.iter_mut() {
            *m = if m.is_finite() { m.clamp(0.0, 1.0) } else { 0.0 };
        }
        self.blocks.truncate(MAX_BLOCKS);
        for b in self.blocks.iter_mut() {
            b.scene = b.scene.min(SCENES as u8 - 1);
            b.repeats = b.repeats.clamp(1, 8);
            b.label = b.label.min(LABELS.len() as u8 - 1);
        }
        self.scene = self.scene.min(SCENES as u8 - 1);
        self.prog %= PROGS as u8;
        if self.name.chars().count() > 24 {
            self.name = self.name.chars().take(24).collect();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cell_packs_and_unpacks_exactly() {
        let mut c = Cell::default();
        assert!(c.add_degree(-3, 2));
        assert!(c.add_degree(0, 1));
        assert!(c.add_degree(5, 4));
        assert!(!c.add_degree(5, 1), "the same degree twice is refused");
        assert_eq!(Cell::unpack(c.pack()), c);
        assert_eq!(c.degrees().collect::<Vec<_>>(), vec![-3, 0, 5]);
        c.remove_degree(0);
        assert_eq!(c.degrees().collect::<Vec<_>>(), vec![-3, 5]);
        c.remove_degree(-3);
        c.remove_degree(5);
        assert!(c.is_empty() && c == Cell::default(), "an emptied cell is the default cell");
    }

    #[test]
    fn four_notes_fit_and_a_fifth_does_not() {
        let mut c = Cell::default();
        for d in 0..4 {
            assert!(c.add_degree(d, 1));
        }
        assert!(!c.add_degree(9, 1));
        assert_eq!(c.degrees().count(), 4);
    }

    #[test]
    fn drum_lanes_toggle_and_empty_back_to_default() {
        let mut c = Cell::default();
        assert!(c.toggle_lane(1, 90));
        assert!(c.toggle_lane(3, 90));
        assert_eq!(c.lanes(), 0b1010);
        assert!(!c.toggle_lane(1, 90));
        assert!(!c.toggle_lane(3, 90));
        assert_eq!(c, Cell::default());
    }

    #[test]
    fn every_degree_of_every_scale_and_key_is_in_key() {
        for sc in 0..SCALES.len() as u8 {
            for root in 0..12u8 {
                for track in 2..TRACKS {
                    for d in DEG_MIN..=DEG_MAX {
                        let m = midi_of(track, root, sc, d);
                        assert!(in_key(root, sc, m), "scale {sc} root {root} degree {d} -> {m}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_octave_of_a_degree_is_the_scale_length_up() {
        for sc in 0..SCALES.len() as u8 {
            let n = scale_len(sc);
            for d in -10..10 {
                assert_eq!(degree_semitones(sc, d + n), degree_semitones(sc, d) + 12);
            }
        }
        assert_eq!(degree_semitones(0, 0), 0);
        assert_eq!(degree_semitones(0, 2), 4, "BRIGHT: the third degree is a major third");
        assert_eq!(degree_semitones(1, 2), 3, "MELLOW: a minor third");
    }

    #[test]
    fn a_project_survives_json_and_sanitise_repairs_junk() {
        let mut p = Project::default();
        p.clip_mut(0, 3).cells[4].add_degree(2, 4);
        p.blocks.push(Block::new(0, 2));
        let json = serde_json::to_string(&p).unwrap();
        let back: Project = serde_json::from_str(&json).unwrap();
        assert_eq!(back, p);
        let mut bad = p.clone();
        bad.root = 200;
        bad.scale = 99;
        bad.bars = 3;
        bad.bpm = f32::NAN;
        bad.level[0] = f32::INFINITY;
        bad.blocks = vec![Block { scene: 50, repeats: 0, fill: true, riser: true, label: 99 }; 40];
        bad.clips.truncate(3);
        bad.sanitise();
        assert!(bad.root < 12 && bad.scale < 6 && bad.bars == 2 && bad.bpm == 100.0 && bad.level[0] == 0.7);
        assert_eq!(bad.blocks.len(), MAX_BLOCKS);
        assert!(bad.blocks.iter().all(|b| b.scene < 6 && b.repeats == 1 && b.label < 8));
        assert_eq!(bad.clips.len(), SCENES * TRACKS);
    }
}
