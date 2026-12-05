//! Every setting of Busker, in one table: what it is called, its range, its default and how it is written. The
//! values live in atomics (`Shared::v`) so the audio thread reads them without a lock. The effect stages' type and
//! knob settings name a pedal of the Pedalboard (`STAGES`), whose own control names and units label them.

use crate::apps::pedalboard::defs::{self as pdefs, Kind as PKind, PedalDef};

/// How a setting is written.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Show {
    Pct,
    Db,
    Hz,
    Bpm,
    Beats,
    /// One of these names (the value is the index).
    Pick(&'static [&'static str]),
    /// The pedal of effect stage `s` (0 = off, k = `STAGES[s].ids[k - 1]`).
    Stage(usize),
    /// Knob `k` (0..3) of the pedal in stage `s`: its position 0..1, written in the pedal's own unit.
    Knob(usize, usize),
    /// Written by the app (the source, the selected track, the song's parts).
    Own,
}

pub struct Def {
    pub label: &'static str,
    pub lo: f32,
    pub hi: f32,
    pub def: f32,
    /// One click of K2 or the D-pad.
    pub step: f32,
    pub show: Show,
}

const fn d(label: &'static str, lo: f32, hi: f32, def: f32, step: f32, show: Show) -> Def {
    Def { label, lo, hi, def, step, show }
}
const fn pick(label: &'static str, names: &'static [&'static str], def: usize) -> Def {
    Def { label, lo: 0.0, hi: (names.len() - 1) as f32, def: def as f32, step: 1.0, show: Show::Pick(names) }
}
const fn knob(label: &'static str, s: usize, k: usize) -> Def {
    Def { label, lo: 0.0, hi: 1.0, def: 0.5, step: 0.02, show: Show::Knob(s, k) }
}
const fn stage(label: &'static str, s: usize, def: usize) -> Def {
    Def { label, lo: 0.0, hi: STAGES[s].ids.len() as f32, def: def as f32, step: 1.0, show: Show::Stage(s) }
}
const fn own(label: &'static str, hi: f32, def: f32) -> Def {
    Def { label, lo: 0.0, hi, def, step: 1.0, show: Show::Own }
}

/// One effect stage of the chain: the pedals it may hold (by Pedalboard id) and how many of the pedal's face knobs
/// Busker shows (its first ones, in the pedal's own order).
pub struct Stage {
    pub name: &'static str,
    pub ids: &'static [&'static str],
    pub knobs: usize,
}

pub const ST_GATE: usize = 0;
pub const ST_COMP: usize = 1;
pub const ST_AMP: usize = 2;
pub const ST_CAB: usize = 3;
pub const ST_MOD: usize = 4;
pub const ST_DELAY: usize = 5;
pub const ST_REVERB: usize = 6;
pub const NSTAGE: usize = 7;

/// The chain, in signal order: noise gate, compressor, amp (or drive), cabinet, modulation, delay, reverb.
pub const STAGES: [Stage; NSTAGE] = [
    Stage { name: "Gate", ids: &["quiet_gate"], knobs: 1 },
    Stage { name: "Comp", ids: &["studio_comp", "squeeze_comp", "opto_level", "glow_comp"], knobs: 2 },
    Stage { name: "Amp", ids: &["glass_amp", "tweed_amp", "brit_amp", "roar_amp", "wood_di", "amber_drive", "tube_push"], knobs: 3 },
    Stage { name: "Cab", ids: &["cab_112", "cab_212", "cab_room"], knobs: 0 },
    Stage { name: "Mod", ids: &["chorale", "pulse_trem", "swirl_vibe", "jet_flanger", "pure_vibrato"], knobs: 3 },
    Stage { name: "Delay", ids: &["clean_delay", "tape_echo", "bucket_echo", "slap_back"], knobs: 3 },
    Stage { name: "Reverb", ids: &["room_tone", "spring_tank", "plate_hall", "great_hall"], knobs: 3 },
];

// ------------------------------------------------------------------------------------------------ the controls

pub const C_LIVE: usize = 0;
pub const C_LOOPS: usize = 1;
pub const C_DRUMS: usize = 2;
pub const C_BASS: usize = 3;
pub const C_MASTER: usize = 4;
pub const C_SOURCE: usize = 5;
pub const C_GAIN: usize = 6;
pub const C_SCENE: usize = 7;
pub const C_TMUTE: usize = 8;
pub const C_REF: usize = 9;
pub const C_GATE_T: usize = 10;
pub const C_GATE_A: usize = 11;
pub const C_COMP_T: usize = 12;
pub const C_COMP_A: usize = 13;
pub const C_COMP_B: usize = 14;
pub const C_AMP_T: usize = 15;
pub const C_AMP_A: usize = 16;
pub const C_AMP_B: usize = 17;
pub const C_AMP_C: usize = 18;
pub const C_CAB_T: usize = 19;
pub const C_MOD_T: usize = 20;
pub const C_MOD_A: usize = 21;
pub const C_MOD_B: usize = 22;
pub const C_MOD_C: usize = 23;
pub const C_DLY_T: usize = 24;
pub const C_DLY_A: usize = 25;
pub const C_DLY_B: usize = 26;
pub const C_DLY_C: usize = 27;
pub const C_REV_T: usize = 28;
pub const C_REV_A: usize = 29;
pub const C_REV_B: usize = 30;
pub const C_REV_C: usize = 31;
pub const C_TRACK: usize = 32;
pub const C_TLEVEL: usize = 33;
pub const C_BARS: usize = 34;
pub const C_QUANT: usize = 35;
pub const C_STYLE: usize = 36;
pub const C_KIT: usize = 37;
pub const C_TEMPO: usize = 38;
pub const C_SWING: usize = 39;
pub const C_FILLS: usize = 40;
pub const C_SHADOW: usize = 41;
pub const C_BSTYLE: usize = 42;
pub const C_BTONE: usize = 43;
pub const C_FOLLOW: usize = 44;
pub const C_STOPB: usize = 45;
pub const C_SENS: usize = 46;
pub const C_SONG: usize = 47;
pub const C_PART: usize = 48;
pub const C_PSCENE: usize = 49;
pub const C_PDRUMS: usize = 50;
pub const C_PLOOPS: usize = 51;
pub const C_PREC: usize = 52;
pub const C_SAFE: usize = 53;
pub const C_CEIL: usize = 54;
pub const C_HOWL: usize = 55;
pub const C_NDEPTH: usize = 56;
pub const C_NOTCHES: usize = 57;
pub const N: usize = 58;

pub const OFF_ON: &[&str] = &["OFF", "ON"];
pub const SCENES: &[&str] = &["A", "B", "C"];
pub const QUANTS: &[&str] = &["FREE", "BAR"];
pub const STYLES: &[&str] = &["FOLK", "ROCK", "SHUFFLE", "BOSSA", "REGGAE", "TRAIN", "BALLAD", "FUNK"];
pub const KITS: &[&str] = &["RHYTHM 78", "COMPACT 6", "DIGITAL 7", "BOOM 8", "PUNCH 9", "RHYTHM 8K"];
pub const SHADOWS: &[&str] = &["OFF", "DRUMS", "BASS", "BAND"];
pub const BSTYLES: &[&str] = &["ROOT", "ROOT-5TH", "WALKING", "OCTAVES"];
pub const PARTS: &[&str] = &["INTRO", "VERSE", "CHORUS", "BRIDGE", "OUTRO"];
pub const LEVELS: &[&str] = &["OFF", "SOFT", "MID", "FULL"];
pub const NPART: usize = 5;
pub const NSONG: usize = 8;
pub const NSCENE: usize = 3;
pub const TRACKS: usize = 4;

pub static DEFS: [Def; N] = [
    d("Guitar", 0.0, 100.0, 80.0, 2.0, Show::Pct),
    d("Loops", 0.0, 100.0, 80.0, 2.0, Show::Pct),
    d("Drums", 0.0, 100.0, 70.0, 2.0, Show::Pct),
    d("Bass", 0.0, 100.0, 70.0, 2.0, Show::Pct),
    d("Master", 0.0, 100.0, 80.0, 2.0, Show::Pct),
    own("Source", 1.0, 0.0),
    d("Input gain", -12.0, 24.0, 0.0, 1.0, Show::Db),
    pick("Scene", SCENES, 0),
    pick("Tuner mute", OFF_ON, 0),
    d("Reference", 430.0, 450.0, 440.0, 1.0, Show::Hz),
    stage("Gate", ST_GATE, 1),
    knob("Gate A", ST_GATE, 0),
    stage("Comp", ST_COMP, 1),
    knob("Comp A", ST_COMP, 0),
    knob("Comp B", ST_COMP, 1),
    stage("Amp", ST_AMP, 1),
    knob("Amp A", ST_AMP, 0),
    knob("Amp B", ST_AMP, 1),
    knob("Amp C", ST_AMP, 2),
    stage("Cab", ST_CAB, 1),
    stage("Mod", ST_MOD, 0),
    knob("Mod A", ST_MOD, 0),
    knob("Mod B", ST_MOD, 1),
    knob("Mod C", ST_MOD, 2),
    stage("Delay", ST_DELAY, 0),
    knob("Delay A", ST_DELAY, 0),
    knob("Delay B", ST_DELAY, 1),
    knob("Delay C", ST_DELAY, 2),
    stage("Reverb", ST_REVERB, 1),
    knob("Reverb A", ST_REVERB, 0),
    knob("Reverb B", ST_REVERB, 1),
    knob("Reverb C", ST_REVERB, 2),
    own("Track", 3.0, 0.0),
    own("Track level", 100.0, 100.0),
    own("Length", 4.0, 0.0),
    pick("Quantise", QUANTS, 1),
    pick("Style", STYLES, 0),
    pick("Kit", KITS, 5),
    d("Tempo", 60.0, 180.0, 96.0, 1.0, Show::Bpm),
    d("Swing", 0.0, 60.0, 0.0, 2.0, Show::Pct),
    pick("Fills", OFF_ON, 1),
    pick("Shadow", SHADOWS, 3),
    pick("Bass style", BSTYLES, 0),
    d("Bass tone", 0.0, 100.0, 40.0, 2.0, Show::Pct),
    d("Follow", 0.0, 100.0, 70.0, 2.0, Show::Pct),
    d("Stop after", 1.0, 8.0, 2.0, 1.0, Show::Beats),
    d("Sensitivity", 0.0, 100.0, 50.0, 2.0, Show::Pct),
    own("Song", 7.0, 0.0),
    own("Part", 4.0, 0.0),
    own("Part scene", 2.0, 0.0),
    own("Part drums", 3.0, 2.0),
    own("Part loops", 15.0, 1.0),
    own("Part records", 4.0, 1.0),
    pick("Gig safe", OFF_ON, 1),
    d("Ceiling", -12.0, -0.5, -1.0, 0.5, Show::Db),
    d("Howl sense", 0.0, 100.0, 50.0, 2.0, Show::Pct),
    d("Notch depth", -24.0, -6.0, -15.0, 1.0, Show::Db),
    own("Notches", 4.0, 0.0),
];

/// The settings a scene holds: every effect stage's pedal and knobs.
pub const SCENE_CTLS: [usize; 20] = [C_GATE_T, C_GATE_A, C_COMP_T, C_COMP_A, C_COMP_B, C_AMP_T, C_AMP_A, C_AMP_B, C_AMP_C, C_CAB_T, C_MOD_T, C_MOD_A, C_MOD_B, C_MOD_C, C_DLY_T, C_DLY_A, C_DLY_B, C_DLY_C, C_REV_T, C_REV_A];
/// Reverb B and C are scene settings too (kept apart so `SCENE_CTLS` stays one tidy run).
pub const SCENE_CTLS2: [usize; 2] = [C_REV_B, C_REV_C];

/// Every scene setting.
pub fn scene_ctls() -> impl Iterator<Item = usize> {
    SCENE_CTLS.iter().copied().chain(SCENE_CTLS2.iter().copied())
}
pub const NSCENE_CTLS: usize = 22;

/// The type control and knob controls of each stage.
pub const STAGE_T: [usize; NSTAGE] = [C_GATE_T, C_COMP_T, C_AMP_T, C_CAB_T, C_MOD_T, C_DLY_T, C_REV_T];
pub const STAGE_K: [[usize; 3]; NSTAGE] = [
    [C_GATE_A, usize::MAX, usize::MAX],
    [C_COMP_A, C_COMP_B, usize::MAX],
    [C_AMP_A, C_AMP_B, C_AMP_C],
    [usize::MAX; 3],
    [C_MOD_A, C_MOD_B, C_MOD_C],
    [C_DLY_A, C_DLY_B, C_DLY_C],
    [C_REV_A, C_REV_B, C_REV_C],
];

/// The Pedalboard pedal that stage `s` holds at type value `t` (`None`: the stage is off).
pub fn stage_def(s: usize, t: usize) -> Option<&'static PedalDef> {
    let id = STAGES.get(s)?.ids.get(t.checked_sub(1)?)?;
    pdefs::by_id(id).map(|i| pdefs::all()[i])
}

/// The control indices (into the pedal's `ctls`) of the first `n` face knobs of a pedal: what the stage's A, B and C
/// knobs move. Hidden controls and switches stay at the pedal's own defaults.
pub fn face_knobs(def: &PedalDef, n: usize) -> [usize; 3] {
    let mut out = [usize::MAX; 3];
    let mut k = 0;
    for (i, c) in def.ctls.iter().enumerate() {
        if k >= n.min(3) {
            break;
        }
        if !c.hidden && matches!(c.kind, PKind::Knob(_)) {
            out[k] = i;
            k += 1;
        }
    }
    out
}

pub fn clamp_to(i: usize, v: f32) -> f32 {
    let d = &DEFS[i];
    let v = if v.is_finite() { v } else { d.def };
    let steps = ((v - d.lo) / d.step).round();
    (d.lo + steps * d.step).clamp(d.lo, d.hi)
}

pub fn pct(v: f32) -> String {
    format!("{v:.0}%")
}

/// "1 2 - 4": which loop tracks a mask plays.
pub fn mask_text(m: u8) -> String {
    (0..TRACKS).map(|t| if m & (1 << t) != 0 { char::from(b'1' + t as u8) } else { '-' }).map(|c| c.to_string()).collect::<Vec<_>>().join(" ")
}

pub const CHORD_Q: [&str; 4] = ["", "m", "7", "m7"];
pub const NOTE: [&str; 12] = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"];

/// A chord as written: root and quality packed as `root * 4 + quality`; negative is no chord.
pub fn chord_name(c: i32) -> String {
    if c < 0 {
        return "-".into();
    }
    let c = c as usize;
    format!("{}{}", NOTE[(c / 4) % 12], CHORD_Q[c % 4])
}
