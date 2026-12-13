use rove_audio::{
    graph::{
        events::{TimedParameter, MAX_EVENTS_PER_BLOCK},
        EventReport, Graph, ParameterRoute,
    },
    BlockError,
};
use rove_bridge::ParameterEvent;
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

    fn set_parameter(&mut self, id: u32, value: f32) -> bool {
        if id != 0 || !(0.0..=1.0).contains(&value) {
            return false;
        }
        self.0 = value;
        true
    }
}

fn graph() -> Graph {
    let mut graph =
        Graph::new(rove_sdk::TARGET, vec![Box::new(Gain(1.0))], &[], 0, 0).expect("graph");
    graph
        .configure_parameters(vec![ParameterRoute {
            node: 0,
            local_id: 0,
        }])
        .expect("routes");
    graph
}

fn event(offset: usize, slot: u32, value: f32) -> TimedParameter {
    TimedParameter {
        offset,
        event: ParameterEvent { slot, value },
    }
}

#[test]
fn events_take_effect_at_the_exact_sample_and_keep_equal_offset_order() {
    let mut graph = graph();
    let (mut l, mut r) = ([1.0; 8], [-1.0; 8]);
    let events = [
        event(2, 0, 0.5),
        event(4, 0, 0.0),
        event(4, 0, 0.25),
        event(5, 1, 0.0),
        event(6, 0, 2.0),
    ];
    let report = graph
        .process_timed(&mut l, &mut r, &events)
        .expect("render");
    assert_eq!(
        report,
        EventReport {
            accepted: 3,
            rejected: 2,
        }
    );
    assert_eq!(l, [1.0, 1.0, 0.5, 0.5, 0.25, 0.25, 0.25, 0.25]);
    assert_eq!(r, l.map(|v| -v));
}

#[test]
fn automation_is_independent_of_host_block_partition() {
    let absolute = [
        event(0, 0, 0.5),
        event(17, 0, 0.25),
        event(64, 0, 0.0),
        event(117, 0, 1.0),
    ];
    let mut expected = [0.5; 128];
    expected[17..64].fill(0.25);
    expected[64..117].fill(0.0);
    expected[117..].fill(1.0);
    for block in [1, 16, 32, 64, 128] {
        let mut graph = graph();
        let (mut l, mut r) = ([1.0; 128], [-1.0; 128]);
        for (i, (a, b)) in l.chunks_mut(block).zip(r.chunks_mut(block)).enumerate() {
            let start = i * block;
            let local: Vec<_> = absolute
                .iter()
                .filter(|e| (start..start + a.len()).contains(&e.offset))
                .map(|e| event(e.offset - start, e.event.slot, e.event.value))
                .collect();
            graph.process_timed(a, b, &local).expect("render");
        }
        assert_eq!(l, expected);
        assert_eq!(r, expected.map(|v| -v));
    }
}

#[test]
fn malformed_schedule_is_rejected_without_state_change() {
    let mut graph = graph();
    let (mut l, mut r) = ([1.0; 8], [1.0; 8]);
    let too_many = [event(0, 0, 0.0); MAX_EVENTS_PER_BLOCK + 1];
    let invalid: [&[TimedParameter]; 4] = [
        &[event(3, 0, 0.0), event(2, 0, 0.5)],
        &[event(0, 0, 0.0), event(8, 0, 1.0)],
        &[event(0, 0, 0.0), event(2, 0, f32::NAN)],
        &too_many,
    ];
    for events in invalid {
        l.fill(1.0);
        r.fill(1.0);
        assert_eq!(
            graph.process_timed(&mut l, &mut r, events),
            Err(BlockError::InvalidEvents)
        );
        assert_eq!(l, [0.0; 8]);
        assert_eq!(r, [0.0; 8]);
        l.fill(1.0);
        r.fill(1.0);
        graph.process(&mut l, &mut r).expect("render");
        assert_eq!(l, [1.0; 8]);
        assert_eq!(r, [1.0; 8]);
    }
}

#[test]
fn timed_render_has_no_rust_allocator_activity() {
    let mut graph = graph();
    let (mut l, mut r) = ([1.0; 128], [-1.0; 128]);
    let events = [event(0, 0, 0.25), event(64, 0, 0.75)];
    let measured = allocation_counter::measure(|| {
        for _ in 0..64 {
            graph
                .process_timed(&mut l, &mut r, &events)
                .expect("render");
            l.fill(1.0);
            r.fill(-1.0);
        }
    });
    assert_eq!(measured.count_total, 0);
    assert_eq!(measured.count_current, 0);
    assert_eq!(measured.bytes_total, 0);
    assert_eq!(measured.bytes_current, 0);
}
