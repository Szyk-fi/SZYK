//! Every control of COLOSSUS as a normalised 0..1 position with a label, a default and a way to show it.
//! Two identical layer blocks (I and II, `LN` controls each) followed by the shared controls. The table is built once;
//! labels are generated ("I LPF Cutoff", "II LPF Cutoff", "Brilliance"). `real` turns a position into the unit the
//! DSP uses, so the audio code, the panel and the preset bank all agree on what a position means.

use std::sync::OnceLock;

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
    /// an envelope time in seconds, exponential between two values
    Time(f32, f32),
    /// like `Time`, but the top of the travel means "hold" (the stage never ends)
    Hold(f32, f32),
    /// a whole number of semitones between two MIDI-style values
    Note(u8, u8),
}

pub struct Def {
    pub label: String,
    pub def: f32,
    pub kind: PKind,
}

pub const FEET: &[&str] = &["16'", "8'", "4'", "2'"];
pub const MODES: &[&str] = &["LAYER", "SPLIT"];
pub const RIBBON_MODES: &[&str] = &["PITCH", "FILTER", "BOTH"];
pub const OCTAVES: &[&str] = &["-2", "-1", "0", "+1", "+2"];

// ---- per-layer offsets (the label is "I <name>" / "II <name>")
pub const L_LEVEL: usize = 0;
pub const L_PAN: usize = 1;
pub const L_FEET: usize = 2;
pub const L_FINE: usize = 3;
pub const L_SAW: usize = 4;
pub const L_PULSE: usize = 5;
pub const L_WIDTH: usize = 6;
pub const L_PWM: usize = 7;
pub const L_SUB: usize = 8;
pub const L_NOISE: usize = 9;
pub const L_RING: usize = 10;
pub const L_RPITCH: usize = 11;
pub const L_RATK: usize = 12;
pub const L_RDEC: usize = 13;
pub const L_HPF: usize = 14;
pub const L_HRES: usize = 15;
pub const L_LPF: usize = 16;
pub const L_LRES: usize = 17;
pub const L_KEY: usize = 18;
pub const L_FIL: usize = 19;
pub const L_FAL: usize = 20;
pub const L_FA: usize = 21;
pub const L_FD: usize = 22;
pub const L_FR: usize = 23;
pub const L_AIL: usize = 24;
pub const L_AAL: usize = 25;
pub const L_AA: usize = 26;
pub const L_AD: usize = 27;
pub const L_AS: usize = 28;
pub const L_AR: usize = 29;
pub const L_SINE: usize = 30;
pub const L_LRATE: usize = 31;
pub const L_LDEL: usize = 32;
pub const L_LPIT: usize = 33;
pub const L_LFIL: usize = 34;
pub const L_VLEV: usize = 35;
pub const L_VBRI: usize = 36;
pub const L_TLEV: usize = 37;
pub const L_TBRI: usize = 38;
pub const L_TPIT: usize = 39;
pub const LN: usize = 40;

// ---- shared controls
pub const G_BASE: usize = 2 * LN;
pub const G_MASTER: usize = G_BASE;
pub const G_MIX: usize = G_BASE + 1;
pub const G_MODE: usize = G_BASE + 2;
pub const G_SPLIT: usize = G_BASE + 3;
pub const G_BRILL: usize = G_BASE + 4;
pub const G_RES: usize = G_BASE + 5;
pub const G_BEND: usize = G_BASE + 6;
pub const G_RMODE: usize = G_BASE + 7;
pub const G_RSPAN: usize = G_BASE + 8;
pub const G_RGLIDE: usize = G_BASE + 9;
pub const G_CMIX: usize = G_BASE + 10;
pub const G_CRATE: usize = G_BASE + 11;
pub const G_CDEPTH: usize = G_BASE + 12;
pub const G_DRIFT: usize = G_BASE + 13;
pub const G_OCT: usize = G_BASE + 14;
pub const N_PARAMS: usize = G_BASE + 15;

/// Index of layer `l`'s control `off`.
pub const fn lp(l: usize, off: usize) -> usize {
    (l & 1) * LN + off
}

const LAYER_NAMES: [&str; 2] = ["I", "II"];

static DEFS: OnceLock<Vec<Def>> = OnceLock::new();

pub fn defs() -> &'static [Def] {
    DEFS.get_or_init(build)
}

fn d(label: impl Into<String>, def: f32, kind: PKind) -> Def {
    Def { label: label.into(), def, kind }
}

/// Position of `value` on an exponential control from `lo` to `hi`.
pub fn exp_norm(lo: f32, hi: f32, value: f32) -> f32 {
    ((value / lo).ln() / (hi / lo).ln()).clamp(0.0, 1.0)
}

fn layer_block(l: usize) -> Vec<Def> {
    // Layer II starts silent and a little to the right so that a bare init is a plain one-layer sound.
    let two = l == 1;
    let name = |s: &str| format!("{} {s}", LAYER_NAMES[l]);
    vec![
        d(name("Level"), if two { 0.0 } else { 0.8 }, PKind::Amt),
        d(name("Pan"), if two { 0.58 } else { 0.42 }, PKind::Bi),
        d(name("Feet"), 1.0 / 3.0, PKind::Pick(FEET)),
        d(name("Fine"), 0.5, PKind::Lin(-50.0, 50.0, "ct")),
        d(name("Saw"), 0.7, PKind::Amt),
        d(name("Pulse"), 0.0, PKind::Amt),
        d(name("Width"), 0.0, PKind::Lin(50.0, 95.0, "%")),
        d(name("PWM"), 0.0, PKind::Amt),
        d(name("Sub"), 0.0, PKind::Amt),
        d(name("Noise"), 0.0, PKind::Amt),
        d(name("Ring"), 0.0, PKind::Amt),
        d(name("Ring Pitch"), 0.4, PKind::Exp(0.25, 8.0, "x")),
        d(name("Ring Attack"), 0.1, PKind::Time(0.002, 4.0)),
        d(name("Ring Decay"), 0.5, PKind::Hold(0.05, 8.0)),
        d(name("HPF Cutoff"), 0.0, PKind::Exp(20.0, 8000.0, "Hz")),
        d(name("HPF Res"), 0.1, PKind::Amt),
        d(name("LPF Cutoff"), 0.7, PKind::Exp(80.0, 18000.0, "Hz")),
        d(name("LPF Res"), 0.15, PKind::Amt),
        d(name("Key Track"), 0.5, PKind::Amt),
        d(name("VCF Init Lvl"), 0.0, PKind::Amt),
        d(name("VCF Atk Lvl"), 0.35, PKind::Amt),
        d(name("VCF Attack"), 0.3, PKind::Time(0.002, 8.0)),
        d(name("VCF Decay"), 0.5, PKind::Time(0.01, 10.0)),
        d(name("VCF Release"), 0.4, PKind::Time(0.01, 12.0)),
        d(name("VCA Init Lvl"), 0.0, PKind::Amt),
        d(name("VCA Atk Lvl"), 1.0, PKind::Amt),
        d(name("VCA Attack"), 0.15, PKind::Time(0.002, 8.0)),
        d(name("VCA Decay"), 0.5, PKind::Time(0.01, 10.0)),
        d(name("VCA Sustain"), 0.8, PKind::Amt),
        d(name("VCA Release"), 0.4, PKind::Time(0.01, 12.0)),
        d(name("Sine"), 0.0, PKind::Amt),
        d(name("LFO Rate"), 0.45, PKind::Exp(0.1, 12.0, "Hz")),
        d(name("LFO Delay"), 0.0, PKind::Lin(0.0, 3.0, "s")),
        d(name("LFO Pitch"), 0.0, PKind::Amt),
        d(name("LFO Filter"), 0.0, PKind::Amt),
        d(name("Vel Level"), 0.5, PKind::Amt),
        d(name("Vel Bright"), 0.3, PKind::Amt),
        d(name("AT Level"), 0.0, PKind::Amt),
        d(name("AT Bright"), 0.4, PKind::Amt),
        d(name("AT Pitch"), 0.0, PKind::Amt),
    ]
}

fn build() -> Vec<Def> {
    let mut v = layer_block(0);
    v.extend(layer_block(1));
    v.extend([
        d("Master", 0.75, PKind::Amt),
        d("Layer Mix", 0.5, PKind::Bi),
        d("Layer Mode", 0.0, PKind::Pick(MODES)),
        d("Split Point", 24.0 / 48.0, PKind::Note(36, 84)),
        d("Brilliance", 0.5, PKind::Bi),
        d("Resonance", 0.0, PKind::Amt),
        d("Bend Range", 2.0 / 12.0, PKind::Lin(0.0, 12.0, "st")),
        d("Ribbon Mode", 0.0, PKind::Pick(RIBBON_MODES)),
        d("Ribbon Span", 0.5, PKind::Lin(2.0, 48.0, "st")),
        d("Ribbon Glide", 0.45, PKind::Exp(0.004, 1.5, "s")),
        d("Chorus Mix", 0.3, PKind::Amt),
        d("Chorus Rate", 0.35, PKind::Exp(0.2, 6.0, "Hz")),
        d("Chorus Depth", 0.5, PKind::Amt),
        d("Drift", 0.35, PKind::Amt),
        d("Octave", 0.5, PKind::Pick(OCTAVES)),
    ]);
    debug_assert_eq!(v.len(), N_PARAMS);
    v
}

/// The position as the unit the DSP and the panel use: 0..1 for `Amt`, -1..1 for `Bi`, the pick's index, Hz, seconds,
/// semitones or the MIDI note for the others. A `Hold` at the top of its travel is infinity.
pub fn real(i: usize, n: f32) -> f32 {
    let n = n.clamp(0.0, 1.0);
    match defs()[i].kind {
        PKind::Amt => n,
        PKind::Bi => n * 2.0 - 1.0,
        PKind::Pick(l) => pick_of(l.len(), n) as f32,
        PKind::Exp(lo, hi, _) | PKind::Time(lo, hi) => lo * (hi / lo).powf(n),
        PKind::Hold(lo, hi) => {
            if n >= 0.985 {
                f32::INFINITY
            } else {
                lo * (hi / lo).powf(n / 0.985)
            }
        }
        PKind::Lin(lo, hi, _) => lo + (hi - lo) * n,
        PKind::Note(lo, hi) => lo as f32 + (n * (hi - lo) as f32).round(),
    }
}

pub fn pick_of(len: usize, n: f32) -> usize {
    ((n.clamp(0.0, 1.0) * (len.max(1) - 1) as f32).round() as usize).min(len.saturating_sub(1))
}

/// The position that picks entry `i` of `len`.
pub fn pick_norm(len: usize, i: usize) -> f32 {
    if len < 2 { 0.0 } else { i.min(len - 1) as f32 / (len - 1) as f32 }
}

/// Number of distinct positions of a stepped control; 0 for a continuous one.
pub fn steps(i: usize) -> usize {
    match defs()[i].kind {
        PKind::Pick(l) => l.len(),
        PKind::Note(lo, hi) => (hi - lo) as usize + 1,
        _ => 0,
    }
}

pub fn note_name(n: u8) -> String {
    const N: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    format!("{}{}", N[n as usize % 12], n as i32 / 12 - 1)
}

fn time_text(s: f32) -> String {
    if s < 1.0 {
        format!("{:.0} ms", s * 1000.0)
    } else {
        format!("{s:.2} s")
    }
}

pub fn show(i: usize, n: f32) -> String {
    let r = real(i, n);
    match defs()[i].kind {
        PKind::Amt => format!("{:.0}%", r * 100.0),
        PKind::Bi => format!("{:+.0}%", r * 100.0),
        PKind::Pick(l) => l[pick_of(l.len(), n)].to_string(),
        PKind::Exp(_, _, "Hz") => {
            if r >= 1000.0 {
                format!("{:.2} kHz", r / 1000.0)
            } else {
                format!("{r:.1} Hz")
            }
        }
        PKind::Exp(_, _, u) => format!("{r:.2} {u}"),
        PKind::Lin(_, _, u) => format!("{r:.1} {u}"),
        PKind::Time(..) => time_text(r),
        PKind::Hold(..) => {
            if r.is_infinite() {
                "HOLD".into()
            } else {
                time_text(r)
            }
        }
        PKind::Note(..) => note_name(r as u8),
    }
}

/// The kit's order: the first sixteen are the Controls layer's pads (bottom-left first) and 0..8 are the hero pairs; the
/// rest follow in table order. `order()[kit index]` is the parameter index.
pub fn order() -> &'static [usize] {
    static ORDER: OnceLock<Vec<usize>> = OnceLock::new();
    ORDER.get_or_init(|| {
        let first = [
            lp(0, L_LPF),
            lp(1, L_LPF),
            G_BRILL,
            G_MIX,
            lp(0, L_LRES),
            lp(1, L_LRES),
            G_CMIX,
            G_MASTER,
            lp(0, L_HPF),
            lp(1, L_HPF),
            lp(0, L_LEVEL),
            lp(1, L_LEVEL),
            lp(0, L_AA),
            lp(0, L_AR),
            G_RSPAN,
            G_DRIFT,
        ];
        let mut v: Vec<usize> = first.to_vec();
        v.extend((0..N_PARAMS).filter(|i| !first.contains(i)));
        v
    })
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
            assert!((0.0..=1.0).contains(&dd.def), "{}", dd.label);
        }
        let mut o = order().to_vec();
        o.sort();
        o.dedup();
        assert_eq!(o.len(), N_PARAMS, "the kit order is a permutation");
    }

    #[test]
    fn positions_map_to_the_units_they_claim() {
        assert!((real(lp(0, L_LPF), 0.0) - 80.0).abs() < 0.01);
        assert!((real(lp(0, L_LPF), 1.0) - 18000.0).abs() < 1.0);
        assert!(real(lp(0, L_RDEC), 1.0).is_infinite());
        assert_eq!(show(lp(0, L_RDEC), 1.0), "HOLD");
        assert_eq!(real(G_SPLIT, 0.0), 36.0);
        assert_eq!(real(G_SPLIT, 1.0), 84.0);
        assert_eq!(show(G_SPLIT, 24.0 / 48.0), "C4");
        assert_eq!(show(lp(1, L_FEET), 0.0), "16'");
        assert!((exp_norm(80.0, 18000.0, real(lp(0, L_LPF), 0.37)) - 0.37).abs() < 1e-3);
    }
}
