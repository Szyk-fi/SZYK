//! Pixels: the frame type every camera source produces and every model reads, plus the one resampler
//! (`roi_to_tensor`) that cuts a rotated rectangle out of a frame into a model's input tensor. Everything
//! here is plain std; no model, no camera.

use std::time::Instant;

/// One captured picture, RGB, 8 bits per channel, row-major.
#[derive(Clone)]
pub struct Frame {
    pub w: usize,
    pub h: usize,
    pub rgb: Vec<u8>,
    /// Counts frames from the start of the source.
    pub seq: u64,
    /// When the picture was taken (the camera's callback time, or the moment a file frame was decoded).
    pub captured: Instant,
}

impl Frame {
    pub fn new(w: usize, h: usize, rgb: Vec<u8>) -> Frame {
        assert_eq!(rgb.len(), w * h * 3, "a frame holds w*h RGB pixels");
        Frame { w, h, rgb, seq: 0, captured: Instant::now() }
    }

    pub fn from_image(img: &image::RgbImage) -> Frame {
        Frame::new(img.width() as usize, img.height() as usize, img.as_raw().clone())
    }

    #[inline]
    pub fn px(&self, x: usize, y: usize) -> [u8; 3] {
        let i = (y * self.w + x) * 3;
        [self.rgb[i], self.rgb[i + 1], self.rgb[i + 2]]
    }

    /// Bilinear sample at continuous pixel coordinates (pixel `i` covers `i..i+1`). `None` outside the picture.
    #[inline]
    pub fn sample(&self, x: f32, y: f32) -> Option<[f32; 3]> {
        if !(x >= 0.0 && y >= 0.0 && x < self.w as f32 && y < self.h as f32) {
            return None;
        }
        let (fx, fy) = (x - 0.5, y - 0.5);
        let (x0, y0) = (fx.floor(), fy.floor());
        let (tx, ty) = (fx - x0, fy - y0);
        let cl = |v: f32, n: usize| (v.max(0.0) as usize).min(n - 1);
        let (xa, xb, ya, yb) = (cl(x0, self.w), cl(x0 + 1.0, self.w), cl(y0, self.h), cl(y0 + 1.0, self.h));
        let (p00, p10, p01, p11) = (self.px(xa, ya), self.px(xb, ya), self.px(xa, yb), self.px(xb, yb));
        let mut out = [0.0; 3];
        for c in 0..3 {
            let top = p00[c] as f32 * (1.0 - tx) + p10[c] as f32 * tx;
            let bot = p01[c] as f32 * (1.0 - tx) + p11[c] as f32 * tx;
            out[c] = top * (1.0 - ty) + bot * ty;
        }
        Some(out)
    }

    /// Box-filter downscale to `ow` x `oh` (area average), for previews and the colour/motion analysis.
    pub fn downscale(&self, ow: usize, oh: usize) -> Frame {
        let (ow, oh) = (ow.max(1), oh.max(1));
        let mut out = vec![0u8; ow * oh * 3];
        for oy in 0..oh {
            let (y0, y1) = (oy * self.h / oh, ((oy + 1) * self.h / oh).max(oy * self.h / oh + 1).min(self.h));
            for ox in 0..ow {
                let (x0, x1) = (ox * self.w / ow, ((ox + 1) * self.w / ow).max(ox * self.w / ow + 1).min(self.w));
                let mut sum = [0u32; 3];
                for y in y0..y1 {
                    for x in x0..x1 {
                        let p = self.px(x, y);
                        sum[0] += p[0] as u32;
                        sum[1] += p[1] as u32;
                        sum[2] += p[2] as u32;
                    }
                }
                let n = ((y1 - y0) * (x1 - x0)) as u32;
                let o = (oy * ow + ox) * 3;
                out[o] = (sum[0] / n) as u8;
                out[o + 1] = (sum[1] / n) as u8;
                out[o + 2] = (sum[2] / n) as u8;
            }
        }
        Frame { w: ow, h: oh, rgb: out, seq: self.seq, captured: self.captured }
    }

    /// Rec. 601 luma, 0..255, as floats.
    pub fn luma(&self) -> Vec<f32> {
        self.rgb.chunks_exact(3).map(|p| 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32).collect()
    }
}

/// A rotated rectangle in a frame: centre, size and rotation in radians (clockwise on screen, as MediaPipe does).
/// `u, v` in 0..1 run across the rectangle's own axes, so `(0.5, 0.0)` is the middle of its top edge.
#[derive(Clone, Copy, Debug, Default)]
pub struct RoiRect {
    pub cx: f32,
    pub cy: f32,
    pub w: f32,
    pub h: f32,
    pub rot: f32,
}

impl RoiRect {
    pub fn to_src(&self, u: f32, v: f32) -> (f32, f32) {
        let (x, y) = ((u - 0.5) * self.w, (v - 0.5) * self.h);
        let (s, c) = self.rot.sin_cos();
        (self.cx + x * c - y * s, self.cy + x * s + y * c)
    }

    /// The square that holds the whole frame, centred (a letterbox).
    pub fn letterbox(fw: usize, fh: usize) -> RoiRect {
        let s = fw.max(fh) as f32;
        RoiRect { cx: fw as f32 / 2.0, cy: fh as f32 / 2.0, w: s, h: s, rot: 0.0 }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Layout {
    Nhwc,
    Nchw,
}

/// How a model wants its pixels: tensor value = pixel * `scale` + `offset`; pixels outside the picture are 0.
#[derive(Clone, Copy, Debug)]
pub struct TensorSpec {
    pub w: usize,
    pub h: usize,
    pub layout: Layout,
    pub scale: f32,
    pub offset: f32,
    pub bgr: bool,
}

/// Cuts `roi` out of `f` into `spec`'s tensor, averaging a few taps per output pixel when the cut is much
/// larger than the tensor (so a 640 px frame shrunk to 192 px is not aliased).
pub fn roi_to_tensor(f: &Frame, roi: &RoiRect, spec: &TensorSpec, out: &mut Vec<f32>) {
    let (w, h) = (spec.w, spec.h);
    out.clear();
    out.resize(w * h * 3, 0.0);
    let ratio = (roi.w / w as f32).max(roi.h / h as f32);
    let n = (ratio.ceil() as usize).clamp(1, 4);
    let inv = 1.0 / (n * n) as f32;
    let order: [usize; 3] = if spec.bgr { [2, 1, 0] } else { [0, 1, 2] };
    for oy in 0..h {
        for ox in 0..w {
            let mut sum = [0.0f32; 3];
            let mut inside = 0u32;
            for sy in 0..n {
                for sx in 0..n {
                    let u = (ox as f32 + (sx as f32 + 0.5) / n as f32) / w as f32;
                    let v = (oy as f32 + (sy as f32 + 0.5) / n as f32) / h as f32;
                    let (x, y) = roi.to_src(u, v);
                    if let Some(p) = f.sample(x, y) {
                        sum[0] += p[0];
                        sum[1] += p[1];
                        sum[2] += p[2];
                        inside += 1;
                    }
                }
            }
            let frac = inside as f32 * inv;
            for c in 0..3 {
                let px = if inside == 0 { 0.0 } else { (sum[order[c]] * inv) * spec.scale + spec.offset * frac };
                let idx = match spec.layout {
                    Layout::Nhwc => (oy * w + ox) * 3 + c,
                    Layout::Nchw => c * w * h + oy * w + ox,
                };
                out[idx] = px;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_horizontal_gradient_survives_a_rotation_by_half_a_turn() {
        let (w, h) = (64, 48);
        let mut rgb = Vec::new();
        for _y in 0..h {
            for x in 0..w {
                let v = (x * 4) as u8;
                rgb.extend_from_slice(&[v, v, v]);
            }
        }
        let f = Frame::new(w, h, rgb);
        let spec = TensorSpec { w: 16, h: 12, layout: Layout::Nhwc, scale: 1.0 / 255.0, offset: 0.0, bgr: false };
        let mut a = Vec::new();
        let mut b = Vec::new();
        let r = RoiRect { cx: 32.0, cy: 24.0, w: 64.0, h: 48.0, rot: 0.0 };
        roi_to_tensor(&f, &r, &spec, &mut a);
        roi_to_tensor(&f, &RoiRect { rot: std::f32::consts::PI, ..r }, &spec, &mut b);
        assert!(a[0] < a[(16 - 1) * 3], "left is darker than right");
        assert!(b[0] > b[(16 - 1) * 3], "turned half a turn the gradient runs the other way");
        let d: f32 = a.iter().zip(b.iter().rev()).map(|(x, y)| (x - y).abs()).fold(0.0, f32::max);
        assert!(d < 0.05, "a half turn mirrors both axes: {d}");
    }

    #[test]
    fn pixels_outside_the_picture_are_zero_and_bgr_swaps_channels() {
        let f = Frame::new(2, 2, vec![255, 0, 0, 255, 0, 0, 255, 0, 0, 255, 0, 0]);
        let spec = TensorSpec { w: 4, h: 4, layout: Layout::Nchw, scale: 1.0, offset: 0.0, bgr: true };
        let mut t = Vec::new();
        roi_to_tensor(&f, &RoiRect { cx: 2.0, cy: 1.0, w: 4.0, h: 4.0, rot: 0.0 }, &spec, &mut t);
        assert_eq!(t[2 * 16 + 5], 255.0, "red lands in the last (BGR) plane");
        assert_eq!(t[0], 0.0, "the corner is outside the picture");
    }
}
