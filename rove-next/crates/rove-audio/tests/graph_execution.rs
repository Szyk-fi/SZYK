use rove_audio::graph::Graph;
use rove_graph::Edge;
use rove_sdk::{AudioConfig, PrepareError, Processor};

struct Gain(f32);
impl Processor for Gain {
    fn prepare(&mut self, _: AudioConfig) -> Result<(), PrepareError> {
        Ok(())
    }
    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for v in left.iter_mut().chain(right.iter_mut()) {
            *v *= self.0;
        }
    }
}

fn render(block: usize) -> Vec<f32> {
    let mut graph = Graph::new(
        AudioConfig {
            sample_rate: 48000,
            max_frames: 512,
        },
        vec![Box::new(Gain(0.5))],
        &[Edge {
            from: 0,
            to: 0,
            delayed: true,
        }],
        0,
        0,
    )
    .expect("valid graph");
    let mut left = vec![0.0; 512];
    let mut right = left.clone();
    left[0] = 1.0;
    for (l, r) in left.chunks_mut(block).zip(right.chunks_mut(block)) {
        graph.process(l, r).expect("valid block");
    }
    left
}

#[test]
fn feedback_render_matches_analytic_decay_at_every_block_size() {
    let reference = render(1);
    for block in [16, 32, 64, 128, 256, 512] {
        assert_eq!(render(block), reference);
    }
    for (i, sample) in reference.iter().take(16).enumerate() {
        assert!((*sample - 0.5_f32.powi(i as i32 + 1)).abs() < 1e-7);
    }
}

#[test]
fn feed_forward_graph_mixes_branches_once_per_block() {
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };

    struct Count(Arc<AtomicUsize>);
    impl Processor for Count {
        fn prepare(&mut self, _: AudioConfig) -> Result<(), PrepareError> {
            Ok(())
        }
        fn process(&mut self, _: &mut [f32], _: &mut [f32]) {
            self.0.fetch_add(1, Ordering::Relaxed);
        }
    }
    let calls = Arc::new(AtomicUsize::new(0));
    let edges = [(0, 1), (0, 2), (1, 3), (2, 3)].map(|(from, to)| Edge {
        from,
        to,
        delayed: false,
    });
    let mut graph = Graph::new(
        AudioConfig {
            sample_rate: 48000,
            max_frames: 128,
        },
        vec![
            Box::new(Count(Arc::clone(&calls))),
            Box::new(Gain(0.25)),
            Box::new(Gain(0.5)),
            Box::new(Gain(1.0)),
        ],
        &edges,
        0,
        3,
    )
    .expect("valid graph");
    let (mut l, mut r) = ([1.0; 128], [-1.0; 128]);
    graph.process(&mut l, &mut r).expect("valid block");
    assert_eq!(l, [0.75; 128]);
    assert_eq!(r, [-0.75; 128]);
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    let mut empty = [];
    graph.process(&mut empty, &mut []).expect("empty");
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    assert_eq!(
        graph.process(&mut l, &mut r[..64]),
        Err(rove_audio::BlockError::LengthMismatch)
    );
    assert_eq!(l, [0.0; 128]);
    assert_eq!(r[..64], [0.0; 64]);
}

#[test]
fn parameter_events_are_bounded_and_instance_routed() {
    use rove_audio::graph::{BuildError, EventReport, ParameterRoute};
    use rove_bridge::{channel, ParameterEvent};

    struct AdjustableGain(f32);
    impl Processor for AdjustableGain {
        fn prepare(&mut self, _: AudioConfig) -> Result<(), PrepareError> {
            Ok(())
        }
        fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
            for value in left.iter_mut().chain(right.iter_mut()) {
                *value *= self.0;
            }
        }
        fn set_parameter(&mut self, local_id: u32, value: f32) -> bool {
            if local_id != 7 || !(0.0..=1.0).contains(&value) {
                return false;
            }
            self.0 = value;
            true
        }
    }

    let mut graph = Graph::new(
        rove_sdk::TARGET,
        vec![Box::new(AdjustableGain(1.0)), Box::new(AdjustableGain(1.0))],
        &[Edge {
            from: 0,
            to: 1,
            delayed: false,
        }],
        0,
        1,
    )
    .expect("valid graph");
    let routes = vec![
        ParameterRoute {
            node: 0,
            local_id: 7,
        },
        ParameterRoute {
            node: 1,
            local_id: 7,
        },
    ];
    graph
        .configure_parameters(routes.clone())
        .expect("valid routes");
    assert_eq!(
        graph.configure_parameters(vec![routes[0], routes[0]]),
        Err(BuildError::InvalidParameterRoute),
    );
    let (mut tx, mut rx) = channel(8).expect("capacity");
    for (slot, value) in [(0, 0.5), (1, 0.25), (2, 0.1), (0, 2.0)] {
        tx.try_push(ParameterEvent { slot, value }).expect("space");
    }

    assert_eq!(
        graph.apply_events(&mut rx, 1),
        EventReport {
            accepted: 1,
            rejected: 0
        }
    );
    let (mut l, mut r) = ([1.0; 128], [-1.0; 128]);
    graph.process(&mut l, &mut r).expect("block");
    assert_eq!(l, [0.5; 128]);
    assert_eq!(r, [-0.5; 128]);

    assert_eq!(
        graph.apply_events(&mut rx, 8),
        EventReport {
            accepted: 1,
            rejected: 2
        }
    );
    l.fill(1.0);
    r.fill(-1.0);
    graph.process(&mut l, &mut r).expect("block");
    assert_eq!(l, [0.125; 128]);
    assert_eq!(r, [-0.125; 128]);
}
