//! Catalogue blocks 23 to 30: sequencing, logic, random and control (SEQ-8, CLOCK, SHIFT REG, COMPARATOR, LOGIC,
//! RAND VOLT, ACCENT, PROXIMITY). Original designs after textbook topologies. All but COMPARATOR and ACCENT are one
//! for the whole patch, so a clock and a sequencer run whether or not a key is held.
use super::blocks::*;
use super::blocks5::{drift, flush, k_of, parts_impl, ratio, Trig};
use super::model::noise::Hiss;
use super::model::{Grade, Part, PartKind};
use std::f32::consts::PI;

// ---- SEQ-8: a counter steps through eight voltages. A block has six knobs, so the eight steps are four pots read
// twice: steps 5 to 8 are steps 1 to 4 moved by the ROW 2 pot ----
/// The span of a step pot and of ROW 2, volts either side of the middle.
pub const SEQ_SPAN_V: f32 = 2.0;
/// How much of the next step's voltage leaks into a step (through the summing network), and the jump of a worn-out
/// wiper each time its step is read, volts per volt of span (one sigma). Assumed.
pub const SEQ_CROSSTALK: f32 = 0.002;
pub const SEQ_WIPER_V: f32 = 0.004;
#[derive(Clone)]
pub struct Seq8 {
    path: u32,
    p: [Part; 6],
    step: usize,
    clock: Trig,
    reset: Trig,
    held: f32,
    hiss: Hiss,
    volts: [f32; 8],
    jump: [f32; 4],
    off: f32,
    len: usize,
}
impl Seq8 {
    pub fn new(serial: u32, path: u32) -> Seq8 {
        let pot = |k: u32| pt(PartKind::Pot, Grade::Standard, 100e3, serial, path, 800 + k);
        Seq8 { path, p: [pot(0), pot(1), pot(2), pot(3), pot(4), pt(PartKind::OpAmp, Grade::Standard, 4e6, serial, path, 805)], step: 0, clock: Trig::default(), reset: Trig::default(), held: 0.0, hiss: Hiss::new(serial ^ path ^ 0x5E08), volts: [0.0; 8], jump: [0.0; 4], off: 0.0, len: 8 }
    }
    /// The eight step voltages for these knob positions with perfect pots.
    pub fn steps(k: &[f32; MAXK]) -> [f32; 8] {
        std::array::from_fn(|j| 2.0 * SEQ_SPAN_V * (k[j % 4] - 0.5) + if j >= 4 { 2.0 * SEQ_SPAN_V * (k[4] - 0.5) } else { 0.0 })
    }
    /// The number of steps the LENGTH knob asks for, 1 to 8.
    pub fn knob_len(k: f32) -> usize {
        1 + (k.clamp(0.0, 1.0) * 7.0).round() as usize
    }
    /// (the eight voltages as this unit's pots give them, each step pot's jump in volts when its step is read,
    /// the summing amplifier's offset). A pot's taper error is largest mid-travel; a worn track makes the wiper
    /// land somewhere else every time.
    pub fn derive(&self, u: &Upd, k: &[f32; MAXK]) -> ([f32; 8], [f32; 4], f32) {
        let pos = |j: usize| {
            let e = self.p[j].state(u.env, 0.0, 0.0).aux[1] * self.p[j].draw * u.env.chaos;
            (k[j] * (1.0 + e * (PI * k[j]).sin())).clamp(0.0, 1.0)
        };
        let mut kk = *k;
        for j in 0..5 {
            kk[j] = pos(j);
        }
        let ideal = Seq8::steps(&kk);
        let volts = std::array::from_fn(|j| ideal[j] + SEQ_CROSSTALK * (ideal[(j + 1) % 8] - ideal[j]));
        let jump = std::array::from_fn(|j| {
            let w = self.p[j].wear_eff(u.env.age);
            2.0 * SEQ_SPAN_V * SEQ_WIPER_V * w * w * u.env.chaos
        });
        (volts, jump, self.p[5].state(u.env, u.th.q1, 0.0).aux[0])
    }
}
impl BlockImpl for Seq8 {
    parts_impl!(6);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        (self.volts, self.jump, self.off) = self.derive(u, k);
        self.len = Seq8::knob_len(k[5]);
        if self.step >= self.len {
            self.step = 0;
        }
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, _c: &Ctx) {
        for s in 0..n {
            let mut moved = false;
            if self.reset.rose(i[1][s]) {
                self.step = 0;
                moved = true;
            } else if self.clock.rose(i[0][s]) {
                // DIR high counts backwards
                self.step = if i[2][s] > 2.5 { (self.step + self.len - 1) % self.len } else { (self.step + 1) % self.len };
                moved = true;
            }
            if moved {
                self.held = self.jump[self.step % 4] * self.hiss.gauss();
            }
            let high = i[0][s] > 2.5;
            o[0][s] = self.volts[self.step] + self.held + self.off;
            o[1][s] = if high { 10.0 } else { 0.0 };
            o[2][s] = if high && self.step == 0 { 10.0 } else { 0.0 };
        }
    }
    fn metric(&self, u: &Upd, k: &[f32; MAXK]) -> f32 {
        // the worst step against what perfect pots would give, millivolts
        let (v, jump, off) = self.derive(u, k);
        let ideal = Seq8::steps(k);
        (0..8).map(|j| 1000.0 * (v[j] + off - ideal[j] - SEQ_CROSSTALK * (ideal[(j + 1) % 8] - ideal[j])).abs() + 1000.0 * jump[j % 4]).fold(0.0f32, f32::max)
    }
    fn reset(&mut self) {
        (self.step, self.clock, self.reset, self.held) = (0, Trig::default(), Trig::default(), 0.0);
    }
}

// ---- CLOCK: a capacitor charged through the TEMPO pot until a comparator trips. Not a crystal: it drifts a
// little with the room, and no two periods are quite the same ----
/// The tempo at the two ends of the knob, beats per minute.
pub const CLOCK_BPM: [f32; 2] = [40.0, 240.0];
/// The period's jitter with a new comparator (one sigma, a fraction of the period) and how many times more a
/// worn-out one has. Assumed.
pub const CLOCK_JITTER: f32 = 0.0003;
pub const CLOCK_JITTER_WEAR: f32 = 10.0;
#[derive(Clone)]
pub struct Clock {
    path: u32,
    p: [Part; 3],
    /// where in the pair of beats it is, 0..2
    ph: f64,
    beat: u32,
    run: bool,
    wobble: f32,
    hiss: Hiss,
    rate: f32,
    jitter: f32,
    bpm: f32,
    swing: f32,
    width: f32,
}
impl Clock {
    pub fn new(serial: u32, path: u32) -> Clock {
        let g = Grade::Standard;
        Clock { path, p: [pt(PartKind::CapFilm, g, 1e-6, serial, path, 810), pt(PartKind::ResistorMetal, g, 100e3, serial, path, 811), pt(PartKind::OpAmp, g, 4e6, serial, path, 812)], ph: 0.0, beat: 0, run: false, wobble: 0.0, hiss: Hiss::new(serial ^ path ^ 0xC10C), rate: 1.0, jitter: CLOCK_JITTER, bpm: 120.0, swing: 0.5, width: 0.5 }
    }
    pub fn knob_bpm(k: f32) -> f32 {
        exp_map(k, CLOCK_BPM[0], CLOCK_BPM[1])
    }
    /// The knob position for a tempo.
    pub fn bpm_knob(bpm: f32) -> f32 {
        (bpm / CLOCK_BPM[0]).ln() / (CLOCK_BPM[1] / CLOCK_BPM[0]).ln()
    }
    /// The share of a pair of beats the first one takes for a SWING setting: a half to three quarters.
    pub fn knob_swing(k: f32) -> f32 {
        0.5 + 0.25 * k.clamp(0.0, 1.0)
    }
    /// (the rate over the knob's, the jitter as a fraction of the period). The tempo is set up at the factory:
    /// what the capacitor and the resistor have drifted since moves it. A sagging supply adds jitter.
    pub fn derive(&self, u: &Upd) -> (f32, f32) {
        let sag = (1.0 - u.rail.ratio).abs();
        (1.0 / (drift(&self.p[0], u, RISE_CAL_K) * drift(&self.p[1], u, RISE_CAL_K)), u.env.chaos * (CLOCK_JITTER * (1.0 + CLOCK_JITTER_WEAR * self.p[2].wear_eff(u.env.age)) + 0.02 * sag))
    }
}
impl BlockImpl for Clock {
    parts_impl!(3);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        (self.rate, self.jitter) = self.derive(u);
        self.bpm = Clock::knob_bpm(k[0]);
        self.swing = Clock::knob_swing(k[1]);
        self.width = 0.05 + 0.9 * k[2];
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        // a volt on RATE doubles the tempo
        let inc = (self.bpm / 60.0 * self.rate * i[0][n - 1].clamp(-6.0, 6.0).exp2() / c.sr) as f64;
        // where the second beat of a pair starts
        let second = 2.0 * self.swing as f64;
        for s in 0..n {
            let run = i[1][s] > 2.5;
            if run && !self.run {
                // the first beat comes with the start
                (self.ph, self.beat, self.wobble) = (0.0, 0, 0.0);
            }
            self.run = run;
            if !run {
                o[0][s] = 0.0;
                o[1][s] = 0.0;
                o[2][s] = 0.0;
                continue;
            }
            // which beat of the pair, how long it is and how far into it
            let (odd, len, at) = if self.ph < second { (0, second, self.ph) } else { (1, 2.0 - second, self.ph - second) };
            let frac = (at / len) as f32;
            o[0][s] = if frac < self.width { 10.0 } else { 0.0 };
            let half = (2.0 * frac).fract();
            o[1][s] = if half < self.width { 10.0 } else { 0.0 };
            o[2][s] = if (self.beat + odd) % 4 == 0 && frac < self.width { 10.0 } else { 0.0 };
            self.ph += inc * (1.0 + self.wobble) as f64;
            let now_odd = if self.ph < second { 0 } else { 1 };
            if self.ph >= 2.0 {
                self.ph -= 2.0;
                self.beat = (self.beat + 2) % 4;
            }
            if now_odd != odd || self.ph < inc {
                // every period trips the comparator at a slightly different point
                self.wobble = self.jitter * self.hiss.gauss();
            }
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        100.0 * (self.derive(u).0 - 1.0)
    }
    fn reset(&mut self) {
        (self.ph, self.beat, self.run, self.wobble) = (0.0, 0, false, 0.0);
    }
}

// ---- SHIFT REG: three sample-and-holds in a row. Every clock each takes what the one before it held ----
/// What a new switch adds to a stage each time it closes, volts, and the droop of a new hold capacitor with DROOP
/// at zero, volts per second. Assumed.
pub const SHIFT_INJECT_V: f32 = 0.0005;
pub const SHIFT_LEAK_V_S: f32 = 0.001;
/// The droop at the top of the DROOP knob, volts per second.
pub const SHIFT_DROOP_V_S: f32 = 0.1;
#[derive(Clone)]
pub struct ShiftReg {
    path: u32,
    p: [Part; 5],
    v: [f32; 3],
    clock: Trig,
    inject: f32,
    droop: [f32; 3],
    fb: f32,
}
impl ShiftReg {
    pub fn new(serial: u32, path: u32) -> ShiftReg {
        let g = Grade::Standard;
        let c = |k: u32| pt(PartKind::CapFilm, g, 10e-9, serial, path, 820 + k);
        ShiftReg { path, p: [c(0), c(1), c(2), pt(PartKind::Jfet, g, 1.0, serial, path, 823), pt(PartKind::OpAmp, g, 4e6, serial, path, 824)], v: [0.0; 3], clock: Trig::default(), inject: SHIFT_INJECT_V, droop: [0.0; 3], fb: 0.0 }
    }
    /// (the charge each closing of a switch adds, in volts; each stage's droop in volts per second with DROOP at
    /// `knob`). The droop is the buffer's bias current into the capacitor: a smaller capacitor and a worn buffer
    /// droop faster.
    pub fn derive(&self, u: &Upd, knob: f32) -> (f32, [f32; 3]) {
        let leak = self.p[4].state(u.env, u.th.q1, 0.0).aux[1] / 50e-9;
        (SHIFT_INJECT_V * ratio(&self.p[3], u, 0.0), std::array::from_fn(|j| (SHIFT_LEAK_V_S * leak + SHIFT_DROOP_V_S * knob) / ratio(&self.p[j], u, 0.0)))
    }
}
impl BlockImpl for ShiftReg {
    parts_impl!(5);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        (self.inject, self.droop) = self.derive(u, k[1]);
        self.fb = k[0];
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        for s in 0..n {
            if self.clock.rose(i[1][s]) {
                // the last stage back into the first with FEEDBACK
                let x = (i[0][s] + self.fb * self.v[2]).clamp(-10.0, 10.0);
                self.v = [x + self.inject, self.v[0] + self.inject, self.v[1] + self.inject];
            }
            for j in 0..3 {
                self.v[j] = (self.v[j] - self.droop[j] / c.sr).max(-10.0);
                o[j][s] = self.v[j];
            }
        }
    }
    fn metric(&self, u: &Upd, k: &[f32; MAXK]) -> f32 {
        // the droop of the first stage, millivolts per second
        1000.0 * self.derive(u, k[1]).1[0]
    }
    fn reset(&mut self) {
        (self.v, self.clock) = ([0.0; 3], Trig::default());
    }
}

// ---- COMPARATOR: is A above B plus the threshold. With hysteresis, and a window ----
/// The comparator's own input noise new, volts rms, and how many times more a worn-out one has. Assumed.
pub const COMP_NOISE_V: f32 = 0.0002;
pub const COMP_NOISE_WEAR: f32 = 10.0;
#[derive(Clone)]
pub struct Comparator {
    path: u32,
    p: [Part; 2],
    high: bool,
    hiss: Hiss,
    off: f32,
    noise: f32,
    thresh: f32,
    hyst: f32,
    window: f32,
}
impl Comparator {
    pub fn new(serial: u32, path: u32) -> Comparator {
        let g = Grade::Standard;
        Comparator { path, p: [pt(PartKind::OpAmp, g, 4e6, serial, path, 830), pt(PartKind::ResistorMetal, g, 100e3, serial, path, 831)], high: false, hiss: Hiss::new(serial ^ path ^ 0xC0A9), off: 0.0, noise: 0.0, thresh: 0.0, hyst: 0.05, window: 1.0 }
    }
    /// The threshold a knob position asks for, volts: 5 V either side of the middle.
    pub fn knob_v(k: f32) -> f32 {
        10.0 * (k - 0.5)
    }
    /// (the input offset in volts, the input noise in volts rms, the hysteresis over the knob's). The offset
    /// creeps with temperature, each unit's its own way (10 microvolts per kelvin at most, assumed).
    pub fn derive(&self, u: &Upd) -> (f32, f32, f32) {
        let st = self.p[0].state(u.env, u.th.q1, 0.0);
        (st.aux[0] + 10e-6 * self.p[0].draw2 * u.env.chaos * (u.env.t_amb - 25.0), u.env.chaos * COMP_NOISE_V * (1.0 + COMP_NOISE_WEAR * self.p[0].wear_eff(u.env.age)), ratio(&self.p[1], u, 0.0))
    }
}
impl BlockImpl for Comparator {
    parts_impl!(2);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        let (off, noise, h) = self.derive(u);
        (self.off, self.noise) = (off, noise);
        self.thresh = Comparator::knob_v(k[0]);
        self.hyst = k[1] * h;
        self.window = 5.0 * k[2];
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, _c: &Ctx) {
        for s in 0..n {
            let d = i[0][s] - i[1][s] - self.thresh + self.off + if self.noise > 0.0 { self.noise * self.hiss.gauss() } else { 0.0 };
            // once high it stays high until the input is the hysteresis under the threshold
            self.high = d > if self.high { -self.hyst } else { 0.0 };
            o[0][s] = if self.high { 10.0 } else { 0.0 };
            o[1][s] = if self.high { 0.0 } else { 10.0 };
            o[2][s] = if d.abs() < self.window { 10.0 } else { 0.0 };
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        1000.0 * self.derive(u).0
    }
    fn reset(&mut self) {
        self.high = false;
    }
}

// ---- LOGIC: two inputs read as high or low by a logic chip, and its AND, OR and XOR of them ----
/// The threshold range of the knob, volts: always between the 1 V that is surely low and the 3 V that is surely high.
pub const LOGIC_THRESH_V: [f32; 2] = [1.4, 2.6];
#[derive(Clone)]
pub struct Logic {
    path: u32,
    p: [Part; 1],
    chip: f32,
    thresh: f32,
    invert: bool,
}
impl Logic {
    pub fn new(serial: u32, path: u32) -> Logic {
        Logic { path, p: [pt(PartKind::Jfet, Grade::Standard, 1.0, serial, path, 840)], chip: 1.0, thresh: 2.0, invert: false }
    }
    /// The chip's threshold over the knob's: it follows the supply, and each chip's is a little its own (a
    /// quarter of the part's spread, assumed).
    pub fn derive(&self, u: &Upd) -> f32 {
        (u.rail.ratio * (1.0 + 0.25 * (ratio(&self.p[0], u, 0.0) - 1.0))).clamp(0.75, 1.15)
    }
}
impl BlockImpl for Logic {
    parts_impl!(1);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        self.chip = self.derive(u);
        self.thresh = (LOGIC_THRESH_V[0] + (LOGIC_THRESH_V[1] - LOGIC_THRESH_V[0]) * k[0]) * self.chip;
        self.invert = k[1] >= 0.5;
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, _c: &Ctx) {
        let v = |on: bool| if on != self.invert { 10.0 } else { 0.0 };
        for s in 0..n {
            let (a, b) = (i[0][s] > self.thresh, i[1][s] > self.thresh);
            o[0][s] = v(a && b);
            o[1][s] = v(a || b);
            o[2][s] = v(a != b);
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        100.0 * (self.derive(u) - 1.0)
    }
}

// ---- RAND VOLT: a noise source, a sample-and-hold for the steps, a slow filter for the wandering voltage ----
/// The rate at the two ends of the knob, hertz.
pub const RAND_HZ: [f32; 2] = [0.1, 50.0];
/// How long its own clock keeps quiet after an edge on CLOCK, seconds.
pub const RAND_YIELD_S: f32 = 2.0;
#[derive(Clone)]
pub struct RandVolt {
    path: u32,
    p: [Part; 3],
    step: f32,
    lp: [f32; 2],
    ph: f32,
    quiet: f32,
    pulse: f32,
    clock: Trig,
    hiss: Hiss,
    level: f32,
    droop: f32,
    rate: f32,
    spread: f32,
    corr: f32,
}
impl RandVolt {
    pub fn new(serial: u32, path: u32) -> RandVolt {
        let g = Grade::Standard;
        RandVolt { path, p: [pt(PartKind::Bjt, g, 1.0, serial, path, 850), pt(PartKind::CapFilm, g, 10e-9, serial, path, 851), pt(PartKind::OpAmp, g, 4e6, serial, path, 852)], step: 0.0, lp: [0.0; 2], ph: 0.0, quiet: 0.0, pulse: 0.0, clock: Trig::default(), hiss: Hiss::new(serial ^ path ^ 0x7A2D), level: 1.0, droop: 0.0, rate: 2.0, spread: 1.0, corr: 0.0 }
    }
    pub fn knob_hz(k: f32) -> f32 {
        exp_map(k, RAND_HZ[0], RAND_HZ[1])
    }
    /// (the noise source's level over new, the held step's droop in volts per second). A tired noise transistor
    /// gives less: the range shrinks. The hold capacitor leaks downward.
    pub fn derive(&self, u: &Upd) -> (f32, f32) {
        (1.0 - 0.4 * self.p[0].wear_eff(u.env.age), 0.001 * self.p[2].state(u.env, u.th.q1, 0.0).aux[1] / 50e-9 / ratio(&self.p[1], u, 0.0))
    }
}
impl BlockImpl for RandVolt {
    parts_impl!(3);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        (self.level, self.droop) = self.derive(u);
        self.rate = RandVolt::knob_hz(k[0]);
        self.spread = k[1];
        self.corr = 0.9 * k[2];
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let hz = (self.rate * i[1][n - 1].clamp(-6.0, 6.0).exp2()).min(0.25 * c.sr);
        let range = 5.0 * self.spread * self.level;
        // the wandering voltage: noise through two lags at the rate
        let k = k_of(1.0 / (2.0 * PI * hz), c.sr);
        // (white noise through two such lags keeps this share of its level)
        let make_up = (4.0 / k.max(1e-6)).sqrt().min(400.0);
        for s in 0..n {
            let mut tick = self.clock.rose(i[0][s]);
            if tick {
                self.quiet = RAND_YIELD_S * c.sr;
            } else if self.quiet > 0.0 {
                self.quiet -= 1.0;
            } else {
                self.ph += hz / c.sr;
                if self.ph >= 1.0 {
                    self.ph -= 1.0;
                    tick = true;
                }
            }
            if tick {
                // CORRELATION keeps a share of the last step and makes up the rest from the noise
                let fresh = range * self.hiss.uni();
                self.step = (self.corr * self.step + (1.0 - self.corr * self.corr).sqrt() * fresh).clamp(-10.0, 10.0);
                self.pulse = if self.hiss.uni() > 0.0 { 0.010 * c.sr } else { 0.0 };
            }
            self.step -= self.droop / c.sr;
            self.pulse -= 1.0;
            let white = range * 0.4 * self.hiss.gauss() * make_up;
            self.lp[0] = flush(self.lp[0] + (white - self.lp[0]) * k);
            self.lp[1] = flush(self.lp[1] + (self.lp[0] - self.lp[1]) * k);
            o[0][s] = self.lp[1].clamp(-10.0, 10.0);
            o[1][s] = self.step;
            o[2][s] = if self.pulse > 0.0 { 10.0 } else { 0.0 };
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        100.0 * (self.derive(u).0 - 1.0)
    }
    fn reset(&mut self) {
        (self.step, self.lp, self.ph, self.quiet, self.pulse, self.clock) = (0.0, [0.0; 2], 0.0, 0.0, 0.0, Trig::default());
    }
}

// ---- ACCENT: on an accented note a capacitor is topped up through a diode and let down slowly: a fast extra sweep
// for the filter and a louder note. Accents close together find the capacitor still charged, and stack ----
/// The accent capacitor's memory at the two ends of DECAY, seconds, and the share of the gap to full that one
/// accent adds. Assumed (the catalogue marks this block as described from general knowledge).
pub const ACCENT_TAU_S: [f32; 2] = [0.08, 0.5];
pub const ACCENT_CHARGE: f32 = 0.35;
/// How full the capacitor can get, in single accents' worth: where stacking stops.
pub const ACCENT_FULL: f32 = 3.0;
/// The volts of sweep and the share of the level that full ACCENT AMT adds.
pub const ACCENT_SWEEP_V: f32 = 5.0;
pub const ACCENT_BOOST: f32 = 0.4;
#[derive(Clone)]
pub struct Accent {
    path: u32,
    p: [Part; 3],
    cap: f32,
    out: f32,
    on: bool,
    gate: Trig,
    tau: f32,
    charge: f32,
    amt: f32,
    link: f32,
}
impl Accent {
    pub fn new(serial: u32, path: u32) -> Accent {
        let g = Grade::Standard;
        Accent { path, p: [pt(PartKind::CapElectro, g, 1e-6, serial, path, 860), pt(PartKind::Diode, g, 0.6, serial, path, 861), pt(PartKind::Pot, g, 100e3, serial, path, 862)], cap: 0.0, out: 0.0, on: false, gate: Trig::default(), tau: 0.2, charge: ACCENT_CHARGE, amt: 0.5, link: 0.0 }
    }
    pub fn knob_tau_s(k: f32) -> f32 {
        exp_map(k, ACCENT_TAU_S[0], ACCENT_TAU_S[1])
    }
    /// (the capacitor's memory over the knob's, the charge one accent adds). A bigger capacitor remembers longer
    /// and each accent tops it up less; a leaky old one forgets sooner; a diode with more drop passes less.
    pub fn derive(&self, u: &Upd) -> (f32, f32) {
        let c = ratio(&self.p[0], u, 0.0);
        (c / (1.0 + 2.0 * self.p[0].wear_eff(u.env.age)), (ACCENT_CHARGE / c * (1.0 - (self.p[1].state(u.env, 0.0, 0.0).value - 0.6))).clamp(0.05, 0.9))
    }
}
impl BlockImpl for Accent {
    parts_impl!(3);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        let (mem, charge) = self.derive(u);
        self.tau = Accent::knob_tau_s(k[1]) * mem;
        self.charge = charge;
        self.amt = k[0] * (1.0 + self.p[2].state(u.env, 0.0, 0.0).aux[1] * self.p[2].draw * u.env.chaos);
        self.link = k[2];
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let k_down = k_of(self.tau, c.sr);
        // RES LINK rounds the sweep off: with the filter's resonance up it is a slower, smoother "wow"
        let k_edge = k_of(0.001 + 0.03 * self.link, c.sr);
        for s in 0..n {
            let high = i[0][s] > 2.5;
            if self.gate.rose(i[0][s]) {
                self.on = i[1][s] > 2.5;
                if self.on {
                    self.cap += (ACCENT_FULL * ACCENT_CHARGE - self.cap).max(0.0) * self.charge / (ACCENT_FULL * ACCENT_CHARGE);
                }
            }
            self.cap = flush(self.cap - self.cap * k_down);
            self.out = flush(self.out + (self.cap - self.out) * k_edge);
            o[0][s] = (i[2][s] + ACCENT_SWEEP_V * self.amt * self.out / ACCENT_CHARGE).clamp(-13.5, 13.5);
            o[1][s] = if high { 10.0 * (1.0 - ACCENT_BOOST + if self.on { ACCENT_BOOST * self.amt } else { 0.0 }) } else { 0.0 };
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        100.0 * (self.derive(u).0 - 1.0)
    }
    fn reset(&mut self) {
        (self.cap, self.out, self.on, self.gate) = (0.0, 0.0, false, Trig::default());
    }
}

// ---- PROXIMITY: two hand distances as two voltages. The block does not read the depth sensors itself: its HAND A
// and HAND B knobs are where the hands are, and a patch points two role controls at them so that the ASSIGN sheet
// can route the hand sensors there. What it adds is an antenna's curve, its drift, smoothing and a "near" gate ----
/// The distance at which a hand knob reads zero, centimetres: the sensor's full scale. Assumed (no depth sensor is
/// confirmed for the device).
pub const PROX_FULL_CM: f32 = 50.0;
/// The working span at the two ends of RANGE, centimetres.
pub const PROX_RANGE_CM: [f32; 2] = [10.0, 50.0];
/// How steep the antenna's curve is (the hand's capacitance goes as one over the distance, from this far off),
/// the sensor's noise as a fraction of full scale (one sigma), and the zero point's wander per percent of drift of
/// an antenna capacitor (a fraction of full scale). Assumed.
pub const PROX_ANTENNA: f32 = 0.15;
pub const PROX_NOISE: f32 = 0.004;
pub const PROX_ZERO_PER_PCT: f32 = 0.1;
/// The smoothing at the two ends of SMOOTH, seconds.
pub const PROX_SMOOTH_S: [f32; 2] = [0.0005, 0.05];
#[derive(Clone)]
pub struct Proximity {
    path: u32,
    p: [Part; 3],
    y: [f32; 2],
    near: bool,
    hiss: Hiss,
    hand: [f32; 2],
    zero: [f32; 2],
    noise: f32,
    range: f32,
    curve: f32,
    tau: f32,
}
impl Proximity {
    pub fn new(serial: u32, path: u32) -> Proximity {
        let g = Grade::Standard;
        Proximity { path, p: [pt(PartKind::CapFilm, g, 47e-12, serial, path, 870), pt(PartKind::CapFilm, g, 47e-12, serial, path, 871), pt(PartKind::OpAmp, g, 4e6, serial, path, 872)], y: [0.0; 2], near: false, hiss: Hiss::new(serial ^ path ^ 0x9805), hand: [0.0; 2], zero: [0.0; 2], noise: PROX_NOISE, range: 40.0, curve: 0.5, tau: 0.005 }
    }
    /// The knob position a hand at `cm` gives.
    pub fn knob_of_cm(cm: f32) -> f32 {
        (1.0 - cm / PROX_FULL_CM).clamp(0.0, 1.0)
    }
    pub fn knob_range_cm(k: f32) -> f32 {
        PROX_RANGE_CM[0] + (PROX_RANGE_CM[1] - PROX_RANGE_CM[0]) * k.clamp(0.0, 1.0)
    }
    pub fn knob_smooth_s(k: f32) -> f32 {
        exp_map(k, PROX_SMOOTH_S[0], PROX_SMOOTH_S[1])
    }
    /// The voltage for a hand knob: nothing at RANGE centimetres or further, 10 V at the device, a straight line
    /// with CURVE at zero and an antenna's ever steeper rise with it full up.
    pub fn volts(hand: f32, range_cm: f32, curve: f32) -> f32 {
        let cm = PROX_FULL_CM * (1.0 - hand);
        let x = (1.0 - cm / range_cm).clamp(0.0, 1.0);
        let a = PROX_ANTENNA;
        let antenna = (1.0 / (1.0 - x + a) - 1.0 / (1.0 + a)) / (1.0 / a - 1.0 / (1.0 + a));
        10.0 * (x + curve.clamp(0.0, 1.0) * (antenna - x))
    }
    /// The zero point's wander for each hand, as a fraction of full scale: each antenna's oscillator drifts with
    /// its own capacitor, and the two do not drift alike.
    pub fn derive(&self, u: &Upd) -> [f32; 2] {
        std::array::from_fn(|j| PROX_ZERO_PER_PCT * 100.0 * (drift(&self.p[j], u, RISE_CAL_K) - 1.0))
    }
}
impl BlockImpl for Proximity {
    parts_impl!(3);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        self.zero = self.derive(u);
        self.noise = PROX_NOISE * u.env.chaos * (1.0 + 4.0 * self.p[2].wear_eff(u.env.age));
        self.hand = [k[0], k[1]];
        self.range = Proximity::knob_range_cm(k[2]);
        self.curve = k[3];
        self.tau = Proximity::knob_smooth_s(k[4]);
    }
    fn process(&mut self, _i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let k = k_of(self.tau, c.sr);
        // the sensor is read once a block: its noise is a new value each time, and SMOOTH is what hides it
        let aim: [f32; 2] = std::array::from_fn(|j| {
            let hand = self.hand[j] + self.zero[j] + if self.noise > 0.0 { self.noise * self.hiss.gauss() } else { 0.0 };
            Proximity::volts(hand.clamp(0.0, 1.0), self.range, self.curve)
        });
        for s in 0..n {
            for j in 0..2 {
                self.y[j] = flush(self.y[j] + (aim[j] - self.y[j]) * k);
                o[j][s] = self.y[j];
            }
            let closest = self.y[0].max(self.y[1]);
            self.near = closest > if self.near { 6.0 } else { 7.0 };
            o[2][s] = if self.near { 10.0 } else { 0.0 };
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        let z = self.derive(u);
        100.0 * if z[0].abs() > z[1].abs() { z[0] } else { z[1] }
    }
    fn reset(&mut self) {
        (self.y, self.near) = ([0.0; 2], false);
    }
}
