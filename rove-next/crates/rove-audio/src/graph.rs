//! Prepared stereo graph, sample-wise execution for explicit feedback.
use rove_graph::{compile, Edge, GraphError};
use rove_sdk::{AudioConfig, PrepareError, Processor};

#[derive(Debug, PartialEq, Eq)]
pub enum BuildError {
    Graph(GraphError),
    Prepare(PrepareError),
    InvalidEndpoint,
}

struct Node {
    processor: Box<dyn Processor>,
    incoming: Vec<usize>,
    delayed: Vec<usize>,
    sample: [f32; 2],
    previous: [f32; 2],
}

/// All allocations and preparation happen in new, never in process.
/// Dropping the graph must happen on the control thread.
pub struct Graph {
    nodes: Vec<Node>,
    order: Vec<usize>,
    input: usize,
    output: usize,
    config: AudioConfig,
}

impl Graph {
    pub fn new(
        config: AudioConfig,
        processors: Vec<Box<dyn Processor>>,
        edges: &[Edge],
        input: usize,
        output: usize,
    ) -> Result<Self, BuildError> {
        if input >= processors.len() || output >= processors.len() {
            return Err(BuildError::InvalidEndpoint);
        }
        if config.sample_rate == 0 || config.max_frames == 0 {
            return Err(BuildError::Prepare(PrepareError::InvalidConfig));
        }
        let schedule = compile(processors.len(), edges).map_err(BuildError::Graph)?;
        let mut nodes = Vec::with_capacity(processors.len());
        for mut processor in processors {
            processor.prepare(config).map_err(BuildError::Prepare)?;
            nodes.push(Node {
                processor,
                incoming: Vec::new(),
                delayed: Vec::new(),
                sample: [0.0; 2],
                previous: [0.0; 2],
            });
        }
        for edge in edges {
            if edge.delayed {
                nodes[edge.to].delayed.push(edge.from);
            } else {
                nodes[edge.to].incoming.push(edge.from);
            }
        }
        for node in &mut nodes {
            node.incoming.sort_unstable();
            node.delayed.sort_unstable();
        }
        Ok(Self { nodes, order: schedule.order, input, output, config })
    }

    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) -> Result<(), crate::BlockError> {
        if left.len() != right.len() || left.len() > self.config.max_frames {
            let error = if left.len() != right.len() {
                crate::BlockError::LengthMismatch
            } else {
                crate::BlockError::TooLarge
            };
            left.fill(0.0);
            right.fill(0.0);
            return Err(error);
        }
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            if !l.is_finite() || !r.is_finite() {
                *l = 0.0;
                *r = 0.0;
            }
            for &id in &self.order {
                let mut sample = if id == self.input { [*l, *r] } else { [0.0; 2] };
                for &source in &self.nodes[id].incoming {
                    for (dst, src) in sample.iter_mut().zip(self.nodes[source].sample) {
                        *dst += src;
                    }
                }
                for &source in &self.nodes[id].delayed {
                    for (dst, src) in sample.iter_mut().zip(self.nodes[source].previous) {
                        *dst += src;
                    }
                }
                let [a, b] = &mut sample;
                *a = rove_dsp::finite_sample(*a);
                *b = rove_dsp::finite_sample(*b);
                self.nodes[id].processor.process(core::slice::from_mut(a), core::slice::from_mut(b));
                self.nodes[id].sample = sample.map(rove_dsp::finite_sample);
            }
            let [out_l, out_r] = self.nodes[self.output].sample;
            *l = out_l;
            *r = out_r;
            for node in &mut self.nodes {
                node.previous = node.sample;
            }
        }
        Ok(())
    }
}
