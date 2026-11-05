//! Hand tracking: palm detector finds hands, the landmark net measures each, and each hand's next search
//! window comes from its own landmarks (so a tracked hand costs one 224x224 net run, not two networks).

use super::frame::{Frame, RoiRect};
use super::gestures::{self, Features};
use super::nets::{HandNet, HandPose, PalmNet, SsdHit};
use std::f32::consts::PI;

fn normalize(a: f32) -> f32 {
    a - 2.0 * PI * ((a + PI) / (2.0 * PI)).floor()
}

/// MediaPipe's rotation: turn so the vector `a -> b` points straight up.
pub fn rotation_to_up(a: [f32; 2], b: [f32; 2]) -> f32 {
    normalize(PI / 2.0 - (-(b[1] - a[1])).atan2(b[0] - a[0]))
}

/// The search window for a palm detection: rotated by the wrist-to-middle-finger-base line, moved up the hand,
/// 2.6 times the palm box (MediaPipe's palm-to-hand ROI).
pub fn palm_roi(hit: &SsdHit) -> RoiRect {
    let rot = rotation_to_up(hit.kps[0], hit.kps[2]);
    let (w, h) = (hit.det.w(), hit.det.h());
    let (cx, cy) = ((hit.det.x0 + hit.det.x1) / 2.0, (hit.det.y0 + hit.det.y1) / 2.0);
    let (s, c) = rot.sin_cos();
    let size = w.max(h) * 2.6;
    RoiRect { cx: cx + 0.5 * h * s, cy: cy - 0.5 * h * c, w: size, h: size, rot }
}

/// The next window from a hand's own landmarks (MediaPipe's landmarks-to-ROI: the points' bounds in the hand's
/// upright frame, doubled, nudged up by a tenth).
pub fn landmarks_roi(pts: &[[f32; 3]; 21]) -> RoiRect {
    let rot = rotation_to_up([pts[0][0], pts[0][1]], [pts[9][0], pts[9][1]]);
    let (s, c) = rot.sin_cos();
    // Into the upright frame (rotate by -rot) about the origin; bounds there.
    let up = |p: &[f32; 3]| (p[0] * c + p[1] * s, -p[0] * s + p[1] * c);
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for p in pts {
        let (x, y) = up(p);
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    let (w, h) = (x1 - x0, y1 - y0);
    let (ux, uy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0 - 0.1 * h);
    // Back to the frame.
    let (cx, cy) = (ux * c - uy * s, ux * s + uy * c);
    let size = w.max(h) * 2.0;
    RoiRect { cx, cy, w: size, h: size, rot }
}

pub struct Tracked {
    pub pose: HandPose,
    pub roi: RoiRect,
    pub pinching: bool,
    pub id: u32,
}

pub struct HandTracker {
    palm: PalmNet,
    hand: HandNet,
    pub tracks: Vec<Tracked>,
    pub max_hands: usize,
    pub min_conf: f32,
    since_palm: u32,
    next_id: u32,
    buf: Vec<f32>,
    /// Palm detector runs: counted so tests can show tracking saves it.
    pub palm_runs: u64,
    pub hand_runs: u64,
}

fn bounds(p: &[[f32; 3]; 21]) -> (f32, f32, f32, f32) {
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for q in p {
        x0 = x0.min(q[0]);
        y0 = y0.min(q[1]);
        x1 = x1.max(q[0]);
        y1 = y1.max(q[1]);
    }
    (x0, y0, x1, y1)
}

impl HandTracker {
    pub fn new() -> tract_onnx::prelude::TractResult<HandTracker> {
        Ok(HandTracker { palm: PalmNet::new()?, hand: HandNet::new()?, tracks: Vec::new(), max_hands: 2, min_conf: 0.6, since_palm: 99, next_id: 1, buf: Vec::new(), palm_runs: 0, hand_runs: 0 })
    }

    pub fn reset(&mut self) {
        self.tracks.clear();
        self.since_palm = 99;
    }

    /// One frame. Tracked hands are re-measured in their own windows; the palm detector runs when there are
    /// fewer hands than `max_hands` (every frame when none, every few frames when one).
    pub fn update(&mut self, f: &Frame) -> tract_onnx::prelude::TractResult<()> {
        let mut kept: Vec<Tracked> = Vec::new();
        for t in std::mem::take(&mut self.tracks) {
            self.hand_runs += 1;
            if let Some(pose) = self.hand.run(f, &t.roi, &mut self.buf)? {
                if pose.conf >= self.min_conf {
                    let roi = landmarks_roi(&pose.pts);
                    kept.push(Tracked { pose, roi, pinching: t.pinching, id: t.id });
                }
            }
        }
        self.tracks = kept;
        self.since_palm += 1;
        let want_search = self.tracks.len() < self.max_hands && (self.tracks.is_empty() || self.since_palm >= 4);
        if want_search {
            self.since_palm = 0;
            self.palm_runs += 1;
            let mut hits = self.palm.detect(f, &mut self.buf)?;
            hits.sort_by(|a, b| b.det.score.partial_cmp(&a.det.score).unwrap_or(std::cmp::Ordering::Equal));
            for hit in hits {
                if self.tracks.len() >= self.max_hands {
                    break;
                }
                let (cx, cy) = ((hit.det.x0 + hit.det.x1) / 2.0, (hit.det.y0 + hit.det.y1) / 2.0);
                // A palm inside an existing hand's bounds is that hand.
                if self.tracks.iter().any(|t| {
                    let (x0, y0, x1, y1) = bounds(&t.pose.pts);
                    cx > x0 && cx < x1 && cy > y0 && cy < y1
                }) {
                    continue;
                }
                let roi = palm_roi(&hit);
                self.hand_runs += 1;
                if let Some(pose) = self.hand.run(f, &roi, &mut self.buf)? {
                    if pose.conf >= self.min_conf {
                        let roi = landmarks_roi(&pose.pts);
                        self.tracks.push(Tracked { pose, roi, pinching: false, id: self.next_id });
                        self.next_id += 1;
                    }
                }
            }
        }
        for t in &mut self.tracks {
            let ft: Features = gestures::features(&t.pose.pts, t.pinching);
            t.pinching = ft.gesture == gestures::Gesture::Pinch;
        }
        Ok(())
    }
}
