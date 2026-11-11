//! From 21 hand points to gestures and per-finger numbers. Pure geometry on the network's landmarks: finger
//! extension from how straight each finger is, pinch from thumb-to-index distance in palm lengths, swipes from
//! where the palm has travelled in the last third of a second.

use std::collections::VecDeque;

pub const WRIST: usize = 0;
pub const THUMB_TIP: usize = 4;
pub const INDEX_MCP: usize = 5;
pub const INDEX_TIP: usize = 8;
pub const MIDDLE_MCP: usize = 9;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Gesture {
    #[default]
    None,
    Open,
    Fist,
    Point,
    Peace,
    ThumbsUp,
    Pinch,
}

impl Gesture {
    pub fn name(self) -> &'static str {
        match self {
            Gesture::None => "none",
            Gesture::Open => "open",
            Gesture::Fist => "fist",
            Gesture::Point => "point",
            Gesture::Peace => "peace",
            Gesture::ThumbsUp => "thumbs up",
            Gesture::Pinch => "pinch",
        }
    }
}

/// Everything the apps publish about one hand, 0..1 unless noted.
#[derive(Clone, Copy, Debug, Default)]
pub struct Features {
    /// Thumb, index, middle, ring, little: 0 = curled, 1 = straight.
    pub fingers: [f32; 5],
    /// 1 when thumb tip and index tip touch.
    pub pinch: f32,
    /// Thumb tip to index tip distance in palm lengths (raw, for the gate's hysteresis).
    pub pinch_dist: f32,
    /// Mean of the four fingers.
    pub open: f32,
    pub gesture: Gesture,
    /// Wrist to middle-finger base in pixels: how big the hand is, so how near.
    pub palm_len: f32,
}

fn d3(a: &[f32; 3], b: &[f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn clamp01(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

/// `pts` in pixels (z in pixel units). `prev_pinch` gives the pinch gate some hysteresis.
pub fn features(pts: &[[f32; 3]; 21], prev_pinch: bool) -> Features {
    let palm = d3(&pts[WRIST], &pts[MIDDLE_MCP]).max(1e-3);
    let mut fingers = [0.0f32; 5];
    for (i, base) in [5usize, 9, 13, 17].iter().enumerate() {
        let (m, p, d, t) = (&pts[*base], &pts[base + 1], &pts[base + 2], &pts[base + 3]);
        let path = d3(m, p) + d3(p, d) + d3(d, t);
        let straight = d3(m, t) / path.max(1e-3);
        fingers[i + 1] = clamp01((straight - 0.55) / 0.37);
    }
    fingers[0] = clamp01((d3(&pts[THUMB_TIP], &pts[INDEX_MCP]) / palm - 0.4) / 0.5);
    let pinch_dist = d3(&pts[THUMB_TIP], &pts[INDEX_TIP]) / palm;
    let pinch = clamp01(1.0 - (pinch_dist - 0.12) / 0.63);
    let open = (fingers[1] + fingers[2] + fingers[3] + fingers[4]) / 4.0;
    let [thumb, index, middle, ring, little] = fingers;
    let curled = |v: f32| v < 0.4;
    let straight = |v: f32| v > 0.7;
    let pinching = pinch_dist < if prev_pinch { 0.40 } else { 0.28 };
    let gesture = if pinching && !(curled(index) && curled(middle) && curled(ring) && curled(little)) {
        Gesture::Pinch
    } else if straight(index) && curled(middle) && curled(ring) && curled(little) {
        Gesture::Point
    } else if straight(index) && straight(middle) && curled(ring) && curled(little) {
        Gesture::Peace
    } else if thumb > 0.7 && curled(index) && curled(middle) && curled(ring) && curled(little) {
        Gesture::ThumbsUp
    } else if curled(index) && curled(middle) && curled(ring) && curled(little) {
        Gesture::Fist
    } else if open > 0.7 {
        Gesture::Open
    } else {
        Gesture::None
    };
    Features { fingers, pinch, pinch_dist, open, gesture, palm_len: palm }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Swipe {
    Left,
    Right,
    Up,
    Down,
}

/// Watches one hand's palm centre (normalised 0..1 image coordinates, seconds) and reports a swipe when it moves
/// far and fast enough, then holds off for a moment so one stroke is one event.
#[derive(Default)]
pub struct SwipeDetector {
    hist: VecDeque<(f32, f32, f32)>,
    quiet_until: f32,
}

pub const SWIPE_WINDOW: f32 = 0.35;
pub const SWIPE_DISTANCE: f32 = 0.22;

impl SwipeDetector {
    pub fn lost(&mut self) {
        self.hist.clear();
    }

    pub fn update(&mut self, t: f32, x: f32, y: f32) -> Option<Swipe> {
        self.hist.push_back((t, x, y));
        while self.hist.front().is_some_and(|h| t - h.0 > SWIPE_WINDOW) {
            self.hist.pop_front();
        }
        if t < self.quiet_until {
            return None;
        }
        let first = *self.hist.front()?;
        let (dx, dy) = (x - first.1, y - first.2);
        if dx.abs().max(dy.abs()) < SWIPE_DISTANCE {
            return None;
        }
        self.quiet_until = t + 0.45;
        self.hist.clear();
        Some(if dx.abs() > dy.abs() { if dx > 0.0 { Swipe::Right } else { Swipe::Left } } else if dy > 0.0 { Swipe::Down } else { Swipe::Up })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A synthetic hand skeleton, only for testing the geometry rules; the real-image accuracy tests are in
    /// `vision::tests`.
    fn skeleton(curl: [f32; 5], thumb_tip_to_index: f32) -> [[f32; 3]; 21] {
        let mut p = [[0.0f32; 3]; 21];
        p[0] = [0.0, 100.0, 0.0];
        let bases = [(-40.0, 0.0), (-15.0, 0.0), (10.0, 0.0), (35.0, 0.0)];
        for (i, (bx, _)) in bases.iter().enumerate() {
            let base = 5 + i * 4;
            let c = curl[i + 1];
            p[base] = [*bx, 20.0, 0.0];
            let seg = 25.0;
            let (mut x, mut y, mut a) = (*bx, 20.0f32, 0.0f32);
            for j in 1..4 {
                a += c * 1.5;
                x += seg * a.sin() * 0.0;
                y -= seg * a.cos();
                x += seg * a.sin();
                p[base + j] = [x, y, 0.0];
            }
        }
        p[9] = [-15.0, 0.0, 0.0];
        p[1] = [-60.0, 70.0, 0.0];
        p[2] = [-70.0, 55.0, 0.0];
        p[3] = [-75.0 - curl[0] * 0.0, 40.0, 0.0];
        p[4] = [p[8][0] - thumb_tip_to_index, p[8][1], 0.0];
        if curl[0] < 0.5 {
            p[4] = [-110.0, 30.0, 0.0];
        }
        p
    }

    #[test]
    fn extension_follows_how_straight_a_finger_is() {
        let open = features(&skeleton([0.0; 5], 100.0), false);
        assert!(open.fingers[1..].iter().all(|&f| f > 0.9), "{:?}", open.fingers);
        let fist = features(&skeleton([1.0; 5], 100.0), false);
        assert!(fist.fingers[1..].iter().all(|&f| f < 0.3), "{:?}", fist.fingers);
    }

    #[test]
    fn a_swipe_needs_distance_inside_the_window_and_fires_once() {
        let mut s = SwipeDetector::default();
        let mut got = Vec::new();
        for i in 0..20 {
            let t = i as f32 * 0.03;
            if let Some(sw) = s.update(t, 0.2 + i as f32 * 0.03, 0.5) {
                got.push(sw);
            }
        }
        assert_eq!(got, vec![Swipe::Right], "one stroke, one event");
        let mut s = SwipeDetector::default();
        for i in 0..40 {
            assert_eq!(s.update(i as f32 * 0.1, 0.2 + i as f32 * 0.01, 0.5), None, "slow drift is not a swipe");
        }
    }
}
