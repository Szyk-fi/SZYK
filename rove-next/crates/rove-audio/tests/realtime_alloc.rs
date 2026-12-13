//! Test-only allocator instrumentation. Never linked into the product binary.
use rove_audio::graph::{Graph, ParameterRoute, PreparedRouting};
use rove_bridge::{channel, ParameterEvent};
use rove_graph::Edge;
use rove_sdk::{AudioConfig, PrepareError, Processor};
use std::hint::black_box;

struct Gain(f32);

impl Processor for Gain {
    fn prepare(&mut self, _: AudioConfig) -> Result<(), PrepareError> {
        Ok(())
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for sample in left.iter_mut().chain(right.iter_mut()) {
            *sample *= self.0;
        }
    }

    fn set_parameter(&mut self, id: u32, value: f32) -> bool {
        if id != 0 || !(0.0..=1.0).contains(&value) {
            return false;
        }
        self.0 = value;
        true
    }
}

#[test]
fn allocator_detector_observes_allocations_and_frees() {
    let measured = allocation_counter::measure(|| {
        drop(black_box(Box::new(1_u64)));
    });
    assert!(measured.count_total > 0);
    let allocated = black_box(Box::new(2_u64));
    let measured = allocation_counter::measure(|| drop(allocated));
    assert!(measured.count_current < 0);
}

#[test]
fn prepared_graph_events_processing_and_rewire_do_not_allocate_or_free() {
    let mut graph =
        Graph::new(rove_sdk::TARGET, vec![Box::new(Gain(0.5))], &[], 0, 0).expect("graph");
    graph
        .configure_parameters(vec![ParameterRoute {
            node: 0,
            local_id: 0,
        }])
        .expect("routes");
    let (mut tx, mut rx) = channel(8).expect("channel");
    tx.try_push(ParameterEvent {
        slot: 0,
        value: 0.25,
    })
    .expect("space");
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
    .expect("routing");
    let (mut left, mut right) = ([0.1; 128], [-0.1; 128]);

    let measured = allocation_counter::measure(|| {
        let report = graph.apply_events(&mut rx, 8);
        assert_eq!(report.accepted, 1);
        for _ in 0..64 {
            graph.process(&mut left, &mut right).expect("block");
            graph.swap_routing(&mut next).expect("routing");
            left.fill(0.1);
            right.fill(-0.1);
        }
        black_box((&left, &right, &mut graph, &mut next));
    });
    assert_eq!(
        measured.count_total, 0,
        "callback allocations: {measured:?}"
    );
    assert_eq!(measured.count_current, 0, "callback frees: {measured:?}");
    assert_eq!(measured.bytes_total, 0);
    assert_eq!(measured.bytes_current, 0);
}
