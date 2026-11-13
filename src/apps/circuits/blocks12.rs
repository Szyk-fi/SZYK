//! Catalogue blocks 56 to 60 (effects and modulators: VIBE-4, ROTARY, SPREAD, TRAPEZOID, QUADRATURE). Original designs
//! after textbook topologies; no circuit is a copy of a named instrument.
use super::blocks::*;
use super::blocks5::{flush, k_of, parts_impl, ratio, Loop2, Trig};
use super::model::part::vt;
use super::model::{Grade, Part, PartKind};
use std::f32::consts::{PI, TAU};

const RAIL_V: f32 = 13.5;

// ---- VIBE-4: four phase stages whose corners are set by photocells, all lit by one lamp that is driven by a slow
// oscillator. The lamp's filament heats faster than it cools, so the sweep is lopsided ----
/// The lamp's rise and fall time constants (seconds, new lamp), the oscillator's range (hertz), the stages' corners at
/// half brightness (hertz, deliberately not evenly spread), how far the corners move over the whole brightness range
/// at full INTENSITY (octaves) and the damping of a stage. Assumed: typical of such lamps, not measured.
pub const VIBE_RISE_S: f32 = 0.03;
pub const VIBE_FALL_S: f32 = 0.18;
pub const VIBE_HZ: [f32; 2] = [0.4, 9.0];
pub const VIBE_STAGE_HZ: [f32; 4] = [260.0, 420.0, 700.0, 1250.0];
pub const VIBE_RANGE_OCT: f32 = 4.0;
pub const VIBE_DAMP: f32 = 0.6;
pub static VIBE_4: Spec = Spec {
    kind: Kind::Vibe4,
    name: "VIBE-4",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None), jk("RATE", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None), jk("LAMP", Class::Cv, 0.0, Normal::None)],
    knobs: &[("Speed", 0.4), ("Intensity", 0.6), ("Mode", 0.0)],
    parts: &["LAMP", "CELL 1", "CELL 2", "CELL 3", "CELL 4", "CAP 1-2", "CAP 3-4"],
    cost: 4.0,
    global: false,
    err_unit: "LAMP LOSS PCT",
};
#[derive(Clone)]
pub struct Vibe4 {
    path: u32,
    p: [Part; 7],
    phase: f32,
    th: f32,
    sv: [Loop2; 4],
    lamp: f32,
    tr: f32,
    tf: f32,
    cf: [f32; 4],
    rate: f32,
    inten: f32,
    vib: bool,
}
impl Vibe4 {
    pub fn new(serial: u32, path: u32) -> Vibe4 {
        let c = |k: u32| pt(PartKind::ResistorCarbon, Grade::Cheap, 100e3, serial, path, 1200 + k);
        let f = |k: u32| pt(PartKind::CapFilm, Grade::Cheap, 47e-9, serial, path, 1210 + k);
        Vibe4 { path, p: [pt(PartKind::Diode, Grade::Standard, 1.8, serial, path, 1199), c(0), c(1), c(2), c(3), f(0), f(1)], phase: 0.0, th: 0.0, sv: [Loop2::default(); 4], lamp: 1.0, tr: VIBE_RISE_S, tf: VIBE_FALL_S, cf: [1.0; 4], rate: 1.0, inten: 0.6, vib: false }
    }
    pub fn knob_hz(k: f32) -> f32 {
        exp_map(k, VIBE_HZ[0], VIBE_HZ[1])
    }
    /// (how bright the lamp still gets, its rise and fall time constants): an old filament is dimmer and takes longer to
    /// heat.
    pub fn lamp_now(&self, u: &Upd) -> (f32, f32, f32) {
        let w = self.p[0].wear_eff(u.env.age);
        let cold = (1.0 + 0.01 * (25.0 - u.env.t_amb)).clamp(0.6, 1.6);
        (1.0 - 0.35 * w, VIBE_RISE_S * (1.0 + 0.8 * w) * cold, VIBE_FALL_S * (1.0 + 0.2 * w))
    }
}
impl BlockImpl for Vibe4 {
    parts_impl!(7);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        (self.lamp, self.tr, self.tf) = self.lamp_now(u);
        self.cf = std::array::from_fn(|j| 1.0 / (ratio(&self.p[1 + j], u, u.th.res) * ratio(&self.p[5 + j / 2], u, u.th.res)));
        self.rate = Vibe4::knob_hz(k[0]);
        self.inten = k[1].clamp(0.0, 1.0);
        self.vib = k[2] > 0.5;
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let (kr, kf) = (k_of(self.tr, c.sr), k_of(self.tf, c.sr));
        for s in 0..n {
            self.phase += self.rate * (0.5 * i[1][s].clamp(-8.0, 8.0)).exp2() / c.sr;
            self.phase -= self.phase.floor();
            let d = 0.5 + 0.5 * (TAU * self.phase).sin();
            self.th += (d - self.th) * if d > self.th { kr } else { kf };
            let b = self.th * self.lamp;
            let sweep = (VIBE_RANGE_OCT * self.inten * (b - 0.5)).exp2();
            let x = i[0][s];
            let mut y = x;
            for j in 0..4 {
                let g = (PI * (VIBE_STAGE_HZ[j] * sweep * self.cf[j]).clamp(5.0, 0.45 * c.sr) / c.sr).tan();
                let (_, bp, _) = self.sv[j].tick(y, g, VIBE_DAMP);
                y -= 2.0 * VIBE_DAMP * bp;
            }
            o[0][s] = (if self.vib { y } else { 0.5 * (x + y) }).clamp(-RAIL_V, RAIL_V);
            o[1][s] = 10.0 * b;
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        100.0 * (1.0 - self.lamp_now(u).0)
    }
    fn reset(&mut self) {
        (self.phase, self.th, self.sv) = (0.0, 0.0, [Loop2::default(); 4]);
    }
}

// ---- ROTARY: a rotating horn over the highs and a drum under the lows, each with its own motor. Both turn the sound
// into a swirl of Doppler shift and loudness, and two microphones hear it a quarter turn apart ----
/// The slow and fast speeds (hertz) of the horn and of the drum, the time constant of the horn's and of the drum's
/// speed change (seconds; 90 % of a step takes 2.3 of them), the crossover (hertz), the horn's and the drum's Doppler
/// swing (seconds) and the horn's and the drum's loudness depth with the microphone near. Assumed from general
/// knowledge of such cabinets; no unit was measured.
pub const ROT_HORN_HZ: [f32; 2] = [0.8, 6.7];
pub const ROT_DRUM_HZ: [f32; 2] = [0.65, 5.8];
pub const ROT_TAU_S: [f32; 2] = [0.43, 1.95];
pub const ROT_XOVER_HZ: f32 = 800.0;
pub const ROT_SWING_S: [f32; 2] = [0.5e-3, 0.35e-3];
pub const ROT_DEPTH: [f32; 2] = [0.5, 0.35];
const ROT_BUF: usize = 256;
pub static ROTARY: Spec = Spec {
    kind: Kind::Rotary,
    name: "ROTARY",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None), jk("SPEED", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("L", Class::Audio, 0.0, Normal::None), jk("R", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Speed", 0.0), ("Accel", 0.5), ("Drive", 0.3), ("Mic dist", 0.3)],
    parts: &["BELT", "MOTOR", "TUBE", "XOVER C", "XOVER R"],
    cost: 2.2,
    global: false,
    err_unit: "TOP SPEED PCT",
};
#[derive(Clone)]
pub struct Rotary {
    path: u32,
    p: [Part; 5],
    buf: [[f32; ROT_BUF]; 2],
    w: usize,
    speed: [f32; 2],
    ph: [f32; 2],
    sv: Loop2,
    target: f32,
    tau: [f32; 2],
    top: f32,
    gdrv: f32,
    xo: f32,
    near: f32,
}
impl Rotary {
    pub fn new(serial: u32, path: u32) -> Rotary {
        Rotary { path, p: [pt(PartKind::ResistorCarbon, Grade::Standard, 1.0, serial, path, 1220), pt(PartKind::CapElectro, Grade::Cheap, 100e-6, serial, path, 1221), pt(PartKind::Jfet, Grade::Standard, 1.0, serial, path, 1222), pt(PartKind::CapFilm, Grade::Standard, 10e-9, serial, path, 1223), pt(PartKind::ResistorMetal, Grade::Standard, 20e3, serial, path, 1224)], buf: [[0.0; ROT_BUF]; 2], w: 0, speed: [0.0; 2], ph: [0.0, 0.0], sv: Loop2::default(), target: 0.0, tau: ROT_TAU_S, top: 1.0, gdrv: 1.0, xo: ROT_XOVER_HZ, near: 0.5 }
    }
    /// (the share of full speed the belt still turns the drum at, the motors' time constants over new).
    pub fn motor(&self, u: &Upd) -> (f32, f32) {
        let wb = self.p[0].wear_eff(u.env.age);
        let wm = self.p[1].wear_eff(u.env.age);
        (1.0 - 0.12 * wb, ratio(&self.p[1], u, 0.0) * (1.0 + 0.5 * wm))
    }
}
impl BlockImpl for Rotary {
    parts_impl!(5);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        let (top, tm) = self.motor(u);
        self.top = top;
        let acc = exp_map(k[1], 2.0, 0.5);
        self.tau = [ROT_TAU_S[0] * acc * tm, ROT_TAU_S[1] * acc * tm];
        let emis = self.p[2].state(u.env, u.th.q1, 0.0).value / self.p[2].spec.nominal;
        self.gdrv = (1.0 + 5.0 * k[2].clamp(0.0, 1.0)) * emis.max(0.2);
        self.xo = ROT_XOVER_HZ / (ratio(&self.p[3], u, u.th.res) * ratio(&self.p[4], u, u.th.res));
        self.near = 1.0 - 0.7 * k[3].clamp(0.0, 1.0);
        self.target = k[0].clamp(0.0, 1.0);
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let (kh, kd) = (k_of(self.tau[0], c.sr), k_of(self.tau[1], c.sr));
        let g = (PI * self.xo.clamp(50.0, 0.45 * c.sr) / c.sr).tan();
        let gn = 1.0 + 5.0;
        for s in 0..n {
            let t = (self.target + i[1][s] * 0.1).clamp(0.0, 1.0);
            let aim = [ROT_HORN_HZ[0] + t * (ROT_HORN_HZ[1] - ROT_HORN_HZ[0]), ROT_DRUM_HZ[0] + t * (ROT_DRUM_HZ[1] - ROT_DRUM_HZ[0])];
            self.speed[0] = flush(self.speed[0] + (aim[0] * self.top - self.speed[0]) * kh);
            self.speed[1] = flush(self.speed[1] + (aim[1] * self.top - self.speed[1]) * kd);
            for j in 0..2 {
                self.ph[j] += self.speed[j] / c.sr;
                self.ph[j] -= self.ph[j].floor();
            }
            // the tube stage: unity for small signals
            let v = (0.2 * self.gdrv * i[0][s]).tanh() * 5.0 / self.gdrv.max(1.0);
            let (lo, _, _) = self.sv.tick(v, g, 1.414);
            let hi = v - lo;
            self.buf[0][self.w] = hi;
            self.buf[1][self.w] = lo;
            let mut out = [0.0f32; 2];
            for m in 0..2 {
                // the two microphones a quarter turn apart
                let off = if m == 0 { -0.125 } else { 0.125 };
                for b in 0..2 {
                    let a = TAU * (self.ph[b] + off);
                    let dly = (1.0e-3 + ROT_SWING_S[b] * (0.5 + 0.5 * self.near) * a.sin()) * c.sr;
                    let pos = self.w as f32 + ROT_BUF as f32 - dly;
                    let (i0, fr) = (pos.floor() as usize, pos.fract());
                    let x = self.buf[b][i0 % ROT_BUF] * (1.0 - fr) + self.buf[b][(i0 + 1) % ROT_BUF] * fr;
                    out[m] += x * (1.0 + ROT_DEPTH[b] * self.near * a.cos());
                }
            }
            self.w = (self.w + 1) % ROT_BUF;
            let _ = gn;
            o[0][s] = out[0].clamp(-RAIL_V, RAIL_V);
            o[1][s] = out[1].clamp(-RAIL_V, RAIL_V);
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        100.0 * (1.0 - self.motor(u).0)
    }
    fn reset(&mut self) {
        (self.buf, self.w, self.speed, self.ph, self.sv) = ([[0.0; ROT_BUF]; 2], 0, [0.0; 2], [0.0; 2], Loop2::default());
    }
}

// ---- SPREAD: a mono signal is split into two by a pair of all-pass stages: one side gets the input plus the shifted
// copy, the other the input minus it, so the two add back to the input exactly ----
pub const SPREAD_HZ: [f32; 2] = [150.0, 2500.0];
pub const SPREAD_MAX_TILT: f32 = 0.03;
pub static SPREAD: Spec = Spec {
    kind: Kind::Spread,
    name: "SPREAD",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None)],
    outs: &[jk("L", Class::Audio, 0.0, Normal::None), jk("R", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Width", 0.6), ("Freq", 0.5)],
    parts: &["C1", "C2"],
    cost: 1.2,
    global: false,
    err_unit: "TILT PCT",
};
#[derive(Clone)]
pub struct Spread {
    path: u32,
    p: [Part; 2],
    sv: [Loop2; 2],
    w: f32,
    f: [f32; 2],
    tilt: f32,
}
impl Spread {
    pub fn new(serial: u32, path: u32) -> Spread {
        Spread { path, p: [pt(PartKind::CapFilm, Grade::Cheap, 10e-9, serial, path, 1230), pt(PartKind::CapFilm, Grade::Cheap, 10e-9, serial, path, 1231)], sv: [Loop2::default(); 2], w: 0.6, f: [500.0, 1350.0], tilt: 0.0 }
    }
    pub fn tilt_of(&self, u: &Upd) -> f32 {
        (0.5 * (ratio(&self.p[0], u, u.th.res) - ratio(&self.p[1], u, u.th.res))).clamp(-SPREAD_MAX_TILT, SPREAD_MAX_TILT)
    }
}
impl BlockImpl for Spread {
    parts_impl!(2);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        self.w = k[0].clamp(0.0, 1.0);
        let f = exp_map(k[1], SPREAD_HZ[0], SPREAD_HZ[1]);
        self.f = [f / ratio(&self.p[0], u, u.th.res), 2.7 * f / ratio(&self.p[1], u, u.th.res)];
        self.tilt = self.tilt_of(u);
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let g = [(PI * self.f[0].clamp(10.0, 0.45 * c.sr) / c.sr).tan(), (PI * self.f[1].clamp(10.0, 0.45 * c.sr) / c.sr).tan()];
        for s in 0..n {
            let x = i[0][s];
            let mut a = x;
            for j in 0..2 {
                let (_, bp, _) = self.sv[j].tick(a, g[j], 0.7);
                a -= 1.4 * bp;
            }
            o[0][s] = ((0.5 * x + 0.5 * self.w * a) * (1.0 + self.tilt)).clamp(-RAIL_V, RAIL_V);
            o[1][s] = ((0.5 * x - 0.5 * self.w * a) * (1.0 - self.tilt)).clamp(-RAIL_V, RAIL_V);
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        100.0 * self.tilt_of(u)
    }
    fn reset(&mut self) {
        self.sv = [Loop2::default(); 2];
    }
}

// ---- TRAPEZOID: attack, on, decay, off, and round again. With OFF at its end it waits for a trigger instead ----
/// The shortest and longest segment (seconds), and the time (seconds) at which a new timing capacitor's leakage costs
/// a segment half its length.
pub const TRAP_S: [f32; 2] = [0.002, 10.0];
pub const TRAP_LEAK_S: f32 = 2000.0;
pub static TRAPEZOID: Spec = Spec {
    kind: Kind::Trapezoid,
    name: "TRAPEZOID",
    ins: &[jk("TRIG", Class::Gate, 0.0, Normal::None), jk("DECAY", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("ENV", Class::Cv, 0.0, Normal::None), jk("INV", Class::Cv, 0.0, Normal::None)],
    knobs: &[("Attack", 0.3), ("On", 0.3), ("Decay", 0.5), ("Off", 0.5)],
    parts: &["ATTACK C", "ON C", "DECAY C", "OFF C"],
    cost: 0.8,
    global: false,
    err_unit: "LONG SEG PCT",
};
#[derive(Clone)]
pub struct Trapezoid {
    path: u32,
    p: [Part; 4],
    seg: u8,
    v: f32,
    left: f32,
    t: [f32; 4],
    manual: bool,
    trig: Trig,
}
impl Trapezoid {
    pub fn new(serial: u32, path: u32) -> Trapezoid {
        let c = |k: u32| pt(PartKind::CapElectro, Grade::Cheap, 10e-6, serial, path, 1240 + k);
        Trapezoid { path, p: [c(0), c(1), c(2), c(3)], seg: 3, v: 0.0, left: 0.0, t: [0.1; 4], manual: false, trig: Trig::default() }
    }
    pub fn knob_s(k: f32) -> f32 {
        exp_map(k, TRAP_S[0], TRAP_S[1])
    }
    /// A segment of `t` seconds as this unit's capacitors give it.
    pub fn seg_s(&self, j: usize, t: f32, u: &Upd) -> f32 {
        let w = self.p[j].wear_eff(u.env.age);
        t * ratio(&self.p[j], u, 0.0) / (1.0 + t / (TRAP_LEAK_S / (1.0 + 40.0 * w)))
    }
}
impl BlockImpl for Trapezoid {
    parts_impl!(4);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        self.t = std::array::from_fn(|j| self.seg_s(j, Trapezoid::knob_s(k[j]), u));
        self.manual = k[3] >= 0.99;
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        for s in 0..n {
            if self.trig.rose(i[0][s]) {
                self.seg = 0;
            }
            let cv = i[1][s].clamp(0.0, 10.0);
            match self.seg {
                0 => {
                    self.v += 10.0 / (self.t[0] * c.sr);
                    if self.v >= 10.0 {
                        (self.v, self.seg, self.left) = (10.0, 1, self.t[1] * c.sr);
                    }
                }
                1 => {
                    self.left -= 1.0;
                    if self.left <= 0.0 {
                        self.seg = 2;
                    }
                }
                2 => {
                    self.v -= 10.0 / (self.t[2] / (cv * 0.4).exp2() * c.sr);
                    if self.v <= 0.0 {
                        (self.v, self.seg, self.left) = (0.0, 3, self.t[3] * c.sr);
                    }
                }
                _ => {
                    self.left -= 1.0;
                    if self.left <= 0.0 && !self.manual {
                        self.seg = 0;
                    }
                }
            }
            o[0][s] = self.v;
            o[1][s] = 10.0 - self.v;
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        100.0 * (1.0 - self.seg_s(0, TRAP_S[1], u) / TRAP_S[1] / ratio(&self.p[0], u, 0.0))
    }
    fn reset(&mut self) {
        (self.seg, self.v, self.left, self.trig) = (3, 0.0, 0.0, Trig::default());
    }
}

// ---- QUADRATURE: two integrators in a loop: a sine and a cosine, turning from slower than a heartbeat to well into
// the audio band ----
/// The rate range in each of the two ranges (hertz), the third-harmonic share the limiting diodes leave at full swing
/// (new), and the loop's amplitude control gain per sample. Assumed.
pub const QUAD_HZ: [[f32; 2]; 2] = [[0.05, 30.0], [30.0, 6000.0]];
pub const QUAD_BETA: f32 = 0.02;
pub const QUAD_AGC: f32 = 2e-2;
pub static QUADRATURE: Spec = Spec {
    kind: Kind::Quadrature,
    name: "QUADRATURE",
    ins: &[jk("RATE", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("SIN", Class::Cv, 0.0, Normal::None), jk("COS", Class::Cv, 0.0, Normal::None), jk("INV", Class::Cv, 0.0, Normal::None)],
    knobs: &[("Rate", 0.5), ("Range", 0.0), ("Level", 0.5)],
    parts: &["INT C1", "INT C2", "INT A1", "INT A2", "LIMIT D"],
    cost: 1.5,
    global: false,
    err_unit: "PHASE DEG",
};
#[derive(Clone)]
pub struct Quadrature {
    path: u32,
    p: [Part; 5],
    s: f32,
    c: f32,
    hz: f32,
    lvl: f32,
    cr: [f32; 2],
    gbw: [f32; 2],
    beta: f32,
}
impl Quadrature {
    pub fn new(serial: u32, path: u32) -> Quadrature {
        let g = Grade::Standard;
        Quadrature { path, p: [pt(PartKind::CapFilm, g, 10e-9, serial, path, 1250), pt(PartKind::CapFilm, g, 10e-9, serial, path, 1251), pt(PartKind::OpAmp, g, 4e6, serial, path, 1252), pt(PartKind::OpAmp, g, 4e6, serial, path, 1253), pt(PartKind::Diode, g, 0.6, serial, path, 1254)], s: 0.0, c: 1.0, hz: 1.0, lvl: 5.0, cr: [1.0; 2], gbw: [4e6; 2], beta: QUAD_BETA }
    }
    pub fn knob_hz(rate: f32, range: f32) -> f32 {
        let r = if range > 0.5 { QUAD_HZ[1] } else { QUAD_HZ[0] };
        exp_map(rate, r[0], r[1])
    }
    /// The phase error of the pair from a quarter turn at `hz`, degrees: each integrator's op-amp lags by hz over its
    /// gain-bandwidth product (radians) and the two do not lag alike.
    pub fn phase_err_deg(&self, hz: f32) -> f32 {
        (hz / self.gbw[0] - hz / self.gbw[1]).to_degrees() * 0.5 * 2.0
    }
}
impl BlockImpl for Quadrature {
    parts_impl!(5);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        self.hz = Quadrature::knob_hz(k[0], k[1]);
        self.lvl = 10.0 * k[2].clamp(0.0, 1.0);
        self.cr = [ratio(&self.p[0], u, u.th.res), ratio(&self.p[1], u, u.th.res)];
        self.gbw = [self.p[2].state(u.env, u.th.q1, 0.0).value.max(1e3), self.p[3].state(u.env, u.th.q1, 0.0).value.max(1e3)];
        let vf = self.p[4].state(u.env, u.th.q1, 0.0).value.max(0.1);
        self.beta = QUAD_BETA * 0.6 / vf;
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        for s in 0..n {
            let hz = (self.hz * (i[0][s].clamp(-8.0, 8.0)).exp2()).clamp(0.001, 0.2 * c.sr);
            // trapezoidal integrators, so the pair stays a quarter turn apart at any rate
            let a = (PI * hz / c.sr).tan();
            let (a1, a2) = (a / self.cr[0], a / self.cr[1]);
            // the op-amps' lag: a share of each integrator's own state leaks out per step
            let (l1, l2) = (a1 * hz / self.gbw[0], a2 * hz / self.gbw[1]);
            let (s0, c0) = (self.s * (1.0 - l1), self.c * (1.0 - l2));
            let p = a1 * a2;
            self.s = flush(((1.0 - p) * s0 + 2.0 * a1 * c0) / (1.0 + p));
            self.c = flush(c0 - a2 * (s0 + self.s));
            let e1 = a1;
            let e2 = a2;
            let q = self.s * self.s + (e1 / e2) * self.c * self.c;
            let a = 1.0 + QUAD_AGC * (1.0 - q);
            self.s *= a;
            self.c *= a;
            let ds = self.s - self.beta * self.s * self.s * self.s;
            let dc = self.c - self.beta * self.c * self.c * self.c;
            o[0][s] = (self.lvl * ds).clamp(-RAIL_V, RAIL_V);
            o[1][s] = (self.lvl * dc).clamp(-RAIL_V, RAIL_V);
            o[2][s] = -o[0][s];
        }
    }
    fn metric(&self, _u: &Upd, k: &[f32; MAXK]) -> f32 {
        self.phase_err_deg(Quadrature::knob_hz(k[0], k[1]))
    }
    fn reset(&mut self) {
        (self.s, self.c) = (0.0, 1.0);
    }
}
#[allow(unused)]
fn _unused(_: f32) -> f32 {
    vt(25.0)
}
