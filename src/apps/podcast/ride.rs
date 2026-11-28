//! The platter rides the focused control. Podcast keeps the platter (`App::platter` answers), so the shell does not pan
//! the view with it: the view is panned with R1, the edge strips, the bar along the bottom and a finger on the
//! background. What the platter does here:
//!
//! * It is relative, like the dial: a finger on the platter does not move a level to where the finger is, only by how
//!   far the finger turns (`per_turn` units a turn; for a level fader that is 60 dB x FADER SPEED, so 21 dB a turn at
//!   the default 35 %, and L1 makes it five times finer). Grabbing the platter, or moving the focus to another control,
//!   starts from where that control is now: nothing jumps.
//! * The value follows with a one-pole slew of 35 ms (so a quick turn is a short glide, never a step), and the engine
//!   glides again by 30 ms after that (`engine.rs`).
//! * The ends clamp without winding up: turning on past the end changes nothing, and turning back moves at once.
//! * A haptic detent at 0 dB on the level faders: a spring toward the 0 dB angle inside +-0.8 dB; letting go inside it
//!   snaps the level to exactly 0 dB. Elsewhere `Haptic::Stops` put walls at the two ends of the range. These are
//!   estimates in the simulator's motor model and have never been felt on a real motor (`docs/PLATTER.md`).

use crate::platter::{Haptic, Motor, Reading};

pub const TAU: f64 = std::f64::consts::TAU;
/// dB a full turn moves a level at FADER SPEED 100 %.
pub const DB_PER_TURN_FULL: f32 = 60.0;
/// L1 held: this much of the usual movement.
pub const FINE: f32 = 0.2;
/// The slew of the value toward where the hand has taken it.
pub const SLEW_SECS: f32 = 0.035;
/// The detent at 0 dB reaches this far either side.
pub const DETENT_DB: f32 = 0.8;
/// Spring strength in mN m per radian, and the torque limit of the whole command.
pub const DETENT_SPRING: f32 = 8.0;
pub const WALL_STRENGTH: f32 = 3.0;
pub const TORQUE_LIMIT: f32 = 2.5;

/// What the platter moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Focus {
    /// the level fader of the selected channel (the master when it is the 8th)
    Level,
    /// a slider that was touched last
    Ctl(usize),
}

/// What a focused control is: its parameter, its range, how much a turn moves it and where its detent is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub id: usize,
    pub min: f32,
    pub max: f32,
    pub per_turn: f32,
    pub detent: Option<f32>,
}

#[derive(Clone, Debug)]
pub struct Ride {
    anchor: Option<f64>,
    id: Option<usize>,
    /// where the hand has taken the value
    pub target: f32,
    /// what was last written to the parameter
    written: f32,
    was_touched: bool,
}

impl Default for Ride {
    fn default() -> Self {
        Ride::new()
    }
}

impl Ride {
    pub fn new() -> Ride {
        Ride { anchor: None, id: None, target: 0.0, written: 0.0, was_touched: false }
    }

    /// The change of value a turn of `d` radians makes.
    pub fn delta(d: f64, per_turn: f32, fine: bool) -> f32 {
        (d / TAU) as f32 * per_turn * if fine { FINE } else { 1.0 }
    }

    /// One frame (`dt` seconds). `cur` is the parameter's value now. Returns the value to write, if it changes.
    pub fn step(&mut self, r: &Reading, t: &Target, cur: f32, fine: bool, dt: f32) -> Option<f32> {
        if !r.present {
            self.anchor = None;
            self.was_touched = false;
            return None;
        }
        if self.id != Some(t.id) {
            // the focus moved: start from where the new control is, not from where the old one was
            self.id = Some(t.id);
            self.target = cur;
            self.written = cur;
            self.anchor = None;
        }
        if (cur - self.written).abs() > 1e-3 {
            // someone else (the dial, a finger) moved it: start from there
            self.target = cur;
            self.written = cur;
        }
        if r.touched {
            if let Some(a) = self.anchor {
                let d = Self::delta(r.angle - a, t.per_turn, fine);
                self.target = (self.target + d).clamp(t.min, t.max);
            }
            self.anchor = Some(r.angle);
        } else {
            if self.was_touched {
                if let Some(d) = t.detent.filter(|d| (self.target - d).abs() <= DETENT_DB) {
                    self.target = d;
                }
            }
            self.anchor = None;
        }
        self.was_touched = r.touched;
        let a = 1.0 - (-dt / SLEW_SECS).exp();
        let mut v = self.written + (self.target - self.written) * a;
        if (self.target - v).abs() < 1e-3 {
            v = self.target;
        }
        let v = v.clamp(t.min, t.max);
        if (v - self.written).abs() > 0.0 {
            self.written = v;
            Some(v)
        } else {
            None
        }
    }

    /// What the motor is asked to do: a spring in the 0 dB detent, walls at the ends elsewhere.
    pub fn motor(&self, r: &Reading, t: &Target, fine: bool) -> Motor {
        if !r.present {
            return Motor::OFF;
        }
        let per_turn = t.per_turn * if fine { FINE } else { 1.0 };
        if per_turn <= 0.0 {
            return Motor::OFF;
        }
        let rad = |v: f32| r.angle + ((v - self.target) as f64) * TAU / per_turn as f64;
        let haptic = match t.detent.filter(|d| (self.target - d).abs() <= DETENT_DB) {
            Some(d) => Haptic::Spring { centre: rad(d), strength: DETENT_SPRING },
            None => Haptic::Stops { lo: rad(t.min), hi: rad(t.max), strength: WALL_STRENGTH },
        };
        Motor::feel(haptic, TORQUE_LIMIT)
    }
}
