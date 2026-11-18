//! Vantage's depth data: when the two sensors give zone grids (`Input::zones`, a TMF8828 driver on the device) or the
//! simulator's sensor MODEL is asked for (the `Depth data` setting), Vantage knows more than one number per sensor: the
//! silhouette of each hand across a grid, its height, tilt and openness, and sweeps, pushes and pulls. Without either, nothing
//! here runs and Vantage works on the single number as it always did.
//!
//! The grids come from `zones.rs` / `zone_sim.rs`; the rules (frame, pose, gestures) are Chisel's (`apps::chisel::model`).
//! What the screen says: `SIMULATED SENSOR MODEL` while the data is the model's, `LIVE SENSORS` for a real driver.

use crate::apps::chisel::model::{closeness, pose_of, Frame, Gesture, Gestures, Pose, Z_NEAR};
use crate::zone_sim::{ModelCfg, Scene, Shape, ZoneSim};
use crate::zones::*;

/// The playing window the depth data is measured over, cm (the single-number path has its own).
pub const REACH_CM: f32 = 45.0;
/// A frame that has not changed for this long means the sensor stopped (seconds).
const STALE_S: f32 = 0.6;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Source {
    #[default]
    None,
    Model,
    Hardware,
}

/// What the views get each frame.
#[derive(Clone, Copy)]
pub struct DepthLive {
    pub source: Source,
    pub frame: Frame,
    /// One pose for each hand (each sensor's window).
    pub pose: [Pose; 2],
    pub gesture: Option<(Gesture, f32)>,
}
impl Default for DepthLive {
    fn default() -> Self {
        DepthLive { source: Source::None, frame: Frame::default(), pose: [Pose::default(); 2], gesture: None }
    }
}
impl DepthLive {
    pub fn on(&self) -> bool {
        self.source != Source::None && self.frame.any()
    }
    /// The line every view prints so the data is never mistaken: what it is and how fast.
    pub fn caption(&self) -> String {
        if !self.on() {
            return String::new();
        }
        let who = if self.source == Source::Model { "SIMULATED SENSOR MODEL" } else { "LIVE SENSORS" };
        let sens = self.frame.have.iter().filter(|h| **h).count();
        let g = self.frame.grid[if self.frame.have[0] { 0 } else { 1 }];
        format!("{who}  {sens} X {} ZONES  {:.1} FRAMES/S", g.label().to_uppercase(), self.frame.rate_hz)
    }
}

/// The depth side of the app: the model, the last frame, the poses and the gesture watcher.
pub struct Depth {
    sim: ZoneSim,
    latest: [Option<ZoneReading>; 2],
    seen: [u32; 2],
    since_new: f32,
    gest: Gestures,
    t: f32,
    held: [f32; 2],
    pub live: DepthLive,
}

impl Depth {
    pub fn new() -> Depth {
        Depth { sim: ZoneSim::new(ModelCfg::default(), 0xC0FFEE), latest: [None; 2], seen: [0; 2], since_new: 0.0, gest: Gestures::default(), t: 0.0, held: [0.0; 2], live: DepthLive::default() }
    }

    pub fn clear(&mut self) {
        self.latest = [None; 2];
        self.seen = [0; 2];
        self.live = DepthLive::default();
        self.held = [0.0; 2];
        self.gest.clear();
    }

    /// One screen frame. `mode` is the `Depth data` setting (0 auto, 1 model, 2 off); `raw` is each hand's single number
    /// (the model puts a virtual hand over each sensor at the height it says). Returns the closeness of each hand
    /// (0 = none) that the sound should follow, or `None` when there is no depth data this frame, and the mean openness.
    pub fn step(&mut self, mode: i32, input: &Input, raw: [f32; 2], dt: f32) -> Option<([f32; 2], f32)> {
        self.t += dt;
        let hw = input.zones.iter().any(|z| z.as_ref().map_or(false, |r| r.is_sane()));
        let source = if mode == 2 {
            Source::None
        } else if hw {
            Source::Hardware
        } else if mode == 1 {
            Source::Model
        } else {
            Source::None
        };
        if source == Source::None {
            if self.live.source != Source::None {
                self.clear();
            }
            return None;
        }
        if source != self.live.source {
            self.clear();
        }
        let readings: [Option<ZoneReading>; 2] = if source == Source::Hardware {
            input.zones
        } else {
            for s in 0..2 {
                let c = if raw[s].is_finite() { raw[s].clamp(0.0, 1.0) } else { 0.0 };
                let scene = if c > 0.0 {
                    let z = REACH_CM - c * (REACH_CM - Z_NEAR);
                    Scene::at(Shape::Hand, if s == 0 { -BASELINE_CM / 2.0 } else { BASELINE_CM / 2.0 }, 0.0, z)
                } else {
                    Scene::away()
                };
                if let Some(r) = self.sim.models[s].advance(dt * 1000.0, &scene) {
                    self.latest[s] = Some(r);
                }
            }
            self.latest
        };
        let seq = [readings[0].map_or(0, |r| r.seq), readings[1].map_or(0, |r| r.seq)];
        let have = readings.iter().any(|r| r.is_some());
        if have && seq != self.seen {
            self.seen = seq;
            self.since_new = 0.0;
            let frame = Frame::build(&readings);
            let mut pose = [Pose::default(); 2];
            for s in 0..2 {
                if frame.have[s] {
                    let mut one = frame;
                    one.have[1 - s] = false;
                    pose[s] = pose_of(&one, REACH_CM);
                }
            }
            self.live.frame = frame;
            self.live.pose = pose;
            // the nearer hand drives the gestures
            let lead = if pose[1].present && (!pose[0].present || pose[1].z_cm <= pose[0].z_cm) { 1 } else { 0 };
            if pose[lead].present {
                if let Some(g) = self.gest.update(&pose[lead], self.t) {
                    self.live.gesture = Some((g, 0.0));
                }
            }
        } else {
            self.since_new += dt;
        }
        self.live.source = source;
        if let Some((_, age)) = self.live.gesture.as_mut() {
            *age += dt;
        }
        if !have || self.since_new > STALE_S {
            self.live.frame = if have { self.live.frame } else { Frame::default() };
            self.live.pose = [Pose::default(); 2];
            self.held = [0.0; 2];
            return Some(([0.0; 2], 0.5));
        }
        // between frames (8 to 15 a second) the numbers glide, so the sound does not step
        let k = 1.0 - (-dt / 0.05).exp();
        let mut out = [0.0f32; 2];
        let (mut open, mut n) = (0.0f32, 0.0f32);
        for s in 0..2 {
            let p = &self.live.pose[s];
            if p.present {
                let want = closeness(p.z_cm, REACH_CM).max(0.01);
                self.held[s] = if self.held[s] <= 0.0 { want } else { self.held[s] + (want - self.held[s]) * k };
                out[s] = self.held[s];
                open += p.open;
                n += 1.0;
            } else {
                self.held[s] = 0.0;
            }
        }
        Some((out, if n > 0.0 { open / n } else { 0.5 }))
    }
}

use crate::app::Input;
