//! Per-scene memory of the dials of the apps in the rack.
//!
//! The note bus lets a host read where each of an app's settings sits (0..1) and nudge one by a click, but not
//! set it outright. So a scene stores each dial's place, and recalling it chases that place one click at a
//! time, reading the app's published position back between clicks (a closed loop, so it needs no knowledge of
//! the app's own step size). Dials that are not numbers on a range (names, actions) are stored as `NONE` and
//! left alone.
use std::collections::BTreeMap;

/// Stored for a row that cannot be chased (a name, a readout).
pub const NONE: f32 = -1.0;
/// Ticks to wait between clicks on one dial, so the app has published the last click before the next.
pub const GAP: u8 = 4;
/// Most clicks one recall spends on one dial before giving up.
pub const MAX_CLICKS: u16 = 160;

/// Walks one dial to its stored place.
#[derive(Clone, Debug, PartialEq)]
pub struct Chase {
    pub target: f32,
    /// How close counts as there: half a step for a fixed list, a little for a slider.
    pub tol: f32,
    last_dir: i32,
    clicks: u16,
    wait: u8,
    pub done: bool,
}

impl Chase {
    pub fn new(target: f32, tol: f32) -> Self {
        Chase { target, tol, last_dir: 0, clicks: 0, wait: 0, done: target < 0.0 }
    }

    /// One tick with the dial's published place `pos`: the clicks to send now (-1, 0 or 1).
    /// It stops when it is close enough, when a click crossed over the target (the app's step is coarser than the
    /// tolerance, so this is as near as it gets), or when it has clicked too long.
    pub fn step(&mut self, pos: f32) -> i32 {
        if self.done {
            return 0;
        }
        if self.wait > 0 {
            self.wait -= 1;
            return 0;
        }
        let err = self.target - pos;
        if err.abs() <= self.tol || self.clicks >= MAX_CLICKS {
            self.done = true;
            return 0;
        }
        let dir = if err > 0.0 { 1 } else { -1 };
        if self.last_dir != 0 && dir != self.last_dir {
            self.done = true;
            return 0;
        }
        self.last_dir = dir;
        self.clicks += 1;
        self.wait = GAP;
        dir
    }
}

/// The dial places of every app, per scene: app name to one place per published row.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SceneDials(pub BTreeMap<String, Vec<f32>>);

impl SceneDials {
    pub fn put(&mut self, app: &str, places: Vec<f32>) {
        if places.iter().any(|p| *p >= 0.0) {
            self.0.insert(app.to_string(), places);
        }
    }
    pub fn get(&self, app: &str) -> Option<&Vec<f32>> {
        self.0.get(app)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A dial that moves `step` per click, read back each tick.
    fn run(mut pos: f32, target: f32, step: f32, tol: f32) -> (f32, u16) {
        let mut c = Chase::new(target, tol);
        let mut n = 0;
        for _ in 0..4000 {
            let d = c.step(pos);
            if d != 0 {
                pos = (pos + d as f32 * step).clamp(0.0, 1.0);
                n += 1;
            }
            if c.done {
                break;
            }
        }
        assert!(c.done);
        (pos, n)
    }

    #[test]
    fn a_fine_dial_lands_inside_the_tolerance_both_ways() {
        let (p, _) = run(0.9, 0.3, 0.02, 0.02);
        assert!((p - 0.3).abs() <= 0.02);
        let (p, _) = run(0.1, 0.8, 0.02, 0.02);
        assert!((p - 0.8).abs() <= 0.02);
    }

    #[test]
    fn a_coarse_dial_stops_at_the_nearest_step_and_does_not_hunt() {
        let (p, n) = run(0.0, 0.5, 0.3, 0.02);
        assert!((p - 0.6).abs() < 1e-5 || (p - 0.3).abs() < 1e-5, "{p}");
        assert!(n <= 3);
    }

    #[test]
    fn a_dial_already_there_and_an_unchaseable_row_get_no_clicks() {
        let mut c = Chase::new(0.5, 0.02);
        assert_eq!(c.step(0.51), 0);
        assert!(c.done);
        let mut n = Chase::new(NONE, 0.02);
        assert_eq!(n.step(0.0), 0);
    }

    #[test]
    fn a_dial_that_never_moves_gives_up() {
        let mut c = Chase::new(1.0, 0.02);
        let mut sent = 0;
        for _ in 0..5000 {
            if c.step(0.0) != 0 {
                sent += 1;
            }
        }
        assert_eq!(sent, MAX_CLICKS as i32);
        assert!(c.done);
    }

    #[test]
    fn scene_dials_round_trip_and_skip_empty_apps() {
        let mut s = SceneDials::default();
        s.put("Atlas", vec![0.2, NONE, 1.0]);
        s.put("Silent", vec![NONE, NONE]);
        let back: SceneDials = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back, s);
        assert!(back.get("Silent").is_none());
    }
}
