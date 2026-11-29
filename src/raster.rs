//! Anti-aliased coverage maths shared by every raster painter (the shared `Canvas`, the framebuffer shapes of the
//! Kids kit): distance-based line coverage and exact-area polygon coverage. Nothing here draws; callers blend the
//! coverage into whatever pixels they own.

/// The x range, on the row whose centre is `yc`, that can lie within `pad` of the segment (None when none does).
pub fn row_span(x0: f32, y0: f32, x1: f32, y1: f32, yc: f32, pad: f32) -> Option<(f32, f32)> {
    let (lo, hi) = (yc - pad, yc + pad);
    let dy = y1 - y0;
    let (ta, tb) = if dy.abs() < 1e-9 {
        if y0 < lo || y0 > hi {
            return None;
        }
        (0.0, 1.0)
    } else {
        let (a, b) = ((lo - y0) / dy, (hi - y0) / dy);
        let (a, b) = if a < b { (a, b) } else { (b, a) };
        (a.max(0.0), b.min(1.0))
    };
    if ta > tb {
        return None;
    }
    let (xa, xb) = (x0 + (x1 - x0) * ta, x0 + (x1 - x0) * tb);
    Some((xa.min(xb) - pad, xa.max(xb) + pad))
}

/// How much of the pixel centred on (px, py) a line `t` thick along the segment covers (0..1, by distance).
pub fn line_cover(x0: f32, y0: f32, x1: f32, y1: f32, t: f32, px: f32, py: f32) -> f32 {
    let (dx, dy) = (x1 - x0, y1 - y0);
    let l2 = (dx * dx + dy * dy).max(1e-6);
    let (qx, qy) = (px - x0, py - y0);
    let u = ((qx * dx + qy * dy) / l2).clamp(0.0, 1.0);
    let d = ((qx - u * dx).powi(2) + (qy - u * dy).powi(2)).sqrt() - t / 2.0;
    (0.5 - d).clamp(0.0, 1.0)
}

/// Sutherland-Hodgman against one side of the box 0..w x 0..h (0 left, 1 right, 2 top, 3 bottom).
fn clip_side(poly: &[(f32, f32)], side: u8, w: f32, h: f32) -> Vec<(f32, f32)> {
    let inside = |p: (f32, f32)| match side {
        0 => p.0 >= 0.0,
        1 => p.0 <= w,
        2 => p.1 >= 0.0,
        _ => p.1 <= h,
    };
    let cross = |a: (f32, f32), b: (f32, f32)| -> (f32, f32) {
        match side {
            0 => (0.0, a.1 + (b.1 - a.1) * (0.0 - a.0) / (b.0 - a.0)),
            1 => (w, a.1 + (b.1 - a.1) * (w - a.0) / (b.0 - a.0)),
            2 => (a.0 + (b.0 - a.0) * (0.0 - a.1) / (b.1 - a.1), 0.0),
            _ => (a.0 + (b.0 - a.0) * (h - a.1) / (b.1 - a.1), h),
        }
    };
    let mut out = Vec::with_capacity(poly.len() + 4);
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        match (inside(a), inside(b)) {
            (true, true) => out.push(b),
            (true, false) => out.push(cross(a, b)),
            (false, true) => {
                out.push(cross(a, b));
                out.push(b);
            }
            (false, false) => {}
        }
    }
    out
}

/// Adds one polygon edge's signed area to the accumulation buffer (exact coverage; the running sum along a row is the
/// coverage of each pixel). The edge lies inside 0..stride-2 by `rows`.
fn accumulate_edge(acc: &mut [f32], stride: usize, rows: usize, p0: (f32, f32), p1: (f32, f32)) {
    if p0.1 == p1.1 {
        return;
    }
    let (dir, p0, p1) = if p0.1 < p1.1 { (1.0f32, p0, p1) } else { (-1.0, p1, p0) };
    let xmax = (stride - 2) as f32;
    let dxdy = (p1.0 - p0.0) / (p1.1 - p0.1);
    let mut x = p0.0;
    let ystart = p0.1.max(0.0) as usize;
    for y in ystart..rows.min(p1.1.ceil().max(0.0) as usize) {
        let line = y * stride;
        let dy = ((y + 1) as f32).min(p1.1) - (y as f32).max(p0.1);
        let xnext = (x + dxdy * dy).clamp(0.0, xmax);
        x = x.clamp(0.0, xmax);
        let d = dy * dir;
        let (xl, xh) = if x < xnext { (x, xnext) } else { (xnext, x) };
        let xlf = xl.floor();
        let xli = xlf as usize;
        let xhc = xh.ceil();
        let xhi = xhc as usize;
        if xhi <= xli + 1 {
            let xmf = 0.5 * (x + xnext) - xlf;
            acc[line + xli] += d - d * xmf;
            acc[line + xli + 1] += d * xmf;
        } else {
            let s = 1.0 / (xh - xl);
            let x0f = xl - xlf;
            let a0 = 0.5 * s * (1.0 - x0f) * (1.0 - x0f);
            let x1f = xh - xhc + 1.0;
            let am = 0.5 * s * x1f * x1f;
            acc[line + xli] += d * a0;
            if xhi == xli + 2 {
                acc[line + xli + 1] += d * (1.0 - a0 - am);
            } else {
                let a1 = s * (1.5 - x0f);
                acc[line + xli + 1] += d * (a1 - a0);
                for xi in xli + 2..xhi - 1 {
                    acc[line + xi] += d * s;
                }
                let a2 = a1 + (xhi - xli - 3) as f32 * s;
                acc[line + xhi - 1] += d * (1.0 - a2 - am);
            }
            acc[line + xhi] += d * am;
        }
        x = xnext;
    }
}

/// A polygon's coverage over a box: row-major, `w` by `h` values 0..1 for the pixels from (`x`, `y`).
pub struct Cover {
    pub x: i32,
    pub y: i32,
    pub w: usize,
    pub h: usize,
    pub v: Vec<f32>,
}

/// Exact area coverage of the polygon `pts` inside `clip` (x, y, w, h); None when nothing can show. Winding does not
/// matter and edges outside the box are cut to it. Non-finite points give None.
pub fn poly_cover(pts: &[(f32, f32)], clip: (i32, i32, i32, i32)) -> Option<Cover> {
    if pts.len() < 3 || clip.2 <= 0 || clip.3 <= 0 || pts.iter().any(|p| !p.0.is_finite() || !p.1.is_finite()) {
        return None;
    }
    let (rx, ry, rw, rh) = (clip.0 as f32, clip.1 as f32, clip.2 as f32, clip.3 as f32);
    let mut poly: Vec<(f32, f32)> = pts.iter().map(|p| (p.0 - rx, p.1 - ry)).collect();
    for side in 0..4 {
        poly = clip_side(&poly, side, rw, rh);
        if poly.len() < 3 {
            return None;
        }
    }
    let (w, h) = (clip.2 as usize, clip.3 as usize);
    let stride = w + 2;
    let mut acc = vec![0.0f32; stride * h + 2];
    for i in 0..poly.len() {
        accumulate_edge(&mut acc, stride, h, poly[i], poly[(i + 1) % poly.len()]);
    }
    let mut v = vec![0.0f32; w * h];
    for row in 0..h {
        let mut run = 0.0f32;
        for col in 0..w {
            run += acc[row * stride + col];
            v[row * w + col] = run.abs().min(1.0);
        }
    }
    Some(Cover { x: clip.0, y: clip.1, w, h, v })
}

/// Signed distance to a rounded rect with half sizes (hw, hh) and corner radius r, centred on the origin.
pub fn sd_rrect(px: f32, py: f32, hw: f32, hh: f32, r: f32) -> f32 {
    let r = r.min(hw).min(hh);
    let qx = px.abs() - hw + r;
    let qy = py.abs() - hh + r;
    (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r
}
