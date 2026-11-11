//! Blocks 37 on: the catalogue of original designs after the 1960s-to-present schools of analog circuits (no circuit is
//! a copy of a named instrument; every one is a textbook topology with its own parts and wear).
//! Batch 1, sources: TRI CORE, DCO RAMP, THRU-ZERO, DIVIDEDOWN, SUBHARM.
use super::blocks::*;
use super::model::noise::Hiss;
use super::model::{Env, Grade, Part, PartKind, Wear};

const C4: f32 = 261.625_56;

macro_rules! parts_impl {
    ($n:expr) => {
        fn boxed(&self) -> Box<dyn BlockImpl> {
            Box::new(self.clone())
        }
        fn part_count(&self) -> usize {
            $n
        }
        fn part(&self, i: usize) -> Part {
            self.p[i]
        }
        fn part_mut(&mut self, i: usize) -> &mut Part {
            &mut self.p[i]
        }
        fn reseed(&mut self, serial: u32) {
            *self = Self::new(serial, self.path);
        }
    };
}

/// A part's value over its nominal, at the block's temperature (tolerance included).
fn ratio(p: &Part, u: &Upd, rise: f32) -> f32 {
    p.state(u.env, rise, 0.0).value / p.spec.nominal
}
/// The same part new, at the temperature the unit was set up at: what the factory trimmed against.
fn at_setup(p: &Part, u: &Upd) -> super::model::part::PartState {
    let mut r = *p;
    r.wear = Wear::Local(0.0);
    r.state(&Env { t_amb: 25.0, age: 0.0, ..*u.env }, RISE_CAL_K, 0.0)
}
/// A part's value over what it was when the unit was set up: tolerance trimmed out, drift and wear left in.
fn drift(p: &Part, u: &Upd, rise: f32) -> f32 {
    p.state(u.env, rise, 0.0).value / at_setup(p, u).value
}
#[inline]
fn tri_of(ph: f32) -> f32 {
    4.0 * (ph - 0.5).abs() - 1.0
}
/// The drive of a differential pair that turns a triangle into the purest sine it can (1.36 % THD, computed).
pub const SINE_DRIVE: f32 = 1.40;
#[inline]
fn shaped(x: f32, g: f32) -> f32 {
    (g * x).tanh() / g.tanh().max(0.2)
}

// ---- TRI CORE: an integrator and a comparator with two thresholds; triangle and square from the core, sine from a
// differential pair ----
#[derive(Clone)]
pub struct TriCore {
    path: u32,
    p: [Part; 6],
    phase: f32,
    gate: bool,
    off: f32,
    scale: f32,
    mism: f32,
    g: f32,
    tune: f32,
    fm: f32,
}
impl TriCore {
    pub fn new(serial: u32, path: u32) -> TriCore {
        let g = Grade::Standard;
        let mut cap = pt(PartKind::CapFilm, Grade::Premium, 10e-9, serial, path, 400);
        cap.spec.tempco_ppm = -30.0;
        TriCore {
            path,
            p: [cap, pt(PartKind::OpAmp, g, 4e6, serial, path, 401), pt(PartKind::ResistorCarbon, Grade::Cheap, 10e3, serial, path, 402), pt(PartKind::ResistorCarbon, Grade::Cheap, 10e3, serial, path, 403), pt(PartKind::ResistorTempco, g, 1e3, serial, path, 404), pt(PartKind::Pot, g, 10e3, serial, path, 405)],
            phase: 0.0,
            gate: false,
            off: 0.0,
            scale: 1.0,
            mism: 0.0,
            g: SINE_DRIVE,
            tune: 0.0,
            fm: 0.0,
        }
    }
    /// (pitch offset in octaves, volts-per-octave scale, threshold mismatch as a share of the swing, the shaper's
    /// drive over the knob's). The frequency is 1 / (C x the swing between the thresholds): both are set up at the
    /// factory, so only their drift moves the pitch; the mismatch of the two thresholds is not trimmed.
    fn derive(&self, u: &Upd) -> (f32, f32, f32, f32) {
        let (hi, lo) = (ratio(&self.p[2], u, u.th.res), ratio(&self.p[3], u, u.th.res));
        let swing = 0.5 * (drift(&self.p[2], u, u.th.res) + drift(&self.p[3], u, u.th.res));
        let off = -(drift(&self.p[0], u, u.th.res) * swing).log2();
        let trim = self.p[5].state(u.env, 0.0, 0.0);
        // a worn trimmer's track loses contact toward less drive: the sine goes pointy
        let g = (1.0 + trim.aux[1]) * (1.0 - 0.5 * self.p[5].wear_eff(u.env.age));
        (off, drift(&self.p[4], u, u.th.q1), (hi - lo) / (hi + lo), g)
    }
}
impl BlockImpl for TriCore {
    parts_impl!(6);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        let (off, scale, mism, g) = self.derive(u);
        (self.off, self.scale, self.mism) = (off, scale, mism);
        self.tune = (k[0] - 0.5) * 4.0;
        self.fm = k[1];
        self.g = SINE_DRIVE * (2.0 * (k[2] - 0.5)).exp2() * g;
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let a = 5.0 * c.rail;
        for s in 0..n {
            let hz = C4 * (self.off + self.scale * i[0][s] + self.tune).clamp(-8.0, 6.5).exp2();
            // linear FM: the core cannot run backwards, it stalls at zero
            let inc = (hz * (1.0 + self.fm * i[1][s] * 0.2)).max(0.0) / c.sr;
            let high = i[2][s] > 2.5;
            if high && !self.gate {
                self.phase = 0.0;
            }
            self.gate = high;
            self.phase += inc.min(0.45);
            if self.phase >= 1.0 {
                self.phase -= 1.0;
            }
            // unequal thresholds: the triangle swings further one way than the other
            let t = tri_of(self.phase) + self.mism;
            o[0][s] = a * t;
            o[1][s] = a * shaped(t, self.g);
            o[2][s] = if self.phase < 0.5 { a } else { -a };
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        100.0 * self.derive(u).2
    }
    fn reset(&mut self) {
        self.phase = 0.0;
        self.gate = false;
    }
    fn pitch_error_cents(&self) -> Option<f32> {
        Some(1200.0 * self.off)
    }
}

// ---- DCO RAMP: a capacitor charged by a current that follows the note and emptied by a clock: the pitch is the
// clock's, the level and the shape of the edge are the analog parts' ----
#[derive(Clone)]
pub struct DcoRamp {
    path: u32,
    p: [Part; 4],
    phase: f64,
    sub: bool,
    lp: f32,
    cap: f32,
    range_err: f32,
    dac_err: f32,
    left: f32,
    range: f32,
    width: f32,
    sub_level: f32,
}
/// The signs the six ladder steps of the charge-current converter are off by, for one resistor error (a fixed
/// pattern: which way each step errs is a property of the ladder, how much is the resistor's).
const DCO_STEPS: [f32; 6] = [1.0, -1.0, 1.0, 1.0, -1.0, -1.0];
/// How much of the ramp a worn-out reset transistor leaves on the capacitor. Assumed.
pub const DCO_LEFT: f32 = 0.25;
impl DcoRamp {
    pub fn new(serial: u32, path: u32) -> DcoRamp {
        let g = Grade::Standard;
        DcoRamp {
            path,
            p: [pt(PartKind::CapFilm, g, 1e-9, serial, path, 410), pt(PartKind::ResistorMetal, g, 100e3, serial, path, 411), pt(PartKind::Bjt, g, 1.0, serial, path, 412), pt(PartKind::ResistorMetal, g, 10e3, serial, path, 413)],
            phase: 0.0,
            sub: false,
            lp: 0.0,
            cap: 1.0,
            range_err: 0.0,
            dac_err: 0.0,
            left: 0.0,
            range: 0.0,
            width: 0.5,
            sub_level: 0.5,
        }
    }
    /// (capacitor over nominal, range resistor error, ladder resistor error, share of the ramp left after the reset)
    fn derive(&self, u: &Upd) -> (f32, f32, f32, f32) {
        (ratio(&self.p[0], u, u.th.res), ratio(&self.p[1], u, u.th.res) - 1.0, ratio(&self.p[3], u, u.th.res) - 1.0, DCO_LEFT * self.p[2].wear_eff(u.env.age))
    }
    /// The saw's level over nominal for a note (semitones from C4) in a range (octaves): the charge current is set
    /// by a six-step ladder from the note and by a range resistor per octave, and neither is exact.
    pub fn level(cap: f32, range_err: f32, dac_err: f32, semis: f32, range: f32) -> f32 {
        let code = (semis.round() as i32 + 32).clamp(0, 63) as u32;
        let ladder: f32 = (0..6).map(|b| if code >> b & 1 == 1 { DCO_STEPS[b] * (1 << b) as f32 / 63.0 } else { 0.0 }).sum();
        (1.0 + dac_err * ladder) * (1.0 + range_err * range) / cap
    }
}
impl BlockImpl for DcoRamp {
    parts_impl!(4);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        (self.cap, self.range_err, self.dac_err, self.left) = self.derive(u);
        self.range = ((k[0] - 0.5) * 4.0).round();
        self.width = k[1];
        self.sub_level = k[2];
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let a = 5.0 * c.rail;
        // the edge of a worn reset is slow: one pole on the saw
        let dull = 1.0 - 0.7 * self.left / DCO_LEFT;
        for s in 0..n {
            let oct = (i[0][s] + self.range).clamp(-8.0, 6.5);
            let inc = ((C4 * oct.exp2()) as f64 / c.sr as f64).min(0.45);
            self.phase += inc;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
                self.sub = !self.sub;
            }
            let ph = self.phase as f32;
            let level = DcoRamp::level(self.cap, self.range_err, self.dac_err, i[0][s] * 12.0, self.range).clamp(0.0, 2.0);
            let ramp = self.left + (1.0 - self.left) * ph;
            let saw = a * level * (2.0 * ramp - 1.0);
            self.lp += (saw - self.lp) * dull;
            o[0][s] = self.lp;
            let w = (self.width + i[1][s] * 0.1).clamp(0.02, 0.98);
            o[1][s] = if ph < w { a } else { -a };
            o[2][s] = if self.sub { a } else { -a } * self.sub_level;
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        let (cap, r, d, _) = self.derive(u);
        20.0 * DcoRamp::level(cap, r, d, 0.0, 0.0).max(1e-6).log10()
    }
    fn reset(&mut self) {
        self.phase = 0.0;
        self.sub = false;
        self.lp = 0.0;
    }
    fn pitch_error_cents(&self) -> Option<f32> {
        Some(0.0)
    }
}

// ---- THRU-ZERO: a triangle core whose integrator turns round when the sum of its currents goes negative ----
#[derive(Clone)]
pub struct ThruZero {
    path: u32,
    p: [Part; 5],
    phase: f32,
    off: f32,
    scale: f32,
    bias_err: f32,
    tune: f32,
    index: f32,
    bias: f32,
}
/// Volts of op-amp offset drift to share of the carrier's frequency at the zero point (the bias sum is 1 V for the
/// whole carrier current). Assumed.
const TZ_BIAS_PER_V: f32 = 1.0;
impl ThruZero {
    pub fn new(serial: u32, path: u32) -> ThruZero {
        let g = Grade::Standard;
        let mut cap = pt(PartKind::CapFilm, Grade::Premium, 10e-9, serial, path, 420);
        cap.spec.tempco_ppm = -30.0;
        ThruZero {
            path,
            p: [cap, pt(PartKind::OpAmp, g, 4e6, serial, path, 421), pt(PartKind::Pot, g, 10e3, serial, path, 422), pt(PartKind::Bjt, g, 1.0, serial, path, 423), pt(PartKind::ResistorTempco, g, 1e3, serial, path, 424)],
            phase: 0.0,
            off: 0.0,
            scale: 1.0,
            bias_err: 0.0,
            tune: 0.0,
            index: 0.0,
            bias: 0.0,
        }
    }
    /// (pitch offset in octaves, scale, the zero point's error as a share of the carrier): the zero point is trimmed
    /// at the factory; what the op-amp's offset has moved since, and what a worn trimmer and mirror add, is left.
    fn derive(&self, u: &Upd) -> (f32, f32, f32) {
        let op = self.p[1].state(u.env, u.th.q1, 0.0).aux[0] - at_setup(&self.p[1], u).aux[0];
        let worn = 0.02 * u.env.chaos * (self.p[2].wear_eff(u.env.age) * self.p[2].draw + self.p[3].wear_eff(u.env.age) * self.p[3].draw2);
        (-drift(&self.p[0], u, u.th.res).log2(), drift(&self.p[4], u, u.th.q1), TZ_BIAS_PER_V * op + worn)
    }
}
impl BlockImpl for ThruZero {
    parts_impl!(5);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        (self.off, self.scale, self.bias_err) = self.derive(u);
        self.tune = (k[0] - 0.5) * 4.0;
        self.index = k[1] * 8.0;
        self.bias = (k[2] - 0.5) * 0.4;
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let a = 5.0 * c.rail;
        for s in 0..n {
            let hz = C4 * (self.off + self.scale * i[0][s] + self.tune).clamp(-8.0, 6.5).exp2();
            let index = (self.index + 0.8 * i[2][s]).clamp(0.0, 16.0);
            // the sum of the currents: the carrier, the zero point's offset, the modulator. Negative runs it backwards
            let f = hz * (1.0 + self.bias + self.bias_err + index * i[1][s] * 0.2);
            self.phase += (f / c.sr).clamp(-0.45, 0.45);
            self.phase -= self.phase.floor();
            let t = tri_of(self.phase);
            o[0][s] = a * t;
            o[1][s] = a * shaped(t, SINE_DRIVE);
            o[2][s] = if self.phase < 0.5 { a } else { -a };
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        100.0 * self.derive(u).2
    }
    fn reset(&mut self) {
        self.phase = 0.0;
    }
    fn pitch_error_cents(&self) -> Option<f32> {
        Some(1200.0 * (self.off + (1.0 + self.bias_err).max(0.01).log2()))
    }
}

// ---- DIVIDEDOWN: one master oscillator for the whole instrument, twelve dividers for the top octave, flip-flops for
// the octaves under it. Every voice's copy has the same master parts, so the keyboard moves as one ----
/// The top octave (C8 to B8) as whole-number divisions of the master: 478 for C, and for each note the nearest whole
/// number. The rounding is the fixed scale error of every divide-down instrument.
pub const TOP_DIVISORS: [u32; 12] = [478, 451, 426, 402, 379, 358, 338, 319, 301, 284, 268, 253];
/// The master's frequency: 478 times C8.
pub const MASTER_HZ: f64 = 478.0 * 261.625_56 * 16.0;
/// The level of the eleven notes that are not keyed, against the keyed one, on a new unit, and what a worn-out
/// supply decoupling adds. Assumed.
pub const LEAK_DB: f32 = -60.0;
pub const LEAK_WEAR_DB: f32 = 5.0;
#[derive(Clone)]
pub struct DivideDown {
    path: u32,
    p: [Part; 3],
    /// the phase of each top-octave note, in cycles
    top: [f64; 12],
    master: f64,
    leak: f32,
    tune: f32,
    shape: f32,
    vib: f32,
}
impl DivideDown {
    pub fn new(serial: u32, path: u32) -> DivideDown {
        let g = Grade::Standard;
        // (path 0 for every voice: there is one master oscillator in the instrument)
        DivideDown { path, p: [pt(PartKind::CapFilm, g, 100e-12, serial, 0, 430), pt(PartKind::ResistorMetal, g, 1.2e3, serial, 0, 431), pt(PartKind::CapElectro, g, 100e-6, serial, 0, 432)], top: [0.0; 12], master: 1.0, leak: 0.0, tune: 0.0, shape: 0.0, vib: 0.0 }
    }
    /// (the master over nominal, the leak's level as a ratio)
    fn derive(&self, u: &Upd) -> (f32, f32) {
        (1.0 / (drift(&self.p[0], u, u.th.res) * drift(&self.p[1], u, u.th.res)), 10f32.powf((LEAK_DB + LEAK_WEAR_DB * self.p[2].wear_eff(u.env.age)) / 20.0))
    }
}
impl BlockImpl for DivideDown {
    parts_impl!(3);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        let (m, leak) = self.derive(u);
        self.master = m as f64;
        self.leak = leak;
        self.tune = (k[0] - 0.5) / 6.0;
        self.shape = k[1];
        self.vib = k[2];
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let a = 5.0 * c.rail;
        for s in 0..n {
            // the key: the nearest note. It picks a divider and an octave; it cannot bend
            let key = (i[0][s] * 12.0).round().clamp(-48.0, 47.0) as i32 + 60;
            let (class, octave) = ((key.rem_euclid(12)) as usize, key.div_euclid(12));
            let m = MASTER_HZ * self.master * ((self.tune + self.vib * i[1][s] * 0.01) as f64).exp2() / c.sr as f64;
            let mut bleed = 0.0;
            for (j, ph) in self.top.iter_mut().enumerate() {
                *ph += m / TOP_DIVISORS[j] as f64;
                // (the dividers below the top octave are flip-flops: the phase is kept over 512 top-octave cycles)
                if *ph >= 512.0 {
                    *ph -= 512.0;
                }
                if j != class {
                    bleed += if ph.fract() < 0.5 { 1.0 } else { -1.0 };
                }
            }
            // octave 9 is the top octave; every octave under it is the same phase halved
            let down = (9 - octave).clamp(0, 8);
            let at = |k: i32| -> f32 { if (self.top[class] / (1u32 << k.clamp(0, 9)) as f64).fract() < 0.5 { 1.0 } else { -1.0 } };
            let (note, up, under) = (at(down), at(down - 1), at(down + 1));
            // PULSE SHAPE: the note gated by the octave above it is a quarter-wide pulse
            let pulse = if note > 0.0 && up > 0.0 { 1.0 } else { -1.0 };
            let voice = note + self.shape * (pulse - note);
            let leak = self.leak * bleed;
            o[0][s] = a * (voice + leak);
            o[1][s] = a * ((under + voice + if down > 0 { up } else { 0.0 }) / 3.0 + leak);
            o[2][s] = 0.0;
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        1200.0 * self.derive(u).0.log2()
    }
    fn reset(&mut self) {}
    fn pitch_error_cents(&self) -> Option<f32> {
        Some(1200.0 * (self.master as f32).log2())
    }
}

// ---- SUBHARM: four counters on one master: each gives a saw at the master's frequency over a whole number ----
#[derive(Clone)]
pub struct Subharm {
    path: u32,
    p: [Part; 4],
    hi: bool,
    /// samples since the last edge of the master, and the length of its last cycle
    since: f32,
    period: f32,
    count: [u32; 4],
    div: [u32; 4],
    level: [f32; 4],
    thr: f32,
    slip: f32,
    mix: f32,
    hiss: Hiss,
}
impl Subharm {
    pub fn new(serial: u32, path: u32) -> Subharm {
        let g = Grade::Standard;
        Subharm {
            path,
            p: [pt(PartKind::OpAmp, g, 4e6, serial, path, 440), pt(PartKind::ResistorMetal, g, 10e3, serial, path, 441), pt(PartKind::CapFilm, g, 22e-9, serial, path, 442), pt(PartKind::CapFilm, g, 22e-9, serial, path, 443)],
            hi: false,
            since: 0.0,
            period: 100.0,
            count: [0; 4],
            div: [2, 3, 4, 6],
            level: [1.0; 4],
            thr: 0.0,
            slip: 0.0,
            mix: 0.5,
            hiss: Hiss::new(serial ^ path ^ 0x5AB5),
        }
    }
    /// The whole number a knob (or a knob and SELECT) stands for: 1 to 24.
    pub fn divisor(knob: f32, select: f32) -> u32 {
        ((1.0 + knob * 23.0).round() as i32 + select.round() as i32).clamp(1, 24) as u32
    }
    /// (comparator threshold in volts at the jack, how marginal the counters are 0..1, the level of saws A and C,
    /// the level of saws B and D)
    fn derive(&self, u: &Upd) -> (f32, f32, f32, f32) {
        let c = self.p[0].state(u.env, u.th.q1, 0.0);
        (200.0 * c.aux[0] * ratio(&self.p[1], u, u.th.res), self.p[0].wear_eff(u.env.age) * u.env.chaos, 1.0 / ratio(&self.p[2], u, u.th.res), 1.0 / ratio(&self.p[3], u, u.th.res))
    }
}
impl BlockImpl for Subharm {
    parts_impl!(4);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        let (thr, slip, la, lb) = self.derive(u);
        (self.thr, self.slip) = (thr, slip);
        self.level = [la, lb, la, lb];
        for j in 0..4 {
            self.div[j] = Subharm::divisor(k[j], 0.0);
        }
        self.mix = k[4];
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let a = 5.0 * c.rail;
        let select = i[1][n - 1];
        for s in 0..n {
            let x = i[0][s];
            self.since += 1.0;
            if !self.hi && x > self.thr + 0.25 {
                self.hi = true;
                // a marginal counter misses a count now and then when the master is fast
                let fast = ((c.sr / self.since.max(2.0) - 4000.0) / 8000.0).clamp(0.0, 1.0);
                if !(self.slip * fast > 0.0 && self.hiss.gauss().abs() > 2.5 - 1.5 * self.slip * fast) {
                    for j in 0..4 {
                        self.count[j] = (self.count[j] + 1) % Subharm::divisor((self.div[j] as f32 - 1.0) / 23.0, select);
                    }
                }
                self.period = self.since;
                self.since = 0.0;
            } else if self.hi && x < self.thr - 0.25 {
                self.hi = false;
            }
            let frac = (self.since / self.period.max(1.0)).min(0.999);
            // no master for a twentieth of a second: the counters have nothing to count and the saws are let down
            let a = if self.since < 0.05 * c.sr { a } else { 0.0 };
            let mut saw = [0.0f32; 4];
            for j in 0..4 {
                let d = Subharm::divisor((self.div[j] as f32 - 1.0) / 23.0, select) as f32;
                saw[j] = self.level[j].min(2.0) * (2.0 * ((self.count[j] as f32).min(d - 1.0) + frac) / d - 1.0);
            }
            o[0][s] = a * self.mix * 0.5 * (saw[0] + saw[1] + saw[2] + saw[3]);
            o[1][s] = a * saw[0];
            o[2][s] = a * saw[1];
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        1000.0 * self.derive(u).0
    }
    fn reset(&mut self) {
        self.hi = false;
        self.since = 0.0;
        self.count = [0; 4];
    }
}
