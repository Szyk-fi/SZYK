use rove_audio::graph::{BuildError, Graph, PreparedRouting};
use rove_graph::Edge;
use rove_sdk::{AudioConfig, PrepareError, Processor};

/// Stateful processor: the output includes the number of frames it has seen.
struct Counter(u32);

impl Processor for Counter {
    fn prepare(&mut self, _: AudioConfig) -> Result<(), PrepareError> {
        self.0 = 0;
        Ok(())
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            self.0 += 1;
            *l += self.0 as f32;
            *r += self.0 as f32;
        }
    }
}

#[test]
fn topology_exchange_preserves_processor_state_and_feedback_history() {
    let mut graph = Graph::new(
        rove_sdk::TARGET,
        vec![Box::new(Counter(0))],
        &[],
        0,
        0,
    )
    .expect("graph");
    let (mut l, mut r) = ([0.0; 2], [0.0; 2]);
    graph.process(&mut l, &mut r).expect("block");
    assert_eq!(l, [1.0, 2.0]);
    assert_eq!(r, l);

    let mut next = PreparedRouting::new(
        1,
        &[Edge {
            from: 0,
            to: 0,
            delayed: true,
        }],
        0,
        0,
    )
    .expect("plan");
    graph.swap_routing(&mut next).expect("compatible");
    l.fill(0.0);
    r.fill(0.0);
    graph.process(&mut l, &mut r).expect("block");
    // The processor continues at count 3, with previous output 2.
    assert_eq!(l, [5.0, 9.0]);
    assert_eq!(r, l);

    // The old plan remains owned by the caller and can be restored.
    graph.swap_routing(&mut next).expect("old plan");
    l.fill(0.0);
    r.fill(0.0);
    graph.process(&mut l, &mut r).expect("block");
    assert_eq!(l, [5.0, 6.0]);
    assert_eq!(r, l);

    let mut incompatible = PreparedRouting::new(2, &[], 0, 1).expect("plan");
    assert_eq!(
        graph.swap_routing(&mut incompatible),
        Err(BuildError::IncompatibleRouting)
    );
    l.fill(0.0);
    r.fill(0.0);
    graph.process(&mut l, &mut r).expect("block");
    assert_eq!(l, [7.0, 8.0]);
    assert_eq!(r, l);
}
