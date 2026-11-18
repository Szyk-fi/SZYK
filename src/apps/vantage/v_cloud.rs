//! View 2, POINT CLOUD: a perspective view of the last six seconds of both hands as points, slowly orbiting. Time runs
//! towards the viewer: the newest reading is the nearest, the oldest the farthest. Height is how close the hand is.
//!
//! Each reading is one bright point on its sensor's beam axis, plus four fainter points on the ring where the sensor's
//! 27 degree field of view cuts the beam at that range (turned a golden angle each reading, so the rings fill a
//! cone's surface over time). The axis points are measurements; the ring points are the field of view, not a shape.

use super::depth::REACH_CM;
use super::live::*;
use super::model::*;
use super::ui::*;
use crate::apps::chisel::gfx::height_rgb;
use crate::apps::chisel::model::closeness;
use crate::zones::Layout;
use crate::apps::pedalboard::canvas::{mix, Canvas, Fnt};

struct Cam {
    cx: f32,
    cy: f32,
    cos_y: f32,
    sin_y: f32,
    cos_p: f32,
    sin_p: f32,
    dist: f32,
    f: f32,
}
impl Cam {
    fn new(t: f32, depth: bool) -> Cam {
        let yaw = if depth { 0.18 * (t * 0.3).sin() } else { 0.62 * (t * 0.17).sin() + 0.08 * t };
        let pitch = 0.42 + 0.08 * (t * 0.23).sin();
        Cam { cx: 360.0, cy: PY as f32 + 178.0, cos_y: yaw.cos(), sin_y: yaw.sin(), cos_p: pitch.cos(), sin_p: pitch.sin(), dist: 3.5, f: 640.0 }
    }
    /// A world point to (screen x, screen y, scale, depth 0 near .. 1 far).
    fn project(&self, p: [f32; 3]) -> (f32, f32, f32, f32) {
        let x1 = p[0] * self.cos_y + p[2] * self.sin_y;
        let z1 = -p[0] * self.sin_y + p[2] * self.cos_y;
        let y2 = p[1] * self.cos_p - z1 * self.sin_p;
        let z2 = p[1] * self.sin_p + z1 * self.cos_p;
        let zc = (z2 + self.dist).max(0.3);
        let s = self.f / zc;
        (self.cx + x1 * s, self.cy - y2 * s, s, ((zc - 1.4) / 4.2).clamp(0.0, 1.0))
    }
}

const SENSOR_X: [f32; 2] = [-0.62, 0.62];
const FLOOR_Y: f32 = -0.45;
const TOP_Y: f32 = 0.95;
const Z_NEW: f32 = 1.9;
const Z_OLD: f32 = -1.9;
const CONE_TAN: f32 = 0.2401; // tan(13.5 degrees)
const COL: [u32; 2] = [0x7FD8FF, 0xFFA8E8];

pub fn paint(vs: &mut Visuals, c: &mut Canvas, live: &Live, bars: &Bars) {
    let cam = Cam::new(vs.t, live.depth.on());
    // the floor: a grid, fading with distance
    for i in -4..=4 {
        let x = i as f32 * 0.35;
        let (a, b) = (cam.project([x, FLOOR_Y, Z_OLD]), cam.project([x, FLOOR_Y, Z_NEW]));
        soft_line(c, a.0, a.1, b.0, b.1, 0.8, 0x2E5C8A, 0.22);
    }
    for k in 0..=10 {
        let z = Z_OLD + (Z_NEW - Z_OLD) * k as f32 / 10.0;
        let (a, b) = (cam.project([-1.4, FLOOR_Y, z]), cam.project([1.4, FLOOR_Y, z]));
        soft_line(c, a.0, a.1, b.0, b.1, 0.8, 0x2E5C8A, 0.14 + 0.12 * k as f32 / 10.0);
    }
    // the two beams as wire cones standing on their sensors
    for b in 0..2 {
        let top = TOP_Y - FLOOR_Y;
        let mut prev_ring: Option<[(f32, f32); 12]> = None;
        for lvl in 0..=5 {
            let h = top * lvl as f32 / 5.0;
            let r = h * CONE_TAN;
            let mut ring = [(0.0f32, 0.0f32); 12];
            for (k, slot) in ring.iter_mut().enumerate() {
                let a = k as f32 / 12.0 * std::f32::consts::TAU;
                let p = cam.project([SENSOR_X[b] + r * a.cos(), FLOOR_Y + h, Z_NEW + r * a.sin()]);
                *slot = (p.0, p.1);
            }
            if lvl > 0 {
                for k in 0..12 {
                    let (p, q) = (ring[k], ring[(k + 1) % 12]);
                    soft_line(c, p.0, p.1, q.0, q.1, 0.8, COL[b], if live.present[b] { 0.30 } else { 0.14 });
                }
            }
            if let Some(pr) = prev_ring {
                if lvl % 1 == 0 {
                    for k in (0..12).step_by(3) {
                        soft_line(c, pr[k].0, pr[k].1, ring[k].0, ring[k].1, 0.8, COL[b], if live.present[b] { 0.22 } else { 0.10 });
                    }
                }
            }
            prev_ring = Some(ring);
        }
        let base = cam.project([SENSOR_X[b], FLOOR_Y, Z_NEW]);
        glow(c, base.0, base.1, 16.0, COL[b], 0.5);
        label(c, if b == 0 { "L" } else { "R" }, base.0 as i32, base.1 as i32 + 8, Fnt::M, COL[b], 0);
    }
    if live.depth.on() {
        depth_cloud(c, &cam, live);
        return;
    }
    // the history: points, newest to oldest
    for h in 0..2 {
        let mut prev: Option<(f32, f32)> = None;
        for age in 0..HIST {
            let (v, semis) = vs.hist[h].ago(age);
            if v < 0.0 {
                prev = None;
                continue;
            }
            let fresh = 1.0 - age as f32 / HIST as f32;
            let z = Z_NEW + (Z_OLD - Z_NEW) * age as f32 / HIST as f32;
            let hgt = (TOP_Y - FLOOR_Y) * v;
            let y = FLOOR_Y + hgt;
            let col = mix(COL[h], hsv(hue_of(semis), 0.65, 1.0), 0.65);
            let (sx, sy, s, depth) = cam.project([SENSOR_X[h], y, z]);
            let fog = 1.0 - 0.55 * depth;
            if let Some((px, py)) = prev {
                soft_line(c, px, py, sx, sy, 1.0, col, 0.30 * fresh * fog);
            }
            prev = Some((sx, sy));
            glow(c, sx, sy, 2.2 + s * 0.011, col, (0.35 + 0.65 * fresh) * fog);
            // the field of view cut at this range: four fainter points on a ring
            let r = hgt * CONE_TAN;
            if r > 0.01 {
                let phi = age as f32 * 2.399_963 + h as f32 * 3.14;
                for k in 0..4 {
                    let a = phi + k as f32 * std::f32::consts::FRAC_PI_2;
                    let p = cam.project([SENSOR_X[h] + r * a.cos(), y, z + r * a.sin()]);
                    glow(c, p.0, p.1, 1.7 + p.2 * 0.006, col, 0.22 * fresh * (1.0 - 0.55 * p.3));
                }
            }
        }
    }
    // the hands now: the nearest point, big
    for h in 0..2 {
        if !live.present[h] {
            continue;
        }
        let y = FLOOR_Y + (TOP_Y - FLOOR_Y) * live.v[h];
        let p = cam.project([SENSOR_X[h], y, Z_NEW]);
        let base = cam.project([SENSOR_X[h], FLOOR_Y, Z_NEW]);
        soft_line(c, base.0, base.1, p.0, p.1, 1.2, COL[h], 0.55);
        glow(c, p.0, p.1, 30.0, COL[h], 0.5);
        glow(c, p.0, p.1, 9.0, 0xFFFFFF, 0.85);
        let tag = if bars.pitch_hand == h || live.mode == 1 { bars.note[h].clone() } else { format!("{}%", ((1.0 - live.v[h]) * 100.0).round() as i32) };
        label(c, &tag, p.0 as i32 + if h == 0 { -26 } else { 26 }, p.1 as i32 - 8, Fnt::M, 0xFFFFFF, if h == 0 { 1 } else { -1 });
    }
    label(c, "TIME", 40, PY + PH - 24, Fnt::M, mix(0x000000, 0x6AC8FF, 0.7), -1);
    label(c, "NEWEST NEAR, 6 S AGO FAR", 40, PY + 8, Fnt::M, mix(0x000000, 0x6AC8FF, 0.55), -1);
    let _ = vs;
}

/// The real zones as points in the same room: x across the device, height from the distance, depth from the zone's row.
/// Neighbouring zones of one sensor are joined, so the silhouette of the hand shows as a net.
fn depth_cloud(c: &mut Canvas, cam: &Cam, live: &Live) {
    let d = &live.depth;
    let to_world = |s: usize, p: [f32; 3]| [SENSOR_X[s] + p[0] * 0.0775, FLOOR_Y + (TOP_Y - FLOOR_Y) * (p[2] / REACH_CM).clamp(0.0, 1.3), Z_NEW - p[1] * 0.0775];
    for s in 0..2 {
        if !d.frame.have[s] {
            continue;
        }
        let l = Layout::new(d.frame.grid[s]);
        let (nc, nr) = (l.cols(), l.rows());
        for j in 0..nr {
            for i in 0..nc {
                let q = &d.frame.cells[s][j * nc + i];
                if !q.ok {
                    continue;
                }
                let a = cam.project(to_world(s, q.p));
                let col = height_rgb(closeness(q.p[2], REACH_CM));
                let fog = 1.0 - 0.45 * a.3;
                for (di, dj) in [(1usize, 0usize), (0, 1)] {
                    if i + di < nc && j + dj < nr {
                        let n = &d.frame.cells[s][(j + dj) * nc + i + di];
                        if n.ok && (n.p[2] - q.p[2]).abs() < 6.0 {
                            let b = cam.project(to_world(s, n.p));
                            soft_line(c, a.0, a.1, b.0, b.1, 1.0, col, 0.45 * fog);
                        }
                    }
                }
                glow(c, a.0, a.1, 5.0 + a.2 * 0.02, col, 0.95 * fog);
            }
        }
    }
    for h in 0..2 {
        let p = &d.pose[h];
        if p.present {
            let a = cam.project(to_world(h, [p.x_cm, p.y_cm, p.z_cm]));
            glow(c, a.0, a.1, 26.0, COL[h], 0.35);
            soft_ring(c, a.0, a.1, 9.0, 1.6, 0xFFFFFF, 0.8);
        }
    }
    label(c, "EVERY POINT IS A MEASURED ZONE", 40, PY + 8, Fnt::M, mix(0x000000, 0x6AC8FF, 0.7), -1);
    label(c, "LINES JOIN NEIGHBOURS THAT ARE WITHIN 6 CM", 40, PY + 28, Fnt::M, mix(0x000000, 0x6AC8FF, 0.5), -1);
}
