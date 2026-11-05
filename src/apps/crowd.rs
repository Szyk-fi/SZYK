//! Crowd: how many people are in front of the camera and how much they move, as modulation, tempo and density.
//! Headcount comes from two networks that must agree on a person (MediaPipe's person detector and YuNet's face
//! detector; a face no person box explains still counts), median-filtered over five readings so one missed
//! face does not blink the count. Motion is frame-difference energy and Lucas-Kanade optical flow on the picture
//! itself. "Tempo" (0..1) rises with both; the Clock output pulses at 60 to 180 BPM following it. Arrive and
//! Leave are triggers when the count steps up or down.
//!
//! Counting works on faces from about 10 px up to about 300 px across and on heads/bodies the person detector
//! finds; a dense crowd of overlapping faces is undercounted. Documented measurements: docs/CAMERA_AI.md.

use crate::app::{App, AppContext};
use crate::camera_ai::analysis::{Analysis, W_CROWD, W_MOTION};
use crate::camera_ai::bank::{Bank, ChanSpec, Kind};
use crate::camera_ai::camapp::{AudioExtra, CamApp, CamKind, Painter};
use crate::modbus::ModBus;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;

pub const NAME: &str = "Crowd";
pub const ID: &str = "crowd";

const S: [ChanSpec; 11] = [
    ChanSpec { label: "Headcount", port: "Crowd: Headcount", kind: Kind::Cv, lo: 0.0, hi: 8.0 },
    ChanSpec { label: "Motion", port: "Crowd: Motion", kind: Kind::Cv, lo: 0.0, hi: 0.6 },
    ChanSpec { label: "Flow X", port: "Crowd: Flow X", kind: Kind::Bipolar, lo: -0.3, hi: 0.3 },
    ChanSpec { label: "Flow Y", port: "Crowd: Flow Y", kind: Kind::Bipolar, lo: -0.3, hi: 0.3 },
    ChanSpec { label: "Centre X", port: "Crowd: Centre X", kind: Kind::Cv, lo: 0.0, hi: 1.0 },
    ChanSpec { label: "Centre Y", port: "Crowd: Centre Y", kind: Kind::Cv, lo: 0.0, hi: 1.0 },
    ChanSpec { label: "Tempo", port: "Crowd: Tempo", kind: Kind::Cv, lo: 0.0, hi: 1.0 },
    ChanSpec { label: "Busy", port: "Crowd: Busy", kind: Kind::Threshold, lo: 0.0, hi: 0.3 },
    ChanSpec { label: "Arrive", port: "Crowd: Arrive", kind: Kind::Trigger, lo: 0.0, hi: 1.0 },
    ChanSpec { label: "Leave", port: "Crowd: Leave", kind: Kind::Trigger, lo: 0.0, hi: 1.0 },
    ChanSpec { label: "Clock", port: "Crowd: Clock", kind: Kind::Trigger, lo: 0.0, hi: 1.0 },
];

pub struct CrowdKind;

fn median5(v: &[usize]) -> usize {
    let mut s = v.to_vec();
    s.sort_unstable();
    s[s.len() / 2]
}

impl CamKind for CrowdKind {
    fn id(&self) -> &'static str {
        ID
    }
    fn name(&self) -> &'static str {
        NAME
    }
    fn mask(&self) -> u32 {
        W_CROWD | W_MOTION
    }
    fn specs(&self) -> &'static [ChanSpec] {
        &S
    }
    fn accent(&self) -> (u8, u8, u8) {
        (120, 180, 255)
    }

    fn extractor(&self) -> Box<dyn FnMut(&Analysis, &mut [f32]) + Send> {
        let mut recent: Vec<usize> = Vec::new();
        let mut stable: Option<usize> = None;
        Box::new(move |a, raw| {
            if let Some(c) = &a.crowd {
                recent.push(c.count);
                if recent.len() > 5 {
                    recent.remove(0);
                }
            }
            let count = if recent.is_empty() { 0 } else { median5(&recent) };
            if let Some(prev) = stable {
                if count > prev {
                    raw[8] = 1.0;
                } else if count < prev {
                    raw[9] = 1.0;
                }
            }
            stable = Some(count);
            raw[0] = count as f32;
            if let Some(m) = &a.motion {
                raw[1] = m.energy;
                raw[2] = m.flow[0];
                raw[3] = m.flow[1];
                raw[7] = m.energy;
            }
            if let Some(c) = &a.crowd {
                if !c.heads.is_empty() {
                    let n = c.heads.len() as f32;
                    raw[4] = c.heads.iter().map(|b| (b[0] + b[2]) / 2.0).sum::<f32>() / n;
                    raw[5] = 1.0 - c.heads.iter().map(|b| (b[1] + b[3]) / 2.0).sum::<f32>() / n;
                }
            }
            // Tempo follows how much is moving and how many are there.
            raw[6] = (0.6 * a.motion.as_ref().map(|m| (m.energy / 0.6).min(1.0)).unwrap_or(0.0) + 0.4 * (count as f32 / 8.0).min(1.0)).clamp(0.0, 1.0);
        })
    }

    fn overlay(&self, a: &Analysis, p: &mut Painter) {
        let c = p.color;
        if let Some(m) = &a.motion {
            for (i, v) in m.grid.iter().enumerate() {
                let (cx, cy) = (((i % 8) as f32 + 0.5) / 8.0, ((i / 8) as f32 + 0.5) / 6.0);
                if v[0].abs() + v[1].abs() > 0.02 {
                    p.line((cx, cy), (cx + (v[0] * 0.25).clamp(-0.1, 0.1), cy + (v[1] * 0.25).clamp(-0.1, 0.1)), crate::apps::kids_kit::rgb(255, 220, 90));
                }
            }
        }
        if let Some(cr) = &a.crowd {
            for b in &cr.heads {
                p.rect(*b, c);
            }
            for b in &cr.face_boxes {
                p.rect(*b, crate::apps::kids_kit::rgb(255, 120, 200));
            }
        }
    }

    fn readout(&self, a: &Analysis) -> String {
        match &a.crowd {
            Some(c) => format!("{} people ({} bodies, {} faces)  motion {:.0}%", c.count, c.persons, c.faces, a.motion.as_ref().map(|m| m.energy * 100.0).unwrap_or(0.0)),
            None if a.active => "counting...".into(),
            None => "no picture yet".into(),
        }
    }

    fn audio(&self, bank: &Arc<Bank>) -> Option<Box<dyn AudioExtra>> {
        Some(Box::new(CrowdClock { tempo: bank.index_of("Tempo")?, clock: bank.index_of("Clock")?, phase: 0.0 }))
    }
}

/// Counts beats at a tempo that follows the "Tempo" output: 60 BPM at 0, 180 at 1.
struct CrowdClock {
    tempo: usize,
    clock: usize,
    phase: f32,
}

impl AudioExtra for CrowdClock {
    fn process(&mut self, bank: &Bank, frames: usize, sample_rate: f32) {
        let bpm = 60.0 + 120.0 * bank.chans[self.tempo].val.get().clamp(0.0, 1.0);
        self.phase += frames as f32 / sample_rate * bpm / 60.0;
        if self.phase >= 1.0 {
            self.phase -= self.phase.floor();
            bank.chans[self.clock].fired.fetch_add(1, Ordering::Relaxed);
        }
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    let modbus: Arc<ModBus> = ctx.get();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let save = (!cfg!(test)).then(|| root.join(format!("saves/camera_ai/{}.json", crate::util::instance::save_key(ID))));
    Box::new(CamApp::new(Box::new(CrowdKind), crate::camera_ai::hub::global(), modbus, root, save))
}
