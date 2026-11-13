//! Catalogue blocks 31 to 37, the second tier's sources and drum voices (NOISE-LFSR, CHAOS REG, PHASE LOCK, KICK-VCO,
//! TOM-T, COWBELL-2, SWEEP DRUM). Original designs after textbook topologies; no circuit is a copy of a named
//! instrument.
use super::blocks::*;
use super::blocks5::{drift, flush, k_of, parts_impl, ratio, Trig};
use super::model::noise::Hiss;
use super::model::{Grade, Part, PartKind};
use std::f32::consts::{PI, TAU};

// ---- NOISE-LFSR: a shift register with XOR feedback, clocked at tens of kilohertz ----
/// The clock at the two ends of the RATE knob, hertz, and the register lengths the LENGTH knob picks (stages).
pub const LFSR_HZ: [f32; 2] = [5_000.0, 200_000.0];
pub const LFSR_STAGES: [usize; 2] = [4, 18];
/// The feedback taps (1 is the first stage) that give a maximal-length sequence for 4 to 18 stages.
pub fn lfsr_taps(n: usize) -> &'static [u32] {
    match n {
        4 => &[4, 3],
        5 => &[5, 3],
        6 => &[6, 5],
        7 => &[7, 6],
        8 => &[8, 6, 5, 4],
        9 => &[9, 5],
        10 => &[10, 7],
        11 => &[11, 9],
        12 => &[12, 11, 10, 4],
        13 => &[13, 12, 11, 8],
        14 => &[14, 13, 12, 2],
        15 => &[15, 14],
        16 => &[16, 15, 13, 4],
        17 => &[17, 14],
        _ => &[18, 11],
    }
}
pub static NOISE_LFSR: Spec = Spec {
    kind: Kind::NoiseLfsr,
    name: "NOISE-LFSR",
    ins: &[jk("CLOCK", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("NOISE", Class::Audio, 0.0, Normal::None), jk("RAND", Class::Gate, 0.0, Normal::None)],
    knobs: &[("Clock Rate", 0.7516), ("Length", 1.0)],
    parts: &["CLOCK C", "CLOCK R"],
    cost: 0.4,
    global: false,
    err_unit: "CLOCK PCT",
};
#[derive(Clone)]
pub struct NoiseLfsr {
    path: u32,
    p: [Part; 2],
    state: u32,
    n: usize,
    mask: u32,
    len_mask: u32,
    ph: f32,
    hz: f32,
}
impl NoiseLfsr {
    pub fn new(serial: u32, path: u32) -> NoiseLfsr {
        NoiseLfsr { path, p: [pt(PartKind::CapFilm, Grade::Standard, 1e-9, serial, path, 900), pt(PartKind::ResistorCarbon, Grade::Cheap, 10e3, serial, path, 901)], state: 1, n: 18, mask: 0, len_mask: 0, ph: 0.0, hz: 80e3 }
    }
    pub fn knob_hz(k: f32) -> f32 {
        exp_map(k, LFSR_HZ[0], LFSR_HZ[1])
    }
    pub fn knob_stages(k: f32) -> usize {
        LFSR_STAGES[0] + (k.clamp(0.0, 1.0) * (LFSR_STAGES[1] - LFSR_STAGES[0]) as f32).round() as usize
    }
    /// The clock over what the knob asks for: the RC has drifted since the unit was set up.
    pub fn rate_mult(&self, u: &Upd) -> f32 {
        1.0 / (drift(&self.p[0], u, u.th.res) * drift(&self.p[1], u, u.th.res))
    }
}
impl BlockImpl for NoiseLfsr {
    parts_impl!(2);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        self.hz = NoiseLfsr::knob_hz(k[0]) * self.rate_mult(u);
        let n = NoiseLfsr::knob_stages(k[1]);
        if n != self.n || self.mask == 0 {
            self.n = n;
            self.mask = lfsr_taps(n).iter().fold(0, |m, t| m | 1 << (t - 1));
            self.len_mask = ((1u64 << n) - 1) as u32;
            self.state = (self.state & self.len_mask).max(1);
        }
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        for s in 0..n {
            self.ph += self.hz * i[0][s].clamp(-4.0, 4.0).exp2() / c.sr;
            while self.ph >= 1.0 {
                self.ph -= 1.0;
                let fb = (self.state & self.mask).count_ones() & 1;
                self.state = ((self.state << 1) | fb) & self.len_mask;
            }
            let bit = self.state & 1 == 1;
            o[0][s] = if bit { 4.0 } else { -4.0 };
            o[1][s] = if bit { 10.0 } else { 0.0 };
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        100.0 * (self.rate_mult(u) - 1.0).abs()
    }
    fn reset(&mut self) {
        self.state = 1;
        self.ph = 0.0;
    }
}

// ---- CHAOS REG: two oscillators, one clocks a 3-bit shift register that samples the other; the register's bits make
// a stepped voltage that goes back into both pitches ----
/// The oscillators' range, hertz; the most the stepped voltage moves a pitch (octaves) at full CHAOS; the stepped
/// voltage of one least bit, volts.
pub const CHAOS_HZ: [f32; 2] = [0.2, 3200.0];
pub const CHAOS_OCT: f32 = 1.5;
pub const CHAOS_LSB_V: f32 = 0.6;
pub static CHAOS_REG: Spec = Spec {
    kind: Kind::ChaosReg,
    name: "CHAOS REG",
    ins: &[jk("FREQ A", Class::Cv, 0.0, Normal::None), jk("FREQ B", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("OSC A", Class::Audio, 0.0, Normal::None), jk("OSC B", Class::Audio, 0.0, Normal::None), jk("STEP", Class::Cv, 0.0, Normal::None)],
    knobs: &[("Freq A", 0.62), ("Freq B", 0.37), ("Chaos", 0.0)],
    parts: &["DAC R 1", "DAC R 2", "DAC R 4", "A TIMING C", "B TIMING C"],
    cost: 0.6,
    global: false,
    err_unit: "DAC LSB PCT",
};
#[derive(Clone)]
pub struct ChaosReg {
    path: u32,
    p: [Part; 5],
    ph: [f32; 2],
    bits: u32,
    b_prev: bool,
    levels: [f32; 8],
    fa: f32,
    fb: f32,
    chaos: f32,
    ca: f32,
    cb: f32,
}
impl ChaosReg {
    pub fn new(serial: u32, path: u32) -> ChaosReg {
        let r = |v: f32, k: u32| pt(PartKind::ResistorCarbon, Grade::Cheap, v, serial, path, 910 + k);
        let c = |k: u32| pt(PartKind::CapFilm, Grade::Standard, 100e-9, serial, path, 910 + k);
        ChaosReg { path, p: [r(400e3, 0), r(200e3, 1), r(100e3, 2), c(3), c(4)], ph: [0.0, 0.3], bits: 0, b_prev: false, levels: [0.0; 8], fa: 100.0, fb: 7.0, chaos: 0.0, ca: 1.0, cb: 1.0 }
    }
    /// The eight voltages of the register's DAC with this unit's resistors (the weights are 1, 2 and 4 over their own
    /// resistors: a 0.5 % change in one resistor moves its weight by 0.5 %).
    pub fn levels(&self, u: &Upd) -> [f32; 8] {
        let w = [1.0 / ratio(&self.p[0], u, 0.0), 2.0 / ratio(&self.p[1], u, 0.0), 4.0 / ratio(&self.p[2], u, 0.0)];
        std::array::from_fn(|c| CHAOS_LSB_V * ((c & 1) as f32 * w[0] + ((c >> 1) & 1) as f32 * w[1] + ((c >> 2) & 1) as f32 * w[2]))
    }
    pub fn knob_hz(k: f32) -> f32 {
        exp_map(k, CHAOS_HZ[0], CHAOS_HZ[1])
    }
}
impl BlockImpl for ChaosReg {
    parts_impl!(5);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        self.levels = self.levels(u);
        self.fa = ChaosReg::knob_hz(k[0]) / drift(&self.p[3], u, u.th.res);
        self.fb = ChaosReg::knob_hz(k[1]) / drift(&self.p[4], u, u.th.res);
        self.chaos = k[2].clamp(0.0, 1.0);
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        for s in 0..n {
            let v = self.levels[self.bits as usize];
            // the stepped voltage lifts A and drops B
            let fb = self.chaos * CHAOS_OCT * (v / (7.0 * CHAOS_LSB_V) - 0.5) * 2.0;
            self.ph[0] += self.fa * (i[0][s].clamp(-5.0, 5.0) + fb).exp2() / c.sr;
            self.ph[1] += self.fb * (i[1][s].clamp(-5.0, 5.0) - fb).exp2() / c.sr;
            self.ph[0] -= self.ph[0].floor();
            self.ph[1] -= self.ph[1].floor();
            let (a, b) = (self.ph[0] < 0.5, self.ph[1] < 0.5);
            if b && !self.b_prev {
                // with CHAOS up the register's oldest bit is XORed into what it takes in (the loop switch)
                let fed = if self.chaos > 0.05 { (self.bits >> 2) & 1 } else { 0 };
                self.bits = ((self.bits << 1) | (a as u32 ^ fed)) & 7;
            }
            self.b_prev = b;
            o[0][s] = if a { 4.0 } else { -4.0 };
            o[1][s] = if b { 4.0 } else { -4.0 };
            o[2][s] = v;
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        // the worst weight against its binary value, percent
        let l = self.levels(u);
        100.0 * [(l[1] / CHAOS_LSB_V - 1.0).abs(), (l[2] / CHAOS_LSB_V / 2.0 - 1.0).abs(), (l[4] / CHAOS_LSB_V / 4.0 - 1.0).abs()].into_iter().fold(0.0, f32::max)
    }
    fn reset(&mut self) {
        (self.ph, self.bits, self.b_prev) = ([0.0, 0.3], 0, false);
    }
}

// ---- PHASE LOCK: a phase-frequency detector, a loop filter and a square-wave oscillator; dividers on both sides
// make the output M/D times the input ----
/// The oscillator's lowest frequency and its span in octaves (control volts). LOOP SPEED sets the loop's gain per
/// comparison cycle at its two ends: the integral path (G) and the proportional path (B), the larger the faster.
/// A loop with G over B is unstable, so both rise together. Far from lock the integral path is boosted by up to
/// `PLL_BOOST` times at full speed (the usual acquisition aid). Assumed values, tuned on the model.
pub const PLL_F0: f32 = 40.0;
pub const PLL_SPAN_V: f32 = 9.0;
pub const PLL_G: [f32; 2] = [0.002, 0.5];
pub const PLL_B: [f32; 2] = [0.03, 1.3];
pub const PLL_BOOST: f32 = 20.0;
/// The control voltage the loop starts from (about 450 Hz: the middle of the 100 to 2000 Hz it is meant for).
pub const PLL_START_V: f32 = 3.5;
pub static PHASE_LOCK: Spec = Spec {
    kind: Kind::PhaseLock,
    name: "PHASE LOCK",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None), jk("LOOP CV", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("SQR", Class::Audio, 0.0, Normal::None), jk("LOCK", Class::Gate, 0.0, Normal::None), jk("ERR", Class::Cv, 0.0, Normal::None)],
    knobs: &[("Multiply", 0.0), ("Divide", 0.0), ("Loop Speed", 1.0)],
    parts: &["LOOP C", "R RANGE", "COMPARATOR"],
    cost: 0.9,
    global: false,
    err_unit: "LEAK MV/S",
};
#[derive(Clone)]
pub struct PhaseLock {
    path: u32,
    p: [Part; 3],
    vint: f32,
    vph: f32,
    ref_hi: bool,
    cnt_ref: u32,
    cnt_vco: u32,
    pfd: i32,
    acc: u32,
    acc_s: i32,
    since: u32,
    fcmp: f32,
    frac: f32,
    serr: f32,
    good: u32,
    quiet: u32,
    mul: u32,
    div: u32,
    speed: f32,
    range: f32,
    leak: f32,
    thr: f32,
    err_out: f32,
}
impl PhaseLock {
    pub fn new(serial: u32, path: u32) -> PhaseLock {
        PhaseLock { path, p: [pt(PartKind::CapElectro, Grade::Cheap, 1e-6, serial, path, 920), pt(PartKind::ResistorMetal, Grade::Standard, 100e3, serial, path, 921), pt(PartKind::OpAmp, Grade::Standard, 4e6, serial, path, 922)], vint: PLL_START_V, vph: 0.0, ref_hi: false, cnt_ref: 0, cnt_vco: 0, pfd: 0, acc: 0, acc_s: 0, since: 0, fcmp: 400.0, frac: 1.0, serr: 0.0, good: 0, quiet: 0, mul: 1, div: 1, speed: 1.0, range: 1.0, leak: 0.0, thr: 0.05, err_out: 0.0 }
    }
    pub fn knob_div(k: f32) -> u32 {
        1 + (k.clamp(0.0, 1.0) * 7.0).round() as u32
    }
    /// (integral gain per comparison cycle, proportional gain per comparison cycle) at this LOOP SPEED.
    pub fn gains(k: f32) -> (f32, f32) {
        (exp_map(k, PLL_G[0], PLL_G[1]), exp_map(k, PLL_B[0], PLL_B[1]))
    }
    /// How fast the loop capacitor's leakage pulls the control voltage down, volts per second.
    pub fn leak_vps(&self, u: &Upd) -> f32 {
        let s = self.p[0].state(u.env, 0.0, 5.0);
        s.aux[1] / s.value.max(1e-12)
    }
}
impl BlockImpl for PhaseLock {
    parts_impl!(3);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        self.mul = PhaseLock::knob_div(k[0]);
        self.div = PhaseLock::knob_div(k[1]);
        self.speed = k[2].clamp(0.0, 1.0);
        self.range = 1.0 / ratio(&self.p[1], u, 0.0);
        self.leak = self.leak_vps(u);
        // the comparator's offset moves the input's switching point
        self.thr = 0.05 + self.p[2].state(u.env, u.th.q1, 0.0).aux[0];
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let dt = 1.0 / c.sr;
        let (g, b) = PhaseLock::gains(self.speed);
        let kerr = k_of(0.003, c.sr);
        let boost = PLL_BOOST * self.speed * self.speed;
        for s in 0..n {
            let x = i[0][s];
            let mut ref_edge = false;
            if !self.ref_hi && x > self.thr + 0.05 {
                self.ref_hi = true;
                self.cnt_ref += 1;
                if self.cnt_ref >= self.div {
                    self.cnt_ref = 0;
                    ref_edge = true;
                }
            } else if self.ref_hi && x < self.thr - 0.05 {
                self.ref_hi = false;
            }
            let loop_cv = i[1][s].clamp(-2.0, 2.0);
            let ki = g * self.fcmp / std::f32::consts::LN_2 * (1.0 + boost * self.frac) * loop_cv.exp2();
            let kp = b / std::f32::consts::LN_2;
            let vc = (self.vint + kp * self.pfd as f32).clamp(0.0, PLL_SPAN_V);
            let f = PLL_F0 * self.range * vc.exp2();
            self.vph += f * dt;
            let mut vco_edge = false;
            if self.vph >= 1.0 {
                self.vph -= 1.0;
                self.cnt_vco += 1;
                if self.cnt_vco >= self.mul {
                    self.cnt_vco = 0;
                    vco_edge = true;
                }
            }
            if ref_edge && self.pfd < 1 {
                self.pfd += 1;
            }
            if vco_edge && self.pfd > -1 {
                self.pfd -= 1;
            }
            self.since += 1;
            self.acc += self.pfd.unsigned_abs();
            self.acc_s += self.pfd;
            if ref_edge {
                if self.since > 2 {
                    self.fcmp = (c.sr / self.since as f32).clamp(5.0, 24000.0);
                    self.frac = self.acc as f32 / self.since as f32;
                    self.serr = self.acc_s as f32 / self.since as f32;
                    if self.frac < 0.15 {
                        self.good += 1;
                    } else if self.frac > 0.35 {
                        self.good = 0;
                    }
                }
                (self.acc, self.acc_s, self.since, self.quiet) = (0, 0, 0, 0);
            } else {
                self.quiet += 1;
                if self.quiet as f32 > 0.15 * c.sr {
                    self.good = 0;
                    self.frac = 1.0;
                }
            }
            self.vint += (ki * self.pfd as f32 - self.leak) * dt;
            self.vint = self.vint.clamp(-0.5, PLL_SPAN_V + 0.5);
            self.err_out += kerr * (5.0 * self.serr - self.err_out);
            let at_limit = vc <= 0.0 || vc >= PLL_SPAN_V;
            o[0][s] = if self.vph < 0.5 { 4.0 } else { -4.0 };
            o[1][s] = if self.good >= 3 && !at_limit { 10.0 } else { 0.0 };
            o[2][s] = self.err_out;
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        1000.0 * self.leak_vps(u)
    }
    fn reset(&mut self) {
        (self.vint, self.vph, self.ref_hi, self.cnt_ref, self.cnt_vco, self.pfd, self.acc, self.acc_s, self.since, self.frac, self.serr, self.good, self.quiet, self.err_out) = (PLL_START_V, 0.0, false, 0, 0, 0, 0, 0, 0, 1.0, 0.0, 0, 0, 0.0);
    }
}

/// How loud a hit is for the volts on ACCENT: a quarter with none, full with 10 V.
#[inline]
fn acc(v: f32) -> f32 {
    0.25 + 0.075 * v.clamp(0.0, 10.0)
}
const RAIL_V: f32 = 13.5;

// ---- KICK-VCO: a sine oscillator whose pitch is swept by an envelope, shaped by a diode pair, and a separate click ----
/// The settled pitch at the two ends of TUNE, hertz; how far above it the sweep starts (a multiple) at the ends of
/// SWEEP; the sweep's time constant at the ends of SWEEP, seconds. The shaper's gain with matched diodes.
pub const KICKV_HZ: [f32; 2] = [30.0, 120.0];
pub const KICKV_RATIO: [f32; 2] = [1.0, 9.0];
pub const KICKV_TAU_S: [f32; 2] = [0.008, 0.028];
pub const KICKV_DRIVE: f32 = 0.8;
pub static KICK_VCO: Spec = Spec {
    kind: Kind::KickVco,
    name: "KICK-VCO",
    ins: &[jk("TRIG", Class::Gate, 0.0, Normal::Gate), jk("ACCENT", Class::Cv, 5.0, Normal::None), jk("PITCH", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Tune", 0.5), ("Sweep", 0.5), ("Attack", 0.3), ("Decay", 0.5)],
    parts: &["SWEEP C", "SHAPER D1", "SHAPER D2", "DECAY C"],
    cost: 1.2,
    global: true,
    err_unit: "SHAPER MV",
};
#[derive(Clone)]
pub struct KickVco {
    path: u32,
    p: [Part; 4],
    trig: Trig,
    hiss: Hiss,
    ph: f32,
    pe: f32,
    ae: f32,
    ce: f32,
    amp: f32,
    drive_hot: f32,
    f0: f32,
    ratio: f32,
    tau_p: f32,
    tau_a: f32,
    click: f32,
    a: f32,
    bias: f32,
}
impl KickVco {
    pub fn new(serial: u32, path: u32) -> KickVco {
        let d = |k: u32| pt(PartKind::Diode, Grade::Cheap, 0.6, serial, path, 930 + k);
        KickVco { path, p: [pt(PartKind::CapElectro, Grade::Cheap, 1e-6, serial, path, 930), d(1), d(2), pt(PartKind::CapFilm, Grade::Standard, 1e-6, serial, path, 933)], trig: Trig::default(), hiss: Hiss::new(serial ^ path ^ 0x41C4), ph: 0.0, pe: 0.0, ae: 0.0, ce: 0.0, amp: 0.0, drive_hot: 1.0, f0: 55.0, ratio: 5.0, tau_p: 0.018, tau_a: 0.13, click: 1.2, a: KICKV_DRIVE, bias: 0.0 }
    }
    /// (shaper gain, shaper bias): the pair's mean Vf sets how hard it clips, the difference leans the wave to one side.
    pub fn shaper(&self, u: &Upd) -> (f32, f32) {
        let (v1, v2) = (self.p[1].state(u.env, u.th.q1, 0.0).value, self.p[2].state(u.env, u.th.q2, 0.0).value);
        (KICKV_DRIVE * 0.6 / (0.5 * (v1 + v2)), (v1 - v2) / 0.2)
    }
}
impl BlockImpl for KickVco {
    parts_impl!(4);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        self.f0 = exp_map(k[0], KICKV_HZ[0], KICKV_HZ[1]);
        self.ratio = KICKV_RATIO[0] + (KICKV_RATIO[1] - KICKV_RATIO[0]) * k[1];
        // an electrolytic that has lost capacitance lets the sweep go sooner
        self.tau_p = (KICKV_TAU_S[0] + (KICKV_TAU_S[1] - KICKV_TAU_S[0]) * k[1]) * drift(&self.p[0], u, u.th.res);
        self.tau_a = exp_map(k[3], 0.03, 0.6) * ratio(&self.p[3], u, 0.0);
        self.click = 8.0 * k[2];
        (self.a, self.bias) = self.shaper(u);
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let (kp, ka, kc) = ((-1.0 / (self.tau_p * c.sr)).exp(), (-1.0 / (self.tau_a * c.sr)).exp(), (-1.0 / (0.002 * c.sr)).exp());
        let norm = 1.0 / (self.a).tanh();
        for s in 0..n {
            if self.trig.rose(i[0][s]) {
                self.ph = 0.0;
                self.pe = 1.0;
                self.ae = 1.0;
                self.ce = 1.0;
                self.amp = acc(i[1][s]);
                self.drive_hot = 1.0 + 0.3 * (self.amp - 0.625).max(0.0) / 0.375;
            }
            let f = self.f0 * i[2][s].clamp(-4.0, 4.0).exp2() * (1.0 + (self.ratio - 1.0) * self.pe);
            self.ph += f / c.sr;
            self.ph -= self.ph.floor();
            let x = (TAU * self.ph).sin();
            let y = ((self.a * self.drive_hot * x + self.bias).tanh() - self.bias.tanh()) * norm;
            self.pe = flush(self.pe * kp);
            self.ae = flush(self.ae * ka);
            self.ce = flush(self.ce * kc);
            o[0][s] = (5.0 * self.amp * (y * self.ae + self.click / 5.0 * self.ce * self.hiss.uni())).clamp(-RAIL_V, RAIL_V);
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        1000.0 * (self.p[1].state(u.env, u.th.q1, 0.0).value - self.p[2].state(u.env, u.th.q2, 0.0).value).abs()
    }
    fn reset(&mut self) {
        (self.trig, self.ph, self.pe, self.ae, self.ce) = (Trig::default(), 0.0, 0.0, 0.0, 0.0);
    }
}

// ---- TOM-T: a pinged resonator with a small droop in pitch, and a little noise for the skin ----
/// The pitch at the two ends of TUNE, hertz; the droop (the start's excess over the settled pitch); the droop's time
/// constant as a share of the decay.
pub const TOM_HZ: [f32; 2] = [80.0, 400.0];
pub const TOM_DROOP: f32 = 0.06;
pub const TOM_DROOP_TAU: f32 = 0.35;
pub static TOM_T: Spec = Spec {
    kind: Kind::TomT,
    name: "TOM-T",
    ins: &[jk("TRIG", Class::Gate, 0.0, Normal::Gate), jk("ACCENT", Class::Cv, 5.0, Normal::None), jk("PITCH", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Tune", 0.5), ("Decay", 0.5), ("Skin", 0.2)],
    parts: &["RES C1", "RES C2", "SKIN C"],
    cost: 0.5,
    global: true,
    err_unit: "CENTS",
};
#[derive(Clone)]
pub struct TomT {
    path: u32,
    p: [Part; 3],
    trig: Trig,
    hiss: Hiss,
    ph: f32,
    pe: f32,
    ae: f32,
    ne: f32,
    att: f32,
    amp: f32,
    hp: f32,
    f0: f32,
    tau_a: f32,
    skin: f32,
    hp_hz: f32,
}
impl TomT {
    pub fn new(serial: u32, path: u32) -> TomT {
        let c = |k: u32| pt(PartKind::CapFilm, Grade::Standard, 47e-9, serial, path, 940 + k);
        TomT { path, p: [c(0), c(1), c(2)], trig: Trig::default(), hiss: Hiss::new(serial ^ path ^ 0x70A7), ph: 0.0, pe: 0.0, ae: 0.0, ne: 0.0, att: 0.0, amp: 0.0, hp: 0.0, f0: 160.0, tau_a: 0.28, skin: 0.0, hp_hz: 900.0 }
    }
    /// The tuning scatter of this unit's two resonator capacitors against the design's, as a multiple.
    pub fn scatter(&self, u: &Upd) -> f32 {
        1.0 / (ratio(&self.p[0], u, 0.0) * ratio(&self.p[1], u, 0.0)).sqrt()
    }
}
impl BlockImpl for TomT {
    parts_impl!(3);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        self.f0 = exp_map(k[0], TOM_HZ[0], TOM_HZ[1]) * self.scatter(u);
        self.tau_a = exp_map(k[1], 0.08, 1.0);
        self.skin = 3.0 * k[2];
        self.hp_hz = 900.0 / ratio(&self.p[2], u, 0.0);
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let (ka, kd, kn) = ((-1.0 / (self.tau_a * c.sr)).exp(), (-1.0 / (TOM_DROOP_TAU * self.tau_a * c.sr)).exp(), (-1.0 / (0.03 * c.sr)).exp());
        let (katt, khp) = (k_of(0.0004, c.sr), k_of(1.0 / (TAU * self.hp_hz), c.sr));
        let f0 = self.f0 * i[2][n - 1].clamp(-4.0, 4.0).exp2();
        for s in 0..n {
            if self.trig.rose(i[0][s]) {
                self.pe = 1.0;
                self.ae = 1.0;
                self.ne = 1.0;
                self.amp = acc(i[1][s]);
            }
            self.ph += f0 * (1.0 + TOM_DROOP * self.pe) / c.sr;
            self.ph -= self.ph.floor();
            self.pe = flush(self.pe * kd);
            self.ae = flush(self.ae * ka);
            self.ne = flush(self.ne * kn);
            self.att = flush(self.att + (1.0 - self.att) * katt);
            if self.ae == 0.0 {
                self.att = 0.0;
            }
            let noise = self.hiss.uni() * self.ne;
            self.hp = flush(self.hp + (noise - self.hp) * khp);
            o[0][s] = (5.0 * self.amp * ((TAU * self.ph).sin() * self.ae * self.att + self.skin * 0.3 * (noise - self.hp))).clamp(-RAIL_V, RAIL_V);
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        1200.0 * self.scatter(u).log2()
    }
    fn reset(&mut self) {
        (self.trig, self.ph, self.pe, self.ae, self.ne, self.att, self.hp) = (Trig::default(), 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    }
}

// ---- COWBELL-2: two detuned squares through a band-pass, with a two-stage envelope ----
/// The lower oscillator at TUNE in the middle, hertz; the interval between the two at INTERVAL in the middle; the
/// envelope's fast segment (time constant, share) and the band-pass (centre, Q).
pub const BELL_HZ: f32 = 540.0;
pub const BELL_INTERVAL: f32 = 800.0 / 540.0;
pub const BELL_FAST: (f32, f32) = (0.006, 0.6);
pub const BELL_BP: (f32, f32) = (1000.0, 1.8);
pub static COWBELL_2: Spec = Spec {
    kind: Kind::Cowbell2,
    name: "COWBELL-2",
    ins: &[jk("TRIG", Class::Gate, 0.0, Normal::Gate), jk("ACCENT", Class::Cv, 5.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Tune", 0.5), ("Interval", 0.5), ("Decay", 0.5)],
    parts: &["OSC R 1", "OSC R 2", "OSC C", "BAND C"],
    cost: 0.8,
    global: true,
    err_unit: "INTERVAL CENTS",
};
#[derive(Clone)]
pub struct Cowbell2 {
    path: u32,
    p: [Part; 4],
    trig: Trig,
    ph: [f32; 2],
    sv: super::blocks5::Loop2,
    e1: f32,
    e2: f32,
    amp: f32,
    hz: [f32; 2],
    tau2: f32,
    bp_hz: f32,
}
impl Cowbell2 {
    pub fn new(serial: u32, path: u32) -> Cowbell2 {
        let r = |k: u32| pt(PartKind::ResistorCarbon, Grade::Cheap, 47e3, serial, path, 950 + k);
        Cowbell2 { path, p: [r(0), r(1), pt(PartKind::CapFilm, Grade::Standard, 10e-9, serial, path, 952), pt(PartKind::CapFilm, Grade::Standard, 4.7e-9, serial, path, 953)], trig: Trig::default(), ph: [0.0; 2], sv: Default::default(), e1: 0.0, e2: 0.0, amp: 0.0, hz: [BELL_HZ, 800.0], tau2: 0.27, bp_hz: BELL_BP.0 }
    }
    /// The two oscillators' pitches for these knobs with this unit's parts, hertz.
    pub fn pitches(&self, u: &Upd, k: &[f32; MAXK]) -> [f32; 2] {
        let f1 = BELL_HZ * (2.0 * (k[0] - 0.5)).exp2();
        let f2 = f1 * BELL_INTERVAL * (0.5 * (k[1] - 0.5)).exp2();
        let c = ratio(&self.p[2], u, 0.0);
        [f1 / (ratio(&self.p[0], u, 0.0) * c), f2 / (ratio(&self.p[1], u, 0.0) * c)]
    }
}
#[inline]
fn blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let x = t / dt;
        2.0 * x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + 2.0 * x + 1.0
    } else {
        0.0
    }
}
impl BlockImpl for Cowbell2 {
    parts_impl!(4);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        self.hz = self.pitches(u, k);
        self.tau2 = exp_map(k[2], 0.1, 0.7);
        self.bp_hz = BELL_BP.0 / ratio(&self.p[3], u, 0.0);
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let (k1, k2) = ((-1.0 / (BELL_FAST.0 * c.sr)).exp(), (-1.0 / (self.tau2 * c.sr)).exp());
        let g = (PI * self.bp_hz.min(0.2 * c.sr) / c.sr).tan();
        let damp = 1.0 / BELL_BP.1;
        for s in 0..n {
            if self.trig.rose(i[0][s]) {
                self.e1 = 1.0;
                self.e2 = 1.0;
                self.amp = acc(i[1][s]);
            }
            let mut sq = 0.0;
            for j in 0..2 {
                let dt = self.hz[j] / c.sr;
                self.ph[j] += dt;
                self.ph[j] -= self.ph[j].floor();
                let t = self.ph[j];
                sq += if t < 0.5 { 1.0 } else { -1.0 } + blep(t, dt) - blep((t + 0.5).fract(), dt);
            }
            let (_, bp, _) = self.sv.tick(0.5 * sq, g, damp);
            self.e1 = flush(self.e1 * k1);
            self.e2 = flush(self.e2 * k2);
            let env = BELL_FAST.1 * self.e1 + (1.0 - BELL_FAST.1) * self.e2;
            o[0][s] = (5.0 * self.amp * env * bp * damp * 1.6).clamp(-RAIL_V, RAIL_V);
        }
    }
    fn metric(&self, u: &Upd, k: &[f32; MAXK]) -> f32 {
        // the interval against what the knob asks for, cents
        let f = self.pitches(u, k);
        let ideal = BELL_INTERVAL * (0.5 * (k[1] - 0.5)).exp2();
        1200.0 * (f[1] / f[0] / ideal).log2()
    }
    fn reset(&mut self) {
        (self.trig, self.ph, self.sv, self.e1, self.e2) = (Trig::default(), [0.0; 2], Default::default(), 0.0, 0.0);
    }
}

// ---- SWEEP DRUM: one oscillator swept by an envelope, up or down, with noise ----
/// The pitch at the two ends of TUNE, hertz; the sweep at the ends of SWEEP, octaves; the decay at the ends of DECAY,
/// seconds; the sweep's time constant as a share of the decay.
pub const SWEEPD_HZ: [f32; 2] = [40.0, 800.0];
pub const SWEEPD_OCT: f32 = 3.0;
pub const SWEEPD_DECAY_S: [f32; 2] = [0.02, 2.0];
pub const SWEEPD_TAU: f32 = 0.3;
pub static SWEEP_DRUM: Spec = Spec {
    kind: Kind::SweepDrum,
    name: "SWEEP DRUM",
    ins: &[jk("TRIG", Class::Gate, 0.0, Normal::Gate), jk("PITCH", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Tune", 0.4), ("Sweep", 0.7), ("Decay", 0.5), ("Noise", 0.0)],
    parts: &["SWEEP C", "PAD TRIMMER", "VCO R"],
    cost: 0.6,
    global: true,
    err_unit: "PAD GAIN PCT",
};
#[derive(Clone)]
pub struct SweepDrum {
    path: u32,
    p: [Part; 3],
    trig: Trig,
    hiss: Hiss,
    ph: f32,
    se: f32,
    ae: f32,
    amp: f32,
    f0: f32,
    oct: f32,
    tau_a: f32,
    tau_s: f32,
    noise: f32,
    pad: f32,
    lp: f32,
}
impl SweepDrum {
    pub fn new(serial: u32, path: u32) -> SweepDrum {
        SweepDrum { path, p: [pt(PartKind::CapFilm, Grade::Standard, 100e-9, serial, path, 960), pt(PartKind::Pot, Grade::Cheap, 10e3, serial, path, 961), pt(PartKind::ResistorMetal, Grade::Standard, 100e3, serial, path, 962)], trig: Trig::default(), hiss: Hiss::new(serial ^ path ^ 0x5EE9), ph: 0.0, se: 0.0, ae: 0.0, amp: 0.0, f0: 200.0, oct: 2.0, tau_a: 0.2, tau_s: 0.06, noise: 0.0, pad: 1.0, lp: 0.0 }
    }
    pub fn knob_oct(k: f32) -> f32 {
        SWEEPD_OCT * (2.0 * k - 1.0)
    }
    pub fn knob_decay(k: f32) -> f32 {
        exp_map(k, SWEEPD_DECAY_S[0], SWEEPD_DECAY_S[1])
    }
    /// How much of the pad's signal this unit's trimmer passes against the design's.
    pub fn pad_gain(&self, u: &Upd) -> f32 {
        1.0 / (ratio(&self.p[1], u, 0.0) * (1.0 + 0.3 * self.p[1].wear_eff(u.env.age)))
    }
}
impl BlockImpl for SweepDrum {
    parts_impl!(3);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        self.f0 = exp_map(k[0], SWEEPD_HZ[0], SWEEPD_HZ[1]) / ratio(&self.p[2], u, 0.0);
        self.oct = SweepDrum::knob_oct(k[1]);
        self.tau_a = SweepDrum::knob_decay(k[2]);
        self.tau_s = SWEEPD_TAU * self.tau_a * ratio(&self.p[0], u, 0.0);
        self.noise = 3.0 * k[3];
        self.pad = self.pad_gain(u);
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let (ka, ks) = ((-1.0 / (self.tau_a * c.sr)).exp(), (-1.0 / (self.tau_s * c.sr)).exp());
        let kl = k_of(1.0 / (TAU * 3000.0), c.sr);
        for s in 0..n {
            if self.trig.rose(i[0][s]) {
                self.se = 1.0;
                self.ae = 1.0;
                self.amp = (i[0][s] / 10.0 * self.pad).clamp(0.05, 1.5);
                self.ph = 0.0;
            }
            let f = self.f0 * i[1][s].clamp(-4.0, 4.0).exp2() * (self.oct * self.se).exp2();
            self.ph += f.min(0.45 * c.sr) / c.sr;
            self.ph -= self.ph.floor();
            self.se = flush(self.se * ks);
            self.ae = flush(self.ae * ka);
            self.lp = flush(self.lp + (self.hiss.uni() - self.lp) * kl);
            o[0][s] = (5.0 * self.amp * self.ae * ((TAU * self.ph).sin() + self.noise * 0.5 * self.lp)).clamp(-RAIL_V, RAIL_V);
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        100.0 * (self.pad_gain(u) - 1.0)
    }
    fn reset(&mut self) {
        (self.trig, self.ph, self.se, self.ae, self.lp) = (Trig::default(), 0.0, 0.0, 0.0, 0.0);
    }
}
