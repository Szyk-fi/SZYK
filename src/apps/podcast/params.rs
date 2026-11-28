//! The Podcast app's controls: seven channel strips (four mics, a call, music, pads) with fourteen settings each, and
//! the show-wide ones (loudness target, limiter, ducking, pads, mastering). Everything is stored as a plain value in
//! real units; the screen asks `show` for the text and `norm` for the slider fill.

use super::dsp::StripSet;

pub const N_CH: usize = 7;
pub const CH_NAMES: [&str; N_CH] = ["MIC 1", "MIC 2", "MIC 3", "MIC 4", "CALL", "MUSIC", "PADS"];
pub const CH_MIC: [bool; N_CH] = [true, true, true, true, false, false, false];
pub const CH_CALL: usize = 4;
pub const CH_MUSIC: usize = 5;
pub const CH_PADS: usize = 6;
/// Channels that listen to a bus source (the pads are inside the app).
pub const N_SRC: usize = 6;

// per-channel setting offsets
pub const C_LEVEL: usize = 0;
pub const C_ON: usize = 1;
pub const C_MUTE: usize = 2;
pub const C_PAN: usize = 3;
pub const C_PRESET: usize = 4;
pub const C_HPF: usize = 5;
pub const C_GATE: usize = 6;
pub const C_THR: usize = 7;
pub const C_RATIO: usize = 8;
pub const C_MAKE: usize = 9;
pub const C_DEESS: usize = 10;
pub const C_LOW: usize = 11;
pub const C_MID: usize = 12;
pub const C_HIGH: usize = 13;
pub const C_CLEAN: usize = 14;
pub const C_PURIFY: usize = 15;
pub const C_DEREV: usize = 16;
pub const C_DEPLO: usize = 17;
pub const C_WET: usize = 18;
pub const C_AB: usize = 19;
pub const C_ENGINE: usize = 20;
pub const K: usize = 21;

const GB: usize = N_CH * K;
pub const G_TARGET: usize = GB;
pub const G_CEIL: usize = GB + 1;
pub const G_LIMIT: usize = GB + 2;
pub const G_MASTER: usize = GB + 3;
pub const G_MMUTE: usize = GB + 4;
pub const G_DUCK_ON: usize = GB + 5;
pub const G_DUCK_AMT: usize = GB + 6;
pub const G_DUCK_REL: usize = GB + 7;
pub const G_PAD_LEVEL: usize = GB + 8;
pub const G_PAD_DUCK: usize = GB + 9;
pub const G_TRIM: usize = GB + 10;
pub const G_HEAD: usize = GB + 11;
pub const G_TAIL: usize = GB + 12;
pub const G_FADER_RATIO: usize = GB + 13;
pub const G_FADER_LOCK: usize = GB + 14;
pub const G_MP3_RATE: usize = GB + 15;
pub const G_MP3_STEMS: usize = GB + 16;
pub const G_REC_DEPTH: usize = GB + 17;
pub const G_REC_RATE: usize = GB + 18;
pub const G_REC_STEMS: usize = GB + 19;
pub const G_REC_STEREO: usize = GB + 20;
pub const G_REC_MMONO: usize = GB + 21;
pub const N_PARAMS: usize = GB + 22;

pub const TARGETS: [f32; 4] = [-23.0, -19.0, -16.0, -14.0];
pub const TARGET_NAMES: [&str; 4] = ["-23", "-19", "-16", "-14"];
pub const ENGINE_NAMES: [&str; 2] = ["CLASSIC", "RNNOISE"];
pub const PRESET_NAMES: [&str; 6] = ["FLAT", "VOICE", "DEEP", "BRIGHT", "CALL", "MUSIC"];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Unit {
    Db,
    Hz,
    Ratio,
    Pct,
    Sec,
    Pan,
    Bool,
    Pick(&'static [&'static str]),
}

#[derive(Clone, Debug)]
pub struct Def {
    pub label: String,
    pub min: f32,
    pub max: f32,
    pub def: f32,
    pub unit: Unit,
}

const TARGET_PICK: &[&str] = &TARGET_NAMES;
const PRESET_PICK: &[&str] = &PRESET_NAMES;
const ENGINE_PICK: &[&str] = &ENGINE_NAMES;
const MP3_PICK: &[&str] = &super::mp3::RATE_NAMES;
const DEPTH_PICK: &[&str] = &super::record::DEPTH_NAMES;
const REC_RATE_PICK: &[&str] = &super::record::RATE_NAMES;

fn d(label: &str, min: f32, max: f32, def: f32, unit: Unit) -> Def {
    Def { label: label.to_string(), min, max, def, unit }
}

/// The voice presets, as settings.
pub fn preset(k: usize) -> StripSet {
    let s = StripSet::neutral();
    match k {
        1 => StripSet { hpf_hz: 80.0, gate_db: -50.0, comp_thr: -20.0, comp_ratio: 3.0, comp_make: 4.0, deess: 0.4, low: 0.0, mid: 2.0, high: 2.0, ..s },
        2 => StripSet { hpf_hz: 70.0, gate_db: -48.0, comp_thr: -22.0, comp_ratio: 3.5, comp_make: 5.0, deess: 0.3, low: 2.0, mid: 1.0, high: 1.0, ..s },
        3 => StripSet { hpf_hz: 100.0, gate_db: -50.0, comp_thr: -20.0, comp_ratio: 3.0, comp_make: 4.0, deess: 0.6, low: -1.0, mid: 2.0, high: 3.0, ..s },
        4 => StripSet { hpf_hz: 150.0, gate_db: -55.0, comp_thr: -22.0, comp_ratio: 4.0, comp_make: 5.0, deess: 0.2, low: -3.0, mid: 3.0, high: 1.0, ..s },
        5 => StripSet { hpf_hz: 30.0, gate_db: -80.0, comp_thr: -14.0, comp_ratio: 1.8, comp_make: 0.0, deess: 0.0, low: 0.0, mid: -2.0, high: 0.0, ..s },
        _ => s,
    }
}

pub fn default_preset(ch: usize) -> usize {
    match ch {
        CH_CALL => 4,
        CH_MUSIC => 5,
        CH_PADS => 0,
        _ => 1,
    }
}

pub fn defs() -> &'static [Def] {
    static D: std::sync::OnceLock<Vec<Def>> = std::sync::OnceLock::new();
    D.get_or_init(|| {
        let mut v = Vec::new();
        for ch in 0..N_CH {
            let p = preset(default_preset(ch));
            v.push(d("Level", -60.0, 12.0, 0.0, Unit::Db));
            v.push(d("On", 0.0, 1.0, 1.0, Unit::Bool));
            v.push(d("Mute", 0.0, 1.0, 0.0, Unit::Bool));
            v.push(d("Pan", -1.0, 1.0, 0.0, Unit::Pan));
            v.push(d("Preset", 0.0, 5.0, default_preset(ch) as f32, Unit::Pick(PRESET_PICK)));
            v.push(d("High-pass", 20.0, 300.0, p.hpf_hz, Unit::Hz));
            v.push(d("Gate", -80.0, -20.0, p.gate_db, Unit::Db));
            v.push(d("Comp Thr", -40.0, 0.0, p.comp_thr, Unit::Db));
            v.push(d("Comp Ratio", 1.0, 10.0, p.comp_ratio, Unit::Ratio));
            v.push(d("Makeup", 0.0, 18.0, p.comp_make, Unit::Db));
            v.push(d("De-ess", 0.0, 1.0, p.deess, Unit::Pct));
            v.push(d("Low", -12.0, 12.0, p.low, Unit::Db));
            v.push(d("Mid", -12.0, 12.0, p.mid, Unit::Db));
            v.push(d("High", -12.0, 12.0, p.high, Unit::Db));
            v.push(d("Cleanup", 0.0, 1.0, 0.0, Unit::Bool));
            v.push(d("Purify", 0.0, 1.0, 0.5, Unit::Pct));
            v.push(d("De-reverb", 0.0, 1.0, 0.0, Unit::Pct));
            v.push(d("De-plosive", 0.0, 1.0, 0.0, Unit::Pct));
            v.push(d("Dry/Wet", 0.0, 1.0, 1.0, Unit::Pct));
            v.push(d("Compare", 0.0, 1.0, 0.0, Unit::Bool));
            v.push(d("Engine", 0.0, 1.0, 0.0, Unit::Pick(ENGINE_PICK)));
        }
        v.push(d("Target", 0.0, 3.0, 2.0, Unit::Pick(TARGET_PICK)));
        v.push(d("Ceiling", -6.0, -0.1, -1.0, Unit::Db));
        v.push(d("Limiter", 0.0, 1.0, 1.0, Unit::Bool));
        v.push(d("Master", -24.0, 6.0, 0.0, Unit::Db));
        v.push(d("Master Mute", 0.0, 1.0, 0.0, Unit::Bool));
        v.push(d("Ducking", 0.0, 1.0, 1.0, Unit::Bool));
        v.push(d("Duck Amount", 0.0, 24.0, 12.0, Unit::Db));
        v.push(d("Duck Release", 0.2, 3.0, 0.8, Unit::Sec));
        v.push(d("Pad Level", -30.0, 6.0, -6.0, Unit::Db));
        v.push(d("Pad Duck", 0.0, 1.0, 1.0, Unit::Bool));
        v.push(d("Auto-trim", 0.0, 1.0, 0.0, Unit::Bool));
        v.push(d("Head", 0.0, 3.0, 0.5, Unit::Sec));
        v.push(d("Tail", 0.0, 3.0, 1.0, Unit::Sec));
        v.push(d("Fader Ratio", 0.1, 1.0, 0.35, Unit::Pct));
        v.push(d("Fader Touch-arm", 0.0, 1.0, 0.0, Unit::Bool));
        v.push(d("MP3 Rate", 0.0, 4.0, 1.0, Unit::Pick(MP3_PICK)));
        v.push(d("MP3 Stems", 0.0, 1.0, 1.0, Unit::Bool));
        v.push(d("Record Depth", 0.0, 2.0, 1.0, Unit::Pick(DEPTH_PICK)));
        v.push(d("Record Rate", 0.0, 2.0, 1.0, Unit::Pick(REC_RATE_PICK)));
        v.push(d("Record Stems", 0.0, 1.0, 1.0, Unit::Bool));
        v.push(d("Record Stereo Stems", 0.0, 1.0, 0.0, Unit::Bool));
        v.push(d("Record Mono Master", 0.0, 1.0, 0.0, Unit::Bool));
        v
    })
}

/// The id of channel `ch`'s setting `k`.
pub const fn cp(ch: usize, k: usize) -> usize {
    ch * K + k
}

/// The label a saved patch uses (unique per control).
pub fn label_of(i: usize) -> String {
    if i < GB {
        format!("{} {}", CH_NAMES[i / K], defs()[i].label)
    } else {
        defs()[i].label.clone()
    }
}

pub fn norm(i: usize, v: f32) -> f32 {
    let d = &defs()[i];
    ((v - d.min) / (d.max - d.min)).clamp(0.0, 1.0)
}

pub fn from_norm(i: usize, n: f32) -> f32 {
    let d = &defs()[i];
    let v = d.min + n.clamp(0.0, 1.0) * (d.max - d.min);
    match d.unit {
        Unit::Bool | Unit::Pick(_) => v.round(),
        _ => v,
    }
}

/// How many positions a slider has: a pick's own count, else 128 (more than pixels, so fine adjust is there).
pub fn steps(i: usize) -> i32 {
    match defs()[i].unit {
        Unit::Pick(l) => l.len() as i32,
        Unit::Bool => 2,
        _ => 128,
    }
}

pub fn show(i: usize, v: f32) -> String {
    match defs()[i].unit {
        Unit::Db => {
            if i % K == C_LEVEL && i < GB && v <= -59.5 {
                "-INF".to_string()
            } else if i % K == C_GATE && i < GB && v <= -79.5 {
                "OFF".to_string()
            } else {
                format!("{v:+.1} dB")
            }
        }
        Unit::Hz => format!("{v:.0} Hz"),
        Unit::Ratio => {
            if v <= 1.05 {
                "OFF".to_string()
            } else {
                format!("{v:.1}:1")
            }
        }
        Unit::Pct => format!("{:.0}%", v * 100.0),
        Unit::Sec => format!("{v:.1} s"),
        Unit::Pan => {
            if v.abs() < 0.02 {
                "C".to_string()
            } else if v < 0.0 {
                format!("L{:.0}", -v * 100.0)
            } else {
                format!("R{:.0}", v * 100.0)
            }
        }
        Unit::Bool => (if v >= 0.5 { "ON" } else { "OFF" }).to_string(),
        Unit::Pick(l) => l.get(v.round().max(0.0) as usize).copied().unwrap_or("?").to_string(),
    }
}

/// Parses a saved value back to a real value (by its normalised form when it has one).
pub fn from_text(i: usize, text: &str) -> Option<f32> {
    let d = &defs()[i];
    match d.unit {
        Unit::Pick(l) => l.iter().position(|x| *x == text).map(|p| p as f32),
        Unit::Bool => Some(if text == "ON" { 1.0 } else { 0.0 }),
        _ => None,
    }
}
