//! Prepared sample-domain CV graph. Audio and project integration are separate.
use rove_graph::{compile, Edge, GraphError};
use rove_sdk::{
    app::valid_id,
    signal::{Port, SignalProcessor},
    AudioConfig, PrepareError,
};
use std::collections::BTreeSet;

const MAX_NODES: usize = 256;
const MAX_PORTS: usize = 64;
const MAX_EDGES: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Endpoint {
    pub node: usize,
    pub port: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Connection {
    pub from: Endpoint,
    pub to: Endpoint,
    pub delayed: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Capacity,
    InvalidPort,
    InvalidValue,
    KindMismatch,
    DrivenInput,
    Graph(GraphError),
    Prepare(PrepareError),
}

struct Node {
    processor: Box<dyn SignalProcessor>,
    external: Vec<f32>,
    input: Vec<f32>,
    output: Vec<f32>,
    previous: Vec<f32>,
    routes: Vec<Option<Connection>>,
}

pub struct SignalGraph {
    config: AudioConfig,
    nodes: Vec<Node>,
    order: Vec<usize>,
}

fn valid_ports(ports: &[Port]) -> bool {
    ports.len() <= MAX_PORTS
        && ports
            .iter()
            .enumerate()
            .all(|(i, p)| valid_id(p.id) && !ports[..i].iter().any(|other| other.id == p.id))
}

impl SignalGraph {
    pub fn new(
        config: AudioConfig,
        processors: Vec<Box<dyn SignalProcessor>>,
        connections: &[Connection],
    ) -> Result<Self, Error> {
        if processors.len() > MAX_NODES || connections.len() > MAX_EDGES {
            return Err(Error::Capacity);
        }
        if config.sample_rate == 0 || config.max_frames == 0 {
            return Err(Error::Prepare(PrepareError::InvalidConfig));
        }
        let mut nodes = Vec::with_capacity(processors.len());
        for mut processor in processors {
            processor.prepare(config).map_err(Error::Prepare)?;
            let inputs = processor.inputs();
            let outputs = processor.outputs();
            if !valid_ports(inputs) || !valid_ports(outputs) {
                return Err(Error::InvalidPort);
            }
            nodes.push(Node {
                processor,
                external: vec![0.0; inputs.len()],
                input: vec![0.0; inputs.len()],
                output: vec![0.0; outputs.len()],
                previous: vec![0.0; outputs.len()],
                routes: vec![None; inputs.len()],
            });
        }
        let mut dependencies = BTreeSet::new();
        for &connection in connections {
            let from = nodes
                .get(connection.from.node)
                .and_then(|node| node.processor.outputs().get(connection.from.port))
                .ok_or(Error::InvalidPort)?;
            let target = nodes
                .get_mut(connection.to.node)
                .ok_or(Error::InvalidPort)?;
            let to = target
                .processor
                .inputs()
                .get(connection.to.port)
                .ok_or(Error::InvalidPort)?;
            if from.kind != to.kind {
                return Err(Error::KindMismatch);
            }
            let route = target
                .routes
                .get_mut(connection.to.port)
                .ok_or(Error::InvalidPort)?;
            if route.is_some() {
                return Err(Error::DrivenInput);
            }
            *route = Some(connection);
            if !connection.delayed {
                dependencies.insert((connection.from.node, connection.to.node));
            }
        }
        let edges: Vec<_> = dependencies
            .into_iter()
            .map(|(from, to)| Edge {
                from,
                to,
                delayed: false,
            })
            .collect();
        let order = compile(nodes.len(), &edges).map_err(Error::Graph)?.order;
        Ok(Self {
            config,
            nodes,
            order,
        })
    }

    pub fn config(&self) -> AudioConfig {
        self.config
    }

    pub fn output_kind(&self, endpoint: Endpoint) -> Option<rove_sdk::signal::Kind> {
        self.nodes
            .get(endpoint.node)?
            .processor
            .outputs()
            .get(endpoint.port)
            .map(|p| p.kind)
    }

    /// Set an unconnected input; the caller holds its value until changed.
    pub fn set_input(&mut self, endpoint: Endpoint, value: f32) -> Result<(), Error> {
        let node = self
            .nodes
            .get_mut(endpoint.node)
            .ok_or(Error::InvalidPort)?;
        let port = node
            .processor
            .inputs()
            .get(endpoint.port)
            .ok_or(Error::InvalidPort)?;
        if !port.kind.accepts(value) {
            return Err(Error::InvalidValue);
        }
        if node.routes[endpoint.port].is_some() {
            return Err(Error::DrivenInput);
        }
        node.external[endpoint.port] = value;
        Ok(())
    }

    pub fn set_control(&mut self, node: usize, id: u32, value: f32) -> bool {
        value.is_finite()
            && self
                .nodes
                .get_mut(node)
                .is_some_and(|node| node.processor.set_control(id, value))
    }

    pub fn output(&self, endpoint: Endpoint) -> Option<f32> {
        self.nodes
            .get(endpoint.node)?
            .output
            .get(endpoint.port)
            .copied()
    }

    /// Advance exactly one sample. Connections and buffers never resize.
    pub fn tick(&mut self) {
        for &id in &self.order {
            for port in 0..self.nodes[id].input.len() {
                let value = match self.nodes[id].routes[port] {
                    Some(route) => {
                        let source = &self.nodes[route.from.node];
                        if route.delayed {
                            source.previous[route.from.port]
                        } else {
                            source.output[route.from.port]
                        }
                    }
                    None => self.nodes[id].external[port],
                };
                self.nodes[id].input[port] = value;
            }
            let node = &mut self.nodes[id];
            node.output.fill(0.0);
            node.processor.tick(&node.input, &mut node.output);
            for (value, port) in node.output.iter_mut().zip(node.processor.outputs()) {
                *value = port.kind.sanitize(*value);
            }
        }
        for node in &mut self.nodes {
            node.previous.copy_from_slice(&node.output);
        }
    }
}
