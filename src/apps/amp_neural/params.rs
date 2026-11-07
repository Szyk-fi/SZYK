//! Every setting of the amp rig: its index, range, default, the way it is shown, and the physical value it maps to.
//! The first `SCENE_PARAMS` settings belong to a scene (A, B or C); the rest are global to the rig.

use crate::apps::voice_kit::Def;

pub const P_IN_TRIM: usize = 0;
pub const P_GATE: usize = 1;
pub const P_GATE_REL: usize = 2;
pub const P_BOOST_ON: usize = 3;
pub const P_BOOST_LVL: usize = 4;
pub const P_BOOST_TIGHT: usize = 5;
pub const P_AMP: usize = 6;
pub const P_GAIN: usize = 7;
pub const P_BASS: usize = 8;
pub const P_MID: usize = 9;
pub const P_TREBLE: usize = 10;
pub const P_PRES: usize = 11;
pub const P_MASTER: usize = 12;
pub const P_SAG: usize = 13;
pub const P_EQPOS: usize = 14;
pub const P_AMP_IN: usize = 15;
pub const P_AMP_OUT: usize = 16;
pub const P_OS: usize = 17;
pub const P_LEVEL_MATCH: usize = 18;
pub const P_CAB_ON: usize = 19;
pub const P_CAB: usize = 20;
pub const P_MIC: usize = 21;
pub const P_LOW_CUT: usize = 22;
pub const P_HIGH_CUT: usize = 23;
pub const P_CAB_LEVEL: usize = 24;
pub const P_DLY_ON: usize = 25;
pub const P_DLY_TIME: usize = 26;
pub const P_DLY_FB: usize = 27;
pub const P_DLY_TONE: usize = 28;
pub const P_DLY_MIX: usize = 29;
pub const P_REV_ON: usize = 30;
pub const P_REV_DECAY: usize = 31;
pub const P_REV_DAMP: usize = 32;
pub const P_REV_PRE: usize = 33;
pub const P_REV_MIX: usize = 34;
pub const P_OUT: usize = 35;
/// Everything from here on is global to the rig, not part of a scene.
pub const SCENE_PARAMS: usize = 36;
pub const P_TUNER: usize = 36;
pub const P_TUNER_MUTE: usize = 37;
pub const P_REF: usize = 38;
pub const P_BYPASS: usize = 39;
pub const NP: usize = 40;

const fn d(label: &'static str, min: i32, max: i32, default: i32, step: i32, wrap: bool) -> Def {
    Def { label, min, max, default, step, wrap }
}

pub static DEFS: [Def; NP] = [
    d("Input Trim", -24, 24, 0, 1, false),
    d("Gate Threshold", -90, -30, -72, 1, false),
    d("Gate Release", 10, 500, 120, 10, false),
    d("Boost", 0, 1, 0, 1, true),
    d("Boost Level", 0, 100, 50, 1, false),
    d("Boost Tight", 0, 100, 30, 1, false),
    d("Amp", 0, 4, 1, 1, true),
    d("Gain", 0, 100, 50, 1, false),
    d("Bass", 0, 100, 50, 1, false),
    d("Mid", 0, 100, 50, 1, false),
    d("Treble", 0, 100, 50, 1, false),
    d("Presence", 0, 100, 50, 1, false),
    d("Master", 0, 100, 50, 1, false),
    d("Sag", 0, 100, 30, 1, false),
    d("EQ Position", 0, 2, 0, 1, true),
    d("Amp Input", -12, 12, 0, 1, false),
    d("Amp Output", -12, 12, 0, 1, false),
    d("Oversampling", 0, 2, 1, 1, true),
    d("Level Match", 0, 1, 1, 1, true),
    d("Cabinet", 0, 1, 1, 1, true),
    d("Cab", 0, 5, 1, 1, true),
    d("Mic Blend", 0, 100, 35, 1, false),
    d("Low Cut", 0, 100, 15, 1, false),
    d("High Cut", 0, 100, 85, 1, false),
    d("Cab Level", -12, 12, 0, 1, false),
    d("Delay", 0, 1, 0, 1, true),
    d("Delay Time", 20, 1000, 380, 10, false),
    d("Delay Feedback", 0, 95, 35, 1, false),
    d("Delay Tone", 0, 100, 55, 1, false),
    d("Delay Mix", 0, 100, 25, 1, false),
    d("Reverb", 0, 1, 1, 1, true),
    d("Reverb Decay", 0, 100, 40, 1, false),
    d("Reverb Damping", 0, 100, 50, 1, false),
    d("Reverb Pre-delay", 0, 100, 12, 1, false),
    d("Reverb Mix", 0, 100, 15, 1, false),
    d("Output Level", -24, 6, -3, 1, false),
    d("Tuner", 0, 1, 0, 1, true),
    d("Tuner Mute", 0, 1, 1, 1, true),
    d("Reference A4", 430, 450, 440, 1, false),
    d("Bypass", 0, 1, 0, 1, true),
];

/// Settings that get a modulation input (a CV, so MIDI Learn can map any CC to the knob).
pub const CV_PARAMS: [usize; 26] = [
    P_IN_TRIM, P_GATE, P_BOOST_LVL, P_BOOST_TIGHT, P_GAIN, P_BASS, P_MID, P_TREBLE, P_PRES, P_MASTER, P_SAG, P_AMP_IN, P_AMP_OUT, P_MIC, P_LOW_CUT, P_HIGH_CUT, P_CAB_LEVEL, P_DLY_TIME, P_DLY_FB, P_DLY_TONE,
    P_DLY_MIX, P_REV_DECAY, P_REV_DAMP, P_REV_PRE, P_REV_MIX, P_OUT,
];

/// Settings with a gate input: footswitches in a patch.
pub const GATE_PARAMS: [(usize, &str); 6] = [(P_BOOST_ON, "Boost"), (P_DLY_ON, "Delay"), (P_REV_ON, "Reverb"), (P_CAB_ON, "Cabinet"), (P_TUNER, "Tuner"), (P_BYPASS, "Bypass")];

pub const AMP_CHOICES: [&str; 5] = ["Clean Twin", "British Crunch", "Modern High-Gain", "Bass Drive", "Neural Model"];
pub const EQ_POS: [&str; 3] = ["In amp", "Before amp", "After amp"];
pub const OS_NAMES: [&str; 3] = ["1x", "2x", "4x"];
pub const CAB_CHOICES: [&str; 6] = ["1x12 Open", "2x12 Closed", "4x12 Vintage", "4x12 Modern", "1x15 Bass", "User IR"];

pub fn low_cut_hz(v: i32) -> f32 {
    20.0 * 15f32.powf(v as f32 / 100.0)
}
pub fn high_cut_hz(v: i32) -> f32 {
    3000.0 * (20_000.0f32 / 3000.0).powf(v as f32 / 100.0)
}
pub fn boost_hp_hz(v: i32) -> f32 {
    40.0 * 10f32.powf(v as f32 / 100.0)
}
pub fn delay_tone_hz(v: i32) -> f32 {
    1500.0 * 6f32.powf(v as f32 / 100.0)
}
pub fn reverb_t60(v: i32) -> f32 {
    0.4 * 15f32.powf(v as f32 / 100.0)
}
pub fn reverb_damp_hz(v: i32) -> f32 {
    12_000.0 * (1.0f32 / 6.0).powf(v as f32 / 100.0)
}

pub fn show(i: usize, v: i32) -> String {
    match i {
        P_IN_TRIM | P_AMP_IN | P_AMP_OUT | P_CAB_LEVEL | P_OUT => format!("{v:+} dB"),
        P_GATE => if v <= -90 { "Off".into() } else { format!("{v} dB") },
        P_GATE_REL | P_DLY_TIME => format!("{v} ms"),
        P_BOOST_ON | P_DLY_ON | P_REV_ON | P_CAB_ON | P_TUNER | P_TUNER_MUTE | P_BYPASS | P_LEVEL_MATCH => (if v == 1 { "On" } else { "Off" }).into(),
        P_BOOST_LVL => format!("{:+.0} dB", v as f32 * 0.24),
        P_AMP => AMP_CHOICES[v.clamp(0, 4) as usize].into(),
        P_EQPOS => EQ_POS[v.clamp(0, 2) as usize].into(),
        P_OS => OS_NAMES[v.clamp(0, 2) as usize].into(),
        P_CAB => CAB_CHOICES[v.clamp(0, 5) as usize].into(),
        P_LOW_CUT => format!("{:.0} Hz", low_cut_hz(v)),
        P_HIGH_CUT => format!("{:.1} kHz", high_cut_hz(v) / 1000.0),
        P_BOOST_TIGHT => format!("{:.0} Hz", boost_hp_hz(v)),
        P_DLY_TONE => format!("{:.1} kHz", delay_tone_hz(v) / 1000.0),
        P_REV_DECAY => format!("{:.1} s", reverb_t60(v)),
        P_REV_DAMP => format!("{:.1} kHz", reverb_damp_hz(v) / 1000.0),
        P_REV_PRE => format!("{v} ms"),
        P_REF => format!("{v} Hz"),
        P_DLY_FB | P_DLY_MIX | P_REV_MIX | P_MIC | P_GAIN | P_BASS | P_MID | P_TREBLE | P_PRES | P_MASTER | P_SAG => format!("{v}%"),
        _ => v.to_string(),
    }
}

/// Short engraved legends for the faceplate.
pub fn legend(i: usize) -> &'static str {
    match i {
        P_IN_TRIM => "INPUT",
        P_GATE => "GATE",
        P_GATE_REL => "RELEASE",
        P_BOOST_LVL => "BOOST",
        P_BOOST_TIGHT => "TIGHT",
        P_GAIN => "GAIN",
        P_BASS => "BASS",
        P_MID => "MID",
        P_TREBLE => "TREBLE",
        P_PRES => "PRESENCE",
        P_MASTER => "MASTER",
        P_SAG => "SAG",
        P_AMP_IN => "AMP IN",
        P_AMP_OUT => "AMP OUT",
        P_MIC => "MIC A-B",
        P_LOW_CUT => "LOW CUT",
        P_HIGH_CUT => "HIGH CUT",
        P_CAB_LEVEL => "CAB LEVEL",
        P_DLY_TIME => "TIME",
        P_DLY_FB => "FEEDBACK",
        P_DLY_TONE => "TONE",
        P_DLY_MIX => "MIX",
        P_REV_DECAY => "DECAY",
        P_REV_DAMP => "DAMPING",
        P_REV_PRE => "PRE-DLY",
        P_REV_MIX => "REVERB MIX",
        P_OUT => "OUTPUT",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_consistent() {
        assert_eq!(DEFS.len(), NP);
        for (i, d) in DEFS.iter().enumerate() {
            assert!(d.min < d.max && (d.min..=d.max).contains(&d.default), "{}", d.label);
            assert!(!show(i, d.default).is_empty());
            assert!(show(i, d.min).chars().count() < 14 && show(i, d.max).chars().count() < 14, "{}", d.label);
        }
        for p in CV_PARAMS {
            assert!(p < SCENE_PARAMS, "{} is a CV but not a scene setting", DEFS[p].label);
            assert!(!legend(p).is_empty(), "{}", DEFS[p].label);
        }
        let mut seen = std::collections::BTreeSet::new();
        for d in DEFS.iter() {
            assert!(seen.insert(d.label), "duplicate label {}", d.label);
        }
        assert_eq!(AMP_CHOICES.len() as i32, DEFS[P_AMP].max + 1);
        assert_eq!(CAB_CHOICES.len() as i32, DEFS[P_CAB].max + 1);
    }

    #[test]
    fn the_unit_mappings_hit_their_ends() {
        assert!((low_cut_hz(0) - 20.0).abs() < 0.01 && (low_cut_hz(100) - 300.0).abs() < 0.5);
        assert!((high_cut_hz(0) - 3000.0).abs() < 0.5 && (high_cut_hz(100) - 20000.0).abs() < 1.0);
        assert!((reverb_t60(0) - 0.4).abs() < 1e-4 && (reverb_t60(100) - 6.0).abs() < 0.01);
        assert!(reverb_damp_hz(100) < reverb_damp_hz(0));
    }
}
