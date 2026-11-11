//! One frame in, everything the apps need out. Owns the networks (each built the first time something asks for
//! it, so an app that never runs the Crowd counter never pays for it) and the per-hand state (which slot a hand
//! is in, swipe detectors). Runs on the vision thread only.

use super::faces::{FaceMetrics, FaceTracker};
use super::frame::Frame;
use super::gestures::{self, Features, Swipe, SwipeDetector};
use super::hands::HandTracker;
use super::nets::Det;
use super::people::CrowdCounter;
use super::scene::{self, ColorOut, MotionAnalyzer, MotionOut};
use std::sync::Arc;
use std::time::Instant;

pub const W_HANDS: u32 = 1;
pub const W_FACE: u32 = 2;
pub const W_CROWD: u32 = 4;
pub const W_COLOR: u32 = 8;
pub const W_MOTION: u32 = 16;

#[derive(Clone, Copy, Debug, Default)]
pub struct Timing {
    pub hands_ms: f32,
    pub face_ms: f32,
    pub crowd_ms: f32,
    pub scene_ms: f32,
    pub total_ms: f32,
}

#[derive(Clone, Debug)]
pub struct HandOut {
    /// 0 = the hand on the left of the picture, 1 = the right.
    pub slot: usize,
    /// x, y in 0..1 picture coordinates; z in picture widths (relative to the wrist).
    pub pts: [[f32; 3]; 21],
    pub conf: f32,
    pub feat: Features,
    /// Palm centre, 0..1.
    pub center: [f32; 2],
    pub id: u32,
}

#[derive(Clone, Debug)]
pub struct FaceOut {
    pub metrics: FaceMetrics,
    /// 478 points, x y in 0..1.
    pub mesh: Vec<[f32; 2]>,
    pub presence: f32,
    /// Box in 0..1 (x0, y0, x1, y1) when the detector has just run.
    pub bbox: Option<[f32; 4]>,
}

#[derive(Clone, Debug, Default)]
pub struct CrowdOut {
    pub count: usize,
    pub persons: usize,
    pub faces: usize,
    /// Boxes in 0..1 (x0, y0, x1, y1).
    pub heads: Vec<[f32; 4]>,
    pub face_boxes: Vec<[f32; 4]>,
}

#[derive(Clone, Default)]
pub struct Analysis {
    /// False while the camera is off or nothing wants it: every output is zero.
    pub active: bool,
    pub seq: u64,
    /// Seconds since the vision thread started, at the moment of capture.
    pub t: f64,
    pub w: usize,
    pub h: usize,
    pub preview: Option<Arc<Frame>>,
    pub hands: Vec<HandOut>,
    pub swipes: Vec<(usize, Swipe)>,
    pub face: Option<FaceOut>,
    /// Boxes of every face the detector saw on its last run (0..1).
    pub faces_seen: Vec<[f32; 4]>,
    pub crowd: Option<CrowdOut>,
    pub color: Option<ColorOut>,
    pub motion: Option<MotionOut>,
    pub timing: Timing,
    pub error: Option<String>,
}

fn norm_box(d: &Det, w: usize, h: usize) -> [f32; 4] {
    [d.x0 / w as f32, d.y0 / h as f32, d.x1 / w as f32, d.y1 / h as f32]
}

#[derive(Default)]
pub struct Analyzer {
    hands: Option<HandTracker>,
    face: Option<FaceTracker>,
    crowd: Option<CrowdCounter>,
    motion: MotionAnalyzer,
    swipes: [SwipeDetector; 2],
    slot_of: [Option<u32>; 2],
    crowd_every: u32,
    crowd_age: u32,
    last_crowd: Option<CrowdOut>,
    last_faces_seen: Vec<[f32; 4]>,
    pub errors: Vec<String>,
}

impl Analyzer {
    pub fn new() -> Analyzer {
        Analyzer { crowd_every: 3, ..Default::default() }
    }

    /// Hands only; for tests that need the tracker's counters.
    pub fn hand_tracker(&mut self) -> Option<&mut HandTracker> {
        self.hands.as_mut()
    }

    pub fn reset(&mut self) {
        if let Some(h) = &mut self.hands {
            h.reset();
        }
        if let Some(f) = &mut self.face {
            f.reset();
        }
        self.motion.reset();
        self.last_crowd = None;
        self.crowd_age = 0;
        self.last_faces_seen.clear();
        self.slot_of = [None, None];
        for s in &mut self.swipes {
            s.lost();
        }
    }

    pub fn analyze(&mut self, f: &Frame, want: u32, t: f64, preview_w: usize) -> Analysis {
        let start = Instant::now();
        let mut a = Analysis { active: true, seq: f.seq, t, w: f.w, h: f.h, ..Default::default() };
        let pw = preview_w.min(f.w).max(1);
        a.preview = Some(Arc::new(f.downscale(pw, (f.h * pw / f.w).max(1))));
        let (fw, fh) = (f.w as f32, f.h as f32);
        if want & W_HANDS != 0 {
            let t0 = Instant::now();
            if self.hands.is_none() {
                match HandTracker::new() {
                    Ok(h) => self.hands = Some(h),
                    Err(e) => self.errors.push(format!("hand models: {e}")),
                }
            }
            if let Some(tr) = &mut self.hands {
                if let Err(e) = tr.update(f) {
                    self.errors.push(format!("hand tracking: {e}"));
                }
                let mut hands: Vec<HandOut> = tr
                    .tracks
                    .iter()
                    .map(|t| {
                        let pts: [[f32; 3]; 21] = std::array::from_fn(|i| [t.pose.pts[i][0] / fw, t.pose.pts[i][1] / fh, t.pose.pts[i][2] / fw]);
                        let feat = gestures::features(&t.pose.pts, t.pinching);
                        let c = [(pts[0][0] + pts[9][0]) / 2.0, (pts[0][1] + pts[9][1]) / 2.0];
                        HandOut { slot: 0, pts, conf: t.pose.conf, feat, center: c, id: t.id }
                    })
                    .collect();
                // Sticky slots: a hand keeps its slot while it is tracked; a new one takes the side it is on.
                for s in 0..2 {
                    if let Some(id) = self.slot_of[s] {
                        if !hands.iter().any(|h| h.id == id) {
                            self.slot_of[s] = None;
                        }
                    }
                }
                for h in &mut hands {
                    if let Some(s) = self.slot_of.iter().position(|x| *x == Some(h.id)) {
                        h.slot = s;
                    } else {
                        let prefer = if h.center[0] < 0.5 { 0 } else { 1 };
                        let s = if self.slot_of[prefer].is_none() { prefer } else { 1 - prefer };
                        self.slot_of[s] = Some(h.id);
                        h.slot = s;
                    }
                }
                for s in 0..2 {
                    match hands.iter().find(|h| h.slot == s) {
                        Some(h) => {
                            if let Some(sw) = self.swipes[s].update(t as f32, h.center[0], h.center[1]) {
                                a.swipes.push((s, sw));
                            }
                        }
                        None => self.swipes[s].lost(),
                    }
                }
                hands.sort_by_key(|h| h.slot);
                a.hands = hands;
            }
            a.timing.hands_ms = t0.elapsed().as_secs_f32() * 1000.0;
        }
        if want & W_FACE != 0 {
            let t0 = Instant::now();
            if self.face.is_none() {
                match FaceTracker::new() {
                    Ok(x) => self.face = Some(x),
                    Err(e) => self.errors.push(format!("face models: {e}")),
                }
            }
            if let Some(tr) = &mut self.face {
                match tr.update(f) {
                    Ok(Some(v)) => {
                        if v.det.is_some() {
                            self.last_faces_seen = tr.last_faces.iter().map(|h| norm_box(&h.det, f.w, f.h)).collect();
                        }
                        a.face = Some(FaceOut {
                            metrics: v.metrics,
                            mesh: v.mesh.iter().map(|p| [p[0] / fw, p[1] / fh]).collect(),
                            presence: 1.0 / (1.0 + (-v.presence).exp()),
                            bbox: v.det.as_ref().map(|h| norm_box(&h.det, f.w, f.h)),
                        });
                    }
                    Ok(None) => self.last_faces_seen.clear(),
                    Err(e) => self.errors.push(format!("face tracking: {e}")),
                }
                a.faces_seen = self.last_faces_seen.clone();
            }
            a.timing.face_ms = t0.elapsed().as_secs_f32() * 1000.0;
        }
        if want & W_CROWD != 0 {
            let t0 = Instant::now();
            if self.crowd.is_none() {
                match CrowdCounter::new() {
                    Ok(x) => self.crowd = Some(x),
                    Err(e) => self.errors.push(format!("crowd models: {e}")),
                }
            }
            if let Some(c) = &mut self.crowd {
                self.crowd_age += 1;
                if self.crowd_age >= self.crowd_every || self.last_crowd.is_none() {
                    self.crowd_age = 0;
                    match c.count(f) {
                        Ok(v) => {
                            // Person boxes are the detector's head boxes; a face YuNet saw is more exact, so
                            // the overlay lists both.
                            self.last_crowd = Some(CrowdOut {
                                count: v.count(),
                                persons: v.persons,
                                faces: v.faces,
                                heads: v.heads.iter().map(|d| norm_box(d, f.w, f.h)).collect(),
                                face_boxes: v.face_dets.iter().map(|d| norm_box(d, f.w, f.h)).collect(),
                            })
                        }
                        Err(e) => self.errors.push(format!("crowd counting: {e}")),
                    }
                }
                a.crowd = self.last_crowd.clone();
            }
            a.timing.crowd_ms = t0.elapsed().as_secs_f32() * 1000.0;
        }
        if want & (W_COLOR | W_MOTION) != 0 {
            let t0 = Instant::now();
            if want & W_COLOR != 0 {
                a.color = Some(scene::color(f));
            }
            if want & W_MOTION != 0 {
                a.motion = Some(self.motion.update(f, t));
            }
            a.timing.scene_ms = t0.elapsed().as_secs_f32() * 1000.0;
        }
        if let Some(e) = self.errors.last() {
            a.error = Some(e.clone());
        }
        a.timing.total_ms = start.elapsed().as_secs_f32() * 1000.0;
        a
    }
}
