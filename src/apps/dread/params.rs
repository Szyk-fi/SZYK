//! Every control of DREAD as a normalised 0..1 position with a label, a default, a kind (how the position maps to a
//! value) and a page group. The first block is declared once in `params!` (the enum `P` names them); the 12 mod matrix
//! slots (source, destination, amount) follow it.
#![allow(dead_code)]

use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    /// 0..100 %
    Amt,
    /// -100..+100
    Bi,
    Pick(&'static [&'static str]),
    /// +-this many semitones around the middle
    Semi(f32),
    /// exponential between two values, shown with the unit
    Exp(f32, f32, &'static str),
    /// linear between two values with a unit
    Lin(f32, f32, &'static str),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group {
    Play,
    Mass,
    Layers,
    Shape,
    Motion,
    Matrix,
    Space,
}

pub struct Def {
    pub label: &'static str,
    pub def: f32,
    pub kind: Kind,
    pub group: Group,
}

pub const WAVES: &[&str] = &["SAW", "PULSE", "TABLE", "FM"];
pub const MODES: &[&str] = &["POLY", "MONO", "LEGATO", "DRONE", "ARP", "HIT"];
pub const UNISON: &[&str] = &["1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16"];
pub const VOICES_PICK: &[&str] = &["1", "2", "3", "4", "5", "6", "7", "8"];
pub const OCTAVES: &[&str] = &["-2", "-1", "0", "+1", "+2"];
pub const FM_RATIOS: &[&str] = &["0.5", "1", "1.5", "2", "3", "4", "5", "7"];
pub const FM_RATIO_VAL: [f32; 8] = [0.5, 1.0, 1.5, 2.0, 3.0, 4.0, 5.0, 7.0];
pub const METAL_OCT: &[&str] = &["-1", "0", "+1", "+2"];
pub const F2_MODES: &[&str] = &["OFF", "FORMANT", "COMB"];
pub const LFO_SHAPES: &[&str] = &["SINE", "TRI", "SAW", "SQUARE", "S&H", "SMOOTH"];
pub const SYNC: &[&str] = &["FREE", "KEY"];
pub const DLY_TIMES: &[&str] = &["1/16", "1/8T", "1/8", "1/8D", "1/4T", "1/4", "1/4D", "1/2"];
pub const DLY_BEATS: [f32; 8] = [0.25, 1.0 / 3.0, 0.5, 0.75, 2.0 / 3.0, 1.0, 1.5, 2.0];
pub const SHIM_PITCH: &[&str] = &["-12", "+5", "+7", "+12"];
pub const SHIM_RATIO: [f32; 4] = [0.5, 1.334_84, 1.498_31, 2.0];
pub const OFF_ON: &[&str] = &["OFF", "ON"];
pub const ARP_RATES: &[&str] = &["1/4", "1/8", "1/8T", "1/16", "1/16T", "1/32"];
pub const ARP_BEATS: [f32; 6] = [1.0, 0.5, 1.0 / 3.0, 0.25, 1.0 / 6.0, 0.125];
pub const ARP_DIRS: &[&str] = &["UP", "DOWN", "UPDN", "ORDER", "RANDOM", "CONVERGE"];
pub const ARP_OCTS: &[&str] = &["1", "2", "3", "4"];
pub const ARP_PATTERNS: &[&str] = &["ALL", "OFFBEAT", "GALLOP", "PULSE", "SYNCOPATE", "SPARSE", "DRIVE", "TRIPLET"];
/// 16-step rhythm masks, bit 0 is the first step
pub const ARP_MASKS: [u16; 8] = [0xFFFF, 0xAAAA, 0xB6DB, 0x1111, 0x6D6D, 0x8888, 0xFEFE, 0xDBDB];
pub const SCALES: &[&str] = &["CHROM", "MINOR", "PHRYG", "DORIAN", "HARM", "FIFTHS", "WHOLE"];
pub const SCALE_STEPS: [&[i32]; 7] = [&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11], &[0, 2, 3, 5, 7, 8, 10], &[0, 1, 3, 5, 7, 8, 10], &[0, 2, 3, 5, 7, 9, 10], &[0, 2, 3, 5, 7, 8, 11], &[0, 7], &[0, 2, 4, 6, 8, 10]];
pub const ROOTS: &[&str] = &["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
pub const OCT_PICK: &[&str] = &["0", "1", "2", "3", "4", "5", "6"];
pub const NOTE_NAMES: [&str; 12] = ROOTS_ARR;
const ROOTS_ARR: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];

pub const MOD_SRC: &[&str] = &["OFF", "ENV2", "ENV3", "LFO1", "LFO2", "EVOLVE", "VELOCITY", "KEY", "RANDOM", "MOD WHL", "AFTERTCH", "STICK X", "STICK Y", "HAND L", "HAND R", "PRESSURE"];
pub const MOD_DST: &[&str] = &[
    "OFF", "PITCH", "CUTOFF", "RESO", "DRIVE", "A TABLE", "A DETUNE", "B DETUNE", "A LEVEL", "B LEVEL", "SUB", "NOISE", "CHOIR", "VOWEL", "FM AMT", "PULSE W", "FILT2", "SPREAD", "AMP", "HALL", "ABYSS", "DELAY", "FOLD", "GRIT",
];
pub const S_OFF: usize = 0;
pub const S_ENV2: usize = 1;
pub const S_ENV3: usize = 2;
pub const S_LFO1: usize = 3;
pub const S_LFO2: usize = 4;
pub const S_EVOLVE: usize = 5;
pub const S_VEL: usize = 6;
pub const S_KEY: usize = 7;
pub const S_RAND: usize = 8;
pub const S_WHEEL: usize = 9;
pub const S_AT: usize = 10;
pub const S_STICKX: usize = 11;
pub const S_STICKY: usize = 12;
pub const S_HANDL: usize = 13;
pub const S_HANDR: usize = 14;
pub const S_PRESS: usize = 15;
pub const N_SRC: usize = 16;
pub const D_OFF: usize = 0;
pub const D_PITCH: usize = 1;
pub const D_CUTOFF: usize = 2;
pub const D_RESO: usize = 3;
pub const D_DRIVE: usize = 4;
pub const D_ATABLE: usize = 5;
pub const D_ADETUNE: usize = 6;
pub const D_BDETUNE: usize = 7;
pub const D_ALEVEL: usize = 8;
pub const D_BLEVEL: usize = 9;
pub const D_SUB: usize = 10;
pub const D_NOISE: usize = 11;
pub const D_CHOIR: usize = 12;
pub const D_VOWEL: usize = 13;
pub const D_FM: usize = 14;
pub const D_PW: usize = 15;
pub const D_FILT2: usize = 16;
pub const D_SPREAD: usize = 17;
pub const D_AMP: usize = 18;
pub const D_HALL: usize = 19;
pub const D_ABYSS: usize = 20;
pub const D_DELAY: usize = 21;
pub const D_FOLD: usize = 22;
pub const D_GRIT: usize = 23;
pub const N_DST: usize = 24;
/// destinations that live on the effects bus (one value for the whole sound, not per voice)
pub fn dst_is_global(d: usize) -> bool {
    matches!(d, D_DRIVE | D_HALL | D_ABYSS | D_DELAY | D_FOLD | D_GRIT)
}

pub const N_SLOTS: usize = 12;

const fn pk(i: usize, n: usize) -> f32 {
    i as f32 / (n - 1) as f32
}

macro_rules! params {
    ($($id:ident $label:literal $def:expr, $kind:expr, $grp:expr;)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        #[repr(usize)]
        pub enum P { $($id),* }
        pub const N_STATIC: usize = [$(P::$id),*].len();
        static STATIC_DEFS: [Def; N_STATIC] = [$(Def { label: $label, def: $def, kind: $kind, group: $grp }),*];
    };
}

use Group::*;
use Kind::*;

// exponential time norms: t = 0.001 * 120000^n  (0.02 s .256, 0.1 s .394, 0.4 s .512, 0.6 s .547, 1 s .59, 2 s .65, 5 s .729, 10 s .787, 30 s .87, 60 s .94, 120 s 1)
params! {
    Level "Level" 0.72, Amt, Play;
    Mode "Play Mode" 0.0, Pick(MODES), Play;
    Voices "Voices" pk(5, 8), Pick(VOICES_PICK), Play;
    Glide "Glide" 0.3, Exp(0.002, 3.0, "s"), Play;
    Transpose "Transpose" 0.5, Semi(24.0), Play;
    Drift "Drift" 0.25, Amt, Play;
    MMass "Mass" 0.0, Amt, Play;
    MDark "Dark" 0.0, Amt, Play;
    MMotion "Motion" 0.0, Amt, Play;
    MHeat "Heat" 0.0, Amt, Play;
    MDepth "Depth" 0.0, Amt, Play;
    Scale "Scale" pk(1, 7), Pick(SCALES), Play;
    Root "Root" pk(0, 12), Pick(ROOTS), Play;
    Octave "Octave" pk(2, 7), Pick(OCT_PICK), Play;
    ArpRate "Arp Rate" pk(3, 6), Pick(ARP_RATES), Play;
    ArpDir "Arp Dir" 0.0, Pick(ARP_DIRS), Play;
    ArpOct "Arp Oct" pk(1, 4), Pick(ARP_OCTS), Play;
    ArpGate "Arp Gate" 0.5, Amt, Play;
    ArpPattern "Arp Pattern" 0.0, Pick(ARP_PATTERNS), Play;
    ArpSwing "Arp Swing" 0.0, Amt, Play;

    AWave "A Wave" 0.0, Pick(WAVES), Mass;
    ALevel "A Level" 0.8, Amt, Mass;
    AVoices "A Voices" pk(6, 16), Pick(UNISON), Mass;
    ADetune "A Detune" 0.55, Exp(0.5, 100.0, "ct"), Mass;
    ASpread "A Spread" 0.7, Amt, Mass;
    ATable "A Table" 0.0, Amt, Mass;
    APw "A PW" 0.5, Amt, Mass;
    AFm "A FM" 0.3, Amt, Mass;
    AFmRatio "A FM Ratio" pk(1, 8), Pick(FM_RATIOS), Mass;
    AOct "A Octave" pk(2, 5), Pick(OCTAVES), Mass;
    BWave "B Wave" 0.0, Pick(WAVES), Mass;
    BLevel "B Level" 0.0, Amt, Mass;
    BVoices "B Voices" pk(4, 16), Pick(UNISON), Mass;
    BDetune "B Detune" 0.5, Exp(0.5, 100.0, "ct"), Mass;
    BSpread "B Spread" 0.6, Amt, Mass;
    BTable "B Table" 0.3, Amt, Mass;
    BPw "B PW" 0.5, Amt, Mass;
    BFm "B FM" 0.3, Amt, Mass;
    BFmRatio "B FM Ratio" pk(3, 8), Pick(FM_RATIOS), Mass;
    BOct "B Octave" pk(2, 5), Pick(OCTAVES), Mass;
    BTune "B Tune" 0.5, Semi(12.0), Mass;

    SubLevel "Sub Level" 0.3, Amt, Layers;
    SubOct "Sub Octave" 0.0, Amt, Layers;
    NoiseLevel "Noise Level" 0.0, Amt, Layers;
    NoiseColor "Noise Colour" 0.5, Amt, Layers;
    ChoirLevel "Choir Level" 0.0, Amt, Layers;
    Vowel "Vowel" 0.0, Amt, Layers;
    ChoirShift "Choir Shift" 0.5, Bi, Layers;
    MetalLevel "Metal Level" 0.0, Amt, Layers;
    MetalDecay "Metal Decay" 0.6, Amt, Layers;
    MetalTone "Metal Tone" 0.6, Amt, Layers;
    MetalOct "Metal Octave" pk(1, 4), Pick(METAL_OCT), Layers;

    FiltMode "Filter Mode" 0.0, Pick(FILTER_MODES_P), Shape;
    Cutoff "Cutoff" 0.72, Exp(30.0, 18000.0, "Hz"), Shape;
    Reso "Reso" 0.15, Amt, Shape;
    FiltEnv "Filter Env" 0.5, Bi, Shape;
    KeyTrack "Key Track" 0.3, Amt, Shape;
    FiltDrive "Filter Drive" 0.1, Amt, Shape;
    F2Mode "Filter 2" 0.0, Pick(F2_MODES), Shape;
    F2Freq "F2 Freq" 0.4, Amt, Shape;
    F2Res "F2 Reso" 0.5, Amt, Shape;
    F2Mix "F2 Mix" 0.5, Amt, Shape;
    Drive "Drive" 0.0, Amt, Shape;
    Fold "Fold" 0.0, Amt, Shape;
    GritBits "Grit Bits" 0.4, Lin(16.0, 3.0, "bit"), Shape;
    GritRate "Grit Rate" 0.3, Lin(1.0, 24.0, "x"), Shape;
    GritMix "Grit Mix" 0.0, Amt, Shape;
    Impact "Impact" 0.0, Amt, Shape;

    AmpA "Amp Attack" 0.2, Exp(0.001, 120.0, "s"), Motion;
    AmpD "Amp Decay" 0.53, Exp(0.001, 120.0, "s"), Motion;
    AmpS "Amp Sustain" 0.8, Amt, Motion;
    AmpR "Amp Release" 0.55, Exp(0.001, 120.0, "s"), Motion;
    FltA "Env2 Attack" 0.2, Exp(0.001, 120.0, "s"), Motion;
    FltD "Env2 Decay" 0.55, Exp(0.001, 120.0, "s"), Motion;
    FltS "Env2 Sustain" 0.4, Amt, Motion;
    FltR "Env2 Release" 0.55, Exp(0.001, 120.0, "s"), Motion;
    ModA "Env3 Attack" 0.5, Exp(0.001, 120.0, "s"), Motion;
    ModD "Env3 Decay" 0.6, Exp(0.001, 120.0, "s"), Motion;
    ModS "Env3 Sustain" 0.5, Amt, Motion;
    ModR "Env3 Release" 0.6, Exp(0.001, 120.0, "s"), Motion;
    Lfo1Rate "LFO1 Rate" 0.45, Exp(0.02, 30.0, "Hz"), Motion;
    Lfo1Shape "LFO1 Shape" 0.0, Pick(LFO_SHAPES), Motion;
    Lfo1Sync "LFO1 Sync" 0.0, Pick(SYNC), Motion;
    Lfo2Rate "LFO2 Rate" 0.3, Exp(0.02, 30.0, "Hz"), Motion;
    Lfo2Shape "LFO2 Shape" pk(1, 6), Pick(LFO_SHAPES), Motion;
    EvolveRate "Evolve Rate" 0.35, Exp(0.01, 2.0, "Hz"), Motion;

    EnsMix "Ens Mix" 0.0, Amt, Space;
    EnsDepth "Ens Depth" 0.5, Amt, Space;
    EnsRate "Ens Rate" 0.3, Exp(0.1, 3.0, "Hz"), Space;
    DlyMix "Dly Mix" 0.0, Amt, Space;
    DlyTime "Dly Time" pk(5, 8), Pick(DLY_TIMES), Space;
    DlyFdbk "Dly Fdbk" 0.4, Amt, Space;
    DlyTone "Dly Tone" 0.6, Amt, Space;
    DlySpread "Dly Spread" 0.7, Amt, Space;
    HallMix "Hall Mix" 0.25, Amt, Space;
    HallDecay "Hall Decay" 0.45, Exp(0.5, 40.0, "s"), Space;
    HallSize "Hall Size" 0.6, Amt, Space;
    HallDamp "Hall Damp" 0.4, Amt, Space;
    HallPre "Hall Pre" 0.15, Lin(0.0, 200.0, "ms"), Space;
    HallFreeze "Hall Freeze" 0.0, Pick(OFF_ON), Space;
    AbyssMix "Abyss Mix" 0.0, Amt, Space;
    AbyssDecay "Abyss Decay" 0.55, Exp(1.0, 90.0, "s"), Space;
    AbyssShimmer "Abyss Shimmer" 0.35, Amt, Space;
    AbyssPitch "Abyss Pitch" pk(3, 4), Pick(SHIM_PITCH), Space;
    AbyssFreeze "Abyss Freeze" 0.0, Pick(OFF_ON), Space;
    SpecFreeze "Spec Freeze" 0.0, Pick(OFF_ON), Space;
    SpecMix "Spec Mix" 0.0, Amt, Space;
    Width "Width" 0.55, Amt, Space;
    Ceiling "Ceiling" 0.8, Lin(-12.0, 0.0, "dB"), Space;
}

pub const FILTER_MODES_P: &[&str] = &["LP24", "LP12", "BP", "HP", "NOTCH"];

/// first matrix param; slot `s` field `k` (0 source, 1 destination, 2 amount) is `MATRIX + s * 3 + k`
pub const MATRIX: usize = N_STATIC;
pub const N_PARAMS: usize = N_STATIC + N_SLOTS * 3;

#[inline]
pub fn mx(slot: usize, field: usize) -> usize {
    MATRIX + slot * 3 + field
}

static DEFS: OnceLock<Vec<Def>> = OnceLock::new();

pub fn defs() -> &'static [Def] {
    DEFS.get_or_init(build)
}

/// Expression routes every slot starts with (stick, hands): the last four slots. A preset may overwrite them.
const MATRIX_DEFAULTS: [(usize, usize, f32); 4] = [(S_STICKY, D_CUTOFF, 0.3), (S_STICKX, D_PITCH, 0.1667), (S_HANDL, D_ABYSS, 0.5), (S_HANDR, D_DRIVE, 0.4)];

fn build() -> Vec<Def> {
    let mut v: Vec<Def> = Vec::with_capacity(N_PARAMS);
    for d in STATIC_DEFS.iter() {
        v.push(Def { label: d.label, def: d.def, kind: d.kind, group: d.group });
    }
    for s in 0..N_SLOTS {
        let label = |f: &str| -> &'static str { Box::leak(format!("M{} {}", s + 1, f).into_boxed_str()) };
        let (src, dst, amt) = if s >= N_SLOTS - 4 { MATRIX_DEFAULTS[s - (N_SLOTS - 4)] } else { (S_OFF, D_OFF, 0.0) };
        v.push(Def { label: label("Src"), def: pk(src, N_SRC), kind: Pick(MOD_SRC), group: Matrix });
        v.push(Def { label: label("Dest"), def: pk(dst, N_DST), kind: Pick(MOD_DST), group: Matrix });
        v.push(Def { label: label("Amt"), def: 0.5 + amt * 0.5, kind: Bi, group: Matrix });
    }
    debug_assert_eq!(v.len(), N_PARAMS);
    v
}

pub fn ix(p: P) -> usize {
    p as usize
}

pub fn index_of(label: &str) -> Option<usize> {
    defs().iter().position(|d| d.label == label)
}

pub fn steps(i: usize) -> usize {
    match defs()[i].kind {
        Pick(l) => l.len(),
        _ => 1,
    }
}

/// The value in its own unit.
pub fn value(i: usize, n: f32) -> f32 {
    let n = if n.is_finite() { n.clamp(0.0, 1.0) } else { 0.0 };
    match defs()[i].kind {
        Amt => n,
        Bi => n * 2.0 - 1.0,
        Pick(l) => (n * (l.len() - 1) as f32).round(),
        Semi(r) => (n - 0.5) * 2.0 * r,
        Exp(a, b, _) => a * (b / a).powf(n),
        Lin(a, b, _) => a + (b - a) * n,
    }
}

pub fn show(i: usize, n: f32) -> String {
    let x = value(i, n);
    match defs()[i].kind {
        Amt => format!("{:.0}%", x * 100.0),
        Bi => format!("{:+.0}", x * 100.0),
        Pick(l) => l[(x as usize).min(l.len() - 1)].to_string(),
        Semi(_) => format!("{:+.1}st", x),
        Exp(_, _, u) | Lin(_, _, u) => match u {
            "Hz" if x >= 1000.0 => format!("{:.1}kHz", x / 1000.0),
            "Hz" => {
                if x < 10.0 {
                    format!("{:.2}Hz", x)
                } else {
                    format!("{:.0}Hz", x)
                }
            }
            "s" => {
                if x < 1.0 {
                    format!("{:.0}ms", x * 1000.0)
                } else if x < 10.0 {
                    format!("{:.1}s", x)
                } else {
                    format!("{:.0}s", x)
                }
            }
            "ct" => format!("{:.1}ct", x),
            "ms" => format!("{:.0}ms", x),
            "bit" => format!("{:.0}bit", x),
            "x" => format!("{:.1}x", x),
            "dB" => format!("{:.1}dB", x),
            _ => format!("{:.1}{u}", x),
        },
    }
}

pub fn pick_norm(i: usize, k: usize) -> f32 {
    let n = steps(i);
    if n <= 1 {
        0.0
    } else {
        k.min(n - 1) as f32 / (n - 1) as f32
    }
}

pub fn is_pick(i: usize) -> bool {
    matches!(defs()[i].kind, Pick(_))
}

/// The norm whose value is `x` in the parameter's unit (inverse of `value` for Exp / Lin / Semi / Amt / Bi).
pub fn norm_of(i: usize, x: f32) -> f32 {
    match defs()[i].kind {
        Amt => x.clamp(0.0, 1.0),
        Bi => ((x + 1.0) * 0.5).clamp(0.0, 1.0),
        Pick(l) => ((x.round().max(0.0)) / (l.len() - 1) as f32).clamp(0.0, 1.0),
        Semi(r) => (x / (2.0 * r) + 0.5).clamp(0.0, 1.0),
        Exp(a, b, _) => ((x.max(a) / a).ln() / (b / a).ln()).clamp(0.0, 1.0),
        Lin(a, b, _) => ((x - a) / (b - a)).clamp(0.0, 1.0),
    }
}

// ------------------------------------------------------------------ macros

/// What each macro adds to the base norms when it is at 1.0 (and, scaled, in between). The same table is the manual:
/// MASS makes it bigger, DARK closes it down, MOTION sets it moving, HEAT drives it, DEPTH pushes it into the space.
pub fn macro_map(m: usize) -> &'static [(P, f32)] {
    match m {
        0 => &[(P::ADetune, 0.22), (P::BDetune, 0.22), (P::ASpread, 0.2), (P::BSpread, 0.2), (P::SubLevel, 0.35), (P::HallSize, 0.25), (P::HallMix, 0.1), (P::Impact, 0.3), (P::BLevel, 0.2), (P::Width, 0.2), (P::EnsMix, 0.1)],
        1 => &[(P::Cutoff, -0.42), (P::HallDamp, 0.3), (P::NoiseColor, -0.4), (P::BLevel, -0.1), (P::F2Freq, -0.25), (P::Impact, 0.1), (P::DlyTone, -0.3), (P::AbyssShimmer, -0.15), (P::SubLevel, 0.15)],
        2 => &[(P::Drift, 0.4), (P::EnsMix, 0.25), (P::EnsDepth, 0.3), (P::Lfo1Rate, 0.12), (P::EvolveRate, 0.25), (P::EnsRate, 0.2), (P::DlyFdbk, 0.12), (P::ATable, 0.15)],
        3 => &[(P::Drive, 0.35), (P::Fold, 0.25), (P::FiltDrive, 0.3), (P::Reso, 0.15), (P::GritMix, 0.12), (P::Cutoff, 0.08), (P::Impact, 0.1)],
        _ => &[(P::HallMix, 0.3), (P::AbyssMix, 0.3), (P::DlyMix, 0.2), (P::HallDecay, 0.25), (P::AbyssDecay, 0.2), (P::DlyFdbk, 0.1), (P::Width, 0.15), (P::EnsMix, 0.1)],
    }
}

pub const MACRO_NAMES: [&str; 5] = ["MASS", "DARK", "MOTION", "HEAT", "DEPTH"];
pub const MACROS: [P; 5] = [P::MMass, P::MDark, P::MMotion, P::MHeat, P::MDepth];

/// Parameters that never move with a macro, a preset's randomiser or a mutation (loudness, playing, the matrix routing).
pub fn is_performance(i: usize) -> bool {
    i < N_STATIC && matches!(defs()[i].group, Group::Play) || i == ix(P::Ceiling)
}
