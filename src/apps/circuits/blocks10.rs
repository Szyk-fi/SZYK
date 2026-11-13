//! Catalogue blocks 38 to 44, the second tier's filters (GRIT-12, FIXED BANK, VOCODER-10, RES EQ, LADDER-HP, HPF-RES,
//! TWIN PEAK). Original designs after textbook topologies; no circuit is a copy of a named instrument.
use super::blocks::*;
use super::blocks5::{drift, flush, gm_heat, k_of, parts_impl, ratio, Loop2};
use super::model::noise::Hiss;
use super::model::part::VBE_TEMPCO;
use super::model::{Grade, Part, PartKind};
use std::f32::consts::{LN_2, PI};

const RAIL_V: f32 = 13.5;
/// A one-pole low-pass in the trapezoidal form.
#[derive(Clone, Copy, Default)]
struct Pole {
    pub s: f32,
}
impl Pole {
    #[inline]
    fn lp(&mut self, x: f32, g: f32) -> f32 {
        let v = (x - self.s) * g / (1.0 + g);
        let y = v + self.s;
        self.s = flush(y + v);
        y
    }
}
#[inline]
fn g_tpt(hz: f32, sr: f32) -> f32 {
    (PI * hz.clamp(1.0, 0.45 * sr) / sr).tan()
}

// ---- GRIT-12: two integrators built from op-amps whose bandwidth is set by a bias current. The resonance is held by
// the integrators clipping: hard, they make a square ----
/// The cutoff at the two ends of the knob, hertz; the integrators' clip level, volts; the reference the bias resistor
/// is fed from (the bias current is this minus a base-emitter drop over the resistor), volts. Assumed.
pub const GRIT_HZ: [f32; 2] = [20.0, 9000.0];
pub const GRIT_CLIP_V: f32 = 6.0;
pub const GRIT_VREF: f32 = 0.85;
pub static GRIT_12: Spec = Spec {
    kind: Kind::Grit12,
    name: "GRIT-12",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None), jk("CUTOFF", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("LP", Class::Audio, 0.0, Normal::None), jk("BP", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Cutoff", 0.6), ("Res", 0.3), ("Hard/Soft", 0.5)],
    parts: &["PROG OP 1", "PROG OP 2", "Q BIAS", "R BIAS"],
    cost: 1.8,
    global: false,
    err_unit: "CENTS",
};
#[derive(Clone)]
pub struct Grit12 {
    path: u32,
    p: [Part; 4],
    bp: f32,
    lp: f32,
    fc: f32,
    scale: f32,
    damp: f32,
    hard: f32,
    off: [f32; 2],
    sr: f32,
}
impl Grit12 {
    pub fn new(serial: u32, path: u32) -> Grit12 {
        let op = |k: u32| pt(PartKind::OpAmp, Grade::Cheap, 1e6, serial, path, 1000 + k);
        Grit12 { path, p: [op(0), op(1), pt(PartKind::Bjt, Grade::Cheap, 1e-14, serial, path, 1002), pt(PartKind::ResistorCarbon, Grade::Cheap, 100e3, serial, path, 1003)], bp: 0.0, lp: 0.0, fc: 1000.0, scale: 0.9, damp: 1.0, hard: 0.5, off: [0.0; 2], sr: 48_000.0 }
    }
    /// The bias current over what it was when the unit was set up (warm, 25 C room): the base-emitter drop falls as
    /// the part warms, and the current is only what is left of the reference.
    pub fn bias(&self, u: &Upd) -> f32 {
        let vbe = |t: f32, off: f32| 0.65 + VBE_TEMPCO * (t - 25.0) + off;
        let off = self.p[2].state(u.env, u.th.q1, 0.0).aux[0];
        (GRIT_VREF - vbe(u.env.t_amb + u.th.q1, off)) / (GRIT_VREF - vbe(25.0 + RISE_CAL_K, off))
    }
    /// The cutoff in hertz for these knobs with this unit's parts (CV 0).
    pub fn cutoff(&self, u: &Upd, k: &[f32; MAXK]) -> f32 {
        exp_map(k[0], GRIT_HZ[0], GRIT_HZ[1]) * self.bias(u) * gm_heat(u) / ratio(&self.p[3], u, u.th.res)
    }
    /// The damping the RES knob gives: Q rises to the middle of the knob's last fifth, where the loop starts to sing,
    /// and over the last fifth the loop is pushed harder and harder into the integrators' limits.
    pub fn knob_damp(res: f32) -> f32 {
        let r = res.clamp(0.0, 1.0);
        if r < 0.8 {
            2.0 - 2.6 * r
        } else {
            2.0 - 2.6 * 0.8 - 7.1 * (r - 0.8)
        }
    }
    #[inline]
    fn sat(&self, v: f32, a: f32) -> f32 {
        (1.0 - self.hard) * a * (v / a).tanh() + self.hard * v.clamp(-a, a)
    }
}
impl BlockImpl for Grit12 {
    parts_impl!(4);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        self.fc = self.cutoff(u, k);
        // the 1 V per octave scale is whatever the bias resistor makes it: poor by design
        self.scale = 0.9 / ratio(&self.p[3], u, u.th.res);
        self.damp = Grit12::knob_damp(k[1]);
        self.hard = k[2].clamp(0.0, 1.0);
        self.off = [self.p[0].state(u.env, u.th.q1, 0.0).aux[0] * 3.0, self.p[1].state(u.env, u.th.q1, 0.0).aux[0] * 3.0];
        self.sr = u.sr;
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let gain = self.damp.max(1.0);
        for s in 0..n {
            let fc = self.fc * (self.scale * i[1][s].clamp(-5.0, 5.0)).exp2();
            let g = (2.0 * (PI * fc.clamp(1.0, 0.16 * c.sr) / c.sr).sin()).min(1.0);
            let hp = i[0][s] - self.lp - self.damp * self.bp;
            self.bp = flush(self.sat(self.bp + g * hp, GRIT_CLIP_V));
            self.lp = flush(self.sat(self.lp + g * self.bp, 2.0 * GRIT_CLIP_V));
            o[0][s] = (self.lp + self.off[0]).clamp(-RAIL_V, RAIL_V);
            o[1][s] = (self.bp * gain + self.off[1]).clamp(-RAIL_V, RAIL_V);
        }
    }
    fn metric(&self, u: &Upd, k: &[f32; MAXK]) -> f32 {
        // the cutoff against what the knob asks for at the set-up temperature with perfect parts, cents
        1200.0 * (self.cutoff(u, k) / exp_map(k[0], GRIT_HZ[0], GRIT_HZ[1])).log2()
    }
    fn reset(&mut self) {
        (self.bp, self.lp) = (0.0, 0.0);
    }
}

// ---- FIXED BANK: eight band-passes at fixed pitches with a level for each pair; the sum, the odd bands and the even
// bands come out separately ----
/// The nominal centres, hertz (each 1.7 times the last).
pub const BANK_HZ: [f32; 8] = [200.0, 350.0, 600.0, 1000.0, 1600.0, 2600.0, 4200.0, 7000.0];
/// The Q at the two ends of the knob.
pub const BANK_Q: [f32; 2] = [1.2, 10.0];
pub static FIXED_BANK: Spec = Spec {
    kind: Kind::FixedBank,
    name: "FIXED BANK",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None), jk("ODD", Class::Audio, 0.0, Normal::None), jk("EVEN", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Bands 1-2", 0.7), ("Bands 3-4", 0.7), ("Bands 5-6", 0.7), ("Bands 7-8", 0.7), ("Q", 0.346)],
    parts: &["C BAND 1", "C BAND 2", "C BAND 3", "C BAND 4", "C BAND 5", "C BAND 6", "C BAND 7", "C BAND 8"],
    cost: 3.2,
    global: false,
    err_unit: "WORST BAND PCT",
};
#[derive(Clone)]
pub struct FixedBank {
    path: u32,
    p: [Part; 8],
    sv: [Loop2; 8],
    g: [f32; 8],
    lv: [f32; 8],
    damp: f32,
}
impl FixedBank {
    pub fn new(serial: u32, path: u32) -> FixedBank {
        let c = |k: u32| pt(PartKind::CapFilm, Grade::Cheap, 10e-9, serial, path, 1010 + k);
        FixedBank { path, p: [c(0), c(1), c(2), c(3), c(4), c(5), c(6), c(7)], sv: [Loop2::default(); 8], g: [0.01; 8], lv: [0.7; 8], damp: 0.4 }
    }
    /// The centres this unit's capacitors give, hertz.
    pub fn centres(&self, u: &Upd) -> [f32; 8] {
        std::array::from_fn(|j| BANK_HZ[j] / ratio(&self.p[j], u, u.th.res))
    }
    pub fn knob_q(k: f32) -> f32 {
        exp_map(k, BANK_Q[0], BANK_Q[1])
    }
}
impl BlockImpl for FixedBank {
    parts_impl!(8);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        let c = self.centres(u);
        self.g = std::array::from_fn(|j| g_tpt(c[j], u.sr));
        self.lv = std::array::from_fn(|j| k[j / 2].clamp(0.0, 1.0));
        self.damp = 1.0 / FixedBank::knob_q(k[4]);
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, _c: &Ctx) {
        for s in 0..n {
            let (mut odd, mut even) = (0.0, 0.0);
            for j in 0..8 {
                let b = self.sv[j].tick(i[0][s], self.g[j], self.damp).1 * self.damp * self.lv[j];
                if j % 2 == 0 {
                    odd += b;
                } else {
                    even += b;
                }
            }
            o[0][s] = (odd + even).clamp(-RAIL_V, RAIL_V);
            o[1][s] = odd.clamp(-RAIL_V, RAIL_V);
            o[2][s] = even.clamp(-RAIL_V, RAIL_V);
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        let c = self.centres(u);
        100.0 * (0..8).map(|j| (c[j] / BANK_HZ[j] - 1.0).abs()).fold(0.0, f32::max)
    }
    fn reset(&mut self) {
        self.sv = [Loop2::default(); 8];
    }
}

// ---- VOCODER-10: ten band-passes listen to the modulator, ten followers turn what they hear into gains, and ten
// band-passes and ten gain cells shape the carrier ----
/// The ten centres, hertz (each 1.544 times the last); the Q of each analysis band-pass (two in series) and of each
/// synthesis band-pass; the follower's attack, seconds; the release at the two ends of the knob, seconds.
pub const VOC_HZ: [f32; 10] = [140.0, 216.0, 334.0, 515.0, 795.0, 1227.0, 1895.0, 2925.0, 4515.0, 6970.0];
pub const VOC_Q: (f32, f32) = (4.0, 4.0);
pub const VOC_ATTACK_S: f32 = 0.002;
pub const VOC_RELEASE_S: [f32; 2] = [0.006, 0.3];
/// What the synthesis gain stages let through with no gain asked of them, new, as a fraction (about -66 dB).
pub const VOC_BLEED: f32 = 0.0005;
pub static VOCODER_10: Spec = Spec {
    kind: Kind::Vocoder10,
    name: "VOCODER-10",
    ins: &[jk("MOD", Class::Audio, 0.0, Normal::None), jk("CARRIER", Class::Audio, 0.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None), jk("ENV", Class::Cv, 0.0, Normal::None)],
    knobs: &[("Release", 0.4), ("Formant", 0.5), ("Sibilance", 0.3), ("Mix", 1.0)],
    parts: &["C ANALYSIS LO", "C ANALYSIS HI", "C SYNTH LO", "C SYNTH HI", "FOLLOWER D", "GAIN CELLS", "SIBILANCE R"],
    cost: 9.0,
    global: false,
    err_unit: "BLEED PPM",
};
#[derive(Clone)]
pub struct Vocoder10 {
    path: u32,
    p: [Part; 7],
    an: [[Loop2; 2]; 10],
    sy: [Loop2; 10],
    env: [f32; 10],
    ga: [f32; 10],
    gs: [f32; 10],
    vca: [f32; 10],
    hiss: Hiss,
    sib_lp: f32,
    shift: i32,
    mix: f32,
    sib: f32,
    bleed: f32,
    dead: f32,
    rel: f32,
}
impl Vocoder10 {
    pub fn new(serial: u32, path: u32) -> Vocoder10 {
        let c = |k: u32| pt(PartKind::CapFilm, Grade::Cheap, 22e-9, serial, path, 1020 + k);
        Vocoder10 { path, p: [c(0), c(1), c(2), c(3), pt(PartKind::Diode, Grade::Standard, 0.3, serial, path, 1024), pt(PartKind::Ota, Grade::Standard, 1.0, serial, path, 1025), pt(PartKind::ResistorCarbon, Grade::Standard, 100e3, serial, path, 1026)], an: [[Loop2::default(); 2]; 10], sy: [Loop2::default(); 10], env: [0.0; 10], ga: [0.01; 10], gs: [0.01; 10], vca: [0.0; 10], hiss: Hiss::new(serial ^ path ^ 0x70C0), sib_lp: 0.0, shift: 0, mix: 1.0, sib: 0.3, bleed: VOC_BLEED, dead: 0.0, rel: 0.05 }
    }
    /// The ten centres of the analysis (`syn` false) or synthesis bank, hertz: the capacitors at the two ends of the
    /// bank are two parts, and the bands between lie on the line from one to the other.
    pub fn centres(&self, u: &Upd, syn: bool) -> [f32; 10] {
        let (lo, hi) = if syn { (&self.p[2], &self.p[3]) } else { (&self.p[0], &self.p[1]) };
        let (a, b) = (ratio(lo, u, u.th.res), ratio(hi, u, u.th.res));
        std::array::from_fn(|j| VOC_HZ[j] / (a + (b - a) * j as f32 / 9.0))
    }
    /// What gets through a gain cell that has been asked for nothing: the cell's own offset and its age.
    pub fn bleed_of(&self, u: &Upd) -> f32 {
        let s = self.p[5].state(u.env, u.th.q1, 0.0);
        VOC_BLEED + s.aux[0].abs() / 20.0 + 0.002 * self.p[5].wear_eff(u.env.age)
    }
    /// The gain each synthesis band has now (the followers' outputs, moved by FORMANT).
    pub fn gains(&self) -> [f32; 10] {
        self.vca
    }
    pub fn knob_shift(k: f32) -> i32 {
        ((k.clamp(0.0, 1.0) - 0.5) * 8.0).round() as i32
    }
}
impl BlockImpl for Vocoder10 {
    parts_impl!(7);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        let (a, s) = (self.centres(u, false), self.centres(u, true));
        self.ga = std::array::from_fn(|j| g_tpt(a[j], u.sr));
        self.gs = std::array::from_fn(|j| g_tpt(s[j], u.sr));
        self.rel = exp_map(k[0], VOC_RELEASE_S[0], VOC_RELEASE_S[1]);
        self.shift = Vocoder10::knob_shift(k[1]);
        self.sib = 4.0 * k[2];
        self.mix = k[3].clamp(0.0, 1.0);
        self.bleed = self.bleed_of(u);
        // a rectifier's dead zone: a diode's drop (the part is the drop over ten)
        self.dead = 0.1 * self.p[4].state(u.env, u.th.q1, 0.0).value;
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let (ka, kr) = (k_of(VOC_ATTACK_S, c.sr), k_of(self.rel, c.sr));
        let (da, ds) = (1.0 / VOC_Q.0, 1.0 / VOC_Q.1);
        let kh = k_of(1.0 / (2.0 * PI * 5000.0), c.sr);
        for s in 0..n {
            for j in 0..10 {
                let a = self.an[j][0].tick(i[0][s], self.ga[j], da).1 * da;
                let a = self.an[j][1].tick(a, self.ga[j], da).1 * da;
                let r = (a.abs() - self.dead).max(0.0);
                let kk = if r > self.env[j] { ka } else { kr };
                self.env[j] = flush(self.env[j] + (r - self.env[j]) * kk);
            }
            let mut sum = 0.0;
            for j in 0..10 {
                let src = (j as i32 + self.shift).clamp(0, 9) as usize;
                self.vca[j] = self.env[src];
                let band = self.sy[j].tick(i[1][s], self.gs[j], ds).1 * ds;
                sum += band * (4.0 * self.vca[j] + self.bleed);
            }
            // sibilance: high noise keyed by the two top analysis bands
            let w = self.hiss.uni();
            self.sib_lp = flush(self.sib_lp + (w - self.sib_lp) * kh);
            sum += self.sib * (w - self.sib_lp) * (self.env[8] + self.env[9]);
            o[0][s] = (self.mix * sum + (1.0 - self.mix) * i[1][s]).clamp(-RAIL_V, RAIL_V);
            o[1][s] = 5.0 * self.env.iter().sum::<f32>() / 10.0;
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        1e6 * self.bleed_of(u)
    }
    fn reset(&mut self) {
        (self.an, self.sy, self.env, self.vca, self.sib_lp) = ([[Loop2::default(); 2]; 10], [Loop2::default(); 10], [0.0; 10], [0.0; 10], 0.0);
    }
}

// ---- RES EQ: five peaking filters at pitches that do not make a chord; feedback from the bands' boosted sound back
// to the input makes them sing ----
/// The five centres, hertz; the Q of each; the boost range either way, dB; the most feedback (a multiple of the loop
/// gain at which a flat band oscillates).
pub const RESEQ_HZ: [f32; 5] = [130.0, 330.0, 800.0, 2100.0, 5300.0];
pub const RESEQ_Q: f32 = 6.0;
pub const RESEQ_DB: f32 = 12.0;
pub const RESEQ_FB: f32 = 1.2;
pub static RES_EQ: Spec = Spec {
    kind: Kind::ResEq,
    name: "RES EQ",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Band 1", 0.5), ("Band 2", 0.5), ("Band 3", 0.5), ("Band 4", 0.5), ("Band 5", 0.5), ("Feedback", 0.0)],
    parts: &["C BAND 1", "C BAND 2", "C BAND 3", "C BAND 4", "C BAND 5", "FB AMP"],
    cost: 2.4,
    global: false,
    err_unit: "WORST BAND PCT",
};
#[derive(Clone)]
pub struct ResEq {
    path: u32,
    p: [Part; 6],
    sv: [Loop2; 5],
    g: [f32; 5],
    a: [f32; 5],
    fb: f32,
    last: f32,
    hiss: Hiss,
}
impl ResEq {
    pub fn new(serial: u32, path: u32) -> ResEq {
        let c = |k: u32| pt(PartKind::CapFilm, Grade::Cheap, 47e-9, serial, path, 1030 + k);
        ResEq { path, p: [c(0), c(1), c(2), c(3), c(4), pt(PartKind::OpAmp, Grade::Standard, 4e6, serial, path, 1035)], sv: [Loop2::default(); 5], g: [0.01; 5], a: [1.0; 5], fb: 0.0, last: 0.0, hiss: Hiss::new(serial ^ path ^ 0xE0E0) }
    }
    pub fn centres(&self, u: &Upd) -> [f32; 5] {
        std::array::from_fn(|j| RESEQ_HZ[j] / drift(&self.p[j], u, u.th.res))
    }
    /// The linear gain a band knob asks for.
    pub fn knob_gain(k: f32) -> f32 {
        10f32.powf((k.clamp(0.0, 1.0) - 0.5) * 2.0 * RESEQ_DB / 20.0)
    }
}
impl BlockImpl for ResEq {
    parts_impl!(6);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        let c = self.centres(u);
        self.g = std::array::from_fn(|j| g_tpt(c[j], u.sr));
        self.a = std::array::from_fn(|j| ResEq::knob_gain(k[j]));
        self.fb = RESEQ_FB * k[5].clamp(0.0, 1.0);
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, _c: &Ctx) {
        let damp = 1.0 / RESEQ_Q;
        for s in 0..n {
            let u = i[0][s] + self.fb * self.last + 1e-5 * self.hiss.uni();
            let (mut y, mut fbsum) = (u, 0.0);
            for j in 0..5 {
                let b = self.sv[j].tick(u, self.g[j], damp).1 * damp;
                y += (self.a[j] - 1.0) * b;
                fbsum += self.a[j] * b;
            }
            // the amplifier's rails round the loop
            self.last = 6.0 * (fbsum / 6.0).tanh();
            o[0][s] = y.clamp(-RAIL_V, RAIL_V);
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        let c = self.centres(u);
        100.0 * (0..5).map(|j| (c[j] / RESEQ_HZ[j] - 1.0).abs()).fold(0.0, f32::max)
    }
    fn reset(&mut self) {
        (self.sv, self.last) = ([Loop2::default(); 5], 0.0);
    }
}

// ---- LADDER-HP: four high-pass poles in a row with the last fed back to the first ----
/// The cutoff at the two ends of the knob, hertz; the cutoff-voltage leak into the signal with matched transistors (a
/// multiple of the CV): -40 dB.
pub const LADHP_HZ: [f32; 2] = [20.0, 12_000.0];
pub const LADHP_FEED: f32 = 0.01;
pub static LADDER_HP: Spec = Spec {
    kind: Kind::LadderHp,
    name: "LADDER-HP",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None), jk("CUTOFF", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Cutoff", 0.5), ("Res", 0.0), ("Drive", 0.3)],
    parts: &["C1", "C2", "C3", "C4", "Q MATCH"],
    cost: 3.0,
    global: false,
    err_unit: "SPREAD CENTS",
};
#[derive(Clone)]
pub struct LadderHp {
    path: u32,
    p: [Part; 5],
    st: [Pole; 4],
    g: [f32; 4],
    fc: f32,
    res: f32,
    drive: f32,
    feed: f32,
    cs: [f32; 4],
}
impl LadderHp {
    pub fn new(serial: u32, path: u32) -> LadderHp {
        let c = |k: u32| pt(PartKind::CapFilm, Grade::Standard, 10e-9, serial, path, 1040 + k);
        LadderHp { path, p: [c(0), c(1), c(2), c(3), pt(PartKind::Bjt, Grade::Standard, 1e-14, serial, path, 1044)], st: [Pole::default(); 4], g: [0.01; 4], fc: 1000.0, res: 0.0, drive: 1.0, feed: LADHP_FEED, cs: [1.0; 4] }
    }
    /// How far each pole's corner is from the knob's, as a multiple, with this unit's capacitors.
    pub fn corners(&self, u: &Upd) -> [f32; 4] {
        std::array::from_fn(|j| 1.0 / ratio(&self.p[j], u, u.th.res))
    }
    pub fn feedthrough(&self, u: &Upd) -> f32 {
        LADHP_FEED * (1.0 + self.p[4].state(u.env, u.th.q1, 0.0).aux[0].abs() / 0.001)
    }
}
impl BlockImpl for LadderHp {
    parts_impl!(5);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        self.cs = self.corners(u);
        self.fc = exp_map(k[0], LADHP_HZ[0], LADHP_HZ[1]);
        self.res = 3.95 * k[1].clamp(0.0, 1.0);
        self.drive = 0.3 + 2.7 * k[2];
        self.feed = self.feedthrough(u);
        self.g = std::array::from_fn(|j| g_tpt(self.fc * self.cs[j], u.sr));
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let norm = 1.0 / self.drive;
        for s in 0..n {
            let cv = i[1][s].clamp(-5.0, 5.0);
            let m = cv.exp2();
            let inp = (self.drive * i[0][s] * 0.2).tanh() * 5.0 * norm + self.feed * cv;
            // each pole is hp = a (x - s); the four in a row are out = P u - Q, so the loop u = in - k out has a
            // closed form and no delay in it
            let a: [f32; 4] = std::array::from_fn(|j| {
                let g = if cv == 0.0 { self.g[j] } else { g_tpt(self.fc * self.cs[j] * m, c.sr) };
                1.0 / (1.0 + g)
            });
            let pp = a[0] * a[1] * a[2] * a[3];
            let q = pp * self.st[0].s + a[3] * a[2] * a[1] * self.st[1].s + a[3] * a[2] * self.st[2].s + a[3] * self.st[3].s;
            let out = (pp * inp - q) / (1.0 + self.res * pp);
            let mut x = inp - self.res * out;
            for j in 0..4 {
                let g = (1.0 / a[j]) - 1.0;
                x -= self.st[j].lp(x, g);
            }
            o[0][s] = (RAIL_V * (x / RAIL_V).tanh()).clamp(-RAIL_V, RAIL_V);
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        let c = self.corners(u);
        1200.0 * (c.iter().cloned().fold(0.0, f32::max) / c.iter().cloned().fold(f32::MAX, f32::min)).log2()
    }
    fn reset(&mut self) {
        self.st = [Pole::default(); 4];
    }
}

// ---- HPF-RES: a two-pole high-pass whose resonance runs through a pair of diodes ----
/// The cutoff at the two ends of the knob, hertz; the gain between a diode's drop and the clip level.
pub const HPFR_HZ: [f32; 2] = [30.0, 12_000.0];
pub const HPFR_CLIP_GAIN: f32 = 5.0;
pub static HPF_RES: Spec = Spec {
    kind: Kind::HpfRes,
    name: "HPF-RES",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None), jk("CUTOFF", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Cutoff", 0.5), ("Peak", 0.3), ("Drive", 0.3)],
    parts: &["CLIP D1", "CLIP D2", "C1", "C2"],
    cost: 1.6,
    global: false,
    err_unit: "CLIP MV",
};
#[derive(Clone)]
pub struct HpfRes {
    path: u32,
    p: [Part; 4],
    bp: f32,
    lp: f32,
    fc: f32,
    damp: f32,
    drive: f32,
    clip: [f32; 2],
}
impl HpfRes {
    pub fn new(serial: u32, path: u32) -> HpfRes {
        let d = |k: u32| pt(PartKind::Diode, Grade::Cheap, 0.6, serial, path, 1050 + k);
        HpfRes { path, p: [d(0), d(1), pt(PartKind::CapFilm, Grade::Standard, 10e-9, serial, path, 1052), pt(PartKind::CapFilm, Grade::Standard, 10e-9, serial, path, 1053)], bp: 0.0, lp: 0.0, fc: 1000.0, damp: 1.4, drive: 1.0, clip: [3.0; 2] }
    }
    /// The two clip levels (positive, negative peak), volts: the diodes' drops, which fall as they warm.
    pub fn clips(&self, u: &Upd) -> [f32; 2] {
        [HPFR_CLIP_GAIN * self.p[0].state(u.env, u.th.q1, 0.0).value, HPFR_CLIP_GAIN * self.p[1].state(u.env, u.th.q2, 0.0).value]
    }
    pub fn knob_damp(k: f32) -> f32 {
        1.8 - 2.2 * k.clamp(0.0, 1.0)
    }
    #[inline]
    fn clip_fn(&self, x: f32) -> f32 {
        let a = if x >= 0.0 { self.clip[0] } else { self.clip[1] };
        a * (x / a).tanh()
    }
}
impl BlockImpl for HpfRes {
    parts_impl!(4);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        self.clip = self.clips(u);
        self.damp = HpfRes::knob_damp(k[1]);
        self.drive = 0.3 + 2.7 * k[2];
        self.fc = exp_map(k[0], HPFR_HZ[0], HPFR_HZ[1]) / (ratio(&self.p[2], u, u.th.res) * ratio(&self.p[3], u, u.th.res)).sqrt();
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        for s in 0..n {
            let fc = self.fc * i[1][s].clamp(-5.0, 5.0).exp2();
            let g = (2.0 * (PI * fc.clamp(1.0, 0.16 * c.sr) / c.sr).sin()).min(1.0);
            let raw = self.drive * i[0][s] - self.lp - self.damp * self.bp;
            let hp = self.clip_fn(raw);
            self.bp = flush(self.bp + g * hp);
            self.lp = flush(self.lp + g * self.bp);
            self.bp = self.bp.clamp(-20.0, 20.0);
            self.lp = self.lp.clamp(-20.0, 20.0);
            o[0][s] = hp.clamp(-RAIL_V, RAIL_V);
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        let c = self.clips(u);
        1000.0 * (c[0] - c[1]).abs() / HPFR_CLIP_GAIN
    }
    fn reset(&mut self) {
        (self.bp, self.lp) = (0.0, 0.0);
    }
}

// ---- TWIN PEAK: two resonant low-passes and a subtraction ----
/// The two cutoffs' range, hertz; the Q at the two ends of RES.
pub const TWIN_HZ: [f32; 2] = [60.0, 9000.0];
pub const TWIN_Q: [f32; 2] = [0.7, 9.0];
pub static TWIN_PEAK: Spec = Spec {
    kind: Kind::TwinPeak,
    name: "TWIN PEAK",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None), jk("F1 CV", Class::Cv, 0.0, Normal::None), jk("F2 CV", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("OUT", Class::Audio, 0.0, Normal::None)],
    knobs: &[("F1", 0.4), ("F2", 0.6), ("Res", 0.5)],
    parts: &["C F1", "C F2", "R GAIN 1", "R GAIN 2", "R Q 1", "R Q 2"],
    cost: 2.4,
    global: false,
    err_unit: "NULL DB",
};
#[derive(Clone)]
pub struct TwinPeak {
    path: u32,
    p: [Part; 6],
    sv: [Loop2; 2],
    f: [f32; 2],
    gain: [f32; 2],
    damp: [f32; 2],
    sr: f32,
}
impl TwinPeak {
    pub fn new(serial: u32, path: u32) -> TwinPeak {
        let c = |k: u32| pt(PartKind::CapFilm, Grade::Standard, 10e-9, serial, path, 1060 + k);
        let r = |k: u32| pt(PartKind::ResistorMetal, Grade::Standard, 10e3, serial, path, 1060 + k);
        TwinPeak { path, p: [c(0), c(1), r(2), r(3), r(4), r(5)], sv: [Loop2::default(); 2], f: [1000.0; 2], gain: [1.0; 2], damp: [0.3; 2], sr: 48_000.0 }
    }
    pub fn knob_hz(k: f32) -> f32 {
        exp_map(k, TWIN_HZ[0], TWIN_HZ[1])
    }
    /// How well the two halves cancel for the same cutoff on both, as a fraction left over (low frequencies), from the
    /// gains alone.
    pub fn leftover(&self, u: &Upd) -> f32 {
        let (a, b) = (1.0 / ratio(&self.p[2], u, u.th.res), 1.0 / ratio(&self.p[3], u, u.th.res));
        (a - b).abs() / a.max(b)
    }
}
impl BlockImpl for TwinPeak {
    parts_impl!(6);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        self.f = [TwinPeak::knob_hz(k[0]) / ratio(&self.p[0], u, u.th.res), TwinPeak::knob_hz(k[1]) / ratio(&self.p[1], u, u.th.res)];
        self.gain = [1.0 / ratio(&self.p[2], u, u.th.res), 1.0 / ratio(&self.p[3], u, u.th.res)];
        let q = exp_map(k[2], TWIN_Q[0], TWIN_Q[1]);
        self.damp = [1.0 / q * ratio(&self.p[4], u, u.th.res), 1.0 / q * ratio(&self.p[5], u, u.th.res)];
        self.sr = u.sr;
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        for s in 0..n {
            let (c1, c2) = (i[1][s].clamp(-5.0, 5.0), i[2][s].clamp(-5.0, 5.0));
            let g1 = g_tpt(self.f[0] * c1.exp2(), c.sr);
            let g2 = g_tpt(self.f[1] * c2.exp2(), c.sr);
            let a = self.sv[0].tick(i[0][s], g1, self.damp[0]).0;
            let b = self.sv[1].tick(i[0][s], g2, self.damp[1]).0;
            o[0][s] = (self.gain[0] * a - self.gain[1] * b).clamp(-RAIL_V, RAIL_V);
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        // the cancellation of the two gains: -20 log of what is left (a big number is a good null)
        -20.0 * self.leftover(u).max(1e-6).log10()
    }
    fn reset(&mut self) {
        self.sv = [Loop2::default(); 2];
    }
}
