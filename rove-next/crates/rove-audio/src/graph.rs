//! Prepared stereo graph: block execution for DAGs, sample execution for feedback.
pub mod combined;
pub mod events;
pub mod replacement;

pub use rove_graph::Edge;
use rove_graph::{compile, GraphError};
use rove_sdk::{AudioConfig, PrepareError, Processor};

#[derive(Debug, PartialEq, Eq)]
pub enum BuildError {
    Graph(GraphError),
    Prepare(PrepareError),
    InvalidEndpoint,
    InvalidParameterRoute,
    IncompatibleRouting,
    InvalidTransition,
}

/// Runtime parameter slot maps to exactly one processor-local parameter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ParameterRoute {
    pub node: usize,
    pub local_id: u32,
}

#[derive(Default, Debug, PartialEq, Eq)]
pub struct EventReport {
    pub accepted: usize,
    pub rejected: usize,
}

#[derive(Default)]
struct Inputs {
    incoming: Vec<usize>,
    delayed: Vec<usize>,
}

/// An owned, validated topology prepared on the control thread.
/// Swapping it with a running graph does not allocate or drop either plan.
pub struct PreparedRouting {
    inputs: Vec<Inputs>,
    order: Vec<usize>,
    input: usize,
    output: usize,
    feedback: bool,
}

impl PreparedRouting {
    pub fn new(
        count: usize,
        edges: &[Edge],
        input: usize,
        output: usize,
    ) -> Result<Self, BuildError> {
        if input >= count || output >= count {
            return Err(BuildError::InvalidEndpoint);
        }
        let schedule = compile(count, edges).map_err(BuildError::Graph)?;
        let mut inputs: Vec<Inputs> = (0..count).map(|_| Inputs::default()).collect();
        for edge in edges {
            if edge.delayed {
                inputs[edge.to].delayed.push(edge.from);
            } else {
                inputs[edge.to].incoming.push(edge.from);
            }
        }
        for node in &mut inputs {
            node.incoming.sort_unstable();
            node.delayed.sort_unstable();
        }
        Ok(Self {
            inputs,
            order: schedule.order,
            input,
            output,
            feedback: !schedule.feedback.is_empty(),
        })
    }
}

struct Node {
    processor: Box<dyn Processor>,
    sample: [f32; 2],
    previous: [f32; 2],
    block: [Vec<f32>; 2],
}

/// All allocations and preparation happen in new, never in process.
/// Dropping the graph must happen on the control thread.
pub struct Graph {
    nodes: Vec<Node>,
    routing: PreparedRouting,
    config: AudioConfig,
    scratch: [Vec<f32>; 2],
    parameters: Vec<ParameterRoute>,
    last_output: [f32; 2],
    transition: Option<Transition>,
}

struct Transition {
    anchor: [f32; 2],
    frames: u32,
    elapsed: u32,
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
        let routing = PreparedRouting::new(processors.len(), edges, input, output)?;
        let mut nodes = Vec::with_capacity(processors.len());
        for mut processor in processors {
            processor.prepare(config).map_err(BuildError::Prepare)?;
            nodes.push(Node {
                processor,
                sample: [0.0; 2],
                previous: [0.0; 2],
                block: std::array::from_fn(|_| vec![0.0; config.max_frames]),
            });
        }
        Ok(Self {
            nodes,
            routing,
            config,
            parameters: Vec::new(),
            last_output: [0.0; 2],
            transition: None,
            scratch: std::array::from_fn(|_| vec![0.0; config.max_frames]),
        })
    }

    /// Exchange topology at a block boundary without resetting processors.
    /// The caller retains the old topology in `next` and must dispose of it
    /// off the real-time thread. Node identities and parameter routes stay fixed.
    pub fn swap_routing(&mut self, next: &mut PreparedRouting) -> Result<(), BuildError> {
        if next.inputs.len() != self.nodes.len() {
            return Err(BuildError::IncompatibleRouting);
        }
        std::mem::swap(&mut self.routing, next);
        self.transition = None;
        Ok(())
    }

    /// Fixed-node edit with a bounded output de-click ramp. The first
    /// sample equals the last delivered sample; subsequent samples approach
    /// the new graph output. DSP state is retained; this is not a dual-graph
    /// crossfade. No allocation or plan destruction occurs here.
    pub fn swap_routing_smoothed(
        &mut self,
        next: &mut PreparedRouting,
        frames: u32,
    ) -> Result<(), BuildError> {
        if !(2..=4096).contains(&frames) {
            return Err(BuildError::InvalidTransition);
        }
        self.swap_routing(next)?;
        self.transition = Some(Transition {
            anchor: self.last_output,
            frames,
            elapsed: 0,
        });
        Ok(())
    }

    fn finish_output(&mut self, left: &mut [f32], right: &mut [f32]) {
        if let Some(t) = &mut self.transition {
            for (l, r) in left.iter_mut().zip(right.iter_mut()) {
                let fraction = t.elapsed as f32 / (t.frames - 1) as f32;
                // Convex combination in f64 avoids overflow from subtraction.
                let blend = |anchor: f32, sample: f32| {
                    let mix = f64::from(fraction);
                    (f64::from(anchor) * (1.0 - mix) + f64::from(sample) * mix) as f32
                };
                *l = blend(t.anchor[0], *l);
                *r = blend(t.anchor[1], *r);
                t.elapsed += 1;
                if t.elapsed == t.frames {
                    break;
                }
            }
            if t.elapsed == t.frames {
                self.transition = None;
            }
        }
        if let (Some(&l), Some(&r)) = (left.last(), right.last()) {
            self.last_output = [l, r];
        }
    }

    /// Replace the slot map while stopped, on the control thread.
    pub fn configure_parameters(&mut self, routes: Vec<ParameterRoute>) -> Result<(), BuildError> {
        if routes.len() > 65536 || routes.iter().any(|r| r.node >= self.nodes.len()) {
            return Err(BuildError::InvalidParameterRoute);
        }
        let mut unique = routes.clone();
        unique.sort_unstable();
        if unique.windows(2).any(|p| p[0] == p[1]) {
            return Err(BuildError::InvalidParameterRoute);
        }
        self.parameters = routes;
        Ok(())
    }

    /// Drain a bounded number of control updates before processing the next block.
    /// No allocations, locks or handle disposal occur here.
    pub fn apply_events(&mut self, rx: &mut rove_bridge::Consumer, limit: usize) -> EventReport {
        let mut report = EventReport::default();
        rx.drain(limit, |event| {
            if self.apply_parameter(event) {
                report.accepted += 1;
            } else {
                report.rejected += 1;
            }
        });
        report
    }

    fn apply_parameter(&mut self, event: rove_bridge::ParameterEvent) -> bool {
        event.value.is_finite()
            && self
                .parameters
                .get(event.slot as usize)
                .and_then(|route| {
                    self.nodes
                        .get_mut(route.node)
                        .map(|node| (node, route.local_id))
                })
                .is_some_and(|(node, local_id)| node.processor.set_parameter(local_id, event.value))
    }

    pub fn process(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
    ) -> Result<(), crate::BlockError> {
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
        if !self.routing.feedback {
            self.process_blocks(left, right);
            self.finish_output(left, right);
            return Ok(());
        }
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            for &id in &self.routing.order {
                let mut sample = if id == self.routing.input {
                    [*l, *r]
                } else {
                    [0.0; 2]
                };
                for &source in &self.routing.inputs[id].incoming {
                    for (dst, src) in sample.iter_mut().zip(self.nodes[source].sample) {
                        *dst += src;
                    }
                }
                for &source in &self.routing.inputs[id].delayed {
                    for (dst, src) in sample.iter_mut().zip(self.nodes[source].previous) {
                        *dst += src;
                    }
                }
                let [a, b] = &mut sample;
                *a = rove_dsp::finite_sample(*a);
                *b = rove_dsp::finite_sample(*b);
                self.nodes[id]
                    .processor
                    .process(core::slice::from_mut(a), core::slice::from_mut(b));
                self.nodes[id].sample = sample.map(rove_dsp::finite_sample);
            }
            let [out_l, out_r] = self.nodes[self.routing.output].sample;
            *l = out_l;
            *r = out_r;
            for node in &mut self.nodes {
                node.previous = node.sample;
            }
        }
        self.finish_output(left, right);
        Ok(())
    }
    /// All ranges and node IDs have been validated by construction.
    /// No buffers are resized during processing.
    fn process_blocks(&mut self, left: &mut [f32], right: &mut [f32]) {
        let frames = left.len();
        let [a, b] = &mut self.scratch;
        let (a, b) = (&mut a[..frames], &mut b[..frames]);
        for &id in &self.routing.order {
            if id == self.routing.input {
                a.copy_from_slice(left);
                b.copy_from_slice(right);
            } else {
                a.fill(0.0);
                b.fill(0.0);
            }
            for &source in &self.routing.inputs[id].incoming {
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
            // Preserve the last output for a newly added delayed connection.
            node.previous = [a[frames - 1], b[frames - 1]];
        }
        left.copy_from_slice(&self.nodes[self.routing.output].block[0][..frames]);
        right.copy_from_slice(&self.nodes[self.routing.output].block[1][..frames]);
    }
}
