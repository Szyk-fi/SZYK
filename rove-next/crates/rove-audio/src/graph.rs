//! Prepared stereo graph: block execution for DAGs, sample execution for feedback.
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
    block: [Vec<f32>; 2],
}

/// All allocations and preparation happen in new, never in process.
/// Dropping the graph must happen on the control thread.
pub struct Graph {
    nodes: Vec<Node>,
    order: Vec<usize>,
    input: usize,
    output: usize,
    config: AudioConfig,
    feedback: bool,
    scratch: [Vec<f32>; 2],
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
        if config.sample_rate == 0 || !(1..=4096).contains(&config.max_frames) {
            return Err(BuildError::Prepare(PrepareError::InvalidConfig));
        }
        let schedule = compile(processors.len(), edges).map_err(BuildError::Graph)?;
        let feedback = !schedule.feedback.is_empty();
        let mut nodes = Vec::with_capacity(processors.len());
        for mut processor in processors {
            processor.prepare(config).map_err(BuildError::Prepare)?;
            nodes.push(Node {
                processor,
                incoming: Vec::new(),
                delayed: Vec::new(),
                sample: [0.0; 2],
                previous: [0.0; 2],
                block: std::array::from_fn(|_| vec![0.0; if feedback { 0 } else { config.max_frames }]),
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
        Ok(Self {
            nodes,
            order: schedule.order,
            input,
            output,
            config,
            feedback,
            scratch: std::array::from_fn(|_| vec![0.0; if feedback { 0 } else { config.max_frames }]),
        })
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
        if left.is_empty() {
            return Ok(());
        }
        // Sanitize pairs consistently in both execution modes.
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            if !l.is_finite() || !r.is_finite() {
                *l = 0.0;
                *r = 0.0;
            }
        }
        if !self.feedback {
            self.process_blocks(left, right);
            return Ok(());
        }
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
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
    /// All ranges and node IDs have been validated by construction.
    /// No buffers are resized during processing.
    fn process_blocks(&mut self, left: &mut [f32], right: &mut [f32]) {
        let frames = left.len();
        let [a, b] = &mut self.scratch;
        let (a, b) = (&mut a[..frames], &mut b[..frames]);
        for &id in &self.order {
            if id == self.input {
                a.copy_from_slice(left);
                b.copy_from_slice(right);
            } else {
                a.fill(0.0);
                b.fill(0.0);
            }
            for &source in &self.nodes[id].incoming {
                let [src_a, src_b] = &self.nodes[source].block;
                for (dst, src) in a.iter_mut().zip(src_a.iter()) {
                    *dst += src;
                }
                for (dst, src) in b.iter_mut().zip(src_b.iter()) {
                    *dst += src;
                }
            }
            for sample in a.iter_mut().chain(b.iter_mut()) {
                *sample = rove_dsp::finite_sample(*sample);
            }
            let node = &mut self.nodes[id];
            node.processor.process(a, b);
            for sample in a.iter_mut().chain(b.iter_mut()) {
                *sample = rove_dsp::finite_sample(*sample);
            }
            node.block[0][..frames].copy_from_slice(a);
            node.block[1][..frames].copy_from_slice(b);
        }
        left.copy_from_slice(&self.nodes[self.output].block[0][..frames]);
        right.copy_from_slice(&self.nodes[self.output].block[1][..frames]);
    }
}
