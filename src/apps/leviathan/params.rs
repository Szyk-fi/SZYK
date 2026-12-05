//! Every setting of Leviathan, in menu order. Indices are the slide's control numbers and the saved labels are the
//! labels here, so neither may be reordered or renamed without a migration.

use crate::apps::szyk_kit::{show_note, show_percent, ParamDef};

// macros
pub const SIZE: usize = 0;
pub const DREAD: usize = 1;
pub const IMPACT: usize = 2;
pub const RISE: usize = 3;
pub const DROP: usize = 4;
// SUB
pub const SUB: usize = 5;
pub const SUB_SHAPE: usize = 6;
pub const BOOM: usize = 7;
pub const SUB_FALL: usize = 8;
pub const FALL_TIME: usize = 9;
// BRAAM
pub const BODY: usize = 10;
pub const VOICES: usize = 11;
pub const SPREAD: usize = 12;
pub const BODY_OCT: usize = 13;
pub const ATTACK: usize = 14;
// HORN
pub const CUTOFF: usize = 15;
pub const RESO: usize = 16;
pub const OPEN: usize = 17;
pub const ENV_AMT: usize = 18;
pub const VOWEL: usize = 19;
pub const BARK: usize = 20;
// GRIT
pub const GRIT: usize = 21;
pub const DRIVE: usize = 22;
pub const FOLD: usize = 23;
pub const GRIT_HP: usize = 24;
// AIR
pub const AIR: usize = 25;
pub const AIR_TONE: usize = 26;
pub const SWELL: usize = 27;
pub const RISE_LEN: usize = 28;
// IMPACT
pub const HIT: usize = 29;
pub const THUMP: usize = 30;
pub const HIT_DECAY: usize = 31;
pub const CRACK: usize = 32;
// SPACE
pub const REVERB: usize = 33;
pub const DECAY: usize = 34;
pub const WIDTH: usize = 35;
pub const XOVER: usize = 36;
pub const FLOOR: usize = 37;
// SCORE
pub const SCORE: usize = 38;
pub const PROG: usize = 39;
pub const STEP: usize = 40;
pub const CHORD: usize = 41;
// PLAY
pub const ROOT: usize = 42;
pub const SCALE: usize = 43;
pub const RELEASE: usize = 44;
pub const PRESSURE: usize = 45;
pub const OUTPUT: usize = 46;
pub const PLATTER: usize = 47;

pub const COUNT: usize = 48;

fn oct(v: f32) -> String {
    format!("{v:.2} OCT")
}
fn secs(v: f32) -> String {
    if v < 1.0 {
        format!("{:.0} MS", v * 1000.0)
    } else {
        format!("{v:.1} S")
    }
}
fn cents(v: f32) -> String {
    format!("{v:.0} CT")
}
fn hz(v: f32) -> String {
    if v >= 1000.0 {
        format!("{:.1} KHZ", v / 1000.0)
    } else {
        format!("{v:.0} HZ")
    }
}
fn count(v: f32) -> String {
    format!("{v:.0}")
}
fn semis(v: f32) -> String {
    match v.round() as i32 {
        0 => "0".into(),
        n => format!("{n:+}"),
    }
}
/// Cutoff 0..100 % maps to 40 Hz .. 7.8 kHz on a log scale (`cutoff_hz`).
fn cut(v: f32) -> String {
    hz(cutoff_hz(v / 100.0))
}
pub fn cutoff_hz(n: f32) -> f32 {
    40.0 * 2f32.powf(n.clamp(0.0, 1.0) * 7.6)
}
fn off_on(v: f32) -> String {
    if v >= 0.5 { "ON" } else { "OFF" }.into()
}
fn prog(v: f32) -> String {
    PROGRESSIONS[(v.round() as usize).min(PROGRESSIONS.len() - 1)].0.into()
}
fn chord(v: f32) -> String {
    CHORDS[(v.round() as usize).min(CHORDS.len() - 1)].into()
}
/// Short names for the shared scales, so the value fits under its slider.
const SCALE_SHORT: [&str; 16] = ["CHROM", "MAJOR", "MINOR", "DORIAN", "MIXO", "HARM MIN", "MAJ PENT", "MIN PENT", "PHRYG", "LYDIAN", "LOCRIAN", "MAJ BLUES", "MIN BLUES", "WHOLE", "DIM WH", "DIM HW"];

fn scale(v: f32) -> String {
    SCALE_SHORT[(v.round() as usize).min(SCALE_SHORT.len() - 1)].into()
}
fn platter(v: f32) -> String {
    if v >= 0.5 { "TAPE" } else { "FREE" }.into()
}
fn vowel(v: f32) -> String {
    match v {
        v if v < 0.17 => "A",
        v if v < 0.34 => "A-O",
        v if v < 0.6 => "O",
        v if v < 0.8 => "O-U",
        _ => "U",
    }
    .into()
}
fn vowel_pct(v: f32) -> String {
    vowel(v / 100.0)
}

/// A score step: the chord's root in semitones above the key's root, and whether the chord is minor.
pub type Step = (i32, bool);

/// The progressions of SCORE: eight steps each, in a minor key (Roman numerals of natural minor; V is the major
/// dominant of harmonic minor). These are the stock progressions of trailer and film scoring; the names say exactly
/// which chords are played.
pub const PROGRESSIONS: [(&str, [Step; 8]); 6] = [
    ("i VI III VII", [(0, true), (0, true), (8, false), (8, false), (3, false), (3, false), (10, false), (10, false)]),
    ("i iv VI V", [(0, true), (0, true), (5, true), (5, true), (8, false), (8, false), (7, false), (7, false)]),
    ("i VII VI VII", [(0, true), (0, true), (10, false), (10, false), (8, false), (8, false), (10, false), (10, false)]),
    ("i bII", [(0, true), (0, true), (1, false), (1, false), (0, true), (0, true), (1, false), (1, false)]),
    ("i v VI III", [(0, true), (0, true), (7, true), (7, true), (8, false), (8, false), (3, false), (3, false)]),
    ("PEDAL i", [(0, true); 8]),
];

pub const CHORDS: [&str; 3] = ["ROOT", "POWER", "TRIAD"];

/// The notes of a chord on `root` (a note number), as `CHORD` asks.
pub fn chord_notes(root: f32, minor: bool, kind: usize) -> ([f32; 3], usize) {
    match kind {
        0 => ([root, 0.0, 0.0], 1),
        1 => ([root, root + 7.0, 0.0], 2),
        _ => ([root, root + if minor { 3.0 } else { 4.0 }, root + 7.0], 3),
    }
}

/// The table as a constant, so presets can be completed at compile time (`default_norm`).
pub const TABLE: [ParamDef; COUNT] = [
    ParamDef { label: "Size", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: show_percent },
    ParamDef { label: "Dread", lo: 0.0, hi: 100.0, default: 30.0, step: 2.0, show: show_percent },
    ParamDef { label: "Impact", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: show_percent },
    ParamDef { label: "Rise", lo: 0.0, hi: 100.0, default: 40.0, step: 2.0, show: show_percent },
    ParamDef { label: "Drop", lo: 0.0, hi: 3.0, default: 2.0, step: 0.25, show: oct },
    // SUB
    ParamDef { label: "Sub", lo: 0.0, hi: 100.0, default: 80.0, step: 2.0, show: show_percent },
    ParamDef { label: "Sub shape", lo: 0.0, hi: 100.0, default: 0.0, step: 2.0, show: show_percent },
    ParamDef { label: "Boom", lo: 0.0, hi: 100.0, default: 0.0, step: 2.0, show: show_percent },
    ParamDef { label: "Sub fall", lo: 0.0, hi: 3.0, default: 0.0, step: 0.25, show: oct },
    ParamDef { label: "Fall time", lo: 0.1, hi: 8.0, default: 2.0, step: 0.1, show: secs },
    // BRAAM
    ParamDef { label: "Body", lo: 0.0, hi: 100.0, default: 70.0, step: 2.0, show: show_percent },
    ParamDef { label: "Voices", lo: 7.0, hi: 16.0, default: 9.0, step: 1.0, show: count },
    ParamDef { label: "Spread", lo: 0.0, hi: 50.0, default: 18.0, step: 1.0, show: cents },
    ParamDef { label: "Body oct", lo: -12.0, hi: 24.0, default: 12.0, step: 12.0, show: semis },
    ParamDef { label: "Attack", lo: 0.0, hi: 4.0, default: 0.15, step: 0.05, show: secs },
    // HORN
    ParamDef { label: "Cutoff", lo: 0.0, hi: 100.0, default: 30.0, step: 1.0, show: cut },
    ParamDef { label: "Reso", lo: 0.0, hi: 100.0, default: 36.0, step: 2.0, show: show_percent },
    ParamDef { label: "Open", lo: 0.05, hi: 8.0, default: 1.2, step: 0.05, show: secs },
    ParamDef { label: "Env amt", lo: 0.0, hi: 100.0, default: 60.0, step: 2.0, show: show_percent },
    ParamDef { label: "Vowel", lo: 0.0, hi: 100.0, default: 20.0, step: 2.0, show: vowel_pct },
    ParamDef { label: "Bark", lo: 0.0, hi: 100.0, default: 46.0, step: 2.0, show: show_percent },
    // GRIT
    ParamDef { label: "Grit", lo: 0.0, hi: 100.0, default: 36.0, step: 2.0, show: show_percent },
    ParamDef { label: "Drive", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: show_percent },
    ParamDef { label: "Fold", lo: 0.0, hi: 100.0, default: 30.0, step: 2.0, show: show_percent },
    ParamDef { label: "Grit HP", lo: 100.0, hi: 1200.0, default: 300.0, step: 20.0, show: hz },
    // AIR
    ParamDef { label: "Air", lo: 0.0, hi: 100.0, default: 26.0, step: 2.0, show: show_percent },
    ParamDef { label: "Air tone", lo: 200.0, hi: 8000.0, default: 1500.0, step: 100.0, show: hz },
    ParamDef { label: "Swell", lo: 0.05, hi: 8.0, default: 2.0, step: 0.05, show: secs },
    ParamDef { label: "Rise length", lo: 0.5, hi: 8.0, default: 3.0, step: 0.1, show: secs },
    // IMPACT
    ParamDef { label: "Hit", lo: 0.0, hi: 100.0, default: 60.0, step: 2.0, show: show_percent },
    ParamDef { label: "Thump", lo: 30.0, hi: 90.0, default: 45.0, step: 1.0, show: hz },
    ParamDef { label: "Hit decay", lo: 0.05, hi: 2.0, default: 0.5, step: 0.05, show: secs },
    ParamDef { label: "Crack", lo: 0.0, hi: 100.0, default: 40.0, step: 2.0, show: show_percent },
    // SPACE
    ParamDef { label: "Reverb", lo: 0.0, hi: 100.0, default: 36.0, step: 2.0, show: show_percent },
    ParamDef { label: "Decay", lo: 1.0, hi: 20.0, default: 6.0, step: 0.5, show: secs },
    ParamDef { label: "Width", lo: 0.0, hi: 100.0, default: 60.0, step: 2.0, show: show_percent },
    ParamDef { label: "X-over", lo: 60.0, hi: 200.0, default: 120.0, step: 5.0, show: hz },
    ParamDef { label: "Floor", lo: 20.0, hi: 40.0, default: 25.0, step: 1.0, show: hz },
    // SCORE
    ParamDef { label: "Score", lo: 0.0, hi: 1.0, default: 0.0, step: 1.0, show: off_on },
    ParamDef { label: "Chords", lo: 0.0, hi: 5.0, default: 0.0, step: 1.0, show: prog },
    ParamDef { label: "Step", lo: 1.0, hi: 16.0, default: 4.0, step: 0.5, show: secs },
    ParamDef { label: "Chord", lo: 0.0, hi: 2.0, default: 1.0, step: 1.0, show: chord },
    // PLAY
    ParamDef { label: "Root", lo: 16.0, hi: 40.0, default: 28.0, step: 1.0, show: show_note },
    ParamDef { label: "Scale", lo: 0.0, hi: 15.0, default: 2.0, step: 1.0, show: scale },
    ParamDef { label: "Release", lo: 0.1, hi: 10.0, default: 2.5, step: 0.1, show: secs },
    ParamDef { label: "Pressure", lo: 0.0, hi: 100.0, default: 40.0, step: 2.0, show: show_percent },
    ParamDef { label: "Output", lo: 0.0, hi: 100.0, default: 50.0, step: 2.0, show: show_percent },
    ParamDef { label: "Platter", lo: 0.0, hi: 1.0, default: 1.0, step: 1.0, show: platter },
];

const _: () = assert!(SCALE_SHORT.len() == crate::app::music_scales::SCALE_TYPES.len());

pub static DEFS: [ParamDef; COUNT] = TABLE;

/// Settings that are a pick from a few named choices (the slide steps them; the platter never rides them).
pub fn stepped(i: usize) -> bool {
    matches!(i, VOICES | BODY_OCT | SCORE | PROG | CHORD | SCALE | PLATTER)
}

/// How many positions a setting has (0 for a continuous one).
pub fn steps(i: usize) -> usize {
    if !stepped(i) {
        return 0;
    }
    let d = &DEFS[i];
    ((d.hi - d.lo) / d.step).round() as usize + 1
}

/// The default of setting `i` on its own range, 0..1 (what a preset starts from).
pub const fn default_norm(i: usize) -> f32 {
    let d = &TABLE[i];
    (d.default - d.lo) / (d.hi - d.lo)
}

/// The settings a preset never touches: how loud the app is and how the platter is used are the player's.
pub fn player_owned(i: usize) -> bool {
    matches!(i, OUTPUT | PLATTER)
}
