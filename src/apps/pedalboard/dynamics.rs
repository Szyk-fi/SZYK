//! Compressors: a feed-forward OTA-style sustainer and an optical leveller with program-dependent release.

use super::defs::*;
use super::dsp::*;

/// Gain computer with a soft knee: returns the gain in dB for a detector level in dB.
#[inline]
fn gain_db(level_db: f32, thr: f32, ratio: f32, knee_db: f32) -> f32 {
    let over = level_db - thr;
    let slope = 1.0 / ratio - 1.0;
    if over <= -knee_db * 0.5 { 0.0 } else if over >= knee_db * 0.5 { slope * over } else { slope * (over + knee_db * 0.5).powi(2) / (2.0 * knee_db) }
}

static SQUEEZE_CTLS: [Ctl; 6] = [
    knob("OUTPUT", 0.5, Unit::pct()), knob("SENSITIVITY", 0.5, Unit::pct()), sw("ATTACK", &["FAST", "SLOW"], 0),
    hknob("BLEND", 1.0, Unit::pct()), dip("TREBLE LIFT", false), hknob("RATIO", 0.5, Unit::lin(2.0, 12.0, ":1", 1)),
];
pub struct Squeeze { env: Env, g: f32, pre: OnePole, gs: Sm, dry: Delay }
impl Squeeze { pub fn new(sr: f32) -> Self { Squeeze { env: Env::new(0.003, 0.2, sr), g: 1.0, pre: OnePole::lp(2500.0, sr), gs: Sm::new(1.0, 0.002, sr), dry: Delay::new(8) } } }
impl Pedal for Squeeze {
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        self.env.set(if v[2] > 0.5 { 0.012 } else { 0.0025 }, 0.22, c.sr);
        let thr = lerp(-8.0, -50.0, v[1]);
        let out = db(lerp(-12.0, 18.0, v[0]) + (1.0 - v[1]) * 0.0);
        // Make-up follows the threshold so the output knob stays near unity at its middle for any sensitivity.
        let mk = db((thr.abs() * 0.38).min(14.0));
        let Squeeze { env, g, pre, gs, dry } = self;
        let _ = g;
        for s in io.iter_mut() {
            let x = *s;
            dry.push(x);
            let det = if v[4] > 0.5 { x + 0.8 * (x - pre.lowpass(x)) } else { x };
            let lvl = 20.0 * (env.run(det) + 1e-6).log10();
            let gain = db(gain_db(lvl, thr, v[5].max(2.0), 6.0));
            let gsm = gs.next(gain);
            let wet = x * gsm * mk * out * 0.8;
            *s = lerp(x * out * 0.8, wet, v[3]);
        }
    }
}
mk!(make_squeeze, Squeeze);

static OPTO_CTLS: [Ctl; 5] = [
    knob("PEAK REDUCTION", 0.5, Unit::pct()), knob("GAIN", 0.5, Unit::pct()), sw("MODE", &["COMPRESS", "LIMIT"], 0),
    dip("TUBE COLOUR", true), hknob("HF EMPHASIS", 0.0, Unit::pct()),
];
pub struct Opto { det: Env, hist: f32, gr: f32, emp: OnePole, dc: DcBlock }
impl Opto { pub fn new(sr: f32) -> Self { Opto { det: Env::new(0.010, 0.05, sr), hist: 0.0, gr: 0.0, emp: OnePole::lp(3000.0, sr), dc: DcBlock::default() } } }
impl Pedal for Opto {
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let (ratio, kn) = if v[2] > 0.5 { (12.0, 3.0) } else { (3.5, 12.0) };
        let thr = lerp(-4.0, -46.0, v[0]);
        let mk = db(lerp(-6.0, 20.0, v[1]));
        let a_att = time_coef(0.010, c.sr);
        let a_hist = time_coef(3.0, c.sr);
        let Opto { det, hist, gr, emp, dc } = self;
        for s in io.iter_mut() {
            let x = *s;
            let d = x + v[4] * 1.5 * (x - emp.lowpass(x));
            let lvl = 20.0 * (det.run(d) + 1e-6).log10();
            let target = -gain_db(lvl, thr, ratio, kn); // reduction, positive dB
            // Optical cell: the release slows down the longer and harder the cell has been lit (its memory).
            *hist += (target.min(30.0) / 30.0 - *hist) * a_hist;
            let rel = time_coef(lerp(0.08, 1.8, hist.clamp(0.0, 1.0)), c.sr);
            *gr += (target - *gr) * if target > *gr { a_att } else { rel };
            *gr = flush(*gr);
            let mut y = x * db(-*gr) * mk;
            if v[3] > 0.5 { y = dc.run(y + 0.12 * y * y) ; y = knee(y, 1.2); }
            *s = y * 0.8;
        }
    }
}
mk!(make_opto, Opto);

pub static DEFS: [PedalDef; 2] = [
    PedalDef { id: "squeeze_comp", name: "Squeeze Comp", cat: Cat::Dynamics, ctls: &SQUEEZE_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0xC8321E, 0xF4E8D8, 0x1C0D0A, 0xFFF4E4, 0xFFF6EC, 0xFFFFFF, Case::Compact), make: make_squeeze,
        blurb: "Feed-forward sustainer: output and sensitivity, fast or slow attack, with a blend for parallel squash." },
    PedalDef { id: "opto_level", name: "Opto Leveler", cat: Cat::Dynamics, ctls: &OPTO_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0xD8D2C0, 0x1E1E1E, 0x1A1A1A, 0xF2EDE0, 0x15140F, 0xE0392B, Case::Tall), make: make_opto,
        blurb: "Optical levelling amplifier: peak reduction and gain, compress or limit, a release that remembers how hard it worked." },
];
