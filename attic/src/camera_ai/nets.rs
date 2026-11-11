//! The five networks, run by `tract` (pure Rust, MIT/Apache-2.0, no C++ runtime, builds for aarch64 Linux),
//! with the pre- and post-processing each one needs. The weights are embedded from `assets/camera/models/`;
//! nothing is fetched at run time. Licences and provenance: docs/CAMERA_AI.md.
//!
//! * `PalmNet`   MediaPipe palm detector (Apache-2.0, via opencv_zoo), 192x192, SSD anchors.
//! * `HandNet`   MediaPipe hand landmarks (Apache-2.0, via opencv_zoo): 21 points, 224x224 crop of a rotated box.
//! * `YuNet`     YuNet face detector (MIT, libfacedetection): boxes and 5 points, 640x640.
//! * `FaceMesh`  MediaPipe face landmarks (Apache-2.0, converted from the face_landmarker bundle's TFLite to ONNX
//!               with tf2onnx; outputs match the TFLite model to 7e-4): 478 3-D points, 256x256 crop.
//! * `PersonNet` MediaPipe person (pose) detector (Apache-2.0, via opencv_zoo), 224x224, SSD anchors.

use super::frame::{roi_to_tensor, Frame, Layout, RoiRect, TensorSpec};
use tract_onnx::prelude::*;

type RunFn = Box<dyn Fn(&[f32]) -> TractResult<Vec<(Vec<usize>, Vec<f32>)>> + Send + Sync>;

/// A loaded network: a function from one input tensor to all output tensors (shape and data).
pub struct Net {
    run: RunFn,
    pub out_names: Vec<String>,
}

impl Net {
    pub fn load(bytes: &[u8], input_shape: &[usize]) -> TractResult<Net> {
        let mut rd = bytes;
        let model = tract_onnx::onnx().model_for_read(&mut rd)?;
        let out_names: Vec<String> = model.output_outlets()?.iter().map(|o| model.node(o.node).name.clone()).collect();
        let shape: Vec<usize> = input_shape.to_vec();
        let plan = model.with_input_fact(0, f32::fact(shape.clone()).into())?.into_optimized()?.into_runnable()?;
        let run: RunFn = Box::new(move |data: &[f32]| {
            let t = Tensor::from_shape(&shape, data)?;
            let out = plan.run(tvec!(t.into()))?;
            out.iter().map(|o| Ok((o.shape().to_vec(), o.to_plain_array_view::<f32>()?.iter().cloned().collect::<Vec<f32>>()))).collect()
        });
        Ok(Net { run, out_names })
    }
    pub fn run(&self, data: &[f32]) -> TractResult<Vec<(Vec<usize>, Vec<f32>)>> {
        (self.run)(data)
    }
}

/// An axis-aligned box and a score, in whatever pixel space the caller works in.
#[derive(Clone, Copy, Debug)]
pub struct Det {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub score: f32,
}

impl Det {
    pub fn w(&self) -> f32 {
        self.x1 - self.x0
    }
    pub fn h(&self) -> f32 {
        self.y1 - self.y0
    }
    pub fn iou(&self, o: &Det) -> f32 {
        let (ix, iy) = ((self.x1.min(o.x1) - self.x0.max(o.x0)).max(0.0), (self.y1.min(o.y1) - self.y0.max(o.y0)).max(0.0));
        let inter = ix * iy;
        let u = self.w() * self.h() + o.w() * o.h() - inter;
        if u <= 0.0 { 0.0 } else { inter / u }
    }
}

/// Greedy non-maximum suppression; returns the kept indices, best score first.
pub fn nms(dets: &[Det], thr: f32) -> Vec<usize> {
    let mut order: Vec<usize> = (0..dets.len()).collect();
    order.sort_by(|&a, &b| dets[b].score.partial_cmp(&dets[a].score).unwrap_or(std::cmp::Ordering::Equal));
    let mut keep: Vec<usize> = Vec::new();
    for i in order {
        if keep.iter().all(|&k| dets[k].iou(&dets[i]) <= thr) {
            keep.push(i);
        }
    }
    keep
}

fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x.clamp(-100.0, 100.0)).exp())
}

/// MediaPipe's SSD anchors: cell centres only (anchor size is fixed at 1), `per_cell` anchors per cell for
/// each stride group. Checked against the 2016 and 2254 hard-coded anchors in opencv_zoo to 3e-8.
pub fn ssd_anchors(size: usize, groups: &[(usize, usize)]) -> Vec<[f32; 2]> {
    let mut out = Vec::new();
    for &(stride, per_cell) in groups {
        let g = size / stride;
        for y in 0..g {
            for x in 0..g {
                for _ in 0..per_cell {
                    out.push([(x as f32 + 0.5) / g as f32, (y as f32 + 0.5) / g as f32]);
                }
            }
        }
    }
    out
}

/// What a letterboxed SSD detector (palm or person) returns: a box and keypoints, in the frame's pixels.
#[derive(Clone, Debug)]
pub struct SsdHit {
    pub det: Det,
    pub kps: Vec<[f32; 2]>,
}

fn ssd_decode(raw: &[f32], stride: usize, scores: &[f32], anchors: &[[f32; 2]], size: f32, nkp: usize, thr: f32, roi: &RoiRect) -> Vec<SsdHit> {
    let mut cand: Vec<(Det, usize)> = Vec::new();
    for (i, a) in anchors.iter().enumerate() {
        let s = sigmoid(scores[i]);
        if s < thr {
            continue;
        }
        let r = &raw[i * stride..(i + 1) * stride];
        let (cx, cy, w, h) = (r[0] / size + a[0], r[1] / size + a[1], r[2] / size, r[3] / size);
        let (x0, y0) = roi.to_src(cx - w / 2.0, cy - h / 2.0);
        let (x1, y1) = roi.to_src(cx + w / 2.0, cy + h / 2.0);
        cand.push((Det { x0, y0, x1, y1, score: s }, i));
    }
    let dets: Vec<Det> = cand.iter().map(|c| c.0).collect();
    nms(&dets, 0.3)
        .into_iter()
        .map(|k| {
            let (det, i) = cand[k];
            let r = &raw[i * stride..(i + 1) * stride];
            let a = anchors[i];
            let kps = (0..nkp).map(|j| roi.to_src(r[4 + 2 * j] / size + a[0], r[5 + 2 * j] / size + a[1])).map(|(x, y)| [x, y]).collect();
            SsdHit { det, kps }
        })
        .collect()
}

fn pick<'a>(outs: &'a [(Vec<usize>, Vec<f32>)], last_dim: usize) -> Option<&'a Vec<f32>> {
    outs.iter().find(|o| o.0.last() == Some(&last_dim)).map(|o| &o.1)
}

pub struct PalmNet {
    net: Net,
    anchors: Vec<[f32; 2]>,
    pub threshold: f32,
}

impl PalmNet {
    pub fn new() -> TractResult<PalmNet> {
        let bytes = include_bytes!("../../assets/camera/models/palm_detection_mediapipe_2023feb.onnx");
        Ok(PalmNet { net: Net::load(bytes, &[1, 192, 192, 3])?, anchors: ssd_anchors(192, &[(8, 2), (16, 6)]), threshold: 0.5 })
    }

    /// Palms in the whole frame. Keypoints: 0 wrist, 1 index base, 2 middle base, 3 ring base, 4 little base,
    /// 5 thumb base, 6 thumb knuckle.
    pub fn detect(&self, f: &Frame, buf: &mut Vec<f32>) -> TractResult<Vec<SsdHit>> {
        let roi = RoiRect::letterbox(f.w, f.h);
        roi_to_tensor(f, &roi, &TensorSpec { w: 192, h: 192, layout: Layout::Nhwc, scale: 1.0 / 255.0, offset: 0.0, bgr: false }, buf);
        let outs = self.net.run(buf)?;
        let (Some(boxes), Some(scores)) = (pick(&outs, 18), pick(&outs, 1)) else { return Ok(Vec::new()) };
        Ok(ssd_decode(boxes, 18, scores, &self.anchors, 192.0, 7, self.threshold, &roi))
    }
}

pub struct PersonNet {
    net: Net,
    anchors: Vec<[f32; 2]>,
    pub threshold: f32,
}

impl PersonNet {
    pub fn new() -> TractResult<PersonNet> {
        let bytes = include_bytes!("../../assets/camera/models/person_detection_mediapipe_2023mar.onnx");
        Ok(PersonNet { net: Net::load(bytes, &[1, 3, 224, 224])?, anchors: ssd_anchors(224, &[(8, 2), (16, 2), (32, 6)]), threshold: 0.5 })
    }

    /// Persons in the whole frame: the detector's head box, and 4 body points (hip centre, body scale point,
    /// shoulder centre, upper-body point).
    pub fn detect(&self, f: &Frame, buf: &mut Vec<f32>) -> TractResult<Vec<SsdHit>> {
        let roi = RoiRect::letterbox(f.w, f.h);
        roi_to_tensor(f, &roi, &TensorSpec { w: 224, h: 224, layout: Layout::Nchw, scale: 2.0 / 255.0, offset: -1.0, bgr: false }, buf);
        let outs = self.net.run(buf)?;
        let (Some(boxes), Some(scores)) = (pick(&outs, 12), pick(&outs, 1)) else { return Ok(Vec::new()) };
        Ok(ssd_decode(boxes, 12, scores, &self.anchors, 224.0, 4, self.threshold, &roi))
    }
}

/// 21 hand points in the frame's pixels (z in the same units, relative to the wrist) and the net's confidence.
#[derive(Clone, Debug)]
pub struct HandPose {
    pub pts: [[f32; 3]; 21],
    pub conf: f32,
}

pub struct HandNet {
    net: Net,
}

impl HandNet {
    pub fn new() -> TractResult<HandNet> {
        let bytes = include_bytes!("../../assets/camera/models/handpose_estimation_mediapipe_2023feb.onnx");
        Ok(HandNet { net: Net::load(bytes, &[1, 224, 224, 3])? })
    }

    pub fn run(&self, f: &Frame, roi: &RoiRect, buf: &mut Vec<f32>) -> TractResult<Option<HandPose>> {
        roi_to_tensor(f, roi, &TensorSpec { w: 224, h: 224, layout: Layout::Nhwc, scale: 1.0 / 255.0, offset: 0.0, bgr: false }, buf);
        let outs = self.net.run(buf)?;
        // Output order: screen landmarks [1,63], hand flag [1,1], handedness [1,1], world landmarks [1,63].
        let (Some(lm), Some(conf)) = (outs.first().map(|o| &o.1), outs.get(1).and_then(|o| o.1.first())) else { return Ok(None) };
        if lm.len() < 63 {
            return Ok(None);
        }
        let mut pts = [[0.0f32; 3]; 21];
        for (i, p) in pts.iter_mut().enumerate() {
            let (x, y) = roi.to_src(lm[i * 3] / 224.0, lm[i * 3 + 1] / 224.0);
            *p = [x, y, lm[i * 3 + 2] / 224.0 * roi.w];
        }
        Ok(Some(HandPose { pts, conf: *conf }))
    }
}

/// A detected face: box and the five points (right eye, left eye, nose tip, right and left mouth corner as the
/// detector names them, so "right" is on the image's left).
#[derive(Clone, Debug)]
pub struct FaceHit {
    pub det: Det,
    pub kps: [[f32; 2]; 5],
}

pub struct YuNet {
    net: Net,
    order: Vec<usize>,
    pub threshold: f32,
}

const YU: usize = 640;

impl YuNet {
    pub fn new() -> TractResult<YuNet> {
        let bytes = include_bytes!("../../assets/camera/models/face_detection_yunet_2023mar.onnx");
        let net = Net::load(bytes, &[1, 3, YU, YU])?;
        // The ONNX node names do not carry the output names, so the order is positional and then checked by
        // shape: cls_8 cls_16 cls_32 obj_8 obj_16 obj_32 bbox_8 bbox_16 bbox_32 kps_8 kps_16 kps_32 (the score is
        // sqrt(cls * obj), symmetric in the first two groups).
        let order: Vec<usize> = (0..12).collect();
        if net.out_names.len() != 12 {
            return Err(TractError::msg(format!("YuNet has {} outputs, expected 12", net.out_names.len())));
        }
        Ok(YuNet { net, order, threshold: 0.7 })
    }

    /// Faces anywhere in the frame (the frame is letterboxed into 640x640 at the top-left without scaling it
    /// up: YuNet was trained on faces 10..300 px across).
    pub fn detect(&self, f: &Frame, buf: &mut Vec<f32>) -> TractResult<Vec<FaceHit>> {
        let s = (YU as f32 / f.w.max(f.h) as f32).min(1.0);
        let roi = RoiRect { cx: YU as f32 / (2.0 * s), cy: YU as f32 / (2.0 * s), w: YU as f32 / s, h: YU as f32 / s, rot: 0.0 };
        roi_to_tensor(f, &roi, &TensorSpec { w: YU, h: YU, layout: Layout::Nchw, scale: 1.0, offset: 0.0, bgr: true }, buf);
        let outs = self.net.run(buf)?;
        let want_last = [1, 1, 1, 1, 1, 1, 4, 4, 4, 10, 10, 10];
        if outs.len() != 12 || outs.iter().zip(want_last).any(|(o, l)| o.0.last() != Some(&l)) {
            return Err(TractError::msg("YuNet outputs are not in the expected order"));
        }
        let mut cand: Vec<(Det, [[f32; 2]; 5])> = Vec::new();
        for (k, stride) in [8usize, 16, 32].iter().enumerate() {
            let (cls, obj, bbox, kps) = (&outs[self.order[k]].1, &outs[self.order[3 + k]].1, &outs[self.order[6 + k]].1, &outs[self.order[9 + k]].1);
            let cols = YU / stride;
            for i in 0..cols * cols {
                let sc = (cls[i].clamp(0.0, 1.0) * obj[i].clamp(0.0, 1.0)).sqrt();
                if sc < self.threshold {
                    continue;
                }
                let (r, c) = ((i / cols) as f32, (i % cols) as f32);
                let st = *stride as f32;
                let b = &bbox[i * 4..i * 4 + 4];
                let (cx, cy, w, h) = ((c + b[0]) * st, (r + b[1]) * st, b[2].exp() * st, b[3].exp() * st);
                let k5: [[f32; 2]; 5] = std::array::from_fn(|j| [(kps[i * 10 + 2 * j] + c) * st / s, (kps[i * 10 + 2 * j + 1] + r) * st / s]);
                cand.push((Det { x0: (cx - w / 2.0) / s, y0: (cy - h / 2.0) / s, x1: (cx + w / 2.0) / s, y1: (cy + h / 2.0) / s, score: sc }, k5));
            }
        }
        let dets: Vec<Det> = cand.iter().map(|c| c.0).collect();
        Ok(nms(&dets, 0.3).into_iter().map(|i| FaceHit { det: cand[i].0, kps: cand[i].1 }).collect())
    }
}

pub const MESH_POINTS: usize = 478;

pub struct FaceMesh {
    net: Net,
}

impl FaceMesh {
    pub fn new() -> TractResult<FaceMesh> {
        let bytes = include_bytes!("../../assets/camera/models/face_landmarks_mediapipe_converted.onnx");
        Ok(FaceMesh { net: Net::load(bytes, &[1, 256, 256, 3])? })
    }

    /// 478 points (x, y in the frame's pixels, z in the same units, smaller = nearer) and the face-presence score.
    pub fn run(&self, f: &Frame, roi: &RoiRect, buf: &mut Vec<f32>) -> TractResult<Option<(Vec<[f32; 3]>, f32)>> {
        roi_to_tensor(f, roi, &TensorSpec { w: 256, h: 256, layout: Layout::Nhwc, scale: 1.0 / 255.0, offset: 0.0, bgr: false }, buf);
        let outs = self.net.run(buf)?;
        let Some(lm) = outs.iter().find(|o| o.1.len() == MESH_POINTS * 3).map(|o| &o.1) else { return Ok(None) };
        let flag = outs.iter().find(|o| o.1.len() == 1 && o.0.len() == 4).and_then(|o| o.1.first()).copied().unwrap_or(0.0);
        let pts = (0..MESH_POINTS)
            .map(|i| {
                let (x, y) = roi.to_src(lm[i * 3] / 256.0, lm[i * 3 + 1] / 256.0);
                [x, y, lm[i * 3 + 2] / 256.0 * roi.w]
            })
            .collect();
        Ok(Some((pts, flag)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anchor_counts_match_the_networks() {
        assert_eq!(ssd_anchors(192, &[(8, 2), (16, 6)]).len(), 2016);
        assert_eq!(ssd_anchors(224, &[(8, 2), (16, 2), (32, 6)]).len(), 2254);
    }

    #[test]
    fn nms_keeps_the_best_of_overlapping_boxes_and_both_of_distant_ones() {
        let d = |x: f32, s: f32| Det { x0: x, y0: 0.0, x1: x + 10.0, y1: 10.0, score: s };
        let k = nms(&[d(0.0, 0.6), d(1.0, 0.9), d(50.0, 0.7)], 0.3);
        assert_eq!(k, vec![1, 2]);
    }
}
