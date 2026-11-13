//! Catalogue blocks 47 to 55, the second tier's shapers, colour and dynamics (ANIMATOR, RECTIFIER, SINE SHAPE,
//! FUZZ-GE, TRIODE, IRON, MIX-DISCRETE, SWING VCA, FET LIMIT). Original designs after textbook topologies; no circuit
//! is a copy of a named instrument.
use super::blocks::*;
use super::blocks5::{drift, flush, k_of, parts_impl, ratio, Loop2};
use super::model::noise::Hiss;
use super::model::part::{vt, VBE_TEMPCO};
use super::model::{Grade, Part, PartKind};
use std::f32::consts::{PI, TAU};

const RAIL_V: f32 = 13.5;
#[inline]
fn g_tpt(hz: f32, sr: f32) -> f32 {
    (PI * hz.clamp(1.0, 0.45 * sr) / sr).tan()
}

// ---- ANIMATOR: a saw is turned into several copies of itself whose wrap points slide slowly back and forth ----
/// The slow oscillators' ratios to RATE, the range of RATE (hertz) and the most a copy's phase moves at full DEPTH
/// (cycles, either way).
pub const ANIM_RATIOS: [f32; 4] = [1.0, 1.31, 1.73, 2.27];
pub const ANIM_HZ: [f32; 2] = [0.2, 8.0];
pub const ANIM_PHASE: f32 = 0.1;
pub static ANIMATOR: Spec = Spec {
    kind: Kind::Animator,
    name: "ANIMATOR",
    ins: &[jk("SAW IN", Class::Audio, 0.0, Normal::None), jk("DEPTH", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Voices", 1.0), ("Rate", 0.4), ("Depth", 0.5)],
    parts: &["LFO C1", "LFO C2", "LFO C3", "LFO C4", "COMPARATOR"],
    cost: 1.2,
    global: false,
    err_unit: "RATE SCATTER PCT",
};
#[derive(Clone)]
pub struct Animator {
    path: u32,
    p: [Part; 5],
    ph: [f32; 4],
    rate: [f32; 4],
    n: usize,
    depth: f32,
    off: f32,
}
impl Animator {
    pub fn new(serial: u32, path: u32) -> Animator {
        let c = |k: u32| pt(PartKind::CapFilm, Grade::Cheap, 1e-6, serial, path, 1100 + k);
        Animator { path, p: [c(0), c(1), c(2), c(3), pt(PartKind::OpAmp, Grade::Standard, 4e6, serial, path, 1104)], ph: [0.0, 0.25, 0.5, 0.75], rate: ANIM_RATIOS, n: 4, depth: 0.5, off: 0.0 }
    }
    pub fn rates(&self, u: &Upd, k: &[f32; MAXK]) -> [f32; 4] {
        std::array::from_fn(|j| exp_map(k[1], ANIM_HZ[0], ANIM_HZ[1]) * ANIM_RATIOS[j] / ratio(&self.p[j], u, u.th.res))
    }
}
impl BlockImpl for Animator {
    parts_impl!(5);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        self.rate = self.rates(u, k);
        self.n = 1 + (k[0].clamp(0.0, 1.0) * 3.0).round() as usize;
        self.depth = k[2].clamp(0.0, 1.0);
        // the comparators' offsets slide every copy by the same small amount
        self.off = self.p[4].state(u.env, u.th.q1, 0.0).aux[0] * 5.0;
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let inc: [f32; 4] = std::array::from_fn(|j| self.rate[j] / c.sr);
        for s in 0..n {
            let x = (i[0][s] / 5.0).clamp(-1.0, 1.0);
            let phi = 0.5 * x + 0.5;
            let d = (self.depth + 0.05 * i[1][s]).clamp(0.0, 1.0) * ANIM_PHASE;
            let mut sum = x;
            for j in 0..self.n {
                self.ph[j] += inc[j];
                self.ph[j] -= self.ph[j].floor();
                let ph = (phi + d * (TAU * self.ph[j]).sin() + self.off).rem_euclid(1.0);
                sum += 2.0 * ph - 1.0;
            }
            o[0][s] = 5.0 * sum / (self.n as f32 + 1.0);
        }
    }
    fn metric(&self, u: &Upd, k: &[f32; MAXK]) -> f32 {
        let r = self.rates(u, k);
        let base = exp_map(k[1], ANIM_HZ[0], ANIM_HZ[1]);
        100.0 * (0..4).map(|j| (r[j] / (base * ANIM_RATIOS[j]) - 1.0).abs()).fold(0.0, f32::max)
    }
    fn reset(&mut self) {
        self.ph = [0.0, 0.25, 0.5, 0.75];
    }
}

// ---- RECTIFIER: diodes that need their drop before they pass anything ----
/// The smoothing of the knee, volts.
pub const RECT_KNEE_V: f32 = 0.02;
pub static RECTIFIER: Spec = Spec {
    kind: Kind::Rectifier,
    name: "RECTIFIER",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None)],
    outs: &[jk("FULL", Class::Audio, 0.0, Normal::None), jk("HALF+", Class::Audio, 0.0, Normal::None), jk("HALF-", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Blend", 1.0), ("Offset", 0.5)],
    parts: &["DIODE +", "DIODE -", "R LOAD"],
    cost: 0.5,
    global: false,
    err_unit: "DEAD ZONE MV",
};
#[derive(Clone)]
pub struct Rectifier {
    path: u32,
    p: [Part; 3],
    vd: [f32; 2],
    blend: f32,
    off: f32,
}
impl Rectifier {
    pub fn new(serial: u32, path: u32) -> Rectifier {
        let d = |k: u32| pt(PartKind::Diode, Grade::Cheap, 0.6, serial, path, 1110 + k);
        Rectifier { path, p: [d(0), d(1), pt(PartKind::ResistorMetal, Grade::Standard, 10e3, serial, path, 1112)], vd: [0.0; 2], blend: 1.0, off: 0.0 }
    }
    /// The two diodes' drops as the signal sees them (a tenth of the part's drop: the diodes sit in a feedback loop),
    /// volts. They are bigger when cold.
    pub fn drops(&self, u: &Upd) -> [f32; 2] {
        [0.1 * self.p[0].state(u.env, u.th.q1, 0.0).value, 0.1 * self.p[1].state(u.env, u.th.q2, 0.0).value]
    }
}
#[inline]
fn knee(a: f32) -> f32 {
    0.5 * (a + (a * a + RECT_KNEE_V * RECT_KNEE_V).sqrt())
}
impl BlockImpl for Rectifier {
    parts_impl!(3);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        self.vd = self.drops(u);
        self.blend = k[0].clamp(0.0, 1.0);
        self.off = (k[1] - 0.5) * 2.0;
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, _c: &Ctx) {
        for s in 0..n {
            let x = i[0][s] + self.off;
            let (pos, neg) = (knee(x - self.vd[0]), knee(-x - self.vd[1]));
            o[0][s] = ((1.0 - self.blend) * i[0][s] + self.blend * (pos + neg)).clamp(-RAIL_V, RAIL_V);
            o[1][s] = pos.clamp(-RAIL_V, RAIL_V);
            o[2][s] = (-neg).clamp(-RAIL_V, RAIL_V);
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        let d = self.drops(u);
        1000.0 * 0.5 * (d[0] + d[1])
    }
}

// ---- SINE SHAPE: a differential pair rounds a triangle toward a sine ----
/// The pair's gain at the two ends of DRIVE (volts per volt of the pair's input over its thermal voltage), and the
/// signal level that is full scale, volts.
pub const SINESH_A: [f32; 2] = [0.3, 6.0];
pub const SINESH_FULL_V: f32 = 5.0;
/// The emitter degeneration, as a share of the pair's own slope (it flattens the transfer: the plain pair gives 1.4 %
/// at best, with this 0.5 %).
pub const SINESH_DEGEN: f32 = 0.3;
pub static SINE_SHAPE: Spec = Spec {
    kind: Kind::SineShape,
    name: "SINE SHAPE",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None), jk("DRIVE", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Drive", 0.5), ("Symmetry", 0.5)],
    parts: &["Q1", "Q2", "R TAIL"],
    cost: 0.4,
    global: false,
    err_unit: "OFFSET MV",
};
#[derive(Clone)]
pub struct SineShape {
    path: u32,
    p: [Part; 3],
    a: f32,
    vos: f32,
    d: f32,
    peak: f32,
    y0: f32,
}
impl SineShape {
    pub fn new(serial: u32, path: u32) -> SineShape {
        SineShape { path, p: [pt(PartKind::Bjt, Grade::Cheap, 1e-14, serial, path, 1120), pt(PartKind::Bjt, Grade::Cheap, 1e-14, serial, path, 1121), pt(PartKind::ResistorMetal, Grade::Standard, 10e3, serial, path, 1122)], a: 1.8, vos: 0.0, d: SINESH_DEGEN, peak: 1.0, y0: 0.0 }
    }
    pub fn knob_a(k: f32) -> f32 {
        exp_map(k, SINESH_A[0], SINESH_A[1])
    }
    /// The pair's output for an input `x` (full scale 1): y = tanh(a (x - d y)), by Newton's method.
    #[inline]
    fn solve(a: f32, d: f32, x: f32) -> f32 {
        let mut y = (a * x).tanh();
        for _ in 0..3 {
            let t = (a * (x - d * y)).tanh();
            y -= (y - t) / (1.0 + a * d * (1.0 - t * t));
        }
        y
    }
    /// The pair's input-referred offset as a fraction of full scale: the two devices' own offsets, and the difference
    /// in their temperatures (a Vbe moves 2 mV per kelvin), against the full-scale signal at the pair (a tenth of a
    /// volt after the input divider), then the SYMMETRY trim.
    pub fn offset(&self, u: &Upd, sym: f32) -> f32 {
        let (a, b) = (self.p[0].state(u.env, u.th.q1, 0.0), self.p[1].state(u.env, u.th.q2, 0.0));
        let dv = a.aux[0] - b.aux[0] + VBE_TEMPCO * (u.th.q1 - u.th.q2);
        (dv + 0.02 * (sym - 0.5)) / 0.1
    }
}
impl BlockImpl for SineShape {
    parts_impl!(3);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        self.a = SineShape::knob_a(k[0]) * vt(25.0 + RISE_CAL_K) / vt(u.env.t_amb + u.th.q1);
        self.vos = self.offset(u, k[1]);
        // the tail resistor sets the degeneration
        self.d = SINESH_DEGEN * ratio(&self.p[2], u, u.th.res);
        self.peak = SineShape::solve(self.a, self.d, 1.0);
        self.y0 = SineShape::solve(self.a, self.d, self.vos);
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, _c: &Ctx) {
        for s in 0..n {
            let cv = i[1][s].clamp(-4.0, 4.0);
            let (a, peak, y0) = if cv == 0.0 { (self.a, self.peak, self.y0) } else {
                let a = self.a * (0.5 * cv).exp2();
                (a, SineShape::solve(a, self.d, 1.0), SineShape::solve(a, self.d, self.vos))
            };
            let y = (SineShape::solve(a, self.d, i[0][s] / SINESH_FULL_V + self.vos) - y0) / peak;
            o[0][s] = SINESH_FULL_V * y;
        }
    }
    fn metric(&self, u: &Upd, k: &[f32; MAXK]) -> f32 {
        1000.0 * 0.1 * self.offset(u, k[1]).abs()
    }
}

// ---- FUZZ-GE: two germanium transistors; the leakage of the second moves its bias with the room ----
/// The supply, the collector load, the collector current at the middle of BIAS with nothing leaking more than at
/// set-up, the leakage at 25 C (germanium: it doubles every 10 K).
pub const FUZZ_VCC: f32 = 9.0;
pub const FUZZ_RC: f32 = 10e3;
pub const FUZZ_IC0: f32 = 0.45e-3;
pub const FUZZ_ICBO: f32 = 5e-6;
pub static FUZZ_GE: Spec = Spec {
    kind: Kind::FuzzGe,
    name: "FUZZ-GE",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Fuzz", 0.7), ("Bias", 0.5), ("Volume", 0.5)],
    parts: &["Q1", "Q2", "C IN"],
    cost: 0.5,
    global: false,
    err_unit: "BIAS MV",
};
#[derive(Clone)]
pub struct FuzzGe {
    path: u32,
    p: [Part; 3],
    gain: f32,
    gate: f32,
    up: f32,
    down: f32,
    vol: f32,
    hp_hz: f32,
    hp_s: f32,
    lp: f32,
}
impl FuzzGe {
    pub fn new(serial: u32, path: u32) -> FuzzGe {
        FuzzGe { path, p: [pt(PartKind::Bjt, Grade::Vintage, 1e-9, serial, path, 1130), pt(PartKind::Bjt, Grade::Vintage, 1e-9, serial, path, 1131), pt(PartKind::CapElectro, Grade::Cheap, 2.2e-6, serial, path, 1132)], gain: 20.0, gate: 0.0, up: 4.5, down: 4.4, vol: 1.0, hp_hz: 60.0, hp_s: 0.0, lp: 0.0 }
    }
    /// The second transistor's collector voltage at rest, volts: the supply less the load times the collector current.
    /// The current is set by the base bias (a trim on BIAS) and grows by beta times the leakage that has been added
    /// since the bias was set at 25 C.
    pub fn bias_v(&self, u: &Upd, k: &[f32; MAXK]) -> f32 {
        let s = self.p[1].state(u.env, u.th.q2, 0.0);
        let beta = 0.8 * s.aux[1];
        let leak = |t: f32| FUZZ_ICBO * 2f32.powf((t - 25.0) / 10.0);
        let ic = FUZZ_IC0 * (1.0 + 0.8 * (k[1] - 0.5)) + beta * (leak(u.env.t_amb + u.th.q2) - leak(25.0 + RISE_CAL_K));
        (FUZZ_VCC - FUZZ_RC * ic).clamp(0.1, FUZZ_VCC - 0.1)
    }
}
impl BlockImpl for FuzzGe {
    parts_impl!(3);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        let v = self.bias_v(u, k);
        self.up = FUZZ_VCC - v;
        self.down = v - 0.1;
        // away from the middle of the supply the stage needs a push before anything comes out
        self.gate = 0.4 * (v - 6.5).max(2.5 - v).max(0.0);
        self.gain = exp_map(k[0], 4.0, 80.0) * (1.0 - 0.3 * self.p[0].wear_eff(u.env.age));
        self.vol = 2.0 * k[2];
        let c = self.p[2].state(u.env, 0.0, 0.0).value;
        self.hp_hz = 1.0 / (TAU * 8e3 * c);
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let (kh, kl) = (k_of(1.0 / (TAU * self.hp_hz.max(1.0)), c.sr), k_of(1.0 / (TAU * 6000.0), c.sr));
        for s in 0..n {
            self.hp_s = flush(self.hp_s + (i[0][s] - self.hp_s) * kh);
            self.lp = flush(self.lp + (i[0][s] - self.hp_s - self.lp) * kl);
            let u = self.gain * 0.1 * self.lp;
            let d = if u.abs() <= self.gate { 0.0 } else { u - self.gate * u.signum() };
            let y = if d >= 0.0 { self.up * (d / self.up).tanh() } else { -self.down * (-d / self.down).tanh() };
            o[0][s] = (self.vol * y).clamp(-RAIL_V, RAIL_V);
        }
    }
    fn metric(&self, u: &Upd, k: &[f32; MAXK]) -> f32 {
        1000.0 * (self.bias_v(u, k) - (FUZZ_VCC - FUZZ_RC * FUZZ_IC0 * (1.0 + 0.8 * (k[1] - 0.5)))).abs()
    }
    fn reset(&mut self) {
        (self.hp_s, self.lp) = (0.0, 0.0);
    }
}

// ---- TRIODE: one tube stage with a small bypass capacitor on its cathode ----
/// The stage's gain with the cathode bypassed and how much of it is left at low frequencies, with the capacitor new;
/// the corner of the bypass with the nominal capacitor, hertz; the grid-current recovery time, seconds.
pub const TRIODE_GAIN: f32 = 2.5;
pub const TRIODE_LF: f32 = 0.35;
pub const TRIODE_CORNER_HZ: f32 = 204.0;
pub const TRIODE_BLOCK_S: f32 = 0.12;
pub static TRIODE: Spec = Spec {
    kind: Kind::Triode,
    name: "TRIODE",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Gain", 0.5), ("Bias", 0.5), ("Output", 0.5)],
    parts: &["TUBE", "C BYPASS", "C COUPLE", "R GRID"],
    cost: 0.7,
    global: false,
    err_unit: "CORNER HZ",
};
#[derive(Clone)]
pub struct Triode {
    path: u32,
    p: [Part; 4],
    hp_s: f32,
    block: f32,
    drive: f32,
    bias: f32,
    out: f32,
    corner: f32,
    emis: f32,
}
impl Triode {
    pub fn new(serial: u32, path: u32) -> Triode {
        Triode { path, p: [pt(PartKind::Jfet, Grade::Standard, 1.0, serial, path, 1140), pt(PartKind::CapElectro, Grade::Cheap, 3.3e-6, serial, path, 1141), pt(PartKind::CapFilm, Grade::Standard, 22e-9, serial, path, 1142), pt(PartKind::ResistorCarbon, Grade::Standard, 1e6, serial, path, 1143)], hp_s: 0.0, block: 0.0, drive: 1.0, bias: 0.0, out: 1.0, corner: TRIODE_CORNER_HZ, emis: 1.0 }
    }
    /// The bypass corner of this unit now, hertz: the capacitor has lost value and the cell's resistance is what it is.
    pub fn corner_hz(&self, u: &Upd) -> f32 {
        let s = self.p[1].state(u.env, 0.0, 2.0);
        TRIODE_CORNER_HZ * 3.3e-6 / s.value.max(1e-9)
    }
    pub fn emission(&self, u: &Upd) -> f32 {
        self.p[0].state(u.env, u.th.q1, 0.0).value / self.p[0].spec.nominal
    }
}
impl BlockImpl for Triode {
    parts_impl!(4);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        self.corner = self.corner_hz(u);
        self.emis = self.emission(u);
        self.drive = TRIODE_GAIN * exp_map(k[0], 0.25, 4.0) * self.emis;
        self.bias = 0.15 * (k[1] - 0.5);
        self.out = 2.0 * k[2];
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let kc = k_of(1.0 / (TAU * self.corner), c.sr);
        let kb = k_of(TRIODE_BLOCK_S, c.sr);
        let cut = 0.35 * self.emis.min(1.0);
        for s in 0..n {
            let x = i[0][s] * 0.2;
            // the cathode: the stage's gain is the low-frequency gain for slow signals and the full gain for fast ones
            self.hp_s = flush(self.hp_s + (x - self.hp_s) * kc);
            let lf = TRIODE_LF * x + (1.0 - TRIODE_LF) * (x - self.hp_s);
            let vg = self.drive * lf + self.bias - self.block;
            // grid current: a positive grid charges the coupling capacitor, and the stage goes quiet until it leaks away
            if vg > 0.0 {
                self.block += 0.05 * vg;
            }
            self.block = flush(self.block - self.block * kb);
            // plate current ~ (v + cutoff)^1.5 above cutoff, none below it
            let v = (vg + cut).max(0.0);
            let i_p = v * v.sqrt();
            let rest = cut * cut.sqrt();
            o[0][s] = (-5.0 * self.out * (i_p - rest) / (cut.max(0.1)).sqrt() * 1.2).clamp(-RAIL_V, RAIL_V);
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        self.corner_hz(u)
    }
    fn reset(&mut self) {
        (self.hp_s, self.block) = (0.0, 0.0);
    }
}

// ---- IRON: a transformer: its core saturates at low frequencies, and its leakage inductance and winding capacitance
// ring near the top ----
/// The flux (volt-seconds) at which the core is at its knee for SIZE in the middle; the source resistance the
/// magnetising current flows through, ohm per volt; the resonance, hertz; the Q at the two ends of LOAD.
pub const IRON_FLUX: f32 = 0.012;
pub const IRON_RS: f32 = 0.3;
pub const IRON_HZ: f32 = 16_000.0;
pub const IRON_Q: [f32; 2] = [0.6, 3.5];
pub static IRON: Spec = Spec {
    kind: Kind::Iron,
    name: "IRON",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Drive", 0.5), ("Load", 0.5), ("Size", 0.5)],
    parts: &["CORE", "C WINDING", "R LOAD"],
    cost: 0.8,
    global: false,
    err_unit: "KNEE PCT",
};
#[derive(Clone)]
pub struct Iron {
    path: u32,
    p: [Part; 3],
    flux: f32,
    sv: Loop2,
    drive: f32,
    knee: f32,
    q: f32,
    hz: f32,
}
impl Iron {
    pub fn new(serial: u32, path: u32) -> Iron {
        Iron { path, p: [pt(PartKind::ResistorMetal, Grade::Standard, 1.0, serial, path, 1150), pt(PartKind::CapFilm, Grade::Standard, 1e-9, serial, path, 1151), pt(PartKind::ResistorMetal, Grade::Standard, 10e3, serial, path, 1152)], flux: 0.0, sv: Loop2::default(), drive: 1.0, knee: IRON_FLUX, q: 1.0, hz: IRON_HZ }
    }
}
impl BlockImpl for Iron {
    parts_impl!(3);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        self.drive = exp_map(k[0], 0.4, 3.0);
        self.knee = IRON_FLUX * (2.0 * k[2]).max(0.2) * ratio(&self.p[0], u, u.th.res);
        self.q = exp_map(1.0 - k[1], IRON_Q[0], IRON_Q[1]) * ratio(&self.p[2], u, u.th.res);
        self.hz = IRON_HZ / ratio(&self.p[1], u, u.th.res).sqrt();
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let dt = 1.0 / c.sr;
        let g = g_tpt(self.hz, c.sr);
        let damp = 1.0 / self.q;
        // the flux leaks away below a hertz or two (the primary has a resistance)
        let leak = 1.0 - (-TAU * 1.5 * dt).exp();
        for s in 0..n {
            let v = self.drive * i[0][s];
            self.flux = flush(self.flux + v * dt - self.flux * leak);
            let r = self.flux / self.knee;
            let im = r + r * r * r * r * r;
            let y = v - IRON_RS * 5.0 * im;
            let (lp, _, _) = self.sv.tick(y, g, damp);
            o[0][s] = (lp / self.drive.sqrt()).clamp(-RAIL_V, RAIL_V);
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        100.0 * (ratio(&self.p[0], u, u.th.res) - 1.0)
    }
    fn reset(&mut self) {
        (self.flux, self.sv) = (0.0, Loop2::default());
    }
}

// ---- MIX-DISCRETE: three inputs and a feedback input into one transistor stage that has little headroom ----
/// The stage's headroom, volts; the feedback's low-pass corner, hertz (the feedback is mostly bass).
pub const MIXD_HEADROOM_V: f32 = 12.0;
pub const MIXD_FB_HZ: f32 = 200.0;
pub static MIX_DISCRETE: Spec = Spec {
    kind: Kind::MixDiscrete,
    name: "MIX-DISCR",
    ins: &[jk("IN 1", Class::Audio, 0.0, Normal::None), jk("IN 2", Class::Audio, 0.0, Normal::None), jk("IN 3", Class::Audio, 0.0, Normal::None), jk("FEEDBK", Class::Audio, 0.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Level 1", 0.5), ("Level 2", 0.0), ("Level 3", 0.0), ("Feedback", 0.0)],
    parts: &["Q STAGE", "R BIAS", "R MIX"],
    cost: 0.5,
    global: false,
    err_unit: "BIAS MV",
};
#[derive(Clone)]
pub struct MixDiscrete {
    path: u32,
    p: [Part; 3],
    lv: [f32; 3],
    fb: f32,
    fb_lp: f32,
    bias: f32,
    gain: f32,
}
impl MixDiscrete {
    pub fn new(serial: u32, path: u32) -> MixDiscrete {
        MixDiscrete { path, p: [pt(PartKind::Bjt, Grade::Cheap, 1e-14, serial, path, 1160), pt(PartKind::ResistorCarbon, Grade::Cheap, 47e3, serial, path, 1161), pt(PartKind::ResistorCarbon, Grade::Standard, 22e3, serial, path, 1162)], lv: [0.5, 0.0, 0.0], fb: 0.0, fb_lp: 0.0, bias: 0.0, gain: 1.0 }
    }
    /// The stage's operating-point error, volts: the transistor's offset and what the bias resistor and the heat do
    /// to it.
    pub fn bias_v(&self, u: &Upd) -> f32 {
        let s = self.p[0].state(u.env, u.th.q1, 0.0);
        s.aux[0] * 10.0 + VBE_TEMPCO * (u.env.t_amb + u.th.q1 - 25.0 - RISE_CAL_K) * 3.0 + 0.5 * (ratio(&self.p[1], u, u.th.res) - 1.0)
    }
}
impl BlockImpl for MixDiscrete {
    parts_impl!(3);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        self.lv = [k[0], k[1], k[2]].map(|v| 1.6 * v.clamp(0.0, 1.0));
        self.fb = 2.0 * k[3].clamp(0.0, 1.0);
        self.bias = self.bias_v(u);
        self.gain = 1.0 / ratio(&self.p[2], u, u.th.res);
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let kf = k_of(1.0 / (TAU * MIXD_FB_HZ), c.sr);
        let h = MIXD_HEADROOM_V;
        for s in 0..n {
            self.fb_lp = flush(self.fb_lp + (i[3][s] - self.fb_lp) * kf);
            let u = self.gain * (self.lv[0] * i[0][s] + self.lv[1] * i[1][s] + self.lv[2] * i[2][s] + self.fb * self.fb_lp) + self.bias;
            // a stage with an operating point off the middle clips one way before the other
            let y = if u >= 0.0 { (h + self.bias.max(0.0)) * (u / (h + self.bias.max(0.0))).tanh() } else { -(h - self.bias.min(0.0)) * (-u / (h - self.bias.min(0.0))).tanh() };
            o[0][s] = (y - self.bias).clamp(-RAIL_V, RAIL_V);
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        1000.0 * self.bias_v(u)
    }
    fn reset(&mut self) {
        self.fb_lp = 0.0;
    }
}

// ---- SWING VCA: one transistor, with the envelope on its base and the audio riding on the envelope ----
/// The audio's size at the base for 1 V in, volts; the envelope's, per volt; the base voltage the transistor turns
/// on at; n times the thermal voltage at 25 C (the ideality of the junction is 1.5).
pub const SWING_AUDIO_V: f32 = 0.006;
pub const SWING_ENV_V: f32 = 0.045;
pub const SWING_ON_V: f32 = 0.4;
pub const SWING_N: f32 = 1.5;
pub static SWING_VCA: Spec = Spec {
    kind: Kind::SwingVca,
    name: "SWING VCA",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None), jk("ENV", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None), jk("RAW", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Level", 0.7), ("High-Pass", 0.3)],
    parts: &["Q GAIN", "R LOAD", "C HP"],
    cost: 0.4,
    global: false,
    err_unit: "DC PCT",
};
#[derive(Clone)]
pub struct SwingVca {
    path: u32,
    p: [Part; 3],
    nvt: f32,
    is: f32,
    level: f32,
    hp_hz: f32,
    hp_s: f32,
    rl: f32,
}
impl SwingVca {
    pub fn new(serial: u32, path: u32) -> SwingVca {
        SwingVca { path, p: [pt(PartKind::Bjt, Grade::Cheap, 1e-14, serial, path, 1170), pt(PartKind::ResistorCarbon, Grade::Cheap, 4.7e3, serial, path, 1171), pt(PartKind::CapFilm, Grade::Standard, 100e-9, serial, path, 1172)], nvt: 0.039, is: 1.0, level: 1.0, hp_hz: 50.0, hp_s: 0.0, rl: 1.0 }
    }
    /// What 1 V of audio gives at full envelope, as a fraction of the block's output (the load is set so the small
    /// signal gain at full envelope is 1 with a nominal unit).
    fn out_scale(&self) -> f32 {
        let e = (SWING_ENV_V * 10.0 - SWING_ON_V) / self.nvt;
        self.nvt / SWING_AUDIO_V / e.exp() / self.is * self.rl
    }
    /// The DC at full envelope over the audio's peak (5 V), per cent.
    pub fn dc_pct(&self) -> f32 {
        let e = (SWING_ENV_V * 10.0 - SWING_ON_V) / self.nvt;
        100.0 * self.out_scale() * self.is * e.exp() / 5.0
    }
}
impl BlockImpl for SwingVca {
    parts_impl!(3);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        let t = u.env.t_amb + u.th.q1;
        self.nvt = SWING_N * vt(t);
        let q = self.p[0].state(u.env, u.th.q1, 0.0);
        // the transistor's own threshold wanders with its saturation current (a part that is hot turns on early)
        self.is = (q.value / self.p[0].spec.nominal).max(0.05);
        self.rl = ratio(&self.p[1], u, u.th.res);
        self.level = 2.0 * k[0];
        self.hp_hz = exp_map(k[1], 10.0, 400.0) / ratio(&self.p[2], u, u.th.res);
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let kh = k_of(1.0 / (TAU * self.hp_hz), c.sr);
        let scale = self.out_scale();
        for s in 0..n {
            let vb = SWING_ENV_V * i[1][s].clamp(0.0, 10.0) + SWING_AUDIO_V * i[0][s] - SWING_ON_V;
            let ic = self.is * (vb / self.nvt).min(12.0).exp();
            let raw = scale * ic;
            self.hp_s = flush(self.hp_s + (raw - self.hp_s) * kh);
            o[0][s] = (self.level * (raw - self.hp_s)).clamp(-RAIL_V, RAIL_V);
            o[1][s] = raw.clamp(-RAIL_V, RAIL_V);
        }
    }
    fn metric(&self, _u: &Upd, _k: &[f32; MAXK]) -> f32 {
        self.dc_pct()
    }
    fn reset(&mut self) {
        self.hp_s = 0.0;
    }
}

// ---- FET LIMIT: a field-effect transistor as the variable resistor in a limiter with a very fast detector ----
/// The detector's threshold (peak volts at the sidechain after INPUT), the attack and release at the two ends of
/// their knobs (seconds), the ratios at the ends of RATIO, the gain-reduction output's volts per dB.
pub const FETL_THRESH_V: f32 = 0.5;
pub const FETL_ATTACK_S: [f32; 2] = [20e-6, 800e-6];
pub const FETL_RELEASE_S: [f32; 2] = [0.05, 1.1];
pub const FETL_RATIO: [f32; 2] = [2.0, 40.0];
pub const FETL_V_PER_DB: f32 = 0.25;
pub static FET_LIMIT: Spec = Spec {
    kind: Kind::FetLimit,
    name: "FET LIMIT",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None), jk("SIDECH", Class::Audio, f32::NAN, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None), jk("GR", Class::Cv, 0.0, Normal::None)],
    knobs: &[("Input", 0.5), ("Attack", 0.1), ("Release", 0.3), ("Ratio", 0.78)],
    parts: &["FET", "BIAS TRIM", "DETECT C"],
    cost: 0.9,
    global: true,
    err_unit: "2ND HARM PCT",
};
#[derive(Clone)]
pub struct FetLimit {
    path: u32,
    p: [Part; 3],
    lvl: f32,
    gr_db: f32,
    gin: f32,
    att: f32,
    rel: f32,
    ratio: f32,
    d2: f32,
}
impl FetLimit {
    pub fn new(serial: u32, path: u32) -> FetLimit {
        FetLimit { path, p: [pt(PartKind::Jfet, Grade::Cheap, 1.0, serial, path, 1180), pt(PartKind::Pot, Grade::Cheap, 10e3, serial, path, 1181), pt(PartKind::CapFilm, Grade::Standard, 1e-6, serial, path, 1182)], lvl: 0.0, gr_db: 0.0, gin: 1.0, att: 1e-4, rel: 0.2, ratio: 20.0, d2: 0.01 }
    }
    pub fn knob_ratio(k: f32) -> f32 {
        exp_map(k, FETL_RATIO[0], FETL_RATIO[1])
    }
    /// The second-harmonic share the channel adds per dB of gain reduction (the bias trim's offset and its wear).
    pub fn second(&self, u: &Upd) -> f32 {
        0.002 + 0.01 * (ratio(&self.p[1], u, 0.0) - 1.0).abs() + 0.004 * self.p[1].wear_eff(u.env.age) + 0.01 * (ratio(&self.p[0], u, u.th.q1) - 1.0).abs()
    }
}
impl BlockImpl for FetLimit {
    parts_impl!(3);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        self.gin = exp_map(k[0], 0.25, 8.0);
        self.att = exp_map(k[1], FETL_ATTACK_S[0], FETL_ATTACK_S[1]);
        self.rel = exp_map(k[2], FETL_RELEASE_S[0], FETL_RELEASE_S[1]) * ratio(&self.p[2], u, u.th.res);
        self.ratio = FetLimit::knob_ratio(k[3]);
        self.d2 = self.second(u);
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let (ka, kr) = (k_of(self.att, c.sr), k_of(self.rel, c.sr));
        for s in 0..n {
            let det = (i[1][s] * self.gin).abs();
            self.lvl = flush(self.lvl + (det - self.lvl) * if det > self.lvl { ka } else { kr });
            let over_db = 20.0 * (self.lvl.max(1e-6) / FETL_THRESH_V).log10();
            let want = (over_db * (1.0 - 1.0 / self.ratio)).max(0.0);
            self.gr_db = want;
            let g = 10f32.powf(-want / 20.0);
            let x = i[0][s] * self.gin * g;
            // the channel's resistance follows the signal across it: the more it is turned down, the more second
            // harmonic
            let y = x + self.d2 * want * x * x * 0.5;
            o[0][s] = y.clamp(-RAIL_V, RAIL_V);
            o[1][s] = (FETL_V_PER_DB * want).min(10.0);
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        100.0 * self.second(u)
    }
    fn reset(&mut self) {
        (self.lvl, self.gr_db) = (0.0, 0.0);
    }
}
