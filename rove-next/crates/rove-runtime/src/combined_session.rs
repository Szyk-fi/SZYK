//! Control-plane compiler for a session containing audio and CV applications.
use crate::{
    project::{InstanceId, Project},
    registry::{Registry, RegistryError, SignalPorts},
    session::{self, Bindings, SessionError},
};
use rove_audio::{
    graph::{
        combined::{Combined, Error as CombinedError, Event, ModulationRoute},
        events::ControlEvent,
    },
    signal_graph::{Connection, Endpoint, Error as SignalError, SignalGraph},
};
use rove_sdk::{
    app::{Descriptor, Update},
    signal::SignalProcessor,
    AudioConfig,
};
use std::collections::BTreeMap;

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Audio(SessionError),
    Registry(RegistryError),
    Signal(SignalError),
    Combined(CombinedError),
    InvalidPort,
    InvalidControl,
}

struct SignalBinding {
    node: usize,
    ports: SignalPorts,
    descriptor: &'static Descriptor,
}

pub struct Prepared {
    pub graph: Combined,
    pub audio: Bindings,
    signals: BTreeMap<InstanceId, SignalBinding>,
}

fn endpoint(
    signals: &BTreeMap<InstanceId, SignalBinding>,
    instance: InstanceId,
    name: &str,
    output: bool,
) -> Result<Endpoint, Error> {
    let binding = signals.get(&instance).ok_or(Error::InvalidPort)?;
    let ports = if output {
        binding.ports.outputs
    } else {
        binding.ports.inputs
    };
    let port = ports
        .iter()
        .position(|p| p.id == name)
        .ok_or(Error::InvalidPort)?;
    Ok(Endpoint {
        node: binding.node,
        port,
    })
}

impl Prepared {
    pub fn input(
        &self,
        id: InstanceId,
        name: &str,
        offset: usize,
        value: f32,
    ) -> Result<Event, Error> {
        let endpoint = endpoint(&self.signals, id, name, false)?;
        let binding = self.signals.get(&id).ok_or(Error::InvalidPort)?;
        if !binding.ports.inputs[endpoint.port].kind.accepts(value) {
            return Err(Error::InvalidPort);
        }
        Ok(Event::SignalInput {
            offset,
            endpoint,
            value,
        })
    }

    pub fn control(
        &self,
        id: InstanceId,
        key: &str,
        offset: usize,
        value: f32,
    ) -> Result<Event, Error> {
        let binding = self.signals.get(&id).ok_or(Error::InvalidControl)?;
        let control = binding
            .descriptor
            .control(key)
            .ok_or(Error::InvalidControl)?;
        if control.update != Update::Live
            || !(control.parameter.min..=control.parameter.max).contains(&value)
        {
            return Err(Error::InvalidControl);
        }
        Ok(Event::SignalControl {
            offset,
            node: binding.node,
            id: control.local_id,
            value,
        })
    }

    pub fn output(&self, id: InstanceId, name: &str) -> Result<f32, Error> {
        let port = endpoint(&self.signals, id, name, true)?;
        self.graph.signal_output(port).ok_or(Error::InvalidPort)
    }
}

pub fn prepare(
    project: &Project,
    registry: &Registry,
    config: AudioConfig,
) -> Result<Prepared, Error> {
    let audio = session::prepare_audio(project, registry, config).map_err(Error::Audio)?;
    let mut signals = BTreeMap::new();
    let mut processors: Vec<Box<dyn SignalProcessor>> = Vec::new();
    for (id, state) in project.instances() {
        let Some(ports) = state.signal_ports() else {
            continue;
        };
        signals.insert(
            id,
            SignalBinding {
                node: processors.len(),
                ports,
                descriptor: state.descriptor(),
            },
        );
        processors.push(
            registry
                .instantiate_signal(state)
                .map_err(Error::Registry)?,
        );
    }
    let edges: Vec<_> = project
        .cv_patches()
        .iter()
        .map(|p| {
            Ok(Connection {
                from: endpoint(&signals, p.from, &p.output, true)?,
                to: endpoint(&signals, p.to, &p.input, false)?,
                delayed: p.delayed,
            })
        })
        .collect::<Result<_, Error>>()?;
    let signal_graph = SignalGraph::new(config, processors, &edges).map_err(Error::Signal)?;
    let mut routes = Vec::new();
    for patch in project.modulation_patches() {
        let value = project
            .state(patch.to)
            .and_then(|s| s.get(&patch.control))
            .ok_or(Error::InvalidControl)?;
        let target = audio
            .bindings
            .parameter(patch.to, &patch.control, 0, value)
            .map_err(Error::Audio)?;
        let ControlEvent::Parameter(target) = target.event else {
            return Err(Error::InvalidControl);
        };
        routes.push(ModulationRoute {
            source: endpoint(&signals, patch.from, &patch.output, true)?,
            slot: target.slot,
            depth: patch.depth,
        });
    }
    let graph = Combined::new(audio.graph, signal_graph, routes).map_err(Error::Combined)?;
    Ok(Prepared {
        graph,
        audio: audio.bindings,
        signals,
    })
}
