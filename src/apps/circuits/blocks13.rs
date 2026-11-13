//! Catalogue blocks 61 to 67 (logic, timing and controllers: GATE DELAY, CLOCK DIV, SEQ SWITCH, MIN-MAX, RIBBON,
//! PRESSURE, TOUCH PLATE). Original designs after textbook topologies; no circuit is a copy of a named instrument.
use super::blocks::*;
use super::blocks5::{at_setup, drift, flush, k_of, parts_impl, ratio, Trig};
use super::model::noise::Hiss;
use super::model::{Grade, Part, PartKind};
use std::f32::consts::TAU;

// ---- GATE DELAY: a gate comes out later, as a pulse of its own or as long as it went in, and a short trigger marks
// where it starts. A timing resistor and capacitor set the delay, so it moves with the temperature ----
/// The shortest and longest delay (seconds), the delay's change per volt on TIME (octaves), the longest and shortest
/// pulse (seconds), and the trigger's length (seconds).
pub const GDEL_S: [f32; 2] = [0.001, 5.0];
pub const GDEL_OCT_PER_V: f32 = 0.3;
pub const GDEL_LEN_S: [f32; 2] = [0.001, 2.0];
pub const GDEL_TRIG_S: f32 = 0.005;
const GDEL_Q: usize = 24;
pub static GATE_DELAY: Spec = Spec {
    kind: Kind::GateDelay,
    name: "GATE DELAY",
    ins: &[jk("IN", Class::Gate, 0.0, Normal::None), jk("TIME", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("OUT", Class::Gate, 0.0, Normal::None), jk("TRIG", Class::Gate, 0.0, Normal::None)],
    knobs: &[("Delay", 0.3), ("Length", 1.0)],
    parts: &["TIMING R", "TIMING C"],
    cost: 0.9,
    global: false,
    err_unit: "DELAY PCT",
};
#[derive(Clone)]
pub struct GateDelay {
    path: u32,
    p: [Part; 2],
    now: u64,
    due: [u64; GDEL_Q],
    kind: [u8; GDEL_Q],
    prev: bool,
    high: bool,
    off_at: u64,
    trig_until: u64,
    base: f32,
    len: f32,
    follow: bool,
    scale: f32,
}
impl GateDelay {
    pub fn new(serial: u32, path: u32) -> GateDelay {
        GateDelay { path, p: [pt(PartKind::ResistorCarbon, Grade::Cheap, 1e6, serial, path, 1300), pt(PartKind::CapFilm, Grade::Standard, 1e-6, serial, path, 1301)], now: 0, due: [0; GDEL_Q], kind: [0; GDEL_Q], prev: false, high: false, off_at: 0, trig_until: 0, base: 0.1, len: 0.1, follow: true, scale: 1.0 }
    }
    pub fn knob_delay_s(k: f32) -> f32 {
        exp_map(k, GDEL_S[0], GDEL_S[1])
    }
    /// How long this unit's delays are over what the knob says: the resistor and capacitor have drifted since set-up.
    pub fn scale_now(&self, u: &Upd) -> f32 {
        drift(&self.p[0], u, u.th.res) * drift(&self.p[1], u, u.th.res)
    }
    fn push(&mut self, due: u64, k: u8) {
        if let Some(j) = self.kind.iter().position(|&x| x == 0) {
            (self.due[j], self.kind[j]) = (due, k);
        }
    }
}
impl BlockImpl for GateDelay {
    parts_impl!(2);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        self.scale = self.scale_now(u);
        self.base = GateDelay::knob_delay_s(k[0]);
        self.follow = k[1] >= 0.99;
        self.len = exp_map(k[1], GDEL_LEN_S[0], GDEL_LEN_S[1]);
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        for s in 0..n {
            let g = i[0][s] > 2.5;
            let d = ((self.base * self.scale * (GDEL_OCT_PER_V * i[1][s].clamp(-10.0, 10.0)).exp2()).clamp(0.0002, 20.0) * c.sr) as u64;
            if g && !self.prev {
                self.push(self.now + d, 1);
            } else if !g && self.prev && self.follow {
                self.push(self.now + d, 2);
            }
            self.prev = g;
            for j in 0..GDEL_Q {
                if self.kind[j] != 0 && self.due[j] <= self.now {
                    if self.kind[j] == 1 {
                        self.high = true;
                        self.off_at = self.now + (self.len * c.sr) as u64;
                        self.trig_until = self.now + (GDEL_TRIG_S * c.sr) as u64;
                    } else {
                        self.high = false;
                    }
                    self.kind[j] = 0;
                }
            }
            if !self.follow && self.high && self.now >= self.off_at {
                self.high = false;
            }
            o[0][s] = if self.high { 10.0 } else { 0.0 };
            o[1][s] = if self.now < self.trig_until { 10.0 } else { 0.0 };
            self.now += 1;
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        100.0 * (self.scale_now(u) - 1.0)
    }
    fn reset(&mut self) {
        (self.now, self.due, self.kind, self.prev, self.high, self.trig_until) = (0, [0; GDEL_Q], [0; GDEL_Q], false, false, 0);
    }
}

// ---- CLOCK DIV: three counters that each give one pulse train for every N clocks. MODE picks the binary or the odd set,
// RANGE the lower or the higher of two sets, PHASE where in its cycle each one sits after a reset ----
pub const CDIV_SETS: [[[u32; 3]; 2]; 2] = [[[2, 4, 8], [4, 8, 16]], [[3, 5, 7], [5, 7, 9]]];
pub static CLOCK_DIV: Spec = Spec {
    kind: Kind::ClockDiv,
    name: "CLOCK DIV",
    ins: &[jk("CLOCK", Class::Gate, 0.0, Normal::None), jk("RESET", Class::Gate, 0.0, Normal::None)],
    outs: &[jk("A", Class::Gate, 0.0, Normal::None), jk("B", Class::Gate, 0.0, Normal::None), jk("C", Class::Gate, 0.0, Normal::None)],
    knobs: &[("Mode", 0.0), ("Range", 0.0), ("Phase", 0.0)],
    parts: &["INPUT CMP"],
    cost: 0.4,
    global: false,
    err_unit: "THRESH MV",
};
#[derive(Clone)]
pub struct ClockDiv {
    path: u32,
    p: [Part; 1],
    cnt: [u32; 3],
    n: [u32; 3],
    thr: f32,
    phase: f32,
    prev: bool,
    rst: Trig,
}
impl ClockDiv {
    pub fn new(serial: u32, path: u32) -> ClockDiv {
        ClockDiv { path, p: [pt(PartKind::OpAmp, Grade::Standard, 1e6, serial, path, 1310)], cnt: [0; 3], n: [2, 4, 8], thr: 2.5, phase: 0.0, prev: false, rst: Trig::default() }
    }
    pub fn divisors(k: &[f32; MAXK]) -> [u32; 3] {
        CDIV_SETS[(k[0] > 0.5) as usize][(k[1] > 0.5) as usize]
    }
    pub fn threshold(&self, u: &Upd) -> f32 {
        2.5 + 1000.0 * self.p[0].state(u.env, u.th.q1, 0.0).aux[0]
    }
}
impl BlockImpl for ClockDiv {
    parts_impl!(1);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        self.n = ClockDiv::divisors(k);
        self.thr = self.threshold(u);
        self.phase = k[2].clamp(0.0, 1.0);
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, _c: &Ctx) {
        for s in 0..n {
            if self.rst.rose(i[1][s]) {
                self.cnt = std::array::from_fn(|j| ((self.phase * self.n[j] as f32) as u32).min(self.n[j] - 1));
            }
            let hi = i[0][s] > self.thr + if self.prev { -0.2 } else { 0.2 };
            if hi && !self.prev {
                for j in 0..3 {
                    self.cnt[j] = (self.cnt[j] + 1) % self.n[j];
                }
            }
            self.prev = hi;
            for j in 0..3 {
                o[j][s] = if self.cnt[j] < (self.n[j] + 1) / 2 { 10.0 } else { 0.0 };
            }
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        1000.0 * (self.threshold(u) - 2.5)
    }
    fn reset(&mut self) {
        (self.cnt, self.prev, self.rst) = ([0; 3], false, Trig::default());
    }
}

// ---- SEQ SWITCH: one input goes to one of three outputs, the next one on each clock. (The catalogue has four inputs to one
// output; a block here has four inputs at most and this one needs a clock and a reset too, so it is the reverse) ----
/// The switches' on resistance (ohm) into the load (ohm), the leakage to a switched-off output (a fraction, new), the
/// charge injection's peak (volts) and its decay time constant (seconds). Assumed: typical of analog switch chips.
pub const SSW_LOAD_OHM: f32 = 10_000.0;
pub const SSW_XTALK: f32 = 3e-4;
pub const SSW_CLICK_V: f32 = 0.002;
pub const SSW_CLICK_S: f32 = 30e-6;
pub static SEQ_SWITCH: Spec = Spec {
    kind: Kind::SeqSwitch,
    name: "SEQ SWITCH",
    ins: &[jk("IN", Class::Audio, 0.0, Normal::None), jk("CLOCK", Class::Gate, 0.0, Normal::None), jk("RESET", Class::Gate, 0.0, Normal::None)],
    outs: &[jk("1", Class::Audio, 0.0, Normal::None), jk("2", Class::Audio, 0.0, Normal::None), jk("3", Class::Audio, 0.0, Normal::None)],
    knobs: &[("Steps", 1.0), ("Direction", 0.0)],
    parts: &["SWITCH 1", "SWITCH 2", "SWITCH 3"],
    cost: 0.5,
    global: false,
    err_unit: "XTALK DB",
};
#[derive(Clone)]
pub struct SeqSwitch {
    path: u32,
    p: [Part; 3],
    sel: usize,
    up: bool,
    steps: usize,
    dir: u8,
    gain: [f32; 3],
    xt: f32,
    click: [f32; 3],
    clk: Trig,
    rst: Trig,
}
impl SeqSwitch {
    pub fn new(serial: u32, path: u32) -> SeqSwitch {
        let r = |k: u32| pt(PartKind::ResistorMetal, Grade::Standard, 100.0, serial, path, 1320 + k);
        SeqSwitch { path, p: [r(0), r(1), r(2)], sel: 0, up: true, steps: 3, dir: 0, gain: [1.0; 3], xt: SSW_XTALK, click: [0.0; 3], clk: Trig::default(), rst: Trig::default() }
    }
    /// The leakage into the outputs that are off, as a fraction: the switches wear and their off resistance falls.
    pub fn xtalk(&self, u: &Upd) -> f32 {
        SSW_XTALK * (1.0 + 4.0 * self.p.iter().map(|p| p.wear_eff(u.env.age)).fold(0.0f32, f32::max))
    }
    fn step(&mut self) -> usize {
        let old = self.sel;
        let st = self.steps;
        match self.dir {
            0 => self.sel = (self.sel + 1) % st,
            1 => self.sel = (self.sel + st - 1) % st,
            _ => {
                if st > 1 {
                    if self.up && self.sel + 1 >= st {
                        self.up = false;
                    } else if !self.up && self.sel == 0 {
                        self.up = true;
                    }
                    self.sel = if self.up { self.sel + 1 } else { self.sel - 1 };
                }
            }
        }
        old
    }
}
impl BlockImpl for SeqSwitch {
    parts_impl!(3);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        self.steps = 1 + (k[0].clamp(0.0, 1.0) * 2.0).round() as usize;
        self.dir = ((k[1].clamp(0.0, 1.0) * 2.99) as u8).min(2);
        self.gain = std::array::from_fn(|j| SSW_LOAD_OHM / (SSW_LOAD_OHM + self.p[j].state(u.env, u.th.res, 0.0).value));
        self.xt = self.xtalk(u);
        self.sel = self.sel.min(self.steps - 1);
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let kd = (-1.0 / (SSW_CLICK_S * c.sr)).exp();
        for s in 0..n {
            if self.rst.rose(i[2][s]) {
                let old = self.sel;
                self.sel = if self.dir == 1 { self.steps - 1 } else { 0 };
                self.up = true;
                if old != self.sel {
                    self.click[old] -= SSW_CLICK_V;
                    self.click[self.sel] += SSW_CLICK_V;
                }
            }
            if self.clk.rose(i[1][s]) {
                let old = self.step();
                if old != self.sel {
                    self.click[old] -= SSW_CLICK_V;
                    self.click[self.sel] += SSW_CLICK_V;
                }
            }
            let x = i[0][s];
            for j in 0..3 {
                self.click[j] = flush(self.click[j] * kd);
                o[j][s] = (if j == self.sel { x * self.gain[j] } else { x * self.xt }) + self.click[j];
            }
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        20.0 * self.xtalk(u).log10()
    }
    fn reset(&mut self) {
        (self.sel, self.up, self.click, self.clk, self.rst) = (0, true, [0.0; 3], Trig::default(), Trig::default());
    }
}

// ---- MIN-MAX: the higher and the lower of three voltages, by a pair of precision diode circuits. Close to the
// crossing the corner is rounded by a few millivolts ----
/// The rounding of the corner (volts, at 25 C with new diodes) and the share of a diode's drift that is left over
/// after the amplifier makes up for its drop.
pub const MM_ROUND_V: f32 = 0.008;
pub const MM_LEFT: f32 = 0.1;
pub static MIN_MAX: Spec = Spec {
    kind: Kind::MinMax,
    name: "MIN-MAX",
    ins: &[jk("A", Class::Cv, 0.0, Normal::None), jk("B", Class::Cv, 0.0, Normal::None), jk("C", Class::Cv, 0.0, Normal::None)],
    outs: &[jk("MAX", Class::Cv, 0.0, Normal::None), jk("MIN", Class::Cv, 0.0, Normal::None)],
    knobs: &[("Offset C", 0.5)],
    parts: &["DIODE HI", "DIODE LO", "BUFFER"],
    cost: 0.5,
    global: false,
    err_unit: "ERROR MV",
};
#[derive(Clone)]
pub struct MinMax {
    path: u32,
    p: [Part; 3],
    eps: f32,
    off: [f32; 2],
    offc: f32,
}
impl MinMax {
    pub fn new(serial: u32, path: u32) -> MinMax {
        let d = |k: u32| pt(PartKind::Diode, Grade::Standard, 0.6, serial, path, 1330 + k);
        MinMax { path, p: [d(0), d(1), pt(PartKind::OpAmp, Grade::Standard, 4e6, serial, path, 1332)], eps: MM_ROUND_V, off: [0.0; 2], offc: 0.0 }
    }
    /// (the corner's rounding, the offsets of the two outputs).
    pub fn derive(&self, u: &Upd) -> (f32, [f32; 2]) {
        let t = u.env.t_amb + u.th.q1;
        let w = self.p[0].wear_eff(u.env.age).max(self.p[1].wear_eff(u.env.age));
        let eps = MM_ROUND_V * (t + 273.15) / 298.15 * (1.0 + 10.0 * w);
        let off_buf = self.p[2].state(u.env, u.th.q1, 0.0).aux[0];
        let d = |j: usize| MM_LEFT * (self.p[j].state(u.env, u.th.q1, 0.0).value - at_setup(&self.p[j], u).value);
        (eps, [d(0) + off_buf, -d(1) + off_buf])
    }
}
#[inline]
fn softmax2(a: f32, b: f32, eps: f32) -> f32 {
    0.5 * (a + b) + (0.25 * (a - b) * (a - b) + eps * eps).sqrt()
}
impl BlockImpl for MinMax {
    parts_impl!(3);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        (self.eps, self.off) = self.derive(u);
        self.offc = (k[0].clamp(0.0, 1.0) - 0.5) * 10.0;
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, _c: &Ctx) {
        for s in 0..n {
            let (a, b, c) = (i[0][s], i[1][s], i[2][s] + self.offc);
            o[0][s] = softmax2(softmax2(a, b, self.eps), c, self.eps) + self.off[0];
            o[1][s] = -softmax2(softmax2(-a, -b, self.eps), -c, self.eps) + self.off[1];
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        let (eps, off) = self.derive(u);
        1000.0 * (eps + off[0].abs().max(off[1].abs()))
    }
    fn reset(&mut self) {}
}

// ---- RIBBON: a resistive strip. Where a finger is on it is a voltage, and it can keep the voltage after the finger lifts.
// The block does not read a touch surface itself: its POSITION and TOUCH knobs are the finger, and a patch points two
// role controls at them ----
/// The track's span at full RANGE (volts), the slowest droop (volts per second, HOLD full up), how much faster it
/// droops per tenth of the knob down, the dead spot's width and the jump after it at full wear.
pub const RIB_RANGE_V: [f32; 2] = [1.0, 10.0];
pub const RIB_DROOP_VPS: f32 = 0.02;
pub const RIB_DEAD: f32 = 0.06;
pub const RIB_JUMP: f32 = 0.03;
pub static RIBBON: Spec = Spec {
    kind: Kind::Ribbon,
    name: "RIBBON",
    ins: &[],
    outs: &[jk("POS", Class::Cv, 0.0, Normal::None), jk("GATE", Class::Gate, 0.0, Normal::None)],
    knobs: &[("Position", 0.5), ("Touch", 0.0), ("Range", 0.5), ("Hold", 0.0), ("Smooth", 0.3)],
    parts: &["TRACK", "HOLD C"],
    cost: 0.6,
    global: false,
    err_unit: "TRACK ERR PCT",
};
#[derive(Clone)]
pub struct Ribbon {
    path: u32,
    p: [Part; 2],
    v: f32,
    pos: f32,
    touch: bool,
    range: f32,
    hold: f32,
    tau: f32,
    wear: f32,
    spot: f32,
    leak: f32,
    base: f32,
    sag: f32,
    held: bool,
}
impl Ribbon {
    pub fn new(serial: u32, path: u32) -> Ribbon {
        Ribbon { path, p: [pt(PartKind::ResistorCarbon, Grade::Standard, 10e3, serial, path, 1340), pt(PartKind::CapFilm, Grade::Standard, 1e-6, serial, path, 1341)], v: 0.0, pos: 0.5, touch: false, range: 5.0, hold: 0.0, tau: 0.01, wear: 0.0, spot: 0.5, leak: RIB_DROOP_VPS, base: 0.0, sag: 0.0, held: false }
    }
    pub fn range_v(k: f32) -> f32 {
        RIB_RANGE_V[0] + (RIB_RANGE_V[1] - RIB_RANGE_V[0]) * k.clamp(0.0, 1.0)
    }
    /// The track's reading at a finger position (both 0 to 1): a straight line when new, with a ripple, a dead spot where
    /// the carbon has worn through and a jump after it as it wears.
    pub fn track(pos: f32, wear: f32, spot: f32) -> f32 {
        let p = pos.clamp(0.0, 1.0) + wear * 0.02 * (TAU * 3.0 * pos).sin();
        let dw = RIB_DEAD * wear;
        if pos < spot - dw {
            p
        } else if pos > spot + dw {
            p + RIB_JUMP * wear
        } else {
            spot - dw
        }
    }
    /// The hold's droop rate in volts per second: it gets worse as the knob is turned down and as the capacitor ages.
    pub fn droop_vps(hold: f32, wear_c: f32) -> f32 {
        RIB_DROOP_VPS * 10f32.powf(2.0 * (1.0 - hold.clamp(0.0, 1.0))) * (1.0 + 20.0 * wear_c)
    }
}
impl BlockImpl for Ribbon {
    parts_impl!(2);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        self.pos = k[0];
        self.touch = k[1] > 0.5;
        self.range = Ribbon::range_v(k[2]);
        self.hold = k[3];
        self.tau = exp_map(k[4], 0.0005, 0.1);
        self.wear = self.p[0].wear_eff(u.env.age);
        self.spot = (0.5 + 0.12 * self.p[0].draw).clamp(0.1, 0.9);
        self.leak = Ribbon::droop_vps(self.hold, self.p[1].wear_eff(u.env.age)) / ratio(&self.p[1], u, 0.0);
    }
    fn process(&mut self, _i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let ks = k_of(self.tau, c.sr);
        let kr = k_of(0.02, c.sr);
        let aim = Ribbon::track(self.pos, self.wear, self.spot) * self.range;
        for s in 0..n {
            if self.touch {
                self.v += (aim - self.v) * ks;
                self.held = false;
            } else if self.hold > 0.01 {
                // the sag is counted on its own: a droop of microvolts a sample is below a float's step at several volts
                if !self.held {
                    (self.base, self.sag, self.held) = (self.v, 0.0, true);
                }
                self.sag += self.leak / c.sr;
                self.v = (self.base - self.sag).max(0.0);
            } else {
                self.v = flush(self.v - self.v * kr);
            }
            o[0][s] = self.v;
            o[1][s] = if self.touch { 10.0 } else { 0.0 };
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        let w = self.p[0].wear_eff(u.env.age);
        (0..=20).map(|j| j as f32 / 20.0).map(|x| 100.0 * (Ribbon::track(x, w, 0.5) - x).abs()).fold(0.0, f32::max)
    }
    fn reset(&mut self) {
        (self.v, self.held) = (0.0, false);
    }
}

// ---- PRESSURE: a conductive-rubber pad. The harder it is pressed, the more it conducts; a curve shapes that, and a gate
// says it is pressed. Like PROXIMITY it has no sensor of its own: its FORCE knob is the press ----
/// The pad's attack time constant (seconds), the release times at the two ends of RELEASE, the sensitivity range (the
/// press needed for full output is its reciprocal), the curve's exponents, the share of the output the pad holds on
/// to as it is let go (its mechanical hysteresis), and the gate's on and off levels (volts).
pub const PRESS_ATTACK_S: f32 = 0.004;
pub const PRESS_RELEASE_S: [f32; 2] = [0.01, 1.0];
pub const PRESS_GAIN: [f32; 2] = [0.5, 4.0];
pub const PRESS_GAMMA: [f32; 2] = [0.4, 2.5];
pub const PRESS_HYST: f32 = 0.025;
pub const PRESS_GATE_V: [f32; 2] = [0.8, 0.5];
pub static PRESSURE: Spec = Spec {
    kind: Kind::Pressure,
    name: "PRESSURE",
    ins: &[],
    outs: &[jk("PRESS", Class::Cv, 0.0, Normal::None), jk("GATE", Class::Gate, 0.0, Normal::None)],
    knobs: &[("Force", 0.0), ("Sens", 0.5), ("Curve", 0.5), ("Release", 0.3)],
    parts: &["PAD", "SMOOTH C"],
    cost: 0.6,
    global: false,
    err_unit: "SENS LOSS PCT",
};
#[derive(Clone)]
pub struct Pressure {
    path: u32,
    p: [Part; 2],
    y: f32,
    gate: bool,
    force: f32,
    gain: f32,
    gamma: f32,
    ta: f32,
    tr: f32,
}
impl Pressure {
    pub fn new(serial: u32, path: u32) -> Pressure {
        Pressure { path, p: [pt(PartKind::ResistorCarbon, Grade::Cheap, 10e3, serial, path, 1350), pt(PartKind::CapFilm, Grade::Standard, 1e-6, serial, path, 1351)], y: 0.0, gate: false, force: 0.0, gain: 1.4, gamma: 1.0, ta: PRESS_ATTACK_S, tr: 0.1 }
    }
    /// How much of its sensitivity the pad has kept.
    pub fn kept(&self, u: &Upd) -> f32 {
        1.0 - 0.45 * self.p[0].wear_eff(u.env.age)
    }
}
impl BlockImpl for Pressure {
    parts_impl!(2);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        self.force = k[0].clamp(0.0, 1.0);
        self.gain = exp_map(k[1], PRESS_GAIN[0], PRESS_GAIN[1]) * self.kept(u);
        self.gamma = exp_map(k[2], PRESS_GAMMA[0], PRESS_GAMMA[1]);
        let cr = ratio(&self.p[1], u, u.th.res);
        self.ta = PRESS_ATTACK_S * cr;
        self.tr = exp_map(k[3], PRESS_RELEASE_S[0], PRESS_RELEASE_S[1]) * cr;
    }
    fn process(&mut self, _i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let (ka, kr) = (k_of(self.ta, c.sr), k_of(self.tr, c.sr));
        let aim = (self.force * self.gain).clamp(0.0, 1.0).powf(self.gamma) * 10.0;
        for s in 0..n {
            if aim > self.y {
                self.y += (aim - self.y) * ka;
            } else {
                // the pad lets go a little slowly: it holds on to a share of the press
                self.y += (aim * (1.0 - PRESS_HYST) - self.y) * kr;
                if self.y < 0.0 {
                    self.y = 0.0;
                }
            }
            self.y = flush(self.y);
            self.gate = self.y > if self.gate { PRESS_GATE_V[1] } else { PRESS_GATE_V[0] };
            o[0][s] = self.y;
            o[1][s] = if self.gate { 10.0 } else { 0.0 };
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        100.0 * (1.0 - self.kept(u))
    }
    fn reset(&mut self) {
        (self.y, self.gate) = (0.0, false);
    }
}

// ---- TOUCHPLATE: two touch plates, each with a voltage of its own to dial in (no scale). The area touched is a second
// voltage. Skin dryness and the air's humidity move how a touch reads, slowly and at random ----
/// The slow factor's size at full chaos (a fraction of a touch), the threshold range (volts of touch area) at the two
/// ends of SENS, and the slow factor's time constant (seconds).
pub const TP_HUMID: f32 = 0.1;
pub const TP_THRESH_V: [f32; 2] = [4.0, 0.3];
pub const TP_HUMID_S: f32 = 8.0;
pub static TOUCH_PLATE: Spec = Spec {
    kind: Kind::TouchPlate,
    name: "TOUCHPLATE",
    ins: &[],
    outs: &[jk("PITCH", Class::Cv, 0.0, Normal::None), jk("AREA", Class::Cv, 0.0, Normal::None), jk("GATE", Class::Gate, 0.0, Normal::None)],
    knobs: &[("Touch 1", 0.0), ("Touch 2", 0.0), ("Tune 1", 0.3), ("Tune 2", 0.6), ("Sens", 0.5)],
    parts: &["PLATE C1", "PLATE C2", "REF"],
    cost: 0.7,
    global: false,
    err_unit: "SENS PCT",
};
#[derive(Clone)]
pub struct TouchPlate {
    path: u32,
    p: [Part; 3],
    touch: [f32; 2],
    tune: [f32; 2],
    thr: f32,
    cr: [f32; 2],
    hum: f32,
    chaos: f32,
    hiss: Hiss,
    last: usize,
    cnt: u32,
}
impl TouchPlate {
    pub fn new(serial: u32, path: u32) -> TouchPlate {
        let c = |k: u32| pt(PartKind::CapCeramic, Grade::Cheap, 22e-12, serial, path, 1360 + k);
        TouchPlate { path, p: [c(0), c(1), pt(PartKind::OpAmp, Grade::Standard, 1e6, serial, path, 1362)], touch: [0.0; 2], tune: [3.0, 6.0], thr: 1.0, cr: [1.0; 2], hum: 0.0, chaos: 0.0, hiss: Hiss::new(serial ^ path ^ 0x7077), last: 0, cnt: 0 }
    }
    pub fn threshold_v(sens: f32) -> f32 {
        exp_map(1.0 - sens, TP_THRESH_V[1], TP_THRESH_V[0])
    }
}
impl BlockImpl for TouchPlate {
    parts_impl!(3);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        self.touch = [k[0].clamp(0.0, 1.0), k[1].clamp(0.0, 1.0)];
        self.tune = [10.0 * k[2].clamp(0.0, 1.0), 10.0 * k[3].clamp(0.0, 1.0)];
        self.thr = TouchPlate::threshold_v(k[4]);
        self.cr = [ratio(&self.p[0], u, u.th.res), ratio(&self.p[1], u, u.th.res)];
        self.chaos = u.env.chaos;
    }
    fn process(&mut self, _i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        // the slow factor moves once a block
        let a = (-(n as f32) / (TP_HUMID_S * c.sr)).exp();
        self.hum = self.hum * a + (1.0 - a * a).sqrt() * self.hiss.gauss();
        let f = (1.0 + TP_HUMID * self.chaos * self.hum).clamp(0.4, 1.6);
        let area = [10.0 * self.touch[0] * self.cr[0] * f, 10.0 * self.touch[1] * self.cr[1] * f];
        let big = if area[1] > area[0] { 1 } else { 0 };
        let on = area[big] > self.thr;
        if on {
            self.last = big;
        }
        for s in 0..n {
            o[0][s] = self.tune[self.last];
            o[1][s] = area[big];
            o[2][s] = if on { 10.0 } else { 0.0 };
        }
        self.cnt = self.cnt.wrapping_add(1);
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        100.0 * (ratio(&self.p[0], u, u.th.res) - 1.0)
    }
    fn reset(&mut self) {
        (self.hum, self.last) = (0.0, 0);
    }
}
