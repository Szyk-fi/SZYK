//! Persistent named control-signal patches. Validation is control-side.
use crate::project::{InstanceId, Project, ProjectError, MAX_CONNECTIONS};
use rove_sdk::{app::Update, signal::Kind};
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct CvPatch {
    pub from: InstanceId,
    pub output: String,
    pub to: InstanceId,
    pub input: String,
    pub delayed: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ModPatch {
    pub from: InstanceId,
    pub output: String,
    pub to: InstanceId,
    pub control: String,
    pub depth: f32,
}

impl Project {
    pub fn cv_patches(&self) -> &[CvPatch] {
        &self.cv
    }

    pub fn modulation_patches(&self) -> &[ModPatch] {
        &self.modulation
    }

    pub fn connect_cv(&mut self, patch: CvPatch) -> Result<(), ProjectError> {
        let from = self
            .state(patch.from)
            .and_then(|s| s.signal_ports())
            .and_then(|p| p.outputs.iter().find(|p| p.id == patch.output))
            .ok_or(ProjectError::InvalidPatch)?;
        let to = self
            .state(patch.to)
            .and_then(|s| s.signal_ports())
            .and_then(|p| p.inputs.iter().find(|p| p.id == patch.input))
            .ok_or(ProjectError::InvalidPatch)?;
        if from.kind != to.kind
            || self
                .cv
                .iter()
                .any(|p| p.to == patch.to && p.input == patch.input)
        {
            return Err(ProjectError::InvalidPatch);
        }
        if self.cv.len() >= MAX_CONNECTIONS {
            return Err(ProjectError::Capacity);
        }
        if !patch.delayed {
            let mut pending = vec![patch.to];
            let mut visited = BTreeSet::new();
            while let Some(node) = pending.pop() {
                if node == patch.from {
                    return Err(ProjectError::Cycle);
                }
                if visited.insert(node) {
                    pending.extend(
                        self.cv
                            .iter()
                            .filter(|p| !p.delayed && p.from == node)
                            .map(|p| p.to),
                    );
                }
            }
        }
        self.cv.push(patch);
        self.cv.sort_unstable();
        Ok(())
    }

    pub fn connect_modulation(&mut self, patch: ModPatch) -> Result<(), ProjectError> {
        let source = self
            .state(patch.from)
            .and_then(|s| s.signal_ports())
            .and_then(|p| p.outputs.iter().find(|p| p.id == patch.output))
            .ok_or(ProjectError::InvalidPatch)?;
        let target = self.state(patch.to).ok_or(ProjectError::UnknownInstance)?;
        if source.kind != Kind::Cv
            || target.signal_ports().is_some()
            || !target
                .descriptor()
                .control(&patch.control)
                .is_some_and(|c| c.update == Update::Live)
            || !(-1.0..=1.0).contains(&patch.depth)
            || self.modulation.iter().any(|p| {
                p.from == patch.from
                    && p.output == patch.output
                    && p.to == patch.to
                    && p.control == patch.control
            })
        {
            return Err(ProjectError::InvalidPatch);
        }
        if self.modulation.len() >= MAX_CONNECTIONS {
            return Err(ProjectError::Capacity);
        }
        self.modulation.push(patch);
        self.modulation.sort_unstable_by(|a, b| {
            (a.from, &a.output, a.to, &a.control).cmp(&(b.from, &b.output, b.to, &b.control))
        });
        Ok(())
    }
}
