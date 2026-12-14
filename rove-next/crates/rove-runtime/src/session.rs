//! Compile a complete session on the control side, then move it to the audio host.
use crate::{
    project::{InstanceId, Project},
    registry::{Registry, RegistryError},
    resources,
};
use rove_audio::{
    graph::{
        events::{ControlEvent, ParameterEvent, TimedEvent},
        BuildError, Edge, Graph, ParameterRoute,
    },
    output::OutputProtection,
};
use rove_sdk::{app::Update, midi::NoteEvent, AudioConfig, PrepareError, Processor};
use std::collections::BTreeMap;

#[derive(Debug, PartialEq, Eq)]
pub enum SessionError {
    Registry(RegistryError),
    Build(BuildError),
    InvalidEndpoint,
    InvalidControl,
    PrepareRequired,
    InvalidValue,
    UnsupportedNote,
    MissingOutput,
    CombinedRequired,
    Resources(resources::Error),
}

struct Input;

impl Processor for Input {
    fn prepare(&mut self, _: AudioConfig) -> Result<(), PrepareError> {
        Ok(())
    }
    fn process(&mut self, _: &mut [f32], _: &mut [f32]) {}
}

struct Route {
    slot: u32,
    min: f32,
    max: f32,
    update: Update,
}

/// Maps persistent IDs to one specific compiled graph generation.
/// Never reuse a mapped event with a different graph generation.
pub struct Bindings {
    nodes: BTreeMap<InstanceId, (usize, bool)>,
    controls: BTreeMap<(InstanceId, &'static str), Route>,
}

impl Bindings {
    pub fn note(
        &self,
        id: InstanceId,
        offset: usize,
        event: NoteEvent,
    ) -> Result<TimedEvent, SessionError> {
        let &(node, accepts_notes) = self.nodes.get(&id).ok_or(SessionError::InvalidEndpoint)?;
        if !accepts_notes || !event.valid() {
            return Err(SessionError::UnsupportedNote);
        }
        Ok(TimedEvent {
            offset,
            event: ControlEvent::Note { node, event },
        })
    }

    /// Convert a validated control edit into a graph-local event off-thread.
    /// This does not update the project's stored value or deliver the event.
    pub fn parameter(
        &self,
        id: InstanceId,
        key: &str,
        offset: usize,
        value: f32,
    ) -> Result<TimedEvent, SessionError> {
        let route = self
            .controls
            .iter()
            .find(|((instance, name), _)| *instance == id && *name == key)
            .map(|(_, route)| route)
            .ok_or(SessionError::InvalidControl)?;
        if !(route.min..=route.max).contains(&value) {
            return Err(SessionError::InvalidValue);
        }
        if route.update == Update::Prepare {
            return Err(SessionError::PrepareRequired);
        }
        Ok(TimedEvent {
            offset,
            event: ControlEvent::Parameter(ParameterEvent {
                slot: route.slot,
                value,
            }),
        })
    }
}

/// A fresh graph; construction does not mutate or replace a running session.
/// The caller must stop audio before disposing of this graph.
pub struct PreparedSession {
    pub graph: Graph,
    pub bindings: Bindings,
}

pub fn prepare(
    project: &Project,
    registry: &Registry,
    config: AudioConfig,
) -> Result<PreparedSession, SessionError> {
    if project
        .instances()
        .any(|(_, state)| state.signal_ports().is_some())
    {
        return Err(SessionError::CombinedRequired);
    }
    prepare_audio(project, registry, config)
}

pub(crate) fn prepare_audio(
    project: &Project,
    registry: &Registry,
    config: AudioConfig,
) -> Result<PreparedSession, SessionError> {
    let output = project.output().ok_or(SessionError::MissingOutput)?;
    resources::admit(project.instances().map(|(_, state)| state))
        .map_err(SessionError::Resources)?;
    let mut bindings = Bindings {
        nodes: BTreeMap::new(),
        controls: BTreeMap::new(),
    };
    let mut processors: Vec<Box<dyn Processor>> = vec![Box::new(Input)];
    let mut routes = Vec::new();
    for (id, state) in project.instances() {
        if state.signal_ports().is_some() {
            continue;
        }
        let node = processors.len();
        let descriptor = state.descriptor();
        processors.push(
            registry
                .instantiate(state)
                .map_err(SessionError::Registry)?,
        );
        bindings.nodes.insert(id, (node, descriptor.note_input));
        for control in descriptor.controls {
            let p = control.parameter;
            let slot = routes.len() as u32;
            if control.update == Update::Live {
                routes.push(ParameterRoute {
                    node,
                    local_id: control.local_id,
                });
            }
            bindings.controls.insert(
                (id, p.id),
                Route {
                    slot,
                    min: p.min,
                    max: p.max,
                    update: control.update,
                },
            );
        }
    }
    let node = |id| {
        bindings
            .nodes
            .get(&id)
            .map(|&(node, _)| node)
            .ok_or(SessionError::InvalidEndpoint)
    };
    let mut edges = Vec::new();
    for edge in project.connections() {
        edges.push(Edge {
            from: node(edge.from)?,
            to: node(edge.to)?,
            delayed: edge.delayed,
        });
    }
    if let Some(input) = project.input() {
        edges.push(Edge {
            from: 0,
            to: node(input)?,
            delayed: false,
        });
    }
    let sink = processors.len();
    let guard = OutputProtection::new(0.95).ok_or(SessionError::InvalidEndpoint)?;
    processors.push(Box::new(guard));
    edges.push(Edge {
        from: node(output)?,
        to: sink,
        delayed: false,
    });
    let mut graph = Graph::new(config, processors, &edges, 0, sink).map_err(SessionError::Build)?;
    graph
        .configure_parameters(routes)
        .map_err(SessionError::Build)?;
    Ok(PreparedSession { graph, bindings })
}
