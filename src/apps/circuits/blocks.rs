//! The block library (milestone M2): small models of real circuits. Each block owns a short list of `Part`s (drawn from
//! the unit's SERIAL, worn by AGE, moved by TEMP) and turns them into coefficients at control rate (`update`); the
//! audio loop (`process`) only uses those numbers. Errors enter as part values and leave as their physical consequence;
//! there is no "detune" knob inside a block.
//!
//! Signals are volts: audio is +-5 V peak, pitch is 1 V per octave (0 V = C4), gates and envelopes are 0 to 10 V.
//! Nothing here allocates after construction (blocks are built, cloned per voice and boxed off the audio thread).
use super::model::expconv::{ExpConv, Rises};
use super::model::part::vt;
use super::model::{Env, Grade, Part, PartKind, Wear};

pub const CHUNK: usize = 32;
pub const MAXI: usize = 4;
pub const MAXO: usize = 3;
pub const MAXK: usize = 6;
pub type Buf = [f32; CHUNK];

/// The pair's self-heating at steady state (the oscillators are calibrated warm, see M1).
pub const RISE_CAL_K: f32 = 6.0;
const C4_HZ: f32 = 261.625_56;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Keys,
    CoreSaw,
    Sine,
    Ladder4,
    VcaOta,
    VcaLin,
    Adsr,
    MixOpamp,
    Out,
    CorePulse,
    Noise,
    Svf,
    Ad,
    LfoTri,
    TwinCore,
    Sub,
    Ring,
    Wavefold,
    Ota2,
    Diode4,
    Sallen,
    Phaser6,
    VcaExp,
    Balanced,
    Drive,
    Slew,
    LfoSq,
    Sh,
    CvMix,
    Attenuvert,
    Quantise,
    Crossfade,
    Pan,
    DelayBbd,
    ChorusBbd,
    Flange,
    TriCore,
    DcoRamp,
    ThruZero,
    DivideDown,
    Subharm,
    LpGate,
    MultiIn,
    CmosSvf,
    PoleMix,
    Formant,
    FuncGen,
    EnvFollow,
    Metal6,
    KickT,
    Snare2T,
    HiHat,
    Clap4,
    Spring,
    TapeEcho,
    Ensemble,
    FreqShift,
    OptoComp,
    Seq8,
    Clock,
    ShiftReg,
    Comparator,
    Logic,
    RandVolt,
    Accent,
    Proximity,
    NoiseLfsr,
    ChaosReg,
    PhaseLock,
    KickVco,
    TomT,
    Cowbell2,
    SweepDrum,
    Grit12,
    FixedBank,
    Vocoder10,
    ResEq,
    LadderHp,
    HpfRes,
    TwinPeak,
    Animator,
    Rectifier,
    SineShape,
    FuzzGe,
    Triode,
    Iron,
    MixDiscrete,
    SwingVca,
    FetLimit,
    Vibe4,
    Rotary,
    Spread,
    Trapezoid,
    Quadrature,
    GateDelay,
    ClockDiv,
    SeqSwitch,
    MinMax,
    Ribbon,
    Pressure,
    TouchPlate,
    /// a BENCH board wrapped as a block; not in `KINDS`
    Board,
}
/// The library in the order the ADD sheet shows it: sources, filters, amplifiers, control, mixing, effects, output.
pub const KINDS: [Kind; 101] = [
    Kind::Keys,
    Kind::CoreSaw,
    Kind::CorePulse,
    Kind::TwinCore,
    Kind::Sine,
    Kind::Sub,
    Kind::Noise,
    Kind::NoiseLfsr,
    Kind::ChaosReg,
    Kind::PhaseLock,
    Kind::Ring,
    Kind::Wavefold,
    Kind::TriCore,
    Kind::DcoRamp,
    Kind::ThruZero,
    Kind::DivideDown,
    Kind::Subharm,
    Kind::Metal6,
    Kind::KickT,
    Kind::Snare2T,
    Kind::HiHat,
    Kind::Clap4,
    Kind::KickVco,
    Kind::TomT,
    Kind::Cowbell2,
    Kind::SweepDrum,
    Kind::Ladder4,
    Kind::Svf,
    Kind::Ota2,
    Kind::Diode4,
    Kind::Sallen,
    Kind::Phaser6,
    Kind::LpGate,
    Kind::MultiIn,
    Kind::CmosSvf,
    Kind::PoleMix,
    Kind::Formant,
    Kind::Grit12,
    Kind::FixedBank,
    Kind::Vocoder10,
    Kind::ResEq,
    Kind::LadderHp,
    Kind::HpfRes,
    Kind::TwinPeak,
    Kind::VcaOta,
    Kind::VcaExp,
    Kind::VcaLin,
    Kind::Balanced,
    Kind::MixDiscrete,
    Kind::SwingVca,
    Kind::FetLimit,
    Kind::Drive,
    Kind::Animator,
    Kind::Rectifier,
    Kind::SineShape,
    Kind::FuzzGe,
    Kind::Triode,
    Kind::Iron,
    Kind::Adsr,
    Kind::Ad,
    Kind::Slew,
    Kind::LfoTri,
    Kind::LfoSq,
    Kind::FuncGen,
    Kind::EnvFollow,
    Kind::Sh,
    Kind::CvMix,
    Kind::Attenuvert,
    Kind::Quantise,
    Kind::Seq8,
    Kind::Clock,
    Kind::ShiftReg,
    Kind::Comparator,
    Kind::Logic,
    Kind::RandVolt,
    Kind::Accent,
    Kind::Proximity,
    Kind::Trapezoid,
    Kind::Quadrature,
    Kind::GateDelay,
    Kind::ClockDiv,
    Kind::SeqSwitch,
    Kind::MinMax,
    Kind::Ribbon,
    Kind::Pressure,
    Kind::TouchPlate,
    Kind::MixOpamp,
    Kind::Crossfade,
    Kind::Pan,
    Kind::ChorusBbd,
    Kind::DelayBbd,
    Kind::Flange,
    Kind::Spring,
    Kind::TapeEcho,
    Kind::Ensemble,
    Kind::FreqShift,
    Kind::OptoComp,
    Kind::Vibe4,
    Kind::Rotary,
    Kind::Spread,
    Kind::Out,
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Class {
    Audio,
    Cv,
    Gate,
}
/// What an unpatched input is connected to by default (drawn as a dotted cable): the first KEYS block.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Normal {
    None,
    Pitch,
    Gate,
}
pub struct Jack {
    pub name: &'static str,
    pub class: Class,
    /// volts when nothing is patched; NaN means "a copy of input 0" (the right channel of OUT)
    pub def: f32,
    pub normal: Normal,
}
pub(super) const fn jk(name: &'static str, class: Class, def: f32, normal: Normal) -> Jack {
    Jack { name, class, def, normal }
}
pub struct Spec {
    pub kind: Kind,
    pub name: &'static str,
    pub ins: &'static [Jack],
    pub outs: &'static [Jack],
    /// knob labels and defaults (0..1)
    pub knobs: &'static [(&'static str, f32)],
    pub parts: &'static [&'static str],
    /// cost in platform units (one plain oscillator voice-sample = 1)
    pub cost: f32,
    /// one instance for the whole patch (LFO, OUT) instead of one per voice
    pub global: bool,
    /// unit of the parts-list contribution
    pub err_unit: &'static str,
}

static KEYS: Spec = Spec {
    kind: Kind::Keys,
    name: "KEYS",
    ins: &[],
    outs: &[jk("PITCH", Class::Cv, 0.0, Normal::None), jk("GATE", Class::Gate, 0.0, Normal::None), jk("VEL", Class::Cv, 0.0, Normal::None)],
    knobs: &[],
    parts: &[],
    cost: 0.1,
    global: false,
    err_unit: "",
};
static CORE_SAW: Spec = Spec {
    kind: Kind::CoreSaw,
    name: "CORE SAW",
    ins: &[jk("PITCH", Class::Cv, 0.0, Normal::Pitch), jk("FM", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("SAW", Class::Audio, 0.0, Normal::None), jk("TRI", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Coarse", 0.5), ("Fine", 0.5), ("FM", 0.0)],
    parts: &["Q1", "Q2", "TEMPCO R", "SCALE R", "TIMING C", "COMPARATOR"],
    cost: 2.5,
    global: false,
    err_unit: "CENTS",
};
static SINE: Spec = Spec {
    kind: Kind::Sine,
    name: "SINE",
    ins: &[jk("PITCH", Class::Cv, 0.0, Normal::Pitch), jk("FM", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("SINE", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Coarse", 0.5), ("Fine", 0.5), ("FM", 0.0)],
    parts: &["Q1", "Q2", "TEMPCO R", "SCALE R", "TIMING C", "COMPARATOR", "D1", "D2"],
    cost: 2.0,
    global: false,
    err_unit: "CENTS",
};
static LADDER4: Spec = Spec {
    kind: Kind::Ladder4,
    name: "LADDER-4",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None), jk("CUTOFF", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("LP", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Cutoff", 0.6), ("Res", 0.0), ("CV", 0.5)],
    parts: &["C1", "C2", "C3", "C4", "Q BIAS", "R FEEDBACK"],
    cost: 4.0,
    global: false,
    err_unit: "CENTS",
};
static VCA_OTA: Spec = Spec {
    kind: Kind::VcaOta,
    name: "VCA-OTA",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None), jk("CV", Class::Cv, 10.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Gain", 1.0)],
    parts: &["OTA", "R CV"],
    cost: 0.5,
    global: false,
    err_unit: "BLEED PPM",
};
static VCA_LIN: Spec = Spec {
    kind: Kind::VcaLin,
    name: "VCA-LIN",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None), jk("CV", Class::Cv, 10.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Gain", 1.0)],
    parts: &["OP-AMP", "R GAIN"],
    cost: 0.4,
    global: false,
    err_unit: "GAIN PCT",
};
static ADSR: Spec = Spec {
    kind: Kind::Adsr,
    name: "ADSR",
    ins: &[jk("GATE", Class::Gate, 0.0, Normal::Gate)],
    outs: &[jk("ENV", Class::Cv, 0.0, Normal::None)],
    knobs: &[("Attack", 0.1), ("Decay", 0.4), ("Sustain", 0.7), ("Release", 0.35)],
    parts: &["TIMING C", "POT A", "POT D", "POT R"],
    cost: 0.3,
    global: false,
    err_unit: "TOP SHORT PCT",
};
static MIX_OPAMP: Spec = Spec {
    kind: Kind::MixOpamp,
    name: "MIX-OPAMP",
    ins: &[jk("A", Class::Audio, 0.0, Normal::None), jk("B", Class::Audio, 0.0, Normal::None), jk("C", Class::Audio, 0.0, Normal::None), jk("D", Class::Audio, 0.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None)],
    knobs: &[("A", 0.75), ("B", 0.75), ("C", 0.0), ("D", 0.0)],
    parts: &["R FEEDBACK", "POT A", "POT B", "POT C", "POT D", "OP-AMP"],
    cost: 0.5,
    global: false,
    err_unit: "GAIN PCT",
};
static OUT: Spec = Spec {
    kind: Kind::Out,
    name: "OUT",
    ins: &[jk("L", Class::Audio, 0.0, Normal::None), jk("R", Class::Audio, f32::NAN, Normal::None)],
    outs: &[],
    knobs: &[("Level", 0.25)],
    parts: &["OP-AMP"],
    cost: 0.2,
    global: true,
    err_unit: "",
};


static CORE_PULSE: Spec = Spec {
    kind: Kind::CorePulse,
    name: "CORE PULSE",
    ins: &[jk("PITCH", Class::Cv, 0.0, Normal::Pitch), jk("FM", Class::Cv, 0.0, Normal::None), jk("PWM", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("PULSE", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Coarse", 0.5), ("Fine", 0.5), ("FM", 0.0), ("Width", 0.5), ("PWM", 0.0)],
    parts: &["Q1", "Q2", "TEMPCO R", "SCALE R", "TIMING C", "COMPARATOR"],
    cost: 2.5,
    global: false,
    err_unit: "CENTS",
};
static NOISE: Spec = Spec {
    kind: Kind::Noise,
    name: "NOISE",
    ins: &[],
    outs: &[jk("WHITE", Class::Audio, 0.0, Normal::None), jk("PINK", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Level", 0.5)],
    parts: &["JUNCTION", "R LOAD"],
    cost: 0.8,
    global: false,
    err_unit: "LEVEL PCT",
};
static SVF: Spec = Spec {
    kind: Kind::Svf,
    name: "SVF",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None), jk("CUTOFF", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("LP", Class::Audio, 0.0, Normal::None), jk("BP", Class::Audio, 0.0, Normal::None), jk("HP", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Cutoff", 0.6), ("Res", 0.2), ("CV", 0.5)],
    parts: &["C1", "C2", "R Q", "Q BIAS"],
    cost: 1.5,
    global: false,
    err_unit: "CENTS",
};
static AD: Spec = Spec {
    kind: Kind::Ad,
    name: "AD",
    ins: &[jk("TRIG", Class::Gate, 0.0, Normal::Gate)],
    outs: &[jk("ENV", Class::Cv, 0.0, Normal::None)],
    knobs: &[("Attack", 0.1), ("Decay", 0.4)],
    parts: &["TIMING C", "POT A", "POT D"],
    cost: 0.3,
    global: false,
    err_unit: "TOP SHORT PCT",
};
static LFO_TRI: Spec = Spec {
    kind: Kind::LfoTri,
    name: "LFO-TRI",
    ins: &[jk("RATE", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("TRI", Class::Cv, 0.0, Normal::None), jk("SQR", Class::Cv, 0.0, Normal::None)],
    knobs: &[("Rate", 0.4), ("Depth", 0.5)],
    parts: &["TIMING C", "R RATE"],
    cost: 0.5,
    global: true,
    err_unit: "RATE PCT",
};

static TWIN_CORE: Spec = Spec {
    kind: Kind::TwinCore,
    name: "TWIN CORE",
    ins: &[jk("PITCH", Class::Cv, 0.0, Normal::Pitch), jk("FM", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("A", Class::Audio, 0.0, Normal::None), jk("B", Class::Audio, 0.0, Normal::None), jk("MIX", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Coarse", 0.5), ("Fine", 0.5), ("FM", 0.0), ("Detune", 0.56), ("Sync", 0.0), ("Mix", 0.5)],
    parts: &["A Q1", "A Q2", "A TEMPCO", "A CAP", "B Q1", "B Q2", "B TEMPCO", "B CAP"],
    cost: 5.0,
    global: false,
    err_unit: "CENTS",
};
static TRI_CORE: Spec = Spec {
    kind: Kind::TriCore,
    name: "TRI CORE",
    ins: &[jk("PITCH", Class::Cv, 0.0, Normal::Pitch), jk("LIN FM", Class::Audio, 0.0, Normal::None), jk("SYNC", Class::Gate, 0.0, Normal::None)],
    outs: &[jk("TRI", Class::Audio, 0.0, Normal::None), jk("SINE", Class::Audio, 0.0, Normal::None), jk("SQR", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Tune", 0.5), ("FM Amt", 0.0), ("Shape", 0.5)],
    parts: &["TIMING C", "COMPARATOR", "R THRESH +", "R THRESH -", "TEMPCO R", "SHAPE TRIM"],
    cost: 1.6,
    global: false,
    err_unit: "THRESH %",
};
static DCO_RAMP: Spec = Spec {
    kind: Kind::DcoRamp,
    name: "DCO RAMP",
    ins: &[jk("NOTE", Class::Cv, 0.0, Normal::Pitch), jk("PWM", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("SAW", Class::Audio, 0.0, Normal::None), jk("PULSE", Class::Audio, 0.0, Normal::None), jk("SUB", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Range", 0.5), ("PW", 0.5), ("Sub Level", 0.5)],
    parts: &["RAMP C", "R RANGE", "Q RESET", "R LADDER"],
    cost: 1.2,
    global: false,
    err_unit: "LEVEL DB",
};
static THRU_ZERO: Spec = Spec {
    kind: Kind::ThruZero,
    name: "THRU-ZERO",
    ins: &[jk("PITCH", Class::Cv, 0.0, Normal::Pitch), jk("TZ FM", Class::Audio, 0.0, Normal::None), jk("INDEX", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("TRI", Class::Audio, 0.0, Normal::None), jk("SINE", Class::Audio, 0.0, Normal::None), jk("SQR", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Tune", 0.5), ("Index", 0.0), ("Bias", 0.5)],
    parts: &["TIMING C", "BIAS OP-AMP", "BIAS TRIM", "Q MIRROR", "TEMPCO R"],
    cost: 1.8,
    global: false,
    err_unit: "BIAS %",
};
static DIVIDE_DOWN: Spec = Spec {
    kind: Kind::DivideDown,
    name: "DIVIDEDOWN",
    ins: &[jk("KEY", Class::Cv, 0.0, Normal::Pitch), jk("VIBRATO", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("NOTE", Class::Audio, 0.0, Normal::None), jk("OCTS", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Master Tune", 0.5), ("Pulse Shape", 0.0), ("Vibrato", 0.0)],
    parts: &["MASTER C", "MASTER R", "SUPPLY C"],
    cost: 2.2,
    global: false,
    err_unit: "CENTS",
};
static SUBHARM: Spec = Spec {
    kind: Kind::Subharm,
    name: "SUBHARM",
    ins: &[jk("MASTER", Class::Audio, 0.0, Normal::None), jk("SELECT", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("MIX", Class::Audio, 0.0, Normal::None), jk("DIV A", Class::Audio, 0.0, Normal::None), jk("DIV B", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Div A", 1.0 / 23.0), ("Div B", 2.0 / 23.0), ("Div C", 3.0 / 23.0), ("Div D", 5.0 / 23.0), ("Mix", 0.5)],
    parts: &["COMPARATOR", "R THRESH", "SAW C 1", "SAW C 2"],
    cost: 0.8,
    global: false,
    err_unit: "THRESH MV",
};
static LP_GATE: Spec = Spec {
    kind: Kind::LpGate,
    name: "LP GATE",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None), jk("LEVEL", Class::Cv, 0.0, Normal::None), jk("STRIKE", Class::Gate, 0.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Level", 0.0), ("Mode", 1.0), ("Res", 0.0)],
    parts: &["LAMP", "CELL", "C1", "C2", "R FEEDBACK"],
    cost: 1.0,
    global: false,
    err_unit: "DECAY MS",
};
static MULTI_IN: Spec = Spec {
    kind: Kind::MultiIn,
    name: "MULTI-IN12",
    ins: &[jk("LP IN", Class::Audio, 0.0, Normal::None), jk("BP IN", Class::Audio, 0.0, Normal::None), jk("HP IN", Class::Audio, 0.0, Normal::None), jk("CUTOFF", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Cutoff", 0.6), ("Res", 0.0), ("Feedback", 0.0)],
    parts: &["D STRING 1", "D STRING 2", "C1", "C2", "R GAIN"],
    cost: 2.0,
    global: false,
    err_unit: "FEED DB",
};
static CMOS_SVF: Spec = Spec {
    kind: Kind::CmosSvf,
    name: "CMOS-SVF",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None), jk("CUTOFF", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("LP", Class::Audio, 0.0, Normal::None), jk("BP", Class::Audio, 0.0, Normal::None), jk("HP", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Cutoff", 0.6), ("Res", 0.0), ("Drive", 0.5)],
    parts: &["INVERTER", "OTA 1", "OTA 2", "C1", "C2"],
    cost: 4.0,
    global: false,
    err_unit: "BIAS MV",
};
static POLE_MIX: Spec = Spec {
    kind: Kind::PoleMix,
    name: "POLE-MIX",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None), jk("CUTOFF", Class::Cv, 0.0, Normal::None), jk("RES", Class::Cv, 0.0, Normal::None), jk("KEY", Class::Cv, 0.0, Normal::Pitch)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Cutoff", 0.6), ("Res", 0.0), ("Mode", 0.0), ("Key Track", 0.0)],
    parts: &["OTA A", "OTA B", "C POLES", "R MIX 1", "R MIX 2", "R MIX 3", "TEMPCO R"],
    cost: 2.0,
    global: false,
    err_unit: "LEAK PCT",
};
static FORMANT: Spec = Spec {
    kind: Kind::Formant,
    name: "FORMANT-3",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None), jk("F1", Class::Cv, 0.0, Normal::None), jk("F2", Class::Cv, 0.0, Normal::None), jk("MORPH", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Vowel", 0.5), ("Spread", 0.5), ("Q", 0.5), ("Drive", 0.25)],
    parts: &["C F1", "C F2", "C F3", "POT VOWEL", "OP-AMP"],
    cost: 1.5,
    global: false,
    err_unit: "CENTS",
};
static FUNC_GEN: Spec = Spec {
    kind: Kind::FuncGen,
    name: "FUNC GEN",
    ins: &[jk("IN", Class::Cv, 0.0, Normal::None), jk("TRIG", Class::Gate, 0.0, Normal::Gate), jk("RISE", Class::Cv, 0.0, Normal::None), jk("FALL", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("OUT", Class::Cv, 0.0, Normal::None), jk("END", Class::Gate, 0.0, Normal::None)],
    knobs: &[("Rise", 0.2), ("Fall", 0.5), ("Curve", 0.5), ("Cycle", 0.0)],
    parts: &["TIMING C", "Q RISE", "Q FALL", "COMPARATOR"],
    cost: 0.4,
    global: false,
    err_unit: "RATE PCT",
};
static ENV_FOLLOW: Spec = Spec {
    kind: Kind::EnvFollow,
    name: "ENV FOLLOW",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None)],
    outs: &[jk("ENV", Class::Cv, 0.0, Normal::None), jk("GATE", Class::Gate, 0.0, Normal::None)],
    knobs: &[("Gain", 0.5), ("Attack", 0.5), ("Release", 0.35), ("Threshold", 0.1)],
    parts: &["D1", "D2", "OP-AMP", "HOLD C"],
    cost: 0.3,
    global: false,
    err_unit: "DEAD MV",
};
static METAL6: Spec = Spec {
    kind: Kind::Metal6,
    name: "METAL-6",
    ins: &[jk("SPREAD", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("LOW", Class::Audio, 0.0, Normal::None), jk("HIGH", Class::Audio, 0.0, Normal::None), jk("RAW", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Spread", 0.5), ("Tune", 0.5), ("Q", 0.5)],
    parts: &["R OSC 1", "R OSC 2", "R OSC 3", "R OSC 4", "R OSC 5", "R OSC 6", "C BAND LO", "C BAND HI"],
    cost: 1.6,
    global: true,
    err_unit: "PITCH PCT",
};
static KICK_T: Spec = Spec {
    kind: Kind::KickT,
    name: "KICK-T",
    ins: &[jk("TRIG", Class::Gate, 0.0, Normal::Gate), jk("ACCENT", Class::Cv, 5.0, Normal::None), jk("PITCH", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Tone", 0.5), ("Decay", 0.5), ("Tune", 0.5)],
    parts: &["C1", "C2", "R FEEDBACK", "Q TRIG"],
    cost: 0.4,
    global: true,
    err_unit: "CENTS",
};
static SNARE_2T: Spec = Spec {
    kind: Kind::Snare2T,
    name: "SNARE-2T",
    ins: &[jk("TRIG", Class::Gate, 0.0, Normal::Gate), jk("ACCENT", Class::Cv, 5.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Tone", 0.5), ("Snappy", 0.6), ("Tune", 0.5)],
    parts: &["C LOW", "C HIGH", "Q NOISE", "C HP", "VCA"],
    cost: 0.6,
    global: true,
    err_unit: "CENTS",
};
static HI_HAT: Spec = Spec {
    kind: Kind::HiHat,
    name: "HI-HAT",
    ins: &[jk("METAL", Class::Audio, 0.0, Normal::None), jk("CLOSED", Class::Gate, 0.0, Normal::Gate), jk("OPEN", Class::Gate, 0.0, Normal::None), jk("ACCENT", Class::Cv, 5.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Decay", 0.5), ("Tone", 0.6), ("Choke", 1.0)],
    parts: &["ENV C", "Q VCA", "C HP"],
    cost: 0.3,
    global: true,
    err_unit: "DECAY MS",
};
static CLAP_4: Spec = Spec {
    kind: Kind::Clap4,
    name: "CLAP-4",
    ins: &[jk("TRIG", Class::Gate, 0.0, Normal::Gate), jk("ACCENT", Class::Cv, 5.0, Normal::None), jk("NOISE", Class::Audio, -100.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Spread", 0.5), ("Tail", 0.5), ("Tone", 0.5)],
    parts: &["C TIMING", "R TIMING", "C BAND 1", "C BAND 2", "Q NOISE"],
    cost: 0.5,
    global: true,
    err_unit: "GAP MS",
};
static SPRING: Spec = Spec {
    kind: Kind::Spring,
    name: "SPRING",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None), jk("MIX", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Drive", 0.5), ("Decay", 0.5), ("Tone", 0.5), ("Mix", 0.35)],
    parts: &["DRIVER", "COIL", "SPRING A", "SPRING B", "RECOVERY"],
    cost: 9.0,
    global: true,
    err_unit: "GAP MS",
};
static TAPE_ECHO: Spec = Spec {
    kind: Kind::TapeEcho,
    name: "TAPE ECHO",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None), jk("TIME", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None), jk("ECHO", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Time", 0.6), ("Repeats", 0.35), ("Wow", 0.3), ("Drive", 0.33)],
    parts: &["TAPE", "ROLLER", "MOTOR", "HEAD"],
    cost: 2.5,
    global: true,
    err_unit: "TOP HZ",
};
static ENSEMBLE: Spec = Spec {
    kind: Kind::Ensemble,
    name: "ENSEMBLE-3",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None)],
    outs: &[jk("L", Class::Audio, 0.0, Normal::None), jk("R", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Depth", 0.5), ("Slow Rate", 0.5), ("Fast Rate", 0.5), ("Mix", 0.6)],
    parts: &["BBD 1", "BBD 2", "BBD 3", "CLOCK C", "LFO C"],
    cost: 7.0,
    global: true,
    err_unit: "IMAGE DB",
};
static FREQ_SHIFT: Spec = Spec {
    kind: Kind::FreqShift,
    name: "FREQ SHIFT",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None), jk("SHIFT", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("UP", Class::Audio, 0.0, Normal::None), jk("DOWN", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Shift", 0.7), ("Feedback", 0.0), ("Mix", 1.0)],
    parts: &["C A1", "C A2", "C A3", "C A4", "C B1", "C B2", "C B3", "C B4"],
    cost: 2.5,
    global: true,
    err_unit: "WORST C PCT",
};
static OPTO_COMP: Spec = Spec {
    kind: Kind::OptoComp,
    name: "OPTO COMP",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None), jk("SIDE", Class::Audio, f32::NAN, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None), jk("GR", Class::Cv, 0.0, Normal::None)],
    knobs: &[("Peak Red", 0.5), ("Gain", 0.5), ("Ratio", 0.0)],
    parts: &["LAMP", "CELL", "GAIN AMP", "R RATIO"],
    cost: 0.8,
    global: true,
    err_unit: "RELEASE MS",
};
static SEQ8: Spec = Spec {
    kind: Kind::Seq8,
    name: "SEQ-8",
    ins: &[jk("CLOCK", Class::Gate, 0.0, Normal::None), jk("RESET", Class::Gate, 0.0, Normal::None), jk("DIR", Class::Gate, 0.0, Normal::None)],
    outs: &[jk("CV", Class::Cv, 0.0, Normal::None), jk("GATE", Class::Gate, 0.0, Normal::None), jk("STEP1", Class::Gate, 0.0, Normal::None)],
    knobs: &[("Step 1", 0.5), ("Step 2", 0.5), ("Step 3", 0.5), ("Step 4", 0.5), ("Row 2", 0.5), ("Length", 1.0)],
    parts: &["POT 1", "POT 2", "POT 3", "POT 4", "POT ROW 2", "SUM AMP"],
    cost: 0.2,
    global: true,
    err_unit: "WORST MV",
};
static CLOCK: Spec = Spec {
    kind: Kind::Clock,
    name: "CLOCK",
    ins: &[jk("RATE", Class::Cv, 0.0, Normal::None), jk("RUN", Class::Gate, 0.0, Normal::Gate)],
    outs: &[jk("CLOCK", Class::Gate, 0.0, Normal::None), jk("X2", Class::Gate, 0.0, Normal::None), jk("/4", Class::Gate, 0.0, Normal::None)],
    knobs: &[("Tempo", 0.6131), ("Swing", 0.0), ("Width", 0.5)],
    parts: &["TIMING C", "R TEMPO", "COMPARATOR"],
    cost: 0.2,
    global: true,
    err_unit: "TEMPO PCT",
};
static SHIFT_REG: Spec = Spec {
    kind: Kind::ShiftReg,
    name: "SHIFT REG",
    ins: &[jk("IN", Class::Cv, 0.0, Normal::None), jk("CLOCK", Class::Gate, 0.0, Normal::None)],
    outs: &[jk("OUT 1", Class::Cv, 0.0, Normal::None), jk("OUT 2", Class::Cv, 0.0, Normal::None), jk("OUT 3", Class::Cv, 0.0, Normal::None)],
    knobs: &[("Feedback", 0.0), ("Droop", 0.0)],
    parts: &["C HOLD 1", "C HOLD 2", "C HOLD 3", "SWITCH", "BUFFER"],
    cost: 0.2,
    global: true,
    err_unit: "DROOP MV/S",
};
static COMPARATOR: Spec = Spec {
    kind: Kind::Comparator,
    name: "COMPARATOR",
    ins: &[jk("A", Class::Cv, 0.0, Normal::None), jk("B", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("A>B", Class::Gate, 0.0, Normal::None), jk("NOT", Class::Gate, 0.0, Normal::None), jk("WIN", Class::Gate, 0.0, Normal::None)],
    knobs: &[("Threshold", 0.5), ("Hysteresis", 0.05), ("Window", 0.2)],
    parts: &["OP-AMP", "R HYST"],
    cost: 0.2,
    global: false,
    err_unit: "OFFSET MV",
};
static LOGIC: Spec = Spec {
    kind: Kind::Logic,
    name: "LOGIC",
    ins: &[jk("A", Class::Gate, 0.0, Normal::None), jk("B", Class::Gate, 0.0, Normal::None)],
    outs: &[jk("AND", Class::Gate, 0.0, Normal::None), jk("OR", Class::Gate, 0.0, Normal::None), jk("XOR", Class::Gate, 0.0, Normal::None)],
    knobs: &[("Threshold", 0.5), ("Invert", 0.0)],
    parts: &["LOGIC CHIP"],
    cost: 0.1,
    global: true,
    err_unit: "THRESH PCT",
};
static RAND_VOLT: Spec = Spec {
    kind: Kind::RandVolt,
    name: "RAND VOLT",
    ins: &[jk("CLOCK", Class::Gate, 0.0, Normal::None), jk("RATE", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("FLUX", Class::Cv, 0.0, Normal::None), jk("STEP", Class::Cv, 0.0, Normal::None), jk("PULSE", Class::Gate, 0.0, Normal::None)],
    knobs: &[("Rate", 0.5), ("Spread", 1.0), ("Correlation", 0.0)],
    parts: &["Q NOISE", "C HOLD", "BUFFER"],
    cost: 0.4,
    global: true,
    err_unit: "RANGE PCT",
};
static ACCENT: Spec = Spec {
    kind: Kind::Accent,
    name: "ACCENT",
    ins: &[jk("GATE", Class::Gate, 0.0, Normal::Gate), jk("ACCENT", Class::Gate, 0.0, Normal::None), jk("ENV", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("CUT", Class::Cv, 0.0, Normal::None), jk("VCA", Class::Cv, 0.0, Normal::None)],
    knobs: &[("Accent Amt", 0.5), ("Decay", 0.5), ("Res Link", 0.0)],
    parts: &["C ACCENT", "D ACCENT", "POT LEVEL"],
    cost: 0.2,
    global: false,
    err_unit: "MEMORY PCT",
};
static PROXIMITY: Spec = Spec {
    kind: Kind::Proximity,
    name: "PROXIMITY",
    ins: &[],
    outs: &[jk("A", Class::Cv, 0.0, Normal::None), jk("B", Class::Cv, 0.0, Normal::None), jk("NEAR", Class::Gate, 0.0, Normal::None)],
    knobs: &[("Hand A", 0.0), ("Hand B", 0.0), ("Range", 0.75), ("Curve", 0.5), ("Smooth", 0.5)],
    parts: &["C ANTENNA A", "C ANTENNA B", "SMOOTH AMP"],
    cost: 0.2,
    global: true,
    err_unit: "ZERO PCT",
};
static SUB: Spec = Spec {
    kind: Kind::Sub,
    name: "SUB",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None)],
    outs: &[jk("-1", Class::Audio, 0.0, Normal::None), jk("-2", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Level", 0.8)],
    parts: &["COMPARATOR", "R THRESH"],
    cost: 0.4,
    global: false,
    err_unit: "THRESH MV",
};
static RING: Spec = Spec {
    kind: Kind::Ring,
    name: "RING",
    ins: &[jk("X", Class::Audio, 0.0, Normal::None), jk("CARRIER", Class::Audio, 0.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Level", 1.0)],
    parts: &["D1", "D2", "D3", "D4"],
    cost: 0.6,
    global: false,
    err_unit: "LEAK PPM",
};
static WAVEFOLD: Spec = Spec {
    kind: Kind::Wavefold,
    name: "WAVEFOLD",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None), jk("FOLD", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Drive", 0.3), ("Symmetry", 0.5), ("CV", 0.0)],
    parts: &["D1", "D2", "R GAIN", "OP-AMP"],
    cost: 1.5,
    global: false,
    err_unit: "TILT PCT",
};
static OTA2: Spec = Spec {
    kind: Kind::Ota2,
    name: "OTA-2",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None), jk("CUTOFF", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("LP", Class::Audio, 0.0, Normal::None), jk("BP", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Cutoff", 0.6), ("Res", 0.2), ("CV", 0.5)],
    parts: &["OTA 1", "OTA 2", "C1", "C2"],
    cost: 1.5,
    global: false,
    err_unit: "CENTS",
};
static DIODE4: Spec = Spec {
    kind: Kind::Diode4,
    name: "DIODE-4",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None), jk("CUTOFF", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("LP", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Cutoff", 0.6), ("Res", 0.0), ("CV", 0.5)],
    parts: &["C1", "C2", "C3", "C4", "D PAIR 1", "D PAIR 2", "Q BIAS", "R FEEDBACK"],
    cost: 4.0,
    global: false,
    err_unit: "CENTS",
};
static SALLEN: Spec = Spec {
    kind: Kind::Sallen,
    name: "SALLEN",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None), jk("CUTOFF", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("LP", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Cutoff", 0.6), ("CV", 0.5)],
    parts: &["R1", "R2", "C1", "C2", "OP-AMP"],
    cost: 1.2,
    global: false,
    err_unit: "CENTS",
};
static PHASER6: Spec = Spec {
    kind: Kind::Phaser6,
    name: "PHASER-6",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None), jk("SWEEP", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None), jk("WET", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Centre", 0.5), ("Depth", 0.5), ("Feedback", 0.0), ("Mix", 0.5)],
    parts: &["C1", "C2", "C3", "C4", "C5", "C6", "OTA"],
    cost: 2.0,
    global: false,
    err_unit: "CENTS",
};
static VCA_EXP: Spec = Spec {
    kind: Kind::VcaExp,
    name: "VCA-EXP",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None), jk("CV", Class::Cv, 10.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Gain", 1.0)],
    parts: &["Q PAIR", "R SCALE", "OTA"],
    cost: 0.6,
    global: false,
    err_unit: "GAIN DB",
};
static BALANCED: Spec = Spec {
    kind: Kind::Balanced,
    name: "BALANCED",
    ins: &[jk("X", Class::Audio, 0.0, Normal::None), jk("Y", Class::Audio, 5.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Level", 1.0)],
    parts: &["Q PAIR X", "Q PAIR Y", "R LOAD"],
    cost: 0.5,
    global: false,
    err_unit: "FEED PPM",
};
static DRIVE: Spec = Spec {
    kind: Kind::Drive,
    name: "DRIVE",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Drive", 0.3), ("Type", 0.0), ("Level", 0.7)],
    parts: &["D1", "D2", "R GAIN", "OP-AMP"],
    cost: 1.0,
    global: false,
    err_unit: "ASYM PCT",
};
static SLEW: Spec = Spec {
    kind: Kind::Slew,
    name: "SLEW",
    ins: &[jk("IN", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("OUT", Class::Cv, 0.0, Normal::None)],
    knobs: &[("Rise", 0.3), ("Fall", 0.3)],
    parts: &["TIMING C", "POT RISE", "POT FALL"],
    cost: 0.3,
    global: false,
    err_unit: "TIME PCT",
};
static LFO_SQ: Spec = Spec {
    kind: Kind::LfoSq,
    name: "LFO-SQ",
    ins: &[jk("RATE", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("SQR", Class::Cv, 0.0, Normal::None), jk("SAW", Class::Cv, 0.0, Normal::None)],
    knobs: &[("Rate", 0.4), ("Depth", 0.5), ("Width", 0.5)],
    parts: &["TIMING C", "R RATE", "COMPARATOR"],
    cost: 0.5,
    global: true,
    err_unit: "RATE PCT",
};
static SH: Spec = Spec {
    kind: Kind::Sh,
    name: "S&H",
    ins: &[jk("IN", Class::Cv, 0.0, Normal::None), jk("TRIG", Class::Gate, 0.0, Normal::Gate)],
    outs: &[jk("OUT", Class::Cv, 0.0, Normal::None)],
    knobs: &[],
    parts: &["HOLD C", "SWITCH", "BUFFER"],
    cost: 0.3,
    global: false,
    err_unit: "DROOP MV/S",
};
static CV_MIX: Spec = Spec {
    kind: Kind::CvMix,
    name: "CV-MIX",
    ins: &[jk("A", Class::Cv, 0.0, Normal::None), jk("B", Class::Cv, 0.0, Normal::None), jk("C", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("OUT", Class::Cv, 0.0, Normal::None)],
    knobs: &[("A", 1.0), ("B", 1.0), ("C", 1.0), ("Offset", 0.5)],
    parts: &["R A", "R B", "R C", "R FEEDBACK", "OP-AMP"],
    cost: 0.3,
    global: false,
    err_unit: "CENTS/OCT",
};
static ATTENUVERT: Spec = Spec {
    kind: Kind::Attenuvert,
    name: "ATTENUVERT",
    ins: &[jk("IN", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("OUT", Class::Cv, 0.0, Normal::None)],
    knobs: &[("Amount", 1.0), ("Offset", 0.5)],
    parts: &["POT", "R", "OP-AMP"],
    cost: 0.2,
    global: false,
    err_unit: "NULL PCT",
};
static QUANTISE: Spec = Spec {
    kind: Kind::Quantise,
    name: "QUANTISE",
    ins: &[jk("IN", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("OUT", Class::Cv, 0.0, Normal::None), jk("TRIG", Class::Gate, 0.0, Normal::None)],
    knobs: &[("Scale", 0.0), ("Offset", 0.5)],
    parts: &["R LADDER", "COMPARATOR"],
    cost: 0.3,
    global: false,
    err_unit: "CENTS/OCT",
};
static CROSSFADE: Spec = Spec {
    kind: Kind::Crossfade,
    name: "CROSSFADE",
    ins: &[jk("A", Class::Audio, 0.0, Normal::None), jk("B", Class::Audio, 0.0, Normal::None), jk("CV", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Mix", 0.5), ("CV", 0.0)],
    parts: &["OTA A", "OTA B", "R"],
    cost: 0.5,
    global: false,
    err_unit: "BLEED PPM",
};
static PAN: Spec = Spec {
    kind: Kind::Pan,
    name: "PAN",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None), jk("PAN", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("L", Class::Audio, 0.0, Normal::None), jk("R", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Pan", 0.5)],
    parts: &["POT", "R L", "R R"],
    cost: 0.3,
    global: false,
    err_unit: "BALANCE DB",
};
static DELAY_BBD: Spec = Spec {
    kind: Kind::DelayBbd,
    name: "DELAY-BBD",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None), jk("TIME", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None), jk("WET", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Time", 0.6), ("Feedback", 0.35), ("Mix", 0.4)],
    parts: &["BBD", "CLOCK C", "COMPANDER C", "R FILTER", "C FILTER"],
    cost: 6.0,
    global: true,
    err_unit: "TIME PCT",
};
static CHORUS_BBD: Spec = Spec {
    kind: Kind::ChorusBbd,
    name: "CHORUS-BBD",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None)],
    outs: &[jk("L", Class::Audio, 0.0, Normal::None), jk("R", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Rate", 0.3), ("Depth", 0.5), ("Mix", 0.5)],
    parts: &["BBD 1", "BBD 2", "CLOCK C", "LFO C", "R FILTER"],
    cost: 5.0,
    global: true,
    err_unit: "TIME PCT",
};
static FLANGE: Spec = Spec {
    kind: Kind::Flange,
    name: "FLANGE",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None), jk("SWEEP", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Manual", 0.5), ("Depth", 0.5), ("Feedback", 0.4), ("Mix", 0.5)],
    parts: &["BBD", "CLOCK C", "R FEEDBACK"],
    cost: 4.0,
    global: true,
    err_unit: "TIME PCT",
};

static BOARD: Spec = Spec {
    kind: Kind::Board,
    name: "BOARD",
    ins: &[jk("IN A", Class::Audio, 0.0, Normal::None), jk("IN B", Class::Cv, 0.0, Normal::None), jk("GATE", Class::Gate, 0.0, Normal::Gate)],
    outs: &[jk("OUT 1", Class::Audio, 0.0, Normal::None), jk("OUT 2", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Pot 1", 0.5), ("Pot 2", 0.5), ("Pot 3", 0.5), ("Pot 4", 0.5)],
    parts: &["PART 1", "PART 2", "PART 3", "PART 4", "PART 5", "PART 6", "PART 7", "PART 8"],
    cost: 12.0,
    global: false,
    err_unit: "",
};

pub fn spec(k: Kind) -> &'static Spec {
    match k {
        Kind::Keys => &KEYS,
        Kind::CoreSaw => &CORE_SAW,
        Kind::Sine => &SINE,
        Kind::Ladder4 => &LADDER4,
        Kind::VcaOta => &VCA_OTA,
        Kind::VcaLin => &VCA_LIN,
        Kind::Adsr => &ADSR,
        Kind::MixOpamp => &MIX_OPAMP,
        Kind::Out => &OUT,
        Kind::CorePulse => &CORE_PULSE,
        Kind::Noise => &NOISE,
        Kind::Svf => &SVF,
        Kind::Ad => &AD,
        Kind::LfoTri => &LFO_TRI,
        Kind::Board => &BOARD,
        Kind::TouchPlate => &super::blocks13::TOUCH_PLATE,
        Kind::Pressure => &super::blocks13::PRESSURE,
        Kind::Ribbon => &super::blocks13::RIBBON,
        Kind::MinMax => &super::blocks13::MIN_MAX,
        Kind::SeqSwitch => &super::blocks13::SEQ_SWITCH,
        Kind::ClockDiv => &super::blocks13::CLOCK_DIV,
        Kind::GateDelay => &super::blocks13::GATE_DELAY,
        Kind::Quadrature => &super::blocks12::QUADRATURE,
        Kind::Trapezoid => &super::blocks12::TRAPEZOID,
        Kind::Spread => &super::blocks12::SPREAD,
        Kind::Rotary => &super::blocks12::ROTARY,
        Kind::Vibe4 => &super::blocks12::VIBE_4,
        Kind::FetLimit => &super::blocks11::FET_LIMIT,
        Kind::SwingVca => &super::blocks11::SWING_VCA,
        Kind::MixDiscrete => &super::blocks11::MIX_DISCRETE,
        Kind::Iron => &super::blocks11::IRON,
        Kind::Triode => &super::blocks11::TRIODE,
        Kind::FuzzGe => &super::blocks11::FUZZ_GE,
        Kind::SineShape => &super::blocks11::SINE_SHAPE,
        Kind::Rectifier => &super::blocks11::RECTIFIER,
        Kind::Animator => &super::blocks11::ANIMATOR,
        Kind::TwinPeak => &super::blocks10::TWIN_PEAK,
        Kind::HpfRes => &super::blocks10::HPF_RES,
        Kind::LadderHp => &super::blocks10::LADDER_HP,
        Kind::ResEq => &super::blocks10::RES_EQ,
        Kind::Vocoder10 => &super::blocks10::VOCODER_10,
        Kind::FixedBank => &super::blocks10::FIXED_BANK,
        Kind::Grit12 => &super::blocks10::GRIT_12,
        Kind::SweepDrum => &super::blocks9::SWEEP_DRUM,
        Kind::Cowbell2 => &super::blocks9::COWBELL_2,
        Kind::TomT => &super::blocks9::TOM_T,
        Kind::KickVco => &super::blocks9::KICK_VCO,
        Kind::PhaseLock => &super::blocks9::PHASE_LOCK,
        Kind::ChaosReg => &super::blocks9::CHAOS_REG,
        Kind::NoiseLfsr => &super::blocks9::NOISE_LFSR,
        Kind::TwinCore => &TWIN_CORE,
        Kind::Sub => &SUB,
        Kind::Seq8 => &SEQ8,
        Kind::Clock => &CLOCK,
        Kind::ShiftReg => &SHIFT_REG,
        Kind::Comparator => &COMPARATOR,
        Kind::Logic => &LOGIC,
        Kind::RandVolt => &RAND_VOLT,
        Kind::Accent => &ACCENT,
        Kind::Proximity => &PROXIMITY,
        Kind::Spring => &SPRING,
        Kind::TapeEcho => &TAPE_ECHO,
        Kind::Ensemble => &ENSEMBLE,
        Kind::FreqShift => &FREQ_SHIFT,
        Kind::OptoComp => &OPTO_COMP,
        Kind::Metal6 => &METAL6,
        Kind::KickT => &KICK_T,
        Kind::Snare2T => &SNARE_2T,
        Kind::HiHat => &HI_HAT,
        Kind::Clap4 => &CLAP_4,
        Kind::LpGate => &LP_GATE,
        Kind::MultiIn => &MULTI_IN,
        Kind::CmosSvf => &CMOS_SVF,
        Kind::PoleMix => &POLE_MIX,
        Kind::Formant => &FORMANT,
        Kind::FuncGen => &FUNC_GEN,
        Kind::EnvFollow => &ENV_FOLLOW,
        Kind::TriCore => &TRI_CORE,
        Kind::DcoRamp => &DCO_RAMP,
        Kind::ThruZero => &THRU_ZERO,
        Kind::DivideDown => &DIVIDE_DOWN,
        Kind::Subharm => &SUBHARM,
        Kind::Ring => &RING,
        Kind::Wavefold => &WAVEFOLD,
        Kind::Ota2 => &OTA2,
        Kind::Diode4 => &DIODE4,
        Kind::Sallen => &SALLEN,
        Kind::Phaser6 => &PHASER6,
        Kind::VcaExp => &VCA_EXP,
        Kind::Balanced => &BALANCED,
        Kind::Drive => &DRIVE,
        Kind::Slew => &SLEW,
        Kind::LfoSq => &LFO_SQ,
        Kind::Sh => &SH,
        Kind::CvMix => &CV_MIX,
        Kind::Attenuvert => &ATTENUVERT,
        Kind::Quantise => &QUANTISE,
        Kind::Crossfade => &CROSSFADE,
        Kind::Pan => &PAN,
        Kind::DelayBbd => &DELAY_BBD,
        Kind::ChorusBbd => &CHORUS_BBD,
        Kind::Flange => &FLANGE,
    }
}

/// What a voice tells its KEYS block.
#[derive(Clone, Copy, Default, Debug)]
pub struct Vc {
    pub semis: f32,
    pub gate: bool,
    pub vel: f32,
}
/// The supply as the blocks see it.
#[derive(Clone, Copy, Debug)]
pub struct Rail {
    /// rail voltage over nominal (1.0 when unloaded and new); amplitudes and bias currents follow it
    pub ratio: f32,
}
impl Rail {
    pub const NOMINAL: Rail = Rail { ratio: 1.0 };
}
pub struct Upd<'a> {
    pub env: &'a Env,
    pub th: &'a Rises,
    pub rail: Rail,
    pub sr: f32,
}
pub struct Ctx {
    pub sr: f32,
    pub rail: f32,
    pub vc: Vc,
    /// 0 ECO, 1 NORMAL, 2 HIGH: the oversampling of the blocks with a hard nonlinearity
    pub quality: usize,
}

pub trait BlockImpl: Send {
    fn boxed(&self) -> Box<dyn BlockImpl>;
    fn part_count(&self) -> usize {
        0
    }
    fn part(&self, _i: usize) -> Part {
        unreachable!()
    }
    fn part_mut(&mut self, _i: usize) -> &mut Part {
        unreachable!()
    }
    /// Control rate: parts to coefficients. `knob` are the 0..1 positions.
    fn update(&mut self, _u: &Upd, _knob: &[f32; MAXK]) {}
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx);
    /// The block's total error in `Spec::err_unit` now, a pure function of its parts (the parts list is built from it).
    fn metric(&self, _u: &Upd, _knob: &[f32; MAXK]) -> f32 {
        0.0
    }
    fn level(&self) -> f32 {
        0.0
    }
    fn reset(&mut self) {}
    /// SERVICE: cancel the offset part of the error (not the scale, tempco or noise).
    fn trim(&mut self, _u: &Upd, _knob: &[f32; MAXK]) {}
    /// A new unit: draw every part again for this serial.
    fn reseed(&mut self, _serial: u32) {}
    /// Pitch error in cents now, for oscillators.
    fn pitch_error_cents(&self) -> Option<f32> {
        None
    }
}

/// Which part made the error: for each part, the amount of `metric` that goes away if only that part is new and perfect.
pub fn contributions(b: &dyn BlockImpl, u: &Upd, knob: &[f32; MAXK]) -> Vec<f32> {
    let total = b.metric(u, knob);
    (0..b.part_count())
        .map(|i| {
            let mut c = b.boxed();
            let ideal = c.part(i).ideal();
            *c.part_mut(i) = ideal;
            total - c.metric(u, knob)
        })
        .collect()
}

/// Builds block `kind` for unit `serial`; `path` makes the draws of voice k's copy differ from voice j's.
pub fn make(kind: Kind, serial: u32, path: u32) -> Box<dyn BlockImpl> {
    match kind {
        Kind::Keys => Box::new(Keys),
        Kind::CoreSaw => Box::new(Osc::new(Wave::Saw, serial, path)),
        Kind::CorePulse => Box::new(Osc::new(Wave::Pulse, serial, path)),
        Kind::Sine => Box::new(Osc::new(Wave::Sine, serial, path)),
        Kind::Noise => Box::new(Noise::new(serial, path)),
        Kind::Svf => Box::new(Svf::new(serial, path)),
        Kind::Ad => Box::new(Adsr::new_ad(serial, path)),
        Kind::LfoTri => Box::new(LfoTri::new(serial, path)),
        Kind::Ladder4 => Box::new(Ladder::new(serial, path)),
        Kind::VcaOta => Box::new(VcaOta::new(serial, path)),
        Kind::VcaLin => Box::new(VcaLin::new(serial, path)),
        Kind::Adsr => Box::new(Adsr::new(serial, path)),
        Kind::MixOpamp => Box::new(MixOpamp::new(serial, path)),
        Kind::Out => Box::new(OutStage::new(serial, path)),
        Kind::NoiseLfsr => Box::new(super::blocks9::NoiseLfsr::new(serial, path)),
        Kind::ChaosReg => Box::new(super::blocks9::ChaosReg::new(serial, path)),
        Kind::PhaseLock => Box::new(super::blocks9::PhaseLock::new(serial, path)),
        Kind::KickVco => Box::new(super::blocks9::KickVco::new(serial, path)),
        Kind::TomT => Box::new(super::blocks9::TomT::new(serial, path)),
        Kind::Cowbell2 => Box::new(super::blocks9::Cowbell2::new(serial, path)),
        Kind::SweepDrum => Box::new(super::blocks9::SweepDrum::new(serial, path)),
        Kind::Grit12 => Box::new(super::blocks10::Grit12::new(serial, path)),
        Kind::FixedBank => Box::new(super::blocks10::FixedBank::new(serial, path)),
        Kind::Vocoder10 => Box::new(super::blocks10::Vocoder10::new(serial, path)),
        Kind::ResEq => Box::new(super::blocks10::ResEq::new(serial, path)),
        Kind::LadderHp => Box::new(super::blocks10::LadderHp::new(serial, path)),
        Kind::HpfRes => Box::new(super::blocks10::HpfRes::new(serial, path)),
        Kind::TwinPeak => Box::new(super::blocks10::TwinPeak::new(serial, path)),
        Kind::Animator => Box::new(super::blocks11::Animator::new(serial, path)),
        Kind::Rectifier => Box::new(super::blocks11::Rectifier::new(serial, path)),
        Kind::SineShape => Box::new(super::blocks11::SineShape::new(serial, path)),
        Kind::FuzzGe => Box::new(super::blocks11::FuzzGe::new(serial, path)),
        Kind::Triode => Box::new(super::blocks11::Triode::new(serial, path)),
        Kind::Iron => Box::new(super::blocks11::Iron::new(serial, path)),
        Kind::MixDiscrete => Box::new(super::blocks11::MixDiscrete::new(serial, path)),
        Kind::SwingVca => Box::new(super::blocks11::SwingVca::new(serial, path)),
        Kind::FetLimit => Box::new(super::blocks11::FetLimit::new(serial, path)),
        Kind::Vibe4 => Box::new(super::blocks12::Vibe4::new(serial, path)),
        Kind::Rotary => Box::new(super::blocks12::Rotary::new(serial, path)),
        Kind::Spread => Box::new(super::blocks12::Spread::new(serial, path)),
        Kind::Trapezoid => Box::new(super::blocks12::Trapezoid::new(serial, path)),
        Kind::Quadrature => Box::new(super::blocks12::Quadrature::new(serial, path)),
        Kind::GateDelay => Box::new(super::blocks13::GateDelay::new(serial, path)),
        Kind::ClockDiv => Box::new(super::blocks13::ClockDiv::new(serial, path)),
        Kind::SeqSwitch => Box::new(super::blocks13::SeqSwitch::new(serial, path)),
        Kind::MinMax => Box::new(super::blocks13::MinMax::new(serial, path)),
        Kind::Ribbon => Box::new(super::blocks13::Ribbon::new(serial, path)),
        Kind::Pressure => Box::new(super::blocks13::Pressure::new(serial, path)),
        Kind::TouchPlate => Box::new(super::blocks13::TouchPlate::new(serial, path)),
        Kind::Board => Box::new(super::discrete::BoardBlock::new(&super::discrete::starters::build(0), serial, path)),
        Kind::TwinCore => Box::new(super::blocks3::TwinCore::new(serial, path)),
        Kind::Sub => Box::new(super::blocks3::Sub::new(serial, path)),
        Kind::Seq8 => Box::new(super::blocks8::Seq8::new(serial, path)),
        Kind::Clock => Box::new(super::blocks8::Clock::new(serial, path)),
        Kind::ShiftReg => Box::new(super::blocks8::ShiftReg::new(serial, path)),
        Kind::Comparator => Box::new(super::blocks8::Comparator::new(serial, path)),
        Kind::Logic => Box::new(super::blocks8::Logic::new(serial, path)),
        Kind::RandVolt => Box::new(super::blocks8::RandVolt::new(serial, path)),
        Kind::Accent => Box::new(super::blocks8::Accent::new(serial, path)),
        Kind::Proximity => Box::new(super::blocks8::Proximity::new(serial, path)),
        Kind::Spring => Box::new(super::blocks7::Spring::new(serial, path)),
        Kind::TapeEcho => Box::new(super::blocks7::TapeEcho::new(serial, path)),
        Kind::Ensemble => Box::new(super::blocks7::Ensemble::new(serial, path)),
        Kind::FreqShift => Box::new(super::blocks7::FreqShift::new(serial, path)),
        Kind::OptoComp => Box::new(super::blocks7::OptoComp::new(serial, path)),
        Kind::Metal6 => Box::new(super::blocks6::Metal6::new(serial, path)),
        Kind::KickT => Box::new(super::blocks6::KickT::new(serial, path)),
        Kind::Snare2T => Box::new(super::blocks6::Snare2T::new(serial, path)),
        Kind::HiHat => Box::new(super::blocks6::HiHat::new(serial, path)),
        Kind::Clap4 => Box::new(super::blocks6::Clap4::new(serial, path)),
        Kind::LpGate => Box::new(super::blocks5::LpGate::new(serial, path)),
        Kind::MultiIn => Box::new(super::blocks5::MultiIn::new(serial, path)),
        Kind::CmosSvf => Box::new(super::blocks5::CmosSvf::new(serial, path)),
        Kind::PoleMix => Box::new(super::blocks5::PoleMix::new(serial, path)),
        Kind::Formant => Box::new(super::blocks5::Formant::new(serial, path)),
        Kind::FuncGen => Box::new(super::blocks5::FuncGen::new(serial, path)),
        Kind::EnvFollow => Box::new(super::blocks5::EnvFollow::new(serial, path)),
        Kind::TriCore => Box::new(super::blocks4::TriCore::new(serial, path)),
        Kind::DcoRamp => Box::new(super::blocks4::DcoRamp::new(serial, path)),
        Kind::ThruZero => Box::new(super::blocks4::ThruZero::new(serial, path)),
        Kind::DivideDown => Box::new(super::blocks4::DivideDown::new(serial, path)),
        Kind::Subharm => Box::new(super::blocks4::Subharm::new(serial, path)),
        Kind::Ring => Box::new(super::blocks3::Ring::new(serial, path)),
        Kind::Wavefold => Box::new(super::blocks3::Wavefold::new(serial, path)),
        Kind::Ota2 => Box::new(super::blocks3::Ota2::new(serial, path)),
        Kind::Diode4 => Box::new(super::blocks3::Diode4::new(serial, path)),
        Kind::Sallen => Box::new(super::blocks3::Sallen::new(serial, path)),
        Kind::Phaser6 => Box::new(super::blocks3::Phaser6::new(serial, path)),
        Kind::VcaExp => Box::new(super::blocks3::VcaExp::new(serial, path)),
        Kind::Balanced => Box::new(super::blocks3::Balanced::new(serial, path)),
        Kind::Drive => Box::new(super::blocks3::Drive::new(serial, path)),
        Kind::Slew => Box::new(super::blocks3::Slew::new(serial, path)),
        Kind::LfoSq => Box::new(super::blocks3::LfoSq::new(serial, path)),
        Kind::Sh => Box::new(super::blocks3::Sh::new(serial, path)),
        Kind::CvMix => Box::new(super::blocks3::CvMix::new(serial, path)),
        Kind::Attenuvert => Box::new(super::blocks3::Attenuvert::new(serial, path)),
        Kind::Quantise => Box::new(super::blocks3::Quantise::new(serial, path)),
        Kind::Crossfade => Box::new(super::blocks3::Crossfade::new(serial, path)),
        Kind::Pan => Box::new(super::blocks3::Pan::new(serial, path)),
        Kind::DelayBbd => Box::new(super::blocks3::DelayBbd::new(serial, path)),
        Kind::ChorusBbd => Box::new(super::blocks3::ChorusBbd::new(serial, path)),
        Kind::Flange => Box::new(super::blocks3::Flange::new(serial, path)),
    }
}

pub(super) fn pt(kind: PartKind, g: Grade, nominal: f32, serial: u32, path: u32, k: u32) -> Part {
    Part::new(kind, g, nominal, serial, path ^ (0x9E37_0000u32.wrapping_add(k.wrapping_mul(0x101))))
}
pub(super) fn exp_map(n: f32, lo: f32, hi: f32) -> f32 {
    lo * (hi / lo).powf(n.clamp(0.0, 1.0))
}

// ---- KEYS ----
#[derive(Clone)]
pub struct Keys;
impl BlockImpl for Keys {
    fn boxed(&self) -> Box<dyn BlockImpl> {
        Box::new(self.clone())
    }
    fn process(&mut self, _i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        o[0][..n].fill((c.vc.semis - 60.0) / 12.0);
        o[1][..n].fill(if c.vc.gate { 10.0 } else { 0.0 });
        o[2][..n].fill(c.vc.vel * 10.0);
    }
}

// ---- oscillators: an integrator core whose pitch comes from a real exponential converter ----
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Wave {
    Saw,
    Pulse,
    Sine,
}
#[derive(Clone)]
pub struct Osc {
    wave: Wave,
    path: u32,
    conv: ExpConv,
    cap: Part,
    cmp: Part,
    d: [Part; 2],
    phase: f32,
    inc: f32,
    // control-rate results
    scale: f32,
    off: f32,
    cap_oct: f32,
    tpd: f32,
    asym: f32,
    cmp_off: f32,
    err: f32,
    knob_fm: f32,
    knob_tune: f32,
    width: f32,
    pwm_amt: f32,
}
struct OscCo {
    scale: f32,
    off: f32,
    cap_oct: f32,
    tpd: f32,
    asym: f32,
}
impl Osc {
    pub fn new(wave: Wave, serial: u32, path: u32) -> Osc {
        let g = Grade::Premium;
        // a C0G-class timing capacitor: about 30 ppm per kelvin
        let mut cap = pt(PartKind::CapFilm, g, 10e-9, serial, path, 5);
        cap.spec.tempco_ppm = -30.0;
        Osc {
            wave,
            path,
            conv: ExpConv::new_at(serial, path, g, true, 25.0 + RISE_CAL_K),
            cap,
            cmp: pt(PartKind::OpAmp, g, 4e6, serial, path, 6),
            d: [pt(PartKind::Diode, g, 0.6, serial, path, 7), pt(PartKind::Diode, g, 0.6, serial, path, 8)],
            phase: 0.0,
            inc: 0.0,
            scale: 1.0,
            off: 0.0,
            cap_oct: 0.0,
            tpd: 0.0,
            asym: 0.0,
            cmp_off: 0.0,
            err: 0.0,
            knob_fm: 0.0,
            knob_tune: 0.0,
            width: 0.5,
            pwm_amt: 0.0,
        }
    }
    fn derive(&self, u: &Upd) -> OscCo {
        let a0 = self.conv.octaves(0.0, u.env, u.th);
        let scale = self.conv.octaves(1.0, u.env, u.th) - a0;
        // the timing capacitor is calibrated warm at build; only its drift and wear move the pitch (f ~ 1/C)
        let mut r = self.cap;
        r.wear = Wear::Local(0.0);
        let cref = r.state(&Env { t_amb: 25.0, age: 0.0, ..*u.env }, RISE_CAL_K, 0.0).value;
        let cap_oct = -(self.cap.state(u.env, u.th.res, 0.0).value / cref).log2();
        let tpd = 0.02 / self.cmp.state(u.env, 0.0, 0.0).value.max(1.0);
        let asym = (self.d[0].state(u.env, 0.0, 0.0).value - self.d[1].state(u.env, 0.0, 0.0).value) / 0.6;
        OscCo { scale, off: a0, cap_oct, tpd, asym }
    }
    fn tune(knob: &[f32; MAXK]) -> f32 {
        ((knob[0] - 0.5) * 48.0 + (knob[1] - 0.5) * 2.0) / 12.0
    }
    /// Octaves and the Hz after comparator delay for a total control voltage.
    fn hz(co: &OscCo, cv: f32) -> (f32, f32) {
        let oct = co.off + co.scale * cv + co.cap_oct;
        let hz = C4_HZ * oct.exp2();
        (oct, hz / (1.0 + hz * co.tpd))
    }
}
#[inline]
fn blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let x = t / dt;
        x + x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}
impl BlockImpl for Osc {
    fn boxed(&self) -> Box<dyn BlockImpl> {
        Box::new(self.clone())
    }
    fn part_count(&self) -> usize {
        if self.wave == Wave::Sine {
            8
        } else {
            6
        }
    }
    fn part(&self, i: usize) -> Part {
        match i {
            0 | 1 => self.conv.q[i],
            2 => self.conv.rtc,
            3 => self.conv.rs,
            4 => self.cap,
            5 => self.cmp,
            _ => self.d[i - 6],
        }
    }
    fn part_mut(&mut self, i: usize) -> &mut Part {
        match i {
            0 | 1 => &mut self.conv.q[i],
            2 => &mut self.conv.rtc,
            3 => &mut self.conv.rs,
            4 => &mut self.cap,
            5 => &mut self.cmp,
            _ => &mut self.d[i - 6],
        }
    }
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        self.knob_fm = k[2] * 2.0;
        self.knob_tune = Osc::tune(k);
        self.width = k[3];
        self.pwm_amt = k[4];
        let co = self.derive(u);
        self.scale = co.scale;
        self.off = co.off;
        self.cap_oct = co.cap_oct;
        self.tpd = co.tpd;
        self.asym = co.asym;
        self.cmp_off = self.cmp.state(u.env, 0.0, 0.0).aux[0] / 5.0;
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        self.run(i, o, n, c, &mut [-1.0; CHUNK], None);
    }
    fn metric(&self, u: &Upd, knob: &[f32; MAXK]) -> f32 {
        let co = self.derive(u);
        let cv = 2.0 + Osc::tune(knob);
        let (oct, hz) = Osc::hz(&co, cv);
        1200.0 * (oct - cv) - 1200.0 * (1.0 + hz * co.tpd).log2()
    }
    fn trim(&mut self, u: &Upd, _k: &[f32; MAXK]) {
        self.conv.trim(u.env, u.th);
        // the timing capacitor's drift is an offset too (a constant ratio on the frequency)
        self.conv.trim_oct -= self.derive(u).cap_oct;
    }
    fn reseed(&mut self, serial: u32) {
        *self = Osc::new(self.wave, serial, self.path);
    }
    fn reset(&mut self) {
        self.phase = 0.0;
        self.inc = 0.0;
    }
    fn pitch_error_cents(&self) -> Option<f32> {
        Some(self.err)
    }
}
impl Osc {
    /// The audio loop. `wraps[k]` is set to how far into sample `k` the core restarted (as a fraction of the sample
    /// after the restart), or to -1; with `sync`, the core restarts wherever the master core's `wraps` say it did.
    pub fn run(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx, wraps: &mut Buf, sync: Option<&Buf>) {
        let co = OscCo { scale: self.scale, off: self.off, cap_oct: self.cap_oct, tpd: self.tpd, asym: self.asym };
        // the control voltage is read at the end of the chunk and the pitch glides to it across the chunk
        let cv = i[0][n - 1] + i[1][n - 1] * self.fm_amt() + self.tune_now();
        let (oct, hz) = Osc::hz(&co, cv);
        self.err = 1200.0 * (oct - cv) - 1200.0 * (1.0 + hz * co.tpd).log2();
        let target = (hz / c.sr).clamp(0.0, 0.45);
        let start = if self.inc == 0.0 { target } else { self.inc };
        let amp = 5.0 * c.rail;
        for k in 0..n {
            let inc = start + (target - start) * (k + 1) as f32 / n as f32;
            self.phase += inc;
            wraps[k] = -1.0;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
                wraps[k] = self.phase / inc.max(1e-9);
            }
            if let Some(m) = sync {
                if m[k] >= 0.0 {
                    self.phase = (m[k] * inc).min(0.999);
                }
            }
            let p = self.phase;
            if self.wave == Wave::Sine {
                let s = (std::f32::consts::TAU * p).sin();
                o[0][k] = (s + 0.5 * self.asym * (s * s - 0.5)) * amp;
            } else if self.wave == Wave::Pulse {
                // the comparator's input offset moves the threshold, so the width is only as good as the part
                let w = (self.width + i[2][k] * self.pwm_amt * 0.1 + self.cmp_off).clamp(0.05, 0.95);
                let mut y = if p < w { 1.0 } else { -1.0 };
                y += blep(p, inc) - blep((p + 1.0 - w).fract(), inc);
                o[0][k] = y * amp;
            } else {
                o[0][k] = (2.0 * p - 1.0 - blep(p, inc)) * amp;
                o[1][k] = (4.0 * (p - 0.5).abs() - 1.0) * amp;
            }
        }
        self.inc = target;
    }
    // the knobs are read in `update_knobs`; kept in the struct so `process` needs only the buffers
    fn fm_amt(&self) -> f32 {
        self.knob_fm
    }
    fn tune_now(&self) -> f32 {
        self.knob_tune
    }
}

// ---- LADDER-4: four transistor stages, a tanh each, resonance by feedback ----
const VS: f32 = 2.5;
/// Resonance gain at the end of the knob. The loop self-oscillates at 4 (four equal stages), so the last tenth of the
/// knob is past the edge, as on the real filter.
pub(super) const K_MAX: f32 = 4.2;
#[derive(Clone)]
pub struct Ladder {
    path: u32,
    last: f32,
    prev_y: f32,
    c: [Part; 4],
    q: Part,
    rfb: Part,
    s: [f32; 4],
    fc_base: f32,
    pub(super) ratio: [f32; 4],
    pub(super) kmax: f32,
    res: f32,
    cv_amt: f32,
}
impl Ladder {
    pub fn new(serial: u32, path: u32) -> Ladder {
        let g = Grade::Standard;
        Ladder {
            path,
            last: 0.0,
            prev_y: 0.0,
            c: std::array::from_fn(|i| pt(PartKind::CapFilm, g, 1e-9, serial, path, 10 + i as u32)),
            q: pt(PartKind::Bjt, g, 1e-14, serial, path, 14),
            rfb: pt(PartKind::ResistorMetal, g, 10e3, serial, path, 15),
            s: [0.0; 4],
            fc_base: 1000.0,
            ratio: [1.0; 4],
            kmax: K_MAX,
            res: 0.0,
            cv_amt: 1.0,
        }
    }
    /// (cutoff in Hz before the cutoff CV, per-stage frequency ratios, resonance gain at full knob)
    fn derive(&self, u: &Upd, knob: &[f32; MAXK]) -> (f32, [f32; 4], f32) {
        let ratio: [f32; 4] = std::array::from_fn(|i| 1e-9 / self.c[i].state(u.env, u.th.res, 0.0).value);
        let t = u.env.t_amb + u.th.q1;
        // the stage current is set against Vt, so the cutoff follows 1/T; a Vbe offset in the bias source is an offset in octaves
        let bias_oct = self.q.state(u.env, u.th.q1, 0.0).aux[0] / (vt(t) * std::f32::consts::LN_2);
        let fc = exp_map(knob[0], 20.0, 18_000.0) * (vt(25.0 + RISE_CAL_K) / vt(t)) * bias_oct.exp2();
        (fc, ratio, K_MAX * self.rfb.state(u.env, u.th.res, 0.0).value / 10e3)
    }
}
impl BlockImpl for Ladder {
    fn boxed(&self) -> Box<dyn BlockImpl> {
        Box::new(self.clone())
    }
    fn part_count(&self) -> usize {
        6
    }
    fn part(&self, i: usize) -> Part {
        match i {
            0..=3 => self.c[i],
            4 => self.q,
            _ => self.rfb,
        }
    }
    fn part_mut(&mut self, i: usize) -> &mut Part {
        match i {
            0..=3 => &mut self.c[i],
            4 => &mut self.q,
            _ => &mut self.rfb,
        }
    }
    fn update(&mut self, u: &Upd, knob: &[f32; MAXK]) {
        (self.fc_base, self.ratio, self.kmax) = self.derive(u, knob);
        self.res = knob[1];
        self.cv_amt = knob[2] * 2.0;
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let fc = self.fc_base * (i[1][n - 1] * self.cv_amt).exp2();
        let gg: [f32; 4] = std::array::from_fn(|st| {
            let g = (std::f32::consts::PI * (fc * self.ratio[st]).min(0.45 * c.sr) / c.sr).tan();
            g / (1.0 + g)
        });
        let k = self.res * self.kmax;
        // NORMAL and HIGH run the stages twice per sample at twice the rate (a three tap decimator), ECO once
        let os = if c.quality >= 1 { 2 } else { 1 };
        let gg: [f32; 4] = if os == 2 {
            std::array::from_fn(|st| {
                let g = (std::f32::consts::PI * (fc * self.ratio[st]).min(0.45 * c.sr) / (2.0 * c.sr)).tan();
                g / (1.0 + g)
            })
        } else {
            gg
        };
        for s in 0..n {
            let x1 = i[0][s] / VS;
            let x0 = if os == 2 { 0.5 * (self.last + x1) } else { x1 };
            self.last = x1;
            let mut ys = [0.0f32; 2];
            for sub in 0..os {
                let x = if sub + 1 == os { x1 } else { x0 };
                // zero-delay feedback: solve the four linear stages for the stage-1 input, then apply the tanh stage by stage
                let (mut a, mut b) = (1.0f32, 0.0f32);
                for st in 0..4 {
                    a *= gg[st];
                    b = gg[st] * b + (1.0 - gg[st]) * self.s[st];
                }
                let mut xi = (x - k * b) / (1.0 + k * a);
                for st in 0..4 {
                    let v = gg[st] * (xi.tanh() - self.s[st]);
                    let y = v + self.s[st];
                    self.s[st] = y + v;
                    if self.s[st].abs() < 1e-20 {
                        self.s[st] = 0.0;
                    }
                    xi = y;
                }
                ys[sub] = xi;
            }
            let y = if os == 2 { 0.25 * self.prev_y + 0.5 * ys[0] + 0.25 * ys[1] } else { ys[0] };
            self.prev_y = ys[os - 1];
            o[0][s] = y * VS;
        }
    }
    fn metric(&self, u: &Upd, knob: &[f32; MAXK]) -> f32 {
        let (fc, ratio, _) = self.derive(u, knob);
        let ideal = exp_map(knob[0], 20.0, 18_000.0);
        1200.0 * (fc / ideal).log2() + 1200.0 * ratio.iter().map(|r| r.log2()).sum::<f32>() / 4.0
    }
    fn reset(&mut self) {
        self.s = [0.0; 4];
        self.last = 0.0;
        self.prev_y = 0.0;
    }
    fn reseed(&mut self, serial: u32) {
        *self = Ladder::new(serial, self.path);
    }
}

// ---- VCA-OTA: gm * tanh(v / 2Vt) with a wide linearised input, a bleed from the balance error, a CV feedthrough ----
const OTA_LIN_V: f32 = 20.0;
#[derive(Clone)]
pub struct VcaOta {
    path: u32,
    ota: Part,
    rcv: Part,
    vlin: f32,
    gain_err: f32,
    bleed: f32,
    feed: f32,
    gain: f32,
    trimmed: bool,
    cv_prev: f32,
    noise_v: f32,
    hiss: super::model::noise::Hiss,
}
/// The gain between the OTA's input pins and the output: the signal is divided down onto the pins and made up again
/// afterwards, and the noise of the input network is made up with it. Assumed (100:1 and back).
pub const OTA_NOISE_GAIN: f32 = 100.0;
impl VcaOta {
    /// The noise at the output with the VCA fully open, volts rms: the thermal noise of the resistor at the OTA's input
    /// over the audio band, times the make-up gain; a worn OTA is noisier. CHAOS scales it like every random part.
    pub fn noise_volts(&self, u: &Upd) -> f32 {
        let r = self.rcv.state(u.env, u.th.res, 0.0);
        super::model::noise::stage_noise_v(&[r.noise_density], super::model::noise::AUDIO_BW_HZ, OTA_NOISE_GAIN) * (1.0 + self.ota.wear_eff(u.env.age)) * u.env.chaos
    }
    pub fn new(serial: u32, path: u32) -> VcaOta {
        let g = Grade::Standard;
        VcaOta {
            path,
            ota: pt(PartKind::Ota, Grade::Premium, 1.0, serial, path, 20),
            rcv: pt(PartKind::ResistorMetal, g, 100e3, serial, path, 21),
            vlin: OTA_LIN_V,
            gain_err: 1.0,
            bleed: 1e-4,
            feed: 1e-3,
            gain: 1.0,
            trimmed: false,
            cv_prev: 0.0,
            noise_v: 0.0,
            hiss: super::model::noise::Hiss::new(serial ^ path ^ 0x07A0),
        }
    }
    /// (linear range V, gain error, audio bleed at zero CV, CV feedthrough)
    fn derive(&self, u: &Upd) -> (f32, f32, f32, f32) {
        let o = self.ota.state(u.env, u.th.q1, 0.0);
        let r = self.rcv.state(u.env, u.th.res, 0.0);
        // 100 dB of balance when new; the offset (voltage across the unbalanced pair) leaks the input through
        let off = if self.trimmed { 0.0 } else { o.aux[0].abs() };
        (OTA_LIN_V * o.value, 100e3 / r.value, 1e-4 + 0.6 * off, 1e-3 * (1.0 + 400.0 * o.aux[1]))
    }
}
impl BlockImpl for VcaOta {
    fn boxed(&self) -> Box<dyn BlockImpl> {
        Box::new(self.clone())
    }
    fn part_count(&self) -> usize {
        2
    }
    fn part(&self, i: usize) -> Part {
        [self.ota, self.rcv][i]
    }
    fn part_mut(&mut self, i: usize) -> &mut Part {
        if i == 0 {
            &mut self.ota
        } else {
            &mut self.rcv
        }
    }
    fn update(&mut self, u: &Upd, knob: &[f32; MAXK]) {
        (self.vlin, self.gain_err, self.bleed, self.feed) = self.derive(u);
        self.noise_v = self.noise_volts(u);
        self.gain = knob[0];
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        for s in 0..n {
            let cv = i[1][s];
            let g = (cv / 10.0).clamp(0.0, 1.2) * self.gain * self.gain_err * c.rail * c.rail;
            let x = i[0][s];
            // the input network's noise goes through the same gain cell as the signal
            o[0][s] = g * (self.vlin * (x / self.vlin).tanh() + self.noise_v * self.hiss.gauss()) + self.bleed * x + self.feed * (cv - self.cv_prev);
            self.cv_prev = cv;
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        let (_, ge, bleed, _) = self.derive(u);
        1e6 * bleed + 1e4 * (ge - 1.0).abs()
    }
    fn trim(&mut self, _u: &Upd, _k: &[f32; MAXK]) {
        self.trimmed = true;
    }
    fn reseed(&mut self, serial: u32) {
        *self = VcaOta::new(serial, self.path);
    }
}

// ---- VCA-LIN: a linear multiplier; its errors are gain (resistor ratio) and DC offset ----
#[derive(Clone)]
pub struct VcaLin {
    path: u32,
    op: Part,
    rg: Part,
    gain_err: f32,
    off: f32,
    gain: f32,
    null: f32,
}
impl VcaLin {
    pub fn new(serial: u32, path: u32) -> VcaLin {
        let g = Grade::Standard;
        VcaLin { path, op: pt(PartKind::OpAmp, g, 4e6, serial, path, 30), rg: pt(PartKind::ResistorMetal, g, 10e3, serial, path, 31), gain_err: 1.0, off: 0.0, gain: 1.0, null: 0.0 }
    }
    fn derive(&self, u: &Upd) -> (f32, f32) {
        (10e3 / self.rg.state(u.env, u.th.res, 0.0).value, self.op.state(u.env, u.th.q1, 0.0).aux[0])
    }
}
impl BlockImpl for VcaLin {
    fn boxed(&self) -> Box<dyn BlockImpl> {
        Box::new(self.clone())
    }
    fn part_count(&self) -> usize {
        2
    }
    fn part(&self, i: usize) -> Part {
        [self.op, self.rg][i]
    }
    fn part_mut(&mut self, i: usize) -> &mut Part {
        if i == 0 {
            &mut self.op
        } else {
            &mut self.rg
        }
    }
    fn update(&mut self, u: &Upd, knob: &[f32; MAXK]) {
        (self.gain_err, self.off) = self.derive(u);
        self.off -= self.null;
        self.gain = knob[0];
    }
    fn reseed(&mut self, serial: u32) {
        *self = VcaLin::new(serial, self.path);
    }
    /// SERVICE nulls the output offset; the gain error is a resistor and stays.
    fn trim(&mut self, u: &Upd, _k: &[f32; MAXK]) {
        self.null = self.derive(u).1;
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        for s in 0..n {
            o[0][s] = i[0][s] * (i[1][s] / 10.0).clamp(0.0, 1.2) * self.gain * self.gain_err * c.rail + self.off;
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        let (ge, off) = self.derive(u);
        100.0 * (ge - 1.0).abs() + 1000.0 * (off - self.null).abs()
    }
}

// ---- ADSR: a real RC charge toward a rail above the gate, with a leaky timing capacitor ----
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    Idle,
    Attack,
    Decay,
    Release,
}
const ENV_TOP_V: f32 = 10.0;
const ENV_RAIL_V: f32 = 12.0;
#[derive(Clone)]
pub struct Adsr {
    path: u32,
    ad: bool,
    cap: Part,
    pot: [Part; 3],
    stage: Stage,
    lvl: f32,
    gate_prev: bool,
    // coefficients
    t_scale: [f32; 3],
    leak_s: f32,
    rail: f32,
    time_knob: [f32; 3],
    sustain: f32,
    wiper: [super::model::part::Wiper; 3],
}
const T_MIN: f32 = 0.001;
const T_MAX: f32 = 10.0;
impl Adsr {
    pub fn new_ad(serial: u32, path: u32) -> Adsr {
        Adsr { ad: true, ..Adsr::new(serial, path) }
    }
    pub fn new(serial: u32, path: u32) -> Adsr {
        let g = Grade::Standard;
        Adsr {
            path,
            ad: false,
            cap: pt(PartKind::CapElectro, g, 10e-6, serial, path, 40),
            pot: std::array::from_fn(|i| pt(PartKind::Pot, g, 1e6, serial, path, 41 + i as u32)),
            stage: Stage::Idle,
            lvl: 0.0,
            gate_prev: false,
            t_scale: [1.0; 3],
            leak_s: 0.0,
            rail: 1.0,
            time_knob: [0.1, 0.4, 0.35],
            sustain: 0.7,
            wiper: [super::model::part::Wiper::new(); 3],
        }
    }
    /// (time scale of each stage from C and its pot, leakage conductance of the timing capacitor)
    fn derive(&self, u: &Upd) -> ([f32; 3], f32) {
        let c = self.cap.state(u.env, u.th.res, ENV_TOP_V);
        let ts = std::array::from_fn(|i| (c.value / 10e-6) * (self.pot[i].state(u.env, u.th.res, 0.0).value / 1e6));
        (ts, c.aux[1] / ENV_TOP_V)
    }
    fn attack_asymptote(&self, tau_a: f32, rail: f32) -> f32 {
        // the charge resistor against the capacitor's leakage forms a divider on the rail
        let r_c = tau_a / 10e-6;
        ENV_RAIL_V * rail / (1.0 + r_c * self.leak_s)
    }
    /// The level the attack stops at: the comparator threshold, or a little under what the leaky capacitor can reach.
    pub fn top_level(&self, rail: f32) -> f32 {
        let tau_a = exp_map(self.time_knob[0], T_MIN, T_MAX) * self.t_scale[0] / 1.79;
        ENV_TOP_V.min(0.98 * self.attack_asymptote(tau_a, rail))
    }
}
impl BlockImpl for Adsr {
    fn boxed(&self) -> Box<dyn BlockImpl> {
        Box::new(self.clone())
    }
    fn part_count(&self) -> usize {
        if self.ad {
            3
        } else {
            4
        }
    }
    fn reseed(&mut self, serial: u32) {
        *self = Adsr { ad: self.ad, ..Adsr::new(serial, self.path) };
    }
    fn part(&self, i: usize) -> Part {
        if i == 0 {
            self.cap
        } else {
            self.pot[i - 1]
        }
    }
    fn part_mut(&mut self, i: usize) -> &mut Part {
        if i == 0 {
            &mut self.cap
        } else {
            &mut self.pot[i - 1]
        }
    }
    fn update(&mut self, u: &Upd, knob: &[f32; MAXK]) {
        (self.t_scale, self.leak_s) = self.derive(u);
        self.rail = u.rail.ratio;
        if self.ad {
            self.time_knob = [knob[0], knob[1], 0.4];
            self.sustain = 0.0;
        } else {
            self.time_knob = [knob[0], knob[1], knob[3]];
            self.sustain = knob[2];
        }
        // each time pot's wiper follows its shaft with the backlash its wear gives it
        for i in 0..self.part_count() - 1 {
            self.time_knob[i] = self.wiper[i].follow(self.time_knob[i], super::model::part::pot_backlash(self.pot[i].wear_eff(u.env.age)));
        }
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let t = |k: usize| exp_map(self.time_knob[k], T_MIN, T_MAX) * self.t_scale[k];
        let (tau_a, tau_d, tau_r) = (t(0) / 1.79, t(1) / 3.0, t(2) / 3.0);
        let coef = |tau: f32| 1.0 - (-1.0 / (tau.max(1e-5) * c.sr)).exp();
        let (ka, kd, kr) = (coef(tau_a), coef(tau_d), coef(tau_r));
        let target = ENV_RAIL_V * self.rail;
        let r_c = tau_a / 10e-6;
        let inf = target / (1.0 + r_c * self.leak_s);
        let top = ENV_TOP_V.min(0.98 * inf);
        // with the gate low the release stage settles on the leakage divider rather than on zero
        let floor = target * (0.05 * self.leak_s * (tau_r / 10e-6)).min(0.2);
        for s in 0..n {
            let gate = i[0][s] > 2.5;
            if gate && !self.gate_prev {
                self.stage = Stage::Attack;
            } else if !gate && self.gate_prev && !self.ad {
                self.stage = Stage::Release;
            }
            self.gate_prev = gate;
            match self.stage {
                Stage::Idle => {}
                Stage::Attack => {
                    self.lvl += (inf - self.lvl) * ka;
                    if self.lvl >= top {
                        self.lvl = top;
                        self.stage = Stage::Decay;
                    }
                }
                Stage::Decay => self.lvl += (if self.ad { floor } else { self.sustain * top } - self.lvl) * kd,
                Stage::Release => self.lvl += (floor - self.lvl) * kr,
            }
            o[0][s] = self.lvl;
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        let (ts, leak) = self.derive(u);
        let mut probe = self.clone();
        probe.t_scale = ts;
        probe.leak_s = leak;
        // the shortfall of the top level at the slowest attack, where the leakage matters most
        probe.time_knob[0] = 1.0;
        100.0 * (1.0 - probe.top_level(u.rail.ratio) / ENV_TOP_V)
    }
    fn level(&self) -> f32 {
        self.lvl
    }
    fn reset(&mut self) {
        self.stage = Stage::Idle;
        self.lvl = 0.0;
        self.gate_prev = false;
    }
}

// ---- MIX-OPAMP: an inverting summer; pots with wiper crackle that grows with wear ----
#[derive(Clone)]
pub struct MixOpamp {
    path: u32,
    rf: Part,
    pot: [Part; 4],
    op: Part,
    serial: u32,
    id: u32,
    gain: [f32; 4],
    off: f32,
    clip_v: f32,
    last_knob: [f32; 4],
    counter: u32,
    pub crackles: u32,
    burst: u32,
    rng: u32,
    noise_v: f32,
    wiper: [super::model::part::Wiper; 4],
}
impl MixOpamp {
    pub fn new(serial: u32, path: u32) -> MixOpamp {
        let g = Grade::Standard;
        MixOpamp {
            path,
            rf: pt(PartKind::ResistorMetal, g, 10e3, serial, path, 50),
            pot: std::array::from_fn(|i| pt(PartKind::Pot, g, 10e3, serial, path, 51 + i as u32)),
            op: pt(PartKind::OpAmp, g, 4e6, serial, path, 56),
            serial,
            id: path,
            gain: [0.75; 4],
            off: 0.0,
            clip_v: 13.5,
            last_knob: [f32::NAN; 4],
            counter: 0,
            crackles: 0,
            burst: 0,
            rng: 0x1234_5678 ^ path,
            noise_v: 0.0,
            wiper: [super::model::part::Wiper::new(); 4],
        }
    }
    fn derive(&self, u: &Upd, knob: &[f32; MAXK]) -> ([f32; 4], f32) {
        let rf = self.rf.state(u.env, u.th.res, 0.0).value / 10e3;
        let g = std::array::from_fn(|i| {
            let p = self.pot[i].state(u.env, u.th.res, 0.0);
            // a worn pot's taper departs from the ideal law (aux[1] is the taper error)
            knob[i] * (p.value / 10e3) * rf * (1.0 + p.aux[1] * (std::f32::consts::PI * knob[i]).sin())
        });
        (g, self.op.state(u.env, u.th.q1, 0.0).aux[0])
    }
}
impl BlockImpl for MixOpamp {
    fn boxed(&self) -> Box<dyn BlockImpl> {
        Box::new(self.clone())
    }
    fn part_count(&self) -> usize {
        6
    }
    fn part(&self, i: usize) -> Part {
        match i {
            0 => self.rf,
            1..=4 => self.pot[i - 1],
            _ => self.op,
        }
    }
    fn part_mut(&mut self, i: usize) -> &mut Part {
        match i {
            0 => &mut self.rf,
            1..=4 => &mut self.pot[i - 1],
            _ => &mut self.op,
        }
    }
    fn update(&mut self, u: &Upd, knob: &[f32; MAXK]) {
        // the wipers follow the shafts with backlash: a worn pot gives two gains for one knob position
        let mut at = *knob;
        for k in 0..4 {
            at[k] = self.wiper[k].follow(knob[k], super::model::part::pot_backlash(self.pot[k].wear_eff(u.env.age)));
        }
        (self.gain, self.off) = self.derive(u, &at);
        self.clip_v = 15.0 * u.rail.ratio - 1.5;
        // moving a worn pot makes its wiper crackle: the chance per move follows the wear (events per second in aux[0])
        for k in 0..4 {
            if !self.last_knob[k].is_nan() && (self.last_knob[k] - knob[k]).abs() > 1e-4 {
                let p = (0.1 * self.pot[k].state(u.env, 0.0, 0.0).aux[0]).min(1.0);
                self.counter = self.counter.wrapping_add(1);
                let roll = super::model::rng::unit01(super::model::rng::hash(self.serial, self.id ^ k as u32, self.counter));
                if roll < p {
                    self.crackles += 1;
                    self.burst = (0.015 * u.sr) as u32;
                    self.noise_v = 0.05 + 0.5 * self.pot[k].wear_eff(u.env.age);
                }
            }
            self.last_knob[k] = knob[k];
        }
    }
    fn reseed(&mut self, serial: u32) {
        *self = MixOpamp::new(serial, self.path);
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, _c: &Ctx) {
        for s in 0..n {
            let sum = i[0][s] * self.gain[0] + i[1][s] * self.gain[1] + i[2][s] * self.gain[2] + i[3][s] * self.gain[3] + self.off;
            let mut y = self.clip_v * (sum / self.clip_v).tanh();
            if self.burst > 0 {
                self.burst -= 1;
                self.rng ^= self.rng << 13;
                self.rng ^= self.rng >> 17;
                self.rng ^= self.rng << 5;
                y += ((self.rng >> 8) as f32 / 8_388_608.0 - 1.0) * self.noise_v;
            }
            o[0][s] = y;
        }
    }
    fn metric(&self, u: &Upd, knob: &[f32; MAXK]) -> f32 {
        let (g, _) = self.derive(u, knob);
        100.0 * (0..4).map(|k| if knob[k] > 0.0 { (g[k] / knob[k] - 1.0).abs() } else { 0.0 }).fold(0.0, f32::max)
    }
}

// ---- OUT: the final summing stage; sums the voices, rail-limited ----
#[derive(Clone)]
pub struct OutStage {
    path: u32,
    op: Part,
    off: f32,
    /// the stage gain: four times the knob, so the middle-left detent is unity
    gain: f32,
    /// crosstalk between the channels: the gain of the coupling (a parasitic capacitance, so a first-order high-pass)
    xt: f32,
    hp: [(f32, f32); 2],
}
/// The corner of the coupling's high-pass: crosstalk rises 6 dB per octave below it and is flat above.
const XT_FC: f32 = 2000.0;
impl OutStage {
    pub fn new(serial: u32, path: u32) -> OutStage {
        OutStage { path, op: pt(PartKind::OpAmp, Grade::Standard, 4e6, serial, path, 60), off: 0.0, gain: 1.0, xt: 1e-4, hp: [(0.0, 0.0); 2] }
    }
}
impl BlockImpl for OutStage {
    fn boxed(&self) -> Box<dyn BlockImpl> {
        Box::new(self.clone())
    }
    fn part_count(&self) -> usize {
        1
    }
    fn part(&self, _i: usize) -> Part {
        self.op
    }
    fn part_mut(&mut self, _i: usize) -> &mut Part {
        &mut self.op
    }
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        self.gain = 4.0 * k[0];
        // new: -80 dB; a worn board leaks more, up to -50 dB; the exact figure is the unit's own
        let w = self.op.wear_eff(u.env.age);
        self.xt = 10f32.powf((-80.0 + 30.0 * w) / 20.0) * (1.0 + 0.3 * self.op.draw * u.env.chaos);
        self.off = self.op.state(u.env, u.th.q1, 0.0).aux[0];
    }
    fn reseed(&mut self, serial: u32) {
        *self = OutStage::new(serial, self.path);
    }
    /// Volts out in o[0] (left) and o[1] (right); the graph scales them to the digital range.
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let clip = 15.0 * c.rail - 1.5;
        let a = 1.0 / (1.0 + std::f32::consts::TAU * XT_FC / c.sr);
        for s in 0..n {
            let (l, r) = (i[0][s], i[1][s]);
            let hl = a * (self.hp[0].1 + l - self.hp[0].0);
            let hr = a * (self.hp[1].1 + r - self.hp[1].0);
            self.hp = [(l, if hl.abs() < 1e-20 { 0.0 } else { hl }), (r, if hr.abs() < 1e-20 { 0.0 } else { hr })];
            let (l, r) = (l + self.xt * hr, r + self.xt * hl);
            o[0][s] = clip * ((l * self.gain + self.off) / clip).tanh();
            o[1][s] = clip * ((r * self.gain + self.off) / clip).tanh();
        }
    }
}

/// The white noise at full level, in volts rms (a junction followed by a gain stage).
const NOISE_V: f32 = 3.5;

// ---- NOISE: a reverse-biased junction (white) and a pink filter; hiss and crackle grow with wear ----
#[derive(Clone)]
pub struct Noise {
    path: u32,
    junction: Part,
    rload: Part,
    rng: u32,
    pink: [f32; 3],
    level: f32,
    gain: f32,
    dust: f32,
}
impl Noise {
    pub fn new(serial: u32, path: u32) -> Noise {
        Noise {
            path,
            junction: pt(PartKind::Bjt, Grade::Standard, 1e-14, serial, path, 70),
            rload: pt(PartKind::ResistorCarbon, Grade::Standard, 100e3, serial, path, 71),
            rng: 0x2545_F491 ^ serial.wrapping_mul(0x9E37_79B9) ^ path,
            pink: [0.0; 3],
            level: 0.5,
            gain: 1.0,
            dust: 0.0,
        }
    }
    /// (rms volts of the white output at full level, chance of a crackle pop per sample)
    fn derive(&self, u: &Upd) -> (f32, f32) {
        let w = self.junction.wear_eff(u.env.age);
        let load = self.rload.state(u.env, u.th.q1, 0.0).value / 100e3;
        (1.0 * (1.0 + 2.0 * w) * load.sqrt(), 2e-5 * w * w)
    }
    #[inline]
    fn uni(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng >> 8) as f32 / 8_388_608.0 - 1.0
    }
}
impl BlockImpl for Noise {
    fn boxed(&self) -> Box<dyn BlockImpl> {
        Box::new(self.clone())
    }
    fn part_count(&self) -> usize {
        2
    }
    fn part(&self, i: usize) -> Part {
        [self.junction, self.rload][i]
    }
    fn part_mut(&mut self, i: usize) -> &mut Part {
        if i == 0 {
            &mut self.junction
        } else {
            &mut self.rload
        }
    }
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        (self.gain, self.dust) = self.derive(u);
        self.level = k[0];
    }
    fn process(&mut self, _i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, _c: &Ctx) {
        for s in 0..n {
            // four uniform draws sum to a close-to-Gaussian sample of unit variance
            let g = (self.uni() + self.uni() + self.uni() + self.uni()) * 0.866_025_4;
            let mut w = g * self.gain * self.level * NOISE_V;
            if (self.uni() * 0.5 + 0.5) < self.dust {
                w += 3.0 * self.uni();
            }
            // Paul Kellet's three pole pink filter
            let white = w;
            self.pink[0] = 0.99765 * self.pink[0] + white * 0.099_046;
            self.pink[1] = 0.963 * self.pink[1] + white * 0.296_516_4;
            self.pink[2] = 0.57 * self.pink[2] + white * 1.052_691_3;
            o[0][s] = white;
            o[1][s] = (self.pink[0] + self.pink[1] + self.pink[2] + white * 0.184_8) * 0.3;
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        100.0 * (self.derive(u).0 - 1.0).abs()
    }
    fn reseed(&mut self, serial: u32) {
        *self = Noise::new(serial, self.path);
    }
}

// ---- SVF: a state variable filter (zero-delay feedback) with LP, BP and HP ----
#[derive(Clone)]
pub struct Svf {
    path: u32,
    c: [Part; 2],
    rq: Part,
    q: Part,
    s: [f32; 2],
    fc_base: f32,
    damp: f32,
    cv_amt: f32,
    res: f32,
}
impl Svf {
    pub fn new(serial: u32, path: u32) -> Svf {
        let g = Grade::Standard;
        Svf {
            path,
            c: std::array::from_fn(|i| pt(PartKind::CapFilm, g, 1e-9, serial, path, 80 + i as u32)),
            rq: pt(PartKind::ResistorMetal, g, 10e3, serial, path, 82),
            q: pt(PartKind::Bjt, g, 1e-14, serial, path, 83),
            s: [0.0; 2],
            fc_base: 1000.0,
            damp: 1.0,
            cv_amt: 1.0,
            res: 0.0,
        }
    }
    fn derive(&self, u: &Upd, knob: &[f32; MAXK]) -> (f32, f32) {
        let r = |i: usize| 1e-9 / self.c[i].state(u.env, u.th.res, 0.0).value;
        let t = u.env.t_amb + u.th.q1;
        let bias = self.q.state(u.env, u.th.q1, 0.0).aux[0] / (vt(t) * std::f32::consts::LN_2);
        let fc = exp_map(knob[0], 20.0, 18_000.0) * (r(0) * r(1)).sqrt() * (vt(25.0 + RISE_CAL_K) / vt(t)) * bias.exp2();
        (fc, self.rq.state(u.env, u.th.res, 0.0).value / 10e3)
    }
}
impl BlockImpl for Svf {
    fn boxed(&self) -> Box<dyn BlockImpl> {
        Box::new(self.clone())
    }
    fn part_count(&self) -> usize {
        4
    }
    fn part(&self, i: usize) -> Part {
        match i {
            0 | 1 => self.c[i],
            2 => self.rq,
            _ => self.q,
        }
    }
    fn part_mut(&mut self, i: usize) -> &mut Part {
        match i {
            0 | 1 => &mut self.c[i],
            2 => &mut self.rq,
            _ => &mut self.q,
        }
    }
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        let (fc, rq) = self.derive(u, k);
        self.fc_base = fc;
        self.damp = (2.0 * (1.0 - k[1]) + 0.02) * rq;
        self.cv_amt = k[2] * 2.0;
        self.res = k[1];
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let fc = (self.fc_base * (i[1][n - 1] * self.cv_amt).exp2()).min(0.45 * c.sr);
        let g = (std::f32::consts::PI * fc / c.sr).tan();
        let d = 1.0 / (1.0 + self.damp * g + g * g);
        for s in 0..n {
            let x = i[0][s] / VS;
            let hp = (x - (self.damp + g) * self.s[0] - self.s[1]) * d;
            let bp = g * hp + self.s[0];
            let lp = g * bp + self.s[1];
            self.s[0] = g * hp + bp;
            self.s[1] = g * bp + lp;
            if self.s[0].abs() < 1e-20 {
                self.s[0] = 0.0;
            }
            if self.s[1].abs() < 1e-20 {
                self.s[1] = 0.0;
            }
            o[0][s] = lp * VS;
            o[1][s] = bp * VS;
            o[2][s] = hp * VS;
        }
    }
    fn metric(&self, u: &Upd, knob: &[f32; MAXK]) -> f32 {
        1200.0 * (self.derive(u, knob).0 / exp_map(knob[0], 20.0, 18_000.0)).log2()
    }
    fn reset(&mut self) {
        self.s = [0.0; 2];
    }
    fn reseed(&mut self, serial: u32) {
        *self = Svf::new(serial, self.path);
    }
}

// ---- LFO-TRI: a triangle core whose rate follows its timing capacitor and the supply ----
#[derive(Clone)]
pub struct LfoTri {
    path: u32,
    cap: Part,
    r: Part,
    phase: f32,
    scale: f32,
    rate: f32,
    depth: f32,
}
impl LfoTri {
    pub fn new(serial: u32, path: u32) -> LfoTri {
        let g = Grade::Standard;
        LfoTri { path, cap: pt(PartKind::CapFilm, g, 1e-6, serial, path, 90), r: pt(PartKind::ResistorMetal, g, 100e3, serial, path, 91), phase: 0.0, scale: 1.0, rate: 0.4, depth: 0.5 }
    }
    /// rate over nominal: 1/C, 1/R and the square root of the rail (the integrator current follows the supply)
    fn derive(&self, u: &Upd) -> f32 {
        let c = self.cap.state(u.env, u.th.res, 0.0).value / 1e-6;
        let r = self.r.state(u.env, u.th.res, 0.0).value / 100e3;
        u.rail.ratio.sqrt() / (c * r)
    }
}
impl BlockImpl for LfoTri {
    fn boxed(&self) -> Box<dyn BlockImpl> {
        Box::new(self.clone())
    }
    fn part_count(&self) -> usize {
        2
    }
    fn part(&self, i: usize) -> Part {
        [self.cap, self.r][i]
    }
    fn part_mut(&mut self, i: usize) -> &mut Part {
        if i == 0 {
            &mut self.cap
        } else {
            &mut self.r
        }
    }
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        self.scale = self.derive(u);
        self.rate = k[0];
        self.depth = k[1];
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let hz = exp_map(self.rate, 0.05, 30.0) * self.scale * i[0][n - 1].clamp(-6.0, 6.0).exp2();
        let inc = (hz / c.sr).min(0.25);
        for s in 0..n {
            self.phase += inc;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
            }
            o[0][s] = (4.0 * (self.phase - 0.5).abs() - 1.0) * 5.0 * self.depth;
            o[1][s] = if self.phase < 0.5 { 5.0 } else { -5.0 } * self.depth;
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        100.0 * (self.derive(u) - 1.0)
    }
    fn reset(&mut self) {
        self.phase = 0.0;
    }
    fn reseed(&mut self, serial: u32) {
        *self = LfoTri::new(serial, self.path);
    }
}
