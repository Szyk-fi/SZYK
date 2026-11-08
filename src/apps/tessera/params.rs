//! The parameter table: every stored value is a 0..1 float with a `Spec` that says how it reads and
//! what it is called. The layout (two layer templates, globals, the arpeggiator and its 32 steps) is
//! built once; `decode` turns a flat value array into the typed `Patch` the engine plays.

use super::arp::{ArpP, SeqStep, ARP_DIV_NAMES, ARP_PATTERNS, RHYTHM_NAMES, STEPS};
use super::common::*;
use super::filter::{FORMER_MODES, MODEL_NAMES, MODE_NAMES};
use super::fx::{FX_COUNT, FX_NAMES, FX_PARAMS};
use super::modsrc::{LFO_DIV_NAMES, LFO_DIVS, LFO_SHAPES};
use super::osc::{KernelP, NP};
use super::patch::*;
use super::samples;
use super::tables;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Names {
    Src,
    Dst,
    Table,
    Sample,
    OscModel,
    FiltModel,
    FiltMode,
    FormerMode,
    FormerPos,
    FxKind,
    LfoShape,
    LfoDiv,
    LfoMode,
    LoopMode,
    ArpPat,
    ArpDiv,
    Rhythm,
    ArpMode,
    Route,
    RouteMix,
    Routing,
    PlayMode,
    LayerMode,
    KernSrc,
    KernMod,
    Algo,
    KomMode,
    Pages,
}

pub fn names(n: Names) -> &'static [String] {
    static ALL: OnceLock<Vec<Vec<String>>> = OnceLock::new();
    let all = ALL.get_or_init(|| {
        let s = |a: &[&str]| a.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let mut v: Vec<Vec<String>> = Vec::new();
        v.push(source_names());
        v.push(dest_names());
        v.push(tables::names().iter().map(|x| x.to_string()).collect());
        v.push(samples::bank().iter().map(|x| x.name.to_string()).collect());
        v.push(s(&["Wavetable", "Waveform", "Particle", "Resonator", "Kernels"]));
        v.push(s(&MODEL_NAMES));
        v.push(s(&MODE_NAMES));
        v.push(s(&FORMER_MODES));
        v.push(s(&["Before filters", "Between", "After filters"]));
        v.push(s(&FX_NAMES));
        v.push(s(&LFO_SHAPES));
        v.push(s(&LFO_DIV_NAMES));
        v.push(s(&["Voice", "Global", "One-shot"]));
        v.push(s(&["Off", "Loop", "One-shot"]));
        v.push(s(&ARP_PATTERNS));
        v.push(s(&ARP_DIV_NAMES));
        v.push(s(&RHYTHM_NAMES));
        v.push(s(&["Off", "Arp", "Sequencer"]));
        v.push(s(&["Filter 1", "Filter 2", "Both", "Direct"]));
        v.push(s(&["Filter 1", "Filter 2", "Direct"]));
        v.push(s(&["Serial", "Parallel"]));
        v.push(s(&["Poly", "Mono", "Legato"]));
        v.push(s(&["Single", "Layer", "Split"]));
        v.push(s(&["Sine", "Triangle", "Saw", "Pulse", "Table", "Noise", "Organ", "Vowel"]));
        v.push(s(&["Off", "Kernel 1", "Kernel 2", "Kernel 3", "Kernel 4", "Kernel 5", "Kernel 6"]));
        v.push(s(&["Custom", "Stack", "Pairs", "Chain", "Triple", "Star", "Ring", "Wide"]));
        v.push(s(&["Voice loop", "Voice one-shot", "Global"]));
        v.push(s(&["Oscillators", "Kernels", "Mixer", "Filters", "Envelopes", "LFOs", "Komplex", "Matrix", "Effects", "Voice", "Arp", "Steps", "Macros"]));
        v
    });
    &all[n as usize]
}

pub const PAGES: usize = 13;
pub const PG_OSC: usize = 0;
pub const PG_KERN: usize = 1;
pub const PG_MIX: usize = 2;
pub const PG_FILT: usize = 3;
pub const PG_ENV: usize = 4;
pub const PG_LFO: usize = 5;
pub const PG_KOM: usize = 6;
pub const PG_MATRIX: usize = 7;
pub const PG_FX: usize = 8;
pub const PG_VOICE: usize = 9;
pub const PG_ARP: usize = 10;
pub const PG_STEPS: usize = 11;
pub const PG_MACRO: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Lin { lo: f32, hi: f32, unit: &'static str, dec: u8 },
    Exp { lo: f32, hi: f32, unit: &'static str },
    /// 0 at zero, otherwise a cubic ramp up to `max` seconds.
    Time { max: f32 },
    Count { lo: i32, hi: i32 },
    Names(Names),
    Flag,
    Pct,
    Bipolar,
    /// A model-dependent oscillator parameter (osc, index).
    OscP(usize, usize),
    /// A model-dependent effect parameter (slot, index); the layer's effect kind picks the label.
    FxP(usize, usize),
}

#[derive(Clone, Debug)]
pub struct Spec {
    pub key: String,
    pub name: String,
    pub kind: Kind,
    pub def: f32,
}

impl Spec {
    /// Number of distinct values of a stepped control, 0 for a continuous one.
    pub fn steps(&self) -> usize {
        match self.kind {
            Kind::Count { lo, hi } => (hi - lo + 1) as usize,
            Kind::Names(n) => names(n).len(),
            Kind::Flag => 2,
            _ => 0,
        }
    }

    pub fn idx(&self, n: f32) -> usize {
        let s = self.steps();
        if s < 2 { 0 } else { (clamp01(n) * (s - 1) as f32 + 0.5) as usize }
    }

    pub fn norm_of_idx(&self, i: usize) -> f32 {
        let s = self.steps();
        if s < 2 { 0.0 } else { i.min(s - 1) as f32 / (s - 1) as f32 }
    }

    /// The real-world value of a normalised position.
    pub fn value(&self, n: f32) -> f32 {
        let n = clamp01(n);
        match self.kind {
            Kind::Lin { lo, hi, .. } => lerp(lo, hi, n),
            Kind::Exp { lo, hi, .. } => exp_map(n, lo, hi),
            Kind::Time { max } => max * n * n * n,
            Kind::Count { lo, .. } => (lo + self.idx(n) as i32) as f32,
            Kind::Bipolar => n * 2.0 - 1.0,
            Kind::Flag => self.idx(n) as f32,
            _ => n,
        }
    }

    pub fn text(&self, n: f32) -> String {
        let v = self.value(n);
        match self.kind {
            Kind::Lin { unit, dec, .. } => format!("{v:.*}{unit}", dec as usize),
            Kind::Exp { unit, hi, .. } => {
                if hi >= 1000.0 && v >= 1000.0 { format!("{:.2} k{unit}", v / 1000.0) } else { format!("{v:.1} {unit}") }
            }
            Kind::Time { .. } => {
                if v < 0.0005 { "0 ms".into() } else if v < 1.0 { format!("{:.0} ms", v * 1000.0) } else { format!("{v:.2} s") }
            }
            Kind::Count { .. } => format!("{:+}", v as i32).replace("+0", "0"),
            Kind::Names(nm) => names(nm).get(self.idx(n)).cloned().unwrap_or_default(),
            Kind::Flag => if v > 0.5 { "On".into() } else { "Off".into() },
            Kind::Pct => format!("{:.0}%", v * 100.0),
            Kind::Bipolar => format!("{:+.0}%", v * 100.0),
            _ => format!("{:.0}%", v * 100.0),
        }
    }
}

// ----------------------------------------------------------------------------- ids
#[derive(Clone, Debug, Default)]
pub struct KernIds {
    pub src: usize,
    pub pos: usize,
    pub ratio: usize,
    pub fine: usize,
    pub keytrack: usize,
    pub level: usize,
    pub pan: usize,
    pub mod_src: usize,
    pub mod_type: usize,
    pub mod_amt: usize,
    pub self_mod: usize,
    pub a: usize,
    pub d: usize,
    pub s: usize,
    pub r: usize,
    pub out: usize,
}
#[derive(Clone, Debug, Default)]
pub struct OscIds {
    pub model: usize,
    pub p: [usize; NP],
    pub semi: usize,
    pub fine: usize,
    pub level: usize,
    pub pan: usize,
    pub route: usize,
    pub keytrack: usize,
    pub retrig: usize,
    pub kern: [KernIds; NK],
}
#[derive(Clone, Debug, Default)]
pub struct FiltIds {
    pub model: usize,
    pub mode: usize,
    pub cutoff: usize,
    pub res: usize,
    pub drive: usize,
    pub keytrack: usize,
    pub env_amt: usize,
    pub fm_amt: usize,
    pub pan: usize,
}
#[derive(Clone, Debug, Default)]
pub struct EnvIds {
    pub delay: usize,
    pub attack: usize,
    pub decay: usize,
    pub sustain: usize,
    pub release: usize,
    pub c_attack: usize,
    pub c_decay: usize,
    pub c_release: usize,
    pub looped: usize,
    pub key_time: usize,
    pub legato: usize,
}
#[derive(Clone, Debug, Default)]
pub struct LfoIds {
    pub shape: usize,
    pub hz: usize,
    pub sync: usize,
    pub div: usize,
    pub phase: usize,
    pub delay: usize,
    pub fade_in: usize,
    pub fade_out: usize,
    pub mode: usize,
    pub keytrack: usize,
    pub bipolar: usize,
    pub symmetry: usize,
}
#[derive(Clone, Debug, Default)]
pub struct KomIds {
    pub hz: usize,
    pub sync: usize,
    pub div: usize,
    pub blend: usize,
    pub warp: usize,
    pub slew: usize,
    pub jitter: usize,
    pub mode: usize,
    pub a: [usize; 8],
    pub b: [usize; 8],
}
#[derive(Clone, Debug, Default)]
pub struct LIds {
    pub osc: [OscIds; NOSC],
    pub ring: usize,
    pub ring_route: usize,
    pub noise: usize,
    pub noise_route: usize,
    pub filt: [FiltIds; 2],
    pub filt_routing: usize,
    pub former: [usize; 6],
    pub amp: [usize; 3],
    pub env: [EnvIds; NENV],
    pub lfo: [LfoIds; NLFO],
    pub kom: KomIds,
    pub slot: Vec<[usize; 4]>,
    pub fx: [[usize; 7]; NFX],
    pub play: [usize; 12],
    pub len: usize,
}
#[derive(Clone, Debug, Default)]
pub struct StepIds {
    pub on: usize,
    pub tie: usize,
    pub note: usize,
    pub vel: usize,
    pub gate: usize,
    pub lane: [usize; 2],
}
#[derive(Clone, Debug, Default)]
pub struct GIds {
    pub layer_mode: usize,
    pub split: usize,
    pub macros: [usize; NMACRO],
    pub master: usize,
    pub comp: usize,
    pub bass: usize,
    /// Output trim in dB; the last parameter of the layout so no older saved index moves.
    pub trim: usize,
    pub arp_mode: usize,
    pub pattern: usize,
    pub octaves: usize,
    pub div: usize,
    pub gate: usize,
    pub swing: usize,
    pub rhythm: usize,
    pub rhythm_on: usize,
    pub latch: usize,
    pub vel_fixed: usize,
    pub seq_len: usize,
    pub steps: Vec<StepIds>,
}

pub struct Layout {
    pub specs: Vec<Spec>,
    pub g: GIds,
    pub l: LIds,
    pub gbase: usize,
    pub lbase: [usize; NLAYER],
    pub abase: usize,
}

struct B {
    v: Vec<Spec>,
    prefix: String,
    origin: usize,
}

impl B {
    fn scope(&mut self, extra: String) -> String {
        let old = self.prefix.clone();
        self.prefix = format!("{old}{extra}");
        old
    }
    fn add(&mut self, key: &str, name: &str, kind: Kind, def: f32) -> usize {
        self.v.push(Spec { key: format!("{}{}", self.prefix, key), name: name.to_string(), kind, def });
        self.v.len() - 1 - self.origin
    }
    fn pct(&mut self, key: &str, name: &str, def: f32) -> usize {
        self.add(key, name, Kind::Pct, def)
    }
    fn bip(&mut self, key: &str, name: &str, def: f32) -> usize {
        self.add(key, name, Kind::Bipolar, def * 0.5 + 0.5)
    }
    fn flag(&mut self, key: &str, name: &str, def: bool) -> usize {
        self.add(key, name, Kind::Flag, if def { 1.0 } else { 0.0 })
    }
    fn nm(&mut self, key: &str, name: &str, n: Names, def: usize) -> usize {
        let s = names(n).len();
        self.add(key, name, Kind::Names(n), if s < 2 { 0.0 } else { def as f32 / (s - 1) as f32 })
    }
    fn count(&mut self, key: &str, name: &str, lo: i32, hi: i32, def: i32) -> usize {
        self.add(key, name, Kind::Count { lo, hi }, (def - lo) as f32 / (hi - lo) as f32)
    }
    fn time(&mut self, key: &str, name: &str, max: f32, def_s: f32) -> usize {
        let n = (def_s / max).max(0.0).cbrt();
        self.add(key, name, Kind::Time { max }, n)
    }
    fn exp(&mut self, key: &str, name: &str, lo: f32, hi: f32, unit: &'static str, def: f32) -> usize {
        self.add(key, name, Kind::Exp { lo, hi, unit }, exp_unmap(def, lo, hi))
    }
    fn lin(&mut self, key: &str, name: &str, lo: f32, hi: f32, unit: &'static str, dec: u8, def: f32) -> usize {
        self.add(key, name, Kind::Lin { lo, hi, unit, dec }, (def - lo) / (hi - lo))
    }
}

fn norm_p(x: f32) -> f32 {
    x
}

fn build_layer(b: &mut B, l: usize) -> LIds {
    let def = LayerPatch::default();
    let mut ids = LIds::default();
    ids.slot = vec![[0; 4]; NSLOT];
    b.prefix = format!("L{l}.");
    let start = b.v.len();
    b.origin = start;
    for o in 0..NOSC {
        let d = &def.osc[o];
        let sub = format!("o{o}.");
        let old = b.scope(sub);
        let mut oi = OscIds::default();
        oi.model = b.nm("model", "Model", Names::OscModel, d.model);
        for k in 0..NP {
            oi.p[k] = b.add(&format!("p{k}"), &format!("Param {}", k + 1), Kind::OscP(o, k), norm_p(d.p[k]));
        }
        oi.semi = b.count("semi", "Semitones", -48, 48, 0);
        oi.fine = b.lin("fine", "Fine", -100.0, 100.0, " ct", 0, 0.0);
        oi.level = b.pct("level", "Level", d.level);
        oi.pan = b.bip("pan", "Pan", 0.0);
        oi.route = b.nm("route", "Output to", Names::Route, 0);
        oi.keytrack = b.pct("kt", "Key track", 1.0);
        oi.retrig = b.flag("retrig", "Phase reset", false);
        for k in 0..NK {
            let kd = KernelP { level: if k == 0 { 1.0 } else { 0.0 }, ..KernelP::default() };
            let ko = b.scope(format!("k{k}."));
            let mut ki = KernIds::default();
            ki.src = b.nm("src", "Source", Names::KernSrc, kd.src);
            ki.pos = b.pct("pos", "Table pos", 0.0);
            ki.ratio = b.count("ratio", "Ratio", 0, 31, 4);
            ki.fine = b.lin("fine", "Fine", -100.0, 100.0, " ct", 0, 0.0);
            ki.keytrack = b.pct("kt", "Key track", 1.0);
            ki.level = b.pct("level", "Level", kd.level);
            ki.pan = b.bip("pan", "Pan", 0.0);
            ki.mod_src = b.nm("msrc", "Mod from", Names::KernMod, 0);
            ki.mod_type = b.count("mtype", "Mod type", 0, 4, 0);
            ki.mod_amt = b.pct("mamt", "Mod amount", 0.0);
            ki.self_mod = b.pct("self", "Feedback", 0.0);
            ki.a = b.time("a", "Attack", 10.0, 0.005);
            ki.d = b.time("d", "Decay", 10.0, 0.5);
            ki.s = b.pct("s", "Sustain", 0.7);
            ki.r = b.time("r", "Release", 10.0, 0.3);
            ki.out = b.flag("out", "Audible", true);
            b.prefix = ko;
            oi.kern[k] = ki;
        }
        b.prefix = old;
        ids.osc[o] = oi;
    }
    ids.ring = b.pct("ring", "Ring mod", 0.0);
    ids.ring_route = b.nm("ringr", "Ring to", Names::RouteMix, 0);
    ids.noise = b.pct("noise", "Noise", 0.0);
    ids.noise_route = b.nm("noiser", "Noise to", Names::RouteMix, 0);
    for f in 0..2 {
        let d = &def.filt[f];
        let old = b.scope(format!("f{f}."));
        let fi = FiltIds {
            model: b.nm("model", "Model", Names::FiltModel, d.model),
            mode: b.nm("mode", "Mode", Names::FiltMode, d.mode),
            cutoff: b.add("cut", "Cutoff", Kind::Exp { lo: 20.0, hi: 20000.0, unit: "Hz" }, d.cutoff),
            res: b.pct("res", "Resonance", d.res),
            drive: b.pct("drive", "Drive", 0.0),
            keytrack: b.pct("kt", "Key track", d.keytrack),
            env_amt: b.lin("env", "Env 2 amount", -8.0, 8.0, " oct", 1, 0.0),
            fm_amt: b.lin("fm", "Osc 1 FM", -4.0, 4.0, " oct", 1, 0.0),
            pan: b.bip("pan", "Pan", 0.0),
        };
        b.prefix = old;
        ids.filt[f] = fi;
    }
    ids.filt_routing = b.nm(&format!("route"), "Routing", Names::Routing, 0);
    {
        let old = b.scope(format!("fo."));
        ids.former = [
            b.nm("mode", "Former mode", Names::FormerMode, 0),
            b.pct("a", "Former A", 0.0),
            b.pct("b", "Former B", 0.0),
            b.pct("freq", "Former freq", 0.5),
            b.pct("mix", "Former mix", 0.0),
            b.nm("pos", "Former place", Names::FormerPos, 2),
        ];
        ids.amp = [b.pct("level", "Amp level", def.amp_level), b.bip("pan", "Amp pan", 0.0), b.pct("vel", "Velocity", def.vel_sens)];
        b.prefix = old;
    }
    for e in 0..NENV {
        let d = &def.env[e];
        let old = b.scope(format!("e{e}."));
        let ei = EnvIds {
            delay: b.time("delay", "Delay", 5.0, 0.0),
            attack: b.time("a", "Attack", 10.0, d.attack),
            decay: b.time("d", "Decay", 10.0, d.decay),
            sustain: b.pct("s", "Sustain", if e == 0 { 1.0 } else { d.sustain }),
            release: b.time("r", "Release", 10.0, d.release),
            c_attack: b.bip("ca", "Attack curve", d.c_attack),
            c_decay: b.bip("cd", "Decay curve", d.c_decay),
            c_release: b.bip("cr", "Release curve", d.c_release),
            looped: b.nm("loop", "Loop", Names::LoopMode, 0),
            key_time: b.bip("kt", "Key time", 0.0),
            legato: b.flag("legato", "Legato", false),
        };
        b.prefix = old;
        ids.env[e] = ei;
    }
    for i in 0..NLFO {
        let old = b.scope(format!("lfo{i}."));
        let li = LfoIds {
            shape: b.nm("shape", "Shape", Names::LfoShape, 0),
            hz: b.exp("hz", "Rate", 0.02, 40.0, "Hz", 5.0),
            sync: b.flag("sync", "Tempo sync", false),
            div: b.nm("div", "Division", Names::LfoDiv, 7),
            phase: b.pct("phase", "Start phase", 0.0),
            delay: b.time("delay", "Delay", 8.0, 0.0),
            fade_in: b.time("fin", "Fade in", 8.0, 0.0),
            fade_out: b.time("fout", "Fade out", 8.0, 0.0),
            mode: b.nm("mode", "Mode", Names::LfoMode, 0),
            keytrack: b.bip("kt", "Key track", 0.0),
            bipolar: b.flag("bi", "Bipolar", true),
            symmetry: b.pct("sym", "Symmetry", 0.5),
        };
        b.prefix = old;
        ids.lfo[i] = li;
    }
    {
        let old = b.scope(format!("kom."));
        let mut k = KomIds {
            hz: b.exp("hz", "Rate", 0.02, 40.0, "Hz", 1.0),
            sync: b.flag("sync", "Tempo sync", false),
            div: b.nm("div", "Division", Names::LfoDiv, 3),
            blend: b.pct("blend", "Blend A-B", 0.0),
            warp: b.bip("warp", "Warp", 0.0),
            slew: b.pct("slew", "Slew", 0.0),
            jitter: b.pct("jit", "Jitter", 0.0),
            mode: b.nm("mode", "Mode", Names::KomMode, 0),
            ..Default::default()
        };
        let kd = super::modsrc::KomP::default();
        for i in 0..8 {
            k.a[i] = b.add(&format!("a{i}"), &format!("A point {}", i + 1), Kind::Bipolar, kd.a[i] * 0.5 + 0.5);
        }
        for i in 0..8 {
            k.b[i] = b.add(&format!("b{i}"), &format!("B point {}", i + 1), Kind::Bipolar, kd.b[i] * 0.5 + 0.5);
        }
        b.prefix = old;
        ids.kom = k;
    }
    for s in 0..NSLOT {
        let old = b.scope(format!("m{s}."));
        ids.slot[s] = [b.nm("src", "Source", Names::Src, 0), b.nm("dst", "Destination", Names::Dst, 0), b.bip("amt", "Amount", 0.0), b.nm("via", "Via", Names::Src, 0)];
        b.prefix = old;
    }
    for s in 0..NFX {
        let old = b.scope(format!("fx{s}."));
        ids.fx[s][0] = b.nm("kind", "Effect", Names::FxKind, 0);
        for k in 0..6 {
            ids.fx[s][1 + k] = b.add(&format!("p{k}"), &format!("Param {}", k + 1), Kind::FxP(s, k), 0.5);
        }
        b.prefix = old;
    }
    {
        let old = b.scope(format!("v."));
        ids.play = [
            b.nm("play", "Play mode", Names::PlayMode, 0),
            b.time("glide", "Glide", 4.0, 0.0),
            b.flag("galways", "Glide always", false),
            b.lin("bend", "Bend range", 0.0, 24.0, " st", 0, 2.0),
            b.count("trans", "Transpose", -24, 24, 0),
            b.count("klo", "Key low", 0, 127, 0),
            b.count("khi", "Key high", 0, 127, 127),
            b.pct("level", "Layer level", def.level),
            b.bip("pan", "Layer pan", 0.0),
            b.count("uni", "Unison", 1, 8, 1),
            b.pct("udet", "Uni detune", def.uni_detune),
            b.pct("uspr", "Uni spread", def.uni_spread),
        ];
        b.prefix = old;
    }
    b.prefix.clear();
    b.origin = 0;
    ids.len = b.v.len() - start;
    ids
}

static LAYOUT: OnceLock<Layout> = OnceLock::new();

pub fn layout() -> &'static Layout {
    LAYOUT.get_or_init(build_layout)
}

fn build_layout() -> Layout {
    let mut b = B { v: Vec::new(), prefix: String::new(), origin: 0 };
    let mut g = GIds::default();
    let gbase = 0;
    g.layer_mode = b.nm("g.mode", "Layer mode", Names::LayerMode, 0);
    g.split = b.count("g.split", "Split key", 0, 127, 60);
    for i in 0..NMACRO {
        g.macros[i] = b.pct(&format!("g.macro{i}"), &format!("Macro {}", i + 1), 0.0);
    }
    g.master = b.pct("g.master", "Master", 0.8);
    g.comp = b.pct("g.comp", "Compressor", 0.0);
    g.bass = b.pct("g.bass", "Bass boost", 0.0);
    let mut lbase = [0usize; NLAYER];
    let mut lids = None;
    for l in 0..NLAYER {
        lbase[l] = b.v.len();
        let ids = build_layer(&mut b, l);
        if lids.is_none() {
            lids = Some(ids);
        }
    }
    let abase = b.v.len();
    g.arp_mode = b.nm("a.mode", "Arp mode", Names::ArpMode, 0);
    g.pattern = b.nm("a.pat", "Pattern", Names::ArpPat, 0);
    g.octaves = b.count("a.oct", "Octaves", 1, 4, 1);
    g.div = b.nm("a.div", "Rate", Names::ArpDiv, 5);
    g.gate = b.pct("a.gate", "Gate", 0.6);
    g.swing = b.pct("a.swing", "Swing", 0.0);
    g.rhythm = b.nm("a.rhy", "Rhythm", Names::Rhythm, 0);
    g.rhythm_on = b.flag("a.rhyon", "Rhythm on", false);
    g.latch = b.flag("a.latch", "Latch", false);
    g.vel_fixed = b.pct("a.vel", "Fixed velocity", 0.0);
    g.seq_len = b.count("a.len", "Seq length", 1, 32, 16);
    let sd = SeqStep::default();
    for i in 0..STEPS {
        let old = std::mem::replace(&mut b.prefix, format!("a.s{i}."));
        g.steps.push(StepIds {
            on: b.flag("on", "Step on", true),
            tie: b.flag("tie", "Tie", false),
            note: b.count("note", "Note", -24, 24, 0),
            vel: b.pct("vel", "Velocity", sd.vel),
            gate: b.pct("gate", "Gate", sd.gate),
            lane: [b.bip("l1", "Lane 1", 0.0), b.bip("l2", "Lane 2", 0.0)],
        });
        b.prefix = old;
    }
    g.trim = b.lin("g.trim", "Trim", -24.0, 24.0, " dB", 1, 0.0);
    Layout { specs: b.v, g, l: lids.unwrap(), gbase, lbase, abase }
}

impl Layout {
    pub fn len(&self) -> usize {
        self.specs.len()
    }
    /// Index of layer-local parameter `local` in layer `l`.
    pub fn id(&self, l: usize, local: usize) -> usize {
        self.lbase[l.min(NLAYER - 1)] + local
    }
    pub fn defaults(&self) -> Vec<f32> {
        self.specs.iter().map(|s| s.def).collect()
    }
}

/// Model-dependent label of generic oscillator parameter `k`.
pub fn osc_label(model: usize, k: usize) -> &'static str {
    const L: [[&str; NP]; 5] = [
        ["Table", "Position", "Travel", "Travel mode", "Wrap", "Phase", "Noisy", "Spectrum", "Brilliance", "Spec track", "Quality", "Interpolation", "Sync div", "Bend"],
        ["Shape", "Pulse width", "Sub", "Sync ratio", "Sync", "Kernels", "Detune", "Spread", "Interval 1", "Interval 2", "Interval 3", "Interval 4", "Phase rand", "Level tilt"],
        ["Source", "Mode", "Start", "End", "Grain size", "Density", "Grain pos", "Pos spread", "Pitch spread", "Reverse", "Window", "Pan spread", "Pitch track", "Grains"],
        ["Structure", "Exciter", "Excite smp", "Decay", "Damping", "Brightness", "Inharmonic", "Strike pos", "Modes", "Odd/even", "Bow", "Burst", "Spread", "Vel sens"],
        ["Kernels", "Feedback", "Timbre", "Ratio", "Time", "Balance", "Fb macro", "Algorithm", "Detune", "Width", "Noise", "Level comp", "Vel to mod", "Stretch"],
    ];
    L[model.min(4)][k.min(NP - 1)]
}

/// How many steps generic oscillator parameter `k` of `model` has (0 = continuous).
pub fn osc_steps(model: usize, k: usize) -> usize {
    match (model.min(4), k) {
        (0, 0) => tables::TABLE_COUNT,
        (0, 3) => 6,
        (0, 4) => 2,
        (0, 10) => 4,
        (0, 11) => 5,
        (0, 12) => 16,
        (1, 0) => 4,
        (1, 4) => 2,
        (1, 5) => 8,
        (2, 0) => samples::SAMPLE_COUNT,
        (2, 1) => 3,
        (2, 13) => 8,
        (3, 0) => 8,
        (3, 1) => 6,
        (3, 2) => samples::SAMPLE_COUNT,
        (3, 8) => 32,
        (4, 0) => 6,
        (4, 7) => 8,
        _ => 0,
    }
}

pub fn osc_text(model: usize, k: usize, n: f32) -> String {
    let steps = osc_steps(model, k);
    let i = if steps > 1 { (clamp01(n) * (steps - 1) as f32 + 0.5) as usize } else { 0 };
    let t = |l: &[&str]| l.get(i).copied().unwrap_or("").to_string();
    match (model.min(4), k) {
        (0, 0) => tables::names().get(i).copied().unwrap_or("").to_string(),
        (0, 1) => format!("Frame {}", (clamp01(n) * 63.0 + 0.5) as usize + 1),
        (0, 3) => t(&["Cycle", "Free run", "Tempo sync", "One-shot", "Ping-pong", "Triangle"]),
        (0, 4) => t(&["Clamp", "Wrap"]),
        (0, 10) => t(&["Clean", "Soft", "Hard", "Mellow"]),
        (0, 11) => t(&["Stepped", "Linear", "Smooth", "Cubic", "Coarse"]),
        (0, 12) => super::osc_wt::SYNC_DIVS.get(i).map(|d| format!("{d} beats")).unwrap_or_default(),
        (1, 0) => format!("{}", ["Sine", "Triangle", "Saw", "Pulse"][((clamp01(n) * 3.0 + 0.5) as usize).min(3)]),
        (1, 4) => t(&["Off", "On"]),
        (1, 5) => format!("{}", i + 1),
        (1, 3) => format!("x{:.2}", 1.0 + n * 7.0),
        (1, 8) | (1, 9) | (1, 10) | (1, 11) => format!("{:+.0} st", (n * 2.0 - 1.0) * 24.0),
        (2, 0) => samples::bank().get(i).map(|s| s.name.to_string()).unwrap_or_default(),
        (2, 1) => t(&["One-shot", "Loop", "Granular"]),
        (2, 13) => format!("{}", i + 1),
        (3, 0) => t(&["String", "Plate", "Bar", "Membrane", "Pipe", "Bell", "Glass", "Marimba"]),
        (3, 1) => t(&["Noise", "Impulse", "Buzz", "Sample", "Soft noise", "Click"]),
        (3, 2) => samples::bank().get(i).map(|s| s.name.to_string()).unwrap_or_default(),
        (3, 8) => format!("{}", i + 1),
        (4, 0) => format!("{}", i + 1),
        (4, 7) => t(&["Custom", "Stack", "Pairs", "Chain", "Triple", "Star", "Ring", "Wide"]),
        _ => format!("{:.0}%", n * 100.0),
    }
}

/// Label and value text of an effect parameter for the given effect kind.
pub fn fx_label(kind: usize, k: usize) -> &'static str {
    FX_PARAMS[kind.min(FX_COUNT - 1)][k.min(5)]
}

// ----------------------------------------------------------------------------- decode
pub fn decode(vals: &[f32], lay: &Layout, out: &mut Patch, arp: &mut ArpP) {
    let sp = &lay.specs;
    let g = &lay.g;
    let v = |i: usize| sp[i].value(vals[i]);
    let ix = |i: usize| sp[i].idx(vals[i]);
    let n = |i: usize| vals[i];
    out.layer_mode = ix(g.layer_mode);
    out.split = v(g.split) as u8;
    for i in 0..NMACRO {
        out.macros[i] = n(g.macros[i]);
    }
    out.master = n(g.master);
    out.comp = n(g.comp);
    out.bass = n(g.bass);
    out.trim = v(g.trim);
    for l in 0..NLAYER {
        let base = lay.lbase[l];
        let li = &lay.l;
        let lp = &mut out.layers[l];
        let o = |local: usize| base + local;
        for oi in 0..NOSC {
            let ids = &li.osc[oi];
            let op = &mut lp.osc[oi];
            op.model = ix(o(ids.model));
            for k in 0..NP {
                op.p[k] = n(o(ids.p[k]));
            }
            op.semi = v(o(ids.semi)) + v(o(ids.fine)) / 100.0;
            op.level = n(o(ids.level));
            op.pan = v(o(ids.pan));
            op.route = ix(o(ids.route));
            op.keytrack = n(o(ids.keytrack));
            op.retrig = v(o(ids.retrig)) > 0.5;
            for k in 0..NK {
                let ki = &ids.kern[k];
                let kp = &mut op.kern[k];
                kp.src = ix(o(ki.src));
                kp.pos = n(o(ki.pos));
                kp.ratio = super::osc_kern::RATIOS[(v(o(ki.ratio)) as usize).min(31)];
                kp.fine_cents = v(o(ki.fine));
                kp.keytrack = n(o(ki.keytrack));
                kp.level = n(o(ki.level));
                kp.pan = v(o(ki.pan));
                kp.mod_src = ix(o(ki.mod_src));
                kp.mod_type = v(o(ki.mod_type)) as usize;
                kp.mod_amt = n(o(ki.mod_amt));
                kp.self_mod = n(o(ki.self_mod));
                kp.a = v(o(ki.a)).max(0.0005);
                kp.d = v(o(ki.d)).max(0.0005);
                kp.s = n(o(ki.s));
                kp.r = v(o(ki.r)).max(0.0005);
                kp.out = v(o(ki.out)) > 0.5;
            }
        }
        lp.ring = n(o(li.ring));
        lp.ring_route = ix(o(li.ring_route));
        lp.noise = n(o(li.noise));
        lp.noise_route = ix(o(li.noise_route));
        for f in 0..2 {
            let fi = &li.filt[f];
            let fp = &mut lp.filt[f];
            fp.model = ix(o(fi.model));
            fp.mode = ix(o(fi.mode));
            fp.cutoff = n(o(fi.cutoff));
            fp.res = n(o(fi.res));
            fp.drive = n(o(fi.drive));
            fp.keytrack = n(o(fi.keytrack));
            fp.env_amt = v(o(fi.env_amt));
            fp.fm_amt = v(o(fi.fm_amt));
            fp.pan = v(o(fi.pan));
        }
        lp.filt_routing = ix(o(li.filt_routing));
        lp.former = FormerPatch { mode: ix(o(li.former[0])), a: n(o(li.former[1])), b: n(o(li.former[2])), freq: n(o(li.former[3])), mix: n(o(li.former[4])), pos: ix(o(li.former[5])) };
        lp.amp_level = n(o(li.amp[0]));
        lp.amp_pan = v(o(li.amp[1]));
        lp.vel_sens = n(o(li.amp[2]));
        for e in 0..NENV {
            let ei = &li.env[e];
            let ep = &mut lp.env[e];
            ep.delay = v(o(ei.delay));
            ep.attack = v(o(ei.attack));
            ep.decay = v(o(ei.decay));
            ep.sustain = n(o(ei.sustain));
            ep.release = v(o(ei.release));
            ep.c_attack = v(o(ei.c_attack));
            ep.c_decay = v(o(ei.c_decay));
            ep.c_release = v(o(ei.c_release));
            ep.looped = ix(o(ei.looped));
            ep.key_time = v(o(ei.key_time));
            ep.legato = v(o(ei.legato)) > 0.5;
        }
        for i in 0..NLFO {
            let ii = &li.lfo[i];
            let lf = &mut lp.lfo[i];
            lf.shape = ix(o(ii.shape));
            lf.hz = v(o(ii.hz));
            lf.sync = v(o(ii.sync)) > 0.5;
            lf.beats = LFO_DIVS[ix(o(ii.div)).min(15)];
            lf.phase0 = n(o(ii.phase));
            lf.delay = v(o(ii.delay));
            lf.fade_in = v(o(ii.fade_in));
            lf.fade_out = v(o(ii.fade_out));
            lf.mode = ix(o(ii.mode));
            lf.key_track = v(o(ii.keytrack));
            lf.bipolar = v(o(ii.bipolar)) > 0.5;
            lf.symmetry = n(o(ii.symmetry));
        }
        let ki = &li.kom;
        let kp = &mut lp.kom;
        kp.hz = v(o(ki.hz));
        kp.sync = v(o(ki.sync)) > 0.5;
        kp.beats = LFO_DIVS[ix(o(ki.div)).min(15)];
        kp.blend = n(o(ki.blend));
        kp.warp = v(o(ki.warp));
        kp.slew = n(o(ki.slew));
        kp.jitter = n(o(ki.jitter));
        kp.mode = ix(o(ki.mode));
        for i in 0..8 {
            kp.a[i] = v(o(ki.a[i]));
            kp.b[i] = v(o(ki.b[i]));
        }
        for s in 0..NSLOT {
            let si = &li.slot[s];
            lp.slots[s] = Slot { src: ix(o(si[0])), dst: ix(o(si[1])), amt: v(o(si[2])), via: ix(o(si[3])) };
        }
        for s in 0..NFX {
            let fi = &li.fx[s];
            lp.fx[s].kind = ix(o(fi[0]));
            for k in 0..6 {
                lp.fx[s].p[k] = n(o(fi[1 + k]));
            }
        }
        let pl = &li.play;
        lp.play = ix(o(pl[0]));
        lp.glide = v(o(pl[1]));
        lp.glide_always = v(o(pl[2])) > 0.5;
        lp.bend_range = v(o(pl[3]));
        lp.transpose = v(o(pl[4]));
        lp.key_lo = v(o(pl[5])) as u8;
        lp.key_hi = v(o(pl[6])) as u8;
        lp.level = n(o(pl[7]));
        lp.pan = v(o(pl[8]));
        lp.unison = v(o(pl[9])) as usize;
        lp.uni_detune = n(o(pl[10]));
        lp.uni_spread = n(o(pl[11]));
        lp.active = l == 0 || out.layer_mode != 0;
    }
    arp.mode = ix(g.arp_mode);
    arp.pattern = ix(g.pattern);
    arp.octaves = v(g.octaves) as usize;
    arp.div = ix(g.div);
    arp.gate = n(g.gate);
    arp.swing = n(g.swing);
    arp.rhythm = ix(g.rhythm);
    arp.rhythm_on = v(g.rhythm_on) > 0.5;
    arp.latch = v(g.latch) > 0.5;
    arp.vel_fixed = n(g.vel_fixed);
    arp.seq_len = v(g.seq_len) as usize;
    for i in 0..STEPS {
        let s = &g.steps[i];
        arp.seq[i] = SeqStep { on: v(s.on) > 0.5, tie: v(s.tie) > 0.5, note: v(s.note) as i8, vel: n(s.vel), gate: n(s.gate), lane: [v(s.lane[0]), v(s.lane[1])] };
    }
}

/// Writes a built program (patch + arp) back into a value array, so factory presets load into the
/// same store the controls edit.
pub fn encode(prog: &super::presets::Program, lay: &Layout, vals: &mut [f32]) {
    let sp = &lay.specs;
    let inv = |i: usize, x: f32| -> f32 {
        // value -> normalised, per kind
        match sp[i].kind {
            Kind::Lin { lo, hi, .. } => clamp01((x - lo) / (hi - lo)),
            Kind::Exp { lo, hi, .. } => exp_unmap(x.max(lo), lo, hi),
            Kind::Time { max } => clamp01((x / max).max(0.0).cbrt()),
            Kind::Count { lo, hi } => clamp01((x - lo as f32) / (hi - lo) as f32),
            Kind::Bipolar => clamp01(x * 0.5 + 0.5),
            Kind::Names(_) | Kind::Flag => sp[i].norm_of_idx(x.round().max(0.0) as usize),
            _ => clamp01(x),
        }
    };
    let mut raws: Vec<(usize, f32)> = Vec::new();
    let mut set = |i: usize, x: f32| vals[i] = inv(i, x);
    let p = &prog.patch;
    let g = &lay.g;
    set(g.layer_mode, p.layer_mode as f32);
    set(g.split, p.split as f32);
    for i in 0..NMACRO {
        set(g.macros[i], p.macros[i]);
    }
    set(g.master, p.master);
    set(g.comp, p.comp);
    set(g.bass, p.bass);
    set(g.trim, p.trim);
    for l in 0..NLAYER {
        let b = lay.lbase[l];
        let li = &lay.l;
        let lp = &p.layers[l];
        for oi in 0..NOSC {
            let ids = &li.osc[oi];
            let op = &lp.osc[oi];
            set(b + ids.model, op.model as f32);
            for k in 0..NP {
                set(b + ids.p[k], op.p[k]);
            }
            let whole = op.semi.round();
            set(b + ids.semi, whole);
            set(b + ids.fine, (op.semi - whole) * 100.0);
            set(b + ids.level, op.level);
            set(b + ids.pan, op.pan);
            set(b + ids.route, op.route as f32);
            set(b + ids.keytrack, op.keytrack);
            set(b + ids.retrig, op.retrig as u8 as f32);
            for k in 0..NK {
                let ki = &ids.kern[k];
                let kp = &op.kern[k];
                set(b + ki.src, kp.src as f32);
                set(b + ki.pos, kp.pos);
                let ri = super::osc_kern::RATIOS.iter().enumerate().min_by(|a, c| (a.1 - kp.ratio).abs().partial_cmp(&(c.1 - kp.ratio).abs()).unwrap()).map(|x| x.0).unwrap_or(4);
                set(b + ki.ratio, ri as f32);
                set(b + ki.fine, kp.fine_cents);
                set(b + ki.keytrack, kp.keytrack);
                set(b + ki.level, kp.level);
                set(b + ki.pan, kp.pan);
                set(b + ki.mod_src, kp.mod_src as f32);
                set(b + ki.mod_type, kp.mod_type as f32);
                set(b + ki.mod_amt, kp.mod_amt);
                set(b + ki.self_mod, kp.self_mod);
                set(b + ki.a, kp.a);
                set(b + ki.d, kp.d);
                set(b + ki.s, kp.s);
                set(b + ki.r, kp.r);
                set(b + ki.out, kp.out as u8 as f32);
            }
        }
        set(b + li.ring, lp.ring);
        set(b + li.ring_route, lp.ring_route as f32);
        set(b + li.noise, lp.noise);
        set(b + li.noise_route, lp.noise_route as f32);
        for f in 0..2 {
            let fi = &li.filt[f];
            let fp = &lp.filt[f];
            set(b + fi.model, fp.model as f32);
            set(b + fi.mode, fp.mode as f32);
            raws.push((b + fi.cutoff, fp.cutoff));
            set(b + fi.res, fp.res);
            set(b + fi.drive, fp.drive);
            set(b + fi.keytrack, fp.keytrack);
            set(b + fi.env_amt, fp.env_amt);
            set(b + fi.fm_amt, fp.fm_amt);
            set(b + fi.pan, fp.pan);
        }
        set(b + li.filt_routing, lp.filt_routing as f32);
        let fo = &lp.former;
        for (k, x) in [fo.mode as f32, fo.a, fo.b, fo.freq, fo.mix, fo.pos as f32].iter().enumerate() {
            set(b + li.former[k], *x);
        }
        set(b + li.amp[0], lp.amp_level);
        set(b + li.amp[1], lp.amp_pan);
        set(b + li.amp[2], lp.vel_sens);
        for e in 0..NENV {
            let ei = &li.env[e];
            let ep = &lp.env[e];
            set(b + ei.delay, ep.delay);
            set(b + ei.attack, ep.attack);
            set(b + ei.decay, ep.decay);
            set(b + ei.sustain, ep.sustain);
            set(b + ei.release, ep.release);
            set(b + ei.c_attack, ep.c_attack);
            set(b + ei.c_decay, ep.c_decay);
            set(b + ei.c_release, ep.c_release);
            set(b + ei.looped, ep.looped as f32);
            set(b + ei.key_time, ep.key_time);
            set(b + ei.legato, ep.legato as u8 as f32);
        }
        for i in 0..NLFO {
            let ii = &li.lfo[i];
            let lf = &lp.lfo[i];
            set(b + ii.shape, lf.shape as f32);
            set(b + ii.hz, lf.hz);
            set(b + ii.sync, lf.sync as u8 as f32);
            let di = LFO_DIVS.iter().enumerate().min_by(|a, c| (a.1 - lf.beats).abs().partial_cmp(&(c.1 - lf.beats).abs()).unwrap()).map(|x| x.0).unwrap_or(7);
            set(b + ii.div, di as f32);
            set(b + ii.phase, lf.phase0);
            set(b + ii.delay, lf.delay);
            set(b + ii.fade_in, lf.fade_in);
            set(b + ii.fade_out, lf.fade_out);
            set(b + ii.mode, lf.mode as f32);
            set(b + ii.keytrack, lf.key_track);
            set(b + ii.bipolar, lf.bipolar as u8 as f32);
            set(b + ii.symmetry, lf.symmetry);
        }
        let ki = &li.kom;
        let kp = &lp.kom;
        set(b + ki.hz, kp.hz);
        set(b + ki.sync, kp.sync as u8 as f32);
        let di = LFO_DIVS.iter().enumerate().min_by(|a, c| (a.1 - kp.beats).abs().partial_cmp(&(c.1 - kp.beats).abs()).unwrap()).map(|x| x.0).unwrap_or(3);
        set(b + ki.div, di as f32);
        set(b + ki.blend, kp.blend);
        set(b + ki.warp, kp.warp);
        set(b + ki.slew, kp.slew);
        set(b + ki.jitter, kp.jitter);
        set(b + ki.mode, kp.mode as f32);
        for i in 0..8 {
            set(b + ki.a[i], kp.a[i]);
            set(b + ki.b[i], kp.b[i]);
        }
        for s in 0..NSLOT {
            let sl = &lp.slots[s];
            let si = &li.slot[s];
            set(b + si[0], sl.src as f32);
            set(b + si[1], sl.dst as f32);
            set(b + si[2], sl.amt);
            set(b + si[3], sl.via as f32);
        }
        for s in 0..NFX {
            set(b + li.fx[s][0], lp.fx[s].kind as f32);
            for k in 0..6 {
                set(b + li.fx[s][1 + k], lp.fx[s].p[k]);
            }
        }
        let pl = &li.play;
        set(b + pl[0], lp.play as f32);
        set(b + pl[1], lp.glide);
        set(b + pl[2], lp.glide_always as u8 as f32);
        set(b + pl[3], lp.bend_range);
        set(b + pl[4], lp.transpose);
        set(b + pl[5], lp.key_lo as f32);
        set(b + pl[6], lp.key_hi as f32);
        set(b + pl[7], lp.level);
        set(b + pl[8], lp.pan);
        set(b + pl[9], lp.unison as f32);
        set(b + pl[10], lp.uni_detune);
        set(b + pl[11], lp.uni_spread);
    }
    let a = &prog.arp;
    set(g.arp_mode, a.mode as f32);
    set(g.pattern, a.pattern as f32);
    set(g.octaves, a.octaves as f32);
    set(g.div, a.div as f32);
    set(g.gate, a.gate);
    set(g.swing, a.swing);
    set(g.rhythm, a.rhythm as f32);
    set(g.rhythm_on, a.rhythm_on as u8 as f32);
    set(g.latch, a.latch as u8 as f32);
    set(g.vel_fixed, a.vel_fixed);
    set(g.seq_len, a.seq_len as f32);
    for i in 0..STEPS {
        let s = &g.steps[i];
        let st = &a.seq[i];
        set(s.on, st.on as u8 as f32);
        set(s.tie, st.tie as u8 as f32);
        set(s.note, st.note as f32);
        set(s.vel, st.vel);
        set(s.gate, st.gate);
        set(s.lane[0], st.lane[0]);
        set(s.lane[1], st.lane[1]);
    }
    for (i, x) in raws {
        vals[i] = x;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::presets::{build, presets};

    #[test]
    fn keys_are_unique_and_defaults_round_trip_through_decode() {
        let lay = layout();
        let mut k: Vec<&str> = lay.specs.iter().map(|s| s.key.as_str()).collect();
        let n = k.len();
        k.sort();
        k.dedup();
        assert_eq!(k.len(), n, "duplicate keys");
        assert!(n > 1500, "{n}");
        let vals = lay.defaults();
        let mut p = Patch::default();
        let mut a = ArpP::default();
        decode(&vals, lay, &mut p, &mut a);
        let d = Patch::default();
        assert_eq!(p.layers[0].filt[0].mode, d.layers[0].filt[0].mode);
        assert!((p.layers[0].filt[0].cutoff - d.layers[0].filt[0].cutoff).abs() < 1e-5);
        assert_eq!(p.layers[0].osc[0].model, d.layers[0].osc[0].model);
        assert!((p.master - d.master).abs() < 1e-5);
        assert_eq!(p.layers[0].key_hi, 127);
        assert_eq!(p.layers[0].unison, 1);
    }

    #[test]
    fn a_preset_survives_encode_then_decode() {
        let lay = layout();
        for i in [0usize, 7, 12, 20, 30, 40, 44, 52] {
            let prog = build(i);
            let mut vals = lay.defaults();
            encode(&prog, lay, &mut vals);
            let mut p = Patch::default();
            let mut a = ArpP::default();
            decode(&vals, lay, &mut p, &mut a);
            let (x, y) = (&prog.patch.layers[0], &p.layers[0]);
            assert_eq!(x.osc[0].model, y.osc[0].model, "{}", presets()[i].name);
            assert!((x.osc[0].level - y.osc[0].level).abs() < 0.01);
            assert!((x.filt[0].cutoff - y.filt[0].cutoff).abs() < 0.01);
            assert!((x.env[0].attack - y.env[0].attack).abs() < x.env[0].attack * 0.1 + 0.002, "{} {} {}", presets()[i].name, x.env[0].attack, y.env[0].attack);
            assert!((x.env[0].release - y.env[0].release).abs() < x.env[0].release * 0.1 + 0.002);
            for s in 0..NSLOT {
                assert_eq!((x.slots[s].src, x.slots[s].dst, x.slots[s].via), (y.slots[s].src, y.slots[s].dst, y.slots[s].via), "{} slot {s}", presets()[i].name);
                assert!((x.slots[s].amt - y.slots[s].amt).abs() < 0.01);
            }
            assert_eq!(x.fx[0].kind, y.fx[0].kind);
            assert_eq!(prog.arp.mode, a.mode);
            assert_eq!(prog.arp.seq_len, a.seq_len);
            assert_eq!(x.play, y.play);
        }
    }

    #[test]
    fn decoded_presets_sound_like_the_built_ones() {
        use super::super::engine::Engine;
        let lay = layout();
        for i in [0usize, 13, 22, 33, 50] {
            let prog = build(i);
            let mut vals = lay.defaults();
            encode(&prog, lay, &mut vals);
            let mut p = Patch::default();
            let mut a = ArpP::default();
            decode(&vals, lay, &mut p, &mut a);
            let mut e = Engine::new(48000.0);
            e.note_on(&p, 57, 0.9);
            let (mut l, mut r) = (vec![0.0; 512], vec![0.0; 512]);
            let mut peak = 0.0f32;
            for _ in 0..120 {
                e.render(&p, 120.0, 0.0, &mut l, &mut r);
                peak = l.iter().chain(r.iter()).fold(peak, |m, v| m.max(v.abs()));
            }
            assert!(peak > 0.01, "{} silent after a round trip", presets()[i].name);
        }
    }

    #[test]
    fn spec_text_and_steps_are_sane() {
        let lay = layout();
        for s in lay.specs.iter().take(400) {
            let t = s.text(s.def);
            assert!(!t.is_empty() || matches!(s.kind, Kind::Names(_)), "{}", s.key);
            if s.steps() > 1 {
                assert_eq!(s.idx(s.norm_of_idx(s.steps() - 1)), s.steps() - 1);
            }
        }
        assert_eq!(osc_label(0, 0), "Table");
        assert_eq!(osc_text(0, 0, 0.0), "Sine > Saw");
    }
}
