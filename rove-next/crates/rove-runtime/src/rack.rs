//! Persistent arrangement preview. UI focus is not a DSP lifecycle event.
use crate::{
    cartridge_store::Store,
    combined_session::{self, Prepared},
    patch::ModPatch,
    project::{Connection, Project},
    registry::Registry,
    stream::{self, Error, Pull, FRAMES, PACKET_BYTES},
};
use rove_audio::graph::combined::Event;
use rove_sdk::{app::Update, midi::NoteEvent, TARGET};
use std::collections::BTreeSet;

pub const MODULES: [&str; 4] = ["reference_poly", "adsr", "stereo_delay", "stereo_reverb"];

fn error(value: impl core::fmt::Debug) -> Error {
    Error::Rack(format!("{value:?}"))
}

/// Resolve the exact installed starter releases, not hidden registry defaults.
pub fn project(registry: &Registry, store: &Store) -> Result<Project, Error> {
    let mut project = Project::default();
    for name in MODULES {
        let package = store.get(registry, name, 1).map_err(error)?;
        if package.engine() != name {
            return Err(Error::InvalidCommand);
        }
        project.add_state(package.launch()).map_err(error)?;
    }
    project
        .state_mut(0)
        .ok_or(Error::InvalidCommand)?
        .set("gain", 0.0)
        .map_err(error)?;
    for (from, to) in [(0, 2), (2, 3)] {
        project
            .connect(Connection {
                from,
                to,
                delayed: false,
            })
            .map_err(error)?;
    }
    project
        .connect_modulation(ModPatch {
            from: 1,
            output: "envelope".to_owned(),
            to: 0,
            control: "gain".to_owned(),
            depth: 1.0,
        })
        .map_err(error)?;
    project.set_output(Some(3)).map_err(error)?;
    Ok(project)
}

pub struct Rack {
    project: Project,
    prepared: Prepared,
    keys: [u8; 128],
    note_targets: Vec<u64>,
    gate_targets: Vec<u64>,
    monitor: Option<u64>,
    pending: Vec<Event>,
}

impl Rack {
    pub fn new(registry: &Registry, store: &Store) -> Result<Self, Error> {
        let project = project(registry, store)?;
        Self::from_project(registry, project)
    }

    pub fn from_project(registry: &Registry, project: Project) -> Result<Self, Error> {
        if project.instances().count() > crate::arrangement::MAX_MODULES {
            return Err(Error::InvalidCommand);
        }
        let note_targets = project
            .instances()
            .filter(|(_, s)| s.descriptor().note_input)
            .map(|(id, _)| id)
            .collect();
        let gate_targets = project
            .instances()
            .filter(|(id, s)| {
                s.signal_ports().is_some_and(|p| {
                    p.inputs
                        .iter()
                        .any(|p| p.id == "gate" && p.kind == rove_sdk::signal::Kind::Gate)
                }) && !project
                    .cv_patches()
                    .iter()
                    .any(|p| p.to == *id && p.input == "gate")
            })
            .map(|(id, _)| id)
            .collect();
        let monitor = project
            .instances()
            .find(|(_, s)| {
                s.signal_ports()
                    .is_some_and(|p| p.outputs.iter().any(|p| p.id == "envelope"))
            })
            .map(|(id, _)| id);
        let prepared = combined_session::prepare(&project, registry, TARGET).map_err(error)?;
        Ok(Self {
            project,
            prepared,
            keys: [0; 128],
            note_targets,
            gate_targets,
            monitor,
            pending: Vec::new(),
        })
    }

    pub fn project(&self) -> &Project {
        &self.project
    }
}

impl Pull for Rack {
    fn command(&mut self, command: &str) -> Result<(), Error> {
        // A command must be rendered before accepting another snapshot.
        if !self.pending.is_empty() {
            return Err(Error::InvalidCommand);
        }
        let mut fields = command.split_ascii_whitespace();
        if fields.next() != Some("block") {
            return Err(Error::InvalidCommand);
        }
        let keys = stream::parse_notes(fields.next().ok_or(Error::InvalidCommand)?)?;
        let mut candidate = self.project.clone();
        let mut events = Vec::new();
        let mut seen = BTreeSet::new();
        for field in fields {
            let (target, value) = field.split_once('=').ok_or(Error::InvalidCommand)?;
            let (id, name) = target.split_once('.').ok_or(Error::InvalidCommand)?;
            let id: u64 = id.parse().map_err(error)?;
            if !seen.insert((id, name)) {
                return Err(Error::InvalidCommand);
            }
            let state = candidate.state_mut(id).ok_or(Error::InvalidCommand)?;
            let control = state
                .descriptor()
                .control(name)
                .ok_or(Error::InvalidCommand)?;
            if control.update != Update::Live {
                return Err(Error::InvalidCommand);
            }
            let n = value.parse::<f32>().map_err(error)?;
            if !(0.0..=1.0).contains(&n) {
                return Err(Error::InvalidCommand);
            }
            let value = control.parameter.from_normalized(n).map_err(error)?;
            if state.get(name) == Some(value) {
                continue;
            }
            let event = if state.signal_ports().is_some() {
                self.prepared.control(id, name, 0, value).map_err(error)?
            } else {
                Event::Audio(
                    self.prepared
                        .audio
                        .parameter(id, name, 0, value)
                        .map_err(error)?,
                )
            };
            state.set(name, value).map_err(error)?;
            events.push(event);
        }
        for (i, (&old, &new)) in self.keys.iter().zip(&keys).enumerate() {
            if old != new {
                let note = if new == 0 {
                    NoteEvent::Off {
                        channel: 0,
                        key: i as u8,
                    }
                } else {
                    NoteEvent::On {
                        channel: 0,
                        key: i as u8,
                        velocity: new,
                    }
                };
                for &id in &self.note_targets {
                    events.push(Event::Audio(
                        self.prepared.audio.note(id, 0, note).map_err(error)?,
                    ));
                }
            }
        }
        let gate = if keys.iter().any(|&v| v != 0) {
            1.0
        } else {
            0.0
        };
        for &id in &self.gate_targets {
            events.push(self.prepared.input(id, "gate", 0, gate).map_err(error)?);
        }
        if events.len() > rove_audio::graph::events::MAX_EVENTS_PER_BLOCK {
            return Err(Error::InvalidCommand);
        }
        self.project = candidate;
        self.keys = keys;
        self.pending = events;
        Ok(())
    }

    fn render(&mut self, packet: &mut [u8; PACKET_BYTES]) -> Result<(), Error> {
        let mut left = [0.0; FRAMES];
        let mut right = [0.0; FRAMES];
        let mut cv = [0.0; FRAMES];
        for (i, ((l, r), c)) in left
            .chunks_mut(TARGET.max_frames)
            .zip(right.chunks_mut(TARGET.max_frames))
            .zip(cv.chunks_mut(TARGET.max_frames))
            .enumerate()
        {
            let events = if i == 0 { self.pending.as_slice() } else { &[] };
            let report = self.prepared.graph.process(l, r, events).map_err(error)?;
            if report.rejected != 0 || report.accepted != events.len() {
                return Err(Error::InvalidCommand);
            }
            // Preview telemetry only: last envelope sample held for this chunk.
            if let Some(id) = self.monitor {
                c.fill(self.prepared.output(id, "envelope").map_err(error)?);
            }
        }
        self.pending.clear();
        stream::pack_pcm(packet, left, right, cv);
        Ok(())
    }
}
