//! Modulation (dimension, ensemble, twelve-stage phaser, harmonic and opto tremolo, auto-pan, vibrato, frequency shifter)
//! and pitch (octave pair, micro-detune, key-aware harmony, envelope pitch-zap) pedals. Preallocated, finite, denormal-safe.

use super::defs::*;
use super::dsp::*;

const TAU: f32 = std::f32::consts::TAU;

/// Hand-rolled positive-going zero-crossing pitch tracker with a one-pole pre-filter; returns Hz or 0 when unsure.
pub struct Zc { lp: OnePole, prev: f32, since: f32, f: f32, armed: bool, sr: f32 }
impl Zc {
    pub fn new(sr: f32) -> Zc { Zc { lp: OnePole::lp(650.0, sr), prev: 0.0, since: 0.0, f: 0.0, armed: false, sr } }
    pub fn run(&mut self, x: f32) -> f32 {
        let y = self.lp.lowpass(x);
        self.since += 1.0;
        if self.prev <= 0.0 && y > 0.0 {
            if self.armed && self.since > self.sr / 1000.0 && self.since < self.sr / 55.0 {
                let f = self.sr / self.since;
                self.f = if self.f > 0.0 && (f / self.f - 1.0).abs() < 0.3 { self.f + 0.25 * (f - self.f) } else { f };
            }
            self.since = 0.0;
            self.armed = true;
        }
        if y.abs() > 0.004 { self.prev = if y > 0.004 { 1.0 } else if y < -0.004 { -1.0 } else { self.prev }; } else if self.since > self.sr * 0.05 { self.f = 0.0; self.armed = false; }
        self.f
    }
}

// ---------------------------------------------------------------- Dimension Wide
static DIM_CTLS: [Ctl; 5] = [knob("RATE", 0.3, Unit::log(0.1, 3.0, " Hz")), knob("DEPTH", 0.5, Unit::pct()), knob("WIDTH", 0.7, Unit::pct()), knob("MIX", 0.5, Unit::pct()), sw("SIZE", &["I", "II", "III", "IV"], 1)];
pub struct Dim { d: Delay, ph: Phase, ph2: Phase, side: f32 }
impl Dim { pub fn new(sr: f32) -> Self { Dim { d: Delay::new((sr * 0.04) as usize), ph: Phase(0.0), ph2: Phase(0.25), side: 1.0 } } }
impl Pedal for Dim {
    fn set_right(&mut self, _sr: f32) { self.side = -1.0; self.ph.0 = 0.5; self.ph2.0 = 0.75; }
    fn wide(&self) -> bool { true }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let base = [4.0f32, 7.0, 10.0, 14.0][(v[4] as usize).min(3)] * 1e-3 * c.sr;
        let Dim { d, ph, ph2, side } = self;
        for s in io.iter_mut() {
            let x = *s;
            d.push(x);
            let m1 = base * (1.0 + 0.5 * v[1] * sine(ph.step(v[0], c.sr)));
            let m2 = base * 1.6 * (1.0 + 0.4 * v[1] * sine(ph2.step(v[0] * 0.8, c.sr)));
            let a = d.cubic(m1.max(2.0));
            let b = d.cubic(m2.max(2.0));
            let wet = (a * (1.0 + 0.5 * v[2] * *side) + b * 0.8 * (1.0 - 0.5 * v[2] * *side)) * 0.5;
            *s = x * (1.0 - 0.4 * v[3]) + wet * v[3] * 1.2;
        }
    }
}
mk!(make_dim, Dim);

// ---------------------------------------------------------------- Ensemble Strings
static ENS_CTLS: [Ctl; 4] = [knob("RATE", 0.4, Unit::log(0.2, 6.0, " Hz")), knob("DEPTH", 0.55, Unit::pct()), knob("TONE", 0.6, Unit::pct()), knob("MIX", 0.6, Unit::pct())];
pub struct Ens { d: Delay, ph: [Phase; 3], slow: Phase, lp: OnePole }
impl Ens { pub fn new(sr: f32) -> Self { Ens { d: Delay::new((sr * 0.05) as usize), ph: [Phase(0.0), Phase(0.333), Phase(0.667)], slow: Phase(0.0), lp: OnePole::lp(8000.0, sr) } } }
impl Pedal for Ens {
    fn set_right(&mut self, _sr: f32) { for (i, p) in self.ph.iter_mut().enumerate() { p.0 = 0.17 + i as f32 / 3.0; } }
    fn wide(&self) -> bool { true }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        self.lp.set(expmap(v[2], 2000.0, 14000.0), c.sr);
        let Ens { d, ph, slow, lp } = self;
        for s in io.iter_mut() {
            let x = *s;
            d.push(x);
            let sl = sine(slow.step(0.17 * v[0].max(0.2), c.sr));
            let mut w = 0.0;
            for p in ph.iter_mut() {
                let t = (0.0065 + 0.0035 * v[1] * sine(p.step(v[0], c.sr)) + 0.0015 * v[1] * sl) * c.sr;
                w += d.cubic(t.max(2.0));
            }
            *s = x * (1.0 - 0.35 * v[3]) + lp.lowpass(w * 0.45) * v[3] * 1.2;
        }
    }
}
mk!(make_ens, Ens);

// ---------------------------------------------------------------- Phase Twelve
static PH12_CTLS: [Ctl; 5] = [knob("RATE", 0.3, Unit::log(0.05, 8.0, " Hz")), knob("DEPTH", 0.7, Unit::pct()), knob("FEEDBACK", 0.4, Unit::pct()), knob("MIX", 0.5, Unit::pct()), sw("STAGES", &["4", "8", "12"], 2)];
pub struct Ph12 { ap: [Ap1; 12], ph: Phase, fb: f32, dc: DcBlock }
impl Ph12 { pub fn new(_sr: f32) -> Self { Ph12 { ap: [Ap1::default(); 12], ph: Phase(0.0), fb: 0.0, dc: DcBlock::default() } } }
impl Pedal for Ph12 {
    fn set_right(&mut self, _sr: f32) { self.ph.0 = 0.37; }
    fn wide(&self) -> bool { true }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let n = 4 + 4 * (v[4] as usize).min(2);
        let Ph12 { ap, ph, fb, dc } = self;
        for s in io.iter_mut() {
            let x = *s;
            let l = 0.5 + 0.5 * sine(ph.step(v[0], c.sr));
            let f = 120.0 * (6000.0f32 / 120.0).powf(0.15 + 0.85 * (1.0 - v[1] + v[1] * l).clamp(0.0, 1.0) * 0.99);
            let a = (std::f32::consts::PI * f / c.sr).tan();
            let a = (a - 1.0) / (a + 1.0);
            let mut y = x + *fb * v[2] * 0.9;
            for st in ap.iter_mut().take(n) { y = st.run(y, a); }
            *fb = dc.run(knee(y, 2.0)).clamp(-3.0, 3.0);
            *s = x * (1.0 - 0.5 * v[3]) + y * 0.5 * v[3];
        }
    }
}
mk!(make_ph12, Ph12);

// ---------------------------------------------------------------- Harmonic Trem
static HTREM_CTLS: [Ctl; 5] = [knob("RATE", 0.4, Unit::log(0.5, 12.0, " Hz")), knob("DEPTH", 0.7, Unit::pct()), knob("CROSSOVER", 0.5, Unit::log(300.0, 2500.0, " Hz")), knob("LEVEL", 0.5, Unit::db(-12.0, 12.0)), sw("SHAPE", &["SINE", "TRI"], 0)];
pub struct HTrem { f: Svf, ph: Phase }
impl HTrem { pub fn new(sr: f32) -> Self { HTrem { f: Svf::new(800.0, 0.7, sr), ph: Phase(0.0) } } }
impl Pedal for HTrem {
    fn set_right(&mut self, _sr: f32) { self.ph.0 = 0.25; }
    fn wide(&self) -> bool { true }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        self.f.set(v[2], 0.7, c.sr);
        let g = db(v[3]);
        let HTrem { f, ph } = self;
        for s in io.iter_mut() {
            let o = f.run(*s);
            let p = ph.step(v[0], c.sr);
            let m = if v[4] > 0.5 { tri(p) } else { sine(p) };
            let lo = 1.0 - v[1] * 0.5 * (1.0 + m);
            let hi = 1.0 - v[1] * 0.5 * (1.0 - m);
            *s = (o.lp * lo + o.hp * hi) * g;
        }
    }
}
mk!(make_htrem, HTrem);

// ---------------------------------------------------------------- Auto Pan
static APAN_CTLS: [Ctl; 4] = [knob("RATE", 0.4, Unit::log(0.1, 12.0, " Hz")), knob("DEPTH", 0.8, Unit::pct()), knob("LEVEL", 0.5, Unit::db(-12.0, 12.0)), sw("SHAPE", &["SINE", "TRI", "SQUARE"], 0)];
pub struct APan { ph: Phase, g: f32 }
impl APan { pub fn new(_sr: f32) -> Self { APan { ph: Phase(0.0), g: 1.0 } } }
impl Pedal for APan {
    fn set_right(&mut self, _sr: f32) { self.ph.0 = 0.5; }
    fn wide(&self) -> bool { true }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let lvl = db(v[2]);
        let APan { ph, g } = self;
        for s in io.iter_mut() {
            let p = ph.step(v[0], c.sr);
            let m = match v[3] as usize { 0 => sine(p), 1 => tri(p), _ => soft_square(p) };
            let tgt = 1.0 - v[1] * 0.5 * (1.0 - m);
            *g += (tgt - *g) * 0.01;
            *s *= *g * lvl * 1.3;
        }
    }
}
mk!(make_apan, APan);

// ---------------------------------------------------------------- Pure Vibrato
static VIB_CTLS: [Ctl; 4] = [knob("RATE", 0.4, Unit::log(0.5, 10.0, " Hz")), knob("DEPTH", 0.5, Unit::pct()), knob("RISE", 0.3, Unit::lin(0.0, 2.0, " s", 1)), sw("SHAPE", &["SINE", "TRI"], 0)];
pub struct Vib { d: Delay, ph: Phase, amt: f32 }
impl Vib { pub fn new(sr: f32) -> Self { Vib { d: Delay::new((sr * 0.03) as usize), ph: Phase(0.0), amt: 0.0 } } }
impl Pedal for Vib {
    fn set_right(&mut self, _sr: f32) { self.ph.0 = 0.2; }
    fn wide(&self) -> bool { true }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let Vib { d, ph, amt } = self;
        let rise = 1.0 / (v[2].max(0.01) * c.sr);
        for s in io.iter_mut() {
            d.push(*s);
            *amt += (1.0 - *amt).min(rise).max(0.0);
            let p = ph.step(v[0], c.sr);
            let m = if v[3] > 0.5 { tri(p) } else { sine(p) };
            let t = (0.005 + 0.004 * v[1] * *amt * m) * c.sr;
            *s = d.cubic(t.max(2.0));
        }
    }
}
mk!(make_vib, Vib);

// ---------------------------------------------------------------- Frequency Shifter (FIR Hilbert, single sideband)
const HN: usize = 65;
pub struct Hilbert { buf: [f32; HN], i: usize, h: [f32; HN] }
impl Hilbert {
    pub fn new() -> Self {
        let mut h = [0.0f32; HN];
        for k in 0..HN {
            let m = k as i32 - 32;
            if m % 2 != 0 {
                let w = 0.54 + 0.46 * (std::f32::consts::PI * m as f32 / 33.0).cos();
                h[k] = 2.0 / (std::f32::consts::PI * m as f32) * w;
            }
        }
        Hilbert { buf: [0.0; HN], i: 0, h }
    }
    /// (delayed original, quadrature)
    #[inline]
    pub fn run(&mut self, x: f32) -> (f32, f32) {
        self.i = (self.i + 1) % HN;
        self.buf[self.i] = x;
        let mut q = 0.0;
        for k in (1..HN).step_by(2) { q += self.h[k] * self.buf[(self.i + HN - k) % HN]; }
        (self.buf[(self.i + HN - 32) % HN], q)
    }
}
static FSHIFT_CTLS: [Ctl; 5] = [knob("SHIFT", 0.6, Unit::lin(-400.0, 400.0, " Hz", 0)), knob("FEEDBACK", 0.2, Unit::pct()), knob("MIX", 0.5, Unit::pct()), knob("TONE", 0.6, Unit::pct()), hknob("SPREAD", 0.3, Unit::lin(0.0, 20.0, " Hz", 1))];
pub struct FShift { h: Hilbert, ph: f32, fb: f32, lp: OnePole, side: f32, dc: DcBlock }
impl FShift { pub fn new(sr: f32) -> Self { FShift { h: Hilbert::new(), ph: 0.0, fb: 0.0, lp: OnePole::lp(8000.0, sr), side: 1.0, dc: DcBlock::default() } } }
impl Pedal for FShift {
    fn set_right(&mut self, _sr: f32) { self.side = -1.0; }
    fn wide(&self) -> bool { true }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        self.lp.set(expmap(v[3], 1500.0, 14000.0), c.sr);
        let hz = v[0] + self.side * v[4];
        let FShift { h, ph, fb, lp, dc, .. } = self;
        for s in io.iter_mut() {
            let x = *s;
            let (d, q) = h.run(x + *fb * v[1] * 0.8);
            *ph += hz / c.sr;
            *ph -= ph.floor();
            let (sn, cs) = (TAU * *ph).sin_cos();
            let y = lp.lowpass(d * cs - q * sn);
            *fb = dc.run(knee(y, 2.0)).clamp(-3.0, 3.0);
            *s = x * (1.0 - 0.5 * v[2]) + y * v[2] * 1.2;
        }
    }
}
mk!(make_fshift, FShift);

// ---------------------------------------------------------------- Opto Trem
static OTREM_CTLS: [Ctl; 4] = [knob("RATE", 0.4, Unit::log(0.5, 12.0, " Hz")), knob("DEPTH", 0.6, Unit::pct()), knob("SOFTEN", 0.5, Unit::pct()), knob("LEVEL", 0.5, Unit::db(-12.0, 12.0))];
pub struct OTrem { ph: Phase, lamp: f32 }
impl OTrem { pub fn new(_sr: f32) -> Self { OTrem { ph: Phase(0.0), lamp: 0.5 } } }
impl Pedal for OTrem {
    fn set_right(&mut self, _sr: f32) { self.ph.0 = 0.5; }
    fn wide(&self) -> bool { true }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let up = 1.0 - (-1.0 / (c.sr * (0.002 + 0.03 * v[2]))).exp();
        let dn = 1.0 - (-1.0 / (c.sr * (0.01 + 0.12 * v[2]))).exp();
        let lvl = db(v[3]);
        let OTrem { ph, lamp } = self;
        for s in io.iter_mut() {
            let drive = 0.5 + 0.5 * sine(ph.step(v[0], c.sr));
            *lamp += (drive - *lamp) * if drive > *lamp { up } else { dn };
            *s *= (1.0 - v[1] * *lamp) * lvl * 1.4;
        }
    }
}
mk!(make_otrem, OTrem);

// ================================================================ pitch
// ---------------------------------------------------------------- Octave Pair
static OCT2_CTLS: [Ctl; 5] = [knob("OCTAVE DOWN", 0.6, Unit::pct()), knob("OCTAVE UP", 0.35, Unit::pct()), knob("DRY", 0.7, Unit::pct()), knob("TONE", 0.6, Unit::pct()), hknob("WINDOW", 0.5, Unit::lin(30.0, 80.0, " ms", 0))];
pub struct Oct2 { dn: Shifter, up: Shifter, lp: OnePole }
impl Oct2 { pub fn new(sr: f32) -> Self { Oct2 { dn: Shifter::new((sr * 0.09) as usize), up: Shifter::new((sr * 0.09) as usize), lp: OnePole::lp(5000.0, sr) } } }
impl Pedal for Oct2 {
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let w = v[4] * 1e-3 * c.sr;
        self.dn.set_win(w);
        self.up.set_win(w * 0.6);
        self.lp.set(expmap(v[3], 800.0, 9000.0), c.sr);
        let Oct2 { dn, up, lp } = self;
        for s in io.iter_mut() {
            let x = *s;
            let d = lp.lowpass(dn.run(x, 0.5));
            let u = up.run(x, 2.0);
            *s = x * v[2] + d * v[0] * 1.4 + u * v[1] * 0.9;
        }
    }
}
mk!(make_oct2, Oct2);

// ---------------------------------------------------------------- Micro Detune
static DETUNE_CTLS: [Ctl; 4] = [knob("AMOUNT", 0.4, Unit::lin(0.0, 50.0, " ct", 0)), knob("DELAY", 0.4, Unit::lin(0.0, 40.0, " ms", 0)), knob("MIX", 0.5, Unit::pct()), knob("TONE", 0.7, Unit::pct())];
pub struct Detune { a: Shifter, b: Shifter, d: Delay, side: f32, lp: OnePole }
impl Detune { pub fn new(sr: f32) -> Self { Detune { a: Shifter::new((sr * 0.05) as usize), b: Shifter::new((sr * 0.05) as usize), d: Delay::new((sr * 0.05) as usize), side: 1.0, lp: OnePole::lp(9000.0, sr) } } }
impl Pedal for Detune {
    fn set_right(&mut self, _sr: f32) { self.side = -1.0; }
    fn wide(&self) -> bool { true }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let r = 2f32.powf(v[0] / 1200.0);
        self.lp.set(expmap(v[3], 2000.0, 14000.0), c.sr);
        let Detune { a, b, d, side, lp } = self;
        let (r1, r2) = if *side > 0.0 { (r, 1.0 / r) } else { (1.0 / r, r) };
        for s in io.iter_mut() {
            let x = *s;
            d.push(x);
            let pre = d.cubic((v[1] * 1e-3 * c.sr).max(2.0));
            let w = 0.5 * (a.run(pre, r1) + b.run(x, r2));
            *s = x * (1.0 - 0.3 * v[2]) + lp.lowpass(w) * v[2] * 1.3;
        }
    }
}
mk!(make_detune, Detune);

// ---------------------------------------------------------------- Key Harmony
static KEYH_CTLS: [Ctl; 5] = [knob("KEY", 0.0, Unit::lin(0.0, 11.0, " st", 0)), knob("MIX", 0.5, Unit::pct()), sw("SCALE", &["MAJOR", "MINOR"], 0), sw("INTERVAL", &["3RD UP", "3RD DOWN", "5TH UP", "6TH UP"], 0), hknob("GLIDE", 0.3, Unit::pct())];
const MAJ: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
const MIN: [i32; 7] = [0, 2, 3, 5, 7, 8, 10];
pub struct KeyH { zc: Zc, sh: Shifter, cur: f32, last: f32, lp: OnePole }
impl KeyH { pub fn new(sr: f32) -> Self { KeyH { zc: Zc::new(sr), sh: Shifter::new((sr * 0.06) as usize), cur: 1.0, last: 1.0, lp: OnePole::lp(7000.0, sr) } } }
fn harmony_ratio(f: f32, key: i32, minor: bool, steps: i32) -> f32 {
    let sc = if minor { MIN } else { MAJ };
    let n = 12.0 * (f / 261.626).log2();
    let rel = ((n.round() as i32 - key) % 12 + 12) % 12;
    let mut idx = 0;
    let mut best = 99;
    for (i, &d) in sc.iter().enumerate() { let dist = (d - rel).abs().min(12 - (d - rel).abs()); if dist < best { best = dist; idx = i as i32; } }
    let t = idx + steps;
    let tgt = sc[t.rem_euclid(7) as usize] + 12 * t.div_euclid(7);
    2f32.powf((tgt - sc[idx as usize]) as f32 / 12.0)
}
impl Pedal for KeyH {
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let steps = [2, -2, 4, 5][(v[3] as usize).min(3)];
        let key = v[0].round() as i32;
        let minor = v[2] > 0.5;
        let KeyH { zc, sh, cur, last, lp } = self;
        let gl = 1.0 - (-1.0 / (c.sr * (0.004 + 0.25 * v[4]))).exp();
        for s in io.iter_mut() {
            let x = *s;
            let f = zc.run(x);
            if f > 60.0 && f < 1200.0 { *last = harmony_ratio(f, key, minor, steps).clamp(0.5, 2.0); }
            *cur += (*last - *cur) * gl;
            let r = *cur;
            let w = lp.lowpass(sh.run(x, r));
            *s = x * (1.0 - 0.3 * v[1]) + w * v[1] * 1.3;
        }
    }
}
mk!(make_keyh, KeyH);

// ---------------------------------------------------------------- Zap Shift
static ZAP_CTLS: [Ctl; 5] = [knob("RANGE", 0.75, Unit::lin(-24.0, 24.0, " st", 0)), knob("TIME", 0.4, Unit::log(0.03, 1.5, " s")), knob("SENSE", 0.5, Unit::pct()), knob("MIX", 0.6, Unit::pct()), hknob("WINDOW", 0.5, Unit::lin(30.0, 80.0, " ms", 0))];
pub struct Zap { sh: Shifter, env: Env, slow: Env, amt: f32, armed: bool, lp: OnePole }
impl Zap { pub fn new(sr: f32) -> Self { Zap { sh: Shifter::new((sr * 0.09) as usize), env: Env::new(0.001, 0.03, sr), slow: Env::new(0.05, 0.3, sr), amt: 0.0, armed: true, lp: OnePole::lp(9000.0, sr) } } }
impl Pedal for Zap {
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        self.sh.set_win(v[4] * 1e-3 * c.sr);
        let dec = (-1.0 / (v[1] * c.sr)).exp();
        let Zap { sh, env, slow, amt, armed, lp } = self;
        for s in io.iter_mut() {
            let x = *s;
            let e = env.run(x);
            let sl = slow.run(x);
            if *armed && e > sl * (1.5 + 2.0 * (1.0 - v[2])) + 0.01 { *amt = 1.0; *armed = false; }
            if e < sl * 1.1 { *armed = true; }
            *amt *= dec;
            let r = 2f32.powf(v[0] * *amt / 12.0);
            let w = lp.lowpass(sh.run(x, r));
            *s = x * (1.0 - 0.6 * v[3]) + w * v[3] * 1.2;
        }
    }
}
mk!(make_zap, Zap);

pub static DEFS: [PedalDef; 12] = [
    PedalDef { id: "dimension_wide", name: "Dimension Wide", cat: Cat::Modulation, ctls: &DIM_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0x20323F, 0x9FD8FF, 0x0A141C, 0xE3F4FF, 0xEAF6FF, 0x5CC8FF, Case::Slab), make: make_dim,
        blurb: "Two short, slowly moving delays in opposite phase give a wide, barely-moving shimmer." },
    PedalDef { id: "ensemble_strings", name: "Ensemble Strings", cat: Cat::Modulation, ctls: &ENS_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0x7A2E3E, 0xFFC9D3, 0x2D0D15, 0xFFE4EA, 0xFFEEF2, 0xFF7A94, Case::Wide), make: make_ens,
        blurb: "Three-voice chorus with a slow second movement, like a string-machine ensemble." },
    PedalDef { id: "phase_twelve", name: "Phase Twelve", cat: Cat::Modulation, ctls: &PH12_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0xC45A1A, 0x2E1305, 0x2E1305, 0xFFE2CC, 0x0A0A0A, 0x7CFF6B, Case::Rack), make: make_ph12,
        blurb: "A phaser with four, eight or twelve all-pass stages and a feedback loop." },
    PedalDef { id: "harmonic_trem", name: "Harmonic Trem", cat: Cat::Modulation, ctls: &HTREM_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0x5A3D1E, 0xF5D9A8, 0x22150A, 0xFFEFD0, 0xFFF4E0, 0xFFC24D, Case::Tall), make: make_htrem,
        blurb: "Lows and highs pulse in opposite directions for a lush, rolling tremolo." },
    PedalDef { id: "auto_pan", name: "Auto Pan", cat: Cat::Modulation, ctls: &APAN_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0x2F6B4F, 0xBFF5D8, 0x0B2A1D, 0xE2FFF0, 0xEAFFF4, 0x5CF2A0, Case::Compact), make: make_apan,
        blurb: "Sweeps the sound from the left speaker to the right at the speed you set." },
    PedalDef { id: "pure_vibrato", name: "Pure Vibrato", cat: Cat::Modulation, ctls: &VIB_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0x1B3A6B, 0xC9DBFF, 0x08162F, 0xE8F0FF, 0xF0F5FF, 0x6FA0FF, Case::Boutique), make: make_vib,
        blurb: "Only the pitch wobble, with no dry signal and a slow fade-in." },
    PedalDef { id: "freq_shifter", name: "Freq Shifter", cat: Cat::Modulation, ctls: &FSHIFT_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0x3C3C4A, 0xFF9BE8, 0x14141C, 0xFFE0F7, 0xFFEAFA, 0xFF4DD2, Case::Slab), make: make_fshift,
        blurb: "Moves every partial up or down by the same number of Hz for bell-like, inharmonic tones." },
    PedalDef { id: "opto_trem", name: "Opto Trem", cat: Cat::Modulation, ctls: &OTREM_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0x7C4A1A, 0xFFDCA8, 0x2A1706, 0xFFEBCF, 0xFFF3E1, 0xFF9A2E, Case::Round), make: make_otrem,
        blurb: "Tremolo with a lamp-like lag, so the pulse swells and relaxes instead of chopping." },
    PedalDef { id: "octave_pair", name: "Octave Pair", cat: Cat::Pitch, ctls: &OCT2_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0x5B2A86, 0xE7CCFF, 0x1E0D30, 0xF3E6FF, 0xF8F0FF, 0xB66BFF, Case::Wide), make: make_oct2,
        blurb: "One octave below and one above, blended under your dry note." },
    PedalDef { id: "micro_detune", name: "Micro Detune", cat: Cat::Pitch, ctls: &DETUNE_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0x2E5E6B, 0xBFEFFA, 0x0B2128, 0xE0F9FF, 0xE9FBFF, 0x4DD8F5, Case::Compact), make: make_detune,
        blurb: "Two copies pulled a few cents sharp and flat, thickening without moving." },
    PedalDef { id: "key_harmony", name: "Key Harmony", cat: Cat::Pitch, ctls: &KEYH_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0x6B3A1F, 0xFFD3A6, 0x2A1508, 0xFFE9D2, 0xFFF1E1, 0xFF8F3D, Case::Tall), make: make_keyh,
        blurb: "Follows your note and adds a third, fifth or sixth that stays inside the chosen key." },
    PedalDef { id: "zap_shift", name: "Zap Shift", cat: Cat::Pitch, ctls: &ZAP_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0xD8B400, 0x2A2200, 0x2A2200, 0xFFF6C2, 0x1C1700, 0xFF3B30, Case::Rack), make: make_zap,
        blurb: "Every pick attack starts away from pitch and slides back home." },
];
