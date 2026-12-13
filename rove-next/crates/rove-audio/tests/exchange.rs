use rove_audio::{
    exchange::{channel, Poll},
    graph::{BuildError, Graph, PreparedRouting},
};
use rove_graph::Edge;
use rove_sdk::{AudioConfig, PrepareError, Processor};

struct Gain;

impl Processor for Gain {
    fn prepare(&mut self, _: AudioConfig) -> Result<(), PrepareError> {
        Ok(())
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for v in left.iter_mut().chain(right.iter_mut()) {
            *v *= 0.5;
        }
    }
}

fn graph() -> Graph {
    Graph::new(rove_sdk::TARGET, vec![Box::new(Gain)], &[], 0, 0).expect("graph")
}

fn routing(feedback: bool) -> PreparedRouting {
    let edge = Edge {
        from: 0,
        to: 0,
        delayed: true,
    };
    let edges = if feedback {
        std::slice::from_ref(&edge)
    } else {
        &[]
    };
    PreparedRouting::new(1, edges, 0, 0).expect("plan")
}

#[test]
fn exchange_applies_backpressure_and_returns_rejected_plans() {
    let mut graph = graph();
    let (mut control, mut audio) = channel();
    assert_eq!(audio.poll(&mut graph), Poll::Idle);
    assert!(control.submit(routing(true)).is_ok());
    let rejected = control.submit(routing(false));
    assert!(rejected.is_err());
    assert_eq!(audio.poll(&mut graph), Poll::Installed);
    assert!(control.submit(routing(false)).is_err());
    let old = control.collect().expect("old plan");
    assert_eq!(old.result, Ok(()));
    assert!(control.submit(old.plan).is_ok());
    assert_eq!(audio.poll(&mut graph), Poll::Installed);
    assert!(control.collect().is_some());

    let incompatible = PreparedRouting::new(2, &[], 0, 1).expect("plan");
    assert!(control.submit(incompatible).is_ok());
    assert_eq!(audio.poll(&mut graph), Poll::Rejected);
    assert_eq!(
        control.collect().expect("rejected plan").result,
        Err(BuildError::IncompatibleRouting)
    );
}

#[test]
fn ownership_exchange_has_no_callback_allocator_activity() {
    let mut graph = graph();
    let (mut control, mut audio) = channel();
    for feedback in [true, false] {
        assert!(control.submit(routing(feedback)).is_ok());
        let measured = allocation_counter::measure(|| {
            assert_eq!(audio.poll(&mut graph), Poll::Installed);
            assert_eq!(audio.poll(&mut graph), Poll::Idle);
        });
        assert_eq!(measured.count_total, 0);
        assert_eq!(measured.count_current, 0);
        assert_eq!(measured.bytes_total, 0);
        assert_eq!(measured.bytes_current, 0);
        assert_eq!(control.collect().expect("old plan").result, Ok(()));
    }
}

#[test]
fn routing_ownership_crosses_threads_repeatedly() {
    use std::{
        thread,
        time::{Duration, Instant},
    };

    let (mut control, mut audio) = channel();
    let worker = thread::spawn(move || {
        let mut graph = graph();
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut installed = 0;
        while installed < 1000 {
            if audio.poll(&mut graph) == Poll::Installed {
                installed += 1;
            } else {
                assert!(Instant::now() < deadline, "audio worker timeout");
                thread::yield_now();
            }
        }
        (audio, graph)
    });
    let deadline = Instant::now() + Duration::from_secs(10);
    for i in 0..1000 {
        assert!(control.submit(routing(i % 2 == 0)).is_ok());
        loop {
            if let Some(retired) = control.collect() {
                assert_eq!(retired.result, Ok(()));
                break;
            }
            assert!(Instant::now() < deadline, "control worker timeout");
            thread::yield_now();
        }
    }
    // Return ownership from the worker before dropping the audio endpoint.
    drop(worker.join().expect("audio worker"));
}
