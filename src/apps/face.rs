//! Face: head pose, mouth, smile and eyebrows from the front camera, as modulation. The face-mesh network
//! (MediaPipe, 478 3-D points under `tract`) is measured by plain geometry: yaw, pitch and roll from the
//! cheeks, forehead and chin; mouth opening from the inner lips; smile from how far the mouth corners sit above
//! the lips and how wide the mouth is; eyebrow raise from the brow-to-eyelid gap. Ratios are relative to the
//! face's own size, so distance does not matter. Calibrate each output with LEARN (move through the range) or
//! NEUTRAL (relaxed face = the rest value). The gates use the calibrated range: calibrating moves the threshold.
//!
//! Angles are as the picture shows them: with the default mirrored view, turning your head to your right is
//! positive yaw. Every output is on the mod bus.

use crate::app::{App, AppContext};
use crate::camera_ai::analysis::{Analysis, W_FACE};
use crate::camera_ai::bank::{ChanSpec, Kind};
use crate::camera_ai::camapp::{CamApp, CamKind, Painter};
use crate::modbus::ModBus;
use std::path::PathBuf;
use std::sync::Arc;

pub const NAME: &str = "Face";
pub const ID: &str = "face";

const S: [ChanSpec; 12] = [
    ChanSpec { label: "Yaw", port: "Face: Yaw", kind: Kind::Bipolar, lo: -0.6, hi: 0.6 },
    ChanSpec { label: "Pitch", port: "Face: Pitch", kind: Kind::Bipolar, lo: -0.4, hi: 0.4 },
    ChanSpec { label: "Roll", port: "Face: Roll", kind: Kind::Bipolar, lo: -0.5, hi: 0.5 },
    ChanSpec { label: "Mouth", port: "Face: Mouth", kind: Kind::Cv, lo: 0.02, hi: 0.30 },
    ChanSpec { label: "Smile", port: "Face: Smile", kind: Kind::Cv, lo: 0.0, hi: 0.07 },
    ChanSpec { label: "Brows", port: "Face: Brows", kind: Kind::Cv, lo: 0.075, hi: 0.115 },
    ChanSpec { label: "Face X", port: "Face: X", kind: Kind::Cv, lo: 0.1, hi: 0.9 },
    ChanSpec { label: "Face Y", port: "Face: Y", kind: Kind::Cv, lo: 0.1, hi: 0.9 },
    ChanSpec { label: "Face Depth", port: "Face: Depth", kind: Kind::Cv, lo: 0.05, hi: 0.4 },
    ChanSpec { label: "Mouth Open", port: "Face: Mouth Open", kind: Kind::Threshold, lo: 0.02, hi: 0.18 },
    ChanSpec { label: "Smiling", port: "Face: Smiling", kind: Kind::Threshold, lo: 0.0, hi: 0.06 },
    ChanSpec { label: "Brows Up", port: "Face: Brows Up", kind: Kind::Threshold, lo: 0.075, hi: 0.105 },
];

pub struct FaceKind;

impl CamKind for FaceKind {
    fn id(&self) -> &'static str {
        ID
    }
    fn name(&self) -> &'static str {
        NAME
    }
    fn mask(&self) -> u32 {
        W_FACE
    }
    fn specs(&self) -> &'static [ChanSpec] {
        &S
    }
    fn accent(&self) -> (u8, u8, u8) {
        (255, 160, 120)
    }

    fn extractor(&self) -> Box<dyn FnMut(&Analysis, &mut [f32]) + Send> {
        let mut hold = [0.0f32; 12];
        Box::new(move |a, raw| {
            if let Some(f) = &a.face {
                let m = &f.metrics;
                // Y is up: the picture's y runs down.
                let v = [m.yaw, m.pitch, m.roll, m.jaw, m.smile_lift, m.brow, m.x, 1.0 - m.y, m.size, m.jaw, m.smile_lift, m.brow];
                hold = v;
                raw[..12].copy_from_slice(&v);
            } else {
                // No face: the head pose and position hold; the expression reads at its rest value.
                raw[..12].copy_from_slice(&hold);
                for (i, s) in S.iter().enumerate() {
                    if matches!(i, 3 | 4 | 5 | 9 | 10 | 11) || i == 8 {
                        raw[i] = s.lo - 0.1;
                    }
                }
            }
        })
    }

    fn overlay(&self, a: &Analysis, p: &mut Painter) {
        let c = p.color;
        for b in &a.faces_seen {
            p.rect(*b, c);
        }
        if let Some(f) = &a.face {
            for pt in &f.mesh {
                p.dot(pt[0], pt[1], 0, c);
            }
        }
    }

    fn readout(&self, a: &Analysis) -> String {
        match &a.face {
            Some(f) => format!("yaw {:+.0} pitch {:+.0} roll {:+.0} deg  mouth {:.2} smile {:+.2}", f.metrics.yaw.to_degrees(), f.metrics.pitch.to_degrees(), f.metrics.roll.to_degrees(), f.metrics.jaw, f.metrics.smile_lift),
            None if a.active => "no face found".into(),
            None => "no picture yet".into(),
        }
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    let modbus: Arc<ModBus> = ctx.get();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let save = (!cfg!(test)).then(|| root.join(format!("saves/camera_ai/{}.json", crate::util::instance::save_key(ID))));
    Box::new(CamApp::new(Box::new(FaceKind), crate::camera_ai::hub::global(), modbus, root, save))
}
