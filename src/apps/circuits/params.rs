//! Every public control of Circuits as a normalised 0..1 position with a stable label (the label is the preset key).
//! M0/M1 expose the environment (AGE, TEMP, WARM-UP, SERIAL, CHAOS), the quality level and the output level.
#![allow(dead_code)]

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    /// 0..100 %
    Amt,
    /// the AGE control: stored 0..1, shown in years
    Years,
    /// linear between two values with a unit
    Lin(f32, f32, &'static str),
    /// a whole number between two values
    Int(u32, u32),
    Pick(&'static [&'static str]),
}

pub struct Def {
    pub label: &'static str,
    pub def: f32,
    pub kind: Kind,
}

pub const OFF_ON: &[&str] = &["OFF", "ON"];
/// The quality levels: how often the wear model is re-evaluated (control rate), and later the oversampling.
pub const QUALITY: &[&str] = &["ECO", "NORMAL", "HIGH"];
pub const QUALITY_CTRL_HZ: [f32; 3] = [100.0, 200.0, 400.0];
/// HIGH is the default quality level (owner decision).
pub const DEFAULT_QUALITY: usize = 2;
pub const TEMP_MIN: f32 = -10.0;
pub const TEMP_MAX: f32 = 45.0;
pub const SERIAL_MAX: u32 = 9999;

pub const N_PINS: usize = 8;
pub const N_PARAMS: usize = 8 + N_PINS;
pub const P_COLL: usize = 7;
pub const P_PIN: usize = 8;
pub const P_LEVEL: usize = 0;
pub const P_AGE: usize = 1;
pub const P_TEMP: usize = 2;
pub const P_WARM: usize = 3;
pub const P_SERIAL: usize = 4;
pub const P_CHAOS: usize = 5;
pub const P_QUALITY: usize = 6;

pub const DEFS: [Def; N_PARAMS] = [
    Def { label: "Level", def: 0.7, kind: Kind::Amt },
    Def { label: "Age", def: 0.0, kind: Kind::Years },
    // 25 C is where the unit was calibrated
    Def { label: "Temp", def: 35.0 / 55.0, kind: Kind::Lin(TEMP_MIN, TEMP_MAX, "C") },
    Def { label: "Warm-up", def: 0.0, kind: Kind::Pick(OFF_ON) },
    Def { label: "Serial", def: 0.0, kind: Kind::Int(1, SERIAL_MAX) },
    Def { label: "Chaos", def: 1.0, kind: Kind::Amt },
    Def { label: "Quality", def: DEFAULT_QUALITY as f32 / 2.0, kind: Kind::Pick(QUALITY) },
    Def { label: "Collection", def: 0.0, kind: Kind::Pick(&super::collections::NAMES) },
    Def { label: super::collections::ROLES[0], def: 0.5, kind: Kind::Amt },
    Def { label: super::collections::ROLES[1], def: 0.5, kind: Kind::Amt },
    Def { label: super::collections::ROLES[2], def: 0.5, kind: Kind::Amt },
    Def { label: super::collections::ROLES[3], def: 0.5, kind: Kind::Amt },
    Def { label: super::collections::ROLES[4], def: 0.5, kind: Kind::Amt },
    Def { label: super::collections::ROLES[5], def: 0.5, kind: Kind::Amt },
    Def { label: super::collections::ROLES[6], def: 0.5, kind: Kind::Amt },
    Def { label: super::collections::ROLES[7], def: 0.5, kind: Kind::Amt },
];

pub fn index_of(label: &str) -> Option<usize> {
    DEFS.iter().position(|d| d.label == label)
}

pub fn steps(i: usize) -> usize {
    match DEFS[i].kind {
        Kind::Pick(l) => l.len(),
        Kind::Int(a, b) => (b - a + 1) as usize,
        _ => 1,
    }
}

/// The value in its own unit (percent as 0..1, years, degrees, serial number, pick index).
pub fn value(i: usize, n: f32) -> f32 {
    let n = if n.is_finite() { n.clamp(0.0, 1.0) } else { DEFS[i].def };
    match DEFS[i].kind {
        Kind::Amt => n,
        Kind::Years => super::model::age_years(n),
        Kind::Lin(a, b, _) => a + (b - a) * n,
        Kind::Int(a, b) => a as f32 + (n * (b - a) as f32).round(),
        Kind::Pick(l) => (n * (l.len() - 1) as f32).round(),
    }
}

/// The normalised position that holds pick/int step `k`.
pub fn step_norm(i: usize, k: usize) -> f32 {
    match DEFS[i].kind {
        Kind::Pick(l) => k.min(l.len() - 1) as f32 / (l.len() - 1) as f32,
        Kind::Int(a, b) => (k as f32 / (b - a) as f32).clamp(0.0, 1.0),
        _ => 0.0,
    }
}

pub fn show(i: usize, n: f32) -> String {
    let x = value(i, n);
    match DEFS[i].kind {
        Kind::Amt => format!("{:.0}%", x * 100.0),
        Kind::Years => format!("{:.0} YR", x),
        Kind::Lin(_, _, u) => format!("{:.0} {u}", x),
        Kind::Int(_, _) => format!("{:.0}", x),
        Kind::Pick(l) => l[(x as usize).min(l.len() - 1)].to_string(),
    }
}

/// The step a nudge of `delta` moves, as a change of the normalised position.
pub fn nudge_step(i: usize, fine: bool) -> f32 {
    match DEFS[i].kind {
        Kind::Pick(l) => 1.0 / (l.len() - 1) as f32,
        Kind::Int(a, b) => (if fine { 1.0 } else { 25.0 }) / (b - a) as f32,
        Kind::Lin(a, b, _) => (if fine { 0.5 } else { 2.5 }) / (b - a),
        _ => {
            if fine {
                0.01
            } else {
                0.05
            }
        }
    }
}
