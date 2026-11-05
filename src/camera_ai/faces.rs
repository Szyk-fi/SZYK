//! Faces: YuNet finds them, the face-mesh net measures one (478 3-D points), and head pose, mouth, smile and
//! eyebrows are plain geometry on those points. The next mesh window comes from the previous mesh, so a tracked
//! face costs one 256x256 net run.

use super::frame::{Frame, RoiRect};
use super::hands::rotation_to_up;
use super::nets::{FaceHit, FaceMesh, YuNet};
use std::f32::consts::PI;
use tract_onnx::prelude::TractResult;

/// MediaPipe canonical-mesh indices used below.
pub mod idx {
    pub const FOREHEAD: usize = 10;
    pub const CHIN: usize = 152;
    pub const CHEEK_L: usize = 234; // the subject's right cheek, on the image's left
    pub const CHEEK_R: usize = 454;
    pub const EYE_OUT_L: usize = 33;
    pub const EYE_OUT_R: usize = 263;
    pub const EYE_TOP_L: usize = 159;
    pub const EYE_TOP_R: usize = 386;
    pub const BROW_L: usize = 105;
    pub const BROW_R: usize = 334;
    pub const LIP_IN_TOP: usize = 13;
    pub const LIP_IN_BOTTOM: usize = 14;
    pub const MOUTH_L: usize = 61;
    pub const MOUTH_R: usize = 291;
    pub const NOSE: usize = 1;
}

/// Raw measurements of one mesh. Angles in radians. Ratios are unitless (relative to the face's own size), so
/// they do not depend on how near the face is; `calibrate` in the Face app subtracts a neutral reading.
#[derive(Clone, Copy, Debug, Default)]
pub struct FaceMetrics {
    /// Positive: the face turns toward the image's right.
    pub yaw: f32,
    /// Positive: looking up.
    pub pitch: f32,
    /// Positive: head tilts clockwise on screen.
    pub roll: f32,
    /// Gap between the inner lips over face height.
    pub jaw: f32,
    /// Mouth corners above the lip centre line, over face height (positive when smiling).
    pub smile_lift: f32,
    /// Mouth width over eye-corner distance.
    pub smile_wide: f32,
    /// Brow-to-eyelid distance over face height.
    pub brow: f32,
    /// Face centre in 0..1 image coordinates and its width as a fraction of the image width.
    pub x: f32,
    pub y: f32,
    pub size: f32,
}

fn d2(a: &[f32; 3], b: &[f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

pub fn metrics(m: &[[f32; 3]], fw: f32, fh: f32) -> FaceMetrics {
    use idx::*;
    let face_h = d2(&m[FOREHEAD], &m[CHIN]).max(1e-3);
    let iod = d2(&m[EYE_OUT_L], &m[EYE_OUT_R]).max(1e-3);
    let yaw = (m[CHEEK_R][2] - m[CHEEK_L][2]).atan2(m[CHEEK_R][0] - m[CHEEK_L][0]);
    let pitch = (-(m[CHIN][2] - m[FOREHEAD][2])).atan2(m[CHIN][1] - m[FOREHEAD][1]);
    let roll = (m[EYE_OUT_R][1] - m[EYE_OUT_L][1]).atan2(m[EYE_OUT_R][0] - m[EYE_OUT_L][0]);
    let lip_mid_y = (m[LIP_IN_TOP][1] + m[LIP_IN_BOTTOM][1]) / 2.0;
    let corner_y = (m[MOUTH_L][1] + m[MOUTH_R][1]) / 2.0;
    let brow = ((m[EYE_TOP_L][1] - m[BROW_L][1]) + (m[EYE_TOP_R][1] - m[BROW_R][1])) / 2.0 / face_h;
    let (mut sx, mut sy) = (0.0, 0.0);
    for p in m {
        sx += p[0];
        sy += p[1];
    }
    let n = m.len() as f32;
    FaceMetrics {
        yaw,
        pitch,
        roll,
        jaw: d2(&m[LIP_IN_TOP], &m[LIP_IN_BOTTOM]) / face_h,
        smile_lift: (lip_mid_y - corner_y) / face_h,
        smile_wide: d2(&m[MOUTH_L], &m[MOUTH_R]) / iod,
        brow,
        x: sx / n / fw,
        y: sy / n / fh,
        size: d2(&m[CHEEK_L], &m[CHEEK_R]) / fw,
    }
}

/// The window for the mesh net from a detection: levelled by the eye line, 1.5 times the box.
pub fn roi_from_detection(h: &FaceHit) -> RoiRect {
    let rot = rotation_to_up_level(h.kps[0], h.kps[1]);
    let (cx, cy) = ((h.det.x0 + h.det.x1) / 2.0, (h.det.y0 + h.det.y1) / 2.0);
    let size = h.det.w().max(h.det.h()) * 1.5;
    RoiRect { cx, cy, w: size, h: size, rot }
}

/// Rotation that makes the line `a -> b` horizontal (the eye line).
fn rotation_to_up_level(a: [f32; 2], b: [f32; 2]) -> f32 {
    let r = rotation_to_up(a, b) - PI / 2.0;
    r - 2.0 * PI * ((r + PI) / (2.0 * PI)).floor()
}

/// The window for the next frame from this frame's mesh.
pub fn roi_from_mesh(m: &[[f32; 3]]) -> RoiRect {
    use idx::*;
    let rot = rotation_to_up_level([m[EYE_OUT_L][0], m[EYE_OUT_L][1]], [m[EYE_OUT_R][0], m[EYE_OUT_R][1]]);
    let (s, c) = rot.sin_cos();
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for p in m {
        let (x, y) = (p[0] * c + p[1] * s, -p[0] * s + p[1] * c);
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    let (ux, uy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let size = (x1 - x0).max(y1 - y0) * 1.5;
    RoiRect { cx: ux * c - uy * s, cy: ux * s + uy * c, w: size, h: size, rot }
}

pub struct FaceView {
    pub det: Option<FaceHit>,
    pub mesh: Vec<[f32; 3]>,
    pub metrics: FaceMetrics,
    pub presence: f32,
}

pub struct FaceTracker {
    yunet: YuNet,
    mesh: FaceMesh,
    roi: Option<RoiRect>,
    since_detect: u32,
    buf: Vec<f32>,
    pub detect_runs: u64,
    pub mesh_runs: u64,
    /// Every face YuNet saw on its last run (the Face app uses the biggest; the overlay shows all).
    pub last_faces: Vec<FaceHit>,
}

impl FaceTracker {
    pub fn new() -> TractResult<FaceTracker> {
        Ok(FaceTracker { yunet: YuNet::new()?, mesh: FaceMesh::new()?, roi: None, since_detect: 99, buf: Vec::new(), detect_runs: 0, mesh_runs: 0, last_faces: Vec::new() })
    }

    pub fn reset(&mut self) {
        self.roi = None;
        self.since_detect = 99;
    }

    pub fn update(&mut self, f: &Frame) -> TractResult<Option<FaceView>> {
        self.since_detect += 1;
        // Tracked: measure in the previous window; lost: search.
        if let Some(roi) = self.roi {
            self.mesh_runs += 1;
            if let Some((pts, presence)) = self.mesh.run(f, &roi, &mut self.buf)? {
                if presence > 0.5 && self.since_detect < 30 {
                    self.roi = Some(roi_from_mesh(&pts));
                    let m = metrics(&pts, f.w as f32, f.h as f32);
                    return Ok(Some(FaceView { det: None, mesh: pts, metrics: m, presence }));
                }
            }
            self.roi = None;
        }
        self.detect_runs += 1;
        self.since_detect = 0;
        let mut faces = self.yunet.detect(f, &mut self.buf)?;
        faces.sort_by(|a, b| (b.det.w() * b.det.h()).partial_cmp(&(a.det.w() * a.det.h())).unwrap_or(std::cmp::Ordering::Equal));
        self.last_faces = faces.clone();
        if let Some(h) = faces.into_iter().next() {
            let roi = roi_from_detection(&h);
            self.mesh_runs += 1;
            if let Some((pts, presence)) = self.mesh.run(f, &roi, &mut self.buf)? {
                if presence > 0.5 {
                    self.roi = Some(roi_from_mesh(&pts));
                    let m = metrics(&pts, f.w as f32, f.h as f32);
                    return Ok(Some(FaceView { det: Some(h), mesh: pts, metrics: m, presence }));
                }
            }
        }
        Ok(None)
    }
}
