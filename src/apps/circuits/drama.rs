//! DRAMA mode (milestone M8): worn parts that fail audibly, with character. Opt-in, off at start, never saved in a
//! preset, never moved by RANDOM or MUTATE, and left by SAFE RESET.
//!
//! Four failures, each chosen from the wear the part model already computes (`Part::wear_eff`), never from the clock:
//! a part fails only once its effective wear is at least `FAIL_FROM` (0.9), and the severity ramps from 0 there to 1 at
//! wear 1. A part at wear 1 is reached by AGE (an electrolytic) or by the player setting the part's own wear on the
//! WEAR page (the way to fail a transistor, whose AGE weight is 0.4).
//!
//! * Lifted-cap squeal: a film, ceramic or electrolytic capacitor of the patch (the most worn one; SERIAL breaks ties)
//!   has lost a lead. A tone at the frequency `1 / (2 pi sqrt(L C))` of that capacitor and an assumed 1 mH of lead and
//!   trace (`LEAD_H`), clamped to 200 Hz to 8 kHz, follows the loudest note's envelope. It is a parametric tone at the
//!   loop model's frequency, not a feedback simulation of the circuit, and motorboating below 20 Hz is not modelled.
//! * Dying reservoir hum: the supply's reservoir (capacity down by half, ESR times ten at severity 1) puts the ripple
//!   of `Supply` on the output at twice the mains frequency: the saw of the discharge plus the ESR spike.
//! * Drifting transistor: the converter transistor's Vbe offset random-walks (an Ornstein-Uhlenbeck walk drawn from
//!   SERIAL, 100 steps a second) inside plus or minus 100 cents times the severity; it moves the pitch.
//! * Thermal runaway: a transistor stage whose saturation current doubles every 5 K heats itself (`RUN_RTH` K/W, a time
//!   constant of 4 s): the current grows until it hits the stage's limit, the sound brightens, distorts and swells, then
//!   warbles as the rail collapses. SERIAL and TEMP set when it starts.
//!
//! Two transistors can fail: the most worn one drifts and the second one runs away; with only one failing, an even
//! SERIAL drifts and an odd one runs away. With DRAMA on the output also passes a soft limiter whose ceiling is
//! -3 dBFS. Nothing here allocates, locks or reads the clock: all state is plain numbers, and the random walk is a hash
//! of (SERIAL, step), so it is the same for the same SERIAL whatever the buffer size.
use super::graph::{MAINS_HZ, OUT_VOLTS};
use super::model::part::PartKind;
use super::model::rng;

/// -3 dBFS.
pub const CEILING: f32 = 0.707_946;
/// The limiter's knee: below this the signal passes untouched.
pub const KNEE: f32 = 0.5;
pub const FAIL_FROM: f32 = 0.9;
/// SAFE RESET fades the output over this long, seconds.
pub const FADE_S: f32 = 0.05;
const FADE_IN_S: f32 = 0.005;
/// The inductance of a lifted bypass capacitor's lead and trace (assumed, not measured), henries.
pub const LEAD_H: f32 = 1.0e-3;
pub const SQUEAL_HZ: (f32, f32) = (200.0, 8000.0);
/// What the unit draws while the hum is judged, amps.
pub const HUM_LOAD_A: f32 = 0.3;
/// How much of the rail ripple reaches the audio path (assumed, fitted so a spent reservoir is plainly audible).
pub const HUM_COUPLING: f32 = 0.2;
/// The ESR spike is this fraction of the cycle wide.
const SPIKE_W: f32 = 0.12;
pub const DRIFT_CENTS: f32 = 100.0;
pub const DRIFT_TAU_S: f32 = 30.0;
/// Cents per square root of a second at severity 1.
pub const DRIFT_SIGMA: f32 = 10.0;
/// The slow states (the walk, the temperature) step this often, in steps per second.
pub const STEP_HZ: f32 = 100.0;
pub const RUN_TAU_S: f32 = 4.0;
/// Kelvin per watt of the stage at severity 1.
pub const RUN_RTH: f32 = 80.0;
pub const RUN_V: f32 = 15.0;
pub const RUN_I0: f32 = 0.02;
/// The saturation current doubles every this many kelvin.
pub const RUN_DOUBLE_K: f32 = 5.0;
/// The stage's current limit, times its starting current.
pub const RUN_I_LIMIT: f32 = 4.0;

/// The part a failure is on: where it is (block, part slot; the supply is block `MAX_BLOCKS`) and what it is now.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pick {
    pub block: usize,
    pub slot: usize,
    pub wear: f32,
    /// the capacitance in farads (capacitors and the reservoir)
    pub value: f32,
    pub esr: f32,
    /// the SERIAL's tie-break between equally worn parts
    pub key: f32,
}

/// The candidates of one control-rate look at the patch.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Scan {
    pub cap: Option<Pick>,
    /// the two most worn transistors
    pub bjt: [Option<Pick>; 2],
    pub supply: Option<Pick>,
}

impl Scan {
    pub fn offer_cap(&mut self, p: Pick) {
        if self.cap.is_none_or(|c| (p.wear, p.key) > (c.wear, c.key)) {
            self.cap = Some(p);
        }
    }
    pub fn offer_bjt(&mut self, p: Pick) {
        let better = |a: &Pick, b: &Option<Pick>| b.is_none_or(|c| (a.wear, a.key) > (c.wear, c.key));
        if better(&p, &self.bjt[0]) {
            self.bjt[1] = self.bjt[0];
            self.bjt[0] = Some(p);
        } else if better(&p, &self.bjt[1]) {
            self.bjt[1] = Some(p);
        }
    }
}

/// Does a part kind count as a capacitor for the squeal and a transistor for the other two.
pub fn is_cap(k: PartKind) -> bool {
    matches!(k, PartKind::CapFilm | PartKind::CapCeramic | PartKind::CapElectro)
}

/// 0 below wear 0.9, 1 at wear 1.
pub fn severity(wear: f32) -> f32 {
    ((wear - FAIL_FROM) / (1.0 - FAIL_FROM)).clamp(0.0, 1.0)
}

/// The frequency of the lifted capacitor's loop.
pub fn squeal_hz(c: f32) -> f32 {
    (1.0 / (std::f32::consts::TAU * (LEAD_H * c.max(1e-12)).sqrt())).clamp(SQUEAL_HZ.0, SQUEAL_HZ.1)
}

/// Peak-to-peak ripple of the spent reservoir in volts, as the output sees it (`HUM_COUPLING`), and the share that is the
/// saw of the discharge and the ESR spike.
pub fn hum_pp(p: &Pick, sev: f32) -> (f32, f32, f32) {
    let c = (p.value * (1.0 - 0.5 * sev)).max(1e-9);
    let esr = p.esr * (1.0 + 9.0 * sev);
    let saw = HUM_LOAD_A / (2.0 * MAINS_HZ * c) * HUM_COUPLING;
    let spike = HUM_LOAD_A * 2.0 * esr * HUM_COUPLING;
    (saw + spike, saw, spike)
}

/// The soft limiter: untouched under the knee, a tanh shoulder up to the ceiling above it.
#[inline]
pub fn limit(x: f32) -> f32 {
    let a = x.abs();
    if a <= KNEE {
        x
    } else {
        let t = KNEE + (CEILING - KNEE) * ((a - KNEE) / (CEILING - KNEE)).tanh();
        t.copysign(x)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Fade {
    Idle,
    Out(f32),
    In(f32),
}

pub struct Drama {
    /// severities now: squeal, hum, drift, runaway
    pub sev: [f32; 4],
    /// the part each failure is on now (None while its severity is 0)
    pub failed: [Option<(usize, usize)>; 4],
    pub squeal_hz: f32,
    /// the hum's peak amplitude as a fraction of full scale (the model's level)
    pub hum_peak: f32,
    /// the transistor stage's current over its starting current
    pub rel_current: f32,
    /// the pitch offset the drifting transistor adds, cents
    pub cents: f32,
    env: f32,
    ph_sq: f32,
    ph_hum: f32,
    ph_warble: f32,
    rise_k: f32,
    since: f32,
    ticks: u32,
    fade: Fade,
    gain: f32,
}

/// What `process` tells the engine.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Step {
    /// SAFE RESET finished fading out: stop the voices
    pub cleared: bool,
}

impl Default for Drama {
    fn default() -> Self {
        Drama::new()
    }
}

impl Drama {
    pub const fn new() -> Drama {
        Drama { sev: [0.0; 4], failed: [None; 4], squeal_hz: 0.0, hum_peak: 0.0, rel_current: 1.0, cents: 0.0, env: 0.0, ph_sq: 0.0, ph_hum: 0.0, ph_warble: 0.0, rise_k: 0.0, since: 0.0, ticks: 0, fade: Fade::Idle, gain: 1.0 }
    }
    /// Every failure state back to a healthy start (what SAFE RESET and turning DRAMA off do).
    pub fn clear(&mut self) {
        *self = Drama::new();
    }
    /// SAFE RESET: fade the output out over `FADE_S`, then clear.
    pub fn begin_reset(&mut self) {
        if self.fade == Fade::Idle {
            self.fade = Fade::Out(0.0);
        }
    }
    pub fn resetting(&self) -> bool {
        self.fade != Fade::Idle
    }

    /// Who fails, from the scan: (severity, part) of the squeal, the hum, the drift and the runaway.
    fn roles(&self, scan: &Scan, serial: u32) -> ([f32; 4], [Option<Pick>; 4]) {
        let mut sev = [0.0f32; 4];
        let mut who: [Option<Pick>; 4] = [None; 4];
        if let Some(c) = scan.cap {
            sev[0] = severity(c.wear);
            who[0] = Some(c);
        }
        if let Some(s) = scan.supply {
            sev[1] = severity(s.wear);
            who[1] = Some(s);
        }
        let s0 = scan.bjt[0].map_or(0.0, |p| severity(p.wear));
        let s1 = scan.bjt[1].map_or(0.0, |p| severity(p.wear));
        if s0 > 0.0 && s1 > 0.0 {
            (sev[2], who[2]) = (s0, scan.bjt[0]);
            (sev[3], who[3]) = (s1, scan.bjt[1]);
        } else if s0 > 0.0 {
            // one transistor: SERIAL says which way it goes
            let k = if serial % 2 == 0 { 2 } else { 3 };
            (sev[k], who[k]) = (s0, scan.bjt[0]);
        }
        for k in 0..4 {
            if sev[k] <= 0.0 {
                who[k] = None;
            }
        }
        (sev, who)
    }

    /// Runs the failures over one block of audio (in place). `t_amb` is the room, `rate` the sample rate.
    pub fn process(&mut self, scan: &Scan, serial: u32, t_amb: f32, rate: f32, l: &mut [f32], r: &mut [f32]) -> Step {
        let mut step = Step::default();
        let (sev, who) = self.roles(scan, serial);
        self.sev = sev;
        for k in 0..4 {
            self.failed[k] = who[k].map(|p| (p.block, p.slot));
        }
        let rate = rate.max(8000.0);
        if let Some(c) = who[0] {
            self.squeal_hz = squeal_hz(c.value);
        }
        let mut hum = (0.0, 0.0);
        self.hum_peak = 0.0;
        if let Some(s) = who[1] {
            let (pp, saw, _) = hum_pp(&s, sev[1]);
            self.hum_peak = pp / OUT_VOLTS * 0.5;
            hum = (pp / OUT_VOLTS, saw / pp.max(1e-12));
        }
        let hum_f = 2.0 * MAINS_HZ;
        let sq_a = if who[0].is_some() { sev[0] } else { 0.0 };
        let step_len = rate / STEP_HZ;
        let (att, rel) = (1.0 - (-1.0 / (0.005 * rate)).exp(), 1.0 - (-1.0 / (0.15 * rate)).exp());
        let n = l.len().min(r.len());
        for i in 0..n {
            self.since += 1.0;
            if self.since >= step_len {
                self.since -= step_len;
                self.slow(sev, serial, t_amb, 1.0 / STEP_HZ);
            }
            let (mut a, mut b) = (if l[i].is_finite() { l[i] } else { 0.0 }, if r[i].is_finite() { r[i] } else { 0.0 });
            let m = a.abs().max(b.abs());
            self.env += (m - self.env) * if m > self.env { att } else { rel };
            // runaway: the stage's current is the drive; at the limit the rail collapses and the drive warbles
            if sev[3] > 0.0 {
                let collapse = ((self.rise_k - 10.0) / 15.0).clamp(0.0, 1.0);
                self.ph_warble = (self.ph_warble + 2.7 / rate).fract();
                let warble = 1.0 - 0.5 * collapse * (0.5 + 0.5 * (std::f32::consts::TAU * self.ph_warble).sin());
                let drive = (1.0 + 3.0 * (self.rel_current - 1.0)) * warble;
                a = CEILING * (a * drive / CEILING).tanh();
                b = CEILING * (b * drive / CEILING).tanh();
            }
            let mut add = 0.0;
            if sq_a > 0.0 {
                self.ph_sq = (self.ph_sq + self.squeal_hz / rate).fract();
                add += sq_a * (0.6 * self.env).min(0.25) * (std::f32::consts::TAU * self.ph_sq).sin();
            }
            if hum.0 > 0.0 {
                self.ph_hum = (self.ph_hum + hum_f / rate).fract();
                let p = self.ph_hum;
                // the discharge ramps down over the cycle; the ESR makes a narrow spike as the current switches on
                let saw = hum.1 * (0.5 - p);
                let spike = (1.0 - hum.1) * if p < SPIKE_W { 1.0 - SPIKE_W } else { -SPIKE_W };
                add += hum.0 * (saw + spike);
            }
            let g = self.fade_gain(rate, &mut step);
            l[i] = limit(a + add) * g;
            r[i] = limit(b + add) * g;
        }
        step
    }

    /// The slow states at 100 steps a second: the drifting transistor's walk and the runaway stage's temperature.
    fn slow(&mut self, sev: [f32; 4], serial: u32, t_amb: f32, dt: f32) {
        self.ticks = self.ticks.wrapping_add(1);
        if sev[2] > 0.0 {
            let n = rng::gauss(rng::hash(serial, 0xD217, self.ticks));
            let walk = -self.cents / DRIFT_TAU_S * dt + DRIFT_SIGMA * sev[2] * dt.sqrt() * n;
            self.cents = (self.cents + walk).clamp(-DRIFT_CENTS * sev[2], DRIFT_CENTS * sev[2]);
        } else {
            self.cents *= 1.0 - dt;
        }
        let target = if sev[3] > 0.0 {
            let f = 2f32.powf((self.rise_k / RUN_DOUBLE_K).min(12.0));
            self.rel_current = f.min(RUN_I_LIMIT);
            let seed = 0.3 + 0.4 * rng::unit01(rng::hash(serial, 0xD7A9, 0)) + 0.04 * (t_amb - 25.0).max(0.0);
            RUN_RTH * sev[3] * RUN_V * RUN_I0 * self.rel_current + seed * sev[3]
        } else {
            0.0
        };
        self.rise_k += (target - self.rise_k) * (1.0 - (-dt / RUN_TAU_S).exp());
        if sev[3] <= 0.0 {
            self.rel_current = 1.0 + (self.rel_current - 1.0) * (1.0 - dt);
        }
    }

    fn fade_gain(&mut self, rate: f32, step: &mut Step) -> f32 {
        match self.fade {
            Fade::Idle => 1.0,
            Fade::Out(p) => {
                let g = 1.0 - p / (FADE_S * rate);
                if g <= 0.0 {
                    step.cleared = true;
                    self.clear();
                    self.fade = Fade::In(0.0);
                    self.gain = 0.0;
                    0.0
                } else {
                    self.fade = Fade::Out(p + 1.0);
                    g
                }
            }
            Fade::In(p) => {
                let g = p / (FADE_IN_S * rate);
                if g >= 1.0 {
                    self.fade = Fade::Idle;
                    1.0
                } else {
                    self.fade = Fade::In(p + 1.0);
                    g
                }
            }
        }
    }
}
