//! Catalogue blocks 18 to 22: effects and dynamics (SPRING, TAPE ECHO, ENSEMBLE-3, FREQ SHIFT, OPTO COMP). Original
//! designs after textbook topologies. One of each for the whole patch. Their delay memory is allocated when the
//! block is built (off the audio thread) and never after.
//!
//! The spring, the tape, the lamp and the light cell are not electrical parts of the part model: each borrows the
//! tolerance bin and the wear rate of an electrical kind (said where it is done). That is an assumption.
use super::blocks::*;
use super::blocks3::{Bbd, BbdCo, BBD_MAX_TICKS};
use super::blocks5::{flush, k_of, parts_impl, ratio};
use super::model::noise::Hiss;
use super::model::{Grade, Part, PartKind};
use std::f32::consts::TAU;

const RAIL_V: f32 = 13.5;

// ---- SPRING: a driver coil twists two springs of unequal length, a pickup coil and a high-gain amplifier read the
// far end. A spring is a delay whose high notes travel slower than its low ones: every echo is a chirp ----
/// The two springs' one-way delays with nominal parts, seconds.
pub const SPRING_S: [f32; 2] = [0.033, 0.041];
/// The dispersion: this many all-pass sections, each delaying by this many samples around its corner, with this
/// coefficient. Fitted so that an echo spreads over a few milliseconds below 5 kHz; not measured on a spring.
pub const SPRING_SECTIONS: usize = 20;
pub const SPRING_STRETCH: usize = 4;
pub const SPRING_AP: f32 = 0.6;
/// The corner above which a new spring passes nothing, hertz, and the recovery amplifier's hiss new, volts rms.
pub const SPRING_TOP_HZ: f32 = 4500.0;
pub const SPRING_HISS_V: f32 = 0.001;
const SPRING_BUF: usize = 8192;
#[derive(Clone)]
struct Coil {
    buf: Vec<f32>,
    w: usize,
    ap: [[f32; SPRING_STRETCH]; SPRING_SECTIONS],
    at: usize,
    lp: f32,
    out: f32,
}
impl Coil {
    fn new() -> Coil {
        Coil { buf: vec![0.0; SPRING_BUF], w: 0, ap: [[0.0; SPRING_STRETCH]; SPRING_SECTIONS], at: 0, lp: 0.0, out: 0.0 }
    }
    fn clear(&mut self) {
        self.buf.fill(0.0);
        (self.ap, self.lp, self.out) = ([[0.0; SPRING_STRETCH]; SPRING_SECTIONS], 0.0, 0.0);
    }
    /// One sample: what is fed in travels `delay` samples, is spread by the all-pass chain and dulled, and what
    /// arrives is reflected back in with gain `g`.
    #[inline]
    fn step(&mut self, x: f32, delay: usize, g: f32, k_top: f32) -> f32 {
        self.buf[self.w] = x + g * self.out;
        let mut v = self.buf[(self.w + SPRING_BUF - delay.min(SPRING_BUF - 1)) % SPRING_BUF];
        self.w = (self.w + 1) % SPRING_BUF;
        for sec in self.ap.iter_mut() {
            let old = sec[self.at];
            let mid = v - SPRING_AP * old;
            sec[self.at] = flush(mid);
            v = SPRING_AP * mid + old;
        }
        self.at = (self.at + 1) % SPRING_STRETCH;
        self.lp = flush(self.lp + (v - self.lp) * k_top);
        self.out = self.lp;
        self.out
    }
}
#[derive(Clone)]
pub struct Spring {
    path: u32,
    p: [Part; 5],
    coil: [Coil; 2],
    hiss: Hiss,
    delay_s: [f32; 2],
    top_hz: f32,
    g: [f32; 2],
    hiss_v: f32,
    drive: f32,
    tone: f32,
    tone_lp: f32,
    mix: f32,
}
impl Spring {
    pub fn new(serial: u32, path: u32) -> Spring {
        let g = Grade::Standard;
        // (a spring borrows a pot's wear rate, a mechanical part; its length is within 4 %. Assumed)
        let spring = |k: u32| {
            let mut p = pt(PartKind::Pot, Grade::Premium, 1.0, serial, path, k);
            p.spec.tol = 0.04;
            p
        };
        Spring {
            path,
            p: [pt(PartKind::OpAmp, g, 4e6, serial, path, 700), pt(PartKind::ResistorMetal, g, 200.0, serial, path, 701), spring(702), spring(703), pt(PartKind::OpAmp, g, 4e6, serial, path, 704)],
            coil: [Coil::new(), Coil::new()],
            hiss: Hiss::new(serial ^ path ^ 0x5921),
            delay_s: SPRING_S,
            top_hz: SPRING_TOP_HZ,
            g: [0.8; 2],
            hiss_v: SPRING_HISS_V,
            drive: 1.0,
            tone: 0.5,
            tone_lp: 0.0,
            mix: 0.5,
        }
    }
    /// The decay time (to -60 dB) a DECAY setting asks for, seconds.
    pub fn knob_rt60(k: f32) -> f32 {
        exp_map(k, 1.0, 4.5)
    }
    /// (each spring's delay in seconds, the corner in hertz, how much of the decay time is left, the recovery
    /// amplifier's hiss in volts). A fatigued spring loses its top and rings shorter; a cold one is stiffer and
    /// rings shorter too; the amplifier's hiss rises with its age.
    pub fn derive(&self, u: &Upd) -> ([f32; 2], f32, f32, f32) {
        let tired = 0.5 * (self.p[2].wear_eff(u.env.age) + self.p[3].wear_eff(u.env.age));
        let cold = (1.0 - 0.01 * (25.0 - u.env.t_amb)).clamp(0.5, 1.2);
        let d = |j: usize| SPRING_S[j] * (1.0 + self.p[2 + j].spec.tol * self.p[2 + j].draw * u.env.chaos);
        ([d(0), d(1)], SPRING_TOP_HZ * (1.0 - 0.5 * tired), (1.0 - 0.5 * tired) * cold, SPRING_HISS_V * u.env.chaos * (1.0 + 8.0 * self.p[4].wear_eff(u.env.age)))
    }
}
impl BlockImpl for Spring {
    parts_impl!(5);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        let (d, top, left, hiss) = self.derive(u);
        (self.delay_s, self.top_hz, self.hiss_v) = (d, top, hiss);
        let rt60 = Spring::knob_rt60(k[1]) * left;
        // a round trip there and back loses what brings the level down 60 dB in the decay time
        for j in 0..2 {
            let trip = d[j] + SPRING_SECTIONS as f32 * SPRING_STRETCH as f32 * 2.0 / u.sr;
            self.g[j] = -(10f32.powf(-3.0 * trip / rt60.max(0.1)));
        }
        self.drive = exp_map(k[0], 0.25, 4.0) / ratio(&self.p[1], u, 0.0);
        self.tone = k[2];
        self.mix = k[3];
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let delay = [(self.delay_s[0] * c.sr) as usize, (self.delay_s[1] * c.sr) as usize];
        let (k_top, k_tone) = (k_of(1.0 / (TAU * self.top_hz), c.sr), k_of(1.0 / (TAU * 800.0), c.sr));
        for s in 0..n {
            let x = i[0][s];
            // the driver saturates before the springs do
            let push = 5.0 * (x * self.drive * 0.2).tanh();
            let wet = 0.7 * (self.coil[0].step(push, delay[0], self.g[0], k_top) + self.coil[1].step(push, delay[1], self.g[1], k_top)) + self.hiss_v * self.hiss.gauss();
            // TONE: toward the dull side below the middle, the bright side above it
            self.tone_lp = flush(self.tone_lp + (wet - self.tone_lp) * k_tone);
            let wet = (wet + (2.0 * self.tone - 1.0) * (wet - 2.0 * self.tone_lp) * 0.5).clamp(-RAIL_V, RAIL_V);
            o[0][s] = wet;
            o[1][s] = (x * (1.0 - self.mix) + wet * self.mix).clamp(-RAIL_V, RAIL_V);
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        let d = self.derive(u).0;
        1000.0 * (d[1] - d[0])
    }
    fn reset(&mut self) {
        self.coil[0].clear();
        self.coil[1].clear();
        self.tone_lp = 0.0;
    }
}

// ---- TAPE ECHO: a loop of tape past a record head and a playback head. The delay is the distance over the speed;
// the motor cannot change speed at once, so moving TIME bends the pitch; the tape dulls and saturates every pass ----
/// The delay at the two ends of TIME, seconds, and how long the motor takes to reach a new speed.
pub const TAPE_MIN_S: f32 = 0.060;
pub const TAPE_MAX_S: f32 = 0.600;
pub const TAPE_INERTIA_S: f32 = 0.25;
/// The corner of one pass over a new tape and over a worn-out one, hertz. Assumed.
pub const TAPE_TOP_HZ: f32 = 4500.0;
pub const TAPE_TOP_WORN_HZ: f32 = 1800.0;
/// The wow at the two ends of its knob: speed deviation (a fraction) and rate in hertz.
pub const TAPE_WOW: [(f32, f32); 2] = [(0.001, 0.5), (0.01, 2.0)];
/// The flutter of a new pinch roller (a fraction of the speed, at 9 Hz) and how many times more a worn-out one
/// has; how many dropouts per second a worn-out tape has, how deep and how long they are. Assumed.
pub const TAPE_FLUTTER: f32 = 0.0002;
pub const TAPE_FLUTTER_WEAR: f32 = 10.0;
pub const TAPE_DROPS_PER_S: f32 = 3.0;
pub const TAPE_DROP_GAIN: f32 = 0.25;
pub const TAPE_DROP_S: f32 = 0.04;
const TAPE_BUF: usize = 131_072;
#[derive(Clone)]
pub struct TapeEcho {
    path: u32,
    p: [Part; 4],
    buf: Vec<f32>,
    w: usize,
    d: f32,
    wow_ph: f32,
    fl_ph: f32,
    lp: f32,
    hp: f32,
    echo: f32,
    drop_left: f32,
    drop_gain: f32,
    hiss: Hiss,
    time_s: f32,
    speed: f32,
    top_hz: f32,
    drops: f32,
    flutter: f32,
    repeats: f32,
    wow: (f32, f32),
    drive: f32,
}
impl TapeEcho {
    pub fn new(serial: u32, path: u32) -> TapeEcho {
        let g = Grade::Standard;
        TapeEcho {
            path,
            // (the tape borrows an electrolytic's wear rate, the roller and the motor a pot's: assumed)
            p: [pt(PartKind::CapElectro, Grade::Premium, 1.0, serial, path, 710), pt(PartKind::Pot, Grade::Premium, 1.0, serial, path, 711), pt(PartKind::ResistorMetal, Grade::Cheap, 1.0, serial, path, 712), pt(PartKind::ResistorMetal, g, 1.0, serial, path, 713)],
            buf: vec![0.0; TAPE_BUF],
            w: 0,
            d: f32::NAN,
            wow_ph: 0.0,
            fl_ph: 0.0,
            lp: 0.0,
            hp: 0.0,
            echo: 0.0,
            drop_left: 0.0,
            drop_gain: 1.0,
            hiss: Hiss::new(serial ^ path ^ 0x7A9E),
            time_s: 0.3,
            speed: 1.0,
            top_hz: TAPE_TOP_HZ,
            drops: 0.0,
            flutter: TAPE_FLUTTER,
            repeats: 0.3,
            wow: TAPE_WOW[0],
            drive: 1.0,
        }
    }
    pub fn knob_s(k: f32) -> f32 {
        exp_map(k, TAPE_MIN_S, TAPE_MAX_S)
    }
    /// (wow's speed deviation as a fraction, its rate in hertz) for a WOW setting.
    pub fn knob_wow(k: f32) -> (f32, f32) {
        (exp_map(k, TAPE_WOW[0].0, TAPE_WOW[1].0), exp_map(k, TAPE_WOW[0].1, TAPE_WOW[1].1))
    }
    /// (the motor's speed over nominal, the corner of one pass in hertz, dropouts per second, flutter as a
    /// fraction of the speed)
    pub fn derive(&self, u: &Upd) -> (f32, f32, f32, f32) {
        let oxide = self.p[0].wear_eff(u.env.age);
        let head = ratio(&self.p[3], u, 0.0);
        (ratio(&self.p[2], u, 0.0), (TAPE_TOP_HZ + (TAPE_TOP_WORN_HZ - TAPE_TOP_HZ) * oxide) / head, TAPE_DROPS_PER_S * oxide * oxide, TAPE_FLUTTER * (1.0 + TAPE_FLUTTER_WEAR * self.p[1].wear_eff(u.env.age)))
    }
}
impl BlockImpl for TapeEcho {
    parts_impl!(4);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        (self.speed, self.top_hz, self.drops, self.flutter) = self.derive(u);
        self.time_s = TapeEcho::knob_s(k[0]);
        self.repeats = k[1] * 1.1;
        self.wow = TapeEcho::knob_wow(k[2]);
        self.drive = exp_map(k[3], 0.5, 4.0);
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        // a volt on TIME shortens the delay by a fifth of an octave: the motor runs faster
        let want = (self.time_s / self.speed * (-0.2 * i[1][n - 1]).exp2()).clamp(0.02, 1.2);
        if !self.d.is_finite() {
            self.d = want;
        }
        let (k_motor, k_top, k_low, k_drop) = (k_of(TAPE_INERTIA_S, c.sr), k_of(1.0 / (TAU * self.top_hz), c.sr), k_of(1.0 / (TAU * 30.0), c.sr), k_of(0.004, c.sr));
        // a delay that swings by A seconds at w radians per second is a speed that swings by A w
        let (wow_a, fl_a) = (self.wow.0 / (TAU * self.wow.1), self.flutter / (TAU * 9.0));
        let (wow_inc, fl_inc) = (self.wow.1 / c.sr, 9.0 / c.sr);
        let limit = (TAPE_BUF - 4) as f32;
        for s in 0..n {
            self.d += (want - self.d) * k_motor;
            self.wow_ph += wow_inc;
            self.wow_ph -= self.wow_ph.floor();
            self.fl_ph += fl_inc;
            self.fl_ph -= self.fl_ph.floor();
            let at = ((self.d + wow_a * (TAU * self.wow_ph).sin() + fl_a * (TAU * self.fl_ph).sin()) * c.sr).clamp(2.0, limit);
            let (whole, frac) = (at as usize, at - (at as usize) as f32);
            let a = self.buf[(self.w + TAPE_BUF - whole) % TAPE_BUF];
            let b = self.buf[(self.w + TAPE_BUF - whole - 1) % TAPE_BUF];
            let read = a + (b - a) * frac;
            // a worn tape has bare patches: the level drops for a few hundredths of a second
            if self.drop_left > 0.0 {
                self.drop_left -= 1.0;
            } else if self.drops > 0.0 && self.hiss.uni().abs() < self.drops / c.sr {
                self.drop_left = TAPE_DROP_S * c.sr * (1.0 + self.hiss.uni().abs());
            }
            let aim = if self.drop_left > 0.0 { TAPE_DROP_GAIN } else { 1.0 };
            self.drop_gain += (aim - self.drop_gain) * k_drop;
            // one pass: the top is lost, and a head does not pass DC
            self.lp = flush(self.lp + (read * self.drop_gain - self.lp) * k_top);
            self.hp = flush(self.hp + (self.lp - self.hp) * k_low);
            self.echo = self.lp - self.hp;
            let x = i[0][s];
            // the tape saturates: with REPEATS past one the echoes build up to that and no further
            self.buf[self.w] = 6.0 * ((x * self.drive + self.repeats * self.echo) / 6.0).tanh();
            self.w = (self.w + 1) % TAPE_BUF;
            o[0][s] = (x + self.echo).clamp(-RAIL_V, RAIL_V);
            o[1][s] = self.echo.clamp(-RAIL_V, RAIL_V);
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        self.derive(u).1 - TAPE_TOP_HZ
    }
    fn reset(&mut self) {
        self.buf.fill(0.0);
        (self.lp, self.hp, self.echo, self.drop_left, self.drop_gain, self.d) = (0.0, 0.0, 0.0, 0.0, 1.0, f32::NAN);
    }
}

// ---- ENSEMBLE-3: three short bucket lines, each swept by the sum of a slow and a fast oscillator, the three
// sweeps a third of a turn apart: no single sweep is heard ----
pub const ENS_STAGES: usize = 512;
/// The centre delay of the lines, seconds; how far full DEPTH moves it for the slow and for the fast oscillator
/// (fractions of the centre). The catalogue's rates (near 0.6 and 6 Hz) are marked there as unverified.
pub const ENS_CENTRE_S: f32 = 0.005;
pub const ENS_SLOW: f32 = 0.35;
pub const ENS_FAST: f32 = 0.06;
#[derive(Clone)]
pub struct Ensemble {
    path: u32,
    p: [Part; 5],
    line: [Bbd; 3],
    co: [BbdCo; 3],
    gain: [f32; 3],
    slow: f32,
    fast: f32,
    rate: [f32; 2],
    depth: f32,
    mix: f32,
}
impl Ensemble {
    pub fn new(serial: u32, path: u32) -> Ensemble {
        let g = Grade::Standard;
        let chip = |k: u32| pt(PartKind::Ota, g, 1.0, serial, path, k);
        let p = [chip(720), chip(721), chip(722), pt(PartKind::CapFilm, g, 100e-12, serial, path, 723), pt(PartKind::CapFilm, g, 1e-6, serial, path, 724)];
        let line = std::array::from_fn(|j| Bbd::new(ENS_STAGES, serial ^ path ^ (0xE5E0 + j as u32)));
        Ensemble { path, p, line, co: [BbdCo { f_tick: 100_000.0, k_filt: 0.5, loss: 0.05, noise_v: 0.0, bleed_v: 0.0, k_att: 0.0, k_rel: 0.01 }; 3], gain: [1.0; 3], slow: 0.0, fast: 0.0, rate: [0.6, 6.0], depth: 0.5, mix: 0.5 }
    }
    /// The slow and the fast rate the two knobs ask for, hertz.
    pub fn knob_hz(slow: f32, fast: f32) -> [f32; 2] {
        [exp_map(slow, 0.15, 2.4), exp_map(fast, 3.0, 12.0)]
    }
    /// (each line's gain, the clock's timing over nominal, the oscillators' rate over nominal): each chip has its
    /// own gain, so the three lines are never equally loud.
    pub fn derive(&self, u: &Upd) -> ([f32; 3], f32, f32) {
        (std::array::from_fn(|j| 1.0 + 0.5 * (self.p[j].state(u.env, u.th.q1, 0.0).value - 1.0)), ratio(&self.p[3], u, u.th.res), 1.0 / ratio(&self.p[4], u, u.th.res))
    }
}
impl BlockImpl for Ensemble {
    parts_impl!(5);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        let (gain, clock, lfo) = self.derive(u);
        self.gain = gain;
        for j in 0..3 {
            self.co[j] = BbdCo::new(&self.p[j], u, ENS_STAGES, ENS_CENTRE_S, clock, 10_000.0, 0.0);
        }
        self.depth = k[0];
        let hz = Ensemble::knob_hz(k[1], k[2]);
        self.rate = [hz[0] * lfo, hz[1] * lfo];
        self.mix = k[3];
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        self.slow = (self.slow + n as f32 * self.rate[0] / c.sr).fract();
        self.fast = (self.fast + n as f32 * self.rate[1] / c.sr).fract();
        let mut co = self.co;
        for j in 0..3 {
            let third = j as f32 / 3.0;
            let sweep = ENS_SLOW * (TAU * (self.slow + third)).sin() + ENS_FAST * (TAU * (self.fast + third)).sin();
            co[j].f_tick = (co[j].f_tick / (1.0 + self.depth * sweep)).min(BBD_MAX_TICKS * c.sr);
        }
        let dry = 1.0 - self.mix;
        for s in 0..n {
            let x = i[0][s];
            let w: [f32; 3] = std::array::from_fn(|j| self.gain[j] * self.line[j].step(x, &co[j], c.sr));
            // the first line to the left, the third to the right, the second to both
            o[0][s] = (x * dry + self.mix * (w[0] + 0.7 * w[1]) * 0.8).clamp(-RAIL_V, RAIL_V);
            o[1][s] = (x * dry + self.mix * (w[2] + 0.7 * w[1]) * 0.8).clamp(-RAIL_V, RAIL_V);
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        // how lopsided the image is: the first line against the third, decibels
        let g = self.derive(u).0;
        20.0 * (g[0] / g[2]).log10()
    }
    fn reset(&mut self) {
        for l in self.line.iter_mut() {
            l.clear();
        }
    }
}

// ---- FREQ SHIFT: two chains of all-pass sections whose outputs are a quarter turn apart at every frequency, a
// two-phase oscillator, two multipliers: the sum is the input moved up by the oscillator's frequency, the
// difference is it moved down ----
/// The all-pass coefficients of the two chains (four second-order sections each; a published design for a quarter
/// turn across the audio band, exact at the sample rate it is run at).
pub const SHIFT_A: [f32; 4] = [0.692_387_8, 0.936_065_43, 0.988_229_5, 0.998_748_84];
pub const SHIFT_B: [f32; 4] = [0.402_192_12, 0.856_171_1, 0.972_290_93, 0.995_288_5];
#[derive(Clone)]
pub struct FreqShift {
    path: u32,
    p: [Part; 8],
    /// each section: its last two inputs and last two outputs
    st: [[f32; 4]; 8],
    hold: f32,
    co: [f32; 8],
    osc: (f32, f32),
    up: f32,
    hz: f32,
    fb: f32,
    mix: f32,
}
impl FreqShift {
    pub fn new(serial: u32, path: u32) -> FreqShift {
        let c = |k: u32| pt(PartKind::CapFilm, Grade::Premium, 10e-9, serial, path, 730 + k);
        FreqShift { path, p: std::array::from_fn(|k| c(k as u32)), st: [[0.0; 4]; 8], hold: 0.0, co: [0.0; 8], osc: (1.0, 0.0), up: 0.0, hz: 0.0, fb: 0.0, mix: 1.0 }
    }
    /// The shift a SHIFT setting asks for, hertz: nothing in the middle, 1 kHz at either end, fine near the middle.
    pub fn knob_hz(k: f32) -> f32 {
        let x = 2.0 * (k.clamp(0.0, 1.0) - 0.5);
        1000.0 * x * x * x
    }
    /// The eight sections' coefficients with these capacitors: a section's corner goes as 1 / C, and its
    /// coefficient is one minus (nearly) that corner. Capacitors of one kind warm up together, so only what one
    /// has that a perfect one has not moves a section against the others.
    pub fn derive(&self, u: &Upd) -> [f32; 8] {
        std::array::from_fn(|j| {
            let nominal = if j < 4 { SHIFT_A[j] } else { SHIFT_B[j - 4] };
            let c = self.p[j].state(u.env, u.th.res, 0.0).value / self.p[j].ideal().state(u.env, u.th.res, 0.0).value;
            (1.0 - (1.0 - nominal) / c).clamp(0.0, 0.9999)
        })
    }
    /// How far the worst capacitor is off, percent.
    fn worst(&self, u: &Upd) -> f32 {
        (0..8).map(|j| 100.0 * (self.p[j].state(u.env, u.th.res, 0.0).value / self.p[j].ideal().state(u.env, u.th.res, 0.0).value - 1.0)).fold(0.0f32, |m, e| if e.abs() > m.abs() { e } else { m })
    }
}
impl BlockImpl for FreqShift {
    parts_impl!(8);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        self.co = self.derive(u);
        self.hz = FreqShift::knob_hz(k[0]);
        self.fb = k[1] * 0.9;
        self.mix = k[2];
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        // 100 Hz per volt on SHIFT
        let w = TAU * (self.hz + 100.0 * i[1][n - 1]).clamp(-5000.0, 5000.0) / c.sr;
        let (rc, rs) = (w.cos(), w.sin());
        for s in 0..n {
            let x = i[0][s];
            let drive = x + self.fb * self.up;
            let chain = |st: &mut [[f32; 4]], co: &[f32], mut v: f32| {
                for (sec, a) in st.iter_mut().zip(co) {
                    let a2 = a * a;
                    let y = a2 * (v + sec[3]) - sec[1];
                    *sec = [v, sec[0], flush(y), sec[2]];
                    v = y;
                }
                v
            };
            let (first, second) = self.st.split_at_mut(4);
            let in_phase = self.hold;
            self.hold = chain(first, &self.co[..4], drive);
            let quad = chain(second, &self.co[4..], drive);
            // the oscillator: a point turned round the circle, pulled back onto it
            let (oc, os) = (self.osc.0 * rc - self.osc.1 * rs, self.osc.0 * rs + self.osc.1 * rc);
            let fix = 1.5 - 0.5 * (oc * oc + os * os);
            self.osc = (oc * fix, os * fix);
            let (a, b) = (in_phase * self.osc.0, quad * self.osc.1);
            self.up = (a + b).clamp(-RAIL_V, RAIL_V);
            let dry = 1.0 - self.mix;
            o[0][s] = x * dry + self.mix * self.up;
            o[1][s] = x * dry + self.mix * (a - b).clamp(-RAIL_V, RAIL_V);
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        self.worst(u)
    }
    fn reset(&mut self) {
        (self.st, self.hold, self.up, self.osc) = ([[0.0; 4]; 8], 0.0, 0.0, (1.0, 0.0));
    }
}

// ---- OPTO COMP: the signal lights a lamp, the lamp shines on a cell, the cell turns the signal down. The cell
// lets go in two stages: quickly at first, then slowly, and more slowly the longer it was lit ----
/// The level the compressor starts at with PEAK REDUCTION in the middle, volts peak.
pub const OPTO_THRESH_V: f32 = 1.0;
/// The ratios of COMPRESS and LIMIT.
pub const OPTO_RATIO: [f32; 2] = [3.0, 10.0];
/// The cell: how fast it darkens the signal, its fast release, how fast its slow part fills and empties (time
/// constants, seconds), and the share of the reduction the slow part can hold. Assumed: typical of such cells.
pub const OPTO_ATTACK_S: f32 = 0.010;
pub const OPTO_FAST_S: f32 = 0.060;
pub const OPTO_FILL_S: f32 = 1.5;
pub const OPTO_SLOW_S: f32 = 1.0;
pub const OPTO_HELD: f32 = 0.5;
#[derive(Clone)]
pub struct OptoComp {
    path: u32,
    p: [Part; 4],
    peak: f32,
    fast: f32,
    slow: f32,
    cell: f32,
    lamp: f32,
    pr: f32,
    gain: f32,
    slope: f32,
}
impl OptoComp {
    pub fn new(serial: u32, path: u32) -> OptoComp {
        let g = Grade::Standard;
        // (the lamp borrows a diode's wear, the cell a cheap carbon resistor's bin and wear: assumed)
        OptoComp { path, p: [pt(PartKind::Diode, g, 1.8, serial, path, 740), pt(PartKind::ResistorCarbon, Grade::Cheap, 1e6, serial, path, 741), pt(PartKind::OpAmp, g, 4e6, serial, path, 742), pt(PartKind::ResistorMetal, g, 10e3, serial, path, 743)], peak: 0.0, fast: 0.0, slow: 0.0, cell: 1.0, lamp: 1.0, pr: 1.0, gain: 1.0, slope: 1.0 - 1.0 / OPTO_RATIO[0] }
    }
    /// (the cell's times over nominal, the lamp's brightness over new). An old cell is slower, each in its own
    /// way; a warm one is faster (1 % per kelvin, assumed); an old lamp is dimmer, so it compresses later.
    pub fn derive(&self, u: &Upd) -> (f32, f32) {
        let w = self.p[1].wear_eff(u.env.age);
        let heat = (1.0 - 0.01 * (u.env.t_amb - 25.0)).clamp(0.6, 1.6);
        (ratio(&self.p[1], u, 0.0) * heat * (1.0 + w * (1.5 + self.p[1].draw2 * u.env.chaos)), 1.0 - 0.3 * self.p[0].wear_eff(u.env.age))
    }
    /// The gain reduction now, decibels.
    pub fn reduction_db(&self) -> f32 {
        self.fast.max(self.slow)
    }
}
impl BlockImpl for OptoComp {
    parts_impl!(4);
    fn update(&mut self, u: &Upd, k: &[f32; MAXK]) {
        (self.cell, self.lamp) = self.derive(u);
        self.pr = exp_map(k[0], 0.1, 10.0);
        self.gain = exp_map(k[1], 0.25, 4.0) * (1.0 + 0.25 * (self.p[2].state(u.env, u.th.q1, 0.0).value / self.p[2].spec.nominal - 1.0));
        let ratio_now = OPTO_RATIO[(k[2] >= 0.5) as usize] * ratio(&self.p[3], u, 0.0);
        self.slope = 1.0 - 1.0 / ratio_now.max(1.0);
    }
    fn process(&mut self, i: &[Buf; MAXI], o: &mut [Buf; MAXO], n: usize, c: &Ctx) {
        let (k_peak, k_att, k_fast, k_fill, k_slow) = (k_of(0.005, c.sr), k_of(OPTO_ATTACK_S, c.sr), k_of(OPTO_FAST_S * self.cell, c.sr), k_of(OPTO_FILL_S, c.sr), k_of(OPTO_SLOW_S * self.cell, c.sr));
        let scale = self.pr * self.lamp / OPTO_THRESH_V;
        for s in 0..n {
            let side = i[1][s].abs();
            self.peak = if side > self.peak { side } else { flush(self.peak - self.peak * k_peak) };
            // how many decibels the lamp is driven past the point where the cell starts to see it
            let over = (20.0 * (self.peak * scale).max(1.0).log10()).min(40.0);
            let want = over * self.slope;
            self.fast += (want - self.fast) * if want > self.fast { k_att } else { k_fast };
            // the slow part fills while the cell is lit and empties by itself
            let aim = OPTO_HELD * self.fast;
            self.slow = flush(self.slow + (aim - self.slow) * if aim > self.slow { k_fill } else { k_slow });
            let gr = self.fast.max(self.slow);
            o[0][s] = (i[0][s] * self.gain * (-0.115_129_25 * gr).exp()).clamp(-RAIL_V, RAIL_V);
            o[1][s] = (0.5 * gr).min(10.0);
        }
    }
    fn metric(&self, u: &Upd, _k: &[f32; MAXK]) -> f32 {
        1000.0 * OPTO_FAST_S * (self.derive(u).0 - 1.0)
    }
    fn reset(&mut self) {
        (self.peak, self.fast, self.slow) = (0.0, 0.0, 0.0);
    }
}
