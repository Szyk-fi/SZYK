//! Catalogue blocks 06 to 12: the filters and gates (LP GATE, MULTI-IN12, CMOS-SVF, POLE-MIX, FORMANT-3) and two
//! modulators (FUNC GEN, ENV FOLLOW). Original designs after textbook topologies; no circuit is a copy of a named
//! instrument. This file also holds the helpers the later catalogue files share.
use super::blocks::*;
use super::model::noise::Hiss;
use super::model::part::vt;
use super::model::{Env, Grade, Part, PartKind, Wear};
use std::f32::consts::PI;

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
#[allow(unused_imports)]
pub(super) use parts_impl;

/// A part's value over its nominal, at the block's temperature (tolerance included).
pub(super) fn ratio(p: &Part, u: &Upd, rise: f32) -> f32 {
    p.state(u.env, rise, 0.0).value / p.spec.nominal
}
/// The same part new, at the temperature the unit was set up at: what the factory trimmed against.
pub(super) fn at_setup(p: &Part, u: &Upd) -> super::model::part::PartState {
    let mut r = *p;
    r.wear = Wear::Local(0.0);
    r.state(&Env { t_amb: 25.0, age: 0.0, ..*u.env }, RISE_CAL_K, 0.0)
}
/// A part's value over what it was when the unit was set up: tolerance trimmed out, drift and wear left in.
pub(super) fn drift(p: &Part, u: &Upd, rise: f32) -> f32 {
    p.state(u.env, rise, 0.0).value / at_setup(p, u).value
}
#[inline]
pub(super) fn flush(x: f32) -> f32 {
    if x.abs() < 1e-20 {
        0.0
    } else {
        x
    }
}
/// The coefficient of a one-pole lag with time constant `tau` seconds.
#[inline]
pub(super) fn k_of(tau: f32, sr: f32) -> f32 {
    1.0 - (-1.0 / (tau.max(1e-6) * sr)).exp()
}
#[inline]
pub(super) fn g_of(fc: f32, sr: f32) -> f32 {
    (PI * fc.clamp(1.0, 0.45 * sr) / sr).tan()
}
/// What a transconductance does with heat: gm is the bias current over twice the thermal voltage.
pub(super) fn gm_heat(u: &Upd) -> f32 {
    vt(25.0 + RISE_CAL_K) / vt(u.env.t_amb + u.th.q1)
}
/// The rising edge of a gate. A second key on a held gate (the gates of several voices add up) counts too.
#[derive(Clone, Copy, Default)]
pub(super) struct Trig(f32);
impl Trig {
    #[inline]
    pub(super) fn rose(&mut self, x: f32) -> bool {
        let r = (x > 2.5 && self.0 <= 2.5) || x - self.0 > 2.5;
        self.0 = x;
        r
    }
}
/// A two-integrator loop solved without a delay (the usual trapezoidal form): (low, band, high).
#[derive(Clone, Copy, Default)]
pub(super) struct Loop2 {
    s1: f32,
    s2: f32,
}
impl Loop2 {
    #[inline]
    pub(super) fn tick(&mut self, x: f32, g: f32, damp: f32) -> (f32, f32, f32) {
        let hp = (x - (damp + g) * self.s1 - self.s2) / (1.0 + damp * g + g * g);
        let bp = g * hp + self.s1;
        self.s1 = flush(g * hp + bp);
        let lp = g * bp + self.s2;
        self.s2 = flush(g * bp + lp);
        (lp, bp, hp)
    }
}
const RAIL_V: f32 = 13.5;

// ---- LP GATE: a lamp and a light-dependent resistor. One control opens loudness and brightness together, and the
// cell lets go slowly: a 1 ms strike rings for a tenth of a second ----
/// The cell's fall time constant at 25 C with a nominal cell, seconds; how fast it lights up; the share of its
/// conductance that follows the slow traps, and their time constant. Assumed: typical of such cells, not measured.
pub const LPG_TAU_S: f32 = 0.070;
pub const LPG_ATTACK_S: f32 = 0.0004;
pub const LPG_MEM: f32 = 0.15;
pub const LPG_MEM_TAU_S: f32 = 0.4;
/// The corner with the cell fully lit and in the dark, hertz, and the openness at which the gate is half open.
pub const LPG_FC_MAX: f32 = 16_000.0;
pub const LPG_FC_DARK: f32 = 5.0;
pub const LPG_KNEE: f32 = 0.01;
pub const LPG_MODES: [&str; 3] = ["GATE", "LOWPASS", "BOTH"];
#[derive(Clone)]
pub struct LpGate {
    path: u32,
    p: [Part; 5],
    a: f32,
    m: f32,
    sv: Loop2,
    tau: f32,
    lamp: f32,
    cscale: f32,
    level: f32,
    mode: usize,
    damp: f32,
}
impl LpGate {
    pub fn new(serial: u32, path: u32) -> LpGate {
        let g = Grade::Standard;
        LpGate {
            path,
            p: [pt(PartKind::Diode, g, 1.8, serial, path, 500), pt(PartKind::ResistorCarbon, Grade::Cheap, 1e6, serial, path, 501), pt(PartKind::CapFilm, g, 4.7e-9, serial, path, 502), pt(PartKind::CapFilm, g, 4.7e-9, serial, path, 503), pt(PartKind::ResistorMetal, g, 47e3, serial, path, 504)],
            a: 0.0,
            m: 0.0,
            sv: Loop2::default(),
            tau: LPG_TAU_S,
            lamp: 1.0,
            cscale: 1.0,
            level: 0.0,
            mode: 2,
            damp: 1.4,
        }
    }
    /// (the cell's fall time constant in seconds, how bright the lamp still is, the corner over nominal from the
    /// two capacitors). A cold cell is slower (1 % per kelvin, assumed); a worn cell's dark resistance has moved
    /// its own way, so no two old cells let go alike.
    pub fn derive(&self, u: &Upd) -> (f32, f32, f32) {
        let w = self.p[1].wear_eff(u.env.age);
        let cold = (1.0 + 0.01 * (25.0 - u.env.t_amb)).clamp(0.6, 1.6);
        let tau = LPG_TAU_S * ratio(&self.p[1], u, 0.0) * cold * (1.0 + 0.4 * w * self.p[1].draw2 * u.env.chaos);
        (tau, 1.0 - 0.3 * self.p[0].wear_eff(u.env.age), 1.0 / (ratio(&self.p[2], u, u.th.res) * ratio(&self.p[3], u, u.th.res)).sqrt())
    }
}
impl BlockImpl for LpGate {
    parts_impl!(5);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        (self.tau, self.lamp, self.cscale) = self.derive(u);
        self.level = k[0];
        self.mode = ((k[1] * 2.0).round() as usize).min(2);
        self.damp = 1.0 / (0.7 + 10.0 * k[2] / ratio(&self.p[4], u, u.th.res));
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let (ka, kf, km) = (k_of(LPG_ATTACK_S, c.sr), k_of(self.tau, c.sr), k_of(LPG_MEM_TAU_S, c.sr));
        for s in 0..n {
            let light = (self.level + i[1][s] * 0.1 + if i[2][s] > 2.5 { 1.0 } else { 0.0 }).clamp(0.0, 1.0) * self.lamp;
            self.a += (light - self.a) * if light > self.a { ka } else { kf };
            self.m = flush(self.m + (self.a - self.m) * km);
            let open = ((1.0 - LPG_MEM) * self.a + LPG_MEM * self.m).clamp(0.0, 1.0);
            let c2 = open * open;
            let x = i[0][s];
            // the cell against a fixed resistor is the gate; the cell against the capacitors is the filter
            let gain = c2 / (c2 + LPG_KNEE);
            let w = PI * (LPG_FC_DARK + LPG_FC_MAX * c2 * self.cscale).min(0.3 * c.sr) / c.sr;
            let (lp, _, _) = self.sv.tick(x, w * (1.0 + w * w / 3.0), self.damp);
            o[0][s] = match self.mode {
                0 => x * gain,
                1 => lp,
                _ => lp * gain,
            }
            .clamp(-RAIL_V, RAIL_V);
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        1000.0 * (self.derive(u).0 - LPG_TAU_S)
    }
    fn reset(&mut self) {
        (self.a, self.m, self.sv) = (0.0, 0.0, Loop2::default());
    }
}

// ---- MULTI-IN12: a two-pole loop tuned by two strings of diodes, with a way in for each response: what you hear
// depends on which input you patch. Enough gain to sing, and a loop from the output back in for more ----
/// The RES setting at which a nominal unit at 25 C starts to sing, and the control feedthrough of a matched unit.
pub const MULTI_RES_OSC: f32 = 0.8;
pub const MULTI_FEED_DB: f32 = -40.0;
/// How much worse the feedthrough is per 1 % of mismatch between the two strings. Assumed.
pub const MULTI_FEED_PER_PCT: f32 = 0.5;
#[derive(Clone)]
pub struct MultiIn {
    path: u32,
    p: [Part; 5],
    lp: f32,
    bp: f32,
    y: f32,
    cv_lp: f32,
    fc: f32,
    k: f32,
    fb: f32,
    feed: f32,
    hiss: Hiss,
}
impl MultiIn {
    pub fn new(serial: u32, path: u32) -> MultiIn {
        let g = Grade::Standard;
        MultiIn {
            path,
            p: [pt(PartKind::Diode, g, 0.6, serial, path, 510), pt(PartKind::Diode, g, 0.6, serial, path, 511), pt(PartKind::CapFilm, g, 10e-9, serial, path, 512), pt(PartKind::CapFilm, g, 10e-9, serial, path, 513), pt(PartKind::ResistorMetal, g, 100e3, serial, path, 514)],
            lp: 0.0,
            bp: 0.0,
            y: 0.0,
            cv_lp: 0.0,
            fc: 1000.0,
            k: 2.0,
            fb: 0.0,
            feed: 0.01,
            hiss: Hiss::new(serial ^ path ^ 0x3112),
        }
    }
    /// (the corner over the knob's, the RES setting where it starts to sing, the control feedthrough as a ratio).
    /// A diode's resistance is the thermal voltage over its current: the corner goes as 1/T, and a warm unit has
    /// more loop gain, so it sings earlier.
    pub fn derive(&self, u: &Upd) -> (f32, f32, f32) {
        let (d1, d2) = (self.p[0].state(u.env, u.th.res, 0.0).value, self.p[1].state(u.env, u.th.res, 0.0).value);
        let caps = (ratio(&self.p[2], u, u.th.res) * ratio(&self.p[3], u, u.th.res)).sqrt();
        let osc = MULTI_RES_OSC * ratio(&self.p[4], u, u.th.res) * (1.0 - 0.002 * (u.env.t_amb - 25.0));
        let mism = 100.0 * (d1 - d2).abs() / (0.5 * (d1 + d2));
        (gm_heat(u) / caps, osc, 10f32.powf(MULTI_FEED_DB / 20.0) * (1.0 + MULTI_FEED_PER_PCT * mism))
    }
}
impl BlockImpl for MultiIn {
    parts_impl!(5);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        let (f, osc, feed) = self.derive(u);
        self.fc = exp_map(k[0], 20.0, 12_000.0) * f;
        self.k = 2.0 * (1.0 - k[1] / osc);
        self.fb = k[2];
        self.feed = feed;
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let g = g_of((self.fc * i[3][n - 1].clamp(-8.0, 8.0).exp2()).min(14_000.0), c.sr);
        let (k, khp) = (self.k, k_of(0.005, c.sr));
        let den = 1.0 / (1.0 + g * k + g * g);
        for s in 0..n {
            let cv = i[3][s];
            self.cv_lp = flush(self.cv_lp + (cv - self.cv_lp) * khp);
            // the gain stage's own noise is what a singing filter starts from
            let xl = i[0][s] + 1e-4 * self.hiss.uni();
            let xh = i[2][s];
            let u2 = i[1][s] + self.fb * 7.5 * (self.y * 0.2).tanh() - k * xh;
            let u1 = xl - xh - k * u2;
            // the loop solved without a delay; `bp` and `lp` hold the two integrators' states
            let band = (g * u1 - g * g * u2 - g * self.lp + self.bp) * den;
            let low = g * (band + u2) + self.lp;
            // the strings clamp what the loop can swing: nothing under 6 V, softly over it
            let st = 2.0 * band - self.bp;
            self.bp = flush(if st.abs() < 6.0 { st } else { st.signum() * (6.0 + 2.0 * ((st.abs() - 6.0) * 0.5).tanh()) });
            self.lp = flush((low + g * (band + u2)).clamp(-40.0, 40.0));
            // the control voltage gets through the strings when it moves: a thump on a fast sweep
            self.y = xh + low + self.feed * (cv - self.cv_lp);
            o[0][s] = self.y.clamp(-RAIL_V, RAIL_V);
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        20.0 * self.derive(u).2.log10()
    }
    fn reset(&mut self) {
        (self.lp, self.bp, self.y, self.cv_lp) = (0.0, 0.0, 0.0, 0.0);
    }
}

// ---- CMOS-SVF: a two-integrator loop whose amplifiers are logic inverters biased into their linear region. Crude
// amplifiers: little gain, an early soft clip, and both follow the supply ----
/// The swing an inverter passes cleanly at the nominal supply, volts at its input; the damping its finite gain adds
/// at the nominal supply; the power of the supply its gain falls with. Assumed (the catalogue marks this block's
/// source as unverified).
pub const CMOS_LIN_V: f32 = 0.8;
pub const CMOS_LOSS: f32 = 0.12;
pub const CMOS_GAIN_POWER: f32 = 4.0;
/// The make-up gain after the loop.
pub const CMOS_OUT_GAIN: f32 = 6.0;
#[derive(Clone)]
pub struct CmosSvf {
    path: u32,
    p: [Part; 5],
    lp: f32,
    bp: f32,
    hp: f32,
    fc: f32,
    k: f32,
    v: f32,
    bias: f32,
    drive: f32,
}
impl CmosSvf {
    pub fn new(serial: u32, path: u32) -> CmosSvf {
        let g = Grade::Standard;
        CmosSvf {
            path,
            p: [pt(PartKind::OpAmp, Grade::Cheap, 20.0, serial, path, 520), pt(PartKind::Ota, g, 1.0, serial, path, 521), pt(PartKind::Ota, g, 1.0, serial, path, 522), pt(PartKind::CapFilm, g, 1e-9, serial, path, 523), pt(PartKind::CapFilm, g, 1e-9, serial, path, 524)],
            lp: 0.0,
            bp: 0.0,
            hp: 0.0,
            fc: 1000.0,
            k: 2.0,
            v: CMOS_LIN_V,
            bias: 0.0,
            drive: 0.25,
        }
    }
    /// (the corner over the knob's, the damping the inverters add, their clean swing in volts, their bias point's
    /// offset in volts). A lower supply gives an inverter more gain and less swing; heat moves its bias point.
    pub fn derive(&self, u: &Upd) -> (f32, f32, f32, f32) {
        let inv = self.p[0].state(u.env, u.th.q1, 0.0);
        let rail = u.rail.ratio.clamp(0.5, 1.5);
        let gm = |o: usize, c: usize| (1.0 + 0.25 * (self.p[o].state(u.env, u.th.q1, 0.0).value - 1.0)) / ratio(&self.p[c], u, u.th.res);
        let bias = CMOS_LIN_V * (0.0075 * (u.env.t_amb - 25.0) + 20.0 * inv.aux[0]);
        ((gm(1, 3) * gm(2, 4)).sqrt() * gm_heat(u), CMOS_LOSS * rail.powf(CMOS_GAIN_POWER) * self.p[0].spec.nominal / inv.value, CMOS_LIN_V * rail, bias)
    }
}
impl BlockImpl for CmosSvf {
    parts_impl!(5);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        let (f, loss, v, bias) = self.derive(u);
        self.fc = exp_map(k[0], 20.0, 12_000.0) * f;
        self.k = 2.0 * (1.0 - k[1]) + loss;
        (self.v, self.bias) = (v, bias);
        self.drive = exp_map(k[2], 0.0625, 1.0);
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let f = 2.0 * (PI * (self.fc * i[1][n - 1].clamp(-8.0, 8.0).exp2()).clamp(5.0, 12_000.0) / (2.0 * c.sr)).sin();
        let (v, a) = (self.v, self.bias / self.v);
        // an inverter clips softly, and not evenly once its bias point has moved: one side gives way sooner
        let sat = |z: f32| v * (z / v * (1.0 + a * z / v).clamp(0.5, 1.5)).tanh();
        for s in 0..n {
            let x = i[0][s] * self.drive;
            for _ in 0..2 {
                self.hp = sat(x - self.lp - self.k * self.bp);
                // the two integrators' own inverters: the loop cannot swing past them
                self.bp = flush(sat(self.bp + f * self.hp));
                self.lp = flush(sat(self.lp + f * self.bp));
            }
            o[0][s] = (CMOS_OUT_GAIN * self.lp).clamp(-RAIL_V, RAIL_V);
            o[1][s] = (CMOS_OUT_GAIN * self.bp).clamp(-RAIL_V, RAIL_V);
            o[2][s] = (CMOS_OUT_GAIN * self.hp).clamp(-RAIL_V, RAIL_V);
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        1000.0 * self.derive(u).3
    }
    fn reset(&mut self) {
        (self.lp, self.bp, self.hp) = (0.0, 0.0, 0.0);
    }
}

// ---- POLE-MIX: four equal one-pole stages in a row with feedback round them, and a resistor network that adds the
// taps up: the same four poles give low, band, high and notch responses ----
pub const POLE_MODES: [&str; 8] = ["LP24", "LP18", "LP12", "LP6", "BP12", "HP12", "HP24", "NOTCH"];
/// The weights of the input and the four stage outputs for each response (from the binomial expansion of the
/// response in powers of one stage).
pub const POLE_WEIGHTS: [[f32; 5]; 8] = [[0.0, 0.0, 0.0, 0.0, 1.0], [0.0, 0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 1.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0, 0.0], [0.0, 2.0, -2.0, 0.0, 0.0], [1.0, -2.0, 1.0, 0.0, 0.0], [1.0, -4.0, 6.0, -4.0, 1.0], [1.0, -2.0, 2.0, 0.0, 0.0]];
#[derive(Clone)]
pub struct PoleMix {
    path: u32,
    p: [Part; 7],
    z: [f32; 4],
    y4: f32,
    fc: f32,
    skew: f32,
    res: f32,
    track: f32,
    w: [f32; 5],
}
impl PoleMix {
    pub fn new(serial: u32, path: u32) -> PoleMix {
        let g = Grade::Standard;
        let r = |k: u32| pt(PartKind::ResistorMetal, g, 10e3, serial, path, k);
        PoleMix {
            path,
            p: [pt(PartKind::Ota, g, 1.0, serial, path, 530), pt(PartKind::Ota, g, 1.0, serial, path, 531), pt(PartKind::CapFilm, g, 1e-9, serial, path, 532), r(533), r(534), r(535), pt(PartKind::ResistorTempco, g, 1e3, serial, path, 536)],
            z: [0.0; 4],
            y4: 0.0,
            fc: 1000.0,
            skew: 1.0,
            res: 0.0,
            track: 0.0,
            w: POLE_WEIGHTS[0],
        }
    }
    /// The network's weights for a response with these three resistors (each over nominal): the first sets the
    /// first stage's share, the second the second stage's, the third the last two.
    pub fn weights(mode: usize, r: [f32; 3]) -> [f32; 5] {
        let w = POLE_WEIGHTS[mode.min(7)];
        [w[0], w[1] / r[0], w[2] / r[1], w[3] / r[2], w[4] / r[2]]
    }
    /// (the corner over the knob's, the second pair of stages against the first, the three mix resistors over
    /// nominal). The tempco resistor takes out the 1/T of the stages as far as it is the part it should be.
    pub fn derive(&self, u: &Upd) -> (f32, f32, [f32; 3]) {
        let gm = |o: usize| 1.0 + 0.25 * (self.p[o].state(u.env, u.th.q1, 0.0).value - 1.0);
        let heat = gm_heat(u) * drift(&self.p[6], u, u.th.q1);
        // the network's resistors warm up together: only what one has that a perfect one has not unbalances it
        let net = |r: usize| self.p[r].state(u.env, u.th.res, 0.0).value / self.p[r].ideal().state(u.env, u.th.res, 0.0).value;
        (gm(0) / ratio(&self.p[2], u, u.th.res) * heat, gm(1) / gm(0), [net(3), net(4), net(5)])
    }
}
impl BlockImpl for PoleMix {
    parts_impl!(7);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        let (f, skew, r) = self.derive(u);
        self.fc = exp_map(k[0], 20.0, 18_000.0) * f;
        self.skew = skew;
        self.res = k[1] * 4.3;
        self.w = PoleMix::weights((k[2] * 7.0).round() as usize, r);
        self.track = k[3];
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let fc = self.fc * (i[1][n - 1] + self.track * i[3][n - 1]).clamp(-8.0, 8.0).exp2();
        let (g1, g2) = (g_of(fc, c.sr), g_of(fc * self.skew, c.sr));
        let big = [g1 / (1.0 + g1), g1 / (1.0 + g1), g2 / (1.0 + g2), g2 / (1.0 + g2)];
        let res = (self.res + 0.43 * i[2][n - 1]).clamp(0.0, 4.6);
        for s in 0..n {
            let mut t = [0.0f32; 5];
            // the input stage is the only one that clips: the rest of the loop is polite
            t[0] = 6.0 * ((i[0][s] - res * self.y4) / 6.0).tanh();
            for j in 0..4 {
                let v = (t[j] - self.z[j]) * big[j];
                t[j + 1] = v + self.z[j];
                self.z[j] = flush(t[j + 1] + v);
            }
            self.y4 = t[4];
            o[0][s] = (0..5).map(|j| self.w[j] * t[j]).sum::<f32>().clamp(-RAIL_V, RAIL_V);
        }
    }
    fn metric(&self, u: &Upd, k: &[f32; MAXK]) -> f32 {
        // the bass that leaks through a response that should have none (HP12's weights at DC), percent
        let w = PoleMix::weights(5, self.derive(u).2);
        let _ = k;
        100.0 * (w[0] + w[1] + w[2])
    }
    fn reset(&mut self) {
        self.z = [0.0; 4];
        self.y4 = 0.0;
    }
}

// ---- FORMANT-3: three resonant cells side by side, tuned from a table of vowels, after a stage that clips ----
pub const VOWELS: [&str; 5] = ["OO", "OH", "AH", "EH", "EE"];
/// The three formants of each vowel, hertz (textbook averages; AH is the catalogue's 700 / 1100 / 2500).
pub const VOWEL_HZ: [[f32; 3]; 5] = [[300.0, 870.0, 2250.0], [450.0, 800.0, 2500.0], [700.0, 1100.0, 2500.0], [530.0, 1850.0, 2500.0], [270.0, 2300.0, 3000.0]];
#[derive(Clone)]
pub struct Formant {
    path: u32,
    p: [Part; 5],
    sv: [Loop2; 3],
    cap: [f32; 3],
    vowel: f32,
    last_vowel: f32,
    spread: f32,
    damp: f32,
    drive: f32,
    off: f32,
    scratch: f32,
    crackle: f32,
    hiss: Hiss,
}
impl Formant {
    pub fn new(serial: u32, path: u32) -> Formant {
        let g = Grade::Standard;
        let c = |nominal: f32, k: u32| pt(PartKind::CapCeramic, g, nominal, serial, path, k);
        Formant {
            path,
            p: [c(22e-9, 540), c(10e-9, 541), c(4.7e-9, 542), pt(PartKind::Pot, g, 100e3, serial, path, 543), pt(PartKind::OpAmp, g, 4e6, serial, path, 544)],
            sv: [Loop2::default(); 3],
            cap: [1.0; 3],
            vowel: 0.5,
            last_vowel: f32::NAN,
            spread: 0.5,
            damp: 0.2,
            drive: 1.0,
            off: 0.0,
            scratch: 0.0,
            crackle: 0.0,
            hiss: Hiss::new(serial ^ path ^ 0xF03A),
        }
    }
    /// The three formants for a VOWEL and SPREAD setting, hertz, before the parts move them: the table read
    /// between its entries, the outer two pushed away from or pulled toward the middle one by SPREAD.
    pub fn formants(vowel: f32, spread: f32) -> [f32; 3] {
        let at = vowel.clamp(0.0, 1.0) * 4.0;
        let (j, fr) = ((at as usize).min(3), at - (at as usize).min(3) as f32);
        let f: [f32; 3] = std::array::from_fn(|n| VOWEL_HZ[j][n] * (VOWEL_HZ[j + 1][n] / VOWEL_HZ[j][n]).powf(fr));
        let e = 2.0 * spread.clamp(0.0, 1.0);
        [f[1] * (f[0] / f[1]).powf(e), f[1], f[1] * (f[2] / f[1]).powf(e)]
    }
    /// The Q of a cell whose 3 dB bandwidth is `oct` octaves.
    pub fn q_of(oct: f32) -> f32 {
        1.0 / (2.0 * (0.5 * std::f32::consts::LN_2 * oct).sinh())
    }
    /// The bandwidth the Q knob asks for, octaves: a half to an eighth.
    pub fn knob_octaves(k: f32) -> f32 {
        0.5 * 0.25f32.powf(k.clamp(0.0, 1.0))
    }
    /// The three cells' capacitors over nominal: each formant is off its vowel by its own capacitor.
    pub fn derive(&self, u: &Upd) -> [f32; 3] {
        std::array::from_fn(|n| ratio(&self.p[n], u, u.th.res))
    }
}
impl BlockImpl for Formant {
    parts_impl!(5);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        self.cap = self.derive(u);
        self.vowel = k[0];
        self.spread = k[1];
        self.damp = 1.0 / Formant::q_of(Formant::knob_octaves(k[2]));
        self.drive = exp_map(k[3], 0.5, 8.0);
        self.off = 100.0 * self.p[4].state(u.env, u.th.q1, 0.0).aux[0];
        // a worn track crackles while the wiper moves over it
        let w = self.p[3].wear_eff(u.env.age);
        if self.last_vowel.is_finite() && (k[0] - self.last_vowel).abs() > 1e-4 {
            self.scratch = w * w;
        }
        self.last_vowel = k[0];
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let f = Formant::formants(self.vowel + 0.1 * i[3][n - 1], self.spread);
        let g: [f32; 3] = std::array::from_fn(|j| {
            let cv = if j < 2 { i[1 + j][n - 1] } else { 0.0 };
            g_of(f[j] / self.cap[j] * cv.clamp(-6.0, 6.0).exp2(), c.sr)
        });
        let rest = 5.0 * (self.off * 0.2).tanh();
        let fade = k_of(0.03, c.sr);
        for s in 0..n {
            if self.scratch > 1e-4 {
                if self.hiss.uni() > 0.98 {
                    self.crackle = self.scratch * 2.0 * self.hiss.uni();
                }
                self.scratch -= self.scratch * fade;
                self.crackle *= 0.9;
            } else {
                self.crackle = 0.0;
            }
            // the stage before the cells clips: a driven formant filter honks like a horn
            let x = 5.0 * ((i[0][s] * self.drive + self.off) * 0.2).tanh() - rest + self.crackle;
            let mut y = 0.0;
            for j in 0..3 {
                y += self.damp * self.sv[j].tick(x, g[j], self.damp).1;
            }
            o[0][s] = y.clamp(-RAIL_V, RAIL_V);
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        // how far the worst formant is off its vowel, cents
        self.derive(u).iter().map(|c| -1200.0 * c.log2()).fold(0.0f32, |m, c| if c.abs() > m.abs() { c } else { m })
    }
    fn reset(&mut self) {
        self.sv = [Loop2::default(); 3];
        (self.scratch, self.crackle) = (0.0, 0.0);
    }
}

// ---- FUNC GEN: a capacitor charged and discharged by two currents, and a comparator that says when it is full.
// Envelope, cycling LFO, slew limiter, divider ----
/// The shortest and longest slope of a knob, seconds from 0 to 10 V.
pub const FUNC_MIN_S: f32 = 0.010;
pub const FUNC_MAX_S: f32 = 10.0;
/// How long a new and a worn-out timing capacitor hold their charge (time constant, seconds). Assumed.
pub const FUNC_HOLD_NEW_S: f32 = 2000.0;
pub const FUNC_HOLD_WORN_S: f32 = 20.0;
/// How much faster the current sources run per kelvin. Assumed (the catalogue's "several percent per 10 K").
pub const FUNC_RATE_PER_K: f32 = 0.004;
#[derive(Clone)]
pub struct FuncGen {
    path: u32,
    p: [Part; 4],
    y: f32,
    rising: bool,
    trig: Trig,
    rate: [f32; 2],
    leak: f32,
    top: f32,
    time: [f32; 2],
    curve: f32,
    cycle: bool,
}
impl FuncGen {
    pub fn new(serial: u32, path: u32) -> FuncGen {
        let g = Grade::Standard;
        FuncGen {
            path,
            p: [pt(PartKind::CapFilm, g, 100e-9, serial, path, 550), pt(PartKind::Bjt, g, 1.0, serial, path, 551), pt(PartKind::Bjt, g, 1.0, serial, path, 552), pt(PartKind::OpAmp, g, 4e6, serial, path, 553)],
            y: 0.0,
            rising: false,
            trig: Trig::default(),
            rate: [1.0; 2],
            leak: 0.0,
            top: 10.0,
            time: [0.1; 2],
            curve: 0.0,
            cycle: false,
        }
    }
    /// (the rise's and the fall's speed over the knob's, the capacitor's leak as 1 / seconds, the voltage at which
    /// the comparator says "full")
    pub fn derive(&self, u: &Upd) -> ([f32; 2], f32, f32) {
        let heat = 1.0 + FUNC_RATE_PER_K * (u.env.t_amb - 25.0);
        let cap = ratio(&self.p[0], u, u.th.res);
        let src = |q: usize| (1.0 + 0.05 * self.p[q].draw * u.env.chaos) * (1.0 - 0.05 * self.p[q].wear_eff(u.env.age));
        let w = self.p[0].wear_eff(u.env.age);
        let leak = 1.0 / FUNC_HOLD_NEW_S + w * w / FUNC_HOLD_WORN_S;
        ([heat * src(1) / cap, heat * src(2) / cap], leak, 9.99 + 10.0 * self.p[3].state(u.env, u.th.q1, 0.0).aux[0])
    }
    /// The seconds a knob stands for.
    pub fn knob_s(k: f32) -> f32 {
        exp_map(k, FUNC_MIN_S, FUNC_MAX_S)
    }
}
impl BlockImpl for FuncGen {
    parts_impl!(4);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        (self.rate, self.leak, self.top) = self.derive(u);
        self.time = [FuncGen::knob_s(k[0]), FuncGen::knob_s(k[1])];
        self.curve = (k[2] - 0.5) * 2.0;
        self.cycle = k[3] >= 0.5;
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        // a volt on RISE or FALL halves that slope's time
        let step = |j: usize| (10.0 * self.rate[j] * i[2 + j][n - 1].clamp(-8.0, 8.0).exp2() / (self.time[j] * c.sr)).min(5.0);
        let (up, down) = (step(0), step(1));
        let leak = self.leak / c.sr;
        for s in 0..n {
            // a trigger while it is still rising is ignored: that is what makes it a divider
            if (self.trig.rose(i[1][s]) || (self.cycle && self.y <= 0.02)) && !self.rising {
                self.rising = true;
            }
            let target = if self.rising { 10.0 } else { i[0][s].clamp(-10.0, 10.0) };
            let bend = (self.curve * 3.0 * ((self.y * 0.1).clamp(0.0, 1.0) - 0.5)).exp2();
            self.y -= self.y * leak;
            self.y = if self.y < target { (self.y + up * bend).min(target) } else { (self.y - down * bend).max(target) };
            if self.rising && self.y >= self.top {
                self.rising = false;
            }
            o[0][s] = self.y;
            o[1][s] = if !self.rising && self.y > 0.05 { 10.0 } else { 0.0 };
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        100.0 * (self.derive(u).0[0] - 1.0)
    }
    fn reset(&mut self) {
        (self.y, self.rising, self.trig) = (0.0, false, Trig::default());
    }
}

// ---- ENV FOLLOW: a rectifier, a smoothing lag, a capacitor that holds the peaks, a comparator ----
/// What the rectifier cannot see at 25 C, volts at the jack after GAIN, and how it grows per kelvin of cold
/// (the diodes' drop over the op-amp's gain). Assumed.
pub const FOLLOW_DEAD_V: f32 = 0.05;
pub const FOLLOW_DEAD_PER_K: f32 = 0.03;
#[derive(Clone)]
pub struct EnvFollow {
    path: u32,
    p: [Part; 4],
    lag: f32,
    hold: f32,
    gate: bool,
    dead: f32,
    neg: f32,
    rel: f32,
    gain: f32,
    att_s: f32,
    rel_s: f32,
    thresh: f32,
}
impl EnvFollow {
    pub fn new(serial: u32, path: u32) -> EnvFollow {
        let g = Grade::Standard;
        EnvFollow {
            path,
            p: [pt(PartKind::Diode, g, 0.6, serial, path, 560), pt(PartKind::Diode, g, 0.6, serial, path, 561), pt(PartKind::OpAmp, g, 4e6, serial, path, 562), pt(PartKind::CapElectro, g, 1e-6, serial, path, 563)],
            lag: 0.0,
            hold: 0.0,
            gate: false,
            dead: FOLLOW_DEAD_V,
            neg: 1.0,
            rel: 1.0,
            gain: 1.0,
            att_s: 0.01,
            rel_s: 0.1,
            thresh: 1.0,
        }
    }
    /// (the dead zone in volts, the negative half-wave's gain against the positive one's, the release time over
    /// the knob's). A slow, worn op-amp and cold diodes widen the dead zone; unequal diodes make the two halves
    /// unequal; the hold capacitor's value and its leak set how long it really holds.
    pub fn derive(&self, u: &Upd) -> (f32, f32, f32) {
        let (d1, d2) = (self.p[0].state(u.env, 0.0, 0.0).value, self.p[1].state(u.env, 0.0, 0.0).value);
        let cold = (1.0 + FOLLOW_DEAD_PER_K * (25.0 - u.env.t_amb)).max(0.2);
        let dead = FOLLOW_DEAD_V * cold * (0.5 * (d1 + d2) / 0.6) * (1.0 + 2.0 * self.p[2].wear_eff(u.env.age));
        (dead, 1.0 + 2.0 * (d1 - d2) / (d1 + d2), ratio(&self.p[3], u, 0.0) / (1.0 + 2.0 * self.p[3].wear_eff(u.env.age)))
    }
    pub fn knob_attack_s(k: f32) -> f32 {
        exp_map(k, 0.001, 0.1)
    }
    pub fn knob_release_s(k: f32) -> f32 {
        exp_map(k, 0.01, 2.0)
    }
}
impl BlockImpl for EnvFollow {
    parts_impl!(4);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        (self.dead, self.neg, self.rel) = self.derive(u);
        self.gain = exp_map(k[0], 0.1, 10.0);
        self.att_s = EnvFollow::knob_attack_s(k[1]);
        self.rel_s = EnvFollow::knob_release_s(k[2]);
        self.thresh = 0.1 + 9.9 * k[3];
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        // ATTACK is the time to 90 % of a step: 2.3 time constants of the lag
        let (ka, kr) = (k_of(self.att_s / std::f32::consts::LN_10, c.sr), k_of(self.rel_s * self.rel, c.sr));
        for s in 0..n {
            let x = i[0][s] * self.gain;
            let rect = (if x >= 0.0 { x } else { -x * self.neg } - self.dead).max(0.0);
            self.lag = flush(self.lag + (rect - self.lag) * ka);
            // the mean of a rectified sine is 2/pi of its peak: scaled so a 5 V sine gives 10 V
            let v = self.lag * PI;
            self.hold = if v > self.hold { v } else { flush(self.hold - self.hold * kr) };
            let env = self.hold.min(10.5);
            self.gate = env > if self.gate { 0.9 * self.thresh } else { self.thresh };
            o[0][s] = env;
            o[1][s] = if self.gate { 10.0 } else { 0.0 };
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        1000.0 * self.derive(u).0
    }
    fn reset(&mut self) {
        (self.lag, self.hold, self.gate) = (0.0, 0.0, false);
    }
}
