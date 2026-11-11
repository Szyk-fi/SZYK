//! Every control of POMPLEMOUSE as a normalised 0..1 position, with its unit. The shared controls come first (layers,
//! arpeggiator, sequencer, effects, scenes), then the two sequencer pattern banks, then two panels of `NP` slots, one
//! per layer. What a panel slot means depends on the instrument model in that layer: `PS` rows in each model file say
//! so. The stable id of a panel slot ("A P01") is what presets and scenes store; the label the player sees ("A Cutoff")
//! comes from the model.

use super::{m_boom as boom, m_chorus as chorus, m_cube as cube, m_duo as duo, m_keys as keys, m_ladder as ladder, m_pad as pad, m_piano as piano, m_pocket as pocket, m_scream as scream, m_voco as voco};
use std::sync::OnceLock;

/// Panel slots per layer.
pub const NP: usize = 20;
pub const N_MODELS: usize = 12;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PKind {
    /// 0..100 %
    Amt,
    /// -100..+100 %
    Bi,
    Pick(&'static [&'static str]),
    /// exponential between two values, shown with the unit
    Exp(f32, f32, &'static str),
    /// linear between two values, shown with the unit
    Lin(f32, f32, &'static str),
    /// seconds, exponential between two values
    Time(f32, f32),
    /// a MIDI note between two values
    Note(u8, u8),
    /// a whole number between two values
    Whole(i32, i32),
    /// a bit field 0..=max
    Bits(u32),
}

/// How a panel slot is drawn.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Wid {
    Knob,
    Slider,
}

/// One panel slot of a model.
#[derive(Clone, Copy, Debug)]
pub struct PS {
    pub label: &'static str,
    pub kind: PKind,
    /// default, in the control's own unit (a pick's index, Hz, seconds, ...)
    pub def: f32,
    /// section: 0 oscillator, 1 filter, 2 envelope, 3 modulation, 4 output
    pub grp: u8,
    pub wid: Wid,
    /// the label this slot takes on under each value of the model's first (engine) pick, when it has one
    pub alt: &'static [&'static str],
}

impl PS {
    pub const fn g(mut self, grp: u8) -> PS {
        self.grp = grp;
        self
    }
    pub const fn sl(mut self) -> PS {
        self.wid = Wid::Slider;
        self
    }
    pub const fn alt(mut self, a: &'static [&'static str]) -> PS {
        self.alt = a;
        self
    }
}

const fn ps(label: &'static str, kind: PKind, def: f32) -> PS {
    PS { label, kind, def, grp: 0, wid: Wid::Knob, alt: &[] }
}
pub const fn amt(l: &'static str, d: f32) -> PS {
    ps(l, PKind::Amt, d)
}
pub const fn bi(l: &'static str, d: f32) -> PS {
    ps(l, PKind::Bi, d)
}
pub const fn pick(l: &'static str, items: &'static [&'static str], d: usize) -> PS {
    ps(l, PKind::Pick(items), d as f32)
}
pub const fn exp(l: &'static str, lo: f32, hi: f32, u: &'static str, d: f32) -> PS {
    ps(l, PKind::Exp(lo, hi, u), d)
}
pub const fn lin(l: &'static str, lo: f32, hi: f32, u: &'static str, d: f32) -> PS {
    ps(l, PKind::Lin(lo, hi, u), d)
}
pub const fn time(l: &'static str, lo: f32, hi: f32, d: f32) -> PS {
    ps(l, PKind::Time(lo, hi), d)
}
pub const fn whole(l: &'static str, lo: i32, hi: i32, d: i32) -> PS {
    ps(l, PKind::Whole(lo, hi), d as f32)
}

/// Declares a model's slots once: the constants and the table cannot drift apart.
macro_rules! slots {
    ($($id:ident: $e:expr),* $(,)?) => {
        $crate::apps::pomplemouse::params::slots!(@n 0usize; $($id),*);
        pub const SPEC: &[$crate::apps::pomplemouse::params::PS] = &[$($e),*];
    };
    (@n $n:expr; $h:ident $(, $t:ident)*) => {
        pub const $h: usize = $n;
        $crate::apps::pomplemouse::params::slots!(@n $n + 1usize; $($t),*);
    };
    (@n $n:expr;) => {};
}
pub(crate) use slots;

/// The hero picture a panel page shows over its controls.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hero {
    /// scope with the filter response drawn over it
    Curve,
    Scope,
    Keys,
    Formant,
    Motion,
    Engine,
    Drums,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Arch {
    Mono,
    Poly,
    Duo,
    Drum,
}

pub struct ModelInfo {
    pub name: &'static str,
    pub short: &'static str,
    pub tag: &'static str,
    pub spec: &'static [PS],
    pub voices: usize,
    pub arch: Arch,
    /// slots of the cutoff, resonance and filter-envelope amount (the controls the kit and the CV input reach)
    pub cutoff: usize,
    pub reso: usize,
    pub env: usize,
    pub hero: Hero,
}

pub static MODELS: [ModelInfo; N_MODELS] = [
    ModelInfo { name: "LADDER MONO", short: "LADDER", tag: "3 osc + ladder filter", spec: ladder::SPEC, voices: 1, arch: Arch::Mono, cutoff: ladder::CUTOFF, reso: ladder::RESO, env: ladder::ENVAMT, hero: Hero::Curve },
    ModelInfo { name: "CHORUS POLY", short: "CHORUS", tag: "DCO poly + lush chorus", spec: chorus::SPEC, voices: 6, arch: Arch::Poly, cutoff: chorus::CUTOFF, reso: chorus::RESO, env: chorus::ENVAMT, hero: Hero::Curve },
    ModelInfo { name: "PAD POLY", short: "PAD", tag: "5 voice, poly-mod + sync", spec: pad::SPEC, voices: 5, arch: Arch::Poly, cutoff: pad::CUTOFF, reso: pad::RESO, env: pad::ENVAMT, hero: Hero::Scope },
    ModelInfo { name: "SCREAMER", short: "SCREAM", tag: "dual filter, feedback", spec: scream::SPEC, voices: 1, arch: Arch::Mono, cutoff: scream::LP_CUT, reso: scream::LP_PEAK, env: scream::ENV_LP, hero: Hero::Curve },
    ModelInfo { name: "CUBE MONO", short: "CUBE", tag: "sub osc + step bass", spec: cube::SPEC, voices: 1, arch: Arch::Mono, cutoff: cube::CUTOFF, reso: cube::RESO, env: cube::ENVAMT, hero: Hero::Curve },
    ModelInfo { name: "DUO CAT", short: "DUO", tag: "duophonic, fat filter", spec: duo::SPEC, voices: 2, arch: Arch::Duo, cutoff: duo::CUTOFF, reso: duo::RESO, env: duo::ENVAMT, hero: Hero::Curve },
    ModelInfo { name: "ANALOG KEYS", short: "KEYS", tag: "digital osc, analog filter, motion", spec: keys::SPEC, voices: 8, arch: Arch::Poly, cutoff: keys::CUTOFF, reso: keys::RESO, env: keys::ENVAMT, hero: Hero::Motion },
    ModelInfo { name: "VOCO", short: "VOCO", tag: "vocoder + formant voice", spec: voco::SPEC, voices: 8, arch: Arch::Poly, cutoff: voco::VOWEL, reso: voco::BAND, env: voco::SHIFT, hero: Hero::Formant },
    ModelInfo { name: "POCKET", short: "POCKET", tag: "FM / string / drum / sample", spec: pocket::SPEC, voices: 8, arch: Arch::Poly, cutoff: pocket::CUTOFF, reso: pocket::RESO, env: pocket::ENGINE, hero: Hero::Engine },
    ModelInfo { name: "BOOM", short: "BOOM", tag: "boom-style analog drums", spec: boom::SPEC, voices: 8, arch: Arch::Drum, cutoff: boom::DRIVE, reso: boom::ACCENT, env: boom::KICK_DEC, hero: Hero::Drums },
    ModelInfo { name: "SNAP", short: "SNAP", tag: "punchy analog drums", spec: boom::SPEC, voices: 8, arch: Arch::Drum, cutoff: boom::DRIVE, reso: boom::ACCENT, env: boom::KICK_DEC, hero: Hero::Drums },
    ModelInfo { name: "PIANO", short: "PIANO", tag: "modelled acoustic piano", spec: piano::SPEC, voices: 8, arch: Arch::Poly, cutoff: piano::TONE, reso: piano::BODY, env: piano::HARD, hero: Hero::Keys },
];

pub const MODEL_NAMES: &[&str] = &["LADDER MONO", "CHORUS POLY", "PAD POLY", "SCREAMER", "CUBE MONO", "DUO CAT", "ANALOG KEYS", "VOCO", "POCKET", "BOOM", "SNAP", "PIANO"];
pub const LAYER_MODES: &[&str] = &["SINGLE", "STACK", "SPLIT"];
pub const OCTAVES: &[&str] = &["-2", "-1", "0", "+1", "+2"];
pub const ARP_MODES: &[&str] = &["OFF", "UP", "DOWN", "UP/DOWN", "RANDOM", "AS PLAYED", "CHORD"];
pub const RATES: &[&str] = &["1/4", "1/8", "1/8T", "1/16", "1/16T", "1/32"];
/// steps per beat for each rate
pub const RATE_SPB: [f64; 6] = [1.0, 2.0, 3.0, 4.0, 6.0, 8.0];
pub const ARP_OCTS: &[&str] = &["1", "2", "3", "4"];
pub const OFFON: &[&str] = &["OFF", "ON"];
pub const SEQ_TARGET: &[&str] = &["A", "B", "BOTH"];
pub const ECHO_SYNC: &[&str] = &["FREE", "1/4", "1/8.", "1/8", "1/16."];
/// beats per echo for each sync setting (index 0 is free)
pub const ECHO_BEATS: [f64; 5] = [0.0, 1.0, 0.75, 0.5, 0.375];
pub const ECHO_HEADS: &[&str] = &["1", "2", "3", "1+2", "1+3", "2+3", "1+2+3"];
pub const MOD_TYPES: &[&str] = &["OFF", "CHORUS", "FLANGER", "PHASER"];
pub const PUMP_SRC: &[&str] = &["OFF", "KICK", "CLOCK", "BOTH"];
pub const PUMP_DIV: &[&str] = &["1/4", "1/2", "1/8"];
pub const PUMP_BEATS: [f64; 3] = [1.0, 2.0, 0.5];
pub const MORPH_T: &[&str] = &["INSTANT", "1 BAR", "2 BARS", "4 BARS", "8 BARS"];
pub const MORPH_BARS: [f64; 5] = [0.0, 1.0, 2.0, 4.0, 8.0];
pub const SCENES: usize = 8;

// ---- shared controls
pub const G_MASTER: usize = 0;
pub const G_LAYERS: usize = 1;
pub const G_SPLIT: usize = 2;
pub const G_MODEL_A: usize = 3;
pub const G_MODEL_B: usize = 4;
pub const G_LEVEL_A: usize = 5;
pub const G_LEVEL_B: usize = 6;
pub const G_PAN_A: usize = 7;
pub const G_PAN_B: usize = 8;
pub const G_OCT: usize = 9;
pub const A_MODE: usize = 10;
pub const A_RATE: usize = 11;
pub const A_OCT: usize = 12;
pub const A_GATE: usize = 13;
pub const A_SWING: usize = 14;
pub const A_LATCH: usize = 15;
pub const S_ON: usize = 16;
pub const S_RATE: usize = 17;
pub const S_LEN: usize = 18;
pub const S_GATE: usize = 19;
pub const S_SWING: usize = 20;
pub const S_TRANS: usize = 21;
pub const S_TARGET: usize = 22;
pub const T_MIX: usize = 23;
pub const T_SYNC: usize = 24;
pub const T_TIME: usize = 25;
pub const T_FB: usize = 26;
pub const T_TONE: usize = 27;
pub const T_WOW: usize = 28;
pub const T_DRIVE: usize = 29;
pub const T_HEADS: usize = 30;
pub const M_TYPE: usize = 31;
pub const M_RATE: usize = 32;
pub const M_DEPTH: usize = 33;
pub const M_MIX: usize = 34;
pub const M_FB: usize = 35;
pub const R_MIX: usize = 36;
pub const R_SIZE: usize = 37;
pub const R_DAMP: usize = 38;
pub const P_SRC: usize = 39;
pub const P_DEPTH: usize = 40;
pub const P_REL: usize = 41;
pub const P_DIV: usize = 42;
pub const P_CURVE: usize = 43;
pub const F_SWEEP: usize = 44;
pub const F_RES: usize = 45;
pub const L_DRIVE: usize = 46;
pub const V_IN: usize = 47;
pub const SC_CUR: usize = 48;
pub const SC_MORPH: usize = 49;
/// 16 step notes, 16 step flag words, 8 drum lane masks, 1 drum accent mask
pub const PAT_NOTE: usize = 50;
pub const PAT_FLAG: usize = PAT_NOTE + 16;
pub const DR_LANE: usize = PAT_FLAG + 16;
pub const DR_ACC: usize = DR_LANE + 8;
pub const PANEL_A: usize = DR_ACC + 1;
pub const PANEL_B: usize = PANEL_A + NP;
pub const N_PARAMS: usize = PANEL_B + NP;

/// Step flag bits.
pub const F_ON: u32 = 1;
pub const F_ACC: u32 = 2;
pub const F_SLIDE: u32 = 4;
pub const F_TIE: u32 = 8;
/// bits 4..5: ratchet count - 1
pub const F_RATCH_SHIFT: u32 = 4;

pub struct Def {
    pub label: String,
    pub def: f32,
    pub kind: PKind,
}

static DEFS: OnceLock<Vec<Def>> = OnceLock::new();

pub fn defs() -> &'static [Def] {
    DEFS.get_or_init(build)
}

fn d(label: impl Into<String>, def: f32, kind: PKind) -> Def {
    Def { label: label.into(), def, kind }
}

/// Position of `value` on a control of `kind`.
pub fn norm_of(kind: PKind, v: f32) -> f32 {
    let n = match kind {
        PKind::Amt => v,
        PKind::Bi => (v + 1.0) * 0.5,
        PKind::Pick(l) => pick_norm(l.len(), v.round().max(0.0) as usize),
        PKind::Exp(lo, hi, _) | PKind::Time(lo, hi) => (v.max(lo) / lo).ln() / (hi / lo).ln(),
        PKind::Lin(lo, hi, _) => (v - lo) / (hi - lo),
        PKind::Note(lo, hi) => (v - lo as f32) / (hi - lo) as f32,
        PKind::Whole(lo, hi) => (v - lo as f32) / (hi - lo) as f32,
        PKind::Bits(m) => v / m as f32,
    };
    n.clamp(0.0, 1.0)
}

fn flags_default(i: usize) -> f32 {
    // a four-on-the-floor bass line: the first note of each beat is on
    if i % 4 == 0 { F_ON as f32 / 63.0 } else { 0.0 }
}

fn build() -> Vec<Def> {
    let mut v: Vec<Def> = Vec::with_capacity(N_PARAMS);
    let pk = |l: &'static [&'static str], i: usize| norm_of(PKind::Pick(l), i as f32);
    v.push(d("Master", 0.7, PKind::Amt));
    v.push(d("Layers", 0.0, PKind::Pick(LAYER_MODES)));
    v.push(d("Split Point", norm_of(PKind::Note(36, 84), 60.0), PKind::Note(36, 84)));
    v.push(d("A Model", 0.0, PKind::Pick(MODEL_NAMES)));
    v.push(d("B Model", pk(MODEL_NAMES, 1), PKind::Pick(MODEL_NAMES)));
    v.push(d("A Level", 0.8, PKind::Amt));
    v.push(d("B Level", 0.7, PKind::Amt));
    v.push(d("A Pan", 0.5, PKind::Bi));
    v.push(d("B Pan", 0.5, PKind::Bi));
    v.push(d("Octave", 0.5, PKind::Pick(OCTAVES)));
    v.push(d("Arp Mode", 0.0, PKind::Pick(ARP_MODES)));
    v.push(d("Arp Rate", pk(RATES, 3), PKind::Pick(RATES)));
    v.push(d("Arp Octaves", 0.0, PKind::Pick(ARP_OCTS)));
    v.push(d("Arp Gate", norm_of(PKind::Lin(5.0, 100.0, "%"), 55.0), PKind::Lin(5.0, 100.0, "%")));
    v.push(d("Arp Swing", 0.0, PKind::Lin(0.0, 50.0, "%")));
    v.push(d("Arp Latch", 0.0, PKind::Pick(OFFON)));
    v.push(d("Seq", 0.0, PKind::Pick(OFFON)));
    v.push(d("Seq Rate", pk(RATES, 3), PKind::Pick(RATES)));
    v.push(d("Seq Length", 1.0, PKind::Whole(1, 16)));
    v.push(d("Seq Gate", norm_of(PKind::Lin(5.0, 100.0, "%"), 60.0), PKind::Lin(5.0, 100.0, "%")));
    v.push(d("Seq Swing", 0.0, PKind::Lin(0.0, 50.0, "%")));
    v.push(d("Seq Transpose", 0.5, PKind::Whole(-12, 12)));
    v.push(d("Seq Target", 0.0, PKind::Pick(SEQ_TARGET)));
    v.push(d("Echo Mix", 0.0, PKind::Amt));
    v.push(d("Echo Sync", pk(ECHO_SYNC, 3), PKind::Pick(ECHO_SYNC)));
    v.push(d("Echo Time", norm_of(PKind::Exp(0.03, 1.2, "s"), 0.375), PKind::Exp(0.03, 1.2, "s")));
    v.push(d("Echo Feedback", 0.4, PKind::Amt));
    v.push(d("Echo Tone", 0.5, PKind::Amt));
    v.push(d("Echo Wow", 0.25, PKind::Amt));
    v.push(d("Echo Drive", 0.3, PKind::Amt));
    v.push(d("Echo Heads", pk(ECHO_HEADS, 3), PKind::Pick(ECHO_HEADS)));
    v.push(d("Mod Type", 0.0, PKind::Pick(MOD_TYPES)));
    v.push(d("Mod Rate", norm_of(PKind::Exp(0.05, 8.0, "Hz"), 0.6), PKind::Exp(0.05, 8.0, "Hz")));
    v.push(d("Mod Depth", 0.5, PKind::Amt));
    v.push(d("Mod Mix", 0.4, PKind::Amt));
    v.push(d("Mod Feedback", 0.3, PKind::Amt));
    v.push(d("Reverb Mix", 0.0, PKind::Amt));
    v.push(d("Reverb Size", 0.6, PKind::Amt));
    v.push(d("Reverb Damp", 0.5, PKind::Amt));
    v.push(d("Pump Source", 0.0, PKind::Pick(PUMP_SRC)));
    v.push(d("Pump Depth", 0.6, PKind::Amt));
    v.push(d("Pump Release", norm_of(PKind::Exp(0.06, 0.8, "s"), 0.25), PKind::Exp(0.06, 0.8, "s")));
    v.push(d("Pump Rate", 0.0, PKind::Pick(PUMP_DIV)));
    v.push(d("Pump Curve", 0.5, PKind::Amt));
    v.push(d("Sweep", 0.5, PKind::Bi));
    v.push(d("Sweep Res", 0.2, PKind::Amt));
    v.push(d("Limiter", 0.3, PKind::Amt));
    v.push(d("Voice In", 0.0, PKind::Amt));
    v.push(d("Scene", 0.0, PKind::Pick(&["1", "2", "3", "4", "5", "6", "7", "8"])));
    v.push(d("Morph", 0.0, PKind::Pick(MORPH_T)));
    for i in 0..16 {
        let n = [36, 36, 48, 36, 39, 36, 48, 43][i % 8];
        v.push(d(format!("Seq {} Note", i + 1), norm_of(PKind::Note(0, 127), n as f32), PKind::Note(0, 127)));
    }
    for i in 0..16 {
        v.push(d(format!("Seq {} Flags", i + 1), flags_default(i), PKind::Bits(63)));
    }
    let lane_names = ["Kick", "Snare", "Clap", "CHat", "OHat", "Tom", "Perc", "Rim"];
    for (i, n) in lane_names.iter().enumerate() {
        let mask: u32 = match i {
            0 => 0x1111,
            1 => 0x1010,
            3 => 0x5555,
            _ => 0,
        };
        v.push(d(format!("Drum {n}"), mask as f32 / 65535.0, PKind::Bits(65535)));
    }
    v.push(d("Drum Accent", 0.0, PKind::Bits(65535)));
    for (base, tag) in [(PANEL_A, "A"), (PANEL_B, "B")] {
        let m = if base == PANEL_A { 0 } else { 1 };
        for s in 0..NP {
            let def = MODELS[m].spec.get(s).map(|p| norm_of(p.kind, p.def)).unwrap_or(0.0);
            v.push(d(format!("{tag} P{:02}", s + 1), def, PKind::Amt));
        }
    }
    debug_assert_eq!(v.len(), N_PARAMS);
    v
}

/// Index of panel slot `slot` of layer `layer`.
pub const fn panel(layer: usize, slot: usize) -> usize {
    (if layer == 0 { PANEL_A } else { PANEL_B }) + slot
}

/// The kind of control `i` when the layers hold models `m` (A, B); panel slots follow their model.
pub fn kind_of(i: usize, m: [usize; 2]) -> PKind {
    if i >= PANEL_A {
        let (layer, slot) = if i >= PANEL_B { (1, i - PANEL_B) } else { (0, i - PANEL_A) };
        return MODELS[m[layer].min(N_MODELS - 1)].spec.get(slot).map(|p| p.kind).unwrap_or(PKind::Amt);
    }
    defs()[i].kind
}

/// The label the player sees for control `i`.
pub fn label_of(i: usize, m: [usize; 2], engine: [usize; 2]) -> String {
    if i >= PANEL_A {
        let (layer, slot) = if i >= PANEL_B { (1, i - PANEL_B) } else { (0, i - PANEL_A) };
        let tag = if layer == 0 { "A" } else { "B" };
        return match MODELS[m[layer].min(N_MODELS - 1)].spec.get(slot) {
            Some(p) => {
                let name = p.alt.get(engine[layer]).copied().unwrap_or(p.label);
                format!("{tag} {name}")
            }
            None => format!("{tag} --"),
        };
    }
    defs()[i].label.clone()
}

pub fn used(i: usize, m: [usize; 2]) -> bool {
    if i >= PANEL_A {
        let (layer, slot) = if i >= PANEL_B { (1, i - PANEL_B) } else { (0, i - PANEL_A) };
        return slot < MODELS[m[layer].min(N_MODELS - 1)].spec.len();
    }
    true
}

pub fn pick_of(len: usize, n: f32) -> usize {
    ((n.clamp(0.0, 1.0) * (len.max(1) - 1) as f32).round() as usize).min(len.saturating_sub(1))
}

pub fn pick_norm(len: usize, i: usize) -> f32 {
    if len < 2 { 0.0 } else { i.min(len - 1) as f32 / (len - 1) as f32 }
}

/// The position as the unit the DSP uses.
pub fn real_k(kind: PKind, n: f32) -> f32 {
    let n = n.clamp(0.0, 1.0);
    match kind {
        PKind::Amt => n,
        PKind::Bi => n * 2.0 - 1.0,
        PKind::Pick(l) => pick_of(l.len(), n) as f32,
        PKind::Exp(lo, hi, _) | PKind::Time(lo, hi) => lo * (hi / lo).powf(n),
        PKind::Lin(lo, hi, _) => lo + (hi - lo) * n,
        PKind::Note(lo, hi) => lo as f32 + (n * (hi - lo) as f32).round(),
        PKind::Whole(lo, hi) => lo as f32 + (n * (hi - lo) as f32).round(),
        PKind::Bits(m) => (n * m as f32).round(),
    }
}

/// Real value of global control `i` (panel slots go through `real_k` with their model's kind).
pub fn real(i: usize, n: f32) -> f32 {
    real_k(defs()[i].kind, n)
}

/// Real value of slot `slot` of a model's panel from the layer's `NP` positions.
#[inline]
pub fn rs(model: usize, n: &[f32], slot: usize) -> f32 {
    match MODELS[model].spec.get(slot) {
        Some(p) => real_k(p.kind, n[slot]),
        None => 0.0,
    }
}

/// Number of distinct positions of a stepped control; 0 for a continuous one.
pub fn steps_k(kind: PKind) -> usize {
    match kind {
        PKind::Pick(l) => l.len(),
        PKind::Note(lo, hi) => (hi - lo) as usize + 1,
        PKind::Whole(lo, hi) => (hi - lo) as usize + 1,
        _ => 0,
    }
}

pub fn note_name(n: u8) -> String {
    const N: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    format!("{}{}", N[n as usize % 12], n as i32 / 12 - 1)
}

fn time_text(s: f32) -> String {
    if s < 1.0 { format!("{:.0} ms", s * 1000.0) } else { format!("{s:.2} s") }
}

/// The value as the player reads it.
pub fn show_k(kind: PKind, n: f32) -> String {
    let r = real_k(kind, n);
    match kind {
        PKind::Amt => format!("{:.0}%", r * 100.0),
        PKind::Bi => format!("{:+.0}%", r * 100.0),
        PKind::Pick(l) => l[pick_of(l.len(), n)].to_string(),
        PKind::Exp(_, _, "Hz") => {
            if r >= 1000.0 { format!("{:.2} kHz", r / 1000.0) } else { format!("{r:.1} Hz") }
        }
        PKind::Exp(_, _, "s") => time_text(r),
        PKind::Exp(_, _, u) => format!("{r:.2} {u}"),
        PKind::Lin(_, _, "ct") => format!("{r:+.0} ct"),
        PKind::Lin(_, _, "st") => format!("{r:+.1} st"),
        PKind::Lin(_, _, u) => format!("{r:.0}{u}"),
        PKind::Time(..) => time_text(r),
        PKind::Note(..) => note_name(r as u8),
        PKind::Whole(..) => format!("{}", r as i32),
        PKind::Bits(_) => format!("{}", r as u32),
    }
}

pub fn show(i: usize, n: f32, m: [usize; 2]) -> String {
    show_k(kind_of(i, m), n)
}

/// Shorter text for a tight spot.
pub fn short_k(kind: PKind, n: f32) -> String {
    let r = real_k(kind, n);
    match kind {
        PKind::Amt => format!("{:.0}", r * 100.0),
        PKind::Bi => format!("{:+.0}", r * 100.0),
        PKind::Pick(l) => l[pick_of(l.len(), n)].to_string(),
        PKind::Exp(_, _, "Hz") => {
            if r >= 1000.0 { format!("{:.1}k", r / 1000.0) } else { format!("{r:.0}") }
        }
        PKind::Exp(_, _, "s") | PKind::Time(..) => {
            if r < 1.0 { format!("{:.0}m", r * 1000.0) } else { format!("{r:.1}s") }
        }
        PKind::Exp(_, _, _) => format!("{r:.2}"),
        PKind::Lin(_, _, "ct") => format!("{r:+.0}"),
        PKind::Lin(_, _, "st") => format!("{r:+.1}"),
        PKind::Lin(_, _, _) => format!("{r:.0}"),
        PKind::Note(..) => note_name(r as u8),
        PKind::Whole(..) => format!("{}", r as i32),
        PKind::Bits(_) => format!("{}", r as u32),
    }
}

/// True for a control that morphing between scenes switches at the half-way point instead of gliding.
pub fn discrete(i: usize, m: [usize; 2]) -> bool {
    if (PAT_NOTE..PANEL_A).contains(&i) || i == G_MODEL_A || i == G_MODEL_B {
        return true;
    }
    matches!(kind_of(i, m), PKind::Pick(_) | PKind::Whole(..) | PKind::Bits(_) | PKind::Note(..))
}

/// The default position of panel slot `slot` for a model.
pub fn panel_default(model: usize, slot: usize) -> f32 {
    MODELS[model.min(N_MODELS - 1)].spec.get(slot).map(|p| norm_of(p.kind, p.def)).unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_has_unique_labels_and_sane_defaults() {
        assert_eq!(defs().len(), N_PARAMS);
        let mut labels: Vec<&str> = defs().iter().map(|d| d.label.as_str()).collect();
        labels.sort();
        labels.dedup();
        assert_eq!(labels.len(), N_PARAMS, "labels are unique");
        for dd in defs() {
            assert!((0.0..=1.0).contains(&dd.def), "{}: {}", dd.label, dd.def);
        }
    }

    #[test]
    fn every_model_fits_the_panel_and_has_unique_labels() {
        for (m, info) in MODELS.iter().enumerate() {
            assert!(info.spec.len() <= NP, "{}: {} slots", info.name, info.spec.len());
            assert!(info.spec.len() >= 12, "{}: only {} slots", info.name, info.spec.len());
            let mut l: Vec<&str> = info.spec.iter().map(|p| p.label).collect();
            l.sort();
            l.dedup();
            assert_eq!(l.len(), info.spec.len(), "{}: labels unique", info.name);
            assert!(info.cutoff < info.spec.len() && info.reso < info.spec.len() && info.env < info.spec.len(), "{}", info.name);
            for p in info.spec {
                let n = norm_of(p.kind, p.def);
                assert!((0.0..=1.0).contains(&n), "{} {}", info.name, p.label);
                let back = real_k(p.kind, n);
                let tol = match p.kind {
                    PKind::Exp(lo, hi, _) | PKind::Time(lo, hi) => (hi - lo) * 0.02 + lo,
                    _ => 0.05 + (p.def.abs() * 0.01),
                };
                assert!((back - p.def).abs() <= tol, "{} {}: default {} reads back {}", info.name, p.label, p.def, back);
            }
            assert_eq!(MODEL_NAMES[m], info.name);
        }
    }

    #[test]
    fn positions_map_to_the_units_they_claim() {
        assert!((real(T_TIME, 0.0) - 0.03).abs() < 1e-4);
        assert!((real(T_TIME, 1.0) - 1.2).abs() < 1e-3);
        assert_eq!(real(S_LEN, 1.0), 16.0);
        assert_eq!(real(S_TRANS, 0.5), 0.0);
        assert_eq!(show(G_SPLIT, defs()[G_SPLIT].def, [0, 1]), "C4");
        assert_eq!(real(DR_LANE, 0x1111 as f32 / 65535.0) as u32, 0x1111);
        assert_eq!(PANEL_B + NP, N_PARAMS);
    }
}
