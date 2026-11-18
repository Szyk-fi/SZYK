//! Chisel's drawing helpers: a small orbit camera, flat translucent triangles (the mesh's faces), a stepped height
//! palette and the iso-line walker. Everything is flat fills and soft light on black: no gradient fills.

use crate::apps::pedalboard::canvas::{mix, Canvas};

/// An orbit camera looking at `target`, with a little perspective.
#[derive(Clone, Copy, Debug)]
pub struct Cam {
    pub yaw: f32,
    pub pitch: f32,
    /// Pixels per cm at the target.
    pub scale: f32,
    pub ox: f32,
    pub oy: f32,
    pub target: [f32; 3],
}

const EYE_CM: f32 = 150.0;

impl Cam {
    /// (screen x, screen y, depth in cm: larger is farther from the eye).
    pub fn project(&self, p: [f32; 3]) -> (f32, f32, f32) {
        let (x, y, z) = (p[0] - self.target[0], p[1] - self.target[1], p[2] - self.target[2]);
        let (sy, cy) = self.yaw.sin_cos();
        let (x1, y1) = (x * cy - y * sy, x * sy + y * cy);
        let (sp, cp) = self.pitch.sin_cos();
        let up = y1 * sp + z * cp;
        let depth = y1 * cp - z * sp;
        let f = EYE_CM / (EYE_CM + depth).max(30.0);
        (self.ox + self.scale * x1 * f, self.oy - self.scale * up * f, depth)
    }
}

#[inline]
fn edge(a: (f32, f32), b: (f32, f32), p: (f32, f32)) -> f32 {
    (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0)
}

/// A flat triangle with one translucent colour. `clip` is the rectangle (x, y, w, h) nothing is drawn outside of.
pub fn tri(c: &mut Canvas, a: (f32, f32), b: (f32, f32), d: (f32, f32), rgb: u32, alpha: f32, clip: (i32, i32, i32, i32)) {
    if !(a.0.is_finite() && a.1.is_finite() && b.0.is_finite() && b.1.is_finite() && d.0.is_finite() && d.1.is_finite()) {
        return;
    }
    let area = edge(a, b, d);
    if area.abs() < 0.01 {
        return;
    }
    let x0 = (a.0.min(b.0).min(d.0).floor() as i32).max(clip.0);
    let x1 = (a.0.max(b.0).max(d.0).ceil() as i32).min(clip.0 + clip.2 - 1);
    let y0 = (a.1.min(b.1).min(d.1).floor() as i32).max(clip.1);
    let y1 = (a.1.max(b.1).max(d.1).ceil() as i32).min(clip.1 + clip.3 - 1);
    let s = area.signum();
    for y in y0..=y1 {
        for x in x0..=x1 {
            let p = (x as f32 + 0.5, y as f32 + 0.5);
            if edge(a, b, p) * s >= -0.5 && edge(b, d, p) * s >= -0.5 && edge(d, a, p) * s >= -0.5 {
                c.put(x, y, rgb, alpha);
            }
        }
    }
}

/// A quad as two triangles.
pub fn quad(c: &mut Canvas, p: [(f32, f32); 4], rgb: u32, alpha: f32, clip: (i32, i32, i32, i32)) {
    tri(c, p[0], p[1], p[2], rgb, alpha, clip);
    tri(c, p[0], p[2], p[3], rgb, alpha, clip);
}

/// The height palette: 0 is the far end of the playing window, 1 the nearest. Stops are flat colours that are mixed only
/// between neighbours so a face is one colour.
pub fn height_rgb(t: f32) -> u32 {
    const STOPS: [u32; 6] = [0x3A3FB8, 0x1F8FD0, 0x22D3B0, 0x9BE15D, 0xF5C84C, 0xFF6F5E];
    let t = if t.is_finite() { t.clamp(0.0, 1.0) } else { 0.0 } * 5.0;
    let i = (t.floor() as usize).min(4);
    mix(STOPS[i], STOPS[i + 1], t - i as f32)
}

/// The same palette in `steps` flat bands (the height map's cells).
pub fn band_rgb(t: f32, steps: usize) -> u32 {
    let s = steps.max(2) as f32;
    height_rgb(((t.clamp(0.0, 1.0) * s).floor().min(s - 1.0)) / (s - 1.0))
}

/// Scales a colour (0xRRGGBB) towards black by `k`.
pub fn shade(rgb: u32, k: f32) -> u32 {
    mix(0x000000, rgb, k.clamp(0.0, 1.0))
}

/// Line segments of the iso-line `level` through a grid of `w` x `h` samples (row-major `v`, NaN = no data), by marching
/// squares. Calls `seg(x0, y0, x1, y1)` in grid coordinates for each piece.
pub fn iso_lines(v: &[f32], w: usize, h: usize, level: f32, mut seg: impl FnMut(f32, f32, f32, f32)) {
    if w < 2 || h < 2 || v.len() < w * h {
        return;
    }
    for y in 0..h - 1 {
        for x in 0..w - 1 {
            let c = [v[y * w + x], v[y * w + x + 1], v[(y + 1) * w + x + 1], v[(y + 1) * w + x]];
            if c.iter().any(|q| !q.is_finite()) {
                continue;
            }
            // edge crossings: top, right, bottom, left
            let at = |a: f32, b: f32| if (b - a).abs() < 1e-6 { 0.5 } else { ((level - a) / (b - a)).clamp(0.0, 1.0) };
            let (fx, fy) = (x as f32, y as f32);
            let e = [(fx + at(c[0], c[1]), fy), (fx + 1.0, fy + at(c[1], c[2])), (fx + at(c[3], c[2]), fy + 1.0), (fx, fy + at(c[0], c[3]))];
            let case = (c[0] > level) as u8 | ((c[1] > level) as u8) << 1 | ((c[2] > level) as u8) << 2 | ((c[3] > level) as u8) << 3;
            let mut line = |a: usize, b: usize| seg(e[a].0, e[a].1, e[b].0, e[b].1);
            match case {
                1 | 14 => line(3, 0),
                2 | 13 => line(0, 1),
                3 | 12 => line(3, 1),
                4 | 11 => line(1, 2),
                6 | 9 => line(0, 2),
                7 | 8 => line(3, 2),
                5 => {
                    line(3, 0);
                    line(1, 2);
                }
                10 => {
                    line(0, 1);
                    line(3, 2);
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_camera_puts_the_target_at_the_screen_centre_and_up_is_up() {
        let cam = Cam { yaw: 0.4, pitch: 1.0, scale: 6.0, ox: 300.0, oy: 200.0, target: [0.0, 0.0, 25.0] };
        let (x, y, _) = cam.project([0.0, 0.0, 25.0]);
        assert!((x - 300.0).abs() < 1e-3 && (y - 200.0).abs() < 1e-3);
        let (_, y2, _) = cam.project([0.0, 0.0, 35.0]);
        assert!(y2 < y, "higher is up the screen");
    }

    #[test]
    fn a_triangle_paints_inside_its_clip_only() {
        let mut c = Canvas::new(40, 40);
        c.fill(0);
        tri(&mut c, (2.0, 2.0), (38.0, 2.0), (2.0, 38.0), 0xFFFFFF, 1.0, (0, 0, 20, 20));
        assert!(c.get(5, 5) == 0xFFFFFF);
        assert!(c.get(30, 5) == 0, "outside the clip");
        assert!(c.get(30, 30) == 0, "outside the triangle");
    }

    #[test]
    fn the_height_palette_is_bounded_and_bands_are_flat() {
        assert_ne!(height_rgb(0.0), height_rgb(1.0));
        let _ = height_rgb(f32::NAN);
        assert_eq!(band_rgb(0.30, 6), band_rgb(0.32, 6));
    }

    #[test]
    fn iso_lines_cross_a_ramp_once_per_row() {
        let (w, h) = (6, 4);
        let v: Vec<f32> = (0..w * h).map(|i| (i % w) as f32).collect();
        let mut n = 0;
        let mut xs = Vec::new();
        iso_lines(&v, w, h, 2.5, |a, _, b, _| {
            n += 1;
            xs.push((a + b) / 2.0);
        });
        assert_eq!(n, h - 1);
        assert!(xs.iter().all(|x| (x - 2.5).abs() < 1e-3), "{xs:?}");
    }
}
