//! Headcount: the person detector's head boxes plus any face YuNet found that no person box explains.

use super::frame::Frame;
use super::nets::{Det, PersonNet, YuNet};
use tract_onnx::prelude::TractResult;

pub struct CrowdView {
    pub heads: Vec<Det>,
    pub faces: usize,
    pub persons: usize,
    pub face_dets: Vec<Det>,
}

impl CrowdView {
    pub fn count(&self) -> usize {
        self.heads.len()
    }
}

pub struct CrowdCounter {
    persons: PersonNet,
    faces: YuNet,
    buf: Vec<f32>,
}

impl CrowdCounter {
    pub fn new() -> TractResult<CrowdCounter> {
        Ok(CrowdCounter { persons: PersonNet::new()?, faces: YuNet::new()?, buf: Vec::new() })
    }

    pub fn count(&mut self, f: &Frame) -> TractResult<CrowdView> {
        let persons = self.persons.detect(f, &mut self.buf)?;
        let faces = self.faces.detect(f, &mut self.buf)?;
        Ok(merge(persons.iter().map(|p| p.det).collect(), faces.iter().map(|x| x.det).collect()))
    }
}

/// Merges the two detectors: a face whose centre is inside a person's (enlarged) head box is the same person.
pub fn merge(persons: Vec<Det>, faces: Vec<Det>) -> CrowdView {
    let mut heads = persons.clone();
    for f in &faces {
        let (cx, cy) = ((f.x0 + f.x1) / 2.0, (f.y0 + f.y1) / 2.0);
        let same = persons.iter().any(|p| {
            let (px, py, w, h) = ((p.x0 + p.x1) / 2.0, (p.y0 + p.y1) / 2.0, p.w() * 1.0, p.h() * 1.0);
            (cx - px).abs() < w && (cy - py).abs() < h
        });
        if !same {
            heads.push(*f);
        }
    }
    CrowdView { heads, faces: faces.len(), persons: persons.len(), face_dets: faces }
}
