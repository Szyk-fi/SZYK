//! Every knob of ACID LAB as a normalised 0..1 position with a label, a default and a way to show it.
//! The table is built once (labels are generated: two basses, twelve drum voices).

use super::drums::{VOICE_SHORT, NV};
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PKind {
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
    Global,
    Bass(usize),
    Drums,
    Mixer,
    Fx,
}

pub struct Def {
    pub label: String,
    pub def: f32,
    pub kind: PKind,
    pub group: Group,
}

pub const OFF_ON: &[&str] = &["OFF", "ON"];
pub const WAVES: &[&str] = &["SAW", "SQUARE"];
pub const KITS: &[&str] = &["KIT A", "KIT B"];
pub const DLY_DIVS: &[&str] = &["1/16", "1/8T", "1/8", "3/16", "1/4", "3/8", "1/2", "3/4"];
/// beats per division
pub const DLY_BEATS: [f32; 8] = [0.25, 1.0 / 3.0, 0.5, 0.75, 1.0, 1.5, 2.0, 3.0];

// ---- indices
pub const G_KIT: usize = 0;
pub const G_SWING: usize = 1;
pub const G_MASTER: usize = 2;
pub const G_DACC: usize = 3;
pub const G_GATE: usize = 4;
/// first param of bass 1; bass 2 follows
pub const B_BASE: usize = 5;
pub const B_N: usize = 15;
pub const B_WAVE: usize = 0;
pub const B_TUNE: usize = 1;
pub const B_CUT: usize = 2;
pub const B_RES: usize = 3;
pub const B_ENV: usize = 4;
pub const B_DEC: usize = 5;
pub const B_ACC: usize = 6;
pub const B_DIST: usize = 7;
pub const B_SLIDE: usize = 8;
pub const B_LEVEL: usize = 9;
pub const B_PAN: usize = 10;
pub const B_SEND1: usize = 11;
pub const B_SEND2: usize = 12;
pub const B_MUTE: usize = 13;
pub const B_SOLO: usize = 14;
pub const D_BASE: usize = B_BASE + 2 * B_N; // 35
pub const D_LEVEL: usize = D_BASE;
pub const D_SEND1: usize = D_BASE + 1;
pub const D_SEND2: usize = D_BASE + 2;
pub const D_MUTE: usize = D_BASE + 3;
pub const D_SOLO: usize = D_BASE + 4;
pub const V_BASE: usize = D_BASE + 5; // 40
pub const V_N: usize = 3;
pub const V_TUNE: usize = 0;
pub const V_DECAY: usize = 1;
pub const V_LEVEL: usize = 2;
pub const F_BASE: usize = V_BASE + NV * V_N; // 76
pub const F_DLY_TIME: usize = F_BASE;
pub const F_DLY_FB: usize = F_BASE + 1;
pub const F_DLY_TONE: usize = F_BASE + 2;
pub const F_DLY_WIDTH: usize = F_BASE + 3;
pub const F_DLY_RET: usize = F_BASE + 4;
pub const F_DRV_AMT: usize = F_BASE + 5;
pub const F_DRV_TONE: usize = F_BASE + 6;
pub const F_DRV_RET: usize = F_BASE + 7;
pub const F_CMP_THR: usize = F_BASE + 8;
pub const F_CMP_RATIO: usize = F_BASE + 9;
pub const F_CMP_SC: usize = F_BASE + 10;
pub const F_CMP_MAKEUP: usize = F_BASE + 11;
pub const F_LIM_CEIL: usize = F_BASE + 12;
pub const N_PARAMS: usize = F_BASE + 13; // 89

pub fn bass_p(b: usize, off: usize) -> usize {
    B_BASE + (b & 1) * B_N + off
}
pub fn voice_p(v: usize, off: usize) -> usize {
    V_BASE + v.min(NV - 1) * V_N + off
}

static DEFS: OnceLock<Vec<Def>> = OnceLock::new();

pub fn defs() -> &'static [Def] {
    DEFS.get_or_init(build)
}

fn d(label: impl Into<String>, def: f32, kind: PKind, group: Group) -> Def {
    Def { label: label.into(), def, kind, group }
}

fn build() -> Vec<Def> {
    let mut v = vec![
        d("Kit", 0.0, PKind::Pick(KITS), Group::Drums),
        d("Swing", 0.0, PKind::Amt, Group::Global),
        d("Master", 0.75, PKind::Amt, Group::Global),
        d("Drum Accent", 0.6, PKind::Amt, Group::Drums),
        d("Gate Len", 0.5, PKind::Lin(30.0, 95.0, "%"), Group::Global),
    ];
    for b in 0..2 {
        let g = Group::Bass(b);
        let n = |s: &str| format!("B{} {}", b + 1, s);
        let (cut, pan) = if b == 0 { (0.34, 0.46) } else { (0.5, 0.56) };
        v.extend([
            d(n("Wave"), 0.0, PKind::Pick(WAVES), g),
            d(n("Tune"), 0.5, PKind::Semi(12.0), g),
            d(n("Cutoff"), cut, PKind::Exp(60.0, 5400.0, "Hz"), g),
            d(n("Reso"), 0.55, PKind::Amt, g),
            d(n("Env Mod"), 0.6, PKind::Amt, g),
            d(n("Decay"), 0.4, PKind::Exp(0.08, 2.0, "s"), g),
            d(n("Accent"), 0.6, PKind::Amt, g),
            d(n("Dist"), 0.15, PKind::Amt, g),
            d(n("Slide"), 0.45, PKind::Exp(0.01, 0.15, "s"), g),
            d(n("Level"), if b == 0 { 0.7 } else { 0.55 }, PKind::Amt, Group::Mixer),
            d(n("Pan"), pan, PKind::Bi, Group::Mixer),
            d(n("Delay Send"), 0.12, PKind::Amt, Group::Mixer),
            d(n("Drive Send"), 0.0, PKind::Amt, Group::Mixer),
            d(n("Mute"), 0.0, PKind::Pick(OFF_ON), Group::Mixer),
            d(n("Solo"), 0.0, PKind::Pick(OFF_ON), Group::Mixer),
        ]);
    }
    v.extend([
        d("Drums Level", 0.75, PKind::Amt, Group::Mixer),
        d("Drums Delay Send", 0.06, PKind::Amt, Group::Mixer),
        d("Drums Drive Send", 0.0, PKind::Amt, Group::Mixer),
        d("Drums Mute", 0.0, PKind::Pick(OFF_ON), Group::Mixer),
        d("Drums Solo", 0.0, PKind::Pick(OFF_ON), Group::Mixer),
    ]);
    for i in 0..NV {
        let s = VOICE_SHORT[i];
        v.push(d(format!("{s} Tune"), 0.5, PKind::Semi(12.0), Group::Drums));
        v.push(d(format!("{s} Decay"), 0.5, PKind::Exp(0.4, 2.5, "x"), Group::Drums));
        v.push(d(format!("{s} Level"), 0.8, PKind::Amt, Group::Drums));
    }
    v.extend([
        d("Dly Time", 2.0 / 7.0, PKind::Pick(DLY_DIVS), Group::Fx),
        d("Dly Fdbk", 0.4, PKind::Amt, Group::Fx),
        d("Dly Tone", 0.55, PKind::Exp(400.0, 9000.0, "Hz"), Group::Fx),
        d("Dly Width", 0.3, PKind::Amt, Group::Fx),
        d("Dly Return", 0.6, PKind::Amt, Group::Fx),
        d("Drv Amount", 0.5, PKind::Amt, Group::Fx),
        d("Drv Tone", 0.5, PKind::Exp(500.0, 9000.0, "Hz"), Group::Fx),
        d("Drv Return", 0.5, PKind::Amt, Group::Fx),
        d("Cmp Thresh", 0.6, PKind::Lin(-36.0, 0.0, "dB"), Group::Fx),
        d("Cmp Ratio", 0.35, PKind::Lin(1.0, 12.0, ":1"), Group::Fx),
        d("Cmp Kick SC", 0.0, PKind::Amt, Group::Fx),
        d("Cmp Makeup", 0.3, PKind::Lin(0.0, 12.0, "dB"), Group::Fx),
        d("Limit Ceil", 0.8, PKind::Lin(-6.0, 0.0, "dB"), Group::Fx),
    ]);
    debug_assert_eq!(v.len(), N_PARAMS);
    v
}

/// How many positions a Pick has.
pub fn steps(i: usize) -> usize {
    match defs()[i].kind {
        PKind::Pick(l) => l.len(),
        _ => 1,
    }
}

/// The value in its own unit.
pub fn value(i: usize, n: f32) -> f32 {
    let n = if n.is_finite() { n.clamp(0.0, 1.0) } else { 0.0 };
    match defs()[i].kind {
        PKind::Amt => n,
        PKind::Bi => n * 2.0 - 1.0,
        PKind::Pick(l) => (n * (l.len() - 1) as f32).round(),
        PKind::Semi(r) => (n - 0.5) * 2.0 * r,
        PKind::Exp(a, b, _) => a * (b / a).powf(n),
        PKind::Lin(a, b, _) => a + (b - a) * n,
    }
}

pub fn show(i: usize, n: f32) -> String {
    let x = value(i, n);
    match defs()[i].kind {
        PKind::Amt => format!("{:.0}%", x * 100.0),
        PKind::Bi => format!("{:+.0}", x * 100.0),
        PKind::Pick(l) => l[(x as usize).min(l.len() - 1)].to_string(),
        PKind::Semi(_) => format!("{:+.1}st", x),
        PKind::Exp(_, _, u) | PKind::Lin(_, _, u) => {
            if u == "Hz" && x >= 1000.0 {
                format!("{:.1}kHz", x / 1000.0)
            } else if u == "s" {
                format!("{:.0}ms", x * 1000.0)
            } else if u == "%" || u == "Hz" {
                format!("{:.0}{u}", x)
            } else {
                format!("{:.1}{u}", x)
            }
        }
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
