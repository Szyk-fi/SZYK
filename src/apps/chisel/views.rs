//! The six views of what the two sensors see: MESH (flat translucent faces), WIRE (the classic wire mesh), POINTS (a point
//! cloud with the beams), HEIGHT (the raw grid, cell by cell, in numbers), CONTOUR (iso-lines of the height) and SCAN (what
//! has been swept so far).
//!
//! Every view draws only zones that returned a measurement. Nothing is invented: the smoothing of the MESH view is a
//! display option (it is named on screen) and the real zones are drawn on top of it as dots; the model's own scene, when
//! there is one, is drawn faint and pink beside what the sensors made of it.

use super::gfx::*;
use super::model::*;
use super::ui::*;
use crate::apps::pedalboard::canvas::{mix, Canvas, Fnt};
use crate::zone_sim::{Prim, Scene};
use crate::zones::*;

/// The last few frames' points, for the afterimages of the point cloud.
#[derive(Clone)]
pub struct Trail {
    pts: [[[f32; 3]; 2 * MAX_ZONES]; 6],
    n: [usize; 6],
    head: usize,
}
impl Trail {
    pub fn new() -> Trail {
        Trail { pts: [[[0.0; 3]; 2 * MAX_ZONES]; 6], n: [0; 6], head: 0 }
    }
    pub fn push(&mut self, f: &Frame) {
        let mut n = 0;
        for s in 0..2 {
            for k in 0..f.grid[s].zones() {
                if f.cells[s][k].ok && n < 2 * MAX_ZONES {
                    self.pts[self.head][n] = f.cells[s][k].p;
                    n += 1;
                }
            }
        }
        self.n[self.head] = n;
        self.head = (self.head + 1) % 6;
    }
    pub fn clear(&mut self) {
        self.n = [0; 6];
    }
    /// (age 1.., points) of the older frames, newest first.
    fn older(&self) -> impl Iterator<Item = (usize, &[[f32; 3]])> {
        (1..6).map(move |age| {
            let i = (self.head + 6 - 1 - age) % 6;
            (age, &self.pts[i][..self.n[i]])
        })
    }
}

/// Everything a view needs.
pub struct ViewData<'a> {
    pub frame: &'a Frame,
    pub pose: &'a Pose,
    pub reach: f32,
    pub cam: Cam,
    pub vw: i32,
    pub smooth: bool,
    pub ghost: Option<&'a Scene>,
    pub trail: &'a Trail,
    pub scan: &'a ScanMap,
    pub t: f32,
}

pub fn default_cam(vw: i32) -> Cam {
    Cam { yaw: -0.45, pitch: 0.95, scale: if vw > 600 { 9.0 } else { 7.5 }, ox: vw as f32 / 2.0, oy: PY as f32 + 190.0, target: [0.0, 0.0, 16.0] }
}

fn clip(vw: i32) -> (i32, i32, i32, i32) {
    (0, PY, vw, H - BAR_H - PY)
}

/// Paints view `v` into the plot area (the bars are painted over it afterwards).
pub fn paint(c: &mut Canvas, v: usize, d: &ViewData) {
    match v {
        0 | 1 | 2 => {
            scene_frame(c, d);
            match v {
                0 => mesh(c, d),
                1 => wire(c, d),
                _ => points(c, d),
            }
            if d.ghost.is_some() {
                ghost(c, d);
            }
        }
        3 => height_view(c, d),
        4 => contour_view(c, d),
        _ => scan_view(c, d),
    }
}

// ---------------------------------------------------------------------------------------------- the room

fn line3(c: &mut Canvas, cam: &Cam, a: [f32; 3], b: [f32; 3], w: f32, rgb: u32, alpha: f32) {
    let (p, q) = (cam.project(a), cam.project(b));
    soft_line(c, p.0, p.1, q.0, q.1, w, rgb, alpha);
}

/// The device's face with its two sensors, and the two fields of view at the height of the hand.
fn scene_frame(c: &mut Canvas, d: &ViewData) {
    let cam = &d.cam;
    let z = if d.pose.present { d.pose.z_cm.clamp(8.0, d.reach) } else { (d.reach * 0.6).clamp(12.0, 40.0) };
    let plate = [[-18.0, -7.5, 0.0], [18.0, -7.5, 0.0], [18.0, 7.5, 0.0], [-18.0, 7.5, 0.0]];
    for i in 0..4 {
        line3(c, cam, plate[i], plate[(i + 1) % 4], 1.0, DIM, 0.35);
    }
    let g = if d.frame.have[0] { d.frame.grid[0] } else { d.frame.grid[1] };
    let (half, halfy) = (z * (g.fov_x_deg() / 2.0).to_radians().tan(), z * (g.fov_y_deg() / 2.0).to_radians().tan());
    for s in 0..2 {
        let sx = if s == 0 { -BASELINE_CM / 2.0 } else { BASELINE_CM / 2.0 };
        let on = d.frame.have[s];
        let col = if on { COOL } else { 0x3A4A58 };
        let corners = [[sx - half, -halfy, z], [sx + half, -halfy, z], [sx + half, halfy, z], [sx - half, halfy, z]];
        for i in 0..4 {
            line3(c, cam, corners[i], corners[(i + 1) % 4], 1.0, col, 0.30);
            line3(c, cam, [sx, 0.0, 0.0], corners[i], 0.8, col, 0.10);
        }
        let (px, py, _) = cam.project([sx, 0.0, 0.0]);
        glow(c, px, py, 14.0, accent(), 0.8);
    }
    // the gap between the windows is not seen: say so where it is
    let (gx, gy, _) = cam.project([0.0, 0.0, z]);
    let gap = (BASELINE_CM / 2.0 - half).max(0.0);
    if gap > 0.5 {
        let (a, b) = (cam.project([-gap, 0.0, z]), cam.project([gap, 0.0, z]));
        soft_line(c, a.0, a.1, b.0, b.1, 1.0, BAD, 0.20);
        label(c, "NOT SEEN", gx as i32, gy as i32 + 6, Fnt::M, mix(0x000000, BAD, 0.8), 0);
    }
}

fn ghost(c: &mut Canvas, d: &ViewData) {
    let Some(sc) = d.ghost else { return };
    let cam = &d.cam;
    for p in sc.prims().iter() {
        match *p {
            Prim::None => {}
            Prim::Obb { c: ctr, a, h, .. } => {
                let corner = |sx: f32, sy: f32, sz: f32| {
                    let l = [sx * h[0], sy * h[1], sz * h[2]];
                    [ctr[0] + a[0][0] * l[0] + a[1][0] * l[1] + a[2][0] * l[2], ctr[1] + a[0][1] * l[0] + a[1][1] * l[1] + a[2][1] * l[2], ctr[2] + a[0][2] * l[0] + a[1][2] * l[1] + a[2][2] * l[2]]
                };
                for i in 0..8usize {
                    for bit in 0..3 {
                        if i & (1 << bit) == 0 {
                            let j = i | (1 << bit);
                            let s = |n: usize| (if n & 1 == 0 { -1.0 } else { 1.0 }, if n & 2 == 0 { -1.0 } else { 1.0 }, if n & 4 == 0 { -1.0 } else { 1.0 });
                            let (a0, b0) = (s(i), s(j));
                            line3(c, cam, corner(a0.0, a0.1, a0.2), corner(b0.0, b0.1, b0.2), 0.8, MODEL, 0.30);
                        }
                    }
                }
            }
            Prim::Sphere { c: ctr, r, .. } => {
                for k in 0..3 {
                    let mut prev = None;
                    for i in 0..=20 {
                        let a = i as f32 / 20.0 * std::f32::consts::TAU;
                        let (s, co) = (a.sin() * r, a.cos() * r);
                        let p = match k {
                            0 => [ctr[0] + co, ctr[1] + s, ctr[2]],
                            1 => [ctr[0] + co, ctr[1], ctr[2] + s],
                            _ => [ctr[0], ctr[1] + co, ctr[2] + s],
                        };
                        if let Some(q) = prev {
                            line3(c, cam, q, p, 0.8, MODEL, 0.30);
                        }
                        prev = Some(p);
                    }
                }
            }
            Prim::Cup { c: ctr, r_out, h, .. } => {
                for z in [ctr[2], ctr[2] + h] {
                    let mut prev = None;
                    for i in 0..=24 {
                        let a = i as f32 / 24.0 * std::f32::consts::TAU;
                        let p = [ctr[0] + a.cos() * r_out, ctr[1] + a.sin() * r_out, z];
                        if let Some(q) = prev {
                            line3(c, cam, q, p, 0.8, MODEL, 0.30);
                        }
                        prev = Some(p);
                    }
                }
                for a in [0.0f32, 1.57, 3.14, 4.71] {
                    line3(c, cam, [ctr[0] + a.cos() * r_out, ctr[1] + a.sin() * r_out, ctr[2]], [ctr[0] + a.cos() * r_out, ctr[1] + a.sin() * r_out, ctr[2] + h], 0.8, MODEL, 0.30);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------- MESH

struct Face {
    p: [[f32; 3]; 4],
    depth: f32,
    rgb: u32,
}

fn shade_of(p: &[[f32; 3]; 4]) -> f32 {
    let e1 = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
    let e2 = [p[3][0] - p[0][0], p[3][1] - p[0][1], p[3][2] - p[0][2]];
    let mut n = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
    let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-6);
    for v in n.iter_mut() {
        *v /= l;
    }
    if n[2] < 0.0 {
        n = [-n[0], -n[1], -n[2]];
    }
    let light = [0.35f32, -0.45, 0.82];
    0.38 + 0.62 * (n[0] * light[0] + n[1] * light[1] + n[2] * light[2]).max(0.0)
}

fn smoothstep(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// Closeness stretched over the heights actually in view, so a hand's shape shows as colour.
fn tone(d: &ViewData, z: f32) -> f32 {
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for s in 0..2 {
        if !d.frame.have[s] { continue; }
        for q in d.frame.cells[s].iter().filter(|q| q.ok) {
            let k = closeness(q.p[2], d.reach);
            lo = lo.min(k);
            hi = hi.max(k);
        }
    }
    if hi < lo { return closeness(z, d.reach); }
    let span = (hi - lo).max(0.25);
    (0.08 + 0.92 * ((closeness(z, d.reach) - lo) / span)).clamp(0.0, 1.0)
}

fn mesh(c: &mut Canvas, d: &ViewData) {
    let cam = &d.cam;
    let cl = clip(d.vw);
    let mut faces: Vec<Face> = Vec::with_capacity(256);
    for s in 0..2 {
        if !d.frame.have[s] {
            continue;
        }
        let l = Layout::new(d.frame.grid[s]);
        let (nc, nr) = (l.cols(), l.rows());
        let cell = |i: usize, j: usize| -> Option<[f32; 3]> {
            let q = &d.frame.cells[s][j * nc + i];
            q.ok.then_some(q.p)
        };
        // each zone is a flat tile as wide as its field
        for k in 0..nc * nr {
            let q = &d.frame.cells[s][k];
            if !q.ok {
                continue;
            }
            let h = l.footprint_cm(q.p[2]) / 2.0 * 0.96;
            let p = [[q.p[0] - h, q.p[1] - h, q.p[2]], [q.p[0] + h, q.p[1] - h, q.p[2]], [q.p[0] + h, q.p[1] + h, q.p[2]], [q.p[0] - h, q.p[1] + h, q.p[2]]];
            let depth = cam.project(q.p).2;
            faces.push(Face { p, depth, rgb: shade(height_rgb(tone(d, q.p[2])), 0.55) });
        }
        let sub = if d.smooth { if nc * nr > 30 { 2usize } else { 3 } } else { 1 };
        for j in 0..nr.saturating_sub(1) {
            for i in 0..nc.saturating_sub(1) {
                let (Some(a), Some(b), Some(cc), Some(dd)) = (cell(i, j), cell(i + 1, j), cell(i + 1, j + 1), cell(i, j + 1)) else { continue };
                // a corner is [x, y, z]: bilinear, with the weights eased when the display is smoothed
                let at = |u: f32, v: f32| -> [f32; 3] {
                    let (u, v) = if d.smooth { (smoothstep(u), smoothstep(v)) } else { (u, v) };
                    let mut o = [0.0; 3];
                    for k in 0..3 {
                        o[k] = a[k] * (1.0 - u) * (1.0 - v) + b[k] * u * (1.0 - v) + cc[k] * u * v + dd[k] * (1.0 - u) * v;
                    }
                    // the plane of the corners, so x and y stay where the zones are
                    o[0] = a[0] * (1.0 - u) + b[0] * u;
                    o[1] = a[1] * (1.0 - v) + dd[1] * v;
                    o
                };
                for sj in 0..sub {
                    for si in 0..sub {
                        let (u0, u1) = (si as f32 / sub as f32, (si + 1) as f32 / sub as f32);
                        let (v0, v1) = (sj as f32 / sub as f32, (sj + 1) as f32 / sub as f32);
                        let p = [at(u0, v0), at(u1, v0), at(u1, v1), at(u0, v1)];
                        let zc = (p[0][2] + p[1][2] + p[2][2] + p[3][2]) / 4.0;
                        let mid = [(p[0][0] + p[2][0]) / 2.0, (p[0][1] + p[2][1]) / 2.0, zc];
                        let depth = cam.project(mid).2;
                        faces.push(Face { p, depth, rgb: shade(height_rgb(tone(d, zc)), shade_of(&p)) });
                    }
                }
            }
        }
    }
    faces.sort_by(|a, b| b.depth.partial_cmp(&a.depth).unwrap_or(std::cmp::Ordering::Equal));
    for f in faces.iter() {
        let q = [0, 1, 2, 3].map(|i| {
            let r = cam.project(f.p[i]);
            (r.0, r.1)
        });
        quad(c, q, f.rgb, 0.62, cl);
        if !d.smooth {
            for i in 0..4 {
                soft_line(c, q[i].0, q[i].1, q[(i + 1) % 4].0, q[(i + 1) % 4].1, 0.8, mix(f.rgb, 0xFFFFFF, 0.5), 0.22);
            }
        }
    }
    zone_dots(c, d, 0.9);
}

/// The real zones, as dots on top of whatever is drawn under them.
fn zone_dots(c: &mut Canvas, d: &ViewData, a: f32) {
    for s in 0..2 {
        for k in 0..d.frame.grid[s].zones() {
            let q = &d.frame.cells[s][k];
            if q.ok {
                let (x, y, _) = d.cam.project(q.p);
                c.circle_a(x, y, 2.6, INK, a);
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------- WIRE

fn wire(c: &mut Canvas, d: &ViewData) {
    let cam = &d.cam;
    for s in 0..2 {
        if !d.frame.have[s] {
            continue;
        }
        let (nc, nr) = (d.frame.grid[s].cols(), d.frame.grid[s].rows());
        let cell = |i: usize, j: usize| -> Option<[f32; 3]> {
            let q = &d.frame.cells[s][j * nc + i];
            q.ok.then_some(q.p)
        };
        let mut seg = |a: [f32; 3], b: [f32; 3]| {
            let zc = (a[2] + b[2]) / 2.0;
            let col = height_rgb(tone(d, zc));
            let (p, q) = (cam.project(a), cam.project(b));
            soft_line(c, p.0, p.1, q.0, q.1, 1.3, col, 0.55);
            soft_line(c, p.0, p.1, q.0, q.1, 3.0, col, 0.10);
        };
        for j in 0..nr {
            for i in 0..nc {
                let Some(a) = cell(i, j) else { continue };
                if i + 1 < nc {
                    if let Some(b) = cell(i + 1, j) {
                        seg(a, b);
                    }
                }
                if j + 1 < nr {
                    if let Some(b) = cell(i, j + 1) {
                        seg(a, b);
                    }
                }
            }
        }
        // a pole from the device to every zone's height
        for k in 0..nc * nr {
            let q = &d.frame.cells[s][k];
            if q.ok {
                line3(c, cam, [q.p[0], q.p[1], 0.0], q.p, 0.8, DIM, 0.16);
            }
        }
    }
    zone_dots(c, d, 0.95);
}

// ---------------------------------------------------------------------------------------------- POINTS

fn points(c: &mut Canvas, d: &ViewData) {
    let cam = &d.cam;
    for (age, pts) in d.trail.older() {
        let a = 0.28 * (1.0 - age as f32 / 6.0);
        for p in pts {
            let (x, y, _) = cam.project(*p);
            glow(c, x, y, 7.0, height_rgb(tone(d, p[2])), a);
        }
    }
    for s in 0..2 {
        if !d.frame.have[s] {
            continue;
        }
        let l = Layout::new(d.frame.grid[s]);
        let sx = if s == 0 { -BASELINE_CM / 2.0 } else { BASELINE_CM / 2.0 };
        for k in 0..l.zones() {
            let q = &d.frame.cells[s][k];
            if q.ok {
                line3(c, cam, [sx, 0.0, 0.0], q.p, 0.7, COOL, 0.13);
                let col = height_rgb(tone(d, q.p[2]));
                let (x, y, _) = cam.project(q.p);
                let r = (l.footprint_cm(q.p[2]) * cam.scale * 0.30).clamp(3.0, 14.0);
                glow(c, x, y, r * 2.8, col, 0.55);
                c.circle_a(x, y, r * 0.55, mix(col, 0xFFFFFF, 0.55), 0.95);
            } else {
                // no return: a hollow marker where the ray would be at 25 cm
                let p = zone_point(s, &l, k, 250.0);
                let (x, y, _) = cam.project(p);
                c.ring(x, y, 3.0, 1.0, 0x5A5448);
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------- HEIGHT

fn window_rects(vw: i32) -> [(i32, i32, i32); 2] {
    let sq = (((vw - 48) / 2).min(200) / 8) * 8;
    let y = PY + 104;
    [(16.max((vw / 2 - sq) / 2), y, sq), (vw / 2 + (vw / 2 - sq) / 2, y, sq)]
}

fn height_view(c: &mut Canvas, d: &ViewData) {
    for (s, (x0, y0, sq)) in window_rects(d.vw).into_iter().enumerate() {
        let name = if s == 0 { "LEFT SENSOR" } else { "RIGHT SENSOR" };
        label(c, name, x0 + sq / 2, y0 - 22, Fnt::M, if d.frame.have[s] { INK } else { DIM }, 0);
        if !d.frame.have[s] {
            c.rrect_line(x0, y0, sq, sq, 8.0, 1.0, 0x3A352C);
            label(c, "NO SENSOR", x0 + sq / 2, y0 + sq / 2 - 8, Fnt::M, DIM, 0);
            continue;
        }
        let (nc, nr) = (d.frame.grid[s].cols(), d.frame.grid[s].rows());
        let cs = sq / nc.max(nr) as i32;
        let y0 = y0 + (sq - cs * nr as i32) / 2;
        let x0 = x0 + (sq - cs * nc as i32) / 2;
        for j in 0..nr {
            for i in 0..nc {
                let (x, y) = (x0 + i as i32 * cs, y0 + j as i32 * cs);
                let q = &d.frame.cells[s][j * nc + i];
                if q.ok {
                    c.rect_a(x + 1, y + 1, cs - 2, cs - 2, band_rgb(closeness(q.p[2], d.reach), 8), 0.85);
                    label(c, &format!("{:.0}", q.d_cm), x + cs / 2, y + cs / 2 - 8, Fnt::M, 0x10100C, 0);
                } else {
                    c.rect_a(x + 1, y + 1, cs - 2, cs - 2, 0x2A2620, 0.7);
                    label(c, "--", x + cs / 2, y + cs / 2 - 8, Fnt::M, 0x6A6458, 0);
                }
            }
        }
        c.rrect_line(x0 - 2, y0 - 2, cs * nc as i32 + 4, cs * nr as i32 + 4, 6.0, 1.0, mix(0x000000, accent(), 0.5));
    }
    label(c, "CELL = DISTANCE IN CM . BRIGHT = NEAR . -- = NO RETURN", d.vw / 2, H - BAR_H - 18, Fnt::M, DIM, 0);
}

// ---------------------------------------------------------------------------------------------- CONTOUR

fn contour_view(c: &mut Canvas, d: &ViewData) {
    for (s, (x0, y0, sq)) in window_rects(d.vw).into_iter().enumerate() {
        let name = if s == 0 { "LEFT SENSOR" } else { "RIGHT SENSOR" };
        label(c, name, x0 + sq / 2, y0 - 22, Fnt::M, if d.frame.have[s] { INK } else { DIM }, 0);
        c.rrect_line(x0 - 2, y0 - 2, sq + 4, sq + 4, 6.0, 1.0, 0x3A352C);
        if !d.frame.have[s] {
            continue;
        }
        let (nc, nr) = (d.frame.grid[s].cols(), d.frame.grid[s].rows());
        // the closeness at every zone, NaN where nothing returned, eased up to a finer lattice for the lines
        const UP: usize = 6;
        let (mx, my) = ((nc - 1) * UP + 1, (nr - 1) * UP + 1);
        let mut f = vec![f32::NAN; mx * my];
        let z = |i: usize, j: usize| -> Option<f32> {
            let q = &d.frame.cells[s][j * nc + i];
            q.ok.then(|| q.p[2])
        };
        for j in 0..my {
            for i in 0..mx {
                let (gi, gj) = ((i / UP).min(nc - 2), (j / UP).min(nr - 2));
                let (u, v) = (smoothstep((i - gi * UP) as f32 / UP as f32), smoothstep((j - gj * UP) as f32 / UP as f32));
                if let (Some(a), Some(b), Some(cc), Some(dd)) = (z(gi, gj), z(gi + 1, gj), z(gi + 1, gj + 1), z(gi, gj + 1)) {
                    f[j * mx + i] = a * (1.0 - u) * (1.0 - v) + b * u * (1.0 - v) + cc * u * v + dd * (1.0 - u) * v;
                }
            }
        }
        // the lattice spans the zone centres: the first centre sits half a zone in from the edge
        let cs = sq as f32 / nc.max(nr) as f32;
        let (wx, wy) = (cs * nc as f32, cs * nr as f32);
        let (x0, y0) = (x0 as f32 + (sq as f32 - wx) / 2.0, y0 as f32 + (sq as f32 - wy) / 2.0);
        let (ox, oy, spanx, spany) = (x0 + cs / 2.0, y0 + cs / 2.0, wx - cs, wy - cs);
        let px = |g: f32| g / (mx - 1) as f32 * spanx;
        let py = |g: f32| g / (my - 1) as f32 * spany;
        // flat bands first, opaque so the lattice leaves no seams
        let (mut zlo, mut zhi) = (f32::MAX, f32::MIN);
        for v in f.iter().filter(|v| v.is_finite()) {
            zlo = zlo.min(*v);
            zhi = zhi.max(*v);
        }
        for j in 0..my - 1 {
            for i in 0..mx - 1 {
                let v = f[j * mx + i];
                if v.is_finite() {
                    let (a, b) = (ox + px(i as f32), oy + py(j as f32));
                    c.rect_a(a.floor() as i32, b.floor() as i32, (px(1.0).ceil() as i32).max(1) + 1, (py(1.0).ceil() as i32).max(1) + 1, shade(band_rgb(closeness(v, d.reach), 8), 0.34), 1.0);
                }
            }
        }
        // a line every `step` cm, chosen so that a hand shows at least four of them
        if zhi > zlo {
            let range = zhi - zlo;
            let step = [0.25f32, 0.5, 1.0, 2.0, 5.0, 10.0].iter().rev().cloned().find(|s| range / s >= 4.0).unwrap_or(0.25);
            let mut lv = (zlo / step).ceil() * step;
            while lv < zhi {
                let col = height_rgb(closeness(lv, d.reach));
                iso_lines(&f, mx, my, lv, |ax, ay, bx, by| {
                    soft_line(c, ox + px(ax), oy + py(ay), ox + px(bx), oy + py(by), 1.2, col, 0.9);
                });
                lv += step;
            }
        }
        for j in 0..nr {
            for i in 0..nc {
                let (cx, cy) = (x0 + cs * (i as f32 + 0.5), y0 + cs * (j as f32 + 0.5));
                if d.frame.cells[s][j * nc + i].ok {
                    c.circle_a(cx, cy, 2.6, INK, 0.9);
                } else {
                    c.ring(cx, cy, 3.0, 1.0, 0x5A5448);
                }
            }
        }
    }
    label(c, "LINES = EQUAL HEIGHT . DOTS = ZONES THAT RETURNED", d.vw / 2, H - BAR_H - 18, Fnt::M, DIM, 0);
}

// ---------------------------------------------------------------------------------------------- SCAN

pub const SCAN_CELL: i32 = 12;

fn scan_view(c: &mut Canvas, d: &ViewData) {
    let (mw, mh) = (SX as i32 * SCAN_CELL, SY as i32 * SCAN_CELL);
    let (x0, y0) = ((d.vw - mw) / 2, PY + 40);
    c.rect_a(x0, y0, mw, mh, 0x100E0A, 1.0);
    for j in 0..SY {
        for i in 0..SX {
            let v = d.scan.v[j][i];
            let (x, y) = (x0 + i as i32 * SCAN_CELL, y0 + j as i32 * SCAN_CELL);
            if v > 0.0 {
                c.rect_a(x, y, SCAN_CELL - 1, SCAN_CELL - 1, band_rgb(v, 8), 0.9);
            } else if (i + j) % 2 == 0 {
                c.rect_a(x + 5, y + 5, 2, 2, 0x4A443A, 0.6);
            }
        }
    }
    c.rrect_line(x0 - 2, y0 - 2, mw + 4, mh + 4, 4.0, 1.0, mix(0x000000, accent(), 0.5));
    // where the two windows are now, at the height of the hand
    let z = if d.pose.present { d.pose.z_cm } else { 25.0 };
    let g = if d.frame.have[0] { d.frame.grid[0] } else if d.frame.have[1] { d.frame.grid[1] } else { Grid::default() };
    let (half, halfy) = (z * (g.fov_x_deg() / 2.0).to_radians().tan(), z * (g.fov_y_deg() / 2.0).to_radians().tan());
    for s in 0..2 {
        let sx = if s == 0 { -BASELINE_CM / 2.0 } else { BASELINE_CM / 2.0 };
        let (ax, ay) = (x0 as f32 + (sx - half + 24.0) / SCELL * SCAN_CELL as f32, y0 as f32 + (15.0 - halfy) / SCELL * SCAN_CELL as f32);
        let (w, h) = (2.0 * half / SCELL * SCAN_CELL as f32, 2.0 * halfy / SCELL * SCAN_CELL as f32);
        c.rrect_line(ax as i32, ay as i32, w as i32, h as i32, 3.0, 1.2, mix(0x000000, COOL, 0.8));
    }
    for s in 0..2 {
        for k in 0..d.frame.grid[s].zones() {
            let q = &d.frame.cells[s][k];
            if q.ok {
                let (px, py) = ((q.p[0] + 24.0) / SCELL * SCAN_CELL as f32, (15.0 - q.p[1]) / SCELL * SCAN_CELL as f32);
                glow(c, x0 as f32 + px, y0 as f32 + py, 12.0, INK, 0.5);
            }
        }
    }
    label(c, &format!("SWEPT {:.0}%  {} ZONE READINGS", d.scan.filled() * 100.0, d.scan.hits), d.vw / 2, y0 + mh + 8, Fnt::M, DIM, 0);
    label(c, "MOVE THE OBJECT THROUGH THE WINDOWS . THE DEVICE CANNOT MOVE", d.vw / 2, y0 + mh + 26, Fnt::M, DIM, 0);
}
