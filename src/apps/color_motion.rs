//! Color / Motion: what the camera sees as plain numbers, no network involved. The dominant colour of the
//! picture (hue, saturation, value and R, G, B), its average brightness and contrast, how much changed since
//! the last frame (motion energy), and the direction and speed of the motion (optical flow, Lucas-Kanade on
//! an 80x60 luma image, coarse-to-fine). Gates for motion and for light, and a Hit trigger when the picture
//! suddenly changes. A hand wave in front of the lens, a coloured card, a torch: all become patchable CV.

use crate::app::{App, AppContext};
use crate::camera_ai::analysis::{Analysis, W_COLOR, W_MOTION};
use crate::camera_ai::bank::{ChanSpec, Kind};
use crate::camera_ai::camapp::{CamApp, CamKind, Painter};
use crate::modbus::ModBus;
use std::path::PathBuf;
use std::sync::Arc;

pub const NAME: &str = "Color Motion";
pub const ID: &str = "color_motion";

const S: [ChanSpec; 15] = [
    ChanSpec { label: "Hue", port: "Color Motion: Hue", kind: Kind::Cv, lo: 0.0, hi: 1.0 },
    ChanSpec { label: "Saturation", port: "Color Motion: Saturation", kind: Kind::Cv, lo: 0.0, hi: 1.0 },
    ChanSpec { label: "Value", port: "Color Motion: Value", kind: Kind::Cv, lo: 0.0, hi: 1.0 },
    ChanSpec { label: "Red", port: "Color Motion: Red", kind: Kind::Cv, lo: 0.0, hi: 1.0 },
    ChanSpec { label: "Green", port: "Color Motion: Green", kind: Kind::Cv, lo: 0.0, hi: 1.0 },
    ChanSpec { label: "Blue", port: "Color Motion: Blue", kind: Kind::Cv, lo: 0.0, hi: 1.0 },
    ChanSpec { label: "Brightness", port: "Color Motion: Brightness", kind: Kind::Cv, lo: 0.0, hi: 1.0 },
    ChanSpec { label: "Contrast", port: "Color Motion: Contrast", kind: Kind::Cv, lo: 0.0, hi: 0.35 },
    ChanSpec { label: "Motion", port: "Color Motion: Motion", kind: Kind::Cv, lo: 0.0, hi: 0.6 },
    ChanSpec { label: "Flow X", port: "Color Motion: Flow X", kind: Kind::Bipolar, lo: -0.3, hi: 0.3 },
    ChanSpec { label: "Flow Y", port: "Color Motion: Flow Y", kind: Kind::Bipolar, lo: -0.3, hi: 0.3 },
    ChanSpec { label: "Speed", port: "Color Motion: Speed", kind: Kind::Cv, lo: 0.0, hi: 0.4 },
    ChanSpec { label: "Moving", port: "Color Motion: Moving", kind: Kind::Threshold, lo: 0.0, hi: 0.25 },
    ChanSpec { label: "Bright", port: "Color Motion: Bright", kind: Kind::Threshold, lo: 0.0, hi: 0.7 },
    ChanSpec { label: "Hit", port: "Color Motion: Hit", kind: Kind::Trigger, lo: 0.0, hi: 1.0 },
];

pub struct ColorMotionKind;

impl CamKind for ColorMotionKind {
    fn id(&self) -> &'static str {
        ID
    }
    fn name(&self) -> &'static str {
        NAME
    }
    fn mask(&self) -> u32 {
        W_COLOR | W_MOTION
    }
    fn specs(&self) -> &'static [ChanSpec] {
        &S
    }
    fn accent(&self) -> (u8, u8, u8) {
        (255, 210, 90)
    }

    fn extractor(&self) -> Box<dyn FnMut(&Analysis, &mut [f32]) + Send> {
        let mut last_energy = 0.0f32;
        Box::new(move |a, raw| {
            if let Some(c) = &a.color {
                raw[0] = c.hsv[0];
                raw[1] = c.hsv[1];
                raw[2] = c.hsv[2];
                raw[3] = c.dominant[0];
                raw[4] = c.dominant[1];
                raw[5] = c.dominant[2];
                raw[6] = c.brightness;
                raw[7] = c.contrast;
                raw[13] = c.brightness;
            }
            if let Some(m) = &a.motion {
                raw[8] = m.energy;
                raw[9] = m.flow[0];
                raw[10] = m.flow[1];
                raw[11] = m.mag;
                raw[12] = m.energy;
                // A sudden jump in what changed is a hit.
                if m.energy > 0.35 && m.energy - last_energy > 0.25 {
                    raw[14] = 1.0;
                }
                last_energy = m.energy;
            }
        })
    }

    fn overlay(&self, a: &Analysis, p: &mut Painter) {
        if let Some(m) = &a.motion {
            for (i, v) in m.grid.iter().enumerate() {
                let (cx, cy) = (((i % 8) as f32 + 0.5) / 8.0, ((i / 8) as f32 + 0.5) / 6.0);
                if v[0].abs() + v[1].abs() > 0.02 {
                    p.line((cx, cy), (cx + (v[0] * 0.25).clamp(-0.1, 0.1), cy + (v[1] * 0.25).clamp(-0.1, 0.1)), crate::apps::kids_kit::rgb(255, 220, 90));
                    p.dot(cx, cy, 1, crate::apps::kids_kit::WHITE);
                }
            }
        }
        if let Some(c) = &a.color {
            let col = crate::apps::kids_kit::rgb((c.dominant[0] * 255.0) as u8, (c.dominant[1] * 255.0) as u8, (c.dominant[2] * 255.0) as u8);
            crate::apps::kids_kit::rect(p.fb, p.x + p.w - 34, p.y + 6, 28, 28, crate::apps::kids_kit::WHITE);
            crate::apps::kids_kit::rect(p.fb, p.x + p.w - 32, p.y + 8, 24, 24, col);
        }
    }

    fn readout(&self, a: &Analysis) -> String {
        match (&a.color, &a.motion) {
            (Some(c), Some(m)) => format!("hue {:.0} sat {:.0}% light {:.0}% motion {:.0}%", c.hsv[0] * 360.0, c.hsv[1] * 100.0, c.brightness * 100.0, m.energy * 100.0),
            _ if a.active => "reading the picture...".into(),
            _ => "no picture yet".into(),
        }
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    let modbus: Arc<ModBus> = ctx.get();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let save = (!cfg!(test)).then(|| root.join(format!("saves/camera_ai/{}.json", crate::util::instance::save_key(ID))));
    Box::new(CamApp::new(Box::new(ColorMotionKind), crate::camera_ai::hub::global(), modbus, root, save))
}
