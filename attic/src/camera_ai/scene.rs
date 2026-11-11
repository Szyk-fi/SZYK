//! Colour and motion from the pixels alone (no network): the dominant colour and brightness of the picture,
//! motion energy from frame differences, and optical flow by coarse-to-fine Lucas-Kanade on an 80x60 luma image.

use super::frame::Frame;

pub const FW: usize = 80;
pub const FH: usize = 60;
pub const GRID_X: usize = 8;
pub const GRID_Y: usize = 6;

#[derive(Clone, Copy, Debug, Default)]
pub struct ColorOut {
    /// Most common colour (4 bits per channel histogram, averaged inside the winning bin), 0..1.
    pub dominant: [f32; 3],
    /// Hue 0..1, saturation 0..1, value 0..1 of that colour.
    pub hsv: [f32; 3],
    /// Mean luma 0..1.
    pub brightness: f32,
    /// Standard deviation of luma, 0..1 (about 0.5 for a half-black half-white picture).
    pub contrast: f32,
}

pub fn rgb_to_hsv(r: f32, g: f32, b: f32) -> [f32; 3] {
    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
    let d = mx - mn;
    let h = if d < 1e-6 {
        0.0
    } else if mx == r {
        ((g - b) / d).rem_euclid(6.0) / 6.0
    } else if mx == g {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };
    [h, if mx <= 0.0 { 0.0 } else { d / mx }, mx]
}

pub fn color(f: &Frame) -> ColorOut {
    let s = if f.w > FW * 2 { f.downscale(FW, FH) } else { f.clone() };
    let mut count = vec![0u32; 4096];
    let mut sum = vec![[0u32; 3]; 4096];
    let (mut lsum, mut lsq) = (0.0f64, 0.0f64);
    for p in s.rgb.chunks_exact(3) {
        let bin = ((p[0] >> 4) as usize) << 8 | ((p[1] >> 4) as usize) << 4 | (p[2] >> 4) as usize;
        count[bin] += 1;
        for c in 0..3 {
            sum[bin][c] += p[c] as u32;
        }
        let l = (0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32) as f64 / 255.0;
        lsum += l;
        lsq += l * l;
    }
    let n = (s.rgb.len() / 3).max(1) as f64;
    // The dominant colour is the most common one weighted towards colourful and lit bins, so a dark backdrop or a
    // white wall does not hide the subject (a picture that is all dark or all white still answers dark or white).
    let score = |i: usize| -> f32 {
        let c = count[i] as f32;
        if c == 0.0 {
            return 0.0;
        }
        let m = [sum[i][0] as f32 / c / 255.0, sum[i][1] as f32 / c / 255.0, sum[i][2] as f32 / c / 255.0];
        let hsv = rgb_to_hsv(m[0], m[1], m[2]);
        let lit = ((hsv[2] - 0.12) / 0.23).clamp(0.05, 1.0);
        c * (0.3 + hsv[1]) * lit
    };
    let best = (0..4096).max_by(|&a, &b| score(a).total_cmp(&score(b))).unwrap_or(0);
    let c = count[best].max(1) as f32;
    let dom = [sum[best][0] as f32 / c / 255.0, sum[best][1] as f32 / c / 255.0, sum[best][2] as f32 / c / 255.0];
    let mean = lsum / n;
    ColorOut { dominant: dom, hsv: rgb_to_hsv(dom[0], dom[1], dom[2]), brightness: mean as f32, contrast: ((lsq / n - mean * mean).max(0.0)).sqrt() as f32 }
}

#[derive(Clone, Debug, Default)]
pub struct MotionOut {
    /// 0..1: how much of the picture changed since the last frame (noise floor removed).
    pub energy: f32,
    /// Mean optical flow, picture widths per second (+x right, +y down), over the textured blocks.
    pub flow: [f32; 2],
    /// Length of `flow`.
    pub mag: f32,
    /// Flow per block (picture widths per second), row-major `GRID_X` x `GRID_Y`, for the overlay.
    pub grid: Vec<[f32; 2]>,
    /// False on the first frame, when there is nothing to compare.
    pub valid: bool,
}

struct Level {
    w: usize,
    h: usize,
    px: Vec<f32>,
}

impl Level {
    fn at(&self, x: isize, y: isize) -> f32 {
        self.px[(y.clamp(0, self.h as isize - 1) as usize) * self.w + x.clamp(0, self.w as isize - 1) as usize]
    }
    fn sample(&self, x: f32, y: f32) -> f32 {
        let (x0, y0) = (x.floor(), y.floor());
        let (tx, ty) = (x - x0, y - y0);
        let (xi, yi) = (x0 as isize, y0 as isize);
        let a = self.at(xi, yi) * (1.0 - tx) + self.at(xi + 1, yi) * tx;
        let b = self.at(xi, yi + 1) * (1.0 - tx) + self.at(xi + 1, yi + 1) * tx;
        a * (1.0 - ty) + b * ty
    }
    fn half(&self) -> Level {
        let (w, h) = (self.w / 2, self.h / 2);
        let mut px = vec![0.0; w * h];
        for y in 0..h {
            for x in 0..w {
                let (sx, sy) = ((x * 2) as isize, (y * 2) as isize);
                px[y * w + x] = (self.at(sx, sy) + self.at(sx + 1, sy) + self.at(sx, sy + 1) + self.at(sx + 1, sy + 1)) / 4.0;
            }
        }
        Level { w, h, px }
    }
}

fn pyramid(luma: Vec<f32>) -> [Level; 2] {
    let l0 = Level { w: FW, h: FH, px: luma };
    let l1 = l0.half();
    [l0, l1]
}

pub struct MotionAnalyzer {
    prev: Option<([Level; 2], f64)>,
}

impl Default for MotionAnalyzer {
    fn default() -> Self {
        MotionAnalyzer { prev: None }
    }
}

impl MotionAnalyzer {
    pub fn reset(&mut self) {
        self.prev = None;
    }

    /// `t` is the frame's time in seconds (any origin).
    pub fn update(&mut self, f: &Frame, t: f64) -> MotionOut {
        let small = if f.w == FW && f.h == FH { f.clone() } else { f.downscale(FW, FH) };
        let cur = pyramid(small.luma());
        let out = match &self.prev {
            None => MotionOut { grid: vec![[0.0; 2]; GRID_X * GRID_Y], ..Default::default() },
            Some((prev, pt)) => {
                let dt = ((t - pt) as f32).max(1e-3);
                let diff: f32 = cur[0].px.iter().zip(prev[0].px.iter()).map(|(a, b)| (a - b).abs()).sum::<f32>() / (FW * FH) as f32 / 255.0;
                let energy = ((diff - 0.004) * 12.0).clamp(0.0, 1.0);
                let mut flow = vec![[0.0f32; 2]; GRID_X * GRID_Y];
                let mut weight = vec![0.0f32; GRID_X * GRID_Y];
                for lvl in (0..2).rev() {
                    let (cl, pl) = (&cur[lvl], &prev[lvl]);
                    let (bw, bh) = (cl.w / GRID_X, cl.h / GRID_Y);
                    for by in 0..GRID_Y {
                        for bx in 0..GRID_X {
                            let k = by * GRID_X + bx;
                            let mut uv = if lvl == 1 { [0.0, 0.0] } else { [flow[k][0] * 2.0, flow[k][1] * 2.0] };
                            for _ in 0..3 {
                                let (mut a, mut b, mut c, mut e, mut g) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
                                for y in by * bh..(by + 1) * bh {
                                    for x in bx * bw..(bx + 1) * bw {
                                        let (xi, yi) = (x as isize, y as isize);
                                        let ix = (cl.at(xi + 1, yi) - cl.at(xi - 1, yi)) / 2.0;
                                        let iy = (cl.at(xi, yi + 1) - cl.at(xi, yi - 1)) / 2.0;
                                        let it = cl.at(xi, yi) - pl.sample(x as f32 + uv[0], y as f32 + uv[1]);
                                        a += ix * ix;
                                        b += ix * iy;
                                        c += iy * iy;
                                        e += ix * it;
                                        g += iy * it;
                                    }
                                }
                                let det = a * c - b * b;
                                let tr = a + c;
                                // Not enough texture in this block to say anything.
                                if tr < 40.0 || det < 1e-4 * tr * tr {
                                    break;
                                }
                                let (du, dv) = ((c * e - b * g) / det, (a * g - b * e) / det);
                                let lim = bw as f32;
                                uv[0] = (uv[0] + du).clamp(-lim, lim);
                                uv[1] = (uv[1] + dv).clamp(-lim, lim);
                                if du.abs() + dv.abs() < 0.01 {
                                    break;
                                }
                            }
                            flow[k] = uv;
                            if lvl == 0 {
                                weight[k] = 0.0;
                            }
                        }
                    }
                }
                // Level-0 flow is in 80-px-wide units per frame; weight blocks by their texture.
                let (bw, bh) = (FW / GRID_X, FH / GRID_Y);
                let mut tex = vec![0.0f32; GRID_X * GRID_Y];
                for by in 0..GRID_Y {
                    for bx in 0..GRID_X {
                        let mut s = 0.0;
                        for y in by * bh..(by + 1) * bh {
                            for x in bx * bw..(bx + 1) * bw {
                                let (xi, yi) = (x as isize, y as isize);
                                let ix = (cur[0].at(xi + 1, yi) - cur[0].at(xi - 1, yi)) / 2.0;
                                let iy = (cur[0].at(xi, yi + 1) - cur[0].at(xi, yi - 1)) / 2.0;
                                s += ix * ix + iy * iy;
                            }
                        }
                        tex[by * GRID_X + bx] = s;
                        weight[by * GRID_X + bx] = if s > 40.0 { s } else { 0.0 };
                    }
                }
                let wsum: f32 = weight.iter().sum();
                let (mut mx, mut my) = (0.0, 0.0);
                if wsum > 0.0 {
                    for k in 0..flow.len() {
                        mx += flow[k][0] * weight[k] / wsum;
                        my += flow[k][1] * weight[k] / wsum;
                    }
                }
                // The solver finds where each pixel came from (prev sampled at x+u), so the motion is minus that.
                let to_s = |v: f32| -v / FW as f32 / dt;
                let flow_s = [to_s(mx), to_s(my)];
                let grid = flow.iter().enumerate().map(|(k, v)| if weight[k] > 0.0 { [to_s(v[0]), to_s(v[1])] } else { [0.0, 0.0] }).collect();
                MotionOut { energy, flow: flow_s, mag: (flow_s[0] * flow_s[0] + flow_s[1] * flow_s[1]).sqrt(), grid, valid: true }
            }
        };
        self.prev = Some((cur, t));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A real photograph, shifted by a known number of pixels: the flow must find the shift.
    fn photo() -> Frame {
        let img = image::open(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/camera/samples/crew_challenger_7.jpg")).unwrap().to_rgb8();
        Frame::from_image(&img)
    }

    fn shifted(f: &Frame, dx: isize, dy: isize) -> Frame {
        let mut rgb = vec![0u8; f.rgb.len()];
        for y in 0..f.h {
            for x in 0..f.w {
                let (sx, sy) = ((x as isize - dx).clamp(0, f.w as isize - 1) as usize, (y as isize - dy).clamp(0, f.h as isize - 1) as usize);
                let p = f.px(sx, sy);
                let o = (y * f.w + x) * 3;
                rgb[o..o + 3].copy_from_slice(&p);
            }
        }
        Frame::new(f.w, f.h, rgb)
    }

    #[test]
    fn flow_recovers_a_known_shift_of_a_real_photo() {
        let a = photo();
        let w = a.w as f32;
        for (dx, dy) in [(8isize, 0isize), (-16, 0), (0, 12), (30, -10)] {
            let b = shifted(&a, dx, dy);
            let mut m = MotionAnalyzer::default();
            m.update(&a, 0.0);
            let o = m.update(&b, 0.5);
            let (ex, ey) = (dx as f32 / w / 0.5, dy as f32 / w / 0.5);
            let tol = 0.2 * ex.abs().max(ey.abs()) + 0.01;
            assert!(o.valid && (o.flow[0] - ex).abs() < tol && (o.flow[1] - ey).abs() < tol, "shift ({dx},{dy}): expected ({ex:.3},{ey:.3}) widths/s, got {:?}", o.flow);
        }
    }

    #[test]
    fn a_very_fast_move_is_still_the_right_way_but_underestimated() {
        // About 6% of the picture width in one step is beyond what two pyramid levels can follow exactly.
        let a = photo();
        let b = shifted(&a, 60, 0);
        let mut m = MotionAnalyzer::default();
        m.update(&a, 0.0);
        let o = m.update(&b, 0.5);
        let expected = 60.0 / a.w as f32 / 0.5;
        assert!(o.flow[0] > 0.5 * expected && o.flow[0] < 1.2 * expected, "{:?} vs {expected}", o.flow);
    }

    #[test]
    fn identical_frames_have_no_energy_and_a_big_change_has_a_lot() {
        let a = photo();
        let mut m = MotionAnalyzer::default();
        assert!(!m.update(&a, 0.0).valid, "the first frame has nothing to compare to");
        let o = m.update(&a, 0.1);
        assert!(o.valid && o.energy < 0.01 && o.mag < 0.01, "{o:?}");
        let b = shifted(&a, 40, 0);
        assert!(m.update(&b, 0.2).energy > 0.2);
    }

    #[test]
    fn dominant_colour_of_a_red_picture_and_brightness_of_black_and_white() {
        let red = Frame::new(80, 60, [200u8, 20, 20].iter().cycle().take(80 * 60 * 3).cloned().collect());
        let c = color(&red);
        assert!(c.dominant[0] > 0.75 && c.dominant[1] < 0.15, "{c:?}");
        assert!(c.hsv[0] < 0.02 || c.hsv[0] > 0.98, "red hue {c:?}");
        let mut half = vec![0u8; 80 * 60 * 3];
        for y in 0..60 {
            for x in 40..80 {
                half[(y * 80 + x) * 3..(y * 80 + x) * 3 + 3].copy_from_slice(&[255, 255, 255]);
            }
        }
        let c = color(&Frame::new(80, 60, half));
        assert!((c.brightness - 0.5).abs() < 0.02 && (c.contrast - 0.5).abs() < 0.02, "{c:?}");
    }
}
