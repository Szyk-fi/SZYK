//! The part catalogue: one `PartSpec` per (kind, grade). Plain data, so the numbers can be tuned without touching code
//! (they are typical textbook and datasheet values, checked by `model_tests`, not claims about any product).
use super::part::{Grade, PartKind};

/// Static description of a part type and grade.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PartSpec {
    pub kind: PartKind,
    pub grade: Grade,
    /// ohms, farads, volts (diode Vf), amps (transistor Is), hertz (op-amp GBW), gain (OTA) ...: the kind decides
    pub nominal: f32,
    /// the tolerance bin as a fraction (0.01 = 1 %)
    pub tol: f32,
    /// upward half of an asymmetric bin (electrolytics are -20/+80 %); 0 means the bin is symmetric
    pub tol_up: f32,
    /// ppm per kelvin around 25 C, signed
    pub tempco_ppm: f32,
    /// how much the tempco itself varies from part to part (a fraction of the tempco)
    pub tc_spread: f32,
    /// one-sigma input offset of an op-amp or OTA, one-sigma Vbe offset of a transistor pair (volts)
    pub offset_sigma: f32,
}

const fn s(kind: PartKind, grade: Grade, nominal: f32, tol: f32, tempco_ppm: f32) -> PartSpec {
    PartSpec { kind, grade, nominal, tol, tol_up: 0.0, tempco_ppm, tc_spread: 0.0, offset_sigma: 0.0 }
}

fn by_grade(g: Grade, v: [f32; 4]) -> f32 {
    v[g as usize]
}

/// The spec of `kind` at `grade` with the given nominal value.
pub fn spec(kind: PartKind, grade: Grade, nominal: f32) -> PartSpec {
    use PartKind::*;
    match kind {
        // carbon film / composition: loose and negative-going with heat
        ResistorCarbon => s(kind, grade, nominal, by_grade(grade, [0.02, 0.05, 0.10, 0.20]), -300.0),
        // metal film: tight and stable; Premium is a 0.1 % precision part
        ResistorMetal => s(kind, grade, nominal, by_grade(grade, [0.001, 0.01, 0.02, 0.05]), by_grade(grade, [25.0, 50.0, 100.0, 100.0])),
        // the +3500 ppm/K part of an exponential converter; its tempco varies from part to part
        ResistorTempco => PartSpec { tc_spread: by_grade(grade, [0.01, 0.03, 0.06, 0.10]), ..s(kind, grade, nominal, by_grade(grade, [0.01, 0.02, 0.05, 0.10]), 3500.0) },
        Pot => s(kind, grade, nominal, by_grade(grade, [0.10, 0.20, 0.20, 0.30]), 100.0),
        // polypropylene-like film
        CapFilm => s(kind, grade, nominal, by_grade(grade, [0.01, 0.02, 0.05, 0.10]), -200.0),
        // X7R: loose, and it loses capacitance with DC bias
        CapCeramic => s(kind, grade, nominal, by_grade(grade, [0.05, 0.10, 0.20, 0.20]), 0.0),
        // electrolytic: -20/+80 % in the cheap bins
        CapElectro => PartSpec {
            tol_up: by_grade(grade, [0.10, 0.20, 0.80, 0.80]),
            ..s(kind, grade, nominal, by_grade(grade, [0.10, 0.20, 0.20, 0.20]), 500.0)
        },
        // silicon diode: Vf falls 2 mV/K
        Diode => s(kind, grade, nominal, by_grade(grade, [0.01, 0.02, 0.04, 0.06]), -3000.0),
        // one-sigma Vbe offset of a PAIR: a matched pair on one die, or two discrete parts
        Bjt => PartSpec { offset_sigma: by_grade(grade, [0.05e-3, 1.0e-3, 2.0e-3, 2.5e-3]), ..s(kind, grade, nominal, 0.2, 0.0) },
        OpAmp => PartSpec { offset_sigma: by_grade(grade, [0.2e-3, 1.0e-3, 3.0e-3, 5.0e-3]), ..s(kind, grade, nominal, 0.2, 0.0) },
        Jfet => s(kind, grade, nominal, by_grade(grade, [0.10, 0.20, 0.30, 0.40]), 0.0),
        Ota => PartSpec { offset_sigma: by_grade(grade, [0.2e-3, 1.0e-3, 3.0e-3, 5.0e-3]), ..s(kind, grade, nominal, 0.2, 0.0) },
    }
}

/// How fast a kind wears for the same global AGE (an electrolytic ages faster than a metal film).
pub fn age_weight(kind: PartKind) -> f32 {
    use PartKind::*;
    match kind {
        CapElectro => 1.0,
        Pot => 0.8,
        ResistorCarbon => 0.6,
        CapCeramic | OpAmp | Ota => 0.5,
        Diode | Bjt | Jfet => 0.4,
        CapFilm => 0.3,
        ResistorMetal | ResistorTempco => 0.15,
    }
}
