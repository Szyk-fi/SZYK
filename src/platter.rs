//! The platter: the small motorised direct-drive disc that takes the joystick's place on the Rove.
//!
//! It behaves like a turntable platter the size of a thumb: it spins by itself, it can be held and turned, and it
//! can push back. It reads its own position. This file is the whole of it as software sees it:
//!
//! * `Reading`: what an app is told (the angle, unwrapped; the angular velocity; whether a hand is on it).
//! * `Motor`: what an app asks of the motor each frame (a speed, a torque limit, a haptic profile, drag, or a hold).
//! * `Port`: where the driver publishes readings and takes the motor command. Readings are atomics, so an audio
//!   thread may read them; the motor command is for the screen thread only.
//! * `Model` and `Sim`: the stand-in for the hardware in the simulator (inertia, motor torque, friction, a hand),
//!   on a fixed 1 kHz tick, so the same commands always give the same motion.
//! * `Bench`: the simulator's one platter, run by a thread at the model's tick, with the hand the shell gives it.
//! * `Follower`: turns the readings into a smooth position for every audio sample.
//!
//! EVERY PHYSICAL NUMBER HERE IS AN ESTIMATE until the real motor (Constar BO2008NBH2B) and the real disc are
//! measured. They are named constants so the measurement can replace them in one place; docs/PLATTER.md lists what
//! must be measured and what a firmware driver has to deliver.

use std::f64::consts::TAU;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};

/// The slowest and fastest speed the motor must hold by itself (the owner's requirement), in rpm.
pub const MIN_RPM: f32 = 1.0;
pub const MAX_RPM: f32 = 300.0;
/// The model's tick and the rate the driver is assumed to publish readings at.
pub const TICK_HZ: f64 = 1000.0;
const DT: f64 = 1.0 / TICK_HZ;
/// Position resolution assumed: a 14-bit magnetic encoder on the shaft. ESTIMATE (the part is not chosen).
pub const COUNTS_PER_REV: f64 = 16384.0;
/// Moment of inertia of disc and rotor, kg m^2. ESTIMATE: a 30 mm disc with a weighted rim.
pub const INERTIA: f64 = 2.0e-5;
/// The most torque the motor can give, mN m. ESTIMATE from the motor's size, not from a data sheet.
pub const MAX_TORQUE_MNM: f32 = 8.0;
/// Dry friction of the bearing, mN m. ESTIMATE.
pub const COULOMB_MNM: f64 = 0.02;
/// Viscous friction, N m s / rad. ESTIMATE.
pub const VISCOUS: f64 = 2.0e-6;
/// The most drag an app may ask for, mN m per rad/s.
pub const MAX_DRAG: f32 = 4.0;
/// The speed loop's time constant with torque to spare, seconds.
const SPEED_TAU: f64 = 0.02;
/// The position loop of `Motor::hold`, N m / rad.
pub const HOLD_K: f64 = 0.3;
/// The fastest a held angle may be moving, rad/s (the motor's top speed, 300 rpm, and a little over).
pub const HOLD_RATE_MAX: f32 = 40.0;
/// A held angle runs on at its rate for at most this long after a command (an app that stops commanding stops it).
const HOLD_AGE_MAX: f64 = 0.1;
/// An end stop's wall, N m / rad (the torque limit caps it).
const STOP_K: f64 = 0.5;
/// The simulated hand: a stiff spring and damper between the finger and the disc, and the most it can push.
const HAND_K: f64 = 0.5;
const HAND_MAX: f64 = 0.05;

pub fn rpm_to_rads(rpm: f32) -> f64 {
    rpm as f64 * TAU / 60.0
}
pub fn rads_to_rpm(w: f64) -> f32 {
    (w * 60.0 / TAU) as f32
}

/// What the platter tells an app.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Reading {
    /// The angle in radians, clockwise positive, unwrapped: it keeps counting over whole turns.
    pub angle: f64,
    /// The angular velocity, radians per second.
    pub velocity: f32,
    /// A hand is on the platter.
    pub touched: bool,
    /// False when there is no platter (a SNAP, a host that runs none): the other fields are then zero.
    pub present: bool,
    /// The driver's clock when this was read, microseconds.
    pub stamp_us: u64,
}

impl Reading {
    pub fn rpm(&self) -> f32 {
        rads_to_rpm(self.velocity as f64)
    }
}

/// What the platter feels like under the hand. Strengths are torques in mN m; the motor's torque limit caps them.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Haptic {
    /// Nothing added.
    #[default]
    Free,
    /// `count` notches a turn, the first at angle 0; `strength` is the peak torque pulling into a notch.
    Detents { count: u16, strength: f32 },
    /// A spring toward `centre` (radians), `strength` mN m per radian away from it.
    Spring { centre: f64, strength: f32 },
    /// Walls at `lo` and `hi` (radians); `strength` is the most torque a wall gives.
    Stops { lo: f64, hi: f64, strength: f32 },
}

/// What an app asks of the motor. An app sets one of these every frame; `Motor::OFF` leaves the platter free.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Motor {
    /// The speed to hold, rpm, signed (clockwise positive). 0 = no speed is held. Otherwise 1 to 300.
    pub rpm: f32,
    /// The torque limit, mN m, 0 to `MAX_TORQUE_MNM`: how hard the motor may push for everything it does.
    /// A low limit is a slipmat: the hand wins easily and the platter picks up speed slowly.
    pub torque: f32,
    pub haptic: Haptic,
    /// Drag added against the motion, mN m per rad/s, 0 to `MAX_DRAG`.
    pub drag: f32,
    /// Hold this angle (radians) instead of a speed: the motor turns the platter there and keeps it there.
    pub hold: Option<f64>,
    /// With `hold`: how fast the held angle is moving, rad/s (0: it stands still). The held angle then runs on at this
    /// rate from the moment the command arrives, so an app that sends a new target 30 times a second gets a smooth
    /// moving target (a position loop with velocity feed-forward) and not a staircase. Etch uses it to play a curve.
    pub hold_rate: f32,
}

impl Motor {
    pub const OFF: Motor = Motor { rpm: 0.0, torque: 0.0, haptic: Haptic::Free, drag: 0.0, hold: None, hold_rate: 0.0 };

    pub fn spin(rpm: f32, torque: f32) -> Motor {
        Motor { rpm, torque, ..Motor::OFF }
    }
    pub fn feel(haptic: Haptic, torque: f32) -> Motor {
        Motor { haptic, torque, ..Motor::OFF }
    }

    /// The command with every number inside what the motor can do. A speed under 1 rpm that is not 0 becomes 1 rpm.
    pub fn sane(self) -> Motor {
        let fin = |v: f32| if v.is_finite() { v } else { 0.0 };
        let rpm = fin(self.rpm);
        Motor {
            rpm: if rpm == 0.0 { 0.0 } else { rpm.signum() * rpm.abs().clamp(MIN_RPM, MAX_RPM) },
            torque: fin(self.torque).clamp(0.0, MAX_TORQUE_MNM),
            haptic: self.haptic,
            drag: fin(self.drag).clamp(0.0, MAX_DRAG),
            hold: self.hold.filter(|h| h.is_finite()),
            hold_rate: fin(self.hold_rate).clamp(-HOLD_RATE_MAX, HOLD_RATE_MAX),
        }
    }
}

impl Default for Motor {
    fn default() -> Motor {
        Motor::OFF
    }
}

/// 33 1/3 rpm, the speed the feel is measured at.
pub const RPM_33F: f32 = 100.0 / 3.0;
/// The Technics SL-1200 MK2's figures (service manual; docs/PLATTER.md has the sources): starting torque 1.5 kg cm
/// (0.147 N m), 33 1/3 rpm reached from standstill in 0.7 s, brake to a stop within 1.0 s. The platter inertia worked out
/// from them (constant torque: J = T t / w) is 0.0295 kg m^2; a 2 kg, 332 mm disc would be 0.0276 as a solid disc.
pub const SL1200_INERTIA: f64 = 0.0295;
pub const SL1200_START_S: f64 = 0.7;
pub const SL1200_BRAKE_S: f64 = 1.0;
/// How long the SL-1200's platter coasts (time constant) with the motor off and no brake. NOT in any data sheet: an
/// estimate for a heavy direct-drive platter on a good bearing.
pub const SL1200_COAST_S: f64 = 20.0;
/// The real disc and rotor of the Rove's motor with a 23 x 1 mm steel disc (docs/PLATTER.md section 5a), kg m^2.
pub const ROVE_DISC_INERTIA: f64 = 4.2e-7;
/// The BO2008's stall torque at 7.6 V, mN m (KOCO drawing).
pub const BO2008_STALL_MNM: f32 = 5.2;
/// The virtual platter's speed loop, seconds.
const VIRT_TAU: f64 = 0.02;
/// A `drag` this big (mN m per rad/s) is the whole of the virtual platter's brake (Scribble's stop uses 0.3).
const BRAKE_DRAG_FULL: f64 = 0.3;
/// A virtual platter slower than this (rad/s) with no speed asked of it has stopped.
const VIRT_REST: f64 = 0.02;

/// The numbers of the platter model that are estimates and that an app may be allowed to change.
///
/// Two layers. The REAL platter: `inertia` (disc and rotor), `torque_ceiling` (what the motor can give) and `hold_k`
/// (the position loop of `Motor::hold`). And the FEEL layer, which the controller renders and the motor only carries
/// out: a virtual platter of `virt_inertia` that a speed command spins up (in `start_s` to 33 1/3 rpm), a brake
/// (`brake_s` to stop from 33 1/3 rpm) and a coast (`coast_s`), joined to the real disc by a slip clutch that can give
/// no more than the torque ceiling (docs/PLATTER.md section 5b). `virt_inertia` 0 turns the layer off.
///
/// The default is the Technics SL-1200's feel on the BO2008's real disc and ceiling (`technics`); the old simulator
/// estimate is `sim_estimate` (a 200 g cm^2 disc, 8 mN m, no feel layer). Etch sets them from its MOTOR settings.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ModelParams {
    /// Disc and rotor, kg m^2.
    pub inertia: f64,
    /// The most torque the motor can give, mN m (a command above it is cut to it).
    pub torque_ceiling: f32,
    /// The position loop of `Motor::hold`, N m / rad.
    pub hold_k: f64,
    /// The virtual platter's inertia, kg m^2 (0: no feel layer).
    pub virt_inertia: f64,
    /// Seconds for the virtual platter to reach 33 1/3 rpm from rest (sets its drive torque).
    pub start_s: f64,
    /// Seconds for it to stop from 33 1/3 rpm under a full brake (a `drag` of 0.3 or more).
    pub brake_s: f64,
    /// The time constant of its coast with no drive and no brake, seconds.
    pub coast_s: f64,
}

impl Default for ModelParams {
    fn default() -> ModelParams {
        ModelParams::technics()
    }
}

impl ModelParams {
    /// The default: a Technics SL-1200 as far as a BO2008 can render it.
    pub fn technics() -> ModelParams {
        ModelParams {
            inertia: ROVE_DISC_INERTIA,
            torque_ceiling: BO2008_STALL_MNM,
            hold_k: HOLD_K,
            virt_inertia: SL1200_INERTIA,
            start_s: SL1200_START_S,
            brake_s: SL1200_BRAKE_S,
            coast_s: SL1200_COAST_S,
        }
    }
    /// The simulator's first estimate, the model the platter always was before the feel layer: 200 g cm^2, 8 mN m, none.
    pub fn sim_estimate() -> ModelParams {
        ModelParams { inertia: INERTIA, torque_ceiling: MAX_TORQUE_MNM, hold_k: HOLD_K, virt_inertia: 0.0, ..ModelParams::technics() }
    }
    /// Moment of inertia in g cm^2 (1 g cm^2 = 1e-7 kg m^2).
    pub fn inertia_gcm2(&self) -> f64 {
        self.inertia * 1e7
    }
    /// The virtual platter's drive torque (N m): what it takes to reach 33 1/3 rpm in `start_s`.
    pub fn drive_torque(&self) -> f64 {
        self.virt_inertia * rpm_to_rads(RPM_33F) / self.start_s
    }
    /// The model is stepped in the 1 ms tick; a light disc under a stiff loop is stepped in finer parts (the same
    /// number every time, so the same commands still give the same motion). With the old numbers it is one part,
    /// and the arithmetic is exactly what it was before there were parameters.
    fn substeps(&self) -> u32 {
        let stiff = self.hold_k.max(HAND_K).max(STOP_K);
        let w = (stiff / self.inertia.max(1e-9)).sqrt();
        let mut n = (2.0 * w * DT / 0.6).ceil() as u32;
        if self.virt_inertia > 0.0 {
            // the slip clutch's gain (the ceiling over 33 1/3 rpm) acts on the light disc
            let b = self.torque_ceiling as f64 * 1e-3 / rpm_to_rads(RPM_33F);
            n = n.max((b * DT / self.inertia.max(1e-9) / 0.6).ceil() as u32);
        }
        n.clamp(1, 16)
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Hand {
    on: bool,
    pos: f64,
    target: f64,
    rate: f64,
}

/// The disc, the motor and a hand, advanced one tick at a time.
#[derive(Clone, Copy, Debug, Default)]
pub struct Model {
    pub params: ModelParams,
    pub angle: f64,
    /// Radians per second.
    pub vel: f64,
    integ: f64,
    /// The last held angle and rate commanded, and how long ago it arrived (see `Motor::hold_rate`).
    hold_cmd: Option<f64>,
    hold_rate_cmd: f32,
    hold_age: f64,
    hand: Hand,
    /// The feel layer: the virtual platter is running, its speed and the integral of its speed loop.
    pub virt_on: bool,
    pub virt_vel: f64,
    integ_v: f64,
    /// The torque the slip clutch put on the disc in the last step, N m (0 with no feel layer).
    pub clutch: f64,
    pub ticks: u64,
}

impl Model {
    /// The motor's torque for this tick, N m.
    fn motor_torque(&mut self, m: &Motor, dt: f64) -> f64 {
        let (inertia, hold_k) = (self.params.inertia, self.params.hold_k);
        let lim = (m.torque.min(self.params.torque_ceiling)) as f64 * 1e-3;
        if lim <= 0.0 {
            self.integ = 0.0;
            self.virt_on = false;
            return 0.0;
        }
        let (th, w) = (self.angle, self.vel);
        let damp = |k: f64| 1.4 * (k * inertia).sqrt();
        let mut t = 0.0;
        if let Some(h) = m.hold {
            self.integ = 0.0;
            // a position command is the app's own servo: it is not a platter to be made heavy (docs/PLATTER.md 5b)
            self.virt_on = false;
            if self.hold_cmd != Some(h) || self.hold_rate_cmd != m.hold_rate {
                (self.hold_cmd, self.hold_rate_cmd, self.hold_age) = (Some(h), m.hold_rate, 0.0);
            } else {
                self.hold_age += dt;
            }
            let v = m.hold_rate as f64;
            let target = h + v * self.hold_age.min(HOLD_AGE_MAX);
            t += hold_k * (target - th) - 2.0 * (hold_k * inertia).sqrt() * (w - v);
        } else {
            self.hold_cmd = None;
        }
        // the feel layer: a speed command (or the coast and brake that follow one) acts on the virtual platter
        // a haptic profile (detents, spring, stops) is the app's own feel of the real disc: it ends the layer
        if m.rpm == 0.0 && !matches!(m.haptic, Haptic::Free) {
            self.virt_on = false;
        }
        let virt = m.hold.is_none() && self.params.virt_inertia > 0.0 && (m.rpm != 0.0 || self.virt_on);
        if virt {
            t += self.virtual_platter(m, dt, lim);
        } else if m.rpm != 0.0 {
            let e = rpm_to_rads(m.rpm) - w;
            let kp = inertia / SPEED_TAU;
            // the integral part is what holds 1 rpm against the bearing's friction; it does not wind up while the
            // motor is already at its limit (a hand holding the platter), so letting go does not overshoot
            if (kp * e + self.integ).abs() < lim || e * self.integ < 0.0 {
                self.integ = (self.integ + e * kp / 0.1 * dt).clamp(-lim, lim);
            }
            t += kp * e + self.integ;
        } else {
            self.integ = 0.0;
        }
        match m.haptic {
            Haptic::Free => {}
            Haptic::Detents { count, strength } => {
                let (n, s) = (count.max(1) as f64, strength.max(0.0) as f64 * 1e-3);
                t += -s * (n * th).sin() - damp(s * n) * w;
            }
            Haptic::Spring { centre, strength } => {
                let k = strength.max(0.0) as f64 * 1e-3;
                t += -k * (th - centre) - damp(k) * w;
            }
            Haptic::Stops { lo, hi, strength } => {
                let cap = strength.max(0.0) as f64 * 1e-3;
                let over = if th > hi { th - hi } else if th < lo { th - lo } else { 0.0 };
                if over != 0.0 {
                    // a wall that does not bounce: the spring and the damping are each held to the wall's strength,
                    // so the damping is not swamped while the platter is deep in the wall and it comes back slowly
                    t += (-STOP_K * over).clamp(-cap, cap) + (-damp(STOP_K) * w).clamp(-cap, cap);
                }
            }
        }
        // with the feel layer running, drag is the virtual platter's brake (above), not a load on the light disc
        if !virt {
            t -= m.drag as f64 * 1e-3 * w;
            self.clutch = 0.0;
        }
        t.clamp(-lim, lim)
    }

    /// One step of the feel layer; returns the torque the motor puts on the real disc (N m).
    ///
    /// A virtual platter (inertia `virt_inertia`) is driven by a speed loop that cannot give more than the drive
    /// torque (so it reaches 33 1/3 rpm in `start_s`), braked by a `drag` (constant torque, a full brake stops it from
    /// 33 1/3 rpm in `brake_s`) and slowed by a coast. The real disc follows it through a slip clutch: a speed-difference
    /// gain that reaches the torque limit at one 33 1/3 rpm of difference and gives no more. A hand holding the disc
    /// is pushed on with at most the limit (the clutch slips), and the virtual platter, which carries the same
    /// torque back, hardly notices. Everything here is the controller; the motor only supplies the clutch's torque.
    fn virtual_platter(&mut self, m: &Motor, dt: f64, lim: f64) -> f64 {
        let p = self.params;
        let jv = p.virt_inertia;
        let w33 = rpm_to_rads(RPM_33F);
        if !self.virt_on {
            // joins the platter as it is, so nothing jumps
            (self.virt_on, self.virt_vel, self.integ_v, self.integ) = (true, self.vel, 0.0, 0.0);
        }
        let tau_max = p.drive_torque();
        let tau_brk = jv * w33 / p.brake_s;
        let mut drive = 0.0;
        if m.rpm != 0.0 {
            let e = rpm_to_rads(m.rpm) - self.virt_vel;
            let kp = jv / VIRT_TAU;
            if (kp * e + self.integ_v).abs() < tau_max || e * self.integ_v < 0.0 {
                self.integ_v = (self.integ_v + e * kp / 0.1 * dt).clamp(-tau_max, tau_max);
            }
            drive = (kp * e + self.integ_v).clamp(-tau_max, tau_max);
        } else {
            self.integ_v = 0.0;
        }
        // the slip clutch (never more than the disc can take in this step, so it does not overshoot)
        let dw = self.virt_vel - self.vel;
        let bc = lim / w33;
        if (bc * dw + self.integ).abs() < lim || dw * self.integ < 0.0 {
            // the integral is there to make up the disc's own friction, so it is held to that (a hand that holds the disc
            // for a second must not wind it up, or letting go would throw the disc down by the whole limit)
            let fric = 1.5 * (COULOMB_MNM * 1e-3 + VISCOUS * self.virt_vel.abs());
            self.integ = (self.integ + dw * bc / 0.1 * dt).clamp(-lim.min(fric), lim.min(fric));
        }
        // (what the disc needs to just reach the virtual speed this step, and what its own friction takes)
        let room = p.inertia * dw.abs() / dt + COULOMB_MNM * 1e-3 + VISCOUS * self.vel.abs();
        let tc = (bc * dw + self.integ).clamp(-lim, lim).clamp(-room, room);
        // the brake only works when no speed is asked for
        let brake = if m.rpm == 0.0 && m.drag > 0.0 { (m.drag as f64 / BRAKE_DRAG_FULL).min(1.0).sqrt() * tau_brk } else { 0.0 };
        let brk = brake.min(jv * self.virt_vel.abs() / dt) * self.virt_vel.signum();
        self.virt_vel += (drive - jv / p.coast_s * self.virt_vel - tc - brk) / jv * dt;
        if m.rpm == 0.0 && self.virt_vel.abs() < VIRT_REST {
            (self.virt_on, self.virt_vel, self.integ) = (false, 0.0, 0.0);
        }
        self.clutch = tc;
        tc
    }

    /// One tick of 1 ms under motor command `m` (use `Motor::sane` first).
    pub fn tick(&mut self, m: &Motor) {
        let n = self.params.substeps();
        let dt = DT / n as f64;
        for _ in 0..n {
            self.step(m, dt);
        }
        self.ticks += 1;
    }

    fn step(&mut self, m: &Motor, dt: f64) {
        let inertia = self.params.inertia;
        let mut net = self.motor_torque(m, dt) - VISCOUS * self.vel;
        if self.hand.on {
            let step = self.hand.rate * dt;
            let d = self.hand.target - self.hand.pos;
            self.hand.pos += d.clamp(-step, step);
            net += (HAND_K * (self.hand.pos - self.angle) - 2.0 * (HAND_K * inertia).sqrt() * self.vel).clamp(-HAND_MAX, HAND_MAX);
        }
        let coul = COULOMB_MNM * 1e-3;
        let still = self.vel.abs() < 1e-4;
        if still && net.abs() <= coul {
            self.vel = 0.0;
        } else {
            let fr = coul * if still { net.signum() } else { self.vel.signum() };
            let next = self.vel + (net - fr) / inertia * dt;
            // friction stops the disc, it never turns it round
            self.vel = if !still && next * self.vel < 0.0 && net.abs() <= coul { 0.0 } else { next };
        }
        self.angle += self.vel * dt;
    }
}

/// The simulated platter: the model, the command it is under and the simulator's hand.
#[derive(Clone, Copy, Debug, Default)]
pub struct Sim {
    pub model: Model,
    pub motor: Motor,
    carry: f64,
}

impl Sim {
    pub fn new() -> Sim {
        Sim::default()
    }
    pub fn set_motor(&mut self, m: Motor) {
        self.motor = m.sane();
    }
    /// Sets the model's estimates (inertia, torque ceiling, hold stiffness), each brought inside a sane range.
    pub fn set_params(&mut self, p: ModelParams) {
        let fin = |v: f64, d: f64| if v.is_finite() { v } else { d };
        self.model.params = ModelParams {
            inertia: fin(p.inertia, INERTIA).clamp(1.0e-8, 1.0e-3),
            torque_ceiling: if p.torque_ceiling.is_finite() { p.torque_ceiling.clamp(0.1, MAX_TORQUE_MNM) } else { MAX_TORQUE_MNM },
            hold_k: fin(p.hold_k, HOLD_K).clamp(0.001, 1.0),
            // 0 is "no feel layer"; anything else is a platter from 1 kg cm^2 to 1 kg m^2
            virt_inertia: if p.virt_inertia.is_finite() && p.virt_inertia > 0.0 { p.virt_inertia.clamp(1.0e-4, 1.0) } else { 0.0 },
            start_s: fin(p.start_s, SL1200_START_S).clamp(0.05, 10.0),
            brake_s: fin(p.brake_s, SL1200_BRAKE_S).clamp(0.05, 20.0),
            coast_s: fin(p.coast_s, SL1200_COAST_S).clamp(0.5, 600.0),
        };
    }
    pub fn params(&self) -> ModelParams {
        self.model.params
    }
    /// Advances by `seconds` in whole ticks (the rest is carried to the next call).
    pub fn advance(&mut self, seconds: f64) {
        self.carry += seconds.max(0.0) * TICK_HZ;
        // a hair under one, so 4 ms asked for in floating point is four ticks and never three
        while self.carry >= 1.0 - 1e-9 {
            self.carry -= 1.0;
            let m = self.motor;
            self.model.tick(&m);
        }
    }
    /// A hand comes down on the platter where it is (and so stops it).
    pub fn grab(&mut self) {
        let a = self.model.angle;
        self.model.hand = Hand { on: true, pos: a, target: a, rate: 0.0 };
    }
    /// The hand moves to `angle` over `seconds`, taking the platter with it.
    pub fn hand_to(&mut self, angle: f64, seconds: f64) {
        if !self.model.hand.on {
            self.grab();
        }
        self.model.hand.target = angle;
        self.model.hand.rate = (angle - self.model.hand.pos).abs() / seconds.max(DT);
    }
    /// The hand turns the platter by `delta` radians over `seconds`.
    pub fn turn(&mut self, delta: f64, seconds: f64) {
        if !self.model.hand.on {
            self.grab();
        }
        let t = self.model.hand.target + delta;
        self.hand_to(t, seconds);
    }
    pub fn release(&mut self) {
        self.model.hand.on = false;
    }
    /// A brush of the finger (or one notch of a scroll wheel): the speed changes by `rads` at once.
    pub fn flick(&mut self, rads: f64) {
        self.model.vel += rads;
    }
    pub fn touched(&self) -> bool {
        self.model.hand.on
    }
    /// What the driver would report now. A real driver estimates the angle and the speed from the encoder's counts
    /// with a tracking filter, finer than one count; the simulator does not model that filter and hands over the
    /// model's own angle and speed (see docs/PLATTER.md).
    pub fn reading(&self) -> Reading {
        Reading { angle: self.model.angle, velocity: self.model.vel as f32, touched: self.model.hand.on, present: true, stamp_us: self.model.ticks * (1_000_000.0 / TICK_HZ) as u64 }
    }
    /// The raw count the assumed encoder would show (it keeps counting over whole turns).
    pub fn counts(&self) -> i64 {
        (self.model.angle / (TAU / COUNTS_PER_REV)).round() as i64
    }
}

/// Where the driver and the apps meet. The driver (firmware, or the simulator's `Bench`) calls `publish` and
/// `motor`; an app calls `reading` (any thread) and `set_motor` (screen thread).
pub struct Port {
    seq: AtomicU32,
    angle: AtomicU64,
    vel: AtomicU32,
    stamp: AtomicU64,
    touched: AtomicBool,
    present: AtomicBool,
    motor: Mutex<Motor>,
}

impl Port {
    pub fn new() -> Port {
        Port { seq: AtomicU32::new(0), angle: AtomicU64::new(0f64.to_bits()), vel: AtomicU32::new(0f32.to_bits()), stamp: AtomicU64::new(0), touched: AtomicBool::new(false), present: AtomicBool::new(false), motor: Mutex::new(Motor::OFF) }
    }
    /// The device's one platter.
    pub fn shared() -> Arc<Port> {
        static P: OnceLock<Arc<Port>> = OnceLock::new();
        Arc::clone(P.get_or_init(|| Arc::new(Port::new())))
    }
    /// The driver's newest reading (one writer only).
    pub fn publish(&self, r: Reading) {
        self.seq.fetch_add(1, Relaxed);
        self.angle.store(r.angle.to_bits(), Relaxed);
        self.vel.store(r.velocity.to_bits(), Relaxed);
        self.stamp.store(r.stamp_us, Relaxed);
        self.touched.store(r.touched, Relaxed);
        self.present.store(r.present, Relaxed);
        self.seq.fetch_add(1, Relaxed);
    }
    /// The newest reading. Never waits and never allocates, so an audio thread may call it.
    pub fn reading(&self) -> Reading {
        let mut r = Reading::default();
        for _ in 0..8 {
            let a = self.seq.load(Relaxed);
            r = Reading { angle: f64::from_bits(self.angle.load(Relaxed)), velocity: f32::from_bits(self.vel.load(Relaxed)), stamp_us: self.stamp.load(Relaxed), touched: self.touched.load(Relaxed), present: self.present.load(Relaxed) };
            if a & 1 == 0 && self.seq.load(Relaxed) == a {
                break;
            }
        }
        if !r.present {
            return Reading::default();
        }
        r
    }
    pub fn present(&self) -> bool {
        self.present.load(Relaxed)
    }
    /// The app on screen sets what it wants of the motor (screen thread only; clamped to what the motor can do).
    pub fn set_motor(&self, m: Motor) {
        if let Ok(mut g) = self.motor.lock() {
            *g = m.sane();
        }
    }
    pub fn motor(&self) -> Motor {
        self.motor.lock().map(|g| *g).unwrap_or(Motor::OFF)
    }
}

/// The simulator's platter: one `Sim` on the shared `Port`, advanced in real time by a thread. The shell gives it
/// the hand (`with`), the app on screen gives the port its motor command.
pub struct Bench {
    sim: Mutex<Sim>,
    pub port: Arc<Port>,
    started: AtomicBool,
}

impl Bench {
    pub fn shared() -> &'static Bench {
        static B: OnceLock<Bench> = OnceLock::new();
        B.get_or_init(|| Bench { sim: Mutex::new(Sim::new()), port: Port::shared(), started: AtomicBool::new(false) })
    }
    /// Starts the thread that is the hardware (once; later calls do nothing).
    pub fn start(&'static self) {
        if self.started.swap(true, Relaxed) {
            return;
        }
        std::thread::Builder::new()
            .name("platter-sim".into())
            .spawn(move || {
                let mut last = std::time::Instant::now();
                loop {
                    std::thread::sleep(std::time::Duration::from_millis(1));
                    let now = std::time::Instant::now();
                    // a stall of the host (a debugger, a sleeping laptop) is not made up for
                    let dt = now.duration_since(last).as_secs_f64().min(0.25);
                    last = now;
                    let m = self.port.motor();
                    if let Ok(mut s) = self.sim.lock() {
                        s.set_motor(m);
                        s.advance(dt);
                        self.port.publish(s.reading());
                    }
                }
            })
            .ok();
    }
    /// Sets the simulated platter's model numbers (see `ModelParams`).
    pub fn set_params(&self, p: ModelParams) {
        if let Ok(mut s) = self.sim.lock() {
            s.set_params(p);
        }
    }
    pub fn params(&self) -> ModelParams {
        self.sim.lock().map(|s| s.params()).unwrap_or_default()
    }
    /// The shell's hand on the simulated platter.
    pub fn with<R>(&self, f: impl FnOnce(&mut Sim) -> R) -> Option<R> {
        self.sim.lock().ok().map(|mut s| f(&mut s))
    }
}

/// The simulator's mouse and keys as a hand: one call a frame. `held` with the pointer's angle on the on-screen
/// platter (radians, unwrapped by the caller) drags it; `wheel` notches and `keys` (-1, 0, 1) push it.
pub fn shell_hand(sim: &mut Sim, held: bool, pointer_angle: f64, wheel: f64, keys: i32, frame_s: f64) {
    /// One wheel notch: a push of a twelfth of a turn a second.
    const NOTCH: f64 = TAU / 12.0;
    /// A held key turns the platter at half a turn a second.
    const KEY_RATE: f64 = TAU / 2.0;
    if held {
        sim.hand_to(pointer_angle, frame_s);
    } else if keys != 0 {
        sim.turn(keys.signum() as f64 * KEY_RATE * frame_s, frame_s);
    } else if sim.touched() {
        sim.release();
    }
    if wheel != 0.0 {
        sim.flick(wheel * NOTCH);
    }
}

/// A smooth position for every audio sample from readings that arrive in steps.
///
/// It keeps the two newest readings and its own place on the driver's clock. Fast readings (5 ms apart or less, as
/// the driver gives them) are extended along their velocity, so the sound is where the platter is now. Slow readings
/// (a host that only steps its platter once a screen frame) are played back one interval late along the curve
/// through the two readings and their velocities, so every reading is passed through exactly and nothing is guessed.
/// Either way the result is followed by a critically damped filter of about 3 ms, so a change of direction makes no
/// click by itself.
#[derive(Clone, Copy, Debug)]
pub struct Follower {
    pub pos: f64,
    pub vel: f64,
    p_us: f64,
    a: Reading,
    b: Reading,
    slow: bool,
    live: bool,
}

impl Follower {
    const WN: f64 = 1.0 / 0.003;
    /// A reading is never extended further than this (a driver that stopped must not send the playhead away).
    const MAX_AHEAD_US: f64 = 60_000.0;
    /// Readings further apart than this are played back late instead of being extended.
    const SLOW_US: f64 = 5_000.0;

    pub fn new() -> Follower {
        Follower { pos: 0.0, vel: 0.0, p_us: 0.0, a: Reading::default(), b: Reading::default(), slow: false, live: false }
    }
    /// Call once at the start of each audio block with the port's newest reading.
    pub fn block(&mut self, r: Reading) {
        if !r.present {
            self.live = false;
            self.vel = 0.0;
            return;
        }
        let stamp = r.stamp_us as f64;
        if !self.live {
            (self.pos, self.vel, self.p_us, self.a, self.b, self.live, self.slow) = (r.angle, r.velocity as f64, stamp, r, r, true, false);
            return;
        }
        if r.stamp_us != self.b.stamp_us {
            let gap = stamp - self.b.stamp_us as f64;
            if gap <= 0.0 || gap > 250_000.0 {
                // the driver's clock went back, or it stopped for a long time: start again from here
                (self.a, self.b, self.p_us, self.slow) = (r, r, stamp, false);
            } else {
                self.a = self.b;
                self.b = r;
                self.slow = gap > Self::SLOW_US;
                // slow readings are played one interval late: the place on the driver's clock is the older of the
                // two as the newer arrives. It is put there when slow readings begin and after a late frame.
                let (a, b) = (self.a.stamp_us as f64, stamp);
                if self.slow && (self.p_us < a || self.p_us > a + 0.5 * (b - a)) {
                    self.p_us = a;
                }
            }
        }
        // fast readings: never behind the newest one; a small lag is taken up gently, a large one at once. (Slow
        // readings need nothing here: a host whose frame is late is run on along the last reading, see `next`.)
        let b = self.b.stamp_us as f64;
        if !self.slow {
            if self.p_us < b {
                self.p_us = if b - self.p_us > 2_000.0 { b } else { self.p_us + 0.25 * (b - self.p_us) };
            } else if self.p_us - b > 20_000.0 {
                self.p_us = b;
            }
        }
    }
    /// The position (radians) and velocity (rad/s) for the next sample, `dt` seconds after the last.
    #[inline]
    pub fn next(&mut self, dt: f64) -> (f64, f64) {
        if !self.live {
            return (self.pos, 0.0);
        }
        self.p_us += dt * 1e6;
        let (ta, tb) = (self.a.stamp_us as f64, self.b.stamp_us as f64);
        let (pa, va, pb, vb) = (self.a.angle, self.a.velocity as f64, self.b.angle, self.b.velocity as f64);
        let (tp, tv) = if self.p_us <= tb && tb > ta {
            let dur = (tb - ta) * 1e-6;
            let u = ((self.p_us - ta) / (tb - ta)).clamp(0.0, 1.0);
            let (u2, u3) = (u * u, u * u * u);
            // the slopes at the two ends are held to what keeps the curve between the readings (Fritsch and
            // Carlson's limit), so a platter that was stopped inside the interval is not shown going past and back
            let d = pb - pa;
            let lim = |m: f64| if m * d <= 0.0 { 0.0 } else { m.signum() * m.abs().min(3.0 * d.abs()) };
            let (ma, mb) = (lim(dur * va), lim(dur * vb));
            let p = (2.0 * u3 - 3.0 * u2 + 1.0) * pa + (u3 - 2.0 * u2 + u) * ma + (3.0 * u2 - 2.0 * u3) * pb + (u3 - u2) * mb;
            let v = ((6.0 * u2 - 6.0 * u) * pa + (3.0 * u2 - 4.0 * u + 1.0) * ma + (6.0 * u - 6.0 * u2) * pb + (3.0 * u2 - 2.0 * u) * mb) / dur;
            (p, v)
        } else {
            let ahead = (self.p_us - tb).max(0.0);
            if ahead > Self::MAX_AHEAD_US {
                (pb + vb * Self::MAX_AHEAD_US * 1e-6, 0.0)
            } else {
                (pb + vb * ahead * 1e-6, vb)
            }
        };
        let acc = Self::WN * Self::WN * (tp - self.pos) + 2.0 * Self::WN * (tv - self.vel);
        self.vel += acc * dt;
        self.pos += self.vel * dt;
        (self.pos, self.vel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The platter as it was before the feel layer and the Technics default: the first estimate (200 g cm^2, 8 mN m).
    fn old_sim() -> Sim {
        let mut s = Sim::new();
        s.set_params(ModelParams::sim_estimate());
        s
    }

    fn run(s: &mut Sim, seconds: f64) {
        s.advance(seconds);
    }

    #[test]
    fn it_spins_up_to_33_and_45_and_holds_1_and_300_rpm() {
        // a light torque limit is a slow start, as a deck's: 0.25 mN m brings it to 33 1/3 in about 0.3 s
        let mut s = old_sim();
        s.set_motor(Motor::spin(100.0 / 3.0, 0.25));
        let mut t90 = None;
        for ms in 0..2000 {
            run(&mut s, 0.001);
            if t90.is_none() && s.reading().rpm() >= 30.0 {
                t90 = Some(ms);
            }
        }
        let t90 = t90.expect("it reaches speed");
        assert!((200..=450).contains(&t90), "33 rpm at 0.25 mN m takes about 0.3 s, took {t90} ms");
        assert!((s.reading().rpm() - 33.333).abs() < 0.05, "it holds 33 1/3: {}", s.reading().rpm());
        // more torque is a quicker start
        let mut q = old_sim();
        q.set_motor(Motor::spin(100.0 / 3.0, 2.0));
        run(&mut q, 0.12);
        assert!(q.reading().rpm() > 30.0, "2 mN m is there in 0.12 s: {}", q.reading().rpm());
        for rpm in [1.0f32, -1.0, 45.0, 300.0, -300.0] {
            let mut s = old_sim();
            s.set_motor(Motor::spin(rpm, MAX_TORQUE_MNM));
            run(&mut s, 3.0);
            let a0 = s.model.angle;
            run(&mut s, 6.0);
            let mean = rads_to_rpm((s.model.angle - a0) / 6.0);
            assert!((mean - rpm).abs() < rpm.abs() * 0.01 + 0.01, "asked {rpm} rpm, turned at {mean}");
        }
    }

    #[test]
    fn a_command_outside_what_the_motor_can_do_is_brought_inside_it() {
        let m = Motor { rpm: 0.2, torque: 99.0, drag: -3.0, hold: Some(f64::NAN), ..Motor::OFF }.sane();
        assert_eq!((m.rpm, m.torque, m.drag, m.hold), (1.0, MAX_TORQUE_MNM, 0.0, None));
        assert_eq!(Motor::spin(-900.0, 1.0).sane().rpm, -300.0);
        assert_eq!(Motor::spin(0.0, 1.0).sane().rpm, 0.0, "0 stays 0: no speed is held");
        assert_eq!(Motor::spin(f32::NAN, f32::INFINITY).sane(), Motor::OFF);
    }

    #[test]
    fn a_hand_stops_it_and_letting_go_brings_it_back_to_speed() {
        let mut s = old_sim();
        s.set_motor(Motor::spin(100.0 / 3.0, 0.25));
        run(&mut s, 1.5);
        s.grab();
        run(&mut s, 0.1);
        assert!(s.reading().touched);
        assert!(s.reading().rpm().abs() < 0.5, "held: {} rpm", s.reading().rpm());
        let held_at = s.model.angle;
        run(&mut s, 1.0);
        assert!((s.model.angle - held_at).abs() < 0.01, "it stays where the hand is while the motor pushes");
        s.release();
        run(&mut s, 0.1);
        assert!(s.reading().rpm() < 25.0, "it does not jump back to speed");
        run(&mut s, 1.0);
        assert!((s.reading().rpm() - 33.333).abs() < 0.2 && !s.reading().touched, "back at speed: {}", s.reading().rpm());
    }

    #[test]
    fn the_hand_turns_it_both_ways_and_the_platter_follows_the_hand() {
        let mut s = old_sim();
        s.set_motor(Motor::spin(100.0 / 3.0, 0.25));
        run(&mut s, 1.0);
        s.grab();
        let a0 = s.model.angle;
        s.turn(-1.0, 0.2);
        run(&mut s, 0.3);
        assert!((s.model.angle - (a0 - 1.0)).abs() < 0.02, "pulled back a radian: {}", s.model.angle - a0);
        s.turn(2.0, 0.2);
        run(&mut s, 0.1);
        assert!(s.reading().velocity > 5.0, "pushed forward: {} rad/s", s.reading().velocity);
        run(&mut s, 0.2);
        assert!((s.model.angle - (a0 + 1.0)).abs() < 0.02);
    }

    #[test]
    fn detents_settle_on_a_detent() {
        for count in [7u16, 16, 32] {
            let mut s = old_sim();
            s.set_motor(Motor::feel(Haptic::Detents { count, strength: 2.0 }, 4.0));
            // left a little past a third of the way to the next notch
            s.model.angle = TAU / count as f64 * 3.36;
            run(&mut s, 1.0);
            let step = TAU / count as f64;
            let off = (s.model.angle / step - 3.0).abs();
            assert!(off < 0.02 && s.model.vel.abs() < 1e-3, "{count} detents: rests {off} of a step from notch 3");
            // a push that is not enough comes back; the hand can carry it over to the next
            s.grab();
            s.turn(step, 0.1);
            run(&mut s, 0.2);
            s.release();
            run(&mut s, 1.0);
            assert!((s.model.angle / step - 4.0).abs() < 0.02, "{count} detents: carried to notch 4");
        }
    }

    #[test]
    fn a_spring_returns_it_to_the_centre_and_stops_hold_it_in() {
        let mut s = old_sim();
        s.model.angle = 10.0;
        s.set_motor(Motor::feel(Haptic::Spring { centre: 10.0, strength: 3.0 }, 6.0));
        s.grab();
        s.turn(1.2, 0.2);
        run(&mut s, 0.4);
        assert!((s.model.angle - 11.2).abs() < 0.05, "the hand wins: {}", s.model.angle);
        s.release();
        run(&mut s, 1.5);
        assert!((s.model.angle - 10.0).abs() < 0.02 && s.model.vel.abs() < 0.01, "back at the centre: {}", s.model.angle);

        let mut s = old_sim();
        s.set_motor(Motor::feel(Haptic::Stops { lo: -1.0, hi: 1.0, strength: 8.0 }, 8.0));
        s.flick(12.0);
        run(&mut s, 2.0);
        assert!(s.model.angle < 1.06 && s.model.angle > 0.5, "a flick ends at the wall: {}", s.model.angle);
        s.flick(-30.0);
        run(&mut s, 2.0);
        assert!(s.model.angle > -1.1, "and at the other: {}", s.model.angle);
    }

    #[test]
    fn a_flick_coasts_and_dies_away_and_drag_stops_it_sooner() {
        let mut s = old_sim();
        s.flick(10.0);
        run(&mut s, 0.5);
        let v1 = s.model.vel;
        assert!(v1 > 5.0 && v1 < 10.0, "still turning after half a second: {v1}");
        run(&mut s, 30.0);
        assert_eq!(s.model.vel, 0.0, "friction has stopped it");
        let free_turn = s.model.angle;
        let mut d = old_sim();
        d.set_motor(Motor { drag: 0.05, torque: 4.0, ..Motor::OFF });
        d.flick(10.0);
        run(&mut d, 30.0);
        assert!(d.model.angle < free_turn * 0.5, "drag: {} against {free_turn} rad", d.model.angle);
    }

    #[test]
    fn hold_turns_it_to_an_angle_and_keeps_it_there() {
        let mut s = old_sim();
        s.set_motor(Motor { hold: Some(3.0), torque: 4.0, ..Motor::OFF });
        run(&mut s, 1.0);
        assert!((s.model.angle - 3.0).abs() < 0.01, "{}", s.model.angle);
        s.flick(5.0);
        run(&mut s, 1.0);
        assert!((s.model.angle - 3.0).abs() < 0.01, "a knock is taken back");
    }

    #[test]
    fn a_hold_with_a_rate_follows_a_moving_target_smoothly() {
        // a target that moves at 2 rad/s, commanded 30 times a second the way Etch does: with the rate the platter keeps
        // within a degree or two of it; without the rate it lags by the step and the spring
        let track = |with_rate: bool| {
            let mut s = old_sim();
            let (rate, tick) = (2.0f64, 1.0 / 30.0);
            let mut worst = 0.0f64;
            for k in 0..90 {
                let t = k as f64 * tick;
                // the angle for the middle of the coming tick, and the slope
                let mid = rate * (t + tick / 2.0);
                s.set_motor(Motor { hold: Some(mid - if with_rate { rate * tick / 2.0 } else { 0.0 }), hold_rate: if with_rate { rate as f32 } else { 0.0 }, torque: 8.0, ..Motor::OFF });
                s.advance(tick);
                if k > 10 {
                    worst = worst.max((s.model.angle - rate * (t + tick)).abs());
                }
            }
            worst
        };
        let (with, without) = (track(true), track(false));
        assert!(with < 0.05, "with the rate: {with} rad off");
        assert!(with < without, "the rate helps: {with} against {without}");
    }

    #[test]
    fn the_same_commands_give_the_same_motion_whatever_the_frame_times() {
        let script = |frames: &[f64]| {
            let mut s = old_sim();
            let mut t = 0.0f64;
            let mut i = 0;
            let mut stage = 0;
            while t < 4.0 - 1e-9 {
                let dt = frames[i % frames.len()];
                i += 1;
                // commands land on whole milliseconds in both runs
                let now_ms = (t * 1000.0).round() as u64;
                for (at, st) in [(0u64, 1), (1000, 2), (1500, 3), (2000, 4), (3000, 5)] {
                    if now_ms >= at && stage < st {
                        stage = st;
                        match st {
                            1 => s.set_motor(Motor::spin(45.0, 0.5)),
                            2 => s.grab(),
                            3 => s.turn(-2.0, 0.25),
                            4 => s.release(),
                            _ => s.set_motor(Motor::feel(Haptic::Detents { count: 16, strength: 1.5 }, 3.0)),
                        }
                    }
                }
                s.advance(dt);
                t += dt;
            }
            (s.model.angle, s.model.vel, s.model.ticks)
        };
        let a = script(&[0.001]);
        let b = script(&[0.004, 0.012, 0.004, 0.02, 0.01]);
        assert_eq!(a.2, b.2, "the same number of ticks");
        assert_eq!((a.0.to_bits(), a.1.to_bits()), (b.0.to_bits(), b.1.to_bits()), "bit for bit the same");
        assert_eq!(script(&[0.001]).0.to_bits(), a.0.to_bits());
    }

    #[test]
    fn the_port_carries_readings_and_commands_and_says_when_there_is_no_platter() {
        let p = Port::new();
        assert_eq!(p.reading(), Reading::default(), "no driver yet: not present");
        let mut s = old_sim();
        p.set_motor(Motor::spin(500.0, 1.0));
        assert_eq!(p.motor().rpm, 300.0, "the port holds a command the motor can do");
        s.set_motor(p.motor());
        s.advance(0.5);
        p.publish(s.reading());
        let r = p.reading();
        assert!(r.present && r.velocity > 1.0 && r.stamp_us == 500_000, "{r:?}");
        assert!((s.counts() as f64 * TAU / COUNTS_PER_REV - r.angle).abs() <= TAU / COUNTS_PER_REV / 2.0, "the encoder's count is the angle to the nearest count");
    }

    #[test]
    fn the_follower_gives_every_sample_a_position_with_no_jump() {
        let dt = 1.0 / 48_000.0;
        // 1. readings every millisecond, as the driver gives them: the sound is where the platter is now
        let mut s = old_sim();
        let mut f = Follower::new();
        s.set_motor(Motor::spin(100.0 / 3.0, 0.25));
        s.advance(2.0);
        let (mut worst_step, mut worst_err) = (0.0f64, 0.0f64);
        let mut last: Option<f64> = None;
        for ms in 0..1500 {
            if ms == 500 {
                s.grab();
                s.turn(-1.5, 0.3);
            }
            if ms == 1000 {
                s.release();
            }
            f.block(s.reading());
            for _ in 0..48 {
                let (p, _) = f.next(dt);
                if let Some(l) = last {
                    worst_step = worst_step.max((p - l).abs());
                }
                last = Some(p);
            }
            s.advance(0.001);
            if ms > 50 {
                worst_err = worst_err.max((f.pos - s.model.angle).abs());
            }
        }
        // the hand moves it at up to 5 rad/s: 1e-4 rad a sample; a jump would be a hundredth of a radian or more
        assert!(worst_step < 4e-4, "fast readings: largest step between samples {worst_step} rad");
        assert!(worst_err < 0.03, "fast readings: never further from the platter than {worst_err} rad, through a grab and a pull back");
        // 2. readings every 33 ms (a host that steps its platter once a frame): one interval late, through every reading
        let mut s = old_sim();
        let mut f = Follower::new();
        s.set_motor(Motor::spin(100.0 / 3.0, 0.25));
        s.advance(2.0);
        let (mut worst_step, mut worst_err) = (0.0f64, 0.0f64);
        let mut last: Option<f64> = None;
        let mut before = s.reading();
        for frame in 0..90 {
            if frame == 30 {
                s.grab();
                s.turn(-1.5, 0.3);
            }
            if frame == 60 {
                s.release();
            }
            f.block(s.reading());
            for _ in 0..1600 {
                let (p, _) = f.next(dt);
                if let Some(l) = last {
                    worst_step = worst_step.max((p - l).abs());
                }
                last = Some(p);
            }
            // after a frame of sound it has reached the reading before this one (give or take the 3 ms of the filter)
            if frame > 2 {
                worst_err = worst_err.max((f.pos - s.reading().angle).abs().min((f.pos - before.angle).abs()));
            }
            before = s.reading();
            s.advance(1.0 / 30.0);
        }
        assert!(worst_step < 1e-3, "slow readings: largest step between samples {worst_step} rad");
        assert!(worst_err < 0.03, "slow readings: it passes through each reading, one interval late: off by {worst_err} rad");
        let turned = s.model.angle;
        for _ in 0..3 {
            f.block(s.reading());
            for _ in 0..1600 {
                f.next(dt);
            }
        }
        let ran_on = f.pos - turned;
        assert!(ran_on > 0.15 && ran_on < 3.4907 * 0.06 + 0.005, "a driver that stops is run on along its last reading for 60 ms and no further: {ran_on} rad");
        for _ in 0..4800 {
            f.next(dt);
        }
        assert!(f.next(dt).1.abs() < 1e-3, "and then it is still");
        let mut g = Follower::new();
        g.block(Reading::default());
        assert_eq!(g.next(dt), (0.0, 0.0), "no platter: it stays still");
    }

    #[test]
    fn the_shell_hand_drags_pushes_and_lets_go() {
        let mut s = old_sim();
        for k in 0..30 {
            shell_hand(&mut s, true, k as f64 * 0.1, 0.0, 0, 1.0 / 30.0);
            s.advance(1.0 / 30.0);
        }
        assert!(s.touched() && (s.model.angle - 2.9).abs() < 0.15, "dragged round: {}", s.model.angle);
        shell_hand(&mut s, false, 0.0, 0.0, 0, 1.0 / 30.0);
        assert!(!s.touched() && s.model.vel > 2.0, "let go while moving: it keeps turning (a flick)");
        let mut w = old_sim();
        shell_hand(&mut w, false, 0.0, 3.0, 0, 1.0 / 30.0);
        assert!(w.model.vel > 1.0 && !w.touched(), "the wheel pushes");
        let mut k = old_sim();
        for _ in 0..30 {
            shell_hand(&mut k, false, 0.0, 0.0, -1, 1.0 / 30.0);
            k.advance(1.0 / 30.0);
        }
        assert!(k.model.angle < -2.5 && k.touched(), "a held key turns it: {}", k.model.angle);
    }

    // ------------------------------------------------------------------ model parameters

    /// The bits of a run on the model as it was before it had parameters (taken from that code, then compared to the
    /// new code with the defaults): the default parameters change nothing, so Scribble's platter is the platter it was.
    #[test]
    fn the_sim_estimate_preset_is_the_model_it_always_was() {
        assert_eq!(ModelParams::sim_estimate(), ModelParams { inertia: INERTIA, torque_ceiling: MAX_TORQUE_MNM, hold_k: HOLD_K, virt_inertia: 0.0, ..ModelParams::technics() });
        assert_eq!(ModelParams::sim_estimate().substeps(), 1, "one part to a tick at the old estimate");
        let bits = |s: &Sim| (s.model.angle.to_bits(), s.model.vel.to_bits());
        let mut s = old_sim();
        s.set_motor(Motor::spin(100.0 / 3.0, 0.25));
        s.advance(1.5);
        s.grab();
        s.turn(-1.5, 0.3);
        s.advance(0.5);
        s.release();
        s.advance(0.7);
        assert_eq!(bits(&s), (0x40147631b34a03af, 0x400bedd1c0715f2d), "spin, hand, let go");
        let mut s = old_sim();
        let (rate, tick) = (2.0f64, 1.0 / 30.0);
        for k in 0..90 {
            let t = k as f64 * tick;
            let mid = rate * (t + tick / 2.0);
            s.set_motor(Motor { hold: Some(mid - rate * tick / 2.0), hold_rate: rate as f32, torque: 8.0, ..Motor::OFF });
            s.advance(tick);
        }
        assert_eq!(bits(&s), (0x401801395e92103e, 0x40000b04343c0fd9), "a hold that runs on at a rate");
        let mut s = old_sim();
        s.set_motor(Motor::feel(Haptic::Detents { count: 16, strength: 2.0 }, 4.0));
        s.model.angle = TAU * 0.2;
        s.advance(1.0);
        s.set_motor(Motor::feel(Haptic::Stops { lo: -1.0, hi: 1.0, strength: 8.0 }, 8.0));
        s.flick(12.0);
        s.advance(2.0);
        assert_eq!(bits(&s), (0x3feeffd0ea0ed859, 0), "detents, then a wall");
    }

    #[test]
    fn model_parameters_are_brought_inside_what_makes_sense() {
        let mut s = old_sim();
        s.set_params(ModelParams { inertia: f64::NAN, torque_ceiling: 99.0, hold_k: -3.0, ..ModelParams::sim_estimate() });
        let p = s.params();
        assert_eq!((p.inertia, p.torque_ceiling), (INERTIA, MAX_TORQUE_MNM));
        assert!(p.hold_k > 0.0);
        s.set_params(ModelParams { inertia: 0.0, torque_ceiling: 0.0, hold_k: 9.0, ..ModelParams::sim_estimate() });
        let p = s.params();
        assert!(p.inertia >= 1e-8 && p.torque_ceiling >= 0.1 && p.hold_k <= 1.0);
        assert!((ModelParams { inertia: 4.2e-7, ..ModelParams::default() }.inertia_gcm2() - 4.2).abs() < 1e-9);
    }

    #[test]
    fn a_torque_ceiling_is_the_most_the_motor_gives_whatever_is_asked() {
        // asked for 8 mN m with a ceiling of 2.8: the speed loop gets no more than 2.8, so it spins up as 2.8 would
        let up = |ceiling: f32, asked: f32| {
            let mut s = old_sim();
            s.set_params(ModelParams { torque_ceiling: ceiling, ..ModelParams::sim_estimate() });
            s.set_motor(Motor::spin(300.0, asked));
            let mut t = 0;
            for ms in 0..3000 {
                s.advance(0.001);
                if t == 0 && s.reading().rpm() >= 150.0 {
                    t = ms;
                }
            }
            t
        };
        let (capped, same) = (up(2.8, 8.0), up(8.0, 2.8));
        assert!((capped as i64 - same as i64).abs() <= 3, "a ceiling is a cap: {capped} ms against {same} ms");
        assert!(up(2.8, 2.8) > up(8.0, 8.0) * 2, "less torque is a slower start");
    }

    #[test]
    fn a_light_disc_is_stable_under_the_hold_loop_and_the_hand() {
        // the real motor's rotor and disc are about 4e-7 kg m^2: the loops must not ring at that inertia
        for (j, ceiling) in [(2.7e-7, 5.2f32), (4.2e-7, 5.2), (4.2e-7, 2.8), (2.0e-5, 8.0)] {
            let mut s = old_sim();
            s.set_params(ModelParams { inertia: j, torque_ceiling: ceiling, hold_k: HOLD_K, ..ModelParams::sim_estimate() });
            let (rate, tick) = (2.0f64, 1.0 / 30.0);
            let mut worst = 0.0f64;
            for k in 0..120 {
                let t = k as f64 * tick;
                let mid = rate * (t + tick / 2.0);
                s.set_motor(Motor { hold: Some(mid - rate * tick / 2.0), hold_rate: rate as f32, torque: ceiling, ..Motor::OFF });
                s.advance(tick);
                if k > 15 {
                    worst = worst.max((s.model.angle - rate * (t + tick)).abs());
                }
            }
            assert!(worst < 0.06, "J {j:e} ceiling {ceiling}: {worst} rad off a moving target");
            assert!(s.model.vel.is_finite() && s.model.vel.abs() < 6.0, "J {j:e}: speed {}", s.model.vel);
            // a hand on a light disc does not make it buzz
            let mut h = old_sim();
            h.set_params(ModelParams { inertia: j, torque_ceiling: ceiling, hold_k: HOLD_K, ..ModelParams::sim_estimate() });
            h.grab();
            h.turn(1.0, 0.2);
            h.advance(0.5);
            let (a, mut wiggle) = (h.model.angle, 0.0f64);
            for _ in 0..200 {
                h.advance(0.001);
                wiggle = wiggle.max((h.model.angle - a).abs());
            }
            assert!((a - 1.0).abs() < 0.05 && wiggle < 0.01, "J {j:e}: the hand holds it still, moved {wiggle}");
        }
    }

    // ------------------------------------------------------------------ the Technics feel (the default)

    /// The seconds until the disc first reads `rpm` (or more), spinning up from rest at `asked` rpm.
    fn seconds_to(s: &mut Sim, rpm: f32, limit_s: f64) -> f64 {
        for ms in 0..(limit_s * 1000.0) as usize {
            s.advance(0.001);
            if s.reading().rpm() >= rpm {
                return (ms + 1) as f64 / 1000.0;
            }
        }
        f64::INFINITY
    }

    #[test]
    fn the_default_is_the_technics_feel_on_the_real_disc_and_the_real_ceiling() {
        let p = ModelParams::default();
        assert_eq!(p, ModelParams::technics());
        assert!((p.inertia_gcm2() - 4.2).abs() < 1e-9 && p.torque_ceiling == 5.2, "the real disc and the BO2008's stall at 7.6 V");
        // the SL-1200's drive torque from its own figures: 0.0295 kg m^2 x 3.49 rad/s / 0.7 s = 0.147 N m = 1.5 kg cm
        assert!((p.drive_torque() - 0.147).abs() < 0.002, "{} N m", p.drive_torque());
        assert!((p.drive_torque() / 9.80665 * 100.0 - 1.5).abs() < 0.03, "1.5 kg cm");
        // a platter that is a solid 2 kg, 332 mm disc would be 0.0276: the figure is within 7 % of that
        let solid = 0.5 * 2.0 * 0.166f64 * 0.166;
        assert!((SL1200_INERTIA / solid - 1.0).abs() < 0.08, "{} against {solid}", SL1200_INERTIA);
    }

    #[test]
    fn it_starts_in_0_7_seconds_like_the_sl1200_and_the_old_estimate_did_not() {
        let mut s = Sim::new();
        s.set_motor(Motor::spin(RPM_33F, 8.0));
        let t99 = seconds_to(&mut s, RPM_33F * 0.99, 3.0);
        assert!((t99 - 0.70).abs() < 0.04, "99 % of 33 1/3 rpm in {t99} s (the SL-1200: 0.7 s)");
        let mut h = Sim::new();
        h.set_motor(Motor::spin(RPM_33F, 8.0));
        let t_half = seconds_to(&mut h, RPM_33F * 0.5, 3.0);
        assert!((0.30..0.40).contains(&t_half), "a steady push: half speed at half the time ({t_half} s)");
        // the same command on the old estimate: 200 g cm^2 at 8 mN m
        let mut o = old_sim();
        o.set_motor(Motor::spin(RPM_33F, 8.0));
        let t_old = seconds_to(&mut o, RPM_33F * 0.99, 3.0);
        assert!(t_old < 0.25, "the old default was about {t_old} s");
        // 45 rpm takes longer on the same drive torque, as on the deck
        let mut f = Sim::new();
        f.set_motor(Motor::spin(45.0, 8.0));
        let t45 = seconds_to(&mut f, 45.0 * 0.99, 4.0);
        assert!(t45 > 0.9 && t45 < 1.1, "45 rpm in {t45} s");
    }

    #[test]
    fn the_brake_stops_it_in_a_second_from_33_and_a_light_brake_takes_longer() {
        let stop = |drag: f32| {
            let mut s = Sim::new();
            s.set_motor(Motor::spin(RPM_33F, 8.0));
            s.advance(2.0);
            s.set_motor(Motor { torque: 8.0, drag, ..Motor::OFF });
            for ms in 0..60_000 {
                s.advance(0.001);
                if s.reading().rpm().abs() < 0.33 {
                    return (ms + 1) as f64 / 1000.0;
                }
            }
            f64::INFINITY
        };
        let full = stop(0.3);
        assert!((full - 0.99).abs() < 0.06, "a full brake: 99 % slower in {full} s (the SL-1200: to 0 within 1.0 s)");
        let soft = stop(0.1);
        // the drag number is mapped to the brake by its square root, so a light drag still stops the platter in seconds
        // (a third of a full brake is 0.58 of the torque: 1.7 times the time)
        assert!(soft > 1.55 * full && soft < 1.9 * full, "a third of the drag: a little under twice the time ({soft} s)");
        let light = stop(0.01);
        assert!(light > 4.0 && light < 8.0, "Scribble's BRAKE (drag 0.01) runs down in a few seconds ({light} s)");
        assert_eq!(stop(0.6), full, "more than a full brake is a full brake");
    }

    #[test]
    fn with_no_drive_and_no_brake_it_coasts_for_tens_of_seconds() {
        let mut s = Sim::new();
        s.set_motor(Motor::spin(RPM_33F, 8.0));
        s.advance(2.0);
        s.set_motor(Motor { torque: 8.0, ..Motor::OFF });
        s.advance(20.0);
        let left = s.reading().rpm() / RPM_33F;
        assert!((left - (-1.0f32).exp()).abs() < 0.03, "after one time constant (20 s) it keeps 1/e of its speed: {left}");
        s.advance(120.0);
        assert!(s.reading().rpm().abs() < 0.2, "and it stops: {}", s.reading().rpm());
        // with the motor off altogether nothing can be rendered: the light disc is free and coasts as the disc does
        let mut f = Sim::new();
        f.set_motor(Motor::spin(RPM_33F, 8.0));
        f.advance(2.0);
        f.set_motor(Motor::OFF);
        f.advance(0.5);
        assert!(f.reading().rpm() < 10.0, "a heavy platter with the power off cannot be rendered: the light disc stops by itself ({} rpm)", f.reading().rpm());
    }

    #[test]
    fn a_hand_stalls_the_disc_with_the_motor_pushing_back_at_its_ceiling_and_the_speed_comes_straight_back() {
        let mut s = Sim::new();
        s.set_motor(Motor::spin(RPM_33F, 8.0));
        s.advance(2.0);
        let steady = s.model.vel;
        s.grab();
        s.advance(1.0);
        assert!(s.reading().rpm().abs() < 0.2, "held: {} rpm", s.reading().rpm());
        let ceiling = ModelParams::default().torque_ceiling as f64 * 1e-3;
        assert!((s.model.clutch - ceiling).abs() < ceiling * 0.01, "the clutch pushes at the ceiling: {} N m of {ceiling}", s.model.clutch);
        let dip = 1.0 - s.model.virt_vel / steady;
        assert!(dip > 0.0 && dip < 0.01, "the heavy platter under a held record loses {:.3} % in a second", dip * 100.0);
        s.release();
        let back = seconds_to(&mut s, RPM_33F * 0.99, 2.0);
        assert!(back < 0.05, "let go: at speed again in {back} s, no run-up");
        s.advance(1.0);
        assert!(((s.model.vel - steady) / steady).abs() < 2e-3, "and as steady as before: {} against {steady}", s.model.vel);
    }

    #[test]
    fn at_speed_it_is_steady_and_a_hand_pushing_it_faster_meets_the_clutch() {
        let mut s = Sim::new();
        s.set_motor(Motor::spin(RPM_33F, 8.0));
        s.advance(3.0);
        let want = rpm_to_rads(RPM_33F);
        let mut worst = 0.0f64;
        for _ in 0..2000 {
            s.advance(0.001);
            worst = worst.max(((s.model.vel - want) / want).abs());
        }
        assert!(worst < 5e-4, "steady within {:.4} % (the SL-1200 is quoted at 0.025 % wrms)", worst * 100.0);
        // a hand turns it at 100 rpm for a second: the clutch holds it at the ceiling, and the platter is not dragged along
        s.grab();
        s.turn(rpm_to_rads(100.0), 1.0);
        s.advance(0.5);
        let ceiling = ModelParams::default().torque_ceiling as f64 * 1e-3;
        assert!((s.model.clutch.abs() - ceiling).abs() < ceiling * 0.02, "slipping at the ceiling: {}", s.model.clutch);
        assert!(s.model.clutch < 0.0, "pulling it back");
        assert!((s.model.virt_vel - want).abs() / want < 0.01, "the virtual platter did not follow the hand: {}", s.model.virt_vel);
    }

    #[test]
    fn any_speed_is_held_to_a_percent_even_by_a_weak_motor_and_from_a_standing_start() {
        for torque in [0.24f32, 1.0, 5.2] {
            for rpm in [1.0f32, 11.5, 20.0, 33.333, 45.0, 78.0] {
                let mut s = Sim::new();
                s.set_motor(Motor::spin(rpm, torque));
                s.advance(8.0);
                let got = rads_to_rpm(s.model.vel) as f32;
                assert!((got - rpm).abs() < rpm * 0.01 + 0.02, "{rpm} rpm at {torque} mN m: {got}");
                // and after a hand held it for a second and let go
                s.grab();
                s.advance(1.0);
                s.release();
                s.advance(4.0);
                let got = rads_to_rpm(s.model.vel) as f32;
                assert!((got - rpm).abs() < rpm * 0.01 + 0.02, "{rpm} rpm at {torque} mN m after a hand: {got}");
            }
        }
    }

    #[test]
    fn a_motor_that_is_told_to_keep_the_pace_the_hand_had_keeps_it_after_the_hand_lets_go() {
        // Scribble's CRANK in HELP: the command follows the hand's speed at 30 Hz, then holds the last pace
        for torque in [0.24f32, 5.2] {
            let mut s = Sim::new();
            let mut pace = 0.0f32;
            s.grab();
            s.turn(2.094 * 1.5, 1.5);
            for _ in 0..36 {
                pace += 0.25 * (rads_to_rpm(s.model.vel) as f32 - pace);
                s.set_motor(if pace.abs() >= 1.0 { Motor::spin(pace, torque) } else { Motor { torque, drag: 0.01, ..Motor::OFF } });
                s.advance(1.0 / 30.0);
            }
            let at_release = rads_to_rpm(s.model.vel);
            s.release();
            s.set_motor(Motor::spin(pace, torque));
            s.advance(3.0);
            let got = rads_to_rpm(s.model.vel);
            eprintln!("KEEP PACE {torque} mN m: pace {pace}, disc {at_release} at release, {got} three seconds later");
            assert!((got - 20.0).abs() < 1.0, "{got} rpm (pace {pace}, {at_release} at release)");
        }
    }

    #[test]
    fn a_position_command_is_not_made_heavy() {
        // Etch and the end stops hold the disc where an app says; the feel layer is off for them
        let mut s = Sim::new();
        s.set_motor(Motor::spin(RPM_33F, 8.0));
        s.advance(2.0);
        s.set_motor(Motor { hold: Some(s.model.angle + 1.0), torque: 8.0, ..Motor::OFF });
        s.advance(0.5);
        assert!(!s.model.virt_on, "the virtual platter is gone");
        assert!((s.model.angle - s.model.angle.round()).is_finite());
        let a = s.model.angle;
        s.advance(0.5);
        assert!((s.model.angle - a).abs() < 0.01, "held still");
    }

    #[test]
    fn the_default_model_is_bit_for_bit_repeatable_and_these_are_its_numbers() {
        let bits = |s: &Sim| (s.model.angle.to_bits(), s.model.vel.to_bits());
        let mut s = Sim::new();
        s.set_motor(Motor::spin(RPM_33F, 0.5));
        s.advance(1.5);
        s.grab();
        s.turn(-1.5, 0.3);
        s.advance(0.5);
        s.release();
        s.advance(0.7);
        eprintln!("GOLDEN default spin {:#x} {:#x}", bits(&s).0, bits(&s).1);
        assert_eq!(bits(&s), (0x4013b48cdb2012af, 0x400bed208c225be8), "spin, hand, let go (the default model)");
    }

    /// Prints the feel of a model for docs/PLATTER.md (`cargo test --release --lib print_the_feel_numbers -- --ignored --nocapture`).
    #[test]
    #[ignore]
    fn print_the_feel_numbers() {
        let rows: [(&str, ModelParams, f32); 4] = [
            ("OLD ESTIMATE, Scribble's 3 % (0.24 mN m)", ModelParams::sim_estimate(), 0.24),
            ("OLD ESTIMATE, full (8 mN m)", ModelParams::sim_estimate(), 8.0),
            ("TECHNICS, Scribble's 3 % (0.24 mN m)", ModelParams::technics(), 0.24),
            ("TECHNICS, full (5.2 mN m)", ModelParams::technics(), 8.0),
        ];
        for (name, p, torque) in rows {
            let mk = || {
                let mut s = Sim::new();
                s.set_params(p);
                s
            };
            let mut s = mk();
            s.set_motor(Motor::spin(RPM_33F, torque));
            let t50 = seconds_to(&mut s, RPM_33F * 0.5, 20.0);
            let t90 = seconds_to(&mut s, RPM_33F * 0.9, 20.0) + t50;
            let t99 = seconds_to(&mut s, RPM_33F * 0.99, 20.0) + t90;
            s.advance(2.0);
            let steady = s.model.vel;
            let want = rpm_to_rads(RPM_33F);
            let mut worst = 0.0f64;
            for _ in 0..2000 {
                s.advance(0.001);
                worst = worst.max(((s.model.vel - want) / want).abs());
            }
            // a hand holds it for a second
            s.grab();
            s.advance(1.0);
            let held_push = s.model.clutch.abs().max(0.0) * 1e3;
            s.release();
            let mut back = f64::INFINITY;
            for ms in 0..5000 {
                s.advance(0.001);
                if s.reading().rpm() >= RPM_33F * 0.99 {
                    back = ms as f64 / 1000.0;
                    break;
                }
            }
            // the brake: the Scribble stop (drag 0.3)
            let mut b = mk();
            b.set_motor(Motor::spin(RPM_33F, torque));
            b.advance(3.0);
            b.set_motor(Motor { torque, drag: 0.3, ..Motor::OFF });
            let mut stop = f64::INFINITY;
            for ms in 0..30000 {
                b.advance(0.001);
                if b.reading().rpm().abs() < 0.33 {
                    stop = ms as f64 / 1000.0;
                    break;
                }
            }
            // the coast: motor on, nothing asked, 10 s
            let mut c = mk();
            c.set_motor(Motor::spin(RPM_33F, torque));
            c.advance(3.0);
            c.set_motor(Motor { torque, ..Motor::OFF });
            c.advance(10.0);
            println!(
                "FEEL {name}: 50% {t50:.3} s, 90% {t90:.3} s, 99% {t99:.3} s; steady within {:.4} %; hand held 1 s, clutch push {held_push:.2} mN m, back to 99 % {back:.3} s after letting go; stop (drag 0.3) to <1 % {stop:.3} s; coast 10 s keeps {:.1} % of 33 rpm; steady speed {:.4} rpm",
                worst * 100.0,
                c.reading().rpm() / RPM_33F * 100.0,
                rads_to_rpm(steady)
            );
        }
    }
}
