//! Filters: a wah (pedal, LFO or envelope driven) and an envelope filter. Both are state-variable filters
//! (zero-delay feedback, stable while swept) with the resonant gain the real circuits have at the peak.

use super::defs::*;
use super::dsp::*;

// ---------------------------------------------------------------- Cry Wah
static WAH_CTLS: [Ctl; 9] = [
    knob("POSITION", 0.5, Unit::pct()), knob("RESONANCE", 0.5, Unit::pct()), knob("VOLUME", 0.5, Unit::db(-12.0, 12.0)), knob("MIX", 1.0, Unit::pct()),
    sw("VOICE", &["VINTAGE", "MODERN", "BASS"], 0), sw("SOURCE", &["PEDAL", "LFO", "ENVELOPE"], 0),
    hknob("LFO RATE", 0.4, Unit::log(0.2, 8.0, " Hz")), hknob("SENS", 0.5, Unit::pct()), dip("TREADLE LAG", true),
];
pub struct Wah { f: Svf, f2: Svf, ph: Phase, env: Env, pos: Sm, drive: Os2x }
impl Wah { pub fn new(sr: f32) -> Self { Wah { f: Svf::new(800.0, 5.0, sr), f2: Svf::new(800.0, 2.0, sr), ph: Phase(0.0), env: Env::new(0.004, 0.12, sr), pos: Sm::new(0.5, 0.012, sr), drive: Os2x::new() } } }
impl Pedal for Wah {
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let (lo, hi, q0) = match v[4] as usize { 0 => (420.0f32, 1900.0f32, 5.5f32), 1 => (340.0, 2500.0, 7.5), _ => (180.0, 1100.0, 4.0) };
        let q = q0 * lerp(0.5, 1.7, v[1]);
        let src = v[5] as usize;
        let g = db(v[2]);
        let lag = v[8] > 0.5;
        let Wah { f, f2, ph, env, pos, drive } = self;
        let mut cnt = 0u32;
        for s in io.iter_mut() {
            let x = *s;
            let e = env.run(x);
            let p_t = match src { 0 => v[0], 1 => 0.5 + 0.5 * sine(ph.step(v[6], c.sr)), _ => (e * (2.0 + 14.0 * v[7])).min(1.0) };
            let p = if lag { pos.next(p_t) } else { p_t };
            if cnt % 8 == 0 {
                // the inductor-based filter's peak falls roughly exponentially with treadle angle
                let fc = lo * (hi / lo).powf(p);
                f.set(fc, q, c.sr);
                f2.set(fc * 1.15, 1.2, c.sr);
            }
            cnt += 1;
            let y = drive.run(x, |u| knee(u, 1.6));
            let o = f.run(y);
            let o2 = f2.run(o.bp);
            // bandpass resonance with a touch of the low-pass leg, which is what gives a wah its "wow" at the heel
            let w = (o.bp * 0.9 + o.lp * 0.12 + o2.bp * 0.2) / (1.0 + q * 0.12);
            *s = lerp(x, w * 1.9, v[3]) * g;
        }
    }
}
mk!(make_wah, Wah);

// ---------------------------------------------------------------- Quack Filter (envelope filter)
static QUACK_CTLS: [Ctl; 8] = [
    knob("SENSITIVITY", 0.5, Unit::pct()), knob("PEAK", 0.5, Unit::pct()), knob("FREQ", 0.3, Unit::log(120.0, 1500.0, " Hz")), knob("DECAY", 0.4, Unit::log(0.03, 0.8, " s")),
    knob("MIX", 1.0, Unit::pct()), sw("FILTER", &["LOW-PASS", "BAND-PASS", "HIGH-PASS"], 1), sw("SWEEP", &["UP", "DOWN"], 0), hknob("RANGE", 0.6, Unit::pct()),
];
pub struct Quack { f: Svf, env: Env, ctr: u32, last: f32 }
impl Quack { pub fn new(sr: f32) -> Self { Quack { f: Svf::new(500.0, 3.0, sr), env: Env::new(0.003, 0.2, sr), ctr: 0, last: 0.0 } } }
impl Pedal for Quack {
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        self.env.set(0.003, v[3], c.sr);
        let q = lerp(1.0, 14.0, v[1]);
        let sens = 1.0 + 40.0 * v[0] * v[0];
        let span = 1.0 + 4.0 * v[7];
        let Quack { f, env, ctr, last } = self;
        for s in io.iter_mut() {
            let x = *s;
            let e = (env.run(x) * sens).min(1.0);
            *last += (e - *last) * 0.2;
            if *ctr % 4 == 0 {
                let m = if v[6] > 0.5 { 1.0 - *last } else { *last };
                f.set((v[2] * 2f32.powf(m * span * 2.0)).min(c.sr * 0.4), q, c.sr);
            }
            *ctr = ctr.wrapping_add(1);
            let o = f.run(x);
            let w = match v[5] as usize { 0 => o.lp, 1 => o.bp * 1.5, _ => o.hp } * (1.2 / (1.0 + 0.06 * q));
            *s = lerp(x, w, v[4]);
        }
    }
}
mk!(make_quack, Quack);

pub static DEFS: [PedalDef; 2] = [
    PedalDef { id: "cry_wah", name: "Cry Wah", cat: Cat::Filter, ctls: &WAH_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0x7A1F2B, 0xE8D6A8, 0x1F0509, 0xF3E5BD, 0xF7ECCB, 0xFFB000, Case::Tall), make: make_wah,
        blurb: "Resonant wah with vintage, modern and bass voices; the sweep follows an expression source, an LFO or your playing." },
    PedalDef { id: "quack_filter", name: "Quack Filter", cat: Cat::Filter, ctls: &QUACK_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0x2A6F8C, 0xE6F4FB, 0x0B2531, 0xF0FAFF, 0xF4FCFF, 0xFFB000, Case::Wide), make: make_quack,
        blurb: "Envelope filter: low-pass, band-pass or high-pass swept up or down by how hard you play." },
];
