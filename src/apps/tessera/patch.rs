//! The decoded, typed patch the engine plays, and the modulation-matrix vocabulary (sources and
//! destinations). The app turns its flat 0..1 control array into this struct once per block.

use super::filter::{MODEL_SVF};
use super::fx::FX_COUNT;
use super::modsrc::{EnvP, KomP, LfoP};
use super::osc::{KernelP, MODEL_KERNELS, MODEL_PARTICLE, MODEL_RESONATOR, MODEL_WAVEFORM, MODEL_WAVETABLE, NP};

pub const NOSC: usize = 3;
pub const NENV: usize = 6;
pub const NLFO: usize = 6;
pub const NSLOT: usize = 40;
pub const NFX: usize = 5;
pub const NK: usize = 6;
pub const NMACRO: usize = 4;
pub const NLAYER: usize = 2;

// ------------------------------------------------------------------ sources
pub const S_NONE: usize = 0;
pub const S_VEL: usize = 1;
pub const S_KEY: usize = 2;
pub const S_PRESS: usize = 3;
pub const S_WHEEL: usize = 4;
pub const S_BEND: usize = 5;
pub const S_RAND: usize = 6;
pub const S_GATE: usize = 7;
pub const S_CONST: usize = 8;
pub const S_ENV0: usize = 9; // 9..=14
pub const S_LFO0: usize = 15; // 15..=20
pub const S_KOM: usize = 21;
pub const S_MACRO0: usize = 22; // 22..=25
pub const S_STEP0: usize = 26; // 26, 27
pub const S_PEDAL: usize = 28;
pub const S_COUNT: usize = 29;

pub fn source_names() -> Vec<String> {
    let mut v: Vec<String> = ["None", "Velocity", "Key", "Pressure", "Mod Wheel", "Pitch Bend", "Random", "Gate", "Constant"].iter().map(|s| s.to_string()).collect();
    for i in 1..=NENV {
        v.push(format!("Env {i}"));
    }
    for i in 1..=NLFO {
        v.push(format!("LFO {i}"));
    }
    v.push("Komplex".into());
    for i in 1..=NMACRO {
        v.push(format!("Macro {i}"));
    }
    v.push("Step lane 1".into());
    v.push("Step lane 2".into());
    v.push("Pedal".into());
    v
}

// ------------------------------------------------------------------ destinations
pub const D_NONE: usize = 0;
pub const D_PITCH: usize = 1;
pub const D_OSC0: usize = 2; // 17 each: pitch, level, pan, param 1..14
pub const D_OSC_STRIDE: usize = 17;
pub const D_FILT0: usize = D_OSC0 + NOSC * D_OSC_STRIDE; // 53, 4 each: cutoff, res, drive, pan
pub const D_FORMER: usize = D_FILT0 + 8; // a, b, freq, mix
pub const D_AMP: usize = D_FORMER + 4; // level, pan
pub const D_RING: usize = D_AMP + 2;
pub const D_NOISE: usize = D_RING + 1;
pub const D_ENVRATE: usize = D_NOISE + 1; // 6
pub const D_LFORATE: usize = D_ENVRATE + NENV; // 6
pub const D_KOMRATE: usize = D_LFORATE + NLFO;
pub const D_KOMBLEND: usize = D_KOMRATE + 1;
pub const D_COUNT: usize = D_KOMBLEND + 1;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum DScale {
    Semi,
    Oct,
    Norm,
    Rate,
}

pub fn dest_scale(d: usize) -> (DScale, f32) {
    if d == D_PITCH || (d >= D_OSC0 && d < D_FILT0 && (d - D_OSC0) % D_OSC_STRIDE == 0) {
        (DScale::Semi, 48.0)
    } else if d >= D_FILT0 && d < D_FORMER && (d - D_FILT0) % 4 == 0 {
        (DScale::Oct, 6.0)
    } else if (D_ENVRATE..D_KOMRATE + 1).contains(&d) {
        (DScale::Rate, 3.0)
    } else {
        (DScale::Norm, 1.0)
    }
}

pub fn dest_names() -> Vec<String> {
    let mut v = vec!["None".to_string(), "Pitch (all)".into()];
    for o in 1..=NOSC {
        v.push(format!("Osc {o} pitch"));
        v.push(format!("Osc {o} level"));
        v.push(format!("Osc {o} pan"));
        for k in 1..=NP {
            v.push(format!("Osc {o} param {k}"));
        }
    }
    for f in 1..=2 {
        v.push(format!("Filter {f} cutoff"));
        v.push(format!("Filter {f} resonance"));
        v.push(format!("Filter {f} drive"));
        v.push(format!("Filter {f} pan"));
    }
    for n in ["Former A", "Former B", "Former freq", "Former mix", "Amp level", "Amp pan", "Ring level", "Noise level"] {
        v.push(n.into());
    }
    for i in 1..=NENV {
        v.push(format!("Env {i} rate"));
    }
    for i in 1..=NLFO {
        v.push(format!("LFO {i} rate"));
    }
    v.push("Komplex rate".into());
    v.push("Komplex blend".into());
    debug_assert_eq!(v.len(), D_COUNT);
    v
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Slot {
    pub src: usize,
    pub dst: usize,
    pub amt: f32,
    pub via: usize,
}

// ------------------------------------------------------------------ patch
#[derive(Clone, Copy, Debug)]
pub struct OscPatch {
    pub model: usize,
    pub p: [f32; NP],
    /// Coarse + fine tuning in semitones.
    pub semi: f32,
    pub level: f32,
    pub pan: f32,
    /// 0 filter 1, 1 filter 2, 2 both, 3 direct to the amp.
    pub route: usize,
    pub keytrack: f32,
    pub retrig: bool,
    pub kern: [KernelP; NK],
}

#[derive(Clone, Copy, Debug)]
pub struct FilterPatch {
    pub model: usize,
    pub mode: usize,
    /// Cutoff 0..1 (20 Hz .. 20 kHz).
    pub cutoff: f32,
    pub res: f32,
    pub drive: f32,
    pub keytrack: f32,
    /// Octaves of cutoff modulation by envelope 2.
    pub env_amt: f32,
    /// Octaves of cutoff modulation by oscillator 1 (audio-rate filter FM).
    pub fm_amt: f32,
    pub pan: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct FormerPatch {
    pub mode: usize,
    pub a: f32,
    pub b: f32,
    pub freq: f32,
    pub mix: f32,
    /// 0 before the filters, 1 between them, 2 after them.
    pub pos: usize,
}

#[derive(Clone, Copy, Debug)]
pub struct FxPatch {
    pub kind: usize,
    pub p: [f32; 6],
}

#[derive(Clone, Copy, Debug)]
pub struct LayerPatch {
    pub osc: [OscPatch; NOSC],
    pub ring: f32,
    pub ring_route: usize,
    pub noise: f32,
    pub noise_route: usize,
    pub filt: [FilterPatch; 2],
    /// 0 serial, 1 parallel.
    pub filt_routing: usize,
    pub former: FormerPatch,
    pub amp_level: f32,
    pub amp_pan: f32,
    pub vel_sens: f32,
    pub env: [EnvP; NENV],
    pub lfo: [LfoP; NLFO],
    pub kom: KomP,
    pub slots: [Slot; NSLOT],
    pub fx: [FxPatch; NFX],
    /// 0 poly, 1 mono, 2 legato.
    pub play: usize,
    pub glide: f32,
    pub glide_always: bool,
    pub bend_range: f32,
    pub transpose: f32,
    pub key_lo: u8,
    pub key_hi: u8,
    pub level: f32,
    pub pan: f32,
    pub unison: usize,
    pub uni_detune: f32,
    pub uni_spread: f32,
    pub active: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Patch {
    pub layers: [LayerPatch; NLAYER],
    /// 0 single (layer A only), 1 layer, 2 split.
    pub layer_mode: usize,
    pub split: u8,
    pub macros: [f32; NMACRO],
    pub master: f32,
    /// Output trim in dB (-24..+24).
    pub trim: f32,
    pub comp: f32,
    pub bass: f32,
}

/// Sensible start values for an oscillator model's 14 generic parameters.
pub fn default_p(model: usize) -> [f32; NP] {
    let mut p = [0.5f32; NP];
    match model {
        MODEL_WAVETABLE => {
            p = [0.0, 0.0, 0.5, 0.0, 0.0, 0.0, 0.0, 0.5, 0.5, 0.0, 0.0, 0.5, 0.0, 0.5];
        }
        MODEL_WAVEFORM => {
            p = [0.66, 0.0, 0.0, 0.0, 0.0, 0.0, 0.25, 0.5, 0.5, 0.5, 0.5, 0.5, 0.0, 0.5];
        }
        MODEL_PARTICLE => {
            p = [0.0, 0.0, 0.0, 1.0, 0.4, 0.5, 0.0, 0.1, 0.0, 0.0, 0.5, 0.3, 1.0, 0.3];
        }
        MODEL_RESONATOR => {
            p = [0.0, 0.0, 0.0, 0.55, 0.4, 0.5, 0.1, 0.3, 0.5, 0.5, 0.0, 0.3, 0.3, 0.6];
        }
        MODEL_KERNELS => {
            p = [0.2, 0.0, 0.5, 0.5, 0.5, 0.5, 0.5, 0.0, 0.1, 0.5, 0.0, 0.5, 0.5, 0.5];
        }
        _ => {}
    }
    p
}

impl Default for OscPatch {
    fn default() -> Self {
        let mut k = [KernelP::default(); NK];
        k[0].level = 1.0;
        OscPatch { model: MODEL_WAVEFORM, p: default_p(MODEL_WAVEFORM), semi: 0.0, level: 0.8, pan: 0.0, route: 0, keytrack: 1.0, retrig: false, kern: k }
    }
}

impl Default for FilterPatch {
    fn default() -> Self {
        FilterPatch { model: MODEL_SVF, mode: 3, cutoff: 0.8, res: 0.15, drive: 0.0, keytrack: 0.5, env_amt: 0.0, fm_amt: 0.0, pan: 0.0 }
    }
}

impl Default for FormerPatch {
    fn default() -> Self {
        FormerPatch { mode: 0, a: 0.0, b: 0.0, freq: 0.5, mix: 0.0, pos: 2 }
    }
}

impl Default for FxPatch {
    fn default() -> Self {
        FxPatch { kind: 0, p: [0.5; 6] }
    }
}

impl Default for LayerPatch {
    fn default() -> Self {
        let mut osc = [OscPatch::default(); NOSC];
        osc[1].level = 0.0;
        osc[2].level = 0.0;
        let mut env = [EnvP::default(); NENV];
        env[0].sustain = 1.0;
        env[0].decay = 0.5;
        LayerPatch {
            osc,
            ring: 0.0,
            ring_route: 0,
            noise: 0.0,
            noise_route: 0,
            filt: [FilterPatch::default(), FilterPatch { mode: 3, cutoff: 1.0, ..FilterPatch::default() }],
            filt_routing: 0,
            former: FormerPatch::default(),
            amp_level: 0.8,
            amp_pan: 0.0,
            vel_sens: 0.6,
            env,
            lfo: [LfoP::default(); NLFO],
            kom: KomP::default(),
            slots: [Slot::default(); NSLOT],
            fx: [FxPatch::default(); NFX],
            play: 0,
            glide: 0.0,
            glide_always: false,
            bend_range: 2.0,
            transpose: 0.0,
            key_lo: 0,
            key_hi: 127,
            level: 0.8,
            pan: 0.0,
            unison: 1,
            uni_detune: 0.3,
            uni_spread: 0.5,
            active: true,
        }
    }
}

impl Default for Patch {
    fn default() -> Self {
        let mut b = LayerPatch::default();
        b.active = false;
        Patch { layers: [LayerPatch::default(), b], layer_mode: 0, split: 60, macros: [0.0; NMACRO], master: 0.8, trim: 0.0, comp: 0.0, bass: 0.0 }
    }
}

pub fn fx_kind_ok(k: usize) -> usize {
    k.min(FX_COUNT - 1)
}
